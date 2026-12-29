# Lib/test/test_enumerate.py of CPython 3.13.5, with the licence in compiler/library/Lib/LICENSE.txt.
# It has `TestLongStart`, with the classes that its tests use.
# Changes: the types of the parameters, a call for each test at the end, `assertRaises` is always a
# context, `MAXSIZE` is the `maxsize` of `sys`, and `E` raises the error in place of a division by
# 0.
# Out, by the checker: the class `G`, without `__iter__`, and the ones that are no iterable. Out, by
# the compiler: the tests of `pickle`, of the reuse of the tuples and of `gc`.

import unittest
from typing import Iterable, Iterator

MAXSIZE = 2**63 - 1


class I:
    'Sequence using iterator protocol'
    def __init__(self, seqn: str) -> None:
        self.seqn = seqn
        self.i = 0
    def __iter__(self) -> 'I':
        return self
    def __next__(self) -> str:
        if self.i >= len(self.seqn): raise StopIteration
        v = self.seqn[self.i]
        self.i += 1
        return v


class Ig:
    'Sequence using iterator protocol defined with a generator'
    def __init__(self, seqn: str) -> None:
        self.seqn = seqn
        self.i = 0
    def __iter__(self) -> Iterator[str]:
        for val in self.seqn:
            yield val


class E:
    'Test propagation of exceptions'
    def __init__(self, seqn: str) -> None:
        self.seqn = seqn
        self.i = 0
    def __iter__(self) -> 'E':
        return self
    def __next__(self) -> str:
        raise ZeroDivisionError


class TestLongStart(unittest.TestCase):
    seq, res = 'abc', [(MAXSIZE+1,'a'), (MAXSIZE+2,'b'),
                       (MAXSIZE+3,'c')]

    def enum(self, iterable: Iterable[str], start: int = MAXSIZE + 1) -> 'enumerate[str]':
        return enumerate(iterable, start=start)

    def test_basicfunction(self) -> None:
        e = self.enum(self.seq)
        self.assertEqual(iter(e), e)
        self.assertEqual(list(self.enum(self.seq)), self.res)

    def test_iteratorseqn(self) -> None:
        self.assertEqual(list(self.enum(I(self.seq))), self.res)
        e = self.enum(I(''))
        with self.assertRaises(StopIteration):
            next(e)

    def test_iteratorgenerator(self) -> None:
        self.assertEqual(list(self.enum(Ig(self.seq))), self.res)
        e = self.enum(Ig(''))
        with self.assertRaises(StopIteration):
            next(e)

    def test_exception_propagation(self) -> None:
        with self.assertRaises(ZeroDivisionError):
            list(self.enum(E(self.seq)))


tests = TestLongStart()
tests.run('TestLongStart.test_basicfunction', tests.test_basicfunction)
tests.run('TestLongStart.test_iteratorseqn', tests.test_iteratorseqn)
tests.run('TestLongStart.test_iteratorgenerator', tests.test_iteratorgenerator)
tests.run('TestLongStart.test_exception_propagation', tests.test_exception_propagation)
