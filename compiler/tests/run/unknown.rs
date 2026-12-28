//! The values whose type the checker does not know, which the files of the
//! library have. The lint `dynamic-type` refuses them in a program, so each
//! test lets it through.

use indoc::{formatdoc, indoc};

use super::{
    Input, assert_runs_to_the_end, compile_file_with, python_command, refused, run_module, same_as,
    stops_with_limit, write_files,
};

const LINTS: [&str; 8] = [
    "dynamic-type",
    "invalid-argument-type",
    "is-comparison",
    "missing-parameter-annotation",
    "missing-return-annotation",
    "not-subscriptable",
    "reserved-name",
    "unsupported-operator",
];

/// Asserts that `source` runs to the end as in CPython.
fn runs_as_cpython(name: &str, source: &str) {
    let main = write_files(name, &[("main.py", source)]);
    let module = compile_file_with(&main, &LINTS).expect("the program to compile");
    let theirs = same_as(python_command(&main), name, &module, Input::default());
    assert_runs_to_the_end(&theirs);
}

const COUNT: &str = indoc! {"
    from typing import Iterator


    class Count:
        def __init__(self, n: int) -> None:
            self.i = 0
            self.n = n

        def __iter__(self) -> 'Count':
            return self

        def __next__(self) -> int:
            if self.i >= self.n:
                raise StopIteration
            self.i += 1
            return self.i
"};

#[test]
fn the_next_of_an_unknown_iterator_is_a_value_with_its_object() {
    runs_as_cpython(
        "the_next_of_an_unknown_iterator_is_a_value_with_its_object",
        &formatdoc! {"
            {COUNT}

            def squares() -> Iterator[int]:
                for i in range(4):
                    yield i * i


            def rest(it) -> Iterator[object]:
                f = it.__next__
                h = [f(), f]
                yield h[0]
                first, g = h
                yield g()
                yield from g.__self__
                print(g.__self__ is it, g == it.__next__, first)


            print(list(rest(Count(5))))
            print(list(rest(squares())), list(rest(iter('abcd'))))
            print(list(rest(iter([1.5, 2, 3]))), list(rest(iter({{1: 2, 3: 4, 5: 6}}))))
            try:
                print(list(rest(Count(0))))
            except RuntimeError as e:
                print(e)
        "},
    );
}

/// Asserts that `source` prints `stdout`, then stops since the compiler
/// does not support `what`.
fn stops_with(name: &str, source: &str, stdout: &str, what: &str) {
    let main = write_files(name, &[("main.py", source)]);
    let module = compile_file_with(&main, &LINTS).expect("the program to compile");
    let limit = format!("the wasmgc backend does not support {what}");
    stops_with_limit(&run_module(name, &module), stdout, "", &limit);
}

/// Asserts that `print` of `f(value)`, where `f` returns `result` of its
/// `x`, stops with `limit`.
fn stops_at(name: &str, (result, value): (&str, &str), limit: &str) {
    let source = formatdoc! {"
        {COUNT}

        def f(x):
            return {result}


        print(f({value}))
    "};
    stops_with(name, &source, "", limit);
}

#[test]
fn an_unknown_value_of_another_type_stops_the_program() {
    let call = "a call of a value that is not a function";
    stops_at("an_unknown_int_is_called", ("x()", "3"), call);
    stops_at("an_unknown_object_is_called", ("x()", "Count(3)"), call);
    let object = "`__self__` of a value that is not a bound method";
    stops_at("the_self_of_an_int", ("x.__self__", "3"), object);
    stops_at("the_self_of_a_lambda", ("x.__self__", "lambda: 3"), object);
}

const CLOSES: &str = "a yield from over an iterator with a close";

const CLOSED: &str = indoc! {"
    from typing import Iterator


    class Closed:
        def __iter__(self) -> 'Closed':
            return self

        def __next__(self) -> int:
            return 1

        def close(self) -> None:
            print('close')


    def f(x) -> Iterator[object]:
        yield from x


"};

/// The class of the iterator that `__iter__` gives tells, and not the type
/// that its `def` says.
#[test]
fn a_yield_from_looks_for_a_close_in_the_iterator() {
    runs_as_cpython(
        "a_yield_from_looks_for_a_close_in_the_iterator",
        &formatdoc! {"
            {CLOSED}
            class Open:
                def __init__(self) -> None:
                    self.i = 0

                def __iter__(self) -> Iterator[int]:
                    print('iter')
                    return self

                def __next__(self) -> int:
                    self.i += 1
                    if self.i > 3:
                        raise StopIteration
                    return self.i


            print(list(f(Open())))
        "},
    );
    let name = "an_iterator_with_a_close_from_another_one";
    let source = formatdoc! {"
        {CLOSED}
        class Other:
            def __iter__(self) -> Iterator[int]:
                return Closed()

            def __next__(self) -> int:
                return 1


        print(next(f(Other())))
    "};
    stops_with(name, &source, "", CLOSES);
}

/// The library goes over an unknown value, so a class of the program with a
/// `close` does not refuse the library.
#[test]
fn an_iterator_with_a_close_stops_a_yield_from_when_it_gets_there() {
    runs_as_cpython(
        "an_iterator_with_a_close_out_of_a_yield_from",
        &format!("{CLOSED}print(list(f(iter([1, 2]))), next(Closed()))\n"),
    );
    let name = "an_iterator_with_a_close_in_a_yield_from";
    let source = format!("{CLOSED}print(next(f(iter([1]))))\nprint(next(f(Closed())))\n");
    stops_with(name, &source, "1\n", CLOSES);
}

#[test]
fn len_of_an_iterable_is_of_the_value() {
    runs_as_cpython(
        "len_of_an_iterable_is_of_the_value",
        indoc! {"
            from typing import Iterable, Iterator


            class Sized:
                def __len__(self) -> int:
                    return 7

                def __iter__(self) -> Iterator[int]:
                    return iter([1])


            class Negative(Sized):
                def __len__(self) -> int:
                    return -1


            def show(xs: Iterable[object]) -> None:
                try:
                    print(len(xs))
                except (TypeError, ValueError) as e:
                    print(repr(e))


            for xs in ([1, 2], 'abc', (1,), range(9), {1: 2}, {5}, Sized()):
                show(xs)
            show(Negative())
            show(iter([1]))
            show(x for x in 'ab')
            show(map(abs, [1]))
        "},
    );
}

/// The checker refuses the order of a value that may be `None`, which the
/// files of the library have.
#[test]
fn an_order_of_none_raises_a_type_error() {
    runs_as_cpython(
        "an_order_of_none_raises_a_type_error",
        indoc! {"
            from typing import Callable


            def lt(s: str | None, t: str | None) -> bool:
                return s < t


            def le(s: str | None, t: str | None) -> bool:
                return s <= t


            def gt(s: str | None, t: str | None) -> bool:
                return s > t


            def ge(s: str | None, t: str | None) -> bool:
                return s >= t


            def left(s: str | None, t: str) -> bool:
                return s < t


            def right(s: str | None, t: str) -> bool:
                return t < s


            def literals(s: str | None, t: str) -> bool:
                return t < None if s is None else None < t


            def show(f: Callable[[], object]) -> None:
                try:
                    print(f())
                except TypeError as e:
                    print(e)


            values: list[str | None] = ['a', 'b', None]
            for s in values:
                for t in values:
                    for f in (lt, le, gt, ge):
                        show(lambda: f(s, t))
                show(lambda: left(s, 'b'))
                show(lambda: right(s, 'b'))
                show(lambda: literals(s, 'b'))


            def say(s: str | None) -> str | None:
                print('say', s)
                return s


            def chain(a: str, s: str | None, t: str) -> bool:
                return a <= say(s) < say(t)


            def last(a: str, b: str, s: str | None) -> bool:
                return a < b < say(s)


            for s in values:
                show(lambda: chain('a', s, 'b'))
                show(lambda: chain('b', s, 'c'))
                show(lambda: last('a', 'b', s))
                show(lambda: last('b', 'a', s))


            def equal(s: str | None, t: str) -> bool:
                return s == t < 'z'


            for s in values:
                print(equal(s, 'a'))
        "},
    );
}

/// The index and the bounds run before the test of the `None`, and the
/// `__index__` of an object after it.
#[test]
fn a_subscript_of_none_raises_a_type_error() {
    runs_as_cpython(
        "a_subscript_of_none_raises_a_type_error",
        indoc! {"
            from typing import Callable


            class Index:
                def __init__(self, n: int) -> None:
                    self.n = n

                def __index__(self) -> int:
                    print('index', self.n)
                    return self.n


            def say(n: int) -> int:
                print('say', n)
                return n


            def get(s: str | None) -> str | None:
                print('get')
                return s


            def show(f: Callable[[], object]) -> None:
                try:
                    print(repr(f()))
                except (TypeError, ValueError, IndexError, ZeroDivisionError) as e:
                    print(repr(e))


            def zero() -> int:
                return 0


            def uses(s: str | None, i: int) -> None:
                show(lambda: s[0])
                show(lambda: s[-1])
                show(lambda: s[i])
                show(lambda: s[9])
                show(lambda: s[True])
                show(lambda: s[1:])
                show(lambda: s[:i])
                show(lambda: s[:])
                show(lambda: s[None:2])
                show(lambda: s[1:None])
                show(lambda: s[::2])
                show(lambda: s[None:None:-1])
                show(lambda: s[:: zero()])
                show(lambda: s[3:0:-1])
                show(lambda: get(s)[say(1)])
                show(lambda: get(s)[say(1) : say(3)])
                show(lambda: get(s)[say(0) : say(3) : say(2)])
                show(lambda: s[1 // zero()])
                show(lambda: s[1 // zero() :])
                show(lambda: s[Index(1)])
                show(lambda: s[Index(1) : Index(3)])
                show(lambda: s[Index(0) : Index(3) : Index(2)])
                show(lambda: s[Index(0) :: say(0)])
                show(lambda: s[1:][0])


            uses('abcd', 2)
            uses(None, 2)


            def moved(s: str | None, i: int) -> str:
                return s[i : (i := 3)]


            print(moved('abcd', 1))
        "},
    );
}

#[test]
fn len_of_none_raises_a_type_error() {
    runs_as_cpython(
        "len_of_none_raises_a_type_error",
        indoc! {"
            def get(s: str | None) -> str | None:
                print('get')
                return s


            def show(s: str | None) -> None:
                try:
                    print(len(s))
                    print(len(get(s)) + 1)
                except TypeError as e:
                    print(repr(e))


            show('')
            show('ação')
            show(None)
        "},
    );
}

/// Both operands run before the test of the `None`, and the message has
/// the types of the two.
#[test]
fn a_concatenation_of_none_raises_a_type_error() {
    runs_as_cpython(
        "a_concatenation_of_none_raises_a_type_error",
        indoc! {"
            from typing import Callable


            def say(s: str | None) -> str | None:
                print('say', s)
                return s


            def fail() -> str:
                raise ValueError('fail')


            def left(s: str | None, t: str) -> str:
                return s + t


            def right(s: str, t: str | None) -> str:
                return s + t


            def both(s: str | None, t: str | None) -> str:
                return say(s) + say(t)


            def first_fails(s: str | None) -> str:
                return s + fail()


            def three(s: str | None) -> str:
                return '&' + s + ';'


            def augmented_right(s: str, t: str | None) -> str:
                s += say(t)
                return s


            def augmented(s: str | None, t: str | None) -> object:
                s += say(t)
                return s


            def show(f: Callable[[], object]) -> None:
                try:
                    print(repr(f()))
                except (TypeError, ValueError) as e:
                    print(repr(e))


            values: list[str | None] = ['a', None]
            for s in values:
                show(lambda: left(s, 'b'))
                show(lambda: right('b', s))
                show(lambda: first_fails(s))
                show(lambda: three(s))
                show(lambda: augmented_right('b', s))
                for t in values:
                    show(lambda: both(s, t))
                    show(lambda: augmented(s, t))
        "},
    );
}

/// The mark of the stubs of the library for a parameter that the function
/// assigns a value of another type.
const MARK: &str = "from typing import Annotated as __spython_Annotated\n";

#[test]
fn a_marked_parameter_takes_a_value_of_another_type() {
    let source = indoc! {"
        import re
        from typing import Iterator


        class P:
            pass


        def escape(s: __spython_Annotated[re.Match[str], 'binds']) -> str:
            s = s.group(1)
            if s[0] == '#':
                return f'number {s[1:]}'
            return '&' + s


        print(re.sub('<([^>]*)>', escape, 'a <b> <#12>'))
        try:
            re.sub('<(x)?>', escape, '<>')
        except TypeError as e:
            print(e)


        def number(x: __spython_Annotated[int, 'binds'], y: int) -> object:
            print(x + 1)
            if y:
                x = 'a'
            return x


        def real(x: __spython_Annotated[float, 'binds'] = 1.5) -> object:
            print(x / 2)
            x = P()
            return type(x).__name__


        def text(x: __spython_Annotated[str, 'binds'], y: int) -> object:
            print(x + 'b')
            while y > 0:
                x = y
                y -= 1
            return x


        def objects(x: __spython_Annotated[P, 'binds']) -> Iterator[object]:
            yield type(x).__name__
            x = [1, 2]
            yield x
            x = len(x)
            yield x


        print(number(1, 0), number(y=1, x=2), real(), real(3), text('a', 0), text('a', 2))
        print(list(objects(P())))


        def outer() -> None:
            def inner(x: __spython_Annotated[int, 'binds'], y: int) -> object:
                print(x + 1)
                if y:
                    x = 'a'
                return x

            print(inner(1, 0), inner(1, 1))


        outer()
    "};
    runs_as_cpython(
        "a_marked_parameter_takes_a_value_of_another_type",
        &format!("{MARK}{source}"),
    );
}

/// The argument needs a conversion that the call does not have.
#[test]
fn a_marked_parameter_that_needs_a_conversion_is_unsupported() {
    let what = |name: &str, source: &str| {
        let main = write_files(name, &[("main.py", &format!("{MARK}{source}"))]);
        refused(compile_file_with(&main, &LINTS)).what
    };
    let refusal = "a parameter that takes a value of another type";
    let source = indoc! {"
        def f(x: __spython_Annotated[bool, 'binds']) -> object:
            x = 'a'
            return x

        print(f(True))
    "};
    assert_eq!(what("a_marked_bool", source), refusal);
    for (name, ty, value) in [
        ("a_marked_bool_of_an_inner_def", "bool", "True"),
        ("a_marked_str_of_an_inner_def", "str", "'b'"),
        ("a_marked_list_of_an_inner_def", "list[int]", "[1]"),
    ] {
        let source = formatdoc! {"
            def g() -> None:
                def f(x: __spython_Annotated[{ty}, 'binds']) -> object:
                    x = 5
                    return x

                print(f({value}))

            g()
        "};
        assert_eq!(what(name, &source), refusal, "{ty}");
    }
}
