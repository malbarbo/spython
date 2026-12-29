//! The operators: the arithmetic, the comparisons and `in`, with the special method
//! that each one calls.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;
use ty_python_semantic::HasType;

use super::build::{read, read_held, widen};
use super::intrinsics::{machine_binary, machine_compare};
use super::number::{before_integer, number_as_integer};
use super::prelude_class::PreludeClass;
use super::shapes::{Shape, expr_shape};
use super::special::order_methods;
use super::structural::{Kind, Method};
use super::{Lowering, unsupported};
use crate::Error;
use crate::ir::{
    ArithOp, BitOp, CmpOp, DivOp, Expr, FloatOp, IntegerOp, LogicOp, Place, Rep, Site, Stmt,
};

/// An operator, which a function of the prelude takes as a parameter of the
/// type `Op`. Each copy of the function has one operator, and the
/// parameter holds its code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Op {
    Arith(ast::Operator),
    Compare(CmpOp),
}

/// The method of an operator that an intrinsic of the prelude calls, the
/// method of the object on the left, as `__add__`, the reflected one of
/// the object on the right, as `__radd__`, or the one of an augmented
/// assignment, as `__iadd__`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Side {
    Direct,
    Reflected,
    Inplace,
}

/// The arithmetic operators of [`Op`], in the order of their codes.
pub(super) const ARITH: [ast::Operator; 13] = [
    ast::Operator::Add,
    ast::Operator::Sub,
    ast::Operator::Mult,
    ast::Operator::MatMult,
    ast::Operator::Div,
    ast::Operator::FloorDiv,
    ast::Operator::Mod,
    ast::Operator::Pow,
    ast::Operator::LShift,
    ast::Operator::RShift,
    ast::Operator::BitOr,
    ast::Operator::BitAnd,
    ast::Operator::BitXor,
];

/// The comparisons of [`Op`], in the order of their codes after the
/// arithmetic operators.
pub(super) const COMPARE: [CmpOp; 6] = [
    CmpOp::Eq,
    CmpOp::Ne,
    CmpOp::Lt,
    CmpOp::Le,
    CmpOp::Gt,
    CmpOp::Ge,
];

impl Op {
    /// The method that `self` calls on the left object, and the reflected
    /// one that it calls on the right object.
    pub(super) fn methods(self) -> (&'static str, &'static str) {
        let methods = match self {
            Op::Arith(op) => Some(arith_methods(op)),
            Op::Compare(CmpOp::Eq) => Some(("__eq__", "__eq__")),
            Op::Compare(CmpOp::Ne) => Some(("__ne__", "__ne__")),
            Op::Compare(op) => order_methods(op),
        };
        methods.expect("an operator of the prelude")
    }

    /// The method of the augmented assignment of `self`, as `__iadd__` for
    /// `+`, and `None` for a comparison.
    pub(super) fn inplace(self) -> Option<&'static str> {
        match self {
            Op::Arith(op) => Some(inplace_method(op)),
            Op::Compare(_) => None,
        }
    }

    /// Returns `true` if `name` is a method that `self` calls, `false`
    /// otherwise: the direct one, the reflected one, or the one of the
    /// augmented assignment.
    pub(super) fn has_method(self, name: &str) -> bool {
        let (direct, reflected) = self.methods();
        direct == name || reflected == name || self.inplace() == Some(name)
    }

    /// The symbol of the augmented assignment of `self` in the message of
    /// its `TypeError`.
    pub(super) fn inplace_symbol(self) -> Option<String> {
        match self {
            Op::Arith(op) => Some(operator_symbol(op, true)),
            Op::Compare(_) => None,
        }
    }

    /// The symbol of `self` in the message of its `TypeError`.
    pub(super) fn symbol(self) -> String {
        let symbol = match self {
            Op::Arith(op) => return operator_symbol(op, false),
            Op::Compare(CmpOp::Eq) => "==",
            Op::Compare(CmpOp::Ne) => "!=",
            Op::Compare(CmpOp::Lt) => "<",
            Op::Compare(CmpOp::Le) => "<=",
            Op::Compare(CmpOp::Gt) => ">",
            Op::Compare(CmpOp::Ge) => ">=",
        };
        symbol.to_owned()
    }

    /// The value of a parameter of the type `Op` that holds `self`.
    pub(super) fn code(self) -> i32 {
        let at = match self {
            Op::Arith(op) => ARITH.iter().position(|of| *of == op),
            Op::Compare(op) => COMPARE
                .iter()
                .position(|of| *of == op)
                .map(|at| at + ARITH.len()),
        };
        i32::try_from(at.expect("an operator of the prelude")).expect("a small code")
    }

    /// The operator whose code is `code`, and `None` for no operator.
    fn of_code(code: i32) -> Option<Op> {
        let at = usize::try_from(code).ok()?;
        match at.checked_sub(ARITH.len()) {
            None => ARITH.get(at).copied().map(Op::Arith),
            Some(at) => COMPARE.get(at).copied().map(Op::Compare),
        }
    }

    /// The operator whose code `value` holds, and `None` for any other
    /// value.
    pub(super) fn of_expr(value: Option<&Expr>) -> Option<Op> {
        match value {
            Some(Expr::Int(code)) => Op::of_code(*code),
            _ => None,
        }
    }
}

impl<'a> Lowering<'a, '_> {
    /// `left + right` of `expr`, two lists of two types, as a new list of
    /// the type that the checker gives `expr`, as `list[int | bool]` for a
    /// `list[int]` and a `list[bool]`.
    fn mixed_concat(
        &self,
        expr: &(impl HasType + Ranged),
        left: Expr,
        right: Expr,
    ) -> Result<Expr, Error> {
        let rep = self.rep_of(expr_shape(self.model(), expr));
        let Some(class) = rep.and_then(|rep| self.list_or_none(rep)) else {
            return Err(self.unsupported_type(expr, "a list of this type"));
        };
        let mut stmts = Vec::new();
        let empty = self.list_of_items(class, &[], self.site(expr.range()))?;
        let zs = self.hold(&mut stmts, empty);
        let fill = self.prelude_call(expr, ("list", "concat_into"), vec![read(zs), left, right])?;
        stmts.push(Stmt::Expr(fill));
        Ok(Expr::Block {
            stmts,
            value: Box::new(read(zs)),
        })
    }

    /// `left op right` of `node`, a binary operator or a call of `pow`, each
    /// operand lowered beside its node. An operand of a union takes each type
    /// apart.
    pub(super) fn binary_op<N: HasType + Ranged + Clone + 'a>(
        &self,
        node: &N,
        op: ast::Operator,
        (left, left_node): (Expr, &ast::Expr),
        (right, right_node): (Expr, &ast::Expr),
    ) -> Result<Expr, Error> {
        // The `%` of a `str` takes a union of arguments itself.
        if op == ast::Operator::Mod && left.rep() == Rep::Str {
            return self.binary_pair(node, op, (left, left_node), (right, right_node));
        }
        let plain = |left, right| {
            let operands = [(left, left_node), (right, right_node)];
            self.split_arith(node, op, operands, &|[left, right]| {
                self.binary_pair(node, op, (left, left_node), (right, right_node))
            })
        };
        if let Some(op) = bit_op(op)
            && (self.may_be_int_flag(&left, left_node) || self.may_be_int_flag(&right, right_node))
        {
            return self.int_flag_binary(node, op, (left, left_node), (right, right_node), &plain);
        }
        plain(left, right)
    }

    /// The value that `arm` gives for the operands of the arithmetic operator
    /// `op` of `node`, each of one type. A `bool` of the program is an `int`
    /// to each operator, where the code of `&`, `|` and `^` for two `int`s
    /// tests for two `bool`s. The one of the prelude does not.
    pub(super) fn split_arith(
        &self,
        node: &(impl HasType + Ranged),
        op: ast::Operator,
        operands: [(Expr, &ast::Expr); 2],
        arm: &dyn Fn([Expr; 2]) -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        match bit_op(op) {
            Some(_) if self.in_prelude() => self.split_operands(node, operands, arm),
            _ => self.split_numbers(node, operands, arm),
        }
    }

    /// [`Self::binary_op`] for operands that are no values of a union.
    fn binary_pair<N: HasType + Ranged + Clone + 'a>(
        &self,
        node: &N,
        op: ast::Operator,
        (left, left_node): (Expr, &ast::Expr),
        (right, right_node): (Expr, &ast::Expr),
    ) -> Result<Expr, Error> {
        if self.has_protocol_operand([(&left, left_node), (&right, right_node)]) {
            let ret = self.result_rep(node)?;
            let operands = [(left, left_node), (right, right_node)];
            let (owned, nodes) = (node.clone(), (left_node.clone(), right_node.clone()));
            return self.protocol_arith(node, (op, false), operands, ret, move |this, l, r| {
                this.binary_pair(&owned, op, (l, &nodes.0), (r, &nodes.1))
            });
        }
        if let (ast::Operator::Add, Some(xs), Some(ys)) = (
            op,
            self.list_or_none(left.rep()),
            self.list_or_none(right.rep()),
        ) && xs != ys
        {
            return self.mixed_concat(node, left, right);
        }
        if self.is_view_operator(op, [left.rep(), right.rep()]) {
            let class = self.prelude_class_of_node(node);
            return self.view_operator(node, op, class, (left, left_node), (right, right_node));
        }
        self.binary(node, (op, false), (left, left_node), (right, right_node))
    }

    /// `is`, `in`, or a chain of comparisons, where every operand is a `str`, or every
    /// operand is a number. When one operand is a `float`, every operand
    /// becomes a `float`, which is exact for an `int`.
    pub(super) fn compare(&self, c: &ast::ExprCompare) -> Result<Expr, Error> {
        // CPython compares a view of the keys or of the items of a `dict` as
        // a `set`, which the compiler does for the view of a `dict` alone. A
        // `KeysView` or an `ItemsView` may be the view of a mapping of the
        // program.
        let structural_view = |node: &ast::Expr| {
            let structure = self.structure(node).map(|structure| structure.kind);
            matches!(structure, Some(Kind::KeysView | Kind::ItemsView))
        };
        let compares = |op: &ast::CmpOp| {
            !matches!(
                op,
                ast::CmpOp::In | ast::CmpOp::NotIn | ast::CmpOp::Is | ast::CmpOp::IsNot
            )
        };
        if !self.in_prelude()
            && c.ops
                .iter()
                .zip(c.operands.windows(2))
                .any(|(op, pair)| compares(op) && pair.iter().any(structural_view))
        {
            return Err(unsupported(c, "a comparison of a view of a mapping"));
        }
        if let ([op], [left, right]) = (&*c.ops, &*c.operands) {
            match op {
                ast::CmpOp::Is => return self.is_compare(c, left, right),
                ast::CmpOp::IsNot => {
                    return Ok(Expr::Not(Box::new(self.is_compare(c, left, right)?)));
                }
                ast::CmpOp::In => return self.membership(c, left, right),
                ast::CmpOp::NotIn => {
                    return Ok(Expr::Not(Box::new(self.membership(c, left, right)?)));
                }
                _ => {}
            }
        }
        let ops = c
            .ops
            .iter()
            .map(|op| match op {
                ast::CmpOp::Eq => Ok(CmpOp::Eq),
                ast::CmpOp::NotEq => Ok(CmpOp::Ne),
                ast::CmpOp::Lt => Ok(CmpOp::Lt),
                ast::CmpOp::LtE => Ok(CmpOp::Le),
                ast::CmpOp::Gt => Ok(CmpOp::Gt),
                ast::CmpOp::GtE => Ok(CmpOp::Ge),
                _ => Err(unsupported(c, "this comparison")),
            })
            .collect::<Result<Vec<_>, _>>()?;
        let operands = std::iter::once(c.first_operand())
            .chain(c.comparators())
            .map(|operand| Ok((self.expr(operand)?, operand)))
            .collect::<Result<Vec<_>, Error>>()?;
        if ops.iter().any(|op| !matches!(op, CmpOp::Eq | CmpOp::Ne)) {
            let reps = (operands.iter())
                .map(|(value, node)| self.union_reps(value, node))
                .collect::<Vec<_>>();
            if reps.iter().any(Option::is_some) {
                let reps = (operands.iter().zip(reps))
                    .map(|((value, _), reps)| reps.unwrap_or_else(|| vec![value.rep()]))
                    .collect();
                if let [op] = *ops {
                    let pair: Vec<_> = operands.into_iter().zip(reps).collect();
                    let Ok(
                        [
                            ((left, left_node), left_reps),
                            ((right, right_node), right_reps),
                        ],
                    ) = <[_; 2]>::try_from(pair)
                    else {
                        unreachable!("a comparison has two operands");
                    };
                    let pair = [
                        ((left, left_reps), left_node),
                        ((right, right_reps), right_node),
                    ];
                    return self.by_pair(self.site(c.range()), pair, &|[l, r]| {
                        self.compare_lowered(c, vec![op], vec![(l, left_node), (r, right_node)])
                    });
                }
                return self.union_chain(c, ops, operands, reps);
            }
        }
        self.compare_lowered(c, ops, operands)
    }

    /// The chain of comparisons `c`, with `ops` and the lowered `operands`,
    /// each with its node and the reps of the types it may have. Each test
    /// splits its two operands by type, and an operand runs only when the
    /// tests before it hold, as in CPython.
    fn union_chain(
        &self,
        c: &ast::ExprCompare,
        ops: Vec<CmpOp>,
        operands: Vec<(Expr, &ast::Expr)>,
        reps: Vec<Vec<Rep>>,
    ) -> Result<Expr, Error> {
        let operands = (operands.into_iter().zip(reps))
            .map(|((operand, node), reps)| (operand, (reps, node)))
            .collect();
        self.chain(ops, operands, |op, left, right| {
            let ((left, (left_reps, left_node)), (right, (reps, node))) = (left, right);
            let pair = [((left, left_reps), left_node), ((right, reps), node)];
            let test = self.by_pair(self.site(c.range()), pair, &|[left, right]| {
                self.compare_lowered(c, vec![op], vec![(left, left_node), (right, node)])
            })?;
            match test.rep() {
                Rep::Bool => Ok(test),
                _ => Err(self.unsupported_type(c, "a chain of comparisons of this type")),
            }
        })
    }

    /// `left in right` of `c`.
    fn membership(
        &self,
        c: &ast::ExprCompare,
        left: &ast::Expr,
        right: &ast::Expr,
    ) -> Result<Expr, Error> {
        let sub = self.expr(left)?;
        let s = self.container(right)?;
        match self.union_reps(&s, right) {
            None => self.contains(c, (sub, left), (s, right)),
            Some(reps) => {
                let mut stmts = Vec::new();
                let sub = self.hold_value(&mut stmts, sub);
                let is_in = self.by_reps(self.site(c.range()), [(s, reps)], &|[s]| {
                    self.contains(c, (read_held(sub), left), (s, right))
                })?;
                Ok(Expr::block(stmts, is_in))
            }
        }
    }

    /// `sub in s` of the comparison `c`, with each operand lowered beside
    /// its node.
    fn contains(
        &self,
        c: &ast::ExprCompare,
        (sub, left): (Expr, &ast::Expr),
        (s, right): (Expr, &ast::Expr),
    ) -> Result<Expr, Error> {
        if let Some(protocol) = self.protocol_value(&s, right) {
            let (owned, left, right) = (c.clone(), left.clone(), right.clone());
            let args = (vec![sub, s], 1, Rep::Bool);
            return self.protocol_op(c, (&protocol, "in"), args, move |this, ops| {
                let [sub, s] = <[Expr; 2]>::try_from(ops).ok().expect("two operands");
                this.contains(&owned, (sub, &left), (s, &right))
            });
        }
        if let Some(class) = self.fixed_tuple(s.rep()) {
            return self.tuple_contains(sub, s, (class, self.site(c.range())));
        }
        if self.flag_of(right).is_some() {
            return self.flag_contains((sub, left), (s, right));
        }
        if s.rep() == Rep::Uniform
            && let Some(structure) = self.structure(right)
        {
            if structure.kind == Kind::ItemsView && !self.is_pair(sub.rep()) {
                return Err(self.unsupported_type(left, "an argument of this type"));
            }
            let site = self.site(c.range());
            let call = (s, vec![sub]);
            let ret = (Rep::Bool, None);
            let structure = (right, structure);
            return Ok(self.structural_method(structure, Method::Contains, call, ret, site));
        }
        // CPython takes the items of an object without `__contains__` from
        // its `__iter__`.
        if !self.has_program_method(&s, "__contains__") && self.has_program_method(&s, "__iter__") {
            let site = self.site(c.range());
            let own = self.subclasses_with(s.rep(), "__contains__");
            if own.is_empty() {
                let it = self.iter_from(right, s, site)?;
                return self.special_contains(c, sub, it, site);
            }
            let mut stmts = Vec::new();
            let sub = self.hold(&mut stmts, sub);
            let found = self.by_own_class(
                (s, own),
                (c, site),
                &|s| self.special_contains(c, read(sub), self.iter_from(right, s, site)?, site),
                &|object, _| self.special_contains(c, read(sub), object, site),
            )?;
            return Ok(Expr::block(stmts, found));
        }
        if let Some(class) = s.rep().class() {
            // `__contains__` of a class of the prelude takes an item of the
            // type of the container, and `contains_object` any other value.
            if let Some(func) = self.method_func(class, "__contains__")
                && let Some(object) = self.method_func(class, "contains_object")
                && let Some(&rep) = self.funcs.borrow().get(func).params.get(1)
                && !self.holds(rep, sub.rep())
            {
                // The item runs before the container.
                return Ok(Expr::Call {
                    func: object,
                    args: vec![self.uniform(sub), widen(s, self.self_rep(object))],
                    order: Some(vec![1, 0]),
                    rep: Rep::Bool,
                    site: self.site(c.range()),
                    check: None,
                });
            }
            return self.special_contains(c, sub, s, self.site(c.range()));
        }
        if sub.rep() != Rep::Str || s.rep() != Rep::Str {
            return Err(unsupported(c, "in between values that are not strs"));
        }
        self.prelude_call(c, ("str", "is_in"), vec![sub, s])
    }

    /// The comparison `c`, with `ops` and the lowered `operands`, each with
    /// its node.
    fn compare_lowered(
        &self,
        c: &ast::ExprCompare,
        ops: Vec<CmpOp>,
        operands: Vec<(Expr, &ast::Expr)>,
    ) -> Result<Expr, Error> {
        if operands
            .iter()
            .any(|(lowered, _)| lowered.rep().is_machine())
        {
            return machine_compare(c, &ops, operands);
        }
        if operands
            .iter()
            .any(|(lowered, _)| self.holds_fixed_tuple(lowered.rep()))
        {
            return self.tuple_compare(c, ops, operands);
        }
        if operands
            .windows(2)
            .zip(&ops)
            .any(|(pair, op)| matches!(pair, [left, right] if self.calls_special(left, right, *op)))
        {
            return self.special_compare(c, ops, operands);
        }
        if operands
            .windows(2)
            .any(|pair| matches!(pair, [left, right] if self.share_dataclass(left, right)))
        {
            return self.dataclass_compare(c, ops, operands);
        }
        // A member of an `Enum` is equal to itself alone, and an object of
        // a dataclass is not equal to a value of another class or type.
        if operands
            .iter()
            .any(|(lowered, _)| lowered.rep().class().is_some())
        {
            // The tests of the type of a uniform value compare an object
            // with a value of another class or type.
            let rep = self
                .join_all(operands.iter().map(|(lowered, _)| lowered.rep()))
                .expect("the objects and the other values have a join");
            return Ok(self.compare_as(ops, operands, rep));
        }
        // A function is equal to itself alone, and to an adapter of itself,
        // which has another type, as uniform values.
        if let Some((first, _)) = operands.first()
            && let rep @ Rep::Func(_) = first.rep()
        {
            if operands
                .iter()
                .any(|(lowered, _)| !matches!(lowered.rep(), Rep::Func(_)))
                || ops.iter().any(|op| !matches!(op, CmpOp::Eq | CmpOp::Ne))
            {
                return Err(unsupported(c, "this comparison of functions"));
            }
            let rep = match operands.iter().all(|(lowered, _)| lowered.rep() == rep) {
                true => rep,
                false => Rep::Uniform,
            };
            return Ok(self.compare_as(ops, operands, rep));
        }
        // A union compares by the types of its values, which the module
        // tests when it runs.
        let union = |(lowered, _): &(Expr, _)| {
            matches!(
                lowered.rep(),
                Rep::None | Rep::StrOrNone | Rep::Uniform | Rep::Integer
            )
        };
        // The order of two uniform values knows no object, and calls no
        // method of its class, so a chain of orders with such a value has
        // no code.
        let may_be_object = |(lowered, node): &(Expr, &ast::Expr)| {
            lowered.rep() == Rep::Uniform
                && !self.classes_in(expr_shape(self.model(), *node)).is_empty()
        };
        if ops.iter().any(|op| !matches!(op, CmpOp::Eq | CmpOp::Ne))
            && operands.iter().any(may_be_object)
        {
            return Err(unsupported(c, "an order of a union with an object"));
        }
        if operands.iter().any(union) {
            return Ok(self.compare_as(ops, operands, Rep::Uniform));
        }
        let is_str = |(lowered, _): &(Expr, _)| lowered.rep() == Rep::Str;
        let is_float = |(lowered, _): &(Expr, _)| lowered.rep() == Rep::Float;
        let operands = if operands.iter().any(is_float) && !operands.iter().any(is_str) {
            operands
                .into_iter()
                .map(|(lowered, operand)| self.number_as_float(lowered, operand, Site::Never))
                .collect::<Result<Vec<_>, _>>()?
        } else if !operands.iter().any(is_str) {
            operands
                .into_iter()
                .map(|(lowered, operand)| self.int_value(lowered, operand))
                .collect::<Result<Vec<_>, _>>()?
        } else if operands.iter().all(is_str) {
            operands.into_iter().map(|(lowered, _)| lowered).collect()
        } else {
            return Err(unsupported(c, "a comparison of two types"));
        };
        Ok(comparison(ops, operands))
    }

    /// The comparison with `ops` of `operands`, each one as a value of
    /// `rep`, which holds them all.
    fn compare_as(&self, ops: Vec<CmpOp>, operands: Vec<(Expr, &ast::Expr)>, rep: Rep) -> Expr {
        let operands = (operands.into_iter())
            .map(|(lowered, _)| self.coerce(lowered, rep).expect("a rep of every operand"))
            .collect();
        comparison(ops, operands)
    }

    /// The comparison `c`, with `ops` and the lowered `operands`, which has
    /// to be one `==` or `!=`, as `eq` gives it for the two operands. `!=`
    /// is `not` of `==`, as in CPython. A chain and an order are the two
    /// constructs of `what` that the compiler does not support.
    pub(super) fn equality<'o>(
        &self,
        c: &ast::ExprCompare,
        (ops, operands): (Vec<CmpOp>, Vec<(Expr, &'o ast::Expr)>),
        (chain, order): (&str, &str),
        eq: impl FnOnce((Expr, &'o ast::Expr), (Expr, &'o ast::Expr)) -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        let (Ok([op]), Ok([left, right])) =
            (<[CmpOp; 1]>::try_from(ops), <[_; 2]>::try_from(operands))
        else {
            return Err(unsupported(c, chain));
        };
        let eq = match op {
            CmpOp::Eq | CmpOp::Ne => eq(left, right)?,
            _ => return Err(unsupported(c, order)),
        };
        Ok(match op {
            CmpOp::Ne => Expr::Not(Box::new(eq)),
            _ => eq,
        })
    }

    /// `left + right` of `node`, or `left += right` when `augmented` holds,
    /// of two values that are each a `str` or `None`. A `None` raises the
    /// `TypeError` of CPython after both operands run.
    fn optional_concat(
        &self,
        node: &impl Ranged,
        augmented: bool,
        left: Expr,
        right: Expr,
    ) -> Result<Expr, Error> {
        let site = self.site(node.range());
        let mut stmts = Vec::new();
        let held = [left, right].map(|value| self.hold(&mut stmts, value));
        let mut as_str = |value: (Place, Rep), function, symbol: Option<Expr>| {
            if value.1 == Rep::Str {
                return Ok(read(value));
            }
            let operands = held.map(|operand| self.uniform(read(operand)));
            let args = symbol.into_iter().chain(operands).collect();
            let text = self.prelude_call_at(node, ("operators", function), args, site)?;
            Ok(self.str_or_type_error(&mut stmts, value, text, site))
        };
        let [left, right] = held;
        let symbol = Expr::Str(operator_symbol(ast::Operator::Add, augmented));
        let left = as_str(left, "unsupported", Some(symbol))?;
        let right = as_str(right, "cannot_concatenate", None)?;
        let value = Expr::Concat {
            left: Box::new(left),
            right: Box::new(right),
            site,
        };
        Ok(Expr::block(stmts, value))
    }

    /// Returns `true` if a value of `rep` is a `str`, a list or a tuple,
    /// which `*` repeats, `false` otherwise.
    fn is_sequence(&self, rep: Rep) -> bool {
        rep == Rep::Str
            || self.list_or_none(rep).is_some()
            || self.fixed_tuple(rep).is_some()
            || self.any_tuple_or_none(rep).is_some()
    }

    /// Returns `true` if `count * sequence` takes `count`, the value of
    /// `node`, as an `int` of any size, `false` otherwise.
    fn is_count(&self, count: &Expr, node: &ast::Expr) -> bool {
        match count.rep() {
            Rep::Integer => true,
            Rep::Uniform => self.is_int_only(node),
            rep => self.indexes(rep),
        }
    }

    /// `left * right` of `node`, where one operand is a `str`, a list or a
    /// tuple, and the other the count of the repetition, which becomes an
    /// `int` of 31 bits after both operands run. CPython calls the
    /// `__mul__` or the `__rmul__` of an object first, which the checker
    /// does not see, so a class of the object with one of them is
    /// unsupported.
    fn repeat(
        &self,
        node: &impl Ranged,
        augmented: bool,
        (left, left_node): (Expr, &ast::Expr),
        (right, right_node): (Expr, &ast::Expr),
    ) -> Result<Expr, Error> {
        let count_left = self.is_sequence(right.rep());
        let count = if count_left { &left } else { &right };
        if let Some(class) = count.rep().class() {
            let multiplies = (self.descendants(class).into_iter()).any(|class| {
                ["__mul__", "__rmul__"]
                    .iter()
                    .any(|name| self.method(class, name).is_some())
            });
            if multiplies {
                return Err(unsupported(
                    node,
                    "a repetition by an object of a class with __mul__ or __rmul__",
                ));
            }
        }
        let is_integer = count.rep() == Rep::Integer;
        let mut stmts = Vec::new();
        // The error has the name of the class of a member of an `IntEnum`.
        let left = self.hold(&mut stmts, before_integer(left));
        let right = self.hold(&mut stmts, before_integer(right));
        let (count, sequence) = match count_left {
            true => ((left, left_node), right),
            false => ((right, right_node), left),
        };
        let small = self.converting(node, || {
            let int = match is_integer {
                true => read(count.0),
                false => before_integer(self.integer_value(read(count.0), count.1)?),
            };
            self.small_count(int, (count.0, sequence), self.site(node.range()))
        })?;
        let (left, right) = match count_left {
            true => (small, read(right)),
            false => (read(left), small),
        };
        let op = (ast::Operator::Mult, augmented);
        let value = self.binary(node, op, (left, left_node), (right, right_node))?;
        Ok(Expr::block(stmts, value))
    }

    /// `int`, the `int` that `count` gives, as the 31 bits of the count of
    /// the repetition of `sequence`, whose errors raise at `site`.
    pub(super) fn small_count(
        &self,
        int: Expr,
        (count, sequence): ((Place, Rep), (Place, Rep)),
        site: Site,
    ) -> Result<Expr, Error> {
        let args = [int, read(count), read(sequence)];
        let args = args.map(|arg| self.uniform(arg)).into();
        self.prelude_call_exact_at(("sizes", "repeat"), args, site)
    }

    /// The operator `op` of `node` on two lowered operands, each with the
    /// node it comes from.
    pub(super) fn binary(
        &self,
        node: &impl Ranged,
        (op, augmented): (ast::Operator, bool),
        (left, left_node): (Expr, &ast::Expr),
        (right, right_node): (Expr, &ast::Expr),
    ) -> Result<Expr, Error> {
        if left.rep().is_machine() || right.rep().is_machine() {
            return machine_binary(node, op, left, right);
        }
        if op == ast::Operator::Mod && left.rep() == Rep::Str {
            return self.percent(node, left, (right, right_node));
        }
        if let Some(bit_op) = bit_op(op)
            && let Some(class) = self.flag_of(left_node).or_else(|| self.flag_of(right_node))
        {
            return self.flag_binary(
                node,
                (bit_op, class),
                (left, left_node),
                (right, right_node),
            );
        }
        if op == ast::Operator::Mult
            && !self.in_prelude()
            && (self.is_count(&left, left_node) && self.is_sequence(right.rep())
                || self.is_sequence(left.rep()) && self.is_count(&right, right_node))
        {
            return self.repeat(node, augmented, (left, left_node), (right, right_node));
        }
        if self.fixed_tuple(left.rep()).is_some() || self.fixed_tuple(right.rep()).is_some() {
            return self.tuple_binary(node, op, (left, left_node), (right, right_node));
        }
        if left.rep().class().is_some() || right.rep().class().is_some() {
            return self.special_arith(node, (op, augmented), left, right);
        }
        if left.rep() == Rep::Uniform || right.rep() == Rep::Uniform {
            return Err(unsupported(node, "this operator on a union"));
        }
        match (op, left.rep(), right.rep()) {
            (ast::Operator::Add, Rep::Str, Rep::Str) => {
                return Ok(Expr::Concat {
                    left: Box::new(left),
                    right: Box::new(right),
                    site: self.site(node.range()),
                });
            }
            (ast::Operator::Add, Rep::Str | Rep::StrOrNone, Rep::Str | Rep::StrOrNone) => {
                return self.optional_concat(node, augmented, left, right);
            }
            (ast::Operator::Mult, Rep::Str, _) => {
                return Ok(Expr::Repeat {
                    left: Box::new(left),
                    right: Box::new(self.int_value(right, right_node)?),
                    site: self.site(node.range()),
                });
            }
            (ast::Operator::Mult, _, Rep::Str) => {
                return Ok(Expr::Repeat {
                    left: Box::new(self.int_value(left, left_node)?),
                    right: Box::new(right),
                    site: self.site(node.range()),
                });
            }
            (_, Rep::Str, _) | (_, _, Rep::Str) => return Err(unsupported(node, "this operator")),
            _ => {}
        }
        let floats = left.rep() == Rep::Float || right.rep() == Rep::Float;
        if let Some(bit_op) = bit_op(op) {
            if floats {
                return Err(unsupported(node, "this operator"));
            }
            // `&`, `|` and `^` of two `bool`s give a `bool`.
            let (left, right, rep) = if left.rep() == Rep::Bool && right.rep() == Rep::Bool {
                (left, right, Rep::Bool)
            } else if self.has_integers(&left, &right) {
                return self.integer_bits(node, bit_op, left, right);
            } else {
                let left = self.int_value(left, left_node)?;
                (left, self.int_value(right, right_node)?, Rep::Int)
            };
            return Ok(Expr::Bits {
                op: bit_op,
                left: Box::new(left),
                right: Box::new(right),
                rep,
            });
        }
        if op == ast::Operator::Div {
            if !floats && self.has_integers(&left, &right) {
                // The function takes a `bool` and a member of an `IntEnum`.
                let operands = [left, right].map(|n| self.uniform(before_integer(n)));
                return self.prelude_call(node, ("big", "true_divide"), operands.into());
            }
            let site = self.site(node.range());
            let (stmts, [left, right]) =
                self.float_operands((left, left_node), (right, right_node), site)?;
            let value = Expr::Div {
                op: DivOp::True { ints: !floats },
                left: Box::new(left),
                right: Box::new(right),
                site,
            };
            return Ok(Expr::block(stmts, value));
        }
        if op == ast::Operator::Pow && !floats {
            return self.int_power(node, left, (right, right_node));
        }
        if op == ast::Operator::Pow && floats {
            let site = self.site(node.range());
            let (stmts, [left, right]) =
                self.float_operands((left, left_node), (right, right_node), site)?;
            let value = Expr::FloatPow {
                left: Box::new(left),
                right: Box::new(right),
                site,
            };
            return Ok(Expr::block(stmts, value));
        }
        let op = arith_op(op).ok_or_else(|| unsupported(node, "this operator"))?;
        if floats {
            let site = self.site(node.range());
            let (stmts, operands) =
                self.float_operands((left, left_node), (right, right_node), site)?;
            let [left, right] = operands.map(Box::new);
            let float_op = match op {
                ArithOp::Add => FloatOp::Add,
                ArithOp::Sub => FloatOp::Sub,
                ArithOp::Mul => FloatOp::Mul,
                ArithOp::LShift | ArithOp::RShift => {
                    return Err(unsupported(node, "this operator"));
                }
                ArithOp::FloorDiv | ArithOp::Mod => {
                    let value = Expr::Div {
                        op: if op == ArithOp::Mod {
                            DivOp::Mod
                        } else {
                            DivOp::Floor
                        },
                        left,
                        right,
                        site,
                    };
                    return Ok(Expr::block(stmts, value));
                }
            };
            let value = Expr::FloatArith {
                op: float_op,
                left,
                right,
            };
            return Ok(Expr::block(stmts, value));
        }
        if self.has_integers(&left, &right) {
            let (left, right) = (number_as_integer(left), number_as_integer(right));
            let op = (IntegerOp::Arith(op), Rep::Integer);
            return self.integer_arith(node, op, left, right);
        }
        Ok(Expr::Arith {
            op,
            left: Box::new(self.int_value(left, left_node)?),
            right: Box::new(self.int_value(right, right_node)?),
            site: self.site(node.range()),
        })
    }

    /// Returns `true` if an operator on `left` and `right`, two `int`s, is one
    /// of the program, whose result may have any size, `false` for one of two
    /// `int`s of the prelude.
    fn has_integers(&self, left: &Expr, right: &Expr) -> bool {
        !self.in_prelude() || left.rep() == Rep::Integer || right.rep() == Rep::Integer
    }

    /// `left op right` of `node`, two `int`s or `bool`s of the program and not
    /// two `bool`s. The result is a `bool` only when each of them may be one.
    pub(super) fn integer_bits(
        &self,
        node: &impl Ranged,
        op: BitOp,
        left: Expr,
        right: Expr,
    ) -> Result<Expr, Error> {
        let may_be_bool = |value: &Expr| {
            let narrowed = matches!(value, Expr::Narrow { rep, .. } if *rep == Rep::Integer);
            narrowed || value.rep() == Rep::Bool
        };
        let bools = may_be_bool(&left) && may_be_bool(&right);
        let rep = match bools {
            true => Rep::Uniform,
            false => Rep::Integer,
        };
        self.integer_arith(node, (IntegerOp::Bits(op), rep), left, right)
    }

    /// `left op right` of `node`, two `int`s or `bool`s of the program, as a
    /// value of `rep`, which is [`Rep::Uniform`] when it may not be an `int`.
    pub(super) fn integer_arith(
        &self,
        node: &impl Ranged,
        (op, rep): (IntegerOp, Rep),
        left: Expr,
        right: Expr,
    ) -> Result<Expr, Error> {
        let slow = (self.prelude_named(PreludeClass::BigInt.module(), slow_function(op))?)
            .expect("a function of the prelude");
        // The function takes a `bool` and a member of an `IntEnum`.
        let operand = |value: Expr| self.uniform(before_integer(value));
        Ok(Expr::IntegerArith {
            op,
            slow,
            left: Box::new(operand(left)),
            right: Box::new(operand(right)),
            rep,
            site: self.call_site(slow, node),
        })
    }

    /// `value`, a uniform value, when a test of one of `numbers` finds it,
    /// and a limit with `text` at `site` otherwise.
    pub(super) fn expect_numbers(
        &self,
        value: Expr,
        numbers: Vec<Rep>,
        text: String,
        site: Site,
    ) -> Expr {
        let mut stmts = Vec::new();
        let held = self.hold(&mut stmts, value);
        let cond = (numbers.into_iter())
            .map(|rep| Expr::IsInstance {
                value: Box::new(read(held)),
                rep: Some(rep),
                check: None,
            })
            .reduce(|a, b| Expr::logic(LogicOp::Or, a, b))
            .expect("a number");
        // The test of an `int` fails for any value that is not a number.
        let raise = Expr::Expect {
            value: Box::new(read(held)),
            rep: Rep::Int,
            text,
            site,
        };
        Expr::Block {
            stmts,
            value: Box::new(Expr::IfElse {
                cond: Box::new(cond),
                then: Box::new(read(held)),
                else_: Box::new(self.uniform(raise)),
            }),
        }
    }

    /// `left ** right` of two `int`s. The type of the exponent gives the
    /// type of the power, as the checker does. A negative literal gives a
    /// `float`, a literal that is not negative gives an `int`, and any
    /// other `int` gives an `int` or a `float`.
    fn int_power(
        &self,
        node: &impl Ranged,
        left: Expr,
        (right, right_node): (Expr, &ast::Expr),
    ) -> Result<Expr, Error> {
        // The sign of the exponent, when its type tells it.
        let sign = |shape: &Shape| match shape {
            Shape::IntLit(exp) if *exp < 0 => Some(true),
            Shape::IntLit(_) | Shape::BoolLit(_) | Shape::Bool => Some(false),
            _ => None,
        };
        let negative = match expr_shape(self.model(), right_node) {
            Some(Shape::Union(shapes)) => {
                let signs: Option<Vec<_>> = shapes.iter().map(sign).collect();
                signs.and_then(|signs| {
                    let first = *signs.first()?;
                    signs.iter().all(|sign| *sign == first).then_some(first)
                })
            }
            shape => shape.as_ref().and_then(sign),
        };
        let rep = match negative {
            Some(false) => Rep::Integer,
            Some(true) | None => Rep::Uniform,
        };
        let value = self.integer_arith(node, (IntegerOp::Pow, rep), left, right)?;
        Ok(match negative {
            Some(true) => Expr::Narrow {
                value: Box::new(value),
                rep: Rep::Float,
            },
            Some(false) | None => value,
        })
    }

    pub(super) fn unary(&self, u: &ast::ExprUnaryOp) -> Result<Expr, Error> {
        match (u.op, &*u.operand) {
            // The literal alone may not fit in 31 bits, as in `-1073741824`.
            (
                ast::UnaryOp::USub,
                ast::Expr::NumberLiteral(ast::ExprNumberLiteral {
                    value: ast::Number::Int(i),
                    ..
                }),
            ) => self.int_literal(u, i, true),
            (ast::UnaryOp::Not, _) => Ok(Expr::Not(Box::new(self.value_truth(&u.operand, u)?))),
            _ => {
                let lowered = self.expr(&u.operand)?;
                let plain = |lowered| {
                    self.split_numbers(u, [(lowered, &u.operand)], &|[value]| {
                        self.unary_lowered(value, u)
                    })
                };
                if u.op == ast::UnaryOp::Invert && self.may_be_int_flag(&lowered, &u.operand) {
                    return self.int_flag_invert(u, (lowered, &u.operand), &plain);
                }
                plain(lowered)
            }
        }
    }

    /// `u`, a unary operator other than `not`, on `lowered`, its lowered
    /// operand.
    fn unary_lowered(&self, lowered: Expr, u: &ast::ExprUnaryOp) -> Result<Expr, Error> {
        let operand = &*u.operand;
        if let Some(protocol) = self.protocol_value(&lowered, operand) {
            let ret = self.result_rep(u)?;
            return self.protocol_unary(
                u,
                (&protocol, u.op.as_str()),
                (lowered, ret),
                |this, u, operand| this.unary_lowered(operand, u),
            );
        }
        match u.op {
            ast::UnaryOp::USub => {
                if lowered.rep().class().is_some() {
                    return self.special_unary(u, "__neg__", lowered);
                }
                if lowered.rep() == Rep::Uniform {
                    return Err(unsupported(u, "this operator on a union"));
                }
                if lowered.rep() == Rep::Float {
                    return Ok(Expr::FloatNeg(Box::new(lowered)));
                }
                self.binary(
                    u,
                    (ast::Operator::Sub, false),
                    (Expr::Int(0), operand),
                    (lowered, operand),
                )
            }
            ast::UnaryOp::UAdd => {
                if lowered.rep().class().is_some() {
                    return self.special_unary(u, "__pos__", lowered);
                }
                if lowered.rep() == Rep::Float {
                    return Ok(lowered);
                }
                if lowered.rep() == Rep::Uniform {
                    return Err(unsupported(u, "this operator on a union"));
                }
                match lowered.rep() {
                    Rep::Integer => Ok(lowered),
                    _ => self.int_value(lowered, operand),
                }
            }
            ast::UnaryOp::Not => unreachable!("not takes the truth of its operand"),
            // `~n` is `-1 - n`.
            ast::UnaryOp::Invert => {
                if let Some(class) = self.flag_of(operand) {
                    return self.flag_invert(u, class, (lowered, operand));
                }
                if lowered.rep().class().is_some() {
                    return self.special_unary(u, "__invert__", lowered);
                }
                self.binary(
                    u,
                    (ast::Operator::Sub, false),
                    (Expr::Int(-1), operand),
                    (lowered, operand),
                )
            }
        }
    }
}

pub(super) fn bit_op(op: ast::Operator) -> Option<BitOp> {
    match op {
        ast::Operator::BitAnd => Some(BitOp::And),
        ast::Operator::BitOr => Some(BitOp::Or),
        ast::Operator::BitXor => Some(BitOp::Xor),
        _ => None,
    }
}

fn arith_op(op: ast::Operator) -> Option<ArithOp> {
    match op {
        ast::Operator::Add => Some(ArithOp::Add),
        ast::Operator::Sub => Some(ArithOp::Sub),
        ast::Operator::Mult => Some(ArithOp::Mul),
        ast::Operator::FloorDiv => Some(ArithOp::FloorDiv),
        ast::Operator::Mod => Some(ArithOp::Mod),
        ast::Operator::LShift => Some(ArithOp::LShift),
        ast::Operator::RShift => Some(ArithOp::RShift),
        _ => None,
    }
}

/// The function of `big.py` for `op` on `int`s of any size.
fn slow_function(op: IntegerOp) -> &'static str {
    match op {
        IntegerOp::Arith(op) => match op {
            ArithOp::Add => "add",
            ArithOp::Sub => "subtract",
            ArithOp::Mul => "multiply",
            ArithOp::FloorDiv => "floor_divide",
            ArithOp::Mod => "modulo",
            ArithOp::LShift => "left_shift",
            ArithOp::RShift => "right_shift",
        },
        IntegerOp::Bits(op) => match op {
            BitOp::And => "bit_and",
            BitOp::Or => "bit_or",
            BitOp::Xor => "bit_xor",
        },
        IntegerOp::Pow => "power",
    }
}

/// The comparison with `ops` of `operands`, one more than the operators,
/// which have one rep.
fn comparison(ops: Vec<CmpOp>, operands: Vec<Expr>) -> Expr {
    let mut operands = operands.into_iter();
    let first = operands.next().expect("a comparison has a first operand");
    Expr::Compare(Box::new(first), ops.into_iter().zip(operands).collect())
}

/// The method that the arithmetic operator `op` calls on the left object
/// and the reflected one that it calls on the right object.
pub(super) fn arith_methods(op: ast::Operator) -> (&'static str, &'static str) {
    match op {
        ast::Operator::Add => ("__add__", "__radd__"),
        ast::Operator::Sub => ("__sub__", "__rsub__"),
        ast::Operator::Mult => ("__mul__", "__rmul__"),
        ast::Operator::MatMult => ("__matmul__", "__rmatmul__"),
        ast::Operator::Div => ("__truediv__", "__rtruediv__"),
        ast::Operator::FloorDiv => ("__floordiv__", "__rfloordiv__"),
        ast::Operator::Mod => ("__mod__", "__rmod__"),
        ast::Operator::Pow => ("__pow__", "__rpow__"),
        ast::Operator::LShift => ("__lshift__", "__rlshift__"),
        ast::Operator::RShift => ("__rshift__", "__rrshift__"),
        ast::Operator::BitOr => ("__or__", "__ror__"),
        ast::Operator::BitAnd => ("__and__", "__rand__"),
        ast::Operator::BitXor => ("__xor__", "__rxor__"),
    }
}

/// The symbol of the operator `op` in the message of its `TypeError`, of
/// the augmented assignment when `augmented` is true.
pub(super) fn operator_symbol(op: ast::Operator, augmented: bool) -> String {
    let symbol = match op {
        ast::Operator::Pow if !augmented => return "** or pow()".to_owned(),
        ast::Operator::Add => "+",
        ast::Operator::Sub => "-",
        ast::Operator::Mult => "*",
        ast::Operator::MatMult => "@",
        ast::Operator::Div => "/",
        ast::Operator::FloorDiv => "//",
        ast::Operator::Mod => "%",
        ast::Operator::Pow => "**",
        ast::Operator::LShift => "<<",
        ast::Operator::RShift => ">>",
        ast::Operator::BitOr => "|",
        ast::Operator::BitAnd => "&",
        ast::Operator::BitXor => "^",
    };
    if augmented {
        format!("{symbol}=")
    } else {
        symbol.to_owned()
    }
}

/// The method of the augmented assignment of `op`, as `__iadd__` for `+=`.
pub(super) fn inplace_method(op: ast::Operator) -> &'static str {
    match op {
        ast::Operator::Add => "__iadd__",
        ast::Operator::Sub => "__isub__",
        ast::Operator::Mult => "__imul__",
        ast::Operator::MatMult => "__imatmul__",
        ast::Operator::Div => "__itruediv__",
        ast::Operator::FloorDiv => "__ifloordiv__",
        ast::Operator::Mod => "__imod__",
        ast::Operator::Pow => "__ipow__",
        ast::Operator::LShift => "__ilshift__",
        ast::Operator::RShift => "__irshift__",
        ast::Operator::BitOr => "__ior__",
        ast::Operator::BitAnd => "__iand__",
        ast::Operator::BitXor => "__ixor__",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `Op::of_code` gives back each operator from its code.
    #[test]
    fn each_operator_has_its_code() {
        let ops = ARITH
            .iter()
            .map(|op| Op::Arith(*op))
            .chain(COMPARE.iter().map(|op| Op::Compare(*op)));
        for op in ops {
            assert_eq!(Op::of_code(op.code()), Some(op));
        }
        let past = i32::try_from(ARITH.len() + COMPARE.len()).expect("a small code");
        assert_eq!(Op::of_code(-1), None);
        assert_eq!(Op::of_code(past), None);
    }
}
