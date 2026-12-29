//! The operators on two `int`s of the program, which may have any size.

use wasm_encoder::{AbstractHeapType, BlockType, HeapType, ValType};

use super::UNIFORM;
use crate::emit::module::{FuncIdx, FuncState, LocalIdx, ModuleState};
use crate::ir::ArithOp;

const I31: HeapType = HeapType::Abstract {
    shared: false,
    ty: AbstractHeapType::I31,
};

/// Defines the function of `op` on two uniform values. Two `int`s of 31
/// bits whose result fits in 31 bits need no call, and any other two go to
/// `slow`, as does a divisor of 0, for which `slow` raises.
pub(super) fn add_arith(m: &mut ModuleState, op: ArithOp, slow: FuncIdx) -> FuncIdx {
    let ty = m.func_type(&[UNIFORM, UNIFORM], &[UNIFORM]);
    let mut f = FuncState::new(2);
    let (a, b) = (f.param(0), f.param(1));
    let small = f.temp(ValType::I32);
    f.ins().local_get(a).ref_test(I31);
    f.ins().local_get(b).ref_test(I31).i32_and();
    f.if_(BlockType::Empty);
    match op {
        // The result of two `int`s of 31 bits fits in 32 bits.
        ArithOp::Add => {
            unbox(&mut f, a);
            unbox(&mut f, b);
            f.ins().i32_add().local_tee(small);
        }
        ArithOp::Sub => {
            unbox(&mut f, a);
            unbox(&mut f, b);
            f.ins().i32_sub().local_tee(small);
        }
        ArithOp::Mul => {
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
        ArithOp::FloorDiv | ArithOp::Mod => {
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
        ArithOp::LShift | ArithOp::RShift => {
            unreachable!("an operator on two ints of 31 bits")
        }
    }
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
    if matches!(op, ArithOp::Mul | ArithOp::FloorDiv | ArithOp::Mod) {
        f.end();
    }
    f.end();
    f.ins().local_get(a).local_get(b).call(slow);
    m.add_func(ty, f.finish())
}

/// Pushes `value`, an `int` of 31 bits, as an `i32`.
fn unbox(f: &mut FuncState, value: LocalIdx) {
    f.ins().local_get(value).ref_cast(I31, false).i31_get_s();
}
