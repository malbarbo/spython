"""The functions on a value of `int | float`, which test its type when the
program runs."""

from __spython_prelude__.intrinsics import Number


def as_float(x: Number) -> float:
    if isinstance(x, int):
        return float(x)
    return x


def absolute(x: Number) -> Number:
    if isinstance(x, int):
        return abs(x)
    return abs(x)


def truncated(x: Number) -> int:
    """`int(x)`, which drops the part of a `float` after the point."""
    if isinstance(x, int):
        return x
    return int(x)


def rounded(x: Number) -> int:
    if isinstance(x, int):
        return x
    return round(x)


def rounded_to(x: Number, digits: int) -> Number:
    if isinstance(x, int):
        return round(x, digits)
    return round(x, digits)
