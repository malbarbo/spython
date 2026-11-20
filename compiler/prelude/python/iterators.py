"""The iterators of the prelude. A `for` over one of them calls `next`, which gives `True` and the
next item, or `False` past the last one, without an exception."""

from __spython_prelude__.intrinsics import unset


class Iter[T]:
    """The base of every iterator of the prelude. A value of the base holds an iterator of any
    class that extends it, and a call of `next` finds the method of that class."""

    def next(self) -> tuple[bool, T]:
        return False, unset()
