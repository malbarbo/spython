def f[T](x: T) -> str:
    if isinstance(x, int):
        return str(x + 1)
    return "no"


print(f(1), f("a"))
