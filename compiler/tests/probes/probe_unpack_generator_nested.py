from typing import Iterator


def g() -> Iterator[int]:
    yield 1
    yield 2


(p, q), r = (g(), 3)
print(p, q, r)
for a, b in [g()]:
    print(a, b)
