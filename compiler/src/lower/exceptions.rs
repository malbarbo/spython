//! The functions that create the exceptions of the classes of
//! `exceptions.py` of the prelude.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;
use ty_python_semantic::types::lowering::{ClassId as CheckerClass, Shape};

use super::binding::unpacks;
use super::call::is_builtins;
use super::class::{generated_call, param, widen};
use super::{Lowering, unsupported};
use crate::Error;
use crate::cpython::Class;
use crate::ir::{ClassId, Expr, FuncId, Raising, Rep, Site, Stmt};

impl Lowering<'_, '_> {
    /// What the emitter needs of `exceptions.py` to raise an exception of
    /// each [`Class`] and to write the last line of a traceback.
    pub(super) fn emitted_exceptions(&self) -> Result<Raising, Error> {
        let news = (Class::ALL.iter())
            .map(|class| (*class, self.exception_new(self.exception_class(*class))))
            .collect();
        let last_line = self
            .prelude_named("exceptions", "last_line")?
            .expect("last_line in exceptions.py");
        Ok(Raising {
            root: self.raisable(),
            limit: self.exception_class(Class::Limit),
            last_line,
            news,
        })
    }

    /// The class of `exceptions.py` of the prelude that `class` names.
    pub(super) fn exception_class(&self, class: Class) -> ClassId {
        self.prelude_class_named("exceptions", class.name())
    }

    /// The copy of the class of `exceptions.py` that stands for `class`, a
    /// class of the builtins, and `None` when `exceptions.py` has no class
    /// of its name.
    pub(super) fn exception_copy(&self, class: &CheckerClass) -> Option<ClassId> {
        if !is_builtins(self.model().db(), class.file) {
            return None;
        }
        let unit = self.prelude_unit("exceptions")?;
        self.prelude_class_of(unit, &class.name)
    }

    /// Returns `true` if `class` is the copy of a class of `exceptions.py`
    /// other than `Raisable`, a builtin class of CPython, `false` otherwise.
    pub(super) fn is_exception_copy(&self, class: ClassId) -> bool {
        let root = self.raisable();
        class != root && self.copy_file(class).is_some() && self.descends(class, root)
    }

    /// `call`, a call of a value of `class`, a copy of a class of
    /// `exceptions.py`, or of a class that descends from it unless `exact`.
    /// The value runs, then the arguments, and the object of the class
    /// that the value holds keeps them in `args`.
    pub(super) fn exception_value_call(
        &self,
        call: &ast::ExprCall,
        class: ClassId,
        exact: bool,
    ) -> Result<Expr, Error> {
        if !call.arguments.keywords.is_empty() {
            return Err(unsupported(call, "an exception with an argument by name"));
        }
        let value = self.expr(&call.func)?;
        let args = self.args_tuple(call, false)?;
        self.new_of_value(call, value, args, (class, exact))
    }

    /// A new object of the class that `value` holds, a class value of
    /// `class` or of a class that descends from it unless `exact`, with
    /// `args` as its `args`, for `node`.
    pub(super) fn new_of_value(
        &self,
        node: &impl Ranged,
        value: Expr,
        args: Expr,
        (class, exact): (ClassId, bool),
    ) -> Result<Expr, Error> {
        let rep = Rep::Object(class);
        if exact {
            return Ok(Expr::after(value, self.new_with_args(class, args)));
        }
        // The value holds a class whose object the program makes, which a
        // later round of the lowering may find.
        let arms = move |this: &Self| {
            let classes = this.classes.borrow();
            (classes.descendants(class).into_iter())
                .filter(|arm| classes.instantiated.contains(arm))
                .collect::<Vec<_>>()
        };
        let args_rep = args.rep();
        let site = self.site(node.range());
        let type_class = self.type_class();
        self.late_call(
            node,
            (vec![value, args], rep, site),
            (arms(self), true),
            arms,
            move |this, arms| {
                let (field, field_rep) = this.named_field(type_class, "first");
                let id = Expr::Field {
                    object: Box::new(param(0, Rep::Object(type_class))),
                    class: type_class,
                    field,
                    rep: field_rep,
                };
                let arms = (arms.into_iter())
                    .map(|arm| {
                        let new = Expr::New {
                            class: arm,
                            fields: vec![param(1, args_rep)],
                        };
                        (arm, vec![Stmt::Return(Some(widen(new, rep)))])
                    })
                    .collect();
                Ok(vec![
                    Stmt::Switch {
                        value: id,
                        arms,
                        complete: true,
                    },
                    Stmt::Unreachable,
                ])
            },
        )
    }

    /// `call`, a call of `class`, a class of `exceptions.py`, which keeps
    /// the arguments in `args`, as `BaseException_new` of CPython does.
    /// CPython makes a subclass of `OSError` from two arguments or more,
    /// and the compiler refuses them, as it refuses an argument by name.
    pub(super) fn new_exception(
        &self,
        call: &ast::ExprCall,
        class: ClassId,
    ) -> Result<Expr, Error> {
        if !call.arguments.keywords.is_empty() {
            return Err(unsupported(call, "an exception with an argument by name"));
        }
        let os_error = self.exception_class(Class::OSError);
        let args = &call.arguments.args;
        if self.descends(class, os_error) && (args.len() > 1 || unpacks(call)) {
            return Err(unsupported(call, "an OSError with more than one argument"));
        }
        let args = self.args_tuple(call, self.is_key_error(class))?;
        Ok(self.new_with_args(class, args))
    }

    /// A new object of `class`, a class of `exceptions.py`, with `args` as
    /// its `args`.
    pub(super) fn new_with_args(&self, class: ClassId, args: Expr) -> Expr {
        self.classes.borrow_mut().instantiated.insert(class);
        Expr::New {
            class,
            fields: vec![args],
        }
    }

    /// Returns `true` if `class` is `KeyError` or descends from it, `false`
    /// otherwise.
    pub(super) fn is_key_error(&self, class: ClassId) -> bool {
        self.descends(class, self.prelude_class_named("exceptions", "KeyError"))
    }

    /// The tuple of the arguments by place of `call`, as the `args` of an
    /// exception. The `str` of a `KeyError`, a `key` exception, with one
    /// argument is the `repr` of the argument, and needs no [`Self::arg_str`].
    pub(super) fn args_tuple(&self, call: &ast::ExprCall, key: bool) -> Result<Expr, Error> {
        let args = &call.arguments.args;
        if args.iter().any(ast::Expr::is_starred_expr) {
            self.any_args.set(true);
            let list = self.prelude_class_named("list", "List");
            let list = self.list_of_items(list, args, self.site(call.range()))?;
            return self.module_call(call, "tuple", "list_tuple", vec![list]);
        }
        let values = (args.iter())
            .map(|arg| Ok((arg, self.expr(arg)?)))
            .collect::<Result<_, Error>>()?;
        self.tuple_of_args(values, key)
    }

    /// The tuple of `values`, the values of the arguments by place of the
    /// creation of an exception, each with its node, as [`Self::args_tuple`]
    /// gives it.
    pub(super) fn tuple_of_args(
        &self,
        values: Vec<(&ast::Expr, Expr)>,
        key: bool,
    ) -> Result<Expr, Error> {
        let tuple = self.uniform_copy().expect("the class Tuple of the prelude");
        let many = values.len() > 1;
        let items = (values.into_iter())
            .map(|(arg, value)| {
                if many || (!key && value.rep() != Rep::Str) {
                    self.any_args.set(true);
                }
                (self.coerce(value, Rep::Uniform))
                    .ok_or_else(|| unsupported(arg, "an argument of this type"))
            })
            .collect::<Result<_, _>>()?;
        Ok(self.copy_of_items(tuple, items))
    }

    /// `call`, a call of `arg_str` of the intrinsics, the `str` of `value`.
    /// The code of the function that it calls converts any value once the
    /// program creates an exception that sets [`Self::any_args`], and
    /// takes the value for a `str` before that.
    pub(super) fn arg_str(&self, call: &ast::ExprCall, value: Expr) -> Result<Expr, Error> {
        let value = self.coerce(value, Rep::Uniform).expect("a uniform value");
        let any_args = |this: &Self| this.any_args.get();
        let site = self.site(call.range());
        self.late_call(
            call,
            (vec![value], Rep::Str, site),
            (any_args(self), true),
            any_args,
            move |this, any_args| {
                let value = param(0, Rep::Uniform);
                let str = match any_args {
                    true => {
                        for class in this.str_classes_in(Some(Shape::Any)) {
                            this.class_conversion(class, false);
                        }
                        Expr::UniformStr {
                            value: Box::new(value),
                            site,
                        }
                    }
                    false => this.as_rep(value, Rep::Str),
                };
                Ok(vec![Stmt::Return(Some(str))])
            },
        )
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
    pub(super) fn exception_new(&self, object: ClassId) -> FuncId {
        if let Some(func) = self.exception_news.borrow().get(&object) {
            return *func;
        }
        let root = self.raisable();
        let tuple = self.uniform_copy().expect("the class Tuple of the prelude");
        let func = self.reserve_quiet(vec![Rep::StrOrNone], Rep::Object(root));
        self.exception_news.borrow_mut().insert(object, func);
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
        self.raise_object(self.exception_class(class), arg, site)
    }

    /// The `raise` of an exception of `object`, a class of `exceptions.py`,
    /// with `arg` as the text of its argument or without an argument, at
    /// `site`.
    pub(super) fn raise_object(&self, object: ClassId, arg: Option<Expr>, site: Site) -> Stmt {
        let root = self.raisable();
        let text = self
            .coerce(arg.unwrap_or(Expr::None), Rep::StrOrNone)
            .expect("a str or None as the text of an exception");
        let new = self.exception_new(object);
        // The creation of the exception may trap for want of memory, and the
        // trap belongs to the site of the raise.
        let value = generated_call(new, vec![text], Rep::Object(root), site);
        Stmt::Raise { value, site }
    }
}
