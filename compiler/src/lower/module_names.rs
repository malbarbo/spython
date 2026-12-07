//! The names that CPython gives every module, or reads to find an attribute
//! of a module.

use ruff_python_ast as ast;
use ruff_python_ast::visitor::source_order::{self, SourceOrderVisitor};
use ruff_text_size::Ranged;

use super::unsupported;
use crate::Error;
use crate::cpython::names;

/// The names outside [`names::MODULE_GLOBALS`] that change the import of a
/// module or the read of an attribute of it, or that the type of a module
/// gives even when the module assigns them.
const LOOKUP: [&str; 5] = [
    "__class__",
    "__dict__",
    "__dir__",
    "__getattr__",
    "__path__",
];

/// Returns `true` if `name` is one of the names, `false` otherwise.
pub(super) fn is_reserved(name: &str) -> bool {
    names::MODULE_GLOBALS.contains(&name) || LOOKUP.contains(&name)
}

/// Refuses a statement or an expression of the module of `suite` that binds
/// or deletes one of the names, and a `global` of one in any function.
pub(super) fn check(suite: &[ast::Stmt]) -> Result<(), Error> {
    let mut bound = Bound::default();
    bound.visit_body(suite);
    bound.error.map_or(Ok(()), Err)
}

#[derive(Default)]
struct Bound {
    /// Whether the code is in a function, a class or a `lambda`, which binds
    /// its own names.
    nested: bool,
    error: Option<Error>,
}

impl Bound {
    fn bind(&mut self, name: &str, node: &impl Ranged) {
        if !self.nested {
            self.refuse(name, node);
        }
    }

    fn refuse(&mut self, name: &str, node: &impl Ranged) {
        if self.error.is_none() && is_reserved(name) {
            self.error = Some(unsupported(node, "an assignment to this name of a module"));
        }
    }

    fn inside(&mut self, visit: impl FnOnce(&mut Self)) {
        let outer = std::mem::replace(&mut self.nested, true);
        visit(self);
        self.nested = outer;
    }
}

impl<'a> SourceOrderVisitor<'a> for Bound {
    fn visit_stmt(&mut self, stmt: &'a ast::Stmt) {
        match stmt {
            // The decorators, the defaults and the bases run in the code
            // around the function or the class.
            ast::Stmt::FunctionDef(def) => {
                self.bind(&def.name, &def.name);
                for decorator in &def.decorator_list {
                    self.visit_decorator(decorator);
                }
                self.visit_parameters(&def.parameters);
                self.inside(|bound| bound.visit_body(&def.body));
            }
            ast::Stmt::ClassDef(def) => {
                self.bind(&def.name, &def.name);
                for decorator in &def.decorator_list {
                    self.visit_decorator(decorator);
                }
                if let Some(arguments) = &def.arguments {
                    self.visit_arguments(arguments);
                }
                self.inside(|bound| bound.visit_body(&def.body));
            }
            ast::Stmt::Global(global) => {
                for name in &global.names {
                    self.refuse(name, name);
                }
            }
            _ => source_order::walk_stmt(self, stmt),
        }
    }

    fn visit_expr(&mut self, expr: &'a ast::Expr) {
        match expr {
            ast::Expr::Name(name) if !name.ctx.is_load() => self.bind(&name.id, name),
            ast::Expr::Lambda(lambda) => {
                if let Some(parameters) = &lambda.parameters {
                    self.visit_parameters(parameters);
                }
                self.inside(|bound| bound.visit_expr(&lambda.body));
            }
            _ => source_order::walk_expr(self, expr),
        }
    }

    fn visit_alias(&mut self, alias: &'a ast::Alias) {
        let name = alias.asname.as_ref().unwrap_or(&alias.name);
        // `import a.b` binds `a`.
        self.bind(name.split('.').next().unwrap_or(name), name);
    }

    fn visit_except_handler(&mut self, handler: &'a ast::ExceptHandler) {
        let ast::ExceptHandler::ExceptHandler(node) = handler;
        if let Some(name) = &node.name {
            self.bind(name, name);
        }
        source_order::walk_except_handler(self, handler);
    }

    fn visit_pattern(&mut self, pattern: &'a ast::Pattern) {
        let name = match pattern {
            ast::Pattern::MatchAs(node) => node.name.as_ref(),
            ast::Pattern::MatchStar(node) => node.name.as_ref(),
            ast::Pattern::MatchMapping(node) => node.rest.as_ref(),
            _ => None,
        };
        if let Some(name) = name {
            self.bind(name, name);
        }
        source_order::walk_pattern(self, pattern);
    }
}
