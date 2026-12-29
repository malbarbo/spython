"""The class of `range`, which follows `rangeobject.c` of CPython 3.13, and its iterator. A `for`
over a call of `range` takes an object of the class only for a bound outside 31 bits."""

from __spython_prelude__.big import (
    BigInt,
    Integer,
    add,
    compare,
    floor_divide,
    left_shift,
    modulo,
    multiply,
    plain_int,
    subtract,
)
from __spython_prelude__.int import is_bool, is_int
from __spython_prelude__.intrinsics import (
    I64,
    as_bool,
    as_int,
    exact,
    hash_of,
    is_int_member,
)
from __spython_prelude__.iterators import Iter
from __spython_prelude__.tuple import hash_add, hash_end, hash_start


class Range:
    start: Integer
    stop: Integer
    step: Integer
    length: Integer

    def __init__(self, start: Integer, stop: Integer, step: Integer) -> None:
        self.start = plain_int(start)
        self.stop = plain_int(stop)
        self.step = plain_int(step)
        if same_int(self.step, 0):
            raise ValueError("range() arg 3 must not be zero")
        self.length = range_length(self.start, self.stop, self.step)

    def __len__(self) -> Integer:
        check_length(self.length)
        return self.length

    def __bool__(self) -> bool:
        return not same_int(self.length, 0)

    def __getitem__(self, i: Integer) -> Integer:
        i = plain_int(i)
        if below(i, 0):
            i = plus(i, self.length)
        if below(i, 0) or not below(i, self.length):
            raise IndexError("range object index out of range")
        return item_at(self.start, i, self.step)

    def __contains__(self, x: object) -> bool:
        """CPython looks for an `int` or a `bool` by its value, and for a value of another type,
        which a `Sequence` gives, by the comparison with each item."""
        if is_integer(x):
            return self.holds(integer_of(x))
        return not below(self.find_object(x), 0)

    def holds(self, x: Integer) -> bool:
        """Returns `True` if `x` is an item, `False` otherwise."""
        if below(0, self.step):
            if below(x, self.start) or not below(x, self.stop):
                return False
        elif below(self.start, x) or not below(self.stop, x):
            return False
        return same_int(rest(minus(x, self.start), self.step), 0)

    def index(self, x: object) -> Integer:
        """The messages of CPython tell apart a `bool` and a member of an `IntEnum`."""
        if not is_integer(x):
            i = self.find_object(x)
            if below(i, 0):
                raise ValueError("sequence.index(x): x not in sequence")
            return i
        n = integer_of(x)
        if self.holds(n):
            return quotient(minus(n, self.start), self.step)
        if is_int_member(x):
            raise ValueError("sequence.index(x): x not in sequence")
        text = str(n)
        if is_bool(x):
            text = str(as_bool(x))
        raise ValueError(text + " is not in range")

    def count(self, x: object) -> int:
        if is_integer(x):
            return 1 if self.holds(integer_of(x)) else 0
        n = 0
        it = self.iter()
        found, y = it.next()
        while found:
            item: object = y
            if item == x:
                n += 1
            found, y = it.next()
        return n

    def find_object(self, x: object) -> Integer:
        """The index of the first item equal to `x`, a value that is not an `int`, or -1."""
        i: Integer = 0
        it = self.iter()
        found, y = it.next()
        while found:
            item: object = y
            if item == x:
                return i
            i = plus(i, 1)
            found, y = it.next()
        return -1

    def __eq__(self, other: object) -> bool:
        """Returns `True` if `other` is a `range` with the same items, `False` otherwise, as
        `range_equals` gives."""
        o = exact(self, other)
        if o is None:
            return False
        if not same_int(self.length, o.length):
            return False
        if same_int(self.length, 0):
            return True
        if not same_int(self.start, o.start):
            return False
        return same_int(self.length, 1) or same_int(self.step, o.step)

    def hash(self) -> I64:
        """The `hash` of the tuple of the length, the first item and the step, with `None` for
        the ones that the length leaves out, as `range_hash` gives it."""
        h = hash_add(hash_start(), hash_of(self.length))
        if same_int(self.length, 0):
            h = hash_add(h, hash_of(None))
            h = hash_add(h, hash_of(None))
        else:
            h = hash_add(h, hash_of(self.start))
            if same_int(self.length, 1):
                h = hash_add(h, hash_of(None))
            else:
                h = hash_add(h, hash_of(self.step))
        return hash_end(h, 3)

    def __repr__(self) -> str:
        text = "range(" + str(self.start) + ", " + str(self.stop)
        if same_int(self.step, 1):
            return text + ")"
        return text + ", " + str(self.step) + ")"

    def iter(self) -> RangeIter:
        return RangeIter(self, False)

    def reversed(self) -> RangeIter:
        return RangeIter(self, True)


class RangeIter(Iter[Integer]):
    """The iterator of a `range`, which goes from the last item to the first one when `back` is
    `True`, as `rangeiter_next` and `longrangeiter_next` of CPython 3.13."""

    items: Range
    back: bool
    next_item: Integer
    step: Integer
    left: Integer

    def __init__(self, items: Range, back: bool) -> None:
        self.items = items
        self.back = back
        self.next_item = items.start
        self.step = items.step
        self.left = items.length
        if back:
            self.next_item = item_at(items.start, minus(items.length, 1), items.step)
            self.step = minus(0, items.step)

    def type_name(self) -> str:
        if fits_in_long(self.items, self.back):
            return "range_iterator"
        return "longrange_iterator"

    def check_length(self) -> None:
        check_length(self.left)

    def next(self) -> tuple[bool, Integer]:
        x = self.next_item
        if same_int(self.left, 0):
            return False, x
        self.left = minus(self.left, 1)
        self.next_item = plus(x, self.step)
        return True, x


def large_range(start: Integer, stop: Integer, step: Integer) -> RangeIter | None:
    """The iterator of a `for` over `range(start, stop, step)` when one of the three does not fit
    in 31 bits, and `None` when the loop may count in an `i32`."""
    if (
        isinstance(start, BigInt)
        or isinstance(stop, BigInt)
        or isinstance(step, BigInt)
    ):
        return Range(start, stop, step).iter()
    if as_int(step) == 0:
        raise ValueError("range() arg 3 must not be zero")
    return None


def range_length(start: Integer, stop: Integer, step: Integer) -> Integer:
    """The number of items of a `range`, as `compute_range_length` gives it."""
    if below(0, step):
        if not below(start, stop):
            return 0
        return plus(quotient(minus(minus(stop, 1), start), step), 1)
    if not below(stop, start):
        return 0
    return plus(quotient(minus(plus(stop, 1), start), step), 1)


def check_length(length: Integer) -> None:
    """Raises the error of a `range` of `length` items where CPython takes a C `ssize_t`."""
    if not is_long(length):
        raise OverflowError("Python int too large to convert to C ssize_t")


def fits_in_long(r: Range, back: bool) -> bool:
    """Returns `True` if CPython iterates over `r`, from the end when `back` is `True`, in a C
    `long`, `False` otherwise, as `range_iter` and `range_reverse` tell."""
    if not (is_long(r.start) and is_long(r.stop) and is_long(r.step)):
        return False
    if not is_long(r.length):
        return False
    if back:
        return is_long(minus(0, r.step)) and is_long(minus(r.start, r.step))
    if same_int(r.length, 0):
        return True
    # The item after the last one is at most this far.
    end = plus(r.stop, r.step)
    if below(0, r.step):
        return is_long(minus(end, 1))
    return is_long(plus(end, 1))


def is_long(x: Integer) -> bool:
    """Returns `True` if `x` fits in 64 bits with the sign, `False` otherwise."""
    limit = left_shift(1, 63)
    return below(x, limit) and not below(x, minus(0, limit))


def item_at(start: Integer, i: Integer, step: Integer) -> Integer:
    return plus(start, times(i, step))


def slice_of(r: Range, start: Integer | None, stop: Integer | None) -> Range:
    """`r[start:stop]`."""
    return slice_step(r, start, stop, None)


def slice_step(
    r: Range, start: Integer | None, stop: Integer | None, step: Integer | None
) -> Range:
    """The `range` of the items of `r` in a slice, as `compute_slice` gives it."""
    k = step_of(step)
    n = r.length
    if below(k, 0):
        last = minus(n, 1)
        first = slice_bound(start, n, -1, last, last)
        end = slice_bound(stop, n, -1, last, -1)
    else:
        first = slice_bound(start, n, 0, n, 0)
        end = slice_bound(stop, n, 0, n, n)
    return Range(
        item_at(r.start, first, r.step),
        item_at(r.start, end, r.step),
        times(r.step, k),
    )


def step_of(step: Integer | None) -> Integer:
    """The step of a slice, 1 when it is missing."""
    if step is None:
        return 1
    k = plain_int(step)
    if same_int(k, 0):
        raise ValueError("slice step cannot be zero")
    return k


def slice_bound(
    bound: Integer | None, n: Integer, least: Integer, most: Integer, missing: Integer
) -> Integer:
    """A bound of a slice of `n` items, from `least` to `most`, and `missing` for `None`."""
    if bound is None:
        return missing
    i = plain_int(bound)
    if below(i, 0):
        i = plus(i, n)
        if below(i, 0):
            return least
    elif not below(i, n):
        return most
    return i


def is_integer(x: object) -> bool:
    """Returns `True` if `x` is an `int` of any size, a `bool` too, `False` otherwise."""
    return is_int(x) or isinstance(x, BigInt)


def integer_of(x: object) -> Integer:
    """The value of `x`, a `bool` or an `int` of any size, as `is_integer` finds."""
    if isinstance(x, BigInt):
        return x
    if is_bool(x):
        return 1 if as_bool(x) else 0
    return as_int(x)


# The operators on two `int`s of any size, each with the test of the ones that need no `BigInt`.


def is_half(x: int) -> bool:
    """Returns `True` if the sum of `x` and of another such `int` fits in 31 bits, `False`
    otherwise."""
    return -536870912 <= x < 536870912


def plus(a: Integer, b: Integer) -> Integer:
    if isinstance(a, int) and isinstance(b, int) and is_half(a) and is_half(b):
        return a + b
    return add(a, b)


def minus(a: Integer, b: Integer) -> Integer:
    if isinstance(a, int) and isinstance(b, int) and is_half(a) and is_half(b):
        return a - b
    return subtract(a, b)


def times(a: Integer, b: Integer) -> Integer:
    if isinstance(a, int) and isinstance(b, int):
        if b == 1:
            return a
        if -32768 < a < 32768 and -32768 < b < 32768:
            return a * b
    return multiply(a, b)


def quotient(a: Integer, b: Integer) -> Integer:
    if isinstance(a, int) and isinstance(b, int) and is_half(a):
        return a // b
    return floor_divide(a, b)


def rest(a: Integer, b: Integer) -> Integer:
    if isinstance(a, int) and isinstance(b, int):
        return a % b
    return modulo(a, b)


def below(a: Integer, b: Integer) -> bool:
    if isinstance(a, int) and isinstance(b, int):
        return a < b
    return compare(a, b) < 0


def same_int(a: Integer, b: Integer) -> bool:
    if isinstance(a, int) and isinstance(b, int):
        return a == b
    return compare(a, b) == 0
