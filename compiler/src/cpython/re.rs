//! The texts of the package `re` of CPython 3.13 on Linux.

/// The path of `re/__init__.py` of CPython 3.13 on Linux.
pub(crate) const INIT: &str = "/usr/lib/python3.13/re/__init__.py";

/// The path of `re/_parser.py` of CPython 3.13 on Linux.
pub(crate) const PARSER: &str = "/usr/lib/python3.13/re/_parser.py";

/// Each function of `re.py` of the prelude that a traceback shows as the
/// function of the same name of `re/__init__.py`, with the line of the
/// frame and the code of the line. The public functions raise through
/// their call of `_compile`, and `sub` and `subn` also through the call in
/// `PATTERN_CALLS`. `_compile` and `_compile_template` raise only at their
/// line.
pub(crate) const FRAMES: [(&str, usize, &str); 11] = [
    (
        "match",
        167,
        concat!(
            "    return _compile(pattern, flags).match(string)\n",
            "           ~~~~~~~~^^^^^^^^^^^^^^^^\n",
        ),
    ),
    (
        "fullmatch",
        172,
        concat!(
            "    return _compile(pattern, flags).fullmatch(string)\n",
            "           ~~~~~~~~^^^^^^^^^^^^^^^^\n",
        ),
    ),
    (
        "search",
        177,
        concat!(
            "    return _compile(pattern, flags).search(string)\n",
            "           ~~~~~~~~^^^^^^^^^^^^^^^^\n",
        ),
    ),
    (
        "sub",
        208,
        concat!(
            "    return _compile(pattern, flags).sub(repl, string, count)\n",
            "           ~~~~~~~~^^^^^^^^^^^^^^^^\n",
        ),
    ),
    (
        "subn",
        238,
        concat!(
            "    return _compile(pattern, flags).subn(repl, string, count)\n",
            "           ~~~~~~~~^^^^^^^^^^^^^^^^\n",
        ),
    ),
    (
        "split",
        267,
        concat!(
            "    return _compile(pattern, flags).split(string, maxsplit)\n",
            "           ~~~~~~~~^^^^^^^^^^^^^^^^\n",
        ),
    ),
    (
        "findall",
        278,
        concat!(
            "    return _compile(pattern, flags).findall(string)\n",
            "           ~~~~~~~~^^^^^^^^^^^^^^^^\n",
        ),
    ),
    (
        "finditer",
        285,
        concat!(
            "    return _compile(pattern, flags).finditer(string)\n",
            "           ~~~~~~~~^^^^^^^^^^^^^^^^\n",
        ),
    ),
    // The call covers the line, which then has no marks.
    ("compile", 289, "    return _compile(pattern, flags)\n"),
    (
        "_compile",
        345,
        concat!(
            "    raise ValueError(\n",
            "        \"cannot process flags argument with a compiled pattern\")\n",
        ),
    ),
    (
        "_compile_template",
        377,
        concat!(
            "    return _sre.template(pattern, _parser.parse_template(repl, pattern))\n",
            "                                  ~~~~~~~~~~~~~~~~~~~~~~^^^^^^^^^^^^^^^\n",
        ),
    ),
];

/// The call of the method of the pattern in `sub` and in `subn`, as
/// `re.py` writes it, with the code of the line of `re/__init__.py` when
/// the call raises. The marks differ from those of the call of `_compile`.
pub(crate) const PATTERN_CALLS: [(&str, &str, &str); 2] = [
    (
        "sub",
        "_compile(pattern, flags).sub(repl, string, count)",
        concat!(
            "    return _compile(pattern, flags).sub(repl, string, count)\n",
            "           ~~~~~~~~~~~~~~~~~~~~~~~~~~~~^^^^^^^^^^^^^^^^^^^^^\n",
        ),
    ),
    (
        "subn",
        "_compile(pattern, flags).subn(repl, string, count)",
        concat!(
            "    return _compile(pattern, flags).subn(repl, string, count)\n",
            "           ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~^^^^^^^^^^^^^^^^^^^^^\n",
        ),
    ),
];

/// The frame of `parse_template` of `re/_parser.py`, at the line of the
/// `IndexError` of a group name that the pattern lacks. Its other
/// exceptions are a `PatternError`, which stops the program.
pub(crate) const PARSE_TEMPLATE: (usize, &str) = (
    1035,
    "    raise IndexError(\"unknown group name %r\" % name) from None\n",
);
