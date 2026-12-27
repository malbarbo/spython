//! The classes without a decorator.

use std::path::Path;

use indoc::{formatdoc, indoc};

use super::{compile, run, same_as_cpython, unsupported, unsupported_at};

#[test]
fn a_class_with_empty_parentheses_or_object_has_no_base() {
    same_as_cpython(
        "a_class_with_empty_parentheses_or_object_has_no_base",
        indoc! {"
            from dataclasses import dataclass

            class A():
                x: int

                def __init__(self, x: int) -> None:
                    self.x = x

            class B(object):
                y: int

                def __init__(self, y: int) -> None:
                    self.y = y

            class C(B):
                pass

            @dataclass
            class D(object):
                z: int

            @dataclass
            class E():
                w: str

            print(A(1).x, B(2).y, C(3).y, D(4), E('e'))
            print(isinstance(C(5), B), A(6) == A(6))
        "},
    );
}

#[test]
fn a_class_with_fields_and_init_makes_objects() {
    same_as_cpython(
        "a_class_with_fields_and_init_makes_objects",
        indoc! {"
            class Conta:
                \"\"\"Uma conta.\"\"\"

                titular: str
                saldo: float
                itens: list[int]
                proxima: 'Conta | None'

                def __init__(self, titular: str, saldo: float = 0.0) -> None:
                    self.titular = titular
                    self.saldo = saldo
                    self.itens = [1, 2]
                    self.proxima = None
                    print('init', self.titular, self.saldo)

            def f(x: str) -> str:
                print(x)
                return x

            a = Conta(f('ana'))
            b = Conta(saldo=2.5, titular=f('bia'))
            a.proxima = b
            a.saldo += 10.0
            print(a.titular, a.saldo, a.itens, b.saldo)
            p = a.proxima
            if p is not None:
                print(p.titular)
            print(a is b, a == a, a != b)
        "},
    );
}

#[test]
fn a_class_without_init_takes_no_argument() {
    same_as_cpython(
        "a_class_without_init_takes_no_argument",
        indoc! {"
            class Vazia:
                pass

            v = Vazia()
            w = Vazia()
            print(v is w, v is v)
        "},
    );
}

/// The default of a parameter of `__init__` runs with the `class`
/// statement, in the frame of the body of the class.
#[test]
fn the_defaults_of_init_run_in_the_body_of_the_class() {
    same_as_cpython(
        "the_defaults_of_init_run_in_the_body_of_the_class",
        indoc! {"
            def f(x: int) -> int:
                print('default', x)
                return 10 // x

            print('antes')

            class Ponto:
                x: int

                def __init__(self, x: int = f(2)) -> None:
                    self.x = x

            print(Ponto().x, Ponto(3).x)

            class Ruim:
                x: int

                def __init__(self, x: int = f(0)) -> None:
                    self.x = x
        "},
    );
}

#[test]
fn an_exception_in_init_has_the_frame_of_init() {
    same_as_cpython(
        "an_exception_in_init_has_the_frame_of_init",
        indoc! {"
            class Fracao:
                num: int
                den: int

                def __init__(self, num: int, den: int) -> None:
                    self.num = num
                    self.den = den
                    print(num // den)

            Fracao(1, 1)
            Fracao(1, 0)
        "},
    );
}

/// The address in the `repr` is the one of `id`, so it stays the same for
/// an object and differs between two objects.
#[test]
fn an_object_without_str_writes_its_class_and_address() {
    same_as_cpython(
        "an_object_without_str_writes_its_class_and_address",
        indoc! {"
            class Vazia:
                pass

            v: Vazia | None = Vazia()
            print(Vazia(), [Vazia()], v)
            w = Vazia()
            print(repr(w) == repr(w), repr(w) != repr(v), hex(id(w)) in repr(w))
            print(repr(w) == f'<__main__.Vazia object at {hex(id(w))}>')
        "},
    );
}

#[test]
fn a_name_error_in_a_method_suggests_a_field_of_self() {
    same_as_cpython(
        "a_name_error_in_a_method_suggests_a_field_of_self",
        indoc! {"
            class Ponto:
                x: int

                def __init__(self, x: int) -> None:
                    self.x = x
                    print(valor)

            if len('a') > 1:
                valor = 1
            Ponto(1)
        "},
    );
}

/// Each path assigns each field before a read and before `self` goes
/// elsewhere.
#[test]
fn init_assigns_the_fields_in_each_path() {
    same_as_cpython(
        "init_assigns_the_fields_in_each_path",
        indoc! {"
            def mostra(p: 'Ponto') -> None:
                print('mostra', p.x, p.y, p.nome)

            class Ponto:
                x: int
                y: int
                nome: str

                def __init__(self, x: int) -> None:
                    if x > 0:
                        self.x = x
                        self.y = self.x * 2
                    elif x < 0:
                        self.y = -x
                        self.x = self.y
                    else:
                        raise ValueError('zero')
                    i = 0
                    while i < 2:
                        self.x += 1
                        i += 1
                    self.nome = 'p' + str(self.x)
                    mostra(self)
                    outro = self
                    print(outro.nome)

            Ponto(1)
            Ponto(-3)
            Ponto(0)
        "},
    );
}

/// A field that `__init__` may leave without a value raises `AttributeError`
/// at a read without one, with the name of the class of the object.
#[test]
fn a_read_of_a_field_without_a_value_raises_attribute_error() {
    same_as_cpython(
        "a_read_of_a_field_without_a_value_raises_attribute_error",
        indoc! {"
            class Ponto:
                x: int
                y: int

                def __init__(self, x: int) -> None:
                    self.x = x
                    while x > 0:
                        self.y = x
                        x -= 1

            class Ponto3(Ponto):
                z: int

                def __init__(self, x: int) -> None:
                    super().__init__(x)
                    if x > 1:
                        return
                    self.z = x

            print(Ponto(2).y, Ponto3(1).z)
            p: Ponto = Ponto3(0)
            p.x += 1
            p.y = 5
            p.y += 1
            print(p.x, p.y)
            print(Ponto3(2).z)
        "},
    );
    same_as_cpython(
        "a_read_of_a_field_without_a_value_raises_attribute_error_2",
        indoc! {"
            class Ponto:
                x: int
                y: int

                def __init__(self, x: int) -> None:
                    self.x = x
                    if x > 0:
                        self.y = x

            class Ponto3(Ponto):
                pass

            p: Ponto = Ponto3(0)
            print(p.x)
            print(p.y)
        "},
    );
    same_as_cpython(
        "a_read_of_a_field_without_a_value_raises_attribute_error_3",
        indoc! {"
            class Ponto:
                x: int

            print(Ponto().x)
        "},
    );
}

/// A field of each type may have no value, and a value that a field
/// of the type may hold is a value, as `False`, `0` and `None` are.
#[test]
fn a_field_of_each_type_may_have_no_value() {
    for read in [
        "", "numero", "decimal", "logico", "texto", "talvez", "objeto", "opcional", "uniao",
        "extra",
    ] {
        let line = if read.is_empty() {
            String::new()
        } else {
            format!("print(Filho(False).{read})")
        };
        same_as_cpython(
            &format!("a_field_of_each_type_may_have_no_value_{read}"),
            &formatdoc! {"
                class No:
                    pass

                class Base:
                    numero: int
                    decimal: float
                    logico: bool
                    texto: str
                    talvez: str | None
                    objeto: No
                    opcional: No | None
                    uniao: int | str | None

                    def __init__(self, tem: bool) -> None:
                        if tem:
                            self.numero = -1073741824
                            self.decimal = 0.0
                            self.logico = False
                            self.texto = ''
                            self.talvez = None
                            self.objeto = No()
                            self.opcional = None
                            self.uniao = None

                class Filho(Base):
                    extra: float

                    def __init__(self, tem: bool) -> None:
                        super().__init__(tem)
                        if tem:
                            self.extra = -0.0

                x = Filho(True)
                print(x.numero, x.decimal, x.logico, repr(x.texto), x.talvez, isinstance(x.objeto, No), x.opcional, x.uniao, x.extra)
                x.numero += 1
                x.decimal += 1.5
                print(x.numero, x.decimal)
                {line}
            "},
        );
    }
}

/// A `del` takes the value of a field of each type, which a read misses
/// until an assignment gives the field a value again.
#[test]
fn a_del_takes_the_value_of_a_field_of_each_type() {
    for field in [
        "numero", "decimal", "logico", "texto", "talvez", "objeto", "opcional", "uniao", "extra",
    ] {
        same_as_cpython(
            &format!("a_del_takes_the_value_of_a_field_of_each_type_{field}"),
            &formatdoc! {"
                class No:
                    pass

                class Base:
                    numero: int
                    decimal: float
                    logico: bool
                    texto: str
                    talvez: str | None
                    objeto: No
                    opcional: No | None
                    uniao: int | str | None

                    def __init__(self) -> None:
                        self.numero = -1073741824
                        self.decimal = 0.0
                        self.logico = False
                        self.texto = ''
                        self.talvez = None
                        self.objeto = No()
                        self.opcional = None
                        self.uniao = None

                class Filho(Base):
                    extra: float

                    def __init__(self) -> None:
                        super().__init__()
                        self.extra = -0.0

                x = Filho()
                del x.numero, x.decimal, x.logico, x.texto, x.talvez
                del x.objeto, x.opcional, x.uniao, x.extra
                x.numero = 1
                x.decimal = 2.5
                x.logico = True
                x.texto = 'a'
                x.talvez = 'b'
                x.objeto = No()
                x.opcional = No()
                x.uniao = 'c'
                x.extra = 3.5
                print(x.numero, x.decimal, x.logico, x.texto, x.talvez, isinstance(x.objeto, No), isinstance(x.opcional, No), x.uniao, x.extra)
                del x.{field}
                print(x.{field})
            "},
        );
    }
}

/// A read through a base of a field without a value raises `AttributeError`
/// with the name of the class of the object.
#[test]
fn a_read_through_a_base_of_a_field_without_a_value_names_the_class() {
    same_as_cpython(
        "a_read_through_a_base_of_a_field_without_a_value_names_the_class",
        indoc! {"
            class A:
                def __init__(self, n: int) -> None:
                    if n > 0:
                        self.x = n

            class B(A):
                pass

            def get(a: A) -> int:
                return a.x

            print(get(B(1)))
            print(get(B(0)))
        "},
    );
    same_as_cpython(
        "a_read_through_a_base_of_a_field_without_a_value_names_the_class_2",
        indoc! {"
            class A:
                def __init__(self, n: int) -> None:
                    if n > 0:
                        self.x = n

            class B(A):
                pass

            class C(A):
                x = 7

            def get(a: A) -> int:
                return a.x

            print(get(C(0)), get(B(1)))
            print(get(B(0)))
        "},
    );
}

/// A `del` of a field without a value raises `AttributeError` without a
/// suggestion.
#[test]
fn a_del_of_a_field_without_a_value_raises_attribute_error() {
    same_as_cpython(
        "a_del_of_a_field_without_a_value_raises_attribute_error",
        indoc! {"
            class Conta:
                def __init__(self) -> None:
                    self.saldo = 1

                def zera(self) -> None:
                    del self.saldo

            def apaga(conta: Conta) -> None:
                del  conta.saldo

            c = Conta()
            c.zera()
            c.saldo = 2
            apaga(c)
            print(1)
            apaga(c)
        "},
    );
}

/// A `del` of a field of a dataclass would reach a method that the
/// dataclass writes, which reads the field.
#[test]
fn a_del_of_a_field_of_a_dataclass_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            from dataclasses import dataclass

            @dataclass
            class Ponto:
                x: int

            p = Ponto(1)
            del p.x
        "}),
        "a del of this target"
    );
}

/// A `del` through an object of an attribute that only the class has would
/// raise `AttributeError` in CPython.
#[test]
fn a_del_of_an_attribute_of_the_class_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            class C:
                taxa = 0.5

            c = C()
            del c.taxa
        "}),
        "a del of this target"
    );
}

/// A read in `__init__` of a field without a value yet raises
/// `AttributeError`, as does the `__init__` of a subclass that reads a field
/// of the base before the `__init__` of the base.
#[test]
fn a_read_in_init_before_the_assignment_raises_attribute_error() {
    same_as_cpython(
        "a_read_in_init_before_the_assignment_raises_attribute_error",
        indoc! {"
            class Ponto:
                x: int
                y: int

                def __init__(self, x: int) -> None:
                    self.x = x
                    if x > 0:
                        self.y = 1
                    self.x = self.y

            print(Ponto(1).x)
            Ponto(0)
        "},
    );
    same_as_cpython(
        "a_read_in_init_before_the_assignment_raises_attribute_error_2",
        indoc! {"
            class Ponto:
                x: int

                def __init__(self, x: int) -> None:
                    self.x += x

            Ponto(1)
        "},
    );
    same_as_cpython(
        "a_read_in_init_before_the_assignment_raises_attribute_error_3",
        indoc! {"
            class A:
                x: int

                def __init__(self) -> None:
                    self.x = 1

            class B(A):
                def __init__(self) -> None:
                    print(self.x)
                    self.x = 2

            print(A().x)
            B()
        "},
    );
}

/// `self` may go elsewhere before `__init__` assigns each field, where a
/// read of a field without a value raises `AttributeError`.
#[test]
fn a_read_through_self_before_each_field_has_a_value_raises() {
    same_as_cpython(
        "a_read_through_self_before_each_field_has_a_value_raises",
        indoc! {"
            def f(p: 'Ponto') -> None:
                print(p.x)
                print(p.y)

            class Ponto:
                x: int
                y: int

                def __init__(self, x: int) -> None:
                    self.x = x
                    f(self)
                    self.y = x

            Ponto(1)
        "},
    );
    same_as_cpython(
        "a_read_through_self_before_each_field_has_a_value_raises_2",
        indoc! {"
            class Ponto:
                x: int
                proximo: 'Ponto | None'

                def __init__(self, x: int) -> None:
                    outro = self
                    self.x = x
                    self.proximo = None
                    print(outro.x)

            print(Ponto(1).proximo)
        "},
    );
}

#[test]
fn an_assignment_to_the_receiver_of_init_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            class Ponto:
                x: int

                def __init__(self, x: int) -> None:
                    self.x = x
                    self = Ponto(1)
        "}),
        "an assignment to self in __init__"
    );
}

/// A field without an annotation in the body of the class has the type
/// that the checker gives, and an annotation in `__init__` gives one.
#[test]
fn a_field_without_an_annotation_in_the_class_has_the_type_of_the_checker() {
    same_as_cpython(
        "a_field_without_an_annotation_in_the_class_has_the_type_of_the_checker",
        indoc! {"
            class Conta:
                def __init__(self, saldo: float) -> None:
                    self.saldo = saldo
                    self.historico: list[float] = []

                def deposita(self, v: float) -> None:
                    self.saldo += v
                    self.historico.append(v)


            c = Conta(1.0)
            c.deposita(2.5)
            print(c.saldo, c.historico)
        "},
    );
}

/// A subclass has the fields without an annotation of its base first, and
/// adds its own.
#[test]
fn a_subclass_adds_fields_without_an_annotation_to_those_of_its_base() {
    same_as_cpython(
        "a_subclass_adds_fields_without_an_annotation_to_those_of_its_base",
        indoc! {"
            class A:
                def __init__(self, n: int) -> None:
                    self.n = n


            class B(A):
                m: str

                def __init__(self, n: int) -> None:
                    super().__init__(n)
                    self.m = 'b'
                    self.k = n * 2
                    self.n = n + 1


            b = B(1)
            print(b.n, b.m, b.k)
            a: A = b
            print(a.n)
        "},
    );
}

/// CPython suggests `self.n` for the name `n` only when the field has a
/// value.
#[test]
fn a_name_error_suggests_a_field_only_when_it_has_a_value() {
    for (name, b) in [("with", "True"), ("without", "False")] {
        same_as_cpython(
            &format!("a_name_error_suggests_a_field_{name}_a_value"),
            &formatdoc! {"
                class C:
                    def __init__(self, b: bool) -> None:
                        if b:
                            self.n = 1

                    def f(self) -> int:
                        return n

                C({b}).f()
                n = 2
            "},
        );
    }
}

/// A read of a field without a value gives the attribute of the class of
/// the object with the name, and raises `AttributeError` for a class without
/// one.
#[test]
fn a_read_of_a_field_without_a_value_gives_the_attribute_of_the_class() {
    same_as_cpython(
        "a_read_of_a_field_without_a_value_gives_the_attribute_of_the_class",
        indoc! {"
            class Conta:
                saldo: float = 0.5
                nome: str = 'conta'

                def __init__(self, saldo: float) -> None:
                    if saldo > 0:
                        self.saldo = saldo

                def depositar(self, valor: float) -> None:
                    self.saldo += valor
                    self.nome = 'nova'

            class Poupanca(Conta):
                saldo: float = 2.5

            class Corrente(Conta):
                pass

            contas: list[Conta] = [Conta(0), Conta(3), Poupanca(0), Corrente(0)]
            for c in contas:
                print(c.saldo, c.nome)
            Conta.saldo = 1.25
            for c in contas:
                print(c.saldo)
                c.depositar(1)
                print(c.saldo, c.nome, Conta.saldo)
            p = Poupanca(4)
            del p.saldo
            print(p.saldo)
        "},
    );
    same_as_cpython(
        "a_read_of_a_field_without_a_value_gives_the_attribute_of_the_class_2",
        indoc! {"
            class A:
                def __init__(self, n: int) -> None:
                    if n > 0:
                        self.n = n

            class B(A):
                n: int = 7

            class C:
                talvez: int | None = None
                uniao: int | str = 'u'
                outro: A | None = None

                def __init__(self, b: bool) -> None:
                    if b:
                        self.talvez = 1
                        self.uniao = 2
                        self.outro = A(3)

            a: A = B(0)
            print(a.n)
            print(A(1).n)
            for b in [False, True]:
                c = C(b)
                print(c.talvez, c.uniao, c.outro is None)
            A(0).n
        "},
    );
}

/// An object without a field of the name reads the attribute of its
/// class, which a subclass may assign again or hold as a field.
#[test]
fn a_read_through_an_object_gives_the_attribute_of_its_class() {
    same_as_cpython(
        "a_read_through_an_object_gives_the_attribute_of_its_class",
        indoc! {"
            class Conta:
                taxa: float = 0.5
                nomes: list[str] = []

                def descreve(self) -> str:
                    self.nomes.append('c')
                    return str(self.taxa)

            class Poupanca(Conta):
                taxa: float = 0.25

            class Corrente(Conta):
                def __init__(self, taxa: float) -> None:
                    if taxa > 0:
                        self.taxa = taxa

            c = Conta()
            print(c.taxa, c.descreve())
            Conta.taxa = 0.75
            contas: list[Conta] = [c, Poupanca(), Corrente(0), Corrente(2)]
            for conta in contas:
                print(conta.taxa, conta.descreve())
            print(Conta.nomes, Poupanca().nomes is Conta.nomes)
        "},
    );
    same_as_cpython(
        "a_read_through_an_object_gives_the_attribute_of_its_class_2",
        indoc! {"
            class C:
                n: int = 0

            def le(c: C | None) -> int:
                return c.n if c is not None else -1

            print(le(C()), le(None))
        "},
    );
}

/// An assignment without an annotation in the body of a class gives the
/// class an attribute of the type of its value, which a method may also
/// assign on `self`.
#[test]
fn an_attribute_without_an_annotation_has_the_type_of_its_value() {
    same_as_cpython(
        "an_attribute_without_an_annotation_has_the_type_of_its_value",
        indoc! {"
            class Contador:
                total = 0
                passo = 1.5
                nome = 'contador'
                n = 0

                def conta(self) -> None:
                    Contador.total += 1
                    self.n += 1

            class Dobro(Contador):
                passo = 3.0

            a = Contador()
            b = Dobro()
            a.conta()
            b.conta()
            b.conta()
            print(Contador.total, a.n, b.n, Contador.n)
            print(a.passo, b.passo, Dobro.passo, a.nome, Dobro.total)
            print(Contador.total + 1, Contador.passo * 2)
        "},
    );
}

/// The body of a class reads the attributes that it has assigned, and a
/// name that it has not assigned yet is the one of the module.
#[test]
fn the_body_of_a_class_reads_its_attributes() {
    same_as_cpython(
        "the_body_of_a_class_reads_its_attributes",
        indoc! {"
            import math
            from math import pi
            from typing import Callable

            class Ponto:
                def __init__(self, x: int) -> None:
                    self.x = x

                def dobro(self) -> int:
                    return self.x * 2

            def f(x: int) -> str:
                return 'f' + str(x)

            x = 'modulo'

            class C:
                y: str = x
                x: int = 10
                z: int = x + 1
                x: int = x * 2
                w: list[int] = [x, z]
                v: dict[str, list[int]] = {'w': w}
                p: float = pi
                pi: int = 3
                q: int = pi
                raio: float = math.pi
                f: str = f(x)
                g: str = f + '!'
                len: int = len('abc')
                n: int = len + 1
                math: Ponto = Ponto(5)
                a: int = math.x
                dobro: Callable[[], int] = math.dobro
                b: int = dobro()
                K: type[Ponto] = Ponto
                k: int = K(7).x
                e: bool = isinstance(math, K)

                def m(self, a: int = x, b: list[int] = w) -> int:
                    b.append(a)
                    return a

            class D(C):
                h: str = x
                x: int = 1
                i: int = x

            print(C.y, C.x, C.z, C.p, C.q, C.raio, C.f, C.g, C.len, C.n)
            print(C.a, C.b, C.k, C.e, C().m(), C.w, C.v['w'] is C.w)
            print(D.h, D.i, x, pi)
        "},
    );
    same_as_cpython(
        "the_body_of_a_class_reads_an_attribute_of_a_union",
        indoc! {"
            def f(n: int) -> int | str | None:
                return n if n > 1 else 's' if n else None

            class C:
                a: int | str | None = f(2)
                b: int | str | None = a
                c: int | str = 3
                d: int = c + 1
                c: int | str = 's'
                e: str = c + 't'
                g: float = 1
                h: float = g
                i: int | None = len(a) if isinstance(a, str) else a
                j: int = d // (len(str(d)) - 1)

            print(C.a)
        "},
    );
}

/// The checker accepts a second assignment without an annotation when a
/// base declares the attribute.
#[test]
fn the_body_of_a_class_assigns_an_attribute_twice() {
    same_as_cpython(
        "the_body_of_a_class_assigns_an_attribute_twice",
        indoc! {"
            class B:
                x: str | int = 'x'
                xs: list[int] | list[str] | None = None
                o: object = None
                t: tuple[object, ...] = ()
                n: str | None = 'n'
                w: float = 0
                d: dict[str, list[int]] = {}
                semvalor: str | int

                def g(self) -> str | int:
                    return self.x

                def h(self) -> None:
                    self.x = 'h'

            class C(B):
                x = 'a'
                a: str = x + 'b'
                x = 1
                b: int = x + 1
                xs = [1]
                c: int = xs[0] + 1
                xs = ['a']
                e: str = xs[0] + 'z'
                o = None
                o = 3
                o = [o]
                t = (1, 'a')
                f: int = t[0]
                t = ('b', 2, 3)
                n = None
                n = 's'
                w = 1.5
                w = True
                d = {}
                d = {'root': [1]}
                semvalor = 's'
                semvalor = 2

            class D(C):
                x = 'd'

            print(C.x, C.a, C.b, C.xs, C.c, C.e, C.o, C.t, C.f, C.n, C.w, C.d)
            c = C()
            print(c.x, c.xs, c.o, c.t, c.n, type(c.w), c.d, c.semvalor, c.g(), D().g(), B.x)
            C.x = 'q'
            print(c.x, c.g(), D().g())
            c.x = 5
            print(c.x, C.x, c.g())
            c.h()
            print(C.x, c.g())
        "},
    );
}

#[test]
fn an_attribute_without_an_annotation_has_the_type_of_the_base() {
    same_as_cpython(
        "an_attribute_without_an_annotation_has_the_type_of_the_base",
        indoc! {"
            from typing import ClassVar

            class B:
                x: object = 0
                n: str | None = 'n'
                v: ClassVar[str | None]
                semvalor: str | None

                def g(self) -> str | None:
                    return self.semvalor

            class C(B):
                x = 'a'
                y: str = x + 'b'
                n = None
                v = None
                semvalor = None

            class D(C):
                x = 4
                semvalor = 'd'

            def f(c: C) -> object:
                return c.x

            print(f(C()), f(D()), D.x, C.y, C.n, C().n, C.v, C.semvalor, C().g(), D().g())
            C.x = 7
            C.n = 'c'
            C.v = 'v'
            C.semvalor = 's'
            print(f(C()), C.x, f(D()), D.n, D().v, C().g(), D().g())
            d = D()
            d.semvalor = None
            print(d.g(), D.semvalor)
        "},
    );
}

/// Only the first iterable of a comprehension reads the names of the class.
#[test]
fn a_comprehension_in_the_body_of_a_class_reads_the_module() {
    same_as_cpython(
        "a_comprehension_in_the_body_of_a_class_reads_the_module",
        indoc! {"
            x = 100
            xs = [7]

            class C:
                x = 1
                xs: list[int] = [x, 2]
                a: list[int] = [x + i for i in xs]
                b: list[int] = [j for j in [i for i in xs]]
                c: list[int] = [j for i in xs for j in xs]
                d: list[list[int]] = [[j for j in xs] for i in xs]
                e: dict[int, int] = {i: x for i in range(x)}
                f: set[int] = {i for i in range(x + 1) if i < x}
                g: list[int] = [x for x in xs]
                h: int = x
                i: list[int] = [x for () in [()]]

                def len(self) -> int:
                    return 1

                j: list[int] = [len(xs) for _ in xs]

            print(C.a, C.b, C.c, C.d, C.e, C.f, C.g, C.h, C.i, C.j)
        "},
    );
    same_as_cpython(
        "a_comprehension_in_the_body_of_a_class_finds_no_name",
        indoc! {"
            class C:
                valor = 1
                a: list[int] = [valor for _ in range(2)]  # ty: ignore[unresolved-reference]

            valor = 2
        "},
    );
}

#[test]
fn the_body_of_a_class_calls_its_staticmethod() {
    same_as_cpython(
        "the_body_of_a_class_calls_its_staticmethod",
        indoc! {"
            def s(x: str) -> str:
                return 'module ' + x

            class C:
                a: str = s('a')

                @staticmethod
                def s(x: str, n: int = 2) -> str:
                    return x * n

                b: str = s('b')
                c: list[str] = [s('c', 3), s(n=1, x='d')]
                d: list[str] = [i for i in s('e')]
                e: list[str] = [s('z') for i in s('e')]

                def m(self, k: str = s('k')) -> str:
                    return k + s('q')

                @staticmethod
                def r(*xs: int) -> int:
                    return sum(xs)

                g: int = r(1, 2, 3)
                h: list[int] = [1, 2]
                i: int = r(*h)

            print(C.a, C.b, C.c, C.d, C.e, C().m(), C.g, C.i)

            class D(C):
                a: str = s('a')
                b: str = C.s('b')

            print(D.a, D.b)
        "},
    );
    same_as_cpython(
        "a_staticmethod_hides_the_function_of_the_module_in_the_body",
        indoc! {"
            def f() -> int:
                return 9

            class C:
                @staticmethod
                def f() -> int:
                    return 1

                a: int = f()
                b: list[int] = [f() for _ in range(f())]
                c: list[int] = [f for f in [f()]]
                d: int = f()

            print(C.a, C.b, C.c, C.d)
        "},
    );
    same_as_cpython(
        "the_body_of_a_class_calls_a_staticmethod_that_gives_a_function",
        indoc! {"
            from typing import Iterator, Callable

            class C:
                @staticmethod
                def it(n: int) -> Iterator[int]:
                    yield n
                    yield n + 1

                @staticmethod
                def mk(n: int) -> Callable[[int], int]:
                    def cb(x: int) -> int:
                        return x + n
                    return cb

                a: list[int] = list(it(3))
                b: list[int] = [x for x in it(5)]
                c: list[Callable[[int], int]] = [mk(1), mk(2)]
                d: list[Callable[[int], Iterator[int]]] = [it]
                e: Callable[[int], int] = mk(7)

            print(C.a, C.b, [f(1) for f in C.c], list(C.d[0](1)))
        "},
    );
    same_as_cpython(
        "the_body_of_a_class_calls_a_staticmethod_that_raises",
        indoc! {"
            class C:
                @staticmethod
                def f(x: int) -> int:
                    return 1 // x

                a: int = f(1)
                b: int = f(0)
        "},
    );
}

/// The value stands for the `staticmethod` object.
#[test]
fn the_body_of_a_class_reads_its_staticmethod_as_a_value() {
    same_as_cpython(
        "the_body_of_a_class_reads_its_staticmethod_as_a_value",
        indoc! {"
            from typing import Callable

            class C:
                @staticmethod
                def f(x: int) -> int:
                    return x + 1

                @staticmethod
                def g(x: int, y: int = 5) -> int:
                    return x * y

                t: list[Callable[[int], int]] = [f, g, f]
                d: dict[str, list[tuple[str, Callable[[int], int]]]] = {'a': [('x', f), ('y', g)]}
                same: bool = f is f
                other: object = [f, g]
                u: tuple[int | Callable[[int], int], ...] = (1, f, g)
                k: list[int] = sorted([3, 1, 2], key=f)
                m: list[int] = list(map(f, [1, 2]))
                n: list[int] = list(map(g, [1, 2]))

                def me(self, h: Callable[[int], int] = f) -> int:
                    return h(3)

            print([x(2) for x in C.t], C.t[0] is C.t[2], C.t[0] is C.t[1])
            print(C.t[0] == C.d['a'][0][1], C.t[1] is C.d['a'][1][1])
            print(C.same, C.k, C.m, C.n, C().me(), C().me(C.t[1]))
            print([x if isinstance(x, int) else x(4) for x in C.u])
            for x in C.t:
                print(type(x).__name__)

            for x in C.u:
                print(type(x).__name__, type(x))

            print(C.t[0] in C.t)
        "},
    );
    same_as_cpython(
        "two_classes_read_their_staticmethod_of_one_name",
        indoc! {"
            from typing import Callable

            class B:
                @staticmethod
                def f(x: int) -> int:
                    return x

                t: list[Callable[[int], int]] = [f]

            class C(B):
                @staticmethod
                def f(x: int) -> int:
                    return x * 2

                t: list[Callable[[int], int]] = [f, *B.t]
                u: tuple[Callable[[int], int], str] = (f, 'a')
                v: int = f(f(3)) + B.f(1)

            print([g(5) for g in C.t], C.t[1] is B.t[0], C.t[0] is C.t[1], C.u[0] is C.t[0], C.v)
        "},
    );
}

#[test]
fn a_comprehension_in_the_body_of_a_class_binds_a_staticmethod() {
    same_as_cpython(
        "a_comprehension_in_the_body_of_a_class_binds_a_staticmethod",
        indoc! {"
            from typing import Callable

            class C:
                @staticmethod
                def f(x: int) -> int:
                    return x + 1

                a: list[int] = [g(1) for g in [f]]
                b: dict[str, Callable[[int], int]] = {n: g for n, g in [('x', f)]}
                c: list[int] = [h(2) for g in [x for x in [f]] for h in [g, g]]
                d: list[object] = [g for g in [f, 1]]

            print(C.a, C.b['x'](3), C.c, C.d[0] == C.b['x'], C.d[1] == 1)
        "},
    );
}

/// A read of the attribute gives the function in the `staticmethod`, which
/// is another object.
#[test]
fn a_staticmethod_in_an_attribute_is_unsupported() {
    let what = "a staticmethod in an attribute";
    let source = indoc! {"
        from typing import Callable

        class C:
            @staticmethod
            def f(x: int) -> int:
                return x

            g: Callable[[int], int] = f
    "};
    assert_eq!(unsupported_at(source), (what.to_owned(), "f"));
    for ann in [
        "object",
        "Callable[[int], int]",
        "Callable[[int], int] | None",
    ] {
        for param in ["", ", y: int = 1"] {
            let output = run(
                "a_staticmethod_in_an_attribute_is_unsupported",
                &formatdoc! {"
                    from typing import Callable

                    def g(x: int, y: int = 2) -> int:
                        return x

                    class D:
                        a: {ann} = g

                    class C:
                        @staticmethod
                        def f(x: int{param}) -> int:
                            return x

                        t: list[Callable[[int], int]] = [f]

                    D.a = g
                    print(D.a is g)
                    D.a = C.t[0]
                "},
            );
            assert_eq!(String::from_utf8_lossy(&output.stdout), "True\n");
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(
                stderr.ends_with(&format!(
                    "spython: the wasmgc backend does not support {what}\n"
                )),
                "{stderr}"
            );
        }
    }
}

#[test]
fn the_body_of_a_class_runs_statements() {
    same_as_cpython(
        "the_body_of_a_class_runs_statements",
        indoc! {"
            import math
            K = {'a': 1, 'b': 2}
            class B:
                tokens: dict[str, list[str]] = {}
            class C(B):
                nivel: str = ''
                v: int = 0
                tokens = {}
                for nivel, v in K.items():
                    tokens[nivel] = [nivel * v]
                else:
                    tokens['z'] = []
                tokens['z'].append('k')
                tokens['z'][:0] = ['p', 'q']
                tokens.update({'w': ['1']})
                'solta'
                xs: list[int] = [1]
                xs += [2, 3]
                ys: list[int] = xs
                ys += (4,)
                n: int = 0
                n += 5
                n *= n
                assert n == 25
                math.sqrt(4.0)
                ...
            print(C.tokens, C.xs, C.ys is C.xs, C.n, C.nivel, C().v)
        "},
    );
    same_as_cpython(
        "the_body_of_a_class_runs_statements_2",
        indoc! {"
            def t(b: bool) -> bool:
                return b
            d = 'modulo'
            class C:
                if t(True):
                    d = 'sim'
                elif t(False):
                    d = 'talvez'
                else:
                    d = 'nao'
                e: str = d
                if t(False):
                    f, g = 1, 'a'
                else:
                    f = g = 'b'
                h: str = f'{f}{g}'
                for i in range(3):
                    k = i * 2
                    if k == 2:
                        break
                else:
                    i = 9
                    k = 8
                m: int = 0
                while m < 5:
                    m += 1
                    if m == 3:
                        continue
                    print('m', m)
            print(C.e, C.f, C.g, C.h, C.m, d)
        "},
    );
    same_as_cpython(
        "the_body_of_a_class_runs_statements_3",
        indoc! {"
            class C:
                t: tuple[int, ...] = (1,)
                t += (2, 3)
                u: str = 'a'
                u += 'b'
                d: dict[str, int] = {}
                d['a'] = 1
                d['a'] += 4
                a, *r = 1, 2, 3
                (p, q), s = (1, 'b'), 2.5
                e = d['b'] = 7
                d[u], z = 3, 4
            print(C.t, C.u, C.d, C.a, C.r, C.p, C.q, C.s, C.e, C.z)
        "},
    );
    same_as_cpython(
        "the_body_of_a_class_runs_statements_4",
        indoc! {"
            def k(s: str) -> str:
                print(s)
                return s
            class C:
                a: str = 'x'
                if k(a) == 'y':
                    a = 'nunca'
                elif k(a + '1') == 'x1':
                    a += '2'
                elif k(a + '3') == 'x1':
                    pass
            print(C.a)
        "},
    );
    same_as_cpython(
        "the_body_of_a_class_runs_statements_5",
        indoc! {"
            class P:
                def __init__(self, n: int) -> None:
                    self.n = n
                def __add__(self, o: 'P') -> 'P':
                    return P(self.n + o.n)
            class C:
                p: P = P(1)
                p += P(2)
                for q in [P(3), P(4)]:
                    p += q
                    if p.n > 9:
                        break
                else:
                    assert False
            print(C.p.n, C.q.n)
        "},
    );
    same_as_cpython(
        "the_body_of_a_class_runs_statements_6",
        indoc! {"
            class C:
                'doc'
                x: int = 1
                'outra'
                \"\"\"mais
                uma\"\"\"
                1 + 1
                x
                print(x)
            print(C.x)
        "},
    );
}

/// A name without a value in the class reads the one of the module.
#[test]
fn the_body_of_a_class_knows_which_names_have_a_value() {
    same_as_cpython(
        "the_body_of_a_class_knows_which_names_have_a_value",
        indoc! {"
            class C:
                for i in (1, 2, 3):
                    if i == 2:
                        k = 'x'
                        break
                else:
                    i = 0
                    k = 'y'
                j: int = i
            print(C.i, C.k, C.j)
        "},
    );
    same_as_cpython(
        "the_body_of_a_class_knows_which_names_have_a_value_2",
        indoc! {"
            i = 7
            class C:
                if i > 3:
                    z = i
                    i = 'a'
                else:
                    z = 0
                    i = 'b'
                print(i, z)
            print(C.i, i, C.z)
        "},
    );
    same_as_cpython(
        "the_body_of_a_class_knows_which_names_have_a_value_3",
        indoc! {"
            i = 7
            class C:
                i += 1
                j: int = i
                k: int = i + 1
            print(C.i, i, C.j)
        "},
    );
    same_as_cpython(
        "the_body_of_a_class_knows_which_names_have_a_value_4",
        indoc! {"
            class C:
                for q in 'ab':
                    if q == 'b':
                        break
                else:
                    assert 0, 'nunca'
                print(q)
            print(C.q)
        "},
    );
    same_as_cpython(
        "the_body_of_a_class_knows_which_names_have_a_value_5",
        indoc! {"
            class C:
                i: int = 0
                while True:
                    i += 1
                    z = i * 2
                    if i > 3:
                        break
                print(z)
            print(C.z)
        "},
    );
    same_as_cpython(
        "the_body_of_a_class_knows_which_names_have_a_value_6",
        indoc! {"
            class C:
                for x in [None, 'a']:
                    if x is None:
                        print('n')
                        continue
                    print(x + 'b')
                    break
                else:
                    x = 'z'
            print(C.x)
        "},
    );
}

#[test]
fn a_statement_in_the_body_of_a_class_raises() {
    same_as_cpython(
        "a_statement_in_the_body_of_a_class_raises",
        indoc! {"
            class C:
                x: int = 1
                while x > -2:
                    x -= 1
                    print(1 // x)
        "},
    );
    same_as_cpython(
        "a_statement_in_the_body_of_a_class_raises_2",
        indoc! {"
            class C:
                x: int = 1
                q: str = ''
                for q in 'ab':
                    assert x == 2, 'erro ' + q
        "},
    );
}

#[test]
fn an_attribute_of_a_statement_is_an_attribute_as_the_others() {
    same_as_cpython(
        "an_attribute_of_a_statement_is_an_attribute_as_the_others",
        indoc! {"
            class C:
                a, b = 1, 'x'
                def h(self) -> None:
                    self.a = 5
            c = C()
            print(c.a, c.b)
            c.h()
            c.b = 'y'
            print(c.a, c.b, C.a, C.b)
        "},
    );
    same_as_cpython(
        "an_attribute_of_a_statement_is_an_attribute_as_the_others_2",
        indoc! {"
            class R:
                a, b = 1, 2
            class D(R):
                a = 3
            def g(r: R) -> int:
                return r.a
            d = D()
            d.a = 4
            print(g(d), g(D()), g(R()))
            r: R = D()
            r.b = 8
            print(r.b, d.b)
        "},
    );
    same_as_cpython(
        "an_attribute_of_a_statement_is_an_attribute_as_the_others_3",
        indoc! {"
            class C:
                x: int
                if len('a') == 1:
                    x = 1
                else:
                    x = 2
            c = C()
            print(c.x)
            c.x = 6
            print(c.x, C.x)
            C.x = 3
            print(C().x)
        "},
    );
    same_as_cpython(
        "an_attribute_of_a_statement_is_an_attribute_as_the_others_4",
        indoc! {"
            class C:
                a, b = 1, 2
            class D(C):
                if C.a == 1:
                    a = C.a + 5
                else:
                    a = 0
                a += 1
            print(D.a, D.b, D().a, C.a)
            D.b = 5
            print(C.b, D.b)
        "},
    );
    same_as_cpython(
        "an_attribute_of_a_statement_is_an_attribute_as_the_others_5",
        indoc! {"
            class B:
                x: str | None = None
            class C(B):
                if len('a') == 1:
                    x = None
                else:
                    x = 'a'
            print(C.x, C().x)
            C.x = 'k'
            print(C.x, B.x)
        "},
    );
    same_as_cpython(
        "an_attribute_of_a_statement_is_an_attribute_as_the_others_6",
        indoc! {"
            class B:
                x: float = 1.0
            class C(B):
                x = 1
                x += 0.5
                x /= 2
            print(C.x)
        "},
    );
    same_as_cpython(
        "an_attribute_of_a_statement_is_an_attribute_as_the_others_7",
        indoc! {"
            class B:
                for i in [1, 2]:
                    break
                else:
                    i = 0
                t, u = {'a': [1]}, (1, 'b')
            class C(B):
                for i in range(4):
                    pass
                else:
                    i = 7
                t, u = {'b': [2]}, (3, 'c')
            class D(C):
                i = 9
            def k(b: type[B]) -> None:
                print(b.i, b.t, b.u)
            k(B)
            k(C)
            k(D)
        "},
    );
    same_as_cpython(
        "an_attribute_of_a_statement_is_an_attribute_as_the_others_8",
        indoc! {"
            class C:
                @staticmethod
                def f(x: int) -> int:
                    return x + 1
                xs: list[int] = []
                for i in range(3):
                    xs.append(f(i))
                    if i == 1:
                        break
                else:
                    i = 0
            print(C.xs, C.i)
        "},
    );
}

/// The read goes on to the attribute of the base, and raises without one.
#[test]
fn an_attribute_may_have_no_value_when_the_body_ends() {
    same_as_cpython(
        "an_attribute_may_have_no_value_when_the_body_ends",
        indoc! {"
            class B:
                i = 10
            class C(B):
                for i in range(0):
                    pass
            class D(C):
                for i in range(5):
                    pass
            def k(b: type[B], c: B) -> None:
                print(b.i + 1, c.i + 1)
            k(B, B())
            k(C, C())
            k(D, D())
            C.i = 4
            k(C, C())
            k(D, D())
        "},
    );
    same_as_cpython(
        "an_attribute_may_have_no_value_when_the_body_ends_2",
        indoc! {"
            class C:
                xs: list[int] = []
                for i in xs:
                    pass
            print(len(C.xs))
            print(C().i)
        "},
    );
    same_as_cpython(
        "an_attribute_may_have_no_value_when_the_body_ends_3",
        indoc! {"
            class C:
                xs: list[int] = []
                for i in xs:
                    pass
            print(C.i)
        "},
    );
    same_as_cpython(
        "an_attribute_may_have_no_value_when_the_body_ends_4",
        indoc! {"
            from math import pi
            class C:
                if pi > 3:
                    alfa = 1
                if pi > 4:
                    beta = 'x'
            print(C().alfa, C.alfa)
            try:
                print(C.beta)
            except AttributeError as e:
                print(e)
            try:
                print(C().beta)
            except AttributeError as e:
                print(e)
        "},
    );
    same_as_cpython(
        "an_attribute_may_have_no_value_when_the_body_ends_5",
        indoc! {"
            n: list[int] = []
            class B:
                for i in n:
                    pass
            class C(B):
                for i in n:
                    pass
            class D(C):
                i = 5
            def k(b: B) -> None:
                print(b.i)
            k(D())
            B.i = 1
            k(C())
            B.i = 2
            C.i = 3
            k(C())
            k(B())
        "},
    );
    same_as_cpython(
        "an_attribute_may_have_no_value_when_the_body_ends_6",
        indoc! {"
            class B:
                a: int | str | None = None
                b: object = 1
            class D(B):
                for a in [1, 2]:
                    pass
                for b in ['x']:
                    pass
            class E(B):
                xs: list[int] = []
                for a in xs:
                    pass
                for b in xs:
                    pass
            def k(b: type[B]) -> None:
                print(b.a, b.b)
            k(D)
            k(E)
            print(D.a, E.a, E().a, E().b)
        "},
    );
    same_as_cpython(
        "an_attribute_may_have_no_value_when_the_body_ends_7",
        indoc! {"
            class C:
                for i in range(0):
                    pass
                def s(self) -> None:
                    self.i = 8
            c = C()
            c.s()
            print(c.i)
            print(C().i)
        "},
    );
    same_as_cpython(
        "an_attribute_may_have_no_value_when_the_body_ends_8",
        indoc! {"
            class B:
                xs: list[int] = []
                for i in xs:
                    pass
            class C(B):
                pass
            def f(c: type[B]) -> None:
                try:
                    print(c.i)
                except AttributeError as e:
                    print(e)
            f(C)
            f(B)
            C.i = 3
            f(C)
            f(B)
        "},
    );
    same_as_cpython(
        "an_attribute_may_have_no_value_when_the_body_ends_9",
        indoc! {"
            from math import pi
            if pi > 4:
                item = 1
            xs: list[int] = []
            class C:
                for item in xs:
                    pass
                def f(self) -> None:
                    print(item)
            try:
                C().f()
            except NameError as e:
                print(e)
            C.item = 2
            C().f()
        "},
    );
    same_as_cpython(
        "an_attribute_may_have_no_value_when_the_body_ends_10",
        indoc! {"
            n: list[int] = []
            class C:
                for q in n:
                    pass
            C.q += 1
        "},
    );
    same_as_cpython(
        "an_attribute_may_have_no_value_when_the_body_ends_11",
        indoc! {"
            class B:
                def __init__(self) -> None:
                    self.a = 1
            class C(B):
                for a in [5]:
                    pass
            print(C().a, C.a)
        "},
    );
}

#[test]
fn the_body_of_a_class_deletes_a_name() {
    same_as_cpython(
        "the_body_of_a_class_deletes_a_name",
        indoc! {"
            x = 'm'
            class C:
                x, y = 1, 2
                print(x)
                del x
                print(x)
                x, y = 2, 3
                print(x)
                del x
            print(x, C.y)
        "},
    );
    same_as_cpython(
        "the_body_of_a_class_deletes_a_name_2",
        indoc! {"
            class B:
                x = 1
            class C(B):
                x = 2
                y: int = x
                del x
            print(C.x, C.y, C().x)
            C.x = 7
            print(C.x, B.x)
            c = C()
            c.x = 9
            print(c.x, C.x)
        "},
    );
    same_as_cpython(
        "the_body_of_a_class_deletes_a_name_3",
        indoc! {"
            class C:
                root: list[str] = ['a', 'b', 'c']
                for i, p in enumerate(root):
                    if p == 'b':
                        break
                else:
                    assert 0, 'no'
                root[i:i] = ['z']
                del i
            print(C.root, C.p)
        "},
    );
    same_as_cpython(
        "the_body_of_a_class_deletes_a_name_4",
        indoc! {"
            class C:
                xs: list[int] = [1, 2, 3]
                del xs[0]
                del xs[:1]
            print(C.xs)
        "},
    );
    same_as_cpython(
        "the_body_of_a_class_deletes_a_name_5",
        indoc! {"
            x = 5
            class C:
                x, y = 1, 2
                if len('a') == 1:
                    del x
                    print(x)
                    x = 3
                    print(x)
                print(x)
                while x > 0:
                    x -= 1
            print(C.x, x)
        "},
    );
    same_as_cpython(
        "the_body_of_a_class_deletes_a_name_6",
        indoc! {"
            class C:
                x, y = 1, 2
                for i in range(2):
                    z = i
                    if i == 1:
                        break
                    del z
                else:
                    z = 9
                print(z)
            print(C.z)
        "},
    );
    same_as_cpython(
        "the_body_of_a_class_deletes_a_name_7",
        indoc! {"
            class C:
                x, y = 1, 2
                for i in [1, 2]:
                    x = 4
                    if i == 2:
                        del x
            print(C.x)
        "},
    );
    same_as_cpython(
        "the_body_of_a_class_deletes_a_name_8",
        indoc! {"
            class C:
                a, b, c = 1, 'x', [2]
                del a, b
                print(c)
                del c
            print('ok')
        "},
    );
    same_as_cpython(
        "the_body_of_a_class_deletes_a_name_9",
        indoc! {"
            def f() -> None:
                print(1)
            class C:
                f: int = 1
                del f
                f()
        "},
    );
    same_as_cpython(
        "the_body_of_a_class_deletes_a_name_10",
        indoc! {"
            class C:
                len: int = 1
                del len
                print(len('abc'))
        "},
    );
    same_as_cpython(
        "the_body_of_a_class_deletes_a_name_11",
        indoc! {"
            class C:
                x, y = 1, 2
                for i in [1, 2]:
                    x = i
                    del x
        "},
    );
}

/// The checker does not compare the name of a statement with a method or
/// an attribute of another class.
#[test]
fn a_statement_in_the_body_of_a_class_that_is_unsupported() {
    for (source, what) in [
        (
            indoc! {"
                class B:
                    a = 1
                class C(B):
                    a: int = 1
                    del a
                print(C.a)
            "},
            "an attribute that may have no value, with another declaration in the base",
        ),
        (
            indoc! {"
                class B:
                    def f(self) -> int:
                        return 1
                class C(B):
                    f, g = 3, 4
                    del f
                print(C().f())
            "},
            "an attribute with the name of a method",
        ),
        (
            indoc! {"
                zz = 1
                class C:
                    del zz
            "},
            "a del of this name in a class",
        ),
        (
            indoc! {"
                class C:
                    x, y = 1, 2
                    for i in [1, 2]:
                        del x
                        x = i
                print(C.x)
            "},
            "a del of this name in a class",
        ),
        (
            indoc! {"
                def g(n: int) -> int:
                    return n
                class C:
                    for i in range(2):
                        pass
                    @staticmethod
                    def h(x: int) -> int:
                        return x
                    del h
            "},
            "a del of this name in a class",
        ),
        (
            indoc! {"
                class C:
                    __hash__: None = None
                    del __hash__
                print(hash(C()) == 1)
            "},
            "this name in a class",
        ),
        (
            indoc! {"
                i = 7
                class C:
                    for j in [1]:
                        print(i)
                        i = 1
                print(C.i)
            "},
            "a read of a name of the class in its body",
        ),
        (
            indoc! {"
                class C:
                    if 'a' < 'b':
                        len = 4
                    print(len('abc'))  # ty: ignore
            "},
            "a call of a function that the module does not define",
        ),
        (
            indoc! {"
                class C:
                    if True:
                        __slots__ = ('a',)
            "},
            "this name in a class",
        ),
        (
            indoc! {"
                class B:
                    f, g = 3, 4
                class C(B):
                    def f(self) -> int:
                        return 1
                def h(b: B) -> None:
                    print(b.f + 1)
                h(B())
                h(C())
            "},
            "an attribute with the name of a method",
        ),
        (
            indoc! {"
                class B:
                    def f(self) -> int:
                        return 1
                class C(B):
                    f, g = 3, 4
                def h(b: B) -> None:
                    print(b.f())
                h(B())
                h(C())
            "},
            "an attribute with the name of a method",
        ),
        (
            indoc! {"
                class B:
                    a, b = 1, 2
                class C(B):
                    a: str = 'x'
                def h(b: B) -> None:
                    print(b.a + 1, b.b)
                def k(b: type[B]) -> None:
                    print(b.a + 1, b.b)
                h(B())
                k(B)
                k(C)
            "},
            "an attribute of another type than the one of the base",
        ),
        (
            indoc! {"
                class B:
                    a, b = [1], 2
                class C(B):
                    a, b = ['x'], 2
                def k(b: type[B]) -> None:
                    print(b.a[0] + 1, b.b)
                k(B)
                k(C)
            "},
            "an attribute of another type than the one of the base",
        ),
    ] {
        assert_eq!(unsupported(source), what);
    }
}

/// The name of a method gives the function, and the one of a field of a
/// dataclass may give the object of `field(...)`.
#[test]
fn the_body_of_a_class_that_reads_another_name_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            class C:
                def f(self) -> int:
                    return 1

                x: object = f
        "}),
        "a read of a name of the class in its body"
    );
    assert_eq!(
        unsupported(indoc! {"
            x = 1

            class C:
                x: int = 2

                def x(self) -> int:  # ty: ignore
                    return 1

                y: object = x
        "}),
        "a read of a name of the class in its body"
    );
}

/// An assignment to an attribute of the class through an object gives the
/// object an attribute of its own, which hides the one of the class.
#[test]
fn an_assignment_through_an_object_hides_the_attribute_of_the_class() {
    same_as_cpython(
        "an_assignment_through_an_object_hides_the_attribute_of_the_class",
        indoc! {"
            class Conta:
                taxa: float = 0.5
                limite = 10

            class Poupanca(Conta):
                pass

            def zera(c: Conta) -> None:
                c.taxa = 0.0

            a = Conta()
            b = Conta()
            p = Poupanca()
            a.taxa = 0.25
            zera(p)
            print(a.taxa, b.taxa, p.taxa, Conta.taxa)
            Conta.taxa = 0.75
            print(a.taxa, b.taxa, p.taxa)
            b.limite += 5
            for p.limite in [1, 2]:
                pass
            a.limite, x = 3, 4
            print(a.limite, b.limite, p.limite, Conta.limite, x)
            del a.taxa
            print(a.taxa)
            del a.taxa
        "},
    );
    same_as_cpython(
        "an_assignment_through_an_object_hides_the_attribute_of_the_class_2",
        indoc! {"
            class C:
                n: int = 0

            class D(C):
                def __init__(self, n: int) -> None:
                    self.n = n
                    self.m = 1

            class E(D):
                pass

            def poe(c: C, n: int) -> None:
                c.n = n

            objetos: list[C] = [C(), D(2), E(3)]
            for c in objetos:
                print(c.n)
            poe(objetos[0], 5)
            poe(objetos[2], 6)
            for c in objetos:
                print(c.n)
            e = E(4)
            print(e.n, e.m)
        "},
    );
}

/// An assignment through a subclass to an attribute of a base gives the
/// subclass an attribute of its own, which its objects and subclasses read
/// from then on. Before it, the subclass reads the attribute of the base.
#[test]
fn an_assignment_through_a_subclass_gives_it_an_attribute_of_its_own() {
    same_as_cpython(
        "an_assignment_through_a_subclass_gives_it_an_attribute_of_its_own",
        indoc! {"
            class Animal:
                som: str = '...'
                patas = 4

            class Ave(Animal):
                pass

            class Pato(Ave):
                pass

            def mostra() -> None:
                print(Animal.som, Ave.som, Pato.som, Pato().som, Ave.patas)
                bichos: list[Animal] = [Animal(), Ave(), Pato()]
                print([b.som for b in bichos])

            mostra()
            Animal.som = 'oi'
            mostra()
            Ave.som = 'piu'
            mostra()
            Animal.som = 'grr'
            Ave.patas -= 2
            mostra()
            Pato.som += '!'
            mostra()
            print(Animal().patas, Pato().patas)
        "},
    );
}

/// The traceback of CPython suggests the field to a name of a method of a
/// class whose attribute has the name, also when the field has no value.
#[test]
fn a_name_error_suggests_a_field_without_a_value_that_the_class_has() {
    for (i, object) in ["A(0)", "B(0)", "A(1)", "C(0)"].into_iter().enumerate() {
        same_as_cpython(
            &format!("a_name_error_suggests_a_field_without_a_value_that_the_class_has_{i}"),
            &formatdoc! {"
                class A:
                    def __init__(self, n: int) -> None:
                        if n > 0:
                            self.n = n

                    def f(self) -> int:
                        return n

                class B(A):
                    n: int = 7

                class C:
                    n: int = 3

                    def __init__(self, n: int) -> None:
                        if n > 0:
                            self.n = n

                    def f(self) -> int:
                        return n

                {object}.f()
                n = 2
            "},
        );
    }
}

/// CPython suggests `self.n` in a method of a class whose subclass has
/// the field, when the object is of the subclass and the field has a value.
#[test]
fn a_name_error_suggests_a_field_of_a_subclass() {
    for (i, object) in ["C()", "D(True)", "D(False)", "E()"]
        .into_iter()
        .enumerate()
    {
        same_as_cpython(
            &format!("a_name_error_suggests_a_field_of_a_subclass_{i}"),
            &formatdoc! {"
                class C:
                    def f(self) -> int:
                        return n

                class D(C):
                    def __init__(self, b: bool) -> None:
                        if b:
                            self.n = 1

                class E(C):
                    def __init__(self) -> None:
                        self.n = 2

                {object}.f()
                n = 2
            "},
        );
    }
}

/// A field that only another method assigns has a value once the method
/// runs.
#[test]
fn a_field_that_only_another_method_assigns_has_a_value_after_the_call() {
    same_as_cpython(
        "a_field_that_only_another_method_assigns_has_a_value_after_the_call",
        indoc! {"
            class C:
                def __init__(self) -> None:
                    self.n = 0

                def reset(self) -> None:
                    self.m = 1

            c = C()
            c.reset()
            print(c.n, c.m)
            print(C().m)
        "},
    );
}

/// The body of the class gives each attribute its value, and a subclass
/// reads the attribute of its base unless its own body assigns one.
#[test]
fn a_class_attribute_has_the_value_of_the_body() {
    same_as_cpython(
        "a_class_attribute_has_the_value_of_the_body",
        indoc! {"
            class C:
                nome: str = 'c'
                taxa: float = 0.5
                ativo: bool = True
                itens: list[int] = []
                talvez: int | None = None

            class D(C):
                nome: str = 'd'

            print(C.nome, D.nome, C.taxa, D.taxa, C.ativo, C.itens, D.talvez)
            print(D.itens is C.itens)
        "},
    );
}

/// An assignment through the class changes the attribute that the class
/// and its subclasses read, and the field of an object stays.
#[test]
fn an_assignment_through_the_class_changes_the_attribute() {
    same_as_cpython(
        "an_assignment_through_the_class_changes_the_attribute",
        indoc! {"
            class Conta:
                total: int = 0
                taxa: float = 0.5
                saldo: float = 0.0

                def __init__(self, saldo: float) -> None:
                    self.saldo = saldo
                    Conta.total += 1

            class Poupanca(Conta):
                pass

            a = Conta(2.5)
            b = Poupanca(1.0)
            Conta.taxa = 0.75
            Conta.saldo = 9.0
            print(Conta.total, Poupanca.total, Poupanca.taxa)
            print(a.saldo, b.saldo, Conta.saldo)
        "},
    );
}

/// A `ClassVar` is an attribute of the class, which an object and a
/// subclass read.
#[test]
fn a_class_var_is_an_attribute_of_the_class() {
    same_as_cpython(
        "a_class_var_is_an_attribute_of_the_class",
        indoc! {"
            from typing import ClassVar

            class Conta:
                total: ClassVar[int] = 0
                taxa: ClassVar[float] = 0.5
                nome: str

                def __init__(self, nome: str) -> None:
                    self.nome = nome
                    Conta.total += 1

            class Poupanca(Conta):
                pass

            a = Conta('a')
            b = Poupanca('b')
            print(Conta.total, Poupanca.total, a.total, b.total, b.taxa)
            Poupanca.total = 10
            print(Conta.total, Poupanca.total, a.total, b.total)
        "},
    );
}

/// The decorator of a dataclass tests the defaults of the fields, and an
/// attribute of the class may hold a list or an object without a hash.
#[test]
fn an_attribute_of_a_dataclass_may_be_mutable() {
    same_as_cpython(
        "an_attribute_of_a_dataclass_may_be_mutable",
        indoc! {"
            from dataclasses import dataclass
            from typing import ClassVar

            class K:
                def __eq__(self, other: object) -> bool:
                    return True

            @dataclass
            class P:
                x: int
                nomes: ClassVar[list[str]] = []
                notas: ClassVar[dict[str, int]] = {}
                k: ClassVar[K] = K()

            P.nomes.append('a')
            P.notas['a'] = 1
            print(P(1), P.nomes, P.notas, P.k == P.k)
        "},
    );
}

/// An annotation without a value declares an attribute that an assignment
/// through the class gives. A read before the assignment raises
/// `AttributeError`, through the class and through an object.
#[test]
fn an_annotation_without_a_value_gives_an_attribute_on_an_assignment() {
    for read in [
        "Conta.limite",
        "Poupanca.limite",
        "Conta('a').limite",
        "Poupanca('b').limite",
        "Conta('a').dobro()",
        "Conta.taxa",
        "Poupanca('b').taxa",
    ] {
        same_as_cpython(
            "an_annotation_without_a_value_gives_an_attribute_on_an_assignment",
            &formatdoc! {"
                from typing import ClassVar

                class Conta:
                    limite: ClassVar[int]
                    taxa: float
                    nome: str

                    def __init__(self, nome: str) -> None:
                        self.nome = nome

                    def dobro(self) -> int:
                        return 2 * self.limite

                class Poupanca(Conta):
                    pass

                def ajusta() -> None:
                    Conta.limite = 3
                    Conta.taxa = 0.5

                def mostra() -> None:
                    print({read})

                ajusta()
                mostra()
                Poupanca.limite = 7
                Conta.limite += 1
                print(Conta.limite, Poupanca.limite, Conta('a').limite, Poupanca('b').dobro())
                print(Conta('a').nome, Poupanca('b').taxa)
            "},
        );
    }
}

/// A read of an attribute that only an assignment through the class gives
/// raises `AttributeError` with the name of the class of the object.
#[test]
fn a_read_before_the_assignment_through_the_class_raises() {
    for read in [
        "Conta.limite",
        "Poupanca.limite",
        "Conta('a').limite",
        "Poupanca('b').limite",
        "Poupanca('b').dobro()",
        "Conta('a').taxa",
        "Conta.nunca",
        "Poupanca('b').nunca",
    ] {
        same_as_cpython(
            "a_read_before_the_assignment_through_the_class_raises",
            &formatdoc! {"
                from typing import ClassVar

                class Conta:
                    limite: ClassVar[int]
                    taxa: float
                    nunca: ClassVar[str]

                    def __init__(self, nome: str) -> None:
                        self.nome = nome

                    def dobro(self) -> int:
                        return 2 * self.limite

                class Poupanca(Conta):
                    pass

                def ajusta() -> None:
                    Conta.limite = 3
                    Conta.taxa = 0.5

                print({read})
                ajusta()
            "},
        );
    }
}

/// An object whose field has a value reads the field, and one without
/// reads the attribute that the assignment through the class gives.
#[test]
fn a_field_hides_the_attribute_of_an_assignment_through_the_class() {
    same_as_cpython(
        "a_field_hides_the_attribute_of_an_assignment_through_the_class",
        indoc! {"
            class Conta:
                taxa: float

                def __init__(self, propria: bool) -> None:
                    if propria:
                        self.taxa = 0.25

            a = Conta(True)
            b = Conta(False)
            print(a.taxa)
            Conta.taxa = 0.5
            print(a.taxa, b.taxa, Conta.taxa)
            print(Conta(False).taxa)
        "},
    );
}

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

/// An attribute of an object hides a method of its class in CPython.
#[test]
fn a_field_with_the_name_of_a_method_is_unsupported() {
    for (source, at) in [
        (
            indoc! {"
                from dataclasses import dataclass
                from typing import Callable


                @dataclass
                class A:
                    def f(self) -> int:
                        return 1


                @dataclass
                class B(A):
                    f: Callable[[], int]


                print(B(lambda: 2).f())
            "},
            "f: Callable[[], int]",
        ),
        (
            indoc! {"
                from typing import Callable


                class A:
                    f: Callable[[], int]

                    def __init__(self) -> None:
                        self.f = lambda: 1


                class B(A):
                    def f(self) -> int:
                        return 2


                print(B().f())
            "},
            "f",
        ),
    ] {
        assert_eq!(
            unsupported_at(source),
            ("a field with the name of a method".to_owned(), at),
            "{source}"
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

/// A body of a class that assigns `__name__`, `__qualname__` or
/// `__module__` is unsupported.
#[test]
fn an_assignment_to_the_name_of_a_class_in_its_body_is_unsupported() {
    for line in [
        "__name__: str = 'n'",
        "__qualname__: str = 'q'",
        "__module__: str = 'm'",
    ] {
        assert_eq!(
            unsupported(&formatdoc! {"
                class C:
                    {line}

                print(C)
            "}),
            "an assignment to this name in a class"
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

#[test]
fn two_methods_of_the_same_name_are_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            class A:
                def f(self) -> int:
                    return 1

                def f(self) -> int:
                    return 2


            print(A().f())
        "}),
        "two methods of the same name"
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
    assert_eq!(String::from_utf8_lossy(&output.stdout), "");
    let stderr = String::from_utf8_lossy(&output.stderr);
    let end = indoc! {"
        \", line 13, in <module>
            print(a.x + 1)
                  ^^^
        spython: the property 'x' changed after the test that narrowed its type
    "};
    assert!(stderr.ends_with(end), "{stderr}");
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

/// CPython binds a function in an attribute of the class to the object.
#[test]
fn a_function_of_a_class_read_through_an_object_is_unsupported() {
    let what = "a function in an attribute of the class, read through an object";
    let source = indoc! {"
        from typing import Callable

        def f(x: int) -> int:
            return x

        class A:
            g: Callable[[int], int] = f

        g = A().g
    "};
    assert_eq!(unsupported_at(source), (what.to_owned(), "A().g"));
    let source = indoc! {"
        from dataclasses import dataclass, field

        def f(x: int) -> int:
            return x

        @dataclass
        class A:
            g: object = field(default=f, init=False)
    "};
    assert_eq!(
        unsupported_at(source),
        (
            "a function as the default of a field with init=False".to_owned(),
            "f"
        )
    );
    for ann in ["object", "Callable[[int], int] | None"] {
        let output = run(
            "a_function_of_a_class_read_through_an_object_is_unsupported",
            &formatdoc! {"
                from typing import Callable

                def f(x: int) -> int:
                    return x

                class A:
                    g: {ann} = None

                a = A()
                print(a.g is None)
                A.g = f
                print(A.g == f)
                print(a.g == f)
            "},
        );
        assert_eq!(String::from_utf8_lossy(&output.stdout), "True\nTrue\n");
        let stderr = String::from_utf8_lossy(&output.stderr);
        let end = formatdoc! {"
            \", line 13, in <module>
                print(a.g == f)
                      ^^^
            spython: the wasmgc backend does not support {what}
        "};
        assert!(stderr.ends_with(&end), "{stderr}");
    }
}

#[test]
fn a_class_attribute_of_object_read_through_an_object() {
    same_as_cpython(
        "a_class_attribute_of_object_read_through_an_object",
        indoc! {"
            class A:
                def m(self, x: int) -> int:
                    return x

            def f(x: int) -> int:
                return x

            a = A()

            class B:
                bound: object = a.m
                cls: object = A
                number: object = 1
                own: object = None

                def set(self) -> None:
                    self.own = f

            b = B()
            print(b.bound == a.m, b.cls == A, b.number, b.own)
            b.set()
            print(b.own == f)
        "},
    );
}

#[test]
fn a_class_attribute_that_a_call_assigns_after_the_test_stops() {
    for (ann, value, read) in [
        ("int | None", "1", "A.x + 1"),
        ("str | None", "'a'", "A.x.upper()"),
    ] {
        let name = "a_class_attribute_that_a_call_assigns_after_the_test_stops";
        let output = run(
            name,
            &formatdoc! {"
                class A:
                    x: {ann} = {value}


                def clear() -> None:
                    A.x = None


                if A.x is not None:
                    print({read})
                    clear()
                    print({read})
            "},
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        let end = formatdoc! {"
            \", line 12, in <module>
                print({read})
                      ^^^
            spython: the attribute changed after the test that narrowed its type
        "};
        assert!(stderr.ends_with(&end), "{stderr}");
        assert_eq!(output.stdout.iter().filter(|&&b| b == b'\n').count(), 1);
    }
}

/// The value runs before the read of the class, which raises `NameError`
/// before the `class` statement.
#[test]
fn an_assignment_to_a_class_attribute_reads_the_class_after_the_value() {
    same_as_cpython(
        "an_assignment_to_a_class_attribute_reads_the_class_after_the_value",
        indoc! {"
            def valor() -> int:
                print('valor')
                return 1

            def f() -> None:
                C.n = valor()

            f()

            class C:
                n: int = 0
        "},
    );
}

#[test]
fn a_method_takes_self_and_the_arguments() {
    same_as_cpython(
        "a_method_takes_self_and_the_arguments",
        indoc! {"
            class Point:
                x: int
                y: int

                def __init__(self, x: int, y: int) -> None:
                    self.x = x
                    self.y = y

                def scale(self, factor: int) -> \"Point\":
                    return Point(self.x * factor, self.y * factor)

                def move(self, dx: int = 1, dy: int = 0) -> None:
                    self.x += dx
                    self.y += dy

                def norm1(self) -> int:
                    return abs(self.x) + abs(self.y)

                def far(self, limit: int) -> bool:
                    return self.norm1() > limit

            def f(x: int) -> int:
                print(x)
                return x

            p = Point(3, 4).scale(2)
            print(p.x, p.y)
            p.move()
            p.move(dy=f(2), dx=f(1))
            p.move(f(3), f(4))
            print(p.x, p.y, p.norm1(), p.far(10), p.far(100))
        "},
    );
}

#[test]
fn an_exception_in_a_method_has_the_frame_of_the_method() {
    same_as_cpython(
        "an_exception_in_a_method_has_the_frame_of_the_method",
        indoc! {"
            class Conta:
                saldo: int

                def __init__(self) -> None:
                    self.saldo = 0

                def saca(self, valor: int) -> None:
                    if valor > self.saldo:
                        raise ValueError('saldo insuficiente')
                    self.saldo -= valor

                def esvazia(self) -> None:
                    self.saca(self.saldo + 1)

            c = Conta()
            c.saca(0)
            c.esvazia()
        "},
    );
}

#[test]
fn a_method_of_none_raises_attribute_error() {
    same_as_cpython(
        "a_method_of_none_raises_attribute_error",
        indoc! {"
            class No:
                proximo: 'No | None'

                def __init__(self) -> None:
                    self.proximo = None

                def corta(self) -> None:
                    self.proximo = None

                def anda(self) -> None:
                    if self.proximo is not None:
                        self.corta()
                        self.proximo.corta()

            a = No()
            a.proximo = No()
            a.anda()
            print('ok')
        "},
    );
}

#[test]
fn a_special_method_other_than_init_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            class Ponto:
                def __trunc__(self) -> int:
                    return 1
        "}),
        "this special method"
    );
}

/// A method that `__init__` calls before it assigns each field may read a
/// field without a value.
#[test]
fn a_method_call_in_init_before_each_field_may_raise() {
    same_as_cpython(
        "a_method_call_in_init_before_each_field_may_raise",
        indoc! {"
            class Ponto:
                x: int
                y: int

                def __init__(self) -> None:
                    self.x = 0
                    self.mostra()
                    self.y = 0

                def mostra(self) -> None:
                    print(self.x, self.y)

            Ponto()
        "},
    );
}

/// The suggestion of `self.total` depends on whether the field has a value.
#[test]
fn a_name_of_a_field_in_init_is_unsupported() {
    for source in [
        indoc! {"
            class A:
                def __init__(self) -> None:
                    self.total = total

            A()
            total = 2
        "},
        indoc! {"
            class B:
                def __init__(self) -> None:
                    print(total)

            class A(B):
                def __init__(self) -> None:
                    super().__init__()
                    self.total = 1

            A()
            total = 2
        "},
        indoc! {"
            class A:
                def __init__(self) -> None:
                    self.a = 1
                    self.xs = list(self.a + total for _ in range(2))
                    self.total = 1

            A()
            total = 2
        "},
        indoc! {"
            class A:
                def __init__(self) -> None:
                    self.x = 1
                    self.total = 1

                @property
                def x(self) -> int:
                    return 1

                @x.setter
                def x(self, v: int) -> None:
                    print(total)

            A()
            total = 2
        "},
        indoc! {"
            from dataclasses import dataclass, field

            @dataclass
            class A:
                a: int
                total: int = field(init=False)

                def __post_init__(self) -> None:
                    self.total = total

            A(1)
            total = 2
        "},
    ] {
        assert_eq!(unsupported(source), "the name of a field in __init__");
    }
}

#[test]
fn the_name_error_in_init_suggests_a_field_with_a_value() {
    same_as_cpython(
        "the_name_error_in_init_suggests_a_field_with_a_value_1",
        indoc! {"
            class A:
                def __init__(self, b: bool) -> None:
                    if b:
                        self.total = 1
                    print(total)

            try:
                A(False)
            finally:
                A(True)
            total = 2
        "},
    );
    same_as_cpython(
        "the_name_error_in_init_suggests_a_field_with_a_value_2",
        indoc! {"
            from dataclasses import dataclass

            @dataclass
            class A:
                total: int

                def __post_init__(self) -> None:
                    print(total)

            A(1)
            total = 2
        "},
    );
}

#[test]
fn an_object_writes_its_str_and_its_repr() {
    same_as_cpython(
        "an_object_writes_its_str_and_its_repr",
        indoc! {"
            from dataclasses import dataclass
            from enum import Enum

            class Fracao:
                num: int
                den: int

                def __init__(self, num: int, den: int) -> None:
                    self.num = num
                    self.den = den

                def __str__(self) -> str:
                    return str(self.num) + '/' + str(self.den)

                def __repr__(self) -> str:
                    return 'Fracao(' + str(self.num) + ', ' + str(self.den) + ')'

            class SoRepr:
                def __repr__(self) -> str:
                    return 'SoRepr()'

            @dataclass
            class Ponto:
                x: int
                y: int

                def __repr__(self) -> str:
                    return f'<{self.x}, {self.y}>'

            @dataclass
            class Nome:
                texto: str

                def __str__(self) -> str:
                    return self.texto

            class Cor(Enum):
                A = 1
                B = 2

                def __str__(self) -> str:
                    return self.name.lower()

            class Tam(Enum):
                P = 1

                def __repr__(self) -> str:
                    return 'Tam.P!'

            f = Fracao(1, 2)
            g: Fracao | None = f
            print(f, [f], repr(f), str(f), f'{f}', g)
            print(SoRepr(), [SoRepr()], str(SoRepr()))
            print(Ponto(1, 2), [Ponto(3, 4)], Nome('ana'), [Nome('bia')])
            print(Cor.A, [Cor.B], f'{Cor.A}', Tam.P, [Tam.P])
        "},
    );
}

/// `print` writes the arguments before the one whose `__str__` raises.
#[test]
fn an_exception_in_str_has_the_frame_of_str() {
    same_as_cpython(
        "an_exception_in_str_has_the_frame_of_str",
        indoc! {"
            class Ruim:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __str__(self) -> str:
                    return str(10 // self.n)

            print(Ruim(1), Ruim(2))
            print('a', Ruim(0), 'b')
        "},
    );
}

#[test]
fn a_conversion_with_parameters_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            class Ruim:
                def __str__(self, x: int = 0) -> str:
                    return 'ruim'

            print(Ruim())
        "}),
        "a conversion with these parameters"
    );
}

/// A subclass has the fields of its base first, takes the methods of the
/// base, and takes the `__init__` of the base when it has none.
#[test]
fn a_subclass_takes_the_fields_and_the_methods_of_its_base() {
    same_as_cpython(
        "a_subclass_takes_the_fields_and_the_methods_of_its_base",
        indoc! {"
            class Animal:
                nome: str
                patas: int

                def __init__(self, nome: str, patas: int) -> None:
                    self.nome = nome
                    self.patas = patas

                def descricao(self) -> str:
                    return self.nome + ' com ' + str(self.patas) + ' patas'

            class Cachorro(Animal):
                raca: str

                def __init__(self, nome: str, raca: str) -> None:
                    self.nome = nome
                    self.patas = 4
                    self.raca = raca

                def late(self) -> str:
                    return self.nome + ' late'

            class Gato(Animal):
                pass

            class Filhote(Cachorro):
                nome: str

            c = Cachorro('Rex', 'vira-lata')
            g = Gato('Mia', 4)
            f = Filhote('Bob', 'poodle')
            print(c.descricao(), c.late(), c.raca)
            print(g.descricao(), f.late(), f.descricao(), f.raca)
            c.patas = 3
            print(c.descricao())
        "},
    );
}

/// An object of a subclass writes its own class, through a value of its
/// class, of the base and of `object`.
#[test]
fn an_object_of_a_subclass_writes_its_own_class() {
    same_as_cpython(
        "an_object_of_a_subclass_writes_its_own_class",
        indoc! {"
            class A:
                def nome(self) -> str:
                    return str(self)

            class B(A):
                pass

            class C:
                x: int

                def __init__(self, x: int) -> None:
                    self.x = x

                def __repr__(self) -> str:
                    return 'C(' + str(self.x) + ')'

            class D(C):
                pass

            def mostra(x: object) -> None:
                print(x)

            def uniao(n: int) -> A | int:
                if n > 0:
                    return B()
                return n

            print(A(), B(), A().nome(), B().nome())
            print(repr(B()), f'{B()}', [D(1), D(2)])
            print(C(1), D(2), str(D(3)))
            mostra(B())
            mostra(D(4))
            print(uniao(1), uniao(0))
        "},
    );
}

/// A parameter of `int` keeps its value in the uniform value, so an
/// override may take `int | None` there.
#[test]
fn an_override_may_take_a_wider_parameter() {
    same_as_cpython(
        "an_override_may_take_a_wider_parameter",
        indoc! {"
            class A:
                def f(self, x: int) -> int:
                    return x

            class B(A):
                def f(self, x: int | None) -> int:
                    return 2 if x is None else x * 3

            def g(a: A) -> int:
                return a.f(4)

            print(g(A()), g(B()), B().f(None))
        "},
    );
}

/// An override may have defaults, and may add parameters with defaults.
/// A call that leaves out a default or names an argument takes the
/// default of the method that runs, as a call through a slot that adds
/// the parameters of the override does.
#[test]
fn an_override_takes_its_own_defaults() {
    same_as_cpython(
        "an_override_takes_its_own_defaults",
        indoc! {"
            class Base:
                def get(self, arg: str = '') -> str:
                    return 'base' + arg

                def tokens(self, text: str) -> str:
                    return 'base:' + text

                def add(self, x: int, acc: list[int] = []) -> list[int]:
                    acc.append(x)
                    return acc


            class Same(Base):
                def get(self, arg: str = '') -> str:
                    return 'same' + arg


            class Other(Base):
                def get(self, arg: str = '!') -> str:
                    return 'other' + arg

                def tokens(self, text: str, context: int = 7) -> str:
                    return 'other:' + text + str(context)

                def add(self, x: int, acc: list[int] = [0]) -> list[int]:
                    acc.append(x * 10)
                    return acc


            def show(b: Base) -> None:
                f = b.tokens
                print(b.get(), b.get('x'), b.get(arg='y'), b.tokens('t'), b.tokens(text='u'), f('v'))
                print(b.add(1), b.add(2), b.add(3, []), b.add(x=4))


            for b in [Base(), Same(), Other(), Other()]:
                show(b)
            print(Other().tokens('w', 8), Other().get())
        "},
    );
    // Only the class of the override has objects, and the slot takes
    // fewer parameters than the method.
    same_as_cpython(
        "an_override_takes_its_own_defaults",
        indoc! {"
            class Base:
                def tokens(self, text: str) -> str:
                    return 'base:' + text


            class Other(Base):
                def tokens(self, text: str, context: int = 7) -> str:
                    return 'other:' + text + str(context)


            def show(b: Base) -> None:
                print(b.tokens('t'))


            show(Other())
        "},
    );
}

/// An override takes its own default of a parameter that only a name fills.
#[test]
fn an_override_takes_its_own_default_of_a_keyword_parameter() {
    same_as_cpython(
        "an_override_takes_its_own_default_of_a_keyword_parameter",
        indoc! {"
            class A:
                def f(self, x: str, *, k: str = \"a\") -> str:
                    return x + k


            class B(A):
                def f(self, x: str, *, k: str = \"b\") -> str:
                    return x + k


            def g(a: A) -> None:
                print(a.f(\"x\"), a.f(\"x\", k=\"w\"))


            g(A())
            g(B())
        "},
    );
}

/// A result and a parameter of another rep than the ones of the base go
/// through the slot, which converts them.
#[test]
fn an_override_may_give_and_take_values_of_another_rep() {
    same_as_cpython(
        "an_override_may_give_and_take_values_of_another_rep",
        indoc! {"
            class A:
                def get(self) -> object:
                    return 1

                def quem(self) -> int | str:
                    return 1

                def nada(self) -> object:
                    return 2

                def num(self) -> int:
                    return 7


            class B(A):
                def get(self) -> str:
                    return \"b\"

                def quem(self) -> str:
                    return \"q\"

                def nada(self) -> None:
                    print(\"nada\")

                def num(self) -> bool:
                    return True


            def f(a: A) -> None:
                print(a.get(), a.quem(), a.nada(), a.num(), a.num() + 1)


            f(A())
            f(B())
            print(B().get().upper(), B().num())


            class D:
                def f(self, x: str) -> object:
                    return x


            class E(D):
                def f(self, x: object) -> str:
                    return str(x)


            class F(E):
                def f(self, x: object) -> str:
                    raise ValueError(\"c\")


            def h(a: D) -> None:
                print(a.f(\"u\"))


            h(D())
            h(E())
            print(E().f(3))
            h(F())


            class G:
                def f(self, x: str) -> int:
                    return 1


            class H(G):
                def f(self, x: str | None) -> int:
                    return 2 if x is None else len(x)


            def i(g: G) -> None:
                print(g.f('abc'))


            i(G())
            i(H())
            print(H().f(None))
        "},
    );
}

#[test]
fn a_subclass_outside_the_accepted_form_is_unsupported() {
    for (source, what) in [
        (
            indoc! {"
                class A:
                    @classmethod
                    def f(cls, x: int = 1) -> int:
                        return x

                class B(A):
                    @classmethod
                    def f(cls, x: int = 1) -> int:
                        return 2
            "},
            "an override of a method with defaults",
        ),
        (
            indoc! {"
                class A:
                    def f(self, x: int, *, k: int) -> int:
                        return x

                class B(A):
                    def f(self, x: int, y: int = 2, *, k: int) -> int:
                        return y
            "},
            "an override with other parameters or result",
        ),
        (
            indoc! {"
                from enum import Enum

                class A(Enum):
                    pass

                class B(A):
                    X = 1
            "},
            "an Enum as a base",
        ),
        (
            indoc! {"
                from dataclasses import dataclass

                @dataclass(frozen=True)
                class A:
                    x: int

                class B(A):
                    pass
            "},
            "a frozen dataclass as the base of a class without a decorator",
        ),
    ] {
        assert_eq!(unsupported(source), what, "{source}");
    }
}

/// `super().__init__(...)` assigns the fields of the base, and
/// `super().m()` calls the method of the base, in two levels.
#[test]
fn super_calls_the_method_of_the_base() {
    same_as_cpython(
        "super_calls_the_method_of_the_base",
        indoc! {"
            class Animal:
                nome: str

                def __init__(self, nome: str) -> None:
                    print('Animal', nome)
                    self.nome = nome

                def fala(self) -> str:
                    return self.nome + ' faz barulho'

            class Cachorro(Animal):
                raca: str

                def __init__(self, nome: str, raca: str = 'vira-lata') -> None:
                    super().__init__(nome)
                    self.raca = raca

                def late(self) -> str:
                    return super().fala() + ' e late'

            class Filhote(Cachorro):
                idade: int

                def __init__(self, nome: str, idade: int) -> None:
                    self.idade = idade
                    super().__init__(nome, raca='poodle')

                def chora(self) -> str:
                    return super().late() + ', ' + super().fala()

            class Vazio:
                def __init__(self) -> None:
                    super().__init__()

            class Outro(Vazio):
                pass

            f = Filhote('Bob', 1)
            print(f.nome, f.raca, f.idade)
            print(f.chora())
            print(Cachorro('Rex').late())
            Outro()
        "},
    );
}

/// An exception in the method of the base has the frame of the call
/// through `super()`.
#[test]
fn an_exception_through_super_has_the_frames_of_both_methods() {
    same_as_cpython(
        "an_exception_through_super_has_the_frames_of_both_methods",
        indoc! {"
            class A:
                x: int

                def __init__(self, x: int) -> None:
                    self.x = 10 // x

            class B(A):
                def __init__(self, x: int) -> None:
                    super().__init__(x)

            print(B(2).x)
            B(0)
        "},
    );
}

#[test]
fn super_outside_the_accepted_form_is_unsupported() {
    for (source, what) in [
        (
            indoc! {"
                class A:
                    x: int

                    def __init__(self) -> None:
                        self.x = 1

                class B(A):
                    y: int

                    def __init__(self) -> None:
                        super().__init__()
                        print(super().__init__)
                        self.y = 2
            "},
            "this attribute of super()",
        ),
        (
            indoc! {"
                class A:
                    def g(self) -> str:
                        return super().__repr__()
            "},
            "this attribute of super()",
        ),
        (
            indoc! {"
                class A:
                    def f(self) -> int:
                        return 1

                class B(A):
                    def g(self) -> int:
                        return super(B, self).f()
            "},
            "super with arguments",
        ),
    ] {
        assert_eq!(unsupported(source), what, "{source}");
    }
}

/// A value of a class holds an object of a subclass, and the checker
/// narrows a read after an assignment to the class of the object.
#[test]
fn an_object_of_a_subclass_is_a_value_of_its_base() {
    same_as_cpython(
        "an_object_of_a_subclass_is_a_value_of_its_base",
        indoc! {"
            class Animal:
                nome: str

                def __init__(self, nome: str) -> None:
                    self.nome = nome

                def descricao(self) -> str:
                    return 'animal ' + self.nome

            class Cachorro(Animal):
                def late(self) -> str:
                    return self.nome + ' late'

            class Gato(Animal):
                pass

            class Filhote(Cachorro):
                pass

            class Dono:
                pet: Animal | None

                def __init__(self) -> None:
                    self.pet = None

            def descreve(a: Animal) -> str:
                return a.descricao()

            def novo(nome: str) -> Cachorro:
                if nome == 'Bidu':
                    return Filhote(nome)
                return Cachorro(nome)

            def primeiro(animais: list[Animal]) -> Animal | None:
                if len(animais) > 0:
                    return animais[0]
                return None

            a: Animal = Cachorro('Rex')
            print(a.late(), descreve(a), descreve(Gato('Mia')))
            animais: list[Animal] = [Cachorro('Bob'), Gato('Tom')]
            animais.append(Cachorro('Max'))
            for b in animais:
                print(b.descricao(), b is animais[0])
            p = primeiro(animais)
            if p is not None:
                print(p.nome)
            d = Dono()
            d.pet = Cachorro('Fido')
            print(d.pet.late())
            x: Animal | None = None
            if len(animais) > 2:
                x = Gato('Lua')
            if x is not None:
                print(x.descricao())
            c: Animal = novo('Bidu')
            print(c.late(), novo('Rex').late())
            d.pet = novo('Bidu')
            print(d.pet.late())
        "},
    );
}

/// The number of casts in `module` to a final type, which an arm of a
/// dispatch makes to the exact type of its class.
fn casts_to_final_types(module: &compiler::Module) -> usize {
    use wasmparser::{HeapType, Operator, Parser, Payload, UnpackedIndex};

    let mut finals = Vec::new();
    let mut types = 0;
    let mut casts = 0;
    for payload in Parser::new(0).parse_all(&module.bytes) {
        match payload.expect("a valid module") {
            Payload::TypeSection(reader) => {
                for group in reader {
                    for ty in group.expect("a rec group").types() {
                        if ty.is_final {
                            finals.push(types);
                        }
                        types += 1;
                    }
                }
            }
            Payload::CodeSectionEntry(body) => {
                let mut ops = body.get_operators_reader().expect("the code");
                while !ops.eof() {
                    if let Operator::RefCastNonNull {
                        hty: HeapType::Concrete(UnpackedIndex::Module(index)),
                    } = ops.read().expect("an instruction")
                        && finals.contains(&index)
                    {
                        casts += 1;
                    }
                }
            }
            _ => {}
        }
    }
    casts
}

/// A call through a value of a class has an arm for each class that the
/// program makes, and none for a class that it never makes.
#[test]
fn a_call_has_an_arm_for_each_class_that_the_program_makes() {
    let program = |made: &str| {
        formatdoc! {"
            class A:
                def nome(self) -> str:
                    return 'a'

            class B(A):
                pass

            class C(A):
                pass

            class D(C):
                pass

            def f(x: A) -> None:
                print(x, x.nome())

            {made}
        "}
    };
    let arms = |made: &str| {
        let module =
            compile(&program(made), Path::new("tests.py")).expect("the program to compile");
        casts_to_final_types(&module)
    };
    let one = arms("f(B())");
    assert_eq!(arms("f(B())\nf(C())"), one + 1);
    assert_eq!(arms("f(B())\nf(C())\nf(D())"), one + 2);
    assert_eq!(arms("f(D())"), one);
}

/// A method that a subclass overrides runs the body of the class of the
/// object, through a value of the root, of a class in the middle and of a
/// leaf. The middle class is made in one program and not in the other,
/// and the root is never made.
#[test]
fn a_call_runs_the_method_of_the_class_of_the_object() {
    for (name, middle) in [
        ("a_call_runs_the_method_of_the_class_of_the_object", "B()"),
        (
            "a_call_runs_the_method_of_a_class_that_the_program_makes",
            "C()",
        ),
    ] {
        same_as_cpython(
            name,
            &formatdoc! {"
                class A:
                    def nome(self) -> str:
                        return 'A'

                    def fala(self) -> str:
                        return 'sou ' + self.nome()

                    def __str__(self) -> str:
                        return '<' + self.nome() + '>'

                class B(A):
                    def nome(self) -> str:
                        return 'B'

                class C(B):
                    def nome(self) -> str:
                        return 'C de ' + super().nome()

                class D(B):
                    def fala(self) -> str:
                        return 'D fala'

                class E(A):
                    pass

                def pela_raiz(a: A) -> str:
                    return a.nome() + ' ' + a.fala()

                def pelo_meio(b: B) -> str:
                    return b.nome() + ' ' + b.fala()

                def pela_folha(c: C) -> str:
                    return c.nome() + ' ' + c.fala()

                meio = {middle}
                raizes: list[A] = [meio, C(), D(), E()]
                for a in raizes:
                    print(pela_raiz(a), a)
                meios: list[B] = [meio, C(), D()]
                for b in meios:
                    print(pelo_meio(b), b)
                print(pela_folha(C()))
            "},
        );
    }
}

/// An `__init__` of the base that calls a method that the subclass
/// overrides runs the method of the subclass, which reads a field of the
/// subclass that its `__init__` assigns before `super().__init__`.
#[test]
fn the_init_of_the_base_calls_a_method_of_the_subclass() {
    same_as_cpython(
        "the_init_of_the_base_calls_a_method_of_the_subclass",
        indoc! {"
            class Base:
                texto: str

                def __init__(self) -> None:
                    self.texto = ''
                    self.texto = self.descreve()

                def descreve(self) -> str:
                    return 'base'

            class Filha(Base):
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n
                    super().__init__()

                def descreve(self) -> str:
                    return 'filha ' + str(self.n) + ' ' + super().descreve()

            print(Base().texto, Filha(3).texto)
        "},
    );
}

/// The `__init__` of a base may call a method of the subclass, which reads
/// a field that the `__init__` of the subclass assigns later.
#[test]
fn a_method_that_the_init_of_the_base_calls_may_read_a_field_of_the_subclass() {
    same_as_cpython(
        "a_method_that_the_init_of_the_base_calls_may_read_a_field_of_the_subclass",
        indoc! {"
            class Base:
                texto: str

                def __init__(self) -> None:
                    self.texto = ''
                    self.texto = self.descreve()

                def descreve(self) -> str:
                    return 'base'

            class Filha(Base):
                n: int

                def __init__(self, n: int) -> None:
                    super().__init__()
                    self.n = n

                def descreve(self) -> str:
                    return str(self.n)

            print(Base().texto)
            Filha(3)
        "},
    );
}

/// The call tests each class that the program makes, with 8 and with 16
/// classes.
#[test]
fn a_call_dispatches_among_many_classes() {
    for count in [8, 16] {
        let classes: String = (1..count)
            .map(|i| {
                formatdoc! {"
                    class C{i}(C0):
                        def valor(self) -> int:
                            return {i}

                "}
            })
            .collect();
        let made: Vec<String> = (0..count).map(|i| format!("C{i}()")).collect();
        same_as_cpython(
            &format!("a_call_dispatches_among_{count}_classes"),
            &formatdoc! {"
                class C0:
                    def valor(self) -> int:
                        return 0

                {classes}
                def soma(objetos: list[C0]) -> int:
                    total = 0
                    for o in objetos:
                        total = total * 3 + o.valor()
                    return total

                objetos: list[C0] = [{made}]
                print(soma(objetos), soma(objetos[::-1]))
            ", made = made.join(", ")},
        );
    }
}

/// A second `class` of a name gives the name a new class, and the code of
/// the module after it builds objects of the new class.
#[test]
fn a_second_class_replaces_the_class_of_the_name() {
    same_as_cpython(
        "a_second_class_replaces_the_class_of_the_name",
        indoc! {"
            from dataclasses import dataclass

            @dataclass
            class P:
                x: int

            p = P(1)
            print(p.x, p)

            class P:
                x: int

                def __init__(self, x: int) -> None:
                    self.x = x

                def dobro(self) -> int:
                    return 2 * self.x

                def __repr__(self) -> str:
                    return f'P({self.x})'

            class Q(P):
                pass

            q = P(3)
            print(q, q.dobro(), Q(4).dobro(), isinstance(Q(1), P))
            print(p.x, p)
        "},
    );
}

#[test]
fn a_call_of_a_name_of_two_classes_in_a_function_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            class P:
                pass

            def novo() -> None:
                P()

            class P:
                pass
        "}),
        "a call of a name of two classes"
    );
}

/// A call of `__init__` through an object runs the `__init__` of the
/// exact class of the object.
#[test]
fn an_explicit_call_of_init_runs_the_init_of_the_object() {
    same_as_cpython(
        "an_explicit_call_of_init_runs_the_init_of_the_object",
        indoc! {"
            class A:
                x: int

                def __init__(self, x: int) -> None:
                    self.x = x

            class B(A):
                def __init__(self, x: int) -> None:
                    super().__init__(x * 10)

            def reset(a: A) -> None:
                a.__init__(5)
                print(a.x)

            reset(A(1))
            reset(B(1))
        "},
    );
}

#[test]
fn a_call_of_init_that_a_subclass_overrides_otherwise_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            class A:
                x: int

                def __init__(self, x: int) -> None:
                    self.x = x

            class B(A):
                def __init__(self) -> None:
                    super().__init__(0)

            def reset(a: A) -> None:
                a.__init__(5)

            reset(B())
        "}),
        "a call of __init__ that a subclass overrides otherwise"
    );
}

/// An annotation in `__init__` reads its value alone. A bare annotation
/// of a field reads nothing, and a local may take a field that
/// `__init__` assigned before.
#[test]
fn an_annotation_in_init_reads_its_value_alone() {
    same_as_cpython(
        "an_annotation_in_init_reads_its_value_alone",
        indoc! {"
            class A:
                x: int
                y: int

                def __init__(self) -> None:
                    self.x: int
                    self.x = 1
                    n: int = self.x
                    self.y = n + 1

            a = A()
            print(a.x, a.y)
        "},
    );
}

/// An assignment with an annotation assigns the field in `__init__`.
#[test]
fn init_assigns_a_field_with_an_annotation() {
    same_as_cpython(
        "init_assigns_a_field_with_an_annotation",
        indoc! {"
            class C:
                x: int

                def __init__(self) -> None:
                    self.x: int = 1


            print(C().x)
        "},
    );
}

/// `id` gives each object a number that stays the same, a multiple of 16
/// as in CPython on Linux, through any static type of the object. The
/// field of the identity comes before the fields of each class, so the
/// fields keep their values.
#[test]
fn id_of_an_object_stays_the_same() {
    same_as_cpython(
        "id_of_an_object_stays_the_same",
        indoc! {"
            from dataclasses import dataclass
            from enum import Enum

            class P:
                pass

            class Q(P):
                def __init__(self, x: int, s: str | None) -> None:
                    self.x = x
                    self.s = s

            @dataclass(frozen=True)
            class D:
                a: int
                b: str

            class Cor(Enum):
                R = 1
                G = 2

            def same(a: P, b: P) -> bool:
                return id(a) == id(b)

            p = P()
            q = Q(3, None)
            print(id(p) == id(p), id(p) != id(q), id(p) % 16, id(q) % 16)
            print(same(q, q), same(p, q), same(Q(1, 'a'), Q(1, 'a')))
            print(q.x, q.s, Q(4, 'b').s)
            d = D(1, 'a')
            u: D | Q = d
            print(id(u) == id(d), d, id(Cor.R) == id(Cor(1)), id(Cor.R) == id(Cor.G))
            xs = [p, q]
            ys = xs
            print(id(xs) == id(ys), id(xs) == id(list(xs)), id(xs[1]) == id(q))
            m = {1: 'a'}
            s = {1}
            print(id(m) == id(m), id(s) != id(m), id(enumerate(xs)) > 0)
        "},
    );
}

/// The number of structs in the module of `source` whose fields start
/// with the id of the class and the identity of the object, which only the
/// field of the identity makes mutable.
fn structs_with_identity(source: &str) -> usize {
    use wasmparser::{CompositeInnerType, Parser, Payload, StorageType, ValType};

    let module = compile(source, Path::new("identity.py")).expect("the program compiled");
    let mut count = 0;
    for payload in Parser::new(0).parse_all(&module.bytes) {
        if let Payload::TypeSection(reader) = payload.expect("a valid module") {
            for group in reader {
                for ty in group.expect("a rec group").types() {
                    if let CompositeInnerType::Struct(ty) = &ty.composite_type.inner
                        && let [id, identity, ..] = &ty.fields[..]
                        && id.element_type == StorageType::Val(ValType::I32)
                        && !id.mutable
                        && identity.element_type == StorageType::Val(ValType::I32)
                        && identity.mutable
                    {
                        count += 1;
                    }
                }
            }
        }
    }
    count
}

/// Only the objects of a class whose identity the program asks for have
/// the field of the identity. The `repr` of a list gives the `repr` of
/// each class, and the default `repr` of `P` writes its address, but the
/// `repr` of the dataclass and of the list asks for no identity. The
/// fields of the classes hold `str`s, so no other field is a mutable `i32`.
#[test]
fn only_a_class_whose_identity_the_program_asks_for_has_the_field() {
    let program = |line: &str| {
        formatdoc! {"
            from dataclasses import dataclass

            class P:
                def __init__(self, s: str) -> None:
                    self.s = s

            @dataclass(frozen=True)
            class D:
                s: str

            p = P('a')
            print(p.s, D('b'), [1, 2])
            {line}
        "}
    };
    assert_eq!(structs_with_identity(&program("")), 1);
    assert_eq!(structs_with_identity(&program("print(id(D('c')) % 16)")), 2);
}

/// CPython shares an `int`, a `str`, a tuple, a `frozenset` or a `range`
/// between equal values in ways that the compiler does not follow, and a
/// value of `object` or of a union with `None` may be one of them. A
/// parameter keeps the type that the checker would narrow in a variable.
#[test]
fn id_of_a_value_without_identity_is_unsupported() {
    for (setup, value, ty) in [
        ("x = 1", "x", "Literal[1]"),
        ("x = 1.5", "x", "float*"),
        ("x = True", "x", "Literal[True]"),
        ("x = 'a'", "x", r#"Literal["a"]"#),
        ("x = (1, 2)", "x", "tuple[Literal[1], Literal[2]]"),
        ("x = frozenset([1])", "x", "frozenset[int]"),
        ("x = range(3)", "x", "range"),
        ("x = 1", "range(3)", "range"),
        ("x = 1", "frozenset([1])", "frozenset[int]"),
        ("x = 1", "tuple([1])", "tuple[int, ...]"),
        ("def f() -> None:\n    pass", "f", "def f() -> None"),
        (
            "from typing import NamedTuple\nclass N(NamedTuple):\n    a: int\nx = N(1)",
            "x",
            "N",
        ),
    ] {
        let source = format!("{setup}\nprint(id({value}))\n");
        assert_eq!(
            unsupported_at(&source),
            (format!("id of this type: {ty}"), value),
            "{setup}"
        );
    }
    for param in ["object", "list[int] | None"] {
        let source = format!("def f(x: {param}) -> int:\n    return id(x)\n");
        assert_eq!(
            unsupported_at(&source),
            (format!("id of this type: {param}"), "x"),
            "{param}"
        );
    }
}

/// The field of the identity comes before the fields of a class whose
/// fields may have no value, and a read of a field without one still
/// raises `AttributeError`.
#[test]
fn id_of_an_object_whose_fields_may_have_no_value() {
    same_as_cpython(
        "id_of_an_object_whose_fields_may_have_no_value",
        indoc! {"
            class Base:
                numero: int
                texto: str
                talvez: str | None

                def __init__(self, tem: bool) -> None:
                    if tem:
                        self.numero = 1
                        self.texto = 'a'
                        self.talvez = None

            x = Base(True)
            y = Base(False)
            print(id(x) != id(y), x.numero, x.texto, x.talvez)
            print(y.texto)
        "},
    );
}

/// An object without `__eq__` and without `__hash__` has the `hash` of its
/// identity, which is `id(x) >> 4` as in CPython on Linux, so it goes in a
/// `set` and is a key of a `dict`, through any static type of the object.
#[test]
fn an_object_without_eq_hashes_by_its_identity() {
    same_as_cpython(
        "an_object_without_eq_hashes_by_its_identity",
        indoc! {"
            from dataclasses import dataclass

            class P:
                pass

            class Q(P):
                def __init__(self, x: int) -> None:
                    self.x = x

            @dataclass(eq=False)
            class D:
                a: int

            a = P()
            b = Q(1)
            print(hash(a) == id(a) >> 4, hash(b) == hash(b), hash(a) != hash(b))
            s = {a, b, a}
            print(len(s), a in s, Q(1) in s, b in s)
            d: dict[P, int] = {a: 1, b: 2}
            d[a] += 10
            print(d[a], d[b], len(d))
            print({(a, 1): 3}[(a, 1)], frozenset([a, b]) == frozenset([b, a]))
            o: object = b
            print(hash(o) == hash(b), {o: 'o'}[b])
            x = D(1)
            print(hash(x) == id(x) >> 4, x in {x}, D(1) in {x})
        "},
    );
}

/// A class as a value is an object of `type`, with an identity of its own
/// like any object, for a class of the program, a builtin, an `Enum` and
/// a `TypedDict`.
#[test]
fn a_class_as_a_value_has_an_identity() {
    same_as_cpython(
        "a_class_as_a_value_has_an_identity",
        indoc! {"
            from enum import Enum
            from typing import TypedDict

            class A:
                pass

            class B(A):
                pass

            class Cor(Enum):
                R = 1

            class T(TypedDict):
                a: int

            def classe(x: A) -> type[A]:
                return type(x)

            print(id(A) == id(A), id(A) != id(B), id(classe(B())) == id(B))
            print(hash(A) == id(A) >> 4, hash(Cor) == id(Cor) >> 4, id(T) == id(T))
            u: type = int
            print(id(u) == id(int), id(int) == id(type(1)), id(int) != id(str))
            d: dict[type[A], int] = {A: 1, B: 2}
            print(len({int, A, A, B}), d[classe(B())], Cor in {Cor}, T in {T: 0})
        "},
    );
}

/// A method through its class is the function of the class, which takes
/// the object as its first argument and calls that method even when the
/// class of the object overrides it.
#[test]
fn a_method_through_its_class_takes_the_object_as_its_first_argument() {
    same_as_cpython(
        "a_method_through_its_class_takes_the_object_as_its_first_argument",
        indoc! {"
            from enum import Enum


            class B:
                def __init__(self, a: int, b: int = 2) -> None:
                    self.a = a
                    self.b = b

                def m(self, x: int) -> int:
                    return self.a + x


            class C(B):
                def __init__(self, a: int) -> None:
                    B.__init__(self, a, b=5)

                def m(self, x: int) -> int:
                    return B.m(self, x) * 10


            class D(C):
                pass


            class Cor(Enum):
                R = 1

                def nome(self, s: str) -> str:
                    return s + self.name


            c = C(1)
            print(c.a, c.b, c.m(3), B.m(c, 3), C.m(c, 3), D.m(D(2), 3))
            print(Cor.nome(Cor.R, 'x'))
        "},
    );
    same_as_cpython(
        "a_method_through_its_class_takes_the_object_as_its_first_argument",
        indoc! {"
            def antes() -> int:
                return B.m(B())


            print(antes())


            class B:
                def m(self) -> int:
                    return 1
        "},
    );
}

/// A value of one of two sibling classes is an object of their base, whose
/// methods and fields the value reads.
#[test]
fn two_sibling_classes_join_to_their_base() {
    same_as_cpython(
        "two_sibling_classes_join_to_their_base",
        indoc! {"
            class Animal:
                nome: str

                def __init__(self, nome: str) -> None:
                    self.nome = nome

                def fala(self) -> str:
                    return self.nome + ' ...'


            class Cao(Animal):
                def fala(self) -> str:
                    return self.nome + ' au'


            class Gato(Animal):
                pass


            def f(x: Cao | Gato) -> str:
                return x.fala() + ' ' + x.nome


            def g(c: bool) -> None:
                x = Cao('rex') if c else Gato('tom')
                print(x.fala(), isinstance(x, Cao))
                ys = [Cao('a'), Gato('b')]
                print([y.fala() for y in ys])
                z: Cao | Gato | None = None
                if c:
                    z = Gato('z')
                print(z.nome if z is not None else z)


            print(f(Cao('a')), f(Gato('b')))
            g(True)
            g(False)
        "},
    );
}

/// A value of one of two sibling classes reads, assigns and calls an
/// attribute that their base lacks through the class of the value.
#[test]
fn two_sibling_classes_take_an_attribute_their_base_lacks() {
    same_as_cpython(
        "two_sibling_classes_take_an_attribute_their_base_lacks",
        indoc! {"
            class A:
                pass


            class A1(A):
                def __init__(self) -> None:
                    self.v = 1

                def f(self) -> int:
                    return 10


            class A2(A):
                def __init__(self) -> None:
                    self.v = 2

                def f(self) -> int:
                    return 20


            def pick(c: bool) -> A1 | A2:
                return A1() if c else A2()


            for c in [True, False]:
                x = pick(c)
                print(x.v, x.f())
                x.v = 5
                x.v += 1
                print(x.v)
        "},
    );
}

#[test]
fn a_call_of_a_class_that_the_checker_finds_unreachable() {
    same_as_cpython(
        "a_call_of_a_class_that_the_checker_finds_unreachable",
        indoc! {"
            class A:
                def f(self) -> int:
                    return 1


            def g() -> None:
                return
                print(A().f())


            g()
            print(A().f())
        "},
    );
}

/// A subclass may give a tuple of a fixed length to an attribute that the
/// base declares as a tuple of any length, and a read through the base
/// gives it.
#[test]
fn a_fixed_tuple_goes_to_a_tuple_attribute_of_the_base() {
    same_as_cpython(
        "a_fixed_tuple_goes_to_a_tuple_attribute_of_the_base",
        indoc! {"
            class Item:
                def __init__(self, n: int) -> None:
                    self.n = n

                def __repr__(self) -> str:
                    return f'Item({self.n})'


            class Base:
                tokens: tuple[str, ...] = ()
                items: tuple[Item, ...] = ()

                def show(self) -> str:
                    return ','.join(self.tokens)


            class Sub(Base):
                tokens = ('a', 'b')
                items = (Item(1), Item(2))


            class Two(Base):
                tokens = ('x',)
                tokens = ('y', 'z', 'w')
                first: str = tokens[0]


            class Deep(Sub):
                tokens = ('d',)


            class Bare:
                names: tuple[str, ...]


            class BareSub(Bare):
                names = ('n', 'm')


            def read(b: Base) -> None:
                print(b.tokens, len(b.tokens), b.show(), b.items)


            def names(b: Bare) -> tuple[str, ...]:
                return b.names


            for b in [Base(), Sub(), Two(), Deep()]:
                read(b)
            print(Sub.tokens, Two.first, Deep.tokens, Deep.items)
            print(names(BareSub()), BareSub.names)
        "},
    );
}
