from collections.abc import Callable
from typing import Any, Protocol, TypeVar

# The bound of typeshed also takes a class with `__gt__` alone, and then ty
# refuses the `<` of the bodies.
class LT(Protocol):
    def __lt__(self, other: Any, /) -> bool: ...

_T = TypeVar("_T", bound=LT)
_T_co = TypeVar("_T_co", covariant=True)

# The key of `SupportsGetItem` of typeshed may have any type, so the class of
# an `Enum`, whose keys are names, would be a value of it.
class Items(Protocol[_T_co]):
    def __getitem__(self, i: int, /) -> _T_co: ...

def bisect_left(
    a: Items[_T],
    x: LT,
    lo: int = 0,
    hi: int | None = None,
    *,
    key: Callable[[_T], LT] | None = None,
) -> int: ...
def bisect_right(
    a: Items[_T],
    x: LT,
    lo: int = 0,
    hi: int | None = None,
    *,
    key: Callable[[_T], LT] | None = None,
) -> int: ...

# `MutableSequence` of typeshed: a program has no other than a `list`.
def insort_left(
    a: list[_T],
    x: _T,
    lo: int = 0,
    hi: int | None = None,
    *,
    key: Callable[[_T], LT] | None = None,
) -> None: ...
def insort_right(
    a: list[_T],
    x: _T,
    lo: int = 0,
    hi: int | None = None,
    *,
    key: Callable[[_T], LT] | None = None,
) -> None: ...
