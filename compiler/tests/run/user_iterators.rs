//! The classes of the program with `__iter__` and `__next__`.

use indoc::indoc;

use super::{same_as_cpython, unsupported_at};

/// A class that counts up to `n`, whose `__iter__` gives the object
/// itself.
const COUNT: &str = indoc! {"
    from dataclasses import dataclass


    class Count:
        i: int
        n: int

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


    class End(StopIteration):
        pass


    @dataclass
    class Letters:
        text: str

        def __iter__(self) -> 'Letters':
            return self

        def __next__(self) -> str:
            if not self.text:
                raise End('end')
            c = self.text[0]
            self.text = self.text[1:]
            return c
"};

#[test]
fn next_calls_the_next_of_a_class() {
    same_as_cpython(
        "next_calls_the_next_of_a_class",
        &format!(
            "{COUNT}{}",
            indoc! {"


                c = Count(2)
                print(iter(c) is c, type(iter(c)).__name__)
                print(next(c), next(c), next(c, 'end'), next(c, None), next(c, 0.5))
                c.n = 3
                print(next(c), next(c, -1))
                letters = Letters('ab')
                print(next(letters), next(iter(letters)), next(letters, '!'))
                try:
                    next(letters)
                except StopIteration as e:
                    print('stop', repr(e))
                try:
                    print(next(Count(0), 'x'))
                    raise ValueError('after')
                except ValueError as e:
                    print(repr(e), repr(e.__context__))
                next(Count(0))
            "}
        ),
    );
}

/// `next` with a default lets out an exception of `__next__` other than
/// `StopIteration`, with its frames.
#[test]
fn next_with_a_default_lets_out_another_exception_of_next() {
    same_as_cpython(
        "next_with_a_default_lets_out_another_exception_of_next",
        indoc! {"
            class Bad:
                def __iter__(self) -> 'Bad':
                    return self

                def __next__(self) -> int:
                    raise ValueError('bad')


            def take(b: Bad) -> int | None:
                return next(b, None)


            print(take(Bad()))
        "},
    );
}

/// `iter` gives what `__iter__` gives, which may be another iterator.
#[test]
fn iter_gives_what_iter_of_a_class_gives() {
    same_as_cpython(
        "iter_gives_what_iter_of_a_class_gives",
        indoc! {"
            from typing import Iterator


            class Bag:
                items: list[int]

                def __init__(self, items: list[int]) -> None:
                    self.items = items

                def __iter__(self) -> Iterator[int]:
                    print('iter')
                    return iter(self.items)


            b = Bag([1, 2])
            it = iter(b)
            print(next(it), next(it), next(it, None), iter(b) is iter(b))
        "},
    );
}

/// A function of a structural type refuses a class with `__iter__` until
/// it has its arm.
#[test]
fn an_iterable_of_the_program_waits_for_its_arm() {
    let source = format!(
        "{COUNT}{}",
        indoc! {"


            from typing import Iterable


            def total(xs: Iterable[int]) -> int:
                return sum(xs)


            print(total([1]), total(Count(2)))
        "}
    );
    let (what, at) = unsupported_at(&source);
    assert_eq!(what, "an iterable whose items do not convert");
    assert_eq!(at, "xs");
    let source = format!(
        "{COUNT}{}",
        indoc! {"


            from typing import Iterator


            def first(it: Iterator[int]) -> int:
                return next(it)


            print(first(iter([1])), first(Count(2)))
        "}
    );
    let (what, at) = unsupported_at(&source);
    assert_eq!(what, "an iterable whose items do not convert");
    assert_eq!(at, "it");
}
