//! The functions whose code tests a value against each class of the
//! program. The lowering of a later function may declare a class, a copy
//! of the prelude or a tuple, and the code of each such function gets its
//! arm in a later round.

use std::rc::Rc;

use super::class::{generated_call, param};
use super::{Error, Lowering, Op, TypeArg, Unit};
use crate::ir::{Expr, FuncId, Rep, Site, Stmt};

/// The code of a [`Late`] function, which reads the parameters as the first
/// locals.
type Body<'a, 'db> = Rc<dyn Fn(&Lowering<'a, 'db>) -> Result<Vec<Stmt>, Error> + 'a>;

/// A function whose code tests a value against each class of the program.
pub(super) struct Late<'a, 'db> {
    func: FuncId,
    /// The file, the type variables and the operators of the code that
    /// asked for the function, which the code reads again.
    unit: &'a Unit<'a, 'db>,
    types: Vec<(String, TypeArg)>,
    ops: Vec<(String, Op)>,
    /// The count of classes when the lowering wrote the code.
    classes: usize,
    body: Body<'a, 'db>,
}

impl<'a, 'db> Lowering<'a, 'db> {
    /// Runs `f`, and returns its result together with `true` if it read
    /// the list of all the classes, `false` otherwise.
    pub(super) fn reading_classes<T>(&self, f: impl FnOnce() -> T) -> (T, bool) {
        let outer = self.reads_classes.replace(false);
        let value = f();
        let read = self.reads_classes.get();
        self.reads_classes.set(outer || read);
        (value, read)
    }

    /// A call of a function of `args` whose code `body` gives, with a
    /// result of `ret`. The lowering writes the code again whenever the
    /// program gets a new class.
    pub(super) fn late_call(
        &self,
        args: Vec<Expr>,
        ret: Rep,
        site: Site,
        body: impl Fn(&Self, Vec<Expr>) -> Result<Vec<Stmt>, Error> + 'a,
    ) -> Result<Expr, Error> {
        let args: Vec<Expr> = (args.into_iter())
            .map(|arg| match arg.rep() {
                Rep::None => (self.coerce(arg, Rep::Uniform)).expect("a uniform value holds None"),
                _ => arg,
            })
            .collect();
        let reps: Vec<Rep> = args.iter().map(Expr::rep).collect();
        let func = self.reserve(reps.clone(), ret);
        let params = move || {
            reps.iter()
                .enumerate()
                .map(|(i, rep)| param(i, *rep))
                .collect()
        };
        let body: Body<'a, 'db> = Rc::new(move |this| body(this, params()));
        let classes = self.class_count();
        let code = body(self)?;
        self.define(func, false, code);
        self.late.borrow_mut().push(Late {
            func,
            unit: self.unit.get(),
            types: self.types.borrow().clone(),
            ops: self.ops.borrow().clone(),
            classes,
            body,
        });
        Ok(generated_call(func, args, ret, site))
    }

    /// Returns `true` if the program has a class that the code of a late
    /// function does not test, `false` otherwise.
    pub(super) fn late_stale(&self) -> bool {
        let classes = self.class_count();
        self.late.borrow().iter().any(|late| late.classes < classes)
    }

    /// Writes again the code of each late function that the program has a
    /// new class for. Returns `true` if it writes one, `false` otherwise.
    pub(super) fn define_late(&self) -> Result<bool, Error> {
        let mut wrote = false;
        for i in 0.. {
            let late = {
                let late = self.late.borrow();
                let Some(late) = late.get(i) else {
                    break;
                };
                (late.classes < self.class_count()).then(|| {
                    (
                        late.func,
                        late.unit,
                        late.types.clone(),
                        late.ops.clone(),
                        late.body.clone(),
                    )
                })
            };
            let Some((func, unit, types, ops, body)) = late else {
                continue;
            };
            let classes = self.class_count();
            let outer = self.unit.replace(unit);
            let types = self.types.replace(types);
            let ops = self.ops.replace(ops);
            let raises = self.raises.get();
            let code = body(self);
            self.raises.set(raises);
            self.ops.replace(ops);
            self.types.replace(types);
            self.unit.set(outer);
            self.define(func, false, code?);
            if let Some(late) = self.late.borrow_mut().get_mut(i) {
                late.classes = classes;
            }
            wrote = true;
        }
        Ok(wrote)
    }

    fn class_count(&self) -> usize {
        self.classes.borrow().list.len()
    }
}
