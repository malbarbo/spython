"""Compare the files of compiler/library/Lib with the ones of CPython.

Usage: python3 scripts/check_library.py

The python that runs the script is the CPython of the comparison. A file
that differs, or that this CPython does not have, is an error.
"""

import platform
import sys
import sysconfig
from pathlib import Path

VERSION = "3.13.5"
COPIES = Path(__file__).resolve().parent.parent / "compiler" / "library" / "Lib"


def main() -> None:
    """Exit with the names of the files that differ, if there is one."""
    if platform.python_version() != VERSION:
        sys.exit(f"the files are of CPython {VERSION}, not {platform.python_version()}")
    library = Path(sysconfig.get_path("stdlib"))
    files = sorted(path for path in COPIES.rglob("*") if path.is_file())
    if not files:
        sys.exit(f"no file in {COPIES}")
    errors: list[str] = []
    for path in files:
        name = path.relative_to(COPIES)
        original = library / name
        if not original.is_file():
            errors.append(f"{name}: not in {library}")
        elif original.read_bytes() != path.read_bytes():
            errors.append(f"{name}: differs from {original}")
    if errors:
        sys.exit("\n".join(errors))


if __name__ == "__main__":
    main()
