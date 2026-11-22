"""The operations of a `Sequence` for an argument outside the types of the method of its class,
as an `int | None` in a `list[int]` or an `int` in a `str`. The functions go over the items as
values of `object`, and the comparison has the item on the left. An item that is `x` itself is
equal to it without the comparison."""

# The checker of spython takes `Iterable` from `typing` alone.
from typing import Iterable  # noqa: UP035

from __spython_prelude__.intrinsics import as_str, kind_of, same, type_name
from __spython_prelude__.slices import slice_end, slice_start
from __spython_prelude__.str import count as str_count
from __spython_prelude__.str import index as str_index
from __spython_prelude__.str import is_in


def contains(xs: Iterable[object], x: object) -> bool:
    """Returns `True` if an item of `xs` is equal to `x`, `False` otherwise."""
    for y in xs:
        if same(y, x) or y == x:
            return True
    return False


def count(xs: Iterable[object], x: object) -> int:
    """The number of items of `xs` equal to `x`."""
    n = 0
    for y in xs:
        if same(y, x) or y == x:
            n += 1
    return n


def find(
    xs: Iterable[object], x: object, start: int | None, stop: int | None, n: int
) -> int:
    """The index of the first item of `xs`, a sequence of length `n`, equal to `x` between `start`
    and `stop`, which go from the end when they are negative, or -1."""
    first = slice_start(start, n)
    last = slice_end(stop, n)
    for i, y in enumerate(xs):
        if i >= last:
            return -1
        if i >= first and (same(y, x) or y == x):
            return i
    return -1


def list_index(
    xs: Iterable[object], x: object, start: int | None, stop: int | None, n: int
) -> int:
    """`index` of a `list` of length `n`."""
    i = find(xs, x, start, stop, n)
    if i < 0:
        raise ValueError(repr(x) + " is not in list")
    return i


def tuple_index(
    xs: Iterable[object], x: object, start: int | None, stop: int | None, n: int
) -> int:
    """`index` of a `tuple` of length `n`."""
    i = find(xs, x, start, stop, n)
    if i < 0:
        raise ValueError("tuple.index(x): x not in tuple")
    return i


def range_index(xs: Iterable[object], x: object, n: int) -> int:
    """`index` of a `range` of length `n`. CPython looks for an `int` by its value, and for a value
    of another type by the comparison with each item."""
    i = find(xs, x, None, None, n)
    if i < 0:
        if kind_of(x) in (1, 2):
            raise ValueError(repr(x) + " is not in range")
        raise ValueError("sequence.index(x): x not in sequence")
    return i


def range_index_arguments(given: int) -> int:
    """`index` of a `range` with a start or a stop. The method of `range` takes neither."""
    raise TypeError(
        "range.index() takes exactly one argument (" + str(given) + " given)"
    )


def str_contains(s: str, x: object) -> bool:
    """Returns `True` if `x` is a substring of `s`, `False` otherwise. An `x` that is not a `str`
    raises the `TypeError` of CPython."""
    if kind_of(x) == 4:
        return is_in(as_str(x), s)
    raise TypeError(
        "'in <string>' requires string as left operand, not " + type_name(x)
    )


def str_index_of(s: str, x: object, start: int | None, stop: int | None) -> int:
    """`s.index(x, start, stop)`, which looks for a substring."""
    if kind_of(x) == 4:
        return str_index(s, as_str(x), start, stop)
    raise TypeError("index() argument 1 must be str, not " + argument_name(x))


def str_count_of(s: str, x: object) -> int:
    """`s.count(x)`, which counts a substring."""
    if kind_of(x) == 4:
        return str_count(s, as_str(x), None, None)
    raise TypeError("count() argument 1 must be str, not " + argument_name(x))


def argument_name(x: object) -> str:
    """The type of `x` in the message of an argument of the wrong type, where CPython names `None`
    by its value."""
    if x is None:
        return "None"
    return type_name(x)
