from typing import Callable


def app(f: Callable[[str], int], s: str) -> int:
    return f(s)


print(app(int, "3"))
