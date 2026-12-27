from typing import Callable

fs: list[Callable[[str], int]] = [int]
for f in fs:
    print(f("3"))
