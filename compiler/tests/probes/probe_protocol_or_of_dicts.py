from typing import Protocol


class Or[T](Protocol):
    def __or__(self, other: T, /) -> T: ...


def f[T](a: Or[T], b: T) -> T:
    return a | b


print(f({1: 2}, {3: 4}))
