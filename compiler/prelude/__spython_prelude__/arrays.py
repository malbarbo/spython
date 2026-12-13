"""The arrays of the prelude, which hold the items of a `list`, the table of a `dict` and of a
`set`, and their entries."""

from __spython_prelude__.intrinsics import (
    Array,
    array_copy,
    array_get,
    array_len,
    array_new,
    array_set,
)


def copied[T](a: Array[T]) -> Array[T]:
    """A new array with the items of `a`."""
    return resized(a, array_len(a))


def resized[T](a: Array[T], length: int) -> Array[T]:
    """A new array of `length` items, the first of them the items of `a` that fit."""
    b: Array[T] = array_new(length)
    array_copy(b, 0, a, 0, min(length, array_len(a)))
    return b


def reverse_items[T](xs: Array[T], lo: int, n: int) -> None:
    """Reverses the `n` items of `xs` at `lo`."""
    i = lo
    j = lo + n - 1
    while i < j:
        x = array_get(xs, i)
        array_set(xs, i, array_get(xs, j))
        array_set(xs, j, x)
        i += 1
        j -= 1
