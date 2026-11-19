"""The functions of `math` that need no instruction of their own."""


def isnan(x: float) -> bool:
    # Only NaN differs from itself.
    return x != x  # noqa: PLR0124


def isinf(x: float) -> bool:
    return abs(x) == 1e999


def isfinite(x: float) -> bool:
    return abs(x) < 1e999


def degrees(x: float) -> float:
    # 180 / pi, the factor of CPython.
    return x * 57.29577951308232


def radians(x: float) -> float:
    # pi / 180, the factor of CPython.
    return x * 0.017453292519943295


def isqrt(n: int) -> int:
    if n < 0:
        raise ValueError("isqrt() argument must be nonnegative")
    if n == 0:
        return 0
    # The method of Newton, which goes down to the root from a value that
    # is not below it.
    x = n // 2 + 1
    y = (x + n // x) // 2
    while y < x:
        x = y
        y = (x + n // x) // 2
    return x


def factorial(n: int) -> int:
    if n < 0:
        raise ValueError("factorial() not defined for negative values")
    # CPython raises this error for an `n` above `2^63 - 1`. The greatest
    # factorial that fits in an `int` of spython is `12!`.
    if n > 12:
        raise OverflowError("factorial() argument should not exceed 12")
    result = 1
    while n > 1:
        result = result * n
        n = n - 1
    return result


def frexp(x: float) -> tuple[float, int]:
    """The mantissa `m` and the exponent `e` with `x == m * 2**e`, where `abs(m)` is at least 0.5
    and less than 1, and `(x, 0)` for a zero, an infinity and NaN. A product or a quotient by a
    power of 2 is exact, so `m` keeps every bit of `x`."""
    if x == 0.0 or not isfinite(x):
        return (x, 0)
    m = abs(x)
    e = 0
    # The powers 2, 4, 16, ..., 2**512, whose exponents halve from the last one.
    powers = [2.0]
    for _ in range(9):
        powers.append(powers[-1] * powers[-1])
    k = 512
    for i in range(9, -1, -1):
        p = powers[i]
        while m >= p:
            m /= p
            e += k
        while m * p < 1.0:
            m *= p
            e -= k
        k //= 2
    if m >= 1.0:
        m /= 2.0
        e += 1
    return (-m if x < 0.0 else m, e)


def modf(x: float) -> tuple[float, float]:
    """The fraction and the whole part of `x`, both with the sign of `x`."""
    if x != x or x == 0.0:  # noqa: PLR0124
        return (x, x)
    if x < 0.0:
        fraction, whole = modf(-x)
        return (-fraction, -whole)
    if isinf(x):
        return (0.0, x)
    fraction = x % 1.0
    return (fraction, x - fraction)
