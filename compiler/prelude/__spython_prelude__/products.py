"""The product and the square of the digits of a large `int`, which have 32 bits each, the least
first. A range of digits is an array, its first index and its number of digits."""

from __spython_prelude__.intrinsics import (
    I32,
    I64,
    Array,
    array_get,
    array_len,
    array_new,
    array_set,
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


def product(xs: Array[I32], ys: Array[I32]) -> Array[I32]:
    """The digits of the product of the numbers of `xs` and `ys`. The last ones may be 0."""
    if same(xs, ys):
        return square(xs)
    n = array_len(xs)
    m = array_len(ys)
    digits = zeros(n + m)
    put_product(digits, 0, xs, 0, n, ys, 0, m)
    return digits


def square(xs: Array[I32]) -> Array[I32]:
    """`product` of `xs` and `xs`."""
    n = array_len(xs)
    digits = zeros(n + n)
    put_square(digits, 0, xs, 0, n)
    return digits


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
    i = 0
    while i < n:
        factor = u32_i64(array_get(xs, x + i))
        rest = n - 1 - i
        carry = add_row(digits, at + i + i + 1, xs, x + i + 1, rest, factor, i64(0))
        array_set(digits, at + i + n, i64_i32(carry))
        i += 1
    # Twice the pairs, and the squares.
    carry = i64(0)
    i = 0
    while i < n:
        digit = u32_i64(array_get(xs, x + i))
        digit = digit * digit
        low = digit & i64(4294967295)
        value = (u32_i64(array_get(digits, at)) << i64(1)) + low + carry
        array_set(digits, at, i64_i32(value))
        carry = i64_shr_u(value, i64(32))
        high = i64_shr_u(digit, i64(32))
        value = (u32_i64(array_get(digits, at + 1)) << i64(1)) + high + carry
        array_set(digits, at + 1, i64_i32(value))
        carry = i64_shr_u(value, i64(32))
        at += 2
        i += 1
