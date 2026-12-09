//! `isinstance` with a class of the program or a builtin type.

use indoc::indoc;

use super::{same_as_cpython, unsupported};

/// A test of an open class tests the range of the ids of the class and of
/// the classes that descend from it, and the checker narrows the value
/// after the test.
#[test]
fn isinstance_tests_a_class_of_the_program() {
    same_as_cpython(
        "isinstance_tests_a_class_of_the_program",
        indoc! {"
            from dataclasses import dataclass
            from enum import Enum

            class Animal:
                nome: str

                def __init__(self, nome: str) -> None:
                    self.nome = nome

            class Cachorro(Animal):
                def late(self) -> str:
                    return self.nome + ' late'

            class Gato(Animal):
                pass

            @dataclass
            class P:
                x: int

            class Cor(Enum):
                A = 1

            def descreve(a: Animal) -> str:
                if isinstance(a, Cachorro):
                    return a.late()
                return 'outro'

            def qual(v: object) -> str:
                if isinstance(v, Animal):
                    return 'animal ' + v.nome
                if isinstance(v, P):
                    return 'p ' + str(v.x)
                if isinstance(v, Cor):
                    return v.name
                return 'outro'

            print(descreve(Cachorro('rex')), descreve(Gato('tom')), descreve(Animal('x')))
            print(qual(Gato('g')), qual(P(3)), qual(Cor.A), qual(None), qual(3))
            c: Animal | None = None
            print(isinstance(c, Animal), isinstance(c, Cachorro))
            c = Cachorro('a')
            print(isinstance(c, Animal), isinstance(c, Cachorro), isinstance(c, Gato))
            print(isinstance(c, P), isinstance(Gato('a'), Animal), isinstance(P(1), P))
        "},
    );
}

/// A test of a class for a value of the class or `None` tests only for
/// `None`.
#[test]
fn isinstance_of_an_optional_object_tests_for_none() {
    same_as_cpython(
        "isinstance_of_an_optional_object_tests_for_none",
        indoc! {"
            class Animal:
                nome: str

                def __init__(self, nome: str) -> None:
                    self.nome = nome

            class Gato(Animal):
                pass

            def animal(a: Animal | None) -> bool:
                return isinstance(a, Animal)

            def gato(g: Gato | None) -> bool:
                return isinstance(g, Animal)

            print(animal(None), animal(Animal('a')), animal(Gato('g')))
            print(gato(None), gato(Gato('g')))
        "},
    );
}

/// A `bool` is an `int`, and an `int` is not a `float`.
#[test]
fn isinstance_tests_a_builtin_type() {
    same_as_cpython(
        "isinstance_tests_a_builtin_type",
        indoc! {"
            def tipo(v: object) -> str:
                if isinstance(v, bool):
                    return 'bool'
                if isinstance(v, float):
                    return 'float ' + str(v + 1.0)
                if isinstance(v, str):
                    return 'str ' + v.upper()
                if v is None:
                    return 'none'
                return 'outro'

            def valor(n: int) -> int | bool | str | None:
                if n > 2:
                    return n
                if n > 1:
                    return True
                if n > 0:
                    return 'um'
                return None

            print(tipo(True), tipo(1.5), tipo('a'), tipo(None), tipo(3))
            print(isinstance(True, int), isinstance(1, bool), isinstance(1, float))
            print(isinstance(1.0, float), isinstance('a', str), isinstance(None, str))
            print(isinstance([1], list), isinstance(3, object), isinstance(None, object))
            for i in range(4):
                v = valor(i)
                print(isinstance(v, int), isinstance(v, bool), isinstance(v, str))
            s: str | None = None
            xs: list[int] | None = None
            print(isinstance(s, str), isinstance(xs, list))
            s = 'a'
            xs = []
            print(isinstance(s, str), isinstance(xs, list))
        "},
    );
}

/// The value runs before the read of the class, which raises `NameError`
/// before the `class` statement.
#[test]
fn isinstance_reads_the_class_after_the_value() {
    same_as_cpython(
        "isinstance_reads_the_class_after_the_value",
        indoc! {"
            def valor() -> object:
                print('valor')
                return 1

            def f() -> bool:
                return isinstance(valor(), C)

            print(f())

            class C:
                pass
        "},
    );
}

#[test]
fn isinstance_of_an_object_with_int_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            def f(v: object) -> bool:
                return isinstance(v, int)
        "}),
        "isinstance of an object with int"
    );
}

#[test]
fn isinstance_finds_a_list_a_dict_and_a_set_of_any_type() {
    same_as_cpython(
        "isinstance_finds_a_list_a_dict_and_a_set_of_any_type",
        indoc! {"
            def kind(x: object) -> str:
                if isinstance(x, list):
                    return 'list'
                if isinstance(x, dict):
                    return 'dict'
                if isinstance(x, set):
                    return 'set'
                return 'other'


            def size(x: int | list[str] | dict[str, int]) -> int:
                if isinstance(x, list):
                    return len(x)
                if isinstance(x, dict):
                    return len(x) * 10
                return x


            def first(xs: list[int] | None) -> int:
                if isinstance(xs, list):
                    return xs[0]
                return -1


            print(kind([1]), kind(['a']), kind([[1.5]]), kind({'a': 1}), kind({1: [2]}))
            print(kind({1, 2}), kind({'a'}), kind(1), kind('a'), kind(None))
            print(size(['a', 'b']), size({'a': 1}), size(7))
            print(first([3]), first(None))
            xs = [1]
            print(isinstance(xs, list), isinstance(xs, dict), isinstance({1}, set))
        "},
    );
}

/// A list, a dict, or a set that `isinstance` finds in an object has the
/// methods of its class.
#[test]
fn isinstance_finds_a_list_a_dict_and_a_set_with_their_methods() {
    same_as_cpython(
        "isinstance_finds_a_list_a_dict_and_a_set_with_their_methods",
        indoc! {"
            def grow(x: object) -> None:
                if isinstance(x, list):
                    x.append(x[0])
                    print(x, x.pop(), x.count(x[0]))
                elif isinstance(x, dict):
                    print(x.get('a'), len(x), 1 in x)
                elif isinstance(x, set):
                    x.add(7)
                    print(len(x), 7 in x)


            grow([1, 2])
            grow(['a'])
            grow({'a': 1.5})
            grow({1: 'b'})
            grow({1, 2})
        "},
    );
}

/// An item of a list, a dict, or a set that `isinstance` finds may be any
/// object, in a variable, in a list or a tuple, or as the target of `for`.
#[test]
fn isinstance_finds_items_of_any_type() {
    same_as_cpython(
        "isinstance_finds_items_of_any_type",
        indoc! {"
            def show(x: object) -> None:
                if isinstance(x, list):
                    y = x[0]
                    print(y, [y, 1], (x[-1], 'a'), y == 5)
                elif isinstance(x, dict):
                    for k in x:
                        print(k)
                    for k, v in x.items():
                        print(k, v)
                elif isinstance(x, set):
                    for item in x:
                        print(item)


            show([5, 'b'])
            show([[1.5]])
            show({'a': 1, 2: 'b'})
            show({3})
        "},
    );
}

/// The hash of an item that `isinstance` finds is the hash of its value,
/// and an item without one raises `TypeError` when it runs.
#[test]
fn isinstance_finds_items_with_a_hash_or_without_one() {
    same_as_cpython(
        "isinstance_finds_items_with_a_hash_or_without_one",
        indoc! {"
            def keys(x: object) -> None:
                if isinstance(x, list):
                    print(hash(x[0]) == hash(1))
                    d = {(x[0], 2): 'a'}
                    print(d[(1, 2)], {x[0], 3})
                    print({x[-1]: 1})


            keys([1, 'b'])
            keys([1, [2]])
        "},
    );
}

/// In the `else` of `isinstance(x, list)`, `x` may still be an object of
/// any other class, as a `range` or a `frozenset`.
#[test]
fn isinstance_leaves_any_other_class_in_the_else() {
    same_as_cpython(
        "isinstance_leaves_any_other_class_in_the_else",
        indoc! {"
            def show(x: object) -> None:
                if isinstance(x, list):
                    print('list', x)
                else:
                    print('other', x, x == x, str(x))


            show([1])
            show(range(2))
            show(frozenset([1, 2]))
            show(3)
        "},
    );
}

/// `isinstance` finds a `frozenset` and a `range` with their methods.
#[test]
fn isinstance_finds_a_frozenset_and_a_range() {
    same_as_cpython(
        "isinstance_finds_a_frozenset_and_a_range",
        indoc! {"
            def show(x: object) -> None:
                if isinstance(x, frozenset):
                    print('frozenset', len(x), 2 in x, 7 in x)
                elif isinstance(x, range):
                    print('range', len(x), x[1], x[-1])
                else:
                    print('other', x)


            show(frozenset([1, 2]))
            show(range(3, 9, 2))
            show({1, 2})
            show([1])
            r = range(2)
            print(isinstance(r, range), isinstance(r, frozenset), isinstance('a', range))
        "},
    );
}

#[test]
fn isinstance_finds_a_tuple_of_any_type() {
    same_as_cpython(
        "isinstance_finds_a_tuple_of_any_type",
        indoc! {"
            from typing import NamedTuple

            class P(NamedTuple):
                x: int
                y: int

            def testa(x: object) -> bool:
                return isinstance(x, tuple)

            def args(*xs: int) -> bool:
                return testa(xs)

            def opcional(x: tuple[int, int] | None) -> bool:
                return isinstance(x, tuple)

            def par(p: P) -> bool:
                return isinstance(p, tuple)

            print(testa(()), testa((1, 'a')), testa(tuple([1])), testa(tuple(range(20))))
            print(testa(P(1, 2)), testa(divmod(5, 2)), args(), args(1))
            print(testa(None), testa(1), testa(1.5), testa('a'), testa([1]), testa({1: 2}))
            print(testa({1}), testa(range(3)), testa(testa), testa(ValueError('a')))
            print(opcional(None), opcional((1, 2)), par(P(1, 2)))
            print(isinstance(1, tuple), isinstance('a', (int, tuple)), isinstance((1,), (int, tuple)))
            T = tuple
            print(isinstance((1,), T), isinstance([1], T))
        "},
    );
}

#[test]
fn isinstance_of_a_tuple_narrows_a_union() {
    same_as_cpython(
        "isinstance_of_a_tuple_narrows_a_union",
        indoc! {"
            class No:
                def __init__(self, v: int | tuple[int, int]) -> None:
                    self.v = v

                def soma(self) -> int:
                    if isinstance(self.v, tuple):
                        a, b = self.v
                        return a + b + self.v[0]
                    return self.v

            def estado(novo: int | str | tuple[str, ...] | None) -> None:
                if novo is not None:
                    if isinstance(novo, tuple):
                        for s in novo:
                            print(s.upper())
                    elif isinstance(novo, int):
                        print(abs(novo))
                    else:
                        print(novo)

            def objeto(x: object) -> None:
                if isinstance(x, tuple):
                    print(len(x), x, x[0:1], x == (1, 'a'))
                    for y in x:
                        print(y)
                else:
                    print('outro', x)

            estado(-1)
            estado('a')
            estado(('b', 'c'))
            estado(None)
            print(No(1).soma(), No((2, 3)).soma(), No((True, 3)).soma())
            objeto((1, 'a'))
            objeto(())
            objeto([1])
            xs: list[int | tuple[int, str]] = [1, (2, 'a'), (3, 'b')]
            print([x[0] + 1 for x in xs if isinstance(x, tuple) and x[1] == 'a'])
        "},
    );
}

/// `isinstance` with a tuple of classes, nested or empty too, tests each
/// class, after the check of every name of the tuple.
#[test]
fn isinstance_tests_each_class_of_a_tuple() {
    same_as_cpython(
        "isinstance_tests_each_class_of_a_tuple",
        indoc! {"
            from dataclasses import dataclass


            @dataclass
            class A:
                x: int


            @dataclass
            class B(A):
                pass


            @dataclass
            class C:
                y: str


            def f(x: int | str) -> bool:
                return isinstance(x, (int, float))


            def g(v: int | str | float | None | A | C) -> str:
                if isinstance(v, (int, float)):
                    return 'número ' + str(v)
                if isinstance(v, (str, (A,))):
                    return 'texto ou A ' + str(v)
                if isinstance(v, ()):
                    return 'nunca'
                return 'outro ' + str(v)


            def h(x: int) -> bool:
                return isinstance(x, (int, D))


            print(f(1), f('a'), isinstance(None, (int, str)))
            vs: list[int | str | float | None | A | C] = [1, 2.5, 'a', None, A(1), B(2), C('c')]
            for v in vs:
                print(g(v), isinstance(v, (bool, C)), isinstance(v, (A, B)), isinstance(v, (object,)))
            print(h(1))


            class D:
                pass
        "},
    );
}

/// The test of a class in the middle of a tree takes the class and the
/// classes that descend from it, and no sibling. A call dispatches to the
/// method of the nearest class that defines it.
#[test]
fn isinstance_tests_a_class_in_the_middle_of_a_tree() {
    same_as_cpython(
        "isinstance_tests_a_class_in_the_middle_of_a_tree",
        indoc! {"
            class A:
                def nome(self) -> str:
                    return 'A'


            class B(A):
                def nome(self) -> str:
                    return 'B'


            class C(B):
                pass


            class D(A):
                def nome(self) -> str:
                    return 'D'


            class E(C):
                def nome(self) -> str:
                    return 'E'


            def testa(x: object) -> None:
                print(isinstance(x, A), isinstance(x, B), isinstance(x, C), isinstance(x, D))


            def talvez(x: B | None) -> None:
                print(isinstance(x, C), isinstance(x, E), x is None)


            xs: list[A] = [A(), B(), C(), D(), E()]
            for x in xs:
                print(x.nome())
                testa(x)
            testa(1)
            testa('a')
            testa(None)
            talvez(B())
            talvez(C())
            talvez(E())
            talvez(None)
        "},
    );
}

/// `isinstance` with a class value tests the ids of the class and of its
/// descendants, and no class of the program descends from `type`.
#[test]
fn isinstance_takes_a_class_value() {
    same_as_cpython(
        "isinstance_takes_a_class_value",
        indoc! {"
            from enum import Enum, IntEnum, StrEnum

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

            class C:
                pass

            def go(o: object) -> object:
                return o

            def check(x: object, c: type[A]) -> bool:
                return isinstance(x, c)

            xs: list[object] = [A(), B(), C(), 1, 'a', None, Cor.R, N.A, S.P, A, [1]]
            for x in xs:
                print(check(x, A), check(x, B), isinstance(x, type), isinstance(x, A))
            print(isinstance(A(), type), isinstance(A, type), isinstance(go(int), type), isinstance(Cor, type))
            c: type[A] = B
            print(isinstance(B(), c), isinstance(A(), c))
        "},
    );
}

/// `issubclass` takes two classes of the program, or `object`, and an
/// object raises `TypeError` after `isinstance(x, type)` lets it through.
#[test]
fn issubclass_takes_classes_of_the_program() {
    same_as_cpython(
        "issubclass_takes_classes_of_the_program",
        indoc! {"
            class A:
                pass

            class B(A):
                pass

            class C(B):
                pass

            class D:
                pass

            def sub(b: type[A], a: type[A]) -> bool:
                return issubclass(b, a)

            cs: list[type[A]] = [A, B, C]
            for b in cs:
                print([sub(b, a) for a in cs], issubclass(b, object), issubclass(b, A))
            print(issubclass(B, A), issubclass(A, B), issubclass(D, object), issubclass(C, C))

            def is_regex(lexer: A) -> bool:
                return isinstance(lexer, type) and issubclass(lexer, B)

            print(is_regex(A()), is_regex(C()))
        "},
    );
}

/// `issubclass` of a builtin, a `TypedDict` or an `Enum` and a class of the
/// program gives `False`, whatever the program reads before it.
#[test]
fn issubclass_of_a_builtin_and_a_class_of_the_program_is_false() {
    same_as_cpython(
        "issubclass_of_a_builtin_and_a_class_of_the_program_is_false",
        indoc! {"
            from enum import Enum
            from typing import TypedDict

            class A:
                pass

            class P(TypedDict):
                x: int

            class Cor(Enum):
                RED = 1

            print(issubclass(int, A), issubclass(P, A), issubclass(Cor, A))
            x: object = 3
            print(issubclass(type(x), A), issubclass(int, object))
            print(A)
            print(issubclass(str, A))
        "},
    );
}

/// `issubclass` with a builtin other than `object` is unsupported.
#[test]
fn issubclass_with_a_builtin_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            class A:
                pass

            print(issubclass(A, int))
        "}),
        "issubclass with this class"
    );
}

#[test]
fn a_named_tuple_as_an_object_keeps_its_class_after_isinstance() {
    same_as_cpython(
        "a_named_tuple_as_an_object_keeps_its_class_after_isinstance",
        indoc! {"
            from typing import NamedTuple
            class P(NamedTuple):
                x: int
                y: str
            def f(x: object) -> None:
                if isinstance(x, tuple):
                    print(len(x), x[0], x[1:], list(x), tuple(x), sorted([str(y) for y in x]))
                    for y in x:
                        print(y)
                    a, *b = x
                    print(x, a, b, f'{x}', str(x), [x], x == (1, 'a'), 1 in x)
                    o: object = x
                    print(o)
            def k(x: int | tuple[int, str]) -> None:
                if isinstance(x, tuple):
                    a, b = x
                    print(x[0], a, b, x, [x], len(x))
                    ys: list[object] = [x]
                    print(ys)
            f((1, 'a')); f(P(1, 'a')); k(P(1, 'a')); k((2, 'b'))
        "},
    );
}
