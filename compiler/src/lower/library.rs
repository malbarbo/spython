//! The functions of the prelude that a traceback shows as functions of
//! the standard library of CPython.

use ruff_python_ast as ast;

use super::Lowering;
use crate::ir::Site;

impl Lowering<'_, '_> {
    /// The site of every instruction of `def` when a traceback shows it as
    /// a function of the standard library, and `None` otherwise.
    pub(super) fn library_frame(&self, def: &ast::StmtFunctionDef) -> Option<Site> {
        self.enum_frame(def)
    }

    /// The site of the line `line` of the function `name` of the file
    /// `path` of the standard library, whose code is `code`.
    pub(super) fn library_site(&self, path: &str, name: &str, line: usize, code: &str) -> Site {
        self.add_site(
            format!("{path}\n{name}"),
            line,
            format!("  File \"{path}\", line {line}, in {name}\n{code}"),
        )
    }
}
