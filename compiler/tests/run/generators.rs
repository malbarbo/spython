//! The functions with `yield`.

use std::fmt::Write;

use indoc::{formatdoc, indoc};

use super::{path, run, same_as_cpython, succeeds_as_cpython, unsupported_at};

#[test]
fn a_function_with_yield_gives_its_items() {
    same_as_cpython(
        "a_function_with_yield_gives_its_items",
        indoc! {"
            from typing import Iterator
            def count(n: int) -> Iterator[int]:
                i = 0
                while i < n:
                    yield i
                    i += 1
                print('end')
            for x in count(3):
                print(x)
            g = count(2)
            print(next(g), next(g), next(g, None), next(g, None))
            print(list(count(4)), sum(count(5)), max(count(3)))
            a, b = list(count(2))
            print(a, b)
            print(*list(count(2)))
            print([x * 2 for x in count(3)], dict(zip(count(2), 'ab')), sorted(count(3), reverse=True))
        "},
    );
}

#[test]
fn a_parameter_keeps_its_last_value_after_a_yield() {
    same_as_cpython(
        "a_parameter_keeps_its_last_value_after_a_yield",
        indoc! {"
            from typing import Iterator
            def g(a: int, b: str, c: tuple[int, int], *xs: int, k: float = 1.5) -> Iterator[str]:
                yield f'{a} {b} {c} {xs} {k}'
                a += 1
                yield f'{a} {b} {c} {xs} {k}'
                for k in (2.5, 3.5):
                    yield f'{a} {b} {c} {xs} {k}'
                for a in range(2):
                    yield f'{a} {b} {c} {xs} {k}'
                b, c = 'y', (a, 7)
                yield f'{a} {b} {c} {xs} {k}'
                f = lambda: xs
                yield f'{f()}'
                del xs
                yield f'{a} {b} {c} {k}'
                yield f'{f()}'
            for s in g(1, 'x', (1, 2), 3, 4):
                print(s)
        "},
    );
}

#[test]
fn a_yield_in_each_statement_goes_on_after_it() {
    same_as_cpython(
        "a_yield_in_each_statement_goes_on_after_it",
        indoc! {"
            from typing import Iterator
            def f(n: int, s: str) -> Iterator[str]:
                yield 'a'
                if n > 1:
                    yield 'b'
                    if n > 2:
                        yield 'c'
                    else:
                        yield 'd'
                    yield 'e'
                elif n == 1:
                    yield 'one'
                else:
                    yield 'z'
                    yield 'z2'
                for i in range(n):
                    if i == 2:
                        continue
                    yield s + str(i)
                    for j in range(i, -1, -1):
                        yield f'{i}{j}'
                        if j == 1:
                            break
                    else:
                        yield 'else'
                        yield 'else2'
                else:
                    yield 'done'
                for c in s:
                    yield c
                    if c == 'q':
                        return
                while n > 0:
                    n -= 1
                    yield str(n)
                else:
                    yield 'w'
                for k, v in {'x': 1, 'y': 2}.items():
                    yield k
                    yield str(v)
                for p in [1, 2]:
                    yield str(p)
            for n in range(5):
                print(list(f(n, 'xyz')), list(f(n, 'pqr')))
        "},
    );
}

#[test]
fn a_loop_with_yield_takes_break_continue_and_return() {
    same_as_cpython(
        "a_loop_with_yield_takes_break_continue_and_return",
        indoc! {"
            from typing import Iterator
            def g(n: int) -> Iterator[int]:
                if False:
                    yield 5
                while True:
                    n += 1
                    if n > 3:
                        return
                    if n == 2:
                        continue
                    yield n
                    while n:
                        if n > 1:
                            break
                        yield 100
                        n += 5
                        break
                    else:
                        yield 7
            print(list(g(0)), list(g(-3)), list(g(2)))
        "},
    );
}

#[test]
fn a_generator_gives_items_of_each_type() {
    same_as_cpython(
        "a_generator_gives_items_of_each_type",
        indoc! {"
            from typing import Iterator
            from dataclasses import dataclass
            @dataclass
            class P:
                x: int
            def ints() -> Iterator[int]:
                yield 1
            def floats() -> Iterator[float]:
                yield 1.5
                yield 2
            def bools() -> Iterator[bool]:
                yield True
            def pairs() -> Iterator[tuple[int, str]]:
                yield 1, 'a'
                x = (2, 'b')
                yield x
            def unions() -> Iterator[int | str | None]:
                yield 1
                yield 'a'
                yield None
            def objs() -> Iterator[P]:
                p = P(1)
                yield p
                p.x = 5
                yield p
            def lists() -> Iterator[list[int]]:
                xs: list[int] = []
                for i in range(3):
                    xs.append(i)
                    yield xs
                yield []
                yield [1, 2]
            print(list(ints()), list(floats()), list(bools()), list(pairs()), list(unions()), list(objs()), list(lists()))
            for a, b in pairs():
                print(a, b)
            for u in unions():
                if u is None:
                    print('none')
                else:
                    print(u)
            for q in floats():
                print(q + 1)
            for o in objs():
                print(o.x)
            for b in bools():
                print(b)
        "},
    );
}

#[test]
fn a_generator_changes_a_variable_that_a_function_captures() {
    same_as_cpython(
        "a_generator_changes_a_variable_that_a_function_captures",
        indoc! {"
            from typing import Iterator, Callable
            def g(n: int, m: int = 3) -> Iterator[Callable[[], int]]:
                def inc() -> int:
                    return n + 1
                yield inc
                n += 10
                yield inc
                m = 7
                k = n + m
                yield lambda: k
                k = 100
                yield inc
            for h in g(1):
                print(h())
            hs = list(g(1, 2))
            print([h() for h in hs])
        "},
    );
}

#[test]
fn a_def_inside_a_function_may_have_yield() {
    same_as_cpython(
        "a_def_inside_a_function_may_have_yield",
        indoc! {"
            from typing import Iterator, Callable
            def outer(a: int) -> Callable[[], Iterator[int]]:
                b = 1
                def inner(c: int = 2) -> Iterator[int]:
                    for i in range(b, a):
                        yield i * c + b
                b = 2
                return inner
            i = outer(6)
            print(list(i()), list(i()))
            x1 = i()
            print(x1 is iter(x1))
            def rec() -> Iterator[int]:
                def down(n: int) -> Iterator[int]:
                    yield n
                    if n > 0:
                        for x in down(n - 1):
                            yield x
                for y in down(3):
                    yield y * 2
            print(list(rec()))
        "},
    );
}

#[test]
fn a_generator_takes_args_and_kwargs() {
    same_as_cpython(
        "a_generator_takes_args_and_kwargs",
        indoc! {"
            from typing import Iterator
            def deflt(*args: int, k: str = 'k', **kw: int) -> Iterator[str]:
                for a in args:
                    yield str(a)
                    if a == 2:
                        break
                yield k
                for n, v in kw.items():
                    yield n + str(v)
                yield str(args)
            print(list(deflt(1, 2, 5, z=3)), list(deflt()))
            def al(*args: int | str) -> Iterator[str]:
                for a in args:
                    yield str(a)
                    yield '!'
            print(list(al(1, 'a', 3)))
        "},
    );
}

#[test]
fn two_generators_of_a_function_keep_their_own_locals() {
    same_as_cpython(
        "two_generators_of_a_function_keep_their_own_locals",
        indoc! {"
            from typing import Iterator
            def two(x: int) -> Iterator[int]:
                yield x
                x = x * 2
                yield x
                del x
                y = 1
                yield y
            s, t = two(1), two(5)
            print(next(s), next(t), next(s), next(t), next(s), next(t), next(s, -1))
        "},
    );
}

#[test]
fn a_generator_runs_other_code_between_its_yields() {
    same_as_cpython(
        "a_generator_runs_other_code_between_its_yields",
        indoc! {"
            from typing import Iterator
            import math
            def g(xs: list[int]) -> Iterator[list[int]]:
                for x in xs:
                    yield [y * x for y in xs if y > 1]
                    ys = [x, x + 1]
                    yield ys[::-1]
                    a, (b, c) = x, (x + 1, x + 2)
                    yield [a, b, c]
                s = sum(x * x for x in xs)
                yield [s]
                yield [s + 1]
            print(list(g([1, 2, 3])))
            def tern(x: int | None) -> Iterator[str]:
                yield 'n' if x is None else str(x + 1)
                if x is not None:
                    yield 'v'
                    yield str(x * 2)
                try:
                    z = int('q')
                except ValueError as e:
                    z = 5
                    print(e)
                finally:
                    print('f')
                yield str(z)
            print(list(tern(None)), list(tern(3)))
        "},
    );
}

#[test]
fn a_generator_gives_tuples() {
    same_as_cpython(
        "a_generator_gives_tuples",
        indoc! {"
            from typing import Iterator
            def g() -> Iterator[tuple[str, int]]:
                for i, (a, b) in enumerate(zip('abc', [1, 2, 3])):
                    t = (a, b + i)
                    yield t
                    u = (t[1], t[0])
                    yield u[1], u[0]
            for s, n in g():
                print(s, n)
            print(dict(g()), [*g()][:2], set(g()) == set(g()))
            first, *rest = list(g())
            print(first, rest)
            print(sorted(g(), key=lambda p: -p[1])[0], any(n > 4 for _, n in g()), ''.join(s for s, _ in g()))
            it = g()
            for p in it:
                break
            print(list(it)[0], list(filter(None, g()))[0], list(reversed(list(g())))[0], frozenset(g()) == set(g()), tuple(g())[1])
        "},
    );
}

#[test]
fn a_method_may_have_yield() {
    same_as_cpython(
        "a_method_may_have_yield",
        indoc! {"
            from typing import Iterator, Iterable, Protocol
            class T:
                def __init__(self, v: int, l: 'T | None' = None, r: 'T | None' = None) -> None:
                    self.v = v
                    self.l = l
                    self.r = r
                def __iter__(self) -> Iterator[int]:
                    if self.l is not None:
                        for x in self.l:
                            yield x
                    yield self.v
                    if self.r is not None:
                        for x in self.r:
                            yield x
                def walk(self, d: int = 0) -> Iterator[tuple[int, int]]:
                    yield d, self.v
                    for c in (self.l, self.r):
                        if c is not None:
                            for p in c.walk(d + 1):
                                yield p
                @staticmethod
                def s(n: int) -> Iterator[int]:
                    yield n
                @classmethod
                def c(cls, n: int) -> Iterator['T']:
                    yield cls(n)
                @property
                def p(self) -> Iterator[int]:
                    yield self.v
            class U(T):
                def walk(self, d: int = 0) -> Iterator[tuple[int, int]]:
                    yield -1, -1
                    for x in super().walk(d):
                        yield x
            t = T(4, T(2, T(1), T(3)), U(6, T(5)))
            print(list(t), list(t.walk()), list(T.s(3)), [u.v for u in T.c(9)], list(t.p), 5 in t)
            class HasWalk(Protocol):
                def walk(self, d: int = 0) -> Iterator[tuple[int, int]]: ...
            def w(h: HasWalk) -> int:
                return sum(a for a, _ in h.walk(1))
            print(w(t), w(U(1)))
            def total(xs: Iterable[int]) -> int:
                n = 0
                for x in xs:
                    n += x
                return n
            print(total(t), total(T.s(8)), total([1]))
            class N(Protocol):
                def __next__(self) -> int: ...
            def nx(n: N) -> int:
                return next(n)
            print(nx(T.s(8)))
        "},
    );
}

#[test]
fn an_exception_ends_a_generator() {
    same_as_cpython(
        "an_exception_ends_a_generator",
        indoc! {"
            from typing import Iterator
            def g(n: int) -> Iterator[int]:
                yield 1
                yield 10 // n
                yield 3
            a = g(0)
            print(next(a))
            try:
                next(a)
            except ZeroDivisionError as e:
                print(e)
            print(list(a), next(a, 'x'))
            for v in g(0):
                print(v)
        "},
    );
}

#[test]
fn a_stop_iteration_in_a_generator_is_a_runtime_error() {
    same_as_cpython(
        "a_stop_iteration_in_a_generator_is_a_runtime_error",
        indoc! {"
            from typing import Iterator
            def g() -> Iterator[int]:
                yield 1
                raise StopIteration(3)
            def h(it: Iterator[int]) -> Iterator[int]:
                while True:
                    yield next(it)
            try:
                list(h(iter([1])))
            except RuntimeError as e:
                print(repr(e), repr(e.__cause__), repr(e.__context__))
            for v in g():
                print(v)
        "},
    );
}

#[test]
fn a_generator_does_not_run_inside_itself() {
    same_as_cpython(
        "a_generator_does_not_run_inside_itself",
        indoc! {"
            from typing import Iterator
            gs: list[Iterator[int]] = []
            def g() -> Iterator[int]:
                yield 1
                yield next(gs[0])
            gs.append(g())
            print(next(gs[0]))
            try:
                next(gs[0])
            except ValueError as e:
                print(e)
            print(list(gs[0]))
            gs[0] = g()
            list(gs[0])
        "},
    );
}

#[test]
fn next_past_the_end_of_a_generator_raises() {
    same_as_cpython(
        "next_past_the_end_of_a_generator_raises",
        indoc! {"
            from typing import Iterator
            def g() -> Iterator[int]:
                return
                yield
            def h(b: bool) -> Iterator[int]:
                if b:
                    return None
                yield 1
            print(list(g()), list(h(True)), list(h(False)))
            x = h(False)
            next(x)
            try:
                next(x)
            except StopIteration as e:
                print(repr(e), e.__context__)
            next(x)
        "},
    );
}

#[test]
fn a_generator_counts_in_the_depth_of_the_recursion() {
    same_as_cpython(
        "a_generator_counts_in_the_depth_of_the_recursion",
        indoc! {"
            from typing import Iterator
            def r(n: int) -> Iterator[int]:
                if n == 0:
                    yield 0
                    return
                for x in r(n - 1):
                    yield x + 1
            print(list(r(997)))
            print(list(r(998)))
        "},
    );
}

#[test]
fn a_generator_past_the_depth_of_the_recursion_raises() {
    same_as_cpython(
        "a_generator_past_the_depth_of_the_recursion_raises",
        indoc! {"
            from typing import Iterator
            def r(n: int) -> Iterator[int]:
                if n == 0:
                    yield 0
                    return
                for x in r(n - 1):
                    yield x + 1
            def f(n: int) -> Iterator[int]:
                if n == 0:
                    return r(0)
                return f(n - 1)
            print(list(f(997)))
            try:
                list(r(2000))
            except RecursionError as e:
                print(e)
            print(list(r(10)))
            print(list(f(998)))
        "},
    );
}

#[test]
fn a_generator_sees_the_exception_that_its_caller_handles() {
    same_as_cpython(
        "a_generator_sees_the_exception_that_its_caller_handles",
        indoc! {"
            from typing import Iterator
            def g() -> Iterator[int]:
                yield 1
                try:
                    raise KeyError('k')
                except KeyError as e:
                    print(repr(e.__context__))
                yield 2
                raise TypeError('t')
            a = g()
            next(a)
            try:
                raise ValueError('v')
            except ValueError:
                print(next(a))
            try:
                raise OSError('o')
            except OSError:
                next(a)
        "},
    );
}

#[test]
fn a_generator_reads_a_variable_without_a_value() {
    same_as_cpython(
        "a_generator_reads_a_variable_without_a_value",
        indoc! {"
            from typing import Iterator
            def g(n: int) -> Iterator[int]:
                yield 1
                if n > 0:
                    valor = n
                yield 2
                yield valor  # ty: ignore
            print(list(g(1)))
            print(list(g(0)))
        "},
    );
}

#[test]
fn a_generator_and_its_caller_change_a_global() {
    same_as_cpython(
        "a_generator_and_its_caller_change_a_global",
        indoc! {"
            from typing import Iterator
            total = 0
            def g() -> Iterator[int]:
                global total
                for i in range(3):
                    total += i
                    yield total
            for x in g():
                total += 10
                print(x, total)
            xs = [1, 2]
            def h() -> Iterator[int]:
                for i in range(3):
                    yield len(xs)
            xs += h()
            xs.extend(h())
            print(xs)
            f = g
            print(list(f()), list(map(str, h())), ','.join(str(x) for x in h()))
            def step(a: int, b: int, c: int) -> Iterator[int]:
                for i in range(a, b, c):
                    yield i
                    yield -i
            print(list(step(0, 5, 2)), list(step(5, 0, -2)))
            list(step(1, 2, 0))
        "},
    );
}

#[test]
fn a_generator_raises_inside_a_repr() {
    same_as_cpython(
        "a_generator_raises_inside_a_repr",
        indoc! {"
            from typing import Iterator
            class A:
                def __repr__(self) -> str:
                    return 'A' + str(list(self.parts()))
                def parts(self) -> Iterator[int]:
                    yield 1
                    raise StopIteration
            try:
                print([A()])
            except RuntimeError as e:
                print(e)
            xs: list[object] = []
            xs.append(xs)
            print(xs)
        "},
    );
}

#[test]
fn exit_in_a_generator_ends_the_program() {
    same_as_cpython(
        "exit_in_a_generator_ends_the_program",
        indoc! {"
            from typing import Iterator
            def g() -> Iterator[int]:
                yield 1
                exit(3)
            for x in g():
                print(x)
        "},
    );
}

#[test]
fn the_repr_of_a_generator_has_its_qualified_name() {
    same_as_cpython(
        "the_repr_of_a_generator_has_its_qualified_name",
        indoc! {"
            from typing import Iterator, Callable
            def g() -> Iterator[int]:
                yield 1
            class C:
                def m(self) -> Iterator[int]:
                    yield 1
            def o() -> Iterator[int]:
                def i() -> Iterator[int]:
                    yield 1
                return i()
            def n(x: object) -> str:
                return repr(x).split(' at ')[0]
            print(n(g()), n(C().m()), n(o()))
        "},
    );
}

/// A function whose every statement needs a hidden variable and a `yield`
/// makes a module whose size grows with the number of statements.
#[test]
fn a_generator_may_have_many_yields() {
    let mut body = String::new();
    for i in 0..1500 {
        writeln!(body, "    yield {i}").expect("a write to a String");
        writeln!(body, "    n += {i}").expect("a write to a String");
    }
    same_as_cpython(
        "a_generator_may_have_many_yields",
        &formatdoc! {"
            from typing import Iterator


            def g(n: int) -> Iterator[int]:
            {body}


            print(sum(g(1)))
        "},
    );
}

#[test]
fn some_generators_are_unsupported() {
    for (source, what, at) in [
        (
            indoc! {"
                from typing import Iterator
                def g() -> Iterator[int]:
                    try:
                        yield 1
                    finally:
                        pass
            "},
            "a yield in a try with a finally",
            "yield 1",
        ),
        (
            indoc! {"
                from typing import Iterator
                def g() -> Iterator[int]:
                    try:
                        pass
                    finally:
                        yield 1
            "},
            "a yield in a try with a finally",
            "yield 1",
        ),
        (
            indoc! {"
                from typing import Iterator
                def g() -> Iterator[int]:
                    try:
                        yield 1
                    except:
                        pass
            "},
            "a yield in a try that catches GeneratorExit",
            "yield 1",
        ),
        (
            indoc! {"
                from typing import Iterator
                def g() -> Iterator[int]:
                    try:
                        yield 1
                    except BaseException:
                        pass
            "},
            "a yield in a try that catches GeneratorExit",
            "yield 1",
        ),
        (
            indoc! {"
                from typing import Iterator
                def g() -> Iterator[int]:
                    try:
                        yield 1
                    except (ValueError, GeneratorExit):
                        pass
            "},
            "a yield in a try that catches GeneratorExit",
            "yield 1",
        ),
        (
            indoc! {"
                from typing import Iterator
                def g() -> Iterator[int]:
                    try:
                        try:
                            pass
                        except ValueError:
                            yield 1
                    except BaseException:
                        pass
            "},
            "a yield in a try that catches GeneratorExit",
            "yield 1",
        ),
        (
            indoc! {"
                from typing import Iterator
                V = ValueError
                def g() -> Iterator[int]:
                    try:
                        yield 1
                    except V:
                        pass
            "},
            "a yield in a try with a variable as the class of an except",
            "yield 1",
        ),
        (
            indoc! {"
                from typing import Iterator
                def g() -> Iterator[int]:
                    global e
                    try:
                        pass
                    except ValueError as e:
                        yield 1
            "},
            "a yield in an except with a name that other code reads",
            "yield 1",
        ),
        (
            indoc! {"
                from typing import Iterator
                def g() -> Iterator[int]:
                    try:
                        pass
                    except ValueError as e:
                        def f() -> None:
                            print(e)
                        f()
                        yield 1
            "},
            "a yield in an except with a name that other code reads",
            "yield 1",
        ),
        (
            indoc! {"
                from typing import Iterator
                class M:
                    def __enter__(self) -> None:
                        pass
                    def __exit__(self, a: object, b: object, c: object) -> None:
                        pass
                def g() -> Iterator[int]:
                    with M():
                        yield 1
            "},
            "a yield in a with",
            "yield 1",
        ),
        (
            indoc! {"
                from typing import Iterator
                def g() -> Iterator[int]:
                    try:
                        yield from [1]
                    finally:
                        print()
            "},
            "a yield in a try with a finally",
            "yield from [1]",
        ),
        (
            indoc! {"
                from typing import Iterator
                def g() -> Iterator[int]:
                    print((yield 1))
            "},
            "this expression",
            "yield 1",
        ),
    ] {
        assert_eq!(unsupported_at(source), (what.to_owned(), at), "{source}");
    }
}

#[test]
fn a_generator_gives_objects_functions_and_generators() {
    same_as_cpython(
        "a_generator_gives_objects_functions_and_generators",
        indoc! {"
            from typing import Iterator, Callable
            def g(n: int) -> Iterator[object]:
                yield n
                yield 'a'
                yield (1, 'b')
                yield None
                yield [1]
                yield 1.5
            print(list(g(1)))
            def h() -> Iterator[Iterator[int]]:
                for i in range(3):
                    yield k(i)
            def k(n: int) -> Iterator[int]:
                for i in range(n):
                    yield i
            print([list(x) for x in h()], [y for x in h() for y in x])
            def fs() -> Iterator[Callable[[int], int]]:
                def add(x: int, y: int = 5) -> int:
                    return x + y
                yield add
                yield abs_
            def abs_(x: int) -> int:
                return -x
            print([f(2) for f in fs()])
            def opt(x: int | None) -> Iterator[int | None]:
                yield x
                if x is not None:
                    yield x + 1
            print(list(opt(None)), list(opt(1)))
            def fl() -> Iterator[float]:
                x = 1
                yield x
                yield x / 2
            print(list(fl()), sum(fl()))
        "},
    );
}

#[test]
fn a_generator_never_ends_or_calls_itself() {
    same_as_cpython(
        "a_generator_never_ends_or_calls_itself",
        indoc! {"
            from typing import Iterator
            def primes() -> Iterator[int]:
                n = 2
                ps: list[int] = []
                while True:
                    for p in ps:
                        if n % p == 0:
                            break
                    else:
                        ps.append(n)
                        yield n
                    n += 1
            for i, p in enumerate(primes()):
                if i == 10:
                    break
                print(p, end=' ')
            print()
            def take(n: int, it: Iterator[int]) -> Iterator[int]:
                for _ in range(n):
                    yield next(it)
            print(list(take(5, primes())))
            def perms(xs: list[int]) -> Iterator[list[int]]:
                if not xs:
                    yield []
                for i in range(len(xs)):
                    for r in perms(xs[:i] + xs[i + 1:]):
                        yield [xs[i]] + r
            print(list(perms([1, 2, 3])))
            list(take(1, iter([])))
        "},
    );
}

#[test]
fn a_generator_starts_at_the_first_next() {
    same_as_cpython(
        "a_generator_starts_at_the_first_next",
        indoc! {"
            from typing import Iterator
            def g() -> Iterator[int]:
                print('lazy')
                yield 1
            g()
            print('made')
            def f(x: int) -> Iterator[int]:
                assert x > 0, 'neg'
                with Open() as o:
                    z = o
                yield z
            class Open:
                def __enter__(self) -> int:
                    print('in')
                    return 4
                def __exit__(self, a: object, b: object, c: object) -> None:
                    print('out')
            print(list(f(1)))
            list(f(0))
        "},
    );
}

#[test]
fn a_yield_in_each_part_of_a_try_goes_on_after_it() {
    same_as_cpython(
        "a_yield_in_each_part_of_a_try_goes_on_after_it",
        indoc! {"
            from typing import Iterator
            def f(n: int) -> Iterator[int]:
                for i in range(3):
                    try:
                        yield i
                        yield 10 // (i - n)
                        print('body end', i)
                    except ZeroDivisionError as e:
                        print('zero', e)
                        yield -1
                        print('handler end')
                    else:
                        yield 100 + i
                        print('else end')
                yield 7
            print(list(f(1)), list(f(9)))
            def nest() -> Iterator[str]:
                try:
                    try:
                        yield 'a'
                        raise KeyError('k')
                    except KeyError as e:
                        yield 'b' + str(e)
                        try:
                            yield 'c'
                            raise ValueError('v')
                        except ValueError as e2:
                            yield 'd' + str(e2)
                            raise TypeError('t')
                    yield 'never'
                except TypeError as t:
                    yield repr(t) + repr(t.__context__)
                yield 'end'
            print(list(nest()))
        "},
    );
}

#[test]
fn a_jump_leaves_a_try_with_a_yield() {
    same_as_cpython(
        "a_jump_leaves_a_try_with_a_yield",
        indoc! {"
            from typing import Iterator
            def g() -> Iterator[int]:
                i = 0
                while True:
                    i += 1
                    try:
                        yield i
                        if i == 2:
                            continue
                        if i == 5:
                            break
                        if i == 3:
                            raise ValueError(i)
                    except ValueError:
                        yield 30
                        continue
                    else:
                        yield i * 100
                        if i == 4:
                            continue
                else:
                    yield 1000
                try:
                    raise KeyError()
                except KeyError:
                    for j in range(3):
                        yield -j
                        if j == 1:
                            return
            print(list(g()))
            try:
                raise ValueError('x')
            except ValueError:
                it = g()
                print(next(it), list(it))
        "},
    );
}

#[test]
fn a_try_with_a_yield_ends_with_the_exception_of_the_caller() {
    same_as_cpython(
        "a_try_with_a_yield_ends_with_the_exception_of_the_caller",
        indoc! {"
            from typing import Iterator
            def g() -> Iterator[int]:
                try:
                    yield 1
                    raise KeyError('k')
                except KeyError:
                    pass
                raise TypeError('t')
            it = g()
            try:
                raise ValueError('v')
            except ValueError:
                next(it)
            next(it)
        "},
    );
}

#[test]
fn a_caller_does_not_see_the_exception_of_a_stopped_handler() {
    same_as_cpython(
        "a_caller_does_not_see_the_exception_of_a_stopped_handler",
        indoc! {"
            from typing import Iterator
            def g() -> Iterator[int]:
                try:
                    raise KeyError('k')
                except KeyError:
                    yield 1
                    yield 2
                raise TypeError('t')
            it = g()
            next(it)
            try:
                raise ValueError('v')
            except ValueError:
                next(it)
                try:
                    raise OSError('inner')
                except OSError as e:
                    print(repr(e.__context__))
                next(it)
        "},
    );
}

#[test]
fn a_yield_in_a_handler_keeps_its_exception() {
    same_as_cpython(
        "a_yield_in_a_handler_keeps_its_exception",
        indoc! {"
            from typing import Iterator
            def g() -> Iterator[int]:
                try:
                    raise KeyError('k')
                except KeyError:
                    yield 1
                    try:
                        yield 2
                        raise IndexError('i')
                    except IndexError:
                        yield 3
                    raise TypeError('t')
            it = g()
            next(it)
            next(it)
            try:
                raise ValueError('v')
            except ValueError:
                next(it)
            try:
                raise OSError('o')
            except OSError:
                pass
            next(it)
        "},
    );
}

#[test]
fn a_raise_alone_after_a_yield_in_a_handler() {
    same_as_cpython(
        "a_raise_alone_after_a_yield_in_a_handler",
        indoc! {"
            from typing import Iterator
            def again() -> None:
                raise
            def g() -> Iterator[int]:
                try:
                    yield 1
                    [1][5]
                except IndexError:
                    yield 2
                    raise
            def h() -> Iterator[int]:
                try:
                    raise KeyError('q')
                except KeyError:
                    yield 2
                    again()
            for f in (g, h):
                try:
                    for x in f():
                        print(x)
                except (IndexError, KeyError) as e:
                    print(repr(e))
            it = g()
            next(it)
            next(it)
            try:
                raise ValueError('v')
            except ValueError:
                next(it)
        "},
    );
}

#[test]
fn a_raise_alone_after_a_try_with_a_yield() {
    same_as_cpython(
        "a_raise_alone_after_a_try_with_a_yield",
        indoc! {"
            from typing import Iterator
            def again() -> None:
                raise
            def h() -> Iterator[int]:
                try:
                    yield 0
                    raise KeyError('q')
                except KeyError:
                    yield 2
                again()
            it = h()
            next(it)
            try:
                raise ValueError('v')
            except ValueError:
                next(it)
            try:
                raise OSError('v')
            except OSError:
                next(it)
        "},
    );
}

#[test]
fn a_generator_in_a_try_goes_on_in_a_repr() {
    same_as_cpython(
        "a_generator_in_a_try_goes_on_in_a_repr",
        indoc! {"
            from typing import Iterator
            def g(ys: list[object]) -> Iterator[int]:
                try:
                    yield 1
                    print(ys)
                    yield 2
                    raise ValueError
                except ValueError:
                    print(ys)
                    yield 3
                    print(ys)
                yield 4
            class A:
                def __init__(self, it: Iterator[int]) -> None:
                    self.it = it
                def __repr__(self) -> str:
                    return 'A' + str(next(self.it))
            ys: list[object] = [5]
            it = g(ys)
            print([A(it), A(it)], ys)
            print([A(it)], ys)
            print(list(it), ys)
        "},
    );
}

/// A generator that raises and catches between two `yield`s, which a
/// `repr` resumes, and a dataclass whose `repr` holds that `repr`. The
/// tests below add the calls.
const RESUMED_IN_A_REPR: &str = indoc! {"
    from dataclasses import dataclass
    from typing import Iterator


    def gen() -> Iterator[int]:
        while True:
            try:
                yield 1
                raise ValueError('x')
            except ValueError:
                pass


    g = gen()


    class Inner:
        def __repr__(self) -> str:
            next(g)
            return 'inner'


    @dataclass
    class Outer:
        inner: Inner


"};

/// A generator that starts in a `repr` and goes on outside it leaves no
/// object among the objects whose `repr` runs.
#[test]
fn a_generator_resumed_outside_a_repr_leaves_no_object_in_it() {
    same_as_cpython(
        "a_generator_resumed_outside_a_repr_leaves_no_object_in_it",
        &formatdoc! {"
            {RESUMED_IN_A_REPR}o = Outer(Inner())
            print(repr(o))
            next(g)
            print(repr(o))
        "},
    );
}

/// A generator that starts outside a `repr` and goes on in one leaves the
/// object of the `repr` in its place.
#[test]
fn a_generator_resumed_inside_a_repr_finds_the_stack_whole() {
    same_as_cpython(
        "a_generator_resumed_inside_a_repr_finds_the_stack_whole",
        &formatdoc! {"
            {RESUMED_IN_A_REPR}next(g)
            print(repr(Outer(Inner())))
            print(repr(Outer(Inner())))
        "},
    );
}

#[test]
fn a_yield_in_a_try_with_an_except_of_the_program() {
    same_as_cpython(
        "a_yield_in_a_try_with_an_except_of_the_program",
        indoc! {"
            from typing import Iterator
            class E(Exception):
                pass
            class F(E):
                pass
            def g(n: int) -> Iterator[int]:
                try:
                    yield 1
                    if n == 1:
                        raise F('f')
                    if n == 2:
                        raise ValueError('v')
                    yield 2
                except (E, KeyError) as e:
                    yield 3
                    print(repr(e))
                    del e
                    yield 4
                except ValueError as e:
                    print(e)
                    yield 5
                    print(e)
            print(list(g(0)), list(g(1)), list(g(2)))
        "},
    );
}

#[test]
fn a_generator_waits_for_the_class_of_its_except() {
    same_as_cpython(
        "a_generator_waits_for_the_class_of_its_except",
        indoc! {"
            from typing import Iterator
            def g() -> Iterator[int]:
                print('start')
                try:
                    yield 1
                except E:
                    pass
            it = g()
            class E(Exception):
                pass
            print(list(it))
            print(list(g()))
        "},
    );
}

#[test]
fn a_try_around_a_generator_is_not_in_it() {
    same_as_cpython(
        "a_try_around_a_generator_is_not_in_it",
        indoc! {"
            from typing import Iterator, Callable
            def out() -> Iterator[int]:
                try:
                    def g(k: int) -> Iterator[int]:
                        yield k
                        yield k + 1
                    for x in g(5):
                        print(x)
                finally:
                    print('fin')
                return g(7)
            print(list(out()))
            def cap() -> Iterator[int]:
                n = 1
                def inc(k: int) -> int:
                    return k + n
                try:
                    yield inc(1)
                    n = 5
                    yield inc(1)
                    raise ValueError('z')
                except ValueError as e:
                    s = str(e)
                    yield inc(len(s))
                xs = [1, 2]
                for a, b in zip(xs, xs):
                    try:
                        yield a // (b - 2)
                    except ZeroDivisionError:
                        yield 99
            print(list(cap()))
        "},
    );
}

#[test]
fn a_generator_catches_a_recursion_error_of_another() {
    same_as_cpython(
        "a_generator_catches_a_recursion_error_of_another",
        indoc! {"
            from typing import Iterator
            def r(n: int) -> Iterator[int]:
                try:
                    if n:
                        for x in r(n - 1):
                            yield x
                    yield n
                except RecursionError:
                    print('caught', n)
                    yield -1
            print(sum(r(50)))
            n = 0
            for x in r(2000):
                n += x
            print(n)
        "},
    );
}

/// CPython writes the `NameError` of the `except` when the program drops
/// the generator, and goes on.
#[test]
fn a_yield_in_a_try_stops_before_the_class_of_the_except() {
    let name = "a_yield_in_a_try_stops_before_the_class_of_the_except";
    let output = run(
        name,
        indoc! {"
            from typing import Iterator
            def g() -> Iterator[int]:
                try:
                    yield 1
                except E:
                    pass
            try:
                next(g())
            except NameError:
                print('caught')
            class E(Exception):
                pass
        "},
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "", "stdout");
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        formatdoc! {"
            Traceback (most recent call last):
              File \"{0}\", line 8, in <module>
                next(g())
                ~~~~^^^^^
              File \"{0}\", line 4, in g
                yield 1
            spython: the wasmgc backend does not support a yield in a try before the class of an except has a value
        ", path(name, "py").display()},
        "stderr"
    );
    assert_eq!(output.status.code(), Some(1), "exit code");
}

/// A statement with a place for other statements, where `{}` stands for
/// them and `#` for a number that no other statement of the function has.
const STATEMENTS: [&str; 14] = [
    indoc! {"
        if n % 2 == 0:
            {}
        else:
            yield 'else'
    "},
    indoc! {"
        if n % 2 == 0:
            yield 'then'
        else:
            {}
    "},
    indoc! {"
        w# = 0
        while w# < 2:
            w# += 1
            {}
            log('turn', w#)
    "},
    indoc! {"
        w# = 0
        while w# < 2:
            w# += 1
            if n == 3:
                break
            yield 'turn'
        else:
            {}
    "},
    indoc! {"
        for i# in range(n, n + 2):
            {}
            log('i', i#)
    "},
    indoc! {"
        for i# in range(5, n, -2):
            if n == i#:
                break
            yield 'turn'
        else:
            {}
    "},
    indoc! {"
        for s# in ['a', 'b', 'c']:
            if s# == 'b':
                continue
            {}
            log(s#, n)
    "},
    indoc! {"
        for i#, s# in enumerate(letters(n)):
            {}
            log(s#, i#)
    "},
    indoc! {"
        for s# in letters(2):
            yield s#
        else:
            {}
    "},
    indoc! {"
        try:
            {}
            log('div', 6 // (n - 1))
        except ZeroDivisionError:
            yield 'zero'
    "},
    indoc! {"
        try:
            log('div', 6 // (n - 1))
            raise KeyError(n)
        except ZeroDivisionError as e#:
            {}
            show(e#)
        except KeyError:
            {}
            context()
    "},
    indoc! {"
        try:
            log('div', 6 // (n - 2))
        except ZeroDivisionError:
            yield 'zero'
        else:
            {}
    "},
    indoc! {"
        try:
            try:
                {}
                raise KeyError(n)
            except KeyError as e#:
                yield 'key'
                raise ValueError(n) from None
        except ValueError as f#:
            show(f#)
    "},
    indoc! {"
        for i# in range(3):
            try:
                if i# == n:
                    raise ValueError(i#)
            except ValueError:
                {}
                break
            yield 'turn'
    "},
];

/// `template`, a statement of [`STATEMENTS`], with `body` in its places and
/// `number` in its names.
fn with_body(template: &str, body: &str, number: usize) -> String {
    let mut code = String::new();
    for line in template.replace('#', &number.to_string()).lines() {
        match line.strip_suffix("{}") {
            Some(indent) => {
                for line in body.lines() {
                    writeln!(code, "{indent}{line}").expect("a write to a String");
                }
            }
            None => writeln!(code, "{line}").expect("a write to a String"),
        }
    }
    code
}

/// Each program has the functions of one outer statement, and a function
/// has a `yield` before, inside and after each inner statement. The caller
/// handles an exception in every second `next`.
#[test]
fn a_yield_goes_on_in_each_pair_of_statements() {
    for (i, outer) in STATEMENTS.iter().enumerate() {
        let mut funcs = String::new();
        for (j, inner) in STATEMENTS.iter().enumerate() {
            let leaf = "yield 'x'\nlog('x', n)\nyield 'y'";
            let inner = format!("yield 'before'\n{}yield 'after'", with_body(inner, leaf, 1));
            let body = with_body(outer, &inner, 2);
            writeln!(funcs, "def f{j}(n: int) -> Iterator[str]:").expect("a write to a String");
            funcs += &with_body("    {}", &body, 0);
            writeln!(funcs, "    context()\n    yield 'end'").expect("a write to a String");
            writeln!(funcs, "for n in range(4):\n    drive(f{j}(n))").expect("a write to a String");
        }
        let start = indoc! {"
            from typing import Iterator
            def log(name: str, n: int) -> None:
                print(name, n)
            def show(e: BaseException) -> None:
                print(repr(e), repr(e.__context__))
            def context() -> None:
                try:
                    raise TypeError
                except TypeError as e:
                    show(e)
            def letters(n: int) -> Iterator[str]:
                for c in 'xyz'[:n]:
                    yield c
            def drive(g: Iterator[str]) -> None:
                try:
                    while True:
                        print(next(g))
                        context()
                        try:
                            raise OSError
                        except OSError:
                            print(next(g))
                            context()
                except StopIteration:
                    print('stop')
        "};
        same_as_cpython(
            &format!("a_yield_goes_on_in_each_pair_of_statements_{i}"),
            &(start.to_owned() + &funcs),
        );
    }
}

#[test]
fn a_yield_from_takes_each_iterable() {
    same_as_cpython(
        "a_yield_from_takes_each_iterable",
        indoc! {"
            from typing import Iterator, Iterable, Callable
            def g(n: int) -> Iterator[int]:
                for i in range(n):
                    yield i
            def every() -> Iterator[object]:
                yield from [1, 2]
                yield from (3, 'x')
                yield from (4,)
                yield from ()
                yield from 'añb'
                yield from {'k': 1}
                yield from {'k': 1}.items()
                yield from {'k': 1}.values()
                yield from {9, 3, 100, 5}
                yield from range(3)
                yield from enumerate('ab')
                yield from zip([1], 'z')
                yield from map(str, [1, 2])
                yield from filter(None, [0, 1])
                yield from reversed([1, 2])
                yield from g(2)
            print(list(every()))
            def ints(xs: Iterable[int]) -> Iterator[int]:
                yield from xs
            print(list(ints([1])), list(ints((1, 2))), list(ints({3})), list(ints(g(3))), list(ints(ints(range(2)))))
            def fl(xs: list[int]) -> Iterator[float]:
                yield from xs
                yield 0.5
            print(list(fl([1, 2])))
            def pairs(xs: list[str]) -> Iterator[tuple[int, str]]:
                yield from enumerate(xs)
                yield from zip([1, 2], xs)
                yield from [(7, 'q')]
                yield from {5: 'w'}.items()
            for a, b in pairs(['a', 'b']):
                print(a + 1, b + '!')
            def un(x: list[int] | set[int] | None) -> Iterator[int]:
                if x is not None:
                    yield from x
            print(list(un([1])), list(un({2, 3})), list(un(None)))
            def un2(x: list[int] | str) -> Iterator[int | str]:
                yield from x
            print(list(un2([1])), list(un2('ab')))
            def fs() -> Iterator[Callable[[int], int]]:
                def add(x: int) -> int:
                    return x + 1
                yield from [add, add]
            print([f(1) for f in fs()])
            def bl(xs: list[bool]) -> Iterator[int]:
                yield from xs
                yield from {True: 1}
            print(list(bl([True])))
            t = (1, 'a')
            ls = [[1]]
            def same() -> Iterator[list[int]]:
                yield from ls
            print([x is ls[0] for x in same()])
            def gi() -> Iterator[Iterator[int]]:
                yield from [g(1), g(2)]
            print([list(x) for x in gi()])
            def args(*xs: int) -> Iterator[int]:
                yield from xs
            print(list(args(1, 2)), list(args()))
        "},
    );
}

#[test]
fn a_yield_from_takes_an_enum() {
    same_as_cpython(
        "a_yield_from_takes_an_enum",
        indoc! {"
            from enum import Enum, Flag
            from typing import Iterator
            class Cor(Enum):
                A = 1
                B = 2
            def g() -> Iterator[Cor]:
                yield from Cor
            print(list(g()))
        "},
    );
}

#[test]
fn a_yield_from_takes_a_flag() {
    same_as_cpython(
        "a_yield_from_takes_a_flag",
        indoc! {"
            from enum import Enum, Flag
            from typing import Iterator
            class F(Flag):
                A = 1
                B = 2
            def g(f: F) -> Iterator[F]:
                yield from f
            print(list(g(F.A | F.B)))
        "},
    );
}

#[test]
fn a_yield_from_takes_a_named_tuple() {
    same_as_cpython(
        "a_yield_from_takes_a_named_tuple",
        indoc! {"
            from typing import Iterator, NamedTuple
            class P(NamedTuple):
                x: int
                y: int
            def g(p: P) -> Iterator[int]:
                yield from p
            def h(ps: list[P]) -> Iterator[tuple[int, int]]:
                yield from ps
            print(list(g(P(1, 2))), list(h([P(3, 4)])))
        "},
    );
}

#[test]
fn a_yield_from_converts_its_tuples() {
    same_as_cpython(
        "a_yield_from_converts_its_tuples",
        indoc! {"
            from typing import Iterator
            def h(ps: list[tuple[bool, int]]) -> Iterator[tuple[int, float]]:
                yield from ps
                yield from enumerate([1, 2])
                yield from [(1, 2.5)]
            print(list(h([(True, 4)])))
            for a, b in h([(True, 4)]): print(a + 1, b / 2)
        "},
    );
}

#[test]
fn a_yield_from_takes_args_and_kwargs() {
    same_as_cpython(
        "a_yield_from_takes_args_and_kwargs",
        indoc! {"
            from typing import Iterator
            def h(*a: object) -> Iterator[object]:
                yield from a
                for x in a: yield x
                yield len(a)
            def k(**a: int) -> Iterator[object]:
                yield from a
                yield from a.items()
            print(list(h(1, 'a', None)), list(h()), list(h(2)), list(k(x=1)))
        "},
    );
}

#[test]
fn a_yield_from_takes_a_union() {
    same_as_cpython(
        "a_yield_from_takes_a_union",
        indoc! {"
            from typing import Iterator, Iterable
            def w(b: Iterable[int] | None, c: list[int] | None, t: dict[str, int] | set[str]) -> Iterator[object]:
                if b is not None:
                    yield from b
                yield from c or [5]
                yield from t
            print(list(w([1], None, {'a'})), list(w(None, [3], {'a': 2})))
        "},
    );
}

#[test]
fn a_yield_from_calls_its_own_method() {
    same_as_cpython(
        "a_yield_from_calls_its_own_method",
        indoc! {"
            from dataclasses import dataclass
            from typing import Iterator
            @dataclass
            class No:
                v: int
                e: 'No | None' = None
                d: 'No | None' = None
                def __iter__(self) -> Iterator[int]:
                    if self.e:
                        yield from self.e
                    yield self.v
                    if self.d is not None:
                        yield from self.d
            t = No(4, No(2, No(1), No(3)), No(6, None, No(7)))
            print(list(t), sum(t), 3 in list(t))
            def cont() -> Iterator[int]:
                yield from cont2()
                yield from range(5, 7)
            def cont2() -> Iterator[int]:
                yield 1
                yield from t
            for x in cont():
                if x == 3: continue
                print(x)
        "},
    );
}

#[test]
fn a_yield_from_takes_an_object_of_the_program() {
    same_as_cpython(
        "a_yield_from_takes_an_object_of_the_program",
        indoc! {"
            from typing import Iterator
            class It:
                def __init__(self, n: int) -> None:
                    self.n = n
                def __iter__(self) -> 'It':
                    print('iter')
                    return self
                def __next__(self) -> int:
                    if self.n == 0:
                        raise StopIteration
                    self.n -= 1
                    return self.n
            def g(x: It) -> Iterator[int]:
                yield from x
                print('end')
            i = It(5)
            for x in g(i):
                if x == 3: break
            print(list(i))
            print(list(g(It(2))))
        "},
    );
}

#[test]
fn a_yield_from_with_a_close_of_another_class() {
    same_as_cpython(
        "a_yield_from_with_a_close_of_another_class",
        indoc! {"
            from typing import Iterator
            class C:
                def __next__(self) -> int:
                    raise StopIteration
                def __iter__(self) -> 'C':
                    return self
                def close(self) -> None: print('close')
            class D:
                def __next__(self) -> int:
                    raise StopIteration
                def __iter__(self) -> 'D':
                    return self
            class F:
                def __iter__(self) -> Iterator[int]:
                    return iter([1])
                def close(self) -> None: print('close')
            def b(c: D) -> Iterator[int]:
                yield from c
                yield from [1]
                yield from zip1()
            def zip1() -> list[int]: return [2]
            print(list(b(D())))
        "},
    );
}

#[test]
fn a_generator_goes_on_after_a_yield_from_over_it() {
    same_as_cpython(
        "a_generator_goes_on_after_a_yield_from_over_it",
        indoc! {"
            from typing import Iterator
            def src() -> Iterator[int]:
                yield 1
                yield 2
                yield 3
            def wrap(it: Iterator[int]) -> Iterator[int]:
                yield from it
            g = src()
            for x in wrap(g):
                print(x)
            print(list(g), list(wrap(g)))
            g = src()
            w = wrap(g)
            print(next(g), next(w), next(w), next(w, 9), next(g, 8))
            def both(it: Iterator[int]) -> Iterator[int]:
                yield from it
                yield from it
                yield 10
            print(list(both(src())))
        "},
    );
}

#[test]
fn a_zip_in_a_dropped_yield_from_leaves_its_generator() {
    same_as_cpython(
        "a_zip_in_a_dropped_yield_from_leaves_its_generator",
        indoc! {"
            from typing import Iterator
            def src() -> Iterator[int]:
                yield 1
                yield 2
                yield 3
            def wrap(it: Iterator[int]) -> Iterator[tuple[int, str]]:
                yield from zip(it, 'abc')
            g = src()
            for x in wrap(g):
                break
            print(list(g))
        "},
    );
}

#[test]
fn a_yield_from_over_the_generator_itself_raises() {
    same_as_cpython(
        "a_yield_from_over_the_generator_itself_raises",
        indoc! {"
            from typing import Iterator
            me: list[Iterator[int]] = []
            def s() -> Iterator[int]:
                try:
                    yield from me[0]
                except ValueError as e:
                    print(e)
                yield 5
                yield 6
            me.append(s())
            print(next(me[0]), next(me[0]), next(me[0], 0))
            def t() -> Iterator[int]:
                yield 1
                yield from me[1]
            me.append(t())
            next(me[1])
            next(me[1])
        "},
    );
}

#[test]
fn a_yield_from_in_each_part_of_a_try() {
    same_as_cpython(
        "a_yield_from_in_each_part_of_a_try",
        indoc! {"
            from typing import Iterator
            def bad() -> Iterator[int]:
                yield 1
                raise ValueError('a')
            def h() -> Iterator[int]:
                for i in range(2):
                    try:
                        yield from bad()
                    except ValueError as e:
                        print('got', e)
                        yield from [7, 8]
                        print(repr(e))
                    else:
                        print('no')
                        yield from [0]
                try:
                    yield from [4]
                except E:
                    pass
                else:
                    yield from [5, 6]
            class E(Exception): pass
            for x in h(): print(x)
        "},
    );
}

#[test]
fn an_exception_goes_through_a_yield_from() {
    same_as_cpython(
        "an_exception_goes_through_a_yield_from",
        indoc! {"
            from typing import Iterator
            def a(n: int) -> Iterator[int]:
                yield 10 // n
            def b(n: int) -> Iterator[int]:
                yield 1
                yield from a(
                    n)
            def c() -> Iterator[int]:
                try:
                    yield from b(0)
                except ZeroDivisionError as e:
                    yield -1
                    raise KeyError('k')
            print(list(b(2)))
            for x in c():
                print(x)
        "},
    );
}

#[test]
fn a_dict_changes_in_a_yield_from() {
    same_as_cpython(
        "a_dict_changes_in_a_yield_from",
        indoc! {"
            from typing import Iterator
            def b(d: dict[int, int]) -> Iterator[int]:
                yield from d
            d = {1: 2, 3: 4}
            for x in b(d):
                d[x + 10] = 1
        "},
    );
}

#[test]
fn an_iter_raises_in_a_yield_from() {
    same_as_cpython(
        "an_iter_raises_in_a_yield_from",
        indoc! {"
            from typing import Iterator
            class C:
                def __iter__(self) -> Iterator[int]:
                    raise TypeError('boo')
            def b(c: C) -> Iterator[int]:
                yield from c
            list(b(C()))
        "},
    );
}

#[test]
fn a_next_raises_in_a_yield_from() {
    same_as_cpython(
        "a_next_raises_in_a_yield_from",
        indoc! {"
            from typing import Iterator
            class C:
                def __iter__(self) -> 'C':
                    return self
                def __next__(self) -> int:
                    raise OSError('boo')
            def b(c: C) -> Iterator[int]:
                yield from c
            list(b(C()))
        "},
    );
}

#[test]
fn a_stop_iteration_goes_through_a_yield_from() {
    same_as_cpython(
        "a_stop_iteration_goes_through_a_yield_from",
        indoc! {"
            from typing import Iterator
            def b() -> Iterator[int]:
                yield from zip1
            def st() -> int:
                raise StopIteration(3)
            def c() -> Iterator[int]:
                yield st()
            zip1 = [1]
            print(list(b()))
            def d() -> Iterator[int]:
                yield from c()
            list(d())
        "},
    );
}

#[test]
fn a_map_raises_in_a_yield_from() {
    same_as_cpython(
        "a_map_raises_in_a_yield_from",
        indoc! {"
            from typing import Iterator
            def b() -> Iterator[int]:
                yield from zz
                yield 1
            g = b()
            try:
                next(g)
            except NameError as e:
                print(e)
            print(list(g))
            zz = [1]
            def f(x: int) -> int:
                return 1 // x
            def m() -> Iterator[int]:
                yield from map(f, [1, 0])
            for x in m(): print(x)
        "},
    );
}

#[test]
fn a_yield_from_counts_in_the_depth_of_the_recursion() {
    same_as_cpython(
        "a_yield_from_counts_in_the_depth_of_the_recursion",
        indoc! {"
            from typing import Iterator
            def r(n: int) -> Iterator[int]:
                if n > 0:
                    yield from r(n - 1)
                yield n
            print(sum(r(900)))
            print(sum(r(997)))
            try:
                print(sum(r(998)))
            except RecursionError as e:
                print(e)
            print(sum(r(3000)))
        "},
    );
}

/// CPython closes `g` when the program drops the generator of `wrap`.
#[test]
fn a_generator_of_a_stopped_yield_from_gives_nothing_else() {
    let name = "a_generator_of_a_stopped_yield_from_gives_nothing_else";
    let source = indoc! {"
        from typing import Iterator
        def src() -> Iterator[int]:
            yield 1
            yield 2
        def wrap(it: Iterator[int]) -> Iterator[int]:
            yield from it
        g = src()
        for x in wrap(g):
            break
        try:
            USE
        except BaseException:
            print('caught')
    "};
    for (i, (line, frames)) in [
        (
            "print(next(g, 3))",
            "    print(next(g, 3))\n          ~~~~^^^^^^\n",
        ),
        ("for y in g: pass", "    for y in g: pass\n             ^\n"),
        (
            "list(wrap(g))",
            "    list(wrap(g))\n    ~~~~^^^^^^^^^\n  File \"{file}\", line 6, in wrap\n    yield from it\n",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let name = format!("{name}_{i}");
        let output = run(&name, &source.replace("USE", line));
        let file = path(&name, "py").display().to_string();
        let frames = frames.replace("{file}", &file);
        assert_eq!(String::from_utf8_lossy(&output.stdout), "", "stdout");
        assert_eq!(
            String::from_utf8_lossy(&output.stderr),
            format!(
                "Traceback (most recent call last):\n  File \"{file}\", line 11, in <module>\n\
                 {frames}spython: the wasmgc backend does not support next over a generator that a yield from runs\n"
            ),
            "stderr"
        );
        assert_eq!(output.status.code(), Some(1), "exit code");
    }
}

#[test]
fn a_yield_from_over_an_iterator_with_a_close_is_unsupported() {
    let source = indoc! {"
        from typing import Iterator, Protocol
        class It:
            def __iter__(self) -> 'It':
                return self
            def __next__(self) -> int:
                raise StopIteration
        class Closed(It):
            CLOSE
        class Has:
            def __iter__(self) -> It:
                return It()
        class P(Protocol):
            def __iter__(self) -> Iterator[int]: ...
        def g(x: TYPE) -> Iterator[int]:
            yield from x
    "};
    let method = "def close(self) -> None: pass";
    for (close, type_) in [
        (method, "Closed"),
        (method, "It"),
        (method, "Has"),
        (method, "P"),
        (method, "Iterator[int]"),
        (method, "It | list[int]"),
        ("close: int = 1", "It"),
        ("def __init__(self) -> None: self.close = 1", "It"),
    ] {
        let source = source.replace("CLOSE", close).replace("TYPE", type_);
        assert_eq!(
            unsupported_at(&source),
            (
                "a yield from over an iterator with a close".to_owned(),
                "yield from x"
            ),
            "{source}"
        );
    }
}

#[test]
fn the_value_of_a_return_is_in_the_stop_iteration() {
    same_as_cpython(
        "the_value_of_a_return_is_in_the_stop_iteration",
        indoc! {"
            from typing import Generator, Iterator
            def g(n: int) -> Generator[int, None, tuple[int, str]]:
                yield n
                return n, 'a'
            def k() -> Generator[int, None, int]:
                yield 1
                return 7
            def z() -> Generator[int, None, int]:
                if False:
                    yield 1
                return 0
            def s() -> Generator[int, None, str]:
                yield 1
                return 'x'
            def e() -> Generator[int, None, ValueError]:
                yield 1
                return ValueError('v')
            def show(it: Iterator[object]) -> None:
                for _ in range(4):
                    try:
                        print(next(it))
                    except StopIteration as e:
                        print(repr(e), str(e))
            show(g(1))
            show(k())
            show(z())
            show(s())
            show(e())
            show(zip(k(), [1, 2]))
            show(zip([1, 2], k()))
            show(zip(k(), strict=True))
            show(map(str, k()))
            show(enumerate(k()))
            show(filter(None, k()))
            a = k()
            print(list(a))
            show(a)
            b = k()
            print(next(b), next(b, 9), next(b, 8))
            show(b)
            for x in k():
                print(x)
            print(sum(k()), max(k()))
            next(z())
        "},
    );
}

#[test]
fn a_finally_changes_the_value_of_a_return_in_a_generator() {
    same_as_cpython(
        "a_finally_changes_the_value_of_a_return_in_a_generator",
        indoc! {"
            from typing import Generator
            def fin(n: int) -> Generator[int, None, int]:
                yield 1
                for i in range(3):
                    try:
                        if n == 0:
                            return 10
                        if n == 1:
                            return 11
                    finally:
                        if n == 0:
                            break
                        if n == 1:
                            print('f')
                    if n == 2:
                        return i
                yield 2
                if n == 3:
                    return 33
                return -1
            def opt(n: int) -> Generator[int, None, int | None]:
                yield 1
                for i in range(3):
                    try:
                        return 10
                    finally:
                        if n == 0:
                            break
                print('end')
                return
            def opt2(n: int) -> Generator[int, None, int | None]:
                for i in range(3):
                    try:
                        return 10
                    finally:
                        if n == 0:
                            break
                if n == 5:
                    yield 1
                print('fall')
            def exc() -> Generator[int, None, int]:
                try:
                    return 5
                finally:
                    print(1 // int('0'))
                yield 1
            def all_() -> Generator[int]:
                for i in range(5):
                    x = yield from fin(i)
                    print(i, x)
                for i in range(2):
                    y = yield from opt(i)
                    print(i, y)
                for i in range(2):
                    y = yield from opt2(i)
                    print(i, y)
                e = exc()
                try:
                    x = yield from e
                except ZeroDivisionError as err:
                    print(err)
                for i in range(2):
                    try:
                        next(e)
                    except StopIteration as s:
                        print(repr(s))
            print(list(all_()))
        "},
    );
}

#[test]
fn a_generator_returns_none() {
    same_as_cpython(
        "a_generator_returns_none",
        indoc! {"
            from typing import Generator, Iterator
            def p() -> None:
                print('p')
            def g() -> Generator[int, None, None]:
                yield 1
                return p()
            def h() -> Generator[int, None, None]:
                return (yield from g())
            def k() -> Iterator[int]:
                return (yield from h())
            def m() -> Generator[int, None, None]:
                yield from h()
            print(list(h()), list(k()), list(m()))
        "},
    );
}

#[test]
fn each_target_takes_the_value_of_a_yield_from() {
    same_as_cpython(
        "each_target_takes_the_value_of_a_yield_from",
        indoc! {"
            from typing import Generator
            from dataclasses import dataclass
            @dataclass
            class P:
                x: int
                f: float
            def g(n: int) -> Generator[int, None, int]:
                yield n
                return n * 2
            def t() -> Generator[int, None, tuple[int, str]]:
                yield 0
                return 4, 'q'
            def f() -> Generator[int, None, float]:
                yield 0
                return 4.5
            def l() -> Generator[int, None, list[int]]:
                yield 0
                return [1, 2, 3]
            glob = 0
            def idx() -> int:
                print('idx')
                return 1
            def every() -> Generator[int]:
                global glob
                xs = [0, 0]
                xs[idx()] = yield from g(3)
                p = P(1, 1.0)
                p.x = yield from g(5)
                p.f = yield from f()
                a, b = yield from t()
                c, *d = yield from l()
                i = j = yield from g(6)
                k: int = yield from g(7)
                glob = yield from g(8)
                u: float = yield from g(9)
                v: int | str = yield from g(9)
                w: object = yield from t()
                z = yield from f()
                show = lambda: z
                z = yield from f()
                print(xs, p, a, b, c, d, i, j, k, glob, u, v, w, z, show())
                del k
                for q in range(2):
                    k = yield from g(q)
                    if k:
                        return
                    print(k)
            print(list(every()))
        "},
    );
}

#[test]
fn a_yield_from_over_a_generator_that_ended_gives_none() {
    same_as_cpython(
        "a_yield_from_over_a_generator_that_ended_gives_none",
        indoc! {"
            from typing import Generator
            def g() -> Generator[int, None, int | None]:
                yield 1
                return 5
            def h() -> Generator[int]:
                a = g()
                print(list(a))
                x = yield from a
                print(x)
            print(list(h()))
            def o() -> Generator[int, None, object]:
                yield 1
                return 5
            def h2() -> Generator[int]:
                a = o()
                print(list(a))
                x = yield from a
                print(x)
            print(list(h2()))
        "},
    );
}

#[test]
fn an_object_of_the_program_is_a_generator() {
    same_as_cpython(
        "an_object_of_the_program_is_a_generator",
        indoc! {"
            from typing import Generator
            class G:
                n = 0
                def __iter__(self) -> 'G':
                    return self
                def __next__(self) -> int:
                    self.n += 1
                    if self.n > 2:
                        raise StopIteration(9)
                    return self.n
                def send(self, value: object, /) -> int:
                    return 1
                def throw(self, typ: object, val: object = None, tb: object = None, /) -> int:
                    return 1
                def close(self) -> None:
                    print('closed')
            def f(x: Generator[int, None, int | None]) -> None:
                print(next(x))
                print(list(x))
            f(G())
        "},
    );
}

#[test]
fn a_method_is_a_generator_with_a_result() {
    same_as_cpython(
        "a_method_is_a_generator_with_a_result",
        indoc! {"
            from typing import Generator, Iterable
            class T:
                def __init__(self, n: int) -> None:
                    self.n = n
                def __iter__(self) -> Generator[int, None, int]:
                    yield self.n
                    return 1
                def walk(self) -> Generator[int, None, int]:
                    t = 0
                    if self.n > 0:
                        t = yield from T(self.n - 1).walk()
                    yield self.n
                    return t + self.n
            def total() -> Generator[int, None, int]:
                r = yield from T(4).walk()
                print(r)
                return r
            print(list(T(3)), [*T(2)], list(total()))
            for a in T(4):
                print(a)
            def it(x: Iterable[int]) -> None:
                print(sum(x))
            it(T(4))
            def w() -> Generator[int]:
                yield from T(3)
            print(list(w()))
        "},
    );
}

#[test]
fn a_recursive_generator_returns_a_value() {
    same_as_cpython(
        "a_recursive_generator_returns_a_value",
        indoc! {"
            from typing import Generator
            def g(n: int) -> Generator[int, None, int]:
                if n == 0:
                    yield 0
                    return 0
                r = yield from g(n - 1)
                return r + n
            def m() -> Generator[int]:
                x = yield from g(500)
                print(x)
            print(list(m()))
        "},
    );
}

#[test]
fn a_generator_returns_a_value_of_a_protocol() {
    same_as_cpython(
        "a_generator_returns_a_value_of_a_protocol",
        indoc! {"
            from typing import Generator, Protocol
            class S(Protocol):
                def __bool__(self) -> bool: ...
            class A:
                def __bool__(self) -> bool:
                    return False
            def g() -> Generator[int, None, S]:
                yield 1
                return A()
            def h() -> Generator[int]:
                x = yield from g()
                print(bool(x))
            print(list(h()))
        "},
    );
}

#[test]
fn the_value_of_a_yield_from_in_a_try() {
    same_as_cpython(
        "the_value_of_a_yield_from_in_a_try",
        indoc! {"
            from typing import Generator
            def g(n: int) -> Generator[int, None, int]:
                yield n
                if n == 2:
                    raise KeyError(n)
                return n
            def h() -> Generator[int, None, int]:
                t = 0
                for i in range(4):
                    try:
                        t += 1
                        x = yield from g(i)
                        t += x
                    except KeyError as e:
                        print('k', e)
                        y = yield from g(9)
                        t += y
                    else:
                        t += 100
                return t
            h1 = h()
            while True:
                print(next(h1))
        "},
    );
}

#[test]
fn the_value_of_a_return_raises_in_a_generator() {
    same_as_cpython(
        "the_value_of_a_return_raises_in_a_generator",
        indoc! {"
            from typing import Generator
            def g() -> Generator[int, None, int]:
                yield 1
                return 1 // int('0')
            def h() -> Generator[int, None, int]:
                x = yield from g()
                return x
            print(list(h()))
        "},
    );
}

#[test]
fn a_generator_returns_a_value_of_each_type() {
    same_as_cpython(
        "a_generator_returns_a_value_of_each_type",
        indoc! {"
            from typing import Generator, Callable
            def g(n: int) -> Generator[int, None, Callable[[], int]]:
                yield n
                def f() -> int:
                    return n
                n += 1
                return f
            def big() -> Generator[int, None, dict[str, list[int]]]:
                yield 1
                return {'a': [1]}
            def h() -> Generator[int]:
                f = yield from g(1)
                print(f())
                d = yield from big()
                d['a'].append(2)
                print(d)
            def args(*xs: int) -> Generator[int, None, int]:
                t = 0
                for x in xs:
                    t = yield from sub(x)
                    yield t
                return t
            def sub(x: int) -> Generator[int, None, int]:
                yield x
                return x * 10
            print(list(h()), list(args(1, 2, 3)))
            def outer() -> Generator[int]:
                def inner() -> Generator[int, None, bool]:
                    yield 5
                    return True
                r: int = yield from inner()
                q = yield from inner()
                print(r, q)
            print(list(outer()))
            def fl() -> Generator[int, None, float]:
                yield 5
                return 1
            def conv() -> Generator[int]:
                a = yield from fl()
                b: Generator[int, None, float] = sub(3)
                c = yield from b
                print(a, c, a / 2, c / 2)
            print(list(conv()))
        "},
    );
}

#[test]
fn the_value_of_a_yield_from_converts_its_tuple() {
    same_as_cpython(
        "the_value_of_a_yield_from_converts_its_tuple",
        indoc! {"
            from typing import Generator
            def g() -> Generator[int, None, tuple[int, int]]:
                yield 1
                return 1, 2
            def h() -> Generator[int]:
                b: Generator[int, None, tuple[object, object]] = g()
                c = yield from b
                print(c)
            print(list(h()))
        "},
    );
}

#[test]
fn a_generator_with_a_result_is_an_iterator() {
    same_as_cpython(
        "a_generator_with_a_result_is_an_iterator",
        indoc! {"
            from typing import Generator, Iterator
            def g() -> Generator[str, None, int]:
                yield 'a'
                return 1
            def f(x: Iterator[str], y: Generator[str, None, object]) -> None:
                print(list(x), next(y), ''.join(y))
                print(list(zip(g(), g())))
            f(g(), g())
            print(repr(g())[:25])
            xs: list[Generator[str, None, int]] = [g(), g()]
            for x in xs:
                for y in x:
                    print(y)
        "},
    );
}

#[test]
fn a_generator_stops_where_its_value_is_unknown() {
    let source = indoc! {"
        from typing import Generator, Iterator, Protocol
        class Closes(Protocol):
            def close(self) -> object: ...
        class K:
            def close(self) -> int:
                return 3
        def close(x: Closes) -> None:
            x.close()
        close(K())
        def number() -> Generator[int, None, int]:
            yield 1
            return 5
        def iterator() -> Generator[int, None, Iterator[int]]:
            yield 1
            return iter([1])
        def wrap() -> Generator[int]:
            g = MAKE
            list(g)
            x = yield from g
            print(x)
        def delegates(g: Generator[int, None, int]) -> Generator[int]:
            x = yield from g
            print(x)
        g = number()
        USE
    "};
    let ended = "the wasmgc backend does not support the value of a yield from over a generator that ended before it";
    for (i, (make, line, message)) in [
        ("number()", "list(wrap())", ended),
        ("iterator()", "list(wrap())", ended),
        (
            "number()",
            "print(next(delegates(g)), next(g))",
            "the wasmgc backend does not support next over a generator that a yield from runs",
        ),
        (
            "number()",
            "close(g)",
            "the wasmgc backend does not support the method close on a value of the type generator",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let name = format!("a_generator_stops_where_its_value_is_unknown_{i}");
        let output = run(&name, &source.replace("MAKE", make).replace("USE", line));
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(String::from_utf8_lossy(&output.stdout), "", "stdout");
        assert!(
            stderr.ends_with(&format!("\nspython: {message}\n")),
            "{stderr}"
        );
        assert_eq!(output.status.code(), Some(1), "exit code");
    }
}

#[test]
fn some_uses_of_the_value_of_a_generator_are_unsupported() {
    let source = indoc! {"
        from typing import Generator
        def g() -> Generator[int, None, int]:
            yield 1
            return 5
        def s() -> Generator[int, None, str]:
            yield 1
            return 'a'
        class T:
            def __iter__(self) -> Generator[int, None, int]:
                yield 3
                return 1
        def h(b: bool) -> Generator[int]:
            x = 1
            USE
            yield x
    "};
    for (line, what, node) in [
        (
            "print((yield from g()))",
            "this expression",
            "yield from g()",
        ),
        ("x += yield from g()", "this expression", "yield from g()"),
        (
            "x = yield from T()",
            "the value of a yield from over this type: T",
            "yield from T()",
        ),
        (
            "y = yield from (g() if b else s())",
            "the value of a yield from over this type: Generator[int, None, int] | Generator[int, None, str]",
            "yield from (g() if b else s())",
        ),
        ("g().send(None)", "a call of this method", "g().send(None)"),
    ] {
        let source = source.replace("USE", line);
        assert_eq!(unsupported_at(&source), (what.to_owned(), node), "{source}");
    }
}

/// The module assigns the global while the generator is stopped.
#[test]
fn a_generator_stops_when_a_global_changes_its_type() {
    for (i, (ann, class, old, new)) in [
        ("int | str", "int", "1", "'a'"),
        ("int | float", "int", "1", "2.5"),
        ("bool | int", "bool", "True", "7"),
        ("A | B", "A", "A()", "B()"),
        ("str | None", "str", "'a'", "None"),
    ]
    .into_iter()
    .enumerate()
    {
        let output = run(
            &format!("a_generator_stops_when_a_global_changes_its_type_{i}"),
            &formatdoc! {"
                from typing import Iterator

                class A: pass
                class B: pass

                x: {ann} = {old}

                def g() -> Iterator[{ann}]:
                    if isinstance(x, {class}):
                        yield x
                        yield x

                it = g()
                next(it)
                x = {new}
                try:
                    print(next(it))
                except Exception:
                    print('caught')
            "},
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        let end = "\nspython: the global changed after the test that narrowed its type\n";
        assert!(stderr.ends_with(end), "{stderr}");
        assert_eq!(String::from_utf8_lossy(&output.stdout), "");
    }
}

#[test]
fn a_generator_reads_a_global_that_changes() {
    same_as_cpython(
        "a_generator_reads_a_global_that_changes",
        indoc! {"
            from typing import Iterator

            class A:
                def f(self) -> int:
                    return 1

            on: bool = True
            x: int | None = None
            a: A | None = A()

            def flag() -> Iterator[int]:
                if on:
                    yield 1
                    if not on:
                        print('off')
                        yield 2

            def none() -> Iterator[int]:
                if x is None:
                    yield 0
                    print(x)

            def method() -> Iterator[int]:
                if a is not None:
                    yield a.f()
                    print(a is None)
                    yield a.f()

            its = [flag(), none(), method()]
            print([next(it) for it in its])
            on = False
            x = 5
            a = None
            for it in its:
                print(list(it))
        "},
    );
}

/// No `except` takes the limit, since CPython goes on with the new value.
#[test]
fn a_generator_stops_when_a_place_changes_its_type() {
    for (i, (place, what)) in [
        ("c.x", "the field 'x'"),
        ("d['k']", "the item"),
        ("xs[0]", "the item"),
        ("C.y", "the attribute"),
        ("z", "the global"),
    ]
    .into_iter()
    .enumerate()
    {
        let output = run(
            &format!("a_generator_stops_when_a_place_changes_its_type_{i}"),
            &formatdoc! {"
                from typing import Iterator

                class C:
                    y: int | str = 1

                    def __init__(self) -> None:
                        self.x: int | str = 1

                c = C()
                d: dict[str, int | str] = {{'k': 1}}
                xs: list[int | str] = [1]
                z: int | str = 1

                def change() -> None:
                    global z
                    c.x = d['k'] = xs[0] = C.y = z = 'a'

                def g() -> Iterator[int | str]:
                    if isinstance({place}, int):
                        yield {place}
                        yield {place} * 2

                it = g()
                print(next(it))
                change()
                try:
                    print(next(it))
                except Exception:
                    print('caught')
            "},
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        let end = format!("\nspython: {what} changed after the test that narrowed its type\n");
        assert!(stderr.ends_with(&end), "{stderr}");
        assert_eq!(String::from_utf8_lossy(&output.stdout), "1\n");
    }
}

/// A function with `yield` may give an `Iterable` or an `object`, which
/// holds the generator as any value does.
#[test]
fn a_generator_may_be_an_iterable_or_an_object() {
    same_as_cpython(
        "a_generator_may_be_an_iterable_or_an_object",
        indoc! {"
            from typing import Iterable


            def h() -> Iterable[int]:
                x = 1
                yield x
                yield x + 1


            def k() -> object:
                print('ran')
                yield 1
                yield 'a'
                return 3


            for v in h():
                print(v)
            print(sum(h()))
            g = k()
            print(type(g).__name__, g == g)
        "},
    );
}

/// A function with `yield` may give the object of a protocol that a
/// generator satisfies.
#[test]
fn a_generator_may_be_the_object_of_a_protocol() {
    same_as_cpython(
        "a_generator_may_be_the_object_of_a_protocol",
        indoc! {"
            from typing import Iterator, Protocol


            class Many(Protocol):
                def __iter__(self) -> Iterator[int]: ...


            def h() -> Many:
                yield 1
                yield 2


            for v in h():
                print(v)
            print(sum(h()))
        "},
    );
}

/// A generator keeps the value of a `return` that waits for the cleanup of a
/// `finally`, whatever `return` the cleanup drops.
#[test]
fn a_dropped_return_leaves_the_result_of_a_generator() {
    succeeds_as_cpython(
        "a_dropped_return_leaves_the_result_of_a_generator",
        indoc! {"
            from typing import Generator, Iterator


            def by_break() -> Generator[int, None, int]:
                yield 0
                try:
                    return 1
                finally:
                    while True:
                        try:
                            return 2
                        finally:
                            break


            def by_exception() -> Generator[int, None, str | None]:
                yield 0
                try:
                    return None
                finally:
                    try:
                        try:
                            return 'b'
                        finally:
                            raise ValueError('x')
                    except ValueError:
                        pass


            def taken() -> Generator[int, None, str]:
                yield 0
                try:
                    return 'a'
                finally:
                    try:
                        print('body')
                    finally:
                        return 'b'


            def h() -> Iterator[int]:
                x = yield from by_break()
                print('got', x)
                y = yield from by_exception()
                print('got', y)
                z = yield from taken()
                print('got', z)


            for i in h():
                print(i)
        "},
    );
}
