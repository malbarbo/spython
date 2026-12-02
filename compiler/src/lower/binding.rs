//! Calls with `*xs` or `**d`, whose arguments bind to the parameters when
//! the call runs, as CPython binds them.

use std::mem::take;

use ruff_python_ast as ast;
use ruff_text_size::Ranged;

use super::class::{Key, Method, MethodKind, generated_call, param, widen};
use super::{Error, Fill, Lowering, ParamKind, params_of, read, unsupported};
use crate::ir::{Binding, Check, Expr, FuncId, Place, Rep, Site, Stmt, VarId};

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
    /// `call` of `func`, a function of the module or a `staticmethod`, with
    /// a `*xs` or a `**d`, whose binder takes the arguments. `check` raises
    /// `NameError` before the `def`, and before the arguments.
    pub(super) fn run_time_call(
        &self,
        call: &ast::ExprCall,
        func: FuncId,
        check: Option<Check>,
    ) -> Result<Expr, Error> {
        let sig = self.funcs.borrow().get(func).clone();
        let Some(def) = sig.def.filter(|_| sig.unit.prelude.is_none()) else {
            return Err(unsupported(call, "a call with these arguments"));
        };
        let site = self.site(call.range());
        let mut stmts = Vec::new();
        let name = format!("__main__.{}", self.qualified(def).0);
        let (positional, kw) =
            self.run_time_arguments(call, &mut stmts, &|| Expr::Str(name.clone()), site)?;
        let args = vec![positional, read(kw)];
        let value = Expr::block(
            stmts,
            generated_call(self.binder(func), args, sig.ret, site),
        );
        Ok(match check {
            Some(check) => Expr::After {
                binding: Binding::Func(func),
                check,
                value: Box::new(value),
            },
            None => value,
        })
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
        if method.kind != MethodKind::Instance || sig.unit.prelude.is_some() {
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
                let name = move || generated_call(named, vec![read(object)], Rep::Str, Site::NONE);
                (Box::new(name), binder, read(object))
            }
            _ => {
                let name = format!("__main__.{}", self.qualified(method.def).0);
                let receiver = widen(read(object), self.self_rep(func));
                (
                    Box::new(move || Expr::Str(name.clone())),
                    self.binder(func),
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
    /// The arguments by place run first, then the arguments by name, as in
    /// CPython. `name` gives the name of the function that the call calls,
    /// with its module.
    fn run_time_arguments(
        &self,
        call: &ast::ExprCall,
        stmts: &mut Vec<Stmt>,
        name: &dyn Fn() -> Expr,
        site: Site,
    ) -> Result<(Expr, (Place, Rep)), Error> {
        let list = self.prelude_class_named("list", "List");
        let args = &call.arguments.args;
        // CPython makes the tuple of a lone `*xs` after the arguments by
        // name, which may change the list or advance the iterator.
        Ok(match &args[..] {
            [ast::Expr::Starred(starred)] => {
                let value = self.expr(&starred.value)?;
                let held = [(starred.value.range(), self.hold_value(stmts, value))];
                let kw = self.keywords_of(call, stmts, name, site)?;
                let positional =
                    self.substituting(call, &held, || self.list_of_items(list, args, site))?;
                (positional, kw)
            }
            _ => {
                let positional = self.list_of_items(list, args, site)?;
                let positional = read(self.hold(stmts, positional));
                (positional, self.keywords_of(call, stmts, name, site)?)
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
        let dict = self.prelude_class_named("dict", "Dict");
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
                    return Err(unsupported(&keyword.value, "a ** of this type"));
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
                .ok_or_else(|| unsupported(&keyword.value, "an argument of this type"))?;
            run.push((key.to_string(), self.kept(stmts, value)));
        }
        put(stmts, &mut run)?;
        Ok(kw)
    }

    /// The binder of `func`, a function of the program, which takes the
    /// list of the arguments by place and the `dict` of the arguments by
    /// name, binds them with `bind` of the prelude, and calls `func` with
    /// the value of each parameter. The binder of a method takes the object
    /// before the list, and binds it to `self`.
    pub(super) fn binder(&self, func: FuncId) -> FuncId {
        if let Some(binder) = self.binders.borrow().get(&func) {
            return *binder;
        }
        let sig = self.funcs.borrow().get(func).clone();
        let def = sig.def.expect("a function of the program");
        let (qualified, kind) = self.qualified(def);
        let receiver = (kind.is_some_and(MethodKind::takes_self)).then(|| self.self_rep(func));
        let (lists, dicts) = self.binder_lists();
        let inputs: Vec<Rep> = receiver.into_iter().chain([lists, dicts]).collect();
        let binder = self.reserve(inputs.clone(), sig.ret);
        self.binders.borrow_mut().insert(func, binder);
        // Each parameter of `def` in the order of `bind`, which gives the
        // values of the parameters by place, then of the keyword-only ones,
        // then the tuple of `*args` and the `dict` of `**kwargs`. Each one
        // keeps its place in the call of `func`.
        let rank = |kind: ParamKind| match kind {
            ParamKind::PositionalOnly | ParamKind::Positional => 0,
            ParamKind::KeywordOnly => 1,
            ParamKind::Args => 2,
            ParamKind::Kwargs => 3,
        };
        let mut params: Vec<_> = (params_of(def).zip(sig.fills.iter().zip(&sig.params)))
            .enumerate()
            .map(|(place, (param, (fill, rep)))| (place, param, fill, *rep))
            .collect();
        params.sort_by_key(|(_, param, ..)| rank(param.kind));
        let named = || params.iter().filter(|(_, param, ..)| !param.kind.gathers());
        let count = |kind: fn(ParamKind) -> bool| {
            let count = params
                .iter()
                .filter(|(_, param, ..)| kind(param.kind))
                .count();
            Expr::Int(small(count))
        };
        let has =
            |kind: ParamKind| Expr::Bool(params.iter().any(|(_, param, ..)| param.kind == kind));
        let uniform = |value: Expr| self.coerce(value, Rep::Uniform).expect("a uniform value");
        let names = named()
            .map(|(_, param, ..)| Expr::Str(param.name().to_string()))
            .collect();
        let required = named()
            .map(|(_, _, fill, _)| uniform(Expr::Bool(**fill == Fill::Required)))
            .collect();
        let list = self.prelude_class_named("list", "List");
        let params_class = self.prelude_class_named("calls", "Params");
        let fields = vec![
            Expr::Str(qualified),
            self.list_from(list, names, Site::NONE),
            self.list_from(list, required, Site::NONE),
            count(|kind| kind == ParamKind::PositionalOnly),
            count(ParamKind::takes_position),
            has(ParamKind::Args),
            has(ParamKind::Kwargs),
        ];
        let params_rep = Rep::Object(params_class);
        let getter = self.reserve(Vec::new(), params_rep);
        let made = self.new_copy(params_class, fields, Site::NONE);
        self.define_lazy_global(getter, params_rep, made);
        // A parameter with an argument does not read its default, and a
        // required one always has an argument.
        let defaults = named()
            .map(|(_, _, fill, rep)| match fill {
                Fill::Default(var) => uniform(Expr::Load {
                    place: Place::Global(*var),
                    rep: *rep,
                    check: None,
                }),
                _ => uniform(Expr::None),
            })
            .collect();
        let bound = (Place::Local(VarId::new(inputs.len())), lists);
        let get = (self.method_func(list, "__getitem__")).expect("List has __getitem__");
        let mut values: Vec<_> = (params.iter().enumerate())
            .map(|(i, (place, _, _, rep))| {
                // The object binds to `self` as it is.
                if let Some(receiver) = receiver.filter(|_| *place == 0) {
                    return (*place, param(0, receiver));
                }
                let index = vec![Expr::Int(small(i))];
                let item = self.call_own(get, read(bound), index, Site::NONE);
                let value = self.convert(item, *rep, Site::NONE);
                (*place, value.expect("a value of the rep of the parameter"))
            })
            .collect();
        values.sort_by_key(|(place, _)| *place);
        let values = values.into_iter().map(|(_, value)| value).collect();
        let at = usize::from(receiver.is_some());
        let mut args = vec![
            generated_call(getter, Vec::new(), params_rep, Site::NONE),
            param(at, lists),
            param(at + 1, dicts),
            self.list_from(list, defaults, Site::NONE),
        ];
        let bind = match receiver {
            Some(receiver) => {
                args.insert(1, uniform(param(0, receiver)));
                "bind_method"
            }
            None => "bind",
        };
        let bind =
            (self.prelude_call_at("calls", bind, args, Site::NONE)).expect("bind of the prelude");
        let body = vec![
            Stmt::Assign {
                targets: vec![bound.0],
                value: bind,
            },
            Stmt::Return(Some(generated_call(func, values, sig.ret, Site::NONE))),
        ];
        self.define_with(binder, false, &[lists], body);
        binder
    }

    /// The reps of the list and of the `dict` that a binder takes.
    fn binder_lists(&self) -> (Rep, Rep) {
        let list = self.prelude_class_named("list", "List");
        let dict = self.prelude_class_named("dict", "Dict");
        (Rep::Object(list), Rep::Object(dict))
    }

    /// The function that gives the name of `func`, a method, with its
    /// module, as the error of an argument by name that a call gives twice
    /// names it. The function takes an object of the class of the method.
    pub(super) fn name_of(&self, func: FuncId) -> FuncId {
        if let Some(named) = self.names.borrow().get(&func) {
            return *named;
        }
        let def = self
            .funcs
            .borrow()
            .get(func)
            .def
            .expect("a method of the program");
        let name = Expr::Str(format!("__main__.{}", self.qualified(def).0));
        let named = self.generated(
            vec![self.self_rep(func)],
            Rep::Str,
            vec![Stmt::Return(Some(name))],
        );
        self.names.borrow_mut().insert(func, named);
        named
    }

    /// The qualified name of `def`, as CPython gives it in the errors of a
    /// call, with the kind of the method when a class of the program has
    /// `def` as a method.
    fn qualified(&self, def: &ast::StmtFunctionDef) -> (String, Option<MethodKind>) {
        let classes = self.classes.borrow();
        let owner = classes.list.iter().find_map(|declared| {
            (declared.methods.iter())
                .find(|method| std::ptr::eq(method.def, def))
                .map(|method| (declared.name(), method.kind))
        });
        match owner {
            Some((class, kind)) => (format!("{class}.{}", def.name), Some(kind)),
            None => (def.name.to_string(), None),
        }
    }
}

/// `n`, a count of parameters, as an `int` of the program.
fn small(n: usize) -> i32 {
    i32::try_from(n).expect("fewer than 2^31 parameters")
}
