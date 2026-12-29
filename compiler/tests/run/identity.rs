//! The identity of an object: `id`, and the `hash` that comes from it.

use std::path::Path;

use indoc::{formatdoc, indoc};

use super::{compile, same_as_cpython, unsupported_at};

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
/// fields of the classes hold `str`s, and the structs of a program with
/// the list alone have the other mutable `i32`s, as the sign of a `BigInt`.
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
    let others = structs_with_identity("print([1, 2])\n");
    let asked = |line: &str| structs_with_identity(&program(line)) - others;
    assert_eq!(asked(""), 1);
    assert_eq!(asked("print(id(D('c')) > 0)"), 2);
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
