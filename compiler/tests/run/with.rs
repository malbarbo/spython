//! `with`.

use indoc::indoc;

use super::same_as_cpython;

/// The `__exit__` runs at each way out of the body. It gets the class, the
/// exception and a traceback when the body raises, and keeps the exception
/// from going on when it gives a true value. Each item of a `with` goes
/// inside the one before it.
#[test]
fn the_exit_runs_at_each_way_out_of_the_body() {
    same_as_cpython(
        "the_exit_runs_at_each_way_out_of_the_body",
        indoc! {"
            class C:
                def __init__(self, name: str, suppress: bool) -> None:
                    self.name = name
                    self.suppress = suppress

                def __enter__(self) -> tuple[str, int]:
                    print('enter', self.name)
                    return (self.name, len(self.name))

                def __exit__(
                    self,
                    kind: type[BaseException] | None,
                    value: BaseException | None,
                    tb: object,
                ) -> bool:
                    print('exit', self.name, kind, value, type(tb).__name__, repr(tb)[:21])
                    return self.suppress


            class Quiet:
                def __enter__(self) -> None:
                    print('quiet enter')

                def __exit__(self, a: object, b: object, c: object) -> None:
                    print('quiet exit', a, b)


            with C('a', False) as (n, k):
                print(n, k)

            with C('b', True):
                raise ValueError('suppressed')
            print('after b')

            try:
                with C('c', False) as t:
                    print(t)
                    raise KeyError('c')
            except KeyError as e:
                print('caught', repr(e))

            with C('d', False) as d, Quiet():
                print(d)

            with (
                C('e', True) as e1,
                C('f', False) as f1,
            ):
                print(e1, f1)
                raise TypeError('x')


            def f(x: int) -> int:
                with C('g', False):
                    if x > 0:
                        return x
                return -1


            print(f(3), f(-3))

            for i in range(4):
                with Quiet():
                    if i == 1:
                        continue
                    if i == 3:
                        break
                    print('loop', i)


            class Raising:
                def __init__(self, where: str) -> None:
                    self.where = where

                def __enter__(self) -> int:
                    if self.where == 'enter':
                        raise RuntimeError('in enter')
                    return 1

                def __exit__(self, a: object, b: object, c: object) -> bool:
                    print('raising exit', a)
                    if self.where == 'exit':
                        raise RuntimeError('in exit')
                    return False


            for where in ['enter', 'exit', 'none']:
                try:
                    with Raising(where) as r:
                        print('body', r)
                        raise ValueError(where)
                except Exception as ex:
                    print('got', type(ex).__name__, ex)

            try:
                with C('h', False), Raising('enter'):
                    print('never')
            except RuntimeError as ex:
                print('second enter', ex)


            def g() -> int:
                with Quiet():
                    return 1


            print(g())
            with Quiet():
                raise ValueError('end')
        "},
    );
}

/// The frame of an `__exit__` that raises points at the expression of the
/// item, and the traceback shows the exception of the body as its context.
#[test]
fn an_exit_that_raises_has_the_body_exception_as_context() {
    same_as_cpython(
        "an_exit_that_raises_has_the_body_exception_as_context",
        indoc! {"
            class Q:
                def __init__(self) -> None:
                    self.n = 0

                def __enter__(self) -> int:
                    self.n += 1
                    return self.n

                def __exit__(self, a: object, b: object, c: object) -> None:
                    print('exit', a)


            class Holder:
                def __init__(self) -> None:
                    with Q() as v:
                        self.v = v
                    print('holder', self.v)


            def outer() -> int:
                with Q() as x:
                    y = x * 10

                def inner() -> int:
                    return x + y

                return inner()


            Holder()
            print(outer())


            class Bad:
                def __enter__(self) -> int:
                    return 1

                def __exit__(self, a: object, b: object, c: object) -> bool:
                    raise RuntimeError('from exit')


            def h() -> None:
                with (
                    Q(),
                    Bad()
                ):
                    raise ValueError('body')


            h()
        "},
    );
}

/// A `def` and a `lambda` inside the body capture the target, and an
/// `__init__` assigns fields inside the body.
#[test]
fn a_body_of_a_with_binds_names_and_fields() {
    same_as_cpython(
        "a_body_of_a_with_binds_names_and_fields",
        indoc! {"
            from typing import Callable


            class Q:
                def __enter__(self) -> int:
                    return 5

                def __exit__(self, a: object, b: object, c: object) -> None:
                    print('exit')


            class Holder:
                def __init__(self) -> None:
                    self.w = 0
                    with Q() as v:
                        self.v = v
                        self.w = v + 1
                    print('holder', self.v, self.w)


            def outer() -> Callable[[], int]:
                n = 1
                with Q() as x:
                    def inner() -> int:
                        return n + x

                    f = lambda: n * x
                    n = 2
                print(f())
                return inner


            Holder()
            print(outer()())
        "},
    );
}

/// A dataclass is a context manager too.
#[test]
fn a_dataclass_is_a_context_manager() {
    same_as_cpython(
        "a_dataclass_is_a_context_manager",
        indoc! {"
            from dataclasses import dataclass


            @dataclass
            class D:
                name: str

                def __enter__(self) -> str:
                    return self.name

                def __exit__(self, a: object, b: object, c: object) -> bool:
                    print('exit', self.name, a)
                    return True


            with D('x') as s:
                print(s)
                raise IndexError(3)
            print('done')
        "},
    );
}

/// A limit of spython ends the program without the `__exit__`, which could
/// drop it.
#[test]
fn a_limit_of_spython_skips_the_exit() {
    let output = super::run(
        "a_limit_of_spython_skips_the_exit",
        indoc! {"
            class Q:
                def __enter__(self) -> None:
                    print('enter')

                def __exit__(self, a: object, b: object, c: object) -> bool:
                    print('exit')
                    return True


            for n in ['1', '1073741824']:
                with Q():
                    print(int(n))
        "},
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "enter\n1\nexit\nenter\n"
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stderr).lines().last(),
        Some(
            "spython: the result of int does not fit in an int, which goes from \
             -1073741824 to 1073741823"
        )
    );
}

/// An `__enter__` that gives `None` gives it to the target, which may hold
/// other values too, in a function, in the module, or as a `global`.
#[test]
fn an_enter_of_none_gives_none_to_the_target() {
    same_as_cpython(
        "an_enter_of_none_gives_none_to_the_target",
        indoc! {"
            class Q:
                def __enter__(self) -> None:
                    print('enter')

                def __exit__(self, a: object, b: object, c: object) -> None:
                    print('exit')


            def f() -> None:
                x: int | None = 1
                with Q() as x:
                    print(x)
                print(x is None)
                w = 5
                print(w)
                with Q() as w:
                    print(w)


            def g() -> None:
                global v
                with Q() as v:
                    print(v)


            v = 5
            g()
            print(v)
            x: int | None = 1
            with Q() as x:
                print(x)
            print(x is None)
            w = 5
            print(w)
            with Q() as w:
                print(w)
            f()
        "},
    );
}

/// A bare `raise` in `__exit__` raises the exception of the body again,
/// and without one the exception of the handler around the `with`.
#[test]
fn a_bare_raise_in_exit_raises_the_handled_exception() {
    same_as_cpython(
        "a_bare_raise_in_exit_raises_the_handled_exception",
        indoc! {"
            class C:
                def __enter__(self) -> 'C':
                    return self

                def __exit__(self, a: object, b: object, c: object) -> None:
                    print('exit', a is None)
                    raise


            try:
                with C():
                    raise KeyError('k')
            except KeyError as e:
                print('caught', repr(e))
                try:
                    with C():
                        print('body')
                except KeyError as e:
                    print('again', repr(e))
            with C():
                print('last')
        "},
    );
}
