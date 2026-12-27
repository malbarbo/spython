from typing import Protocol, Self, overload


class Add(Protocol):
    def __add__(self, other: Self, /) -> Self: ...


@overload
def add(a: float, b: float) -> float: ...
@overload
def add[T: Add](a: T, b: T) -> T: ...
def add[T: Add](a: T, b: T) -> T:
    return a + b


print(add(1.5, 2.5))
