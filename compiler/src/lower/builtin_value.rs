//! A function of the builtins as a value, as `len` in `f = len`. Each one
//! is the value of one function, which takes a value of any type, so the
//! program sees one object, as it does in CPython.

use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange};

use super::call::is_builtins;
use super::class::{generated_call, param, try_switch, widen};
use super::closure::return_body;
use super::enums::VALUE;
use super::prelude::PRIMITIVES;
use super::shapes::{Shape, expr_shape};
use super::special::as_int;
use super::{Error, Lowering};
use crate::ir::{
    Captured, ClassId, Expr, FuncId, FuncTypeId, Place, Rep, Site, Stmt, ValueKind, VarId,
};

/// A function of the builtins that the compiler takes as a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BuiltinFunc {
    Abs,
    Iter,
    Len,
    Ord,
    Repr,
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

    fn name(self) -> &'static str {
        match self {
            BuiltinFunc::Abs => "abs",
            BuiltinFunc::Iter => "iter",
            BuiltinFunc::Len => "len",
            BuiltinFunc::Ord => "ord",
            BuiltinFunc::Repr => "repr",
        }
    }

    /// What `repr` gives for the function.
    pub(super) fn repr(self) -> String {
        format!("<built-in function {}>", self.name())
    }

    /// The rep of the parameter and the rep of the result.
    fn reps(self) -> (Rep, Rep) {
        match self {
            BuiltinFunc::Abs | BuiltinFunc::Iter => (Rep::Uniform, Rep::Uniform),
            BuiltinFunc::Len => (Rep::Uniform, Rep::Int),
            BuiltinFunc::Ord => (Rep::Str, Rep::Int),
            BuiltinFunc::Repr => (Rep::Uniform, Rep::Str),
        }
    }
}

impl<'a> Lowering<'a, '_> {
    /// The type of the value of `builtin`.
    pub(super) fn builtin_func_type(&self, builtin: BuiltinFunc) -> FuncTypeId {
        let (param, ret) = builtin.reps();
        self.func_type(vec![param], ret)
    }

    /// The value of `builtin`, which `node` reads.
    pub(super) fn builtin_func_value(
        &self,
        node: &impl Ranged,
        builtin: BuiltinFunc,
    ) -> Result<Expr, Error> {
        let known = (self.builtin_funcs.borrow().iter())
            .find(|(known, _)| *known == builtin)
            .map(|(_, func)| *func);
        let func = match known {
            Some(func) => func,
            None => {
                let func = self.builtin_func(node, builtin)?;
                self.builtin_funcs.borrow_mut().push((builtin, func));
                if self.builtin_func_repr.get().is_none() {
                    self.declare_builtin_func_repr();
                }
                func
            }
        };
        Ok(self.value_of(func))
    }

    /// The function that the value of `builtin` calls.
    fn builtin_func(&self, node: &impl Ranged, builtin: BuiltinFunc) -> Result<FuncId, Error> {
        let name =
            match builtin {
                BuiltinFunc::Ord => "ord_of_str_value",
                BuiltinFunc::Repr => "repr_value",
                BuiltinFunc::Iter => return Ok(self.iter_func(node)),
                BuiltinFunc::Abs | BuiltinFunc::Len => {
                    let (rep, ret) = builtin.reps();
                    let func = self.reserve(vec![rep], ret);
                    self.define_later(func, false, Self::made_classes, move |this, made| {
                        match builtin {
                            BuiltinFunc::Len => this.len_body(made),
                            _ => this.abs_body(made),
                        }
                    });
                    return Ok(func);
                }
            };
        let unit = (self.prelude_unit("values")).expect("a module of the prelude");
        let (rep, _) = builtin.reps();
        let (func, _) = self
            .prelude_for(node, unit, name, &[rep], &[param(0, rep)])?
            .expect("a function of the prelude");
        Ok(func)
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
            let len = if let Some(tuple) = self.tuple_object(Rep::Object(class)) {
                self.tuple_len(object, tuple)
            } else if let Some(func) = self.method_func(class, "__len__") {
                let len = as_int(self.call_own(func, object, Vec::new(), Site::NONE));
                self.prelude_call_at("int", "length", vec![len], Site::NONE)?
            } else if self.classes.borrow().get(class).flag.is_some() {
                let bits = self.field_at(object, class, VALUE as usize);
                self.prelude_call_at("int", "bit_count", vec![bits], Site::NONE)?
            } else {
                continue;
            };
            arms.push((class, len));
        }
        let text = Expr::Len {
            operand: Box::new(self.as_rep(value(), Rep::Str)),
            site: Site::NONE,
        };
        Ok(vec![
            when(value(), Rep::Str, text),
            try_switch(value, arms, |len, _| {
                Ok::<_, Error>(vec![Stmt::Return(Some(len))])
            })?,
            Stmt::Return(Some(self.prelude_call_at(
                "values",
                "no_len",
                vec![value()],
                Site::NONE,
            )?)),
        ])
    }

    /// The code of `abs` of a uniform value, with an arm for each class of
    /// `made` with `__abs__`.
    fn abs_body(&self, made: Vec<ClassId>) -> Result<Vec<Stmt>, Error> {
        let value = || param(0, Rep::Uniform);
        let absolute = |x| self.prelude_call_at("number", "absolute", vec![x], Site::NONE);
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
                let abs = self.call_own(func, object, Vec::new(), Site::NONE);
                (self.coerce(abs, Rep::Uniform)).expect("a uniform value holds a result")
            } else if self.is_int_enum(class) {
                absolute(widen(
                    self.field_at(object, class, VALUE as usize),
                    Rep::Uniform,
                ))?
            } else {
                continue;
            };
            arms.push((class, abs));
        }
        body.push(try_switch(value, arms, |abs, _| {
            Ok::<_, Error>(vec![Stmt::Return(Some(abs))])
        })?);
        body.push(Stmt::Return(Some(self.prelude_call_at(
            "values",
            "no_abs",
            vec![value()],
            Site::NONE,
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
                    for (_, func) in known {
                        body.push(when_is(
                            this.uniform(this.value_of(func)),
                            give("builtin_function_or_method"),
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
        generated_call(func, vec![self.uniform(value)], Rep::Str, Site::NONE)
    }

    /// Declares the function that gives the `repr` of a uniform value that
    /// is a function of the builtins, and `None` for another value.
    fn declare_builtin_func_repr(&self) {
        let func = self.reserve_quiet(vec![Rep::Uniform], Rep::StrOrNone);
        self.builtin_func_repr.set(Some(func));
        self.define_later(
            func,
            false,
            |this| this.builtin_funcs.borrow().clone(),
            |this, known| {
                let mut body = vec![unwrap_first()];
                for (builtin, func) in known {
                    let repr = widen(Expr::Str(builtin.repr()), Rep::StrOrNone);
                    body.push(when_is(this.uniform(this.value_of(func)), repr));
                }
                body.push(Stmt::Return(Some(widen(Expr::None, Rep::StrOrNone))));
                Ok(body)
            },
        );
    }

    /// The `repr` of `value`, the function that `node` gives, when the
    /// checker knows that it is a function of the builtins, and `None` for
    /// another function.
    pub(super) fn static_func_repr(&self, value: Expr, node: &ast::Expr) -> Option<Expr> {
        let builtin = self.builtin_func_in(&expr_shape(self.model(), node)?)?;
        Some(Expr::after(value, Expr::Str(builtin.repr())))
    }

    /// The function of the builtins whose value is the one value of `shape`,
    /// and `None` for another shape.
    pub(super) fn builtin_func_in(&self, shape: &Shape) -> Option<BuiltinFunc> {
        match shape {
            Shape::Function(def) if is_builtins(self.model().db(), def.file) => {
                BuiltinFunc::named(&def.name)
            }
            _ => None,
        }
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
                    .module_call_at(
                        "values",
                        &TextRange::default(),
                        "str_value",
                        vec![arg],
                        Site::NONE,
                    )
                    .expect("the str of a uniform value");
                let body = return_body(self.convert(text, ty.ret, Site::NONE)?, ty.ret);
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
}

/// The statement that returns `then` when `value` is a value of `rep`.
fn when(value: Expr, rep: Rep, then: Expr) -> Stmt {
    Stmt::If {
        cond: Expr::IsInstance {
            value: Box::new(value),
            rep: Some(rep),
            check: None,
        },
        then: vec![Stmt::Return(Some(then))],
        else_: Vec::new(),
    }
}

/// The statement that gives the first parameter, a uniform value, the
/// function that it calls when it is an adapter.
pub(super) fn unwrap_first() -> Stmt {
    Stmt::Assign {
        targets: vec![Place::Local(VarId::new(0))],
        value: Expr::Unwrap(Box::new(param(0, Rep::Uniform))),
    }
}

/// The statement that returns `then` when the first parameter, a uniform
/// value, is `object`.
fn when_is(object: Expr, then: Expr) -> Stmt {
    Stmt::If {
        cond: Expr::Is(Box::new(param(0, Rep::Uniform)), Box::new(object)),
        then: vec![Stmt::Return(Some(then))],
        else_: Vec::new(),
    }
}
