# Lib/test/test_bisect.py of CPython 3.13.5, with the licence in compiler/library/Lib/LICENSE.txt.
# Changes: the types of the parameters and of the empty lists, a call for each test at the end,
# `assertRaises` is always a context, `MAXSIZE` is the `maxsize` of `sys`, `UserList` is a class of
# this file, the class `A` is out of its test, the tests name `bisect` and run once, since there is
# no version in C, `CmpErr` has a `def` for each comparison and is compared with itself,
# `test_cmp_err` has a loop for each type of result, and `test_vsBuiltinSort` inserts in a `list`
# alone.
# Out, by the checker: `test_insort_keynotNone`, `test_lt_returns_non_bool`, `test_non_sequence`,
# `test_len_only`, `test_get_only`, `test_arg_parsing`, and in `test_large_pyrange` the two calls of
# `insort`, whose list is no `MutableSequence`, with the `insert` of `Range`. Out, by the compiler:
# `test_listDerived`, with a subclass of `list`.

import bisect
import unittest


MAXSIZE = 2**63 - 1


class Range(object):
    """A trivial range()-like object."""
    def __init__(self, start: int, stop: int) -> None:
        self.start = start
        self.stop = stop

    def __len__(self) -> int:
        return self.stop - self.start

    def __getitem__(self, idx: int) -> int:
        n = self.stop - self.start
        if idx < 0:
            idx += n
        if idx >= n:
            raise IndexError(idx)
        return self.start + idx


class UserList:
    def __init__(self, data: list[int]) -> None:
        self.data = data

    def __len__(self) -> int:
        return len(self.data)

    def __getitem__(self, i: int) -> int:
        return self.data[i]


class A:
    def __init__(self, val: int) -> None:
        self.val = val
    def __lt__(self, other: 'A') -> bool:
        return NotImplemented
    def __gt__(self, other: 'A') -> bool:
        return self.val > other.val

class TestBisect(unittest.TestCase):
    def setUp(self) -> None:
        empty: list[int] = []
        self.precomputedCases = [
            (bisect.bisect_right, empty, 1, 0),
            (bisect.bisect_right, [1], 0, 0),
            (bisect.bisect_right, [1], 1, 1),
            (bisect.bisect_right, [1], 2, 1),
            (bisect.bisect_right, [1, 1], 0, 0),
            (bisect.bisect_right, [1, 1], 1, 2),
            (bisect.bisect_right, [1, 1], 2, 2),
            (bisect.bisect_right, [1, 1, 1], 0, 0),
            (bisect.bisect_right, [1, 1, 1], 1, 3),
            (bisect.bisect_right, [1, 1, 1], 2, 3),
            (bisect.bisect_right, [1, 1, 1, 1], 0, 0),
            (bisect.bisect_right, [1, 1, 1, 1], 1, 4),
            (bisect.bisect_right, [1, 1, 1, 1], 2, 4),
            (bisect.bisect_right, [1, 2], 0, 0),
            (bisect.bisect_right, [1, 2], 1, 1),
            (bisect.bisect_right, [1, 2], 1.5, 1),
            (bisect.bisect_right, [1, 2], 2, 2),
            (bisect.bisect_right, [1, 2], 3, 2),
            (bisect.bisect_right, [1, 1, 2, 2], 0, 0),
            (bisect.bisect_right, [1, 1, 2, 2], 1, 2),
            (bisect.bisect_right, [1, 1, 2, 2], 1.5, 2),
            (bisect.bisect_right, [1, 1, 2, 2], 2, 4),
            (bisect.bisect_right, [1, 1, 2, 2], 3, 4),
            (bisect.bisect_right, [1, 2, 3], 0, 0),
            (bisect.bisect_right, [1, 2, 3], 1, 1),
            (bisect.bisect_right, [1, 2, 3], 1.5, 1),
            (bisect.bisect_right, [1, 2, 3], 2, 2),
            (bisect.bisect_right, [1, 2, 3], 2.5, 2),
            (bisect.bisect_right, [1, 2, 3], 3, 3),
            (bisect.bisect_right, [1, 2, 3], 4, 3),
            (bisect.bisect_right, [1, 2, 2, 3, 3, 3, 4, 4, 4, 4], 0, 0),
            (bisect.bisect_right, [1, 2, 2, 3, 3, 3, 4, 4, 4, 4], 1, 1),
            (bisect.bisect_right, [1, 2, 2, 3, 3, 3, 4, 4, 4, 4], 1.5, 1),
            (bisect.bisect_right, [1, 2, 2, 3, 3, 3, 4, 4, 4, 4], 2, 3),
            (bisect.bisect_right, [1, 2, 2, 3, 3, 3, 4, 4, 4, 4], 2.5, 3),
            (bisect.bisect_right, [1, 2, 2, 3, 3, 3, 4, 4, 4, 4], 3, 6),
            (bisect.bisect_right, [1, 2, 2, 3, 3, 3, 4, 4, 4, 4], 3.5, 6),
            (bisect.bisect_right, [1, 2, 2, 3, 3, 3, 4, 4, 4, 4], 4, 10),
            (bisect.bisect_right, [1, 2, 2, 3, 3, 3, 4, 4, 4, 4], 5, 10),

            (bisect.bisect_left, empty, 1, 0),
            (bisect.bisect_left, [1], 0, 0),
            (bisect.bisect_left, [1], 1, 0),
            (bisect.bisect_left, [1], 2, 1),
            (bisect.bisect_left, [1, 1], 0, 0),
            (bisect.bisect_left, [1, 1], 1, 0),
            (bisect.bisect_left, [1, 1], 2, 2),
            (bisect.bisect_left, [1, 1, 1], 0, 0),
            (bisect.bisect_left, [1, 1, 1], 1, 0),
            (bisect.bisect_left, [1, 1, 1], 2, 3),
            (bisect.bisect_left, [1, 1, 1, 1], 0, 0),
            (bisect.bisect_left, [1, 1, 1, 1], 1, 0),
            (bisect.bisect_left, [1, 1, 1, 1], 2, 4),
            (bisect.bisect_left, [1, 2], 0, 0),
            (bisect.bisect_left, [1, 2], 1, 0),
            (bisect.bisect_left, [1, 2], 1.5, 1),
            (bisect.bisect_left, [1, 2], 2, 1),
            (bisect.bisect_left, [1, 2], 3, 2),
            (bisect.bisect_left, [1, 1, 2, 2], 0, 0),
            (bisect.bisect_left, [1, 1, 2, 2], 1, 0),
            (bisect.bisect_left, [1, 1, 2, 2], 1.5, 2),
            (bisect.bisect_left, [1, 1, 2, 2], 2, 2),
            (bisect.bisect_left, [1, 1, 2, 2], 3, 4),
            (bisect.bisect_left, [1, 2, 3], 0, 0),
            (bisect.bisect_left, [1, 2, 3], 1, 0),
            (bisect.bisect_left, [1, 2, 3], 1.5, 1),
            (bisect.bisect_left, [1, 2, 3], 2, 1),
            (bisect.bisect_left, [1, 2, 3], 2.5, 2),
            (bisect.bisect_left, [1, 2, 3], 3, 2),
            (bisect.bisect_left, [1, 2, 3], 4, 3),
            (bisect.bisect_left, [1, 2, 2, 3, 3, 3, 4, 4, 4, 4], 0, 0),
            (bisect.bisect_left, [1, 2, 2, 3, 3, 3, 4, 4, 4, 4], 1, 0),
            (bisect.bisect_left, [1, 2, 2, 3, 3, 3, 4, 4, 4, 4], 1.5, 1),
            (bisect.bisect_left, [1, 2, 2, 3, 3, 3, 4, 4, 4, 4], 2, 1),
            (bisect.bisect_left, [1, 2, 2, 3, 3, 3, 4, 4, 4, 4], 2.5, 3),
            (bisect.bisect_left, [1, 2, 2, 3, 3, 3, 4, 4, 4, 4], 3, 3),
            (bisect.bisect_left, [1, 2, 2, 3, 3, 3, 4, 4, 4, 4], 3.5, 6),
            (bisect.bisect_left, [1, 2, 2, 3, 3, 3, 4, 4, 4, 4], 4, 6),
            (bisect.bisect_left, [1, 2, 2, 3, 3, 3, 4, 4, 4, 4], 5, 10)
        ]

    def test_precomputed(self) -> None:
        for func, data, elem, expected in self.precomputedCases:
            self.assertEqual(func(data, elem), expected)
            self.assertEqual(func(UserList(data), elem), expected)

    def test_negative_lo(self) -> None:
        # Issue 3301
        with self.assertRaises(ValueError):
            bisect.bisect_left([1, 2, 3], 5, -1, 3)
        with self.assertRaises(ValueError):
            bisect.bisect_right([1, 2, 3], 5, -1, 3)
        with self.assertRaises(ValueError):
            bisect.insort_left([1, 2, 3], 5, -1, 3)
        with self.assertRaises(ValueError):
            bisect.insort_right([1, 2, 3], 5, -1, 3)

    def test_large_range(self) -> None:
        # Issue 13496
        n = MAXSIZE
        data = range(n-1)
        self.assertEqual(bisect.bisect_left(data, n-3), n-3)
        self.assertEqual(bisect.bisect_right(data, n-3), n-2)
        self.assertEqual(bisect.bisect_left(data, n-3, n-10, n), n-3)
        self.assertEqual(bisect.bisect_right(data, n-3, n-10, n), n-2)

    def test_large_pyrange(self) -> None:
        # Same as above, but without C-imposed limits on range() parameters
        n = MAXSIZE
        data = Range(0, n-1)
        self.assertEqual(bisect.bisect_left(data, n-3), n-3)
        self.assertEqual(bisect.bisect_right(data, n-3), n-2)
        self.assertEqual(bisect.bisect_left(data, n-3, n-10, n), n-3)
        self.assertEqual(bisect.bisect_right(data, n-3, n-10, n), n-2)

    def test_random(self, n: int = 25) -> None:
        from random import randrange
        for i in range(n):
            data = [randrange(0, n, 2) for j in range(i)]
            data.sort()
            elem = randrange(-1, n+1)
            ip = bisect.bisect_left(data, elem)
            if ip < len(data):
                self.assertTrue(elem <= data[ip])
            if ip > 0:
                self.assertTrue(data[ip-1] < elem)
            ip = bisect.bisect_right(data, elem)
            if ip < len(data):
                self.assertTrue(elem < data[ip])
            if ip > 0:
                self.assertTrue(data[ip-1] <= elem)

    def test_optionalSlicing(self) -> None:
        for func, data, elem, expected in self.precomputedCases:
            for lo in range(4):
                lo = min(len(data), lo)
                for hi in range(3,8):
                    hi = min(len(data), hi)
                    ip = func(data, elem, lo, hi)
                    self.assertTrue(lo <= ip <= hi)
                    if func is bisect.bisect_left and ip < hi:
                        self.assertTrue(elem <= data[ip])
                    if func is bisect.bisect_left and ip > lo:
                        self.assertTrue(data[ip-1] < elem)
                    if func is bisect.bisect_right and ip < hi:
                        self.assertTrue(elem < data[ip])
                    if func is bisect.bisect_right and ip > lo:
                        self.assertTrue(data[ip-1] <= elem)
                    self.assertEqual(ip, max(lo, min(hi, expected)))

    def test_backcompatibility(self) -> None:
        self.assertEqual(bisect.bisect, bisect.bisect_right)

    def test_keyword_args(self) -> None:
        data = [10, 20, 30, 40, 50]
        self.assertEqual(bisect.bisect_left(a=data, x=25, lo=1, hi=3), 2)
        self.assertEqual(bisect.bisect_right(a=data, x=25, lo=1, hi=3), 2)
        self.assertEqual(bisect.bisect(a=data, x=25, lo=1, hi=3), 2)
        bisect.insort_left(a=data, x=25, lo=1, hi=3)
        bisect.insort_right(a=data, x=25, lo=1, hi=3)
        bisect.insort(a=data, x=25, lo=1, hi=3)
        self.assertEqual(data, [10, 20, 25, 25, 25, 30, 40, 50])

    def test_lookups_with_key_function(self) -> None:
        # Invariant: Index with a keyfunc on an array
        # should match the index on an array where
        # key function has already been applied.

        keyfunc = abs
        arr = sorted([2, -4, 6, 8, -10], key=keyfunc)
        precomputed_arr = list(map(keyfunc, arr))
        for x in precomputed_arr:
            self.assertEqual(
                bisect.bisect_left(arr, x, key=keyfunc),
                bisect.bisect_left(precomputed_arr, x)
            )
            self.assertEqual(
                bisect.bisect_right(arr, x, key=keyfunc),
                bisect.bisect_right(precomputed_arr, x)
            )

        keyfunc = str.casefold
        arr = sorted('aBcDeEfgHhiIiij', key=keyfunc)
        precomputed_arr = list(map(keyfunc, arr))
        for x in precomputed_arr:
            self.assertEqual(
                bisect.bisect_left(arr, x, key=keyfunc),
                bisect.bisect_left(precomputed_arr, x)
            )
            self.assertEqual(
                bisect.bisect_right(arr, x, key=keyfunc),
                bisect.bisect_right(precomputed_arr, x)
            )

    def test_insort(self) -> None:
        from random import shuffle
        # Invariant:  As random elements are inserted in
        # a target list, the targetlist remains sorted.
        keyfunc = abs
        data = list(range(-10, 11)) + list(range(-20, 20, 2))
        shuffle(data)
        target: list[int] = []
        for x in data:
            bisect.insort_left(target, x, key=keyfunc)
            self.assertEqual(
                sorted(target, key=keyfunc),
                target
            )
        target = []
        for x in data:
            bisect.insort_right(target, x, key=keyfunc)
            self.assertEqual(
                sorted(target, key=keyfunc),
                target
            )

    def test_lt_returns_notimplemented(self) -> None:
        data = [A(i) for i in range(100)]
        i1 = bisect.bisect_left(data, A(40))
        i2 = bisect.bisect_right(data, A(40))
        self.assertEqual(i1, 40)
        self.assertEqual(i2, 41)


#==============================================================================

class TestInsort(unittest.TestCase):
    def test_vsBuiltinSort(self, n: int = 500) -> None:
        from random import choice
        insorted: list[str] = []
        for i in range(n):
            digit = choice("0123456789")
            if digit in "02468":
                f = bisect.insort_left
            else:
                f = bisect.insort_right
            f(insorted, digit)
        self.assertEqual(sorted(insorted), insorted)

    def test_backcompatibility(self) -> None:
        self.assertEqual(bisect.insort, bisect.insort_right)


#==============================================================================

class CmpErr:
    "Dummy element that always raises an error during comparison"
    def __lt__(self, other: object) -> bool:
        raise ZeroDivisionError
    def __gt__(self, other: object) -> bool:
        raise ZeroDivisionError
    def __le__(self, other: object) -> bool:
        raise ZeroDivisionError
    def __ge__(self, other: object) -> bool:
        raise ZeroDivisionError
    def __eq__(self, other: object) -> bool:
        raise ZeroDivisionError
    def __ne__(self, other: object) -> bool:
        raise ZeroDivisionError

class TestErrorHandling(unittest.TestCase):
    def test_cmp_err(self) -> None:
        seq = [CmpErr(), CmpErr(), CmpErr()]
        for f in (bisect.bisect_left, bisect.bisect_right):
            with self.assertRaises(ZeroDivisionError):
                f(seq, CmpErr())
        for f in (bisect.insort_left, bisect.insort_right):
            with self.assertRaises(ZeroDivisionError):
                f(seq, CmpErr())


#==============================================================================

class TestDocExample(unittest.TestCase):
    def test_grades(self) -> None:
        def grade(score: int, breakpoints: list[int] = [60, 70, 80, 90], grades: str = 'FDCBA') -> str:
            i = bisect.bisect(breakpoints, score)
            return grades[i]

        result = [grade(score) for score in [33, 99, 77, 70, 89, 90, 100]]
        self.assertEqual(result, ['F', 'A', 'C', 'C', 'B', 'A', 'A'])

    def test_colors(self) -> None:
        data = [('red', 5), ('blue', 1), ('yellow', 8), ('black', 0)]
        data.sort(key=lambda r: r[1])
        keys = [r[1] for r in data]
        bisect_left = bisect.bisect_left
        self.assertEqual(data[bisect_left(keys, 0)], ('black', 0))
        self.assertEqual(data[bisect_left(keys, 1)], ('blue', 1))
        self.assertEqual(data[bisect_left(keys, 5)], ('red', 5))
        self.assertEqual(data[bisect_left(keys, 8)], ('yellow', 8))


if __name__ == "__main__":
    t1 = TestBisect()
    t1.run('TestBisect.test_precomputed', t1.test_precomputed)
    t2 = TestBisect()
    t2.run('TestBisect.test_negative_lo', t2.test_negative_lo)
    t3 = TestBisect()
    t3.run('TestBisect.test_large_range', t3.test_large_range)
    t4 = TestBisect()
    t4.run('TestBisect.test_large_pyrange', t4.test_large_pyrange)
    t5 = TestBisect()
    t5.run('TestBisect.test_random', lambda: t5.test_random())
    t6 = TestBisect()
    t6.run('TestBisect.test_optionalSlicing', t6.test_optionalSlicing)
    t7 = TestBisect()
    t7.run('TestBisect.test_backcompatibility', t7.test_backcompatibility)
    t8 = TestBisect()
    t8.run('TestBisect.test_keyword_args', t8.test_keyword_args)
    t9 = TestBisect()
    t9.run('TestBisect.test_lookups_with_key_function', t9.test_lookups_with_key_function)
    t10 = TestBisect()
    t10.run('TestBisect.test_insort', t10.test_insort)
    t11 = TestBisect()
    t11.run('TestBisect.test_lt_returns_notimplemented', t11.test_lt_returns_notimplemented)
    t12 = TestInsort()
    t12.run('TestInsort.test_vsBuiltinSort', lambda: t12.test_vsBuiltinSort())
    t13 = TestInsort()
    t13.run('TestInsort.test_backcompatibility', t13.test_backcompatibility)
    t14 = TestErrorHandling()
    t14.run('TestErrorHandling.test_cmp_err', t14.test_cmp_err)
    t15 = TestDocExample()
    t15.run('TestDocExample.test_grades', t15.test_grades)
    t16 = TestDocExample()
    t16.run('TestDocExample.test_colors', t16.test_colors)
