//! The functions whose code tests a value against each class of the
//! program. The lowering of a later function may declare a class, a copy
//! of the prelude or a tuple, and the code of each such function gets its
//! arm in a later round.

use std::cell::RefCell;
use std::rc::Rc;

use ruff_text_size::TextRange;

use super::class::generated_call;
use super::{Error, Lowering, Op, TypeArg, Unit};
use crate::ir::{Expr, FuncId, Rep, Site, Stmt};

/// The code of a [`Late`] function for the classes of the program, and
/// `None` when the classes that the code tests did not change.
type Code<'a, 'db> = Rc<dyn Fn(&Lowering<'a, 'db>) -> Result<Option<Vec<Stmt>>, Error> + 'a>;

/// A function whose code tests a value against each class of the program.
#[derive(Clone)]
pub(super) struct Late<'a, 'db> {
    func: FuncId,
    /// The file, the type variables and the operators of the code that
    /// asked for the function, which the code reads again.
    unit: &'a Unit<'a, 'db>,
    types: Vec<(String, TypeArg)>,
    ops: Vec<(String, Op)>,
    /// The expression of the program that asked for the function, where an
    /// error of a later round points.
    origin: Option<TextRange>,
    code: Code<'a, 'db>,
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

    /// A call at `site` of a function of `args` with a result of `ret`.
    /// `classes` gives the classes that the code tests, and `body` gives
    /// the code for them, which reads the arguments as the first locals.
    /// `found` holds what `classes` gives now, together with `true` if it
    /// read the list of all the classes. In that case the lowering writes
    /// the code again whenever what `classes` gives changes.
    pub(super) fn late_call<C: Clone + PartialEq + 'a>(
        &self,
        (args, ret, site): (Vec<Expr>, Rep, Site),
        (found, any): (C, bool),
        classes: impl Fn(&Self) -> C + 'a,
        body: impl Fn(&Self, C) -> Result<Vec<Stmt>, Error> + 'a,
    ) -> Result<Expr, Error> {
        let args: Vec<Expr> = args.into_iter().map(|arg| self.as_arg(arg)).collect();
        let reps = args.iter().map(Expr::rep).collect();
        let code = body(self, found.clone())?;
        let func = self.generated(reps, ret, code);
        if any {
            let known = RefCell::new(found);
            let code: Code<'a, 'db> = Rc::new(move |this| {
                let classes = classes(this);
                if *known.borrow() == classes {
                    return Ok(None);
                }
                known.replace(classes.clone());
                body(this, classes).map(Some)
            });
            self.late.borrow_mut().push(Late {
                func,
                unit: self.unit.get(),
                types: self.types.borrow().clone(),
                ops: self.ops.borrow().clone(),
                origin: self.program_node.get(),
                code,
            });
        }
        Ok(generated_call(func, args, ret, site))
    }

    /// Returns `true` if the program has a class that the code of a late
    /// function may not test, `false` otherwise.
    pub(super) fn late_stale(&self) -> bool {
        !self.late.borrow().is_empty() && self.late_classes.get() < self.class_count()
    }

    /// Writes again the code of each late function whose classes changed.
    /// Returns `true` if it writes one, `false` otherwise.
    pub(super) fn define_late(&self) -> Result<bool, Error> {
        self.late_classes.set(self.class_count());
        let mut wrote = false;
        for i in 0.. {
            let Some(late) = self.late.borrow().get(i).cloned() else {
                break;
            };
            let node = self.program_node.replace(late.origin);
            let raises = self.raises.get();
            let code = self.in_context(late.unit, late.types, late.ops, || (late.code)(self));
            self.raises.set(raises);
            self.program_node.set(node);
            if let Some(code) = at_origin(late.origin, late.unit.prelude.is_some(), code)? {
                self.define(late.func, false, code);
                wrote = true;
            }
        }
        Ok(wrote)
    }

    fn class_count(&self) -> usize {
        self.classes.borrow().list.len()
    }
}

/// `result`, the code of a late function, with an error of the prelude at
/// `origin`. No lowering of the program is under the rewrite of a late
/// function, so the error takes the expression that asked for the function.
/// `prelude` tells that the code of the function is in the prelude.
fn at_origin<T>(
    origin: Option<TextRange>,
    prelude: bool,
    mut result: Result<T, Error>,
) -> Result<T, Error> {
    if let (Err(Error::Unsupported(error)), Some(origin)) = (&mut result, origin)
        && (prelude || error.in_prelude)
    {
        error.in_prelude = false;
        error.range = origin;
    }
    result
}

#[cfg(test)]
mod tests {
    use ruff_text_size::{TextRange, TextSize};

    use super::at_origin;
    use crate::{Error, Unsupported};

    fn error(at: u32, in_prelude: bool) -> Result<(), Error> {
        Err(Error::Unsupported(Unsupported {
            range: TextRange::empty(TextSize::new(at)),
            what: String::new(),
            in_prelude,
        }))
    }

    fn range(result: Result<(), Error>) -> Option<(TextRange, bool)> {
        match result {
            Err(Error::Unsupported(error)) => Some((error.range, error.in_prelude)),
            _ => None,
        }
    }

    /// An error of the prelude in a rewrite points at the expression of the
    /// program that asked for the function, and one of the program stays.
    #[test]
    fn an_error_of_the_prelude_points_at_the_origin() {
        let origin = TextRange::empty(TextSize::new(7));
        let at = |at| TextRange::empty(TextSize::new(at));
        assert_eq!(
            range(at_origin(Some(origin), true, error(3, false))),
            Some((origin, false))
        );
        assert_eq!(
            range(at_origin(Some(origin), false, error(3, true))),
            Some((origin, false))
        );
        assert_eq!(
            range(at_origin(Some(origin), false, error(3, false))),
            Some((at(3), false))
        );
        assert_eq!(
            range(at_origin(None, true, error(3, true))),
            Some((at(3), true))
        );
    }
}
