//! The classes of `Enum`.

use indoc::{formatdoc, indoc};

use super::{
    run, same_as_cpython, same_as_cpython_314, stops_with_limit, succeeds_as_cpython, unsupported,
};

#[test]
fn an_enum_of_the_accepted_form_runs() {
    same_as_cpython(
        "an_enum_of_the_accepted_form_runs",
        indoc! {"
            import enum
            from enum import Enum, auto

            class Cor(Enum):
                \"\"\"As cores de um semáforo.\"\"\"

                VERDE = auto()
                AMARELO = -2
                VERMELHO = auto()

            class Vazio(enum.Enum):
                pass

            class Nome(Enum):
                ...
                A = 'a'
                B = 'b'

            class Seguinte(Enum):
                X = enum.auto()
                Y = enum.auto()

            class Desce(Enum):
                X = 5
                Y = 1
                Z = auto()

            print(Desce.Z.value)
        "},
    );
}

/// A member is a reference to a struct, which may be null for `None`.
#[test]
fn a_function_takes_and_gives_members() {
    same_as_cpython(
        "a_function_takes_and_gives_members",
        indoc! {"
            from enum import Enum

            class Cor(Enum):
                A = 1

            def f(c: Cor, d: Cor | None) -> Cor | None:
                if d is None:
                    return c
                if c and d:
                    return d
                return None

            print(1)
        "},
    );
}

/// The statement that has an annotation does not evaluate it.
#[test]
fn an_annotation_of_the_module_names_a_later_class() {
    same_as_cpython_314(
        "an_annotation_of_the_module_names_a_later_class",
        indoc! {"
            from enum import Enum

            def f(c: int | Cor = 1) -> Cor | None:
                return None if isinstance(c, int) else c

            x: Cor | None = f()
            y: Cor
            print(x)

            class Cor(Enum):
                A = 1

                def igual(self, outra: Cor) -> bool:
                    return self == outra

            print(f(Cor.A), Cor.A.igual(Cor.A))
        "},
    );
}

/// A function does not evaluate the annotation of an assignment, and an
/// annotation in quotes stays a `str`.
#[test]
fn an_annotation_that_does_not_run_takes_a_later_class() {
    same_as_cpython(
        "an_annotation_that_does_not_run_takes_a_later_class",
        indoc! {"
            from enum import Enum

            def f(c: 'Cor | None' = None) -> 'Cor | None':
                z: Cor | None = c
                return z

            x: 'Cor | None' = f()
            print(x is None)

            class Cor(Enum):
                A = 1

            print(f(Cor.A))
        "},
    );
}

/// Each member is one object, which `_start` makes before the program runs.
#[test]
fn a_member_is_a_global_of_the_module() {
    same_as_cpython(
        "a_member_is_a_global_of_the_module",
        indoc! {"
            from enum import Enum

            class Cor(Enum):
                A = 1
                B = 2

            class Nome(Enum):
                X = 'x'

            def f(c: Cor) -> Cor | None:
                if c:
                    return c
                return None

            x = Cor.A
            y: Nome | None = None
            print(f(x) is None, y is None, f(Cor.B) is not None, Nome.X is None)
        "},
    );
}

#[test]
fn a_member_has_a_name_and_a_value() {
    same_as_cpython(
        "a_member_has_a_name_and_a_value",
        indoc! {"
            from enum import Enum, auto

            class Cor(Enum):
                VERDE = auto()
                AMARELO = 5

            class Nome(Enum):
                X = 'xis'

            def nome(c: Cor) -> str:
                return c.name

            c = Cor.AMARELO
            print(nome(Cor.VERDE), Cor.VERDE.value, c.name, c.value + 1)
            print(Nome.X.value.upper(), Nome.X.name)
        "},
    );
}

/// A member is equal to itself alone. The checker proves the chain of the
/// `if` complete, so the variable has a value after it.
#[test]
fn a_member_is_equal_to_itself_alone() {
    same_as_cpython(
        "a_member_is_equal_to_itself_alone",
        indoc! {"
            from enum import Enum, auto

            class Sinal(Enum):
                VERDE = auto()
                AMARELO = auto()
                VERMELHO = auto()

            def proximo(s: Sinal) -> Sinal:
                if s == Sinal.VERDE:
                    p = Sinal.AMARELO
                elif s == Sinal.AMARELO:
                    p = Sinal.VERMELHO
                elif s == Sinal.VERMELHO:
                    p = Sinal.VERDE
                return p

            s = Sinal.VERDE
            print(proximo(s).name, proximo(proximo(s)).name, proximo(s) != s)
            x: Sinal | None = None
            print(x != Sinal.VERDE, s is Sinal.VERDE)
            print(s is not proximo(s), x is s, x is not None)
            print(Sinal.VERDE == Sinal.VERDE == s, s == s != proximo(s))
        "},
    );
}

/// `str` writes the class and the name of a member, and `repr` writes the
/// `repr` of the value too.
#[test]
fn a_member_has_a_str_and_a_repr() {
    same_as_cpython(
        "a_member_has_a_str_and_a_repr",
        indoc! {r#"
            from enum import Enum, auto

            class Cor(Enum):
                VERDE = auto()
                AMARELO = -3

            class Nome(Enum):
                X = "it's"
                Y = 'a\nb'

            def mostra(n: Nome | None) -> None:
                print(n)

            c = Cor.VERDE
            print(c, Cor.AMARELO, Nome.X)
            print(str(c), repr(c), repr(Cor.AMARELO), repr(Nome.X), repr(Nome.Y))
            print(f'{c} {c!r} {Nome.Y!r}')
            mostra(None)
            mostra(Nome.Y)
        "#},
    );
}

/// A uniform value holds an object, and the tests of its type find the
/// class. An object is equal to itself alone, so a member is not equal to
/// its value.
#[test]
fn a_uniform_value_holds_a_member() {
    same_as_cpython(
        "a_uniform_value_holds_a_member",
        indoc! {"
            from enum import Enum, auto

            class Cor(Enum):
                A = auto()
                B = auto()

            class Nome(Enum):
                X = 'x'

            def valor(n: int) -> int | Cor:
                if n > 0:
                    return n
                return Cor.B

            def nome(n: int) -> Nome | Cor | None:
                if n > 1:
                    return Nome.X
                if n > 0:
                    return Cor.A
                return None

            v = valor(0)
            print(v, valor(3), nome(2), nome(1), nome(0))
            print(v == Cor.B, v == 2, Cor.A == 1, Cor.A != 1, valor(1) == 1)
            print(Cor.A == Nome.X, nome(2) == Nome.X, nome(1) != Nome.X)
            print(Cor.A if v == Cor.B else 0, 1 if v == 0 else Nome.X)
        "},
    );
}

/// A read of a member reads the class, which raises `NameError` before the
/// `class` statement.
#[test]
fn a_member_before_its_class_raises_name_error() {
    same_as_cpython(
        "a_member_before_its_class_raises_name_error",
        indoc! {"
            from enum import Enum

            def f() -> 'Cor':
                return Cor.A

            print(f() is None)

            class Cor(Enum):
                A = 1
        "},
    );
}

/// The name of a class is a global, which a `NameError` suggests once the
/// `class` statement has run.
#[test]
fn the_name_error_suggests_a_class_after_its_statement() {
    for (name, before, after) in [
        (
            "the_name_error_suggests_a_class_after_its_statement",
            "class Cores(Enum):\n    A = 1\n",
            "",
        ),
        (
            "the_name_error_suggests_no_class_before_its_statement",
            "",
            "class Cores(Enum):\n    A = 1\n",
        ),
    ] {
        same_as_cpython(
            name,
            &formatdoc! {"
                from enum import Enum

                {before}
                def f() -> int:
                    return Core

                print(f())
                Core = 1
                {after}"},
        );
    }
}

#[test]
fn an_enum_outside_the_accepted_form_has_its_own_message() {
    for (source, what) in [
        (
            indoc! {"
                class P:
                    global x
            "},
            "this statement in a class",
        ),
        (
            indoc! {"
                from enum import EnumMeta as E
            "},
            "an import of this name",
        ),
        (
            indoc! {"
                from enum import Enum

                class Cor(Enum):
                    A = 1
                    B: int = 2
            "},
            "this statement in an Enum",
        ),
        (
            indoc! {"
                from enum import Enum

                class Cor(Enum):
                    A = 1.5
            "},
            "a member of an Enum with this value",
        ),
        (
            indoc! {"
                from enum import Enum

                class Cor(Enum):
                    A = 1
                    B = 'b'
            "},
            "an Enum with values of two types",
        ),
        (
            indoc! {"
                from enum import Enum

                class Cor(Enum):
                    A = 1

                x = Cor.__doc__
            "},
            "this attribute of a class",
        ),
        (
            indoc! {"
                from enum import Enum

                class Cor(Enum):
                    A = 1

                x = Cor
                print(x.name)
            "},
            "this attribute of a class",
        ),
        (
            indoc! {"
                from enum import Enum

                class Cor(Enum):
                    A = 1

                print(Cor.__len__())
            "},
            "a call of a method of a class",
        ),
        (
            indoc! {"
                from enum import Enum

                class Vazio(Enum):
                    pass

                print(Vazio(1))
            "},
            "this call of an Enum",
        ),
        (
            indoc! {"
                from enum import Enum

                class Cor(Enum):
                    A = 1

                print(Cor([1]))
            "},
            "an argument of this type for an Enum: list[int]",
        ),
        (
            indoc! {"
                from enum import Enum

                class Cor(Enum):
                    A = 1

                x = Cor.A._name_
            "},
            "this attribute of an object",
        ),
        (
            indoc! {"
                from enum import Enum

                def f() -> None:
                    class Cor(Enum):
                        A = 1
            "},
            "a class in a function",
        ),
        (
            indoc! {"
                from enum import Enum

                if 1 > 0:
                    class Cor(Enum):
                        A = 1
            "},
            "a class in an if or a while",
        ),
    ] {
        assert_eq!(unsupported(source), what, "{source}");
    }
}

#[test]
fn an_enum_calls_its_methods() {
    same_as_cpython(
        "an_enum_calls_its_methods",
        indoc! {"
            from enum import Enum, auto

            def f(x: int) -> int:
                print('default', x)
                return 10 // x

            class Cor(Enum):
                VERMELHO = auto()
                VERDE = auto()
                AZUL = auto()

                def proxima(self) -> 'Cor':
                    if self == Cor.VERMELHO:
                        return Cor.VERDE
                    elif self == Cor.VERDE:
                        return Cor.AZUL
                    return Cor.VERMELHO

                def peso(self, fator: int = f(2)) -> int:
                    return self.value * fator

                def nome(self) -> str:
                    return self.name.lower()

            c = Cor.AZUL.proxima()
            print(c, c.proxima().nome(), c.peso(), Cor.AZUL.peso(fator=3))

            class Ruim(Enum):
                A = 1

                def m(self, x: int = f(0)) -> int:
                    return x
        "},
    );
}

#[test]
fn a_special_method_in_an_enum_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            from enum import Enum

            class Cor(Enum):
                A = 1

                def __eq__(self, other: object) -> bool:
                    return True
        "}),
        "a special method in an Enum"
    );
}

/// CPython suggests `self._value_` for `_value_`, an attribute that the
/// compiler does not list, also for a `self` that a function captures.
#[test]
fn a_name_with_an_underscore_in_a_method_of_an_enum_is_unsupported() {
    for read in ["_value_", "(lambda: (self, _value_))()"] {
        assert_eq!(
            unsupported(&formatdoc! {"
                from enum import Enum

                class Cor(Enum):
                    VERDE = 1

                    def f(self) -> None:
                        print({read})

                Cor.VERDE.f()
                _value_ = 0
            "}),
            "a name with _ in a method of an Enum"
        );
    }
}

/// The class is one object, which iterates over its members in the order
/// of the class.
#[test]
fn the_class_of_an_enum_is_a_value() {
    same_as_cpython(
        "the_class_of_an_enum_is_a_value",
        indoc! {"
            from enum import Enum

            class Cor(Enum):
                A = 1
                B = 2

            class Vazio(Enum):
                pass

            def tamanho(e: type[Cor]) -> int:
                return len(e)

            print(Cor, repr(Cor), str(Cor), f'{Cor}', f'{Cor!r:>20}')
            print(len(Cor), tamanho(Cor), list(Vazio), len(Vazio), Vazio)
            for c in Cor:
                print(c, c.value)
            x = Cor
            print(x is Cor, x == Cor, x != Cor, x.B, list(x), tuple(Cor))
            print(bool(Cor), bool(Vazio), [Cor, Vazio], (Cor,))
            print(sorted(Cor, key=lambda c: -c.value), max(Cor, key=lambda c: c.value))
            print({c: c.value for c in Cor}, set(Cor) == {Cor.A, Cor.B})
        "},
    );
}

/// The class of an `Enum` is a class as a value, with a name and a
/// module.
#[test]
fn the_class_of_an_enum_has_the_attributes_of_a_class() {
    same_as_cpython(
        "the_class_of_an_enum_has_the_attributes_of_a_class",
        indoc! {"
            from enum import Enum, IntEnum

            class Cor(Enum):
                R = 1

            class N(IntEnum):
                A = 1

            class A:
                pass

            x = Cor
            print(Cor.__name__, Cor.__qualname__, Cor.__module__, x.__name__, N.__name__)
            ys: list[object] = [Cor, A, N]
            print(ys)
        "},
    );
}

/// The message of a format with a spec names `EnumType`.
#[test]
fn a_format_of_the_class_of_an_enum_names_enum_type() {
    for line in ["f'{Cor:>10}'", "format(Cor, 'x')"] {
        same_as_cpython(
            "a_format_of_the_class_of_an_enum_names_enum_type",
            &formatdoc! {r#"
                from enum import Enum

                class Cor(Enum):
                    A = 1

                print({line})
            "#},
        );
    }
}

/// A read of the class before the `class` statement raises `NameError`.
#[test]
fn the_class_of_an_enum_before_its_statement_raises_name_error() {
    same_as_cpython(
        "the_class_of_an_enum_before_its_statement_raises_name_error",
        indoc! {"
            from enum import Enum

            def f() -> int:
                return len(Cor)

            print(f())

            class Cor(Enum):
                A = 1
        "},
    );
}

#[test]
fn the_class_of_an_enum_is_an_iterable() {
    same_as_cpython(
        "the_class_of_an_enum_is_an_iterable",
        indoc! {"
            from enum import Enum
            from typing import Iterable

            class Cor(Enum):
                A = 1
                B = 2

            def f(xs: Iterable[Cor]) -> list[Cor]:
                return [x for x in xs]

            print(f(Cor), sum(c.value for c in Cor), 'A' in [c.name for c in Cor])
            print(list(enumerate(Cor)), list(zip(Cor, Cor)), list(reversed(list(Cor))))
        "},
    );
}

/// `in` finds a member, or a value equal to the value of a member, with
/// the value of the member on the left.
#[test]
fn in_finds_a_member_or_its_value() {
    same_as_cpython(
        "in_finds_a_member_or_its_value",
        indoc! {"
            from enum import Enum

            class Cor(Enum):
                A = 1
                B = 2

            class Letra(Enum):
                X = 'x'

            class Vazio(Enum):
                pass

            class Igual:
                def __eq__(self, other: object) -> bool:
                    print('eq', other)
                    return other == 2

            print(1 in Cor, 3 in Cor, Cor.A in Cor, 'x' in Cor, 1.0 in Cor, True in Cor)
            print(Letra.X in Cor, 'x' in Letra, Letra.X in Letra, 1 in Vazio, None in Cor)
            print(Igual() in Cor)
        "},
    );
}

/// `[]` gives the member of a name.
#[test]
fn brackets_read_a_member_by_its_name() {
    same_as_cpython(
        "brackets_read_a_member_by_its_name",
        indoc! {"
            from enum import Enum

            class Cor(Enum):
                A = 1
                B = 2

            x = Cor
            print(Cor['B'], x['A'], Cor['A'] is Cor.A)
        "},
    );
}

/// The `KeyError` of a name without a member has the frame of `enum.py`.
#[test]
fn brackets_without_a_member_raise_in_enum_py() {
    same_as_cpython(
        "brackets_without_a_member_raise_in_enum_py",
        indoc! {"
            from enum import Enum

            class Cor(Enum):
                A = 1

            def f() -> Cor:
                return Cor['Z']

            print(f())
        "},
    );
}

/// A call of the class gives the member that is its argument or whose
/// value is equal to it.
#[test]
fn a_call_of_an_enum_finds_a_member_by_its_value() {
    same_as_cpython(
        "a_call_of_an_enum_finds_a_member_by_its_value",
        indoc! {"
            from enum import Enum

            class Cor(Enum):
                A = 1
                B = 2

            class Letra(Enum):
                X = 'x'

            def letra(v: int | str) -> Letra:
                return Letra(v)

            print(Cor(2), Cor(Cor.A), Cor(1.0), Cor(True), Letra('x'), letra('x'))
            x = Cor
            print(x(1), Cor(2) is Cor.B)
        "},
    );
}

/// The `ValueError` of a value without a member has the frames of
/// `enum.py`.
#[test]
fn a_call_of_an_enum_without_a_member_raises_in_enum_py() {
    for (name, call) in [
        ("a_call_of_an_enum_without_the_int_raises", "Cor(5)"),
        ("a_call_of_an_enum_without_the_str_raises", "Cor('a')"),
        ("a_call_of_an_enum_without_the_bool_raises", "Cor(False)"),
        ("a_call_of_an_enum_with_none_raises", "Cor(None)"),
    ] {
        same_as_cpython(
            name,
            &formatdoc! {"
                from enum import Enum

                class Cor(Enum):
                    A = 1

                def f() -> Cor:
                    return {call}

                print(f())
            "},
        );
    }
}

/// A later assignment of the value of a member gives the member another
/// name, which the iteration, `len` and the `repr` leave out.
#[test]
fn an_alias_is_another_name_of_a_member() {
    same_as_cpython(
        "an_alias_is_another_name_of_a_member",
        indoc! {"
            from enum import Enum

            class Cor(Enum):
                A = 1
                B = 2
                C = 1
                D = 3
                E = 2

            class Letra(Enum):
                X = 'x'
                Y = 'x'

            print(Cor.C, repr(Cor.C), Cor.C is Cor.A, Cor.C.name, Cor.C.value)
            print(list(Cor), len(Cor), Cor['C'], Cor(1), Cor.D, Letra.Y, list(Letra))
            x = Cor
            print(x.C, {Cor.A: 1, Cor.C: 2}, Cor.C == Cor.A, Cor.C in Cor)
        "},
    );
}

/// `unique` gives back an `Enum` without aliases.
#[test]
fn unique_takes_an_enum_without_aliases() {
    same_as_cpython(
        "unique_takes_an_enum_without_aliases",
        indoc! {"
            import enum
            from enum import Enum, unique

            @unique
            class Cor(Enum):
                A = 1
                B = 2

            @enum.unique
            class Letra(Enum):
                X = 'x'

            print(Cor.A, list(Letra))
        "},
    );
}

/// `unique` raises at the `class` statement of an `Enum` with an alias,
/// with the frame of `enum.py`, and names each alias in the order of the
/// class.
#[test]
fn unique_raises_for_an_alias() {
    same_as_cpython(
        "unique_raises_for_an_alias",
        indoc! {"
            import enum

            print('antes')

            @enum.unique
            class Letra(enum.Enum):
                X = 'x'
                Z = 'z'
                W = 'z'
                Y = 'x'
        "},
    );
}

/// CPython raises `TypeError` for a name that has a value already, also when
/// the two values are the same.
#[test]
fn a_member_of_an_enum_with_the_name_of_another_is_unsupported() {
    for (base, members) in [
        ("Enum", "A = 1; A = 1"),
        ("Enum", "A = 1; A = 2"),
        ("Enum", "A = 1; B = 1; B = 1"),
        ("StrEnum", "A = 'a'; A = auto()"),
        ("StrEnum", "A = 'a'; B = 'a'; B = 'b'"),
        ("IntFlag", "A = 1; A = 1"),
    ] {
        assert_eq!(
            unsupported(&formatdoc! {"
                from enum import {base}, auto

                class E({base}):
                    {members}
            "}),
            "two members of an Enum with the same name",
            "{members}"
        );
    }
}

/// The message of `unique` names a flag with the `repr` of its class.
#[test]
fn unique_raises_for_an_alias_in_a_flag() {
    for base in ["Flag", "IntFlag"] {
        same_as_cpython(
            "unique_raises_for_an_alias_in_a_flag",
            &formatdoc! {"
                from enum import {base}, unique

                @unique
                class P({base}):
                    R = 1
                    ALSO = 1
            "},
        );
    }
}

/// A member of an `IntEnum` is an `int` wherever a program uses one, and
/// keeps its `repr`.
#[test]
fn a_member_of_an_int_enum_is_an_int() {
    same_as_cpython(
        "a_member_of_an_int_enum_is_an_int",
        indoc! {"
            from enum import IntEnum

            class N(IntEnum):
                A = 1
                B = 2
                Z = 0

            def dez(n: int) -> int:
                return n * 10

            x: int = N.A
            f: float = N.B
            xs: list[int] = [3, N.B, 1]
            xs.sort()
            d: dict[int, str] = {N.A: 'a'}
            print(N.A, repr(N.A), str(N.A), x, [x], N.A + 1, -N.A, N.A * 'ab', [10, 20][N.A])
            print(N.A == 1, N.A == 1.0, N.A < N.B, N.A <= 1.5, N.B / 2, N.B % 2, N.A << 3, ~N.A)
            print(bool(N.A), bool(N.Z), not N.Z, N.Z or 5, isinstance(N.A, int), isinstance(1, N))
            print(dez(N.B), [dez(n) for n in N], xs, d[1], d, {N.A, 1}, f, f / 2, repr(f))
            print(hash(N.A) == hash(1), N.A.bit_length(), N.A.real, round(N.B, 1), divmod(7, N.B))
            print(sorted([N.B, 1, N.A]), max(N), sum(N), N.A in [1], 1 in [N.A], N.A in N, 2 in N)
        "},
    );
}

/// An operation of `int` gives a new `int`, and a value that passes
/// through keeps the member.
#[test]
fn a_member_of_an_int_enum_keeps_its_identity() {
    same_as_cpython(
        "a_member_of_an_int_enum_keeps_its_identity",
        indoc! {"
            from enum import IntEnum

            class N(IntEnum):
                A = 1
                B = 2

            x: int = N.A
            xs: list[int] = []
            print(repr(+N.A), repr(N.A + 0), repr(abs(N.A)), repr(int(N.A)), repr(N.A.real))
            print(repr(max(N.A, 1)), repr(min(1, N.A)), repr(N.A or 5), repr(sum(xs, N.A)))
            print(N.A is N.A, x is N.A, N.A is N.B, f'{N.A!r}', '%r %s %d' % (N.A, N.A, N.A))
            print(repr(sorted(N, reverse=True)), repr(tuple(N)), repr(dict.fromkeys(N, 0)))
        "},
    );
}

/// The members of an `IntEnum` have `name`, `value` and the methods of
/// the class, and `self` in a method is an `int`.
#[test]
fn a_member_of_an_int_enum_has_the_methods_of_its_class() {
    same_as_cpython(
        "a_member_of_an_int_enum_has_the_methods_of_its_class",
        indoc! {"
            from dataclasses import dataclass
            from enum import IntEnum

            class N(IntEnum):
                A = 1
                B = 2

                def dobro(self) -> int:
                    return self * 2

                def rotulo(self) -> str:
                    return self.name.lower() + str(self.value)

                @property
                def seguinte(self) -> int:
                    return self + 1

            @dataclass(frozen=True)
            class P:
                n: N
                k: int

            p = P(N.A, N.B)
            c = N
            print(N.B.dobro(), N.A.rotulo(), N.B.seguinte, N.A.name, N.A.value)
            print(p, p == P(N.A, 2), {p: 1}[P(N.A, 2)], p.n.name, p.k + 1)
            print(c.B, c(2), c['A'], N(1), N(True), N(1.0), [n.name for n in N])
        "},
    );
}

/// `format` writes the value of a member as an `int`, and an error names
/// the class.
#[test]
fn a_member_of_an_int_enum_formats_its_value() {
    for (name, spec) in [
        ("an_int_enum_formats_with_an_int_spec", "'>4'"),
        ("an_int_enum_formats_with_an_unknown_code", "'s'"),
    ] {
        same_as_cpython(
            name,
            &formatdoc! {"
                from enum import IntEnum

                class N(IntEnum):
                    A = 10

                x: int = N.A
                print(f'{{N.A}}', format(N.A, '03d'), f'{{N.A:x}}', f'{{x:b}}')
                print(format(x, {spec}))
            "},
        );
    }
}

#[test]
fn a_call_of_an_int_enum_without_a_member_raises_in_enum_py() {
    same_as_cpython(
        "a_call_of_an_int_enum_without_a_member_raises_in_enum_py",
        indoc! {"
            from enum import IntEnum

            class N(IntEnum):
                A = 1

            print(N(5))
        "},
    );
}

#[test]
fn an_int_enum_with_a_special_method_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            from enum import IntEnum

            class N(IntEnum):
                A = 1

                def __str__(self) -> str:
                    return 'n'
        "}),
        "a special method in an IntEnum"
    );
}

/// A member of a `StrEnum` is a `str` wherever the program uses one, and
/// keeps its `repr`.
#[test]
fn a_member_of_a_str_enum_is_a_str() {
    same_as_cpython(
        "a_member_of_a_str_enum_is_a_str",
        indoc! {r#"
            from enum import StrEnum, auto

            class S(StrEnum):
                P = 'p'
                Q = 'qq'

            class A(StrEnum):
                UM = auto()
                DOIS = auto()

            print(S.P, repr(S.P), str(S.P), f'{S.P}', f'{S.Q!r}', format(S.P, '>3'), '%r' % S.P)
            print(S.P.name, S.P.value, len(S.Q), S.P == 'p', S.P + 'x', S.Q.upper(), S.P < S.Q)
            print({'p': 1}[S.P], 'p' in S, 'x' in S, S.P in S, S('p') is S.P, S['Q'] is S.Q)
            print(list(S), sorted(S), '-'.join(S), [A.UM, A.DOIS], A.DOIS.value)
            print(isinstance(S.P, str), isinstance(S.P, S), isinstance('p', S), {S.P: 1})
            for c in S.Q:
                print(repr(c))
        "#},
    );
}

/// An operation of `str` gives a plain `str`, and a value that passes
/// through keeps the member.
#[test]
fn a_member_of_a_str_enum_keeps_its_identity() {
    same_as_cpython(
        "a_member_of_a_str_enum_keeps_its_identity",
        indoc! {r#"
            from dataclasses import dataclass
            from enum import StrEnum

            class S(StrEnum):
                P = 'p'
                Q = 'q'

            @dataclass
            class D:
                s: S
                t: str = S.Q

            def ident(x: str) -> str:
                return x

            def pick(x: str | int) -> None:
                print(repr(x), isinstance(x, S), isinstance(x, str))
                if isinstance(x, S):
                    print(x.name)

            s = S.P
            print(repr(str(s)), repr(s.replace('x', 'y')), repr(s.zfill(1)), repr(s.center(1)))
            print(repr(s.lower()), repr(s + ''), repr(''.join([s])), repr(f'{s}'), repr(s[:]))
            print(repr(format(s)), repr('{}'.format(s)), repr(s.removeprefix('x')), repr(s * 1))
            print(repr(ident(s)), D(s), repr(D(s).t), [S.Q, s], s.partition('z'))
            print(repr(format(s, '1')), repr(f'{s:1}'), repr('{:1}'.format(s)), repr(f'{s:1}{s}'))
            pick(S.Q)
            pick('q')
            pick(3)
            t = S.P
            t += 'a'
            print(repr(t))
        "#},
    );
}

#[test]
fn isinstance_with_a_str_enum_takes_a_str_or_none() {
    same_as_cpython(
        "isinstance_with_a_str_enum_takes_a_str_or_none",
        indoc! {r#"
            from enum import StrEnum

            class C(StrEnum):
                A = 'a'

            def f(a: C | None) -> str:
                if isinstance(a, C):
                    return a.name
                return 'none'

            def g(a: str | None) -> bool:
                return isinstance(a, C)

            xs: list[str | None] = [C.A, None, 'a']
            print(f(C.A), f(None), g(C.A), g('a'), g(None), [isinstance(x, C) for x in xs])
        "#},
    );
}

#[test]
fn a_member_of_a_str_enum_has_the_methods_of_its_class() {
    same_as_cpython(
        "a_member_of_a_str_enum_has_the_methods_of_its_class",
        indoc! {r#"
            from enum import StrEnum

            class S(StrEnum):
                P = 'p'
                R = 'p'
                Q = 'q'

                def loud(self) -> str:
                    return self.upper() + self.value + self.name

                def same(self, other: 'S') -> bool:
                    return self == other

            print(S.P.loud(), S.R.loud(), S.P.same(S.R), S.Q.same(S.P), repr(S.R), S.R is S.P)
        "#},
    );
}

/// The message of an error writes the `repr` of the member.
#[test]
fn an_error_with_a_member_of_a_str_enum_writes_its_repr() {
    for line in ["int(S.P)", "float(S.P)", "{'q': 1}[S.P]", "S('x')"] {
        same_as_cpython(
            "an_error_with_a_member_of_a_str_enum_writes_its_repr",
            &formatdoc! {r#"
                from enum import StrEnum

                class S(StrEnum):
                    P = 'p'

                {line}
            "#},
        );
    }
}

/// The message of an error names the class of the member, in a `str` and
/// in a uniform value.
#[test]
fn an_error_with_a_member_of_a_str_enum_names_its_class() {
    let lines = [
        "'%d' % S.P",
        "'%x' % same(S.P)",
        "format(same(S.P), 'x')",
        "sorted(['a', S.P, 1])",
        "f'{same(S.P):=5}'",
    ];
    for line in lines {
        same_as_cpython(
            "an_error_with_a_member_of_a_str_enum_names_its_class",
            &formatdoc! {r#"
                from enum import StrEnum

                class S(StrEnum):
                    P = 'p'

                def same(o: object) -> object:
                    return o

                print('%s %s' % (S.P, same('a')), format('a', '3'))
                {line}
            "#},
        );
    }
}

#[test]
fn a_str_enum_with_a_special_method_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            from enum import StrEnum

            class S(StrEnum):
                P = 'p'

                def __str__(self) -> str:
                    return 's'
        "}),
        "a special method in a StrEnum"
    );
}

/// An operator of a `Flag` gives a pseudo-member, which the class keeps by
/// its value, with the `repr`, the `str`, the iteration and the `in` of
/// `enum.py`.
#[test]
fn a_flag_combines_its_members_in_pseudo_members() {
    same_as_cpython(
        "a_flag_combines_its_members_in_pseudo_members",
        indoc! {r#"
            from dataclasses import dataclass
            from enum import Flag

            class P(Flag):
                R = 4
                W = 2
                X = 1

            @dataclass
            class File:
                name: str
                perm: P

            def show(p: P | None) -> str:
                if p is None:
                    return 'none'
                return f'{p.name} {p.value} {p!r}'

            rw = P.R | P.W
            print(rw, repr(rw), rw.name, rw.value, rw is P.W | P.R, rw == P(6))
            print(P.R in rw, P.X in rw, list(rw), len(rw), bool(rw), bool(P(0)))
            print(repr(P(0)), P(0), P(0).name, repr(~P.R), repr(~(P.R | P.W | P.X)))
            print(repr(P.R & P.W), repr(rw ^ P.R), f'{rw}', format(rw, '>8'), '%s %r' % (rw, rw))
            print(P, list(P), len(P), 3 in P, 8 in P, P.R in P, 'x' in P)
            for m in P.R | P.X:
                print(m)
            x = P.R
            x |= P.X
            x &= ~P.R
            print(repr(x), File('a', rw), show(None), show(P(5)))
            d = {rw: 'rw', P.X: 'x'}
            print(d[P(6)], d[P.X], P(6) in d)
        "#},
    );
}

/// An `IntFlag` keeps the bits of no member, and its members and
/// pseudo-members are `int`s.
#[test]
fn an_int_flag_keeps_the_bits_of_no_member() {
    same_as_cpython(
        "an_int_flag_keeps_the_bits_of_no_member",
        indoc! {r#"
            from enum import IntFlag

            class Q(IntFlag):
                R = 4
                W = 2
                X = 1

            print(repr(Q.R | Q.W), repr(Q.R | 8), repr(8 | Q.R), repr(Q(8)), (Q.R | 8).name)
            print(repr(~Q.R), repr(~(Q.R | Q.W)), repr(Q.R ^ Q.R), repr(Q(0)), Q(0).name)
            print(Q.R | Q.W, f'{Q.R | Q.W:>4}', Q.R + 1, Q.R < Q.W, Q.R | Q.W == 6, 9 in Q)
            print(isinstance(Q.R | 8, Q), isinstance(Q.R | 8, int), list(Q.R | Q.X), len(Q(7)))
            print(sorted([Q.R, Q.W | Q.X, Q(8)]), max(Q.R, Q.W), {Q.R | Q.W: 1}[Q(6)])
            y = Q.R
            y |= Q.W
            print(repr(y), y.name)
        "#},
    );
}

/// A member of more bits names a value before the members of one bit, and
/// the iteration gives only the members of one bit.
#[test]
fn a_flag_with_members_of_more_bits() {
    same_as_cpython(
        "a_flag_with_members_of_more_bits",
        indoc! {r#"
            from enum import Flag, IntFlag

            class P(Flag):
                NONE = 0
                R = 4
                W = 2
                X = 1
                RW = 6
                ALL = 7

            class Q(IntFlag):
                R = 4
                W = 2
                RW = 6

            class A(IntFlag):
                A = 1
                AA = 1
                B = 2
                AB = 3
                BOTH = 3

            print(list(P), len(P), repr(P.R | P.W), repr(P(0)), repr(P.R & P.W))
            print(repr(~P.ALL), repr(~P.R), list(P.ALL), bool(P.NONE))
            print(repr(Q(14)), repr(Q(6)), repr(Q.R | Q.W), repr(~Q.R), list(Q(14)), len(Q(14)))
            print(list(A), repr(A.AA | 8), repr(A(11)), repr(A.BOTH), A['AA'])
        "#},
    );
}

/// `auto()` in a flag gives the power of 2 above the greatest value before
/// it.
#[test]
fn auto_in_a_flag_gives_powers_of_2() {
    same_as_cpython(
        "auto_in_a_flag_gives_powers_of_2",
        indoc! {r#"
            from enum import Flag, IntFlag, auto

            class P(Flag):
                R = auto()
                W = auto()
                X = auto()

            class Q(IntFlag):
                A = 1
                B = auto()
                C = 16
                D = auto()

            print(list(P), repr(P.R | P.X), list(Q), repr(Q.B | Q.D))
        "#},
    );
}

/// A value of a `Flag` with a bit of no member raises the `ValueError` of
/// `_missing_`, with the frames of `enum.py`.
#[test]
fn a_flag_raises_for_a_bit_of_no_member() {
    same_as_cpython(
        "a_flag_raises_for_a_bit_of_no_member",
        indoc! {r#"
            from enum import Flag

            class P(Flag):
                R = 4
                W = 2

            def make(n: int) -> P:
                return P(n)

            print(make(6), make(0))
            print(make(9))
        "#},
    );
}

/// A `bool` or a member of an `IntEnum` is in a flag with a member of its
/// value.
#[test]
fn a_bool_is_in_a_flag_with_a_member_of_its_value() {
    same_as_cpython(
        "a_bool_is_in_a_flag_with_a_member_of_its_value",
        indoc! {r#"
            from enum import Flag, IntEnum, IntFlag

            class I(IntEnum):
                X = 1
                Y = 8

            class P(IntFlag):
                R = 1
                W = 2

            class Q(Flag):
                R = 1
                W = 2

            print(True in P, I.X in P, True in Q, I.X in Q, 3 in Q, 8 in Q, 8 in P)
        "#},
    );
}

/// A builtin as the function takes the members of the class.
#[test]
fn a_builtin_takes_each_member_of_an_enum() {
    same_as_cpython(
        "a_builtin_takes_each_member_of_an_enum",
        indoc! {"
            from enum import Enum, IntEnum


            class C(Enum):
                A = 1
                B = 2


            class N(IntEnum):
                ONE = 1
                TWO = 2


            print(list(map(str, C)))
            print(sorted(map(repr, C)))
            print(list(map(str, N)), list(map(abs, N)))
            print(max(C, key=lambda c: c.value))
            print(sorted(C, key=lambda c: -c.value))
            print(list(filter(lambda c: c is C.A, C)))
            print(sum(N), max(N), min(N))
            print(sorted(N, reverse=True))
            print(*C)
        "},
    );
}

/// `_missing_` keeps a `bool` or a member of an `IntEnum` as the value of
/// a pseudo-member, which the compiler does not do, and the program stops.
#[test]
fn a_flag_of_a_bool_stops() {
    let output = run(
        "a_flag_of_a_bool_stops",
        indoc! {r#"
            from enum import Flag

            class P(Flag):
                R = 4
                W = 2

            def make(n: int) -> P:
                return P(n)

            print(make(4))
            print(make(False))
        "#},
    );
    stops_with_limit(
        &output,
        "P.R\n",
        "",
        "the wasmgc backend does not support a value of a Flag that is a bool or a member of an IntEnum",
    );
}

/// `_missing_` of a flag raises for a value that is not an `int`.
#[test]
fn a_flag_of_a_value_that_is_not_an_int_raises_value_error() {
    for (base, value) in [
        ("IntFlag", "1.5"),
        ("Flag", "None"),
        ("IntFlag", "1.0"),
        ("Flag", "2.0"),
    ] {
        same_as_cpython(
            "a_flag_of_a_value_that_is_not_an_int_raises_value_error",
            &formatdoc! {r#"
                from enum import {base}

                class P({base}):
                    R = 1

                def make(x: float | None) -> P:
                    return P(x)

                print(make(1.0))
                print(make({value}))
            "#},
        );
    }
}

/// A pseudo-member is an object of the class, and takes its methods.
#[test]
fn a_pseudo_member_takes_the_methods_of_its_flag() {
    same_as_cpython(
        "a_pseudo_member_takes_the_methods_of_its_flag",
        indoc! {r#"
            from enum import Flag

            class P(Flag):
                R = 4
                W = 2

                def __str__(self) -> str:
                    return 'perm ' + repr(self.value)

                def __repr__(self) -> str:
                    return 'P(' + str(self.name) + ')'

                def readable(self) -> bool:
                    return P.R in self

            rw = P.R | P.W
            print(P.R, rw, repr(rw), [P(0)], f'{P.W}', rw.readable(), P.W.readable())
        "#},
    );
}

#[test]
fn a_flag_with_a_negative_member_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            from enum import Flag

            class P(Flag):
                R = 1
                ALL = -1
        "}),
        "a negative member of a Flag"
    );
}

/// CPython raises `ValueError` for the class: invalid enum member name(s)
/// 'mro'.
#[test]
fn an_enum_with_a_member_named_mro_is_unsupported() {
    for (base, value) in [
        ("Enum", "1"),
        ("IntEnum", "1"),
        ("StrEnum", "'a'"),
        ("Flag", "1"),
        ("IntFlag", "1"),
        ("Enum", "auto()"),
    ] {
        assert_eq!(
            unsupported(&formatdoc! {"
                from enum import {base}, auto

                class C({base}):
                    mro = {value}

                print(len(C))
            "}),
            "a member of an Enum with the name mro",
            "{base}"
        );
    }
}

/// `enum.py` finds the members of a value among the members of one bit, and
/// a bit that only a member of more bits has gives other names.
#[test]
fn a_flag_with_a_bit_of_no_single_member_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            from enum import Flag

            class P(Flag):
                R = 1
                WX = 6
        "}),
        "a Flag with a bit that only a member of more bits has"
    );
}

/// An operator of an `IntFlag` keeps a member of another `IntFlag` as the
/// value of its result, which the compiler does not do.
#[test]
fn an_operator_on_int_flags_of_two_classes_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            from enum import IntFlag

            class Q(IntFlag):
                R = 4

            class T(IntFlag):
                A = 8

            print(Q.R | T.A)
        "}),
        "an operator on flags of two classes"
    );
}

/// A member of an `IntFlag` keeps its class through an `int`, and `|`,
/// `&`, `^` and `~` on an `int` call the operators of its class.
#[test]
fn an_int_flag_keeps_its_operators_through_an_int() {
    same_as_cpython(
        "an_int_flag_keeps_its_operators_through_an_int",
        indoc! {r#"
            from enum import IntEnum, IntFlag

            class Q(IntFlag):
                R = 4
                W = 2
                X = 1

            class T(IntFlag):
                A = 8
                B = 16

            class N(IntEnum):
                ONE = 1

            def bor(x: int, y: int) -> int:
                return x | y

            def band(x: int, y: int) -> int:
                return x & y

            def bxor(x: int, y: int) -> int:
                return x ^ y

            def inv(x: int) -> int:
                return ~x

            def acc(xs: list[int]) -> int:
                total = 0
                for x in xs:
                    total |= x
                return total

            print(repr(bor(1, Q.R)), repr(bor(Q.R, 1)), repr(bor(T.A, 1)))
            print(repr(bor(N.ONE, Q.R)), repr(bor(Q.R, N.ONE)), repr(bor(True, Q.R)), repr(bor(Q.R, True)))
            print(repr(band(Q.R | Q.W, 6)), repr(bxor(7, Q.X)), repr(inv(Q.R)), repr(inv(5)), repr(inv(N.ONE)))
            print(repr(acc([Q.R, Q.W])), repr(acc([1, 2])), repr(acc([1, Q.W])), repr(bor(3, 4)), repr(bor(True, False)))
            ys: list[int] = [Q.R, 1, T.B]
            print([repr(y | 2) for y in ys], [repr(~y) for y in ys])
        "#},
    );
}

/// The reflected operator of an `IntFlag` goes first only after an `int` of
/// exactly the class `int`. The operator of a `bool` or of a member of an
/// `IntEnum` gives an `int`.
#[test]
fn a_bool_or_an_int_enum_before_an_int_flag_gives_an_int() {
    succeeds_as_cpython(
        "a_bool_or_an_int_enum_before_an_int_flag_gives_an_int",
        indoc! {"
            from enum import IntEnum, IntFlag

            class P(IntFlag):
                R = 4
                X = 1

            class N(IntEnum):
                ONE = 1

            def show(a: int) -> None:
                print(repr(a | P.R), repr(a & P.X), repr(a ^ P.X), repr(P.R | a))
                x = a | P.R
                print(repr(x), x + 1, isinstance(x, P))
                a |= P.R
                print(repr(a))

            def typed(b: bool, n: N, o: int | None, xs: list[int]) -> None:
                print(repr(b | P.R), repr(n | P.R), repr(P.R | b), repr(P.R | n))
                if o is not None:
                    print(repr(o | P.R))
                print([repr(x | P.R) for x in xs], [repr(k ^ P.R) for k in {b: 1}])
                m: int = n
                m ^= P.X
                print(repr(m))

            print(repr(True & P.X), repr(False ^ P.X), repr(N.ONE | P.R), repr(1 | P.R))
            print(repr((1 == 1) | P.R), repr((N.ONE + 0) | P.R), repr(not True | P.R))
            for a in [True, False, N.ONE, 1, 0, P.X]:
                show(a)
            typed(True, N.ONE, True, [True, N.ONE, 1, P.X])
            typed(False, N.ONE, N.ONE, [])
        "},
    );
}

/// An `int` that holds a member of another `IntFlag` stops an operator of
/// an `IntFlag`, which would keep the member as the value of its result.
#[test]
fn an_operator_on_int_flags_of_two_classes_through_an_int_stops() {
    let output = run(
        "an_operator_on_int_flags_of_two_classes_through_an_int_stops",
        indoc! {r#"
            from enum import IntFlag

            class Q(IntFlag):
                R = 4

            class T(IntFlag):
                A = 8

            def join(q: Q, x: int) -> Q:
                return q | x

            print(repr(join(Q.R, 1)))
            print(repr(join(Q.R, T.A)))
        "#},
    );
    stops_with_limit(
        &output,
        "<Q.R|1: 5>\n",
        "",
        "the wasmgc backend does not support an operator on IntFlags of two classes",
    );
}

/// The value of a member may be a tuple of literals, which the class finds
/// by value.
#[test]
fn a_member_of_an_enum_may_have_a_tuple_value() {
    same_as_cpython(
        "a_member_of_an_enum_may_have_a_tuple_value",
        indoc! {r#"
            from enum import Enum

            class Point(Enum):
                ORIGIN = (0, 0)
                UNIT = (1, 1)
                FAR = (-3, 7)

            class Planet(Enum):
                MERCURY = (3.303e23, 2.4397e6)
                EARTH = (5.976e24, 6.37814e6)

            class Mixed(Enum):
                A = ('a', 1, True, -1.5)
                B = ('b', 2, False, 0.0)

            class One(Enum):
                A = (1,)
                B = (2,)

            class Empty(Enum):
                NOTHING = ()

            print(Point.UNIT, repr(Point.FAR), Point.FAR.value, Point.FAR.value[1], list(Point))
            print(repr(Planet.EARTH), Planet((5.976e24, 6.37814e6)), (0, 0) in Point, (2, 2) in Point)
            print(list(Mixed), Mixed(('a', 1, True, -1.5)), {Mixed.A.value: 1}[('a', 1, True, -1.5)])
            x, y = Point.FAR.value
            print(x + y, len(Point.UNIT.value), {Point.UNIT: 1}[Point.UNIT], list(One), Empty(()))
        "#},
    );
}

/// The `__init__` of an `Enum` runs for each member when the class is made,
/// with the items of a tuple or with the value as its arguments, and gives
/// the member fields.
#[test]
fn the_init_of_an_enum_gives_its_members_fields() {
    same_as_cpython(
        "the_init_of_an_enum_gives_its_members_fields",
        indoc! {r#"
            from enum import Enum

            class Planet(Enum):
                MERCURY = (3.303e23, 2.4397e6)
                EARTH = (5.976e24, 6.37814e6)

                def __init__(self, mass: float, radius: float) -> None:
                    print('init', mass)
                    self.mass = mass
                    self.radius = radius

                def gravity(self) -> float:
                    return 6.673e-11 * self.mass / (self.radius * self.radius)

            class Coin(Enum):
                PENNY = 1
                NICKEL = 5

                def __init__(self, cents: int) -> None:
                    self.cents = cents
                    self.label = self.name.lower() + '!'

                def grow(self) -> None:
                    self.cents += 100

            class Color(Enum):
                RED = ('r', 255, 0, 0)
                GREEN = ('g', 0, 255, 0)

                def __init__(self, code: str, r: int, g: int, b: int) -> None:
                    self.code = code
                    self.rgb = r * 65536 + g * 256 + b
                    print('made', code, self)

            print(Planet.EARTH, repr(Planet.EARTH), Planet.EARTH.mass, Planet.EARTH.gravity())
            print(Planet((5.976e24, 6.37814e6)), list(Planet), Planet.MERCURY.radius)
            print(Coin.PENNY.label, [c.cents for c in Coin])
            Coin.PENNY.grow()
            Coin.NICKEL.cents = 7
            print(Coin.PENNY.cents, Coin.NICKEL.cents, Coin(5), Color.GREEN.rgb, Color.RED.code)
        "#},
    );
}

/// A field of a member has any type that a field of another class has. The
/// `repr` of a member writes only its value, so a function in a field does
/// not stop it.
#[test]
fn the_init_of_an_enum_gives_a_field_of_any_type() {
    same_as_cpython(
        "the_init_of_an_enum_gives_a_field_of_any_type",
        indoc! {r#"
            from dataclasses import dataclass
            from enum import Enum
            from typing import Callable


            @dataclass
            class P:
                x: int


            def double(x: int) -> int:
                return 2 * x


            class E(Enum):
                A = 1
                B = 2

                def __init__(self, n: int) -> None:
                    self.items: list[int] = [n] * n
                    self.label: str | None = 'b' if n == 2 else None
                    self.p = P(n)
                    self.pairs: dict[str, int] = {'n': n}
                    self.pair = (n, 'x')
                    self.q: P | None = P(n) if n == 1 else None
                    self.f: Callable[[int], int] = double if n == 1 else lambda x: x + n


            for e in E:
                e.items.append(0)
                print(e, e.items, e.label, e.p, e.pairs, e.pair, e.q, e.f(5))
            print(E.A.items, E(2).p.x, E['B'].label, E.A.f == double)
            print(repr(E.A), [E.B], {E.A: 1}, str(E.A), f'{E.B}')
            E.A.label = 'new'
            print(E.A.label)
        "#},
    );
    assert_eq!(
        unsupported(indoc! {"
            from enum import Enum

            class E(Enum):
                A = 1

                def __init__(self, n: int) -> None:
                    self.x: None = None
        "}),
        "a field of this type in an Enum: def __init__(self, n: int) -> None"
    );
}

/// An exception in the `__init__` of a member comes through the frames of
/// `enum.py` that make the class.
#[test]
fn an_error_in_the_init_of_a_member_shows_the_frames_of_enum() {
    same_as_cpython(
        "an_error_in_the_init_of_a_member_shows_the_frames_of_enum",
        indoc! {r#"
            from enum import Enum

            class Bad(Enum):
                A = (1, 0)

                def __init__(self, x: int, y: int) -> None:
                    self.r = x // y
        "#},
    );
}

#[test]
fn an_alias_in_an_enum_with_init_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            from enum import Enum

            class E(Enum):
                A = 1
                B = 1

                def __init__(self, n: int) -> None:
                    self.n = n
        "}),
        "an alias in an Enum with __init__"
    );
}

#[test]
fn an_init_of_an_enum_that_may_leave_a_field_unset_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            from enum import Enum

            class E(Enum):
                A = 1

                def __init__(self, n: int) -> None:
                    if n > 0:
                        self.n = n
        "}),
        "an __init__ of an Enum that may leave a field without a value"
    );
}

/// The fields at a `return` count as the ones at the end.
#[test]
fn a_return_in_the_init_of_an_enum_leaves_no_field_unset() {
    let program = |first: &str| {
        formatdoc! {"
            from enum import Enum

            class Planet(Enum):
                SUN = 1
                EARTH = 2

                def __init__(self, n: int) -> None:
                    if n == 1:
                        {first}
                        return
                    self.label = 'x' * n

            print(Planet.EARTH.label)
            print(len(Planet.SUN.label))
        "}
    };
    assert_eq!(
        unsupported(&program("print(n)")),
        "an __init__ of an Enum that may leave a field without a value"
    );
    succeeds_as_cpython(
        "a_return_in_the_init_of_an_enum_leaves_no_field_unset",
        &program("self.label = 'sun'"),
    );
}

#[test]
fn an_int_of_a_program_with_an_int_enum_may_be_a_bool_or_a_member() {
    same_as_cpython(
        "an_int_of_a_program_with_an_int_enum_may_be_a_bool_or_a_member",
        indoc! {"
            from enum import IntEnum

            class N(IntEnum):
                A = 5

            def dobro(n: int) -> int:
                return n * 2

            for n in [True, False, 7, N.A]:
                print(dobro(n), n + 1)
        "},
    );
}

#[test]
fn a_member_of_an_enum_with_a_long_tuple_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            from enum import Enum

            class E(Enum):
                A = (1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17)
        "}),
        "a member of an Enum with this value"
    );
}

/// A member of a `Flag` that goes to an `Iterable` gives its members with a
/// single bit, as in a `for` over it.
#[test]
fn a_member_of_a_flag_is_an_iterable() {
    same_as_cpython(
        "a_member_of_a_flag_is_an_iterable",
        indoc! {"
            from enum import Flag
            from typing import Iterable


            class P(Flag):
                R = 1
                W = 2
                X = 4


            def todos(xs: Iterable[P]) -> list[P]:
                return [x for x in xs]


            print(todos(P.R | P.X), todos(P(0)), todos([P.W]))
        "},
    );
}

/// A method or a property of an `Enum` with the name of one of `int` or of
/// `str` runs also when the type of the receiver is the base.
#[test]
fn a_member_in_an_int_or_in_a_str_runs_the_method_of_its_class() {
    succeeds_as_cpython(
        "a_member_in_an_int_or_in_a_str_runs_the_method_of_its_class",
        indoc! {"
            from enum import IntEnum, IntFlag, StrEnum
            from typing import Sequence


            class S(StrEnum):
                A = 'abc'
                B = 'b'

                def upper(self) -> str:
                    return 'over'

                def removeprefix(self, prefix: str, /) -> str:
                    return 'c' + prefix

                def title(self) -> str:
                    return self.value + '!'

                def count(self, sub: str, start: object = 0, end: object = 9, /) -> int:
                    return 70


            class T(StrEnum):
                Z = 'zed'

                def title(self) -> str:
                    return 'T'


            class I(IntEnum):
                A = 5

                @property
                def real(self) -> int:
                    return 77

                def bit_length(self) -> int:
                    return 9


            class P(IntFlag):
                X = 1

                def bit_count(self) -> int:
                    return 50


            def word(n: str) -> str:
                print('word', n)
                return n


            def strs(xs: list[str]) -> None:
                for x in xs:
                    print(x.removeprefix(word('a')), x.title(), x.upper(), x.lower(), str.upper(x))


            def union(x: str | None, y: int | str, o: object, z: S | T) -> None:
                if x:
                    print(x.title())
                if isinstance(y, str):
                    print(y.title(), y.upper())
                if isinstance(o, str):
                    print(o.upper())
                print(z.title())


            def ints(x: int, y: float, z: bool) -> None:
                print(x.real, x.bit_length(), x.bit_count(), y.real, z.bit_count())


            def sequence(xs: Sequence[str]) -> int:
                return xs.count('b')


            def either(x: str | list[str]) -> int:
                return x.count('b')


            strs(['b', S.A, S.B, T.Z])
            print(either(S.A), either(T.Z), either('abb'), either(['b']))
            print(S.A.title(), S.A.removeprefix('q'), 'a b'.title(), I.A.real)
            union(S.A, T.Z, S.A, S.B)
            union(None, 3, 4, T.Z)
            union('hello world', 'zed', 'o', T.Z)
            ints(I.A, I.A, True)
            ints(P.X, 2.5, False)
            ints(P(6), 3, True)
            ints(3, True, False)
            print(sequence(S.A), sequence(T.Z), sequence('abb'), sequence(['b']))
        "},
    );
}

/// The members of an `Enum`, their aliases and `auto()`.
#[test]
fn an_enum_with_ints_of_any_size_runs_as_cpython() {
    same_as_cpython(
        "an_enum_with_ints_of_any_size_runs_as_cpython",
        indoc! {r"
            from enum import Enum, auto


            class C(Enum):
                A = 1073741824
                B = auto()
                N = -1073741825
                Z = 18446744073709551616
                Y = auto()
                A2 = 0x4000_0000


            class T(Enum):
                P = (1, 1099511627776, 'a')
                Q = (2, 5, 'b')


            class I(Enum):
                X = 1099511627776
                W = 3

                def __init__(self, n: int) -> None:
                    self.half = n // 2


            for c in C:
                print(c, repr(c), c.name, c.value, c.value + 1, hash(c.value))
            print(C(1073741824), C(2**64 + 1), C(1073741824) is C.A2, C.A.value == 2**30, len(C))
            for t in T:
                print(repr(t), t.value, t.value[1] * 2, T(t.value) is t)
            for h in I:
                print(repr(h), h.half)
        "},
    );
}

/// The operators, the conversions and the builtins, where a member stands
/// for its `int`.
#[test]
fn an_int_enum_with_ints_of_any_size_runs_as_cpython() {
    same_as_cpython(
        "an_int_enum_with_ints_of_any_size_runs_as_cpython",
        indoc! {r"
            import math
            from enum import Enum, IntEnum, auto


            class C(Enum):
                A = 1073741824
                B = auto()
                N = -1073741825
                Z = 18446744073709551616
                Y = auto()
                A2 = 0x4000_0000


            class E(IntEnum):
                SMALL = 7
                BIG = 1099511627776
                NEG = -1099511627776
                HUGE = 1000000000000000000000000000000
                NEXT = auto()


            def show(e: E) -> None:
                n: int = e
                print(e, repr(e), f'{e} {e!r} {e:,} {e:x} {e:>40}', '%d %s %r %x' % (e, e, e, e))
                print(e + 1, e - e, e * 2, e // 3, e % 1000, -e, +e, ~e, abs(e), e / 2, e ** 2)
                print(e & 1023, e | 1, e ^ 1, e >> 3, e << 3, divmod(e, 7), n + 1, hash(e), hash(n), bool(e))
                print(e == e.value, e.value == e, e < 2**35, e > 2**35, n == e, n < 10, e in E, n in [1, e])
                print(int(e), float(e), str(e), repr(int(e)), math.sqrt(abs(e)), math.floor(e), round(e, -3))
                print(sum([e, e, 0.1]), sum([1, e]), sum([0.5, e]), max(e, 8), min([e, 3]), e.bit_length())
                print({e.value: 2}[e], {e, e.value}, (e, 1) == (e.value, 1), [e, 2.5], [n])
                print(isinstance(n, int), type(n).__name__, E(e.value) is e, E(n), math.gcd(e, 12), bin(e))
                print(sorted([e, 5, 2**50]), list(range(e, e + 3)), e in range(e - 9, e + 9, 3), n in range(0, 9))
                u: int | str | None = e
                print(u, u == e.value, e.numerator, e.real, math.prod([e, 2, 0.5]), math.sumprod([e], [2]))


            for e in E:
                show(e)
        "},
    );
}

/// The compares, the text and the hash of the members as an `object`.
#[test]
fn members_with_large_ints_in_an_object_run_as_cpython() {
    same_as_cpython(
        "members_with_large_ints_in_an_object_run_as_cpython",
        indoc! {r"
            from enum import Enum, Flag, IntEnum, IntFlag, auto


            class C(Enum):
                A = 1073741824
                B = auto()
                N = -1073741825
                Z = 18446744073709551616
                Y = auto()
                A2 = 0x4000_0000


            class E(IntEnum):
                SMALL = 7
                BIG = 1099511627776
                NEG = -1099511627776
                HUGE = 1000000000000000000000000000000
                NEXT = auto()


            class F(Flag):
                A = 1
                B = 1073741824
                C = 1180591620717411303424
                AC = 1180591620717411303425
                D = auto()


            class G(IntFlag):
                R = 4
                W = 1099511627776
                X = auto()
                RW = 1099511627780


            o: list[object] = [E.BIG, 2**40, E.SMALL, 7, G.W, F.B, C.A, True]
            for x in o:
                for y in o:
                    print(x == y, end=' ')
                print(x, repr(x), hash(x) == hash(2**40), bool(x), type(x).__name__)
        "},
    );
}

/// The pseudo-members, the operators and the errors of a `Flag`.
#[test]
fn a_flag_with_ints_of_any_size_runs_as_cpython() {
    same_as_cpython(
        "a_flag_with_ints_of_any_size_runs_as_cpython",
        indoc! {r"
            from enum import Enum, Flag, auto


            class C(Enum):
                A = 1073741824
                B = auto()
                N = -1073741825
                Z = 18446744073709551616
                Y = auto()
                A2 = 0x4000_0000


            class F(Flag):
                A = 1
                B = 1073741824
                C = 1180591620717411303424
                AC = 1180591620717411303425
                D = auto()


            for v in [0, 1, 2**30, 2**70, 2**70 + 1, 2**71, 2**71 + 2**30, -1, -2, -(2**70), ~1]:
                try:
                    f = F(v)
                    print(v, f, repr(f), f.value, list(f), len(f), ~f, bool(f), F.C in f, f in F.AC)
                    print(f | F.A, f & F.AC, f ^ F.C, hash(f) == hash(F(v)))
                except ValueError as error:
                    print(error)
        "},
    );
}

/// The same for an `IntFlag`, which keeps the unknown bits, and the errors
/// of a value of no member.
#[test]
fn an_int_flag_with_ints_of_any_size_runs_as_cpython() {
    same_as_cpython(
        "an_int_flag_with_ints_of_any_size_runs_as_cpython",
        indoc! {r"
            from enum import Enum, Flag, IntEnum, IntFlag, auto


            class C(Enum):
                A = 1073741824
                B = auto()
                N = -1073741825
                Z = 18446744073709551616
                Y = auto()
                A2 = 0x4000_0000


            class E(IntEnum):
                SMALL = 7
                BIG = 1099511627776
                NEG = -1099511627776
                HUGE = 1000000000000000000000000000000
                NEXT = auto()


            class F(Flag):
                A = 1
                B = 1073741824
                C = 1180591620717411303424
                AC = 1180591620717411303425
                D = auto()


            class G(IntFlag):
                R = 4
                W = 1099511627776
                X = auto()
                RW = 1099511627780


            for v in [0, 4, 2**40, 2**41 + 1, 2**100, 2**100 + 4, -1, -5, -(2**41), -(2**100), 2**30, 2**42 - 1]:
                g = G(v)
                m: int = g
                print(v, g, repr(g), g.value, list(g), len(g), ~g, bool(g), g == v, hash(g) == hash(v))
                print(g | 1, repr(g | 2**50), repr(g & G.RW), repr(g ^ G.W), repr(2**33 | g), g + 1, True | g)
                print(repr(m | 2**45), repr(m & m), repr(~m), repr(m ^ 1), G(v) is g, v in G, G.W in g, g in G)
            for w in [2**69, 3, 2**80, -(2**80)]:
                try:
                    print(repr(F(w)))
                except ValueError as error:
                    print(error)
            try:
                print(E(5))
            except ValueError as error:
                print(error)
            try:
                print(E(2**60), C(2**90))
            except ValueError as error:
                print(error)
            for k in F, G:
                print(k, len(k), list(k))
        "},
    );
}

/// The items, the slices and the errors of members.
#[test]
fn large_members_in_containers_and_in_errors_run_as_cpython() {
    same_as_cpython(
        "large_members_in_containers_and_in_errors_run_as_cpython",
        indoc! {r"
            import math
            from enum import Flag, IntEnum, auto


            class E(IntEnum):
                BIG = 1099511627776
                ALIAS = 0x100_0000_0000
                HUGE = -1000000000000000000000000000000
                S = 3


            class F(Flag):
                A = 1073741824
                B = auto()


            def index(xs: list[int], e: E) -> None:
                try:
                    print(xs[e])
                except IndexError as error:
                    print(error)
                try:
                    print(chr(e))
                except (OverflowError, ValueError) as error:
                    print(type(error).__name__, error)
                print(xs[:e], xs[e:], xs[-e:])


            def name(e: E) -> str:
                return 'big' if e is E.BIG else 'other'


            def kind(x: int | str | float | None) -> str:
                if isinstance(x, int):
                    return f'int {x + 1}'
                if isinstance(x, str):
                    return 'str'
                return repr(x)


            for e in E:
                index([1, 2, 3, 4], e)
                print(name(e), kind(e), kind(e.value), e + 1.5, 1.5 * e, e / 3, e < 1.5, e == 1099511627776.0)
                print(-e, e.real, e.imag, e.denominator, e.name, max(E), min(E), sorted(E))
                print('{:d} {} {!r} {:,}'.format(e, e, e, e), '%5d|%-20s|%x' % (e, e, e), hex(e), oct(e))
            print(E.ALIAS is E.BIG, E.ALIAS, repr(E['ALIAS']), len(E), E.BIG in E, 2**40 in E, 2**41 in E)
            d = {E.BIG: 'a', E.HUGE: 'b'}
            print(d, d[E.ALIAS], E.BIG in d)
            f = F.A
            f |= F.B
            print(f, repr(f), ~F.A, F.A in f, f.value, F(0), not F(0), F.A | F.B is f)
            f &= ~F.A
            print(f, f.name, f.value, {F.A, F.B} == {F.B, F.A})
            xs = [E.BIG, E.S]
            print(xs, sum(xs), xs.index(E.S), xs.count(E.BIG), [x * 2 for x in xs], tuple(xs))
            n = 0
            n += E.BIG
            n -= E.S
            print(n, abs(E.HUGE), pow(E.BIG, 3, 1000), math.isqrt(E.BIG), math.log2(E.BIG))
            print(int('5') + E.BIG, float(E.HUGE), str(E.BIG) + 'x', f'{E.HUGE:.3e}')
        "},
    );
}

/// The errors of an index and of a repetition.
#[test]
fn a_member_too_large_for_an_index_is_named_by_its_class() {
    same_as_cpython(
        "a_member_too_large_for_an_index_is_named_by_its_class",
        indoc! {r"
            from enum import IntEnum, IntFlag


            class E(IntEnum):
                BIG = 1000000000000000000000000000000
                NEG = -1000000000000000000000000000000
                S = 1


            class G(IntFlag):
                A = 1180591620717411303424


            def get(xs: list[int], t: tuple[int, ...], s: str, n: int) -> None:
                try:
                    print(xs[n])
                except IndexError as error:
                    print(error)
                try:
                    print(t[n])
                except IndexError as error:
                    print(error)
                try:
                    print(s[n])
                except IndexError as error:
                    print(error)
                try:
                    xs[n] = 1
                except IndexError as error:
                    print(error)
                try:
                    print(s * n)
                except OverflowError as error:
                    print(error)
                try:
                    print(range(3)[n])
                except IndexError as error:
                    print(error)
                try:
                    print(xs.pop(n))
                except (IndexError, OverflowError) as error:
                    print(error)
                try:
                    print(xs * n)
                except OverflowError as error:
                    print(error)


            def direct(xs: list[int], t: tuple[int, ...], s: str, n: E) -> None:
                try:
                    print(xs[n])
                except IndexError as error:
                    print(error)
                try:
                    print(t[n])
                except IndexError as error:
                    print(error)
                try:
                    print(s[n])
                except IndexError as error:
                    print(error)
                try:
                    xs[n] = 1
                except IndexError as error:
                    print(error)
                try:
                    print(s * n)
                except OverflowError as error:
                    print(error)
                try:
                    print(chr(n))
                except (OverflowError, ValueError) as error:
                    print(error)
                try:
                    print(xs.pop(n))
                except (IndexError, OverflowError) as error:
                    print(error)


            for n in [E.BIG, E.NEG, E.S, E.BIG.value, 2, G.A]:
                get([1, 2, 3], (4, 5, 6), 'abc', n)
            for e in E:
                direct([1, 2, 3], (4, 5, 6), 'abc', e)
        "},
    );
}

/// One instruction makes the digits of a member, and it has a limit.
#[test]
fn a_member_with_too_many_digits_is_refused() {
    let zeros = "0".repeat(80_000);
    let source = formatdoc! {"
        from enum import Enum

        class C(Enum):
            A = 0x1{zeros}
    "};
    assert_eq!(unsupported(&source), "a member of an Enum with this value");
}
