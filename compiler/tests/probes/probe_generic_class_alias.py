class C[T]:
    def __init__(self, v: T) -> None:
        self.v = v

    @staticmethod
    def of(x: int) -> int:
        return x + 1


A = C[int]
B = A
print(B.of(1))
