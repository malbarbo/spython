//! The dispatch by the exact class of an object, as [`Expr::Dispatch`]
//! says. Each test names the final type of a class, since V8 tests a
//! final type faster than an open one.

use wasm_encoder::BlockType;

use super::Emitter;
use super::module::FuncState;
use crate::ir::{ClassId, Expr, FuncId, Rep, Site, Spread};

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
            self.reprs.is_exact(f, class);
            f.if_(BlockType::Empty);
            f.ins().local_get(object);
            self.reprs.as_exact(f, class);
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
                self.reprs.as_exact(f, class);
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
}
