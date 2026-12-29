//! The texts of the package `re` of CPython 3.13 on Linux.

use super::frames::{LibraryCall, LibraryFrame, PreludeFunction};

/// The path of `re/__init__.py` of CPython 3.13 on Linux.
const INIT: &str = lib_path!("re/__init__.py");

/// The path of `re/_parser.py` of CPython 3.13 on Linux.
const PARSER: &str = lib_path!("re/_parser.py");

/// The function `name`, which a traceback shows at `line` of
/// `re/__init__.py`, with the text `code`.
const fn raised(name: &'static str, line: usize, code: &'static str) -> PreludeFunction {
    PreludeFunction {
        own: name,
        frame: LibraryFrame {
            path: INIT,
            name,
            line,
            code,
        },
        call: None,
    }
}

/// The functions of `re.py` of the prelude that a traceback shows as the
/// function of the same name of `re/__init__.py`. The public functions raise
/// through their call of `_compile`, and `sub`, `subn` and `split` also
/// through the call of the method of the pattern, which has other marks. `_compile`
/// raises at its line, and a stop of the compiler of the pattern goes through
/// the call of `Pattern`, which stands for the `_compiler.compile` of
/// CPython. `_compile_template` raises only through its call of
/// `parse_template`.
pub(crate) const FRAMES: [PreludeFunction; 11] = [
    raised(
        "match",
        167,
        concat!(
            "    return _compile(pattern, flags).match(string)\n",
            "           ~~~~~~~~^^^^^^^^^^^^^^^^\n",
        ),
    ),
    raised(
        "fullmatch",
        172,
        concat!(
            "    return _compile(pattern, flags).fullmatch(string)\n",
            "           ~~~~~~~~^^^^^^^^^^^^^^^^\n",
        ),
    ),
    raised(
        "search",
        177,
        concat!(
            "    return _compile(pattern, flags).search(string)\n",
            "           ~~~~~~~~^^^^^^^^^^^^^^^^\n",
        ),
    ),
    PreludeFunction {
        call: Some(LibraryCall {
            text: "_compile(pattern, flags).sub(repl, string, count)",
            line: 208,
            code: concat!(
                "    return _compile(pattern, flags).sub(repl, string, count)\n",
                "           ~~~~~~~~~~~~~~~~~~~~~~~~~~~~^^^^^^^^^^^^^^^^^^^^^\n",
            ),
        }),
        ..raised(
            "sub",
            208,
            concat!(
                "    return _compile(pattern, flags).sub(repl, string, count)\n",
                "           ~~~~~~~~^^^^^^^^^^^^^^^^\n",
            ),
        )
    },
    PreludeFunction {
        call: Some(LibraryCall {
            text: "_compile(pattern, flags).subn(repl, string, count)",
            line: 238,
            code: concat!(
                "    return _compile(pattern, flags).subn(repl, string, count)\n",
                "           ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~^^^^^^^^^^^^^^^^^^^^^\n",
            ),
        }),
        ..raised(
            "subn",
            238,
            concat!(
                "    return _compile(pattern, flags).subn(repl, string, count)\n",
                "           ~~~~~~~~^^^^^^^^^^^^^^^^\n",
            ),
        )
    },
    PreludeFunction {
        call: Some(LibraryCall {
            text: "_compile(pattern, flags).split(string, maxsplit)",
            line: 267,
            code: concat!(
                "    return _compile(pattern, flags).split(string, maxsplit)\n",
                "           ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~^^^^^^^^^^^^^^^^^^\n",
            ),
        }),
        ..raised(
            "split",
            267,
            concat!(
                "    return _compile(pattern, flags).split(string, maxsplit)\n",
                "           ~~~~~~~~^^^^^^^^^^^^^^^^\n",
            ),
        )
    },
    raised(
        "findall",
        278,
        concat!(
            "    return _compile(pattern, flags).findall(string)\n",
            "           ~~~~~~~~^^^^^^^^^^^^^^^^\n",
        ),
    ),
    raised(
        "finditer",
        285,
        concat!(
            "    return _compile(pattern, flags).finditer(string)\n",
            "           ~~~~~~~~^^^^^^^^^^^^^^^^\n",
        ),
    ),
    // The call covers the line, which then has no marks.
    raised("compile", 289, "    return _compile(pattern, flags)\n"),
    PreludeFunction {
        call: Some(LibraryCall {
            text: "Pattern(pattern, flags)",
            line: 350,
            // The call covers what follows the `=`, which then has no marks.
            code: "    p = _compiler.compile(pattern, flags)\n",
        }),
        ..raised(
            "_compile",
            345,
            concat!(
                "    raise ValueError(\n",
                "        \"cannot process flags argument with a compiled pattern\")\n",
            ),
        )
    },
    raised(
        "_compile_template",
        377,
        concat!(
            "    return _sre.template(pattern, _parser.parse_template(repl, pattern))\n",
            "                                  ~~~~~~~~~~~~~~~~~~~~~~^^^^^^^^^^^^^^^\n",
        ),
    ),
];

/// The function of `re_parser.py` of the prelude that a traceback shows as
/// the one of `re/_parser.py`.
pub(crate) const PARSER_FRAMES: [PreludeFunction; 1] = [
    // The `IndexError` of a group name that the pattern lacks. The other
    // exceptions of `parse_template` are a `PatternError`, which stops the
    // program.
    PreludeFunction {
        own: "parse_template",
        frame: LibraryFrame {
            path: PARSER,
            name: "parse_template",
            line: 1035,
            code: "    raise IndexError(\"unknown group name %r\" % name) from None\n",
        },
        call: None,
    },
];
