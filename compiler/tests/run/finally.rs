//! `try` with `finally`.

use indoc::{formatdoc, indoc};

use super::{same_as_cpython, unsupported, unsupported_at};

/// The `finally` runs at the end of the body, after a handler that catches
/// the exception, and after an `else`.
#[test]
fn a_finally_runs_after_the_body_and_a_handler() {
    same_as_cpython(
        "a_finally_runs_after_the_body_and_a_handler",
        indoc! {"
            def f(n: int) -> None:
                try:
                    x = 10 // n
                except ZeroDivisionError as e:
                    print('zero', e)
                else:
                    print('ok', x)
                finally:
                    print('finally', n)
                print('after', n)


            f(2)
            f(0)
            total = 0
            for i in range(3):
                try:
                    total += i
                finally:
                    total *= 2
            print(total)
            try:
                try:
                    print('inner')
                finally:
                    print('inner finally')
            finally:
                try:
                    print('in the finally')
                finally:
                    print('finally of the finally')
        "},
    );
}

/// The `finally` runs when nothing catches the exception, which goes on
/// with its traceback.
#[test]
fn a_finally_runs_before_an_uncaught_exception() {
    same_as_cpython(
        "a_finally_runs_before_an_uncaught_exception",
        indoc! {"
            def f(n: int) -> None:
                try:
                    print(10 // n)
                finally:
                    print('finally', n)


            f(5)
            f(0)
        "},
    );
}

/// The `finally` runs when an `except` does not match, and when a handler
/// or the `else` raises.
#[test]
fn a_finally_runs_when_a_handler_or_the_else_raises() {
    same_as_cpython(
        "a_finally_runs_when_a_handler_or_the_else_raises",
        indoc! {"
            def f(n: int) -> None:
                try:
                    try:
                        if n == 0:
                            raise KeyError('body')
                        if n == 1:
                            raise ValueError('body')
                    except ValueError:
                        raise TypeError('handler')
                    else:
                        if n == 2:
                            raise IndexError('else')
                    finally:
                        print('finally', n)
                except Exception as e:
                    print('caught', repr(e))


            for n in range(4):
                f(n)
            try:
                raise KeyError('body')
            except ValueError:
                pass
            finally:
                print('finally')
        "},
    );
}

/// The `finally` handles the exception of the body as a handler does, so
/// an exception of the `finally` has it as its context.
#[test]
fn an_exception_of_a_finally_has_the_one_of_the_body_as_context() {
    same_as_cpython(
        "an_exception_of_a_finally_has_the_one_of_the_body_as_context",
        indoc! {"
            def f() -> None:
                try:
                    raise ValueError('body')
                finally:
                    raise KeyError('finally')


            try:
                f()
            except KeyError as e:
                print(repr(e))
            f()
        "},
    );
}

/// A `RecursionError` that goes through a `finally` gives back the frames,
/// so the recursion reaches the same depth again.
#[test]
fn a_recursion_error_goes_through_a_finally() {
    same_as_cpython(
        "a_recursion_error_goes_through_a_finally",
        indoc! {"
            count = 0


            def deep(n: int) -> None:
                global count
                try:
                    deep(n + 1)
                finally:
                    count += 1


            for _ in range(2):
                count = 0
                try:
                    deep(0)
                except RecursionError as e:
                    print(e, count > 100)
        "},
    );
}

/// A limit of spython ends the program without the `finally`, which could
/// drop it.
#[test]
fn a_limit_of_spython_skips_the_finally() {
    let output = super::run(
        "a_limit_of_spython_skips_the_finally",
        indoc! {"
            for n in ['1', '1073741824']:
                try:
                    print(int(n))
                finally:
                    print('finally')
        "},
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "1\nfinally\n");
    assert_eq!(
        String::from_utf8_lossy(&output.stderr).lines().last(),
        Some(
            "spython: the result of int does not fit in an int, which goes from \
             -1073741824 to 1073741823"
        )
    );
}

/// A function inside the `finally` sees only what the code assigned before
/// the `try`, and the code after the `try` sees what the `finally`
/// assigned.
#[test]
fn a_finally_starts_from_what_the_code_assigned_before_the_try() {
    same_as_cpython(
        "a_finally_starts_from_what_the_code_assigned_before_the_try",
        indoc! {"
            class Point:
                def __init__(self, n: int) -> None:
                    try:
                        self.x = 10 // n
                    except ZeroDivisionError:
                        pass
                    finally:
                        self.y = n
                    print(self.y)


            def f(n: int) -> None:
                try:
                    x = 10 // n
                except ZeroDivisionError:
                    pass
                finally:
                    y = n

                    def g() -> int:
                        return x  # ty: ignore[possibly-unresolved-reference]

                    try:
                        print(g())
                    except NameError as e:
                        print(e)
                print(y)


            f(2)
            f(0)
            print(Point(2).x, Point(0).y)
        "},
    );
}

/// A bare `raise` in a `finally` inside a handler stays refused, as a
/// `finally` raises the exception of its own body there.
#[test]
fn a_bare_raise_in_a_finally_is_refused() {
    assert_eq!(
        unsupported(indoc! {"
            try:
                raise ValueError('a')
            except ValueError:
                try:
                    pass
                finally:
                    raise
        "}),
        "this raise"
    );
}

/// A `return`, a `break` or a `continue` that leaves a `try` with
/// `finally` stays refused.
#[test]
fn a_jump_out_of_a_finally_is_refused() {
    for jump in ["return", "break", "continue"] {
        let source = formatdoc! {"
            def f() -> None:
                for _ in range(2):
                    try:
                        pass
                    finally:
                        {jump}
        "};
        assert_eq!(
            unsupported_at(&source),
            (
                "a return, a break or a continue in a try with finally".to_owned(),
                jump
            )
        );
    }
    assert_eq!(
        unsupported(indoc! {"
            def f() -> None:
                try:
                    for _ in range(2):
                        return
                finally:
                    pass
        "}),
        "a return, a break or a continue in a try with finally"
    );
}

/// A `break` and a `continue` of a loop inside a `try` with `finally` stay
/// inside the `try`.
#[test]
fn a_loop_inside_a_finally_breaks_and_continues() {
    same_as_cpython(
        "a_loop_inside_a_finally_breaks_and_continues",
        indoc! {"
            try:
                for i in range(5):
                    if i == 1:
                        continue
                    if i == 3:
                        break
                    print('body', i)
            finally:
                while True:
                    print('cleanup')
                    break
        "},
    );
}
