from typing import NamedTuple


class P[A, B](NamedTuple):
    x: A
    y: B


def f(t: tuple[int, str]) -> str:
    return t[1]


print(f(P(1, "a")))
