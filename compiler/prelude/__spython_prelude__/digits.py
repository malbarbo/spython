"""The digits of the absolute value of a large `int`: an array of digits of 32 bits, the least
first. `products.py` has their product, and `big.py` the `int` of the program."""

from __spython_prelude__.arrays import resized
from __spython_prelude__.intrinsics import (
    I32,
    I64,
    Array,
    array_copy,
    array_get,
    array_len,
    array_new,
    array_set,
    i32,
    i64,
    i64_clz,
    i64_div_u,
    i64_i32,
    i64_int,
    i64_lt_u,
    i64_shr_u,
    u32_i64,
)


def zeros(count: int) -> Array[I32]:
    """`count` digits of 0, which is what a new array of `I32` holds."""
    digits: Array[I32] = array_new(count)
    return digits


def used(digits: Array[I32], n: int) -> int:
    """The number of the first `n` of `digits` without the last ones that are 0."""
    while n > 0 and array_get(digits, n - 1) == i32(0):
        n -= 1
    return n


def trimmed(digits: Array[I32]) -> Array[I32]:
    """`digits` without the last ones that are 0."""
    n = used(digits, array_len(digits))
    if n == array_len(digits):
        return digits
    return resized(digits, n)


def is_zero(digits: Array[I32]) -> bool:
    return used(digits, array_len(digits)) == 0


def low(digits: Array[I32]) -> I64:
    """The number of the first two of `digits`, without a sign."""
    n = array_len(digits)
    if n == 0:
        return i64(0)
    value = u32_i64(array_get(digits, 0))
    if n > 1:
        value = value + (u32_i64(array_get(digits, 1)) << i64(32))
    return value


def digits_bits(digits: Array[I32]) -> I64:
    """The number of bits of the number of `digits`, whose last digit is not 0."""
    n = array_len(digits)
    if n == 0:
        return i64(0)
    return (i64(n + 1) << i64(5)) - i64_clz(u32_i64(array_get(digits, n - 1)))


def bit_at(digits: Array[I32], i: int) -> bool:
    """Returns `True` if the bit `i` of the number of `digits` is 1, `False` otherwise."""
    digit = u32_i64(array_get(digits, i // 32))
    return i64_shr_u(digit, i64(i % 32)) & i64(1) != i64(0)


def low_zeros(digits: Array[I32]) -> I64:
    """The number of bits of 0 below the first bit of 1 of the number of `digits`, which is not
    0."""
    i = 0
    while array_get(digits, i) == i32(0):
        i += 1
    digit = u32_i64(array_get(digits, i))
    # A number and its opposite have only the lowest bit of 1 in common.
    return (i64(i) << i64(5)) + i64(63) - i64_clz(digit & (i64(0) - digit))


def compare_digits(xs: Array[I32], ys: Array[I32]) -> int:
    """-1, 0 or 1 as the number of `xs` is below, equal to or above the one of `ys`."""
    i = array_len(xs)
    if i != array_len(ys):
        if i > array_len(ys):
            return 1
        return -1
    while i > 0:
        i -= 1
        x = u32_i64(array_get(xs, i))
        y = u32_i64(array_get(ys, i))
        if y < x:
            return 1
        if x < y:
            return -1
    return 0


def sum_digits(xs: Array[I32], ys: Array[I32]) -> Array[I32]:
    """The digits of the sum of the numbers of `xs` and `ys`."""
    if array_len(xs) < array_len(ys):
        return sum_digits(ys, xs)
    n = array_len(xs)
    m = array_len(ys)
    digits: Array[I32] = array_new(n)
    carry = i64(0)
    i = 0
    while i < m:
        value = u32_i64(array_get(xs, i)) + u32_i64(array_get(ys, i)) + carry
        array_set(digits, i, i64_i32(value))
        carry = i64_shr_u(value, i64(32))
        i += 1
    while i < n and carry != i64(0):
        value = u32_i64(array_get(xs, i)) + carry
        array_set(digits, i, i64_i32(value))
        carry = i64_shr_u(value, i64(32))
        i += 1
    array_copy(digits, i, xs, i, n - i)
    if carry != i64(0):
        digits = resized(digits, n + 1)
        array_set(digits, n, i64_i32(carry))
    return digits


def successor(xs: Array[I32]) -> Array[I32]:
    """The digits of the number of `xs` plus 1."""
    one: Array[I32] = array_new(1)
    array_set(one, 0, i32(1))
    return sum_digits(xs, one)


def difference(xs: Array[I32], ys: Array[I32]) -> Array[I32]:
    """The digits of the number of `xs` minus the one of `ys`, which is not above it."""
    n = array_len(xs)
    m = array_len(ys)
    digits: Array[I32] = array_new(n)
    # 0 or -1.
    carry = i64(0)
    i = 0
    while i < m:
        value = u32_i64(array_get(xs, i)) - u32_i64(array_get(ys, i)) + carry
        array_set(digits, i, i64_i32(value))
        carry = value >> i64(32)
        i += 1
    while i < n and carry != i64(0):
        value = u32_i64(array_get(xs, i)) + carry
        array_set(digits, i, i64_i32(value))
        carry = value >> i64(32)
        i += 1
    array_copy(digits, i, xs, i, n - i)
    return digits


def shifted_left(xs: Array[I32], count: I64) -> Array[I32]:
    """The digits of the number of `xs` times 2 to the `count`, which is below 2^32. The last one
    may be 0."""
    zero_digits = i64_int(i64_shr_u(count, i64(5)))
    bits = count & i64(31)
    n = array_len(xs)
    digits = zeros(zero_digits + n + 1)
    carry = i64(0)
    i = 0
    at = zero_digits
    while i < n:
        value = (u32_i64(array_get(xs, i)) << bits) + carry
        array_set(digits, at, i64_i32(value))
        carry = i64_shr_u(value, i64(32))
        i += 1
        at += 1
    array_set(digits, at, i64_i32(carry))
    return digits


def shifted_right(xs: Array[I32], count: I64) -> Array[I32]:
    """The digits of the number of `xs` without its low `count` bits, which are fewer than the
    ones of the digits. The last one may be 0."""
    dropped = i64_int(i64_shr_u(count, i64(5)))
    bits = count & i64(31)
    n = array_len(xs) - dropped
    digits: Array[I32] = array_new(n)
    high = i64(0)
    i = n
    while i > 0:
        i -= 1
        value = (high << i64(32)) + u32_i64(array_get(xs, i + dropped))
        array_set(digits, i, i64_i32(i64_shr_u(value, bits)))
        high = value & i64(4294967295)
    return digits


def add_part(digits: Array[I32], at: int, part: Array[I32], p: int, n: int) -> I64:
    """Adds the `n` digits of `part` at `p` to the `n` of `digits` at `at`. Returns the last
    carry."""
    carry = i64(0)
    end = at + n
    while at < end:
        carry = u32_i64(array_get(digits, at)) + u32_i64(array_get(part, p)) + carry
        array_set(digits, at, i64_i32(carry))
        carry = i64_shr_u(carry, i64(32))
        at += 1
        p += 1
    return carry


def add_row(
    digits: Array[I32],
    at: int,
    ys: Array[I32],
    y: int,
    m: int,
    factor: I64,
    carry: I64,
) -> I64:
    """Adds the `m` digits of `ys` at `y` times `factor`, and `carry`, to the `m` of `digits` at
    `at`. Returns the last carry, which is a digit. `factor` is a digit and `carry` is up to
    2^32."""
    end = y + m
    while y < end:
        value = (
            u32_i64(array_get(ys, y)) * factor + u32_i64(array_get(digits, at)) + carry
        )
        array_set(digits, at, i64_i32(value))
        carry = i64_shr_u(value, i64(32))
        y += 1
        at += 1
    return carry


def new_quotient(xs: Array[I32], ys: Array[I32]) -> Array[I32]:
    """An array for the digits of the quotient of `xs` by `ys`, of one digit at least."""
    n = array_len(xs) - array_len(ys) + 1
    return zeros(max(n, 1))


def divide_into(quotient: Array[I32], xs: Array[I32], ys: Array[I32]) -> Array[I32]:
    """Puts the quotient of `xs` by `ys` into `quotient`, from `new_quotient`, and returns the
    rest. `ys` is not 0 and its last digit is not 0."""
    n = array_len(ys)
    m = array_len(xs)
    if m < n:
        return xs
    if n == 1:
        rest: Array[I32] = array_new(1)
        last = divide_by_digit(quotient, xs, u32_i64(array_get(ys, 0)))
        array_set(rest, 0, i64_i32(last))
        return rest
    # Algorithm D of Knuth, in section 4.3.1 of volume 2 of The Art of Computer Programming. The
    # last digit of the divisor has to have its high bit, so that a guess is 2 above at most.
    bits = i64_clz(u32_i64(array_get(ys, n - 1))) - i64(32)
    u = shifted_left(xs, bits)
    v = shifted_left(ys, bits)
    v1 = u32_i64(array_get(v, n - 1))
    v2 = u32_i64(array_get(v, n - 2))
    inverted: Array[I32] = array_new(n)
    i = 0
    while i < n:
        array_set(inverted, i, i64_i32(u32_i64(array_get(v, i)) ^ i64(-1)))
        i += 1
    j = m - n
    while j >= 0:
        top = u32_i64(array_get(u, j + n))
        q = guess(u, top, j + n, v1, v2)
        # `u - q * v` is `u + q * inverted + q - q * 2^(32 * n)`.
        top = top + add_row(u, j, inverted, 0, n, q, q) - q
        array_set(u, j + n, i64_i32(top))
        if top < i64(0):
            q = q - i64(1)
            # The last digit of `v` is 0, and what the sum carries out of it is dropped.
            add_part(u, j, v, 0, n + 1)
        array_set(quotient, j, i64_i32(q))
        j -= 1
    return resized(shifted_right(u, bits), n)


def guess(u: Array[I32], top: I64, at: int, v1: I64, v2: I64) -> I64:
    """The digit of the quotient, or the one above it, by `top`, the digit of `u` at `at`, the two
    digits before it, and the last two digits of the divisor, `v1` and `v2`."""
    value = (top << i64(32)) + u32_i64(array_get(u, at - 1))
    third = u32_i64(array_get(u, at - 2))
    q = i64_div_u(value, v1)
    rest = value - q * v1
    # `rest` and `q` below 2^32 keep the two products in 64 bits.
    while rest < i64(4294967296) and (
        i64(4294967295) < q or i64_lt_u((rest << i64(32)) + third, q * v2)
    ):
        q = q - i64(1)
        rest = rest + v1
    return q


def divide_by_digit(quotient: Array[I32], xs: Array[I32], y: I64) -> I64:
    """Puts the quotient of `xs` by `y`, a digit, into `quotient`, and returns the rest."""
    rest = i64(0)
    i = array_len(xs)
    while i > 0:
        i -= 1
        value = (rest << i64(32)) + u32_i64(array_get(xs, i))
        q = i64_div_u(value, y)
        array_set(quotient, i, i64_i32(q))
        rest = value - q * y
    return rest
