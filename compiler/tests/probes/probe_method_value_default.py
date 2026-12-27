class Point:
    def __init__(self) -> None:
        self.x = 0

    def move(self, x: int) -> int:
        return self.x + x

    def back(self, x: int = 2) -> int:
        return self.x - x


p = Point()
m = p.back
print(m(), m(1))
