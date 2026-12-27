"""List the messages of the compiler that no test has.

Usage: python3 scripts/check_refusals.py [--write]

A message is the text with which the lowering refuses a program, or stops one
with a limit that names a construct, or the one of a `stop_unsupported` of the
prelude. The ones without a test are in
`scripts/untested_refusals.txt`, which may only get shorter: a message that is
not there needs a test, and a line whose message has a test, or that no code
has, goes away. `--write` writes the file again, after the text of a message
changes.
"""

import ast
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LOWER = ROOT / "compiler" / "src" / "lower"
PRELUDE = ROOT / "compiler" / "prelude"
TESTS = ROOT / "compiler" / "tests"
UNTESTED = ROOT / "scripts" / "untested_refusals.txt"

REFUSAL = re.compile(
    r"(?<!fn )\b(?:unsupported|unsupported_type|unsupported_type_of|limit_unsupported)\("
)
# What the compiler takes as true of itself, whose text is of no refusal.
ASSERTION = re.compile(
    r"(?:\bexpect|\b(?:debug_)?assert(?:_eq|_ne)?!|\bunreachable!|\bpanic!)\("
)
STRING = re.compile(r'"((?:[^"\\]|\\.)*)"', re.DOTALL)
CHAR = re.compile(r"'(?:[^'\\]|\\.)'")
COMMENT = re.compile(r"^\s*//.*$", re.MULTILINE)
NAME = re.compile(r"\b[a-z_]+\b")
# How a message starts when the code gives it to a constant or to
# another function before the refusal.
ARTICLE = re.compile(r"(?:a|an|this) ")
# The place of a value in a text of `format!`.
HOLE = re.compile(r"\{[^{}]*\}")


def text_of(literal: str) -> str:
    """Give the text of the Rust literal `literal`, with its lines joined."""
    joined = re.sub(r"\\\n\s*", "", literal)
    return joined.replace('\\"', '"').replace("\\\\", "\\")


def end_of_call(code: str, start: int) -> int:
    """Give the end of the call whose first argument is at `start`."""
    depth = 1
    at = start
    while depth > 0:
        literal = STRING.match(code, at) or CHAR.match(code, at)
        if literal is not None:
            at = literal.end()
            continue
        depth += (code[at] in "([{") - (code[at] in ")]}")
        at += 1
    return at


def messages(path: Path) -> set[str]:
    """Give the messages of the code of `path`."""
    code = COMMENT.sub("", path.read_text().split("#[cfg(test)]\nmod tests")[0])
    found: set[str] = set()
    for call in REFUSAL.finditer(code):
        arguments = code[call.end() : end_of_call(code, call.end())]
        found.update(STRING.findall(arguments))
        for name in NAME.findall(STRING.sub("", arguments)):
            given = re.findall(
                rf"\blet {name} = {STRING.pattern};", code[: call.start()], re.DOTALL
            )
            found.update(given[-1:])
    rest = ""
    at = 0
    for call in ASSERTION.finditer(code):
        if call.start() >= at:
            rest += code[at : call.start()]
            at = end_of_call(code, call.end())
    rest += code[at:]
    found.update(text for text in STRING.findall(rest) if ARTICLE.match(text))
    return {text_of(text) for text in found}


def prelude_messages(path: Path) -> set[str]:
    """Give the text of each `stop_unsupported` of `path`, a file of the prelude."""
    found: set[str] = set()
    for node in ast.walk(ast.parse(path.read_text())):
        match node:
            case ast.Call(
                func=ast.Name("stop_unsupported"), args=[ast.Constant(str(text))]
            ):
                found.add(text)
    return found


def untested() -> list[str]:
    """Give the messages that no test has, in order."""
    found = {text for path in LOWER.rglob("*.rs") for text in messages(path)}
    found |= {text for path in PRELUDE.rglob("*.py") for text in prelude_messages(path)}
    files = sorted((TESTS / "run").glob("*.rs")) + sorted((TESTS / "re").glob("*.py"))
    tests = text_of("\n".join(path.read_text() for path in files))
    return sorted(
        text for text in found if not all(part in tests for part in HOLE.split(text))
    )


def main() -> None:
    """Exit with the messages that the list lacks and the ones it has over."""
    now = untested()
    if sys.argv[1:] == ["--write"]:
        UNTESTED.write_text("".join(f"{text}\n" for text in now))
        return
    if sys.argv[1:]:
        sys.exit(__doc__)
    listed = UNTESTED.read_text().splitlines()
    errors = [f"no test has the message: {text}" for text in now if text not in listed]
    errors += [
        f"take the line out of {UNTESTED.name}: {text}"
        for text in listed
        if text not in now
    ]
    if errors:
        sys.exit("\n".join(errors))


if __name__ == "__main__":
    main()
