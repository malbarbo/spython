"""The operators on two `int`s of any size of the prelude, each with the test of the ones that need
no `BigInt`."""

from __spython_prelude__.big import (
    Integer,
    add,
    bitwise,
    compare,
    floor_divide,
    modulo,
    multiply,
    subtract,
)


def is_half(x: int) -> bool:
    """Returns `True` if the sum of `x` and of another such `int` fits in 31 bits, `False`
    otherwise."""
    return -536870912 <= x < 536870912


def plus(a: Integer, b: Integer) -> Integer:
    if isinstance(a, int) and isinstance(b, int) and is_half(a) and is_half(b):
        return a + b
    return add(a, b)


def minus(a: Integer, b: Integer) -> Integer:
    if isinstance(a, int) and isinstance(b, int) and is_half(a) and is_half(b):
        return a - b
    return subtract(a, b)


def times(a: Integer, b: Integer) -> Integer:
    # The product of two `float`s is exact around the limits of 31 bits.
    if (
        isinstance(a, int)
        and isinstance(b, int)
        and -1073741824.0 <= float(a) * float(b) <= 1073741823.0
    ):
        return a * b
    return multiply(a, b)


def quotient(a: Integer, b: Integer) -> Integer:
    if isinstance(a, int) and isinstance(b, int) and (b != -1 or is_half(a)):
        return a // b
    return floor_divide(a, b)


def rest(a: Integer, b: Integer) -> Integer:
    if isinstance(a, int) and isinstance(b, int):
        return a % b
    return modulo(a, b)


def both(a: Integer, b: Integer) -> Integer:
    """`a & b`."""
    if isinstance(a, int) and isinstance(b, int):
        return a & b
    return bitwise(a, b, 0)


def either(a: Integer, b: Integer) -> Integer:
    """`a | b`."""
    if isinstance(a, int) and isinstance(b, int):
        return a | b
    return bitwise(a, b, 1)


def inverted(a: Integer) -> Integer:
    """`~a`."""
    if isinstance(a, int):
        return ~a
    return subtract(-1, a)


def below(a: Integer, b: Integer) -> bool:
    if isinstance(a, int) and isinstance(b, int):
        return a < b
    return compare(a, b) < 0


def same_int(a: Integer, b: Integer) -> bool:
    if isinstance(a, int) and isinstance(b, int):
        return a == b
    return compare(a, b) == 0
