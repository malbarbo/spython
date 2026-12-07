//! The private names, as `__x`, which CPython changes in a class.

use indoc::indoc;

use crate::{same_as_cpython, unsupported_at};

#[test]
fn a_private_name_in_a_class_is_refused() {
    let refused = "a private name in a class".to_owned();
    // CPython reads `_C__x`, and gives 2.
    let global = indoc! {"
        __x = 1
        _C__x = 2


        class C:
            def f(self) -> int:
                return __x


        print(C().f())
    "};
    assert_eq!(unsupported_at(global), (refused.clone(), "__x"));
    let function = indoc! {"
        def __f() -> int:
            return 1


        class C:
            x: int = __f()


        print(C.x)
    "};
    assert_eq!(unsupported_at(function), (refused.clone(), "__f"));
    let parameter = indoc! {"
        class C:
            def f(self, __a: int) -> int:
                return 1


        print(C().f(1))
    "};
    assert_eq!(unsupported_at(parameter), (refused.clone(), "__a"));
    // CPython binds `_C__m`.
    let import = indoc! {"
        class C:
            def f(self) -> float:
                import math as __m
                return 1.0


        print(C().f())
    "};
    assert_eq!(unsupported_at(import), (refused.clone(), "__m"));
    let keyword = indoc! {"
        def f(**kw: int) -> None:
            print(kw)


        class C:
            def f(self) -> None:
                f(__k=1)


        C().f()
    "};
    assert_eq!(unsupported_at(keyword), (refused, "__k"));
}

#[test]
fn a_private_name_outside_a_class_keeps_its_name() {
    same_as_cpython(
        "private_outside",
        indoc! {"
            __x = 1


            class __C:
                __k = 3

                def __g(self) -> int:
                    return 2

                def f(self) -> int:
                    return self.__g() + self.__k


            class D(__C):
                pass


            def f(**kw: int) -> None:
                print(kw)


            print(__x, __C().f(), D().f())
            f(__k=1)
        "},
    );
}
