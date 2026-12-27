def f[T](c: type[T], x: object) -> bool:
    return isinstance(x, c)


print(f(int, 1), f(str, 1))
