//! The programs that a lint of style names, and that run at level 5 as in
//! CPython.

use indoc::indoc;

use super::{same_as_cpython, unsupported};

#[test]
fn a_comparison_with_none_by_eq_calls_the_method_of_the_class() {
    same_as_cpython(
        "a_comparison_with_none_by_eq_calls_the_method_of_the_class",
        indoc! {r#"
            class Always:
                def __eq__(self, other: object) -> bool:
                    print("eq", other)
                    return True


            class Never:
                def __ne__(self, other: object) -> bool:
                    print("ne", other)
                    return False


            def is_none(x: int | None) -> bool:
                return x == None


            print(is_none(None), is_none(0), None == None, None != None)
            print(Always() == None, None == Always(), Always() != None)
            print(Never() != None, None != Never(), Never() == None)
            print([1] == None, "" != None, (None,) == (None,), 0.0 == None)
            y: str | None = None if is_none(None) else "a"
            if y != None:
                print(y.upper())
        "#},
    );
}

#[test]
fn a_comparison_with_true_or_false_compares_the_numbers() {
    same_as_cpython(
        "a_comparison_with_true_or_false_compares_the_numbers",
        indoc! {"
            def show(a: int, x: float, b: bool, o: object) -> None:
                print(a == True, a != True, a == False, a != False)
                print(x == True, x != False, True == x)
                print(b == True, b != True, False == b)
                print(o == True, o != False)
                if a == True:
                    print(a, a + 1, repr(a))
                if a == False:
                    print(a, a - 1, repr(a))


            show(1, 1.0, True, 1)
            show(0, 0.0, False, 0.0)
            show(2, 0.5, True, 'a')
            n = 1
            while n == True:
                n = n + 1
            print(n)
        "},
    );
}

#[test]
fn the_not_of_in_and_of_is_negates_the_test() {
    same_as_cpython(
        "the_not_of_in_and_of_is_negates_the_test",
        indoc! {"
            class Bag:
                def __contains__(self, item: object) -> bool:
                    print('contains', item)
                    return item == 1


            def missing(x: int | None) -> bool:
                return not x is None


            print(not 1 in [1, 2], not 3 in {1: 2}, not 'a' in 'abc')
            print(not 1 in Bag(), not 2 in Bag())
            print(missing(1), missing(None))
        "},
    );
}

#[test]
fn a_first_parameter_of_any_name_is_the_receiver() {
    same_as_cpython(
        "a_first_parameter_of_any_name_is_the_receiver",
        indoc! {"
            from dataclasses import dataclass


            @dataclass
            class Ponto:
                x: int

                def __post_init__(this) -> None:
                    this.x += 1

                def __repr__(p) -> str:
                    return f'P({p.x})'

                @property
                def dobro(eu) -> int:
                    return eu.x * 2

                @classmethod
                def zero(klass) -> 'Ponto':
                    return klass(0)

                def soma(a, b: 'Ponto') -> 'Ponto':
                    return Ponto(a.x + b.x)


            p = Ponto(1)
            print(p, p.dobro, Ponto.zero(), p.soma(Ponto.zero()), Ponto.soma(p, p))
        "},
    );
}

#[test]
fn names_of_other_styles_run() {
    same_as_cpython(
        "names_of_other_styles_run",
        indoc! {"
            from enum import Enum, IntEnum, StrEnum


            class cor(Enum):
                azul = 1
                name = 2
                value = 3


            class Lado(IntEnum):
                bit_length = 4
                real = 5


            class Texto(StrEnum):
                upper = 'a'


            class My_Class:
                X: int = 1


            def Dobro(X: int) -> int:
                Y = X * 2
                for Item in range(3):
                    Y += Item
                My_Class = Y
                return My_Class


            print(cor.azul, cor['azul'], [c for c in cor], Dobro(2), My_Class().X)
            print(cor.azul.name, cor.azul.value, cor.name, cor.value)
            print(Lado.bit_length + 1, list(Lado), Texto.upper + 'b')
        "},
    );
}

#[test]
fn an_f_string_without_a_place_and_an_extra_pass_run() {
    same_as_cpython(
        "an_f_string_without_a_place_and_an_extra_pass_run",
        indoc! {r#"
            def f(x: str = f"a{{}}") -> str:
                f"not a docstring"
                pass
                return x
                pass


            class C:
                """The docstring."""

                pass
                x: int = 1
                pass


            def positive(n: int) -> bool:
                if n > 0:
                    return True
                else:
                    return False


            d = {f"k": 1}
            print(f(), f(f"" f"b"), d["k"], C().x, positive(1), positive(0))
        "#},
    );
}

/// The value of a member has to be a literal.
#[test]
fn an_f_string_as_the_value_of_a_member_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            from enum import Enum

            class C(Enum):
                A = f'a'
        "}),
        "a member of an Enum with this value"
    );
}
