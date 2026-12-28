//! The special methods of a class of the program, which the operators and
//! the builtins call.

use indoc::{formatdoc, indoc};

use super::{path, run, same_as_cpython, stops_with_limit, unsupported, unsupported_at};

/// `==` calls the `__eq__` of the left object, and `!=` its `__ne__`,
/// which by default is the `not` of `__eq__`. A value without `__eq__` on
/// the left gives the call to the `__eq__` of the right object.
#[test]
fn eq_and_ne_call_the_special_methods() {
    same_as_cpython(
        "eq_and_ne_call_the_special_methods",
        indoc! {"
            from dataclasses import dataclass

            class Ponto:
                x: int
                y: int

                def __init__(self, x: int, y: int) -> None:
                    self.x = x
                    self.y = y

                def __eq__(self, other: object) -> bool:
                    print('eq', self.x)
                    if not isinstance(other, Ponto):
                        return False
                    return self.x == other.x and self.y == other.y

            class Sempre:
                def __ne__(self, other: object) -> bool:
                    print('ne')
                    return False

            class Nada:
                pass

            @dataclass
            class Caixa:
                p: Ponto
                n: int

            def valor(n: int) -> object:
                if n > 0:
                    return Ponto(n, n)
                return n

            a = Ponto(1, 2)
            b = Ponto(1, 2)
            c = Ponto(2, 2)
            print(a == b, a != b, a == c, a != c, a == 1, a != 'x')
            n: Ponto | None = None
            print(1 == a, n == a, a == n, Nada() == a, a != Nada())
            s = Sempre()
            print(s != s, s == s, s != Nada(), s == Nada())
            print(Caixa(a, 1) == Caixa(b, 1), Caixa(a, 1) == Caixa(c, 1))
            print(Caixa(a, 1) != Caixa(b, 2))
            print(valor(1) == valor(1), valor(0) == valor(0), valor(1) == a, valor(0) != a)
            n = Ponto(1, 2)
            print(n == a, a != n)
        "},
    );
}

/// The method of the class of the left object runs, which a subclass may
/// override.
#[test]
fn eq_dispatches_on_the_class_of_the_left_object() {
    same_as_cpython(
        "eq_dispatches_on_the_class_of_the_left_object",
        indoc! {"
            class Forma:
                lado: int

                def __init__(self, lado: int) -> None:
                    self.lado = lado

                def __eq__(self, other: object) -> bool:
                    print('forma')
                    return isinstance(other, str) and str(self.lado) == other

            class Quadrado(Forma):
                def __eq__(self, other: object) -> bool:
                    print('quadrado')
                    return isinstance(other, Forma) and self.lado == other.lado

            def igual(a: Forma, b: str) -> bool:
                return a == b

            print(igual(Forma(1), '1'), igual(Quadrado(1), '1'), Forma(1) != '2')
            print(Quadrado(1) == Forma(1), Quadrado(2) != Forma(1))
        "},
    );
}

/// The traceback has the frame of `__eq__` after the frame of the line of
/// the comparison.
#[test]
fn an_exception_in_eq_has_the_frame_of_the_method() {
    same_as_cpython(
        "an_exception_in_eq_has_the_frame_of_the_method",
        indoc! {"
            class Ponto:
                x: int

                def __init__(self, x: int) -> None:
                    self.x = x

                def __eq__(self, other: object) -> bool:
                    return 1 // self.x == 0

            def valor(n: int) -> object:
                if n > 0:
                    return Ponto(n)
                return n

            print(Ponto(1) == Ponto(2))
            print(1 == valor(1))
            print(Ponto(0) != 3)
        "},
    );
}

/// `in`, `count`, `index`, `remove` and `==` of lists take an item that is
/// the object itself as equal, without a call of `__eq__`.
#[test]
fn a_list_tests_the_identity_before_eq() {
    same_as_cpython(
        "a_list_tests_the_identity_before_eq",
        indoc! {"
            class P:
                x: int

                def __init__(self, x: int) -> None:
                    self.x = x

                def __eq__(self, other: object) -> bool:
                    print('eq', self.x)
                    return False

            a = P(1)
            b = P(2)
            print(a in [a], [a].count(a), [b, a].index(a), [a] == [a], [a] != [a])
            xs = [b, a]
            xs.remove(a)
            print(len(xs), a in [b], [a].count(b))
            ys: list[P | int] = [a, 1]
            print(a in ys, 1 in ys, ys.count(a), ys == ys)
            zs = [[a]]
            print([a] in zs, zs == [[a]])
            xs.remove(a)
        "},
    );
}

/// `<` calls the `__lt__` of the left object, or else the `__gt__` of the
/// right object, and a chain compares each pair once, up to the first
/// pair that is false.
#[test]
fn the_order_operators_call_the_special_methods() {
    same_as_cpython(
        "the_order_operators_call_the_special_methods",
        indoc! {"
            class Nota:
                valor: int

                def __init__(self, valor: int) -> None:
                    self.valor = valor

                def __lt__(self, other: 'Nota') -> bool:
                    print('lt', self.valor, other.valor)
                    return self.valor < other.valor

                def __le__(self, other: 'Nota') -> bool:
                    print('le', self.valor, other.valor)
                    return self.valor <= other.valor

                def __eq__(self, other: object) -> bool:
                    print('eq', self.valor)
                    return isinstance(other, Nota) and self.valor == other.valor

            class Peso:
                kg: int

                def __init__(self, kg: int) -> None:
                    self.kg = kg

                def __gt__(self, other: int) -> bool:
                    print('gt', self.kg)
                    return self.kg > other

            class Texto:
                def __gt__(self, other: str) -> bool:
                    print('gt', other)
                    return other < 'm'

            def nota(n: int) -> Nota:
                print('nota', n)
                return Nota(n)

            a = Nota(1)
            b = Nota(2)
            print(a < b, b < a, a <= b, a > b, a >= b)
            print(nota(1) < nota(2) < nota(3), nota(3) < nota(2) < nota(1))
            print(nota(1) <= nota(1) == nota(1), nota(1) < nota(2) != nota(3))
            print(Peso(3) > 2, 2 < Peso(3), 5 < Peso(3))
            p = Nota(5)
            print(a < p == p, b <= p < a)
            print('a' < 'b' < Texto(), 'b' < 'a' < Texto(), 'a' < 'z' < Texto())
        "},
    );
}

/// The traceback has the frame of the method after the frame of the line
/// of the comparison, in a chain too.
#[test]
fn an_exception_in_lt_has_the_frame_of_the_method() {
    same_as_cpython(
        "an_exception_in_lt_has_the_frame_of_the_method",
        indoc! {"
            class Nota:
                valor: int

                def __init__(self, valor: int) -> None:
                    self.valor = valor

                def __lt__(self, other: 'Nota') -> bool:
                    return 1 // self.valor < other.valor

            print(Nota(1) < Nota(2) < Nota(0) < Nota(3))
        "},
    );
}

/// The prelude orders the items of a list of a union with `richcompare`,
/// which may call `__lt__` of a class of the program.
#[test]
fn an_order_of_items_of_a_union_finds_the_method_of_the_class() {
    same_as_cpython(
        "an_order_of_items_of_a_union_finds_the_method_of_the_class",
        indoc! {"
            class P:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __lt__(self, other: 'P') -> bool:
                    return self.n < other.n

            xs: list[int | str] = [1, 'a']
            ys: list[int | str] = [1, 'b']
            print(xs < ys, sorted([P(2), P(1)])[0].n)
            ps: list[P | int] = [P(1), 2]
            print(sorted(ps))
        "},
    );
}

/// CPython calls `__lt__` of a class of the program with an operand of
/// any type, which the method does not take, so the program stops.
#[test]
fn a_method_of_an_order_with_an_operand_of_another_type_stops_the_program() {
    let name = "a_method_of_an_order_with_an_operand_of_another_type_stops_the_program";
    let output = run(
        name,
        indoc! {"
            class P:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __lt__(self, other: 'P') -> bool:
                    return self.n < other.n

            ps: list[P | int] = [2, P(1)]
            print(sorted(ps))
        "},
    );
    stops_with_limit(
        &output,
        "",
        &format!(
            "Traceback (most recent call last):\n  \
             File \"{file}\", line 11, in <module>\n    \
             print(sorted(ps))\n          \
             ~~~~~~^^^^\n",
            file = path(name, "py").display()
        ),
        "the method takes an operand of another type",
    );
}

/// CPython calls the reflected method of the right object first when its
/// class is a proper subclass of the class of the left object, even when
/// the subclass takes the method from its base.
#[test]
fn a_comparison_calls_the_method_of_a_subclass_on_the_right_first() {
    same_as_cpython(
        "a_comparison_calls_the_method_of_a_subclass_on_the_right_first",
        indoc! {"
            class B:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __eq__(self, other: object) -> bool:
                    print('B.eq', self.n)
                    return isinstance(other, B) and self.n == other.n

                def __lt__(self, other: 'B') -> bool:
                    print('B.lt', self.n)
                    return self.n < other.n

                def __gt__(self, other: 'B') -> bool:
                    print('B.gt', self.n)
                    return self.n > other.n


            class D(B):
                def __gt__(self, other: 'B') -> bool:
                    print('D.gt', self.n)
                    return self.n > other.n


            class E(D):
                pass


            def compara(x: B, y: B) -> None:
                print(x == y, x != y, x < y, x > y)


            b = B(1)
            d = D(2)
            e = E(3)
            print(b == d, b < d, d == b, d < b, b != d)
            print(d == e, d < e, e < d, b < e)
            compara(b, d)
            compara(d, b)
            compara(d, e)
            compara(e, e)
            compara(b, b)
        "},
    );
}

/// The choice of the method of a comparison covers every pair of classes
/// of a tree with two branches, each with a reflected method of its own.
#[test]
fn a_comparison_finds_the_reflected_method_for_each_pair_of_classes() {
    same_as_cpython(
        "a_comparison_finds_the_reflected_method_for_each_pair_of_classes",
        indoc! {"
            class B:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __lt__(self, other: 'B') -> bool:
                    print('B.lt', self.n, other.n)
                    return self.n < other.n

                def __gt__(self, other: 'B') -> bool:
                    print('B.gt', self.n, other.n)
                    return self.n > other.n


            class D(B):
                def __gt__(self, other: 'B') -> bool:
                    print('D.gt', self.n, other.n)
                    return self.n > other.n


            class E(D):
                pass


            class F(B):
                pass


            class G(F):
                def __gt__(self, other: 'B') -> bool:
                    print('G.gt', self.n, other.n)
                    return self.n > other.n


            xs: list[B] = [B(1), D(2), E(3), F(4), G(5)]
            for x in xs:
                for y in xs:
                    print(x < y)
        "},
    );
}

/// An arithmetic operator calls the method of the left object, or else
/// the reflected method of the right object, which comes first for a
/// subclass with a reflected method of its own.
#[test]
fn the_arithmetic_operators_call_the_special_methods() {
    same_as_cpython(
        "the_arithmetic_operators_call_the_special_methods",
        indoc! {"
            class V:
                x: int

                def __init__(self, x: int) -> None:
                    self.x = x

                def __add__(self, other: 'V') -> 'V':
                    print('add', self.x, other.x)
                    return V(self.x + other.x)

                def __sub__(self, other: 'V') -> 'V':
                    return V(self.x - other.x)

                def __mul__(self, k: int) -> 'V':
                    return V(self.x * k)

                def __rmul__(self, k: int) -> 'V':
                    print('rmul', self.x)
                    return V(self.x * k)

                def __truediv__(self, k: int) -> float:
                    return self.x / k

                def __floordiv__(self, k: int) -> int:
                    return self.x // k

                def __mod__(self, k: int) -> int:
                    return self.x % k

                def __pow__(self, k: int) -> int:
                    return self.x * k * 10

                def __neg__(self) -> 'V':
                    return V(-self.x)

                def __radd__(self, other: object) -> 'V':
                    print('radd', self.x)
                    if isinstance(other, V):
                        return V(self.x + other.x)
                    return V(self.x)

                def __repr__(self) -> str:
                    return 'V(' + str(self.x) + ')'


            class W(V):
                def __radd__(self, other: object) -> 'V':
                    print('W.radd', self.x)
                    return V(-self.x)


            class U(V):
                pass


            a = V(1)
            b = V(2)
            print(a + b, b - a, a * 3, 3 * a, a / 2, b // 2, b % 2, b ** 3, -a)
            print(1 + a, 1 + W(5), a + W(5), a + U(7))
            print(a + b + V(10), -(a + b))
        "},
    );
}

/// An arithmetic operator on two objects whose classes come when the
/// program runs picks each method by the classes of the two objects.
#[test]
fn an_arithmetic_operator_picks_the_methods_by_the_classes_of_the_objects() {
    same_as_cpython(
        "an_arithmetic_operator_picks_the_methods_by_the_classes_of_the_objects",
        indoc! {"
            class V:
                def tag(self) -> str:
                    return 'V'

                def __add__(self, other: 'V') -> str:
                    return 'V.add ' + other.tag()

                def __radd__(self, other: 'V') -> str:
                    return 'V.radd ' + other.tag()


            class W(V):
                def tag(self) -> str:
                    return 'W'

                def __radd__(self, other: 'V') -> str:
                    return 'W.radd ' + other.tag()


            class U(V):
                def tag(self) -> str:
                    return 'U'

                def __add__(self, other: 'V') -> str:
                    return 'U.add ' + other.tag()


            class R(V):
                def tag(self) -> str:
                    return 'R'


            def add(x: V, y: V) -> str:
                return x + y


            for x in [V(), W(), U(), R()]:
                for y in [V(), W(), U(), R()]:
                    print(x.tag(), y.tag(), add(x, y))
        "},
    );
}

/// The reflected method of a class may take an operand of another type,
/// as `__radd__` with an `int` for `sum`, since the method of the left
/// object of the class always gives a value.
#[test]
fn a_reflected_method_may_take_an_operand_of_another_type() {
    same_as_cpython(
        "a_reflected_method_may_take_an_operand_of_another_type",
        indoc! {"
            class V:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __add__(self, other: 'V') -> 'V':
                    return V(self.n + other.n)

                def __radd__(self, other: int) -> 'V':
                    return V(self.n + other)

                def __lt__(self, other: 'V') -> bool:
                    return self.n < other.n

                def __gt__(self, other: int) -> bool:
                    return self.n > other


            a = V(1)
            b = V(2)
            print((a + b).n, (3 + a).n, a < b, 0 < a)
            x = V(1)
            x += V(2)
            print(x.n)
        "},
    );
}

/// A reflected method that `left op right` never calls between two
/// objects of the class leaves its result out of the type of the value.
#[test]
fn a_reflected_method_of_another_result_type_joins_where_it_runs() {
    same_as_cpython(
        "a_reflected_method_of_another_result_type_joins_where_it_runs",
        indoc! {"
            class V:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __add__(self, other: 'V') -> 'V':
                    return V(self.n + other.n)

                def __radd__(self, other: int) -> int:
                    return self.n + other


            a = V(1)
            b = V(2)
            print((a + b).n, 3 + a)
        "},
    );
}

/// An augmented assignment that the compiler refuses points at the
/// assignment of the program.
#[test]
fn a_refused_augmented_assignment_points_at_the_assignment() {
    let (what, at) = unsupported_at(indoc! {"
        from typing import NamedTuple


        class P(NamedTuple):
            x: str
            y: str


        class V:
            n: int

            def __init__(self, n: int) -> None:
                self.n = n

            def __mul__(self, other: tuple[str | None, str]) -> 'V':
                return V(self.n * 2)


        v = V(2)
        v *= P('a', 'b')
        print(v.n)
    "});
    assert_eq!(
        (what.as_str(), at),
        (
            "an operator on a value that is not an int",
            "v *= P('a', 'b')"
        )
    );
}

/// A `bool` is an `int`, so a method that takes an `int` takes it.
#[test]
fn a_method_of_an_operator_takes_a_bool_for_an_int() {
    same_as_cpython(
        "a_method_of_an_operator_takes_a_bool_for_an_int",
        indoc! {"
            class V:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __mul__(self, other: int) -> 'V':
                    return V(self.n * other)


            v = V(2)
            v *= True
            print(v.n, (V(3) * False).n)
        "},
    );
}

/// The traceback has the frame of the method after the frame of the line
/// of the operator.
#[test]
fn an_exception_in_add_has_the_frame_of_the_method() {
    same_as_cpython(
        "an_exception_in_add_has_the_frame_of_the_method",
        indoc! {"
            class Nota:
                valor: int

                def __init__(self, valor: int) -> None:
                    self.valor = valor

                def __radd__(self, other: int) -> int:
                    return other // self.valor

            print(1 + Nota(1))
            print(2 + Nota(0))
        "},
    );
}

/// An arithmetic operator skips the reflected method of the right object
/// when the two objects have the same class, and raises `TypeError` when
/// the left one has no method.
#[test]
fn an_operator_on_two_objects_of_the_same_class_skips_the_reflected_method() {
    for (name, operation) in [
        ("add", "print(x + y)"),
        ("pow", "print(x ** y)"),
        ("iadd", "x += y"),
    ] {
        same_as_cpython(
            &format!("an_operator_on_two_objects_of_the_same_class_{name}"),
            &formatdoc! {"
                class A:
                    pass

                class B(A):
                    def __radd__(self, other: A) -> 'B':
                        return self

                    def __rpow__(self, other: A) -> int:
                        return 2

                    def __repr__(self) -> str:
                        return 'B()'

                def f(x: A, y: B) -> None:
                    {operation}

                print(A() + B(), A() ** B())
                f(B(), B())
            "},
        );
    }
}

/// `+=` calls `__iadd__` when the class of the object on the left has
/// it, and takes the value of `+` otherwise. The target gets the result.
#[test]
fn an_augmented_assignment_calls_iadd() {
    same_as_cpython(
        "an_augmented_assignment_calls_iadd",
        indoc! {"
            class Conta:
                saldo: int

                def __init__(self, saldo: int) -> None:
                    self.saldo = saldo

                def __add__(self, valor: int) -> 'Conta':
                    print('add', self.saldo)
                    return Conta(self.saldo + valor)

                def __repr__(self) -> str:
                    return 'Conta(' + str(self.saldo) + ')'


            class Poupanca(Conta):
                def __iadd__(self, valor: int) -> 'Poupanca':
                    print('iadd', self.saldo)
                    self.saldo += valor
                    return self


            class Lista:
                n: int

                def __init__(self) -> None:
                    self.n = 0

                def __iadd__(self, valor: int) -> 'Lista':
                    self.n += 1 // valor
                    return self


            class Caixa:
                c: Conta

                def __init__(self, c: Conta) -> None:
                    self.c = c


            def deposita(c: Conta) -> Conta:
                c += 10
                return c


            a = Conta(1)
            b = a
            a += 5
            print(a, b, a is b)
            p = Poupanca(2)
            q = p
            p += 3
            print(p, q, p is q)
            print(deposita(Conta(1)), deposita(Poupanca(1)))
            k = Caixa(Poupanca(7))
            k.c += 1
            print(k.c)
            lista = Lista()
            lista += 1
            print(lista.n)
            lista += 0
        "},
    );
}

/// `len` calls `__len__`, and the truth of an object calls `__bool__`, or
/// else `__len__`. A negative length raises `ValueError`.
#[test]
fn len_and_the_truth_call_the_special_methods() {
    same_as_cpython(
        "len_and_the_truth_call_the_special_methods",
        indoc! {"
            class Pilha:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __len__(self) -> int:
                    print('len', self.n)
                    return self.n


            class Cheia(Pilha):
                def __bool__(self) -> bool:
                    print('bool', self.n)
                    return self.n > 10


            class Nada:
                pass


            class Bool:
                def __bool__(self) -> bool:
                    return False


            def vazia(p: Pilha | None) -> bool:
                return not p


            p = Pilha(0)
            q = Pilha(3)
            print(len(p), len(q), len(Cheia(4)), bool(p), bool(q), bool(Cheia(4)), bool(Cheia(11)))
            if q and not p:
                print('sim')
            print(vazia(None), vazia(p), vazia(Cheia(20)), bool(Nada()), bool(Bool()), not Bool())
            x: Bool | None = Bool()
            while x:
                x = None
            print(len(Pilha(-1)))
        "},
    );
}

/// An object of a class without `__bool__` and `__len__` is true, and an
/// object of a subclass calls the method of the subclass.
#[test]
fn the_truth_of_an_object_calls_the_method_of_its_class() {
    same_as_cpython(
        "the_truth_of_an_object_calls_the_method_of_its_class",
        indoc! {"
            class Forma:
                pass

            class Vazia(Forma):
                def __len__(self) -> int:
                    return 0

            class Falsa(Vazia):
                def __bool__(self) -> bool:
                    return False

            class Quadrado(Forma):
                pass

            def diz(f: Forma) -> str:
                return 'sim' if f else 'não'

            def talvez(f: Forma | None) -> str:
                return 'sim' if f else 'não'

            print(diz(Forma()), diz(Vazia()), diz(Falsa()), diz(Quadrado()))
            print(talvez(None), talvez(Forma()), talvez(Vazia()), talvez(Quadrado()))
        "},
    );
}

#[test]
fn the_truth_of_an_object_tests_a_class_that_a_later_function_makes() {
    same_as_cpython(
        "the_truth_of_an_object_tests_a_class_that_a_later_function_makes",
        indoc! {"
            def truth(o: object) -> bool:
                return bool(o)

            def later() -> None:
                xs: list[int] = []
                print(truth(()), truth((1,)), truth(''), truth(xs))

            print(truth(1))
            later()
        "},
    );
}

/// `bool(x)` and `not x` outside a condition take the truth of the value
/// of `x`. When `x` is `a and b` and `a` is false, the truth of `a` runs
/// in the `and` and again on the value, as in CPython, and a condition
/// takes it once.
#[test]
fn bool_and_not_take_the_truth_of_the_value_of_and_or() {
    same_as_cpython(
        "bool_and_not_take_the_truth_of_the_value_of_and_or",
        indoc! {"
            class V:
                def __len__(self) -> int:
                    print('len')
                    return 0

            x = V()
            print('bool')
            print(bool(x and True))
            print('not')
            print(not (x and True))
            print('or')
            print(bool(x or x))
            print('not not')
            print(not not x)
            print('if')
            if x and True:
                print('sim')
            if not (x and True):
                print('não')
            print(1 if not (x and True) else 2)

            def dois(xs: list[int], s: str) -> None:
                print(bool(xs and 0), not (xs or s), bool(s and xs))

            dois([1], 'a')
            dois([], '')
        "},
    );
}

/// An error in the `__eq__` of an object of type `object` points at the
/// comparison, after a comparison of two `int` that returns.
#[test]
fn an_error_in_the_eq_of_an_object_raises_at_the_comparison() {
    same_as_cpython(
        "an_error_in_the_eq_of_an_object_raises_at_the_comparison",
        indoc! {"
            class A:
                def __eq__(self, other: object) -> bool:
                    raise ValueError('boom')

            def eq(a: object, b: object) -> bool:
                return a == b

            print(eq(1, 2))
            print(eq(A(), A()))
        "},
    );
}

/// The `ValueError` of a `__len__` in `bool(x)` and `not x` points at the
/// call or at the `not`, and the one of the left operand of `and` points
/// at the `and`.
#[test]
fn an_error_in_the_truth_of_bool_and_not_raises_at_the_call() {
    for (name, use_) in [
        ("an_error_in_the_truth_of_bool", "print(1, bool(N()))"),
        ("an_error_in_the_truth_of_not", "print(1, not N())"),
        (
            "an_error_in_the_truth_of_bool_of_and",
            "print(1, bool(N() and 1))",
        ),
        (
            "an_error_in_the_second_truth_of_not",
            "print(1, not (M() and 1))",
        ),
        (
            "an_error_in_the_second_truth_of_bool",
            "print(1, bool(M() and 1))",
        ),
        (
            "an_error_in_the_truth_of_bool_of_the_right",
            "print(1, bool(1 and N()))",
        ),
    ] {
        same_as_cpython(
            name,
            &formatdoc! {"
                class N:
                    def __len__(self) -> int:
                        return -1

                class M:
                    n: int

                    def __init__(self) -> None:
                        self.n = 0

                    def __len__(self) -> int:
                        self.n += 1
                        return 0 if self.n == 1 else -1

                {use_}
            "},
        );
    }
}

/// The traceback has the frame of `__len__` after the frame of the line
/// of `len` or of the `if`.
#[test]
fn an_exception_in_len_has_the_frame_of_the_method() {
    for (name, use_) in [
        ("an_exception_in_len_called_by_len", "print(len(Pilha(0)))"),
        (
            "an_exception_in_len_called_by_if",
            "if Pilha(0):\n    print(1)",
        ),
        ("a_negative_len_called_by_if", "if Pilha(-1):\n    print(1)"),
    ] {
        same_as_cpython(
            name,
            &formatdoc! {"
                class Pilha:
                    n: int

                    def __init__(self, n: int) -> None:
                        self.n = n

                    def __len__(self) -> int:
                        return 1 // self.n if self.n >= 0 else self.n

                print(len(Pilha(1)))
                {use_}
            "},
        );
    }
}

/// `in` calls `__contains__`, `[]` calls `__getitem__`, and `[]=` calls
/// `__setitem__` after it runs the value, the object and the index, in
/// this order.
#[test]
fn in_and_the_subscript_call_the_special_methods() {
    same_as_cpython(
        "in_and_the_subscript_call_the_special_methods",
        indoc! {"
            class Grade:
                itens: list[int]

                def __init__(self, n: int) -> None:
                    self.itens = []
                    for _ in range(n):
                        self.itens.append(0)

                def __getitem__(self, i: int) -> int:
                    print('get', i)
                    return self.itens[i]

                def __setitem__(self, i: int, v: int) -> None:
                    print('set', i, v)
                    self.itens[i] = v

                def __contains__(self, v: int) -> bool:
                    print('contains')
                    return v in self.itens


            def f(n: int) -> int:
                print('f', n)
                return n


            g = Grade(3)
            g[f(1)] = f(5)
            print(g[1], g[f(0)], 5 in g, 7 in g, 5 not in g)
            g[5] = 1
        "},
    );
}

#[test]
fn eq_outside_the_accepted_form_is_unsupported() {
    for (source, what) in [
        (
            indoc! {"
                class P:
                    def __eq__(self, other: object = None) -> bool:
                        return True
            "},
            "an __eq__ or __ne__ other than (self, other: object) -> bool",
        ),
        (
            indoc! {"
                class P:
                    def __lt__(self, other: int) -> bool:
                        return True

                p = P()
                print(p < 1 < 2)
            "},
            "a chain of comparisons of objects and other values",
        ),
        (
            indoc! {"
                class P:
                    def __lt__(self, other: 'P', x: int = 0) -> bool:
                        return True
            "},
            "a method of an order other than (self, other) -> bool",
        ),
        (
            indoc! {"
                class P:
                    def __add__(self, other: int, x: int = 0) -> int:
                        return 1
            "},
            "a method of an operator other than (self, other)",
        ),
        (
            indoc! {"
                class P:
                    def __len__(self, x: int = 0) -> int:
                        return 1
            "},
            "a special method of one operand other than (self)",
        ),
        (
            indoc! {"
                class P:
                    def __hash__(self, x: int = 0) -> int:
                        return 1
            "},
            "a special method of one operand other than (self)",
        ),
        (
            indoc! {"
                class P:
                    def __setitem__(self, i: int, v: int) -> int:
                        return 1
            "},
            "a method of an item of another form",
        ),
        (
            indoc! {"
                class P:
                    def __trunc__(self) -> int:
                        return 1
            "},
            "this special method",
        ),
        (
            indoc! {"
                from dataclasses import dataclass

                @dataclass
                class P:
                    def __trunc__(self) -> int:
                        return 1
            "},
            "this special method in a dataclass",
        ),
    ] {
        assert_eq!(unsupported(source), what, "{source}");
    }
}

#[test]
fn operator_methods_with_a_list_and_another_result_run() {
    same_as_cpython(
        "operator_methods_with_a_list_and_another_result_run",
        indoc! {"
            class A:
                def __add__(self, other: 'A') -> list[int]:
                    return [1]

                def __radd__(self, other: 'A') -> int:
                    return 1

            class B(A):
                pass

            a: A = B()
            print(a + a, A() + A())
        "},
    );
}

/// A class may define `__hash__`, which a call through the object runs.
#[test]
fn a_class_with_hash_runs() {
    same_as_cpython(
        "a_class_with_hash_runs",
        indoc! {"
            class Ponto:
                x: int

                def __init__(self, x: int) -> None:
                    self.x = x

                def __eq__(self, other: object) -> bool:
                    return isinstance(other, Ponto) and self.x == other.x

                def __hash__(self) -> int:
                    return self.x

            print(Ponto(3).__hash__(), Ponto(3) == Ponto(3))
        "},
    );
}

#[test]
fn an_operator_with_assignment_on_an_item_calls_getitem_and_setitem() {
    same_as_cpython(
        "an_operator_with_assignment_on_an_item_calls_getitem_and_setitem",
        indoc! {"
            class Table:
                values: dict[str, int]

                def __init__(self) -> None:
                    self.values = {'a': 1}

                def __getitem__(self, key: str) -> int:
                    print('get', key)
                    return self.values[key]

                def __setitem__(self, key: str, value: int) -> None:
                    print('set', key, value)
                    self.values[key] = value


            t = Table()
            t['a'] += 4
            print(t.values)
        "},
    );
}

/// The `__eq__` of a container gives `NotImplemented` to an object of
/// another type, so the `__eq__` of the object decides.
#[test]
fn a_container_takes_the_eq_of_the_other_object() {
    same_as_cpython(
        "a_container_takes_the_eq_of_the_other_object",
        indoc! {"
            class A:
                def __eq__(self, o: object) -> bool:
                    print('A.eq')
                    return True

            class B:
                pass

            def igual(x: object, y: object) -> bool:
                return x == y

            t: tuple[int, ...] = (1, 2)
            xs = [1]
            d = {1: 2}
            s = {1}
            print(t == A(), xs == A(), d == A(), s == A())
            print(t != A(), xs != A(), d != A(), s != A())
            print(A() == t, A() != xs)
            print(igual(t, A()), igual(xs, A()), igual(d, A()), igual(s, A()))
            print(igual(t, B()), igual(xs, B()), igual(xs, [1]))
            ys: list[A | list[int]] = [A(), [1], [2]]
            for y in ys:
                print(xs == y, y == xs, xs != y)
        "},
    );
}

/// `None` has no method of an operator, so the operator calls the
/// reflected method of the object on the right.
#[test]
fn an_operator_on_none_calls_the_reflected_method_of_the_object() {
    same_as_cpython(
        "an_operator_on_none_calls_the_reflected_method_of_the_object",
        indoc! {"
            class B:
                def __radd__(self, other: 'B | None') -> int:
                    return 7

                def __gt__(self, other: 'B | None') -> bool:
                    return other is None


            def none() -> None:
                print('none')


            print(None + B(), none() + B())
            print(None < B(), none() < B())
        "},
    );
}

/// A call of an object calls the `__call__` of its exact class, with the
/// arguments by name and the defaults, after the object and before the
/// body.
#[test]
fn a_call_of_an_object_calls_dunder_call() {
    same_as_cpython(
        "a_call_of_an_object_calls_dunder_call",
        indoc! {"
            class Soma:
                def __init__(self, n: int) -> None:
                    self.n = n

                def __call__(self, x: int, y: int = 10) -> int:
                    return self.n + x + y

            class Base:
                def __call__(self, x: int) -> int:
                    return x

            class Dobro(Base):
                def __call__(self, x: int) -> int:
                    return 2 * x

            def trace(x: int) -> int:
                print('arg', x)
                return x

            def make(n: int) -> Base:
                print('make', n)
                return Dobro() if n > 1 else Base()

            s = Soma(1)
            print(s(2), s(2, 3), s(y=4, x=5))
            d: Base = Dobro()
            print(d(2), d(x=1))
            print(make(2)(trace(3)), make(1)(trace(4)))
            print([f(1) for f in [Base(), Dobro()]])
        "},
    );
}

/// A call of a field calls the object or the function that the field
/// holds, after the object of the field and before the arguments.
#[test]
fn a_call_of_a_field_calls_its_value() {
    same_as_cpython(
        "a_call_of_a_field_calls_its_value",
        indoc! {"
            from typing import Callable, ClassVar

            class Double:
                def __call__(self, x: int) -> int:
                    return 2 * x

            def inc(x: int) -> int:
                return x + 1

            class Box:
                shared: ClassVar[Double] = Double()

                def __init__(self) -> None:
                    self.op = Double()
                    self.f: Callable[[int], int] = inc

                def run(self) -> int:
                    return self.op(4)

            def box() -> Box:
                print('box')
                return Box()

            def arg(x: int) -> int:
                print('arg', x)
                return x

            print(Box().run(), box().op(arg(5)), box().f(arg(6)), Box().shared(7))
        "},
    );
}

/// A value of a union of classes with `__call__` takes the call apart
/// only later, and CPython binds a function in an attribute of the class
/// to the object.
#[test]
fn a_call_of_a_union_or_of_a_class_attribute_is_unsupported() {
    let attribute = indoc! {"
        from typing import Callable, ClassVar

        def inc(x: int) -> int:
            return x + 1

        class A:
            f: ClassVar[Callable[[int], int]] = inc

        print(A().f(1))
    "};
    assert_eq!(
        unsupported_at(attribute),
        ("a call of this method".to_owned(), "A().f(1)")
    );
    let union = indoc! {"
        class F:
            def __call__(self, x: int) -> int:
                return x

        class H:
            def __call__(self, x: int) -> int:
                return -x

        def h(u: F | H) -> int:
            return u(1)
    "};
    assert_eq!(
        unsupported_at(union),
        ("a call of a value of this type: F | H".to_owned(), "u")
    );
}

/// `abs(x)`, `+x` and `~x` call `__abs__`, `__pos__` and `__invert__` of
/// the exact class of the object, whose result may have any type.
#[test]
fn abs_pos_and_invert_call_the_special_methods() {
    same_as_cpython(
        "abs_pos_and_invert_call_the_special_methods",
        indoc! {"
            class V:
                def __init__(self, x: int) -> None:
                    self.x = x

                def __abs__(self) -> int:
                    print('abs')
                    return self.x if self.x > 0 else -self.x

                def __pos__(self) -> 'V':
                    return V(self.x + 100)

                def __invert__(self) -> str:
                    return 'inv' + str(self.x)

                def __neg__(self) -> 'V':
                    return V(-self.x)

                def __repr__(self) -> str:
                    return 'V(' + str(self.x) + ')'

            class W(V):
                def __abs__(self) -> int:
                    return 99

            class F:
                def __abs__(self) -> float:
                    return 2.5

            v = V(-3)
            print(abs(v), +v, ~v, -v, abs(v) + 1, (~v).upper())
            u: V = W(2)
            print(abs(u), +u, ~u, -(+u))
            print(abs(-v), +(+v), abs(F()) * 2)
        "},
    );
}

/// An object of a class with `__index__` is an `int` where a builtin asks
/// for one, as an index, a bound of a slice, a count and an argument of a
/// method of a list or a `str`. Each operand runs first and the `int`
/// comes after, as in CPython, which takes the step of a slice first.
#[test]
fn an_object_with_index_is_an_int_argument() {
    same_as_cpython(
        "an_object_with_index_is_an_int_argument",
        indoc! {"
            import math

            class I:
                def __init__(self, n: int) -> None:
                    self.n = n

                def __index__(self) -> int:
                    print('index', self.n)
                    return self.n

            class J(I):
                def __index__(self) -> int:
                    print('J', self.n)
                    return self.n + 1

            def g(n: int) -> int:
                print('g', n)
                return n

            def h(xs: list[int]) -> list[int]:
                print('h')
                return xs

            xs = [10, 20, 30, 40, 50]
            s = 'abcdef'
            t = (1, 2, 3)
            print(range(I(1), g(5)), range(g(0), I(4), I(2)))
            print(xs[I(1):g(3)], h(xs)[I(1)], s[I(1):I(4):I(2)], t[I(2)], t[I(0):I(2)])
            print(xs[I(4):g(0):I(-1)], s[g(5):I(0):I(-2)], h(xs)[I(0)::g(2)])
            print(h(xs).pop(I(0)), xs)
            h(xs).insert(I(1), g(7))
            print(xs, s.center(I(8)), s.find('c', I(1)), 'a,b,c'.split(',', I(1)))
            print(math.comb(I(5), g(2)), math.perm(I(4), I(2)), math.factorial(J(2)))
            print(I(2) * h([1]), h([2]) * I(2), I(2) * 'ab', 'cd' * J(1), (1,) * I(2))
            u: I = J(2)
            print(xs[u], hex(u), bin(I(5)), chr(I(97)), 2 in range(I(3)))
            xs[I(1)] = g(5)
            xs[I(0)] += 1
            xs[I(1):I(3)] = [7]
            xs[I(0):g(4):I(2)] = [1, 2]
            print(xs, [k for k in range(I(1), I(3))])
        "},
    );
}

/// A `None` is a right operand of the `%` of a `str`, and of an operator
/// whose method takes it.
#[test]
fn an_operator_that_takes_none_gets_it() {
    same_as_cpython(
        "an_operator_that_takes_none_gets_it",
        indoc! {"
            class Texto:
                def __add__(self, other: str | None) -> str:
                    return f'add {other}'

                def __radd__(self, other: str | None) -> str:
                    return f'radd {other}'

            valores: list[str | None] = ['a', None]
            for s in valores:
                print('%s!' % s, '%s %r' % (s, s))
                print(Texto() + s, s + Texto())
        "},
    );
}

/// A step of zero raises its error before the `__index__` of a bound.
#[test]
fn a_step_of_zero_comes_before_the_index_of_a_bound() {
    same_as_cpython(
        "a_step_of_zero_comes_before_the_index_of_a_bound",
        indoc! {"
            class I:
                def __init__(self, n: int) -> None:
                    self.n = n

                def __index__(self) -> int:
                    print('index', self.n)
                    return self.n

            def step(n: int) -> int:
                print('step', n)
                return n

            xs = [1, 2, 3, 4]
            try:
                print('abcd'[I(0) :: step(0)])
            except ValueError as e:
                print(e)
            try:
                print(xs[I(0) : I(2) : step(0)])
            except ValueError as e:
                print(e)
            try:
                del xs[: I(2) : I(0)]
            except ValueError as e:
                print(e)
            try:
                xs[I(1) :: step(0)] = [1]
            except ValueError as e:
                print(e)
            print(range(9)[I(1) :: I(0)])
        "},
    );
}

/// A literal and a class run no code, so a call or a subscript with an
/// object of a class with `__index__` or `__float__` reads them where it
/// needs them, as the classes of `isinstance` and the `None` of a slice.
#[test]
fn a_literal_and_a_class_beside_an_object_with_index() {
    same_as_cpython(
        "a_literal_and_a_class_beside_an_object_with_index",
        indoc! {"
            class I:
                def __index__(self) -> int:
                    return 1

            class J:
                pass

            class F:
                def __float__(self) -> float:
                    return 1.5

            o = I()
            f = F()
            c = J
            xs = [10, 20, 30]
            print(isinstance(o, int), isinstance(o, (I, str)), isinstance(o, J))
            print(isinstance(o, c), isinstance(f, J), isinstance(f, (J, I)))
            print(xs[I()::None], xs[I():None], xs[None:I()], 'abc'.center(I(), '*'))
        "},
    );
}

#[test]
fn a_call_reads_the_function_before_an_argument_with_index() {
    same_as_cpython(
        "a_call_reads_the_function_before_an_argument_with_index",
        indoc! {"
        from typing import Callable


        class I:
            def __index__(self) -> int:
                return 1


        def g() -> int:
            print('g')
            return 1


        def h() -> int:
            print('h')
            return 0


        def k(a: I, b: int) -> None:
            print('k', b)


        fs: list[Callable[[I, int], None]] = [k]
        print(range(I(), g()))
        fs[h()](I(), g())


        def before_def() -> None:
            late(I(), g())


        def before_class() -> None:
            Late(I(), g())


        for f in [before_def, before_class]:
            try:
                f()
            except NameError as e:
                print(e)


        def late(a: I, b: int) -> None:
            pass


        class Late:
            def __init__(self, a: I, b: int) -> None:
                pass
    "},
    );
}

/// An exception of `__index__` or `__float__` has the frame of the line
/// with the whole call or subscript that converts the object, as CPython
/// marks it.
#[test]
fn an_exception_in_index_marks_the_call_or_the_subscript() {
    let classes = indoc! {"
        import math

        class I:
            def __index__(self) -> int:
                raise ValueError('no')

        class F:
            def __float__(self) -> float:
                raise ValueError('no')

        o = I()
        xs = [1, 2]
    "};
    let lines = [
        "print(xs[o])",
        "print(xs[0:o])",
        "print(xs[o:1:2])",
        "print(range(o))",
        "print(round(1.5, o))",
        "print(math.factorial(o))",
        "print(math.comb(o, 1))",
        "print(math.sqrt(F()))",
        "print('ab'.center(o))",
        "xs.pop(o)",
        "xs[o] = 5",
        "xs[o] += 5",
    ];
    for (i, line) in lines.iter().enumerate() {
        same_as_cpython(
            &format!("an_exception_in_index_marks_the_call_or_the_subscript_{i}"),
            &format!("{classes}{line}\n"),
        );
    }
}

/// CPython takes the `int` of a `bool` that `__index__` gives, with a
/// warning. It calls `__mul__` or `__rmul__` before the repetition of a
/// sequence, which the checker does not see, and it gives the `int` of a
/// bound to the slice and again to the assignment of `xs[a:b] += ys`.
#[test]
fn index_where_cpython_does_more_is_unsupported() {
    let class = indoc! {"
        class I:
            def __init__(self, n: int) -> None:
                self.n = n

            def __index__(self) -> int:
                return self.n

    "};
    let bool_index = indoc! {"
        class B:
            def __index__(self) -> int:
                return True
    "};
    assert_eq!(
        unsupported_at(bool_index),
        (
            "a __index__ that gives a value of this type: Literal[True]".to_owned(),
            "True"
        )
    );
    let mul = formatdoc! {"
        {class}
        class M(I):
            def __rmul__(self, other: object) -> int:
                return 0

        def f(i: I) -> list[int]:
            return [0] * i
    "};
    assert_eq!(
        unsupported_at(&mul),
        (
            "a repetition by an object of a class with __mul__ or __rmul__".to_owned(),
            "[0] * i"
        )
    );
    let slice = formatdoc! {"
        {class}
        xs = [1, 2, 3]
        xs[I(1):] += [4]
    "};
    assert_eq!(
        unsupported_at(&slice),
        (
            "an operator with assignment on a slice with a bound of this type: I".to_owned(),
            "I(1)"
        )
    );
}

/// `int(x)` calls `__int__`, and `float(x)` calls `__float__`, and without
/// them each calls `__index__`. The method comes from the exact class of
/// the object, since a base may have `__index__` alone and a subclass
/// `__int__`.
#[test]
fn int_and_float_call_the_special_methods() {
    same_as_cpython(
        "int_and_float_call_the_special_methods",
        indoc! {"
            class I:
                def __init__(self, n: int) -> None:
                    self.n = n

                def __index__(self) -> int:
                    print('index', self.n)
                    return self.n

            class K(I):
                def __int__(self) -> int:
                    print('int', self.n)
                    return self.n * 10

            class F:
                def __float__(self) -> float:
                    return 2.5

                def __int__(self) -> int:
                    return 7

            class G(F):
                def __float__(self) -> float:
                    return -1.5

            def f(x: I) -> tuple[int, float]:
                return int(x), float(x)

            print(int(I(3)), float(I(3)), int(K(2)), float(K(2)))
            print(f(I(1)), f(K(4)))
            print(int(F()), float(F()), float(G()), int(G()))
            u: F = G()
            print(float(u) + 1, int(u) * 2)
        "},
    );
}

/// CPython takes the `int` of a `bool` that `__int__` gives, with a
/// warning, and raises `TypeError` for an `int` that `__float__` gives.
#[test]
fn int_and_float_of_another_type_are_unsupported() {
    let int = indoc! {"
        class B:
            def __int__(self) -> int:
                return False
    "};
    assert_eq!(
        unsupported_at(int),
        (
            "a __int__ that gives a value of this type: Literal[False]".to_owned(),
            "False"
        )
    );
    let float = indoc! {"
        class F:
            def __init__(self, n: int) -> None:
                self.n = n

            def __float__(self) -> float:
                return self.n
    "};
    assert_eq!(
        unsupported_at(float),
        (
            "a __float__ that gives a value of this type: int".to_owned(),
            "self.n"
        )
    );
}

/// A function of `math` that takes a `float` takes the `__float__` of an
/// object, and without it its `__index__`, after every argument runs, as
/// `PyFloat_AsDouble` does. `math.floor` and `math.ceil` round that
/// `float`, since the class has no `__floor__` or `__ceil__`.
#[test]
fn a_function_of_math_takes_the_float_of_an_object() {
    same_as_cpython(
        "a_function_of_math_takes_the_float_of_an_object",
        indoc! {"
            import math

            class I:
                def __index__(self) -> int:
                    print('index')
                    return 3

            class F:
                def __init__(self, x: float) -> None:
                    self.x = x

                def __float__(self) -> float:
                    print('float', self.x)
                    return self.x

            class G(F):
                def __index__(self) -> int:
                    return 1

            def g(x: float) -> float:
                print('g', x)
                return x

            f = F(2.5)
            print(math.sqrt(f), math.sqrt(I()), math.floor(f), math.ceil(f), math.floor(I()))
            print(math.pow(F(2.0), g(3.0)), math.hypot(F(3.0), I(), g(1.0)))
            print(math.log(f, I()), math.isclose(f, g(2.5)), math.atan2(G(1.0), g(1.0)))
            print(math.frexp(f), math.modf(G(1.5)), math.copysign(g(1.0), F(-1.0)))
        "},
    );
}

/// `round(x)` and `round(x, None)` call the `__round__` of the object
/// without an argument, which takes its default, and `round(x, n)` calls
/// it with `n`.
#[test]
fn round_calls_dunder_round() {
    same_as_cpython(
        "round_calls_dunder_round",
        indoc! {"
            class R:
                def __init__(self, x: float) -> None:
                    self.x = x

                def __round__(self, n: int | None = None) -> 'R':
                    print('round', n)
                    if n is None:
                        return R(round(self.x))
                    return R(round(self.x, n))

                def __repr__(self) -> str:
                    return 'R(' + str(self.x) + ')'

            class S(R):
                pass

            class T:
                def __round__(self) -> int:
                    return 7

            class U(T):
                def __round__(self) -> int:
                    return -7

            def g(n: int) -> int:
                print('g', n)
                return n

            print(round(R(2.567)), round(R(2.567), None), round(R(2.567), 2), round(R(1.5), g(1)))
            u: T = U()
            print(round(S(1.0)), round(S(2.5), 0), round(T()), round(u, None) + 1, round(R(1.25), True))
        "},
    );
}

/// CPython passes the digits to `__round__` as they are, so an object of a
/// class with `__index__` would reach a parameter of `int` unconverted.
#[test]
fn round_of_an_object_to_digits_of_an_object_is_unsupported() {
    let source = indoc! {"
        class I:
            def __index__(self) -> int:
                return 1

        class T:
            def __round__(self, n: int) -> int:
                return n

        print(round(T(), I()))
    "};
    assert_eq!(
        unsupported_at(source),
        ("round to this number of digits".to_owned(), "I()")
    );
}

/// `round` of a number takes the digits from the `__index__` of an
/// object, after the number runs.
#[test]
fn round_of_a_number_takes_the_index_of_the_digits() {
    same_as_cpython(
        "round_of_a_number_takes_the_index_of_the_digits",
        indoc! {"
            class I:
                def __init__(self, n: int) -> None:
                    self.n = n

                def __index__(self) -> int:
                    print('index', self.n)
                    return self.n

            def f(x: float) -> float:
                print('f', x)
                return x

            print(round(f(2.567), I(2)), round(1234, I(-2)), round(2.5, I(0)))
        "},
    );
}

/// `reversed(x)` gives what the `__reversed__` of the exact class of the
/// object gives, in a loop and to a builtin that takes an iterable.
#[test]
fn reversed_calls_dunder_reversed() {
    same_as_cpython(
        "reversed_calls_dunder_reversed",
        indoc! {"
            from typing import Iterator

            class C:
                def __init__(self, xs: list[int]) -> None:
                    self.xs = xs

                def __reversed__(self) -> Iterator[int]:
                    print('reversed')
                    return reversed(self.xs)

            class D(C):
                def __reversed__(self) -> Iterator[int]:
                    return reversed([0])

            class L:
                def __reversed__(self) -> list[int]:
                    return [3, 2, 1]

            c = C([1, 2, 3])
            print(list(reversed(c)))
            for x in reversed(c):
                print(x)
            u: C = D([5])
            print(list(reversed(u)), sorted(reversed(c)), reversed(L()))
        "},
    );
}

/// `del x[k]` calls the `__delitem__` of the exact class of the object,
/// after the object and the key run, and a `del` of more targets takes
/// them in order.
#[test]
fn del_of_an_item_calls_dunder_delitem() {
    same_as_cpython(
        "del_of_an_item_calls_dunder_delitem",
        indoc! {"
            class C:
                def __init__(self) -> None:
                    self.keys: list[str] = []

                def __delitem__(self, k: str) -> None:
                    print('del', k)
                    self.keys.append(k)

            class D(C):
                def __delitem__(self, k: str) -> None:
                    print('D del', k)

            def obj(c: C) -> C:
                print('obj')
                return c

            def key(k: str) -> str:
                print('key', k)
                return k

            c = C()
            del c['a']
            del obj(c)[key('b')], c['c']
            u: C = D()
            del u['x']
            print(c.keys)
        "},
    );
}

/// The compiler has no object of `slice` to give `__delitem__`.
#[test]
fn del_of_a_slice_of_an_object_is_unsupported() {
    let source = indoc! {"
        class C:
            def __delitem__(self, k: object) -> None:
                pass

        c = C()
        del c[1:2]
    "};
    assert_eq!(
        unsupported_at(source),
        ("a del of this target".to_owned(), "c[1:2]")
    );
}

/// `<<`, `>>` and `@` call the methods of an object as the other
/// arithmetic operators do, with the reflected methods, the methods of
/// the augmented assignment.
#[test]
fn shifts_and_matmul_call_the_special_methods() {
    same_as_cpython(
        "shifts_and_matmul_call_the_special_methods",
        indoc! {"
            class V:
                def __init__(self, x: int) -> None:
                    self.x = x

                def __lshift__(self, n: int) -> 'V':
                    return V(self.x << n)

                def __rshift__(self, n: int) -> 'V':
                    return V(self.x >> n)

                def __rlshift__(self, n: int) -> str:
                    return 'rl' + str(n)

                def __rrshift__(self, n: int) -> str:
                    return 'rr' + str(n)

                def __matmul__(self, other: 'V') -> int:
                    return self.x * other.x

                def __rmatmul__(self, other: int) -> int:
                    return -other

                def __imatmul__(self, other: 'V') -> 'V':
                    return V(0)

                def __repr__(self) -> str:
                    return 'V(' + str(self.x) + ')'

            class M:
                def __matmul__(self, other: int) -> str:
                    return 'm' + str(other)

            v = V(8)
            print(v << 2, v >> 1, 3 << v, 3 >> v, v @ V(3), 5 @ v)
            w = V(4)
            w <<= 1
            print(w)
            w @= V(2)
            print(w, M() @ 4)
            x = 1
            x <<= 3
            print(x >> 1, 7 << 2)
        "},
    );
}

/// A method of an arithmetic operator may give `NotImplemented`, and then
/// the operator goes on as in CPython. `+=` passes from `__iadd__` to
/// `__add__`, `+` passes from `__add__` to the `__radd__` of the right
/// operand, and without one more method it raises `TypeError`. A subclass
/// that gives `NotImplemented` in its override does the same.
#[test]
fn not_implemented_passes_an_arithmetic_operator_on() {
    same_as_cpython(
        "not_implemented_passes_an_arithmetic_operator_on",
        indoc! {"
            class V:
                def __init__(self, x: int) -> None:
                    self.x = x

                def __add__(self, other: object) -> 'V':
                    print('V.add')
                    if isinstance(other, V):
                        return V(self.x + other.x)
                    return NotImplemented

                def __iadd__(self, other: 'int | V') -> 'V':
                    print('V.iadd')
                    if isinstance(other, int):
                        return V(self.x + other)
                    return NotImplemented

                def __repr__(self) -> str:
                    return 'V(' + str(self.x) + ')'

            class W:
                def __radd__(self, other: object) -> V:
                    print('W.radd')
                    return V(100)


            class S(V):
                def __add__(self, other: object) -> 'V':
                    return NotImplemented

            print(V(1) + V(2), V(1) + W())
            v = V(1)
            v += 2
            print(v)
            v += V(5)
            print(v)
            u: V = S(3)
            print(u + W())
            print(S(1) + V(2))
        "},
    );
}

/// The compiler takes `NotImplemented` only in a `return` of a method of
/// an operator, and refuses a call of a method that may give it, since the
/// checker gives such a call the declared result. A reflected method that
/// may run in the place of the method of the left operand has to give the
/// result that the checker gives the operator.
#[test]
fn not_implemented_where_the_checker_misses_it_is_unsupported() {
    let outside = "NotImplemented outside the return of a method of an operator";
    let call = "a call of a method that may give NotImplemented";
    for (source, what, at) in [
        ("x = NotImplemented\n", outside, "NotImplemented"),
        (
            indoc! {"
                class A:
                    def __add__(self, o: object) -> 'A':
                        return self if o else NotImplemented
            "},
            outside,
            "NotImplemented",
        ),
        (
            indoc! {"
                class A:
                    def __add__(self, o: object) -> 'A':
                        return NotImplemented

                A().__add__(1)
            "},
            call,
            "A().__add__(1)",
        ),
        (
            indoc! {"
                class A:
                    def __add__(self, o: object) -> 'A':
                        return NotImplemented

                class B(A):
                    def __add__(self, o: object) -> 'A':
                        return super().__add__(o)
            "},
            call,
            "super().__add__(o)",
        ),
        (
            indoc! {"
                class A:
                    def __add__(self, o: object) -> 'A':
                        return NotImplemented

                class B:
                    def __radd__(self, o: object) -> str:
                        return 'b'

                print(A() + B())
            "},
            "a reflected method with a result of another type than the method of the left operand",
            "A() + B()",
        ),
    ] {
        assert_eq!(unsupported_at(source), (what.to_owned(), at), "{source}");
    }
}

/// `__eq__` and the methods of an order may give `NotImplemented`, and the
/// comparison goes on as in CPython. `==` passes to the `__eq__` of the
/// right operand and then to the identity, and `!=` without `__ne__`
/// gives the `not` of `__eq__` only when `__eq__` gives a `bool`. `<`
/// passes to the `__gt__` of the right operand.
#[test]
fn not_implemented_passes_a_comparison_on() {
    same_as_cpython(
        "not_implemented_passes_a_comparison_on",
        indoc! {"
            class V:
                def __init__(self, x: int) -> None:
                    self.x = x

                def __eq__(self, other: object) -> bool:
                    print('V.eq')
                    if not isinstance(other, V):
                        return NotImplemented
                    return self.x == other.x

                def __lt__(self, other: 'V | W') -> bool:
                    print('V.lt')
                    if isinstance(other, W):
                        return NotImplemented
                    return self.x < other.x

            class W:
                def __eq__(self, other: object) -> bool:
                    print('W.eq')
                    return isinstance(other, V)

                def __gt__(self, other: V) -> bool:
                    print('W.gt')
                    return True

            class X:
                def __eq__(self, other: object) -> bool:
                    print('X.eq')
                    return NotImplemented

            v = V(1)
            print(v == V(1), v != V(2), v == 2, v != 2)
            print(v == W(), v != W(), W() == v)
            print(v < V(2), v < W())
            x = X()
            print(x == x, x != x, x == X(), x != X(), x == v, x != v)
            print(V(1) in [V(0), V(1)], [V(3)] == [V(3)], X() in [X()])
        "},
    );
}

/// `!=` without `__ne__` between objects of classes whose `__eq__` may
/// give `NotImplemented` passes that value on, both from the function of
/// the operands of one class and from the protocol of the prelude.
#[test]
fn ne_passes_not_implemented_between_objects() {
    let a = indoc! {"
        class A:
            def __init__(self, x: int) -> None:
                self.x = x

            def __eq__(self, other: object) -> bool:
                if not isinstance(other, A):
                    return NotImplemented
                return self.x == other.x
    "};
    same_as_cpython(
        "ne_passes_not_implemented_of_one_class",
        &format!("{a}print(A(1) != A(2), A(1) != A(1))\n"),
    );
    same_as_cpython(
        "ne_passes_not_implemented_of_two_classes",
        &format!(
            "{a}{}",
            indoc! {"
                class B:
                    def __eq__(self, other: object) -> bool:
                        return NotImplemented

                print(A(1) != A(2), A(1) != B(), B() != A(1))
                xs: list[A | B] = [A(1), B(), A(2)]
                for x in xs:
                    print(x != A(1), x != B())
            "}
        ),
    );
}

/// The checker gives a call of `__eq__` the declared `bool`, and the
/// method may give `NotImplemented` in its place.
#[test]
fn a_call_of_an_eq_that_may_give_not_implemented_is_unsupported() {
    let source = indoc! {"
        class V:
            def __eq__(self, o: object) -> bool:
                return NotImplemented

        print(V().__eq__(1))
    "};
    assert_eq!(
        unsupported_at(source),
        (
            "a call of a method that may give NotImplemented".to_owned(),
            "V().__eq__(1)"
        )
    );
}

#[test]
fn a_method_of_copy_or_pickle_is_a_plain_method() {
    same_as_cpython(
        "a_method_of_copy_or_pickle_is_a_plain_method",
        indoc! {"
            from dataclasses import dataclass
            from typing import Self


            class A:
                def __init__(self, x: int) -> None:
                    self.x = x

                def __copy__(self) -> Self:
                    return self

                def __deepcopy__(self, memo: dict[int, object]) -> Self:
                    return self

                def __reduce__(self) -> tuple[object, tuple[int]]:
                    return (A, (self.x,))


            @dataclass
            class P:
                x: int

                def __copy__(self) -> 'P':
                    return P(self.x + 1)

                def __getstate__(self) -> int:
                    return self.x


            a = A(2)
            print(a.__copy__().x, a.__deepcopy__({}).x, a.__reduce__()[1])
            p = P(1)
            print(p.__copy__(), p.__getstate__())
        "},
    );
}

/// A `bool` passes as the `int` of a method of an operator, as in CPython.
#[test]
fn a_bool_is_the_int_of_a_method_of_an_operator() {
    same_as_cpython(
        "a_bool_is_the_int_of_a_method_of_an_operator",
        indoc! {"
            class V:
                def __mul__(self, n: int) -> int:
                    return n * 2


            print(V() * True)
            print(V() * False)
        "},
    );
}
