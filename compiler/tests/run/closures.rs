//! Functions as values: the name of a function, the call of a value, a
//! `lambda` and a `def` inside a function, with the variables that they
//! capture.

use indoc::{formatdoc, indoc};

use super::{run, same_as_cpython, succeeds_as_cpython, unsupported, unsupported_at};

#[test]
fn the_name_of_a_function_is_a_value() {
    same_as_cpython(
        "the_name_of_a_function_is_a_value",
        indoc! {"
            from typing import Callable

            def dobro(n: int) -> int:
                return 2 * n

            def triplo(n: int) -> int:
                return 3 * n

            fs: list[Callable[[int], int]] = [dobro, triplo, dobro]
            g = dobro
            h: Callable[[int], int] = triplo
            fs.append(h)
            print(len(fs), bool(g), h is None)
            print(g == dobro, g != triplo, g is h, fs == [dobro, triplo, dobro, h])
            tabela: dict[str, Callable[[int], int]] = {'dobro': dobro}
            print(tabela == {'dobro': g}, tabela == {'dobro': h})
        "},
    );
}

#[test]
fn a_read_of_a_function_before_its_def_raises_name_error() {
    same_as_cpython(
        "a_read_of_a_function_before_its_def_raises_name_error",
        indoc! {"
            def usa() -> None:
                g = depois
                print('nunca')

            usa()

            def depois() -> None:
                print('depois')
        "},
    );
}

#[test]
fn print_of_a_function_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            def f() -> None:
                pass

            print(f)
        "}),
        "print of a function"
    );
}

#[test]
fn a_call_of_a_function_value_runs_its_function() {
    same_as_cpython(
        "a_call_of_a_function_value_runs_its_function",
        indoc! {"
            from typing import Callable

            def dobro(n: int) -> int:
                return 2 * n

            def soma(a: int, b: int) -> int:
                return a + b

            def diga(s: str) -> None:
                print('diga', s)

            def aplica(f: Callable[[int], int], v: int) -> int:
                return f(v)

            def escolhe(b: bool) -> Callable[[int, int], int]:
                return soma

            def divide(n: int) -> int:
                return 10 // n

            fs: list[Callable[[int], int]] = [dobro, divide]
            g = dobro
            print(g(3), aplica(dobro, 4), fs[0](5), escolhe(True)(1, 2))
            h: Callable[[str], None] = diga
            h('oi')
            print(aplica(divide, 0))
        "},
    );
}

/// A function whose result is narrower than the result of the `Callable`
/// stays the same function.
#[test]
fn a_function_value_may_have_a_wider_result() {
    same_as_cpython(
        "a_function_value_may_have_a_wider_result",
        indoc! {"
            from typing import Callable

            def dobro(n: int) -> int:
                return 2 * n

            def aplica(f: Callable[[int], int | None], v: int) -> int | None:
                return f(v)

            def local() -> None:
                g: Callable[[int], object] = dobro
                print(g(2), g is dobro, g == dobro)

            f: Callable[[int], int | None] = dobro
            print(f(3), f is dobro, f == dobro)
            print(aplica(dobro, 4))
            fs: list[Callable[[int], float]] = [dobro]
            print(fs[0](5), fs[0] is dobro, dobro in fs)
            local()
        "},
    );
}

#[test]
fn a_call_of_a_function_value_counts_against_the_recursion_limit() {
    same_as_cpython(
        "a_call_of_a_function_value_counts_against_the_recursion_limit",
        indoc! {"
            from typing import Callable

            def conta(n: int) -> int:
                if n == 0:
                    return 0
                return 1 + f(n - 1)

            f: Callable[[int], int] = conta
            print(f(500))
            print(f(2000))
        "},
    );
}

#[test]
fn a_call_of_a_variable_before_its_assignment_raises_name_error() {
    same_as_cpython(
        "a_call_of_a_variable_before_its_assignment_raises_name_error",
        indoc! {"
            def conta(n: int) -> int:
                return n

            def usa() -> int:
                return g(1)

            print(usa())
            g = conta
        "},
    );
}

#[test]
fn a_call_of_a_local_before_its_assignment_raises_unbound_local_error() {
    same_as_cpython(
        "a_call_of_a_local_before_its_assignment_raises_unbound_local_error",
        indoc! {"
            def g() -> None:
                print('g')

            def f() -> None:
                while True:
                    h()  # ty: ignore[possibly-unresolved-reference]
                    h = g

            f()
        "},
    );
}

/// The value holds no names of parameters, so the names come from the
/// `def`s that the checker finds.
#[test]
fn a_call_through_another_name_takes_a_keyword() {
    same_as_cpython(
        "a_call_through_another_name_takes_a_keyword",
        indoc! {"
            import sys
            from typing import Callable


            def f(x: int, a: int = 10, b: int = 20) -> str:
                return f'f {x} {a} {b}'


            def fim(x: int, *, key: Callable[[int], int] | None = None) -> int:
                return x if key is None else key(x)


            def mostra(n: int) -> int:
                print('arg', n)
                return n


            g = f
            print(g(1, a=2), g(1, b=2), g(b=1, x=2), g(1, 2, b=3), g(x=5))
            print(g(b=mostra(1), a=mostra(2), x=mostra(3)))
            insort = fim
            print(insort(3), insort(3, key=lambda n: n * 2))


            def dentro(k: int) -> None:
                h = g
                print(h(k, b=k))

                def soma(x: int, y: int = k) -> int:
                    return x + y

                s = soma
                k = 100
                print(s(x=1), s(y=2, x=1))


            dentro(7)
        "},
    );
}

/// A name with one of a few functions takes the keyword when it goes to the
/// same place in each of them, and a parameter without an argument takes
/// the default of the function that the name holds.
#[test]
fn a_call_of_one_of_two_functions_takes_a_keyword_of_the_same_place() {
    same_as_cpython(
        "a_call_of_one_of_two_functions_takes_a_keyword_of_the_same_place",
        indoc! {"
            def f(x: int, a: int = 1, k: int = 2) -> str:
                return f'f {x} {a} {k}'


            def h(y: int, b: int = 3, k: int = 4) -> str:
                return f'h {y} {b} {k}'


            def usa(c: bool) -> None:
                if c:
                    g = f
                else:
                    g = h
                print(g(1, k=5), g(1))
                p = f if c else h
                print(p(1, 2, k=6))


            usa(True)
            usa(False)
            atual = f


            def troca() -> None:
                global atual
                atual = h


            print(atual(0, k=9))
            troca()
            print(atual(0, k=9))
        "},
    );
}

#[test]
fn a_keyword_that_no_one_place_of_a_function_value_takes_is_unsupported() {
    let defs = indoc! {"
        def f(x: int, k: int = 0) -> int:
            return x + k


        def h(k: int, x: int = 5) -> int:
            return x * k


    "};
    let two_places = indoc! {"
        def usa(c: bool) -> None:
            g = f if c else h
            print(g(x=1, k=2))
    "};
    // The checker sees `f` alone in the attribute after the assignment.
    let attribute = indoc! {"
        class A:
            def __init__(self) -> None:
                self.op = f

            def troca(self) -> None:
                self.op = h


        a = A()
        a.op = f
        a.troca()
        print(a.op(x=1, k=7))
    "};
    // Here it sees both, since a function changes the global.
    let global = indoc! {"
        atual = f


        def troca() -> None:
            global atual
            atual = h


        troca()
        print(atual(x=1, k=2))
    "};
    for program in [two_places, attribute, global] {
        assert_eq!(
            unsupported(&format!("{defs}{program}")),
            "a call of a function value with these arguments",
            "{program}"
        );
    }
}

#[test]
fn a_lambda_is_a_function_with_the_frame_lambda() {
    same_as_cpython(
        "a_lambda_is_a_function_with_the_frame_lambda",
        indoc! {"
            from typing import Callable

            def aplica(f: Callable[[int], int], v: int) -> int:
                return f(v)

            base = 10
            dobro: Callable[[int], int] = lambda x: 2 * x
            print(dobro(4), aplica(lambda y: y + base, 5), (lambda: 'oi')())
            fs: list[Callable[[int], int]] = []
            i = 0
            while i < 3:
                fs.append(lambda n: n * n)
                i += 1
            print(fs[0] == fs[1], fs[0] == fs[0], fs[0](3), fs[2](4))
            diz: Callable[[str], None] = lambda s: print('diz', s)
            diz('a')
            quebra: Callable[[int], int] = lambda n: 10 // n
            print(aplica(quebra, 0))
        "},
    );
}

#[test]
fn a_lambda_that_reads_a_global_before_its_assignment_raises_name_error() {
    same_as_cpython(
        "a_lambda_that_reads_a_global_before_its_assignment_raises_name_error",
        indoc! {"
            from typing import Callable

            f: Callable[[], int] = lambda: depois + 1
            print(f())
            depois = 1
        "},
    );
}

#[test]
fn a_lambda_captures_the_variables_of_its_function() {
    same_as_cpython(
        "a_lambda_captures_the_variables_of_its_function",
        indoc! {"
            from dataclasses import dataclass
            from typing import Callable

            @dataclass
            class Conta:
                saldo: float

                def depositador(self) -> Callable[[float], float]:
                    return lambda v: self.saldo + v

            def soma_de(k: int) -> Callable[[int], int]:
                return lambda x: x + k

            def aninhado(a: int) -> Callable[[int], Callable[[int], int]]:
                nome = 'x'
                return lambda b: lambda c: a + b + c + len(nome)

            def opcional(s: str | None) -> Callable[[], str]:
                return lambda: 'nada' if s is None else s

            print(soma_de(3)(4), aninhado(1)(2)(3))
            print(Conta(1.5).depositador()(2.0))
            print(opcional(None)(), opcional('a')())
        "},
    );
}

/// A variable that changes after the capture lives in a cell, and the
/// function sees its last value, as in CPython.
#[test]
fn a_lambda_sees_the_last_value_of_a_variable_that_changes() {
    same_as_cpython(
        "a_lambda_sees_the_last_value_of_a_variable_that_changes",
        indoc! {"
            from typing import Callable

            def lacos() -> None:
                fs: list[Callable[[], int]] = []
                i = 0
                while i < 3:
                    fs.append(lambda: i)
                    i += 1
                print(fs[0](), fs[1](), fs[2]())
                gs: list[Callable[[], int]] = []
                for j in range(3):
                    gs.append(lambda: j * 10)
                print(gs[0](), gs[2]())

            def muda() -> None:
                texto = 'a'
                g: Callable[[], str] = lambda: texto + '!'
                print(g())
                texto = 'b'
                print(g())

            def param_muda(n: int) -> Callable[[], int]:
                g: Callable[[], int] = lambda: n * 2
                n = n + 1
                return g

            lacos()
            muda()
            print(param_muda(5)())
        "},
    );
}

#[test]
fn a_lambda_that_reads_a_variable_without_a_value_raises_name_error() {
    same_as_cpython(
        "a_lambda_that_reads_a_variable_without_a_value_raises_name_error",
        indoc! {"
            from typing import Callable

            def condicional(b: bool) -> Callable[[], int]:
                if b:
                    x = 1
                return lambda: x

            print(condicional(True)())
            valr = 3

            def antes() -> None:
                g: Callable[[], int] = lambda: valor + 1
                print(g())
                valor = 1

            antes()
        "},
    );
}

/// The suggestion of a `NameError` in the code of a `lambda` looks at the
/// variables that the `lambda` captures, after its parameters.
#[test]
fn a_name_error_in_a_lambda_suggests_a_captured_variable() {
    same_as_cpython(
        "a_name_error_in_a_lambda_suggests_a_captured_variable",
        indoc! {"
            from typing import Callable

            def f() -> None:
                zeta = 1
                contador = 1
                g: Callable[[int], int] = lambda contadx: contadr + contador + zeta
                print(g(1))

            f()
            contadr = 5
        "},
    );
}

#[test]
fn a_def_inside_a_function_is_a_value_of_the_function() {
    same_as_cpython(
        "a_def_inside_a_function_is_a_value_of_the_function",
        indoc! {"
            from dataclasses import dataclass
            from typing import Callable

            contagem = 0

            def fatorial(n: int) -> int:
                def fat(k: int) -> int:
                    if k <= 1:
                        return 1
                    return k * fat(k - 1)
                return fat(n)

            def contador() -> Callable[[], int]:
                total = 0
                def proximo() -> int:
                    return total + 1
                total = 10
                return proximo

            def mutuos(n: int) -> bool:
                def par(k: int) -> bool:
                    if k == 0:
                        return True
                    return impar(k - 1)
                def impar(k: int) -> bool:
                    if k == 0:
                        return False
                    return par(k - 1)
                return par(n)

            def aplica(xs: list[int]) -> list[int]:
                fator = 3
                def vezes(x: int) -> int:
                    def interno() -> int:
                        return x * fator
                    return interno()
                ys: list[int] = []
                for x in xs:
                    ys.append(vezes(x))
                return ys

            def escolhe(b: bool) -> int:
                def conta() -> int:
                    global contagem
                    contagem += 1
                    return contagem
                conta()
                if b:
                    def h() -> int:
                        return 1
                else:
                    def h() -> int:
                        return 2
                return conta() + h()

            @dataclass
            class Pilha:
                itens: list[int]

                def empilha_todos(self, xs: list[int]) -> None:
                    def um(x: int) -> None:
                        self.itens.append(x)
                    for x in xs:
                        um(x)

            p = Pilha([])
            p.empilha_todos([1, 2, 3])
            print(fatorial(5), contador()(), mutuos(7), aplica([1, 2]))
            print(escolhe(True), escolhe(False), contagem, p.itens)
        "},
    );
}

#[test]
fn a_def_inside_a_function_has_a_frame_of_its_name() {
    same_as_cpython(
        "a_def_inside_a_function_has_a_frame_of_its_name",
        indoc! {"
            def quebra() -> None:
                def divide(n: int) -> int:
                    return 10 // n
                print(divide(0))

            quebra()
        "},
    );
}

/// A function that calls a function defined after it in the same function
/// runs once both have a value, and raises the `NameError` of a free
/// variable before.
#[test]
fn a_def_that_calls_a_later_def_raises_name_error_before_it() {
    same_as_cpython(
        "a_def_that_calls_a_later_def_raises_name_error_before_it",
        indoc! {"
            def cedo() -> None:
                def a() -> int:
                    return b()
                print(a())
                def b() -> int:
                    return 1

            cedo()
        "},
    );
}

/// A default of a `def` inside a function or of a `lambda` runs each time
/// the `def` or the `lambda` runs, and each value of the function keeps
/// its own, so a mutable default is shared by the calls of one value. An
/// error in a default has the line of the `def`.
#[test]
fn a_default_of_a_def_inside_a_function_runs_with_the_def() {
    let source = |line: &str| {
        formatdoc! {"
            from typing import Callable


            def efeito(n: int) -> int:
                print('efeito', n)
                return n


            def outer(n: int) -> None:
                def add(x: int, k: int = efeito(n * 2), acc: list[int] = []) -> list[int]:
                    acc.append(x + k)
                    return acc

                def conta(i: int, passo: int = 1) -> int:
                    if i <= 0:
                        return 0
                    return 1 + conta(i - passo)

                print(add(1), add(2, 0), add(3, k=1), add(x=4), add(acc=[], x=5))
                f: Callable[[int, int], int] = lambda a, b=efeito(10): a + b + n
                print(f(1, 2), conta(5), conta(6, 2))


            def boom() -> int:
                raise ValueError('x')


            def outer2() -> None:
                def g(x: int = boom()) -> int:
                    return x
                print(g())


            outer(1)
            outer(5)
            {line}
        "}
    };
    let name = "a_default_of_a_def_inside_a_function_runs_with_the_def";
    same_as_cpython(name, &source(""));
    same_as_cpython(name, &source("outer2()"));
}

/// A function with defaults goes where a function with fewer parameters
/// goes, and takes the defaults that it holds for the others. The value of
/// a function of the module with defaults is one value, which holds the
/// defaults of the `def`.
#[test]
fn a_function_value_with_defaults_takes_fewer_arguments() {
    same_as_cpython(
        "a_function_value_with_defaults_takes_fewer_arguments",
        indoc! {"
            from typing import Callable


            def f(x: int, k: int = 2, acc: list[int] = []) -> list[int]:
                acc.append(x * k)
                return acc


            def aplica(g: Callable[[int], list[int]], x: int) -> list[int]:
                return g(x)


            h = f
            print(h(1), h(2, 3), f is f, h is f, f(9))
            print(aplica(f, 4), aplica(lambda x, k=5: [x * k], 1))
            g: Callable[[int], int] = lambda x, k=2: x * k
            print(g(3), sorted([3, 1, 2], key=lambda x, k=-1: x * k))
            print(list(map(f, [7])))
        "},
    );
}

/// An adapter of a function is equal to the function, as the function
/// itself is in CPython, and so is another adapter of it.
#[test]
fn an_adapter_of_a_function_is_equal_to_the_function() {
    same_as_cpython(
        "an_adapter_of_a_function_is_equal_to_the_function",
        indoc! {"
            from typing import Callable


            def f(x: int, k: int = 2) -> int:
                return x * k


            def dobro(x: int) -> int:
                return 2 * x


            h: Callable[[int], int] = f
            g: Callable[[int], int] = h
            h2: Callable[[int], int] = f
            fs: list[Callable[[int], int]] = [f, dobro]
            print(h == f, f == h, h != f, g == f, h == dobro, h(3))
            print(fs == [h, dobro], f in fs, fs.index(f), fs.count(h))
            print(h == h2, h2 != h)
        "},
    );
}

#[test]
fn each_run_of_a_def_with_defaults_makes_a_new_function() {
    same_as_cpython(
        "each_run_of_a_def_with_defaults_makes_a_new_function",
        indoc! {"
            from typing import Callable


            fs: list[Callable[[], int]] = []
            for i in range(3):
                def f(x: int = i) -> int:
                    return x

                fs.append(f)
                print(f is f, f())
            print([g() for g in fs])
            print(fs[0] is fs[1], fs[0] == fs[1])
        "},
    );
}

#[test]
fn an_adapter_of_a_function_is_the_function() {
    same_as_cpython(
        "an_adapter_of_a_function_is_the_function",
        indoc! {"
            from typing import Callable


            def f(x: int, y: int = 1) -> int:
                return x + y


            def dobro(x: int) -> int:
                return 2 * x


            g: Callable[[int], int] = f
            h: Callable[[int], int] = g
            print(g is f, g is not f, h is g, h is f, g is dobro)
            a: object = g
            b: object = f
            print(a is b, a is not b, [g][0] is f)
            fs: list[Callable[[], int]] = []
            for i in range(2):
                def k(x: int = i) -> int:
                    return x

                fs.append(k)
            print(fs[1] is k, fs[0] is k)
        "},
    );
}

#[test]
fn a_function_with_defaults_in_a_list_of_functions_takes_fewer_arguments() {
    same_as_cpython(
        "a_function_with_defaults_in_a_list_of_functions_takes_fewer_arguments",
        indoc! {"
            from typing import Callable


            def soma(a: int, b: int = 2) -> int:
                return a + b


            def dobro(a: int) -> int:
                return 2 * a


            def nada(a: object) -> int:
                return 0


            fs: list[Callable[[int], int]] = [soma, dobro, lambda x: x * 10]
            fs.append(soma)
            fs.append(nada)
            print([f(1) for f in fs])
            print([q(3) for q in [soma, dobro]])
            g: Callable[[int], int] = soma
            gs = [g]
            print(gs[0](1), gs[0](1, 5))
            d: dict[str, Callable[[int], int]] = {'s': soma}
            print(list(d.values())[0](4))
        "},
    );
}

#[test]
fn a_default_before_a_parameter_without_one_in_a_def_inside_a_function_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            def f() -> int:
                def g(n: int = 1, *, k: int) -> int:
                    return n + k
                return g(k=2)
        "}),
        "a default of a def inside a function before a parameter without one"
    );
}

/// A method read on an object of a class of the program is a function
/// that calls the method of the exact class of the object with the object
/// as `self`.
#[test]
fn a_method_of_an_object_is_a_value() {
    same_as_cpython(
        "a_method_of_an_object_is_a_value",
        indoc! {"
            from dataclasses import dataclass
            from enum import Enum
            from typing import Callable, NamedTuple


            class Conta:
                def __init__(self, n: int) -> None:
                    self.n = n

                def soma(self, k: int) -> int:
                    return self.n + k

                def diga(self) -> None:
                    print('conta', self.n)


            class Dobro(Conta):
                def soma(self, k: int) -> int:
                    return 2 * self.n + k


            class Guarda:
                def __init__(self, f: Callable[[int], int]) -> None:
                    self.f = f

                def usa(self) -> int:
                    return self.f(1)

                def liga(self) -> Callable[[], int]:
                    return self.usa


            @dataclass
            class P:
                x: int

                def mais(self, k: int) -> int:
                    return self.x + k


            class Q(NamedTuple):
                a: int

                def vezes(self, k: int) -> int:
                    return self.a * k


            class Cor(Enum):
                RED = 1

                def nome(self) -> str:
                    return self.name.lower()


            def aplica(f: Callable[[int], int], v: int) -> int:
                return f(v)


            def cria(n: int) -> Conta:
                print('cria', n)
                return Conta(n)


            c = Conta(1)
            f = c.soma
            print(f(2), aplica(c.soma, 3), aplica(Dobro(5).soma, 1))
            c.n = 10
            print(f(2))
            g = cria(7).soma
            print(g(1), g(2))
            fs: list[Callable[[int], int]] = [c.soma, Dobro(1).soma]
            print([h(1) for h in fs])
            print(Guarda(c.soma).usa(), Guarda(Dobro(2).soma).liga()())
            d = c.diga
            d()
            x: Conta = Dobro(4)
            print(aplica(x.soma, 0))
            o: Conta | None = Conta(3) if len(fs) > 1 else None
            if o:
                print(aplica(o.soma, 1))
            print(aplica(P(1).mais, 2), aplica(Q(3).vezes, 2))
            n = Cor.RED.nome
            print(n())
            w: Callable[[int], object] = c.soma
            print(w(5))


            def de(u: Conta | P) -> Callable[[int], int]:
                return u.soma if isinstance(u, Conta) else u.mais


            def ambos(u: Conta | Dobro, v: Conta | Dobro) -> None:
                print(u.soma(1), aplica(u.soma, 1), u.soma == v.soma)


            print(de(c)(1), de(P(2))(1))
            ambos(Dobro(1), Conta(1))
            dd = Dobro(1)
            ambos(dd, dd)
        "},
    );
}

/// Two bound methods are equal when they have the same object and the
/// same name, and each read makes a new one.
#[test]
fn a_bound_method_is_equal_to_a_method_of_the_same_object() {
    same_as_cpython(
        "a_bound_method_is_equal_to_a_method_of_the_same_object",
        indoc! {"
            from dataclasses import dataclass
            from typing import Callable


            class A:
                def f(self, k: int) -> int:
                    return k

                def g(self, k: int) -> int:
                    return -k


            class B(A):
                def f(self, k: int) -> int:
                    return 2 * k


            def dobro(k: int) -> int:
                return 2 * k


            @dataclass
            class H:
                f: Callable[[int], int]


            a = A()
            b = B()
            m = a.f
            print(m == a.f, m is a.f, m != a.f, m == b.f, m == a.g, m == dobro)
            print(dobro == m, a.f == A().f)
            y: A = b
            print(y.f == b.f, y.f(1), b.f(1))
            gs: list[Callable[[int], int]] = [a.g, a.f]
            hs: list[Callable[[int], int]] = [a.f, b.g]
            ks: list[Callable[[int], int]] = [a.f, b.g]
            print(m in gs, b.f in gs, hs == ks, hs.index(a.f), hs.count(b.g))
            print(H(a.f) == H(a.f), H(a.f) == H(b.f))
            print(type(m), type(dobro), type(m) == type(a.g), type(m) is type(dobro))
            fs: list[Callable[[int], int]] = [dobro, m]
            print([type(f) for f in fs])
            print(bool(m), 'sim' if m else 'não')
        "},
    );
}

/// A function or a bound method held as an `object` keeps its class.
#[test]
fn the_class_of_a_function_held_as_an_object_is_its_type() {
    same_as_cpython(
        "the_class_of_a_function_held_as_an_object_is_its_type",
        indoc! {"
            class A:
                def f(self) -> int:
                    return 1


            def g(x: int) -> int:
                return x


            xs: list[object] = [A().f, g, 1, 'a', None, A(), [1], (1, 2)]
            for x in xs:
                print(type(x), type(x).__name__)
        "},
    );
}

/// A function of another type holds the function that it calls.
#[test]
fn the_class_of_a_function_held_as_another_type_is_its_type() {
    same_as_cpython(
        "the_class_of_a_function_held_as_another_type_is_its_type",
        indoc! {"
            from typing import Callable


            class A:
                def f(self, n: int) -> int:
                    return n


            def g(n: int) -> int:
                return n


            def mostra(f: Callable[[bool], object]) -> None:
                o: object = f
                print(type(f), type(f).__name__, type(o), type(o).__name__)


            mostra(A().f)
            mostra(g)
        "},
    );
}

#[test]
fn an_exception_in_a_bound_method_has_the_frame_of_the_method() {
    same_as_cpython(
        "an_exception_in_a_bound_method_has_the_frame_of_the_method",
        indoc! {"
            from typing import Callable


            class A:
                def divide(self, n: int) -> int:
                    return 10 // n


            def aplica(f: Callable[[int], int], v: int) -> int:
                return f(v)


            print(aplica(A().divide, 2))
            print(aplica(A().divide, 0))
        "},
    );
}

#[test]
fn a_method_of_an_object_of_the_library_is_a_value() {
    same_as_cpython(
        "a_method_of_an_object_of_the_library_is_a_value",
        indoc! {"
            from typing import Callable


            def cada(f: Callable[[int], None], n: int) -> None:
                for i in range(n):
                    f(i)


            def escolhe(n: int) -> Callable[[object], bool]:
                if n:
                    return frozenset([1]).__contains__
                return {'b': 1}.__contains__


            class C:
                def __init__(self) -> None:
                    self.itens: list[str] = []
                    self.poe: Callable[[str], None] = self.itens.append


            xs: list[int] = []
            cada(xs.append, 3)
            s: set[int] = set()
            cada(s.add, 2)
            s.add(True)
            print(xs, s)
            poe: Callable[[int], None] = xs.append
            poe(True)
            conta = xs.count
            print(xs, conta(1), conta(1) + 1, conta(True), conta(7))
            print(escolhe(1)(1), escolhe(1)('x'), escolhe(0)('b'), escolhe(0)(1))
            print(list(filter(escolhe(1), [0, 1, 2])))
            c = C()
            c.poe('x')
            print(c.itens, c.poe == c.itens.append, c.poe == c.itens.remove)
            print(xs.append == xs.append, xs.append is xs.append, poe is poe)
            o: object = poe
            print(o == xs.append)
            tira = xs.remove
            tira(2)
            print(xs)
            tira(9)
        "},
    );
}

#[test]
fn the_contains_of_a_frozenset_hashes_its_argument() {
    same_as_cpython(
        "the_contains_of_a_frozenset_hashes_its_argument",
        indoc! {"
            f = frozenset([1]).__contains__
            print(f([1]))
        "},
    );
}

#[test]
fn a_method_of_a_pattern_is_a_value() {
    same_as_cpython(
        "a_method_of_a_pattern_is_a_value",
        indoc! {"
            import re
            from typing import Callable

            p = re.compile('a+')
            s = p.search


            def em(n: int) -> None:
                print(s('baa', n), p.match('baa', n))


            em(1)
            em(True)
            print(s('baa'), s('baa', 2), s('baa', 2, 2), s('baa', 0, 2))
            f: Callable[[str, int], re.Match[str] | None] = p.search
            print(f('baa', True), f('baa', 2), list(map(p.match, ['ab', 'b'])))
            print(p.search == s, p.search == p.match, re.compile('b+').search == s)
        "},
    );
}

#[test]
fn an_attribute_without_an_annotation_holds_a_method() {
    same_as_cpython(
        "an_attribute_without_an_annotation_holds_a_method",
        indoc! {"
            import re
            from typing import Callable


            class D:
                def __init__(self, n: int) -> None:
                    self.n = n

                def soma(self, a: int) -> int:
                    return self.n + a


            class C:
                def __init__(self, d: D) -> None:
                    self.itens: list[str] = []
                    self.poe = self.itens.append
                    self.busca = re.compile('a+').search
                    self.soma = d.soma


            d = D(10)
            c = C(d)
            c.poe('x')
            c.poe('y')
            print(c.itens, c.soma(5), c.soma(True))
            print(c.busca('baa'), c.busca('baa', 2), c.busca('b'))
            print(c.poe == c.itens.append, c.soma == d.soma, c.soma == D(10).soma)
            f: Callable[[int], int] = c.soma
            c.soma = D(20).soma
            print(f(1), c.soma(1))
        "},
    );
}

/// CPython has two classes for such a method, and `type` would have to tell
/// them apart.
#[test]
fn the_type_of_a_method_of_the_library_stops_the_program() {
    for (name, value) in [
        ("the_type_of_a_method_of_the_library", "f = [1].append"),
        (
            "the_type_of_a_method_of_the_library_held_as_another_type",
            "f: Callable[[bool], object] = [1].append",
        ),
    ] {
        for (held, read) in [("f", "f"), ("object", "x")] {
            let output = run(
                &format!("{name}_{held}"),
                &format!(
                    "from typing import Callable\n{value}\nx: object = f\nprint(f == x)\nprint(type({read}))\n"
                ),
            );
            assert_eq!(output.stdout, b"True\n", "{value}, {read}");
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(
                stderr.contains("line 5, in <module>")
                    && stderr.ends_with("spython: the wasmgc backend does not support the type of a method of a builtin type\n"),
                "{value}, {read}: {stderr}"
            );
        }
    }
}

/// A value of a function has no names of parameters, so a method with a
/// parameter that only takes a place is a value as any other.
#[test]
fn a_method_with_a_positional_only_parameter_is_a_value() {
    same_as_cpython(
        "a_method_with_a_positional_only_parameter_is_a_value",
        indoc! {"
            class A:
                def f(self, x: int, y: str, /, z: int) -> str:
                    return y * (x + z)


            a = A()
            g = a.f
            print(g(1, 'a', 2), g == a.f)
        "},
    );
}

#[test]
fn a_method_of_these_forms_as_a_value_is_unsupported() {
    for (body, what, at) in [
        ("print(a.d)", "a method of this kind as a value", "a.d"),
        ("print(a.k)", "a method of this kind as a value", "a.k"),
        (
            "print(a.__len__)",
            "a method of this kind as a value",
            "a.__len__",
        ),
        (
            "print(a.__init__)",
            "a method of this kind as a value",
            "a.__init__",
        ),
        ("print(a.s)", "a method of this kind as a value", "a.s"),
        ("print(a.c)", "a method of this kind as a value", "a.c"),
        ("print(A.s)", "a method of this kind as a value", "A.s"),
        ("print(A.c)", "a method of this kind as a value", "A.c"),
        (
            "print(a.__eq__)",
            "a method of this kind as a value",
            "a.__eq__",
        ),
        ("print(I.X.f)", "a method of this kind as a value", "I.X.f"),
        ("print(S.X.f)", "a method of this kind as a value", "S.X.f"),
        (
            "print(p.f)",
            "an operation on a Protocol that an IntEnum or a StrEnum satisfies",
            "p.f",
        ),
        (
            "print(q.keys)",
            "a method of a value of a Protocol as a value",
            "q.keys",
        ),
        (
            "print(xs.pop)",
            "a method of this type as a value: list[int]",
            "xs.pop",
        ),
        (
            "print('a'.lower)",
            r#"a method of this type as a value: Literal["a"]"#,
            "'a'.lower",
        ),
        ("print(a.f)", "print of a function", "a.f"),
        (
            "print(hash(a.f))",
            "hash of this type: bound method A.f() -> int",
            "a.f",
        ),
        ("print(f'{a.f}')", "str of a function", "a.f"),
    ] {
        let source = formatdoc! {"
            from enum import IntEnum, StrEnum
            from typing import Mapping, Protocol


            class A:
                def __init__(self) -> None:
                    self.n = 1

                def f(self) -> int:
                    return 1

                def d(self, x: int = 1) -> int:
                    return x

                def k(self, *, x: int) -> int:
                    return x

                def __len__(self) -> int:
                    return 1

                def __eq__(self, other: object) -> bool:
                    if not isinstance(other, A):
                        return NotImplemented
                    return True

                @staticmethod
                def s() -> int:
                    return 1

                @classmethod
                def c(cls) -> int:
                    return 1


            class P(Protocol):
                def f(self) -> int: ...


            class I(IntEnum):
                X = 1

                def f(self) -> int:
                    return 1


            class S(StrEnum):
                X = 'x'

                def f(self) -> int:
                    return 1


            a = A()
            xs = [1]


            def g(p: P, q: Mapping[str, int]) -> None:
                {body}
        "};
        assert_eq!(unsupported_at(&source), (what.to_owned(), at), "{body}");
    }
}

/// A builtin as the function of `map` or of `filter`, or as the `key` of
/// `sorted`, `min`, `max` or `sort`, runs as the builtin on each item.
#[test]
fn a_builtin_is_the_function_of_map_filter_and_key() {
    same_as_cpython(
        "a_builtin_is_the_function_of_map_filter_and_key",
        indoc! {"
            from dataclasses import dataclass


            @dataclass
            class P:
                x: int


            ns = [3, -1, 0, 2]
            fs = [1.5, -2.0, 0.0]
            ss = ['10', '-2', '7']
            ws: list[str] = ['banana', 'kiwi', 'uva', '']
            vs: list[int | str] = [1, 'a', 0, '']
            print(list(map(str, ns)), list(map(repr, ss)), list(map(bool, ns)))
            print(list(map(str, [P(1)])), list(map(repr, vs)), list(map(bool, vs)))
            ls: list[list[int]] = [[1], [], [2, 3]]
            ts: list[tuple[int, ...]] = [(1, 2), ()]
            ds: list[dict[int, int]] = [{1: 2}, {}]
            es: list[set[int]] = [{1}, set()]
            print(list(map(len, ws)), list(map(len, ls)), list(map(len, ts)))
            print(list(map(len, ds)), list(map(len, es)))
            print(list(map(abs, ns)), list(map(abs, fs)))
            print(list(map(int, ss)), list(map(int, ns)), list(map(int, fs)))
            print(list(map(float, ss)), list(map(float, ns)), list(map(float, fs)))
            print(list(map(ord, 'abc')), ''.join(map(chr, [104, 105])))
            print(list(filter(bool, ns)), list(filter(len, ws)), list(filter(str, ws)))
            print(sorted(ws, key=len), sorted(ns, key=abs, reverse=True))
            print(min(ws, key=len), max(ns, key=abs), min('ab', 'c', key=len))
            print(max(fs, key=abs), min(ss, key=int))
            x = 1
            y = 2.5
            print(max(1, -2.5, key=abs), max(x, y, key=int), max(x, y, key=float))
            nfs: list[int | float] = [3, -4.5, 1]
            print(list(map(abs, nfs)), sorted(nfs, key=abs), min(nfs, key=float))
            print(sorted((w + w for w in ws), key=len), sorted((n for n in ns), key=abs))
            ws.sort(key=len)
            print(ws)
            print(sorted(ss, key=str), sorted(vs, key=repr))
            print(','.join(map(str, range(3))), set(map(abs, ns)))
        "},
    );
}

/// The function of the prelude that stands for a builtin has no frame of
/// its own, as the builtin of CPython has none.
#[test]
fn an_exception_in_a_builtin_as_a_value_has_the_frame_of_the_caller() {
    for (i, line) in [
        "print(list(map(int, ['1', 'x'])))",
        "print(list(map(ord, ['a', 'ab'])))",
        "print(sorted(['1', 'x'], key=int))",
        "print(list(map(chr, [-1])))",
    ]
    .into_iter()
    .enumerate()
    {
        same_as_cpython(
            &format!("an_exception_in_a_builtin_as_a_value_has_the_frame_of_the_caller_{i}"),
            &formatdoc! {"
                def f() -> None:
                    {line}


                f()
            "},
        );
    }
}

#[test]
fn a_builtin_as_a_value_in_these_places_is_unsupported() {
    for (body, at) in [
        ("print(list(map(int, ss, [10, 2])))", "int"),
        ("print(list(map(hash, ss)))", "hash"),
        ("print(list(map(int, bs)))", "int"),
        ("print(sorted(ss, key=hash))", "hash"),
    ] {
        let source = formatdoc! {"
            ss = ['1', '2']
            bs = [True]
            {body}
        "};
        assert_eq!(
            unsupported_at(&source),
            ("this builtin as a value".to_owned(), at),
            "{body}"
        );
    }
}

/// A method of `str` read on the class is the function of `map` or of
/// `filter`, or a `key`, that calls the method on each item.
#[test]
fn a_method_of_str_is_the_function_of_map() {
    same_as_cpython(
        "a_method_of_str_is_the_function_of_map",
        indoc! {"
            KEYWORDS = ('SELECT', 'From', 'where')
            ws = ['Ana', 'bia', '42', ' x ']
            print(list(map(str.lower, KEYWORDS)), set(map(str.upper, ws)))
            print(list(filter(str.isdigit, ws)), sorted(ws, key=str.lower))
            print(max(ws, key=str.upper), list(map(str.title, ws)))
            print(','.join(map(str.casefold, ws)))
        "},
    );
}

#[test]
fn a_method_of_str_as_a_value_in_these_forms_is_unsupported() {
    for (body, what, at) in [
        (
            "f = str.lower",
            "a method of this type as a value: <class 'str'>",
            "str.lower",
        ),
        (
            "print(list(map(str.strip, ws)))",
            "this method of str as a value",
            "str.strip",
        ),
        (
            "print(list(map(str.split, ws)))",
            "this method of str as a value",
            "str.split",
        ),
        (
            "print(list(map(str.join, ws, [ws, ws])))",
            "this method of str as a value",
            "str.join",
        ),
        (
            "print(list(map(str.startswith, ws, ws)))",
            "this method of str as a value",
            "str.startswith",
        ),
        (
            "print(list(map(int.bit_length, ns)))",
            "this method of int as a value",
            "int.bit_length",
        ),
        (
            "g = 'a'.upper",
            r#"a method of this type as a value: Literal["a"]"#,
            "'a'.upper",
        ),
    ] {
        let source = formatdoc! {"
            ws = ['a', 'b']
            ns = [1, 2]
            {body}
        "};
        assert_eq!(unsupported_at(&source), (what.to_owned(), at), "{body}");
    }
}

#[test]
fn a_captured_variable_that_changes_after_the_test_of_its_type_stops() {
    same_as_cpython(
        "a_captured_variable_changes_after_the_test",
        indoc! {"
            class P:
                def __init__(self, x: int) -> None:
                    self.x = x


            def f(vs: list[int | None], ps: list[P | None]) -> None:
                fs = [lambda: 0]
                for v in vs:
                    if v is not None:
                        fs.append(lambda: v + 1)
                for p in ps:
                    if p is not None:
                        fs.append(lambda: p.x)
                print([f() for f in fs])


            f([1, 2], [P(1), P(2)])
            f([1, 2], [P(1), None])
        "},
    );
    let output = run(
        "a_captured_variable_of_another_type_stops",
        indoc! {"
            def f(vs: list[int | None]) -> None:
                fs = [lambda: 0]
                for v in vs:
                    if v is not None:
                        fs.append(lambda: v + 1)
                print([f() for f in fs])


            try:
                f([1, None])
            except TypeError:
                print('caught')
        "},
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "");
    let stderr = String::from_utf8_lossy(&output.stderr);
    let end = "spython: the variable changed after the test that narrowed its type\n";
    assert!(stderr.ends_with(end), "{stderr}");
}

#[test]
fn a_default_of_a_lambda_reads_the_variables_around_it() {
    same_as_cpython(
        "a_default_of_a_lambda_reads_the_variables_around_it",
        indoc! {"
            from typing import Callable

            x = 1
            kept: list[Callable[[], int]] = []


            def show(n: int) -> int:
                print(n)
                return n


            def keep(f: Callable[[], int]) -> int:
                kept.append(f)
                return 1


            def f(x: int) -> Callable[[], int]:
                g: Callable[[], Callable[[int], int]] = lambda: lambda a=show(x): a
                h: Callable[[int], int] = lambda a=keep(lambda: x): a
                x = 4
                print(h(2), kept[0]())
                return lambda: g()(5)


            print(f(3)())
            fs: list[Callable[[], Callable[[int], int]]] = [lambda: lambda a=show(x): a for x in [7, 8]]
            print(fs[0]()(5))
        "},
    );
}

/// A recursive function reads its own name each time, and a `del` may have
/// taken the value.
#[test]
fn a_call_of_itself_after_a_del_of_its_name_raises() {
    succeeds_as_cpython(
        "a_call_of_itself_after_a_del_of_its_name_raises",
        indoc! {"
            def first() -> None:
                def f(n: int) -> int:
                    return 0 if n == 0 else f(n - 1)

                g = f
                del f
                try:
                    print(g(0))
                    print(g(3))
                except NameError as e:
                    print(e)


            def some(c: bool) -> None:
                def f(n: int) -> int:
                    return 7 if n == 0 else f(n - 1)

                g = f
                if c:
                    del f
                try:
                    print(g(3))
                except NameError as e:
                    print(e)


            def mutual() -> None:
                def a(n: int) -> int:
                    return 0 if n == 0 else b(n - 1)

                def b(n: int) -> int:
                    return 1 if n == 0 else a(n - 1)

                print(a(3))
                k = a
                del b
                try:
                    print(k(3))
                except NameError as e:
                    print(e)


            def loop() -> None:
                for i in range(2):

                    def f(n: int) -> int:
                        return i if n == 0 else f(n - 1)

                    g = f
                    del f
                    try:
                        print(g(0))
                        print(g(1))
                    except NameError as e:
                        print(e)


            first()
            some(False)
            some(True)
            mutual()
            loop()
        "},
    );
}

/// The variable holds the values of both types.
#[test]
fn a_def_may_have_the_name_of_another_variable() {
    succeeds_as_cpython(
        "a_def_may_have_the_name_of_another_variable",
        indoc! {"
            from typing import Iterator


            def parameter(a: int) -> int:
                k = a

                def a() -> int:
                    return 4 + k

                return a()


            def none(c: bool) -> None:
                g = None
                if c:

                    def g() -> int:
                        return 4

                if g is not None:
                    print(g())
                else:
                    print('none')


            def star(*args: int) -> int:
                n = len(args)

                def args() -> int:
                    return 4 + n

                return args()


            def keywords(**f: int) -> int:
                print(f)

                def f() -> int:
                    return 9

                return f()


            def two(c: bool) -> None:
                if c:

                    def g(x: int) -> int:
                        return x

                    print(g(1))
                else:

                    def g(x: str) -> str:
                        return x + '!'

                    print(g('a'))


            def generator(f: int) -> Iterator[int]:
                yield f

                def f() -> int:
                    return 9

                yield f()


            def loop(xs: list[int]) -> None:
                for f in xs:

                    def f(a: int, b: int = 2) -> int:
                        return a + b

                    print(f(1), f(b=1, a=1))


            def captured(x: int) -> None:
                def show() -> None:
                    print('int' if isinstance(x, int) else 'function')

                show()

                def x() -> int:
                    return 3

                show()
                print(x())


            print(parameter(1))
            none(True)
            none(False)
            print(star(1, 2))
            print(keywords(a=1))
            two(True)
            two(False)
            print(list(generator(1)))
            loop([1, 2])
            captured(1)
        "},
    );
}
