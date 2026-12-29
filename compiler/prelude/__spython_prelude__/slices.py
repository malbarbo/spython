"""The bounds of a slice of a `str` or of a list, as CPython adjusts them."""

from __spython_prelude__.big import Integer
from __spython_prelude__.sizes import bound as small_bound


def slice_start(start: Integer | None, n: int) -> int:
    """The first index of a slice of a sequence of length `n`, as CPython adjusts it."""
    if start is None:
        return 0
    i = small_bound(start)
    if i < 0:
        return max(i + n, 0)
    return i


def slice_end(end: Integer | None, n: int) -> int:
    """The index after the last of a slice of a sequence of length `n`, as CPython adjusts it."""
    if end is None:
        return n
    i = small_bound(end)
    if i < 0:
        return max(i + n, 0)
    return min(i, n)


def step_bound(bound: Integer | None, n: int, negative: bool, missing: int) -> int:
    """A bound of a slice with a step of the sign that `negative` says, in a sequence of length
    `n`."""
    if bound is None:
        return missing
    i = small_bound(bound)
    if i < 0:
        i += n
        if i < 0:
            if negative:
                return -1
            return 0
    elif i >= n:
        if negative:
            return n - 1
        return n
    return i


def step_of(step: Integer | None) -> int:
    """The step of a slice, 1 when it is missing."""
    if step is None:
        return 1
    k = small_bound(step)
    if k == 0:
        raise ValueError("slice step cannot be zero")
    return k


def step_start(start: Integer | None, n: int, k: int) -> int:
    """The first index of a slice with the step `k` of a sequence of length `n`."""
    return step_bound(start, n, k < 0, n - 1 if k < 0 else 0)


def step_count(first: int, stop: Integer | None, n: int, k: int) -> int:
    """The number of items of a slice with the step `k` of a sequence of length `n`, from the
    index `first`."""
    if k < 0:
        last = step_bound(stop, n, True, -1)
        if last < first:
            return (last - first + 1) // k + 1
    else:
        last = step_bound(stop, n, False, n)
        if first < last:
            return (last - first - 1) // k + 1
    return 0
