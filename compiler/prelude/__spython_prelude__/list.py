"""The class of `list`, whose copy for the type of the items is the class of a `list` of the
program, and the functions that the compiler calls for the operators of a `list`."""

from __spython_prelude__.arrays import resized, reverse_items
from __spython_prelude__.big import Integer
from __spython_prelude__.intrinsics import (
    Array,
    Comparable,
    array_clear,
    array_copy,
    array_get,
    array_len,
    array_new,
    array_set,
    during_repr,
    exact,
    in_repr,
    same,
    unset,
)
from __spython_prelude__.iterators import Iter
from __spython_prelude__.sizes import bound, size
from __spython_prelude__.slices import (
    slice_end,
    slice_start,
    step_count,
    step_of,
    step_start,
)


class List[T]:
    # The items, from the first one. The array may have room for more. A `for` over a list reads
    # `items` and `length` by name, and a literal calls `done`, so the compiler has to change
    # with these names.
    items: Array[T]
    length: int

    def __init__(self) -> None:
        items: Array[T] = array_new(0)
        self.items = items
        self.length = 0

    def done(self, items: Array[T]) -> List[T]:
        """Takes `items`, the array of a literal, as the items of the list, and gives the list."""
        self.items = items
        self.length = array_len(items)
        return self

    def __len__(self) -> int:
        return self.length

    def iter(self) -> ListIter[T]:
        return ListIter(self)

    def reversed(self) -> ListRevIter[T]:
        return ListRevIter(self)

    def __getitem__(self, index: int) -> T:
        n = self.length
        i = index + n if index < 0 else index
        if i < 0 or i >= n:
            raise IndexError("list index out of range")
        return array_get(self.items, i)

    def __setitem__(self, index: int, x: T) -> None:
        n = self.length
        i = index + n if index < 0 else index
        if i < 0 or i >= n:
            raise IndexError("list assignment index out of range")
        array_set(self.items, i, x)

    def __delitem__(self, index: int) -> None:
        n = self.length
        i = index + n if index < 0 else index
        if i < 0 or i >= n:
            raise IndexError("list assignment index out of range")
        self.remove_at(i)

    def __contains__(self, x: T) -> bool:
        """Returns `True` if an item is equal to `x`, `False` otherwise. The comparison has the
        item on the left. An item that is `x` itself is equal to it without the comparison."""
        return find_item(self, x, None, None) >= 0

    def __add__(self, other: List[T]) -> List[T]:
        """A new list with the items of `self` and then the items of `other`."""
        n = self.length
        m = other.length
        items: Array[T] = array_new(n + m)
        array_copy(items, 0, self.items, 0, n)
        array_copy(items, n, other.items, 0, m)
        xs: List[T] = List()
        return xs.done(items)

    def __mul__(self, n: int) -> List[T]:
        return repeated(self, n)

    def __rmul__(self, n: int) -> List[T]:
        return repeated(self, n)

    def __iadd__(self, other: List[T]) -> List[T]:
        self.extend(other)
        return self

    def __imul__(self, n: int) -> List[T]:
        """Repeats the items in place, and removes them when `n` is not positive."""
        m = self.length
        if m == 0 or n == 1:
            return self
        if n < 1:
            self.clear()
            return self
        count = repeat_count(m, n)
        if count > array_len(self.items):
            self.items = resized(self.items, count)
        repeat_items(self.items, m, count)
        self.length = count
        return self

    def __eq__(self, other: object) -> bool:
        """Returns `True` if `other` is a list with equal items, `False` otherwise. A list of
        another type gives its items as values of any type, as in `list_richcompare`."""
        o = exact(self, other)
        if o is not None:
            return eq(self, o)
        if not isinstance(other, List):
            return False
        if self.length != other.__len__():
            return False
        i = 0
        while i < self.length and i < other.__len__():
            x = array_get(self.items, i)
            y = other.object_at(i)
            if not (same(x, y) or x == y):
                return False
            i += 1
        return self.length == other.__len__()

    def object_at(self, i: int) -> object:
        """The item at `i`, for the `==` of a list of another type."""
        return array_get(self.items, i)

    def __repr__(self) -> str:
        return repr_of(self)

    def append(self, x: T) -> None:
        n = self.length
        if n == array_len(self.items):
            grow(self, n + 1)
        array_set(self.items, n, x)
        self.length = n + 1

    def pop(self, i: Integer | None = None) -> T:
        """Removes the item at `i`, from the end when `i` is negative, and gives it. The last item
        goes without `i`. An empty list raises before the test of `i`, as in CPython."""
        j = -1 if i is None else size(i)
        n = self.length
        if n == 0:
            raise IndexError("pop from empty list")
        if j < 0:
            j += n
        if j < 0 or j >= n:
            raise IndexError("pop index out of range")
        x = array_get(self.items, j)
        self.remove_at(j)
        return x

    def remove_at(self, i: int) -> None:
        """Removes the item at `i`, which the caller has tested to be in range."""
        n = self.length
        array_copy(self.items, i, self.items, i + 1, n - i - 1)
        array_clear(self.items, n - 1, 1)
        self.length = n - 1

    def insert(self, i: Integer, x: T) -> None:
        """Puts `x` before the item at `i`, which goes from the end when it is negative. An index
        out of range puts `x` at the start or at the end, as a slice does."""
        n = self.length
        at = slice_end(size(i), n)
        if n == array_len(self.items):
            grow(self, n + 1)
        array_copy(self.items, at + 1, self.items, at, n - at)
        array_set(self.items, at, x)
        self.length = n + 1

    def extend(self, ys: List[T]) -> None:
        """Puts the items of `ys` at the end. The length of `ys` comes first, so `xs.extend(xs)`
        doubles `xs`."""
        n = self.length
        m = ys.length
        if n + m > array_len(self.items):
            grow(self, n + m)
        array_copy(self.items, n, ys.items, 0, m)
        self.length = n + m

    def extend_iter(self, it: Iter[T]) -> None:
        """Puts each item that `it` gives at the end, in order, as `list_extend` does for an
        iterable that is not a list."""
        it.check_length()
        found, x = it.next()
        while found:
            self.append(x)
            found, x = it.next()

    def index(
        self, x: T, start: Integer | None = None, stop: Integer | None = None
    ) -> int:
        """The index of the first item equal to `x`, between `start` and `stop`, which go from the
        end when they are negative."""
        i = find_item(self, x, start, stop)
        if i < 0:
            raise ValueError(repr(x) + " is not in list")
        return i

    def count(self, x: T) -> int:
        return count_item(self, x)

    def contains_object(self, x: object) -> bool:
        """`x in self`, for an `x` outside the type of the items, which a `Sequence` gives."""
        return find_item(self, x, None, None) >= 0

    def index_object(
        self, x: object, start: Integer | None, stop: Integer | None
    ) -> int:
        """`index`, for an `x` outside the type of the items, which a `Sequence` gives."""
        i = find_item(self, x, start, stop)
        if i < 0:
            raise ValueError(repr(x) + " is not in list")
        return i

    def count_object(self, x: object) -> int:
        """`count`, for an `x` outside the type of the items, which a `Sequence` gives."""
        return count_item(self, x)

    def remove(self, x: T) -> None:
        """Removes the first item equal to `x`."""
        i = find_item(self, x, None, None)
        if i < 0:
            raise ValueError("list.remove(x): x not in list")
        # The comparison may have shortened the list, and CPython deletes a slice of it.
        if i < self.length:
            self.remove_at(i)

    def clear(self) -> None:
        """Removes every item, and drops the array, so the items may go."""
        items: Array[T] = array_new(0)
        self.items = items
        self.length = 0

    def copy(self) -> List[T]:
        """A new list with the same items."""
        ys: List[T] = List()
        ys.items = resized(self.items, self.length)
        ys.length = self.length
        return ys

    def reverse(self) -> None:
        reverse_items(self.items, 0, self.length)


def concat_into[T, U](zs: List[T | U], xs: List[T], ys: List[U]) -> None:
    """Puts in `zs`, an empty list, the items of `xs` and then the items of `ys`, for `xs + ys` of
    two lists of two types."""
    n = xs.length
    m = ys.length
    grow(zs, n + m)
    for i in range(n):
        array_set(zs.items, i, array_get(xs.items, i))
    for i in range(m):
        array_set(zs.items, n + i, array_get(ys.items, i))
    zs.length = n + m


def find_item[T, U](
    xs: List[T], x: U, start: Integer | None, stop: Integer | None
) -> int:
    """The index of the first item of `xs` equal to `x`, from `start` up to `stop`, which go from
    the end when they are negative, or -1. The comparison has the item on the left. One that
    shortens `xs` ends the search sooner, and the search goes on over the items that one puts in
    `xs`, so a `stop` after the end stays there."""
    n = xs.length
    i = slice_start(start, n)
    last = 1073741823 if stop is None else bound(stop)
    if last < 0:
        last += n
    while i < last and i < xs.length:
        y = array_get(xs.items, i)
        if same(y, x) or y == x:
            return i
        i += 1
    return -1


def count_item[T, U](xs: List[T], x: U) -> int:
    """How many items of `xs` are equal to `x`, with the comparison of `find_item`."""
    n = 0
    i = 0
    while i < xs.length:
        y = array_get(xs.items, i)
        if same(y, x) or y == x:
            n += 1
        i += 1
    return n


def slice_of[T](xs: List[T], start: Integer | None, stop: Integer | None) -> List[T]:
    """`xs[start:stop]`, a new list with the items of `xs` from `start` up to `stop`."""
    n = xs.length
    first = slice_start(start, n)
    last = slice_end(stop, n)
    count = last - first if first < last else 0
    items: Array[T] = array_new(count)
    if count > 0:
        array_copy(items, 0, xs.items, first, count)
    ys: List[T] = List()
    return ys.done(items)


def slice_step[T](
    xs: List[T], start: Integer | None, stop: Integer | None, step: Integer | None
) -> List[T]:
    """`xs[start:stop:step]`, with the bounds that CPython adjusts to the step."""
    n = xs.length
    k = step_of(step)
    first = step_start(start, n, k)
    count = step_count(first, stop, n, k)
    items: Array[T] = array_new(count)
    for i in range(count):
        array_set(items, i, array_get(xs.items, first + i * k))
    ys: List[T] = List()
    return ys.done(items)


def repeated[T](xs: List[T], n: int) -> List[T]:
    """`xs * n`, a new list with the items of `xs` `n` times, and no item when `n` is not
    positive. A length that does not fit in an int raises `MemoryError`, as a length too big for
    the memory does."""
    m = xs.length
    count = repeat_count(m, n)
    items: Array[T] = array_new(count)
    if count > 0:
        array_copy(items, 0, xs.items, 0, m)
        repeat_items(items, m, count)
    ys: List[T] = List()
    return ys.done(items)


def repeat_count(m: int, n: int) -> int:
    """The length of `n` copies of `m` items, and 0 when `n` is not positive. The greatest `int`,
    which stands for a larger `n` too, and a length above it raise `MemoryError`."""
    if n <= 0:
        return 0
    if m > 1073741822 // n:
        raise MemoryError()
    return m * n


def repeat_items[T](items: Array[T], m: int, count: int) -> None:
    """Fills `items` up to `count` with copies of its first `m` items, twice as many at each copy,
    as `_Py_memory_repeat`."""
    done = m
    while done < count:
        k = min(done, count - done)
        array_copy(items, done, items, 0, k)
        done += k


def set_slice[T](
    ys: List[T], xs: List[T], start: Integer | None, stop: Integer | None
) -> None:
    """`xs[start:stop] = ys`, which puts the items of `ys` in place of the items of the slice.
    `xs[start:stop] = xs` takes a copy of the items first, as in CPython."""
    n = xs.length
    lo = min(slice_start(start, n), n)
    hi = max(slice_end(stop, n), lo)
    m = ys.length
    src = resized(ys.items, m) if same(xs, ys) else ys.items
    count = n - (hi - lo) + m
    if count > array_len(xs.items):
        grow(xs, count)
    array_copy(xs.items, lo + m, xs.items, hi, n - hi)
    array_copy(xs.items, lo, src, 0, m)
    if count < n:
        array_clear(xs.items, count, n - count)
    xs.length = count


def set_slice_step[T](
    ys: List[T],
    xs: List[T],
    start: Integer | None,
    stop: Integer | None,
    step: Integer | None,
) -> None:
    """`xs[start:stop:step] = ys`, which needs as many items in `ys` as in the slice, unless the
    step is 1."""
    k = step_of(step)
    if k == 1:
        set_slice(ys, xs, start, stop)
        return
    n = xs.length
    first = step_start(start, n, k)
    count = step_count(first, stop, n, k)
    m = ys.length
    if m != count:
        raise ValueError(
            "attempt to assign sequence of size "
            + str(m)
            + " to extended slice of size "
            + str(count)
        )
    src = resized(ys.items, m) if same(xs, ys) else ys.items
    for i in range(count):
        array_set(xs.items, first + i * k, array_get(src, i))


def del_slice[T](xs: List[T], start: Integer | None, stop: Integer | None) -> None:
    """`del xs[start:stop]`, which moves the items after the slice to its place."""
    n = xs.length
    lo = min(slice_start(start, n), n)
    hi = max(slice_end(stop, n), lo)
    count = n - (hi - lo)
    array_copy(xs.items, lo, xs.items, hi, n - hi)
    array_clear(xs.items, count, n - count)
    xs.length = count


def del_slice_step[T](
    xs: List[T], start: Integer | None, stop: Integer | None, step: Integer | None
) -> None:
    """`del xs[start:stop:step]`, which moves the items between the removed ones to the left,
    as `list_ass_subscript` does."""
    k = step_of(step)
    if k == 1:
        del_slice(xs, start, stop)
        return
    n = xs.length
    first = step_start(start, n, k)
    count = step_count(first, stop, n, k)
    if count == 0:
        return
    if count == 1:
        # The step may be too large for the numbers below.
        xs.remove_at(first)
        return
    # A negative step removes the same items as the positive step from the last of them.
    if k < 0:
        first += k * (count - 1)
        k = -k
    for i in range(count):
        cur = first + i * k
        array_copy(xs.items, cur - i, xs.items, cur + 1, min(k - 1, n - cur - 1))
    rest = first + count * k
    if rest < n:
        array_copy(xs.items, rest - count, xs.items, rest, n - rest)
    array_clear(xs.items, n - count, count)
    xs.length = n - count


def grow[T](xs: List[T], need: int) -> None:
    """Gives `xs` room for `need` items, and for at least twice the items it has room for, from
    4."""
    room = array_len(xs.items)
    # Twice the room above 536870912 does not fit in an int.
    twice = 2 * room if room < 536870912 else need
    xs.items = resized(xs.items, max(4, need, twice))


def repr_of[T](xs: List[T]) -> str:
    """The `repr` of `xs`, which is also its `str`. A list with items inside its own `repr` is
    `[...]`, as in CPython."""
    if xs.length == 0:
        return "[]"
    if in_repr(xs):
        return "[...]"
    return during_repr(xs, items_repr(xs))


def items_repr[T](xs: List[T]) -> str:
    """The `repr` of `xs`, a list with items."""
    parts: list[str] = []
    i = 0
    while i < xs.length:
        parts.append(repr(array_get(xs.items, i)))
        i += 1
    return "[" + ", ".join(parts) + "]"


def repr_or_none[T](xs: List[T] | None) -> str:
    if xs is None:
        return "None"
    return repr_of(xs)


def eq[T](xs: List[T] | None, ys: List[T] | None) -> bool:
    """`xs == ys`, which compares the items in order, with the item of `xs` on the left. Two
    items that are the same object are equal without the comparison. A comparison that changes
    a list stops the loop at the end of the shorter one, and the lengths decide, as in
    `list_richcompare`."""
    if xs is ys:
        return True
    if xs is None or ys is None:
        return False
    if xs.length != ys.length:
        return False
    i = differs_at(xs, ys)
    return (i >= xs.length or i >= ys.length) and xs.length == ys.length


def differs_at[T](xs: List[T], ys: List[T]) -> int:
    """The first index whose items differ, with the item of `xs` on the left, or the length of
    the shorter list. Two items that are the same object are equal without the comparison, as in
    `list_richcompare`."""
    i = 0
    while i < xs.length and i < ys.length:
        x = array_get(xs.items, i)
        y = array_get(ys.items, i)
        if not (same(x, y) or x == y):
            break
        i += 1
    return i


# The order of two lists is the order of the first items that differ, and the order of the
# lengths when one list starts with the other. A comparison of items that shortens a list leaves
# the lengths to decide, as in `list_richcompare`.


def lt[T: Comparable](xs: List[T], ys: List[T]) -> bool:
    i = differs_at(xs, ys)
    if i >= xs.length or i >= ys.length:
        return xs.length < ys.length
    return array_get(xs.items, i) < array_get(ys.items, i)


def le[T: Comparable](xs: List[T], ys: List[T]) -> bool:
    i = differs_at(xs, ys)
    if i >= xs.length or i >= ys.length:
        return xs.length <= ys.length
    return array_get(xs.items, i) <= array_get(ys.items, i)


def gt[T: Comparable](xs: List[T], ys: List[T]) -> bool:
    i = differs_at(xs, ys)
    if i >= xs.length or i >= ys.length:
        return xs.length > ys.length
    return array_get(xs.items, i) > array_get(ys.items, i)


def ge[T: Comparable](xs: List[T], ys: List[T]) -> bool:
    i = differs_at(xs, ys)
    if i >= xs.length or i >= ys.length:
        return xs.length >= ys.length
    return array_get(xs.items, i) >= array_get(ys.items, i)


class ListIter[T](Iter[T]):
    """The iterator of a `list`, which follows `listiter_next` of CPython 3.13. It reads the
    length at each item, so an item that the loop appends comes out too, and it ends for good at
    the first `False`."""

    xs: List[T]
    # The index of the next item, and -1 once the iterator ended.
    i: int

    def __init__(self, xs: List[T]) -> None:
        self.xs = xs
        self.i = 0

    def type_name(self) -> str:
        return "list_iterator"

    def next(self) -> tuple[bool, T]:
        i = self.i
        xs = self.xs
        if i < 0 or i >= xs.length:
            self.i = -1
            return False, unset()
        self.i = i + 1
        return True, array_get(xs.items, i)


class ListRevIter[T](Iter[T]):
    """The iterator of `reversed` over a `list`, which follows `listreviter_next` of CPython
    3.13. An index past the end of a list that got shorter ends it for good."""

    xs: List[T]
    # The index of the next item, and -1 once the iterator ended.
    i: int

    def __init__(self, xs: List[T]) -> None:
        self.xs = xs
        self.i = xs.length - 1

    def type_name(self) -> str:
        return "list_reverseiterator"

    def next(self) -> tuple[bool, T]:
        i = self.i
        xs = self.xs
        if i < 0 or i >= xs.length:
            self.i = -1
            return False, unset()
        self.i = i - 1
        return True, array_get(xs.items, i)


def items_of[T](it: Iter[T]) -> List[T]:
    """The items that `it` gives, in a list."""
    xs: List[T] = List()
    xs.extend_iter(it)
    return xs
