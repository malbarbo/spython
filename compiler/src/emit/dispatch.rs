//! The dispatch by the class of an object, as [`Stmt::Switch`] and
//! [`Expr::CopyCall`] say, and the tests of the class of an object. Each
//! test names the final type of a class, since V8 tests a final type
//! faster than an open one.

use wasm_encoder::BlockType;

use super::Emitter;
use super::layout::Layout;
use super::module::FuncState;
use super::repr::UNIFORM;
use crate::ir::{ClassId, Expr, FuncId, GenericId, Rep, Site, Stmt, UserClass};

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

    /// The call of the function beside the exact class of `object` in
    /// `arms`, with `object` and then `args`, which gives a value of `rep`
    /// and may raise at `site`. The last arm serves its class without a
    /// test, since `object` has the class of an arm.
    pub(super) fn dispatch(
        &mut self,
        f: &mut FuncState,
        object: &Expr,
        arms: &[(ClassId, FuncId)],
        args: &[Expr],
        rep: Rep,
        site: Option<Site>,
    ) {
        let mut locals = Vec::new();
        for value in std::iter::once(object).chain(args) {
            self.expr(f, value);
            let local = f.temp(self.reprs.local_type(value.rep()).expect("a value"));
            f.ins().local_set(local);
            locals.push((value.rep(), local));
        }
        let block = match self.reprs.value_type(rep) {
            Some(ty) => BlockType::Result(ty),
            None => BlockType::Empty,
        };
        let done = f.block(block);
        let (_, object) = *locals.first().expect("the object of the call");
        let call = |e: &mut Self, f: &mut FuncState, class: ClassId, func: FuncId| {
            f.ins().local_get(object);
            as_exact(f, e.reprs.layout(), class);
            let param = e
                .program_func(func)
                .vars
                .first()
                .expect("a method has self")
                .rep;
            e.reprs.widen(&mut e.m, f, Rep::Object(class), param);
            for &(rep, local) in locals.get(1..).unwrap_or_default() {
                e.reprs.load(f, rep, local);
            }
            e.invoke(f, func, site);
            if let Some(given) = e.program_func(func).spread.as_ref() {
                e.reshape(f, given, None);
            }
        };
        match arms.split_last() {
            Some((&(class, func), tested)) => {
                for &(class, func) in tested {
                    f.ins().local_get(object);
                    is_exact(f, self.reprs.layout(), class);
                    f.if_(BlockType::Empty);
                    call(self, f, class, func);
                    f.br(done);
                    f.end();
                }
                call(self, f, class, func);
            }
            // No class of the program has the method, so no object comes.
            None => {
                f.ins().unreachable();
            }
        }
        f.end();
        for (_, local) in locals {
            f.free(local);
        }
    }

    /// Pops a uniform value and pushes the `bool` of whether it is an
    /// object of a copy of `generic`.
    pub(super) fn is_copy(&self, f: &mut FuncState, generic: GenericId) {
        let classes: Vec<ClassId> = self.copies(generic).map(|(class, _)| class).collect();
        test_classes(f, self.reprs.layout(), &classes, false);
    }

    /// Each copy of `generic`, with its class.
    pub(super) fn copies(
        &self,
        generic: GenericId,
    ) -> impl Iterator<Item = (ClassId, &UserClass)> + use<'_> {
        (self.program.classes.iter().enumerate())
            .filter(move |(_, class)| class.generic == Some(generic))
            .map(|(i, class)| (ClassId::new(i), class))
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
