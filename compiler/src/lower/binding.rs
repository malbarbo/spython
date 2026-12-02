//! Calls with `*xs` or `**d`, whose arguments bind to the parameters when
//! the call runs, as CPython binds them.

use std::mem::take;

use ruff_python_ast as ast;
use ruff_text_size::Ranged;

use super::class::{generated_call, param};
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

impl Lowering<'_, '_> {
    /// `call` of `func`, a function of the module, with a `*xs` or a `**d`.
    /// The arguments by place run first, then the arguments by name, as in
    /// CPython, and they make a list and a `dict` that the binder of `func`
    /// takes. `check` raises `NameError` before the `def`, and before the
    /// arguments.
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
        let list = self.prelude_class_named("list", "List");
        let mut stmts = Vec::new();
        let args = &call.arguments.args;
        // CPython makes the tuple of a lone `*xs` after the arguments by
        // name, which may change the list or advance the iterator.
        let (positional, kw) = match &args[..] {
            [ast::Expr::Starred(starred)] => {
                let value = self.expr(&starred.value)?;
                let held = [(starred.value.range(), self.hold_value(&mut stmts, value))];
                let kw = self.keywords_of(call, &mut stmts, &def.name, site)?;
                let positional =
                    self.substituting(call, &held, || self.list_of_items(list, args, site))?;
                (positional, kw)
            }
            _ => {
                let positional = self.list_of_items(list, args, site)?;
                let positional = read(self.hold(&mut stmts, positional));
                (
                    positional,
                    self.keywords_of(call, &mut stmts, &def.name, site)?,
                )
            }
        };
        let binder = self.binder(func);
        let value = generated_call(
            binder,
            vec![Expr::block(stmts, positional), read(kw)],
            sig.ret,
            site,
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

    /// The `dict` of the arguments by name of `call`, a call of the
    /// function `name`, which runs at the end of `stmts`. As
    /// `DICT_MERGE` does, a run of arguments by name after a `**` goes into
    /// the `dict` once each of them has run, and a name that the `dict`
    /// has already raises `TypeError`.
    fn keywords_of(
        &self,
        call: &ast::ExprCall,
        stmts: &mut Vec<Stmt>,
        name: &str,
        site: Site,
    ) -> Result<(Place, Rep), Error> {
        let dict = self.prelude_class_named("dict", "Dict");
        let kw = self.hold(stmts, self.new_copy(dict, Vec::new(), site));
        let func = || Expr::Str(format!("__main__.{name}"));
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

    /// The binder of `func`, a function of the module, which takes the
    /// list of the arguments by place and the `dict` of the arguments by
    /// name, binds them with `bind` of the prelude, and calls `func` with
    /// the value of each parameter.
    fn binder(&self, func: FuncId) -> FuncId {
        if let Some(binder) = self.binders.borrow().get(&func) {
            return *binder;
        }
        let sig = self.funcs.borrow().get(func).clone();
        let def = sig.def.expect("a function of the module");
        let list = self.prelude_class_named("list", "List");
        let dict = self.prelude_class_named("dict", "Dict");
        let (lists, dicts) = (Rep::Object(list), Rep::Object(dict));
        let binder = self.reserve(vec![lists, dicts], sig.ret);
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
        let params_class = self.prelude_class_named("calls", "Params");
        let fields = vec![
            Expr::Str(def.name.to_string()),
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
        let bound = (Place::Local(VarId::new(2)), lists);
        let get = (self.method_func(list, "__getitem__")).expect("List has __getitem__");
        let mut values: Vec<_> = (params.iter().enumerate())
            .map(|(i, (place, _, _, rep))| {
                let index = vec![Expr::Int(small(i))];
                let item = self.call_own(get, read(bound), index, Site::NONE);
                let value = self.convert(item, *rep, Site::NONE);
                (*place, value.expect("a value of the rep of the parameter"))
            })
            .collect();
        values.sort_by_key(|(place, _)| *place);
        let values = values.into_iter().map(|(_, value)| value).collect();
        let bind = self
            .prelude_call_at(
                "calls",
                "bind",
                vec![
                    generated_call(getter, Vec::new(), params_rep, Site::NONE),
                    param(0, lists),
                    param(1, dicts),
                    self.list_from(list, defaults, Site::NONE),
                ],
                Site::NONE,
            )
            .expect("bind of the prelude");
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
}

/// `n`, a count of parameters, as an `int` of the program.
fn small(n: usize) -> i32 {
    i32::try_from(n).expect("fewer than 2^31 parameters")
}
