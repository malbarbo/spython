//! The operators and the builtins that call a special method of a class of
//! the program.

use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange};

use super::build::{generated_call, param, switch, try_switch, widen};
use super::class::enum_members::VALUE;
use super::expr::plain_truth;
use super::flow::return_values;
use super::number::before_integer;
use super::operators::{Op, Side, arith_methods, bit_op, inplace_method};
use super::prelude_class::PreludeClass;
use super::reps::arg_rep;
use super::shapes::{Shape, expr_shape};
use super::special_form::{SpecialForm, special_form};
use super::{Lowering, unsupported};
use crate::Error;
use crate::ir::{ClassId, CmpOp, Expr, FuncId, Rep, Site, Stmt};

/// A lowered operand, with the type that the checker gives it.
pub(super) type Operand = (Expr, Option<Shape>);

impl Lowering<'_, '_> {
    /// The method of `class` that `left op right` calls with an object of
    /// the class on the left, for `op` `==` or `!=`. `!=` calls `__ne__`, and the
    /// `__ne__` of `object` gives the `not` of `__eq__`. `None` when the
    /// method is the one of `object`, which compares the identity of the
    /// objects.
    pub(super) fn eq_method(&self, class: ClassId, op: CmpOp) -> Option<OperatorMethod> {
        let method = |name, negated| {
            let func = self.method_func(class, name)?;
            Some(OperatorMethod { func, negated })
        };
        match op {
            CmpOp::Ne => method("__ne__", false).or_else(|| method("__eq__", true)),
            _ => method("__eq__", false),
        }
    }

    /// The class of each object that a value of `rep` may be, where `shape`
    /// gives the type of a uniform value.
    pub(super) fn classes_of(
        &self,
        rep: Rep,
        shape: impl FnOnce() -> Option<Shape>,
    ) -> Vec<ClassId> {
        match rep {
            Rep::Object(class) | Rep::ObjectOrNone(class) => self.descendants(class),
            Rep::Uniform => self.classes_in(shape()),
            _ => Vec::new(),
        }
    }

    /// Returns `true` if `left op right` of two lowered operands, each with
    /// its node, may call a special method of the program, `false`
    /// otherwise. An order calls one when an operand is an object, and `==`
    /// and `!=` when an operand may be an object of a class with `__eq__`
    /// or `__ne__`.
    pub(super) fn calls_special(
        &self,
        (left, left_node): &(Expr, &ast::Expr),
        (right, right_node): &(Expr, &ast::Expr),
        op: CmpOp,
    ) -> bool {
        if order_methods(op).is_some() {
            let shapes = [left_node, right_node].map(|node| expr_shape(self.model(), *node));
            return self.orders_in_prelude([left.rep(), right.rep()], [&shapes[0], &shapes[1]]);
        }
        self.calls_eq(
            (left.rep(), || expr_shape(self.model(), *left_node)),
            (right.rep(), || expr_shape(self.model(), *right_node)),
            op,
        )
    }

    /// Returns `true` if an order of values of `reps`, of the types of
    /// `shapes`, goes to `richcompare` of the prelude, `false` otherwise.
    /// An object finds its method there. The checker proves the order of a
    /// uniform value of the program, but not of one of a type variable of
    /// the prelude, as the items of a `list[int | str]`, or of a protocol,
    /// which `int` and `str` may both satisfy, or of a value that may be
    /// `None`, which the files of the library have. `richcompare` raises the
    /// `TypeError` for them.
    fn orders_in_prelude(&self, reps: [Rep; 2], shapes: [&Option<Shape>; 2]) -> bool {
        reps.iter().zip(shapes).any(|(rep, shape)| {
            rep.class().is_some()
                || matches!(rep, Rep::StrOrNone | Rep::None)
                || *rep == Rep::Uniform && (self.in_prelude() || self.is_protocol_shape(shape))
        })
    }

    /// Returns `true` if `left op right` of values of the reps of `left`
    /// and `right`, each with the function of its type, is `==` or `!=` and
    /// may call a method `__eq__` or `__ne__` of the program, `false`
    /// otherwise.
    pub(super) fn calls_eq(
        &self,
        left: (Rep, impl FnOnce() -> Option<Shape>),
        right: (Rep, impl FnOnce() -> Option<Shape>),
        op: CmpOp,
    ) -> bool {
        matches!(op, CmpOp::Eq | CmpOp::Ne)
            && self
                .classes_of(left.0, left.1)
                .into_iter()
                .chain(self.classes_of(right.0, right.1))
                .any(|class| self.eq_method(class, op).is_some())
    }

    /// The comparison `c`, with `ops` and the lowered `operands`, where a
    /// pair of operands may call a special method. A chain compares each
    /// pair of operands, and stops at the first pair that is not true.
    pub(super) fn special_compare(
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
            self.pair_test(c, op, left, right, site)
        })
    }

    /// The comparison of `operands` with `ops`, where `test` gives the test
    /// of a pair. Each operand has beside it what `test` needs to know of
    /// it. A chain with more than one test runs an operand once, and only
    /// when the tests before it hold.
    pub(super) fn chain<T: Clone>(
        &self,
        ops: Vec<CmpOp>,
        operands: Vec<(Expr, T)>,
        mut test: impl FnMut(CmpOp, (Expr, T), (Expr, T)) -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        let mut operands = operands.into_iter();
        let first = operands.next().expect("a comparison has a first operand");
        if let [op] = *ops {
            let right = operands.next().expect("a comparison has a second operand");
            return test(op, first, right);
        }
        // A value of `None` has no local of its own in a chain.
        let held = |value: Expr| match value.rep() {
            Rep::None => self.uniform(value),
            _ => value,
        };
        let (first, mut left) = (held(first.0), first.1);
        let mut rep = first.rep();
        let mut links = Vec::new();
        for (op, (operand, right)) in ops.into_iter().zip(operands) {
            let operand = held(operand);
            let pair = (
                (Expr::ChainLeft(rep), left),
                (Expr::ChainRight(operand.rep()), right.clone()),
            );
            (rep, left) = (operand.rep(), right);
            links.push((operand, test(op, pair.0, pair.1)?));
        }
        Ok(Expr::Chain {
            first: Box::new(first),
            links,
        })
    }

    /// `left op right` of a comparison `c` at `site`, a `bool`, where an
    /// operand is an object.
    fn pair_test(
        &self,
        c: &ast::ExprCompare,
        op: CmpOp,
        left: Operand,
        right: Operand,
        site: Site,
    ) -> Result<Expr, Error> {
        let object = left.0.rep().class().is_some() || right.0.rep().class().is_some();
        let reps = [left.0.rep(), right.0.rep()];
        // A chain gets here when any of its pairs has a `None` or an
        // object, so this pair may be two `str`s.
        if order_methods(op).is_some()
            && (reps == [Rep::Str; 2] || self.orders_in_prelude(reps, [&left.1, &right.1]))
        {
            return self.special_order(c, op, left, right, site);
        }
        if self.calls_eq(
            (left.0.rep(), || left.1.clone()),
            (right.0.rep(), || right.1.clone()),
            op,
        ) {
            return self.special_eq(c, op, left, right, site);
        }
        if order_methods(op).is_some() || !object {
            return Err(unsupported(
                c,
                "a chain of comparisons of objects and other values",
            ));
        }
        let eq = self.object_eq(left, right, site)?;
        Ok(match op {
            CmpOp::Ne => Expr::Not(Box::new(eq)),
            _ => eq,
        })
    }

    /// Returns `true` if the order `op` compares two values of `item`, the
    /// rep of the items of a list, `false` otherwise. A list compares its
    /// items, and the objects of a class need the method of `op` in every
    /// class they may have, or the reflected method in every one of them.
    pub(super) fn orders(&self, item: Rep, op: CmpOp) -> bool {
        let (name, reflected) = order_methods(op).expect("an order");
        match item {
            // A uniform item finds its order by its class when the program
            // runs, and `richcompare` raises `TypeError` without one.
            Rep::Int | Rep::Integer | Rep::Float | Rep::Bool | Rep::Str | Rep::Uniform => true,
            Rep::Object(class) if self.is_fixed_tuple(class) => self
                .field_reps(class)
                .into_iter()
                .all(|item| self.orders(item, op)),
            // The items of a copy of the prelude are uniform values.
            Rep::Object(_)
                if self.any_tuple_or_none(item).is_some() || self.list_or_none(item).is_some() =>
            {
                true
            }
            Rep::Object(class) => {
                let classes = self.descendants(class);
                [name, reflected].iter().any(|name| {
                    classes
                        .iter()
                        .all(|class| self.method_func(*class, name).is_some())
                })
            }
            _ => false,
        }
    }

    /// `left op right` for an order `op` at `node` and at `site`, as
    /// CPython finds it. The reflected method of the right object, as
    /// `__gt__` for `<`, comes first when its class descends from the class
    /// of the left object. Then comes the method of the left object, as
    /// `__lt__` for `<`, and the reflected method of the right object when
    /// the left one has none. The checker proves that one of them has the
    /// method.
    pub(super) fn special_order(
        &self,
        node: &impl Ranged,
        op: CmpOp,
        left: Operand,
        right: Operand,
        site: Site,
    ) -> Result<Expr, Error> {
        let (name, reflected) = order_methods(op).expect("an order");
        let reps = [left.0.rep(), right.0.rep()];
        if reps.iter().any(|rep| matches!(rep, Rep::ObjectOrNone(_))) {
            return Err(unsupported(node, "an order of objects of a union"));
        }
        // The module `list` of the prelude orders two lists by the order of
        // their items.
        if let [Rep::Object(class), Rep::Object(other)] = reps
            && class == other
            && self.list_or_none(reps[0]).is_some()
        {
            // The function of the prelude has the name of the method, as
            // `lt` for `__lt__`.
            let name = name.trim_matches('_');
            return self.prelude_call_at(node, ("list", name), vec![left.0, right.0], site);
        }
        // The module `tuple` of the prelude orders two tuples of the same
        // type of variable length.
        if let [Rep::Object(class), Rep::Object(other)] = reps
            && class == other
            && self.any_tuple_or_none(reps[0]).is_some()
        {
            return self.any_tuple_order(node, op, left.0, right.0, site);
        }
        let has = |rep, name| {
            self.classes_of(rep, || None)
                .into_iter()
                .any(|class| self.method_func(class, name).is_some())
        };
        if reps.iter().any(|rep| self.list_or_none(*rep).is_some())
            && !has(reps[0], name)
            && !has(reps[1], reflected)
        {
            return Err(unsupported(node, "an order of lists of two types"));
        }
        let ((left, _), (right, _)) = (left, right);
        if let Some(set) = self.mixed_sets(reps) {
            return Ok(self.mixed_set_order(name, [left, right], set, site));
        }
        if let Some(func) = self.builtin_method(reps, |class| self.method_func(class, name)) {
            return self.call_operator(node, func, left, right, site);
        }
        let op = Op::Compare(op);
        let operands = [(left, None), (right, None)];
        self.operator_call(node, ("richcompare", op), operands, (Rep::Bool, site))
    }

    /// `left op right` at `node`, for `op` `==` or `!=`, at `site`, as
    /// `equal` of the prelude finds it. Without a method that gives a
    /// value, the objects are equal when they are the same object, or
    /// objects of the same dataclass with equal fields.
    pub(super) fn special_eq(
        &self,
        node: &impl Ranged,
        op: CmpOp,
        left: Operand,
        right: Operand,
        site: Site,
    ) -> Result<Expr, Error> {
        self.operator_call(
            node,
            ("equal", Op::Compare(op)),
            [left, right],
            (Rep::Bool, site),
        )
    }

    /// `left op right` of an arithmetic operator at `node`, or `left op=
    /// right` when `augmented` holds, where an operand is an object. The
    /// function `binary_op` or `inplace_op` of the prelude follows the
    /// protocol of CPython, and its value has the join of the results of
    /// the methods that it may call. Between two builtin values, as two
    /// lists, the method of the left one gives the value.
    pub(super) fn special_arith(
        &self,
        node: &impl Ranged,
        (op, augmented): (ast::Operator, bool),
        left: Expr,
        right: Expr,
    ) -> Result<Expr, Error> {
        if let Some(set) = self.mixed_sets([left.rep(), right.rep()]) {
            return self.mixed_set_arith(node, (op, augmented), [left, right], set);
        }
        let (name, reflected) = arith_methods(op);
        if [left.rep(), right.rep()].iter().any(|rep| {
            !matches!(rep, Rep::Object(_)) && rep.class().is_some() || *rep == Rep::Uniform
        }) {
            return Err(unsupported(node, "an operator on an object of a union"));
        }
        let inplace = augmented.then(|| inplace_method(op));
        let method = |class, name| self.method_func(class, name);
        let lefts = self.classes_of(left.rep(), || None);
        let rights = self.classes_of(right.rep(), || None);
        let assigned = |class| inplace.and_then(|inplace| method(class, inplace));
        // An object of a class of the program with the method of the
        // assignment, as `__iadd__`, reaches the protocol of `left op
        // right` only when the method may give `NotImplemented`. The
        // method of a builtin type gives it for an operand of another type.
        let skips = |class| {
            assigned(class).is_some_and(|func| !self.gives_not_implemented(func))
                && !self.is_builtin(Rep::Object(class))
        };
        let binary = lefts.is_empty() || lefts.iter().any(|class| !skips(*class));
        let own: Vec<FuncId> = (lefts.iter())
            .flat_map(|class| {
                [
                    assigned(*class),
                    method(*class, name).filter(|_| !skips(*class)),
                ]
            })
            .flatten()
            .collect();
        let reflecteds: Vec<FuncId> = (rights.iter())
            .filter(|class| {
                binary && self.reaches_reflected(Op::Arith(op), (left.rep(), &lefts), **class)
            })
            .filter_map(|class| method(*class, reflected))
            .collect();
        let rets = |funcs: &[FuncId]| {
            let rets: Vec<Rep> = funcs.iter().map(|func| self.declared_ret(*func)).collect();
            self.join_all(rets).ok_or_else(|| {
                unsupported(node, "methods of an operator with results of two types")
            })
        };
        let all = [&*own, &*reflecteds].concat();
        if all.is_empty() {
            return Err(unsupported(node, "this operator on an object"));
        }
        let ret = rets(&all)?;
        // The checker gives the operator the result of the method of the
        // left operand, which may give `NotImplemented` and pass to the
        // reflected method of the right operand.
        let not_implemented = all.iter().any(|func| self.gives_not_implemented(*func));
        if not_implemented && !own.is_empty() && rets(&own)? != ret {
            return Err(unsupported(
                node,
                "a reflected method with a result of another type than the method of the left operand",
            ));
        }
        let site = self.site(node.range());
        let reps = [left.rep(), right.rep()];
        if let Some(func) = self.builtin_method(reps, |class| {
            assigned(class).or_else(|| method(class, name))
        }) {
            let call = self.call_operator(node, func, left, right, site)?;
            return Ok(self.coerce(call, ret).expect("the join holds every result"));
        }
        // A method of the program sees the `bool` or the member of an
        // `IntEnum` that the `int` is.
        let (left, right) = (before_integer(left), before_integer(right));
        let function = if augmented { "inplace_op" } else { "binary_op" };
        let operands = [(left, None), (right, None)];
        self.operator_call(node, (function, Op::Arith(op)), operands, (ret, site))
    }

    /// The call at `site` of `function` of the module `operators` of the
    /// prelude for `op` on `operands`, at `node`, whose value has the rep
    /// `ret`.
    pub(super) fn operator_call(
        &self,
        node: &impl Ranged,
        (function, op): (&str, Op),
        operands: [Operand; 2],
        (ret, site): (Rep, Site),
    ) -> Result<Expr, Error> {
        // A type variable of the prelude takes no `None`, which goes as a
        // uniform value.
        let args: Vec<Expr> = operands
            .into_iter()
            .map(|(value, _)| match value.rep() {
                Rep::None => self.uniform(value),
                _ => value,
            })
            .chain([Expr::Int(op.code())])
            .collect();
        let call = self.prelude_call_at(node, ("operators", function), args, site)?;
        Ok(self.as_rep(call, ret))
    }

    /// The method that `method` gives for the class of the left of two
    /// operands of `reps`, and `None` unless both are builtin values, the
    /// method takes the right one, and its result is not `object`. The
    /// method of the left builtin value then gives the value of the
    /// operator. An object of another class, as a view of a `dict` for the
    /// `<` of a `set`, makes the method give `NotImplemented`, and so may a
    /// method whose result is `object`, so the protocol of the prelude has
    /// to go on to the right operand.
    fn builtin_method(
        &self,
        reps: [Rep; 2],
        method: impl Fn(ClassId) -> Option<FuncId>,
    ) -> Option<FuncId> {
        let Rep::Object(class) = reps[0] else {
            return None;
        };
        if !reps.iter().all(|rep| self.is_builtin(*rep)) {
            return None;
        }
        let func = method(class)?;
        let sig = self.funcs.borrow().get(func).clone();
        let param = *sig.params.get(1)?;
        match (param, reps[1]) {
            _ if sig.ret == Rep::Uniform => None,
            (Rep::Object(param), Rep::Object(other)) if !self.descends(other, param) => None,
            _ => Some(func),
        }
    }

    /// Returns `true` if a value of `rep` is a value of a builtin type, as
    /// an `int` or a list, `false` otherwise.
    fn is_builtin(&self, rep: Rep) -> bool {
        match rep {
            Rep::Object(class) => self.prelude_file(class).is_some() || self.is_fixed_tuple(class),
            Rep::Int | Rep::Integer | Rep::Float | Rep::Bool | Rep::Str | Rep::None => true,
            _ => false,
        }
    }

    /// The method of `class` that `side` of `op` calls. `!=` takes the `not` of `__eq__`
    /// in a class without `__ne__`, and the decorator of a dataclass may
    /// write the methods of an order.
    fn operator_method(&self, class: ClassId, (op, side): (Op, Side)) -> Option<OperatorMethod> {
        let (direct, reflected) = op.methods();
        let name = match (op, side) {
            (Op::Compare(cmp @ (CmpOp::Eq | CmpOp::Ne)), Side::Direct | Side::Reflected) => {
                return self.eq_method(class, cmp);
            }
            (_, Side::Direct) => direct,
            (_, Side::Reflected) => reflected,
            (_, Side::Inplace) => op.inplace()?,
        };
        self.method_func(class, name)
            .or_else(|| self.order_method(class, name))
            .map(|func| OperatorMethod {
                func,
                negated: false,
            })
    }

    /// `x.method(y)`, with the method of `side` of `op` of the class of the
    /// object `x`, one of `classes`, as a uniform value, or
    /// `NotImplemented` when the class has no such method. The intrinsics
    /// `special`, `reflected` and `inplace` of the prelude at `node`.
    pub(super) fn special_of(
        &self,
        node: &impl Ranged,
        method: (Op, Side),
        (x, classes): (Expr, Vec<ClassId>),
        (y, others): (Expr, Vec<ClassId>),
    ) -> Result<Expr, Error> {
        let reps = [x.rep(), y.rep()];
        let arms = self.special_arms(node, method, reps, (&classes, &others))?;
        let site = self.site(node.range());
        if arms.is_empty() {
            return Ok(Expr::after(x, Expr::after(y, Expr::NotImplemented)));
        }
        // The method of an object of a known class takes the operand
        // directly, unless the operand needs a test of its class.
        if let [(_, found), ..] = *arms.with
            && matches!(x.rep(), Rep::Object(_))
            && arms.with.len() == classes.len()
            && arms.with.iter().all(|(_, other)| *other == found)
            && !self.tests_operand(found.func, y.rep())
        {
            let y = std::cell::Cell::new(Some(y));
            let other = || y.take().expect("the operand, read once");
            return self.operator_arm(node, (found, arms.fixed), x, &other, site);
        }
        let body = self.special_body(node, reps, arms)?;
        let func = self.operands_func(reps, Rep::Uniform, body);
        Ok(self.operands_call(func, [x, y], Rep::Uniform, site))
    }

    /// The code of a function of two operands of `reps` that gives
    /// [`Self::special_of`] of them, the first one of `classes` and the
    /// second one of `others`.
    pub(super) fn special_code(
        &self,
        node: &impl Ranged,
        method: (Op, Side),
        reps: [Rep; 2],
        (classes, others): (&[ClassId], &[ClassId]),
    ) -> Result<Vec<Stmt>, Error> {
        let arms = self.special_arms(node, method, reps, (classes, others))?;
        self.special_body(node, reps, arms)
    }

    /// The arms of `method` for two operands of `reps`, the first one of
    /// `classes` and the second one of `others`.
    fn special_arms(
        &self,
        node: &impl Ranged,
        method: (Op, Side),
        reps: [Rep; 2],
        (classes, others): (&[ClassId], &[ClassId]),
    ) -> Result<SpecialArms, Error> {
        // The `__eq__` of `Tuple` takes no tuple of a fixed length, which
        // the `==` of two uniform values takes.
        let fixed = matches!(method.0, Op::Compare(CmpOp::Eq | CmpOp::Ne))
            && classes
                .iter()
                .chain(others)
                .any(|class| self.is_fixed_tuple(*class));
        let with = classes
            .iter()
            .filter(|class| {
                method.1 != Side::Reflected
                    || self.reaches_reflected(method.0, (reps[1], others), **class)
            })
            .filter_map(|class| {
                self.operator_method(*class, method)
                    .map(|found| (*class, found))
            })
            .collect();
        let mut builtins = self.builtin_order(method, reps)?;
        builtins.extend(self.sequence_order(node, method, reps, (classes, others))?);
        let tuples = self.tuple_arm(node, method, reps, (classes, others))?;
        Ok(SpecialArms {
            fixed,
            with,
            builtins,
            tuples,
        })
    }

    /// The code of [`Self::special_code`] with `arms`.
    fn special_body(
        &self,
        node: &impl Ranged,
        reps: [Rep; 2],
        arms: SpecialArms,
    ) -> Result<Vec<Stmt>, Error> {
        let SpecialArms {
            fixed,
            with,
            builtins: mut body,
            tuples,
        } = arms;
        body.push(try_switch(
            || operand_param(reps, 0),
            with,
            |found, object| {
                let value = self.operator_arm(
                    node,
                    (found, fixed),
                    object,
                    &|| operand_param(reps, 1),
                    Site::Caller,
                )?;
                Ok(vec![Stmt::Return(Some(value))])
            },
        )?);
        body.push(Stmt::Return(Some(tuples.unwrap_or(Expr::NotImplemented))));
        Ok(body)
    }

    /// The arms of an order `x.method(y)` where `x`, of the first of
    /// `reps`, may be an `int`, a `bool`, a `float` or a `str`, in a
    /// function of two operands. The method of an `int` or a `bool` takes
    /// an `int` or a `bool`, the one of a `float` takes any of the numbers,
    /// and the one of a `str` takes a `str`. Another operand falls through
    /// the arms, to `NotImplemented`. The reflected method of `x`, as
    /// `__gt__` for `<`, gives `x > y`.
    fn builtin_order(&self, (op, side): (Op, Side), reps: [Rep; 2]) -> Result<Vec<Stmt>, Error> {
        let Some(cmp) = order_cmp(op, side) else {
            return Ok(Vec::new());
        };
        let kinds = |rep: Rep| match rep {
            Rep::Uniform => vec![Rep::Integer, Rep::Float, Rep::Str],
            Rep::Int | Rep::Integer | Rep::Bool => vec![Rep::Integer],
            Rep::Float | Rep::Str => vec![rep],
            _ => Vec::new(),
        };
        // An operand of a kind, which a uniform value has after a test of it.
        let operand = |i: usize, kind: Rep| {
            let value = operand_param(reps, i);
            match value.rep() {
                Rep::Uniform => Expr::Narrow {
                    value: Box::new(value),
                    rep: kind,
                },
                _ => value,
            }
        };
        let test = |i: usize, kind: Rep, then: Vec<Stmt>| match reps.get(i) {
            Some(Rep::Uniform) => vec![Stmt::If {
                cond: Expr::IsInstance {
                    value: Box::new(operand_param(reps, i)),
                    rep: Some(kind),
                    check: None,
                },
                then,
                else_: Vec::new(),
            }],
            _ => then,
        };
        let mut arms = Vec::new();
        for kind in kinds(reps[0]) {
            let takes: &[Rep] = match kind {
                Rep::Integer => &[Rep::Integer],
                Rep::Float => &[Rep::Integer, Rep::Float],
                _ => &[Rep::Str],
            };
            let mut then = Vec::new();
            for other in kinds(reps[1])
                .into_iter()
                .filter(|other| takes.contains(other))
            {
                let value = self.primitive_compare(cmp, operand(0, kind), operand(1, other))?;
                let value = self.uniform(value);
                then.extend(test(1, other, vec![Stmt::Return(Some(value))]));
            }
            if !then.is_empty() {
                arms.extend(test(0, kind, then));
            }
        }
        Ok(arms)
    }

    /// The arms of an order `x.method(y)` where `x`, of the first of
    /// `reps`, may be an object of `classes`, and `y` an object of
    /// `others`, in a function of two operands. Two lists compare by their
    /// items, and so do a `set` and a `frozenset` of the same items. Another
    /// pair falls through the arms.
    fn sequence_order(
        &self,
        node: &impl Ranged,
        (op, side): (Op, Side),
        reps: [Rep; 2],
        (classes, others): (&[ClassId], &[ClassId]),
    ) -> Result<Vec<Stmt>, Error> {
        let Some(cmp) = order_cmp(op, side) else {
            return Ok(Vec::new());
        };
        let method = order_methods(cmp).expect("an order").0;
        // The function of the prelude has the name of the method, as `lt`
        // for `__lt__`.
        let name = method.trim_matches('_');
        let exact = |i: usize, class: ClassId| Expr::AsExact {
            value: Box::new(operand_param(reps, i)),
            class,
        };
        let mut arms = Vec::new();
        for &class in classes {
            let mut then = Vec::new();
            if self.is_prelude_class(class, PreludeClass::List) && others.contains(&class) {
                let args = vec![exact(0, class), exact(1, class)];
                let value = self.prelude_call_at(node, ("list", name), args, Site::Caller)?;
                then.push((class, vec![Stmt::Return(Some(self.uniform(value)))]));
            }
            for &other in others {
                if let Some(set) = self.mixed_sets([Rep::Object(class), Rep::Object(other)]) {
                    let operands = [exact(0, class), exact(1, other)];
                    let value = self.mixed_set_order(method, operands, set, Site::Caller);
                    then.push((other, vec![Stmt::Return(Some(self.uniform(value)))]));
                }
            }
            if !then.is_empty() {
                arms.push((class, then));
            }
        }
        if arms.is_empty() {
            return Ok(Vec::new());
        }
        Ok(vec![switch(
            || operand_param(reps, 0),
            arms,
            |then, _| vec![switch(|| operand_param(reps, 1), then, |then, _| then)],
        )])
    }

    /// The value of an order `x.method(y)` that no arm takes, in a function
    /// of two operands of `reps`, the first one of `classes` and the second
    /// one of `others`, and `None` when it is always `NotImplemented`. It is
    /// the order of two tuples.
    fn tuple_arm(
        &self,
        node: &impl Ranged,
        (op, side): (Op, Side),
        reps: [Rep; 2],
        (classes, others): (&[ClassId], &[ClassId]),
    ) -> Result<Option<Expr>, Error> {
        let Some(cmp) = order_cmp(op, side) else {
            return Ok(None);
        };
        let tuples = |classes: &[ClassId]| classes.iter().any(|class| self.is_tuple_like(*class));
        if !(tuples(classes) && tuples(others)) {
            return Ok(None);
        }
        let func = self.uniform_order(node, cmp)?;
        let args = [0, 1].map(|i| self.uniform(operand_param(reps, i)));
        Ok(Some(generated_call(
            func,
            args.into(),
            Rep::Uniform,
            Site::Caller,
        )))
    }

    /// Returns `true` if the protocol of `op` may call the reflected method
    /// of an object of `right` with a left operand of `rep`, one of
    /// `lefts`, `false` otherwise. It calls it first for a subclass, as
    /// `reflected_first` says, or after the method of the left object,
    /// which a builtin type alone gives as `NotImplemented`. A uniform value
    /// may be a value of a builtin type that `lefts` leaves out.
    fn reaches_reflected(&self, op: Op, (rep, lefts): (Rep, &[ClassId]), right: ClassId) -> bool {
        !matches!(rep, Rep::Object(_))
            || lefts.iter().any(|left| {
                self.first(op, *left, right)
                    || (self.operator_method(*left, (op, Side::Direct)))
                        .is_none_or(|method| self.gives_not_implemented(method.func))
                    || self.is_builtin(Rep::Object(*left))
            })
    }

    /// Returns `true` if the method `func` of an operator takes a uniform
    /// operand of `rep` after a test of its class, `false` otherwise. The
    /// method of a builtin type takes a value of its type alone, and gives
    /// `NotImplemented` for any other.
    fn tests_operand(&self, func: FuncId, rep: Rep) -> bool {
        let param = self.funcs.borrow().get(func).params.get(1).copied();
        rep == Rep::Uniform
            && param != Some(Rep::Uniform)
            && self.is_builtin(Rep::Object(self.receiver(func)))
    }

    /// The value of `method` with `object` as `self` and the value of
    /// `other` as the other operand, as a uniform value. The method of a builtin type
    /// gives `NotImplemented` for an operand of another type.
    fn operator_arm(
        &self,
        node: &impl Ranged,
        (method, fixed): (OperatorMethod, bool),
        object: Expr,
        other: &dyn Fn() -> Expr,
        site: Site,
    ) -> Result<Expr, Error> {
        let func = method.func;
        let param = *self
            .funcs
            .borrow()
            .get(func)
            .params
            .get(1)
            .expect("a method of an operator has self and other");
        // The `__ne__` of `object` gives `NotImplemented` when `__eq__`
        // gives it, and the `not` of the result otherwise.
        let finish = |call: Expr| {
            if !method.negated {
                return Ok(self.uniform(call));
            }
            if !self.gives_not_implemented(func) {
                return Ok(self.uniform(Expr::Not(Box::new(call))));
            }
            self.prelude_call_exact_at(
                ("operators", "ne_of"),
                vec![self.uniform(call)],
                Site::Caller,
            )
        };
        let receiver = self.receiver(func);
        let builtin = self.is_builtin(Rep::Object(receiver));
        let value = other();
        if fixed && self.is_prelude_class(receiver, PreludeClass::Tuple) {
            let eq = Expr::compare(self.uniform(object), CmpOp::Eq, self.uniform(value));
            return finish(eq);
        }
        if self.tests_operand(func, value.rep()) {
            let (cond, arg) = match param {
                Rep::Int => (
                    Expr::IsInstance {
                        value: Box::new(other()),
                        rep: Some(Rep::Integer),
                        check: None,
                    },
                    as_int(value),
                ),
                Rep::Object(class) if self.descendants(class) == [class] => (
                    Expr::IsExact {
                        value: Box::new(other()),
                        class,
                    },
                    Expr::AsExact {
                        value: Box::new(value),
                        class,
                    },
                ),
                _ => {
                    return Err(unsupported(
                        node,
                        "an operator with an operand of this type",
                    ));
                }
            };
            let call = self.call_operator(node, func, object, arg, site)?;
            return Ok(Expr::IfElse {
                cond: Box::new(cond),
                then: Box::new(finish(call)?),
                else_: Box::new(Expr::NotImplemented),
            });
        }
        // A uniform operand of a method of the program is `None` when the
        // program takes a union apart before the operator. The prelude
        // compares two values of a type variable, as the items of two
        // lists, and CPython calls the method with the other value whatever
        // its type, so a value of another type stops the program.
        let value = match value.rep() {
            Rep::Uniform
                if !builtin && param != Rep::Uniform && self.holds(Rep::Uniform, param) =>
            {
                Expr::Expect {
                    value: Box::new(value),
                    rep: param,
                    text: "the method takes an operand of another type".to_string(),
                    site,
                }
            }
            _ => value,
        };
        match self.call_operator(node, func, object, value, site) {
            Ok(call) => finish(call),
            Err(_) if builtin => Ok(Expr::NotImplemented),
            Err(error) => Err(error),
        }
    }

    /// Whether the class of `y`, one of `rights`, descends from the class
    /// of `x`, one of `lefts`, and CPython calls its reflected method of
    /// `op` before the method of `x`. An arithmetic operator asks that the
    /// class of `y` has a reflected method other than the one of the class
    /// of `x`, and a comparison that it has one. The intrinsic
    /// `reflected_first` of the prelude.
    pub(super) fn reflected_first(
        &self,
        op: Op,
        (x, lefts): (Expr, Vec<ClassId>),
        (y, rights): (Expr, Vec<ClassId>),
    ) -> Expr {
        let pairs = self.reflected_pairs(op, &lefts, &rights);
        self.class_pairs(x, y, pairs)
    }

    /// The pairs of [`Self::class_pairs`] of [`Self::reflected_first`].
    pub(super) fn reflected_pairs(
        &self,
        op: Op,
        lefts: &[ClassId],
        rights: &[ClassId],
    ) -> Vec<(ClassId, Vec<ClassId>)> {
        let method = |class| self.operator_method(class, (op, Side::Reflected));
        rights
            .iter()
            .copied()
            .filter(|right| method(*right).is_some())
            .map(|right| {
                let ancestors = lefts
                    .iter()
                    .copied()
                    .filter(|left| self.first(op, *left, right))
                    .collect();
                (right, ancestors)
            })
            .filter(|(_, ancestors): &(_, Vec<_>)| !ancestors.is_empty())
            .collect()
    }

    /// Returns `true` if CPython calls the reflected method of `op` of an
    /// object of `right` before the method of an object of `left`, `false`
    /// otherwise. It calls the method of `left` first for two objects of
    /// the same class.
    fn first(&self, op: Op, left: ClassId, right: ClassId) -> bool {
        let method = |class| self.operator_method(class, (op, Side::Reflected));
        left != right
            && match op {
                Op::Arith(_) => self.descends(right, left) && method(right) != method(left),
                // The `__eq__` of a container of the prelude gives
                // `NotImplemented` to an object of a class of the program,
                // and the `__eq__` of a `set` to a view of a `dict`.
                Op::Compare(CmpOp::Eq | CmpOp::Ne) => {
                    self.descends(right, left)
                        || (self.prelude_file(left).is_some() && self.prelude_file(right).is_none())
                        || (self.is_set_view(right) && self.is_any_set(left))
                }
                Op::Compare(_) => self.descends(right, left),
            }
    }

    /// Whether `x`, one of `lefts`, and `y`, one of `rights`, are objects
    /// of the same class. The intrinsic `same_class` of the prelude.
    pub(super) fn same_class(
        &self,
        (x, lefts): (Expr, Vec<ClassId>),
        (y, rights): (Expr, Vec<ClassId>),
    ) -> Expr {
        if let ([left], [right]) = (&*lefts, &*rights)
            && left == right
            && matches!(x.rep(), Rep::Object(_))
            && matches!(y.rep(), Rep::Object(_))
        {
            return Expr::after(x, Expr::after(y, Expr::Bool(true)));
        }
        self.class_pairs(x, y, same_pairs(&lefts, &rights))
    }

    /// Whether the class of `y` is one of `pairs` and the class of `x` is
    /// one that the pair gives with it.
    fn class_pairs(&self, x: Expr, y: Expr, pairs: Vec<(ClassId, Vec<ClassId>)>) -> Expr {
        if pairs.is_empty() {
            return Expr::after(x, Expr::after(y, Expr::Bool(false)));
        }
        let reps = [x.rep(), y.rep()];
        let func = self.operands_func(reps, Rep::Bool, class_pairs_body(reps, pairs));
        self.operands_call(func, [x, y], Rep::Bool, Site::Never)
    }

    /// `left op= right` of an augmented assignment `node`, the value that
    /// goes to the target, a value of the type of the target. An operand of
    /// a union takes each type apart.
    pub(super) fn augmented(
        &self,
        node: &impl Ranged,
        op: ast::Operator,
        (left, left_node): (Expr, &ast::Expr),
        (right, right_node): (Expr, &ast::Expr),
    ) -> Result<Expr, Error> {
        let range = node.range();
        let plain = |left, right| {
            let operands = [(left, left_node), (right, right_node)];
            self.split_arith(left_node, op, operands, &|[left, right]| {
                self.augmented_pair(range, op, (left, left_node), (right, right_node))
            })
        };
        let value = match bit_op(op) {
            Some(op)
                if self.may_be_int_flag(&left, left_node)
                    || self.may_be_int_flag(&right, right_node) =>
            {
                self.int_flag_binary(node, op, (left, left_node), (right, right_node), &plain)
            }
            _ => plain(left, right),
        };
        self.at_node(node, value)
    }

    /// [`Self::augmented`] for operands that are no values of a union.
    fn augmented_pair(
        &self,
        node: TextRange,
        op: ast::Operator,
        (left, left_node): (Expr, &ast::Expr),
        (right, right_node): (Expr, &ast::Expr),
    ) -> Result<Expr, Error> {
        if op == ast::Operator::Add
            && self.list_only(left.rep()).is_some()
            && self.list_only(right.rep()).is_none()
            && (self.protocol_value(&right, right_node))
                .is_none_or(|protocol| self.declares(&protocol, "__iter__"))
        {
            return self.list_iadd(&node, (left, left_node), (right, right_node));
        }
        // The method of the assignment of the type of the value, as
        // `__iadd__`, may give a value of another type than the method of
        // the protocol, which the checker sees, and the target takes it.
        if self.has_protocol_operand([(&left, left_node), (&right, right_node)]) {
            let operands = [(left, left_node), (right, right_node)];
            let nodes = (left_node.clone(), right_node.clone());
            let ret = Rep::Uniform;
            return self.protocol_arith(&node, (op, true), operands, ret, move |this, l, r| {
                this.augmented_pair(node, op, (l, &nodes.0), (r, &nodes.1))
            });
        }
        // A `set` takes no view of a `dict` in `|=` and its siblings, and
        // the target gets the new `set` of `left op right`.
        if self.is_view_operator(op, [left.rep(), right.rep()]) {
            let class = self.prelude_class_of_node(left_node);
            return self.view_operator(&node, op, class, (left, left_node), (right, right_node));
        }
        self.binary(&node, (op, true), (left, left_node), (right, right_node))
    }

    /// `len(operand)` of `call`, an object, which calls `__len__` of its
    /// class. A negative result raises `ValueError`.
    pub(super) fn special_len(&self, call: &ast::ExprCall, operand: Expr) -> Result<Expr, Error> {
        // The checker takes such a `len` in a file of the library alone.
        let class = operand.rep().class();
        if class.is_some_and(|class| self.method(class, "__len__").is_none()) {
            let object = self.uniform(operand);
            return self.prelude_call(call, ("values", "no_len"), vec![object]);
        }
        // The method of a `range` tests the length itself.
        if let Some(class) =
            class.filter(|class| self.is_prelude_class(*class, PreludeClass::Range))
        {
            let func = (self.method_func(class, "__len__")).expect("a range has __len__");
            let len = self.call_own(func, operand, Vec::new(), self.site(call.range()));
            return Ok(self.as_integer(len));
        }
        let len = self.call_special(call, "__len__", vec![operand], (&[0], &[]))?;
        self.checked_len(len, self.site(call.range()))
    }

    /// `len`, the result of a method `__len__`, as the `int` that `len`
    /// gives. One that is negative or outside `Py_ssize_t` raises at `site`.
    pub(super) fn checked_len(&self, len: Expr, site: Site) -> Result<Expr, Error> {
        if len.rep() == Rep::Int {
            return self.prelude_call_exact_at(("int", "length"), vec![len], site);
        }
        let len = self.uniform(len);
        let len = self.prelude_call_exact_at(("int", "length_of"), vec![len], site)?;
        Ok(self.as_rep(len, self.int_rep()))
    }

    /// The truth of `value`, a value of `shape`, at `node`, as a `bool`. An
    /// object of a class with `__bool__` or `__len__` calls it, and `None`
    /// is false.
    pub(super) fn truth_of_shape(
        &self,
        value: Expr,
        node: &impl Ranged,
        shape: impl FnOnce() -> Option<Shape>,
    ) -> Result<Expr, Error> {
        let rep = value.rep();
        if rep == Rep::Uniform {
            return self.uniform_truth(node, value, shape());
        }
        let Some(class) = rep.class() else {
            return plain_truth(value, node);
        };
        let classes = self.descendants(class);
        if !classes.iter().any(|class| self.has_truth(*class)) {
            return plain_truth(value, node);
        }
        let func = self.class_truth(class);
        let site = self.site(node.range());
        if let Rep::Object(_) = rep {
            return Ok(generated_call(func, vec![value], Rep::Bool, site));
        }
        let object = Expr::Narrow {
            value: Box::new(param(0, rep)),
            rep: Rep::Object(class),
        };
        let body = vec![
            Stmt::If {
                cond: Expr::IsNone(Box::new(param(0, rep))),
                then: vec![Stmt::Return(Some(Expr::Bool(false)))],
                else_: Vec::new(),
            },
            Stmt::Return(Some(generated_call(func, vec![object], Rep::Bool, site))),
        ];
        let func = self.generated(vec![rep], Rep::Bool, body);
        Ok(generated_call(func, vec![value], Rep::Bool, site))
    }

    /// [`Self::truth_of_shape`] of `value`, a value of a union, where the
    /// values that are no object take the truth of their type.
    fn uniform_truth(
        &self,
        node: &impl Ranged,
        value: Expr,
        shape: Option<Shape>,
    ) -> Result<Expr, Error> {
        let classes =
            move |this: &Self| this.uniform_classes(shape.clone(), |class| this.has_truth(class));
        let found = self.reading_classes(|| classes(self));
        if let ([], false) = (&*found.0, found.1) {
            return plain_truth(value, node);
        }
        let site = self.site(node.range());
        self.late_call(
            node,
            (vec![value], Rep::Bool, site),
            found,
            classes,
            move |this, classes| this.uniform_truth_body(classes, site),
        )
    }

    /// The code of a function that gives the truth of a uniform value, which
    /// calls the method of an object of each class of `classes`. A method
    /// raises at `site`.
    fn uniform_truth_body(&self, classes: Vec<ClassId>, site: Site) -> Result<Vec<Stmt>, Error> {
        let uniform = || param(0, Rep::Uniform);
        let arms = (classes.into_iter())
            .map(|class| Ok((class, self.exact_truth(class)?)))
            .collect::<Result<Vec<_>, Error>>()?;
        Ok(vec![
            switch(uniform, arms, |func, object| {
                let object = widen(object, self.self_rep(func));
                vec![Stmt::Return(Some(generated_call(
                    func,
                    vec![object],
                    Rep::Bool,
                    site,
                )))]
            }),
            Stmt::Return(Some(Expr::Truth(Box::new(uniform())))),
        ])
    }

    /// Returns `true` if an object of `class` may be false, `false`
    /// otherwise. An object of a class with `__bool__` or `__len__` may be
    /// false, and so are the empty tuple and a member of a `Flag` with the
    /// value 0.
    fn has_truth(&self, class: ClassId) -> bool {
        self.truth_method(class).is_some()
            || self.is_empty_tuple(class)
            || self.classes.borrow().get(class).flag().is_some()
    }

    /// The method that gives the truth of an object of `class`, `__bool__`
    /// or else `__len__`, with its name, and `None` when the class has
    /// neither.
    fn truth_method(&self, class: ClassId) -> Option<(&'static str, FuncId)> {
        ["__bool__", "__len__"].into_iter().find_map(|name| {
            let func = self.method_func(class, name)?;
            Some((name, func))
        })
    }

    /// The function that gives the truth of an object of exactly `class`.
    /// It calls `__bool__`, or else `__len__`, which gives `False` for 0
    /// and raises `ValueError` when negative. An object of a class with
    /// neither is true, and the empty tuple is false. Each class whose
    /// truth comes from the same `__len__`, or from neither method in the
    /// same hierarchy, shares the function.
    pub(super) fn exact_truth(&self, class: ClassId) -> Result<FuncId, Error> {
        let method = self.truth_method(class);
        let owner = match method {
            Some(("__bool__", func)) => return Ok(func),
            Some((_, func)) => self.receiver(func),
            None => self.classes.borrow().root(class),
        };
        if let Some(func) = self.classes.borrow().get(owner).funcs.truth {
            return Ok(func);
        }
        let object = param(0, Rep::Object(owner));
        let truth = match method {
            Some((_, func)) => {
                let ret = self.funcs.borrow().get(func).ret;
                let len = self.uniform(generated_call(func, vec![object], ret, Site::Caller));
                self.prelude_call_exact_at(("int", "length_truth"), vec![len], Site::Caller)?
            }
            // A member of an `IntEnum` or of a `Flag` has the truth of its
            // value.
            None if self.classes.borrow().int_member == Some(owner)
                || self.classes.borrow().get(owner).flag().is_some() =>
            {
                Expr::compare(self.own_field(owner, VALUE), CmpOp::Ne, Expr::Int(0))
            }
            None => Expr::Bool(!self.is_empty_tuple(owner)),
        };
        let func = self.generated(
            vec![Rep::Object(owner)],
            Rep::Bool,
            vec![Stmt::Return(Some(truth))],
        );
        self.classes.borrow_mut().get_mut(owner).funcs.truth = Some(func);
        Ok(func)
    }

    /// The call of `func`, a method that gives an `int`, with `args`, as an
    /// `int`.
    pub(super) fn int_call(&self, func: FuncId, args: Vec<Expr>) -> Expr {
        let ret = self.funcs.borrow().get(func).ret;
        as_int(generated_call(func, args, ret, Site::Caller))
    }

    /// The call at `node` of the method `name` of the class of an object,
    /// with `args` in the order that they run. `params` has the parameter
    /// of each argument, and the object goes to the parameter 0, `self`.
    /// `ints` says what [`Self::int_arg`] takes of each argument, and an
    /// argument without an entry takes `false`. Each parameter without an
    /// argument takes its default.
    pub(super) fn call_special(
        &self,
        node: &impl Ranged,
        name: &str,
        args: Vec<Expr>,
        params: (&[usize], &[bool]),
    ) -> Result<Expr, Error> {
        let site = self.site(node.range());
        self.call_special_at(node, name, args, params, site)
    }

    /// [`Self::call_special`] with the site `site` in place of the site of
    /// `node`.
    fn call_special_at(
        &self,
        node: &impl Ranged,
        name: &str,
        args: Vec<Expr>,
        (params, ints): (&[usize], &[bool]),
        site: Site,
    ) -> Result<Expr, Error> {
        let object = params
            .iter()
            .position(|param| *param == 0)
            .and_then(|at| args.get(at))
            .expect("the object among the arguments");
        let Rep::Object(class) = object.rep() else {
            return Err(unsupported(node, "an operation on an object of a union"));
        };
        let method = self
            .method(class, name)
            .ok_or_else(|| unsupported(node, "this operation on an object"))?;
        let func = self.method_slot(class, method);
        let sig = self.funcs.borrow().get(func).clone();
        let arity = || unsupported(node, &format!("a call of {name} with these arguments"));
        if params.iter().any(|param| *param >= sig.params.len()) {
            return Err(arity());
        }
        let mut args = (args.into_iter().zip(params).enumerate())
            .map(|(i, (arg, param))| {
                let rep = *sig
                    .params
                    .get(*param)
                    .expect("a parameter of each argument");
                let int_only = ints.get(i).copied().unwrap_or(false);
                self.int_arg(arg, (rep, rep == Rep::Int), int_only, node)
                    .ok_or_else(|| unsupported(node, "an argument of this type"))
            })
            .collect::<Result<Vec<_>, Error>>()?;
        // The `def` gives each default its value, and the call comes after
        // the `def`.
        let mut params = params.to_vec();
        for (param, (rep, fill)) in sig.params.iter().zip(&sig.fills).enumerate() {
            if !params.contains(&param) {
                let value = fill.load(*rep).ok_or_else(arity)?;
                params.push(param);
                args.push(value);
            }
        }
        let mut order = vec![0; params.len()];
        for (arg, param) in params.iter().enumerate() {
            *order
                .get_mut(*param)
                .expect("an argument of each parameter") =
                u32::try_from(arg).expect("fewer than 2^32 arguments");
        }
        let in_order = params.iter().enumerate().all(|(arg, param)| arg == *param);
        Ok(Expr::Call {
            func,
            args,
            order: (!in_order).then_some(order),
            rep: sig.ret,
            site,
            check: None,
        })
    }

    /// `x in container` at `node`, where `container` is an object, which
    /// calls `__contains__` of its class with the site `site`. `x` runs
    /// first.
    pub(super) fn special_contains(
        &self,
        node: &impl Ranged,
        x: Expr,
        container: Expr,
        site: Site,
    ) -> Result<Expr, Error> {
        let args = vec![x, container];
        self.call_special_at(node, "__contains__", args, (&[1, 0], &[]), site)
    }

    /// Returns `true` if the method `name` of `class` may give
    /// `NotImplemented`, `false` otherwise. That holds for a method of an
    /// operator or of a comparison when a class of the hierarchy of `class`
    /// has a method of the name with `return NotImplemented`, so the
    /// methods of the name keep one result, which holds the singleton.
    pub(super) fn may_not_implement(&self, class: ClassId, name: &str) -> bool {
        let operator = matches!(
            special_form(name),
            Some(SpecialForm::Arith | SpecialForm::Equality | SpecialForm::Order)
        );
        if !operator {
            return false;
        }
        let classes = self.classes.borrow();
        classes
            .descendants(classes.root(class))
            .into_iter()
            .any(|class| {
                (classes.get(class).methods.iter()).any(|method| {
                    method.def.name.as_str() == name && returns_not_implemented(method.def)
                })
            })
    }

    /// The rep of the result of `func`, a method of an operator, as its
    /// declaration gives it. A method that may give `NotImplemented` gives
    /// a uniform value, and the operator never gives the singleton.
    pub(super) fn declared_ret(&self, func: FuncId) -> Rep {
        let funcs = self.funcs.borrow();
        let sig = funcs.get(func);
        sig.declared.unwrap_or(sig.ret)
    }

    /// Returns `true` if `func`, a method of an operator, may give
    /// `NotImplemented`, `false` otherwise.
    pub(super) fn gives_not_implemented(&self, func: FuncId) -> bool {
        self.funcs.borrow().get(func).declared.is_some()
    }

    /// The unary operator or the call of `abs` at `node` on `operand`, an
    /// object, which calls the method `name` of its class.
    pub(super) fn special_unary(
        &self,
        node: &impl Ranged,
        name: &str,
        operand: Expr,
    ) -> Result<Expr, Error> {
        self.call_special(node, name, vec![operand], (&[0], &[]))
    }

    /// [`Self::special_unary`] with the site `site` in place of the site
    /// of `node`, for a builtin that calls the method for the code around
    /// it, as `list` calls `__iter__`.
    pub(super) fn special_unary_at(
        &self,
        node: &impl Ranged,
        name: &str,
        operand: Expr,
        site: Site,
    ) -> Result<Expr, Error> {
        self.call_special_at(node, name, vec![operand], (&[0], &[]), site)
    }

    /// The call of `func`, the method of an operator at `node`, with
    /// `object` as `self` and `other` as the other operand.
    fn call_operator(
        &self,
        node: &impl Ranged,
        func: FuncId,
        object: Expr,
        other: Expr,
        site: Site,
    ) -> Result<Expr, Error> {
        let sig = self.funcs.borrow().get(func).clone();
        let (Some(receiver), Some(param)) = (sig.params.first(), sig.params.get(1)) else {
            unreachable!("a method of an operator has self and other");
        };
        // A list and a tuple take the count of a repetition as an `int`,
        // which a `bool` gives as 0 or 1. A method of the program sees the
        // `bool` itself.
        let other = match (other.rep(), *param) {
            (Rep::Bool, Rep::Int) if self.is_builtin(object.rep()) => {
                Expr::BoolAsInt(Box::new(other))
            }
            (Rep::Integer, Rep::Int) => as_int(other),
            _ => other,
        };
        let other = self
            .coerce(other, *param)
            .ok_or_else(|| unsupported(node, "an operator with an operand of this type"))?;
        Ok(generated_call(
            func,
            vec![widen(object, *receiver), other],
            sig.ret,
            site,
        ))
    }

    /// A generated function of two operands of `reps`, with `body`.
    fn operands_func(&self, reps: [Rep; 2], ret: Rep, body: Vec<Stmt>) -> FuncId {
        self.generated(reps.map(arg_rep).to_vec(), ret, body)
    }

    /// The call at `site` of `func`, from [`Self::operands_func`], with
    /// `left` and `right`.
    fn operands_call(&self, func: FuncId, [left, right]: [Expr; 2], ret: Rep, site: Site) -> Expr {
        let args = vec![self.as_arg(left), self.as_arg(right)];
        generated_call(func, args, ret, site)
    }

    /// `left == right` of two values that are not objects of a class with
    /// `__eq__`. Two objects are equal when they are the same object, or
    /// objects of the same dataclass with equal fields.
    fn object_eq(&self, left: Operand, right: Operand, site: Site) -> Result<Expr, Error> {
        let theirs = self.dataclasses_in(right.0.rep(), || right.1.clone());
        let mut shared = self.dataclasses_in(left.0.rep(), || left.1.clone());
        shared.retain(|class| theirs.contains(class));
        self.equal_values(left.0, right.0, shared, site)
    }

    /// `x op y` for `op` `==` or `!=` without a method that gives a value,
    /// where `x` is one of the classes of `lefts` and `y` one of `rights`.
    /// The intrinsic `object_eq` of the prelude.
    pub(super) fn object_eq_of(
        &self,
        op: Op,
        (x, lefts): (Expr, Vec<ClassId>),
        (y, rights): (Expr, Vec<ClassId>),
    ) -> Result<Expr, Error> {
        let dataclasses = |value: &Expr, classes: Vec<ClassId>| match value.rep() {
            Rep::Uniform => classes
                .into_iter()
                .filter(|class| self.eq_owner(*class).is_some())
                .collect(),
            rep => self.dataclasses_in(rep, || None),
        };
        let theirs = dataclasses(&y, rights);
        let mut shared = dataclasses(&x, lefts);
        shared.retain(|class| theirs.contains(class));
        let eq = self.equal_values(x, y, shared, Site::Caller)?;
        Ok(match op {
            Op::Compare(CmpOp::Ne) => Expr::Not(Box::new(eq)),
            _ => eq,
        })
    }

    /// Whether `left` and `right` are equal without a method `__eq__`, as
    /// two objects of a dataclass of `shared`, as the same object or as
    /// equal builtin values.
    fn equal_values(
        &self,
        left: Expr,
        right: Expr,
        shared: Vec<ClassId>,
        site: Site,
    ) -> Result<Expr, Error> {
        if !shared.is_empty() {
            return self.dataclass_eq(left, right, shared, site);
        }
        // A list and a tuple of a fixed length compare as uniform values.
        let rep = self.join(left.rep(), right.rep()).unwrap_or(Rep::Uniform);
        let coerce = |value| self.coerce(value, rep).expect("the join holds both values");
        Ok(Expr::compare(coerce(left), CmpOp::Eq, coerce(right)))
    }
}

/// The method of a class that gives the value of an operator.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct OperatorMethod {
    pub func: FuncId,
    /// `true` if the value of the operator is the `not` of the result of
    /// the method, as `!=` takes it from `__eq__`.
    pub negated: bool,
}

/// The ways in which the method of an operator gives a value for two
/// operands, in the order in which the code tries them.
struct SpecialArms {
    /// The arms for two values of builtin types, as `builtin_order` and
    /// `sequence_order` give them.
    builtins: Vec<Stmt>,
    /// The method of each class that has one, as `operator_method` finds it.
    with: Vec<(ClassId, OperatorMethod)>,
    /// `true` if a tuple of a fixed length takes the place of a `Tuple` in
    /// the methods of `with`.
    fixed: bool,
    /// The value for the operands that no arm takes, as `tuple_arm` gives
    /// it, and `None` for `NotImplemented`.
    tuples: Option<Expr>,
}

impl SpecialArms {
    /// Returns `true` if every pair of operands gives `NotImplemented`,
    /// `false` otherwise.
    fn is_empty(&self) -> bool {
        self.with.is_empty() && self.builtins.is_empty() && self.tuples.is_none()
    }
}

/// The method that `op` calls on the left object and the reflected one
/// that it calls on the right object, and `None` when `op` is no order.
pub(super) fn order_methods(op: CmpOp) -> Option<(&'static str, &'static str)> {
    match op {
        CmpOp::Lt => Some(("__lt__", "__gt__")),
        CmpOp::Le => Some(("__le__", "__ge__")),
        CmpOp::Gt => Some(("__gt__", "__lt__")),
        CmpOp::Ge => Some(("__ge__", "__le__")),
        CmpOp::Eq | CmpOp::Ne => None,
    }
}

/// Returns `true` if `def` has a `return NotImplemented`, `false`
/// otherwise.
fn returns_not_implemented(def: &ast::StmtFunctionDef) -> bool {
    return_values(def).into_iter().any(is_not_implemented)
}

/// Returns `true` if `expr` is the name `NotImplemented`, `false`
/// otherwise.
pub(super) fn is_not_implemented(expr: &ast::Expr) -> bool {
    matches!(expr, ast::Expr::Name(name) if name.id.as_str() == "NotImplemented")
}

/// The parameter `i`, 0 or 1, of a function of two operands of `reps`,
/// from [`Lowering::operands_func`]. An operand of `None` is the `None`
/// itself.
fn operand_param(reps: [Rep; 2], i: usize) -> Expr {
    match if i == 0 { reps[0] } else { reps[1] } {
        Rep::None => Expr::None,
        rep => param(i, rep),
    }
}

/// `value`, an `int` that may be a uniform value, as an `int` that fits in
/// 31 bits. A `bool` gives 0 or 1, and another `int` stops the program.
pub(super) fn as_int(value: Expr) -> Expr {
    match value.rep() {
        Rep::Uniform | Rep::Integer => Expr::Narrow {
            value: Box::new(value),
            rep: Rep::Int,
        },
        _ => value,
    }
}

/// The pairs of [`Lowering::class_pairs`] of [`Lowering::same_class`], each
/// class of both `lefts` and `rights` with itself.
pub(super) fn same_pairs(lefts: &[ClassId], rights: &[ClassId]) -> Vec<(ClassId, Vec<ClassId>)> {
    (lefts.iter())
        .filter(|left| rights.contains(left))
        .map(|class| (*class, vec![*class]))
        .collect()
}

/// The code of a function of two operands of `reps` that gives whether the
/// class of the second one is one of `pairs` and the class of the first
/// one is one that the pair gives with it. A switch on the second operand
/// holds a switch on the first one.
pub(super) fn class_pairs_body(reps: [Rep; 2], pairs: Vec<(ClassId, Vec<ClassId>)>) -> Vec<Stmt> {
    vec![
        switch(
            || operand_param(reps, 1),
            pairs,
            |lefts, _| {
                let lefts = lefts.into_iter().map(|left| (left, ()));
                vec![switch(
                    || operand_param(reps, 0),
                    lefts,
                    |(), _| vec![Stmt::Return(Some(Expr::Bool(true)))],
                )]
            },
        ),
        Stmt::Return(Some(Expr::Bool(false))),
    ]
}

/// The order that a method of `side` for `op` compares, with the operands
/// in their own order, and `None` for an operator that is not an order.
fn order_cmp(op: Op, side: Side) -> Option<CmpOp> {
    let Op::Compare(cmp) = op else {
        return None;
    };
    match (cmp, side) {
        (CmpOp::Eq | CmpOp::Ne, _) | (_, Side::Inplace) => None,
        (cmp, Side::Direct) => Some(cmp),
        (CmpOp::Lt, Side::Reflected) => Some(CmpOp::Gt),
        (CmpOp::Le, Side::Reflected) => Some(CmpOp::Ge),
        (CmpOp::Gt, Side::Reflected) => Some(CmpOp::Lt),
        (CmpOp::Ge, Side::Reflected) => Some(CmpOp::Le),
    }
}
