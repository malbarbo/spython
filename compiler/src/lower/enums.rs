//! The class of an `Enum` as a value, an object of `EnumType` of the
//! prelude.

use ruff_python_ast as ast;
use ty_python_semantic::types::lowering::ClassId as CheckerClass;

use super::class::{generated_call, load_global};
use super::{Error, Lowering, unsupported};
use crate::cpython::enums::{ENUM, FRAMES};
use crate::ir::{ClassId, Expr, Literal, Place, Rep, Site, Stmt};

impl<'a, 'db> Lowering<'a, 'db> {
    /// The copy of `EnumType` of the prelude, the class of the value of an
    /// `Enum`.
    pub(super) fn enum_type(&self) -> ClassId {
        self.prelude_class_named("enum", "EnumType")
    }

    /// The site of every instruction of `def` when it is a method of
    /// `EnumType` that a traceback shows as a function of `enum.py`, and
    /// `None` otherwise.
    pub(super) fn library_frame(&self, def: &ast::StmtFunctionDef) -> Option<Site> {
        let unit = self.prelude_unit("enum")?;
        if unit.file != self.unit.get().file {
            return None;
        }
        let (_, name, line, code) = FRAMES.iter().find(|(own, ..)| *own == def.name.as_str())?;
        Some(self.add_site(
            format!("{ENUM}\n{name}"),
            *line,
            format!("  File \"{ENUM}\", line {line}, in {name}\n{code}"),
        ))
    }

    /// The value of `class`, an `Enum`, which the first read makes. Each
    /// read gives the same object, as the class of CPython is one object.
    /// The first read may run out of memory at `site`.
    pub(super) fn enum_value(&self, class: ClassId, site: Site) -> Expr {
        let rep = Rep::Object(self.enum_type());
        if let Some(func) = self.classes.borrow().get(class).value {
            return generated_call(func, Vec::new(), rep, site);
        }
        let var = self.vars.borrow_mut().add_unnamed(rep);
        self.vars.borrow_mut().get_mut(var).flagged = true;
        let func = self.reserve(Vec::new(), rep);
        self.classes.borrow_mut().get_mut(class).value = Some(func);
        let (name, count) = {
            let classes = self.classes.borrow();
            let declared = classes.get(class);
            (declared.name().to_owned(), declared.members.len())
        };
        let uniform = |value| {
            self.coerce(value, Rep::Uniform)
                .expect("a member or a value as a uniform value")
        };
        let members = (0..count)
            .map(|member| Expr::Member {
                class,
                member: u32::try_from(member).expect("fewer than 2^32 members"),
            })
            .map(uniform)
            .collect();
        let (names, values): (Vec<_>, Vec<_>) = (self.classes.borrow().get(class).members.iter())
            .map(|member| {
                (
                    Expr::Str(member.name.clone()),
                    uniform(literal(&member.value)),
                )
            })
            .unzip();
        let list = self.prelude_class_named("list", "List");
        let lists = [members, names, values].map(|items| self.list_from(list, items, Site::NONE));
        let value = self.new_copy(
            self.enum_type(),
            std::iter::once(Expr::Str(name)).chain(lists).collect(),
            Site::NONE,
        );
        self.define(
            func,
            false,
            vec![
                Stmt::If {
                    cond: Expr::Defined(var),
                    then: Vec::new(),
                    else_: vec![Stmt::Assign {
                        targets: vec![Place::Global(var)],
                        value,
                    }],
                },
                Stmt::Return(Some(load_global(var, rep))),
            ],
        );
        generated_call(func, Vec::new(), rep, site)
    }

    /// `attr`, an attribute of `value`, a value of the class `class`. The
    /// class of an `Enum` as a value has its members, and the attributes of
    /// `type`, which the compiler does not have.
    pub(super) fn class_value_attribute(
        &self,
        attr: &ast::ExprAttribute,
        value: &ast::Expr,
        class: &CheckerClass,
    ) -> Result<Expr, Error> {
        let member = self.classes.borrow().ids.get(class).and_then(|id| {
            let classes = self.classes.borrow();
            let members = &classes.get(*id).members;
            let member = members
                .iter()
                .position(|member| member.name == attr.attr.as_str())?;
            Some((*id, member))
        });
        let Some((class, member)) = member else {
            return Err(unsupported(attr, "this attribute of a class"));
        };
        Ok(Expr::Block {
            stmts: vec![Stmt::Expr(self.expr(value)?)],
            value: Box::new(Expr::Member {
                class,
                member: u32::try_from(member).expect("fewer than 2^32 members"),
            }),
        })
    }
}

/// The value of `literal`, the value of a member.
fn literal(literal: &Literal) -> Expr {
    match literal {
        Literal::Int(n) => Expr::Int(*n),
        Literal::Str(text) => Expr::Str(text.clone()),
    }
}
