"""Compares the engine of the regular expressions of the prelude with the one of CPython 3.13.

The arguments are those of `compile_codes.py`. For each pattern that CPython compiles, the engine
of the prelude runs the code of CPython on a few texts, with `match`, `search`, `fullmatch` and
the steps of `finditer`, with the default bounds and with others. The spans of all groups,
`lastindex` and `lastgroup` have to be the ones of `_sre`. The script skips the rest of a pattern
after a call that takes CPython more than a tenth of a millisecond, as one with 65536 empty
groups, which is too slow for the engine in CPython. A timer stops a call that backtracks for
too long, which `_sre` lets a signal interrupt. The fixed patterns are never skipped, and the
script fails when it skips more than a twentieth of the random ones, as on a busy machine."""

import os
import random
import re
import signal
import sys
import time
import warnings
from re import _compiler, _parser

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

import patterns  # noqa: E402
from prelude import install  # noqa: E402

KINDS = ["match", "search", "fullmatch", "finditer"]

# The characters of a text besides those of its pattern.
EXTRA = [
    "a", "b", "x", "A", "B", "_", "1", "0", " ", "\n", "\r", "\t", "é", "É", "ß", "Σ", "σ",
    "ς", "K", "k", "ſ", "ı", "İ", " ", "\x85", "٣", "\U00010400", "\U00010428",
    "\U0001f600", "一",
]  # fmt: skip

SPECIAL = set("()[]{}?*+|\\^$.")


def code_of(pattern, flags):
    """The words of the code of the pattern, its groups and its name of each group, or `None`
    when CPython refuses it or warns."""
    with warnings.catch_warnings():
        warnings.simplefilter("error")
        try:
            parsed = _parser.parse(pattern, flags)
            code = _compiler._code(parsed, flags)
            compiled = re.compile(pattern, flags)
        except (Exception, Warning):
            return None
    indexgroup = [None] * (compiled.groups + 1)
    for name, i in compiled.groupindex.items():
        indexgroup[i] = name
    return compiled, code, indexgroup


def texts(rng, pattern):
    pool = [c for c in pattern if c not in SPECIAL] + EXTRA
    result = []
    for _ in range(4):
        n = rng.choice([0, 1, 2, 3, 4, 6, 8, 12, 20, 30])
        result.append("".join(rng.choice(pool) for _ in range(n)))
    return result


def bounds(rng, text):
    n = len(text)
    choices = [-2, 0, 1, 2, n // 2, n - 1, n, n + 3]
    return rng.choice(choices), rng.choice(choices + [None])


def theirs(compiled, kind, text, pos, endpos):
    end = sys.maxsize if endpos is None else endpos
    if kind == "finditer":
        return [found(m) for m in compiled.finditer(text, pos, end)]
    return found(getattr(compiled, kind)(text, pos, end))


def found(m):
    if m is None:
        return None
    return ([m.span(i) for i in range(m.re.groups + 1)], m.lastindex, m.lastgroup)


def ours(words, groups, indexgroup, kind, text, pos, endpos):
    from __spython_prelude__.intrinsics import Stopped
    from __spython_prelude__.re_engine import State, match, reset, search, spans

    end = len(text) + 100 if endpos is None else endpos
    state = State(words, groups, text, pos, end)

    def result(ok):
        if not ok:
            return None
        s = spans(state, groups)
        lastindex = state.lastindex if state.lastindex >= 0 else None
        lastgroup = None
        if lastindex is not None and lastindex < len(indexgroup):
            lastgroup = indexgroup[lastindex]
        return (
            [(s[2 * i], s[2 * i + 1]) for i in range(groups + 1)],
            lastindex,
            lastgroup,
        )

    try:
        if kind == "match":
            return result(match(state))
        if kind == "fullmatch":
            state.match_all = True
            return result(match(state))
        if kind == "search":
            return result(search(state))
        # The steps of `finditer`, as the scanner of `sre.c` takes them.
        results = []
        while True:
            reset(state)
            state.ptr = state.start
            if not search(state):
                return results
            results.append(result(True))
            state.must_advance = state.ptr == state.start
            state.start = state.ptr
    except Stopped as s:
        return ("stop", str(s))


def array_of(code):
    from __spython_prelude__.intrinsics import array_new, array_set, i32

    words = array_new(len(code))
    for i, word in enumerate(code):
        array_set(words, i, i32(int(word)))
    return words


SLOW = 0.0001
MAX_SKIPPED = 0.05


class TooSlow(Exception):
    pass


def too_slow(signum, frame):
    raise TooSlow


def compare(pattern, flags, rng, failures, skipped, fixed_texts=None):
    """Compares the pattern, and returns `True` if CPython compiles it, `False` otherwise."""
    compiled_code = code_of(pattern, flags)
    if compiled_code is None:
        return False
    compiled, code, indexgroup = compiled_code
    words = array_of(code)
    groups = compiled.groups
    for text in (fixed_texts or []) + texts(rng, pattern):
        cases = [(0, None), bounds(rng, text)]
        for kind in KINDS:
            for pos, endpos in cases:
                start = time.perf_counter()
                try:
                    signal.setitimer(signal.ITIMER_REAL, 0.01)
                    expected = theirs(compiled, kind, text, pos, endpos)
                    signal.setitimer(signal.ITIMER_REAL, 0)
                except TooSlow:
                    if fixed_texts is not None:
                        failures.append((pattern, flags, kind, text, "too slow"))
                        continue
                    skipped.append(pattern)
                    return True
                if fixed_texts is None and time.perf_counter() - start > SLOW:
                    skipped.append(pattern)
                    return True
                actual = ours(words, groups, indexgroup, kind, text, pos, endpos)
                if actual != expected:
                    failures.append(
                        (pattern, flags, kind, text, pos, endpos, expected, actual)
                    )
    return True


FIXED = [
    # The words of a width that pass 2^31.
    (r"(?<!(?:a{100000}){30000})b", ["b", "ab"]),
    (r"(?<=(?:a{100000}){30000})b", ["b"]),
    (r"(?:a{100000}){30000}", ["aaa"]),
    (r"a{1000}", ["a" * 30]),
    # The charsets.
    (r"[^\U00010400-\U00010410a]+", ["\U00010401xa", "xyz\U00010400"]),
    (r"(?i)[\U00010400-\U00010410]+", ["\U00010428\U00010400", "x"]),
    (r"[Ā-￿]+", ["Āxĕ￿", "abc"]),
    (r"[ĀĂĄĆ]+x", ["ĀĂĄĆx", "ĀāĂx"]),
    (r"[%s]+" % "".join(chr(c) for c in range(0x100, 0x4000, 3)), ["ĀăĆ", "āĂ"]),
    (r"(?i)[k-l]+", ["KkLlK", "x"]),
    (r"(?i)[^σ]", ["Σ", "ς", "x"]),
    (r"(?ai)[^a]*b", ["xAyb", "Ab", "ab"]),
    (r"(?ai)[^k]x", ["Kx", "yx", "\u212ax"]),
    # The prefixes of the info block and their overlap.
    (r"abcabd", ["abcabcabd", "xxabcabdx", "abcab", "xxxxxxx", "xa", "xxab"]),
    (r"aaab", ["aaaaab", "aab"]),
    (r"ab[cd]", ["abxabd", "xab", "a", "xyz", "abab", "xxa"]),
    (r"aab[cd]", ["aaab", "aaabx", "aabaabc", "aabx"]),
    (r"abab(c)", ["ababababc"]),
    (r"(?:ab)cd", ["abacdabcd"]),
    (r"a(?:b|c)", ["xac"]),
    # The repeats.
    (r"(a|b)*?c", ["ababc", "abab"]),
    (r"(?:a|bc)*d", ["abcabcd"]),
    (r"(a*)*b", ["aaab", "aaa"]),
    (r"(a*)+?b", ["aaab"]),
    (r"(?:(a)|b)*", ["abab", "ba"]),
    (r"(a)*+a", ["aaa"]),
    (r"(?:ab)*+(ab)", ["ababab"]),
    (r"(?>a+)a", ["aaa"]),
    (r"(?:(a)b)*+", ["abac", "ababa"]),
    (r"(?:(a)b|(c)d)*+x?", ["abcdcx", "abca"]),
    (r"(?!(a)b)\w+", ["ac", "ab"]),
    (r"(?:(?!(a)b)\w)+", ["aaab", "acab"]),
    (r"(?>(a)|ab)b", ["ab", "abb"]),
    (r"(a){2,3}?b", ["aaab", "aab", "ab"]),
    (r"(?:x(a)?){3}", ["xaxxa"]),
    # The groups.
    (r"(a)(b)?(?(2)c|d)", ["abc", "ad", "abd"]),
    (r"(?P<x>a)(?P=x)", ["aa", "ab"]),
    (r"(?i)(ſ)\1", ["ſs", "sS"]),
    (r"(a)|(b)", ["b"]),
    (r"((a)|b)+", ["ab", "ba"]),
    # The anchors and empty matches.
    (r"", ["", "abc"]),
    (r"$", ["a\n", "a"]),
    (r"(?m)^|$", ["a\nb\n"]),
    (r"\b|\B", ["a b", ""]),
    (r"(?a)\b\w+\b", ["é ab", "x_1"]),
    (r"x*", ["axxb"]),
]


def main():
    install(sys.argv[1], sys.argv[2])
    signal.signal(signal.SIGALRM, too_slow)
    count = int(os.environ.get("RE_PATTERNS", "4000"))
    rng = random.Random(22)
    failures = []
    skipped = []
    for pattern, fixed_texts in FIXED:
        for flags in [0, 2, 8, 16, 256]:
            compare(pattern, flags, rng, failures, skipped, fixed_texts)
    compared = 0
    for i, (pattern, flags) in enumerate(patterns.generate(22, 2 * count)):
        if i % 2 == 0:
            compared += compare(pattern, flags, rng, failures, skipped)
    for failure in failures[:20]:
        print(*(ascii(x) for x in failure), sep="\n  ")
    print(f"{len(skipped)} of {compared} patterns skipped as slow, {len(failures)} failures")
    sys.exit(1 if failures or len(skipped) > MAX_SKIPPED * compared else 0)


main()
