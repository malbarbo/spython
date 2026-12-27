class A:
    pass


def f[T: A](c: type[T], x: object) -> bool:
    return isinstance(x, c)


print(f(A, 1), f(A, A()))
