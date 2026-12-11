//! The functions of the prelude that a traceback shows as functions of
//! the standard library of CPython.

use ruff_python_ast as ast;

use super::Lowering;
use crate::cpython::re::{FRAMES, INIT};
use crate::ir::Site;

impl Lowering<'_, '_> {
    /// The site of every instruction of `def` when a traceback shows it as
    /// a function of the standard library, and `None` otherwise.
    pub(super) fn library_frame(&self, def: &ast::StmtFunctionDef) -> Option<Site> {
        self.enum_frame(def).or_else(|| self.re_frame(def))
    }

    /// The site of every instruction of `def` when it is a function of
    /// `re.py` that a traceback shows as a function of `re/__init__.py`,
    /// and `None` otherwise.
    fn re_frame(&self, def: &ast::StmtFunctionDef) -> Option<Site> {
        let unit = self.unit.get();
        // A method of `Pattern` may have the name of a function of the module.
        let own = unit.defs.get(def.name.as_str())?;
        if unit.prelude() != Some("re") || !std::ptr::eq(*own, def) {
            return None;
        }
        let (name, line, code) = FRAMES
            .iter()
            .find(|(name, ..)| *name == def.name.as_str())?;
        Some(self.library_site(INIT, name, *line, code))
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
