//! The code of an operation whose operands may have more than one rep: a test of
//! each operand and an arm for each rep.

use std::cell::RefCell;

use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange};
use ty_python_semantic::HasType;

use super::build::{read, read_held};
use super::narrow::TupleUse;
use super::shapes::shared_constraints;
use super::{Held, Lowering, unsupported};
use crate::Error;
use crate::ir::{Expr, Place, Rep, Site, Stmt, VarId};

/// The value that the lowering gives for each node, by its range, in place
/// of the lowering of the node.
#[derive(Default)]
pub(super) struct Substitutes(RefCell<Vec<(TextRange, Substitute)>>);

impl Substitutes {
    pub(super) fn swap(&self, other: &Self) {
        self.0.swap(&other.0);
    }
}

/// The value that the lowering gives for a node in place of its lowering.
enum Substitute {
    /// A value for one read of the node, such as an argument that ran
    /// before the lowering of its call.
    Once(Expr),
    /// A local for every read of the node. It is the item that a read of the
    /// target of a `for` over `*args` reads, while the lowering gives the
    /// body once for each item, or the value of a `yield from`. A loop in
    /// the body may lower its own body more than once, so the local stays.
    Local(VarId, Rep),
}

/// The reps of each constraint of the one type variable that some values are
/// of, and `None` for values of no such variable.
pub(super) type Constraints<'r> = Option<&'r [Vec<Rep>]>;

/// The value of the node at a range, which a hidden variable holds.
pub(super) type HeldNode = (TextRange, Held);

impl Lowering<'_, '_> {
    /// The value that `arm` gives for `values`, each with the reps of the
    /// types it may have, where `arm` takes each value narrowed to one of
    /// its reps. The values run in order first. A value of several reps
    /// gets a test of each one but the last, and the last takes the value
    /// without a test, since the checker proves that the value has one of
    /// them. The operation is at `site`.
    pub(super) fn by_reps<const N: usize>(
        &self,
        site: Site,
        values: [(Expr, Vec<Rep>); N],
        arm: &dyn Fn([Expr; N]) -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        self.by_constraints(site, values, None, arm)
    }

    /// [`Self::by_reps`], where `constraints` has the reps of each
    /// constraint of the type variable of every value, when the values are
    /// of one with constraints. The values have the type of the same
    /// constraint, so only the reps of one constraint get an arm together.
    fn by_constraints<const N: usize>(
        &self,
        site: Site,
        values: [(Expr, Vec<Rep>); N],
        constraints: Constraints<'_>,
        arm: &dyn Fn([Expr; N]) -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        let mut stmts = Vec::new();
        let held: Vec<_> = (values.into_iter())
            .map(|(value, mut reps)| {
                // A test of an `int` finds a `bool` too, so the `bool` comes
                // first. A test of a tuple finds a `NamedTuple` too, so the
                // tuple comes last.
                reps.sort_by_key(|rep| match rep {
                    Rep::Bool => 0,
                    rep if self.any_tuple_or_none(*rep).is_some() => 2,
                    _ => 1,
                });
                (self.hold_value(&mut stmts, value), reps)
            })
            .collect();
        let value = self.split_reps(site, &held, (Vec::new(), constraints), &|values| {
            let Ok(values) = values.try_into() else {
                unreachable!("an arm takes a value of each value");
            };
            arm(values)
        })?;
        Ok(Expr::Block {
            stmts,
            value: Box::new(value),
        })
    }

    /// [`Self::by_reps`] where each arm gives a value of the type of
    /// `node`, in the rep of that type.
    pub(super) fn by_reps_as<const N: usize>(
        &self,
        node: &(impl HasType + Ranged),
        values: [(Expr, Vec<Rep>); N],
        arm: &dyn Fn([Expr; N]) -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        self.by_constraints_as(node, values, None, arm)
    }

    /// [`Self::by_constraints`] where each arm gives a value of the type of
    /// `node`, in the rep of that type.
    fn by_constraints_as<const N: usize>(
        &self,
        node: &(impl HasType + Ranged),
        values: [(Expr, Vec<Rep>); N],
        constraints: Constraints<'_>,
        arm: &dyn Fn([Expr; N]) -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        let ret = self.result_rep(node)?;
        self.by_constraints(self.site(node.range()), values, constraints, &|values| {
            let value = arm(values)?;
            // The item of a tuple is a uniform value.
            if value.rep() == Rep::Uniform && ret != Rep::Uniform {
                let text = "the value has another type than its annotation".to_owned();
                return self.expect_type((node, node.range()), value, text, false);
            }
            self.coerce(value, ret)
                .ok_or_else(|| unsupported(node, "results of two types"))
        })
    }

    /// [`Self::by_reps`] for the two operands of a comparison, each beside
    /// its node, where two operands of one type variable with constraints
    /// get an arm for each pair that [`Self::constraint_reps`] gives.
    pub(super) fn by_pair(
        &self,
        site: Site,
        [(left, left_node), (right, right_node)]: [((Expr, Vec<Rep>), &ast::Expr); 2],
        arm: &dyn Fn([Expr; 2]) -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        let constraints = self.constraint_reps(left_node, right_node);
        self.by_constraints(site, [left, right], constraints.as_deref(), arm)
    }

    /// The value that `arm` gives for `operands`, each lowered beside its
    /// node, where `node` is the operation. An operand that
    /// [`Self::union_reps`] takes apart gives an arm for each of its types,
    /// as [`Self::by_reps_as`] says, and two operands of one type variable
    /// with constraints an arm for each pair that
    /// [`Self::constraint_reps`] gives.
    pub(super) fn split_operands<const N: usize>(
        &self,
        node: &(impl HasType + Ranged),
        operands: [(Expr, &ast::Expr); N],
        arm: &dyn Fn([Expr; N]) -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        self.split_by(node, operands, false, arm)
    }

    /// [`Self::split_operands`], where a `bool` and an `int` of the program
    /// share an arm when `numbers` is `true`. An operand that is one of
    /// them needs no test.
    fn split_by<const N: usize>(
        &self,
        node: &(impl HasType + Ranged),
        operands: [(Expr, &ast::Expr); N],
        numbers: bool,
        arm: &dyn Fn([Expr; N]) -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        let mut reps = Vec::with_capacity(N);
        let nodes = operands.each_ref().map(|(_, operand)| *operand);
        let values = operands.map(|(value, operand)| {
            let mut of = self.union_reps(&value, operand);
            if let Some(of) = &mut of
                && numbers
                && of.contains(&Rep::Integer)
            {
                of.retain(|rep| *rep != Rep::Bool);
            }
            if of.as_deref() == Some(&[Rep::Integer]) {
                reps.push(None);
                return Expr::Narrow {
                    value: Box::new(value),
                    rep: Rep::Integer,
                };
            }
            reps.push(of);
            value
        });
        if reps.iter().all(Option::is_none) {
            return arm(values);
        }
        let constraints = match nodes.as_slice() {
            [left, right] => self.constraint_reps(left, right),
            _ => None,
        };
        let mut reps = reps.into_iter();
        let values = values.map(|value| {
            let reps = reps.next().flatten().unwrap_or_else(|| vec![value.rep()]);
            (value, reps)
        });
        self.by_constraints_as(node, values, constraints.as_deref(), arm)
    }

    /// [`Self::split_operands`] for an operator to which a `bool` is the `int`
    /// 0 or 1, so an operand of the program gets one arm for the two.
    pub(super) fn split_numbers<const N: usize>(
        &self,
        node: &(impl HasType + Ranged),
        operands: [(Expr, &ast::Expr); N],
        arm: &dyn Fn([Expr; N]) -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        self.split_by(node, operands, true, arm)
    }

    /// The reps of each constraint of the type variable of both `left` and
    /// `right`, and `None` when the two are not of one with constraints.
    fn constraint_reps(&self, left: &ast::Expr, right: &ast::Expr) -> Option<Vec<Vec<Rep>>> {
        let constraints = shared_constraints(self.model(), left, right)?.into_iter();
        constraints
            .map(|shape| {
                let types = self.union_types(shape.clone());
                self.type_reps(types.unwrap_or_else(|| vec![shape]))
            })
            .collect()
    }

    /// The value of each of `nodes`, which run in order in `stmts`, in a
    /// hidden variable.
    pub(super) fn hold_nodes<'n>(
        &self,
        stmts: &mut Vec<Stmt>,
        nodes: impl IntoIterator<Item = &'n ast::Expr>,
    ) -> Result<Vec<HeldNode>, Error> {
        (nodes.into_iter())
            .map(|node| {
                let value = self.expr(node)?;
                Ok((node.range(), self.hold_value(stmts, value)))
            })
            .collect()
    }

    /// The value that `lower` gives for `node`, where the lowering of each
    /// node of `held` reads its hidden variable. A lowering that does not
    /// read a node would run its code a second time, so it is unsupported.
    pub(super) fn substituting(
        &self,
        node: &impl Ranged,
        held: &[HeldNode],
        lower: impl FnOnce() -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        let reads = held.iter().map(|(range, held)| (*range, read_held(*held)));
        self.substituting_values(node, reads.collect(), lower)
    }

    /// What `lower` gives, where its one read of the node at `range` gets
    /// `value`, whose code runs there. A lowering that does not read the
    /// node drops that code, so it is unsupported.
    pub(super) fn substituting_value<T>(
        &self,
        range: TextRange,
        value: Expr,
        lower: impl FnOnce() -> Result<T, Error>,
    ) -> Result<T, Error> {
        self.substituting_values(&range, vec![(range, value)], lower)
    }

    /// [`Self::substituting_value`] for the value of each node of `values`. The
    /// refusal is at `node`.
    fn substituting_values<T>(
        &self,
        node: &impl Ranged,
        values: Vec<(TextRange, Expr)>,
        lower: impl FnOnce() -> Result<T, Error>,
    ) -> Result<T, Error> {
        let once = values
            .into_iter()
            .map(|(range, value)| (range, Substitute::Once(value)));
        let (value, unread) = self.with_substitutes(once.collect(), lower);
        let value = value?;
        if unread {
            return Err(unsupported(node, "this code on a value of a union"));
        }
        Ok(value)
    }

    /// What `lower` gives, where every read of a node at one of `ranges`
    /// reads the local `var` of `rep`.
    pub(super) fn substituting_local<T>(
        &self,
        ranges: &[TextRange],
        (var, rep): (VarId, Rep),
        lower: impl FnOnce() -> T,
    ) -> T {
        let locals = (ranges.iter()).map(|range| (*range, Substitute::Local(var, rep)));
        self.with_substitutes(locals.collect(), lower).0
    }

    /// What `lower` gives with `added`, the substitutes of the nodes at some
    /// ranges, in the list, and whether one of them is there after it. No
    /// one stays there.
    fn with_substitutes<T>(
        &self,
        added: Vec<(TextRange, Substitute)>,
        lower: impl FnOnce() -> T,
    ) -> (T, bool) {
        let ranges: Vec<TextRange> = added.iter().map(|(range, _)| *range).collect();
        self.context.substitutes.0.borrow_mut().extend(added);
        let value = lower();
        let mut substitutes = self.context.substitutes.0.borrow_mut();
        let count = substitutes.len();
        substitutes.retain(|(range, _)| !ranges.contains(range));
        (value, substitutes.len() != count)
    }

    /// The value that takes the place of the lowering of `node`, and `None`
    /// for a node without one. A value for one read leaves the list.
    pub(super) fn substitute(&self, node: &impl Ranged) -> Option<Expr> {
        let mut substitutes = self.context.substitutes.0.borrow_mut();
        let i = (substitutes.iter()).position(|(range, _)| *range == node.range())?;
        if let Some((_, Substitute::Local(var, rep))) = substitutes.get(i) {
            return Some(read((Place::Local(*var), *rep)));
        }
        let (_, Substitute::Once(value)) = substitutes.swap_remove(i) else {
            unreachable!("a local stays");
        };
        Some(value)
    }

    /// The code of [`Self::by_constraints`] for the values of `held` after
    /// the ones of `done`, each with the rep that its arm narrows it to.
    fn split_reps(
        &self,
        site: Site,
        held: &[(Held, Vec<Rep>)],
        (done, constraints): (Vec<(Held, Rep)>, Constraints<'_>),
        arm: &dyn Fn(Vec<Expr>) -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        let Some(((value, reps), rest)) = held.split_first() else {
            // A method of an operand gets the other operand, so the program
            // may see the tuple.
            let seen = (done.iter()).any(|(_, rep)| match rep.class() {
                Some(class) => self.prelude_file(class).is_none() && !self.is_fixed_tuple(class),
                None => *rep == Rep::Uniform,
            });
            let used = match seen {
                true => TupleUse::Seen,
                false => TupleUse::Items,
            };
            let values = (done.into_iter())
                .map(|(value, rep)| match value {
                    Some((_, held)) if held != rep && self.any_tuple_or_none(rep).is_some() => {
                        let value = self.uniform(read_held(value));
                        self.narrow_for(value, rep, site, used)
                    }
                    Some((_, held)) if held != rep => Expr::Narrow {
                        value: Box::new(read_held(value)),
                        rep,
                    },
                    _ => read_held(value),
                })
                .collect();
            return arm(values);
        };
        let narrowed = |rep| {
            let mut done = done.clone();
            done.push((*value, rep));
            let Some(constraints) = constraints else {
                return self.split_reps(site, rest, (done, None), arm);
            };
            // An object of a class passes the test of the class when its
            // constraint is a base of the class too, and a `NamedTuple` is
            // a value of a constraint of a tuple.
            let is_tuple = self.holds_fixed_tuple(rep);
            let takes =
                |of: Rep| self.holds(of, rep) || (is_tuple && self.any_tuple_or_none(of).is_some());
            let left: Vec<_> = (constraints.iter())
                .filter(|reps| reps.iter().any(|of| takes(*of)))
                .cloned()
                .collect();
            let rest: Vec<_> = (rest.iter())
                .map(|(value, reps)| {
                    let of_one = |rep: &&Rep| left.iter().any(|reps| reps.contains(rep));
                    (*value, reps.iter().filter(of_one).copied().collect())
                })
                .collect();
            self.split_reps(site, &rest, (done, Some(&left)), arm)
        };
        let (last, others) = reps.split_last().expect("a value has a rep");
        let mut result = narrowed(*last)?;
        for rep in others.iter().rev() {
            result = Expr::IfElse {
                cond: Box::new(self.rep_test(*value, *rep)),
                then: Box::new(narrowed(*rep)?),
                else_: Box::new(result),
            };
        }
        Ok(result)
    }

    /// The test of whether `value` is a value of `rep`. The one of a copy
    /// of `Tuple` finds each tuple, whose class may be another.
    pub(super) fn rep_test(&self, value: Held, rep: Rep) -> Expr {
        match self.any_tuple_or_none(rep) {
            Some(_) => self.tuple_test(self.uniform(read_held(value))),
            None => Expr::IsInstance {
                value: Box::new(read_held(value)),
                rep: Some(rep),
                check: None,
            },
        }
    }
}
