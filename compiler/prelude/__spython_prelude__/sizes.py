"""An `int` of the program as a size, an index or another number of C, for the builtins that need a
small one. No length reaches the limits of 31 bits, so an `int` outside them stands for the nearest
one, and one outside the C type raises the error of CPython."""

from typing import NoReturn

from __spython_prelude__.big import BigInt, Integer, bit_count, multiply
from __spython_prelude__.intrinsics import (
    Array,
    array_get,
    array_len,
    as_int,
    type_name,
)


def near(n: BigInt) -> int:
    """The limit of 31 bits on the side of `n`."""
    if n.negative:
        return -1073741824
    return 1073741823


def fits(n: BigInt, bits: int) -> bool:
    """Returns `True` if `n` fits in a number of C with a sign and `bits` bits more, `False`
    otherwise."""
    count = bit_count(n.digits)
    return count <= bits or (count == bits + 1 and n.negative and is_power(n.digits))


def is_long(n: Integer) -> bool:
    """Returns `True` if `n` fits in 64 bits with the sign, `False` otherwise."""
    return not isinstance(n, BigInt) or fits(n, 63)


def is_power(digits: Array[int]) -> bool:
    """Returns `True` if the number of `digits` is a power of 2, `False` otherwise."""
    last = array_len(digits) - 1
    top = array_get(digits, last)
    if top & (top - 1) != 0:
        return False
    for i in range(last):
        if array_get(digits, i) != 0:
            return False
    return True


def index(n: Integer) -> int:
    """`n`, the index of a subscript."""
    if isinstance(n, BigInt):
        if not fits(n, 63):
            index_error("int")
        return near(n)
    return as_int(n)


def index_by(n: Integer, x: object) -> int:
    """`index` of the `n` that the `__index__` of `x` gave."""
    if isinstance(n, BigInt) and not fits(n, 63):
        index_error(type_name(x))
    return index(n)


def bound(n: Integer) -> int:
    """`n`, a bound of a slice, which has no error."""
    if isinstance(n, BigInt):
        return near(n)
    return as_int(n)


def repeat(n: Integer, x: object, s: object) -> int:
    """`n`, which `x` gives, as the count of the repetition of `s`, a `str`, a list or a tuple. A
    list and a tuple test their length themselves."""
    if isinstance(n, BigInt):
        if not fits(n, 63):
            raise OverflowError(
                "cannot fit '" + type_name(x) + "' into an index-sized integer"
            )
        if isinstance(s, str) and len(s) > 0 and not n.negative:
            length = multiply(n, len(s))
            if isinstance(length, BigInt) and not fits(length, 63):
                raise OverflowError("repeated string is too long")
            raise MemoryError()
        return near(n)
    return as_int(n)


def size(n: Integer) -> int:
    """`n`, an argument of the type `Py_ssize_t`."""
    if isinstance(n, BigInt) and not fits(n, 63):
        raise OverflowError("Python int too large to convert to C ssize_t")
    return bound(n)


def c_int(n: Integer) -> int:
    """`n`, an argument of the type `int` of C."""
    if isinstance(n, BigInt) and not fits(n, 31):
        raise OverflowError("Python int too large to convert to C int")
    return bound(n)


def index_error(name: str) -> NoReturn:
    raise IndexError("cannot fit '" + name + "' into an index-sized integer")
