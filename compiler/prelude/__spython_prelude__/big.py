"""An `int` that does not fit in 31 bits. An `int` of the program is an `int` of the prelude when it
fits, and only then, and a `BigInt` otherwise, so one value has one form."""

from typing import NoReturn, final

from __spython_prelude__.intrinsics import (
    I64,
    Array,
    array_copy,
    array_get,
    array_len,
    array_new,
    array_set,
    as_bool,
    as_float,
    as_int,
    builder_done,
    builder_new,
    hash_of,
    i64,
    i64_int,
    i64_shr_u,
    kind_of,
    mul_mod,
    nearest,
)

type Integer = int | BigInt
"""An `int` of the program."""


@final
class BigInt:
    """An `int` outside 31 bits, as its sign and the digits of its absolute value in the base 2^15,
    the least first. The last digit is not 0."""

    negative: bool
    digits: Array[int]

    def __init__(self, negative: bool, digits: Array[int]) -> None:
        self.negative = negative
        self.digits = digits

    def type_name(self) -> str:
        return "int"

    def __repr__(self) -> str:
        return text(self)

    def hash(self) -> I64:
        """The rest of the division by 2^61 - 1, with the sign, as `long_hash` of CPython gives it.
        The rest needs no division, since 2^61 is 1 there."""
        prime = i64(2305843009213693951)
        h = i64(0)
        i = array_len(self.digits) - 1
        while i >= 0:
            high = i64_shr_u(h, i64(46))
            h = ((h << i64(15)) & prime) + high + i64(array_get(self.digits, i))
            i -= 1
        h = (h & prime) + i64_shr_u(h, i64(61))
        if h == prime:
            h = i64(0)
        if self.negative:
            h = negated(h)
        if h == i64(-1):
            return i64(-2)
        return h


def compare(a: object, b: object) -> int:
    """-1, 0 or 1 as `a` comes before, with or after `b`, and 2 when they have no order, where one
    of them at least is a `BigInt`."""
    if isinstance(a, BigInt):
        if isinstance(b, BigInt):
            return compare_big(a, b)
        return compare_with(a, b)
    if isinstance(b, BigInt):
        order = compare_with(b, a)
        if order == 2:
            return 2
        return -order
    return 2


def compare_with(a: BigInt, x: object) -> int:
    """`compare` of `a` and `x`, which is no `BigInt`."""
    kind = kind_of(x)
    if kind == 3:
        return compare_float(a, as_float(x))
    if kind == 1 or kind == 2:
        return sign(a)
    return 2


def sign(a: BigInt) -> int:
    if a.negative:
        return -1
    return 1


def compare_big(a: BigInt, b: BigInt) -> int:
    if a.negative != b.negative:
        return sign(a)
    return sign(a) * compare_digits(a.digits, b.digits)


def compare_digits(xs: Array[int], ys: Array[int]) -> int:
    """-1, 0 or 1 as the number of `xs` is below, equal to or above the one of `ys`."""
    i = array_len(xs)
    if i != array_len(ys):
        if i > array_len(ys):
            return 1
        return -1
    while i > 0:
        i -= 1
        x = array_get(xs, i)
        y = array_get(ys, i)
        if x > y:
            return 1
        if x < y:
            return -1
    return 0


def compare_float(a: BigInt, x: float) -> int:
    """`compare` of `a` and `x`, by the whole part of `x` and then by its fraction."""
    if x != x:  # noqa: PLR0124 -- only NaN differs from itself, and math is not imported
        return 2
    if x - x != 0.0:
        if x > 0.0:
            return -1
        return 1
    order = compare_big(a, big_of(int_of_float(x)))
    if order == 0 and x % 1.0 != 0.0:
        return -sign(a)
    return order


def add(a: object, b: object) -> Integer:
    """`a + b` of two `int`s of the program."""
    return add_signed(big_of(a), big_of(b), False)


def subtract(a: object, b: object) -> Integer:
    """`a - b` of two `int`s of the program."""
    return add_signed(big_of(a), big_of(b), True)


def multiply(a: object, b: object) -> Integer:
    """`a * b` of two `int`s of the program, by the product of school."""
    x = big_of(a)
    y = big_of(b)
    n = array_len(x.digits)
    m = array_len(y.digits)
    digits = zeros(n + m)
    i = 0
    while i < n:
        digit = array_get(x.digits, i)
        carry = 0
        j = 0
        while j < m:
            # At most 32767 * 32767 + 2 * 32767, the largest `int`.
            value = digit * array_get(y.digits, j) + array_get(digits, i + j) + carry
            array_set(digits, i + j, value & 32767)
            carry = value >> 15
            j += 1
        array_set(digits, i + m, carry)
        i += 1
    return normal(x.negative != y.negative, digits)


def floor_divide(a: object, b: object) -> Integer:
    """`a // b` of two `int`s of the program."""
    return Division(a, b, "integer division or modulo by zero").quotient()


def modulo(a: object, b: object) -> Integer:
    """`a % b` of two `int`s of the program."""
    return Division(a, b, "integer modulo by zero").rest()


def divmod_of(a: Integer, b: Integer) -> tuple[Integer, Integer]:
    if isinstance(a, int) and isinstance(b, int) and b > 0:
        return (a // b, a % b)
    division = Division(a, b, "integer division or modulo by zero")
    return (division.quotient(), division.rest())


def true_divide(a: Integer, b: Integer) -> float:
    """`a / b` of two `int`s of the program, the `float` nearest to the exact quotient."""
    if isinstance(a, int) and isinstance(b, int):
        return a / b
    x = big_of(a)
    y = big_of(b)
    if array_len(y.digits) == 0:
        raise ZeroDivisionError("division by zero")
    if bit_count(x.digits) <= 53 and bit_count(y.digits) <= 53:
        value = low_float(x.digits) / low_float(y.digits)
    else:
        value = divide_digits(x.digits, y.digits)
    if x.negative != y.negative:
        return -value
    return value


def left_shift(a: object, b: object) -> Integer:
    """`a << b` of two `int`s of the program."""
    x = big_of(a)
    count = ShiftCount(b)
    if array_len(x.digits) == 0:
        return 0
    zeros = count.digits
    if zeros is None:
        shift_too_large(x.digits, count.count)
    return normal(x.negative, shift_digits(x.digits, zeros, count.bits))


def right_shift(a: object, b: object) -> Integer:
    """`a >> b` of two `int`s of the program, which goes down."""
    x = big_of(a)
    count = ShiftCount(b)
    dropped = count.digits
    n = array_len(x.digits)
    if dropped is None or dropped >= n:
        if x.negative:
            return -1
        return 0
    digits: Array[int] = array_new(n - dropped + 1)
    array_copy(digits, 0, x.digits, dropped, n - dropped)
    array_set(digits, n - dropped, 0)
    scale = power_of_2(count.bits)
    rest = divide_by_digit(digits, digits, scale)
    i = 0
    while rest == 0 and i < dropped:
        rest = array_get(x.digits, i)
        i += 1
    if x.negative and rest != 0:
        # The last digit is 0, so the carry stops there.
        i = 0
        while array_get(digits, i) == 32767:
            array_set(digits, i, 0)
            i += 1
        array_set(digits, i, array_get(digits, i) + 1)
    return normal(x.negative, digits)


class ShiftCount:
    """The count `b` of a shift, an `int` of the program, as a number of digits, `None` for 2^27 or
    more, and a number of bits below 15."""

    count: BigInt
    digits: int | None
    bits: int

    def __init__(self, b: object) -> None:
        self.count = big_of(b)
        if self.count.negative:
            raise ValueError("negative shift count")
        quotient: Array[int] = array_new(array_len(self.count.digits))
        self.bits = divide_by_digit(quotient, self.count.digits, 15)
        digits = normal(False, quotient)
        self.digits = None
        if isinstance(digits, int) and digits < 134217728:
            self.digits = digits


def shift_too_large(xs: Array[int], count: BigInt) -> NoReturn:
    """Raises the error of a shift of `xs`, which is not 0, to the left by `count`, whose result
    does not fit in the memory. CPython counts the digits of 30 bits of the result first, up to
    2^61 - 7."""
    digits = floor_divide(add(count, 29), 30)
    total = add(digits, (bit_count(xs) + 29) // 30 + 6)
    if bit_count(big_of(total).digits) > 61:
        raise OverflowError("too many digits in integer")
    raise MemoryError()


def bit_and(a: object, b: object) -> object:
    """`a & b` of two `int`s of the program, a `bool` for two of them."""
    if kind_of(a) == 1 and kind_of(b) == 1:
        return as_bool(a) and as_bool(b)
    return bitwise(a, b, 0)


def bit_or(a: object, b: object) -> object:
    """`a | b` of two `int`s of the program, a `bool` for two of them."""
    if kind_of(a) == 1 and kind_of(b) == 1:
        return as_bool(a) or as_bool(b)
    return bitwise(a, b, 1)


def bit_xor(a: object, b: object) -> object:
    """`a ^ b` of two `int`s of the program, a `bool` for two of them."""
    if kind_of(a) == 1 and kind_of(b) == 1:
        return as_bool(a) != as_bool(b)
    return bitwise(a, b, 2)


def bitwise(a: object, b: object, op: int) -> Integer:
    """`a & b`, `a | b` or `a ^ b` as `op` is 0, 1 or 2, by the two's complement of each one."""
    x = big_of(a)
    y = big_of(b)
    # One digit more holds the sign.
    n = max(array_len(x.digits), array_len(y.digits)) + 1
    xs = complement(x.digits, x.negative, n)
    ys = complement(y.digits, y.negative, n)
    i = 0
    while i < n:
        value = array_get(xs, i)
        other = array_get(ys, i)
        if op == 0:
            value = value & other
        elif op == 1:
            value = value | other
        else:
            value = value ^ other
        array_set(xs, i, value)
        i += 1
    negative = array_get(xs, n - 1) != 0
    return normal(negative, complement(xs, negative, n))


def complement(xs: Array[int], negative: bool, n: int) -> Array[int]:
    """The `n` digits of `xs`, or of its opposite in two's complement when `negative` is `True`."""
    digits: Array[int] = array_new(n)
    carry = 1
    i = 0
    while i < n:
        value = 0
        if i < array_len(xs):
            value = array_get(xs, i)
        if negative:
            value = 32767 - value + carry
            carry = value >> 15
            value = value & 32767
        array_set(digits, i, value)
        i += 1
    return digits


def power(a: object, b: object) -> object:
    """`a ** b` of two `int`s of the program, which is a `float` for a negative `b`."""
    x = big_of(a)
    y = big_of(b)
    if y.negative:
        return big_float(x) ** big_float(y)
    if array_len(y.digits) == 0:
        return 1
    if array_len(x.digits) == 0:
        return 0
    # The factor of 2 in the base goes by a shift.
    zeros = low_zeros(x.digits)
    odd = odd_power(big_of(right_shift(x, zeros)), y)
    return left_shift(odd, multiply(y, zeros))


def odd_power(x: BigInt, y: BigInt) -> Integer:
    """`x ** y` by squares, for an odd `x` and a `y` above 0."""
    if array_len(x.digits) == 1 and array_get(x.digits, 0) == 1:
        if x.negative and bit_at(y.digits, 0) == 1:
            return -1
        return 1
    if array_len(y.digits) > 2:
        # The result has more than 2^30 bits, and the products would not end.
        raise MemoryError()
    result: Integer = 1
    i = bit_count(y.digits)
    while i > 0:
        i -= 1
        result = multiply(result, result)
        if bit_at(y.digits, i) == 1:
            result = multiply(result, x)
    return result


def power_mod(base: Integer, exp: Integer, mod: Integer) -> Integer:
    """`pow(base, exp, mod)`, as `long_pow` of CPython gives it. A negative `exp` takes the inverse
    of `base` modulo `mod`."""
    if (
        isinstance(base, int)
        and isinstance(exp, int)
        and isinstance(mod, int)
        and exp >= 0
        and mod != 0
    ):
        return small_power_mod(base, exp, mod)
    m = big_of(mod)
    n = array_len(m.digits)
    if n == 0:
        raise ValueError("pow() 3rd argument cannot be 0")
    if n == 1 and array_get(m.digits, 0) == 1:
        return 0
    x = modulo(base, m)
    y = big_of(exp)
    if y.negative:
        x = inverse_mod(x, m)
    result = modulo(1, m)
    i = bit_count(y.digits)
    while i > 0:
        i -= 1
        result = modulo(multiply(result, result), m)
        if bit_at(y.digits, i) == 1:
            result = modulo(multiply(result, x), m)
    return result


def small_power_mod(base: int, exp: int, mod: int) -> int:
    """`power_mod` for an `exp` that is not negative and a `mod` that is not 0."""
    result = 1 % mod
    while exp > 0:
        if exp % 2 == 1:
            result = mul_mod(result, base, mod)
        exp = exp // 2
        if exp > 0:
            base = mul_mod(base, base, mod)
    return result


def inverse_mod(a: Integer, mod: BigInt) -> Integer:
    """A value whose product with `a` is 1 modulo `mod`, for an `a` in the range of `% mod`, by the
    algorithm of Euclid. Each rest keeps the sign of `mod`, and `t1 * a` is `r1` modulo `mod`."""
    r0: Integer = mod
    r1 = a
    t0: Integer = 0
    t1: Integer = 1
    while not (isinstance(r1, int) and -1 <= r1 <= 1):
        division = Division(r0, r1, "")
        t = subtract(t0, multiply(division.quotient(), t1))
        r0 = r1
        r1 = division.rest()
        t0 = t1
        t1 = t
    if r1 == 0:
        raise ValueError("base is not invertible for the given modulus")
    return multiply(t1, r1)


def round_float(x: float) -> Integer:
    """`round(x)`, the nearest `int`, a tie to the even one."""
    return int_of_float(nearest(x))


def round_to(n: Integer, digits: Integer) -> Integer:
    """`round(n, digits)`, which is `n`, or the multiple of `10 ** -digits` nearest to `n`, a tie to
    the even one, for a `digits` below 0."""
    # The multiple above another `n` of 31 bits may not fit.
    small = isinstance(n, int) and -536870912 <= n < 536870912
    if small and isinstance(digits, int) and -9 < digits < 0:
        return round_small(n, digits)
    count = big_of(digits)
    if not count.negative:
        return n
    # Below half of the power of 10, which has more than 3 bits for each of its zeros. CPython
    # computes the power.
    if not isinstance(digits, int) or digits < -(bit_count(big_of(n).digits) // 3) - 1:
        return 0
    scale = left_shift(odd_power(big_of(5), big_of(-digits)), -digits)
    division = Division(n, scale, "")
    rest = division.rest()
    down = subtract(n, rest)
    order = compare_big(big_of(add(rest, rest)), big_of(scale))
    if order > 0 or (order == 0 and modulo(division.quotient(), 2) == 1):
        return add(down, scale)
    return down


def round_small(n: int, digits: int) -> int:
    """`round_to` for an `n` of 30 bits and a `digits` from -8 to -1."""
    scale = 1
    while digits < 0:
        scale *= 10
        digits += 1
    q = n // scale
    rest = n % scale
    if rest > scale - rest or (rest == scale - rest and q % 2 == 1):
        q += 1
    return q * scale


def absolute(a: object) -> Integer:
    """`abs(a)` of an `int` of the program."""
    if isinstance(a, BigInt):
        if a.negative:
            return BigInt(False, a.digits)
        return a
    x = as_int(a)
    if x >= 0:
        return x
    return subtract(0, x)


def big_of(x: object) -> BigInt:
    """`x`, an `int` of the program, as a `BigInt`, also when it fits in 31 bits. 0 has no digit."""
    if isinstance(x, BigInt):
        return x
    n = as_int(x)
    # -1073741824 has no opposite, so the digits come from the number below 0.
    rest = n
    if n > 0:
        rest = -n
    count = 0
    if rest <= -1073741824:
        count = 3
    elif rest <= -32768:
        count = 2
    elif rest < 0:
        count = 1
    digits: Array[int] = array_new(count)
    i = 0
    while i < count:
        above = -(rest // -32768)
        array_set(digits, i, above * 32768 - rest)
        rest = above
        i += 1
    return BigInt(n < 0, digits)


def plain_int(x: object) -> Integer:
    """`x`, an `int` of the program, where a `bool` or a member of an `IntEnum` is its `int`."""
    if isinstance(x, BigInt):
        return x
    return as_int(x)


def normal(negative: bool, digits: Array[int]) -> Integer:
    """The `int` of the program with the sign and the `digits`, whose last ones may be 0."""
    n = array_len(digits)
    while n > 0 and array_get(digits, n - 1) == 0:
        n -= 1
    if n < 3 or (n == 3 and negative and is_least(digits)):
        value = 0
        while n > 0:
            n -= 1
            value = value * 32768 - array_get(digits, n)
        if negative:
            return value
        return -value
    return BigInt(negative, trimmed(digits))


def int_of_i64(x: I64) -> Integer:
    """The `int` of the program that `x` is."""
    # The sum has a bit above the lowest 31 for an `x` outside 31 bits.
    if (x + i64(1073741824)) & i64(-2147483648) == i64(0):
        return i64_int(x)
    negative = i64_shr_u(x, i64(63)) == i64(1)
    if negative:
        x = negated(x)
    # A number of 64 bits has at most 5 digits, and -2^63 is its own opposite, with the bits of
    # 2^63.
    digits: Array[int] = array_new(5)
    i = 0
    while i < 5:
        array_set(digits, i, i64_int(x & i64(32767)))
        x = i64_shr_u(x, i64(15))
        i += 1
    return BigInt(negative, trimmed(digits))


def negated(x: I64) -> I64:
    return (x ^ i64(-1)) + i64(1)


def method_hash(x: Integer) -> I64:
    """The `hash` of an object whose `__hash__` gives `x`, as `slot_tp_hash` of CPython takes it:
    an `x` of 64 bits as it is, with -2 for -1, and the `hash` of another one."""
    if not isinstance(x, BigInt):
        return hash_of(x)
    if not fits(x, 63):
        return x.hash()
    h = i64(0)
    i = array_len(x.digits)
    while i > 0:
        i -= 1
        h = (h << i64(15)) + i64(array_get(x.digits, i))
    if x.negative:
        return negated(h)
    return h


def fits(n: BigInt, bits: int) -> bool:
    """Returns `True` if `n` fits in a number of C with a sign and `bits` bits more, `False`
    otherwise."""
    count = bit_count(n.digits)
    return count <= bits or (count == bits + 1 and n.negative and is_power(n.digits))


def is_power(digits: Array[int]) -> bool:
    """Returns `True` if the number of `digits` is a power of 2, `False` otherwise."""
    last = array_len(digits) - 1
    top = array_get(digits, last)
    if top & (top - 1) != 0:
        return False
    for i in range(last):
        if array_get(digits, i) != 0:
            return False
    return True


def is_least(digits: Array[int]) -> bool:
    """Returns `True` if the first three digits are the ones of 1073741824, whose opposite fits in
    31 bits, `False` otherwise."""
    return (
        array_get(digits, 2) == 1
        and array_get(digits, 1) == 0
        and array_get(digits, 0) == 0
    )


def add_signed(a: BigInt, b: BigInt, opposite: bool) -> Integer:
    """`a + b`, or `a - b` when `opposite` is `True`."""
    negative = b.negative != opposite
    if a.negative == negative:
        return normal(negative, sum_digits(a.digits, b.digits))
    if compare_digits(a.digits, b.digits) >= 0:
        return normal(a.negative, difference(a.digits, b.digits))
    return normal(negative, difference(b.digits, a.digits))


def sum_digits(xs: Array[int], ys: Array[int]) -> Array[int]:
    if array_len(xs) < array_len(ys):
        return sum_digits(ys, xs)
    n = array_len(xs)
    digits: Array[int] = array_new(n + 1)
    carry = 0
    i = 0
    while i < n:
        value = array_get(xs, i) + carry
        if i < array_len(ys):
            value += array_get(ys, i)
        array_set(digits, i, value & 32767)
        carry = value >> 15
        i += 1
    array_set(digits, n, carry)
    return digits


def difference(xs: Array[int], ys: Array[int]) -> Array[int]:
    """The digits of the number of `xs` minus the one of `ys`, which is not above it."""
    n = array_len(xs)
    digits: Array[int] = array_new(n)
    carry = 0
    i = 0
    while i < n:
        value = array_get(xs, i) + carry
        if i < array_len(ys):
            value -= array_get(ys, i)
        array_set(digits, i, value & 32767)
        carry = value >> 15
        i += 1
    return digits


class Division:
    """The division of two `int`s of the program, whose quotient goes down and whose rest has the
    sign of the divisor. `message` is the one of the error for a divisor of 0."""

    a: BigInt
    b: BigInt
    # The ones of the division of the absolute values.
    quotient_digits: Array[int]
    rest_digits: Array[int]

    def __init__(self, a: object, b: object, message: str) -> None:
        self.a = big_of(a)
        self.b = big_of(b)
        if array_len(self.b.digits) == 0:
            raise ZeroDivisionError(message)
        self.quotient_digits = new_quotient(self.a.digits, self.b.digits)
        self.rest_digits = divide_into(
            self.quotient_digits, self.a.digits, self.b.digits
        )

    def goes_down(self) -> bool:
        """Returns `True` if the exact quotient is below 0 and not whole, `False` otherwise."""
        return self.a.negative != self.b.negative and not is_zero(self.rest_digits)

    def quotient(self) -> Integer:
        digits = self.quotient_digits
        if self.goes_down():
            one: Array[int] = array_new(1)
            array_set(one, 0, 1)
            digits = sum_digits(digits, one)
        return normal(self.a.negative != self.b.negative, digits)

    def rest(self) -> Integer:
        digits = self.rest_digits
        if self.goes_down():
            digits = difference(self.b.digits, digits)
        return normal(self.b.negative, digits)


def is_zero(digits: Array[int]) -> bool:
    i = array_len(digits)
    while i > 0:
        i -= 1
        if array_get(digits, i) != 0:
            return False
    return True


def new_quotient(xs: Array[int], ys: Array[int]) -> Array[int]:
    """An array for the digits of the quotient of `xs` by `ys`, of one digit at least."""
    n = array_len(xs) - array_len(ys) + 1
    return zeros(max(n, 1))


def zeros(count: int) -> Array[int]:
    """`count` digits of 0."""
    digits: Array[int] = array_new(count)
    i = 0
    while i < count:
        array_set(digits, i, 0)
        i += 1
    return digits


def divide_into(quotient: Array[int], xs: Array[int], ys: Array[int]) -> Array[int]:
    """Puts the quotient of `xs` by `ys` into `quotient`, from `new_quotient`, and returns the
    rest. `ys` is not 0 and its last digit is not 0."""
    n = array_len(ys)
    m = array_len(xs)
    if m < n:
        return xs
    if n == 1:
        rest: Array[int] = array_new(1)
        array_set(rest, 0, divide_by_digit(quotient, xs, array_get(ys, 0)))
        return rest
    # Algorithm D of Knuth, in section 4.3.1 of volume 2 of The Art of Computer Programming. The
    # last digit of the divisor has to be 16384 or more, so that a guess is 2 above at most.
    scale = 1
    while array_get(ys, n - 1) * scale < 16384:
        scale *= 2
    u = times_digit(xs, scale)
    v = times_digit(ys, scale)
    j = m - n
    while j >= 0:
        q = guess(u, v, j + n, n)
        if subtract_times(u, v, q, j, n):
            q -= 1
            add_back(u, v, j, n)
        array_set(quotient, j, q)
        j -= 1
    divide_by_digit(u, u, scale)
    left: Array[int] = array_new(n)
    array_copy(left, 0, u, 0, n)
    return left


def guess(u: Array[int], v: Array[int], top: int, n: int) -> int:
    """The digit of the quotient, or the one above it, by the three digits of `u` up to `top` and
    the last two of the `n` digits of `v`."""
    v1 = array_get(v, n - 1)
    v2 = array_get(v, n - 2)
    value = array_get(u, top) * 32768 + array_get(u, top - 1)
    q = value // v1
    rest = value - q * v1
    # `rest` below 32768 and `q` up to 32767 keep the two products in 31 bits.
    while rest < 32768 and (
        q >= 32768 or q * v2 > rest * 32768 + array_get(u, top - 2)
    ):
        q -= 1
        rest += v1
    return q


def subtract_times(u: Array[int], v: Array[int], q: int, j: int, n: int) -> bool:
    """Takes `q` times the `n` digits of `v` from the digits of `u` from `j` on. Returns `True` if
    the result is below 0, `False` otherwise."""
    carry = 0
    i = 0
    while i < n:
        value = array_get(u, i + j) - q * array_get(v, i) + carry
        array_set(u, i + j, value & 32767)
        carry = value >> 15
        i += 1
    value = array_get(u, j + n) + carry
    array_set(u, j + n, value & 32767)
    return value < 0


def add_back(u: Array[int], v: Array[int], j: int, n: int) -> None:
    """Adds the `n` digits of `v` to the digits of `u` from `j` on, without the last carry."""
    carry = 0
    i = 0
    while i < n:
        value = array_get(u, i + j) + array_get(v, i) + carry
        array_set(u, i + j, value & 32767)
        carry = value >> 15
        i += 1
    array_set(u, j + n, (array_get(u, j + n) + carry) & 32767)


def times_digit(xs: Array[int], y: int) -> Array[int]:
    """The product of `xs` and `y`, of up to 15 bits, with one digit more than `xs`."""
    n = array_len(xs)
    digits: Array[int] = array_new(n + 1)
    carry = 0
    i = 0
    while i < n:
        value = array_get(xs, i) * y + carry
        array_set(digits, i, value & 32767)
        carry = value >> 15
        i += 1
    array_set(digits, n, carry)
    return digits


def divide_by_digit(quotient: Array[int], xs: Array[int], y: int) -> int:
    """Puts the quotient of `xs` by `y`, of up to 15 bits, into `quotient`, which may be `xs`, and
    returns the rest."""
    rest = 0
    i = array_len(xs)
    while i > 0:
        i -= 1
        value = rest * 32768 + array_get(xs, i)
        q = value // y
        array_set(quotient, i, q)
        rest = value - q * y
    return rest


def bit_count(digits: Array[int]) -> int:
    """The number of bits of the number of `digits`, whose last digit is not 0."""
    n = array_len(digits)
    if n == 0:
        return 0
    count = (n - 1) * 15
    top = array_get(digits, n - 1)
    while top > 0:
        top = top >> 1
        count += 1
    return count


def bit_at(digits: Array[int], i: int) -> int:
    return (array_get(digits, i // 15) >> (i % 15)) & 1


def low_zeros(digits: Array[int]) -> int:
    """The number of bits of 0 below the first bit of 1 of the number of `digits`, which is not
    0."""
    count = 0
    while bit_at(digits, count) == 0:
        count += 1
    return count


def power_of_2(count: int) -> int:
    """2 to the `count`, which is below 30."""
    value = 1
    while count > 0:
        value *= 2
        count -= 1
    return value


def shift_digits(xs: Array[int], zeros: int, bits: int) -> Array[int]:
    """`zeros` digits of 0 and the ones of `xs` times 2 to the `bits`, which is below 15. The last
    one may be 0."""
    scaled = times_digit(xs, power_of_2(bits))
    n = array_len(scaled)
    digits: Array[int] = array_new(zeros + n)
    i = 0
    while i < zeros:
        array_set(digits, i, 0)
        i += 1
    array_copy(digits, zeros, scaled, 0, n)
    return digits


def trimmed(digits: Array[int]) -> Array[int]:
    """`digits` without the last ones that are 0."""
    n = array_len(digits)
    while n > 0 and array_get(digits, n - 1) == 0:
        n -= 1
    if n == array_len(digits):
        return digits
    kept: Array[int] = array_new(n)
    array_copy(kept, 0, digits, 0, n)
    return kept


def low_float(digits: Array[int]) -> float:
    """The `float` nearest to the number of the first four of `digits`, a tie to the even. Both
    sides of the sum are exact, so it rounds once."""
    n = array_len(digits)
    n = min(n, 4)
    high = 0
    low = 0
    while n > 2:
        n -= 1
        high = high * 32768 + array_get(digits, n)
    while n > 0:
        n -= 1
        low = low * 32768 + array_get(digits, n)
    return float(high) * 1073741824.0 + float(low)


def float_of(x: Integer) -> float:
    """`float(x)`, the nearest `float`, a tie to the even."""
    if isinstance(x, int):
        return float(x)
    return big_float(x)


def big_float(x: BigInt) -> float:
    """The `float` nearest to `x`, a tie to the even."""
    top, k = scaled(x.digits)
    value = times_power(top, k)
    if value > 1.7976931348623157e308:
        int_too_large()
    if x.negative:
        return -value
    return value


def scaled(digits: Array[int]) -> tuple[float, int]:
    """The number of `digits` with the bits of a `float`, a tie to the even, as a `float` times 2 to
    an `int`. The `float` goes from 2^54 to 2^55 when the `int` is not 0."""
    bits = bit_count(digits)
    if bits <= 60:
        return low_float(digits), 0
    # The first 55 bits, two more than a `float`. The last one is 1 when the bits after it are
    # not all 0.
    k = bits - 55
    top = big_of(right_shift(BigInt(False, digits), k)).digits
    last = array_get(top, 0)
    if last % 2 == 0 and low_zeros(digits) < k:
        array_set(top, 0, last + 1)
    return low_float(top), k


def int_too_large() -> NoReturn:
    raise OverflowError("int too large to convert to float")


def int_of_float(x: float) -> Integer:
    """`int(x)`, which drops the fraction. Each step on `x` is a product by a power of 2 or drops
    the digit at the top, so it is exact."""
    if -1073741825.0 < x < 1073741824.0:
        return int(x)
    if x != x:  # noqa: PLR0124 -- only NaN differs from itself, and math is not imported
        raise ValueError("cannot convert float NaN to integer")
    if x - x != 0.0:
        raise OverflowError("cannot convert float infinity to integer")
    rest = abs(x)
    count = 1
    scale = 1.0
    while rest / scale >= 32768.0:
        scale *= 32768.0
        count += 1
    digits: Array[int] = array_new(count)
    while count > 0:
        count -= 1
        digit = int(rest / scale)
        array_set(digits, count, digit)
        rest -= float(digit) * scale
        scale /= 32768.0
    return BigInt(x < 0.0, digits)


def divide_digits(xs: Array[int], ys: Array[int]) -> float:
    """The `float` nearest to the quotient of `xs` by `ys`, whose last digits are not 0."""
    difference_of_bits = bit_count(xs) - bit_count(ys)
    if difference_of_bits > 1024:
        quotient_too_large()
    # The quotient by 2^k has 55 or 56 bits, two more than a `float`, and fewer below the least
    # normal `float`. The last one is 1 when the bits after it are not all 0.
    k = -1076
    if difference_of_bits > -1021:
        k = difference_of_bits - 55
    if k > 0:
        ys = trimmed(shift_digits(ys, k // 15, k % 15))
    else:
        xs = trimmed(shift_digits(xs, -k // 15, -k % 15))
    quotient = new_quotient(xs, ys)
    rest = divide_into(quotient, xs, ys)
    last = array_get(quotient, 0)
    if last % 2 == 0 and not is_zero(rest):
        last += 1
        array_set(quotient, 0, last)
    value = low_float(quotient)
    if k == -1076 and value < 36028797018963968.0:
        # The least `float` above 0 is 2^-1074, so the value has to be a multiple of 4.
        array_set(quotient, 0, last - last % 4)
        value = low_float(quotient)
        if last % 8 == 3 or last % 8 >= 6:
            value += 4.0
    value = times_power(value, k)
    if value > 1.7976931348623157e308:
        quotient_too_large()
    return value


def quotient_too_large() -> NoReturn:
    raise OverflowError("integer division result too large for a float")


def times_power(x: float, k: int) -> float:
    """`x` times 2 to the `k`. Each product is exact when the result is a `float`."""
    while k >= 30:
        x *= 1073741824.0
        k -= 30
    while k > 0:
        x *= 2.0
        k -= 1
    while k <= -30:
        x /= 1073741824.0
        k += 30
    while k < 0:
        x /= 2.0
        k += 1
    return x


def text(a: BigInt) -> str:
    """The `str` of `a`, by the digits of `a` in the base 10000."""
    n = array_len(a.digits)
    # 10^4300 is below 2^14285.
    if (n - 1) * 15 >= 14285:
        too_many_digits()
    # 15 bits have fewer than 4.52 decimal digits.
    parts: Array[int] = array_new(n * 113 // 100 + 1)
    count = 0
    i = n - 1
    while i >= 0:
        carry = array_get(a.digits, i)
        i -= 1
        j = 0
        while j < count:
            value = array_get(parts, j) * 32768 + carry
            array_set(parts, j, value % 10000)
            carry = value // 10000
            j += 1
        while carry > 0:
            array_set(parts, count, carry % 10000)
            carry = carry // 10000
            count += 1
    top = str(array_get(parts, count - 1))
    length = len(top) + (count - 1) * 4
    if length > 4300:
        too_many_digits()
    start = 0
    if a.negative:
        start = 1
    out = builder_new(start + length)
    if a.negative:
        out[0] = 45
    i = start + length - 1
    j = 0
    while j < count:
        part = array_get(parts, j)
        k = 0
        while k < 4 and i >= start:
            out[i] = 48 + part % 10
            part = part // 10
            i -= 1
            k += 1
        j += 1
    return builder_done(out)


def too_many_digits() -> NoReturn:
    raise ValueError(
        "Exceeds the limit (4300 digits) for integer string conversion; use "
        "sys.set_int_max_str_digits() to increase the limit"
    )
