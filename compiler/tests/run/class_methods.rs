//! The `staticmethod`, the `classmethod` and the `property` of a class.

use indoc::{formatdoc, indoc};

use super::{run, same_as_cpython, stops_with_limit, unsupported};

#[test]
fn a_staticmethod_runs_through_the_class_and_through_an_object() {
    same_as_cpython(
        "a_staticmethod_runs_through_the_class_and_through_an_object",
        indoc! {"
            class Temperatura:
                def __init__(self, c: float) -> None:
                    self.c = c

                @staticmethod
                def para_f(c: float, soma: float = 32.0) -> float:
                    return c * 9 / 5 + soma

                def em_f(self) -> float:
                    return self.para_f(self.c) + Temperatura.para_f(0.0, soma=1.0)


            class Sub(Temperatura):
                pass


            def eco(texto: str, valor: float) -> float:
                print(texto)
                return valor


            def falha(x: int) -> int:
                return x // (x - x)


            class Divide:
                @staticmethod
                def por_zero(x: int) -> int:
                    return falha(x)


            t = Temperatura(10.0)
            print(Temperatura.para_f(100.0), t.para_f(1.0), t.em_f())
            print(Sub.para_f(soma=eco('soma', 1.0), c=eco('c', 2.0)), Sub(3.0).para_f(3.0))
            Divide().por_zero(1)
        "},
    );
}

#[test]
fn a_staticmethod_runs_through_super() {
    same_as_cpython(
        "a_staticmethod_runs_through_super",
        indoc! {"
            class A:
                @staticmethod
                def dobro(x: int) -> int:
                    return 2 * x


            class B(A):
                @staticmethod
                def dobro(x: int) -> int:
                    return 3 * x

                def calcula(self, x: int) -> int:
                    return super().dobro(x) + B.dobro(x)


            print(B().calcula(5))
        "},
    );
}

#[test]
fn a_staticmethod_of_a_dataclass_runs() {
    same_as_cpython(
        "a_staticmethod_of_a_dataclass_runs",
        indoc! {"
            from dataclasses import dataclass


            @dataclass
            class P:
                x: int

                @staticmethod
                def origem() -> 'P':
                    return P(0)

                def mais(self) -> 'P':
                    return P(self.x + self.origem().x + 1)


            print(P.origem(), P(2).mais())
        "},
    );
}

#[test]
fn a_call_of_a_staticmethod_before_the_class_raises() {
    same_as_cpython(
        "a_call_of_a_staticmethod_before_the_class_raises",
        indoc! {"
            def usa() -> int:
                return C.f(1)


            print(usa())


            class C:
                @staticmethod
                def f(x: int) -> int:
                    return x
        "},
    );
}

/// A call through an object calls the `staticmethod` of the exact class of
/// the object, which the compiler does not test.
#[test]
fn a_call_of_a_staticmethod_that_a_subclass_overrides_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            class A:
                @staticmethod
                def f(x: int) -> int:
                    return x


            class B(A):
                @staticmethod
                def f(x: int) -> int:
                    return x + 1


            def objeto() -> A:
                return B()


            print(A.f(1), B.f(1), objeto().f(1))
        "}),
        "a call of a staticmethod that a subclass overrides"
    );
}

#[test]
fn an_override_of_a_method_by_a_staticmethod_is_unsupported() {
    for (base, sub) in [
        (
            "def f(self, x: int) -> int:",
            "@staticmethod\n    def f(x: int) -> int:",
        ),
        (
            "@staticmethod\n    def f(x: int) -> int:",
            "def f(self, x: int) -> int:",
        ),
    ] {
        assert_eq!(
            unsupported(&formatdoc! {"
                class A:
                    {base}
                        return x


                class B(A):
                    {sub}
                        return x
            "}),
            "an override of a method by a method of another kind"
        );
    }
}

#[test]
fn a_special_method_that_is_a_staticmethod_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            class A:
                @staticmethod
                def __len__() -> int:
                    return 0
        "}),
        "a special method that is a staticmethod"
    );
}

#[test]
fn super_in_a_staticmethod_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            class A:
                def f(self) -> int:
                    return 0


            class B(A):
                @staticmethod
                def g(b: 'B') -> int:
                    return super().f()


            print(B.g(B()))
        "}),
        "super() in a staticmethod"
    );
}

#[test]
fn a_staticmethod_outside_a_class_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            @staticmethod
            def f() -> int:
                return 0
        "}),
        "this def"
    );
}

#[test]
fn a_classmethod_runs_through_the_class_and_through_an_object() {
    same_as_cpython(
        "a_classmethod_runs_through_the_class_and_through_an_object",
        indoc! {r#"
            class Ponto:
                origens = 0

                def __init__(self, x: int, y: int) -> None:
                    self.x = x
                    self.y = y

                @classmethod
                def de_texto(cls, texto: str, sep: str = ",") -> "Ponto":
                    x, y = texto.split(sep)
                    return cls(int(x), int(y))

                @classmethod
                def total(cls) -> int:
                    return cls.origens + 1

                def copia(self) -> "Ponto":
                    return self.de_texto(f"{self.x},{self.y}")


            class Ponto3(Ponto):
                origens = 10


            def objeto(tres: bool) -> Ponto:
                return Ponto3(1, 2) if tres else Ponto(1, 2)


            p = Ponto.de_texto("3,4")
            print(p.x, p.y, Ponto.de_texto(sep=";", texto="5;6").x)
            print(isinstance(Ponto3.de_texto("1;2", ";"), Ponto3))
            print(Ponto.total(), Ponto3.total(), p.total())
            for tres in [True, False]:
                o = objeto(tres)
                print(o.total(), isinstance(o.copia(), Ponto3))
        "#},
    );
}

#[test]
fn a_classmethod_runs_through_cls() {
    same_as_cpython(
        "a_classmethod_runs_through_cls",
        indoc! {r#"
            class A:
                x = 1

                @classmethod
                def nome(cls) -> str:
                    return "A"

                @classmethod
                def fala(cls) -> str:
                    return cls.nome() + str(cls.x)

                @staticmethod
                def dobro(x: int) -> int:
                    return 2 * x

                @classmethod
                def usa(cls, x: int) -> int:
                    return cls.dobro(x)

                @classmethod
                def fat(cls, n: int) -> int:
                    return 1 if n <= 1 else n * cls.fat(n - 1)


            class B(A):
                x = 2

                @classmethod
                def nome(cls) -> str:
                    return "B"


            def objeto() -> A:
                return B()


            print(A.fala(), B.fala(), objeto().fala(), A.usa(3), B.fat(5))
        "#},
    );
}

#[test]
fn a_classmethod_runs_through_super() {
    same_as_cpython(
        "a_classmethod_runs_through_super",
        indoc! {r#"
            class A:
                x = 1

                @classmethod
                def nome(cls) -> str:
                    return "A"

                @classmethod
                def fala(cls) -> str:
                    return cls.nome() + str(cls.x)

                @staticmethod
                def dobro(x: int) -> int:
                    return 2 * x


            class B(A):
                @classmethod
                def nome(cls) -> str:
                    return "B"

                @classmethod
                def fala(cls) -> str:
                    return super().fala() + "?" + str(super().dobro(2))

                def metodo(self) -> str:
                    return super().fala()


            class C(B):
                x = 3


            def objeto() -> A:
                return C()


            print(B.fala(), C.fala(), objeto().fala())
            print(B().metodo(), C().metodo())
        "#},
    );
}

#[test]
fn a_classmethod_of_a_dataclass_and_of_an_enum_runs() {
    same_as_cpython(
        "a_classmethod_of_a_dataclass_and_of_an_enum_runs",
        indoc! {r#"
            from dataclasses import dataclass
            from enum import Enum
            from typing import Self


            @dataclass
            class A:
                x: int

                @classmethod
                def zero(cls) -> Self:
                    return cls(0)

                @classmethod
                def muitos(cls, n: int) -> list["A"]:
                    return [cls(i) for i in range(n)]


            @dataclass
            class B(A):
                y: int = 7


            class Cor(Enum):
                VERDE = 1

                @classmethod
                def primeira(cls) -> "Cor":
                    return cls.VERDE


            print(B.zero(), A.zero(), B.muitos(2), Cor.primeira())
        "#},
    );
}

#[test]
fn an_error_in_a_classmethod_raises() {
    same_as_cpython(
        "an_error_in_a_classmethod_raises",
        indoc! {"
            class A:
                @classmethod
                def f(cls, x: int) -> int:
                    return 10 // x


            class B(A):
                pass


            def objeto() -> A:
                return B()


            print(objeto().f(2))
            print(objeto().f(0))
        "},
    );
}

#[test]
fn a_call_of_a_classmethod_before_the_class_raises() {
    same_as_cpython(
        "a_call_of_a_classmethod_before_the_class_raises",
        indoc! {"
            def usa() -> int:
                return C.f(1)


            print(usa())


            class C:
                @classmethod
                def f(cls, x: int) -> int:
                    return x
        "},
    );
}

#[test]
fn an_override_of_a_method_by_a_classmethod_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            class A:
                def f(self) -> int:
                    return 1


            class B(A):
                @classmethod
                def f(cls) -> int:
                    return 2


            print(B.f())
        "}),
        "an override of a method by a method of another kind"
    );
}

#[test]
fn a_special_method_that_is_a_classmethod_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            class A:
                @classmethod
                def __len__(cls) -> int:
                    return 1
        "}),
        "a special method that is a classmethod"
    );
}

#[test]
fn a_method_through_super_in_a_classmethod_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            class A:
                def g(self) -> int:
                    return 1


            class B(A):
                @classmethod
                def f(cls, b: 'B') -> int:
                    return super().g(b)


            print(B.f(B()))
        "}),
        "this attribute of super() in a classmethod"
    );
}

/// A getter that gives another type after the test that narrowed the
/// property makes the read stop the program, where CPython goes on with
/// the value.
#[test]
fn a_property_that_changes_after_the_test_stops() {
    let output = run(
        "a_property_that_changes_after_the_test_stops",
        indoc! {"
            class A:
                def __init__(self) -> None:
                    self.n = 0

                @property
                def x(self) -> int | None:
                    self.n += 1
                    return None if self.n % 2 == 0 else self.n


            a = A()
            if a.x is not None:
                print(a.x + 1)
        "},
    );
    stops_with_limit(
        &output,
        "",
        indoc! {"
        \", line 13, in <module>
            print(a.x + 1)
                  ^^^
    "},
        "the property 'x' changed after the test that narrowed its type",
    );
}

/// The suggestion `self.valor` of CPython runs the getter of `valor` as
/// the traceback prints.
#[test]
fn a_name_without_a_value_of_a_property_of_self_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            class A:
                def __init__(self) -> None:
                    self.v = 0

                @property
                def valor(self) -> int:
                    print('getter')
                    return self.v

                def f(self) -> int:
                    return valor


            A().f()
            valor = 3
        "}),
        "a name without a value that names a property of self"
    );
}

#[test]
fn a_classmethod_outside_a_class_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            @classmethod
            def f(cls: type) -> int:
                return 0
        "}),
        "this def"
    );
}

#[test]
fn a_property_runs_the_getter_of_the_class_of_the_object() {
    same_as_cpython(
        "a_property_runs_the_getter_of_the_class_of_the_object",
        indoc! {r#"
            from dataclasses import dataclass
            from enum import Enum


            class Forma:
                @property
                def area(self) -> float:
                    return 0.0

                def descreve(self) -> str:
                    return "area " + str(self.area)


            class Ret(Forma):
                def __init__(self, a: float, b: float) -> None:
                    self.a = a
                    self.b = b

                @property
                def area(self) -> float:
                    return self.a * self.b


            class Cor(Enum):
                RED = 1
                BLUE = 2

                @property
                def dobro(self) -> int:
                    return self.value * 2


            @dataclass(frozen=True)
            class P:
                a: int

                @property
                def b(self) -> int:
                    return self.a + 1


            class Q:
                @property
                def b(self) -> int:
                    return 7


            def g(v: P | Q) -> int:
                return v.b


            for forma in [Ret(2.0, 3.0), Forma()]:
                print(forma.area, forma.descreve())
            print(Cor.RED.dobro, Cor.BLUE.dobro, g(P(3)), g(Q()))
        "#},
    );
}

#[test]
fn a_property_runs_through_super() {
    same_as_cpython(
        "a_property_runs_through_super",
        indoc! {"
            class A:
                @property
                def x(self) -> int:
                    return 1


            class B(A):
                @property
                def x(self) -> int:
                    return super().x + 1


            class C(B):
                pass


            print(B().x, C().x)
        "},
    );
}

#[test]
fn a_setter_reads_the_property_through_super() {
    same_as_cpython(
        "a_setter_reads_the_property_through_super",
        indoc! {"
            class A:
                def __init__(self) -> None:
                    self._x = 0

                @property
                def x(self) -> int:
                    return self._x

                @x.setter
                def x(self, v: int) -> None:
                    self._x = v


            class B(A):
                @property
                def x(self) -> int:
                    return super().x + 100

                @x.setter
                def x(self, v: int) -> None:
                    print('B', super().x)
                    self._x = v * 2


            b = B()
            b.x = 3
            print(b.x)
        "},
    );
}

#[test]
fn an_error_in_a_property_raises() {
    same_as_cpython(
        "an_error_in_a_property_raises",
        indoc! {"
            class P:
                def __init__(self, d: int) -> None:
                    self.d = d

                @property
                def boom(self) -> int:
                    return 1 // self.d


            print(P(1).boom)
            print(P(0).boom)
        "},
    );
}

#[test]
fn an_assignment_to_a_property_runs_its_setter() {
    same_as_cpython(
        "an_assignment_to_a_property_runs_its_setter",
        indoc! {r#"
            class Conta:
                def __init__(self, saldo: float) -> None:
                    self._saldo = 0.0
                    self.saldo = saldo

                @property
                def saldo(self) -> float:
                    return self._saldo

                @saldo.setter
                def saldo(self, valor: float) -> None:
                    if valor < 0:
                        raise ValueError("saldo negativo")
                    self._saldo = valor


            c = Conta(10.0)
            print(c.saldo)
            c.saldo = 5.5
            print(c.saldo)
            c.saldo += 1
            print(c.saldo)
            c.saldo = -1.0
        "#},
    );
}

#[test]
fn an_assignment_to_a_property_runs_the_setter_of_the_class_of_the_object() {
    same_as_cpython(
        "an_assignment_to_a_property_runs_the_setter_of_the_class_of_the_object",
        indoc! {r#"
            class C:
                def __init__(self, v: int) -> None:
                    self._y = 10
                    self._x = 0
                    self.x = v

                @property
                def x(self) -> int:
                    return self._x

                @x.setter
                def x(self, v: int) -> None:
                    self._x = v + self._y


            class D(C):
                def __init__(self) -> None:
                    super().__init__(1)
                    self.x += 5
                    self.x = self.x * 2

                @property
                def x(self) -> int:
                    return self._x + 1000

                @x.setter
                def x(self, v: int) -> None:
                    print("D.x =", v)
                    self._x = v


            def mexe(c: C) -> None:
                c.x = 3
                c.x += 1
                print(c.x)


            c = C(1)
            print(c.x)
            mexe(c)
            mexe(D())
        "#},
    );
}

/// A setter that `__init__` calls may read a field that has no value yet.
#[test]
fn a_setter_in_init_reads_a_field_before_its_value() {
    same_as_cpython(
        "a_setter_in_init_reads_a_field_before_its_value",
        indoc! {"
            class C:
                def __init__(self, v: int) -> None:
                    self._x = 0
                    self.x = v
                    self.limite = 10

                @property
                def x(self) -> int:
                    return self._x

                @x.setter
                def x(self, v: int) -> None:
                    self._x = min(v, self.limite)


            print(C(1).x)
        "},
    );
}

/// The setter that `__init__` calls gives a value to the fields that it
/// assigns, and a `return` ends the setter alone.
#[test]
fn a_setter_in_init_gives_a_value_to_its_fields() {
    same_as_cpython(
        "a_setter_in_init_gives_a_value_to_its_fields",
        indoc! {r#"
            class Conta:
                def __init__(self, titular: str, saldo: float) -> None:
                    self.titular = titular
                    self.saldo = saldo

                @property
                def saldo(self) -> float:
                    return self._saldo

                @saldo.setter
                def saldo(self, valor: float) -> None:
                    if valor < 0:
                        raise ValueError("saldo negativo")
                    self._saldo = valor


            class Poupanca(Conta):
                def __init__(self, titular: str) -> None:
                    super().__init__(titular, 0.0)
                    self.saldo += 10


            class Temp:
                def __init__(self, c: float) -> None:
                    self.celsius = c

                @property
                def celsius(self) -> float:
                    return self._c

                @celsius.setter
                def celsius(self, c: float) -> None:
                    if c < -273.15:
                        self._c = -273.15
                        return
                    self._c = c


            c = Conta("ana", 10.0)
            print(c.titular, c.saldo)
            print(Poupanca("bia").saldo)
            print(Temp(-300.0).celsius, Temp(20.0).celsius)
            Conta("caio", -1.0)
        "#},
    );
}

#[test]
fn an_override_of_a_setter_that_init_calls_runs() {
    same_as_cpython(
        "an_override_of_a_setter_that_init_calls_runs",
        indoc! {r#"
            class A:
                def __init__(self) -> None:
                    self.x = 1

                @property
                def x(self) -> int:
                    return self._x

                @x.setter
                def x(self, v: int) -> None:
                    self._x = v


            class B(A):
                @property
                def x(self) -> int:
                    return self._x * 10

                @x.setter
                def x(self, v: int) -> None:
                    print("B", v)
                    self._x = v + 1


            print(A().x, B().x)
        "#},
    );
}

/// The check of `__init__` takes the fields that the setter of the class
/// assigns, which the setter of a subclass has to assign too.
#[test]
fn an_override_of_a_setter_that_init_calls_with_other_fields_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            class A:
                def __init__(self) -> None:
                    self.x = 1

                @property
                def x(self) -> int:
                    return self._x

                @x.setter
                def x(self, v: int) -> None:
                    self._x = v


            class B(A):
                @property
                def x(self) -> int:
                    return 2

                @x.setter
                def x(self, v: int) -> None:
                    pass


            print(B().x)
        "}),
        "an override of a setter that an __init__ of a base calls, with other fields"
    );
}

#[test]
fn a_setter_outside_the_accepted_form_is_unsupported() {
    for (source, what) in [
        (
            indoc! {"
                class A:
                    @property
                    def x(self) -> int:
                        return 1

                    @x.setter
                    def x(self, v: int, w: int = 0) -> None:
                        pass
            "},
            "a setter without exactly self and a value",
        ),
        (
            indoc! {"
                class A:
                    @property
                    def x(self) -> int:
                        return 1

                    @x.deleter
                    def x(self) -> None:
                        pass
            "},
            "this def",
        ),
    ] {
        assert_eq!(unsupported(source), what, "{source}");
    }
}

#[test]
fn a_property_with_parameters_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            class A:
                @property
                def x(self, y: int = 0) -> int:
                    return y


            print(A().x)
        "}),
        "a property with parameters"
    );
}

#[test]
fn a_special_method_that_is_a_property_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            class A:
                @property
                def __len__(self) -> int:
                    return 1
        "}),
        "a special method that is a property"
    );
}

#[test]
fn a_property_through_its_class_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            class A:
                @property
                def x(self) -> int:
                    return 1


            print(A.x)
        "}),
        "this attribute of a class"
    );
}
