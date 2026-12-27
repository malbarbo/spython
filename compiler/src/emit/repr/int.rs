//! The representations of `int`.

use std::collections::BTreeMap;

use wasm_encoder::{BlockType, ConstExpr, ValType};

use super::str::StrRepr;
use crate::cpython::{
    Class, DIVISION_BY_ZERO, INFINITY_TO_INT, MODULO_BY_ZERO, Message, NAN_TO_INT, NEGATIVE_K,
    NEGATIVE_N, NEGATIVE_SHIFT,
};
use crate::emit::module::{FuncIdx, FuncState, Ins, ModuleState};
use crate::emit::runtime::exc::Exceptions;
use crate::ir::{ArithOp, BitOp, Choice, CmpOp, INT_MAX, INT_MIN};

pub(super) enum IntRepr {
    /// An `i32` that holds 31 bits. A result outside 31 bits raises an
    /// error, so a value never wraps.
    I31 {
        /// `(func (param i32 i32) (result i32))` for `+`, `-`, `*`, `//`
        /// and `%`.
        add: FuncIdx,
        sub: FuncIdx,
        mul: FuncIdx,
        floor_div: FuncIdx,
        modulo: FuncIdx,
        /// `(func (param i64) (result i32))`, which raises an error when
        /// the value does not fit in 31 bits.
        check: FuncIdx,
        /// `(func (param f64) (result i32))` for `int` of a `float`, which
        /// the module gets at the first use.
        convert_f64: Option<FuncIdx>,
        round: Option<FuncIdx>,
        /// `(func (param i64 i32) (result i64))` for a step of `math.gcd`,
        /// which the module gets at the first use. The `gcd` of the least
        /// `int` and 0 does not fit in 31 bits, so it is an `i64` until the
        /// last step.
        gcd: Option<FuncIdx>,
        /// `(func (param i64 i32) (result i64))` for a step of `math.lcm`,
        /// which the module gets at the first use. An `lcm` that does not
        /// fit in 31 bits stays above `INT_MAX`, but not at its value, so
        /// that it fits in an `i64`.
        lcm: Option<FuncIdx>,
        /// `(func (param i64) (result i32))` for the end of `math.lcm`.
        lcm_end: Option<FuncIdx>,
        /// `(func (param i32 i32) (result i32))` for `math.comb` and
        /// `math.perm`, which the module gets at the first use.
        chooses: BTreeMap<Choice, FuncIdx>,
        /// `(func (param i32 i32) (result i32))` for `**`, which the module
        /// gets at the first use.
        pow: Option<FuncIdx>,
        /// `(func (param i32 i32) (result i32))` for `<<` and `>>`, which
        /// the module gets at the first use.
        lshift: Option<FuncIdx>,
        rshift: Option<FuncIdx>,
    },
}

impl IntRepr {
    pub fn i31(m: &mut ModuleState, str: &mut StrRepr, exc: &Exceptions) -> Self {
        let overflow = add_overflow(m, str, exc);
        let check = add_check(m, overflow);
        IntRepr::I31 {
            add: add_arith(m, check, |f| {
                f.ins().i64_add();
            }),
            sub: add_arith(m, check, |f| {
                f.ins().i64_sub();
            }),
            mul: add_arith(m, check, |f| {
                f.ins().i64_mul();
            }),
            floor_div: add_floor_div(m, str, exc, check),
            modulo: add_modulo(m, str, exc),
            check,
            convert_f64: None,
            round: None,
            gcd: None,
            lcm: None,
            lcm_end: None,
            chooses: BTreeMap::new(),
            pow: None,
            lshift: None,
            rshift: None,
        }
    }

    pub fn val_type(&self) -> ValType {
        match self {
            IntRepr::I31 { .. } => ValType::I32,
        }
    }

    /// The value of a field of an `int` that has no value.
    pub fn absent(&self) -> i32 {
        match self {
            // The value is outside 31 bits.
            IntRepr::I31 { .. } => i32::MIN,
        }
    }

    /// The initial value of a global that holds an `int`.
    pub fn global_init(&self) -> ConstExpr {
        match self {
            IntRepr::I31 { .. } => ConstExpr::i32_const(0),
        }
    }

    /// Adds to the code that `_start` runs first the push of `value`.
    pub fn init_literal(&self, ins: &mut Ins, value: i32) {
        match self {
            IntRepr::I31 { .. } => {
                ins.i32_const(value);
            }
        }
    }

    pub fn literal(&self, f: &mut FuncState, value: i32) {
        match self {
            IntRepr::I31 { .. } => {
                f.ins().i32_const(value);
            }
        }
    }

    /// Pops a `bool` and pushes it as an `int`.
    pub fn bool_as_int(&self, _f: &mut FuncState) {
        match self {
            // A `bool` is already the `i32` 0 or 1.
            IntRepr::I31 { .. } => {}
        }
    }

    /// Pops an `i32` without sign, the length of a value, and pushes it as
    /// an `int`.
    pub fn len_as_int(&self, f: &mut FuncState) {
        match self {
            IntRepr::I31 { check, .. } => {
                f.ins().i64_extend_i32_u().call(*check);
            }
        }
    }

    /// Pops an `i64` and pushes it as an `int`, which the `check` stops
    /// outside 31 bits.
    pub fn i64_as_int(&self, f: &mut FuncState) {
        match self {
            IntRepr::I31 { check, .. } => {
                f.ins().call(*check);
            }
        }
    }

    /// Pops an `i32` that fits in an `int` and pushes it as an `int`.
    pub fn small_as_int(&self, _f: &mut FuncState) {
        match self {
            IntRepr::I31 { .. } => {}
        }
    }

    /// Pops an `int` and pushes it as an `i32`.
    pub fn as_i32(&self, _f: &mut FuncState) {
        match self {
            IntRepr::I31 { .. } => {}
        }
    }

    /// Pops an `f64` and pushes it as an `int`, without the fraction. A
    /// value outside 31 bits raises `OverflowError`, which a conversion
    /// may raise in Python, as the conversion of an infinity does.
    pub fn convert_f64(
        &mut self,
        m: &mut ModuleState,
        f: &mut FuncState,
        str: &mut StrRepr,
        exc: &Exceptions,
    ) {
        match self {
            IntRepr::I31 { convert_f64, .. } => {
                let func = *convert_f64.get_or_insert_with(|| add_convert_f64(m, str, exc));
                f.ins().call(func);
            }
        }
    }

    /// Pops two `int`s and pushes the result of `op`.
    pub fn arith(
        &mut self,
        m: &mut ModuleState,
        f: &mut FuncState,
        str: &mut StrRepr,
        exc: &Exceptions,
        op: ArithOp,
    ) {
        match self {
            IntRepr::I31 {
                add,
                sub,
                mul,
                floor_div,
                modulo,
                lshift,
                rshift,
                ..
            } => {
                let func = match op {
                    ArithOp::Add => *add,
                    ArithOp::Sub => *sub,
                    ArithOp::Mul => *mul,
                    ArithOp::FloorDiv => *floor_div,
                    ArithOp::Mod => *modulo,
                    ArithOp::LShift => *lshift.get_or_insert_with(|| add_lshift(m, str, exc)),
                    ArithOp::RShift => *rshift.get_or_insert_with(|| add_rshift(m, str, exc)),
                };
                f.ins().call(func);
            }
        }
    }

    /// Pops two `int`s, or two `bool`s, and pushes the result of `op`.
    pub fn bits(&self, f: &mut FuncState, op: BitOp) {
        match self {
            IntRepr::I31 { .. } => {
                let mut ins = f.ins();
                match op {
                    BitOp::And => ins.i32_and(),
                    BitOp::Or => ins.i32_or(),
                    BitOp::Xor => ins.i32_xor(),
                };
            }
        }
    }

    /// Pops an `int` and pushes its absolute value, which the `check` of
    /// `-1073741824` stops.
    pub fn abs(&self, f: &mut FuncState) {
        match self {
            IntRepr::I31 { check, .. } => {
                let v = f.temp(ValType::I64);
                f.ins()
                    .i64_extend_i32_s()
                    .local_set(v)
                    .i64_const(0)
                    .local_get(v)
                    .i64_sub()
                    .local_get(v)
                    .local_get(v)
                    .i64_const(0)
                    .i64_lt_s()
                    .select()
                    .call(*check);
                f.free(v);
            }
        }
    }

    /// Pops `a`, `b` and `m` and pushes `a * b % m`. The rest of an `i64`
    /// takes the sign of the dividend, and `%` the sign of `m`, so `m`
    /// goes back into a rest that is not 0 when the two signs differ.
    pub fn mul_mod(&self, f: &mut FuncState) {
        match self {
            IntRepr::I31 { .. } => {
                let (b, m, r) = (
                    f.temp(ValType::I32),
                    f.temp(ValType::I32),
                    f.temp(ValType::I32),
                );
                f.ins()
                    .local_set(m)
                    .local_set(b)
                    .i64_extend_i32_s()
                    .local_get(b)
                    .i64_extend_i32_s()
                    .i64_mul()
                    .local_get(m)
                    .i64_extend_i32_s()
                    .i64_rem_s()
                    .i32_wrap_i64()
                    .local_tee(r)
                    .local_get(m)
                    .i32_const(0)
                    .local_get(r)
                    .i32_const(0)
                    .i32_ne()
                    .local_get(r)
                    .local_get(m)
                    .i32_xor()
                    .i32_const(0)
                    .i32_lt_s()
                    .i32_and()
                    .select()
                    .i32_add();
                f.free(r);
                f.free(m);
                f.free(b);
            }
        }
    }

    /// Pops an `int` and a number of digits, and pushes the `int` rounded
    /// to those digits.
    pub fn round(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        match self {
            IntRepr::I31 { round, check, .. } => {
                let func = *round.get_or_insert_with(|| add_round(m, *check));
                f.ins().call(func);
            }
        }
    }

    pub fn gcd_start(&self, f: &mut FuncState) {
        match self {
            IntRepr::I31 { .. } => {
                f.ins().i64_const(0);
            }
        }
    }

    pub fn gcd_step(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        match self {
            IntRepr::I31 { gcd, .. } => {
                let func = *gcd.get_or_insert_with(|| add_gcd(m));
                f.ins().call(func);
            }
        }
    }

    pub fn gcd_end(&self, f: &mut FuncState) {
        match self {
            IntRepr::I31 { check, .. } => {
                f.ins().call(*check);
            }
        }
    }

    pub fn lcm_start(&self, f: &mut FuncState) {
        match self {
            IntRepr::I31 { .. } => {
                f.ins().i64_const(1);
            }
        }
    }

    pub fn lcm_step(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        match self {
            IntRepr::I31 { gcd, lcm, .. } => {
                let gcd = *gcd.get_or_insert_with(|| add_gcd(m));
                let func = *lcm.get_or_insert_with(|| add_lcm(m, gcd));
                f.ins().call(func);
            }
        }
    }

    pub fn lcm_end(
        &mut self,
        m: &mut ModuleState,
        f: &mut FuncState,
        str: &mut StrRepr,
        exc: &Exceptions,
    ) {
        match self {
            IntRepr::I31 { lcm_end, .. } => {
                let func = *lcm_end.get_or_insert_with(|| add_lcm_end(m, str, exc));
                f.ins().call(func);
            }
        }
    }

    pub fn pow(
        &mut self,
        m: &mut ModuleState,
        f: &mut FuncState,
        str: &mut StrRepr,
        exc: &Exceptions,
    ) {
        match self {
            IntRepr::I31 { pow, .. } => {
                let func = *pow.get_or_insert_with(|| add_pow(m, str, exc));
                f.ins().call(func);
            }
        }
    }

    pub fn choose(
        &mut self,
        m: &mut ModuleState,
        f: &mut FuncState,
        str: &mut StrRepr,
        exc: &Exceptions,
        choice: Choice,
    ) {
        match self {
            IntRepr::I31 { chooses, .. } => {
                let func = *chooses
                    .entry(choice)
                    .or_insert_with(|| add_choose(m, str, exc, choice));
                f.ins().call(func);
            }
        }
    }

    /// Pops two `int`s and pushes the `bool` of `op`.
    pub fn compare(&self, f: &mut FuncState, op: CmpOp) {
        match self {
            IntRepr::I31 { .. } => compare_i32(&mut f.ins(), op),
        }
    }

    /// Pops an `int` and pushes `true` if it is not 0.
    pub fn truth(&self, f: &mut FuncState) {
        match self {
            IntRepr::I31 { .. } => {
                f.ins().i32_const(0).i32_ne();
            }
        }
    }

    /// Pops an `int` and pushes its `str`.
    pub fn str(&self, f: &mut FuncState, str: &StrRepr) {
        match self {
            IntRepr::I31 { .. } => {
                f.ins().i64_extend_i32_s();
                str.decimal(f);
            }
        }
    }

    /// Pops an `int` and writes it to the standard output, as one call of
    /// `write` in CPython.
    pub fn write(&self, f: &mut FuncState, str: &StrRepr) {
        self.str(f, str);
        str.write(f);
    }
}

/// Pops two `i32`s with sign and pushes the `bool` of `op`.
pub(super) fn compare_i32(ins: &mut Ins, op: CmpOp) {
    match op {
        CmpOp::Eq => ins.i32_eq(),
        CmpOp::Ne => ins.i32_ne(),
        CmpOp::Lt => ins.i32_lt_s(),
        CmpOp::Le => ins.i32_le_s(),
        CmpOp::Gt => ins.i32_gt_s(),
        CmpOp::Ge => ins.i32_ge_s(),
    };
}

/// The function of an operator, which runs `op` on the two operands in
/// `i64`, where no result of two 31-bit operands wraps.
fn add_arith(m: &mut ModuleState, check: FuncIdx, op: impl FnOnce(&mut FuncState)) -> FuncIdx {
    let ty = m.func_type(&[ValType::I32, ValType::I32], &[ValType::I32]);
    let mut f = FuncState::new(2);
    let (a, b) = (f.param(0), f.param(1));
    f.ins()
        .local_get(a)
        .i64_extend_i32_s()
        .local_get(b)
        .i64_extend_i32_s();
    op(&mut f);
    f.ins().call(check);
    m.add_func(ty, f.finish())
}

/// Raises `ZeroDivisionError` with `message` when the divisor, the second
/// parameter, is 0.
fn check_divisor(
    m: &mut ModuleState,
    f: &mut FuncState,
    str: &mut StrRepr,
    exc: &Exceptions,
    message: &Message,
) {
    let divisor = f.param(1);
    f.ins().local_get(divisor).i32_eqz();
    f.if_(BlockType::Empty);
    exc.raise(m, str, f, message);
    f.end();
}

/// `//` rounds the quotient down, and the division of `i64` rounds it
/// toward 0. The quotient is one less when the signs differ and the
/// division has a remainder. Only `-1073741824 // -1` leaves 31 bits.
fn add_floor_div(
    m: &mut ModuleState,
    str: &mut StrRepr,
    exc: &Exceptions,
    check: FuncIdx,
) -> FuncIdx {
    let ty = m.func_type(&[ValType::I32, ValType::I32], &[ValType::I32]);
    let mut f = FuncState::new(2);
    let (a, b) = (f.param(0), f.param(1));
    check_divisor(m, &mut f, str, exc, &DIVISION_BY_ZERO);
    f.ins()
        .local_get(a)
        .i64_extend_i32_s()
        .local_get(b)
        .i64_extend_i32_s()
        .i64_div_s()
        .local_get(a)
        .local_get(b)
        .i32_rem_s()
        .i32_const(0)
        .i32_ne()
        .local_get(a)
        .local_get(b)
        .i32_xor()
        .i32_const(0)
        .i32_lt_s()
        .i32_and()
        .i64_extend_i32_u()
        .i64_sub()
        .call(check);
    m.add_func(ty, f.finish())
}

/// `%` takes the sign of the divisor, and the remainder of `i32` takes the
/// sign of the dividend. When the signs differ, the divisor goes back into
/// a remainder that is not 0.
fn add_modulo(m: &mut ModuleState, str: &mut StrRepr, exc: &Exceptions) -> FuncIdx {
    let ty = m.func_type(&[ValType::I32, ValType::I32], &[ValType::I32]);
    let mut f = FuncState::new(2);
    let (a, b) = (f.param(0), f.param(1));
    let r = f.local(ValType::I32);
    check_divisor(m, &mut f, str, exc, &MODULO_BY_ZERO);
    f.ins()
        .local_get(a)
        .local_get(b)
        .i32_rem_s()
        .local_tee(r)
        .local_get(b)
        .i32_const(0)
        .local_get(r)
        .i32_const(0)
        .i32_ne()
        .local_get(r)
        .local_get(b)
        .i32_xor()
        .i32_const(0)
        .i32_lt_s()
        .i32_and()
        .select()
        .i32_add();
    m.add_func(ty, f.finish())
}

/// The function of `int` of an `f64`. The fraction goes before the
/// range check, so `-1073741824.9` gives `-1073741824`.
fn add_convert_f64(m: &mut ModuleState, str: &mut StrRepr, exc: &Exceptions) -> FuncIdx {
    let ty = m.func_type(&[ValType::F64], &[ValType::I32]);
    let mut f = FuncState::new(1);
    let x = f.param(0);
    f.ins().local_get(x).local_get(x).f64_ne();
    f.if_(BlockType::Empty);
    exc.raise(m, str, &mut f, &NAN_TO_INT);
    f.end();
    f.ins()
        .local_get(x)
        .f64_abs()
        .f64_const(f64::INFINITY.into())
        .f64_eq();
    f.if_(BlockType::Empty);
    exc.raise(m, str, &mut f, &INFINITY_TO_INT);
    f.end();
    #[expect(clippy::cast_precision_loss, reason = "31 bits fit in an f64")]
    let (below, above) = ((INT_MIN - 1) as f64, (INT_MAX + 1) as f64);
    f.ins()
        .local_get(x)
        .f64_const(below.into())
        .f64_gt()
        .local_get(x)
        .f64_const(above.into())
        .f64_lt()
        .i32_and();
    f.if_(BlockType::Empty);
    f.ins().local_get(x).i32_trunc_f64_s().return_();
    f.end();
    let text = format!(
        "cannot convert float to an int of spython, which goes from {INT_MIN} to {INT_MAX}"
    );
    exc.raise(m, str, &mut f, &Message::new(Class::OverflowError, &text));
    m.add_func(ty, f.finish())
}

/// The function of a step of `math.gcd`, which takes the `gcd` so far, a
/// number at least 0, and an `int`, and gives the `gcd` of both by the
/// algorithm of Euclid.
fn add_gcd(m: &mut ModuleState) -> FuncIdx {
    let ty = m.func_type(&[ValType::I64, ValType::I32], &[ValType::I64]);
    let mut f = FuncState::new(2);
    let (a, x) = (f.param(0), f.param(1));
    let (b, t) = (f.local(ValType::I64), f.local(ValType::I64));
    f.ins()
        .local_get(x)
        .i64_extend_i32_s()
        .local_tee(b)
        .i64_const(0)
        .i64_lt_s();
    f.if_(BlockType::Empty);
    f.ins().i64_const(0).local_get(b).i64_sub().local_set(b);
    f.end();
    let done = f.block(BlockType::Empty);
    let again = f.loop_(BlockType::Empty);
    f.ins().local_get(b).i64_eqz();
    f.br_if(done);
    f.ins()
        .local_get(a)
        .local_get(b)
        .i64_rem_u()
        .local_set(t)
        .local_get(b)
        .local_set(a)
        .local_get(t)
        .local_set(b);
    f.br(again);
    f.end();
    f.end();
    f.ins().local_get(a);
    m.add_func(ty, f.finish())
}

/// The function of a step of `math.lcm`, which takes the `lcm` so far, a
/// number from 0 to `INT_MAX + 1`, and an `int`, and gives the `lcm` of
/// both. A result above `INT_MAX + 1` becomes `INT_MAX + 1`, which keeps the
/// product of the next step within an `i64`. Any result above `INT_MAX`
/// stops the program at the end, unless a later 0 makes the `lcm` 0.
fn add_lcm(m: &mut ModuleState, gcd: FuncIdx) -> FuncIdx {
    let ty = m.func_type(&[ValType::I64, ValType::I32], &[ValType::I64]);
    let mut f = FuncState::new(2);
    let (a, x) = (f.param(0), f.param(1));
    let (b, r) = (f.local(ValType::I64), f.local(ValType::I64));
    f.ins()
        .local_get(x)
        .i64_extend_i32_s()
        .local_tee(b)
        .i64_const(0)
        .i64_lt_s();
    f.if_(BlockType::Empty);
    f.ins().i64_const(0).local_get(b).i64_sub().local_set(b);
    f.end();
    f.ins()
        .local_get(a)
        .i64_eqz()
        .local_get(b)
        .i64_eqz()
        .i32_or();
    f.if_(BlockType::Empty);
    f.ins().i64_const(0).return_();
    f.end();
    f.ins()
        .local_get(a)
        .local_get(a)
        .local_get(x)
        .call(gcd)
        .i64_div_u()
        .local_get(b)
        .i64_mul()
        .local_set(r);
    f.ins()
        .i64_const(INT_MAX + 1)
        .local_get(r)
        .local_get(r)
        .i64_const(INT_MAX + 1)
        .i64_gt_u()
        .select();
    m.add_func(ty, f.finish())
}

/// Pops an `i64` and pushes two, of which the first is below the second,
/// without sign, when the one popped is in the range of an `int`.
fn against_the_range(ins: &mut Ins) {
    ins.i64_const(-INT_MIN)
        .i64_add()
        .i64_const(INT_MAX - INT_MIN + 1);
}

/// The end of the text of the error of a result outside the range of an
/// `int`.
fn does_not_fit() -> String {
    format!(" does not fit in an int, which goes from {INT_MIN} to {INT_MAX}")
}

/// The text of the error of a result of `func` that does not fit in an
/// `int`. The text does not give the result, which may not fit in an `i64`.
fn too_large(func: &str) -> String {
    format!("the result of {func}{}", does_not_fit())
}

/// The function of `math.comb(n, k)` or `math.perm(n, k)`, which raises as
/// `math_comb_impl` and `math_perm_impl` of CPython do. With `k <= n`, the
/// result is the product of the `k` steps `r * (n - i)`, divided by `i + 1`
/// for `comb`, with `i` from 0. Each step keeps `r` exact. `perm` grows at
/// each step, and so does `comb` with `k` at most `n / 2`, so a step whose
/// `r` does not fit stops the program.
fn add_choose(m: &mut ModuleState, str: &mut StrRepr, exc: &Exceptions, choice: Choice) -> FuncIdx {
    let ty = m.func_type(&[ValType::I32, ValType::I32], &[ValType::I32]);
    let mut f = FuncState::new(2);
    let (n, k) = (f.param(0), f.param(1));
    let (i, r) = (f.local(ValType::I32), f.local(ValType::I64));
    for (arg, message) in [(n, NEGATIVE_N), (k, NEGATIVE_K)] {
        f.ins().local_get(arg).i32_const(0).i32_lt_s();
        f.if_(BlockType::Empty);
        exc.raise(m, str, &mut f, &message);
        f.end();
    }
    f.ins().local_get(k).local_get(n).i32_gt_s();
    f.if_(BlockType::Empty);
    f.ins().i32_const(0).return_();
    f.end();
    if choice == Choice::Comb {
        // `comb(n, k)` is `comb(n, n - k)`.
        f.ins()
            .local_get(n)
            .local_get(k)
            .i32_sub()
            .local_get(k)
            .local_get(n)
            .local_get(k)
            .i32_sub()
            .local_get(k)
            .i32_lt_s()
            .select()
            .local_set(k);
    }
    f.ins().i64_const(1).local_set(r);
    let done = f.block(BlockType::Empty);
    let again = f.loop_(BlockType::Empty);
    f.ins().local_get(i).local_get(k).i32_ge_s();
    f.br_if(done);
    f.ins()
        .local_get(r)
        .local_get(n)
        .local_get(i)
        .i32_sub()
        .i64_extend_i32_s()
        .i64_mul()
        .local_set(r);
    f.ins().local_get(i).i32_const(1).i32_add().local_set(i);
    if choice == Choice::Comb {
        f.ins()
            .local_get(r)
            .local_get(i)
            .i64_extend_i32_s()
            .i64_div_u()
            .local_set(r);
    }
    f.ins().local_get(r).i64_const(INT_MAX).i64_gt_s();
    f.if_(BlockType::Empty);
    let text = too_large(choice.name());
    exc.raise(m, str, &mut f, &Message::new(Class::Limit, &text));
    f.end();
    f.br(again);
    f.end();
    f.end();
    f.ins().local_get(r).i32_wrap_i64();
    m.add_func(ty, f.finish())
}

/// The function of `base ** exp` with an `exp` that is not negative, by
/// squares. The square of the base is a factor of the power when a bit of
/// the exponent is left, and the base is not -1, 0 or 1 when the square
/// grows. So a square or a product outside 31 bits means a power outside
/// them, and the program stops there.
fn add_pow(m: &mut ModuleState, str: &mut StrRepr, exc: &Exceptions) -> FuncIdx {
    let ty = m.func_type(&[ValType::I32, ValType::I32], &[ValType::I32]);
    let mut f = FuncState::new(2);
    let (base, exp) = (f.param(0), f.param(1));
    let (r, b) = (f.local(ValType::I64), f.local(ValType::I64));
    let text = too_large("**");
    let mut fits = |f: &mut FuncState, v| {
        f.ins().local_get(v);
        against_the_range(&mut f.ins());
        f.ins().i64_ge_u();
        f.if_(BlockType::Empty);
        exc.raise(m, str, f, &Message::new(Class::Limit, &text));
        f.end();
    };
    f.ins().i64_const(1).local_set(r);
    f.ins().local_get(base).i64_extend_i32_s().local_set(b);
    let done = f.block(BlockType::Empty);
    let again = f.loop_(BlockType::Empty);
    f.ins().local_get(exp).i32_eqz();
    f.br_if(done);
    f.ins().local_get(exp).i32_const(1).i32_and();
    f.if_(BlockType::Empty);
    f.ins().local_get(r).local_get(b).i64_mul().local_set(r);
    fits(&mut f, r);
    f.end();
    f.ins()
        .local_get(exp)
        .i32_const(1)
        .i32_shr_u()
        .local_tee(exp);
    f.if_(BlockType::Empty);
    f.ins().local_get(b).local_get(b).i64_mul().local_set(b);
    fits(&mut f, b);
    f.end();
    f.br(again);
    f.end();
    f.end();
    f.ins().local_get(r).i32_wrap_i64();
    m.add_func(ty, f.finish())
}

/// Raises `ValueError` when the count of a shift, the second parameter,
/// is negative.
fn check_shift_count(m: &mut ModuleState, f: &mut FuncState, str: &mut StrRepr, exc: &Exceptions) {
    let count = f.param(1);
    f.ins().local_get(count).i32_const(0).i32_lt_s();
    f.if_(BlockType::Empty);
    exc.raise(m, str, f, &NEGATIVE_SHIFT);
    f.end();
}

/// The function of `<<`. A count of 31 or more takes any `int` but 0 out
/// of 31 bits, and a smaller count leaves the result in an `i64`.
fn add_lshift(m: &mut ModuleState, str: &mut StrRepr, exc: &Exceptions) -> FuncIdx {
    let ty = m.func_type(&[ValType::I32, ValType::I32], &[ValType::I32]);
    let mut f = FuncState::new(2);
    let (a, count) = (f.param(0), f.param(1));
    let v = f.local(ValType::I64);
    check_shift_count(m, &mut f, str, exc);
    f.ins().local_get(a).i32_eqz();
    f.if_(BlockType::Empty);
    f.ins().i32_const(0).return_();
    f.end();
    f.ins()
        .local_get(count)
        .i32_const(31)
        .i32_ge_u()
        .local_get(a)
        .i64_extend_i32_s()
        .local_get(count)
        .i64_extend_i32_u()
        .i64_shl()
        .local_tee(v);
    against_the_range(&mut f.ins());
    f.ins().i64_ge_u().i32_or();
    f.if_(BlockType::Empty);
    exc.raise(
        m,
        str,
        &mut f,
        &Message::new(Class::Limit, &too_large("<<")),
    );
    f.end();
    f.ins().local_get(v).i32_wrap_i64();
    m.add_func(ty, f.finish())
}

/// The function of `>>`, which rounds down, as the shift of an `i32` with
/// its sign does. A count of 31 or more gives 0 or -1, as a count of 31
/// does.
fn add_rshift(m: &mut ModuleState, str: &mut StrRepr, exc: &Exceptions) -> FuncIdx {
    let ty = m.func_type(&[ValType::I32, ValType::I32], &[ValType::I32]);
    let mut f = FuncState::new(2);
    let (a, count) = (f.param(0), f.param(1));
    check_shift_count(m, &mut f, str, exc);
    f.ins()
        .local_get(a)
        .local_get(count)
        .i32_const(31)
        .local_get(count)
        .i32_const(31)
        .i32_lt_u()
        .select()
        .i32_shr_s();
    m.add_func(ty, f.finish())
}

/// The function of the end of `math.lcm`, which gives the `lcm` as an
/// `int`, or stops the program when it is above `INT_MAX`.
fn add_lcm_end(m: &mut ModuleState, str: &mut StrRepr, exc: &Exceptions) -> FuncIdx {
    let ty = m.func_type(&[ValType::I64], &[ValType::I32]);
    let mut f = FuncState::new(1);
    let v = f.param(0);
    f.ins().local_get(v).i64_const(INT_MAX).i64_gt_u();
    f.if_(BlockType::Empty);
    let text = too_large("lcm");
    exc.raise(m, str, &mut f, &Message::new(Class::Limit, &text));
    f.end();
    f.ins().local_get(v).i32_wrap_i64();
    m.add_func(ty, f.finish())
}

/// The function of `round(x, n)` of an `int`. With `n < 0`, the result is
/// the multiple of `p = 10 ** -n` nearest to `x`, with a tie going to the
/// even quotient. `x // p` and `x % p` give the quotient and the rest, and
/// the quotient goes up when the rest is more than half of `p`. With `n <
/// -9`, `p` is more than twice any `int`, and the result is 0.
fn add_round(m: &mut ModuleState, check: FuncIdx) -> FuncIdx {
    let ty = m.func_type(&[ValType::I32, ValType::I32], &[ValType::I32]);
    let mut f = FuncState::new(2);
    let (x, n) = (f.param(0), f.param(1));
    let (p, q, r) = (
        f.local(ValType::I64),
        f.local(ValType::I64),
        f.local(ValType::I64),
    );
    f.ins().local_get(n).i32_const(0).i32_ge_s();
    f.if_(BlockType::Empty);
    f.ins().local_get(x).return_();
    f.end();
    f.ins().local_get(n).i32_const(-9).i32_lt_s();
    f.if_(BlockType::Empty);
    f.ins().i32_const(0).return_();
    f.end();
    f.ins().i64_const(1).local_set(p);
    let again = f.loop_(BlockType::Empty);
    f.ins()
        .local_get(p)
        .i64_const(10)
        .i64_mul()
        .local_set(p)
        .local_get(n)
        .i32_const(1)
        .i32_add()
        .local_tee(n)
        .i32_const(0)
        .i32_lt_s();
    f.br_if(again);
    f.end();
    f.ins()
        .local_get(x)
        .i64_extend_i32_s()
        .local_get(p)
        .i64_div_s()
        .local_set(q)
        .local_get(x)
        .i64_extend_i32_s()
        .local_get(p)
        .i64_rem_s()
        .local_tee(r)
        .i64_const(0)
        .i64_lt_s();
    f.if_(BlockType::Empty);
    f.ins()
        .local_get(r)
        .local_get(p)
        .i64_add()
        .local_set(r)
        .local_get(q)
        .i64_const(1)
        .i64_sub()
        .local_set(q);
    f.end();
    f.ins()
        .local_get(q)
        .local_get(r)
        .i64_const(1)
        .i64_shl()
        .local_get(p)
        .i64_gt_s()
        .local_get(r)
        .i64_const(1)
        .i64_shl()
        .local_get(p)
        .i64_eq()
        .local_get(q)
        .i32_wrap_i64()
        .i32_const(1)
        .i32_and()
        .i32_and()
        .i32_or()
        .i64_extend_i32_u()
        .i64_add()
        .local_get(p)
        .i64_mul()
        .call(check);
    m.add_func(ty, f.finish())
}

/// `(func (param i64) (result i32))`, which raises an error when the
/// value does not fit in 31 bits.
fn add_check(m: &mut ModuleState, overflow: FuncIdx) -> FuncIdx {
    let ty = m.func_type(&[ValType::I64], &[ValType::I32]);
    let mut f = FuncState::new(1);
    let v = f.param(0);
    f.ins().local_get(v);
    against_the_range(&mut f.ins());
    f.ins().i64_lt_u();
    f.if_(BlockType::Empty);
    f.ins().local_get(v).i32_wrap_i64().return_();
    f.end();
    f.ins().local_get(v).call(overflow).unreachable();
    m.add_func(ty, f.finish())
}

/// `(func (param i64))`, which raises the error of a result outside 31
/// bits, with the result and the range.
fn add_overflow(m: &mut ModuleState, str: &mut StrRepr, exc: &Exceptions) -> FuncIdx {
    let ty = m.func_type(&[ValType::I64], &[]);
    let mut f = FuncState::new(1);
    let v = f.param(0);
    str.literal(m, &mut f, "the result ");
    f.ins().local_get(v);
    str.decimal(&mut f);
    str.concat(&mut f);
    str.literal(m, &mut f, &does_not_fit());
    str.concat(&mut f);
    exc.raise_text(m, &mut f, Class::Limit);
    m.add_func(ty, f.finish())
}
