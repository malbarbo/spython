"""The operations of a `Sequence` for an argument outside the types of the method of its class,
as an `int` in a `str`, or for a tuple of a fixed length, whose items the functions read as values
of `object`. The comparison has the item on the left, and an item that is `x` itself is equal to
it without the comparison. The classes of the prelude have such methods of their own, as
`List.contains_object`."""

from collections.abc import Sequence

from __spython_prelude__.big import Integer
from __spython_prelude__.intrinsics import same, type_name
from __spython_prelude__.slices import slice_end, slice_start
from __spython_prelude__.str import count as str_count, index as str_index, is_in


def contains_object(xs: Sequence[object], x: object) -> bool:
    """Returns `True` if an item of `xs` is equal to `x`, `False` otherwise."""
    for y in xs:
        if same(y, x) or y == x:
            return True
    return False


def count_object(xs: Sequence[object], x: object) -> int:
    """The number of items of `xs` equal to `x`."""
    n = 0
    for y in xs:
        if same(y, x) or y == x:
            n += 1
    return n


def index_object(
    xs: Sequence[object], x: object, start: Integer | None, stop: Integer | None
) -> int:
    """`index` of a tuple, the index of the first item of `xs` equal to `x` between `start` and
    `stop`, which go from the end when they are negative."""
    n = len(xs)
    i = slice_start(start, n)
    last = slice_end(stop, n)
    while i < last:
        y = xs[i]
        if same(y, x) or y == x:
            return i
        i += 1
    raise ValueError("tuple.index(x): x not in tuple")


def not_callable(x: object) -> int:
    """The call of `x`, a field of a `NamedTuple` with the name of a method of `tuple`."""
    raise TypeError("'" + type_name(x) + "' object is not callable")


def range_index_arguments(given: int) -> int:
    """`index` of a `range` with a start or a stop. The method of `range` takes neither."""
    raise TypeError(
        "range.index() takes exactly one argument (" + str(given) + " given)"
    )


def str_contains(s: str, x: object) -> bool:
    """Returns `True` if `x` is a substring of `s`, `False` otherwise. An `x` that is not a `str`
    raises the `TypeError` of CPython."""
    if isinstance(x, str):
        return is_in(x, s)
    raise TypeError(
        "'in <string>' requires string as left operand, not " + type_name(x)
    )


def str_index_of(s: str, x: object, start: Integer | None, stop: Integer | None) -> int:
    """`s.index(x, start, stop)`, which looks for a substring."""
    if isinstance(x, str):
        return str_index(s, x, start, stop)
    raise TypeError("index() argument 1 must be str, not " + argument_name(x))


def str_count_of(s: str, x: object) -> int:
    """`s.count(x)`, which counts a substring."""
    if isinstance(x, str):
        return str_count(s, x, None, None)
    raise TypeError("count() argument 1 must be str, not " + argument_name(x))


def argument_name(x: object) -> str:
    """The type of `x` in the message of an argument of the wrong type, where CPython names `None`
    by its value."""
    if x is None:
        return "None"
    return type_name(x)
