"""Compares the compiler of the regular expressions of the prelude with the one of CPython 3.13.

The first argument is the directory of the Python of the prelude, and the second an empty
directory, where the script puts a package of the prelude with these intrinsics. For each
pattern, the words of the code, the flags and the groups have to be the ones of
`re._compiler`, and an error has to be the same exception with the same text. A pattern may
stop where CPython warns, recurses too deep or takes a number that the `int` of spython does
not hold. The script also compares the templates of `re.sub` and the case of each code point."""

import _sre
import contextlib
import io
import os
import random
import re
import sys
import unicodedata
import warnings
from re import _compiler, _parser

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

import patterns
from prelude import index_group, report, start


def cpython(pattern, flags):
    with warnings.catch_warnings():
        warnings.simplefilter("error")
        try:
            parsed = _parser.parse(pattern, flags)
            code = _compiler._code(parsed, flags)
        except Warning as w:
            return ("warning", type(w).__name__)
        except RecursionError:
            return ("recursion",)
        except Exception as e:  # noqa: BLE001 -- the error is the result
            return error(e)
    state = parsed.state
    indexgroup = index_group(state.groups, state.groupdict)
    return (
        "ok",
        code,
        flags | state.flags,
        state.groups - 1,
        dict(state.groupdict),
        indexgroup,
    )


def ours(pattern, flags):
    from __spython_prelude__.re_compiler import compile
    from intrinsics import Stopped, array_get

    try:
        compiled = compile(pattern, flags)
    except Stopped as s:
        return ("stop", str(s))
    except Exception as e:  # noqa: BLE001 -- the error is the result
        return error(e)
    code = compiled.code
    words = [array_get(code.words, i).value & 0xFFFFFFFF for i in range(code.length)]
    groupindex = dict(compiled.groupindex)
    return (
        "ok",
        words,
        compiled.flags,
        compiled.groups,
        groupindex,
        list(compiled.indexgroup),
    )


def error(e):
    fields = tuple(
        getattr(e, name, None) for name in ["msg", "pattern", "pos", "lineno", "colno"]
    )
    return ("error", type(e).__name__, str(e), e.args, fields)


def parse_trace(pattern, flags):
    """The deepest nesting that the parser of CPython reaches on the pattern, the counts of the
    repeats it reads, up to its error if it has one, whether it looks up the name of a
    character, and whether it parses the whole pattern."""
    deepest = 0
    parsed = False
    looked_up = False
    counts = []
    parse_sub = _parser._parse_sub
    setitem = _parser.SubPattern.__setitem__
    lookup = unicodedata.lookup

    def traced_parse_sub(source, state, verbose, nested):
        nonlocal deepest
        deepest = max(deepest, nested)
        return parse_sub(source, state, verbose, nested)

    def traced_setitem(self, index, code):
        if code[0] in _parser._REPEATCODES:
            counts.extend(code[1][:2])
        setitem(self, index, code)

    def traced_lookup(name):
        nonlocal looked_up
        looked_up = True
        return lookup(name)

    _parser._parse_sub = traced_parse_sub
    _parser.SubPattern.__setitem__ = traced_setitem
    # The types of unicodedata say that `lookup` is its own function, which a script may
    # still swap in the dict of the module.
    vars(unicodedata)["lookup"] = traced_lookup
    try:
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            _parser.parse(pattern, flags)
        parsed = True
    except Exception:  # noqa: BLE001, S110 -- a pattern that fails to parse leaves `parsed` false
        pass
    finally:
        _parser._parse_sub = parse_sub
        _parser.SubPattern.__setitem__ = setitem
        vars(unicodedata)["lookup"] = lookup
    return deepest, counts, looked_up, parsed


def stop_is_expected(pattern, flags, reason, theirs):
    if "FutureWarning" in reason:
        return theirs == ("warning", "FutureWarning")
    if "re.DEBUG" in reason:
        return flags & 128 != 0
    deepest, counts, looked_up, parsed = parse_trace(pattern, flags)
    if "unicodedata" in reason:
        return looked_up
    if "nested groups" in reason:
        return deepest >= 200
    if "repetition number" in reason:
        return parsed and any((1 << 30) - 1 <= n < (1 << 32) - 1 for n in counts)
    return False


def compare(pattern, flags, failures):
    theirs = cpython(pattern, flags)
    mine = ours(pattern, flags)
    if mine[0] == "stop":
        if stop_is_expected(pattern, flags, mine[1], theirs):
            return
    elif mine == theirs:
        return
    failures.append((pattern, flags, theirs, mine))


FIXED = [
    # The numbers that the int of spython does not hold.
    r"a{4294967295}",
    r"a{4294967294}",
    r"a{1073741823}",
    r"a{1073741822}",
    r"a{,1073741822}",
    r"a{00000000000000000005}",
    r"a{5,00000000000000000004}",
    r"a{99999999999999999999}",
    r"a{3000000000,5}",
    r"a{2000000000,5}",
    r"a{1073741823,1073741822}",
    r"a{1073741823,1073741823}",
    r"{1073741823}",
    r"(?:{1073741823})",
    r"x{1073741823}{2}",
    r"x*{1073741823}",
    r"a{1073741823}(",
    r"a{1073741823})",
    r"a{1073741823}(?P<x>b)(?P<x>c)",
    r"a{1073741823}\2",
    r"(?<=a{1073741823}|bc)",
    r"a{3000000000,99999999999}",
    r"a{,4294967295}",
    r"(?(0)a)",
    r"(?(00)a)",
    r"(a)(?(01)a)",
    r"(?(1073741822)a)",
    r"(?(1073741823)a)",
    r"(?(0001073741823)a)",
    r"(?(99999999999999)a)",
    r"(?(2)a)(b)",
    r"\U00110000",
    r"\U0010FFFF",
    r"\UFFFFFFFF",
    r"[\U00110000]",
    r"[\U0010ffff]",
    r"\N",
    r"\N{",
    r"\N{}",
    r"\N{LATIN SMALL LETTER A}",
    r"[\N{LATIN SMALL LETTER A}]",
    r"\\N{x}",
    r"[\\N{x}]",
    # The widths of a look-behind.
    r"(?<!(?:a{100000}){30000})",
    r"(?<!(?:a{100000}){50000})",
    r"(?<=a{65536})b",
    r"(?<=a|bc)",
    r"(?<=(a))\1",
    r"(a)(?<=\1)",
    r"(?<=(?P<x>a)(?P=x))",
    r"(?:a{100000}){50000}",
    r"(?:a{65535}){65537}b",
    # The errors.
    "(?P<a>x)(?P<a>y)",
    "a{2,1}",
    "{",
    "a{,",
    "x{1,2",
    "*",
    "a**",
    "a*+?",
    "(?#comment",
    "(?",
    "(?P",
    "(?Px",
    "(?<",
    "(?<x",
    "(?P<>a)",
    "(?P<1>a)",
    "(?P<a b>a)",
    "(?P=x)",
    "(?P=)",
    "(a)(?P=1)",
    "\\",
    "a\\",
    r"[\d-z]",
    r"[z-a]",
    r"[a-\d]",
    "(?i)x(?L)",
    "(?a)(?u)",
    "(?au)",
    "(?-a:x)",
    "(?i-i:x)",
    "(?x",
    "(?x-",
    "(?x-i",
    "(?-",
    "(?-q:a)",
    "(?q)",
    "(?i-:a)",
    "abc)",
    "(abc",
    "a|(b",
    "(?x)a b #c\n d",
    "a(?i)b",
    "(?i)(?m)a",
    "(?L:a)",
    "[a",
    "[^",
    "[a-",
    "[]",
    "[]a]",
    "[^]a]",
    "[a-]",
    "[-a]",
    "[[a]",
    "[a--b]",
    "[a&&b]",
    "[a~~b]",
    "[a||b]",
    "[a-z--b]",
    r"\8",
    r"\9",
    r"(a)\2",
    r"(a\1)",
    r"\400",
    r"[\400]",
    r"\x4",
    r"\u12",
    r"\U1234",
    r"\q",
    r"[\q]",
    r"[\B]",
    r"[\A]",
    r"(?(a)b)",
    r"(?(-1)b)",
    r"(?(1)a|b|c)",
    r"(a)(?(1)a|b|c)",
    r"(?(1",
    r"(a)(?(1)",
    r"(?<=(?(1)a|b))",
    "a\nb(",
    "ab\ncd\n(?P<",
    "\n\n\\",
    # The cases of ignore case.
    "(?i)ſ",
    "(?i)[ſ]",
    "(?i)K",
    "(?i)[k-l]",
    "(?i)ͅ",
    "(?i)[ͅ-͆]",
    "(?i)[^σ]",
    "(?i)[\U00010400-\U00010410]",
    "(?ia)[\U00010400-\U00010410]",
    "(?i)[\U00010400]",
    "(?i)\U00010400",
    "(?i)[a-\U00010400]",
    "(?i)(a)\\1",
    "(?ia)(a)\\1",
    "(?i)abc",
    "(?i)[abc]x",
    "(?i)a|b",
    "(?i:a)b",
    "a(?i:b)",
    "(?i:(?-i:a))b",
    # The prefixes and the sets of the info block.
    "abc",
    "(abc)d",
    "(?:ab(c))d",
    "a(?:b|c)",
    "a|b|c",
    "abcabd",
    "aaaa",
    "abab*",
    "[a-c]x",
    "(?:a|b)x",
    "a|bc",
    "(?:)a",
    "(a)|b",
    "\\d+x",
    # The big sets.
    "[Ā-￿]",
    "[ĀĂĄĆ]",
    "[^Ā-˿一]",
    "[\x00-\U0010ffff]",
    "[\U00010000-\U0010ffff]",
    "[a￿]",
    "[ÿĀ]",
    "[a-zĀ-āȀ-ȁ]",
    "[%s]" % "".join(chr(c) for c in range(0x100, 0x4000, 3)),
    # The nesting.
    "(" * 99 + ")" * 99,
    "(" * 100 + ")" * 100,
    "(?:" * 99 + "a" + ")" * 99,
    "(?:" * 100 + "a" + ")" * 100,
    "(" * 500 + ")" * 500,
]

FIXED_FLAGS = [0, 2, 8, 64, 256, 2 | 256, 4, 32 | 256, 128]

TEMPLATES = [
    r"\1",
    r"\g<1>",
    r"\g<n1>",
    r"\g<0>",
    r"\g<00000000000000001>",
    r"\g<99999999999999>",
    r"\g<1073741823>",
    r"\g<1073741822>",
    r"\g<-1>",
    r"\g<a b>",
    r"\g<unknown>",
    r"\g<",
    r"\g<>",
    r"\g<1",
    r"\g",
    r"\0",
    r"\00",
    r"\000",
    r"\0000",
    r"\012",
    r"\08",
    r"\400",
    r"\377",
    r"\177x",
    r"\12",
    r"\123",
    r"\1a",
    r"\n\t\a\b\f\v\r\\",
    r"\q",
    r"\-",
    r"\é",
    "\\",
    "plain",
    "",
    r"\9",
    r"a\1b\2c",
    r"\2\1",
]

TEMPLATE_PATTERNS = ["", "(a)", "(?P<n1>a)(b)", "(a)(b)(c)(d)(e)(f)(g)(h)(i)(j)(k)(l)"]


def template(source, pattern):
    try:
        return ("ok", _parser.parse_template(source, re.compile(pattern)))
    except Exception as e:  # noqa: BLE001 -- the error is the result
        return error(e)


def our_template(source, pattern):
    from __spython_prelude__.re_compiler import compile
    from __spython_prelude__.re_parser import parse_template

    compiled = compile(pattern, 0)
    try:
        return ("ok", parse_template(source, compiled.groups, compiled.groupindex))
    except Exception as e:  # noqa: BLE001 -- the error is the result
        return error(e)


def compare_cases(failures):
    from __spython_prelude__ import re_compiler

    pairs = [
        (re_compiler.unicode_iscased, _sre.unicode_iscased),
        (re_compiler.unicode_tolower, _sre.unicode_tolower),
        (re_compiler.ascii_iscased, _sre.ascii_iscased),
        (re_compiler.ascii_tolower, _sre.ascii_tolower),
    ]
    for mine, theirs in pairs:
        for c in range(0x110000):
            if mine(c) != theirs(c):
                failures.append((mine.__name__, c, theirs(c), mine(c)))
                break


def main():
    count = start()
    failures = []
    for pattern in FIXED:
        for flags in FIXED_FLAGS:
            if flags & 128:
                with contextlib.redirect_stdout(io.StringIO()):
                    compare(pattern, flags, failures)
            else:
                compare(pattern, flags, failures)
    for pattern, flags in patterns.generate(21, count):
        compare(pattern, flags, failures)
    rng = random.Random(21)
    sources = TEMPLATES + ["".join(rng.choice(TEMPLATES)) for _ in range(200)]
    for pattern in TEMPLATE_PATTERNS:
        for source in sources:
            theirs = template(source, pattern)
            mine = our_template(source, pattern)
            if mine != theirs:
                failures.append((source, pattern, theirs, mine))
    compare_cases(failures)
    report(failures)
    print(f"{len(failures)} failures")
    sys.exit(1 if failures else 0)


main()
