//! The dispatch by the class of an object, as [`Stmt::Switch`] says, and
//! the tests of the class of an object. Every object holds the id of its
//! class in the root of its struct, and each dispatch and each test reads
//! it. A dispatch is a `br_table` over the id, and a test of a class and of
//! its descendants is the range of their ids, so both cost the same with
//! any number of classes.

use wasm_encoder::{BlockType, ValType};

use super::Emitter;
use super::layout::Layout;
use super::module::{FuncState, Label};
use super::repr::UNIFORM;
use crate::ir::{ClassId, Expr, Rep, Stmt};

impl Emitter<'_> {
    /// The arms of [`Stmt::Switch`], by a `br_table` over the id of the
    /// class of the value. A `complete` switch runs its last arm for an id
    /// of no other arm.
    pub(super) fn switch(
        &mut self,
        f: &mut FuncState,
        value: &Expr,
        arms: &[(ClassId, Vec<Stmt>)],
        complete: bool,
    ) {
        match arms {
            // No class of the program has an arm, so no object comes.
            [] if complete => {
                f.ins().unreachable();
                return;
            }
            [] => return,
            [(_, arm)] if complete => {
                self.body(f, arm);
                return;
            }
            _ => {}
        }
        let ids = (self.reprs.layout()).ids_of(arms.iter().map(|(class, _)| *class));
        self.expr(f, value);
        if value.rep() != Rep::Int {
            class_id(f, self.reprs.layout(), value.rep(), complete);
        }
        by_id(f, &ids, complete, &mut |f, i| {
            let (_, arm) = arms.get(i).expect("an arm of the switch");
            self.body(f, arm);
        });
    }
}

/// Pops the id of a class and runs the arm of the class at its place in
/// `ids`, which `arm` writes. A `complete` dispatch runs the last arm for an
/// id of no other arm, and another one runs no arm for it.
pub(super) fn by_id(
    f: &mut FuncState,
    ids: &[i32],
    complete: bool,
    arm: &mut dyn FnMut(&mut FuncState, usize),
) {
    let (Some(&lo), Some(&hi)) = (ids.iter().min(), ids.iter().max()) else {
        f.ins().drop();
        return;
    };
    let id = f.temp(ValType::I32);
    f.ins().local_set(id);
    let out = f.block(BlockType::Empty);
    let none = (!complete).then(|| f.block(BlockType::Empty));
    // The block of the first arm is the innermost one, so its code comes
    // first after the `br_table`.
    let mut labels: Vec<Label> = (0..ids.len()).map(|_| f.block(BlockType::Empty)).collect();
    labels.reverse();
    let default = none.unwrap_or(*labels.last().expect("an arm"));
    let mut targets = vec![default; (hi - lo) as usize + 1];
    for (id, label) in ids.iter().zip(&labels) {
        *targets
            .get_mut((id - lo) as usize)
            .expect("an id of the range") = *label;
    }
    f.ins().local_get(id);
    f.free(id);
    if lo != 0 {
        f.ins().i32_const(lo).i32_sub();
    }
    f.br_table(&targets, default);
    for i in 0..ids.len() {
        f.end();
        arm(f, i);
        f.br(out);
    }
    if none.is_some() {
        f.end();
    }
    f.end();
}

/// Pops a value of `from` and pushes the id of its class, or -1 for a
/// value that is no object. With `object`, the value is an object.
pub(super) fn class_id(f: &mut FuncState, layout: &Layout, from: Rep, object: bool) {
    let root = layout.root();
    match from {
        Rep::Object(_) => {}
        _ if object => {
            f.ins().ref_cast(root.heap_type(), false);
        }
        _ => {
            let value = f.temp(UNIFORM);
            f.ins().local_set(value);
            let done = f.block(BlockType::Result(ValType::I32));
            let is_object = f.block(BlockType::Result(root.ref_to(false)));
            f.ins().local_get(value);
            f.free(value);
            f.br_on_cast(is_object, root);
            f.ins().drop().i32_const(-1);
            f.br(done);
            f.end();
            f.ins().struct_get(root, 0);
            f.end();
            return;
        }
    }
    f.ins().struct_get(root, 0);
}

/// Pops a value of `from` and pushes the `bool` of whether its class is
/// exactly `class`.
pub(super) fn is_exact(f: &mut FuncState, layout: &Layout, class: ClassId, from: Rep) {
    class_id(f, layout, from, false);
    f.ins().i32_const(layout.id(class)).i32_eq();
}

/// Pops an object whose class is exactly `class` and pushes it as a
/// reference to the exact type of the class.
pub(super) fn as_exact(f: &mut FuncState, layout: &Layout, class: ClassId) {
    f.ins().ref_cast(layout.exact(class).heap_type(), false);
}

/// Pops a value of `from` and pushes the `bool` of whether it is an object
/// of `class` or of a class that descends from it, or null when `nullable`
/// is `true`.
pub(super) fn test_class(
    f: &mut FuncState,
    layout: &Layout,
    class: ClassId,
    from: Rep,
    nullable: bool,
) {
    // An object is never null.
    let nullable = nullable && !matches!(from, Rep::Object(_));
    let value = nullable.then(|| {
        let value = f.temp(UNIFORM);
        f.ins().local_tee(value);
        value
    });
    // The temporary holds the value as a uniform one.
    let from = if nullable { Rep::Uniform } else { from };
    class_id(f, layout, from, false);
    let (lo, hi) = layout.ids(class);
    if lo == hi {
        f.ins().i32_const(lo).i32_eq();
    } else {
        f.ins()
            .i32_const(lo)
            .i32_sub()
            .i32_const(hi - lo)
            .i32_le_u();
    }
    if let Some(value) = value {
        f.ins().local_get(value).ref_is_null().i32_or();
        f.free(value);
    }
}

/// Pops a reference that is null or an object of `class` or of a class that
/// descends from it, and pushes it as a reference to the struct of `class`.
pub(super) fn cast_class(f: &mut FuncState, layout: &Layout, class: ClassId) {
    f.ins().ref_cast(layout.class(class).heap_type(), true);
}
