"""The class of a tuple of variable length, whose copy for the type of the items is the class of
a `tuple[T, ...]` of the program, and the functions that the compiler calls for the operators of
such a tuple. A tuple of a fixed length is a class that the compiler makes."""

from __spython_prelude__.arrays import resized
from __spython_prelude__.intrinsics import (
    I64,
    Array,
    Comparable,
    array_copy,
    array_get,
    array_len,
    array_new,
    array_set,
    during_repr,
    exact,
    hash_of,
    i64,
    i64_rotl,
    in_repr,
    same,
    unset,
)
from __spython_prelude__.iterators import Iter, has_next
from __spython_prelude__.list import List, items_of, repeat_count, repeat_items
from __spython_prelude__.slices import (
    slice_end,
    slice_start,
    step_count,
    step_of,
    step_start,
)


class Tuple[T]:
    # The items, from the first one, with no room for more. A conversion of a tuple makes one
    # from its items and reads `items` by name, so the compiler has to change with this name.
    items: Array[T]

    def __init__(self, items: Array[T]) -> None:
        self.items = items

    def __len__(self) -> int:
        return array_len(self.items)

    def iter(self) -> TupleIter[T]:
        return TupleIter(self)

    def reversed(self) -> TupleRevIter[T]:
        return TupleRevIter(self)

    def __getitem__(self, index: int) -> T:
        n = array_len(self.items)
        i = index + n if index < 0 else index
        if i < 0 or i >= n:
            raise IndexError("tuple index out of range")
        return array_get(self.items, i)

    def __contains__(self, x: T) -> bool:
        """Returns `True` if an item is equal to `x`, `False` otherwise. The comparison has the
        item on the left. An item that is `x` itself is equal to it without the comparison."""
        return find_item(self, x, 0, array_len(self.items)) >= 0

    def __add__(self, other: Tuple[T]) -> Tuple[T]:
        """A new tuple with the items of `self` and then the items of `other`."""
        n = array_len(self.items)
        m = array_len(other.items)
        items: Array[T] = array_new(n + m)
        array_copy(items, 0, self.items, 0, n)
        array_copy(items, n, other.items, 0, m)
        return Tuple(items)

    def __mul__(self, n: int) -> Tuple[T]:
        return repeated(self, n)

    def __rmul__(self, n: int) -> Tuple[T]:
        return repeated(self, n)

    def __eq__(self, other: object) -> bool:
        """Returns `True` if `other` is a tuple with equal items, `False` otherwise. A tuple of
        another type gives its items as values of any type, as in `tuplerichcompare`."""
        o = exact(self, other)
        if o is not None:
            return differs_at(self, o) == array_len(self.items) == array_len(o.items)
        if not isinstance(other, Tuple):
            return False
        n = array_len(self.items)
        m = other.__len__()
        i = 0
        while i < n and i < m:
            x = array_get(self.items, i)
            y = other.object_at(i)
            if not (same(x, y) or x == y):
                return False
            i += 1
        return n == m

    def object_at(self, i: int) -> object:
        """The item at `i`, for the `==` of a tuple of another type."""
        return array_get(self.items, i)

    def hash(self) -> I64:
        """The `hash` of the tuple, from the `hash` of each item, as `tuplehash` gives it."""
        n = array_len(self.items)
        h = hash_start()
        for i in range(n):
            h = hash_add(h, hash_of(array_get(self.items, i)))
        return hash_end(h, n)

    def __repr__(self) -> str:
        """The `repr` of the tuple, which is also its `str`. A tuple with items inside its own
        `repr` is `(...)`, as in CPython."""
        if array_len(self.items) == 0:
            return "()"
        if in_repr(self):
            return "(...)"
        return during_repr(self, items_repr(self))

    def index(self, x: T, start: int | None = None, stop: int | None = None) -> int:
        """The index of the first item equal to `x`, between `start` and `stop`, which go from the
        end when they are negative."""
        n = array_len(self.items)
        i = find_item(self, x, slice_start(start, n), slice_end(stop, n))
        if i < 0:
            raise ValueError("tuple.index(x): x not in tuple")
        return i

    def count(self, x: T) -> int:
        n = 0
        i = 0
        while i < array_len(self.items):
            y = array_get(self.items, i)
            if same(y, x) or y == x:
                n += 1
            i += 1
        return n

    def contains_object(self, x: object) -> bool:
        """`x in self`, for an `x` outside the type of the items, which a `Sequence` gives."""
        return find_object(self, x, 0, array_len(self.items)) >= 0

    def index_object(self, x: object, start: int | None, stop: int | None) -> int:
        """`index`, for an `x` outside the type of the items, which a `Sequence` gives."""
        n = array_len(self.items)
        i = find_object(self, x, slice_start(start, n), slice_end(stop, n))
        if i < 0:
            raise ValueError("tuple.index(x): x not in tuple")
        return i

    def count_object(self, x: object) -> int:
        """`count`, for an `x` outside the type of the items, which a `Sequence` gives."""
        n = 0
        i = 0
        while i < array_len(self.items):
            y: object = array_get(self.items, i)
            if same(y, x) or y == x:
                n += 1
            i += 1
        return n


def tuple_of[T](it: Iter[T]) -> Tuple[T]:
    """`tuple(x)` of an iterable `x` that is no tuple or list, with the items that `it` gives."""
    return list_tuple(items_of(it))


def list_tuple[T](xs: List[T]) -> Tuple[T]:
    """`tuple(xs)` of a list `xs`."""
    return Tuple(resized(xs.items, xs.length))


def items_repr[T](xs: Tuple[T]) -> str:
    """The `repr` of `xs`, a tuple with items."""
    n = array_len(xs.items)
    parts: list[str] = []
    for i in range(n):
        parts.append(repr(array_get(xs.items, i)))
    end = ",)" if n == 1 else ")"
    return "(" + ", ".join(parts) + end


def find_item[T](xs: Tuple[T], x: T, start: int, last: int) -> int:
    """The index of the first item of `xs` equal to `x`, from `start` up to `last`, or -1. The
    comparison has the item on the left."""
    i = start
    while i < last and i < array_len(xs.items):
        y = array_get(xs.items, i)
        if same(y, x) or y == x:
            return i
        i += 1
    return -1


def find_object[T](xs: Tuple[T], x: object, start: int, last: int) -> int:
    """`find_item`, for an `x` of any type."""
    i = start
    while i < last and i < array_len(xs.items):
        y: object = array_get(xs.items, i)
        if same(y, x) or y == x:
            return i
        i += 1
    return -1


def slice_of[T](xs: Tuple[T], start: int | None, stop: int | None) -> Tuple[T]:
    """`xs[start:stop]`, a new tuple with the items of `xs` from `start` up to `stop`."""
    n = array_len(xs.items)
    first = slice_start(start, n)
    last = slice_end(stop, n)
    count = last - first if first < last else 0
    items: Array[T] = array_new(count)
    if count > 0:
        array_copy(items, 0, xs.items, first, count)
    return Tuple(items)


def slice_step[T](
    xs: Tuple[T], start: int | None, stop: int | None, step: int | None
) -> Tuple[T]:
    """`xs[start:stop:step]`, with the bounds that CPython adjusts to the step."""
    n = array_len(xs.items)
    k = step_of(step)
    first = step_start(start, n, k)
    count = step_count(first, stop, n, k)
    items: Array[T] = array_new(count)
    for i in range(count):
        array_set(items, i, array_get(xs.items, first + i * k))
    return Tuple(items)


def repeated[T](xs: Tuple[T], n: int) -> Tuple[T]:
    """`xs * n`, a new tuple with the items of `xs` `n` times, and no item when `n` is not
    positive. A length that does not fit in an int raises `MemoryError`."""
    m = array_len(xs.items)
    count = repeat_count(m, n)
    items: Array[T] = array_new(count)
    if count > 0:
        array_copy(items, 0, xs.items, 0, m)
        repeat_items(items, m, count)
    return Tuple(items)


def differs_at[T](xs: Tuple[T], ys: Tuple[T]) -> int:
    """The first index whose items differ, with the item of `xs` on the left, or the length of
    the shorter tuple. Two items that are the same object are equal without the comparison, as
    in `tuplerichcompare`."""
    n = min(array_len(xs.items), array_len(ys.items))
    i = 0
    while i < n:
        x = array_get(xs.items, i)
        y = array_get(ys.items, i)
        if not (same(x, y) or x == y):
            break
        i += 1
    return i


# The order of two tuples is the order of the first items that differ, and the order of the
# lengths when one tuple starts with the other, as in `tuplerichcompare`.


def lt[T: Comparable](xs: Tuple[T], ys: Tuple[T]) -> bool:
    i = differs_at(xs, ys)
    if i >= array_len(xs.items) or i >= array_len(ys.items):
        return array_len(xs.items) < array_len(ys.items)
    return array_get(xs.items, i) < array_get(ys.items, i)


def le[T: Comparable](xs: Tuple[T], ys: Tuple[T]) -> bool:
    i = differs_at(xs, ys)
    if i >= array_len(xs.items) or i >= array_len(ys.items):
        return array_len(xs.items) <= array_len(ys.items)
    return array_get(xs.items, i) <= array_get(ys.items, i)


def gt[T: Comparable](xs: Tuple[T], ys: Tuple[T]) -> bool:
    i = differs_at(xs, ys)
    if i >= array_len(xs.items) or i >= array_len(ys.items):
        return array_len(xs.items) > array_len(ys.items)
    return array_get(xs.items, i) > array_get(ys.items, i)


def ge[T: Comparable](xs: Tuple[T], ys: Tuple[T]) -> bool:
    i = differs_at(xs, ys)
    if i >= array_len(xs.items) or i >= array_len(ys.items):
        return array_len(xs.items) >= array_len(ys.items)
    return array_get(xs.items, i) >= array_get(ys.items, i)


# The `hash` of a tuple is an xxHash of the `hash` of each item, as `tuplehash` of CPython 3.13
# gives it. The `hash` of the fields of an object and the `hash` of a `range` use these functions.


def hash_start() -> I64:
    """The `hash` of a tuple before its first item."""
    return i64(2870177450012600261)


def hash_add(h: I64, item: I64) -> I64:
    """The `hash` of a tuple up to an item whose `hash` is `item`, from `h`, the `hash` of the
    tuple before the item."""
    h += item * i64(14029467366897019727)
    return i64_rotl(h, i64(31)) * i64(11400714785074694791)


def hash_end(h: I64, length: int) -> I64:
    """The `hash` of a tuple of `length` items, from `h`, the `hash` of the tuple up to its last
    item. CPython keeps -1 for an error, and takes it to 1546275796."""
    h += i64(length) ^ i64(2870177450013471926)
    if h == i64(-1):
        return i64(1546275796)
    return h


# An unpacking checks the count of the items of a tuple, a list or a `str` with these functions,
# whose messages are those of CPython 3.13.


def check_unpack(n: int, expected: int) -> None:
    """Raises `ValueError` when `n`, the count of the items of an unpacking without `*`, is not
    `expected`, the count of its targets."""
    if n > expected:
        raise ValueError("too many values to unpack (expected " + str(expected) + ")")
    if n < expected:
        raise ValueError(
            "not enough values to unpack (expected "
            + str(expected)
            + ", got "
            + str(n)
            + ")"
        )


def check_unpack_star(n: int, expected: int) -> None:
    """Raises `ValueError` when `n`, the count of the items of an unpacking with `*`, is less
    than `expected`, the count of its other targets."""
    if n < expected:
        raise ValueError(
            "not enough values to unpack (expected at least "
            + str(expected)
            + ", got "
            + str(n)
            + ")"
        )


def unpack_items[T](it: Iter[T], before: int, after: int, star: bool) -> list[T]:
    """The items of `it` for an unpacking with `before` targets and no `*` target, or with
    `before` targets, a `*` target and `after` targets when `star`, as `unpack_iterable` of
    CPython 3.13 takes them. Without `*`, it takes one more item to check the count, and with
    `*`, it takes every item."""
    items: list[T] = []
    while len(items) < before:
        found, x = it.next()
        if not found:
            if star:
                check_unpack_star(len(items), before + after)
            check_unpack(len(items), before)
        items.append(x)
    if not star:
        if has_next(it):
            check_unpack(before + 1, before)
        return items
    found, x = it.next()
    while found:
        items.append(x)
        found, x = it.next()
    check_unpack_star(len(items), before + after)
    return items


def rest_of[T](xs: Tuple[T], start: int, stop: int) -> list[T]:
    """The items of `xs` from `start` up to `stop`, in a new list, for the `*` of an unpacking."""
    ys: list[T] = []
    for i in range(start, stop):
        ys.append(array_get(xs.items, i))
    return ys


class TupleIter[T](Iter[T]):
    """The iterator of a `tuple`."""

    items: Array[T]
    i: int

    def __init__(self, xs: Tuple[T]) -> None:
        self.items = xs.items
        self.i = 0

    def type_name(self) -> str:
        return "tuple_iterator"

    def next(self) -> tuple[bool, T]:
        i = self.i
        if i >= array_len(self.items):
            return False, unset()
        self.i = i + 1
        return True, array_get(self.items, i)


class TupleRevIter[T](Iter[T]):
    """The iterator of `reversed` over a `tuple`."""

    items: Array[T]
    i: int

    def __init__(self, xs: Tuple[T]) -> None:
        self.items = xs.items
        self.i = array_len(xs.items) - 1

    def type_name(self) -> str:
        return "reversed"

    def next(self) -> tuple[bool, T]:
        i = self.i
        if i < 0:
            return False, unset()
        self.i = i - 1
        return True, array_get(self.items, i)
