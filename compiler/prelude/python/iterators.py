"""The iterators of the prelude. A `for` over one of them calls `next`, which gives `True` and the
next item, or `False` past the last one, without an exception."""

# The checker of spython takes `Callable` from `typing` alone.
from typing import Callable  # noqa: UP035

from __spython_prelude__.intrinsics import Array, array_get, array_len, unset
from __spython_prelude__.list import List
from __spython_prelude__.tuple import Tuple


class Iter[T]:
    """The base of every iterator of the prelude. A value of the base holds an iterator of any
    class that extends it, and a call of `next` finds the method of that class."""

    def next(self) -> tuple[bool, T]:
        return False, unset()

    def type_name(self) -> str:
        """The name of the class of the builtin, as `type(x).__name__` gives it."""
        return ""

    def __repr__(self) -> str:
        """The `repr` of `object`, without the address that changes from one run to the next."""
        return "<" + self.type_name() + " object>"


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


class StrIter(Iter[str]):
    """The iterator of a `str`, which gives each code point as a `str`."""

    s: str
    i: int

    def __init__(self, s: str) -> None:
        self.s = s
        self.i = 0

    def type_name(self) -> str:
        if self.s.isascii():
            return "str_ascii_iterator"
        return "str_iterator"

    def next(self) -> tuple[bool, str]:
        i = self.i
        if i >= len(self.s):
            return False, ""
        self.i = i + 1
        return True, self.s[i]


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


class StrRevIter(Iter[str]):
    """The iterator of `reversed` over a `str`."""

    s: str
    i: int

    def __init__(self, s: str) -> None:
        self.s = s
        self.i = len(s) - 1

    def type_name(self) -> str:
        return "reversed"

    def next(self) -> tuple[bool, str]:
        i = self.i
        if i < 0:
            return False, ""
        self.i = i - 1
        return True, self.s[i]


class Enumerate[T](Iter[tuple[int, T]]):
    """The object of `enumerate`, which gives each item of `it` after its count."""

    it: Iter[T]
    n: int

    def __init__(self, it: Iter[T], start: int) -> None:
        self.it = it
        self.n = start

    def type_name(self) -> str:
        return "enumerate"

    def next(self) -> tuple[bool, tuple[int, T]]:
        found, x = self.it.next()
        if not found:
            return False, unset()
        n = self.n
        self.n = n + 1
        return True, (n, x)


def items_of[T](it: Iter[T]) -> list[T]:
    """The items that `it` gives, in a list."""
    xs: list[T] = []
    found, x = it.next()
    while found:
        xs.append(x)
        found, x = it.next()
    return xs


def has_next[T](it: Iter[T]) -> bool:
    """Returns `True` if `it` gives one more item, `False` otherwise."""
    found, _ = it.next()
    return found


def zip_error(i: int, what: str) -> None:
    """Raises the error of a `zip` with `strict=True` whose argument at `i` is `what` than the
    ones before it, as `zip_next` of CPython 3.13 does."""
    plural = " "
    if i > 1:
        plural = "s 1-"
    raise ValueError(
        "zip() argument "
        + str(i + 1)
        + " is "
        + what
        + " than argument"
        + plural
        + str(i)
    )


class Zip1[A](Iter[tuple[A]]):
    """The object of `zip` over iterators of each type of the items of its tuples. With
    `strict`, an iterator that ends before or after the others raises `ValueError`, as in
    `zip_next` of CPython 3.13."""

    a: Iter[A]
    strict: bool

    def __init__(self, a: Iter[A], strict: bool) -> None:
        self.a = a
        self.strict = strict

    def type_name(self) -> str:
        return "zip"

    def next(self) -> tuple[bool, tuple[A]]:
        found, a = self.a.next()
        if not found:
            return False, unset()
        return True, (a,)


class Zip2[A, B](Iter[tuple[A, B]]):
    a: Iter[A]
    b: Iter[B]
    strict: bool

    def __init__(self, a: Iter[A], b: Iter[B], strict: bool) -> None:
        self.a = a
        self.b = b
        self.strict = strict

    def type_name(self) -> str:
        return "zip"

    def next(self) -> tuple[bool, tuple[A, B]]:
        found, a = self.a.next()
        if not found:
            if self.strict:
                if has_next(self.b):
                    zip_error(1, "longer")
            return False, unset()
        found, b = self.b.next()
        if not found:
            if self.strict:
                zip_error(1, "shorter")
            return False, unset()
        return True, (a, b)


class Zip3[A, B, C](Iter[tuple[A, B, C]]):
    a: Iter[A]
    b: Iter[B]
    c: Iter[C]
    strict: bool

    def __init__(self, a: Iter[A], b: Iter[B], c: Iter[C], strict: bool) -> None:
        self.a = a
        self.b = b
        self.c = c
        self.strict = strict

    def type_name(self) -> str:
        return "zip"

    def next(self) -> tuple[bool, tuple[A, B, C]]:
        found, a = self.a.next()
        if not found:
            if self.strict:
                if has_next(self.b):
                    zip_error(1, "longer")
                if has_next(self.c):
                    zip_error(2, "longer")
            return False, unset()
        found, b = self.b.next()
        if not found:
            if self.strict:
                zip_error(1, "shorter")
            return False, unset()
        found, c = self.c.next()
        if not found:
            if self.strict:
                zip_error(2, "shorter")
            return False, unset()
        return True, (a, b, c)


class Zip4[A, B, C, D](Iter[tuple[A, B, C, D]]):
    a: Iter[A]
    b: Iter[B]
    c: Iter[C]
    d: Iter[D]
    strict: bool

    def __init__(
        self, a: Iter[A], b: Iter[B], c: Iter[C], d: Iter[D], strict: bool
    ) -> None:
        self.a = a
        self.b = b
        self.c = c
        self.d = d
        self.strict = strict

    def type_name(self) -> str:
        return "zip"

    def next(self) -> tuple[bool, tuple[A, B, C, D]]:
        found, a = self.a.next()
        if not found:
            if self.strict:
                if has_next(self.b):
                    zip_error(1, "longer")
                if has_next(self.c):
                    zip_error(2, "longer")
                if has_next(self.d):
                    zip_error(3, "longer")
            return False, unset()
        found, b = self.b.next()
        if not found:
            if self.strict:
                zip_error(1, "shorter")
            return False, unset()
        found, c = self.c.next()
        if not found:
            if self.strict:
                zip_error(2, "shorter")
            return False, unset()
        found, d = self.d.next()
        if not found:
            if self.strict:
                zip_error(3, "shorter")
            return False, unset()
        return True, (a, b, c, d)


class Zip5[A, B, C, D, E](Iter[tuple[A, B, C, D, E]]):
    a: Iter[A]
    b: Iter[B]
    c: Iter[C]
    d: Iter[D]
    e: Iter[E]
    strict: bool

    def __init__(
        self, a: Iter[A], b: Iter[B], c: Iter[C], d: Iter[D], e: Iter[E], strict: bool
    ) -> None:
        self.a = a
        self.b = b
        self.c = c
        self.d = d
        self.e = e
        self.strict = strict

    def type_name(self) -> str:
        return "zip"

    def next(self) -> tuple[bool, tuple[A, B, C, D, E]]:
        found, a = self.a.next()
        if not found:
            if self.strict:
                if has_next(self.b):
                    zip_error(1, "longer")
                if has_next(self.c):
                    zip_error(2, "longer")
                if has_next(self.d):
                    zip_error(3, "longer")
                if has_next(self.e):
                    zip_error(4, "longer")
            return False, unset()
        found, b = self.b.next()
        if not found:
            if self.strict:
                zip_error(1, "shorter")
            return False, unset()
        found, c = self.c.next()
        if not found:
            if self.strict:
                zip_error(2, "shorter")
            return False, unset()
        found, d = self.d.next()
        if not found:
            if self.strict:
                zip_error(3, "shorter")
            return False, unset()
        found, e = self.e.next()
        if not found:
            if self.strict:
                zip_error(4, "shorter")
            return False, unset()
        return True, (a, b, c, d, e)


class Map[R](Iter[R]):
    """The object of `map`, which gives the result of a function for the items of its iterators.
    Each class `Map<n>` extends it for a function of `n` parameters."""

    def type_name(self) -> str:
        return "map"


class Map1[A, R](Map[R]):
    f: Callable[[A], R]
    a: Iter[A]

    def __init__(self, f: Callable[[A], R], a: Iter[A]) -> None:
        self.f = f
        self.a = a

    def next(self) -> tuple[bool, R]:
        found, a = self.a.next()
        if not found:
            return False, unset()
        f = self.f
        return True, f(a)


class Map2[A, B, R](Map[R]):
    f: Callable[[A, B], R]
    a: Iter[A]
    b: Iter[B]

    def __init__(self, f: Callable[[A, B], R], a: Iter[A], b: Iter[B]) -> None:
        self.f = f
        self.a = a
        self.b = b

    def next(self) -> tuple[bool, R]:
        found, a = self.a.next()
        if not found:
            return False, unset()
        found, b = self.b.next()
        if not found:
            return False, unset()
        f = self.f
        return True, f(a, b)


class Map3[A, B, C, R](Map[R]):
    f: Callable[[A, B, C], R]
    a: Iter[A]
    b: Iter[B]
    c: Iter[C]

    def __init__(
        self, f: Callable[[A, B, C], R], a: Iter[A], b: Iter[B], c: Iter[C]
    ) -> None:
        self.f = f
        self.a = a
        self.b = b
        self.c = c

    def next(self) -> tuple[bool, R]:
        found, a = self.a.next()
        if not found:
            return False, unset()
        found, b = self.b.next()
        if not found:
            return False, unset()
        found, c = self.c.next()
        if not found:
            return False, unset()
        f = self.f
        return True, f(a, b, c)


class Map4[A, B, C, D, R](Map[R]):
    f: Callable[[A, B, C, D], R]
    a: Iter[A]
    b: Iter[B]
    c: Iter[C]
    d: Iter[D]

    def __init__(
        self,
        f: Callable[[A, B, C, D], R],
        a: Iter[A],
        b: Iter[B],
        c: Iter[C],
        d: Iter[D],
    ) -> None:
        self.f = f
        self.a = a
        self.b = b
        self.c = c
        self.d = d

    def next(self) -> tuple[bool, R]:
        found, a = self.a.next()
        if not found:
            return False, unset()
        found, b = self.b.next()
        if not found:
            return False, unset()
        found, c = self.c.next()
        if not found:
            return False, unset()
        found, d = self.d.next()
        if not found:
            return False, unset()
        f = self.f
        return True, f(a, b, c, d)


class Map5[A, B, C, D, E, R](Map[R]):
    f: Callable[[A, B, C, D, E], R]
    a: Iter[A]
    b: Iter[B]
    c: Iter[C]
    d: Iter[D]
    e: Iter[E]

    def __init__(
        self,
        f: Callable[[A, B, C, D, E], R],
        a: Iter[A],
        b: Iter[B],
        c: Iter[C],
        d: Iter[D],
        e: Iter[E],
    ) -> None:
        self.f = f
        self.a = a
        self.b = b
        self.c = c
        self.d = d
        self.e = e

    def next(self) -> tuple[bool, R]:
        found, a = self.a.next()
        if not found:
            return False, unset()
        found, b = self.b.next()
        if not found:
            return False, unset()
        found, c = self.c.next()
        if not found:
            return False, unset()
        found, d = self.d.next()
        if not found:
            return False, unset()
        found, e = self.e.next()
        if not found:
            return False, unset()
        f = self.f
        return True, f(a, b, c, d, e)


class Filter[T](Iter[T]):
    """The object of `filter`, which gives the items of its iterator that pass a test, as
    `filter_next` of CPython 3.13 does. Each class `Filter<test>` extends it."""

    def type_name(self) -> str:
        return "filter"


class FilterBy[T, R](Filter[T]):
    """A `filter` whose items pass when the result of `f` for them is true."""

    f: Callable[[T], R]
    it: Iter[T]

    def __init__(self, f: Callable[[T], R], it: Iter[T]) -> None:
        self.f = f
        self.it = it

    def next(self) -> tuple[bool, T]:
        while True:
            found, x = self.it.next()
            if not found:
                return False, unset()
            f = self.f
            if f(x):
                return True, x


class FilterTrue[T](Filter[T]):
    """A `filter` of `None`, whose items pass when they are true."""

    it: Iter[T]

    def __init__(self, it: Iter[T]) -> None:
        self.it = it

    def next(self) -> tuple[bool, T]:
        while True:
            found, x = self.it.next()
            if not found:
                return False, unset()
            if x:
                return True, x


class FilterNotNone[T](Filter[T]):
    """A `filter` of `None` over items that may be `None`, whose items pass when they are true,
    and so are not `None`."""

    it: Iter[T | None]

    def __init__(self, it: Iter[T | None]) -> None:
        self.it = it

    def next(self) -> tuple[bool, T]:
        while True:
            found, x = self.it.next()
            if not found:
                return False, unset()
            if x is not None and x:
                return True, x
