"""Runs the functions of `big.py` of the prelude in CPython 3.13, on numbers around the powers of 2
and random ones, and compares each result with the one of the `int` of CPython. An `int` of 31
bits is a `Small`, whose operators stop the test outside 31 bits, as the `int` of the prelude does."""

import math
import operator
import os
import random
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import intrinsics
from prelude import install, report

install(sys.argv[1], sys.argv[2])

from __spython_prelude__ import digits


def zeros(count):
    """`zeros` of `digits.py`. The array of the model does not know the type of its items."""
    array = intrinsics.array_new(count)
    array.items[:] = [intrinsics.i32(0)] * count
    return array


vars(digits)["zeros"] = zeros

from __spython_prelude__ import big, float as float_module, int as int_module, products

SMALL = 1 << 30
# The largest digit.
MOST = (1 << 32) - 1
RANDOM = 1500


def checked(name):
    of_int = getattr(int, name)

    def method(self, other):
        n = of_int(self, other)
        if n is NotImplemented:
            return n
        assert -SMALL <= n < SMALL, (name, self, other)
        return Small(n)

    return method


class Small(int):
    """An `int` whose arithmetic gives a `Small`, and fails outside 31 bits."""


for name in ["add", "sub", "mul", "floordiv", "mod", "and", "or", "xor", "rshift"]:
    for method in [f"__{name}__", f"__r{name}__"]:
        setattr(Small, method, checked(method))


def to_big(n):
    """`n` as the prelude holds it, a `Small` or a `BigInt`."""
    if -SMALL <= n < SMALL:
        return Small(n)
    if -(1 << 63) <= n < 1 << 63:
        return big.BigInt(intrinsics.i64(n), intrinsics.array_new(0))
    digits = []
    m = abs(n)
    while m:
        digits.append(intrinsics.i32(m & MOST))
        m >>= 32
    array = intrinsics.array_new(len(digits))
    array.items[:] = digits
    return big.BigInt(intrinsics.i64(-1 if n < 0 else 1), array)


def edges():
    """The numbers around the powers of 2 and the multiples of the prime of the hash."""
    powers = [15, 30, 31, 32, 53, 54, 61, 62, 63, 64, 65, 95, 96, 1023, 1024, 1050]
    found = {0, 1, 10**400}
    for k in powers:
        found.update((1 << k) + d for d in (-2, -1, 0, 1, 2))
    prime = (1 << 61) - 1
    found.update(prime * k + d for k in (1, 2, prime) for d in (-1, 0, 1))
    return sorted({s * n for n in found for s in (1, -1)})


def randoms():
    """Random numbers of up to 1200 bits with digits of 0 and 2^32 - 1."""
    found = set()
    for _ in range(RANDOM):
        n = 0
        for _ in range(random.randint(1, random.choice([2, 3, 38]))):
            n = n << 32 | random.choice([0, 1, 1 << 31, MOST, random.getrandbits(32)])
        found.add(n)
    return sorted({s * n for n in found for s in (1, -1)})


def plain(x):
    """The `int` of `x`, a result of the prelude, which has to be in its one form."""
    if not isinstance(x, big.BigInt):
        assert -SMALL <= x < SMALL, x
        return int(x)
    items = x.digits.items
    if not items:
        n = x.value.value
        assert not -SMALL <= n < SMALL, n
        return n
    digits = [intrinsics.u32_i64(digit).bits for digit in items]
    assert digits[-1] != 0, digits
    n = sum(digit << 32 * i for i, digit in enumerate(digits))
    assert abs(x.value.value) == 1, x.value.value
    n *= x.value.value
    assert not -(1 << 63) <= n < 1 << 63, n
    return n


def result(function, a, b, of=int):
    """What `function` gives for `a` and `b`, with the sign of a zero, or its error. `of` makes an
    `int` of each part."""
    try:
        x = function(a, b)
    except (ArithmeticError, MemoryError, ValueError) as error:
        return f"{type(error).__name__}: {error}"
    if isinstance(x, tuple):
        return tuple(of(part) for part in x)
    return x.hex() if isinstance(x, float) else of(x)


def quotients():
    """Pairs whose quotient has digits that the first guess misses, or is near a tie or near an
    edge of the range of a `float`."""
    pairs = []
    for _ in range(400):
        y = 1
        for _ in range(random.randint(1, 4)):
            y = y << 32 | random.choice([0, 1, 1 << 31, MOST, random.getrandbits(32)])
        q = 0
        for _ in range(random.randint(1, 5)):
            q = q << 32 | random.choice([0, 1, MOST - 1, MOST, random.getrandbits(32)])
        pairs.append((q * y + random.choice([0, 1, y - 1]), y))
        # A quotient of 54 bits is halfway between two `float`s when it is odd.
        half = random.randrange(1 << 53, 1 << 54) | 1
        pairs.append((half * y + random.choice([-1, 0, 1]), y))
        pairs.append(
            ((half * y << 100) + random.choice([-1, 0, 1]), y << random.randint(0, 100))
        )
        # Around the least `float`s, where the last bit is 2^-1074.
        count = random.choice([1074, 1075, 1076, random.randint(1020, 1130)])
        small = random.choice(
            [1, 2, 3, 5, half, random.getrandbits(random.randint(1, 60)) + 1]
        )
        pairs.append((small * y + random.choice([-1, 0, 1]), y << count))
        # Around the largest `float`.
        top = random.choice([(1 << 54) - 1, (1 << 54) - 2, (1 << 55) - 1, half])
        pairs.append(
            ((top * y << random.randint(968, 972)) + random.choice([-1, 0, 1]), y)
        )
    return [(n * random.choice([1, -1]), x * random.choice([1, -1])) for n, x in pairs]


def long_products():
    """Pairs that the algorithm of Karatsuba multiplies, of the same size and of others, with long
    runs of digits of 0 and 2^32 - 1, where the two halves are equal or one digit is short."""
    cut, square_cut = products.CUT, products.SQUARE_CUT

    def number(count):
        n = 0
        while count > 0:
            run = random.randint(1, count)
            count -= run
            some = random.getrandbits(32 * run)
            n = n << 32 * run | random.choice([0, (1 << 32 * run) - 1, some, some])
        return n

    pairs = []
    for n in [cut - 1, cut, cut + 1, 2 * cut - 1, square_cut, square_cut + 1, 200]:
        for m in [n, n, n, cut, n + 1, 2 * n, 2 * n + cut - 1, 3 * n + cut]:
            pairs.append((number(n), -number(m)))
        same_halves = number(n // 2)
        pairs.append((same_halves << 32 * (n // 2) | same_halves, number(n)))
        pairs.append(((1 << 32 * n) - 1, (1 << 32 * n) - 1))
    return pairs


def shifts():
    """Counts of a shift: the ones around the ends of a digit, the ones whose result does not fit in
    the memory, around the largest one that CPython counts, and the ones below 0."""
    most = ((1 << 61) - 8) * 30
    return [
        *range(70),
        *(1200 + d for d in range(-2, 35)),
        *(most + d for d in (-31, -30, -29, -1, 0, 1, 30)),
        1 << 45,
        1 << 63,
        1 << 70,
        1 << 2000,
        True,
        -1,
        -(1 << 70),
    ]


def powers():
    """Pairs of a base and an exponent whose power CPython computes in a moment."""
    pairs = []
    for n in [0, 1, 2, 3, 6, 10, 12, 32767, 32768, 1 << 30, (1 << 61) - 1, 3 << 77]:
        for k in [0, 1, 2, 3, 14, 15, 16, 31, 100, 257]:
            pairs += [(n, k), (-n, k), (n, -k), (-n, -k)]
    for k in [1 << 30, 1 << 70, (1 << 70) + 1, 10**400, -(1 << 70), -(10**400)]:
        pairs += [(0, k), (1, k), (-1, k)]
    # A base whose last digit is 1.
    pairs += [(3, 40000), (-(1 << 32) - 1, 1001)]
    for n in [*edges(), *random.sample(randoms(), 60)]:
        pairs += [(n, k) for k in (True, 2, random.randrange(3, 9), -1, -2)]
        pairs += [(k, n) for k in (0, 1, -1, True)]
    return pairs


def moduli():
    """The three arguments of `pow`, with bases that have an inverse and ones that do not."""
    found = []
    table = [
        0,
        1,
        2,
        3,
        7,
        15,
        1073741789,
        (1 << 61) - 1,
        1 << 64,
        (1 << 70) + 1,
        3**200,
    ]
    for m in table:
        for _ in range(12):
            base = random.choice([random.choice(table), random.getrandbits(90)])
            exp = random.choice([0, 1, 2, 3, 31, 1 << 31, random.getrandbits(80)])
            signs = [random.choice([1, -1]) for _ in range(3)]
            found.append((base * signs[0], exp * signs[1], m * signs[2]))
    return found


def digits_of(n, base):
    """`n` in `base`, with an underscore between some digits."""
    text = ""
    while n or not text:
        n, d = divmod(n, base)
        text = (
            "0123456789abcdefghijklmnopqrstuvwxyz"[d]
            + random.choice(["", "", "_"])
            + text
        )
    return text.strip("_")


def order(a, b):
    """What `compare` of the prelude gives."""
    return -1 if a < b else 1 if a > b else 0 if a == b else 2


def floats_near(n):
    """The `float`s beside `n`, and `n` with a fraction."""
    try:
        x = float(n)
    except OverflowError:
        return [sys.float_info.max, -sys.float_info.max]
    return [x, math.nextafter(x, math.inf), math.nextafter(x, -math.inf), x + 0.5, -x]


def floats():
    """The `float`s beside each edge and random ones of any exponent."""
    found = [math.nan, math.inf, -math.inf, 0.5, 1.5, 2.5, 5e-324, sys.float_info.max]
    for n in edges():
        found += [x + d for x in floats_near(n) for d in (0.0, 0.5, -0.5)]
    for _ in range(300):
        x = math.ldexp(random.getrandbits(53), random.randint(-1074, 970))
        found += [x, -x, random.uniform(-1e12, 1e12)]
    return found


def machine_checks(check):
    """The model of the instructions of WASM on the limits of 64 bits."""
    least, most = -(1 << 63), (1 << 63) - 1
    i64 = intrinsics.i64
    for name, args, expected in [
        ("i64_div_s", (-7, 2), -3),
        ("i64_div_s", (least, 1), least),
        ("i64_rem_s", (-7, 2), -1),
        ("i64_rem_s", (7, -2), 1),
        ("i64_rem_s", (least, -1), 0),
        ("i64_div_u", (-1, 2), most),
        ("i64_rem_u", (-1, 10), 5),
        ("i64_clz", (0,), 64),
        ("i64_clz", (1,), 63),
        ("i64_clz", (least,), 0),
        ("i64_lt_u", (1, -1), True),
        ("i64_lt_u", (-1, 1), False),
        ("i64_i32", ((1 << 40) + (1 << 31),), -(1 << 31)),
        ("i64_float", (most,), 2.0**63),
        ("i64_float", ((1 << 53) + 1,), 2.0**53),
        ("u64_float", (-1,), 2.0**64),
    ]:
        found = getattr(intrinsics, name)(*map(i64, args))
        check(name, args, getattr(found, "value", found), expected)
    check("u32_i64", -1, intrinsics.u32_i64(intrinsics.i32(-1)).value, (1 << 32) - 1)
    check("float_i64", -1.5, intrinsics.float_i64(-1.5).value, -1)
    check("i64_sub", least, (i64(least) - i64(1)).value, most)
    check("i64_shr", -3, (i64(-3) >> i64(1)).value, -2)
    check("i64_lt", least, i64(least) < i64(0), True)


def main():
    seed = int(os.environ.get("BIG_SEED", "21"))
    random.seed(seed)
    failures = []

    def check(name, args, found, expected):
        if found != expected:
            failures.append((seed, name, args, found, expected))

    machine_checks(check)
    # Random digits almost never reach this step of the division.
    add_part = digits.add_part
    reached = 0

    def counted(*args):
        nonlocal reached
        reached += 1
        return add_part(*args)

    vars(digits)["add_part"] = counted
    table = edges() + randoms()
    count = 0
    for n in table:
        a = to_big(n)
        if not isinstance(a, big.BigInt):
            continue
        count += 1
        check("text", n, big.text(a), str(n))
        check("hash", n, a.hash().value, hash(n))
        others = [
            n,
            n + 1,
            n - 1,
            -n,
            0,
            1,
            -1,
            True,
            "a",
            None,
            math.inf,
            -math.inf,
            math.nan,
        ]
        others += floats_near(n) + [0.0, -0.0, 0.5, 5e-324, 1e300, sys.float_info.max]
        others += random.sample(table, 5)
        for x in others:
            b = to_big(x) if type(x) is int else x
            expected = 2 if x is None or isinstance(x, str) else order(n, x)
            check("compare", (n, x), big.compare(a, b), expected)
            expected = expected if expected in (0, 2) else -expected
            check("compare", (x, n), big.compare(b, a), expected)
    for n in table:
        # `hash` of an object calls its `__hash__`.
        expected = hash(type("Hashed", (), {"__hash__": lambda self, n=n: n})())
        check("method_hash", n, big.method_hash(to_big(n)), intrinsics.i64(expected))
        if -(1 << 63) <= n < 1 << 63:
            check("int_of_i64", n, plain(big.int_of_i64(intrinsics.i64(n))), n)
    operators = {
        "add": operator.add,
        "subtract": operator.sub,
        "multiply": operator.mul,
        "floor_divide": operator.floordiv,
        "modulo": operator.mod,
        "true_divide": operator.truediv,
        "divmod_of": divmod,
        "bit_and": operator.and_,
        "bit_or": operator.or_,
        "bit_xor": operator.xor,
    }
    # The product of two long numbers takes long here, so the operators run on fewer random ones.
    for n in edges() + random.sample(randoms(), 80):
        a = to_big(n)
        check("absolute", n, plain(big.absolute(a)), abs(n))
        # The same object goes to the square.
        check("multiply", (n, "itself"), plain(big.multiply(a, a)), n * n)
        for x in [n, 1 - n, -1, True, *random.sample(table, 2)]:
            b = x if x is True else to_big(x)
            for name, of_int in operators.items():
                found = result(getattr(big, name), a, b, plain)
                check(name, (n, x), found, result(of_int, n, x))
                found = result(getattr(big, name), b, a, plain)
                check(name, (x, n), found, result(of_int, x, n))
    for n in [True, False, *edges(), *random.sample(randoms(), 60)]:
        a = n if type(n) is bool else to_big(n)
        for x in shifts():
            b = x if x is True else to_big(x)
            for name, of_int in [
                ("left_shift", operator.lshift),
                ("right_shift", operator.rshift),
            ]:
                found = result(getattr(big, name), a, b, plain)
                check(name, (n, x), found, result(of_int, n, x))
    for n, x in long_products():
        check("multiply", (n, x), plain(big.multiply(to_big(n), to_big(x))), n * x)
        a = to_big(n)
        check("multiply", (n, "itself"), plain(big.multiply(a, a)), n * n)
    ties = [((1 << 53) + d) << k for d in (1, 3) for k in (7, 8, 20, 970)]
    for n in table + [s * (n + d) for n in ties for s in (1, -1) for d in (-1, 0, 1)]:
        found = result(lambda a, b: big.big_float(a), to_big(n), None)
        check("big_float", n, found, result(lambda a, b: float(a), n, None))
    # `code_point` gives a `Small`, so the test sees each step on the digits of a text.
    vars(int_module)["code_point"] = lambda s, i: Small(intrinsics.code_point(s, i))
    for n in edges() + random.sample(randoms(), 60):
        check("bit_length", n, plain(int_module.bit_length(to_big(n))), n.bit_length())
        check("bit_count", n, int_module.bit_count(to_big(n)), n.bit_count())
        for base in [10, 1 << random.randint(1, 5), random.randrange(2, 37)]:
            text = random.choice(["-", "+", ""]) + digits_of(abs(n), base)
            found = result(int_module.int_of_str, text, Small(base), plain)
            check("int_of_str", (text, base), found, result(int, text, base))
        size = len(str(abs(n)))
        for d in [0, 2, -1, -9, -10, 1 - size, -size, -random.randrange(1, 500)]:
            found = result(big.round_to, to_big(n), to_big(d), plain)
            check("round_to", (n, d), found, result(round, n, d))
    for n in [
        s * (d * 10**k // 2 + e)
        for d in range(1, 8)
        for k in (1, 9, 10, 40)
        for e in (-1, 0, 1)
        for s in (1, -1)
    ]:
        for d in (-1, -9, -10, -40):
            found = result(big.round_to, to_big(n), to_big(d), plain)
            check("round_to", (n, d), found, result(round, n, d))
    check(
        "round_to",
        (SMALL, 1 << 70),
        plain(big.round_to(to_big(SMALL), to_big(1 << 70))),
        SMALL,
    )
    # CPython computes the power, which does not end here.
    check(
        "round_to", (SMALL, -1 << 70), big.round_to(to_big(SMALL), to_big(-1 << 70)), 0
    )
    for x in floats():
        for name, module, of in [
            ("int_of_float", big, int),
            ("round_float", big, round),
            ("as_integer_ratio", float_module, float.as_integer_ratio),
        ]:
            found = result(lambda a, b: getattr(module, name)(a), x, None, plain)  # noqa: B023 -- it runs here
            check(name, x, found, result(lambda a, b: of(a), x, None))  # noqa: B023 -- as above
    for n, x in powers():
        a, b = to_big(n), x if x is True else to_big(x)
        found = result(big.power, a, b, plain)
        check("power", (n, x), found, result(operator.pow, n, x))
    for base, exp, mod in moduli():
        found = result(
            lambda a, b: big.power_mod(a, b, to_big(mod)),  # noqa: B023 -- it runs here
            to_big(base),
            to_big(exp),
            plain,
        )
        expected = result(lambda a, b: pow(a, b, mod), base, exp)  # noqa: B023 -- as above
        check("power_mod", (base, exp, mod), found, expected)
    for x in [False, True]:
        for y in [False, True]:
            check("bit_and", (x, y), repr(big.bit_and(x, y)), repr(x & y))
            check("bit_or", (x, y), repr(big.bit_or(x, y)), repr(x | y))
            check("bit_xor", (x, y), repr(big.bit_xor(x, y)), repr(x ^ y))
    for n, x in quotients():
        a, b = to_big(n), to_big(x)
        for name in ["floor_divide", "modulo", "true_divide"]:
            found = result(getattr(big, name), a, b, plain)
            check(name, (n, x), found, result(operators[name], n, x))
    for n in [10**4300 - 1, 1 - 10**4300]:
        check("text", "10**4300 - 1", big.text(to_big(n)), str(n))
    for n in [10**4300, -(10**4300), 10**4310, 10**9000]:
        try:
            big.text(to_big(n))
            found = None
        except ValueError as error:
            found = str(error)
        try:
            str(n)
            expected = None
        except ValueError as error:
            expected = str(error)
        check("text", len(bin(n)), found, expected)
    report(failures)
    assert count > RANDOM, count
    assert reached > 20, reached
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())
