//! The modules of the library that the compiler compiles from the Python of
//! CPython.

use std::process::Output;

use indoc::indoc;

use super::{
    assert_fails, assert_runs_to_the_end, assert_same, compile_file_with, python, run_module,
    same_as_cpython_files, stops_with, succeeds_as_cpython, write_files,
};

/// Asserts that the compiled `source` ends with the error of CPython.
fn fails_as_cpython(name: &str, source: &str) {
    let theirs = same_as_cpython_files(name, &[("main.py", source)]);
    assert_fails(&theirs);
}

/// The modules in C of CPython, which it reads from here, so it runs the
/// Python of the library, the one that the compiler has.
const NO_C: [(&str, &str); 2] = [("_bisect.py", NO_MODULE), ("_heapq.py", NO_MODULE)];
const NO_MODULE: &str = "raise ImportError('no C here')\n";

/// Asserts that `source` gives the result of the Python of the library of
/// CPython, and gives the output.
fn runs_as_the_python_of_cpython(name: &str, source: &str) -> Output {
    let [bisect, heapq] = NO_C;
    same_as_cpython_files(name, &[("main.py", source), bisect, heapq])
}

/// The tests of CPython in `source`, a file of `tests/library`, pass in
/// CPython and in the compiled program.
fn the_tests_of_cpython_pass(name: &str, source: &str) {
    // The file calls each test that it has.
    let mut class = "";
    let mut tests = Vec::new();
    for line in source.lines() {
        let name_after = |prefix: &str| {
            let name = line.strip_prefix(prefix)?;
            name.split(['(', ' ']).next()
        };
        if let Some(name) = name_after("class ") {
            class = name;
        } else if let Some(test) = name_after("    def test") {
            tests.push(format!("{class}.test{test} ok"));
        }
    }
    let [bisect, heapq] = NO_C;
    let files = [
        ("main.py", source),
        ("unittest.py", include_str!("../library/unittest.py")),
        ("random.py", include_str!("../library/random.py")),
        bisect,
        heapq,
    ];
    let main = write_files(name, &files);
    let theirs = python(&main);
    let stdout = String::from_utf8_lossy(&theirs.stdout);
    assert_runs_to_the_end(&theirs);
    assert_eq!(stdout.lines().collect::<Vec<_>>(), tests);
    let module = compile_file_with(&main, &["missing-attribute-annotation"])
        .expect("the program to compile");
    assert_same(&run_module(name, &module), &theirs);
}

#[test]
fn the_tests_of_bisect_pass() {
    the_tests_of_cpython_pass(
        "the_tests_of_bisect_pass",
        include_str!("../library/test_bisect.py"),
    );
}

#[test]
fn the_tests_of_builtin_pass() {
    the_tests_of_cpython_pass(
        "the_tests_of_builtin_pass",
        include_str!("../library/test_builtin.py"),
    );
}

#[test]
fn the_tests_of_colorsys_pass() {
    the_tests_of_cpython_pass(
        "the_tests_of_colorsys_pass",
        include_str!("../library/test_colorsys.py"),
    );
}

#[test]
fn the_tests_of_enumerate_pass() {
    the_tests_of_cpython_pass(
        "the_tests_of_enumerate_pass",
        include_str!("../library/test_enumerate.py"),
    );
}

#[test]
fn the_tests_of_graphlib_pass() {
    the_tests_of_cpython_pass(
        "the_tests_of_graphlib_pass",
        include_str!("../library/test_graphlib.py"),
    );
}

#[test]
fn the_tests_of_heapq_pass() {
    the_tests_of_cpython_pass(
        "the_tests_of_heapq_pass",
        include_str!("../library/test_heapq.py"),
    );
}

#[test]
fn the_tests_of_html_pass() {
    the_tests_of_cpython_pass(
        "the_tests_of_html_pass",
        include_str!("../library/test_html.py"),
    );
}

#[test]
fn the_tests_of_int_pass() {
    the_tests_of_cpython_pass(
        "the_tests_of_int_pass",
        include_str!("../library/test_int.py"),
    );
}

#[test]
fn the_tests_of_keyword_pass() {
    the_tests_of_cpython_pass(
        "the_tests_of_keyword_pass",
        include_str!("../library/test_keyword.py"),
    );
}

#[test]
fn the_tests_of_long_pass() {
    the_tests_of_cpython_pass(
        "the_tests_of_long_pass",
        include_str!("../library/test_long.py"),
    );
}

#[test]
fn the_tests_of_math_pass() {
    the_tests_of_cpython_pass(
        "the_tests_of_math_pass",
        include_str!("../library/test_math.py"),
    );
}

#[test]
fn the_tests_of_numeric_tower_pass() {
    the_tests_of_cpython_pass(
        "the_tests_of_numeric_tower_pass",
        include_str!("../library/test_numeric_tower.py"),
    );
}

#[test]
fn the_tests_of_pow_pass() {
    the_tests_of_cpython_pass(
        "the_tests_of_pow_pass",
        include_str!("../library/test_pow.py"),
    );
}

#[test]
fn the_tests_of_range_pass() {
    the_tests_of_cpython_pass(
        "the_tests_of_range_pass",
        include_str!("../library/test_range.py"),
    );
}

#[test]
fn the_tests_of_textwrap_pass() {
    the_tests_of_cpython_pass(
        "the_tests_of_textwrap_pass",
        include_str!("../library/test_textwrap.py"),
    );
}

#[test]
fn bisect_searches_and_inserts_as_cpython() {
    let theirs = runs_as_the_python_of_cpython(
        "bisect_searches_and_inserts_as_cpython",
        indoc! {"
            import bisect
            from bisect import bisect_left, bisect_right, insort_left, insort_right


            class GetOnly:
                def __getitem__(self, i: int) -> int:
                    return 10


            print(bisect_left(GetOnly(), 7, 0, 100), bisect_right(GetOnly(), 7, hi=5))


            class G:
                def __init__(self, val: int) -> None:
                    self.val = val

                def __gt__(self, other: 'G') -> bool:
                    return self.val > other.val


            gs = [G(i) for i in range(100)]
            print(bisect_left(gs, G(40)), bisect_right(gs, G(40)))
            insort_left(gs, G(3))
            print([g.val for g in gs][:6])
            for f in (insort_left, insort_right):
                f(gs, G(5))
            print(len(gs))

            data = [10, 20, 30, 40, 50]
            print(bisect.bisect(a=data, x=25, lo=1, hi=3))
            bisect.insort(a=data, x=25, lo=1, hi=3)
            bisect.insort_left(a=data, x=25, lo=1, hi=3)
            print(data, bisect.bisect == bisect.bisect_right)
            print(bisect.bisect_left([1, 2, 3], 5, 0, -1))
            target: list[int] = []
            for x in [3, -2, 5, -9, 1]:
                bisect.insort_left(target, x, key=abs)
            print(target)
            ds = [{'a': 1}, {'a': 3}]
            bisect.insort_right(ds, {'a': 2}, key=lambda d: d['a'])
            print(ds, bisect.bisect_left('abd', 'c'), bisect.bisect_left(range(0, 100, 7), 50), bisect.bisect((1, 2), 1.5))
            print(bisect.bisect_left([(1, 'a'), (2, 'b')], (2, 'a')))
        "},
    );
    assert_runs_to_the_end(&theirs);
}

/// The class of an `Enum` has a `__getitem__`, which takes a name, so it is
/// no sequence of `bisect`.
#[test]
fn bisect_goes_in_a_program_with_an_enum() {
    let theirs = runs_as_the_python_of_cpython(
        "bisect_goes_in_a_program_with_an_enum",
        indoc! {"
            from bisect import bisect_left
            from enum import Enum, IntEnum


            class Color(Enum):
                RED = 1


            class Size(IntEnum):
                SMALL = 1
                LARGE = 3


            print(bisect_left([1, 2, 3], 3), Color['RED'], Size['LARGE'])
        "},
    );
    assert_runs_to_the_end(&theirs);
}

/// `bisect` reads the length of a class that has none only when `hi` is
/// `None`, which the checker refuses.
#[test]
fn bisect_of_a_class_without_a_length() {
    let theirs = runs_as_the_python_of_cpython(
        "bisect_of_a_class_without_a_length",
        indoc! {"
            from bisect import bisect_left


            class GetOnly:
                def __getitem__(self, i: int) -> int:
                    return 10


            print(bisect_left(GetOnly(), 11, hi=3))
        "},
    );
    assert_runs_to_the_end(&theirs);
}

#[test]
fn an_error_in_bisect_has_the_frames_of_the_file() {
    for (name, call) in [
        ("lo", "bisect.bisect_left([1, 2], 1, -1)"),
        ("order", "bisect.insort(['a'], 3)"),
        ("index", "bisect.bisect([1], 3, hi=5)"),
    ] {
        let theirs = runs_as_the_python_of_cpython(
            &format!("an_error_in_bisect_has_the_frames_of_the_file_{name}"),
            &format!("import bisect\n\n{call}\n"),
        );
        assert_fails(&theirs);
    }
}

#[test]
fn colorsys_converts_as_cpython() {
    succeeds_as_cpython(
        "colorsys_converts_as_cpython",
        indoc! {"
            import colorsys
            from colorsys import hsv_to_rgb, rgb_to_hls as to_hls

            steps = [0.0, 0.1, 0.25, 0.5, 0.9, 1.0, -0.5, 1.5]
            for a in steps:
                for b in steps:
                    for c in steps:
                        print(colorsys.rgb_to_yiq(a, b, c), colorsys.yiq_to_rgb(a, b, c))
                        print(colorsys.hls_to_rgb(a, b, c), hsv_to_rgb(a, b, c))
                        try:
                            print(colorsys.rgb_to_hsv(a, b, c))
                            print(to_hls(a, b, c))
                        except ZeroDivisionError as e:
                            print(e)
            print(to_hls(1, 1, 1), colorsys.rgb_to_hsv(0, 0, 0))
            print(colorsys.ONE_THIRD, colorsys.TWO_THIRD, colorsys.__name__)
            print(hsv_to_rgb(float('nan'), 0.0, 1.0))
        "},
    );
}

#[test]
fn graphlib_sorts_as_cpython() {
    succeeds_as_cpython(
        "graphlib_sorts_as_cpython",
        indoc! {"
            import graphlib
            from graphlib import CycleError, TopologicalSorter


            class Pairs:
                def items(self) -> set[tuple[str, tuple[str, ...]]]:
                    return {('a', ('b', 'c'))}


            print(list(TopologicalSorter(Pairs()).static_order()))
            empty: dict[int, list[int]] = {}
            print(list(TopologicalSorter(empty).static_order()))
            print(list(TopologicalSorter({'x': 'abc', 'c': 'a'}).static_order()))
            print(list(TopologicalSorter[int]({1: (x for x in [5, 6])}).static_order()))
            graphs = [
                {1: {1}},
                {1: {2}, 2: {1}},
                {1: {2}, 2: {3}, 3: {1}},
                {1: {2}, 2: {3}, 3: {1}, 5: {4}, 4: {6}},
                {1: {2}, 2: {1}, 3: {4}, 4: {5}, 6: {7}, 7: {6}},
                {1: {2}, 2: {3}, 3: {2, 4}, 4: {5}},
            ]
            for graph in graphs:
                ts = TopologicalSorter(graph)
                try:
                    ts.prepare()
                except CycleError as e:
                    print(repr(e), e, isinstance(e, ValueError))
                print(ts.get_ready(), bool(ts))
            sorter: graphlib.TopologicalSorter[int] = graphlib.TopologicalSorter()
            sorter.add(1, 2)
            sorter.prepare()
            print(sorter.get_ready())
            sorter.done(2)
            try:
                sorter.done(2)
            except ValueError as e:
                print(e)
            try:
                sorter.add(4)
            except ValueError as e:
                print(e)
        "},
    );
}

/// Classes with an `items` that the compiler does not call through a
/// Protocol, as the one of the graph of `graphlib`.
const ITEMS: &str = indoc! {"
    from dataclasses import dataclass
    from enum import StrEnum
    from graphlib import TopologicalSorter
    from typing import Callable

    type Pairs = set[tuple[str, tuple[str, ...]]]


    class Shop:
        @classmethod
        def items(cls) -> Pairs:
            return {('a', ('b',))}


    @dataclass
    class Holder:
        items: Callable[[], Pairs]


    class Word(StrEnum):
        A = 'a'

        def items(self) -> Pairs:
            return {('a', ('b',))}


"};

#[test]
fn graphlib_goes_in_a_program_with_another_items() {
    succeeds_as_cpython(
        "graphlib_goes_in_a_program_with_another_items",
        &format!("{ITEMS}print(list(TopologicalSorter({{1: [2]}}).static_order()))\n"),
    );
}

#[test]
fn a_graph_with_another_items_stops_graphlib() {
    for (name, graph, class) in [
        ("classmethod", "Shop()", "Shop"),
        ("class", "Shop", "type"),
        ("field", "Holder(lambda: {('a', ('b',))})", "Holder"),
        ("str_enum", "Word.A", "Word"),
    ] {
        stops_with(
            &format!("a_graph_with_another_items_stops_graphlib_{name}"),
            &[("main.py", &format!("{ITEMS}TopologicalSorter({graph})\n"))],
            "",
            &format!(
                "the wasmgc backend does not support the method items on a value of the type {class}"
            ),
        );
    }
}

#[test]
fn an_error_in_graphlib_has_the_frames_of_the_file() {
    let theirs = same_as_cpython_files(
        "an_error_in_graphlib_has_the_frames_of_the_file",
        &[(
            "main.py",
            indoc! {"
                from graphlib import TopologicalSorter

                print(list(TopologicalSorter({1: [2], 2: [1]}).static_order()))
            "},
        )],
    );
    assert_fails(&theirs);
}

#[test]
fn html_and_its_entities_go_in_a_program() {
    succeeds_as_cpython(
        "html_unescapes_as_cpython",
        indoc! {r"
            import html
            import html as h
            from html import escape, unescape

            texts = [
                'a & b', '&lt;p&gt;', '&amp;amp;', '&#65;&#x42;&#X43', '&notit;', '&nada;', '&acE;',
                '&#0;&#x80;&#xD800;&#x110000;&#1;&#1073741823;&#1073741824;&#x7fffffffffffffffffff;', '&copy &eacute;&#233;', '',
            ]
            for t in texts:
                print(ascii(html.unescape(t)), ascii(h.unescape(t)), ascii(unescape(t)), escape(t))
        "},
    );
    succeeds_as_cpython(
        "html_escapes_as_cpython",
        indoc! {r#"
            import html
            import html.entities
            from html import entities
            from html.entities import codepoint2name, name2codepoint

            print(html.escape('<a href="x">\'&\'</a>'), html.escape(quote=False, s='"<'))
            print(html.__name__, html.entities.__name__, entities.__name__)
            print(name2codepoint['eacute'], codepoint2name[233], len(entities.html5))
            print(ascii(entities.entitydefs['eacute']), ascii(html.entities.html5['acE;']))
            print(len(name2codepoint), len(codepoint2name), len(entities.entitydefs))
            print(sum(name2codepoint.values()), ascii(''.join(entities.entitydefs.values())))
        "#},
    );
    // `html` imports the submodule.
    succeeds_as_cpython(
        "html_has_its_entities",
        "import html\n\nprint(html.entities.name2codepoint['lt'])\n",
    );
}

#[test]
fn a_package_beside_the_program_hides_html() {
    let theirs = same_as_cpython_files(
        "a_package_beside_the_program_hides_html",
        &[
            (
                "main.py",
                "import html\n\nprint(html.escape('<'), html.__name__)\n",
            ),
            (
                "html/__init__.py",
                "def escape(s: str) -> str:\n    return 'mine ' + s\n",
            ),
        ],
    );
    assert_runs_to_the_end(&theirs);
}

#[test]
fn heapq_sorts_and_merges_as_cpython() {
    let theirs = runs_as_the_python_of_cpython(
        "heapq_sorts_and_merges_as_cpython",
        indoc! {r#"
            import heapq
            from heapq import merge, nlargest, nsmallest
            from typing import Iterator


            class G:
                def __init__(self, val: int) -> None:
                    self.val = val

                def __gt__(self, other: 'G') -> bool:
                    return self.val > other.val


            class Count:
                def __init__(self, n: int) -> None:
                    self.i = 0
                    self.n = n

                def __iter__(self) -> 'Count':
                    return self

                def __next__(self) -> int:
                    if self.i >= self.n:
                        raise StopIteration
                    self.i += 1
                    return self.i


            class Sized:
                def __len__(self) -> int:
                    print('len')
                    return 3

                def __iter__(self) -> Iterator[int]:
                    return iter([3, 1, 2])


            def gen(n: int) -> Iterator[int]:
                for i in range(n):
                    yield i * i


            gs = [G(i) for i in [5, 2, 9]]
            heapq.heapify(gs)
            heapq.heappush(gs, G(1))
            print([g.val for g in gs], heapq.heappop(gs).val)
            print([g.val for g in nsmallest(2, gs)], [g.val for g in nlargest(2, gs)], [g.val for g in nsmallest(1, gs)])
            print(list(merge(gen(4), Count(4), [2, 3], range(3), (7,))))
            print(list(merge([1, 2.5], [1.5, True])))
            print(list(merge(['dog', 'horse'], ['cat', 'fish', 'kangaroo'], key=len)))
            print(list(merge('zca', 'yb', reverse=True)))
            print(list(merge([5, 3, 1], [4, 2], reverse=True, key=lambda x: x * 2)))
            print(list(merge([-1, 2, -3], [1, -2], key=abs)))
            e: list[int] = []
            print(list(merge(e, e)), list(merge(e)), list(merge([1])), list(merge(gen(3))), list(merge(Count(3))))
            print(list(merge({3: 'a', 5: 'b'}, {4: 1}.keys(), {1})))
            print(list(merge([(1, 'b'), (2, 'a')], [(1, 'a')])))
            print(list(merge([[1], [2]], [[1, 0]])))
            for n in [-1, 0, 1, 2, 3, 5]:
                print(nsmallest(n, Sized()), nlargest(n, Sized()), nsmallest(n, gen(4)), nlargest(n, gen(4), key=lambda x: -x))
                print(nsmallest(n, 'hello world'), nlargest(n, 'hello', key=ord), nsmallest(n, {2: 1, 1: 1}), nlargest(n, {4.5, 1}))
            print(nsmallest(2, [{'a': 3}, {'a': 1}, {'a': 2}], key=lambda d: d['a']))
            print(nsmallest(3, enumerate('cab'), key=lambda p: p[1]), nlargest(1, e), nsmallest(1, e, key=abs))
            h: list[tuple[int, str]] = []
            for i, w in enumerate(['z', 'y', 'x', 'w', 'a']):
                heapq.heappush(h, (i % 3, w))
            print(h, heapq.heapreplace(h, (9, 'q')), heapq.heappushpop(h, (0, 'k')), h)
            while h:
                print(heapq.heappop(h))

            ms = merge([1, 2], [3])
            print(next(ms))
            hf = [3.5, 1]
            heapq.heappush(hf, 2)
            print(hf, heapq.__name__, heapq.__all__)
            try:
                heapq.heappop(e)
            except IndexError as x:
                print(x)
            try:
                heapq.heapreplace(e, 1)
            except IndexError as x:
                print(x)
        "#},
    );
    assert_runs_to_the_end(&theirs);
}

#[test]
fn heapq_orders_the_objects_of_a_program() {
    let theirs = runs_as_the_python_of_cpython(
        "heapq_orders_the_objects_of_a_program",
        indoc! {r#"
            import heapq
            from dataclasses import dataclass, field
            from enum import Enum, IntEnum, StrEnum
            from typing import Callable, NamedTuple


            class Color(Enum):
                RED = 1


            class Size(IntEnum):
                SMALL = 1
                LARGE = 3


            class Name(StrEnum):
                B = 'b'
                A = 'a'


            @dataclass(order=True)
            class Task:
                priority: int
                name: str = field(compare=False)


            class P(NamedTuple):
                x: int
                y: str


            class Base:
                def __init__(self, k: int) -> None:
                    self.k = k

                def __lt__(self, other: 'Base') -> bool:
                    return self.k < other.k

                def __repr__(self) -> str:
                    return f'{type(self).__name__}({self.k})'


            class Derived(Base):
                def __lt__(self, other: Base) -> bool:
                    print('lt')
                    return self.k < other.k


            tasks: list[Task] = []
            for i, n in [(3, 'c'), (1, 'a'), (2, 'b'), (1, 'z')]:
                heapq.heappush(tasks, Task(i, n))
            while tasks:
                print(heapq.heappop(tasks))
            print(heapq.nsmallest(2, Size), heapq.nlargest(1, Name), heapq.nsmallest(1, [Color.RED], key=lambda c: c.value))
            print(heapq.nlargest(2, [P(1, 'a'), P(2, 'c'), P(2, 'b')]), list(heapq.merge([P(1, 'a')], [P(0, 'b')])))
            bs: list[Base] = [Base(4), Derived(2), Base(3), Derived(1)]
            heapq.heapify(bs)
            print(bs, heapq.heappushpop(bs, Derived(0)), heapq.heapreplace(bs, Base(9)))
            print(list(heapq.merge([Base(1), Derived(5)], [Derived(2)], [Base(2)])))
            print(heapq.nsmallest(2, bs, key=lambda b: -b.k), heapq.nsmallest(2, bs))


            def dijkstra(graph: dict[str, list[tuple[str, float]]], start: str) -> dict[str, float]:
                dist: dict[str, float] = {}
                heap = [(0.0, start)]
                while heap:
                    d, u = heapq.heappop(heap)
                    if u in dist:
                        continue
                    dist[u] = d
                    for v, w in graph[u]:
                        if v not in dist:
                            heapq.heappush(heap, (d + w, v))
                return dist


            print(dijkstra({'a': [('b', 1.5), ('c', 4)], 'b': [('c', 2), ('d', 7)], 'c': [('d', 1)], 'd': []}, 'a'))
            push: Callable[[list[int], int], None] = heapq.heappush
            xs = [1]
            push(xs, 0)
            f = heapq.heappop
            print(xs, f(xs), f is heapq.heappop, f == push)
            print(max(heapq.merge([1, 2], [3])), sum(heapq.merge([1], [2])), sorted(heapq.merge([2], [1]), reverse=True))
            for t in heapq.merge([(1, None), (3, None)], [(2, None)]):
                print(t)
        "#},
    );
    assert_runs_to_the_end(&theirs);
}

/// The `key` of the overloads of typeshed may give a value whose class has
/// `__gt__` alone.
#[test]
fn a_key_of_heapq_gives_a_value_with_gt_alone() {
    let theirs = runs_as_the_python_of_cpython(
        "a_key_of_heapq_gives_a_value_with_gt_alone",
        indoc! {"
            import heapq


            class G:
                def __init__(self, val: int) -> None:
                    self.val = val

                def __gt__(self, other: 'G') -> bool:
                    return self.val > other.val


            xs = [5, 2, 9]
            print(heapq.nsmallest(2, xs, key=lambda x: G(x)), heapq.nlargest(2, xs, key=lambda x: G(-x)))
            print(heapq.nsmallest(9, xs, key=lambda x: G(x)), heapq.nlargest(1, xs, key=lambda x: G(x)))
            print(list(heapq.merge([1, 4], [2, 3], key=lambda x: G(x))))
        "},
    );
    assert_runs_to_the_end(&theirs);
}

/// `merge` has a `yield from` over any iterator, and only one with a `close`
/// stops the program there.
#[test]
fn heapq_goes_in_a_program_with_an_iterator_with_a_close() {
    let theirs = runs_as_the_python_of_cpython(
        "heapq_goes_in_a_program_with_an_iterator_with_a_close",
        indoc! {"
            import heapq


            class File:
                def __init__(self) -> None:
                    self.i = 0

                def close(self) -> None:
                    print('close')

                def __iter__(self) -> 'File':
                    return self

                def __next__(self) -> int:
                    self.i += 1
                    if self.i > 3:
                        raise StopIteration
                    return self.i


            h = [3, 1]
            heapq.heapify(h)
            print(h)
            it = heapq.merge([1, 5], File())
            for i in range(4):
                print(next(it))
        "},
    );
    assert_runs_to_the_end(&theirs);
}

#[test]
fn an_error_in_heapq_has_the_frames_of_the_file() {
    for (name, call) in [
        ("empty", "heapq.heappop(xs[:0])"),
        ("order", "heapq.nsmallest(2, [1, 'a', 2])"),
        ("merge", "list(heapq.merge([1], ['a']))"),
        ("key", "list(heapq.merge(xs, [1], key=lambda x: 1 // x))"),
        ("generator", "heapq.nlargest(2, (1 // x for x in xs))"),
        ("next", "list(heapq.merge([1, 2, 3], (1 // x for x in xs)))"),
        ("rest", "list(heapq.merge([1], (2 // x for x in xs)))"),
    ] {
        let theirs = runs_as_the_python_of_cpython(
            &format!("an_error_in_heapq_has_the_frames_of_the_file_{name}"),
            &format!("import heapq\n\nxs = [1, 0, 2]\nprint({call})\n"),
        );
        assert_fails(&theirs);
    }
}

#[test]
fn keyword_tells_the_keywords_as_cpython() {
    succeeds_as_cpython(
        "keyword_tells_the_keywords_as_cpython",
        indoc! {"
            import keyword
            from keyword import iskeyword, kwlist
            from typing import Callable

            for word in ['if', 'match', 'print', '', 'None', 'none', 'type', '_']:
                print(word, iskeyword(word), keyword.issoftkeyword(word))
            print(kwlist, keyword.softkwlist, keyword.__name__)
            print(len(kwlist), kwlist[3], all(map(iskeyword, kwlist)))
            f: Callable[[str], bool] = keyword.iskeyword
            print(f('def'), f == iskeyword, f is keyword.iskeyword)
            print(f == keyword.issoftkeyword)
            print(sorted(filter(keyword.issoftkeyword, 'a case of _ type'.split())))
        "},
    );
}

/// The value has the type of the method that gives it, which takes any
/// object, and not the one of the function of typeshed.
#[test]
fn iskeyword_takes_any_object() {
    succeeds_as_cpython(
        "iskeyword_takes_any_object",
        "import keyword\n\nprint(keyword.iskeyword(5), keyword.iskeyword({1}))\n",
    );
    fails_as_cpython(
        "iskeyword_of_a_list",
        "import keyword\n\nprint(keyword.iskeyword([1]))\n",
    );
}

#[test]
fn textwrap_wraps_as_cpython() {
    succeeds_as_cpython(
        "textwrap_wraps_as_cpython",
        indoc! {"
            import textwrap
            from textwrap import TextWrapper, dedent, indent, shorten

            texts = [
                '',
                '   ',
                'Hello there, how are you this fine day?  I\\'m glad to hear it!',
                'This is a paragraph that already has\\nline breaks.  But some of its lines are much longer than the others,\\nso it needs to be wrapped.\\nSome lines are \\ttabbed too.\\nWhat a mess!\\n',
                'this-is-a-useful-feature-for-reformatting-posts-from-tim-d\\'ooh -- em-dash---and more--x',
                'Did you say \"supercalifragilisticexpialidocious?\"\\nHow *do* you spell that odd word, anyways?\\n',
                'Très   longue phrase\\u00a0avec des espaces. Fin.  Oui! \"Non.\" Voilà',
            ]
            for t in texts:
                for w in [1, 7, 20, 45]:
                    for a in [True, False]:
                        for b in [True, False]:
                            print(textwrap.wrap(t, w, break_long_words=a, break_on_hyphens=b, drop_whitespace=a))
                            print(textwrap.wrap(t, w, fix_sentence_endings=a, replace_whitespace=b, expand_tabs=a, tabsize=4))
                    if w > 6:
                        for m in [1, 2, 3]:
                            print(repr(textwrap.fill(t, w, max_lines=m, initial_indent='>', subsequent_indent=' ')))
                            print(textwrap.wrap(t, w, max_lines=m, placeholder='...'))
                        print(repr(shorten(t, w)), repr(shorten(t, width=w, placeholder='')))

            wr = TextWrapper(width=30)
            print(wr.width, wr.max_lines, wr.placeholder, TextWrapper.unicode_whitespace_trans)
            wr.initial_indent = '* '
            print(wr.wrap(texts[2]), wr.fill(texts[3]))


            class W(TextWrapper):
                def _split(self, text: str) -> list[str]:
                    return [c for c in text.partition(' ') if c]


            print(W(10).wrap('abc def ghi'), W(width=3).fill('a b c d e'))
            for d in ['  a\\n  b', '  a\\n\\tb', '\\ta\\n\\t  b\\n', 'a\\n b', '   \\n  x\\n \\n', '  a\\n    b\\n   c', '', '\\n', '    Foo\\n      Bar\\n\\n   Baz\\n']:
                print(repr(dedent(d)), repr(indent(d, '> ')), repr(indent(d, '-', lambda line: True)))
            print(textwrap.indent('a\\r\\nb\\n\\n', '  ', predicate=lambda s: s.isspace()))
            for f in [lambda: textwrap.wrap('a b', 0), lambda: textwrap.wrap('a b', 3, max_lines=1)]:
                try:
                    print(f())
                except ValueError as e:
                    print(e)
            f2 = textwrap.dedent
            print(f2('  a'), list(map(dedent, [' a', '  b'])))
        "},
    );
}

#[test]
fn a_traceback_has_the_lines_of_the_file_of_cpython() {
    for (name, module, call) in [
        ("nan", "colorsys", "hsv_to_rgb(float('nan'), 1.0, 1.0)"),
        ("zero", "colorsys", "rgb_to_hsv(-1.0, -2.0, 0.0)"),
        ("width", "textwrap", "fill('abc', width=-1)"),
    ] {
        fails_as_cpython(
            &format!("a_traceback_has_the_lines_of_the_file_of_cpython_{name}"),
            &format!("import {module}\n\nprint({module}.{call})\n"),
        );
    }
}

#[test]
fn a_module_of_the_program_hides_the_one_of_the_library() {
    same_as_cpython_files(
        "a_module_of_the_program_hides_the_one_of_the_library",
        &[
            (
                "main.py",
                "import colorsys\nimport m\nprint(colorsys.f(), m.f(), colorsys.hue)\n",
            ),
            ("m.py", "from colorsys import f\n"),
            (
                "colorsys.py",
                "hue = 1\n\n\ndef f() -> int:\n    return hue\n",
            ),
        ],
    );
}

#[test]
fn a_module_of_the_program_gives_a_name_of_the_library() {
    same_as_cpython_files(
        "a_module_of_the_program_gives_a_name_of_the_library",
        &[
            (
                "main.py",
                indoc! {"
                    import m
                    from m import to_hsv
                    print(m.colorsys.ONE_SIXTH, to_hsv(0.1, 0.2, 0.3))
                    f = m.to_hsv
                    print(f(0.3, 0.2, 0.1), f is m.colorsys.rgb_to_hsv)
                "},
            ),
            (
                "m.py",
                "import colorsys\nfrom colorsys import rgb_to_hsv as to_hsv\n",
            ),
        ],
    );
}
