from typing import TypedDict, Unpack


class K(TypedDict):
    a: int


def f(**kwargs: Unpack[K]) -> int:
    return kwargs["a"]


print(f(a=1))
