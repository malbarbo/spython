//! The functions of the prelude that a traceback shows as functions of
//! the standard library of CPython.

use ruff_python_ast as ast;

use super::Lowering;
use crate::cpython::re::{CALLS, FRAMES, INIT, PARSE_TEMPLATE, PARSER};
use crate::ir::Site;

/// The frame of a function of the prelude that a traceback shows as a
/// function of the standard library.
#[derive(Debug, Clone, Copy)]
pub(super) struct LibraryFrame {
    /// The site of every instruction of the function.
    pub site: Site,
    /// The text of a call in the code of the function, with the site of
    /// an instruction of the call, whose line has other marks.
    pub call: Option<(&'static str, Site)>,
}

impl Lowering<'_, '_> {
    /// The frame of `def` when a traceback shows it as a function of the
    /// standard library, and `None` otherwise.
    pub(super) fn library_frame(&self, def: &ast::StmtFunctionDef) -> Option<LibraryFrame> {
        if let Some(site) = self.enum_frame(def) {
            return Some(LibraryFrame { site, call: None });
        }
        self.re_frame(def)
    }

    /// The frame of `def` when it is a function of `re.py` that a traceback
    /// shows as a function of `re/__init__.py`, or `parse_template` of
    /// `re_parser.py`, and `None` otherwise.
    fn re_frame(&self, def: &ast::StmtFunctionDef) -> Option<LibraryFrame> {
        let unit = self.unit.get();
        // A method of `Pattern` may have the name of a function of the module.
        let own = unit.defs.get(def.name.as_str())?;
        if !std::ptr::eq(*own, def) {
            return None;
        }
        match unit.prelude()? {
            "re" => {
                let (name, line, code) = FRAMES
                    .iter()
                    .find(|(name, ..)| *name == def.name.as_str())?;
                let call =
                    (CALLS.iter())
                        .find(|(own, ..)| own == name)
                        .map(|(_, line, text, code)| {
                            (*text, self.library_site(INIT, name, *line, code))
                        });
                Some(LibraryFrame {
                    site: self.library_site(INIT, name, *line, code),
                    call,
                })
            }
            "re_parser" if def.name.as_str() == "parse_template" => {
                let (line, code) = PARSE_TEMPLATE;
                Some(LibraryFrame {
                    site: self.library_site(PARSER, "parse_template", line, code),
                    call: None,
                })
            }
            _ => None,
        }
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
