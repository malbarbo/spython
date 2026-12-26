//! Functions as values: the name of a function of the module, a `lambda`
//! and a `def` inside a function, with the variables that they capture.

use super::shapes::{Builtin, DefId, Param as CheckerParam, Shape, expr_shape, function_info};
use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange};
use ty_python_semantic::HasType;

use super::builtin_value::BuiltinFunc;
use super::capture::{free_names_of_def, free_names_of_lambda};
use super::class::{Method, MethodKind, generated_call, is_special, load_global, param};
use super::name_error::free_variable;
use super::prelude::builtin_module;
use super::resolve::Named;
use super::yields::qualified_name;
use super::{
    Loaded, Locals, Lowering, ParamKind, Scope, ScopeCapture, ValueGetter, params_of, read,
    unsupported,
};
use crate::Error;
use crate::cpython::Class;
use crate::ir::{
    Binding, Capture, Captured, Check, ClassId, CmpOp, Expr, Func, FuncId, FuncType, FuncTypeId,
    Place, Rep, Site, Stmt, Undefined, ValueKind, Var, VarId,
};

impl<'a> Lowering<'a, '_> {
    /// The value of `lambda`, the node `expr`, whose code is a function of
    /// its own, with the frame `<lambda>` in a traceback. The checker gives
    /// the type of each parameter from where the `lambda` goes.
    pub(super) fn lambda(&self, expr: &ast::Expr, lambda: &ast::ExprLambda) -> Result<Expr, Error> {
        // The frame of code in an example of a docstring is in the file of
        // the example.
        if self.in_doctest() {
            return Err(unsupported(expr, "a lambda in a doctest"));
        }
        if (self.scope.borrow().as_ref()).is_some_and(|scope| scope.class.is_some()) {
            return Err(unsupported(expr, "a lambda in the body of a class"));
        }
        let Some(Rep::Func(ty)) = self.rep_of(expr_shape(self.model(), expr)) else {
            return Err(unsupported(expr, "a lambda of this type"));
        };
        let names = lambda_params(lambda)?;
        let ty_of = self.func_type_of(ty);
        let defaults: Vec<(&ast::Expr, Rep)> = (lambda.parameters.iter())
            .flat_map(|parameters| &parameters.args)
            .zip(&ty_of.params)
            .filter_map(|(param, rep)| Some((param.default.as_deref()?, *rep)))
            .collect();
        if defaults.len() != ty_of.defaults {
            return Err(unsupported(expr, "a lambda of this type"));
        }
        let mut stmts = Vec::new();
        let defaults = self.closure_defaults(&mut stmts, &defaults)?;
        let free = free_names_of_lambda(lambda);
        let (captured, captures) = self.closure_captures(expr, lambda.range(), free)?;
        let mut vars = Locals::default();
        for (name, rep) in names.iter().zip(&ty_of.params) {
            self.check_self_param(name.as_str(), *rep, *name)?;
            vars.add(name.as_str(), *rep);
        }
        let order = names.iter().map(|name| name.to_string()).collect();
        let scope = Scope {
            expression: true,
            ..Scope::function(
                "<lambda>".to_owned(),
                names.len(),
                ty_of.ret,
                vars,
                order,
                captures,
            )
        };
        let (scope, body) = self.in_scope(scope, || {
            let value = self.expr(&lambda.body)?;
            Ok(match ty_of.ret {
                Rep::None => vec![Stmt::Expr(value), Stmt::Return(None)],
                ret => {
                    let value = self
                        .coerce(value, ret)
                        .ok_or_else(|| unsupported(&*lambda.body, "a lambda of this type"))?;
                    vec![Stmt::Return(Some(value))]
                }
            })
        });
        let code = self.define_code(ty, scope, body?);
        let value = Expr::Closure {
            func: code,
            ty,
            captures: Some(captured),
            defaults,
        };
        Ok(Expr::block(stmts, value))
    }

    /// The assignment of the value of `def`, a `def` inside a function, to
    /// the variable of its name. The code of the value is a function of its
    /// own, with the frame of its name in a traceback.
    pub(super) fn inner_def(&self, def: &'a ast::StmtFunctionDef) -> Result<Stmt, Error> {
        if self.in_doctest() {
            return Err(unsupported(def, "a def in a doctest"));
        }
        let (var, rep) = self
            .scope
            .borrow()
            .as_ref()
            .and_then(|scope| scope.vars.find(def.name.as_str()))
            .expect("the variable of the def");
        let Rep::Func(ty) = rep else {
            unreachable!("the variable of a def holds a function");
        };
        let FuncType { params, ret, .. } = self.func_type_of(ty);
        let mut stmts = Vec::new();
        let defaults = (params_of(def).zip(&params))
            .filter_map(|(param, rep)| Some((param.default()?, *rep)))
            .collect::<Vec<_>>();
        let defaults = self.closure_defaults(&mut stmts, &defaults)?;
        let (captured, captures) =
            self.closure_captures(def, def.range(), free_names_of_def(def))?;
        let (scope, bindings) = self.def_scope(def, false, (&params, None), ret, captures);
        let (scope, body) = self.in_scope(scope, || self.def_body(def, &bindings, ret, None));
        let body = body?;
        let code = match scope.yields {
            Some(yields) => {
                let captures = scope.captures.clone();
                let name = qualified_name(self.unit.get().suite, def);
                let (vars, body) =
                    self.generator_maker(name, (scope, body), (&params, Rep::Uniform), yields);
                self.define_code_with(ty, (vars, params.len()), &captures, body)
            }
            None => self.define_code(ty, scope, body),
        };
        let value = Expr::Closure {
            func: code,
            ty,
            captures: Some(captured),
            defaults,
        };
        Ok(Stmt::Assign {
            targets: vec![Place::Local(var)],
            value: Expr::block(stmts, value),
        })
    }

    /// The value of each default of `defaults`, the defaults of a function
    /// with the reps of their parameters, for a new value of the function.
    /// Each one runs when the `def` or the `lambda` runs, in the order of
    /// the parameters, at the end of `stmts`, and the value of the
    /// function holds them from the last parameter to the first.
    fn closure_defaults(
        &self,
        stmts: &mut Vec<Stmt>,
        defaults: &[(&ast::Expr, Rep)],
    ) -> Result<Vec<Expr>, Error> {
        let mut values = Vec::new();
        for (node, rep) in defaults {
            let value = (self.coerce(self.expr(node)?, *rep))
                .ok_or_else(|| unsupported(*node, "a default of this type"))?;
            values.push(match defaults.len() {
                1 => value,
                _ => self.kept(stmts, value),
            });
        }
        values.reverse();
        Ok(values)
    }

    /// The code of a value of the type of function `ty`, whose body is
    /// `body`, in `scope`, with a frame in a traceback.
    pub(super) fn define_code(&self, ty: FuncTypeId, scope: Scope, body: Vec<Stmt>) -> FuncId {
        let vars = (scope.vars.vars.list, scope.params);
        self.define_code_with(ty, vars, &scope.captures, body)
    }

    /// [`Self::define_code`] with the variables `vars`, of which the first
    /// `params` are the parameters, and the captures `captures`.
    pub(super) fn define_code_with(
        &self,
        ty: FuncTypeId,
        (vars, params): (Vec<Var>, usize),
        captures: &[ScopeCapture],
        body: Vec<Stmt>,
    ) -> FuncId {
        self.add_code(ty, (vars, params), captures_of(captures), false, body)
    }

    /// The code of the field `resume` of a generator, of the type `ty`,
    /// which runs `body`, the body of a function with `yield` and with
    /// parameters of `params`, in `scope`.
    pub(super) fn define_generator(
        &self,
        ty: FuncTypeId,
        scope: Scope,
        params: &[Rep],
        body: Vec<Stmt>,
    ) -> FuncId {
        let mut captures = captures_of(&scope.captures);
        captures.extend(params.iter().map(|rep| Capture {
            rep: *rep,
            cell: false,
        }));
        let vars = (scope.vars.vars.list, params.len());
        self.add_code(ty, vars, captures, true, body)
    }

    /// The code of a value of `ty`, the body of a generator when
    /// `generator` is `true`.
    fn add_code(
        &self,
        ty: FuncTypeId,
        (vars, params): (Vec<Var>, usize),
        captures: Vec<Capture>,
        generator: bool,
        body: Vec<Stmt>,
    ) -> FuncId {
        let FuncType {
            params: reps, ret, ..
        } = self.func_type_of(ty);
        let code = self.reserve(reps, ret);
        let func = Func {
            value: Some(ty),
            captures,
            generator,
            ..Func::new(true, params, vars, ret, body)
        };
        self.lowered.borrow_mut().insert(code.index(), func);
        code
    }

    /// What a new value of the function at `range` holds for each variable
    /// of the function that the lowering is in, and of the comprehensions
    /// around the code, among the `names` that it reads, and the captures
    /// of its code.
    pub(super) fn closure_captures(
        &self,
        node: &impl Ranged,
        range: TextRange,
        names: Vec<&str>,
    ) -> Result<(Vec<Captured>, Vec<ScopeCapture>), Error> {
        let mut captured = Vec::new();
        let mut captures = Vec::new();
        for name in names {
            if let Some(var) = self.comprehension_capture(name) {
                captured.push(match var.cell {
                    true => Captured::Cell(var.place),
                    false => Captured::Value(read((var.place, var.rep))),
                });
                captures.push(ScopeCapture {
                    name: var.name,
                    rep: var.rep,
                    cell: var.cell,
                    unbound: !var.bound,
                    import: None,
                });
                continue;
            }
            let scope = self.scope.borrow();
            let Some(scope) = scope.as_ref() else {
                continue;
            };
            let (value, capture) = if scope.is_local(name) {
                let (var, rep) = scope
                    .vars
                    .find(name)
                    .ok_or_else(|| unsupported(node, "a capture of a variable of this type"))?;
                if rep == Rep::None {
                    return Err(unsupported(node, "a capture of a variable of None"));
                }
                let cell = scope.inner.cells.contains(name);
                let unbound = scope
                    .inner
                    .funcs
                    .get(&range)
                    .and_then(|names| names.iter().find(|(found, _)| found == name))
                    .is_some_and(|(_, unbound)| *unbound);
                let value = if cell {
                    Captured::Cell(Place::Local(var))
                } else {
                    Captured::Value(Expr::Load {
                        place: Place::Local(var),
                        rep,
                        check: None,
                    })
                };
                let capture = ScopeCapture {
                    name: name.to_owned(),
                    rep,
                    cell,
                    unbound,
                    import: scope.imports.get(name).cloned(),
                };
                (value, capture)
            } else if let Some((index, outer)) = scope.capture(name) {
                let value = if outer.cell {
                    Captured::Outer(index)
                } else {
                    Captured::Value(Expr::Capture {
                        index,
                        rep: outer.rep,
                        check: None,
                    })
                };
                (value, outer.clone())
            } else {
                continue;
            };
            captured.push(value);
            captures.push(capture);
        }
        Ok((captured, captures))
    }

    /// The read `name` of a variable that the function that the lowering
    /// is in captures, and `None` for a name that it does not capture. The
    /// variable in a cell may change after the test that narrowed its type.
    pub(super) fn captured(&self, name: &ast::ExprName) -> Result<Option<Expr>, Error> {
        let id = name.id.as_str();
        let found = (self.scope.borrow().as_ref()).and_then(|scope| {
            let (index, capture) = scope.capture(id)?;
            Some((index, capture.clone()))
        });
        let Some((index, capture)) = found else {
            return Ok(None);
        };
        let read = Expr::Capture {
            index,
            rep: capture.rep,
            check: self.capture_check(name, &capture)?,
        };
        let read = match capture.cell {
            true => self.narrowed_place(name, read, "the variable", name.range())?,
            false => self.narrowed(name, read)?,
        };
        Ok(Some(read))
    }

    /// The site where `name`, the read of `capture`, raises `NameError`, and
    /// `None` when the read always finds a value.
    pub(super) fn capture_check(
        &self,
        name: &ast::ExprName,
        capture: &ScopeCapture,
    ) -> Result<Option<Check>, Error> {
        if !capture.unbound {
            return Ok(None);
        }
        let error = self.name_error_with(name, free_variable(name.id.as_str()))?;
        Ok(Some(Check {
            site: self.site(name.range()),
            error: Undefined::Hinted(Box::new(error)),
        }))
    }

    /// Returns `true` if the function that the lowering is in captures
    /// `name`, `false` otherwise.
    pub(super) fn captures(&self, name: &str) -> bool {
        self.scope
            .borrow()
            .as_ref()
            .is_some_and(|scope| scope.capture(name).is_some())
    }

    /// What `lower` gives in `scope`, and the scope after it, with the
    /// scope of the code around it back in its place.
    pub(super) fn in_scope<T>(
        &self,
        scope: Scope,
        lower: impl FnOnce() -> Result<T, Error>,
    ) -> (Scope, Result<T, Error>) {
        let outer = self.scope.replace(Some(scope));
        let result = lower();
        let inner = self.scope.replace(outer).expect("the scope of the code");
        (inner, result)
    }

    /// Refuses `func` at `node` as a value when it has `*args` or
    /// `**kwargs`, which the type of a function value does not have.
    pub(super) fn check_func_value(&self, node: &impl Ranged, func: FuncId) -> Result<(), Error> {
        if self.funcs.borrow().get(func).gathers() {
            return Err(unsupported(
                node,
                "a function with *args or **kwargs as a value",
            ));
        }
        Ok(())
    }

    /// The value of `named`, the class or the function that `read` gives.
    /// A name with more than one `def` has the function of the last `def`
    /// that ran.
    pub(super) fn named_value(&self, read: ast::ExprRef, named: Named) -> Result<Expr, Error> {
        let (current, defs) = match named {
            Named::Class(class) if self.has_value(class) => {
                let value = self.value_of_class(class, self.site(read.range()));
                return self.after(Binding::Class(class), read, value);
            }
            Named::Class(_) | Named::Classes => {
                return Err(unsupported(&read, "a class as a value"));
            }
            Named::Type { var, .. } => {
                let rep = self.vars.borrow().get(var).rep;
                return self.after(Binding::Global(var), read, load_global(var, rep));
            }
            Named::Func(func) => (None, vec![func]),
            Named::Redefined(current, defs) => (Some(current), defs),
        };
        for func in &defs {
            self.check_func_value(&read, *func)?;
        }
        let Some(current) = current else {
            let func = *defs.first().expect("a function of the module");
            let value = self.value_of(func);
            return self.after(Binding::Func(func), read, value);
        };
        let values: Vec<Expr> = defs.iter().map(|func| self.value_of(*func)).collect();
        let rep = values.first().expect("a name with defs").rep();
        if values.iter().any(|value| value.rep() != rep) {
            return Err(unsupported(&read, "a name whose functions have two types"));
        }
        // The read of the global raises `NameError` before any `def` of the
        // name runs.
        let load_current = || Expr::Load {
            place: Place::Global(current),
            rep: Rep::Int,
            check: None,
        };
        let mut values = values.into_iter().enumerate().rev();
        let (_, last) = values.next().expect("a name with defs");
        let value = values.fold(last, |else_, (place, value)| Expr::IfElse {
            cond: Box::new(Expr::Compare(
                Box::new(load_current()),
                vec![(
                    CmpOp::Eq,
                    Expr::Int(i32::try_from(place).expect("few defs")),
                )],
            )),
            then: Box::new(value),
            else_: Box::new(else_),
        });
        self.after(Binding::Global(current), read, value)
    }

    /// `value`, a function of the type `from`, as a function of the type
    /// `to`, which holds `value` and converts the arguments and the result
    /// of each call. A generic function of the prelude takes a function
    /// of uniform values, as `key` of `sorted` does. `None` when a parameter
    /// of `to` does not convert to the parameter of `from`, or when the
    /// result of `from` does not convert to the result of `to`.
    pub(super) fn adapt_func(&self, value: Expr, from: FuncTypeId, to: FuncTypeId) -> Option<Expr> {
        let known = self.func_adapters.borrow().get(&(from, to)).copied();
        let code = match known {
            Some(code) => code,
            None => {
                let (inner, outer) = (self.func_type_of(from), self.func_type_of(to));
                // A parameter that `to` leaves out takes the default that
                // the value holds.
                let first = inner.params.len() - inner.defaults;
                if outer.params.len() > inner.params.len()
                    || outer.params.len() < first
                    || outer.defaults > 0
                {
                    return None;
                }
                let wrapped = || Expr::Capture {
                    index: 0,
                    rep: Rep::Func(from),
                    check: None,
                };
                let defaults =
                    (inner.params.iter().enumerate().skip(outer.params.len())).map(|(i, rep)| {
                        Some(Expr::FuncDefault {
                            value: Box::new(wrapped()),
                            ty: from,
                            index: u32::try_from(inner.params.len() - 1 - i).ok()?,
                            rep: *rep,
                        })
                    });
                let args = (outer.params.iter().zip(&inner.params).enumerate())
                    .map(|(i, (outer, inner))| self.convert(param(i, *outer), *inner, Site::NONE))
                    .chain(defaults)
                    .collect::<Option<Vec<_>>>()?;
                let call = Expr::CallValue {
                    callee: Box::new(wrapped()),
                    args,
                    rep: inner.ret,
                    site: Site::NONE,
                    limit: Site::NONE,
                };
                let body = return_body(self.convert(call, outer.ret, Site::NONE)?, outer.ret);
                let code = self.reserve(outer.params.clone(), outer.ret);
                self.define_value(code, (to, ValueKind::Adapter), &[Rep::Func(from)], body);
                self.func_adapters.borrow_mut().insert((from, to), code);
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

    /// The function that gives a uniform value back, with a function of
    /// another type that [`Self::adapt_func`] adapts to `to` as a function
    /// of `to`. A container of the prelude holds uniform values, so a
    /// function with defaults goes in as it is and comes out as a function
    /// of the type of the items. A value that is not of `to` loses its
    /// adapters first, as [`Expr::Unwrap`] gives it, since the checker may
    /// give a value a type with more parameters than its adapter has. Its
    /// code waits for a later round, which knows every type of function.
    pub(super) fn func_normalizer(&self, to: FuncTypeId) -> FuncId {
        if let Some(func) = self.func_normalizers.borrow().get(&to) {
            return *func;
        }
        let func = self.reserve_quiet(vec![Rep::Uniform], Rep::Uniform);
        self.func_normalizers.borrow_mut().insert(to, func);
        self.define_later(
            func,
            false,
            |this| (this.func_types.borrow().list.len(), this.has_str_class()),
            move |this, (count, _)| Ok(this.func_normalizer_body(to, count)),
        );
        func
    }

    /// The code of [`Self::func_normalizer`] of `to`, for the first
    /// `count` types of function of the program.
    fn func_normalizer_body(&self, to: FuncTypeId, count: usize) -> Vec<Stmt> {
        let uniform = || param(0, Rep::Uniform);
        let of_to = || Stmt::If {
            cond: Expr::IsInstance {
                value: Box::new(uniform()),
                rep: Some(Rep::Func(to)),
                check: None,
            },
            then: vec![Stmt::Return(Some(uniform()))],
            else_: Vec::new(),
        };
        let mut body = vec![
            of_to(),
            Stmt::Assign {
                targets: vec![Place::Local(VarId::new(0))],
                value: Expr::Unwrap(Box::new(uniform())),
            },
            of_to(),
        ];
        // The class `str` in a container of functions is the class itself.
        if self.has_str_class()
            && let Some(adapted) = self.str_as_func(self.builtin_object("str"), to)
        {
            let str = self.uniform(self.builtin_object("str"));
            body.push(Stmt::If {
                cond: Expr::Is(Box::new(uniform()), Box::new(str)),
                then: vec![Stmt::Return(Some(Expr::Widen {
                    value: Box::new(adapted),
                    rep: Rep::Uniform,
                }))],
                else_: Vec::new(),
            });
        }
        for from in (0..count).map(FuncTypeId::new) {
            if self.holds(Rep::Func(to), Rep::Func(from)) {
                continue;
            }
            let value = Expr::Narrow {
                value: Box::new(uniform()),
                rep: Rep::Func(from),
            };
            let Some(adapted) = self.adapt_func(value, from, to) else {
                continue;
            };
            body.push(Stmt::If {
                cond: Expr::IsInstance {
                    value: Box::new(uniform()),
                    rep: Some(Rep::Func(from)),
                    check: None,
                },
                then: vec![Stmt::Return(Some(Expr::Widen {
                    value: Box::new(adapted),
                    rep: Rep::Uniform,
                }))],
                else_: Vec::new(),
            });
        }
        body.push(Stmt::Return(Some(uniform())));
        body
    }

    /// Returns `true` if a function may be a value of `shape`, `false`
    /// otherwise.
    pub(super) fn takes_function(&self, shape: &Shape) -> bool {
        match shape {
            Shape::Union(shapes) => shapes.iter().any(|shape| self.takes_function(shape)),
            Shape::Instance(class, _) if self.is_structural(class) => true,
            Shape::Instance(class, _) if self.is_protocol(class) => {
                self.protocol_builtins(class).contains(&Builtin::Function)
            }
            Shape::Instance(class, _) => self.is_object(class),
            Shape::Function(_)
            | Shape::BoundMethod(..)
            | Shape::Callable(..)
            | Shape::TypeVar(_)
            | Shape::Any
            | Shape::Other(_) => true,
            _ => false,
        }
    }

    /// The function that tells whether a uniform value is a function other
    /// than a bound method, as a `bool`. Its code waits for a later round,
    /// which knows every type of function.
    pub(super) fn is_function(&self) -> FuncId {
        if let Some(func) = self.is_function.get() {
            return func;
        }
        let func = self.reserve_quiet(vec![Rep::Uniform], Rep::Bool);
        self.is_function.set(Some(func));
        self.define_later(
            func,
            false,
            |this| this.func_types.borrow().list.len(),
            |_, count| {
                let value = || param(0, Rep::Uniform);
                let mut body = vec![Stmt::Assign {
                    targets: vec![Place::Local(VarId::new(0))],
                    value: Expr::Unwrap(Box::new(value())),
                }];
                body.extend((0..count).map(FuncTypeId::new).map(|ty| Stmt::If {
                    cond: Expr::IsInstance {
                        value: Box::new(value()),
                        rep: Some(Rep::Func(ty)),
                        check: None,
                    },
                    then: vec![Stmt::Return(Some(Expr::Not(Box::new(Expr::IsBound(
                        Box::new(value()),
                    )))))],
                    else_: Vec::new(),
                }));
                body.push(Stmt::Return(Some(Expr::Bool(false))));
                Ok(body)
            },
        );
        func
    }

    /// The value of `name`, which reads `method`, a `staticmethod`, in the
    /// body of its class. The value stands for the `staticmethod` object,
    /// and no other value of the function exists, since the lowering
    /// refuses a read of the function through the class.
    pub(super) fn staticmethod_value(
        &self,
        name: &ast::ExprName,
        method: Method<'a>,
    ) -> Result<Expr, Error> {
        let func = method.func();
        self.check_func_value(name, func)?;
        let mut known = self.staticmethods.borrow_mut();
        if !known.contains(&func) {
            known.push(func);
        }
        Ok(self.value_of(func))
    }

    /// Whether `value`, a function or a uniform value, is the one that
    /// [`Self::staticmethod_value`] gives for some `staticmethod`. The code
    /// of the test waits for a later round, which knows all of them.
    pub(super) fn is_staticmethod(&self, value: Expr) -> Expr {
        let func = self.is_staticmethod.get().unwrap_or_else(|| {
            let func = self.reserve_quiet(vec![Rep::Uniform], Rep::Bool);
            self.is_staticmethod.set(Some(func));
            self.define_later(
                func,
                false,
                |this| this.staticmethods.borrow().clone(),
                |this, known| {
                    let mut body = vec![Stmt::Assign {
                        targets: vec![Place::Local(VarId::new(0))],
                        value: Expr::Unwrap(Box::new(param(0, Rep::Uniform))),
                    }];
                    for func in known {
                        // A value with defaults exists after its first read.
                        let getter = this.value_getters.borrow().get(&func).copied();
                        let value = match getter {
                            Some(known) => load_global(known.var, Rep::Func(known.ty)),
                            None => this.value_of(func),
                        };
                        let value = (this.coerce(value, Rep::Uniform)).expect("a uniform value");
                        let mut test = Stmt::If {
                            cond: Expr::Is(Box::new(param(0, Rep::Uniform)), Box::new(value)),
                            then: vec![Stmt::Return(Some(Expr::Bool(true)))],
                            else_: Vec::new(),
                        };
                        if let Some(known) = getter {
                            test = Stmt::If {
                                cond: Expr::Bound(Binding::Global(known.var)),
                                then: vec![test],
                                else_: Vec::new(),
                            };
                        }
                        body.push(test);
                    }
                    body.push(Stmt::Return(Some(Expr::Bool(false))));
                    Ok(body)
                },
            );
            func
        });
        let value = (self.coerce(value, Rep::Uniform)).expect("a uniform value");
        generated_call(func, vec![value], Rep::Bool, Site::NONE)
    }

    /// `value`, which goes to the attribute of a class at `node`. A read of
    /// the attribute in CPython gives the function of a `staticmethod`, and
    /// not the object that the attribute holds, so such a value stops the
    /// program.
    pub(super) fn not_staticmethod<N: HasType + Ranged>(
        &self,
        node: &N,
        value: Expr,
    ) -> Result<Expr, Error> {
        let rep = value.rep();
        let may_be = rep.func().is_some()
            || rep == Rep::Uniform
                && expr_shape(self.model(), node).is_none_or(|shape| self.takes_function(&shape));
        if !may_be || self.in_prelude() {
            return Ok(value);
        }
        let mut stmts = Vec::new();
        let held = self.hold(&mut stmts, value);
        stmts.push(Stmt::If {
            cond: self.is_staticmethod(read(held)),
            then: vec![self.raise_stmt(
                Class::Limit,
                Some(Expr::Str("a staticmethod in an attribute".to_owned())),
                self.site(node.range()),
            )],
            else_: Vec::new(),
        });
        Ok(Expr::block(stmts, read(held)))
    }

    /// The type of the value of a bound method of `func`, which takes the
    /// parameters after `self`, and `None` for a function without `self`.
    pub(super) fn bound_type(&self, func: FuncId) -> Option<FuncTypeId> {
        let (params, ret) = {
            let funcs = self.funcs.borrow();
            let sig = funcs.get(func);
            (sig.params.get(1..)?.to_vec(), sig.ret)
        };
        Some(self.func_type(params, ret))
    }

    /// The value of `attr`, a read of `method` on `object`, an object of
    /// `class`, as a bound method.
    pub(super) fn bound_method(
        &self,
        attr: &ast::ExprAttribute,
        object: Expr,
        class: ClassId,
        method: Method<'a>,
    ) -> Result<Expr, Error> {
        let builtin = match expr_shape(self.model(), attr) {
            Some(Shape::BoundMethod(_, def)) if self.copy_file(class).is_some() => {
                self.bound_builtin(class, &def)
            }
            _ => None,
        };
        if builtin.is_none() {
            self.check_bound(attr, class, method)?;
        }
        let text = format!(
            "'NoneType' object has no attribute '{}'",
            self.attr_name(attr)
        );
        let object = match self.not_none(object, text, attr) {
            object if let Rep::ObjectOrNone(class) = object.rep() => Expr::Narrow {
                value: Box::new(object),
                rep: Rep::Object(class),
            },
            object => object,
        };
        Ok(match builtin {
            Some(ty) => self.bind_method_as(object, class, method, (ty, ValueKind::BuiltinMethod)),
            None => self.bind_method(object, class, method),
        })
    }

    /// The type of the value of the method `def` of an object of `class`, a
    /// class of the prelude, which takes the parameters after `self`.
    /// `None` when the method of the prelude does not take each argument
    /// that the stub, where the checker finds `def`, says that the method
    /// takes.
    pub(super) fn bound_builtin(&self, class: ClassId, def: &DefId) -> Option<FuncTypeId> {
        if def.name == "__next__" && self.is_iterator(class) {
            return Some(self.next_type());
        }
        // The others may give `NotImplemented`, or have more than one form.
        if is_special(&def.name) && def.name != "__contains__" {
            return None;
        }
        let method =
            (self.method(class, &def.name)).filter(|method| method.kind == MethodKind::Instance)?;
        if params_of(method.def).any(|param| param.kind == ParamKind::KeywordOnly) {
            return None;
        }
        let funcs = self.funcs.borrow();
        let sig = funcs.get(method.func?);
        if sig.gathers() {
            return None;
        }
        let defaults = sig.trailing_optional();
        let (params, ret) = (sig.params.get(1..)?.to_vec(), sig.ret);
        drop(funcs);
        if self.copy_file(class) != Some(def.file) && !self.takes_as_stub(def, &params, ret) {
            return None;
        }
        // In the program, an `int` may be a `bool`, so it is a uniform value.
        let seen = |rep| match rep {
            Rep::Int => Rep::Uniform,
            rep => rep,
        };
        let params = params.into_iter().map(seen).collect();
        Some(self.func_type_with(params, seen(ret), defaults))
    }

    /// Returns `true` if a function with `params` and `ret` takes each
    /// argument that `def`, a method of a stub, takes, and gives what it
    /// gives, `false` otherwise.
    fn takes_as_stub(&self, def: &DefId, params: &[Rep], ret: Rep) -> bool {
        let stub = Loaded::new(self.model().db(), def.file);
        let Some(node) = def_at(stub.module.suite(), def.range) else {
            return false;
        };
        let Some(info) = function_info(&stub.model, node) else {
            return false;
        };
        let fits = |(param, rep): (&CheckerParam, &Rep)| match &param.shape {
            Shape::Instance(class, _) if self.is_object(class) => *rep == Rep::Uniform,
            shape => primitive_rep(shape) == Some(*rep),
        };
        node.decorator_list.is_empty()
            && params_of(node).all(|param| !param.kind.gathers() && param.default().is_none())
            && info.params.len() == params.len() + 1
            && info.params.iter().skip(1).zip(params).all(fits)
            && match &info.ret {
                Shape::None => ret == Rep::None,
                shape => primitive_rep(shape) == Some(ret),
            }
    }

    /// `method` bound to `object`, an object of `class` or of a class that
    /// descends from it. Its code calls the slot of the method, which finds
    /// the method of the exact class of the object, as CPython binds it on
    /// the read. The value holds the object and the number of the name of
    /// the method, which tell whether two bound methods are equal.
    pub(super) fn bind_method(&self, object: Expr, class: ClassId, method: Method<'a>) -> Expr {
        let ty = (self.bound_type(self.method_slot(class, method))).expect("a method has self");
        self.bind_method_as(object, class, method, (ty, ValueKind::Bound))
    }

    /// [`Self::bind_method`], as a value of the type `ty` and of the kind
    /// `kind`.
    fn bind_method_as(
        &self,
        object: Expr,
        class: ClassId,
        method: Method<'a>,
        (ty, kind): (FuncTypeId, ValueKind),
    ) -> Expr {
        let slot = self.method_slot(class, method);
        let FuncType {
            params,
            ret,
            defaults,
        } = self.func_type_of(ty);
        let defaults = if defaults == 0 {
            Vec::new()
        } else {
            let sig = self.funcs.borrow().get(method.func()).clone();
            ((0..sig.params.len()).rev().zip(params.iter().rev()))
                .take(defaults)
                .map(|(param, rep)| {
                    let value = self.literal_default(&sig, param);
                    (self.coerce(value, *rep)).expect("a default of the parameter")
                })
                .collect()
        };
        let known = self.bound_methods.borrow().get(&slot).copied();
        let code = match known {
            Some(code) => code,
            None => {
                let object = Expr::Capture {
                    index: 0,
                    rep: Rep::Object(class),
                    check: None,
                };
                let (inner, inner_ret) = {
                    let funcs = self.funcs.borrow();
                    let sig = funcs.get(slot);
                    (sig.params.clone(), sig.ret)
                };
                let args = std::iter::once(object)
                    .chain(
                        (params.iter().zip(inner.iter().skip(1)).enumerate())
                            .map(|(i, (outer, inner))| self.as_rep(param(i, *outer), *inner)),
                    )
                    .collect();
                // The method checks the limit of the recursion and has the
                // frame of its code.
                let call = Expr::Call {
                    func: slot,
                    args,
                    order: None,
                    rep: inner_ret,
                    site: None,
                    check: None,
                };
                let call = self.coerce(call, ret).expect("a result of the method");
                let code = self.reserve(params, ret);
                let captures = [Rep::Object(class), Rep::Int];
                let body = return_body(call, ret);
                self.define_value(code, (ty, kind), &captures, body);
                self.bound_methods.borrow_mut().insert(slot, code);
                code
            }
        };
        let object = self
            .coerce(object, Rep::Object(class))
            .expect("an object of the class or of a subclass");
        let name = {
            let mut names = self.method_names.borrow_mut();
            let next = i32::try_from(names.len()).expect("fewer than 2^31 names");
            *names.entry(method.def.name.to_string()).or_insert(next)
        };
        Expr::Closure {
            func: code,
            ty,
            captures: Some(vec![
                Captured::Value(object),
                Captured::Value(Expr::Int(name)),
            ]),
            defaults,
        }
    }

    /// The type of the value of the `__next__` of an iterator of the prelude
    /// or of a value of `Iterator`, whose item is a value of any type, as
    /// that of a method of a generic class.
    pub(super) fn next_type(&self) -> FuncTypeId {
        self.func_type(Vec::new(), Rep::Uniform)
    }

    /// The `__next__` of `object` as a value, and `None` when `object` is no
    /// iterator of the prelude.
    pub(super) fn bind_next(&self, object: Expr) -> Option<Expr> {
        let class = (object.rep().class()).filter(|&class| self.is_iterator(class))?;
        let method = self.method(class, "__next__")?;
        let kind = (self.next_type(), ValueKind::BuiltinMethod);
        Some(self.bind_method_as(object, class, method, kind))
    }

    /// Refuses `attr`, a read of `method` of `class` as a value, when the
    /// bound method takes what a value of a function does not, or when the
    /// object is not an object of a class of the program.
    pub(super) fn check_bound(
        &self,
        attr: &impl Ranged,
        class: ClassId,
        method: Method<'a>,
    ) -> Result<(), Error> {
        let program =
            self.copy_file(class).is_none() && self.classes.borrow().get(class).statement.is_some();
        if !program {
            return Err(unsupported(attr, "a method of this type as a value"));
        }
        let plain = method.kind == MethodKind::Instance
            && (!is_special(&method.def.name) || method.def.name.as_str() == "__next__")
            && params_of(method.def)
                .all(|param| param.kind.takes_position() && param.default().is_none())
            && !self.is_int_enum(class)
            && !self.is_str_enum(class);
        if !plain {
            return Err(unsupported(attr, "a method of this kind as a value"));
        }
        Ok(())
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
        let item = item.map(|item| self.value_item(item));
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
    fn value_item(&self, item: Shape) -> Shape {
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

    /// The type of the value of `func`, a function of the module, which
    /// holds the defaults of its last parameters.
    pub(super) fn value_type(&self, func: FuncId) -> FuncTypeId {
        let (params, ret, defaults) = {
            let funcs = self.funcs.borrow();
            let sig = funcs.get(func);
            (sig.params.clone(), sig.ret, sig.trailing_defaults())
        };
        self.func_type_with(params, ret, defaults)
    }

    /// The value of `func`, a function of the module, whose code calls the
    /// function with the arguments of the call of the value.
    pub(super) fn value_of(&self, func: FuncId) -> Expr {
        let (params, ret) = {
            let funcs = self.funcs.borrow();
            let sig = funcs.get(func);
            (sig.params.clone(), sig.ret)
        };
        let ty = self.value_type(func);
        let code = *self.values.borrow_mut().entry(func).or_insert_with(|| {
            let args = (params.iter())
                .enumerate()
                .map(|(i, rep)| param(i, *rep))
                .collect();
            // The function of the module checks the limit of the recursion
            // and has the frame of its code.
            let call = Expr::Call {
                func,
                args,
                order: None,
                rep: ret,
                site: None,
                check: None,
            };
            let body = return_body(call, ret);
            let code = self.reserve(params, ret);
            self.define_value(code, (ty, ValueKind::Plain), &[], body);
            code
        });
        let defaults = self.func_type_of(ty).defaults;
        if defaults == 0 {
            return Expr::Closure {
                func: code,
                ty,
                captures: None,
                defaults: Vec::new(),
            };
        }
        // The value holds the defaults, which the `def` gives before any
        // read of the value, and the one value keeps `f is f` true until
        // the `def` runs again.
        let known = self.value_getters.borrow().get(&func).copied();
        let getter = known.map_or_else(
            || {
                let getter = self.reserve(Vec::new(), Rep::Func(ty));
                let value = self.value_with_defaults(func, code, ty);
                let var = self.define_lazy_global(getter, Rep::Func(ty), value);
                let value = ValueGetter {
                    getter,
                    var,
                    code,
                    ty,
                };
                self.value_getters.borrow_mut().insert(func, value);
                getter
            },
            |known| known.getter,
        );
        generated_call(getter, Vec::new(), Rep::Func(ty), Site::NONE)
    }

    /// A new value of `func`, a function of the module, whose code is
    /// `code`, with the defaults that the last `def` of it gave.
    fn value_with_defaults(&self, func: FuncId, code: FuncId, ty: FuncTypeId) -> Expr {
        let count = self.func_type_of(ty).defaults;
        let funcs = self.funcs.borrow();
        let sig = funcs.get(func);
        let defaults = (sig.fills.iter().zip(&sig.params).rev().take(count))
            .map(|(fill, rep)| fill.load(*rep).expect("a default"))
            .collect();
        Expr::Closure {
            func: code,
            ty,
            captures: Some(Vec::new()),
            defaults,
        }
    }

    /// The call that the `def` of `func`, a function of the module with
    /// defaults, makes after it gives the defaults. When the program reads
    /// the function as a value, the call makes a new value with the new
    /// defaults, as each run of a `def` makes a new function. Its code
    /// waits for a later round, which knows whether the program reads the
    /// value.
    pub(super) fn value_refresher(&self, func: FuncId) -> Expr {
        let known = self.value_refreshers.borrow().get(&func).copied();
        let refresher = known.unwrap_or_else(|| {
            let refresher = self.reserve_quiet(Vec::new(), Rep::None);
            self.value_refreshers.borrow_mut().insert(func, refresher);
            self.define_later(
                refresher,
                false,
                move |this| this.value_getters.borrow().get(&func).copied(),
                move |this, known| {
                    let Some(ValueGetter { var, code, ty, .. }) = known else {
                        return Ok(Vec::new());
                    };
                    Ok(vec![Stmt::Assign {
                        targets: vec![Place::Global(var)],
                        value: this.value_with_defaults(func, code, ty),
                    }])
                },
            );
            refresher
        });
        generated_call(refresher, Vec::new(), Rep::None, Site::NONE)
    }
}

/// The captures of the code of a scope with `captures`.
fn captures_of(captures: &[ScopeCapture]) -> Vec<Capture> {
    (captures.iter())
        .map(|capture| Capture {
            rep: capture.rep,
            cell: capture.cell,
        })
        .collect()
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

/// The function that `suite` defines, itself or in a class, at `range`, the
/// range of the statement or of its name.
fn def_at(suite: &[ast::Stmt], range: TextRange) -> Option<&ast::StmtFunctionDef> {
    suite.iter().find_map(|stmt| match stmt {
        _ if !stmt.range().contains_range(range) => None,
        ast::Stmt::FunctionDef(def) => Some(def),
        ast::Stmt::ClassDef(class) => def_at(&class.body, range),
        _ => None,
    })
}

/// The rep in the prelude of a value of `shape`, an `int`, a `bool` or a
/// `str`, and `None` for another shape.
fn primitive_rep(shape: &Shape) -> Option<Rep> {
    Some(match shape {
        Shape::Int => Rep::Int,
        Shape::Bool => Rep::Bool,
        Shape::Str => Rep::Str,
        _ => return None,
    })
}

/// The body of a function of `ret` that gives `value`. A function of
/// `None` runs `value` and gives `None`.
pub(super) fn return_body(value: Expr, ret: Rep) -> Vec<Stmt> {
    match ret {
        Rep::None => vec![Stmt::Expr(value), Stmt::Return(None)],
        _ => vec![Stmt::Return(Some(value))],
    }
}

/// The name of each parameter of `lambda`, which takes positional
/// arguments alone, without defaults.
fn lambda_params(lambda: &ast::ExprLambda) -> Result<Vec<&ast::Identifier>, Error> {
    let Some(parameters) = lambda.parameters.as_deref() else {
        return Ok(Vec::new());
    };
    if parameters.vararg.is_some()
        || parameters.kwarg.is_some()
        || !parameters.posonlyargs.is_empty()
        || !parameters.kwonlyargs.is_empty()
    {
        return Err(unsupported(parameters, "these parameters"));
    }
    Ok(parameters
        .args
        .iter()
        .map(|param| &param.parameter.name)
        .collect())
}
