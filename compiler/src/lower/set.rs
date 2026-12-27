//! The methods of `set` and `frozenset` that take iterables, which follow
//! `setobject.c` of CPython 3.13.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;

use super::build::{generated_call, read};
use super::list::first_starred;
use super::operators::{arith_methods, inplace_method};
use super::prelude_class::PreludeClass;
use super::shapes::{Shape, expr_shape};
use super::{Lowering, unsupported};
use crate::Error;
use crate::cpython::constants::is_constant;
use crate::ir::{ClassId, CmpOp, Expr, FuncId, Place, Rep, Site, Stmt};

/// The most items that a display of a `set` puts in at once, as
/// `STACK_USE_GUIDELINE` says in CPython. A longer display puts each item
/// in right after it runs.
pub(super) const BIG_SET: usize = 30;

/// What takes a display of a `set`, which CPython makes a `frozenset` of
/// when its items are constants.
#[derive(Clone, Copy)]
pub(super) enum SetUse {
    /// A `for` or a comprehension, which iterates the `frozenset`.
    Iterated,
    /// The right operand of `in`, which tests the `frozenset`.
    Tested,
}

/// An argument of a method of a `set`, as `setobject.c` tells them apart.
pub(super) enum Other {
    /// A `set` of the items of the receiver, or the `set` that a
    /// `frozenset` of the same items holds.
    Set(Expr),
    /// A `dict` whose keys are items of the class of the receiver.
    Dict(Expr),
    /// The iterator over another iterable.
    Iter(Expr),
}

/// A method of a `set` that takes iterables.
#[derive(Clone, Copy)]
pub(super) enum SetCall {
    Test(SetTest),
    /// `update` says that the method changes the receiver, as
    /// `difference_update` does.
    Combine {
        op: SetOp,
        update: bool,
    },
}

/// A method of a `set` that compares it with an iterable.
#[derive(Clone, Copy)]
pub(super) enum SetTest {
    Subset,
    Superset,
    Disjoint,
}

/// What a method of a `set` does with the items of its arguments.
#[derive(Clone, Copy)]
pub(super) enum SetOp {
    Union,
    Intersection,
    Difference,
    SymmetricDifference,
}

impl SetCall {
    fn of(name: &str) -> Option<SetCall> {
        let combine = |op, update| SetCall::Combine { op, update };
        Some(match name {
            "issubset" => SetCall::Test(SetTest::Subset),
            "issuperset" => SetCall::Test(SetTest::Superset),
            "isdisjoint" => SetCall::Test(SetTest::Disjoint),
            "union" => combine(SetOp::Union, false),
            "update" => combine(SetOp::Union, true),
            "intersection" => combine(SetOp::Intersection, false),
            "intersection_update" => combine(SetOp::Intersection, true),
            "difference" => combine(SetOp::Difference, false),
            "difference_update" => combine(SetOp::Difference, true),
            "symmetric_difference" => combine(SetOp::SymmetricDifference, false),
            "symmetric_difference_update" => combine(SetOp::SymmetricDifference, true),
            _ => return None,
        })
    }
}

/// The receiver of a method of a `set`.
struct SetReceiver {
    /// The class of the receiver, a copy of `Set` or of `FrozenSet`.
    class: ClassId,
    /// The copy of `Set` that has the items.
    set: ClassId,
    /// The `set` of the items, which a `frozenset` holds.
    so: (Place, Rep),
}

impl Lowering<'_, '_> {
    /// The method `name` of `class`, when `class` is a copy of `Set` or of
    /// `FrozenSet` and the method takes iterables, and `None` otherwise.
    pub(super) fn set_method_call(&self, class: ClassId, name: &str) -> Option<SetCall> {
        let method = SetCall::of(name)?;
        let has = match method {
            SetCall::Combine { update: true, .. } => {
                self.is_prelude_class(class, PreludeClass::Set)
            }
            _ => self.is_any_set(class),
        };
        has.then_some(method)
    }

    /// The call `call` of `method`, from [`Self::set_method_call`], on `receiver`,
    /// with `args`. As in CPython, the method runs after every argument has
    /// its value, and it takes the items of each argument in turn. A
    /// `frozenset` runs the method of the `set` that it holds.
    pub(super) fn set_iterable_method(
        &self,
        call: &ast::ExprCall,
        method: SetCall,
        receiver: Expr,
        args: &[ast::Expr],
    ) -> Result<Expr, Error> {
        let site = self.site(call.range());
        let class = receiver
            .rep()
            .class()
            .expect("the receiver of a method of Set");
        let mut stmts = Vec::new();
        let mut so = self.hold(&mut stmts, receiver);
        if self.is_prelude_class(class, PreludeClass::FrozenSet) {
            let body = self.frozen_body(read(so), site);
            so = self.hold(&mut stmts, body);
        }
        let set = so.1.class().expect("a set");
        let mut values = Vec::new();
        for arg in args {
            if arg.is_starred_expr() {
                return Err(unsupported(arg, "a call of this method with * arguments"));
            }
            let value = self.hold(&mut stmts, self.items_expr(arg)?);
            values.push((arg, read(value)));
        }
        let value = match method {
            SetCall::Test(test) => {
                let Some((arg, value)) = values.pop().filter(|_| values.is_empty()) else {
                    return Err(unsupported(
                        call,
                        "a call of this method with these arguments",
                    ));
                };
                let step = |other| self.set_test(test, set, read(so), (arg, other), site);
                self.each_other(set, (arg, value), &step)?
            }
            SetCall::Combine { op, update } => {
                let receiver = SetReceiver { class, set, so };
                self.set_combine(&mut stmts, (op, update), &receiver, values, site)?
            }
        };
        Ok(Expr::block(stmts, value))
    }

    /// The value of the method of `op` on `receiver` with `values`, each
    /// argument with its value, after the code that it adds to `stmts`. The
    /// method changes the receiver when `update` holds.
    fn set_combine(
        &self,
        stmts: &mut Vec<Stmt>,
        (op, update): (SetOp, bool),
        &SetReceiver { class, set, so }: &SetReceiver,
        mut values: Vec<(&ast::Expr, Expr)>,
        site: Site,
    ) -> Result<Expr, Error> {
        // The `set` that takes the items of each argument.
        let acc = match (op, update) {
            (SetOp::Union | SetOp::Difference | SetOp::SymmetricDifference, true) => so,
            (SetOp::SymmetricDifference, false) => {
                let empty = self.new_copy(set, Vec::new(), site);
                self.hold(stmts, empty)
            }
            (SetOp::Difference, false) if !values.is_empty() => {
                let (arg, value) = values.remove(0);
                let step = |other| self.set_difference(set, read(so), (arg, other), site);
                let value = self.each_other(set, (arg, value), &step)?;
                self.hold(stmts, value)
            }
            (SetOp::Intersection, _) if !values.is_empty() => self.hold(stmts, read(so)),
            (SetOp::Union | SetOp::Difference, false) | (SetOp::Intersection, _) => {
                let copy = self.call_own(self.set_method(set, "copy"), read(so), Vec::new(), site);
                self.hold(stmts, copy)
            }
        };
        for (arg, value) in values {
            let step = |other| match (op, update, other) {
                (SetOp::Intersection, _, other) => {
                    let value = self.set_intersection(set, read(acc), (arg, other), site)?;
                    Ok(Expr::block(
                        vec![Stmt::Assign {
                            targets: vec![acc.0],
                            value,
                        }],
                        Expr::None,
                    ))
                }
                (SetOp::SymmetricDifference, true, other) => {
                    self.set_toggle(set, read(acc), (arg, other), site)
                }
                (SetOp::Difference, _, other) => {
                    self.set_remove(set, read(acc), (arg, other), site)
                }
                // `union` skips the receiver itself. A `set_merge` of it
                // would make room for its items again and may grow the table.
                (SetOp::Union, false, Other::Set(other)) => {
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
                (SetOp::Union, _, other) | (SetOp::SymmetricDifference, false, other) => {
                    let put = self.set_update_from(set, read(acc), (arg, other), site)?;
                    Ok(Expr::after(put, Expr::None))
                }
            };
            stmts.push(Stmt::Expr(self.each_other(set, (arg, value), &step)?));
        }
        match (op, update) {
            (SetOp::Intersection, true) => {
                let swap = self.set_method(set, "become");
                return Ok(Expr::after(
                    self.call_own(swap, read(so), vec![read(acc)], site),
                    Expr::None,
                ));
            }
            (SetOp::Union | SetOp::Difference | SetOp::SymmetricDifference, true) => {
                return Ok(Expr::None);
            }
            // The result takes the items of the argument, and then each
            // item of the receiver goes in or out of it.
            (SetOp::SymmetricDifference, false) => {
                let toggle = self.set_method(set, "toggle_all");
                stmts.push(Stmt::Expr(self.call_own(
                    toggle,
                    read(acc),
                    vec![read(so)],
                    site,
                )));
            }
            (SetOp::Union | SetOp::Intersection | SetOp::Difference, false) => {}
        }
        let frozen = self.is_prelude_class(class, PreludeClass::FrozenSet);
        Ok(self.frozen_if(frozen, class, read(acc), site))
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
                self.prelude_call_at(arg, ("dict", "difference_keys"), vec![so, dict], site)?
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
                self.prelude_call_at(arg, ("dict", "toggle_keys"), vec![so, dict], site)?
            }
            Other::Iter(it) => {
                self.call_own(self.set_method(set, "toggle_iter"), so, vec![it], site)
            }
        };
        Ok(Expr::after(toggle, Expr::None))
    }

    /// `so.issubset(other)`, `so.issuperset(other)` or `so.isdisjoint(other)`
    /// as `test` says, for `so`, a `set` of `set`, and `other`, the value of
    /// `arg`. A `dict` is an iterable there, whose keys go to `hash` again.
    fn set_test(
        &self,
        test: SetTest,
        set: ClassId,
        so: Expr,
        (arg, other): (&ast::Expr, Other),
        site: Site,
    ) -> Result<Expr, Error> {
        let call = |method, object, other| {
            self.call_own(self.set_method(set, method), object, vec![other], site)
        };
        let other = match other {
            Other::Set(other) => {
                return Ok(match test {
                    SetTest::Subset => call("issubset", so, other),
                    SetTest::Superset => call("issubset", other, so),
                    SetTest::Disjoint => call("isdisjoint", so, other),
                });
            }
            other => self.other_iter(arg, other)?,
        };
        let name = match test {
            SetTest::Subset => "issubset_iter",
            SetTest::Superset => "issuperset_iter",
            SetTest::Disjoint => "isdisjoint_iter",
        };
        Ok(call(name, so, other))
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
            if self.is_prelude_class(class, PreludeClass::Set) {
                Some((class, false))
            } else if self.is_prelude_class(class, PreludeClass::FrozenSet) {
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
        if !matches!(
            op,
            ast::Operator::BitOr
                | ast::Operator::BitAnd
                | ast::Operator::Sub
                | ast::Operator::BitXor
        ) {
            return Err(unsupported(node, "this operator on a set and a frozenset"));
        }
        let name = match augmented && frozen.is_none() {
            true => inplace_method(op),
            false => arith_methods(op).0,
        };
        let (left, right) = (self.frozen_body(left, site), self.frozen_body(right, site));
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
        let (left, right) = (self.frozen_body(left, site), self.frozen_body(right, site));
        self.call_own(self.set_method(set, name), left, vec![right], site)
    }

    /// `value`, or the `set` that `value` holds when it is a `frozenset`.
    pub(super) fn frozen_body(&self, value: Expr, site: Site) -> Expr {
        match value.rep().class() {
            Some(class) if self.is_prelude_class(class, PreludeClass::FrozenSet) => {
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
        if object_class(left.rep())
            .is_some_and(|class| self.is_prelude_class(class, PreludeClass::FrozenSet))
        {
            return Err(unsupported(
                node,
                "an operator on a frozenset and a view of a dict",
            ));
        }
        let Some(set) = class.filter(|class| self.is_prelude_class(*class, PreludeClass::Set))
        else {
            return Err(self.unsupported_type_of(
                node,
                "an operator on a view of a dict of this type",
                left_node,
            ));
        };
        if op == ast::Operator::BitAnd {
            return self.view_intersection(node, set, (left, left_node), (right, right_node));
        }
        let items = |rep| {
            object_class(rep)
                .is_some_and(|class| self.is_prelude_class(class, PreludeClass::DictItems))
        };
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
        let another = || unsupported(node, "the & of a view of a dict and items of another type");
        if !self.same_items(left_node, right_node) {
            return Err(another());
        }
        let len = |(held, _): ((Place, Rep), &ast::Expr)| self.held_len(held, site);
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
        let two_types = || unsupported(node, "the ^ of views of the items of dicts of two types");
        if left.rep() != right.rep() || !self.same_items(left_node, right_node) {
            return Err(two_types());
        }
        let class = object_class(left.rep()).expect("a view");
        let source = self
            .method_func(class, "source")
            .expect("DictItems has source");
        let dicts = [left, right].map(|view| self.call_own(source, view, Vec::new(), site));
        let value = self.prelude_call_at(node, ("dict", "items_xor"), dicts.into(), site)?;
        if value.rep() != Rep::Object(set) {
            return Err(two_types());
        }
        Ok(value)
    }

    /// `view.isdisjoint(other)` of `call`, with `args`, for `view`, the value
    /// of `node`, a view of a `dict`, as `dictviews_isdisjoint` gives it. With a `set` or
    /// a view, the loop goes over the smaller one and looks for each item in
    /// the other one. Another iterable gives each item to the view.
    pub(super) fn view_isdisjoint(
        &self,
        call: &ast::ExprCall,
        (node, view): (&ast::Expr, Expr),
        args: &[ast::Expr],
    ) -> Result<Expr, Error> {
        let ([arg], []) = (args, &*call.arguments.keywords) else {
            return Err(unsupported(
                call,
                "a call of this method with these arguments",
            ));
        };
        if arg.is_starred_expr() {
            return Err(unsupported(arg, "a call of this method with this argument"));
        }
        if !self.same_items(node, arg) {
            return Err(unsupported(
                call,
                "a call of isdisjoint with items of another type",
            ));
        }
        let site = self.site(call.range());
        let mut stmts = Vec::new();
        let view = self.hold(&mut stmts, view);
        let other = self.items_expr(arg)?;
        let other = self.hold(&mut stmts, other);
        let len = |held| self.held_len(held, site);
        // `into` has none of the items of `from`, the value of `from_node`.
        let disjoint = |into: (Place, Rep), (from, from_node): ((Place, Rep), &ast::Expr)| {
            let it = self.iter_from(from_node, read(from), site)?;
            let object = self.frozen_body(read(into), site);
            let class = object_class(object.rep()).expect("a set or a view");
            let method = (self.method_func(class, "isdisjoint_iter")).expect("a set or a view");
            Ok::<_, Error>(self.call_own(method, object, vec![it], site))
        };
        let test = if self.is_set_like(other.1) {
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
        let keys = object_class(value.rep())
            .filter(|class| self.is_prelude_class(*class, PreludeClass::DictKeys));
        match keys {
            Some(class)
                if self.iterator_item_rep(value.rep())
                    == self.iterator_item_rep(Rep::Object(set)) =>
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

    /// Returns `true` if `class` is a copy of `Set` or of `FrozenSet`,
    /// `false` otherwise.
    pub(super) fn is_any_set(&self, class: ClassId) -> bool {
        self.is_prelude_class(class, PreludeClass::Set)
            || self.is_prelude_class(class, PreludeClass::FrozenSet)
    }

    /// Returns `true` if `rep` is a `set`, a `frozenset` or a view of the
    /// keys or of the items of a `dict`, `false` otherwise.
    fn is_set_like(&self, rep: Rep) -> bool {
        object_class(rep).is_some_and(|class| self.is_set_view(class) || self.is_any_set(class))
    }

    /// Returns `true` if `a` and `b` are iterables of items of the same
    /// type, `false` otherwise or when the type of the items is unknown.
    fn same_items(&self, a: &ast::Expr, b: &ast::Expr) -> bool {
        let item = |node| self.item_shape(expr_shape(self.model(), node)?).map(plain);
        let a = item(a);
        a.is_some() && a == item(b)
    }

    /// `len(held)` of a `set`, a `frozenset` or a view of a `dict`.
    fn held_len(&self, held: (Place, Rep), site: Site) -> Expr {
        let class = object_class(held.1).expect("a set or a view");
        let len = self
            .method_func(class, "__len__")
            .expect("a set or a view has __len__");
        self.call_own(len, read(held), Vec::new(), site)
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
    /// method of `set`, a `set` or a `dict`. A value of a union gives a
    /// step for each of its types.
    pub(super) fn each_other(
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
        match self.union_reps(&value, arg) {
            Some(reps) => {
                let site = self.site(arg.range());
                self.by_reps(site, [(value, reps)], &|[value]| step(value))
            }
            None => step(value),
        }
    }

    /// `value`, the value of `arg`, an argument of a method of `set`, a
    /// `set` or a `dict`, as an [`Other`].
    fn set_other(&self, set: ClassId, (arg, value): (&ast::Expr, Expr)) -> Result<Other, Error> {
        let site = self.site(arg.range());
        let items = self.iterator_item_rep(Rep::Object(set));
        let same_items = || self.iterator_item_rep(value.rep()) == items;
        Ok(match value.rep().class() {
            Some(other) if self.is_prelude_class(other, PreludeClass::Set) && same_items() => {
                Other::Set(value)
            }
            Some(other)
                if self.is_prelude_class(other, PreludeClass::FrozenSet) && same_items() =>
            {
                Other::Set(self.frozen_body(value, site))
            }
            Some(other) if self.is_prelude_class(other, PreludeClass::Dict) && same_items() => {
                Other::Dict(value)
            }
            _ => Other::Iter(self.iter_from(arg, value, site)?),
        })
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
    pub(super) fn set_update_from(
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
                self.prelude_call_at(arg, ("dict", "keys_into"), vec![target, dict], site)?
            }
            Other::Iter(it) => {
                self.call_own(self.set_method(class, "from_iter"), target, vec![it], site)
            }
        })
    }

    /// `node`, which `used` takes when it is a display of a `set`.
    pub(super) fn display_in(&self, node: &ast::Expr, used: SetUse) -> Result<Expr, Error> {
        let value = match node {
            ast::Expr::Set(set) => self.expr_by(node, || self.set(node, set, Some(used)))?,
            _ => self.expr(node)?,
        };
        Ok(self.items_only(value))
    }

    /// A display of a `set`. The items go in in order, as `BUILD_SET` puts
    /// them. CPython makes a `frozenset` of a display of constants, once
    /// from the items and once more from the order of the first one, as
    /// the merge of the constants of the code does. A `for` takes that
    /// `frozenset`, and a display of more than two items puts its items in
    /// an empty `set`, as `set_merge` does. A display of more than
    /// `BIG_SET` items whose `hash` may call a method starts from an empty
    /// `set`, and each item goes in right after it runs. `used` is what takes
    /// the display, when it is a `for`, a comprehension or an `in`.
    pub(super) fn set(
        &self,
        expr: &ast::Expr,
        set: &ast::ExprSet,
        used: Option<SetUse>,
    ) -> Result<Expr, Error> {
        let class = self
            .prelude_class_of_node(expr)
            .ok_or_else(|| self.unsupported_type(set, "a set of this type"))?;
        let site = self.site(expr.range());
        let done = self.method_func(class, "done").expect("Set has done");
        let [array] = self.array_params(done);
        let item = self.array_arg(array).rep;
        let constant = set.elts.iter().all(is_constant);
        let seen = match expr_shape(self.model(), expr) {
            Some(Shape::Set(item)) => self.hash_may_call(*item),
            _ => true,
        };
        let first = if set.elts.len() > BIG_SET && seen {
            0
        } else {
            first_starred(&set.elts)
        };
        let (before, after) = set.elts.split_at(first);
        let items = before
            .iter()
            .map(|elt| self.literal_item(elt, item))
            .collect::<Result<_, _>>()?;
        let built = self.new_done(class, [items], site);
        if !after.is_empty() {
            return self.starred_set(class, built, after, site);
        }
        let method = |name, value| {
            let func = self.method_func(class, name).expect("a method of Set");
            generated_call(func, vec![value], Rep::Object(class), site)
        };
        Ok(match used {
            Some(SetUse::Tested) => built,
            Some(SetUse::Iterated) if constant => method("frozen", built),
            None if constant && set.elts.len() > 2 => method("copy", method("frozen", built)),
            _ => built,
        })
    }

    /// `built`, a `set` of `class`, with the items of `elts` after it, the
    /// rest of a display from its first starred item on, or the whole of a
    /// long display. As `SET_UPDATE` and `SET_ADD` do, a starred item puts
    /// its items in the `set` as `update` does, and another one goes in as
    /// `add` does.
    fn starred_set(
        &self,
        class: ClassId,
        built: Expr,
        elts: &[ast::Expr],
        site: Site,
    ) -> Result<Expr, Error> {
        let item = self.iterator_item_rep(Rep::Object(class)).expect("a set");
        let add = self.method_func(class, "add").expect("Set has add");
        let put_item = |set, elt: &ast::Expr| {
            let value = self.literal_item(elt, item)?;
            Ok(self.call_own(add, read(set), vec![value], site))
        };
        let spread = |stmts: &mut Vec<Stmt>, set, (node, value): (&ast::Expr, Expr)| {
            let put = self.each_other(class, (node, value), &|other| {
                let put = self.set_update_from(class, read(set), (node, other), site)?;
                Ok(Expr::after(put, Expr::None))
            })?;
            stmts.push(Stmt::Expr(put));
            Ok(())
        };
        self.put_rest(built, elts, &put_item, &spread)
    }

    /// A call of `set`, which makes a `set` of the type that the checker
    /// gives, as [`Self::new_set`] fills it.
    pub(super) fn set_call(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let class = self
            .prelude_class_of_node(call)
            .ok_or_else(|| self.unsupported_type(call, "a set of this type"))?;
        let arg = match (&call.arguments.args[..], &call.arguments.keywords[..]) {
            ([], []) => None,
            ([arg], []) if !arg.is_starred_expr() => Some(arg),
            _ => return Err(unsupported(call, "a call of set with these arguments")),
        };
        self.new_set(call, class, arg)
    }

    /// `frozenset()` or `frozenset(x)` of an iterable, a `frozenset` that
    /// holds a new `set` of the items. A `frozenset` gives itself, as in
    /// CPython.
    pub(super) fn frozenset_call(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let class = self
            .prelude_class_of_node(call)
            .ok_or_else(|| self.unsupported_type(call, "a frozenset of this type"))?;
        let arg = match (&call.arguments.args[..], &call.arguments.keywords[..]) {
            ([], []) => None,
            ([arg], []) if !arg.is_starred_expr() => Some(arg),
            _ => {
                return Err(unsupported(
                    call,
                    "a call of frozenset with these arguments",
                ));
            }
        };
        let site = self.site(call.range());
        let set = self.prelude_class(PreludeClass::Set);
        let set = match arg {
            Some(arg) if self.prelude_class_of_node(arg) == Some(class) => return self.expr(arg),
            arg => self.new_set(call, set, arg)?,
        };
        Ok(self.new_copy(class, vec![set], site))
    }

    /// A new `set` of `class`, empty, or with the items of the iterable
    /// `arg`, for `call`.
    fn new_set(
        &self,
        call: &ast::ExprCall,
        class: ClassId,
        arg: Option<&ast::Expr>,
    ) -> Result<Expr, Error> {
        let site = self.site(call.range());
        let empty = || self.new_copy(class, Vec::new(), site);
        let Some(arg) = arg else {
            return Ok(empty());
        };
        let value = self.items_expr(arg)?;
        let mut stmts = Vec::new();
        let held = self.hold(&mut stmts, empty());
        let put = self.set_update_with(class, read(held), (arg, value), site)?;
        stmts.push(Stmt::Expr(put));
        Ok(Expr::block(stmts, read(held)))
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
