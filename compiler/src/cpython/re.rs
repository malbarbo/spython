//! The texts of the package `re` of CPython 3.13 on Linux.

/// The path of `re/__init__.py` of CPython 3.13 on Linux.
pub(crate) const INIT: &str = "/usr/lib/python3.13/re/__init__.py";

/// Each function of `re.py` of the prelude that a traceback shows as the
/// function of the same name of `re/__init__.py`, with the line of the
/// frame and the code of the line. The functions of the module raise only
/// through their call of `_compile`, and `_compile` raises only at that
/// line.
pub(crate) const FRAMES: [(&str, usize, &str); 8] = [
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
];
