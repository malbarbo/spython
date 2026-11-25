"""The operators on a value of `int | float`, which test the type of each
operand when the program runs."""

from __spython_prelude__.intrinsics import Number


def as_float(x: Number) -> float:
    if isinstance(x, int):
        return float(x)
    return x


def add(a: Number, b: Number) -> Number:
    if isinstance(a, int) and isinstance(b, int):
        return a + b
    return as_float(a) + as_float(b)


def sub(a: Number, b: Number) -> Number:
    if isinstance(a, int) and isinstance(b, int):
        return a - b
    return as_float(a) - as_float(b)


def mul(a: Number, b: Number) -> Number:
    if isinstance(a, int) and isinstance(b, int):
        return a * b
    return as_float(a) * as_float(b)


def truediv(a: Number, b: Number) -> float:
    if isinstance(a, int) and isinstance(b, int):
        return a / b
    return as_float(a) / as_float(b)


def floordiv(a: Number, b: Number) -> Number:
    if isinstance(a, int) and isinstance(b, int):
        return a // b
    return as_float(a) // as_float(b)


def mod(a: Number, b: Number) -> Number:
    if isinstance(a, int) and isinstance(b, int):
        return a % b
    return as_float(a) % as_float(b)


def power(a: Number, b: int) -> Number:
    """`a ** b`. The checker rejects an exponent that may be a `float`."""
    if isinstance(a, int):
        return a**b
    return a ** float(b)


def neg(x: Number) -> Number:
    if isinstance(x, int):
        return -x
    return -x


def absolute(x: Number) -> Number:
    if isinstance(x, int):
        return abs(x)
    return abs(x)


def as_int(x: Number) -> int:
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
