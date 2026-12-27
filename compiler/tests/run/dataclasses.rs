//! The dataclasses.

use indoc::{formatdoc, indoc};

use super::{
    run, same_as_cpython, same_as_cpython_314, stops_at_the_int_limit, succeeds_as_cpython,
    unsupported, unsupported_at,
};

#[test]
fn a_dataclass_of_the_accepted_form_runs() {
    same_as_cpython(
        "a_dataclass_of_the_accepted_form_runs",
        indoc! {"
            import dataclasses
            from dataclasses import dataclass

            @dataclass
            class Tempo:
                \"\"\"Uma duração.\"\"\"

                horas: int
                minutos: 'int'

            @dataclass()
            class Vazia:
                pass

            @dataclasses.dataclass
            class Ponto:
                ...
                x: float
                y: float
                rotulo: str | None
                proximo: 'Ponto | None'
                tempo: Tempo

            def f(t: Tempo, p: Ponto | None) -> Ponto | None:
                return p

            print(1)
        "},
    );
}

/// The arguments run in the order of the call, and each one goes to the
/// field of its name.
#[test]
fn a_call_constructs_an_object_by_position_and_by_name() {
    same_as_cpython(
        "a_call_constructs_an_object_by_position_and_by_name",
        indoc! {"
            from dataclasses import dataclass

            @dataclass
            class Tempo:
                horas: int
                minutos: int
                rotulo: str | None
                parte: float

            def f(x: int) -> int:
                print(x)
                return x

            t = Tempo(f(1), 2, 'a', 2.5)
            u = Tempo(f(2), rotulo=None, minutos=f(3), parte=1.0)
            v = Tempo(parte=0.5, rotulo='b', minutos=f(4), horas=f(5))
            w = u
            print(t is u, u is w, v is not None)
            if t:
                print('um objeto é verdadeiro')
        "},
    );
}

/// The call reads the name of the class, which has a value once the
/// `class` statement runs.
#[test]
fn a_call_before_the_class_raises_name_error() {
    same_as_cpython(
        "a_call_before_the_class_raises_name_error",
        indoc! {"
            from dataclasses import dataclass

            def f() -> None:
                if P(1):
                    print(1)

            def g() -> None:
                f()

            g()

            @dataclass
            class P:
                x: int
        "},
    );
}

/// The `class` statement evaluates each default once, in the order of the
/// text, and a call without the argument takes the default.
/// A default with an operand of a union splits it by type, and holds it
/// in a variable of the body of the class.
#[test]
fn a_default_splits_a_union_by_type() {
    same_as_cpython(
        "a_default_splits_a_union_by_type",
        indoc! {"
            from dataclasses import dataclass


            def g(x: int) -> int | float:
                return x


            @dataclass
            class P:
                c: float = g(2) / 2
                d: float = g(3) * 1.5


            print(P())
        "},
    );
}

#[test]
fn the_class_evaluates_the_defaults() {
    same_as_cpython(
        "the_class_evaluates_the_defaults",
        indoc! {"
            from dataclasses import dataclass
            from enum import Enum

            class Cor(Enum):
                A = 1

            def f(x: int) -> int:
                print('default', x)
                return x

            print('antes')

            @dataclass
            class P:
                \"\"\"Um ponto.\"\"\"

                a: int
                b: int = f(1)
                c: float = f(2) / 2
                d: str | None = None
                e: Cor = Cor.A

            @dataclass
            class Q:
                p: P | None = None

            print('depois')
            p = P(1)
            q = P(1, c=0.5)
            r = P(e=Cor.A, a=f(3))
            print(p is q)
        "},
    );
}

#[test]
fn a_default_raises_in_the_frame_of_the_class() {
    for (name, default) in [
        ("a_default_raises_in_the_frame_of_the_class", "f(0)"),
        ("a_default_raises_name_error_for_its_class", "h()"),
    ] {
        same_as_cpython(
            name,
            &formatdoc! {"
                from dataclasses import dataclass

                def f(x: int) -> int:
                    return 1 // x

                def h() -> int:
                    return 1 if P(1) else 2

                @dataclass
                class P:
                    \"\"\"Um ponto.

                    Com duas linhas.
                    \"\"\"

                    a: int
                    b: int = {default}
                    c: int = 2
            "},
        );
    }
}

/// The decorator rejects a default that is an object of a dataclass, after
/// the body of the class runs.
#[test]
fn a_default_of_a_dataclass_raises_value_error() {
    for (name, decorator) in [
        ("a_default_of_a_dataclass_raises_value_error", "@dataclass"),
        (
            "a_default_of_a_dataclass_raises_value_error_after_a_call",
            "@dataclass()",
        ),
        (
            "a_default_of_a_dataclass_raises_value_error_after_a_module",
            "@dataclasses.dataclass",
        ),
    ] {
        same_as_cpython(
            name,
            &formatdoc! {"
                import dataclasses
                from dataclasses import dataclass

                @dataclass
                class P:
                    x: int

                {decorator}
                class Q:
                    a: int = 1
                    p: P = P(1)
                    q: P = P(2)

                print(1)
            "},
        );
    }
}

/// The decorator does not need the value of a class in an annotation.
#[test]
fn a_field_names_a_later_class() {
    same_as_cpython_314(
        "a_field_names_a_later_class",
        indoc! {"
            from dataclasses import dataclass, InitVar
            from typing import ClassVar

            @dataclass
            class No:
                v: int
                prox: No | None = None
                outra: Outra | None = None
                n: ClassVar[list[Outra]] = []
                m: ClassVar[No | None] = None
                k: InitVar[Outra | None] = None
                f: map[int] | None = None

                def __post_init__(self, k: Outra | None) -> None:
                    print(k)

            print(No(1, No(2)), No.n, No.m)

            @dataclass
            class Outra:
                x: int

            print(No(1, None, Outra(2), Outra(3)))
        "},
    );
}

/// The decorator of CPython makes a field of each of these names, and the
/// checker does not.
#[test]
fn a_marker_that_the_decorator_does_not_see_is_unsupported() {
    for (before, field, after) in [
        ("", "x: ClassVar[int] = 1", "from typing import ClassVar"),
        ("", "x: 'ClassVar[int]' = 1", "from typing import ClassVar"),
        ("", "x: InitVar[int] = 1", "from dataclasses import InitVar"),
        ("", "_: KW_ONLY", "from dataclasses import KW_ONLY"),
        (
            "from typing import ClassVar",
            "x: ClassVar[map[int] | None] = None",
            "",
        ),
        (
            "from typing import ClassVar",
            "x: ClassVar[int | 'P'] = 1",
            "",
        ),
    ] {
        let what = unsupported(&formatdoc! {"
            from dataclasses import dataclass
            {before}

            @dataclass
            class P:
                {field}

            {after}
        "});
        assert_eq!(what, "this annotation in a dataclass", "{field}");
    }
}

/// A class without the decorator does not read its annotations.
#[test]
fn a_class_var_of_a_plain_class_before_its_import() {
    same_as_cpython_314(
        "a_class_var_of_a_plain_class_before_its_import",
        indoc! {"
            class A:
                n: ClassVar[int] = 3
                m: ClassVar[int]
                k: int = 1

            from typing import ClassVar

            print(A.n, A().n, A.k)
        "},
    );
}

#[test]
fn a_field_in_quotes_takes_its_own_class() {
    same_as_cpython(
        "a_field_in_quotes_takes_its_own_class",
        indoc! {"
            from dataclasses import dataclass

            def f() -> None:
                print('default')
                return None

            @dataclass
            class No:
                v: int
                prox: 'No | None' = f()

            print(No(1, No(2)))
        "},
    );
}

#[test]
fn a_program_reads_and_assigns_the_fields() {
    same_as_cpython(
        "a_program_reads_and_assigns_the_fields",
        indoc! {"
            from dataclasses import dataclass
            from enum import Enum

            class Cor(Enum):
                A = 1
                B = 2

            @dataclass
            class No:
                v: int
                cor: Cor
                nome: str | None
                parte: float = 0.5
                prox: 'No | None' = None

            def soma(n: No | None) -> int:
                total = 0
                while n is not None:
                    total += n.v
                    n = n.prox
                return total

            def obj(n: No) -> No:
                print('objeto')
                return n

            def val(x: int) -> int:
                print('valor')
                return x

            a = No(1, Cor.A, None)
            b = No(2, Cor.B, 'b', prox=a)
            print(b.v, b.prox is a, b.cor == Cor.B, b.cor.name, b.nome, b.parte)
            b.v = 10
            b.v += 5
            b.parte *= 3.0
            b.nome = None
            print(b.v, b.nome is None, b.parte)
            if b.prox is not None:
                print(b.prox.v, b.prox.cor.value)
            print(soma(b))
            a.prox = b
            print(a.prox is b, a.prox.prox is a)
            obj(a).v = val(7)
            print(a.v)
        "},
    );
}

#[test]
fn the_repr_of_a_dataclass_has_the_repr_of_each_field() {
    same_as_cpython(
        "the_repr_of_a_dataclass_has_the_repr_of_each_field",
        indoc! {r#"
            from dataclasses import dataclass
            from enum import Enum

            class Cor(Enum):
                A = 1

            @dataclass
            class Vazia:
                pass

            @dataclass
            class No:
                v: int
                parte: float
                ok: bool
                nome: str
                apelido: str | None
                cor: Cor
                talvez: Cor | None
                vazia: Vazia
                prox: 'No | None' = None

            a = No(1, 0.5, True, "d'água", None, Cor.A, None, Vazia())
            b = No(-2, 1e300, False, 'b', 'x', Cor.A, Cor.A, Vazia(), a)
            print(a)
            print(repr(b))
            print(str(b) == repr(b), f'<{a}>')
            print(Vazia())
        "#},
    );
}

/// Each level of the `repr` has two frames, which CPython does not join,
/// and the recursion reaches the limit at half the depth of a function.
#[test]
fn a_deep_repr_raises_recursion_error() {
    same_as_cpython(
        "a_deep_repr_raises_recursion_error",
        indoc! {"
            from dataclasses import dataclass

            @dataclass
            class No:
                v: int
                prox: 'No | None'

            def lista(n: int) -> No | None:
                if n == 0:
                    return None
                return No(n, lista(n - 1))

            print(repr(lista(400))[:30])
            print(str(lista(0)), f'{lista(1)}')
            print(lista(600))
        "},
    );
}

/// The `RecursionError` of a deep `repr`, caught, leaves no object among
/// the objects whose `repr` runs, so a shorter part of the list writes
/// whole.
#[test]
fn a_caught_recursion_error_leaves_the_reprs_empty() {
    same_as_cpython(
        "a_caught_recursion_error_leaves_the_reprs_empty",
        indoc! {"
            from dataclasses import dataclass

            @dataclass
            class No:
                v: int
                prox: 'No | None'

            def lista(n: int) -> No | None:
                if n == 0:
                    return None
                return No(n, lista(n - 1))

            a = lista(600)
            try:
                print(a)
            except RecursionError:
                print('deep')
            b = a
            for _ in range(595):
                assert b is not None
                b = b.prox
            print(b)
        "},
    );
}

/// The traceback of an exception that nothing catches writes the `repr`
/// of the dataclass whose field raised it, which is no longer among the
/// objects whose `repr` runs.
#[test]
fn an_uncaught_exception_writes_the_dataclass_whose_repr_raised() {
    same_as_cpython(
        "an_uncaught_exception_writes_the_dataclass_whose_repr_raised",
        indoc! {"
            from dataclasses import dataclass


            class Bad:
                def __init__(self) -> None:
                    self.o: object = None
                    self.raised = False

                def __repr__(self) -> str:
                    if not self.raised:
                        self.raised = True
                        raise KeyError(self.o)
                    return 'Bad'


            @dataclass
            class O:
                b: Bad


            bad = Bad()
            o = O(bad)
            bad.o = o
            print(repr(o))
        "},
    );
}

/// `print` takes the `str` of each argument when it writes it, after it
/// evaluates every argument, and an error in a `str` comes after the
/// arguments before it are written.
#[test]
fn print_converts_each_argument_when_it_writes_it() {
    same_as_cpython(
        "print_converts_each_argument_when_it_writes_it",
        indoc! {"
            from dataclasses import dataclass

            @dataclass
            class No:
                v: int
                prox: 'No | None'

            def inc(n: No) -> int:
                n.v += 1
                return n.v

            def lista(n: int) -> No | None:
                if n == 0:
                    return None
                return No(n, lista(n - 1))

            a = No(1, None)
            b: No | None = a
            print(a, b, inc(a))
            print(1, lista(600))
        "},
    );
}

/// The checker keeps the narrowing of a place after a call that puts `None`
/// in it. A test for `None` and an attribute see the `None`.
#[test]
fn an_attribute_of_a_place_that_a_call_sets_to_none_raises() {
    for (i, (place, code)) in [
        ("c.v", "print(c.v.n)"),
        ("c.v", "c.v.n = 3"),
        ("c.v", "c.v.n += 3"),
        ("c.v", "c.v.p += 3"),
        ("c.v", "del c.v.k"),
        ("c.v", "print(c.v.m())"),
        ("c.cor", "print(c.cor.name)"),
        ("c.xs", "c.xs.append(1)"),
        ("c.xs", "c.xs.sort()"),
        ("c.t", "print(c.t.count(1))"),
        ("c.s", "print(1)"),
        ("xs[0]", "print(xs[0].n)"),
        ("d['a']", "print(d['a'].n)"),
        ("K.v", "print(K.v.n)"),
    ]
    .into_iter()
    .enumerate()
    {
        same_as_cpython(
            &format!("an_attribute_of_a_place_that_a_call_sets_to_none_raises_{i}"),
            &formatdoc! {"
                {PLACES}
                if {place} is not None:
                    reset()
                    print({place} is None, {place} is not None)
                    {code}
            "},
        );
    }
}

/// CPython goes on with the `None`, and no `except` takes the limit.
#[test]
fn a_place_that_a_call_sets_to_none_after_the_test_stops() {
    for (i, (place, code, what)) in [
        ("c.v", "print(c.v)", "the field 'v'"),
        ("c.v", "print(c.v == c)", "the field 'v'"),
        ("c.v", "print([c.v])", "the field 'v'"),
        ("c.xs", "print(len(c.xs))", "the field 'xs'"),
        ("c.xs", "print(c.xs[0])", "the field 'xs'"),
        ("c.xs", "c.xs += [1]", "the field 'xs'"),
        ("c.xs", "print([x for x in c.xs])", "the field 'xs'"),
        ("xs[0]", "print([xs[0]])", "the item"),
        ("d['a']", "print([d['a']])", "the item"),
        ("ns['a']", "ns['a'] += 1", "the item"),
        ("ls['a']", "ls['a'] += [1]", "the item"),
        ("K.v", "print([K.v])", "the attribute"),
    ]
    .into_iter()
    .enumerate()
    {
        let output = run(
            &format!("a_place_that_a_call_sets_to_none_after_the_test_stops_{i}"),
            &formatdoc! {"
                {PLACES}
                if {place} is not None:
                    reset()
                    try:
                        {code}
                    except Exception:
                        print('caught')
            "},
        );
        assert_eq!(String::from_utf8_lossy(&output.stdout), "", "{code}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        let end = format!("\nspython: {what} changed after the test that narrowed its type\n");
        assert!(stderr.ends_with(&end), "{code}: {stderr}");
    }
}

/// Places that hold a value or `None`, and `reset`, which puts `None` in each.
const PLACES: &str = indoc! {"
    from dataclasses import dataclass
    from enum import Enum

    class Cor(Enum):
        A = 1

    class D:
        def __init__(self) -> None:
            self.n = 1
            self.k = 1

        def m(self) -> int:
            return self.n

        @property
        def p(self) -> int:
            return self.n

        @p.setter
        def p(self, n: int) -> None:
            self.n = n

    @dataclass
    class C:
        v: D | None
        cor: Cor | None
        xs: list[int] | None
        t: tuple[int, int] | None
        s: str | None

    class K:
        v: D | None = D()

    c = C(D(), Cor.A, [2, 1], (1, 2), 'a')
    xs: list[D | None] = [D()]
    d: dict[str, D | None] = {'a': D()}
    ns: dict[str, int | None] = {'a': 1}
    ls: dict[str, list[int] | None] = {'a': [1]}

    def reset() -> None:
        c.v = None
        c.cor = None
        c.xs = None
        c.t = None
        c.s = None
        K.v = None
        xs[0] = None
        d['a'] = None
        ns['a'] = None
        ls['a'] = None
"};

/// An augmented assignment to a field reads the object once, before the
/// field and the value.
#[test]
fn an_augmented_assignment_reads_the_object_once() {
    let start = indoc! {"
        from dataclasses import dataclass

        @dataclass
        class No:
            v: int
            prox: 'No | None'

        def corta(n: No) -> None:
            n.prox = None

        def f() -> int:
            global t
            print('f')
            t = No(10, None)
            return 5

        t = No(1, No(2, None))
        u = t
    "};
    same_as_cpython(
        "an_augmented_assignment_assigns_the_object_before_the_value",
        &formatdoc! {"
            {start}
            t.v += f()
            print(u, t)
            if u.prox is not None:
                u.prox.v -= f()
            print(u, t)

            def g() -> No:
                print('g')
                return u

            g().v *= f()
            print(u, t)
        "},
    );
    same_as_cpython(
        "an_augmented_assignment_of_none_raises_before_the_value",
        &formatdoc! {"
            {start}
            if t.prox is not None:
                corta(t)
                t.prox.v += f()
        "},
    );
}

/// The `str` of an object in a union runs with the site of the `print`.
#[test]
fn print_of_an_object_in_a_union_has_the_site_of_the_print() {
    same_as_cpython(
        "print_of_an_object_in_a_union_has_the_site_of_the_print",
        indoc! {"
            from dataclasses import dataclass

            @dataclass
            class No:
                v: int
                prox: 'No | None'

            def lista(n: int) -> No:
                a = No(0, None)
                i = 0
                while i < n:
                    a = No(i, a)
                    i = i + 1
                return a

            def show(x: int | No) -> None:
                n = len('ab')
                print(x)

            show(lista(2000))
        "},
    );
}

/// The `print` of a union writes an object of a class that goes to a union
/// with the `str` of the class, and needs no `str` of another class.
#[test]
fn print_of_a_union_needs_the_str_of_the_classes_in_a_union() {
    same_as_cpython(
        "print_of_a_union_needs_the_str_of_the_classes_in_a_union",
        indoc! {"
            from dataclasses import dataclass

            @dataclass
            class A:
                v: int

            @dataclass
            class B:
                x: int | str

            def show(x: int | A) -> None:
                print(x)

            def make(n: int) -> int | A:
                if n > 0:
                    return A(n)
                return n

            def text(s: int | str) -> None:
                print(s)

            show(make(1))
            show(make(0))
            text('a')
            print(B(1).x)
        "},
    );
}

/// The read of a field of a union after a test has the type of the test.
#[test]
fn a_test_narrows_a_field_of_a_union() {
    same_as_cpython(
        "a_test_narrows_a_field_of_a_union",
        indoc! {"
            from dataclasses import dataclass

            @dataclass
            class P:
                nome: str | None
                idade: int | None
                peso: float | bool

            def f(p: P) -> int:
                if p.nome is not None and p.idade is not None:
                    s = p.nome
                    return len(s) + p.idade
                return 0

            print(f(P('ana', 3, 1.5)), f(P(None, 3, True)))
        "},
    );
}

/// A call that assigns a field of a union after the test that narrows the
/// field makes the read stop the program, where CPython goes on with the
/// value.
#[test]
fn a_field_of_a_union_that_a_call_assigns_after_the_test_stops() {
    let output = run(
        "a_field_of_a_union_that_a_call_assigns_after_the_test_stops",
        indoc! {"
            from dataclasses import dataclass

            @dataclass
            class P:
                nome: str | None

            def limpa(p: P) -> None:
                p.nome = None

            p = P('ana')
            if p.nome is not None:
                limpa(p)
                print(p.nome)
                s = p.nome
        "},
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "");
    let stderr = String::from_utf8_lossy(&output.stderr);
    let end = indoc! {"
        \", line 13, in <module>
            print(p.nome)
                  ^^^^^^
        spython: the field 'nome' changed after the test that narrowed its type
    "};
    assert!(stderr.ends_with(end), "{stderr}");
}

/// The `repr` of an object inside its own `repr` is `...`.
#[test]
fn the_repr_of_a_cycle_writes_three_dots() {
    same_as_cpython(
        "the_repr_of_a_cycle_writes_three_dots",
        indoc! {"
            from dataclasses import dataclass

            @dataclass
            class No:
                v: int
                prox: 'No | None'

            @dataclass
            class Par:
                a: No
                b: No

            a = No(1, None)
            a.prox = a
            print(a)
            b = No(2, a)
            a.prox = b
            print(b, a)
            print(Par(a, a))
            print(repr(a) == str(a))
        "},
    );
}

/// The `__eq__` of a dataclass returns `True` for the same object before
/// it compares the fields, so an object with a `nan` or with a cycle is
/// equal to itself.
#[test]
fn objects_of_a_dataclass_compare_by_their_fields() {
    same_as_cpython(
        "objects_of_a_dataclass_compare_by_their_fields",
        indoc! {"
            from dataclasses import dataclass
            from enum import Enum

            class Cor(Enum):
                A = 1
                B = 2

            @dataclass
            class P:
                x: int
                y: float
                nome: str | None
                cor: Cor | None

            @dataclass
            class Q:
                x: int

            @dataclass
            class No:
                v: int
                prox: 'No | None'

            @dataclass
            class Vazia:
                pass

            def iguais(p: P | None, q: P | None) -> bool:
                return p == q

            a = P(1, 2.0, None, Cor.A)
            b = P(1, 2.0, None, Cor.A)
            c = P(1, 2.0, 'c', None)
            print(a == b, a != b, a == c, a != c, a == a)
            n = P(1, float('nan'), None, None)
            print(n == n, n == P(1, n.y, None, None))
            print(iguais(None, None), iguais(a, None), iguais(None, a), iguais(a, b))
            print(a == Q(1), Q(1) != a, Q(1) == 1, Vazia() == Vazia())
            l1 = No(1, No(2, None))
            print(l1 == No(1, No(2, None)), l1 == No(1, None), l1 != No(1, No(3, None)))
            c1 = No(1, None)
            c1.prox = c1
            print(c1 == c1, c1 != c1)
            c2 = No(1, None)
            c2.prox = c2
            print(c1 == c2)
        "},
    );
}

/// A frozen dataclass is hashable, so an object of it may be a default.
#[test]
fn a_frozen_dataclass_runs() {
    same_as_cpython(
        "a_frozen_dataclass_runs",
        indoc! {"
            import dataclasses
            from dataclasses import dataclass

            @dataclass(frozen=True)
            class Ponto:
                x: int
                y: int = 0

            @dataclasses.dataclass(frozen=True)
            class No:
                v: int
                prox: 'No | None'

            @dataclass
            class Caixa:
                canto: Ponto = Ponto(1, 2)

            def lista(n: int) -> No | None:
                if n == 0:
                    return None
                return No(n, lista(n - 1))

            p = Ponto(3)
            print(p, p.x + p.y, p == Ponto(3, 0), Caixa(), Caixa().canto is Caixa().canto)
            print(lista(2), lista(3) == lista(3), lista(3) != lista(2))
            print(lista(600))
        "},
    );
}

/// A dataclass with `eq=False` compares by identity, and a subclass takes
/// the `__eq__` of the nearest dataclass that has one, with its fields and
/// the line of its text.
#[test]
fn a_dataclass_with_eq_false_compares_by_identity() {
    same_as_cpython(
        "a_dataclass_with_eq_false_compares_by_identity",
        indoc! {"
            from dataclasses import dataclass

            class V:
                def __eq__(self, other: object) -> bool:
                    raise ValueError('v')

            @dataclass(eq=False)
            class P:
                x: int

            @dataclass(frozen=False)
            class Q(P):
                v: V | None = None

            @dataclass(eq=False)
            class R(Q):
                z: int = 0

            @dataclass(eq=False, frozen=True)
            class F:
                x: int

            p = P(1)
            print(p == P(1), p == p, p != P(1), F(1) == F(1))
            print(Q(1) == Q(1), R(1, None, 3) == R(1, None, 4), R(1) == R(2))
            print(Q(1) == R(1), P(1) == Q(1))
            xs: list[P] = [P(1), Q(1), R(1)]
            print(xs[1] == Q(1), xs[2] == R(1), P(1) in xs, R(1, None, 5) in xs)
            r = R(1, V())
            print(r == r, R(1, V()) == R(2, V()))
            print(R(1, V()) == R(1, V()))
        "},
    );
}

/// The `__hash__` that `unsafe_hash=True` writes has a frame in the
/// traceback of an error in the `hash` of a field.
#[test]
fn the_hash_of_unsafe_hash_has_a_frame() {
    same_as_cpython(
        "the_hash_of_unsafe_hash_has_a_frame",
        indoc! {"
            from dataclasses import dataclass

            class P:
                def __hash__(self) -> int:
                    raise ValueError('h')

            @dataclass(unsafe_hash=True)
            class A:
                p: P

            hash(A(P()))
        "},
    );
}

/// The `__hash__` of a frozen dataclass comes after `__setattr__` and
/// `__delattr__` in the text that the module `dataclasses` writes.
#[test]
fn the_hash_of_a_frozen_dataclass_has_a_frame() {
    same_as_cpython(
        "the_hash_of_a_frozen_dataclass_has_a_frame",
        indoc! {"
            from dataclasses import dataclass

            class P:
                def __hash__(self) -> int:
                    raise ValueError('h')

            @dataclass(frozen=True, order=True)
            class A:
                x: int
                p: P | int

                def __post_init__(self) -> None:
                    pass

            print(len({A(1, 2), A(1, 2), A(2, 2)}))
            hash(A(1, P()))
        "},
    );
}

/// The decorator keeps a `__hash__` of the body, which has no frame of the
/// module `dataclasses` in the traceback.
#[test]
fn a_dataclass_keeps_the_hash_of_its_body() {
    for (i, options) in ["", "(frozen=True)", "(eq=False)"].into_iter().enumerate() {
        same_as_cpython(
            &format!("a_dataclass_keeps_the_hash_of_its_body_{i}"),
            &formatdoc! {"
                from dataclasses import dataclass

                @dataclass{options}
                class A:
                    n: int

                    def __hash__(self) -> int:
                        return 6 // self.n

                a = A(2)
                print(hash(a), {{a: 5}}[a], len({{a, a, A(3)}}))
                print({{A(0): 1}})
            "},
        );
    }
}

/// `unsafe_hash=True` gives a dataclass the `hash` of its fields, with
/// `eq` or without it, and a subclass with `eq=False` keeps it.
#[test]
fn a_dataclass_with_unsafe_hash_has_the_hash_of_its_fields() {
    same_as_cpython(
        "a_dataclass_with_unsafe_hash_has_the_hash_of_its_fields",
        indoc! {"
            from dataclasses import dataclass

            @dataclass(unsafe_hash=True)
            class P:
                x: int
                y: str = 'a'

            @dataclass(eq=False, unsafe_hash=True)
            class Q:
                x: int

            @dataclass(eq=False)
            class S(P):
                z: int = 0

            p = P(1)
            d = {P(1): 'um', P(2, 'b'): 'dois'}
            print(d[p], P(1) == P(1), Q(1) == Q(1))
            p.x = 2
            print(d.get(p), d.get(P(1)), d.get(P(2, 'b')), len({Q(1), Q(1)}))
            print(S(1) in {P(1), S(1)}, S(1, 'a', 2) in {S(1, 'a', 3)})
        "},
    );
}

/// `order=True` compares two objects of the same class as tuples of the
/// fields of the nearest dataclass with an order, and objects of two
/// classes raise `TypeError`.
#[test]
fn a_dataclass_with_order_compares_its_fields_as_a_tuple() {
    same_as_cpython(
        "a_dataclass_with_order_compares_its_fields_as_a_tuple",
        indoc! {"
            from dataclasses import dataclass

            @dataclass(order=True)
            class P:
                x: int
                y: str

            @dataclass(order=True)
            class Q(P):
                z: int = 0

            @dataclass
            class R(P):
                w: float = 0.0

            @dataclass(order=True)
            class V:
                pass

            print(P(1, 'a') < P(1, 'b'), P(2, 'a') <= P(1, 'z'), P(1, 'a') > P(0, 'a'))
            print(P(1, 'a') >= P(1, 'a'), Q(1, 'a', 2) < Q(1, 'a', 3))
            print(R(1, 'a', 2.0) < R(1, 'b', 1.0), R(1, 'a') <= R(1, 'a', 5.0))
            print(V() < V(), V() <= V(), V() >= V())
            xs = [P(3, 'c'), P(1, 'b'), P(1, 'a')]
            print(sorted(xs), max(xs), min(xs))
            ys: list[P] = [Q(2, 'a'), Q(1, 'a', 5), Q(1, 'a', 2)]
            print(sorted(ys), max(ys))
            p: P = Q(1, 'a')
            print(Q(1, 'a') < p)
            print(P(1, 'a') < p)
        "},
    );
}

/// A field without an order raises in the frame of the method that the
/// module `dataclasses` writes.
#[test]
fn an_order_of_a_dataclass_raises_in_its_method() {
    same_as_cpython(
        "an_order_of_a_dataclass_raises_in_its_method",
        indoc! {"
            from dataclasses import dataclass

            @dataclass(order=True)
            class P:
                x: int
                y: int | None
                z: list[int]

            print(P(1, None, [1]) < P(2, None, [0]), P(1, 2, [1]) < P(1, 2, [2]))
            print(P(1, None, [1]) >= P(1, 2, [0]))
        "},
    );
}

/// A field that may be `None` finds its order when the program runs.
#[test]
fn an_order_of_a_dataclass_takes_fields_that_may_be_none() {
    same_as_cpython(
        "an_order_of_a_dataclass_takes_fields_that_may_be_none",
        indoc! {"
            from dataclasses import dataclass

            @dataclass(order=True)
            class P:
                x: str | None
                y: 'P | None' = None

            print(P('a') < P('b'), P('a', P('a')) < P('a', P('b')), P(None) <= P(None))
            print(P(None) < P('b'))
        "},
    );
}

/// `kw_only=True` takes the fields of the body by name alone, and a call
/// evaluates its arguments in its own order.
#[test]
fn a_dataclass_with_kw_only_takes_its_fields_by_name() {
    same_as_cpython(
        "a_dataclass_with_kw_only_takes_its_fields_by_name",
        indoc! {"
            from dataclasses import dataclass

            def v(x: int) -> int:
                print('v', x)
                return x

            @dataclass
            class B:
                a: int
                b: int = 2

            @dataclass(kw_only=True)
            class K(B):
                c: int
                d: str = 'd'

            @dataclass(kw_only=True, frozen=True)
            class F:
                x: int
                y: int = 0

            @dataclass(kw_only=True)
            class M(K):
                e: int = 9

                def zera(self) -> None:
                    super().__init__(5, c=v(6))

            k = K(v(1), c=v(3), b=v(2))
            print(k, K(0, c=1, d='x'), F(y=v(5), x=v(4)), F(x=1) == F(x=1, y=0))
            m = M(1, c=2, e=3)
            m.zera()
            print(m, M(e=1, c=2, a=0))
        "},
    );
}

/// `field()` gives a field its default and leaves it out of the
/// `__init__`, of the `repr` or of the comparisons and the `hash`.
#[test]
fn a_field_of_a_dataclass_takes_the_options_of_field() {
    same_as_cpython(
        "a_field_of_a_dataclass_takes_the_options_of_field",
        indoc! {"
            from dataclasses import dataclass, field
            import dataclasses

            @dataclass(order=True, unsafe_hash=True)
            class P:
                x: int = field(default=1, init=False, repr=False)
                y: int = field(default=2, compare=False, kw_only=True)
                z: int = 3
                w: str = dataclasses.field(default='w', repr=True)

            @dataclass(unsafe_hash=True)
            class Q(P):
                x: int = 7
                v: int = field(default=0, init=False)

                def zera(self) -> None:
                    super().__init__(z=0)

            print(P(), P(z=4, y=5), P() == P(y=9), P(z=1) < P(z=2), P(y=1) < P(y=2))
            print({P(y=1): 1}[P(y=2)], Q(), Q(x=1, z=2), Q(1) == Q(1, y=5))
            q = Q(5)
            q.v = 3
            print(q, q.v)
            q.zera()
            print(q)
        "},
    );
}

/// The `__init__` that the module `dataclasses` writes leaves out a
/// field with `init=False`, which moves the lines of the other methods.
#[test]
fn a_field_without_init_moves_the_lines_of_the_methods() {
    for (name, last) in [
        ("eq", "print(P(1, V()) == P(1, V()))"),
        ("repr", "print(P(1, V()))"),
    ] {
        same_as_cpython(
            &format!("a_field_without_init_moves_the_lines_of_the_methods_{name}"),
            &formatdoc! {"
                from dataclasses import dataclass, field

                class V:
                    def __eq__(self, other: object) -> bool:
                        raise ValueError('eq')

                    def __repr__(self) -> str:
                        raise ValueError('repr')

                @dataclass
                class P:
                    a: int
                    b: int = field(default=0, init=False)
                    c: int = field(default=5, init=False, repr=False)
                    d: V | None = None

                print(P(1) == P(2))
                {last}
            "},
        );
    }
}

/// `default_factory` gives each object a new `list`, `dict` or `set`,
/// after the arguments, when the call leaves the field out or the field
/// has `init=False`.
#[test]
fn a_default_factory_gives_each_object_a_new_value() {
    same_as_cpython(
        "a_default_factory_gives_each_object_a_new_value",
        indoc! {"
            from dataclasses import dataclass, field

            def v(x: int) -> int:
                print('v', x)
                return x

            @dataclass
            class T:
                nome: str
                notas: list[float] = field(default_factory=list)
                idade: dict[str, int] = field(default_factory=dict)
                tags: set[str] = field(default_factory=set, repr=False)
                extra: list[int] | None = field(default_factory=list)
                hist: list[int] = field(default_factory=list, init=False)
                n: int = 0

            @dataclass
            class U(T):
                def zera(self) -> None:
                    super().__init__('z', n=v(9))

            a = U('a')
            b = T('b', n=v(1))
            a.notas.append(1.5)
            a.hist.append(3)
            print(a, b, a.notas is b.notas, a.hist is b.hist, T('c', [2.0], {'x': v(2)}))
            a.zera()
            print(a, a.hist, a.tags, T('x', extra=None))
        "},
    );
}

/// `KW_ONLY` is no field, and the fields after it take their values by
/// name alone.
#[test]
fn kw_only_makes_the_fields_after_it_keyword_only() {
    same_as_cpython(
        "kw_only_makes_the_fields_after_it_keyword_only",
        indoc! {"
            from dataclasses import dataclass, field, KW_ONLY
            import dataclasses

            @dataclass
            class P:
                x: int
                _: KW_ONLY
                y: int = 0
                z: str = field(default='z')

            @dataclass
            class Q(P):
                w: int = 1
                _: dataclasses.KW_ONLY
                v: list[int] = field(default_factory=list)

            print(P(1), P(1, y=2), P(z='a', x=3), Q(1, 2), Q(1, v=[3], y=5))
        "},
    );
}

/// A field that a subclass declares again is keyword-only as the subclass
/// says, and keeps its place in the `repr`.
#[test]
fn a_subclass_changes_which_fields_are_keyword_only() {
    same_as_cpython(
        "a_subclass_changes_which_fields_are_keyword_only",
        indoc! {"
            from dataclasses import dataclass, field, InitVar

            @dataclass(kw_only=True)
            class P:
                x: int = 1
                y: int = field(default=2, kw_only=False)
                z: int = 3

            @dataclass
            class Q(P):
                x: int = 4
                y: int = field(default=5, kw_only=True)
                k: InitVar[int] = 6
                w: int = 7

                def __post_init__(self, k: int) -> None:
                    print('k', k)

            class R(Q):
                pass

            print(P(8), P(8, x=9), Q(8), Q(8, 9, 10), Q(8, 9, y=11, z=12), R(8, 9, 10))
        "},
    );
}

/// A field that is no parameter of the `__init__` does not make a call with
/// `*args` or through a class value depend on the keyword-only fields.
#[test]
fn a_keyword_only_field_without_init_is_no_parameter() {
    same_as_cpython(
        "a_keyword_only_field_without_init_is_no_parameter",
        indoc! {"
            from dataclasses import dataclass, field


            @dataclass
            class C:
                x: int
                y: int = field(default=2, init=False, kw_only=True)
                z: int = 3


            def f(xs: list[int]) -> None:
                print(C(*xs))


            def g(c: type[C]) -> None:
                print(c(7), c(7, z=8))


            f([4, 5])
            g(C)
        "},
    );
}

/// The `__init__` calls `__post_init__` at the end, through the class of
/// the object, and an exception there has the frame of the `__init__`.
#[test]
fn the_init_of_a_dataclass_calls_post_init() {
    same_as_cpython(
        "the_init_of_a_dataclass_calls_post_init",
        indoc! {"
            from dataclasses import dataclass, field

            @dataclass
            class P:
                x: int
                y: int = 0
                total: int = field(default=0, init=False)

                def __post_init__(self) -> None:
                    print('post P', self.x)
                    self.total = self.x + self.y

            @dataclass
            class Q(P):
                z: int = 1

            @dataclass
            class R(Q):
                def __post_init__(self) -> None:
                    print('post R')
                    super().__post_init__()
                    self.total *= 10

                def zera(self) -> None:
                    super().__init__(5)

            p = P(1, 2)
            print(p, p.total, Q(3), Q(3).total, R(1, 1).total)
            r = R(2)
            r.zera()
            print(r, r.total)

            @dataclass
            class E:
                x: int

                def __post_init__(self) -> None:
                    if self.x < 0:
                        raise ValueError('negativo')

            @dataclass
            class D:
                x: int

                def __post_init__(self, y: int = 7) -> None:
                    print('post D', self.x + y)

            print(E(1), D(1))
            print(E(-1))
        "},
    );
}

/// A field with `init=False` and without a default gets its value from
/// the `__post_init__` that the class finds.
#[test]
fn post_init_gives_a_value_to_a_field_without_a_default() {
    same_as_cpython(
        "post_init_gives_a_value_to_a_field_without_a_default",
        indoc! {"
            from dataclasses import dataclass, field

            @dataclass
            class Ret:
                larg: float
                alt: float
                area: float = field(init=False)
                nome: str = field(init=False, repr=False)

                def __post_init__(self) -> None:
                    if self.larg < 0:
                        self.area = 0.0
                    else:
                        self.area = self.larg * self.alt
                    self.nome = 'r'

            @dataclass(order=True)
            class Q(Ret):
                lado: float = 1.0

                def __post_init__(self) -> None:
                    self.area = self.lado ** 2
                    self.nome = 'q'
                    print(self)

            r = Ret(2.0, 3.0)
            print(r, r.area, r.nome, Ret(-1, 2) == Ret(-1, 2), Ret(1, 2) == Ret(2, 1))
            print(Q(0, 0, 3.0) < Q(0, 0, 2.0), Q(0, 0).nome)
        "},
    );
}

/// An `InitVar` is a parameter of the `__init__` and no field, and goes
/// to `__post_init__` in its place.
#[test]
fn an_init_var_goes_to_post_init() {
    same_as_cpython(
        "an_init_var_goes_to_post_init",
        indoc! {"
            from dataclasses import dataclass, field, InitVar
            import dataclasses

            def v(x: int) -> int:
                print('v', x)
                return x

            @dataclass
            class P:
                x: int
                k: InitVar[int]
                s: dataclasses.InitVar[str] = 'a'
                xs: list[int] = field(default_factory=list)
                total: int = field(init=False)

                def __post_init__(self, k: int, s: str) -> None:
                    print('post', k, s)
                    self.total = self.x * k
                    self.xs.append(len(s))

            @dataclass
            class Q(P):
                y: int = 0

                def __post_init__(self, k: int, s: str) -> None:
                    self.total = 0
                    super().__post_init__(k, s)
                    print('Q', self.y)

            @dataclass
            class S(P):
                m: int = 1

                def zera(self) -> None:
                    super().__init__(0, 1)

            @dataclass
            class R:
                k: InitVar[int]
                x: int = 0

            print(P(1, 3), P(s='bb', k=v(2), x=v(5)).total, Q(1, 2, 'c', [9], 3))
            print(Q(1, 1), R(5), R(5, 6), S(2, 3, m=v(7)))
            s = S(1, 1)
            s.zera()
            print(s)
        "},
    );
}

/// The `__init__` takes the fields and the `InitVar`s in the order of the
/// class, those of the base first, for a call through a class value, with
/// a `*args`, by name, by `super()` and by `replace`.
#[test]
fn an_init_var_keeps_its_place_among_the_fields() {
    succeeds_as_cpython(
        "an_init_var_keeps_its_place_among_the_fields",
        indoc! {"
            from dataclasses import InitVar, dataclass, field, replace


            @dataclass
            class P:
                x: int
                scale: InitVar[int]
                y: int

                def __post_init__(self, scale: int) -> None:
                    self.x *= scale


            def p(c: type[P]) -> P:
                return c(1, 10, 3)


            print(p(P), P(1, 10, 3), P(1, y=3, scale=4))
            xs = [1, 10, 3]
            print(P(*xs), P(1, *[10, 3]), P(**{'scale': 2, 'y': 3, 'x': 4}))
            for n in [0, 1, 2, 4]:
                try:
                    P(*[1, 2, 3, 4][:n])
                except TypeError as e:
                    print(e)


            @dataclass
            class F:
                x: int
                scale: InitVar[int]
                y: list[int] = field(default_factory=list)
                h: int = field(init=False, default=9)
                z: InitVar[int] = 5
                w: dict[str, int] = field(default_factory=dict)

                def __post_init__(self, scale: int, z: int) -> None:
                    self.x *= scale * z


            def f(c: type[F]) -> None:
                print(c(2, 10, [4]), c(2, 10), c(2, 10, w={'a': 1}))
                print(c(2, 10, [1], 1), c(2, z=2, scale=3))


            f(F)
            print(F(2, 10, [4]), F(2, 10), F(2, 10, [1], 1, {'b': 1}))
            print(replace(F(1, 1), scale=3, x=4), replace(F(1, 1, [3]), scale=1, z=0))


            @dataclass
            class A:
                s: InitVar[int]
                a: int

                def __post_init__(self, s: int) -> None:
                    self.a += s


            @dataclass
            class B(A):
                b: int
                t: InitVar[int]
                c: int = 0

                def __post_init__(self, s: int, t: int = 0) -> None:
                    super().__post_init__(s)
                    self.b += t

                def again(self) -> None:
                    super().__init__(7, 8)


            class C(B):
                pass


            def b(c: type[B]) -> B:
                return c(1, 2, 3, 4, 5)


            print(b(B), b(C), C(1, 2, 3, 4), B(1, 2, 3, 4, 5))
            xs = [1, 2, 3, 4]
            print(B(*xs), C(*xs))
            x = C(*xs)
            x.again()
            print(x)
        "},
    );
}

/// A string annotation that starts with `InitVar`, `KW_ONLY` or
/// `ClassVar` marks the field as the name without quotes does, as
/// `dataclasses.py` reads it.
#[test]
fn a_string_annotation_marks_a_field() {
    same_as_cpython(
        "a_string_annotation_marks_a_field",
        indoc! {"
            from dataclasses import dataclass, InitVar, KW_ONLY
            import dataclasses
            from typing import ClassVar

            @dataclass
            class A:
                x: int
                k: 'InitVar[int]' = 0
                j: 'dataclasses . InitVar[str]' = 'a'
                n: 'ClassVar[int]' = 3
                _: 'KW_ONLY'
                y: int = 1

                def __post_init__(self, k: int, j: str) -> None:
                    print('post', k, j)

            print(A(1, 2), A(1) == A(1, 5), A(1, y=4), A.n)
        "},
    );
}

/// `replace` makes a new object of the class of the object, whose
/// `__init__` takes the changes and the other fields of the object.
#[test]
fn replace_makes_a_new_object_of_the_class_of_the_object() {
    same_as_cpython(
        "replace_makes_a_new_object_of_the_class_of_the_object",
        indoc! {"
            from dataclasses import dataclass, field, replace, InitVar
            import dataclasses

            def v(x: int) -> int:
                print('v', x)
                return x

            @dataclass(frozen=True)
            class P:
                x: int
                y: int = 0
                k: InitVar[int] = 1
                n: int = field(default=0, init=False)
                xs: list[int] = field(default_factory=list)

                def __post_init__(self, k: int) -> None:
                    print('post', k, self.x)

            @dataclass(frozen=True)
            class Q(P):
                z: str = 'z'

            p = P(1, 2)
            print(replace(p, y=v(5), x=v(4)), replace(p) == p, replace(p) is p, replace(p).xs is p.xs)
            q: P = Q(1, z='w')
            print(replace(q, x=9), dataclasses.replace(q, k=3))
            r = replace(p, x=-1)
            print(r)
        "},
    );
}

/// An exception in the `__init__` that `replace` calls has the frames
/// of `dataclasses.py`.
#[test]
fn replace_runs_the_init_in_the_frames_of_dataclasses() {
    same_as_cpython(
        "replace_runs_the_init_in_the_frames_of_dataclasses",
        indoc! {"
            from dataclasses import dataclass, replace

            @dataclass
            class P:
                x: int
                y: int = 0

                def __post_init__(self) -> None:
                    if self.x < 0:
                        raise ValueError('neg')

            p = P(1)
            print(replace(p, x=-1))
        "},
    );
}

/// A class without the decorator takes the `__init__`, the `repr`, the
/// `==` and the order that the decorator of a dataclass base writes, and
/// a dataclass takes the methods of a base without fields.
#[test]
fn a_dataclass_and_a_class_without_the_decorator_extend_each_other() {
    same_as_cpython(
        "a_dataclass_and_a_class_without_the_decorator_extend_each_other",
        indoc! {"
            from dataclasses import dataclass, field

            @dataclass(order=True)
            class Animal:
                nome: str
                idade: int = 0
                sons: list[str] = field(default_factory=list)
                n: int = field(default=7, init=False)

                def __post_init__(self) -> None:
                    print('post', self.nome)

            class Cao(Animal):
                def fala(self) -> str:
                    return self.nome + ' au'

            class Aluno(Animal):
                def __init__(self, nome: str, ra: int) -> None:
                    super().__init__(nome, 20)
                    self.ra = ra

                def __str__(self) -> str:
                    return f'{self.nome}/{self.ra}'

            class Filhote(Cao):
                pass

            c = Cao('rex')
            print(c.fala(), c, c == Cao('rex'), c == Animal('rex'), c.n, c.sons is Cao('x').sons)
            a = Aluno('ana', 5)
            print(a, repr(a), a.ra, a.idade, a == Aluno('ana', 6), Cao('a') < Cao('b'), Filhote('f', 2))
            xs: list[Animal] = [Cao('b'), Animal('a'), Filhote('c')]
            print(xs, Filhote('a') <= Filhote('a'))

            class Base:
                def ola(self) -> str:
                    return 'ola ' + str(self)

                def __str__(self) -> str:
                    return 'B'

            @dataclass
            class D(Base):
                x: int

            @dataclass(frozen=True)
            class E(Base):
                y: int

            print(D(1).ola(), D(1), repr(D(2)), D(1) == D(1), E(3), {E(3): 1}[E(3)], isinstance(D(1), Base))
        "},
    );
}

/// A mutable default through `field()` raises the `ValueError` of the
/// decorator.
#[test]
fn a_mutable_default_of_field_raises_value_error() {
    same_as_cpython(
        "a_mutable_default_of_field_raises_value_error",
        indoc! {"
            from dataclasses import dataclass, field

            @dataclass
            class P:
                x: int = field(default=1)
                y: list[int] = field(default=[])

            print(P())
        "},
    );
}

#[test]
fn a_dataclass_outside_the_accepted_form_has_its_own_message() {
    for (source, what) in [
        (
            indoc! {"
                from dataclasses import dataclass

                @dataclass
                @dataclass
                class P:
                    x: int
            "},
            "a class with these decorators",
        ),
        (
            indoc! {"
                from dataclasses import dataclass

                @dataclass(repr=False)
                class P:
                    x: int
            "},
            "a dataclass with these arguments",
        ),
        (
            indoc! {"
                from dataclasses import dataclass

                def deco(c: type) -> type:
                    return c

                @deco
                class P:
                    x: int
            "},
            "this decorator of a class",
        ),
        (
            indoc! {"
                from dataclasses import dataclass

                class P:
                    def __init__(self) -> None:
                        self.y = 1

                @dataclass
                class Q(P):
                    x: int
            "},
            "a class without a decorator with fields as the base of a dataclass",
        ),
        (
            indoc! {"
                from dataclasses import dataclass

                @dataclass
                class P:
                    x: int
                    print(1)
            "},
            "this statement in a dataclass",
        ),
        (
            indoc! {"
                from dataclasses import dataclass

                @dataclass
                class P:
                    self: int
            "},
            "a field named self",
        ),
        (
            indoc! {"
                from dataclasses import dataclass, field

                @dataclass
                class P:
                    x: int = field(default=1, hash=True)
            "},
            "a field with these arguments",
        ),
        (
            indoc! {"
                from dataclasses import dataclass, field

                @dataclass
                class P:
                    x: int = field(init=False)
            "},
            "a field with init=False and without a default that __post_init__ may leave \
             without a value",
        ),
        (
            indoc! {"
                from dataclasses import dataclass, field

                @dataclass
                class P:
                    x: int = field(init=False)

                    def __post_init__(self) -> None:
                        print(self)
                        self.x = 1
            "},
            "a field with init=False and without a default that __post_init__ may leave \
             without a value",
        ),
        (
            indoc! {"
                from dataclasses import dataclass

                @dataclass
                class A:
                    x: int

                class B(A):
                    def __init__(self) -> None:
                        pass

                print(B())
            "},
            "a field of a dataclass that the __init__ of a subclass may leave without a value",
        ),
        (
            indoc! {"
                from dataclasses import dataclass, replace

                @dataclass
                class A:
                    x: int

                class B(A):
                    pass

                def f(a: A) -> A:
                    return replace(a, x=1)
            "},
            "a call of replace on an object that may be of a class without the decorator",
        ),
        (
            indoc! {"
                from dataclasses import dataclass, replace

                @dataclass
                class P:
                    x: int

                print(replace(P(1), z=2))
            "},
            "a call of replace with these arguments",
        ),
        (
            indoc! {"
                from dataclasses import dataclass, field, replace

                @dataclass
                class P:
                    x: int
                    n: int = field(default=0, init=False)

                print(replace(P(1), n=2))
            "},
            "a call of replace with these arguments",
        ),
        (
            indoc! {"
                from dataclasses import dataclass, replace, InitVar

                @dataclass
                class P:
                    x: int
                    k: InitVar[int]

                    def __post_init__(self, k: int) -> None:
                        pass

                print(replace(P(1, 2)))
            "},
            "a call of replace with these arguments",
        ),
        (
            indoc! {"
                from dataclasses import dataclass, InitVar

                @dataclass
                class P:
                    x: int

                    def __post_init__(self) -> None:
                        pass

                @dataclass
                class Q(P):
                    k: InitVar[int] = 0
            "},
            "a dataclass whose __post_init__ does not take its InitVars",
        ),
        (
            indoc! {"
                from dataclasses import dataclass, InitVar

                @dataclass
                class P:
                    x: int
                    k: InitVar[int] = 1

                @dataclass
                class Q(P):
                    k: int = 0
            "},
            "a field of the name of an InitVar of the base",
        ),
        (
            indoc! {"
                from dataclasses import dataclass, field

                @dataclass
                class P:
                    xs: list[int] = field(default_factory=lambda: [1])
            "},
            "a default_factory other than list, dict and set",
        ),
        (
            indoc! {"
                from dataclasses import dataclass, field

                @dataclass
                class P:
                    xs: object = field(default_factory=list)
            "},
            "a default_factory of this type: object",
        ),
        (
            indoc! {"
                from dataclasses import field

                class P:
                    x: int = field(default=1)
            "},
            "a call of this name of dataclasses",
        ),
        (
            indoc! {"
                from dataclasses import dataclass

                @dataclass
                class P:
                    x: None
            "},
            "a field of this type: None",
        ),
        (
            indoc! {"
                from dataclasses import dataclass

                @dataclass
                class P:
                    x: int

                def f(a: P, b: P, c: P) -> bool:
                    return a == b == c
            "},
            "a chain of comparisons of dataclasses",
        ),
        (
            indoc! {"
                from dataclasses import dataclass

                x = 1

                @dataclass
                class P:
                    x: int = 2
                    y: int = x
            "},
            "a read of a name of the class in its body",
        ),
        (
            indoc! {"
                from dataclasses import dataclass

                @dataclass
                class P:
                    x: int

                def f() -> P | None:
                    return None

                @dataclass
                class Q:
                    p: P | None = f()
            "},
            "a default that may be an object without a hash",
        ),
        (
            indoc! {"
                from dataclasses import dataclass

                class H:
                    pass

                class U(H):
                    def __eq__(self, other: object) -> bool:
                        return False

                def make() -> H:
                    return U()

                @dataclass
                class D:
                    h: H = make()
            "},
            "a default that may be an object without a hash",
        ),
        (
            indoc! {"
                from dataclasses import dataclass

                class V:
                    def __eq__(self, other: object) -> bool:
                        return False

                class W(V):
                    def __hash__(self) -> int:
                        return 1

                def make() -> V:
                    return W()

                @dataclass
                class D:
                    v: V = make()
            "},
            "a default that may be an object without a hash",
        ),
    ] {
        assert_eq!(unsupported(source), what, "{source}");
    }
}

#[test]
fn a_field_of_a_list_holds_a_list() {
    same_as_cpython(
        "a_field_of_a_list_holds_a_list",
        indoc! {"
            from dataclasses import dataclass

            @dataclass
            class Turma:
                nome: str
                notas: list[float]
                alunos: list[str] | None

            t = Turma('a', [7.5, 8.0], None)
            t.notas.append(9.0)
            t.notas[0] = 6.0
            print(t)
            print(t.notas, len(t.notas))
            t.alunos = ['Ana', 'Bia']
            print(repr(t))
            u = Turma('a', [6.0, 8.0, 9.0], ['Ana', 'Bia'])
            print(t == u, t != u)
            u.notas.pop()
            print(t == u)
            u.alunos = None
            print(t == u)
        "},
    );
}

#[test]
fn a_field_of_a_list_of_the_class_writes_and_compares_a_cycle() {
    same_as_cpython(
        "a_field_of_a_list_of_the_class_writes_and_compares_a_cycle",
        indoc! {"
            from dataclasses import dataclass

            @dataclass
            class No:
                valor: int
                filhos: list['No']

            a = No(1, [])
            a.filhos.append(No(2, []))
            a.filhos.append(a)
            print(a)
            b = No(1, [No(2, [])])
            b.filhos.append(b)
            print(a == a, a.filhos[0] == b.filhos[0])
            print(a == b)
        "},
    );
}

#[test]
fn a_default_of_a_list_raises_value_error() {
    same_as_cpython(
        "a_default_of_a_list_raises_value_error",
        indoc! {"
            from dataclasses import dataclass

            print(1)

            @dataclass
            class P:
                x: int = 0
                xs: list[int] = []
                ys: list[int] = [1]
        "},
    );
}

#[test]
fn a_default_without_a_hash_raises_value_error() {
    for (name, field) in [
        (
            "a_default_of_a_dict_raises_value_error",
            "d: dict[str, int] = {'a': 1}",
        ),
        ("a_default_of_a_set_raises_value_error", "s: set[int] = {1}"),
        (
            "a_default_of_an_object_with_eq_raises_value_error",
            "v: V = V(1)",
        ),
        (
            "a_default_of_a_subclass_with_eq_raises_value_error",
            "w: W = W(1)",
        ),
        (
            "a_default_of_dict_keys_raises_value_error",
            "k: KeysView[int] = {1: 2}.keys()",
        ),
        (
            "a_default_of_an_object_with_a_hash_is_a_value",
            "h: H = H()",
        ),
        (
            "a_default_of_a_call_of_a_class_with_a_subclass_is_a_value",
            "g: G = G()",
        ),
    ] {
        same_as_cpython(
            name,
            &formatdoc! {"
                from dataclasses import dataclass
                from typing import KeysView


                class V:
                    def __init__(self, n: int) -> None:
                        self.n = n

                    def __eq__(self, other: object) -> bool:
                        return isinstance(other, V) and other.n == self.n


                class W(V):
                    pass


                class H:
                    pass


                class G:
                    pass


                class G2(G):
                    def __eq__(self, other: object) -> bool:
                        return False


                @dataclass
                class D:
                    x: int = 0
                    {field}


                print(D().x)
            "},
        );
    }
}

#[test]
fn eq_of_a_union_with_a_dataclass_compares_the_fields() {
    same_as_cpython(
        "eq_of_a_union_with_a_dataclass_compares_the_fields",
        indoc! {"
            from dataclasses import dataclass


            @dataclass
            class P:
                x: int


            @dataclass
            class Q:
                x: int


            @dataclass
            class R:
                p: P | int
                ps: list['P | int']


            def eq(a: P | Q | int, b: P | Q | int) -> bool:
                return a == b


            print(eq(P(1), P(1)), eq(P(1), P(2)), eq(P(1), Q(1)), eq(P(1), 1), eq(1, 1))
            print(P(1) != P(1), Q(1) == Q(1))
            print(R(P(1), [P(2), 3]) == R(P(1), [P(2), 3]), R(P(1), []) == R(P(2), []))
            print(R(1, [P(2)]) == R(1, [P(3)]), R(1, [1]) == R(1, [1]))
            ps: list[P | int] = [P(1), 2, P(3), P(1)]
            qs: list[Q | int] = [Q(1), 2]
            print(P(1) in ps, P(2) in ps, 2 in ps, Q(1) in qs)
            print(ps.count(P(1)), ps.index(P(3)), qs.index(Q(1)))
            ps.remove(P(3))
            rs: list[P | int] = [P(1), 2, P(1)]
            print(ps, ps == rs, ps != rs)
            ls: list[list[P | int]] = [[P(1)], [2]]
            ms: list[list[P | int]] = [[P(1)], [2]]
            ns: list[list[P | int]] = [[P(2)], [2]]
            one: list[P | int] = [P(1)]
            print(ls == ms, ls == ns, one in ls)
            us: list[P | Q | int] = [P(1), Q(1), 1]
            vs: list[P | Q | int] = [P(1), Q(1), 1]
            print(us.count(Q(1)), us.index(1), us == vs)
        "},
    );
}

#[test]
fn a_dataclass_calls_its_methods() {
    same_as_cpython(
        "a_dataclass_calls_its_methods",
        indoc! {"
            from dataclasses import dataclass

            def f(x: int) -> int:
                print('default', x)
                return x

            @dataclass
            class Tempo:
                horas: int
                minutos: int = f(0)

                def total(self) -> int:
                    return self.horas * 60 + self.minutos

                def soma(self, outro: 'Tempo', extra: int = f(5)) -> 'Tempo':
                    t = self.total() + outro.total() + extra
                    return Tempo(t // 60, t % 60)

                def zera(self) -> None:
                    self.horas = 0
                    self.minutos = 0

            @dataclass(frozen=True)
            class Ponto:
                x: float
                y: float

                def norma2(self) -> float:
                    return self.x * self.x + self.y * self.y

            a = Tempo(1, 30)
            b = a.soma(Tempo(2), extra=10)
            print(a.total(), b, b.total())
            b.zera()
            print(b, Ponto(3.0, 4.0).norma2())
            print(a.soma(Tempo(0, 1 // f(0))))
        "},
    );
}

/// A special method of the body of a dataclass comes before the one
/// that the decorator of a base writes, and the decorator of a subclass
/// writes its own in its place.
#[test]
fn a_special_method_of_a_dataclass_comes_before_the_one_of_the_decorator() {
    same_as_cpython(
        "a_special_method_of_a_dataclass_comes_before_the_one_of_the_decorator",
        indoc! {"
            from dataclasses import dataclass

            @dataclass
            class A:
                n: int

                def __eq__(self, o: object) -> bool:
                    print('A.__eq__')
                    return isinstance(o, A) and o.n % 10 == self.n % 10

            @dataclass
            class B(A):
                m: int = 0

            @dataclass(eq=False)
            class C(A):
                pass

            @dataclass(frozen=True)
            class F:
                n: int

                def __eq__(self, o: object) -> bool:
                    return isinstance(o, F) and o.n % 2 == self.n % 2

            @dataclass(eq=False, frozen=True)
            class G:
                n: int

                def __eq__(self, o: object) -> bool:
                    return True

            @dataclass(order=True)
            class O:
                n: int

            @dataclass
            class O2(O):
                def __lt__(self, other: 'O') -> bool:
                    print('O2.__lt__')
                    return True

            print(A(1) == A(11), B(1, 2) == B(11, 2), B(1) == B(1), C(1) == C(11))
            a: A = B(1)
            print(a == B(1), a == A(1), A(1) == a)
            print({F(1): 'x'}.get(F(3)), F(1) == F(2), {F(2), F(4)} == {F(2)})
            print(O2(1) < O2(2), O2(1) <= O2(2), O(1) < O(2))
            print(G(1) == G(2))
        "},
    );
}

#[test]
fn a_special_method_outside_the_compiled_ones_is_unsupported_in_a_dataclass() {
    assert_eq!(
        unsupported(indoc! {"
            from dataclasses import dataclass

            @dataclass
            class Tempo:
                horas: int

                def __init__(self, horas: int) -> None:
                    self.horas = horas
        "}),
        "this special method in a dataclass"
    );
    assert_eq!(
        unsupported(indoc! {"
            from dataclasses import dataclass

            @dataclass(unsafe_hash=True)
            class Tempo:
                horas: int

                def __hash__(self) -> int:
                    return 1
        "}),
        "a __hash__ in a dataclass with unsafe_hash"
    );
}

/// A dataclass that extends a dataclass has the fields of the base first,
/// and a field that it declares again keeps its place with the new
/// default. Each class writes its own `__repr__`, and takes the `__str__`
/// and the methods of the base.
#[test]
fn a_dataclass_extends_a_dataclass() {
    same_as_cpython(
        "a_dataclass_extends_a_dataclass",
        indoc! {"
            from dataclasses import dataclass

            @dataclass
            class Ponto:
                x: int
                y: int = 0

                def soma(self) -> int:
                    return self.x + self.y

                def __repr__(self) -> str:
                    return 'P' + str(self.x)

            @dataclass
            class Ponto3(Ponto):
                z: int = 5
                y: int = 1

            @dataclass
            class Rotulado(Ponto3):
                nome: str = 'r'

                def __str__(self) -> str:
                    return self.nome + '!'

            def mostra(p: Ponto) -> None:
                print(p, repr(p), p.soma())

            p = Ponto3(1)
            print(p, Ponto3(1, 2, 3), Ponto3(x=4, z=6), p.soma())
            mostra(Ponto(7))
            mostra(p)
            mostra(Rotulado(2, nome='a'))
            pontos: list[Ponto] = [Ponto(1), Ponto3(1), Rotulado(1)]
            print(pontos)
        "},
    );
}

/// Two objects of dataclasses are equal when they are of the same class
/// and their fields are equal, through a value of any of their classes
/// and of a union.
#[test]
fn objects_of_two_dataclasses_are_not_equal() {
    same_as_cpython(
        "objects_of_two_dataclasses_are_not_equal",
        indoc! {"
            from dataclasses import dataclass

            @dataclass(frozen=True)
            class A:
                x: int

            @dataclass(frozen=True)
            class B(A):
                pass

            @dataclass(frozen=True)
            class C(A):
                y: int = 0

            def iguais(a: A, b: A) -> bool:
                return a == b

            def talvez(a: A | None, b: B) -> bool:
                return a == b

            def uniao(a: A | int, b: A | int) -> bool:
                return a == b

            a = A(1)
            b = B(1)
            c = C(1)
            print(iguais(a, A(1)), iguais(a, b), iguais(b, B(1)), iguais(b, a))
            print(iguais(c, C(1)), iguais(c, C(1, 2)), iguais(b, c), a != b)
            print(talvez(None, b), talvez(b, B(1)), talvez(a, b), b == B(1), b != a)
            print(uniao(a, 1), uniao(b, B(1)), uniao(c, a), uniao(1, 1))
            xs: list[A] = [a, b]
            ys: list[A] = [A(1), B(1)]
            zs: list[A] = [b, a]
            print(xs == ys, xs == zs)
        "},
    );
}

#[test]
fn an_assignment_to_a_str_field_changes_the_field() {
    same_as_cpython(
        "an_assignment_to_a_str_field_changes_the_field",
        indoc! {"
            from dataclasses import dataclass

            @dataclass
            class P:
                name: str

            p = P('a')
            p.name = 'b'
            print(p)
        "},
    );
}

/// `super().__init__` in a method of a dataclass assigns the fields of the
/// base, with their defaults, and evaluates the arguments in order.
#[test]
fn super_init_assigns_the_fields_of_a_dataclass_base() {
    same_as_cpython(
        "super_init_assigns_the_fields_of_a_dataclass_base",
        indoc! {"
            from dataclasses import dataclass

            def show(n: int) -> int:
                print('arg', n)
                return n

            @dataclass
            class A:
                x: int
                z: str = 'z'

            @dataclass
            class B(A):
                y: int = 0

                def reset(self) -> None:
                    super().__init__(show(0))

                def keyword(self) -> None:
                    super().__init__(z=str(show(1)), x=show(2))

            b = B(1, 'a', 2)
            b.reset()
            print(b)
            b.keyword()
            print(b)
        "},
    );
}

#[test]
fn super_init_of_a_frozen_dataclass_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            from dataclasses import dataclass

            @dataclass(frozen=True)
            class A:
                x: int

            @dataclass(frozen=True)
            class B(A):
                def reset(self) -> None:
                    super().__init__(0)
        "}),
        "super().__init__ of a frozen dataclass"
    );
}

/// A `ClassVar` in a dataclass is an attribute of the class and not a
/// field, so `__init__`, `repr` and `==` leave it out.
#[test]
fn a_class_var_of_a_dataclass_is_not_a_field() {
    same_as_cpython(
        "a_class_var_of_a_dataclass_is_not_a_field",
        indoc! {"
            from dataclasses import dataclass
            from typing import ClassVar

            @dataclass
            class P:
                contador: ClassVar[int] = 0
                x: int
                limite: ClassVar[int]
                y: int = 2

                def conta(self) -> int:
                    P.contador += self.x
                    return self.contador

            @dataclass
            class Q(P):
                nome: ClassVar[str] = 'q'
                z: int = 3

            a = P(1)
            b = Q(5, 6, 7)
            print(a, b, a == P(1, 2), b.conta(), a.conta())
            print(P.contador, Q.contador, Q.nome, b.nome)
            Q.contador = 100
            print(P.contador, Q.contador, a.contador, b.contador)
            print(b.conta(), P.contador, Q.contador)
            P.limite = 4
            print(P.limite, b.limite)
        "},
    );
}

/// The decorator writes `__hash__` in the place of the one of a base, so
/// the compiler refuses a call of it rather than call the one of the base.
#[test]
fn the_decorator_hides_the_hash_of_a_base() {
    let source = indoc! {"
        from dataclasses import dataclass

        class B:
            def __hash__(self) -> int:
                return 5

        @dataclass(frozen=True)
        class A(B):
            x: int

        print(A(1).__hash__() == 5)
    "};
    assert_eq!(
        unsupported_at(source),
        ("a call of this method".to_owned(), "A(1).__hash__()")
    );
}

/// The order of a `set` follows the low bits of the `hash` of each item.
#[test]
fn a_frozen_dataclass_has_the_hash_of_cpython() {
    same_as_cpython(
        "a_frozen_dataclass_has_the_hash_of_cpython",
        indoc! {"
            from dataclasses import dataclass

            @dataclass(frozen=True)
            class P:
                x: int
                y: str
                z: tuple[int, ...]

            @dataclass(frozen=True)
            class Q:
                pass

            print({P(i, str(-i), tuple(range(i))) for i in range(-3, 12)})
            print({Q(), Q()})
        "},
    );
}

/// The `Limit` shows each bit of the `hash`.
#[test]
fn the_hash_of_a_frozen_dataclass_has_the_bits_of_cpython() {
    stops_at_the_int_limit(
        "the_hash_of_a_frozen_dataclass_has_the_bits_of_cpython",
        indoc! {"
            from dataclasses import dataclass

            @dataclass(frozen=True)
            class Q:
                x: int
                y: int

            print(hash(Q(1, -2)))
        "},
        "",
        8,
        "    print(hash(Q(1, -2)))\n          ~~~~^^^^^^^^^^\n",
        "-6779188579744246035",
    );
}

/// `None` is a change of a field and of an `InitVar`.
#[test]
fn replace_takes_none() {
    same_as_cpython(
        "replace_takes_none",
        indoc! {"
            from dataclasses import InitVar, dataclass, replace


            @dataclass
            class No:
                v: int
                prox: 'No | None' = None
                nome: str | None = 'n'
                x: int | None = 1
                i: InitVar[int | None] = 2

                def __post_init__(self, i: int | None) -> None:
                    print('post', i)


            n = No(1, No(2))
            print(replace(n, prox=None), replace(n, i=None), replace(n, nome=None, prox=No(3), x=None))
        "},
    );
}

/// CPython takes the last annotation of a name with the value of the last
/// assignment.
#[test]
fn a_field_annotated_twice_is_unsupported() {
    for (first, second) in [
        ("x: int = 1", "x: int = field(default=2, repr=False)"),
        ("x: ClassVar[int] = 1", "x: int = 2"),
        ("x: int = 1", "x: ClassVar[int] = 2"),
        ("x: InitVar[int] = 1", "x: int = 2"),
    ] {
        assert_eq!(
            unsupported(&formatdoc! {"
                from dataclasses import InitVar, dataclass, field
                from typing import ClassVar


                @dataclass
                class A:
                    {first}
                    y: int = 5
                    {second}


                print(A(), field, InitVar, ClassVar)
            "}),
            "a dataclass field annotated twice",
            "{first}, {second}"
        );
    }
}
