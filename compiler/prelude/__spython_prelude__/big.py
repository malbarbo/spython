"""An `int` that does not fit in 31 bits. An `int` of the program is an `int` of the prelude when it
fits, and only then, and a `BigInt` otherwise, so one value has one form."""

from typing import NoReturn, final

from __spython_prelude__.arrays import copied, resized
from __spython_prelude__.intrinsics import (
    I32,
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
    float_i64,
    hash_of,
    i32,
    i64,
    i64_clz,
    i64_div_s,
    i64_div_u,
    i64_float,
    i64_i32,
    i64_int,
    i64_lt_u,
    i64_rem_s,
    i64_shr_u,
    kind_of,
    mul_mod,
    nearest,
    u32_i64,
    u64_float,
)
from __spython_prelude__.products import add_part, add_row, product, zeros

type Integer = int | BigInt
"""An `int` of the program."""


@final
class BigInt:
    """An `int` outside 31 bits. One that fits in 64 bits with a sign is the `value`, and has no
    digits. Another one has the digits of its absolute value in the base 2^32, the least first and
    the last one not 0, and its `value` is its sign, -1 or 1. The arithmetic of the digits is the
    one of `I64`: the product of two digits plus two digits fits there without a sign."""

    value: I64
    digits: Array[I32]

    def __init__(self, value: I64, digits: Array[I32]) -> None:
        self.value = value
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
        if i < 0:
            h = magnitude(self.value)
        while i >= 0:
            high = i64_shr_u(h, i64(29))
            h = ((h << i64(32)) & prime) + high + u32_i64(array_get(self.digits, i))
            i -= 1
        # The sum is `prime` + 3 at most, since `h` is up to 2^63.
        h = (h & prime) + i64_shr_u(h, i64(61))
        if not h < prime:
            h = h - prime
        if self.value < i64(0):
            h = negated(h)
        if h == i64(-1):
            return i64(-2)
        return h


def holds_i64(x: object) -> bool:
    """Returns `True` if `x`, an `int` of the program, fits in 64 bits with a sign, `False`
    otherwise."""
    return not isinstance(x, BigInt) or array_len(x.digits) == 0


def i64_of(x: object) -> I64:
    """`x`, an `int` of the program that fits in 64 bits with a sign, or the sign of another one."""
    if isinstance(x, BigInt):
        return x.value
    return i64(as_int(x))


def is_negative(x: object) -> bool:
    return i64_of(x) < i64(0)


def magnitude(x: I64) -> I64:
    """The absolute value of `x`, without a sign."""
    if x < i64(0):
        return negated(x)
    return x


def digits_of(x: object) -> Array[I32]:
    """The digits of the absolute value of `x`, an `int` of the program. 0 has no digit."""
    if isinstance(x, BigInt) and array_len(x.digits) > 0:
        return x.digits
    value = magnitude(i64_of(x))
    high = i64_shr_u(value, i64(32))
    if value == i64(0):
        none: Array[I32] = array_new(0)
        return none
    digits: Array[I32] = array_new(1 if high == i64(0) else 2)
    array_set(digits, 0, i64_i32(value))
    if high != i64(0):
        array_set(digits, 1, i64_i32(high))
    return digits


def bits_of(x: object) -> I64:
    """The number of bits of the absolute value of `x`, an `int` of the program."""
    if holds_i64(x):
        return i64(64) - i64_clz(magnitude(i64_of(x)))
    return digits_bits(digits_of(x))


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
    if a.value < i64(0):
        return -1
    return 1


def compare_big(a: BigInt, b: BigInt) -> int:
    if array_len(a.digits) == 0:
        if array_len(b.digits) > 0:
            return -sign(b)
        if a.value < b.value:
            return -1
        if b.value < a.value:
            return 1
        return 0
    if array_len(b.digits) == 0 or a.value != b.value:
        return sign(a)
    return sign(a) * compare_digits(a.digits, b.digits)


def compare_digits(xs: Array[I32], ys: Array[I32]) -> int:
    """-1, 0 or 1 as the number of `xs` is below, equal to or above the one of `ys`."""
    i = array_len(xs)
    if i != array_len(ys):
        if i > array_len(ys):
            return 1
        return -1
    while i > 0:
        i -= 1
        x = u32_i64(array_get(xs, i))
        y = u32_i64(array_get(ys, i))
        if y < x:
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
    whole = int_of_float(x)
    if not isinstance(whole, BigInt):
        return sign(a)
    order = compare_big(a, whole)
    if order == 0 and x % 1.0 != 0.0:
        return -sign(a)
    return order


def add(a: object, b: object) -> Integer:
    """`a + b` of two `int`s of the program."""
    if holds_i64(a) and holds_i64(b):
        x = i64_of(a)
        y = i64_of(b)
        total = x + y
        # A sum that overflows has a sign that neither of the two has.
        if not (x ^ total) & (y ^ total) < i64(0):
            return int_of_i64(total)
    return add_signed(a, b, is_negative(b))


def subtract(a: object, b: object) -> Integer:
    """`a - b` of two `int`s of the program."""
    if holds_i64(a) and holds_i64(b):
        x = i64_of(a)
        y = i64_of(b)
        rest = x - y
        if not (x ^ y) & (x ^ rest) < i64(0):
            return int_of_i64(rest)
    return add_signed(a, b, not is_negative(b))


def multiply(a: object, b: object) -> Integer:
    """`a * b` of two `int`s of the program."""
    if holds_i64(a) and holds_i64(b):
        x = i64_of(a)
        y = i64_of(b)
        # The bits of the two are 63 at most.
        if i64(64) < i64_clz(magnitude(x)) + i64_clz(magnitude(y)):
            return int_of_i64(x * y)
    return normal(is_negative(a) != is_negative(b), product(digits_of(a), digits_of(b)))


def floor_divide(a: object, b: object) -> Integer:
    """`a // b` of two `int`s of the program."""
    if divides_in_i64(a, b):
        x = i64_of(a)
        y = i64_of(b)
        quotient = i64_div_s(x, y)
        rest = x - quotient * y
        if rest != i64(0) and rest ^ y < i64(0):
            quotient = quotient - i64(1)
        return int_of_i64(quotient)
    return Division(a, b, "integer division or modulo by zero").quotient()


def divides_in_i64(a: object, b: object) -> bool:
    """Returns `True` if `a`, `b` and their quotient fit in 64 bits with a sign and `b` is not 0,
    `False` otherwise."""
    if not (holds_i64(a) and holds_i64(b)):
        return False
    y = i64_of(b)
    return y != i64(0) and (y != i64(-1) or i64_of(a) != i64(-9223372036854775808))


def modulo(a: object, b: object) -> Integer:
    """`a % b` of two `int`s of the program."""
    if divides_in_i64(a, b):
        y = i64_of(b)
        rest = i64_rem_s(i64_of(a), y)
        if rest != i64(0) and rest ^ y < i64(0):
            rest = rest + y
        return int_of_i64(rest)
    return Division(a, b, "integer modulo by zero").rest()


def divmod_of(a: Integer, b: Integer) -> tuple[Integer, Integer]:
    if isinstance(a, int) and isinstance(b, int) and b > 0:
        return (a // b, a % b)
    if divides_in_i64(a, b):
        x = i64_of(a)
        y = i64_of(b)
        quotient = i64_div_s(x, y)
        rest = x - quotient * y
        if rest != i64(0) and rest ^ y < i64(0):
            quotient = quotient - i64(1)
            rest = rest + y
        return (int_of_i64(quotient), int_of_i64(rest))
    division = Division(a, b, "integer division or modulo by zero")
    return (division.quotient(), division.rest())


def true_divide(a: Integer, b: Integer) -> float:
    """`a / b` of two `int`s of the program, the `float` nearest to the exact quotient."""
    if isinstance(a, int) and isinstance(b, int):
        return a / b
    if bits_of(b) == i64(0):
        raise ZeroDivisionError("division by zero")
    if bits_of(a) < i64(54) and bits_of(b) < i64(54):
        return i64_float(i64_of(a)) / i64_float(i64_of(b))
    value = divide_digits(digits_of(a), digits_of(b))
    if is_negative(a) != is_negative(b):
        return -value
    return value


def left_shift(a: object, b: object) -> Integer:
    """`a << b` of two `int`s of the program."""
    count = shift_count(b)
    if holds_i64(a):
        x = i64_of(a)
        if x == i64(0):
            return 0
        if not count < i64(0) and count < i64_clz(magnitude(x)):
            return int_of_i64(x << count)
    xs = digits_of(a)
    if count < i64(0):
        shift_too_large(xs, b)
    return normal(is_negative(a), shifted_left(xs, count))


def right_shift(a: object, b: object) -> Integer:
    """`a >> b` of two `int`s of the program, which goes down."""
    count = shift_count(b)
    if holds_i64(a):
        if count < i64(0) or i64(63) < count:
            count = i64(63)
        return int_of_i64(i64_of(a) >> count)
    xs = digits_of(a)
    negative = is_negative(a)
    if count < i64(0) or not count < digits_bits(xs):
        if negative:
            return -1
        return 0
    digits = shifted_right(xs, count)
    if negative and low_zeros(xs) < count:
        digits = successor(digits)
    return normal(negative, digits)


def shift_count(b: object) -> I64:
    """The count `b` of a shift, an `int` of the program, or -1 for one of 2^32 or more."""
    if is_negative(b):
        raise ValueError("negative shift count")
    if holds_i64(b) and i64_of(b) < i64(4294967296):
        return i64_of(b)
    return i64(-1)


def shift_too_large(xs: Array[I32], count: object) -> NoReturn:
    """Raises the error of a shift of `xs`, which is not 0, to the left by `count`, whose result
    does not fit in the memory. CPython counts the digits of 30 bits of the result first, up to
    2^61 - 7."""
    digits = floor_divide(add(count, 29), 30)
    bits = add(int_of_i64(digits_bits(xs)), 29)
    total = add(digits, add(floor_divide(bits, 30), 6))
    if i64(61) < bits_of(total):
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
    if holds_i64(a) and holds_i64(b):
        return int_of_i64(bits_by(i64_of(a), i64_of(b), op))
    xs = digits_of(a)
    ys = digits_of(b)
    # The digits after the last one are the ones of the sign.
    flip_x = i64(0)
    if is_negative(a):
        flip_x = i64(4294967295)
    flip_y = i64(0)
    if is_negative(b):
        flip_y = i64(4294967295)
    flip = bits_by(flip_x, flip_y, op)
    # The absolute value of a negative result may need one digit more.
    n = max(array_len(xs), array_len(ys)) + 1
    digits: Array[I32] = array_new(n)
    # The complement of a number inverts its digits and adds 1.
    carry_x = flip_x & i64(1)
    carry_y = flip_y & i64(1)
    carry = flip & i64(1)
    i = 0
    while i < n:
        left = i64(0)
        if i < array_len(xs):
            left = u32_i64(array_get(xs, i))
        left = (left ^ flip_x) + carry_x
        carry_x = i64_shr_u(left, i64(32))
        right = i64(0)
        if i < array_len(ys):
            right = u32_i64(array_get(ys, i))
        right = (right ^ flip_y) + carry_y
        carry_y = i64_shr_u(right, i64(32))
        value = bits_by(left, right, op) & i64(4294967295)
        value = (value ^ flip) + carry
        carry = i64_shr_u(value, i64(32))
        array_set(digits, i, i64_i32(value))
        i += 1
    return normal(flip != i64(0), digits)


def bits_by(x: I64, y: I64, op: int) -> I64:
    """The operation of `bitwise` on two numbers of 64 bits."""
    if op == 0:
        return x & y
    if op == 1:
        return (x ^ y) ^ (x & y)
    return x ^ y


def power(a: object, b: object) -> object:
    """`a ** b` of two `int`s of the program, which is a `float` for a negative `b`."""
    if is_negative(b):
        return big_float(a) ** big_float(b)
    exp = plain_int(b)
    if isinstance(exp, int) and exp == 0:
        return 1
    xs = digits_of(a)
    if array_len(xs) == 0:
        return 0
    # The factor of 2 in the base goes by a shift.
    zeros = int_of_i64(low_zeros(xs))
    return left_shift(odd_power(right_shift(a, zeros), exp), multiply(exp, zeros))


def odd_power(x: Integer, exp: Integer) -> Integer:
    """`x ** exp` by squares, for an odd `x` and an `exp` above 0."""
    if isinstance(x, int) and (x == 1 or x == -1):
        if x == -1 and bit_at(digits_of(exp), 0):
            return -1
        return 1
    if isinstance(exp, int):
        bit = 1
        while bit <= exp // 2:
            bit *= 2
        result = x
        while bit > 1:
            bit = bit // 2
            result = multiply(result, result)
            if exp & bit != 0:
                result = multiply(result, x)
        return result
    # The result has more than 2^30 bits, and the products would not end.
    raise MemoryError()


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
    if isinstance(mod, int):
        if mod == 0:
            raise ValueError("pow() 3rd argument cannot be 0")
        if mod == 1 or mod == -1:
            return 0
    x = modulo(base, mod)
    if is_negative(exp):
        x = inverse_mod(x, mod)
    digits = digits_of(exp)
    count = i64_int(digits_bits(digits))
    # Below this size the powers of the table cost more than they save.
    window = 5 if count > 60 else 1
    # The odd powers of `x` below 2^window.
    powers: Array[Integer] = array_new(1 << (window - 1))
    array_set(powers, 0, x)
    if window > 1:
        step = modulo(multiply(x, x), mod)
        i = 1
        while i < array_len(powers):
            x = modulo(multiply(x, step), mod)
            array_set(powers, i, x)
            i += 1
    result = modulo(1, mod)
    while count > 0:
        # The next bits, up to `window` of them, which end in a 1, or a single 0.
        end = count - 1
        if bit_at(digits, end):
            end = max(count - window, 0)
        while end < count - 1 and not bit_at(digits, end):
            end += 1
        bits = 0
        while count > end:
            count -= 1
            bits = bits * 2
            if bit_at(digits, count):
                bits += 1
            result = modulo(multiply(result, result), mod)
        if bits > 0:
            result = modulo(multiply(result, array_get(powers, bits // 2)), mod)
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


def inverse_mod(a: Integer, mod: Integer) -> Integer:
    """A value whose product with `a` is 1 modulo `mod`, for an `a` in the range of `% mod`, by the
    algorithm of Euclid. Each rest keeps the sign of `mod`, and `t1 * a` is `r1` modulo `mod`."""
    r0: Integer = mod
    r1 = a
    t0: Integer = 0
    t1: Integer = 1
    while not (isinstance(r1, int) and -1 <= r1 <= 1):
        q, rest = divmod_of(r0, r1)
        t = subtract(t0, multiply(q, t1))
        r0 = r1
        r1 = rest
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
    if not is_negative(digits):
        return n
    # Below half of the power of 10, which has more than 3 bits for each of its zeros. CPython
    # computes the power.
    if not isinstance(digits, int) or digits < -(i64_int(bits_of(n)) // 3) - 1:
        return 0
    scale = left_shift(odd_power(5, -digits), -digits)
    q, rest = divmod_of(n, scale)
    down = subtract(n, rest)
    order = compare_digits(digits_of(add(rest, rest)), digits_of(scale))
    if order > 0 or (order == 0 and modulo(q, 2) == 1):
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
    if is_negative(a):
        return subtract(0, a)
    return plain_int(a)


def plain_int(x: object) -> Integer:
    """`x`, an `int` of the program, where a `bool` or a member of an `IntEnum` is its `int`."""
    if isinstance(x, BigInt):
        return x
    return as_int(x)


def normal(negative: bool, digits: Array[I32]) -> Integer:
    """The `int` of the program with the sign and the `digits`, whose last ones may be 0."""
    n = used(digits, array_len(digits))
    if n < 3:
        value = low(digits)
        if negative:
            value = negated(value)
        # 0, or a number whose sign is the bit at the top.
        if value == i64(0) or (value < i64(0)) == negative:
            return int_of_i64(value)
    if n < array_len(digits):
        digits = resized(digits, n)
    if negative:
        return BigInt(i64(-1), digits)
    return BigInt(i64(1), digits)


def int_of_i64(x: I64) -> Integer:
    """The `int` of the program that `x` is."""
    # The sum has a bit above the lowest 31 for an `x` outside 31 bits.
    if (x + i64(1073741824)) & i64(-2147483648) == i64(0):
        return i64_int(x)
    none: Array[I32] = array_new(0)
    return BigInt(x, none)


def negated(x: I64) -> I64:
    return i64(0) - x


def method_hash(x: Integer) -> I64:
    """The `hash` of an object whose `__hash__` gives `x`, as `slot_tp_hash` of CPython takes it:
    an `x` of 64 bits as it is, with -2 for -1, and the `hash` of another one."""
    if not isinstance(x, BigInt):
        return hash_of(x)
    if array_len(x.digits) > 0:
        return x.hash()
    return x.value


def fits(n: BigInt, bits: int) -> bool:
    """Returns `True` if `n` fits in a number of C with a sign and `bits` bits more, below 63,
    `False` otherwise."""
    # The bits from the one at `bits` on are the ones of the sign.
    rest = n.value >> i64(bits)
    return array_len(n.digits) == 0 and (rest == i64(0) or rest == i64(-1))


def low(digits: Array[I32]) -> I64:
    """The number of the first two of `digits`, without a sign."""
    n = array_len(digits)
    if n == 0:
        return i64(0)
    value = u32_i64(array_get(digits, 0))
    if n > 1:
        value = value + (u32_i64(array_get(digits, 1)) << i64(32))
    return value


def add_signed(a: object, b: object, negative: bool) -> Integer:
    """`a` plus the absolute value of `b` with the sign of `negative`."""
    xs = digits_of(a)
    ys = digits_of(b)
    if array_len(xs) == 0:
        # The opposite of a large number shares its digits.
        return normal(negative, ys)
    if is_negative(a) == negative:
        return normal(negative, sum_digits(xs, ys))
    if compare_digits(xs, ys) >= 0:
        return normal(not negative, difference(xs, ys))
    return normal(negative, difference(ys, xs))


def sum_digits(xs: Array[I32], ys: Array[I32]) -> Array[I32]:
    """The digits of the sum of the numbers of `xs` and `ys`."""
    if array_len(xs) < array_len(ys):
        return sum_digits(ys, xs)
    n = array_len(xs)
    m = array_len(ys)
    digits: Array[I32] = array_new(n)
    carry = i64(0)
    i = 0
    while i < m:
        value = u32_i64(array_get(xs, i)) + u32_i64(array_get(ys, i)) + carry
        array_set(digits, i, i64_i32(value))
        carry = i64_shr_u(value, i64(32))
        i += 1
    while i < n and carry != i64(0):
        value = u32_i64(array_get(xs, i)) + carry
        array_set(digits, i, i64_i32(value))
        carry = i64_shr_u(value, i64(32))
        i += 1
    array_copy(digits, i, xs, i, n - i)
    if carry != i64(0):
        digits = resized(digits, n + 1)
        array_set(digits, n, i64_i32(carry))
    return digits


def successor(xs: Array[I32]) -> Array[I32]:
    """The digits of the number of `xs` plus 1."""
    one: Array[I32] = array_new(1)
    array_set(one, 0, i32(1))
    return sum_digits(xs, one)


def difference(xs: Array[I32], ys: Array[I32]) -> Array[I32]:
    """The digits of the number of `xs` minus the one of `ys`, which is not above it."""
    n = array_len(xs)
    m = array_len(ys)
    digits: Array[I32] = array_new(n)
    # 0 or -1.
    carry = i64(0)
    i = 0
    while i < m:
        value = u32_i64(array_get(xs, i)) - u32_i64(array_get(ys, i)) + carry
        array_set(digits, i, i64_i32(value))
        carry = value >> i64(32)
        i += 1
    while i < n and carry != i64(0):
        value = u32_i64(array_get(xs, i)) + carry
        array_set(digits, i, i64_i32(value))
        carry = value >> i64(32)
        i += 1
    array_copy(digits, i, xs, i, n - i)
    return digits


class Division:
    """The division of two `int`s of the program, whose quotient goes down and whose rest has the
    sign of the divisor. `message` is the one of the error for a divisor of 0."""

    # The sign of the dividend and the one of the divisor.
    a_negative: bool
    b_negative: bool
    divisor: Array[I32]
    # The ones of the division of the absolute values.
    quotient_digits: Array[I32]
    rest_digits: Array[I32]

    def __init__(self, a: object, b: object, message: str) -> None:
        xs = digits_of(a)
        self.a_negative = is_negative(a)
        self.b_negative = is_negative(b)
        self.divisor = digits_of(b)
        if array_len(self.divisor) == 0:
            raise ZeroDivisionError(message)
        self.quotient_digits = new_quotient(xs, self.divisor)
        self.rest_digits = divide_into(self.quotient_digits, xs, self.divisor)

    def goes_down(self) -> bool:
        """Returns `True` if the exact quotient is below 0 and not whole, `False` otherwise."""
        return self.a_negative != self.b_negative and not is_zero(self.rest_digits)

    def quotient(self) -> Integer:
        digits = self.quotient_digits
        if self.goes_down():
            digits = successor(digits)
        return normal(self.a_negative != self.b_negative, digits)

    def rest(self) -> Integer:
        digits = self.rest_digits
        if self.goes_down():
            digits = difference(self.divisor, digits)
        return normal(self.b_negative, digits)


def is_zero(digits: Array[I32]) -> bool:
    return used(digits, array_len(digits)) == 0


def new_quotient(xs: Array[I32], ys: Array[I32]) -> Array[I32]:
    """An array for the digits of the quotient of `xs` by `ys`, of one digit at least."""
    n = array_len(xs) - array_len(ys) + 1
    return zeros(max(n, 1))


def divide_into(quotient: Array[I32], xs: Array[I32], ys: Array[I32]) -> Array[I32]:
    """Puts the quotient of `xs` by `ys` into `quotient`, from `new_quotient`, and returns the
    rest. `ys` is not 0 and its last digit is not 0."""
    n = array_len(ys)
    m = array_len(xs)
    if m < n:
        return xs
    if n == 1:
        rest: Array[I32] = array_new(1)
        last = divide_by_digit(quotient, xs, u32_i64(array_get(ys, 0)))
        array_set(rest, 0, i64_i32(last))
        return rest
    # Algorithm D of Knuth, in section 4.3.1 of volume 2 of The Art of Computer Programming. The
    # last digit of the divisor has to have its high bit, so that a guess is 2 above at most.
    bits = i64_clz(u32_i64(array_get(ys, n - 1))) - i64(32)
    u = shifted_left(xs, bits)
    v = shifted_left(ys, bits)
    v1 = u32_i64(array_get(v, n - 1))
    v2 = u32_i64(array_get(v, n - 2))
    inverted: Array[I32] = array_new(n)
    i = 0
    while i < n:
        array_set(inverted, i, i64_i32(u32_i64(array_get(v, i)) ^ i64(-1)))
        i += 1
    j = m - n
    while j >= 0:
        top = u32_i64(array_get(u, j + n))
        q = guess(u, top, j + n, v1, v2)
        # `u - q * v` is `u + q * inverted + q - q * 2^(32 * n)`.
        top = top + add_row(u, j, inverted, 0, n, q, q) - q
        array_set(u, j + n, i64_i32(top))
        if top < i64(0):
            q = q - i64(1)
            # The last digit of `v` is 0, and what the sum carries out of it is dropped.
            add_part(u, j, v, 0, n + 1)
        array_set(quotient, j, i64_i32(q))
        j -= 1
    return resized(shifted_right(u, bits), n)


def guess(u: Array[I32], top: I64, at: int, v1: I64, v2: I64) -> I64:
    """The digit of the quotient, or the one above it, by `top`, the digit of `u` at `at`, the two
    digits before it, and the last two digits of the divisor, `v1` and `v2`."""
    value = (top << i64(32)) + u32_i64(array_get(u, at - 1))
    third = u32_i64(array_get(u, at - 2))
    q = i64_div_u(value, v1)
    rest = value - q * v1
    # `rest` and `q` below 2^32 keep the two products in 64 bits.
    while rest < i64(4294967296) and (
        i64(4294967295) < q or i64_lt_u((rest << i64(32)) + third, q * v2)
    ):
        q = q - i64(1)
        rest = rest + v1
    return q


def divide_by_digit(quotient: Array[I32], xs: Array[I32], y: I64) -> I64:
    """Puts the quotient of `xs` by `y`, a digit, into `quotient`, and returns the rest."""
    rest = i64(0)
    i = array_len(xs)
    while i > 0:
        i -= 1
        value = (rest << i64(32)) + u32_i64(array_get(xs, i))
        q = i64_div_u(value, y)
        array_set(quotient, i, i64_i32(q))
        rest = value - q * y
    return rest


def digits_bits(digits: Array[I32]) -> I64:
    """The number of bits of the number of `digits`, whose last digit is not 0."""
    n = array_len(digits)
    if n == 0:
        return i64(0)
    return (i64(n + 1) << i64(5)) - i64_clz(u32_i64(array_get(digits, n - 1)))


def bit_at(digits: Array[I32], i: int) -> bool:
    """Returns `True` if the bit `i` of the number of `digits` is 1, `False` otherwise."""
    digit = u32_i64(array_get(digits, i // 32))
    return i64_shr_u(digit, i64(i % 32)) & i64(1) != i64(0)


def low_zeros(digits: Array[I32]) -> I64:
    """The number of bits of 0 below the first bit of 1 of the number of `digits`, which is not
    0."""
    i = 0
    while array_get(digits, i) == i32(0):
        i += 1
    digit = u32_i64(array_get(digits, i))
    # A number and its opposite have only the lowest bit of 1 in common.
    return (i64(i) << i64(5)) + i64(63) - i64_clz(digit & negated(digit))


def shifted_left(xs: Array[I32], count: I64) -> Array[I32]:
    """The digits of the number of `xs` times 2 to the `count`, which is below 2^32. The last one
    may be 0."""
    zero_digits = i64_int(i64_shr_u(count, i64(5)))
    bits = count & i64(31)
    n = array_len(xs)
    digits = zeros(zero_digits + n + 1)
    carry = i64(0)
    i = 0
    at = zero_digits
    while i < n:
        value = (u32_i64(array_get(xs, i)) << bits) + carry
        array_set(digits, at, i64_i32(value))
        carry = i64_shr_u(value, i64(32))
        i += 1
        at += 1
    array_set(digits, at, i64_i32(carry))
    return digits


def shifted_right(xs: Array[I32], count: I64) -> Array[I32]:
    """The digits of the number of `xs` without its low `count` bits, which are fewer than the
    ones of the digits. The last one may be 0."""
    dropped = i64_int(i64_shr_u(count, i64(5)))
    bits = count & i64(31)
    n = array_len(xs) - dropped
    digits: Array[I32] = array_new(n)
    high = i64(0)
    i = n
    while i > 0:
        i -= 1
        value = (high << i64(32)) + u32_i64(array_get(xs, i + dropped))
        array_set(digits, i, i64_i32(i64_shr_u(value, bits)))
        high = value & i64(4294967295)
    return digits


def used(digits: Array[I32], n: int) -> int:
    """The number of the first `n` of `digits` without the last ones that are 0."""
    while n > 0 and array_get(digits, n - 1) == i32(0):
        n -= 1
    return n


def trimmed(digits: Array[I32]) -> Array[I32]:
    """`digits` without the last ones that are 0."""
    n = used(digits, array_len(digits))
    if n == array_len(digits):
        return digits
    return resized(digits, n)


def float_of(x: Integer) -> float:
    """`float(x)`, the nearest `float`, a tie to the even."""
    if isinstance(x, int):
        return float(x)
    return big_float(x)


def big_float(x: object) -> float:
    """The `float` nearest to `x`, an `int` of the program, a tie to the even."""
    if holds_i64(x):
        return i64_float(i64_of(x))
    digits = digits_of(x)
    if i64(1024) < digits_bits(digits):
        int_too_large()
    top, k = scaled(digits)
    value = times_power(top, k)
    if value > 1.7976931348623157e308:
        int_too_large()
    if is_negative(x):
        return -value
    return value


def scaled(digits: Array[I32]) -> tuple[float, int]:
    """The number of `digits` with the bits of a `float`, a tie to the even, as a `float` times 2 to
    an `int`. The `float` goes from 2^63 to 2^64 when the `int` is not 0."""
    n = array_len(digits)
    if n < 3:
        return u64_float(low(digits)), 0
    # The first 64 bits. The last one is 1 when the bits after them are not all 0.
    last = u32_i64(array_get(digits, n - 1))
    bits = i64_clz(last)
    top = (
        (last << bits)
        + (u32_i64(array_get(digits, n - 2)) << (bits - i64(32)))
        + i64_shr_u(u32_i64(array_get(digits, n - 3)), i64(64) - bits)
    )
    k = digits_bits(digits) - i64(64)
    if low_zeros(digits) < k:
        top = top - (top & i64(1)) + i64(1)
    return u64_float(top), i64_int(k)


def int_too_large() -> NoReturn:
    raise OverflowError("int too large to convert to float")


def int_of_float(x: float) -> Integer:
    """`int(x)`, which drops the fraction."""
    if -9223372036854775808.0 <= x < 9223372036854775808.0:
        return int_of_i64(float_i64(x))
    if x != x:  # noqa: PLR0124 -- only NaN differs from itself, and math is not imported
        raise ValueError("cannot convert float NaN to integer")
    if x - x != 0.0:
        raise OverflowError("cannot convert float infinity to integer")
    # Each division by 2^32 is exact, and it stops from 2^31 to 2^63, where the bits of a `float`
    # reach one digit more below the unit.
    top = abs(x)
    count = 0
    while top >= 9223372036854775808.0:
        top /= 4294967296.0
        count += 1
    digits = zeros(count + 2)
    high = float_i64(top)
    below = float_i64((top - i64_float(high)) * 4294967296.0)
    array_set(digits, count - 1, i64_i32(below))
    array_set(digits, count, i64_i32(high))
    array_set(digits, count + 1, i64_i32(i64_shr_u(high, i64(32))))
    return normal(x < 0.0, digits)


def divide_digits(xs: Array[I32], ys: Array[I32]) -> float:
    """The `float` nearest to the quotient of `xs` by `ys`, whose last digits are not 0."""
    more_bits = digits_bits(xs) - digits_bits(ys)
    if i64(1024) < more_bits:
        quotient_too_large()
    # The quotient by 2^k has 55 or 56 bits, two more than a `float`, and fewer below the least
    # normal `float`. The last one is 1 when the bits after it are not all 0.
    k = -1076
    if i64(-1021) < more_bits:
        k = i64_int(more_bits) - 55
    if k > 0:
        ys = trimmed(shifted_left(ys, i64(k)))
    else:
        xs = trimmed(shifted_left(xs, i64(-k)))
    digits = new_quotient(xs, ys)
    rest = divide_into(digits, xs, ys)
    quotient = low(digits)
    if quotient & i64(1) == i64(0) and not is_zero(rest):
        quotient = quotient + i64(1)
    if k == -1076 and quotient < i64(36028797018963968):
        # The least `float` above 0 is 2^-1074, so the value has to be a multiple of 4.
        last = i64_int(quotient & i64(7))
        quotient = quotient - (quotient & i64(3))
        if last == 3 or last >= 6:
            quotient = quotient + i64(4)
    value = times_power(i64_float(quotient), k)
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
    """The `str` of `a`, by the digits of `a` in the base 10^9."""
    digits = digits_of(a)
    # 10^4300 has 14285 bits.
    if i64(14285) < digits_bits(digits):
        too_many_digits()
    n = array_len(digits)
    rests = copied(digits)
    # Two parts of 9 decimal digits have 59 bits, and each pass gives two parts.
    parts: Array[int] = array_new(n * 64 // 59 + 3)
    count = 0
    billion = i64(1000000000)
    while n > 0:
        # Two divisions in one pass, the second one of the quotient of the first.
        first = i64(0)
        second = i64(0)
        i = n
        while i > 0:
            i -= 1
            value = (first << i64(32)) + u32_i64(array_get(rests, i))
            q = i64_div_u(value, billion)
            first = value - q * billion
            value = (second << i64(32)) + q
            q = i64_div_u(value, billion)
            second = value - q * billion
            array_set(rests, i, i64_i32(q))
        array_set(parts, count, i64_int(first))
        array_set(parts, count + 1, i64_int(second))
        count += 2
        n = used(rests, n)
    if array_get(parts, count - 1) == 0:
        count -= 1
    top = str(array_get(parts, count - 1))
    length = len(top) + (count - 1) * 9
    if length > 4300:
        too_many_digits()
    start = 0
    if is_negative(a):
        start = 1
    out = builder_new(start + length)
    if is_negative(a):
        out[0] = 45
    i = start + length - 1
    j = 0
    while j < count:
        part = array_get(parts, j)
        k = 0
        while k < 9 and i >= start:
            above = part // 10
            out[i] = 48 + part - above * 10
            part = above
            i -= 1
            k += 1
        j += 1
    return builder_done(out)


def too_many_digits() -> NoReturn:
    raise ValueError(
        "Exceeds the limit (4300 digits) for integer string conversion; use "
        "sys.set_int_max_str_digits() to increase the limit"
    )
