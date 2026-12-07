//! The class or the function of a module that an expression reads by its
//! name or through the module.

use ruff_python_ast as ast;
use ty_python_semantic::types::lowering::{Shape, expr_shape};

use super::{Lowering, Namespace, unsupported};
use crate::Error;
use crate::ir::{Binding, Check, ClassId, Expr, FuncId, Stmt, VarId};

/// What a name of a class or of a function of a module gives.
pub(super) enum Named {
    Class(ClassId),
    /// A name with two `class` statements where the checker does not tell
    /// the class, as in a function or through a module.
    Classes,
    Func(FuncId),
    /// A name with more than one `def`, with the global that holds the
    /// place of the last `def` that ran.
    Redefined(VarId, Vec<FuncId>),
}

impl Namespace {
    /// The function that the name `name` of the module gives.
    fn function(&self, name: &str) -> Option<Named> {
        if let Some((current, defs)) = self.redefined.get(name) {
            return Some(Named::Redefined(*current, defs.clone()));
        }
        Some(Named::Func(*self.funcs.get(name)?))
    }
}

impl Lowering<'_, '_> {
    /// The class or the function of the module that `read` gives, and
    /// `None` when it reads neither.
    pub(super) fn resolve<'e>(&self, read: impl Into<ast::ExprRef<'e>>) -> Option<Named> {
        let name = match read.into() {
            ast::ExprRef::Name(name) => name,
            ast::ExprRef::Attribute(attr) => {
                let unit = self.module_unit(self.module_of(&attr.value)?);
                let names = unit.names.borrow();
                return names.function(&attr.attr).or_else(|| {
                    Some(match names.classes.get(attr.attr.as_str())?.as_slice() {
                        [class] => Named::Class(*class),
                        // In a cycle of imports, the module may have either
                        // class.
                        _ => Named::Classes,
                    })
                });
            }
            _ => return None,
        };
        let id = name.id.as_str();
        if self.binds_locally(id) {
            return None;
        }
        let names = self.namespace().borrow();
        if let Some(function) = names.function(id) {
            return Some(function);
        }
        let classes = names.classes.get(id)?;
        let class = match (expr_shape(self.model(), name), classes.as_slice()) {
            (Some(Shape::Class(class)), _) => self.classes.borrow().ids.get(&class).copied(),
            (_, [class]) => Some(*class),
            _ => None,
        };
        Some(class.map_or(Named::Classes, Named::Class))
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
    /// when the name always has a value. A read through a module needs
    /// [`Self::after_module`] too, which checks the name of the module.
    pub(super) fn read_check<'e>(
        &self,
        binding: Binding,
        read: impl Into<ast::ExprRef<'e>>,
    ) -> Result<Option<(Binding, Check)>, Error> {
        let check = match read.into() {
            ast::ExprRef::Name(name) => self.global_check(name)?,
            ast::ExprRef::Attribute(attr) if let Some(module) = self.module_of(&attr.value) => {
                Some(self.attribute_check(attr, module))
            }
            read => return Err(unsupported(&read, "a read of this form")),
        };
        let Some(check) = check else {
            return Ok(None);
        };
        if let Binding::Global(var) = binding {
            self.vars.borrow_mut().get_mut(var).flagged = true;
        }
        Ok(Some((binding, check)))
    }

    /// The statements that check `read`, which gives `class`, and none when
    /// the read always has a value.
    pub(super) fn class_check(&self, read: &ast::Expr, class: ClassId) -> Result<Vec<Stmt>, Error> {
        Ok(match self.after(Binding::Class(class), read, Expr::None)? {
            Expr::None => Vec::new(),
            read => vec![Stmt::Expr(read)],
        })
    }

    /// Returns `true` if `read`, which gives a builtin, reads a variable or
    /// an attribute that holds it, as `V` after `V = ValueError`, `false`
    /// if it is the name of the builtin.
    pub(super) fn is_alias(&self, read: &ast::Expr) -> bool {
        match read {
            ast::Expr::Name(name) => self.is_variable(name.id.as_str()),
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
        let value = match read {
            ast::Expr::Name(name) if let Some(var) = self.type_form(name) => {
                self.after(Binding::Global(var), name, Expr::None)?
            }
            _ => self.expr(read)?,
        };
        Ok(match value {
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
        let value = match self.read_check(binding, read)? {
            Some((binding, check)) => Expr::After {
                binding,
                check,
                value: Box::new(value),
            },
            None => value,
        };
        match read {
            ast::ExprRef::Attribute(attr) => self.after_module(&attr.value, value),
            _ => Ok(value),
        }
    }
}
