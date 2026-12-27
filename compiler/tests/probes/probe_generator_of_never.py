from typing import NoReturn


def boom() -> NoReturn:
    raise ValueError("boom")


xs = [1]
print(sum(1 for _ in (boom() for x in xs)))
