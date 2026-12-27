//! The tests of the class of a value: `isinstance`, `issubclass`, `type` and the
//! name of the class.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;
use ty_python_semantic::types::KnownClass;

use super::build::{generated_call, if_rep, param, quiet_call, read, read_held, switch};
use super::prelude_class::PreludeClass;
use super::shapes::{Shape, expr_shape, is_builtins};
use super::{Lowering, Unit, unsupported};
use crate::Error;
use crate::cpython::Class;
use crate::ir::{Binding, Check, ClassId, Expr, LogicOp, Rep, Site, Stmt};

/// The rep of each type variable of `names` for a call with arguments of
/// `args` of a function whose parameters have the declared types `params`.
/// `item` gives the rep of the items of a type of array, and `func` the
/// parameters and the result of a type of function. A variable inside
/// `list[...]`, `Array[...]` or `Callable[...]` takes the rep of the
/// argument, since a list of one type holds no item of another, and a bare variable takes
/// the argument as a value of that rep. A variable that only bare
/// parameters have takes the rep of their argument, unless it is uniform,
/// whose classes the call does not know, or `None`, which no parameter
/// holds. `None` when a variable gets no rep or two.
/// The reps of the primitive types, in the order that tells them apart in a
/// uniform value. A `bool` is an `int` too, so its test comes first.
pub(super) const PRIMITIVES: [Rep; 4] = [Rep::Bool, Rep::Int, Rep::Float, Rep::Str];

/// What a test of the class of a value gives.
#[derive(Clone, Copy)]
pub(super) enum Leaf {
    /// The name of the class, as `type(x).__name__` gives it.
    Name,
    /// The class as an object of `Type`, as `type(x)` gives it.
    Object,
    /// The name of the class of an exception in the last line of a
    /// traceback.
    Traceback,
}

impl<'a, 'db> Lowering<'a, 'db> {
    /// The test that `value` is a member of `class`, an `IntEnum`, an
    /// `IntFlag` or a `StrEnum`, or an object of `class`, a `NamedTuple`,
    /// and the member or the object.
    pub(super) fn own_class_test(
        &self,
        value: &dyn Fn() -> Expr,
        class: ClassId,
        site: Site,
    ) -> (Expr, Expr) {
        if !self.is_str_enum(class) {
            let object = || Box::new(self.uniform(value()));
            let cond = Expr::IsExact {
                value: object(),
                class,
            };
            let object = Expr::AsExact {
                value: object(),
                class,
            };
            return (cond, object);
        }
        let str = || match value().rep() {
            Rep::Str => value(),
            _ => self.as_rep(self.uniform(value()), Rep::Str),
        };
        let cond = self.str_member_test(value(), class, None, site);
        (cond, self.member_object(str(), class, site))
    }

    /// The name of the class of `value`, the argument at `node`, as
    /// `type(x).__name__` gives it. `site` is the site of the call of the
    /// function that tests the class.
    pub(super) fn type_name(
        &self,
        value: Expr,
        node: &ast::Expr,
        site: Site,
    ) -> Result<Expr, Error> {
        self.class_test(Leaf::Name, value, node, site)
    }

    /// The class of `value`, the argument at `node`, as `type(x)` and
    /// `x.__class__` give it, where `result` is the shape of the whole
    /// expression. `site` is the site of the call of the function that
    /// tests the class.
    pub(super) fn type_of(
        &self,
        value: Expr,
        node: &ast::Expr,
        result: Option<Shape>,
        site: Site,
    ) -> Result<Expr, Error> {
        // The checker gives `type` for the class of a `TypedDict`.
        if let Some(Shape::Class(class)) = expr_shape(self.model(), node)
            && self.is_typed_dict_class(&class)
        {
            return Ok(Expr::after(value, self.builtin_object("_TypedDictMeta")));
        }
        // The checker knows the exact class.
        if let Some(Shape::Class(class)) = result {
            let id = self.classes.borrow().ids.get(&class).copied();
            if let Some(id) = id
                && self.has_value(id)
            {
                return Ok(Expr::after(value, self.value_of_class(id, site)));
            }
            if self.is_builtin_class(&class) {
                return Ok(Expr::after(value, self.builtin_object(&class.name)));
            }
        }
        self.class_test(Leaf::Object, value, node, site)
    }

    /// What `leaf` gives for the class of `value`, the argument at `node`.
    /// `site` is the site of the call of the function that tests the
    /// class.
    pub(super) fn class_test(
        &self,
        leaf: Leaf,
        value: Expr,
        node: &ast::Expr,
        site: Site,
    ) -> Result<Expr, Error> {
        let rep = value.rep();
        if let Rep::Func(_) = rep {
            let mut stmts = Vec::new();
            let held = self.hold(&mut stmts, value);
            return Ok(Expr::block(
                stmts,
                self.func_class(leaf, site, || read(held)),
            ));
        }
        let fixed = match rep {
            Rep::Int => Some("int"),
            Rep::Float => Some("float"),
            Rep::Bool => Some("bool"),
            Rep::None => Some("NoneType"),
            _ => None,
        };
        if let Some(name) = fixed {
            return Ok(Expr::after(value, self.leaf_named(leaf, name)));
        }
        if rep == Rep::Str {
            return Ok(self.leaf_str(leaf, value));
        }
        if let Rep::Object(class) = rep
            && !self.has_subclass(class)
        {
            return Ok(self.leaf_class(leaf, class, value));
        }
        let shape = expr_shape(self.model(), node);
        // Only an object of a class that the program makes reaches the
        // test, and the late function sees a class that the program makes
        // later.
        let classes = move |this: &Self| {
            let classes = this.classes_of(rep, || shape.clone());
            match rep {
                Rep::Object(_) | Rep::ObjectOrNone(_) => {
                    this.reads_classes.set(true);
                    let made = this.made_classes();
                    classes
                        .into_iter()
                        .filter(|class| made.contains(class))
                        .collect()
                }
                _ => classes,
            }
        };
        let found = self.reading_classes(|| classes(self));
        let ret = match leaf {
            Leaf::Name | Leaf::Traceback => Rep::Str,
            Leaf::Object => Rep::Object(self.type_class()),
        };
        self.late_call(
            node,
            (vec![value], ret, site),
            found,
            classes,
            move |this, classes| Ok(this.class_test_body(leaf, rep, classes)),
        )
    }

    /// The code of a function that gives what `leaf` gives for the class
    /// of its parameter, a value of `rep` that may be an object of each
    /// class of `classes`.
    fn class_test_body(&self, leaf: Leaf, rep: Rep, classes: Vec<ClassId>) -> Vec<Stmt> {
        let give = |value: Expr| Stmt::Return(Some(value));
        let mut body = Vec::new();
        if matches!(rep, Rep::StrOrNone | Rep::ObjectOrNone(_) | Rep::Uniform) {
            body.push(Stmt::If {
                cond: Expr::IsNone(Box::new(param(0, rep))),
                then: vec![give(self.leaf_named(leaf, "NoneType"))],
                else_: Vec::new(),
            });
        }
        let str = || self.leaf_str(leaf, self.narrow(param(0, rep), Rep::Str, Site::Caller));
        if rep == Rep::StrOrNone {
            body.push(give(str()));
        }
        let object = || match rep {
            Rep::ObjectOrNone(class) => Expr::Narrow {
                value: Box::new(param(0, rep)),
                rep: Rep::Object(class),
            },
            _ => param(0, rep),
        };
        let arms = classes.into_iter().map(|class| (class, class));
        body.push(switch(object, arms, |class, found| {
            vec![give(self.leaf_class(leaf, class, found))]
        }));
        if rep == Rep::Uniform {
            body.extend(primitive_tests(
                || param(0, rep),
                |primitive| match primitive {
                    Rep::Str => vec![give(str())],
                    _ => vec![give(self.leaf_named(leaf, primitive_name(primitive)))],
                },
            ));
            // A uniform value that is no object and no primitive is a function.
            body.push(give(self.func_class(leaf, Site::Caller, || param(0, rep))));
        } else {
            body.push(Stmt::Unreachable);
        }
        body
    }

    /// What `leaf` gives for the class of `func`, a function or a bound
    /// method. CPython has two classes for the methods of the objects of C,
    /// `builtin_function_or_method` and `builtin_method`, which depend on
    /// how the C declares the method, so such a method stops the program.
    fn func_class(&self, leaf: Leaf, site: Site, func: impl Fn() -> Expr) -> Expr {
        Expr::IfElse {
            cond: Box::new(Expr::IsBound(Box::new(func()))),
            then: Box::new(Expr::block(
                vec![Stmt::If {
                    cond: Expr::IsBuiltinMethod(Box::new(func())),
                    then: vec![self.raise_stmt(
                        Class::Limit,
                        Some(Expr::Str(
                            "the type of a method of a builtin type".to_owned(),
                        )),
                        site,
                    )],
                    else_: Vec::new(),
                }],
                self.leaf_named(leaf, "method"),
            )),
            else_: Box::new(match leaf {
                Leaf::Name | Leaf::Traceback => self.func_type_name(func()),
                Leaf::Object => self.builtin_named(self.func_type_name(func())),
            }),
        }
    }

    /// What `leaf` gives for the builtin class `name`.
    fn leaf_named(&self, leaf: Leaf, name: &str) -> Expr {
        match leaf {
            Leaf::Name | Leaf::Traceback => Expr::Str(name.to_owned()),
            Leaf::Object => self.builtin_object(name),
        }
    }

    /// What `leaf` gives for the class of `value`, a `str`, which is a
    /// `StrEnum` for a member.
    fn leaf_str(&self, leaf: Leaf, value: Expr) -> Expr {
        match leaf {
            Leaf::Name | Leaf::Traceback => self.str_type_name(value),
            Leaf::Object => self.str_type(value),
        }
    }

    /// What `leaf` gives for `class`, the exact class of `object`.
    fn leaf_class(&self, leaf: Leaf, class: ClassId, object: Expr) -> Expr {
        match leaf {
            // The last line of CPython writes the `tp_name` of a class of C,
            // which is `re.PatternError` for the error of `re`.
            Leaf::Name => self.type_name_of(class, object),
            Leaf::Traceback if self.prelude_file(class).is_some() => {
                self.type_name_of(class, object)
            }
            Leaf::Traceback => {
                let name = {
                    let classes = self.classes.borrow();
                    let declared = classes.get(class);
                    declared.unit().traceback_name(declared.name())
                };
                Expr::after(object, Expr::Str(name))
            }
            Leaf::Object => self.class_of_object(class, object),
        }
    }

    /// The kind of `value` that `kind_of` of the intrinsics gives.
    pub(super) fn kind_of(&self, value: Expr) -> Expr {
        let rep = value.rep();
        let mut body = Vec::new();
        if PRIMITIVES.contains(&rep) {
            return Expr::after(value, Expr::Int(primitive_kind(rep)));
        }
        match rep {
            Rep::StrOrNone => body.push(Stmt::If {
                cond: Expr::IsNone(Box::new(param(0, rep))),
                then: vec![Stmt::Return(Some(Expr::Int(0)))],
                else_: vec![Stmt::Return(Some(Expr::Int(4)))],
            }),
            Rep::Uniform => {
                body = primitive_tests(
                    || param(0, rep),
                    |primitive| vec![Stmt::Return(Some(Expr::Int(primitive_kind(primitive))))],
                );
                body.push(Stmt::Return(Some(Expr::Int(0))));
            }
            _ => {
                return Expr::after(value, Expr::Int(0));
            }
        }
        let func = self.generated(vec![rep], Rep::Int, body);
        quiet_call(func, vec![value], Rep::Int)
    }

    /// `isinstance(x, t)` of a class of the program, or of `int`, `float`,
    /// `bool`, `str`, `list`, `dict`, `set`, `tuple` or `object`, or of a
    /// tuple of them in the text, as `isinstance(x, (int, float))`.
    pub(super) fn isinstance(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let ([value, class], []) = (&*call.arguments.args, &*call.arguments.keywords) else {
            return Err(unsupported(call, "this call of isinstance"));
        };
        let lowered = self.expr(value)?;
        if !class.is_tuple_expr() {
            return self.instance_test(call, value, lowered, class);
        }
        // The tuple runs whole, with the check of each name of a class,
        // before the first test, so each test runs, and in order.
        let mut stmts = Vec::new();
        let held = self.hold_value(&mut stmts, lowered);
        let mut tests = Vec::new();
        for class in classes_in(class) {
            let held = read_held(held);
            let test = self.instance_test(call, value, held, class)?;
            tests.push(read(self.hold(&mut stmts, test)));
        }
        let value = tests
            .into_iter()
            .reduce(|any, test| Expr::logic(LogicOp::Or, any, test))
            .unwrap_or(Expr::Bool(false));
        Ok(Expr::Block {
            stmts,
            value: Box::new(value),
        })
    }

    /// `issubclass(b, a)`, where `b` is a class or an object of a class of
    /// the program and `a` is a class of the program or `object`.
    pub(super) fn issubclass(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let ([b, a], []) = (&*call.arguments.args, &*call.arguments.keywords) else {
            return Err(unsupported(call, "this call of issubclass"));
        };
        // Two names of classes give the answer without their values.
        if let (Some(b_class), Some(a_class)) = (self.class_named(b), self.class_named(a)) {
            let value = Expr::Bool(self.descends(b_class, a_class));
            let value = self.after(Binding::Class(a_class), a, value)?;
            return self.after(Binding::Class(b_class), b, value);
        }
        let b_value = self.expr(b)?;
        let Rep::Object(b_class) = b_value.rep() else {
            return Err(unsupported(b, "issubclass of this class"));
        };
        if !self.is_type_class(b_class) {
            return self.issubclass_of_object(call, b_value, a);
        }
        if let Some(Shape::Class(id)) = expr_shape(self.model(), a)
            && self.is_object(&id)
        {
            return Ok(Expr::after(b_value, Expr::Bool(true)));
        }
        if self.class_value_of(a).is_none() {
            return Err(unsupported(a, "issubclass with this class"));
        }
        let a = self.expr(a)?;
        self.prelude_call(call, "type", "is_subclass", vec![b_value, a])
    }

    /// `issubclass(b, a)`, where `object` is the value of `b`, an object
    /// of a class of the program, which no class is, and raises
    /// `TypeError`. The checker takes it after `isinstance(b, type)`, which
    /// gives `False` first.
    fn issubclass_of_object(
        &self,
        call: &ast::ExprCall,
        object: Expr,
        a: &ast::Expr,
    ) -> Result<Expr, Error> {
        if self.class_value_of(a).is_none() {
            return Err(unsupported(a, "issubclass with this class"));
        }
        let stmts = vec![
            Stmt::Expr(object),
            Stmt::Expr(self.expr(a)?),
            self.raise_stmt(
                Class::TypeError,
                Some(Expr::Str("issubclass() arg 1 must be a class".to_owned())),
                self.site(call.range()),
            ),
        ];
        Ok(Expr::block(stmts, Expr::Bool(false)))
    }

    /// `isinstance(x, class)`, where `lowered` is the value of `x` at
    /// `value`, and `class` is no tuple.
    fn instance_test(
        &self,
        call: &ast::ExprCall,
        value: &ast::Expr,
        lowered: Expr,
        class: &ast::Expr,
    ) -> Result<Expr, Error> {
        if let ast::Expr::Attribute(attr) = class
            && self.class_named(class).is_some()
        {
            // The read of the module runs after the value.
            let mut stmts = Vec::new();
            let held = self.hold_value(&mut stmts, lowered);
            let test = self.instance_test_of(call, value, read_held(held), class)?;
            return Ok(Expr::block(stmts, self.after_module(&attr.value, test)?));
        }
        if let Some(Shape::Class(id)) = expr_shape(self.model(), class)
            && is_builtins(self.model().db(), id.file)
        {
            let reads = self.alias_check(class)?;
            if !reads.is_empty() {
                let mut stmts = Vec::new();
                let held = self.hold_value(&mut stmts, lowered);
                stmts.extend(reads);
                let test = self.instance_test_of(call, value, read_held(held), class)?;
                return Ok(Expr::block(stmts, test));
            }
        }
        self.instance_test_of(call, value, lowered, class)
    }

    /// [`Self::instance_test`] without the read of the module of `class` or
    /// of the alias of a builtin.
    fn instance_test_of(
        &self,
        call: &ast::ExprCall,
        value: &ast::Expr,
        lowered: Expr,
        class: &ast::Expr,
    ) -> Result<Expr, Error> {
        // The class `str` as a function is an adapter that holds the class.
        let is_type = matches!(expr_shape(self.model(), class),
            Some(Shape::Class(id)) if id.known == Some(KnownClass::Type));
        let lowered = match lowered.rep() {
            Rep::Uniform | Rep::Func(_) if is_type => Expr::Unwrap(Box::new(self.uniform(lowered))),
            _ => lowered,
        };
        let from = lowered.rep();
        // A name of a class tests its class without its value, as a
        // builtin class does.
        let builtin = matches!(expr_shape(self.model(), class),
            Some(Shape::Class(id)) if is_builtins(self.model().db(), id.file));
        let named = builtin || self.class_named(class).is_some();
        if !named && self.class_value_of(class).is_some() {
            let x = (self.coerce(lowered, Rep::Uniform))
                .ok_or_else(|| self.unsupported_type(value, "isinstance of this type"))?;
            let c = self.expr(class)?;
            return self.prelude_call(call, "type", "is_instance", vec![x, c]);
        }
        let Some(Shape::Class(id)) = expr_shape(self.model(), class) else {
            return Err(unsupported(class, "isinstance with this class"));
        };
        let (rep, check) = if is_builtins(self.model().db(), id.file) {
            let rep = match id.name.as_str() {
                "object" => Some(from),
                // A `bool` is an `int`, which a value narrowed to `int`
                // would no longer write as `True`.
                "int" if self.is_object_shape(value) => {
                    return Err(unsupported(call, "isinstance of an object with int"));
                }
                "int" => instance_of(from, Rep::Int, &[Rep::Bool]),
                "float" => instance_of(from, Rep::Float, &[]),
                "bool" => instance_of(from, Rep::Bool, &[]),
                "str" => instance_of(from, Rep::Str, &[]),
                // No class of the program descends from `type`.
                "type" => self.instance_rep(from, self.type_class()),
                "tuple" if from == Rep::Uniform => return Ok(self.tuple_test(lowered)),
                "tuple" => (from.class())
                    .filter(|class| self.is_tuple_like(*class))
                    .map(Rep::Object),
                name if let Some(generic) = PreludeClass::collection(name) => {
                    let unit = self
                        .prelude_unit(generic.module())
                        .expect("a module of the prelude");
                    self.copy_instance_rep(from, unit, generic.name())
                }
                _ if let Some(copy) = self.builtin_exception(&id) => self.instance_rep(from, copy),
                _ => return Err(unsupported(class, "isinstance with this class")),
            };
            (rep, None)
        } else if let Some(unit) = self.generic_unit(&id) {
            (self.copy_instance_rep(from, unit, &id.name), None)
        } else {
            let target = match class {
                ast::Expr::Name(_) => self.classes.borrow().ids.get(&id).copied(),
                _ => self.class_named(class),
            };
            let Some(target) = target else {
                return Err(unsupported(class, "isinstance with this class"));
            };
            let check = self.read_check(Binding::Class(target), class)?;
            if self.is_str_enum(target) {
                let site = self.site(call.range());
                return Ok(self.str_member_test(lowered, target, check, site));
            }
            (self.instance_rep(from, target), check)
        };
        Ok(Expr::IsInstance {
            value: Box::new(lowered),
            rep,
            check,
        })
    }

    /// `isinstance(x, class)`, where `lowered` is the value of `x` and
    /// `class` is a `StrEnum`, whose members are `str`s that the function of
    /// [`Self::str_member_of`] finds.
    pub(super) fn str_member_test(
        &self,
        lowered: Expr,
        class: ClassId,
        check: Option<(Binding, Check)>,
        site: Site,
    ) -> Expr {
        let member = |value, check| Expr::IsInstance {
            value: Box::new(generated_call(
                self.str_member_of(class),
                vec![value],
                Rep::ObjectOrNone(class),
                site,
            )),
            rep: Some(Rep::Object(class)),
            check,
        };
        match lowered.rep() {
            Rep::Str => member(lowered, check),
            Rep::Uniform | Rep::StrOrNone => {
                let mut stmts = Vec::new();
                let held = self.hold_value(&mut stmts, lowered);
                let str = Expr::IsInstance {
                    value: Box::new(read_held(held)),
                    rep: Some(Rep::Str),
                    check,
                };
                let value = self.narrow(read_held(held), Rep::Str, site);
                Expr::block(stmts, Expr::logic(LogicOp::And, str, member(value, None)))
            }
            _ => Expr::IsInstance {
                value: Box::new(lowered),
                rep: None,
                check,
            },
        }
    }

    /// The rep of a value of `from` after `isinstance` finds an object of
    /// `target` in it. `None` when no value of `from` is an object of
    /// `target`.
    fn instance_rep(&self, from: Rep, target: ClassId) -> Option<Rep> {
        match from {
            Rep::Object(class) if self.descends(class, target) => Some(from),
            Rep::ObjectOrNone(class) if self.descends(class, target) => Some(Rep::Object(class)),
            Rep::Object(class) | Rep::ObjectOrNone(class) if self.descends(target, class) => {
                Some(Rep::Object(target))
            }
            Rep::Uniform => Some(Rep::Object(target)),
            _ => None,
        }
    }

    /// [`Self::instance_rep`] for the copy of the generic class `name` of
    /// `unit`, a module of the prelude. Only a uniform value creates the
    /// copy, since a value of another rep is an object of the copy only
    /// when the copy already exists.
    fn copy_instance_rep(&self, from: Rep, unit: &'a Unit<'a, 'db>, name: &str) -> Option<Rep> {
        let copy = if from == Rep::Uniform {
            self.prelude_class_of(unit, name)
        } else {
            from.class()
                .and_then(|_| self.known_prelude_class(unit, name))
        };
        self.instance_rep(from, copy?)
    }

    /// Returns `true` if the checker gives `node` the type `object`, `false`
    /// otherwise.
    fn is_object_shape(&self, node: &ast::Expr) -> bool {
        matches!(expr_shape(self.model(), node), Some(Shape::Instance(class, _)) if self.is_object(&class))
    }
}

/// One test of a uniform `value` for each type of `PRIMITIVES`, in that
/// order, which runs the statements that `then` gives for the type.
pub(super) fn primitive_tests(
    value: impl Fn() -> Expr,
    mut then: impl FnMut(Rep) -> Vec<Stmt>,
) -> Vec<Stmt> {
    PRIMITIVES
        .into_iter()
        .map(|primitive| if_rep(value(), primitive, then(primitive)))
        .collect()
}

/// The name of the type of a primitive `rep`.
pub(super) fn primitive_name(rep: Rep) -> &'static str {
    match rep {
        Rep::Bool => "bool",
        Rep::Int => "int",
        Rep::Float => "float",
        Rep::Str => "str",
        _ => unreachable!("a primitive rep"),
    }
}

/// The kind of a primitive `rep` that `kind_of` of the intrinsics gives.
fn primitive_kind(rep: Rep) -> i32 {
    match rep {
        Rep::Bool => 1,
        Rep::Int => 2,
        Rep::Float => 3,
        Rep::Str => 4,
        _ => unreachable!("a primitive rep"),
    }
}

/// The rep that [`Expr::IsInstance`] tests for a value of `from` and the
/// builtin type of the values of `rep`, whose values are also the values
/// of `others`.
fn instance_of(from: Rep, rep: Rep, others: &[Rep]) -> Option<Rep> {
    match from {
        _ if from == rep || others.contains(&from) => Some(from),
        Rep::Uniform => Some(rep),
        Rep::StrOrNone if rep == Rep::Str => Some(rep),
        _ => None,
    }
}

/// Each class of `classes`, the tuple of classes of an `isinstance`, with
/// the classes of an inner tuple in their place.
fn classes_in(classes: &ast::Expr) -> Vec<&ast::Expr> {
    match classes {
        ast::Expr::Tuple(tuple) => tuple.elts.iter().flat_map(classes_in).collect(),
        class => vec![class],
    }
}
