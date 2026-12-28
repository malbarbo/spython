# Lib/test/test_graphlib.py of CPython 3.13.5, with the licence in compiler/library/Lib/LICENSE.txt.
# Changes: the types of the parameters, of the empty sorters and of the empty dicts, a call for each
# test at the end, and `assertRaises` is always a context.
# Out: `test_cycle`, which unpacks `e.args`, a tuple of `Any` that the checker refuses, and
# `test_static_order_does_not_change_with_the_hash_seed`, which runs a process of Python.

import graphlib
import unittest
from typing import Iterable, Iterator

class TestTopologicalSort(unittest.TestCase):
    def _test_graph(
        self, graph: dict[int, Iterable[int]], expected: list[tuple[int, ...]]
    ) -> None:
        def static_order_with_groups(
            ts: graphlib.TopologicalSorter[int],
        ) -> Iterator[tuple[int, ...]]:
            ts.prepare()
            while ts.is_active():
                nodes = ts.get_ready()
                for node in nodes:
                    ts.done(node)
                yield tuple(sorted(nodes))

        ts = graphlib.TopologicalSorter(graph)
        self.assertEqual(list(static_order_with_groups(ts)), list(expected))

        ts = graphlib.TopologicalSorter(graph)
        # need to be a bit careful comparing the result of ts.static_order and
        # expected, because the order within a group is dependent on set
        # iteration order
        it = iter(ts.static_order())
        for group in expected:
            tsgroup = {next(it) for element in group}
            self.assertEqual(set(group), tsgroup)

    def test_simple_cases(self) -> None:
        self._test_graph(
            {2: {11}, 9: {11, 8}, 10: {11, 3}, 11: {7, 5}, 8: {7, 3}},
            [(3, 5, 7), (8, 11), (2, 9, 10)],
        )

        empty: dict[int, int] = {}
        self._test_graph({1: empty}, [(1,)])

        self._test_graph(
            {x: {x + 1} for x in range(10)}, [(x,) for x in range(10, -1, -1)]
        )

        self._test_graph(
            {2: {3}, 3: {4}, 4: {5}, 5: {1}, 11: {12}, 12: {13}, 13: {14}, 14: {15}},
            [(1, 15), (5, 14), (4, 13), (3, 12), (2, 11)],
        )

        self._test_graph(
            {
                0: [1, 2],
                1: [3],
                2: [5, 6],
                3: [4],
                4: [9],
                5: [3],
                6: [7],
                7: [8],
                8: [4],
                9: [],
            },
            [(9,), (4,), (3, 8), (1, 5, 7), (6,), (2,), (0,)],
        )

        self._test_graph({0: [1, 2], 1: [], 2: [3], 3: []}, [(1, 3), (2,), (0,)])

        self._test_graph(
            {0: [1, 2], 1: [], 2: [3], 3: [], 4: [5], 5: [6], 6: []},
            [(1, 3, 6), (2, 5), (0, 4)],
        )

    def test_no_dependencies(self) -> None:
        self._test_graph({1: {2}, 3: {4}, 5: {6}}, [(2, 4, 6), (1, 3, 5)])

        self._test_graph({1: set(), 3: set(), 5: set()}, [(1, 3, 5)])

    def test_the_node_multiple_times(self) -> None:
        # Test same node multiple times in dependencies
        self._test_graph({1: {2}, 3: {4}, 0: [2, 4, 4, 4, 4, 4]}, [(2, 4), (0, 1, 3)])

        # Test adding the same dependency multiple times
        ts: graphlib.TopologicalSorter[int] = graphlib.TopologicalSorter()
        ts.add(1, 2)
        ts.add(1, 2)
        ts.add(1, 2)
        self.assertEqual([*ts.static_order()], [2, 1])

    def test_graph_with_iterables(self) -> None:
        dependson = (2 * x + 1 for x in range(5))
        ts = graphlib.TopologicalSorter({0: dependson})
        self.assertEqual(list(ts.static_order()), [1, 3, 5, 7, 9, 0])

    def test_add_dependencies_for_same_node_incrementally(self) -> None:
        # Test same node multiple times
        ts: graphlib.TopologicalSorter[int] = graphlib.TopologicalSorter()
        ts.add(1, 2)
        ts.add(1, 3)
        ts.add(1, 4)
        ts.add(1, 5)

        ts2 = graphlib.TopologicalSorter({1: {2, 3, 4, 5}})
        self.assertEqual([*ts.static_order()], [*ts2.static_order()])

    def test_empty(self) -> None:
        self._test_graph({}, [])

    def test_calls_before_prepare(self) -> None:
        ts: graphlib.TopologicalSorter[int] = graphlib.TopologicalSorter()

        with self.assertRaisesRegex(ValueError, r"prepare\(\) must be called first"):
            ts.get_ready()
        with self.assertRaisesRegex(ValueError, r"prepare\(\) must be called first"):
            ts.done(3)
        with self.assertRaisesRegex(ValueError, r"prepare\(\) must be called first"):
            ts.is_active()

    def test_prepare_multiple_times(self) -> None:
        ts: graphlib.TopologicalSorter[int] = graphlib.TopologicalSorter()
        ts.prepare()
        with self.assertRaisesRegex(ValueError, r"cannot prepare\(\) more than once"):
            ts.prepare()

    def test_invalid_nodes_in_done(self) -> None:
        ts: graphlib.TopologicalSorter[int] = graphlib.TopologicalSorter()
        ts.add(1, 2, 3, 4)
        ts.add(2, 3, 4)
        ts.prepare()
        ts.get_ready()

        with self.assertRaisesRegex(ValueError, "node 2 was not passed out"):
            ts.done(2)
        with self.assertRaisesRegex(ValueError, r"node 24 was not added using add\(\)"):
            ts.done(24)

    def test_done(self) -> None:
        ts: graphlib.TopologicalSorter[int] = graphlib.TopologicalSorter()
        ts.add(1, 2, 3, 4)
        ts.add(2, 3)
        ts.prepare()

        self.assertEqual(ts.get_ready(), (3, 4))
        # If we don't mark anything as done, get_ready() returns nothing
        self.assertEqual(ts.get_ready(), ())
        ts.done(3)
        # Now 2 becomes available as 3 is done
        self.assertEqual(ts.get_ready(), (2,))
        self.assertEqual(ts.get_ready(), ())
        ts.done(4)
        ts.done(2)
        # Only 1 is missing
        self.assertEqual(ts.get_ready(), (1,))
        self.assertEqual(ts.get_ready(), ())
        ts.done(1)
        self.assertEqual(ts.get_ready(), ())
        self.assertFalse(ts.is_active())

    def test_is_active(self) -> None:
        ts: graphlib.TopologicalSorter[int] = graphlib.TopologicalSorter()
        ts.add(1, 2)
        ts.prepare()

        self.assertTrue(ts.is_active())
        self.assertEqual(ts.get_ready(), (2,))
        self.assertTrue(ts.is_active())
        ts.done(2)
        self.assertTrue(ts.is_active())
        self.assertEqual(ts.get_ready(), (1,))
        self.assertTrue(ts.is_active())
        ts.done(1)
        self.assertFalse(ts.is_active())

    def test_not_hashable_nodes(self) -> None:
        ts: graphlib.TopologicalSorter[object] = graphlib.TopologicalSorter()
        empty: dict[str, int] = dict()
        with self.assertRaises(TypeError):
            ts.add(empty, 1)
        with self.assertRaises(TypeError):
            ts.add(1, empty)
        with self.assertRaises(TypeError):
            ts.add(empty, empty)

    def test_order_of_insertion_does_not_matter_between_groups(self) -> None:
        def get_groups(ts: graphlib.TopologicalSorter[int]) -> Iterator[set[int]]:
            ts.prepare()
            while ts.is_active():
                nodes = ts.get_ready()
                ts.done(*nodes)
                yield set(nodes)

        ts: graphlib.TopologicalSorter[int] = graphlib.TopologicalSorter()
        ts.add(3, 2, 1)
        ts.add(1, 0)
        ts.add(4, 5)
        ts.add(6, 7)
        ts.add(4, 7)

        ts2: graphlib.TopologicalSorter[int] = graphlib.TopologicalSorter()
        ts2.add(1, 0)
        ts2.add(3, 2, 1)
        ts2.add(4, 7)
        ts2.add(6, 7)
        ts2.add(4, 5)

        self.assertEqual(list(get_groups(ts)), list(get_groups(ts2)))


if __name__ == "__main__":
    t1 = TestTopologicalSort()
    t1.run('TestTopologicalSort.test_simple_cases', t1.test_simple_cases)
    t2 = TestTopologicalSort()
    t2.run('TestTopologicalSort.test_no_dependencies', t2.test_no_dependencies)
    t3 = TestTopologicalSort()
    t3.run('TestTopologicalSort.test_the_node_multiple_times', t3.test_the_node_multiple_times)
    t4 = TestTopologicalSort()
    t4.run('TestTopologicalSort.test_graph_with_iterables', t4.test_graph_with_iterables)
    t5 = TestTopologicalSort()
    t5.run('TestTopologicalSort.test_add_dependencies_for_same_node_incrementally', t5.test_add_dependencies_for_same_node_incrementally)
    t6 = TestTopologicalSort()
    t6.run('TestTopologicalSort.test_empty', t6.test_empty)
    t7 = TestTopologicalSort()
    t7.run('TestTopologicalSort.test_calls_before_prepare', t7.test_calls_before_prepare)
    t8 = TestTopologicalSort()
    t8.run('TestTopologicalSort.test_prepare_multiple_times', t8.test_prepare_multiple_times)
    t9 = TestTopologicalSort()
    t9.run('TestTopologicalSort.test_invalid_nodes_in_done', t9.test_invalid_nodes_in_done)
    t10 = TestTopologicalSort()
    t10.run('TestTopologicalSort.test_done', t10.test_done)
    t11 = TestTopologicalSort()
    t11.run('TestTopologicalSort.test_is_active', t11.test_is_active)
    t12 = TestTopologicalSort()
    t12.run('TestTopologicalSort.test_not_hashable_nodes', t12.test_not_hashable_nodes)
    t13 = TestTopologicalSort()
    t13.run('TestTopologicalSort.test_order_of_insertion_does_not_matter_between_groups', t13.test_order_of_insertion_does_not_matter_between_groups)
