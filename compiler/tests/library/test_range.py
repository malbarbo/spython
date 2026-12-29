# Lib/test/test_range.py of CPython 3.13.5, with the licence in compiler/library/Lib/LICENSE.txt.
# Changes: the types of the parameters, a call for each test at the end, `assertRaises` is always a
# context, `MAXSIZE` is the `maxsize` of `sys`, `EMPTY` is `[]`, `assertEqual` compares the types of
# two values, `assert_iterators_equal` has a loop in place of `itertools`, the classes of
# `test_index`, `test_types` and `test_user_index_method` are out of their tests, `test_slice`
# slices with a subscript, and `test_comparison` looks for an equal hash with a `set`, since `hash`
# gives an `int` of 31 bits alone.
# Out, by the checker: `test_range_constructor_error_messages`, `test_invalid_invocation`,
# `test_odd_bug`, the calls of `range` with arguments of other types, the assignments and the `del`
# of `assert_attrs`, the class `IN`, the comparisons of a `range` with other types and by order, the
# subclass of `int` and the `complex` of `test_types`.
# Out, by the compiler: the tests of `pickle` and of `__setstate__`,
# `test_range_iterators_invocation`, and `test_issue11845`, with `slice.indices`.

import unittest
from typing import Iterator, Sequence

MAXSIZE = 2**63 - 1
EMPTY: list[int] = []


# pure Python implementations (3 args only), for comparison
def pyrange(start: int, stop: int, step: int) -> Iterator[int]:
    if (start - stop) // step < 0:
        # replace stop with next element in the sequence of integers
        # that are congruent to start modulo step.
        stop += (start - stop) % step
        while start != stop:
            yield start
            start += step


def pyrange_reversed(start: int, stop: int, step: int) -> Iterator[int]:
    stop += (start - stop) % step
    return pyrange(stop - step, start - step, -step)


class BadExc(Exception):
    pass


class BadCmp:
    def __eq__(self, other: object) -> bool:
        if other == 2:
            raise BadExc()
        return False


class AlwaysEq:
    def __eq__(self, other: object) -> bool:
        return True


# User-defined class with an __index__ method
class I:
    def __init__(self, n: int) -> None:
        self.n = int(n)

    def __index__(self) -> int:
        return self.n


# User-defined class with a failing __index__ method
class IX:
    def __index__(self) -> int:
        raise RuntimeError


def index_of(xs: Sequence[object], x: object) -> int:
    return xs.index(x)


def count_of(xs: Sequence[object], x: object) -> int:
    return xs.count(x)


class RangeTest(unittest.TestCase):
    def assert_iterators_equal(
        self, xs: Iterator[int], ys: Iterator[int], test_id: str, limit: int
    ) -> None:
        # check that an iterator xs matches the expected results ys,
        # up to a given limit.
        for i in range(limit):
            x = next(xs, None)
            y = next(ys, None)
            self.assertEqual(x, y, f"{test_id} at position {i}")
            if x is None:
                break


    def test_range(self) -> None:
        self.assertEqual(list(range(3)), [0, 1, 2])
        self.assertEqual(list(range(1, 5)), [1, 2, 3, 4])
        self.assertEqual(list(range(0)), EMPTY)
        self.assertEqual(list(range(-3)), EMPTY)
        self.assertEqual(list(range(1, 10, 3)), [1, 4, 7])
        self.assertEqual(list(range(5, -5, -3)), [5, 2, -1, -4])

        a = 10
        b = 100
        c = 50

        self.assertEqual(list(range(a, a+2)), [a, a+1])
        self.assertEqual(list(range(a+2, a, -1)), [a+2, a+1])
        self.assertEqual(list(range(a+4, a, -2)), [a+4, a+2])

        seq = list(range(a, b, c))
        self.assertIn(a, seq)
        self.assertNotIn(b, seq)
        self.assertEqual(len(seq), 2)

        seq = list(range(b, a, -c))
        self.assertIn(b, seq)
        self.assertNotIn(a, seq)
        self.assertEqual(len(seq), 2)

        seq = list(range(-a, -b, -c))
        self.assertIn(-a, seq)
        self.assertNotIn(-b, seq)
        self.assertEqual(len(seq), 2)

        zero = 0
        with self.assertRaises(ValueError):
            range(1, 2, zero)

        self.assertEqual(len(range(0, MAXSIZE, MAXSIZE-1)), 2)

        r = range(-MAXSIZE, MAXSIZE, 2)
        self.assertEqual(len(r), MAXSIZE)

    def test_large_operands(self) -> None:
        x = range(10**20, 10**20+10, 3)
        self.assertEqual(len(x), 4)
        self.assertEqual(len(list(x)), 4)

        x = range(10**20+10, 10**20, 3)
        self.assertEqual(len(x), 0)
        self.assertEqual(len(list(x)), 0)
        self.assertFalse(x)

        x = range(10**20, 10**20+10, -3)
        self.assertEqual(len(x), 0)
        self.assertEqual(len(list(x)), 0)
        self.assertFalse(x)

        x = range(10**20+10, 10**20, -3)
        self.assertEqual(len(x), 4)
        self.assertEqual(len(list(x)), 4)
        self.assertTrue(x)

        # Now test range() with longs
        for x in [range(-2**100),
                  range(0, -2**100),
                  range(0, 2**100, -1)]:
            self.assertEqual(list(x), EMPTY)
            self.assertFalse(x)

        a = int(10 * MAXSIZE)
        b = int(100 * MAXSIZE)
        c = int(50 * MAXSIZE)

        self.assertEqual(list(range(a, a+2)), [a, a+1])
        self.assertEqual(list(range(a+2, a, -1)), [a+2, a+1])
        self.assertEqual(list(range(a+4, a, -2)), [a+4, a+2])

        seq = list(range(a, b, c))
        self.assertIn(a, seq)
        self.assertNotIn(b, seq)
        self.assertEqual(len(seq), 2)
        self.assertEqual(seq[0], a)
        self.assertEqual(seq[-1], a+c)

        seq = list(range(b, a, -c))
        self.assertIn(b, seq)
        self.assertNotIn(a, seq)
        self.assertEqual(len(seq), 2)
        self.assertEqual(seq[0], b)
        self.assertEqual(seq[-1], b-c)

        seq = list(range(-a, -b, -c))
        self.assertIn(-a, seq)
        self.assertNotIn(-b, seq)
        self.assertEqual(len(seq), 2)
        self.assertEqual(seq[0], -a)
        self.assertEqual(seq[-1], -a-c)

    def test_large_range(self) -> None:
        # Check long ranges (len > MAXSIZE)
        # len() is expected to fail due to limitations of the __len__ protocol
        def _range_len(x: range) -> int:
            try:
                length = len(x)
            except OverflowError:
                step = x[1] - x[0]
                length = 1 + ((x[-1] - x[0]) // step)
            return length

        a = -MAXSIZE
        b = MAXSIZE
        expected_len = b - a
        x = range(a, b)
        self.assertIn(a, x)
        self.assertNotIn(b, x)
        with self.assertRaises(OverflowError):
            len(x)
        self.assertTrue(x)
        self.assertEqual(_range_len(x), expected_len)
        self.assertEqual(x[0], a)
        idx = MAXSIZE+1
        self.assertEqual(x[idx], a+idx)
        self.assertEqual(x[idx:idx+1][0], a+idx)
        with self.assertRaises(IndexError):
            x[-expected_len-1]
        with self.assertRaises(IndexError):
            x[expected_len]

        a = 0
        b = 2 * MAXSIZE
        expected_len = b - a
        x = range(a, b)
        self.assertIn(a, x)
        self.assertNotIn(b, x)
        with self.assertRaises(OverflowError):
            len(x)
        self.assertTrue(x)
        self.assertEqual(_range_len(x), expected_len)
        self.assertEqual(x[0], a)
        idx = MAXSIZE+1
        self.assertEqual(x[idx], a+idx)
        self.assertEqual(x[idx:idx+1][0], a+idx)
        with self.assertRaises(IndexError):
            x[-expected_len-1]
        with self.assertRaises(IndexError):
            x[expected_len]

        a = 0
        b = MAXSIZE**10
        c = 2*MAXSIZE
        expected_len = 1 + (b - a) // c
        x = range(a, b, c)
        self.assertIn(a, x)
        self.assertNotIn(b, x)
        with self.assertRaises(OverflowError):
            len(x)
        self.assertTrue(x)
        self.assertEqual(_range_len(x), expected_len)
        self.assertEqual(x[0], a)
        idx = MAXSIZE+1
        self.assertEqual(x[idx], a+(idx*c))
        self.assertEqual(x[idx:idx+1][0], a+(idx*c))
        with self.assertRaises(IndexError):
            x[-expected_len-1]
        with self.assertRaises(IndexError):
            x[expected_len]

        a = MAXSIZE**10
        b = 0
        c = -2*MAXSIZE
        expected_len = 1 + (b - a) // c
        x = range(a, b, c)
        self.assertIn(a, x)
        self.assertNotIn(b, x)
        with self.assertRaises(OverflowError):
            len(x)
        self.assertTrue(x)
        self.assertEqual(_range_len(x), expected_len)
        self.assertEqual(x[0], a)
        idx = MAXSIZE+1
        self.assertEqual(x[idx], a+(idx*c))
        self.assertEqual(x[idx:idx+1][0], a+(idx*c))
        with self.assertRaises(IndexError):
            x[-expected_len-1]
        with self.assertRaises(IndexError):
            x[expected_len]

    def test_index(self) -> None:
        u = range(2)
        self.assertEqual(u.index(0), 0)
        self.assertEqual(u.index(1), 1)
        with self.assertRaises(ValueError):
            u.index(2)

        u = range(-2, 3)
        self.assertEqual(u.count(0), 1)
        self.assertEqual(u.index(0), 2)

        a = range(4)
        with self.assertRaises(BadExc):
            index_of(a, BadCmp())

        a = range(-2, 3)
        self.assertEqual(a.index(0), 2)
        self.assertEqual(range(1, 10, 3).index(4), 1)
        self.assertEqual(range(1, -10, -3).index(-5), 2)

        self.assertEqual(range(10**20).index(1), 1)
        self.assertEqual(range(10**20).index(10**20 - 1), 10**20 - 1)

        with self.assertRaises(ValueError):
            range(1, 2**100, 2).index(2**87)
        self.assertEqual(range(1, 2**100, 2).index(2**87+1), 2**86)

        self.assertEqual(index_of(range(10), AlwaysEq()), 0)

    def test_user_index_method(self) -> None:
        bignum = 2*MAXSIZE
        smallnum = 42

        self.assertEqual(list(range(I(bignum), I(bignum + 1))), [bignum])
        self.assertEqual(list(range(I(smallnum), I(smallnum + 1))), [smallnum])

        with self.assertRaises(RuntimeError):
            range(IX())

        # Test use of user-defined classes in slice indices.
        self.assertEqual(range(10)[:I(5)], range(5))

        with self.assertRaises(RuntimeError):
            range(0, 10)[:IX()]

    def test_count(self) -> None:
        self.assertEqual(range(3).count(-1), 0)
        self.assertEqual(range(3).count(0), 1)
        self.assertEqual(range(3).count(1), 1)
        self.assertEqual(range(3).count(2), 1)
        self.assertEqual(range(3).count(3), 0)
        self.assertEqual(type(range(3).count(-1)), int)
        self.assertEqual(type(range(3).count(1)), int)
        self.assertEqual(range(10**20).count(1), 1)
        self.assertEqual(range(10**20).count(10**20), 0)
        self.assertEqual(range(3).index(1), 1)
        self.assertEqual(range(1, 2**100, 2).count(2**87), 0)
        self.assertEqual(range(1, 2**100, 2).count(2**87+1), 1)

        self.assertEqual(count_of(range(10), AlwaysEq()), 10)

        self.assertEqual(len(range(MAXSIZE, MAXSIZE+10)), 10)

    def test_repr(self) -> None:
        self.assertEqual(repr(range(1)), 'range(0, 1)')
        self.assertEqual(repr(range(1, 2)), 'range(1, 2)')
        self.assertEqual(repr(range(1, 2, 3)), 'range(1, 2, 3)')

    def test_types(self) -> None:
        # Non-integer objects *equal* to any of the range's items are supposed
        # to be contained in the range.
        self.assertIn(1.0, range(3))
        self.assertIn(True, range(3))

        self.assertIn(AlwaysEq(), range(3))

        # Objects are never coerced into other types for comparison.
        self.assertNotIn(I(1), range(3))
        # ..except if explicitly told so.
        self.assertIn(int(I(1)), range(3))

    def test_strided_limits(self) -> None:
        r = range(0, 101, 2)
        self.assertIn(0, r)
        self.assertNotIn(1, r)
        self.assertIn(2, r)
        self.assertNotIn(99, r)
        self.assertIn(100, r)
        self.assertNotIn(101, r)

        r = range(0, -20, -1)
        self.assertIn(0, r)
        self.assertIn(-1, r)
        self.assertIn(-19, r)
        self.assertNotIn(-20, r)

        r = range(0, -20, -2)
        self.assertIn(-18, r)
        self.assertNotIn(-19, r)
        self.assertNotIn(-20, r)

    def test_empty(self) -> None:
        r = range(0)
        self.assertNotIn(0, r)
        self.assertNotIn(1, r)

        r = range(0, -10)
        self.assertNotIn(0, r)
        self.assertNotIn(-1, r)
        self.assertNotIn(1, r)

    def test_range_iterators(self) -> None:
        # exercise 'fast' iterators, that use a rangeiterobject internally.
        # see issue 7298
        limits = [base + jiggle
                  for M in (2**32, 2**64)
                  for base in (-M, -M//2, 0, M//2, M)
                  for jiggle in (-2, -1, 0, 1, 2)]
        test_ranges = [(start, end, step)
                       for start in limits
                       for end in limits
                       for step in (-2**63, -2**31, -2, -1, 1, 2)]
        test_ranges += [(-2**63, 2**63-2, 1)] # regression test for gh-100810

        for start, end, step in test_ranges:
            iter1 = iter(range(start, end, step))
            iter2 = pyrange(start, end, step)
            test_id = "range({}, {}, {})".format(start, end, step)
            # check first 100 entries
            self.assert_iterators_equal(iter1, iter2, test_id, limit=100)

            iter1 = reversed(range(start, end, step))
            iter2 = pyrange_reversed(start, end, step)
            test_id = "reversed(range({}, {}, {}))".format(start, end, step)
            self.assert_iterators_equal(iter1, iter2, test_id, limit=100)

    def test_slice(self) -> None:
        def check(r: range, start: int, stop: int, step: int = 1) -> None:
            self.assertEqual(list(r[start:stop:step]), list(r)[start:stop:step])
            self.assertEqual(len(r[start:stop:step]), len(list(r)[start:stop:step]))
            self.assertEqual(r[start:stop], r[start:stop:1])

        for r in [range(10),
                  range(0),
                  range(1, 9, 3),
                  range(8, 0, -3),
                  range(MAXSIZE+1, MAXSIZE+10),
                  ]:
            check(r, 0, 2)
            check(r, 0, 20)
            check(r, 1, 2)
            check(r, 20, 30)
            check(r, -30, -20)
            check(r, -1, 100, 2)
            check(r, 0, -1)
            check(r, -1, -3, -1)

    def test_contains(self) -> None:
        r = range(10)
        self.assertIn(0, r)
        self.assertIn(1, r)
        self.assertIn(5.0, r)
        self.assertNotIn(5.1, r)
        self.assertNotIn(-1, r)
        self.assertNotIn(10, r)
        self.assertNotIn("", r)
        r = range(9, -1, -1)
        self.assertIn(0, r)
        self.assertIn(1, r)
        self.assertIn(5.0, r)
        self.assertNotIn(5.1, r)
        self.assertNotIn(-1, r)
        self.assertNotIn(10, r)
        self.assertNotIn("", r)
        r = range(0, 10, 2)
        self.assertIn(0, r)
        self.assertNotIn(1, r)
        self.assertNotIn(5.0, r)
        self.assertNotIn(5.1, r)
        self.assertNotIn(-1, r)
        self.assertNotIn(10, r)
        self.assertNotIn("", r)
        r = range(9, -1, -2)
        self.assertNotIn(0, r)
        self.assertIn(1, r)
        self.assertIn(5.0, r)
        self.assertNotIn(5.1, r)
        self.assertNotIn(-1, r)
        self.assertNotIn(10, r)
        self.assertNotIn("", r)

    def test_reverse_iteration(self) -> None:
        for r in [range(10),
                  range(0),
                  range(1, 9, 3),
                  range(8, 0, -3),
                  range(MAXSIZE+1, MAXSIZE+10),
                  ]:
            self.assertEqual(list(reversed(r)), list(r)[::-1])

    def test_comparison(self) -> None:
        test_ranges = [range(0), range(0, -1), range(1, 1, 3),
                       range(1), range(5, 6), range(5, 6, 2),
                       range(5, 7, 2), range(2), range(0, 4, 2),
                       range(0, 5, 2), range(0, 6, 2)]
        test_tuples = [tuple(r) for r in test_ranges]

        # Check that equality of ranges matches equality of the corresponding
        # tuples for each pair from the test lists above.
        ranges_eq = [a == b for a in test_ranges for b in test_ranges]
        tuples_eq = [a == b for a in test_tuples for b in test_tuples]
        self.assertEqual(ranges_eq, tuples_eq)

        # Check that != correctly gives the logical negation of ==
        ranges_ne = [a != b for a in test_ranges for b in test_ranges]
        self.assertEqual(ranges_ne, [not x for x in ranges_eq])

        # Equal ranges should have equal hashes.
        for a in test_ranges:
            for b in test_ranges:
                if a == b:
                    self.assertEqual(len({a, b}), 1)

        # Huge integers aren't a problem.
        self.assertEqual(range(0, 2**100 - 1, 2),
                         range(0, 2**100, 2))
        self.assertEqual(len({range(0, 2**100 - 1, 2), range(0, 2**100, 2)}), 1)
        self.assertNotEqual(range(0, 2**100, 2),
                            range(0, 2**100 + 1, 2))
        self.assertEqual(range(2**200, 2**201 - 2**99, 2**100),
                         range(2**200, 2**201, 2**100))
        self.assertEqual(len({range(2**200, 2**201 - 2**99, 2**100),
                              range(2**200, 2**201, 2**100)}), 1)
        self.assertNotEqual(range(2**200, 2**201, 2**100),
                            range(2**200, 2**201 + 1, 2**100))


    def test_attributes(self) -> None:
        # test the start, stop and step attributes of range objects
        self.assert_attrs(range(0), 0, 0, 1)
        self.assert_attrs(range(10), 0, 10, 1)
        self.assert_attrs(range(-10), 0, -10, 1)
        self.assert_attrs(range(0, 10, 1), 0, 10, 1)
        self.assert_attrs(range(0, 10, 3), 0, 10, 3)
        self.assert_attrs(range(10, 0, -1), 10, 0, -1)
        self.assert_attrs(range(10, 0, -3), 10, 0, -3)
        self.assert_attrs(range(True), 0, 1, 1)
        self.assert_attrs(range(False, True), 0, 1, 1)
        self.assert_attrs(range(False, True, True), 0, 1, 1)

    def assert_attrs(self, rangeobj: range, start: int, stop: int, step: int) -> None:
        self.assertEqual(rangeobj.start, start)
        self.assertEqual(rangeobj.stop, stop)
        self.assertEqual(rangeobj.step, step)
        self.assertEqual(type(rangeobj.start), int)
        self.assertEqual(type(rangeobj.stop), int)
        self.assertEqual(type(rangeobj.step), int)


if __name__ == "__main__":
    t1 = RangeTest()
    t1.run('RangeTest.test_range', t1.test_range)
    t2 = RangeTest()
    t2.run('RangeTest.test_large_operands', t2.test_large_operands)
    t3 = RangeTest()
    t3.run('RangeTest.test_large_range', t3.test_large_range)
    t4 = RangeTest()
    t4.run('RangeTest.test_index', t4.test_index)
    t5 = RangeTest()
    t5.run('RangeTest.test_user_index_method', t5.test_user_index_method)
    t6 = RangeTest()
    t6.run('RangeTest.test_count', t6.test_count)
    t7 = RangeTest()
    t7.run('RangeTest.test_repr', t7.test_repr)
    t8 = RangeTest()
    t8.run('RangeTest.test_types', t8.test_types)
    t9 = RangeTest()
    t9.run('RangeTest.test_strided_limits', t9.test_strided_limits)
    t10 = RangeTest()
    t10.run('RangeTest.test_empty', t10.test_empty)
    t11 = RangeTest()
    t11.run('RangeTest.test_range_iterators', t11.test_range_iterators)
    t12 = RangeTest()
    t12.run('RangeTest.test_slice', t12.test_slice)
    t13 = RangeTest()
    t13.run('RangeTest.test_contains', t13.test_contains)
    t14 = RangeTest()
    t14.run('RangeTest.test_reverse_iteration', t14.test_reverse_iteration)
    t15 = RangeTest()
    t15.run('RangeTest.test_comparison', t15.test_comparison)
    t16 = RangeTest()
    t16.run('RangeTest.test_attributes', t16.test_attributes)
