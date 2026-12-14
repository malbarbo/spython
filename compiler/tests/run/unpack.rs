//! The unpacking of a value into a tuple or a list of targets.

use indoc::indoc;

use super::{same_as_cpython, unsupported};

#[test]
fn an_assignment_unpacks_a_tuple() {
    same_as_cpython(
        "an_assignment_unpacks_a_tuple",
        indoc! {"
            def ponto() -> tuple[int, str]:
                return (3, 'x')

            a, b = ponto()
            print(a, b)
            a, b = 1, 'y'
            print(a, b)
            c, d = d, c = 5, 6
            print(c, d)
            (e, f), g = (1.5, None), [2]
            f = 'f'
            print(e, f, g)
            [h, i] = 'ab'
            print(h, i)
            j, k = [7, 8]
            print(j, k)
            n = 1
            m, n = n, m = 2, n
            print(m, n)
            t: tuple[int, ...] = (4, 5)
            p, q = t
            print(p, q)
        "},
    );
}

#[test]
fn a_swap_runs_the_value_first() {
    same_as_cpython(
        "a_swap_runs_the_value_first",
        indoc! {"
            a, b = 1, 2
            a, b = b, a
            print(a, b)
            xs = [1, 2, 3]
            i = 0
            i, xs[i] = 2, 9
            print(i, xs)
            xs[0], xs[1] = xs[1], xs[0]
            print(xs)
            ys = [10, 20]
            ys[0], ys[1] = ys
            print(ys)

            class P:
                x: int
                y: int

                def __init__(self, x: int, y: int) -> None:
                    self.x, self.y = x, y

            p = P(1, 2)
            p.x, p.y = p.y, p.x
            print(p.x, p.y)
        "},
    );
}

#[test]
fn a_starred_target_takes_a_list() {
    same_as_cpython(
        "a_starred_target_takes_a_list",
        indoc! {"
            a, *b = (1, 'x', 2.5)
            print(a, b)
            *c, d = [1, 2, 3, 4]
            print(c, d)
            e, *f, g = 'abcde'
            print(e, f, g)
            t: tuple[int, ...] = (1, 2)
            h, *i, j = t
            print(h, i, j)
            *k, = [5]
            print(k)
            l, *m = (1,)
            print(l, m)
        "},
    );
}

#[test]
fn a_for_unpacks_each_item() {
    same_as_cpython(
        "a_for_unpacks_each_item",
        indoc! {"
            pares = [(1, 'a'), (2, 'b')]
            for n, s in pares:
                print(n, s)
            for k, (x, y) in {'p': (1, 2)}.items():
                print(k, x, y)
            print([x + y for x, y in [(1, 2), (3, 4)]])
            print({k: v for k, v in [('a', 1)]})
            for primeiro, *resto in [[1, 2, 3], [4]]:
                print(primeiro, resto)

            def soma(ps: list[tuple[int, int]]) -> int:
                total = 0
                for a, b in ps:
                    total += a * b
                return total

            print(soma([(1, 2), (3, 4)]))
        "},
    );
}

#[test]
fn an_unpacking_with_more_items_raises() {
    same_as_cpython(
        "an_unpacking_with_more_items_raises",
        indoc! {"
            def separa(s: str) -> str:
                x, y = s
                return y + x

            print(separa('ab'))
            print(separa('abc'))
        "},
    );
}

#[test]
fn an_unpacking_with_fewer_items_raises() {
    same_as_cpython(
        "an_unpacking_with_fewer_items_raises",
        indoc! {"
            ts: list[tuple[int, ...]] = [(1, 2), (3,), (4, 5)]
            for p, q in ts:
                print(p, q)
        "},
    );
}

#[test]
fn a_starred_unpacking_with_fewer_items_raises() {
    same_as_cpython(
        "a_starred_unpacking_with_fewer_items_raises",
        indoc! {"
            def pontas(xs: list[int]) -> tuple[int, int]:
                primeiro, *meio, ultimo = xs
                print(meio)
                return primeiro, ultimo

            print(pontas([1, 2, 3, 4]))
            print(pontas([1, 2]))
            t = pontas([1]); print(t)
        "},
    );
}

#[test]
fn a_nested_unpacking_raises_at_its_tuple() {
    same_as_cpython(
        "a_nested_unpacking_raises_at_its_tuple",
        indoc! {"
            def f() -> list[int]:
                return [1]

            a, (b, c) = f(), f()
        "},
    );
}

#[test]
fn an_unpacking_binds_globals_and_captured_names() {
    same_as_cpython(
        "an_unpacking_binds_globals_and_captured_names",
        indoc! {"
            total, nome = 0, ''

            def soma(ps: list[tuple[str, int]]) -> None:
                global total, nome
                for nome, n in ps:
                    total += n

            soma([('a', 1), ('b', 2)])
            print(total, nome)

            def contador() -> int:
                a, b = 1, 2
                f = lambda: a + b
                a, b = b, a + b
                return f()

            print(contador())
            print(sum(x * y for x, y in [(1, 2), (3, 4)]))
            print([r for _, *r in [(1, 2, 3), (4, 5, 6)]])
            xs = [0, 0]
            d = {'a': 0}
            for xs[0], d['a'] in [(1, 2), (3, 4)]:
                print(xs, d)
            v, w = 1, 2
            v, w = 'um', 'dois'
            print(v, w)
            m: int | None = None
            m, k = 3, 4
            print(m, k)
        "},
    );
}

/// A generator, a generator expression, a `dict`, a `set`, a `range` and
/// a `map` unpack through an iterator, and a count of items that does not
/// fit the targets raises `ValueError`, as in CPython.
#[test]
fn an_assignment_unpacks_any_iterable() {
    same_as_cpython(
        "an_assignment_unpacks_any_iterable",
        indoc! {"
            from typing import Iterator


            def g() -> Iterator[int]:
                yield 1
                yield 2


            a, b = g()
            print(a, b)
            xs = [3, 4]
            c, d = (x * 2 for x in xs)
            print(c, d)
            e, *f = g()
            print(e, f)
            try:
                p, q, r = g()
            except ValueError as err:
                print(err)
            try:
                (p,) = g()
            except ValueError as err:
                print(err)
            k1, k2 = {'a': 1, 'b': 2}
            print(k1, k2)
            (s1,) = {5}
            print(s1)
            v1, v2 = {'a': 1, 'b': 2}.values()
            print(v1, v2)
            r1, r2, r3 = range(3)
            print(r1, r2, r3)
            m1, m2 = map(str, [1, 2])
            print(m1, m2)
        "},
    );
}

/// A variable that holds a new tuple and that the program reads only by
/// its fields becomes one variable per field, in a function and in the
/// module. A variable read whole, or by an index that the checker does
/// not know, keeps the tuple.
#[test]
fn a_tuple_read_by_its_fields_is_one_variable_per_field() {
    same_as_cpython(
        "a_tuple_read_by_its_fields_is_one_variable_per_field",
        indoc! {"
            def divide(a: int, b: int) -> tuple[int, int]:
                return a // b, a % b


            def nome(n: int) -> tuple[str, None, float]:
                return str(n), None, n / 2


            def soma(n: int) -> int:
                total = 0
                for i in range(n):
                    q, r = divide(i * 7, 3)
                    total += q * r
                t: tuple[int, str] = (n, 'n')
                t = (t[0] + 1, t[1] * 2)
                u = divide(n, 2)
                print(t[0], t[1], u[0], u[1], t)
                v = divide(n, 3)
                print(v[n % 2], v)
                return total


            def troca(n: int) -> tuple[int, int]:
                p: tuple[int, int] = (n, n + 1)
                p = (p[1], p[0])
                print(p[0], p[1])
                p = (p[1] * 10, p[0])
                return p


            print(soma(10), troca(4))
            q, r = divide(17, 5)
            print(q, r)
            def usa(n: int) -> None:
                for i in range(n):
                    t = nome(i)
                    print(t[0], t[1], t[2])


            usa(3)
            x, (y, z) = 1, divide(8, 3)
            print(x, y, z)
            w = divide(9, 2)
            print(w[0], w)
        "},
    );
}

/// A field of a tuple that no read reads spreads too, so the assignment
/// makes no tuple for it.
#[test]
fn a_field_that_no_read_reads_spreads() {
    same_as_cpython(
        "a_field_that_no_read_reads_spreads",
        indoc! {"
            def inner(n: int) -> tuple[int, tuple[int, list[int]]]:
                return n, (n, [n])


            def usa(n: int) -> None:
                for i in range(n):
                    t = inner(i)
                    print(t[0])
                    u = inner(i + 10)
                    print(u[1][1])


            usa(3)
        "},
    );
}

#[test]
fn an_unpacking_of_a_list_assigns_to_fields() {
    same_as_cpython(
        "an_unpacking_of_a_list_assigns_to_fields",
        indoc! {"
            class P:
                z: str = 'z'

            class C:
                def __init__(self, xs: list[int | str], ys: list[str | None], ps: list[P]) -> None:
                    self.a: object = None
                    self.b: int | str = 1
                    self.x: str | None = None
                    self.y: str | None = ''
                    self.v = ''
                    self.a, self.b = xs
                    self.x, self.y = ys
                    self.p, self.q = ps
                    self.k, *self.r = 'a b c'.split()
                    self.p.z, self.w = 'a b'.split()
                    for self.v, P.z in [('c', 'd')]:
                        print(self.v, P.z)

                @property
                def w(self) -> str:
                    return self.v

                @w.setter
                def w(self, v: str) -> None:
                    self.v = v + '!'

            c = C([1, 'a'], ['b', None], [P(), P()])
            print(c.a, c.b, c.x, c.y, c.p.z.upper(), c.q.z, c.k.upper(), c.r, c.w, c.v)
            c.p.z, (c.q.z, c.k) = 'x', 'y z'.split()
            print(c.p.z, c.q.z, c.k)
        "},
    );
}

/// Each target of a chained assignment unpacks the value of the
/// assignment, and the first one takes the items of a generator.
#[test]
fn each_target_of_a_chained_assignment_unpacks_a_generator() {
    same_as_cpython(
        "each_target_of_a_chained_assignment_unpacks_a_generator",
        indoc! {"
            from typing import Iterator


            def g() -> Iterator[int]:
                yield 1
                yield 2


            a, b = c = g()
            print(a, b, list(c))
        "},
    );
}

/// A nested target or the target of a `for` has no node for the value it
/// unpacks, and a generator has no class that says how it iterates.
#[test]
fn a_generator_in_a_nested_target_is_unsupported() {
    let source = indoc! {"
        from typing import Iterator


        def g() -> Iterator[int]:
            yield 1
            yield 2


        (p, q), r = (g(), 3)
        print(p, q, r)
    "};
    assert_eq!(unsupported(source), "an unpacking of a value of this type");
}
