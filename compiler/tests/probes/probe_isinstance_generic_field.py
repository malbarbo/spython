class Box[T]:
    def __init__(self, v: T) -> None:
        self.v = v


def f(r: Box[Box[int]] | Box[int] | int) -> None:
    if isinstance(r, Box):
        print(type(r.v).__name__)


f(Box(1))
f(Box(Box(1)))
