"""The functions of `math` that need no instruction of their own."""

from __spython_prelude__.intrinsics import Number, fma, sqrt, type_name
from __spython_prelude__.iterators import Iter
from __spython_prelude__.list import items_of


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


class Fsum:
    """The state of `math.fsum`, as `math_fsum` of CPython 3.13 keeps it. The partials are sums
    that stay exact, and only the last step rounds. An infinity or a NaN goes to a sum of its own,
    and a finite sum that overflows stops the sum."""

    partials: list[float]
    n: int
    special_sum: float
    inf_sum: float
    overflow: bool

    def __init__(self) -> None:
        self.partials = []
        self.n = 0
        self.special_sum = 0.0
        self.inf_sum = 0.0
        self.overflow = False


def fsum_new() -> Fsum:
    """A new state of `math.fsum`, for the values of a generator."""
    return Fsum()


def fsum_add(s: Fsum, item: object) -> bool:
    """Adds `item`, an `int`, a `bool` or a `float`, to the sum of `s`. Returns `False` when the
    finite sum overflows, which ends the sum, and `True` otherwise."""
    partials = s.partials
    n = s.n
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
                s.overflow = True
                return False
            if isinf(xsave):
                s.inf_sum += xsave
            s.special_sum += xsave
            n = 0
        else:
            if n < len(partials):
                partials[n] = x
            else:
                partials.append(x)
            n += 1
    s.n = n
    return True


def fsum_total(s: Fsum) -> float:
    """The `float` of the sum of `s`, which raises as `math.fsum` does."""
    if s.overflow:
        raise OverflowError("intermediate overflow in fsum")
    partials = s.partials
    n = s.n
    if s.special_sum != 0.0:
        if isnan(s.inf_sum):
            raise ValueError("-inf + inf in fsum")
        return s.special_sum
    hi = 0.0
    lo = 0.0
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


def fsum(it: Iter[object]) -> float:
    """`math.fsum(xs)`, which takes the items one at a time and stops at an overflow."""
    s = Fsum()
    found, item = it.next()
    while found and fsum_add(s, item):
        found, item = it.next()
    return fsum_total(s)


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


def sumprod(p: Iter[object], q: Iter[object]) -> Number:
    """`math.sumprod(p, q)` of numbers, as `math_sumprod_impl` of CPython 3.13 computes it. A
    first run of pairs of `int`s goes to an `int` sum. Then a run of pairs with a `float` and a
    number goes to a sum of triple length, until a pair of another kind or a sum that is not
    finite. Each pair after that adds its product to the total in the plain way. Each step takes
    an item from `p` and then one from `q`, and raises when one of them has ended alone. The
    total is `n` while it is `exact`, and `total` after it turns into a `float`."""
    n = 0
    total = 0.0
    exact = True
    int_path = True
    int_total = 0
    int_in_use = False
    flt_path = True
    hi = 0.0
    lo = 0.0
    tiny = 0.0
    flt_in_use = False
    while True:
        p_found, x = p.next()
        q_found, y = q.next()
        if p_found != q_found:
            raise ValueError("Inputs are not the same length")
        finished = not p_found
        if int_path:
            # A `bool` takes the plain way, as it is not exactly an `int`.
            if (
                not finished
                and not isinstance(x, bool)
                and not isinstance(y, bool)
                and not isinstance(x, float)
                and not isinstance(y, float)
            ):
                int_total = int_total + as_int(x) * as_int(y)
                int_in_use = True
                continue
            int_path = False
            if int_in_use:
                if exact:
                    n = n + int_total
                else:
                    total += int_total
                int_in_use = False
        if flt_path:
            if not finished and (isinstance(x, float) or isinstance(y, float)):
                new_hi, new_lo, new_tiny = tl_fma(
                    as_float(x), as_float(y), hi, lo, tiny
                )
                if isfinite(new_hi):
                    hi, lo, tiny = new_hi, new_lo, new_tiny
                    flt_in_use = True
                    continue
            flt_path = False
            if flt_in_use:
                last_hi, last_lo = two_sum(lo, hi)
                term = tiny + last_lo + last_hi
                if exact:
                    exact = False
                    total = n + term
                else:
                    total += term
                flt_in_use = False
        if finished:
            if exact:
                return n
            return total
        if isinstance(x, float) or isinstance(y, float):
            term = as_float(x) * as_float(y)
            if exact:
                exact = False
                total = n + term
            else:
                total += term
        elif exact:
            n = n + as_int(x) * as_int(y)
        else:
            total += as_int(x) * as_int(y)


def tl_fma(
    x: float, y: float, hi: float, lo: float, tiny: float
) -> tuple[float, float, float]:
    """The sum of `x * y` and the triple length sum `hi + lo + tiny`, as `tl_fma` of CPython."""
    z = x * y
    zz = fma(x, y, -z)
    sm_hi, sm_lo = two_sum(hi, z)
    r1_hi, r1_lo = two_sum(lo, zz)
    r2_hi, r2_lo = two_sum(r1_hi, sm_lo)
    return sm_hi, r2_hi, tiny + r1_lo + r2_lo


def two_sum(a: float, b: float) -> tuple[float, float]:
    """`a + b` and its rounding error, as `dl_sum` of CPython."""
    x = a + b
    z = x - a
    return x, (a - (x - z)) + (b - z)


def as_int(x: object) -> int:
    """`x`, an `int` or a `bool`, as an `int`."""
    if isinstance(x, float):
        raise TypeError("must be an int, not float")
    if isinstance(x, int):
        return x
    raise TypeError("must be an int, not " + type_name(x))


def dist(p: Iter[object], q: Iter[object]) -> float:
    """`math.dist(p, q)` of two iterables of numbers, as `math_dist_impl` of CPython computes it.
    It takes every item of `p` and then every item of `q`, as `PySequence_Tuple` does."""
    ps = items_of(p)
    qs = items_of(q)
    n = len(qs)
    if len(ps) != n:
        raise ValueError("both points must have the same number of dimensions")
    diffs = [0.0] * n
    largest = 0.0
    found_nan = False
    i = 0
    while i < n:
        x = abs(as_float(ps[i]) - as_float(qs[i]))
        diffs[i] = x
        found_nan = found_nan or isnan(x)
        largest = max(largest, x)
        i += 1
    return vector_norm(diffs, largest, found_nan)


def hypot(coordinates: list[float]) -> float:
    """`math.hypot` of `coordinates`, as `math_hypot` of CPython computes it. The list takes the
    absolute values."""
    largest = 0.0
    found_nan = False
    n = len(coordinates)
    i = 0
    while i < n:
        x = abs(coordinates[i])
        coordinates[i] = x
        found_nan = found_nan or isnan(x)
        largest = max(largest, x)
        i += 1
    return vector_norm(coordinates, largest, found_nan)


def vector_norm(vec: list[float], largest: float, found_nan: bool) -> float:
    """The norm of `vec`, whose values are not negative and at most `largest`, as `vector_norm`
    of CPython computes it. The squares and their sum keep twice the bits of a `float`. An infinity
    wins over a NaN."""
    if isinf(largest):
        return largest
    if found_nan:
        # The NaN of CPython has no sign.
        return abs(1e999 - 1e999)
    n = len(vec)
    if largest == 0.0 or n <= 1:
        return largest
    _, max_e = frexp(largest)
    # The norm of `vec` is `unit` times the norm of the values in `vec`.
    unit = 1.0
    # The least positive normal `float`, `2.0**-1022`.
    min_normal = 2.2250738585072014e-308
    if max_e < -1023:
        # `2.0**-max_e` would overflow, so the subnormals become normal first.
        i = 0
        while i < n:
            vec[i] = vec[i] / min_normal
            i += 1
        unit = min_normal
        _, max_e = frexp(largest / min_normal)
    # The scale puts `largest` in `0.5..1`, and no bit is lost.
    scale = 2.0**-max_e
    # The sum starts at 1, above every square, so the sum of two values holds. The 1 comes out
    # at the end.
    csum = 1.0
    frac1 = 0.0
    frac2 = 0.0
    i = 0
    while i < n:
        x = vec[i] * scale
        i += 1
        hi = x * x
        lo = fma(x, x, -hi)
        total = csum + hi
        frac1 += lo
        frac2 += (csum - total) + hi
        csum = total
    h = sqrt(csum - 1.0 + (frac1 + frac2))
    # One step of Newton corrects the square root of the rounded sum.
    hi = -h * h
    lo = fma(-h, h, -hi)
    total = csum + hi
    frac1 += lo
    frac2 += (csum - total) + hi
    csum = total
    x = csum - 1.0 + (frac1 + frac2)
    h += x / (2.0 * h)
    return unit * (h / scale)


def as_float(x: object) -> float:
    """`x`, an `int`, a `bool` or a `float`, as a `float`."""
    if isinstance(x, float):
        return x
    if isinstance(x, int):
        return float(x)
    raise TypeError("must be real number, not " + type_name(x))
