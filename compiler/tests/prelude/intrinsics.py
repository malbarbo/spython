"""The intrinsics that the prelude calls in the tests of the regular expressions and of `big.py`, for
CPython. An `I32` is an `int` of 32 bits and an `I64` one of 64, with the arithmetic of WASM, and a
value or a call that the compiled code does not allow stops the test."""

import enum
import math
import unicodedata


class Stopped(Exception):
    """What `stop` raises, the place where the compiled program stops with a limit."""


def stop(text):
    raise Stopped(text)


def stop_unsupported(what):
    raise Stopped(what)


def _wrap(n):
    n &= 0xFFFFFFFF
    return n - (1 << 32) if n >= 1 << 31 else n


class I32:
    __slots__ = ("value",)

    def __init__(self, value):
        assert -(1 << 31) <= value < 1 << 31, value
        self.value = value

    def __and__(self, other):
        return I32(self.value & _i32(other).value)

    def __or__(self, other):
        return I32(self.value | _i32(other).value)

    def __lshift__(self, other):
        return I32(_wrap(self.value << _count(other)))

    def __rshift__(self, other):
        return I32(self.value >> _count(other))

    def __eq__(self, other):
        return self.value == _i32(other).value

    def __ne__(self, other):
        return not self == other

    __hash__ = None

    def __repr__(self):
        return f"i32({self.value})"


def _i32(x):
    if type(x) is not I32:
        raise TypeError(f"an I32 with a {type(x).__name__}")
    return x


def _count(shift):
    count = _i32(shift).value
    if not 0 <= count < 32:
        raise ValueError(f"a shift of an I32 by {count}")
    return count


def i32(n):
    """A literal of the prelude goes from -2^31 to 2^32 - 1, and any other `int` has 31 bits."""
    if type(n) is not int or not -(1 << 31) <= n < 1 << 32:
        raise ValueError(f"i32 of {n!r}")
    return I32(_wrap(n))


def i32_int(x):
    value = _i32(x).value
    if not -(1 << 30) <= value < 1 << 30:
        stop(f"i32_int of {value}")
    return value


def i32_lt_u(x, y):
    return _i32(x).value & 0xFFFFFFFF < _i32(y).value & 0xFFFFFFFF


class I64:
    """The value is the one without a sign, from 0 to 2^64 - 1."""

    __slots__ = ("bits",)

    def __init__(self, bits):
        self.bits = bits & 0xFFFFFFFFFFFFFFFF

    @property
    def value(self):
        return self.bits - (1 << 64) if self.bits >= 1 << 63 else self.bits

    def __add__(self, other):
        return I64(self.bits + _i64(other).bits)

    def __sub__(self, other):
        return I64(self.bits - _i64(other).bits)

    def __mul__(self, other):
        return I64(self.bits * _i64(other).bits)

    def __and__(self, other):
        return I64(self.bits & _i64(other).bits)

    def __or__(self, other):
        return I64(self.bits | _i64(other).bits)

    def __xor__(self, other):
        return I64(self.bits ^ _i64(other).bits)

    def __lshift__(self, other):
        return I64(self.bits << _count64(other))

    def __rshift__(self, other):
        return I64(self.value >> _count64(other))

    def __lt__(self, other):
        return self.value < _i64(other).value

    def __eq__(self, other):
        return self.bits == _i64(other).bits

    __hash__ = None


def _i64(x):
    if type(x) is not I64:
        raise TypeError(f"an I64 with a {type(x).__name__}")
    return x


def _count64(shift):
    count = _i64(shift).bits
    if not 0 <= count < 64:
        raise ValueError(f"a shift of an I64 by {count}")
    return count


def i64(n):
    if not isinstance(n, int) or not -(1 << 63) <= n < 1 << 64:
        raise ValueError(f"i64 of {n!r}")
    return I64(int(n))


def i64_int(x):
    n = _i64(x).value
    if not -(1 << 30) <= n < 1 << 30:
        raise ValueError(f"i64_int of {n}")
    return n


def hash_of(x):
    return I64(hash(x))


def i64_shr_u(x, k):
    return I64(_i64(x).bits >> _count64(k))


def i64_lt_u(x, y):
    return _i64(x).bits < _i64(y).bits


def i64_div_s(x, y):
    """Python raises for a divisor of 0, where the compiled code traps, as it does for a quotient of
    2^63."""
    n, d = _i64(x).value, _i64(y).value
    quotient = abs(n) // abs(d)
    if (n < 0) != (d < 0):
        quotient = -quotient
    assert quotient < 1 << 63, (n, d)
    return I64(quotient)


def i64_div_u(x, y):
    return I64(_i64(x).bits // _i64(y).bits)


def i64_rem_s(x, y):
    n, d = _i64(x).value, _i64(y).value
    rest = abs(n) % abs(d)
    return I64(-rest if n < 0 else rest)


def i64_rem_u(x, y):
    return I64(_i64(x).bits % _i64(y).bits)


def i64_clz(x):
    return I64(64 - _i64(x).bits.bit_length())


def i64_i32(x):
    return I32(_wrap(_i64(x).bits))


def u32_i64(x):
    return I64(_i32(x).value & 0xFFFFFFFF)


def i64_float(x):
    return float(_i64(x).value)


def u64_float(x):
    return float(_i64(x).bits)


def float_i64(x):
    assert -(2.0**63) <= x < 2.0**63, x
    return I64(int(x))


def nearest(x):
    return float(round(x)) if math.isfinite(x) else x


def mul_mod(a, b, m):
    return type(a)(int(a) * int(b) % int(m))


def kind_of(x):
    """A `BigInt` is an `int` in the compiled program."""
    if type(x).__name__ == "BigInt":
        return 2
    for kind, of in enumerate([bool, int, float, str], 1):
        if isinstance(x, of):
            return kind
    return 0


def is_int_member(x):
    return isinstance(x, enum.IntEnum | enum.IntFlag)


def as_bool(x):
    assert type(x) is bool
    return x


def as_int(x):
    assert isinstance(x, int)
    return x


def as_float(x):
    assert type(x) is float
    return x


class StrBuilder:
    """A builder checks that each code point is written before `builder_done`."""

    def __init__(self, length):
        self.points = [None] * length

    def __setitem__(self, index, code_point):
        assert 0 <= index < len(self.points), index
        self.points[index] = code_point


def builder_new(length):
    return StrBuilder(length)


def builder_done(builder):
    return "".join(map(chr, builder.points))


class Array[T]:
    __slots__ = ("items",)

    def __init__(self, length):
        self.items = [None] * length


def array_new(length):
    assert length >= 0
    return Array(length)


def array_len(a):
    return len(a.items)


class OutOfSteps(Exception):
    """What `array_get` raises after `steps` reads, which bounds the work of a test."""


# The reads that `array_get` allows before it raises `OutOfSteps`, or `None` without a bound.
steps: int | None = None


def array_get(a, index):
    global steps
    if steps is not None:
        steps -= 1
        if steps < 0:
            raise OutOfSteps
    assert 0 <= index < len(a.items), index
    item = a.items[index]
    assert item is not None, index
    return item


def array_set(a, index, x):
    assert 0 <= index < len(a.items), index
    a.items[index] = x


def array_copy(dst, at, src, start, count):
    assert 0 <= at and at + count <= len(dst.items)
    assert 0 <= start and start + count <= len(src.items)
    dst.items[at : at + count] = src.items[start : start + count]


def exact(x, other):
    return other if type(other) is type(x) else None


def same(a, b):
    return a is b


def lower_at(code_point, index):
    s = chr(code_point).lower()
    return ord(s[index]) if index < len(s) else -1


def upper_at(code_point, index):
    s = chr(code_point).upper()
    return ord(s[index]) if index < len(s) else -1


def code_point(s, index):
    assert 0 <= index < len(s), index
    return ord(s[index])


def is_alpha(c):
    return chr(c).isalpha()


def is_decimal(c):
    return chr(c).isdecimal()


def is_digit(c):
    return chr(c).isdigit()


def is_numeric(c):
    return chr(c).isnumeric()


def decimal_value(c):
    return unicodedata.decimal(chr(c), -1)


# The other intrinsics that `str.py`, `int.py` and `float.py` import, which the tests do not call.
parse_float = None
fold_at = is_case_ignorable = is_cased = None
is_lowercase = is_printable = is_uppercase = is_xid_continue = is_xid_start = None
member_repr = plain = title_at = None


def type_name(x):
    return type(x).__name__
