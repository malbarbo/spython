"""The class of `range`, which follows `rangeobject.c` of CPython 3.13, and its iterator. A `for`
over a call of `range` takes no object of the class."""

from __spython_prelude__.intrinsics import (
    I64,
    as_bool,
    as_int,
    exact,
    hash_of,
    is_int_member,
    kind_of,
)
from __spython_prelude__.iterators import Iter
from __spython_prelude__.slices import step_bound, step_of, step_start
from __spython_prelude__.tuple import hash_add, hash_end, hash_start


class Range:
    start: int
    stop: int
    step: int
    length: int

    def __init__(self, start: int, stop: int, step: int) -> None:
        if step == 0:
            raise ValueError("range() arg 3 must not be zero")
        self.start = start
        self.stop = stop
        self.step = step
        self.length = range_length(start, stop, step)

    def __len__(self) -> int:
        return self.length

    def __getitem__(self, i: int) -> int:
        if i < 0:
            i += self.length
        if i < 0 or i >= self.length:
            raise IndexError("range object index out of range")
        return item_at(self.start, i, self.step)

    def __contains__(self, x: int) -> bool:
        if self.step > 0:
            if not (self.start <= x < self.stop):
                return False
        elif not (self.stop < x <= self.start):
            return False
        return x % self.step == self.start % self.step

    def index(self, x: object) -> int:
        """`index` of an `int`, a `bool` or a member of an `IntEnum`, which the messages of CPython
        tell apart."""
        n = int_of(x)
        if n in self:
            return n // self.step - self.start // self.step
        if is_int_member(x):
            raise ValueError("sequence.index(x): x not in sequence")
        text = str(n)
        if kind_of(x) == 1:
            text = str(as_bool(x))
        raise ValueError(text + " is not in range")

    def count(self, x: int) -> int:
        if x in self:
            return 1
        return 0

    def contains_object(self, x: object) -> bool:
        """`x in self`, for an `x` that may not be an `int`, which a `Sequence` gives. CPython
        looks for an `int` or a `bool` by its value, and for a value of another type by the
        comparison with each item."""
        k = kind_of(x)
        if k == 1 or k == 2:
            return int_of(x) in self
        return self.find_object(x) >= 0

    def index_object(self, x: object) -> int:
        """`index`, for an `x` that may not be an `int`, which a `Sequence` gives."""
        k = kind_of(x)
        if k == 1 or k == 2:
            return self.index(x)
        i = self.find_object(x)
        if i < 0:
            raise ValueError("sequence.index(x): x not in sequence")
        return i

    def count_object(self, x: object) -> int:
        """`count`, for an `x` that may not be an `int`, which a `Sequence` gives."""
        k = kind_of(x)
        if k == 1 or k == 2:
            return self.count(int_of(x))
        n = 0
        i = 0
        while i < self.length:
            y: object = item_at(self.start, i, self.step)
            if y == x:
                n += 1
            i += 1
        return n

    def find_object(self, x: object) -> int:
        """The index of the first item equal to `x`, a value that is not an `int`, or -1."""
        i = 0
        while i < self.length:
            y: object = item_at(self.start, i, self.step)
            if y == x:
                return i
            i += 1
        return -1

    def __eq__(self, other: object) -> bool:
        """Returns `True` if `other` is a `range` with the same items, `False` otherwise, as
        `range_equals` gives."""
        o = exact(self, other)
        if o is None:
            return False
        if self.length != o.length:
            return False
        if self.length == 0:
            return True
        if self.start != o.start:
            return False
        return self.length == 1 or self.step == o.step

    def hash(self) -> I64:
        """The `hash` of the tuple of the length, the first item and the step, with `None` for
        the ones that the length leaves out, as `range_hash` gives it."""
        h = hash_add(hash_start(), hash_of(self.length))
        if self.length == 0:
            h = hash_add(h, hash_of(None))
            h = hash_add(h, hash_of(None))
        else:
            h = hash_add(h, hash_of(self.start))
            if self.length == 1:
                h = hash_add(h, hash_of(None))
            else:
                h = hash_add(h, hash_of(self.step))
        return hash_end(h, 3)

    def __repr__(self) -> str:
        if self.step == 1:
            return "range(" + str(self.start) + ", " + str(self.stop) + ")"
        return (
            "range("
            + str(self.start)
            + ", "
            + str(self.stop)
            + ", "
            + str(self.step)
            + ")"
        )

    def iter(self) -> RangeIter:
        return RangeIter(self.start, self.step, self.length)

    def reversed(self) -> RangeRevIter:
        # The last item of an empty range may not fit in an int.
        if self.length == 0:
            return RangeRevIter(self.start, self.step, 0)
        last = item_at(self.start, self.length - 1, self.step)
        return RangeRevIter(last, self.step, self.length)


class RangeIter(Iter[int]):
    """The iterator of a `range`, which follows `rangeiter_next` of CPython 3.13."""

    next_item: int
    step: int
    left: int

    def __init__(self, start: int, step: int, length: int) -> None:
        self.next_item = start
        self.step = step
        self.left = length

    def type_name(self) -> str:
        return "range_iterator"

    def next(self) -> tuple[bool, int]:
        if self.left <= 0:
            return False, 0
        x = self.next_item
        self.left -= 1
        # The item after the last one may not fit in an `int`.
        if self.left > 0:
            self.next_item = x + self.step
        return True, x


class RangeRevIter(Iter[int]):
    """The iterator of `reversed` of a `range`, which goes from the last item back by the step."""

    next_item: int
    step: int
    left: int

    def __init__(self, last: int, step: int, length: int) -> None:
        self.next_item = last
        self.step = step
        self.left = length

    def type_name(self) -> str:
        return "range_iterator"

    def next(self) -> tuple[bool, int]:
        if self.left <= 0:
            return False, 0
        x = self.next_item
        self.left -= 1
        # The item before the first one may not fit in an `int`.
        if self.left > 0:
            self.next_item = x - self.step
        return True, x


def range_length(start: int, stop: int, step: int) -> int:
    """The number of items of a `range`, as `compute_range_length` gives it. The quotients of
    the bounds by the step keep each value in an `int` when the length fits."""
    if step > 0:
        if start >= stop:
            return 0
        last = stop - 1
    else:
        if start <= stop:
            return 0
        last = stop + 1
    rest = (last % step - start % step) // step
    return last // step - start // step + rest + 1


def item_at(start: int, i: int, step: int) -> int:
    """`start + i * step`, without the product, which may not fit in an `int` when the sum
    does. Past the first item on the other side of 0, the sum starts from `start % step`."""
    if (start < 0) == (step < 0):
        return start + i * step
    q = start // step
    if i + q < 0:
        return start + i * step
    return start % step + (i + q) * step


def slice_of(r: Range, start: int | None, stop: int | None) -> Range:
    """`r[start:stop]`."""
    return slice_step(r, start, stop, None)


def slice_step(
    r: Range, start: int | None, stop: int | None, step: int | None
) -> Range:
    """The `range` of the items of `r` in a slice, as `compute_slice` gives it."""
    k = step_of(step)
    first = step_start(start, r.length, k)
    if k < 0:
        last = step_bound(stop, r.length, True, -1)
    else:
        last = step_bound(stop, r.length, False, r.length)
    return Range(
        item_at(r.start, first, r.step), item_at(r.start, last, r.step), r.step * k
    )


def int_of(x: object) -> int:
    """The value of `x`, a `bool` or an `int`, which `kind_of` found."""
    if kind_of(x) == 1:
        return 1 if as_bool(x) else 0
    return as_int(x)
