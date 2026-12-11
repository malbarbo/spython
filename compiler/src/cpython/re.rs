//! The texts of the package `re` of CPython 3.13 on Linux.

/// The path of `re/__init__.py` of CPython 3.13 on Linux.
pub(crate) const INIT: &str = "/usr/lib/python3.13/re/__init__.py";

/// The path of `re/_parser.py` of CPython 3.13 on Linux.
pub(crate) const PARSER: &str = "/usr/lib/python3.13/re/_parser.py";

/// Each function of `re.py` of the prelude that a traceback shows as the
/// function of the same name of `re/__init__.py`, and `parse_template` of
/// `re_parser.py` as the one of `re/_parser.py`, with the path, the line of
/// the frame and the code of the line. The public functions raise through
/// their call of `_compile`, and `sub` and `subn` also through the call in
/// [`CALLS`]. `_compile` raises at its line, and stops through the call in
/// [`CALLS`]. `_compile_template` raises only through its call of
/// `parse_template`.
pub(crate) const FRAMES: [(&str, &str, usize, &str); 12] = [
    (
        INIT,
        "match",
        167,
        concat!(
            "    return _compile(pattern, flags).match(string)\n",
            "           ~~~~~~~~^^^^^^^^^^^^^^^^\n",
        ),
    ),
    (
        INIT,
        "fullmatch",
        172,
        concat!(
            "    return _compile(pattern, flags).fullmatch(string)\n",
            "           ~~~~~~~~^^^^^^^^^^^^^^^^\n",
        ),
    ),
    (
        INIT,
        "search",
        177,
        concat!(
            "    return _compile(pattern, flags).search(string)\n",
            "           ~~~~~~~~^^^^^^^^^^^^^^^^\n",
        ),
    ),
    (
        INIT,
        "sub",
        208,
        concat!(
            "    return _compile(pattern, flags).sub(repl, string, count)\n",
            "           ~~~~~~~~^^^^^^^^^^^^^^^^\n",
        ),
    ),
    (
        INIT,
        "subn",
        238,
        concat!(
            "    return _compile(pattern, flags).subn(repl, string, count)\n",
            "           ~~~~~~~~^^^^^^^^^^^^^^^^\n",
        ),
    ),
    (
        INIT,
        "split",
        267,
        concat!(
            "    return _compile(pattern, flags).split(string, maxsplit)\n",
            "           ~~~~~~~~^^^^^^^^^^^^^^^^\n",
        ),
    ),
    (
        INIT,
        "findall",
        278,
        concat!(
            "    return _compile(pattern, flags).findall(string)\n",
            "           ~~~~~~~~^^^^^^^^^^^^^^^^\n",
        ),
    ),
    (
        INIT,
        "finditer",
        285,
        concat!(
            "    return _compile(pattern, flags).finditer(string)\n",
            "           ~~~~~~~~^^^^^^^^^^^^^^^^\n",
        ),
    ),
    // The call covers the line, which then has no marks.
    (
        INIT,
        "compile",
        289,
        "    return _compile(pattern, flags)\n",
    ),
    (
        INIT,
        "_compile",
        345,
        concat!(
            "    raise ValueError(\n",
            "        \"cannot process flags argument with a compiled pattern\")\n",
        ),
    ),
    (
        INIT,
        "_compile_template",
        377,
        concat!(
            "    return _sre.template(pattern, _parser.parse_template(repl, pattern))\n",
            "                                  ~~~~~~~~~~~~~~~~~~~~~~^^^^^^^^^^^^^^^\n",
        ),
    ),
    // The `IndexError` of a group name that the pattern lacks. The other
    // exceptions of `parse_template` are a `PatternError`, which stops the
    // program.
    (
        PARSER,
        "parse_template",
        1035,
        "    raise IndexError(\"unknown group name %r\" % name) from None\n",
    ),
];

/// A call of a function of [`FRAMES`] whose line in `re/__init__.py` is
/// not the line of the frame, or has other marks, with the line and its
/// code, and the text of the call as `re.py` writes it. In `sub` and
/// `subn`, the call of the method of the pattern has other marks than the
/// call of `_compile`. In `_compile`, `Pattern` stands for the
/// `_compiler.compile` of CPython, which a stop of the compiler of the
/// pattern goes through.
pub(crate) const CALLS: [(&str, usize, &str, &str); 3] = [
    (
        "sub",
        208,
        "_compile(pattern, flags).sub(repl, string, count)",
        concat!(
            "    return _compile(pattern, flags).sub(repl, string, count)\n",
            "           ~~~~~~~~~~~~~~~~~~~~~~~~~~~~^^^^^^^^^^^^^^^^^^^^^\n",
        ),
    ),
    (
        "subn",
        238,
        "_compile(pattern, flags).subn(repl, string, count)",
        concat!(
            "    return _compile(pattern, flags).subn(repl, string, count)\n",
            "           ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~^^^^^^^^^^^^^^^^^^^^^\n",
        ),
    ),
    // The call covers what follows the `=`, which then has no marks.
    (
        "_compile",
        350,
        "Pattern(pattern, flags)",
        "    p = _compiler.compile(pattern, flags)\n",
    ),
];
