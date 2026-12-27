//! Calls with `*xs` or `**d`, whose arguments bind to the parameters when
//! the call runs, as CPython binds them.

use std::mem::take;

use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextSize};

use super::build::{generated_call, param, read, widen};
use super::class::{Key, Method, MethodKind};
use super::params::{ParamKind, Sig, params_of};
use super::prelude_class::PreludeClass;
use super::{Error, Lowering, unsupported};
use crate::ir::{Expr, FuncId, Place, Rep, Site, Stmt, VarId};

/// A parameter that `bind` of the prelude binds.
pub(super) struct Bound {
    pub(super) name: String,
    pub(super) kind: ParamKind,
    /// The value that the parameter takes without an argument, and `None`
    /// for a required one, or for `*args` and `**kwargs`.
    pub(super) default: Option<Expr>,
    pub(super) rep: Rep,
}

/// Returns `true` if `call` has a `*xs` or a `**d`, whose arguments the
/// compiler does not know, `false` otherwise.
pub(super) fn unpacks(call: &ast::ExprCall) -> bool {
    call.arguments.args.iter().any(ast::Expr::is_starred_expr)
        || call
            .arguments
            .keywords
            .iter()
            .any(|keyword| keyword.arg.is_none())
}

impl<'a> Lowering<'a, '_> {
    /// `call` of `func`, a function of the module, a `staticmethod` or a
    /// method through its class, with a `*xs` or a `**d`, whose binder
    /// takes the arguments.
    pub(super) fn run_time_call(&self, call: &ast::ExprCall, func: FuncId) -> Result<Expr, Error> {
        let sig = self.funcs.borrow().get(func).clone();
        if sig.def.is_none() || sig.unit.prelude().is_some() {
            return Err(unsupported(call, "a call with these arguments"));
        }
        let site = self.site(call.range());
        let mut stmts = Vec::new();
        let name = self.full_name(&sig);
        let (positional, kw) =
            self.run_time_arguments(call, &mut stmts, &|| Expr::Str(name.clone()), site)?;
        let args = vec![positional, read(kw)];
        Ok(Expr::block(
            stmts,
            generated_call(self.binder(func, false), args, sig.ret, site),
        ))
    }

    /// `call` of `method`, a method of the program, with `receiver` as
    /// `self` and a `*xs` or a `**d`. The object runs before the arguments.
    /// With `dispatch`, the call goes to the binder of the method of the
    /// exact class of the object, whose name and defaults may differ from
    /// the ones of `method`, and without it to the binder of `method`, as
    /// `super()` calls it.
    pub(super) fn run_time_method_call(
        &self,
        call: &ast::ExprCall,
        receiver: Expr,
        method: Method<'a>,
        dispatch: bool,
    ) -> Result<Expr, Error> {
        let func = method.func();
        let sig = self.funcs.borrow().get(func).clone();
        if method.kind != MethodKind::Instance || sig.unit.prelude().is_some() {
            return Err(unsupported(call, "a call with these arguments"));
        }
        let site = self.site(call.range());
        let mut stmts = Vec::new();
        let object = self.hold(&mut stmts, receiver);
        type Name = Box<dyn Fn() -> Expr>;
        let (name, binder, receiver): (Name, _, _) = match object.1 {
            Rep::Object(class) if dispatch => {
                let key = method.def.name.to_string();
                let named = self.slot(
                    class,
                    Key::Name(key.clone()),
                    vec![object.1],
                    Rep::Str,
                    Vec::new(),
                );
                let (lists, dicts) = self.binder_lists();
                let params = vec![object.1, lists, dicts];
                let binder = self.slot(class, Key::Binder(key), params, sig.ret, Vec::new());
                // Only an argument by name reads the name, and each of them
                // reads the one that the object gives once.
                let held = (!call.arguments.keywords.is_empty()).then(|| {
                    let name = generated_call(named, vec![read(object)], Rep::Str, Site::Never);
                    self.hold(&mut stmts, name)
                });
                let name = move || read(held.expect("an argument by name"));
                (Box::new(name), binder, read(object))
            }
            _ => {
                let name = self.full_name(&sig);
                let receiver = widen(read(object), self.self_rep(func));
                (
                    Box::new(move || Expr::Str(name.clone())),
                    self.binder(func, true),
                    receiver,
                )
            }
        };
        let (positional, kw) = self.run_time_arguments(call, &mut stmts, &*name, site)?;
        let args = vec![receiver, positional, read(kw)];
        let value = Expr::block(stmts, generated_call(binder, args, sig.ret, site));
        self.call_result(call, value, sig.def.map(|def| (sig.unit.model, def)))
    }

    /// The arguments by place of `call`, as a list, and the place of the
    /// `dict` of its arguments by name, which run at the end of `stmts`.
    /// `name` gives the name of the function that the call calls, with its
    /// module.
    pub(super) fn run_time_arguments(
        &self,
        call: &ast::ExprCall,
        stmts: &mut Vec<Stmt>,
        name: &dyn Fn() -> Expr,
        site: Site,
    ) -> Result<(Expr, (Place, Rep)), Error> {
        self.arguments_by_place(call, stmts, site, &mut |stmts| {
            self.keywords_of(call, stmts, name, site)
        })
    }

    /// The arguments by place of `call`, as a list, and what `keywords`
    /// gives for the arguments by name, which run at the end of `stmts`.
    /// The arguments by place run first, then the arguments by name, as in
    /// CPython.
    pub(super) fn arguments_by_place<K>(
        &self,
        call: &ast::ExprCall,
        stmts: &mut Vec<Stmt>,
        site: Site,
        keywords: &mut dyn FnMut(&mut Vec<Stmt>) -> Result<K, Error>,
    ) -> Result<(Expr, K), Error> {
        let list = self.prelude_class(PreludeClass::List);
        let args = &call.arguments.args;
        // CPython makes the tuple of a lone `*xs` after the arguments by
        // name, which may change the list or advance the iterator.
        Ok(match &args[..] {
            [ast::Expr::Starred(starred)] => {
                let value = self.items_expr(&starred.value)?;
                let held = [(starred.value.range(), self.hold_value(stmts, value))];
                let kw = keywords(stmts)?;
                let positional =
                    self.substituting(call, &held, || self.list_of_items(list, args, site))?;
                (positional, kw)
            }
            _ => {
                let positional = self.list_of_items(list, args, site)?;
                let positional = read(self.hold(stmts, positional));
                (positional, keywords(stmts)?)
            }
        })
    }

    /// The `dict` of the arguments by name of `call`, which runs at the end
    /// of `stmts`. `func` gives the name of the function that `call`
    /// calls, with its module. As
    /// `DICT_MERGE` does, a run of arguments by name after a `**` goes into
    /// the `dict` once each of them has run, and a name that the `dict`
    /// has already raises `TypeError`.
    fn keywords_of(
        &self,
        call: &ast::ExprCall,
        stmts: &mut Vec<Stmt>,
        func: &dyn Fn() -> Expr,
        site: Site,
    ) -> Result<(Place, Rep), Error> {
        let dict = self.prelude_class(PreludeClass::Dict);
        let kw = self.hold(stmts, self.new_copy(dict, Vec::new(), site));
        let mut run = Vec::new();
        let put = |stmts: &mut Vec<Stmt>, run: &mut Vec<(String, Expr)>| {
            for (key, value) in take(run) {
                let args = vec![func(), read(kw), Expr::Str(key), value];
                stmts.push(Stmt::Expr(self.prelude_call_at(
                    "calls",
                    "add_keyword",
                    args,
                    site,
                )?));
            }
            Ok::<_, Error>(())
        };
        for keyword in &call.arguments.keywords {
            let value = self.expr(&keyword.value)?;
            let Some(key) = &keyword.arg else {
                put(stmts, &mut run)?;
                if value.rep() != Rep::Object(dict) {
                    return Err(self.unsupported_type(&keyword.value, "a ** of this type"));
                }
                let args = vec![func(), read(kw), value];
                stmts.push(Stmt::Expr(self.prelude_call_at(
                    "calls",
                    "add_keywords",
                    args,
                    site,
                )?));
                continue;
            };
            let value = (self.coerce_item(value, Rep::Uniform))
                .ok_or_else(|| self.unsupported_type(&keyword.value, "an argument of this type"))?;
            run.push((key.to_string(), self.kept(stmts, value)));
        }
        put(stmts, &mut run)?;
        Ok(kw)
    }

    /// The binder of `func`, a function of the program, which takes the
    /// list of the arguments by place and the `dict` of the arguments by
    /// name, binds them with `bind` of the prelude, and calls `func` with
    /// the value of each parameter. With `bound`, the binder of a method
    /// takes the object before the list, and binds it to `self`. Without
    /// it, the list has the object, as in a call of a method through its
    /// class.
    pub(super) fn binder(&self, func: FuncId, bound: bool) -> FuncId {
        if let Some(binder) = self.binders.borrow().get(&(func, bound)) {
            return *binder;
        }
        let sig = self.funcs.borrow().get(func).clone();
        let def = sig.def.expect("a function of the program");
        let receiver = bound.then(|| self.self_rep(func));
        let (lists, dicts) = self.binder_lists();
        let inputs: Vec<Rep> = receiver.into_iter().chain([lists, dicts]).collect();
        let binder = self.reserve(inputs.clone(), sig.ret);
        self.binders.borrow_mut().insert((func, bound), binder);
        let params: Vec<Bound> = (params_of(def).zip(sig.fills.iter().zip(&sig.params)))
            .map(|(param, (fill, rep))| Bound {
                name: param.name().to_string(),
                kind: param.kind,
                default: fill.load(*rep),
                rep: *rep,
            })
            .collect();
        let at = usize::from(receiver.is_some());
        let object = receiver.map(|rep| move || param(0, rep));
        let (bind, values) = self.bind_values(
            self.qualified(def),
            params,
            object.as_ref().map(|object| object as &dyn Fn() -> Expr),
            (param(at, lists), param(at + 1, dicts)),
            VarId::new(inputs.len()),
        );
        let body = vec![
            bind,
            Stmt::Return(Some(generated_call(func, values, sig.ret, Site::Caller))),
        ];
        self.define_with(binder, false, &[lists], body);
        binder
    }

    /// The statement that binds `list` and `dict`, the arguments by place
    /// and by name of a call, to `params` with `bind` of the prelude, and
    /// keeps the values in the local `local`, then the value of each
    /// parameter, in the order of `params`. `qualified` names the function
    /// in the errors. With `receiver`, the first parameter takes it as it
    /// is, as `bind_method` binds it.
    pub(super) fn bind_values(
        &self,
        qualified: String,
        mut params: Vec<Bound>,
        receiver: Option<&dyn Fn() -> Expr>,
        (list, dict): (Expr, Expr),
        local: VarId,
    ) -> (Stmt, Vec<Expr>) {
        // Each parameter in the order of `bind`, which gives the values of
        // the parameters by place, then of the keyword-only ones, then the
        // tuple of `*args` and the `dict` of `**kwargs`.
        let rank = |kind: ParamKind| match kind {
            ParamKind::PositionalOnly | ParamKind::Positional => 0,
            ParamKind::KeywordOnly => 1,
            ParamKind::Args => 2,
            ParamKind::Kwargs => 3,
        };
        let mut order: Vec<usize> = (0..params.len()).collect();
        order.sort_by_key(|i| rank(params.get(*i).expect("a parameter").kind));
        let named = || params.iter().filter(|param| !param.kind.gathers());
        let count = |kind: fn(ParamKind) -> bool| {
            Expr::Int(small(
                params.iter().filter(|param| kind(param.kind)).count(),
            ))
        };
        let has = |kind: ParamKind| Expr::Bool(params.iter().any(|param| param.kind == kind));
        let uniform = |value: Expr| self.coerce(value, Rep::Uniform).expect("a uniform value");
        let names = named().map(|param| Expr::Str(param.name.clone())).collect();
        let required = named()
            .map(|param| uniform(Expr::Bool(param.default.is_none())))
            .collect();
        let list_class = self.prelude_class(PreludeClass::List);
        let params_class = self.prelude_class(PreludeClass::Params);
        let fields = vec![
            Expr::Str(qualified),
            self.list_from(list_class, names, Site::Caller),
            self.list_from(list_class, required, Site::Caller),
            count(|kind| kind == ParamKind::PositionalOnly),
            count(ParamKind::takes_position),
            has(ParamKind::Args),
            has(ParamKind::Kwargs),
        ];
        let params_rep = Rep::Object(params_class);
        let getter = self.reserve(Vec::new(), params_rep);
        let made = self.new_copy(params_class, fields, Site::Caller);
        self.define_lazy_global(getter, params_rep, made);
        // A parameter with an argument does not read its default, and a
        // required one always has an argument.
        let defaults = (params.iter_mut())
            .filter(|param| !param.kind.gathers())
            .map(|param| uniform(param.default.take().unwrap_or(Expr::None)))
            .collect();
        let bound = (Place::Local(local), Rep::Object(list_class));
        let get = (self.method_func(list_class, "__getitem__")).expect("List has __getitem__");
        let mut values: Vec<Option<Expr>> = params.iter().map(|_| None).collect();
        for (i, place) in order.into_iter().enumerate() {
            let param = params.get(place).expect("a parameter");
            let value = match receiver {
                // The object binds to `self` as it is.
                Some(receiver) if place == 0 => receiver(),
                _ => {
                    let index = vec![Expr::Int(small(i))];
                    let item = self.call_own(get, read(bound), index, Site::Caller);
                    let value = self.convert(item, param.rep, Site::Caller);
                    value.expect("a value of the rep of the parameter")
                }
            };
            *values.get_mut(place).expect("a parameter") = Some(value);
        }
        let mut args = vec![
            generated_call(getter, Vec::new(), params_rep, Site::Caller),
            list,
            dict,
            self.list_from(list_class, defaults, Site::Caller),
        ];
        let bind = match receiver {
            Some(receiver) => {
                args.insert(1, uniform(receiver()));
                "bind_method"
            }
            None => "bind",
        };
        let bind =
            (self.prelude_call_at("calls", bind, args, Site::Caller)).expect("bind of the prelude");
        let values = values
            .into_iter()
            .map(|value| value.expect("a value"))
            .collect();
        (
            Stmt::Assign {
                targets: vec![bound.0],
                value: bind,
            },
            values,
        )
    }

    /// The reps of the list and of the `dict` that a binder takes.
    pub(super) fn binder_lists(&self) -> (Rep, Rep) {
        let list = self.prelude_class(PreludeClass::List);
        let dict = self.prelude_class(PreludeClass::Dict);
        (Rep::Object(list), Rep::Object(dict))
    }

    /// The function that gives the name of `func`, a method, with its
    /// module, as the error of an argument by name that a call gives twice
    /// names it. The function takes an object of the class of the method.
    pub(super) fn name_of(&self, func: FuncId) -> FuncId {
        if let Some(named) = self.names.borrow().get(&func) {
            return *named;
        }
        let name = Expr::Str(self.full_name(self.funcs.borrow().get(func)));
        let named = self.generated(
            vec![self.self_rep(func)],
            Rep::Str,
            vec![Stmt::Return(Some(name))],
        );
        self.names.borrow_mut().insert(func, named);
        named
    }

    /// The qualified name of the function of `sig`, a function of the
    /// program, after the name of its module, as CPython gives it in the
    /// error of an argument by name that a call gives twice.
    fn full_name(&self, sig: &Sig) -> String {
        let def = sig.def.expect("a function of the program");
        sig.unit.qualified(&self.qualified(def))
    }

    /// The qualified name of `def`, as CPython gives it in the errors of a
    /// call.
    fn qualified(&self, def: &ast::StmtFunctionDef) -> String {
        let classes = self.classes.borrow();
        let owner = classes
            .list
            .iter()
            .find(|declared| (declared.methods.iter()).any(|method| std::ptr::eq(method.def, def)));
        match owner {
            Some(class) => format!("{}.{}", class.name(), def.name),
            None => def.name.to_string(),
        }
    }

    /// Returns `true` if an import in the code of the module, out of any
    /// `if` or `while`, binds `name` before `start`, `false` otherwise. A
    /// `class` statement or a decorator reads the name when it runs, and
    /// the read raises `NameError` before the import. No other statement
    /// binds a name of an import. An import of a function hides the name.
    pub(super) fn imported_before(&self, name: &str, start: TextSize) -> bool {
        self.local_import(name).is_none()
            && (self.context.unit.get().imported.get(name)).is_some_and(|end| *end <= start)
    }

    /// Returns `true` if a statement of the code of the module, out of any
    /// `if` or `while`, binds `name` before `start`, `false` otherwise. The
    /// module runs each such statement before the code at `start`, and no
    /// statement takes the value of a name away.
    pub(super) fn bound_before(&self, name: &str, start: TextSize) -> bool {
        self.context
            .unit
            .get()
            .bound
            .get(name)
            .is_some_and(|end| *end <= start)
    }
}

/// `n`, a count of parameters, as an `int` of the program.
fn small(n: usize) -> i32 {
    i32::try_from(n).expect("fewer than 2^31 parameters")
}
