"""The builtins that consume an iterable: `sum`, `min`, `max`, `any` and `all`. Each one takes
the items from an iterator as it needs them, as CPython does."""

# The checker of spython takes `Callable` from `typing` alone.
from typing import Callable

from __spython_prelude__.big import BigInt, stop_big
from __spython_prelude__.intrinsics import Number, Ordered
from __spython_prelude__.iterators import Iter
from __spython_prelude__.math import isfinite


def sum_numbers(it: Iter[object], start: Number) -> Number:
    """`sum(xs, start)` of numbers, as in CPython 3.12. The sum stays an `int` while the items
    are `int` or `bool`. The first `float` turns it into a `float`, and from there each `float`
    goes in with the compensation of Neumaier, and each `int` goes in without it. The items are
    `object`, since `Iter[Number]` gives items of type `float` alone."""
    found, x = it.next()
    # CPython gives back `start` itself, which may be a member of an `IntEnum`.
    if not found:
        return start
    n = 0
    total = 0.0
    if isinstance(start, int):
        n = start
        exact = True
    elif isinstance(start, BigInt):
        stop_big()
    else:
        total = start
        exact = False
    c = 0.0
    while found:
        if isinstance(x, float):
            if exact:
                exact = False
                total = n + x
            else:
                t = total + x
                if abs(total) >= abs(x):
                    c += (total - t) + x
                else:
                    c += (x - t) + total
                total = t
        elif isinstance(x, int):
            if exact:
                n = n + x
            else:
                total += x
        elif isinstance(x, BigInt):
            stop_big()
        found, x = it.next()
    if exact:
        return n
    if c != 0.0 and isfinite(c):
        total += c
    return total


def sum_lists[T](it: Iter[list[T]], start: list[T]) -> list[T]:
    """`sum(xs, start)` of lists, which makes a new list at each step, and gives back `start`
    itself when `it` gives no list."""
    total = start
    found, x = it.next()
    while found:
        total = total + x
        found, x = it.next()
    return total


def sum_str(start: str) -> str:
    """`sum(xs, start)` with a `str` start, which CPython refuses before it reads `xs`."""
    raise TypeError("sum() can't sum strings [use ''.join(seq) instead]")


def min_of[T: Ordered](it: Iter[T]) -> T:
    """`min(xs)`, the first item that no later item is less than."""
    found, first = it.next()
    if not found:
        raise ValueError("min() iterable argument is empty")
    return min_of_from(it, first)


def min_of_from[T: Ordered](it: Iter[T], best: T) -> T:
    """`min(xs)` where `best` is the first item of `xs` and `it` gives the others."""
    found, x = it.next()
    while found:
        if x < best:  # noqa: PLR1730 -- the compiler takes `min` of no object, and T may be a class
            best = x
        found, x = it.next()
    return best


def max_of[T: Ordered](it: Iter[T]) -> T:
    """`max(xs)`, the first item that no later item is greater than."""
    found, first = it.next()
    if not found:
        raise ValueError("max() iterable argument is empty")
    return max_of_from(it, first)


def max_of_from[T: Ordered](it: Iter[T], best: T) -> T:
    """`max(xs)` where `best` is the first item of `xs` and `it` gives the others."""
    found, x = it.next()
    while found:
        if x > best:  # noqa: PLR1730 -- the compiler takes `max` of no object, and T may be a class
            best = x
        found, x = it.next()
    return best


def min_key[T, K: Ordered](it: Iter[T], key: Callable[[T], K]) -> T:
    """`min(xs, key=key)`, the first item whose key no later key is less than. `key` runs once
    for each item, before the comparison of its result."""
    found, first = it.next()
    if not found:
        raise ValueError("min() iterable argument is empty")
    return min_key_from(it, first, key)


def min_key_from[T, K: Ordered](it: Iter[T], best: T, key: Callable[[T], K]) -> T:
    """`min(xs, key=key)` where `best` is the first item of `xs` and `it` gives the others."""
    best_key = key(best)
    found, x = it.next()
    while found:
        k = key(x)
        if k < best_key:
            best = x
            best_key = k
        found, x = it.next()
    return best


def max_key[T, K: Ordered](it: Iter[T], key: Callable[[T], K]) -> T:
    """`max(xs, key=key)`, the first item whose key no later key is greater than."""
    found, first = it.next()
    if not found:
        raise ValueError("max() iterable argument is empty")
    return max_key_from(it, first, key)


def max_key_from[T, K: Ordered](it: Iter[T], best: T, key: Callable[[T], K]) -> T:
    """`max(xs, key=key)` where `best` is the first item of `xs` and `it` gives the others."""
    best_key = key(best)
    found, x = it.next()
    while found:
        k = key(x)
        if k > best_key:
            best = x
            best_key = k
        found, x = it.next()
    return best


def any_of[T](it: Iter[T]) -> bool:
    found, x = it.next()
    while found:
        if x:
            return True
        found, x = it.next()
    return False


def all_of[T](it: Iter[T]) -> bool:
    found, x = it.next()
    while found:
        if not x:
            return False
        found, x = it.next()
    return True
