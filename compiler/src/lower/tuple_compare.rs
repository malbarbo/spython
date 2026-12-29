//! The comparisons of tuples: `==`, the order and `in`.

use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange};

use super::build::{generated_call, if_exact, param, quiet_call, read};
use super::narrow::TupleUse;
use super::number::number_as_int;
use super::shapes::{expr_shape, object_shape};
use super::special::Operand;
use super::tuple::Read;
use super::{Lowering, unsupported};
use crate::Error;
use crate::ir::{ClassId, CmpOp, Expr, FieldId, FuncId, LogicOp, Place, Rep, Site, Stmt, VarId};

impl Lowering<'_, '_> {
    /// `sub in s`, where `s` is a tuple of `class` of a fixed length. Each
    /// item compares with `sub` in order, with the item on the left, up to
    /// the first one that is equal, as `tuplecontains` does. A method
    /// `__eq__` raises at `site`.
    pub(super) fn tuple_contains(
        &self,
        sub: Expr,
        s: Expr,
        (class, site): (ClassId, Site),
    ) -> Result<Expr, Error> {
        let mut stmts = Vec::new();
        let sub = self.hold(&mut stmts, sub);
        let s = self.hold(&mut stmts, s);
        let mut found = Expr::Bool(false);
        for field in self.field_ids(class).rev() {
            let item = || self.field_at(read(s), class, field);
            let eq = self.item_eq(&item, &|| read(sub), site)?;
            found = match found {
                Expr::Bool(false) => eq,
                found => Expr::logic(LogicOp::Or, eq, found),
            };
        }
        Ok(Expr::Block {
            stmts,
            value: Box::new(found),
        })
    }

    /// The comparison `c`, with `ops` and the lowered `operands`, where an
    /// operand is a tuple. A chain compares each pair of operands, and
    /// stops at the first pair that is not true.
    pub(super) fn tuple_compare(
        &self,
        c: &ast::ExprCompare,
        ops: Vec<CmpOp>,
        operands: Vec<(Expr, &ast::Expr)>,
    ) -> Result<Expr, Error> {
        let site = self.site(c.range());
        let operands = (operands.into_iter())
            .map(|(lowered, node)| (lowered, expr_shape(self.model(), node)))
            .collect();
        self.chain(ops, operands, |op, left, right| {
            self.tuple_pair_test(c, op, left, right, site)
        })
    }

    /// `left op right` of the comparison `c` at `site`, where an operand
    /// is a tuple. Two tuples compare item by item. A tuple is equal to no
    /// value of another type, unless the `__eq__` of the value says so,
    /// and a tuple or `None` compares as a uniform value.
    fn tuple_pair_test(
        &self,
        c: &ast::ExprCompare,
        op: CmpOp,
        left: Operand,
        right: Operand,
        site: Site,
    ) -> Result<Expr, Error> {
        // A class of the program other than a tuple has the only `__eq__`
        // that takes a tuple of a fixed length.
        let method = |class| {
            (self.prelude_file(class).is_none() && !self.is_fixed_tuple(class))
                .then(|| self.eq_method(class, op))
                .flatten()
        };
        let calls = matches!(op, CmpOp::Eq | CmpOp::Ne)
            && [&left, &right]
                .iter()
                .flat_map(|(value, shape)| self.classes_of(value.rep(), || shape.clone()))
                .any(|class| method(class).is_some());
        if calls {
            return self.special_eq(c, op, left, right, site);
        }
        let [left, right] = [left, right].map(|(value, _)| self.items_only(value));
        if let (Some(ours), Some(theirs)) =
            (self.fixed_tuple(left.rep()), self.fixed_tuple(right.rep()))
        {
            let func = match op {
                CmpOp::Eq | CmpOp::Ne => self.tuple_eq(ours, theirs)?,
                _ => self.tuple_order(c, ours, theirs, op)?,
            };
            let test = generated_call(func, vec![left, right], Rep::Bool, site);
            return Ok(match op {
                CmpOp::Ne => Expr::Not(Box::new(test)),
                _ => test,
            });
        }
        if !matches!(op, CmpOp::Eq | CmpOp::Ne) {
            // A tuple of a fixed length becomes a tuple of the copy of
            // `Tuple` on the other side.
            let copy = self
                .any_tuple_or_none(left.rep())
                .or_else(|| self.any_tuple_or_none(right.rep()))
                .filter(|_| {
                    [left.rep(), right.rep()]
                        .iter()
                        .all(|rep| matches!(rep, Rep::Object(_)))
                });
            let Some(class) = copy else {
                return Err(unsupported(c, "an order of a tuple and a value of a union"));
            };
            let (Some(left), Some(right)) =
                (self.items_as(left, class), self.items_as(right, class))
            else {
                return Err(unsupported(c, "an order of tuples of two types"));
            };
            return self.any_tuple_order(c, op, left, right, site);
        }
        Ok(Expr::compare(self.uniform(left), op, self.uniform(right)))
    }

    /// The function that tells whether a tuple of `class` and a tuple of
    /// `other` are equal, as a `bool`. The items compare in order, up to
    /// the first pair that is not equal, and two tuples of different
    /// lengths are not equal.
    pub(super) fn tuple_eq(&self, class: ClassId, other: ClassId) -> Result<FuncId, Error> {
        if let Some(&func) = self.classes.borrow().tuple_eqs.get(&(class, other)) {
            return Ok(func);
        }
        let func = self.reserve(vec![Rep::Object(class), Rep::Object(other)], Rep::Bool);
        self.classes
            .borrow_mut()
            .tuple_eqs
            .insert((class, other), func);
        let body = self.or_abandon(func, self.tuple_eq_value(class, other), || {
            (self.classes.borrow_mut().tuple_eqs).remove(&(class, other));
        })?;
        self.define(func, false, vec![Stmt::Return(Some(body))]);
        Ok(func)
    }

    /// The result of the function of [`Self::tuple_eq`].
    fn tuple_eq_value(&self, class: ClassId, other: ClassId) -> Result<Expr, Error> {
        let (ours, theirs) = (self.field_reps(class), self.field_reps(other));
        let mut same = Expr::Bool(true);
        for field in (0..ours.len().min(theirs.len())).rev().map(FieldId::new) {
            let eq = self.item_eq(
                &|| self.param_field(0, class, field),
                &|| self.param_field(1, other, field),
                Site::Caller,
            )?;
            same = match same {
                Expr::Bool(true) => eq,
                same => Expr::logic(LogicOp::And, eq, same),
            };
        }
        // The items of two tuples of different lengths compare up to the
        // first pair that is not equal, as in `tuplerichcompare`.
        Ok(match ours.len() == theirs.len() {
            true => same,
            false => Expr::after(same, Expr::Bool(false)),
        })
    }

    /// The function that tells whether `left op right` holds for an order
    /// `op`, a tuple of `class` on the left and a tuple of `other` on the
    /// right, as a `bool`. The first pair of items that are not equal
    /// decides, and the lengths decide when one tuple starts with the
    /// other, as in `tuplerichcompare`. The order of an item comes from
    /// its type, and `node` is the code that refuses an item without one.
    pub(super) fn tuple_order(
        &self,
        node: &impl Ranged,
        class: ClassId,
        other: ClassId,
        op: CmpOp,
    ) -> Result<FuncId, Error> {
        let key = (class, other, op);
        if let Some(&func) = self.classes.borrow().tuple_orders.get(&key) {
            return Ok(func);
        }
        // An item may have the class of its tuple.
        let func = self.reserve(vec![Rep::Object(class), Rep::Object(other)], Rep::Bool);
        self.classes.borrow_mut().tuple_orders.insert(key, func);
        let body = self.or_abandon(func, self.tuple_order_body(node, class, other, op), || {
            self.classes.borrow_mut().tuple_orders.remove(&key);
        })?;
        self.define(func, false, body);
        Ok(func)
    }

    /// The code of the function of [`Self::tuple_order`].
    fn tuple_order_body(
        &self,
        node: &impl Ranged,
        class: ClassId,
        other: ClassId,
        op: CmpOp,
    ) -> Result<Vec<Stmt>, Error> {
        let (ours, theirs) = (self.field_reps(class), self.field_reps(other));
        let mut body = Vec::new();
        for field in (0..ours.len().min(theirs.len())).map(FieldId::new) {
            let left = || self.param_field(0, class, field);
            let right = || self.param_field(1, other, field);
            let order = self.item_order(node, left(), right(), op)?;
            body.push(Stmt::If {
                cond: Expr::Not(Box::new(self.item_eq(&left, &right, Site::Caller)?)),
                then: vec![Stmt::Return(Some(order))],
                else_: Vec::new(),
            });
        }
        let length = |count: usize| Expr::Int(i32::try_from(count).expect("fewer than 2^31 items"));
        body.push(Stmt::Return(Some(Expr::compare(
            length(ours.len()),
            op,
            length(theirs.len()),
        ))));
        Ok(body)
    }

    /// The field at `field` of the parameter `i`, a tuple of `class`.
    pub(super) fn param_field(&self, i: usize, class: ClassId, field: FieldId) -> Expr {
        self.field_at(param(i, Rep::Object(class)), class, field)
    }

    /// Whether the items that `ours` and `theirs` read, at the same index
    /// of two tuples, are equal, as a `bool`. Two items that are the same
    /// object are equal without the comparison, as in
    /// `PyObject_RichCompareBool`. A method `__eq__` raises at `site`.
    fn item_eq(&self, ours: Read, theirs: Read, site: Site) -> Result<Expr, Error> {
        let (a, b) = (ours().rep(), theirs().rep());
        if let (Some(class), Some(other)) = (self.fixed_tuple(a), self.fixed_tuple(b)) {
            let func = self.tuple_eq(class, other)?;
            return Ok(generated_call(
                func,
                vec![ours(), theirs()],
                Rep::Bool,
                site,
            ));
        }
        if primitive_pair(a, b) {
            return self.primitive_compare(CmpOp::Eq, ours(), theirs());
        }
        // A uniform item may hold an object of any class.
        let shape = |rep| (rep == Rep::Uniform).then(|| object_shape(self.model()));
        let eq = if self.calls_eq((a, || shape(a)), (b, || shape(b)), CmpOp::Eq) {
            self.special_eq(
                &TextRange::default(),
                CmpOp::Eq,
                (ours(), shape(a)),
                (theirs(), shape(b)),
                site,
            )?
        } else {
            let shared: Vec<ClassId> = {
                let theirs = self.dataclasses_in(b, || shape(b));
                let mut shared = self.dataclasses_in(a, || shape(a));
                shared.retain(|class| theirs.contains(class));
                shared
            };
            if !shared.is_empty() {
                self.dataclass_eq(ours(), theirs(), shared, site)?
            } else {
                // Two objects of classes without `__eq__` compare their
                // identity, and the rest compare as uniform values.
                let rep = match self.join(a, b) {
                    Some(rep @ (Rep::Object(_) | Rep::ObjectOrNone(_) | Rep::Func(_)))
                        if !self.holds_fixed_tuple(rep) =>
                    {
                        rep
                    }
                    _ => Rep::Uniform,
                };
                let coerce = |value| self.coerce(value, rep).expect("the join holds both values");
                Expr::compare(coerce(ours()), CmpOp::Eq, coerce(theirs()))
            }
        };
        let reference = |rep: Rep| rep == Rep::Uniform || rep.class().is_some();
        if !(reference(a) && reference(b) && self.join(a, b).is_some()) {
            return Ok(eq);
        }
        let rep = self.join(a, b).expect("a join");
        let coerce = |value| self.coerce(value, rep).expect("the join holds both values");
        Ok(Expr::logic(
            LogicOp::Or,
            Expr::Is(Box::new(coerce(ours())), Box::new(coerce(theirs()))),
            eq,
        ))
    }

    /// Whether `ours op theirs` holds for an order `op` of two items of
    /// tuples, as a `bool`. A number and a `str` have an order, and an
    /// object takes it from its class, as a list or a tuple does. `node` is
    /// the code that refuses an item of another type.
    fn item_order(
        &self,
        node: &impl Ranged,
        ours: Expr,
        theirs: Expr,
        op: CmpOp,
    ) -> Result<Expr, Error> {
        let (a, b) = (ours.rep(), theirs.rep());
        if let (Some(class), Some(other)) = (self.fixed_tuple(a), self.fixed_tuple(b)) {
            let func = self.tuple_order(node, class, other, op)?;
            return Ok(generated_call(
                func,
                vec![ours, theirs],
                Rep::Bool,
                Site::Caller,
            ));
        }
        if primitive_pair(a, b) {
            return self.primitive_compare(op, ours, theirs);
        }
        // A uniform item finds its order by its class when the program runs.
        if a.class().is_some() || b.class().is_some() || a == Rep::Uniform || b == Rep::Uniform {
            return self.special_order(node, op, (ours, None), (theirs, None), Site::Caller);
        }
        Err(unsupported(
            node,
            "an order of tuples with items of this type",
        ))
    }

    /// `ours op theirs` for two numbers or two `str`, which
    /// `primitive_pair` tells apart.
    pub(super) fn primitive_compare(
        &self,
        op: CmpOp,
        ours: Expr,
        theirs: Expr,
    ) -> Result<Expr, Error> {
        let anywhere = TextRange::default();
        let (ours, theirs) = match (ours.rep(), theirs.rep()) {
            (Rep::Str, Rep::Str) => (ours, theirs),
            // The compare of two uniform values takes an `int` of any size.
            (Rep::Integer, _) | (_, Rep::Integer) => (self.uniform(ours), self.uniform(theirs)),
            (Rep::Float, _) | (_, Rep::Float) => (
                self.number_as_float(ours, &anywhere, Site::Never)?,
                self.number_as_float(theirs, &anywhere, Site::Never)?,
            ),
            _ => (
                number_as_int(ours, &anywhere)?,
                number_as_int(theirs, &anywhere)?,
            ),
        };
        Ok(Expr::compare(ours, op, theirs))
    }

    /// Gives each tuple of a class that the program makes, of a fixed
    /// length or a copy of `Tuple`, the function that tells whether it is
    /// equal to a uniform value, which the `==` of two uniform values
    /// calls. Returns `true` if it gives one, `false` otherwise.
    pub(super) fn declare_tuple_eqs(&self) -> Result<bool, Error> {
        let mut declared = false;
        for class in self.all_classes() {
            let waits = self.is_tuple_like(class) && {
                let classes = self.classes.borrow();
                classes.instantiated.contains(&class) && !classes.uniform_eqs.contains_key(&class)
            };
            if waits {
                let func = self.uniform_tuple_eq(class)?;
                self.classes.borrow_mut().uniform_eqs.insert(class, func);
                declared = true;
            }
        }
        Ok(declared)
    }

    /// The function that tells whether a tuple of `class` is equal to a
    /// uniform value, as a `bool`. A tuple of another class becomes a
    /// `tuple[object, ...]`, as the tuple of `class` does, and the two
    /// compare item by item. A value of another type is not equal.
    fn uniform_tuple_eq(&self, class: ClassId) -> Result<FuncId, Error> {
        let uniforms = self.object_tuple_class();
        let own = || param(0, Rep::Object(class));
        let other = || param(1, Rep::Uniform);
        let held = || param(2, Rep::Uniform);
        let same_class = if self.is_fixed_tuple(class) {
            let theirs = Expr::AsExact {
                value: Box::new(other()),
                class,
            };
            let eq = self.tuple_eq(class, class)?;
            generated_call(eq, vec![own(), theirs], Rep::Bool, Site::Caller)
        } else {
            let eq = self.method_func(class, "__eq__").expect("Tuple has __eq__");
            generated_call(eq, vec![own(), other()], Rep::Bool, Site::Caller)
        };
        let converted = if class == uniforms {
            own()
        } else {
            let convert = self
                .tuple_conversion(class, uniforms)
                .expect("each item converts to a uniform value");
            quiet_call(convert, vec![own()], Rep::Object(uniforms))
        };
        let eq = self
            .method_func(uniforms, "__eq__")
            .expect("Tuple has __eq__");
        let body = vec![
            if_exact(other, class, |_| vec![Stmt::Return(Some(same_class))]),
            Stmt::Assign {
                targets: vec![Place::Local(VarId::new(2))],
                value: quiet_call(
                    self.normalizer(uniforms, TupleUse::Items),
                    vec![other()],
                    Rep::Uniform,
                ),
            },
            if_exact(held, uniforms, |_| {
                vec![Stmt::Return(Some(generated_call(
                    eq,
                    vec![converted, held()],
                    Rep::Bool,
                    Site::Caller,
                )))]
            }),
            Stmt::Return(Some(Expr::Bool(false))),
        ];
        let func = self.reserve(vec![Rep::Object(class), Rep::Uniform], Rep::Bool);
        self.define_with(func, false, &[Rep::Uniform], body);
        Ok(func)
    }

    /// The function that gives `x op y` for an order `op` of two uniform
    /// values, as a uniform value, or `NotImplemented` when one of them is
    /// not a tuple. Each tuple becomes a `tuple[object, ...]`, so the code
    /// has no arm for a pair of classes. `node` is the code that refuses
    /// the order.
    pub(super) fn uniform_order(&self, node: &impl Ranged, op: CmpOp) -> Result<FuncId, Error> {
        if let Some(&func) = self.classes.borrow().uniform_orders.get(&op) {
            return Ok(func);
        }
        let func = self.reserve(vec![Rep::Uniform, Rep::Uniform], Rep::Uniform);
        self.classes.borrow_mut().uniform_orders.insert(op, func);
        let uniforms = self.object_tuple_class();
        let held = |i: usize| param(i + 2, Rep::Uniform);
        let normalize = |i: usize| Stmt::Assign {
            targets: vec![Place::Local(VarId::new(i + 2))],
            value: quiet_call(
                self.normalizer(uniforms, TupleUse::Items),
                vec![param(i, Rep::Uniform)],
                Rep::Uniform,
            ),
        };
        let tuple = |i: usize| Expr::AsExact {
            value: Box::new(held(i)),
            class: uniforms,
        };
        let order = self.any_tuple_order(node, op, tuple(0), tuple(1), Site::Caller);
        let order = self.or_abandon(func, order, || {
            self.classes.borrow_mut().uniform_orders.remove(&op);
        })?;
        let order = self.uniform(order);
        let both = if_exact(|| held(1), uniforms, |_| vec![Stmt::Return(Some(order))]);
        let body = vec![
            normalize(0),
            if_exact(|| held(0), uniforms, |_| vec![normalize(1), both]),
            Stmt::Return(Some(Expr::NotImplemented)),
        ];
        self.define_with(func, false, &[Rep::Uniform, Rep::Uniform], body);
        Ok(func)
    }
}

/// Returns `true` if items of `a` and `b` are two numbers or two `str`,
/// which `primitive_compare` compares, `false` otherwise.
fn primitive_pair(a: Rep, b: Rep) -> bool {
    let number = |rep| matches!(rep, Rep::Int | Rep::Integer | Rep::Bool | Rep::Float);
    (number(a) && number(b)) || (a == Rep::Str && b == Rep::Str)
}
