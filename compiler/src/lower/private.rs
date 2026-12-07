//! The private names, as `__x`. In the code of a class `C`, CPython reads
//! `__x` as `_C__x`, and the checker reads it as `__x`.

use std::collections::HashSet;

use ruff_python_ast as ast;
use ruff_python_ast::visitor::source_order::{self, SourceOrderVisitor};
use ruff_text_size::{Ranged, TextRange};

use super::unsupported;
use crate::Error;

/// Refuses a private name in the code of a class of `suite`, as a variable,
/// a parameter, an import or the name of a keyword argument. The name of an
/// attribute or of a method of the class may be private.
pub(super) fn check_names(suite: &[ast::Stmt]) -> Result<(), Error> {
    let mut names = Names::default();
    names.visit_body(suite);
    names.error.map_or(Ok(()), Err)
}

/// Returns `true` if a class changes `name`, `false` otherwise. CPython
/// takes the dots of an `import` for a part of the name, and binds the
/// name before the first one.
fn is_private(name: &str) -> bool {
    let bound = name.split('.').next().unwrap_or(name);
    bound.starts_with("__") && !bound.ends_with("__")
}

#[derive(Default)]
struct Names {
    in_class: bool,
    /// The names that the statements of the body of a class bind, which are
    /// attributes of the class.
    members: HashSet<TextRange>,
    error: Option<Error>,
}

impl Names {
    fn check(&mut self, name: &str, node: &impl Ranged) {
        if self.in_class
            && self.error.is_none()
            && is_private(name)
            && !self.members.contains(&node.range())
        {
            self.error = Some(unsupported(node, "a private name in a class"));
        }
    }

    fn add_members(&mut self, stmt: &ast::Stmt) {
        let targets = match stmt {
            ast::Stmt::FunctionDef(def) => {
                self.members.insert(def.name.range());
                return;
            }
            ast::Stmt::Assign(node) => node.targets.as_slice(),
            ast::Stmt::AnnAssign(node) => std::slice::from_ref(&*node.target),
            _ => return,
        };
        let names = targets.iter().filter(|target| target.is_name_expr());
        self.members.extend(names.map(Ranged::range));
    }
}

impl<'a> SourceOrderVisitor<'a> for Names {
    fn visit_stmt(&mut self, stmt: &'a ast::Stmt) {
        let ast::Stmt::ClassDef(def) = stmt else {
            source_order::walk_stmt(self, stmt);
            return;
        };
        // The decorators, the name and the bases belong to the code around
        // the class.
        for decorator in &def.decorator_list {
            self.visit_decorator(decorator);
        }
        self.visit_identifier(&def.name);
        if let Some(arguments) = &def.arguments {
            self.visit_arguments(arguments);
        }
        let outer = std::mem::replace(&mut self.in_class, true);
        if let Some(params) = &def.type_params {
            self.visit_type_params(params);
        }
        for stmt in &def.body {
            self.add_members(stmt);
        }
        self.visit_body(&def.body);
        self.in_class = outer;
    }

    fn visit_expr(&mut self, expr: &'a ast::Expr) {
        match expr {
            ast::Expr::Name(name) => self.check(&name.id, name),
            ast::Expr::Attribute(attr) => self.visit_expr(&attr.value),
            _ => source_order::walk_expr(self, expr),
        }
    }

    fn visit_identifier(&mut self, identifier: &'a ast::Identifier) {
        self.check(identifier, identifier);
    }
}
