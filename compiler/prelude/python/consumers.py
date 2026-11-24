"""The builtins that consume a list: `sum`, `min`, `max`, `any` and `all`. Each one reads the
length of the list at each turn, as the iterator of a list does."""

# The checker of spython takes `Callable` from `typing` alone.
from typing import Callable  # noqa: UP035

from __spython_prelude__.intrinsics import Ordered
from __spython_prelude__.math import isfinite


def sum_int[T: int](xs: list[T], start: int) -> int:
    """`sum(xs, start)` of a list of `int` or of `bool`, which tests the 31 bits at each step,
    as `+` does."""
    total = start
    for x in xs:
        total = total + x
    return total


def sum_float(xs: list[float], start: int) -> float | int:
    """`sum(xs, start)` of a list of `float` with an `int` start, which CPython adds to the first
    item, and gives back alone for an empty list. The sum goes on as in `compensated`."""
    if len(xs) == 0:
        return start
    return compensated(start + xs[0], xs, 1)


def sum_float_start(xs: list[float], start: float) -> float:
    """`sum(xs, start)` of a list of `float` with a `float` start."""
    return compensated(start, xs, 0)


def sum_numbers(xs: list[int | float], start: int | float) -> int | float:
    """`sum(xs, start)` of a list of numbers, as in CPython 3.12. The sum stays an `int` while
    the items are `int` or `bool`. The first `float` turns it into a `float`, and from there each
    `float` goes in as in `compensated`, and each `int` goes in without the compensation."""
    i = 0
    total = 0.0
    if isinstance(start, int):
        n = start
        while True:
            if i == len(xs):
                return n
            x = xs[i]
            i += 1
            if isinstance(x, float):
                total = n + x
                break
            n = n + x
    else:
        total = start
    c = 0.0
    while i < len(xs):
        x = xs[i]
        if isinstance(x, float):
            t = total + x
            if abs(total) >= abs(x):
                c += (total - t) + x
            else:
                c += (x - t) + total
            total = t
        else:
            total += x
        i += 1
    if c != 0.0 and isfinite(c):
        total += c
    return total


def compensated(total: float, xs: list[float], i: int) -> float:
    """`total` plus the items of `xs` from the index `i` on, with the compensation of Neumaier,
    as in CPython 3.12."""
    c = 0.0
    while i < len(xs):
        x = xs[i]
        t = total + x
        if abs(total) >= abs(x):
            c += (total - t) + x
        else:
            c += (x - t) + total
        total = t
        i += 1
    # The compensation keeps the sign of a negative sum, and does not turn an infinite sum into
    # a NaN.
    if c != 0.0 and isfinite(c):
        total += c
    return total


def sum_int_float[T: int](xs: list[T], start: float) -> float:
    """`sum(xs, start)` of a list of `int` or of `bool` with a `float` start. CPython adds each
    item without the compensation."""
    total = start
    for x in xs:
        total = total + x
    return total


def sum_lists[T](xs: list[list[T]], start: list[T]) -> list[T]:
    """`sum(xs, start)` of a list of lists, which makes a new list at each step, and gives back
    `start` itself for an empty list."""
    total = start
    for x in xs:
        total = total + x
    return total


def sum_str(start: str) -> str:
    """`sum(xs, start)` with a `str` start, which CPython refuses before it reads `xs`."""
    raise TypeError("sum() can't sum strings [use ''.join(seq) instead]")


def min_of[T: Ordered](xs: list[T]) -> T:
    """`min(xs)`, the first item that no later item is less than."""
    if len(xs) == 0:
        raise ValueError("min() iterable argument is empty")
    best = xs[0]
    first = True
    for x in xs:
        if first:
            first = False
        # The compiler takes `min(best, x)` of no object, and T may be a class.
        elif x < best:  # noqa: PLR1730
            best = x
    return best


def max_of[T: Ordered](xs: list[T]) -> T:
    """`max(xs)`, the first item that no later item is greater than."""
    if len(xs) == 0:
        raise ValueError("max() iterable argument is empty")
    best = xs[0]
    first = True
    for x in xs:
        if first:
            first = False
        # The compiler takes `max(best, x)` of no object, and T may be a class.
        elif x > best:  # noqa: PLR1730
            best = x
    return best


def min_key[T, K: Ordered](xs: list[T], key: Callable[[T], K]) -> T:
    """`min(xs, key=key)`, the first item whose key no later key is less than. `key` runs once
    for each item, before the comparison of its result."""
    if len(xs) == 0:
        raise ValueError("min() iterable argument is empty")
    best = xs[0]
    best_key = key(best)
    first = True
    for x in xs:
        if first:
            first = False
            continue
        k = key(x)
        if k < best_key:
            best = x
            best_key = k
    return best


def max_key[T, K: Ordered](xs: list[T], key: Callable[[T], K]) -> T:
    """`max(xs, key=key)`, the first item whose key no later key is greater than."""
    if len(xs) == 0:
        raise ValueError("max() iterable argument is empty")
    best = xs[0]
    best_key = key(best)
    first = True
    for x in xs:
        if first:
            first = False
            continue
        k = key(x)
        if k > best_key:
            best = x
            best_key = k
    return best


def any_of[T](xs: list[T]) -> bool:
    for x in xs:
        if x:
            return True
    return False


def all_of[T](xs: list[T]) -> bool:
    for x in xs:
        if not x:
            return False
    return True
