def g(d: dict[str, object]) -> None:
    for k in d:
        print(k.upper())


def f(o: object) -> None:
    if isinstance(o, dict):
        g(o)


f({1: 1})
