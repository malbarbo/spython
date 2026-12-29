# Lib/test/test_int.py of CPython 3.13.5, with the licence in compiler/library/Lib/LICENSE.txt.
# Changes: the types of the parameters, a call for each test at the end, `assertRaises` is always a
# context, `MAXSIZE` is the `maxsize` of `sys`, `None` is in place of `ValueError` in `L`,
# `assertIsInstance` compares the type, `assertIs` is `assertEqual`, since the checker refuses `is`
# of two `int`s, the classes and `check` are out of their tests, `check_message` reads the text of
# the error, the literals with `_` are the ones of `test.support.numbers` and have no `eval`, and
# the limit of the digits is the one of CPython, 4300, which a program cannot change.
# Out, by the checker: the arguments of other types. Out, by the compiler: `bytes`, `memoryview`,
# `__trunc__`, the subclasses of `int`, a text with half of a surrogate pair, the tests of
# `sys.set_int_max_str_digits`, with the time and the interpreters, and the ones of `_pylong`.

import unittest

MAXSIZE = 2**63 - 1
MAX_STR_DIGITS = 4300

# Note: since several test cases filter out floats by looking for "e" and ".",
# don't add hexadecimal literals that contain "e" or "E".
VALID_UNDERSCORE_LITERALS = [
    '0_0_0',
    '4_2',
    '1_0000_0000',
    '0b1001_0100',
    '0xffff_ffff',
    '0o5_7_7',
    '1_00_00.5',
    '1_00_00.5e5',
    '1_00_00e5_1',
    '1e1_0',
    '.1_4',
    '.1_4e1',
    '0b_0',
    '0x_f',
    '0o_5',
    '1_00_00j',
    '1_00_00.5j',
    '1_00_00e5_1j',
    '.1_4j',
    '(1_2.5+3_3j)',
    '(.5_6j)',
]
INVALID_UNDERSCORE_LITERALS = [
    # Trailing underscores:
    '0_',
    '42_',
    '1.4j_',
    '0x_',
    '0b1_',
    '0xf_',
    '0o5_',
    '0 if 1_Else 1',
    # Underscores in the base selector:
    '0_b0',
    '0_xf',
    '0_o5',
    # Old-style octal, still disallowed:
    '0_7',
    '09_99',
    # Multiple consecutive underscores:
    '4_______2',
    '0.1__4',
    '0.1__4j',
    '0b1001__0100',
    '0xffff__ffff',
    '0x___',
    '0o5__77',
    '1e1__0',
    '1e1__0j',
    # Underscore right before a dot:
    '1_.4',
    '1_.4j',
    # Underscore right after a dot:
    '1._4',
    '1._4j',
    '._5',
    '._5j',
    # Underscore right after a sign:
    '1.0e+_1',
    '1.0e+_1j',
    # Underscore right before j:
    '1.4_j',
    '1.4e5_j',
    # Underscore right before e:
    '1_e1',
    '1.4_e1',
    '1.4_e1j',
    # Underscore right after e:
    '1e_1',
    '1.4e_1',
    '1.4e_1j',
    # Complex cases with parens:
    '(1+1.5_j_)',
    '(1+1.5_j)',
]

L: list[tuple[str, int | None]] = [
        ('0', 0),
        ('1', 1),
        ('9', 9),
        ('10', 10),
        ('99', 99),
        ('100', 100),
        ('314', 314),
        (' 314', 314),
        ('314 ', 314),
        ('  \t\t  314  \t\t  ', 314),
        (repr(MAXSIZE), MAXSIZE),
        ('  1x', None),
        ('  1  ', 1),
        ('  1\02  ', None),
        ('', None),
        (' ', None),
        ('  \t\t  ', None),
        ("\u0200", None)
]


class MyIndexable:
    def __init__(self, value: int) -> None:
        self.value = value
    def __index__(self) -> int:
        return self.value


class Foo0:
    def __int__(self) -> int:
        return 42


def check_message(s: str, base: int = 10) -> None:
    try:
        int(s, base)
    except ValueError as e:
        assert str(e) == "invalid literal for int() with base %d: %r" % (base, s)
    else:
        raise AssertionError("int(%r, %r)" % (s, base))


def check(i: str) -> None:
    try:
        int(i)
    except ValueError:
        pass
    else:
        raise AssertionError("ValueError not raised")


class IntTestCases(unittest.TestCase):

    def test_basic(self) -> None:
        self.assertEqual(int(314), 314)
        self.assertEqual(int(3.14), 3)
        # Check that conversion from float truncates towards zero
        self.assertEqual(int(-3.14), -3)
        self.assertEqual(int(3.9), 3)
        self.assertEqual(int(-3.9), -3)
        self.assertEqual(int(3.5), 3)
        self.assertEqual(int(-3.5), -3)
        self.assertEqual(int("-3"), -3)
        self.assertEqual(int(" -3 "), -3)
        self.assertEqual(int("\N{EM SPACE}-3\N{EN SPACE}"), -3)
        # Different base:
        self.assertEqual(int("10",16), 16)
        # Test conversion from strings and various anomalies
        for s, v in L:
            for sign in "", "+", "-":
                for prefix in "", " ", "\t", "  \t\t  ":
                    ss = prefix + sign + s
                    vv = v
                    if sign == "-" and v is not None:
                        vv = -v
                    try:
                        self.assertEqual(int(ss), vv)
                    except ValueError:
                        pass

        s = repr(-1-MAXSIZE)
        x = int(s)
        self.assertEqual(x+1, -MAXSIZE)
        self.assertEqual(type(x), int)
        # should return int
        self.assertEqual(int(s[1:]), MAXSIZE+1)

        # should return int
        x = int(1e100)
        self.assertEqual(type(x), int)
        x = int(-1e100)
        self.assertEqual(type(x), int)

        # SF bug 434186:  0x80000000/2 != 0x80000000>>1.
        # Worked by accident in Windows release build, but failed in debug build.
        # Failed in all Linux builds.
        x = -1-MAXSIZE
        self.assertEqual(x >> 1, x//2)

        x = int('1' * 600)
        self.assertEqual(type(x), int)

        self.assertEqual(int('0o123', 0), 83)
        self.assertEqual(int('0x123', 16), 291)

        # Bug 1679: "0x" is not a valid hex literal
        with self.assertRaises(ValueError):
            int("0x", 16)
        with self.assertRaises(ValueError):
            int("0x", 0)

        with self.assertRaises(ValueError):
            int("0o", 8)
        with self.assertRaises(ValueError):
            int("0o", 0)

        with self.assertRaises(ValueError):
            int("0b", 2)
        with self.assertRaises(ValueError):
            int("0b", 0)

        # SF bug 1334662: int(string, base) wrong answers
        # Various representations of 2**32 evaluated to 0
        # rather than 2**32 in previous versions

        self.assertEqual(int('100000000000000000000000000000000', 2), 4294967296)
        self.assertEqual(int('102002022201221111211', 3), 4294967296)
        self.assertEqual(int('10000000000000000', 4), 4294967296)
        self.assertEqual(int('32244002423141', 5), 4294967296)
        self.assertEqual(int('1550104015504', 6), 4294967296)
        self.assertEqual(int('211301422354', 7), 4294967296)
        self.assertEqual(int('40000000000', 8), 4294967296)
        self.assertEqual(int('12068657454', 9), 4294967296)
        self.assertEqual(int('4294967296', 10), 4294967296)
        self.assertEqual(int('1904440554', 11), 4294967296)
        self.assertEqual(int('9ba461594', 12), 4294967296)
        self.assertEqual(int('535a79889', 13), 4294967296)
        self.assertEqual(int('2ca5b7464', 14), 4294967296)
        self.assertEqual(int('1a20dcd81', 15), 4294967296)
        self.assertEqual(int('100000000', 16), 4294967296)
        self.assertEqual(int('a7ffda91', 17), 4294967296)
        self.assertEqual(int('704he7g4', 18), 4294967296)
        self.assertEqual(int('4f5aff66', 19), 4294967296)
        self.assertEqual(int('3723ai4g', 20), 4294967296)
        self.assertEqual(int('281d55i4', 21), 4294967296)
        self.assertEqual(int('1fj8b184', 22), 4294967296)
        self.assertEqual(int('1606k7ic', 23), 4294967296)
        self.assertEqual(int('mb994ag', 24), 4294967296)
        self.assertEqual(int('hek2mgl', 25), 4294967296)
        self.assertEqual(int('dnchbnm', 26), 4294967296)
        self.assertEqual(int('b28jpdm', 27), 4294967296)
        self.assertEqual(int('8pfgih4', 28), 4294967296)
        self.assertEqual(int('76beigg', 29), 4294967296)
        self.assertEqual(int('5qmcpqg', 30), 4294967296)
        self.assertEqual(int('4q0jto4', 31), 4294967296)
        self.assertEqual(int('4000000', 32), 4294967296)
        self.assertEqual(int('3aokq94', 33), 4294967296)
        self.assertEqual(int('2qhxjli', 34), 4294967296)
        self.assertEqual(int('2br45qb', 35), 4294967296)
        self.assertEqual(int('1z141z4', 36), 4294967296)

        # tests with base 0
        # this fails on 3.0, but in 2.x the old octal syntax is allowed
        self.assertEqual(int(' 0o123  ', 0), 83)
        self.assertEqual(int(' 0o123  ', 0), 83)
        self.assertEqual(int('000', 0), 0)
        self.assertEqual(int('0o123', 0), 83)
        self.assertEqual(int('0x123', 0), 291)
        self.assertEqual(int('0b100', 0), 4)
        self.assertEqual(int(' 0O123   ', 0), 83)
        self.assertEqual(int(' 0X123  ', 0), 291)
        self.assertEqual(int(' 0B100 ', 0), 4)
        with self.assertRaises(ValueError):
            int('010', 0)

        # without base still base 10
        self.assertEqual(int('0123'), 123)
        self.assertEqual(int('0123', 10), 123)

        # tests with prefix and base != 0
        self.assertEqual(int('0x123', 16), 291)
        self.assertEqual(int('0o123', 8), 83)
        self.assertEqual(int('0b100', 2), 4)
        self.assertEqual(int('0X123', 16), 291)
        self.assertEqual(int('0O123', 8), 83)
        self.assertEqual(int('0B100', 2), 4)

        # the code has special checks for the first character after the
        #  type prefix
        with self.assertRaises(ValueError):
            int('0b2', 2)
        with self.assertRaises(ValueError):
            int('0b02', 2)
        with self.assertRaises(ValueError):
            int('0B2', 2)
        with self.assertRaises(ValueError):
            int('0B02', 2)
        with self.assertRaises(ValueError):
            int('0o8', 8)
        with self.assertRaises(ValueError):
            int('0o08', 8)
        with self.assertRaises(ValueError):
            int('0O8', 8)
        with self.assertRaises(ValueError):
            int('0O08', 8)
        with self.assertRaises(ValueError):
            int('0xg', 16)
        with self.assertRaises(ValueError):
            int('0x0g', 16)
        with self.assertRaises(ValueError):
            int('0Xg', 16)
        with self.assertRaises(ValueError):
            int('0X0g', 16)

        # SF bug 1334662: int(string, base) wrong answers
        # Checks for proper evaluation of 2**32 + 1
        self.assertEqual(int('100000000000000000000000000000001', 2), 4294967297)
        self.assertEqual(int('102002022201221111212', 3), 4294967297)
        self.assertEqual(int('10000000000000001', 4), 4294967297)
        self.assertEqual(int('32244002423142', 5), 4294967297)
        self.assertEqual(int('1550104015505', 6), 4294967297)
        self.assertEqual(int('211301422355', 7), 4294967297)
        self.assertEqual(int('40000000001', 8), 4294967297)
        self.assertEqual(int('12068657455', 9), 4294967297)
        self.assertEqual(int('4294967297', 10), 4294967297)
        self.assertEqual(int('1904440555', 11), 4294967297)
        self.assertEqual(int('9ba461595', 12), 4294967297)
        self.assertEqual(int('535a7988a', 13), 4294967297)
        self.assertEqual(int('2ca5b7465', 14), 4294967297)
        self.assertEqual(int('1a20dcd82', 15), 4294967297)
        self.assertEqual(int('100000001', 16), 4294967297)
        self.assertEqual(int('a7ffda92', 17), 4294967297)
        self.assertEqual(int('704he7g5', 18), 4294967297)
        self.assertEqual(int('4f5aff67', 19), 4294967297)
        self.assertEqual(int('3723ai4h', 20), 4294967297)
        self.assertEqual(int('281d55i5', 21), 4294967297)
        self.assertEqual(int('1fj8b185', 22), 4294967297)
        self.assertEqual(int('1606k7id', 23), 4294967297)
        self.assertEqual(int('mb994ah', 24), 4294967297)
        self.assertEqual(int('hek2mgm', 25), 4294967297)
        self.assertEqual(int('dnchbnn', 26), 4294967297)
        self.assertEqual(int('b28jpdn', 27), 4294967297)
        self.assertEqual(int('8pfgih5', 28), 4294967297)
        self.assertEqual(int('76beigh', 29), 4294967297)
        self.assertEqual(int('5qmcpqh', 30), 4294967297)
        self.assertEqual(int('4q0jto5', 31), 4294967297)
        self.assertEqual(int('4000001', 32), 4294967297)
        self.assertEqual(int('3aokq95', 33), 4294967297)
        self.assertEqual(int('2qhxjlj', 34), 4294967297)
        self.assertEqual(int('2br45qc', 35), 4294967297)
        self.assertEqual(int('1z141z5', 36), 4294967297)

    def test_invalid_signs(self) -> None:
        with self.assertRaises(ValueError):
            int('+')
        with self.assertRaises(ValueError):
            int('-')
        with self.assertRaises(ValueError):
            int('- 1')
        with self.assertRaises(ValueError):
            int('+ 1')
        with self.assertRaises(ValueError):
            int(' + 1 ')

    def test_unicode(self) -> None:
        self.assertEqual(int("१२३४५६७८९०1234567890"), 12345678901234567890)
        self.assertEqual(int('١٢٣٤٥٦٧٨٩٠'), 1234567890)
        self.assertEqual(int("१२३४५६७८९०1234567890", 0), 12345678901234567890)
        self.assertEqual(int('١٢٣٤٥٦٧٨٩٠', 0), 1234567890)

    def test_underscores(self) -> None:
        for lit in VALID_UNDERSCORE_LITERALS:
            if any(ch in lit for ch in '.eEjJ'):
                continue
            self.assertEqual(int(lit, 0), int(lit.replace('_', ''), 0))
        for lit in INVALID_UNDERSCORE_LITERALS:
            if any(ch in lit for ch in '.eEjJ'):
                continue
            with self.assertRaises(ValueError):
                int(lit, 0)
        # Additional test cases with bases != 0, only for the constructor:
        self.assertEqual(int("1_00", 3), 9)
        self.assertEqual(int("0_100"), 100)  # not valid as a literal!
        with self.assertRaises(ValueError):
            int("_100")
        with self.assertRaises(ValueError):
            int("+_100")
        with self.assertRaises(ValueError):
            int("1__00")
        with self.assertRaises(ValueError):
            int("100_")

    def test_small_ints(self) -> None:
        # Bug #3236: Return small longs from PyLong_FromString
        self.assertEqual(int('10'), 10)
        self.assertEqual(int('-1'), -1)

    def test_no_args(self) -> None:
        self.assertEqual(int(), 0)

    def test_keyword_args(self) -> None:
        # Test invoking int() using keyword arguments.
        self.assertEqual(int('100', base=2), 4)

    def test_int_base_limits(self) -> None:
        """Testing the supported limits of the int() base parameter."""
        self.assertEqual(int('0', 5), 0)
        with self.assertRaises(ValueError):
            int('0', 1)
        with self.assertRaises(ValueError):
            int('0', 37)
        with self.assertRaises(ValueError):
            int('0', -909)  # An old magic value base from Python 2.
        with self.assertRaises(ValueError):
            int('0', base=0-(2**234))
        with self.assertRaises(ValueError):
            int('0', base=2**234)
        # Bases 2 through 36 are supported.
        for base in range(2,37):
            self.assertEqual(int('0', base=base), 0)

    def test_int_base_indexable(self) -> None:
        # Check out of range bases.
        for base in 2**100, -2**100, 1, 37:
            with self.assertRaises(ValueError):
                int('43', base)

        # Check in-range bases.
        self.assertEqual(int('101', base=MyIndexable(2)), 5)
        self.assertEqual(int('101', base=MyIndexable(10)), 101)
        self.assertEqual(int('101', base=MyIndexable(36)), 1 + 36**2)

    def test_string_float(self) -> None:
        with self.assertRaises(ValueError):
            int('1.2')

    def test_intconversion(self) -> None:
        # Test __int__()
        self.assertEqual(int(Foo0()), 42)

    def test_error_message(self) -> None:
        check_message('\xbd')
        check_message('123\xbd')
        check_message('  123 456  ')

        check_message('123\x00')
        # SF bug 1545497: embedded NULs were not detected with explicit base
        check_message('123\x00', 10)
        check_message('123\x00 245', 20)
        check_message('123\x00 245', 16)
        check_message('123\x00245', 20)
        check_message('123\x00245', 16)

    def test_issue31619(self) -> None:
        self.assertEqual(int('1_0_1_0_1_0_1_0_1_0_1_0_1_0_1_0_1_0_1_0_1_0_1_0_1_0_1_0_1_0_1', 2),
                         0b1010101010101010101010101010101)
        self.assertEqual(int('1_2_3_4_5_6_7_0_1_2_3', 8), 0o12345670123)
        self.assertEqual(int('1_2_3_4_5_6_7_8_9', 16), 0x123456789)
        self.assertEqual(int('1_2_3_4_5_6_7', 32), 1144132807)


class IntStrDigitLimitsTests(unittest.TestCase):

    def test_max_str_digits_edge_cases(self) -> None:
        """Ignore the +/- sign and space padding."""
        maxdigits = MAX_STR_DIGITS

        int('1' * maxdigits)
        int(' ' + '1' * maxdigits)
        int('1' * maxdigits + ' ')
        int('+' + '1' * maxdigits)
        int('-' + '1' * maxdigits)
        self.assertEqual(len(str(10 ** (maxdigits - 1))), maxdigits)

    def test_max_str_digits(self) -> None:
        maxdigits = MAX_STR_DIGITS

        check('1' * (maxdigits + 1))
        check(' ' + '1' * (maxdigits + 1))
        check('1' * (maxdigits + 1) + ' ')
        check('+' + '1' * (maxdigits + 1))
        check('-' + '1' * (maxdigits + 1))
        check('1' * (maxdigits + 1))

        i = 10 ** maxdigits
        with self.assertRaises(ValueError):
            str(i)

    def test_power_of_two_bases_unlimited(self) -> None:
        """The limit does not apply to power of 2 bases."""
        maxdigits = MAX_STR_DIGITS

        for base in (2, 4, 8, 16, 32):
            with self.subTest(base=base):
                int('1' * (maxdigits + 1), base)
                assert maxdigits < 100_000
                int('1' * 100_000, base)

    def test_underscores_ignored(self) -> None:
        maxdigits = MAX_STR_DIGITS

        triples = maxdigits // 3
        s = '111' * triples
        s_ = '1_11' * triples
        int(s)  # succeeds
        int(s_)  # succeeds
        check(f'{s}111')
        check(f'{s_}_111')

    def test_sign_not_counted(self) -> None:
        max_digits = MAX_STR_DIGITS
        s = '5' * max_digits
        i = int(s)
        pos_i = int(f'+{s}')
        assert i == pos_i
        neg_i = int(f'-{s}')
        assert -pos_i == neg_i
        str(pos_i)
        str(neg_i)

    def other_base_helper(self, base: int) -> None:
        max_digits = MAX_STR_DIGITS
        s = '2' * max_digits
        i = int(s, base)
        if base > 10:
            with self.assertRaises(ValueError):
                str(i)
        elif base < 10:
            str(i)
        with self.assertRaises(ValueError):
            int(f'{s}1', base)

    def test_int_from_other_bases(self) -> None:
        base = 3
        with self.subTest(base=base):
            self.other_base_helper(base)
        base = 36
        with self.subTest(base=base):
            self.other_base_helper(base)


tests = IntTestCases()
tests.run('IntTestCases.test_basic', tests.test_basic)
tests.run('IntTestCases.test_invalid_signs', tests.test_invalid_signs)
tests.run('IntTestCases.test_unicode', tests.test_unicode)
tests.run('IntTestCases.test_underscores', tests.test_underscores)
tests.run('IntTestCases.test_small_ints', tests.test_small_ints)
tests.run('IntTestCases.test_no_args', tests.test_no_args)
tests.run('IntTestCases.test_keyword_args', tests.test_keyword_args)
tests.run('IntTestCases.test_int_base_limits', tests.test_int_base_limits)
tests.run('IntTestCases.test_int_base_indexable', tests.test_int_base_indexable)
tests.run('IntTestCases.test_string_float', tests.test_string_float)
tests.run('IntTestCases.test_intconversion', tests.test_intconversion)
tests.run('IntTestCases.test_error_message', tests.test_error_message)
tests.run('IntTestCases.test_issue31619', tests.test_issue31619)
limit_tests = IntStrDigitLimitsTests()
limit_tests.run('IntStrDigitLimitsTests.test_max_str_digits_edge_cases', limit_tests.test_max_str_digits_edge_cases)
limit_tests.run('IntStrDigitLimitsTests.test_max_str_digits', limit_tests.test_max_str_digits)
limit_tests.run('IntStrDigitLimitsTests.test_power_of_two_bases_unlimited', limit_tests.test_power_of_two_bases_unlimited)
limit_tests.run('IntStrDigitLimitsTests.test_underscores_ignored', limit_tests.test_underscores_ignored)
limit_tests.run('IntStrDigitLimitsTests.test_sign_not_counted', limit_tests.test_sign_not_counted)
limit_tests.run('IntStrDigitLimitsTests.test_int_from_other_bases', limit_tests.test_int_from_other_bases)
