"""The functions on a value of `int | float`, which test its type when the
program runs. The test of `int` comes before the one of `BigInt`: without the `BigInt`, the
checker sees the rest as the `float` of an annotation, which is an f64."""

from __spython_prelude__.big import (
    BigInt,
    Integer,
    absolute as absolute_int,
    big_float,
    int_of_float,
    round_float,
    round_to,
    stop_big,
)
from __spython_prelude__.intrinsics import Number


def as_float(x: Number) -> float:
    if isinstance(x, int):
        return float(x)
    if isinstance(x, BigInt):
        return big_float(x)
    return x


def as_small_float(x: Number) -> float:
    """`as_float` for a function of `math`, which does not take a `BigInt` yet."""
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


def truncated(x: Number) -> Integer:
    """`int(x)`, which drops the part of a `float` after the point."""
    if isinstance(x, int):
        return x
    if isinstance(x, BigInt):
        return x
    return int_of_float(x)


def rounded(x: Number) -> Integer:
    if isinstance(x, int):
        return x
    if isinstance(x, BigInt):
        return x
    return round_float(x)


def rounded_to(x: Number, digits: Integer) -> Number:
    if isinstance(x, int):
        return round_to(x, digits)
    if isinstance(x, BigInt):
        return round_to(x, digits)
    if isinstance(digits, BigInt):
        stop_big()
    return round(x, digits)
