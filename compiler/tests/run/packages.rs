//! The packages and their modules.

use indoc::{formatdoc, indoc};

use crate::{same_as_cpython_files, stops_with, unsupported_files};

#[test]
fn a_module_of_a_package_in_each_form_of_import() {
    same_as_cpython_files(
        "a_module_of_a_package_in_each_form_of_import",
        &[
            (
                "main.py",
                indoc! {"
        print('main')
        import a.b.c
        import a.d as d
        from a.b import c as cc, K
        from a import e, V
        from a.b.c import f, C
        import a.b

        print(a.b.c.f(2), f(3), cc.f(4), d.x, K, V, e.z, a.b.K, a.b.c.__name__, a.__name__, cc.__name__)
        print(a.b.c.C(1), C(2), type(C(3)), a.b.c.C.__module__, isinstance(C(1), a.b.c.C))
        def g(x: a.b.c.C) -> int:
            return x.n + a.b.c.C(2).n
        print(g(C(3)))
        try:
            raise a.b.c.E('x')
        except a.b.c.E as err:
            print(err, repr(err))
        raise cc.E('boom')
    "},
            ),
            (
                "a/__init__.py",
                indoc! {"
        print('a', __name__)
        V = 1
    "},
            ),
            (
                "a/b/__init__.py",
                indoc! {"
        print('b', __name__)
        K = 'k'
    "},
            ),
            (
                "a/b/c.py",
                indoc! {"
        from dataclasses import dataclass
        print('c', __name__)
        def f(n: int) -> int:
            return n * 2
        @dataclass
        class C:
            n: int
        class E(Exception):
            pass
    "},
            ),
            (
                "a/d.py",
                indoc! {"
        print('d')
        x = 1
    "},
            ),
            (
                "a/e.py",
                indoc! {"
        print('e')
        z = 2
    "},
            ),
        ],
    );
}

#[test]
fn a_package_imports_its_own_modules() {
    same_as_cpython_files(
        "a_package_imports_its_own_modules",
        &[
            (
                "main.py",
                indoc! {"
        import a
        from a import f, b
        print(a.f(), a.b.g(), f(), b.g(), a.X)
    "},
            ),
            (
                "a/__init__.py",
                indoc! {"
        print('a')
        from a.b import g as f
        from a import b, c
        import a.c
        X = b.g() + c.h() + a.c.h()
    "},
            ),
            (
                "a/b.py",
                indoc! {"
        print('b')
        def g() -> int:
            return 1
    "},
            ),
            (
                "a/c.py",
                indoc! {"
        print('c')
        from a.b import g
        import a.b
        def h() -> int:
            return g() + a.b.g()
    "},
            ),
        ],
    );
}

#[test]
fn a_package_loads_the_module_before_the_import_does() {
    same_as_cpython_files(
        "a_package_loads_the_module_before_the_import_does",
        &[
            (
                "main.py",
                indoc! {"
        import p.x
        print(p.x.n)
        import p.x as x, p.y
        print(x.n, p.y.m)
    "},
            ),
            (
                "p/__init__.py",
                indoc! {"
        import p.x
        print('p', p.x.n)
    "},
            ),
            (
                "p/x.py",
                indoc! {"
        print('x')
        n = 1
    "},
            ),
            ("p/y.py", "m = 2\n"),
        ],
    );
}

#[test]
fn the_modules_of_nested_packages() {
    same_as_cpython_files(
        "the_modules_of_nested_packages",
        &[
            (
                "main.py",
                indoc! {"
        import util.text as t, util.num
        from util.deep.er.mod import val
        print(t.up('a'), util.num.inc(1), val)
    "},
            ),
            ("util/__init__.py", "K = 1\n"),
            (
                "util/text.py",
                indoc! {"
        def up(s: str) -> str:
            return s.upper()
    "},
            ),
            (
                "util/num.py",
                indoc! {"
        def inc(n: int) -> int:
            return n + 1
    "},
            ),
            ("util/deep/__init__.py", ""),
            ("util/deep/er/__init__.py", ""),
            (
                "util/deep/er/mod.py",
                indoc! {"
        from util.num import inc
        import util.deep.er
        val = inc(41)
        print(util.deep.er.__name__)
    "},
            ),
        ],
    );
}

#[test]
fn the_classes_of_the_modules_of_a_package() {
    same_as_cpython_files(
        "the_classes_of_the_modules_of_a_package",
        &[
            (
                "main.py",
                indoc! {"
        import zoo.base
        import zoo.cat as cat
        from zoo import dog
        from zoo.cat import Cat
        class Puma(zoo.cat.Cat):
            k: zoo.base.Animal = Cat()
            def s(self) -> str:
                return 'puma' + super().s()
        xs: list[zoo.base.Animal] = [Cat(), dog.Dog(), Puma()]
        for x in xs:
            print(x.s(), type(x), isinstance(x, zoo.cat.Cat))
        print(zoo.base.Cor.A, zoo.base.Cor.A is cat.base.Cor.A, zoo.base.NS, zoo.f(xs[0]))
        zoo.base.NS.append(2)
        print(cat.base.NS)
    "},
            ),
            (
                "zoo/__init__.py",
                indoc! {"
        from zoo.base import Animal
        from zoo import cat, dog
        def f(a: Animal) -> str:
            return 'f' + a.s()
    "},
            ),
            (
                "zoo/base.py",
                indoc! {"
        from enum import Enum
        class Cor(Enum):
            A = 1
        NS = [1]
        class Animal:
            def s(self) -> str:
                return '?'
    "},
            ),
            (
                "zoo/cat.py",
                indoc! {"
        from zoo import base
        class Cat(base.Animal):
            def s(self) -> str:
                return 'miau'
    "},
            ),
            (
                "zoo/dog.py",
                indoc! {"
        import zoo.base as b
        class Dog(b.Animal):
            def s(self) -> str:
                return 'au'
    "},
            ),
        ],
    );
}

#[test]
fn a_package_gives_the_names_of_its_modules() {
    same_as_cpython_files(
        "a_package_gives_the_names_of_its_modules",
        &[
            (
                "main.py",
                indoc! {"
        from p import q, b
        from p.b import k
        k += 1
        print(q, k, b.k)
    "},
            ),
            ("p/__init__.py", "from p.b import k as q\n"),
            ("p/b.py", "k = 3\n"),
        ],
    );
}

#[test]
fn a_module_gives_the_modules_of_a_package() {
    same_as_cpython_files(
        "a_module_gives_the_modules_of_a_package",
        &[
            (
                "main.py",
                indoc! {"
        from m import b, a, c
        import m
        print(b.n, a.b.n, m.a.b.n, c.n, m.c.n, m.b.n)
    "},
            ),
            (
                "m.py",
                indoc! {"
        import a.b
        import a.c as c
        from a import b
    "},
            ),
            ("a/__init__.py", ""),
            ("a/b.py", "n = 1\n"),
            ("a/c.py", "n = 2\n"),
        ],
    );
}

#[test]
fn a_module_of_a_package_has_the_name_of_one_of_the_library() {
    same_as_cpython_files(
        "a_module_of_a_package_has_the_name_of_one_of_the_library",
        &[
            (
                "main.py",
                indoc! {"
        import p.math
        from p import math as m
        import math
        print(math.sqrt(4.0), p.math.n, m.n)
    "},
            ),
            ("p/__init__.py", ""),
            ("p/math.py", "n = 1\n"),
        ],
    );
}

#[test]
fn a_function_reads_a_module_of_a_package() {
    same_as_cpython_files(
        "a_function_reads_a_module_of_a_package",
        &[
            (
                "main.py",
                indoc! {"
        import p.x
        class A:
            p = 1
            def f(self, p: str) -> str:
                return p
        def h() -> int:
            return [p.x.n for i in range(2)][0] + (lambda: p.x.n)()
        print(A().f('a'), h())
    "},
            ),
            ("p/__init__.py", ""),
            ("p/x.py", "n = 2\n"),
        ],
    );
}

#[test]
fn a_file_comes_before_a_directory_without_init() {
    same_as_cpython_files(
        "a_file_comes_before_a_directory_without_init",
        &[
            (
                "main.py",
                indoc! {"
        from m import x
        print(x)
    "},
            ),
            ("m.py", "x = 1\n"),
            ("m/x.py", ""),
        ],
    );
}

#[test]
fn a_package_comes_before_a_file() {
    same_as_cpython_files(
        "a_package_comes_before_a_file",
        &[
            (
                "main.py",
                indoc! {"
        from m import x
        print(x)
    "},
            ),
            ("m.py", "x = 2\n"),
            ("m/__init__.py", "x = 1\n"),
        ],
    );
}

#[test]
fn the_attribute_error_of_a_package_in_a_cycle() {
    same_as_cpython_files(
        "the_attribute_error_of_a_package_in_a_cycle",
        &[
            ("main.py", "import a.b\n"),
            (
                "a/__init__.py",
                indoc! {"
        import a.b
        X = 1
    "},
            ),
            (
                "a/b.py",
                indoc! {"
        import a
        print(a.X)
    "},
            ),
        ],
    );
}

#[test]
fn the_attribute_error_of_a_module_of_a_package_in_a_cycle() {
    same_as_cpython_files(
        "the_attribute_error_of_a_module_of_a_package_in_a_cycle",
        &[
            ("main.py", "import p.x\n"),
            ("p/__init__.py", ""),
            (
                "p/x.py",
                indoc! {"
        import p.y
        hh = 1
    "},
            ),
            (
                "p/y.py",
                indoc! {"
        import p.x as x
        print(x.hh)
    "},
            ),
        ],
    );
}

#[test]
fn the_errors_of_a_module_of_a_package_in_a_cycle() {
    same_as_cpython_files(
        "the_errors_of_a_module_of_a_package_in_a_cycle",
        &[
            ("main.py", "import p.x\n"),
            ("p/__init__.py", ""),
            (
                "p/x.py",
                indoc! {"
        import p.y
        def hh() -> int:
            return 1
    "},
            ),
            (
                "p/y.py",
                indoc! {"
        import p.x as x
        try:
            print(x.hh())
        except AttributeError as e:
            print(e)
        try:
            from p.x import hh
        except ImportError as e:
            print(e)
    "},
            ),
        ],
    );
}

#[test]
fn a_read_of_a_module_whose_code_runs_raises_attribute_error() {
    same_as_cpython_files(
        "a_read_of_a_module_whose_code_runs_raises_attribute_error",
        &[
            ("main.py", "import q.x\n"),
            ("q/__init__.py", ""),
            (
                "q/x.py",
                indoc! {"
        import q.y
        h = 1
    "},
            ),
            (
                "q/y.py",
                indoc! {"
        import q.x
        try:
            print(q.x.h)
        except AttributeError as e:
            print(e)
        print(q.x.h)
    "},
            ),
        ],
    );
}

#[test]
fn a_read_of_a_module_of_a_package_whose_code_runs_raises_attribute_error() {
    same_as_cpython_files(
        "a_read_of_a_module_of_a_package_whose_code_runs_raises_attribute_error",
        &[
            ("main.py", "import q\n"),
            ("q/__init__.py", "import q.x\n"),
            (
                "q/x.py",
                indoc! {"
        import q.y
        h = 1
    "},
            ),
            (
                "q/y.py",
                indoc! {"
        import q.x
        print(q.x.h)
    "},
            ),
        ],
    );
}

#[test]
fn the_import_error_of_a_module_of_a_package_in_a_cycle() {
    same_as_cpython_files(
        "the_import_error_of_a_module_of_a_package_in_a_cycle",
        &[
            ("main.py", "import p.x\n"),
            ("p/__init__.py", "hhh = 1\n"),
            (
                "p/x.py",
                indoc! {"
        import p.y
        hh = 1
    "},
            ),
            ("p/y.py", "from p.x import hh\n"),
        ],
    );
}

#[test]
fn an_import_takes_a_module_whose_code_runs() {
    same_as_cpython_files(
        "an_import_takes_a_module_whose_code_runs",
        &[
            ("main.py", "import p.x\n"),
            ("p/__init__.py", ""),
            (
                "p/x.py",
                indoc! {"
        import p.y
        H = 1
    "},
            ),
            (
                "p/y.py",
                indoc! {"
        from p import x
        import p.x as z
        print(x.__name__, z.__name__)
        def late() -> int:
            return x.H
    "},
            ),
        ],
    );
}

#[test]
fn the_import_error_suggests_a_name_of_the_top_package() {
    same_as_cpython_files(
        "the_import_error_suggests_a_name_of_the_top_package",
        &[
            (
                "main.py",
                indoc! {"
        from p.x import hh
        print(hh)
    "},
            ),
            (
                "p/__init__.py",
                indoc! {"
        hhh = 1
        gg = 1
    "},
            ),
            (
                "p/x.py",
                indoc! {"
        if __name__ == 'z':
            hh = 1
    "},
            ),
        ],
    );
}

#[test]
fn the_import_error_does_not_suggest_the_name_itself() {
    same_as_cpython_files(
        "the_import_error_does_not_suggest_the_name_itself",
        &[
            (
                "main.py",
                indoc! {"
        from p.x import hh
        print(hh)
    "},
            ),
            ("p/__init__.py", "hh = 1\n"),
            (
                "p/x.py",
                indoc! {"
        if __name__ == 'z':
            hh = 1
    "},
            ),
        ],
    );
}

#[test]
fn the_import_error_suggests_a_module_of_the_package() {
    same_as_cpython_files(
        "the_import_error_suggests_a_module_of_the_package",
        &[
            (
                "main.py",
                indoc! {"
        import p.hx
        from p.x import hh
    "},
            ),
            ("p/__init__.py", ""),
            ("p/hx.py", ""),
            (
                "p/x.py",
                indoc! {"
        if __name__ == 'z':
            hh = 1
    "},
            ),
        ],
    );
}

#[test]
fn the_import_error_of_a_package_that_raised_suggests_no_name() {
    same_as_cpython_files(
        "the_import_error_of_a_package_that_raised_suggests_no_name",
        &[
            ("main.py", "import a\n"),
            (
                "a/__init__.py",
                indoc! {"
        h = 1
        from a.b import hh
    "},
            ),
            (
                "a/b.py",
                indoc! {"
        if __name__ == 'z':
            hh = 1
    "},
            ),
        ],
    );
}

#[test]
fn the_attribute_error_suggests_a_module_of_the_package() {
    same_as_cpython_files(
        "the_attribute_error_suggests_a_module_of_the_package",
        &[
            (
                "main.py",
                indoc! {"
        import p.hx
        import p.x
        print(p.hy, p.x.ab)
    "},
            ),
            (
                "p/__init__.py",
                indoc! {"
        if __name__ == 'z':
            hy = 1
    "},
            ),
            ("p/hx.py", ""),
            ("p/x.py", "ab = 1\n"),
        ],
    );
}

#[test]
fn the_attribute_error_suggests_a_module_that_a_finally_imports() {
    same_as_cpython_files(
        "the_attribute_error_suggests_a_module_that_a_finally_imports",
        &[
            (
                "main.py",
                indoc! {"
        import p.x
        try:
            print(p.hy)
        finally:
            import p.hx
    "},
            ),
            (
                "p/__init__.py",
                indoc! {"
        if __name__ == 'z':
            hy = 1
    "},
            ),
            ("p/x.py", ""),
            ("p/hx.py", ""),
        ],
    );
}

#[test]
fn the_attribute_error_of_a_package_suggests_path() {
    same_as_cpython_files(
        "the_attribute_error_of_a_package_suggests_path",
        &[
            (
                "main.py",
                indoc! {"
        import p
        print(p.__pathh__)
    "},
            ),
            (
                "p/__init__.py",
                indoc! {"
        if __name__ == 'z':
            __pathh__ = 1
    "},
            ),
        ],
    );
}

#[test]
fn the_name_error_of_a_package_suggests_its_module() {
    same_as_cpython_files(
        "the_name_error_of_a_package_suggests_its_module",
        &[
            (
                "main.py",
                indoc! {"
        import p.hxx
        p.f()
    "},
            ),
            (
                "p/__init__.py",
                indoc! {"
        def f() -> None:
            print(hx)
        if __name__ == 'z':
            hx = 1
    "},
            ),
            ("p/hxx.py", ""),
        ],
    );
}

#[test]
fn the_name_error_of_a_package_suggests_path() {
    same_as_cpython_files(
        "the_name_error_of_a_package_suggests_path",
        &[
            (
                "main.py",
                indoc! {"
        import p, q
        for f in [p.f, q.f]:
            try:
                f()
            except NameError as e:
                print(e)
        p.f()
    "},
            ),
            (
                "p/__init__.py",
                indoc! {"
        def f() -> None:
            print(__pth__)
        if __name__ == 'z':
            __pth__ = 1
    "},
            ),
            (
                "q.py",
                indoc! {"
        def f() -> None:
            print(__pth__)
        if __name__ == 'z':
            __pth__ = 1
    "},
            ),
        ],
    );
}

#[test]
fn the_name_error_of_a_module_does_not_suggest_path() {
    same_as_cpython_files(
        "the_name_error_of_a_module_does_not_suggest_path",
        &[
            (
                "main.py",
                indoc! {"
        import q
        q.f()
    "},
            ),
            (
                "q.py",
                indoc! {"
        def f() -> None:
            print(__pth__)
        if __name__ == 'z':
            __pth__ = 1
    "},
            ),
        ],
    );
}

#[test]
fn the_attribute_error_of_a_package_named_as_one_of_the_library() {
    same_as_cpython_files(
        "the_attribute_error_of_a_package_named_as_one_of_the_library",
        &[
            (
                "main.py",
                indoc! {"
        import queue.x
        print(queue.x.n, queue.k)
    "},
            ),
            (
                "queue/__init__.py",
                indoc! {"
        if __name__ == 'z':
            k = 1
    "},
            ),
            ("queue/x.py", "n = 1\n"),
        ],
    );
}

#[test]
fn the_traceback_of_a_package_that_raises() {
    same_as_cpython_files(
        "the_traceback_of_a_package_that_raises",
        &[
            ("main.py", "import p.x.y\n"),
            (
                "p/__init__.py",
                indoc! {"
        def f() -> None:
            raise ValueError('a')
        f()
    "},
            ),
            ("p/x/__init__.py", ""),
            ("p/x/y.py", ""),
        ],
    );
}

#[test]
fn the_traceback_of_a_module_of_a_package_that_raises() {
    same_as_cpython_files(
        "the_traceback_of_a_module_of_a_package_that_raises",
        &[
            ("main.py", "import p.x.y\n"),
            ("p/__init__.py", ""),
            ("p/x/__init__.py", ""),
            ("p/x/y.py", "raise ValueError('y')\n"),
        ],
    );
}

#[test]
fn the_traceback_of_a_from_import_that_loads_a_module() {
    same_as_cpython_files(
        "the_traceback_of_a_from_import_that_loads_a_module",
        &[
            (
                "main.py",
                indoc! {"
        def main() -> None:
            pass
        x = 1; from p import (a,
          y)
    "},
            ),
            ("p/__init__.py", ""),
            ("p/a.py", "print('a')\n"),
            ("p/y.py", "raise ValueError('y')\n"),
        ],
    );
}

#[test]
fn a_from_import_loads_every_module_before_it_binds_a_name() {
    same_as_cpython_files(
        "a_from_import_loads_every_module_before_it_binds_a_name",
        &[
            (
                "main.py",
                indoc! {"
        def show() -> None:
            print(s1.__name__)
            print(s2.__name__)
        try:
            from p import s1, nope, s2
        except ImportError as e:
            print(e)
            show()
    "},
            ),
            (
                "p/__init__.py",
                indoc! {"
        if __name__ == 'z':
            nope = 1
    "},
            ),
            ("p/s1.py", "print('s1')\n"),
            ("p/s2.py", "print('s2')\n"),
        ],
    );
}

#[test]
fn the_exception_of_a_package_is_a_context() {
    same_as_cpython_files(
        "the_exception_of_a_package_is_a_context",
        &[
            (
                "main.py",
                indoc! {"
        try:
            import p.x
        except ValueError as e:
            try:
                raise
            except ValueError:
                raise KeyError('k')
    "},
            ),
            ("p/__init__.py", "raise ValueError('a')\n"),
            ("p/x.py", ""),
        ],
    );
}

#[test]
fn the_traceback_of_a_call_through_a_package_on_many_lines() {
    same_as_cpython_files(
        "the_traceback_of_a_call_through_a_package_on_many_lines",
        &[
            (
                "main.py",
                indoc! {"
        import p.x
        (p
         .x
         .f(1))
    "},
            ),
            ("p/__init__.py", ""),
            (
                "p/x.py",
                indoc! {"
        def f(n: int) -> None:
            raise ValueError(n)
    "},
            ),
        ],
    );
}

#[test]
fn the_attribute_error_through_a_package_on_many_lines() {
    same_as_cpython_files(
        "the_attribute_error_through_a_package_on_many_lines",
        &[
            (
                "main.py",
                indoc! {"
        import p.x
        (p
         .x
         .n)
    "},
            ),
            ("p/__init__.py", ""),
            (
                "p/x.py",
                indoc! {"
        if __name__ == 'z':
            n = 1
    "},
            ),
        ],
    );
}

/// CPython counts the frames of `importlib`, and an import of a module that
/// loads its package has more of them.
#[test]
fn the_import_of_a_package_takes_frames_of_the_limit_of_the_recursion() {
    same_as_cpython_files(
        "the_import_of_a_package_takes_frames_of_the_limit_of_the_recursion",
        &[
            (
                "main.py",
                indoc! {"
        d = [0]
        def count(n: int) -> None:
            d[0] = n
            count(n + 1)
        def run(s: str) -> None:
            try:
                count(1)
            except RecursionError:
                print(s, d)
        run('main')
        try:
            import p.x.y
        except RecursionError as e:
            print('r')
        run('main')
        from p.x import z, w
        run('main')
        try:
            import q.r.s
        except ValueError:
            run('v')
        try:
            from q2 import s
        except ValueError:
            run('v2')
        run('main')
    "},
            ),
            (
                "cnt.py",
                indoc! {"
        d = [0]
        def count(n: int) -> None:
            d[0] = n
            count(n + 1)
        def run(s: str) -> None:
            try:
                count(1)
            except RecursionError:
                print(s, d)
    "},
            ),
            (
                "p/__init__.py",
                indoc! {"
        from cnt import run
        run('p')
    "},
            ),
            (
                "p/x/__init__.py",
                indoc! {"
        from cnt import run
        run('p.x')
    "},
            ),
            (
                "p/x/y.py",
                indoc! {"
        from cnt import run
        run('p.x.y')
    "},
            ),
            (
                "p/x/z.py",
                indoc! {"
        from cnt import run
        run('p.x.z')
    "},
            ),
            (
                "p/x/w/__init__.py",
                indoc! {"
        from cnt import run
        run('p.x.w')
    "},
            ),
            ("q/__init__.py", "raise ValueError('a')\n"),
            ("q/r/__init__.py", ""),
            ("q/r/s.py", ""),
            ("q2/__init__.py", ""),
            ("q2/s.py", "raise ValueError('b')\n"),
        ],
    );
}

#[test]
fn a_module_stays_loaded_after_its_package_raises() {
    same_as_cpython_files(
        "a_module_stays_loaded_after_its_package_raises",
        &[
            (
                "main.py",
                indoc! {"
        try:
            import a
        except ValueError as e:
            print(e)
        from a.b import n
        print(n)
    "},
            ),
            (
                "a/__init__.py",
                indoc! {"
        import a.b
        raise ValueError('a')
    "},
            ),
            ("a/b.py", "n = 1\n"),
        ],
    );
}

#[test]
fn a_second_import_of_a_package_that_raised_stops_the_program() {
    stops_with(
        "a_second_import_of_a_package_that_raised_stops_the_program",
        &[
            (
                "main.py",
                indoc! {"
        try:
            import a
        except ValueError as e:
            print(e)
        import a.b
    "},
            ),
            (
                "a/__init__.py",
                indoc! {"
        import a.b
        print('a')
        raise ValueError('a')
    "},
            ),
            ("a/b.py", "n = 1\n"),
        ],
        "a\na\n",
        "the program imports again a module whose code raised an exception",
    );
}

#[test]
fn an_import_with_as_through_a_package_that_raised_stops_the_program() {
    stops_with(
        "an_import_with_as_through_a_package_that_raised_stops_the_program",
        &[
            (
                "main.py",
                indoc! {"
        try:
            import a.b
        except ValueError as e:
            print(e)
        import a.b.c
        print(a.__name__)
        try:
            print(a.b.c.n)
        except AttributeError as e:
            print(e)
        import a.b.c as z
    "},
            ),
            ("a/__init__.py", ""),
            (
                "a/b/__init__.py",
                indoc! {"
        import a.b.c
        raise ValueError('b')
    "},
            ),
            ("a/b/c.py", "n = 1\n"),
        ],
        "b\na\nmodule 'a' has no attribute 'b'\n",
        "the program imports again a module whose code raised an exception",
    );
}

#[test]
fn a_second_import_of_a_module_of_a_package_that_raised_stops_the_program() {
    stops_with(
        "a_second_import_of_a_module_of_a_package_that_raised_stops_the_program",
        &[
            (
                "main.py",
                indoc! {"
        import a
        print('ok', a.t)
        from a import b
    "},
            ),
            (
                "a/__init__.py",
                indoc! {"
        t = 1
        try:
            import a.b
        except ValueError as e:
            print(e)
    "},
            ),
            (
                "a/b.py",
                indoc! {"
        print('b')
        raise ValueError('b')
    "},
            ),
        ],
        "b\nb\nok 1\n",
        "the program imports again a module whose code raised an exception",
    );
}

/// CPython gives the name of a module to its package when the module loads,
/// so the value of the name depends on the order of the imports.
#[test]
fn a_package_that_binds_the_name_of_its_module_is_refused() {
    let typed = |base: &str, body: &str| {
        formatdoc! {"
            from typing import {base}


            class Xx({base}):
                {body}
        "}
    };
    let cases = [
        (
            "from p.Xx import f as Xx\n".to_owned(),
            "a name of two imports",
        ),
        ("import math as Xx\n".to_owned(), "a name of two imports"),
        (
            "Xx = 1\n".to_owned(),
            "a name of an import and of a variable",
        ),
        ("Xx = None\n".to_owned(), "a variable of this type: None"),
        (
            "Xx = int | str\n".to_owned(),
            "a name of an import and of a variable",
        ),
        (
            "type Xx = int\n".to_owned(),
            "a name of an import and of a variable",
        ),
        (
            indoc! {"
                class Xx:
                    pass
            "}
            .to_owned(),
            "a name of an import and of a class",
        ),
        (
            typed("Protocol", "def f(self) -> int: ..."),
            "a name of an import and of a variable",
        ),
        (
            typed("TypedDict", "n: int"),
            "a name of an import and of a variable",
        ),
        (
            indoc! {"
                from p import Xx
                del Xx
            "}
            .to_owned(),
            "a name of an import as a value",
        ),
    ];
    for (i, (package, what)) in cases.iter().enumerate() {
        let files = [
            ("main.py", "import p.Xx\n"),
            ("p/__init__.py", package.as_str()),
            ("p/Xx.py", "f = 1\n"),
        ];
        assert_eq!(
            unsupported_files(&format!("package_name_{i}"), &files),
            *what
        );
    }
}
