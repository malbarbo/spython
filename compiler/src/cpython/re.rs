//! The texts of the package `re` of CPython 3.13 on Linux.

use super::frames::{LibraryCall, LibraryFrame, PreludeFunction};

/// The path of `re/__init__.py` of CPython 3.13 on Linux.
const INIT: &str = lib_path!("re/__init__.py");

/// The path of `re/_parser.py` of CPython 3.13 on Linux.
const PARSER: &str = lib_path!("re/_parser.py");

/// The functions of `re.py` of the prelude that a traceback shows as the
/// function of the same name of `re/__init__.py`. The public functions raise
/// through their call of `_compile`, and `sub` and `subn` also through the
/// call of the method of the pattern, which has other marks. `_compile`
/// raises at its line, and a stop of the compiler of the pattern goes through
/// the call of `Pattern`, which stands for the `_compiler.compile` of
/// CPython. `_compile_template` raises only through its call of
/// `parse_template`.
pub(crate) const FRAMES: [PreludeFunction; 11] = [
    PreludeFunction {
        own: "match",
        frame: LibraryFrame {
            path: INIT,
            name: "match",
            line: 167,
            code: concat!(
                "    return _compile(pattern, flags).match(string)\n",
                "           ~~~~~~~~^^^^^^^^^^^^^^^^\n",
            ),
        },
        call: None,
    },
    PreludeFunction {
        own: "fullmatch",
        frame: LibraryFrame {
            path: INIT,
            name: "fullmatch",
            line: 172,
            code: concat!(
                "    return _compile(pattern, flags).fullmatch(string)\n",
                "           ~~~~~~~~^^^^^^^^^^^^^^^^\n",
            ),
        },
        call: None,
    },
    PreludeFunction {
        own: "search",
        frame: LibraryFrame {
            path: INIT,
            name: "search",
            line: 177,
            code: concat!(
                "    return _compile(pattern, flags).search(string)\n",
                "           ~~~~~~~~^^^^^^^^^^^^^^^^\n",
            ),
        },
        call: None,
    },
    PreludeFunction {
        own: "sub",
        frame: LibraryFrame {
            path: INIT,
            name: "sub",
            line: 208,
            code: concat!(
                "    return _compile(pattern, flags).sub(repl, string, count)\n",
                "           ~~~~~~~~^^^^^^^^^^^^^^^^\n",
            ),
        },
        call: Some(LibraryCall {
            text: "_compile(pattern, flags).sub(repl, string, count)",
            line: 208,
            code: concat!(
                "    return _compile(pattern, flags).sub(repl, string, count)\n",
                "           ~~~~~~~~~~~~~~~~~~~~~~~~~~~~^^^^^^^^^^^^^^^^^^^^^\n",
            ),
        }),
    },
    PreludeFunction {
        own: "subn",
        frame: LibraryFrame {
            path: INIT,
            name: "subn",
            line: 238,
            code: concat!(
                "    return _compile(pattern, flags).subn(repl, string, count)\n",
                "           ~~~~~~~~^^^^^^^^^^^^^^^^\n",
            ),
        },
        call: Some(LibraryCall {
            text: "_compile(pattern, flags).subn(repl, string, count)",
            line: 238,
            code: concat!(
                "    return _compile(pattern, flags).subn(repl, string, count)\n",
                "           ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~^^^^^^^^^^^^^^^^^^^^^\n",
            ),
        }),
    },
    PreludeFunction {
        own: "split",
        frame: LibraryFrame {
            path: INIT,
            name: "split",
            line: 267,
            code: concat!(
                "    return _compile(pattern, flags).split(string, maxsplit)\n",
                "           ~~~~~~~~^^^^^^^^^^^^^^^^\n",
            ),
        },
        call: None,
    },
    PreludeFunction {
        own: "findall",
        frame: LibraryFrame {
            path: INIT,
            name: "findall",
            line: 278,
            code: concat!(
                "    return _compile(pattern, flags).findall(string)\n",
                "           ~~~~~~~~^^^^^^^^^^^^^^^^\n",
            ),
        },
        call: None,
    },
    PreludeFunction {
        own: "finditer",
        frame: LibraryFrame {
            path: INIT,
            name: "finditer",
            line: 285,
            code: concat!(
                "    return _compile(pattern, flags).finditer(string)\n",
                "           ~~~~~~~~^^^^^^^^^^^^^^^^\n",
            ),
        },
        call: None,
    },
    // The call covers the line, which then has no marks.
    PreludeFunction {
        own: "compile",
        frame: LibraryFrame {
            path: INIT,
            name: "compile",
            line: 289,
            code: "    return _compile(pattern, flags)\n",
        },
        call: None,
    },
    PreludeFunction {
        own: "_compile",
        frame: LibraryFrame {
            path: INIT,
            name: "_compile",
            line: 345,
            code: concat!(
                "    raise ValueError(\n",
                "        \"cannot process flags argument with a compiled pattern\")\n",
            ),
        },
        call: Some(LibraryCall {
            text: "Pattern(pattern, flags)",
            line: 350,
            // The call covers what follows the `=`, which then has no marks.
            code: "    p = _compiler.compile(pattern, flags)\n",
        }),
    },
    PreludeFunction {
        own: "_compile_template",
        frame: LibraryFrame {
            path: INIT,
            name: "_compile_template",
            line: 377,
            code: concat!(
                "    return _sre.template(pattern, _parser.parse_template(repl, pattern))\n",
                "                                  ~~~~~~~~~~~~~~~~~~~~~~^^^^^^^^^^^^^^^\n",
            ),
        },
        call: None,
    },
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
