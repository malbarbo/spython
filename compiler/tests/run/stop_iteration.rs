//! `StopIteration`, an exception as the others except in `map`, in
//! `filter` and in a generator expression.

use indoc::indoc;

use super::doctests::same_as_the_runner;
use super::same_as_cpython;

#[test]
fn a_stop_iteration_is_an_exception_as_the_others() {
    for (name, source) in [
        ("bare", "print('before')\nraise StopIteration\n"),
        ("text", "raise StopIteration('end')\n"),
        (
            "caught",
            indoc! {"
                class End(StopIteration):
                    pass


                def fail(c: type[StopIteration]) -> None:
                    raise c('x')


                try:
                    raise StopIteration(1)
                except StopIteration as e:
                    print('stop', repr(e))
                try:
                    raise End('end')
                except Exception as e:
                    print('exception', repr(e))
                try:
                    fail(End)
                except End as e:
                    print('end', repr(e))
                e = StopIteration()
                raise e
            "},
        ),
    ] {
        same_as_cpython(
            &format!("a_stop_iteration_is_an_exception_as_the_others_{name}"),
            source,
        );
    }
}

/// A `StopIteration` of the function of `map` or of `filter` ends the loop,
/// since the consumer clears it, and the iterator gives the next items to a
/// loop after.
#[test]
fn a_stop_iteration_of_the_function_ends_map_and_filter() {
    same_as_cpython(
        "a_stop_iteration_of_the_function_ends_map_and_filter",
        indoc! {"
            def half(x: int) -> int:
                if x == 3:
                    raise StopIteration('three')
                return x // 2


            def small(x: int) -> bool:
                if x > 3:
                    raise StopIteration
                return x % 2 == 1


            class Truth:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __bool__(self) -> bool:
                    if self.n == 2:
                        raise StopIteration
                    return True

                def __repr__(self) -> str:
                    return 'Truth(' + str(self.n) + ')'


            m = map(half, range(6))
            for x in m:
                print('map', x)
            print('again', list(m))
            print(sum(map(half, range(6))))
            print(list(filter(small, range(10))))
            print(list(filter(None, [Truth(0), Truth(1), Truth(2), Truth(3)])))
            print(list(map(lambda a, b: a + half(b), [1, 2, 3, 4], [1, 2, 3, 4])))
            try:
                for x in map(half, range(6)):
                    pass
                raise ValueError('after')
            except ValueError as e:
                print(repr(e.__context__))
        "},
    );
}

/// PEP 479 turns a `StopIteration` that a generator expression lets out
/// into `RuntimeError`, with the `StopIteration` as its cause.
#[test]
fn a_generator_raises_runtime_error_at_a_stop_iteration() {
    for (name, source) in [
        (
            "element",
            indoc! {"
                def f(x: int) -> int:
                    if x == 2:
                        raise StopIteration
                    return x


                print(sum(f(x) for x in [1, 2, 3]))
            "},
        ),
        (
            "condition",
            indoc! {"
                def keep(x: int) -> bool:
                    if x == 2:
                        raise StopIteration('cond')
                    return True


                print(list(x for x in [1, 2, 3] if keep(x)))
            "},
        ),
        (
            "inner",
            indoc! {"
                def inner(x: int) -> list[int]:
                    if x == 2:
                        raise StopIteration
                    return [x]


                print(max(y for x in [1, 2, 3] for y in inner(x)))
            "},
        ),
        (
            "first",
            indoc! {"
                def first() -> list[int]:
                    raise StopIteration('first')


                print(sum(x for x in first()))
            "},
        ),
        (
            "caught",
            indoc! {"
                def f(x: int) -> int:
                    if x == 2:
                        raise StopIteration(x)
                    return x


                for consume in range(4):
                    try:
                        if consume == 0:
                            print(sorted(f(x) for x in [1, 2]))
                        elif consume == 1:
                            print(any(f(x) > 5 for x in [1, 2]))
                        elif consume == 2:
                            print(all(f(x) > 0 for x in [1, 2]))
                        else:
                            print(tuple(f(x) for x in [1, 2]))
                    except RuntimeError as e:
                        print(repr(e), repr(e.__cause__), e.__suppress_context__)
            "},
        ),
    ] {
        same_as_cpython(
            &format!("a_generator_raises_runtime_error_at_a_stop_iteration_{name}"),
            source,
        );
    }
}

/// The guard of PEP 479 covers a program whose doctests alone name
/// `StopIteration`.
#[test]
fn a_generator_of_a_doctest_raises_runtime_error_at_a_stop_iteration() {
    same_as_the_runner(
        "a_generator_of_a_doctest_raises_runtime_error_at_a_stop_iteration",
        indoc! {r#"
            def f(x: int, error: type[Exception]) -> int:
                if x == 2:
                    raise error('two')
                return x


            def total(error: type[Exception]) -> int:
                """
                >>> total(ValueError)
                Traceback (most recent call last):
                ValueError: two
                >>> total(StopIteration)
                Traceback (most recent call last):
                RuntimeError: generator raised StopIteration
                """
                return sum(f(x, error) for x in [1, 2, 3])
        "#},
    );
}
