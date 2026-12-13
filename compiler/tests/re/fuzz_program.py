"""Writes a program that runs the regular expressions of `patterns.generate` with `re`, for the
test that compiles it and compares what it prints with CPython.

The arguments are the directory of the prelude, a directory to work in, the path of the program
and the count of patterns in it. The script keeps a pattern only when CPython compiles it without a
warning and the engine of the prelude, in CPython with the intrinsics of this directory, reads
fewer than `match_codes.STEPS` items in every call of the program. The flags go to `re.compile`
as an `int`."""

import os
import random
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import match_codes  # noqa: E402
import patterns  # noqa: E402
from prelude import install  # noqa: E402

KINDS = ["match", "search", "fullmatch"]

PROGRAM = """import re


def show(m: re.Match[str] | None) -> None:
    if m is None:
        print(None)
    else:
        print([m.span(i) for i in range(m.re.groups + 1)], m.lastindex, m.lastgroup)


for pattern, flags, cases in PATTERNS:
    p = re.compile(pattern, flags)
    for text, pos, endpos in cases:
        print(ascii(pattern), flags, ascii(text), pos, endpos)
        show(p.match(text, pos, endpos))
        show(p.search(text, pos, endpos))
        show(p.fullmatch(text, pos, endpos))
        print([m.span() for m in p.finditer(text, pos, endpos)], p.split(text))
        print(ascii(p.sub(r'<\\g<0>>', text)))
"""


def fits(compiled, code, indexgroup, cases):
    """Returns `True` if the engine of the prelude takes every call of `cases` within the steps,
    `False` otherwise."""
    from __spython_prelude__ import intrinsics

    words = match_codes.array_of(code)
    for text, pos, endpos in cases:
        for kind in KINDS:
            intrinsics.steps = match_codes.STEPS
            try:
                match_codes.ours(
                    words, compiled.groups, indexgroup, kind, text, pos, endpos
                )
            except intrinsics.OutOfSteps:
                return False
            finally:
                intrinsics.steps = None
    return True


def main():
    prelude, work, program, count = (
        sys.argv[1],
        sys.argv[2],
        sys.argv[3],
        int(sys.argv[4]),
    )
    install(prelude, work)
    rng = random.Random(23)
    kept = []
    for pattern, flags in patterns.generate(23, 1000 * count, with_soup=False):
        if len(kept) == count:
            break
        compiled_code = match_codes.code_of(pattern, flags)
        if compiled_code is None:
            continue
        compiled, code, indexgroup = compiled_code
        cases = []
        for text in match_codes.texts(rng, pattern):
            pos, endpos = match_codes.bounds(rng, text)
            cases.append((text, 0, len(text)))
            cases.append((text, pos, len(text) + 3 if endpos is None else endpos))
        if fits(compiled, code, indexgroup, cases):
            kept.append((pattern, flags, cases))
    with open(program, "w", encoding="ascii") as f:
        f.write("PATTERNS: list[tuple[str, int, list[tuple[str, int, int]]]] = [\n")
        for pattern, flags, cases in kept:
            f.write("    (%s, %d, %s),\n" % (ascii(pattern), flags, ascii(cases)))
        f.write("]\n")
        f.write(PROGRAM)


main()
