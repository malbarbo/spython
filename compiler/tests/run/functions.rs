//! Functions, their calls, and the globals that they read and assign.

use indoc::{formatdoc, indoc};

use super::{same_as_cpython, succeeds_as_cpython, unsupported};

#[test]
fn a_function_takes_its_arguments_and_returns_its_result() {
    same_as_cpython(
        "a_function_takes_its_arguments_and_returns_its_result",
        indoc! {"
            def soma(a: int, b: int) -> int:
                total = a + b
                return total

            def maior(a: int, b: int) -> int:
                if a > b:
                    return a
                else:
                    return b

            def eco(s: str, vezes: int) -> None:
                while vezes > 0:
                    print(s)
                    vezes -= 1

            def primeiro(n: int) -> int:
                i = 2
                while True:
                    if n % i == 0:
                        return i
                    i += 1

            def nada(b: bool) -> None:
                if b:
                    return
                print('nada')

            def par(n: int) -> bool:
                return n % 2 == 0

            def texto(b: bool) -> str:
                if b:
                    return 'sim'
                return 'não'

            print(soma(2, 3), maior(soma(1, 1), 7), maior(9, 4))
            eco('oi', 2)
            print(primeiro(91), par(4), texto(par(3)))
            nada(True)
            nada(False)
        "},
    );
}

#[test]
fn a_function_assigns_a_global_that_it_declares() {
    same_as_cpython(
        "a_function_assigns_a_global_that_it_declares",
        indoc! {"
            count = 0
            name = 'a'


            def bump(n: int) -> int:
                global count, name
                count += n
                if count > 2:
                    name = name + 'b'
                return count


            def local() -> None:
                count = 10
                print(count)


            print(bump(1), bump(2), count, name)
            local()
            print(count)
        "},
    );
}

#[test]
fn a_global_that_only_a_function_assigns_has_a_value_after_the_call() {
    same_as_cpython(
        "a_global_that_only_a_function_assigns_has_a_value_after_the_call",
        indoc! {"
            name: str


            def init() -> None:
                global name
                name = 'ana'


            def show() -> None:
                print(name)


            init()
            show()
            print(name)  # ty: ignore[possibly-unresolved-reference]
        "},
    );
}

#[test]
fn a_global_read_before_its_assignment_raises_name_error() {
    same_as_cpython(
        "a_global_read_before_its_assignment_raises_name_error",
        indoc! {"
            def bump() -> None:
                global total
                total += 1


            bump()
            total = 0
        "},
    );
}

#[test]
fn a_global_holds_the_values_that_a_function_assigns() {
    same_as_cpython(
        "a_global_holds_the_values_that_a_function_assigns",
        indoc! {"
            x = 1
            m = None


            def f() -> None:
                global x
                x = 'a'


            def g() -> None:
                print(x)


            def setm(v: int) -> None:
                global m
                m = v


            g()
            f()
            g()
            print(x)
            print(m)
            setm(4)
            print(m)
        "},
    );
}

#[test]
fn a_function_reads_the_globals_and_calls_a_function_defined_after_it() {
    same_as_cpython(
        "a_function_reads_the_globals_and_calls_a_function_defined_after_it",
        indoc! {"
            base = 10

            def f(n: int) -> int:
                return g(n) + base

            def g(n: int) -> int:
                return n * fator

            fator = 3
            print(f(2))
            base = 100
            print(f(2))
        "},
    );
}

#[test]
fn an_exception_in_a_function_has_the_frames_of_the_calls() {
    same_as_cpython(
        "an_exception_in_a_function_has_the_frames_of_the_calls",
        indoc! {"
            def k(n: int) -> int:
                return 1 // n

            def g(n: int) -> int:
                return k(n) + 1

            print(g(1))
            print(k(2) + g(0))
        "},
    );
}

#[test]
fn a_read_of_a_local_before_its_assignment_raises_unbound_local_error() {
    same_as_cpython(
        "a_read_of_a_local_before_its_assignment_raises_unbound_local_error",
        indoc! {"
            def f(a: int) -> int:
                if a > 0:
                    x = 1
                return x + 7 // a  # ty: ignore[possibly-unresolved-reference]

            def g(n: int) -> int:
                return f(n) + 1

            print(g(1))
            print(g(0))
        "},
    );
}

#[test]
fn a_read_of_a_global_before_its_assignment_raises_name_error() {
    same_as_cpython(
        "a_read_of_a_global_before_its_assignment_raises_name_error",
        indoc! {"
            def h() -> int:
                return y

            print(h())
            y = 3
        "},
    );
}

#[test]
fn a_call_before_the_def_raises_name_error() {
    same_as_cpython(
        "a_call_before_the_def_raises_name_error",
        indoc! {"
            def g() -> int:
                return f() + 1

            print('antes')
            print(g())

            def f() -> int:
                return 1
        "},
    );
}

#[test]
fn a_call_before_the_def_in_the_module_raises_name_error() {
    same_as_cpython(
        "a_call_before_the_def_in_the_module_raises_name_error",
        indoc! {"
            print(f())  # ty: ignore[unresolved-reference]

            def f() -> int:
                return 1
        "},
    );
}

#[test]
fn a_function_that_may_give_none_returns_it_at_the_end() {
    same_as_cpython(
        "a_function_that_may_give_none_returns_it_at_the_end",
        indoc! {r#"
            from typing import Callable, Protocol

            type Number = int | None

            class Truth(Protocol):
                def __bool__(self) -> bool: ...

            class Quiet:
                def __enter__(self) -> None:
                    print("enter")

                def __exit__(self, a: object, b: object, c: object) -> bool:
                    return True

            class A:
                def __init__(self, x: int) -> None:
                    self.x = x

                @property
                def big(self) -> int | None:
                    if self.x > 1:
                        return self.x

                @staticmethod
                def digit(n: int) -> str | None:
                    for i in range(n):
                        if i == 3:
                            return str(i)

                def up(self, n: int) -> "A | None":
                    while n > 0:
                        n -= 2
                        if n == self.x:
                            return A(n)

            class B(A):
                def up(self, n: int) -> "B | None":
                    try:
                        if n > 1:
                            return B(n)
                    finally:
                        print("finally")

            def union(n: int) -> int | str | None:
                with Quiet():
                    return 1 // n

            def alias(n: int) -> Number:
                if n > 0:
                    return n

            def any_object(n: int) -> object:
                if n > 0:
                    return n

            def protocol(n: int) -> Truth:
                if n > 0:
                    return n

            def pair(n: int) -> tuple[int, int] | None:
                if n > 0:
                    return n, n

            def number(n: int) -> float | None:
                try:
                    return 1 / n
                except ZeroDivisionError:
                    print("zero")

            def nothing(n: int) -> bool | None:
                pass

            def function(n: int) -> Callable[[int], int] | None:
                def inner(k: int) -> int | None:
                    if k > n:
                        return k

                print(inner(1), inner(9))
                if n > 1:
                    return lambda x: x + n

            for n in [0, 4]:
                print(union(n), alias(n), any_object(n), protocol(n))
                print(pair(n), number(n), nothing(n), function(n) is None)
                print(A(n).big, A.digit(n))
                for a in [A(n), B(n)]:
                    print(a.up(6) is None, a.up(1) is None)
        "#},
    );
}

#[test]
fn a_constant_condition_ends_the_path_of_a_function() {
    same_as_cpython(
        "a_constant_condition_ends_the_path_of_a_function",
        indoc! {r#"
            def message(n: int) -> int:
                if n > 0:
                    return n
                assert False, f"bad {n}"

            def zero(n: int) -> int:
                if n > 0:
                    return n
                else:
                    assert 0

            def none(n: int) -> int:
                if n > 0:
                    return n
                assert None, "none"

            def loop(n: int) -> int:
                while 1:
                    n += 1
                    if n > 9:
                        return n

            for f in [message, zero, none, loop]:
                print(f(1))
                try:
                    print(f(0))
                except AssertionError as e:
                    print(repr(e))
            message(0)
        "#},
    );
}

#[test]
fn a_function_that_may_end_without_a_return_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
                def f(n: int) -> int | str:  # ty: ignore[invalid-implicit-return]
                    if n > 0:
                        return 1
            "}),
        "a function that may end without a return"
    );
    assert_eq!(
        unsupported(indoc! {"
                def f(n: int) -> int:  # ty: ignore[invalid-implicit-return]
                    if n > 0:
                        return 1
            "}),
        "a function that may end without a return"
    );
    assert_eq!(
        unsupported(indoc! {"
                def f(n: int) -> int:  # ty: ignore[invalid-implicit-return]
                    while True:
                        if n > 0:
                            break
                        return 1
            "}),
        "a function that may end without a return"
    );
    assert_eq!(
        unsupported(indoc! {"
                def f(n: int) -> int:  # ty: ignore[invalid-implicit-return]
                    while True:
                        while n > 0:
                            n = n - 1
                        else:
                            break
            "}),
        "a function that may end without a return"
    );
    assert_eq!(
        unsupported(indoc! {"
                def f(xs: list[int]) -> int:  # ty: ignore[invalid-implicit-return]
                    for x in xs:
                        if x > 0:
                            break
                    else:
                        return 0
            "}),
        "a function that may end without a return"
    );
    assert_eq!(
        unsupported(indoc! {"
                def f(xs: list[int]) -> int:  # ty: ignore[invalid-implicit-return]
                    for x in xs:
                        for y in xs:
                            pass
                        else:
                            break
                    else:
                        return 0
            "}),
        "a function that may end without a return"
    );
}

#[test]
fn a_def_outside_what_the_compiler_covers_is_unsupported() {
    let params = (0..1001).map(|i| format!("p{i}: int")).collect::<Vec<_>>();
    assert_eq!(
        unsupported(&formatdoc! {"
            def f({}) -> int:
                return 1
        ", params.join(", ")}),
        "a def with more than 1000 parameters"
    );
    assert_eq!(
        unsupported(indoc! {"
            def f(n: int) -> int:
                return n

            print(f)
        "}),
        "print of a function"
    );
    assert_eq!(
        unsupported(indoc! {"
                def f() -> int:
                    return 1

                print(f(n=1))  # ty: ignore[unknown-argument]
            "}),
        "a call with these arguments"
    );
}

#[test]
fn a_call_evaluates_its_keyword_arguments_in_the_order_of_the_call() {
    same_as_cpython(
        "a_call_evaluates_its_keyword_arguments_in_the_order_of_the_call",
        indoc! {"
            def show(a: int, b: str, c: float) -> None:
                print(a, b, c)


            def trace(n: int) -> int:
                print('eval', n)
                return n


            def inner() -> None:
                show(c=1.5, a=trace(4), b='w' * trace(2))


            show(1, c=2.5, b='x')
            show(c=float(trace(1)), b='y', a=trace(2))
            show(b='z', a=trace(3), c=0.5)
            show(trace(5), 'v', c=float(trace(6)))
            inner()
        "},
    );
}

#[test]
fn a_call_gives_a_keyword_only_parameter_by_its_name() {
    same_as_cpython(
        "a_call_gives_a_keyword_only_parameter_by_its_name",
        indoc! {"
            def trace(n: int) -> int:
                print('eval', n)
                return n


            def show(a: int, *, sep: str, times: int) -> None:
                print(str(a) + sep * times)


            def only(*, a: int, b: int) -> int:
                return a - b


            print(only(b=trace(1), a=trace(2)))
            show(trace(3), times=trace(2), sep='-')
        "},
    );
}

#[test]
fn a_def_evaluates_a_default_once_and_a_call_without_the_argument_takes_it() {
    same_as_cpython(
        "a_def_evaluates_a_default_once_and_a_call_without_the_argument_takes_it",
        indoc! {"
            def trace(n: int) -> int:
                print('eval', n)
                return n


            base = 10


            def show(a: int, b: int = trace(base), *, sep: str = '-', end: str = '.') -> None:
                print(str(a) + sep + str(b) + end)


            base = 20
            show(1)
            show(2, 3)
            show(4, end='!')
            show(b=trace(5), a=trace(6), sep='+')
            show(sep=':', a=7)


            def inner() -> None:
                show(8)
                show(9, sep='=')


            inner()
        "},
    );
}

#[test]
fn a_default_that_raises_stops_the_def() {
    same_as_cpython(
        "a_default_that_raises_stops_the_def",
        indoc! {"
            def f(n: int = 1 // 0) -> int:  # ty: ignore[division-by-zero]
                return n


            print(f())
        "},
    );
}

#[test]
fn a_call_with_a_keyword_argument_before_the_def_raises_name_error() {
    same_as_cpython(
        "a_call_with_a_keyword_argument_before_the_def_raises_name_error",
        indoc! {"
            def trace(n: int) -> int:
                print('eval', n)
                return n


            show(b=trace(1), a=trace(2))  # ty: ignore[unresolved-reference]


            def show(a: int, b: int) -> None:
                print(a, b)
        "},
    );
}

#[test]
fn each_call_outside_what_the_compiler_covers_has_its_own_message() {
    assert_eq!(
        unsupported(indoc! {"
            print(dir())
        "}),
        "a call of a function that the module does not define"
    );
}

/// A name with a second `def` calls the function of the last `def` that
/// ran, in the code of the module and in a function.
#[test]
fn a_second_def_replaces_the_function_of_the_name() {
    same_as_cpython(
        "a_second_def_replaces_the_function_of_the_name",
        indoc! {"
            def area(lado: int) -> int:
                return lado * lado

            def dobro(lado: int) -> int:
                return 2 * area(lado)

            print(area(3), dobro(3))

            def area(lado: int, altura: int = 2) -> int:
                return lado * altura

            print(area(3), area(3, 4), dobro(3))
            for i in range(2):
                print(area(i + 1), dobro(i))

                def area(lado: int, altura: int = 5) -> int:
                    return lado + altura

            print(area(1), dobro(1))
        "},
    );
}

/// A call of a name with two `def`s runs each argument once, binds it by
/// the parameters of the function that runs, and keeps the frames of the
/// traceback.
#[test]
fn a_call_of_a_name_with_two_defs_binds_by_the_def_that_ran() {
    same_as_cpython(
        "a_call_of_a_name_with_two_defs_binds_by_the_def_that_ran",
        indoc! {"
            def mostra(n: int) -> int:
                print('arg', n)
                return n

            def divide(a: int, b: int = 1) -> int:
                return a // b

            def usa(x: int) -> int:
                return divide(mostra(x), b=mostra(2))

            print(usa(7))

            def divide(a: int, b: int = 0) -> int:
                return b // a

            print(usa(3))
            print(usa(0))
        "},
    );
}

/// A `def` in each branch of an `if` gives the name the function of the
/// branch that ran.
#[test]
fn a_call_of_a_name_with_defs_in_branches_calls_the_one_that_ran() {
    same_as_cpython(
        "a_call_of_a_name_with_defs_in_branches_calls_the_one_that_ran",
        indoc! {"
            def antes() -> int:
                return f(1)

            def f(x: int) -> int:
                return x

            def f(x: int) -> int:
                return x + 1

            print(antes())

            def sim(n: int) -> bool:
                return n > 0

            if sim(0):
                def g(x: int) -> int:
                    return x
            else:
                def g(x: int) -> int:
                    return -x
            print(g(1))
        "},
    );
}

/// A call before any `def` of a name with two raises `NameError`.
#[test]
fn a_call_before_the_defs_of_a_name_raises_name_error() {
    same_as_cpython(
        "a_call_before_the_defs_of_a_name_raises_name_error",
        indoc! {"
            def antes() -> int:
                return f(1)

            def g() -> int:
                return 0

            print(g())
            print(antes())

            def f(x: int) -> int:
                return x

            def f(x: int) -> int:
                return x + 1
        "},
    );
}

/// The `NameError` of a name near a name with two `def`s suggests it once
/// one of them ran.
#[test]
fn a_name_near_a_name_with_two_defs_suggests_it() {
    same_as_cpython(
        "a_name_near_a_name_with_two_defs_suggests_it",
        indoc! {"
            def area(x: int) -> int:
                return x

            def area(x: int) -> int:
                return 2 * x

            def errada() -> int:
                return aera(1)

            print(area(1))
            print(errada())

            def aera(x: int) -> int:
                return x
        "},
    );
}

#[test]
fn a_call_in_a_function_of_defs_with_two_types_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            def f() -> int:
                return 1

            def g() -> None:
                print(f())

            def f() -> str:
                return 'a'
        "}),
        "a call of a name whose functions give two types"
    );
}

/// A function and a method with positional-only parameters take their
/// arguments by place, and the parameters after `/` by place or by name.
#[test]
fn a_def_with_positional_only_parameters_binds_its_arguments() {
    same_as_cpython(
        "a_def_with_positional_only_parameters_binds_its_arguments",
        indoc! {"
            def resto(a: int, b: int, /, c: int = 0) -> int:
                return a % b + c

            def tudo(a: int, /) -> int:
                return a

            class P:
                def __init__(self, x: int, /, y: int = 0) -> None:
                    self.x = x
                    self.y = y

                def soma(self, /, k: int) -> int:
                    return self.x + self.y + k

                @classmethod
                def novo(cls, x: int, /) -> 'P':
                    return cls(x)

                @staticmethod
                def dobro(x: int, /) -> int:
                    return 2 * x

            print(resto(7, 3), resto(7, 3, 5), resto(7, 3, c=10), tudo(4))
            p = P(1, y=2)
            print(p.x, p.y, p.soma(3), p.soma(k=4), P.novo(5).x, P.dobro(6))
        "},
    );
}

#[test]
fn a_def_with_args_takes_the_extra_positional_arguments_as_a_tuple() {
    same_as_cpython(
        "a_def_with_args_takes_the_extra_positional_arguments_as_a_tuple",
        indoc! {"
            def soma(*xs: int) -> int:
                total = 0
                for x in xs:
                    total += x
                return total

            def junta(sep: str, *partes: str, fim: str = '.') -> str:
                return sep.join(partes) + fim

            def mostra(primeiro: object, *resto: object) -> None:
                print(primeiro, resto, len(resto), type(resto).__name__)

            def efeito(n: int) -> int:
                print('efeito', n)
                return n

            def ordem(a: int, *xs: int, k: int) -> None:
                print(a, xs, k)

            print(soma(), soma(1), soma(1, 2, 3))
            print(junta('-'), junta('-', 'a'), junta('-', 'a', 'b', fim='!'))
            mostra(1)
            mostra(1, 'a', 2.5, None, [3])
            ordem(efeito(1), efeito(2), efeito(3), k=efeito(4))
            ordem(efeito(1), k=efeito(2))

            class P:
                def __init__(self, *xs: int) -> None:
                    self.xs = xs

                def mais(self, *ys: int) -> tuple[int, ...]:
                    return self.xs + ys

                @classmethod
                def de(cls, *xs: int) -> 'P':
                    return cls(len(xs), 0)

                @staticmethod
                def conta(*xs: str) -> int:
                    return len(xs)

            class Q(P):
                def __init__(self, a: int, *xs: int) -> None:
                    super().__init__(a, len(xs))

                def mais(self, *ys: int) -> tuple[int, ...]:
                    return ys

            p = P(1, 2)
            print(p.xs, P().xs, p.mais(), p.mais(3, 4), P.conta('a', 'b'), P.de(1, 2, 3).xs)
            q: P = Q(5, 6)
            print(q.xs, q.mais(7, 8))
        "},
    );
}

#[test]
fn a_def_with_kwargs_takes_the_extra_keyword_arguments_as_a_dict() {
    same_as_cpython(
        "a_def_with_kwargs_takes_the_extra_keyword_arguments_as_a_dict",
        indoc! {"
            def efeito(n: int) -> int:
                print('efeito', n)
                return n


            def f(a: int, b: int = 0, **kw: int) -> None:
                print(a, b, kw)


            def g(*xs: int, sep: str = ' ', **opts: object) -> None:
                print(xs, sep, opts)


            def h(a: int, /, **kw: int) -> None:
                print(a, kw)


            f(1)
            f(1, 2, x=3, y=4)
            f(a=efeito(1), extra=efeito(2), b=efeito(3), mais=efeito(4))
            f(x=efeito(5), a=efeito(6))
            f(1, z=True)
            g()
            g(1, 2, sep='-', k='v', n=None, l=[1])
            h(1, a=2)

            def tudo(*xs: int, k: int = 0, **kw: int) -> None:
                print(xs, k, kw)

            tudo(efeito(1), x=efeito(2))
            tudo(efeito(1), efeito(2), x=efeito(3), k=efeito(4), y=efeito(5))


            class P:
                def __init__(self, **kw: str) -> None:
                    self.kw = kw

                def m(self, a: int, **kw: str) -> dict[str, str]:
                    kw['a'] = str(a)
                    return kw

                @classmethod
                def de(cls, **kw: str) -> 'P':
                    return cls()

                @staticmethod
                def s(**kw: int) -> int:
                    return sum(kw.values())


            p = P(x='1', y='2')
            print(p.kw)
            print(p.m(1, b='2'))
            print(p.m(b=str(efeito(7)), a=efeito(8)))
            print(P.de(q='1').kw)
            print(P.s(a=1, b=2), P.s())


            class Q(P):
                def __init__(self, n: int, **kw: str) -> None:
                    super().__init__(n=str(n), outro='x')


            print(Q(3, z='1').kw)
        "},
    );
}

/// A call with `*xs` or `**d` raises the `TypeError` of CPython where its
/// arguments do not bind, in the order of CPython, and shows the frame of
/// the call alone.
#[test]
fn a_call_with_star_args_raises_where_its_arguments_do_not_bind() {
    let lines = [
        "f(*tres)",
        "f(*vazia)",
        "f(*vazia, **dd(b=1))",
        "f(1, *um, **dd(b=3))",
        "f(*um, **dd(x=2))",
        "f(*um, **dd(x=2, b=3))",
        "f(*dois, **dd(b=3, x=4))",
        "f(*tres, **dd(k=1))",
        "f(*tres, **dd(k=1, x=1))",
        "f(a=1, **dd(a=2))",
        "f(**dd(a=2), a=1)",
        "f(1, **dd(b=1), **dd(b=2))",
        "q(*um, **dd(k=1))",
        "q(*tres, **dd(k=1))",
        "q(**dd(c=1))",
        "p(*vazia, **dd(a=1, b=2))",
        "p(*dois, **dd(a=1))",
        "p(*dois, **dd(c=1))",
        "r(*vazia)",
        "r(*dois)",
        "r(*vazia, a=1)",
        "k(**dd(a=1))",
        "k(*quatro, **dd(x=1))",
        "w(*vazia, **dd(a=1))",
        "nada(*um)",
        "nada(*vazia, **dd(z=1))",
        "efeito(1, **dd(b=efeito(2)), b=efeito(3), x=efeito(4))",
        "f(\n    *tres,\n)",
    ];
    for line in lines {
        same_as_cpython(
            "a_call_with_star_args_raises_where_its_arguments_do_not_bind",
            &formatdoc! {"
                def f(a: int, b: int = 2) -> int:
                    return a

                def q(a: int, b: int, c: int, *, k: int) -> int:
                    return a

                def p(a: int, b: int, /, c: int = 0) -> int:
                    return a

                def r(a: int) -> int:
                    return a

                def k(a: int, b: int, *, c: int, d: int, e: int) -> int:
                    return a

                def w(a: int, /, **kw: int) -> int:
                    return a

                def nada() -> int:
                    return 0

                def efeito(n: int, b: int = 0, x: int = 0) -> int:
                    print(n)
                    return n

                def dd(**kw: int) -> dict[str, int]:
                    return kw

                vazia: list[int] = []
                um = [1]
                dois = [1, 2]
                tres = [1, 2, 3]
                quatro = [1, 2, 3, 4]
                {line}
            "},
        );
    }
}

/// A call with `*xs` runs its arguments by place first, then its arguments
/// by name, as CPython does, and a lone `*xs` becomes a tuple after the
/// arguments by name. The read of the name raises `NameError` before the
/// `def` and before the arguments.
#[test]
fn a_call_with_star_args_runs_its_arguments_in_the_order_of_cpython() {
    let lines = [
        "print(f(k=p(1), *[p(2)]))",
        "print(f(*xs, k=xs.append(2)))",
        "print(f(*xs, 9, k=xs.append(2)))",
        "print(f(p(5), *[p(6)], k=p(7), **dd(z=p(8)), y=p(9)))",
        "print(usa())",
    ];
    for line in lines {
        same_as_cpython(
            "a_call_with_star_args_runs_its_arguments_in_the_order_of_cpython",
            &formatdoc! {"
                def p(n: int) -> int:
                    print('p', n)
                    return n

                def f(*args: int, **kw: object) -> str:
                    return f'{{args}} {{kw}}'

                def dd(**kw: int) -> dict[str, int]:
                    return kw

                def usa() -> int:
                    return antes(p(0), *xs)

                xs = [1]
                {line}

                def antes(*args: int) -> int:
                    return 0
            "},
        );
    }
}

/// A call with `*xs` or `**d` binds its arguments when it runs, as CPython
/// binds them, with `*args`, `**kwargs`, defaults and keyword-only
/// parameters.
#[test]
fn a_call_with_star_args_binds_its_arguments_at_run_time() {
    same_as_cpython(
        "a_call_with_star_args_binds_its_arguments_at_run_time",
        indoc! {"
            def f(a: int, b: int = 2, *, k: int = 0) -> str:
                return f'{a} {b} {k}'

            def s(a: int, b: str) -> str:
                return f'{a} {b}'

            def g(a: int, /, b: int = 2, *xs: int, k: int, **kw: object) -> str:
                return f'{a} {b} {xs} {k} {kw}'

            def h(*xs: str) -> str:
                return ','.join(xs)

            def nada() -> int:
                return 7

            ns = [1, 2, 3]
            vazia: list[int] = []
            nomes: list[str] = []
            sem: dict[str, int] = {}
            d: dict[str, int] = {'k': 5}
            print(f(*[1]), f(*[1, 8]), f(*(1, 6), k=3))
            print(f(1, **{'k': 4}), f(**{'a': 2, 'b': 7}), f(*vazia, a=9))
            print(g(*ns, k=1), g(1, *ns, 5, **d), g(*ns, **d, z=1, y=2))
            print(g(1, **d), g(*[1], **{'a': 3, 'k': 0}))
            print(h(*'abc'), h(*nomes), h('x', *['y', 'z'], 'w'), nada(*vazia), nada(**sem))
            t = (1, 'q')
            print(s(*t), f(*range(4, 6)))

            class P:
                def __init__(self, n: int) -> None:
                    self.n = n

            def tipos(b: bool, o: P, n: P | None, x: float, *, s: str = '-', **kw: str) -> str:
                return f'{b} {o.n} {n} {x} {s} {kw}'

            def junta(x: int, acc: list[int] = []) -> list[int]:
                acc.append(x)
                return acc

            textos: dict[str, str] = {'s': 'S', 'outro': 'O'}
            print(tipos(*[True], *[P(1)], None, 2.5, **textos))
            print(tipos(**{'b': False, 'o': P(2), 'n': P(3), 'x': 1}).count(' '))
            print(junta(*[1]), junta(**{'x': 2}), junta(*(3,)))
        "},
    );
}

/// A call of a method with `*xs` or `**d` binds its arguments by the method
/// of the class of the object, as `super()` and a `staticmethod` do, and
/// the object runs before the arguments.
#[test]
fn a_call_of_a_method_with_star_args_binds_its_arguments_at_run_time() {
    same_as_cpython(
        "a_call_of_a_method_with_star_args_binds_its_arguments_at_run_time",
        indoc! {"
            class B:
                def __init__(self, a: int, b: int) -> None:
                    self.a = a
                    self.b = b

                def m(self, x: int, y: int) -> int:
                    return x + y + self.a

                def t(self, x: int, *r: int, k: str, **kw: int) -> str:
                    return f'{self.a} {x} {r} {k} {kw}'

                @staticmethod
                def s(x: int, *r: int, **kw: str) -> str:
                    return f'{x} {r} {kw}'


            class C(B):
                def __init__(self, a: int, b: int) -> None:
                    d: dict[str, int] = {'b': b}
                    super().__init__(a, **d)

                def m(self, x: int, y: int) -> int:
                    xs: list[int] = [x]
                    return super().m(*xs, y=y) * 10


            class D(C):
                pass


            def efeito(n: int) -> list[int]:
                print('efeito', n)
                return [n]


            def pega(o: B) -> B:
                print('pega')
                return o


            def todos(o: B) -> None:
                print(o.a, o.b)
                dois: list[int] = [1, 2]
                y: dict[str, int] = {'y': 5}
                print(o.m(*dois), o.m(*[1], **y), o.m(**{'x': 1, 'y': 2}))
                print(pega(o).m(*efeito(1), *efeito(2)))
                print(o.t(*dois, 3, k='k', **{'z': 4}), o.t(1, k='k'))


            todos(B(1, 2))
            todos(C(1, 2))
            todos(D(3, 4))
            tres: list[int] = [1, 2, 3]
            print(B.s(*tres, **{'k': 'v'}), B(0, 0).s(*[1]), C.s(*tres))
        "},
    );
}

/// A call of a method with `*xs` or `**d` raises the `TypeError` of
/// CPython, which names the method of the class of the object.
#[test]
fn a_call_of_a_method_with_star_args_raises_where_its_arguments_do_not_bind() {
    let lines = [
        "o.m(*tres)",
        "o.m(*um)",
        "o.m(*um, **dd(x=5))",
        "o.m(*um, **dd(self=5))",
        "o.m(x=1, **dd(x=5))",
        "b.m(*tres)",
        "b.m(x=1, **dd(x=5))",
        "d.m(x=1, **dd(x=5))",
        "o.t(*vazia, **dd(k=1))",
        "B.s(*vazia)",
        "B.s(*um, **dd(x=1))",
        "o.s(x=1, **dd(x=5))",
        "o.r(*um)",
    ];
    for line in lines {
        same_as_cpython(
            "a_call_of_a_method_with_star_args_raises_where_its_arguments_do_not_bind",
            &formatdoc! {"
                class B:
                    def m(self, x: int, y: int) -> int:
                        return x + y

                    def t(self, x: int, *, k: int) -> int:
                        return x

                    @staticmethod
                    def s(x: int, y: int = 0) -> int:
                        return x

                    def r(self, x: int) -> int:
                        return x


                class C(B):
                    def m(self, x: int, y: int) -> int:
                        return x * y

                    def r(self, x: int) -> int:
                        xs: list[int] = [x, x]
                        return super().r(*xs)


                class D(C):
                    pass


                def dd(**kw: int) -> dict[str, int]:
                    return kw

                o: B = C()
                b = B()
                d = D()
                vazia: list[int] = []
                um = [1]
                tres = [1, 2, 3]
                {line}
            "},
        );
    }
}

/// A call of a method through its class with `*xs` or `**d` binds the
/// object as the first argument, as a call of the function does, and calls
/// that method even when the class of the object overrides it.
#[test]
fn a_call_of_a_method_through_its_class_with_star_args_binds_at_run_time() {
    let source = |line: &str| {
        formatdoc! {"
            class B:
                def __init__(self, a: int, b: int = 2) -> None:
                    self.a = a
                    self.b = b

                def m(self, x: int, y: int) -> int:
                    return self.a + x + y


            class C(B):
                def __init__(self, xs: list[int], d: dict[str, int]) -> None:
                    B.__init__(self, *xs, **d)

                def m(self, x: int, y: int) -> int:
                    return 100


            def efeito(n: int) -> list[int]:
                print('efeito', n)
                return [n]


            def dd(**kw: int) -> dict[str, int]:
                return kw


            c = C([1], {{'b': 7}})
            um = [1]
            tres = [1, 2, 3]
            print(c.a, c.b, B.m(c, *um, **dd(y=2)), C.m(c, *um, y=2))
            print(B.m(c, *efeito(1), *efeito(2)))
            {line}
        "}
    };
    let name = "a_call_of_a_method_through_its_class_with_star_args_binds_at_run_time";
    same_as_cpython(name, &source(""));
    let lines = [
        "C(tres, {})",
        "C(um, dd(a=1))",
        "B.m(c, *tres)",
        "B.m(c, *um, **dd(self=5))",
        "B.m(c, x=1, **dd(x=5))",
    ];
    for line in lines {
        same_as_cpython(name, &source(line));
    }
}

/// A call of a class, or of a class value, with `*xs` or `**d` binds the
/// arguments to the parameters of the `__init__` that runs when the call
/// runs. A call of a class value without them binds its arguments to an
/// `__init__` with `*args` or `**kwargs` as CPython does.
#[test]
fn a_call_of_a_class_with_star_args_binds_at_run_time() {
    let source = |line: &str| {
        formatdoc! {"
            from dataclasses import dataclass, field
            from typing import NamedTuple


            class B:
                def __init__(self, a: int, b: int = 2) -> None:
                    self.a = a
                    self.b = b


            class C(B):
                pass


            class K:
                def __init__(self, *args: int, **kw: int) -> None:
                    self.args = args
                    self.kw = kw


            class E:
                pass


            class R:
                def __init__(self, **kw: int) -> None:
                    raise ValueError('r')


            @dataclass
            class D:
                x: int
                ys: list[int] = field(default_factory=list)
                z: int = 3


            @dataclass
            class P:
                x: int


            class Q(P):
                pass


            class N(NamedTuple):
                a: int
                b: int = 5


            def make(cls: type[B], xs: list[int], d: dict[str, int]) -> B:
                return cls(*xs, **d)


            def again(cls: type[B], d: dict[str, int]) -> B:
                return cls(a=1, **d)


            def gather(cls: type[K]) -> K:
                return cls(1, 2, z=1)


            def empty(cls: type[E], xs: list[int]) -> E:
                return cls(*xs)


            class G:
                def __init__(self, a: int, /, *args: int, k: int = 0, **kw: int) -> None:
                    self.all = (a, args, k, kw)


            class H(G):
                def __init__(self, b: int, *args: int) -> None:
                    self.all = (b, args, 0, vazio)


            def build(cls: type[G]) -> G:
                return cls(1, 2, 3, a=4, k=5)


            um = [1]
            vazio: dict[str, int] = {{}}
            b = make(B, um, vazio)
            c = make(C, [], {{'a': 4, 'b': 6}})
            print(type(b).__name__, b.a, b.b, type(c).__name__, c.a, c.b)
            k = K(*um, 2, x=3, **{{'y': 4}})
            print(k.args, k.kw, gather(K).args, gather(K).kw)
            print(type(empty(E, [])).__name__, type(E(**vazio)).__name__)
            d = D(*(1,))
            d.ys.append(1)
            print(d, D(*(1,)), D(*(1, [2], 4)))
            print(Q(**{{'x': 7}}), N(*um), N(**{{'a': 2, 'b': 3}}))
            print(build(G).all)
            {line}
        "}
    };
    let name = "a_call_of_a_class_with_star_args_binds_at_run_time";
    same_as_cpython(name, &source(""));
    let lines = [
        "make(B, [1, 2, 3], {})",
        "make(C, [], {'c': 1})",
        "make(C, [1], {'a': 1})",
        "make(B, [], {})",
        "again(C, {'a': 2})",
        "empty(E, [1])",
        "d1: dict[str, int] = {'a': 1}\nE(**d1)",
        "P(*um, *um)",
        "d1: dict[str, int] = {'y': 1}\nQ(**d1)",
        "N(*um, *um, *um)",
        "R(**{'a': 1})",
        "build(H)",
    ];
    for line in lines {
        same_as_cpython(name, &source(line));
    }
}

#[test]
fn a_call_binds_its_extra_arguments_to_args_without_the_checker() {
    same_as_cpython(
        "a_call_binds_its_extra_arguments_to_args_without_the_checker",
        indoc! {"
            def f(a: int = 1, *xs: int) -> str:
                return f'{a} {xs}'

            def usa() -> None:
                print(f(), f(5), f(5, 6, 7))

            usa()

            def f(a: int = 1, *xs: int) -> str:
                return f'outro {a} {len(xs)}'

            usa()

            def conta(n: int, *acc: int) -> tuple[int, ...]:
                if n == 0:
                    return acc
                return conta(n - 1, n)

            print(conta(0), conta(0, 1, 2), conta(3))

            def efeito(n: int) -> int:
                print('efeito', n)
                return n

            def g(a: int = 1, **kw: int) -> str:
                return f'{a} {kw}'

            def usa_g() -> None:
                print(g(), g(x=1), g(x=efeito(1), a=efeito(2), y=efeito(3)))

            usa_g()

            def g(a: int = 1, **kw: int) -> str:
                return f'outro {a} {len(kw)}'

            usa_g()
        "},
    );
}

#[test]
fn a_def_with_args_outside_what_the_compiler_covers_is_unsupported() {
    let cases = [
        (
            indoc! {"
                def f(*xs: int) -> int:
                    return len(xs)

                g = f
            "},
            "a function with *args or **kwargs as a value",
        ),
        (
            indoc! {"
                def f(**kw: int) -> int:
                    return len(kw)

                g = f
            "},
            "a function with *args or **kwargs as a value",
        ),
        (
            indoc! {"
                def f() -> None:
                    def g(**kw: int) -> int:
                        return len(kw)

                    print(g(a=1))
            "},
            "**kwargs in a def inside a function",
        ),
        (
            indoc! {"
                class A:
                    def __call__(self, **kw: int) -> int:
                        return len(kw)

                d = {'a': 1}
                print(A()(**d))
            "},
            "a call with these arguments",
        ),
        (
            indoc! {"
                class A:
                    def m(self, kw: dict[str, int]) -> int:
                        return len(kw)

                class B(A):
                    def m(self, **kw: int) -> int:  # ty: ignore[invalid-method-override]
                        return len(kw)
            "},
            "an override with other parameters or result",
        ),
        (
            indoc! {"
                class A:
                    def __add__(self, **kw: int) -> int:
                        return len(kw)

                print(A().__add__())
            "},
            "a method of an operator other than (self, other)",
        ),
        (
            indoc! {"
                def f() -> None:
                    def g(*xs: int) -> int:
                        return len(xs)

                    print(g(1))
            "},
            "*args in a def inside a function",
        ),
        (
            indoc! {"
                class A:
                    @classmethod
                    def m(cls, *xs: int) -> int:
                        return len(xs)

                ys = [1, 2]
                print(A.m(*ys))
            "},
            "a call with these arguments",
        ),
        (
            indoc! {"
                class A:
                    def m(self, xs: tuple[int, ...]) -> int:
                        return len(xs)

                class B(A):
                    def m(self, *xs: int) -> int:  # ty: ignore[invalid-method-override]
                        return len(xs)
            "},
            "an override with other parameters or result",
        ),
        (
            indoc! {"
                class A:
                    def __add__(self, *xs: int) -> int:
                        return len(xs)

                print(A() + 1)
            "},
            "a method of an operator other than (self, other)",
        ),
    ];
    for (source, what) in cases {
        assert_eq!(unsupported(source), what, "{source}");
    }
}

/// A call of a function with `*args` of `object` goes to a copy of the
/// function with a parameter for each argument of `*args`, which makes the
/// tuple of `*args` when it starts.
#[test]
fn a_call_of_a_function_with_star_args_goes_to_a_copy_for_its_shape() {
    same_as_cpython(
        "a_call_of_a_function_with_star_args_goes_to_a_copy_for_its_shape",
        indoc! {r#"
            def junta(sep: str, *partes: object, fim: str = "!") -> str:
                r = ""
                for p in partes:
                    r = r + str(p) + sep
                return r + fim + str(len(partes)) + str(partes)


            def conta(*xs: object) -> int:
                if len(xs) == 0:
                    return 0
                return 1 + conta(*xs[1:])


            def efeito(n: int) -> int:
                print("efeito", n)
                return n


            print(junta(",", 1, "a", 2.5, None, fim="?"))
            print(junta("-"))
            print(junta("-", [1, 2], (3, "x")))
            print(junta(fim=".", sep="/"))
            print(junta("+", efeito(1), efeito(2), fim=str(efeito(3))))
            o: object = 3
            print(junta(":", o, o))
            print(conta(1, "b", 3.0), conta(True, None))
        "#},
    );
}

#[test]
fn a_call_in_a_function_finds_a_function_with_args_after_its_def() {
    same_as_cpython(
        "a_call_in_a_function_finds_a_function_with_args_after_its_def",
        indoc! {"
            def g() -> None:
                print(count(1, 'a'))


            try:
                g()
            except NameError as e:
                print(e)


            def count(*xs: object) -> int:
                return len(xs) if len(xs) < 3 else 1 + count(1, 'b')


            g()
            print(count(1, 2, 3))
        "},
    );
}

/// An engine takes 1000 parameters in a function, and the code of a value
/// takes the value as one more.
#[test]
fn a_class_or_a_function_value_over_the_limit_of_parameters_is_unsupported() {
    let list = |count: usize, item: fn(usize) -> String, sep: &str| {
        (0..count).map(item).collect::<Vec<_>>().join(sep)
    };
    let fields = |count| list(count, |i| format!("    f{i}: int"), "\n");
    let factories = |count| {
        let field = |i| format!("    f{i}: list[int] = field(default_factory=list)");
        list(count, field, "\n")
    };
    let params = |count| list(count, |i| format!("p{i}: int"), ", ");
    let args = |count| list(count, |i| i.to_string(), ", ");
    let init = "a class whose __init__ has more than 1000 parameters";
    let dataclass = "from dataclasses import dataclass, field\n\n\n@dataclass\nclass D:\n";
    let named = "from typing import NamedTuple\n\n\nclass D(NamedTuple):\n";
    assert_eq!(unsupported(&format!("{dataclass}{}\n", fields(1001))), init);
    assert_eq!(
        unsupported(&format!("{dataclass}{}\n", factories(501))),
        init
    );
    assert_eq!(unsupported(&format!("{named}{}\n", fields(1001))), init);

    let value = "a function with more than 999 parameters as a value";
    let def = |count| format!("def f({}) -> int:\n    return p7\n", params(count));
    assert_eq!(unsupported(&format!("{}\n\ng = f\n", def(1000))), value);
    let inner = format!(
        "def o() -> int:\n    def f({}) -> int:\n        return p7\n\n    return 1\n",
        params(1000)
    );
    assert_eq!(unsupported(&inner), value);

    for (name, program) in [
        (
            "dataclass",
            format!(
                "{dataclass}{}\n\n\nprint(D({}).f7)\n",
                fields(1000),
                args(1000)
            ),
        ),
        (
            "factories",
            format!("{dataclass}{}\n\n\nprint(D().f7)\n", factories(500)),
        ),
        (
            "named_tuple",
            format!("{named}{}\n\n\nprint(D({}).f7)\n", fields(1000), args(1000)),
        ),
        (
            "value",
            format!("{}\n\ng = f\nprint(g({}))\n", def(999), args(999)),
        ),
        (
            "call",
            format!("{}\n\nprint(f({}))\n", def(1000), args(1000)),
        ),
    ] {
        succeeds_as_cpython(&format!("at_the_limit_of_parameters_{name}"), &program);
    }
}

/// The message suggests the nearest parameter that takes a keyword, for a
/// function, a method, a class and a value of a class.
#[test]
fn an_unknown_keyword_argument_suggests_a_parameter() {
    succeeds_as_cpython(
        "an_unknown_keyword_argument_suggests_a_parameter",
        indoc! {"
            from dataclasses import dataclass
            @dataclass
            class P:
                alpha: int = 0
                beta: int = 1
                def m(self, *, gamma: int = 0) -> None: ...
            class Q:
                def __init__(self, first: int = 1, /, second: int = 2) -> None: ...
            def f(name: int = 0, other: int = 1) -> int:
                return name + other
            def go(kw: dict[str, int]) -> None:
                try:
                    print(f(**kw))
                except TypeError as e:
                    print(e)
                try:
                    P(**kw)
                except TypeError as e:
                    print(e)
                try:
                    P().m(**kw)
                except TypeError as e:
                    print(e)
                try:
                    Q(**kw)
                except TypeError as e:
                    print(e)
                c: type[P] = P
                try:
                    c(**kw)
                except TypeError as e:
                    print(e)
            for k in ('nam', 'zzzz', 'slf', 'alph', 'gama', 'Beta', 'secnd', 'firs', 'othér', 'nome'):
                go({k: 1})
        "},
    );
}

/// `self` is a suggestion, and a parameter by place alone is not. A name of
/// another length or case has the distance of CPython.
#[test]
fn a_suggestion_of_a_parameter_leaves_out_the_positional_only_ones() {
    succeeds_as_cpython(
        "a_suggestion_of_a_parameter_leaves_out_the_positional_only_ones",
        indoc! {"
            class P:
                def __init__(self, name: str = 'a') -> None:
                    self.name = name
            def go(kw: dict[str, str]) -> None:
                try:
                    P(**kw)
                except TypeError as e:
                    print(e)
            go({'slf': 'a'})
            go({'Name': 'a'})
            def f(alpha: int, /, beta: int = 1, *, gamma: int = 2) -> None: ...
            def g(kw: dict[str, int]) -> None:
                for k in ('alph', 'bta', 'gama', 'gmmaa', 'BETA', 'x' * 60, '', 'be'):
                    try:
                        f(1, **{k: 1})
                    except TypeError as e:
                        print(e)
            g({})
        "},
    );
}

/// The first parameter of the `__new__` of a `NamedTuple` is `_cls`.
#[test]
fn an_unknown_field_of_a_named_tuple_suggests_a_field() {
    succeeds_as_cpython(
        "an_unknown_field_of_a_named_tuple_suggests_a_field",
        indoc! {"
            from typing import NamedTuple


            class T(NamedTuple):
                alpha: int = 0


            def go(c: type[T], kw: dict[str, int]) -> None:
                try:
                    print(c(**kw))
                except TypeError as e:
                    print(e)
                try:
                    print(T(**kw))
                except TypeError as e:
                    print(e)


            for k in ('alph', '_cl', 'cls', 'alpha'):
                go(T, {k: 1})
        "},
    );
}
