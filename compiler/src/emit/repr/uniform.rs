//! The uniform representation, which holds a value of any rep in a
//! `(ref null eq)`. An `int` is an `i31ref`, a `float` is a `$Float`, a
//! `bool` is one of the two `$Bool`, a `str` is its `$Str`, and `None` is
//! null.

use wasm_encoder::{AbstractHeapType, BlockType, HeapType, RefType, StorageType, ValType};

use super::super::module::{FuncState, GlobalIdx, Ins, ModuleState, TypeIdx};
use crate::ir::Rep;

pub(super) const EQ: HeapType = HeapType::Abstract {
    shared: false,
    ty: AbstractHeapType::Eq,
};

/// The type of a uniform value. A local of this type holds any object too.
pub(in crate::emit) const UNIFORM: ValType = ValType::Ref(RefType {
    nullable: true,
    heap_type: EQ,
});

pub(super) struct UniformRepr {
    float: Option<TypeIdx>,
    bool: Option<Bools>,
    not_implemented: Option<GlobalIdx>,
}

/// `False` and `True`, which the module makes once.
struct Bools {
    ty: TypeIdx,
    false_: GlobalIdx,
    true_: GlobalIdx,
}

impl UniformRepr {
    pub fn new() -> Self {
        UniformRepr {
            float: None,
            bool: None,
            not_implemented: None,
        }
    }

    /// Pushes `None`.
    pub fn none(&self, f: &mut FuncState) {
        f.ins().ref_null(EQ);
    }

    /// Pops an `int` and pushes it boxed.
    pub fn box_int(&self, ins: &mut Ins) {
        ins.ref_i31();
    }

    /// Pops an `f64` and pushes it boxed.
    pub fn box_float(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        self.float_type(m);
        self.box_prepared_float(&mut f.ins());
    }

    /// Pops an `f64` and pushes it boxed, with the box that
    /// [`Self::prepare_box`] made.
    pub fn box_prepared_float(&self, ins: &mut Ins) {
        ins.struct_new(self.float.expect("the box of a float"));
    }

    fn float_type(&mut self, m: &mut ModuleState) -> TypeIdx {
        *self
            .float
            .get_or_insert_with(|| m.struct_type(&[(StorageType::Val(ValType::F64), false)]))
    }

    /// The rep of a boxed value of a type other than `str`, with the type
    /// of its box. `None` and a `str` have no box of their own.
    pub fn boxes(&mut self, m: &mut ModuleState) -> [(Rep, HeapType); 3] {
        [Rep::Int, Rep::Float, Rep::Bool].map(|rep| (rep, self.box_type(m, rep)))
    }

    /// The type of the box of a value of `rep`, an `int`, a `float` or a
    /// `bool`.
    pub fn box_type(&mut self, m: &mut ModuleState, rep: Rep) -> HeapType {
        match rep {
            Rep::Int => HeapType::Abstract {
                shared: false,
                ty: AbstractHeapType::I31,
            },
            Rep::Float => self.float_type(m).heap_type(),
            Rep::Bool => self.bool_type(m).heap_type(),
            _ => unreachable!("a box of {rep:?}"),
        }
    }

    /// Pops a boxed `int` and pushes it as an `i32`. A `bool` is an `int`
    /// too, as a test of `isinstance` says, and gives 0 or 1.
    pub fn unbox_int(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        let i31 = HeapType::Abstract {
            shared: false,
            ty: AbstractHeapType::I31,
        };
        let value = f.temp(UNIFORM);
        f.ins().local_tee(value).ref_test(i31);
        f.if_(BlockType::Result(ValType::I32));
        f.ins().local_get(value).ref_cast(i31, false).i31_get_s();
        f.else_();
        f.ins().local_get(value);
        self.unbox_bool(m, f);
        f.end();
        f.free(value);
    }

    /// Pops a boxed `float` and pushes it as an `f64`.
    pub fn unbox_float(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        let float = self.float_type(m);
        f.ins()
            .ref_cast(float.heap_type(), false)
            .struct_get(float, 0);
    }

    /// Pops a boxed `bool` and pushes it as an `i32`.
    pub fn unbox_bool(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        let true_ = self.bools(m).true_;
        f.ins().global_get(true_).ref_eq();
    }

    /// Pops a `bool` and pushes it boxed.
    pub fn box_bool(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        let bools = self.bools(m);
        let (false_, true_) = (bools.false_, bools.true_);
        f.if_(BlockType::Result(UNIFORM));
        f.ins().global_get(true_);
        f.else_();
        f.ins().global_get(false_);
        f.end();
    }

    /// Pushes `NotImplemented`, the one object of a type of its own.
    pub fn not_implemented(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        let global = *self.not_implemented.get_or_insert_with(|| {
            // An `i8` tells the type apart from a `$Float` and a `$Bool`.
            let ty = m.struct_type(&[(StorageType::I8, false)]);
            struct_global(m, ty, 0)
        });
        f.ins().global_get(global);
    }

    fn bool_type(&mut self, m: &mut ModuleState) -> TypeIdx {
        self.bools(m).ty
    }

    /// Makes the box of `rep`, an `int`, a `float` or a `bool`, before
    /// the code that starts the module boxes a literal of `rep`.
    pub fn prepare_box(&mut self, m: &mut ModuleState, rep: Rep) {
        match rep {
            Rep::Float => {
                self.float_type(m);
            }
            Rep::Bool => {
                self.bools(m);
            }
            _ => {}
        }
    }

    /// The global of the boxed `value`, which [`Self::prepare_box`] made.
    pub fn bool_global(&self, value: bool) -> GlobalIdx {
        let bools = self.bool.as_ref().expect("the boxes of a bool");
        match value {
            true => bools.true_,
            false => bools.false_,
        }
    }

    fn bools(&mut self, m: &mut ModuleState) -> &Bools {
        self.bool.get_or_insert_with(|| {
            // The field tells the two apart from a `$Float` and from each
            // other.
            let ty = m.struct_type(&[(StorageType::Val(ValType::I32), false)]);
            Bools {
                ty,
                false_: struct_global(m, ty, 0),
                true_: struct_global(m, ty, 1),
            }
        })
    }
}

/// A global that holds the one object of the struct `ty`, whose field is
/// `value`, built when the module starts.
fn struct_global(m: &mut ModuleState, ty: TypeIdx, value: i32) -> GlobalIdx {
    let global = m.global(
        ty.ref_to(true),
        &wasm_encoder::ConstExpr::ref_null(ty.heap_type()),
    );
    m.init_value()
        .i32_const(value)
        .struct_new(ty)
        .global_set(global);
    global
}
