MISSING = object()


def f(x: object = MISSING) -> bool:
    return x is MISSING


print(f(), f(1))
