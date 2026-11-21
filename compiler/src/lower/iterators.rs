//! The iterators of the prelude, whose classes extend `Iter[T]` of the
//! module `iterators`, and the builtins that make one, as `enumerate`. A
//! `for` over an iterator calls its method `next`, which gives `True` and
//! the next item, or `False` past the last one.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;
use ty_module_resolver::KnownModule;
use ty_python_semantic::types::lowering::{ClassId as CheckerClass, Shape, expr_shape};

use super::call::{is_builtins, is_module};
use super::class::{generated_call, widen};
use super::{Lowering, TypeArg, read, unsupported};
use crate::Error;
use crate::ir::{ClassId, Expr, FuncId, Rep, Site, Stmt};

impl<'a> Lowering<'a, '_> {
    /// The module of the prelude, the name of the class and its type
    /// arguments that stand for `class` with `args`, a class of the stubs
    /// of the builtins or `Iterator` of `typing`, and `None` for another
    /// class. A `zip` of `n` iterables has the class `Zip<n>`, with the
    /// types of the items of its tuples.
    pub(super) fn builtin_iterator(
        &self,
        class: &CheckerClass,
        args: Vec<Shape>,
    ) -> Option<(&'static str, &'static str, Vec<Shape>)> {
        let db = self.model().db();
        if is_module(db, class.file, KnownModule::Typing) && class.name == "Iterator" {
            return Some(("iterators", "Iter", args));
        }
        if is_module(db, class.file, KnownModule::CollectionsAbcInternal) {
            return match class.name.as_str() {
                "dict_keys" => Some(("dict", "DictKeys", args)),
                "dict_values" => Some(("dict", "DictValues", args)),
                "dict_items" => Some(("dict", "DictItems", args)),
                _ => None,
            };
        }
        if !is_builtins(db, class.file) {
            return None;
        }
        match (class.name.as_str(), args.as_slice()) {
            ("reversed", _) => Some(("iterators", "Iter", args)),
            ("range", _) => Some(("range", "Range", args)),
            ("frozenset", _) => Some(("set", "FrozenSet", args)),
            ("enumerate", _) => Some(("iterators", "Enumerate", args)),
            ("map", _) => Some(("iterators", "Map", args)),
            ("filter", _) => Some(("iterators", "Filter", args)),
            ("zip", [Shape::Tuple(items)]) => {
                let name =
                    ["Zip1", "Zip2", "Zip3", "Zip4", "Zip5"].get(items.len().checked_sub(1)?)?;
                Some(("iterators", name, items.clone()))
            }
            _ => None,
        }
    }

    /// Returns `true` if `class` is a copy of `Iter` of the prelude or
    /// descends from one, `false` otherwise.
    pub(super) fn is_iterator(&self, class: ClassId) -> bool {
        self.iter_base(class).is_some()
    }

    /// The copy of `Iter` of the prelude that `class` is or descends from,
    /// and `None` for a class that is no iterator.
    fn iter_base(&self, class: ClassId) -> Option<ClassId> {
        self.classes
            .borrow()
            .chain(class)
            .find(|class| self.is_copy(*class, "iterators", "Iter"))
    }

    /// The rep of the items of an iterator of `rep`, and `None` for a rep of
    /// another type.
    pub(super) fn iterator_item(&self, rep: Rep) -> Option<Rep> {
        let Rep::Object(class) = rep else {
            return None;
        };
        if let Some(iter) = self.own_iter(class) {
            let it = self.funcs.borrow().get(iter).ret;
            return self.iterator_item(it);
        }
        if !self.is_iterator(class) {
            return None;
        }
        let next = self.method(class, "next")?.func();
        let step = self.funcs.borrow().get(next).ret.class()?;
        Some(self.classes.borrow().get(step).fields.get(1)?.1)
    }

    /// What the type variable of `Iter` stands for in the copy of `Iter`
    /// that `class`, an iterator, descends from.
    fn iterator_arg(&self, class: ClassId) -> TypeArg {
        let iter = self.iter_base(class).expect("an iterator");
        let mut args = self.copy_args(iter).expect("a copy of Iter");
        args.remove(0)
    }

    /// The copy of the class `name` of the module `module` of the prelude
    /// for `args`.
    fn iterator_class(&self, module: &str, name: &str, args: Vec<TypeArg>) -> ClassId {
        let unit = self.prelude_unit(module).expect("a module of the prelude");
        self.prelude_class_of(unit, name, args)
            .expect("an iterator of the prelude")
    }

    /// A new iterator over the value of `node`, which runs.
    pub(super) fn iter_of(&self, node: &ast::Expr) -> Result<Expr, Error> {
        let iterable = self.iterable_of(node)?;
        self.iter_over(node, iterable)
    }

    /// The value of `node`, which runs, and the class of the iterator of
    /// the prelude for a `dict`, a part of a `dict` or a `set`, which a
    /// loop over the part makes without a view.
    fn iterable_of(&self, node: &ast::Expr) -> Result<(Expr, Option<ClassId>), Error> {
        let Some((value, part)) = self.dict_loop(node) else {
            return Ok((self.iterable(node)?, None));
        };
        let value = self.iterable(value)?;
        let Some(class) = value.rep().class() else {
            return Err(unsupported(node, "an iterable of this type"));
        };
        let args = self.copy_args(class).expect("a copy of Dict or of Set");
        let (module, name) = match part {
            None => ("set", "SetIter"),
            Some("keys") => ("dict", "DictKeyIter"),
            Some("values") => ("dict", "DictValueIter"),
            Some(_) => ("dict", "DictItemIter"),
        };
        Ok((value, Some(self.iterator_class(module, name, args))))
    }

    /// A new iterator over `value`, the value of `node` that
    /// [`Self::iterable_of`] gives with `class`.
    fn iter_over(
        &self,
        node: &ast::Expr,
        (value, class): (Expr, Option<ClassId>),
    ) -> Result<Expr, Error> {
        let site = self.site(node.range());
        match class {
            Some(class) => Ok(self.new_copy(class, vec![value], site)),
            None => self.iter_from(node, value, site),
        }
    }

    /// The arguments of a call of a builtin, with a new iterator over each
    /// iterable. As in CPython, `iter` runs once every argument ran, so a
    /// change of a `dict` by a later argument does not break the iterator
    /// of the `dict`. `stmts` gets the arguments that run before the first
    /// iterator.
    fn iterator_args(
        &self,
        stmts: &mut Vec<Stmt>,
        args: Vec<IteratorArg>,
    ) -> Result<Vec<Expr>, Error> {
        let iterables = args
            .iter()
            .filter(|arg| matches!(arg, IteratorArg::Iterable(_)))
            .count();
        let wait = iterables > 1 || !matches!(args.last(), Some(IteratorArg::Iterable(_)));
        let mut held = Vec::new();
        for arg in args {
            let (node, (value, class)) = match arg {
                IteratorArg::Iterable(node) => (Some(node), self.iterable_of(node)?),
                IteratorArg::Value(value) => (None, (value, None)),
            };
            let value = match wait {
                true => read(self.hold(stmts, value)),
                false => value,
            };
            held.push((node, (value, class)));
        }
        held.into_iter()
            .map(|(node, value)| match node {
                Some(node) => self.iter_over(node, value),
                None => Ok(value.0),
            })
            .collect()
    }

    /// A new iterator over `value`, the value of `node`, and `value` itself
    /// when it is an iterator, as `iter` gives.
    pub(super) fn iter_from(
        &self,
        node: &ast::Expr,
        value: Expr,
        site: Site,
    ) -> Result<Expr, Error> {
        if let Rep::Object(class) = value.rep() {
            if self.is_iterator(class) {
                return Ok(value);
            }
            if let Some(iter) = self.own_iter(class) {
                return Ok(self.call_own(iter, value, site));
            }
        }
        self.sequence_iter(node, value, ["ListIter", "TupleIter", "StrIter"], site)
    }

    /// A new object of the class of `names` for a `list`, a `tuple` or a
    /// `str` over `value`, the value of `node`. A value of another type is
    /// unsupported.
    fn sequence_iter(
        &self,
        node: &ast::Expr,
        mut value: Expr,
        [list, tuple, str]: [&str; 3],
        site: Site,
    ) -> Result<Expr, Error> {
        if let Some(class) = self.tuple_object(value.rep()) {
            if self.is_empty_tuple(class) {
                return Err(unsupported(node, "an iterable of this type"));
            }
            value = self.as_copy(node, value)?.1;
        }
        let rep = value.rep();
        let (name, args) = if let Some(class) = self.list_object(rep) {
            (list, self.copy_args(class).expect("a copy of List"))
        } else if let Some(class) = self.tuple_copy(rep) {
            (tuple, self.copy_args(class).expect("a copy of Tuple"))
        } else if rep == Rep::Str {
            (str, Vec::new())
        } else {
            return Err(unsupported(node, "an iterable of this type"));
        };
        let class = self.iterator_class("iterators", name, args);
        Ok(self.new_copy(class, vec![value], site))
    }

    /// The method `iter` of `class`, a class of the prelude that is no
    /// iterator and gives one, and `None` for another class.
    pub(super) fn own_iter(&self, class: ClassId) -> Option<FuncId> {
        if self.copy_file(class).is_none() || self.is_iterator(class) {
            return None;
        }
        self.method_func(class, "iter")
    }

    /// `receiver.keys()`, `receiver.values()` or `receiver.items()` of
    /// `call`, a view of `receiver`, a `dict`, and `None` for the call of
    /// another method.
    pub(super) fn dict_view(
        &self,
        call: &ast::ExprCall,
        name: &str,
        receiver: &Expr,
    ) -> Option<ClassId> {
        let class = receiver.rep().class()?;
        if !self.is_copy(class, "dict", "Dict") || !call.arguments.is_empty() {
            return None;
        }
        let view = match name {
            "keys" => "DictKeys",
            "values" => "DictValues",
            "items" => "DictItems",
            _ => return None,
        };
        let args = self.copy_args(class).expect("a copy of Dict");
        Some(self.iterator_class("dict", view, args))
    }

    /// Returns `true` if `class` is a view of the keys or of the items of a
    /// `dict`, `false` otherwise. CPython compares such a view as a `set`,
    /// which the compiler does not do yet.
    pub(super) fn is_set_view(&self, class: ClassId) -> bool {
        self.is_copy(class, "dict", "DictKeys") || self.is_copy(class, "dict", "DictItems")
    }

    /// The call of `method`, a method without parameters other than `self`,
    /// on `object`.
    pub(super) fn call_own(&self, method: FuncId, object: Expr, site: Site) -> Expr {
        let rep = self.funcs.borrow().get(method).ret;
        generated_call(
            method,
            vec![widen(object, self.self_rep(method))],
            rep,
            site,
        )
    }

    /// `range(stop)`, `range(start, stop)` or `range(start, stop, step)`
    /// as a value, an object of `Range` of the prelude.
    pub(super) fn range_value(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        if !call.arguments.keywords.is_empty() {
            return Err(unsupported(call, "a range with these arguments"));
        }
        let mut args = call
            .arguments
            .args
            .iter()
            .map(|arg| self.int_operand(arg))
            .collect::<Result<Vec<_>, Error>>()?;
        match args.len() {
            1 => {
                args.insert(0, Expr::Int(0));
                args.push(Expr::Int(1));
            }
            2 => args.push(Expr::Int(1)),
            3 => {}
            _ => return Err(unsupported(call, "a range with these arguments")),
        }
        let class = self.iterator_class("range", "Range", Vec::new());
        Ok(self.new_copy(class, args, self.site(call.range())))
    }

    /// The call of the method `next` of `it`, an iterator, which finds the
    /// method of the exact class of the iterator when a class of the
    /// prelude extends the class of `it`.
    fn next_call(&self, it: Expr, site: Site) -> Expr {
        let class = it.rep().class().expect("an iterator");
        let method = self.method(class, "next").expect("an iterator with next");
        let func = if self.is_extended(class) {
            self.method_slot(class, method)
        } else {
            method.func()
        };
        let rep = self.funcs.borrow().get(func).ret;
        generated_call(func, vec![widen(it, self.self_rep(func))], rep, site)
    }

    /// `for target in ...` over `it`, an iterator, with the code that
    /// `body` gives and the `else` of `else_`. A hidden variable holds what
    /// `next` gives, and the body reads its fields.
    pub(super) fn for_iter(
        &self,
        target: &ast::Expr,
        it: Expr,
        site: Site,
        body: &mut dyn FnMut() -> Result<Vec<Stmt>, Error>,
        else_: &'a [ast::Stmt],
    ) -> Result<Vec<Stmt>, Error> {
        let mut stmts = Vec::new();
        let it = self.hold(&mut stmts, it);
        let mut next_stmts = Vec::new();
        let step = self.hold(&mut next_stmts, self.next_call(read(it), site));
        let field = |i: usize| {
            let object = read(step);
            let class = object.rep().class().expect("a tuple");
            self.field_at(object, class, i)
        };
        let mut lowered = self.assign_to(target, field(1))?;
        lowered.extend(body()?);
        stmts.push(Stmt::While {
            cond: Expr::Block {
                stmts: next_stmts,
                value: Box::new(field(0)),
            },
            body: lowered,
            else_: self.body(else_)?,
        });
        Ok(stmts)
    }

    /// `enumerate(iterable)` or `enumerate(iterable, start)`, an object of
    /// `Enumerate` of the prelude over an iterator of `iterable`.
    pub(super) fn enumerate(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let (iterable, start) = match (&*call.arguments.args, &*call.arguments.keywords) {
            ([iterable], []) => (iterable, None),
            ([iterable, start], []) => (iterable, Some(start)),
            ([iterable], [keyword])
                if keyword
                    .arg
                    .as_ref()
                    .is_some_and(|arg| arg.as_str() == "start") =>
            {
                (iterable, Some(&keyword.value))
            }
            _ => return Err(unsupported(call, "this call of enumerate")),
        };
        let Some(Rep::Object(class)) = self.rep_of(expr_shape(self.model(), call)) else {
            return Err(unsupported(call, "this call of enumerate"));
        };
        let mut args = vec![IteratorArg::Iterable(iterable)];
        if let Some(start) = start {
            args.push(IteratorArg::Value(self.int_operand(start)?));
        }
        let mut stmts = Vec::new();
        let mut args = self.iterator_args(&mut stmts, args)?;
        if start.is_none() {
            args.push(Expr::Int(0));
        }
        self.new_iterator(call, class, stmts, args)
    }

    /// `zip` of one to five iterables, and `strict`, an object of a class
    /// `Zip<n>` of the prelude over an iterator of each iterable.
    pub(super) fn zip(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let strict = match &*call.arguments.keywords {
            [] => None,
            [keyword]
                if keyword
                    .arg
                    .as_ref()
                    .is_some_and(|arg| arg.as_str() == "strict") =>
            {
                Some(&keyword.value)
            }
            _ => return Err(unsupported(call, "this call of zip")),
        };
        let Some(Rep::Object(class)) = self.rep_of(expr_shape(self.model(), call)) else {
            return Err(unsupported(call, "this call of zip"));
        };
        let mut args: Vec<IteratorArg> = call
            .arguments
            .args
            .iter()
            .map(IteratorArg::Iterable)
            .collect();
        if let Some(strict) = strict {
            let value = self.expr(strict)?;
            args.push(IteratorArg::Value(self.truth(value, strict, strict)?));
        }
        let mut stmts = Vec::new();
        let mut args = self.iterator_args(&mut stmts, args)?;
        if strict.is_none() {
            args.push(Expr::Bool(false));
        }
        self.new_iterator(call, class, stmts, args)
    }

    /// `map` of a function and one to five iterables, an object of a class
    /// `Map<n>` of the prelude over an iterator of each iterable. The items
    /// of each iterator go to the function, whose results come out.
    pub(super) fn map(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let (func, iterables) = match (&*call.arguments.args, &*call.arguments.keywords) {
            ([func, iterables @ ..], []) if (1..=5).contains(&iterables.len()) => (func, iterables),
            _ => return Err(unsupported(call, "this call of map")),
        };
        let Some(Rep::Object(map)) = self.rep_of(expr_shape(self.model(), call)) else {
            return Err(unsupported(call, "this call of map"));
        };
        let func = IteratorArg::Value(self.expr(func)?);
        let args = std::iter::once(func)
            .chain(iterables.iter().map(IteratorArg::Iterable))
            .collect();
        let mut stmts = Vec::new();
        let args = self.iterator_args(&mut stmts, args)?;
        let mut types: Vec<TypeArg> = args
            .iter()
            .skip(1)
            .map(|it| self.iterator_arg(it.rep().class().expect("an iterator")))
            .collect();
        types.extend(self.copy_args(map).expect("a copy of Map"));
        let class = self.iterator_class("iterators", &format!("Map{}", iterables.len()), types);
        self.new_iterator(call, class, stmts, args)
    }

    /// `filter` of a function, or of `None`, and an iterable, an object of a
    /// class of the prelude that extends `Filter[T]`. With `None`, an item
    /// passes when it is true, and an iterable whose items may be `None`
    /// gives the items of the type `T` that the checker gives.
    pub(super) fn filter(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let ([func, iterable], []) = (&*call.arguments.args, &*call.arguments.keywords) else {
            return Err(unsupported(call, "this call of filter"));
        };
        let Some(Rep::Object(filter)) = self.rep_of(expr_shape(self.model(), call)) else {
            return Err(unsupported(call, "this call of filter"));
        };
        let item = self.copy_args(filter).expect("a copy of Filter").remove(0);
        if func.is_none_literal_expr() {
            let it = self.iter_of(iterable)?;
            let from = self.iterator_arg(it.rep().class().expect("an iterator"));
            let name = if from == item {
                "FilterTrue"
            } else {
                "FilterNotNone"
            };
            let class = self.iterator_class("iterators", name, vec![item]);
            return self.new_iterator(call, class, Vec::new(), vec![it]);
        }
        let func = self.expr(func)?;
        let Rep::Func(ty) = func.rep() else {
            return Err(unsupported(call, "this call of filter"));
        };
        let ret = self.func_type_of(ty).ret;
        // A type variable never stands for `None`.
        if ret == Rep::None {
            return Err(unsupported(call, "this call of filter"));
        }
        let it = self.iter_of(iterable)?;
        let result = TypeArg {
            rep: ret,
            classes: Vec::new(),
        };
        let class = self.iterator_class("iterators", "FilterBy", vec![item, result]);
        self.new_iterator(call, class, Vec::new(), vec![func, it])
    }

    /// `reversed` of a `list`, a `tuple`, a `str`, a `dict` or a view of a
    /// `dict`, an iterator of the prelude that gives the items from the
    /// last one.
    pub(super) fn reversed(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let ([node], []) = (&*call.arguments.args, &*call.arguments.keywords) else {
            return Err(unsupported(call, "this call of reversed"));
        };
        if let Some((value, part)) = self.dict_loop(node) {
            let value = self.iterable(value)?;
            let name = match part {
                Some("keys") => "DictRevKeyIter",
                Some("values") => "DictRevValueIter",
                Some("items") => "DictRevItemIter",
                _ => return Err(unsupported(call, "this call of reversed")),
            };
            let args = self.copy_args(value.rep().class().expect("a dict"));
            let class = self.iterator_class("dict", name, args.expect("a copy of Dict"));
            return self.new_iterator(call, class, Vec::new(), vec![value]);
        }
        let value = self.iterable(node)?;
        if let Some(class) = value.rep().class()
            && self.copy_file(class).is_some()
            && let Some(reversed) = self.method_func(class, "reversed")
        {
            return Ok(self.call_own(reversed, value, self.site(call.range())));
        }
        let names = ["ListRevIter", "TupleRevIter", "StrRevIter"];
        self.sequence_iter(node, value, names, self.site(call.range()))
    }

    /// A new object of `class`, an iterator of the prelude, from `args`,
    /// for `call`, after `stmts`. An iterator whose items the parameter of
    /// `class` does not hold is unsupported, and so is a function, the
    /// first argument of `map` or `filter`, whose parameters have other
    /// types than the items.
    fn new_iterator(
        &self,
        call: &ast::ExprCall,
        class: ClassId,
        stmts: Vec<Stmt>,
        args: Vec<Expr>,
    ) -> Result<Expr, Error> {
        let (_, init) = self.plain_init(class).expect("an iterator with __init__");
        let params = self.funcs.borrow().get(init).params.clone();
        let args = args
            .into_iter()
            .zip(params)
            .map(|(arg, rep)| {
                let func = matches!(arg.rep(), Rep::Func(_));
                self.coerce(arg, rep)
                    .ok_or_else(|| match call.arguments.args.first() {
                        Some(node) if func => {
                            unsupported(node, "a function whose parameters differ from the items")
                        }
                        _ => unsupported(call, "an iterator of this type"),
                    })
            })
            .collect::<Result<Vec<_>, Error>>()?;
        let object = self.new_copy(class, args, self.site(call.range()));
        Ok(match stmts.is_empty() {
            true => object,
            false => Expr::Block {
                stmts,
                value: Box::new(object),
            },
        })
    }
}

/// An argument of a call of a builtin that takes iterators.
enum IteratorArg<'n> {
    /// An iterable, which the builtin takes an iterator of.
    Iterable(&'n ast::Expr),
    /// Another argument, which ran.
    Value(Expr),
}
