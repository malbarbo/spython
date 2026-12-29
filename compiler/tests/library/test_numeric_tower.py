# Lib/test/test_numeric_tower.py of CPython 3.13.5, with the licence in compiler/library/Lib/LICENSE.txt.
# It has the tests of `HashTest` on an `int` and a `float`.
# Changes: the types of the parameters, a call for each test at the end, the class `HalibutProxy` is
# out of its test, and `1 << i` is in place of `2**i`, which the checker takes for an `int` or a
# `float`.
# Out, by the compiler: `Decimal`, `Fraction` and `complex`.

import math
import random
import unittest


class HalibutProxy:
    def __hash__(self) -> int:
        return hash('halibut')
    def __eq__(self, other: object) -> bool:
        return other == 'halibut'


class HashTest(unittest.TestCase):
    def check_equal_hash(self, x: float, y: float) -> None:
        # check both that x and y are equal and that their hashes are equal
        self.assertEqual(hash(x), hash(y),
                         "got different hashes for {!r} and {!r}".format(x, y))
        self.assertEqual(x, y)

    def test_bools(self) -> None:
        self.check_equal_hash(False, 0)
        self.check_equal_hash(True, 1)

    def test_integers(self) -> None:
        # check that equal values hash equal

        # exact integers
        for i in range(-1000, 1000):
            self.check_equal_hash(i, float(i))

        # the current hash is based on reduction modulo 2**n-1 for some
        # n, so pay special attention to numbers of the form 2**n and 2**n-1.
        for i in range(100):
            n = (1 << i) - 1
            if n == int(float(n)):
                self.check_equal_hash(n, float(n))
                self.check_equal_hash(-n, -float(n))

            n = 1 << i
            self.check_equal_hash(n, float(n))
            self.check_equal_hash(-n, -float(n))

        # random values of various sizes
        for _ in range(1000):
            e = random.randrange(300)
            n = random.randrange(-int(10**e), int(10**e))
            if n == int(float(n)):
                self.check_equal_hash(n, float(n))

    def test_binary_floats(self) -> None:
        # floats that are distinct but numerically equal should hash the same
        self.check_equal_hash(0.0, -0.0)

    def test_hash_normalization(self) -> None:
        # Test for a bug encountered while changing long_hash.
        #
        # Given objects x and y, it should be possible for y's
        # __hash__ method to return hash(x) in order to ensure that
        # hash(x) == hash(y).  But hash(x) is not exactly equal to the
        # result of x.__hash__(): there's some internal normalization
        # to make sure that the result fits in a C long, and is not
        # equal to the invalid hash value -1.  This internal
        # normalization must therefore not change the result of
        # hash(x) for any x.
        x = {'halibut', HalibutProxy()}
        self.assertEqual(len(x), 1)


tests = HashTest()
tests.run('HashTest.test_bools', tests.test_bools)
tests.run('HashTest.test_integers', tests.test_integers)
tests.run('HashTest.test_binary_floats', tests.test_binary_floats)
tests.run('HashTest.test_hash_normalization', tests.test_hash_normalization)
