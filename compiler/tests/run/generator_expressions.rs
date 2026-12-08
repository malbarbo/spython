//! The generator expressions as values.

use indoc::indoc;

use super::{run, same_as_cpython};

#[test]
fn a_generator_expression_gives_its_items() {
    same_as_cpython(
        "a_generator_expression_gives_its_items",
        indoc! {"
            from typing import Generator, Iterable, Iterator
            xs = [1, 2, 3]
            g = (x * 2 for x in xs)
            print(next(g), list(g), list(g), next(g, None))
            xs.append(4)
            def total(it: Iterable[int]) -> int:
                s = 0
                for x in it:
                    s += x
                return s
            def f(n: int) -> Iterator[int]:
                return (x + n for x in range(n) if x % 2 == 0 if x > 0)
            def h(g: Generator[int, None, None]) -> int:
                return next(g)
            print(total(x for x in xs), total((x for x in xs)), list(f(7)), h(x for x in xs))
            for a in (x + 1 for x in xs):
                print(a)
            print([*f(5)], list(enumerate(c for c in 'ab')), dict(zip((c for c in 'ab'), (x for x in xs))))
            print([y for y in (x for x in xs)], sum(y for y in (x for x in xs)))
            print(list(map(lambda x: x + 1, (x for x in xs))), list(filter(None, (x - 1 for x in xs))))
            g1: Iterator[int] | None = (x for x in xs)
            if g1 is not None:
                print(next(g1))
            gs: list[Iterator[int]] = [(x * i for x in xs) for i in range(3)]
            print([list(g) for g in gs])
            ys = [0]
            ys += (x for x in xs)
            ys.extend(x for x in ys[:2])
            print(ys)
            print(list((k, v) for k, v in {1: 'a', 2: 'b'}.items()))
            p = (p for p in {1: 'a'}.items())
            print(list(p))
            d = ((k, v) for k, v in {1: 'a'}.items())
            print(list(d))
            e = (a + b + c for (a, b), c in [((1, 2), 3), ((4, 5), 6)])
            print(list(e))
            q = (x + y for x in [1, 2] for y in [10, 20] if x + y != 12)
            print(list(q))
            s = (x for x in {3, 1, 2})
            print(sorted(s))
            t = (x for x in (1, 'a', None))
            print(list(t))
            fl = (x / 2 for x in (1, 2))
            print(list(fl))
        "},
    );
}

#[test]
fn a_generator_expression_goes_over_each_iterable() {
    same_as_cpython(
        "a_generator_expression_goes_over_each_iterable",
        indoc! {"
            from enum import Flag, Enum
            from typing import Iterator, NamedTuple, Iterable
            class Cor(Enum):
                A = 1
                B = 2
            class F(Flag):
                A = 1
                B = 2
            class P(NamedTuple):
                x: int
                y: str
            def f(it: Iterable[object]) -> None:
                print(list(it))
            f(c.name for c in Cor)
            f(c.name for c in F.A | F.B)
            f(x for x in P(1, 'a'))
            f(a.x for a in [P(1, 'a')])
            f(a for a in [P(1, 'a')])
            f(None for a in [1, 2])
            f(x for x, _ in [P(1, 'a')])
            f((x, [x]) for x in 'ab')
            f({x: 1} for x in 'ab')
            f(x for x in {1, 2, 3})
            f(x for x in b) if len(b := [1]) else None
            def u(x: list[int] | str | set[int]) -> None:
                f(y for y in x)
            u([1])
            u('ab')
            u({1})
            def z(d: dict[str, int], g: Iterator[float]) -> None:
                f(k for k in d.keys())
                f(v for v in d.values())
                f(i for i, (k, v) in enumerate(d.items()))
                f(x for x in reversed([1, 2]))
                f(x + 0.5 for x in g)
            z({'a': 1}, (x for x in [1, 2]))
            def w(*args: int) -> None:
                for a in args:
                    f(a + x for x in [1, 2])
                f(x for x in args)
            w(1, 2)
            r: Iterator[float] = (x for x in [1, 2])
            print(next(r))
            def fib(n: int) -> Iterator[int]:
                return (a + b for a in (fib(n - 1) if n > 0 else (x for x in [1])) for b in [1, 2])
            print(list(fib(3)))
        "},
    );
}

#[test]
fn the_repr_of_a_generator_expression_has_its_qualname() {
    same_as_cpython(
        "the_repr_of_a_generator_expression_has_its_qualname",
        indoc! {"
            def show(x: object) -> None:
                print(repr(x).split(' at ')[0])
            class C:
                def m(self) -> None:
                    show(x for x in [1])
            from typing import Iterator
            def f(a: object = (x for x in [1])) -> None:
                show(a)
                show(x for x in [1])
                h = lambda: (x for x in [1])
                show(h())
                for g in ((y for y in [1]) for x in [1]):
                    show(g)
                gs: list[Iterator[int]] = [(y for y in [1]) for x in [1]]
                show(gs[0])
                show(g for g in (z for z in [1]))
            f()
            C().m()
            show((lambda: (x for x in [1]))())
        "},
    );
}

#[test]
fn a_generator_expression_reads_a_variable_when_it_runs() {
    same_as_cpython(
        "a_generator_expression_reads_a_variable_when_it_runs",
        indoc! {"
            from typing import Iterator
            def f() -> None:
                n = 1
                g = (x + n for x in [1, 2])
                n = 10
                print(next(g))
                n = 100
                print(next(g))
            f()
            m = 1
            g = (x + m for x in [1, 2, 3])
            m = 10
            print(next(g))
            m = 100
            print(next(g))
            del m
            try:
                print(next(g))
            except NameError as e:
                print(repr(e))
        "},
    );
}

#[test]
fn a_dict_changes_after_a_generator_expression_over_it() {
    same_as_cpython(
        "a_dict_changes_after_a_generator_expression_over_it",
        indoc! {"
            d = {1: 2}
            g = (k for k in d)
            d[3] = 4
            print(next(g))
        "},
    );
}

#[test]
fn the_first_iterable_runs_before_the_generator() {
    same_as_cpython(
        "the_first_iterable_runs_before_the_generator",
        indoc! {"
            def f() -> list[int]:
                print('f')
                return [1]
            g = (x for x in f())
            print('after')
            print(next(g))
        "},
    );
}

#[test]
fn the_first_iter_raises_in_the_code_around() {
    same_as_cpython(
        "the_first_iter_raises_in_the_code_around",
        indoc! {"
            class C:
                def __iter__(self) -> 'C':
                    raise ValueError('x')
                def __next__(self) -> int:
                    return 1
            def h() -> None:
                g = (x for x in C())
                print(g)
            h()
        "},
    );
}

#[test]
fn a_generator_expression_calls_iter_again_when_it_starts() {
    same_as_cpython(
        "a_generator_expression_calls_iter_again_when_it_starts",
        indoc! {"
            from typing import Iterable, Iterator, Protocol
            class It:
                k: int
                def __init__(self) -> None:
                    self.k = 0
                def __iter__(self) -> 'It':
                    self.k += 1
                    print('iter', self.k)
                    return self
                def __next__(self) -> int:
                    if self.k > 4:
                        raise StopIteration
                    self.k += 1
                    return self.k
            class N:
                def __next__(self) -> int:
                    raise StopIteration
            class B:
                def __iter__(self) -> N:
                    return N()
            class P(Protocol):
                def __iter__(self) -> Iterator[int]: ...
            def f(a: Iterable[int], b: P, c: It | list[int]) -> None:
                gs: list[Iterator[int]] = [(x for x in a), (x for x in b), (x for x in c)]
                for g in gs:
                    print('made')
                    print(list(g))
            g = (x for x in It())
            print('made')
            print(list(g))
            f(It(), It(), It())
            f([1], It(), [2])
            g = (x for x in B())
            print('made')
            def h() -> None:
                print(next(g))
            h()
        "},
    );
}

#[test]
fn a_stored_generator_expression_lets_out_a_stop_iteration() {
    same_as_cpython(
        "a_stored_generator_expression_lets_out_a_stop_iteration",
        indoc! {"
            from typing import Iterator
            def f(it: Iterator[int]) -> None:
                g = (next(it) + x for x in [1, 2])
                print(next(g))
                print(next(g))
            f(iter([1]))
        "},
    );
}

#[test]
fn an_error_in_a_stored_generator_expression_has_its_frame() {
    same_as_cpython(
        "an_error_in_a_stored_generator_expression_has_its_frame",
        indoc! {"
            def f(xs: list[int]) -> None:
                g = (1 // x
                     for x in xs)
                print(next(g))
                for y in g:
                    print(y)
            f([1, 0])
        "},
    );
}

#[test]
fn a_range_raises_before_the_generator() {
    same_as_cpython(
        "a_range_raises_before_the_generator",
        indoc! {"
            def f(n: int) -> None:
                g = (x for x in range(1, 2, n))
                print(next(g))
            f(1)
            f(0)
        "},
    );
}

#[test]
fn a_generator_expression_counts_in_the_depth_of_the_recursion() {
    same_as_cpython(
        "a_generator_expression_counts_in_the_depth_of_the_recursion",
        indoc! {"
            from typing import Iterator
            def f(n: int) -> Iterator[int]:
                if n == 0:
                    return (x for x in [1])
                return f(n - 1)
            print(next(f(900)))
            def k(n: int) -> int:
                try:
                    return k(n + 1)
                except RecursionError:
                    return n
            print(k(0))
            def d(n: int) -> Iterator[int]:
                g = (x for x in [1])
                return d(n + 1)
            d(0)
        "},
    );
}

#[test]
fn a_generator_expression_as_an_argument_marks_the_call() {
    same_as_cpython(
        "a_generator_expression_as_an_argument_marks_the_call",
        indoc! {"
            from typing import Iterator
            def t(it: Iterator[int]) -> int:
                return next(it)
            def d(n: int) -> int:
                print(end='') if n else None
                return t(x + d(n + 1) for x in [1])
            d(0)
        "},
    );
}

#[test]
fn a_yield_from_goes_over_a_generator_expression() {
    same_as_cpython(
        "a_yield_from_goes_over_a_generator_expression",
        indoc! {"
            from typing import Iterator
            def f(xs: list[int]) -> Iterator[int]:
                yield from (x + 1 for x in xs)
                a: int | None = yield from (x for x in xs)
                print(a)
                yield from ((yield_ for yield_ in xs))
            print(list(f([1, 2])))
        "},
    );
}

#[test]
fn a_function_captures_the_names_of_a_generator_expression() {
    same_as_cpython(
        "a_function_captures_the_names_of_a_generator_expression",
        indoc! {"
            from typing import Callable, Iterator
            def f(n: int) -> list[Callable[[], int]]:
                return list(g for g in ((lambda: x + n) for x in range(3)))
            print([h() for h in f(5)])
            def k(n: int) -> None:
                g = (sum(x * y + n for y in range(x)) for x in range(4))
                n = 1
                print(list(g))
                g2 = ((x + y for y in [1, 2]) for x in [10, 20])
                a = next(g2)
                print(next(a))
                b = next(g2)
                print(next(a), list(b))
            k(3)
            gg: list[Iterator[int]] = [(x + y for y in [1, 2]) for x in [10, 20]]
            print([list(g) for g in gg])
        "},
    );
}

#[test]
fn a_generator_expression_reads_an_attribute_of_self() {
    same_as_cpython(
        "a_generator_expression_reads_an_attribute_of_self",
        indoc! {"
            class P:
                x: int | None
                def __init__(self) -> None:
                    self.x = 1
                def m(self) -> None:
                    if self.x is not None:
                        g = (self.x + y for y in [1, 2])
                        print(list(g))
            P().m()
        "},
    );
}

#[test]
fn a_consumer_takes_a_stored_generator_expression() {
    same_as_cpython(
        "a_consumer_takes_a_stored_generator_expression",
        indoc! {"
            import math
            g = (x for x in [3, 1, 2])
            print(sorted(g))
            xs = [1.5, 2.5]
            print(math.fsum(x for x in xs), math.prod((x for x in xs)), max(x for x in xs), any(x > 2 for x in xs), ','.join(str(x) for x in xs))
            a = (x for x in xs)
            b = (str(x) for x in xs)
            print(sum(a), ' '.join(b), len(list(a)), set(x for x in xs), tuple(x for x in xs))
        "},
    );
}

#[test]
fn a_generator_expression_has_an_identity() {
    same_as_cpython(
        "a_generator_expression_has_an_identity",
        indoc! {"
            g = (x for x in [0])
            h = g
            print(g is h, g == h, g != h)
        "},
    );
}

#[test]
fn a_generator_expression_goes_in_a_field_and_in_a_container() {
    same_as_cpython(
        "a_generator_expression_goes_in_a_field_and_in_a_container",
        indoc! {"
            from dataclasses import dataclass
            from typing import Iterator
            @dataclass
            class S:
                it: Iterator[int]
            s = S(x for x in [1, 2])
            d: dict[str, Iterator[int]] = {'a': (x for x in [1])}
            t = ((x for x in [5]), 2)
            print(next(s.it), next(d['a']), next(t[0]))
            def w(a: Iterator[int] = (i for i in [7, 8])) -> int:
                return next(a)
            print(w(), w())
        "},
    );
}

#[test]
fn a_generator_expression_gives_functions() {
    same_as_cpython(
        "a_generator_expression_gives_functions",
        indoc! {"
            from typing import Callable
            fs: list[Callable[[], int]] = [lambda: 1, lambda: 2]
            g = (f() for f in fs)
            print(next(g), next(g))
            fs2 = (f for f in fs)
            print(next(fs2)())
        "},
    );
}

#[test]
fn a_generator_expression_reads_classes_and_functions() {
    same_as_cpython(
        "a_generator_expression_reads_classes_and_functions",
        indoc! {"
            class A:
                v: int = 3
            g = (A.v + x for x in [1, 2])
            h = (A() for _ in [1])
            print(next(g), next(h).v)
            def k() -> int:
                return 1
            q = (k() + x for x in [1, 2])
            print(next(q))
            def k() -> int:
                return 10
            print(next(q))
        "},
    );
}

#[test]
fn a_generator_expression_in_a_try_of_a_generator() {
    same_as_cpython(
        "a_generator_expression_in_a_try_of_a_generator",
        indoc! {"
            from typing import Iterator
            def f(xs: list[int]) -> Iterator[int]:
                try:
                    g = (10 // x for x in xs)
                    for y in g:
                        yield y
                except ZeroDivisionError as e:
                    print(repr(e))
                g2 = (x for x in xs)
                yield next(g2)
                yield next(g2)
            print(list(f([1, 0])))
            try:
                h = (x for x in [1, 2])
                print(next(h))
            finally:
                print('fim')
        "},
    );
}

/// The checker gives a name the type that it has where the expression is.
#[test]
fn a_generator_expression_stops_when_a_name_changes_its_type() {
    for (i, (source, stdout, what)) in [
        (
            indoc! {"
                x: int | str = 1
                g = (x + y for y in [1, 2])
                print(next(g))
                x = 'a'
                print(next(g))
            "},
            "2\n",
            "the global",
        ),
        (
            indoc! {"
                def f(v: int | None) -> None:
                    if v is not None:
                        g = (v + y for y in [1, 2])
                        print(next(g))
                        v = None
                        print(next(g))
                f(3)
            "},
            "4\n",
            "the variable",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let name = format!("a_generator_expression_stops_when_a_name_changes_its_type_{i}");
        let output = run(&name, source);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(String::from_utf8_lossy(&output.stdout), stdout, "stdout");
        let message = format!("\nspython: {what} changed after the test that narrowed its type\n");
        assert!(stderr.ends_with(&message), "{stderr}");
        assert_eq!(output.status.code(), Some(1), "exit code");
    }
}

/// Only the first iterable reads the names of the class.
#[test]
fn a_generator_expression_runs_in_the_body_of_a_class() {
    same_as_cpython(
        "a_generator_expression_runs_in_the_body_of_a_class",
        indoc! {"
            x = 'module'

            class C:
                x: str = 'class'
                names: list[str] = ['a', 'b']
                d: dict[str, str] = {'z': 'y'}
                d.update((n, x) for n in names)
                t: tuple[str, ...] = tuple(n + m for n in names for m in (x, 'k') if m != 'k')

            print(C.d, C.t)
        "},
    );
    same_as_cpython(
        "a_generator_expression_runs_in_the_body_of_a_class_2",
        indoc! {"
            k = 10

            class C:
                k: int = 1
                a: list[list[int]] = [list(i + j + k for j in range(i)) for i in range(k + 2)]
                b: list[int] = list(sum(i * k for j in range(i)) for i in (k, k + 1))
                for i in range(2):
                    a.append(list(k for _ in range(i)))
                c: list[int] = [x for x in (y + k for y in (k, 2))]

            print(C.a, C.b, C.c)
        "},
    );
    same_as_cpython(
        "a_generator_expression_runs_in_the_body_of_a_class_3",
        indoc! {"
            class C:
                xs: list[int] = [3, 1, 2]
                ys: list[int] = sorted((lambda: x + 1)() for x in xs)
                zs: dict[int, list[int]] = dict((x, [x + y for y in range(x)]) for x in xs)

                def f(self, a: int = sum(x for x in xs)) -> int:
                    return a + sum(x for x in self.xs)

            print(C.ys, C.zs, C().f())
        "},
    );
    same_as_cpython(
        "a_generator_expression_runs_in_the_body_of_a_class_4",
        indoc! {"
            from dataclasses import dataclass
            from typing import NamedTuple

            @dataclass
            class D:
                a: int = sum(i for i in range(4))
                b: tuple[int, ...] = tuple(i for i in range(4))

            class N(NamedTuple):
                a: int = max(i for i in range(4))

            print(D(), N())
        "},
    );
    same_as_cpython(
        "a_generator_expression_runs_in_the_body_of_a_class_5",
        indoc! {"
            len = 3

            class C:
                max = 5
                ys: list[int] = list(max(y, 2) for y in [1, 4])

            print(C.ys)
        "},
    );
    same_as_cpython(
        "a_generator_expression_runs_in_the_body_of_a_class_6",
        indoc! {"
            import math

            class C:
                math = 2
                ys: list[float] = list(math.floor(x) for x in (1.5, 2.5))

            print(C.ys)
        "},
    );
    same_as_cpython(
        "a_generator_expression_runs_in_the_body_of_a_class_7",
        indoc! {"
            from typing import Iterator

            class C:
                n = 3
                g: Iterator[int] = (i * i for i in range(n))

            print(next(C.g), list(C().g), list(C.g))
            print(str(C.g)[:33])
        "},
    );
    same_as_cpython(
        "a_generator_expression_runs_in_the_body_of_a_class_8",
        indoc! {"
            def f() -> int | str:
                return 2

            def g() -> list[int] | None:
                return [1, 2]

            class C:
                v: int | str = f()
                w: list[int] | None = g()
                ys: list[int] = []
                if isinstance(v, int) and w is not None:
                    ys.extend(x for x in range(v))
                    ys.extend(x for x in w)

            print(C.ys)
        "},
    );
    same_as_cpython(
        "a_generator_expression_runs_in_the_body_of_a_class_9",
        indoc! {"
            class D:
                y = 5

            class C:
                self: int = 3
                ys: list[int] = list(self.y + y for self in [D()] for y in [1])

            print(C.ys)
        "},
    );
    same_as_cpython(
        "a_generator_expression_runs_in_the_body_of_a_class_10",
        indoc! {"
            class B:
                MAPPINGS: dict[str, int] = {}

            class C(B):
                words: set[str] = {'b'}
                more: tuple[tuple[str, int], ...] = (('c', 1), ('d', 2))
                MAPPINGS: dict[str, int] = {'a': 0}
                MAPPINGS.update((w, 9) for w in words)
                MAPPINGS.update((w, n + len(w)) for w, n in more if w != 'd')
                tokens: dict[str, list[tuple[str, str]]] = {
                    'root': [('|'.join(w for w, _ in more), 'x')],
                }

            print(C.MAPPINGS, B.MAPPINGS, C.tokens)
        "},
    );
    same_as_cpython(
        "a_generator_expression_runs_in_the_body_of_a_class_11",
        indoc! {"
            def f() -> int:
                return 2

            class C:
                xs = 'ab'

                @staticmethod
                def f() -> int:
                    return 1

                ys: list[int] = list(f() for _ in xs)
                zs: list[int] = [g() for g in (x for x in [f])]

            print(C.ys, C.zs)
        "},
    );
}

/// The frame of the generator suggests no name of the class.
#[test]
fn a_generator_expression_in_the_body_of_a_class_raises() {
    same_as_cpython(
        "a_generator_expression_in_the_body_of_a_class_raises",
        indoc! {"
            def g() -> int:
                raise ValueError('x')

            class C:
                xs: list[int] = [3, 1, 2]
                ys: set[int] = set(
                    g() + x
                    for x in xs
                )
        "},
    );
    same_as_cpython(
        "a_generator_expression_in_the_body_of_a_class_raises_2",
        indoc! {"
            class It:
                def __iter__(self) -> 'It':
                    print('iter')
                    return self

                def __next__(self) -> int:
                    raise ValueError

            class C:
                ys: list[int] = list(x for x in It())
        "},
    );
    same_as_cpython(
        "a_generator_expression_in_the_body_of_a_class_raises_3",
        indoc! {"
            class C:
                \"\"\"
                >>> list(x for x in [1])
                [1]
                \"\"\"
                ys: list[int] = list(next(iter([0][:x])) for x in [1, 0])
        "},
    );
    same_as_cpython(
        "a_generator_expression_in_the_body_of_a_class_raises_4",
        indoc! {"
            valu = 1

            def f() -> None:
                global valu
                del valu

            f()

            class C:
                value = 3
                g: list[int] = list(valu + i for i in range(2))
        "},
    );
    same_as_cpython(
        "a_generator_expression_in_the_body_of_a_class_raises_5",
        indoc! {"
            from typing import Iterator

            valu = 1

            def f() -> None:
                global valu
                del valu

            class C:
                vale = 3
                g: Iterator[int] = (valu + i for value in [1] for i in [value])

            f()
            print(next(C.g))
        "},
    );
}
