//! The functions whose code tests a value against each class of the
//! program. The lowering of a later function may declare a class, a copy
//! of the prelude or a tuple, and the code of each such function gets its
//! arm in a later round.

use std::cell::RefCell;
use std::rc::Rc;

use ruff_text_size::{Ranged, TextRange};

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
    /// `true` for a function with a frame in a traceback.
    frame: bool,
    /// The reps of the parameters and of the result of a function whose
    /// code runs in a scope of its own, and `None` for a function whose
    /// code needs no local besides its parameters.
    scope: Option<(Vec<Rep>, Rep)>,
    /// The code that asked for the function, and `None` for code that
    /// reads nothing of it.
    asker: Option<Asker<'a, 'db>>,
    code: Code<'a, 'db>,
}

/// The code that asked for a [`Late`] function, whose context the code of
/// the function reads again.
#[derive(Clone)]
struct Asker<'a, 'db> {
    unit: &'a Unit<'a, 'db>,
    types: Vec<(String, TypeArg)>,
    ops: Vec<(String, Op)>,
    /// The expression of the program that asked for the function, where an
    /// error of a later round points.
    origin: Option<TextRange>,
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

    /// The call of `node`, at `site`, of a function of `args` with a result
    /// of `ret`.
    /// `classes` gives the classes that the code tests, and `body` gives
    /// the code for them, which reads the arguments as the first locals.
    /// `found` holds what `classes` gives now, together with `true` if it
    /// read the list of all the classes. In that case the lowering writes
    /// the code again whenever what `classes` gives changes.
    pub(super) fn late_call<C: Clone + PartialEq + 'a>(
        &self,
        node: &impl Ranged,
        (args, ret, site): (Vec<Expr>, Rep, Site),
        found: (C, bool),
        classes: impl Fn(&Self) -> C + 'a,
        body: impl Fn(&Self, C) -> Result<Vec<Stmt>, Error> + 'a,
    ) -> Result<Expr, Error> {
        self.late_call_with(node, (args, ret, site), found, false, classes, body)
    }

    /// [`Self::late_call`] whose code runs in a scope of its own, where
    /// each hidden variable that the code needs is a local of the function.
    pub(super) fn late_call_in_scope<C: Clone + PartialEq + 'a>(
        &self,
        node: &impl Ranged,
        (args, ret, site): (Vec<Expr>, Rep, Site),
        found: (C, bool),
        classes: impl Fn(&Self) -> C + 'a,
        body: impl Fn(&Self, C) -> Result<Vec<Stmt>, Error> + 'a,
    ) -> Result<Expr, Error> {
        self.late_call_with(node, (args, ret, site), found, true, classes, body)
    }

    /// [`Self::late_call`], whose code runs in a scope of its own when
    /// `scoped` is `true`.
    fn late_call_with<C: Clone + PartialEq + 'a>(
        &self,
        node: &impl Ranged,
        (args, ret, site): (Vec<Expr>, Rep, Site),
        (found, any): (C, bool),
        scoped: bool,
        classes: impl Fn(&Self) -> C + 'a,
        body: impl Fn(&Self, C) -> Result<Vec<Stmt>, Error> + 'a,
    ) -> Result<Expr, Error> {
        let args: Vec<Expr> = args.into_iter().map(|arg| self.as_arg(arg)).collect();
        let reps: Vec<Rep> = args.iter().map(Expr::rep).collect();
        let func = if scoped {
            self.generated_in_scope(reps.clone(), ret, || body(self, found.clone()))?
        } else {
            let code = body(self, found.clone())?;
            self.generated(reps.clone(), ret, code)
        };
        if any {
            let asker = Asker {
                unit: self.unit.get(),
                types: self.types.borrow().clone(),
                ops: self.ops.borrow().clone(),
                origin: if self.in_prelude() {
                    self.program_node.get()
                } else {
                    Some(node.range())
                },
            };
            let scope = scoped.then_some((reps, ret));
            self.push_late(
                func,
                (false, scope),
                Some(asker),
                Some(found),
                classes,
                body,
            );
        }
        Ok(generated_call(func, args, ret, site))
    }

    /// Gives `func` in a later round the code that `body` gives for what
    /// `classes` gives, and writes it again whenever that changes. The code
    /// reads the parameters as the first locals. A function with a `frame`
    /// has a frame in a traceback.
    pub(super) fn define_later<C: Clone + PartialEq + 'a>(
        &self,
        func: FuncId,
        frame: bool,
        classes: impl Fn(&Self) -> C + 'a,
        body: impl Fn(&Self, C) -> Result<Vec<Stmt>, Error> + 'a,
    ) {
        self.push_late(func, (frame, None), None, None, classes, body);
    }

    /// Adds the [`Late`] function `func`, whose code knows the classes of
    /// `known`.
    fn push_late<C: Clone + PartialEq + 'a>(
        &self,
        func: FuncId,
        (frame, scope): (bool, Option<(Vec<Rep>, Rep)>),
        asker: Option<Asker<'a, 'db>>,
        known: Option<C>,
        classes: impl Fn(&Self) -> C + 'a,
        body: impl Fn(&Self, C) -> Result<Vec<Stmt>, Error> + 'a,
    ) {
        let known = RefCell::new(known);
        let code: Code<'a, 'db> = Rc::new(move |this| {
            let classes = classes(this);
            if known.borrow().as_ref() == Some(&classes) {
                return Ok(None);
            }
            known.replace(Some(classes.clone()));
            body(this, classes).map(Some)
        });
        self.late.borrow_mut().push(Late {
            func,
            frame,
            scope,
            asker,
            code,
        });
    }

    /// Returns `true` if the program has a class or a late function that
    /// the last [`Self::define_late`] did not see, `false` otherwise.
    pub(super) fn late_stale(&self) -> bool {
        self.late_seen.get() != self.late_state()
    }

    /// The count of late functions, of classes, and of classes whose
    /// objects the program makes, together with [`Self::any_args`]. The
    /// code of a late function depends on nothing else, each count only
    /// grows, and the flag only turns on.
    fn late_state(&self) -> (usize, usize, usize, bool) {
        let classes = self.classes.borrow();
        let late = self.late.borrow().len();
        let any_args = self.any_args.get();
        (
            late,
            classes.list.len(),
            classes.instantiated.len(),
            any_args,
        )
    }

    /// Writes again the code of each late function whose classes changed.
    /// Returns `true` if it writes one, `false` otherwise.
    pub(super) fn define_late(&self) -> Result<bool, Error> {
        self.late_seen.set(self.late_state());
        let mut wrote = false;
        for i in 0.. {
            let Some(late) = self.late.borrow().get(i).cloned() else {
                break;
            };
            let run = || match &late.scope {
                None => (late.code)(self).map(|code| code.map(|code| (code, Vec::new()))),
                Some((params, ret)) => {
                    let (locals, code) =
                        self.in_own_scope(params.clone(), *ret, || (late.code)(self));
                    code.map(|code| code.map(|code| (code, locals)))
                }
            };
            let code = match &late.asker {
                None => run(),
                Some(asker) => {
                    let node = self.program_node.replace(asker.origin);
                    let raises = self.raises.get();
                    let (unit, types, ops) = (asker.unit, asker.types.clone(), asker.ops.clone());
                    let code = self.in_context(unit, types, ops, run);
                    self.raises.set(raises);
                    self.program_node.set(node);
                    // No lowering of the program is under the rewrite, so an
                    // error of the prelude takes the expression that asked.
                    let code = match unit.prelude {
                        Some(_) => self.mark_prelude_error(code),
                        None => code,
                    };
                    match asker.origin {
                        Some(origin) => self.at_node(&origin, code),
                        None => code,
                    }
                }
            };
            if let Some((code, locals)) = code? {
                self.define_with(late.func, late.frame, &locals, code);
                wrote = true;
            }
        }
        Ok(wrote)
    }

    pub(super) fn class_count(&self) -> usize {
        self.classes.borrow().list.len()
    }
}
