"""An `int` that does not fit in 31 bits. An `int` of the program is an `int` of the prelude when it
fits, and only then, and a `BigInt` otherwise, so one value has one form."""

from typing import NoReturn, final

from __spython_prelude__.intrinsics import (
    I64,
    Array,
    array_copy,
    array_get,
    array_len,
    array_new,
    array_set,
    as_float,
    as_int,
    builder_done,
    builder_new,
    i64,
    i64_shr_u,
    kind_of,
    stop,
)

type Integer = int | BigInt
"""An `int` of the program."""


@final
class BigInt:
    """An `int` outside 31 bits, as its sign and the digits of its absolute value in the base 2^15,
    the least first. The last digit is not 0."""

    negative: bool
    digits: Array[int]

    def __init__(self, negative: bool, digits: Array[int]) -> None:
        self.negative = negative
        self.digits = digits

    def type_name(self) -> str:
        return "int"

    def __repr__(self) -> str:
        return text(self)

    def hash(self) -> I64:
        """The rest of the division by 2^61 - 1, with the sign, as `long_hash` of CPython gives it.
        The rest needs no division, since 2^61 is 1 there."""
        prime = i64(2305843009213693951)
        h = i64(0)
        i = array_len(self.digits) - 1
        while i >= 0:
            high = i64_shr_u(h, i64(46))
            h = ((h << i64(15)) & prime) + high + i64(array_get(self.digits, i))
            i -= 1
        h = (h & prime) + i64_shr_u(h, i64(61))
        if h == prime:
            h = i64(0)
        if self.negative:
            h = (h ^ i64(-1)) + i64(1)
        if h == i64(-1):
            return i64(-2)
        return h


def compare(a: object, b: object) -> int:
    """-1, 0 or 1 as `a` comes before, with or after `b`, and 2 when they have no order, where one
    of them at least is a `BigInt`."""
    if isinstance(a, BigInt):
        if isinstance(b, BigInt):
            return compare_big(a, b)
        return compare_with(a, b)
    if isinstance(b, BigInt):
        order = compare_with(b, a)
        if order == 2:
            return 2
        return -order
    return 2


def compare_with(a: BigInt, x: object) -> int:
    """`compare` of `a` and `x`, which is no `BigInt`."""
    kind = kind_of(x)
    if kind == 3:
        return compare_float(a, as_float(x))
    if kind == 1 or kind == 2:
        return sign(a)
    return 2


def sign(a: BigInt) -> int:
    if a.negative:
        return -1
    return 1


def compare_big(a: BigInt, b: BigInt) -> int:
    if a.negative != b.negative:
        return sign(a)
    return sign(a) * compare_digits(a.digits, b.digits)


def compare_digits(xs: Array[int], ys: Array[int]) -> int:
    """-1, 0 or 1 as the number of `xs` is below, equal to or above the one of `ys`."""
    i = array_len(xs)
    if i != array_len(ys):
        if i > array_len(ys):
            return 1
        return -1
    while i > 0:
        i -= 1
        x = array_get(xs, i)
        y = array_get(ys, i)
        if x > y:
            return 1
        if x < y:
            return -1
    return 0


def compare_float(a: BigInt, x: float) -> int:
    """`compare` of `a` and `x` by the digits of `x` in the base 2^15. Each step on `x` is a product
    by a power of 2 or drops the digit at the top, so it is exact."""
    if x != x:  # noqa: PLR0124 -- only NaN differs from itself, and math is not imported
        return 2
    if (x < 0.0) != a.negative:
        return sign(a)
    rest = abs(x)
    n = array_len(a.digits)
    if rest > 1.7976931348623157e308:
        return -sign(a)
    # Every finite `float` is below 2^1024, which has 69 digits.
    if n > 69:
        return sign(a)
    scale = 1.0
    i = 1
    while i < n:
        scale *= 32768.0
        i += 1
    if rest / scale >= 32768.0:
        return -sign(a)
    while i > 0:
        i -= 1
        digit = int(rest / scale)
        if digit != array_get(a.digits, i):
            if digit < array_get(a.digits, i):
                return sign(a)
            return -sign(a)
        rest -= float(digit) * scale
        scale /= 32768.0
    if rest > 0.0:
        return -sign(a)
    return 0


def add(a: object, b: object) -> Integer:
    """`a + b` of two `int`s of the program."""
    return add_signed(big_of(a), big_of(b), False)


def subtract(a: object, b: object) -> Integer:
    """`a - b` of two `int`s of the program."""
    return add_signed(big_of(a), big_of(b), True)


def multiply(a: object, b: object) -> Integer:
    """`a * b` of two `int`s of the program, by the product of school."""
    x = big_of(a)
    y = big_of(b)
    n = array_len(x.digits)
    m = array_len(y.digits)
    digits: Array[int] = array_new(n + m)
    i = 0
    while i < n + m:
        array_set(digits, i, 0)
        i += 1
    i = 0
    while i < n:
        digit = array_get(x.digits, i)
        carry = 0
        j = 0
        while j < m:
            # At most 32767 * 32767 + 2 * 32767, the largest `int`.
            value = digit * array_get(y.digits, j) + array_get(digits, i + j) + carry
            array_set(digits, i + j, value & 32767)
            carry = value >> 15
            j += 1
        array_set(digits, i + m, carry)
        i += 1
    return normal(x.negative != y.negative, digits)


def absolute(a: object) -> Integer:
    """`abs(a)` of an `int` of the program."""
    if isinstance(a, BigInt):
        if a.negative:
            return BigInt(False, a.digits)
        return a
    x = as_int(a)
    if x >= 0:
        return x
    return subtract(0, x)


def big_of(x: object) -> BigInt:
    """`x`, an `int` of the program, as a `BigInt`, also when it fits in 31 bits. 0 has no digit."""
    if isinstance(x, BigInt):
        return x
    n = as_int(x)
    # -1073741824 has no opposite, so the digits come from the number below 0.
    rest = n
    if n > 0:
        rest = -n
    count = 0
    if rest <= -1073741824:
        count = 3
    elif rest <= -32768:
        count = 2
    elif rest < 0:
        count = 1
    digits: Array[int] = array_new(count)
    i = 0
    while i < count:
        above = -(rest // -32768)
        array_set(digits, i, above * 32768 - rest)
        rest = above
        i += 1
    return BigInt(n < 0, digits)


def normal(negative: bool, digits: Array[int]) -> Integer:
    """The `int` of the program with the sign and the `digits`, whose last ones may be 0."""
    n = array_len(digits)
    while n > 0 and array_get(digits, n - 1) == 0:
        n -= 1
    if n < 3 or (n == 3 and negative and is_least(digits)):
        value = 0
        while n > 0:
            n -= 1
            value = value * 32768 - array_get(digits, n)
        if negative:
            return value
        return -value
    if n == array_len(digits):
        return BigInt(negative, digits)
    kept: Array[int] = array_new(n)
    array_copy(kept, 0, digits, 0, n)
    return BigInt(negative, kept)


def is_least(digits: Array[int]) -> bool:
    """Returns `True` if the first three digits are the ones of 1073741824, whose opposite fits in
    31 bits, `False` otherwise."""
    return (
        array_get(digits, 2) == 1
        and array_get(digits, 1) == 0
        and array_get(digits, 0) == 0
    )


def add_signed(a: BigInt, b: BigInt, opposite: bool) -> Integer:
    """`a + b`, or `a - b` when `opposite` is `True`."""
    negative = b.negative != opposite
    if a.negative == negative:
        return normal(negative, sum_digits(a.digits, b.digits))
    if compare_digits(a.digits, b.digits) >= 0:
        return normal(a.negative, difference(a.digits, b.digits))
    return normal(negative, difference(b.digits, a.digits))


def sum_digits(xs: Array[int], ys: Array[int]) -> Array[int]:
    if array_len(xs) < array_len(ys):
        return sum_digits(ys, xs)
    n = array_len(xs)
    digits: Array[int] = array_new(n + 1)
    carry = 0
    i = 0
    while i < n:
        value = array_get(xs, i) + carry
        if i < array_len(ys):
            value += array_get(ys, i)
        array_set(digits, i, value & 32767)
        carry = value >> 15
        i += 1
    array_set(digits, n, carry)
    return digits


def difference(xs: Array[int], ys: Array[int]) -> Array[int]:
    """The digits of the number of `xs` minus the one of `ys`, which is not above it."""
    n = array_len(xs)
    digits: Array[int] = array_new(n)
    carry = 0
    i = 0
    while i < n:
        value = array_get(xs, i) + carry
        if i < array_len(ys):
            value -= array_get(ys, i)
        array_set(digits, i, value & 32767)
        carry = value >> 15
        i += 1
    return digits


def stop_big() -> NoReturn:
    """Stops the program at an operation that does not take a `BigInt` yet."""
    stop("this operation takes an int from -1073741824 to 1073741823 alone")


def text(a: BigInt) -> str:
    """The `str` of `a`, by the digits of `a` in the base 10000."""
    n = array_len(a.digits)
    # 10^4300 is below 2^14285.
    if (n - 1) * 15 >= 14285:
        too_many_digits()
    # 15 bits have fewer than 4.52 decimal digits.
    parts: Array[int] = array_new(n * 113 // 100 + 1)
    count = 0
    i = n - 1
    while i >= 0:
        carry = array_get(a.digits, i)
        i -= 1
        j = 0
        while j < count:
            value = array_get(parts, j) * 32768 + carry
            array_set(parts, j, value % 10000)
            carry = value // 10000
            j += 1
        while carry > 0:
            array_set(parts, count, carry % 10000)
            carry = carry // 10000
            count += 1
    top = str(array_get(parts, count - 1))
    length = len(top) + (count - 1) * 4
    if length > 4300:
        too_many_digits()
    start = 0
    if a.negative:
        start = 1
    out = builder_new(start + length)
    if a.negative:
        out[0] = 45
    i = start + length - 1
    j = 0
    while j < count:
        part = array_get(parts, j)
        k = 0
        while k < 4 and i >= start:
            out[i] = 48 + part % 10
            part = part // 10
            i -= 1
            k += 1
        j += 1
    return builder_done(out)


def too_many_digits() -> NoReturn:
    raise ValueError(
        "Exceeds the limit (4300 digits) for integer string conversion; use "
        "sys.set_int_max_str_digits() to increase the limit"
    )
