def f[T](c: type[T]) -> T:
    return c()


print(f(int), repr(f(str)))
