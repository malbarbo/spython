//! A class as a value, which is an object of the class `Type` of the
//! prelude.

use ruff_python_ast as ast;
use ty_python_semantic::types::lowering::{ClassId as CheckerClass, expr_shape};

use super::call::is_builtins;
use super::class::{generated_call, load_global, widen};
use super::{Error, Lowering, read, unsupported};
use crate::ir::{ClassId, Expr, Literal, Place, Rep, Site, Stmt};

/// The attributes of a class that its object of `Type` holds.
const TYPE_FIELDS: [&str; 3] = ["__name__", "__qualname__", "__module__"];

impl<'a, 'db> Lowering<'a, 'db> {
    /// The copy of `Type` of the prelude, the class of a class as a value.
    pub(super) fn type_class(&self) -> ClassId {
        self.prelude_class_named("type", "Type")
    }

    /// Returns `true` if `class` has an object of `Type` as its value,
    /// which a `class` statement of the program other than an `Enum` makes,
    /// `false` otherwise.
    pub(super) fn has_object(&self, class: ClassId) -> bool {
        let declared = self.classes.borrow().get(class).statement.is_some();
        declared && !self.in_prelude() && !self.is_enum(class) && self.copy_file(class).is_none()
    }

    /// Returns `true` if `class` is a builtin class, whose object comes from
    /// the table of `Builtins`, `false` otherwise.
    pub(super) fn is_builtin_class(&self, class: &CheckerClass) -> bool {
        !self.in_prelude() && is_builtins(self.model().db(), class.file)
    }

    /// Returns `true` if `attr` is an attribute of `class`, a class of the
    /// program or a builtin, that its object of `Type` holds, `false`
    /// otherwise.
    pub(super) fn is_value_field(&self, attr: &ast::ExprAttribute, class: &CheckerClass) -> bool {
        let id = self.classes.borrow().ids.get(class).copied();
        match id {
            Some(id) => self.is_type_field(attr, id),
            None => TYPE_FIELDS.contains(&attr.attr.as_str()) && self.is_builtin_class(class),
        }
    }

    /// Returns `true` if `attr` is an attribute of `class` that its object
    /// of `Type` holds, `false` otherwise. A class that assigns the name
    /// itself keeps its own.
    pub(super) fn is_type_field(&self, attr: &ast::ExprAttribute, class: ClassId) -> bool {
        TYPE_FIELDS.contains(&attr.attr.as_str())
            && (self.has_object(class) || self.is_enum(class))
            && (self.classes.borrow())
                .inherited(class, attr.attr.as_str())
                .is_none()
    }

    /// The value of `attr`, an attribute that [`Self::is_type_field`]
    /// accepts, in `object`, the object of a class.
    pub(super) fn type_field(
        &self,
        attr: &ast::ExprAttribute,
        object: Expr,
    ) -> Result<Expr, Error> {
        self.stored_attribute(attr, object, self.type_class())
    }

    /// The value of `class`, a class of the program that is an `Enum` or
    /// that [`Self::has_object`] accepts, read at `site`.
    pub(super) fn value_of_class(&self, class: ClassId, site: Site) -> Expr {
        match self.is_enum(class) {
            true => self.enum_value(class, site),
            false => self.class_object(class),
        }
    }

    /// `call`, a call of a value of `class`, a class of the program, or of
    /// a class that descends from it unless `exact`. The value runs, then
    /// the arguments, and the id that the object of the value holds picks
    /// the class whose `__init__` takes the arguments, as in CPython.
    pub(super) fn class_value_call(
        &self,
        call: &ast::ExprCall,
        class: ClassId,
        exact: bool,
    ) -> Result<Expr, Error> {
        let mut stmts = Vec::new();
        let callee = self.expr(&call.func)?;
        let callee = self.hold(&mut stmts, callee);
        let mut held = Vec::new();
        for arg in call.arguments.iter_source_order() {
            let spread = match arg {
                ast::ArgOrKeyword::Arg(arg) => arg.is_starred_expr(),
                ast::ArgOrKeyword::Keyword(keyword) => keyword.arg.is_none(),
            };
            if spread {
                return Err(unsupported(
                    arg.value(),
                    "a call of a class value with this argument",
                ));
            }
            let value = self.expr(arg.value())?;
            held.push(self.hold(&mut stmts, value));
        }
        let type_class = self.type_class();
        let first = (self.classes.borrow())
            .field_index(type_class, "first")
            .expect("the field first of Type");
        let id = Expr::Field {
            object: Box::new(read(callee)),
            class: type_class,
            field: first,
            rep: Rep::Int,
        };
        let id = read(self.hold(&mut stmts, id));
        let rep = self
            .rep_of(expr_shape(self.model(), call))
            .ok_or_else(|| unsupported(call, "a call of a class value"))?;
        let result = self.hidden_var(rep);
        let classes = match exact {
            true => vec![class],
            false => self.classes.borrow().descendants(class),
        };
        let mut arms = Vec::new();
        for arm in classes.into_iter().filter(|arm| self.has_object(*arm)) {
            *self.held_args.borrow_mut() = Some(held.clone());
            let value = self.construct_object(call, arm);
            *self.held_args.borrow_mut() = None;
            let value = self
                .coerce(value?, rep)
                .ok_or_else(|| unsupported(call, "a call of a class value"))?;
            let assign = Stmt::Assign {
                targets: vec![result],
                value,
            };
            arms.push((arm, vec![assign]));
        }
        stmts.push(Stmt::Switch {
            value: id,
            arms,
            complete: true,
        });
        Ok(Expr::block(stmts, read((result, rep))))
    }

    /// The class of `object`, an object of exactly `class`, as an object
    /// of `Type`. A copy of the prelude and a tuple have the object of
    /// their builtin.
    pub(super) fn class_of_object(&self, class: ClassId, object: Expr) -> Expr {
        let value = if self.is_enum(class) || self.has_object(class) {
            Expr::after(object, self.value_of_class(class, Site::NONE))
        } else {
            let name = self.type_name_of(class, object);
            self.builtin_named(name)
        };
        widen(value, Rep::Object(self.type_class()))
    }

    /// The object of `Type` for the builtin class `name`, which the table
    /// of `Builtins` of the prelude makes on the first read of the name.
    pub(super) fn builtin_object(&self, name: &str) -> Expr {
        self.builtin_named(Expr::Str(name.to_owned()))
    }

    /// [`Self::builtin_object`] for the name that `name` gives.
    fn builtin_named(&self, name: Expr) -> Expr {
        let builtins = self.prelude_class_named("type", "Builtins");
        let rep = Rep::Object(builtins);
        let cached = self.classes.borrow().builtins;
        let func = match cached {
            Some(func) => func,
            None => {
                let var = self.vars.borrow_mut().add_unnamed(rep);
                self.vars.borrow_mut().get_mut(var).flagged = true;
                let func = self.reserve(Vec::new(), rep);
                let table = self.new_copy(builtins, Vec::new(), Site::NONE);
                self.define(
                    func,
                    false,
                    vec![
                        Stmt::If {
                            cond: Expr::Defined(var),
                            then: Vec::new(),
                            else_: vec![Stmt::Assign {
                                targets: vec![Place::Global(var)],
                                value: table,
                            }],
                        },
                        Stmt::Return(Some(load_global(var, rep))),
                    ],
                );
                func
            }
        };
        self.classes.borrow_mut().builtins = Some(func);
        let table = generated_call(func, Vec::new(), rep, Site::NONE);
        let of = (self.method(builtins, "of"))
            .and_then(|method| method.func)
            .expect("the method of of Builtins");
        self.call_own(of, table, vec![name], Site::NONE)
    }

    /// The object of `Type` for `class`, a class of the program. The
    /// object is a global that the module makes when it starts.
    pub(super) fn class_object(&self, class: ClassId) -> Expr {
        let type_class = self.type_class();
        let mut classes = self.classes.borrow_mut();
        classes.instantiated.insert(type_class);
        classes.type_class = Some(type_class);
        let objects = &mut classes.objects;
        let index = match objects.iter().position(|object| *object == class) {
            Some(index) => index,
            None => {
                objects.push(class);
                objects.len() - 1
            }
        };
        Expr::member(type_class, index)
    }
}

/// The value of each field of the object of `Type` for `class`, a class
/// of the program named `name`.
pub(super) fn object_literals(class: ClassId, name: &str) -> Vec<Literal> {
    vec![
        Literal::Str(name.to_owned()),
        Literal::Str(name.to_owned()),
        Literal::Str("__main__".to_owned()),
        Literal::ClassId { class, last: false },
        Literal::ClassId { class, last: true },
    ]
}
