"""`str.translate`. It is out of the module `str`, which the tests run in CPython and which imports
no class of the prelude."""

from __spython_prelude__.big import BigInt
from __spython_prelude__.dict import Dict
from __spython_prelude__.intrinsics import (
    builder_done,
    builder_new,
    code_point,
    hash_of,
    plain,
    stop,
)


def translate[K, V](s: str, table: Dict[K, V]) -> str:
    """`s` with the value of each code point in `table` in its place, which is a code point, a
    `str`, or `None` for no character. A code point that is not in `table` stays."""
    if len(s) == 0:
        return plain(s)
    points: list[int] = []
    i = 0
    while i < len(s):
        c = code_point(s, i)
        i += 1
        ix = table.find_object(c, hash_of(c))
        if ix < 0:
            points.append(c)
            continue
        x = table.value_object(ix)
        if x is None:
            continue
        if isinstance(x, str):
            j = 0
            while j < len(x):
                points.append(code_point(x, j))
                j += 1
        elif isinstance(x, int):
            if x < 0 or x > 0x10FFFF:
                raise ValueError("character mapping must be in range(0x110000)")
            if 0xD800 <= x <= 0xDFFF:
                stop(
                    "str.translate gives a surrogate, which a str of spython does not hold"
                )
            points.append(x)
        elif isinstance(x, BigInt):
            # CPython raises `ValueError` for any `int` out of the range.
            raise ValueError("character mapping must be in range(0x110000)")  # noqa: TRY004
        else:
            raise TypeError("character mapping must return integer, None or str")
    b = builder_new(len(points))
    i = 0
    while i < len(points):
        b[i] = points[i]
        i += 1
    return builder_done(b)
