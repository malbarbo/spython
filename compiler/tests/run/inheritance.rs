//! The classes with a base.

use std::path::Path;

use indoc::{formatdoc, indoc};

use super::{compile, same_as_cpython, unsupported};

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
