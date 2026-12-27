def f(t: tuple[int, str] | tuple[str, int]) -> None:
    print(t[0], t[-1])


f((1, "a"))
f(("a", 1))
