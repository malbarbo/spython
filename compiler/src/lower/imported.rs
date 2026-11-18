//! The names that an import binds, read as values.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;

use super::{Lowering, params_of, unsupported};
use crate::Error;
use crate::ir::{Binding, Expr, Stmt};

impl Lowering<'_, '_> {
    /// The name of the import in `expr` and the name in `module` that
    /// `expr` reads, as `math.pi` reads `pi` through the module and `pi`
    /// reads it after `from math import pi`. `None` when `expr` reads no
    /// name of `module`.
    pub(super) fn member_of<'e>(
        &self,
        module: &str,
        expr: &'e ast::Expr,
    ) -> Option<(&'e ast::ExprName, String)> {
        let (imported, attr) = match expr {
            ast::Expr::Name(imported) => (imported, None),
            ast::Expr::Attribute(ast::ExprAttribute { value, attr, .. }) => match &**value {
                ast::Expr::Name(imported) => (imported, Some(attr.as_str())),
                _ => return None,
            },
            _ => return None,
        };
        let name = imported.id.as_str();
        if self
            .scope
            .borrow()
            .as_ref()
            .is_some_and(|scope| scope.is_local(name))
        {
            return None;
        }
        let member = {
            let imports = self.imports.borrow();
            let imported = imports.imported.get(name)?;
            if imported.module != module {
                return None;
            }
            imported.member.clone()
        };
        match (member, attr) {
            (Some(member), None) => Some((imported, member)),
            (None, Some(attr)) => Some((imported, attr.to_owned())),
            _ => None,
        }
    }

    /// `value`, which reads a name of a module through `imported`. A read
    /// before the import raises `NameError`.
    pub(super) fn after_import(
        &self,
        imported: &ast::ExprName,
        value: Expr,
    ) -> Result<Expr, Error> {
        let import = *self
            .imports
            .borrow()
            .ids
            .get(imported.id.as_str())
            .expect("a declared import");
        self.after(Binding::Import(import), imported, value)
    }

    /// Returns `true` if `decorator` reads `final` or `override` of
    /// `typing`, which an import binds before the decorator, `false`
    /// otherwise. Each of the two gives back what it decorates.
    pub(super) fn is_marker(&self, decorator: &ast::Decorator) -> bool {
        self.member_of("typing", &decorator.expression)
            .is_some_and(|(imported, member)| {
                matches!(member.as_str(), "final" | "override")
                    && self.imported_before(imported, decorator.start())
            })
    }

    /// Returns `true` if `decorator` reads `overload` of `typing`, which an
    /// import binds before the decorator, `false` otherwise.
    fn is_overload_decorator(&self, decorator: &ast::Decorator) -> bool {
        self.member_of("typing", &decorator.expression)
            .is_some_and(|(imported, member)| {
                member == "overload" && self.imported_before(imported, decorator.start())
            })
    }

    /// Returns `true` if `overload` of `typing` decorates `def`, `false`
    /// otherwise.
    pub(super) fn is_overload(&self, def: &ast::StmtFunctionDef) -> bool {
        def.decorator_list
            .iter()
            .any(|decorator| self.is_overload_decorator(decorator))
    }

    /// The code of `def`, an overload, which `next` follows. CPython binds
    /// the name of `def` to a function that raises, and the `def` of the
    /// implementation binds the name again, so the compiler takes the
    /// implementation alone. The overload still evaluates its defaults and
    /// its annotations.
    pub(super) fn overload(
        &self,
        def: &ast::StmtFunctionDef,
        next: Option<&ast::Stmt>,
    ) -> Result<Vec<Stmt>, Error> {
        if !matches!(next, Some(ast::Stmt::FunctionDef(next)) if next.name.as_str() == def.name.as_str())
        {
            return Err(unsupported(
                def,
                "an overload without a def of its name after it",
            ));
        }
        if let Some(decorator) = def
            .decorator_list
            .iter()
            .find(|decorator| !self.is_marker(decorator) && !self.is_overload_decorator(decorator))
        {
            return Err(unsupported(decorator, "this decorator of an overload"));
        }
        let defaults = params_of(def)
            .filter_map(|param| param.default.as_deref())
            .map(|default| Ok(Stmt::Expr(self.expr(default)?)))
            .collect::<Result<_, Error>>()?;
        // A function does not evaluate the annotations of a def inside it.
        if self
            .scope
            .borrow()
            .as_ref()
            .is_none_or(|scope| scope.class.is_some())
        {
            let annotations = params_of(def)
                .filter_map(|param| param.annotation())
                .chain(def.returns.as_deref());
            self.check_annotations(annotations)?;
        }
        Ok(defaults)
    }
}
