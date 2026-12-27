//! `raise` of a builtin exception, and `assert`.

use indoc::indoc;

use super::{same_as_cpython, unsupported};

#[test]
fn a_raise_ends_the_program_with_the_traceback_of_the_exception() {
    same_as_cpython(
        "a_raise_ends_the_program_with_the_traceback_of_the_exception",
        indoc! {"
            def check(n: int) -> int:
                if n < 0:
                    raise ValueError('negative: ' + str(n))
                return n


            def twice(n: int) -> int:
                return 2 * check(n)


            print(twice(3))
            print(twice(-3))
        "},
    );
}

#[test]
fn a_raise_without_a_text_writes_the_class_alone() {
    for (name, raise) in [
        ("class", "raise LookupError"),
        ("call", "raise RuntimeError()"),
        ("empty", "raise TypeError('')"),
        ("multi", "raise OverflowError(\n    'a' 'b'\n)"),
    ] {
        same_as_cpython(
            &format!("a_raise_without_a_text_writes_the_class_alone_{name}"),
            &format!("print('before')\n{raise}\n"),
        );
    }
}

#[test]
fn a_raise_names_each_class_as_cpython_does() {
    for class in [
        "OSError",
        "IOError",
        "EnvironmentError",
        "TimeoutError",
        "StopAsyncIteration",
        "AttributeError",
        "NameError",
        "ImportError",
        "UserWarning",
        "BaseException",
        "GeneratorExit",
    ] {
        same_as_cpython(
            &format!("a_raise_names_each_class_as_cpython_does_{class}"),
            &format!("raise {class}('the text: ã')\n"),
        );
    }
}

/// CPython writes the `repr` of the argument of a `KeyError`.
#[test]
fn a_key_error_writes_the_repr_of_its_argument() {
    for (name, raise) in [
        ("str", "raise KeyError('a')"),
        ("quote", "raise KeyError(\"it's\")"),
        ("empty", "raise KeyError('')"),
        ("int", "raise KeyError(-3)"),
        ("none", "raise KeyError(None)"),
        ("call", "raise KeyError()"),
        ("class", "raise KeyError"),
    ] {
        same_as_cpython(
            &format!("a_key_error_writes_the_repr_of_its_argument_{name}"),
            &format!("print('before')\n{raise}\n"),
        );
    }
}

#[test]
fn a_raise_evaluates_its_argument_before_it_raises() {
    same_as_cpython(
        "a_raise_evaluates_its_argument_before_it_raises",
        indoc! {"
            def text(n: int) -> str:
                print('text', n)
                return str(10 // n)


            def f(n: int) -> int:
                raise ValueError(text(n))


            def g(n: int) -> str:
                while True:
                    if n > 0:
                        raise IndexError
                    n += 1


            print('skip')
            f(0)
        "},
    );
}

#[test]
fn each_raise_outside_what_the_compiler_covers_has_its_own_message() {
    assert_eq!(
        unsupported("raise KeyboardInterrupt('a')\n"),
        "a raise of this exception"
    );
}

#[test]
fn an_assert_that_holds_does_nothing() {
    same_as_cpython(
        "an_assert_that_holds_does_nothing",
        indoc! {"
            def text() -> str:
                print('text')
                return 'no'


            def f(n: int) -> int:
                assert n > 0
                assert n, text()
                assert 'a' and n < 100, 'large'
                return n


            print(f(3))
            assert f(4) == 4
        "},
    );
}

#[test]
fn an_assert_that_fails_raises_assertion_error_at_the_condition() {
    for (name, source) in [
        ("bare", "x = 1\nassert x > 1\n"),
        ("text", "x = 1\nassert x > 1, 'x is ' + str(x)\n"),
        ("empty", "x = 1\nassert x > 1, ''\n"),
        ("whole", "x = ''\nassert x\n"),
        ("lines", "x = 1\nassert (\n    x >\n    1\n), 'two lines'\n"),
        (
            "function",
            "def f(n: int) -> int:\n    assert n > 0, 'neg'\n    return n\n\n\nprint(f(1))\nprint(f(-1))\n",
        ),
        (
            "raises",
            "def text() -> str:\n    return str(1 // int(0.0))\n\n\nassert 1 > 2, text()\n",
        ),
    ] {
        same_as_cpython(
            &format!("an_assert_that_fails_raises_assertion_error_at_the_condition_{name}"),
            source,
        );
    }
}

/// The message is the one argument of the exception, a tuple too, and runs
/// only when the condition is false.
#[test]
fn an_assert_takes_a_message_of_any_type() {
    same_as_cpython(
        "an_assert_takes_a_message_of_any_type",
        indoc! {"
            class P:
                def __repr__(self) -> str:
                    return 'P()'


            def text(s: str) -> str:
                print('runs', s)
                return s


            def f(x: int) -> None:
                assert x != 0, text('zero')
                assert x != 1, 10
                assert x != 2, None
                assert x != 3, (1, 'a')
                assert x != 4, P()
                assert x != 5, [x, x]
                assert x != 6, 1.5
                assert x != 7, ValueError('v')
                assert x != 8, ()
                assert x != 9
                assert x != 10, 'a' if x > 10 else x


            for i in range(12):
                try:
                    f(i)
                except AssertionError as e:
                    print(i, repr(e), str(e))
            f(3)
        "},
    );
}

/// CPython starts the range of an attribute and of a method call that span
/// lines at the name of the attribute.
#[test]
fn an_attribute_on_another_line_has_the_range_of_its_name() {
    for (name, code) in [
        (
            "a_method_call_on_another_line_has_the_range_of_its_name",
            indoc! {"
                xs: list[int] = []
                n = (xs
                     .pop())
                print(n)
            "},
        ),
        (
            "a_call_of_a_method_on_another_line_has_the_range_of_its_name",
            indoc! {"
                class A:
                    def m(self) -> int:
                        raise ValueError('m')


                print(A()
                      .m())
            "},
        ),
        (
            "a_call_of_a_function_of_a_module_keeps_its_range",
            indoc! {"
                import math

                print(math
                      .sqrt(-1))
            "},
        ),
        (
            "a_read_of_a_field_on_another_line_has_the_range_of_its_name",
            indoc! {"
                class P:
                    x: int
                    y: int

                    def __init__(self, x: int) -> None:
                        self.x = x
                        if x > 0:
                            self.y = x


                p = P(0)
                print(p
                      .y)
            "},
        ),
    ] {
        same_as_cpython(name, code);
    }
}

/// A raise of a call that gives a class raises an object of the class,
/// made without arguments.
#[test]
fn a_raise_of_a_call_that_gives_a_class_creates_its_object() {
    same_as_cpython(
        "a_raise_of_a_call_that_gives_a_class_creates_its_object",
        indoc! {"
            class B(Exception):
                def __init__(self) -> None:
                    print('init B')
                    super().__init__('b')


            def g(builtin: bool) -> type[Exception]:
                print('g')
                return KeyError if builtin else B


            try:
                raise g(False)
            except B as e:
                print('caught', repr(e))
            try:
                raise g(True)
            except KeyError as e:
                print('caught', repr(e))
            raise g(False)
        "},
    );
}
