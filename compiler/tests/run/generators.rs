//! The functions with `yield`.

use std::fmt::Write;

use indoc::{formatdoc, indoc};

use super::{same_as_cpython, unsupported_at};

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
                    except ValueError:
                        pass
            "},
            "a yield in a try or in a with",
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
            "a yield in a try or in a with",
            "yield 1",
        ),
        (
            indoc! {"
                from typing import Iterator
                def g() -> Iterator[int]:
                    yield from [1]
            "},
            "this expression",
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
        assert_eq!(unsupported_at(source), (what.to_owned(), at));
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
