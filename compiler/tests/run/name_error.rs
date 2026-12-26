//! The `NameError` with the suggestion of CPython.

use indoc::{formatdoc, indoc};

use super::{compile, path, same_as_cpython, unsupported};

#[test]
fn the_name_error_of_a_name_of_a_module_asks_about_an_import() {
    same_as_cpython(
        "the_name_error_of_a_name_of_a_module_asks_about_an_import",
        indoc! {"
            def h() -> str:
                return string

            print(h())
            string = 'a'
        "},
    );
    same_as_cpython(
        "the_name_error_of_a_call_of_a_name_of_a_module_asks_about_an_import",
        indoc! {"
            print(random())  # ty: ignore[unresolved-reference]

            def random() -> int:
                return 4
        "},
    );
}

#[test]
fn the_name_error_suggests_a_local_with_a_value() {
    same_as_cpython(
        "the_name_error_suggests_a_local_with_a_value",
        indoc! {"
            def f() -> int:
                totals = 1
                return total

            print(f())
            total = 2
        "},
    );
}

#[test]
fn the_name_error_suggests_no_local_without_a_value() {
    for (name, c) in [
        ("the_name_error_suggests_no_local_without_a_value", "False"),
        ("the_name_error_suggests_a_local_after_its_value", "True"),
    ] {
        same_as_cpython(
            name,
            &formatdoc! {"
                def f(c: bool) -> int:
                    if c:
                        totals = 1
                    return total

                print(f({c}))
                total = 2
                "},
        );
    }
}

/// CPython lists the locals in the order of its code, where the value of
/// an assignment comes before its target.
#[test]
fn the_name_error_suggests_the_first_local_in_the_order_of_the_code() {
    same_as_cpython(
        "the_name_error_suggests_the_first_local_in_the_order_of_the_code",
        indoc! {"
            def f() -> int:
                n = 0
                while n < 2:
                    if n == 1:
                        abe = abd  # ty: ignore[possibly-unresolved-reference]
                    abd = 1
                    n += 1
                return abc

            print(f())
            abc = 3
        "},
    );
}

/// CPython lists a local in a cell after the other locals, in the order
/// of the names. A parameter in a cell keeps its place.
#[test]
fn the_name_error_suggests_a_local_in_a_cell_after_the_other_locals() {
    for (name, params, args, body, inner) in [
        (
            "the_name_error_suggests_a_local_in_a_cell_after_the_other_locals",
            "",
            "",
            "abd = 1\n    abe = 2",
            "def g() -> int:\n        return abd",
        ),
        (
            "the_name_error_suggests_a_parameter_in_a_cell_in_its_place",
            "abd: int",
            "1",
            "abe = 2",
            "def g() -> int:\n        return abd",
        ),
        (
            "the_name_error_suggests_a_local_that_a_lambda_captures_after_the_others",
            "",
            "",
            "abd = 1\n    abe = 2",
            "g: Callable[[], int] = lambda: abd",
        ),
    ] {
        same_as_cpython(
            name,
            &formatdoc! {"
                from typing import Callable


                def f({params}) -> int:
                    {body}

                    {inner}

                    return abc + g() + abe


                print(f({args}))
                abc = 0
            "},
        );
    }
}

/// A generator expression and a `lambda` run in frames of their own, so
/// their names do not count in the order of the locals.
#[test]
fn the_name_error_leaves_the_names_of_a_genexpr_and_a_lambda_out_of_the_order() {
    for (name, head, line) in [
        (
            "the_name_error_leaves_the_names_of_a_genexpr_out_of_the_order",
            "",
            "s = sum(abd * 2 for abd in xs)",
        ),
        (
            "the_name_error_leaves_the_names_of_a_lambda_out_of_the_order",
            "from typing import Callable\n\n\n",
            "inc: Callable[[int], int] = lambda abd: abd + xs[0]\n    s = inc(1)",
        ),
    ] {
        same_as_cpython(
            name,
            &formatdoc! {"
                {head}def f(xs: list[int]) -> int:
                    {line}
                    abe = 1
                    abd = 2
                    return abc + s + abe + abd


                print(f([1, 2]))
                abc = 0
            "},
        );
    }
}

/// CPython lists the globals in the order of their first binding, and
/// skips a global without a value.
#[test]
fn the_name_error_suggests_the_global_with_the_first_binding() {
    for (name, call) in [
        (
            "the_name_error_suggests_the_global_with_the_first_binding",
            "g(True)\n",
        ),
        (
            "the_name_error_suggests_the_other_global_with_the_first_binding",
            "g(False)\n",
        ),
        ("the_name_error_suggests_no_global_without_a_value", ""),
    ] {
        same_as_cpython(
            name,
            &formatdoc! {"
                def g(c: bool) -> None:
                    global kzy, kzw
                    if c:
                        kzy = 1
                        kzw = 2
                    else:
                        kzw = 2
                        kzy = 1
                    kzy = 3

                def f() -> int:
                    return kzx

                kzy: int
                kzw: int
                {call}print(f())
                kzx = 3
                "},
        );
    }
}

#[test]
fn the_name_error_suggests_a_function_after_its_def() {
    same_as_cpython(
        "the_name_error_suggests_a_function_after_its_def",
        indoc! {"
            def area() -> int:
                return 1

            print(areas)  # ty: ignore[unresolved-reference]
            areas = 2
        "},
    );
}

/// The globals of a module come before the globals of the program.
#[test]
fn the_name_error_suggests_a_global_of_the_module_first() {
    same_as_cpython(
        "the_name_error_suggests_a_global_of_the_module_first",
        indoc! {"
            __nams__ = 1
            print(__nam__)  # ty: ignore[unresolved-reference]
            __nam__ = 2
        "},
    );
}

#[test]
fn the_name_error_suggests_a_builtin() {
    same_as_cpython(
        "the_name_error_suggests_a_builtin",
        indoc! {"
            def f() -> int:
                return lenn

            print(f())
            lenn = 2
        "},
    );
}

/// CPython suggests an attribute of a `self` with a value.
#[test]
fn the_name_error_suggests_an_attribute_of_self() {
    same_as_cpython(
        "the_name_error_suggests_an_attribute_of_self",
        indoc! {"
            def f(self: str) -> int:
                return upper

            print(f('a'))
            upper = 2
        "},
    );
    same_as_cpython(
        "the_name_error_suggests_an_attribute_of_self_in_the_module",
        indoc! {"
            self = 'a'
            print(upper)  # ty: ignore[unresolved-reference]
            upper = 2
        "},
    );
}

/// CPython suggests an attribute of the class of `self`, or of a base.
#[test]
fn the_name_error_suggests_an_attribute_of_the_class_of_self() {
    same_as_cpython(
        "the_name_error_suggests_an_attribute_of_the_class_of_self",
        indoc! {"
            class Base:
                limite: int = 3

            class Filho(Base):
                def f(self) -> int:
                    return limite

            print(Filho().f())
            limite = 0
        "},
    );
}

/// The frame of a function lists a variable that the function captures,
/// so CPython suggests an attribute of a captured `self` too, once the
/// field has a value. A function that does not read `self` has no `self`.
#[test]
fn the_name_error_suggests_an_attribute_of_a_named_tuple() {
    for (name, read) in [
        ("the_name_error_suggests_index_of_a_named_tuple", "index"),
        ("the_name_error_suggests_count_of_a_named_tuple", "count"),
        ("the_name_error_suggests_asdict_of_a_named_tuple", "_asdict"),
    ] {
        same_as_cpython(
            name,
            &formatdoc! {"
                from typing import NamedTuple


                class P(NamedTuple):
                    x: int

                    def where(self) -> int:
                        return {read}


                print(P(1).where())
                {read} = 3
            "},
        );
    }
}

#[test]
fn the_name_error_suggests_another_member_of_an_enum() {
    same_as_cpython(
        "the_name_error_suggests_another_member_of_an_enum",
        indoc! {"
            from enum import Enum


            class Color(Enum):
                RED = 1
                GREEN = 2

                def other(self) -> int:
                    return GREEN


            print(Color.RED.other())
            GREEN = 5
        "},
    );
}

#[test]
fn the_name_error_suggests_an_attribute_of_the_value_of_a_member() {
    for (base, value, name) in [
        ("IntEnum", "1", "real"),
        ("IntFlag", "1", "numerator"),
        ("Flag", "1", "numerator"),
        ("StrEnum", "'a'", "upper"),
        ("StrEnum", "'a'", "own"),
        ("Enum", "'a'", "upper"),
    ] {
        same_as_cpython(
            &format!("the_name_error_suggests_{name}_of_{base}"),
            &formatdoc! {"
                from enum import {base}


                class E({base}):
                    A = {value}

                    def f(self) -> int:
                        return {name}


                print(E.A.f())
                {name} = 1
            "},
        );
    }
}

#[test]
fn the_name_error_suggests_an_attribute_of_an_exception() {
    for (base, name) in [
        ("Exception", "with_traceback"),
        ("KeyError", "add_note"),
        ("ValueError", "__cause__"),
        ("AttributeError", "obj"),
        ("ModuleNotFoundError", "path"),
        ("UnboundLocalError", "name"),
        ("FileNotFoundError", "errno"),
        ("OSError", "characters_written"),
        ("StopIteration", "value"),
        ("Exception", "value"),
        ("SystemExit", "code"),
    ] {
        same_as_cpython(
            &format!("the_name_error_suggests_{name}_of_{base}"),
            &formatdoc! {"
                class E({base}):
                    def f(self) -> int:
                        return {name}


                print(E('a').f())
                {name} = 1
            "},
        );
    }
}

#[test]
fn the_name_error_suggests_an_attribute_of_a_captured_self() {
    for (captura, cedo) in [
        ("alvo = self", "True"),
        ("alvo = self", "False"),
        ("alvo = 0", "False"),
    ] {
        same_as_cpython(
            "the_name_error_suggests_an_attribute_of_a_captured_self",
            &formatdoc! {"
                class Conta:
                    def __init__(self, inicial: int, cedo: bool) -> None:
                        def g() -> int:
                            {captura}
                            return saldo

                        if cedo:
                            print(g())
                        self.saldo = inicial
                        print(g())

                Conta(1, {cedo})
                saldo = 0
            "},
        );
    }
    same_as_cpython(
        "the_name_error_suggests_an_attribute_of_a_captured_self_in_a_method",
        indoc! {"
            class Conta:
                def __init__(self, inicial: int) -> None:
                    self.saldo = inicial

                def f(self) -> None:
                    print((lambda: (self, saldo))())

            Conta(1).f()
            saldo = 0
        "},
    );
}

/// The suggestion of `self.limite` holds once the assignment through the
/// class gives the class the attribute.
#[test]
fn the_name_error_suggests_an_attribute_that_the_class_gets_later() {
    for cedo in ["True", "False"] {
        same_as_cpython(
            "the_name_error_suggests_an_attribute_that_the_class_gets_later",
            &formatdoc! {"
                from typing import ClassVar

                class Conta:
                    limite: ClassVar[int]

                    def f(self) -> int:
                        return limite

                if not {cedo}:
                    Conta.limite = 1
                print(Conta().f())
                limite = 0
            "},
        );
    }
}

/// The object may be of a subclass with the field, and the field gets its
/// value after the call of the function in the last `__init__`.
#[test]
fn the_name_error_suggests_an_attribute_of_a_parameter_self() {
    for (name, call) in [
        (
            "the_name_error_suggests_a_field_of_a_parameter_self",
            "A.f(B())",
        ),
        (
            "the_name_error_suggests_no_field_of_a_parameter_self",
            "A.f(A())",
        ),
        ("the_name_error_suggests_no_field_without_a_value", "C()"),
        (
            "the_name_error_suggests_a_field_of_a_function",
            "f(1, self=B())",
        ),
        ("the_name_error_suggests_no_field_after_a_del", "g(B())"),
        (
            "the_name_error_suggests_a_field_of_a_lambda",
            "h(lambda self: total)",
        ),
        (
            "the_name_error_suggests_a_field_of_a_generator",
            "print(list(i(B())))",
        ),
        (
            "the_name_error_suggests_a_field_of_an_inner_function",
            "j(B())",
        ),
    ] {
        same_as_cpython(
            name,
            &formatdoc! {"
                from typing import Callable, Iterator


                class A:
                    @staticmethod
                    def f(self: 'A') -> int:
                        return total


                class B(A):
                    def __init__(self) -> None:
                        self.total = 1


                class C(A):
                    def __init__(self) -> None:
                        self.x = A.f(self)
                        self.total = 1


                def f(x: int, *, self: B) -> int:
                    return total


                def g(self: B) -> int:
                    del self
                    return total


                def h(f: Callable[[B], int]) -> int:
                    return f(B())


                def i(self: B) -> Iterator[int]:
                    yield self.total
                    yield total


                def j(self: B) -> int:
                    def inner() -> int:
                        return self.total + total
                    return inner()


                {call}
                total = 2
            "},
        );
    }
}

#[test]
fn a_parameter_self_of_another_class_is_unsupported() {
    for ty in [
        "P",
        "Color",
        "A | None",
        "ValueError",
        "list[int]",
        "tuple[int, int]",
    ] {
        assert_eq!(
            unsupported(&formatdoc! {"
                from enum import Enum
                from typing import NamedTuple


                class A:
                    pass


                class P(NamedTuple):
                    x: int


                class Color(Enum):
                    RED = 1


                def f(self: {ty}) -> None:
                    pass
            "}),
            "a variable self of a class"
        );
    }
}

/// A number of the program is a uniform value, whose attributes depend on
/// its class, so the compiler has no suggestion of an attribute of a
/// `self` that holds one.
#[test]
fn a_variable_self_of_a_number_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            self = 1
            print(self)
        "}),
        "a variable self of a union or of a number"
    );
}

#[test]
fn the_name_error_suggests_a_name_and_asks_about_an_import() {
    same_as_cpython(
        "the_name_error_suggests_a_name_and_asks_about_an_import",
        indoc! {"
            def f() -> int:
                strings = 1
                return string

            print(f())
            string = 2
        "},
    );
}

/// A program of `bound` globals with a value and `free` without, which
/// reads a name without a value in the module or in a function of `locals`
/// locals. CPython makes no suggestion with 750 candidates or more.
fn many_names(bound: usize, free: usize, locals: usize, in_function: bool) -> String {
    let mut source = String::from("abd = 0\n");
    for i in 1..bound {
        source.push_str(&format!("v{i} = {i}\n"));
    }
    if in_function {
        source.push_str("def f() -> int:\n");
        for i in 0..locals {
            source.push_str(&format!("    l{i} = {i}\n"));
        }
        source.push_str("    return abc\n\nprint(f())\n");
    } else {
        source.push_str("print(abc)  # ty: ignore[unresolved-reference]\n");
    }
    source.push_str("abc = 1\n");
    for i in 0..free {
        source.push_str(&format!("w{i} = {i}\n"));
    }
    source
}

#[test]
fn the_name_error_of_the_module_counts_its_globals_twice() {
    for bound in [286, 287] {
        same_as_cpython(
            &format!("the_name_error_of_the_module_with_{bound}_globals"),
            &many_names(bound, 10, 0, false),
        );
    }
}

#[test]
fn the_name_error_of_a_function_counts_its_locals_with_a_value() {
    // With f, the module has 9 globals of its own, `bound` + 1 of the
    // program, and 159 builtins.
    for (bound, locals) in [(500, 80), (500, 81)] {
        same_as_cpython(
            &format!("the_name_error_of_a_function_with_{bound}_globals_and_{locals}_locals"),
            &many_names(bound, 0, locals, true),
        );
    }
}

/// The local of the suggestion may be one that a `print` used before.
#[test]
fn the_name_error_without_a_suggestion_follows_a_print() {
    same_as_cpython(
        "the_name_error_without_a_suggestion_follows_a_print",
        indoc! {"
            def f(c: bool) -> int:
                print('olá')
                if c:
                    totals = 1
                return total

            print(f(False))
            total = 2
        "},
    );
}

/// A declaration without a value gives CPython no code, so it does not set
/// the place of the local.
#[test]
fn the_name_error_suggests_the_first_local_after_a_bare_declaration() {
    same_as_cpython(
        "the_name_error_suggests_the_first_local_after_a_bare_declaration",
        indoc! {"
            def f() -> int:
                ab: int
                ac = 1
                ab = 2
                return aa + ab + ac


            print(f())
            aa = 0
        "},
    );
}

/// CPython measures the distance between two names over their UTF-8
/// bytes, so `acao` is too far from `ação`, and `açao` is not.
#[test]
fn the_name_error_measures_a_name_outside_ascii_by_its_bytes() {
    for (name, typo) in [
        ("the_name_error_suggests_no_local_too_far_in_bytes", "acao"),
        ("the_name_error_suggests_a_local_outside_ascii", "açao"),
    ] {
        same_as_cpython(
            name,
            &formatdoc! {"
                def f() -> int:
                    ação = 1
                    return {typo}


                print(f())
                {typo} = 2
            "},
        );
    }
}

/// CPython looks at the locals before the builtins, and keeps the first
/// name at the smallest distance.
#[test]
fn the_name_error_suggests_a_local_over_a_builtin_at_the_same_distance() {
    same_as_cpython(
        "the_name_error_suggests_a_local_over_a_builtin_at_the_same_distance",
        indoc! {"
            def f() -> int:
                lex = 1
                return lem


            print(f())
            lem = 2
        "},
    );
}

/// A `bool` has the attributes of an `int`.
#[test]
fn the_name_error_suggests_an_attribute_of_a_bool_self() {
    same_as_cpython(
        "the_name_error_suggests_an_attribute_of_a_bool_self",
        indoc! {"
            def f(self: bool) -> int:
                return real


            print(f(True))
            real = 2
        "},
    );
}

/// The suggestion goes to the traceback alone. The text of the exception
/// and its `repr` leave it out, as does a `NameError` whose `__init__`
/// skips the one of `NameError`.
#[test]
fn the_suggestion_is_not_in_the_text_of_the_exception() {
    same_as_cpython(
        "the_suggestion_is_not_in_the_text_of_the_exception",
        indoc! {"
            total = 1
            tota = 2
            random = 3


            def g() -> None:
                global tota, random
                del tota
                del random


            class E(NameError):
                def __init__(self) -> None:
                    self.args = ('e',)


            g()
            try:
                print(tota)
            except NameError as e:
                print(str(e), repr(e))
            try:
                print(random)
            except NameError as e:
                print(str(e), repr(e))
            try:
                raise E()
            except NameError as e:
                print(str(e), repr(e))
            if total == 1:
                print(tota)
            raise E()
        "},
    );
    same_as_cpython(
        "the_name_error_of_a_subclass_has_no_suggestion",
        indoc! {"
            class E(NameError):
                def __init__(self) -> None:
                    self.args = ('e',)


            raise E()
        "},
    );
}

/// CPython looks for the suggestion when it writes the traceback.
#[test]
fn the_suggestion_comes_from_the_names_at_the_traceback() {
    for (i, source) in [
        // A global gets a value after the read.
        indoc! {"
            def f() -> None:
                print(contador)

            try:
                f()
            finally:
                contado = 2
            contador = 3
        "},
        // A global that comes first wins, among those at the end.
        indoc! {"
            def f() -> None:
                print(contador)

            try:
                f()
            finally:
                contados = 2
                contadox = 3
                contado = 4
            contador = 3
        "},
        // A global loses its value.
        indoc! {"
            contado = 1

            def f() -> None:
                print(contador)

            try:
                f()
            finally:
                del contado
            contador = 3
        "},
        // A local loses its value, and another gets one.
        indoc! {"
            def f() -> None:
                contado = 1
                try:
                    print(contador, contado)
                finally:
                    del contado

            f()
            contador = 3
        "},
        indoc! {"
            def f() -> None:
                try:
                    print(contador)
                finally:
                    contado = 1
                    print(contado)

            f()
            contador = 3
        "},
        // The local has no value, or gets one before the read.
        indoc! {"
            def f(n: int) -> None:
                if n > 1:
                    contado = 1
                    print(contado)
                print(contador)

            f(1)
            contador = 3
        "},
        indoc! {"
            def f(n: int) -> None:
                if n > 1:
                    contado = 1
                    print(contado)
                print(contador)

            f(2)
            contador = 3
        "},
        // The name of a handler loses its value when the handler ends.
        indoc! {"
            def f() -> None:
                try:
                    print(int('x'))
                except ValueError as contado:
                    print(contador, contado)

            f()
            contador = 3
        "},
        // The function goes on after it catches the exception.
        indoc! {"
            def f() -> None:
                saved: Exception | None = None
                for i in range(2):
                    try:
                        if i == 0:
                            print(contador)
                    except Exception as e:
                        saved = e
                contado = 1
                print(contado)
                if saved is not None:
                    raise saved

            f()
            contador = 3
        "},
        // A `with` runs code of other frames, and may keep the exception.
        indoc! {"
            class Keep:
                def __init__(self) -> None:
                    self.kept: list[BaseException] = []

                def __enter__(self) -> None:
                    pass

                def __exit__(self, t: object, e: BaseException | None, tb: object) -> bool:
                    if e is not None:
                        self.kept.append(e)
                    return True

            def f() -> None:
                keep = Keep()
                with keep:
                    print(contador)
                contado = 1
                print(contado)
                raise keep.kept[0]

            f()
            contador = 3
        "},
        // The other handlers catch no `NameError`.
        indoc! {"
            def f() -> None:
                try:
                    contado = contador
                    print(contado)
                except (ValueError, KeyError):
                    contado = 2

            f()
            contador = 3
        "},
        // A function inside reads the cell of a variable.
        indoc! {"
            def f() -> None:
                def g() -> None:
                    print(contador)
                    print(contado)

                try:
                    g()
                finally:
                    contado = 1

            f()
            contador = 3
        "},
        // The locals of each type that move to a cell keep their values.
        indoc! {"
            nums = [1, 2, 3]
            pares = [(1, 2.5), (3, 4.5)]
            valores = [0.5, 1.5]

            def f(n: int) -> None:
                total = 0.0
                try:
                    for num in range(n):
                        total += num + nums[num]
                    for par in pares:
                        a, b = par
                        total += a * b
                    for valor in valores:
                        total += valor
                    print(total, totais)
                finally:
                    print(total)

            f(3)
            totais = 1
        "},
        // A field of `self` gets a value after the read.
        indoc! {"
            class A:
                def __init__(self, n: int) -> None:
                    if n > 0:
                        self.contador = n

                def f(self) -> None:
                    try:
                        print(contador)
                    finally:
                        self.contador = 2

            A(0).f()
            contador = 3
        "},
        indoc! {"
            class A:
                def __init__(self, n: int) -> None:
                    if n > 0:
                        self.contador = n

                def f(self) -> None:
                    print(contador)

            a = A(0)
            a.f()
            contador = 3
        "},
        // The exception that another one has as its context.
        indoc! {"
            def f() -> None:
                print(contador)

            try:
                f()
            except NameError:
                contado = 2
                raise ValueError('x')
            contador = 3
        "},
    ]
    .into_iter()
    .enumerate()
    {
        same_as_cpython(&format!("late_suggestion_{i}"), source);
    }
}

/// The deleted global leaves the order of the globals that got a value.
#[test]
fn the_name_error_suggests_no_name_that_a_del_took() {
    same_as_cpython(
        "the_name_error_suggests_no_name_that_a_del_took",
        indoc! {"
            xyaz = 1
            xyab = 2
            xyac = 2


            def drop() -> None:
                global xyaz
                del xyaz


            def f() -> int:
                return xyad


            drop()
            print(f())
            xyad = 1
        "},
    );
}

#[test]
fn an_alias_of_a_builtin_without_a_value_raises_name_error() {
    same_as_cpython(
        "an_alias_of_a_builtin_without_a_value_raises_name_error",
        indoc! {"
            def f(k: int) -> None:
                if k == 0:
                    print(V('a'))
                elif k == 1:
                    raise V
                elif k == 2:
                    raise V('x')
                elif k == 3:
                    raise V('x', 2)
                elif k == 4:
                    raise KeyError from V
                elif k == 5:
                    print(isinstance(KeyError(), V))
                elif k == 6:
                    print(L([1]))
                elif k == 7:
                    print(I('2'))
                elif k == 8:
                    raise V('x') from KeyError
                elif k == 9:
                    print(F.fromhex('0x1p3'))
                elif k == 10:
                    for i in R(3):
                        print(i)
                elif k == 11:
                    print([i for i in R(3)], sum(R(2)))
                elif k == 12:
                    print(list(map(I, ['1', '2'])))
                elif k == 13:
                    print(list(map(T.upper, ['a', 'b'])))
                elif k == 14:
                    print(T.upper('a'), I is int)
                elif k == 15:
                    print(D.fromkeys([1, 2], 3))
                elif k == 16:
                    print(I.__name__)
                elif k == 17:
                    print(sorted([3, 1], key=T))
                elif k == 18:
                    print(isinstance(k, (int, V)), isinstance('a', I))
                elif k == 20:
                    print(N([1]))
                elif k == 19:
                    print(B([1]))


            def todos() -> None:
                for k in range(21):
                    try:
                        f(k)
                    except (NameError, ValueError, KeyError) as e:
                        print(k, type(e), repr(e))


            todos()
            V = ValueError
            L = list
            I = int
            F = float
            R = range
            T = str
            D = dict
            B = bool
            N = list[int]
            todos()
            f(1)
        "},
    );
}

#[test]
fn an_except_of_an_alias_without_a_value_raises_name_error() {
    same_as_cpython(
        "an_except_of_an_alias_without_a_value_raises_name_error",
        indoc! {"
            def g(k: int) -> None:
                try:
                    raise ValueError(k)
                except (KeyError, V) as e:
                    print('caught', e)


            def h(k: int) -> None:
                try:
                    raise ValueError(k)
                except V:
                    print('caught')


            try:
                g(1)
            except NameError as e:
                print(e)
            try:
                h(1)
            except NameError as e:
                print(e)
            V = ValueError
            g(2)
            h(2)
        "},
    );
}

#[test]
fn the_suggestion_in_a_function_with_args_skips_a_local_without_a_value() {
    same_as_cpython(
        "the_suggestion_in_a_function_with_args_skips_a_local_without_a_value",
        indoc! {"
            def f(*args: int) -> None:
                for a in args:
                    print(a)
                if len(args) > 5:
                    valuf = 1
                    print(valuf)
                print(value)


            f(1, 2, 3)
            value = 1
        "},
    );
}

#[test]
fn the_name_error_suggests_an_init_var_with_a_default() {
    for (case, default) in [(1, " = 3"), (2, "")] {
        same_as_cpython(
            &format!("the_name_error_suggests_an_init_var_with_a_default_{case}"),
            &formatdoc! {"
                from dataclasses import InitVar, dataclass

                @dataclass
                class P:
                    total: InitVar[int]{default}

                    def __post_init__(self, total: int) -> None:
                        pass

                    def f(self) -> None:
                        print(total)

                P(1).f()
                total = 1
            "},
        );
    }
}

/// The names that CPython may suggest come from a table of the module, whose
/// order is not the one of the program.
#[test]
fn a_program_gives_the_same_module_each_time() {
    let source = indoc! {"
        class A1:
            pass


        class A2:
            pass


        class A3:
            pass


        class A4:
            pass


        def f() -> None:
            print(A5)


        f()


        class A5:
            pass
    "};
    let path = path("a_program_gives_the_same_module_each_time", "py");
    let first = compile(source, &path).expect("the program to compile");
    for _ in 0..8 {
        let again = compile(source, &path).expect("the program to compile");
        assert!(first.bytes == again.bytes, "the modules differ");
    }
}
