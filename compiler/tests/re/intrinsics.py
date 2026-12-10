"""The intrinsics that the regular expressions of the prelude call, for CPython. An `I32` is an
`int` of 32 bits with the arithmetic of WASM, and a value or a call that the compiled code does
not allow stops the test."""


class Stopped(Exception):
    """What `stop` raises, the place where the compiled program stops with a limit."""


def stop(text):
    raise Stopped(text)


def _wrap(n):
    n &= 0xFFFFFFFF
    return n - (1 << 32) if n >= 1 << 31 else n


class I32:
    __slots__ = ("value",)

    def __init__(self, value):
        assert -(1 << 31) <= value < 1 << 31, value
        self.value = value

    def __or__(self, other):
        return I32(self.value | _i32(other).value)

    def __lshift__(self, other):
        count = _i32(other).value
        if not 0 <= count < 32:
            raise ValueError(f"a shift of an I32 by {count}")
        return I32(_wrap(self.value << count))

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


def i32(n):
    """A literal of the prelude goes from -2^31 to 2^32 - 1, and any other `int` has 31 bits."""
    if type(n) is not int or not -(1 << 31) <= n < 1 << 32:
        raise ValueError(f"i32 of {n!r}")
    return I32(_wrap(n))


class Array[T]:
    __slots__ = ("items",)

    def __init__(self, length):
        self.items = [None] * length


def array_new(length):
    assert length >= 0
    return Array(length)


def array_len(a):
    return len(a.items)


def array_get(a, index):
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
