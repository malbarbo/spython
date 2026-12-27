//! The displays and the constructor of `dict`, and the update of one.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;

use super::build::{generated_call, read};
use super::prelude_class::PreludeClass;
use super::set::{BIG_SET, Other};
use super::shapes::{Shape, expr_shape};
use super::structural::Kind;
use super::{Lowering, unsupported};
use crate::Error;
use crate::ir::{ClassId, Expr, FuncId, Rep, Site, Stmt};

/// The most items of a run of a display of a `dict`. Each item takes two
/// places on the stack of CPython, and `compiler_dict` closes a run when
/// it holds more than `BIG_SET / 2` items and one more comes.
const DICT_RUN: usize = BIG_SET / 2 + 2;

/// The statements that hold the arguments of a call that puts items in a
/// `dict`, the positional argument with its value, and the arrays of the
/// keys and of the values of the keyword arguments.
type DictArgs<'n> = (Vec<Stmt>, Option<(&'n ast::Expr, Expr)>, Option<[Expr; 2]>);

impl Lowering<'_, '_> {
    /// A literal of `dict`, an object of the copy of the class `Dict` of
    /// the prelude.
    pub(super) fn dict(&self, expr: &ast::Expr, dict: &ast::ExprDict) -> Result<Expr, Error> {
        let class = self
            .prelude_class_of_node(expr)
            .ok_or_else(|| self.unsupported_type(dict, "a dict of this type"))?;
        let site = self.site(expr.range());
        let seen = match expr_shape(self.model(), expr) {
            Some(Shape::Dict(key, _)) => self.hash_may_call(*key),
            _ => true,
        };
        // As `compiler_dict` does, each run of at most `DICT_RUN` items
        // makes a `dict`. The first run, empty when a `**` comes first, is
        // the target, and then each `**` and each later run merge into it
        // in turn, as `DICT_UPDATE` does.
        let mut rest = &dict.items[..];
        let first = self.dict_run(class, &mut rest, seen, site)?;
        if rest.is_empty() {
            return Ok(first);
        }
        let mut stmts = Vec::new();
        let target = self.hold(&mut stmts, first);
        while let Some((item, tail)) = rest.split_first() {
            let put = match item.key {
                None => {
                    rest = tail;
                    self.dict_spread(class, read(target), &item.value, site)?
                }
                Some(_) => {
                    let run = self.dict_run(class, &mut rest, seen, site)?;
                    let from_dict = self
                        .method_func(class, "from_dict")
                        .expect("Dict has from_dict");
                    generated_call(from_dict, vec![read(target), run], Rep::Object(class), site)
                }
            };
            stmts.push(Stmt::Expr(put));
        }
        Ok(Expr::block(stmts, read(target)))
    }

    /// A new `dict` of `class` with the items at the start of `rest`, up
    /// to its first `**` item, which `rest` then leaves out. When `seen`
    /// is `true`, the `hash` of a key may show the order in which the keys
    /// go in, and the run stops at `DICT_RUN` items. Otherwise the order
    /// does not show, and the run takes all of them.
    fn dict_run(
        &self,
        class: ClassId,
        rest: &mut &[ast::DictItem],
        seen: bool,
        site: Site,
    ) -> Result<Expr, Error> {
        let n = rest
            .iter()
            .take(if seen { DICT_RUN } else { usize::MAX })
            .take_while(|item| item.key.is_some())
            .count();
        let (items, tail) = rest.split_at(n);
        *rest = tail;
        self.dict_of_items(class, items, seen, site)
    }

    /// Returns `true` if the `hash` of a value of `shape`, or the `==` of
    /// two of them, may call a method of the program, `false` otherwise.
    /// Only such a method shows when an item of a display goes in.
    pub(super) fn hash_may_call(&self, shape: Shape) -> bool {
        !self.classes_in(Some(shape)).is_empty()
    }

    /// The call that merges the mapping `node`, a `**` item of a display,
    /// into `target`, a `dict` of `class`. A `dict` of `class` merges its
    /// table. A `dict` of another type gives its items in turn, which
    /// takes the `hash` of each key again, so its keys have to be values
    /// whose `hash` calls no method.
    fn dict_spread(
        &self,
        class: ClassId,
        target: Expr,
        node: &ast::Expr,
        site: Site,
    ) -> Result<Expr, Error> {
        let mut value = self.expr(node)?;
        if value.rep() != Rep::Object(class) {
            let keys = match expr_shape(self.model(), node) {
                Some(Shape::Dict(key, _)) => Some(*key),
                _ => None,
            };
            let other = value
                .rep()
                .class()
                .filter(|&other| self.is_prelude_class(other, PreludeClass::Dict));
            let (Some(other), Some(keys)) = (other, keys) else {
                return Err(self.unsupported_type(node, "a ** item of this type"));
            };
            if self.hash_may_call(keys) {
                return Err(unsupported(node, "a ** item of a dict of objects"));
            }
            let items = self.method_func(other, "items").expect("Dict has items");
            value = self.call_own(items, value, Vec::new(), site);
        }
        self.dict_put(class, target, (node, value), site)
    }

    /// A new `dict` of `class` with the keys and the values of `items`,
    /// none of them a `**` item. Each key and each value runs in order,
    /// and then the method `done` takes the array of the keys and the
    /// array of the values, and puts the items in the `dict`, as
    /// `BUILD_MAP` does. When `seen` is `true`, more than `BIG_SET / 2` items
    /// go in one at a time, right after their value runs, as `MAP_ADD`
    /// puts them.
    fn dict_of_items(
        &self,
        class: ClassId,
        items: &[ast::DictItem],
        seen: bool,
        site: Site,
    ) -> Result<Expr, Error> {
        let empty = || self.new_copy(class, Vec::new(), site);
        if items.is_empty() {
            return Ok(empty());
        }
        let (setitem, key_rep, value_rep) = self.dict_setitem(class);
        let mut stmts = Vec::new();
        let target = (seen && items.len() * 2 > BIG_SET).then(|| self.hold(&mut stmts, empty()));
        // The keys and the values run in turns, and each array takes its
        // items from the locals that keep them.
        let (mut keys, mut values) = (Vec::new(), Vec::new());
        for item in items {
            let key = item.key.as_ref().expect("an item with a key");
            let key = self.literal_item(key, key_rep)?;
            let value = self.literal_item(&item.value, value_rep)?;
            match target {
                Some(target) => stmts.push(Stmt::Expr(self.call_own(
                    setitem,
                    read(target),
                    vec![key, value],
                    site,
                ))),
                None => {
                    keys.push(self.kept(&mut stmts, key));
                    values.push(self.kept(&mut stmts, value));
                }
            }
        }
        if let Some(target) = target {
            return Ok(Expr::block(stmts, read(target)));
        }
        Ok(Expr::block(
            stmts,
            self.dict_done(class, (keys, values), site),
        ))
    }

    /// A new `dict` of `class` with `keys` and `values`, which the method
    /// `done` puts in. The array of the keys runs before the array of the
    /// values.
    pub(super) fn dict_done(
        &self,
        class: ClassId,
        (keys, values): (Vec<Expr>, Vec<Expr>),
        site: Site,
    ) -> Expr {
        let done = self.method_func(class, "done").expect("Dict has done");
        let params = self.funcs.borrow().get(done).params.clone();
        let [_, Rep::Array(key_array), Rep::Array(value_array)] = params[..] else {
            unreachable!("done takes an array of keys and an array of values");
        };
        let args = vec![
            self.new_copy(class, Vec::new(), site),
            Expr::Array {
                array: key_array,
                items: keys,
            },
            Expr::Array {
                array: value_array,
                items: values,
            },
        ];
        generated_call(done, args, Rep::Object(class), site)
    }

    /// The method `__setitem__` of the copy `class` of `Dict`, with the
    /// rep of its keys and the rep of its values.
    pub(super) fn dict_setitem(&self, class: ClassId) -> (FuncId, Rep, Rep) {
        let setitem = self
            .method_func(class, "__setitem__")
            .expect("Dict has __setitem__");
        let funcs = self.funcs.borrow();
        let [_, key_rep, value_rep] = funcs.get(setitem).params[..] else {
            unreachable!("__setitem__ takes a key and a value");
        };
        (setitem, key_rep, value_rep)
    }

    /// `dict()` or `dict(x)` of a `dict` or of an iterable of pairs, each
    /// with keyword arguments or not, a new `dict` of the type that the
    /// checker gives the call. The arguments run first. Then the `dict`
    /// takes the items of `x` and the keyword arguments, in order, as
    /// `dict_vectorcall` does.
    pub(super) fn dict_call(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let class = self
            .prelude_class_of_node(call)
            .filter(|&class| self.is_prelude_class(class, PreludeClass::Dict))
            .ok_or_else(|| self.unsupported_type(call, "a dict of this type"))?;
        let site = self.site(call.range());
        let (stmts, arg, keywords) = self.dict_args((call, "dict"), class, &call.arguments.args)?;
        let mut dict = self.new_copy(class, Vec::new(), site);
        if let Some(arg) = arg {
            dict = self.dict_put(class, dict, arg, site)?;
        }
        if let Some([keys, values]) = keywords {
            let put = self
                .method_func(class, "put_items")
                .expect("Dict has put_items");
            dict = generated_call(put, vec![dict, keys, values], Rep::Object(class), site);
        }
        Ok(Expr::block(stmts, dict))
    }

    /// `d.update(x)` of a `dict` or of an iterable of pairs, with keyword
    /// arguments or not, where `receiver` is the value of `d` and `args`
    /// are the positional arguments. As in `dict_update_common`, the
    /// `dict` takes the items of `x` and then merges the keyword arguments.
    pub(super) fn dict_update(
        &self,
        call: &ast::ExprCall,
        receiver: Expr,
        args: &[ast::Expr],
    ) -> Result<Expr, Error> {
        let class = receiver
            .rep()
            .class()
            .expect("the receiver of a method of Dict");
        let site = self.site(call.range());
        let mut stmts = Vec::new();
        let target = self.hold(&mut stmts, receiver);
        let (held, arg, keywords) = self.dict_args((call, "update of dict"), class, args)?;
        stmts.extend(held);
        if let Some(arg) = arg {
            stmts.push(Stmt::Expr(self.dict_put(class, read(target), arg, site)?));
        }
        if let Some([keys, values]) = keywords {
            let put = self
                .method_func(class, "update_items")
                .expect("Dict has update_items");
            let put = self.call_own(put, read(target), vec![keys, values], site);
            stmts.push(Stmt::Expr(put));
        }
        Ok(Expr::block(stmts, Expr::None))
    }

    /// `dict.fromkeys(x)` or `dict.fromkeys(x, value)`, a new `dict` of the
    /// type that the checker gives the call, with each item of the iterable
    /// `x` as a key of `value`, or of `None`. As in `_PyDict_FromKeys`, a
    /// `dict` and a `set` give their keys with the hashes that they keep,
    /// and another iterable gives each key to `hash` as it comes.
    pub(super) fn dict_fromkeys(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let class = self
            .prelude_class_of_node(call)
            .filter(|&class| self.is_prelude_class(class, PreludeClass::Dict))
            .ok_or_else(|| self.unsupported_type(call, "a dict of this type"))?;
        let (arg, value) = match (&call.arguments.args[..], &call.arguments.keywords[..]) {
            ([arg], []) if !arg.is_starred_expr() => (arg, None),
            ([arg, value], []) if !arg.is_starred_expr() && !value.is_starred_expr() => {
                (arg, Some(value))
            }
            _ => {
                return Err(unsupported(
                    call,
                    "a call of dict.fromkeys with these arguments",
                ));
            }
        };
        let site = self.site(call.range());
        let from_keys = self
            .method_func(class, "from_keys")
            .expect("Dict has from_keys");
        let params = self.funcs.borrow().get(from_keys).params.clone();
        let [_, _, value_rep] = params[..] else {
            unreachable!("from_keys takes an iterator and a value");
        };
        let mut stmts = Vec::new();
        let keys = read(self.hold(&mut stmts, self.items_expr(arg)?));
        let value = match value {
            Some(value) => self.literal_item(value, value_rep)?,
            None => self
                .coerce(Expr::None, value_rep)
                .ok_or_else(|| self.unsupported_type(call, "a dict of this type"))?,
        };
        let value = self.hold(&mut stmts, value);
        let step = |keys| {
            let dict = self.new_copy(class, Vec::new(), site);
            let (function, keys) = match keys {
                Other::Set(keys) => ("fromkeys_set", keys),
                Other::Dict(keys) => ("fromkeys_dict", keys),
                Other::Iter(it) => {
                    return Ok(self.call_own(from_keys, dict, vec![it, read(value)], site));
                }
            };
            self.module_call_at("dict", arg, function, vec![dict, keys, read(value)], site)
        };
        let dict = self.each_other(class, (arg, keys), &step)?;
        Ok(Expr::block(stmts, dict))
    }

    /// The values of `args` and of the keyword arguments of `call`, a call
    /// of `name` that puts items in a `dict` of `class`, in the order of
    /// the call. The positional argument comes as [`Self::dict_arg`] gives
    /// it, and the keyword arguments come as an array of keys and an array
    /// of values, which `Dict.put_items` and `Dict.update_items` take.
    fn dict_args<'n>(
        &self,
        (call, name): (&ast::ExprCall, &str),
        class: ClassId,
        args: &'n [ast::Expr],
    ) -> Result<DictArgs<'n>, Error> {
        let (mut stmts, arg) = match args {
            [] => (Vec::new(), None),
            [arg] if !arg.is_starred_expr() => {
                let (stmts, value) = self.dict_arg(class, arg)?;
                (stmts, Some((arg, value)))
            }
            _ => {
                let what = format!("a call of {name} with these arguments");
                return Err(unsupported(call, &what));
            }
        };
        let put = self
            .method_func(class, "put_items")
            .expect("Dict has put_items");
        let params = self.funcs.borrow().get(put).params.clone();
        let [_, Rep::Array(key_array), Rep::Array(value_array)] = params[..] else {
            unreachable!("put_items takes an array of keys and an array of values");
        };
        let (key_rep, value_rep) = (
            self.array_arg(key_array).rep,
            self.array_arg(value_array).rep,
        );
        let (mut keys, mut values) = (Vec::new(), Vec::new());
        for keyword in &call.arguments.keywords {
            let Some(name) = &keyword.arg else {
                let what = format!("a call of {name} with ** arguments");
                return Err(unsupported(keyword, &what));
            };
            let key = self
                .coerce(Expr::Str(name.id.to_string()), key_rep)
                .ok_or_else(|| unsupported(keyword, "a key of this type"))?;
            keys.push(key);
            let value = self.literal_item(&keyword.value, value_rep)?;
            values.push(self.kept(&mut stmts, value));
        }
        if keys.is_empty() {
            return Ok((stmts, arg, None));
        }
        let keys = Expr::Array {
            array: key_array,
            items: keys,
        };
        let values = Expr::Array {
            array: value_array,
            items: values,
        };
        Ok((stmts, arg, Some([keys, values])))
    }

    /// The call that puts the items of `value`, the value of `arg`, in
    /// `target`, a `dict` of `class`, and gives `target`. A `dict` merges
    /// its table, and an iterable gives its pairs in turn.
    fn dict_put(
        &self,
        class: ClassId,
        target: Expr,
        (arg, value): (&ast::Expr, Expr),
        site: Site,
    ) -> Result<Expr, Error> {
        let object = Rep::Object(class);
        let method = |name, args| {
            let func = self.method_func(class, name).expect("a method of Dict");
            generated_call(func, args, object, site)
        };
        Ok(if value.rep() == object {
            method("from_dict", vec![target, value])
        } else {
            let it = self.iter_from(arg, value, self.site(arg.range()))?;
            method("from_pairs", vec![target, it])
        })
    }

    /// The value of `arg`, the positional argument of a call of `dict`
    /// that makes a `dict` of `class`, with the statements that run it.
    /// CPython merges an object with a method `keys` as a mapping, and
    /// the compiler takes a `dict` of the type of the call alone.
    fn dict_arg(&self, class: ClassId, arg: &ast::Expr) -> Result<(Vec<Stmt>, Expr), Error> {
        let mut stmts = Vec::new();
        let value = read(self.hold(&mut stmts, self.items_expr(arg)?));
        if value.rep() == Rep::Object(class) {
            return Ok((stmts, value));
        }
        let shape = expr_shape(self.model(), arg);
        let mut classes = match value.rep() {
            Rep::Object(class) => self.descendants(class),
            _ => self.classes_in(shape.clone()),
        };
        if (self.structure(arg)).is_some_and(|structure| structure.kind == Kind::Iterator) {
            classes.retain(|class| self.program_method(*class, "__next__").is_some());
        }
        let dict = |class: &ClassId| self.is_prelude_class(*class, PreludeClass::Dict);
        if classes.iter().any(dict) {
            return Err(self.unsupported_type(arg, "a dict of a mapping of this type"));
        }
        let mapping = |class: &ClassId| self.classes.borrow().may_have_attribute(*class, "keys");
        if classes.iter().any(mapping) {
            return Err(unsupported(arg, "a dict of an object with keys"));
        }
        if !shape
            .and_then(|shape| self.item_shape(shape))
            .is_some_and(|item| is_pair(&item))
        {
            return Err(self.unsupported_type(arg, "a dict of items of this type"));
        }
        Ok((stmts, value))
    }
}

/// Returns `true` if each value of `shape` is a tuple of two items, `false`
/// otherwise.
fn is_pair(shape: &Shape) -> bool {
    match shape {
        Shape::Tuple(items) => items.len() == 2,
        Shape::Union(shapes) => shapes.iter().all(is_pair),
        _ => false,
    }
}
