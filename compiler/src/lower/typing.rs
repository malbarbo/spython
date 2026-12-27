//! The names of `typing`: its functions, and the decorators that the compiler
//! reads, as `overload`.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;

use super::imported::KnownRead;
use super::modules::Known;
use super::params::params_of;
use super::{Lowering, unsupported};
use crate::Error;
use crate::cpython::Class;
use crate::ir::{Expr, Stmt};

impl<'a> Lowering<'a, '_> {
    /// `call` of `member`, a function of `typing`, through `imported`.
    pub(super) fn typing_call(
        &self,
        call: &ast::ExprCall,
        read: KnownRead,
        member: &str,
    ) -> Result<Expr, Error> {
        let value = match member {
            "assert_never" => self.assert_never(call)?,
            _ => return Err(unsupported(call, "a call of this name of typing")),
        };
        self.after_known_read(read, value)
    }

    /// `assert_never(value)`, which the checker says never runs. The code
    /// runs only after a type that does not hold, which stops the program.
    fn assert_never(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let ([value], []) = (&*call.arguments.args, &*call.arguments.keywords) else {
            return Err(unsupported(call, "this call of assert_never"));
        };
        let mut stmts = Vec::new();
        // The checker narrows a name to `Never`, which has no rep, and a
        // read of a name does nothing else.
        if !value.is_name_expr() {
            stmts.push(Stmt::Expr(self.expr(value)?));
        }
        stmts.push(self.raise_stmt(
            Class::Limit,
            Some(Expr::Str(
                "assert_never ran, which the types of the program rule out".to_owned(),
            )),
            self.site(call.range()),
        ));
        Ok(Expr::Block {
            stmts,
            value: Box::new(Expr::None),
        })
    }

    /// The member of `typing` that `decorator` reads, if an import binds it
    /// before the decorator. A module of the prelude declares no imports, so
    /// its decorator is a name that a `from typing import` of the module
    /// binds.
    fn typing_decorator(&self, decorator: &ast::Decorator) -> Option<String> {
        if self.in_prelude() {
            let ast::Expr::Name(name) = &decorator.expression else {
                return None;
            };
            return (self.prelude_imports(Known::Typing, name.id.as_str()))
                .then(|| name.id.to_string());
        }
        self.member_before(Known::Typing, &decorator.expression, decorator.start())
    }

    /// Returns `true` if a `from module import name` of the module of the
    /// prelude where the lowering is binds `name`, `false` otherwise.
    pub(super) fn prelude_imports(&self, module: Known, name: &str) -> bool {
        let imports = |stmt: &ast::Stmt| match stmt {
            ast::Stmt::ImportFrom(from) => {
                from.module
                    .as_ref()
                    .is_some_and(|from| from == module.name())
                    && (from.names.iter())
                        .any(|alias| alias.name.as_str() == name && alias.asname.is_none())
            }
            _ => false,
        };
        self.context.unit.get().suite.iter().any(imports)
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
    /// implementation alone. The overload still evaluates its defaults.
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
        params_of(def)
            .filter_map(|param| param.default())
            .map(|default| Ok(Stmt::Expr(self.expr(default)?)))
            .collect()
    }

    /// The `def`s of `defs` other than the overloads, which the program
    /// never calls.
    pub(super) fn implementations(
        &self,
        defs: &[&'a ast::StmtFunctionDef],
    ) -> Vec<&'a ast::StmtFunctionDef> {
        defs.iter()
            .copied()
            .filter(|def| !self.is_overload(def))
            .collect()
    }
}
