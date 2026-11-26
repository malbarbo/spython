//! The builtins that consume an iterable: `sum`, `min`, `max`, `any`,
//! `all` and `sorted`, which the modules `consumers` and `sort` of the
//! prelude give, and the method `sort` of a list. Each builtin takes a list
//! or a generator expression.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;
use ty_python_semantic::types::lowering::expr_shape;

use super::generator::Consume;
use super::{Lowering, read, unsupported};
use crate::Error;
use crate::ir::{CmpOp, Expr, MinMaxOp, Rep, Stmt};

impl Lowering<'_, '_> {
    /// `sum(xs)` or `sum(xs, start)` of a list of numbers, or of a list of
    /// lists with a list as `start`. A generator gives its first iterable
    /// before `start`, and its values after, as in CPython.
    pub(super) fn sum(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let (arg, start) = match (&*call.arguments.args, &*call.arguments.keywords) {
            ([arg], []) => (arg, None),
            ([arg, start], []) => (arg, Some(start)),
            ([arg], [keyword])
                if keyword
                    .arg
                    .as_ref()
                    .is_some_and(|arg| arg.as_str() == "start") =>
            {
                (arg, Some(&keyword.value))
            }
            _ => return Err(unsupported(call, "this call of sum")),
        };
        let mut stmts = Vec::new();
        let list = match arg {
            ast::Expr::Generator(generator) => {
                let (first, values) = self.generator_call(call, generator, Consume::List)?;
                stmts = first;
                values
            }
            arg => self.expr(arg)?,
        };
        let generator = arg.is_generator_expr();
        let start = match start {
            Some(start) => self.expr(start)?,
            None => Expr::Int(0),
        };
        let numbers = || self.is_number_shape(expr_shape(self.model(), call));
        let name = match (self.list_class(list.rep()), start.rep()) {
            (_, Rep::Str) => "sum_str",
            (Some(_), Rep::Int | Rep::Float | Rep::Uniform) if numbers() => "sum_numbers",
            (_, Rep::Bool) => return Err(unsupported(call, "sum with a start of bool")),
            // The checker says that the uniform items of the list are lists.
            (Some(_), start) if self.list_class(start).is_some() => "sum_lists",
            (Some(_), _) => return Err(unsupported(arg, "sum of a list of this type")),
            (None, _) => return Err(unsupported(arg, "sum of this iterable")),
        };
        let start = match name {
            "sum_numbers" => self
                .coerce(start, Rep::Uniform)
                .expect("a number in a union"),
            _ => start,
        };
        let args = if name == "sum_str" {
            // CPython refuses a `str` before it runs the generator.
            if !generator {
                stmts.push(Stmt::Expr(list));
            }
            vec![start]
        } else if generator {
            // The generator runs after `start`.
            let start = read(self.hold(&mut stmts, start));
            vec![list, start]
        } else {
            vec![list, start]
        };
        let value = self.module_call(call, "consumers", name, args)?;
        Ok(if stmts.is_empty() {
            value
        } else {
            Expr::Block {
                stmts,
                value: Box::new(value),
            }
        })
    }

    /// `min(xs)` or `max(xs)` of `arg`, a list of numbers, of `str`s or of
    /// objects.
    pub(super) fn min_max_of(
        &self,
        call: &ast::ExprCall,
        arg: &ast::Expr,
        op: MinMaxOp,
    ) -> Result<Expr, Error> {
        let list = self.consumed_list(call, arg)?;
        // CPython compares each value as the generator gives it, and a
        // method of a class may write between two values.
        if let ast::Expr::Generator(generator) = arg
            && !self
                .classes_in(expr_shape(self.model(), &*generator.elt))
                .is_empty()
        {
            return Err(unsupported(arg, "min or max of a generator of objects"));
        }
        let list = self.ordered_list(arg, list)?;
        self.module_call(call, "consumers", min_max_name(op, false), vec![list])
    }

    /// `min` or `max` with a `key`, of a list or of two or more values of
    /// one type, which go in a list. CPython calls `key` for each value as
    /// it comes, and compares the result with the result of the extreme so
    /// far, with `<` for `min` and `>` for `max`. A `key` of `None` is no
    /// key, and then the values themselves need the order.
    pub(super) fn min_max_key(&self, call: &ast::ExprCall, op: MinMaxOp) -> Result<Expr, Error> {
        let key = match &*call.arguments.keywords {
            [keyword]
                if keyword
                    .arg
                    .as_ref()
                    .is_some_and(|arg| arg.as_str() == "key") =>
            {
                self.optional_key(&keyword.value)?
            }
            _ => return Err(unsupported(call, "min or max with these keyword arguments")),
        };
        let list = match &*call.arguments.args {
            [] => return Err(unsupported(call, "min or max of an iterable")),
            // CPython calls `key` for each value as the generator gives it.
            [arg] if arg.is_generator_expr() => {
                return Err(unsupported(arg, "min or max of a generator with a key"));
            }
            [arg] => {
                let list = self.expr(arg)?;
                match key {
                    None => self.ordered_list(arg, list)?,
                    Some(_) if self.list_item_of(list.rep()).is_some() => list,
                    Some(_) => return Err(unsupported(arg, "min or max of this iterable")),
                }
            }
            args => {
                let items = args
                    .iter()
                    .map(|arg| self.expr(arg))
                    .collect::<Result<Vec<_>, _>>()?;
                self.values_list(call, items, key.is_none())?
            }
        };
        let name = min_max_name(op, key.is_some());
        let args = std::iter::once(list).chain(key).collect();
        self.module_call(call, "consumers", name, args)
    }

    /// `any(xs)` or `all(xs)`, which `consume` gives, of a list or of a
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
        let list = self.expr(arg)?;
        if self.list_class(list.rep()).is_none() {
            return Err(unsupported(arg, "any or all of this iterable"));
        }
        let name = match consume {
            Consume::Any => "any_of",
            Consume::All => "all_of",
            Consume::List => unreachable!("any or all"),
        };
        self.module_call(call, "consumers", name, vec![list])
    }
}

impl Lowering<'_, '_> {
    /// `xs.sort(key=key, reverse=reverse)` of `list`, the value of `xs`.
    pub(super) fn list_sort(&self, call: &ast::ExprCall, list: Expr) -> Result<Expr, Error> {
        if !call.arguments.args.is_empty() {
            return Err(unsupported(call, "a call of sort with these arguments"));
        }
        let (key, reverse) = self.sort_options(call)?;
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
        let (mut stmts, items) = match arg {
            ast::Expr::Generator(generator) => {
                self.generator_call(call, generator, Consume::List)?
            }
            arg => {
                let value = self.iterable(arg)?;
                if self.list_class(value.rep()).is_some() {
                    let (key, reverse) = self.sort_options(call)?;
                    return self.sort_call(call, value, key, reverse, true);
                }
                let mut stmts = Vec::new();
                let value = read(self.hold(&mut stmts, value));
                (stmts, self.items_list(arg, value)?)
            }
        };
        let (key, reverse) = self.sort_options(call)?;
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
        Ok(Expr::Block {
            stmts,
            value: Box::new(read(list)),
        })
    }

    /// A new list of the items of `value`, the value of the iterable `arg`.
    pub(super) fn items_list(&self, arg: &ast::Expr, value: Expr) -> Result<Expr, Error> {
        let it = self.iter_from(arg, value, self.site(arg.range()))?;
        self.module_call(arg, "iterators", "items_of", vec![it])
    }

    /// The `key` and the `reverse` of `call`, a call of `sort` or of
    /// `sorted`, in the order of the call. A `key` of `None` is no key.
    fn sort_options(&self, call: &ast::ExprCall) -> Result<(Option<Expr>, Expr), Error> {
        let mut key = None;
        let mut reverse = Expr::Bool(false);
        for keyword in &call.arguments.keywords {
            match keyword.arg.as_ref().map(ast::Identifier::as_str) {
                Some("key") => key = self.optional_key(&keyword.value)?,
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
        self.module_call(call, "consumers", min_max_name(op, false), vec![list])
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

    /// `list`, the value of `arg`, the list of `min` or `max`, which has to
    /// hold items that the prelude compares.
    fn ordered_list(&self, arg: &ast::Expr, list: Expr) -> Result<Expr, Error> {
        match self.list_item_of(list.rep()) {
            Some(item) if self.is_ordered(item) => Ok(list),
            Some(_) => Err(unsupported(arg, "min or max of a list of this type")),
            None => Err(unsupported(arg, "min or max of this iterable")),
        }
    }

    /// The `key` of `sort`, `sorted`, `min` or `max` at `node`, and `None`
    /// for a `key` of `None`, which is no key.
    fn optional_key(&self, node: &ast::Expr) -> Result<Option<Expr>, Error> {
        if node.is_none_literal_expr() {
            return Ok(None);
        }
        self.key(node).map(Some)
    }

    /// The function of `node`, the `key` of `sort`, `sorted`, `min` or
    /// `max`, whose results the prelude compares.
    fn key(&self, node: &ast::Expr) -> Result<Expr, Error> {
        let value = self.expr(node)?;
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
