//! `try` and `raise`, and the functions that create the exceptions of the
//! classes of `exceptions.py` of the prelude.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use ruff_python_ast as ast;
use ruff_python_ast::helpers::ReturnStatementVisitor;
use ruff_python_ast::statement_visitor::StatementVisitor;
use ruff_text_size::Ranged;

use super::binding::unpacks;
use super::build::{generated_call, param, quiet_call, read, read_held, widen};
use super::class::Method;
use super::class_value::{Copies, HeldClass};
use super::params::bound_params_of;
use super::prelude_class::PreludeClass;
use super::shapes::{ClassId as CheckerClass, Shape, expr_shape, is_builtins};
use super::split::HeldNode;
use super::{Lowering, unsupported};
use crate::cpython::Class;
use crate::ir::{
    Binding, ClassId, Expr, FuncId, Link, LogicOp, Place, Raising, Rep, Site, Stmt, VarId,
};
use crate::{Error, NOT_SUPPORTED};

/// The operand of a `raise` after the first phase.
enum Raised {
    /// An object of an exception.
    Object(Expr),
    /// A class of the program that the `raise` names, with the statements
    /// that check the name.
    Class(Vec<Stmt>, ClassId),
    /// A class value.
    Value(Expr, HeldClass),
}

/// The functions and the classes that the lowering found for the exceptions.
#[derive(Default)]
pub(super) struct ExceptionFuncs {
    /// The function that creates an exception of each class of
    /// `exceptions.py` that the program raises, by the class.
    news: RefCell<HashMap<ClassId, FuncId>>,
    /// The function that creates an object of each class whose nearest
    /// `__init__` is one of `exceptions.py` other than the one of
    /// `Raisable`, from the tuple of its arguments.
    copy_news: RefCell<HashMap<ClassId, FuncId>>,
    /// The function that every call of `arg_str` of the intrinsics calls,
    /// after the first call.
    arg_str: Cell<Option<FuncId>>,
    /// The classes of `exceptions.py` that [`Lowering::cached_exception`] has
    /// found, by name.
    classes: RefCell<HashMap<&'static str, ClassId>>,
}

impl<'a> Lowering<'a, '_> {
    /// What the emitter needs of `exceptions.py` to raise an exception of
    /// each [`Class`] and to write the last line of a traceback.
    pub(super) fn emitted_exceptions(&self) -> Result<Raising, Error> {
        let news = (Class::ALL.iter())
            .map(|class| {
                (
                    *class,
                    self.new_from_text_func(self.exception_class(*class)),
                )
            })
            .collect();
        let last_line = self
            .prelude_named("exceptions", "last_line")?
            .expect("last_line in exceptions.py");
        let uncaught_line = self
            .prelude_named("exceptions", "uncaught_line")?
            .expect("uncaught_line in exceptions.py");
        Ok(Raising {
            root: self.raisable(),
            limit: self.exception_class(Class::Limit),
            last_line,
            uncaught_line,
            exit: None,
            chained: false,
            context_written: false,
            news,
            hint: None,
        })
    }

    /// `SystemExit` together with `exit_code` of `exceptions.py`, once the
    /// program creates an exception of a class that descends from
    /// `SystemExit`, and `None` before.
    pub(super) fn system_exit(&self) -> Result<Option<(ClassId, FuncId)>, Error> {
        let unit = self.prelude_unit("exceptions").expect("exceptions.py");
        let Some(class) = self.known_prelude_class(unit, "SystemExit") else {
            return Ok(None);
        };
        let created =
            (self.classes.borrow().instantiated.iter()).any(|&object| self.descends(object, class));
        if !created {
            return Ok(None);
        }
        let code = self.prelude_named("exceptions", "exit_code")?;
        Ok(Some((class, code.expect("exit_code in exceptions.py"))))
    }

    /// The class of `exceptions.py` of the prelude that `class` names.
    pub(super) fn exception_class(&self, class: Class) -> ClassId {
        self.cached_exception(class.name())
    }

    /// The class of `exceptions.py` that stands for `class`, a
    /// class of the builtins or a class that a module of the prelude imports
    /// from `exceptions.py`, and `None` when `exceptions.py` has no class of
    /// its name.
    pub(super) fn builtin_exception(&self, class: &CheckerClass) -> Option<ClassId> {
        if !is_builtins(self.model().db(), class.file) && !self.is_exceptions_file(class.file) {
            return None;
        }
        self.exception_named(&class.name)
    }

    /// The class `name` of `exceptions.py`, and `None` when the module has
    /// no class of the name.
    pub(super) fn exception_named(&self, name: &str) -> Option<ClassId> {
        let unit = self.prelude_unit("exceptions")?;
        self.prelude_class_of(unit, name)
    }

    /// Returns `true` if `class` is a class of `exceptions.py` other than `Raisable`, a builtin class of CPython, `false` otherwise.
    pub(super) fn is_builtin_exception(&self, class: ClassId) -> bool {
        let root = self.raisable();
        class != root && self.is_exceptions_class(class) && self.descends(class, root)
    }

    /// `call`, a call of a class value of `found`, a copy of a class of
    /// `exceptions.py`, with an argument `*xs`. The value runs, then the arguments, and the
    /// object of the class that the value holds keeps them in `args`.
    pub(super) fn exception_value_call(
        &self,
        call: &ast::ExprCall,
        found: HeldClass,
    ) -> Result<Expr, Error> {
        refuse_keywords(call)?;
        // A class of the program binds the arguments in its `__init__`.
        let program = (self.held_classes(found).into_iter())
            .any(|arm| self.is_program_exception(arm) && self.has_type_object(arm));
        if program {
            return Err(unsupported(
                call,
                "a call of a class value with this argument",
            ));
        }
        let value = self.expr(&call.func)?;
        let args = self.args_tuple(call, false)?;
        self.exception_of_class_value(call, value, (args, true), found)
    }

    /// `call`, a call of `value`, a class value of `found`, for the classes
    /// of `exceptions.py` that the value may hold. `held` holds the arguments.
    pub(super) fn copies_call(
        &self,
        call: &ast::ExprCall,
        value: Expr,
        held: &[HeldNode],
        found: HeldClass,
    ) -> Result<Expr, Error> {
        refuse_keywords(call)?;
        let args = &call.arguments.args;
        let values = (args.iter().zip(held))
            .map(|(arg, (_, held))| (arg, read_held(*held)))
            .collect();
        let args = (self.tuple_of_args(values, false)?, args.len() > 1);
        self.exception_of_class_value(call, value, args, found)
    }

    /// A new object of the class that `value`, a class value of `found`,
    /// holds, for `node`, when the class is a class of `exceptions.py`. The object
    /// keeps `args` as its `args`, where `many` tells whether `args` may
    /// hold more than one argument, which an `OSError` reads otherwise.
    fn exception_of_class_value(
        &self,
        node: &impl Ranged,
        value: Expr,
        (args, many): (Expr, bool),
        found: HeldClass,
    ) -> Result<Expr, Error> {
        let class = found.class();
        let rep = Rep::Object(class);
        self.check_os_error(node, class, many)?;
        if let HeldClass::Exactly(class) = found {
            return Ok(Expr::after(value, self.exception_from_args(class, args)));
        }
        // The value holds a class whose class object the program makes,
        // which a later round of the lowering may find.
        let arms = move |this: &Self| {
            let classes = this.classes.borrow();
            let objects = classes.objects.as_ref();
            (classes.descendants(class).into_iter())
                .filter(|arm| this.prelude_file(*arm).is_some())
                .filter(|arm| objects.is_some_and(|objects| objects.index.contains_key(arm)))
                .collect::<Vec<_>>()
        };
        let args_rep = args.rep();
        let range = node.range();
        let site = self.site(range);
        let type_class = self.type_class();
        self.late_call(
            node,
            (vec![value, args], rep, site),
            (arms(self), true),
            arms,
            move |this, arms| {
                for arm in &arms {
                    this.check_os_error(&range, *arm, many)?;
                }
                let arms = (arms.into_iter())
                    .map(|arm| {
                        let new = this.exception_from_args(arm, param(1, args_rep));
                        (arm, vec![Stmt::Return(Some(widen(new, rep)))])
                    })
                    .collect();
                Ok(vec![
                    Stmt::Switch {
                        value: this.class_id_of(param(0, Rep::Object(type_class))),
                        arms,
                        complete: true,
                    },
                    Stmt::Unreachable,
                ])
            },
        )
    }

    /// `try` with `except`, `else` and `finally`. A `try` with `except` and
    /// `finally` runs the `try` with `except` inside the [`Stmt::Finally`],
    /// so an exception of a handler or of the `else` runs the `finally`
    /// too.
    pub(super) fn try_(&self, t: &'a ast::StmtTry) -> Result<Stmt, Error> {
        if t.is_star {
            return Err(unsupported(t, "except*"));
        }
        if t.finalbody.is_empty() {
            return self.try_except(t);
        }
        let body = match t.handlers.is_empty() {
            true => self.body(&t.body)?,
            false => vec![self.try_except(t)?],
        };
        // A bare `raise` in the `finally` raises the exception that the
        // program handles when the `finally` runs, as CPython does.
        let handlers = self.change_handlers(std::mem::take);
        let cleanup = self.body(&t.finalbody);
        self.change_handlers(|count| *count = handlers);
        let mut returns = ReturnStatementVisitor::default();
        returns.visit_body(&t.finalbody);
        let cleanup = match returns.returns.is_empty() {
            true => cleanup?,
            false => self.keeping_result(cleanup?),
        };
        Ok(Stmt::Finally { body, cleanup })
    }

    /// `try` with `except` and `else`. The handler tests the class of each
    /// `except` in order, and raises the exception again when none has it.
    /// `except:` catches what `except BaseException:` does, so it does not
    /// catch an exception of the class `spython` of the limits.
    fn try_except(&self, t: &'a ast::StmtTry) -> Result<Stmt, Error> {
        let body = self.body(&t.body)?;
        let mut arms = Vec::new();
        for handler in &t.handlers {
            let ast::ExceptHandler::ExceptHandler(handler) = handler;
            // `except ()` catches nothing, and the checker gives its name no
            // type, so it has no arm.
            if handler
                .type_
                .as_deref()
                .is_some_and(|type_| except_reads(type_).is_empty())
            {
                continue;
            }
            let test = match handler.type_.as_deref() {
                Some(type_) => self.except_test(type_)?,
                None => self.instance_of_class(self.cached_exception("BaseException")),
            };
            let body = self.handler_body(&handler.body)?;
            let then = match &handler.name {
                Some(name) => {
                    let (place, assign) = self.bind_caught(name)?;
                    vec![assign, Stmt::UnbindAfter { place, body }]
                }
                None => body,
            };
            arms.push((test, then));
        }
        let handler = arms
            .into_iter()
            .rev()
            .fold(vec![Stmt::Reraise], |else_, (cond, then)| {
                vec![Stmt::If { cond, then, else_ }]
            });
        Ok(Stmt::Try {
            body,
            handler,
            else_: self.body(&t.orelse)?,
            frame: true,
        })
    }

    /// The body of a handler, where a bare `raise` raises the exception of
    /// the handler again.
    fn handler_body(&self, body: &'a [ast::Stmt]) -> Result<Vec<Stmt>, Error> {
        self.change_handlers(|count| *count += 1);
        let body = self.body(body);
        self.change_handlers(|count| *count -= 1);
        body
    }

    /// Runs `change` on the number of handlers around the code, and
    /// returns what `change` returns.
    fn change_handlers<T>(&self, change: impl FnOnce(&mut usize) -> T) -> T {
        match self.context.scope.borrow_mut().as_mut() {
            Some(scope) => change(&mut scope.handlers),
            None => {
                let mut count = self.context.module_handlers.get();
                let result = change(&mut count);
                self.context.module_handlers.set(count);
                result
            }
        }
    }

    /// Returns `true` if the code is in a handler of a `try` of the same
    /// function, `false` otherwise.
    fn in_handler(&self) -> bool {
        match self.context.scope.borrow().as_ref() {
            Some(scope) => scope.handlers > 0,
            None => self.context.module_handlers.get() > 0,
        }
    }

    /// Whether the exception of the handler is an object of a class of
    /// `type_`, the read of a class or a tuple of them. The reads run
    /// before the first test.
    fn except_test(&self, type_: &ast::Expr) -> Result<Expr, Error> {
        let (classes, reads) = self.except_classes(type_)?;
        let test = (classes.into_iter())
            .map(|class| self.instance_of_class(class))
            .reduce(|any, test| Expr::logic(LogicOp::Or, any, test))
            .expect("an except with a class");
        if reads.is_empty() {
            return Ok(test);
        }
        // A read that raises would take the place of an exception of a
        // limit, which ends the program.
        let reads = Stmt::If {
            cond: self.instance_of_class(self.exception_class(Class::Limit)),
            then: vec![Stmt::Reraise],
            else_: reads,
        };
        Ok(Expr::block(vec![reads], test))
    }

    /// The classes of `type_`, the read of a class or a tuple of them, with
    /// the statements that check the reads.
    pub(super) fn except_classes(
        &self,
        type_: &ast::Expr,
    ) -> Result<(Vec<ClassId>, Vec<Stmt>), Error> {
        let mut classes = Vec::new();
        let mut reads = Vec::new();
        for class in except_reads(type_) {
            let refused = || unsupported(class, "an except of this class");
            let Some(Shape::Class(id)) = expr_shape(self.model(), class) else {
                return Err(refused());
            };
            let target = match self.builtin_exception(&id) {
                Some(copy) => {
                    reads.extend(self.alias_check(class)?);
                    copy
                }
                None => {
                    let target = (self.class_named(class))
                        .or_else(|| self.prelude_class_of_type(&id))
                        .filter(|target| self.is_program_exception(*target))
                        .ok_or_else(refused)?;
                    match self.known_name(class) {
                        // `re.error`, a class of a module of the prelude.
                        Some((read, ..)) => match self.after_known_read(read, Expr::None)? {
                            Expr::None => {}
                            read => reads.push(Stmt::Expr(read)),
                        },
                        None => reads.extend(self.name_check(Binding::Class(target), class)?),
                    }
                    target
                }
            };
            classes.push(target);
        }
        Ok((classes, reads))
    }

    /// Whether the exception of the handler is an object of `class`.
    fn instance_of_class(&self, class: ClassId) -> Expr {
        Expr::IsInstance {
            value: Box::new(Expr::Caught(self.raisable())),
            rep: Some(Rep::Object(class)),
            check: None,
        }
    }

    /// The handler that runs `then` for an exception of `class` and raises
    /// any other one again.
    pub(super) fn catch_class(&self, class: ClassId, then: Vec<Stmt>) -> Vec<Stmt> {
        vec![Stmt::If {
            cond: self.instance_of_class(class),
            then,
            else_: vec![Stmt::Reraise],
        }]
    }

    /// The variable `name`, which holds the classes of the `except`,
    /// together with the assignment of the exception of the handler to it.
    fn bind_caught(&self, name: &ast::Identifier) -> Result<(Place, Stmt), Error> {
        let raisable = self.raisable();
        let (place, rep) = self
            .find_var(name.as_str())
            .ok_or_else(|| unsupported(name, "a variable of this type"))?;
        let value = Expr::Caught(raisable);
        let value = match rep {
            Rep::Object(class) | Rep::ObjectOrNone(class)
                if class != raisable && self.descends(class, raisable) =>
            {
                Expr::Narrow {
                    value: Box::new(value),
                    rep,
                }
            }
            _ => self
                .coerce(value, rep)
                .ok_or_else(|| unsupported(name, "a variable with values of two types"))?,
        };
        let assign = Stmt::Assign {
            targets: vec![place],
            value,
        };
        Ok((place, assign))
    }

    /// Returns `true` if `class` is a class of the program, or of a module
    /// of the prelude other than `exceptions.py`, that descends from a class
    /// of `exceptions.py`, `false` otherwise.
    pub(super) fn is_program_exception(&self, class: ClassId) -> bool {
        !self.is_exceptions_class(class) && self.descends(class, self.raisable())
    }

    /// Returns `true` if `class` is the copy of a class of `exceptions.py`,
    /// `false` otherwise.
    fn is_exceptions_class(&self, class: ClassId) -> bool {
        self.prelude_file(class)
            .is_some_and(|file| self.is_exceptions_file(file))
    }

    /// The statement that sets `args` of `object`, an object of `class`,
    /// to `args`.
    pub(super) fn set_args(&self, class: ClassId, object: Expr, args: Expr) -> Stmt {
        let (field, _) = self.named_field(class, "args");
        Stmt::SetField {
            object,
            class,
            field,
            value: args,
        }
    }

    /// The object of `class`, a class of the program that descends from a
    /// class of `exceptions.py`, that `call` makes. The arguments by place
    /// go to `args` before the `__init__` of the class runs, as in
    /// `BaseException_new` of CPython, and the `__init__` of `Raisable`
    /// would keep the same tuple. An `OSError` whose class has its own
    /// `__init__` starts with no arguments, as in `OSError_new`, and takes
    /// them from `super().__init__`.
    pub(super) fn construct_program_exception(
        &self,
        call: &ast::ExprCall,
        class: ClassId,
    ) -> Result<Expr, Error> {
        if unpacks(call) {
            return Err(unsupported(
                call,
                "a call of an exception class of the program with these arguments",
            ));
        }
        self.classes.borrow_mut().instantiated.insert(class);
        let mut stmts = Vec::new();
        let held = self.hold_args(&mut stmts, call)?;
        let own_init = self.has_own_init(class);
        let os_error = self.is_os_error(class);
        if !own_init {
            self.check_os_error(call, class, many_args(call))?;
        }
        let values = match os_error && own_init {
            true => Vec::new(),
            false => (call.arguments.args.iter().zip(&held))
                .map(|(arg, (_, held))| (arg, read_held(*held)))
                .collect(),
        };
        let args = self.tuple_of_args(values, self.is_key_error(class))?;
        let args = self.hold(&mut stmts, args);
        if !own_init {
            refuse_keywords(call)?;
            return Ok(Expr::block(
                stmts,
                self.program_object_without_init(class, read(args)),
            ));
        }
        let object = self.substituting(call, &held, || {
            let (def, init) = self.plain_init(class).expect("an __init__ of the class");
            let bound = bound_params_of(call, (def, 1));
            let mut sig = self.funcs.borrow().get(init).clone();
            sig.params.pop();
            sig.fills.pop();
            // A default of an `__init__` of the prelude is a literal of the `def`.
            sig.def = Some(def);
            let mut values = self.arguments(call, &sig, &bound)?;
            values.push_last(read(args));
            Ok(values.call(init, Rep::Object(class), self.call_site(init, call)))
        })?;
        Ok(Expr::block(stmts, object))
    }

    /// A new object of `class`, a class of the program that descends from a
    /// class of `exceptions.py` and has no `__init__` of its own, with
    /// `args` as its `args`.
    fn program_object_without_init(&self, class: ClassId, args: Expr) -> Expr {
        let mut stmts = Vec::new();
        let object = self.hold(&mut stmts, Expr::Empty(class));
        stmts.push(match self.copy_init(class) {
            Some(init) => Stmt::Expr(self.init_call(init, read(object), args)),
            None => self.set_args(class, read(object), args),
        });
        stmts.extend(self.assign_field_defaults(class, || read(object)));
        Expr::block(stmts, read(object))
    }

    /// A new object of `class`, a class of the program that descends from a
    /// class of `exceptions.py`, as `raise E` makes it without arguments at
    /// `node`. The `__init__` of the class has to take no argument or have
    /// a default for each parameter, since CPython raises `TypeError`
    /// otherwise.
    fn program_exception_without_args(
        &self,
        node: &impl Ranged,
        class: ClassId,
    ) -> Result<Expr, Error> {
        self.classes.borrow_mut().instantiated.insert(class);
        let args = self.empty_args();
        if !self.has_own_init(class) {
            return Ok(self.program_object_without_init(class, args));
        }
        let (_, init) = self.plain_init(class).expect("an __init__ of the class");
        let sig = self.funcs.borrow().get(init).clone();
        let count = sig.params.len() - 1;
        let mut values = (sig.fills.iter().zip(&sig.params).take(count))
            .map(|(fill, rep)| fill.load(*rep))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| {
                unsupported(node, "a raise of a class whose __init__ takes arguments")
            })?;
        values.push(args);
        Ok(generated_call(
            init,
            values,
            Rep::Object(class),
            self.site(node.range()),
        ))
    }

    /// `call`, a call of `class`, a class of `exceptions.py`, which keeps
    /// the arguments in `args`, as `BaseException_new` of CPython does.
    /// CPython makes a subclass of `OSError` from two arguments or more,
    /// and the compiler refuses them, as it refuses an argument by name.
    pub(super) fn exception_of_call(
        &self,
        call: &ast::ExprCall,
        class: ClassId,
    ) -> Result<Expr, Error> {
        refuse_keywords(call)?;
        self.check_os_error(call, class, many_args(call))?;
        let args = self.args_tuple(call, self.is_key_error(class))?;
        Ok(self.exception_from_args(class, args))
    }

    /// Checks the creation of an object of `class` at `node`, where `many`
    /// tells whether it may take more than one argument. CPython reads two
    /// arguments or more of an `OSError` as an errno and a text, which the
    /// compiler refuses.
    fn check_os_error(&self, node: &impl Ranged, class: ClassId, many: bool) -> Result<(), Error> {
        match many && self.is_os_error(class) {
            true => Err(unsupported(node, "an OSError with more than one argument")),
            false => Ok(()),
        }
    }

    /// Returns `true` if `class` descends from `OSError`, `false` otherwise.
    fn is_os_error(&self, class: ClassId) -> bool {
        self.descends(class, self.cached_exception("OSError"))
    }

    /// Returns `true` if `class`, or a class of the program between it and
    /// `exceptions.py`, defines `__init__`, `false` otherwise.
    fn has_own_init(&self, class: ClassId) -> bool {
        (self.classes.borrow().find_method(class, "__init__"))
            .is_some_and(|(owner, _)| !self.is_exceptions_class(owner))
    }

    /// Checks `call`, a call of `method` through an object of `class` or
    /// through `super()` in a method of `class`. When `method` is the
    /// `__init__` of `Raisable`, it keeps the arguments in `args`, which
    /// may set [`Self::any_args`]. The `__init__` of `OSError` reads the
    /// arguments only for a class with its own `__init__`, and reads two
    /// arguments or more as an errno and a text, which the compiler
    /// refuses.
    pub(super) fn check_raisable_init(
        &self,
        call: &ast::ExprCall,
        class: ClassId,
        method: Method<'_>,
    ) -> Result<(), Error> {
        let init = self.method(self.raisable(), "__init__");
        if !init.is_some_and(|init| std::ptr::eq(init.def, method.def)) {
            return Ok(());
        }
        let str = |arg: &ast::Expr| self.rep_of(expr_shape(self.model(), arg)) == Some(Rep::Str);
        if many_args(call) || !call.arguments.args.iter().all(str) {
            self.any_args.set(true);
        }
        if !self.is_os_error(class) {
            return Ok(());
        }
        if !self.has_own_init(class) {
            return Err(unsupported(call, "a call of the __init__ of an OSError"));
        }
        self.check_os_error(call, class, many_args(call))
    }

    /// A new object of `class`, a class of `exceptions.py`, with `args` as
    /// its `args`.
    fn exception_from_args(&self, class: ClassId, args: Expr) -> Expr {
        self.classes.borrow_mut().instantiated.insert(class);
        match self.copy_init(class) {
            Some(init) => quiet_call(
                self.new_from_args_func(class, init),
                vec![args],
                Rep::Object(class),
            ),
            None => Expr::New {
                class,
                fields: vec![args],
            },
        }
    }

    /// The `__init__` of `exceptions.py` that a new object of `class` runs
    /// with the tuple of its arguments, as `SystemExit_init` of CPython
    /// runs. `None` when the nearest `__init__` is the one of `Raisable`,
    /// which keeps `args` alone, or one of the program.
    fn copy_init(&self, class: ClassId) -> Option<FuncId> {
        let (owner, _) = self.classes.borrow().find_method(class, "__init__")?;
        if owner == self.raisable() || self.prelude_file(owner).is_none() {
            return None;
        }
        Some(self.method(owner, "__init__")?.func())
    }

    /// The call of `init`, an `__init__` of `exceptions.py`, on `object`
    /// with `args`, the tuple of the arguments.
    fn init_call(&self, init: FuncId, object: Expr, args: Expr) -> Expr {
        let self_rep = *(self.funcs.borrow().get(init).params.first()).expect("a method has self");
        quiet_call(init, vec![widen(object, self_rep), args], Rep::None)
    }

    /// The function that creates an object of `class` from the tuple of its
    /// arguments, which runs `init`, the `__init__` of `exceptions.py` of
    /// the class.
    fn new_from_args_func(&self, class: ClassId, init: FuncId) -> FuncId {
        if let Some(func) = self.exception_funcs.copy_news.borrow().get(&class) {
            return *func;
        }
        let tuple = Rep::Object(self.object_tuple_class());
        let object = Rep::Object(class);
        let func = self.reserve_quiet(vec![tuple], object);
        self.exception_funcs
            .copy_news
            .borrow_mut()
            .insert(class, func);
        let body = vec![
            Stmt::Assign {
                targets: vec![Place::Local(VarId::new(1))],
                value: Expr::Empty(class),
            },
            Stmt::Expr(self.init_call(init, param(1, object), param(0, tuple))),
            Stmt::Return(Some(param(1, object))),
        ];
        self.define_with(func, false, &[object], body);
        func
    }

    /// Returns `true` if `class` is `KeyError` or descends from it, `false`
    /// otherwise.
    fn is_key_error(&self, class: ClassId) -> bool {
        self.descends(class, self.cached_exception("KeyError"))
    }

    /// The tuple of the arguments by place of `call`, as the `args` of an
    /// exception. The `str` of a `KeyError`, a `key` exception, with one
    /// argument is the `repr` of the argument, and needs no [`Self::arg_str`].
    pub(super) fn args_tuple(&self, call: &ast::ExprCall, key: bool) -> Result<Expr, Error> {
        let args = &call.arguments.args;
        if args.iter().any(ast::Expr::is_starred_expr) {
            self.any_args.set(true);
            let list = self.prelude_class(PreludeClass::List);
            let list = self.list_of_items(list, args, self.site(call.range()))?;
            return self.prelude_call(call, ("tuple", "list_tuple"), vec![list]);
        }
        let values = (args.iter())
            .map(|arg| Ok((arg, self.expr(arg)?)))
            .collect::<Result<_, Error>>()?;
        self.tuple_of_args(values, key)
    }

    /// The tuple of `values`, the values of the arguments by place of the
    /// creation of an exception, each with its node, as [`Self::args_tuple`]
    /// gives it.
    fn tuple_of_args(&self, values: Vec<(&ast::Expr, Expr)>, key: bool) -> Result<Expr, Error> {
        let tuple = self.object_tuple_class();
        let many = values.len() > 1;
        let items = (values.into_iter())
            .map(|(arg, value)| {
                if many || (!key && value.rep() != Rep::Str) {
                    self.any_args.set(true);
                }
                (self.coerce(value, Rep::Uniform))
                    .ok_or_else(|| self.unsupported_type(arg, "an argument of this type"))
            })
            .collect::<Result<_, _>>()?;
        Ok(self.any_tuple_of(tuple, items))
    }

    /// The `args` of an exception made without arguments.
    fn empty_args(&self) -> Expr {
        self.any_tuple_of(self.object_tuple_class(), Vec::new())
    }

    /// Notes an assignment to the field `name` of an object of `class`. An
    /// assignment to `args` of an exception may put any value in the tuple,
    /// which [`Self::arg_str`] then has to convert. The assignment of the
    /// `__init__` of `Raisable` keeps the arguments of a call, which
    /// [`Self::check_raisable_init`] notes.
    pub(super) fn note_args_assignment(&self, class: ClassId, name: &str) {
        if name == "args" && !self.in_prelude() && self.descends(class, self.raisable()) {
            self.any_args.set(true);
        }
    }

    /// `call`, a call of `arg_str` of the intrinsics, the `str` of `value`.
    /// The code of the function that it calls converts any value once the
    /// program creates an exception that sets [`Self::any_args`], and
    /// takes the value for a `str` before that.
    pub(super) fn arg_str(&self, call: &ast::ExprCall, value: Expr) -> Expr {
        let site = self.site(call.range());
        let args = vec![self.uniform(value)];
        if let Some(func) = self.exception_funcs.arg_str.get() {
            return generated_call(func, args, Rep::Str, site);
        }
        let func = self.reserve(vec![Rep::Uniform], Rep::Str);
        self.exception_funcs.arg_str.set(Some(func));
        let any_args = |this: &Self| this.any_args.get();
        self.define_later(func, false, any_args, |this, any_args| {
            let value = param(0, Rep::Uniform);
            let str = match any_args {
                true => {
                    for class in this.str_classes_in(Some(Shape::Any)) {
                        this.class_str_or_repr(class, false);
                    }
                    Expr::UniformStr {
                        value: Box::new(value),
                        site: Site::Caller,
                    }
                }
                false => this.as_rep(value, Rep::Str),
            };
            Ok(vec![Stmt::Return(Some(str))])
        });
        generated_call(func, args, Rep::Str, site)
    }

    /// The class `Raisable` of `exceptions.py`, the root of every exception.
    pub(super) fn raisable(&self) -> ClassId {
        self.cached_exception("Raisable")
    }

    /// The class `name` of `exceptions.py`, which the first call finds. The
    /// module has to have the class.
    pub(super) fn cached_exception(&self, name: &'static str) -> ClassId {
        if let Some(class) = self.exception_funcs.classes.borrow().get(name) {
            return *class;
        }
        let class = (self.exception_named(name)).expect("a class of exceptions.py");
        self.exception_funcs
            .classes
            .borrow_mut()
            .insert(name, class);
        class
    }

    /// The function `new_C(text: str | None) -> Raisable` that creates an
    /// exception of `class`, without an argument when `text` is `None`. The
    /// first call for the class creates the function. The function has no
    /// frame and no test of the depth of the calls, so the emitter may call
    /// it to raise a `RecursionError` at the limit.
    fn new_from_text_func(&self, class: ClassId) -> FuncId {
        if let Some(func) = self.exception_funcs.news.borrow().get(&class) {
            return *func;
        }
        let root = self.raisable();
        let tuple = self.object_tuple_class();
        let func = self.reserve_quiet(vec![Rep::StrOrNone], Rep::Object(root));
        self.exception_funcs.news.borrow_mut().insert(class, func);
        self.classes.borrow_mut().instantiated.insert(class);
        let text = || param(0, Rep::StrOrNone);
        let arg = Expr::Narrow {
            value: Box::new(text()),
            rep: Rep::Str,
        };
        let arg = self.uniform(arg);
        let new = |items: Vec<Expr>| {
            let args = self.any_tuple_of(tuple, items);
            let new = self.exception_from_args(class, args);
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

    /// The link that `name` names when `value` is an exception, and `None`
    /// otherwise.
    pub(super) fn link_of(&self, value: &ast::Expr, name: &str) -> Option<Link> {
        let link = match name {
            "__cause__" => Link::Cause,
            "__context__" => Link::Context,
            "__suppress_context__" => Link::Suppress,
            _ => return None,
        };
        match self.rep_of(expr_shape(self.model(), value))? {
            Rep::Object(class) if self.descends(class, self.raisable()) => Some(link),
            _ => None,
        }
    }

    /// The read of `link` of the exception that `value` gives.
    pub(super) fn link_read(&self, value: &ast::Expr, link: Link) -> Result<Expr, Error> {
        let rep = match link {
            Link::Suppress => Rep::Bool,
            Link::Cause | Link::Context => {
                Rep::ObjectOrNone(self.cached_exception("BaseException"))
            }
        };
        Ok(Expr::Link {
            exception: Box::new(self.expr(value)?),
            link,
            rep,
        })
    }

    /// `value` as an exception or `None`, and `None` if `value` may be
    /// something else.
    fn exception_or_none(&self, value: Expr) -> Option<Expr> {
        let root = self.raisable();
        match value.rep() {
            Rep::None => {}
            Rep::Object(class) | Rep::ObjectOrNone(class) if self.descends(class, root) => {}
            _ => return None,
        }
        self.coerce(value, Rep::ObjectOrNone(root))
    }

    /// The assignment of `value` to `link` of the exception of `attr`. The
    /// value runs before the exception, as in CPython.
    pub(super) fn assign_link(
        &self,
        attr: &ast::ExprAttribute,
        link: Link,
        value: Expr,
    ) -> Result<Stmt, Error> {
        let refused = || unsupported(attr, "an assignment of this value to this attribute");
        let value = match (link, value.rep()) {
            (Link::Suppress, Rep::Bool) => value,
            (Link::Suppress, _) => return Err(refused()),
            (Link::Cause | Link::Context, _) => {
                self.exception_or_none(value).ok_or_else(refused)?
            }
        };
        self.chained.set(true);
        if link == Link::Context {
            self.context_written.set(true);
        }
        let mut stmts = Vec::new();
        let value = read(self.hold(&mut stmts, value));
        let exception = self.expr(&attr.value)?;
        if link == Link::Cause {
            let exception = self.hold(&mut stmts, exception);
            set_cause(&mut stmts, exception, value);
        } else {
            stmts.push(Stmt::SetLink {
                exception,
                link,
                value,
            });
        }
        Ok(Stmt::Expr(Expr::block(stmts, Expr::None)))
    }

    /// The `raise` of an exception of `class`, with `arg` as the text of its
    /// argument or without an argument, at `site`.
    pub(super) fn raise_builtin(&self, class: Class, arg: Option<Expr>, site: Site) -> Stmt {
        self.raise_class(self.exception_class(class), arg, site)
    }

    /// The value of `held`, a `str` or `None`, as a `str`. A `None` raises
    /// `TypeError` with `text` at `site`, at the end of `stmts`.
    pub(super) fn str_or_type_error(
        &self,
        stmts: &mut Vec<Stmt>,
        held: (Place, Rep),
        text: Expr,
        site: Site,
    ) -> Expr {
        stmts.push(Stmt::If {
            cond: Expr::IsNone(Box::new(read(held))),
            then: vec![self.raise_builtin(Class::TypeError, Some(text), site)],
            else_: Vec::new(),
        });
        self.as_rep(read(held), Rep::Str)
    }

    /// The `raise` of an exception of `class`, a class of `exceptions.py`,
    /// with `arg` as the text of its argument or without an argument, at
    /// `site`.
    fn raise_class(&self, class: ClassId, arg: Option<Expr>, site: Site) -> Stmt {
        let value = self.exception_from_text(class, arg, site);
        Stmt::Raise { value, site }
    }

    /// The `raise` that stops the program at `site` with the limit `text`,
    /// a sentence.
    pub(super) fn limit(&self, text: &str, site: Site) -> Stmt {
        self.raise_builtin(Class::Limit, Some(Expr::Str(text.to_owned())), site)
    }

    /// The `raise` that stops the program at `site` because the compiler
    /// does not support `what`, a name as the one of a refusal.
    pub(super) fn limit_unsupported(&self, what: &str, site: Site) -> Stmt {
        self.limit(&format!("{NOT_SUPPORTED}{what}"), site)
    }

    /// [`Self::limit_unsupported`] of `what` and then the name of the type
    /// of `value`, which the program finds when it runs, at `node`.
    pub(super) fn limit_of_type(
        &self,
        node: &impl Ranged,
        what: &str,
        value: Expr,
    ) -> Result<Stmt, Error> {
        let args = vec![Expr::Str(format!("{NOT_SUPPORTED}{what} ")), value];
        let text =
            self.prelude_call_at(node, ("operators", "with_type_name"), args, Site::Caller)?;
        Ok(self.raise_builtin(Class::Limit, Some(text), self.site(node.range())))
    }

    /// [`Self::raise_class`] with `text`, where the traceback adds `hint`,
    /// as [`Hinted::hint`] holds it, to the text.
    pub(super) fn raise_hinted(
        &self,
        class: ClassId,
        text: Expr,
        hint: Option<Expr>,
        site: Site,
    ) -> Vec<Stmt> {
        let Some(hint) = hint else {
            return vec![self.raise_class(class, Some(text), site)];
        };
        let mut stmts = Vec::new();
        let error = self.hold(
            &mut stmts,
            self.exception_from_text(class, Some(text), site),
        );
        stmts.push(Stmt::SetHint {
            exception: read(error),
            hint,
        });
        stmts.push(Stmt::Raise {
            value: read(error),
            site,
        });
        stmts
    }

    /// A new exception of `class`, a class of `exceptions.py`, with `arg`
    /// as the text of its argument or without an argument, for the
    /// `raise` at `site`.
    pub(super) fn exception_from_text(
        &self,
        class: ClassId,
        arg: Option<Expr>,
        site: Site,
    ) -> Expr {
        let root = self.raisable();
        let text = self
            .coerce(arg.unwrap_or(Expr::None), Rep::StrOrNone)
            .expect("a str or None as the text of an exception");
        let new = self.new_from_text_func(class);
        // The creation of the exception may trap for want of memory, and the
        // trap belongs to the site of the raise.
        generated_call(new, vec![text], Rep::Object(root), site)
    }

    /// `raise E`, `raise E(...)`, `raise c` and `raise e`, where `E` is a
    /// class of the builtins, `c` a class value of one and `e` an object of
    /// one, each with a cause after `from` or without.
    pub(super) fn raise(&self, r: &ast::StmtRaise) -> Result<Stmt, Error> {
        let site = self.site(r.range());
        let Some(exc) = r.exc.as_deref() else {
            // The exception of a handler is the handled exception, so the
            // handler needs no test.
            if self.in_handler() {
                return Ok(Stmt::Reraise);
            }
            let text = Expr::Str("No active exception to reraise".to_owned());
            let class = self.exception_class(Class::RuntimeError);
            return Ok(Stmt::RaiseHandled {
                missing: self.exception_from_text(class, Some(text), site),
                site,
            });
        };
        let raised = self.raised(exc, site)?;
        let Some(cause) = r.cause.as_deref() else {
            let value = self.operand_as_raisable(exc, raised)?;
            return Ok(Stmt::Raise { value, site });
        };
        self.chained.set(true);
        // The operand and the cause run before the second phase of each.
        let mut stmts = Vec::new();
        let raised = self.hold_raised(&mut stmts, raised);
        let caused = self.raised(cause, site)?;
        let caused = self.hold_raised(&mut stmts, caused);
        let value = self.operand_as_raisable(exc, raised)?;
        let object = self.hold(&mut stmts, value);
        let value = self.raised_value(cause, caused)?;
        let value = (self.exception_or_none(value))
            .ok_or_else(|| self.unsupported_type(cause, "a cause of this type"))?;
        set_cause(&mut stmts, object, value);
        let value = Expr::block(stmts, read(object));
        Ok(Stmt::Raise { value, site })
    }

    /// `raised` with the value that the first phase evaluated in a hidden
    /// local, so that the second phase runs after `stmts`.
    fn hold_raised(&self, stmts: &mut Vec<Stmt>, raised: Raised) -> Raised {
        match raised {
            Raised::Object(value) => Raised::Object(read_held(self.hold_value(stmts, value))),
            Raised::Value(value, found) => Raised::Value(read(self.hold(stmts, value)), found),
            Raised::Class(reads, class) => {
                stmts.extend(reads);
                Raised::Class(Vec::new(), class)
            }
        }
    }

    /// A new object of `class`, a builtin exception, with the one argument
    /// `arg`.
    fn exception_of_arg(&self, class: ClassId, arg: &ast::Expr, site: Site) -> Result<Expr, Error> {
        let value = self.expr(arg)?;
        let key = self.is_key_error(class);
        if value.rep() == Rep::Str && !key {
            return Ok(self.exception_from_text(class, Some(value), site));
        }
        let args = self.tuple_of_args(vec![(arg, value)], key)?;
        Ok(self.exception_from_args(class, args))
    }

    /// `a`, an `assert`, which raises `AssertionError` at the condition when
    /// it is false. The message runs only then.
    pub(super) fn assert(&self, a: &ast::StmtAssert) -> Result<Stmt, Error> {
        let site = self.site(a.test.range());
        let class = self.cached_exception("AssertionError");
        let value = match a.msg.as_deref() {
            Some(msg) => self.exception_of_arg(class, msg, site)?,
            None => self.exception_from_text(class, None, site),
        };
        let root = Rep::Object(self.raisable());
        let value = self.coerce(value, root).expect("an exception");
        Ok(Stmt::If {
            cond: self.truth_of(&a.test)?,
            then: Vec::new(),
            else_: vec![Stmt::Raise { value, site }],
        })
    }

    /// The first phase of the `raise` of `exc` at `site`, which evaluates
    /// `exc`. A call of a class and a builtin class create their object
    /// here. A class of the program and a class value wait for
    /// [`Self::operand_as_raisable`], as `do_raise` of CPython creates them after
    /// it evaluates the cause. A builtin class runs no code of the program,
    /// so the order does not show.
    fn raised(&self, exc: &ast::Expr, site: Site) -> Result<Raised, Error> {
        let refused = || unsupported(exc, "a raise of this exception");
        let call = match exc {
            ast::Expr::Call(call) => Some(call),
            _ => None,
        };
        let class = call.map_or(exc, |call| &*call.func);
        Ok(match (expr_shape(self.model(), class), call) {
            (Some(Shape::Class(id)), _)
                if !self.is_alias(class)
                    && let Some(class) = self.builtin_exception(&id) =>
            {
                let args = call.map_or(&[][..], |call| &call.arguments.args);
                let keywords = call.is_some_and(|call| !call.arguments.keywords.is_empty());
                Raised::Object(match args {
                    [] if !keywords => self.exception_from_text(class, None, site),
                    [arg] if !keywords && !arg.is_starred_expr() => {
                        self.exception_of_arg(class, arg, site)?
                    }
                    _ => {
                        let call = call.expect("a call, since a class alone has no argument");
                        self.exception_of_call(call, class)?
                    }
                })
            }
            // The name of a class of the program needs no class object.
            (Some(Shape::Class(_)), None)
                if let Some(class) = self.class_named(exc)
                    && self.is_program_exception(class) =>
            {
                Raised::Class(self.name_check(Binding::Class(class), exc)?, class)
            }
            // A class value, which a call may give too.
            _ if let Some(found) = self.class_value_of(exc)
                && self.descends(found.class(), self.raisable()) =>
            {
                Raised::Value(self.expr(exc)?, found)
            }
            // A builtin class that `exceptions.py` does not define.
            (Some(Shape::Class(id) | Shape::SubclassOf(id)), _)
                if is_builtins(self.model().db(), id.file)
                    && self.builtin_exception(&id).is_none() =>
            {
                return Err(refused());
            }
            _ => Raised::Object(self.expr(exc)?),
        })
    }

    /// The second phase of the `raise` of `exc`, which creates the object
    /// of the class or the class value that `raised` holds and gives the
    /// exception as a `Raisable`.
    fn operand_as_raisable(&self, exc: &ast::Expr, raised: Raised) -> Result<Expr, Error> {
        let value = self.raised_value(exc, raised)?;
        let root = self.raisable();
        match value.rep() {
            Rep::Object(class) if self.descends(class, root) => {
                Ok(self.coerce(value, Rep::Object(root)).expect("an exception"))
            }
            _ => Err(unsupported(exc, "a raise of this exception")),
        }
    }

    /// The value of `exc` that the second phase gives, with the object of
    /// the class or the class value that `raised` holds.
    fn raised_value(&self, exc: &ast::Expr, raised: Raised) -> Result<Expr, Error> {
        Ok(match raised {
            Raised::Object(value) => value,
            Raised::Class(reads, class) => {
                Expr::block(reads, self.program_exception_without_args(exc, class)?)
            }
            // A raise of a class value raises an object made without
            // arguments.
            Raised::Value(value, found) => {
                let copies = |value: Expr, _: &[HeldNode]| {
                    self.exception_of_class_value(exc, value, (self.empty_args(), false), found)
                };
                let rep = (exc, Rep::Object(found.class()), Some(&copies as Copies<'_>));
                self.switch_on_class_as((value, None), found, rep, |arm, _| {
                    self.program_exception_without_args(exc, arm).map(Ok)
                })?
            }
        })
    }
}

/// Refuses `call`, the creation of an exception, when it has an argument
/// by name.
fn refuse_keywords(call: &ast::ExprCall) -> Result<(), Error> {
    match call.arguments.keywords.is_empty() {
        true => Ok(()),
        false => Err(unsupported(call, "an exception with an argument by name")),
    }
}

/// Returns `true` if `call` may pass more than one argument by place,
/// `false` otherwise.
fn many_args(call: &ast::ExprCall) -> bool {
    call.arguments.args.len() > 1 || unpacks(call)
}

/// Sets the cause of the exception that `exception` holds to `value`, at
/// the end of `stmts`, and sets `__suppress_context__`, as
/// `PyException_SetCause` of CPython does.
fn set_cause(stmts: &mut Vec<Stmt>, exception: (Place, Rep), value: Expr) {
    stmts.extend([
        Stmt::SetLink {
            exception: read(exception),
            link: Link::Cause,
            value,
        },
        Stmt::SetLink {
            exception: read(exception),
            link: Link::Suppress,
            value: Expr::Bool(true),
        },
    ]);
}

/// The read of each class of `type_`, the read of a class or a tuple of
/// them, as an `except` has.
pub(super) fn except_reads(type_: &ast::Expr) -> &[ast::Expr] {
    match type_ {
        ast::Expr::Tuple(tuple) => &tuple.elts,
        _ => std::slice::from_ref(type_),
    }
}
