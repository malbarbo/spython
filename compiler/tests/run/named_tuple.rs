//! The classes with the base `NamedTuple`, whose objects are tuples with a
//! name for each item.

use indoc::indoc;

use super::{path, run, same_as_cpython, unsupported};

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
    let name = "a_named_tuple_as_a_tuple_of_another_type_stops_the_program";
    let output = run(
        name,
        indoc! {"
            from typing import NamedTuple

            class P(NamedTuple):
                x: str
                y: str

            def mostra(t: int | tuple[str | None, str]) -> None:
                if not isinstance(t, int):
                    print(t[0])

            mostra(('a', 'b'))
            mostra(P('c', 'd'))
        "},
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "a\n", "stdout");
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        format!(
            "Traceback (most recent call last):\n  \
             File \"{file}\", line 12, in <module>\n    \
             mostra(P('c', 'd'))\n    \
             ~~~~~~^^^^^^^^^^^^^\n  \
             File \"{file}\", line 9, in mostra\n    \
             print(t[0])\n          \
             ^\n\
             spython: the NamedTuple cannot become a tuple of another type\n",
            file = path(name, "py").display()
        ),
        "stderr"
    );
    assert_eq!(output.status.code(), Some(1), "exit code");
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
            "an argument of this type",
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
