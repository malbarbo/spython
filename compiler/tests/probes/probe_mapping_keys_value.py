from typing import Mapping


def f(d: Mapping[str, int]) -> int:
    m = d.keys
    return len(m())


print(f({"a": 1}))
