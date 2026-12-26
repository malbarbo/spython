//! `try` with `except` and `else`.

use indoc::{formatdoc, indoc};

use super::doctests::same_as_the_runner;
use super::{declared_locals, run, same_as_cpython, succeeds_as_cpython, unsupported};

/// An `except` takes a class, a tuple of classes or nothing, with a name or
/// without, and the first one that has the class of the exception runs.
#[test]
fn an_except_catches_an_exception_of_its_classes() {
    same_as_cpython(
        "an_except_catches_an_exception_of_its_classes",
        indoc! {"
            class E(ValueError):
                def __init__(self, code: int) -> None:
                    super().__init__('code', code)
                    self.code = code

                def __str__(self) -> str:
                    return f'E{self.code}'


            def f(n: int) -> int:
                if n > 2:
                    raise ValueError('big')
                return n


            try:
                print(f(1))
                print(f(5))
                print('never')
            except ValueError as e:
                print('caught', e, repr(e))
            try:
                print(f(0))
            except (TypeError, ValueError):
                print('never')
            try:
                x = {'a': 1}['b']
            except LookupError as e:
                print(repr(e))
            try:
                print(1 // int('0'))
            except:
                print('bare')
            try:
                raise E(1)
            except (KeyError, IOError):
                print('never')
            except ValueError as v:
                print('value', v)
            except E:
                print('never')
            try:
                raise FileNotFoundError('f')
            except (KeyError, IOError) as e:
                print('os', e)
            try:
                raise E(2)
            except Exception as e:
                print('exception', e)
            try:
                raise E(3)
            except BaseException as e:
                print('base', e)
        "},
    );
}

/// The `else` runs when the body raises nothing, and the handlers of its
/// `try` do not catch its exception.
#[test]
fn the_else_runs_when_the_body_raises_nothing() {
    same_as_cpython(
        "the_else_runs_when_the_body_raises_nothing",
        indoc! {"
            def f(n: int) -> int:
                if n > 2:
                    raise ValueError('big')
                return n


            for n in [1, 5]:
                try:
                    print(f(n))
                except ValueError:
                    print('handler')
                else:
                    print('else')
            try:
                try:
                    f(0)
                except IndexError:
                    print('never')
                else:
                    raise IndexError('from the else')
            except IndexError as e:
                print('outer', e)
            try:
                pass
            except ValueError:
                pass
            else:
                f(9)
        "},
    );
}

/// A `try` goes with `break`, `continue` and `return`, inside another
/// `try` and inside a handler. A handler sees its own exception after an
/// inner `try`.
#[test]
fn a_try_goes_with_the_jumps_and_inside_another() {
    same_as_cpython(
        "a_try_goes_with_the_jumps_and_inside_another",
        indoc! {"
            def first(xs: list[int]) -> int:
                try:
                    return xs[0]
                except IndexError:
                    return -1


            for i in range(4):
                try:
                    if i == 1:
                        continue
                    if i == 3:
                        break
                    raise KeyError(i)
                except KeyError as e:
                    print('loop', e)
            try:
                try:
                    raise KeyError('k')
                except ValueError:
                    print('never')
                print('never')
            except KeyError as k:
                print('outer', k)
            try:
                raise ValueError(9)
            except Exception as e:
                try:
                    raise TypeError('inner')
                except TypeError as t:
                    print(t, e)
                print(e)
            print(first([]), first([4]))
        "},
    );
}

/// An exception of a handler that does not match goes on with the frame
/// of the code of the `try` once, at the line where the body raised it.
#[test]
fn an_except_that_does_not_match_raises_the_exception_again() {
    same_as_cpython(
        "an_except_that_does_not_match_raises_the_exception_again",
        indoc! {"
            def f(n: int) -> int:
                if n > 2:
                    raise ValueError('big')
                return n


            def g(n: int) -> int:
                try:
                    return f(n)
                except KeyError:
                    return -1


            try:
                print(g(1))
                print(
                    g(5))
            except (KeyError, TypeError):
                print('never')
        "},
    );
}

/// A handler of a function and of the module catches what the runtime
/// raises.
#[test]
fn an_except_catches_an_exception_of_the_runtime() {
    same_as_cpython(
        "an_except_catches_an_exception_of_the_runtime",
        indoc! {"
            def at(xs: list[int], i: int) -> int:
                try:
                    return xs[i] // i
                except ZeroDivisionError as e:
                    print(e)
                except IndexError as e:
                    print(e)
                return 0


            print(at([1, 2], 0), at([1, 2], 5), at([1, 2], 1))
            try:
                int('x')
            except ValueError as e:
                print(e)
        "},
    );
}

/// A value of a `try` and of a handler may be a new tuple.
#[test]
fn a_try_returns_a_new_tuple() {
    same_as_cpython(
        "a_try_returns_a_new_tuple",
        indoc! {"
            def pair(n: int) -> tuple[int, str]:
                try:
                    if n > 0:
                        raise ValueError(n)
                    return (n, 'ok')
                except ValueError as e:
                    return (n + 1, str(e))


            a, b = pair(0)
            print(a, b, pair(3))
        "},
    );
}

/// The `repr` of a list, a dataclass or a tuple takes its object out of
/// the objects whose `repr` runs when a `__repr__` of an item raises, so
/// the next `repr` writes it whole.
#[test]
fn a_handler_takes_the_object_whose_repr_raised_out_of_the_reprs() {
    same_as_cpython(
        "a_handler_takes_the_object_whose_repr_raised_out_of_the_reprs",
        indoc! {"
            from dataclasses import dataclass


            class Once:
                def __init__(self) -> None:
                    self.raised = False

                def __repr__(self) -> str:
                    if not self.raised:
                        self.raised = True
                        raise TypeError('once')
                    return 'Once'


            xs = [Once()]
            try:
                print(xs)
            except TypeError as e:
                print(e)
            print(xs)


            @dataclass
            class D:
                o: Once


            d = D(Once())
            try:
                print(d)
            except TypeError as e:
                print(e)
            print(d)

            t = (Once(), 1)
            try:
                print(t)
            except TypeError as e:
                print(e)
            print(t)
        "},
    );
}

/// A `try` takes no local of its own for the objects whose `repr` runs, so
/// the locals of a body do not grow with its `try` statements.
#[test]
fn a_try_takes_no_local_for_the_reprs() {
    let program = |tries: usize| {
        let try_ = indoc! {"
            try:
                n = int(s)
            except ValueError:
                n = 0
        "};
        formatdoc! {"
            from dataclasses import dataclass

            @dataclass
            class P:
                x: int

            s = '1'
            print(repr(P(1)))
            {}",
            try_.repeat(tries),
        }
    };
    assert_eq!(declared_locals(&program(50)), declared_locals(&program(1)));
}

/// A `RecursionError` that a `try` catches gives back the frames, so the
/// recursion reaches the same depth again.
#[test]
fn a_try_catches_a_recursion_error_at_the_limit() {
    same_as_cpython(
        "a_try_catches_a_recursion_error_at_the_limit",
        indoc! {"
            def down(n: int) -> int:
                try:
                    return down(n + 1)
                except RecursionError:
                    return n


            def deep(n: int) -> int:
                return deep(n + 1)


            print(down(1), down(1))
            try:
                deep(0)
            except RecursionError as e:
                print(e)
            print(down(1))
        "},
    );
}

/// No handler catches what stops the program at a limit of spython, which
/// is no exception of CPython.
#[test]
fn an_except_leaves_a_limit_of_spython() {
    let output = super::run(
        "an_except_leaves_a_limit_of_spython",
        indoc! {"
            for n in ['1', '1073741824']:
                try:
                    print(int(n))
                except Exception:
                    print('exception')
                except BaseException:
                    print('base')
                except:
                    print('bare')
        "},
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "1\n");
    assert_eq!(
        String::from_utf8_lossy(&output.stderr).lines().last(),
        Some(
            "spython: the result of int does not fit in an int, which goes from \
             -1073741824 to 1073741823"
        )
    );
}

/// The `print` after a handler of an `OSError` of a write finds the output
/// as the write that failed left it.
#[test]
#[cfg(target_os = "linux")]
fn a_print_after_an_os_error_of_a_write_goes_on() {
    super::writes_as_cpython(
        "a_print_after_an_os_error_of_a_write_goes_on",
        indoc! {"
            def show(n: int) -> None:
                print('x' * n)


            errors: list[str] = []
            for n in [4000, 95, 1, 5000, 10000, 3]:
                try:
                    show(n)
                except OSError as e:
                    errors.append(f'{n}: {e}')
            raise ValueError(' '.join(errors))
        "},
        || std::process::Stdio::from(std::fs::File::create("/dev/full").expect("/dev/full")),
    );
}

#[test]
fn a_try_refuses_these_classes() {
    for class in ["KeyboardInterrupt", "type(ValueError())"] {
        assert_eq!(
            unsupported(&formatdoc! {"
                try:
                    pass
                except {class}:
                    pass
            "}),
            "an except of this class",
            "{class}"
        );
    }
}

/// The name of an `except` loses its value at each exit of the handler, as
/// the `del` of CPython, and a read after it raises `UnboundLocalError` in
/// a function, `NameError` in the module, and the error of a free variable
/// in a closure.
#[test]
fn the_name_of_an_except_loses_its_value_at_each_exit_of_the_handler() {
    same_as_cpython(
        "the_name_of_an_except_loses_its_value_at_each_exit_of_the_handler",
        indoc! {"
            from typing import Callable


            def kept() -> Callable[[], str]:
                try:
                    raise ValueError('kept')
                except ValueError as e:
                    return lambda: str(e)


            def jumps(n: int) -> str:
                e = ValueError('before')
                for i in range(n):
                    try:
                        raise ValueError(i)
                    except ValueError as e:
                        if i == 0:
                            continue
                        break
                return str(e)


            def returns(n: int) -> str:
                e = ValueError('before')
                while True:
                    try:
                        raise ValueError(n)
                    except ValueError as e:
                        if n > 0:
                            return str(e)
                        break
                return str(e)


            def raises() -> str:
                e = ValueError('before')
                try:
                    try:
                        raise ValueError(1)
                    except ValueError as e:
                        raise KeyError(2)
                except KeyError:
                    pass
                return str(e)


            for call in [lambda: jumps(0), lambda: jumps(2), lambda: returns(1),
                         lambda: returns(0), raises, lambda: kept()()]:
                try:
                    print(call())
                except NameError as u:
                    print(u)
            x = ValueError('module')
            for i in range(2):
                try:
                    raise ValueError(i)
                except ValueError as x:
                    if i == 0:
                        continue
                    break
            try:
                print(x)
            except NameError as u:
                print(u)
        "},
    );
}

/// The body of a class reads a global whose `except` left by a `break`,
/// which the checker takes as a name with a value.
#[test]
fn a_class_reads_no_global_of_an_except_that_lost_its_value() {
    same_as_cpython(
        "a_class_reads_no_global_of_an_except_that_lost_its_value",
        indoc! {"
            e = ValueError('a')
            for i in range(1):
                try:
                    raise ValueError('b')
                except ValueError as e:
                    break


            class C:
                y: str = str(e)


            print(C.y)
        "},
    );
}

/// A global of an `except` that loses its value leaves the suggestions of
/// a `NameError`, and comes back after the others when it gets a value
/// again.
#[test]
fn the_name_error_suggests_no_global_of_an_except_that_lost_its_value() {
    for (i, rebinds) in ["", "totb = ValueError('again')"].into_iter().enumerate() {
        same_as_cpython(
            &format!("the_name_error_suggests_no_global_of_an_except_that_lost_its_value_{i}"),
            &formatdoc! {"
                def f() -> int:
                    return tota


                try:
                    raise ValueError(0)
                except ValueError as totb:
                    pass
                totc = 3
                {rebinds}
                print(f())
                tota = 1
            "},
        );
    }
}

/// The `NameError` suggests the local of the `else` before the local of a
/// handler, since CPython compiles the `else` first.
#[test]
fn the_name_error_takes_the_locals_of_the_else_before_the_handlers() {
    same_as_cpython(
        "the_name_error_takes_the_locals_of_the_else_before_the_handlers",
        indoc! {"
            def f(n: int) -> int:
                for i in range(2):
                    try:
                        if i == n:
                            raise ValueError()
                    except ValueError:
                        abd = 1
                    else:
                        abe = 2
                return abc


            print(f(0))
            abc = 3
        "},
    );
}

/// CPython makes no suggestion of the module with 287 globals with a value,
/// and a global of an `except` that lost its value is not one of them.
#[test]
fn the_name_error_counts_no_global_of_an_except_that_lost_its_value() {
    let mut source = String::from("abd = 0\n");
    for i in 1..286 {
        source.push_str(&format!("v{i} = {i}\n"));
    }
    source.push_str(indoc! {"
        try:
            raise ValueError(0)
        except ValueError as w:
            pass
        print(abc)  # ty: ignore[unresolved-reference]
        abc = 1
    "});
    same_as_cpython(
        "the_name_error_counts_no_global_of_an_except_that_lost_its_value",
        &source,
    );
}

/// A bare `raise` in a handler raises its exception again with the
/// traceback that the exception has, and `raise e` adds the frame again,
/// in a function and in the module. After an inner `try` in the handler,
/// the exception is the one of the handler, and in the body of an inner
/// `try` the inner handler catches it.
#[test]
fn a_bare_raise_raises_the_exception_of_the_handler_again() {
    for (name, last) in [
        (
            "a_bare_raise_raises_the_exception_of_the_handler_again",
            "print(again(3))",
        ),
        (
            "raise_e_raises_the_exception_with_the_frame_again",
            "print(named(3))",
        ),
        (
            "a_bare_raise_of_the_module_raises_the_exception_again",
            indoc! {"
                try:
                    f(4)
                except ValueError:
                    try:
                        named(9)
                    except ValueError:
                        pass
                    raise"},
        ),
    ] {
        same_as_cpython(
            name,
            &formatdoc! {"
                def f(n: int) -> int:
                    if n > 2:
                        raise ValueError(n)
                    return n


                def again(n: int) -> int:
                    try:
                        return f(n)
                    except ValueError:
                        print('again')
                        raise


                def named(n: int) -> int:
                    try:
                        return f(n)
                    except ValueError as e:
                        raise e


                def inner(n: int) -> int:
                    try:
                        return f(n)
                    except ValueError:
                        try:
                            raise KeyError('k')
                        except KeyError:
                            print('inner')
                        raise


                def body(n: int) -> int:
                    try:
                        return f(n)
                    except ValueError:
                        try:
                            raise
                        except ValueError as v:
                            print('body', v)
                        return -1


                for call in [again, named, inner, body]:
                    try:
                        print(call(5))
                    except ValueError as e:
                        print('caught', e)
                {last}
            "},
        );
    }
}

/// A bare `raise` outside a handler raises the exception that the
/// handler around it handles, without the frame of its function, or
/// `RuntimeError` without one.
#[test]
fn a_bare_raise_outside_a_handler_raises_the_handled_exception() {
    for (name, source) in [
        ("module", "print('before')\nraise\n"),
        (
            "function",
            indoc! {"
                def f() -> None:
                    raise


                f()
            "},
        ),
        (
            "called",
            indoc! {"
                def f() -> None:
                    print('f')
                    raise


                def g() -> None:
                    f()


                try:
                    int('x')
                except ValueError:
                    g()
            "},
        ),
        (
            "local",
            indoc! {"
                def f() -> None:
                    try:
                        raise
                    except ValueError as e:
                        print('local', e)
                    raise


                try:
                    int('x')
                except ValueError:
                    f()
            "},
        ),
        (
            "caught",
            indoc! {"
                def f() -> None:
                    raise


                for i in range(2):
                    try:
                        try:
                            raise KeyError(i)
                        except KeyError:
                            f()
                    except KeyError as e:
                        print('again', repr(e))
                try:
                    f()
                except RuntimeError as e:
                    print(e)
            "},
        ),
        (
            "nested",
            indoc! {"
                try:
                    int('x')
                except ValueError:
                    def f() -> None:
                        raise
                    try:
                        f()
                    except ValueError as e:
                        print('inside', e)
                    f()
            "},
        ),
    ] {
        same_as_cpython(
            &format!("a_bare_raise_outside_a_handler_raises_the_handled_exception_{name}"),
            source,
        );
    }
}

/// The last line of a traceback has the text of `_safe_string` of CPython
/// when the `str` of the exception raises.
#[test]
fn the_last_line_says_that_the_str_of_the_exception_failed() {
    same_as_cpython(
        "the_last_line_says_that_the_str_of_the_exception_failed",
        indoc! {"
            class E(Exception):
                def __str__(self) -> str:
                    raise ValueError('no str')


            try:
                raise E()
            except E as e:
                print(repr(e))
            raise E()
        "},
    );
}

/// An exception of `spython` that the `str` of an exception raises goes
/// past the `except` of the last line, and ends the program before the
/// traceback of the exception starts.
#[test]
fn a_limit_in_the_str_of_an_exception_ends_the_program() {
    let name = "a_limit_in_the_str_of_an_exception_ends_the_program";
    let output = super::run(
        name,
        indoc! {"
            class E(Exception):
                def __str__(self) -> str:
                    return str(int('1073741824'))


            raise E()
        "},
    );
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        formatdoc! {r#"
            Traceback (most recent call last):
              File "{file}", line 3, in __str__
                return str(int('1073741824'))
                           ~~~^^^^^^^^^^^^^^
            spython: the result of int does not fit in an int, which goes from -1073741824 to 1073741823
        "#,
            file = super::path(name, "py").display()
        }
    );
}

/// The `str` of an exception that ends the program writes to stdout, as in
/// CPython, since the traceback goes to stderr after it.
#[test]
fn the_str_of_an_uncaught_exception_writes_to_stdout() {
    same_as_cpython(
        "the_str_of_an_uncaught_exception_writes_to_stdout",
        indoc! {"
            class E(Exception):
                def __str__(self) -> str:
                    print('in str')
                    return 'x'


            print('before')
            raise E()
        "},
    );
}

/// An exception raised while a handler runs takes the exception of the
/// handler as its context, and the traceback writes the traceback of the
/// context first, as `_PyErr_SetObject` and `TracebackException` of
/// CPython do.
#[test]
fn the_traceback_writes_the_context_of_an_exception_first() {
    for (name, source) in [
        (
            "an_exception_in_a_handler_writes_its_context_first",
            indoc! {"
                def zero() -> int:
                    return 0


                try:
                    print(1 // zero())
                except ZeroDivisionError:
                    print([1][2])
            "},
        ),
        (
            "an_exception_of_a_call_in_nested_handlers_writes_each_context",
            indoc! {"
                def f(n: int) -> int:
                    try:
                        raise ValueError('a')
                    except ValueError:
                        try:
                            raise KeyError('b')
                        except KeyError:
                            return {'x': 1}[str(n)]


                f(3)
            "},
        ),
        (
            "a_raise_of_a_context_takes_it_out_of_the_chain",
            indoc! {"
                saved = ValueError('first')
                try:
                    raise saved
                except ValueError:
                    try:
                        raise KeyError('second')
                    except KeyError:
                        raise saved
            "},
        ),
        (
            "an_exception_that_no_except_takes_keeps_its_context",
            indoc! {"
                try:
                    raise ValueError('a')
                except ValueError:
                    try:
                        raise TypeError('b')
                    except KeyError:
                        pass
            "},
        ),
        (
            "each_frame_of_a_recursion_adds_a_context",
            indoc! {"
                def down(n: int) -> int:
                    try:
                        if n == 0:
                            raise ValueError('bottom')
                        return down(n - 1)
                    except ValueError:
                        raise KeyError(n)


                down(5)
            "},
        ),
        (
            "a_long_chain_of_contexts_writes_every_traceback",
            indoc! {"
                first = ValueError(0)
                prev = first
                for i in range(1, 3000):
                    try:
                        raise ValueError(i)
                    except ValueError as h:
                        try:
                            raise prev
                        except ValueError:
                            pass
                        prev = h
                raise first
            "},
        ),
    ] {
        same_as_cpython(name, source);
    }
}

/// An exception has no context when no handler runs at its raise, or when
/// it is the exception of the handler.
#[test]
fn an_exception_outside_a_handler_has_no_context() {
    for (name, source) in [
        (
            "a_return_break_and_continue_end_the_handling",
            indoc! {"
                def f() -> int:
                    try:
                        raise ValueError('a')
                    except ValueError:
                        return 1


                f()
                for i in range(2):
                    try:
                        raise ValueError('loop')
                    except ValueError:
                        if i == 0:
                            continue
                        break
                raise TypeError('alone')
            "},
        ),
        (
            "a_raise_of_the_handled_exception_has_no_context",
            indoc! {"
                try:
                    raise ValueError('a')
                except ValueError as e:
                    raise e
            "},
        ),
        (
            "a_bare_raise_has_no_context",
            indoc! {"
                def g() -> None:
                    raise ValueError('deep')


                try:
                    raise KeyError('k')
                except KeyError:
                    try:
                        g()
                    except ValueError:
                        pass
                    raise
            "},
        ),
        (
            "a_handler_of_the_caller_ends_the_handling",
            indoc! {"
                def f() -> None:
                    try:
                        raise ValueError('a')
                    except ValueError:
                        raise KeyError('b')


                try:
                    f()
                except KeyError:
                    pass
                try:
                    raise ValueError('c')
                except KeyError:
                    pass
            "},
        ),
    ] {
        same_as_cpython(name, source);
    }
}

/// A bare `raise` in an example of a doctest raises the exception that
/// the handler around the call handles.
#[test]
fn a_doctest_of_a_bare_raise_compares_the_last_line() {
    same_as_the_runner(
        "a_doctest_of_a_bare_raise_compares_the_last_line",
        indoc! {"
            def again() -> None:
                raise


            def f(s: str) -> int:
                '''
                >>> f('x')
                Traceback (most recent call last):
                ValueError: invalid literal for int() with base 10: 'x'
                >>> again()
                Traceback (most recent call last):
                RuntimeError: No active exception to reraise
                >>> f('1')
                1
                '''
                try:
                    return int(s)
                except ValueError:
                    again()
                    return 0
        "},
    );
}

#[test]
fn an_except_reads_each_class_before_the_first_test() {
    same_as_cpython(
        "an_except_reads_each_class_before_the_first_test",
        indoc! {"
            def f() -> None:
                try:
                    raise ValueError('q')
                except (ValueError, A) as e:
                    print('caught', e)


            try:
                f()
            except NameError as e:
                print(e)


            class A(Exception):
                pass


            f()
        "},
    );
}

/// The `except` reads a class without a value, whose `NameError` would take
/// the place of the limit.
#[test]
fn a_limit_passes_an_except_whose_class_has_no_value() {
    let output = run(
        "a_limit_passes_an_except_whose_class_has_no_value",
        indoc! {"
            def f(n: int) -> None:
                try:
                    print(n * n)
                except E:
                    print('e')
            try:
                f(100000)
            except NameError:
                print('caught')
            class E(Exception):
                pass
        "},
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(String::from_utf8_lossy(&output.stdout), "", "stdout");
    assert!(stderr.contains("does not fit in an int"), "{stderr}");
    assert!(!stderr.contains("NameError"), "{stderr}");
    assert_eq!(output.status.code(), Some(1), "exit code");
}

/// `except*` would give a group, which the compiler does not have.
#[test]
fn an_except_star_is_refused() {
    for (arm, finally) in [
        ("except* ValueError:", ""),
        ("except* ValueError as e:", ""),
        ("except* ValueError:", "finally:\n    pass\n"),
    ] {
        let source = format!("try:\n    raise ValueError('x')\n{arm}\n    pass\n{finally}");
        assert_eq!(unsupported(&source), "except*", "{source}");
    }
}

/// `except ()` catches nothing, and the arms after it still catch.
#[test]
fn an_except_of_an_empty_tuple_catches_nothing() {
    succeeds_as_cpython(
        "an_except_of_an_empty_tuple_catches_nothing",
        indoc! {"
            def f(n: int) -> int:
                try:
                    return 1 // n
                except ():
                    return 0


            def g(n: int) -> int:
                try:
                    return 1 // n
                except () as e:
                    print(e)
                    return 0
                except ZeroDivisionError as z:
                    print(z)
                    return 5


            def h() -> None:
                try:
                    print('body')
                except ():
                    print('no')
                else:
                    print('else')
                finally:
                    print('finally')


            print(f(1), g(0), g(1))
            h()
            try:
                f(0)
            except ZeroDivisionError as e:
                print(e)
            try:
                print(1)
            except () as e:
                print(2)
        "},
    );
}
