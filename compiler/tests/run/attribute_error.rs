//! The name that the traceback of an `AttributeError` suggests.

use std::fmt::Write;

use indoc::indoc;

use crate::{same_as_cpython, unsupported};

/// The traceback looks at the fields when the program writes it.
#[test]
fn the_attribute_error_suggests_a_field_with_a_value() {
    same_as_cpython(
        "the_attribute_error_suggests_a_field_with_a_value_1",
        indoc! {"
            class C:
                def __init__(self) -> None:
                    self.saldos = 1
            class D(C):
                def f(self) -> None:
                    self.saldo = 2
            D().saldo
        "},
    );
    same_as_cpython(
        "the_attribute_error_suggests_a_field_with_a_value_2",
        indoc! {"
            class C:
                def f(self) -> None:
                    self.saldo = 2
                    self._saldo = 2
                    self.n = 3
            c = C()
            try:
                print(c.saldo)
            except AttributeError as e:
                print(e)
                c.f()
                del c.saldo
                raise
        "},
    );
    same_as_cpython(
        "the_attribute_error_suggests_a_field_with_a_value_3",
        indoc! {"
            class C:
                x1: int
                def f(self) -> None:
                    self.x1 = 2
            class D(C):
                def f(self) -> None:
                    self.x1 = 2
                    self.x2 = 2
                    self.x3 = 2
            class E(C):
                x2 = 1
            def r(c: C) -> int:
                return c.x1
            for c in [C(), D(), E()]:
                try:
                    r(c)
                except AttributeError as e:
                    print(e)
                    if isinstance(c, D):
                        c.f()
                        del c.x1
                        del c.x2
                    if not isinstance(c, C):
                        raise
                    last = e
                    if isinstance(c, D):
                        try:
                            r(c)
                        finally:
                            r(E())
        "},
    );
    same_as_cpython(
        "the_attribute_error_suggests_a_field_with_a_value_4",
        indoc! {"
            class C:
                def __init__(self) -> None:
                    self.x2 = 1
                def f(self) -> None:
                    self.x1 = 1
            class D:
                def __init__(self) -> None:
                    self.y2 = 1
                    self.x9 = 2
                def f(self) -> None:
                    self.x1 = 1
            def r(c: C | D) -> int:
                return c.x1
            try:
                r(C())
            finally:
                r(D())
        "},
    );
    same_as_cpython(
        "the_attribute_error_suggests_a_field_with_a_value_5",
        indoc! {"
            class C:
                def __init__(self) -> None:
                    self._x1 = 1
                    self.x12 = 1
                def f(self) -> None:
                    self.x1 = 1
                def g(self) -> None:
                    self.x1 += 1
            def k(self: C) -> None:
                self.x1 += 1
            try:
                C().g()
            finally:
                k(C())
        "},
    );
    same_as_cpython(
        "the_attribute_error_suggests_a_field_with_a_value_6",
        indoc! {"
            class C:
                def f(self) -> None:
                    self.saldo = lambda: 2
                    self.saldo2 = 2
            c = C()
            c.f()
            d = C()
            d.f()
            del d.saldo
            print(c.saldo())
            print(d.saldo())
        "},
    );
    same_as_cpython(
        "the_attribute_error_suggests_a_field_with_a_value_7",
        indoc! {"
            class E1(Exception):
                def set(self) -> None:
                    self.linha = 1
                    self.linhas = 2
            e = E1('x')
            e.set()
            del e.linha
            try:
                raise e
            except E1 as x:
                print(x.linha)
        "},
    );
}

/// CPython hides such a name unless the `self` of the frame is the object.
#[test]
fn the_attribute_error_suggests_a_name_with_an_underscore_of_self() {
    same_as_cpython(
        "the_attribute_error_suggests_a_name_with_an_underscore_of_self_1",
        indoc! {"
            class C:
                def __init__(self) -> None:
                    self.saldos = 1
                def g(self) -> int:
                    return self.saldo
                def f(self) -> None:
                    self.saldo = 2
                    self._saldo = 2
                    self.sald = 2
            c = C()
            try:
                c.f()
                del c.saldo
                c.g()
            finally:
                del c.sald
        "},
    );
    same_as_cpython(
        "the_attribute_error_suggests_a_name_with_an_underscore_of_self_2",
        indoc! {"
            class C:
                def f(self) -> None:
                    self.saldo = 2
                    self._saldo = 2
                def g(self, other: 'C') -> None:
                    print(other.saldo)
            c = C()
            c.f()
            del c.saldo
            import math
            try:
                c.g(c)
            finally:
                d = C()
                d.f()
                del d.saldo
                c.g(d)
        "},
    );
    same_as_cpython(
        "the_attribute_error_suggests_a_name_with_an_underscore_of_self_3",
        indoc! {"
            class C:
                def f(self) -> None:
                    self.__x1 = 1
                    self.__x2 = 1
                def g(self) -> None:
                    print(self.__x1)
            c = C()
            try:
                c.g()
            finally:
                c.f()
                d = C()
                C.g(d)
        "},
    );
    same_as_cpython(
        "the_attribute_error_suggests_a_name_with_an_underscore_of_self_4",
        indoc! {"
            from typing import Iterator
            class C:
                def __init__(self) -> None:
                    self._x1 = 1
                def f(self) -> None:
                    self.x1 = 1
                def gen(self) -> list[int]:
                    return list(self.x1 for _ in range(2))
                def lam(self) -> int:
                    return (lambda: self.x1)()
                def yi(self, o: 'C') -> Iterator[int]:
                    yield 1
                    yield o.x1
                def w(self, o: 'C') -> list[int]:
                    return [o.x1 for _ in range(2)]
            c = C()
            def t(i: int) -> None:
                if i == 0:
                    c.gen()
                elif i == 1:
                    c.lam()
                elif i == 2:
                    for i in c.yi(c):
                        print(i)
                elif i == 3:
                    c.w(c)
                elif i == 4:
                    c.w(C())
            def r(i: int) -> None:
                try:
                    t(i)
                finally:
                    if i < 4:
                        r(i + 1)
            r(0)
        "},
    );
    same_as_cpython(
        "the_attribute_error_suggests_a_name_with_an_underscore_of_self_5",
        indoc! {"
            class C:
                def f(self) -> None:
                    self.ab = 1
                    self.ac = 1
                    self.ad = 1
                @property
                def ae(self) -> int:
                    return self.ab
                @staticmethod
                def a_(self: 'C') -> int:
                    return self.ab
            try:
                C().ae
            finally:
                C.a_(C())
        "},
    );
}

#[test]
fn the_attribute_error_of_a_class_suggests_an_attribute_of_the_class() {
    same_as_cpython(
        "the_attribute_error_of_a_class_suggests_an_attribute_of_the_class_1",
        indoc! {"
            from typing import ClassVar
            class Conta:
                limite: ClassVar[int]
                def limites(self) -> int:
                    return 0
            try:
                print(Conta.limite)
            finally:
                print(Conta().limite)
            Conta.limite = 1
        "},
    );
    same_as_cpython(
        "the_attribute_error_of_a_class_suggests_an_attribute_of_the_class_2",
        indoc! {"
            from typing import ClassVar
            from dataclasses import dataclass, field, InitVar
            @dataclass
            class P:
                limite: ClassVar[int]
                limita: int
                limits: list[int] = field(default_factory=list)
                z: int = 1
                limit: InitVar[int] = 3
                def __post_init__(self, limit: int) -> None:
                    pass
            try:
                print(P.limite)
            finally:
                print(P(1).limite)
            P.limite = 1
        "},
    );
    same_as_cpython(
        "the_attribute_error_of_a_class_suggests_an_attribute_of_the_class_3",
        indoc! {"
            from typing import ClassVar
            from dataclasses import dataclass, field, InitVar
            @dataclass
            class P:
                limite: ClassVar[int]
                limita: int
                limits: list[int] = field(default_factory=list)
                limitx: int = 1
            try:
                print(P.limite)
            finally:
                print(P(1).limite)
            P.limite = 1
        "},
    );
    same_as_cpython(
        "the_attribute_error_of_a_class_suggests_an_attribute_of_the_class_4",
        indoc! {"
            from typing import ClassVar
            class C:
                lim: ClassVar[int]
                _lim: int = 1
                lim_: int = 1
                @classmethod
                def f(cls) -> int:
                    return cls.lim
            class D(C):
                lim1 = 2
                li: ClassVar[int]
            def t(c: type[C]) -> int:
                return c.lim
            try:
                D.f()
            finally:
                try:
                    t(C)
                finally:
                    D.li = 3
                    t(D)
        "},
    );
    same_as_cpython(
        "the_attribute_error_of_a_class_suggests_an_attribute_of_the_class_5",
        indoc! {"
            n: list[int] = []
            class C:
                for val in n:
                    pass
                vals: list[int] = n
            print(C.val)
        "},
    );
}

#[test]
fn the_attribute_error_suggests_an_attribute_of_an_exception() {
    same_as_cpython(
        "the_attribute_error_suggests_an_attribute_of_an_exception_1",
        indoc! {"
            class Err(OSError):
                def f(self) -> None:
                    self.character_written = 1
                    self.err = 1
                    self.file_name = 1
                    self.arg = 1
                    self.texts = 1
            e = Err('a')
            def g(e: Err) -> None:
                try:
                    print(e.character_written)
                finally:
                    try:
                        print(e.file_name)
                    finally:
                        try:
                            print(e.arg)
                        finally:
                            print(e.texts)
            g(e)
        "},
    );
    same_as_cpython(
        "the_attribute_error_suggests_an_attribute_of_an_exception_2",
        indoc! {"
            class Err(Exception):
                def f(self) -> None:
                    self.add_notes = 1
                    self.cause = 1
                def g(self) -> None:
                    try:
                        print(self.cause)
                    finally:
                        print(self.add_notes)
            Err('a').g()
        "},
    );
}

#[test]
fn the_attribute_error_in_init_suggests_no_later_field() {
    same_as_cpython(
        "the_attribute_error_in_init_suggests_no_later_field_1",
        indoc! {"
            class A:
                def __init__(self) -> None:
                    print(self.total)
                    self.total = 1
                    self.totals = 2
                    self.totaly = 2
            A()
        "},
    );
    same_as_cpython(
        "the_attribute_error_in_init_suggests_no_later_field_2",
        indoc! {"
            class B:
                def __init__(self) -> None:
                    print(self.total)
                    self.total = 1
            class A(B):
                def __init__(self) -> None:
                    super().__init__()
                    self.totals = 2
            A()
        "},
    );
    same_as_cpython(
        "the_attribute_error_in_init_suggests_no_later_field_3",
        indoc! {"
            class C:
                count = 0
                def __init__(self) -> None:
                    self.count += 1
                    self.conta = 1
            print(C().count)
        "},
    );
}

/// CPython suggests nothing among 750 names.
#[test]
fn the_attribute_error_of_a_long_class_suggests_nothing() {
    for (case, names) in [(1, 760), (2, 747)] {
        let mut source = "class C:\n".to_owned();
        for i in 0..names {
            writeln!(source, "    a{i} = {i}").expect("a write to a str");
        }
        source.push_str(indoc! {"
            \x20   def f(self) -> None:
                    self.a = 1
                    self.b = 2
                    self.a_b = 3

            c = C()
            try:
                print(c.a)
            finally:
                c.f()
                del c.a
                print(c.a)
        "});
        same_as_cpython(
            &format!("the_attribute_error_of_a_long_class_{case}"),
            &source,
        );
    }
}

#[test]
fn an_attribute_error_with_a_self_in_the_body_of_a_class_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            class C:
                def __init__(self) -> None:
                    self._x1 = 1
                def f(self) -> None:
                    self.x1 = 1
            c = C()
            class D:
                self: C = c
                print(self.x1)
        "}),
        "a name self in the body of a class"
    );
}
