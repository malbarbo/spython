"""The intrinsics that the regular expressions of the prelude call, for CPython. An `I32` is an
`int` of 32 bits with the arithmetic of WASM, and a value or a call that the compiled code does
not allow stops the test."""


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


# The other intrinsics that `str.py` and `int.py` import, which the regular expressions do not call.
Number = decimal_value = kind_of = mul_mod = natural_power = None
StrBuilder = builder_done = builder_new = fold_at = is_case_ignorable = is_cased = None
is_lowercase = is_printable = is_uppercase = is_xid_continue = is_xid_start = None
member_repr = plain = title_at = None
