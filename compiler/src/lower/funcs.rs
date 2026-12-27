//! The table of the functions of the module: the number that each one takes, its
//! body, and the queue of the ones still to lower.

use std::collections::HashMap;

use ruff_python_ast as ast;
use ruff_text_size::Ranged;

use super::around::qualified_name;
use super::doctest::DoctestScope;
use super::flow::{Bindings, always_returns};
use super::modules::Known;
use super::params::{Fill, Sig, params_of};
use super::scope::{Locals, Scope};
use super::shapes::{DefId, Shape, expr_shape, function_info};
use super::{Lowering, unsupported};
use crate::cpython::Class;
use crate::ir::{
    Capture, ClassId, Expr, Func, FuncId, FuncTypeId, ModuleId, Rep, Stmt, ValueKind, Var,
};
use crate::{Docstring, Error};

#[derive(Default)]
pub(super) struct Funcs<'a, 'db> {
    pub(super) ids: HashMap<DefId, FuncId>,
    pub(super) sigs: Vec<Sig<'a, 'db>>,
    /// [`Func::ordered`] of each function, by its id.
    pub(super) ordered: Vec<Option<ModuleId>>,
    /// Whether a call of the function may raise, by the id of the function.
    pub(super) raises: Vec<bool>,
}

impl<'a, 'db> Funcs<'a, 'db> {
    pub(super) fn get(&self, id: FuncId) -> &Sig<'a, 'db> {
        self.sigs.get(id.index()).expect("a function of the module")
    }

    /// Adds the function of `def` to the end of the queue of the lowering.
    pub(super) fn add(&mut self, def: DefId, sig: Sig<'a, 'db>) -> FuncId {
        let id = self.add_generated(sig, true);
        self.ids.insert(def, id);
        id
    }

    /// Adds a function that no `def` of the program names, which may raise
    /// when `raises` is `true`.
    pub(super) fn add_generated(&mut self, sig: Sig<'a, 'db>, raises: bool) -> FuncId {
        let id = FuncId::new(self.sigs.len());
        self.sigs.push(sig);
        self.ordered.push(None);
        self.raises.push(raises);
        id
    }
}

impl<'a, 'db> Lowering<'a, 'db> {
    /// The body of the function, lowered in its own scope and in its file,
    /// with the reps of its type variables, together with `true` if the code
    /// has an instruction of the prelude that may raise, `false` otherwise.
    pub(super) fn func(&self, id: FuncId) -> (Result<Func, Error>, bool) {
        let sig = self.funcs.borrow().get(id).clone();
        let context = self.context_in(sig.unit, sig.types.clone(), sig.ops.clone());
        let (func, context) = self.entering(context, || self.func_of(&sig));
        (sig.unit.name_file(func), context.raises.get())
    }

    pub(super) fn func_of(&self, sig: &Sig<'a, 'db>) -> Result<Func, Error> {
        let def = sig.def.expect("a function with a def");
        let (mut scope, bindings) = self.def_scope(
            def,
            sig.cls.is_some(),
            (&sig.params, sig.rest_items),
            sig.ret,
            Vec::new(),
        );
        // `cls` is a local without a variable, and `class_of_cls` reads it.
        if let Some(class) = sig.cls {
            let cls = params_of(def).next().expect("a classmethod has cls");
            let name = cls.name().to_string();
            scope.locals.insert(name.clone());
            scope.cls = Some((name, class));
        }
        scope.doctest = sig.doctest.map(|docstring| DoctestScope {
            owner: docstring.owner.clone(),
            example: None,
        });
        scope.frame = self.prelude_frame(def);
        scope.not_implemented = sig.declared.is_some();
        scope.items = match sig.rest_items {
            Some((first, count)) => Some(self.items(def, &sig.params, (first, count))?),
            None => None,
        };
        *self.context.scope.borrow_mut() = Some(scope);
        if (self.context.scope.borrow().as_ref())
            .and_then(|scope| scope.items.as_ref())
            .is_some_and(|items| items.tuple)
        {
            self.declare_rest_tuple(def)?;
        }
        let body = self.def_body(def, &bindings, sig.ret, sig.doctest)?;
        let rest = self.rest_tuple(sig);
        let body = rest.into_iter().chain(body).collect();
        let scope = self
            .context
            .scope
            .take()
            .expect("the scope of the function");
        let frame = !self.in_prelude() || scope.frame.is_some();
        let (vars, body) = match scope.yields {
            Some(yields) => {
                let name = qualified_name(self.context.unit.get().suite, def);
                self.generator_maker(name, (scope, body), (&sig.params, sig.ret), yields)
            }
            None => (scope.vars.vars.list, body),
        };
        Ok(Func::new(frame, sig.params.len(), vars, sig.ret, body))
    }

    /// The code of `def`, whose result has `ret`, in the scope of its body,
    /// which `bindings` gives. The body of a function of a docstring runs
    /// the examples of `doctest`.
    pub(super) fn def_body(
        &self,
        def: &'a ast::StmtFunctionDef,
        bindings: &Bindings<'a>,
        ret: Rep,
        doctest: Option<&'a Docstring>,
    ) -> Result<Vec<Stmt>, Error> {
        let yields = match doctest {
            Some(_) => None,
            None => self.yields_of(def)?,
        };
        if let Some(scope) = self.context.scope.borrow_mut().as_mut() {
            scope.yields = yields;
        }
        self.declare_local_imports(bindings)?;
        self.declare_vars(bindings)?;
        self.declare_cells(def)?;
        let mut body = match doctest {
            Some(docstring) => self.doctest_body(def, docstring)?,
            None => self.body(&def.body)?,
        };
        // The checker gives `Never` to a name in code that it sees as
        // unreachable, which may still run, so a call of `assert_never`, of
        // `exit` or of `quit` counts there by its name, and any other call
        // counts when the checker types the call `Never` and not its callee.
        let never = |expr: &ast::Expr| {
            let ast::Expr::Call(call) = expr else {
                return false;
            };
            self.member_of(Known::Typing, &call.func)
                .is_some_and(|(_, member)| member == "assert_never")
                || matches!(
                    self.builtin_name(&call.func).as_deref(),
                    Some("exit" | "quit")
                )
                || expr_shape(self.model(), call) == Some(Shape::Never)
                    && expr_shape(self.model(), &*call.func) != Some(Shape::Never)
        };
        // An `__exit__` of `None` never keeps an exception of the body from
        // going on.
        // The value of a protocol is an object of a class of the program
        // that satisfies it.
        let suppresses = |w: &ast::StmtWith| {
            !w.items.iter().all(|item| {
                let node = &item.context_expr;
                let classes = match self.protocol_of(node) {
                    Some(protocol) => self.satisfying(&protocol),
                    None => (expr_shape(self.model(), node))
                        .and_then(|shape| self.class_of_shape(&shape))
                        .into_iter()
                        .collect(),
                };
                !classes.is_empty()
                    && classes.iter().all(|&class| {
                        self.method(class, "__exit__").is_some_and(|exit| {
                            exit.def
                                .returns
                                .as_deref()
                                .is_some_and(ast::Expr::is_none_literal_expr)
                        })
                    })
            })
        };
        if ret != Rep::None && yields.is_none() && !always_returns(&def.body, &never, &suppresses) {
            // The rep of a union without `None` holds `None` too.
            let none = function_info(self.model(), def)
                .filter(|info| self.takes_none(&info.ret))
                .and_then(|_| self.coerce(Expr::None, ret));
            body.push(match none {
                Some(none) => Stmt::Return(Some(none)),
                // typeshed says that the function gives a value, as the
                // comment at the end of `hsv_to_rgb` does.
                None if self.context.unit.get().library.is_some() => {
                    let text = format!("{} of the library ended without a return", def.name);
                    self.raise_stmt(
                        Class::Limit,
                        Some(Expr::Str(text)),
                        self.site(def.name.range()),
                    )
                }
                None => {
                    return Err(unsupported(
                        &def.name,
                        "a function that may end without a return",
                    ));
                }
            });
        }
        Ok(body)
    }

    /// A function that the compiler writes, without a frame in a
    /// traceback, with a parameter of each rep of `params` and the code of
    /// `body`, which reads the parameters as the first locals.
    pub(super) fn generated(&self, params: Vec<Rep>, ret: Rep, body: Vec<Stmt>) -> FuncId {
        let id = self.reserve(params, ret);
        self.define(id, false, body);
        id
    }

    /// [`Self::generated`] whose code `lower` gives in a scope of its own,
    /// where each hidden variable that the code needs is a local of the
    /// function.
    pub(super) fn generated_in_scope(
        &self,
        params: Vec<Rep>,
        ret: Rep,
        lower: impl FnOnce() -> Result<Vec<Stmt>, Error>,
    ) -> Result<FuncId, Error> {
        let (locals, body) = self.in_own_scope(params.clone(), ret, lower);
        let body = body?;
        let id = self.reserve(params, ret);
        self.define_with(id, false, &locals, body);
        Ok(id)
    }

    /// What `lower` gives in the scope of a function with a parameter of
    /// each rep of `params` and a result of `ret`, together with the rep of
    /// each local that it adds after the parameters.
    pub(super) fn in_own_scope<T>(
        &self,
        params: Vec<Rep>,
        ret: Rep,
        lower: impl FnOnce() -> Result<T, Error>,
    ) -> (Vec<Rep>, Result<T, Error>) {
        let count = params.len();
        let mut vars = Locals::default();
        for rep in &params {
            vars.add_unnamed(*rep);
        }
        let scope = Scope::function(String::new(), count, ret, vars, Vec::new(), Vec::new());
        let (scope, value) = self.in_scope(scope, lower);
        let locals = (scope.vars.vars.list.iter().skip(count))
            .map(|var| var.rep)
            .collect();
        (locals, value)
    }

    /// A function that the compiler writes, with a parameter of each rep of
    /// `params`, whose code [`Self::define`] gives later. The code may call
    /// the function.
    pub(super) fn reserve(&self, params: Vec<Rep>, ret: Rep) -> FuncId {
        let fills = params.iter().map(|_| Fill::Required).collect();
        self.reserve_with(params, ret, fills, true)
    }

    /// [`Self::reserve`] of a function that never raises.
    pub(super) fn reserve_quiet(&self, params: Vec<Rep>, ret: Rep) -> FuncId {
        let fills = params.iter().map(|_| Fill::Required).collect();
        self.reserve_with(params, ret, fills, false)
    }

    /// [`Self::reserve`] of a function with the fill of each parameter in
    /// `fills`, which may raise when `raises` is `true`.
    pub(super) fn reserve_with(
        &self,
        params: Vec<Rep>,
        ret: Rep,
        fills: Vec<Fill>,
        raises: bool,
    ) -> FuncId {
        self.funcs.borrow_mut().add_generated(
            Sig::new(self.context.unit.get(), None, (params, fills, ret)),
            raises,
        )
    }

    /// Gives `id`, a function of [`Self::reserve`], the code of `body`,
    /// which reads the parameters as the first locals. A function with a
    /// `frame` has a frame in a traceback, from the sites of its code.
    pub(super) fn define(&self, id: FuncId, frame: bool, body: Vec<Stmt>) {
        self.define_with(id, frame, &[], body);
    }

    /// [`Self::define`] of a function with a local of each rep of
    /// `locals` after the parameters.
    pub(super) fn define_with(&self, id: FuncId, frame: bool, locals: &[Rep], body: Vec<Stmt>) {
        let func = self.func_of_sig(id, frame, locals, body);
        self.lowered.borrow_mut().insert(id.index(), func);
    }

    /// [`Self::define`] of the code of a value of the type of function
    /// `ty`, without a frame, which captures a value of each rep of
    /// `captures`.
    pub(super) fn define_value(
        &self,
        id: FuncId,
        (ty, kind): (FuncTypeId, ValueKind),
        captures: &[Rep],
        body: Vec<Stmt>,
    ) {
        let func = Func {
            value: Some(ty),
            kind,
            captures: (captures.iter())
                .map(|rep| Capture {
                    rep: *rep,
                    cell: false,
                })
                .collect(),
            ..self.func_of_sig(id, false, &[], body)
        };
        self.lowered.borrow_mut().insert(id.index(), func);
    }

    /// `code`, which the lowering made for `id`, a function that it already
    /// reserved. A caller may drop the error along with the code that calls
    /// the function, so on an error the function gets code that never runs,
    /// and `forget` takes it out of the table that gives it to a later call.
    pub(super) fn or_abandon<T>(
        &self,
        id: FuncId,
        code: Result<T, Error>,
        forget: impl FnOnce(),
    ) -> Result<T, Error> {
        if code.is_err() {
            forget();
            self.define(id, false, vec![Stmt::Unreachable]);
        }
        code
    }

    /// Makes `id`, a function of [`Self::reserve`], call `target` in its
    /// place.
    pub(super) fn alias(&self, id: FuncId, target: FuncId) {
        let func = Func {
            alias: Some(target),
            ..self.func_of_sig(id, false, &[], Vec::new())
        };
        self.lowered.borrow_mut().insert(id.index(), func);
    }

    /// The function `id` with `body`, whose variables are its parameters,
    /// from its signature, and a local of each rep of `locals`.
    pub(super) fn func_of_sig(
        &self,
        id: FuncId,
        frame: bool,
        locals: &[Rep],
        body: Vec<Stmt>,
    ) -> Func {
        let sig = self.funcs.borrow().get(id).clone();
        let params = sig.params.iter().map(|rep| (rep, false));
        let vars = params
            .chain(locals.iter().map(|rep| (rep, true)))
            .map(|(rep, hidden)| Var {
                rep: *rep,
                flagged: false,
                ordered: None,
                cell: None,
                hidden,
            })
            .collect();
        Func::new(frame, sig.params.len(), vars, sig.ret, body)
    }

    /// Lowers the functions of the queue after the ones in `funcs`. The
    /// lowering of a function may declare another one, which goes to the
    /// end of the queue.
    /// A function that the compiler writes and has no code yet, as the
    /// function of a slot, keeps its place with an empty function until
    /// the code comes. Returns `true` if a function of `funcs` is new or has
    /// new code, `false` otherwise.
    pub(super) fn lower_queue(&self, funcs: &mut Vec<Func>) -> Result<bool, Error> {
        let mut worked = false;
        for (i, func) in funcs.iter_mut().enumerate() {
            if let Some(lowered) = self.lowered.borrow_mut().remove(&i) {
                *func = lowered;
                worked = true;
            }
        }
        while funcs.len() < self.funcs.borrow().sigs.len() {
            let id = FuncId::new(funcs.len());
            let lowered = self.lowered.borrow_mut().remove(&id.index());
            let has_def = self.funcs.borrow().get(id).def.is_some();
            funcs.push(match lowered {
                Some(func) => func,
                None if has_def => self.func(id).0?,
                None => Func::new(false, 0, Vec::new(), Rep::None, Vec::new()),
            });
            worked = true;
        }
        Ok(worked)
    }

    /// Makes the function that gives the `repr` of a `str` and of an object
    /// of each class in `classes`, which the `repr` of a uniform value
    /// calls, and returns the one of the `str`. A class whose `repr` needs
    /// the `repr` of a function gets none, and the `repr` of a uniform
    /// value stops the program for its object.
    pub(super) fn uniform_reprs(
        &self,
        classes: std::ops::Range<usize>,
    ) -> Result<Option<FuncId>, Error> {
        for class in classes.map(ClassId::new) {
            if self.has_repr(class) {
                self.class_conversion(class, true);
            }
        }
        self.prelude_named("str", "repr_of")
    }

    /// A function that the compiler writes, as [`Self::generated`] does,
    /// whose code never raises.
    pub(super) fn quiet(&self, params: Vec<Rep>, ret: Rep, body: Vec<Stmt>) -> FuncId {
        let func = self.reserve_quiet(params, ret);
        self.define(func, false, body);
        func
    }
}
