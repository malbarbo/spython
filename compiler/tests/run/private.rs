//! The private names, as `__x`, which CPython changes in a class.

use indoc::indoc;

use crate::{same_as_cpython, unsupported_at};

#[test]
fn a_private_name_in_a_class_is_refused() {
    let refused = "a private name in a class".to_owned();
    // CPython reads `_C__x`, and gives 2.
    let global = indoc! {"
        __x = 1
        _C__x = 2


        class C:
            def f(self) -> int:
                return __x


        print(C().f())
    "};
    assert_eq!(unsupported_at(global), (refused.clone(), "__x"));
    let function = indoc! {"
        def __f() -> int:
            return 1


        class C:
            x: int = __f()


        print(C.x)
    "};
    assert_eq!(unsupported_at(function), (refused.clone(), "__f"));
    let parameter = indoc! {"
        class C:
            def f(self, __a: int) -> int:
                return 1


        print(C().f(1))
    "};
    assert_eq!(unsupported_at(parameter), (refused.clone(), "__a"));
    // CPython binds `_C__m`.
    let import = indoc! {"
        class C:
            def f(self) -> float:
                import math as __m
                return 1.0


        print(C().f())
    "};
    assert_eq!(unsupported_at(import), (refused.clone(), "__m"));
    let keyword = indoc! {"
        def f(**kw: int) -> None:
            print(kw)


        class C:
            def f(self) -> None:
                f(__k=1)


        C().f()
    "};
    assert_eq!(unsupported_at(keyword), (refused, "__k"));
}

#[test]
fn a_private_name_outside_a_class_keeps_its_name() {
    same_as_cpython(
        "private_outside",
        indoc! {"
            __x = 1


            class __C:
                __k = 3

                def __g(self) -> int:
                    return 2

                def f(self) -> int:
                    return self.__g() + self.__k


            class D(__C):
                pass


            def f(**kw: int) -> None:
                print(kw)


            print(__x, __C().f(), D().f())
            f(__k=1)
        "},
    );
}

#[test]
fn a_private_attribute_of_one_class_is_the_one_of_cpython() {
    same_as_cpython(
        "private_attribute",
        indoc! {"
            from dataclasses import dataclass
            from enum import Enum, IntEnum


            class Conta:
                __total = 0

                def __init__(self, saldo: int) -> None:
                    self.__saldo = saldo
                    Conta.__total += 1

                def __soma(self, outra: 'Conta') -> int:
                    return self.__saldo + outra.__saldo

                def soma(self, outra: 'Conta') -> int:
                    return self.__soma(outra)

                @property
                def saldo(self) -> int:
                    return self.__saldo

                @classmethod
                def total(cls) -> int:
                    return cls.__total


            class Poupanca(Conta):
                def __init__(self, saldo: int, taxa: int) -> None:
                    super().__init__(saldo)
                    self.__taxa = taxa

                def rende(self) -> list[int]:
                    return [self.__taxa * i for i in range(self.saldo)]


            class Outra:
                def __init__(self) -> None:
                    self.__saldo = 'x'

                def f(self) -> str:
                    return (lambda: self.__saldo)()


            @dataclass
            class P:
                x: int

                def __dobro(self) -> int:
                    return self.x * 2

                def f(self) -> int:
                    return self.__dobro()


            class Cor(Enum):
                AZUL = 1

                def __g(self) -> str:
                    return self.name

                def f(self) -> str:
                    return self.__g()


            class N(IntEnum):
                UM = 1

                def __g(self) -> int:
                    return self.value

                def f(self) -> int:
                    return self.__g()


            p = Poupanca(3, 2)
            print(p.soma(Conta(4)), p.rende(), Conta.total(), Outra().f())
            print(P(2), P(2).f(), Cor.AZUL.f(), N.UM.f())
        "},
    );
}

#[test]
fn the_error_of_a_private_attribute_has_the_name_of_cpython() {
    same_as_cpython(
        "private_attribute_error",
        indoc! {"
            class _No:
                def __init__(self, n: int) -> None:
                    if n > 0:
                        self.__valor = n
                    self.prox: _No | None = None

                def __muda(self) -> None:
                    self.prox = None

                def valor(self) -> int:
                    return self.__valor

                def segue(self) -> int:
                    if self.prox is not None:
                        self.__muda()
                        return self.prox.__valor
                    return 0

                def grava(self) -> None:
                    if self.prox is not None:
                        self.__muda()
                        self.prox.__valor = 1

                def chama(self) -> None:
                    if self.prox is not None:
                        self.__muda()
                        self.prox.__muda()


            a = _No(1)
            a.prox = _No(2)
            try:
                print(a.segue())
            except AttributeError as e:
                print(e)
            a.prox = _No(2)
            try:
                print(a.valor())
            except AttributeError as e:
                print(e)
            a.prox = _No(2)
            try:
                a.grava()
            except AttributeError as e:
                print(e)
            a.prox = _No(2)
            try:
                a.chama()
            except AttributeError as e:
                print(e)
            print(_No(0).valor())
        "},
    );
}

#[test]
fn a_private_attribute_that_cpython_changes_is_refused() {
    // CPython keeps `_B__x` and `_D__x` apart.
    let field = indoc! {"
        class B:
            def __init__(self) -> None:
                self.__x = 1


        class D(B):
            def __init__(self) -> None:
                super().__init__()
                self.__x = 2


        D()
    "};
    let base = "a private name that a base of the class has too".to_owned();
    assert_eq!(unsupported_at(field), (base.clone(), "self.__x"));
    let method = indoc! {"
        class B:
            def __g(self) -> int:
                return 1

            def f(self) -> int:
                return self.__g()


        class D(B):
            def __g(self) -> int:
                return 2


        print(D().f())
    "};
    assert_eq!(unsupported_at(method), (base, "__g"));
    // CPython raises `AttributeError` for each of these reads.
    let other = "a private attribute of another class".to_owned();
    let outside = indoc! {"
        class C:
            def __init__(self) -> None:
                self.__x = 1


        print(C().__x)
    "};
    assert_eq!(unsupported_at(outside), (other.clone(), "C().__x"));
    let subclass = indoc! {"
        class B:
            def __init__(self) -> None:
                self.__x = 1


        class D(B):
            def f(self) -> int:
                return self.__x


        print(D().f())
    "};
    assert_eq!(unsupported_at(subclass), (other.clone(), "self.__x"));
    let unrelated = indoc! {"
        class B:
            def __init__(self) -> None:
                self.__x = 1


        class C:
            def __init__(self) -> None:
                self.__x = 2

            def f(self, b: B) -> int:
                return b.__x


        print(C().f(B()))
    "};
    assert_eq!(unsupported_at(unrelated), (other, "b.__x"));
    // The `repr` of CPython is `C(_C__x=1)`.
    let dataclass = indoc! {"
        from dataclasses import dataclass


        @dataclass
        class C:
            __x: int


        print(C(1))
    "};
    assert_eq!(
        unsupported_at(dataclass),
        ("a private name of a field or a member".to_owned(), "__x")
    );
    let protocol = indoc! {"
        from typing import Protocol


        class P(Protocol):
            def __f(self) -> int: ...


        print(1)
    "};
    assert_eq!(
        unsupported_at(protocol),
        ("a private name in this class".to_owned(), "__f")
    );
    // The two are one attribute in CPython.
    let same = indoc! {"
        class C:
            def __init__(self) -> None:
                self.__x = 1
                self._C__x = 2

            def f(self) -> int:
                return self.__x


        print(C().f())
    "};
    assert_eq!(
        unsupported_at(same),
        (
            "a name that a private attribute has in CPython".to_owned(),
            "_C__x"
        )
    );
}
