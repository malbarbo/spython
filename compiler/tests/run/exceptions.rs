//! An exception as a value, and a class of exception of the program.

use indoc::indoc;

use super::{same_as_cpython, unsupported};

/// A builtin class of exception is a type that a parameter, a list and
/// `isinstance` take.
#[test]
fn a_builtin_exception_class_is_a_type() {
    same_as_cpython(
        "a_builtin_exception_class_is_a_type",
        indoc! {"
            def lookup(e: Exception) -> bool:
                return isinstance(e, LookupError)


            def count(es: list[Exception]) -> int:
                return len(es)


            es: list[LookupError] = []
            print(count([]), len(es))
        "},
    );
}

/// A call of a builtin class of exception makes an exception with any
/// argument by place, which `isinstance` tests and `print` writes.
#[test]
fn a_call_of_a_builtin_exception_class_makes_an_exception() {
    same_as_cpython(
        "a_call_of_a_builtin_exception_class_makes_an_exception",
        indoc! {"
            def lookup(e: Exception) -> bool:
                return isinstance(e, LookupError)


            e = IndexError('x')
            print(lookup(e), lookup(ValueError()), isinstance(e, IndexError))
            print(ValueError('a'), ValueError(), repr(TypeError('b')))
            xs = ['c', 'd']
            print(TypeError(*xs[:1]), IOError('a'), isinstance(IOError(), OSError))
            es: list[Exception] = [e, ValueError('a')]
            print(len(es), isinstance(es[1], ValueError), isinstance(es[0], ValueError))
            print(isinstance(ValueError(1, 2.5, None), Exception))
        "},
    );
}

/// CPython makes a subclass of `OSError` from two arguments or more, and
/// an exception of the builtins takes no argument by name.
#[test]
fn a_call_of_an_exception_class_refuses_these_arguments() {
    assert_eq!(
        unsupported("e = NameError('a', name='x')\n"),
        "an exception with an argument by name"
    );
    for call in [
        "OSError(2, 'a')",
        "FileNotFoundError(2, 'a')",
        "OSError(*[2])",
    ] {
        assert_eq!(
            unsupported(&format!("e = {call}\n")),
            "an OSError with more than one argument"
        );
    }
}

/// `str` and `repr` of an exception write its arguments as CPython does,
/// the one argument alone and the tuple of more than one.
#[test]
fn an_exception_writes_each_argument() {
    same_as_cpython(
        "an_exception_writes_each_argument",
        indoc! {"
            print(ValueError(), ValueError('a'), ValueError(1), ValueError(1, 'a', None))
            print(repr(ValueError()), repr(ValueError('a')), repr(ValueError(1.5)))
            print(repr(ValueError(1, 'a', None)), repr(ValueError((1, 2))))
            print(ValueError((1, 2)), ValueError([1, 'x']), ValueError(''))
            print([ValueError('x'), TypeError(2, 3)])
        "},
    );
}

/// The `str` of an exception converts any argument once a program creates
/// one exception with an argument that is not a `str`, wherever it does.
#[test]
fn an_exception_writes_its_arguments_in_any_program() {
    for (name, source) in [
        (
            "only_str_arguments",
            "print(ValueError('a'), ValueError())\n",
        ),
        ("two_str_arguments", "print(ValueError('a', 'b'))\n"),
        ("unpacked_arguments", "print(ValueError(*['a', 'b']))\n"),
        (
            "an_int_argument_in_a_function",
            indoc! {"
                def error(x: int) -> ValueError:
                    return ValueError(x)

                print(ValueError('a'), error(3))
            "},
        ),
    ] {
        same_as_cpython(name, source);
    }
}
