//! An exception as a value, and a class of exception of the program.

use indoc::indoc;

use super::same_as_cpython;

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
