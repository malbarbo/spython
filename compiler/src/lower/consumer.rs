//! The builtins that consume an iterable: `sum`, `min`, `max`, `any`,
//! `all` and `sorted`, which the modules `consumers` and `sort` of the
//! prelude give, and the method `sort` of a list. Each builtin takes an
//! iterable or a generator expression.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;
use ty_python_semantic::types::lowering::{Shape, expr_shape};

use super::generator::Consume;
use super::{Lowering, read, unsupported};
use crate::Error;
use crate::ir::{CmpOp, Expr, MinMaxOp, Rep, Site, Stmt};

impl Lowering<'_, '_> {
    /// `sum(xs)` or `sum(xs, start)` of an iterable of numbers, or of an
    /// iterable of lists with a list as `start`. As in CPython, the
    /// iterator comes after `start`, and a generator gives its first
    /// iterable before `start`, and its values after.
    pub(super) fn sum(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let (arg, start) = match (
            &*call.arguments.args,
            start_keyword(&call.arguments.keywords),
        ) {
            ([arg], Some(start)) => (arg, start),
            ([arg, start], Some(None)) => (arg, Some(start)),
            _ => return Err(unsupported(call, "this call of sum")),
        };
        let (mut stmts, value) = self.held_iterable(call, arg)?;
        let start = match start {
            Some(start) => self.expr(start)?,
            None => Expr::Int(0),
        };
        let it = self.iter_from(arg, value, self.site(arg.range()))?;
        let numbers = || self.is_number_shape(expr_shape(self.model(), call));
        let name = match (self.iterator_item(it.rep()), start.rep()) {
            // CPython refuses a `str` before it runs the generator.
            (_, Rep::Str) => {
                let value = self.module_call(call, "consumers", "sum_str", vec![start])?;
                return Ok(Expr::block(stmts, value));
            }
            (Some(_), Rep::Int | Rep::Float | Rep::Uniform) if numbers() => "sum_numbers",
            (_, Rep::Bool) => return Err(unsupported(call, "sum with a start of bool")),
            // The checker says that the uniform items are lists.
            (Some(_), start) if self.list_class(start).is_some() => "sum_lists",
            (Some(_), _) => return Err(unsupported(arg, "sum of an iterable of this type")),
            (None, _) => return Err(unsupported(arg, "sum of this iterable")),
        };
        let start = match name {
            "sum_numbers" => self
                .coerce(start, Rep::Uniform)
                .expect("a number in a union"),
            _ => start,
        };
        let start = read(self.hold(&mut stmts, start));
        let value = self.module_call(call, "consumers", name, vec![it, start])?;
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
        // CPython compares each value as the generator gives it. A method
        // of a class may write between two values, and values other than
        // numbers or `str`s may raise at a compare before the generator ends.
        if let ast::Expr::Generator(generator) = arg {
            let shape = expr_shape(self.model(), &*generator.elt);
            if !is_str_shape(shape.as_ref()) && !self.is_number_shape(shape) {
                return Err(unsupported(arg, "min or max of a generator of this type"));
            }
        }
        let value = self.consumed_list(call, arg)?;
        let it = self.iter_from(arg, value, self.site(arg.range()))?;
        self.ordered_items(arg, &it)?;
        self.module_call(call, "consumers", min_max_name(op, false), vec![it])
    }

    /// `min` or `max` with a `key`, of an iterable or of two or more values
    /// of one type, which go in a list. CPython calls `key` for each value
    /// as it comes, and compares the result with the result of the extreme
    /// so far, with `<` for `min` and `>` for `max`. A `key` of `None` is no
    /// key, and then the values themselves need the order. The iterator
    /// comes after `key`, as in CPython.
    pub(super) fn min_max_key(&self, call: &ast::ExprCall, op: MinMaxOp) -> Result<Expr, Error> {
        let key = match &*call.arguments.keywords {
            [keyword]
                if keyword
                    .arg
                    .as_ref()
                    .is_some_and(|arg| arg.as_str() == "key") =>
            {
                &keyword.value
            }
            _ => return Err(unsupported(call, "min or max with these keyword arguments")),
        };
        let args = &*call.arguments.args;
        match args {
            [] => return Err(unsupported(call, "min or max of an iterable")),
            // CPython calls `key` for each value as the generator gives it.
            [arg] if arg.is_generator_expr() => {
                return Err(unsupported(arg, "min or max of a generator with a key"));
            }
            _ => {}
        }
        let mut stmts = Vec::new();
        let mut values = Vec::new();
        for arg in args {
            let value = self.expr(arg)?;
            values.push(read(self.hold(&mut stmts, value)));
        }
        let key = self.optional_key(key, self.values_item(args))?;
        let key = key.map(|key| read(self.hold(&mut stmts, key)));
        let it = match args {
            [arg] => {
                let value = values.pop().expect("one value");
                let it = self.iter_from(arg, value, self.site(arg.range()))?;
                match key {
                    None => self.ordered_items(arg, &it)?,
                    Some(_) if self.iterator_item(it.rep()).is_some() => {}
                    Some(_) => return Err(unsupported(arg, "min or max of this iterable")),
                }
                it
            }
            _ => {
                let list = self.values_list(call, values, key.is_none())?;
                self.list_iter(list, self.site(call.range()))
            }
        };
        let name = min_max_name(op, key.is_some());
        let args = std::iter::once(it).chain(key).collect();
        let value = self.module_call(call, "consumers", name, args)?;
        Ok(Expr::block(stmts, value))
    }

    /// `any(xs)` or `all(xs)`, which `consume` gives, of an iterable or of a
    /// generator expression, whose function stops at the first value that
    /// decides.
    pub(super) fn any_all(&self, call: &ast::ExprCall, consume: Consume) -> Result<Expr, Error> {
        let ([arg], []) = (&*call.arguments.args, &*call.arguments.keywords) else {
            return Err(unsupported(call, "this call of any or all"));
        };
        if let ast::Expr::Generator(generator) = arg {
            // CPython takes the truth in the frame of the code around the
            // generator, and the truth of an object may call a method.
            let shape = expr_shape(self.model(), &*generator.elt);
            let objects = match self.rep_of(shape.clone()) {
                Some(Rep::Object(_) | Rep::ObjectOrNone(_)) => true,
                Some(Rep::Uniform) => !self.classes_in(shape).is_empty(),
                _ => false,
            };
            if objects {
                return Err(unsupported(arg, "any or all of a generator of objects"));
            }
            return self.generator(call, generator, consume);
        }
        let value = self.expr(arg)?;
        let it = self.iter_from(arg, value, self.site(arg.range()))?;
        let name = match consume {
            Consume::Any => "any_of",
            Consume::All => "all_of",
            Consume::List | Consume::Fsum => unreachable!("any or all"),
        };
        self.module_call(call, "consumers", name, vec![it])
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
        let (key, reverse) = self.sort_options(call, item)?;
        self.sort_call(call, list, key, reverse, false)
    }

    /// `sorted(xs, key=key, reverse=reverse)` of a list, which sorts a copy,
    /// or of another iterable, which sorts the list of its items. As in
    /// CPython, the iterable runs before `key` and `reverse`, and the list
    /// of its items comes after them. A generator runs its first iterable
    /// first.
    pub(super) fn sorted(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let [arg] = &*call.arguments.args else {
            return Err(unsupported(call, "a call of sorted with these arguments"));
        };
        let (mut stmts, value) = self.held_iterable(call, arg)?;
        let item = self.item_of(arg);
        let items = match arg {
            ast::Expr::Generator(_) => value,
            _ if self.list_class(value.rep()).is_some() => {
                let (key, reverse) = self.sort_options(call, item.clone())?;
                let sorted = self.sort_call(call, value, key, reverse, true)?;
                return Ok(Expr::block(stmts, sorted));
            }
            _ => self.items_list(call, arg, value)?,
        };
        let (key, reverse) = self.sort_options(call, item)?;
        let key = key.map(|key| read(self.hold(&mut stmts, key)));
        let reverse = read(self.hold(&mut stmts, reverse));
        let list = self.hold(&mut stmts, items);
        stmts.push(Stmt::Expr(self.sort_call(
            call,
            read(list),
            key,
            reverse,
            false,
        )?));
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
        let it = self.iter_from(arg, value, self.site(call.range()))?;
        self.module_call(call, "list", "items_of", vec![it])
    }

    /// The `key` and the `reverse` of `call`, a call of `sort` or of
    /// `sorted` of items of the type `item`, in the order of the call. A
    /// `key` of `None` is no key.
    fn sort_options(
        &self,
        call: &ast::ExprCall,
        item: Option<Shape>,
    ) -> Result<(Option<Expr>, Expr), Error> {
        let mut key = None;
        let mut reverse = Expr::Bool(false);
        for keyword in &call.arguments.keywords {
            match keyword.arg.as_ref().map(ast::Identifier::as_str) {
                Some("key") => key = self.optional_key(&keyword.value, item.clone())?,
                Some("reverse") => {
                    reverse = self.expr(&keyword.value)?;
                    if reverse.rep() != Rep::Bool {
                        return Err(unsupported(&keyword.value, "a reverse of this type"));
                    }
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
        self.module_call(call, "consumers", min_max_name(op, false), vec![it])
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
            return Err(unsupported(call, "min or max of values of this type"));
        }
        let items = items
            .into_iter()
            .map(|item| self.coerce(item, rep).expect("the join holds each value"))
            .collect();
        let Some(list) = self.list_copy() else {
            return Err(unsupported(call, "min or max of values of this type"));
        };
        Ok(self.list_from(list, items, self.site(ruff_text_size::Ranged::range(call))))
    }

    /// Checks that `it`, the iterator over `arg`, the iterable of `min` or
    /// `max`, gives items that the prelude compares.
    fn ordered_items(&self, arg: &ast::Expr, it: &Expr) -> Result<(), Error> {
        match self.iterator_item(it.rep()) {
            Some(item) if self.is_ordered(item) => Ok(()),
            Some(_) => Err(unsupported(arg, "min or max of an iterable of this type")),
            None => Err(unsupported(arg, "min or max of this iterable")),
        }
    }

    /// The type of the values that `min` or `max` of `args` compares, the
    /// items of an iterable or the values themselves. Values of one rep
    /// take the type of the first.
    fn values_item(&self, args: &[ast::Expr]) -> Option<Shape> {
        if let [arg] = args {
            return self.item_of(arg);
        }
        let shapes = (args.iter())
            .map(|arg| expr_shape(self.model(), arg))
            .collect::<Option<Vec<_>>>()?;
        let rep = self.rep_of(shapes.first().cloned());
        if shapes
            .iter()
            .all(|shape| self.rep_of(Some(shape.clone())) == rep)
        {
            // An int and a float have the same rep, and the function of the
            // builtin for a float takes an int too.
            if shapes.contains(&Shape::Float) {
                return Some(Shape::Float);
            }
            return shapes.into_iter().next();
        }
        Some(Shape::Union(shapes))
    }

    /// The `key` of `sort`, `sorted`, `min` or `max` at `node`, for items of
    /// the type `item`, and `None` for a `key` of `None`, which is no key.
    fn optional_key(&self, node: &ast::Expr, item: Option<Shape>) -> Result<Option<Expr>, Error> {
        if node.is_none_literal_expr() {
            return Ok(None);
        }
        self.key(node, item).map(Some)
    }

    /// The function of `node`, the `key` of `sort`, `sorted`, `min` or
    /// `max` for items of the type `item`, whose results the prelude
    /// compares.
    fn key(&self, node: &ast::Expr, item: Option<Shape>) -> Result<Expr, Error> {
        let value = self.func_arg(node, item)?;
        let Rep::Func(ty) = value.rep() else {
            return Err(unsupported(node, "a key of this type"));
        };
        if !self.is_ordered(self.func_type_of(ty).ret) {
            return Err(unsupported(node, "a key of this type"));
        }
        Ok(value)
    }

    /// The call at `call` of the function of the module `sort` of the
    /// prelude that sorts `list`, or a copy of it when `copy` holds.
    fn sort_call(
        &self,
        call: &ast::ExprCall,
        list: Expr,
        key: Option<Expr>,
        reverse: Expr,
        copy: bool,
    ) -> Result<Expr, Error> {
        // With a key, the prelude compares the results of the key, which
        // `key` checks.
        let item = self.list_item_of(list.rep());
        if key.is_none() && !item.is_some_and(|item| self.is_ordered(item)) {
            return Err(unsupported(call, "sorted of a list of this type"));
        }
        let (name, args) = match key {
            Some(key) => (
                if copy { "sorted_key" } else { "sort_key" },
                vec![list, key, reverse],
            ),
            None => (if copy { "sorted_of" } else { "sort" }, vec![list, reverse]),
        };
        self.module_call(call, "sort", name, args)
    }

    /// Returns `true` if the prelude compares values of `rep` with `<` and
    /// `>`, `false` otherwise. The checker proves it for an object that is
    /// not a list.
    fn is_ordered(&self, rep: Rep) -> bool {
        match self.list_item_of(rep) {
            // `<` and `>` each take `__lt__` or the reflected `__gt__`, so
            // one answer serves both.
            Some(item) => self.orders(item, CmpOp::Lt),
            // A uniform value finds its order by its class when the program
            // runs.
            None => matches!(
                rep,
                Rep::Int | Rep::Float | Rep::Bool | Rep::Str | Rep::Object(_) | Rep::Uniform
            ),
        }
    }
}

/// The function of the module `consumers` of the prelude for `op`, with a
/// `key` or without one.
fn min_max_name(op: MinMaxOp, key: bool) -> &'static str {
    match (op, key) {
        (MinMaxOp::Min, false) => "min_of",
        (MinMaxOp::Max, false) => "max_of",
        (MinMaxOp::Min, true) => "min_key",
        (MinMaxOp::Max, true) => "max_key",
    }
}

/// Returns `true` if `shape` is `str` or a union of `str`s, `false`
/// otherwise.
fn is_str_shape(shape: Option<&Shape>) -> bool {
    let str = |shape: &Shape| matches!(shape, Shape::Str | Shape::StrLit(_));
    match shape {
        Some(Shape::Union(shapes)) => shapes.iter().all(str),
        shape => shape.is_some_and(str),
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
