//! The values whose type the checker does not know, which the files of the
//! library have. The lint `dynamic-type` refuses them in a program, so each
//! test lets it through.

use indoc::{formatdoc, indoc};

use super::{
    Input, assert_runs_to_the_end, compile_file_with, python_command, run_module, same_as,
    stops_with_limit, write_files,
};

const LINTS: [&str; 5] = [
    "dynamic-type",
    "invalid-argument-type",
    "is-comparison",
    "missing-parameter-annotation",
    "missing-return-annotation",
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

/// Asserts that `print` of `f(value)`, where `f` returns `result` of its
/// `x`, stops with `limit`.
fn stops_at(name: &str, (result, value): (&str, &str), limit: &str) {
    let source = formatdoc! {"
        {COUNT}

        def f(x):
            return {result}


        print(f({value}))
    "};
    let main = write_files(name, &[("main.py", &source)]);
    let module = compile_file_with(&main, &LINTS).expect("the program to compile");
    let limit = format!("the wasmgc backend does not support {limit}");
    stops_with_limit(&run_module(name, &module), "", "", &limit);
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
    let main = write_files(name, &[("main.py", &source)]);
    let module = compile_file_with(&main, &LINTS).expect("the program to compile");
    let limit = "the wasmgc backend does not support a yield from over an iterator with a close";
    stops_with_limit(&run_module(name, &module), "", "", limit);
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
    let main = write_files(name, &[("main.py", &source)]);
    let module = compile_file_with(&main, &LINTS).expect("the program to compile");
    let limit = "the wasmgc backend does not support a yield from over an iterator with a close";
    stops_with_limit(&run_module(name, &module), "1\n", "", limit);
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
