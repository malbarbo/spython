# Lib/test/test_pow.py of CPython 3.13.5, with the licence in compiler/library/Lib/LICENSE.txt.
# Changes: the types of the parameters, a call for each test at the end, `assertRaises` is always a
# context, `powtest` is `test_powint`, for `int` alone, and a power whose exponent has no known sign
# goes by `int`.
# Out, by the checker: `test_powfloat` and `test_bug705231`, with a `float` as the exponent, the
# third argument with a `float` or a negative exponent, and `test_bug643260`, with `None ** x`.

import math
import random
import unittest


class PowTest(unittest.TestCase):

    def test_powint(self) -> None:
        for i in range(-1000, 1000):
            self.assertEqual(pow(int(i), 0), 1)
            self.assertEqual(pow(int(i), 1), int(i))
            self.assertEqual(pow(int(0), 1), int(0))
            self.assertEqual(pow(int(1), 1), int(1))

        for i in range(-100, 100):
            self.assertEqual(pow(int(i), 3), i*i*i)

        pow2 = 1
        for i in range(0, 31):
            self.assertEqual(pow(2, i), pow2)
            if i != 30 : pow2 = pow2*2

        for i in list(range(-10, 0)) + list(range(1, 10)):
            ii = int(i)
            inv = pow(ii, -1) # inverse of ii
            for jj in range(-10, 0):
                self.assertAlmostEqual(pow(ii, jj), pow(inv, -jj))

        for exp in -1, -2, -3, -4, -5, -6, -7, -8, -9:
            with self.assertRaises(ZeroDivisionError):
                pow(0, exp)

        il, ih = -20, 20
        jl, jh = 0,   5
        kl, kh = -10, 10
        for i in range(il, ih+1):
            for j in range(jl, jh+1):
                for k in range(kl, kh+1):
                    if k != 0:
                        self.assertEqual(
                            pow(int(i),j,k),
                            int(pow(int(i),j))% int(k)
                        )

    def test_other(self) -> None:
        # Other tests-- not very systematic
        self.assertEqual(pow(3,3) % 8, pow(3,3,8))
        self.assertEqual(pow(3,3) % -8, pow(3,3,-8))
        self.assertEqual(pow(3,2) % -2, pow(3,2,-2))
        self.assertEqual(pow(-3,3) % 8, pow(-3,3,8))
        self.assertEqual(pow(-3,3) % -8, pow(-3,3,-8))
        self.assertEqual(pow(5,2) % -8, pow(5,2,-8))

        self.assertEqual(pow(3,3) % 8, pow(3,3,8))
        self.assertEqual(pow(3,3) % -8, pow(3,3,-8))
        self.assertEqual(pow(3,2) % -2, pow(3,2,-2))
        self.assertEqual(pow(-3,3) % 8, pow(-3,3,8))
        self.assertEqual(pow(-3,3) % -8, pow(-3,3,-8))
        self.assertEqual(pow(5,2) % -8, pow(5,2,-8))

        for i in range(-10, 11):
            for j in range(0, 6):
                for k in range(-7, 11):
                    if j >= 0 and k != 0:
                        self.assertEqual(
                            int(pow(i,j)) % k,
                            pow(i,j,k)
                        )
                    if j >= 0 and k != 0:
                        self.assertEqual(
                            int(pow(int(i),j)) % k,
                            pow(int(i),j,k)
                        )

    def test_big_exp(self) -> None:
        self.assertEqual(pow(2, 50000), 1 << 50000)
        # Randomized modular tests, checking the identities
        #  a**(b1 + b2) == a**b1 * a**b2
        #  a**(b1 * b2) == (a**b1)**b2
        prime = 1000000000039 # for speed, relatively small prime modulus
        for i in range(10):
            a = random.randrange(1000, 1000000)
            bpower = random.randrange(1000, 50000)
            b = random.randrange(1 << (bpower - 1), 1 << bpower)
            b1 = random.randrange(1, b)
            b2 = b - b1
            got1 = pow(a, b, prime)
            got2 = pow(a, b1, prime) * pow(a, b2, prime) % prime
            if got1 != got2:
                self.fail(f"{a=:x} {b1=:x} {b2=:x} {got1=:x} {got2=:x}")
            got3 = pow(a, b1 * b2, prime)
            got4 = pow(pow(a, b1, prime), b2, prime)
            if got3 != got4:
                self.fail(f"{a=:x} {b1=:x} {b2=:x} {got3=:x} {got4=:x}")

    def test_negative_exponent(self) -> None:
        for a in range(-50, 50):
            for m in range(-50, 50):
                with self.subTest(a=a, m=m):
                    if m != 0 and math.gcd(a, m) == 1:
                        # Exponent -1 should give an inverse, with the
                        # same sign as m.
                        inv = pow(a, -1, m)
                        self.assertEqual(inv, inv % m)
                        self.assertEqual((inv * a - 1) % m, 0)

                        # Larger exponents
                        self.assertEqual(pow(a, -2, m), pow(inv, 2, m))
                        self.assertEqual(pow(a, -3, m), pow(inv, 3, m))
                        self.assertEqual(pow(a, -1001, m), pow(inv, 1001, m))

                    else:
                        with self.assertRaises(ValueError):
                            pow(a, -1, m)
                        with self.assertRaises(ValueError):
                            pow(a, -2, m)
                        with self.assertRaises(ValueError):
                            pow(a, -1001, m)


tests = PowTest()
tests.run('PowTest.test_powint', tests.test_powint)
tests.run('PowTest.test_other', tests.test_other)
tests.run('PowTest.test_big_exp', tests.test_big_exp)
tests.run('PowTest.test_negative_exponent', tests.test_negative_exponent)
