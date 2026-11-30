//! The class of an `Enum` as a value, an object of `EnumType` of the
//! prelude.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;
use ty_python_semantic::types::lowering::{ClassId as CheckerClass, Shape, expr_shape};

use super::class::{generated_call, load_global};
use super::{Error, Lowering, unsupported};
use crate::cpython::Class;
use crate::cpython::enums::{ENUM, FRAMES, UNIQUE_FRAME};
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
        let name = self.classes.borrow().get(class).name().to_owned();
        let member = |i: usize| {
            let member = Expr::Member {
                class,
                member: u32::try_from(i).expect("fewer than 2^32 members"),
            };
            self.coerce(member, Rep::Uniform)
                .expect("a member as a uniform value")
        };
        let (mut members, mut values, mut names, mut named) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for (i, declared) in self.classes.borrow().get(class).members.iter().enumerate() {
            members.push(member(i));
            values.push(
                self.coerce(literal(&declared.value), Rep::Uniform)
                    .expect("a value as a uniform value"),
            );
            for name in std::iter::once(&declared.name).chain(&declared.aliases) {
                names.push(Expr::Str(name.clone()));
                named.push(member(i));
            }
        }
        let list = self.prelude_class_named("list", "List");
        let lists =
            [members, values, names, named].map(|items| self.list_from(list, items, Site::NONE));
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
                .position(|member| member.is_named(&attr.attr))?;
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

    /// The `ValueError` that `unique` raises at the `class` statement of
    /// `def`, the `Enum` `class`, when the class has an alias, and `None`
    /// when it does not. The message names each alias in the order of the
    /// class.
    pub(super) fn unique_raise(&self, def: &ast::StmtClassDef, class: ClassId) -> Option<Stmt> {
        let decorator = (def.decorator_list.iter()).find(|d| self.is_unique(def, d))?;
        let duplicates: Vec<String> = {
            let classes = self.classes.borrow();
            let members = &classes.get(class).members;
            (def.body.iter())
                .filter_map(|stmt| match stmt {
                    ast::Stmt::Assign(assign) => match &*assign.targets {
                        [ast::Expr::Name(name)] => Some(name.id.as_str()),
                        _ => None,
                    },
                    _ => None,
                })
                .filter_map(|name| {
                    let member = members.iter().find(|member| member.is_named(name))?;
                    (member.name != name).then(|| format!("{name} -> {}", member.name))
                })
                .collect()
        };
        if duplicates.is_empty() {
            return None;
        }
        let name = self.classes.borrow().get(class).name().to_owned();
        Some(Stmt::Raise {
            class: Class::ValueError,
            arg: Some(Expr::Str(format!(
                "duplicate values found in <enum '{name}'>: {}",
                duplicates.join(", ")
            ))),
            site: self.site_with(decorator.expression.range(), UNIQUE_FRAME),
        })
    }

    /// The `Enum` that `func`, the callee of a call, reads as a value, and
    /// `None` for another callee.
    pub(super) fn enum_class_of(&self, func: &ast::Expr) -> Option<ClassId> {
        let Some(Shape::Class(class)) = expr_shape(self.model(), func) else {
            return None;
        };
        let class = self.classes.borrow().ids.get(&class).copied()?;
        self.is_enum(class).then_some(class)
    }

    /// `call`, a call of `class`, an `Enum`, which gives the member that
    /// is its argument or whose value is equal to it. The compiler takes an
    /// argument of a builtin type with a `hash` or a member of the class,
    /// which `Enum.__new__` finds in a `dict`. An `Enum` without members
    /// makes a new class, which the compiler does not do.
    pub(super) fn enum_call(&self, call: &ast::ExprCall, class: ClassId) -> Result<Expr, Error> {
        let what = "this call of an Enum";
        let ([arg], []) = (&*call.arguments.args, &*call.arguments.keywords) else {
            return Err(unsupported(call, what));
        };
        if arg.is_starred_expr() || self.classes.borrow().get(class).members.is_empty() {
            return Err(unsupported(call, what));
        }
        if !expr_shape(self.model(), arg).is_some_and(|shape| self.finds_member(&shape, class)) {
            return Err(unsupported(arg, "an argument of this type for an Enum"));
        }
        let receiver = self.expr(&call.func)?;
        let value = self.expr(arg)?;
        let value = self
            .coerce(value, Rep::Uniform)
            .expect("a value of a builtin type or a member as a uniform value");
        let func = self
            .method_func(self.enum_type(), "call")
            .expect("EnumType has call");
        let site = self.site(call.range());
        let member = self.call_own(func, receiver, vec![value], site);
        Ok(self.narrow(member, Rep::Object(class), site))
    }

    /// Returns `true` if each value of `shape` is a value of `int`,
    /// `float`, `bool` or `str`, `None` or a member of `class`, `false`
    /// otherwise.
    fn finds_member(&self, shape: &Shape, class: ClassId) -> bool {
        match shape {
            Shape::Int
            | Shape::IntLit(_)
            | Shape::Float
            | Shape::Bool
            | Shape::BoolLit(_)
            | Shape::Str
            | Shape::StrLit(_)
            | Shape::None => true,
            Shape::Instance(member, _) | Shape::EnumMember(member, _) => {
                self.classes.borrow().ids.get(member) == Some(&class)
            }
            Shape::Union(shapes) => shapes.iter().all(|shape| self.finds_member(shape, class)),
            _ => false,
        }
    }
}

/// The value of `literal`, the value of a member.
fn literal(literal: &Literal) -> Expr {
    match literal {
        Literal::Int(n) => Expr::Int(*n),
        Literal::Str(text) => Expr::Str(text.clone()),
    }
}
