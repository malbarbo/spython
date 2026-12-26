//! The constants of the optimizer of the AST of CPython 3.13, which folds
//! an operator on constants into a constant before the code runs, as
//! `Python/ast_opt.c` does. A display of a `set` of more than two items
//! that are all constants then becomes a `frozenset`, whose items the
//! code puts in an empty `set`, and the table of that `set` has another
//! order than the table of a `set` that takes the items one by one.

use ruff_python_ast as ast;

/// The most bits of an `int` that the optimizer makes, `MAX_INT_SIZE`.
const MAX_INT_BITS: u32 = 128;
/// The most items of a tuple that the optimizer makes, `MAX_COLLECTION_SIZE`.
const MAX_ITEMS: usize = 256;
/// The most code points of a `str`, or bytes of a `bytes`, that the
/// optimizer makes, `MAX_STR_SIZE`.
const MAX_STR: usize = 4096;

/// A constant of the optimizer. An `int` beyond 127 bits has no constant
/// here, and a program with one stops before the constant matters.
#[derive(Clone)]
enum Constant {
    Int(i128),
    Bool(bool),
    Float(f64),
    Complex,
    Str(Vec<char>),
    Bytes(Vec<u8>),
    None,
    Ellipsis,
    Tuple(Vec<Constant>),
}

/// Returns `true` if the optimizer of CPython folds `expr` into a
/// constant, `false` otherwise.
pub(crate) fn is_constant(expr: &ast::Expr) -> bool {
    constant(expr).is_some()
}

/// The constant of `expr`, and `None` when the optimizer leaves it as it
/// is. An operator that raises leaves the expression.
fn constant(expr: &ast::Expr) -> Option<Constant> {
    match expr {
        ast::Expr::NumberLiteral(n) => match &n.value {
            ast::Number::Int(i) => i.as_i64().map(|i| Constant::Int(i128::from(i))),
            ast::Number::Float(x) => Some(Constant::Float(*x)),
            ast::Number::Complex { .. } => Some(Constant::Complex),
        },
        ast::Expr::StringLiteral(s) => Some(Constant::Str(s.value.to_str().chars().collect())),
        ast::Expr::BytesLiteral(b) => Some(Constant::Bytes(b.value.bytes().collect())),
        ast::Expr::BooleanLiteral(b) => Some(Constant::Bool(b.value)),
        ast::Expr::NoneLiteral(_) => Some(Constant::None),
        ast::Expr::EllipsisLiteral(_) => Some(Constant::Ellipsis),
        // The optimizer runs without `-O`.
        ast::Expr::Name(name) if name.id.as_str() == "__debug__" => Some(Constant::Bool(true)),
        ast::Expr::Tuple(tuple) => tuple
            .elts
            .iter()
            .map(constant)
            .collect::<Option<_>>()
            .map(Constant::Tuple),
        ast::Expr::UnaryOp(u) => unary(u.op, constant(&u.operand)?),
        ast::Expr::BinOp(b) => binary(b.op, constant(&b.left)?, constant(&b.right)?),
        ast::Expr::Subscript(sub) => item(constant(&sub.value)?, constant(&sub.slice)?),
        _ => None,
    }
}

/// A number of the optimizer, with a `bool` as the `int` it is.
enum Number {
    Int(i128),
    Float(f64),
    Complex,
}

impl Constant {
    fn number(&self) -> Option<Number> {
        match self {
            Constant::Int(i) => Some(Number::Int(*i)),
            Constant::Bool(b) => Some(Number::Int(i128::from(*b))),
            Constant::Float(x) => Some(Number::Float(*x)),
            Constant::Complex => Some(Number::Complex),
            _ => None,
        }
    }

    fn int(&self) -> Option<i128> {
        match self.number()? {
            Number::Int(i) => Some(i),
            Number::Float(_) | Number::Complex => None,
        }
    }

    /// The length of a `str`, a `bytes` or a tuple.
    fn len(&self) -> Option<usize> {
        match self {
            Constant::Str(s) => Some(s.len()),
            Constant::Bytes(b) => Some(b.len()),
            Constant::Tuple(items) => Some(items.len()),
            _ => None,
        }
    }

    fn truth(&self) -> bool {
        match self {
            Constant::Int(i) => *i != 0,
            Constant::Bool(b) => *b,
            Constant::Float(x) => *x != 0.0,
            Constant::Complex | Constant::Ellipsis => true,
            Constant::Str(s) => !s.is_empty(),
            Constant::Bytes(b) => !b.is_empty(),
            Constant::Tuple(items) => !items.is_empty(),
            Constant::None => false,
        }
    }
}

/// The number of bits of the magnitude of `i`, `_PyLong_NumBits`.
fn bits(i: i128) -> u32 {
    128 - i.unsigned_abs().leading_zeros()
}

fn unary(op: ast::UnaryOp, operand: Constant) -> Option<Constant> {
    match op {
        ast::UnaryOp::Not => Some(Constant::Bool(!operand.truth())),
        ast::UnaryOp::USub => match operand.number()? {
            Number::Int(i) => i.checked_neg().map(Constant::Int),
            Number::Float(x) => Some(Constant::Float(-x)),
            Number::Complex => Some(Constant::Complex),
        },
        ast::UnaryOp::UAdd => match operand.number()? {
            Number::Int(i) => Some(Constant::Int(i)),
            Number::Float(x) => Some(Constant::Float(x)),
            Number::Complex => Some(Constant::Complex),
        },
        ast::UnaryOp::Invert => operand.int().map(|i| Constant::Int(!i)),
    }
}

/// `left op right`, and `None` when the operator raises or the optimizer
/// refuses a result that may be too large.
fn binary(op: ast::Operator, left: Constant, right: Constant) -> Option<Constant> {
    match op {
        ast::Operator::Add => match (&left, &right) {
            (Constant::Str(a), Constant::Str(b)) => Some(Constant::Str([&a[..], b].concat())),
            (Constant::Bytes(a), Constant::Bytes(b)) => Some(Constant::Bytes([&a[..], b].concat())),
            (Constant::Tuple(a), Constant::Tuple(b)) => Some(Constant::Tuple([&a[..], b].concat())),
            _ => arith(&left, &right, i128::checked_add, |a, b| a + b),
        },
        ast::Operator::Sub => arith(&left, &right, i128::checked_sub, |a, b| a - b),
        ast::Operator::Mult => multiply(left, right),
        ast::Operator::Div => match (left.number()?, right.number()?) {
            (_, Number::Int(0)) => None,
            (_, Number::Float(0.0)) => None,
            (Number::Complex, _) | (_, Number::Complex) => Some(Constant::Complex),
            (a, b) => Some(Constant::Float(float(&a)? / float(&b)?)),
        },
        ast::Operator::FloorDiv => floor(&left, &right, false),
        // The optimizer leaves the format of a `str` or a `bytes`.
        ast::Operator::Mod => match left {
            Constant::Str(_) | Constant::Bytes(_) => None,
            _ => floor(&left, &right, true),
        },
        ast::Operator::Pow => power(&left, &right),
        ast::Operator::LShift => {
            let (a, b) = (left.int()?, right.int()?);
            if b < 0 {
                return None;
            }
            if a == 0 {
                return Some(Constant::Int(0));
            }
            if b != 0 {
                let b = u32::try_from(b).ok()?;
                if b > MAX_INT_BITS || bits(a) > MAX_INT_BITS - b {
                    return None;
                }
            }
            a.checked_shl(u32::try_from(b).ok()?).map(Constant::Int)
        }
        ast::Operator::RShift => {
            let (a, b) = (left.int()?, right.int()?);
            let b = u32::try_from(b).ok()?;
            Some(Constant::Int(a >> b.min(127)))
        }
        ast::Operator::BitAnd | ast::Operator::BitOr | ast::Operator::BitXor => {
            let (a, b) = (left.int()?, right.int()?);
            let value = match op {
                ast::Operator::BitAnd => a & b,
                ast::Operator::BitOr => a | b,
                _ => a ^ b,
            };
            Some(match (left, right) {
                (Constant::Bool(_), Constant::Bool(_)) => Constant::Bool(value != 0),
                _ => Constant::Int(value),
            })
        }
        ast::Operator::MatMult => None,
    }
}

/// The `float` of a number that is not complex.
fn float(n: &Number) -> Option<f64> {
    match n {
        // A constant `int` has at most 127 bits, which a `float` holds.
        #[expect(clippy::cast_precision_loss)]
        Number::Int(i) => Some(*i as f64),
        Number::Float(x) => Some(*x),
        Number::Complex => None,
    }
}

/// `left op right` of two numbers, with `int` for two `int`s, which `int`
/// gives, `float` when one is a `float`, which `float` gives, and complex
/// when one is complex.
fn arith(
    left: &Constant,
    right: &Constant,
    int: fn(i128, i128) -> Option<i128>,
    float_op: fn(f64, f64) -> f64,
) -> Option<Constant> {
    match (left.number()?, right.number()?) {
        (Number::Int(a), Number::Int(b)) => int(a, b).map(Constant::Int),
        (Number::Complex, _) | (_, Number::Complex) => Some(Constant::Complex),
        (a, b) => Some(Constant::Float(float_op(float(&a)?, float(&b)?))),
    }
}

/// `left * right`, as `safe_multiply` gives it.
fn multiply(left: Constant, right: Constant) -> Option<Constant> {
    if let (Some(a), Some(b)) = (left.int(), right.int()) {
        if a != 0 && b != 0 && bits(a) + bits(b) > MAX_INT_BITS {
            return None;
        }
        return a.checked_mul(b).map(Constant::Int);
    }
    let (count, sequence) = match (left.int(), right.int()) {
        (Some(count), None) if right.len().is_some() => (count, right),
        (None, Some(count)) if left.len().is_some() => (count, left),
        _ => return arith(&left, &right, i128::checked_mul, |a, b| a * b),
    };
    let size = sequence.len().expect("a sequence");
    let most = if let Constant::Tuple(_) = sequence {
        MAX_ITEMS
    } else {
        MAX_STR
    };
    if size > 0 && (count < 0 || count > i128::try_from(most / size).ok()?) {
        return None;
    }
    let count = usize::try_from(count.max(0)).ok()?;
    Some(match sequence {
        Constant::Str(s) => Constant::Str(s.repeat(count)),
        Constant::Bytes(b) => Constant::Bytes(b.repeat(count)),
        Constant::Tuple(items) => {
            Constant::Tuple(std::iter::repeat_n(items, count).flatten().collect())
        }
        _ => unreachable!("a sequence"),
    })
}

/// `left // right`, or `left % right` when `modulo` is `true`. A zero on
/// the right raises, and so does a complex number.
fn floor(left: &Constant, right: &Constant, modulo: bool) -> Option<Constant> {
    match (left.number()?, right.number()?) {
        (_, Number::Int(0)) | (Number::Complex, _) | (_, Number::Complex) => None,
        (_, Number::Float(0.0)) => None,
        (Number::Int(a), Number::Int(b)) => {
            let quotient = a.checked_div_euclid(b)?;
            // Floor division rounds down, and the remainder has the sign of
            // the divisor.
            let quotient = if b < 0 && a.checked_rem_euclid(b)? != 0 {
                quotient - 1
            } else {
                quotient
            };
            if modulo {
                a.checked_sub(quotient.checked_mul(b)?).map(Constant::Int)
            } else {
                Some(Constant::Int(quotient))
            }
        }
        (a, b) => {
            let (x, y) = (float(&a)?, float(&b)?);
            Some(Constant::Float(if modulo {
                x - (x / y).floor() * y
            } else {
                (x / y).floor()
            }))
        }
    }
}

/// `left ** right`, as `safe_power` gives it. A zero to a negative power
/// raises, and so does a `float` result that overflows.
fn power(left: &Constant, right: &Constant) -> Option<Constant> {
    match (left.number()?, right.number()?) {
        (Number::Int(a), Number::Int(b)) => {
            if a != 0 && b > 0 && i128::from(bits(a)) > i128::from(MAX_INT_BITS) / b {
                return None;
            }
            if b < 0 {
                let (x, y) = (float(&Number::Int(a))?, float(&Number::Int(b))?);
                return (a != 0).then_some(Constant::Float(x.powf(y)));
            }
            a.checked_pow(u32::try_from(b).ok()?).map(Constant::Int)
        }
        (Number::Complex, _) | (_, Number::Complex) => Some(Constant::Complex),
        (a, b) => {
            let (x, y) = (float(&a)?, float(&b)?);
            if x == 0.0 && y < 0.0 {
                return None;
            }
            // A negative base to a fractional power gives a complex number.
            if x < 0.0 && y.fract() != 0.0 && y.is_finite() {
                return Some(Constant::Complex);
            }
            let z = x.powf(y);
            (z.is_finite() || !x.is_finite() || !y.is_finite()).then_some(Constant::Float(z))
        }
    }
}

/// `value[index]` of a `str`, a `bytes` or a tuple at an `int`.
fn item(value: Constant, index: Constant) -> Option<Constant> {
    let index = index.int()?;
    let len = i128::try_from(value.len()?).ok()?;
    let at = if index < 0 { index + len } else { index };
    let at = usize::try_from(at).ok().filter(|_| at < len)?;
    match value {
        Constant::Str(s) => Some(Constant::Str(vec![*s.get(at)?])),
        Constant::Bytes(b) => Some(Constant::Int(i128::from(*b.get(at)?))),
        Constant::Tuple(items) => items.into_iter().nth(at),
        _ => None,
    }
}
