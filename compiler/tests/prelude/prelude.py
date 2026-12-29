"""The package of the prelude in CPython, for the tests of the regular expressions."""

import os
import sys

import intrinsics


def install(prelude, work):
    """Writes the package of the prelude into `work`, with the intrinsics of this directory as
    its module `intrinsics`, and puts it on the path. CPython 3.13 does not evaluate the
    annotations of the package. A script imports the intrinsics as `intrinsics`, the same module,
    and ty reads their types from the file."""
    package = os.path.join(work, "__spython_prelude__")
    os.makedirs(package, exist_ok=True)
    for name in os.listdir(prelude):
        if not name.endswith(".py"):
            continue
        with open(os.path.join(prelude, name), encoding="utf-8") as f:
            source = f.read()
        with open(os.path.join(package, name), "w", encoding="utf-8") as f:
            f.write("from __future__ import annotations\n" + source)
    sys.modules["__spython_prelude__.intrinsics"] = intrinsics
    sys.path.insert(0, work)


def start():
    """Installs the prelude from the arguments of the script and returns the count of random
    patterns, which `RE_PATTERNS` may change."""
    install(sys.argv[1], sys.argv[2])
    return int(os.environ.get("RE_PATTERNS", "4000"))


def index_group(groups, groupindex):
    """The name of each group of `groupindex`, or `None`, by number from 0 to `groups - 1`."""
    names = [None] * groups
    for name, i in groupindex.items():
        names[i] = name
    return names


def report(failures):
    """Prints the first failures, one value on each line."""
    for failure in failures[:20]:
        print(*(ascii(x) for x in failure), sep="\n  ")
