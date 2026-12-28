# Lib/test/test_heapq.py of CPython 3.13.5, with the licence in compiler/library/Lib/LICENSE.txt.
# Changes: the types of the parameters and of the empty lists, a call for each test at the end,
# `assertRaises` is always a context, the tests name `heapq` and run once, since there is no
# version in C, `chain` is a function of this file, the keys of `test_merge` are `lambda`s and not
# `itemgetter`s, each in a call of `check_merge`, the class `LT` is out of its test, `CmpErr` has a
# `def` for each comparison and is compared with itself, `test_cmp_err` has no loop over functions
# of two types, `test_iterable_args` calls a method for each iterable, `L` has no `G` inside, and
# the two tests of a heap that changes expect the `IndexError` of the Python version alone. The
# calls with a `None`, with too few arguments and of the class `LE` are out, by the checker.
# Out, by the checker: `test_non_sequence`, `test_len_only`, `test_arg_parsing`, and the classes
# `G`, `X` and `N` of `test_iterable_args`. Out, by the compiler: `TestModules`, with `getattr` and
# `__module__`, `load_tests`, with `doctest`, and `test_merge_stability` and the two
# `test_comparison_operator_modifiying_heap`, with a subclass of `int`.

import heapq
import random
import unittest
from typing import Callable, Iterable, Iterator, Protocol, Self, Sequence

class Order(Protocol):
    def __lt__(self, other: Self, /) -> bool: ...

type Pair = tuple[str, int]

class TestHeap(unittest.TestCase):

    def test_push_pop(self) -> None:
        # 1) Push 256 random numbers and pop them off, verifying all's OK.
        heap: list[float] = []
        data: list[float] = []
        self.check_invariant(heap)
        for i in range(256):
            item = random.random()
            data.append(item)
            heapq.heappush(heap, item)
            self.check_invariant(heap)
        results: list[float] = []
        while heap:
            item = heapq.heappop(heap)
            self.check_invariant(heap)
            results.append(item)
        data_sorted = data[:]
        data_sorted.sort()
        self.assertEqual(data_sorted, results)
        # 2) Check that the invariant holds for a sorted array
        self.check_invariant(results)

    def check_invariant(self, heap: list[float]) -> None:
        # Check the heap invariant.
        for pos, item in enumerate(heap):
            if pos: # pos 0 has no parent
                parentpos = (pos-1) >> 1
                self.assertTrue(heap[parentpos] <= item)

    def test_heapify(self) -> None:
        for size in list(range(30)) + [20000]:
            heap = [random.random() for dummy in range(size)]
            heapq.heapify(heap)
            self.check_invariant(heap)

    def test_naive_nbest(self) -> None:
        data = [random.randrange(2000) for i in range(1000)]
        heap: list[int] = []
        for item in data:
            heapq.heappush(heap, item)
            if len(heap) > 10:
                heapq.heappop(heap)
        heap.sort()
        self.assertEqual(heap, sorted(data)[-10:])

    def heapiter(self, heap: list[int]) -> Iterator[int]:
        # An iterator returning a heap's elements, smallest-first.
        try:
            while 1:
                yield heapq.heappop(heap)
        except IndexError:
            pass

    def test_nbest(self) -> None:
        # Less-naive "N-best" algorithm, much faster (if len(data) is big
        # enough <wink>) than sorting all of data.  However, if we had a max
        # heap instead of a min heap, it could go faster still via
        # heapify'ing all of data (linear time), then doing 10 heappops
        # (10 log-time steps).
        data = [random.randrange(2000) for i in range(1000)]
        heap = data[:10]
        heapq.heapify(heap)
        for item in data[10:]:
            if item > heap[0]:  # this gets rarer the longer we run
                heapq.heapreplace(heap, item)
        self.assertEqual(list(self.heapiter(heap)), sorted(data)[-10:])

    def test_nbest_with_pushpop(self) -> None:
        data = [random.randrange(2000) for i in range(1000)]
        heap = data[:10]
        heapq.heapify(heap)
        for item in data[10:]:
            heapq.heappushpop(heap, item)
        self.assertEqual(list(self.heapiter(heap)), sorted(data)[-10:])
        empty: list[str] = []
        self.assertEqual(heapq.heappushpop(empty, 'x'), 'x')

    def test_heappushpop(self) -> None:
        empty: list[float] = []
        h: list[float] = []
        x = heapq.heappushpop(h, 10)
        self.assertEqual((h, x), (empty, 10))

        h = [10]
        x = heapq.heappushpop(h, 10.0)
        self.assertEqual((h, x), ([10], 10.0))
        self.assertEqual(type(h[0]), int)
        self.assertEqual(type(x), float)

        h = [10]
        x = heapq.heappushpop(h, 9)
        self.assertEqual((h, x), ([10], 9))

        h = [10]
        x = heapq.heappushpop(h, 11)
        self.assertEqual((h, x), ([11], 10))

    def test_heappop_max(self) -> None:
        # _heapop_max has an optimization for one-item lists which isn't
        # covered in other tests, so test that case explicitly here
        h = [3, 2]
        self.assertEqual(heapq._heappop_max(h), 3)
        self.assertEqual(heapq._heappop_max(h), 2)

    def test_heapsort(self) -> None:
        # Exercise everything with repeated heapsort checks
        for trial in range(100):
            size = random.randrange(50)
            data = [random.randrange(25) for i in range(size)]
            if trial & 1:     # Half of the time, use heapify
                heap = data[:]
                heapq.heapify(heap)
            else:             # The rest of the time, use heappush
                heap = data[:0]
                for item in data:
                    heapq.heappush(heap, item)
            heap_sorted = [heapq.heappop(heap) for i in range(size)]
            self.assertEqual(heap_sorted, sorted(data))

    def check_merge(
        self, inputs: list[list[Pair]], key: Callable[[Pair], Order] | None
    ) -> None:
        for reverse in [False, True]:
            seqs: list[list[Pair]] = []
            for seq in inputs:
                seqs.append(sorted(seq, key=key, reverse=reverse))
            self.assertEqual(sorted(chain(inputs), key=key, reverse=reverse),
                             list(heapq.merge(*seqs, key=key, reverse=reverse)))
            none: list[list[int]] = []
            self.assertEqual(list(heapq.merge(*none)), inputs[:0])

    def test_merge(self) -> None:
        inputs: list[list[Pair]] = []
        for i in range(random.randrange(25)):
            row: list[Pair] = []
            for j in range(random.randrange(100)):
                tup = random.choice('ABC'), random.randrange(-500, 500)
                row.append(tup)
            inputs.append(row)

        self.check_merge(inputs, None)
        self.check_merge(inputs, lambda t: t[0])
        self.check_merge(inputs, lambda t: t[1])
        self.check_merge(inputs, lambda t: (t[1], t[0]))

    def test_empty_merges(self) -> None:
        # Merging two empty lists (with or without a key) should produce
        # another empty list.
        empty: list[int] = []
        self.assertEqual(list(heapq.merge(empty, empty)), empty)
        self.assertEqual(list(heapq.merge(empty, empty, key=lambda x: 6)), empty)

    def test_merge_does_not_suppress_index_error(self) -> None:
        # Issue 19018: Heapq.merge suppresses IndexError from user generator
        def iterable() -> Iterator[int]:
            s = list(range(10))
            for i in range(20):
                yield s[i]       # IndexError when i > 10
        with self.assertRaises(IndexError):
            list(heapq.merge(iterable(), iterable()))

    def test_nsmallest(self) -> None:
        data = [(random.randrange(2000), i) for i in range(1000)]
        keys: list[Callable[[tuple[int, int]], int] | None] = [None, lambda x:  x[0] * 547 % 2000]
        for f in keys:
            for n in (0, 1, 2, 10, 100, 400, 999, 1000, 1100):
                self.assertEqual(list(heapq.nsmallest(n, data)),
                                 sorted(data)[:n])
                self.assertEqual(list(heapq.nsmallest(n, data, key=f)),
                                 sorted(data, key=f)[:n])

    def test_nlargest(self) -> None:
        data = [(random.randrange(2000), i) for i in range(1000)]
        keys: list[Callable[[tuple[int, int]], int] | None] = [None, lambda x:  x[0] * 547 % 2000]
        for f in keys:
            for n in (0, 1, 2, 10, 100, 400, 999, 1000, 1100):
                self.assertEqual(list(heapq.nlargest(n, data)),
                                 sorted(data, reverse=True)[:n])
                self.assertEqual(list(heapq.nlargest(n, data, key=f)),
                                 sorted(data, key=f, reverse=True)[:n])

    def test_comparison_operator(self) -> None:
        # Issue 3051: Make sure heapq works with both __lt__
        # For python 3.0, __le__ alone is not enough
        data = [random.random() for i in range(100)]
        target = sorted(data, reverse=True)
        heap = [LT(x) for x in data]
        heapq.heapify(heap)
        self.assertEqual([heapq.heappop(heap).x for i in range(len(heap))], target)


class LT:
    def __init__(self, x: float) -> None:
        self.x = x
    def __lt__(self, other: 'LT') -> bool:
        return self.x > other.x


#==============================================================================

class CmpErr:
    "Dummy element that always raises an error during comparison"
    def __eq__(self, other: object) -> bool:
        raise ZeroDivisionError
    def __ne__(self, other: object) -> bool:
        raise ZeroDivisionError
    def __lt__(self, other: 'CmpErr') -> bool:
        raise ZeroDivisionError
    def __le__(self, other: 'CmpErr') -> bool:
        raise ZeroDivisionError
    def __gt__(self, other: 'CmpErr') -> bool:
        raise ZeroDivisionError
    def __ge__(self, other: 'CmpErr') -> bool:
        raise ZeroDivisionError

def chain(seqs: Iterable[Iterable[Pair]]) -> Iterator[Pair]:
    for seq in seqs:
        yield from seq

def R[T](seqn: Iterable[T]) -> Iterator[T]:
    'Regular generator'
    for i in seqn:
        yield i

class I[T]:
    'Sequence using iterator protocol'
    def __init__(self, seqn: Sequence[T]) -> None:
        self.seqn = seqn
        self.i = 0
    def __iter__(self) -> Iterator[T]:
        return self
    def __next__(self) -> T:
        if self.i >= len(self.seqn): raise StopIteration
        v = self.seqn[self.i]
        self.i += 1
        return v

class Ig[T]:
    'Sequence using iterator protocol defined with a generator'
    def __init__(self, seqn: Sequence[T]) -> None:
        self.seqn = seqn
        self.i = 0
    def __iter__(self) -> Iterator[T]:
        for val in self.seqn:
            yield val

class E[T]:
    'Test propagation of exceptions'
    def __init__(self, seqn: Sequence[T]) -> None:
        self.seqn = seqn
        self.i = 0
    def __iter__(self) -> Iterator[int]:
        return self
    def __next__(self) -> int:
        return 3 // self.i

class S[T]:
    'Test immediate stop'
    def __init__(self, seqn: Sequence[T]) -> None:
        pass
    def __iter__(self) -> Iterator[int]:
        return self
    def __next__(self) -> int:
        raise StopIteration

def L[T](seqn: Sequence[T]) -> Iterator[T]:
    'Test multiple tiers of iterators'
    return map(lambda x:x, R(Ig(seqn)))


class SideEffectLT:
    def __init__(self, value: int, heap: 'list[SideEffectLT]') -> None:
        self.value = value
        self.heap = heap

    def __lt__(self, other: 'SideEffectLT') -> bool:
        self.heap[:] = []
        return self.value < other.value


class TestErrorHandling(unittest.TestCase):

    def test_cmp_err(self) -> None:
        seq = [CmpErr(), CmpErr(), CmpErr()]
        with self.assertRaises(ZeroDivisionError):
            heapq.heapify(seq)
        with self.assertRaises(ZeroDivisionError):
            heapq.heappop(seq)
        with self.assertRaises(ZeroDivisionError):
            heapq.heappush(seq, CmpErr())
        with self.assertRaises(ZeroDivisionError):
            heapq.heapreplace(seq, CmpErr())
        for f in (heapq.nlargest, heapq.nsmallest):
            with self.assertRaises(ZeroDivisionError):
                f(2, seq)

    def check_iterable_args[T: Order](self, s: Sequence[T]) -> None:
        for f in (heapq.nlargest, heapq.nsmallest):
            self.assertEqual(list(f(2, I(s))), list(f(2,s)))
            self.assertEqual(list(f(2, Ig(s))), list(f(2,s)))
            self.assertEqual(list(f(2, L(s))), list(f(2,s)))
            self.assertEqual(list(f(2, R(s))), list(f(2,s)))
            self.assertEqual(list(f(2, S(s))), list(s)[:0])
            with self.assertRaises(ZeroDivisionError):
                f(2, E(s))

    def test_iterable_args(self) -> None:
        self.check_iterable_args("123")
        self.check_iterable_args("")
        self.check_iterable_args(range(1000))
        self.check_iterable_args((1, 1.2))
        self.check_iterable_args(range(2000,2200,5))

    # Issue #17278: the heap may change size while it's being walked.

    def test_heappush_mutating_heap(self) -> None:
        heap: list[SideEffectLT] = []
        heap.extend(SideEffectLT(i, heap) for i in range(200))
        # Python version raises IndexError, C version RuntimeError
        with self.assertRaises(IndexError):
            heapq.heappush(heap, SideEffectLT(5, heap))

    def test_heappop_mutating_heap(self) -> None:
        heap: list[SideEffectLT] = []
        heap.extend(SideEffectLT(i, heap) for i in range(200))
        # Python version raises IndexError, C version RuntimeError
        with self.assertRaises(IndexError):
            heapq.heappop(heap)


if __name__ == "__main__":
    t0 = TestHeap()
    t0.run('TestHeap.test_push_pop', t0.test_push_pop)
    t1 = TestHeap()
    t1.run('TestHeap.test_heapify', t1.test_heapify)
    t2 = TestHeap()
    t2.run('TestHeap.test_naive_nbest', t2.test_naive_nbest)
    t3 = TestHeap()
    t3.run('TestHeap.test_nbest', t3.test_nbest)
    t4 = TestHeap()
    t4.run('TestHeap.test_nbest_with_pushpop', t4.test_nbest_with_pushpop)
    t5 = TestHeap()
    t5.run('TestHeap.test_heappushpop', t5.test_heappushpop)
    t6 = TestHeap()
    t6.run('TestHeap.test_heappop_max', t6.test_heappop_max)
    t7 = TestHeap()
    t7.run('TestHeap.test_heapsort', t7.test_heapsort)
    t8 = TestHeap()
    t8.run('TestHeap.test_merge', t8.test_merge)
    t9 = TestHeap()
    t9.run('TestHeap.test_empty_merges', t9.test_empty_merges)
    t10 = TestHeap()
    t10.run('TestHeap.test_merge_does_not_suppress_index_error', t10.test_merge_does_not_suppress_index_error)
    t11 = TestHeap()
    t11.run('TestHeap.test_nsmallest', t11.test_nsmallest)
    t12 = TestHeap()
    t12.run('TestHeap.test_nlargest', t12.test_nlargest)
    t13 = TestHeap()
    t13.run('TestHeap.test_comparison_operator', t13.test_comparison_operator)
    t14 = TestErrorHandling()
    t14.run('TestErrorHandling.test_cmp_err', t14.test_cmp_err)
    t15 = TestErrorHandling()
    t15.run('TestErrorHandling.test_iterable_args', t15.test_iterable_args)
    t16 = TestErrorHandling()
    t16.run('TestErrorHandling.test_heappush_mutating_heap', t16.test_heappush_mutating_heap)
    t17 = TestErrorHandling()
    t17.run('TestErrorHandling.test_heappop_mutating_heap', t17.test_heappop_mutating_heap)
