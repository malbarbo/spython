"""The product and the square of the digits of a large `int`, which have 32 bits each, the least
first. A range of digits is an array, its first index and its number of digits."""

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
    i64_i32,
    i64_shr_u,
    same,
    u32_i64,
)


def zeros(count: int) -> Array[I32]:
    """`count` digits of 0, which is what a new array of `I32` holds."""
    digits: Array[I32] = array_new(count)
    return digits


# The digits from which the algorithm of Karatsuba takes less time than the one of school, for a
# product and for a square.
CUT = 48
SQUARE_CUT = 96


def product(xs: Array[I32], ys: Array[I32]) -> Array[I32]:
    """The digits of the product of the numbers of `xs` and `ys`. The last ones may be 0."""
    if same(xs, ys):
        return square(xs)
    n = array_len(xs)
    m = array_len(ys)
    if n < m:
        return product(ys, xs)
    if m >= CUT:
        return long_product(xs, ys)
    digits = zeros(n + m)
    put_product(digits, 0, xs, 0, n, ys, 0, m)
    return digits


def long_product(xs: Array[I32], ys: Array[I32]) -> Array[I32]:
    """`product` of an `ys` of `CUT` digits at least, and an `xs` that has as many or more. It is
    apart because V8 stops inlining the calls of a loop when the function around it is large."""
    n = array_len(xs)
    m = array_len(ys)
    digits = zeros(n + m)
    work = zeros(4 * m + 128)
    if n == m:
        put_karatsuba(digits, 0, xs, 0, ys, 0, n, work, 0)
        return digits
    # The pieces of `xs` have the digits of `ys`, but for the last one.
    part = zeros(m + m)
    i = 0
    while n - i >= m:
        put_karatsuba(part, 0, xs, i, ys, 0, m, work, 0)
        # The whole product has the digits of `digits`, so no sum has a last carry.
        add_part(digits, i, part, 0, m + m)
        i += m
    last: Array[I32] = array_new(n - i)
    array_copy(last, 0, xs, i, n - i)
    add_part(digits, i, product(last, ys), 0, n - i + m)
    return digits


def square(xs: Array[I32]) -> Array[I32]:
    """`product` of `xs` and `xs`."""
    n = array_len(xs)
    digits = zeros(n + n)
    if n < SQUARE_CUT:
        put_square(digits, 0, xs, 0, n)
    else:
        put_karatsuba(digits, 0, xs, 0, xs, 0, n, zeros(4 * n + 128), 0)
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


def put_product(
    digits: Array[I32],
    at: int,
    xs: Array[I32],
    x: int,
    n: int,
    ys: Array[I32],
    y: int,
    m: int,
) -> None:
    """Puts the product of the `n` digits of `xs` at `x` and the `m` of `ys` at `y` into the
    `n + m` of `digits` at `at`, the first `m` of them 0, by the algorithm of school."""
    i = 0
    while i < n:
        factor = u32_i64(array_get(xs, x + i))
        carry = add_row(digits, at + i, ys, y, m, factor, i64(0))
        array_set(digits, at + i + m, i64_i32(carry))
        i += 1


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


def put_square(digits: Array[I32], at: int, xs: Array[I32], x: int, n: int) -> None:
    """Puts the square of the `n` digits of `xs` at `x` into the `2 * n` of `digits` at `at`, the
    first `n` of them 0."""
    # The product of each pair of digits once.
    first = x
    to = at
    after = at + n
    rest = n
    while rest > 0:
        factor = u32_i64(array_get(xs, x))
        x += 1
        rest -= 1
        carry = add_row(digits, to + 1, xs, x, rest, factor, i64(0))
        array_set(digits, after, i64_i32(carry))
        after += 1
        to += 2
    # Twice the pairs, and the squares.
    carry = i64(0)
    while at < to:
        digit = u32_i64(array_get(xs, first))
        first += 1
        digit = digit * digit
        low = digit & i64(4294967295)
        value = (u32_i64(array_get(digits, at)) << i64(1)) + low + carry
        array_set(digits, at, i64_i32(value))
        carry = i64_shr_u(value, i64(32))
        high = i64_shr_u(digit, i64(32))
        at += 1
        value = (u32_i64(array_get(digits, at)) << i64(1)) + high + carry
        array_set(digits, at, i64_i32(value))
        carry = i64_shr_u(value, i64(32))
        at += 1


def put_karatsuba(
    digits: Array[I32],
    at: int,
    xs: Array[I32],
    x: int,
    ys: Array[I32],
    y: int,
    n: int,
    work: Array[I32],
    free: int,
) -> None:
    """Puts the product of the `n` digits of `xs` at `x` and the `n` of `ys` at `y` into the
    `2 * n` of `digits` at `at`, by the algorithm of Karatsuba. `work` is free from `free` on, with
    `4 * n + 128` digits at least. The two arrays at the same index give a square."""
    squares = same(xs, ys) and x == y
    if n < SQUARE_CUT and (squares or n < CUT):
        fill(digits, at, n)
        if squares:
            put_square(digits, at, xs, x, n)
        else:
            put_product(digits, at, xs, x, n, ys, y, n)
        return
    # With `x` as `x1 * b + x0` and `y` too, `x1 * y0 + x0 * y1` is
    # `x0 * y0 + x1 * y1 - (x0 - x1) * (y0 - y1)`, which has one product.
    high = n // 2
    low = n - high
    negative = put_gap(work, free, xs, x, low, high)
    second = free
    if squares:
        negative = False
    else:
        second = free + low
        negative = negative != put_gap(work, second, ys, y, low, high)
    middle = second + low
    after = middle + low + low
    put_karatsuba(work, middle, work, free, work, second, low, work, after)
    put_karatsuba(digits, at, xs, x, ys, y, low, work, after)
    top = at + low + low
    put_karatsuba(digits, top, xs, x + low, ys, y + low, high, work, after)
    add_middle(digits, at, work, middle, low, high, not negative)


def fill(digits: Array[I32], at: int, n: int) -> None:
    """Puts 0 in the `n` digits at `at`."""
    end = at + n
    while at < end:
        array_set(digits, at, i32(0))
        at += 1


def put_gap(
    work: Array[I32], at: int, xs: Array[I32], x: int, low: int, high: int
) -> bool:
    """Puts the distance between the `low` digits of `xs` at `x` and the `high` ones after them,
    as many or one fewer, into the `low` digits of `work` at `at`. Returns `True` if the first
    number is below the second one, `False` otherwise."""
    after = x + low
    i = low - 1
    below = False
    if high == low or array_get(xs, x + i) == i32(0):
        i = high - 1
        while i > 0 and array_get(xs, x + i) == array_get(xs, after + i):
            i -= 1
        below = u32_i64(array_get(xs, x + i)) < u32_i64(array_get(xs, after + i))
    more = x
    less = after
    if below:
        more = after
        less = x
    # 0 or -1.
    carry = i64(0)
    i = 0
    while i < high:
        carry = (
            u32_i64(array_get(xs, more + i)) - u32_i64(array_get(xs, less + i)) + carry
        )
        array_set(work, at + i, i64_i32(carry))
        carry = carry >> i64(32)
        i += 1
    if high < low:
        # The digit is 0 when the first number is below the second one.
        carry = u32_i64(array_get(xs, x + i)) + carry
        array_set(work, at + i, i64_i32(carry))
    return below


def add_middle(
    digits: Array[I32],
    at: int,
    work: Array[I32],
    middle: int,
    low: int,
    high: int,
    minus: bool,
) -> None:
    """Adds the middle part of the product, whose low and high parts are in `digits` at `at`, one
    after the other. It is the sum of the two parts, minus or plus the `2 * low` digits of `work`
    at `middle`, which it changes."""
    top = at + low + low
    n = low + low
    # The sum goes to `work` first, since its two parts are where the sum goes.
    carry = i64(0)
    i = 0
    while i < n:
        value = u32_i64(array_get(digits, at + i)) + carry
        if i < high + high:
            value = value + u32_i64(array_get(digits, top + i))
        if minus:
            value = value - u32_i64(array_get(work, middle + i))
        else:
            value = value + u32_i64(array_get(work, middle + i))
        array_set(work, middle + i, i64_i32(value))
        carry = value >> i64(32)
        i += 1
    carry = carry + add_part(digits, at + low, work, middle, n)
    at += low + n
    while carry != i64(0):
        carry = u32_i64(array_get(digits, at)) + carry
        array_set(digits, at, i64_i32(carry))
        carry = i64_shr_u(carry, i64(32))
        at += 1
