//! A function of the builtins as a value, as `len` in `f = len`, and a method
//! of `str` read on the class, as `str.lower`. Each one is the value of one
//! function, so the program sees one object, as it does in CPython.

use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange};

use super::build::{
    generated_call, param, quiet_call, return_body, try_switch, unwrap_first, when, when_is, widen,
};
use super::class::enum_members::VALUE;
use super::class_test::PRIMITIVES;
use super::prelude::builtin_module;
use super::prelude_class::PreludeClass;
use super::shapes::{DefId, Shape, expr_shape, is_builtins};
use super::special::as_int;
use super::{Error, Loaded, Lowering, unsupported};
use crate::cpython::names;
use crate::ir::{Captured, ClassId, Expr, FuncId, FuncTypeId, Rep, Site, Stmt, ValueKind};

/// A function of the builtins that the compiler takes as a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BuiltinFunc {
    Abs,
    Iter,
    Len,
    Ord,
    Repr,
    /// The method of `str` with this name, which takes the text alone and
    /// is this function of the prelude.
    StrMethod(&'static str, FuncId),
}

impl BuiltinFunc {
    pub(super) fn named(name: &str) -> Option<BuiltinFunc> {
        Some(match name {
            "abs" => BuiltinFunc::Abs,
            "iter" => BuiltinFunc::Iter,
            "len" => BuiltinFunc::Len,
            "ord" => BuiltinFunc::Ord,
            "repr" => BuiltinFunc::Repr,
            _ => return None,
        })
    }

    /// What `repr` gives for the function.
    pub(super) fn repr(self) -> String {
        let name = match self {
            BuiltinFunc::Abs => "abs",
            BuiltinFunc::Iter => "iter",
            BuiltinFunc::Len => "len",
            BuiltinFunc::Ord => "ord",
            BuiltinFunc::Repr => "repr",
            BuiltinFunc::StrMethod(name, _) => {
                return format!("<method '{name}' of 'str' objects>");
            }
        };
        format!("<built-in function {name}>")
    }

    /// The name of the class of the function.
    fn class_name(self) -> &'static str {
        match self {
            BuiltinFunc::StrMethod(..) => "method_descriptor",
            _ => "builtin_function_or_method",
        }
    }
}

impl<'a> Lowering<'a, '_> {
    /// The type of the value of `builtin`.
    pub(super) fn builtin_func_type(&self, builtin: BuiltinFunc) -> FuncTypeId {
        let (param, ret) = self.builtin_func_reps(builtin);
        self.func_type(vec![param], ret)
    }

    /// The rep of the parameter of `builtin` and the rep of its result.
    fn builtin_func_reps(&self, builtin: BuiltinFunc) -> (Rep, Rep) {
        match builtin {
            BuiltinFunc::Abs | BuiltinFunc::Iter => (Rep::Uniform, Rep::Uniform),
            BuiltinFunc::Len => (Rep::Uniform, Rep::Integer),
            BuiltinFunc::Ord => (Rep::Str, Rep::Int),
            BuiltinFunc::Repr => (Rep::Uniform, Rep::Str),
            BuiltinFunc::StrMethod(_, func) => (Rep::Str, self.funcs.borrow().get(func).ret),
        }
    }

    /// The value of `builtin`, which `node` reads.
    pub(super) fn builtin_func_value(
        &self,
        node: &impl Ranged,
        builtin: BuiltinFunc,
    ) -> Result<Expr, Error> {
        let func = self.known_builtin_func(node, builtin)?;
        if self.builtin_func_repr.get().is_none() {
            self.declare_builtin_func_repr();
        }
        Ok(self.value_of(func))
    }

    /// `len` of `value`, a uniform value of any type, at `node`, with the
    /// `TypeError` of CPython for one without a length.
    pub(super) fn len_of_any(&self, node: &impl Ranged, value: Expr) -> Result<Expr, Error> {
        let func = self.known_builtin_func(node, BuiltinFunc::Len)?;
        let site = self.site(node.range());
        Ok(generated_call(func, vec![value], Rep::Integer, site))
    }

    /// [`Self::builtin_func`], which is one for each builtin.
    fn known_builtin_func(
        &self,
        node: &impl Ranged,
        builtin: BuiltinFunc,
    ) -> Result<FuncId, Error> {
        let known = (self.builtin_funcs.borrow().iter())
            .find(|(known, _)| *known == builtin)
            .map(|(_, func)| *func);
        if let Some(func) = known {
            return Ok(func);
        }
        let func = self.builtin_func(node, builtin)?;
        self.builtin_funcs.borrow_mut().push((builtin, func));
        Ok(func)
    }

    /// The function that the value of `builtin` calls.
    fn builtin_func(&self, node: &impl Ranged, builtin: BuiltinFunc) -> Result<FuncId, Error> {
        let name = match builtin {
            BuiltinFunc::Ord => "ord_of_str_value",
            BuiltinFunc::Repr => "repr_value",
            BuiltinFunc::Iter => return Ok(self.iter_func(node)),
            BuiltinFunc::Abs => return Ok(self.class_func(builtin, Self::abs_body)),
            BuiltinFunc::Len => return Ok(self.class_func(builtin, Self::len_body)),
            BuiltinFunc::StrMethod(_, func) => return Ok(func),
        };
        let unit = (self.prelude_unit("values")).expect("a module of the prelude");
        let (rep, _) = self.builtin_func_reps(builtin);
        let (func, _) = self
            .prelude_for(node, unit, name, &[rep], &[param(0, rep)])?
            .expect("a function of the prelude");
        Ok(func)
    }

    /// The function that the value of `builtin` calls, whose code `body`
    /// gives for the classes that the program makes, in a later round.
    fn class_func(
        &self,
        builtin: BuiltinFunc,
        body: fn(&Self, Vec<ClassId>) -> Result<Vec<Stmt>, Error>,
    ) -> FuncId {
        let (rep, ret) = self.builtin_func_reps(builtin);
        let func = self.reserve(vec![rep], ret);
        self.define_later(func, false, Self::made_classes, body);
        func
    }

    /// The code of `len` of a uniform value, with an arm for each class of
    /// `made` whose objects have a length.
    fn len_body(&self, made: Vec<ClassId>) -> Result<Vec<Stmt>, Error> {
        let value = || param(0, Rep::Uniform);
        let mut arms = Vec::new();
        for class in made {
            let object = Expr::AsExact {
                value: Box::new(value()),
                class,
            };
            let len = if self.fixed_tuple(Rep::Object(class)).is_some()
                || self.is_prelude_class(class, PreludeClass::Range)
            {
                self.len_arm(object)
            } else if let Some(func) = self.method_func(class, "__len__") {
                let len = as_int(self.call_own(func, object, Vec::new(), Site::Caller));
                self.prelude_call_exact_at(("int", "length"), vec![len], Site::Caller)?
            } else if self.classes.borrow().get(class).flag().is_some() {
                let bits = self.uniform(self.field_at(object, class, VALUE));
                self.prelude_call_exact_at(("int", "bit_count"), vec![bits], Site::Caller)?
            } else {
                continue;
            };
            arms.push((class, self.as_integer(len)));
        }
        let text = self.as_integer(self.len_arm(self.as_rep(value(), Rep::Str)));
        let no_len =
            self.prelude_call_exact_at(("values", "no_len"), vec![value()], Site::Caller)?;
        Ok(vec![
            when(value(), Rep::Str, text),
            try_switch(value, arms, |len, _| {
                Ok::<_, Error>(vec![Stmt::Return(Some(len))])
            })?,
            Stmt::Return(Some(self.as_integer(no_len))),
        ])
    }

    /// The code of `abs` of a uniform value, with an arm for each class of
    /// `made` with `__abs__`.
    fn abs_body(&self, made: Vec<ClassId>) -> Result<Vec<Stmt>, Error> {
        let value = || param(0, Rep::Uniform);
        let absolute =
            |x| self.prelude_call_exact_at(("number", "absolute"), vec![x], Site::Caller);
        let mut body = Vec::new();
        for rep in PRIMITIVES.into_iter().filter(|rep| *rep != Rep::Str) {
            body.push(when(value(), rep, absolute(value())?));
        }
        let mut arms = Vec::new();
        for class in made {
            let object = Expr::AsExact {
                value: Box::new(value()),
                class,
            };
            let abs = if let Some(func) = self.method_func(class, "__abs__") {
                let abs = self.call_own(func, object, Vec::new(), Site::Caller);
                self.uniform(abs)
            } else if self.is_int_enum(class) {
                absolute(self.uniform(self.field_at(object, class, VALUE)))?
            } else {
                continue;
            };
            arms.push((class, abs));
        }
        body.push(try_switch(value, arms, |abs, _| {
            Ok::<_, Error>(vec![Stmt::Return(Some(abs))])
        })?);
        body.push(Stmt::Return(Some(self.prelude_call_exact_at(
            ("values", "no_abs"),
            vec![value()],
            Site::Caller,
        )?)));
        Ok(body)
    }

    /// The name of the class of `value`, a function that is no bound method,
    /// or the class `str` in the place of one. The code waits for a later
    /// round, which knows the functions of the builtins that the program
    /// reads.
    pub(super) fn func_type_name(&self, value: Expr) -> Expr {
        let func = self.func_type_name.get().unwrap_or_else(|| {
            let func = self.reserve_quiet(vec![Rep::Uniform], Rep::Str);
            self.func_type_name.set(Some(func));
            self.define_later(
                func,
                false,
                |this| (this.builtin_funcs.borrow().clone(), this.has_str_class()),
                |this, (known, str)| {
                    let give = |name: &str| Expr::Str(name.to_owned());
                    let mut body = vec![unwrap_first()];
                    if str {
                        body.push(when_is(
                            this.uniform(this.builtin_object("str")),
                            give("type"),
                        ));
                    }
                    for (builtin, func) in known {
                        body.push(when_is(
                            this.uniform(this.value_of(func)),
                            give(builtin.class_name()),
                        ));
                    }
                    body.push(Stmt::Return(Some(Expr::IfElse {
                        cond: Box::new(this.is_staticmethod(param(0, Rep::Uniform))),
                        then: Box::new(give("staticmethod")),
                        else_: Box::new(give("function")),
                    })));
                    Ok(body)
                },
            );
            func
        });
        quiet_call(func, vec![self.uniform(value)], Rep::Str)
    }

    /// Declares the function that gives the `repr` of a uniform value that
    /// is a function of the builtins, and `None` for another value. The `repr`
    /// of the uniform value, which calls it, takes the adapters off.
    fn declare_builtin_func_repr(&self) {
        let func = self.reserve_quiet(vec![Rep::Uniform], Rep::StrOrNone);
        self.builtin_func_repr.set(Some(func));
        self.define_later(
            func,
            false,
            |this| this.builtin_funcs.borrow().clone(),
            |this, known| {
                let mut body = Vec::new();
                for (builtin, func) in known {
                    let repr = widen(Expr::Str(builtin.repr()), Rep::StrOrNone);
                    body.push(when_is(this.uniform(this.value_of(func)), repr));
                }
                body.push(Stmt::Return(Some(widen(Expr::None, Rep::StrOrNone))));
                Ok(body)
            },
        );
    }

    /// Returns `true` if the checker gives `node` the type of a function of
    /// the builtins, `false` otherwise. A place that a call changed may hold
    /// another one, so the value tells which.
    pub(super) fn is_builtin_func(&self, node: &ast::Expr) -> bool {
        expr_shape(self.model(), node).is_some_and(|shape| self.builtin_func_in(&shape).is_some())
    }

    /// The function of the builtins whose value is the one value of `shape`,
    /// and `None` for another shape.
    pub(super) fn builtin_func_in(&self, shape: &Shape) -> Option<BuiltinFunc> {
        match shape {
            Shape::Function(def) if is_builtins(self.model().db(), def.file) => {
                match self.class_around(def).as_deref() {
                    None => BuiltinFunc::named(&def.name),
                    Some("str") => self.str_method(&def.name),
                    Some(_) => None,
                }
            }
            _ => None,
        }
    }

    /// The method `name` of `str` when it takes the text alone, and `None`
    /// for another one.
    fn str_method(&self, name: &str) -> Option<BuiltinFunc> {
        let name = (names::STR_ATTRIBUTES.iter()).find(|known| **known == name)?;
        let module = builtin_module("str", name)?;
        let unit = self.prelude_unit(module).expect("a module of the prelude");
        let func = (self.prelude_plain_func(unit, name))
            .unwrap_or_else(|error| panic!("the method {name} of str: {error:?}"))?;
        (self.funcs.borrow().get(func).params == [Rep::Str])
            .then_some(BuiltinFunc::StrMethod(name, func))
    }

    /// The name of the class of the module of `def` that has `def` as a
    /// method, and `None` for a function of the module.
    pub(super) fn class_around(&self, def: &DefId) -> Option<String> {
        let stub = Loaded::new(self.model().db(), def.file);
        stub.module.suite().iter().find_map(|stmt| match stmt {
            ast::Stmt::ClassDef(class) if class.range().contains_range(def.range) => {
                Some(class.name.to_string())
            }
            _ => None,
        })
    }

    /// Returns `true` if the program reads the class `str` as a value,
    /// `false` otherwise.
    pub(super) fn has_str_class(&self) -> bool {
        self.classes.borrow().builtin_objects.contains_key("str")
    }

    /// Returns `true` if `value` is a read of the class `str`, `false`
    /// otherwise.
    fn is_str_class(&self, value: &Expr) -> bool {
        let str = self.classes.borrow().builtin_objects.get("str").copied();
        matches!(value, Expr::Call { func, .. } if Some(*func) == str)
    }

    /// `value`, the class `str`, as a function of `to`, which holds the
    /// class, so `is` finds `str`. `None` for another value, or when a call
    /// of `to` is no call of `str` with one argument.
    pub(super) fn str_as_func(&self, value: Expr, to: FuncTypeId) -> Option<Expr> {
        if !self.is_str_class(&value) {
            return None;
        }
        let known = self.str_adapters.borrow().get(&to).copied();
        let code = match known {
            Some(code) => code,
            None => {
                let ty = self.func_type_of(to);
                let ([rep], 0) = (&*ty.params, ty.defaults) else {
                    return None;
                };
                let arg = self.coerce(param(0, *rep), Rep::Uniform)?;
                let text = self
                    .prelude_call_at(
                        &TextRange::default(),
                        ("values", "str_value"),
                        vec![arg],
                        Site::Caller,
                    )
                    .expect("the str of a uniform value");
                let body = return_body(self.coerce_or_narrow(text, ty.ret, Site::Caller)?, ty.ret);
                let code = self.reserve(ty.params.clone(), ty.ret);
                self.define_value(code, (to, ValueKind::Adapter), &[value.rep()], body);
                self.str_adapters.borrow_mut().insert(to, code);
                code
            }
        };
        Some(Expr::Closure {
            func: code,
            ty: to,
            captures: Some(vec![Captured::Value(value)]),
            defaults: Vec::new(),
        })
    }

    /// The value of `node`, the function of `map` or of `filter`, or the
    /// `key` of `sorted`, `min`, `max` or `sort`, for items of the type
    /// `item`. A builtin there is a function of the prelude for the type
    /// of the items, since the value never reaches the program, which
    /// would see that `str` as a function is not the class `str`.
    pub(super) fn func_arg(&self, node: &ast::Expr, item: Option<Shape>) -> Result<Expr, Error> {
        if let ast::Expr::Attribute(attr) = node
            && let Some(Shape::Class(class)) = expr_shape(self.model(), &*attr.value)
            && self.is_builtin_class(&class)
            && let Some(module) = builtin_module(&class.name, attr.attr.as_str())
        {
            let reads = self.alias_check(&attr.value)?;
            let value = self.method_value(attr, (&class.name, module), item)?;
            return Ok(Expr::block(reads, value));
        }
        let Some(builtin) = self.builtin_name(node) else {
            return self.expr(node);
        };
        let unit = self
            .prelude_unit("values")
            .expect("a module of the prelude");
        let item = item.map(|item| self.value_item_shape(item));
        let rep = item.clone().and_then(|item| self.rep_of(Some(item)));
        let typed = item.as_ref().and_then(type_name);
        let names = std::iter::once(format!("{builtin}_value"))
            .chain(typed.map(|ty| format!("{builtin}_of_{ty}_value")));
        if let Some(rep) = rep {
            for name in names {
                if let Some((func, _)) =
                    self.prelude_for(node, unit, &name, &[rep], &[param(0, rep)])?
                {
                    return Ok(Expr::block(self.alias_check(node)?, self.value_of(func)));
                }
            }
        }
        // The function for the type of the items is shorter than the one
        // that takes a value of any type.
        match BuiltinFunc::named(&builtin) {
            Some(_) => self.expr(node),
            None => Err(unsupported(node, "this builtin as a value")),
        }
    }

    /// The type of the items of the type `item` for the function of a
    /// builtin. A union whose types have one rep takes the type of the
    /// first, or `float` when one is a `float`, since an `int` and a
    /// `float` have the same rep and the function for a `float` takes an
    /// `int` too.
    fn value_item_shape(&self, item: Shape) -> Shape {
        let Shape::Union(shapes) = &item else {
            return item;
        };
        let Some(first) = shapes.first() else {
            return item;
        };
        let rep = self.rep_of(Some(first.clone()));
        if !shapes
            .iter()
            .all(|shape| self.rep_of(Some(shape.clone())) == rep)
        {
            return item;
        }
        if shapes.contains(&Shape::Float) {
            return Shape::Float;
        }
        first.clone()
    }

    /// The value of `attr`, a method of the builtin type `class` read on
    /// the class, as the function of `map` or of `filter`, or as a `key`,
    /// for items of the type `item`. It is the function of the method in
    /// the prelude `module`, which takes the value first. The compiler
    /// takes a function whose one parameter has the rep of the items,
    /// without a default.
    fn method_value(
        &self,
        attr: &ast::ExprAttribute,
        (class, module): (&str, &str),
        item: Option<Shape>,
    ) -> Result<Expr, Error> {
        let unit = self.prelude_unit(module).expect("a module of the prelude");
        let name = attr.attr.as_str();
        let rep = item.and_then(|item| self.rep_of(Some(item)));
        if let Some(rep) = rep
            && let Some(func) = self.prelude_plain_func(unit, name)?
            && self.funcs.borrow().get(func).params == [rep]
        {
            return Ok(self.value_of(func));
        }
        Err(unsupported(
            attr,
            &format!("this method of {class} as a value"),
        ))
    }
}

/// The name of the type of `item` in the names of the functions of the
/// prelude module `values`, as `len_of_list_value`. The parameter of the
/// function has the type of the items, never a narrower one, which a
/// uniform item would have to fit.
fn type_name(item: &Shape) -> Option<&'static str> {
    Some(match item {
        Shape::Int | Shape::IntLit(_) => "int",
        Shape::Float => "float",
        Shape::Str | Shape::StrLit(_) => "str",
        Shape::List(_) => "list",
        Shape::TupleOf(_) => "tuple",
        Shape::Dict(..) => "dict",
        Shape::Set(_) => "set",
        _ => return None,
    })
}
