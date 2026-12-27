//! Comprehensions, which run as a loop in line, and the consumers of a list
//! or of a generator expression.

use indoc::indoc;

use super::{same_as_cpython, stops_at_the_int_limit, succeeds_as_cpython, unsupported};

#[test]
fn a_list_comprehension_makes_a_list() {
    same_as_cpython(
        "a_list_comprehension_makes_a_list",
        indoc! {"
            xs = [1, 2, 3]
            x = 'fora'
            ys = [x * 2 for x in xs if x > 1]
            print(ys, x)
            print([[i * j for j in range(i)] for i in range(4)])
            print([c for c in 'abc'], [a + b for a in 'xy' for b in 'zw' if a != 'y'])
            print([c for c in 'abcdef' if c != 'b' if c != 'e'])
            d = {'a': 1, 'b': 2}
            print([k for k in d], [v for v in d.values()], [k + str(v) for k, v in d.items()])
            print([s for s in {3}])

            def metade(n: int) -> list[float]:
                k = 0.5
                return [float(i) * k for i in range(n)]

            print(metade(3), [x for x in [x for x in xs]], [n for n in range(3) if n < 0])
            zs: list[int | None] = [1, None, 3]
            print([z + 1 for z in zs if z is not None])
            print([True for _ in range(2)], [int(b) + 1 for b in [True, False]])
        "},
    );
}

#[test]
fn the_first_iterable_of_a_comprehension_reads_the_names_around_it() {
    same_as_cpython(
        "the_first_iterable_of_a_comprehension_reads_the_names_around_it",
        indoc! {"
            x = [1, 2]
            print([x * 10 for x in x])
            print([y for x in [[3, 4], [5]] for y in x], x)
        "},
    );
}

#[test]
fn a_comprehension_calls_its_variable_that_holds_a_function() {
    same_as_cpython(
        "a_comprehension_calls_its_variable_that_holds_a_function",
        indoc! {"
            from typing import Callable

            def f(x: int) -> int:
                return x + 100

            def dobro(x: int) -> int:
                return 2 * x

            fs = [dobro]
            print([f(3) for f in fs])

            def aplica(gs: list[Callable[[int], int]]) -> list[int]:
                return [h(3) for h in gs]

            print(aplica([dobro, f]))
        "},
    );
}

#[test]
fn a_comprehension_inside_a_lambda_captures_the_names_it_reads() {
    same_as_cpython(
        "a_comprehension_inside_a_lambda_captures_the_names_it_reads",
        indoc! {"
            from typing import Callable

            def soma_a(k: int) -> Callable[[list[int]], list[int]]:
                return lambda xs: [x + k for x in xs]

            def pares(n: int) -> list[int]:
                def eh_par(i: int) -> bool:
                    return i % 2 == 0
                return [i for i in range(n) if eh_par(i)]

            print(soma_a(10)([1, 2]), pares(7))
        "},
    );
}

#[test]
fn an_error_in_a_comprehension_has_no_frame_of_its_own() {
    same_as_cpython(
        "an_error_in_a_comprehension_has_no_frame_of_its_own",
        indoc! {"
            def inversos(n: int) -> list[list[int]]:
                return [[1 // (i - j) for j in range(2)] for i in range(n)]

            print(inversos(1))
            print(inversos(3))
        "},
    );
}

#[test]
fn set_and_dict_comprehensions_make_a_set_and_a_dict() {
    same_as_cpython(
        "set_and_dict_comprehensions_make_a_set_and_a_dict",
        indoc! {"
            xs = [3, 1, 3, -1, -2, 1]
            print({x * x for x in xs}, {x for x in xs if x > 5})
            print({c: ord(c) for c in 'abca'})
            d = {k: v * 2 for k, v in {'a': 1, 'b': 2}.items() if k != 'a'}
            print(d, {n: [m for m in range(n)] for n in range(3)})
            print({s.upper() for s in ['oi', 'tchau', 'oi']} == {'OI', 'TCHAU'})
            print(len({1.0 for _ in range(3)}), {True: 1 for _ in range(1)})
            print({b for b in [True, False, True]}, {n: n for n in {5, 6}})
        "},
    );
}

#[test]
fn a_comprehension_hashes_each_key_as_it_comes() {
    let source = |head: &str, tail: &str| {
        format!(
            indoc! {"
                class K:
                    n: int

                    def __init__(self, n: int) -> None:
                        self.n = n

                    def __eq__(self, other: object) -> bool:
                        return isinstance(other, K) and self.n == other.n

                    def __hash__(self) -> int:
                        print('hash', self.n)
                        if self.n == 2:
                            raise ValueError('ruim')
                        return self.n

                def v(n: int) -> int:
                    print('v', n)
                    return n

                c = {}
                     {}
            "},
            head, tail
        )
    };
    same_as_cpython(
        "a_set_comprehension_hashes_each_key_as_it_comes",
        &source("{K(v(n))", "for n in range(3)}"),
    );
    same_as_cpython(
        "a_dict_comprehension_hashes_each_key_as_it_comes",
        &source("{K(v(n)): v(n * 10)", "for n in range(3)}"),
    );
}

#[test]
fn the_lambdas_of_a_comprehension_share_its_names() {
    same_as_cpython(
        "the_lambdas_of_a_comprehension_share_its_names",
        indoc! {"
            from typing import Callable

            fs = [lambda: x for x in range(3)]
            print([f() for f in fs])
            fss = [[lambda: x * 10 + y for x in range(y)] for y in range(1, 4)]
            print([[f() for f in fs] for fs in fss])
            print({k: max([1, 2, 3], key=lambda i: i * v % 5) for k, v in {'a': 3, 'b': 2}.items()})
            print({(lambda: w)() for w in ['a']}, [(lambda: p)() for p in [(1, 2.5), (3, 4.5)]])
            gs: list[Callable[[int], Callable[[], int]]] = [lambda a: lambda: a + x for x in [1, 2]]
            print([g(10)() for g in gs])


            def f(x: int) -> None:
                fs = [lambda: x for x in [x, x + 1]]
                g = lambda: x
                x = 9
                print(x, g(), [f() for f in fs])
                fss = [[lambda: a * 10 + b + x for a in range(b)] for b in range(1, 4)]
                print([[f() for f in fs] for fs in fss])


            def rec(n: int) -> list[int]:
                if n == 0:
                    return [0]
                fs = [(rec(n - 1), lambda: x * n)[1] for x in range(n + 1)]
                return [f() for f in fs]


            f(100)
            print(rec(3))
        "},
    );
}

#[test]
fn the_lambdas_of_a_generator_expression_share_its_names() {
    same_as_cpython(
        "the_lambdas_of_a_generator_expression_share_its_names",
        indoc! {"
            def f(zs: list[int]) -> list[int]:
                return [sum((lambda: x * y + len(zs))() for x in [1, 2, 3]) for y in zs]


            print(f([1, 2]))
            print([f() for f in list(lambda: x for x in [1, 2, 3])])
            fss = [list(lambda: x * y for x in [1, 2, 3]) for y in [4, 5]]
            print([f() for fs in fss for f in fs])
        "},
    );
}

#[test]
fn a_function_reads_a_name_that_the_comprehension_binds_later() {
    same_as_cpython(
        "a_function_reads_a_name_that_the_comprehension_binds_later",
        indoc! {"
            from typing import Callable


            def keep(f: Callable[[], int]) -> list[Callable[[], int]]:
                return [f]


            y = 7
            print([g() + y for x in [1, 2] for g in keep(lambda: y) for y in [x, x * 10]])
            print([f() for x in [1, 2] for f in [lambda: x] for x in [5, 6]])
            print([y for x in [0, 1] for y in [(lambda: y)() if x else 3, x]])
            print(list(y for x in [0, 1] for y in [(lambda: y)() if x else 3, x]))
            print([y for x in [0, 1] for y in [sum(y for _ in range(2)) if x else 3, x]])
        "},
    );
    for (name, source) in [
        (
            "a_lambda_reads_a_name_without_a_value_of_a_comprehension",
            indoc! {"
                y = 7
                print([y for x in [1, 2] for y in [(lambda: y)(), x]])
            "},
        ),
        (
            "a_generator_reads_a_name_without_a_value_of_a_comprehension",
            indoc! {"
                y = 7
                print([y for x in [1, 2] for y in [sum(y for _ in range(2)), x]])
            "},
        ),
        (
            "a_lambda_reads_a_name_without_a_value_of_a_generator",
            indoc! {"
                y = 7
                print(list(y for x in [1, 2] for y in [(lambda: y)(), x]))
            "},
        ),
    ] {
        same_as_cpython(name, source);
    }
}

#[test]
fn a_comprehension_with_a_lambda_runs_in_a_generator() {
    same_as_cpython(
        "a_comprehension_with_a_lambda_runs_in_a_generator",
        indoc! {"
            from typing import Callable, Iterator


            def g(n: int) -> Iterator[Callable[[], int]]:
                for i in range(n):
                    fs = [lambda: x * 10 + i for x in range(i + 1)]
                    yield fs[0]
                    yield fs[-1]


            print([f() for f in g(3)])
            print([f() for f in list(g(3))])
        "},
    );
}

#[test]
fn a_lambda_that_reads_a_name_of_two_types_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            print([f() for x in [[1, 2], [3]] for x in x for f in [lambda: x]])
        "}),
        "a variable with values of two types"
    );
}

#[test]
fn a_lambda_in_the_first_iterable_of_a_generator_expression_is_a_value() {
    same_as_cpython(
        "a_lambda_in_the_first_iterable_of_a_generator_expression_is_a_value",
        indoc! {"
            from typing import Callable

            n = 2
            f: Callable[[], int] = lambda: n
            print(list(x for x in [f(), (lambda: n)()]))
        "},
    );
}

#[test]
fn sum_min_max_any_and_all_consume_a_list() {
    same_as_cpython(
        "sum_min_max_any_and_all_consume_a_list",
        indoc! {"
            import math

            xs = [3, 1, 4, 1, 5]
            fs = [0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1]
            vazia: list[float] = []
            print(sum(xs), sum(fs, 0.0), sum(vazia, 0.0), sum([-0.0], 0.0))
            print(sum([1e308, 1e308, -1e308], 0.0), sum([1e100, 1.0, -1e100, 1.0], 0.0))
            print(sum([math.inf, 1.0], 0.0), sum([math.nan, 1.0], 0.0), sum([2.5], 0.0))
            print(sum([-1e-20, -0.0], 0.0))
            print(min(xs), max(xs), min(['b', 'a', 'c']), max([True, False]))
            print(max([1.0, math.nan]), max([math.nan, 1.0]), min([-0.0, 0.0]), max([0.0, -0.0]))
            print(any(xs), all(xs), any([0, 0]), all(vazia), any(['', 'a']), all([xs, [1]]))
            print(any(['', '']), all([0.0]))
            y = sum(vazia, 0.0)
            print(y)
            print(max(vazia))
        "},
    );
}

#[test]
fn min_and_max_of_objects_compare_with_their_methods() {
    same_as_cpython(
        "min_and_max_of_objects_compare_with_their_methods",
        indoc! {"
            class P:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __lt__(self, other: 'P') -> bool:
                    print('lt', self.n, other.n)
                    return 1 // (self.n - 3) < other.n

                def __repr__(self) -> str:
                    return f'P({self.n})'

            class B:
                def __bool__(self) -> bool:
                    print('bool')
                    return False

            print(min([P(2), P(1), P(4)]), max([P(2), P(1), P(4)]))
            print(any([B(), B()]), all([B(), B()]))
            print(max([P(3), P(2)]))
        "},
    );
}

#[test]
fn sum_of_ints_stops_at_the_int_limit() {
    stops_at_the_int_limit(
        "sum_of_ints_stops_at_the_int_limit",
        indoc! {"
            xs = [1073741823, 1]
            print(sum(xs))
        "},
        "",
        2,
        "    print(sum(xs))\n          ~~~^^^^\n",
        "1073741824",
    );
}

#[test]
fn a_sum_of_tuples_is_unsupported() {
    assert_eq!(
        unsupported("print(sum([(1,)], (0,)))\n"),
        "sum of an iterable of this type: list[tuple[int]]"
    );
}

#[test]
fn sum_with_a_start_adds_the_items_to_it() {
    same_as_cpython(
        "sum_with_a_start_adds_the_items_to_it",
        indoc! {"
            xs = [3, 1, 4]
            fs = [0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1]
            vazia: list[float] = []
            print(sum(xs, 10), sum(xs, start=-1))
            print(sum(fs, 1.0), sum(fs, 0.0), sum(vazia, 7.0), sum(vazia, -0.0), sum([-0.0], 0.0))
            print(sum([1e100, 1.0, -1e100], 0.0), sum([1e100, 1.0, -1e100], 2.0))
            print(sum([2.0**29, 1.0, 1.0], 1e16))

            def total(xs: list[float]) -> float:
                return sum(xs, 0.0)

            print(total([1.5]), total([]))
            m = [[1], [2, 3]]
            ys: list[int] = [0]
            nenhuma: list[list[int]] = []
            zs = sum(m, ys)
            print(zs, ys, sum(nenhuma, ys) is ys, zs is ys)

            def f(x: int) -> int:
                print('f', x)
                return x

            print(sum((f(x) for x in [f(1), f(2)]), f(3)))
            print(sum([f(4)], f(5)))
        "},
    );
}

#[test]
fn sum_with_a_str_start_raises_before_it_reads_the_items() {
    same_as_cpython(
        "sum_with_a_str_start_raises_before_it_reads_the_items",
        indoc! {"
            def f(x: str) -> str:
                print('f', x)
                return x

            print(sum((f(x) for x in [f('b')]), f('')))
        "},
    );
}

#[test]
fn sum_with_a_str_start_calls_iter_before_it_raises() {
    succeeds_as_cpython(
        "sum_with_a_str_start_calls_iter_before_it_raises",
        indoc! {"
            from typing import Iterable, Iterator


            class Letters:
                def __iter__(self) -> Iterator[str]:
                    print('iter')
                    return iter(['a'])


            class Bad:
                def __iter__(self) -> Iterator[str]:
                    raise ValueError('no')


            def show(xs: Iterable[str], start: str) -> None:
                try:
                    print(sum(xs, start))
                except (TypeError, ValueError) as e:
                    print(repr(e))


            def number(n: int) -> int:
                print('number', n)
                return n


            def text(n: int) -> str:
                print('text', n)
                return ''


            show(Letters(), '')
            show(Bad(), '')
            show(['a'], 'b')
            try:
                print(sum(Letters(), text(0)))
            except TypeError as e:
                print(e)
            try:
                print(sum((str(number(i)) for i in range(number(3))), text(1)))
            except TypeError as e:
                print(e)
        "},
    );
}

/// The truth of a value of a union without objects calls no method, so
/// `any` and `all` take a generator of it.
#[test]
fn any_and_all_take_a_generator_of_a_union() {
    same_as_cpython(
        "any_and_all_take_a_generator_of_a_union",
        indoc! {"
            xs: list[int | str] = [1, '', 'a']
            print(any(x for x in xs), all(x for x in xs), all(x for x in xs[2:]))
        "},
    );
}

#[test]
fn a_consumer_takes_a_generator_expression() {
    same_as_cpython(
        "a_consumer_takes_a_generator_expression",
        indoc! {"
            xs = [3, 1, 4, 1, 5]
            d = {'a': 1, 'b': 2}
            print(sum(x * x for x in xs), sum((x / 2 for x in xs), 0.0))
            print(min(x for x in xs if x > 1), max(-x for x in xs))
            print(sum(i for i in range(1, 11)), sum(i for i in range(10, 0, -2)))
            print(sum(v for v in d.values()), sum(len(k) * v for k, v in d.items()))
            print(any(x > 4 for x in xs), all(x > 0 for x in xs), any(k == 'b' for k in d))
            print(all(c != 'z' for c in 'abc'), any(x > 9 for x in xs), all(s for s in {1, 2}))
            print(sum(x * y for x in xs for y in range(x) if y % 2 == 0))
            print(', '.join(str(x) for x in xs), '-'.join(c.upper() for c in 'abc' if c != 'b'))

            def f(n: int, k: int) -> int:
                return sum(i * k for i in range(n))

            print(f(4, 3), [sum(x * y for y in xs) for x in range(3)])
            print([max(c * v for v in range(3)) for c in range(4)])
        "},
    );
}

#[test]
fn any_and_all_stop_at_the_value_that_decides() {
    same_as_cpython(
        "any_and_all_stop_at_the_value_that_decides",
        indoc! {"
            def maior(x: int) -> bool:
                print('testa', x)
                return 1 // x > 0

            xs = [2, 1, 0]
            print(any(maior(x) for x in xs), all(not maior(x) for x in xs))
            print(all(maior(x) for x in xs))
        "},
    );
}

#[test]
fn an_error_in_a_generator_expression_has_the_frame_genexpr() {
    same_as_cpython(
        "an_error_in_a_generator_expression_has_the_frame_genexpr",
        indoc! {"
            def inversos(xs: list[int]) -> int:
                return sum(1 // x for x in xs)

            print(inversos([1, 2]))
            print(inversos([1, 0]))
        "},
    );
    same_as_cpython(
        "the_first_iterable_of_a_generator_runs_in_the_frame_around_it",
        indoc! {"
            def itens(n: int) -> list[int]:
                return [1 // n]

            print(max(x for x in itens(0)))
        "},
    );
    same_as_cpython(
        "the_parts_of_a_range_of_a_generator_run_in_order",
        indoc! {"
            def f(n: int) -> int:
                print('f', n)
                return n

            print(sum(x for x in range(f(1), f(4))))
        "},
    );
    same_as_cpython(
        "max_of_an_empty_generator_raises_in_the_frame_around_it",
        indoc! {"
            xs = [1, 2]
            print(max(x for x in xs if x > 5))
        "},
    );
}

#[test]
fn a_name_error_in_a_generator_expression_suggests_its_locals() {
    same_as_cpython(
        "a_name_error_in_a_generator_expression_suggests_its_locals",
        indoc! {"
            def f(xs: list[int]) -> int:
                return sum(valorr for valor in xs)

            print(f([1]))
            valorr = 2
        "},
    );
    same_as_cpython(
        "a_name_error_in_a_generator_expression_suggests_its_parameter",
        indoc! {"
            def f(xs: list[int]) -> int:
                return sum(x0 for x in xs)

            print(f([1]))
            x0 = 2
        "},
    );
}

#[test]
fn a_generator_expression_counts_as_a_frame_for_the_recursion_limit() {
    same_as_cpython(
        "a_generator_expression_counts_as_a_frame_for_the_recursion_limit",
        indoc! {"
            def r(n: int) -> int:
                return 0 if n == 0 else sum(r(n - 1) + 1 for _ in range(1))

            print(r(3))
            print(r(2000))
        "},
    );
}

#[test]
fn any_and_all_take_the_truth_of_the_objects_of_a_generator() {
    same_as_cpython(
        "any_and_all_take_the_truth_of_the_objects_of_a_generator",
        indoc! {"
            class B:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __bool__(self) -> bool:
                    print('bool', self.n)
                    if self.n == 3:
                        raise ValueError('three')
                    return self.n > 1


            def f(xs: list[int]) -> None:
                print(any(B(x) for x in xs), all(B(x) for x in xs))


            f([1, 2, 3])
            print(any(print(x) for x in [1, 2]), all('' for x in [1]))
            print(any(x for x in ['', 'a']))
            f([0, 3])
        "},
    );
}

#[test]
fn any_takes_a_generator_that_always_raises() {
    same_as_cpython(
        "any_takes_a_generator_that_always_raises",
        indoc! {"
            from typing import NoReturn


            def stop(n: int) -> NoReturn:
                raise ValueError(n)


            def f(xs: list[int]) -> None:
                print(any(stop(x) for x in xs), all(stop(x) for x in xs))


            f([])
            f([1])
        "},
    );
}

#[test]
fn a_generator_takes_a_range_with_a_step_of_a_variable() {
    same_as_cpython(
        "a_generator_takes_a_range_with_a_step_of_a_variable",
        indoc! {"
            k = 2
            print(sum(i for i in range(0, 10, k)), [*(i for i in range(5, 0, -k))])
            k = 0


            def f() -> None:
                print(sum(i for i in range(0, 10, k)))


            f()
        "},
    );
}

#[test]
fn a_generator_gives_the_tuples_of_an_iterable() {
    same_as_cpython(
        "a_generator_gives_the_tuples_of_an_iterable",
        indoc! {"
            d = {'a': 1, 'b': 2}
            print(
                list(p for p in d.items()), sorted(p for p in d.items()), sum(p[1] for p in d.items())
            )
            print(max(d, key=lambda k: d[k]), max((v, k) for k, v in d.items()))
            print(list(e for e in enumerate('ab')), tuple(p for p in zip([1], 'a')))
            print(' '.join(f'{k}={v}' for k, v in d.items()), ','.join(c for c in 'abc'))
            print(tuple(x for x in (1, 2.5, 'a')), set(x for x in 'aab') == {'a', 'b'})
        "},
    );
}

#[test]
fn every_consumer_takes_a_generator_expression() {
    same_as_cpython(
        "every_consumer_takes_a_generator_expression",
        indoc! {"
            xs = [3, 1]
            xs.extend(x * 2 for x in xs[:])
            xs += (x for x in [9])
            print(
                xs,
                4 in (x for x in [4]),
                list(enumerate(x for x in 'ab')),
                list(zip((x for x in 'ab'), [1, 2])),
            )
            print(
                *(x for x in xs),
                [*(x for x in xs)],
                list(map(str, (x for x in xs))),
                len(list(x for x in xs)),
            )
            fs: list[float] = list(x for x in [1, 2])
            t: tuple[float, ...] = tuple(x for x in [1, 2])
            d: dict[str, float] = dict((k, 1) for k in 'ab')
            s: set[int | str] = set(x for x in [1, 2])
            print(fs, t, d, s, next(x for x in xs if x > 3), next((x for x in xs if x > 300), None))
        "},
    );
}

#[test]
fn a_generator_runs_in_another_one() {
    same_as_cpython(
        "a_generator_runs_in_another_one",
        indoc! {"
            from typing import Iterator

            m = [[1, 2], [3, 4]]


            def tr(m: list[list[int]]) -> list[list[int]]:
                return [list(r[i] for r in m) for i in range(2)]


            print(tr(m), sum(sum(x for x in r) for r in m), all(any(x > 1 for x in r) for r in m))


            def prime(n: int) -> bool:
                return n > 1 and all(n % d for d in range(2, n))


            print([n for n in range(30) if prime(n)])


            def opt(x: int | None, ys: list[int]) -> int:
                if x is None:
                    return 0
                return sum(x * y for y in ys)


            print(opt(None, []), opt(3, [1, 2]))
            n: int | None = None
            for n in [1, 2]:
                if n is not None:
                    print(sum(n + y for y in m[0]))
        "},
    );
}

#[test]
fn sum_takes_a_generator_of_members_floats_and_lists() {
    same_as_cpython(
        "sum_takes_a_generator_of_members_floats_and_lists",
        indoc! {"
            from enum import IntEnum


            class E(IntEnum):
                A = 1
                B = 2


            print(
                sum(e for e in E),
                sum((x / 2 for x in range(3)), 0.5),
                sum(([x] for x in range(3)), [5]),
            )
            print(
                sum(True for _ in 'abc'),
                sum(x > 1 for x in [1, 2, 3]),
                sum((e for e in [E.A][:0]), E.B),
            )


            def s(n: int) -> str:
                print(n)
                return 'a'


            print(sum((n for n in [1]), s(1)))
        "},
    );
}

#[test]
fn sum_makes_the_iterator_of_a_generator_before_the_start() {
    same_as_cpython(
        "sum_makes_the_iterator_of_a_generator_before_the_start",
        indoc! {"
            d = {1: 2}


            def g() -> int:
                d[5] = 6
                return 0


            print(sum((x for x in d), g()))
        "},
    );
}

#[test]
fn a_consumer_calls_iter_twice_on_an_iterator_of_the_program() {
    same_as_cpython(
        "a_consumer_calls_iter_twice_on_an_iterator_of_the_program",
        indoc! {"
            class It:
                n: int

                def __init__(self) -> None:
                    self.n = 0

                def __iter__(self) -> 'It':
                    print('iter')
                    return self

                def __next__(self) -> int:
                    self.n += 1
                    if self.n > 2:
                        raise StopIteration
                    return self.n


            print(sum(x for x in It()))
        "},
    );
}

#[test]
fn sorted_sorts_a_list_and_a_generator_expression() {
    same_as_cpython(
        "sorted_sorts_a_list_and_a_generator_expression",
        indoc! {"
            import math

            xs = [5, 2, 9, 1, 5, 6]
            print(sorted(xs), xs)
            ys = [3.0, math.nan, 1.0, 2.0]
            print(sorted(ys), sorted(ys, reverse=True))
            ws = ['banana', 'Abacaxi', 'uva', 'kiwi']
            print(sorted(ws), sorted(ws, key=lambda w: len(w)))
            print(sorted(ws, key=lambda w: w.lower(), reverse=True))
            print(sorted(ws, key=lambda w: len(w), reverse=True), sorted(ws, key=None))
            print(sorted(x * x for x in [-3, 1, -2]), sorted((x for x in xs), reverse=True))
            vazia: list[int] = []
            print(sorted(vazia), sorted([7]), sorted([True, False, True]))
        "},
    );
}

#[test]
fn sort_sorts_the_list_in_place() {
    same_as_cpython(
        "sort_sorts_the_list_in_place",
        indoc! {"
            import math


            def ordena(xs: list[int]) -> None:
                xs.sort(reverse=True)


            xs = [5, 2, 9, 1, 5, 6]
            ys = xs
            xs.sort()
            print(xs, ys)
            ordena(ys)
            print(xs)
            fs = [3.0, math.nan, 1.0, 2.0]
            fs.sort()
            print(fs)
            ws = ['banana', 'Abacaxi', 'uva', 'kiwi']
            ws.sort(key=lambda w: len(w))
            print(ws)
            ws.sort(key=lambda w: w.lower(), reverse=True)
            print(ws)
            ws.sort(key=None)
            print(ws)
            ns = [(i * 37) % 101 for i in range(200)]
            ns.sort(key=lambda n: n % 7)
            print(ns)
            vazia: list[int] = []
            vazia.sort()
            print(vazia)
        "},
    );
}

#[test]
fn sorted_makes_the_comparisons_of_cpython() {
    same_as_cpython(
        "sorted_makes_the_comparisons_of_cpython",
        indoc! {"
            class Contador:
                n: int
                h: int

                def __init__(self) -> None:
                    self.n = 0
                    self.h = 0


            contador = Contador()


            class C:
                v: int
                i: int

                def __init__(self, v: int, i: int) -> None:
                    self.v = v
                    self.i = i

                def __lt__(self, other: 'C') -> bool:
                    contador.n += 1
                    contador.h = (contador.h * 31 + self.i * 7 + other.i) % 1000003
                    if self.v == -1 and other.v == -1:
                        return (self.i * 13 + other.i * 7 + contador.n) % 3 == 0
                    return self.v < other.v


            def gera(n: int, semente: int, modo: int) -> list[C]:
                xs: list[C] = []
                s = semente
                for i in range(n):
                    s = (s * 75 + 74) % 65537
                    if modo == 0:
                        v = s % 10
                    elif modo == 1:
                        v = s
                    elif modo == 2:
                        v = i if s % 10 != 0 else s % 1000
                    elif modo == 3:
                        v = n - i if s % 7 != 0 else s % 50
                    elif modo == 4:
                        v = i % 37
                    elif modo == 5:
                        v = (i // 50) * 1000 - i if i % 100 < 50 else i
                    elif modo == 6:
                        v = 0 if i < n // 2 else 1000 - i
                    elif modo == 7:
                        v = 2 * i if i < n // 2 else 2 * (i - n // 2) + 1
                    elif modo == 8:
                        v = i if i < n // 3 or i > n // 3 + 40 else i - n // 4
                    else:
                        v = -1
                    xs.append(C(v, i))
                return xs


            def marca(xs: list[C]) -> int:
                h = 0
                for p in range(len(xs)):
                    h = (h * 131 + xs[p].i) % 1000003
                return h


            for n in [0, 1, 2, 5, 31, 64, 65, 129, 700, 1500]:
                for modo in range(10):
                    xs = gera(n, n + modo, modo)
                    contador.n = 0
                    contador.h = 0
                    ys = sorted(xs)
                    a1 = contador.n
                    a2 = contador.h
                    contador.n = 0
                    contador.h = 0
                    zs = sorted(xs, reverse=True)
                    b1 = contador.n
                    b2 = contador.h
                    ws = sorted(xs, key=lambda c: c.v % 13)
                    us = sorted(xs, key=lambda c: -c.v, reverse=True)
                    print(n, modo, a1, a2, marca(ys), b1, b2, marca(zs), marca(ws), marca(us))
        "},
    );
}

#[test]
fn an_error_in_a_key_or_in_lt_raises_through_sorted() {
    same_as_cpython(
        "an_error_in_a_key_raises_through_sorted",
        indoc! {"
            def chave(x: int) -> int:
                print('chave', x)
                return 10 // x

            print(sorted([3, 1, 0, 2], key=lambda x: chave(x)))
        "},
    );
    same_as_cpython(
        "an_error_in_lt_raises_through_sorted",
        indoc! {"
            class P:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __lt__(self, other: 'P') -> bool:
                    return 1 // (self.n - other.n) > 5

            print(sorted([P(1), P(2), P(2)]))
        "},
    );
}

#[test]
fn the_order_of_sorted_of_a_generator_is_the_order_of_cpython() {
    same_as_cpython(
        "the_order_of_sorted_of_a_generator_is_the_order_of_cpython",
        indoc! {"
            from typing import Callable

            def f(n: int) -> list[int]:
                print('iterável')
                return [n, 1]

            def dobro(n: int) -> int:
                print('valor', n)
                return 2 * n

            def chave() -> Callable[[int], int]:
                print('chave')
                return lambda x: -x

            def reverso() -> bool:
                print('reverso')
                return True

            print(sorted((dobro(x) for x in f(3)), key=chave(), reverse=reverso()))
        "},
    );
}

#[test]
fn min_and_max_with_a_key_compare_the_keys() {
    same_as_cpython(
        "min_and_max_with_a_key_compare_the_keys",
        indoc! {"
            import math
            from typing import Callable


            def tam(w: str) -> int:
                return len(w)


            def absoluto(n: int) -> int:
                return abs(n)


            def mesmo(x: float) -> float:
                return x


            def k(w: str) -> int:
                print('k', w)
                return len(w)


            class P:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __repr__(self) -> str:
                    return f'P({self.n})'


            def valor(p: P) -> int:
                return p.n


            ws = ['banana', 'uva', 'kiwi', 'abacate', 'figo']
            print(min(ws, key=tam), max(ws, key=tam), max(ws, key=None))
            print(min('b', 'aa', 'c', key=tam), max(3, -7, 5, key=absoluto))
            fs = [2.0, math.nan, 1.0]
            print(max(fs, key=mesmo), min(fs, key=mesmo))
            print(max(ws, key=k))
            ps = [P(3), P(1), P(2)]
            print(min(ps, key=valor), max(ps, key=valor))
            f: Callable[[str], int] = lambda w: -len(w)
            print(min(ws, key=f))
            vazia: list[str] = []
            print(max(vazia, key=tam))
        "},
    );
}

#[test]
fn min_and_max_of_values_run_the_values_before_the_key() {
    same_as_cpython(
        "min_and_max_of_values_run_the_values_before_the_key",
        indoc! {"
            from typing import Callable


            def f(n: int) -> int:
                print('f', n)
                return n


            def tam(n: int) -> int:
                return -n


            def k() -> Callable[[int], int]:
                print('k')
                return tam


            print(min(f(1), f(2), key=k()), max(f(3), f(4), f(5), key=k()))
        "},
    );
}

#[test]
fn min_and_max_compare_each_value_as_the_generator_gives_it() {
    same_as_cpython(
        "min_and_max_compare_each_value_as_the_generator_gives_it",
        indoc! {"
            class P:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __lt__(self, other: 'P') -> bool:
                    print('lt', self.n, other.n)
                    return self.n < other.n


            def mk(n: int) -> P:
                print('mk', n)
                return P(n)


            def key(n: int) -> int:
                print('key', n)
                return -n


            def it(n: int) -> int:
                print('it', n)
                return n


            print(min(mk(n) for n in [3, 1, 2]).n)
            print(max((it(n) for n in [3, 1, 2]), key=key))
            print(min((it(n) for n in [3, 1, 2]), key=lambda n: n % 3))
            print(min(([n, 1] for n in [3, 1])), max((n, 'a') for n in [3, 1]))
            xs: list[int | str] = [1, 2]
            print(max(x for x in xs if isinstance(x, int)))
        "},
    );
}

#[test]
fn min_of_a_generator_of_two_types_raises_at_the_compare() {
    same_as_cpython(
        "min_of_a_generator_of_two_types_raises_at_the_compare",
        indoc! {"
            def it(n: int | str) -> int | str:
                print('it', n)
                return n


            xs: list[int | str] = [1, 'a', 2]
            print(min(it(x) for x in xs))
        "},
    );
}

#[test]
fn min_of_an_empty_generator_with_a_key_raises() {
    same_as_cpython(
        "min_of_an_empty_generator_with_a_key_raises",
        indoc! {"
            xs: list[int] = []


            def f() -> int:
                return min((x for x in xs), key=abs)


            f()
        "},
    );
}

/// The `default` of `min` and `max` is the value for no item, whatever its
/// type, and then the `key` does not run.
#[test]
fn min_and_max_with_a_default_give_it_for_no_item() {
    same_as_cpython(
        "min_and_max_with_a_default_give_it_for_no_item",
        indoc! {"
            from typing import Iterator


            class P:
                def __init__(self, n: int) -> None:
                    self.n = n

                def __lt__(self, other: 'P') -> bool:
                    print('lt', self.n, other.n)
                    return self.n < other.n

                def __repr__(self) -> str:
                    return f'P({self.n})'


            def tam(w: str) -> int:
                print('tam', w)
                return len(w)


            def zero() -> int:
                print('zero')
                return 0


            def itens(n: int) -> Iterator[int]:
                print('itens')
                for i in range(n):
                    print('item', i)
                    yield i


            vazia: list[int] = []
            print(max(vazia, default=0), min([3, 2], default=0), min(vazia, default=None))
            print(max(vazia, default='nada'), max([2.5, 1], default=0), max([1, 2], default=2.5))
            ws = ['bb', 'a', 'ccc']
            print(max(ws, key=tam, default=''), min(ws, default=None, key=tam))
            print(max([w for w in ws if w > 'z'], default='z', key=tam))
            ps: list[P] = []
            print(min(ps, default=None), min([P(2), P(1), P(3)], default=None))
            print(min([(2, 'a'), (1, 'b')], default=(0, '')), max([[2], [3]], default=[1]))
            print(max(itens(0), default=zero()), max(itens(3), default=zero()))
            it = iter([4, 5])
            print(max(it, default=None), max(it, default=None))
            x = max(vazia, default=1) + 1
            print(x, max(ws, default='', key=None).upper())
            nada = min(vazia, default=None)
            if nada is None:
                print('nada')
        "},
    );
}

/// A `key` that may be `None` is a function or no `key` when the program
/// runs, in each call that takes one.
#[test]
fn a_key_that_may_be_none_is_no_key_for_none() {
    same_as_cpython(
        "a_key_that_may_be_none_is_no_key_for_none",
        indoc! {"
            from typing import Callable, Iterable


            def neg(n: int) -> int:
                print('neg', n)
                return -n


            def todos(xs: list[int], key: Callable[[int], int] | None = None) -> None:
                print(sorted(xs, key=key), sorted((x for x in xs), key=key, reverse=True))
                ys = xs.copy()
                ys.sort(key=key)
                print(ys, min(xs, key=key), max(xs, key=key), min(4, 5, key=key))
                print(max(xs, key=key, default=None), max((x for x in xs if x > 9), default=7, key=key))


            todos([3, 1, 2])
            todos([3, 1, 2], neg)
            todos([3, 1, 2], key=lambda n: n % 3)


            def ordena[T: (int, str)](xs: Iterable[T], key: Callable[[T], int] | None) -> list[T]:
                return sorted(xs, key=key)


            print(ordena(['bb', 'a'], len), ordena([2, 1], None), ordena(['b', 'a'], None))


            def nenhuma() -> None:
                print('nenhuma')


            print(sorted([2, 1], key=nenhuma()))
            for i in range(2):
                print(sorted([2, 1, 3], key=neg if i == 1 else None))
                print(sorted(['bb', 'a'], key=len if i == 1 else None))
        "},
    );
}

/// The arguments by name of `sorted` and of `sort` run in the order of the
/// call, before the first call of the `key`.
#[test]
fn the_key_and_the_reverse_run_in_the_order_of_the_call() {
    same_as_cpython(
        "the_key_and_the_reverse_run_in_the_order_of_the_call",
        indoc! {"
            from typing import Callable


            def chave() -> Callable[[int], int]:
                print('chave')
                return abs


            def reverso() -> bool:
                print('reverso')
                return True


            xs = [1, -3, 2]
            print(sorted(xs, reverse=reverso(), key=chave()), sorted(xs, key=chave(), reverse=reverso()))
            xs.sort(reverse=reverso(), key=chave())
            print(xs)
        "},
    );
}

#[test]
fn a_key_that_may_be_two_types_of_function_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            from typing import Callable


            def f(xs: list[int], key: Callable[[int], int] | Callable[[int], str] | None) -> None:
                print(sorted(xs, key=key))
        "}),
        "a key of this type: ((int, /) -> int) | ((int, /) -> str) | None"
    );
}

#[test]
fn min_and_max_of_objects_and_of_lists_compare_them_in_the_prelude() {
    same_as_cpython(
        "min_and_max_of_objects_and_of_lists_compare_them_in_the_prelude",
        indoc! {"
            class P:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __lt__(self, other: 'P') -> bool:
                    print('lt', self.n, other.n)
                    return self.n < other.n

                def __repr__(self) -> str:
                    return f'P({self.n})'


            class Q:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __repr__(self) -> str:
                    return f'Q({self.n})'


            def size(q: Q) -> int:
                return q.n


            def count(qs: list[Q]) -> int:
                return len(qs)


            print(min([2], [1, 7]), max([2], [1, 7], [2, 0]))
            print(min(P(3), P(1), P(2)), max(P(3), P(1)))
            print(min(Q(3), Q(1), key=size), max([Q(1)], [Q(5), Q(0)], key=count))
            print(min([Q(2)], key=size))
        "},
    );
}

#[test]
fn sum_of_a_list_of_numbers_follows_cpython() {
    same_as_cpython(
        "sum_of_a_list_of_numbers_follows_cpython",
        indoc! {"
            def show(xs: list[int | float]) -> None:
                print(sum(xs), sum(xs, 10), sum(xs, 0.5), sum(xs, -0.0))


            show([])
            show([1, 2, 3])
            show([1, 2.5, 3])
            show([0.1, 0.2, 0.3, 1, 2])
            show([1e308, 1e308, -1e308])
            show([-0.0])
            show([1e100, 1.0, -1e100, 1])
        "},
    );
}

#[test]
fn min_max_and_sorted_order_uniform_values_by_their_class() {
    same_as_cpython(
        "min_max_and_sorted_order_uniform_values_by_their_class",
        indoc! {"
            def show(xs: list[int | float], a: int | float, b: int | float) -> None:
                print(min(xs), max(xs), sorted(xs), sorted(xs, reverse=True))
                print(min(a, b), max(a, b), max(a, b, 0.5), min(b, a))
                xs.sort()
                print(xs)


            show([3, 1.5, 2, -0.0, 0], 1, 1.0)
            show([1, 2, 0.5], 2.5, -1)
            print(sorted([2, 1], key=lambda x: x if x > 1 else 0.5))
            print(sorted(x for x in [2.5, 1]))
        "},
    );
}

/// Each consumer takes the items of an iterator as it needs them, so a
/// `map` runs between the comparisons of `min` and `max`, and `any` and
/// `all` stop at the first value that decides.
#[test]
fn a_consumer_takes_the_items_of_any_iterable_as_they_come() {
    same_as_cpython(
        "a_consumer_takes_the_items_of_any_iterable_as_they_come",
        indoc! {"
            class P:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __lt__(self, other: 'P') -> bool:
                    print('lt', self.n, other.n)
                    return self.n < other.n

                def __gt__(self, other: 'P') -> bool:
                    print('gt', self.n, other.n)
                    return self.n > other.n

                def __repr__(self) -> str:
                    return f'P({self.n})'

            def mk(n: int) -> P:
                print('mk', n)
                return P(n)

            def pos(n: int) -> bool:
                print('pos', n)
                return n > 0

            print(min(map(mk, [3, 1, 2])), max(map(mk, [3, 1, 2])))
            print(any(map(pos, [0, 1, 2])), all(map(pos, [1, 0, 2])))
            d = {'a': 3, 'b': 1}
            print(sum(d.values()), sum(range(5)), sum(range(3), 0.5), sum((1, 2.5)))
            print(min(d), max(d.values()), min(d.items()), max('hello'), min(range(3, 0, -1)))
            print(min(d, key=lambda k: d[k]), max(d.items(), key=lambda p: p[1]))
            print(any(d), all(range(3)), any(''), any({0}))
            print(sum([[1], [2]], [0]), sum(map(lambda x: [x], [1, 2]), [9]))

            def chave(k: str) -> int:
                print('chave', k)
                return d[k]

            print(min(d, key=chave))

            def f(x: list[int] | range) -> int:
                return sum(x) + min(x) + max(x)

            print(f([1, 2]), f(range(1, 3)))
            vazia: list[int] = []
            print(max(map(lambda x: x, vazia)))
        "},
    );
}

#[test]
fn a_comprehension_variable_hides_a_class_of_its_name() {
    same_as_cpython(
        "comprehension_variable_hides_a_class",
        indoc! {"
            class C:
                x: int = 1

                def m(self) -> int:
                    return 7

            class D:
                def __init__(self) -> None:
                    self.x = 5

                def m(self) -> int:
                    return self.x

            ds = [D()]
            print([C.x for C in ds], [C.m() for C in ds], [isinstance(C, D) for C in ds])
            print([C().x for C in [D, D]], C.x)
        "},
    );
}

/// CPython 3.13 calls `iter` on the iterable and then on the iterator.
#[test]
fn a_comprehension_calls_iter_twice() {
    same_as_cpython(
        "a_comprehension_calls_iter_twice",
        indoc! {"
            from dataclasses import dataclass
            from typing import Iterable, Iterator, Protocol
            class It:
                n: int
                k: int
                def __init__(self, n: int) -> None:
                    self.n = n
                    self.k = 0
                def __iter__(self) -> 'It':
                    self.k += 1
                    print('iter', self.k)
                    return self
                def __next__(self) -> int:
                    self.n -= 1
                    if self.n < 0:
                        raise StopIteration
                    return self.n
            class Bag:
                def __iter__(self) -> It:
                    print('bag')
                    return It(2)
            class Gen:
                def __iter__(self) -> Iterator[int]:
                    print('gen')
                    return It(1)
            class Lst:
                def __iter__(self) -> Iterator[int]:
                    print('lst')
                    return iter([1, 2])
            class P(Protocol):
                def __iter__(self) -> Iterator[int]: ...
            def it(xs: Iterable[int], ys: Iterator[int], p: P, u: It | list[int]) -> None:
                print([x for x in xs])
                print({x for x in ys})
                print({x: x for x in p})
                print([x for x in u])
            print([x for x in It(2)], [x for x in Bag()], [x for x in Gen()], [x for x in Lst()])
            print([x + y for x in Bag() for y in It(2)])
            it(It(1), It(2), It(3), It(2))
            it(Bag(), iter(Bag()), Bag(), [1])
            it(Lst(), iter([2]), Gen(), It(1))
            it([1], iter((2, 3)), Lst(), It(1))
            for x in It(1):
                print(x)
        "},
    );
}

#[test]
fn a_comprehension_over_an_iterator_without_iter_raises() {
    same_as_cpython(
        "a_comprehension_over_an_iterator_without_iter_raises",
        indoc! {"
            class N:
                def __next__(self) -> int:
                    raise StopIteration
            class M(N):
                def __iter__(self) -> 'M':
                    print('M')
                    return self
            class B:
                n: N
                def __init__(self, n: N) -> None:
                    self.n = n
                def __iter__(self) -> N:
                    return self.n
            for x in B(N()):
                print(x)
            print([x for x in B(M())])
            def f() -> None:
                try:
                    print([x for x in B(N())])
                except TypeError as e:
                    print(repr(e))
                print({x for x in
                       B(N())})
            f()
        "},
    );
}

#[test]
fn the_second_iter_of_a_comprehension_raises() {
    same_as_cpython(
        "the_second_iter_of_a_comprehension_raises",
        indoc! {"
            class C:
                n: int
                def __init__(self) -> None:
                    self.n = 0
                def __iter__(self) -> 'C':
                    self.n += 1
                    if self.n == 2:
                        raise ValueError('x')
                    return self
                def __next__(self) -> int:
                    raise StopIteration
            def h() -> None:
                print([x for x in C()])
            h()
        "},
    );
}

#[test]
fn an_iter_that_gives_other_items_is_unsupported() {
    let source = indoc! {"
            class D:
                n: int
                def __init__(self) -> None:
                    self.n = 2
                def __iter__(self) -> 'D':
                    return self
                def __next__(self) -> int:
                    self.n -= 1
                    if self.n < 0:
                        raise StopIteration
                    return self.n
            class C:
                def __iter__(self) -> D:
                    return D()
                def __next__(self) -> str:
                    return 'c'
            class B:
                def __iter__(self) -> C:
                    return C()
            print([x for x in B()])
        "};
    assert_eq!(
        unsupported(source),
        "an iterator whose __iter__ gives other items"
    );
}

/// The checker gives a comprehension over an empty tuple the item
/// `Never`, as `list[Never]`, and the item of the list takes any object.
#[test]
fn a_comprehension_over_an_empty_tuple_is_empty() {
    same_as_cpython(
        "a_comprehension_over_an_empty_tuple_is_empty",
        indoc! {"
            xs = [i for i in ()]
            print(xs, len(xs), list(reversed(xs)))
            s = {i for i in ()}
            print(s, len(s))
            d = {k: k for k in ()}
            print(d, len(d))
            for x in xs:
                print(x)
            print(sorted(xs), xs * 2, xs + xs)
        "},
    );
}

/// The first use of `sys.argv`, of `re` or of a function of `math` with
/// globals loads a module of the prelude in the middle of the expression.
/// The module has no comprehension around it. Each program has one use.
#[test]
fn a_comprehension_of_the_module_loads_the_prelude() {
    let programs = [
        "import sys\nprint([a.upper() for a in sys.argv[1:]])\n",
        "import sys\nprint([len(a) > 0 for a in sys.argv])\n",
        "import math\nprint([math.hypot(x, 1.0, 2.0) for x in [1.0]])\n",
        "import math\nprint({x: math.hypot(x, 1.0, 2.0) for x in [1.0]})\n",
        "import re\nprint([x for x in re.findall('a', 'aa')])\n",
        "import re\nprint({re.escape(x) for x in ['a.b']})\n",
        "import re\nprint([s for s in ['a', 'b'] if re.match('a', s)])\n",
        "import re\nprint([sorted([s], key=lambda y: re.sub('a', 'z', y)) for s in ['ab']])\n",
        "import re\nprint([[re.sub(b, 'z', a) for a in ['xab']] for b in ['a', 'b']])\n",
        indoc! {"
            import re


            class C:
                xs: list[str] = [re.escape(x) for x in ['a.b']]


            print(C.xs)
        "},
        indoc! {"
            import re


            def f(s: str = [re.escape(x) for x in ['a.b']][0]) -> str:
                return s


            print(f())
        "},
    ];
    for (i, program) in programs.iter().enumerate() {
        succeeds_as_cpython(&format!("comprehension_loads_prelude_{i}"), program);
    }
}

/// `x` of `repr(x)`, which has a value of the arm of a union, is at the
/// offset that the `s` of `len(s)` has in the `repr_of` of the prelude.
#[test]
fn a_node_of_the_prelude_takes_no_value_of_the_program() {
    let prelude = include_str!("../../prelude/__spython_prelude__/str.py");
    let repr_of = prelude.find("def repr_of").expect("repr_of in str.py");
    let len = prelude[repr_of..]
        .find("len(s)")
        .expect("len(s) in repr_of");
    let theirs = repr_of + len + "len(".len();
    let program = indoc! {"
        def f(k: str, *xs: int | str) -> None:
            for x in xs:
                print(repr(x))


        f('a', 'b', 1, 'it\\'s')
    "};
    let ours = program.find("repr(x)").expect("repr(x)") + "repr(".len();
    let comment = "x".repeat(theirs - ours - "#\n".len());
    succeeds_as_cpython(
        "a_node_of_the_prelude_takes_no_value_of_the_program",
        &format!("#{comment}\n{program}"),
    );
}
