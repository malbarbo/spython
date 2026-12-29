//! The representations of `int`.

use wasm_encoder::{BlockType, ConstExpr, ValType};

use super::str::StrRepr;
use crate::cpython::Class;
use crate::emit::module::{FuncIdx, FuncState, Ins, ModuleState};
use crate::emit::runtime::exc::Exceptions;
use crate::ir::{ArithOp, BitOp, CmpOp, INT_MAX, INT_MIN};

/// An `int` of the prelude, an `i32` that holds 31 bits. A result outside 31
/// bits raises an error, so a value never wraps.
pub(super) struct IntRepr {
    /// `(func (param i32 i32) (result i32))` for `+`, `-`, `*`, `//` and `%`.
    add: FuncIdx,
    sub: FuncIdx,
    mul: FuncIdx,
    floor_div: FuncIdx,
    modulo: FuncIdx,
    /// `(func (param i64) (result i32))`, which raises an error when the
    /// value does not fit in 31 bits.
    check: FuncIdx,
    /// `(func (param i32 i32) (result i32))` for `<<`, which the module gets
    /// at the first use.
    lshift: Option<FuncIdx>,
}

impl IntRepr {
    pub fn i31(m: &mut ModuleState, str: &mut StrRepr, exc: &Exceptions) -> Self {
        let overflow = add_overflow(m, str, exc);
        let check = add_check(m, overflow);
        IntRepr {
            add: add_arith(m, check, |f| {
                f.ins().i64_add();
            }),
            sub: add_arith(m, check, |f| {
                f.ins().i64_sub();
            }),
            mul: add_arith(m, check, |f| {
                f.ins().i64_mul();
            }),
            floor_div: add_floor_div(m, check),
            modulo: add_modulo(m),
            check,
            lshift: None,
        }
    }

    pub fn val_type(&self) -> ValType {
        ValType::I32
    }

    /// The value of a field of an `int` that has no value.
    pub fn absent(&self) -> i32 {
        // The value is outside 31 bits.
        i32::MIN
    }

    /// The initial value of a global that holds an `int`.
    pub fn global_init(&self) -> ConstExpr {
        ConstExpr::i32_const(0)
    }

    /// Adds to the code that `_start` runs first the push of `value`.
    pub fn init_literal(&self, ins: &mut Ins, value: i32) {
        ins.i32_const(value);
    }

    pub fn literal(&self, f: &mut FuncState, value: i32) {
        f.ins().i32_const(value);
    }

    /// Pops a `bool` and pushes it as an `int`.
    pub fn bool_as_int(&self, _f: &mut FuncState) {
        // A `bool` is already the `i32` 0 or 1.
    }

    /// Pops an `i32` without sign, the length of a value, and pushes it as
    /// an `int`.
    pub fn len_as_int(&self, f: &mut FuncState) {
        f.ins().i64_extend_i32_u().call(self.check);
    }

    /// Pops an `i64` and pushes it as an `int`, which the `check` stops
    /// outside 31 bits.
    pub fn i64_as_int(&self, f: &mut FuncState) {
        f.ins().call(self.check);
    }

    /// Pops an `i32` that fits in an `int` and pushes it as an `int`.
    pub fn small_as_int(&self, _f: &mut FuncState) {}

    /// Pops an `int` and pushes it as an `i32`.
    pub fn as_i32(&self, _f: &mut FuncState) {}

    /// Pops an `f64` whose whole part fits in 31 bits and pushes that part
    /// as an `int`.
    pub fn convert_f64(&self, f: &mut FuncState) {
        f.ins().i32_trunc_f64_s();
    }

    /// Pops two `int`s and pushes the result of `op`. The prelude gives no
    /// divisor of 0, and a count of a shift from 0 to 30.
    pub fn arith(&mut self, m: &mut ModuleState, f: &mut FuncState, op: ArithOp) {
        let func = match op {
            ArithOp::Add => self.add,
            ArithOp::Sub => self.sub,
            ArithOp::Mul => self.mul,
            ArithOp::FloorDiv => self.floor_div,
            ArithOp::Mod => self.modulo,
            ArithOp::LShift => *self.lshift.get_or_insert_with(|| {
                add_arith(m, self.check, |f| {
                    f.ins().i64_shl();
                })
            }),
            ArithOp::RShift => {
                f.ins().i32_shr_s();
                return;
            }
        };
        f.ins().call(func);
    }

    /// Pops two `int`s, or two `bool`s, and pushes the result of `op`.
    pub fn bits(&self, f: &mut FuncState, op: BitOp) {
        let mut ins = f.ins();
        match op {
            BitOp::And => ins.i32_and(),
            BitOp::Or => ins.i32_or(),
            BitOp::Xor => ins.i32_xor(),
        };
    }

    /// Pops `a`, `b` and `m` and pushes `a * b % m`. The rest of an `i64`
    /// takes the sign of the dividend, and `%` the sign of `m`, so `m`
    /// goes back into a rest that is not 0 when the two signs differ.
    pub fn mul_mod(&self, f: &mut FuncState) {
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

    /// Pops two `int`s and pushes the `bool` of `op`.
    pub fn compare(&self, f: &mut FuncState, op: CmpOp) {
        compare_i32(&mut f.ins(), op)
    }

    /// Pops an `int` and pushes `true` if it is not 0.
    pub fn truth(&self, f: &mut FuncState) {
        f.ins().i32_const(0).i32_ne();
    }

    /// Pops an `int` and pushes its `str`.
    pub fn str(&self, f: &mut FuncState, str: &StrRepr) {
        f.ins().i64_extend_i32_s();
        str.decimal(f);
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

/// `//` rounds the quotient down, and the division of `i64` rounds it
/// toward 0. The divisor is not 0. The quotient is one less when the signs differ and the
/// division has a remainder. Only `-1073741824 // -1` leaves 31 bits.
fn add_floor_div(m: &mut ModuleState, check: FuncIdx) -> FuncIdx {
    let ty = m.func_type(&[ValType::I32, ValType::I32], &[ValType::I32]);
    let mut f = FuncState::new(2);
    let (a, b) = (f.param(0), f.param(1));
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
/// sign of the dividend. The divisor is not 0, and goes back into a
/// remainder that is not 0 when the signs differ.
fn add_modulo(m: &mut ModuleState) -> FuncIdx {
    let ty = m.func_type(&[ValType::I32, ValType::I32], &[ValType::I32]);
    let mut f = FuncState::new(2);
    let (a, b) = (f.param(0), f.param(1));
    let r = f.local(ValType::I32);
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

/// Pops an `i64` and pushes two, of which the first is below the second,
/// without sign, when the one popped is in the range of an `int`.
pub(super) fn against_the_range(ins: &mut Ins) {
    ins.i64_const(-INT_MIN)
        .i64_add()
        .i64_const(INT_MAX - INT_MIN + 1);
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
    str.literal(
        m,
        &mut f,
        &format!(" does not fit in an int, which goes from {INT_MIN} to {INT_MAX}"),
    );
    str.concat(&mut f);
    exc.raise_text(m, &mut f, Class::Limit);
    m.add_func(ty, f.finish())
}
