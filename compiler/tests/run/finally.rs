//! `try` with `finally`.

use indoc::indoc;

use super::{same_as_cpython, succeeds_as_cpython};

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

/// A bare `raise` in a `finally` raises the exception of the body of the
/// `try`, and at the normal end of the body the exception of the handler
/// around it, or `RuntimeError` without one.
#[test]
fn a_bare_raise_in_a_finally_raises_the_handled_exception() {
    for (name, source) in [
        (
            "raised",
            indoc! {"
                try:
                    raise ValueError('a')
                finally:
                    print('cleanup')
                    raise
            "},
        ),
        (
            "normal",
            indoc! {"
                try:
                    print('body')
                finally:
                    raise
            "},
        ),
        (
            "handler",
            indoc! {"
                try:
                    raise ValueError('a')
                except ValueError:
                    try:
                        print('body')
                    finally:
                        raise
            "},
        ),
        (
            "inner",
            indoc! {"
                try:
                    raise ValueError('a')
                except ValueError:
                    try:
                        raise KeyError('k')
                    finally:
                        raise
            "},
        ),
    ] {
        same_as_cpython(
            &format!("a_bare_raise_in_a_finally_raises_the_handled_exception_{name}"),
            source,
        );
    }
}

/// A `return`, a `break` and a `continue` in a `finally` replace the exit
/// of the body and drop its exception, also the value of a `return` of
/// the body.
#[test]
fn a_jump_out_of_a_finally_drops_the_exit_of_the_body() {
    same_as_cpython(
        "a_jump_out_of_a_finally_drops_the_exit_of_the_body",
        indoc! {"
            def f(n: int) -> int:
                try:
                    if n > 0:
                        raise ValueError(n)
                    return 1
                finally:
                    print('finally', n)
                    return 2


            def g(n: int) -> int:
                try:
                    return n
                finally:
                    try:
                        raise KeyError(n)
                    finally:
                        if n > 0:
                            return n + 10


            def deep(n: int) -> int:
                return deep(n + 1) + 1


            print(f(0), f(1), g(1))
            for i in range(4):
                try:
                    if i % 2 == 0:
                        raise ValueError(i)
                finally:
                    if i == 0:
                        continue
                    if i == 2:
                        break
                print('after', i)
            print('loop', i)
            for _ in range(500):
                f(1)
            try:
                deep(0)
            except RecursionError:
                print('recursion')
            raise ValueError('at the end')
        "},
    );
}

/// A `return` from the body, from a handler and from the `else` runs the
/// `finally` once, with the value of the `return` computed before it.
#[test]
fn a_return_runs_the_finally() {
    same_as_cpython(
        "a_return_runs_the_finally",
        indoc! {"
            def value(n: int) -> int:
                print('value', n)
                return n


            def f(n: int) -> int:
                try:
                    if n == 0:
                        return value(10)
                    x = 10 // (n - 1)
                except ZeroDivisionError:
                    return value(20)
                else:
                    if x > 5:
                        return value(30)
                finally:
                    print('finally', n)
                print('after', n)
                return value(40)


            def g(n: int) -> None:
                try:
                    for i in range(n):
                        if i == 2:
                            return
                        print('g', i)
                finally:
                    print('finally g')


            def h(s: str) -> str:
                try:
                    return s
                finally:
                    s = s + '!'


            for n in range(4):
                print(f(n))
            g(5)
            g(1)
            print(h('a'))
        "},
    );
}

/// A `return` from inside two `finally` runs both, from the innermost
/// one, and the handler on the way gives back the handled exception, so
/// the last exception has no context.
#[test]
fn a_return_runs_the_outer_finally_too() {
    same_as_cpython(
        "a_return_runs_the_outer_finally_too",
        indoc! {"
            def f(n: int) -> str:
                try:
                    try:
                        raise ValueError(n)
                    except ValueError as e:
                        try:
                            return f'inner {e}'
                        finally:
                            print('finally 1')
                    finally:
                        print('finally 2')
                finally:
                    print('finally 3')


            def g() -> int:
                try:
                    pass
                finally:
                    try:
                        print('in the cleanup')
                    finally:
                        print('cleanup of the cleanup')
                try:
                    return 1
                finally:
                    try:
                        print('second cleanup')
                    finally:
                        print('cleanup of the second cleanup')


            print(f(1))
            print(g())
            raise KeyError('after')
        "},
    );
}

/// A `return` of a tuple from inside a `finally` gives the tuple.
#[test]
fn a_return_of_a_tuple_runs_the_finally() {
    same_as_cpython(
        "a_return_of_a_tuple_runs_the_finally",
        indoc! {"
            def f(n: int) -> tuple[int, str]:
                try:
                    if n > 0:
                        return n, 'positive'
                finally:
                    print('finally', n)
                return 0, 'zero'


            a, b = f(1)
            print(a, b)
            print(f(0))
        "},
    );
}

/// A function that returns its tuple by value keeps each value of the
/// tuple in its own local while the `finally` runs, also for a field that
/// holds a tuple, a field of `None` and a call of another such function.
#[test]
fn a_return_of_a_spread_tuple_keeps_each_value() {
    same_as_cpython(
        "a_return_of_a_spread_tuple_keeps_each_value",
        indoc! {"
            def proximo(xs: list[int], i: int) -> tuple[bool, tuple[int, None]]:
                try:
                    try:
                        if i < len(xs):
                            return True, (xs[i], None)
                    finally:
                        print('inner', i)
                finally:
                    print('outer', i)
                return False, (0, None)


            def guarda(xs: list[int], i: int) -> tuple[bool, tuple[int, None]]:
                try:
                    return proximo(xs, i)
                finally:
                    print('guarda', i)


            xs = [7, 8]
            i = 0
            while True:
                t = guarda(xs, i)
                if not t[0]:
                    break
                print(t[1][0], t[1][1])
                i += 1
            print(guarda(xs, 5))
        "},
    );
}

/// An exception of the `finally` drops the `return`, and the function
/// leaves its frame once, so the recursion reaches the same depth again.
#[test]
fn an_exception_of_a_finally_drops_the_return() {
    same_as_cpython(
        "an_exception_of_a_finally_drops_the_return",
        indoc! {"
            def f(n: int) -> int:
                try:
                    return n
                finally:
                    if n < 0:
                        raise ValueError(n)


            def deep(n: int) -> int:
                return deep(n + 1) + 1


            for n in [1, -1]:
                try:
                    print(f(n))
                except ValueError as e:
                    print('caught', e)
            for _ in range(500):
                try:
                    f(-1)
                except ValueError:
                    pass
            for _ in range(2):
                try:
                    deep(0)
                except RecursionError as e:
                    print(e)
        "},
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

/// A `break` and a `continue` from the body, from a handler and from the
/// `else` run the `finally` once before they leave the loop or go on with
/// it.
#[test]
fn a_break_and_a_continue_run_the_finally() {
    same_as_cpython(
        "a_break_and_a_continue_run_the_finally",
        indoc! {"
            for i in range(5):
                try:
                    if i == 1:
                        continue
                    if i == 3:
                        break
                    print('body', i)
                finally:
                    print('finally', i)
            else:
                print('no break')

            i = 0
            while i < 4:
                i += 1
                try:
                    if i % 2 == 0:
                        raise ValueError(i)
                except ValueError as e:
                    print('caught', e)
                    continue
                else:
                    if i == 3:
                        break
                finally:
                    print('finally', i)
                print('after', i)

            for s in ['a', 'b']:
                try:
                    raise KeyError(s)
                except KeyError:
                    break
                finally:
                    print('finally', s)
            raise ValueError('after the loop')
        "},
    );
}

/// A `break` runs each `finally` between it and its loop, from the
/// innermost one, and a `break` of a loop inside the body of a `finally`
/// does not run that `finally`.
#[test]
fn a_break_runs_only_the_finally_it_leaves() {
    same_as_cpython(
        "a_break_runs_only_the_finally_it_leaves",
        indoc! {"
            def f(n: int) -> int:
                total = 0
                for i in range(n):
                    try:
                        for j in range(3):
                            try:
                                if j == 1:
                                    break
                                total += j
                            finally:
                                print('inner', i, j)
                        try:
                            if i == 1:
                                continue
                            if i == 2:
                                break
                            total += 10
                        finally:
                            print('middle', i)
                    finally:
                        print('outer', i)
                return total


            print(f(4))
        "},
    );
}

/// The cleanup of a `finally` runs a `return` of its own and drops it, by a
/// `break`, a `continue` or an exception, and the `return` that waits for
/// the cleanup keeps its value.
#[test]
fn a_dropped_return_leaves_the_value_of_the_outer_one() {
    succeeds_as_cpython(
        "a_dropped_return_leaves_the_value_of_the_outer_one",
        indoc! {"
            def by_break() -> int:
                try:
                    return 1
                finally:
                    while True:
                        try:
                            return 2
                        finally:
                            break


            def by_continue() -> tuple[int, str]:
                try:
                    return (1, 'one')
                finally:
                    for i in range(2):
                        try:
                            return (2, 'two')
                        finally:
                            continue


            def by_exception() -> int | None:
                try:
                    return 1
                finally:
                    try:
                        try:
                            return None
                        finally:
                            raise ValueError('x')
                    except ValueError:
                        pass


            class M:
                def __enter__(self) -> int:
                    return 1

                def __exit__(self, a: object, b: object, c: object) -> bool:
                    return True


            def by_with() -> int:
                try:
                    return 1
                finally:
                    with M():
                        try:
                            return 2
                        finally:
                            raise ValueError('x')


            def deep(n: int) -> str:
                try:
                    try:
                        return 'a' * n
                    finally:
                        for i in range(3):
                            try:
                                try:
                                    if i < 2:
                                        return 'b'
                                finally:
                                    print('deep', i)
                                    while True:
                                        try:
                                            return 'c'
                                        finally:
                                            break
                                    if i < 1:
                                        continue
                                    break
                            finally:
                                print('mid', i)
                finally:
                    print('out')


            def taken() -> int:
                try:
                    return 1
                finally:
                    try:
                        return 2
                    finally:
                        print('taken')


            print(by_break(), by_continue(), by_exception(), by_with(), deep(3), taken())
            a, b = by_continue()
            print(a, b)
        "},
    );
}
