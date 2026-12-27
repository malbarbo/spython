def f(t: tuple[int, str] | tuple[str, int]) -> None:
    print(t < t)


f((1, "a"))
