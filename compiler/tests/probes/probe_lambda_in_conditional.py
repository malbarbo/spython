from typing import Callable


def f(p: Callable[[str], bool]) -> str:
    return str(p(" "))


c = True
print(f(p=lambda s: s.isspace()) if c else "")
