//! The dispatch by the class of an object, as [`Stmt::Switch`] says, and
//! the tests of the class of an object. Each
//! test names the final type of a class, since V8 tests a final type
//! faster than an open one.

use wasm_encoder::BlockType;

use super::Emitter;
use super::layout::Layout;
use super::module::FuncState;
use super::repr::UNIFORM;
use crate::ir::{ClassId, Expr, Stmt};

impl Emitter<'_> {
    /// The arms of [`Stmt::Switch`], as a chain of tests where each arm
    /// runs in the `else` of the test before it. A `complete` switch runs
    /// its last arm in the `else` of the last test.
    pub(super) fn switch(
        &mut self,
        f: &mut FuncState,
        value: &Expr,
        arms: &[(ClassId, Vec<Stmt>)],
        complete: bool,
    ) {
        let (tested, last) = match arms.split_last() {
            Some((last, tested)) if complete => (tested, Some(last)),
            // No class of the program has an arm, so no object comes.
            None if complete => {
                f.ins().unreachable();
                return;
            }
            _ => (arms, None),
        };
        for (i, (class, arm)) in tested.iter().enumerate() {
            if i > 0 {
                f.else_();
            }
            self.expr(f, value);
            is_exact(f, self.reprs.layout(), *class);
            f.if_(BlockType::Empty);
            self.body(f, arm);
        }
        if let Some((_, arm)) = last {
            if !tested.is_empty() {
                f.else_();
            }
            self.body(f, arm);
        }
        for _ in tested {
            f.end();
        }
    }
}

/// Pops an object and pushes the `bool` of whether its class is exactly
/// `class`.
pub(super) fn is_exact(f: &mut FuncState, layout: &Layout, class: ClassId) {
    f.ins().ref_test(layout.exact(class).heap_type());
}

/// Pops an object whose class is exactly `class` and pushes it as a
/// reference to the exact type of the class.
pub(super) fn as_exact(f: &mut FuncState, layout: &Layout, class: ClassId) {
    f.ins().ref_cast(layout.exact(class).heap_type(), false);
}

/// Pops a reference and pushes the `bool` of whether it is an object of
/// `class` or of a class that descends from it, or null when `nullable` is
/// `true`.
pub(super) fn test_class(f: &mut FuncState, layout: &Layout, class: ClassId, nullable: bool) {
    test_classes(f, layout, &layout.descendants(class), nullable);
}

/// Pops a reference and pushes the `bool` of whether it is an object of a
/// class of `classes`, or null when `nullable` is `true`.
fn test_classes(f: &mut FuncState, layout: &Layout, classes: &[ClassId], nullable: bool) {
    if let [only] = *classes {
        let exact = layout.exact(only).heap_type();
        if nullable {
            f.ins().ref_test_nullable(exact);
        } else {
            f.ins().ref_test(exact);
        }
        return;
    }
    let value = f.temp(UNIFORM);
    f.ins().local_tee(value);
    if nullable {
        f.ins().ref_is_null();
    } else {
        f.ins().drop().i32_const(0);
    }
    for &class in classes {
        f.ins()
            .local_get(value)
            .ref_test(layout.exact(class).heap_type())
            .i32_or();
    }
    f.free(value);
}

/// Pops a reference that is null or an object of `class` or of a class that
/// descends from it, and pushes it as a reference to the struct of `class`.
pub(super) fn cast_class(f: &mut FuncState, layout: &Layout, class: ClassId) {
    if !layout.is_open(class) {
        f.ins().ref_cast(layout.exact(class).heap_type(), true);
        return;
    }
    let value = f.temp(UNIFORM);
    f.ins().local_set(value);
    let done = f.block(BlockType::Result(layout.class(class).ref_to(true)));
    f.ins().local_get(value);
    f.free(value);
    for class in layout.descendants(class) {
        f.br_on_cast(done, layout.exact(class));
    }
    f.ins().unreachable();
    f.end();
}
