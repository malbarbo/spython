//! The dispatch by the class of an object, as [`Expr::Dispatch`] says,
//! and the tests of the class of an object. Each test names the final
//! type of a class, since V8 tests a final type faster than an open one.

use wasm_encoder::{BlockType, RefType, ValType};

use super::Emitter;
use super::layout::Layout;
use super::module::FuncState;
use crate::ir::{ClassId, Expr, FuncId, GenericId, Rep, Site, Spread};

impl Emitter<'_> {
    /// The call of the function beside the exact class of `object` in
    /// `arms`, as [`Expr::Dispatch`] says. Each arm leaves the tuple that
    /// its function gives in the form `to`, or as the tuple itself when
    /// `to` is `None`.
    #[expect(clippy::too_many_arguments, reason = "the fields of Expr::Dispatch")]
    pub(super) fn dispatch(
        &mut self,
        f: &mut FuncState,
        object: &Expr,
        (arms, default): (&[(ClassId, FuncId)], Option<FuncId>),
        args: &[Expr],
        rep: Rep,
        site: Option<Site>,
        to: Option<&Spread>,
    ) {
        let mut locals = Vec::new();
        for value in std::iter::once(object).chain(args) {
            self.expr(f, value);
            let local = f.temp(self.reprs.local_type(value.rep()).expect("a value"));
            f.ins().local_set(local);
            locals.push((value.rep(), local));
        }
        let block = match to {
            Some(form) => {
                let results: Vec<_> = (form.leaves(&self.program.classes).into_iter())
                    .map(|rep| self.reprs.local_type(rep).expect("a field with a value"))
                    .collect();
                BlockType::FunctionType(self.m.func_type(&[], &results).index())
            }
            None => match self.reprs.value_type(rep) {
                Some(ty) => BlockType::Result(ty),
                None => BlockType::Empty,
            },
        };
        let done = f.block(block);
        let (from, object) = *locals.first().expect("the object of the call");
        let (tested, last) = match (default, arms.split_last()) {
            (None, Some((last, tested))) => (tested, Some(*last)),
            _ => (arms, None),
        };
        let call = |e: &mut Self, f: &mut FuncState, object: Rep, func: FuncId| {
            let param = e
                .program_func(func)
                .vars
                .first()
                .expect("a method has self")
                .rep;
            e.reprs.widen(&mut e.m, f, object, param);
            for &(rep, local) in locals.get(1..).unwrap_or_default() {
                e.reprs.load(f, rep, local);
            }
            e.invoke(f, func, site);
            let given = e.program_func(func).spread.as_ref();
            match (given, to) {
                (Some(given), Some(to)) if given != to => e.reshape(f, given, Some(to)),
                (Some(given), None) => e.reshape(f, given, None),
                _ => {}
            }
        };
        for &(class, func) in tested {
            f.ins().local_get(object);
            is_exact(f, self.reprs.layout(), class);
            f.if_(BlockType::Empty);
            f.ins().local_get(object);
            as_exact(f, self.reprs.layout(), class);
            call(self, f, Rep::Object(class), func);
            f.br(done);
            f.end();
        }
        match (default, last) {
            (Some(func), _) => {
                self.reprs.load(f, from, object);
                call(self, f, from, func);
            }
            (None, Some((class, func))) => {
                f.ins().local_get(object);
                as_exact(f, self.reprs.layout(), class);
                call(self, f, Rep::Object(class), func);
            }
            // No class of the program has the function, so no object comes.
            (None, None) => {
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
        let classes: Vec<ClassId> = (self.program.classes.iter().enumerate())
            .filter(|(_, class)| class.generic == Some(generic))
            .map(|(i, _)| ClassId::new(i))
            .collect();
        test_classes(f, self.reprs.layout(), &classes, false);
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
    let value = f.temp(ValType::Ref(RefType::EQREF));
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
    let value = f.temp(ValType::Ref(RefType::EQREF));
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
