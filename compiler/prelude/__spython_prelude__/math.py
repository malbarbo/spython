"""The functions of `math` that need no instruction of their own."""

from __spython_prelude__.big import (
    BigInt,
    Integer,
    absolute,
    big_float,
    float_of,
    left_shift,
    plain_int,
    scaled,
    times_power,
)
from __spython_prelude__.int import bit_length
from __spython_prelude__.integer import (
    below,
    minus,
    plus,
    quotient,
    rest,
    same_int,
    times,
)
from __spython_prelude__.intrinsics import (
    Number,
    as_int,
    float_log,
    float_log2,
    float_log10,
    fma,
    is_int_member,
    kind_of,
    sqrt,
    type_name,
)
from __spython_prelude__.iterators import Iter
from __spython_prelude__.sizes import is_long


def isnan(x: float) -> bool:
    return x != x  # noqa: PLR0124 -- only NaN differs from itself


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


def isqrt(n: Integer) -> Integer:
    if below(n, 0):
        raise ValueError("isqrt() argument must be nonnegative")
    if isinstance(n, int):
        # A `float` holds `n` and tells its root apart from the next whole number.
        return int(sqrt(float(n)))
    # The method of Newton, which goes down to the root from a value that is not below it.
    x = left_shift(1, (bit_length(n) + 1) // 2)
    y = quotient(plus(x, quotient(n, x)), 2)
    while below(y, x):
        x = y
        y = quotient(plus(x, quotient(n, x)), 2)
    return x


def gcd(a: Integer, b: Integer) -> Integer:
    """The greatest divisor of `a` and `b`, by the algorithm of Euclid."""
    while isinstance(a, BigInt) or isinstance(b, BigInt):
        if same_int(b, 0):
            return absolute(a)
        r = rest(a, b)
        a = b
        b = r
    return absolute(small_gcd(as_int(a), as_int(b)))


def small_gcd(a: int, b: int) -> int:
    """`gcd` of two small `int`s, or its opposite."""
    while b != 0:
        r = a % b
        a = b
        b = r
    return a


def lcm(a: Integer, b: Integer) -> Integer:
    """The least number that `a` and `b` divide."""
    if same_int(a, 0) or same_int(b, 0):
        return 0
    return absolute(times(quotient(a, gcd(a, b)), b))


def factorial(n: Integer) -> Integer:
    if below(n, 0):
        raise ValueError("factorial() not defined for negative values")
    if not is_long(n):
        raise OverflowError(
            "factorial() argument should not exceed 9223372036854775807"
        )
    return falling(n, small_count(n))


def perm(n: Integer, k: Integer) -> Integer:
    check_natural(n, k)
    if below(n, k):
        return 0
    if not is_long(k):
        raise OverflowError("k must not exceed 9223372036854775807")
    return falling(n, small_count(k))


def comb(n: Integer, k: Integer) -> Integer:
    check_natural(n, k)
    other = minus(n, k)
    if below(other, 0):
        return 0
    if below(other, k):
        k = other
    if not is_long(k):
        raise OverflowError("min(n - k, k) must not exceed 9223372036854775807")
    count = small_count(k)
    result: Integer = 1
    i = 0
    while i < count:
        # `comb(n, i + 1)`, so the division has no rest.
        result = quotient(times(result, minus(n, i)), i + 1)
        i += 1
    return result


def check_natural(n: Integer, k: Integer) -> None:
    if below(n, 0):
        raise ValueError("n must be a non-negative integer")
    if below(k, 0):
        raise ValueError("k must be a non-negative integer")


def small_count(k: Integer) -> int:
    """`k`, a count of factors. The product of 2^30 factors or more does not fit in the memory."""
    if isinstance(k, int):
        return k
    raise MemoryError()


def falling(n: Integer, k: int) -> Integer:
    """The product of the `k` numbers from `n` down, by the products of two halves, so that the
    large products are few."""
    if k > 8:
        half = k // 2
        return times(falling(n, half), falling(minus(n, half), k - half))
    result: Integer = 1
    i = 0
    while i < k:
        result = times(result, minus(n, i))
        i += 1
    return result


def log(x: Number) -> float:
    if isinstance(x, int):
        return float_log(float(x))
    if isinstance(x, BigInt):
        m, e = log_parts(x)
        return float_log(m) + float_log(2.0) * float(e)
    return float_log(x)


def log2(x: Number) -> float:
    if isinstance(x, int):
        return float_log2(float(x))
    if isinstance(x, BigInt):
        m, e = log_parts(x)
        return float_log2(m) + float_log2(2.0) * float(e)
    return float_log2(x)


def log10(x: Number) -> float:
    if isinstance(x, int):
        return float_log10(float(x))
    if isinstance(x, BigInt):
        m, e = log_parts(x)
        return float_log10(m) + float_log10(2.0) * float(e)
    return float_log10(x)


def log_parts(x: BigInt) -> tuple[float, int]:
    """`x` as a `float` times 2 to an `int`, which is 0 when a `float` holds `x`. Otherwise the
    `float` is at least 0.5 and less than 1, as `_PyLong_Frexp` of CPython gives it."""
    if x.negative:
        raise ValueError("math domain error")
    top, k = scaled(x.digits)
    value = times_power(top, k)
    if isfinite(value):
        return value, 0
    m = times_power(top, -55)
    if m == 1.0:
        return 0.5, k + 56
    return m, k + 55


# The powers 2, 4, 16, ..., 2**512, whose exponents halve from the last one.
POWERS = [
    2.0,
    4.0,
    16.0,
    256.0,
    65536.0,
    2.0**32,
    2.0**64,
    2.0**128,
    2.0**256,
    2.0**512,
]


def frexp(x: float) -> tuple[float, int]:
    """The mantissa `m` and the exponent `e` with `x == m * 2**e`, where `abs(m)` is at least 0.5
    and less than 1, and `(x, 0)` for a zero, an infinity and NaN. A product or a quotient by a
    power of 2 is exact, so `m` keeps every bit of `x`."""
    if x == 0.0 or not isfinite(x):
        return (x, 0)
    m = abs(x)
    e = 0
    k = 512
    for i in range(9, -1, -1):
        p = POWERS[i]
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
    if x != x or x == 0.0:  # noqa: PLR0124 -- only NaN differs from itself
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
    and a finite sum that overflows raises an `OverflowError`."""

    partials: list[float]
    n: int
    special_sum: float
    inf_sum: float

    def __init__(self) -> None:
        self.partials = []
        self.n = 0
        self.special_sum = 0.0
        self.inf_sum = 0.0


def fsum_add(s: Fsum, item: object) -> None:
    """Adds `item`, an `int`, a `bool` or a `float`, to the sum of `s`."""
    partials = s.partials
    n = s.n
    x = float_or_raise(item)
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


def fsum_total(s: Fsum) -> float:
    """The `float` of the sum of `s`, which raises as `math.fsum` does."""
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
    """`math.fsum(xs)`, which takes the items one at a time."""
    s = Fsum()
    found, item = it.next()
    while found:
        fsum_add(s, item)
        found, item = it.next()
    return fsum_total(s)


def prod(it: Iter[object], start: Number) -> Number:
    """`math.prod(xs, start=start)` of numbers, the product of `start` and the items from the
    left. The product stays an `int` while the items are `int` or `bool`, and the first `float`
    turns it into a `float`. An empty `xs` gives `start` itself. The items are `object`, since
    `Iter[Number]` gives items of type `float` alone."""
    found, x = it.next()
    if not found:
        return start
    n: Integer = 1
    total = 1.0
    exact = not isinstance(start, float)
    if isinstance(start, float):
        total = start
    else:
        n = plain_int(start)
    while found:
        if isinstance(x, float):
            if exact:
                exact = False
                total = float_of(n)
            total *= x
        elif exact:
            n = times(n, int_or_raise(x))
        else:
            total *= float_or_raise(x)
        found, x = it.next()
    if exact:
        return n
    return total


def sumprod(p: Iter[object], q: Iter[object]) -> Number:
    """`math.sumprod(p, q)` of numbers, as `math_sumprod_impl` of CPython 3.13 computes it. A
    first run of pairs of `int`s that stay in 64 bits goes to an `int` sum. Then a run of pairs
    with a `float` and a number goes to a sum of triple length, until a pair of another kind or a
    sum that is not finite. Each pair after that adds its product to the total in the plain way.
    Each step takes an item from `p` and then one from `q`, and raises when one of them has ended
    alone. The total is `n` while it is `exact`, and `total` after it turns into a `float`."""
    n: Integer = 0
    total = 0.0
    exact = True
    int_path = True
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
            if not finished and is_plain_int(x) and is_plain_int(y):
                a = int_or_raise(x)
                b = int_or_raise(y)
                product = times(a, b)
                new_n = plus(n, product)
                if is_long(a) and is_long(b) and is_long(product) and is_long(new_n):
                    n = new_n
                    continue
            int_path = False
        if flt_path:
            if not finished and is_pair_of_float(x, y):
                new_hi, new_lo, new_tiny = tl_fma(
                    float_or_raise(x), float_or_raise(y), hi, lo, tiny
                )
                if isfinite(new_hi):
                    hi, lo, tiny = new_hi, new_lo, new_tiny
                    flt_in_use = True
                    continue
            flt_path = False
            if flt_in_use:
                last_hi, last_lo = two_sum(lo, hi)
                exact = False
                total = float_of(n) + (tiny + last_lo + last_hi)
        if finished:
            if exact:
                return n
            return total
        if isinstance(x, float) or isinstance(y, float):
            term = float_or_raise(x) * float_or_raise(y)
            if exact:
                exact = False
                total = float_of(n)
            total += term
        else:
            product = times(int_or_raise(x), int_or_raise(y))
            if exact:
                n = plus(n, product)
            else:
                total += float_of(product)


def is_plain_int(x: object) -> bool:
    """Returns `True` if `x` is an `int`, `False` for a `bool`, a member of an `IntEnum` and any
    other value."""
    return isinstance(x, BigInt) or (kind_of(x) == 2 and not is_int_member(x))


def is_pair_of_float(x: object, y: object) -> bool:
    """Returns `True` if one of the two is a `float` and none is a member of an `IntEnum`, `False`
    otherwise."""
    if isinstance(x, float):
        return not is_int_member(y)
    return isinstance(y, float) and not is_int_member(x)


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


def int_or_raise(x: object) -> Integer:
    """`x`, an `int` or a `bool`, as an `int`."""
    if isinstance(x, float):
        raise TypeError("must be an int, not float")
    if isinstance(x, int):
        return x
    if isinstance(x, BigInt):
        return x
    raise TypeError("must be an int, not " + type_name(x))


def dist(ps: list[object], qs: list[object]) -> float:
    """`math.dist(p, q)` of the items of two iterables of numbers, as `math_dist_impl` of CPython
    computes it."""
    n = len(qs)
    if len(ps) != n:
        raise ValueError("both points must have the same number of dimensions")
    diffs = [0.0] * n
    largest = 0.0
    found_nan = False
    i = 0
    while i < n:
        x = abs(float_or_raise(ps[i]) - float_or_raise(qs[i]))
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


def float_or_raise(x: object) -> float:
    """`x`, an `int`, a `bool` or a `float`, as a `float`."""
    if isinstance(x, float):
        return x
    if isinstance(x, int):
        return float(x)
    if isinstance(x, BigInt):
        return big_float(x)
    raise TypeError("must be real number, not " + type_name(x))
