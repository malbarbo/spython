from typing import NamedTuple


class P(NamedTuple):
    x: bool
    y: int


def f(v: tuple[int, int] | int) -> None:
    if isinstance(v, tuple):
        print(isinstance(v, P), type(v).__name__)


f(P(True, 2))
