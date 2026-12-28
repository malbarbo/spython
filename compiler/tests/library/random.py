"""The part of `random` that the tests of CPython in this directory use.

The numbers are the same in each run, so the output of CPython is the one of the compiled program."""


class State:
    def __init__(self) -> None:
        self.value = 1


state = State()


def randrange(start: int, stop: int | None = None, step: int = 1) -> int:
    if stop is None:
        start, stop = 0, start
    # The numbers of a linear congruential generator fit in an `int` of 31 bits.
    state.value = (state.value * 1103 + 12345) % 65536
    return start + step * (state.value // 16 % ((stop - start + step - 1) // step))


def random() -> float:
    return randrange(0, 4096) / 4096


def choice(seq: str) -> str:
    return seq[randrange(0, len(seq))]


def shuffle(x: list[int]) -> None:
    for i in range(len(x) - 1, 0, -1):
        j = randrange(0, i + 1)
        x[i], x[j] = x[j], x[i]
