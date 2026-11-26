"""The builtins that consume a list: `sum`, `min`, `max`, `any` and `all`. Each one reads the
length of the list at each turn, as the iterator of a list does."""

# The checker of spython takes `Callable` from `typing` alone.
from typing import Callable  # noqa: UP035

from __spython_prelude__.intrinsics import Number, Ordered
from __spython_prelude__.math import isfinite


def sum_numbers(xs: list[Number], start: Number) -> Number:
    """`sum(xs, start)` of a list of numbers, as in CPython 3.12. The sum stays an `int` while
    the items are `int` or `bool`. The first `float` turns it into a `float`, and from there each
    `float` goes in with the compensation of Neumaier, and each `int` goes in without it."""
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
