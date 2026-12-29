"""The operators of `int` that need no instruction of their own."""

from typing import NoReturn

from __spython_prelude__.big import (
    BigInt,
    Integer,
    bit_count as digits_bits,
    digits_of,
    fits,
    int_of_i64,
    is_negative,
    normal,
    plain_int,
)
from __spython_prelude__.intrinsics import (
    I32,
    I64,
    Array,
    array_get,
    array_len,
    array_set,
    as_int,
    code_point,
    decimal_value,
    i64,
    i64_div_u,
    i64_i32,
    i64_int,
    i64_shr_u,
    is_int_member,
    kind_of,
    stop,
    u32_i64,
)
from __spython_prelude__.products import zeros
from __spython_prelude__.str import is_space, repr_of


def bit_length(n: Integer) -> Integer:
    """`int.bit_length`, the number of bits of `abs(n)` without the zeros
    on the left."""
    return int_of_i64(digits_bits(digits_of(n)))


def size_in_bits(n: Integer) -> int:
    """`bit_length` of an `n` with fewer than 2^30 bits."""
    return i64_int(digits_bits(digits_of(n)))


def bit_count(n: Integer) -> int:
    """`int.bit_count`, the number of ones among the bits of `abs(n)`."""
    digits = digits_of(n)
    ones = 0
    i = array_len(digits)
    while i > 0:
        i -= 1
        digit = u32_i64(array_get(digits, i))
        while digit != i64(0):
            # This takes the lowest bit of 1 away.
            digit = digit & (digit - i64(1))
            ones += 1
    return ones


def real(n: Integer) -> Integer:
    return plain_int(n)


def imag(n: Integer) -> int:
    return 0


def numerator(n: Integer) -> Integer:
    return plain_int(n)


def denominator(n: Integer) -> int:
    return 1


def conjugate(n: Integer) -> Integer:
    return plain_int(n)


def as_integer_ratio(n: Integer) -> tuple[Integer, int]:
    return (plain_int(n), 1)


def is_integer(n: Integer) -> bool:
    return True


def length(n: int) -> int:
    """`n`, the result of a method `__len__`, which `len` and the truth of an object take. A
    negative `n` raises `ValueError`."""
    if n < 0:
        raise ValueError("__len__() should return >= 0")
    return n


def length_of(n: Integer) -> Integer:
    """`length` of an `n` of any size, which raises `OverflowError` outside `Py_ssize_t`."""
    if not isinstance(n, BigInt):
        return length(as_int(n))
    if is_negative(n):
        length(-1)
    if not fits(n, 63):
        raise OverflowError("cannot fit 'int' into an index-sized integer")
    return n


def length_truth(n: Integer) -> bool:
    """The truth of an object whose `__len__` gives `n`."""
    count = length_of(n)
    return isinstance(count, BigInt) or as_int(count) != 0


def length_hint(n: Integer) -> None:
    """Tests `n`, the length that `list` and others ask for before the items. CPython takes the
    memory for the pointers of the items first, and no more than 2^60 - 1 fit."""
    count = length_of(n)
    if isinstance(count, BigInt) and not fits(count, 60):
        raise MemoryError()


def small_of_str(s: str, base: int) -> int:
    """`int(s, base)` in the prelude, which stops the program for an `int` outside 31 bits."""
    n = int_of_str(s, base)
    if isinstance(n, BigInt):
        stop(
            "the result of int does not fit in an int, which goes from -1073741824 to 1073741823"
        )
    return n


def int_of_str(s: str, base: int) -> Integer:
    """`int(s, base)`, as `PyLong_FromString` of CPython reads `s` after it
    takes each decimal digit to ASCII and each white space to a space."""
    if (base != 0 and base < 2) or base > 36:
        raise ValueError("int() base must be >= 2 and <= 36, or 0")
    # The error gives the base of the call, before a base of 0 becomes the
    # base of the prefix.
    given = base
    n = len(s)
    i = 0
    while is_ascii_space(ascii_at(s, i)):
        i += 1
    negative = False
    if ascii_at(s, i) == 43:
        i += 1
    elif ascii_at(s, i) == 45:
        negative = True
        i += 1
    # A 0 then a digit, the old octal, is an int with base 0 only if it is 0.
    zero_only = False
    if base == 0:
        base = 10
        if ascii_at(s, i) == 48:
            if is_prefix(ascii_at(s, i + 1), 16):
                base = 16
            elif is_prefix(ascii_at(s, i + 1), 8):
                base = 8
            elif is_prefix(ascii_at(s, i + 1), 2):
                base = 2
            else:
                zero_only = True
    if ascii_at(s, i) == 48 and is_prefix(ascii_at(s, i + 1), base):
        i += 2
        if ascii_at(s, i) == 95:
            i += 1
    if ascii_at(s, i) == 95:
        invalid(s, given)
    start = i
    digits = 0
    nonzero = False
    underscore = False
    while digit_value(ascii_at(s, i)) < base or ascii_at(s, i) == 95:
        if ascii_at(s, i) == 95:
            if underscore:
                invalid(s, given)
            underscore = True
        else:
            underscore = False
            digits += 1
            if digit_value(ascii_at(s, i)) != 0:
                nonzero = True
        i += 1
    if underscore:
        invalid(s, given)
    end = i
    if digits == 0:
        invalid(s, given)
    while is_ascii_space(ascii_at(s, i)):
        i += 1
    if i < n:
        invalid(s, given)
    if (
        digits > 4300
        and base != 2
        and base != 4
        and base != 8
        and base != 16
        and base != 32
    ):
        raise ValueError(
            "Exceeds the limit (4300 digits) for integer string conversion: value has "
            + str(digits)
            + " digits; use sys.set_int_max_str_digits() to increase the limit"
        )
    if zero_only and nonzero:
        invalid(s, given)
    # The value goes down from 0, since the least int has no opposite.
    value = 0
    i = start
    while i < end:
        d = digit_value(ascii_at(s, i))
        if d < base:
            if value < (-1073741824 + d + base - 1) // base:
                return large_of_str(s, start, end, base, negative)
            value = value * base - d
        i += 1
    if negative:
        return value
    if value == -1073741824:
        return large_of_str(s, start, end, base, negative)
    return -value


def large_of_str(s: str, start: int, end: int, base: int, negative: bool) -> Integer:
    """The `int` of the digits in `base` from `start` to `end` of `s`, with an underscore between
    two of them."""
    bits = 1
    while (1 << bits) < base:
        bits += 1
    # The bits of a group of 32 characters fill `bits` digits.
    digits = zeros((end - start) // 32 * bits + bits + 1)
    if 1 << bits == base:
        fill_by_bits(digits, s, start, end, bits)
        return normal(negative, digits)
    # The largest power of `base` up to 2^32 takes the characters of a group at once.
    limit = i64_div_u(i64(4294967296), i64(base))
    count = 0
    group = i64(0)
    scale = i64(1)
    i = start
    while i < end:
        d = digit_value(ascii_at(s, i))
        if d < base:
            group = group * i64(base) + i64(d)
            scale = scale * i64(base)
            if limit < scale:
                count = times_plus(digits, count, scale, group)
                group = i64(0)
                scale = i64(1)
        i += 1
    times_plus(digits, count, scale, group)
    return normal(negative, digits)


def fill_by_bits(digits: Array[I32], s: str, start: int, end: int, bits: int) -> None:
    """Puts the number from `start` to `end` of `s`, whose characters have `bits` bits each, into
    `digits`."""
    count = 0
    group = i64(0)
    have = 0
    i = end
    while i > start:
        i -= 1
        d = digit_value(ascii_at(s, i))
        if d < 1 << bits:
            group = group + (i64(d) << i64(have))
            have += bits
            if have >= 32:
                array_set(digits, count, i64_i32(group))
                count += 1
                group = i64_shr_u(group, i64(32))
                have -= 32
    array_set(digits, count, i64_i32(group))


def times_plus(digits: Array[I32], count: int, scale: I64, group: I64) -> int:
    """Replaces the number of the first `count` of `digits` by its product by `scale`, up to 2^32,
    plus `group`, which is below `scale`. Returns the new count."""
    carry = group
    i = 0
    while i < count:
        value = u32_i64(array_get(digits, i)) * scale + carry
        array_set(digits, i, i64_i32(value))
        carry = i64_shr_u(value, i64(32))
        i += 1
    if carry != i64(0):
        array_set(digits, count, i64_i32(carry))
        count += 1
    return count


def ascii_at(s: str, i: int) -> int:
    """The code point at `i` of `s` as CPython reads it for an `int`: a
    decimal digit as its ASCII digit, a white space as a space, another code
    point past ASCII as `?`, and 0 past the end."""
    if i >= len(s):
        return 0
    c = code_point(s, i)
    if c < 127:
        return c
    if is_space(c):
        return 32
    d = decimal_value(c)
    if d >= 0:
        return 48 + d
    return 63


def is_ascii_digit(c: int) -> bool:
    return 48 <= c <= 57


def is_ascii_space(c: int) -> bool:
    return c == 32 or 9 <= c <= 13


def is_prefix(c: int, base: int) -> bool:
    """Returns `True` if `c` is the letter after the 0 of the prefix of
    `base`, `False` otherwise."""
    if base == 16:
        return c == 120 or c == 88
    if base == 8:
        return c == 111 or c == 79
    if base == 2:
        return c == 98 or c == 66
    return False


def digit_value(c: int) -> int:
    """The value of the ASCII digit or letter `c`, and 37 for another code point."""
    if 48 <= c <= 57:
        return c - 48
    if 97 <= c <= 122:
        return c - 87
    if 65 <= c <= 90:
        return c - 55
    return 37


def invalid(s: str, base: int) -> NoReturn:
    text = repr_of(s)
    if len(text) > 200:
        text = text[:200]
    raise ValueError("invalid literal for int() with base " + str(base) + ": " + text)


def is_int(x: object) -> bool:
    """Returns `True` if `x` is an `int`, a `bool` too, `False` otherwise."""
    return 1 <= kind_of(x) <= 2


def exact_int(x: object) -> bool:
    """Returns `True` if `x` is an `int` other than a `bool` and a member of an `IntEnum` or of an
    `IntFlag`, `False` otherwise."""
    return kind_of(x) == 2 and not is_int_member(x)


def is_bool(x: object) -> bool:
    """Returns `True` if `x` is a `bool`, `False` otherwise."""
    return kind_of(x) == 1
