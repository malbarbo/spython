//! The functions of the prelude that a traceback shows as functions of
//! the standard library of CPython.

use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange, TextSize};

use super::Lowering;
use super::around::qualified_name;
use crate::cpython::frames::{LibraryFrame, prelude_function};
use crate::cpython::traceback;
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
    /// standard library, and `None` otherwise.
    pub(super) fn prelude_frame(&self, def: &ast::StmtFunctionDef) -> Option<PreludeFrame> {
        let unit = self.context.unit.get();
        let function = prelude_function(unit.prelude()?, &qualified_name(unit.suite, def))?;
        let call = function.call.as_ref().map(|call| {
            let frame = LibraryFrame {
                line: call.line,
                code: call.code,
                ..function.frame
            };
            let range = self.text_range(def.range(), call.text);
            (range, self.library_site(&frame))
        });
        Some(PreludeFrame {
            site: self.library_site(&function.frame),
            call,
        })
    }

    /// The range of the first `text` inside `range` of the source.
    fn text_range(&self, range: TextRange, text: &str) -> TextRange {
        let start = (self.source()[range].find(text)).expect("the text in the code");
        let start = TextSize::try_from(start).expect("an offset in the source");
        TextRange::at(range.start() + start, TextSize::of(text))
    }

    /// The site of the line of `frame`.
    pub(super) fn library_site(&self, frame: &LibraryFrame) -> Site {
        let LibraryFrame {
            path,
            name,
            line,
            code,
        } = *frame;
        let text = traceback::file_line(path, line, name) + code;
        self.add_site(format!("{path}\n{name}"), line, text)
    }
}
