//! The type variables of the program.

use indoc::indoc;

use super::{same_as_cpython, unsupported_at};

/// The classes of the tests with a bound.
const ANIMALS: &str = indoc! {"
    from typing import Callable


    class Animal:
        def __init__(self, nome: str) -> None:
            self.nome = nome

        def fala(self) -> str:
            return self.nome


    class Cao(Animal):
        def late(self) -> str:
            return self.nome + '!'
"};

/// A place that holds a value of a type variable takes a value of every
/// type, and the caller reads the value as the type that it gave.
#[test]
fn a_type_variable_keeps_the_type_of_the_caller() {
    same_as_cpython(
        "a_type_variable_keeps_the_type_of_the_caller",
        indoc! {"
            def same[T](x: T) -> T:
                return x


            def first[T](xs: list[T]) -> T:
                y = xs[0]
                return y


            def pair[A, B](a: A, b: B) -> tuple[B, A]:
                t: tuple[B, A] = (b, a)
                return t


            print(same(3) + 1, same('a') + 'b', not same(True), same(2.5) * 2, same(None))
            print(first([1, 2]) + 1, first(['x']).upper(), first([[1], [2]])[0])
            s, n = pair(1, 'um')
            print(s.upper(), n + 1, pair(True, 1.5))
        "},
    );
}

/// A bound that is a class of the program does not change what the place
/// holds, and the body reads the methods of the bound.
#[test]
fn a_bound_of_a_class_keeps_the_class_of_the_caller() {
    same_as_cpython(
        "a_bound_of_a_class_keeps_the_class_of_the_caller",
        &format!(
            "{ANIMALS}{}",
            indoc! {"


                def dois[A: Animal](a: A) -> tuple[A, A]:
                    print(a.fala())
                    t = (a, a)
                    x, y = t
                    print(x.fala(), t[1].fala())
                    return x, y


                def aplica[A: Animal](f: Callable[[A], str], a: A) -> str:
                    g = f
                    return f(a) + g(a)


                def talvez[A: Animal](a: A | None, outro: A) -> A:
                    if a is None:
                        return outro
                    print(a.fala())
                    return a


                def todos[A: Animal](xs: list[A]) -> A:
                    for x in xs:
                        print(x.fala())
                    ultimo: A = xs[-1]
                    return ultimo


                def usa(c: Cao) -> str:
                    return c.late()


                c = Cao('rex')
                p, q = dois(c)
                print(p.late(), q is c)
                t = dois(c)
                print(t[0].late())
                print(aplica(usa, c), aplica(lambda x: x.late(), c))
                print(talvez(None, c).late(), talvez(c, Cao('b')).late())
                print(todos([Cao('a'), c]).late())
            "}
        ),
    );
}

/// The body reads a value as the type of the bound or as one of the
/// constraints.
#[test]
fn a_bound_and_a_constraint_give_their_operations() {
    same_as_cpython(
        "a_bound_and_a_constraint_give_their_operations",
        indoc! {"
            from typing import Callable


            def alto[S: str](s: S) -> tuple[S, str]:
                return s, s.upper()


            def soma[N: int](xs: list[N], n: N) -> int:
                return sum(xs) + n


            def tipo[T: (int, str)](x: T) -> T:
                if isinstance(x, str):
                    print('str', x.upper())
                return x


            def usa[S: str](f: Callable[[S], S], s: S) -> S:
                return f(s)


            def dobra(s: str) -> str:
                return s + s


            print(alto('a'), alto('b')[0] + 'c')
            print(soma([1, 2], 3), soma([True], False))
            print(tipo(1) + 1, tipo('a') + 'b')
            print(usa(dobra, 'x') + 'y')
        "},
    );
}

/// A test of the type of a value of a type variable narrows the bound.
#[test]
fn a_test_narrows_the_bound_of_a_type_variable() {
    same_as_cpython(
        "a_test_narrows_the_bound_of_a_type_variable",
        indoc! {"
            class A:
                n = 3


            def f[T](x: T) -> T:
                if isinstance(x, str):
                    print(x.upper())
                    return x
                if isinstance(x, A):
                    print(x.n)
                elif isinstance(x, list):
                    print(len(x))
                elif x is None:
                    print('none', x)
                else:
                    print(x)
                return x
            f('a')
            f(A())
            f([1])
            f(None)
            print(f(2) + 1)


            def g[T: str | None](x: T) -> T:
                if x is None:
                    print('none')
                else:
                    print(x.upper())
                if x:
                    print(len(x))
                if not isinstance(x, str):
                    return x
                print(x + 'b')
                return x
            print(g('a').upper(), g(None))


            def h[T: (int, str)](x: T) -> T:
                if isinstance(x, int):
                    print(x + 1)
                else:
                    print(x.upper())
                return x
            print(h(1), h('a'))
        "},
    );
}

/// A `TypeVar` is a value that stands for a type, and a function with one
/// is the function with a type parameter.
#[test]
fn a_type_var_is_a_type_variable() {
    same_as_cpython(
        "a_type_var_is_a_type_variable",
        indoc! {"
            from typing import TypeVar


            class A:
                def nome(self) -> str:
                    return 'A'


            class B(A):
                pass


            T = TypeVar('T')
            S = TypeVar('S', bound=A)
            N = TypeVar('N', int, str)


            def same(x: T) -> T:
                return x


            def chama(a: S) -> S:
                print(a.nome())
                return a


            def dois(x: N) -> list[N]:
                return [x, x]


            print(same(1) + 1, same('a') + 'b')
            b = B()
            print(chama(b) is b)
            print(dois(1)[0] + 1, dois('a')[1] + 'b')
        "},
    );
}

/// A generic function is a value, a method, a generator, a closure and a
/// function that calls itself, and gathers its arguments.
#[test]
fn a_generic_function_has_every_form_of_a_function() {
    same_as_cpython(
        "a_generic_function_has_every_form_of_a_function",
        indoc! {"
            from typing import Callable, Iterator


            def junta[T](*xs: T, fim: T | None = None) -> list[T]:
                ys = list(xs)
                if fim is not None:
                    ys.append(fim)
                return ys


            def cada[T](xs: list[T], n: int = 2) -> Iterator[T]:
                for _ in range(n):
                    yield from xs


            def guarda[T](x: T) -> Callable[[], T]:
                def f() -> T:
                    return x

                return f


            def ultimo[T](xs: list[T], i: int = 0) -> T:
                if i == len(xs) - 1:
                    return xs[i]
                return ultimo(xs, i + 1)


            def aplica[A, B](f: Callable[[A], B], x: A) -> B:
                return f(x)


            def agrupa[K, V](ks: list[K], vs: list[V]) -> list[tuple[K, V]]:
                return [(k, v) for k, v in zip(ks, vs)]


            class C:
                def dois[T](self, x: T) -> tuple[T, T]:
                    return x, x

                @staticmethod
                def um[T](x: T) -> T:
                    return x


            print(junta(1, 2)[0] + 1, junta('a', fim='b'))
            print([x + 1 for x in cada([1, 2])], [s.upper() for s in cada(['a'], 3)])
            print(guarda('a')() + 'b', guarda(True)())
            print(ultimo([1, 2, 3]) + 1)
            print(aplica(lambda n: str(n) + '!', 3), aplica(lambda s: not s, ''))
            for k, v in agrupa(['a', 'b'], [1, 2]):
                print(k.upper(), v + 1)
            a, b = C().dois('x')
            print(a + b, C.um(3) + 1)
            f = ultimo
            print(f(['x', 'y']).upper())
            print(aplica(ultimo, [1, 5]))
        "},
    );
}

/// An error in a generic function has the traceback of CPython.
#[test]
fn an_error_in_a_generic_function_raises() {
    same_as_cpython(
        "an_error_in_a_generic_function_raises",
        indoc! {"
            def nesimo[T](xs: list[T], i: int) -> T:
                return xs[i]


            print(nesimo(['a'], 0).upper())
            print(nesimo([1], 3))
        "},
    );
}

#[test]
fn a_type_parameter_for_many_types_is_unsupported() {
    let source = "def f[*Ts](*xs: *Ts) -> None:\n    pass\n";
    assert_eq!(unsupported_at(source), ("a TypeVarTuple".to_owned(), "*Ts"));
    let source = "from typing import TypeVarTuple\n";
    assert_eq!(
        unsupported_at(source),
        ("an import of this name".to_owned(), "TypeVarTuple")
    );
    let source = "from typing import ParamSpec\n";
    assert_eq!(
        unsupported_at(source),
        ("an import of this name".to_owned(), "ParamSpec")
    );
}

/// A bound of a builtin type gives the operations of the type.
#[test]
fn a_bound_of_a_builtin_gives_its_operations() {
    same_as_cpython(
        "a_bound_of_a_builtin_gives_its_operations",
        indoc! {"
            from typing import Callable
            def f[S: str](a: S | None, b: S) -> S:
                x = a
                if x is None:
                    x = b
                print(x.upper(), len(x), x[0], x == b, x + 'z', f'{x}')
                return x
            print(f(None, 'q') + 'r', f('a', 'b'))
            def g[B: bool](b: B) -> tuple[B, int]:
                if b:
                    return b, 1
                return b, 0
            print(g(True), not g(False)[0])
            def h[F: float](x: F, y: F) -> list[F]:
                print(-x, x * 2, abs(x), x > 1)
                return [x, y]
            print(h(1, 2.5), h(1.5, 2)[0] + 1, h(True, 2))
            def k[I: int](x: I) -> I:
                print(x + 1, x // 2, str(x), x > 0, range(x))
                return x
            print(k(3) + 1, k(True))
        "},
    );
}

/// A type variable inside a `Callable`, an `Iterable` and a tuple, also a
/// long one.
#[test]
fn a_generic_function_takes_functions_and_iterables() {
    same_as_cpython(
        "a_generic_function_takes_functions_and_iterables",
        indoc! {"
            from typing import Callable, Iterable, Iterator
            def compose[A, B, C](f: Callable[[A], B], g: Callable[[B], C]) -> Callable[[A], C]:
                def h(a: A) -> C:
                    return g(f(a))
                return h
            def tam(s: str) -> int:
                return len(s)
            def par(n: int) -> bool:
                return n % 2 == 0
            print(compose(tam, par)('ab'), compose(par, str)(3) if False else compose(tam, par)('a'))
            def mapa[A, B](f: Callable[[A], B], xs: Iterable[A]) -> list[B]:
                return [f(x) for x in xs]
            print(mapa(tam, ['a', 'bb']), mapa(par, range(3)), mapa(lambda x: x * 2, [1, 2]))
            def conta[T](xs: Iterable[T], x: T) -> int:
                return sum(1 for y in xs if y == x)
            print(conta([1, 2, 1], 1), conta('abca', 'a'), conta((1.0, 2), 2))
            def ultimo[T](xs: Iterable[T], padrao: T) -> T:
                r = padrao
                for r in xs:
                    pass
                return r
            print(ultimo('abc', '').upper(), ultimo([4], 3) + 1)
            def conta2[T](x: T) -> Callable[[T], int]:
                vistos = [x]
                def f(y: T) -> int:
                    vistos.append(y)
                    return vistos.count(y)
                return f
            c = conta2('a')
            print(c('a'), c('b'), c('b'))
            def tr[A, B](t: tuple[A, B]) -> tuple[B, A]:
                a, b = t
                return b, a
            print(tr(('a', 1))[1].upper(), tr((True, [1]))[0][0])
            def muitos[T](x: T) -> tuple[T, T, T, T, T, T, T, T, T, T, T, T, T, T, T, T, T, T]:
                return x, x, x, x, x, x, x, x, x, x, x, x, x, x, x, x, x, x
            print(muitos('a')[3].upper(), len(muitos(1)))
        "},
    );
}

/// A value of a bound of a class goes through lists, `*args`, `None`, a
/// union and an exception as the same object.
#[test]
fn a_value_of_a_bound_keeps_its_object() {
    same_as_cpython(
        "a_value_of_a_bound_keeps_its_object",
        indoc! {"
            class A:
                def __init__(self, n: int) -> None:
                    self.n = n
                def __repr__(self) -> str:
                    return f'A({self.n})'
                def __eq__(self, o: object) -> bool:
                    return isinstance(o, A) and self.n == o.n
                def __lt__(self, o: 'A') -> bool:
                    return self.n < o.n
            class B(A):
                def b(self) -> str:
                    return 'b' * self.n
            def maior[T: A](xs: list[T]) -> T:
                m = xs[0]
                for x in xs[1:]:
                    if m < x:
                        m = x
                return m
            print(maior([B(1), B(3), B(2)]).b())
            def ordena[T: A](xs: list[T]) -> list[T]:
                return sorted(xs)
            print(ordena([B(3), B(1)])[0].b(), max([B(3), B(1)]).b())
            def poe[T: A](x: T) -> T:
                x.n += 1
                with_n = x.n
                print(with_n, x, x == x)
                return x
            print(poe(B(1)).b())
            def d[T: A](x: T, *resto: T, **nomes: T) -> list[T]:
                return [x, *resto, *nomes.values()]
            print([y.b() for y in d(B(1), B(2), z=B(3))])
            def opc[T: A](x: T | None) -> list[T | None]:
                return [x, None]
            for z in opc(B(2)):
                print(z.b() if z is not None else None)
            def tenta[T: A](x: T) -> T:
                try:
                    if x.n > 1:
                        raise ValueError(x.n)
                    return x
                finally:
                    print('fim')
            print(tenta(B(1)).b())
            def r[T: A | None](x: T) -> T:
                print(x is None)
                return x
            print(r(B(1)).b(), r(None))
            def u[T: A | str](x: T) -> T:
                if isinstance(x, str):
                    print(x.upper())
                else:
                    print(x.n)
                return x
            print(u(B(1)).b(), u('s') + 't')
            def e[E: Exception](x: E) -> E:
                return x
            try:
                raise e(ValueError('oi'))
            except ValueError as v:
                print(v)
        "},
    );
}

/// A bound that is a Protocol gives its methods, for an object of a class
/// and for a builtin.
#[test]
fn a_bound_of_a_protocol_gives_its_methods() {
    same_as_cpython(
        "a_bound_of_a_protocol_gives_its_methods",
        indoc! {"
            from typing import Protocol, Self
            class Forma(Protocol):
                def area(self) -> float: ...
            class Q:
                def __init__(self, l: float) -> None:
                    self.l = l
                def area(self) -> float:
                    return self.l * self.l
                def dobro(self) -> Self:
                    self.l *= 2
                    return self
            def maior[F: Forma](a: F, b: F) -> F:
                return a if a.area() > b.area() else b
            print(maior(Q(1), Q(2.5)).l)
            def area[F: Forma](xs: list[F]) -> float:
                return sum(x.area() for x in xs)
            print(area([Q(1), Q(2)]))
            class Menor(Protocol):
                def __lt__(self, o: Self, /) -> bool: ...
            def minimo[T: Menor](a: T, b: T) -> T:
                return a if a < b else b
            print(minimo(1, 2) + 1, minimo('b', 'a').upper())
            def igual[T](a: T, b: T) -> bool:
                return a == b and (a != 0)
            print(igual('a', 'a'), igual(1, 2))
            def txt[T](a: T) -> str:
                return f'{a!r} {a} {str(a)} {repr(a)}'
            print(txt('x'), txt(1.5), txt([1]), txt(Q) if False else '')
            def verd[T](a: T) -> T:
                return a or a
            print(verd(0), verd('a').upper())
            def com[T: (int, str), U: (list[int], list[str])](x: T, xs: U) -> tuple[T, U]:
                return x, xs
            n, s = com(1, ['a'])
            print(n + 1, s[0].upper())
        "},
    );
}
