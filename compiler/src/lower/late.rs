//! The functions whose code tests a value against each class of the
//! program. The lowering of a later function may declare a class, a copy
//! of the prelude or a tuple, and the code of each such function gets its
//! arm in a later round.

use std::cell::RefCell;
use std::rc::Rc;

use ruff_text_size::{Ranged, TextRange};

use super::build::generated_call;
use super::reps::TypeArg;
use super::{Context, Error, Lowering, Op, Unit};
use crate::ir::{ClassId, Expr, Func, FuncId, Raising, Rep, Site, Stmt};

/// The code of a [`Late`] function for the classes of the program, and
/// `None` when the classes that the code tests did not change.
type Code<'a, 'db> = Rc<dyn Fn(&Lowering<'a, 'db>) -> Result<Option<Vec<Stmt>>, Error> + 'a>;

/// A function whose code tests a value against each class of the program.
#[derive(Clone)]
pub(super) struct Late<'a, 'db> {
    func: FuncId,
    /// `true` for a function with a frame in a traceback.
    frame: bool,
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
    /// The call or the subscript around the call of the function, whose range
    /// a conversion in the code takes.
    converting: Option<TextRange>,
    /// The expression of the program that asked for the function, with its
    /// file, where an error of a later round points.
    origin: Option<(&'a Unit<'a, 'db>, TextRange)>,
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
    /// the code for them, which reads the arguments as the first locals and
    /// runs in a scope of its own, where each hidden variable that the code
    /// needs is a local of the function.
    /// `found` holds what `classes` gives now, together with `true` if it
    /// read the list of all the classes. In that case the lowering writes
    /// the code again whenever what `classes` gives changes.
    pub(super) fn late_call<C: Clone + PartialEq + 'a>(
        &self,
        node: &impl Ranged,
        (args, ret, site): (Vec<Expr>, Rep, Site),
        (found, any): (C, bool),
        classes: impl Fn(&Self) -> C + 'a,
        body: impl Fn(&Self, C) -> Result<Vec<Stmt>, Error> + 'a,
    ) -> Result<Expr, Error> {
        let args: Vec<Expr> = args.into_iter().map(|arg| self.as_arg(arg)).collect();
        let reps = args.iter().map(Expr::rep).collect();
        let func = self.generated_in_scope(reps, ret, || body(self, found.clone()))?;
        if any {
            let asker = Asker {
                unit: self.context.unit.get(),
                types: self.context.types.borrow().clone(),
                ops: self.context.ops.borrow().clone(),
                converting: self.context.converting.get(),
                origin: if self.in_prelude() {
                    self.context.program_node.get()
                } else {
                    Some((self.context.unit.get(), node.range()))
                },
            };
            self.push_late(func, false, Some(asker), Some(found), classes, body);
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
        self.push_late(func, frame, None, None, classes, body);
    }

    /// Adds the [`Late`] function `func`, whose code knows the classes of
    /// `known`.
    fn push_late<C: Clone + PartialEq + 'a>(
        &self,
        func: FuncId,
        frame: bool,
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
            asker,
            code,
        });
    }

    /// Gives code to each function that the program calls, in `funcs`. The
    /// code of a function may declare a class, a copy of the prelude or a
    /// function that an earlier step did not see, so the steps run until a
    /// round of them does no work. Returns the function that gives the
    /// `repr` of a `str` for the `repr` of a uniform value, if any.
    pub(super) fn finish(
        &self,
        raising: &mut Raising,
    ) -> Result<(Vec<Func>, Option<FuncId>), Error> {
        let mut funcs: Vec<Option<Func>> = Vec::new();
        let mut str_repr = None;
        // The classes up to here have the function of their `repr`, and of
        // their `str`.
        let mut with_repr = 0;
        let mut with_str = 0;
        self.lower_queue(&mut funcs)?;
        let mut worked = true;
        while worked {
            worked = false;
            // The `repr` of a uniform value may meet a `str` or an object of
            // any class.
            let classes = self.class_count();
            if self.uniform_repr.get() && (str_repr.is_none() || with_repr < classes) {
                str_repr = Some(self.uniform_reprs(with_repr..classes)?);
                with_repr = classes;
                worked = true;
            }
            let classes = self.class_count();
            if self.object_str.get() && with_str < classes {
                for class in (with_str..classes).map(ClassId::new) {
                    self.class_str_or_repr(class, false);
                }
                with_str = classes;
                worked = true;
            }
            worked |= self.declare_big_int()?;
            worked |= self.resolve_slots()?;
            worked |= self.declare_copy_eqs();
            worked |= self.declare_tuple_eqs()?;
            worked |= self.define_late()?;
            worked |= self.lower_queue(&mut funcs)?;
            // The code of the round may create the first `SystemExit`.
            if raising.exit.is_none() {
                raising.exit = self.system_exit()?;
                worked |= raising.exit.is_some();
            }
        }
        let funcs = (funcs.into_iter().enumerate())
            .map(|(i, func)| {
                func.unwrap_or_else(|| {
                    let funcs = self.funcs.borrow();
                    let sig = funcs.get(FuncId::new(i));
                    unreachable!(
                        "no code for the function {i}, {:?} -> {:?}",
                        sig.params, sig.ret
                    )
                })
            })
            .collect();
        Ok((funcs, str_repr.flatten()))
    }

    /// Writes again the code of each late function whose classes changed.
    /// Returns `true` if it writes one, `false` otherwise.
    fn define_late(&self) -> Result<bool, Error> {
        let mut wrote = false;
        for i in 0.. {
            let Some(late) = self.late.borrow().get(i).cloned() else {
                break;
            };
            let Late {
                func,
                frame,
                asker,
                code,
            } = late;
            let (params, ret) = {
                let funcs = self.funcs.borrow();
                let sig = funcs.get(func);
                (sig.params.clone(), sig.ret)
            };
            // The code runs in a scope of its own, where each hidden variable
            // that it needs is a local of the function.
            let run = || {
                let (locals, code) = self.in_own_scope(params, ret, || code(self));
                code.map(|code| code.map(|code| (code, locals)))
            };
            let code = match asker {
                None => run(),
                Some(asker) => {
                    let context = Context::new(asker.unit, asker.types, asker.ops, asker.origin);
                    context.converting.set(asker.converting);
                    let (code, _) = self.entering(context, run);
                    // No lowering of the program is under the rewrite, so an
                    // error of the prelude takes the expression that asked.
                    let code = match asker.unit.prelude() {
                        Some(_) => self.mark_prelude_error(code),
                        None => asker.unit.name_file(code),
                    };
                    match asker.origin {
                        Some((unit, range)) => unit.at_range(range, code),
                        None => code,
                    }
                }
            };
            if let Some((code, locals)) = code? {
                self.define_with(func, frame, &locals, code);
                wrote = true;
            }
        }
        Ok(wrote)
    }

    pub(super) fn class_count(&self) -> usize {
        self.classes.borrow().len()
    }
}
