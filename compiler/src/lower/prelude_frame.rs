//! The functions of the prelude that a traceback shows as functions of
//! the standard library of CPython.

use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange, TextSize};

use super::Lowering;
use super::yields::qualified_name;
use crate::cpython::codecs::{self, CODECS};
use crate::cpython::enums::{self, ENUM};
use crate::cpython::re::{self, CALLS, INIT, PARSER};
use crate::ir::Site;

/// The frame of a function of the prelude that a traceback shows as a
/// function of the standard library.
#[derive(Debug, Clone, Copy)]
pub(super) struct PreludeFrame {
    /// The site of every instruction of the function.
    pub site: Site,
    /// The range of a call in the code of the function, with the site of
    /// an instruction of the call, whose line has other marks.
    pub call: Option<(TextRange, Site)>,
}

impl Lowering<'_, '_> {
    /// The frame of `def` when a traceback shows it as a function of the
    /// standard library, and `None` otherwise. A method of `Pattern` may
    /// have the name of a function of `re.py`, so the tables take the
    /// qualified name.
    pub(super) fn prelude_frame(&self, def: &ast::StmtFunctionDef) -> Option<PreludeFrame> {
        let unit = self.context.unit.get();
        let qualname = qualified_name(unit.suite, def);
        let path = match unit.prelude()? {
            "sys" => return self.own_frame(CODECS, &codecs::FRAMES, &qualname),
            "enum" => return self.own_frame(ENUM, &enums::FRAMES, &qualname),
            "re" => INIT,
            "re_parser" => PARSER,
            _ => return None,
        };
        let (_, name, line, code) = (re::FRAMES.iter())
            .find(|(own_path, own, ..)| *own_path == path && *own == qualname)?;
        let call = (CALLS.iter())
            .find(|(own, ..)| own == name)
            .map(|(_, line, text, code)| {
                let range = self.text_range(def.range(), text);
                (range, self.library_site(path, name, *line, code))
            });
        Some(PreludeFrame {
            site: self.library_site(path, name, *line, code),
            call,
        })
    }

    /// The frame of the function `qualname` of the table `frames` of the
    /// module at `path`, and `None` when the table does not have it.
    fn own_frame(
        &self,
        path: &str,
        frames: &[(&str, &str, usize, &str)],
        qualname: &str,
    ) -> Option<PreludeFrame> {
        let (_, name, line, code) = frames.iter().find(|(own, ..)| *own == qualname)?;
        let site = self.library_site(path, name, *line, code);
        Some(PreludeFrame { site, call: None })
    }

    /// The range of the first `text` inside `range` of the source.
    fn text_range(&self, range: TextRange, text: &str) -> TextRange {
        let start = (self.source()[range].find(text)).expect("the text in the code");
        let start = TextSize::try_from(start).expect("an offset in the source");
        TextRange::at(range.start() + start, TextSize::of(text))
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
