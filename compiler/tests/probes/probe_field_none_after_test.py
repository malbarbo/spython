class C:
    def __init__(self) -> None:
        self.xs: list[int] | None = [1]

    def clear(self) -> int:
        self.xs = None
        return 1


c = C()
if c.xs is not None:
    c.clear()
    c.xs += [1]
