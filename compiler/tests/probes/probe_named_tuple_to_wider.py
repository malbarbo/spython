from typing import NamedTuple


class P(NamedTuple):
    x: int
    y: int


def f(t: tuple[int | str, int]) -> int:
    return len(t)


def g(t: tuple[int, int]) -> int:
    return f(t)


print(g(P(1, 2)), g((1, 2)))
