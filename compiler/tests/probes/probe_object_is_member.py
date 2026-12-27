from enum import Enum


class Cor(Enum):
    RED = 1


def f(o: object) -> bool:
    return o is Cor.RED


print(f(1), f(Cor.RED))
