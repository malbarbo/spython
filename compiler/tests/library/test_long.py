# Lib/test/test_long.py of CPython 3.13.5, with the licence in compiler/library/Lib/LICENSE.txt.
# Changes: the types of the parameters, a call for each test at the end, `assertRaises` is always a
# context, `MAXSIZE` is the `maxsize` of `sys`, the numbers of `sys.int_info` and of
# `sys.float_info` are in the file, `assertIs` is `assertEqual`, since the checker refuses `is` of
# two `int`s, an expression of `eval` is a `lambda`, the class `Rat` is out of its test and compares
# with a `Rat` alone, a divisor of 0 is `int('0')`, a test calls `assertEqual` by its name,
# `check_format_1` has the texts in place of the functions, a power whose exponent has no known sign
# is a shift or goes by `int`, and `test_correctly_rounded_true_division` has a tenth of the random
# numbers.
# Out, by the checker: the exponents of `round` of another type. Out, by the compiler: `to_bytes`,
# `from_bytes`, `__sizeof__`, `complex`, the subclasses of `int`, `test_conversion`, with `__long__`
# and a warning, and `test_huge_lshift` and `test_huge_rshift_of_huge`, which need 2^60 bytes.

import math
import random
import unittest
from typing import Callable

# SHIFT should match the value in longintrepr.h for best testing.
SHIFT = 30
BASE = 2 ** SHIFT
MAXSIZE = 2**63 - 1
MASK = BASE - 1
KARATSUBA_CUTOFF = 70   # from longobject.c

# Max number of base BASE digits to use in test cases.  Doubling
# this will more than double the runtime.
MAXDIGITS = 15

# build some special values
special = [0, 1, 2, BASE, BASE >> 1, 0x5555555555555555, 0xaaaaaaaaaaaaaaaa]
#  some solid strings of one bits
p2 = 4  # 0 and 1 already added
for i in range(2*SHIFT):
    special.append(p2 - 1)
    p2 = p2 << 1
# add complements & negations
special += [~x for x in special] + [-x for x in special]

DBL_MAX = 1.7976931348623157e+308
DBL_MAX_EXP = 1024
DBL_MIN_EXP = -1021
DBL_MANT_DIG = 53
DBL_MIN_OVERFLOW = 2**DBL_MAX_EXP - 2**(DBL_MAX_EXP - DBL_MANT_DIG - 1)


# Pure Python version of correctly-rounded integer-to-float conversion.
def int_to_float(n: int) -> float:
    """
    Correctly-rounded integer-to-float conversion.

    """
    # Constants, depending only on the floating-point format in use.
    # We use an extra 2 bits of precision for rounding purposes.
    PRECISION = 53 + 2
    SHIFT_MAX = 1024 - PRECISION
    Q_MAX = 1 << PRECISION
    ROUND_HALF_TO_EVEN_CORRECTION = [0, -1, -2, 1, 0, -1, 2, 1]

    # Reduce to the case where n is positive.
    if n == 0:
        return 0.0
    elif n < 0:
        return -int_to_float(-n)

    # Convert n to a 'floating-point' number q * 2**shift, where q is an
    # integer with 'PRECISION' significant bits.  When shifting n to create q,
    # the least significant bit of q is treated as 'sticky'.  That is, the
    # least significant bit of q is set if either the corresponding bit of n
    # was already set, or any one of the bits of n lost in the shift was set.
    shift = n.bit_length() - PRECISION
    q = n << -shift if shift < 0 else (n >> shift) | bool(n & ~(-1 << shift))

    # Round half to even (actually rounds to the nearest multiple of 4,
    # rounding ties to a multiple of 8).
    q += ROUND_HALF_TO_EVEN_CORRECTION[q & 7]

    # Detect overflow.
    if shift + (q == Q_MAX) > SHIFT_MAX:
        raise OverflowError("integer too large to convert to float")

    # Checks: q is exactly representable, and q**2**shift doesn't overflow.
    assert q % 4 == 0 and q // 4 <= 2**(53)
    assert q * 2**shift <= 1.7976931348623157e+308

    # Some circularity here, since float(q) is doing an int-to-float
    # conversion.  But here q is of bounded size, and is exactly representable
    # as a float.  In a low-level C-like language, this operation would be a
    # simple cast (e.g., from unsigned long long to double).
    return math.ldexp(float(q), shift)


# pure Python version of correctly-rounded true division
def truediv(a: int, b: int) -> float:
    """Correctly-rounded true division for integers."""
    negative = a^b < 0
    a, b = abs(a), abs(b)

    # exceptions:  division by zero, overflow
    if not b:
        raise ZeroDivisionError("division by zero")
    if a >= DBL_MIN_OVERFLOW * b:
        raise OverflowError("int/int too large to represent as a float")

    # find integer d satisfying 2**(d - 1) <= a/b < 2**d
    d = a.bit_length() - b.bit_length()
    if d >= 0 and a >= 2**d * b or d < 0 and a * 2**-d >= b:
        d += 1

    # compute 2**-exp * a / b for suitable exp
    exp = max(d, DBL_MIN_EXP) - DBL_MANT_DIG
    a, b = a << max(-exp, 0), b << max(exp, 0)
    q, r = divmod(a, b)

    # round-half-to-even: fractional part is r/b, which is > 0.5 iff
    # 2*r > b, and == 0.5 iff 2*r == b.
    if 2*r > b or 2*r == b and q % 2 == 1:
        q += 1

    result = math.ldexp(q, exp)
    return -result if negative else result


class Rat:
    def __init__(self, value: int | float) -> None:
        if isinstance(value, int):
            self.n = value
            self.d = 1
        elif isinstance(value, float):
            # Convert to exact rational equivalent.
            f, e = math.frexp(abs(value))
            assert f == 0 or 0.5 <= f < 1.0
            # |value| = f * 2**e exactly

            # Suck up CHUNK bits at a time; 28 is enough so that we suck
            # up all bits in 2 iterations for all known binary double-
            # precision formats, and small enough to fit in an int.
            CHUNK = 28
            top = 0
            # invariant: |value| = (top + f) * 2**e exactly
            while f:
                f = math.ldexp(f, CHUNK)
                digit = int(f)
                assert digit >> CHUNK == 0
                top = (top << CHUNK) | digit
                f -= digit
                assert 0.0 <= f < 1.0
                e -= CHUNK

            # Now |value| = top * 2**e exactly.
            if e >= 0:
                n = top << e
                d = 1
            else:
                n = top
                d = 1 << -e
            if value < 0:
                n = -n
            self.n = n
            self.d = d
            assert float(n) / float(d) == value

    def _cmp__(self, other: 'Rat') -> int:
        x, y = self.n * other.d, self.d * other.n
        return (x > y) - (x < y)
    def __eq__(self, other: object) -> bool:
        return isinstance(other, Rat) and self._cmp__(other) == 0
    def __ge__(self, other: 'Rat') -> bool:
        return self._cmp__(other) >= 0
    def __gt__(self, other: 'Rat') -> bool:
        return self._cmp__(other) > 0
    def __le__(self, other: 'Rat') -> bool:
        return self._cmp__(other) <= 0
    def __lt__(self, other: 'Rat') -> bool:
        return self._cmp__(other) < 0


class LongTest(unittest.TestCase):

    def getran(self, ndigits: int) -> int:
        self.assertGreater(ndigits, 0)
        nbits_hi = ndigits * SHIFT
        nbits_lo = nbits_hi - SHIFT + 1
        answer = 0
        nbits = 0
        r = int(random.random() * (SHIFT * 2)) | 1  # force 1 bits to start
        while nbits < nbits_lo:
            bits = (r >> 1) + 1
            bits = min(bits, nbits_hi - nbits)
            self.assertTrue(1 <= bits <= SHIFT)
            nbits = nbits + bits
            answer = answer << bits
            if r & 1:
                answer = answer | ((1 << bits) - 1)
            r = int(random.random() * (SHIFT * 2))
        self.assertTrue(nbits_lo <= nbits <= nbits_hi)
        if random.random() < 0.5:
            answer = -answer
        return answer

    def check_division(self, x: int, y: int) -> None:
        with self.subTest(x=x, y=y):
            q, r = divmod(x, y)
            q2, r2 = x//y, x%y
            pab, pba = x*y, y*x
            self.assertEqual(pab, pba, "multiplication does not commute")
            self.assertEqual(q, q2, "divmod returns different quotient than /")
            self.assertEqual(r, r2, "divmod returns different mod than %")
            self.assertEqual(x, q*y + r, "x != q*y + r after divmod")
            if y > 0:
                self.assertTrue(0 <= r < y, "bad mod from divmod")
            else:
                self.assertTrue(y < r <= 0, "bad mod from divmod")

    def test_division(self) -> None:
        digits = list(range(1, MAXDIGITS+1)) + list(range(KARATSUBA_CUTOFF,
                                                      KARATSUBA_CUTOFF + 14))
        digits.append(KARATSUBA_CUTOFF * 3)
        for lenx in digits:
            x = self.getran(lenx)
            for leny in digits:
                y = self.getran(leny) or 1
                self.check_division(x, y)

        # specific numbers chosen to exercise corner cases of the
        # current long division implementation

        # 30-bit cases involving a quotient digit estimate of BASE+1
        self.check_division(1231948412290879395966702881,
                            1147341367131428698)
        self.check_division(815427756481275430342312021515587883,
                       707270836069027745)
        self.check_division(627976073697012820849443363563599041,
                       643588798496057020)
        self.check_division(1115141373653752303710932756325578065,
                       1038556335171453937726882627)
        # 30-bit cases that require the post-subtraction correction step
        self.check_division(922498905405436751940989320930368494,
                       949985870686786135626943396)
        self.check_division(768235853328091167204009652174031844,
                       1091555541180371554426545266)

        # 15-bit cases involving a quotient digit estimate of BASE+1
        self.check_division(20172188947443, 615611397)
        self.check_division(1020908530270155025, 950795710)
        self.check_division(128589565723112408, 736393718)
        self.check_division(609919780285761575, 18613274546784)
        # 15-bit cases that require the post-subtraction correction step
        self.check_division(710031681576388032, 26769404391308)
        self.check_division(1933622614268221, 30212853348836)

    def test_karatsuba(self) -> None:
        digits = list(range(1, 5)) + list(range(KARATSUBA_CUTOFF,
                                                KARATSUBA_CUTOFF + 10))
        digits.extend([KARATSUBA_CUTOFF * 10, KARATSUBA_CUTOFF * 100])

        bits = [digit * SHIFT for digit in digits]

        # Test products of long strings of 1 bits -- (2**x-1)*(2**y-1) ==
        # 2**(x+y) - 2**x - 2**y + 1, so the proper result is easy to check.
        for abits in bits:
            a = (1 << abits) - 1
            for bbits in bits:
                if bbits < abits:
                    continue
                with self.subTest(abits=abits, bbits=bbits):
                    b = (1 << bbits) - 1
                    x = a * b
                    y = ((1 << (abits + bbits)) -
                         (1 << abits) -
                         (1 << bbits) +
                         1)
                    self.assertEqual(x, y)

    def check_bitop_identities_1(self, x: int) -> None:
        with self.subTest(x=x):
            self.assertEqual(x & 0, 0)
            self.assertEqual(x | 0, x)
            self.assertEqual(x ^ 0, x)
            self.assertEqual(x & -1, x)
            self.assertEqual(x | -1, -1)
            self.assertEqual(x ^ -1, ~x)
            self.assertEqual(x, ~~x)
            self.assertEqual(x & x, x)
            self.assertEqual(x | x, x)
            self.assertEqual(x ^ x, 0)
            self.assertEqual(x & ~x, 0)
            self.assertEqual(x | ~x, -1)
            self.assertEqual(x ^ ~x, -1)
            self.assertEqual(-x, 1 + ~x)
            self.assertEqual(-x, ~(x-1))
        for n in range(2*SHIFT):
            p2 = 1 << n
            with self.subTest(x=x, n=n, p2=p2):
                self.assertEqual(x << n >> n, x)
                self.assertEqual(x // p2, x >> n)
                self.assertEqual(x * p2, x << n)
                self.assertEqual(x & -p2, x >> n << n)
                self.assertEqual(x & -p2, x & ~(p2 - 1))

    def check_bitop_identities_2(self, x: int, y: int) -> None:
        with self.subTest(x=x, y=y):
            self.assertEqual(x & y, y & x)
            self.assertEqual(x | y, y | x)
            self.assertEqual(x ^ y, y ^ x)
            self.assertEqual(x ^ y ^ x, y)
            self.assertEqual(x & y, ~(~x | ~y))
            self.assertEqual(x | y, ~(~x & ~y))
            self.assertEqual(x ^ y, (x | y) & ~(x & y))
            self.assertEqual(x ^ y, (x & ~y) | (~x & y))
            self.assertEqual(x ^ y, (x | y) & (~x | ~y))

    def check_bitop_identities_3(self, x: int, y: int, z: int) -> None:
        with self.subTest(x=x, y=y, z=z):
            self.assertEqual((x & y) & z, x & (y & z))
            self.assertEqual((x | y) | z, x | (y | z))
            self.assertEqual((x ^ y) ^ z, x ^ (y ^ z))
            self.assertEqual(x & (y | z), (x & y) | (x & z))
            self.assertEqual(x | (y & z), (x | y) & (x | z))

    def test_bitop_identities(self) -> None:
        for x in special:
            self.check_bitop_identities_1(x)
        digits = range(1, MAXDIGITS+1)
        for lenx in digits:
            x = self.getran(lenx)
            self.check_bitop_identities_1(x)
            for leny in digits:
                y = self.getran(leny)
                self.check_bitop_identities_2(x, y)
                self.check_bitop_identities_3(x, y, self.getran((lenx + leny)//2))

    def slow_format(self, x: int, base: int) -> str:
        digits = []
        sign = 0
        if x < 0:
            sign, x = 1, -x
        while x:
            x, r = divmod(x, base)
            digits.append(int(r))
        digits.reverse()
        digits = digits or [0]
        return '-'[:sign] + \
               {2: '0b', 8: '0o', 10: '', 16: '0x'}[base] + \
               "".join("0123456789abcdef"[i] for i in digits)

    def check_format_1(self, x: int) -> None:
        for base, got in (2, bin(x)), (8, oct(x)), (10, str(x)), (10, repr(x)), (16, hex(x)):
            with self.subTest(x=x, base=base):
                expected = self.slow_format(x, base)
                self.assertEqual(got, expected)
            with self.subTest(got=got):
                self.assertEqual(int(got, 0), x)

    def test_format(self) -> None:
        for x in special:
            self.check_format_1(x)
        for i in range(10):
            for lenx in range(1, MAXDIGITS+1):
                x = self.getran(lenx)
                self.check_format_1(x)

    def test_long(self) -> None:
        # Check conversions from string
        LL = [
                ('1' + '0'*20, 10**20),
                ('1' + '0'*100, 10**100)
        ]
        for s, v in LL:
            for sign in "", "+", "-":
                for prefix in "", " ", "\t", "  \t\t  ":
                    ss = prefix + sign + s
                    vv = v
                    if sign == "-":
                        vv = -v
                    try:
                        self.assertEqual(int(ss), vv)
                    except ValueError:
                        pass

        # trailing L should no longer be accepted...
        with self.assertRaises(ValueError):
            int('123L')
        with self.assertRaises(ValueError):
            int('123l')
        with self.assertRaises(ValueError):
            int('0L')
        with self.assertRaises(ValueError):
            int('-37L')
        with self.assertRaises(ValueError):
            int('0x32L', 16)
        with self.assertRaises(ValueError):
            int('1L', 21)
        # ... but it's just a normal digit if base >= 22
        self.assertEqual(int('1L', 22), 43)

        # tests with base 0
        self.assertEqual(int('000', 0), 0)
        self.assertEqual(int('0o123', 0), 83)
        self.assertEqual(int('0x123', 0), 291)
        self.assertEqual(int('0b100', 0), 4)
        self.assertEqual(int(' 0O123   ', 0), 83)
        self.assertEqual(int(' 0X123  ', 0), 291)
        self.assertEqual(int(' 0B100 ', 0), 4)
        self.assertEqual(int('0', 0), 0)
        self.assertEqual(int('+0', 0), 0)
        self.assertEqual(int('-0', 0), 0)
        self.assertEqual(int('00', 0), 0)
        with self.assertRaises(ValueError):
            int('08', 0)
        with self.assertRaises(ValueError):
            int('-012395', 0)

        # invalid bases
        invalid_bases = [-909,
                          2**31-1, 2**31, -2**31, -2**31-1,
                          2**63-1, 2**63, -2**63, -2**63-1,
                          2**100, -2**100,
                          ]
        for base in invalid_bases:
            with self.assertRaises(ValueError):
                int('42', base)

        # Invalid unicode string
        # See bpo-34087
        with self.assertRaises(ValueError):
            int('\u3053\u3093\u306b\u3061\u306f')

    def check_float_conversion(self, n: int) -> None:
        # Check that int -> float conversion behaviour matches
        # that of the pure Python version above.
        actual: float | str
        try:
            actual = float(n)
        except OverflowError:
            actual = 'overflow'

        expected: float | str
        try:
            expected = int_to_float(n)
        except OverflowError:
            expected = 'overflow'

        msg = ("Error in conversion of integer {} to float.  "
               "Got {}, expected {}.".format(n, actual, expected))
        self.assertEqual(actual, expected, msg)

    def test_float_conversion(self) -> None:

        exact_values = [0, 1, 2,
                         2**53-3,
                         2**53-2,
                         2**53-1,
                         2**53,
                         2**53+2,
                         2**54-4,
                         2**54-2,
                         2**54,
                         2**54+4]
        for x in exact_values:
            self.assertEqual(float(x), x)
            self.assertEqual(float(-x), -x)

        # test round-half-even
        for x, y in [(1, 0), (2, 2), (3, 4), (4, 4), (5, 4), (6, 6), (7, 8)]:
            for p in range(15):
                self.assertEqual(int(float(2**p*(2**53+x))), 2**p*(2**53+y))

        for x, y in [(0, 0), (1, 0), (2, 0), (3, 4), (4, 4), (5, 4), (6, 8),
                     (7, 8), (8, 8), (9, 8), (10, 8), (11, 12), (12, 12),
                     (13, 12), (14, 16), (15, 16)]:
            for p in range(15):
                self.assertEqual(int(float(2**p*(2**54+x))), 2**p*(2**54+y))

        # behaviour near extremes of floating-point range
        int_dbl_max = int(DBL_MAX)
        top_power = 2**DBL_MAX_EXP
        halfway = (int_dbl_max + top_power)//2
        self.assertEqual(float(int_dbl_max), DBL_MAX)
        self.assertEqual(float(int_dbl_max+1), DBL_MAX)
        self.assertEqual(float(halfway-1), DBL_MAX)
        with self.assertRaises(OverflowError):
            float(halfway)
        self.assertEqual(float(1-halfway), -DBL_MAX)
        with self.assertRaises(OverflowError):
            float(-halfway)
        with self.assertRaises(OverflowError):
            float(top_power-1)
        with self.assertRaises(OverflowError):
            float(top_power)
        with self.assertRaises(OverflowError):
            float(top_power+1)
        with self.assertRaises(OverflowError):
            float(2*top_power-1)
        with self.assertRaises(OverflowError):
            float(2*top_power)
        with self.assertRaises(OverflowError):
            float(top_power*top_power)

        for p in range(100):
            x = 2**p * (2**53 + 1) + 1
            y = 2**p * (2**53 + 2)
            self.assertEqual(int(float(x)), y)

            x = 2**p * (2**53 + 1)
            y = 2**p * 2**53
            self.assertEqual(int(float(x)), y)

        # Compare builtin float conversion with pure Python int_to_float
        # function above.
        test_values = [
            int_dbl_max-1, int_dbl_max, int_dbl_max+1,
            halfway-1, halfway, halfway + 1,
            top_power-1, top_power, top_power+1,
            2*top_power-1, 2*top_power, top_power*top_power,
        ]
        test_values.extend(exact_values)
        for p in range(-4, 8):
            for x in range(-128, 128):
                test_values.append((1 << (p+53)) + x)
        for value in test_values:
            self.check_float_conversion(value)
            self.check_float_conversion(-value)

    def test_float_overflow(self) -> None:
        for x in -2.0, -1.0, 0.0, 1.0, 2.0:
            self.assertEqual(float(int(x)), x)

        shuge = '12345' * 120
        huge = 1 << 30000
        mhuge = -huge
        overflows: list[Callable[[], object]] = [lambda: float(huge), lambda: float(mhuge),
                     lambda: 1. + huge, lambda: huge + 1., lambda: 1. + mhuge, lambda: mhuge + 1.,
                     lambda: 1. - huge, lambda: huge - 1., lambda: 1. - mhuge, lambda: mhuge - 1.,
                     lambda: 1. * huge, lambda: huge * 1., lambda: 1. * mhuge, lambda: mhuge * 1.,
                     lambda: 1. // huge, lambda: huge // 1., lambda: 1. // mhuge, lambda: mhuge // 1.,
                     lambda: 1. / huge, lambda: huge / 1., lambda: 1. / mhuge, lambda: mhuge / 1.,
                     lambda: 1. ** huge, lambda: huge ** 1., lambda: 1. ** mhuge, lambda: mhuge ** 1.,
                     lambda: math.sin(huge), lambda: math.sin(mhuge),
                     lambda: math.sqrt(huge), lambda: math.sqrt(mhuge), # should do better
                     # math.floor() of an int returns an int now
                     ##"math.floor(huge)", lambda: math.floor(mhuge),
                     ]
        for test in overflows:
            with self.assertRaises(OverflowError):
                test()

        # XXX Perhaps float(shuge) can raise OverflowError on some box?
        # The comparison should not.
        self.assertNotEqual(float(shuge), int(shuge),
            "float(shuge) should not equal int(shuge)")

    def test_logs(self) -> None:
        LOG10E = math.log10(math.e)

        for exp in list(range(10)) + [100, 1000, 10000]:
            value = 10 ** exp
            log10 = math.log10(value)
            self.assertAlmostEqual(log10, exp)

            # log10(value) == exp, so log(value) == log10(value)/log10(e) ==
            # exp/LOG10E
            expected = exp / LOG10E
            log = math.log(value)
            self.assertAlmostEqual(log, expected)

        for bad in -(1 << 10000), -2, 0:
            with self.assertRaises(ValueError):
                math.log(bad)
            with self.assertRaises(ValueError):
                math.log10(bad)

    def test_mixed_compares(self) -> None:
        # We're mostly concerned with that mixing floats and ints does the
        # right stuff, even when ints are too large to fit in a float.
        # The safest way to check the results is to use an entirely different
        # method, which we do here via a skeletal rational class (which
        # represents all Python ints and floats exactly).
        cases = [0, 0.001, 0.99, 1.0, 1.5, 1e20, 1e200]
        # 2**48 is an important boundary in the internals.  2**53 is an
        # important boundary for IEEE double precision.
        for t in 2.0**48, 2.0**50, 2.0**53:
            cases.extend([t - 1.0, t - 0.3, t, t + 0.3, t + 1.0,
                          int(t-1), int(t), int(t+1)])
        cases.extend([0, 1, 2, MAXSIZE, float(MAXSIZE)])
        # 1 << 20000 should exceed all double formats.  int(1e200) is to
        # check that we get equality with 1e200 above.
        t = int(1e200)
        cases.extend([0, 1, 2, 1 << 20000, t-1, t, t+1])
        cases.extend([-x for x in cases])
        for x in cases:
            Rx = Rat(x)
            for y in cases:
                Ry = Rat(y)
                Rcmp = (Rx > Ry) - (Rx < Ry)
                with self.subTest(x=x, y=y, Rcmp=Rcmp):
                    xycmp = (x > y) - (x < y)
                    self.assertEqual(Rcmp, xycmp)
                    self.assertEqual(x == y, Rcmp == 0)
                    self.assertEqual(x != y, Rcmp != 0)
                    self.assertEqual(x < y, Rcmp < 0)
                    self.assertEqual(x <= y, Rcmp <= 0)
                    self.assertEqual(x > y, Rcmp > 0)
                    self.assertEqual(x >= y, Rcmp >= 0)

    def test__format__(self) -> None:
        self.assertEqual(format(123456789, 'd'), '123456789')
        self.assertEqual(format(123456789, 'd'), '123456789')
        self.assertEqual(format(123456789, ','), '123,456,789')
        self.assertEqual(format(123456789, '_'), '123_456_789')

        # sign and aligning are interdependent
        self.assertEqual(format(1, "-"), '1')
        self.assertEqual(format(-1, "-"), '-1')
        self.assertEqual(format(1, "-3"), '  1')
        self.assertEqual(format(-1, "-3"), ' -1')
        self.assertEqual(format(1, "+3"), ' +1')
        self.assertEqual(format(-1, "+3"), ' -1')
        self.assertEqual(format(1, " 3"), '  1')
        self.assertEqual(format(-1, " 3"), ' -1')
        self.assertEqual(format(1, " "), ' 1')
        self.assertEqual(format(-1, " "), '-1')

        # hex
        self.assertEqual(format(3, "x"), "3")
        self.assertEqual(format(3, "X"), "3")
        self.assertEqual(format(1234, "x"), "4d2")
        self.assertEqual(format(-1234, "x"), "-4d2")
        self.assertEqual(format(1234, "8x"), "     4d2")
        self.assertEqual(format(-1234, "8x"), "    -4d2")
        self.assertEqual(format(1234, "x"), "4d2")
        self.assertEqual(format(-1234, "x"), "-4d2")
        self.assertEqual(format(-3, "x"), "-3")
        self.assertEqual(format(-3, "X"), "-3")
        self.assertEqual(format(int('be', 16), "x"), "be")
        self.assertEqual(format(int('be', 16), "X"), "BE")
        self.assertEqual(format(-int('be', 16), "x"), "-be")
        self.assertEqual(format(-int('be', 16), "X"), "-BE")
        with self.assertRaises(ValueError):
            format(1234567890, ',x')
        self.assertEqual(format(1234567890, '_x'), '4996_02d2')
        self.assertEqual(format(1234567890, '_X'), '4996_02D2')

        # octal
        self.assertEqual(format(3, "o"), "3")
        self.assertEqual(format(-3, "o"), "-3")
        self.assertEqual(format(1234, "o"), "2322")
        self.assertEqual(format(-1234, "o"), "-2322")
        self.assertEqual(format(1234, "-o"), "2322")
        self.assertEqual(format(-1234, "-o"), "-2322")
        self.assertEqual(format(1234, " o"), " 2322")
        self.assertEqual(format(-1234, " o"), "-2322")
        self.assertEqual(format(1234, "+o"), "+2322")
        self.assertEqual(format(-1234, "+o"), "-2322")
        with self.assertRaises(ValueError):
            format(1234567890, ',o')
        self.assertEqual(format(1234567890, '_o'), '111_4540_1322')

        # binary
        self.assertEqual(format(3, "b"), "11")
        self.assertEqual(format(-3, "b"), "-11")
        self.assertEqual(format(1234, "b"), "10011010010")
        self.assertEqual(format(-1234, "b"), "-10011010010")
        self.assertEqual(format(1234, "-b"), "10011010010")
        self.assertEqual(format(-1234, "-b"), "-10011010010")
        self.assertEqual(format(1234, " b"), " 10011010010")
        self.assertEqual(format(-1234, " b"), "-10011010010")
        self.assertEqual(format(1234, "+b"), "+10011010010")
        self.assertEqual(format(-1234, "+b"), "-10011010010")
        with self.assertRaises(ValueError):
            format(1234567890, ',b')
        self.assertEqual(format(12345, '_b'), '11_0000_0011_1001')

        # make sure these are errors
        with self.assertRaises(ValueError):
            format(3, "1.3")
        with self.assertRaises(ValueError):
            format(3, "_c")
        with self.assertRaises(ValueError):
            format(3, ",c")
        with self.assertRaises(ValueError):
            format(3, "+c")
                                                         # with 'c'

        with self.assertRaisesRegex(ValueError, 'Cannot specify both'):
            format(3, '_,')
        with self.assertRaisesRegex(ValueError, 'Cannot specify both'):
            format(3, ',_')
        with self.assertRaisesRegex(ValueError, 'Cannot specify both'):
            format(3, '_,d')
        with self.assertRaisesRegex(ValueError, 'Cannot specify both'):
            format(3, ',_d')

        with self.assertRaisesRegex(ValueError, "Cannot specify ',' with 's'"):
            format(3, ',s')
        with self.assertRaisesRegex(ValueError, "Cannot specify '_' with 's'"):
            format(3, '_s')

        # ensure that only int and float type specifiers work
        for format_spec in ([chr(x) for x in range(ord('a'), ord('z')+1)] +
                            [chr(x) for x in range(ord('A'), ord('Z')+1)]):
            if not format_spec in 'bcdoxXeEfFgGn%':
                with self.assertRaises(ValueError):
                    format(0, format_spec)
                with self.assertRaises(ValueError):
                    format(1, format_spec)
                with self.assertRaises(ValueError):
                    format(-1, format_spec)
                with self.assertRaises(ValueError):
                    format(2**100, format_spec)
                with self.assertRaises(ValueError):
                    format(-(2**100), format_spec)

        # ensure that float type specifiers work; format converts
        #  the int to a float
        for format_spec in 'eEfFgG%':
            for value in [0, 1, -1, 100, -100, 1234567890, -1234567890]:
                self.assertEqual(format(value, format_spec),
                                 format(float(value), format_spec))

    def test_nan_inf(self) -> None:
        with self.assertRaises(OverflowError):
            int(float('inf'))
        with self.assertRaises(OverflowError):
            int(float('-inf'))
        with self.assertRaises(ValueError):
            int(float('nan'))

    def test_mod_division(self) -> None:
        with self.assertRaises(ZeroDivisionError):
            _ = 1 % int('0')

        self.assertEqual(13 % 10, 3)
        self.assertEqual(-13 % 10, 7)
        self.assertEqual(13 % -10, -7)
        self.assertEqual(-13 % -10, -3)

        self.assertEqual(12 % 4, 0)
        self.assertEqual(-12 % 4, 0)
        self.assertEqual(12 % -4, 0)
        self.assertEqual(-12 % -4, 0)

    def test_true_division(self) -> None:
        huge = 1 << 40000
        mhuge = -huge
        self.assertEqual(huge / huge, 1.0)
        self.assertEqual(mhuge / mhuge, 1.0)
        self.assertEqual(huge / mhuge, -1.0)
        self.assertEqual(mhuge / huge, -1.0)
        self.assertEqual(1 / huge, 0.0)
        self.assertEqual(1 / huge, 0.0)
        self.assertEqual(1 / mhuge, 0.0)
        self.assertEqual(1 / mhuge, 0.0)
        self.assertEqual((666 * huge + (huge >> 1)) / huge, 666.5)
        self.assertEqual((666 * mhuge + (mhuge >> 1)) / mhuge, 666.5)
        self.assertEqual((666 * huge + (huge >> 1)) / mhuge, -666.5)
        self.assertEqual((666 * mhuge + (mhuge >> 1)) / huge, -666.5)
        self.assertEqual(huge / (huge << 1), 0.5)
        self.assertEqual((1000000 * huge) / huge, 1000000)

        overflows: list[Callable[[], object]] = [
                         lambda: float(huge), lambda: float(mhuge),
                         lambda: huge / 1, lambda: huge / 2, lambda: huge / -1, lambda: huge / -2,
                         lambda: mhuge / 100, lambda: mhuge / 200]
        for overflow in overflows:
            with self.assertRaises(OverflowError):
                overflow()

        for result in [1 / huge, 2 / huge, -1 / huge, -2 / huge,
                       100 / mhuge, 200 / mhuge]:
            self.assertEqual(result, 0.0, "expected underflow to 0")

        zero = int('0')
        for dividend in [huge, mhuge]:
            with self.assertRaises(ZeroDivisionError):
                dividend / zero

    def test_floordiv(self) -> None:
        with self.assertRaises(ZeroDivisionError):
            _ = 1 // int('0')

        self.assertEqual(2 // 3, 0)
        self.assertEqual(2 // -3, -1)
        self.assertEqual(-2 // 3, -1)
        self.assertEqual(-2 // -3, 0)

        self.assertEqual(-11 // -3, 3)
        self.assertEqual(-11 // 3, -4)
        self.assertEqual(11 // -3, -4)
        self.assertEqual(11 // 3, 3)

        self.assertEqual(-12 // -3, 4)
        self.assertEqual(-12 // 3, -4)
        self.assertEqual(12 // -3, -4)
        self.assertEqual(12 // 3, 4)

    def check_truediv(self, a: int, b: int, skip_small: bool = True) -> None:
        """Verify that the result of a/b is correctly rounded, by
        comparing it with a pure Python implementation of correctly
        rounded division.  b should be nonzero."""

        # skip check for small a and b: in this case, the current
        # implementation converts the arguments to float directly and
        # then applies a float division.  This can give doubly-rounded
        # results on x87-using machines (particularly 32-bit Linux).
        if skip_small and max(abs(a), abs(b)) < 2**DBL_MANT_DIG:
            return

        try:
            # use repr so that we can distinguish between -0.0 and 0.0
            expected = repr(truediv(a, b))
        except OverflowError:
            expected = 'overflow'
        except ZeroDivisionError:
            expected = 'zerodivision'

        try:
            got = repr(a / b)
        except OverflowError:
            got = 'overflow'
        except ZeroDivisionError:
            got = 'zerodivision'

        self.assertEqual(expected, got, "Incorrectly rounded division {}/{}: "
                         "expected {}, got {}".format(a, b, expected, got))

    def test_correctly_rounded_true_division(self) -> None:
        # more stringent tests than those above, checking that the
        # result of true division of ints is always correctly rounded.
        # This test should probably be considered CPython-specific.

        # Exercise all the code paths not involving Gb-sized ints.
        # ... divisions involving zero
        self.check_truediv(123, 0)
        self.check_truediv(-456, 0)
        self.check_truediv(0, 3)
        self.check_truediv(0, -3)
        self.check_truediv(0, 0)
        # ... overflow or underflow by large margin
        self.check_truediv(671 * 12345 * 2**DBL_MAX_EXP, 12345)
        self.check_truediv(12345, 345678 * 2**(DBL_MANT_DIG - DBL_MIN_EXP))
        # ... a much larger or smaller than b
        self.check_truediv(12345*2**100, 98765)
        self.check_truediv(12345*2**30, 98765*7**81)
        # ... a / b near a boundary: one of 1, 2**DBL_MANT_DIG, 2**DBL_MIN_EXP,
        #                 2**DBL_MAX_EXP, 2**(DBL_MIN_EXP-DBL_MANT_DIG)
        bases = (0, DBL_MANT_DIG, DBL_MIN_EXP,
                 DBL_MAX_EXP, DBL_MIN_EXP - DBL_MANT_DIG)
        for base in bases:
            for exp in range(base - 15, base + 15):
                self.check_truediv(75312*(1 << max(exp, 0)), 69187*(1 << max(-exp, 0)))
                self.check_truediv(69187*(1 << max(exp, 0)), 75312*(1 << max(-exp, 0)))

        # overflow corner case
        for m in [1, 2, 7, 17, 12345, 7**100,
                  -1, -2, -5, -23, -67891, -41**50]:
            for n in range(-10, 10):
                self.check_truediv(m*DBL_MIN_OVERFLOW + n, m)
                self.check_truediv(m*DBL_MIN_OVERFLOW + n, -m)

        # check detection of inexactness in shifting stage
        for n in range(250):
            # (2**DBL_MANT_DIG+1)/(2**DBL_MANT_DIG) lies halfway
            # between two representable floats, and would usually be
            # rounded down under round-half-to-even.  The tiniest of
            # additions to the numerator should cause it to be rounded
            # up instead.
            self.check_truediv((2**DBL_MANT_DIG + 1)*12345*2**200 + (1 << n),
                           2**DBL_MANT_DIG*12345)

        # 1/2731 is one of the smallest division cases that's subject
        # to double rounding on IEEE 754 machines working internally with
        # 64-bit precision.  On such machines, the next check would fail,
        # were it not explicitly skipped in check_truediv.
        self.check_truediv(1, 2731)

        # a particularly bad case for the old algorithm:  gives an
        # error of close to 3.5 ulps.
        self.check_truediv(295147931372582273023, 295147932265116303360)
        for i in range(1000):
            self.check_truediv(int(10**(i+1)), int(10**i))
            self.check_truediv(int(10**i), int(10**(i+1)))

        # test round-half-to-even behaviour, normal result
        for m in [1, 2, 4, 7, 8, 16, 17, 32, 12345, 7**100,
                  -1, -2, -5, -23, -67891, -41**50]:
            for n in range(-10, 10):
                self.check_truediv(2**DBL_MANT_DIG*m + n, m)

        # test round-half-to-even, subnormal result
        for n in range(-20, 20):
            self.check_truediv(n, 2**1076)

        # largeish random divisions: a/b where |a| <= |b| <=
        # 2*|a|; |ans| is between 0.5 and 1.0, so error should
        # always be bounded by 2**-54 with equality possible only
        # if the least significant bit of q=ans*2**53 is zero.
        for M in [10**10, 10**100, 10**1000]:
            for i in range(100):
                a = random.randrange(1, M)
                b = random.randrange(a, 2*a+1)
                self.check_truediv(a, b)
                self.check_truediv(-a, b)
                self.check_truediv(a, -b)
                self.check_truediv(-a, -b)

        # and some (genuinely) random tests
        for _ in range(1000):
            a_bits = random.randrange(1000)
            b_bits = random.randrange(1, 1000)
            x = random.randrange(1 << a_bits)
            y = random.randrange(1, 1 << b_bits)
            self.check_truediv(x, y)
            self.check_truediv(x, -y)
            self.check_truediv(-x, y)
            self.check_truediv(-x, -y)

    def test_negative_shift_count(self) -> None:
        with self.assertRaises(ValueError):
            42 << -3
        with self.assertRaises(ValueError):
            42 << -(1 << 1000)
        with self.assertRaises(ValueError):
            42 >> -3
        with self.assertRaises(ValueError):
            42 >> -(1 << 1000)

    def test_lshift_of_zero(self) -> None:
        self.assertEqual(0 << 0, 0)
        self.assertEqual(0 << 10, 0)
        with self.assertRaises(ValueError):
            0 << -1
        self.assertEqual(0 << (1 << 1000), 0)
        with self.assertRaises(ValueError):
            0 << -(1 << 1000)

    def test_huge_lshift_of_zero(self) -> None:
        # Shouldn't try to allocate memory for a huge shift. See issue #27870.
        # Other implementations may have a different boundary for overflow,
        # or not raise at all.
        self.assertEqual(0 << MAXSIZE, 0)
        self.assertEqual(0 << (MAXSIZE + 1), 0)

    def test_huge_rshift(self) -> None:
        huge_shift = 1 << 1000
        self.assertEqual(42 >> huge_shift, 0)
        self.assertEqual((-42) >> huge_shift, -1)
        self.assertEqual(1123 >> huge_shift, 0)
        self.assertEqual((-1123) >> huge_shift, -1)
        self.assertEqual(2**128 >> huge_shift, 0)
        self.assertEqual(-2**128 >> huge_shift, -1)

    def test_small_rshift(self) -> None:
        self.assertEqual(42 >> 1, 21)
        self.assertEqual((-42) >> 1, -21)
        self.assertEqual(43 >> 1, 21)
        self.assertEqual((-43) >> 1, -22)

        self.assertEqual(1122 >> 1, 561)
        self.assertEqual((-1122) >> 1, -561)
        self.assertEqual(1123 >> 1, 561)
        self.assertEqual((-1123) >> 1, -562)

        self.assertEqual(2**128 >> 1, 2**127)
        self.assertEqual(-2**128 >> 1, -2**127)
        self.assertEqual((2**128 + 1) >> 1, 2**127)
        self.assertEqual(-(2**128 + 1) >> 1, -2**127 - 1)

    def test_medium_rshift(self) -> None:
        self.assertEqual(42 >> 9, 0)
        self.assertEqual((-42) >> 9, -1)
        self.assertEqual(1122 >> 9, 2)
        self.assertEqual((-1122) >> 9, -3)
        self.assertEqual(2**128 >> 9, 2**119)
        self.assertEqual(-2**128 >> 9, -2**119)
        # Exercise corner case of the current algorithm, where the result of
        # shifting a two-limb int by the limb size still has two limbs.
        self.assertEqual((1 - BASE*BASE) >> SHIFT, -BASE)
        self.assertEqual((BASE - 1 - BASE*BASE) >> SHIFT, -BASE)

    def test_big_rshift(self) -> None:
        self.assertEqual(42 >> 32, 0)
        self.assertEqual((-42) >> 32, -1)
        self.assertEqual(1122 >> 32, 0)
        self.assertEqual((-1122) >> 32, -1)
        self.assertEqual(2**128 >> 32, 2**96)
        self.assertEqual(-2**128 >> 32, -2**96)

    def test_small_lshift(self) -> None:
        self.assertEqual(42 << 1, 84)
        self.assertEqual((-42) << 1, -84)
        self.assertEqual(561 << 1, 1122)
        self.assertEqual((-561) << 1, -1122)
        self.assertEqual(2**127 << 1, 2**128)
        self.assertEqual(-2**127 << 1, -2**128)

    def test_medium_lshift(self) -> None:
        self.assertEqual(42 << 9, 21504)
        self.assertEqual((-42) << 9, -21504)
        self.assertEqual(1122 << 9, 574464)
        self.assertEqual((-1122) << 9, -574464)

    def test_big_lshift(self) -> None:
        self.assertEqual(42 << 32, 42 * 2**32)
        self.assertEqual((-42) << 32, -42 * 2**32)
        self.assertEqual(1122 << 32, 1122 * 2**32)
        self.assertEqual((-1122) << 32, -1122 * 2**32)
        self.assertEqual(2**128 << 32, 2**160)
        self.assertEqual(-2**128 << 32, -2**160)

    def test_small_ints_in_huge_calculation(self) -> None:
        a = 2 ** 100
        b = -a + 1
        c = a + 1
        self.assertEqual(a + b, 1)
        self.assertEqual(c - a, 1)

    def test_pow_uses_cached_small_ints(self) -> None:
        self.assertEqual(pow(10, 3, 998), 2)
        self.assertEqual(10 ** 3 % 998, 2)
        a, p, m = 10, 3, 998
        self.assertEqual(a ** p % m, 2)

        self.assertEqual(pow(2, 31, 2 ** 31 - 1), 1)
        self.assertEqual(2 ** 31 % (2 ** 31 - 1), 1)
        a, p, m = 2, 31, 2 ** 31 - 1
        self.assertEqual(a ** p % m, 1)

        self.assertEqual(pow(2, 100, 2**100 - 3), 3)
        self.assertEqual(2 ** 100 % (2 ** 100 - 3), 3)
        a, p, m = 2, 100, 2**100 - 3
        self.assertEqual(a ** p % m, 3)

    def test_divmod_uses_cached_small_ints(self) -> None:
        big = 10 ** 100

        self.assertEqual((big + 1) % big, 1)
        self.assertEqual((big + 1) // big, 1)
        self.assertEqual(big // (big // 2), 2)
        self.assertEqual(big // (big // -4), -4)

        q, r = divmod(2 * big + 3, big)
        self.assertEqual(q, 2)
        self.assertEqual(r, 3)

        q, r = divmod(-4 * big + 100, big)
        self.assertEqual(q, -4)
        self.assertEqual(r, 100)

        q, r = divmod(3 * (-big) - 1, -big)
        self.assertEqual(q, 3)
        self.assertEqual(r, -1)

        q, r = divmod(3 * big - 1, -big)
        self.assertEqual(q, -3)
        self.assertEqual(r, -1)

    def test_small_ints(self) -> None:
        for i in range(-5, 257):
            self.assertEqual(i, i + 0)
            self.assertEqual(i, i * 1)
            self.assertEqual(i, i - 0)
            self.assertEqual(i, i // 1)
            self.assertEqual(i, i & -1)
            self.assertEqual(i, i | 0)
            self.assertEqual(i, i ^ 0)
            self.assertEqual(i, ~~i)
            self.assertEqual(i, i**1)
            self.assertEqual(i, int(str(i)))
            self.assertEqual(i, i<<2>>2, str(i))
        # corner cases
        i = 1 << 70
        self.assertEqual(i - i, 0)
        self.assertEqual(0 * i, 0)

    def test_bit_length(self) -> None:
        tiny = 1e-10
        for x in range(-65000, 65000):
            k = x.bit_length()
            # Check equivalence with Python version
            self.assertEqual(k, len(bin(x).lstrip('-0b')))
            # Behaviour as specified in the docs
            if x != 0:
                self.assertTrue(2**(k-1) <= abs(x) < 2**k)
            else:
                self.assertEqual(k, 0)
            # Alternative definition: x.bit_length() == 1 + floor(log_2(x))
            if x != 0:
                # When x is an exact power of 2, numeric errors can
                # cause floor(log(x)/log(2)) to be one too small; for
                # small x this can be fixed by adding a small quantity
                # to the quotient before taking the floor.
                self.assertEqual(k, 1 + math.floor(
                        math.log(abs(x))/math.log(2) + tiny))

        self.assertEqual((0).bit_length(), 0)
        self.assertEqual((1).bit_length(), 1)
        self.assertEqual((-1).bit_length(), 1)
        self.assertEqual((2).bit_length(), 2)
        self.assertEqual((-2).bit_length(), 2)
        for i in [2, 3, 15, 16, 17, 31, 32, 33, 63, 64, 234]:
            a = 2**i
            self.assertEqual((a-1).bit_length(), i)
            self.assertEqual((1-a).bit_length(), i)
            self.assertEqual((a).bit_length(), i+1)
            self.assertEqual((-a).bit_length(), i+1)
            self.assertEqual((a+1).bit_length(), i+1)
            self.assertEqual((-a-1).bit_length(), i+1)

    def test_bit_count(self) -> None:
        for a in range(-1000, 1000):
            self.assertEqual(a.bit_count(), bin(a).count("1"))

        for exp in [10, 17, 63, 64, 65, 1009, 70234, 1234567]:
            a = 2**exp
            self.assertEqual(a.bit_count(), 1)
            self.assertEqual((a - 1).bit_count(), exp)
            self.assertEqual((a ^ 63).bit_count(), 7)
            self.assertEqual(((a - 1) ^ 510).bit_count(), exp - 8)

    def test_round(self) -> None:
        # check round-half-even algorithm. For round to nearest ten;
        # rounding map is invariant under adding multiples of 20
        test_dict = {0:0, 1:0, 2:0, 3:0, 4:0, 5:0,
                     6:10, 7:10, 8:10, 9:10, 10:10, 11:10, 12:10, 13:10, 14:10,
                     15:20, 16:20, 17:20, 18:20, 19:20}
        for offset in range(-520, 520, 20):
            for k, v in test_dict.items():
                got = round(k+offset, -1)
                expected = v+offset
                self.assertEqual(got, expected)
                self.assertEqual(type(got), int)

        # larger second argument
        self.assertEqual(round(-150, -2), -200)
        self.assertEqual(round(-149, -2), -100)
        self.assertEqual(round(-51, -2), -100)
        self.assertEqual(round(-50, -2), 0)
        self.assertEqual(round(-49, -2), 0)
        self.assertEqual(round(-1, -2), 0)
        self.assertEqual(round(0, -2), 0)
        self.assertEqual(round(1, -2), 0)
        self.assertEqual(round(49, -2), 0)
        self.assertEqual(round(50, -2), 0)
        self.assertEqual(round(51, -2), 100)
        self.assertEqual(round(149, -2), 100)
        self.assertEqual(round(150, -2), 200)
        self.assertEqual(round(250, -2), 200)
        self.assertEqual(round(251, -2), 300)
        self.assertEqual(round(172500, -3), 172000)
        self.assertEqual(round(173500, -3), 174000)
        self.assertEqual(round(31415926535, -1), 31415926540)
        self.assertEqual(round(31415926535, -2), 31415926500)
        self.assertEqual(round(31415926535, -3), 31415927000)
        self.assertEqual(round(31415926535, -4), 31415930000)
        self.assertEqual(round(31415926535, -5), 31415900000)
        self.assertEqual(round(31415926535, -6), 31416000000)
        self.assertEqual(round(31415926535, -7), 31420000000)
        self.assertEqual(round(31415926535, -8), 31400000000)
        self.assertEqual(round(31415926535, -9), 31000000000)
        self.assertEqual(round(31415926535, -10), 30000000000)
        self.assertEqual(round(31415926535, -11), 0)
        self.assertEqual(round(31415926535, -12), 0)
        self.assertEqual(round(31415926535, -999), 0)

        # should get correct results even for huge inputs
        for k in range(10, 100):
            got = round(10**k + 324678, -3)
            expect = 10**k + 325000
            self.assertEqual(got, expect)
            self.assertEqual(type(got), int)

        # nonnegative second argument: round(x, n) should just return x
        for n in range(5):
            for i in range(100):
                x = random.randrange(-10000, 10000)
                got = round(x, n)
                self.assertEqual(got, x)
                self.assertEqual(type(got), int)
        for huge_n in 2**31-1, 2**31, 2**63-1, 2**63, 2**100, 10**100:
            self.assertEqual(round(8979323, huge_n), 8979323)

        # omitted second argument
        for i in range(100):
            x = random.randrange(-10000, 10000)
            got = round(x)
            self.assertEqual(got, x)
            self.assertEqual(type(got), int)

    def test_is_integer(self) -> None:
        self.assertTrue((-1).is_integer())
        self.assertTrue((0).is_integer())
        self.assertTrue((1).is_integer())

    def test_shift_bool(self) -> None:
        # Issue #21422: ensure that bool << int and bool >> int return int
        for value in (True, False):
            for shift in (0, 2):
                self.assertEqual(type(value << shift), int)
                self.assertEqual(type(value >> shift), int)

    def test_as_integer_ratio(self) -> None:
        tests = [10, 0, -10, 1, MAXSIZE + 1, True, False]
        for value in tests:
            numerator, denominator = value.as_integer_ratio()
            self.assertEqual((numerator, denominator), (int(value), 1))
            self.assertEqual(type(numerator), int)
            self.assertEqual(type(denominator), int)

    def test_square(self) -> None:
        # Multiplication makes a special case of multiplying an int with
        # itself, using a special, faster algorithm. This test is mostly
        # to ensure that no asserts in the implementation trigger, in
        # cases with a maximal amount of carries.
        for bitlen in range(1, 400):
            n = (1 << bitlen) - 1 # solid string of 1 bits
            with self.subTest(bitlen=bitlen, n=n):
                # (2**i - 1)**2 = 2**(2*i) - 2*2**i + 1
                self.assertEqual(n**2,
                    (1 << (2 * bitlen)) - (1 << (bitlen + 1)) + 1)


tests = LongTest()
tests.run('LongTest.test_division', tests.test_division)
tests.run('LongTest.test_karatsuba', tests.test_karatsuba)
tests.run('LongTest.test_bitop_identities', tests.test_bitop_identities)
tests.run('LongTest.test_format', tests.test_format)
tests.run('LongTest.test_long', tests.test_long)
tests.run('LongTest.test_float_conversion', tests.test_float_conversion)
tests.run('LongTest.test_float_overflow', tests.test_float_overflow)
tests.run('LongTest.test_logs', tests.test_logs)
tests.run('LongTest.test_mixed_compares', tests.test_mixed_compares)
tests.run('LongTest.test__format__', tests.test__format__)
tests.run('LongTest.test_nan_inf', tests.test_nan_inf)
tests.run('LongTest.test_mod_division', tests.test_mod_division)
tests.run('LongTest.test_true_division', tests.test_true_division)
tests.run('LongTest.test_floordiv', tests.test_floordiv)
tests.run('LongTest.test_correctly_rounded_true_division', tests.test_correctly_rounded_true_division)
tests.run('LongTest.test_negative_shift_count', tests.test_negative_shift_count)
tests.run('LongTest.test_lshift_of_zero', tests.test_lshift_of_zero)
tests.run('LongTest.test_huge_lshift_of_zero', tests.test_huge_lshift_of_zero)
tests.run('LongTest.test_huge_rshift', tests.test_huge_rshift)
tests.run('LongTest.test_small_rshift', tests.test_small_rshift)
tests.run('LongTest.test_medium_rshift', tests.test_medium_rshift)
tests.run('LongTest.test_big_rshift', tests.test_big_rshift)
tests.run('LongTest.test_small_lshift', tests.test_small_lshift)
tests.run('LongTest.test_medium_lshift', tests.test_medium_lshift)
tests.run('LongTest.test_big_lshift', tests.test_big_lshift)
tests.run('LongTest.test_small_ints_in_huge_calculation', tests.test_small_ints_in_huge_calculation)
tests.run('LongTest.test_pow_uses_cached_small_ints', tests.test_pow_uses_cached_small_ints)
tests.run('LongTest.test_divmod_uses_cached_small_ints', tests.test_divmod_uses_cached_small_ints)
tests.run('LongTest.test_small_ints', tests.test_small_ints)
tests.run('LongTest.test_bit_length', tests.test_bit_length)
tests.run('LongTest.test_bit_count', tests.test_bit_count)
tests.run('LongTest.test_round', tests.test_round)
tests.run('LongTest.test_is_integer', tests.test_is_integer)
tests.run('LongTest.test_shift_bool', tests.test_shift_bool)
tests.run('LongTest.test_as_integer_ratio', tests.test_as_integer_ratio)
tests.run('LongTest.test_square', tests.test_square)
