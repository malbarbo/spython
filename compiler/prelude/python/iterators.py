"""The iterators of the prelude. A `for` over one of them calls `next`, which gives `True` and the
next item, or `False` past the last one, without an exception."""

from __spython_prelude__.intrinsics import Array, array_get, array_len, unset
from __spython_prelude__.list import List
from __spython_prelude__.tuple import Tuple


class Iter[T]:
    """The base of every iterator of the prelude. A value of the base holds an iterator of any
    class that extends it, and a call of `next` finds the method of that class."""

    def next(self) -> tuple[bool, T]:
        return False, unset()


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

    def next(self) -> tuple[bool, T]:
        i = self.i
        xs = self.xs
        if i < 0 or i >= xs.length:
            self.i = -1
            return False, unset()
        self.i = i + 1
        return True, array_get(xs.items, i)


class TupleIter[T](Iter[T]):
    """The iterator of a `tuple`."""

    items: Array[T]
    i: int

    def __init__(self, xs: Tuple[T]) -> None:
        self.items = xs.items
        self.i = 0

    def next(self) -> tuple[bool, T]:
        i = self.i
        if i >= array_len(self.items):
            return False, unset()
        self.i = i + 1
        return True, array_get(self.items, i)


class StrIter(Iter[str]):
    """The iterator of a `str`, which gives each code point as a `str`."""

    s: str
    i: int

    def __init__(self, s: str) -> None:
        self.s = s
        self.i = 0

    def next(self) -> tuple[bool, str]:
        i = self.i
        if i >= len(self.s):
            return False, ""
        self.i = i + 1
        return True, self.s[i]


class Enumerate[T](Iter[tuple[int, T]]):
    """The object of `enumerate`, which gives each item of `it` after its count."""

    it: Iter[T]
    n: int

    def __init__(self, it: Iter[T], start: int) -> None:
        self.it = it
        self.n = start

    def next(self) -> tuple[bool, tuple[int, T]]:
        found, x = self.it.next()
        if not found:
            return False, unset()
        n = self.n
        self.n = n + 1
        return True, (n, x)
