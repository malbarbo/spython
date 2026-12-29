"""The builtin functions that the compiler takes from Python, each under its
own name. A call of one of them binds its arguments as a call of a function
of the program does."""

from typing import NoReturn

from __spython_prelude__.big import BigInt, Integer, digits_of, is_negative
from __spython_prelude__.digits import digits_bits
from __spython_prelude__.intrinsics import (
    array_get,
    array_len,
    as_int,
    builder_done,
    builder_new,
    code_point,
    flush as flush_output,
    i64,
    i64_int,
    i64_shr_u,
    u32_i64,
    write,
)
from __spython_prelude__.str import hex_digit, put_hex_escape


def bin(number: Integer) -> str:
    return integer_in_base(number, 1, 98)


def oct(number: Integer) -> str:
    return integer_in_base(number, 3, 111)


def hex(number: Integer) -> str:
    return integer_in_base(number, 4, 120)


def integer_in_base(n: Integer, bits: int, letter: int) -> str:
    """`in_base` of an `n` of any size."""
    if not isinstance(n, BigInt):
        return in_base(as_int(n), bits, letter)
    before = 0
    if is_negative(n):
        before = 1
    if letter != 0:
        before += 2
    digits = digits_of(n)
    count = (i64_int(digits_bits(digits)) + bits - 1) // bits
    b = builder_new(before + count)
    if is_negative(n):
        b[0] = 45
    if letter != 0:
        b[before - 2] = 48
        b[before - 1] = letter
    # The bits that `group` holds are the next ones of `n`, from the least.
    mask = i64((1 << bits) - 1)
    group = i64(0)
    have = 0
    i = 0
    at = before + count - 1
    while at >= before:
        if have < bits and i < array_len(digits):
            group = group + (u32_i64(array_get(digits, i)) << i64(have))
            have += 32
            i += 1
        b[at] = hex_digit(i64_int(group & mask))
        group = i64_shr_u(group, i64(bits))
        have -= bits
        at -= 1
    return builder_done(b)


def in_base(n: int, bits: int, letter: int) -> str:
    """`n` in the base `2 ** bits`, in lowercase, after a 0 and the code
    point `letter` when `letter` is not 0, with a `-` before a negative
    `n`."""
    base = 1 << bits
    # The digits come from a value that is not positive, since the least
    # `int` has no opposite.
    v = n
    if n > 0:
        v = -n
    # `v - v % -base` is `v` without its last digit, a multiple of `base`.
    digits = 1
    rest = (v - v % -base) // base
    while rest != 0:
        digits += 1
        rest = (rest - rest % -base) // base
    sign = 0
    if n < 0:
        sign = 1
    prefix = 0
    if letter != 0:
        prefix = 2
    b = builder_new(sign + prefix + digits)
    if n < 0:
        b[0] = 45
    if letter != 0:
        b[sign] = 48
        b[sign + 1] = letter
    at = sign + prefix + digits - 1
    while at >= sign + prefix:
        b[at] = hex_digit(-(v % -base))
        v = (v - v % -base) // base
        at -= 1
    return builder_done(b)


def ascii[T](obj: T) -> str:
    return ascii_of(repr(obj))


def ascii_of(s: str) -> str:
    """`s` with each code point past ASCII as the escape that `repr` gives a
    code point that it does not print."""
    n = len(s)
    size = 0
    i = 0
    while i < n:
        size += escape_len(code_point(s, i))
        i += 1
    if size == n:
        return s
    b = builder_new(size)
    at = 0
    i = 0
    while i < n:
        c = code_point(s, i)
        k = escape_len(c)
        if k == 1:
            b[at] = c
        else:
            put_hex_escape(b, at, c, k)
        at += k
        i += 1
    return builder_done(b)


def escape_len(c: int) -> int:
    """How many code points `ascii` writes for `c`."""
    if c < 128:
        return 1
    if c < 256:
        return 4
    if c < 65536:
        return 6
    return 10


def print(
    *values: object,
    sep: str | None = " ",
    end: str | None = "\n",
    file: object = None,
    flush: bool = False,
) -> None:
    """Writes each of `values` as `str` gives it, with `sep` between two of them and `end` after
    the last, to the standard output, as `print` of CPython does. The `str` of a value runs after
    the write of the `sep` before it. The compiler refuses a `file` that is not `None`."""
    between = " " if sep is None else sep
    first = True
    for value in values:
        if not first:
            write(between)
        first = False
        write(value)
    write("\n" if end is None else end)
    if flush:
        flush_output()


def exit(code: object = None) -> NoReturn:
    """Ends the program with `code`, as `Quitter.__call__` of CPython does. The call raises
    `SystemExit(code)`, so `exit()` gives a `SystemExit` whose `args` is `(None,)`."""
    raise SystemExit(code)


def quit(code: object = None) -> NoReturn:
    """Ends the program with `code`, as [`exit`] does."""
    raise SystemExit(code)


def write_line(s: str) -> None:
    """Writes `s` and a line break, as an example of a docstring writes the `repr` of a value."""
    write(s)
    write("\n")
