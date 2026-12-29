"""The functions on a value of `int | float`, which test its type when the
program runs. The test of `int` comes before the one of `BigInt`: without the `BigInt`, the
checker sees the rest as the `float` of an annotation, which is an f64."""

from __spython_prelude__.big import BigInt, absolute as absolute_int, stop_big
from __spython_prelude__.intrinsics import Number


def as_float(x: Number) -> float:
    if isinstance(x, int):
        return float(x)
    if isinstance(x, BigInt):
        stop_big()
    return x


def absolute(x: Number) -> Number:
    if isinstance(x, int):
        return absolute_int(x)
    if isinstance(x, BigInt):
        return absolute_int(x)
    return abs(x)


def truncated(x: Number) -> int:
    """`int(x)`, which drops the part of a `float` after the point."""
    if isinstance(x, int):
        return x
    if isinstance(x, BigInt):
        stop_big()
    return int(x)


def rounded(x: Number) -> int:
    if isinstance(x, int):
        return x
    if isinstance(x, BigInt):
        stop_big()
    return round(x)


def rounded_to(x: Number, digits: int) -> Number:
    if isinstance(x, int):
        return round(x, digits)
    if isinstance(x, BigInt):
        stop_big()
    return round(x, digits)
