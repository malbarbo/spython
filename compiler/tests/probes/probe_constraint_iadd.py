def f[T: (int, list[int])](a: T, b: T) -> T:
    a += b
    return a


print(f(1, 2), f([1], [2]))
