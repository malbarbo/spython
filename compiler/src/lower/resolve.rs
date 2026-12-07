//! The class or the function of a module that an expression reads by its
//! name or through the module.

use ruff_python_ast as ast;
use ty_python_semantic::types::lowering::{Shape, expr_shape};

use super::{Lowering, Namespace, unsupported};
use crate::Error;
use crate::ir::{Binding, Check, ClassId, Expr, FuncId, VarId};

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

    /// The site where `read`, the name of a class or of a function, raises
    /// when the name has no value, and `None` when it always has one. A
    /// read through a module needs [`Self::after_module`] too, which checks
    /// the name of the module.
    pub(super) fn read_check<'e>(
        &self,
        read: impl Into<ast::ExprRef<'e>>,
    ) -> Result<Option<Check>, Error> {
        match read.into() {
            ast::ExprRef::Name(name) => self.global_check(name),
            ast::ExprRef::Attribute(attr) if let Some(module) = self.module_of(&attr.value) => {
                Ok(Some(self.attribute_check(attr, module)))
            }
            read => Err(unsupported(&read, "a read of this form")),
        }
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
        let value = match self.read_check(read)? {
            Some(check) => Expr::After {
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
