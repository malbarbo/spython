//! What the check of each level reports, and what it takes.

use engine::check::{check_source, type_errors_text};
use engine::{Backend, Level};
use indoc::{formatdoc, indoc};

/// The errors of `source` at `level`, each with its id, its message and its
/// place in `user.py`.
///
/// # Panics
///
/// If `source` passes the check.
fn errors(level: u8, source: &str) -> String {
    let level = Level::from_u8(level).expect("a level");
    match check_source(source, level, Backend::DEFAULT) {
        Ok(_) => panic!("the program passed the check: {source}"),
        Err(errors) => type_errors_text(&errors.db, &errors.diagnostics, false),
    }
}

/// Asserts that `source` passes the check of `level`.
fn passes(level: u8, source: &str) {
    let level = Level::from_u8(level).expect("a level");
    if let Err(errors) = check_source(source, level, Backend::DEFAULT) {
        panic!(
            "{}",
            type_errors_text(&errors.db, &errors.diagnostics, false)
        );
    }
}

/// Asserts that the check of `level` has nothing to say about `source`.
fn passes_without_warnings(level: u8, source: &str) {
    let level = Level::from_u8(level).expect("a level");
    let text = match check_source(source, level, Backend::DEFAULT) {
        Ok(checked) => type_errors_text(&checked.db, &checked.warnings, false),
        Err(errors) => type_errors_text(&errors.db, &errors.diagnostics, false),
    };
    assert_eq!(text, "", "{source}");
}

// --- Level restriction tests ---

#[test]
fn level1_forbids_while() {
    let err = errors(
        1,
        indoc! {"
        x: int = 0
        while x < 10:
            x = x + 1
    "},
    );
    assert!(err.contains("forbidden-loop"));
}

#[test]
fn level1_forbids_list_literal() {
    let err = errors(1, "x: list[int] = [1, 2, 3]\n");
    assert!(err.contains("forbidden-collection-literal"));
}

#[test]
fn level1_forbids_class() {
    let err = errors(
        1,
        indoc! {"
        class Foo:
            x: int = 0
    "},
    );
    assert!(err.contains("forbidden-class"));
}

#[test]
fn level2_allows_class() {
    passes(
        2,
        indoc! {"
        from dataclasses import dataclass
        @dataclass
        class Point:
            x: int
            y: int
    "},
    );
}

#[test]
fn level2_forbids_for() {
    let err = errors(
        2,
        indoc! {"
        for i in range(10):
            pass
    "},
    );
    assert!(err.contains("forbidden-loop"));
}

#[test]
fn level3_forbids_comprehension() {
    let err = errors(3, "x: list[int] = [i for i in range(10)]\n");
    assert!(err.contains("forbidden-comprehension"));
}

#[test]
fn level3_forbids_lambda() {
    let err = errors(3, "f = lambda x: x + 1\n");
    assert!(err.contains("forbidden-lambda"));
}

#[test]
fn level3_forbids_dict_literal() {
    let err = errors(3, "x: dict[str, int] = {'a': 1}\n");
    assert!(err.contains("forbidden-collection-literal"));
}

#[test]
fn level5_allows_global() {
    passes(
        5,
        indoc! {"
        x: int = 0
        def f() -> None:
            global x
            x = 1
        f()
    "},
    );
}

#[test]
fn level5_rejects_the_value_of_a_yield_from_over_an_iterator() {
    let err = errors(
        5,
        indoc! {"
        from typing import Iterator

        def i() -> Iterator[int]:
            yield 1

        def b() -> Iterator[int]:
            r = yield from i()
            print(r)

        print(list(b()))
        "},
    );
    assert!(err.contains("Unknown"), "{err}");
}

#[test]
fn level5_checks_an_attribute_that_a_base_declares_against_its_type() {
    let err = errors(
        5,
        indoc! {"
        class Style:
            name: str = 'unnamed'

        class Default(Style):
            name = 1
        "},
    );
    assert!(err.contains("invalid-assignment"), "{err}");
    assert!(!err.contains("missing-attribute-annotation"), "{err}");
}

#[test]
fn level5_requires_an_annotation_for_an_attribute_that_no_base_declares() {
    let err = errors(
        5,
        indoc! {"
        class Style:
            plain = abs(1)

        class Default(Style):
            plain = abs(2)
        "},
    );
    assert_eq!(
        err.matches("missing-attribute-annotation").count(),
        2,
        "{err}"
    );
}

#[test]
fn level5_checks_an_override_against_the_type_of_a_literal() {
    let err = errors(
        5,
        indoc! {"
        class Lexer:
            name = 'Python'
            priority = 1

        class Sub(Lexer):
            name: int = 3
            priority = 'high'
        "},
    );
    assert!(err.contains("incompatible-attribute-override"), "{err}");
    assert!(err.contains("invalid-assignment"), "{err}");
    assert!(!err.contains("missing-attribute-annotation"), "{err}");
}

#[test]
fn level5_requires_an_annotation_for_an_attribute_that_a_literal_cannot_declare() {
    let err = errors(
        5,
        indoc! {"
        class Lexer:
            empty = []
            numbers = [1, 2]
            text = f'{1}'
            twice = 1
            twice = 2
        "},
    );
    assert_eq!(
        err.matches("missing-attribute-annotation").count(),
        5,
        "{err}"
    );
}

// --- Non-boolean condition tests (levels 0–3) ---

#[test]
fn level1_forbids_non_bool_if() {
    let err = errors(
        1,
        indoc! {"
        x: int = 3
        if x:
            pass
    "},
    );
    assert!(
        err.contains("non-boolean-condition"),
        "expected non-boolean-condition in stderr: {err}"
    );
}

#[test]
fn level1_forbids_non_bool_elif() {
    let err = errors(
        1,
        indoc! {"
        def f(x: int) -> None:
            if x > 0:
                pass
            elif x:
                pass
    "},
    );
    assert!(err.contains("non-boolean-condition"), "stderr: {err}");
}

#[test]
fn level3_forbids_non_bool_while() {
    let err = errors(
        3,
        indoc! {"
        x: int = 3
        while x:
            x = x - 1
    "},
    );
    assert!(err.contains("non-boolean-condition"), "stderr: {err}");
}

#[test]
fn level1_forbids_non_bool_ternary() {
    let err = errors(
        1,
        indoc! {"
        def f(x: int) -> int:
            return 1 if x else 0
    "},
    );
    assert!(err.contains("non-boolean-condition"), "stderr: {err}");
}

#[test]
fn level1_forbids_non_bool_and_operand() {
    let err = errors(
        1,
        indoc! {"
        def f(x: int, y: int) -> bool:
            return x and y > 0
    "},
    );
    assert!(err.contains("non-boolean-condition"), "stderr: {err}");
}

#[test]
fn level1_forbids_non_bool_or_operand() {
    let err = errors(
        1,
        indoc! {"
        def f(x: int, y: int) -> bool:
            return x > 0 or y
    "},
    );
    assert!(err.contains("non-boolean-condition"), "stderr: {err}");
}

#[test]
fn level1_forbids_non_bool_not_operand() {
    let err = errors(
        1,
        indoc! {"
        def f(x: int) -> bool:
            return not x
    "},
    );
    assert!(err.contains("non-boolean-condition"), "stderr: {err}");
}

#[test]
fn level1_forbids_non_bool_assert() {
    let err = errors(
        1,
        indoc! {"
        x: int = 1
        assert x
    "},
    );
    assert!(err.contains("non-boolean-condition"), "stderr: {err}");
}

// --- Bool in arithmetic tests (levels 0–3) ---

#[test]
fn level0_forbids_bool_plus_int() {
    let err = errors(
        0,
        indoc! {"
        def f(x: int) -> int:
            return x + True
    "},
    );
    assert!(
        err.contains("bool-in-arithmetic"),
        "expected bool-in-arithmetic in stderr: {err}"
    );
}

#[test]
fn level0_forbids_int_times_bool() {
    let err = errors(
        0,
        indoc! {"
        def f(x: int, b: bool) -> int:
            return x * b
    "},
    );
    assert!(err.contains("bool-in-arithmetic"), "stderr: {err}");
}

#[test]
fn level0_forbids_bool_sub() {
    let err = errors(
        0,
        indoc! {"
        def f(x: int) -> int:
            return True - x
    "},
    );
    assert!(err.contains("bool-in-arithmetic"), "stderr: {err}");
}

#[test]
fn level0_forbids_bool_div() {
    let err = errors(
        0,
        indoc! {"
        def f(x: int) -> float:
            return x / True
    "},
    );
    assert!(err.contains("bool-in-arithmetic"), "stderr: {err}");
}

#[test]
fn level0_forbids_bool_floordiv() {
    let err = errors(
        0,
        indoc! {"
        def f(x: int) -> int:
            return x // True
    "},
    );
    assert!(err.contains("bool-in-arithmetic"), "stderr: {err}");
}

#[test]
fn level0_forbids_bool_mod() {
    let err = errors(
        0,
        indoc! {"
        def f(x: int) -> int:
            return x % True
    "},
    );
    assert!(err.contains("bool-in-arithmetic"), "stderr: {err}");
}

#[test]
fn level0_forbids_bool_pow() {
    let err = errors(
        0,
        indoc! {"
        def f(x: int) -> int:
            return x ** True
    "},
    );
    assert!(err.contains("bool-in-arithmetic"), "stderr: {err}");
}

#[test]
fn level0_forbids_bool_arguments_of_pow() {
    let err = errors(
        0,
        indoc! {"
        def f(x: int, b: bool) -> int:
            return pow(b, x) + pow(x, exp=b) + pow(x, x, b)
    "},
    );
    assert_eq!(
        err.matches("error[bool-in-arithmetic]").count(),
        3,
        "stderr: {err}"
    );
}

#[test]
fn level0_forbids_bool_shift() {
    let err = errors(
        0,
        indoc! {"
        def f(x: int) -> int:
            return True << x
    "},
    );
    assert!(err.contains("bool-in-arithmetic"), "stderr: {err}");
}

#[test]
fn level3_forbids_bool_aug_assign() {
    let err = errors(
        3,
        indoc! {"
        def f() -> int:
            x: int = 0
            x += True
            return x
    "},
    );
    assert!(err.contains("bool-in-arithmetic"), "stderr: {err}");
}

#[test]
fn level0_forbids_unary_minus_bool() {
    let err = errors(
        0,
        indoc! {"
        def f(b: bool) -> int:
            return -b
    "},
    );
    assert!(err.contains("bool-in-arithmetic"), "stderr: {err}");
}

#[test]
fn level0_forbids_unary_plus_bool() {
    let err = errors(
        0,
        indoc! {"
        def f(b: bool) -> int:
            return +b
    "},
    );
    assert!(err.contains("bool-in-arithmetic"), "stderr: {err}");
}

#[test]
fn level1_forbids_a_union_with_bool_in_arithmetic() {
    let err = errors(
        1,
        indoc! {"
        def f(c: bool, x: int) -> int:
            return (True if c else x) * 2
    "},
    );
    assert!(err.contains("bool-in-arithmetic"), "stderr: {err}");
}

#[test]
fn level3_reports_only_the_lint_for_a_bool_in_arithmetic() {
    let err = errors(
        3,
        indoc! {"
        def f(x: int, b: bool) -> int:
            return x + b
    "},
    );
    assert_eq!(err.matches("error[").count(), 1, "stderr: {err}");
    assert!(err.contains("bool-in-arithmetic"), "stderr: {err}");
}

#[test]
fn level3_rejects_an_int_assigned_to_a_float() {
    let err = errors(
        3,
        indoc! {"
        from dataclasses import dataclass

        @dataclass
        class Point:
            x: float

        def f(p: Point) -> float:
            t: float = 0.0
            t = 1
            p.x = 3
            a: float = 0.0
            b: float = 0.0
            a, b = 1, 2.0
            print(t, a, b)
            return 0.0
    "},
    );
    assert_eq!(
        err.matches("error[int-as-float]").count(),
        3,
        "stderr: {err}"
    );
}

#[test]
fn level3_rejects_a_number_in_the_items_of_a_display() {
    let err = errors(
        3,
        indoc! {"
        def f(c: bool, more: dict[str, float]) -> list[float]:
            ys: list[float] = [1, 2.0, *[3.0]]
            zs: tuple[float, float] = (1, 2.0)
            ws: tuple[float, ...] = (1.0, 2)
            s: set[float] = {x for x in [3]}
            d: dict[str, float] = {'a': 1, **more}
            ns: list[int] = [True, 2]
            print(ys, zs, ws, s, d, ns)
            return [3 if c else 3.5]
    "},
    );
    assert_eq!(
        err.matches("error[int-as-float]").count(),
        6,
        "stderr: {err}"
    );
    assert_eq!(
        err.matches("error[bool-as-number]").count(),
        1,
        "stderr: {err}"
    );
}

#[test]
fn level3_rejects_a_union_with_a_bool_where_an_int_goes() {
    let err = errors(
        3,
        indoc! {"
        def k(n: int) -> int:
            return n

        def f(c: bool) -> int:
            y = True if c else 1
            m: int = y
            print(m, k(y))
            return y
    "},
    );
    assert_eq!(
        err.matches("error[bool-as-number]").count(),
        3,
        "stderr: {err}"
    );
}

#[test]
fn level3_rejects_an_int_in_a_call_of_a_callable() {
    let err = errors(
        3,
        indoc! {"
        from typing import Callable

        def apply(f: Callable[[float], float]) -> float:
            return f(1)
    "},
    );
    assert_eq!(
        err.matches("error[int-as-float]").count(),
        1,
        "stderr: {err}"
    );
}

#[test]
fn level3_rejects_a_bool_where_a_number_goes() {
    let err = errors(
        3,
        indoc! {"
        def positive(x: int) -> int:
            return x > 0

        def f(c: bool) -> float:
            n: int = c
            return positive(True if c else 2)
    "},
    );
    assert_eq!(
        err.matches("error[bool-as-number]").count(),
        3,
        "stderr: {err}"
    );
}

/// ty gives `float` to a power of two ints and to an operation of one, and
/// each is an `int` when the exponent is not negative.
#[test]
fn level3_takes_an_int_beside_an_operation_of_a_power_of_ints() {
    passes(
        3,
        indoc! {"
        def f(n: int) -> None:
            print(2 ** n * 3, (2 ** n - 1) * 3, 1 + -(2 ** n), (1 + 2 ** n) // 2 + n)
    "},
    );
    let err = errors(
        3,
        indoc! {"
        def f(n: int, x: float) -> None:
            print(2 ** n / 2.0 + 1, (2 ** n - x) * 3)
    "},
    );
    assert_eq!(
        err.matches("error[int-as-float]").count(),
        2,
        "stderr: {err}"
    );
}

#[test]
fn level0_rejects_a_power_of_ints_where_the_annotation_says_int() {
    let err = errors(
        0,
        indoc! {"
        def f(n: int) -> int:
            return 2 ** n
    "},
    );
    assert!(
        err.contains("expected `int`, found `float`"),
        "stderr: {err}"
    );
    assert!(
        err.contains("The exponent can be negative"),
        "stderr: {err}"
    );
}

#[test]
fn level5_does_not_blame_the_exponent_of_a_float_base() {
    let err = errors(
        5,
        indoc! {"
        def f(x: int | float, n: int) -> int:
            y: int = 2
            y **= x
            return x ** 2 + pow(x, n)
    "},
    );
    assert!(err.contains("found `float`"), "stderr: {err}");
    assert!(
        !err.contains("The exponent can be negative"),
        "stderr: {err}"
    );
}

#[test]
fn level5_does_not_explain_a_power_where_the_int_does_not_fit() {
    let err = errors(
        5,
        indoc! {"
        def f(a: int, b: int) -> str:
            return a ** b
    "},
    );
    assert!(err.contains("found `float`"), "stderr: {err}");
    assert!(
        !err.contains("The exponent can be negative"),
        "stderr: {err}"
    );
}

#[test]
fn level3_explains_why_a_power_assignment_is_not_an_int() {
    let err = errors(
        3,
        indoc! {"
        def f(n: int, xs: list[int]) -> None:
            k: int = 3
            k **= n
            xs.append(pow(2, n))
    "},
    );
    assert_eq!(
        err.matches("The exponent can be negative").count(),
        2,
        "stderr: {err}"
    );
}

#[test]
fn level0_rejects_a_float_exponent_and_suggests_math_sqrt() {
    let err = errors(
        0,
        indoc! {"
        def f(a: float) -> float:
            return a ** 0.5
    "},
    );
    assert!(err.contains("float-exponent"), "stderr: {err}");
    assert!(err.contains("`math.sqrt`"), "stderr: {err}");
}

#[test]
fn level5_rejects_a_float_exponent_with_a_base_that_can_be_negative() {
    let err = errors(
        5,
        indoc! {"
        import math
        def f(x: float, y: float, n: int, k: int) -> None:
            p = pow
            xs = [x, 0.5]
            print(x ** y)
            k **= y
            print(pow(x, 0.5))
            print(pow(exp=0.5, base=x))
            print(p(x, 0.5))
            print(pow(*xs))
            print(n ** x)
            print(math.e ** x)
            print((-8) ** (1 / 3))
            print(x ** (2 ** n))
            x **= y
    "},
    );
    for line in 5..=15 {
        assert!(
            err.contains(&format!("user.py:{line}:")),
            "line {line}, stderr: {err}"
        );
    }
    assert_eq!(
        err.matches("error[float-exponent]").count(),
        11,
        "stderr: {err}"
    );
    assert!(err.contains("`math.exp(x)`"), "stderr: {err}");
    assert!(err.contains("without `*` or `**`"), "stderr: {err}");
}

#[test]
fn level0_rejects_is_with_an_int_and_suggests_eq() {
    let err = errors(
        0,
        indoc! {"
        def is_zero(n: int) -> bool:
            return n is 0
    "},
    );
    assert!(
        err.contains(
            "error[is-comparison]: Whether two values of type `int` are the same object \
             depends on the implementation; use `==`"
        ),
        "stderr: {err}"
    );
}

#[test]
fn level5_rejects_is_with_a_value_whose_identity_depends_on_the_implementation() {
    let err = errors(
        5,
        indoc! {"
        from typing import Any
        def f[T](n: int, x: float, z: complex, s: str, by: bytes,
                 t: tuple[int, int], m: int | None, a: Any, o: object,
                 v: T, w: T) -> None:
            print(n is 1000)
            print(x is x)
            print(z is z)
            print(s is 'a')
            print(by is b'a')
            print(t is (1, 2))
            print(m is n)
            print(a is a)
            print(o is o)
            print(v is w)
            print(n is not 1000)
            print(0 < n is n)
    "},
    );
    for line in 5..=16 {
        assert!(
            err.contains(&format!(":{line}:")),
            "line {line}, stderr: {err}"
        );
    }
    assert_eq!(
        err.matches("error[is-comparison]").count(),
        12,
        "stderr: {err}"
    );
    assert!(err.contains("use `!=`"), "stderr: {err}");
}

#[test]
fn level4_rejects_is_with_a_bool_literal_and_suggests_the_value() {
    let err = errors(
        4,
        indoc! {"
            def f(b: bool) -> None:
                print(b is True)
                print(b is not False)
                print(False is b)
                print(b is not True)
    "},
    );
    assert_eq!(
        err.matches("use the value directly").count(),
        2,
        "stderr: {err}"
    );
    assert_eq!(
        err.matches("use `not` and the value").count(),
        2,
        "stderr: {err}"
    );
    assert!(!err.contains("true-false-comparison"), "stderr: {err}");
}

// --- Chained comparison tests ---

#[test]
fn level0_forbids_chained_comparison() {
    let err = errors(
        0,
        indoc! {"
        def f(a: int, b: int, c: int) -> bool:
            return a < b < c
    "},
    );
    assert!(
        err.contains("chained-comparison"),
        "expected chained-comparison in stderr: {err}"
    );
}

#[test]
fn level1_forbids_mixed_chained_comparison() {
    let err = errors(
        1,
        indoc! {"
        def f(a: int, b: int, c: int) -> bool:
            return a == b != c
    "},
    );
    assert!(err.contains("chained-comparison"), "stderr: {err}");
}

// --- Bare expression statement tests ---

#[test]
fn level0_forbids_bare_binop_statement() {
    let err = errors(
        0,
        indoc! {"
        def f(x: int) -> int:
            x + 1
            return x
    "},
    );
    assert!(
        err.contains("bare-expression"),
        "expected bare-expression in stderr: {err}"
    );
}

#[test]
fn level0_forbids_bare_name_statement() {
    let err = errors(
        0,
        indoc! {"
        def f(x: int) -> int:
            x
            return x
    "},
    );
    assert!(err.contains("bare-expression"), "stderr: {err}");
}

#[test]
fn level0_forbids_bare_compare_statement() {
    let err = errors(
        0,
        indoc! {"
        def f(x: int) -> int:
            x == 0
            return x
    "},
    );
    assert!(err.contains("bare-expression"), "stderr: {err}");
}

// --- Default argument tests ---

#[test]
fn level0_forbids_default_arg() {
    let err = errors(
        0,
        indoc! {"
        def f(x: int = 0) -> int:
            return x
    "},
    );
    assert!(
        err.contains("forbidden-default-arg"),
        "expected forbidden-default-arg in stderr: {err}"
    );
}

#[test]
fn level3_forbids_default_arg_kwonly() {
    let err = errors(
        3,
        indoc! {"
        def f(*, x: int = 0) -> int:
            return x
    "},
    );
    assert!(err.contains("forbidden-default-arg"), "stderr: {err}");
}

// --- Naming convention tests ---

#[test]
fn level0_flags_camelcase_function_name() {
    let err = errors(
        0,
        indoc! {"
        def myFunction(x: int) -> int:
            return x
    "},
    );
    assert!(
        err.contains("invalid-function-name"),
        "expected invalid-function-name in stderr: {err}"
    );
}

#[test]
fn level2_flags_lowercase_class_name() {
    let err = errors(
        2,
        indoc! {"
        from dataclasses import dataclass
        @dataclass
        class my_class:
            x: int
    "},
    );
    assert!(
        err.contains("invalid-class-name"),
        "expected invalid-class-name in stderr: {err}"
    );
}

#[test]
fn level2_flags_underscore_class_name() {
    let err = errors(
        2,
        indoc! {"
        from dataclasses import dataclass
        @dataclass
        class My_Class:
            x: int
    "},
    );
    assert!(
        err.contains("invalid-class-name"),
        "expected invalid-class-name in stderr: {err}"
    );
}

#[test]
fn level2_allows_capwords_class_name() {
    passes(
        2,
        indoc! {"
        from dataclasses import dataclass
        @dataclass
        class MyClass:
            x: int
    "},
    );
}

#[test]
fn level0_flags_uppercase_argument_name() {
    let err = errors(
        0,
        indoc! {"
        def f(X: int) -> int:
            return X
    "},
    );
    assert!(
        err.contains("invalid-argument-name"),
        "expected invalid-argument-name in stderr: {err}"
    );
}

#[test]
fn level0_flags_uppercase_variable_in_function() {
    let err = errors(
        0,
        indoc! {"
        def f(x: int) -> int:
            Y: int = x + 1
            return Y
    "},
    );
    assert!(
        err.contains("non-lowercase-variable-in-function"),
        "expected non-lowercase-variable-in-function in stderr: {err}"
    );
}

#[test]
fn level3_flags_uppercase_for_loop_variable() {
    let err = errors(
        3,
        indoc! {"
        def f() -> None:
            for I in range(3):
                print(I)
        f()
    "},
    );
    assert!(
        err.contains("non-lowercase-variable-in-function"),
        "expected non-lowercase-variable-in-function in stderr: {err}"
    );
}

#[test]
fn level2_flags_lowercase_enum_member() {
    let err = errors(
        2,
        indoc! {"
        from enum import IntEnum
        class Color(IntEnum):
            red = 1
            blue = 2
    "},
    );
    assert!(
        err.contains("non-uppercase-enum-member"),
        "expected non-uppercase-enum-member in stderr: {err}"
    );
}

#[test]
fn level2_flags_mixedcase_enum_member() {
    let err = errors(
        2,
        indoc! {"
        from enum import StrEnum
        class Dir(StrEnum):
            Up = 'u'
            Down = 'd'
    "},
    );
    assert!(
        err.contains("non-uppercase-enum-member"),
        "expected non-uppercase-enum-member in stderr: {err}"
    );
}

#[test]
fn level2_allows_uppercase_enum_member() {
    passes(
        2,
        indoc! {"
        from enum import IntEnum
        class Color(IntEnum):
            RED = 1
            DARK_BLUE = 2
    "},
    );
}

// --- Comparison style tests ---

#[test]
fn level0_flags_eq_none() {
    let err = errors(
        0,
        indoc! {"
        def f(x: int) -> bool:
            return x == None
    "},
    );
    assert!(
        err.contains("none-comparison"),
        "expected none-comparison in stderr: {err}"
    );
}

#[test]
fn level0_flags_neq_none() {
    let err = errors(
        0,
        indoc! {"
        def f(x: int) -> bool:
            return x != None
    "},
    );
    assert!(err.contains("none-comparison"), "stderr: {err}");
}

#[test]
fn level0_flags_eq_true() {
    let err = errors(
        0,
        indoc! {"
        def f(x: bool) -> bool:
            return x == True
    "},
    );
    assert!(
        err.contains("true-false-comparison"),
        "expected true-false-comparison in stderr: {err}"
    );
}

#[test]
fn level0_flags_eq_false() {
    let err = errors(
        0,
        indoc! {"
        def f(x: bool) -> bool:
            return x == False
    "},
    );
    assert!(err.contains("true-false-comparison"), "stderr: {err}");
}

#[test]
fn level4_flags_not_in_membership() {
    let err = errors(
        4,
        indoc! {"
        def f(xs: list[int]) -> bool:
            return not 1 in xs
    "},
    );
    assert!(
        err.contains("not-in-test"),
        "expected not-in-test in stderr: {err}"
    );
}

#[test]
fn level4_flags_not_is_identity() {
    let err = errors(
        4,
        indoc! {"
        def f(x: object) -> bool:
            return not x is None
    "},
    );
    assert!(
        err.contains("not-is-test"),
        "expected not-is-test in stderr: {err}"
    );
}

// --- N805: first method argument must be `self` ---

#[test]
fn level4_flags_method_first_arg_not_self() {
    let err = errors(
        4,
        indoc! {"
        class Box:
            x: int
            def __init__(this, x: int) -> None:
                this.x = x
    "},
    );
    assert!(
        err.contains("invalid-first-argument-name-for-method"),
        "expected invalid-first-argument-name-for-method in stderr: {err}"
    );
}

// --- SIM103: needless bool ---

#[test]
fn level1_flags_needless_bool_if_else() {
    let err = errors(
        1,
        indoc! {"
        def f(x: bool) -> bool:
            if x:
                return True
            else:
                return False
    "},
    );
    assert!(
        err.contains("needless-bool"),
        "expected needless-bool in stderr: {err}"
    );
}

#[test]
fn level1_flags_needless_bool_negated() {
    let err = errors(
        1,
        indoc! {"
        def f(x: bool) -> bool:
            if x:
                return False
            else:
                return True
    "},
    );
    assert!(err.contains("needless-bool"), "stderr: {err}");
}

// --- F541: f-string without placeholders ---

#[test]
fn level0_flags_f_string_without_placeholders() {
    let err = errors(
        0,
        indoc! {r#"
        def f() -> str:
            return f"hello"
    "#},
    );
    assert!(
        err.contains("f-string-missing-placeholders"),
        "expected f-string-missing-placeholders in stderr: {err}"
    );
}

// --- F841: unused variable (levels 0-3 only) ---

#[test]
fn level0_flags_unused_local() {
    let err = errors(
        0,
        indoc! {"
        def f(x: int) -> int:
            y: int = x + 1
            return x
    "},
    );
    assert!(
        err.contains("unused-variable"),
        "expected unused-variable in stderr: {err}"
    );
}

#[test]
fn level3_flags_unused_for_target() {
    let err = errors(
        3,
        indoc! {"
        def f() -> None:
            for i in range(3):
                print('hi')
        f()
    "},
    );
    assert!(err.contains("unused-variable"), "stderr: {err}");
}

#[test]
fn level3_flags_unused_in_tuple_unpacking() {
    let err = errors(
        3,
        indoc! {"
        def f() -> int:
            a, b = (1, 2)
            return a
    "},
    );
    assert!(err.contains("unused-variable"), "stderr: {err}");
    assert!(err.contains("`b`"), "stderr: {err}");
}

#[test]
fn level3_aug_assign_alone_counts_as_use() {
    // `x: int = 0; x += 1` — the AugAssign reads x, so we must NOT flag
    // the original binding as unused, even when x isn't read elsewhere.
    passes(
        3,
        indoc! {"
        def f(out: list[int]) -> None:
            count: int = 0
            count += 1
            out.append(count)
        f([])
    "},
    );
}

#[test]
fn level3_chained_eq_none_no_double_emit() {
    let err = errors(
        4,
        indoc! {"
        def f(x: int, y: int) -> bool:
            return x == None == y
    "},
    );
    let count = err.matches("none-comparison").count();
    // Two None literals → expect at most one diagnostic per literal.
    // (Two None literals at distinct ranges → two emits is acceptable.)
    assert!((1..=2).contains(&count), "unexpected count {count}: {err}");
}

// --- PIE790: unnecessary `pass` ---

#[test]
fn level0_flags_unnecessary_pass_after_docstring() {
    let err = errors(
        0,
        indoc! {r#"
        def f() -> None:
            """Docstring."""
            pass
    "#},
    );
    assert!(
        err.contains("unnecessary-pass"),
        "expected unnecessary-pass in stderr: {err}"
    );
}

#[test]
fn level0_allows_pass_as_only_body_stmt() {
    passes(
        0,
        indoc! {"
        def f() -> None:
            pass
        f()
    "},
    );
}

/// Asserts that the only problem of `source` at `level` is `lint`, an error
/// when `is_error` and a warning otherwise, and gives its text.
fn has_only(level: u8, lint: &str, is_error: bool, source: &str) -> String {
    let of_level = Level::from_u8(level).expect("a level");
    let text = match check_source(source, of_level, Backend::DEFAULT) {
        Ok(checked) => {
            assert!(!is_error, "level {level} takes {lint}: {source}");
            type_errors_text(&checked.db, &checked.warnings, false)
        }
        Err(errors) => {
            let text = type_errors_text(&errors.db, &errors.diagnostics, false);
            assert!(is_error, "level {level}: {text}");
            text
        }
    };
    let severity = if is_error { "error" } else { "warning" };
    let heads: Vec<&str> = (text.lines())
        .filter(|line| line.starts_with("error[") || line.starts_with("warning["))
        .collect();
    let [head] = &heads[..] else {
        panic!("level {level}, {lint}: {text}");
    };
    assert!(
        head.starts_with(&format!("{severity}[{lint}]")),
        "level {level}: {text}"
    );
    text
}

/// A lint of style is an error up to level 4, and a warning at level 5, where
/// the program runs.
#[test]
fn a_lint_of_style_is_a_warning_only_at_level5() {
    for (lint, source) in [
        (
            "invalid-function-name",
            indoc! {"
                def Dobro(x: int) -> int:
                    return x * 2
            "},
        ),
        (
            "invalid-class-name",
            indoc! {"
                class ponto:
                    x: int = 0
            "},
        ),
        (
            "invalid-argument-name",
            indoc! {"
                def dobro(X: int) -> int:
                    return X * 2
            "},
        ),
        (
            "non-lowercase-variable-in-function",
            indoc! {"
                def dobro(x: int) -> int:
                    Y = x * 2
                    return Y
            "},
        ),
        (
            "non-uppercase-enum-member",
            indoc! {"
                from enum import Enum


                class Cor(Enum):
                    azul = 1
            "},
        ),
        (
            "invalid-first-argument-name-for-method",
            indoc! {"
                class Ponto:
                    def f(this) -> int:
                        return 1
            "},
        ),
        (
            "none-comparison",
            indoc! {"
                def f(x: int | None) -> bool:
                    return x == None
            "},
        ),
        (
            "true-false-comparison",
            indoc! {"
                def f(b: bool) -> bool:
                    return b == True
            "},
        ),
        (
            "not-in-test",
            indoc! {"
                def f(x: str) -> bool:
                    return not 'a' in x
            "},
        ),
        (
            "not-is-test",
            indoc! {"
                def f(x: int | None) -> bool:
                    return not x is None
            "},
        ),
        (
            "needless-bool",
            indoc! {"
                def f(x: int) -> bool:
                    if x > 0:
                        return True
                    else:
                        return False
            "},
        ),
        (
            "f-string-missing-placeholders",
            indoc! {"
                print(f'a')
            "},
        ),
        (
            "unnecessary-pass",
            indoc! {"
                def f() -> None:
                    print(1)
                    pass
            "},
        ),
    ] {
        has_only(4, lint, true, source);
        has_only(5, lint, false, source);
    }
}

/// The `bool` of a test is another value than an `int` or a `None`, so the
/// two lints have no advice for the program.
#[test]
fn level5_compares_and_tests_a_value_that_is_no_bool() {
    for source in [
        indoc! {"
            def f(n: int) -> bool:
                return n == True or False != n
        "},
        indoc! {"
            def f(b: bool | None) -> bool:
                return b == False
        "},
        indoc! {"
            def f(n: int) -> bool:
                if n:
                    return True
                else:
                    return False
        "},
        indoc! {"
            def f(b: bool, xs: list[int]) -> bool:
                if b and xs:
                    return False
                else:
                    return True
        "},
    ] {
        passes_without_warnings(5, source);
    }
}

/// A doctest has the severities of the level too.
#[test]
fn a_lint_of_style_in_a_doctest_is_a_warning_only_at_level5() {
    let source = indoc! {r#"
        def f(x: int) -> int:
            """
            >>> f(1) if not 1 in [1] else 0
            0
            """
            return x
    "#};
    has_only(4, "not-in-test", true, source);
    has_only(5, "not-in-test", false, source);
}

/// The examples of a doctest are code of a module, and a function that one of
/// them defines is still a function.
#[test]
fn a_doctest_assigns_a_variable_of_any_name() {
    let examples = |statement: &str| {
        formatdoc! {r#"
            def f(x: int) -> int:
                """
                {statement}
                """
                return x
        "#}
    };
    for level in [4, 5] {
        for statement in [
            ">>> Y = 1",
            ">>> for Y in [1]: f(Y)\n    1",
            ">>> (A, B) = (1, 2)",
        ] {
            passes_without_warnings(level, &examples(statement));
        }
        let source = examples(">>> def g() -> int:\n    ...     Y = 1\n    ...     return Y");
        has_only(
            level,
            "non-lowercase-variable-in-function",
            level < 5,
            &source,
        );
    }
}

/// The declarations that the comparisons of the next two tests use.
const VALUES: &str = indoc! {"
    from dataclasses import dataclass
    from enum import Enum, IntEnum
    from typing import Callable, NamedTuple, Protocol, Sequence


    class Cor(Enum):
        AZUL = 1


    class Lado(IntEnum):
        UM = 1


    class Dia(IntEnum):
        SEG = 1


    @dataclass
    class Base:
        x: int


    @dataclass
    class Filha(Base):
        y: int


    @dataclass
    class Outra:
        x: int


    class Tem(Protocol):
        x: int


    @dataclass
    class Conta:
        saldo: float
        dono: str | None


    Ponto = NamedTuple('Ponto', [('x', int), ('y', int)])


    def f[T](
        n: int,
        x: float,
        b: bool,
        s: str,
        o: object,
        t: T,
        u: T,
        cor: Cor,
        lado: Lado,
        dia: Dia,
        base: Base,
        filha: Filha,
        outra: Outra,
        tem: Tem,
        talvez: int | None,
        nome: str | None,
        um: int | str,
        ints: list[int],
        floats: list[float],
        strs: list[str],
        bases: list[Base],
        filhas: list[Filha],
        seq: Sequence[int],
        par: tuple[int, int],
        misto: tuple[int, str],
        varios: tuple[int, ...],
        conj: set[int],
        fixo: frozenset[int],
        idades: dict[str, int],
        g: Callable[[int], int],
        classe: type,
        conta: Conta,
    ) -> None:
        print(EXPR)
"};

#[test]
fn level4_compares_two_values_of_one_type() {
    for expr in [
        "n == 1, n < -1, 0 <= n, n == len(s)",
        "x == 0.0, x < 1.5, x >= n * 1.0, x == n / 2",
        "b == (n > 1), b != b",
        "s == 'a', 'a' < s, s[0] == 'b', 'a' in s",
        "o == n, s == o, o != ints",
        "t == u, t != t",
        "cor == Cor.AZUL, cor != cor, lado == Lado.UM, lado == n, 1 < lado",
        "base == base, base == filha, filha == base, base == tem, outra == tem",
        "talvez == 1, talvez == talvez, talvez == nome, um == 1, um == 'a', um == talvez",
        "ints == ints, ints == [1, 2], ints[1:] == [n], strs == s.split()",
        "bases == filhas, seq == ints, seq == varios",
        "par == (1, 2), par == varios, varios == (1, 2, 3), misto == (1, 'a')",
        "misto < (2, 'b'), (n, s) == misto, () == varios",
        "conj == {1}, conj <= conj, fixo == fixo, idades == {'a': 1}",
        "g == g, type(n) == int, g == len",
        "n in ints, 1 in par, n not in conj, n in fixo, n in range(3), n in (1, 2)",
        "'a' in idades, 'a' in idades.keys(), 1 in idades.values(), ('a', 1) in idades.items()",
        "1 in misto, 'a' in misto, talvez in ints, n in [None, 1], filha in bases, base in filhas",
        "s in ('a', 'b'), cor in (Cor.AZUL,), n in ()",
        "classe == int, classe != Cor, type(n) == classe, Ponto(1, 2) == (1, 2)",
        "idades.keys() == {'a'}, {'a'} <= idades.keys(), idades.keys() == idades.keys()",
        "idades.items() == {('a', 1)}, idades.keys() == frozenset({'a'})",
        "2 ** n == 4, 2 ** n == 0.5, 2 ** n - 1 < n, -(2 ** n) == -4, 2 ** n in ints",
        "pow(2, n) == 4, (2 ** n if b else 1) == 4, (n if b else pow(2, n) + 1) == 4",
        "b'a' == bytes(2), list(range(3)) == ints, None in [talvez], ints != o",
    ] {
        passes(4, &VALUES.replace("EXPR", expr));
    }
}

/// ty gives to a variable the type of the last value that it gets, and a
/// comparison takes the declared type too.
#[test]
fn level4_compares_a_variable_by_its_declared_type() {
    for (statements, expr) in [
        ("y: float = 0", "y > 0.0"),
        ("y: float = ints[0]", "y > 1.5"),
        ("y: float = 0; y += 1", "y > 1.5"),
        ("y: int | None = None", "y == 1"),
        ("y: bytes | None = None", "y == b'a'"),
        ("y: float = 0", "y in floats"),
        ("x = 1", "x == 1.5"),
        ("talvez = None", "talvez == 1"),
        ("conta.saldo = 0", "conta.saldo > 0.5"),
        ("conta.dono = None", "conta.dono == 'a'"),
        ("floats[0] = 1", "floats[0] == 1.5"),
        (
            "notas: dict[str, float] = {}; notas['a'] = 1",
            "notas['a'] == 1.5",
        ),
    ] {
        let source = VALUES.replace("print(EXPR)", &format!("{statements}; print({expr})"));
        passes(4, &source);
    }
    for (statements, expr) in [
        ("y: float = 0", "y == 'a'"),
        ("talvez = None", "talvez == 'a'"),
        ("conta.dono = None", "conta.dono == 1"),
        ("y = 0", "y == 1.5"),
    ] {
        let source = VALUES.replace("print(EXPR)", &format!("{statements}; print({expr})"));
        has_only(4, "comparison-of-two-types", true, &source);
    }
}

/// A protocol is one under any name.
#[test]
fn level4_compares_with_a_protocol_of_another_name() {
    passes(
        4,
        indoc! {"
        from typing import Protocol as P


        class Tem(P):
            x: int


        def f(tem: Tem, n: int) -> None:
            print(tem == n)
    "},
    );
}

#[test]
fn level4_refuses_a_comparison_of_two_types() {
    for (expr, left, right) in [
        ("n == 'a'", "int", "str"),
        ("s != 1", "str", "int"),
        ("x == 0", "float", "int"),
        ("n < 1.5", "int", "float"),
        ("0 <= x", "int", "float"),
        ("n == True", "int", "bool"),
        ("x != False", "float", "bool"),
        ("b < n", "bool", "int"),
        ("n / 2 == 1", "float", "int"),
        ("cor == 1", "Cor", "int"),
        ("lado == dia", "Lado", "Dia"),
        ("lado == 1.0", "Lado", "float"),
        ("base == outra", "Base", "Outra"),
        ("base == n", "Base", "int"),
        ("talvez == 'a'", "int | None", "str"),
        ("talvez == 1.0", "int | None", "float"),
        ("um == 1.5", "int | str", "float"),
        ("ints == par", "list[int]", "tuple[int, int]"),
        ("ints == varios", "list[int]", "tuple[int, ...]"),
        ("ints == strs", "list[int]", "list[str]"),
        ("ints == floats", "list[int]", "list[float]"),
        ("ints == n", "list[int]", "int"),
        ("ints == conj", "list[int]", "set[int]"),
        ("par == misto", "tuple[int, int]", "tuple[int, str]"),
        (
            "par == (1, 2, 3)",
            "tuple[int, int]",
            "tuple[int, int, int]",
        ),
        ("par < (1.0, 2.0)", "tuple[int, int]", "tuple[float, float]"),
        ("conj == fixo", "set[int]", "frozenset[int]"),
        ("s == ints", "str", "list[int]"),
        ("b == nome", "bool", "str | None"),
        ("s == b'a'", "str", "bytes"),
        ("idades == ints", "dict[str, int]", "list[int]"),
        ("idades.keys() == {1}", "dict_keys[str, int]", "set[int]"),
        ("idades.keys() == ['a']", "dict_keys[str, int]", "list[str]"),
        ("classe == n", "type", "int"),
        ("x ** 2 == 4", "float", "int"),
        ("2 ** n / 2 == 4", "float", "int"),
    ] {
        let op = ["==", "!=", "<=", "<"]
            .into_iter()
            .find(|op| expr.contains(op))
            .expect("an operator");
        let source = VALUES.replace("EXPR", expr);
        let message = format!(
            "`{op}` compares a value of type `{left}` with one of type `{right}`; \
             compare two values of the same type"
        );
        let text = has_only(4, "comparison-of-two-types", true, &source);
        assert!(text.contains(&message), "{expr}: {text}");
        passes(5, &source);
    }
}

#[test]
fn level4_refuses_an_in_with_items_of_another_type() {
    for (expr, value, container) in [
        ("'a' in ints", "str", "list[int]"),
        ("1 in floats", "int", "list[float]"),
        ("n not in strs", "int", "list[str]"),
        ("x in (1, 2)", "float", "tuple[int, int]"),
        ("s in range(3)", "str", "range"),
        ("n in idades", "int", "dict[str, int]"),
        ("b in conj", "bool", "set[int]"),
        ("s in fixo", "str", "frozenset[int]"),
        ("cor in ints", "Cor", "list[int]"),
        ("x in misto", "float", "tuple[int, str]"),
        ("talvez in strs", "int | None", "list[str]"),
    ] {
        let op = if expr.contains(" not in ") {
            "not in"
        } else {
            "in"
        };
        let source = VALUES.replace("EXPR", expr);
        let message = format!(
            "`{op}` looks for a value of type `{value}` in a `{container}`, which has no item \
             of that type"
        );
        let text = has_only(4, "comparison-of-two-types", true, &source);
        assert!(text.contains(&message), "{expr}: {text}");
        passes(5, &source);
    }
}

/// The other lints that level 5 has are still errors.
#[test]
fn level5_has_the_errors_that_are_not_of_style() {
    for (lint, source) in [
        (
            "missing-return-annotation",
            indoc! {"
                def f(x: int):
                    print(x)
            "},
        ),
        (
            "is-comparison",
            indoc! {"
                def f(x: int) -> bool:
                    return x is 1000
            "},
        ),
        (
            "float-exponent",
            indoc! {"
                def f(x: float) -> float:
                    return x ** 0.5
            "},
        ),
        (
            "ignore-comment",
            indoc! {"
                x: int = 'a'  # type: ignore
            "},
        ),
        (
            "reserved-name",
            indoc! {"
                __spython_x: int = 1
            "},
        ),
        (
            "doctest-directive",
            indoc! {r#"
                """
                >>> 1  # doctest: +SKIP
                1
                """
            "#},
        ),
    ] {
        has_only(5, lint, true, source);
    }
}

#[test]
fn level5_allows_intenum_without_annotations() {
    passes(
        5,
        indoc! {"
        from enum import IntEnum
        class Color(IntEnum):
            RED = 1
            BLUE = 2
    "},
    );
}

#[test]
fn level5_allows_strenum_without_annotations() {
    passes(
        5,
        indoc! {"
        from enum import StrEnum
        class Dir(StrEnum):
            UP = 'up'
            DOWN = 'down'
    "},
    );
}

// --- Other tests ---

#[test]
fn level0_rejects_a_dynamic_type_where_it_appears_first() {
    let err = errors(
        0,
        indoc! {"
        def f(s: str) -> int:
            return eval(s) + 1
    "},
    );
    assert_eq!(err.matches("dynamic-type").count(), 1, "stderr: {err}");
    assert!(
        err.contains("Expression has type `Any`; spython needs to know the type of every value"),
        "stderr: {err}"
    );
}

#[test]
fn level5_rejects_any_in_an_annotation() {
    let err = errors(
        5,
        indoc! {"
        from typing import Any

        def f(b: Any, xs: list[Any]) -> Any:
            y: Any = b + 1
            return y
    "},
    );
    assert_eq!(err.matches("dynamic-type").count(), 4, "stderr: {err}");
    assert_eq!(
        err.matches("Type `Any` does not say what the value is")
            .count(),
        4,
        "stderr: {err}"
    );
}

#[test]
fn level5_rejects_an_empty_list_or_dict_without_a_type() {
    let err = errors(
        5,
        indoc! {"
        def f(lst: list[int], d: dict[str, int]) -> None:
            print(lst == [], d == {})
            xs = []
            for x in xs:
                print(x + 1)
    "},
    );
    assert_eq!(err.matches("dynamic-type").count(), 3, "stderr: {err}");
    assert_eq!(
        err.matches("The list `[]` has type `list[Unknown]` here")
            .count(),
        2,
        "stderr: {err}"
    );
    assert_eq!(
        err.matches("The dict `{}` has type `dict[Unknown, Unknown]` here")
            .count(),
        1,
        "stderr: {err}"
    );
}

#[test]
fn level5_rejects_a_lambda_parameter_without_a_type() {
    let err = errors(
        5,
        indoc! {"
        from typing import Callable

        def main() -> None:
            h = lambda b: b
            k: Callable[[int], int] = lambda n: n + 1
            print(h, k, sorted([3, 1], key=lambda v: -v))
    "},
    );
    assert_eq!(err.matches("dynamic-type").count(), 1, "stderr: {err}");
    assert!(
        err.contains("Parameter `b` has type `Unknown`"),
        "stderr: {err}"
    );
}

#[test]
fn level5_rejects_a_name_imported_from_a_library_with_a_dynamic_type() {
    // The stub of `enum` declares `_auto_null: Any`.
    let err = errors(
        5,
        indoc! {"
        from enum import _auto_null

        print(_auto_null)
    "},
    );
    assert_eq!(err.matches("dynamic-type").count(), 1, "stderr: {err}");
    assert!(err.contains("`_auto_null` has type `Any`"), "stderr: {err}");
}
