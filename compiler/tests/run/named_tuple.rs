//! The classes with the base `NamedTuple`, whose objects are tuples with a
//! name for each item.

use indoc::indoc;

use super::{
    run, same_as_cpython, stops_at_the_named_tuple_limit, succeeds_as_cpython, unsupported,
};

#[test]
fn a_named_tuple_is_a_tuple_with_names() {
    same_as_cpython(
        "a_named_tuple_is_a_tuple_with_names",
        indoc! {"
            from typing import NamedTuple

            class Ponto(NamedTuple):
                x: int
                y: int = 0

            class Vazio(NamedTuple):
                pass

            p = Ponto(1, 2)
            print(p, p.x, p.y, p[1], p[-1], len(p), Ponto(5), Ponto(y=3, x=4))
            print(repr(p), str(p), f'{p}', f'{p!r}', [p])
            a, b = p
            print(a, b)
            for v in p:
                print(v)
            print(p == (1, 2), p == Ponto(1, 2), p != Ponto(1, 3), p < Ponto(1, 3))
            print((1, 2) == p, p < (1, 5), 2 in p, 3 in p, p.count(1), p.index(2))
            print(p + (5,), p * 2, p[0:1], p[::-1])
            d = {p: 'p'}
            print(d[Ponto(1, 2)], d, Ponto(1, 2) in d)
            ps = [Ponto(2, 1), Ponto(1, 5), Ponto(1, 2)]
            ps.sort()
            print(ps, max(ps), isinstance(p, Ponto))
            v = Vazio()
            print(v, len(v), bool(v), v == ())
        "},
    );
}

/// A `NamedTuple` goes where a tuple of the types of its fields goes, and
/// keeps its class there.
#[test]
fn a_named_tuple_goes_where_its_tuple_goes() {
    same_as_cpython(
        "a_named_tuple_goes_where_its_tuple_goes",
        indoc! {"
            from typing import NamedTuple

            class Ponto(NamedTuple):
                x: int
                y: int

            class Segmento(NamedTuple):
                a: Ponto
                b: Ponto
                nome: str = 'seg'

            def soma(t: tuple[int, int]) -> int:
                print(t)
                return t[0] + t[1]

            def mostra(x: int | tuple[int, int]) -> None:
                if isinstance(x, int):
                    print('int', x)
                else:
                    print('tupla', x, x[1])

            p = Ponto(3, 4)
            print(soma(p), soma((5, 6)))
            mostra(p)
            mostra((7, 8))
            mostra(2)
            s = Segmento(p, Ponto(1, 0))
            print(s, s.a.x, s[1][0], s.nome)
            primeiro, *resto = s
            print(primeiro, resto)
            xs: list[object] = [p, (3, 4), 'a', s]
            print(xs, xs[0] == xs[1], xs[1] == xs[0], xs[0] == p)
            talvez: Ponto | None = None
            print(talvez)
            talvez = p
            print(talvez)
            t: tuple[int, int] = p
            print(t, t == p)
        "},
    );
}

/// A `NamedTuple` takes any default, a list too, which its objects share.
/// Its `__repr__` and its `__str__` take the place of the ones of
/// `collections`.
#[test]
fn a_named_tuple_has_methods_and_defaults() {
    same_as_cpython(
        "a_named_tuple_has_methods_and_defaults",
        indoc! {"
            from typing import NamedTuple

            def padrao(n: int) -> int:
                print('padrão', n)
                return n

            class Ponto(NamedTuple):
                x: int
                y: int = padrao(0)

                def norma(self) -> int:
                    return self.x * self.x + self.y * self.y

            class C(NamedTuple):
                nome: str
                xs: list[int] = []

                def __repr__(self) -> str:
                    return 'C ' + self.nome

                def __str__(self) -> str:
                    return 'str de C'

            class L(NamedTuple):
                xs: list[object]

            print(Ponto(3, 4).norma(), Ponto(1).norma())
            c = C('c')
            c.xs.append(1)
            print(c, repr(c), [c], C('d').xs)
            l = L([])
            l.xs.append(l)
            print(l, (l,))
        "},
    );
}

/// The `__repr__` of `collections` gives the `repr` of each field, which
/// may raise.
#[test]
fn the_repr_of_a_field_of_a_named_tuple_raises() {
    same_as_cpython(
        "the_repr_of_a_field_of_a_named_tuple_raises",
        indoc! {"
            from typing import NamedTuple

            class A:
                def __repr__(self) -> str:
                    raise ValueError('a')

            class P(NamedTuple):
                x: int
                a: A

            print(P(1, A()))
        "},
    );
}

/// A new tuple of another type would lose the class of a `NamedTuple`, so
/// the program stops where the checker narrows a union to such a type.
/// A `NamedTuple` of `int` is a tuple of `int | str` too, since both keep
/// an `int` in the uniform value.
#[test]
fn a_named_tuple_of_int_is_a_tuple_of_a_union() {
    same_as_cpython(
        "a_named_tuple_of_int_is_a_tuple_of_a_union",
        indoc! {"
            from typing import NamedTuple

            class P(NamedTuple):
                x: int
                y: int

            def mostra(t: int | tuple[int | str, int]) -> None:
                if not isinstance(t, int):
                    print(t[0])

            mostra(('a', 1))
            mostra(P(2, 3))
        "},
    );
}

#[test]
fn a_named_tuple_as_a_tuple_of_another_type_stops_the_program() {
    stops_at_the_named_tuple_limit(
        "a_named_tuple_as_a_tuple_of_another_type_stops_the_program",
        indoc! {"
            from typing import NamedTuple

            class P(NamedTuple):
                x: str
                y: str

            def mostra(t: int | tuple[str | None, str]) -> None:
                if not isinstance(t, int):
                    u = t
                    print(u)

            mostra(('a', 'b'))
            mostra(P('c', 'd'))
        "},
        "('a', 'b')\n",
        "  File \"{file}\", line 13, in <module>\n    \
         mostra(P('c', 'd'))\n    \
         ~~~~~~^^^^^^^^^^^^^\n  \
         File \"{file}\", line 9, in mostra\n    \
         u = t\n        \
         ^\n",
    );
}

/// A field of `int` keeps its value in the uniform value, so a
/// `NamedTuple` of `int` goes where a tuple of `int | str` goes.
#[test]
fn a_named_tuple_of_int_is_a_tuple_of_a_wider_type() {
    same_as_cpython(
        "a_named_tuple_of_int_is_a_tuple_of_a_wider_type",
        indoc! {"
            from typing import NamedTuple

            class P(NamedTuple):
                x: int
                y: int

            def f(t: tuple[int | str, int]) -> None:
                print(t, t[0])

            f(P(1, 2))
            t: tuple[int, int] = P(3, 4)
            u: tuple[int | str, int] = t
            print(u)
        "},
    );
}

#[test]
fn a_named_tuple_as_a_wider_tuple_is_unsupported() {
    for (source, what) in [
        (
            indoc! {"
                from typing import NamedTuple

                class P(NamedTuple):
                    x: str
                    y: str

                def f(t: tuple[str | None, str]) -> None:
                    print(t)

                f(P('a', 'b'))
            "},
            "an argument of this type: P",
        ),
        // A tuple of the types of the fields of a `NamedTuple` may be one.
        (
            indoc! {"
                from typing import NamedTuple

                class P(NamedTuple):
                    x: str
                    y: str

                t: tuple[str, str] = P('a', 'b')
                u: tuple[str | None, str] = t
                print(u)
            "},
            "a variable with values of two types",
        ),
        (
            indoc! {"
                from typing import NamedTuple

                class P(NamedTuple):
                    x: int

                t: tuple[int, ...] = P(1)
                print(t)
            "},
            "a variable with values of two types",
        ),
        (
            indoc! {"
                from typing import NamedTuple

                class P(NamedTuple):
                    x: int

                class Q(P):
                    pass

                print(Q(1))
            "},
            "a NamedTuple as a base",
        ),
        (
            indoc! {"
                from typing import NamedTuple

                class P(NamedTuple):
                    x: int

                    def __hash__(self) -> int:
                        return 1
            "},
            "a special method in a NamedTuple",
        ),
    ] {
        assert_eq!(unsupported(source), what, "{source}");
    }
}

#[test]
fn a_named_tuple_with_more_than_16_fields_works_with_a_tuple() {
    same_as_cpython(
        "a_named_tuple_with_more_than_16_fields_works_with_a_tuple",
        indoc! {"
            from typing import NamedTuple

            class N(NamedTuple):
                a: int
                b: int
                c: int
                d: int
                e: int
                f: int
                g: int
                h: int
                i: int
                j: int
                k: int
                l: int
                m: int
                n: int
                o: int
                p: int
                q: int
                r: str = 'r'

            n = N(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17)
            print(n, n.r.upper(), n[17].upper(), n[:2], n[:17], n[1:18], len(n))
            print(n + (1,), (1,) + n, n * 1, n == n, n < n, 'r' in n, n.index('r'))
            print(n == (1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 'r'))
            print((1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 's') > n)
            print(tuple(n), (*n,), [*n])
            a, b, *_ = n
            print(a, b)
            w: tuple[int, int, int, int, int, int, int, int, int, int, int, int, int, int, int, int, int, str]
            w = (1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 'r')
            print({w: 1}[w], w in [w], n in [n], w < n, n <= w, {n: 2}[n])
        "},
    );
}

#[test]
fn a_named_tuple_with_more_than_16_fields_as_a_tuple_is_unsupported() {
    let fields: String = (0..17).map(|i| format!("    f{i}: int = 0\n")).collect();
    let source = format!(
        "from typing import NamedTuple\n\nclass N(NamedTuple):\n{fields}\nt: tuple[int, ...] = N()\n"
    );
    assert_eq!(unsupported(&source), "a variable with values of two types");
}

/// The `hash` of a tuple takes the ones of its items, which may be of its own
/// class.
#[test]
fn a_named_tuple_with_a_field_of_its_class_has_a_hash() {
    same_as_cpython(
        "a_named_tuple_with_a_field_of_its_class_has_a_hash",
        indoc! {"
            from typing import NamedTuple


            class No(NamedTuple):
                v: int
                prox: 'No | None' = None


            class M(NamedTuple):
                v: int
                ms: 'tuple[M, ...]' = ()


            d = {No(1, No(2)): 1, No(1): 2}
            print(d[No(1, No(2))], No(1, No(3)) in d, {No(4, No(5))})
            print(len({M(1, (M(2),)), M(1, (M(2),)), M(1)}))
        "},
    );
}

/// A method or a field `index` or `count` of a `NamedTuple` comes first also
/// when the type of the receiver is a tuple or a `Sequence`.
#[test]
fn index_and_count_of_a_named_tuple_replace_the_ones_of_tuple() {
    succeeds_as_cpython(
        "index_and_count_of_a_named_tuple_replace_the_ones_of_tuple",
        indoc! {"
            from typing import NamedTuple, Sequence


            class N(NamedTuple):
                x: int

                def index(self, v: object, a: object = 0, b: object = 9, /) -> int:
                    return 42

                def count(self, v: object, /) -> int:
                    return 43


            class F(NamedTuple):
                count: int


            def value(n: int) -> int:
                print('value', n)
                return n


            def sequence(s: Sequence[int]) -> None:
                print(s.index(1), s.index(1, 0, 3))
                print(s.count(value(1)))


            def fixed(s: tuple[int], o: tuple[int] | None) -> None:
                print(s.index(1), s.index(value(1), 0))
                if o is not None:
                    print(o.count(1))
                print(s.count(value(1)))


            def union(s: tuple[int] | list[int]) -> None:
                print(s.index(1), s.count(value(1)))


            n = N(1)
            union(n)
            union([1])
            union((1,))
            print(n.index(1), n.count(1), F(3).count)
            sequence(n)
            sequence([1])
            sequence((1, 1))
            fixed(n, n)
            fixed((1,), None)
            for show in [lambda: sequence(F(1)), lambda: fixed(F(1), None), lambda: fixed((1,), F(1)), lambda: union(F(1))]:
                try:
                    show()
                except TypeError as e:
                    print(e)
        "},
    );
}

/// No finite object of `N` exists, and the program may still name the class.
#[test]
fn a_named_tuple_may_have_a_field_of_its_own_class() {
    succeeds_as_cpython(
        "a_named_tuple_may_have_a_field_of_its_own_class",
        indoc! {r#"
            from typing import Iterator, NamedTuple


            class N(NamedTuple):
                v: int
                n: "N"


            class A(NamedTuple):
                v: int
                b: "B"


            class B(NamedTuple):
                a: A
                t: tuple[int, int]


            class T(NamedTuple):
                v: int
                kids: "tuple[T, ...]"
                pair: "tuple[int, T] | None"


            def same(n: N) -> N:
                return n


            def through(n: A) -> A:
                m = n
                k = m.b
                return k.a


            def total(xs: list[A]) -> int:
                s = 0
                for x in xs:
                    v, b = x
                    s += v + b.t[0]
                return s


            def show(c: bool, xs: list[N]) -> None:
                if c:
                    y = xs[0]
                    z = y.n.n.v
                    print(y == y, z, repr(y), hash(y), y < y)
                try:
                    for x in xs:
                        print(x)
                finally:
                    print('end')


            def first(xs: list[N]) -> N:
                try:
                    return xs[0]
                finally:
                    print('first')


            def items(xs: list[N]) -> Iterator[N]:
                y = xs[0]
                yield y
                yield y


            print(total([]))
            show(False, [])
            try:
                first([])
            except IndexError as e:
                print(e)
            try:
                print(list(items([])))
            except IndexError as e:
                print(e)
            t = T(1, (T(2, (), None),), (1, T(4, (), None)))
            print(t, t.kids[0].v, t == t)
        "#},
    );
}

#[test]
fn a_call_of_a_field_with_the_name_of_a_method_of_tuple_calls_its_function() {
    succeeds_as_cpython(
        "a_call_of_a_field_with_the_name_of_a_method_of_tuple_calls_its_function",
        indoc! {"
            from typing import Callable, NamedTuple


            class E(NamedTuple):
                index: Callable[[int], int]
                count: Callable[[str, int], str]
                other: Callable[[int], int]


            def double(x: int) -> int:
                return 2 * x


            def repeat(s: str, n: int) -> str:
                return s * n


            e = E(double, repeat, lambda x: x + 1)
            print(e.index(4), e.count('ab', 2), e.other(1))
        "},
    );
}

/// The call finds the field in place of the method only when the object is
/// of the class, so a program where none is runs.
#[test]
fn a_field_named_index_of_any_type_lets_the_method_of_a_tuple_run() {
    succeeds_as_cpython(
        "a_field_named_index_of_any_type_lets_the_method_of_a_tuple_run",
        indoc! {"
            from enum import Enum
            from typing import Callable, NamedTuple, Sequence


            class Color(Enum):
                RED = 1


            class A(NamedTuple):
                name: str
                index: int | None


            class B(NamedTuple):
                index: Color


            class C(NamedTuple):
                index: list[int]


            class D(NamedTuple):
                index: tuple[int, str] | dict[str, int]


            class E(NamedTuple):
                index: Callable[[int], int]


            def optional(t: tuple[str, int | None]) -> int:
                return t.index(None)


            def member(t: tuple[Color]) -> int:
                return t.index(Color.RED)


            def callable_item(t: tuple[Callable[[int], int]], f: Callable[[int], int]) -> int:
                return t.index(f)


            def sequence(t: Sequence[object]) -> int:
                return t.index(1)


            def double(x: int) -> int:
                return 2 * x


            print(optional(('a', None)), member((Color.RED,)), sequence((0, 1)))
            print(callable_item((double,), double), E(double).index(4))
            for show in [
                lambda: optional(A('a', None)),
                lambda: optional(A('a', 1)),
                lambda: member(B(Color.RED)),
                lambda: sequence(A('a', None)),
                lambda: sequence(B(Color.RED)),
                lambda: sequence(C([1])),
                lambda: sequence(D((1, 'a'))),
                lambda: sequence(D({'a': 1})),
            ]:
                try:
                    print(show())
                except TypeError as e:
                    print(e)
        "},
    );
}

/// A read of the items alone does not show the class of the tuple, so a
/// `NamedTuple` gives them where the checker narrows a union to a tuple of
/// other types, in a variable and in a field.
#[test]
fn a_narrowed_named_tuple_gives_its_items() {
    same_as_cpython(
        "a_narrowed_named_tuple_gives_its_items",
        indoc! {"
            from typing import NamedTuple


            class P(NamedTuple):
                a: str
                b: str


            class H:
                v: int | tuple[str | None, str]

                def __init__(self, v: int | tuple[str | None, str]) -> None:
                    self.v = v


            def show(a: str | None, b: str) -> str:
                return str(a) + b


            def local(v: int | tuple[str | None, str]) -> None:
                if isinstance(v, int):
                    return
                print(len(v), v[0], v[-1], v[:1], [x for x in v], {x: 1 for x in v})
                for x in v:
                    print(x)
                print(sorted(v, key=str), sorted(v, key=str, reverse=True))
                print(max(v, key=str), min(v, key=str), any(v), all(v), bool(v), not v)
                print(v.count('x'), v.index('y'), 'x' in v)
                print(v == ('x', 'y'), ('x', 'y') == v, v != ('x', 'y'), v == (None, 'y'))
                print(v * 2, 2 * v, v + (1,), v + v)
                a, b = c, d = v
                print(a, b, c, d)
                e, *g = v
                print(e, g, (*v, 1), [*v], len({*v}), show(*v))
                print(list(v), tuple(v), len(set(v)), len(frozenset(v)))
                print(list(enumerate(v, 1)), list(zip(v, v)), list(reversed(v)))
                print(list(map(str, v)), list(filter(None, v)), next(iter(v)))
                xs: list[str | None] = [None]
                xs.extend(v)
                xs += v
                print(xs, '%s and %s' % v, dict.fromkeys(v, 1))
                print(sum(len(str(x)) for x in v), {'x'}.union(v) == {'x', 'y'})
                print(v, str(v), f'{v!r}')
                if v:
                    print('true')


            def field(h: H) -> None:
                if isinstance(h.v, int):
                    return
                print(len(h.v), h.v[0], h.v[-1], h.v[:1], [x for x in h.v], {x: 1 for x in h.v})
                for x in h.v:
                    print(x)
                print(sorted(h.v, key=str), sorted(h.v, key=str, reverse=True))
                print(max(h.v, key=str), min(h.v, key=str), any(h.v), all(h.v), bool(h.v), not h.v)
                print(h.v.count('x'), h.v.index('y'), 'x' in h.v)
                print(h.v == ('x', 'y'), ('x', 'y') == h.v, h.v != ('x', 'y'), h.v == (None, 'y'))
                print(h.v * 2, 2 * h.v, h.v + (1,), h.v + h.v)
                a, b = c, d = h.v
                print(a, b, c, d)
                e, *g = h.v
                print(e, g, (*h.v, 1), [*h.v], len({*h.v}), show(*h.v))
                print(list(h.v), tuple(h.v), len(set(h.v)), len(frozenset(h.v)))
                print(list(enumerate(h.v, 1)), list(zip(h.v, h.v)), list(reversed(h.v)))
                print(list(map(str, h.v)), list(filter(None, h.v)), next(iter(h.v)))
                xs: list[str | None] = [None]
                xs.extend(h.v)
                xs += h.v
                print(xs, '%s and %s' % h.v, dict.fromkeys(h.v, 1))
                print(sum(len(str(x)) for x in h.v), {'x'}.union(h.v) == {'x', 'y'})
                print(h.v, str(h.v), f'{h.v!r}')
                if h.v:
                    print('true')


            for v in [('x', 'y'), P('x', 'y')]:
                local(v)
                field(H(v))
        "},
    );
}

/// The conversion to a tuple of other types would lose a `count` of the
/// class.
#[test]
fn a_narrowed_named_tuple_with_a_count_of_its_own_stops_the_program() {
    stops_at_the_named_tuple_limit(
        "a_narrowed_named_tuple_with_a_count_of_its_own_stops_the_program",
        indoc! {"
            from typing import NamedTuple


            class P(NamedTuple):
                a: str
                b: str

                def count(self, x: object) -> int:
                    return 9


            def f(v: int | tuple[str | None, str]) -> None:
                if isinstance(v, int):
                    return
                print(v.index('y'))
                print(v.count('x'))


            f(('x', 'y'))
            f(P('x', 'y'))
        "},
        "1\n1\n1\n",
        "  File \"{file}\", line 20, in <module>\n    \
         f(P('x', 'y'))\n    \
         ~^^^^^^^^^^^^^\n  \
         File \"{file}\", line 16, in f\n    \
         print(v.count('x'))\n          \
         ^\n",
    );
}

/// The read of the field stops, and the value does not go on to a variable
/// of a type that does not hold it.
#[test]
fn a_field_that_changed_after_the_test_of_a_tuple_stops_at_the_read() {
    let source = indoc! {r#"
        from typing import NamedTuple


        class N(NamedTuple):
            a: int


        class H:
            v: int | tuple[str | None, str]

            def __init__(self, v: int | tuple[str | None, str]) -> None:
                self.v = v


        def change(h: H) -> None:
            h.v = 3


        def f(h: H) -> None:
            if isinstance(h.v, int):
                return
            change(h)
            x: str | tuple[str | None, str] = h.v
            print(x)


        print(N(1))
        f(H(("a", "b")))
    "#};
    let output = run("a_field_changed_after_the_test_of_a_tuple", source);
    let end = "\nspython: the field 'v' changed after the test that narrowed its type\n";
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.ends_with(end), "{stderr}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "N(a=1)\n");
}

/// The value of a field keeps its class in a variable of a wider type.
#[test]
fn a_field_narrowed_to_a_tuple_keeps_a_named_tuple() {
    same_as_cpython(
        "a_field_narrowed_to_a_tuple_keeps_a_named_tuple",
        indoc! {r#"
            from typing import NamedTuple


            class P(NamedTuple):
                a: str
                b: str


            class H:
                def __init__(self, v: int | tuple[str | None, str]) -> None:
                    self.v: int | tuple[str | None, str] = v


            def f(h: H) -> None:
                if isinstance(h.v, int):
                    return
                x: object = h.v
                print(x, [h.v], x == ("x", "y"))


            f(H(("x", "y")))
            f(H(P("x", "y")))
        "#},
    );
}

/// The `count` of `P` does not take the `int` of the calls. The first call
/// never gets a `P`, and the second one stops the program when it does.
#[test]
fn a_count_that_does_not_take_the_value_stops_only_its_class() {
    let output = run(
        "a_count_that_does_not_take_the_value_stops_only_its_class",
        indoc! {"
            from typing import NamedTuple, Sequence


            class P(NamedTuple):
                a: str
                b: str

                def count(self, x: str) -> int:
                    return 7


            def f(xs: Sequence[int]) -> int:
                return xs.count(1)


            def g(xs: Sequence[object]) -> int:
                return xs.count(1)


            print(f([1, 2]), g([1, 1]), P('a', 'b').count('a'))
            g(P('a', 'b'))
        "},
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "1 2 7\n", "stdout");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.ends_with(
            "spython: the wasmgc backend does not support a method index or count with these parameters\n"
        ),
        "{stderr}"
    );
}
