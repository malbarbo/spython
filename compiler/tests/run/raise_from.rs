//! `raise ... from ...` and the cause in the traceback.

use indoc::indoc;

use super::doctests::same_as_the_runner;
use super::same_as_cpython;

#[test]
fn a_raise_from_an_exception_writes_the_cause_first() {
    same_as_cpython(
        "a_raise_from_an_exception_writes_the_cause_first",
        indoc! {"
            def parse(s: str) -> int:
                try:
                    return int(s)
                except ValueError as e:
                    raise KeyError(s) from e


            try:
                parse('x')
            except KeyError as e:
                print('caught', repr(e))
            parse('y')
        "},
    );
}

#[test]
fn a_raise_from_none_leaves_the_context_out() {
    same_as_cpython(
        "a_raise_from_none_leaves_the_context_out",
        indoc! {"
            try:
                int('x')
            except ValueError:
                raise KeyError('k') from None
        "},
    );
}

/// A class as the cause is created after the raised exception, and a cause
/// that the program never raised has no traceback, so CPython writes only
/// its last line.
#[test]
fn a_cause_that_was_never_raised_writes_its_last_line() {
    for (name, raise) in [
        ("class", "raise KeyError('k') from ValueError"),
        ("object", "raise ValueError from KeyError('k')"),
    ] {
        same_as_cpython(
            &format!("a_cause_that_was_never_raised_writes_its_last_line_{name}"),
            &format!("print('before')\n{raise}\n"),
        );
    }
}

#[test]
fn a_cause_may_be_a_variable_that_holds_none() {
    for (name, value) in [("none", "None"), ("exception", "ValueError('v')")] {
        same_as_cpython(
            &format!("a_cause_may_be_a_variable_that_holds_none_{name}"),
            &format!(
                indoc! {"
                    def f(cause: BaseException | None) -> None:
                        try:
                            int('x')
                        except ValueError:
                            raise KeyError('k') from cause


                    f({})
                "},
                value
            ),
        );
    }
}

#[test]
fn a_cause_may_be_a_class_value() {
    same_as_cpython(
        "a_cause_may_be_a_class_value",
        indoc! {"
            class Mine(Exception):
                pass


            def f(c: type[Exception]) -> None:
                raise KeyError('k') from c


            for c in [ValueError, Mine]:
                try:
                    f(c)
                except KeyError as e:
                    print('caught', repr(e))
            f(Mine)
        "},
    );
}

/// `do_raise` of CPython evaluates the operand and the cause, and then
/// creates the object of each class.
#[test]
fn a_raise_from_evaluates_both_before_it_creates_them() {
    same_as_cpython(
        "a_raise_from_evaluates_both_before_it_creates_them",
        indoc! {"
            class A(Exception):
                def __init__(self) -> None:
                    print('init A')
                    super().__init__('a')


            class B(Exception):
                def __init__(self) -> None:
                    print('init B')
                    super().__init__('b')


            def g() -> type[B]:
                print('g')
                return B


            def h() -> type[A]:
                print('h')
                return A


            try:
                raise A from g()
            except A as e:
                print('caught', repr(e))
            try:
                raise h()() from g()
            except A as e:
                print('caught', repr(e))
            raise h() from g()
        "},
    );
}

/// CPython writes an exception of the chain once, so an exception that is
/// its own cause, or the cause of its cause, ends the chain.
#[test]
fn a_cause_already_in_the_chain_ends_it() {
    for (name, body) in [
        (
            "itself",
            indoc! {"
                e = ValueError('v')
                raise e from e
            "},
        ),
        (
            "cycle",
            indoc! {"
                a = ValueError('a')
                try:
                    raise a
                except ValueError:
                    try:
                        raise KeyError('k') from a
                    except KeyError as k:
                        raise a from k
            "},
        ),
    ] {
        same_as_cpython(
            &format!("a_cause_already_in_the_chain_ends_it_{name}"),
            body,
        );
    }
}

/// The cause of an exception goes on to its own context.
#[test]
fn a_cause_writes_its_own_context() {
    same_as_cpython(
        "a_cause_writes_its_own_context",
        indoc! {"
            def f() -> None:
                try:
                    int('x')
                except ValueError:
                    raise KeyError('k')


            try:
                f()
            except KeyError as e:
                raise RuntimeError('r') from e
        "},
    );
}

/// A union of two classes of exceptions holds an object of their common
/// class.
#[test]
fn a_cause_may_be_a_union_of_classes() {
    same_as_cpython(
        "a_cause_may_be_a_union_of_classes",
        indoc! {"
            class A(Exception):
                pass


            class B(Exception):
                pass


            def f(c: A | B) -> None:
                raise KeyError('k') from c


            f(B('b'))
        "},
    );
}

/// A doctest compares the last line, which the cause leaves as it is.
#[test]
fn a_doctest_of_a_raise_from_compares_the_last_line() {
    same_as_the_runner(
        "a_doctest_of_a_raise_from_compares_the_last_line",
        indoc! {"
            def f(s: str) -> int:
                '''
                >>> f('x')
                Traceback (most recent call last):
                KeyError: 'x'
                >>> f('y')
                '''
                try:
                    return int(s)
                except ValueError as e:
                    raise KeyError(s) from e
        "},
    );
}

#[test]
fn the_links_of_an_exception_read_as_in_cpython() {
    same_as_cpython(
        "the_links_of_an_exception_read_as_in_cpython",
        indoc! {"
            class A(Exception):
                pass


            class B(Exception):
                pass


            def show(e: BaseException) -> None:
                print(repr(e), repr(e.__cause__), repr(e.__context__), e.__suppress_context__)


            show(ValueError('new'))
            try:
                try:
                    int('x')
                except ValueError:
                    raise KeyError('k')
            except KeyError as e:
                show(e)
                context = e.__context__
                if context is not None:
                    show(context)
            try:
                try:
                    int('x')
                except ValueError as v:
                    raise KeyError('k') from v
            except KeyError as e:
                show(e)
                print(e.__cause__ is e.__context__)
            try:
                try:
                    int('x')
                except ValueError:
                    raise KeyError('k') from None
            except KeyError as e:
                show(e)
            for i in range(2):
                try:
                    try:
                        raise ValueError('v')
                    except ValueError as v:
                        if i == 0:
                            raise A('a') from v
                        raise B('b')
                except (A, B) as e:
                    show(e)
        "},
    );
}

/// Every exception has its context, so a program that reads only the
/// context needs no field of the cause.
#[test]
fn a_program_reads_the_context_alone() {
    same_as_cpython(
        "a_program_reads_the_context_alone",
        indoc! {"
            try:
                try:
                    raise KeyError('a')
                except KeyError:
                    int('x')
            except ValueError as e:
                print(repr(e.__context__))
                int('y')
        "},
    );
}

/// A program that never sets a cause reads `None` and `False`.
#[test]
fn a_program_reads_the_cause_and_the_flag_alone() {
    same_as_cpython(
        "a_program_reads_the_cause_and_the_flag_alone",
        indoc! {"
            try:
                try:
                    raise KeyError('a')
                except KeyError:
                    int('x')
            except ValueError as e:
                print(repr(e.__cause__), e.__suppress_context__)
                int('y')
        "},
    );
}

/// An assignment to `__cause__` sets the flag of `__suppress_context__`
/// too, as `PyException_SetCause` of CPython does.
#[test]
fn an_assignment_to_the_cause_sets_the_flag() {
    for (name, assign) in [
        ("none", "e.__cause__ = None"),
        ("other", "e.__cause__ = ValueError('other')"),
        (
            "unset",
            "e.__cause__ = ValueError('other')\n    e.__suppress_context__ = False",
        ),
    ] {
        same_as_cpython(
            &format!("an_assignment_to_the_cause_sets_the_flag_{name}"),
            &format!(
                indoc! {"
                    def show(e: BaseException) -> None:
                        print(repr(e.__cause__), repr(e.__context__), e.__suppress_context__)


                    try:
                        int('x')
                    except ValueError:
                        e = KeyError('k')
                        {}
                        show(e)
                        raise e
                "},
                assign
            ),
        );
    }
}

/// The flag of `__suppress_context__` brings the context back after a
/// `raise ... from None`.
#[test]
fn an_assignment_to_the_flag_brings_the_context_back() {
    same_as_cpython(
        "an_assignment_to_the_flag_brings_the_context_back",
        indoc! {"
            try:
                try:
                    int('x')
                except ValueError:
                    raise KeyError('k') from None
            except KeyError as e:
                print(e.__suppress_context__)
                e.__suppress_context__ = False
                raise
        "},
    );
}

/// A cause already in the chain ends it, and the context goes on when the
/// flag says so.
#[test]
fn a_cause_in_the_chain_lets_the_context_go_on() {
    same_as_cpython(
        "a_cause_in_the_chain_lets_the_context_go_on",
        indoc! {"
            try:
                int('x')
            except ValueError:
                e = KeyError('k')
                e.__cause__ = e
                e.__suppress_context__ = False
                raise e
        "},
    );
}

/// The value of an assignment runs before the exception, as in CPython.
#[test]
fn an_assignment_to_a_link_runs_the_value_first() {
    same_as_cpython(
        "an_assignment_to_a_link_runs_the_value_first",
        indoc! {"
            def exception() -> KeyError:
                print('exception')
                return KeyError('k')


            def cause() -> ValueError:
                print('cause')
                return ValueError('v')


            def flag() -> bool:
                print('flag')
                return True


            exception().__cause__ = cause()
            exception().__suppress_context__ = flag()
        "},
    );
}

/// A context written by hand that the program never raised has no
/// traceback, so CPython writes only its last line.
#[test]
fn a_context_written_by_hand_writes_its_last_line() {
    same_as_cpython(
        "a_context_written_by_hand_writes_its_last_line",
        indoc! {"
            e = KeyError('k')
            e.__context__ = ValueError('v')
            print(repr(e.__context__), e.__suppress_context__)
            raise e
        "},
    );
}

/// A raise in a handler whose exception is in a cycle of contexts walks
/// the chain and stops, as `_PyErr_SetObject` of CPython does.
#[test]
fn a_raise_stops_at_a_cycle_of_contexts() {
    for (name, cycle) in [
        ("two", "a.__context__ = b\nb.__context__ = a"),
        ("one", "a.__context__ = a"),
        (
            "three",
            "c = OSError('c')\na.__context__ = b\nb.__context__ = c\nc.__context__ = a",
        ),
    ] {
        same_as_cpython(
            &format!("a_raise_stops_at_a_cycle_of_contexts_{name}"),
            &format!(
                indoc! {"
                    a = ValueError('a')
                    b = KeyError('b')
                    {}
                    try:
                        raise a
                    except ValueError:
                        raise IndexError('i')
                "},
                cycle
            ),
        );
    }
}

#[test]
fn a_cause_may_assign_a_name() {
    same_as_cpython(
        "a_cause_may_assign_a_name",
        indoc! {"
            def f() -> None:
                def show() -> None:
                    print(repr(c))

                try:
                    raise ValueError('v') from (c := KeyError('k'))
                except ValueError as e:
                    print(repr(e.__cause__))
                    show()


            f()
        "},
    );
}

#[test]
fn a_lambda_in_a_cause_checks_the_name_it_captures() {
    same_as_cpython(
        "a_lambda_in_a_cause_checks_the_name_it_captures",
        indoc! {"
            def f() -> None:
                try:
                    raise ValueError() from KeyError((lambda: k)())
                except ValueError as e:
                    print(repr(e.__cause__))
                k = 1


            f()
        "},
    );
}

#[test]
fn a_raise_of_a_class_without_a_value_raises_name_error() {
    same_as_cpython(
        "a_raise_of_a_class_without_a_value_raises_name_error",
        indoc! {"
            def g() -> ValueError:
                print('g')
                return ValueError('x')


            def f(k: int) -> None:
                if k == 0:
                    raise A
                elif k == 1:
                    raise A from g()
                raise g() from A


            def each() -> None:
                for k in range(3):
                    try:
                        f(k)
                    except Exception as e:
                        print(repr(e), repr(e.__cause__))


            each()


            class A(Exception):
                pass


            each()
            f(1)
        "},
    );
}
