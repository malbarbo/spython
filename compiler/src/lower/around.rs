//! What is around a node of a file: its statements, its call and the start of
//! its `__qualname__`.

use ruff_python_ast as ast;
use ruff_python_ast::visitor::{Visitor, walk_arguments, walk_expr, walk_stmt};
use ruff_text_size::{Ranged, TextRange};

/// What is around a node of a file.
#[derive(Default)]
pub(super) struct Around<'a> {
    /// The start of the `__qualname__` of a function at the node.
    pub qualname: String,
    /// The arguments of the innermost call with the node in them.
    pub arguments: Option<TextRange>,
    /// The statements around the node inside the innermost `def` whose body
    /// has the node, from the outermost one.
    pub stmts: Vec<&'a ast::Stmt>,
}

impl<'a> Around<'a> {
    /// What is around the node at `range` of the file with `suite`.
    pub(super) fn of(suite: &'a [ast::Stmt], range: TextRange) -> Around<'a> {
        let mut search = Search {
            range,
            around: Around::default(),
        };
        search.visit_body(suite);
        search.around
    }
}

struct Search<'a> {
    range: TextRange,
    around: Around<'a>,
}

impl Search<'_> {
    /// Returns `true` if the node is inside `outer`, `false` otherwise.
    fn is_in(&self, outer: &impl Ranged) -> bool {
        outer.range().contains_range(self.range) && outer.range() != self.range
    }
}

impl<'a> Visitor<'a> for Search<'a> {
    fn visit_stmt(&mut self, stmt: &'a ast::Stmt) {
        if !self.is_in(stmt) {
            return;
        }
        self.around.stmts.push(stmt);
        // The defaults and the decorators run in the code around the `def`,
        // and so do the bases of a class.
        let (name, body, inside) = match stmt {
            ast::Stmt::FunctionDef(def) => (&def.name, &def.body, ".<locals>."),
            ast::Stmt::ClassDef(class) => (&class.name, &class.body, "."),
            _ => return walk_stmt(self, stmt),
        };
        if body
            .iter()
            .any(|stmt| stmt.range().contains_range(self.range))
        {
            self.around.qualname.push_str(name.as_str());
            self.around.qualname.push_str(inside);
            if stmt.is_function_def_stmt() {
                self.around.stmts.clear();
            }
            self.visit_body(body);
        } else {
            walk_stmt(self, stmt);
        }
    }

    fn visit_expr(&mut self, expr: &'a ast::Expr) {
        if !self.is_in(expr) {
            return;
        }
        match expr {
            ast::Expr::Lambda(lambda) if lambda.body.range().contains_range(self.range) => {
                self.around.qualname.push_str("<lambda>.<locals>.");
            }
            ast::Expr::Generator(generator)
                if !(generator.generators.first())
                    .is_some_and(|first| first.iter.range().contains_range(self.range)) =>
            {
                self.around.qualname.push_str("<genexpr>.");
            }
            _ => {}
        }
        walk_expr(self, expr);
    }

    fn visit_arguments(&mut self, arguments: &'a ast::Arguments) {
        if self.is_in(arguments) {
            self.around.arguments = Some(arguments.range());
            walk_arguments(self, arguments);
        }
    }
}

/// The `__qualname__` of `def`, a function of the file with `suite`.
pub(super) fn qualified_name(suite: &[ast::Stmt], def: &ast::StmtFunctionDef) -> String {
    Around::of(suite, def.range()).qualname + def.name.as_str()
}
