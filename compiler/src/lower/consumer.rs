//! The builtins that consume an iterable: `sum`, `min`, `max`, `any`,
//! `all` and `sorted`, which the modules `consumers` and `sort` of the
//! prelude give, and the method `sort` of a list.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;

use super::build::{read, read_held};
use super::prelude_class::PreludeClass;
use super::shapes::{Shape, expr_shape};
use super::{Lowering, unsupported};
use crate::Error;
use crate::ir::{CmpOp, Expr, MinMaxOp, Place, Rep, Site, Stmt};

/// The `key` of a call, in a hidden variable.
#[derive(Clone, Copy)]
enum Key {
    /// No `key`, or one of `None`.
    Absent,
    Func((Place, Rep)),
    /// A uniform value that is `None` or a function of the rep, which only
    /// the run of the program tells.
    Maybe((Place, Rep), Rep),
}

impl Lowering<'_, '_> {
    /// `sum(xs)` or `sum(xs, start)` of an iterable of numbers, or of an
    /// iterable of lists with a list as `start`. As in CPython, the
    /// iterator comes after `start`.
    pub(super) fn sum(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let (arg, start) = match (
            &*call.arguments.args,
            start_keyword(&call.arguments.keywords),
        ) {
            ([arg], Some(start)) => (arg, start),
            ([arg, start], Some(None)) => (arg, Some(start)),
            _ => return Err(unsupported(call, "this call of sum")),
        };
        let mut stmts = Vec::new();
        let value = read(self.hold(&mut stmts, self.items_expr(arg)?));
        let start = match start {
            Some(start) => self.expr(start)?,
            None => Expr::Int(0),
        };
        let it = self.iter_from(arg, value, self.site(arg.range()))?;
        let numbers = || self.is_number_shape(expr_shape(self.model(), call));
        let name = match (self.iterator_item_rep(it.rep()), start.rep()) {
            // CPython refuses a `str` after it calls `iter`, and before it
            // takes an item.
            (_, Rep::Str) => {
                let start = read(self.hold(&mut stmts, start));
                stmts.push(Stmt::Expr(it));
                let value = self.prelude_call(call, ("consumers", "sum_str"), vec![start])?;
                return Ok(Expr::block(stmts, value));
            }
            (Some(_), Rep::Int | Rep::Integer | Rep::Float | Rep::Uniform) if numbers() => {
                "sum_numbers"
            }
            (_, Rep::Bool) => return Err(unsupported(call, "sum with a start of bool")),
            // The checker says that the uniform items are lists.
            (Some(_), start) if self.list_or_none(start).is_some() => "sum_lists",
            (Some(_), _) => {
                return Err(self.unsupported_type(arg, "sum of an iterable of this type"));
            }
            (None, _) => return Err(unsupported(arg, "sum of this iterable")),
        };
        let start = match name {
            "sum_numbers" => self.uniform(start),
            _ => start,
        };
        let start = read(self.hold(&mut stmts, start));
        let value = self.prelude_call(call, ("consumers", name), vec![it, start])?;
        Ok(Expr::block(stmts, value))
    }

    /// `min(xs)` or `max(xs)` of `arg`, an iterable of numbers, of `str`s
    /// or of objects.
    pub(super) fn min_max_of(
        &self,
        call: &ast::ExprCall,
        arg: &ast::Expr,
        op: MinMaxOp,
    ) -> Result<Expr, Error> {
        let value = self.items_expr(arg)?;
        let it = self.iter_from(arg, value, self.site(arg.range()))?;
        self.ordered_items(arg, &it)?;
        self.prelude_call(
            call,
            ("consumers", min_max_name(op, false, false)),
            vec![it],
        )
    }

    /// `min` or `max` with a `key`, of an iterable or of two or more values
    /// of one type, which go in a list, or with a `default`, of an iterable.
    /// CPython calls `key` for each value as it comes, and compares the
    /// result with the result of the extreme so far, with `<` for `min` and
    /// `>` for `max`. Without a `key` the values themselves need the order.
    /// The iterator comes after the arguments by name, as in CPython.
    pub(super) fn min_max_named(&self, call: &ast::ExprCall, op: MinMaxOp) -> Result<Expr, Error> {
        let args = &*call.arguments.args;
        if args.is_empty() {
            return Err(unsupported(call, "min or max of an iterable"));
        }
        let mut stmts = Vec::new();
        let mut values = Vec::new();
        for arg in args {
            let value = match args {
                [arg] => self.items_expr(arg)?,
                _ => self.expr(arg)?,
            };
            values.push(read(self.hold(&mut stmts, value)));
        }
        let mut key = Key::Absent;
        let mut default = None;
        for keyword in &call.arguments.keywords {
            match keyword.arg.as_ref().map(ast::Identifier::as_str) {
                Some("key") => {
                    key = self.key(&mut stmts, &keyword.value, self.values_item_shape(args))?;
                }
                Some("default") if args.len() == 1 => {
                    let value = self.expr(&keyword.value)?;
                    default = Some(self.hold_value(&mut stmts, value));
                }
                _ => return Err(unsupported(call, "min or max with these keyword arguments")),
            }
        }
        let ordered = !matches!(key, Key::Func(_));
        let it = match args {
            [arg] => {
                let value = values.pop().expect("one value");
                let it = self.iter_from(arg, value, self.site(arg.range()))?;
                if ordered {
                    self.ordered_items(arg, &it)?;
                } else if self.iterator_item_rep(it.rep()).is_none() {
                    return Err(unsupported(arg, "min or max of this iterable"));
                }
                it
            }
            _ => {
                let list = self.values_list(call, values, ordered)?;
                self.list_iter(list, self.site(call.range()))
            }
        };
        let it = self.hold(&mut stmts, it);
        // With a default, the prelude takes the first item apart, and the
        // default is the value when there is none.
        let step = default.map(|_| {
            let site = self.site(call.range());
            self.hold(&mut stmts, self.iterator_call(read(it), "next", site))
        });
        let mut value = self.by_key(call, key, |key| {
            let name = min_max_name(op, key.is_some(), step.is_some());
            let first = step.map(|step| self.step_field(step, 1));
            let args = std::iter::once(read(it)).chain(first).chain(key).collect();
            self.prelude_call(call, ("consumers", name), args)
        })?;
        if let Some((step, default)) = step.zip(default) {
            value = self
                .either(self.step_field(step, 0), value, read_held(default))
                .ok_or_else(|| unsupported(call, "a default of this type"))?;
        }
        Ok(Expr::block(stmts, value))
    }

    /// `any(xs)` or `all(xs)` of an iterable, which the function `name` of
    /// the prelude gives.
    pub(super) fn any_all(&self, call: &ast::ExprCall, name: &str) -> Result<Expr, Error> {
        let ([arg], []) = (&*call.arguments.args, &*call.arguments.keywords) else {
            return Err(unsupported(call, "this call of any or all"));
        };
        let value = self.items_expr(arg)?;
        let it = self.iter_from(arg, value, self.site(arg.range()))?;
        self.prelude_call(call, ("consumers", name), vec![it])
    }
}

impl Lowering<'_, '_> {
    /// `xs.sort(key=key, reverse=reverse)` of `list`, the value of `xs`,
    /// whose items have the type `item`.
    pub(super) fn list_sort(
        &self,
        call: &ast::ExprCall,
        item: Option<Shape>,
        list: Expr,
    ) -> Result<Expr, Error> {
        if !call.arguments.args.is_empty() {
            return Err(unsupported(call, "a call of sort with these arguments"));
        }
        let mut stmts = Vec::new();
        let list = self.hold(&mut stmts, list);
        let (key, reverse) = self.sort_options(&mut stmts, call, item)?;
        let sorted = self.sort_call(call, list, key, reverse, false)?;
        Ok(Expr::block(stmts, sorted))
    }

    /// `sorted(xs, key=key, reverse=reverse)` of a list, which sorts a copy,
    /// or of another iterable, which sorts the list of its items. As in
    /// CPython, the iterable runs before `key` and `reverse`, and the list
    /// of its items comes after them.
    pub(super) fn sorted(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let [arg] = &*call.arguments.args else {
            return Err(unsupported(call, "a call of sorted with these arguments"));
        };
        let mut stmts = Vec::new();
        let value = self.hold(&mut stmts, self.items_expr(arg)?);
        let item = self.iterated_shape(arg);
        let (key, reverse) = self.sort_options(&mut stmts, call, item)?;
        if self.list_or_none(value.1).is_some() {
            let sorted = self.sort_call(call, value, key, reverse, true)?;
            return Ok(Expr::block(stmts, sorted));
        }
        let items = self.items_list(call, arg, read(value))?;
        let list = self.hold(&mut stmts, items);
        stmts.push(Stmt::Expr(self.sort_call(call, list, key, reverse, false)?));
        Ok(Expr::block(stmts, read(list)))
    }

    /// A new list of the items of `value`, the value of the iterable `arg`
    /// of `call`. An exception of the iteration has the site of the call,
    /// as in CPython.
    pub(super) fn items_list(
        &self,
        call: &ast::ExprCall,
        arg: &ast::Expr,
        value: Expr,
    ) -> Result<Expr, Error> {
        let it = self.iter_hinted(arg, value, self.site(call.range()))?;
        self.prelude_call(call, ("list", "items_of"), vec![it])
    }

    /// The `key` and the `reverse` of `call`, a call of `sort` or of
    /// `sorted` of items of the type `item`, which run at the end of `stmts`
    /// in the order of the call. `None` for a call without `reverse`.
    fn sort_options(
        &self,
        stmts: &mut Vec<Stmt>,
        call: &ast::ExprCall,
        item: Option<Shape>,
    ) -> Result<(Key, Option<(Place, Rep)>), Error> {
        let mut key = Key::Absent;
        let mut reverse = None;
        for keyword in &call.arguments.keywords {
            match keyword.arg.as_ref().map(ast::Identifier::as_str) {
                Some("key") => key = self.key(stmts, &keyword.value, item.clone())?,
                Some("reverse") => {
                    let value = self.expr(&keyword.value)?;
                    if value.rep() != Rep::Bool {
                        return Err(self.unsupported_type(&keyword.value, "a reverse of this type"));
                    }
                    reverse = Some(self.hold(stmts, value));
                }
                _ => return Err(unsupported(keyword, "this keyword argument")),
            }
        }
        Ok((key, reverse))
    }

    /// `min(items)` or `max(items)` of `call`, two or more values of one
    /// type that the prelude compares, as two objects or two lists.
    pub(super) fn min_max_values(
        &self,
        call: &ast::ExprCall,
        op: MinMaxOp,
        items: Vec<Expr>,
    ) -> Result<Expr, Error> {
        let list = self.values_list(call, items, true)?;
        let it = self.list_iter(list, self.site(call.range()));
        self.prelude_call(
            call,
            ("consumers", min_max_name(op, false, false)),
            vec![it],
        )
    }

    /// A new iterator over `list`, a list.
    fn list_iter(&self, list: Expr, site: Site) -> Expr {
        let class = list.rep().class().expect("a list");
        let iter = self.own_iter(class).expect("List has iter");
        self.call_own(iter, list, Vec::new(), site)
    }

    /// A new list of `items`, the values of `min` or `max` of `call`, which
    /// have one type, and the order when `ordered` says so.
    fn values_list(
        &self,
        call: &ast::ExprCall,
        items: Vec<Expr>,
        ordered: bool,
    ) -> Result<Expr, Error> {
        // Values of two types go together in the uniform value, and so do
        // the values of a type that the program keeps there, as a literal
        // `int`, for a `key` that takes a uniform value.
        let result = self.value_rep(expr_shape(self.model(), call));
        let rep = self
            .join_all(items.iter().map(Expr::rep).chain(result))
            .filter(|rep| items.iter().all(|item| item.rep() == *rep) || *rep == Rep::Uniform)
            .ok_or_else(|| unsupported(call, "min or max of values of two types"))?;
        if ordered && !self.is_ordered(rep) {
            return Err(self.unsupported_type(call, "min or max of values of this type"));
        }
        let items = items
            .into_iter()
            .map(|item| self.coerce(item, rep).expect("the join holds each value"))
            .collect();
        let list = self.prelude_class(PreludeClass::List);
        Ok(self.new_done(
            list,
            [items],
            self.site(ruff_text_size::Ranged::range(call)),
        ))
    }

    /// Checks that `it`, the iterator over `arg`, the iterable of `min` or
    /// `max`, gives items that the prelude compares.
    fn ordered_items(&self, arg: &ast::Expr, it: &Expr) -> Result<(), Error> {
        match self.iterator_item_rep(it.rep()) {
            Some(item) if self.is_ordered(item) => Ok(()),
            Some(_) => Err(self.unsupported_type(arg, "min or max of an iterable of this type")),
            None => Err(unsupported(arg, "min or max of this iterable")),
        }
    }

    /// The type of the values that `min` or `max` of `args` compares, the
    /// items of an iterable or the values themselves.
    fn values_item_shape(&self, args: &[ast::Expr]) -> Option<Shape> {
        if let [arg] = args {
            return self.iterated_shape(arg);
        }
        let shapes = (args.iter())
            .map(|arg| expr_shape(self.model(), arg))
            .collect::<Option<Vec<_>>>()?;
        Some(Shape::Union(shapes))
    }

    /// The `key` of `sort`, `sorted`, `min` or `max` at `node`, for items of
    /// the type `item`, which runs at the end of `stmts`. The prelude
    /// compares the results of the function.
    fn key(
        &self,
        stmts: &mut Vec<Stmt>,
        node: &ast::Expr,
        item: Option<Shape>,
    ) -> Result<Key, Error> {
        if node.is_none_literal_expr() {
            return Ok(Key::Absent);
        }
        let value = self.func_arg(node, item)?;
        let func = match value.rep() {
            Rep::None => {
                stmts.push(Stmt::Expr(value));
                return Ok(Key::Absent);
            }
            Rep::Uniform => self.func_or_none(node),
            rep => Some(rep),
        };
        match func {
            Some(rep @ Rep::Func(ty)) if self.is_ordered(self.func_type_of(ty).ret) => {
                let uniform = value.rep() == Rep::Uniform;
                let held = self.hold(stmts, value);
                Ok(match uniform {
                    true => Key::Maybe(held, rep),
                    false => Key::Func(held),
                })
            }
            _ => Err(self.unsupported_type(node, "a key of this type")),
        }
    }

    /// The rep of the values of `node` but `None`, when the checker gives it
    /// a union with `None`, and `None` otherwise.
    fn func_or_none(&self, node: &ast::Expr) -> Option<Rep> {
        let Some(Shape::Union(shapes)) = expr_shape(self.model(), node) else {
            return None;
        };
        let (nones, others): (Vec<_>, Vec<_>) =
            (shapes.into_iter()).partition(|shape| matches!(shape, Shape::None));
        if nones.is_empty() {
            return None;
        }
        let reps = (others.into_iter())
            .map(|shape| self.rep_of(Some(shape)))
            .collect::<Option<Vec<_>>>()?;
        self.join_all(reps)
    }

    /// What `value` gives for the function of `key`, or for `None` without
    /// one. A `key` that may be `None` takes both, and a test of it.
    fn by_key(
        &self,
        call: &ast::ExprCall,
        key: Key,
        value: impl Fn(Option<Expr>) -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        match key {
            Key::Absent => value(None),
            Key::Func(held) => value(Some(read(held))),
            Key::Maybe(held, rep) => {
                let func = self.narrow(read(held), rep, self.site(call.range()));
                let absent = Expr::IsNone(Box::new(read(held)));
                let value = self.either(absent, value(None)?, value(Some(func))?);
                Ok(value.expect("two values of one type"))
            }
        }
    }

    /// The call at `call` of the function of the module `sort` of the
    /// prelude that sorts `list`, or a copy of it when `copy` holds.
    fn sort_call(
        &self,
        call: &ast::ExprCall,
        list: (Place, Rep),
        key: Key,
        reverse: Option<(Place, Rep)>,
        copy: bool,
    ) -> Result<Expr, Error> {
        // With a key, the prelude compares the results of the key, which
        // `key` checks.
        let item = self.list_item_rep(list.1);
        if !matches!(key, Key::Func(_)) && !item.is_some_and(|item| self.is_ordered(item)) {
            return Err(unsupported(call, "sorted of a list of this type"));
        }
        let reverse = || reverse.map_or(Expr::Bool(false), read);
        self.by_key(call, key, |key| {
            let (name, args) = match key {
                Some(key) => (
                    if copy { "sorted_key" } else { "sort_key" },
                    vec![read(list), key, reverse()],
                ),
                None => (
                    if copy { "sorted_of" } else { "sort" },
                    vec![read(list), reverse()],
                ),
            };
            self.prelude_call(call, ("sort", name), args)
        })
    }

    /// Returns `true` if the prelude compares values of `rep` with `<` and
    /// `>`, `false` otherwise. The checker proves it for an object that is
    /// not a list.
    fn is_ordered(&self, rep: Rep) -> bool {
        match self.list_item_rep(rep) {
            // `<` and `>` each take `__lt__` or the reflected `__gt__`, so
            // one answer serves both.
            Some(item) => self.orders(item, CmpOp::Lt),
            // A uniform value finds its order by its class when the program
            // runs.
            None => matches!(
                rep,
                Rep::Int
                    | Rep::Integer
                    | Rep::Float
                    | Rep::Bool
                    | Rep::Str
                    | Rep::Object(_)
                    | Rep::Uniform
            ),
        }
    }
}

/// The function of the module `consumers` of the prelude for `op`, with a
/// `key` or without one, which takes the first item apart when `first`
/// holds.
fn min_max_name(op: MinMaxOp, key: bool, first: bool) -> &'static str {
    match (op, key, first) {
        (MinMaxOp::Min, false, false) => "min_of",
        (MinMaxOp::Min, false, true) => "min_of_from",
        (MinMaxOp::Min, true, false) => "min_key",
        (MinMaxOp::Min, true, true) => "min_key_from",
        (MinMaxOp::Max, false, false) => "max_of",
        (MinMaxOp::Max, false, true) => "max_of_from",
        (MinMaxOp::Max, true, false) => "max_key",
        (MinMaxOp::Max, true, true) => "max_key_from",
    }
}

/// The value of the keyword `start` among `keywords`, as `sum` and
/// `math.prod` take it: `Some(None)` without keywords, and `None` when
/// `keywords` has another one.
pub(super) fn start_keyword(keywords: &[ast::Keyword]) -> Option<Option<&ast::Expr>> {
    match keywords {
        [] => Some(None),
        [keyword]
            if keyword
                .arg
                .as_ref()
                .is_some_and(|arg| arg.as_str() == "start") =>
        {
            Some(Some(&keyword.value))
        }
        _ => None,
    }
}
