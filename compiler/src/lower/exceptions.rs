//! The functions that create the exceptions of the classes of
//! `exceptions.py` of the prelude that the emitter raises.

use super::Lowering;
use super::class::{generated_call, param};
use crate::Error;
use crate::cpython::Class;
use crate::cpython::exception::EMITTED;
use crate::ir::{ClassId, Expr, FuncId, Rep, Site, Stmt};

impl Lowering<'_, '_> {
    /// Adds the function of [`Self::exception_new`] for each class of
    /// [`EMITTED`], and gives `last_line` of `exceptions.py`, which the
    /// emitter calls for the last line of a traceback.
    pub(super) fn emitted_exceptions(&self) -> Result<FuncId, Error> {
        for class in EMITTED {
            self.exception_new(*class);
        }
        Ok(self
            .prelude_named("exceptions", "last_line")?
            .expect("last_line in exceptions.py"))
    }

    /// The class `Raisable` of `exceptions.py`, the root of every exception.
    pub(super) fn raisable(&self) -> ClassId {
        if let Some(class) = self.raisable.get() {
            return class;
        }
        let class = self.prelude_class_named("exceptions", "Raisable");
        self.raisable.set(Some(class));
        class
    }

    /// The function `new_C(text: str | None) -> Raisable` that creates an
    /// exception of `class`, without an argument when `text` is `None`. The
    /// first call for the class creates the function. The function has no
    /// frame and no test of the depth of the calls, so the emitter may call
    /// it to raise a `RecursionError` at the limit.
    pub(super) fn exception_new(&self, class: Class) -> FuncId {
        if let Some(func) = self.exception_news.borrow().get(&class) {
            return *func;
        }
        let object = self.prelude_class_named("exceptions", class.name());
        let root = self.raisable();
        let tuple = self.uniform_copy().expect("the class Tuple of the prelude");
        let func = self.reserve_quiet(vec![Rep::StrOrNone], Rep::Object(root));
        self.exception_news.borrow_mut().insert(class, func);
        self.classes.borrow_mut().instantiated.insert(object);
        let text = || param(0, Rep::StrOrNone);
        let arg = Expr::Narrow {
            value: Box::new(text()),
            rep: Rep::Str,
        };
        let arg = self
            .coerce(arg, Rep::Uniform)
            .expect("a str as a uniform value");
        let new = |items: Vec<Expr>| {
            let args = self.copy_of_items(tuple, items);
            let new = Expr::New {
                class: object,
                fields: vec![args],
            };
            let new = self
                .coerce(new, Rep::Object(root))
                .expect("an exception as a Raisable");
            Stmt::Return(Some(new))
        };
        let body = vec![
            Stmt::If {
                cond: Expr::IsNone(Box::new(text())),
                then: vec![new(Vec::new())],
                else_: Vec::new(),
            },
            new(vec![arg]),
        ];
        self.define(func, false, body);
        func
    }

    /// The `raise` of an exception of `class`, with `arg` as the text of its
    /// argument or without an argument, at `site`.
    pub(super) fn raise_stmt(&self, class: Class, arg: Option<Expr>, site: Site) -> Stmt {
        let root = self.raisable();
        let text = self
            .coerce(arg.unwrap_or(Expr::None), Rep::StrOrNone)
            .expect("a str or None as the text of an exception");
        let new = self.exception_new(class);
        // The creation of the exception may trap for want of memory, and the
        // trap belongs to the site of the raise.
        let value = generated_call(new, vec![text], Rep::Object(root), site);
        Stmt::Raise { value, site }
    }
}
