//! The names that an import binds, read as values.

use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextSize};

use super::{Imported, Lowering, params_of, unsupported};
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
        let (imported, from, member) = self.imported_member(expr)?;
        (from == module).then_some((imported, member))
    }

    /// The name of the import in `expr`, the module of the import, and the
    /// name in the module that `expr` reads. `None` when `expr` reads no
    /// name of a module.
    pub(super) fn imported_member<'e>(
        &self,
        expr: &'e ast::Expr,
    ) -> Option<(&'e ast::ExprName, String, String)> {
        let (imported, attr) = match expr {
            ast::Expr::Name(imported) => (imported, None),
            ast::Expr::Attribute(ast::ExprAttribute { value, attr, .. }) => match &**value {
                ast::Expr::Name(imported) => (imported, Some(attr.as_str())),
                _ => return None,
            },
            _ => return None,
        };
        let (module, member) = self.import_member(imported.id.as_str(), attr)?;
        Some((imported, module, member))
    }

    /// The module of the library of the import that binds `name`, and the name in the
    /// module that `name` reads, or `name.attr` with `attr`. `None` when
    /// they read no name of a module.
    pub(super) fn import_member(&self, name: &str, attr: Option<&str>) -> Option<(String, String)> {
        let (module, member) = {
            let names = self.namespace().borrow();
            let (_, Imported::Library { module, member }) = names.imports.get(name)? else {
                return None;
            };
            (module.clone(), member.clone())
        };
        if self.binds_locally(name) {
            return None;
        }
        match (member, attr) {
            (Some(member), None) => Some((module, member)),
            (None, Some(attr)) => Some((module, attr.to_owned())),
            _ => None,
        }
    }

    /// The name in `module` that `expr` reads, through a name that an
    /// import binds before `start`.
    pub(super) fn member_before(
        &self,
        module: &str,
        expr: &ast::Expr,
        start: TextSize,
    ) -> Option<String> {
        let (imported, member) = self.member_of(module, expr)?;
        self.imported_before(imported.id.as_str(), start)
            .then_some(member)
    }

    /// `value`, which reads a name of a module through `imported`. A read
    /// before the import raises `NameError`.
    pub(super) fn after_import(
        &self,
        imported: &ast::ExprName,
        value: Expr,
    ) -> Result<Expr, Error> {
        let (import, _) = *(self.namespace().borrow().imports)
            .get(imported.id.as_str())
            .expect("a declared import");
        self.after(Binding::Import(import), imported, value)
    }

    /// The member of `typing` that `decorator` reads, if an import binds it
    /// before the decorator.
    fn typing_decorator(&self, decorator: &ast::Decorator) -> Option<String> {
        self.member_before("typing", &decorator.expression, decorator.start())
    }

    /// Returns `true` if `decorator` reads `final` or `override` of
    /// `typing`, `false` otherwise. Each of the two gives back what it
    /// decorates.
    pub(super) fn is_marker(&self, decorator: &ast::Decorator) -> bool {
        matches!(
            self.typing_decorator(decorator).as_deref(),
            Some("final" | "override")
        )
    }

    /// Returns `true` if `decorator` reads `overload` of `typing`, `false`
    /// otherwise.
    pub(super) fn is_overload_decorator(&self, decorator: &ast::Decorator) -> bool {
        self.typing_decorator(decorator).as_deref() == Some("overload")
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
            .filter_map(|param| param.default())
            .map(|default| Ok(Stmt::Expr(self.expr(default)?)))
            .collect::<Result<_, Error>>()?;
        let annotations = params_of(def)
            .filter_map(|param| param.annotation())
            .chain(def.returns.as_deref());
        self.check_annotations(annotations)?;
        Ok(defaults)
    }
}
