def f(x: int, a: int = 0, *, k: int) -> int:
    return x + a + k


g = f
print(g(1, k=2))
