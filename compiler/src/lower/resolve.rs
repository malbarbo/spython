//! The class, the function or the type of a module that an expression reads
//! by its name or through the module.

use ruff_python_ast as ast;

use super::declare::Imported;
use super::scope::Namespace;
use super::shapes::{Shape, expr_shape};
use super::{Lowering, Unit, unsupported};
use crate::Error;
use crate::ir::{Binding, Check, ClassId, Expr, FuncId, Stmt, VarId};

/// What a name of a class, of a function or of a type of a module gives.
pub(super) enum Named {
    Class(ClassId),
    /// A name with two `class` statements where the checker does not tell
    /// the class, as in a function or through a module.
    Classes,
    Func(FuncId),
    /// A name with more than one `def`, with the global that holds the
    /// place of the last `def` that ran.
    Redefined(VarId, Vec<FuncId>),
    /// A type other than a class, as `A | B` or a `NewType`, with its
    /// global.
    Type {
        var: VarId,
        form: TypeForm,
    },
}

/// What a type other than a class gives when the program calls it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TypeForm {
    /// A `TypedDict`, whose call makes a `dict`.
    TypedDict,
    /// A class of the program with type arguments, as `C[int]`, whose call
    /// makes an object of the class.
    Class(ClassId),
    /// A `TypedDict` with type arguments.
    DictAlias,
    /// A name that takes two of these forms, where the checker does not tell
    /// the one that a function calls.
    Mixed,
    /// Another type, as `A | B` or a `NewType`.
    Other,
}

impl Named {
    /// The binding that tells whether the name has a value.
    pub(super) fn binding(&self) -> Option<Binding> {
        match self {
            Named::Class(class) => Some(Binding::Class(*class)),
            Named::Classes => None,
            Named::Func(func) => Some(Binding::Func(*func)),
            Named::Redefined(var, _) | Named::Type { var, .. } => Some(Binding::Global(*var)),
        }
    }
}

impl Namespace {
    /// The function or the type that the name `name` of the module gives.
    pub(super) fn named(&self, name: &str) -> Option<Named> {
        if let Some((current, defs)) = self.redefined.get(name) {
            return Some(Named::Redefined(*current, defs.clone()));
        }
        if let Some(func) = self.funcs.get(name) {
            return Some(Named::Func(*func));
        }
        Some(Named::Type {
            form: *self.type_forms.get(name)?,
            var: *self.vars.get(name)?,
        })
    }
}

/// What a name of a module of the program stands for.
pub(super) struct Origin<'a, 'db> {
    /// The module that defines the name.
    pub unit: &'a Unit<'a, 'db>,
    /// The name in that module.
    pub name: String,
    /// The name that an import binds where the code reads it, and `None`
    /// when the module that reads the name defines it.
    pub import: Option<Binding>,
}

impl<'a, 'db> Lowering<'a, 'db> {
    /// What the name `name` of `unit` stands for.
    pub(super) fn origin_of(&self, unit: &'a Unit<'a, 'db>, name: &str) -> Origin<'a, 'db> {
        match unit.names.borrow().imports.get(name) {
            Some((import, Imported::Name { module, name })) => Origin {
                unit: self.module_unit(*module),
                name: name.clone(),
                import: Some(Binding::Import(*import)),
            },
            _ => Origin {
                unit,
                name: name.to_owned(),
                import: None,
            },
        }
    }

    /// What `read`, the name of a global or an attribute of a module of the
    /// program, stands for, and `None` for another expression, for the name
    /// of a module and for a name of a `Known` module.
    pub(super) fn origin<'e>(&self, read: impl Into<ast::ExprRef<'e>>) -> Option<Origin<'a, 'db>> {
        match read.into() {
            ast::ExprRef::Name(name) => match self.import_of(&name.id) {
                Some((binding, Imported::Name { module, name })) => Some(Origin {
                    unit: self.module_unit(module),
                    name,
                    import: Some(binding),
                }),
                Some(_) => None,
                None => (!self.binds_locally(&name.id)).then(|| Origin {
                    unit: self.context.unit.get(),
                    name: name.id.to_string(),
                    import: None,
                }),
            },
            ast::ExprRef::Attribute(attr) => {
                let unit = self.module_unit(self.module_of(&attr.value)?);
                Some(self.origin_of(unit, &attr.attr))
            }
            _ => None,
        }
    }

    /// Returns `true` if `name` reads a name that the module or the function
    /// imports from another module of the program, `false` otherwise.
    pub(super) fn is_imported(&self, name: &ast::ExprName) -> bool {
        (self.origin(name)).is_some_and(|origin| origin.import.is_some())
    }

    /// The class, the function or the type of a module that `read` gives,
    /// and `None` when it reads none of them.
    pub(super) fn resolve<'e>(&self, read: impl Into<ast::ExprRef<'e>>) -> Option<Named> {
        let read = read.into();
        let origin = self.origin(read)?;
        let names = origin.unit.names.borrow();
        if let Some(named) = names.named(&origin.name) {
            return Some(named);
        }
        let classes = names.classes.get(&origin.name)?;
        // In a cycle of imports, another module may have either class.
        let shape = match read {
            ast::ExprRef::Name(name) if origin.import.is_none() => expr_shape(self.model(), name),
            _ => None,
        };
        let class = match (shape, classes.as_slice()) {
            (Some(Shape::Class(class)), _) => self.classes.borrow().ids.get(&class).copied(),
            (_, [class]) => Some(*class),
            _ => None,
        };
        Some(class.map_or(Named::Classes, Named::Class))
    }

    /// What the assignment of `value`, a type, to a name gives the name.
    pub(super) fn type_form(&self, value: &ast::Expr) -> TypeForm {
        let ast::Expr::Subscript(sub) = value else {
            return TypeForm::Other;
        };
        if let Some(class) = self.subscripted_class(sub) {
            return TypeForm::Class(class);
        }
        match self.resolve(&*sub.value) {
            Some(Named::Type {
                form: TypeForm::TypedDict | TypeForm::DictAlias,
                ..
            }) => TypeForm::DictAlias,
            _ => TypeForm::Other,
        }
    }

    /// The class that `read` gives, and `None` when it reads no class of
    /// the module or when the checker sees more than one class in it.
    pub(super) fn class_named<'e>(&self, read: impl Into<ast::ExprRef<'e>>) -> Option<ClassId> {
        match self.resolve(read)? {
            Named::Class(class) => Some(class),
            _ => None,
        }
    }

    /// The class that `read` gives, which reads a class, as
    /// [`Self::class_named`] tells, or the `cls` of the copy of a
    /// `classmethod` that the lowering is in.
    pub(super) fn class_read<'e>(&self, read: impl Into<ast::ExprRef<'e>>) -> Option<ClassId> {
        let read = read.into();
        self.class_named(read).or_else(|| match read {
            ast::ExprRef::Name(name) => self.class_of_cls(name),
            _ => None,
        })
    }

    /// The site where `read`, the name of what `binding` binds, raises when
    /// the name has no value, with the binding that tells it, and `None`
    /// when the name always has a value. A name that a module imports has a
    /// value after the import. A read through a module needs
    /// [`Self::after_module`] too, which checks the name of the module.
    pub(super) fn read_check<'e>(
        &self,
        binding: Binding,
        read: impl Into<ast::ExprRef<'e>>,
    ) -> Result<Option<(Binding, Check)>, Error> {
        let read = read.into();
        let check = match read {
            ast::ExprRef::Name(name) if let Some((local, _)) = self.local_import(&name.id) => {
                let check = self.local_import_check(name, local)?;
                return Ok(check.map(|check| (local, check)));
            }
            ast::ExprRef::Name(name) => self.global_check(name)?,
            ast::ExprRef::Attribute(attr) if let Some(module) = self.module_of(&attr.value) => {
                Some(self.attribute_check(attr, module))
            }
            read => return Err(unsupported(&read, "a read of this form")),
        };
        let Some(check) = check else {
            return Ok(None);
        };
        let import = self.origin(read).and_then(|origin| origin.import);
        let binding = import.unwrap_or(binding);
        if let Binding::Global(var) = binding {
            self.vars.borrow_mut().get_mut(var).flagged = true;
        }
        Ok(Some((binding, check)))
    }

    /// The statements that check `read`, the name of what `binding` binds,
    /// and none when the read always has a value.
    pub(super) fn name_check<'e>(
        &self,
        binding: Binding,
        read: impl Into<ast::ExprRef<'e>>,
    ) -> Result<Vec<Stmt>, Error> {
        Ok(match self.after(binding, read, Expr::None)? {
            Expr::None => Vec::new(),
            read => vec![Stmt::Expr(read)],
        })
    }

    /// Returns `true` if `read`, which gives a builtin, reads a variable or
    /// an attribute that holds it, as `V` after `V = ValueError`, `false`
    /// if it is the name of the builtin.
    pub(super) fn is_alias(&self, read: &ast::Expr) -> bool {
        match read {
            ast::Expr::Name(name) => self.is_variable(name.id.as_str()) || self.is_imported(name),
            _ => true,
        }
    }

    /// The statements that check `read`, which gives a builtin that the
    /// lowering uses without its value. Only an alias that may have no
    /// value needs them.
    pub(super) fn alias_check(&self, read: &ast::Expr) -> Result<Vec<Stmt>, Error> {
        if !self.is_alias(read) {
            return Ok(Vec::new());
        }
        if let ast::Expr::Name(name) = read
            && let Some(Named::Type { var, .. }) = self.resolve(name)
        {
            return self.name_check(Binding::Global(var), name);
        }
        Ok(match self.expr(read)? {
            Expr::None | Expr::Load { check: None, .. } => Vec::new(),
            read => vec![Stmt::Expr(read)],
        })
    }

    /// `value`, which needs the value that `binding` gives to `read`. A
    /// read before the binding raises, as [`Self::read_check`] tells.
    pub(super) fn after<'e>(
        &self,
        binding: Binding,
        read: impl Into<ast::ExprRef<'e>>,
        value: Expr,
    ) -> Result<Expr, Error> {
        let read = read.into();
        let value = Expr::checked(self.read_check(binding, read)?, value);
        match read {
            ast::ExprRef::Attribute(attr) => self.after_module(&attr.value, value),
            _ => Ok(value),
        }
    }
}
