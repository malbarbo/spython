//! The imports in a function.

use indoc::indoc;

use crate::{same_as_cpython_314_files, same_as_cpython_files, unsupported_files};

#[test]
fn an_import_in_a_function_in_each_form() {
    same_as_cpython_files(
        "an_import_in_a_function_in_each_form",
        &[
            (
                "main.py",
                indoc! {"
        print('main')
        def f(n: int) -> str:
            import m
            import m as k, p.q
            from m import g, C, x, T, xs as ys, E
            from p import q as qq, r
            from p.q import h
            import math
            from math import sqrt, pi as PI
            c = C(n)
            xs = [m.g(i) + k.g(i) for i in range(2)]
            try:
                raise E('boom')
            except (E, m.E) as e:
                print('E', e, repr(e))
            return f'{m.x} {k.x} {g(n)} {c} {c.n} {x + 1} {ys} {p.q.h()} {qq.h()} {r.z} {h()} {math.sqrt(4)} {sqrt(9)} {PI} {math.pi} {xs} {isinstance(c, C)} {type(c)} {C.__name__}'
        print('before')
        print(f(1))
        print(f(2))
        def w() -> None:
            from m import E
            raise E('last')
        w()
    "},
            ),
            (
                "m.py",
                indoc! {"
        print('m')
        from dataclasses import dataclass
        x = 10
        xs = [1, 2]
        T = int | str
        @dataclass
        class C:
            n: int
        class E(Exception):
            pass
        def g(n: int) -> int:
            return n + x
    "},
            ),
            ("p/__init__.py", "print('p')\n"),
            (
                "p/q.py",
                indoc! {"
        print('q')
        def h() -> str:
            return 'h'
    "},
            ),
            (
                "p/r.py",
                indoc! {"
        print('r')
        z = 5
    "},
            ),
        ],
    );
}

#[test]
fn an_import_in_a_method() {
    same_as_cpython_files(
        "an_import_in_a_method",
        &[
            (
                "main.py",
                indoc! {"
        class A:
            def run(self) -> int:
                import m
                from m import g
                return m.x + g(2)
            @staticmethod
            def s() -> int:
                from m import x
                return x
            @classmethod
            def c(cls) -> int:
                from m import x
                return x
            @property
            def p(self) -> int:
                from m import x
                return x
        print(A().run(), A.s(), A.c(), A().p)
    "},
            ),
            (
                "m.py",
                indoc! {"
        x = 1
        def g(n: int) -> int:
            return n
    "},
            ),
        ],
    );
}

#[test]
fn a_relative_import_in_a_function() {
    same_as_cpython_files(
        "a_relative_import_in_a_function",
        &[
            (
                "main.py",
                indoc! {"
        import p, p.x
        print(p.f(), p.x.k())
    "},
            ),
            (
                "p/__init__.py",
                indoc! {"
        def f() -> int:
            from .x import v
            from . import x
            return v + x.v
    "},
            ),
            (
                "p/x.py",
                indoc! {"
        v = 1
        def k() -> int:
            from . import f
            from .y import z
            return f() + z
    "},
            ),
            ("p/y.py", "z = 3\n"),
        ],
    );
}

#[test]
fn an_import_in_a_function_of_names_that_a_package_imports() {
    same_as_cpython_files(
        "an_import_in_a_function_of_names_that_a_package_imports",
        &[
            (
                "main.py",
                indoc! {"
        def f() -> None:
            from p import g, v, C, s, T
            from p import m as mm
            def k(x: T) -> int:
                return 1
            print(g(1), v, C().n, s.z, mm.v, k(1))
        f()
    "},
            ),
            (
                "p/__init__.py",
                indoc! {"
        from .m import g, v, C, T
        from . import s, m
    "},
            ),
            ("p/s.py", "z = 9\n"),
            (
                "p/m.py",
                indoc! {"
        T = int | str
        v = 3
        def g(n: int) -> int:
            return n
        class C:
            n = 1
    "},
            ),
        ],
    );
}

#[test]
fn the_types_that_a_function_imports() {
    same_as_cpython_files(
        "the_types_that_a_function_imports",
        &[
            (
                "main.py",
                indoc! {"
        def f() -> None:
            from m import P, TD, Color, N, NT
            a: P = P(1, 2)
            d: TD = {'a': 1}
            e = TD(a=3)
            print(a, d, e, Color.RED, Color['RED'], list(Color), N(3), NT(1, 'a'))
        f()
    "},
            ),
            (
                "m.py",
                indoc! {"
        from typing import NamedTuple, TypedDict, NewType
        from dataclasses import dataclass
        from enum import Enum
        @dataclass
        class P:
            x: int
            y: int
        class TD(TypedDict):
            a: int
        class Color(Enum):
            RED = 1
        N = NewType('N', int)
        class NT(NamedTuple):
            a: int
            b: str
    "},
            ),
        ],
    );
}

#[test]
fn the_attributes_of_a_class_that_a_function_imports() {
    same_as_cpython_files(
        "the_attributes_of_a_class_that_a_function_imports",
        &[
            (
                "main.py",
                indoc! {"
        def f() -> None:
            from m import C, B
            C.n += 1
            class_ = C()
            print(C.n, C.s(2), C.k(), class_.n, issubclass(C, B), isinstance(class_, (int, B)))
            assert C.n == 5, 'bad'
        f()
    "},
            ),
            (
                "m.py",
                indoc! {"
        class B:
            n = 1
        class C(B):
            n = 1
            @staticmethod
            def s(n: int) -> int:
                return n
            @classmethod
            def k(cls) -> str:
                return cls.__name__
    "},
            ),
        ],
    );
}

#[test]
fn a_protocol_that_a_function_imports() {
    same_as_cpython_files(
        "a_protocol_that_a_function_imports",
        &[
            (
                "main.py",
                indoc! {"
        def f() -> None:
            from m import P, use, A
            def g(p: P) -> int:
                return p.k()
            x: P = A()
            print(g(x), use(A()))
        f()
    "},
            ),
            (
                "m.py",
                indoc! {"
        from typing import Protocol
        class P(Protocol):
            def k(self) -> int: ...
        class A:
            def k(self) -> int:
                return 3
        def use(p: P) -> int:
            return p.k()
    "},
            ),
        ],
    );
}

#[test]
fn an_alias_of_an_exception_that_a_function_imports() {
    same_as_cpython_files(
        "an_alias_of_an_exception_that_a_function_imports",
        &[
            (
                "main.py",
                indoc! {"
        def f() -> None:
            from m import V
            try:
                raise V('a')
            except V as e:
                print(repr(e))
        f()
    "},
            ),
            ("m.py", "V = ValueError\n"),
        ],
    );
}

#[test]
fn the_values_that_a_function_imports() {
    same_as_cpython_files(
        "the_values_that_a_function_imports",
        &[
            (
                "main.py",
                indoc! {"
        def f() -> None:
            from m import h, d, t, e, o
            print(h(2), d, t, e, o)
            d['b'] = 3
            from m import d as dd
            print(d is dd)
        f()
    "},
            ),
            (
                "m.py",
                indoc! {"
        from enum import Enum
        class E(Enum):
            A = 1
        from typing import Callable, Final
        h: Callable[[int], int] = lambda n: n
        d = {'a': 1}
        t = (1, 'a')
        e = E.A
        o: object = 4
    "},
            ),
        ],
    );
}

#[test]
fn the_variables_of_a_union_that_a_function_imports() {
    same_as_cpython_files(
        "the_variables_of_a_union_that_a_function_imports",
        &[
            (
                "main.py",
                indoc! {"
        def f() -> None:
            from m import u, v, o, flag
            print(u, v, o is None, flag)
            if isinstance(u, int):
                print(u + 1)
            if o is not None:
                print(o + 1)
        f()
        import m
        m.change()
        f()
    "},
            ),
            (
                "m.py",
                indoc! {"
        u: int | str = 1
        v = 2.5
        o: int | None = None
        flag = True
        def change() -> None:
            global u, o
            u = 'a'
            o = 4
    "},
            ),
        ],
    );
}

#[test]
fn a_function_that_a_function_imports_is_a_value() {
    same_as_cpython_files(
        "a_function_that_a_function_imports_is_a_value",
        &[
            (
                "main.py",
                indoc! {"
        def f() -> None:
            from m import g, C
            cs = [C, C]
            print([c().n for c in cs], sorted([3, 1], key=g), list(map(g, [1])))
            h = g
            print(h(1))
        f()
    "},
            ),
            (
                "m.py",
                indoc! {"
        def g(n: int) -> int:
            return -n
        class C:
            n = 4
    "},
            ),
        ],
    );
}

#[test]
fn replace_of_dataclasses_in_a_function() {
    same_as_cpython_files(
        "replace_of_dataclasses_in_a_function",
        &[
            (
                "main.py",
                indoc! {"
        def f() -> None:
            from dataclasses import replace
            from m import P
            print(replace(P(1), x=2))
        f()
    "},
            ),
            (
                "m.py",
                indoc! {"
        from dataclasses import dataclass
        @dataclass
        class P:
            x: int
    "},
            ),
        ],
    );
}

#[test]
fn an_import_in_a_function_with_args() {
    same_as_cpython_files(
        "an_import_in_a_function_with_args",
        &[
            (
                "main.py",
                indoc! {"
        def f(*args: int, **kw: int) -> None:
            from m import v, g
            for a in args:
                print(a + v, g(*args), g(1, 2, 3))
        f(1, 2)
    "},
            ),
            (
                "m.py",
                indoc! {"
        v = 1
        def g(*xs: int) -> int:
            return sum(xs)
    "},
            ),
        ],
    );
}

#[test]
fn an_import_in_a_function_hides_a_global() {
    same_as_cpython_files(
        "an_import_in_a_function_hides_a_global",
        &[
            (
                "main.py",
                indoc! {"
        x = 'global'
        import math
        def g() -> str:
            return 'global g'
        class C:
            n = 'global C'
        def f() -> None:
            from m import x, g, C
            import m as math
            print(x, g(1), C().n, C.n, math.x)
            max = 3
            print(max)
        def h() -> None:
            from m import max, list as lst
            print(max(1), lst(3))
        f()
        h()
        print(x, g(), C().n, C.n, math.pi)
    "},
            ),
            (
                "m.py",
                indoc! {"
        x = 1
        def max(n: int) -> str:
            return 'my max'
        def list(n: int) -> str:
            return 'my list'
        def g(n: int) -> str:
            return 'm g'
        class C:
            n = 'm C'
    "},
            ),
        ],
    );
}

#[test]
fn a_comprehension_hides_a_name_that_a_function_imports() {
    same_as_cpython_files(
        "a_comprehension_hides_a_name_that_a_function_imports",
        &[
            (
                "main.py",
                indoc! {"
        def f() -> None:
            from m import g
            print([g for g in range(2)], g(5), [(lambda: 1)() for i in range(1)])
        f()
    "},
            ),
            (
                "m.py",
                indoc! {"
        def g(n: int) -> int:
            return n
    "},
            ),
        ],
    );
}

#[test]
fn a_function_captures_the_names_of_an_import() {
    same_as_cpython_files(
        "a_function_captures_the_names_of_an_import",
        &[
            (
                "main.py",
                indoc! {"
        from typing import Callable
        def f(xs: list[int]) -> Callable[[int], int]:
            import m
            import math
            from m import g, x, C
            print(sum(m.g(i) for i in xs), sum(math.sqrt(i) for i in xs), sum(g(i) + x for i in xs))
            print(list(map(lambda i: m.g(i) + g(i) + x + C(i).n, xs)))
            def inner(n: int) -> int:
                def deep(k: int) -> int:
                    return m.g(k) + g(k) + x + int(math.sqrt(16)) + sum(g(j) for j in xs)
                return deep(n) + C(n).n
            return inner
        print(f([1, 2])(3))
    "},
            ),
            (
                "m.py",
                indoc! {"
        x = 10
        def g(n: int) -> int:
            return n + x
        class C:
            def __init__(self, n: int) -> None:
                self.n = n
    "},
            ),
        ],
    );
}

#[test]
fn a_lambda_in_a_loop_captures_the_names_of_an_import() {
    same_as_cpython_files(
        "a_lambda_in_a_loop_captures_the_names_of_an_import",
        &[
            (
                "main.py",
                indoc! {"
        from typing import Callable
        def f() -> None:
            fs: list[Callable[[int], int]] = []
            for i in range(3):
                import m
                from m import h, v
                g: Callable[[int], int] = lambda n: h(n) + m.v + v
                fs.append(g)
                print(g(i))
                m.up()
            print([g(0) for g in fs])
        f()
    "},
            ),
            (
                "m.py",
                indoc! {"
        v = 3
        def h(n: int) -> int:
            return n
        def up() -> None:
            global v
            v += 1
    "},
            ),
        ],
    );
}

#[test]
fn a_function_inside_imports_the_same_module() {
    same_as_cpython_files(
        "a_function_inside_imports_the_same_module",
        &[
            (
                "main.py",
                indoc! {"
        def f() -> None:
            import m
            def g() -> None:
                import m
                from m import v
                print(m.v, v)
            g()
            print(m.v)
        f()
    "},
            ),
            ("m.py", "v = 1\n"),
        ],
    );
}

#[test]
fn a_captured_module_without_a_value_raises_name_error() {
    same_as_cpython_files(
        "a_captured_module_without_a_value_raises_name_error",
        &[
            (
                "main.py",
                indoc! {"
        def f(b: bool) -> None:
            def g() -> int:
                return m.x
            if b:
                import m
            print(g())
        f(True)
        f(False)
    "},
            ),
            ("m.py", "x = 1\n"),
        ],
    );
}

#[test]
fn a_captured_function_of_an_import_without_a_value_raises_name_error() {
    same_as_cpython_files(
        "a_captured_function_of_an_import_without_a_value_raises_name_error",
        &[
            (
                "main.py",
                indoc! {"
        def f(b: bool) -> None:
            def g() -> int:
                return h(1)
            if b:
                from m import h
            print(g())
        f(True)
        try:
            f(False)
        except NameError as e:
            print(e)
        f(False)
    "},
            ),
            (
                "m.py",
                indoc! {"
        def h(n: int) -> int:
            return n
    "},
            ),
        ],
    );
}

#[test]
fn the_annotation_of_a_class_that_a_function_did_not_import() {
    same_as_cpython_314_files(
        "the_annotation_of_a_class_that_a_function_did_not_import",
        &[
            (
                "main.py",
                indoc! {"
        def f(b: bool) -> None:
            from m import C, T
            import m
            from typing import List
            def g(c: C, t: T, d: m.C, l: List[int]) -> C:
                return c
            print(g(C(), 1, C(), []).n)
            if b:
                from m import D
            def h(d: D) -> int:
                return 1
            print('h')
        f(True)
        f(False)
    "},
            ),
            (
                "m.py",
                indoc! {"
        T = int | str
        class C:
            n = 1
        class D:
            n = 1
    "},
            ),
        ],
    );
}

#[test]
fn the_annotation_of_a_type_that_a_function_did_not_import() {
    same_as_cpython_314_files(
        "the_annotation_of_a_type_that_a_function_did_not_import",
        &[
            (
                "main.py",
                indoc! {"
        def f(b: bool) -> None:
            if b:
                from m import T
                from typing import List
                import m
            def h(d: T) -> int:
                return 1
            print('h')
        f(True)
        f(False)
    "},
            ),
            ("m.py", "T = int | str\n"),
        ],
    );
}

#[test]
fn the_annotation_of_typing_that_a_function_did_not_import() {
    same_as_cpython_314_files(
        "the_annotation_of_typing_that_a_function_did_not_import",
        &[(
            "main.py",
            indoc! {"
        def f(b: bool) -> None:
            if b:
                from typing import List
            def h(d: List[int]) -> int:
                return 1
            print('h')
        f(True)
        f(False)
    "},
        )],
    );
}

#[test]
fn the_annotation_through_a_module_that_a_function_did_not_import() {
    same_as_cpython_314_files(
        "the_annotation_through_a_module_that_a_function_did_not_import",
        &[
            (
                "main.py",
                indoc! {"
        def f(b: bool) -> None:
            if b:
                import m
            def h(d: m.C) -> int:
                return 1
            print('h')
        f(True)
        f(False)
    "},
            ),
            (
                "m.py",
                indoc! {"
        class C:
            n = 1
    "},
            ),
        ],
    );
}

#[test]
fn a_del_of_a_function_that_a_function_imports() {
    same_as_cpython_files(
        "a_del_of_a_function_that_a_function_imports",
        &[
            (
                "main.py",
                indoc! {"
        def f(n: int) -> None:
            from m import g, v
            for i in range(2):
                print(i)
                try:
                    print(g(1), v)
                except UnboundLocalError as e:
                    print(e)
                if i == 0 and n > 0:
                    del g
                    from m import g
                if i == 1:
                    del g
                    return
        f(1)
    "},
            ),
            (
                "m.py",
                indoc! {"
        v = 1
        def g(n: int) -> int:
            return n
    "},
            ),
        ],
    );
}

#[test]
fn a_function_imports_or_assigns_a_variable() {
    same_as_cpython_files(
        "a_function_imports_or_assigns_a_variable",
        &[
            (
                "main.py",
                indoc! {"
        def f(b: bool) -> int:
            if b:
                from m import x
            else:
                x = 5
            return x
        def g(b: bool) -> int | None:
            try:
                from m import y
            except ImportError:
                y = 7
            return y
        print(f(True), f(False), g(True))
    "},
            ),
            (
                "m.py",
                indoc! {"
        x = 1
        y: int | None = 2
    "},
            ),
        ],
    );
}

#[test]
fn the_name_error_suggests_a_module_that_the_function_imports() {
    same_as_cpython_files(
        "the_name_error_suggests_a_module_that_the_function_imports",
        &[
            (
                "main.py",
                indoc! {"
        def f(n: int) -> None:
            if n > 0:
                import valua
            print(value)
        try:
            f(1)
        finally:
            pass
        value = 1
    "},
            ),
            ("valua.py", "z = 1\n"),
        ],
    );
}

#[test]
fn the_name_error_suggests_a_module_that_the_function_around_imports() {
    same_as_cpython_files(
        "the_name_error_suggests_a_module_that_the_function_around_imports",
        &[
            (
                "main.py",
                indoc! {"
        def f(n: int) -> None:
            import values
            def g() -> None:
                print(values.z, valuess)
            g()
        f(1)
        valuess = 1
    "},
            ),
            ("values.py", "z = 1\n"),
        ],
    );
}

#[test]
fn the_attribute_error_in_a_function_in_a_cycle() {
    same_as_cpython_files(
        "the_attribute_error_in_a_function_in_a_cycle",
        &[
            ("main.py", "import a\n"),
            (
                "a.py",
                indoc! {"
        def f() -> int:
            import b
            return b.late
        import b
    "},
            ),
            (
                "b.py",
                indoc! {"
        import a
        a.f()
        late = 1
    "},
            ),
        ],
    );
}

#[test]
fn the_import_error_in_a_function_in_a_cycle() {
    same_as_cpython_files(
        "the_import_error_in_a_function_in_a_cycle",
        &[
            ("main.py", "import a\n"),
            (
                "a.py",
                indoc! {"
        def f() -> int:
            from b import late
            return late
        import b
    "},
            ),
            (
                "b.py",
                indoc! {"
        import a
        a.f()
        late = 1
    "},
            ),
        ],
    );
}

#[test]
fn an_import_in_a_function_breaks_a_cycle() {
    same_as_cpython_files(
        "an_import_in_a_function_breaks_a_cycle",
        &[
            (
                "main.py",
                indoc! {"
        import a
        print(a.f())
    "},
            ),
            (
                "a.py",
                indoc! {"
        import b
        def f() -> int:
            return b.g() + 1
        base = 5
    "},
            ),
            (
                "b.py",
                indoc! {"
        def g() -> int:
            from a import base
            from a import f
            import a
            return base + a.base
    "},
            ),
        ],
    );
}

#[test]
fn the_traceback_of_an_import_in_a_function() {
    same_as_cpython_files(
        "the_traceback_of_an_import_in_a_function",
        &[
            (
                "main.py",
                indoc! {"
        def f() -> None:
            import m; from q import (
               z)
        f()
    "},
            ),
            ("m.py", ""),
            (
                "q.py",
                indoc! {"
        def k(n: int) -> int:
            return 1 // n
        z = k(0)
    "},
            ),
        ],
    );
}

#[test]
fn the_exception_of_an_import_in_a_function() {
    same_as_cpython_files(
        "the_exception_of_an_import_in_a_function",
        &[
            (
                "main.py",
                indoc! {"
        def f() -> None:
            import bad
        try:
            f()
        except ValueError as e:
            print(e)
        def g() -> None:
            from bad2 import x
            print(x)
        g()
    "},
            ),
            ("bad.py", "raise ValueError('no')\n"),
            (
                "bad2.py",
                indoc! {"
        x = 1
        def k() -> None:
            raise KeyError('k')
        k()
    "},
            ),
        ],
    );
}

#[test]
fn the_traceback_of_a_call_through_a_module_that_a_function_imports() {
    same_as_cpython_files(
        "the_traceback_of_a_call_through_a_module_that_a_function_imports",
        &[
            (
                "main.py",
                indoc! {"
        def f() -> None:
            import m
            from m import k
            (m
              .g(
                0))
        def f2() -> None:
            import m
            print(m
              .h(
                0).zz(
                  0))
        try:
            f()
        finally:
            f2()
    "},
            ),
            (
                "m.py",
                indoc! {"
        class K:
            def zz(self, n: int) -> int:
                return 1 // n
        def g(n: int) -> int:
            return 1 // n
        def h(n: int) -> K:
            return K()
        k = 1
    "},
            ),
        ],
    );
}

#[test]
fn the_traceback_of_a_call_through_a_module_that_both_import() {
    same_as_cpython_files(
        "the_traceback_of_a_call_through_a_module_that_both_import",
        &[
            (
                "main.py",
                indoc! {"
        import m
        def f() -> None:
            import m
            (m
              .g(
                0))
        def f2() -> None:
            (m
              .g(
                0))
        try:
            f()
        finally:
            f2()
    "},
            ),
            (
                "m.py",
                indoc! {"
        def g(n: int) -> int:
            return 1 // n
    "},
            ),
        ],
    );
}

#[test]
fn an_import_in_a_function_takes_frames_of_the_limit_of_the_recursion() {
    same_as_cpython_files(
        "an_import_in_a_function_takes_frames_of_the_limit_of_the_recursion",
        &[
            (
                "main.py",
                indoc! {"
        def rec(n: int) -> int:
            try:
                return rec(n + 1)
            except RecursionError:
                return n
        def f() -> int:
            from q import D
            return D
        print(f())
    "},
            ),
            (
                "q.py",
                indoc! {"
        def rec(n: int) -> int:
            try:
                return rec(n + 1)
            except RecursionError:
                return n
        D = rec(0)
    "},
            ),
        ],
    );
}

#[test]
fn an_import_in_a_function_that_the_compiler_refuses() {
    let cases: [(&[(&str, &str)], &str); 9] = [
        (
            &[
                (
                    "main.py",
                    indoc! {"
        def f() -> None:
            global m
            import m
        f()
    "},
                ),
                ("m.py", "x = 1\n"),
            ],
            "an import of a global in a function",
        ),
        (
            &[
                (
                    "main.py",
                    indoc! {"
        class A:
            import m
            y = 1
        print(A.y)
    "},
                ),
                ("m.py", "x = 1\n"),
            ],
            "this statement in a class",
        ),
        (
            &[
                (
                    "main.py",
                    indoc! {"
        def f(x: int) -> None:
            from m import x
            print(x)
        f(2)
    "},
                ),
                ("m.py", "x = 1\n"),
            ],
            "an import that binds a parameter",
        ),
        (
            &[
                (
                    "main.py",
                    indoc! {"
        def f() -> None:
            import m as self
        f()
    "},
                ),
                ("m.py", ""),
            ],
            "an import that binds self",
        ),
        (
            &[
                (
                    "main.py",
                    indoc! {"
        def f() -> None:
            import m
            print(m.v)
            del m
        f()
    "},
                ),
                ("m.py", "v = 1\n"),
            ],
            "a name of an import as a value",
        ),
        (
            &[
                (
                    "main.py",
                    indoc! {"
        def f(b: bool) -> int:
            if b:
                from m import g
            else:
                def g(n: int) -> int:
                    return n
            return g(2)
        print(f(True))
    "},
                ),
                (
                    "m.py",
                    indoc! {"
        def g(n: int) -> int:
            return -n
    "},
                ),
            ],
            "a name of an import and of a variable",
        ),
        (
            &[
                (
                    "main.py",
                    indoc! {"
        def f() -> None:
            try:
                import m
            except ImportError:
                m = None
            print(m)
        f()
    "},
                ),
                ("m.py", ""),
            ],
            "a name of an import and of a variable",
        ),
        (
            &[
                (
                    "main.py",
                    indoc! {"
        def f(b: bool) -> int:
            if b:
                from m import g
            else:
                from n import g
            return g(2)
        print(f(True))
    "},
                ),
                (
                    "m.py",
                    indoc! {"
        def g(n: int) -> int:
            return -n
    "},
                ),
                (
                    "n.py",
                    indoc! {"
        def g(n: int) -> int:
            return n
    "},
                ),
            ],
            "a name of two imports",
        ),
        (
            &[
                (
                    "main.py",
                    indoc! {"
        def f() -> None:
            from m import g
        f()
    "},
                ),
                (
                    "m.py",
                    indoc! {"
        for i in range(2):
            def g(n: int = i) -> int:
                return n
    "},
                ),
            ],
            "an import of a function with a def in a loop",
        ),
    ];
    for (i, (files, what)) in cases.iter().enumerate() {
        let name = format!("function_import_{i}");
        assert_eq!(unsupported_files(&name, files), *what);
    }
}

#[test]
fn a_function_assigns_an_attribute_of_a_class_that_it_imports() {
    same_as_cpython_files(
        "a_function_assigns_an_attribute_of_a_class_that_it_imports",
        &[
            (
                "main.py",
                indoc! {"
                    class A:
                        n: int = 5


                    class B(A):
                        pass


                    def f() -> None:
                        from m import B
                        from m import B as C
                        import m
                        B.n = 2
                        C.n += 1
                        m.D.n = 4
                        print(B.n, m.D.n, m.A.n)


                    f()
                    A.n = 7
                    print(B.n, A.n)
                "},
            ),
            (
                "m.py",
                indoc! {"
                    class A:
                        n: int = 0


                    class B(A):
                        pass


                    class D(A):
                        pass
                "},
            ),
        ],
    );
}
