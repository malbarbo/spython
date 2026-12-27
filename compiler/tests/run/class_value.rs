//! The class as a value.

use indoc::{formatdoc, indoc};

use super::{same_as_cpython, unsupported};

/// A class is a value with a name, a module and the `repr` of `type`.
#[test]
fn a_class_is_a_value() {
    same_as_cpython(
        "a_class_is_a_value",
        indoc! {r#"
            from dataclasses import dataclass
            from typing import NamedTuple

            class A:
                k = 1

            class B(A):
                pass

            @dataclass
            class D:
                x: int

            class P(NamedTuple):
                x: int

            def same(c: type[A]) -> type[A]:
                return c

            def maybe(c: type[A] | None) -> None:
                print(c)

            def show() -> None:
                print(A, A.__name__)

            def go(o: object) -> object:
                return o

            x = A
            xs: list[type[A]] = [A, B]
            ys: list[object] = [B, 1]
            print(A, B, D, P, x, repr(A), str(B), f'{A}', f'{A!r:>20}|', [A, B], (D,))
            print('%s %r' % (A, B), ys, A.k, bool(A), A or 1)
            print(A is A, A is B, x is A, A == A, A != B, same(B) is B, go(A) == go(A), go(A) == B)
            print(A.__name__, B.__qualname__, D.__module__, P.__name__, x.__name__, same(B).__name__)
            for y in xs:
                print(y, y.__name__, y.__module__)
            maybe(None)
            maybe(B)
            show()
            print('%d' % go(A))
        "#},
    );
}

/// A builtin class is a value too, with one object for each name.
#[test]
fn a_builtin_class_is_a_value() {
    same_as_cpython(
        "a_builtin_class_is_a_value",
        indoc! {"
            class A:
                pass

            x = int
            ys: list[object] = [str, 1]
            print(int, str, list, dict, set, tuple, float, bool, object, type, range, frozenset)
            print(x is int, int is int, int == str, int is not float, repr(x), [int, A], ys)
            print(int.__name__, list.__qualname__, dict.__module__, x.__name__, ValueError)
        "},
    );
}

/// `type(x)` and `x.__class__` give the class of a value, which is a
/// builtin for a value of the prelude.
#[test]
fn type_gives_the_class_of_a_value() {
    same_as_cpython(
        "type_gives_the_class_of_a_value",
        indoc! {"
            from dataclasses import dataclass
            from enum import Enum, IntEnum, StrEnum
            from typing import NamedTuple

            class Cor(Enum):
                R = 1

            class N(IntEnum):
                A = 1

            class S(StrEnum):
                P = 'p'

            class A:
                pass

            class B(A):
                pass

            @dataclass
            class D:
                x: int

            class P(NamedTuple):
                x: int

            def f(x: int) -> int:
                return x

            def go(o: object) -> object:
                return o

            def gs(s: str) -> str:
                return s

            a: A = B()
            print(type(1), type(1.5), type(True), type('a'), type(None), type(f), type([1]), type((1, 'a')))
            print(type({1: 2}), type({1}), type(range(3)), type(zip([1], [2])))
            print(type(a), type(A()), type(D(1)), type(P(1)), type(Cor.R), type(N.A), type(S.P), type(Cor))
            print(type(go(1)), type(go(True)), type(go('a')), type(go(S.P)), type(go(N.A)), type(go(None)))
            print(type(go(a)), type(go(Cor.R)), type(go(A)), type(go(Cor)), type(gs(S.P)), type(gs('x')))
            print(type(a) is B, type(a) is A, type(a) == B, a.__class__, a.__class__.__name__, type(type(a)))
            print(type(a).__name__, type(go(N.A)).__name__, type(A), type(int), type(frozenset([1])))
            print(type(map(f, [1])), type(filter(f, [1])), type(reversed([1])), type(enumerate([1])))
            print(type({1: 2}.keys()))
        "},
    );
}

/// A call of a class value makes an object of the class that the value
/// holds, whose `__init__` takes the arguments.
#[test]
fn a_call_of_a_class_value_makes_an_object_of_its_class() {
    same_as_cpython(
        "a_call_of_a_class_value_makes_an_object_of_its_class",
        indoc! {"
            from dataclasses import dataclass

            class Animal:
                def __init__(self, nome: str) -> None:
                    self.nome = nome

                def fala(self) -> str:
                    return self.nome + ' ...'

            class Cachorro(Animal):
                def __init__(self, nome: str, raca: str = 'vira-lata') -> None:
                    super().__init__(nome)
                    self.raca = raca

                def fala(self) -> str:
                    return self.nome + ' au ' + self.raca

            class Gato(Animal):
                def fala(self) -> str:
                    return self.nome + ' miau'

            @dataclass
            class P:
                x: int
                y: int = 0

            @dataclass
            class Q(P):
                z: int = 5

            def make(c: type[Animal], nome: str) -> Animal:
                return c(nome)

            def mk(c: type[P]) -> P:
                return c(1, y=2)

            def show(c: type[Animal]) -> None:
                print(c(nome='kw').fala())

            for c in [Animal, Cachorro, Gato]:
                print(make(c, 'rex').fala())
                show(c)
            print(mk(P), mk(Q))
            a: Animal = Cachorro('bob')
            print(type(a)('clone').fala())
            x = Gato
            print(x('tom').fala())
        "},
    );
}

/// An arm of the call of a class value whose `__init__` does not take
/// the arguments raises the `TypeError` of CPython.
#[test]
fn a_call_of_a_class_value_raises_where_its_init_does_not_bind() {
    let lines = [
        "print(a(A, 1).x, a(C, 2).x, a(E, 3).x, akw(E).x, d(D), d(D2), type(o(O)))",
        "a(B, 1)",
        "a(F, 1)",
        "akw(C)",
        "akw(B)",
        "ax(C)",
        "a2(C)",
        "o(O2)",
    ];
    for line in lines {
        same_as_cpython(
            "a_call_of_a_class_value_raises_where_its_init_does_not_bind",
            &formatdoc! {"
                from dataclasses import dataclass

                class A:
                    def __init__(self, x: int, y: int = 1) -> None:
                        self.x = x

                class B(A):
                    def __init__(self, x: int, y: int, z: int) -> None:
                        super().__init__(x)

                class C(A):
                    def __init__(self, w: int) -> None:
                        super().__init__(w)

                class E(A):
                    pass

                class F(A):
                    def __init__(self, x: int, y: int, z: int, t: int) -> None:
                        super().__init__(x)

                @dataclass
                class D:
                    x: int = 0

                @dataclass
                class D2(D):
                    y: int = 1

                class O:
                    pass

                class O2(O):
                    def __init__(self, k: int) -> None:
                        pass

                def a(c: type[A], k: int) -> A:
                    return c(k)

                def akw(c: type[A]) -> A:
                    return c(1, y=2)

                def ax(c: type[A]) -> A:
                    return c(x=1)

                def a2(c: type[A]) -> A:
                    return c(1, 2)

                def d(c: type[D]) -> D:
                    return c(4)

                def o(c: type[O]) -> O:
                    return c()

                {line}
            "},
        );
    }
}

/// An arm of the call of a class value binds the keyword-only parameters
/// of its `__init__` by name alone, and raises the `TypeError` of CPython
/// where they do not take the arguments.
#[test]
fn a_call_of_a_class_value_binds_keyword_only_parameters() {
    let lines = [
        "print(two(K1).a, by_name(K1).b, one(K3).a, by_name(K4).b)",
        "two(K1)",
        "one(K2)",
        "two(K2)",
        "one(K3)",
        "by_name(K3)",
        "one(K4)",
    ];
    for line in lines {
        same_as_cpython(
            "a_call_of_a_class_value_binds_keyword_only_parameters",
            &formatdoc! {"
                class A:
                    def __init__(self, a: int, b: int = 0) -> None:
                        self.a = a
                        self.b = b

                class K1(A):
                    def __init__(self, a: int, *, b: int = 0) -> None:
                        super().__init__(a, b)

                class K2(A):
                    def __init__(self, a: int, b: int = 0, *, c: int) -> None:
                        super().__init__(a, b)

                class K3(A):
                    def __init__(self, *, a: int = 5, b: int = 0) -> None:
                        super().__init__(a, b)

                class K4(A):
                    def __init__(self, a: int, *, b: int = 7, c: int = 8, d: int) -> None:
                        super().__init__(a, b)

                def one(t: type[A]) -> A:
                    return t(1)

                def two(t: type[A]) -> A:
                    return t(1, 2)

                def by_name(t: type[A]) -> A:
                    return t(1, b=2)

                {line}
            "},
        );
    }
}

/// An arm of the call of a class value binds the positional-only
/// parameters of its `__init__` by place alone, and raises the
/// `TypeError` of CPython where an argument by name gives one.
#[test]
fn a_call_of_a_class_value_binds_positional_only_parameters() {
    let lines = [
        "print(one(Q1).a, by_name(Q1).b, one(Q2).a, two(Q2).b, one(Q3).a)",
        "by_name(Q2)",
        "all_by_name(Q1)",
        "all_by_name(Q2)",
        "all_by_name(Q3)",
        "two(Q3)",
        "none(Q1)",
    ];
    for line in lines {
        same_as_cpython(
            "a_call_of_a_class_value_binds_positional_only_parameters",
            &formatdoc! {"
                class A:
                    def __init__(self, a: int = 0, b: int = 0) -> None:
                        self.a = a
                        self.b = b

                class Q1(A):
                    def __init__(self, a: int, /, b: int = 0) -> None:
                        super().__init__(a, b)

                class Q2(A):
                    def __init__(self, a: int, b: int = 0, /) -> None:
                        super().__init__(a, b)

                class Q3(A):
                    def __init__(self, /, a: int, *, c: int = 3) -> None:
                        super().__init__(a, c)

                def none(t: type[A]) -> A:
                    return t()

                def one(t: type[A]) -> A:
                    return t(1)

                def two(t: type[A]) -> A:
                    return t(1, 2)

                def by_name(t: type[A]) -> A:
                    return t(1, b=2)

                def all_by_name(t: type[A]) -> A:
                    return t(b=2, a=1)

                {line}
            "},
        );
    }
}

/// A call of a class value whose arm is a dataclass with keyword-only
/// fields is unsupported.
#[test]
fn a_call_of_a_class_value_of_a_dataclass_with_keyword_only_fields_is_unsupported() {
    let classes = [
        "@dataclass(kw_only=True)\nclass D(A):\n    y: int = 0",
        "@dataclass\nclass D(A):\n    _: KW_ONLY\n    y: int = 0",
        "@dataclass\nclass D(A):\n    y: int = field(default=0, kw_only=True)",
    ];
    for class in classes {
        assert_eq!(
            unsupported(&formatdoc! {"
                from dataclasses import KW_ONLY, dataclass, field

                @dataclass
                class A:
                    x: int

                {class}

                def make(t: type[A]) -> A:
                    return t(1)
            "}),
            "a call of a class value of a dataclass with keyword-only fields"
        );
    }
}

/// A class value reads the attributes and calls the `classmethod` and
/// the `staticmethod` of the class that it holds.
#[test]
fn a_class_value_reads_the_attributes_of_its_class() {
    same_as_cpython(
        "a_class_value_reads_the_attributes_of_its_class",
        indoc! {"
            from typing import ClassVar

            class Lexer:
                name: ClassVar[str] = 'base'
                aliases: ClassVar[list[str]] = []
                priority = 1

                def __init__(self, text: str) -> None:
                    self.text = text

                @classmethod
                def make(cls, text: str) -> 'Lexer':
                    return cls(text.upper())

                @staticmethod
                def describe(n: int) -> str:
                    return 'base ' + str(n)

                @classmethod
                def label(cls) -> str:
                    return cls.name + '!'

            class Python(Lexer):
                name = 'python'
                aliases = ['py']

                @staticmethod
                def describe(n: int) -> str:
                    return 'python ' + str(n)

            class Ruby(Lexer):
                name = 'ruby'
                priority = 3

            lexers: list[type[Lexer]] = [Lexer, Python, Ruby]
            for c in lexers:
                print(c.name, c.aliases, c.priority, c.__name__, c.label(), c.describe(2))
                print(type(c.make('x')).__name__, c.make('abc').text, c('q').text)
            x = Python
            print(x.name, x.label(), x.describe(5), x.make('k').text)
        "},
    );
}

/// A method of an object through a class value is unsupported, since
/// CPython calls the method of the class of the value.
#[test]
fn a_method_of_an_object_through_a_class_value_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            class A:
                def m(self) -> int:
                    return 1

            def f(c: type[A]) -> int:
                return c.m(A())
        "}),
        "a call of this method of a class value"
    );
}

/// A class value from `type(self)`, from a `ClassVar[type[A]]` read
/// through an object and from a call runs before the arguments, and a
/// test of `isinstance` narrows a union of a class value and an object.
#[test]
fn a_class_value_comes_from_an_attribute_or_a_call() {
    same_as_cpython(
        "a_class_value_comes_from_an_attribute_or_a_call",
        indoc! {"
            from typing import ClassVar

            class A:
                kind: ClassVar[type['A']]

                def __init__(self, n: int = 0) -> None:
                    self.n = n

                def clone(self) -> 'A':
                    return type(self)(self.n + 1)

                def same(self, other: 'A') -> bool:
                    return type(self) == type(other)

                @classmethod
                def make(cls) -> 'A':
                    return cls(7)

                def made(self) -> 'A':
                    return self.kind(3)

            class B(A):
                pass

            A.kind = A
            B.kind = B

            def g() -> type[A]:
                print('g')
                return B

            def h() -> int:
                print('h')
                return 5

            def pick(x: type[A] | A) -> str:
                if isinstance(x, A):
                    return 'object'
                return x.__name__

            b = B(1)
            print(type(b.clone()).__name__, b.clone().n, b.same(B()), b.same(A()), type(B.make()).__name__)
            print(g()(h()).n, type(b.made()).__name__, type(A().made()).__name__, pick(B), pick(b))
            print(type(zip([1])) is type(zip([1], [2])), type(reversed('a')) is type(reversed((1,))))
        "},
    );
}

/// The format of a class with a spec raises in `type.__format__`.
#[test]
fn a_format_of_a_class_with_a_spec_raises() {
    same_as_cpython(
        "a_format_of_a_class_with_a_spec_raises",
        indoc! {"
            class A:
                pass

            print(f'{A:>20}')
        "},
    );
}

/// The object of a class is a global that no assignment changes.
#[test]
fn an_assignment_to_an_attribute_of_a_class_value_is_unsupported() {
    let lines = [
        "x.__name__ = 'B'",
        "x.__name__ += 'B'",
        "A.__name__ = 'B'",
        "t.__name__ = 'B'",
        "t.__qualname__ += 'B'",
        "u.__module__ = 'B'",
    ];
    for line in lines {
        assert_eq!(
            unsupported(&formatdoc! {"
                class A:
                    pass

                x = A
                t: type = int
                u: type | A = A
                {line}
            "}),
            "this target"
        );
    }
}

/// `cls` in a `classmethod` is the class as a value.
#[test]
fn cls_is_the_class_as_a_value() {
    same_as_cpython(
        "cls_is_the_class_as_a_value",
        indoc! {"
            class A:
                @classmethod
                def f(cls) -> None:
                    print(cls, cls.__name__, cls is A)

                @classmethod
                def g(cls) -> type['A']:
                    return cls

            class B(A):
                pass

            A.f()
            B.f()
            print(B.g(), A.g() is A)
        "},
    );
}

#[test]
fn an_assignment_to_an_attribute_of_cls_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            class A:
                n = 0

                @classmethod
                def f(cls) -> None:
                    cls.n = 5


            A.f()
        "}),
        "this target"
    );
}

#[test]
fn an_assignment_to_cls_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            class A:
                @classmethod
                def f(cls) -> None:
                    cls = 3
                    print(cls)


            A.f()
        "}),
        "an assignment to cls"
    );
}
