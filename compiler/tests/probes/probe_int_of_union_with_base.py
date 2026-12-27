class Base:
    pass


class A(Base):
    def __int__(self) -> int:
        return 1


class B(Base):
    def __int__(self) -> int:
        return 2


def f(x: A | B) -> int:
    return int(x)


print(f(A()), f(B()))
