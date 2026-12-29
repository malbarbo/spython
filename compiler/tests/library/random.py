"""The part of `random` that the tests of CPython in this directory use.

The numbers are the same in each run, so the output of CPython is the one of the compiled program."""


class State:
    def __init__(self) -> None:
        self.value = 1


state = State()


def next_bits() -> int:
    """The next 12 bits of a linear congruential generator."""
    state.value = (state.value * 6364136223846793005 + 1442695040888963407) % 2**64
    return state.value >> 52


def randrange(start: int, stop: int | None = None, step: int = 1) -> int:
    if stop is None:
        start, stop = 0, start
    count = (stop - start + step - 1) // step
    number = next_bits()
    for _ in range(12, count.bit_length(), 12):
        number = number << 12 | next_bits()
    return start + step * (number % count)


def randint(a: int, b: int) -> int:
    return randrange(a, b + 1)


def random() -> float:
    return randrange(0, 4096) / 4096


def choice(seq: str) -> str:
    return seq[randrange(0, len(seq))]


def shuffle(x: list[int]) -> None:
    for i in range(len(x) - 1, 0, -1):
        j = randrange(0, i + 1)
        x[i], x[j] = x[j], x[i]
