//! The iterators of the prelude and the builtins that make one.

use indoc::{formatdoc, indoc};

use super::{
    run, same_as_cpython, stops_at_the_named_tuple_limit, struct_news, succeeds_as_cpython,
};

#[test]
fn enumerate_counts_the_items_of_any_iterable() {
    same_as_cpython(
        "enumerate_counts_the_items_of_any_iterable",
        indoc! {"
            nomes = ['ana', 'bia']
            for i, nome in enumerate(nomes):
                print(i, nome)
            for i, c in enumerate('xy', 1):
                print(i, c)
            for i, x in enumerate((1, 'a', None), start=-2):
                print(i, x)
            t: tuple[float, ...] = (0.5, 1.5)
            for i, x in enumerate(t):
                print(i, x)
            idades = {'ana': 3, 'bia': 5}
            for i, nome in enumerate(idades):
                print(i, nome)
            for i, nome in enumerate(idades.keys()):
                print(i, nome)
            for i, idade in enumerate(idades.values(), 10):
                print(i, idade)
            for i, (nome, idade) in enumerate(idades.items()):
                print(i, nome, idade)
            for i, x in enumerate({7}):
                print(i, x)
            for i, (j, c) in enumerate(enumerate('ab', 5)):
                print(i, j, c)
            print([i * x for i, x in enumerate([3, 4])])
            for par in enumerate('ab'):
                print(par)
            vazia: list[int] = []
            for i, x in enumerate(vazia):
                print(i, x)
            else:
                print('vazio')
        "},
    );
}

/// An `enumerate` over a `list` and one over the keys of a `dict` of the
/// same type hold iterators of two classes, and `next` finds the method of
/// each one.
#[test]
fn enumerate_holds_an_iterator_of_any_class() {
    same_as_cpython(
        "enumerate_holds_an_iterator_of_any_class",
        indoc! {"
            def mostra(e: enumerate[str]) -> None:
                for i, s in e:
                    print(i, s)


            mostra(enumerate(['a', 'b']))
            mostra(enumerate({'c': 1, 'd': 2}))
            mostra(enumerate('ef'))
            e = enumerate([1, 2])
            for i, x in e:
                print(i, x)
            for i, x in e:
                print('de novo', i, x)
        "},
    );
}

/// The iterator of a `list` reads the length at each item, as the one of
/// CPython does, and a change of the size of a `dict` raises.
#[test]
fn enumerate_sees_a_change_of_its_iterable() {
    same_as_cpython(
        "enumerate_sees_a_change_of_its_iterable",
        indoc! {"
            xs = [1]
            for i, x in enumerate(xs):
                if x < 4:
                    xs.append(x + 1)
                print(i, x)
            d = {'a': 1}
            for i, k in enumerate(d):
                d[k + '!'] = i
        "},
    );
}

#[test]
fn zip_pairs_the_items_of_its_iterables() {
    same_as_cpython(
        "zip_pairs_the_items_of_its_iterables",
        indoc! {"
            nomes = ['ana', 'bia', 'caio']
            idades = (3, 5)
            for nome, idade in zip(nomes, idades):
                print(nome, idade)
            for (a,) in zip('xy'):
                print(a)
            for a, b, c in zip('abc', [1, 2, 3], {'p': 1.5, 'q': 2.5}.values()):
                print(a, b, c)
            for a, b, c, d, e in zip('ab', 'cd', 'ef', 'gh', 'ij'):
                print(a + b + c + d + e)
            ns: list[int | None] = [None, 1]
            for i, (a, b) in enumerate(zip('ab', ns)):
                print(i, a, b)
            print([a * b for a, b in zip([1, 2], [3, 4])])
            z = zip([1, 2], 'ab')
            for n, s in z:
                print(n, s)
            for n, s in z:
                print('de novo', n, s)
        "},
    );
}

/// `zip` stops at the first iterable that ends, and the item that it
/// took from the ones before is lost.
#[test]
fn zip_stops_at_the_first_iterable_that_ends() {
    same_as_cpython(
        "zip_stops_at_the_first_iterable_that_ends",
        indoc! {"
            e = enumerate('abc')
            for x, (i, c) in zip([1, 2], e):
                print(x, i, c)
            for i, c in e:
                print('resto', i, c)
            e = enumerate('abc')
            for (i, c), x in zip(e, [1]):
                print(x, i, c)
            for i, c in e:
                print('resto', i, c)
        "},
    );
}

#[test]
fn a_strict_zip_raises_at_an_argument_of_another_length() {
    for (name, call) in [
        ("zip_strict_same", "zip('ab', [1, 2], strict=True)"),
        ("zip_strict_shorter", "zip('ab', [1], strict=True)"),
        (
            "zip_strict_shorter_third",
            "zip('ab', 'cd', [1], strict=True)",
        ),
        ("zip_strict_longer", "zip('a', [1, 2], strict=True)"),
        (
            "zip_strict_longer_third",
            "zip('a', 'b', [1, 2], strict=True)",
        ),
        ("zip_not_strict", "zip('a', [1, 2], strict=False)"),
    ] {
        same_as_cpython(
            name,
            &format!(
                indoc! {"
                    for t in {}:
                        print(t)
                "},
                call
            ),
        );
    }
}

#[test]
fn map_gives_the_results_of_a_function() {
    same_as_cpython(
        "map_gives_the_results_of_a_function",
        indoc! {"
            def dobro(x: int) -> int:
                return 2 * x


            for y in map(dobro, [1, 2, 3]):
                print(y)
            for s in map(lambda c: c.upper(), 'ab'):
                print(s)
            for z in map(lambda a, b: a * b, [1, 2, 3], (4, 5)):
                print(z)
            for t in map(lambda a, b, c: a + b + c, 'ab', 'cd', 'ef'):
                print(t)
            idades = {'ana': 3, 'bia': 5}
            for linha in map(lambda par: par[0] + '=' + str(par[1]), idades.items()):
                print(linha)
            for i, x in enumerate(map(dobro, [5, 6])):
                print(i, x)
            print([x + 1 for x in map(dobro, [7])])
        "},
    );
}

/// A `map` over a `list` and one over a `str` give values of `map[str]`,
/// and `next` finds the class of each one.
#[test]
fn map_holds_a_function_of_any_arity() {
    same_as_cpython(
        "map_holds_a_function_of_any_arity",
        indoc! {"
            def mostra(m: 'map[str]') -> None:
                for s in m:
                    print(s)


            def texto(n: int) -> str:
                return '<' + str(n) + '>'


            mostra(map(texto, [1, 2]))
            mostra(map(lambda a, b: a + b, 'ab', 'cd'))
            m = map(lambda x: x * 10, [1, 2])
            for x in m:
                print(x)
            for x in m:
                print('de novo', x)
        "},
    );
}

#[test]
fn filter_gives_the_items_that_pass() {
    same_as_cpython(
        "filter_gives_the_items_that_pass",
        indoc! {"
            def par(x: int) -> bool:
                return x % 2 == 0


            for x in filter(par, [1, 2, 3, 4]):
                print(x)
            for c in filter(lambda c: c != 'b', 'abc'):
                print(c)
            for x in filter(lambda x: x, [0, 1, 2, 0]):
                print(x)
            for s in filter(lambda s: len(s), ['', 'a', '', 'bc']):
                print(s)
            for x in filter(None, [0, 3, 0, 4]):
                print(x)
            nomes: list[str | None] = ['ana', None, '', 'bia']
            for nome in filter(None, nomes):
                print(nome.upper())
            idades = {'ana': 3, 'bia': 5}
            for nome in filter(lambda nome: idades[nome] > 4, idades):
                print(nome)
            for i, x in enumerate(filter(par, map(lambda x: x + 1, [1, 2, 3]))):
                print(i, x)
            f = filter(par, [2, 4])
            for x in f:
                print(x)
            for x in f:
                print('de novo', x)
        "},
    );
}

#[test]
fn reversed_gives_the_items_from_the_last_one() {
    same_as_cpython(
        "reversed_gives_the_items_from_the_last_one",
        indoc! {"
            for x in reversed([1, 2, 3]):
                print(x)
            for c in reversed('abc'):
                print(c)
            for x in reversed((1, 'a', None)):
                print(x)
            t: tuple[int, ...] = (4, 5)
            for x in reversed(t):
                print(x)
            d = {'a': 1, 'b': 2, 'c': 3}
            d.pop('b')
            for k in reversed(d):
                print(k)
            for k in reversed(d.keys()):
                print(k)
            for v in reversed(d.values()):
                print(v)
            for k, v in reversed(d.items()):
                print(k, v)
            for i, c in enumerate(reversed('xy')):
                print(i, c)
            vazia: list[int] = []
            for x in reversed(vazia):
                print(x)
            else:
                print('vazio')
            r = reversed([1, 2])
            for x in r:
                print(x)
            for x in r:
                print('de novo', x)
        "},
    );
}

/// The iterator of `reversed` over a `list` ends at an index past the
/// end of a list that got shorter, and a change of the size of a `dict`
/// raises.
#[test]
fn reversed_sees_a_change_of_its_iterable() {
    same_as_cpython(
        "reversed_sees_a_change_of_its_iterable",
        indoc! {"
            xs = [1, 2, 3, 4]
            for x in reversed(xs):
                print(x)
                if x == 4:
                    xs.pop()
                    xs.pop()
            d = {'a': 1}
            for k in reversed(d):
                d['b'] = 2
        "},
    );
}

#[test]
fn a_range_is_a_value() {
    same_as_cpython(
        "a_range_is_a_value",
        indoc! {"
            r = range(5)
            print(r, len(r), r[0], r[-1], 3 in r, 5 in r, r.index(4), r.count(9))
            s = range(10, 0, -3)
            print(s, len(s), s[1], s.start, s.stop, s.step)
            for x in s:
                print(x)
            for x in reversed(s):
                print(x)
            for i, x in enumerate(range(2, 4)):
                print(i, x)
            print(r[1:3], r[::-1], r[::2], s[1:], r[10:], range(0, 10, 3)[-2:])
            print(range(3) == range(0, 3, 1), range(0) == range(5, 2), range(1, 2, 5) == range(1, 3, 7))
            print(range(3) == range(4), range(2, 3) != range(2, 3), bool(range(0)), bool(r))
            print(len({range(3), range(0, 3), range(0), range(4, 1), range(1, 2, 5), range(1, 2)}))
            print({range(3), range(1, 2), range(0), range(2, 8, 3), range(-4, 4, 2)})
            print({range(3): 'a'}[range(0, 3)])
            print([x * 2 for x in r if x % 2 == 0])
            vazio = range(4, 1)
            for x in vazio:
                print(x)
            else:
                print('vazio', vazio)
            print(-3 in range(-5, 0, 2), -2 in range(-5, 0, 2), range(-1, -10, -4))
            print('a' in r, 2.0 in r, 2.5 in r, True in r, None in r, 'a' not in r)
            xs = [1, 2]
            d = {1: 'a'}
            t = (0, 1)
            print(True in xs, 1.0 in xs, 'a' in d, True in d, 1.0 in d, False in t, 'a' in t)
        "},
    );
}

#[test]
fn a_range_raises_where_cpython_raises() {
    for (name, code) in [
        ("range_step_zero", "r = range(1, 5, 0)"),
        ("range_index_out", "print(range(3)[3])"),
        ("range_index_missing", "print(range(0, 10, 2).index(3))"),
        ("range_slice_step_zero", "print(range(3)[::0])"),
    ] {
        same_as_cpython(name, code);
    }
}

/// A view of a `dict` sees each change of the `dict`.
#[test]
fn the_views_of_a_dict_are_values() {
    same_as_cpython(
        "the_views_of_a_dict_are_values",
        indoc! {"
            d = {'a': 1, 'b': 2}
            ks = d.keys()
            vs = d.values()
            its = d.items()
            print(ks, vs, its, len(ks), len(vs), len(its))
            print('a' in ks, 'z' in ks, 2 in vs, 7 in vs, ('a', 1) in its, ('a', 2) in its)
            d['c'] = 3
            d.pop('a')
            print(ks, vs, its, len(ks))
            for k in ks:
                print(k)
            for v in vs:
                print(v)
            for k, v in its:
                print(k, v)
            for k in reversed(ks):
                print(k)
            for i, (k, v) in enumerate(its):
                print(i, k, v)
            print([v * 10 for v in vs])
            vazio: dict[str, list[int]] = {}
            print(vazio.keys(), vazio.values(), vazio.items(), d.values() == d.values())
            for view in [d.keys(), {'x': 0}.keys()]:
                print(view, len(view))
        "},
    );
}

#[test]
fn a_view_sees_a_change_of_its_dict_in_a_loop() {
    same_as_cpython(
        "a_view_sees_a_change_of_its_dict_in_a_loop",
        indoc! {"
            d = {'a': 1}
            ks = d.keys()
            for k in ks:
                d[k + '!'] = 2
        "},
    );
}

/// A view of the keys or of the items of a `dict` compares as a `set`, by
/// the sizes and then by each item, and a `set` on the left gives the
/// reflected order to the view, as in CPython.
#[test]
fn a_view_of_a_dict_compares_as_a_set() {
    same_as_cpython(
        "a_view_of_a_dict_compares_as_a_set",
        indoc! {"
            class K:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __hash__(self) -> int:
                    print('hash', self.n)
                    return self.n % 3

                def __eq__(self, other: object) -> bool:
                    print('eq', self.n)
                    return isinstance(other, K) and self.n == other.n


            d = {1: 'a', 2: 'b'}
            e = {2: 'b', 1: 'z'}
            print(d.keys() == {1, 2}, {1, 2} == d.keys(), d.keys() != {1}, d.keys() == e.keys())
            print(d.keys() < {1, 2, 3}, d.keys() <= {1, 2}, d.keys() > {1}, d.keys() >= {1, 3})
            print({1} < d.keys(), {1, 2} <= d.keys(), {1, 2, 3} > d.keys(), frozenset({1, 2}) >= d.keys())
            print(d.items() == {(1, 'a'), (2, 'b')}, d.items() == e.items(), d.items() <= {(1, 'a'), (2, 'b'), (3, 'c')})
            print(d.keys() == frozenset({1, 2}), d.keys() == [1, 2], d.keys() != [1, 2])
            print({1} <= d.keys() <= {1, 2, 3})
            ks = {K(1): 1, K(2): 2}
            print('eq')
            print(ks.keys() == {K(2), K(1)})
            print('lt')
            print({K(4)} < ks.keys())
            print('gt')
            print(ks.keys() > {K(2)})
            print('items')
            print(ks.items() == {(K(1), 1), (K(2), 3)})
        "},
    );
}

/// A comparison of a view of a `dict` and a value that may be no `set`
/// calls the method of the value, which may be a `set`, as in CPython.
#[test]
fn a_view_of_a_dict_compares_with_the_method_of_another_value() {
    same_as_cpython(
        "a_view_of_a_dict_compares_with_the_method_of_another_value",
        indoc! {"
            class B:
                def __eq__(self, other: object) -> bool:
                    print('B eq')
                    return True


            def f(s: set[int] | None) -> bool:
                return {1: 2}.keys() == s


            def g(o: object) -> bool:
                return {1: 2}.items() != o


            def h(v: object, o: object) -> bool:
                return v == o


            def lt(s: set[int] | frozenset[int]) -> bool:
                return {1: 2}.keys() < s


            def ge(s: set[int] | frozenset[int]) -> bool:
                return s >= {1: 2}.keys()


            d = {1: 2}
            print(d.keys() == B(), B() == d.keys(), d.keys() != B(), d.items() == B())
            print(f({1}), f(None), f({2}))
            print(g({(1, 2)}), g([1]))
            v = d.keys()
            print(h(v, v), d.keys() == [1], d.keys() == 3, d.values() == d.values())
            print(lt({1, 2}), lt(frozenset({1})), ge({1, 2}), ge(frozenset({1})))
        "},
    );
}

/// A view compares with a `set` of items of another type through
/// `object`, as in CPython.
#[test]
fn a_view_of_a_dict_compares_with_items_of_another_type() {
    same_as_cpython(
        "a_view_of_a_dict_compares_with_items_of_another_type",
        indoc! {"
            d = {'a': 1}
            print(d.keys() == {1}, {1} == d.keys(), d.keys() != {1}, d.keys() <= {1, 'a'})
            print({1} < d.keys(), d.items() == {1}, {('a', 1), 2} >= d.items())
            print({1} <= d.keys() <= {1, 'a'}, {'a'} <= d.keys() <= {'a', 2})
        "},
    );
}

#[test]
fn a_frozenset_is_a_set_that_no_method_changes() {
    same_as_cpython(
        "a_frozenset_is_a_set_that_no_method_changes",
        indoc! {"
            f = frozenset([3, 1, 2])
            g = frozenset({2, 5})
            vazio: frozenset[int] = frozenset()
            print(f, g, vazio, len(f), 2 in f, 7 in f)
            print(f | g, f & g, f - g, f ^ g, f <= f | g, f < f, g > frozenset([5]), f >= g)
            print(f == frozenset([1, 2, 3]), f == {1, 2, 3}, {1, 2, 3} == f, f != g, f == [1, 2, 3])
            print(frozenset(f) is f, f.copy() is f, frozenset({1}) == frozenset({1.0}))
            for x in f:
                print(x)
            for i, x in enumerate(g):
                print(i, x)
            h = f
            h |= g
            print(f, h)
            d = {frozenset(['a']): 1, frozenset(['a', 'b']): 2}
            print(d[frozenset(['b', 'a'])], frozenset(['a']) in d)
            print({frozenset([1, 2]), frozenset([2, 1]), vazio, frozenset([3])})
            print({frozenset(['x', 'y']), frozenset(['z']), frozenset(['y'])})
        "},
    );
}

/// The operators between a `set` and a `frozenset` give the type of the
/// left operand, and `|=` on a `frozenset` gives a new `frozenset`.
#[test]
fn an_operator_takes_a_set_and_a_frozenset() {
    same_as_cpython(
        "an_operator_takes_a_set_and_a_frozenset",
        indoc! {"
            s = {1, 2, 3}
            f = frozenset({2, 3, 4})
            print(s | f, s & f, s - f, s ^ f)
            print(f | s, f & s, f - s, f ^ s)
            print(s <= f, s < f, s >= f, s > f, s <= f < {1, 2, 3, 4})
            print(f <= s | f, f < s | f, s | f >= f, s | f > f)
            print({1, 2} | frozenset({'a'}), frozenset({'a'}) | {1, 2})
            t = s
            t |= f
            print(t is s, s)
            t &= f
            print(t is s, s)
            t -= frozenset({4})
            print(t is s, s)
            t ^= frozenset({9})
            print(t is s, s)
            g = f
            g |= s
            print(g is f, g, f)
            g -= s
            print(g)
            g &= s
            print(g)
            g ^= s
            print(g)
        "},
    );
}

/// A `%` and a format of an iterator name the class of the builtin, as in
/// CPython.
#[test]
fn an_iterator_has_the_name_of_its_builtin() {
    let lines = [
        "print('%d' % reversed(xs))",
        "print('%d' % reversed(t))",
        "print('%d' % reversed('ab'))",
        "print('%d' % enumerate(xs))",
        "print('%d' % zip(xs))",
        "print('%d' % zip(xs, t, 'ab'))",
        "print('%d' % map(dobro, xs))",
        "print('%d' % map(lambda a, b: a, xs, t))",
        "print('%d' % filter(par, xs))",
        "print('%d' % filter(None, xs))",
        "print('%d' % reversed(d))",
        "print('%d' % reversed(d.values()))",
        "print('%d' % reversed(d.items()))",
        "print('%d' % d.keys())",
        "print('%d' % d.values())",
        "print('%d' % d.items())",
        "print('%d' % frozenset(xs))",
        "print('%d' % range(3))",
        "print('%d' % reversed(range(3)))",
        "print(f'{zip(xs):>3}')",
    ];
    for (i, line) in lines.iter().enumerate() {
        let source = formatdoc! {"
            def dobro(x: int) -> int:
                return 2 * x


            def par(x: int) -> bool:
                return x % 2 == 0


            xs = [1, 2]
            t = (1, 2)
            d = {{1: 'a'}}
            {line}
        "};
        same_as_cpython(
            &format!("an_iterator_has_the_name_of_its_builtin_{i}"),
            &source,
        );
    }
}

/// The `repr` of an iterator has the name of its builtin and the address
/// that `id` gives.
#[test]
fn an_iterator_writes_the_name_of_its_builtin() {
    same_as_cpython(
        "an_iterator_writes_the_name_of_its_builtin",
        indoc! {"
            def dobro(x: int) -> int:
                return 2 * x


            xs = [1, 2]
            print(map(dobro, xs), [zip(xs, xs)], reversed(xs), reversed('é'))
            e = enumerate(xs)
            print(repr(e) == repr(e), repr(e) == f'<enumerate object at {hex(id(e))}>')
        "},
    );
}

/// `zip`, `map` and `enumerate` take the iterator of each argument after
/// every argument ran, so an argument that changes a `dict` before them
/// does not break its iterator.
#[test]
fn a_builtin_takes_the_iterators_after_its_arguments() {
    same_as_cpython(
        "a_builtin_takes_the_iterators_after_its_arguments",
        indoc! {"
            def cresce(d: dict[int, str]) -> list[int]:
                d[len(d) + 1] = 'x'
                return [0, 0, 0]


            def conta(d: dict[int, str]) -> int:
                d[len(d) + 1] = 'x'
                return 10


            def soma(a: int, b: int) -> int:
                return a + b


            d = {1: 'a'}
            for k, x in zip(d, cresce(d)):
                print(k, x)
            for k, x in zip(d.items(), [0, 0, 0], strict=conta(d) > 0):
                print(k, x)
            for y in map(soma, d.keys(), cresce(d)):
                print(y)
            for i, v in enumerate(d.values(), conta(d)):
                print(i, v)
        "},
    );
}

/// A `reversed` over a `dict` that a resize leaves with an array of
/// entries shorter than the place of the loop raises `RuntimeError`, where
/// CPython 3.13 reads past the end of its array.
#[test]
fn reversed_over_a_dict_that_a_resize_shrank_raises() {
    let output = run(
        "reversed_over_a_dict_that_a_resize_shrank_raises",
        indoc! {"
            d = {i: i for i in range(100)}
            for i in range(95):
                d.pop(i)
            for k in reversed(d):
                print(k)
                for j in range(100):
                    d[1000 + j] = 0
                    d.pop(1000 + j)
        "},
    );
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "99\n");
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .ends_with("RuntimeError: dictionary keys changed during iteration\n")
    );
}

/// A `reversed` over a `dict` whose new table still has the place of the
/// loop skips the empty entries, as CPython 3.13 does.
#[test]
fn reversed_over_a_dict_that_clear_emptied_skips_the_empty_entries() {
    same_as_cpython(
        "reversed_over_a_dict_that_clear_emptied_skips_the_empty_entries",
        indoc! {"
            d: dict[int, int] = {0: 0, 1: 1, 2: 2, 3: 3, 4: 4}
            d.pop(0)
            d.pop(1)
            for k in reversed(d):
                print(k)
                if k == 4:
                    d.clear()
                    d[7] = 7
                    d[8] = 8
                    d[9] = 9
        "},
    );
}

/// An `int` keeps its value in the uniform value, so a function of `map`
/// or `filter` may take `int | None` for items of `int`, and a tuple of
/// `int` that may be a `NamedTuple` goes where a tuple with `int | None`
/// goes.
#[test]
fn items_of_int_go_where_a_wider_type_goes() {
    same_as_cpython(
        "items_of_int_go_where_a_wider_type_goes",
        indoc! {"
            from typing import Iterable, Mapping, NamedTuple, Sequence


            class P(NamedTuple):
                x: int
                y: int


            def dobro(x: int | None) -> int:
                return 0 if x is None else 2 * x


            def positivo(x: int | None) -> bool:
                return x is not None and x > 0


            def pares(ps: Iterable[tuple[int, int | None]]) -> None:
                for a, b in ps:
                    print(a, b)


            def primeiro(ps: Sequence[tuple[int, int | None]]) -> None:
                print(ps[0])


            def valor(m: Mapping[str, tuple[int, int | None]]) -> None:
                print(m['a'])


            for y in map(dobro, [1, 2]):
                print(y)
            for y in filter(positivo, [1, -2]):
                print(y)
            xs: list[tuple[int, int]] = [P(1, 2)]
            pares(xs)
            primeiro(xs)
            d: dict[str, tuple[int, int]] = {'a': P(1, 2)}
            valor(d)
        "},
    );
}

/// A function of `map` or `filter` whose parameters take more than the
/// items is unsupported, and the error names the function.
#[test]
fn a_function_wider_than_the_items_takes_them() {
    same_as_cpython(
        "a_function_wider_than_the_items_takes_them",
        indoc! {"
            def tamanho(x: str | None) -> int:
                return 0 if x is None else len(x)


            def vazio(x: str | None) -> bool:
                return x is not None and x == ''


            xs = ['a', 'bc', '']
            for y in map(tamanho, xs):
                print(y)
            for z in filter(vazio, xs):
                print(repr(z))
        "},
    );
}

/// A second loop adds no `struct.new`, so a step builds no tuple for its
/// item.
#[test]
fn a_for_that_unpacks_the_item_builds_no_tuple() {
    for iterable in ["enumerate(xs)", "zip(xs, xs)", "d.items()"] {
        let once = formatdoc! {"
            def soma(xs: list[int], d: dict[int, int]) -> int:
                t = 0
                for i, x in {iterable}:
                    t += i + x
                return t


            print(soma([1, 2], {{1: 2}}))
        "};
        let twice = formatdoc! {"
            def soma(xs: list[int], d: dict[int, int]) -> int:
                t = 0
                for i, x in {iterable}:
                    t += i + x
                for i, x in {iterable}:
                    t += i + x
                return t


            print(soma([1, 2], {{1: 2}}))
        "};
        assert_eq!(struct_news(&twice), struct_news(&once), "{iterable}");
    }
}

#[test]
fn a_frozenset_gives_the_same_hash_each_time() {
    same_as_cpython(
        "a_frozenset_gives_the_same_hash_each_time",
        indoc! {"
            k = frozenset(['a', 'b'])
            d = {k: 1}
            d[k] = 2
            print(d[k], k in d, d[frozenset(['b', 'a'])], {(k, 1): 3}[(k, 1)])
            vazio: frozenset[int] = frozenset()
            e = {vazio: 'v'}
            print(e[vazio], vazio in e, frozenset([1]) in e)
        "},
    );
}

/// Two `frozenset`s whose kept hashes differ are not equal, and the `==`
/// compares no item, as in CPython.
#[test]
fn frozensets_with_different_hashes_compare_no_item() {
    same_as_cpython(
        "frozensets_with_different_hashes_compare_no_item",
        indoc! {"
            class K:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __hash__(self) -> int:
                    return 0

                def __eq__(self, other: object) -> bool:
                    print('eq', self.n)
                    return isinstance(other, K) and self.n == other.n


            a = frozenset({K(1), 5})
            b = frozenset({K(2), 6})
            print(a == b)
            d = {a: 1, b: 2}
            print(len(d), a == b, a != b)
        "},
    );
}

/// A parameter of `Iterator[T]` takes an iterator of any class whose
/// items are of `T`.
#[test]
fn an_iterator_parameter_takes_any_iterator() {
    same_as_cpython(
        "an_iterator_parameter_takes_any_iterator",
        indoc! {"
            from typing import Iterator


            def soma(it: Iterator[int]) -> int:
                s = 0
                for x in it:
                    s += x
                return s


            def pares(it: Iterator[tuple[int, str]]) -> None:
                for i, c in it:
                    print(i, c)


            xs = [1, 2, 3]
            print(soma(reversed(xs)), soma(map(lambda x: 2 * x, xs)))
            print(soma(filter(lambda x: x > 1, xs)), soma(reversed(range(4))))
            pares(enumerate('ab'))
            pares(zip(xs, 'xyz'))
        "},
    );
}

/// An iterator goes to an `Iterator[T]` whose items are wider than its
/// own, and a variable of the wider type gives the converted items.
#[test]
fn an_iterator_converts_its_items_to_a_wider_type() {
    same_as_cpython(
        "an_iterator_converts_its_items_to_a_wider_type",
        indoc! {"
            from typing import Iterator


            def mostra(it: Iterator[object]) -> None:
                for x in it:
                    print(x, isinstance(x, float), isinstance(x, bool))


            def pares(it: Iterator[tuple[int | None, str]]) -> None:
                for i, c in it:
                    print(i, c)


            mostra(reversed([1.5, 2.0]))
            mostra(reversed([True]))
            mostra(enumerate('ab'))
            mostra(map(lambda s: len(s), ['abc']))
            pares(enumerate('xy'))
            pares(zip([1, 2], 'ab'))
            e: Iterator[tuple[int | None, str]] = enumerate('q')
            for i, c in e:
                print(i + 1, c)
            f: Iterator[float | None] = reversed([0.25])
            for y in f:
                print(y)


            def g() -> None:
                h: Iterator[tuple[int | None, str]] = enumerate('w')
                for i, c in h:
                    print(i, c)


            g()
        "},
    );
}

/// An iterator in a variable of `Iterator[T]` writes the name of its
/// builtin.
#[test]
fn a_converted_iterator_writes_the_name_of_its_builtin() {
    same_as_cpython(
        "a_converted_iterator_writes_the_name_of_its_builtin",
        indoc! {"
            from typing import Iterator

            e: Iterator[object] = enumerate('q')
            print(e)
        "},
    );
}

/// An iterator in a variable of a wider `Iterator[T]` is the same object,
/// and a `for` over one name consumes the other.
#[test]
fn an_iterator_keeps_its_identity_in_a_wider_type() {
    same_as_cpython(
        "an_iterator_keeps_its_identity_in_a_wider_type",
        indoc! {"
            from typing import Iterator


            def mostra(x: Iterator[tuple[int | None, str]]) -> None:
                for p in x:
                    print(p)


            it = enumerate('abc')
            e: Iterator[tuple[int | None, str]] = it
            print(e is it, e == it, e != it)
            for p in e:
                print(p)
                break
            for p in it:
                print(p)
            for p in e:
                print(p)
            f: Iterator[tuple[int | None, str]] = enumerate('qr')
            g = f
            print(g is f)
            mostra(g)
            mostra(f)
            h: Iterator[tuple[int | None, str]] = enumerate('s')
            if len('a') == 1:
                h = zip([7], 'z')
            for p in h:
                print(p)
        "},
    );
}

/// `is` compares two uniform values of an `Iterator` or of a `Mapping` by
/// their objects.
#[test]
fn is_compares_the_objects_of_uniform_values() {
    same_as_cpython(
        "is_compares_the_objects_of_uniform_values",
        indoc! {"
            from typing import Iterator, Mapping


            def mesmo(a: Iterator[int | None], b: Iterator[int | None]) -> bool:
                return a is b


            def outro(a: Iterator[int | None], b: Iterator[int | None]) -> bool:
                return a is not b


            def mapa(a: Mapping[str, int], b: Mapping[str, int]) -> bool:
                return a is b


            r = reversed([1])
            s = reversed([2])
            print(mesmo(r, r), mesmo(r, s), outro(r, s), outro(s, s))
            e: Iterator[int | None] = r
            print(e is r, r is e, e is s, e is not s)
            d = {'a': 1}
            print(mapa(d, d), mapa(d, {'a': 1}))
            m: Mapping[str, int] = d
            print(m is d, d is m)
        "},
    );
}

/// A parameter of `Iterable[T]` takes each iterable of the prelude, and a
/// `for` over it takes the iterator of the object.
#[test]
fn an_iterable_parameter_takes_each_iterable() {
    same_as_cpython(
        "an_iterable_parameter_takes_each_iterable",
        indoc! {"
            from typing import Iterable


            def mostra(xs: Iterable[int | None]) -> None:
                r = []
                for x in xs:
                    r.append(x)
                print(r)


            def textos(xs: Iterable[str]) -> str:
                r = ''
                for x in xs:
                    r = r + x + ','
                return r


            def objetos(xs: Iterable[object]) -> None:
                r: list[object] = []
                for x in xs:
                    r.append(x)
                print(r)


            d = {1: 'a', 2: 'b'}
            mostra([1, None, 3])
            mostra([4, 5])
            mostra((6, None))
            mostra(range(3))
            mostra({7, 8})
            mostra(frozenset([9]))
            mostra(d)
            mostra(d.keys())
            mostra(reversed([12, 13]))
            print(textos('abc'))
            print(textos(d.values()))
            print(textos(['x', 'y']))
            vs: list[int | str | None | float] = [1, 'a', None, 2.5]
            objetos(vs)
            objetos((1, 'a', 2.5))
            objetos('ab')
            objetos(d.items())
            objetos(enumerate('ab'))
            objetos(zip([1], ['z']))
        "},
    );
}

/// An `Iterable[T]` converts the items of a tuple of a fixed length, and an
/// iterable inside an iterable keeps its own object.
#[test]
fn an_iterable_converts_the_items_of_a_tuple() {
    same_as_cpython(
        "an_iterable_converts_the_items_of_a_tuple",
        indoc! {"
            from typing import Iterable


            def junta(xs: Iterable[int | str]) -> list[int | str]:
                r: list[int | str] = []
                for x in xs:
                    r.append(x)
                return r


            def total(xss: Iterable[Iterable[int]]) -> int:
                s = 0
                for xs in xss:
                    for x in xs:
                        s += x
                return s


            def pares(xs: Iterable[tuple[int, int | None]]) -> None:
                for a, b in xs:
                    print(a, b)


            print(junta((1, 'a', 2)))
            print(junta(()))
            print(total([[1, 2], [3]]))
            print(total(([4], (5, 6), range(2))))
            pares([(1, 2), (3, 4)])
            pares(((5, None),))
            pares(enumerate([7, 8]))
        "},
    );
}

/// A `NamedTuple` is an `Iterable[T]` of its fields.
#[test]
fn a_named_tuple_is_an_iterable() {
    same_as_cpython(
        "a_named_tuple_is_an_iterable",
        indoc! {"
            from typing import Iterable, NamedTuple


            class P(NamedTuple):
                x: int
                y: int


            def soma(xs: Iterable[int]) -> int:
                s = 0
                for x in xs:
                    s += x
                return s


            print(soma(P(3, 4)), soma([P(1, 2)[0]]))
        "},
    );
}

/// The names of a pattern take the items of a `NamedTuple` that the
/// checker takes for a tuple of another type, and a tuple that the program
/// sees stops the program.
#[test]
fn an_iterable_of_tuples_that_may_be_named_stops_where_the_program_sees_one() {
    stops_at_the_named_tuple_limit(
        "an_iterable_of_tuples_that_may_be_named_stops_where_the_program_sees_one",
        indoc! {"
            from typing import Iterable, NamedTuple


            class P(NamedTuple):
                x: str
                y: str


            def pares(ps: Iterable[tuple[str, str | None]]) -> None:
                for a, b in ps:
                    print(a, b)
                for t in ps:
                    print(t)


            xs: list[tuple[str, str]] = [P('a', 'b')]
            pares(xs)
        "},
        "a b\n",
        "  File \"{file}\", line 17, in <module>\n    \
             pares(xs)\n    \
             ~~~~~^^^^\n  \
             File \"{file}\", line 12, in pares\n    \
             for t in ps:\n             \
             ^^\n",
    );
}

/// A value of `Iterable[T]` keeps its object in a variable, in a field and
/// in a result, and the program sees the object.
#[test]
fn an_iterable_keeps_its_object() {
    same_as_cpython(
        "an_iterable_keeps_its_object",
        indoc! {"
            from dataclasses import dataclass
            from typing import Iterable


            @dataclass
            class Caixa:
                itens: Iterable[str]


            def repassa(xs: Iterable[int]) -> Iterable[int | str]:
                return xs


            def primeiro(xs: Iterable[int]) -> int:
                for x in xs:
                    if x > 1:
                        break
                else:
                    return -1
                return x


            def tipo(xs: Iterable[int] | None) -> str:
                if xs is None:
                    return 'None'
                if isinstance(xs, list):
                    return 'list ' + str(len(xs))
                return 'outro'


            c = Caixa(['a', 'b'])
            for s in c.itens:
                print(s)
            c.itens = 'xyz'
            print([s.upper() for s in c.itens])
            print(c)
            for i, (a, b) in enumerate(zip(repassa([1, 2]), 'xy')):
                print(i, a, b)
            print(primeiro([0, 1, 5, 7]), primeiro((0, 1)))
            print(tipo([1, 2]), tipo((1,)), tipo(None))
            ys: Iterable[int] = [1]
            ys = (2, 3)
            print(ys)
            ys = range(5, 7)
            print([y for y in ys if y > 5])
        "},
    );
}

/// The iterator of a `dict` inside an `Iterable[T]` raises when the `dict`
/// grows, with the line of the `for` in the traceback.
#[test]
fn an_iterable_raises_as_its_object() {
    same_as_cpython(
        "an_iterable_raises_as_its_object",
        indoc! {"
            from typing import Iterable

            d = {1: 2}


            def cresce(xs: Iterable[int]) -> None:
                for x in xs:
                    d[x + 10] = x


            cresce(d)
        "},
    );
}

#[test]
fn an_iterable_compares_and_shows_its_object() {
    same_as_cpython(
        "an_iterable_compares_and_shows_its_object",
        indoc! {"
            from dataclasses import dataclass
            from typing import Iterable


            @dataclass
            class P:
                x: int


            def mostra(xs: Iterable[object], ys: Iterable[object]) -> None:
                print(xs == ys, xs != ys)
                print(f'{xs}', str(xs), repr(xs))


            vazia: list[int] = []
            mostra(vazia, vazia)
            mostra([1, 2], [1, 2])
            mostra((1, 2), [1, 2])
            mostra((), ())
            mostra([P(1)], [P(1)])
            mostra(range(0), range(0, 0))
            mostra({1: 2}, {1: 2})
            mostra('', '')
            mostra('ab', 'ab')
        "},
    );
}

/// A value of `Sequence[T]` takes a list, a tuple of each kind, a range and a
/// `str`, with `len`, `[]`, a slice, `in`, `index`, `count` and `reversed`.
#[test]
fn a_sequence_takes_each_sequence() {
    same_as_cpython(
        "a_sequence_takes_each_sequence",
        indoc! {"
            from typing import NamedTuple, Sequence


            class P(NamedTuple):
                x: int
                y: int


            def mostra(xs: Sequence[int]) -> None:
                print(len(xs), xs[0], xs[-1], xs[1:], xs[::-1], xs[:1:2])
                print(1 in xs, 5 in xs, 5 not in xs, xs.index(2), xs.count(1))
                print([x for x in xs], [x for x in reversed(xs)])
                if xs:
                    print('cheio')


            mostra([1, 2, 3])
            mostra((1, 2, 1))
            mostra(range(1, 4))
            mostra(P(1, 2))
            t: tuple[int, ...] = (1, 2, 2)
            mostra(t)


            def texto(s: Sequence[str]) -> None:
                print(len(s), s[0], s[-1], s[1:], s[::-1], 'b' in s, 'bc' in s, s.index('b'), s.count('b'))
                print([c for c in reversed(s)])


            texto('abc')
            texto(['a', 'b', 'c'])
            texto(('a', 'b', 'bc'))
        "},
    );
}

/// An argument of `in`, `index` and `count` that the class of the sequence
/// does not take goes over the items, as an `int | None` in a `list[int]`.
#[test]
fn a_sequence_compares_an_argument_of_another_type() {
    same_as_cpython(
        "a_sequence_compares_an_argument_of_another_type",
        indoc! {"
            from typing import Sequence


            def opcional(xs: Sequence[int | None], x: int | None) -> None:
                print(len(xs), xs[0], xs[1:], x in xs, xs.count(x), [y for y in reversed(xs)])
                if x in xs:
                    print(xs.index(x), xs.index(x, 0), xs.index(x, -3, 10))


            def obj(xs: Sequence[object], x: object) -> None:
                print(x in xs, xs.count(x))
                if x in xs:
                    print(xs.index(x))


            def flutua(xs: Sequence[float]) -> None:
                print(xs[0], 1 in xs, 1.0 in xs, xs.count(2), xs[::2])


            def nada(xs: Sequence[int | None]) -> None:
                print(None in xs, xs.count(None))
                if None in xs:
                    print(xs.index(None))


            a: list[int] = [1, 2, 3]
            opcional(a, 2)
            opcional(a, None)
            opcional((1, None, 3), None)
            b: list[int | None] = [None, 1]
            opcional(b, None)
            obj([1, 2], 2.0)
            obj([1, 2], 'a')
            obj((1, 'a'), 'a')
            obj(range(3), 1.0)
            obj(range(3), 5.0)
            obj(range(3), 7)
            obj(range(3), True)
            obj(range(0), True)
            obj('abc', 'b')
            obj(b, None)
            obj((), 1)
            obj([[1], [2]], [2])
            obj([(1, 2)], (1, 2))
            flutua([1.0, 2.0])
            flutua((1.5, 2.0, 3.0))
            nada(a)
            nada(b)
            nada((None, None))
        "},
    );
}

/// A value of `Sequence[T]` keeps its object in a variable, in a field and in
/// a result, and its arguments run in the order of CPython.
#[test]
fn a_sequence_keeps_its_object() {
    same_as_cpython(
        "a_sequence_keeps_its_object",
        indoc! {"
            from dataclasses import dataclass
            from typing import Sequence


            @dataclass
            class Caixa:
                itens: Sequence[str]


            def pares(ps: Sequence[tuple[int, int]]) -> int:
                total = 0
                for a, b in ps:
                    total += a * b
                return total + ps[0][1] + len(ps[1:])


            def matriz(m: Sequence[Sequence[int]]) -> None:
                print(len(m), m[0], m[1][0], [len(l) for l in m], m[-1][::-1])


            def resto(xs: Sequence[int]) -> Sequence[int]:
                return xs[1:]


            def primeiro(xs: Sequence[int | None]) -> int:
                if xs[0] is not None:
                    return xs[0] + 1
                return -1


            def efeito(n: int) -> int:
                print('efeito', n)
                return n


            def lista(n: int) -> Sequence[int]:
                print('lista', n)
                return [n]


            def tipo(xs: Sequence[int]) -> str:
                if isinstance(xs, list):
                    return 'list'
                return 'outro'


            print(pares([(1, 2), (3, 4)]), pares(((1, 2), (3, 4), (5, 6))))
            matriz([[1, 2], [3]])
            matriz(((1,), [2, 3], range(4)))
            r = resto([1, 2, 3])
            print(r, len(r), resto(r), resto((1, 2, 3)), resto(range(3)), resto(resto('a' and [5, 6, 7])))
            print(primeiro([None, 2]), primeiro([4]), primeiro((7, None)))
            print(efeito(1) in lista(2), lista(3)[efeito(0)])
            print(tipo([1]), tipo((1,)), tipo(range(1)), tipo((1, 2)))
            c = Caixa('abc')
            print(c.itens[1], len(c.itens), c, Caixa(['x']).itens == ['x'], c.itens == 'abc')
            xs: Sequence[int] = [3, 4]
            print(xs[1], xs[-2], xs == [3, 4], xs != (3, 4))
            xs = (5, 6, 7)
            print(xs[-1], xs)
        "},
    );
}

/// The truth of a value of `Sequence[T]` is the truth of its object.
#[test]
fn a_sequence_takes_the_truth_of_its_object() {
    same_as_cpython(
        "a_sequence_takes_the_truth_of_its_object",
        indoc! {"
            from typing import Sequence


            def vazio(xs: Sequence[int]) -> None:
                print('cheio' if xs else 'vazio', not xs, bool(xs), len(xs), [x for x in xs], [x for x in reversed(xs)], xs[:], 1 in xs, xs.count(1))


            a: list[int] = []
            vazio(a)
            vazio([1])
            vazio(())
            vazio((1,))
            vazio(range(0))
            vazio(range(2))


            def texto(s: Sequence[str]) -> None:
                print('cheio' if s else 'vazio', len(s), s[:])


            texto('')
            texto('a')
        "},
    );
}

/// The `hash` of a value of `Sequence[T]` is the `hash` of its object, a
/// copy of a tuple that the slice of a fixed tuple makes.
#[test]
fn a_sequence_takes_the_hash_of_a_slice_of_a_tuple() {
    same_as_cpython(
        "a_sequence_takes_the_hash_of_a_slice_of_a_tuple",
        indoc! {"
            from typing import Sequence


            def resto(xs: Sequence[int]) -> Sequence[int]:
                return xs[0:2]


            t = resto((1, 2, 3))
            print({t})
        "},
    );
}

/// `index` of a list raises with the `repr` of the argument.
#[test]
fn a_sequence_raises_as_a_list_in_index() {
    same_as_cpython(
        "a_sequence_raises_as_a_list_in_index",
        indoc! {"
            from typing import Sequence


            def f(xs: Sequence[object], x: object) -> None:
                print(xs.index(x))


            f([1, 2], 'a')
        "},
    );
}

/// `index` of a tuple, of a fixed length or not, and of a range for a
/// `bool`, raise as CPython for an argument outside the sequence.
#[test]
fn a_sequence_raises_as_a_tuple_and_a_range_in_index() {
    for (name, call) in [
        ("fixed", "f((1, 'a'), 2.5)"),
        ("tuple", "t: tuple[int, ...] = (1, 2)\nf(t, 'b')"),
        ("bool", "f(range(2, 5), True)"),
    ] {
        same_as_cpython(
            &format!("a_sequence_raises_as_a_tuple_and_a_range_in_index_{name}"),
            &format!(
                "{}{call}\n",
                indoc! {"
                    from typing import Sequence


                    def f(xs: Sequence[object], x: object) -> None:
                        print(xs.count(x), x in xs)
                        print(xs.index(x))


                "}
            ),
        );
    }
}

/// `in` on a `ValuesView` compares an argument of another type with each
/// value.
#[test]
fn a_values_view_compares_an_argument_of_another_type() {
    same_as_cpython(
        "a_values_view_compares_an_argument_of_another_type",
        indoc! {"
            from typing import ValuesView


            def f(vs: ValuesView[object], x: object) -> None:
                print(x in vs)


            d = {'a': 1, 'b': 2}
            f(d.values(), 2.0)
            f(d.values(), 'a')
            f(d.values(), None)
        "},
    );
}

/// `index` of a range raises as CPython for an argument that is no `int`.
#[test]
fn a_sequence_raises_as_a_range_in_index() {
    same_as_cpython(
        "a_sequence_raises_as_a_range_in_index",
        indoc! {"
            from typing import Sequence


            def f(xs: Sequence[object], x: object) -> None:
                print(xs.index(x))


            f(range(3), 5.0)
        "},
    );
}

/// `index` of a range has a message for an `int` or a `bool` and another for
/// a member of an `IntEnum`.
#[test]
fn index_of_a_range_tells_an_int_from_a_bool_and_a_member() {
    succeeds_as_cpython(
        "index_of_a_range_tells_an_int_from_a_bool_and_a_member",
        indoc! {"
            from typing import Sequence
            from enum import IntEnum


            class E(IntEnum):
                A = 9
                B = 3


            def direct(r: range, x: int) -> None:
                try:
                    print(r.index(x))
                except ValueError as e:
                    print(e)


            def sequence(r: Sequence[int], x: int) -> None:
                try:
                    print(r.index(x))
                except ValueError as e:
                    print(e)


            def anything(r: Sequence[object], x: object) -> None:
                try:
                    print(r.index(x))
                except ValueError as e:
                    print(e)


            def flag() -> bool:
                return True


            for r in (range(2, 5), range(0, 9, 3), range(5, 0, -1), range(0)):
                for x in (3, 7, True, False, E.A, E.B):
                    direct(r, x)
                    sequence(r, x)
                    anything(r, x)
                for y in (3.0, 'a', None):
                    anything(r, y)
            try:
                print(range(2, 5).index(True))
            except ValueError as e:
                print(e)
            try:
                print(range(2, 5).index(flag()))
            except ValueError as e:
                print(e)
            try:
                print(range(2, 5).index(E.A))
            except ValueError as e:
                print(e)
            print(range(2, 5).index(E.B), range(2, 5).index(4))
        "},
    );
}

/// `index` of a range takes no start.
#[test]
fn a_sequence_raises_as_a_range_with_a_start() {
    same_as_cpython(
        "a_sequence_raises_as_a_range_with_a_start",
        indoc! {"
            from typing import Sequence


            def f(xs: Sequence[object], x: object) -> None:
                print(xs.index(x, 1))


            f(range(3), 1)
        "},
    );
}

/// `index` of a `str` takes a `str` alone.
#[test]
fn a_sequence_raises_as_a_str_in_index() {
    same_as_cpython(
        "a_sequence_raises_as_a_str_in_index",
        indoc! {"
            from typing import Sequence


            def f(xs: Sequence[object], x: object) -> None:
                print(xs.index(x))


            f('abc', None)
        "},
    );
}

/// `in` of a `str` takes a `str` alone.
#[test]
fn a_sequence_raises_as_a_str_in_contains() {
    same_as_cpython(
        "a_sequence_raises_as_a_str_in_contains",
        indoc! {"
            from typing import Sequence


            def f(xs: Sequence[object], x: object) -> None:
                print(x in xs)


            f('abc', 1)
        "},
    );
}

/// An item out of a tuple raises `IndexError` with the line of the item.
#[test]
fn a_sequence_raises_as_a_tuple_in_an_item() {
    same_as_cpython(
        "a_sequence_raises_as_a_tuple_in_an_item",
        indoc! {"
            from typing import Sequence


            def f(xs: Sequence[object], x: object) -> None:
                print(xs[5])


            f((1, 2), 1)
        "},
    );
}

#[test]
fn a_sequence_of_tuples_that_may_be_named_stops_the_program() {
    stops_at_the_named_tuple_limit(
        "a_sequence_of_tuples_that_may_be_named_stops_the_program",
        indoc! {"
            from typing import NamedTuple, Sequence


            class P(NamedTuple):
                x: str
                y: str


            def f(ps: Sequence[tuple[str, str | None]]) -> None:
                print(ps[0])


            xs: list[tuple[str, str]] = [P('a', 'b')]
            f(xs)
        "},
        "",
        "  File \"{file}\", line 14, in <module>\n    \
             f(xs)\n    \
             ~^^^^\n  \
             File \"{file}\", line 10, in f\n    \
             print(ps[0])\n          \
             ~~^^^\n",
    );
}

/// A nested pattern of a `for` takes the items of a `NamedTuple` where
/// the type is a tuple of another type, at each level of the pattern.
#[test]
fn a_nested_pattern_takes_the_items_of_a_named_tuple() {
    same_as_cpython(
        "a_nested_pattern_takes_the_items_of_a_named_tuple",
        indoc! {"
            from typing import NamedTuple


            class P(NamedTuple):
                a: int
                b: str


            class Q(NamedTuple):
                p: P
                n: int


            def f(d: dict[str, tuple[int, str]]) -> None:
                for k, (a, b) in d.items():
                    print(k, a, b)
                for i, (k, (a, b)) in enumerate(d.items()):
                    print(i, k, a, b)


            def g(qs: list[tuple[tuple[int, str], int]]) -> None:
                for (a, b), n in qs:
                    print(a, b, n)
                for i, ((a, b), n) in enumerate(qs):
                    print(i, a, b, n)
                for t, n in qs:
                    print(t, n)


            f({'x': P(1, 'um'), 'y': (2, 'dois')})
            g([Q(P(1, 'um'), 3), ((2, 'dois'), 4)])
        "},
    );
}

#[test]
fn in_takes_the_items_of_an_iterator_up_to_the_one_it_finds() {
    same_as_cpython(
        "in_takes_the_items_of_an_iterator_up_to_the_one_it_finds",
        indoc! {"
            class K:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __eq__(self, other: object) -> bool:
                    print('eq', self.n, isinstance(other, K))
                    return isinstance(other, K) and self.n == other.n

            def seen(x: int) -> int:
                print('seen', x)
                return x

            xs = map(seen, [1, 2, 3, 4])
            print(2 in xs, list(xs))
            print(5 in map(seen, [1]), 1.0 in map(seen, [1]), None in reversed([1]))
            ks = [K(1), K(2)]
            print(K(2) in reversed(ks), ks[1] in filter(None, ks), K(3) in filter(None, ks))
            print('b' in reversed('abc'), (1, 'b') in enumerate('ab'), (1, 2) in zip([1], [2.0]))
            d = {'a': 1, 'b': 2}
            print('a' in reversed(d), 3 not in reversed(d.values()), 3 in reversed(range(4)))
        "},
    );
}

/// A `range` whose items fit in an `int` gives them all, though a value
/// that CPython computes on the way may not fit.
#[test]
fn a_range_near_the_int_limit_gives_its_items() {
    same_as_cpython(
        "a_range_near_the_int_limit_gives_its_items",
        indoc! {"
            r: range = range(-1, 1073741823, 2)
            print(len(r), r[0], r[-1], r[536870911], 1073741821 in r, 1073741822 in r)
            print(r.index(1073741821), r[-2:], r[::-1][0])
            s: range = range(0, -1, -1073741824)
            print(len(s), list(s), list(reversed(s)))
            t: range = range(1073741820, 1073741823, 2)
            for i in t:
                print(i)
            print(list(t), list(reversed(range(-1073741824, -1073741820, 2))))
            u: range = range(1073741823, -1073741824, -1073741823)
            print(len(u), list(u), list(reversed(u)), u.index(-1073741823))
            print(list(reversed(range(-1073741824, -1073741824))))
            for i in reversed(range(1073741823, 1073741823, -1)):
                print(i)
        "},
    );
}

#[test]
fn enumerate_takes_a_start_of_any_size() {
    same_as_cpython(
        "enumerate_takes_a_start_of_any_size",
        indoc! {"
            names: list[str] = ['a']
            for i, x in enumerate(names, 1073741823):
                print(i, x)
            print(list(enumerate(['b', 'c'], 1073741822)))
            for start in [1073741822, -1073741826, 2**63 - 2, 10**30, True]:
                for i, x in enumerate(['b', 'c', 'd'], start=start):
                    print(i, x)
                it = enumerate(['b', 'c', 'd'], start)
                print(next(it), next(it))
        "},
    );
}

/// An exception while `list`, `sorted` or `join` takes the items of an
/// iterator has the site of the whole call, as in CPython.
#[test]
fn an_exception_while_a_call_takes_the_items_has_the_site_of_the_call() {
    for (i, line) in [
        "print(list(map(lambda s: int(s), ['1', 'x'])))",
        "print(sorted(map(lambda s: int(s), ['1', 'x'])))",
        "print(''.join(map(lambda s: str(int(s)), ['1', 'x'])))",
    ]
    .into_iter()
    .enumerate()
    {
        same_as_cpython(
            &format!("an_exception_while_a_call_takes_the_items_has_the_site_of_the_call_{i}"),
            &formatdoc! {"
                def f() -> None:
                    {line}


                f()
            "},
        );
    }
}

#[test]
fn next_gives_the_next_item_of_an_iterator() {
    same_as_cpython(
        "next_gives_the_next_item_of_an_iterator",
        indoc! {"
            def twice(x: int) -> int:
                return 2 * x


            def odd(x: int) -> bool:
                return x % 2 == 1


            e = enumerate('ab', 5)
            print(next(e), next(e), next(e, None), next(e, 'end'))
            z = zip([1, 2], 'xyz')
            print(next(z), next(z), next(z, (0, '')))
            m = map(twice, [1, 2])
            print(next(m), next(m, -1), next(m, -1))
            f = filter(odd, range(5))
            print(next(f), next(f), next(f, None))
            t = filter(None, [0, 3, 0])
            print(next(t), next(t, 1.5))
            w = map(twice, range(3))
            print(next(w), list(w), next(w, 'none'))
            it = enumerate([1])
            next(it)
            try:
                next(it)
            except StopIteration as stop:
                print(repr(stop))
            p: tuple[int, int] | None = next(enumerate([7]), None)
            print(p)
            next(m)
        "},
    );
}

/// The `next` of an iterator that holds another one lets out a
/// `StopIteration` of the function of a `map` or of the test of a
/// `filter`, which ends a `for` and a `next` with a default.
#[test]
fn next_lets_out_the_stop_iteration_of_a_function() {
    for (name, call) in [
        ("map", "next(map(half, [1, 3]))"),
        ("enumerate", "next(enumerate(map(half, [3])))"),
        ("zip", "next(zip([1], map(half, [3])))"),
        ("filter", "next(filter(None, map(half, [1, 3])))"),
        ("test", "next(filter(stop, [1, 2]))"),
        ("truth", "next(filter(None, [Truth()]))"),
        (
            "strict",
            "next(zip(map(half, [3]), [1], strict=True), 'end')",
        ),
    ] {
        same_as_cpython(
            &format!("next_lets_out_the_stop_iteration_of_a_function_{name}"),
            &formatdoc! {"
                def half(x: int) -> int:
                    if x == 3:
                        raise StopIteration('three')
                    return x // 2


                def stop(x: int) -> bool:
                    if x == 2:
                        raise StopIteration(x)
                    return False


                class Truth:
                    def __bool__(self) -> bool:
                        raise StopIteration('truth')


                print(next(map(half, [3]), 'default'))
                print(next(enumerate(map(half, [3])), 'default'))
                print(list(enumerate(map(half, [1, 3]))))
                print(list(zip(map(half, [1, 3]), [1, 2])))
                print(list(zip([1, 2], map(half, [1, 3]), strict=True)))
                print({call})
            "},
        );
    }
}

#[test]
fn next_over_a_strict_zip_raises_at_an_argument_of_another_length() {
    for (name, call) in [
        ("longer", "next(z)\nnext(z)"),
        ("shorter", "next(z)\nnext(z)\nnext(z)"),
        (
            "end",
            "next(zip([1], 'a', strict=True))\nprint(next(z, None))",
        ),
    ] {
        same_as_cpython(
            &format!("next_over_a_strict_zip_raises_at_an_argument_of_another_length_{name}"),
            &formatdoc! {"
                z = zip([1], 'ab', [1.5, 2.5, 3.5], strict=True)
                try:
                    next(z)
                    next(z)
                except ValueError as e:
                    print(repr(e), e.__context__)
                z = zip([1, 2, 3], 'ab', strict=True)
                {call}
            "},
        );
    }
}

/// PEP 479 turns the `StopIteration` of `next` in a generator expression
/// into `RuntimeError`, but a list comprehension lets it out.
#[test]
fn next_in_a_generator_raises_runtime_error_at_the_end() {
    for (name, source) in [
        (
            "generator",
            "e = enumerate('ab')\nprint(sum(next(e)[0] for _ in range(3)))\n",
        ),
        (
            "comprehension",
            "e = enumerate('ab')\nprint([next(e) for _ in range(3)])\n",
        ),
    ] {
        same_as_cpython(
            &format!("next_in_a_generator_raises_runtime_error_at_the_end_{name}"),
            source,
        );
    }
}

#[test]
fn iter_gives_an_iterator_of_any_iterable() {
    same_as_cpython(
        "iter_gives_an_iterator_of_any_iterable",
        indoc! {"
            from typing import Iterable, Iterator


            def items(xs: Iterable[int]) -> list[int]:
                return list(iter(xs))


            def same(it: Iterator[str]) -> bool:
                return iter(it) is it


            xs = [1, 2, 3]
            d = {'a': 1, 'b': 2}
            print(list(iter(xs)), list(iter('ab')), list(iter(d)), sorted(iter({3, 1})))
            print(sum(iter(range(4))), tuple(iter((1, 'a'))), list(iter(d.items())))
            for x in iter(xs):
                print(x)
            it = iter(xs)
            print(type(it), type(iter('a')), type(iter(d)), type(iter(range(2))))
            print(iter(it) is it, iter(xs) is iter(xs), list(it), list(it))
            e = enumerate('ab')
            print(iter(e) is e, list(iter(e)))
            print(items(xs), items(range(2)), items({5: 'a'}), items(iter([7, 8])))
            print(same(iter('ab')), same(iter(['x'])), same(map(str, xs)))
            print(repr(iter(xs))[:20], repr(iter(range(1)))[:21])
        "},
    );
}

#[test]
fn next_gives_the_next_item_of_a_uniform_iterator() {
    same_as_cpython(
        "next_gives_the_next_item_of_a_uniform_iterator",
        indoc! {"
            from typing import Iterator


            def half(x: int) -> int:
                if x == 3:
                    raise StopIteration('three')
                return x // 2


            def first(it: Iterator[tuple[int, str]]) -> tuple[int, str] | None:
                return next(it, None)


            def two(it: Iterator[int]) -> list[int]:
                return [next(it), next(it, -1)]


            it = iter([1, 2])
            print(next(it), next(it), next(it, 'end'), next(it, None))
            d = {'a': 1, 'b': 2}
            keys = iter(d)
            print(next(keys), next(keys), next(keys, 0.5))
            print(first(enumerate('xy')), first(iter([(1, 'a')])), first(iter([])))
            print(two(iter([4, 5, 6])), two(map(half, [1, 3])), two(iter(range(1))))
            s = iter('ab')
            print(next(s) + next(s))
            try:
                next(s)
            except StopIteration as e:
                print('stop', repr(e))
            try:
                print(next(s, 'x'))
                raise ValueError('after')
            except ValueError as e:
                print(repr(e), e.__context__)
            m: Iterator[int] = map(half, [3])
            next(m)
        "},
    );
}

/// `next` with a default lets out an exception other than
/// `StopIteration`, with the frames of CPython.
#[test]
fn next_with_a_default_lets_out_another_exception() {
    same_as_cpython(
        "next_with_a_default_lets_out_another_exception",
        indoc! {"
            from typing import Iterator


            def bad(x: int) -> int:
                if x == 2:
                    raise ValueError(x)
                return x


            def take(it: Iterator[int]) -> int | None:
                return next(it, None)


            m = map(bad, [1, 2])
            print(take(m))
            print(take(m))
        "},
    );
}

/// `in` on an `Iterable` or an `Iterator` calls the `__contains__` of the
/// value, or goes over its items, which may use up an iterator.
#[test]
fn in_takes_any_iterable() {
    same_as_cpython(
        "in_takes_any_iterable",
        indoc! {"
            from typing import Iterable, Iterator


            def has(xs: Iterable[str], x: str) -> bool:
                return x in xs


            def has_int(xs: Iterator[int], x: int) -> bool:
                return x in xs


            def has_object(xs: Iterable[object], x: object) -> bool:
                return x in xs


            def has_number(xs: Iterable[int], x: int) -> bool:
                return x in xs


            def numbers(n: int) -> Iterator[int]:
                for i in range(n):
                    yield i


            def duplicates_removed(it: Iterable[str], already_seen: Iterable[str] = ()) -> list[str]:
                lst = []
                seen = set()
                for i in it:
                    if i in seen or i in already_seen:
                        continue
                    lst.append(i)
                    seen.add(i)
                return lst


            words = {'a', 'b'}
            print(has(['a', 'b'], 'b'), has(('a',), 'b'), has('xaby', 'ab'), has('xaby', 'ba'))
            print(has({'a': 1}, 'a'), has(words, 'b'), has(frozenset(['c']), 'c'))
            gen = (w for w in ['p', 'q', 'r', 's'])
            print(has(gen, 'q'), list(gen))
            it = numbers(6)
            print(has_int(it, 2), list(it), has_int(iter([1, 2]), 5))
            d = {'k': 1, 'j': 2}
            print(has_object(d.items(), ('k', 1)), has_object(d.items(), ('k', 2)))
            print(has_object(d.items(), 3), has_object(d.items(), ('k', 1, 0)))
            print(has_object([1, 'a'], 'a'), has_object(words, 3), has_object(range(4), 2))
            print(duplicates_removed(['a', 'b', 'a', 'c'], ['c']))
            print(duplicates_removed(['x', 'y', 'x']))
            print(has_number([1, 2], 2), has_number({3}, 3), has_number(range(2), 5))
        "},
    );
}

#[test]
fn in_calls_the_contains_of_an_enum_class() {
    same_as_cpython(
        "in_calls_the_contains_of_an_enum_class",
        indoc! {"
            from enum import Enum, Flag
            from typing import Iterable


            class Color(Enum):
                RED = 1
                BLUE = 2


            class Perm(Flag):
                R = 1
                W = 2


            def has(xs: Iterable[object], x: object) -> bool:
                return x in xs


            print(has(Color, 1), has(Color, 3), has(Color, Color.RED), has(Color, 'RED'))
            print(has(Perm, 1), has(Perm, 3), has(Perm, 4), has(Perm, Perm.R | Perm.W))
        "},
    );
}

/// `Flag.__contains__` compares the bits, also through an `Iterable`, and
/// refuses a value of another class.
#[test]
fn in_calls_the_contains_of_a_flag() {
    succeeds_as_cpython(
        "in_calls_the_contains_of_a_flag",
        indoc! {"
            from enum import Flag, IntFlag
            from typing import Iterable


            class F(Flag):
                A = 1
                B = 2


            class P(IntFlag):
                R = 4
                X = 1


            def has(xs: Iterable[object], x: object) -> None:
                try:
                    print(x in xs, x not in xs)
                except TypeError as e:
                    print(e)


            def typed(xs: Iterable[F], x: F) -> bool:
                return x in xs


            def ints(xs: Iterable[int], x: int) -> None:
                try:
                    print(x in xs)
                except TypeError as e:
                    print(e)


            def generic[T](xs: Iterable[T], x: T) -> bool:
                return x in xs


            both = F.A | F.B
            for f in [F.A, F.B, both, F(0)]:
                has(both, f)
                has(F.A, f)
                has(F(0), f)
                print(typed(both, f), typed([F.A], f), generic(both, f))
            for x in [1, None, 'a', P.R, (1, 2), [1], 1.5]:
                has(F.A, x)
            has(P.R, 4)
            has(P.R, P.R)
            for n in [P.X, P.R | P.X, P(0), 4, True]:
                ints(P.R | P.X, n)
            ints([4], P.R)
        "},
    );
}
