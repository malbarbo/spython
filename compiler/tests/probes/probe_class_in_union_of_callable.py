from typing import Callable


def g(f: Callable[[str], int] | None) -> int:
    return 0 if f is None else f("3")


print(g(int))
