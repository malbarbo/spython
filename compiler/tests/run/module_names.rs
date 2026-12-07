//! The names that CPython gives every module, as `__name__`.

use indoc::indoc;

use crate::{same_as_cpython, unsupported_at};

#[test]
fn a_module_that_binds_a_name_of_every_module_is_refused() {
    let refused = "an assignment to this name of a module".to_owned();
    // CPython writes `x.C` in the `repr` of an object of a class `C`.
    let assigned = "__name__ = 'x'\n";
    assert_eq!(unsupported_at(assigned), (refused.clone(), "__name__"));
    let annotated = "__doc__: str = 'x'\n";
    assert_eq!(unsupported_at(annotated), (refused.clone(), "__doc__"));
    let import = "import math as __spec__\n";
    assert_eq!(unsupported_at(import), (refused.clone(), "__spec__"));
    let target = indoc! {"
        for __package__ in ['x']:
            print(1)
    "};
    assert_eq!(unsupported_at(target), (refused.clone(), "__package__"));
    let function = indoc! {"
        def __getattr__(name: str) -> int:
            return 1
    "};
    assert_eq!(unsupported_at(function), (refused.clone(), "__getattr__"));
    let default = indoc! {"
        def f(x: str = (__file__ := 'x')) -> str:
            return x
    "};
    assert_eq!(unsupported_at(default), (refused.clone(), "__file__"));
    let handler = indoc! {"
        try:
            print(1)
        except ValueError as __dir__:
            pass
    "};
    assert_eq!(unsupported_at(handler), (refused.clone(), "__dir__"));
    let global = indoc! {"
        def f() -> None:
            global __name__
            __name__ = 'x'


        f()
    "};
    assert_eq!(unsupported_at(global), (refused, "__name__"));
}

#[test]
fn another_dunder_name_is_a_variable() {
    same_as_cpython(
        "module_dunder_variable",
        indoc! {"
            __all__ = ['f']
            __version__ = '1.0'


            def f(__doc__: str) -> str:
                __name__ = __doc__ + '!'
                return __name__


            print(__all__, __version__, f('a'))
        "},
    );
}

#[test]
fn the_name_of_the_main_module_is_main() {
    same_as_cpython(
        "name_of_the_main_module",
        indoc! {"
            class C:
                name: str = __name__

                def f(self) -> str:
                    return __name__


            def f(n: str = __name__) -> str:
                def g() -> str:
                    return __name__ + n

                return g()


            def local() -> str:
                __name__ = 'a'
                print([__name__ for __name__ in ['b']])
                return (lambda: __name__)()


            print(__name__, [__name__ for _ in range(2)], f'{__name__!r}', len(__name__))
            print(C.name, C().f(), f(), local(), C.__module__ == __name__)
            if __name__ == '__main__':
                print('main')
        "},
    );
}
