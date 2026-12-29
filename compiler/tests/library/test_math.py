# Lib/test/test_math.py of CPython 3.13.5, with the licence in compiler/library/Lib/LICENSE.txt.
# It has the tests of the functions on an `int` of any size: `factorial`, `gcd`, `isqrt`, `lcm`, the
# logarithms, `sumprod`, `prod`, `perm` and `comb`.
# Changes: the types of the parameters, a call for each test at the end, `assertRaises` is always a
# context, a function of `math` has the name of the module in place of a local variable, `to_ulps`
# measures by the exponent, without `struct`, `assertEqual` compares the types of two values, and
# `testIsqrt` takes `MyIndexable` for `IntegerLike` and `1 << e` for `2**e`, which the checker takes
# for an `int` or a `float`.
# Out, by the checker: the calls with an argument of another type or with another number of them.
# Out, by the compiler: `Fraction`, `Decimal`, the subclass of `int`, the classes with `__mul__` as
# numbers, `prod` with a start that is no number, `BasicIterClass`, `test_sumprod_stress` and
# `test_sumprod_extended_precision_accuracy`.

import math
import unittest
from typing import Iterable, Iterator

NAN = float('nan')
INF = float('inf')
NINF = float('-inf')


# Here's a pure Python version of the math.factorial algorithm, for
# documentation and comparison purposes.
#
# Formula:
#
#   factorial(n) = factorial_odd_part(n) << (n - count_set_bits(n))
#
# where
#
#   factorial_odd_part(n) = product_{i >= 0} product_{0 < j <= n >> i; j odd} j
#
# The outer product above is an infinite product, but once i >= n.bit_length,
# (n >> i) < 1 and the corresponding term of the product is empty.  So only the
# finitely many terms for 0 <= i < n.bit_length() contribute anything.
#
# We iterate downwards from i == n.bit_length() - 1 to i == 0.  The inner
# product in the formula above starts at 1 for i == n.bit_length(); for each i
# < n.bit_length() we get the inner product for i from that for i + 1 by
# multiplying by all j in {n >> i+1 < j <= n >> i; j odd}.  In Python terms,
# this set is range((n >> i+1) + 1 | 1, (n >> i) + 1 | 1, 2).

def count_set_bits(n: int) -> int:
    """Number of '1' bits in binary expansion of a nonnnegative integer."""
    return 1 + count_set_bits(n & n - 1) if n else 0

def partial_product(start: int, stop: int) -> int:
    """Product of integers in range(start, stop, 2), computed recursively.
    start and stop should both be odd, with start <= stop.

    """
    numfactors = (stop - start) >> 1
    if not numfactors:
        return 1
    elif numfactors == 1:
        return start
    else:
        mid = (start + numfactors) | 1
        return partial_product(start, mid) * partial_product(mid, stop)

def py_factorial(n: int) -> int:
    """Factorial of nonnegative integer n, via "Binary Split Factorial Formula"
    described at http://www.luschny.de/math/factorial/binarysplitfact.html

    """
    inner = outer = 1
    for i in reversed(range(n.bit_length())):
        inner *= partial_product((n >> i + 1) + 1 | 1, (n >> i) + 1 | 1)
        outer *= inner
    return outer << (n - count_set_bits(n))


def ulp_error(expected: float, got: float) -> float:
    """The distance of two finite `float`s in units of the last place of `expected`."""
    return abs(expected - got) / 2.0 ** (math.frexp(expected)[1] - 53)


# Class providing an __index__ method.
class MyIndexable(object):
    def __init__(self, value: int) -> None:
        self.value = value

    def __index__(self) -> int:
        return self.value


class MathTests(unittest.TestCase):

    def ftest(self, name: str, got: float, expected: float) -> None:
        if got != expected and (expected == 0 or ulp_error(expected, got) > 5):
            raise AssertionError(f"{name}: expected {expected!r}, got {got!r}")

    def assertIsNaN(self, value: float) -> None:
        if not math.isnan(value):
            raise AssertionError("Expected a NaN, got {!r}.".format(value))

    def testFactorial(self) -> None:
        self.assertEqual(math.factorial(0), 1)
        total = 1
        for i in range(1, 1000):
            total *= i
            self.assertEqual(math.factorial(i), total)
            self.assertEqual(math.factorial(i), py_factorial(i))
        with self.assertRaises(ValueError):
            math.factorial(-1)
        with self.assertRaises(ValueError):
            math.factorial(-10**100)

    def testFactorialHugeInputs(self) -> None:
        # Currently raises OverflowError for inputs that are too large
        # to fit into a C long.
        with self.assertRaises(OverflowError):
            math.factorial(10**100)

    def testGcd(self) -> None:
        self.assertEqual(math.gcd(0, 0), 0)
        self.assertEqual(math.gcd(1, 0), 1)
        self.assertEqual(math.gcd(-1, 0), 1)
        self.assertEqual(math.gcd(0, 1), 1)
        self.assertEqual(math.gcd(0, -1), 1)
        self.assertEqual(math.gcd(7, 1), 1)
        self.assertEqual(math.gcd(7, -1), 1)
        self.assertEqual(math.gcd(-23, 15), 1)
        self.assertEqual(math.gcd(120, 84), 12)
        self.assertEqual(math.gcd(84, -120), 12)
        self.assertEqual(math.gcd(1216342683557601535506311712,
                             436522681849110124616458784), 32)

        x = 434610456570399902378880679233098819019853229470286994367836600566
        y = 1064502245825115327754847244914921553977
        for c in (652560,
                  576559230871654959816130551884856912003141446781646602790216406874):
            a = x * c
            b = y * c
            self.assertEqual(math.gcd(a, b), c)
            self.assertEqual(math.gcd(b, a), c)
            self.assertEqual(math.gcd(-a, b), c)
            self.assertEqual(math.gcd(b, -a), c)
            self.assertEqual(math.gcd(a, -b), c)
            self.assertEqual(math.gcd(-b, a), c)
            self.assertEqual(math.gcd(-a, -b), c)
            self.assertEqual(math.gcd(-b, -a), c)

        self.assertEqual(math.gcd(), 0)
        self.assertEqual(math.gcd(120), 120)
        self.assertEqual(math.gcd(-120), 120)
        self.assertEqual(math.gcd(120, 84, 102), 6)
        self.assertEqual(math.gcd(120, 1, 84), 1)

        self.assertEqual(math.gcd(MyIndexable(120), MyIndexable(84)), 12)

    def testIsqrt(self) -> None:
        # Test a variety of inputs, large and small.
        test_values = (
            list(range(1000))
            + list(range(10**6 - 1000, 10**6 + 1000))
            + [(1 << e) + i for e in range(60, 200) for i in range(-40, 40)]
            + [3**9999, 10**5001]
        )

        for value in test_values:
            s = math.isqrt(value)
            self.assertEqual(type(s), int)
            self.assertLessEqual(s*s, value)
            self.assertLess(value, (s+1)*(s+1))

        # Negative values
        with self.assertRaises(ValueError):
            math.isqrt(-1)

        # Integer-like things
        s = math.isqrt(True)
        self.assertEqual(type(s), int)
        self.assertEqual(s, 1)

        s = math.isqrt(False)
        self.assertEqual(type(s), int)
        self.assertEqual(s, 0)

        s = math.isqrt(MyIndexable(1729))
        self.assertEqual(type(s), int)
        self.assertEqual(s, 41)

        with self.assertRaises(ValueError):
            math.isqrt(MyIndexable(-3))

    def test_lcm(self) -> None:
        self.assertEqual(math.lcm(0, 0), 0)
        self.assertEqual(math.lcm(1, 0), 0)
        self.assertEqual(math.lcm(-1, 0), 0)
        self.assertEqual(math.lcm(0, 1), 0)
        self.assertEqual(math.lcm(0, -1), 0)
        self.assertEqual(math.lcm(7, 1), 7)
        self.assertEqual(math.lcm(7, -1), 7)
        self.assertEqual(math.lcm(-23, 15), 345)
        self.assertEqual(math.lcm(120, 84), 840)
        self.assertEqual(math.lcm(84, -120), 840)
        self.assertEqual(math.lcm(1216342683557601535506311712,
                             436522681849110124616458784),
                             16592536571065866494401400422922201534178938447014944)

        x = 43461045657039990237
        y = 10645022458251153277
        for c in (652560,
                  57655923087165495981):
            a = x * c
            b = y * c
            d = x * y * c
            self.assertEqual(math.lcm(a, b), d)
            self.assertEqual(math.lcm(b, a), d)
            self.assertEqual(math.lcm(-a, b), d)
            self.assertEqual(math.lcm(b, -a), d)
            self.assertEqual(math.lcm(a, -b), d)
            self.assertEqual(math.lcm(-b, a), d)
            self.assertEqual(math.lcm(-a, -b), d)
            self.assertEqual(math.lcm(-b, -a), d)

        self.assertEqual(math.lcm(), 1)
        self.assertEqual(math.lcm(120), 120)
        self.assertEqual(math.lcm(-120), 120)
        self.assertEqual(math.lcm(120, 84, 102), 14280)
        self.assertEqual(math.lcm(120, 0, 84), 0)

        self.assertEqual(math.lcm(MyIndexable(120), MyIndexable(84)), 840)

    def testLog(self) -> None:
        self.ftest('log(1/e)', math.log(1/math.e), -1)
        self.ftest('log(1)', math.log(1), 0)
        self.ftest('log(e)', math.log(math.e), 1)
        self.ftest('log(32,2)', math.log(32,2), 5)
        self.ftest('log(10**40, 10)', math.log(10**40, 10), 40)
        self.ftest('log(10**40, 10**20)', math.log(10**40, 10**20), 2)
        self.ftest('log(10**1000)', math.log(10**1000),
                   2302.5850929940457)
        with self.assertRaises(ValueError):
            math.log(-1.5)
        with self.assertRaises(ValueError):
            math.log(-10**1000)
        with self.assertRaises(ValueError):
            math.log(10, -10)
        with self.assertRaises(ValueError):
            math.log(NINF)
        self.assertEqual(math.log(INF), INF)
        self.assertTrue(math.isnan(math.log(NAN)))

    def testLog1p(self) -> None:
        for n in [2, 2**90, 2**300]:
            self.assertAlmostEqual(math.log1p(n), math.log1p(float(n)))
        with self.assertRaises(ValueError):
            math.log1p(-1)
        self.assertEqual(math.log1p(INF), INF)

    def testLog2(self) -> None:

        # Check some integer values
        self.assertEqual(math.log2(1), 0.0)
        self.assertEqual(math.log2(2), 1.0)
        self.assertEqual(math.log2(4), 2.0)

        # Large integer values
        self.assertEqual(math.log2(2**1023), 1023.0)
        self.assertEqual(math.log2(2**1024), 1024.0)
        self.assertEqual(math.log2(2**2000), 2000.0)

        with self.assertRaises(ValueError):
            math.log2(-1.5)
        with self.assertRaises(ValueError):
            math.log2(NINF)
        self.assertTrue(math.isnan(math.log2(NAN)))

    def testLog2Exact(self) -> None:
        # Check that we get exact equality for log2 of powers of 2.
        actual = [math.log2(math.ldexp(1.0, n)) for n in range(-1074, 1024)]
        expected = [float(n) for n in range(-1074, 1024)]
        self.assertEqual(actual, expected)

    def testLog10(self) -> None:
        self.ftest('log10(0.1)', math.log10(0.1), -1)
        self.ftest('log10(1)', math.log10(1), 0)
        self.ftest('log10(10)', math.log10(10), 1)
        self.ftest('log10(10**1000)', math.log10(10**1000), 1000.0)
        with self.assertRaises(ValueError):
            math.log10(-1.5)
        with self.assertRaises(ValueError):
            math.log10(-10**1000)
        with self.assertRaises(ValueError):
            math.log10(NINF)
        self.assertEqual(math.log(INF), INF)
        self.assertTrue(math.isnan(math.log10(NAN)))

    def testSumProd(self) -> None:
        # Core functionality
        self.assertEqual(math.sumprod(iter([10, 20, 30]), (1, 2, 3)), 140)
        self.assertEqual(math.sumprod([1.5, 2.5], [3.5, 4.5]), 16.5)
        self.assertEqual(math.sumprod([], []), 0)
        self.assertEqual(math.sumprod([-1], [1.]), -1)
        self.assertEqual(math.sumprod([1.], [-1]), -1)

        # Type preservation and coercion
        vs: list[tuple[int | float, ...]] = [
            (10, 20, 30),
            (1.5, -2.5),
            (2.5, 10),             # float/int
        ]
        for v in vs:
            for p, q in [(v, v), (v, v[::-1])]:
                expected = sum(p_i * q_i for p_i, q_i in zip(p, q, strict=True))
                actual = math.sumprod(p, q)
                self.assertEqual(expected, actual)
                self.assertEqual(type(expected), type(actual))

        # Uneven lengths
        with self.assertRaises(ValueError):
            math.sumprod([10, 20], [30])
        with self.assertRaises(ValueError):
            math.sumprod([10], [20, 30])

        # Overflows
        self.assertEqual(math.sumprod([10**20], [1]), 10**20)
        self.assertEqual(math.sumprod([1], [10**20]), 10**20)
        self.assertEqual(math.sumprod([10**10], [10**10]), 10**20)
        self.assertEqual(math.sumprod([10**7]*10**5, [10**7]*10**5), 10**19)
        with self.assertRaises(OverflowError):
            math.sumprod([10**1000], [1.0])
        with self.assertRaises(OverflowError):
            math.sumprod([1.0], [10**1000])

        # Error in iterator
        def raise_after(n: int) -> Iterator[int]:
            for i in range(n):
                yield i
            raise RuntimeError
        with self.assertRaises(RuntimeError):
            math.sumprod(range(10), raise_after(5))
        with self.assertRaises(RuntimeError):
            math.sumprod(raise_after(5), range(10))

        # Special values should give the same as the pure python recipe
        self.assertEqual(math.sumprod([10.1, math.inf], [20.2, 30.3]), math.inf)
        self.assertEqual(math.sumprod([10.1, math.inf], [math.inf, 30.3]), math.inf)
        self.assertEqual(math.sumprod([10.1, math.inf], [math.inf, math.inf]), math.inf)
        self.assertEqual(math.sumprod([10.1, -math.inf], [20.2, 30.3]), -math.inf)
        self.assertTrue(math.isnan(math.sumprod([10.1, math.inf], [-math.inf, math.inf])))
        self.assertTrue(math.isnan(math.sumprod([10.1, math.nan], [20.2, 30.3])))
        self.assertTrue(math.isnan(math.sumprod([10.1, math.inf], [math.nan, 30.3])))
        self.assertTrue(math.isnan(math.sumprod([10.1, math.inf], [20.3, math.nan])))

        # Error cases that arose during development
        p2, q2 = ((-5, -5, 10), (1.5, 4611686018427387904, 2305843009213693952))
        self.assertEqual(math.sumprod(p2, q2), 0.0)

    def test_sumprod_accuracy(self) -> None:
        self.assertEqual(math.sumprod([0.1] * 10, [1]*10), 1.0)
        self.assertEqual(math.sumprod([0.1] * 20, [True, False] * 10), 1.0)
        self.assertEqual(math.sumprod([True, False] * 10, [0.1] * 20), 1.0)
        self.assertEqual(math.sumprod([1.0, 10E100, 1.0, -10E100], [1.0]*4), 2.0)

    def test_prod(self) -> None:
        self.assertEqual(math.prod([]), 1)
        self.assertEqual(math.prod([], start=5), 5)
        self.assertEqual(math.prod(list(range(2,8))), 5040)
        self.assertEqual(math.prod(iter(list(range(2,8)))), 5040)
        self.assertEqual(math.prod(range(1, 10), start=10), 3628800)

        self.assertEqual(math.prod([1, 2, 3, 4, 5]), 120)
        self.assertEqual(math.prod([1.0, 2.0, 3.0, 4.0, 5.0]), 120.0)
        self.assertEqual(math.prod([1, 2, 3, 4.0, 5.0]), 120.0)
        self.assertEqual(math.prod([1.0, 2.0, 3.0, 4, 5]), 120.0)

        # Test overflow in fast-path for integers
        self.assertEqual(math.prod([1, 1, 2**32, 1, 1]), 2**32)
        # Test overflow in fast-path for floats
        self.assertEqual(math.prod([1.0, 1.0, 2**32, 1, 1]), float(2**32))

        self.assertEqual(math.prod([0, 1, 2, 3]), 0)
        self.assertEqual(math.prod([1, 0, 2, 3]), 0)
        self.assertEqual(math.prod([1, 2, 3, 0]), 0)

        def _naive_prod(iterable: Iterable[int | float]) -> int | float:
            start: int | float = 1
            for elem in iterable:
                start *= elem
            return start

        # Big integers

        iterable = range(1, 10000)
        self.assertEqual(math.prod(iterable), _naive_prod(iterable))
        iterable = range(-10000, -1)
        self.assertEqual(math.prod(iterable), _naive_prod(iterable))
        iterable = range(-1000, 1000)
        self.assertEqual(math.prod(iterable), 0)

        # Big floats

        floats = [float(x) for x in range(1, 1000)]
        self.assertEqual(math.prod(floats), _naive_prod(floats))
        floats = [float(x) for x in range(-1000, -1)]
        self.assertEqual(math.prod(floats), _naive_prod(floats))
        floats = [float(x) for x in range(-1000, 1000)]
        self.assertIsNaN(math.prod(floats))

        # Float tests

        self.assertIsNaN(math.prod([1, 2, 3, float("nan"), 2, 3]))
        self.assertIsNaN(math.prod([1, 0, float("nan"), 2, 3]))
        self.assertIsNaN(math.prod([1, float("nan"), 0, 3]))
        self.assertIsNaN(math.prod([1, float("inf"), float("nan"),3]))
        self.assertIsNaN(math.prod([1, float("-inf"), float("nan"),3]))
        self.assertIsNaN(math.prod([1, float("nan"), float("inf"),3]))
        self.assertIsNaN(math.prod([1, float("nan"), float("-inf"),3]))

        self.assertEqual(math.prod([1, 2, 3, float('inf'),-3,4]), float('-inf'))
        self.assertEqual(math.prod([1, 2, 3, float('-inf'),-3,4]), float('inf'))

        self.assertIsNaN(math.prod([1,2,0,float('inf'), -3, 4]))
        self.assertIsNaN(math.prod([1,2,0,float('-inf'), -3, 4]))
        self.assertIsNaN(math.prod([1, 2, 3, float('inf'), -3, 0, 3]))
        self.assertIsNaN(math.prod([1, 2, 3, float('-inf'), -3, 0, 2]))

        # Type preservation

        self.assertEqual(type(math.prod([1, 2, 3, 4, 5, 6])), int)
        self.assertEqual(type(math.prod([1, 2.0, 3, 4, 5, 6])), float)
        self.assertEqual(type(math.prod(range(1, 10000))), int)
        self.assertEqual(type(math.prod(range(1, 10000), start=1.0)), float)

    def testPerm(self) -> None:
        # Test if factorial definition is satisfied
        for n in range(500):
            for k in (range(n + 1) if n < 100 else range(30) if n < 200 else range(10)):
                self.assertEqual(math.perm(n, k),
                                 math.factorial(n) // math.factorial(n - k))

        # Test for Pascal's identity
        for n in range(1, 100):
            for k in range(1, n):
                self.assertEqual(math.perm(n, k), math.perm(n - 1, k - 1) * k + math.perm(n - 1, k))

        # Test corner cases
        for n in range(1, 100):
            self.assertEqual(math.perm(n, 0), 1)
            self.assertEqual(math.perm(n, 1), n)
            self.assertEqual(math.perm(n, n), math.factorial(n))

        # Test one argument form
        for n in range(20):
            self.assertEqual(math.perm(n), math.factorial(n))
            self.assertEqual(math.perm(n, None), math.factorial(n))

        # Raises Value error if not k or n are negative numbers
        with self.assertRaises(ValueError):
            math.perm(-1, 1)
        with self.assertRaises(ValueError):
            math.perm(-2**1000, 1)
        with self.assertRaises(ValueError):
            math.perm(1, -1)
        with self.assertRaises(ValueError):
            math.perm(1, -2**1000)

        # Returns zero if k is greater than n
        self.assertEqual(math.perm(1, 2), 0)
        self.assertEqual(math.perm(1, 2**1000), 0)

        n = 2**1000
        self.assertEqual(math.perm(n, 0), 1)
        self.assertEqual(math.perm(n, 1), n)
        self.assertEqual(math.perm(n, 2), n * (n-1))
        with self.assertRaises(OverflowError):
            math.perm(n, n)

        for n, k in (True, True), (True, False), (False, False):
            self.assertEqual(math.perm(n, k), 1)
            self.assertEqual(type(math.perm(n, k)), int)
        self.assertEqual(math.perm(MyIndexable(5), MyIndexable(2)), 20)
        for k in range(3):
            self.assertEqual(type(math.perm(MyIndexable(5), MyIndexable(k))), int)

    def testComb(self) -> None:
        # Test if factorial definition is satisfied
        for n in range(500):
            for k in (range(n + 1) if n < 100 else range(30) if n < 200 else range(10)):
                self.assertEqual(math.comb(n, k), math.factorial(n)
                    // (math.factorial(k) * math.factorial(n - k)))

        # Test for Pascal's identity
        for n in range(1, 100):
            for k in range(1, n):
                self.assertEqual(math.comb(n, k), math.comb(n - 1, k - 1) + math.comb(n - 1, k))

        # Test corner cases
        for n in range(100):
            self.assertEqual(math.comb(n, 0), 1)
            self.assertEqual(math.comb(n, n), 1)

        for n in range(1, 100):
            self.assertEqual(math.comb(n, 1), n)
            self.assertEqual(math.comb(n, n - 1), n)

        # Test Symmetry
        for n in range(100):
            for k in range(n // 2):
                self.assertEqual(math.comb(n, k), math.comb(n, n - k))

        # Raises Value error if not k or n are negative numbers
        with self.assertRaises(ValueError):
            math.comb(-1, 1)
        with self.assertRaises(ValueError):
            math.comb(-2**1000, 1)
        with self.assertRaises(ValueError):
            math.comb(1, -1)
        with self.assertRaises(ValueError):
            math.comb(1, -2**1000)

        # Returns zero if k is greater than n
        self.assertEqual(math.comb(1, 2), 0)
        self.assertEqual(math.comb(1, 2**1000), 0)

        n = 2**1000
        self.assertEqual(math.comb(n, 0), 1)
        self.assertEqual(math.comb(n, 1), n)
        self.assertEqual(math.comb(n, 2), n * (n-1) // 2)
        self.assertEqual(math.comb(n, n), 1)
        self.assertEqual(math.comb(n, n-1), n)
        self.assertEqual(math.comb(n, n-2), n * (n-1) // 2)
        with self.assertRaises(OverflowError):
            math.comb(n, n//2)

        for n, k in (True, True), (True, False), (False, False):
            self.assertEqual(math.comb(n, k), 1)
            self.assertEqual(type(math.comb(n, k)), int)
        self.assertEqual(math.comb(MyIndexable(5), MyIndexable(2)), 10)
        for k in range(3):
            self.assertEqual(type(math.comb(MyIndexable(5), MyIndexable(k))), int)


tests = MathTests()
tests.run('MathTests.testFactorial', tests.testFactorial)
tests.run('MathTests.testFactorialHugeInputs', tests.testFactorialHugeInputs)
tests.run('MathTests.testGcd', tests.testGcd)
tests.run('MathTests.testIsqrt', tests.testIsqrt)
tests.run('MathTests.test_lcm', tests.test_lcm)
tests.run('MathTests.testLog', tests.testLog)
tests.run('MathTests.testLog1p', tests.testLog1p)
tests.run('MathTests.testLog2', tests.testLog2)
tests.run('MathTests.testLog2Exact', tests.testLog2Exact)
tests.run('MathTests.testLog10', tests.testLog10)
tests.run('MathTests.testSumProd', tests.testSumProd)
tests.run('MathTests.test_sumprod_accuracy', tests.test_sumprod_accuracy)
tests.run('MathTests.test_prod', tests.test_prod)
tests.run('MathTests.testPerm', tests.testPerm)
tests.run('MathTests.testComb', tests.testComb)
