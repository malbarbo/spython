//! The limit of the depth of an expression. The checker and the compiler
//! recurse over an expression, so one with no limit overflows their stack,
//! which ends the program without a message.

use ruff_db::diagnostic::Diagnostic;
use ruff_db::files::File;
use ruff_db::parsed::parsed_module;
use ruff_python_ast::visitor::{Visitor, walk_expr};
use ruff_python_ast::{Expr, Stmt};
use ruff_text_size::{Ranged, TextRange};
use ty_project::Db;

use crate::checker::{Level, make_lint_diagnostic};
use crate::lints::DEEP_EXPRESSION;

/// The most expressions one inside the other, a little over what CPython
/// 3.13 compiles: 9997 terms of `+`, or 4997 chained calls of a method.
const MAX_DEPTH: usize = 10_000;

/// The stack for a check and a compile of an expression of [`MAX_DEPTH`],
/// in a debug build too.
pub const STACK_SIZE: usize = 256 << 20;

/// An error for each expression of `files`, checked at `level`, over
/// [`MAX_DEPTH`].
pub(crate) fn deep_expressions(db: &dyn Db, files: &[File], level: Level) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    for &file in files {
        let parsed = parsed_module(db, db.program_file(file).python_file(db));
        diagnostics.extend(
            deep_ranges(parsed.load(db).suite())
                .into_iter()
                .map(|range| {
                    let message = format!("This expression has more than {MAX_DEPTH} levels");
                    make_lint_diagnostic(&DEEP_EXPRESSION, level, file, range, message)
                }),
        );
    }
    diagnostics
}

/// The range of each expression of `suite` over [`MAX_DEPTH`].
fn deep_ranges(suite: &[Stmt]) -> Vec<TextRange> {
    let mut depth = Depth::default();
    depth.visit_body(suite);
    depth.found
}

#[derive(Default)]
struct Depth {
    /// The count of the expressions around the visited one.
    around: usize,
    /// `true` when the outer expression has one over the limit inside.
    over: bool,
    found: Vec<TextRange>,
}

impl<'a> Visitor<'a> for Depth {
    fn visit_expr(&mut self, expr: &'a Expr) {
        self.around += 1;
        if self.around > MAX_DEPTH {
            self.over = true;
        } else {
            walk_expr(self, expr);
        }
        self.around -= 1;
        // One error for the whole expression.
        if self.around == 0 && std::mem::take(&mut self.over) {
            self.found.push(expr.range());
        }
    }
}

#[cfg(test)]
mod tests {
    use ruff_python_parser::parse_module;

    use super::*;

    /// The count of the expressions over the limit in a sum of `terms`.
    fn deep_in_a_sum(terms: usize) -> usize {
        let source = format!("x = {}\ny = 1\n", vec!["1"; terms].join(" + "));
        std::thread::Builder::new()
            .stack_size(STACK_SIZE)
            .spawn(move || {
                let module = parse_module(&source).expect("a sum");
                deep_ranges(module.suite()).len()
            })
            .expect("a thread")
            .join()
            .expect("the walk to end")
    }

    #[test]
    fn a_sum_over_the_limit_is_one_deep_expression() {
        assert_eq!(deep_in_a_sum(MAX_DEPTH), 0);
        assert_eq!(deep_in_a_sum(MAX_DEPTH + 1), 1);
        assert_eq!(deep_in_a_sum(MAX_DEPTH + 500), 1);
    }
}
