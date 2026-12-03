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
