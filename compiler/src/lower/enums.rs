//! The class of an `Enum` as a value, an object of `EnumType` of the
//! prelude.

use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange};
use ty_python_semantic::types::lowering::{ClassId as CheckerClass, Shape, expr_shape};

use super::class::{Boundary, generated_call, load_global, param, widen};
use super::{Error, Lowering, read, unsupported};
use crate::cpython::Class;
use crate::cpython::enums::{ENUM, FRAMES, INIT_FRAMES, UNIQUE_FRAME};
use crate::ir::{BitOp, ClassId, CmpOp, Expr, FuncId, Literal, LogicOp, Place, Rep, Site, Stmt};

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

    /// The call of the method `name` of `EnumType` on `receiver`, the value
    /// of a class, with `args`, which may raise at `site`.
    fn enum_method(&self, receiver: Expr, name: &str, args: Vec<Expr>, site: Site) -> Expr {
        let func = (self.method_func(self.enum_type(), name)).expect("a method of EnumType");
        self.call_own(func, receiver, args, site)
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
        let flag = self.classes.borrow().get(class).flag;
        let flags = [
            Expr::Bool(flag.is_some()),
            Expr::Bool(flag == Some(Boundary::Keep)),
            Expr::ClassId { class, last: false },
            Expr::ClassId { class, last: true },
        ];
        let value = self.new_copy(
            self.enum_type(),
            std::iter::once(Expr::Str(name))
                .chain(lists)
                .chain(flags)
                .collect(),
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
            if self.is_value_field(attr, class) {
                return self.type_field(attr, self.expr(value)?);
            }
            return Err(unsupported(attr, "this attribute of a class"));
        };
        Ok(Expr::after(self.expr(value)?, Expr::member(class, member)))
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
        let (kind, name) = {
            let classes = self.classes.borrow();
            let info = classes.get(class);
            let kind = if info.flag.is_some() { "flag" } else { "enum" };
            (kind, info.name().to_owned())
        };
        Some(Stmt::Raise {
            class: Class::ValueError,
            arg: Some(Expr::Str(format!(
                "duplicate values found in <{kind} '{name}'>: {}",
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
        let site = self.site(call.range());
        let member = self.enum_method(receiver, "call", vec![value], site);
        Ok(self.seen_member(member, class, site))
    }

    /// The value that the program sees for the member at `member` of
    /// `class`. A member of an `IntEnum` is a uniform value, and a member of
    /// a `StrEnum` is the `str` of its field `own`.
    pub(super) fn member_value(&self, class: ClassId, member: usize) -> Expr {
        self.member_view(Expr::member(class, member), class)
    }

    /// `object`, an object of `class`, as the program sees it. A member of
    /// an `IntEnum` is a uniform value, and a member of a `StrEnum` is the
    /// `str` of its field `own`.
    pub(super) fn member_view(&self, object: Expr, class: ClassId) -> Expr {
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

    /// `member`, a member of `class` as a uniform value of `EnumType`, as
    /// the program sees it at `site`. The program reads a member of an
    /// `IntEnum` or of a `StrEnum` as the uniform value itself.
    fn seen_member(&self, member: Expr, class: ClassId, site: Site) -> Expr {
        if self.is_int_enum(class) || self.is_str_enum(class) {
            return member;
        }
        self.narrow(member, Rep::Object(class), site)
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
        let none = || {
            self.coerce(Expr::None, rep)
                .expect("None as an object or None")
        };
        let mut body = vec![Stmt::If {
            cond: Expr::Not(Box::new(Expr::IsOwnStr(Box::new(param(0, Rep::Str))))),
            then: vec![Stmt::Return(Some(none()))],
            else_: Vec::new(),
        }];
        body.extend((0..count).map(|i| Stmt::If {
            cond: self.same_str(param(0, Rep::Str), self.member_value(class, i)),
            then: vec![Stmt::Return(Some(
                    self.coerce(
                        Expr::member(class, i),
                        rep,
                    )
                    .expect("a member as an object or None"),
                ))],
            else_: Vec::new(),
        }));
        body.push(Stmt::Return(Some(none())));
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
                let none = || {
                    let none = this.coerce(Expr::None, Rep::StrOrNone);
                    Stmt::Return(Some(none.expect("None as a str or None")))
                };
                let mut body = vec![Stmt::If {
                    cond: Expr::Not(Box::new(Expr::IsOwnStr(Box::new(param(0, Rep::Str))))),
                    then: vec![none()],
                    else_: Vec::new(),
                }];
                // A member is rare, so the function of a class runs again
                // for one, which keeps the code free of a local.
                for class in classes {
                    let member = generated_call(
                        this.str_member_of(class),
                        vec![param(0, Rep::Str)],
                        Rep::ObjectOrNone(class),
                        Site::NONE,
                    );
                    let object = this.member_object(param(0, Rep::Str), class, Site::NONE);
                    let repr = this.class_conversion(class, true);
                    let text = generated_call(repr, vec![object], Rep::Str, Site::NONE);
                    body.push(Stmt::If {
                        cond: Expr::IsInstance {
                            value: Box::new(member),
                            rep: Some(Rep::Object(class)),
                            check: None,
                        },
                        then: vec![Stmt::Return(Some(
                            this.coerce(text, Rep::StrOrNone).expect("a str or None"),
                        ))],
                        else_: Vec::new(),
                    });
                }
                body.push(none());
                Ok(body)
            },
        );
        func
    }

    /// The name of the class of `value`, a `str`, as `type(x).__name__`
    /// gives it. A member of a `StrEnum` gives the name of its class.
    pub(super) fn str_type_name(&self, value: Expr) -> Expr {
        if self.classes.borrow().str_member.is_none() {
            return Expr::after(value, Expr::Str("str".to_owned()));
        }
        generated_call(self.member_type_name(), vec![value], Rep::Str, Site::NONE)
    }

    /// The class of `value`, a `str`, as `type(x)` gives it. A member of a
    /// `StrEnum` gives its class.
    pub(super) fn str_type(&self, value: Expr) -> Expr {
        if self.classes.borrow().str_member.is_none() {
            return Expr::after(value, self.builtin_object("str"));
        }
        let ret = Rep::Object(self.type_class());
        generated_call(self.member_type(), vec![value], ret, Site::NONE)
    }

    /// The function of [`Self::str_type`] in a program with a `StrEnum`.
    /// Its code waits for a later round, which knows each `StrEnum` of the
    /// program.
    fn member_type(&self) -> FuncId {
        if let Some(func) = self.classes.borrow().member_type {
            return func;
        }
        let ret = Rep::Object(self.type_class());
        let func = self.reserve_quiet(vec![Rep::Str], ret);
        self.classes.borrow_mut().member_type = Some(func);
        self.define_later(
            func,
            false,
            |this| {
                (this.all_classes())
                    .filter(|class| this.is_str_enum(*class))
                    .collect::<Vec<_>>()
            },
            move |this, classes| {
                let str = || Stmt::Return(Some(this.builtin_object("str")));
                let mut body = vec![Stmt::If {
                    cond: Expr::Not(Box::new(Expr::IsOwnStr(Box::new(param(0, Rep::Str))))),
                    then: vec![str()],
                    else_: Vec::new(),
                }];
                for class in classes {
                    let member = generated_call(
                        this.str_member_of(class),
                        vec![param(0, Rep::Str)],
                        Rep::ObjectOrNone(class),
                        Site::NONE,
                    );
                    let value = widen(this.enum_value(class, Site::NONE), ret);
                    body.push(Stmt::If {
                        cond: Expr::IsInstance {
                            value: Box::new(member),
                            rep: Some(Rep::Object(class)),
                            check: None,
                        },
                        then: vec![Stmt::Return(Some(value))],
                        else_: Vec::new(),
                    });
                }
                body.push(str());
                Ok(body)
            },
        );
        func
    }

    /// The function of [`Self::str_type_name`] in a program with a
    /// `StrEnum`. Its code waits for a later round, which knows each
    /// `StrEnum` of the program.
    fn member_type_name(&self) -> FuncId {
        if let Some(func) = self.classes.borrow().member_type_name {
            return func;
        }
        let func = self.reserve_quiet(vec![Rep::Str], Rep::Str);
        self.classes.borrow_mut().member_type_name = Some(func);
        self.define_later(
            func,
            false,
            |this| {
                (this.all_classes())
                    .filter(|class| this.is_str_enum(*class))
                    .collect::<Vec<_>>()
            },
            |this, classes| {
                let name = |text: &str| Stmt::Return(Some(Expr::Str(text.to_owned())));
                let mut body = vec![Stmt::If {
                    cond: Expr::Not(Box::new(Expr::IsOwnStr(Box::new(param(0, Rep::Str))))),
                    then: vec![name("str")],
                    else_: Vec::new(),
                }];
                for class in classes {
                    let member = generated_call(
                        this.str_member_of(class),
                        vec![param(0, Rep::Str)],
                        Rep::ObjectOrNone(class),
                        Site::NONE,
                    );
                    body.push(Stmt::If {
                        cond: Expr::IsInstance {
                            value: Box::new(member),
                            rep: Some(Rep::Object(class)),
                            check: None,
                        },
                        then: vec![name(this.classes.borrow().get(class).name())],
                        else_: Vec::new(),
                    });
                }
                body.push(name("str"));
                Ok(body)
            },
        );
        func
    }

    /// The function of the intrinsic `new_member`, which gives a new
    /// pseudo-member of the flag of its first argument, a member, with the
    /// name and the value of the other two. Its code waits for a later
    /// round, which knows each flag of the program.
    pub(super) fn new_member(&self) -> FuncId {
        if let Some(func) = self.classes.borrow().new_member {
            return func;
        }
        let params = vec![Rep::Uniform, Rep::StrOrNone, Rep::Int];
        let func = self.reserve_quiet(params, Rep::Uniform);
        self.classes.borrow_mut().new_member = Some(func);
        self.define_later(
            func,
            false,
            |this| {
                let classes = this.classes.borrow();
                (this.all_classes())
                    .filter(|class| {
                        let declared = classes.get(*class);
                        declared.flag.is_some() && !declared.members.is_empty()
                    })
                    .collect::<Vec<_>>()
            },
            |this, classes| {
                let mut body = Vec::new();
                for class in classes {
                    let member = Expr::New {
                        class,
                        fields: vec![param(1, Rep::StrOrNone), param(2, Rep::Int)],
                    };
                    body.push(Stmt::If {
                        cond: Expr::IsExact {
                            value: Box::new(param(0, Rep::Uniform)),
                            class,
                        },
                        then: vec![Stmt::Return(Some(
                            this.coerce(member, Rep::Uniform)
                                .expect("an object as a uniform value"),
                        ))],
                        else_: Vec::new(),
                    });
                }
                body.push(Stmt::Unreachable);
                Ok(body)
            },
        );
        func
    }

    /// The `Flag` or the `IntFlag` of a value of `node`, a member or an
    /// object of the class, and `None` for another value.
    pub(super) fn flag_of(&self, node: &ast::Expr) -> Option<ClassId> {
        (self.class_of_shape(&expr_shape(self.model(), node)?))
            .filter(|class| self.classes.borrow().get(*class).flag.is_some())
    }

    /// The value of `value`, the lowered `node`, as an `int`. A member of a
    /// `Flag` has its value in a field.
    fn flag_bits(&self, value: Expr, node: &ast::Expr) -> Result<Expr, Error> {
        match value.rep() {
            Rep::Object(class) => Ok(self.field_at(value, class, VALUE as usize)),
            _ => self.int_value(value, node),
        }
    }

    /// The member or the pseudo-member of `class`, a flag, whose value is
    /// `bits`, as `self.__class__(value)` in an operator of `Flag` gives it.
    fn flag_member(&self, class: ClassId, bits: Expr, site: Site) -> Expr {
        let receiver = self.enum_value(class, site);
        let member = self.enum_method(receiver, "flag_of", vec![bits], site);
        self.seen_member(member, class, site)
    }

    /// `left op right` at `node`, where `op` is `&`, `|` or `^` and an
    /// operand is a value of `class`, a flag, as `Flag.__or__` and its
    /// siblings give it. The other operand of an `IntFlag` may be an `int`.
    pub(super) fn flag_binary(
        &self,
        node: &impl Ranged,
        (op, class): (BitOp, ClassId),
        (left, left_node): (Expr, &ast::Expr),
        (right, right_node): (Expr, &ast::Expr),
    ) -> Result<Expr, Error> {
        // An operator of an `IntFlag` keeps a member of another `IntFlag`
        // as the value of its result.
        for node in [left_node, right_node] {
            if self.flag_of(node).is_some_and(|other| other != class) {
                return Err(unsupported(node, "an operator on flags of two classes"));
            }
        }
        let bits = Expr::Bits {
            op,
            left: Box::new(self.flag_bits(left, left_node)?),
            right: Box::new(self.flag_bits(right, right_node)?),
            rep: Rep::Int,
        };
        Ok(self.flag_member(class, bits, self.site(node.range())))
    }

    /// `value`, an operand of an operator of `class`, a flag, which stops
    /// the program at `site` when it is a member of another `IntFlag`.
    /// CPython keeps that member as the value of the result there.
    fn no_other_flag(
        &self,
        value: Expr,
        (class, flags): (ClassId, &[ClassId]),
        site: Site,
    ) -> Expr {
        let others: Vec<ClassId> = (flags.iter().copied())
            .filter(|other| *other != class)
            .collect();
        if value.rep() != Rep::Uniform || others.is_empty() {
            return value;
        }
        let mut stmts = Vec::new();
        let held = self.hold(&mut stmts, value);
        for other in others {
            stmts.push(Stmt::If {
                cond: Expr::IsExact {
                    value: Box::new(read(held)),
                    class: other,
                },
                then: vec![Stmt::Expr(Expr::Stop {
                    text: Box::new(Expr::Str(
                        "an operator on IntFlags of two classes".to_owned(),
                    )),
                    site,
                })],
                else_: Vec::new(),
            });
        }
        Expr::block(stmts, read(held))
    }

    /// `sub in s`, where `s` is a value of a flag, which holds `sub`, a
    /// value of the same class, when `s` has each bit of `sub`, as
    /// `Flag.__contains__` finds.
    pub(super) fn flag_contains(
        &self,
        (sub, left): (Expr, &ast::Expr),
        (s, right): (Expr, &ast::Expr),
    ) -> Result<Expr, Error> {
        let mut stmts = Vec::new();
        let sub = self.hold(&mut stmts, self.flag_bits(sub, left)?);
        let s = self.flag_bits(s, right)?;
        let common = Expr::Bits {
            op: BitOp::And,
            left: Box::new(read(sub)),
            right: Box::new(s),
            rep: Rep::Int,
        };
        let contains = Expr::Compare(Box::new(common), vec![(CmpOp::Eq, read(sub))]);
        Ok(Expr::block(stmts, contains))
    }

    /// `len(value)` of `call`, where `value` is a value of a flag, the
    /// number of bits of its value, as `Flag.__len__` gives it.
    pub(super) fn flag_len(
        &self,
        call: &ast::ExprCall,
        (value, node): (Expr, &ast::Expr),
    ) -> Result<Expr, Error> {
        let bits = self.flag_bits(value, node)?;
        self.prelude_call(call, "int", "bit_count", vec![bits])
    }

    /// The iterator over `value`, the lowered `node`, a value of `class`, a
    /// flag, which gives the members with a single bit of the value, as
    /// `Flag.__iter__` gives them.
    pub(super) fn flag_iter(
        &self,
        class: ClassId,
        (value, node): (Expr, &ast::Expr),
        site: Site,
    ) -> Result<Expr, Error> {
        let bits = self.flag_bits(value, node)?;
        let receiver = self.enum_value(class, site);
        Ok(self.enum_method(receiver, "flag_iter", vec![bits], site))
    }

    /// `~value` at `node`, where `value` is a value of `class`, a flag, as
    /// `Flag.__invert__` gives it.
    pub(super) fn flag_invert(
        &self,
        node: &impl Ranged,
        class: ClassId,
        (value, value_node): (Expr, &ast::Expr),
    ) -> Result<Expr, Error> {
        let site = self.site(node.range());
        let receiver = self.enum_value(class, site);
        let bits = self.flag_bits(value, value_node)?;
        let member = self.enum_method(receiver, "invert", vec![bits], site);
        Ok(self.seen_member(member, class, site))
    }

    /// Returns `true` if `value`, the lowered `node`, is an `int` of the
    /// program that may be a member of an `IntFlag`, whose class the
    /// checker does not know, `false` otherwise. Only a program with an
    /// `IntFlag` asks.
    pub(super) fn may_be_int_flag(&self, value: &Expr, node: &ast::Expr) -> bool {
        value.rep() == Rep::Uniform
            && self.classes.borrow().int_member.is_some()
            && self.flag_of(node).is_none()
            && self.is_int_only(node)
            && !self.int_flags().is_empty()
    }

    /// The `IntFlag`s of the program.
    fn int_flags(&self) -> Vec<ClassId> {
        let classes = self.classes.borrow();
        (self.all_classes())
            .filter(|class| classes.get(*class).flag == Some(Boundary::Keep))
            .collect()
    }

    /// `left op right` at `node`, where `op` is `&`, `|` or `^` on two
    /// `int`s and an operand may be a member of an `IntFlag`. A member on the
    /// left calls the operator of its class, and so does one on the right
    /// of an `int` of exactly the class `int`, as the reflected operator of
    /// a subclass goes first. `plain` gives the operator on other values.
    pub(super) fn int_flag_binary(
        &self,
        node: &impl Ranged,
        op: BitOp,
        (left, left_node): (Expr, &ast::Expr),
        (right, right_node): (Expr, &ast::Expr),
        plain: &dyn Fn(Expr, Expr) -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        let site = self.site(node.range());
        let mut stmts = Vec::new();
        let (a, b) = (self.hold(&mut stmts, left), self.hold(&mut stmts, right));
        let bits = |left: Expr, right: Expr| -> Result<Expr, Error> {
            Ok(Expr::Bits {
                op,
                left: Box::new(self.int_value(left, left_node)?),
                right: Box::new(self.int_value(right, right_node)?),
                rep: Rep::Int,
            })
        };
        let mut value = self.uniform(plain(read(a), read(b))?);
        let classes = self.int_flags();
        if b.1 == Rep::Uniform {
            let member = self.hold_member_test(&mut stmts, b);
            for &class in classes.iter().rev() {
                let exact =
                    self.prelude_call_at("enum", "exact_int", vec![self.uniform(read(a))], site)?;
                let is_flag = Expr::IsExact {
                    value: Box::new(read(b)),
                    class,
                };
                let cond = Expr::logic(LogicOp::And, is_flag, exact);
                value = Expr::IfElse {
                    cond: Box::new(Expr::logic(LogicOp::And, read(member), cond)),
                    then: Box::new(self.flag_member(class, bits(read(a), read(b))?, site)),
                    else_: Box::new(value),
                };
            }
        }
        if a.1 == Rep::Uniform {
            let member = self.hold_member_test(&mut stmts, a);
            for &class in classes.iter().rev() {
                let right = self.no_other_flag(read(b), (class, &classes), site);
                let is_flag = Expr::IsExact {
                    value: Box::new(read(a)),
                    class,
                };
                value = Expr::IfElse {
                    cond: Box::new(Expr::logic(LogicOp::And, read(member), is_flag)),
                    then: Box::new(self.flag_member(class, bits(read(a), right)?, site)),
                    else_: Box::new(value),
                };
            }
        }
        Ok(Expr::block(stmts, value))
    }

    /// `~value` at `node`, where `value` is an `int` that may be a member of
    /// an `IntFlag`, which calls the operator of its class. `plain` gives
    /// the operator on another value.
    pub(super) fn int_flag_invert(
        &self,
        node: &impl Ranged,
        (value, operand): (Expr, &ast::Expr),
        plain: &dyn Fn(Expr) -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        let mut stmts = Vec::new();
        let held = self.hold(&mut stmts, value);
        let mut value = self.uniform(plain(read(held))?);
        let member = self.hold_member_test(&mut stmts, held);
        for class in self.int_flags().into_iter().rev() {
            let is_flag = Expr::IsExact {
                value: Box::new(read(held)),
                class,
            };
            value = Expr::IfElse {
                cond: Box::new(Expr::logic(LogicOp::And, read(member), is_flag)),
                then: Box::new(self.flag_invert(node, class, (read(held), operand))?),
                else_: Box::new(value),
            };
        }
        Ok(Expr::block(stmts, value))
    }

    /// A new hidden variable, assigned at the end of `stmts`, that holds
    /// whether `held`, a uniform value, is a member of an `IntEnum` or of an
    /// `IntFlag`. A test of each `IntFlag` follows it only for a member.
    fn hold_member_test(&self, stmts: &mut Vec<Stmt>, held: (Place, Rep)) -> (Place, Rep) {
        let base =
            (self.classes.borrow().int_member).expect("the base of the members of an IntFlag");
        let test = Expr::IsInstance {
            value: Box::new(read(held)),
            rep: Some(Rep::Object(base)),
            check: None,
        };
        self.hold(stmts, test)
    }

    /// `value` as a uniform value.
    fn uniform(&self, value: Expr) -> Expr {
        self.coerce(value, Rep::Uniform)
            .expect("an int as a uniform value")
    }

    /// The call of the `__init__` of `class`, an `Enum`, for each member,
    /// with the items of its tuple or with its value as the arguments, as
    /// the `class` statement `def` makes them, in the order of the class.
    pub(super) fn enum_inits(
        &self,
        def: &ast::StmtClassDef,
        class: ClassId,
        range: TextRange,
    ) -> Result<Vec<Stmt>, Error> {
        let Some(func) = self.method_func(class, "__init__") else {
            return Ok(Vec::new());
        };
        let params = self.funcs.borrow().get(func).params.clone();
        let site = self.site_with(range, INIT_FRAMES);
        let values: Vec<Literal> = (self.classes.borrow().get(class).members.iter())
            .map(|member| member.value.clone())
            .collect();
        let mut stmts = Vec::new();
        for (i, value) in values.iter().enumerate() {
            let args: Vec<Expr> = match value {
                Literal::Tuple(_, items) => items.iter().map(literal).collect(),
                value => vec![literal(value)],
            };
            // CPython raises `TypeError` for arguments that the parameters
            // do not take.
            if args.len() + 1 != params.len() {
                return Err(unsupported(
                    def,
                    "an __init__ of an Enum with these parameters",
                ));
            }
            let args = (args.into_iter().zip(params.iter().skip(1)))
                .map(|(arg, rep)| {
                    self.coerce(arg, *rep).ok_or_else(|| {
                        unsupported(def, "an __init__ of an Enum with these parameters")
                    })
                })
                .collect::<Result<Vec<_>, Error>>()?;
            let member = Expr::member(class, i);
            stmts.push(Stmt::Expr(self.call_own(func, member, args, site)));
        }
        Ok(stmts)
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
    /// `float`, `bool` or `str`, `None`, a member of `class` or a tuple of
    /// them, `false` otherwise.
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
            Shape::Union(shapes) | Shape::Tuple(shapes) => {
                shapes.iter().all(|shape| self.finds_member(shape, class))
            }
            _ => false,
        }
    }
}

/// The field of a member of an `Enum` that holds its name.
pub(super) const NAME: u32 = 0;

/// The field of a member of an `Enum` that holds its value.
pub(super) const VALUE: u32 = 1;

/// The field of a member of a `StrEnum` that holds the `str` of the member.
pub(super) const OWN: usize = 2;

/// The value of `value`, the value of a member.
fn literal(value: &Literal) -> Expr {
    match value {
        Literal::Int(n) => Expr::Int(*n),
        Literal::Float(x) => Expr::Float(*x),
        Literal::Bool(b) => Expr::Bool(*b),
        Literal::Str(text) => Expr::Str(text.clone()),
        Literal::Own(_) | Literal::Unset(_) | Literal::ClassId { .. } => {
            unreachable!("a field other than the value")
        }
        Literal::Tuple(class, items) => Expr::New {
            class: *class,
            fields: items.iter().map(literal).collect(),
        },
        Literal::Boxed(value) => Expr::Widen {
            value: Box::new(literal(value)),
            rep: Rep::Uniform,
        },
    }
}
