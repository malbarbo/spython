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

/// An operator on two values of one type variable takes the pairs of each
/// constraint alone, and `+=` does too.
#[test]
fn an_operator_on_a_type_variable_with_constraints() {
    same_as_cpython(
        "an_operator_on_a_type_variable_with_constraints",
        indoc! {r"
            from typing import TypeVar


            S = TypeVar('S', str, int)


            def soma[T: (int, str)](a: T, b: T) -> T:
                c = a + b
                return c + a


            def soma_var(a: S, b: S) -> S:
                return a + b


            def dobra[T: (int, str, list[int])](a: T) -> T:
                return a + a


            def junta[T: (int, str)](xs: list[T], d: dict[str, T], ini: T) -> T:
                r = ini
                for x in xs:
                    r += x
                xs[0] += ini
                d['k'] += r
                return r


            def lado[T: (int, str)](x: T) -> T:
                print('lado', x)
                return x


            def ordem[T: (int, str)](a: T, b: T) -> T:
                return lado(a) + lado(b)


            def fecha[T: (int, str)](a: T, b: T) -> list[T]:
                def g(x: T) -> T:
                    return b + x
                return [x + b for x in [a, b]] + [g(a)]


            class Caixa[T: (int, str)]:
                def __init__(self, v: T) -> None:
                    self.v = v

                def poe(self, o: 'Caixa[T]') -> T:
                    self.v += o.v
                    return self.v + o.v


            print(soma(1, 2), soma('a', 'b'), soma(True, 2))
            print(soma_var(1, 2), soma_var('a', 'b'))
            print(dobra(1), dobra('b'), dobra([1, 2]))
            xs = ['a', 'b']
            d = {'k': 'z'}
            print(junta(xs, d, 'q'), xs, d, junta([1, 2], {'k': 5}, 3))
            print(ordem(1, 2), ordem('a', 'b'))
            print(fecha(1, 2), fecha('a', 'b'))
            i = Caixa(1)
            s = Caixa('x')
            print(i.poe(i), i.v, s.poe(s), s.v)
        "},
    );
}

/// The constraint `float` takes an `int` and a `bool` too, so its two values
/// may be of two types, and so may the ones of a bound.
#[test]
fn a_constraint_of_numbers_takes_every_number() {
    same_as_cpython(
        "a_constraint_of_numbers_takes_every_number",
        indoc! {r"
            def soma[T: (float, str)](a: T, b: T) -> T:
                return a + b


            def ops[T: (int, float)](a: T, b: T) -> None:
                print(a + b, a - b, a * b, a / b, a // b, a % b, -a)


            def bits[T: (int, set[int])](a: T, b: T) -> None:
                print(a & b, a | b, a ^ b, a - b)


            def menor[T: int | float](a: T, b: T) -> bool:
                return a < b


            def divide[T: (int, float)](a: T, b: T) -> T:
                return a // b


            print(soma(1, 2.5), soma(1.5, True), soma(1, 2), soma('a', 'b'))
            ops(7, 2)
            ops(7.5, 2)
            ops(7, 2.5)
            ops(True, 0.5)
            bits(6, 3)
            bits({1, 2}, {2})
            print(menor(1, 2.5), menor(2.5, True))
            divide(1, 0)
        "},
    );
}

/// A comparison and a chain of comparisons take the pairs of each
/// constraint alone.
#[test]
fn a_comparison_of_a_type_variable_with_constraints() {
    same_as_cpython(
        "a_comparison_of_a_type_variable_with_constraints",
        indoc! {r"
            def todas[T: (float, str)](a: T, b: T) -> None:
                print(a < b, a <= b, a > b, a >= b, a == b, a != b)


            def lado[T: (int, str)](x: T) -> T:
                print('lado', x)
                return x


            def cadeia[T: (int, str)](a: T, b: T, c: T) -> bool:
                return lado(a) < lado(b) <= lado(c)


            def pares[T: (tuple[int, int], str)](a: T, b: T) -> bool:
                return a < b


            def tuplas[T: (int, str)](a: T, b: T) -> bool:
                return (a, b) < (b, a)


            todas(1, 2.5)
            todas('b', 'a')
            todas(True, 1.0)
            print(cadeia(1, 2, 2), cadeia('b', 'a', 'c'), cadeia('a', 'c', 'b'))
            print(pares((1, 2), (1, 3)), pares('b', 'a'))
            print(tuplas(1, 2), tuplas('b', 'a'))
        "},
    );
}

/// A `NamedTuple` is a value of a constraint of a tuple too, so the other
/// operand may be a tuple.
#[test]
fn an_operator_on_a_constraint_of_a_named_tuple() {
    same_as_cpython(
        "an_operator_on_a_constraint_of_a_named_tuple",
        indoc! {"
            from typing import NamedTuple


            class P(NamedTuple):
                a: int
                b: int


            def fixed[T: (tuple[int, int], P, int)](a: T, b: T) -> bool:
                return a <= b


            def many[T: (P, str, tuple[int, ...])](a: T, b: T) -> bool:
                return a > b


            def other[T: (P, tuple[str, str], int)](a: T, b: T) -> bool:
                return a < b


            p = P(1, 2)
            print(fixed(p, (1, 3)), fixed((1, 3), p), fixed(p, p), fixed(2, 1))
            print(many(p, (1,)), many((1,), p), many(p, P(0, 5)), many('b', 'a'))
            print(other(p, P(1, 3)), other(('a', 'b'), ('a', 'c')), other(1, 2))
        "},
    );
}

/// A constraint that is a class gives the operator of its method, and an
/// object of a class below two constraints may be a value of each.
#[test]
fn an_operator_on_a_constraint_of_a_class() {
    same_as_cpython(
        "an_operator_on_a_constraint_of_a_class",
        indoc! {r"
            class A:
                def __init__(self, v: int) -> None:
                    self.v = v

                def __add__(self, o: 'A') -> 'A':
                    if o.v == 0:
                        raise ValueError('soma')
                    return A(self.v + o.v)

                def __lt__(self, o: 'A') -> bool:
                    return self.v < o.v


            class B(A):
                pass


            class C(B):
                def __add__(self, o: A) -> 'C':
                    return C(self.v * o.v)


            class Texto:
                def __init__(self, s: str) -> None:
                    self.s = s

                def __add__(self, o: 'Texto') -> int:
                    return len(self.s + o.s)


            def maior[T: (int, A)](a: T, b: T) -> T:
                if a < b:
                    return b + a
                return a


            def soma[T: (B, A)](a: T, b: T) -> A:
                return a + b


            def soma_str[T: (C, A, str)](a: T, b: T) -> A | str:
                return a + b


            def tamanho[T: (Texto, int)](a: T, b: T) -> int:
                return (a + b) + 1


            print(maior(1, 2), maior(A(1), A(2)).v)
            for x in [A(2), B(3), C(4)]:
                for y in [A(5), B(6), C(7)]:
                    r = soma(x, y)
                    s = soma_str(x, y)
                    print(type(r).__name__, r.v, type(s).__name__)
            print(soma_str('a', 'b'), tamanho(Texto('ab'), Texto('c')), tamanho(1, 2))
            soma(A(1), A(0))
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

/// A type parameter hides a name of the module, and the value that the
/// name has around the `def`.
#[test]
fn a_type_parameter_as_a_value_is_unsupported() {
    let refused = [
        ("T = 5\ndef f[T](x: T) -> None:\n    print(T)\n", "T"),
        (
            "class T:\n    pass\ndef f[T](x: T) -> None:\n    print(T)\n",
            "T",
        ),
        (
            "class A:\n    pass\nT = A\ndef f[T](x: T) -> str:\n    return T.__name__\n",
            "T",
        ),
        (
            "from math import pi as T\ndef f[T](x: T) -> bool:\n    return x == T\n",
            "T",
        ),
        (
            "T = 5\nclass C[T]:\n    def f(self) -> None:\n        print(T)\n",
            "T",
        ),
        (
            "def g() -> None:\n    t = 5\n    def f[t](x: t) -> None:\n        print(t)\n    f(t)\n",
            "t",
        ),
    ];
    for (program, node) in refused {
        assert_eq!(
            unsupported_at(program),
            ("a type parameter as a value".to_owned(), node),
            "{program}"
        );
    }
}

/// The default of a parameter runs outside the `def`, and a variable of the
/// function hides the type parameter.
#[test]
fn a_name_of_a_type_parameter_that_reads_a_variable() {
    same_as_cpython(
        "a_name_of_a_type_parameter_that_reads_a_variable",
        indoc! {"
            T = 5
            def f[T](x: T, n: int = T) -> int:
                return n
            def g[t](t: int) -> int:
                return t + 1
            def h[t](x: int) -> int:
                t = x
                return sum(t for _ in range(3)) + (lambda: t)()
            print(f('a'), g(2), h(4), T)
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

/// A class has one copy, whose fields and methods hold the values of every
/// type argument.
#[test]
fn a_generic_class_keeps_the_type_of_the_caller() {
    same_as_cpython(
        "a_generic_class_keeps_the_type_of_the_caller",
        indoc! {"
            from typing import Callable, Iterator


            class Lista[T]:
                def __init__(self, xs: list[T]) -> None:
                    self.xs = xs

                def __iter__(self) -> Iterator[T]:
                    for x in self.xs:
                        yield x

                def __getitem__(self, i: int) -> T:
                    return self.xs[i]

                def __setitem__(self, i: int, x: T) -> None:
                    self.xs[i] = x

                def map[U](self, f: Callable[[T], U]) -> \"Lista[U]\":
                    return Lista([f(x) for x in self.xs])

                def reduz(self, f: Callable[[T, T], T]) -> T:
                    r = self.xs[0]
                    for x in self.xs[1:]:
                        r = f(r, x)
                    return r

                @property
                def primeiro(self) -> T:
                    return self.xs[0]

                @staticmethod
                def de[V](x: V) -> \"Lista[V]\":
                    return Lista([x])

                def __eq__(self, outro: object) -> bool:
                    return isinstance(outro, Lista) and len(self.xs) == len(outro.xs)

                def __add__(self, outro: \"Lista[T]\") -> \"Lista[T]\":
                    return Lista(self.xs + outro.xs)


            xs = Lista([1, 2, 3])
            for x in xs:
                print(x + 1)
            print(xs[0] + 1, xs.primeiro + 1)
            xs[0] = 7
            print(xs.map(lambda x: str(x)).xs, xs.map(lambda x: x * 1.5).xs)
            print(xs.reduz(lambda a, b: a + b))
            print((xs + xs).xs, xs == Lista([\"a\", \"b\", \"c\"]))
            print(Lista.de(\"a\").primeiro.upper())
        "},
    );
}

/// The fields of a container of a type variable, and a property, a setter
/// and a class method with one.
#[test]
fn the_members_of_a_generic_class_take_a_type_variable() {
    same_as_cpython(
        "the_members_of_a_generic_class_take_a_type_variable",
        indoc! {"
            from typing import Iterator


            class Arv[K, V]:
                def __init__(self, k: K, v: V) -> None:
                    self.k = k
                    self.v = v
                    self.esq: Arv[K, V] | None = None
                    self.dir: Arv[K, V] | None = None

                def itens(self) -> Iterator[tuple[K, V]]:
                    if self.esq is not None:
                        yield from self.esq.itens()
                    yield (self.k, self.v)
                    if self.dir is not None:
                        yield from self.dir.itens()

                @classmethod
                def nova(cls, k: K, v: V) -> \"Arv[K, V]\":
                    return cls(k, v)

                @property
                def par(self) -> tuple[K, V]:
                    return self.k, self.v

                @par.setter
                def par(self, p: tuple[K, V]) -> None:
                    self.k, self.v = p


            a = Arv(2, \"b\")
            a.esq = Arv(1, \"a\")
            a.dir = Arv(3, \"c\")
            for k, v in a.itens():
                print(k + 1, v.upper())
            print(sorted(a.itens(), key=lambda p: p[1], reverse=True))
            a.par = (9, \"z\")
            print(a.par[0] + 1, a.par[1].upper())
            print(dict(a.itens()))


            class Memo[K, V]:
                def __init__(self) -> None:
                    self.d: dict[K, V] = {}
                    self.vistos: set[K] = set()

                def __getitem__(self, k: K) -> V:
                    return self.d[k]

                def __setitem__(self, k: K, v: V) -> None:
                    self.d[k] = v
                    self.vistos.add(k)

                def __len__(self) -> int:
                    return len(self.d)

                def get(self, k: K, d: V) -> V:
                    return self.d.get(k, d)


            m: Memo[str, list[int]] = Memo()
            m[\"a\"] = [1]
            m[\"a\"].append(2)
            print(m[\"a\"], len(m), m.get(\"b\", [0]), m.vistos)
        "},
    );
}

/// `Generic` is no base of the class, alone or after another base.
#[test]
fn generic_is_no_base() {
    same_as_cpython(
        "generic_is_no_base",
        indoc! {"
            from typing import Generic, TypeVar

            A = TypeVar(\"A\")
            B = TypeVar(\"B\")


            class P(Generic[A]):
                def __init__(self, a: A) -> None:
                    self.a = a


            class Q(P[A], Generic[A, B]):
                def __init__(self, a: A, b: B) -> None:
                    super().__init__(a)
                    self.b = b


            class R(Q[int, B]):
                pass


            class O(object):
                pass


            r = R(1, \"x\")
            print(r.a + 1, r.b.upper(), isinstance(r, P))
            x: P[int] = r
            print(x.a, type(x))
            if isinstance(x, Q):
                print(x.b)
        "},
    );
}

/// A subclass gives the base its type arguments, and an attribute that the
/// base declares.
#[test]
fn a_base_takes_type_arguments() {
    same_as_cpython(
        "a_base_takes_type_arguments",
        indoc! {"
            class A[T]:
                def __init__(self, x: T) -> None:
                    self.x = x

                def get(self) -> T:
                    return self.x


            class B(A[int]):
                def dobro(self) -> int:
                    return self.get() * 2


            class D[U](A[list[U]]):
                def primeiro(self) -> U:
                    return self.get()[0]


            class E(A[str]):
                def __init__(self) -> None:
                    super().__init__(\"e\")


            print(B(3).dobro(), D([1, 2]).primeiro() + 1, D([\"x\"]).primeiro().upper(), E().get().upper())
            a: A[int] = B(4)
            print(a.get() + 1, isinstance(a, B), isinstance(a, A), issubclass(B, A))


            class Base[T]:
                padrao: T

                def pega(self) -> T:
                    return self.padrao


            class I(Base[int]):
                padrao = 3


            class S(Base[str]):
                padrao = \"s\"


            print(I().pega() + 1, S().pega().upper(), I.padrao + 1)
        "},
    );
}

/// `C[X](...)` reads `X` before the call, and makes an object of `C`.
#[test]
fn a_call_with_type_arguments_makes_an_object_of_the_class() {
    same_as_cpython(
        "a_call_with_type_arguments_makes_an_object_of_the_class",
        indoc! {"
            class C[T]:
                def __init__(self, x: T) -> None:
                    self.x = x


            def f() -> int:
                c = C[D](D())
                return c.x.n


            def g() -> None:
                print(f())


            try:
                g()
            except NameError as e:
                print(e)


            class D:
                n = 2


            print(f())


            class E(C[D]):
                pass


            print(E(D()).x.n)
        "},
    );
}

/// `typing.py` calls the class in `C[X](...)`, and only there.
#[test]
fn a_call_with_type_arguments_has_a_frame_of_typing() {
    same_as_cpython(
        "a_call_with_type_arguments_has_a_frame_of_typing",
        indoc! {"
            class C[T]:
                def __init__(self, x: T) -> None:
                    self.x = x
                    raise ValueError(\"no\")


            def f() -> None:
                C[int](3)


            try:
                f()
            finally:
                C(3)
        "},
    );
}

/// The frame of the `with` is the one of the program alone.
#[test]
fn a_with_of_type_arguments_has_no_frame_of_typing() {
    same_as_cpython(
        "a_with_of_type_arguments_has_no_frame_of_typing",
        indoc! {"
            class D:
                def __init__(self) -> None:
                    self.n = 1


            class C[T]:
                def __init__(self, x: T) -> None:
                    self.x = x

                def __enter__(self) -> int:
                    raise ValueError(\"enter\")

                def __exit__(self, a: object, b: object, c: object) -> None:
                    pass


            def f[D](x: D) -> C[D]:
                return C[D](x)


            print(f(3).x + 1)
            g = lambda: C[int](4)
            print([C[int](i).x for i in range(3)], g().x)


            def h() -> None:
                with C[int](3) as n:
                    print(n)


            h()
        "},
    );
}

/// CPython runs the body of a class with type parameters in a function.
#[test]
fn the_body_of_a_generic_class_has_a_frame_of_its_parameters() {
    same_as_cpython(
        "the_body_of_a_generic_class_has_a_frame_of_its_parameters",
        indoc! {"
            def um(n: int) -> int:
                return 1 // n


            class C[T]:
                n: int = 1

                x: int = um(0)
        "},
    );
}

/// The name of a type parameter hides a class of the module.
#[test]
fn a_type_parameter_hides_a_class() {
    same_as_cpython(
        "a_type_parameter_hides_a_class",
        indoc! {"
            def f() -> None:
                if True:
                    def g[D](x: D) -> None:
                        print(C[D](x).x)
                    g(1)


            class C[T]:
                def __init__(self, x: T) -> None:
                    self.x = x


            f()


            class D:
                pass


            class E[D](C[D]):
                pass


            print(E(3).x)
        "},
    );
}

/// A class with a bound, with constraints and with `__call__`.
#[test]
fn a_bound_of_a_generic_class_keeps_the_class_of_the_caller() {
    same_as_cpython(
        "a_bound_of_a_generic_class_keeps_the_class_of_the_caller",
        indoc! {"
            from typing import Protocol, Callable


            class TemNome(Protocol):
                def nome(self) -> str: ...


            class A:
                def nome(self) -> str:
                    return \"a\"


            class B(A):
                def b(self) -> int:
                    return 1


            class Reg[T: TemNome]:
                def __init__(self) -> None:
                    self.d: dict[str, T] = {}

                def poe(self, x: T) -> T:
                    self.d[x.nome()] = x
                    return x

                def par(self, k: str) -> tuple[str, T]:
                    return k, self.d[k]


            r = Reg[B]()
            print(r.poe(B()).b())
            k, v = r.par(\"a\")
            print(k, v.b(), r.par(\"a\")[1].b())


            class Fila[T: (int, str)]:
                def __init__(self, *xs: T, f: Callable[[T], str] | None = None) -> None:
                    self.xs = list(xs)
                    self.f = f

                def mostra(self) -> str:
                    g = self.f
                    if g is None:
                        return \"-\"
                    return \",\".join([g(x) for x in self.xs])


            def par(n: int) -> str:
                return str(n % 2)


            print(Fila(1, 2, 3, f=par).mostra(), Fila(\"a\", \"b\").mostra(), Fila[str](*[\"a\"]).xs)
        "},
    );
}

/// An exception, its `except`, and the special methods of a class.
#[test]
fn a_generic_exception_is_an_exception() {
    same_as_cpython(
        "a_generic_exception_is_an_exception",
        indoc! {"
            from typing import Generic, TypeVar

            T = TypeVar(\"T\")


            class Erro[T](Exception):
                def __init__(self, x: T) -> None:
                    super().__init__(\"erro\")
                    self.x = x


            class Erro2(Exception, Generic[T]):
                pass


            try:
                raise Erro[int](3)
            except Erro as e:
                print(e, repr(e))
            try:
                raise Erro([1])
            except Erro as e:
                print(e, repr(e))


            def f() -> None:
                raise Erro2[int](\"a\")


            f()
        "},
    );
}

/// A class object, `type` and `isinstance` see one class.
#[test]
fn the_objects_of_every_type_argument_have_one_class() {
    same_as_cpython(
        "the_objects_of_every_type_argument_have_one_class",
        indoc! {"
            class Conta[T]:
                total = 0
                nome: str = \"conta\"

                def __init__(self, x: T) -> None:
                    self.x = x
                    Conta.total += 1

                def __repr__(self) -> str:
                    return f\"Conta({self.x!r})\"

                def __str__(self) -> str:
                    return f\"<{self.x}>\"

                def __hash__(self) -> int:
                    return 3

                def __eq__(self, o: object) -> bool:
                    return isinstance(o, Conta) and o.x == self.x


            a, b = Conta(1), Conta[str](\"a\")
            print(a, b, [a, b], Conta.total, a.nome, {a: 1}[Conta(1)], a == b, a == Conta(1))
            print(type(a), type(a) == type(b), Conta)
            k = Conta
            print(k(3))


            def mostra(c: Conta[int] | Conta[str]) -> None:
                print(c.x)


            def soma(c: Conta[int]) -> int:
                return c.x + 1


            mostra(a)
            mostra(b)
            print(soma(a))
        "},
    );
}

/// A subclass of `A[str]` overrides a method of a `T` with one of a `str`.
#[test]
fn an_override_takes_the_type_argument_of_the_base() {
    same_as_cpython(
        "an_override_takes_the_type_argument_of_the_base",
        indoc! {"
            class A[T]:
                def __init__(self, x: T) -> None:
                    self.x = x

                def get(self) -> T:
                    return self.x

                def put(self, x: T) -> None:
                    self.x = x

                def par(self) -> tuple[T, int]:
                    return self.x, 1

                def usa(self) -> list[T]:
                    self.put(self.get())
                    return [self.get()]


            class S(A[str]):
                def get(self) -> str:
                    return self.x + \"!\"

                def put(self, x: str) -> None:
                    self.x = x.upper()

                def par(self) -> tuple[str, int]:
                    return self.x, 2


            class B(A[bool]):
                def get(self) -> bool:
                    return not self.x

                def put(self, x: bool) -> None:
                    self.x = not x


            class L(A[list[int]]):
                def get(self) -> list[int]:
                    return super().get() + [9]

                def put(self, x: list[int]) -> None:
                    x.append(1)
                    self.x = x


            class C(A[A[int]]):
                def get(self) -> A[int]:
                    return A(self.x.get() + 1)


            class F(A[float]):
                def get(self) -> float:
                    return self.x * 2

                def put(self, x: float) -> None:
                    self.x = x / 2


            class I(A[int]):
                def get(self) -> int:
                    return self.x + 1

                def put(self, x: int) -> None:
                    self.x = x * 2


            def ver[T](a: A[T], x: T) -> T:
                a.put(x)
                print(a.par()[1], a.usa())
                return a.get()


            print(ver(S(\"a\"), \"b\").upper(), ver(B(True), False), ver(L([1]), [2]))
            print(ver(C(A(1)), A(3)).get() if False else C(A(1)).get().get())
            print(ver(F(1.5), 2) + 1, ver(I(1), 5) + 1, ver(A(\"z\"), \"w\").upper())
            a: A[str] = S(\"q\")
            p, n = a.par()
            print(p.upper(), n, a.get().upper())
        "},
    );
}

/// A property, a class method and the special methods.
#[test]
fn the_members_of_every_kind_override_the_ones_of_a_generic_base() {
    same_as_cpython(
        "the_members_of_every_kind_override_the_ones_of_a_generic_base",
        indoc! {"
            from typing import Iterator


            class A[T]:
                def __init__(self, x: T) -> None:
                    self.x = x

                @property
                def v(self) -> T:
                    return self.x

                @v.setter
                def v(self, x: T) -> None:
                    self.x = x

                @classmethod
                def novo(cls, x: T) -> T:
                    return x

                def __getitem__(self, i: int) -> T:
                    return self.x

                def __setitem__(self, i: int, x: T) -> None:
                    self.x = x

                def __iter__(self) -> Iterator[T]:
                    yield self.x

                def __call__(self, x: T) -> T:
                    return x

                def __contains__(self, x: T) -> bool:
                    return x == self.x


            class S(A[str]):
                @property
                def v(self) -> str:
                    return self.x + \"?\"

                @v.setter
                def v(self, x: str) -> None:
                    self.x = x + \"s\"

                @classmethod
                def novo(cls, x: str) -> str:
                    return x.upper()

                def __getitem__(self, i: int) -> str:
                    return self.x * i

                def __setitem__(self, i: int, x: str) -> None:
                    self.x = x * i

                def __iter__(self) -> Iterator[str]:
                    yield self.x
                    yield \"fim\"

                def __call__(self, x: str) -> str:
                    return x.lower()

                def __contains__(self, x: str) -> bool:
                    return x in self.x


            def ver(a: A[str]) -> None:
                a.v = \"k\"
                print(a.v.upper(), a.novo(\"n\").upper(), a[2].upper())
                a[3] = \"Z\"
                print(a[1], [y.upper() for y in a], a(\"QQ\").upper(), \"ZZ\" in a)


            ver(A(\"a\"))
            ver(S(\"a\"))
        "},
    );
}

/// The methods of the operators, of `with` and of `round`.
#[test]
fn the_operators_of_a_subclass_of_a_generic_base() {
    same_as_cpython(
        "the_operators_of_a_subclass_of_a_generic_base",
        indoc! {"
            class Num[T]:
                def __init__(self, x: T) -> None:
                    self.x = x

                def __add__(self, o: T) -> T:
                    return o

                def __lt__(self, o: \"Num[T]\") -> bool:
                    return False

                def __neg__(self) -> T:
                    return self.x

                def __iadd__(self, o: T) -> \"Num[T]\":
                    self.x = o
                    return self

                def __enter__(self) -> T:
                    return self.x

                def __exit__(self, a: object, b: object, c: object) -> None:
                    print(\"sai\")

                def __round__(self, n: int) -> T:
                    return self.x


            class S(Num[str]):
                def __add__(self, o: str) -> str:
                    return self.x + o

                def __lt__(self, o: Num[str]) -> bool:
                    return self.x < o.x

                def __neg__(self) -> str:
                    return self.x[::-1]

                def __iadd__(self, o: str) -> \"S\":
                    self.x += o
                    return self

                def __enter__(self) -> str:
                    return self.x + \"e\"

                def __round__(self, n: int) -> str:
                    return self.x[:n]


            def ver(a: Num[str]) -> None:
                print((a + \"b\").upper(), a < Num(\"zz\"), (-a).upper())
                a += \"xyz\"
                with a as t:
                    print(t.upper())
                print(round(a, 2).upper())


            ver(Num(\"ab\"))
            ver(S(\"ab\"))
        "},
    );
}

/// Defaults, names, `*args` and a bound method.
#[test]
fn a_call_of_an_override_of_a_generic_base_binds_by_the_method_that_runs() {
    same_as_cpython(
        "a_call_of_an_override_of_a_generic_base_binds_by_the_method_that_runs",
        indoc! {"
            class A[T]:
                def f(self, x: T, n: int = 1, *, k: str = \"k\") -> list[T]:
                    return [x] * n

                def g(self, *xs: T) -> T:
                    return xs[0]

                def h(self, x: T, y: T) -> T:
                    return y


            class S(A[str]):
                def f(self, x: str, n: int = 2, *, k: str = \"s\", z: int = 0) -> list[str]:
                    return [x + k] * n

                def g(self, *xs: str) -> str:
                    return \"\".join(xs)

                def h(self, x: str, y: str) -> str:
                    return x + y


            def ver(a: A[str]) -> None:
                print(a.f(\"a\"), a.f(\"a\", 3), a.f(\"a\", k=\"w\"), a.f(n=1, x=\"u\"), a.f(\"a\", 1, k=\"q\"))
                print(a.g(\"a\", \"b\").upper(), a.h(\"1\", y=\"2\"), a.h(y=\"1\", x=\"2\"), a.g(*[\"m\", \"n\"]))
                m = a.h
                print(m(\"p\", \"q\").upper())


            ver(A())
            ver(S())
        "},
    );
}

/// A base that gives its own type variable to its base.
#[test]
fn an_override_in_a_chain_of_generic_bases() {
    same_as_cpython(
        "an_override_in_a_chain_of_generic_bases",
        indoc! {"
            class Fonte[T]:
                def ler(self) -> T | None:
                    return None

                def todos(self) -> dict[str, T]:
                    return {}


            class Texto(Fonte[str]):
                def ler(self) -> str:
                    return \"t\"

                def todos(self) -> dict[str, str]:
                    return {\"a\": \"b\"}


            class Inteiro(Fonte[int]):
                def ler(self) -> int | None:
                    return 3


            class Meio[U](Fonte[tuple[U, U]]):
                def __init__(self, u: U) -> None:
                    self.u = u

                def ler(self) -> tuple[U, U]:
                    return self.u, self.u


            class Fim(Meio[str]):
                def ler(self) -> tuple[str, str]:
                    a, b = super().ler()
                    return a.upper(), b + \"f\"


            def ver[T](f: Fonte[T]) -> T | None:
                print(f.todos())
                return f.ler()


            t = ver(Texto())
            print(t.upper() if t is not None else \"-\", ver(Inteiro()), ver(Fonte[int]()))
            m = ver(Meio(3))
            print(m, ver(Fim(\"x\")))
            fs: list[Meio[str]] = [Meio(\"a\"), Fim(\"b\")]
            for x in fs:
                a, b = x.ler()
                print(a.lower(), b)
        "},
    );
}

/// A function and a tuple convert item by item.
#[test]
fn an_override_of_a_method_of_functions_and_tuples() {
    same_as_cpython(
        "an_override_of_a_method_of_functions_and_tuples",
        indoc! {"
            from typing import Callable


            class A[T]:
                def __init__(self, x: T) -> None:
                    self.x = x

                def f(self) -> Callable[[T], T]:
                    def g(y: T) -> T:
                        return self.x
                    return g

                def usa(self, f: Callable[[T], bool]) -> tuple[T, bool]:
                    return self.x, f(self.x)

                def troca(self, p: tuple[T, T]) -> tuple[T, T]:
                    return p


            class S(A[str]):
                def f(self) -> Callable[[str], str]:
                    def h(y: str) -> str:
                        return y + self.x
                    return h

                def usa(self, f: Callable[[str], bool]) -> tuple[str, bool]:
                    return self.x + \"s\", f(\"s\")

                def troca(self, p: tuple[str, str]) -> tuple[str, str]:
                    return p[1], p[0]


            def vazio(s: str) -> bool:
                return s == \"s\"


            def ver(a: A[str]) -> None:
                print(a.f()(\"k\").upper(), a.usa(vazio), a.usa(lambda s: len(s) > 1))
                p = (\"1\", \"2\")
                q = a.troca(p)
                print(q, q == p)


            ver(A(\"a\"))
            ver(S(\"b\"))
        "},
    );
}

/// One value of the class would serve every type argument.
#[test]
fn a_value_of_a_generic_class_with_a_type_variable_is_unsupported() {
    let what = "a value of the class for an attribute with a type variable";
    for (body, node) in [
        ("    itens: list[T] = []\n", "itens"),
        ("    x: T | None = None\n", "x"),
    ] {
        let program = format!("class C[T]:\n{body}");
        assert_eq!(unsupported_at(&program), (what.to_owned(), node));
    }
}

/// `C[X]` is a value of `typing` in CPython.
#[test]
fn a_class_with_type_arguments_as_a_value_is_unsupported() {
    let program = indoc! {"
        class C[T]:
            @staticmethod
            def of(n: int) -> int:
                return n


        print(C[int].of(3))
    "};
    assert_eq!(
        unsupported_at(program),
        (
            "a class with type arguments as a value".to_owned(),
            "C[int]"
        )
    );
}

/// A type parameter of a class that stands for many types.
#[test]
fn a_class_of_many_type_variables_is_unsupported() {
    for program in [
        "class C[*Ts]:\n    pass\n",
        "from dataclasses import dataclass\n\n@dataclass\nclass C[*Ts]:\n    x: int\n",
        "from typing import NamedTuple\n\nclass C[*Ts](NamedTuple):\n    x: int\n",
        "from typing import TypedDict\n\nclass C[*Ts](TypedDict):\n    x: int\n",
        "from typing import Protocol\n\nclass C[*Ts](Protocol):\n    def f(self) -> int: ...\n",
    ] {
        assert_eq!(
            unsupported_at(program),
            ("a TypeVarTuple".to_owned(), "*Ts")
        );
    }
}

/// A tuple of the types of the fields has a class of its own, which the
/// tuple of a generic `NamedTuple` does not descend from.
#[test]
fn a_generic_named_tuple_as_a_tuple_of_other_types_is_unsupported() {
    let program = indoc! {"
        from typing import NamedTuple


        class P[A, B](NamedTuple):
            a: A
            b: B


        def f(t: tuple[int, str]) -> int:
            return t[0]


        print(f(P(1, 'a')))
    "};
    assert_eq!(
        unsupported_at(program),
        (
            r#"an argument of this type: P[Literal[1], Literal["a"]]"#.to_owned(),
            "P(1, 'a')"
        )
    );
}

/// A place of a tuple of type variables or `None` keeps its tuple, whose
/// items the reads narrow.
#[test]
fn a_tuple_of_type_variables_or_none_keeps_its_items() {
    same_as_cpython(
        "a_tuple_of_type_variables_or_none_keeps_its_items",
        indoc! {"
            class C[K, V]:
                def __init__(self, par: tuple[K, V] | None) -> None:
                    self.par = par


            def monta[K, V](k: K, v: V, ok: bool) -> tuple[K, V] | None:
                return (k, v) if ok else None


            def segundo[K](t: tuple[K, K] | None) -> K:
                if t is None:
                    raise ValueError('vazio')
                return t[1]


            def tamanho(t: tuple[str, int]) -> int:
                return len(t[0]) + t[1]


            c = C(('b', 2))
            if c.par is not None:
                k, v = c.par
                print(k.upper(), v + 1, c.par[0].upper(), len(c.par))
            r = monta('a', 1, True)
            print(r, r == ('a', 1), r is None)
            if r:
                t: tuple[str, int] = r
                print(tamanho(r), t[1] + 1, [x for x in r], r + (2,), r < ('b', 1))
            q: tuple[str, int] | None = monta('b', 2, True)
            if q is not None:
                print(q[0].upper())
            print([x[0].upper() for x in [monta('a', 1, True), monta('b', 2, False)] if x is not None])
            if (m := monta('a', 5, True)) is not None:
                a, b = m
                print(a.upper(), b + 1)
            print(segundo(('a', 'b')).upper())
            print(segundo(None))
        "},
    );
}

/// A `NamedTuple` goes through a place of a tuple of type variables with its
/// class.
#[test]
fn a_named_tuple_keeps_its_class_in_a_tuple_of_type_variables() {
    same_as_cpython(
        "a_named_tuple_keeps_its_class_in_a_tuple_of_type_variables",
        indoc! {"
            from typing import NamedTuple


            class P(NamedTuple):
                a: object
                b: object


            def segundo[X, Y](t: tuple[X, Y]) -> Y:
                return t[1]


            def mesma[X, Y](t: tuple[X, Y]) -> tuple[X, Y]:
                return t


            print(segundo((1, 'a')).upper(), mesma((1, 'a'))[1].upper())
            print(segundo(P(1, 'a')), mesma(P(1, 'a')))
        "},
    );
}

/// A dataclass with type parameters has the methods and the options of any
/// other.
#[test]
fn a_generic_dataclass_keeps_the_type_of_the_caller() {
    same_as_cpython(
        "a_generic_dataclass_keeps_the_type_of_the_caller",
        indoc! {"
            from dataclasses import InitVar, dataclass, field, replace
            from typing import Generic, Self, TypeVar

            T = TypeVar('T')


            @dataclass
            class No[U]:
                valor: U
                prox: 'No[U] | None' = None


            @dataclass
            class Par[A, B]:
                a: A
                b: B

                def troca(self) -> 'Par[B, A]':
                    return Par(self.b, self.a)

                def com(self, a: A) -> Self:
                    return replace(self, a=a)


            @dataclass(frozen=True, order=True)
            class Caixa(Generic[T]):
                x: T
                n: int = 0


            @dataclass
            class Pilha[U]:
                itens: list[U] = field(default_factory=list)
                nome: str = field(default='p', kw_only=True)

                def tira(self) -> U:
                    return self.itens.pop()


            @dataclass
            class Um[U: int]:
                x: U
                i: InitVar[U | None] = None

                def __post_init__(self, i: U | None) -> None:
                    print('post', i)

                def soma(self, o: 'Um[U]') -> int:
                    return self.x + o.x


            n = No(1, No(2))
            print(n)
            if n.prox is not None:
                print(n.prox.valor + 1)
            p = Par('a', 2.5)
            print(p.troca(), p.troca().b.upper(), p == Par('a', 2.5), p.com('z').a.upper())
            c = Caixa((1, 'a'))
            print(c, c == Caixa((1, 'a')), Caixa(1) < Caixa(2), Caixa('b') > Caixa('a', 3))
            print(replace(c, x=(2, 'b')).x[1].upper(), {Caixa('a'): 1}[Caixa('a')])
            print(max([Caixa(3), Caixa(1)]).x + 1)
            s: Pilha[int] = Pilha()
            s.itens.append(3)
            print(s, s.tira() + 1, Pilha[str](['x'], nome='q').tira().upper())
            print(Um(1).soma(Um(2, 3)))
            print(type(p) is Par, isinstance(c, Caixa), type(p))
            try:
                print({Caixa([1])})
            except TypeError as e:
                print(e)
        "},
    );
}

/// A dataclass extends a generic one with type arguments.
#[test]
fn a_dataclass_extends_a_generic_dataclass() {
    same_as_cpython(
        "a_dataclass_extends_a_generic_dataclass",
        indoc! {"
            from dataclasses import dataclass
            from typing import Generic, TypeVar

            T = TypeVar('T')


            @dataclass
            class A[U]:
                x: U

                def m(self) -> U:
                    return self.x


            @dataclass
            class B(A[str]):
                y: int = 0

                def m(self) -> str:
                    return self.x + '!'


            @dataclass
            class C(Generic[T], A[T]):
                z: T | None = None


            @dataclass
            class D[U](A[list[U]]):
                w: U


            def f(a: A[str]) -> str:
                return a.m().upper()


            b = B('q')
            print(b, f(b), f(A('k')), b.x.upper())
            a: A[str] = b
            a.x = 'w'
            print(b.x.upper(), C(1, 2), C(1).z, D([1], 2).x[0] + 1)
            print(A(1) == A(True), A('w') == b)
        "},
    );
}

/// A `NamedTuple` with type parameters is a tuple whose items have the type
/// of the caller.
#[test]
fn a_generic_named_tuple_keeps_the_type_of_the_caller() {
    same_as_cpython(
        "a_generic_named_tuple_keeps_the_type_of_the_caller",
        indoc! {"
            from typing import Callable, Generic, NamedTuple, TypeVar

            T = TypeVar('T')


            class P[A, B](NamedTuple):
                a: A
                b: B

                def troca(self) -> 'P[B, A]':
                    return P(self.b, self.a)


            class Q(NamedTuple, Generic[T]):
                x: T
                y: list[T]
                z: T | None = None


            class No[U](NamedTuple):
                v: U
                esq: 'No[U] | None' = None
                dir: 'No[U] | None' = None

                def soma(self, f: Callable[[U], int]) -> int:
                    r = f(self.v)
                    if self.esq is not None:
                        r += self.esq.soma(f)
                    if self.dir is not None:
                        r += self.dir.soma(f)
                    return r

                @property
                def dois(self) -> tuple[U, U]:
                    return (self.v, self.v)


            def f[X, Y](p: P[X, Y], g: Callable[[X], Y]) -> tuple[Y, X]:
                x, y = p
                return g(x), x


            p = P(1, 'a')
            print(p, p.a + 1, p.b.upper(), p[0] + 1, p[1].upper())
            a, b = p
            print(a + 1, b.upper(), p.troca().a.upper(), len(p), p == (1, 'a'), p < P(2, 'a'))
            print({p: 3}[P(1, 'a')], [x for x in p], p + (3,), 1 in p)
            q = Q(1.5, [2.5])
            print(q, q.x * 2, q.y[0] + 1, q.z, P[int, float](1, 2.5).b + 1)
            x, y = f(p, lambda n: 'z' * n)
            print(x.upper(), y + 1)
            print(sorted([P(2, 'b'), P(1, 'c')]), [m + 1 for m, _ in [p]], P(P(1, 2), 'x').a.b + 1)
            print(isinstance(p, tuple), isinstance(p, P), type(p))
            n = No('a', No('bb'), No('ccc'))
            print(n, n.soma(lambda s: len(s)), n.dois[0].upper(), {No(1), No(1)})
            if n.esq:
                print(n.esq.v.upper())
        "},
    );
}

/// A `TypedDict` with type parameters is a `dict` whose values have the type
/// of the caller.
#[test]
fn a_generic_typed_dict_keeps_the_type_of_the_caller() {
    same_as_cpython(
        "a_generic_typed_dict_keeps_the_type_of_the_caller",
        indoc! {"
            from typing import Generic, NotRequired, TypedDict, TypeVar

            T = TypeVar('T')


            def cedo() -> None:
                d = D[int](x=1, n=2)
                print(d['x'] + 1)


            try:
                cedo()
            except NameError as e:
                print(e)


            class D[U](TypedDict):
                x: U
                n: int


            class E(TypedDict, Generic[T]):
                y: T
                z: NotRequired[list[T]]


            class F(D[str]):
                w: bool


            class G[U](D[U], total=False):
                k: U


            def valor[V](d: D[V]) -> V:
                return d['x']


            cedo()
            d: D[int] = {'x': 1, 'n': 2}
            d['x'] = 5
            print(d, d['x'] + d['n'])
            e = E(y='a', z=['b'])
            print(e, e['y'].upper())
            if 'z' in e:
                print(e['z'][0].upper())
            f: F = {'x': 's', 'n': 1, 'w': True}
            g: G[str] = {'x': 'a', 'n': 1}
            print(f['x'].upper(), f, g, D[float](x=1.5, n=3)['x'] * 2)
            print(valor(d) + 1, valor(f).upper(), [k for k in d])
            print(D, type(D))
        "},
    );
}

/// `typing.py` calls a generic dataclass with type arguments, and the call
/// of its `__init__` comes after.
#[test]
fn a_call_of_a_generic_dataclass_has_a_frame_of_typing() {
    same_as_cpython(
        "a_call_of_a_generic_dataclass_has_a_frame_of_typing",
        indoc! {"
            from dataclasses import dataclass


            @dataclass
            class C[T]:
                x: T

                def __post_init__(self) -> None:
                    raise ValueError('ops')


            C[int](1)
        "},
    );
}

/// The default of a field runs in the function of the type parameters.
#[test]
fn a_default_of_a_generic_dataclass_has_a_frame_of_its_parameters() {
    same_as_cpython(
        "a_default_of_a_generic_dataclass_has_a_frame_of_its_parameters",
        indoc! {"
            from dataclasses import dataclass


            def g() -> int:
                raise ValueError('ops')


            @dataclass
            class C[T]:
                x: T
                y: int = g()
        "},
    );
}

/// The default of a field runs in the function of the type parameters.
#[test]
fn a_default_of_a_generic_named_tuple_has_a_frame_of_its_parameters() {
    same_as_cpython(
        "a_default_of_a_generic_named_tuple_has_a_frame_of_its_parameters",
        indoc! {"
            from typing import NamedTuple


            def g() -> int:
                raise ValueError('ops')


            class C[T](NamedTuple):
                x: T
                y: int = g()
        "},
    );
}

/// A generic `NamedTuple` goes through a place of a tuple of type variables
/// with its class.
#[test]
fn a_generic_named_tuple_keeps_its_class_in_a_tuple() {
    same_as_cpython(
        "a_generic_named_tuple_keeps_its_class_in_a_tuple",
        indoc! {"
            from typing import NamedTuple


            class Q[A, B](NamedTuple):
                a: A
                b: B


            def segundo[X, Y](t: tuple[X, Y]) -> Y:
                return t[1]


            def mesma[X, Y](t: tuple[X, Y]) -> tuple[X, Y]:
                return t


            print(segundo(Q(1, 'a')).upper(), mesma(Q(1, 'a')), mesma(Q(1, 'a'))[1].upper())
        "},
    );
}

#[test]
fn a_generic_protocol_keeps_the_type_of_the_caller() {
    same_as_cpython(
        "a_generic_protocol_keeps_the_type_of_the_caller",
        indoc! {"
            from typing import Protocol, TypeVar, Generic, Iterator

            class Get[T](Protocol):
                def get(self) -> T: ...

            class A:
                def __init__(self, x: int) -> None:
                    self.x = x
                def get(self) -> int:
                    return self.x

            class B:
                def get(self) -> str:
                    return 'b'

            class Box[T]:
                def __init__(self, x: T) -> None:
                    self.x = x
                def get(self) -> T:
                    return self.x

            def take[T](g: Get[T]) -> T:
                return g.get()

            def soma(g: Get[int]) -> int:
                return g.get() + 1

            print(take(A(3)) + 1, take(B()) + 'x', take(Box(4)) + 2, take(Box('s')) + 't')
            print(soma(A(1)), soma(Box(5)), soma(Box(True)))
            xs: list[Get[int]] = [A(1), Box(2)]
            print([x.get() * 2 for x in xs])
            def opt(g: Get[str] | None) -> str:
                return 'none' if g is None else g.get().upper()
            print(opt(None), opt(B()), opt(Box('q')))
        "},
    );
}

#[test]
fn a_protocol_of_a_type_var_keeps_the_type_of_the_caller() {
    same_as_cpython(
        "a_protocol_of_a_type_var_keeps_the_type_of_the_caller",
        indoc! {"
            from typing import Protocol, TypeVar, Generic
            T_co = TypeVar('T_co', covariant=True)
            T = TypeVar('T')
            K = TypeVar('K')
            class Src(Protocol[T_co]):
                def next_item(self) -> T_co: ...
            class Snk(Protocol, Generic[T]):
                def put(self, x: T) -> None: ...
                def last(self) -> T | None: ...
            class S:
                def next_item(self) -> list[int]:
                    return [1, 2]
            class P:
                def next_item(self) -> tuple[int, str]:
                    return 1, 'a'
            class Q:
                def __init__(self) -> None:
                    self.xs: list[str] = []
                def put(self, x: str) -> None:
                    self.xs.append(x)
                def last(self) -> str | None:
                    return self.xs[-1] if self.xs else None
            class QI:
                def __init__(self) -> None:
                    self.n: int | None = None
                def put(self, x: int) -> None:
                    self.n = x
                def last(self) -> int | None:
                    return self.n
            def f(s: Src[T]) -> T:
                return s.next_item()
            print(f(S())[0], f(P())[1])
            def g(s: Snk[T], x: T) -> T | None:
                print(s.last())
                s.put(x)
                return s.last()
            print(g(Q(), 'oi'), g(QI(), 3))
            def h(s: Snk[int]) -> None:
                s.put(7)
                r = s.last()
                if r is not None:
                    print(r + 1)
            h(QI())
            def pq(s: Src[tuple[int, str]]) -> str:
                a, b = s.next_item()
                return b * (a + 1)
            print(pq(P()))
        "},
    );
}

#[test]
fn the_special_methods_of_a_generic_protocol_run() {
    same_as_cpython(
        "the_special_methods_of_a_generic_protocol_run",
        indoc! {"
            from typing import Protocol, Iterator
            class Lt[T](Protocol):
                def __lt__(self, other: T, /) -> bool: ...
            class Item[K, V](Protocol):
                def __getitem__(self, k: K, /) -> V: ...
            class Tam[T](Protocol):
                def __len__(self) -> int: ...
                def __iter__(self) -> Iterator[T]: ...
            class Add[T](Protocol):
                def __add__(self, o: T, /) -> T: ...
            class Fn[A, R](Protocol):
                def __call__(self, a: A, /) -> R: ...
            def menor(a: Lt[int], b: int) -> bool:
                return a < b
            print(menor(1, 2), menor(3, 2))
            def at[K, V](c: Item[K, V], k: K) -> V:
                return c[k]
            print(at([10, 20], 1) + 1, at({'a': 'b'}, 'a') + 'c', at('xyz', 2), at((1, 2), 0))
            def lista[T](c: Tam[T]) -> list[T]:
                print(len(c))
                return [x for x in c]
            print(lista([1, 2]), lista('ab'), lista({3: 4}), lista((1, 'a')))
            def dobra(a: Add[int], n: int) -> int:
                return a + n
            print(dobra(2, 3))
            def ap[A, R](f: Fn[A, R], a: A) -> R:
                return f(a)
            def inc(x: int) -> int:
                return x + 1
            def tos(x: int) -> str:
                return str(x)
            print(ap(inc, 2) + 1, ap(tos, 2) + 'x')
        "},
    );
}

#[test]
fn a_generic_protocol_takes_objects_of_generic_classes() {
    same_as_cpython(
        "a_generic_protocol_takes_objects_of_generic_classes",
        indoc! {"
            from dataclasses import dataclass
            from typing import Protocol, Self
            class Cmp(Protocol):
                def cmp(self, o: Self) -> int: ...
            class Prod[T](Protocol):
                def make(self) -> T: ...
                def many(self, n: int) -> list[T]: ...
                def twice(self) -> 'Prod[T]': ...
            @dataclass
            class V[T]:
                v: T
                def make(self) -> T:
                    return self.v
                def many(self, n: int) -> list[T]:
                    return [self.v] * n
                def twice(self) -> 'Prod[T]':
                    return self
            class W(V[str]):
                def make(self) -> str:
                    return self.v + '!'
            @dataclass
            class Caixa[T]:
                p: Prod[T]
                def tira(self) -> T:
                    return self.p.make()
                def m(self) -> list[T]:
                    return self.p.twice().many(2)
            c = Caixa(V(3)); d = Caixa(W('a'))
            print(c.tira() + 1, d.tira() + 'b', c.m(), d.m())
            def fs[T](ps: list[Prod[T]]) -> list[T]:
                return [p.make() for p in ps]
            xs: list[Prod[int]] = [V(1), V(2)]
            ys: list[Prod[str]] = [W(\"x\"), V(\"y\")]
            print(fs(xs), fs(ys))
            print(c, d)
            def b[P: Prod[int]](p: P) -> P:
                print(p.make() + 1)
                return p
            print(b(V(4)).v)
        "},
    );
}

/// A method takes the value of a type variable as the type of its own
/// parameter.
#[test]
fn a_method_takes_the_argument_of_a_generic_protocol() {
    same_as_cpython(
        "a_method_takes_the_argument_of_a_generic_protocol",
        indoc! {"
            from typing import Protocol
            class Put[T](Protocol):
                def put(self, x: T) -> None: ...
            class A:
                def put(self, x: int) -> None:
                    print(x + 1)
            class F:
                def put(self, x: float) -> None:
                    print(x + 1.5)
            class L:
                def put(self, x: list[int]) -> None:
                    print(x[0])
            class N:
                def put(self, x: int | None) -> None:
                    print(x)
            class O:
                def put(self, x: object) -> None:
                    print(x)
            def pt[T](g: Put[T], x: T) -> None:
                g.put(x)
            def pf(g: Put[float]) -> None:
                g.put(2)
                g.put(2.5)
            pt(A(), 5)
            pt(F(), 1.5)
            pt(F(), 1)
            pt(L(), [3])
            pt(N(), None)
            pt(N(), 4)
            pt(O(), 'x')
            pf(F())
            pf(O())
        "},
    );
}

#[test]
fn a_method_of_a_generic_protocol_binds_every_parameter() {
    same_as_cpython(
        "a_method_of_a_generic_protocol_binds_every_parameter",
        indoc! {"
            from typing import Protocol
            class Var[T](Protocol):
                def f(self, a: T, *r: T) -> int: ...
            class D[T](Protocol):
                def g(self, a: T, b: int = 2) -> T: ...
            class A:
                def f(self, a: str, *r: str) -> int:
                    return len(a) + sum(len(x) for x in r)
            class B:
                def f(self, a: list[int], *r: list[int]) -> int:
                    return a[0] + len(r)
            class C:
                def g(self, a: str, b: int = 2) -> str:
                    return a * b
            class E:
                def g(self, a: tuple[int, int], b: int = 5) -> tuple[int, int]:
                    return a[1], b
            def f[T](v: Var[T], a: T) -> int:
                return v.f(a, a) + v.f(a)
            def g[T](v: D[T], a: T) -> T:
                v.g(a, 3)
                return v.g(a)
            def gs(v: D[str]) -> None:
                print(v.g('a', b_()) + v.g('c') )
            def b_() -> int:
                print('b')
                return 3
            def gt(v: D[tuple[int, int]]) -> None:
                x, y = v.g((1, 2))
                print(x, y)
            print(f(A(), 'ab'), f(B(), [3]))
            print(g(C(), 'q'), g(E(), (1, 2)))
            gs(C()); gt(E())
        "},
    );
}

#[test]
fn a_method_of_a_generic_protocol_gives_every_type() {
    same_as_cpython(
        "a_method_of_a_generic_protocol_gives_every_type",
        indoc! {"
            from typing import Protocol, Callable
            class Has[T](Protocol):
                def fn(self) -> Callable[[T], T]: ...
                def tup(self) -> tuple[T, T]: ...
                def op(self) -> T | None: ...
            class A:
                def fn(self) -> Callable[[int], int]:
                    return lambda x: x + 1
                def tup(self) -> tuple[int, int]:
                    return 1, 2
                def op(self) -> int | None:
                    return None
            class B:
                def fn(self) -> Callable[[str], str]:
                    return lambda x: x + 'b'
                def tup(self) -> tuple[str, str]:
                    return 'x', 'y'
                def op(self) -> str | None:
                    return 'o'
            def u[T](h: Has[T]) -> T:
                a, b = h.tup()
                print(a, h.tup())
                o = h.op()
                if o is not None:
                    return h.fn()(o)
                return h.fn()(b)
            def s(h: Has[str]) -> str:
                x, y = h.tup()
                o = h.op()
                return h.fn()(x) + y + (o or '')
            def i(h: Has[int]) -> int:
                x, y = h.tup()
                return h.fn()(x) + y
            print(u(A()) + 1, u(B()) + 'z', s(B()), i(A()))
        "},
    );
}

/// Every class satisfies the protocol for some type argument, so a call has
/// an arm for a class whose method gives a value of another type.
#[test]
fn the_result_of_a_generic_protocol_has_the_type_argument() {
    same_as_cpython(
        "the_result_of_a_generic_protocol_has_the_type_argument",
        indoc! {"
            from typing import Protocol
            class Get[T](Protocol):
                def get(self) -> T: ...
            class A:
                def get(self) -> int:
                    return 1
            class B:
                def get(self) -> str:
                    return 'b'
            class C:
                def get(self) -> list[int]:
                    return [1]
            def soma(g: Get[int]) -> None:
                x: int = g.get()
                print(x)
            def cat(g: Get[list[int]]) -> None:
                for i in g.get():
                    print(i)
            def bx(g: Get[bool]) -> None:
                if g.get(): print('s')
            def fl(g: Get[float]) -> None:
                print(g.get() + 1)
            class F:
                def get(self) -> float:
                    return 1.5
            class G:
                def get(self) -> tuple[int, str]:
                    return (1, 'a')
            def tp(g: Get[tuple[int, str]]) -> None:
                a, b = g.get()
                print(a, b)
            def tpo(g: Get[tuple[float, str]]) -> None:
                a, b = g.get()
                print(a + 0.5, b)
            soma(A())
            cat(C())
            fl(F())
            fl(A())
            tp(G())
            tpo(G())
        "},
    );
}

#[test]
fn a_generic_protocol_reads_an_item() {
    same_as_cpython(
        "a_generic_protocol_reads_an_item",
        indoc! {"
            from typing import Protocol
            class Item[K, V](Protocol):
                def __getitem__(self, k: K, /) -> V: ...
                def __contains__(self, k: object, /) -> bool: ...
            class A:
                def __getitem__(self, k: str) -> list[int]:
                    return [len(k)]
                def __contains__(self, k: object) -> bool:
                    return True
            class B:
                def __getitem__(self, k: tuple[int, int]) -> str:
                    return str(k)
                def __contains__(self, k: object) -> bool:
                    return False
            def at[K, V](c: Item[K, V], k: K) -> V:
                print(k in c)
                return c[k]
            def ai(c: Item[str, list[int]]) -> int:
                return c['abc'][0]
            print(at(A(), 'ab'), at(B(), (1, 2)), at([1], 0), ai(A()), ai({'abc': [4]}))
        "},
    );
}

#[test]
fn a_generic_protocol_changes_an_item() {
    same_as_cpython(
        "a_generic_protocol_changes_an_item",
        indoc! {"
            from typing import Protocol
            class Mm[K, V](Protocol):
                def __getitem__(self, k: K, /) -> V: ...
                def __setitem__(self, k: K, v: V, /) -> None: ...
                def __delitem__(self, k: K, /) -> None: ...
            class A:
                def __init__(self) -> None:
                    self.d: dict[str, list[int]] = {}
                def __getitem__(self, k: str) -> list[int]:
                    return self.d[k]
                def __setitem__(self, k: str, v: list[int]) -> None:
                    self.d[k] = v
                def __delitem__(self, k: str) -> None:
                    del self.d[k]
            class B:
                def __init__(self) -> None:
                    self.s = ''
                def __getitem__(self, k: tuple[int, int]) -> str:
                    return self.s + str(k)
                def __setitem__(self, k: tuple[int, int], v: str) -> None:
                    self.s += v
                def __delitem__(self, k: tuple[int, int]) -> None:
                    self.s = str(k[0])
            def troca[K, V](m: Mm[K, V], k: K, v: V) -> V:
                m[k] = v
                r = m[k]
                del m[k]
                return r
            def sa(m: Mm[str, list[int]]) -> None:
                m['z'] = [1]
                m['w'] = m['z']
                print(m['w'][0] + 1)
                del m['w']
            a = A(); b = B(); d: dict[str, list[int]] = {}
            print(troca(a, 'x', [1]), troca(b, (1, 2), 'q'), a.d, b.s)
            sa(a); sa(d)
            print(a.d, d)
        "},
    );
}

#[test]
fn a_builtin_value_is_a_value_of_a_generic_protocol() {
    same_as_cpython(
        "a_builtin_value_is_a_value_of_a_generic_protocol",
        indoc! {"
            from typing import Protocol
            class Item[K, V](Protocol):
                def __getitem__(self, k: K, /) -> V: ...
            class Mm[K, V](Protocol):
                def __getitem__(self, k: K, /) -> V: ...
                def __setitem__(self, k: K, v: V, /) -> None: ...
                def __delitem__(self, k: K, /) -> None: ...
            class Ap[T](Protocol):
                def append(self, x: T, /) -> None: ...
                def pop(self) -> T: ...
            class Gt[K, V](Protocol):
                def get(self, k: K, /) -> V | None: ...
            def at[K, V](c: Item[K, V], k: K) -> V:
                return c[k]
            print(at([1, 2], 1), at([1, 2], True), at('abc', 1), at((1, 2), 0), at(range(5), 3), at({'a': 1}, 'a'), at({(1, 2): 1}, (1, 2)))
            def rep[K, V](c: Mm[K, V], k: K, v: V) -> None:
                c[k] = v
                print(c)
                del c[k]
                print(c)
            rep([1, 2], 0, 5); rep({'a': 1}, 'b', 2); rep({'a': [1]}, 'b', [2])
            def push[T](c: Ap[T], x: T) -> T:
                c.append(x)
                c.append(x)
                return c.pop()
            xs = [1]
            print(push(xs, 3), xs)
            def g[K, V](c: Gt[K, V], k: K, d: V) -> V:
                r = c.get(k)
                return d if r is None else r
            print(g({'a': 1}, 'a', 0), g({'a': 1}, 'b', 0), g({1: 'x'}, 1, 'z'))
            try:
                at([1, 2], 7)
            except IndexError as e:
                print(e)
            try:
                at({'a': 1}, 'z')
            except KeyError as e:
                print(e)
        "},
    );
}

#[test]
fn an_operator_on_a_value_of_a_generic_protocol() {
    same_as_cpython(
        "an_operator_on_a_value_of_a_generic_protocol",
        indoc! {"
            from typing import Protocol
            class Add[T](Protocol):
                def __add__(self, o: T, /) -> T: ...
            class Or[T](Protocol):
                def __or__(self, o: T, /) -> T: ...
            class Mul[T, R](Protocol):
                def __mul__(self, o: T, /) -> R: ...
            def ad[T](a: Add[T], b: T) -> T:
                return a + b
            def our[T](a: Or[T], b: T) -> T:
                return a | b
            def mu[T, R](a: Mul[T, R], b: T) -> R:
                return a * b
            def acc[T](a: Add[T], b: T) -> T:
                b = a + b
                return a + b
            print(ad(1, 2) + 3, ad(1.5, 2), ad(1, True), ad('a', 'b') + 'c', ad([1], [2]) + [3], ad((1, 2), (3,)))
            print(our({1}, {2}), our(1, 2), our(True, False))
            print(mu('ab', 2), mu([1], 3), mu(2, 4), mu((1, 2), 2))
            print(acc(1, 2), acc('x', 'y'))
        "},
    );
}

#[test]
fn an_order_of_a_value_of_a_generic_protocol() {
    same_as_cpython(
        "an_order_of_a_value_of_a_generic_protocol",
        indoc! {"
            from typing import Protocol
            class Lt[T](Protocol):
                def __lt__(self, other: T, /) -> bool: ...
            class A:
                def __init__(self, x: int) -> None:
                    self.x = x
                def __lt__(self, o: 'A') -> bool:
                    return self.x < o.x
            class B:
                def __init__(self, x: str) -> None:
                    self.x = x
                def __lt__(self, o: str) -> bool:
                    return self.x < o
            def lt[T](a: Lt[T], b: T) -> bool:
                return a < b
            def ls(a: Lt[str], b: str) -> bool:
                return a < b
            print(lt(A(1), A(2)), lt(A(1), A(1)), lt(B('a'), 'b'), lt(3, 2), lt('a', 'b'))
            print(ls(B('a'), 'b'), ls('b', 'a'))
        "},
    );
}

#[test]
fn a_for_over_a_value_of_a_generic_protocol() {
    same_as_cpython(
        "a_for_over_a_value_of_a_generic_protocol",
        indoc! {"
            from typing import Protocol, Iterator
            class It[T](Protocol):
                def __iter__(self) -> Iterator[T]: ...
                def __len__(self) -> int: ...
            class A:
                def __iter__(self) -> Iterator[str]:
                    yield 'a'
                    yield 'b'
                def __len__(self) -> int:
                    return 2
            class B:
                def __iter__(self) -> Iterator[list[int]]:
                    return iter([[1], [2, 3]])
                def __len__(self) -> int:
                    return 2
            def ls[T](c: It[T]) -> list[T]:
                r: list[T] = []
                for x in c:
                    r.append(x)
                return r
            def si(c: It[list[int]]) -> int:
                n = 0
                for x in c:
                    n += x[0]
                return n + sum(len(y) for y in c)
            def sr(c: It[str]) -> str:
                return ''.join(c) + ''.join([x.upper() for x in c])
            print(ls(A()), ls(B()), ls({1, 2}), si(B()), sr(A()), sr('xy'), si([[1]]), sr({'k': 1}))
        "},
    );
}

#[test]
fn a_with_of_a_value_of_a_generic_protocol() {
    same_as_cpython(
        "a_with_of_a_value_of_a_generic_protocol",
        indoc! {"
            from typing import Protocol, Self
            class Add[T](Protocol):
                def __add__(self, o: T, /) -> T: ...
            class Cm[T](Protocol):
                def __enter__(self) -> T: ...
                def __exit__(self, a: object, b: object, c: object, /) -> None: ...
            class V:
                def __init__(self, x: int) -> None:
                    self.x = x
                def __add__(self, o: 'V') -> 'V':
                    return V(self.x + o.x)
            class U:
                def __add__(self, o: str) -> str:
                    return 'U' + o
            def ad[T](a: Add[T], b: T) -> T:
                return a + b
            class CA:
                def __enter__(self) -> str:
                    return 'ca'
                def __exit__(self, a: object, b: object, c: object, /) -> None:
                    print('fim')
            class CB:
                def __enter__(self) -> list[int]:
                    return [1]
                def __exit__(self, a: object, b: object, c: object, /) -> None:
                    print('fim b')
            def w[T](c: Cm[T]) -> T:
                with c as x:
                    print(x)
                    return x
            def wl(c: Cm[list[int]]) -> None:
                with c as x:
                    print(x[0])
            print(ad(V(1), V(2)).x, ad(U(), 'z') + '!', ad(1, 2) + 3, ad('a', 'b'))
            print(w(CA()) + 'x', w(CB())[0])
            wl(CB())
        "},
    );
}

#[test]
fn a_generic_protocol_names_itself() {
    same_as_cpython(
        "a_generic_protocol_names_itself",
        indoc! {"
            from typing import Protocol, TypeVar, Generic, Iterator, Self
            class Node[T](Protocol):
                def val(self) -> T: ...
                def nxt(self) -> 'Node[T] | None': ...
            class L[T]:
                def __init__(self, v: T, n: 'Node[T] | None') -> None:
                    self.v = v
                    self.n = n
                def val(self) -> T:
                    return self.v
                def nxt(self) -> 'Node[T] | None':
                    return self.n
            class M:
                def val(self) -> str:
                    return 'fim'
                def nxt(self) -> Node[str] | None:
                    return None
            def todos[T](n: Node[T] | None) -> list[T]:
                r: list[T] = []
                while n is not None:
                    r.append(n.val())
                    n = n.nxt()
                return r
            print(todos(L(1, L(2, None))), todos(L('a', M())))
            class Fn[A, R](Protocol):
                def __call__(self, a: A, /) -> R: ...
            def ap[A, R](f: Fn[A, R], xs: list[A]) -> list[R]:
                return [f(x) for x in xs]
            def d(x: int) -> str:
                return str(x * 2)
            def t(p: tuple[int, str]) -> list[str]:
                return [p[1]] * p[0]
            print(ap(d, [1, 2]), ap(t, [(2, 'a')]))
            class K:
                k = 2
                def m(self, x: int) -> int:
                    return x * self.k
            print(ap(K().m, [4]))
            T = TypeVar('T', bound=int, covariant=True)
            class Bd(Protocol[T]):
                def g(self) -> T: ...
            class I:
                def g(self) -> int:
                    return 4
            class J:
                def g(self) -> bool:
                    return True
            def b(x: Bd[T]) -> T:
                print(x.g() + 1)
                return x.g()
            print(b(I()), b(J()))
        "},
    );
}

#[test]
fn a_call_of_a_value_of_a_generic_protocol() {
    same_as_cpython(
        "a_call_of_a_value_of_a_generic_protocol",
        indoc! {"
            from typing import Protocol, Callable
            class Fn[A, R](Protocol):
                def __call__(self, a: A, /) -> R: ...
            def ap[A, R](f: Fn[A, R], x: A) -> R:
                return f(x)
            def ai(f: Fn[int, list[int]]) -> int:
                return f(3)[0]
            def l(x: list[int]) -> int:
                return x[0]
            def s(x: str) -> str:
                return x + 's'
            def p(x: tuple[int, str]) -> tuple[int, str]:
                a, b = x
                return a + 1, b
            def li(x: int, y: int = 1) -> list[int]:
                return [x + y]
            def o(x: int | None) -> str | None:
                return None if x is None else str(x)
            def h(f: Callable[[int], int]) -> int:
                return f(1)
            def inc(x: int) -> int:
                return x + 1
            print(ap(l, [5]) + 1, ap(s, 'a') + 'b', ap(p, (1, 'x')), ai(li), ap(o, None), ap(o, 3), ap(li, 4))
            print(ap(h, inc))
            g: Fn[str, str] = s
            print(g('z'))
            def op(x: str) -> str | None:
                return x or None
            def ol(x: int) -> 'B | None':
                return None
            class B:
                def __call__(self, x: float) -> str | None:
                    return None if x > 1 else 'b'
            print(ap(op, ''), ap(op, 'a'), ap(ol, 1), ap(B(), 2.5))
            def az(f: Fn[int, list[int] | None]) -> None:
                r = f(3)
                print(r is None or r[0])
            az(li)
        "},
    );
}

#[test]
fn a_call_of_an_alias_makes_an_object_of_the_class() {
    same_as_cpython(
        "a_call_of_an_alias_makes_an_object_of_the_class",
        indoc! {"
            class C[T]:
                def __init__(self, x: T) -> None:
                    self.x = x
            A = C[int]
            B = C[str]
            print(A(2).x + 1, B('a').x + 'b')
            def f() -> C[int]:
                return A(3)
            print(f().x + 1, isinstance(f(), C))
            y: A = A(4)
            print(y.x)
        "},
    );
}

#[test]
fn an_alias_of_every_kind_of_class() {
    same_as_cpython(
        "an_alias_of_every_kind_of_class",
        indoc! {"
            from dataclasses import dataclass
            from typing import NamedTuple, TypedDict, TypeVar, Generic, TypeAlias
            T = TypeVar('T')
            @dataclass
            class D(Generic[T]):
                x: T
                y: int = 1
            class P[A, B](NamedTuple):
                a: A
                b: B
            class TD[V](TypedDict):
                v: V
            DI = D[int]
            PI: TypeAlias = P[int, str]
            TI = TD[int]
            DT = D[list[T]]
            Par = tuple[T, T]
            print(DI(3), DI(x=4, y=5), PI(1, 'a'), PI(b='z', a=2).b, TI(v=3))
            def g(p: Par[int]) -> int:
                return p[0] + p[1]
            print(g((1, 2)), DT[int]([1]))
            class E[T](Exception):
                def __init__(self, x: T) -> None:
                    super().__init__(x)
                    self.x = x
            EI = E[int]
            try:
                raise EI(3)
            except E as e:
                print(e, e.args)
        "},
    );
}

#[test]
fn a_call_of_an_alias_has_a_frame_of_typing() {
    same_as_cpython(
        "a_call_of_an_alias_has_a_frame_of_typing",
        indoc! {"
            class C[T]:
                def __init__(self, x: T) -> None:
                    self.x = x
                    if x == 0:
                        raise ValueError('zero')
            A = C[int]
            def f(n: int) -> None:
                A(n)
            f(1)
            f(0)
        "},
    );
}

/// The read of the alias comes before the arguments.
#[test]
fn a_call_of_an_alias_before_its_assignment_raises_name_error() {
    same_as_cpython(
        "a_call_of_an_alias_before_its_assignment_raises_name_error",
        indoc! {"
            class C[T]:
                def __init__(self, x: T) -> None:
                    self.x = x
            def f() -> int:
                return A(1).x
            def h() -> int:
                print('h')
                return 2
            def g() -> C[int]:
                return A(h())
            try:
                g()
            except NameError as e:
                print(e)
            A = C[int]
            print(f())
            f2 = g()
            print(f2.x)
        "},
    );
}

#[test]
fn a_generic_alias_annotates_as_its_type() {
    same_as_cpython(
        "a_generic_alias_annotates_as_its_type",
        indoc! {"
            type Lista[T] = list[T]
            type Par[A, B] = tuple[A, B]
            type Talvez[T] = T | None
            type F[A, R] = 'Callable[[A], R]'
            from typing import Callable
            type G[T] = dict[str, Lista[T]]
            class No[T]:
                def __init__(self, x: T, n: 'Talvez[No[T]]') -> None:
                    self.x = x
                    self.n = n
            type Arv[T] = No[T] | None
            def cab(xs: Lista[int]) -> Talvez[int]:
                return xs[0] if xs else None
            def par[A, B](a: A, b: B) -> Par[A, B]:
                return a, b
            def troca[A, B](p: Par[A, B]) -> Par[B, A]:
                return p[1], p[0]
            def ap[A, R](f: F[A, R], x: A) -> R:
                return f(x)
            def soma(n: Arv[int]) -> int:
                return 0 if n is None else n.x + soma(n.n)
            def pega[T](d: G[T], k: str) -> T:
                return d[k][0]
            xs: Lista[str] = ['a']
            print(cab([1]), cab([]), par(1, 'x')[1] + 'y', troca(par(1, 'x'))[1] + 1, xs)
            def dob(x: int) -> str:
                return str(x) * 2
            print(ap(dob, 4) + '!', soma(No(1, No(2, None))), pega({'k': [3]}, 'k') + 1)
        "},
    );
}

#[test]
fn an_alias_with_two_assignments_of_one_class() {
    same_as_cpython(
        "an_alias_with_two_assignments_of_one_class",
        indoc! {"
            class C[T]:
                def __init__(self, x: T) -> None:
                    self.x = x
            class D[T]:
                def __init__(self, x: T) -> None:
                    self.x = x
            import math
            if math.pi > 3:
                A = C[int]
            else:
                A = C[int]
            print(A(1).x)
        "},
    );
}

#[test]
fn an_alias_takes_every_form_of_argument() {
    same_as_cpython(
        "an_alias_takes_every_form_of_argument",
        indoc! {"
            from typing import TypedDict
            class D[T](TypedDict):
                x: T
            class C[T]:
                def __init__(self, x: T, *r: T, k: int = 0) -> None:
                    self.x = x
                    self.n = len(r) + k
            A = C[int]
            B = D[int]
            def f() -> D[int]:
                return B(x=1)
            if False:
                f()
            else:
                print(0)
            xs = [1, 2]
            a = A(1, *xs, k=3)
            print(a.n, A(5, 6).n, f(), [A(i).x for i in xs])
        "},
    );
}

#[test]
fn an_alias_of_a_generic_protocol_annotates_as_the_protocol() {
    same_as_cpython(
        "an_alias_of_a_generic_protocol_annotates_as_the_protocol",
        indoc! {"
            from typing import Protocol, TypedDict
            class P[T](Protocol):
                def f(self) -> T: ...
            class X:
                def f(self) -> int:
                    return 1
            PI = P[int]
            type Q[T] = P[T] | None
            def g(p: PI, q: Q[int]) -> int:
                return p.f() + (0 if q is None else q.f())
            print(g(X(), None), g(X(), X()))
        "},
    );
}

/// A function calls the class that the name has when it runs, which the
/// checker does not tell.
#[test]
fn a_call_of_an_alias_of_two_classes_is_unsupported() {
    let program = indoc! {"
        class C[T]:
            def __init__(self, x: T) -> None:
                self.x = x
        class D[T]:
            def __init__(self, x: T) -> None:
                self.x = x
        def f() -> None:
            print(type(A(1)))
        A = C[int]
        f()
        A = D[int]
        f()
    "};
    assert_eq!(
        unsupported_at(program),
        ("a call of a name of two types".to_owned(), "A(1)")
    );
}

/// A type parameter of an alias that stands for many types.
#[test]
fn an_alias_of_many_type_variables_is_unsupported() {
    for (program, what, node) in [
        ("type A[*Ts] = tuple[*Ts]\n", "a TypeVarTuple", "*Ts"),
        ("type A[**P] = int\n", "a ParamSpec", "**P"),
    ] {
        assert_eq!(unsupported_at(program), (what.to_owned(), node));
    }
}
