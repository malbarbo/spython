class Holder[T]:
    def __init__(self, c: type[T]) -> None:
        self.c = c


print(Holder(int).c is int)
