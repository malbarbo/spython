//! The frames of the standard library of CPython 3.13 that a traceback shows
//! for the functions of the prelude.

use super::{codecs, enums, re};

/// A frame of a function of the standard library.
#[derive(Debug, Clone, Copy)]
pub(crate) struct LibraryFrame {
    /// The path of the file of the function.
    pub path: &'static str,
    /// The name of the function.
    pub name: &'static str,
    /// The line of the frame.
    pub line: usize,
    /// The code of the line with its marks, as a traceback writes it. A
    /// frozen module has none.
    pub code: &'static str,
}

/// A function of the prelude that a traceback shows as a function of the
/// standard library.
#[derive(Debug)]
pub(crate) struct PreludeFunction {
    /// The qualified name in the prelude.
    pub own: &'static str,
    /// The frame that the traceback shows.
    pub frame: LibraryFrame,
    /// The call in the function whose line or marks are not the ones of
    /// `frame`.
    pub call: Option<LibraryCall>,
}

/// A call in a [`PreludeFunction`] with a line or marks of its own.
#[derive(Debug)]
pub(crate) struct LibraryCall {
    /// The call as the prelude writes it.
    pub text: &'static str,
    /// The line of the call in the file of the standard library.
    pub line: usize,
    /// The code of the line with its marks.
    pub code: &'static str,
}

/// The function `qualname` of the module `module` of the prelude, or `None`
/// when a traceback does not show it as one of the standard library. A
/// method of `Pattern` may have the name of a function of `re.py`, so the
/// tables have the qualified names.
pub(crate) fn prelude_function(module: &str, qualname: &str) -> Option<&'static PreludeFunction> {
    let functions: &'static [PreludeFunction] = match module {
        "sys" => &codecs::FRAMES,
        "enum" => &enums::FRAMES,
        "re" => &re::FRAMES,
        "re_parser" => &re::PARSER_FRAMES,
        _ => return None,
    };
    functions.iter().find(|function| function.own == qualname)
}
