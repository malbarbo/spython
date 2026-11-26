//! The methods of `set` and `frozenset` that take iterables, which follow
//! `setobject.c` of CPython 3.13.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;
use ty_python_semantic::types::lowering::{Shape, expr_shape};

use super::{Lowering, read, unsupported};
use crate::Error;
use crate::ir::{ClassId, Expr, Site, Stmt};

impl Lowering<'_, '_> {
    /// Returns `true` if `name` is a method of `class`, a copy of `Set` or
    /// of `FrozenSet`, that takes iterables, `false` otherwise.
    pub(super) fn is_set_iterable_method(&self, class: ClassId, name: &str) -> bool {
        match name {
            "update" => self.is_copy(class, "set", "Set"),
            "union" => self.is_copy(class, "set", "Set") || self.is_copy(class, "set", "FrozenSet"),
            _ => false,
        }
    }

    /// The call `call` of the method `name` on `receiver`, the value of
    /// `node`, with `args`, as [`Self::is_set_iterable_method`] says. As in
    /// CPython, the method runs after every argument has its value, and it
    /// takes the items of each argument in turn.
    pub(super) fn set_iterable_method(
        &self,
        call: &ast::ExprCall,
        name: &str,
        (node, receiver): (&ast::Expr, Expr),
        args: &[ast::Expr],
    ) -> Result<Expr, Error> {
        let site = self.site(call.range());
        let class = receiver
            .rep()
            .class()
            .expect("the receiver of a method of Set");
        let mut stmts = Vec::new();
        let held = self.hold(&mut stmts, receiver);
        let mut values = Vec::new();
        for arg in args {
            if arg.is_starred_expr() {
                return Err(unsupported(arg, "a call of this method with * arguments"));
            }
            self.check_set_generator(node, arg)?;
            let (held, value) = self.held_iterable(call, arg)?;
            stmts.extend(held);
            values.push((arg, value));
        }
        let frozen = self.is_copy(class, "set", "FrozenSet");
        let (target, set) = match name {
            "update" => (held, class),
            _ => {
                let copy = if frozen { "thawed" } else { "copy" };
                let copy = self.method_func(class, copy).expect("a copy of the set");
                let copy = self.call_own(copy, read(held), Vec::new(), site);
                let set = copy.rep().class().expect("a set");
                (self.hold(&mut stmts, copy), set)
            }
        };
        for (arg, value) in values {
            let put = |value: Expr| {
                // `union` skips the receiver itself. A `set_merge` of it
                // would make room for its items again and may grow the table.
                if name == "union" && value.rep() == held.1 {
                    let mut stmts = Vec::new();
                    let other = self.hold(&mut stmts, value);
                    let put = self.set_update_from(set, read(target), (arg, read(other)), site)?;
                    stmts.push(Stmt::If {
                        cond: Expr::Is(Box::new(read(held)), Box::new(read(other))),
                        then: Vec::new(),
                        else_: vec![Stmt::Expr(put)],
                    });
                    return Ok(Expr::block(stmts, Expr::None));
                }
                let put = self.set_update_from(set, read(target), (arg, value), site)?;
                Ok(Expr::after(put, Expr::None))
            };
            let put = match self.union_reps(&value, arg)? {
                Some(reps) => self.by_reps([(value, reps)], &|[value]| put(value))?,
                None => put(value)?,
            };
            stmts.push(Stmt::Expr(put));
        }
        let value = match name {
            "update" => Expr::None,
            _ if frozen => self.new_copy(class, vec![read(target)], site),
            _ => read(target),
        };
        Ok(Expr::block(stmts, value))
    }

    /// Refuses `arg`, an argument of a method of the set `node`, when it is
    /// a generator and a `hash` or an `==` may call a method of the
    /// program. CPython takes each value as the generator gives it, and the
    /// compiler takes all of them first.
    fn check_set_generator(&self, node: &ast::Expr, arg: &ast::Expr) -> Result<(), Error> {
        let ast::Expr::Generator(generator) = arg else {
            return Ok(());
        };
        // The items of a `frozenset` are the argument of its instance.
        let items = match expr_shape(self.model(), node) {
            Some(Shape::Set(item)) => Some(*item),
            Some(Shape::Instance(_, mut args)) if args.len() == 1 => args.pop(),
            _ => None,
        };
        let objects = |shape| !self.classes_in(shape).is_empty();
        if items.is_none_or(|items| objects(Some(items)))
            || objects(expr_shape(self.model(), &*generator.elt))
        {
            return Err(unsupported(
                arg,
                "a generator of objects in a method of set",
            ));
        }
        Ok(())
    }

    /// The call that puts the items of `value`, the value of `arg`, in
    /// `target`, a `set` of `class`, as `set_update_internal` does. A `set`
    /// or a `frozenset` gives its slots and a `dict` gives its keys with
    /// the hashes that each one keeps, and another iterable gives each item
    /// to `hash` as it comes.
    pub(super) fn set_update_from(
        &self,
        class: ClassId,
        target: Expr,
        (arg, value): (&ast::Expr, Expr),
        site: Site,
    ) -> Result<Expr, Error> {
        let items = self.iterator_item(target.rep());
        let method = |name| self.method_func(class, name).expect("a method of Set");
        match value.rep().class() {
            Some(other) if other == class => {
                Ok(self.call_own(method("merge"), target, vec![value], site))
            }
            Some(other)
                if self.is_copy(other, "set", "FrozenSet")
                    && self.iterator_item(value.rep()) == items =>
            {
                Ok(self.call_own(method("merge_frozen"), target, vec![value], site))
            }
            Some(other)
                if self.is_copy(other, "dict", "Dict")
                    && self.iterator_item(value.rep()) == items =>
            {
                self.module_call_at("dict", arg, "keys_into", vec![target, value], site)
            }
            _ => {
                let it = self.iter_from(arg, value, self.site(arg.range()))?;
                Ok(self.call_own(method("from_iter"), target, vec![it], site))
            }
        }
    }
}
