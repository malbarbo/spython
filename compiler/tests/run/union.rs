//! The values of a union of types.

use indoc::{formatdoc, indoc};

use super::{path, run, same_as_cpython, succeeds_as_cpython, unsupported};

#[test]
fn a_str_or_none_goes_through_variables_parameters_and_results() {
    same_as_cpython(
        "a_str_or_none_goes_through_variables_parameters_and_results",
        indoc! {"
            def pick(flag: bool) -> str | None:
                if flag:
                    return 'a'
                return None


            def keep(s: str | None = None) -> str | None:
                t = s
                return t


            def nothing() -> str | None:
                return


            x: str | None = None
            x = pick(True)
            y = keep(x)
            z = keep()
            w: str | None = 'b'
            w = nothing()
            w = keep(pick(False))
            print('done')
        "},
    );
}

#[test]
fn an_assignment_gives_each_target_the_value_in_its_rep() {
    same_as_cpython(
        "an_assignment_gives_each_target_the_value_in_its_rep",
        indoc! {"
            def twice() -> None:
                a: int | None = None
                b: int = 0
                c: str | None = None
                d: str = ''
                a = b = 7
                c = d = 'x'
                print(a, b, c, d)


            x: int = 0
            y: int | None = None
            z: int | str = 0
            x = y = z = 5
            print(x, y, z)
            u: str | None = 'u'
            v: int | str | None = 0
            u = v = None
            print(u, v)
            twice()
        "},
    );
}

#[test]
fn a_value_of_any_union_goes_through_variables_parameters_and_results() {
    same_as_cpython(
        "a_value_of_any_union_goes_through_variables_parameters_and_results",
        indoc! {"
            def number(flag: bool) -> int | float:
                if flag:
                    return 1
                return 2.5


            def keep(x: int | float | bool | str | None = None) -> int | float | bool | str | None:
                y = x
                return y


            def maybe(s: str | None) -> str | int | None:
                return s


            n: int | None = None
            n = 3
            m: int | float = number(True)
            m = number(False)
            m = 7
            v = keep(m)
            v = keep(True)
            v = keep(False)
            v = keep('a')
            v = keep(-1073741824)
            v = keep(1073741823)
            v = keep()
            w = maybe('b')
            w = maybe(None)
            b: bool | int = True
            b = 0
            print('done')
        "},
    );
}

#[test]
fn is_none_tests_a_value_and_narrows_a_union() {
    same_as_cpython(
        "is_none_tests_a_value_and_narrows_a_union",
        indoc! {"
            def describe(s: str | None) -> str:
                if s is None:
                    return 'nothing'
                return s.upper()


            def next_of(n: int | None) -> int:
                if n is not None:
                    return n + 1
                return 0


            def half(x: float | None) -> float:
                if None is x:
                    return 0.0
                return x / 2.0


            def flip(b: bool | None) -> bool:
                if b is None:
                    return False
                return not b


            def first(s: str | int | None) -> bool:
                return s is None


            print(describe('abc'), describe(None))
            print(next_of(-1073741824), next_of(41), next_of(None))
            print(half(5.0), half(None))
            print(flip(True), flip(False), flip(None))
            print(first(None), first(3), first('a'))
            n = 1
            t = 'a'
            print(n is None, t is not None, None is None, None is not None)
            g: str | None = None
            if g is None:
                g = 'x'
            print(g.upper())
        "},
    );
}

#[test]
fn print_writes_a_value_of_a_union_as_its_type_says() {
    same_as_cpython(
        "print_writes_a_value_of_a_union_as_its_type_says",
        indoc! {"
            def show(x: int | float | bool | str | None) -> None:
                print(x)


            def maybe(s: str | None) -> None:
                print('<', s, '>')


            show(None)
            show(-1073741824)
            show(1073741823)
            show(0.1)
            show(-0.0)
            show(1e16)
            show(1e999 - 1e999)
            show(True)
            show(False)
            show('')
            show('é😀')
            maybe(None)
            maybe('a')
            n: int | None = None
            f: float | None = 2.5
            print(n, f, n, f)
            print(None, maybe('b'), None)
        "},
    );
}

#[test]
fn the_str_of_a_union_is_the_str_of_its_value() {
    same_as_cpython(
        "the_str_of_a_union_is_the_str_of_its_value",
        indoc! {r#"
            from dataclasses import dataclass
            from enum import Enum


            class Cor(Enum):
                AZUL = 'azul'


            class A:
                def __str__(self) -> str:
                    return 'um A'


            class B:
                def __repr__(self) -> str:
                    return 'B()'


            @dataclass
            class P:
                x: int


            def pick(i: int) -> int | float | bool | str | None | A | B | P | Cor:
                if i == 0:
                    return -7
                if i == 1:
                    return 2.5
                if i == 2:
                    return True
                if i == 3:
                    return "it's"
                if i == 4:
                    return A()
                if i == 5:
                    return B()
                if i == 6:
                    return P(1)
                if i == 7:
                    return Cor.AZUL
                return None


            for i in range(9):
                print(str(pick(i)), f'[{pick(i)}]', str(pick(i)) + '!')
            n: int | None = None
            print(str(n), f'{n}')
            n = 3
            print(str(n), f'{n}')
        "#},
    );
}

#[test]
fn the_str_of_an_object_in_a_union_raises_where_its_str_raises() {
    same_as_cpython(
        "the_str_of_an_object_in_a_union_raises_where_its_str_raises",
        indoc! {"
            class A:
                def __str__(self) -> str:
                    raise ValueError('no')


            def pick(i: int) -> int | A:
                if i == 0:
                    return 1
                return A()


            print(f'{pick(0)}', str(pick(0)))
            t = 'x' + f'{pick(1)}'
        "},
    );
}

#[test]
fn a_value_of_a_union_compares_as_its_type_does() {
    same_as_cpython(
        "a_value_of_a_union_compares_as_its_type_does",
        indoc! {"
            def same(a: int | float | bool | str | None, b: int | float | bool | str | None) -> None:
                print(a == b, a != b)


            def words(a: str | None, b: str) -> None:
                if a is not None:
                    print(a < b, a <= b, a > b, a >= b)
                print(a == b, a != b, b == a)


            nan = 1e999 - 1e999
            same(None, None)
            same(None, 0)
            same(0, None)
            same('a', None)
            same(1, 1.0)
            same(1, True)
            same(0, False)
            same(2, 2.5)
            same('1', 1)
            same(1, '1')
            same('ab', 'ab')
            same('ab', 'ac')
            same(nan, nan)
            same(0.0, -0.0)
            words('a', 'b')
            words('b', 'a')
            words('a', 'a')
            words(None, 'a')
            x: int | None = 3
            print(1 < x < 5, 1 < x < 2, x == 3 == x)
        "},
    );
}

#[test]
fn a_global_of_a_number_or_none_that_a_call_assigns_after_the_test_stops() {
    let output = run(
        "a_global_of_a_number_or_none_that_a_call_assigns_after_the_test_stops",
        indoc! {"
            def start() -> int | None:
                return 1


            x: int | None = start()
            y: int | float = 2


            def clear() -> None:
                global x, y
                x = None
                y = 2.5


            if x is not None:
                print(y)
                clear()
                print(y)
                print(x + 1)
        "},
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "2\n2.5\n");
    let stderr = String::from_utf8_lossy(&output.stderr);
    let end = indoc! {"
        \", line 19, in <module>
            print(x + 1)
                  ^
        spython: the global changed after the test that narrowed its type
    "};
    assert!(stderr.ends_with(end), "{stderr}");
}

#[test]
fn a_narrowed_read_of_a_global_that_a_nested_function_or_a_method_assigns_is_unsupported() {
    for program in [
        indoc! {"
            g: str | None = 'a'


            def run() -> None:
                def reset() -> None:
                    global g
                    g = None

                if g is not None:
                    reset()
                    print(g.upper())


            run()
        "},
        indoc! {"
            g: str | None = 'a'


            class C:
                def reset(self) -> None:
                    global g
                    g = None


            if g is not None:
                C().reset()
                print(g.upper())
        "},
    ] {
        assert_eq!(
            unsupported(program),
            "a read of a global of a union that a test narrows"
        );
    }
}

#[test]
fn a_global_statement_of_the_module_leaves_a_narrowed_read_of_the_global() {
    same_as_cpython(
        "a_global_statement_of_the_module_leaves_a_narrowed_read_of_the_global",
        indoc! {"
            global g
            g: str | None = 'a'
            if g is not None:
                print(g.upper())
        "},
    );
}

#[test]
fn a_use_of_a_str_or_none_that_the_compiler_lacks_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            def f(self: str | None) -> None:
                pass
        "}),
        "a variable self of a union or of a number"
    );
    assert_eq!(
        unsupported(indoc! {"
            g: str | None = None


            def f() -> None:
                global g
                g = None


            if g is not None:
                f()
                print(g.upper())
        "}),
        "a read of a global of a union that a test narrows"
    );
    assert_eq!(
        unsupported(indoc! {"
            def f(self: int | None) -> None:
                pass
        "}),
        "a variable self of a union or of a number"
    );
}

#[test]
fn a_test_of_equality_keeps_the_type_of_a_narrowed_value() {
    same_as_cpython(
        "a_test_of_equality_keeps_the_type_of_a_narrowed_value",
        indoc! {"
            def step_of(step: int | None) -> int:
                if step is None:
                    return 1
                if step == 0:
                    raise ValueError('slice step cannot be zero')
                return step


            def name_of(s: str | None) -> str:
                if s is None or s == '':
                    return '?'
                return s


            def first(s: str) -> str:
                if s != '':
                    return s[0]
                return s


            print(step_of(None), step_of(3), name_of(None), name_of(''), name_of('a'))
            print(first('xy'), first(''))
            print(step_of(0))
        "},
    );
}

#[test]
fn a_value_of_object_holds_any_value_and_writes_it() {
    same_as_cpython(
        "a_value_of_object_holds_any_value_and_writes_it",
        indoc! {"
            from dataclasses import dataclass
            from enum import Enum, auto


            @dataclass
            class Ponto:
                x: int
                y: int


            class Cor(Enum):
                AZUL = auto()


            def mostra(x: object) -> object:
                print(x, repr(x))
                if x is None:
                    print('nada', x)
                return x


            v: object = mostra(1)
            print(v == 1, v != 1.0, v == '1')
            v = mostra('a')
            print(v == 'a')
            v = mostra(2.5)
            v = mostra(True)
            v = mostra(None)
            print(v is None)
            v = mostra(Ponto(1, 2))
            print(v == Ponto(1, 2), v == Ponto(2, 1), v == 3)
            v = mostra(Cor.AZUL)
            print(v == Cor.AZUL)
        "},
    );
}

#[test]
fn a_list_in_an_object_or_a_union_prints_and_compares_as_python() {
    same_as_cpython(
        "a_list_in_an_object_or_a_union_prints_and_compares_as_python",
        indoc! {"
            def f(x: object) -> None:
                print(x, str(x), repr(x), f'{x}', x == [1, 2], x == 1)


            def g(s: str) -> int | list[str]:
                if s == '':
                    return 0
                return s.split()


            f([1, 2])
            ys: list[str | None] = ['a', None]
            f(ys)
            f([[1], [2, 3]])
            f(1)
            x: list[int] | str = [1]
            print(x, g('a b'), g(''), g('a') == ['a'], g('a') == g('a'), g('') == g('a'))
            m = [[0, 0] for _ in range(2)]
            m[0][1] = 5
            print(m, m == [[0, 5], [0, 0]])
        "},
    );
}

/// A `str` or `None` is true when it is a `str` with characters, and a
/// value of a union takes the truth of its type, which for an object may
/// call `__bool__` or `__len__`.
#[test]
fn the_truth_of_a_union_is_the_truth_of_its_value() {
    same_as_cpython(
        "the_truth_of_a_union_is_the_truth_of_its_value",
        indoc! {"
            from dataclasses import dataclass

            class Vazia:
                def __len__(self) -> int:
                    return 0

            class Cheia:
                def __bool__(self) -> bool:
                    print('bool')
                    return True

            class Filha(Vazia):
                pass

            @dataclass
            class P:
                x: int

            def diz(nome: str, x: object) -> None:
                print(nome, 'sim' if x else 'não', bool(x), not x)

            def talvez(s: str | None) -> None:
                if s:
                    print('com', s)
                elif not s:
                    print('sem', repr(s))

            def numero(n: int | float) -> None:
                assert n, 'zero'
                print(n)

            diz('0', 0)
            diz('3', 3)
            diz('0.0', 0.0)
            diz('-1.5', -1.5)
            diz('False', False)
            diz('True', True)
            diz('vazio', '')
            diz('a', 'a')
            diz('None', None)
            diz('Vazia', Vazia())
            diz('Filha', Filha())
            diz('Cheia', Cheia())
            diz('P', P(0))
            talvez(None)
            talvez('')
            talvez('ab')
            s: str | None = 'x'
            while s:
                print(s)
                s = None
            numero(2)
            numero(0.5)
            numero(0)
        "},
    );
}

/// The `ValueError` of a negative `__len__` goes through the truth of a
/// value of a union.
#[test]
fn a_negative_len_in_the_truth_of_a_union_raises() {
    same_as_cpython(
        "a_negative_len_in_the_truth_of_a_union_raises",
        indoc! {"
            class Negativa:
                def __len__(self) -> int:
                    return -1

            def diz(x: int | Negativa) -> None:
                if x:
                    print('sim')
                else:
                    print('não')

            diz(1)
            diz(Negativa())
        "},
    );
}

/// The truth of a value of a union in `and` and `or` calls the `__len__`
/// of a subclass of a class in the union.
#[test]
fn the_truth_of_a_union_in_and_or_calls_len_of_a_subclass() {
    same_as_cpython(
        "the_truth_of_a_union_in_and_or_calls_len_of_a_subclass",
        indoc! {"
            class Base:
                pass

            class Vazia(Base):
                def __len__(self) -> int:
                    print('len')
                    return 0

            def ou(x: int | Base) -> int | Base:
                return x or 7

            def e(x: int | Base) -> bool:
                if x and True:
                    return True
                return False

            print(ou(0), ou(3), isinstance(ou(Vazia()), int), isinstance(ou(Base()), Base))
            print(e(0), e(3), e(Vazia()), e(Base()))
        "},
    );
}

#[test]
fn the_arithmetic_of_int_or_float_follows_python() {
    same_as_cpython(
        "the_arithmetic_of_int_or_float_follows_python",
        indoc! {"
            def f(x: int | float, y: int | float) -> None:
                print(x ** 2, x ** -1, -x, +x, -y, +y, x == y, x != 3)
                print(f'{x}', str(y))


            f(3, 2)
            f(3, 2.5)
            f(2.5, 4)
            f(-7, 2)
            f(-7.5, -2)
            f(-0.0, 1)
        "},
    );
}

#[test]
fn a_division_by_zero_of_int_or_float_raises_as_python() {
    same_as_cpython(
        "a_division_by_zero_of_int_or_float_raises_as_python",
        indoc! {"
            def f(x: int | float, y: int) -> None:
                print(x ** y)


            f(0, -1)
        "},
    );
}

#[test]
fn an_operator_on_a_union_of_a_str_and_a_number_follows_the_type_of_its_value() {
    same_as_cpython(
        "an_operator_on_a_union_of_a_str_and_a_number_follows_the_type_of_its_value",
        indoc! {"
            def f(x: int | str) -> int | str:
                return x * 2


            def g(x: int | str, y: int) -> int | str:
                return y * x


            def h(x: str | float) -> str | float:
                return x * 2


            print(f(3), f('ab'), g(2, 3), g('x', 3), h('a'), h(1.5))
        "},
    );
}

#[test]
fn abs_float_int_and_round_of_int_or_float_follow_python() {
    same_as_cpython(
        "abs_float_int_and_round_of_int_or_float_follow_python",
        indoc! {"
            def f(x: int | float) -> None:
                print(abs(x), float(x), int(x), round(x), round(x, 1), round(x, -1))


            f(3)
            f(-17)
            f(2.5)
            f(-3.75)
            f(-0.0)
            f(1e9)
        "},
    );
}

#[test]
fn int_and_round_of_an_infinite_float_in_a_union_raise_as_python() {
    for (i, call) in ["int(x)", "round(x)"].into_iter().enumerate() {
        same_as_cpython(
            &format!("int_and_round_of_an_infinite_float_in_a_union_raise_as_python_{i}"),
            &formatdoc! {"
                def f(x: int | float) -> None:
                    print({call})


                f(1e308 * 10.0)
            "},
        );
    }
}

#[test]
fn a_dict_or_a_set_in_a_union_prints_and_compares_as_python() {
    same_as_cpython(
        "a_dict_or_a_set_in_a_union_prints_and_compares_as_python",
        indoc! {"
            def f(n: int) -> int | dict[str, int]:
                if n == 0:
                    return 0
                return {'a': n}


            def g(n: int) -> str | set[int]:
                if n == 0:
                    return 'z'
                return {n, n + 1}


            print(f(0), f(2), str(f(3)), repr(f(4)))
            print(f(2) == {'a': 2}, f(2) == f(2), f(2) == f(3), f(0) == f(2))
            print(g(0), g(3), g(3) == {3, 4}, g(0) == g(3))
        "},
    );
}

/// A function of the program may write an object of a copy of the prelude
/// that the lowering makes after the function.
#[test]
fn an_object_writes_a_list_dict_or_set_of_a_later_type() {
    same_as_cpython(
        "an_object_writes_a_list_dict_or_set_of_a_later_type",
        indoc! {"
            def f(x: object) -> None:
                print(x, str(x), repr(x), f'{x}', x == x)


            def g() -> None:
                f([1.5])
                f({'a': [2.5]})
                f({3})
                f([[True]])


            f(1)
            g()
        "},
    );
}

/// A function in an object or a union is equal to itself alone, as in
/// CPython, and keeps its type through a test of the other types.
#[test]
fn a_function_in_an_object_or_a_union_compares_by_identity() {
    same_as_cpython(
        "a_function_in_an_object_or_a_union_compares_by_identity",
        indoc! {"
            from typing import Callable


            def inc(x: int) -> int:
                return x + 1


            def dec(x: int) -> int:
                return x - 1


            def pick(b: bool) -> object:
                if b:
                    return inc
                return 1


            def either(b: bool) -> int | Callable[[int], int]:
                if b:
                    return dec
                return 5


            print(pick(True) == inc, pick(True) == dec, pick(False) == inc, pick(True) != inc)
            for b in [True, False]:
                f = either(b)
                if isinstance(f, int):
                    print('int', f)
                else:
                    print(f(10), f == dec)
            if pick(True):
                print('true')
        "},
    );
}

/// CPython writes a function with its address, and spython stops there.
#[test]
fn the_print_of_a_function_in_an_object_stops_the_program() {
    let name = "the_print_of_a_function_in_an_object_stops_the_program";
    let output = run(
        name,
        indoc! {"
            def inc(x: int) -> int:
                return x + 1


            def show(x: object) -> None:
                print(x)


            show(1)
            show(inc)
        "},
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "1\n");
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        formatdoc! {"
            Traceback (most recent call last):
              File \"{file}\", line 10, in <module>
                show(inc)
                ~~~~^^^^^
              File \"{file}\", line 6, in show
                print(x)
                ~~~~~^^^
            spython: a function has no str, because spython gives it no address
        ", file = path(name, "py").display()}
    );
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn a_method_of_a_union_calls_the_method_of_the_type_of_its_value() {
    same_as_cpython(
        "a_method_of_a_union_calls_the_method_of_the_type_of_its_value",
        indoc! {"
            class A:
                def name(self, n: int, sep: str) -> str:
                    return 'A' + sep + str(n)


            class B:
                def name(self, n: int, sep: str) -> str:
                    return 'B' + sep + str(n * 2)


            class C(B):
                def name(self, n: int, sep: str) -> str:
                    return 'C' + sep + str(n * 3)


            def log(s: str) -> int:
                print('arg', s)
                return len(s)


            def f(x: A | B) -> str:
                return x.name(log('ab'), ':')


            def g(x: A | B | str) -> str:
                if isinstance(x, str):
                    return x
                return x.name(1, sep='/')


            def h(x: str | A) -> str:
                return x.upper() if isinstance(x, str) else x.name(0, '')


            print(f(A()), f(B()), f(C()))
            print(g(A()), g(C()), g('s'))
            print(h('a'), h(A()))
        "},
    );
}

#[test]
fn a_method_of_a_union_gives_a_result_of_the_union_of_its_results() {
    same_as_cpython(
        "a_method_of_a_union_gives_a_result_of_the_union_of_its_results",
        indoc! {"
            class A:
                def v(self) -> int:
                    return 1


            class B:
                def v(self) -> str:
                    return 'b'


            class D:
                def v(self) -> float:
                    return 2.5


            def f(x: A | B | D) -> int | str | float:
                return x.v()


            def w(x: str | list[str]) -> int:
                return x.index('a')


            for x in [A(), B(), D()]:
                print(f(x))
            print(w('ba'), w(['b', 'a']))
        "},
    );
}

#[test]
fn a_field_of_a_union_is_the_field_of_the_class_of_its_value() {
    same_as_cpython(
        "a_field_of_a_union_is_the_field_of_the_class_of_its_value",
        indoc! {"
            class A:
                x: int
                y: int | None

                def __init__(self, x: int) -> None:
                    self.x = x
                    self.y = None if x > 1 else x


            class B:
                x: str
                y: int | None

                def __init__(self, x: str) -> None:
                    self.x = x
                    self.y = 7


            class C(A):
                z: int

                def __init__(self) -> None:
                    super().__init__(5)
                    self.z = 0


            def f(a: A | B) -> str:
                return str(a.x)


            def g(a: A | B) -> int:
                if a.y is not None:
                    return a.y + 1
                return -1


            def h(a: A | B) -> int | str:
                return a.x


            for v in [A(1), A(2), B('b'), C()]:
                print(f(v), g(v), h(v))
        "},
    );
}

#[test]
fn a_chain_of_orders_of_a_union_with_an_object_follows_the_types_of_its_values() {
    same_as_cpython(
        "a_chain_of_orders_of_a_union_with_an_object_follows_the_types_of_its_values",
        indoc! {"
            class A:
                v: int

                def __init__(self, v: int) -> None:
                    self.v = v

                def __lt__(self, other: 'A | B') -> bool:
                    print('A <', self.v, other.v)
                    return self.v < other.v


            class B:
                v: int

                def __init__(self, v: int) -> None:
                    self.v = v

                def __lt__(self, other: 'A | B') -> bool:
                    print('B <', self.v, other.v)
                    return self.v < other.v

                def __eq__(self, other: object) -> bool:
                    print('B ==')
                    return isinstance(other, B) and other.v == self.v


            def log(x: A | B) -> A | B:
                print('operand', x.v)
                return x


            def f(a: A | B, b: A | B, c: A | B) -> None:
                print(log(a) < log(b) < log(c))
                print(a < b == c, a == b < c)


            def g(n: int | str, m: int | str, a: A | B) -> None:
                print(n == m != m, a < a < a < a)


            f(A(1), B(2), A(3))
            f(B(3), A(2), A(3))
            f(A(1), B(2), B(2))
            g(1, 2, A(1))
            g('a', 'a', B(2))
        "},
    );
}

#[test]
fn an_operator_on_an_object_or_none_follows_the_type_of_its_value() {
    same_as_cpython(
        "an_operator_on_an_object_or_none_follows_the_type_of_its_value",
        indoc! {"
            class A:
                v: int

                def __init__(self, v: int) -> None:
                    self.v = v

                def __lt__(self, other: 'A | B | None') -> bool:
                    print('A <')
                    return other is None or self.v < other.v

                def __gt__(self, other: 'A | B | None') -> bool:
                    print('A >')
                    return other is not None and self.v > other.v


            class B:
                v: int

                def __init__(self, v: int) -> None:
                    self.v = v

                def __radd__(self, other: A | None) -> int:
                    return -1 if other is None else other.v + self.v

                def __lt__(self, other: 'A | B | None') -> bool:
                    print('B <')
                    return other is None or self.v < other.v

                def __gt__(self, other: 'A | B | None') -> bool:
                    print('B >')
                    return other is not None and self.v > other.v


            def none() -> None:
                print('none')


            def f(a: A | None) -> None:
                print(a + B(2), a < B(1), a > B(1))
                print(none() + B(3), none() < B(3))


            def g(a: A | B, b: A | B | None, c: A | B) -> None:
                print(a < b < c, b < c, c > b)


            f(A(3))
            f(None)
            g(A(1), B(2), A(3))
            g(A(1), None, B(3))
            g(B(5), None, B(3))
        "},
    );
}

#[test]
fn an_operator_on_a_union_with_an_object_follows_the_types_of_its_values() {
    same_as_cpython(
        "an_operator_on_a_union_with_an_object_follows_the_types_of_its_values",
        indoc! {"
            class V:
                x: int

                def __init__(self, x: int) -> None:
                    self.x = x

                def __add__(self, other: 'V | int') -> 'V':
                    return V(self.x + (other if isinstance(other, int) else other.x))

                def __radd__(self, other: 'V | int') -> 'V':
                    return V((other if isinstance(other, int) else other.x) * 10 + self.x)

                def __str__(self) -> str:
                    return 'V(' + str(self.x) + ')'


            class W(V):
                def __radd__(self, other: 'V | int') -> 'V':
                    return V(-1 if isinstance(other, int) else -other.x)


            def f(a: V | int, b: V | int) -> V | int:
                return a + b


            def g(a: V | float, b: int) -> V | float:
                return a + b


            for a in [V(1), 2, W(3)]:
                for b in [V(4), 5, W(6)]:
                    print(a, '+', b, '=', f(a, b))
            print(g(V(1), 2), g(1.5, 2))
        "},
    );
}

#[test]
fn an_operator_on_a_union_of_classes_calls_the_method_of_each_class() {
    same_as_cpython(
        "an_operator_on_a_union_of_classes_calls_the_method_of_each_class",
        indoc! {"
            class A:
                def __add__(self, other: int) -> int:
                    return 1 + other


            class B:
                def __add__(self, other: int) -> int:
                    return 2 + other


            def f(a: A | B) -> int:
                return a + 10


            print(f(A()), f(B()))
        "},
    );
}

#[test]
fn an_order_of_a_union_with_an_object_calls_the_method_of_its_class() {
    same_as_cpython(
        "an_order_of_a_union_with_an_object_calls_the_method_of_its_class",
        indoc! {"
            class A:
                x: int

                def __init__(self, x: int) -> None:
                    self.x = x

                def __lt__(self, other: 'A | B | int') -> bool:
                    print('A.lt')
                    return self.x < (other if isinstance(other, int) else other.x)

                def __gt__(self, other: 'A | B | int') -> bool:
                    print('A.gt')
                    return self.x > (other if isinstance(other, int) else other.x)


            class B:
                x: int

                def __init__(self, x: int) -> None:
                    self.x = x

                def __lt__(self, other: 'A | B | int') -> bool:
                    print('B.lt')
                    return self.x > (other if isinstance(other, int) else other.x)

                def __gt__(self, other: 'A | B | int') -> bool:
                    print('B.gt')
                    return False


            class C(A):
                def __gt__(self, other: 'A | B | int') -> bool:
                    print('C.gt')
                    return True


            def f(a: A | B, b: A | B) -> bool:
                return a < b


            def g(a: A | int, b: A | int) -> bool:
                return a < b


            print(f(A(1), B(2)), f(B(1), A(2)), f(A(1), C(0)))
            print(g(1, 2), g(A(1), 2), g(2, A(1)), g(A(3), C(1)))
        "},
    );
}

#[test]
fn a_unary_operator_on_a_union_with_an_object_follows_the_types_of_its_values() {
    same_as_cpython(
        "a_unary_operator_on_a_union_with_an_object_follows_the_types_of_its_values",
        indoc! {"
            class P:
                def __neg__(self) -> int:
                    return 1


            class Q:
                def __neg__(self) -> str:
                    return 'q'


            def f(x: P | int) -> int:
                return -x


            def g(x: P | Q | float) -> int | str | float:
                return -x


            print(f(P()), f(5), g(P()), g(Q()), g(2.5))
        "},
    );
}

#[test]
fn an_augmented_assignment_on_a_union_follows_the_types_of_its_values() {
    same_as_cpython(
        "an_augmented_assignment_on_a_union_follows_the_types_of_its_values",
        indoc! {"
            class A:
                x: int

                def __init__(self, x: int) -> None:
                    self.x = x

                def __iadd__(self, o: 'A | int') -> 'A':
                    self.x += o if isinstance(o, int) else o.x
                    return self

                def __add__(self, o: 'A | int') -> 'A':
                    return A(self.x + (o if isinstance(o, int) else o.x))


            class B:
                x: int

                def __init__(self, x: int) -> None:
                    self.x = x

                def __add__(self, o: int) -> 'B':
                    return B(self.x + o)


            class H:
                v: A | B
                n: int | str

                def __init__(self, v: A | B, n: int | str) -> None:
                    self.v = v
                    self.n = n


            def f(a: A | B) -> int:
                a += 1
                return a.x


            def g(a: A, u: A | int) -> int:
                a = a + u
                a += u
                return a.x


            def h(x: int | str) -> int | str:
                x *= 2
                return x


            k = H(B(1), 'ab')
            k.v += 5
            k.n *= 3
            print(f(A(1)), f(B(1)), g(A(1), 2), g(A(1), A(10)), h(3), h('z'), k.v.x, k.n)
        "},
    );
}

#[test]
fn len_of_a_union_is_len_of_the_type_of_its_value() {
    same_as_cpython(
        "len_of_a_union_is_len_of_the_type_of_its_value",
        indoc! {"
            class A:
                def __len__(self) -> int:
                    return 3


            class B(A):
                def __len__(self) -> int:
                    return 4


            def f(x: A | str) -> int:
                return len(x)


            def g(x: str | list[int] | dict[str, int]) -> int:
                return len(x)


            print(f(A()), f(B()), f('ab'), g('abc'), g([1]), g({'a': 1}))
        "},
    );
}

#[test]
fn a_subscript_of_a_union_is_the_subscript_of_the_type_of_its_value() {
    same_as_cpython(
        "a_subscript_of_a_union_is_the_subscript_of_the_type_of_its_value",
        indoc! {"
            class A:
                def __getitem__(self, i: int) -> str:
                    return 'a' * i


            def f(x: str | list[str]) -> str:
                return x[0]


            def g(x: A | str) -> str:
                return x[2]


            def h(x: str | list[int]) -> int | str:
                return x[-1]


            def m(x: list[int] | dict[int, str], i: int) -> int | str:
                return x[i]


            def n(x: str | list[str]) -> str | list[str]:
                return x[1:]


            print(f('ab'), f(['c']), g(A()), g('xyz'), h('pq'), h([1, 2]))
            print(m([5, 6], 1), m({1: 'one'}, 1), n('abc'), n(['a', 'b']))
            print(f(''))
        "},
    );
}

#[test]
fn in_a_union_is_in_the_type_of_its_value() {
    same_as_cpython(
        "in_a_union_is_in_the_type_of_its_value",
        indoc! {"
            class A:
                def __contains__(self, x: str) -> bool:
                    print('A.contains', x)
                    return x == 'z'


            def f(x: str | list[str]) -> bool:
                return 'a' in x


            def g(x: A | str, y: str) -> bool:
                return y not in x


            def h(x: dict[str, int] | set[str] | list[str]) -> bool:
                return 'k' in x


            print(f('ab'), f(['c']), g(A(), 'z'), g('xyz', 'q'), h({'k': 1}), h({'j'}), h(['a', 'k']))
        "},
    );
}

#[test]
fn a_union_of_tuples_reads_the_items_of_its_value() {
    same_as_cpython(
        "a_union_of_tuples_reads_the_items_of_its_value",
        indoc! {"
            def f(x: tuple[str, int] | tuple[str, int, str]) -> None:
                print(len(x), x[0].upper(), x[1] + 1, x[-1], x[0:1], x[:2], x[1:], x[:])
                for y in x:
                    print(y)
                a, b, *c = x
                print(a, b, c, x == ('a', 1), x * 2, x + (1,), ('a', 5) < x)
                print('a' in x, 1 in x, list(x), x.count('a'), x.index(1), tuple(x), [y for y in x], set(x) == {1})
                if len(x) == 3:
                    print(x[2].upper())
                    p, q, r = x
                    print(p + r, q + 1)
                else:
                    p, q = x
                    print(p, q + 1)
                if x:
                    print('full', str(x), repr(x), f'{x}')
                i = int(input_())
                print(x[i])
                try:
                    print(x[i + 2])
                except IndexError as e:
                    print(e)
            def input_() -> str:
                return '1'
            f(('a', 1)); f(('b', True, 'c'))
        "},
    );
}

#[test]
fn a_union_of_a_list_and_tuples_takes_each_type_apart() {
    same_as_cpython(
        "a_union_of_a_list_and_tuples_takes_each_type_apart",
        indoc! {"
            def f(x: str | list[int] | tuple[int, ...] | tuple[str, int]) -> None:
                print(len(x), x[0], x[0:1], list(x), sorted(str(y) for y in x), tuple(x))
                for y in x:
                    print(y)
                for i, y in enumerate(x):
                    print(i, y)
                a, b = x
                print(a, b)
                a, *c = x
                print(a, c)
            f('ab'); f([1, 2]); f((3, 4)); f(('c', 5)); f((True, False))
        "},
    );
}

#[test]
fn a_named_tuple_in_a_union_of_tuples_keeps_its_class() {
    same_as_cpython(
        "a_named_tuple_in_a_union_of_tuples_keeps_its_class",
        indoc! {"
            from typing import NamedTuple
            class P(NamedTuple):
                x: int
                y: int
            class Q(NamedTuple):
                x: str
                z: int
                w: str
            def f(x: tuple[int, int] | tuple[str, int, str] | int) -> None:
                if isinstance(x, tuple):
                    print(len(x), x[0], x[:1], x[0:], x + (1,), x * 1, list(x), x)
                    for y in x:
                        print(y)
                    a, b, *c = x
                    print(a, b, c, 1 in x)
                    if len(x) == 2:
                        print(x[1])
                        d, e = x
                        print(d + e)
                print(x)
            f((1, 2)); f(P(1, 2)); f(Q('a', 1, 'b')); f(3)
        "},
    );
}

#[test]
fn a_union_of_named_tuples_reads_the_items_of_its_value() {
    same_as_cpython(
        "a_union_of_named_tuples_reads_the_items_of_its_value",
        indoc! {"
            from typing import NamedTuple
            class P(NamedTuple):
                x: int
                y: int
            class Q(NamedTuple):
                x: str
                z: int
                w: str
            def g(x: P | Q) -> None:
                print(x.x, x[0], len(x), x)
                for y in x:
                    print(y)
            def h(x: P | tuple[str, int, str]) -> None:
                print(x[0], len(x), x, x[1:])
                for y in x:
                    print(y)
                if isinstance(x, P):
                    print(x.y)
            g(P(1, 2)); g(Q('a', 2, 'b')); h(P(1, 2)); h(Q('a', 2, 'b')); h(('a', 2, 'b'))
        "},
    );
}

#[test]
fn a_method_of_an_operand_gets_the_tuple_of_a_union() {
    same_as_cpython(
        "a_method_of_an_operand_gets_the_tuple_of_a_union",
        indoc! {"
            from typing import NamedTuple
            class P(NamedTuple):
                x: int
                y: str
            class C:
                def __radd__(self, o: object) -> str:
                    return 'r' + str(o)
            def f(x: tuple[int] | tuple[int, str]) -> None:
                print(x + C())
            f(P(1, 'a')); f((2,)); f((True, 'b'))
        "},
    );
}

#[test]
fn an_item_of_a_union_of_tuples_has_the_type_of_the_checker() {
    same_as_cpython(
        "an_item_of_a_union_of_tuples_has_the_type_of_the_checker",
        indoc! {"
            type S = tuple[str, tuple[int, int]] | tuple[str, tuple[int, int], list[str]]
            def f(xs: list[S]) -> None:
                for x in xs:
                    n, (a, b) = x[0], x[1]
                    print(n, a + b, x[1][0] + 1)
                    if len(x) == 3:
                        x[2].append('z')
                        print(x[2])
                        for q in x[2]:
                            print(q)
            l = ['a']
            f([('a', (1, 2)), ('b', (3, 4), l)])
            print(l)
        "},
    );
}

#[test]
fn a_rule_of_a_lexer_is_a_union_of_tuples_and_a_class() {
    same_as_cpython(
        "a_rule_of_a_lexer_is_a_union_of_tuples_and_a_class",
        indoc! {"
            from typing import final
            @final
            class Inc:
                pass
            type W = str | tuple[str, ...]
            type R = tuple[W, int] | tuple[W, int, str | tuple[str, ...]] | Inc
            def f(rules: list[R]) -> None:
                for rule in rules:
                    if isinstance(rule, tuple) and isinstance(rule[0], str):
                        print(rule[0].upper(), rule[1:])
                    if isinstance(rule, tuple) and rule[1] == 2:
                        print('two', rule)
                        if len(rule) == 3:
                            n = rule[2]
                            if isinstance(n, tuple):
                                for s in n:
                                    print(s)
                            else:
                                print(n)
            f([('a', 1), (('b', 'c'), 2), ('d', 2, 'e'), ('f', 2, ('g', 'h')), Inc()])
        "},
    );
}

#[test]
fn a_for_over_a_union_takes_the_items_of_the_type_of_its_value() {
    same_as_cpython(
        "a_for_over_a_union_takes_the_items_of_the_type_of_its_value",
        indoc! {"
            def f(x: str | list[str]) -> str:
                r = ''
                for c in x:
                    r = r + c + '.'
                return r


            def g(x: list[int] | set[int]) -> int:
                t = 0
                for n in x:
                    if n < 0:
                        break
                    t += n
                else:
                    t += 100
                return t


            def h(x: str | list[int]) -> list[int | str]:
                out: list[int | str] = []
                for v in x:
                    out.append(v)
                return out


            def k(x: list[tuple[int, str]] | dict[int, str]) -> str:
                r = ''
                for p in x:
                    r += str(p)
                return r


            print(f('ab'), f(['c', 'd']), g([1, 2]), g({4}), g([-1, 5]))
            print(h('xy'), h([1, 2]), k([(1, 'a')]), k({2: 'b'}))
        "},
    );
}

#[test]
fn an_assignment_to_a_field_of_a_union_sets_the_field_of_the_class_of_its_value() {
    same_as_cpython(
        "an_assignment_to_a_field_of_a_union_sets_the_field_of_the_class_of_its_value",
        indoc! {"
            class A:
                x: int
                y: int | None

                def __init__(self) -> None:
                    self.x = 0
                    self.y = None


            class B:
                x: int
                y: int | None

                def __init__(self) -> None:
                    self.x = 1
                    self.y = 2


            class C(A):
                pass


            def log(s: str) -> int:
                print('value', s)
                return len(s)


            def obj(a: A | B) -> A | B:
                print('object')
                return a


            def f(a: A | B) -> int:
                obj(a).x = log('abc')
                a.y = None
                return a.x


            def g(a: A | C) -> int:
                a.x = 7
                return a.x


            print(f(A()), f(B()), f(C()), g(A()), g(C()))
        "},
    );
}

#[test]
fn an_augmented_assignment_to_a_field_of_a_union_updates_the_field_of_its_class() {
    same_as_cpython(
        "an_augmented_assignment_to_a_field_of_a_union_updates_the_field_of_its_class",
        indoc! {"
            class A:
                x: int
                ys: list[int]

                def __init__(self) -> None:
                    self.x = 1
                    self.ys = [1]


            class B:
                x: int
                ys: list[int]

                def __init__(self) -> None:
                    self.x = 10
                    self.ys = [0]


            class C(A):
                pass


            def obj(a: A | B) -> A | B:
                print('object')
                return a


            def log(n: int) -> int:
                print('value', n)
                return n


            def f(a: A | B) -> None:
                obj(a).x += log(5)
                a.ys += [a.x]
                print(a.x, a.ys)


            f(A())
            f(B())
            f(C())
        "},
    );
}

#[test]
fn a_builtin_that_consumes_a_union_follows_the_type_of_its_value() {
    same_as_cpython(
        "a_builtin_that_consumes_a_union_follows_the_type_of_its_value",
        indoc! {"
            def log(x: list[int] | list[float]) -> list[int] | list[float]:
                print('argument')
                return x


            def f(x: list[int] | list[float]) -> None:
                print(sum(log(x)), min(log(x)), max(x), any(x), all(x))


            def g(x: list[str] | list[bool]) -> None:
                print(min(x), max(x), any(x), all(x))
                for i, v in enumerate(x):
                    print(i, v)


            def h(x: list[int] | set[int]) -> None:
                s = set(x)
                t = frozenset(x)
                print(len(s), 3 in s, len(t), 1 in t)


            f([3, 1, 2])
            f([0.5, 2.5])
            f([0.0])
            g(['b', 'a'])
            g([True, False])
            h([3, 1, 3])
            h({5})
        "},
    );
}

#[test]
fn an_unpacking_of_a_union_follows_the_type_of_its_value() {
    same_as_cpython(
        "an_unpacking_of_a_union_follows_the_type_of_its_value",
        indoc! {"
            def f(x: list[int] | list[str]) -> None:
                a, b = x
                print(a, b)


            def g(x: list[int] | str) -> None:
                a, b, c = x
                print(a, c)


            def h(x: list[int] | list[bool]) -> None:
                [a, b] = x
                print(a, b)


            def i(x: str | list[str] | tuple[str, str]) -> None:
                a, *b = x
                print(a, b)
                a, c = x
                print(a, c)


            i('ab')
            i(['c', 'd'])
            i(('e', 'f'))
            f([1, 2])
            f(['a', 'b'])
            g([1, 2, 3])
            g('xyz')
            h([1, 2])
            h([True, True])
            f(['a'])
        "},
    );
}

/// Each target takes the value apart by its type, as a single target does.
#[test]
fn each_target_of_a_chained_assignment_unpacks_a_union() {
    same_as_cpython(
        "each_target_of_a_chained_assignment_unpacks_a_union",
        indoc! {"
            from typing import NamedTuple


            class P(NamedTuple):
                x: int
                y: int


            def f(x: list[int] | tuple[int, int]) -> None:
                (a, b) = c = x
                print(a, b, c)
                d = [e, *g] = x
                print(d, e, g)
                (h, i) = [j, k] = x
                print(h, i, j, k)


            def g(x: str | list[str]) -> None:
                c = (a, b) = x
                print(a, b, c)


            f([1, 2])
            f((3, 4))
            f(P(5, 6))
            g('ab')
            g(['d', 'e'])
            try:
                f([1, 2, 3])
            except ValueError as e:
                print(e)
        "},
    );
}

#[test]
fn a_none_operand_of_a_split_on_a_union_runs_once() {
    same_as_cpython(
        "a_none_operand_of_a_split_on_a_union_runs_once",
        indoc! {"
            class B:
                v: int

                def __init__(self, v: int) -> None:
                    self.v = v

                def __radd__(self, other: 'B | C | None') -> int:
                    return self.v + 1

                def __gt__(self, other: 'B | C | None') -> bool:
                    return True


            class C:
                v: int

                def __init__(self, v: int) -> None:
                    self.v = v

                def __radd__(self, other: 'B | C | None') -> int:
                    return self.v + 2

                def __gt__(self, other: 'B | C | None') -> bool:
                    return False


            def none() -> None:
                print('none')


            def f(x: B | C) -> None:
                print(None + x, none() + x, None < x, none() < x)


            def g(x: list[int | None] | set[int | None]) -> None:
                print(None in x, none() in x)


            f(B(1))
            f(C(1))
            g([1, None])
            g({1})
        "},
    );
}

#[test]
fn a_method_without_a_result_on_a_union_calls_the_method_of_its_type() {
    same_as_cpython(
        "a_method_without_a_result_on_a_union_calls_the_method_of_its_type",
        indoc! {"
            class A:
                n: int

                def __init__(self) -> None:
                    self.n = 0

                def bump(self) -> None:
                    self.n += 1


            class B:
                n: int

                def __init__(self) -> None:
                    self.n = 10

                def bump(self) -> None:
                    self.n += 2


            def f(x: A | B) -> None:
                x.bump()
                print(x.n)


            def g(x: list[int] | list[str]) -> None:
                x.clear()
                print(x)


            f(A())
            f(B())
            g([1])
            g(['a'])
        "},
    );
}

#[test]
fn an_operator_without_a_result_on_a_union_calls_the_method_of_its_type() {
    same_as_cpython(
        "an_operator_without_a_result_on_a_union_calls_the_method_of_its_type",
        indoc! {"
            class A:
                def __add__(self, other: int) -> None:
                    print('A +', other)

                def __neg__(self) -> None:
                    print('-A')

                def __getitem__(self, i: int) -> None:
                    print('A[]', i)

            class B:
                def __add__(self, other: int) -> None:
                    print('B +', other)

                def __neg__(self) -> None:
                    print('-B')

                def __getitem__(self, i: int) -> None:
                    print('B[]', i)

            def f(x: A | B) -> None:
                print(x + 1)
                print(-x)
                print(x[2])

            f(A())
            f(B())
        "},
    );
}

#[test]
fn the_arguments_of_a_method_and_an_index_on_a_union_run_once() {
    same_as_cpython(
        "the_arguments_of_a_method_and_an_index_on_a_union_run_once",
        indoc! {"
            class A:
                def f(self, n: int) -> int:
                    return n + 1

                def __getitem__(self, i: int) -> int:
                    return i * 10

            class B:
                def f(self, n: int) -> int:
                    return n + 2

                def __getitem__(self, i: int) -> int:
                    return i * 20

            def show(n: int) -> int:
                print('show', n)
                return n

            def g(x: A | B, y: A | B, s: str | list[str]) -> None:
                print(x.f(y.f(show(1))))
                print(x[y[show(2)]])
                print(x.f(n=show(3)))
                print(s[show(0) : show(2)])

            g(A(), B(), 'abc')
            g(B(), A(), ['a', 'b', 'c'])
        "},
    );
}

/// The split by type holds the arguments that run code before it, and also
/// the names before them, which that code may change.
#[test]
fn an_argument_of_a_method_of_a_union_reads_its_name_in_order() {
    succeeds_as_cpython(
        "an_argument_of_a_method_of_a_union_reads_its_name_in_order",
        indoc! {"
            from typing import Callable


            class A:
                def m(self, x: int, y: int) -> int:
                    return x * 100 + y

                def call(self, f: Callable[[int], int], y: int) -> int:
                    return f(y)


            class B:
                def m(self, x: int, y: int) -> int:
                    return x * 10 + y

                def call(self, f: Callable[[int], int], y: int) -> int:
                    return f(y) * 2


            g = 1


            def bump() -> int:
                global g
                g += 5
                return g


            def double(x: int) -> int:
                return x * 2


            def show(p: A | B, n: int) -> None:
                first = n
                print(p.m(n, (n := 7)), n)
                n = first
                print(p.m(x=n, y=(n := 9)), p.m(y=n, x=(n := 3)))
                print(p.m(g, bump()), p.m(bump(), g))
                print(p.call(double, (n := n + 1)), p.call(abs, (n := -4)))
                print(p.call(lambda k: k + n, (n := 7)))
                print([p.m(k, (n := k)) for k in range(3)])

                def inner() -> int:
                    m = n + 1
                    return p.m(m, (m := n + 2)) + p.m(n, m + bump())

                print(inner(), inner())

                def triple(x: int) -> int:
                    return x * 3

                print(p.call(triple, (n := 5)), p.call(triple, triple(n)))


            def receiver(p: A | B, q: A, n: int) -> int:
                return p.m(n, (p := q).m(1, 1))


            def find(s: str | A, n: int) -> None:
                if not isinstance(s, A):
                    print(s.find('b', n, (n := 3)))


            show(A(), 1)
            show(B(), 1)
            print(receiver(B(), A(), 2))
            find('abab', 1)
        "},
    );
}

#[test]
fn a_slice_of_a_union_reads_its_names_in_order() {
    succeeds_as_cpython(
        "a_slice_of_a_union_reads_its_names_in_order",
        indoc! {"
            def items(p: list[int] | tuple[int, ...], n: int) -> list[int]:
                return list(p[n:(n := 3)]) + list(p[n - 3 : n : (n := 2)])


            def item(p: dict[int, int] | list[int], n: int) -> int:
                return p[(n := 1)] + p[n]


            print(items([1, 2, 3, 4], 1), items((1, 2, 3, 4), 1))
            print(item({1: 5}, 0), item([1, 2], 0))
        "},
    );
}

#[test]
fn a_bool_in_a_union_is_an_int_after_isinstance() {
    same_as_cpython(
        "a_bool_in_a_union_is_an_int_after_isinstance",
        indoc! {"
            def f(x: int | bool | str) -> int:
                if isinstance(x, int):
                    return x + 1
                return 0


            print(f(True), f(False), f(2), f('a'))
        "},
    );
}

#[test]
fn a_union_of_int_and_bool_is_an_index_and_a_count() {
    same_as_cpython(
        "a_union_of_int_and_bool_is_an_index_and_a_count",
        indoc! {"
            def show(xs: list[str], s: str, i: int | bool) -> None:
                print(xs[i], s[i], s[i:], [k for k in range(i)])


            show(['a', 'b', 'c'], 'xyz', True)
            show(['a', 'b', 'c'], 'xyz', 2)
            show(['a', 'b', 'c'], 'xyz', False)
        "},
    );
}

#[test]
fn an_operator_on_a_union_of_numbers_runs_on_the_class_of_each_value() {
    same_as_cpython(
        "an_operator_on_a_union_of_numbers_runs_on_the_class_of_each_value",
        indoc! {"
            def show(a: int | bool, b: int | bool, x: int | float) -> None:
                print(a & b, a | b, a ^ b, a + b, -a, 'ab' * a)
                print(x + a, x * 2, x / 2, x // 2, x % 3, -x, x < a, x == a)


            show(True, False, 3)
            show(True, True, 2.5)
            show(6, 3, -1.5)
        "},
    );
}

#[test]
fn a_builtin_of_numbers_takes_a_union_of_int_and_bool() {
    same_as_cpython(
        "a_builtin_of_numbers_takes_a_union_of_int_and_bool",
        indoc! {"
            def show(n: int | bool) -> None:
                print(abs(n), float(n), int(n), round(n))


            show(True)
            show(-3)
        "},
    );
}

/// `int`, `float`, `abs` and `round` of a union that is not a union of
/// numbers take each type apart.
#[test]
fn int_float_abs_and_round_take_a_union_apart() {
    same_as_cpython(
        "int_float_abs_and_round_take_a_union_apart",
        indoc! {"
            OptionValue = str | int | bool | list[str] | list[int] | None


            class OptionError(Exception):
                pass


            class A:
                def __init__(self, n: int) -> None:
                    self.n = n

                def __int__(self) -> int:
                    return self.n * 10

                def __abs__(self) -> int:
                    return -self.n

                def __round__(self) -> str:
                    return f'round {self.n}'


            def get_int_opt(
                options: dict[str, OptionValue], optname: str, default: OptionValue = None
            ) -> int:
                string = options.get(optname, default)
                try:
                    if not isinstance(string, (str, int)):
                        raise TypeError()
                    return int(string)
                except TypeError:
                    raise OptionError(f'Invalid type {string!r} for option {optname}')
                except ValueError:
                    raise OptionError(f'Invalid value {string!r} for option {optname}')


            def pick(i: int) -> str | int:
                return [' 12 ', 7, True][i]


            def text_or_float(i: int) -> str | float:
                return ['3', 2.75, '1.5'][i]


            def a_or_int(i: int) -> A | int:
                return [A(4), -3][i]


            def a_or_str(i: int) -> A | str:
                return [A(4), '-8'][i]


            print([int(pick(i)) for i in range(3)])
            print(int(text_or_float(0)), int(text_or_float(1)))
            print(float(text_or_float(1)), float(text_or_float(2)))
            print(int(a_or_str(0)), int(a_or_str(1)))
            print(abs(a_or_int(0)), abs(a_or_int(1)))
            print(round(a_or_int(0)), round(a_or_int(1)))
            options: dict[str, OptionValue] = {'a': '5', 'b': 6, 'c': True, 'd': 'x', 'e': ['1']}
            print(get_int_opt(options, 'a'), get_int_opt(options, 'b'), get_int_opt(options, 'c'))
            print(get_int_opt(options, 'z', 9))
            for name in ['d', 'e']:
                try:
                    get_int_opt(options, name)
                except OptionError as e:
                    print(e)
        "},
    );
}

/// The `ValueError` of `int` of a `str` in a union has the traceback of
/// CPython.
#[test]
fn int_of_a_bad_str_in_a_union_raises_value_error() {
    same_as_cpython(
        "int_of_a_bad_str_in_a_union_raises_value_error",
        indoc! {"
            def pick(i: int) -> str | int:
                return ['x', 7][i]


            print(int(pick(1)))
            print(int(pick(0)))
        "},
    );
}
