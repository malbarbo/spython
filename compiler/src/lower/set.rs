//! The methods of `set` and `frozenset` that take iterables, which follow
//! `setobject.c` of CPython 3.13.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;
use ty_python_semantic::types::lowering::{Shape, expr_shape};

use super::special::{Op, Operand};
use super::{Lowering, read, unsupported};
use crate::Error;
use crate::ir::{ClassId, CmpOp, Expr, FuncId, Place, Rep, Site, Stmt};

/// An argument of a method of a `set`, as `setobject.c` tells them apart.
enum Other {
    /// A `set` of the class of the receiver, or the `set` that a
    /// `frozenset` of the same items holds.
    Set(Expr),
    /// A `dict` whose keys are items of the class of the receiver.
    Dict(Expr),
    /// The iterator over another iterable.
    Iter(Expr),
}

impl Lowering<'_, '_> {
    /// Returns `true` if `name` is a method of `class`, a copy of `Set` or
    /// of `FrozenSet`, that takes iterables, `false` otherwise.
    pub(super) fn is_set_iterable_method(&self, class: ClassId, name: &str) -> bool {
        match name {
            "update"
            | "intersection_update"
            | "difference_update"
            | "symmetric_difference_update" => self.is_copy(class, "set", "Set"),
            "union"
            | "intersection"
            | "difference"
            | "symmetric_difference"
            | "issubset"
            | "issuperset"
            | "isdisjoint" => {
                self.is_copy(class, "set", "Set") || self.is_copy(class, "set", "FrozenSet")
            }
            _ => false,
        }
    }

    /// The call `call` of the method `name` on `receiver`, the value of
    /// `node`, with `args`, as [`Self::is_set_iterable_method`] says. As in
    /// CPython, the method runs after every argument has its value, and it
    /// takes the items of each argument in turn. A `frozenset` runs the
    /// method of the `set` that it holds.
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
        let frozen = self.is_copy(class, "set", "FrozenSet");
        let mut stmts = Vec::new();
        let mut so = self.hold(&mut stmts, receiver);
        if frozen {
            let body = self.method_func(class, "body").expect("FrozenSet has body");
            let body = self.call_own(body, read(so), Vec::new(), site);
            so = self.hold(&mut stmts, body);
        }
        let set = so.1.class().expect("a set");
        let mut values = Vec::new();
        for arg in args {
            if arg.is_starred_expr() {
                return Err(unsupported(arg, "a call of this method with * arguments"));
            }
            // These methods may stop before the end of the iterable, or
            // change the set while the generator reads it, and the compiler
            // runs the whole generator first.
            if arg.is_generator_expr()
                && matches!(
                    name,
                    "update"
                        | "difference_update"
                        | "intersection"
                        | "intersection_update"
                        | "issubset"
                        | "issuperset"
                        | "isdisjoint"
                )
            {
                return Err(unsupported(arg, "a generator in this method of set"));
            }
            self.check_set_generator(node, arg)?;
            let (held, value) = self.held_iterable(call, arg)?;
            stmts.extend(held);
            values.push((arg, value));
        }
        if matches!(name, "issubset" | "issuperset" | "isdisjoint") {
            let Some((arg, value)) = values.pop().filter(|_| values.is_empty()) else {
                return Err(unsupported(
                    call,
                    "a call of this method with these arguments",
                ));
            };
            let step = |other| self.set_test(name, set, read(so), (arg, other), site);
            let value = self.each_other(set, (arg, value), &step)?;
            return Ok(Expr::block(stmts, value));
        }
        let acc = match name {
            "update" | "difference_update" | "symmetric_difference_update" => so,
            "symmetric_difference" => {
                let empty = self.new_copy(set, Vec::new(), site);
                self.hold(&mut stmts, empty)
            }
            "difference" if !values.is_empty() => {
                let (arg, value) = values.remove(0);
                let step = |other| self.set_difference(set, read(so), (arg, other), site);
                let value = self.each_other(set, (arg, value), &step)?;
                self.hold(&mut stmts, value)
            }
            "intersection" | "intersection_update" if !values.is_empty() => {
                self.hold(&mut stmts, read(so))
            }
            _ => {
                let copy = self.call_own(self.set_method(set, "copy"), read(so), Vec::new(), site);
                self.hold(&mut stmts, copy)
            }
        };
        for (arg, value) in values {
            if matches!(name, "intersection" | "intersection_update") {
                let step = |other| self.set_intersection(set, read(acc), (arg, other), site);
                let value = self.each_other(set, (arg, value), &step)?;
                stmts.push(Stmt::Assign {
                    targets: vec![acc.0],
                    value,
                });
                continue;
            }
            if name == "symmetric_difference_update" {
                let step = |other| self.set_toggle(set, read(acc), (arg, other), site);
                stmts.push(Stmt::Expr(self.each_other(set, (arg, value), &step)?));
                continue;
            }
            if matches!(name, "difference" | "difference_update") {
                let step = |other| self.set_remove(set, read(acc), (arg, other), site);
                stmts.push(Stmt::Expr(self.each_other(set, (arg, value), &step)?));
                continue;
            }
            let step = |other| match other {
                // `union` skips the receiver itself. A `set_merge` of it
                // would make room for its items again and may grow the table.
                Other::Set(other) if name == "union" => {
                    let mut stmts = Vec::new();
                    let other = self.hold(&mut stmts, other);
                    let put = Other::Set(read(other));
                    let put = self.set_update_from(set, read(acc), (arg, put), site)?;
                    stmts.push(Stmt::If {
                        cond: Expr::Is(Box::new(read(so)), Box::new(read(other))),
                        then: Vec::new(),
                        else_: vec![Stmt::Expr(put)],
                    });
                    Ok(Expr::block(stmts, Expr::None))
                }
                other => {
                    let put = self.set_update_from(set, read(acc), (arg, other), site)?;
                    Ok(Expr::after(put, Expr::None))
                }
            };
            stmts.push(Stmt::Expr(self.each_other(set, (arg, value), &step)?));
        }
        let value = match name {
            "update" | "difference_update" | "symmetric_difference_update" => Expr::None,
            // The result takes the items of the argument, and then each
            // item of the receiver goes in or out of it.
            "symmetric_difference" => {
                let toggle = self.set_method(set, "toggle_all");
                stmts.push(Stmt::Expr(self.call_own(
                    toggle,
                    read(acc),
                    vec![read(so)],
                    site,
                )));
                self.frozen_if(frozen, class, read(acc), site)
            }
            "intersection_update" => {
                let swap = self.set_method(set, "become");
                Expr::after(
                    self.call_own(swap, read(so), vec![read(acc)], site),
                    Expr::None,
                )
            }
            _ => self.frozen_if(frozen, class, read(acc), site),
        };
        Ok(Expr::block(stmts, value))
    }

    /// The intersection of `acc`, a `set` of `set`, and `other`, the value
    /// of `arg`, as `set_intersection` gives it. A `dict` is an iterable
    /// there, whose keys go to `hash` again.
    fn set_intersection(
        &self,
        set: ClassId,
        acc: Expr,
        (arg, other): (&ast::Expr, Other),
        site: Site,
    ) -> Result<Expr, Error> {
        Ok(match other {
            Other::Set(other) => {
                self.call_own(self.set_method(set, "__and__"), acc, vec![other], site)
            }
            other => {
                let it = self.other_iter(arg, other)?;
                self.call_own(
                    self.set_method(set, "intersection_iter"),
                    acc,
                    vec![it],
                    site,
                )
            }
        })
    }

    /// The items of `so`, a `set` of `set`, that `other`, the value of
    /// `arg`, does not have, as `set_difference` gives them.
    fn set_difference(
        &self,
        set: ClassId,
        so: Expr,
        (arg, other): (&ast::Expr, Other),
        site: Site,
    ) -> Result<Expr, Error> {
        Ok(match other {
            Other::Set(other) => {
                self.call_own(self.set_method(set, "__sub__"), so, vec![other], site)
            }
            Other::Dict(dict) => {
                self.module_call_at("dict", arg, "difference_keys", vec![so, dict], site)?
            }
            Other::Iter(it) => {
                self.call_own(self.set_method(set, "difference_iter"), so, vec![it], site)
            }
        })
    }

    /// The call that removes the items of `other`, the value of `arg`, from
    /// `acc`, a `set` of `set`, as `set_difference_update_internal` does. A
    /// `dict` is an iterable there, whose keys go to `hash` again.
    fn set_remove(
        &self,
        set: ClassId,
        acc: Expr,
        (arg, other): (&ast::Expr, Other),
        site: Site,
    ) -> Result<Expr, Error> {
        let remove = match other {
            Other::Set(other) => {
                self.call_own(self.set_method(set, "remove_all"), acc, vec![other], site)
            }
            other => {
                let it = self.other_iter(arg, other)?;
                self.call_own(self.set_method(set, "remove_iter"), acc, vec![it], site)
            }
        };
        Ok(Expr::after(remove, Expr::None))
    }

    /// The call that removes from `so`, a `set` of `set`, each item of
    /// `other`, the value of `arg`, that `so` has, and puts in the others,
    /// as `set_symmetric_difference_update` does.
    fn set_toggle(
        &self,
        set: ClassId,
        so: Expr,
        (arg, other): (&ast::Expr, Other),
        site: Site,
    ) -> Result<Expr, Error> {
        let toggle = match other {
            Other::Set(other) => {
                self.call_own(self.set_method(set, "__ixor__"), so, vec![other], site)
            }
            Other::Dict(dict) => {
                self.module_call_at("dict", arg, "toggle_keys", vec![so, dict], site)?
            }
            Other::Iter(it) => {
                self.call_own(self.set_method(set, "toggle_iter"), so, vec![it], site)
            }
        };
        Ok(Expr::after(toggle, Expr::None))
    }

    /// `so.issubset(other)`, `so.issuperset(other)` or `so.isdisjoint(other)`
    /// as `name` says, for `so`, a `set` of `set`, and `other`, the value of
    /// `arg`. A `dict` is an iterable there, whose keys go to `hash` again.
    fn set_test(
        &self,
        name: &str,
        set: ClassId,
        so: Expr,
        (arg, other): (&ast::Expr, Other),
        site: Site,
    ) -> Result<Expr, Error> {
        let call = |method, object, other| {
            self.call_own(self.set_method(set, method), object, vec![other], site)
        };
        Ok(match (name, other) {
            ("issuperset", Other::Set(other)) => call("issubset", other, so),
            (_, Other::Set(other)) => call(name, so, other),
            (_, other) => {
                let it = self.other_iter(arg, other)?;
                call(&format!("{name}_iter"), so, it)
            }
        })
    }

    /// The iterator over `other`, the value of `arg`.
    fn other_iter(&self, arg: &ast::Expr, other: Other) -> Result<Expr, Error> {
        match other {
            Other::Iter(it) => Ok(it),
            Other::Set(value) | Other::Dict(value) => {
                self.iter_from(arg, value, self.site(arg.range()))
            }
        }
    }

    /// The copy of `Set` of the items of `reps`, a `set` and a `frozenset`
    /// of the same items in either order, and `None` for other reps.
    pub(super) fn mixed_sets(&self, reps: [Rep; 2]) -> Option<ClassId> {
        let body = |rep: Rep| {
            let class = object_class(rep)?;
            if self.is_copy(class, "set", "Set") {
                Some((class, false))
            } else if self.is_copy(class, "set", "FrozenSet") {
                let body = self.method_func(class, "body")?;
                Some((object_class(self.funcs.borrow().get(body).ret)?, true))
            } else {
                None
            }
        };
        let [(left, left_frozen), (right, right_frozen)] = [body(reps[0])?, body(reps[1])?];
        (left == right && left_frozen != right_frozen).then_some(left)
    }

    /// `left op right` of `|`, `&`, `-` or `^`, or `left op= right` when
    /// `augmented` holds, for a `set` and a `frozenset` of the items of
    /// `set`, as [`Self::mixed_sets`] gives it. The operator runs the method
    /// of the `set` that each `frozenset` holds, and a `frozenset` on the
    /// left gives a new `frozenset`, as `set_copy` does.
    pub(super) fn mixed_set_arith(
        &self,
        node: &impl Ranged,
        (op, augmented): (ast::Operator, bool),
        [left, right]: [Expr; 2],
        set: ClassId,
    ) -> Result<Expr, Error> {
        let site = self.site(node.range());
        let frozen = object_class(left.rep()).filter(|class| *class != set);
        let name = match (op, augmented && frozen.is_none()) {
            (ast::Operator::BitOr, false) => "__or__",
            (ast::Operator::BitAnd, false) => "__and__",
            (ast::Operator::Sub, false) => "__sub__",
            (ast::Operator::BitXor, false) => "__xor__",
            (ast::Operator::BitOr, true) => "__ior__",
            (ast::Operator::BitAnd, true) => "__iand__",
            (ast::Operator::Sub, true) => "__isub__",
            (ast::Operator::BitXor, true) => "__ixor__",
            _ => return Err(unsupported(node, "this operator on a set and a frozenset")),
        };
        let (left, right) = (
            self.set_body(set, left, site),
            self.set_body(set, right, site),
        );
        let value = self.call_own(self.set_method(set, name), left, vec![right], site);
        Ok(match frozen {
            Some(class) => self.new_copy(class, vec![value], site),
            None => value,
        })
    }

    /// `left op right` for an order `op`, as `<`, of a `set` and a
    /// `frozenset` of the items of `set`, as [`Self::mixed_sets`] gives it.
    /// The order compares the `set` that each `frozenset` holds.
    pub(super) fn mixed_set_order(
        &self,
        name: &str,
        [left, right]: [Expr; 2],
        set: ClassId,
        site: Site,
    ) -> Expr {
        let (left, right) = (
            self.set_body(set, left, site),
            self.set_body(set, right, site),
        );
        self.call_own(self.set_method(set, name), left, vec![right], site)
    }

    /// `value`, a `set` of `set`, or the `set` that `value` holds when it
    /// is a `frozenset`.
    fn set_body(&self, set: ClassId, value: Expr, site: Site) -> Expr {
        match object_class(value.rep()) {
            Some(class) if class != set => {
                let body = self.method_func(class, "body").expect("FrozenSet has body");
                self.call_own(body, value, Vec::new(), site)
            }
            _ => value,
        }
    }

    /// Returns `true` if `op` is `|`, `&`, `-` or `^` and one of `reps` is
    /// a view of the keys or of the items of a `dict`, `false` otherwise.
    pub(super) fn is_view_operator(&self, op: ast::Operator, reps: [Rep; 2]) -> bool {
        matches!(
            op,
            ast::Operator::BitOr
                | ast::Operator::BitAnd
                | ast::Operator::Sub
                | ast::Operator::BitXor
        ) && reps
            .iter()
            .any(|rep| object_class(*rep).is_some_and(|class| self.is_set_view(class)))
    }

    /// `left op right` at `node`, where [`Self::is_view_operator`] holds, a
    /// new `set` of `class`. As `dictviews_or`, `dictviews_sub` and
    /// `dictviews_xor` do, the left operand becomes a `set`, and the method
    /// `update`, `difference_update` or `symmetric_difference_update` of
    /// that `set` takes the right operand. A `frozenset` on the left gives
    /// a `set` in CPython, and a `frozenset` to the checker.
    pub(super) fn view_operator(
        &self,
        node: &impl Ranged,
        op: ast::Operator,
        class: Option<ClassId>,
        (left, left_node): (Expr, &ast::Expr),
        (right, right_node): (Expr, &ast::Expr),
    ) -> Result<Expr, Error> {
        let site = self.site(node.range());
        if object_class(left.rep()).is_some_and(|class| self.is_copy(class, "set", "FrozenSet")) {
            return Err(unsupported(
                node,
                "an operator on a frozenset and a view of a dict",
            ));
        }
        let Some(set) = class.filter(|class| self.is_copy(*class, "set", "Set")) else {
            return Err(unsupported(
                node,
                "an operator on a view of a dict of this type",
            ));
        };
        if op == ast::Operator::BitAnd {
            return self.view_intersection(node, set, (left, left_node), (right, right_node));
        }
        let items =
            |rep| object_class(rep).is_some_and(|class| self.is_copy(class, "dict", "DictItems"));
        if op == ast::Operator::BitXor && items(left.rep()) && items(right.rep()) {
            return self.items_xor(node, set, (left, left_node), (right, right_node));
        }
        let mut stmts = Vec::new();
        let left = self.hold(&mut stmts, left);
        let right = self.hold(&mut stmts, right);
        let empty = self.new_copy(set, Vec::new(), site);
        let acc = self.hold(&mut stmts, empty);
        let fill = self.each_value((left_node, read(left)), &|value| {
            let source = self.view_source(set, (left_node, value))?;
            let put = self.set_update_from(set, read(acc), (left_node, source), site)?;
            Ok(Expr::after(put, Expr::None))
        })?;
        stmts.push(Stmt::Expr(fill));
        let step = |other| match op {
            ast::Operator::BitOr => {
                let put = self.set_update_from(set, read(acc), (right_node, other), site)?;
                Ok(Expr::after(put, Expr::None))
            }
            ast::Operator::Sub => self.set_remove(set, read(acc), (right_node, other), site),
            _ => self.set_toggle(set, read(acc), (right_node, other), site),
        };
        stmts.push(Stmt::Expr(self.each_other(
            set,
            (right_node, read(right)),
            &step,
        )?));
        Ok(Expr::block(stmts, read(acc)))
    }

    /// `left & right` at `node`, a new `set` of `set`, where an operand is a
    /// view of a `dict`, as `_PyDictView_Intersect` gives it. A `set` on the
    /// other side runs its `intersection` with the view when the view has
    /// no more items. Otherwise the result takes each item of the other
    /// operand that the view has, and of two views the smaller one gives
    /// the items.
    fn view_intersection(
        &self,
        node: &impl Ranged,
        set: ClassId,
        (left, left_node): (Expr, &ast::Expr),
        (right, right_node): (Expr, &ast::Expr),
    ) -> Result<Expr, Error> {
        let site = self.site(node.range());
        let mut stmts = Vec::new();
        let left = (self.hold(&mut stmts, left), left_node);
        let right = (self.hold(&mut stmts, right), right_node);
        let is_view = |rep| object_class(rep).is_some_and(|class| self.is_set_view(class));
        let (view, other) = if is_view(left.0.1) {
            (left, right)
        } else {
            (right, left)
        };
        // The result holds items of either operand, which need the same
        // type.
        let item = |node| self.item_shape(expr_shape(self.model(), node)?).map(plain);
        let another = || unsupported(node, "the & of a view of a dict and items of another type");
        if item(left_node).is_none() || item(left_node) != item(right_node) {
            return Err(another());
        }
        let len = |(held, _): ((Place, Rep), &ast::Expr)| {
            let class = object_class(held.1).expect("a set or a view");
            let len = self
                .method_func(class, "__len__")
                .expect("a set or a view has __len__");
            self.call_own(len, read(held), Vec::new(), site)
        };
        let intersect = |(held, _): ((Place, Rep), &ast::Expr),
                         (it, it_node): ((Place, Rep), &ast::Expr)| {
            let class = object_class(held.1).expect("a view");
            let method = self
                .method_func(class, "intersect")
                .expect("a view has intersect");
            let it = self.iter_from(it_node, read(it), site)?;
            let call = self.call_own(method, read(held), vec![it], site);
            if call.rep() != Rep::Object(set) {
                return Err(another());
            }
            Ok(call)
        };
        let compare = |a, op, b| Expr::Compare(Box::new(a), vec![(op, b)]);
        let other_class = object_class(other.0.1);
        let value = if other_class.is_some_and(|class| class == set) {
            let it = self.iter_from(view.1, read(view.0), site)?;
            Expr::IfElse {
                cond: Box::new(compare(len(view), CmpOp::Le, len(other))),
                then: Box::new(self.call_own(
                    self.set_method(set, "intersection_iter"),
                    read(other.0),
                    vec![it],
                    site,
                )),
                else_: Box::new(intersect(view, other)?),
            }
        } else if other_class.is_some_and(|class| self.is_set_view(class)) {
            Expr::IfElse {
                cond: Box::new(compare(len(other), CmpOp::Gt, len(view))),
                then: Box::new(intersect(other, view)?),
                else_: Box::new(intersect(view, other)?),
            }
        } else {
            intersect(view, other)?
        };
        Ok(Expr::block(stmts, value))
    }

    /// `left ^ right` at `node`, a new `set` of `set`, of two views of the
    /// items of `dict`s of the same types, as `dictitems_xor` gives it.
    fn items_xor(
        &self,
        node: &impl Ranged,
        set: ClassId,
        (left, left_node): (Expr, &ast::Expr),
        (right, right_node): (Expr, &ast::Expr),
    ) -> Result<Expr, Error> {
        let site = self.site(node.range());
        let item = |node| self.item_shape(expr_shape(self.model(), node)?).map(plain);
        let two_types = || unsupported(node, "the ^ of views of the items of dicts of two types");
        if left.rep() != right.rep() || item(left_node) != item(right_node) {
            return Err(two_types());
        }
        let class = object_class(left.rep()).expect("a view");
        let source = self
            .method_func(class, "source")
            .expect("DictItems has source");
        let dicts = [left, right].map(|view| self.call_own(source, view, Vec::new(), site));
        let value = self.module_call_at("dict", node, "items_xor", dicts.into(), site)?;
        if value.rep() != Rep::Object(set) {
            return Err(two_types());
        }
        Ok(value)
    }

    /// Returns `true` if one of `reps` is a view of the keys or of the
    /// items of a `dict`, `false` otherwise. CPython compares such a view
    /// as a `set`.
    pub(super) fn is_view_compare(&self, reps: [Rep; 2]) -> bool {
        reps.iter()
            .any(|rep| object_class(*rep).is_some_and(|class| self.is_set_view(class)))
    }

    /// `left op right` at `node`, where [`Self::is_view_compare`] holds, as
    /// `dictview_richcompare` gives it. A `set` on the left gives the
    /// reflected order to the view. The order of the sizes comes first, and
    /// then each item of one operand has to be in the other. A value that
    /// may be no `set` goes to `equal` or `richcompare` of the prelude,
    /// which may call its method.
    pub(super) fn view_compare(
        &self,
        node: &impl Ranged,
        op: CmpOp,
        [(left, left_shape), (right, right_shape)]: [Operand; 2],
        site: Site,
    ) -> Result<Expr, Error> {
        let set_like = |rep| {
            object_class(rep).is_some_and(|class| {
                self.is_set_view(class)
                    || self.is_copy(class, "set", "Set")
                    || self.is_copy(class, "set", "FrozenSet")
            })
        };
        if !set_like(left.rep()) || !set_like(right.rep()) {
            let operands = [(left, left_shape), (right, right_shape)];
            let function = match op {
                CmpOp::Eq | CmpOp::Ne => "equal",
                _ => "richcompare",
            };
            return self.operator_call(
                node,
                (function, Op::Compare(op)),
                operands,
                (Rep::Bool, site),
            );
        }
        let item = |shape: Option<Shape>| self.item_shape(shape?).map(plain);
        if item(left_shape.clone()).is_none() || item(left_shape) != item(right_shape) {
            return Err(unsupported(
                node,
                "a comparison of a view of a dict and items of another type",
            ));
        }
        let mut stmts = Vec::new();
        let left = self.hold(&mut stmts, left);
        let right = self.hold(&mut stmts, right);
        let (view, other, op) = match object_class(left.1).is_some_and(|c| self.is_set_view(c)) {
            true => (left, right, op),
            false => (right, left, reflected(op)),
        };
        let len = |held: (Place, Rep)| {
            let class = object_class(held.1).expect("a set or a view");
            let len = self
                .method_func(class, "__len__")
                .expect("a set or a view has __len__");
            self.call_own(len, read(held), Vec::new(), site)
        };
        // `into` has to hold each item of `from`.
        let contains = |into: (Place, Rep), from: (Place, Rep)| {
            let from_class = object_class(from.1).expect("a set or a view");
            let iter = self.own_iter(from_class).expect("a set or a view has iter");
            let it = self.call_own(iter, read(from), Vec::new(), site);
            let class = object_class(into.1).expect("a set or a view");
            let (object, class) = if self.is_copy(class, "set", "FrozenSet") {
                let body = self.method_func(class, "body").expect("FrozenSet has body");
                let body = self.call_own(body, read(into), Vec::new(), site);
                let set = object_class(body.rep()).expect("a set");
                (body, set)
            } else {
                (read(into), class)
            };
            let method = (self.method_func(class, "issuperset_iter")).expect("a set or a view");
            self.call_own(method, object, vec![it], site)
        };
        let (order, test) = match op {
            CmpOp::Eq | CmpOp::Ne => (CmpOp::Eq, contains(other, view)),
            CmpOp::Lt | CmpOp::Le => (op, contains(other, view)),
            CmpOp::Gt | CmpOp::Ge => (op, contains(view, other)),
        };
        let value = Expr::IfElse {
            cond: Box::new(Expr::Compare(
                Box::new(len(view)),
                vec![(order, len(other))],
            )),
            then: Box::new(test),
            else_: Box::new(Expr::Bool(false)),
        };
        let value = match op {
            CmpOp::Ne => Expr::Not(Box::new(value)),
            _ => value,
        };
        Ok(Expr::block(stmts, value))
    }

    /// `view.isdisjoint(other)` of `call`, for `view`, the value of `node`, a
    /// view of a `dict`, as `dictviews_isdisjoint` gives it. With a `set` or
    /// a view, the loop goes over the smaller one and looks for each item in
    /// the other one. Another iterable gives each item to the view.
    pub(super) fn view_isdisjoint(
        &self,
        call: &ast::ExprCall,
        (node, view): (&ast::Expr, Expr),
    ) -> Result<Expr, Error> {
        let ([arg], []) = (&*call.arguments.args, &*call.arguments.keywords) else {
            return Err(unsupported(
                call,
                "a call of this method with these arguments",
            ));
        };
        if arg.is_starred_expr() || arg.is_generator_expr() {
            return Err(unsupported(arg, "a call of this method with this argument"));
        }
        let item = |node| self.item_shape(expr_shape(self.model(), node)?).map(plain);
        if item(node).is_none() || item(node) != item(arg) {
            return Err(unsupported(
                call,
                "a call of isdisjoint with items of another type",
            ));
        }
        let site = self.site(call.range());
        let mut stmts = Vec::new();
        let view = self.hold(&mut stmts, view);
        let other = self.expr(arg)?;
        let other = self.hold(&mut stmts, other);
        let len = |held: (Place, Rep)| {
            let class = object_class(held.1).expect("a set or a view");
            let len = self
                .method_func(class, "__len__")
                .expect("a set or a view has __len__");
            self.call_own(len, read(held), Vec::new(), site)
        };
        // `into` has none of the items of `from`, the value of `from_node`.
        let disjoint = |into: (Place, Rep), (from, from_node): ((Place, Rep), &ast::Expr)| {
            let it = self.iter_from(from_node, read(from), site)?;
            let class = object_class(into.1).expect("a set or a view");
            let (object, class) = if self.is_copy(class, "set", "FrozenSet") {
                let body = self.method_func(class, "body").expect("FrozenSet has body");
                let body = self.call_own(body, read(into), Vec::new(), site);
                let set = object_class(body.rep()).expect("a set");
                (body, set)
            } else {
                (read(into), class)
            };
            let method = (self.method_func(class, "isdisjoint_iter")).expect("a set or a view");
            Ok::<_, Error>(self.call_own(method, object, vec![it], site))
        };
        let set_like = object_class(other.1).is_some_and(|class| {
            self.is_set_view(class)
                || self.is_copy(class, "set", "Set")
                || self.is_copy(class, "set", "FrozenSet")
        });
        let test = if set_like {
            Expr::IfElse {
                cond: Box::new(Expr::Compare(
                    Box::new(len(other)),
                    vec![(CmpOp::Gt, len(view))],
                )),
                then: Box::new(disjoint(other, (view, node))?),
                else_: Box::new(disjoint(view, (other, arg))?),
            }
        } else {
            disjoint(view, (other, arg))?
        };
        // The view is disjoint from itself when it is empty.
        let value = match object_class(other.1) == object_class(view.1) {
            true => Expr::IfElse {
                cond: Box::new(Expr::Is(Box::new(read(view)), Box::new(read(other)))),
                then: Box::new(Expr::Compare(
                    Box::new(len(view)),
                    vec![(CmpOp::Eq, Expr::Int(0))],
                )),
                else_: Box::new(test),
            },
            false => test,
        };
        Ok(Expr::block(stmts, value))
    }

    /// `value`, the value of `arg`, as the source of a new `set` of `set`,
    /// as `dictviews_to_set` takes it. A view of the keys of a `dict` gives
    /// the `dict` itself, whose keys keep their hashes.
    fn view_source(&self, set: ClassId, (arg, value): (&ast::Expr, Expr)) -> Result<Other, Error> {
        let keys =
            object_class(value.rep()).filter(|class| self.is_copy(*class, "dict", "DictKeys"));
        match keys {
            Some(class)
                if self.iterator_item(value.rep()) == self.iterator_item(Rep::Object(set)) =>
            {
                let source = self
                    .method_func(class, "source")
                    .expect("DictKeys has source");
                let site = self.site(arg.range());
                Ok(Other::Dict(self.call_own(source, value, Vec::new(), site)))
            }
            _ => self.set_other(set, (arg, value)),
        }
    }

    /// The method `name` of `set`, a copy of `Set`.
    fn set_method(&self, set: ClassId, name: &str) -> FuncId {
        self.method_func(set, name).expect("a method of Set")
    }

    /// `set`, or a new `frozenset` of `class` that holds it when `frozen` is
    /// `true`.
    fn frozen_if(&self, frozen: bool, class: ClassId, set: Expr, site: Site) -> Expr {
        if frozen {
            self.new_copy(class, vec![set], site)
        } else {
            set
        }
    }

    /// What `step` gives for `value`, the value of `arg`, an argument of a
    /// method of a `set` of `set`. A value of a union gives a step for each
    /// of its types.
    fn each_other(
        &self,
        set: ClassId,
        (arg, value): (&ast::Expr, Expr),
        step: &dyn Fn(Other) -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        self.each_value((arg, value), &|value| {
            step(self.set_other(set, (arg, value))?)
        })
    }

    /// What `step` gives for `value`, the value of `arg`. A value of a union
    /// gives a step for each of its types.
    fn each_value(
        &self,
        (arg, value): (&ast::Expr, Expr),
        step: &dyn Fn(Expr) -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        match self.union_reps(&value, arg)? {
            Some(reps) => self.by_reps([(value, reps)], &|[value]| step(value)),
            None => step(value),
        }
    }

    /// `value`, the value of `arg`, an argument of a method of a `set` of
    /// `set`, as an [`Other`].
    fn set_other(&self, set: ClassId, (arg, value): (&ast::Expr, Expr)) -> Result<Other, Error> {
        let site = self.site(arg.range());
        let items = self.iterator_item(Rep::Object(set));
        let same_items = || self.iterator_item(value.rep()) == items;
        Ok(match value.rep().class() {
            Some(other) if other == set => Other::Set(value),
            Some(other) if self.is_copy(other, "set", "FrozenSet") && same_items() => {
                let body = self.method_func(other, "body").expect("FrozenSet has body");
                Other::Set(self.call_own(body, value, Vec::new(), site))
            }
            Some(other) if self.is_copy(other, "dict", "Dict") && same_items() => {
                Other::Dict(value)
            }
            _ => Other::Iter(self.iter_from(arg, value, site)?),
        })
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
    /// `target`, a `set` of `class`.
    pub(super) fn set_update_with(
        &self,
        class: ClassId,
        target: Expr,
        (arg, value): (&ast::Expr, Expr),
        site: Site,
    ) -> Result<Expr, Error> {
        let other = self.set_other(class, (arg, value))?;
        self.set_update_from(class, target, (arg, other), site)
    }

    /// The call that puts the items of `other`, the value of `arg`, in
    /// `target`, a `set` of `class`, as `set_update_internal` does. A `set`
    /// gives its slots and a `dict` gives its keys with the hashes that
    /// each one keeps, and another iterable gives each item to `hash` as it
    /// comes.
    fn set_update_from(
        &self,
        class: ClassId,
        target: Expr,
        (arg, other): (&ast::Expr, Other),
        site: Site,
    ) -> Result<Expr, Error> {
        Ok(match other {
            Other::Set(other) => {
                self.call_own(self.set_method(class, "merge"), target, vec![other], site)
            }
            Other::Dict(dict) => {
                self.module_call_at("dict", arg, "keys_into", vec![target, dict], site)?
            }
            Other::Iter(it) => {
                self.call_own(self.set_method(class, "from_iter"), target, vec![it], site)
            }
        })
    }
}

/// The class of an object of `rep`, and `None` for a rep that may be `None`
/// or that holds no object.
fn object_class(rep: Rep) -> Option<ClassId> {
    match rep {
        Rep::Object(class) => Some(class),
        _ => None,
    }
}

/// `shape` with the type of each literal in place of the literal, and a
/// union of one type as that type.
fn plain(shape: Shape) -> Shape {
    match shape {
        Shape::IntLit(_) => Shape::Int,
        Shape::BoolLit(_) => Shape::Bool,
        Shape::StrLit(_) => Shape::Str,
        Shape::Tuple(items) => Shape::Tuple(items.into_iter().map(plain).collect()),
        Shape::Union(shapes) => {
            let mut plain_shapes: Vec<Shape> = Vec::new();
            for shape in shapes.into_iter().map(plain) {
                if !plain_shapes.contains(&shape) {
                    plain_shapes.push(shape);
                }
            }
            match <[Shape; 1]>::try_from(plain_shapes) {
                Ok([shape]) => shape,
                Err(shapes) => Shape::Union(shapes),
            }
        }
        shape => shape,
    }
}

/// The order that gives the same value with the operands swapped, as `>`
/// for `<`.
fn reflected(op: CmpOp) -> CmpOp {
    match op {
        CmpOp::Lt => CmpOp::Gt,
        CmpOp::Le => CmpOp::Ge,
        CmpOp::Gt => CmpOp::Lt,
        CmpOp::Ge => CmpOp::Le,
        op => op,
    }
}
