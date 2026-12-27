//! The imports with dots before the name.

use indoc::indoc;

use crate::{same_as_cpython_files, unsupported_files};

#[test]
fn a_relative_import_in_each_form() {
    same_as_cpython_files(
        "a_relative_import_in_each_form",
        &[
            (
                "main.py",
                indoc! {"
        print('main')
        import p, p.q.deep
        from p.q import w, deep
        from p import y as why
        print(p.f(), p.b.K, w(), deep.r(), why.g(), p.C(1), p.math.sqrt(2), p.sq(3))
        print(type(p.C(2)), p.q.deep.up.K)
        raise p.E('x')
    "},
            ),
            (
                "p/__init__.py",
                indoc! {"
        print('p')
        from . import b, y as y2
        from .y import g as f, C, E
        from .math import sqrt as sq
        from . import math
    "},
            ),
            (
                "p/b.py",
                indoc! {"
        print('b')
        K = 'k'
    "},
            ),
            (
                "p/math.py",
                indoc! {"
        print('pmath')
        def sqrt(x: int) -> str:
            return f'mine {x}'
    "},
            ),
            (
                "p/y.py",
                indoc! {"
        print('y')
        from dataclasses import dataclass
        from math import sqrt
        from .b import K
        from . import b as bb
        @dataclass
        class C:
            n: int
        class E(Exception):
            pass
        def g() -> str:
            return K + bb.K + str(sqrt(4))
    "},
            ),
            (
                "p/q/__init__.py",
                indoc! {"
        print('q')
        from ..y import g as w
        from .. import b
        from . import deep
    "},
            ),
            (
                "p/q/deep.py",
                indoc! {"
        print('deep')
        from .. import f, b as up
        from ..b import K
        from . import b as bq
        def r() -> str:
            return f() + K + up.K + bq.K
    "},
            ),
        ],
    );
}

#[test]
fn a_relative_import_is_not_of_the_library() {
    same_as_cpython_files(
        "a_relative_import_is_not_of_the_library",
        &[
            (
                "main.py",
                indoc! {"
        import p.a
        print(p.a.f([1]))
    "},
            ),
            ("p/__init__.py", ""),
            (
                "p/typing.py",
                indoc! {"
        def cast(x: int) -> int:
            return x + 1
        class Final:
            pass
        class Protocol:
            pass
    "},
            ),
            (
                "p/enum.py",
                indoc! {"
        class Enum:
            pass
    "},
            ),
            (
                "p/dataclasses.py",
                indoc! {"
        def dataclass(x: int) -> int:
            return x
        def replace(x: int) -> int:
            return x
    "},
            ),
            (
                "p/a.py",
                indoc! {"
        from .typing import Final, cast, Protocol
        from .enum import Enum
        from .dataclasses import dataclass, replace
        from typing import List
        from . import enum, typing
        class A(Enum):
            X = 1
        class B(Protocol):
            Y = 2
        def f(x: List[int]) -> int:
            print(A.X, A().X, cast(1), typing.cast(2), B().Y, replace(2), type(Final()))
            return dataclass(x[0])
    "},
            ),
        ],
    );
}

#[test]
fn a_relative_import_of_names_that_a_module_imports() {
    same_as_cpython_files(
        "a_relative_import_of_names_that_a_module_imports",
        &[
            (
                "main.py",
                indoc! {"
        from p import T, h, v
        import p
        def k(x: T) -> int:
            return x
        print(h(1), v, k(2), p.h(2))
    "},
            ),
            ("p/__init__.py", "from .m import T, h, v\n"),
            ("p/m.py", "from .q.n import T, h, v\n"),
            ("p/q/__init__.py", ""),
            (
                "p/q/n.py",
                indoc! {"
        T = int
        v = [1]
        def h(x: T) -> int:
            return x + len(v)
    "},
            ),
        ],
    );
}

#[test]
fn a_relative_import_binds_the_module_in_its_package() {
    same_as_cpython_files(
        "a_relative_import_binds_the_module_in_its_package",
        &[
            (
                "main.py",
                indoc! {"
        import p
        print(p.k(p.y.C(3)), p.y.K)
    "},
            ),
            (
                "p/__init__.py",
                indoc! {"
        from .y import K as J
        print(J, y.K, y.g())
        def k(c: y.C) -> int:
            return c.n + y.K
    "},
            ),
            (
                "p/y.py",
                indoc! {"
        K = 1
        class C:
            def __init__(self, n: int) -> None:
                self.n = n
        def g() -> int:
            return 5
    "},
            ),
        ],
    );
}

#[test]
fn a_read_before_a_relative_import_raises_name_error() {
    same_as_cpython_files(
        "a_read_before_a_relative_import_raises_name_error",
        &[
            ("main.py", "import p\n"),
            (
                "p/__init__.py",
                indoc! {"
        def show() -> None:
            print(y.K)
        try:
            show()
        except NameError as e:
            print(e)
        from .y import K
        show()
    "},
            ),
            ("p/y.py", "K = 1\n"),
        ],
    );
}

#[test]
fn a_module_imports_itself_with_a_relative_import() {
    same_as_cpython_files(
        "a_module_imports_itself_with_a_relative_import",
        &[
            (
                "main.py",
                indoc! {"
        import p.x
        p.x.s()
    "},
            ),
            ("p/__init__.py", ""),
            (
                "p/x.py",
                indoc! {"
        from . import x as me
        n = 1
        def s() -> None:
            print(me.n, __name__)
        s()
        me.s()
    "},
            ),
        ],
    );
}

#[test]
fn a_relative_import_in_a_cycle_takes_the_module() {
    same_as_cpython_files(
        "a_relative_import_in_a_cycle_takes_the_module",
        &[
            (
                "main.py",
                indoc! {"
        import p.x
        print(p.x.y.s())
    "},
            ),
            ("p/__init__.py", ""),
            (
                "p/x.py",
                indoc! {"
        from . import y
        h = 1
    "},
            ),
            (
                "p/y.py",
                indoc! {"
        from . import x
        def s() -> int:
            return x.h
    "},
            ),
        ],
    );
}

#[test]
fn the_import_error_of_a_relative_import_from_a_package() {
    same_as_cpython_files(
        "the_import_error_of_a_relative_import_from_a_package",
        &[
            ("main.py", "import p\n"),
            (
                "p/__init__.py",
                indoc! {"
        from . import x
        def f() -> int:
            return 1
    "},
            ),
            ("p/x.py", "from . import f\n"),
        ],
    );
}

#[test]
fn the_import_error_of_a_relative_import_from_a_module() {
    same_as_cpython_files(
        "the_import_error_of_a_relative_import_from_a_module",
        &[
            ("main.py", "import p.x\n"),
            ("p/__init__.py", ""),
            (
                "p/x.py",
                indoc! {"
        from .y import g
        h = 1
    "},
            ),
            (
                "p/y.py",
                indoc! {"
        from .x import h
        def g() -> int:
            return h
    "},
            ),
        ],
    );
}

#[test]
fn the_traceback_of_a_relative_import() {
    same_as_cpython_files(
        "the_traceback_of_a_relative_import",
        &[
            ("main.py", "import p\n"),
            (
                "p/__init__.py",
                indoc! {"
        from .q import (
            x, y)
    "},
            ),
            ("p/q/__init__.py", ""),
            ("p/q/y.py", ""),
            (
                "p/q/x.py",
                indoc! {"
        from ..z import k
        print(k(0))
    "},
            ),
            (
                "p/z.py",
                indoc! {"
        def k(n: int) -> int:
            return 1 // n
    "},
            ),
        ],
    );
}

#[test]
fn a_relative_import_takes_frames_of_the_limit_of_the_recursion() {
    same_as_cpython_files(
        "a_relative_import_takes_frames_of_the_limit_of_the_recursion",
        &[
            (
                "main.py",
                indoc! {"
        def f(n: int) -> None:
            if n > 0:
                f(n - 1)
        import p
    "},
            ),
            (
                "p/__init__.py",
                indoc! {"
        from .q import x
        print(x.depth())
    "},
            ),
            ("p/q/__init__.py", "from . import x\n"),
            (
                "p/q/x.py",
                indoc! {"
        def rec(n: int) -> int:
            try:
                return rec(n + 1)
            except RecursionError:
                return n
        D = rec(0)
        def depth() -> int:
            return D
    "},
            ),
        ],
    );
}

#[test]
fn a_relative_import_that_the_compiler_refuses() {
    let cases = [
        ("from .x import *\n", "an import of every name"),
        ("from .x import x\n", "a name of two imports"),
        ("from .d import y\n", "an import of a namespace package"),
    ];
    for (i, (package, what)) in cases.iter().enumerate() {
        let files = [
            ("main.py", "import p\n"),
            ("p/__init__.py", *package),
            ("p/x.py", "x = 1\n"),
            ("p/d/y.py", "y = 1\n"),
        ];
        let name = format!("relative_refused_{i}");
        assert_eq!(unsupported_files(&name, &files), *what);
    }
}
