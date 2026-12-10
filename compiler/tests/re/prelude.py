"""The package of the prelude in CPython, for the tests of the regular expressions."""

import os
import shutil
import sys

HERE = os.path.dirname(os.path.abspath(__file__))


def install(prelude, work):
    """Writes the package of the prelude into `work`, with the intrinsics of this directory, and
    puts it on the path. CPython 3.13 does not evaluate the annotations of the package."""
    package = os.path.join(work, "__spython_prelude__")
    os.makedirs(package, exist_ok=True)
    for name in os.listdir(prelude):
        if not name.endswith(".py"):
            continue
        with open(os.path.join(prelude, name), encoding="utf-8") as f:
            source = f.read()
        with open(os.path.join(package, name), "w", encoding="utf-8") as f:
            f.write("from __future__ import annotations\n" + source)
    shutil.copy(os.path.join(HERE, "intrinsics.py"), package)
    sys.path.insert(0, work)
