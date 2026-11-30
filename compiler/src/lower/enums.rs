//! The class of an `Enum` as a value, an object of `EnumType` of the
//! prelude.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;
use ty_python_semantic::types::lowering::{ClassId as CheckerClass, Shape, expr_shape};

use super::class::{generated_call, load_global, param};
use super::{Error, Lowering, unsupported};
use crate::cpython::Class;
use crate::cpython::enums::{ENUM, FRAMES, UNIQUE_FRAME};
use crate::ir::{ClassId, Expr, FuncId, Literal, Place, Rep, Site, Stmt};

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
            self.coerce(self.member_value(class, i), Rep::Uniform)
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
        // The program reads a member of an `IntEnum` or of a `StrEnum` as
        // the uniform value that the class holds.
        if self.is_int_enum(class) || self.is_str_enum(class) {
            return Ok(member);
        }
        Ok(self.narrow(member, Rep::Object(class), site))
    }

    /// The value that the program sees for the member at `member` of
    /// `class`. A member of an `IntEnum` is a uniform value, and a member of
    /// a `StrEnum` is the `str` of its field `own`.
    pub(super) fn member_value(&self, class: ClassId, member: usize) -> Expr {
        let object = Expr::Member {
            class,
            member: u32::try_from(member).expect("fewer than 2^32 members"),
        };
        if self.is_str_enum(class) {
            return self.field_at(object, class, OWN);
        }
        if self.is_int_enum(class) {
            return self
                .coerce(object, Rep::Uniform)
                .expect("an object as a uniform value");
        }
        object
    }

    /// `value`, a value of `class` that the program sees, as the object of
    /// the member. A member of a `StrEnum` is a `str`, which the function
    /// of [`Self::str_member_of`] finds among the members.
    pub(super) fn member_object(&self, value: Expr, class: ClassId, site: Site) -> Expr {
        let value = match value.rep() {
            Rep::Uniform if self.is_str_enum(class) => self.narrow(value, Rep::Str, site),
            _ => value,
        };
        if value.rep() != Rep::Str {
            return self.narrow(value, Rep::Object(class), site);
        }
        let member = generated_call(
            self.str_member_of(class),
            vec![value],
            Rep::ObjectOrNone(class),
            site,
        );
        self.narrow(member, Rep::Object(class), site)
    }

    /// The function that gives the member of `class`, a `StrEnum`, whose
    /// field `own` is its argument, a `str`, and `None` for another `str`.
    pub(super) fn str_member_of(&self, class: ClassId) -> FuncId {
        if let Some(func) = self.classes.borrow().str_members.get(&class) {
            return *func;
        }
        let count = self.classes.borrow().get(class).members.len();
        let rep = Rep::ObjectOrNone(class);
        let mut body: Vec<Stmt> = (0..count)
            .map(|i| Stmt::If {
                cond: self.same_str(param(0, Rep::Str), self.member_value(class, i)),
                then: vec![Stmt::Return(Some(
                    self.coerce(
                        Expr::Member {
                            class,
                            member: u32::try_from(i).expect("fewer than 2^32 members"),
                        },
                        rep,
                    )
                    .expect("a member as an object or None"),
                ))],
                else_: Vec::new(),
            })
            .collect();
        body.push(Stmt::Return(Some(
            self.coerce(Expr::None, rep)
                .expect("None as an object or None"),
        )));
        let func = self.generated(vec![Rep::Str], rep, body);
        self.classes.borrow_mut().str_members.insert(class, func);
        func
    }

    /// The function of the intrinsic `member_repr`, which gives the `repr`
    /// of the member of a `StrEnum` that its argument is, and `None` for
    /// another `str`. Its code waits for a later round, which knows each
    /// `StrEnum` of the program.
    pub(super) fn member_repr(&self) -> FuncId {
        if let Some(func) = self.classes.borrow().member_repr {
            return func;
        }
        let func = self.reserve_quiet(vec![Rep::Str], Rep::StrOrNone);
        self.classes.borrow_mut().member_repr = Some(func);
        self.define_later(
            func,
            false,
            |this| {
                (this.all_classes())
                    .filter(|class| this.is_str_enum(*class))
                    .collect::<Vec<_>>()
            },
            |this, classes| {
                let mut body = Vec::new();
                for class in classes {
                    let repr = this.class_conversion(class, true);
                    let count = this.classes.borrow().get(class).members.len();
                    for i in 0..count {
                        let member = Expr::Member {
                            class,
                            member: u32::try_from(i).expect("fewer than 2^32 members"),
                        };
                        let text = generated_call(repr, vec![member], Rep::Str, Site::NONE);
                        body.push(Stmt::If {
                            cond: this.same_str(param(0, Rep::Str), this.member_value(class, i)),
                            then: vec![Stmt::Return(Some(
                                this.coerce(text, Rep::StrOrNone).expect("a str or None"),
                            ))],
                            else_: Vec::new(),
                        });
                    }
                }
                let none = this.coerce(Expr::None, Rep::StrOrNone);
                body.push(Stmt::Return(Some(none.expect("None as a str or None"))));
                Ok(body)
            },
        );
        func
    }

    /// The test that `a` and `b`, two `str`s, are the same `str`.
    fn same_str(&self, a: Expr, b: Expr) -> Expr {
        let uniform = |value| {
            self.coerce(value, Rep::Uniform)
                .expect("a str as a uniform value")
        };
        Expr::Is(Box::new(uniform(a)), Box::new(uniform(b)))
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

/// The field of a member of a `StrEnum` that holds the `str` of the member.
pub(super) const OWN: usize = 2;

/// The value of `literal`, the value of a member.
fn literal(literal: &Literal) -> Expr {
    match literal {
        Literal::Int(n) => Expr::Int(*n),
        Literal::Str(text) => Expr::Str(text.clone()),
        Literal::Own(_) => unreachable!("the identity of a member, which is no value"),
    }
}
