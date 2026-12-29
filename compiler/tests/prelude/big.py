"""Runs the functions of `big.py` of the prelude in CPython 3.13, on numbers around the powers of 2
and random ones, and compares each result with the one of the `int` of CPython. The digits are
`Small`, whose operators stop the test outside 31 bits, as the `int` of the prelude does."""

import math
import os
import random
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import intrinsics
from prelude import install, report

install(sys.argv[1], sys.argv[2])

from __spython_prelude__ import big

SMALL = 1 << 30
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


for name in ["add", "sub", "mul", "floordiv", "mod"]:
    for method in [f"__{name}__", f"__r{name}__"]:
        setattr(Small, method, checked(method))


def to_big(n):
    """`n` as the prelude holds it, a `Small` or a `BigInt`."""
    if -SMALL <= n < SMALL:
        return Small(n)
    digits = []
    m = abs(n)
    while m:
        digits.append(Small(m & 32767))
        m >>= 15
    array = intrinsics.array_new(len(digits))
    array.items[:] = digits
    return big.BigInt(n < 0, array)


def numbers():
    """The table of the numbers, and random ones of up to 1200 bits with digits of 0 and 32767."""
    powers = [15, 30, 31, 45, 53, 54, 60, 61, 62, 63, 64, 75, 1023, 1024, 1050]
    found = {0, 1, 10**400}
    for k in powers:
        found.update((1 << k) + d for d in (-2, -1, 0, 1, 2))
    prime = (1 << 61) - 1
    found.update(prime * k + d for k in (1, 2, prime) for d in (-1, 0, 1))
    for _ in range(RANDOM):
        n = 0
        for _ in range(random.randint(1, random.choice([3, 5, 80]))):
            n = n << 15 | random.choice([0, 32767, random.randrange(32768)])
        found.add(n)
    return sorted({s * n for n in found for s in (1, -1)})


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


def main():
    seed = int(os.environ.get("BIG_SEED", "21"))
    random.seed(seed)
    failures = []

    def check(name, args, found, expected):
        if found != expected:
            failures.append((seed, name, args, found, expected))

    table = numbers()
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
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())
