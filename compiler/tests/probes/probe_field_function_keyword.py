from typing import Callable


def f(x: int) -> int:
    return x


class Op:
    def __init__(self) -> None:
        self.op = f


print(Op().op(x=1))
