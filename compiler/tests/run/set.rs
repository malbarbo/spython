//! The values of `set`.

use indoc::indoc;

use super::{same_as_cpython, stops_at_the_int_limit, succeeds_as_cpython, unsupported};

/// The table grows and keeps the slots of the removed items as CPython
/// does, so `len` and `in` agree after many changes.
#[test]
fn a_set_takes_and_loses_items() {
    same_as_cpython(
        "a_set_takes_and_loses_items",
        indoc! {"
            def conta(s: set[int], n: int) -> int:
                total = 0
                for i in range(n):
                    if i in s:
                        total += 1
                return total

            s = {1, 2, 3, 2, 1}
            print(len(s), 2 in s, 4 in s, 4 not in s)
            s.add(4)
            s.add(4)
            s.remove(1)
            s.discard(1)
            s.discard(10)
            print(len(s), 1 in s, 4 in s)
            vazio: set[int] = set()
            print(len(vazio), 0 in vazio)
            for i in range(2000):
                vazio.add(i * 7)
            for i in range(0, 2000, 3):
                vazio.remove(i * 7)
            for i in range(100):
                vazio.add(-i)
            print(len(vazio), conta(vazio, 14000))
            vazio.clear()
            print(len(vazio), 7 in vazio)
            vazio.add(7)
            print(len(vazio), 7 in vazio)
        "},
    );
}

#[test]
fn a_set_of_str_float_and_bool_runs() {
    same_as_cpython(
        "a_set_of_str_float_and_bool_runs",
        indoc! {"
            nomes = {'ana', 'bia', 'caio', 'ana'}
            print(len(nomes), 'bia' in nomes, 'davi' in nomes)
            for i in range(500):
                nomes.add('n' + str(i))
            for i in range(0, 500, 2):
                nomes.discard('n' + str(i))
            print(len(nomes), 'n3' in nomes, 'n4' in nomes)
            xs = {1.5, 2.0, -0.0}
            print(len(xs), 0.0 in xs, 2.0 in xs, 2.5 in xs)
            bs = {True, False, True}
            print(len(bs), True in bs)
            xs.add(0.0)
            xs.add(-1.5)
            print(len(xs), -1.5 in xs)
        "},
    );
}

/// The item of the `set` is on the left of `==`, and `in`, `add` and
/// `remove` compare an item with the same `hash` alone.
#[test]
fn a_set_compares_items_as_cpython_does() {
    same_as_cpython(
        "a_set_compares_items_as_cpython_does",
        indoc! {"
            class Chave:
                nome: str
                h: int

                def __init__(self, nome: str, h: int) -> None:
                    self.nome = nome
                    self.h = h

                def __eq__(self, other: object) -> bool:
                    if not isinstance(other, Chave):
                        return False
                    print('eq', self.nome, other.nome)
                    return self.h == other.h

                def __hash__(self) -> int:
                    print('hash', self.nome)
                    return self.h % 3

            a = Chave('a', 1)
            s = {a, Chave('b', 4), Chave('c', 7)}
            print(len(s))
            print(Chave('d', 4) in s)
            s.add(Chave('e', 7))
            s.remove(Chave('f', 1))
            print(len(s), a in s)
        "},
    );
}

#[test]
fn a_remove_of_a_missing_item_raises_key_error() {
    same_as_cpython(
        "a_remove_of_a_missing_item_raises_key_error",
        indoc! {"
            s = {'a', 'b'}
            s.remove('a')
            s.remove(\"it's\")
        "},
    );
}

/// As `SET_UPDATE` and `SET_ADD` do, the items before the first starred
/// one make the `set`, and the rest go in in order, so the first of two
/// equal keys stays.
#[test]
fn a_set_display_takes_the_items_of_a_starred_iterable() {
    same_as_cpython(
        "a_set_display_takes_the_items_of_a_starred_iterable",
        indoc! {"
            class K:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __hash__(self) -> int:
                    print('hash', self.n)
                    return self.n

                def __eq__(self, other: object) -> bool:
                    print('eq', self.n)
                    return isinstance(other, K) and other.n == self.n


            def k(n: int, tag: str) -> K:
                print('k', n, tag)
                return K(n)


            xs = [3, 1, 2]
            print(sorted({*xs, 9}), sorted({0, *xs, *range(5)}), sorted({*{4: 1}, *{5, 6}}))
            print(sorted({*frozenset([7]), *'ab'}))
            u: set[int | str] = {*xs}
            u.add('a')
            print(len(u), 1 in {*xs}, {*xs} == {1, 2, 3})
            for i in sorted({*xs}):
                print(i)
            r = {k(1, 'a'), k(2, 'a'), *[k(3, 'a'), k(1, 'b')], k(4, 'a'), k(2, 'b')}
            print(len(r))
        "},
    );
}

/// A starred value of a union puts its items in as `update` does for each
/// of its types.
#[test]
fn a_set_display_takes_the_items_of_a_starred_union() {
    same_as_cpython(
        "a_set_display_takes_the_items_of_a_starred_union",
        indoc! {"
            def f(c: bool) -> list[int] | set[int]:
                if c:
                    return [3, 1, 3]
                return {5, 6}


            for c in [True, False]:
                u = f(c)
                print(sorted({0, *u, 7}))
        "},
    );
}

/// A display of more than 30 items puts each item in right after it runs,
/// as CPython does past `STACK_USE_GUIDELINE`.
#[test]
fn a_long_set_display_puts_each_item_in_after_it_runs() {
    same_as_cpython(
        "a_long_set_display_puts_each_item_in_after_it_runs",
        indoc! {"
            class K:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __hash__(self) -> int:
                    print('hash', self.n)
                    return self.n

                def __eq__(self, other: object) -> bool:
                    print('eq', self.n)
                    return isinstance(other, K) and other.n == self.n


            def k(n: int) -> K:
                print('k', n)
                return K(n)


            a = {
                k(0), k(1), k(2), k(3), k(4), k(5), k(6), k(7), k(8), k(9), k(10), k(11), k(12),
                k(13), k(14), k(15), k(16), k(17), k(18), k(19), k(20), k(21), k(22), k(23),
                k(24), k(25), k(26), k(27), k(28), k(0),
            }
            b = {
                k(0), k(1), k(2), k(3), k(4), k(5), k(6), k(7), k(8), k(9), k(10), k(11), k(12),
                k(13), k(14), k(15), k(16), k(17), k(18), k(19), k(20), k(21), k(22), k(23),
                k(24), k(25), k(26), k(27), k(28), k(29), k(0),
            }
            c = {
                k(0), k(1), k(2), k(3), k(4), k(5), k(6), k(7), k(8), k(9), k(10), k(11), k(12),
                k(13), k(14), k(15), k(16), k(17), k(18), k(19), k(20), k(21), k(22), k(23),
                k(24), k(25), k(26), k(27), k(28), k(29), k(0), *[k(1)],
            }
            print(len(a), len(b), len(c))
        "},
    );
}

/// A long display of items whose `hash` calls no method puts them in all
/// at once, since no one can see the order.
#[test]
fn a_long_set_display_of_ints_gives_the_set_of_cpython() {
    same_as_cpython(
        "a_long_set_display_of_ints_gives_the_set_of_cpython",
        indoc! {"
            def k(n: int) -> int:
                return n * 37


            a = {
                k(0), k(1), k(2), k(3), k(4), k(5), k(6), k(7), k(8), k(9), k(10), k(11), k(12),
                k(13), k(14), k(15), k(16), k(17), k(18), k(19), k(20), k(21), k(22), k(23),
                k(24), k(25), k(26), k(27), k(28), k(29), k(0), k(64), k(1),
            }
            print(len(a), list(a))
        "},
    );
}

/// A comparison that removes the item of the slot or moves the items to
/// a new table starts the search again, as `set_lookkey` and
/// `set_add_entry` do.
#[test]
fn a_comparison_that_changes_the_set_starts_the_search_again() {
    same_as_cpython(
        "a_comparison_that_changes_the_set_starts_the_search_again",
        indoc! {"
            class K:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __eq__(self, other: object) -> bool:
                    if not isinstance(other, K):
                        return False
                    if acao[0] == 1:
                        acao[0] = 0
                        print('remove', self.n)
                        s.discard(self)
                    elif acao[0] == 2:
                        acao[0] = 0
                        print('cresce', self.n)
                        for i in range(10):
                            s.add(K(100 + i))
                    return self.n == other.n

                def __hash__(self) -> int:
                    return self.n % 2

            acao = [0]
            s: set[K] = set()
            a = K(1)
            b = K(3)
            c = K(5)
            s.add(a)
            s.add(b)
            s.add(c)
            acao[0] = 1
            print(K(7) in s, len(s), a in s)
            s.add(a)
            acao[0] = 1
            s.add(K(9))
            print(len(s), a in s)
            acao[0] = 2
            print(K(3) in s, len(s))
            acao[0] = 2
            s.add(K(11))
            print(len(s))
            acao[0] = 1
            s.remove(K(5))
            print(len(s), c in s)
        "},
    );
}

#[test]
fn print_writes_a_set_as_cpython_does() {
    same_as_cpython(
        "print_writes_a_set_as_cpython_does",
        indoc! {"
            vazio: set[int] = set()
            print(vazio, repr(vazio), str(vazio))
            s = {3, 1, 2, -5, 100, 8}
            print(s)
            nomes: set[str] = set()
            for nome in ['ana', \"it's\", 'bia', 'caio', 'davi', 'eva']:
                nomes.add(nome)
            print(nomes, repr(nomes) == str(nomes))
            for i in range(30):
                nomes.add('n' + str(i))
            nomes.discard('ana')
            print(nomes)
            print([{1.5, -0.0}], {'k': {True}})
            xs: set[int | str | None] = {1, 'a', None}
            print(xs)
        "},
    );
}

/// A `set` inside its own `repr` is `set(...)`, through an item whose
/// `repr` writes the `set`.
#[test]
fn a_set_inside_its_own_repr_is_written_with_dots() {
    same_as_cpython(
        "a_set_inside_its_own_repr_is_written_with_dots",
        indoc! {"
            class N:
                def __eq__(self, other: object) -> bool:
                    return isinstance(other, N)

                def __hash__(self) -> int:
                    return 1

                def __repr__(self) -> str:
                    return 'N' + repr(s)

            s: set[N] = set()
            s.add(N())
            print(s)
        "},
    );
}

#[test]
fn a_for_over_a_set_takes_the_items_in_the_order_of_cpython() {
    same_as_cpython(
        "a_for_over_a_set_takes_the_items_in_the_order_of_cpython",
        indoc! {"
            def soma(s: set[int]) -> int:
                total = 0
                for x in s:
                    total += x
                return total

            s: set[int] = set()
            for x in [5, 3, 40, -2, 17]:
                s.add(x)
            for x in s:
                print(x)
            print(soma(s))
            nomes: set[str] = set()
            for i in range(40):
                nomes.add('n' + str(i * 3))
            for i in range(10):
                nomes.discard('n' + str(i * 6))
            ordem = []
            for nome in nomes:
                ordem.append(nome)
            print(ordem)
            for x in s:
                if x > 10:
                    print('achou', x)
                    break
            else:
                print('nada')
            for x in {1, 2}:
                for y in {1, 2}:
                    print(x, y)
            else:
                print('fim')
            vazio: set[float] = set()
            for v in vazio:
                print(v)
        "},
    );
}

/// The loop sees each slot in order, so an item that the body puts in a
/// later slot comes in the loop when the size stays.
#[test]
fn a_for_over_a_set_that_keeps_its_size_goes_on() {
    same_as_cpython(
        "a_for_over_a_set_that_keeps_its_size_goes_on",
        indoc! {"
            s: set[int] = {1, 2, 3}
            for x in s:
                print(x)
                if x < 6:
                    s.discard(x)
                    s.add(x + 3)
            print(s)
        "},
    );
}

#[test]
fn a_for_over_a_set_that_changes_size_raises_runtime_error() {
    same_as_cpython(
        "a_for_over_a_set_that_changes_size_raises_runtime_error",
        indoc! {"
            s: set[int] = {1, 2, 3}
            for x in s:
                print(x)
                s.add(x + 10)
        "},
    );
}

/// A copy of a `set` after removals puts the items in a new table, in the
/// order of the slots, so it may come out in another order.
#[test]
fn copy_and_set_of_a_set_give_a_new_set() {
    same_as_cpython(
        "copy_and_set_of_a_set_give_a_new_set",
        indoc! {"
            s: set[str] = set()
            for i in range(20):
                s.add('k' + str(i))
            for i in range(0, 20, 3):
                s.remove('k' + str(i))
            t = s.copy()
            u = set(s)
            print(s)
            print(t)
            print(u)
            t.add('novo')
            print(len(s), len(t), len(u), 'novo' in s)
            vazio: set[int] = set()
            print(vazio.copy(), set(vazio))
        "},
    );
}

#[test]
fn a_set_of_a_list_takes_its_items_in_order() {
    same_as_cpython(
        "a_set_of_a_list_takes_its_items_in_order",
        indoc! {"
            xs = [3, 1, 3, 2, 17, 9, 1, 25]
            print(set(xs))
            nomes = ['bia', 'ana', 'bia', 'caio', 'davi', 'eva', 'ana']
            s = set(nomes)
            print(s, len(s))
            vazia: list[str] = []
            print(set(vazia))
            notas: list[float] = [7.5, 2.0, 7.5, -0.0, 0.0]
            print(set(notas))
        "},
    );
}

#[test]
fn the_union_of_sets_runs_as_cpython_does() {
    same_as_cpython(
        "the_union_of_sets_runs_as_cpython_does",
        indoc! {"
            a: set[str] = set()
            b: set[str] = set()
            for i in range(12):
                a.add('a' + str(i))
                b.add('b' + str(i * 2))
                b.add('a' + str(i * 3))
            print(a | b)
            print(b | a)
            print(a | a)
            c = a
            a |= b
            print(len(a), len(c))
            c |= c
            print(len(c))
            vazio: set[str] = set()
            print(vazio | vazio, len(vazio | b))
        "},
    );
}

/// A class of the program may define `|` too.
#[test]
fn a_class_defines_or_and_its_reflected_method() {
    same_as_cpython(
        "a_class_defines_or_and_its_reflected_method",
        indoc! {"
            class Bits:
                v: int

                def __init__(self, v: int) -> None:
                    self.v = v

                def __or__(self, other: 'Bits') -> 'Bits':
                    print('or', self.v, other.v)
                    return Bits(self.v + other.v)

                def __ior__(self, other: 'Bits') -> 'Bits':
                    print('ior', self.v, other.v)
                    self.v = self.v * other.v
                    return self

            a = Bits(2)
            b = Bits(3)
            print((a | b).v)
            a |= b
            print(a.v)
        "},
    );
}

#[test]
fn the_intersection_and_the_differences_of_sets_run_as_cpython_does() {
    same_as_cpython(
        "the_intersection_and_the_differences_of_sets_run_as_cpython_does",
        indoc! {"
            def faz(n: int, m: int, passo: int) -> set[str]:
                s: set[str] = set()
                for i in range(n, m, passo):
                    s.add('x' + str(i))
                return s

            a = faz(0, 30, 1)
            b = faz(10, 60, 2)
            pequeno = faz(5, 8, 1)
            grande = faz(0, 400, 1)
            def mostra(x: set[str], y: set[str]) -> None:
                print(x & y)
                print(x - y)
                print(x ^ y)

            mostra(a, b)
            mostra(b, a)
            mostra(a, pequeno)
            mostra(pequeno, grande)
            mostra(grande, pequeno)
            mostra(a, a)
        "},
    );
}

/// The augmented assignments change the `set` itself, and a `set` with
/// itself on the right loses its items or keeps them, as in CPython.
#[test]
fn the_augmented_operators_of_sets_change_the_set() {
    same_as_cpython(
        "the_augmented_operators_of_sets_change_the_set",
        indoc! {"
            def faz(n: int, m: int) -> set[int]:
                s: set[int] = set()
                for i in range(n, m):
                    s.add(i * 37 % 101)
                return s

            a = faz(0, 40)
            b = a
            a &= faz(20, 90)
            print(a, len(b))
            a -= faz(0, 5)
            print(a, len(b))
            a ^= faz(30, 50)
            print(a, len(b))
            a -= faz(0, 900)
            print(a, len(b))
            c = faz(0, 10)
            c ^= c
            print(c)
            c = faz(0, 10)
            c &= c
            print(c)
            c -= c
            print(c)
        "},
    );
}

#[test]
fn the_comparisons_of_sets_run_as_cpython_does() {
    same_as_cpython(
        "the_comparisons_of_sets_run_as_cpython_does",
        indoc! {"
            def faz(xs: list[str]) -> set[str]:
                s: set[str] = set()
                for x in xs:
                    s.add(x)
                return s

            a = faz(['a', 'b'])
            b = faz(['b', 'a', 'c'])
            c = faz(['c', 'b', 'a'])
            vazio: set[str] = set()
            def compara(x: set[str], y: set[str]) -> None:
                print(x == y, x != y, x < y, x <= y, x > y, x >= y)

            compara(a, b)
            compara(b, a)
            compara(b, c)
            compara(a, a)
            compara(vazio, a)
            compara(a, vazio)
            print(a < b < c, a <= b <= c)
            o: object = a
            print(o == a, a == o, o == b, o == 1)
            print({1, 2} == {2, 1}, {1.5} == {1.5}, {True} == {False})
        "},
    );
}

/// A `set` and a `frozenset` held as values of a union compare as
/// subsets, as `sorted` and `max` find them.
#[test]
fn a_set_and_a_frozenset_of_a_union_compare_as_subsets() {
    same_as_cpython(
        "a_set_and_a_frozenset_of_a_union_compare_as_subsets",
        indoc! {"
            xs: list[set[int] | frozenset[int]] = [frozenset([1, 2]), {1}, frozenset([1]), {1, 2, 3}]
            print(sorted(xs))
            a = xs[0]
            b = xs[1]
            print(a < b, b < a, a <= b, b >= a, a > b)
            ys: list[frozenset[int] | set[int]] = [{1}, frozenset([1]), {2}]
            print(max(ys), min(ys))
        "},
    );
}

/// The item of the `set` on the left is on the left of `==` when a
/// comparison of `set`s looks for it in the other one.
#[test]
fn the_comparison_of_sets_compares_items_as_cpython_does() {
    same_as_cpython(
        "the_comparison_of_sets_compares_items_as_cpython_does",
        indoc! {"
            class K:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __eq__(self, other: object) -> bool:
                    if not isinstance(other, K):
                        return False
                    print('eq', self.n, other.n)
                    return self.n % 10 == other.n % 10

                def __hash__(self) -> int:
                    return self.n % 10

            a: set[K] = set()
            b: set[K] = set()
            for i in range(4):
                a.add(K(i))
                b.add(K(i + 10))
            print(a == b)
            print(a <= b)
            print(len(a & b), len(a - b), len(a ^ b), len(a | b))
        "},
    );
}

#[test]
fn sets_of_two_types_compare_their_items() {
    same_as_cpython(
        "sets_of_two_types_compare_their_items",
        indoc! {"
            def f(a: set[int], b: set[str]) -> bool:
                return a == b


            def same(x: object, y: object) -> bool:
                return x == y


            print(f({1}, {'1'}), {1, 2} == {1.0, 2.0}, {1} == {True}, {1, 2} != {1.0})
            print(same({1, 2}, {2.0, 1.0}), same({1}, {'a'}), same({1}, [1]))
        "},
    );
}

/// CPython makes a `frozenset` of a display of more than two constants,
/// after it folds the operators on constants, and puts its items in an
/// empty `set`, whose table has another order. A `for` and an `in` take
/// the `frozenset` itself.
#[test]
fn a_display_of_constants_has_the_order_of_cpython() {
    same_as_cpython(
        "a_display_of_constants_has_the_order_of_cpython",
        indoc! {"
            um = 1
            print({1, 9, 17, 33, 2, 41, 3}, {um, 9, 17, 33, 2, 41, 3})
            print({8, 1, 16, 0, 24}, {9, 1, 17}, {1, 9})
            print({-1, 7, 15, 23, 31}, {1 + 1, 10, 18, 26, 34}, {2 * 3, 14, 22, 30, 38})
            print({'a', 'b', 'c', 'd', 'e'}, {'a' * 2, 'b', 'c', 'd', 'e'})
            print({(1, 2), (3, 4), (5, 6), (0, 0), (-1, -1), (7, 1), (2, 9)})
            print({(um, 2), (3, 4), (5, 6), (0, 0), (-1, -1), (7, 1), (2, 9)})
            bs: set[bool | int] = {not 1, 3, 11, 19, 27}
            print({'abc'[0], 'b', 'c', 'd', 'e'}, bs)
            print({2 ** 3, 16, 24, 32, 40}, {7 // 2, 11, 19, 27, 35}, {7 % 3, 9, 17, 25, 33})
            ms: set[bool | None | float | str | int] = {True, None, 0.5, 'x', 7}
            print({1.5, 2.5, 3.5, 4.5, 5.5}, ms)
            print(len({'a' * 5000, 'b', 'c', 'd', 'e'}), {'a' * 2 + 'b', 'b', 'c', 'd', 'e'})
            fs: set[float | int] = {-0.0, 0, 1, 9, 17}
            ts: set[tuple[()] | tuple[int] | tuple[tuple[int]]] = {(), (1,), ((2,),)}
            print({1 / 2, 9.5, 17.5, 33.5, 2.5}, fs, ts)
            print({-(-3), ~5, +7, 15, 23}, {3 << 2, 12 >> 1, 5 & 3, 5 | 8, 5 ^ 1})
            for x in {1, 9, 17, 33, 2, 41, 3}:
                print(x)
            print([x for x in {1, 9, 17, 33, 2, 41, 3}], 41 in {1, 9, 17, 33, 2, 41, 3})
            print(set({1, 9, 17, 33, 2, 41, 3}))
        "},
    );
}

/// A `for` over a `set` reads the flag and the item that `next` gives as
/// values, to the end of the `set`, in a function and in the module.
#[test]
fn a_for_over_a_set_runs_to_the_end() {
    same_as_cpython(
        "a_for_over_a_set_runs_to_the_end",
        indoc! {"
            def junta(s: set[str]) -> int:
                n = 0
                for x in s:
                    n += len(x)
                return n


            s = {'a', 'bb', 'ccc'}
            s.discard('bb')
            print(junta(s), junta(set()))
            total = 0
            for x in s:
                total += len(x)
            print(total, sorted(x for x in s))
            for x in s:
                s.add(x + x)
        "},
    );
}

/// A tuple with a function compiles beside a `set`, whose `hash` never
/// reads the tuple.
#[test]
fn a_tuple_with_a_function_beside_a_set_compiles() {
    same_as_cpython(
        "a_tuple_with_a_function_beside_a_set_compiles",
        indoc! {"
            def g(x: int) -> int:
                return x + 1


            s = {1}
            t = (g, 1)
            print(t[0](t[1]), s)
        "},
    );
}

#[test]
fn set_takes_the_items_of_any_iterable() {
    same_as_cpython(
        "set_takes_the_items_of_any_iterable",
        indoc! {"
            class K:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __hash__(self) -> int:
                    print('hash', self.n)
                    return self.n

                def __eq__(self, other: object) -> bool:
                    return isinstance(other, K) and other.n == self.n

                def __repr__(self) -> str:
                    return f'K({self.n})'

            d = {K(1): 1, K(9): 2, K(17): 3}
            print('set(d)', set(d))
            print('keys', set(d.keys()))
            print('frozenset(d)', frozenset(d))
            s = {K(2), K(10)}
            print('set(s)', set(s))
            f = frozenset(s)
            print('set(f)', set(f))

            def m(n: int) -> K:
                print('m', n)
                return K(n)

            print(set(map(m, [3, 11])))
            grande = {i * 8: i for i in range(12)}
            print(set(grande), frozenset(grande), set(grande.keys()))
            print(set(range(40, 0, -3)), set((5, 13, 21)), frozenset(range(3)))
            print(set('banana'), set(enumerate('ab')))
            print(set(x * 8 for x in range(10)), frozenset(x for x in 'ab'))

            def g(x: list[int] | range) -> set[int]:
                return set(x)

            print(g([1, 1]), g(range(2)))
        "},
    );
}

#[test]
fn a_set_takes_the_hash_of_each_value_as_a_generator_gives_it() {
    same_as_cpython(
        "a_set_takes_the_hash_of_each_value_as_a_generator_gives_it",
        indoc! {"
            class K:
                n: int

                def __init__(self, n: int) -> None:
                    print('new', n)
                    self.n = n

                def __hash__(self) -> int:
                    print('hash', self.n)
                    return self.n

                def __eq__(self, other: object) -> bool:
                    print('eq')
                    return isinstance(other, K) and other.n == self.n


            print(len(set(K(n % 2) for n in range(3))))
            print(len(frozenset(K(n % 2) for n in range(3))))
            print(len(dict((K(n), n) for n in range(3))))
            print(len(dict.fromkeys((K(n) for n in range(2)), 0)))
            s = {K(1)}
            print(len(s.union(K(n) for n in range(2))), s.isdisjoint(K(n) for n in range(3)))
            print(s.issubset(K(n) for n in range(3)), s.issuperset(K(n) for n in range(3)))
        "},
    );
}

#[test]
fn update_and_union_take_any_iterable() {
    same_as_cpython(
        "update_and_union_take_any_iterable",
        indoc! {"
            class K:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __hash__(self) -> int:
                    print('hash', self.n)
                    return self.n

                def __eq__(self, other: object) -> bool:
                    print('eq', self.n)
                    return isinstance(other, K) and other.n == self.n

                def __repr__(self) -> str:
                    return f'K({self.n})'

            def m(n: int) -> K:
                print('m', n)
                return K(n)

            s = {K(1), K(9)}
            s.update([K(17), K(1)], {K(2)}, map(m, [3, 9]))
            print(s)
            s.update({K(25): 0}, frozenset({K(4)}))
            print(s)
            print(s.union(s), s.union([K(33)], s))
            f = frozenset({K(5)})
            print(f.union(f, [K(13)]))
            s.update()
            s.update(s)
            print(s, set.union(s, [K(41)]))

            a = {i * 8 for i in range(5)}
            a.update(range(3), 'ab' and [7], [i * 16 for i in range(4)])
            print(a)
            b = {1, 2, 3}
            print(b.union(b), b.union(b, b), b | b)
            t = {i for i in range(5)}
            t.update(t, t)
            print(t, t.union({7: 'x'}), frozenset(t).union(t, frozenset(t)))
            c = frozenset({1, 2})
            print(c.union(c), c.union(c) is c)

            def g(x: list[int] | range) -> set[int]:
                r = {0}
                r.update(x)
                return r

            def h(x: set[int] | list[int], y: set[int]) -> set[int]:
                return y.union(x)

            print(g([1, 1]), g(range(2)), h(b, b), h([5], b))
        "},
    );
}

#[test]
fn the_methods_of_a_set_take_each_value_as_a_generator_gives_it() {
    same_as_cpython(
        "the_methods_of_a_set_take_each_value_as_a_generator_gives_it",
        indoc! {"
            s = {1, 2, 3}


            def it(n: int) -> int:
                print('it', n, s)
                return n


            s.update(it(x) for x in [4, 5])
            s.difference_update(it(x) for x in [4, 5, 9])
            s.intersection_update(it(x) for x in [1, 2])
            s.symmetric_difference_update(it(x) for x in [1, 7])
            print(s, s.intersection(it(x) for x in range(3)), s.difference((it(x) for x in [2]), [7]))
            print(s.isdisjoint(it(x) for x in [8, 2, 3]), s.issuperset(it(x) for x in [2, 8, 3]))
            print(s.symmetric_difference(it(x) for x in [2, 2, 3]), s ^ {x for x in s})
            print({1: 2}.keys().isdisjoint(x for x in [1, 2]))
            s.update(x + 10 for x in s)
        "},
    );
}

#[test]
fn difference_update_with_a_generator_over_the_set_raises() {
    same_as_cpython(
        "difference_update_with_a_generator_over_the_set_raises",
        indoc! {"
            s = {1, 2}
            s.difference_update(x for x in s)
        "},
    );
}

#[test]
fn intersection_takes_any_iterable() {
    same_as_cpython(
        "intersection_takes_any_iterable",
        indoc! {"
            class K:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __hash__(self) -> int:
                    print('hash', self.n)
                    return self.n

                def __eq__(self, other: object) -> bool:
                    print('eq', self.n)
                    return isinstance(other, K) and other.n == self.n

                def __repr__(self) -> str:
                    return f'K({self.n})'

            def m(n: int) -> K:
                print('m', n)
                return K(n)

            s = {K(1), K(9), K(17)}
            print(s.intersection(map(m, [9, 2, 1, 17, 25])))
            print(s.intersection({K(9): 0, K(4): 1}))
            print(s.intersection([K(1)], {K(1), K(2)}, frozenset({K(1)})))
            print(s.intersection(s), s.intersection(s) is s)
            print(frozenset(s).intersection([K(17), K(9)]))
            s.intersection_update(map(m, [17, 1, 3]))
            print(s)

            a = {i * 8 for i in range(20)}
            for i in range(0, 20, 3):
                a.discard(i * 8)
            print(a.intersection(), a.intersection() is a)
            a.intersection_update()
            print(a)
            b = {1, 2, 3, 4}
            b.intersection_update(range(3), [2, 1, 9], 'x' and {1: 'a', 2: 'b'})
            print(b)
            c = frozenset(range(10))
            print(c.intersection(c), c.intersection(c) is c, c.intersection(range(5, 15)))
            print({1, 2}.intersection(frozenset({2, 3})))

            def h(x: set[int] | list[int], y: set[int]) -> set[int]:
                return y.intersection(x)

            print(h(b, b), h([2, 5], b))
        "},
    );
}

#[test]
fn difference_takes_any_iterable() {
    same_as_cpython(
        "difference_takes_any_iterable",
        indoc! {"
            class K:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __hash__(self) -> int:
                    print('hash', self.n)
                    return self.n

                def __eq__(self, other: object) -> bool:
                    print('eq', self.n)
                    return isinstance(other, K) and other.n == self.n

                def __repr__(self) -> str:
                    return f'K({self.n})'

            def m(n: int) -> K:
                print('m', n)
                return K(n)

            s = {K(1), K(9), K(17)}
            print(s.difference(map(m, [9, 2])))
            print(s.difference({K(9): 0, K(4): 1}))
            print(s.difference({K(1): 0}), s.difference({K(n): n for n in range(30)}))
            print(s.difference([K(1)], {K(17), K(2)}, frozenset({K(9)}), {K(5): 0}))
            print(s.difference(s), s.difference(s, s))
            print(frozenset(s).difference([K(17)]), frozenset(s).difference(s))
            s.difference_update(map(m, [17, 3]), {K(9): 0})
            print(s)

            a = {i * 8 for i in range(40)}
            print(a.difference(), a.difference() is a)
            print(a.difference({0, 8}), a.difference({0: 0, 8: 0}), a.difference([0, 8]))
            a.difference_update(range(0, 200, 16))
            print(a)
            a.difference_update(a)
            print(a)
            b = {1, 2, 3, 4}
            b.difference_update(range(2), 'x' and {3: 'a'})
            print(b)
            c = frozenset(range(10))
            print(c.difference(), c.difference() is c, c.difference(range(5, 15)))
            print({1, 2}.difference(frozenset({2, 3})))
            d = {i for i in range(5)}
            print(d.difference(i * 2 for i in range(3)))

            def h(x: set[int] | list[int], y: set[int]) -> set[int]:
                return y.difference(x)

            print(h(b, b), h([2, 5], {2, 3}))
        "},
    );
}

#[test]
fn symmetric_difference_takes_any_iterable() {
    same_as_cpython(
        "symmetric_difference_takes_any_iterable",
        indoc! {"
            class K:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __hash__(self) -> int:
                    print('hash', self.n)
                    return self.n

                def __eq__(self, other: object) -> bool:
                    print('eq', self.n)
                    return isinstance(other, K) and other.n == self.n

                def __repr__(self) -> str:
                    return f'K({self.n})'

            def m(n: int) -> K:
                print('m', n)
                return K(n)

            s = {K(1), K(9), K(17)}
            print(s.symmetric_difference(map(m, [9, 2])))
            print(s.symmetric_difference({K(9): 0, K(4): 1}))
            print(s.symmetric_difference({K(1), K(3)}), s.symmetric_difference(s))
            print(frozenset(s).symmetric_difference([K(17), K(5)]))
            s.symmetric_difference_update(map(m, [17, 3, 3]))
            print(s)
            s.symmetric_difference_update({K(9): 0, K(33): 1})
            print(s)
            s.symmetric_difference_update(frozenset({K(1), K(41)}))
            print(s)
            s.symmetric_difference_update(s)
            print(s)

            a = {i * 8 for i in range(40)}
            print(a.symmetric_difference(range(0, 100, 3)))
            a.symmetric_difference_update(range(0, 200, 16))
            print(a)
            c = frozenset(range(10))
            print(c.symmetric_difference(c), c.symmetric_difference(range(5, 15)))
            print({1, 2}.symmetric_difference(frozenset({2, 3})))
            print({1, 2}.symmetric_difference(x * 2 for x in range(3)))

            def h(x: set[int] | list[int], y: set[int]) -> set[int]:
                y.symmetric_difference_update(x)
                return y

            b = {1, 2}
            print(h(b, b), h([2, 5], {2, 3}))
        "},
    );
}

#[test]
fn the_subset_tests_take_any_iterable() {
    same_as_cpython(
        "the_subset_tests_take_any_iterable",
        indoc! {"
            class K:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __hash__(self) -> int:
                    print('hash', self.n)
                    return self.n

                def __eq__(self, other: object) -> bool:
                    print('eq', self.n)
                    return isinstance(other, K) and other.n == self.n

                def __repr__(self) -> str:
                    return f'K({self.n})'

            def m(n: int) -> K:
                print('m', n)
                return K(n)

            s = {K(1), K(9)}
            print(s.issubset(map(m, [9, 2, 1, 4])), s.issubset(map(m, [9, 2])))
            print(s.issubset({K(9): 0, K(1): 1}), s.issubset({K(1), K(9), K(3)}))
            print(s.issuperset(map(m, [9, 2, 1])), s.issuperset(map(m, [9, 1])))
            print(s.issuperset({K(9): 0}), s.issuperset(frozenset({K(1)})))
            print(s.isdisjoint(map(m, [3, 9, 4])), s.isdisjoint(map(m, [3, 4])))
            print(s.isdisjoint({K(9): 0}), s.isdisjoint({K(2), K(3), K(4)}))
            e: set[int] = set()
            print(s.issubset(s), s.issuperset(s), s.isdisjoint(s), e.isdisjoint(e))
            f = frozenset(s)
            print(f.issubset([K(1), K(9)]), f.issuperset(s), f.isdisjoint(f))

            a = {i * 8 for i in range(10)}
            print(a.issubset(range(100)), a.issuperset(range(0, 80, 16)), a.isdisjoint('ab' and [1]))
            print({1}.issubset(frozenset({1, 2})), frozenset({1, 2}).issuperset({1}))

            def h(x: set[int] | list[int], y: set[int]) -> bool:
                return y.issubset(x) and y.issuperset(x) and not y.isdisjoint(x)

            b = {1, 2}
            print(h(b, b), h([2, 1], {1, 2}), h([2], {1, 2}))
        "},
    );
}

#[test]
fn a_set_reads_the_keys_of_a_dict_that_changes_during_an_update() {
    same_as_cpython(
        "a_set_reads_the_keys_of_a_dict_that_changes_during_an_update",
        indoc! {"
            class K:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __hash__(self) -> int:
                    return 0

                def __eq__(self, other: object) -> bool:
                    global armed
                    if armed:
                        armed = False
                        for i in range(10, 20):
                            d[K(i)] = i
                    return isinstance(other, K) and self.n == other.n

                def __repr__(self) -> str:
                    return 'K' + str(self.n)


            armed = False
            d: dict[K, int] = {K(0): 0, K(1): 1}
            s = {K(5)}
            armed = True
            s.update(d)
            print(sorted([k.n for k in s]))
            armed = False
            t = {K(5)}
            d2: dict[K, int] = {K(0): 0, K(1): 1}
            d = d2
            armed = True
            t.symmetric_difference_update(d2)
            print(sorted([k.n for k in t]))
        "},
    );
}

#[test]
fn difference_copies_the_set_before_a_generator_runs() {
    same_as_cpython(
        "difference_copies_the_set_before_a_generator_runs",
        indoc! {"
            s: set[str] = {'a', 'b'}


            def f(x: str) -> str:
                s.add('z')
                return x


            print(sorted(s.difference(f(x) for x in ['b'])))
            print(sorted(s.difference(['a'], (f(x) for x in ['q']))))
            print(sorted(s.difference(x for x in ['a', 'q'])))
        "},
    );
}

#[test]
fn a_frozenset_of_objects_without_a_hash_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            class A:
                def __eq__(self, other: object) -> bool:
                    return True


            f = frozenset([A()])
        "}),
        "a frozenset of this type: frozenset[A]"
    );
    assert_eq!(
        unsupported(indoc! {"
            class A:
                def __eq__(self, other: object) -> bool:
                    return True


            f: frozenset[A | int] = frozenset([1])
        "}),
        "a variable of this type: frozenset[int]"
    );
}

/// A `set` stays whole when the `__hash__` or the `__eq__` of an item
/// raises in the middle of a change, and an `update` stops at the item
/// that raised, as in CPython.
#[test]
fn a_set_stays_whole_when_an_item_raises() {
    same_as_cpython(
        "a_set_stays_whole_when_an_item_raises",
        indoc! {"
            class K:
                def __init__(self, v: int, raises: str = '') -> None:
                    self.v = v
                    self.raises = raises

                def __hash__(self) -> int:
                    if self.raises == 'hash':
                        raise ValueError(f'hash {self.v}')
                    return self.v % 4

                def __eq__(self, other: object) -> bool:
                    if isinstance(other, K):
                        if other.raises == 'eq':
                            raise TypeError(f'eq {self.v} {other.v}')
                        return self.v == other.v
                    return False

                def __repr__(self) -> str:
                    return f'K{self.v}'


            def show(s: set[K]) -> None:
                print(sorted(s, key=lambda k: k.v), len(s))


            s: set[K] = set()
            for i in range(6):
                s.add(K(i))
            for key in [K(9, 'hash'), K(4, 'eq')]:
                try:
                    s.add(key)
                except (ValueError, TypeError) as e:
                    print(e)
            try:
                s.update([K(20), K(21, 'hash'), K(22)])
            except ValueError as e:
                print(e)
            show(s)
            for key in [K(8, 'eq'), K(3, 'hash')]:
                try:
                    s.remove(key)
                except (ValueError, TypeError, KeyError) as e:
                    print(e)
                try:
                    s.discard(key)
                except (ValueError, TypeError) as e:
                    print(e)
                try:
                    print(key in s)
                except (ValueError, TypeError) as e:
                    print(e)
            show(s)
            s.add(K(30))
            print(len(s), K(30) in s)
        "},
    );
}

/// An iterator of a `set` that changed size raises again after the size
/// comes back, as in CPython.
#[test]
fn an_iterator_of_a_set_that_changed_raises_again() {
    same_as_cpython(
        "an_iterator_of_a_set_that_changed_raises_again",
        indoc! {"
            s = {1, 2, 3}
            items = enumerate(s)
            for i, x in items:
                print(i, x)
                break
            s.add(10)
            for _ in range(2):
                try:
                    for i, x in items:
                        print(i, x)
                except RuntimeError as e:
                    print(e)
                s.discard(10)
            try:
                for x in s:
                    s.add(x + 100)
            except RuntimeError as e:
                print(e, len(s))
        "},
    );
}

/// Keys whose `hash`es are negative and the same in the low bits collide in
/// every slot of the first probe, and a removal leaves the others in place.
#[test]
fn items_with_negative_hashes_that_collide_are_found_after_a_removal() {
    same_as_cpython(
        "items_with_negative_hashes_that_collide_are_found_after_a_removal",
        indoc! {"
            s: set[int] = {-1, -2}
            for k in range(1, 40):
                s.add(-1024 * k)
            print(len(s), -1024 * 39 in s, -1024 * 40 in s, -1 in s, -2 in s)
            for k in range(1, 40, 3):
                s.discard(-1024 * k)
            s.discard(-1)
            print(len(s), -1024 * 4 in s, -1024 * 5 in s, -1 in s, -2 in s)
            print(sorted(s)[:4])
        "},
    );
}

/// Two `frozenset`s that know their `hash`es compare them first.
#[test]
fn frozensets_with_hashes_compare_as_cpython_does() {
    same_as_cpython(
        "frozensets_with_hashes_compare_as_cpython_does",
        indoc! {"
            a = frozenset([1, 2, 3])
            b = frozenset([3, 2, 1])
            c = frozenset([1, 2, 4])
            print(len({a, b, c}))
            print(a == b, a == c, a != c, b != a)
        "},
    );
}

/// The order of a `set` follows the low bits of the `hash` of each item.
#[test]
fn frozensets_have_the_hash_of_cpython() {
    same_as_cpython(
        "frozensets_have_the_hash_of_cpython",
        indoc! {"
            vazio: frozenset[int] = frozenset()
            print({vazio, frozenset({1}), frozenset({1, 2}), frozenset({-1, -2}), frozenset(range(10))})
            print({frozenset({i, -i, 2 * i}) for i in range(-15, 15)})
            s = set(range(20))
            for i in range(0, 20, 3):
                s.discard(i)
            print({frozenset(s), frozenset({'a', 'b'})})
        "},
    );
}

/// CPython looks for a `set` as the `frozenset` of its items, but for a `set`
/// inside another key.
#[test]
fn a_set_is_found_as_a_frozenset() {
    same_as_cpython(
        "a_set_is_found_as_a_frozenset",
        indoc! {"
            um = frozenset([1])
            x: object = {1}
            print({1} in frozenset([um]), {2} in frozenset([um]), x in {um})
            nada: set[int] = set()
            print(nada in {um, frozenset(nada)})
            print({1} in {1, 'a'}, {1} in {um, 'a'}, {True} in {um}, {'a'} in {um}, {1} in {1})
            f = frozenset([um]).__contains__
            print(f({1}), f({2}))
            xs = {um, frozenset([2, 3])}
            xs.discard({5})
            xs.discard({3, 2})
            print(xs)
            try:
                print(({1},) in {um})
            except TypeError as e:
                print(e)
            try:
                print({1} in {um: 1})
            except TypeError as e:
                print(e)
            xs.discard([1])
        "},
    );
}

/// The `Limit` shows each bit of the `hash`.
#[test]
fn the_hash_of_a_frozenset_has_the_bits_of_cpython() {
    stops_at_the_int_limit(
        "the_hash_of_a_frozenset_has_the_bits_of_cpython",
        indoc! {"
            print(hash(frozenset({1, -2, 3})))
        "},
        "",
        1,
        "    print(hash(frozenset({1, -2, 3})))\n          ~~~~^^^^^^^^^^^^^^^^^^^^^^^\n",
        "-1971321016467107158",
    );
}

/// CPython folds a shift of constants, and the order of a set display of
/// constants comes from another table. Each set has a program of its own,
/// since CPython keeps one object for the equal sets of a module.
#[test]
fn a_set_display_with_a_shift_of_zero_has_the_order_of_cpython() {
    for (i, shift) in [
        "0 << 127",
        "0 << 128",
        "0 << 200",
        "False << 200",
        "0 >> 200",
    ]
    .into_iter()
    .enumerate()
    {
        succeeds_as_cpython(
            &format!("a_set_display_with_a_shift_of_zero_{i}"),
            &format!("print({{{shift}, 40, 8, 16, 32}})\n"),
        );
    }
}

#[test]
fn a_call_of_a_method_that_the_prelude_lacks_is_unsupported() {
    let source = indoc! {"
        def f(s: set[int]) -> None:
            s.pop()
    "};
    assert_eq!(unsupported(source), "a call of this method");
}

/// A function, also the one of a method of a list, is an item of a set of
/// `object`.
#[test]
fn a_function_is_a_key_of_an_object() {
    same_as_cpython(
        "a_function_is_a_key_of_an_object",
        indoc! {"
            from typing import Callable
            def solta(x: object) -> object:
                return x
            def f(n: int) -> int:
                return n
            xs = [1]
            s: set[object] = {f, xs.append, 1, 'a'}
            print(len(s), f in s, xs.append in s, [2].append in s, hash(solta(f)) == hash(solta(f)))
            def unicos[T](xs: list[T]) -> list[T]:
                vistos: set[T] = set()
                r: list[T] = []
                for x in xs:
                    if x not in vistos:
                        vistos.add(x)
                        r.append(x)
                return r
            hs: list[Callable[[int], int]] = [f, lambda n: n + 1, f]
            print([h(1) for h in unicos(hs)])
        "},
    );
}
