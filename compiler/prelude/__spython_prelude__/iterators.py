"""The iterators of the prelude. A `for` over one of them calls `next`, which gives `True` and the
next item, or `False` past the last one, without an exception. The builtin `next` without a
default calls `__next__`, which raises `StopIteration` past the last item."""

# The checker of spython takes `Callable` from `typing` alone.
from typing import Callable, NoReturn

from __spython_prelude__.format import default_repr
from __spython_prelude__.intrinsics import identity, same, stop_unsupported, unset
from __spython_prelude__.operators import not_iterable


class Iter[T]:
    """The base of every iterator of the prelude. A value of the base holds an iterator of any
    class that extends it, and a call of `next` finds the method of that class."""

    def next(self) -> tuple[bool, T]:
        return False, unset()

    def __next__(self) -> T:
        return next_item(self)

    def __contains__(self, x: T) -> bool:
        """Returns `True` if the iterator gives an item equal to `x`, `False` otherwise. It stops
        after that item. The comparison has the item on the left, and an item that is `x` itself
        is equal to it without the comparison."""
        return self.contains_object(x)

    def contains_object(self, x: object) -> bool:
        """`x in self`, for an `x` outside the type of the items, which an `Iterable` gives."""
        found, y = self.next()
        while found:
            if same(y, x) or y == x:
                return True
            found, y = self.next()
        return False

    def check_length(self) -> None:
        """Raises the error of an iterator with more items than a `list` may have, which `list`
        and `tuple` give before the first item, as `PyObject_LengthHint` does."""

    def type_name(self) -> str:
        """The name of the class of the builtin, as `type(x).__name__` gives it."""
        return ""

    def __repr__(self) -> str:
        """The `repr` of `object`."""
        return default_repr(self.type_name(), identity(self))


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
    # The count of the last item. Once `counted` is `True`, the next item adds 1 to the count.
    # The count after the last item may not fit in an `int`.
    n: int
    counted: bool

    def __init__(self, it: Iter[T], start: int) -> None:
        self.it = it
        self.n = start
        self.counted = False

    def type_name(self) -> str:
        return "enumerate"

    def next(self) -> tuple[bool, tuple[int, T]]:
        found, x = self.it.next()
        if not found:
            return False, unset()
        if self.counted:
            self.n += 1
        self.counted = True
        return True, (self.n, x)

    def __next__(self) -> tuple[int, T]:
        x = self.it.__next__()
        if self.counted:
            self.n += 1
        self.counted = True
        return self.n, x


def next_item[T](it: Iter[T]) -> T:
    """The next item of `it`, or `StopIteration` past the last one, where `next` of `it` takes a
    `StopIteration` of an iterator inside it as the end."""
    found, x = it.next()
    if not found:
        raise StopIteration()
    return x


def no_iter(x: object) -> Iter[object]:
    """`iter(x)` of an object `x` without `__iter__`."""
    raise TypeError(not_iterable(x))


def takes_one_more[T](it: Iter[T]) -> bool:
    """Takes one more item of `it` and drops it. Returns `True` if there was one, `False`
    otherwise."""
    found, _ = it.next()
    return found


def zip_error(i: int, what: str) -> NoReturn:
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
    `zip_next` of CPython 3.13. Its `__next__` lets a `StopIteration` of an iterator out, but
    with `strict` it takes one as the end of that iterator, as `next` does."""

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

    def __next__(self) -> tuple[A]:
        if self.strict:
            return next_item(self)
        a = self.a.__next__()
        return (a,)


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
            if self.strict and takes_one_more(self.b):
                zip_error(1, "longer")
            return False, unset()
        found, b = self.b.next()
        if not found:
            if self.strict:
                zip_error(1, "shorter")
            return False, unset()
        return True, (a, b)

    def __next__(self) -> tuple[A, B]:
        if self.strict:
            return next_item(self)
        a = self.a.__next__()
        b = self.b.__next__()
        return a, b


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
                if takes_one_more(self.b):
                    zip_error(1, "longer")
                if takes_one_more(self.c):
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

    def __next__(self) -> tuple[A, B, C]:
        if self.strict:
            return next_item(self)
        a = self.a.__next__()
        b = self.b.__next__()
        c = self.c.__next__()
        return a, b, c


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
                if takes_one_more(self.b):
                    zip_error(1, "longer")
                if takes_one_more(self.c):
                    zip_error(2, "longer")
                if takes_one_more(self.d):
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

    def __next__(self) -> tuple[A, B, C, D]:
        if self.strict:
            return next_item(self)
        a = self.a.__next__()
        b = self.b.__next__()
        c = self.c.__next__()
        d = self.d.__next__()
        return a, b, c, d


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
                if takes_one_more(self.b):
                    zip_error(1, "longer")
                if takes_one_more(self.c):
                    zip_error(2, "longer")
                if takes_one_more(self.d):
                    zip_error(3, "longer")
                if takes_one_more(self.e):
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

    def __next__(self) -> tuple[A, B, C, D, E]:
        if self.strict:
            return next_item(self)
        a = self.a.__next__()
        b = self.b.__next__()
        c = self.c.__next__()
        d = self.d.__next__()
        e = self.e.__next__()
        return a, b, c, d, e


class Map[R](Iter[R]):
    """The object of `map`, which gives the result of a function for the items of its iterators.
    Each class `Map<n>` extends it for a function of `n` parameters. Its `next` takes a
    `StopIteration` of the function as the end, as the `for` of CPython 3.13 does, and its
    `__next__` lets it out, as `map_next` does."""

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
        try:
            return True, f(a)
        except StopIteration:
            return False, unset()

    def __next__(self) -> R:
        a = self.a.__next__()
        f = self.f
        return f(a)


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
        try:
            return True, f(a, b)
        except StopIteration:
            return False, unset()

    def __next__(self) -> R:
        a = self.a.__next__()
        b = self.b.__next__()
        f = self.f
        return f(a, b)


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
        try:
            return True, f(a, b, c)
        except StopIteration:
            return False, unset()

    def __next__(self) -> R:
        a = self.a.__next__()
        b = self.b.__next__()
        c = self.c.__next__()
        f = self.f
        return f(a, b, c)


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
        try:
            return True, f(a, b, c, d)
        except StopIteration:
            return False, unset()

    def __next__(self) -> R:
        a = self.a.__next__()
        b = self.b.__next__()
        c = self.c.__next__()
        d = self.d.__next__()
        f = self.f
        return f(a, b, c, d)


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
        try:
            return True, f(a, b, c, d, e)
        except StopIteration:
            return False, unset()

    def __next__(self) -> R:
        a = self.a.__next__()
        b = self.b.__next__()
        c = self.c.__next__()
        d = self.d.__next__()
        e = self.e.__next__()
        f = self.f
        return f(a, b, c, d, e)


class Filter[T](Iter[T]):
    """The object of `filter`, which gives the items of its iterator that pass a test, as
    `filter_next` of CPython 3.13 does. Each class `Filter<test>` extends it. Its `next` takes a
    `StopIteration` of the test as the end, and its `__next__` lets it out, as `Map` does."""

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
            try:
                passed = bool(f(x))
            except StopIteration:
                return False, unset()
            if passed:
                return True, x

    def __next__(self) -> T:
        while True:
            x = self.it.__next__()
            f = self.f
            if bool(f(x)):
                return x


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
            try:
                passed = bool(x)
            except StopIteration:
                return False, unset()
            if passed:
                return True, x

    def __next__(self) -> T:
        while True:
            x = self.it.__next__()
            if bool(x):
                return x


class Generator[T](Iter[T]):
    """The object of a function with `yield`. `resume` runs the body up to the next `yield` and
    returns `True`, or runs it to the end and returns `False`. The code of the body sets `state` to
    the number of the `yield` where it stopped, from 1, and to -2 while it runs. `state` is 0 before
    the start and -1 after the end. `frame` holds the locals of the body, which only the compiler
    reads. `delegated` is `True` while a generator is stopped at a `yield from` over this one. When
    the program drops that generator, CPython closes this one, and the compiled program cannot
    tell, so nothing else takes an item."""

    resume: Callable[[Generator[T]], bool]
    name: str
    state: int
    item: T
    frame: object
    delegated: bool

    def __init__(self, resume: Callable[[Generator[T]], bool], name: str) -> None:
        self.resume = resume
        self.name = name
        self.state = 0
        self.item = unset()
        self.frame = None
        self.delegated = False

    def type_name(self) -> str:
        return "generator"

    def __repr__(self) -> str:
        return "<generator object " + self.name + " at " + hex(identity(self)) + "0>"

    def next(self) -> tuple[bool, T]:
        if self.state < 0:
            if self.state == -2:
                raise ValueError("generator already executing")
            self.forget()
            return False, unset()
        if self.delegated:
            stop_unsupported("next over a generator that a yield from runs")
        resume = self.resume
        try:
            found = resume(self)
        except StopIteration as e:
            self.end()
            raise RuntimeError("generator raised StopIteration") from e
        except BaseException:
            self.end()
            raise
        if not found:
            self.end()
            return False, unset()
        item = self.item
        self.item = unset()
        return True, item

    def end(self) -> None:
        self.state = -1
        self.frame = None
        # `resume` holds the arguments.
        self.resume = unset()

    def forget(self) -> None:
        """Drops the value of the `return`, which only the first `next` past the last item sees."""


class ResultGenerator[T](Generator[T]):
    """The object of a function with `yield` whose `return` has a value. The end of the body sets
    `result`."""

    result: object

    def __init__(self, resume: Callable[[Generator[T]], bool], name: str) -> None:
        self.resume = resume
        self.name = name
        self.state = 0
        self.item = unset()
        self.frame = None
        self.delegated = False
        self.result = None

    def forget(self) -> None:
        self.result = None

    def __next__(self) -> T:
        found, x = self.next()
        if not found:
            if self.result is not None:
                raise StopIteration(self.result)
            raise StopIteration()
        return x


def delegate[T](it: Iter[T], delegated: bool) -> None:
    """Sets `delegated` of `it` when it is a generator."""
    if isinstance(it, Generator):
        it.delegated = delegated


def result_of[T](it: Iter[T], none: bool) -> object:
    """The value that `it`, an iterator that just ended, returned. A generator that ended before
    the iteration gives `None`, which stops the program unless `none` is `True`."""
    result = it.result if isinstance(it, ResultGenerator) else None
    if result is None and not none:
        stop_unsupported(
            "the value of a yield from over a generator that ended before it"
        )
    return result


class NextIter[T](Iter[T]):
    """The iterator of a `for` and of a builtin over an object of the program, which gives what
    `f`, the `__next__` of the object, gives. The program never sees it. The `__next__` of the
    object may give items again after a `StopIteration`, so the iterator keeps no end."""

    f: Callable[[], T]

    def __init__(self, f: Callable[[], T]) -> None:
        self.f = f

    def next(self) -> tuple[bool, T]:
        f = self.f
        try:
            return True, f()
        except StopIteration:
            return False, unset()

    def __next__(self) -> T:
        f = self.f
        return f()
