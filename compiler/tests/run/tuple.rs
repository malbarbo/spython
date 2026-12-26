//! The tuples of a fixed length.

use std::path::Path;

use indoc::indoc;

use super::{compile, same_as_cpython, stops_at_the_int_limit, succeeds_as_cpython};

#[test]
fn a_tuple_gives_its_items_and_its_length() {
    same_as_cpython(
        "a_tuple_gives_its_items_and_its_length",
        indoc! {"
            def ponto(x: int, y: float) -> tuple[int, float]:
                return (x, y)

            def item(t: tuple[int, str, bool], i: int) -> int | str | bool:
                return t[i]

            t = (1, 'a', True)
            print(t, t[0], t[1], t[-1], len(t))
            p = ponto(3, 4.5)
            print(p, p[0] + 1, p[1] * 2.0)
            print(item(t, 1), item(t, -3), item(t, 2))
            um = (7,)
            vazio = ()
            print(um, vazio, len(um), len(vazio), repr(um), str(t))
            if vazio:
                print('vazio é verdadeiro')
            if um:
                print('um é verdadeiro')
            aninhado = ((1, 2), ('x', None), [3.5])
            print(aninhado, aninhado[0][1], aninhado[1][1] is None)
            xs: list[object] = [1]
            dentro = (xs, 'fim')
            xs.append(dentro)
            print(dentro)
            print(item(t, 3))
        "},
    );
}

/// A tuple is covariant, so a tuple of one class goes to a variable, a
/// parameter or a union of a wider tuple.
#[test]
fn a_tuple_goes_to_a_wider_tuple() {
    same_as_cpython(
        "a_tuple_goes_to_a_wider_tuple",
        indoc! {"
            def primeiro(p: tuple[int | str, str | None]) -> int | str:
                return p[0]

            def descreve(x: int | tuple[int | str, int]) -> str:
                if isinstance(x, int):
                    return 'int ' + str(x)
                return 'tupla ' + str(x[0]) + ' ' + str(x[1] + 1)

            t: tuple[int | str, int] = (1, 2)
            print(t, primeiro((3, None)), primeiro(('a', 'b')))
            print(descreve(5), descreve((7, 8)), descreve(('z', 9)), descreve(t))
            pares: list[tuple[int, str]] = [(1, 'a'), (2, 'b')]
            print(pares, pares[1][1])
            o: object = (1, 'x', 2.5)
            os: list[object] = [o, (None,)]
            print(o, os)
            talvez: tuple[int, int] | None = None
            print(talvez)
            talvez = (4, 5)
            if talvez is not None:
                print(talvez[0] + talvez[1])
        "},
    );
}

/// Two tuples compare item by item, as CPython does, with `==` across
/// classes of tuples and inside a union, and with an order that the first
/// pair of different items decides.
#[test]
fn a_tuple_compares_item_by_item() {
    same_as_cpython(
        "a_tuple_compares_item_by_item",
        indoc! {"
            from dataclasses import dataclass

            @dataclass
            class P:
                x: int

            a = (1, 'a')
            print(a == (1, 'a'), a != (1, 'a'), a == (1, 'b'), (1, 2) == (1, 2, 3))
            print((1, 2) == (1.0, 2.0), (True, 2) == (1, 2), () == ())
            print((1, 2) < (1, 3), (1, 2) < (1, 2, 0), (2,) > (1, 9), (1, 2) <= (1, 2))
            print((1, 2) < (1, 3) < (2, 0), ('b', 1) >= ('a', 5), (1.5, 'x') < (1.5, 'y'))
            print((P(1), 2) == (P(1), 2), (P(1),) == (P(2),), ((1, 2), 3) == ((1, 2), 3))
            u: object = (1, 2)
            v: object = (1.0, 2.0)
            w: object = [1, 2]
            print(u == v, u == w, u == (1, 2), u != (2, 1), v == u)
            x: int | tuple[int, int] = (3, 4)
            print(x == (3, 4), x == 3, x == (3.0, 4))
            print((float('nan'),) == (float('nan'),), (None, 'a') == (None, 'a'))
            print(((1, 'a'), [P(2)]) == ((1, 'a'), [P(2)]))
        "},
    );
}

/// A tuple of items with a `hash` is a key of a `dict` and an item of a
/// `set`, with the `hash` of CPython, so the order of a `set` is the one
/// of CPython.
#[test]
fn a_tuple_is_a_key_of_a_dict_and_an_item_of_a_set() {
    same_as_cpython(
        "a_tuple_is_a_key_of_a_dict_and_an_item_of_a_set",
        indoc! {"
            d: dict[tuple[int, int], str] = {(0, 0): 'o', (1, 2): 'a'}
            print(d[(0, 0)], (1, 2) in d, (2, 1) in d, d)
            d[(2, 1)] = 'b'
            print(d)
            um = 1
            s = {(um, 'a'), (2, 'b'), (1, 'a'), (3, 'c'), (-1, ''), (0, 'x')}
            print(len(s), (2, 'b') in s, s)
            t: set[tuple[float, str | None]] = set()
            for i in range(20):
                t.add((i / 4, str(i) if i % 3 else None))
            print(t)
            print({(1.0, 2.0), (1.5, -0.0), (2.0, 1.0)} == {(2.0, 1.0), (1.0, 2.0), (1.5, 0.0)})
            print(sorted([(2, 'b'), (1, 'z'), (2, 'a')]), max((1, 2), (1, 3)))
        "},
    );
}

/// A `tuple[T, ...]` is a copy of the class `Tuple` of the prelude, with
/// the operations of CPython, and a tuple of a fixed length goes to it.
#[test]
fn a_tuple_of_variable_length_has_the_operations_of_cpython() {
    same_as_cpython(
        "a_tuple_of_variable_length_has_the_operations_of_cpython",
        indoc! {"
            def total(xs: tuple[int, ...]) -> int:
                t = 0
                for i in range(len(xs)):
                    t += xs[i]
                return t

            a: tuple[int, ...] = (1, 2, 3)
            b = a * 2
            print(a, b, len(b), total(b), b[1:4], b[::2], b[-1], 3 * a)
            print(3 in b, 9 in b, b.count(2), b.index(3), b.index(1, 2), b[True])
            print(a + a, a == (1, 2, 3), (1, 2, 3) == a, a < (1, 2, 4), (1, 2) < a, a != b)
            print(a[3:] == (), a[1:] == (2, 3), b > a, a >= a, a <= (1, 2))
            vazio: tuple[str, ...] = ()
            print(vazio, len(vazio), 'x' in vazio, bool(vazio), bool(a))
            um: tuple[str, ...] = ('a',)
            print(um, repr(um), str(um))
            d = {a: 'a'}
            print(d[(1, 2, 3)], (1, 2, 3) in {a}, a in {(1, 2, 3)}, {a, (1, 2, 3)})
            mix: tuple[int | str, ...] = (1, 'b')
            print(mix, mix[1], a == mix, mix == (1, 'b'))
            o: object = a
            print(o == (1, 2, 3), o == [1, 2, 3], o, [o])
            largo: tuple[int | None, ...] = a
            print(largo, largo == a)
            print(a.index(9))
        "},
    );
}

/// A tuple of variable length takes the count of a repetition as a `bool`
/// too, as a parameter of `int` may hold one.
#[test]
fn a_tuple_of_variable_length_repeats_by_a_bool() {
    same_as_cpython(
        "a_tuple_of_variable_length_repeats_by_a_bool",
        indoc! {"
            def times(t: tuple[int | str, ...], n: int) -> tuple[int | str, ...]:
                return t * n


            def by(t: tuple[int, ...], n: int) -> tuple[int, ...]:
                return n * t


            t: tuple[int, ...] = (1, 2)
            print(times((1, 'a'), 2), times((1, 'a'), True), by(t, False), by(t, 2))
            print(t * True, False * t)
        "},
    );
}

/// `in`, `count`, `index`, the slice, `+` and `*` of a tuple of a fixed
/// length, which give a tuple of a fixed length when the checker knows the
/// length of the result, and a `tuple[T, ...]` otherwise.
#[test]
fn a_tuple_of_fixed_length_has_the_operations_of_cpython() {
    same_as_cpython(
        "a_tuple_of_fixed_length_has_the_operations_of_cpython",
        indoc! {"
            t = (1, 'a', 2.5, 'a')
            n = int('2')
            print('a' in t, 3 in t, 2.5 in t, 'b' not in t, 1.0 in t, True in (1, 2))
            print(t.count('a'), (1, 2, 1).count(1), (1, 2, 3).index(3), t.index('a', 2))
            print(t[1:], t[:-1], t[::2], t[::-1], t[1:3], t[5:], t[-10:2], t[3:1], t[:])
            print(t[n:], t[:n], t[::n], (1, 2, 3)[n - 1:])
            print(t + (None,), (1,) + (2,) + (), t * 2, 2 * (1, 2), (0,) * n, () * 3)
            u: tuple[int, ...] = (4, 5)
            print((1, 2) + u, u + (6,), (7,) * 0, u * -1)
            v = (1, 2)
            v += (3,)
            print(v, len(v))
            acc: tuple[int, ...] = ()
            for i in range(4):
                acc += (i * i,)
            print(acc, acc[-1], acc * 2 == acc + acc)
            print((1, 2, 3).index(4))
        "},
    );
}

/// `in` on a tuple of a fixed length calls `__eq__` of an object for an
/// item of a union, and an exception there has the site of the `in`.
#[test]
fn in_calls_eq_for_an_item_of_a_union() {
    same_as_cpython(
        "in_calls_eq_for_an_item_of_a_union",
        indoc! {"
            class C:
                def __eq__(self, o: object) -> bool:
                    if o == 'b':
                        raise ValueError('b')
                    return o == 1

            t: tuple[int | C, str] = (2, 'a')
            u: tuple[int | C, str] = (1, 'b')
            print(C() in t, C() in u, 'a' in t, 3 in u)
            v: tuple[int | C, str] = (2, 'b')
            print(C() in v)
        "},
    );
}

/// An item of a tuple that is a list, a `tuple[T, ...]` or an object of a
/// class with `__lt__` gives the order of the tuple, as in CPython.
#[test]
fn a_tuple_orders_items_that_are_lists_tuples_and_objects() {
    same_as_cpython(
        "a_tuple_orders_items_that_are_lists_tuples_and_objects",
        indoc! {"
            class C:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __lt__(self, o: 'C') -> bool:
                    if self.n == 99:
                        raise ValueError('99')
                    return self.n < o.n

                def __repr__(self) -> str:
                    return 'C(' + str(self.n) + ')'


            def ordena(t: tuple[int, ...], u: tuple[int, ...]) -> None:
                xs = [(1, t), (1, u), (0, t)]
                print(sorted(xs), (1, t) < (1, u), (1, t) >= (1, u))


            ordena((1, 2), (1,))
            ys = [(2, C(1)), (2, C(0)), (1, C(5))]
            ys.sort()
            print(ys, (1, C(1)) < (1, C(2)), max(ys))
            zs = [(1, 'a', [1.5]), (1, 'a', [0.5, 2.0])]
            print(sorted(zs, reverse=True), (1, [2]) > (1, [1, 5]))
            ws = [(1, C(2)), (1, C(99))]
            ws.sort()
        "},
    );
}

/// A tuple goes as a parameter, with a default too, comes back as a
/// result, and is an item of a list, a key of a `dict`, an item of a
/// `set` and the result of the `key` of a sort.
#[test]
fn a_tuple_is_a_parameter_a_result_an_item_and_a_key() {
    same_as_cpython(
        "a_tuple_is_a_parameter_a_result_an_item_and_a_key",
        indoc! {"
            from dataclasses import dataclass


            @dataclass(frozen=True)
            class P:
                x: int


            def par(a: int, b: str) -> tuple[int, str]:
                return a, b


            def minmax(xs: list[int]) -> tuple[int, int]:
                return min(xs), max(xs)


            def fib(n: int) -> tuple[int, int]:
                if n == 0:
                    return (0, 1)
                a, b = fib(n - 1)
                return (b, a + b)


            def desloca(p: tuple[int, int] = (0, 0), d: int = 1) -> tuple[int, int]:
                return (p[0] + d, p[1] + d)


            def tam(s: str) -> tuple[int, str]:
                return (len(s), s)


            def chave(p: tuple[str, int]) -> tuple[int, str]:
                return (-p[1], p[0])


            def vazia() -> tuple[()]:
                return ()


            lo, hi = minmax([5, 9, 7])
            print(par(1, 'a'), lo, hi, fib(10), desloca(), desloca((1, 1), 2), vazia())
            ps = [(3, 'c'), (1, 'a'), (2, 'b')]
            ps.append((0, 'z'))
            print(ps, ps[0], (1, 'a') in ps, ps.index((2, 'b')))
            ps.sort()
            print(ps)
            ws = ['pera', 'uva', 'kiwi', 'abacaxi', 'fig']
            print(sorted(ws, key=lambda s: (len(s), s)), min(ws, key=tam), max(ws, key=tam))
            ws.sort(key=lambda s: (-len(s), s))
            print(ws)
            notas = [('ana', 7), ('bia', 9), ('caio', 7)]
            print(sorted(notas, key=chave), sorted(notas, key=lambda p: p[1], reverse=True))
            print(sorted([(3.5, 'x'), (1.0, 'y'), (3.5, 'a')], reverse=True))
            d: dict[tuple[int, int], list[str]] = {}
            d[(1, 2)] = ['a']
            d[(1, 2)].append('b')
            print(d, d.get((3, 4)), [k for k in d])
            for k in d:
                print(k[0], k[1])
            for (a, b), v in d.items():
                print(a, b, v)
            n: dict[tuple[int, str, None], int] = {(1, 'a', None): 1, (2, 'b', None): 2}
            f = {((1, 2), 3.5): 2, ((1, 2), -0.0): 3}
            print(n.pop((1, 'a', None)), n, f[((1, 2), 0.0)], f, {(P(1), 2): 'p'}[(P(1), 2)])
            grade: dict[tuple[int, int], str] = {}
            for i in range(2):
                for j in range(2):
                    grade[i, j] = '.'
            print(grade, grade[1, 0], {(i, j): i * j for i in range(3) for j in range(2)})
            s = {(1, 2), (2, 1)}
            s.add((1, 2))
            s.discard((2, 1))
            print(s, {(i, i * i) for i in range(5)})
            pontos: dict[str, tuple[float, float]] = {'o': (0.0, 0.0)}
            print(pontos['o'])
        "},
    );
}

#[test]
fn a_tuple_of_any_length_has_a_hash() {
    same_as_cpython(
        "a_tuple_of_any_length_has_a_hash",
        indoc! {"
            t: tuple[int, ...] = (1, 2)
            s: set[tuple[int, ...]] = {t, (3,)}
            print((1, 2) in s, (2, 1) in s, len(s))
            d: dict[tuple[str, ...], str] = {}
            d[('a', 'b')] = 'x'
            print(d[('a', 'b')], ('a',) in d)
        "},
    );
}

/// A tuple is equal to no value of another type, but the `__eq__` of the
/// value decides first.
#[test]
fn a_tuple_takes_the_eq_of_the_other_value() {
    same_as_cpython(
        "a_tuple_takes_the_eq_of_the_other_value",
        indoc! {"
            from typing import NamedTuple

            class A:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __eq__(self, o: object) -> bool:
                    print('A.eq', self.n)
                    return True

            class B:
                pass

            class P(NamedTuple):
                x: int

            def objeto(n: int) -> A | B:
                if n > 0:
                    return A(n)
                return B()

            t = (1, 2)
            a = A(1)
            print(t == a, a == t, t != a, a != t)
            print(P(1) == a, a == P(1), P(1) != a)
            print(t == objeto(2), objeto(3) == t, t == objeto(0), t != objeto(0))
            print(t == a == t, (1, 2) == (1, 2) != a)
            ys: list[A | tuple[int, ...]] = [A(4), (1, 2), (3,)]
            for y in ys:
                print(t == y, y == t, t != y)
        "},
    );
}

/// A tuple of a fixed length is equal to a tuple of any length with the
/// same items, as two uniform values too.
#[test]
fn a_tuple_is_equal_to_a_tuple_of_any_length() {
    same_as_cpython(
        "a_tuple_is_equal_to_a_tuple_of_any_length",
        indoc! {"
            def igual(x: object, y: object) -> bool:
                return x == y

            def diferente(x: object, y: object) -> bool:
                return x != y

            t: tuple[int, ...] = (1, 2)
            u: tuple[object, ...] = (1, 'a')
            print(igual(t, (1, 2)), igual((1, 2), t), igual(t, (1, 3)), igual(t, (1,)))
            print(diferente(t, (1, 2)), diferente((1, 2), t), igual(u, (1, 'a')))
            print(igual(t, t), igual(t, u), igual(t, [1, 2]), igual((1, 2), (1, 2)))
            print(t == (1, 2), (1, 2) == t, t != (1, 2))
        "},
    );
}

/// Two tuples of different lengths compare their items before they are
/// not equal, as `tuplerichcompare` does.
#[test]
fn tuples_of_different_lengths_compare_their_items() {
    same_as_cpython(
        "tuples_of_different_lengths_compare_their_items",
        indoc! {"
            class A:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __eq__(self, o: object) -> bool:
                    print('eq', self.n)
                    if self.n < 0:
                        raise ValueError('n')
                    return self.n < 5

            def h(t: tuple[A, A], u: tuple[A]) -> bool:
                return t == u

            print(h((A(1), A(2)), (A(3),)), h((A(7), A(2)), (A(3),)))
            print((A(1),) != (A(2), A(3)), () == (A(1),))
            h((A(-1), A(2)), (A(3),))
        "},
    );
}

/// A tuple of any length compares the items of a tuple of another type
/// before the lengths too.
#[test]
fn tuples_of_two_types_compare_their_items_first() {
    same_as_cpython(
        "tuples_of_two_types_compare_their_items_first",
        indoc! {"
            class A:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __eq__(self, o: object) -> bool:
                    print('eq', self.n)
                    return self.n < 5

            def f(t: tuple[A, ...], u: tuple[A | int, ...]) -> bool:
                return t == u

            print(f((A(1), A(2)), (A(3),)), f((A(7), A(2)), (A(3),)))
            print(f((A(1),), (A(3), 4)), f((A(1), A(2)), (A(3), A(4))))
        "},
    );
}

/// The `return` of a literal whose items are narrower than the fields of
/// the result converts each item to its field.
#[test]
fn a_returned_tuple_converts_each_item_to_its_field() {
    same_as_cpython(
        "a_returned_tuple_converts_each_item_to_its_field",
        indoc! {"
            def busca(xs: list[str], x: str) -> tuple[bool, str | None]:
                for y in xs:
                    if y == x:
                        return True, y
                return False, None


            def par(n: int) -> tuple[int | str, tuple[float, str | None]]:
                if n > 0:
                    return n, (float(n) * 0.5, None)
                return 'zero', (1.5, 'z')


            print(busca(['a', 'b'], 'b'), busca([], 'c'))
            achou, valor = busca(['x'], 'y')
            print(achou, valor is None)
            print(par(2), par(0), par(1)[1][0] + 0.5)
        "},
    );
}

/// A function whose every `return` gives a new tuple gives the fields as
/// values of the wasm, and each call that keeps the tuple makes it.
#[test]
fn a_returned_new_tuple_is_the_same_tuple_at_the_call() {
    same_as_cpython(
        "a_returned_new_tuple_is_the_same_tuple_at_the_call",
        indoc! {"
            from typing import Callable


            class Forma:
                def medidas(self) -> tuple[int, str]:
                    return 0, 'forma'


            class Quadrado(Forma):
                def medidas(self) -> tuple[int, str]:
                    return 4, 'quadrado'


            def divide(a: int, b: int) -> tuple[int, int]:
                return a // b, a % b


            def fib(n: int) -> tuple[int, int]:
                if n == 0:
                    return 0, 1
                a, b = fib(n - 1)
                return b, a + b


            def ultimo(n: int) -> tuple[int, int]:
                if n <= 1:
                    return divide(n, 1)
                return ultimo(n - 1)


            def nada() -> tuple[None, int]:
                return None, 1


            def aplica(f: Callable[[int, int], tuple[int, int]], a: int) -> tuple[int, int]:
                return f(a, 3)


            def com(xs: list[int]) -> tuple[list[int], int]:
                return xs, len(xs)


            t = divide(7, 2)
            print(t, t == divide(7, 2), divide(7, 2)[0], divide(9, 4)[1])
            ys = [1, 2]
            p = com(ys)
            print(p[0] is ys, com(ys)[0] is ys, p)
            xs = [divide(5, 2), fib(10), ultimo(4)]
            xs.append(fib(3))
            print(xs, nada(), nada()[0] is None)
            formas = [Forma(), Quadrado()]
            print([f.medidas() for f in formas], formas[1].medidas()[1])
            print(aplica(divide, 10), aplica(lambda a, b: (b, a), 1))
            fib(5)
            q, r = divide(17, 5)
            print(q, r, divide(1, 0))
        "},
    );
}

/// A field of a returned tuple that holds a new tuple gives its own fields
/// as values of the wasm. A variable keeps the inner tuple as one variable
/// per field when each read of it reads a field, and as the tuple itself,
/// made once at the assignment, when a read takes it whole.
#[test]
fn a_new_tuple_inside_a_returned_tuple_spreads_too() {
    same_as_cpython(
        "a_new_tuple_inside_a_returned_tuple_spreads_too",
        indoc! {"
            class Base:
                def par(self, xs: list[int]) -> tuple[bool, tuple[list[int], int]]:
                    return True, (xs, len(xs))


            class Outra(Base):
                def par(self, xs: list[int]) -> tuple[bool, tuple[list[int], int]]:
                    p = (xs, 0)
                    return False, p


            def proximo(xs: list[int], i: int) -> tuple[bool, tuple[int, list[int]]]:
                if i < len(xs):
                    return True, (xs[i], xs)
                return False, (0, xs)


            def guarda(xs: list[int], i: int) -> tuple[bool, tuple[int, list[int]]]:
                return proximo(xs, i)


            def soma(xs: list[int]) -> int:
                total = 0
                i = 0
                while True:
                    t = proximo(xs, i)
                    if not t[0]:
                        break
                    total += t[1][0]
                    i += 1
                return total


            def pares(xs: list[int]) -> list[tuple[int, list[int]]]:
                ps = []
                for i in range(len(xs)):
                    t = guarda(xs, i)
                    p = t[1]
                    ps.append(p)
                    print(t[0], p[0], p[1] is xs, t[1][1] is xs, p == t[1])
                return ps


            ys = [3, 1, 2]
            print(soma(ys), pares(ys), proximo(ys, 5))
            ok, (x, zs) = proximo(ys, 1)
            print(ok, x, zs is ys)
            for o in [Base(), Outra()]:
                r = o.par(ys)
                print(r[0], r[1][0] is ys, r[1][1], r)
        "},
    );
}

/// The checker narrows a variable of a tuple to the tuple of its value, and
/// a copy of the variable, or a target among several, converts the tuple.
#[test]
fn an_assignment_converts_a_narrowed_tuple() {
    same_as_cpython(
        "an_assignment_converts_a_narrowed_tuple",
        indoc! {"
            def f() -> None:
                a: tuple[int | None, ...] = (3, None)
                b = a
                print(b, len(b))


            x: tuple[int | None, ...] = (1, 2)
            y = x
            z = w = x
            print(y, z, w)
            ys: list[tuple[int | None, ...]] = [(5,)]
            xs = [0, 0]
            ys[0] = t = x
            xs[1] = n = 7
            print(ys, t, xs, n)
            f()
        "},
    );
}

#[test]
fn an_order_of_tuples_compares_uniform_items_by_their_class() {
    same_as_cpython(
        "an_order_of_tuples_compares_uniform_items_by_their_class",
        indoc! {"
            def show(a: tuple[int | float, int | float], b: tuple[int | float, int | float]) -> None:
                print(a < b, a <= b, a > b, a >= b)


            show((1, 2.5), (1, 3))
            show((0.5, 2), (0.5, 2))
            show((2, 1), (1, 5.5))
            show((float('nan'), 1), (1, 2))
        "},
    );
}

#[test]
fn an_order_of_uniform_tuples_takes_any_pair_of_classes() {
    same_as_cpython(
        "an_order_of_uniform_tuples_takes_any_pair_of_classes",
        indoc! {"
            xs: list[tuple[int, int] | tuple[int] | tuple[int, int, int] | tuple[bool, float]]
            xs = [(3, 1), (3,), (3, 0, 5), (True, 2.5)]
            print(sorted(xs), min(xs), max(xs))
            print(sorted(xs, reverse=True))
            ys: list[tuple[int, str] | tuple[int] | list[int]] = [(1, 'a'), (0,), [2]]
            print(sorted(ys[:2]))
            print(sorted(ys))
        "},
    );
}

/// The code of an order has no arm for each pair of classes of tuples.
#[test]
fn an_order_grows_with_the_classes_of_tuples() {
    let size = |count: usize| {
        let tuples: String = (1..=count)
            .map(|n| format!("print(({}))\n", "1, ".repeat(n)))
            .collect();
        let source = format!("xs: list[tuple[int, object]] = []\nprint(xs)\n{tuples}");
        let order = "ys: list[tuple[int, int] | tuple[int]] = [(1, 2), (1,)]\nprint(sorted(ys))\n";
        let len = |source: &str| {
            let module = compile(source, Path::new("order.py")).expect("the program compiled");
            module.bytes.len()
        };
        len(&format!("{source}{order}")) - len(&source)
    };
    let (small, large) = (size(4), size(16));
    assert!(large < small + 1500, "{small} and {large} bytes");
}

#[test]
fn tuple_makes_a_tuple_of_any_iterable() {
    same_as_cpython(
        "tuple_makes_a_tuple_of_any_iterable",
        indoc! {"
            d = {2: 'b', 1: 'a'}
            print(tuple(d), tuple(d.keys()), tuple(d.values()), tuple(d.items()))
            print(tuple(range(20)), tuple([1, 2]), tuple({3}))
            print(tuple(x * 2 for x in [1, 2]), tuple(map(lambda x: -x, [1])))
            vazia: list[int] = []
            print(tuple(vazia), len(tuple(vazia)))
            t: tuple[int, ...] = tuple([1, 2])
            print(tuple(t) == t, tuple(t) + (3,))
            print(tuple(), tuple('ab'), tuple((1, 2)), tuple((1, 'a')))
            a, b = tuple('xy')
            print(a, b)

            def f(x: list[int] | range) -> tuple[int, ...]:
                return tuple(x)

            print(f([1]), f(range(2)))
        "},
    );
}

#[test]
fn tuple_of_a_named_tuple_makes_a_new_tuple() {
    same_as_cpython(
        "tuple_of_a_named_tuple_makes_a_new_tuple",
        indoc! {"
            from typing import NamedTuple


            class P(NamedTuple):
                x: int
                y: int


            def f(t: tuple[int, int]) -> tuple[int, int]:
                return tuple(t)


            p = P(1, 2)
            print(tuple(p), f(p), f((3, 4)), tuple(p) == p)
        "},
    );
}

#[test]
fn a_tuple_display_takes_the_items_of_a_starred_iterable() {
    same_as_cpython(
        "a_tuple_display_takes_the_items_of_a_starred_iterable",
        indoc! {"
            from typing import NamedTuple


            class P(NamedTuple):
                x: int
                y: int


            def f(n: int) -> int:
                print('f', n)
                return n


            xs = [1, 2]
            t = (3, 'a')
            print((0, *xs, 3), (*xs,), (*range(3),), (*t, 2), (*t, *t), (*P(1, 2), 5))
            u: tuple[int | str, ...] = (*xs, *t)
            print(u, len(u), u[3])
            print((f(0), *(f(1), f(2)), f(3)))
            print((f(0), *[f(n) for n in range(1, 3)], f(3)))
            a, *b = (*xs, 9)
            print(a, b)
        "},
    );
}

#[test]
fn a_tuple_display_takes_the_characters_of_a_str_and_the_items_of_a_list_literal() {
    same_as_cpython(
        "a_tuple_display_takes_the_characters_of_a_str_and_the_items_of_a_list_literal",
        indoc! {"
            def f(n: int) -> int:
                print('f', n)
                return n


            s = 'ab'
            print((*s, 1), (*'héé', *'', *'\\x41😀'), (0, *[1, 2], 3))
            x = 5
            print((x, *[x, 'a']))
            print((f(0), *[f(1), f(2)], *(f(3),), f(4)))
        "},
    );
}

/// A class of a tuple with a `NamedTuple` as a subclass converts no value
/// of its own, but a new tuple of the class is no `NamedTuple`.
#[test]
fn a_new_tuple_converts_when_a_named_tuple_shares_its_class() {
    same_as_cpython(
        "a_new_tuple_converts_when_a_named_tuple_shares_its_class",
        indoc! {"
            from typing import NamedTuple


            class P(NamedTuple):
                x: int
                y: str


            p = P(1, 'a')
            u: tuple[int | str, ...] = (*p,)
            print(u, len(u), u[1])
            u = (2, 'b')
            print(u, p)
            for c in [True, False]:
                u = (3, 'c') if c else (4, 'd')
                print(u)
            print((u := (5, 'e')), u)
        "},
    );
}

/// A tuple of a fixed length with more than 16 items has the class of a
/// `tuple[T, ...]`.
#[test]
fn a_long_tuple_works_as_a_short_one() {
    same_as_cpython(
        "a_long_tuple_works_as_a_short_one",
        indoc! {"
            t = (1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 'a')
            print(t, len(t), t[0], t[17], t[-1].upper(), t[0] + t[1], t[True])
            print(t[2:4], t[:3] + (1,), t[:17], t[::2], t[1:18][0], t[-1:][0].upper())
            print((t + (1,))[18], t + ('b',), (0,) + t, t * 2 == t + t, () + t)
            print(t == t, t < t, t <= t, t != t[:17], t[:16] < t[:17], t[:16] == t[:17])
            print('a' in t, 99 in t, t.index('a'), t.count(1), {t: 5}[t[:17] + ('a',)])
            for x in t[:2]:
                print(x)
            for x in t:
                print(x, end=' ')
            print(f'{t}', str(t) == repr(t), isinstance(t[3], int))
            i = 3
            print(t[i], t[-i], t[i:], t[i:i + 2])
            n = int('36')
            print(t[n])
        "},
    );
}

#[test]
fn a_long_tuple_gives_each_item_its_type() {
    same_as_cpython(
        "a_long_tuple_gives_each_item_its_type",
        indoc! {"
            from typing import Callable

            def up(s: str) -> str:
                return s.upper()

            t = (1, 'a', None, 2.5, True, [1, 2], {'a': 1}, (1, 'x'), (1, 2, 3), up, range(3), 'b', 'c', 'd', {1}, int, b := 3, ((1, 2), 'x'))
            print(t[0] + 1, t[2], t[3] * 2, t[5][1], t[6]['a'], t[7][1].upper(), t[8][2], list(t[10]), t[17][0][1], b)
            t[5].append(3)
            print(t[5], t[5] is t[5])
        "},
    );
}

#[test]
fn an_unpacking_takes_a_long_tuple() {
    same_as_cpython(
        "an_unpacking_takes_a_long_tuple",
        indoc! {"
            t = (1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 'a')
            a, b, *c = t
            print(a + b, c)
            *c, z = t
            print(z.upper(), len(c))
            a, *c, y, z = t
            print(a, y + 1, z.upper(), c)
            a, b, c1, d, e, f, g, h, i, j, k, l, m, n, o, p, q, r = t
            print(a, r.upper(), q + 1)
            a, b, c1, d, e, f, g, h, i, j, k, l, m, n, o, p, q, r = b, a, c1, d, e, f, g, h, i, j, k, l, m, n, o, p, q, r
            print(a, b, r.upper(), q + 1)
            a, b, c1, d, e, f, g, h, i, j, k, l, m, n, o, p, q, (r, s) = b, a, c1, d, e, f, g, h, i, j, k, l, m, n, o, p, q, (r, 'x')
            print(a, b, r.upper(), s + r)
            xs = [(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, (17, 'b'))]
            for a, *_, w in xs:
                print(a, w[0] + 1, w[1].upper())
        "},
    );
}

#[test]
fn a_starred_item_makes_a_long_tuple() {
    same_as_cpython(
        "a_starred_item_makes_a_long_tuple",
        indoc! {"
            t = (1, 2, 3, 4, 5, 6, 7, 8, 9, 10)
            u = (*t, *t)
            print(u, u[12] + 1)
            v = (*u, 'a', *'bc', *[1, 2])
            print(v, v[20].upper(), len(v))
            w = (*t[:2], 'a')
            print(w)
            print([*u, 1], {*u})
            s = ('a', 'b')
            print((*u[:3], *s)[4].upper())
        "},
    );
}

#[test]
fn an_operation_goes_from_a_short_tuple_to_a_long_one() {
    same_as_cpython(
        "an_operation_goes_from_a_short_tuple_to_a_long_one",
        indoc! {"
            xs = [(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16)]
            for a0, a1, a2, a3, a4, a5, a6, a7, a8, a9, a10, a11, a12, a13, a14, a15, a16 in xs:
                print(a0, a16)
            n = [(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, (16, 'a'))]
            for a0, a1, a2, a3, a4, a5, a6, a7, a8, a9, a10, a11, a12, a13, a14, a15, b in n:
                print(a0, b[1].upper())
            for i, (a0, a1, a2, a3, a4, a5, a6, a7, a8, a9, a10, a11, a12, a13, a14, a15, a16) in enumerate(xs):
                print(i, a0, a16)
            t = (0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15)
            t2 = t + ('a',)
            print(t2[16].upper(), t2[:16] == t, t2[1:] > t, t < t2)
            print([k for k in t2 if k == 'a'], any(k == 3 for k in t2))
            print('%s %s' % t2[:2], '%s' % (t2,))
            match_ = t2 if len(xs) else None
            print(match_ is None, match_)
            lst = list(t2)
            print(lst[16], set(t2) == set(lst), reversed(t2) is None, list(reversed(t2))[0])
            try:
                print(t2[int('17')])
            except IndexError as e:
                print(e)
            def k() -> tuple[int, ...]:
                return (0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16)
            print(k()[3], k() == xs[0], k() < t)
        "},
    );
}

#[test]
fn a_call_takes_more_than_16_args() {
    same_as_cpython(
        "a_call_takes_more_than_16_args",
        indoc! {"
            def f(*args: int) -> int:
                print(args)
                return len(args)

            def g(*args: object) -> None:
                print(args)

            f(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20)
            g(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 'a', 20)
            t = (1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20)
            f(*t)
            f(*t, *t)
            print(*t)
        "},
    );
}

#[test]
fn a_function_takes_and_gives_a_long_tuple() {
    same_as_cpython(
        "a_function_takes_and_gives_a_long_tuple",
        indoc! {"
            def f(x: tuple[int, int, int, int, int, int, int, int, int, int, int, int, int, int, int, int, int] | None) -> tuple[int, int, int, int, int, int, int, int, int, int, int, int, int, int, int, int, int]:
                if x is None:
                    return (1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17)
                return x

            y = f(None)
            print(f(y) == y, f(y)[3])
            xs = [y, f(None)]
            print(xs[0] == xs[1], sorted(xs), xs.index(y), max(xs), {y: 1}[xs[1]])
            print('%d %d %d %d %d %d %d %d %d %d %d %d %d %d %d %d %d' % y)
            print('%d %d' % y)
        "},
    );
}

#[test]
fn an_iterator_goes_over_a_long_tuple() {
    same_as_cpython(
        "an_iterator_goes_over_a_long_tuple",
        indoc! {"
            from typing import Iterator, Callable

            def f(x: tuple[str, int, int, int, int, int, int, int, int, int, int, int, int, int, int, int, int]) -> Iterator[int | str]:
                yield from x
                yield x[0]

            print(list(f(('a', 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17))))
            for i, v in enumerate(('a', 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17)):
                print(i, v, end=';')
            print(list(zip((1, 2), ('a', 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17))))
            g: Callable[[], tuple[str, int, int, int, int, int, int, int, int, int, int, int, int, int, int, int, int]] = lambda: ('a', 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17)
            print(g()[0].upper())
        "},
    );
}

#[test]
fn a_tuple_may_have_thousands_of_items() {
    let items: String = (0..3000)
        .map(|i| match i % 3 {
            0 => format!("{i}, "),
            1 => format!("('a', {i}), "),
            _ => format!("'k{i}', "),
        })
        .collect();
    let source = format!(
        "t = ({items})\nprint(len(t), t[2999].upper(), t[2998][1] + 1, t == t, t < t, t[:3])\n"
    );
    same_as_cpython("a_tuple_may_have_thousands_of_items", &source);
}

#[test]
fn a_tuple_of_another_class_in_a_union_has_a_str() {
    same_as_cpython(
        "a_tuple_of_another_class_in_a_union_has_a_str",
        indoc! {"
            def f(x: tuple[int, str] | tuple[str | None, ...] | str) -> None:
                print(x)
                print(str(x), f'{x}', repr(x))

            f((True, 'a')); f((1, 'b')); f((None, 'c')); f(('d', 'e', 'f')); f('g')
        "},
    );
}

/// The order of a `set` follows the low bits of the `hash` of each item. A
/// tuple of any length and a tuple of a fixed length with the same items
/// have the same `hash`.
#[test]
fn tuples_and_ranges_have_the_hash_of_cpython() {
    same_as_cpython(
        "tuples_and_ranges_have_the_hash_of_cpython",
        indoc! {"
            t: tuple[int, ...] = tuple(range(-3, 4))
            u: tuple[int, ...] = tuple([0, 1])
            print({(), (1,), (-1,), (-2, -1), (0, 1), u, t, (-3, -2, -1, 0, 1, 2, 3)})
            print({((1, 2), (3,)), ((),), ((-1,), ())})
            print({('a', None), (1.5, True)})
            print({(i, -i) for i in range(-20, 20)})
            print({range(0), range(3, 3), range(5), range(1, 2), range(1, 10, 3), range(-5, 5, 2)})
            print({range(i, 2 * i, i % 3 + 1) for i in range(-10, 10)})
        "},
    );
}

/// The `Limit` shows each bit of the `hash`.
#[test]
fn the_hash_of_a_tuple_has_the_bits_of_cpython() {
    stops_at_the_int_limit(
        "the_hash_of_a_tuple_has_the_bits_of_cpython",
        indoc! {"
            print(hash((1, -2, (3,), ())))
        "},
        "",
        1,
        "    print(hash((1, -2, (3,), ())))\n          ~~~~^^^^^^^^^^^^^^^^^^^\n",
        "-643364825431311379",
    );
}

#[test]
fn a_chain_of_comparisons_of_a_tuple_takes_a_call_that_gives_none() {
    succeeds_as_cpython(
        "a_chain_of_comparisons_of_a_tuple_takes_a_call_that_gives_none",
        indoc! {"
            def n() -> None:
                print('n')


            def show(u: tuple[int, int], v: tuple[int, int] | None) -> None:
                print(u != n() != u, n() != u != n(), u == u != n(), v == n() == v)


            def union(x: int | str, y: int | str | None) -> None:
                print(x != n() != x, y == n() == y)


            show((1, 2), None)
            show((1, 2), (1, 2))
            union(1, None)
            union('a', 'b')
        "},
    );
}
