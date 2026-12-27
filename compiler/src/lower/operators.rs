//! The operators: the arithmetic, the comparisons and `in`, with the special method
//! that each one calls.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;

use super::build::{read, read_held, widen};
use super::expr::int_literal;
use super::intrinsics::{machine_binary, machine_compare};
use super::number::{float_value, int_of};
use super::shapes::{Shape, expr_shape};
use super::special::order_methods;
use super::structural::{Kind, Method};
use super::{Lowering, unsupported};
use crate::Error;
use crate::ir::{ArithOp, BitOp, CmpOp, DivOp, Expr, FloatOp, LogicOp, Rep, Site, Stmt};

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
    pub(super) fn of_code(code: i32) -> Option<Op> {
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

/// The operators of two operands other than the comparisons.
pub(super) const OPERATORS: [ast::Operator; 13] = [
    ast::Operator::Add,
    ast::Operator::Sub,
    ast::Operator::Mult,
    ast::Operator::MatMult,
    ast::Operator::Div,
    ast::Operator::Mod,
    ast::Operator::Pow,
    ast::Operator::LShift,
    ast::Operator::RShift,
    ast::Operator::BitOr,
    ast::Operator::BitXor,
    ast::Operator::BitAnd,
    ast::Operator::FloorDiv,
];

/// The range of an `int`, which has to fit in 31 bits.
pub(super) const INT_MIN: i64 = -(1 << 30);

pub(super) const INT_MAX: i64 = (1 << 30) - 1;

impl Lowering<'_, '_> {
    /// `left + right` of `expr`, two lists of two types, as a new list of
    /// the type that the checker gives `expr`, as `list[int | bool]` for a
    /// `list[int]` and a `list[bool]`.
    fn mixed_concat(&self, expr: &ast::Expr, left: Expr, right: Expr) -> Result<Expr, Error> {
        let rep = self.rep_of(expr_shape(self.model(), expr));
        let Some(class) = rep.and_then(|rep| self.list_class(rep)) else {
            return Err(unsupported(expr, "a list of this type"));
        };
        let mut stmts = Vec::new();
        let empty = self.list_of_items(class, &[], self.site(expr.range()))?;
        let zs = self.hold(&mut stmts, empty);
        let fill = self.list_call(expr, "concat_into", vec![read(zs), left, right])?;
        stmts.push(Stmt::Expr(fill));
        Ok(Expr::Block {
            stmts,
            value: Box::new(read(zs)),
        })
    }

    /// `expr`, the binary operator `b` on its lowered operands.
    pub(super) fn bin_op(
        &self,
        expr: &ast::Expr,
        b: &ast::ExprBinOp,
        left: Expr,
        right: Expr,
    ) -> Result<Expr, Error> {
        if self.has_protocol_operand([(&left, &b.left), (&right, &b.right)]) {
            let ret = self.result_rep(expr)?;
            let operands = [(left, &*b.left), (right, &*b.right)];
            let owned = expr.clone();
            return self.protocol_arith(expr, (b.op, false), operands, ret, move |this, l, r| {
                let ast::Expr::BinOp(b) = &owned else {
                    unreachable!("the node of a binary operator");
                };
                this.bin_op(&owned, b, l, r)
            });
        }
        if let (ast::Operator::Add, Some(xs), Some(ys)) = (
            b.op,
            self.list_class(left.rep()),
            self.list_class(right.rep()),
        ) && xs != ys
        {
            return self.mixed_concat(expr, left, right);
        }
        if self.is_view_operator(b.op, [left.rep(), right.rep()]) {
            let class = self.copy_of(b);
            return self.view_operator(b, b.op, class, (left, &*b.left), (right, &*b.right));
        }
        self.binary(b, (b.op, false), (left, &*b.left), (right, &*b.right))
    }

    /// A chain of comparisons, where every operand is a `str`, or every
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
        if let ([op @ (ast::CmpOp::Is | ast::CmpOp::IsNot)], [left, right]) =
            (&*c.ops, &*c.operands)
        {
            let is = match (left, right) {
                (ast::Expr::NoneLiteral(_), value) | (value, ast::Expr::NoneLiteral(_)) => {
                    let mut value = self.expr(value)?;
                    // A place that changed after the test of its type may
                    // be `None` now.
                    let result = value.result_mut();
                    if let Expr::Expect { value, .. } = result {
                        *result = std::mem::replace(value, Expr::None);
                    }
                    Expr::IsNone(Box::new(value))
                }
                _ => {
                    // A value that the checker narrows to `None` has no
                    // reference, and gets the null of the other class.
                    let reference =
                        |node: &ast::Expr, value: Expr, other: Rep| match (value.rep(), other) {
                            (rep, _) if rep.class().is_some() || rep.func().is_some() => {
                                Some(value)
                            }
                            (Rep::Uniform, other)
                                if self.always_object(node) || self.never_shared(other) =>
                            {
                                Some(value)
                            }
                            (Rep::None, Rep::Object(class) | Rep::ObjectOrNone(class)) => {
                                self.coerce(value, Rep::ObjectOrNone(class))
                            }
                            _ => None,
                        };
                    let (left_value, right_value) = (self.expr(left)?, self.expr(right)?);
                    // `NotImplemented` is no other value, so a uniform value
                    // is it when it is the same reference.
                    // A member of an `IntEnum` or of a `StrEnum` is an object
                    // of its own, and so is the value on the other side when
                    // it is the member.
                    let member = |node: &ast::Expr| {
                        expr_shape(self.model(), node)
                            .is_some_and(|shape| self.primitive_enum_of(&shape).is_some())
                    };
                    // `True` and `False` are two objects, each with one
                    // boxed value.
                    let fixed = [&left_value, &right_value].iter().any(|value| {
                        matches!(value, Expr::NotImplemented) || value.rep() == Rep::Bool
                    }) || member(left)
                        || member(right);
                    let needs_test =
                        !fixed && self.is_needs_test([(left, &left_value), (right, &right_value)]);
                    let pair = if fixed || needs_test {
                        let uniform = |value| self.coerce(value, Rep::Uniform);
                        uniform(left_value).zip(uniform(right_value))
                    } else {
                        let (left_rep, right_rep) = (left_value.rep(), right_value.rep());
                        reference(left, left_value, right_rep).zip(reference(
                            right,
                            right_value,
                            left_rep,
                        ))
                    };
                    let (left, right) = pair
                        .ok_or_else(|| unsupported(c, "is between values that are not objects"))?;
                    // An adapter is the function that it calls, as the
                    // checker sees one value where the code has two. A
                    // `fixed` side is no function.
                    let may_be_func = |rep: Rep| rep.func().is_some() || rep == Rep::Uniform;
                    // The class `str` as a function is an adapter too.
                    let may_be_class = |rep: Rep| {
                        may_be_func(rep)
                            || rep.class().is_some_and(|class| self.is_type_copy(class))
                    };
                    let (l, r) = (left.rep(), right.rep());
                    if needs_test {
                        self.uniform_is(left, right, self.site(c.range()))
                    } else if !fixed
                        && (may_be_func(l) && may_be_class(r) || may_be_class(l) && may_be_func(r))
                    {
                        let unwrap = |value| {
                            let value = self.coerce(value, Rep::Uniform).expect("a uniform value");
                            Expr::Unwrap(Box::new(value))
                        };
                        Expr::Is(Box::new(unwrap(left)), Box::new(unwrap(right)))
                    } else {
                        Expr::Is(Box::new(left), Box::new(right))
                    }
                }
            };
            return Ok(match op {
                ast::CmpOp::Is => is,
                _ => Expr::Not(Box::new(is)),
            });
        }
        if let ([op @ (ast::CmpOp::In | ast::CmpOp::NotIn)], [left, right]) =
            (&*c.ops, &*c.operands)
        {
            let sub = self.expr(left)?;
            let s = self.container(right)?;
            let is_in = match self.union_reps(&s, right) {
                None => self.contains(c, (sub, left), (s, right))?,
                Some(reps) => {
                    let mut stmts = Vec::new();
                    let sub = self.hold_value(&mut stmts, sub);
                    let is_in = self.by_reps(self.site(c.range()), [(s, reps)], &|[s]| {
                        self.contains(c, (read_held(sub), left), (s, right))
                    })?;
                    Expr::block(stmts, is_in)
                }
            };
            return Ok(match op {
                ast::CmpOp::In => is_in,
                _ => Expr::Not(Box::new(is_in)),
            });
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
                _ => Err(unsupported(c, "a chain of comparisons of this type")),
            }
        })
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
            return self.protocol_op(c, &protocol, args, move |this, ops| {
                let [sub, s] = <[Expr; 2]>::try_from(ops).ok().expect("two operands");
                this.contains(&owned, (sub, &left), (s, &right))
            });
        }
        if let Some(class) = self.tuple_object(s.rep()) {
            return self.tuple_contains(sub, s, (class, self.site(c.range())));
        }
        if self.flag_of(right).is_some() {
            return self.flag_contains((sub, left), (s, right));
        }
        if s.rep() == Rep::Uniform
            && let Some(structure) = self.structure(right)
        {
            if structure.kind == Kind::ItemsView && !self.is_pair(sub.rep()) {
                return Err(unsupported(left, "an argument of this type"));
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
                    args: vec![widen(sub, Rep::Uniform), widen(s, self.self_rep(object))],
                    order: Some(vec![1, 0]),
                    rep: Rep::Bool,
                    site: Some(self.site(c.range())),
                    check: None,
                });
            }
            return self.special_contains(c, sub, s, self.site(c.range()));
        }
        if sub.rep() != Rep::Str || s.rep() != Rep::Str {
            return Err(unsupported(c, "in between values that are not strs"));
        }
        self.prelude_call(c, "str", "is_in", vec![sub, s])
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
            .any(|(lowered, _)| self.holds_tuple(lowered.rep()))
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
                .expect("list_compare takes a comparison of a list");
            let mut operands = operands.into_iter().map(|(lowered, _)| {
                self.coerce(lowered, rep)
                    .expect("the join holds every operand")
            });
            let first = operands.next().expect("a comparison has a first operand");
            return Ok(Expr::Compare(
                Box::new(first),
                ops.into_iter().zip(operands).collect(),
            ));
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
            let mut operands = operands.into_iter().map(|(lowered, _)| {
                self.coerce(lowered, rep)
                    .expect("a uniform value holds a function")
            });
            let first = operands.next().expect("a comparison has a first operand");
            return Ok(Expr::Compare(
                Box::new(first),
                ops.into_iter().zip(operands).collect(),
            ));
        }
        // A union compares by the types of its values, which the module
        // tests when it runs.
        let union = |(lowered, _): &(Expr, _)| {
            matches!(lowered.rep(), Rep::None | Rep::StrOrNone | Rep::Uniform)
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
            let mut operands = operands.into_iter().map(|(lowered, _)| {
                self.coerce(lowered, Rep::Uniform)
                    .expect("a uniform value holds any value")
            });
            let first = operands.next().expect("a comparison has a first operand");
            return Ok(Expr::Compare(
                Box::new(first),
                ops.into_iter().zip(operands).collect(),
            ));
        }
        let is_str = |(lowered, _): &(Expr, _)| lowered.rep() == Rep::Str;
        let is_float = |(lowered, _): &(Expr, _)| lowered.rep() == Rep::Float;
        let mut operands = if operands.iter().any(is_float) && !operands.iter().any(is_str) {
            operands
                .into_iter()
                .map(|(lowered, operand)| float_value(lowered, operand))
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
        }
        .into_iter();
        let first = operands.next().expect("a comparison has a first operand");
        Ok(Expr::Compare(
            Box::new(first),
            ops.into_iter().zip(operands).collect(),
        ))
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

    /// Returns `true` if a value of `rep` is a `str`, a list or a tuple,
    /// which `*` repeats, `false` otherwise.
    fn is_sequence(&self, rep: Rep) -> bool {
        rep == Rep::Str || self.list_class(rep).is_some() || self.tuple_object(rep).is_some()
    }

    /// `left * right` of `node`, where one operand is a `str`, a list or a
    /// tuple, and the other an object of a class with `__index__`, which
    /// gives the count of the repetition after both operands run. CPython
    /// calls the `__mul__` or the `__rmul__` of the object first, which the
    /// checker does not see, so a class of the object with one of them is
    /// unsupported.
    fn index_repeat(
        &self,
        node: &impl Ranged,
        augmented: bool,
        (left, left_node): (Expr, &ast::Expr),
        (right, right_node): (Expr, &ast::Expr),
    ) -> Result<Expr, Error> {
        let count_left = self.indexes(left.rep());
        let count = if count_left { &left } else { &right };
        let class = count.rep().class().expect("an object");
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
        let site = self.site(node.range());
        let op = (ast::Operator::Mult, augmented);
        if !count_left {
            let count = self.index_of(right, site);
            return self.binary(node, op, (left, left_node), (count, right_node));
        }
        // The count on the left gives its `int` after the right operand runs.
        let mut stmts = Vec::new();
        let left = read_held(self.hold_value(&mut stmts, left));
        let right = read_held(self.hold_value(&mut stmts, right));
        let count = self.index_of(left, site);
        let value = self.binary(node, op, (count, left_node), (right, right_node))?;
        Ok(Expr::Block {
            stmts,
            value: Box::new(value),
        })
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
            && (self.indexes(left.rep()) && self.is_sequence(right.rep())
                || self.is_sequence(left.rep()) && self.indexes(right.rep()))
        {
            return self.index_repeat(node, augmented, (left, left_node), (right, right_node));
        }
        if self.tuple_object(left.rep()).is_some() || self.tuple_object(right.rep()).is_some() {
            return self.tuple_binary(node, op, (left, left_node), (right, right_node));
        }
        if left.rep().class().is_some() || right.rep().class().is_some() {
            return self.special_arith(node, (op, augmented), left, right);
        }
        if left.rep() == Rep::Uniform || right.rep() == Rep::Uniform {
            return self.number_arith(node, op, (left, left_node), (right, right_node));
        }
        match (op, left.rep(), right.rep()) {
            (ast::Operator::Add, Rep::Str, Rep::Str) => {
                return Ok(Expr::Concat {
                    left: Box::new(left),
                    right: Box::new(right),
                    site: self.site(node.range()),
                });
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
            return Ok(Expr::Div {
                op: DivOp::True { ints: !floats },
                left: Box::new(float_value(left, left_node)?),
                right: Box::new(float_value(right, right_node)?),
                site: self.site(node.range()),
            });
        }
        if op == ast::Operator::Pow && !floats {
            return self.int_power(node, (left, left_node), (right, right_node));
        }
        if op == ast::Operator::Pow && floats {
            return Ok(Expr::FloatPow {
                left: Box::new(float_value(left, left_node)?),
                right: Box::new(float_value(right, right_node)?),
                site: self.site(node.range()),
            });
        }
        let op = arith_op(op).ok_or_else(|| unsupported(node, "this operator"))?;
        if floats {
            let left = Box::new(float_value(left, left_node)?);
            let right = Box::new(float_value(right, right_node)?);
            let float_op = match op {
                ArithOp::Add => FloatOp::Add,
                ArithOp::Sub => FloatOp::Sub,
                ArithOp::Mul => FloatOp::Mul,
                ArithOp::LShift | ArithOp::RShift => {
                    return Err(unsupported(node, "this operator"));
                }
                ArithOp::FloorDiv | ArithOp::Mod => {
                    return Ok(Expr::Div {
                        op: if op == ArithOp::Mod {
                            DivOp::Mod
                        } else {
                            DivOp::Floor
                        },
                        left,
                        right,
                        site: self.site(node.range()),
                    });
                }
            };
            return Ok(Expr::FloatArith {
                op: float_op,
                left,
                right,
            });
        }
        Ok(Expr::Arith {
            op,
            left: Box::new(self.int_value(left, left_node)?),
            right: Box::new(self.int_value(right, right_node)?),
            site: self.site(node.range()),
        })
    }

    /// The operator `op` of `node` with an operand of `int | float`, which
    /// the module `number` of the prelude gives. A `float` on the other
    /// side makes the operator one of `float`.
    fn number_arith(
        &self,
        node: &impl Ranged,
        op: ast::Operator,
        (left, left_node): (Expr, &ast::Expr),
        (right, right_node): (Expr, &ast::Expr),
    ) -> Result<Expr, Error> {
        for (value, operand) in [(&left, left_node), (&right, right_node)] {
            if value.rep() == Rep::Uniform && !self.is_number_union(operand) {
                return Err(unsupported(node, "this operator on a union"));
            }
        }
        if left.rep() == Rep::Float || right.rep() == Rep::Float {
            let float = |value: Expr| match value.rep() {
                Rep::Uniform => self.prelude_call(node, "number", "as_float", vec![value]),
                _ => Ok(value),
            };
            let (left, right) = (float(left)?, float(right)?);
            return self.binary(node, (op, false), (left, left_node), (right, right_node));
        }
        let name = match op {
            ast::Operator::Add => "add",
            ast::Operator::Sub => "sub",
            ast::Operator::Mult => "mul",
            ast::Operator::Div => "truediv",
            ast::Operator::FloorDiv => "floordiv",
            ast::Operator::Mod => "mod",
            ast::Operator::Pow => "power",
            _ => return Err(unsupported(node, "this operator on a union")),
        };
        let uniform = |value: Expr, operand: &ast::Expr| match value.rep() {
            Rep::Uniform => Ok(value),
            _ => Ok(self
                .coerce(self.int_value(value, operand)?, Rep::Uniform)
                .expect("an int in a union")),
        };
        let right = if op == ast::Operator::Pow {
            self.int_value(right, right_node)?
        } else {
            uniform(right, right_node)?
        };
        self.prelude_call(node, "number", name, vec![uniform(left, left_node)?, right])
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
                else_: Box::new(widen(raise, Rep::Uniform)),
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
        (left, left_node): (Expr, &impl Ranged),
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
        if negative == Some(true) {
            return Ok(Expr::FloatPow {
                left: Box::new(float_value(left, left_node)?),
                right: Box::new(float_value(right, right_node)?),
                site: self.site(node.range()),
            });
        }
        let base = int_of(left, left_node)?;
        let exp = self.int_value(right, right_node)?;
        if negative == Some(false) {
            return Ok(Expr::IntPow {
                base: Box::new(base),
                exp: Box::new(exp),
                site: self.site(node.range()),
            });
        }
        self.prelude_call(node, "int", "power", vec![base, exp])
    }

    pub(super) fn unary(&self, u: &ast::ExprUnaryOp) -> Result<Expr, Error> {
        match (u.op, &*u.operand) {
            // The literal alone may not fit, as in `-1073741824`.
            (
                ast::UnaryOp::USub,
                ast::Expr::NumberLiteral(ast::ExprNumberLiteral {
                    value: ast::Number::Int(i),
                    ..
                }),
            ) => int_literal(u, i.as_i64().map(|i| -i)),
            (ast::UnaryOp::Not, _) => Ok(Expr::Not(Box::new(self.value_truth(&u.operand, u)?))),
            _ => {
                let lowered = self.expr(&u.operand)?;
                let plain = |lowered| {
                    self.split_operands(u, [(lowered, &u.operand)], &|[value]| {
                        self.unary_on(u, value)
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
    fn unary_on(&self, u: &ast::ExprUnaryOp, lowered: Expr) -> Result<Expr, Error> {
        let operand = &*u.operand;
        if let Some(protocol) = self.protocol_value(&lowered, operand) {
            let ret = self.result_rep(u)?;
            return self.protocol_unary(u, &protocol, (lowered, ret), |this, u, operand| {
                this.unary_on(u, operand)
            });
        }
        match u.op {
            ast::UnaryOp::USub => {
                if lowered.rep().class().is_some() {
                    return self.special_unary(u, "__neg__", lowered);
                }
                if lowered.rep() == Rep::Uniform {
                    if !self.is_number_union(operand) {
                        return Err(unsupported(u, "this operator on a union"));
                    }
                    return self.prelude_call(u, "number", "neg", vec![lowered]);
                }
                if lowered.rep() == Rep::Float {
                    return Ok(Expr::FloatNeg(Box::new(lowered)));
                }
                Ok(Expr::Arith {
                    op: ArithOp::Sub,
                    left: Box::new(Expr::Int(0)),
                    right: Box::new(self.int_value(lowered, operand)?),
                    site: self.site(u.range()),
                })
            }
            ast::UnaryOp::UAdd => {
                if lowered.rep().class().is_some() {
                    return self.special_unary(u, "__pos__", lowered);
                }
                if lowered.rep() == Rep::Float {
                    return Ok(lowered);
                }
                if lowered.rep() == Rep::Uniform {
                    if !self.is_number_union(operand) {
                        return Err(unsupported(u, "this operator on a union"));
                    }
                    return Ok(lowered);
                }
                self.int_value(lowered, operand)
            }
            ast::UnaryOp::Not => unreachable!("not takes the truth of its operand"),
            // `~n` is `-n - 1`, which fits in 31 bits for each `int`.
            ast::UnaryOp::Invert => {
                if let Some(class) = self.flag_of(operand) {
                    return self.flag_invert(u, class, (lowered, operand));
                }
                if lowered.rep().class().is_some() {
                    return self.special_unary(u, "__invert__", lowered);
                }
                Ok(Expr::Bits {
                    op: BitOp::Xor,
                    left: Box::new(self.int_value(lowered, operand)?),
                    right: Box::new(Expr::Int(-1)),
                    rep: Rep::Int,
                })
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
    use crate::lower::class::declare::COMPILED_SPECIAL;
    use crate::lower::special::order_methods;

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

    /// A class may define each method that an operator calls, so the list
    /// of the class has every name of the tables of the operators.
    #[test]
    fn compiled_special_has_each_method_of_an_operator() {
        let operators = OPERATORS;
        let orders = [
            CmpOp::Eq,
            CmpOp::Ne,
            CmpOp::Lt,
            CmpOp::Le,
            CmpOp::Gt,
            CmpOp::Ge,
        ];
        let names = operators
            .into_iter()
            .map(arith_methods)
            .chain(orders.into_iter().filter_map(order_methods))
            .flat_map(|(name, reflected)| [name, reflected])
            .chain(operators.into_iter().map(inplace_method));
        for name in names {
            assert!(COMPILED_SPECIAL.contains(&name), "{name}");
        }
    }
}
