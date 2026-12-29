//! The operators on two `int`s of the program, which may have any size.

use wasm_encoder::{AbstractHeapType, BlockType, HeapType, ValType};

use super::UNIFORM;
use crate::emit::module::{FuncIdx, FuncState, LocalIdx, ModuleState};
use crate::ir::{ArithOp, BitOp, IntegerOp};

const I31: HeapType = HeapType::Abstract {
    shared: false,
    ty: AbstractHeapType::I31,
};

/// Defines the function of `op` on two uniform values. Two `int`s of 31
/// bits whose result fits in 31 bits need no call, and any other two go to
/// `slow`, as does a divisor of 0 or a negative count, for which `slow`
/// raises.
pub(super) fn add_arith(m: &mut ModuleState, op: IntegerOp, slow: FuncIdx) -> FuncIdx {
    let ty = m.func_type(&[UNIFORM, UNIFORM], &[UNIFORM]);
    let mut f = FuncState::new(2);
    let (a, b) = (f.param(0), f.param(1));
    let small = f.temp(ValType::I32);
    f.ins().local_get(a).ref_test(I31);
    f.ins().local_get(b).ref_test(I31).i32_and();
    f.if_(BlockType::Empty);
    match op {
        // The result of two `int`s of 31 bits fits in 32 bits.
        IntegerOp::Arith(ArithOp::Add) => {
            unbox(&mut f, a);
            unbox(&mut f, b);
            f.ins().i32_add().local_tee(small);
        }
        IntegerOp::Arith(ArithOp::Sub) => {
            unbox(&mut f, a);
            unbox(&mut f, b);
            f.ins().i32_sub().local_tee(small);
        }
        IntegerOp::Arith(ArithOp::Mul) => {
            let product = f.temp(ValType::I64);
            for operand in [a, b] {
                unbox(&mut f, operand);
                f.ins().i64_extend_i32_s();
            }
            f.ins()
                .i64_mul()
                .local_tee(product)
                .i32_wrap_i64()
                .local_tee(small)
                .i64_extend_i32_s()
                .local_get(product)
                .i64_eq();
            f.if_(BlockType::Empty);
            f.free(product);
            f.ins().local_get(small);
        }
        IntegerOp::Arith(op @ (ArithOp::FloorDiv | ArithOp::Mod)) => {
            let (n, divisor, rest) = (
                f.temp(ValType::I32),
                f.temp(ValType::I32),
                f.temp(ValType::I32),
            );
            unbox(&mut f, a);
            f.ins().local_set(n);
            unbox(&mut f, b);
            f.ins().local_tee(divisor);
            f.if_(BlockType::Empty);
            // The rest of the `i32`s takes the sign of the dividend. When it
            // is not 0 and the divisor has the other sign, the quotient goes
            // down by 1 and the divisor goes into the rest.
            f.ins()
                .local_get(n)
                .local_get(divisor)
                .i32_rem_s()
                .local_set(rest);
            if op == ArithOp::FloorDiv {
                f.ins().local_get(n).local_get(divisor).i32_div_s();
            } else {
                f.ins().local_get(rest).local_get(divisor).i32_const(0);
            }
            f.ins()
                .local_get(rest)
                .local_get(divisor)
                .i32_xor()
                .i32_const(0)
                .i32_lt_s()
                .local_get(rest)
                .i32_const(0)
                .i32_ne()
                .i32_and();
            if op == ArithOp::FloorDiv {
                f.ins().i32_sub();
            } else {
                f.ins().select().i32_add();
            }
            f.free(rest);
            f.free(divisor);
            f.free(n);
            f.ins().local_tee(small);
        }
        // A count of 31 or more goes to `slow`, for 0 and for a negative number
        // too. The shift back gives another number when a bit is lost.
        IntegerOp::Arith(ArithOp::LShift) => {
            unbox(&mut f, b);
            f.ins().i32_const(31).i32_lt_u();
            f.if_(BlockType::Empty);
            unbox(&mut f, a);
            unbox(&mut f, b);
            f.ins().i32_shl().local_tee(small);
            unbox(&mut f, b);
            f.ins().i32_shr_s();
            unbox(&mut f, a);
            f.ins().i32_eq();
            f.if_(BlockType::Empty);
            f.ins().local_get(small);
        }
        // A count of 31 or more gives 0 or -1, as a count of 31 does.
        IntegerOp::Arith(ArithOp::RShift) => {
            unbox(&mut f, b);
            f.ins().i32_const(0).i32_ge_s();
            f.if_(BlockType::Empty);
            unbox(&mut f, a);
            unbox(&mut f, b);
            f.ins().i32_const(31);
            unbox(&mut f, b);
            f.ins().i32_const(31).i32_lt_u().select().i32_shr_s();
        }
        IntegerOp::Bits(op) => {
            unbox(&mut f, a);
            unbox(&mut f, b);
            match op {
                BitOp::And => f.ins().i32_and(),
                BitOp::Or => f.ins().i32_or(),
                BitOp::Xor => f.ins().i32_xor(),
            };
        }
    }
    if matches!(op, IntegerOp::Arith(ArithOp::RShift) | IntegerOp::Bits(_)) {
        // The result always fits in 31 bits.
        f.ins().ref_i31().return_();
    } else {
        // The two high bits of a value of 31 bits are equal.
        f.ins()
            .local_get(small)
            .i32_const(1)
            .i32_shl()
            .i32_xor()
            .i32_const(0)
            .i32_ge_s();
        f.if_(BlockType::Empty);
        f.ins().local_get(small).ref_i31().return_();
        f.end();
    }
    for _ in 0..guards(op) {
        f.end();
    }
    f.end();
    f.ins().local_get(a).local_get(b).call(slow);
    m.add_func(ty, f.finish())
}

/// The number of tests of the operands or of the result that hold the fast
/// code of `op`.
fn guards(op: IntegerOp) -> usize {
    match op {
        IntegerOp::Arith(ArithOp::Add | ArithOp::Sub) | IntegerOp::Bits(_) => 0,
        IntegerOp::Arith(ArithOp::Mul | ArithOp::FloorDiv | ArithOp::Mod | ArithOp::RShift) => 1,
        IntegerOp::Arith(ArithOp::LShift) => 2,
    }
}

/// Pushes `value`, an `int` of 31 bits, as an `i32`.
fn unbox(f: &mut FuncState, value: LocalIdx) {
    f.ins().local_get(value).ref_cast(I31, false).i31_get_s();
}
