"""The functions of `math` that need no instruction of their own."""

from __spython_prelude__.intrinsics import Number, type_name
from __spython_prelude__.iterators import Iter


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


def fsum(it: Iter[object]) -> float:
    """`math.fsum(xs)`, as `math_fsum` of CPython 3.13 computes it. The partials are sums that
    stay exact, and only the last step rounds. An infinity or a NaN goes to a sum of its own,
    and a finite sum that overflows raises. The items are `int`, `bool` or `float`."""
    partials: list[float] = []
    n = 0
    special_sum = 0.0
    inf_sum = 0.0
    lo = 0.0
    found, item = it.next()
    while found:
        x = as_float(item)
        xsave = x
        i = 0
        j = 0
        while j < n:
            y = partials[j]
            if abs(x) < abs(y):
                x, y = y, x
            hi = x + y
            lo = y - (hi - x)
            if lo != 0.0:
                partials[i] = lo
                i += 1
            x = hi
            j += 1
        n = i
        if x != 0.0:
            if not isfinite(x):
                # The partials are finite, so a finite item gives an infinity by an overflow.
                if isfinite(xsave):
                    raise OverflowError("intermediate overflow in fsum")
                if isinf(xsave):
                    inf_sum += xsave
                special_sum += xsave
                n = 0
            else:
                if n < len(partials):
                    partials[n] = x
                else:
                    partials.append(x)
                n += 1
        found, item = it.next()
    if special_sum != 0.0:
        if isnan(inf_sum):
            raise ValueError("-inf + inf in fsum")
        return special_sum
    hi = 0.0
    if n > 0:
        n -= 1
        hi = partials[n]
        # Adds the partials from the greatest one down, and stops at the first inexact sum.
        while n > 0:
            x = hi
            n -= 1
            y = partials[n]
            hi = x + y
            lo = y - (hi - x)
            if lo != 0.0:
                break
        # Rounds half to even across the partials that are left, so that
        # `fsum([1e-16, 1, 1e16])` rounds up to `1e16 + 2`.
        if n > 0 and (
            (lo < 0.0 and partials[n - 1] < 0.0) or (lo > 0.0 and partials[n - 1] > 0.0)
        ):
            y = lo * 2.0
            x = hi + y
            if y == x - hi:
                hi = x
    return hi


def prod(it: Iter[object], start: Number) -> Number:
    """`math.prod(xs, start=start)` of numbers, the product of `start` and the items from the
    left. The product stays an `int` while the items are `int` or `bool`, and the first `float`
    turns it into a `float`. An empty `xs` gives `start` itself. The items are `object`, since `Iter[Number]` gives items of type
    `float` alone."""
    found, x = it.next()
    if not found:
        return start
    n = 1
    total = 1.0
    if isinstance(start, int):
        n = start
        exact = True
    else:
        total = start
        exact = False
    while found:
        if isinstance(x, float):
            if exact:
                exact = False
                total = n * x
            else:
                total *= x
        elif isinstance(x, int):
            if exact:
                n = n * x
            else:
                total *= x
        found, x = it.next()
    if exact:
        return n
    return total


def as_float(x: object) -> float:
    """`x`, an `int`, a `bool` or a `float`, as a `float`."""
    if isinstance(x, float):
        return x
    if isinstance(x, int):
        return float(x)
    raise TypeError("must be real number, not " + type_name(x))
