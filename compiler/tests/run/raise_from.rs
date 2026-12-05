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
