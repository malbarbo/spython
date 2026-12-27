//! The classes of the program with `__iter__` and `__next__`.

use indoc::indoc;

use super::{same_as_cpython, succeeds_as_cpython, unsupported_at};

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

/// A value of `Iterable` or of `Iterator` may hold an object of the
/// program, next to the classes of the prelude, and a subclass takes the
/// methods of its base. An exception of `__next__` has the frames of
/// CPython.
#[test]
fn an_iterable_of_the_program_is_a_value_of_iterable() {
    same_as_cpython(
        "an_iterable_of_the_program_is_a_value_of_iterable",
        &format!(
            "{COUNT}{}",
            indoc! {"


                from typing import Iterable, Iterator


                class Evens:
                    def __iter__(self) -> Iterator[int]:
                        return iter([2, 4])


                class Up(Count):
                    pass


                class Bad:
                    def __iter__(self) -> 'Bad':
                        return self

                    def __next__(self) -> int:
                        raise ValueError('bad')


                def total(xs: Iterable[int]) -> int:
                    t = 0
                    for x in xs:
                        t += x
                    return t


                def first(it: Iterator[int]) -> int:
                    return next(it, -1)


                def again(xs: Iterable[int]) -> list[int]:
                    it = iter(xs)
                    return [next(it, 0), *it]


                print(total(Count(3)), total([1, 2]), total(Evens()), total(Up(2)), total(range(3)))
                print(first(Count(2)), first(iter([5])), first(Up(0)), sum(Evens()))
                print(again(Count(3)), again(Evens()), again((7, 8)))
                print(list(zip(Count(2), Evens())), sorted(Evens(), reverse=True))
                total(Bad())
            "}
        ),
    );
}

/// A `for` and each builtin that takes an iterable take an object of the
/// program with `__iter__`, which may give another object with
/// `__next__`, and a subclass takes the `__iter__` of its base.
#[test]
fn each_consumer_takes_an_iterable_of_the_program() {
    same_as_cpython(
        "each_consumer_takes_an_iterable_of_the_program",
        &format!(
            "{COUNT}{}",
            indoc! {"


                class Cursor:
                    n: int

                    def __init__(self) -> None:
                        self.n = 0

                    def __iter__(self) -> 'Cursor':
                        return self

                    def __next__(self) -> str:
                        self.n += 1
                        if self.n > 2:
                            raise StopIteration
                        return 'xy'[self.n - 1]


                class Word:
                    def __iter__(self) -> Cursor:
                        print('iter')
                        return Cursor()


                class Up(Count):
                    pass


                for x in Count(2):
                    print(x)
                else:
                    print('else')
                for w in Word():
                    print(w)
                print(list(Count(3)), [x * 2 for x in Count(2)], sorted(Count(3), reverse=True))
                print(sum(Count(4)), max(Count(3)), min(Count(3)), tuple(Count(2)), set(Count(2)))
                print(list(enumerate(Count(2))), list(zip(Count(2), 'ab')), list(Up(2)))
                print(list(map(str, Count(2))), list(filter(None, Count(2))), '-'.join(Word()))
                print({c: 1 for c in Word()}, {x for x in Count(2)}, any(Count(1)), all(Count(0)))
                print(list(x for x in Count(2)), dict(zip(Word(), Count(5))), *Count(3))
                a, b = Count(2)
                c, *ds = Word()
                *es, f = Count(3)
                print(a, b, c, ds, es, f, list(Letters('ab')))
            "}
        ),
    );
}

/// An unpacking of an object of the program takes one item more than its
/// targets to check the count, as CPython does for an iterator.
#[test]
fn an_unpacking_of_an_iterable_of_the_program_checks_the_count() {
    for (name, line) in [
        ("many", "a, b = Count(3)"),
        ("few", "a, b, c = Count(2)"),
        ("star", "a, *b, c, d = Count(2)"),
        ("star_before", "a, b, c, *d = Count(2)"),
    ] {
        same_as_cpython(
            &format!("an_unpacking_of_an_iterable_of_the_program_checks_the_count_{name}"),
            &format!("{COUNT}\n\nc = Count(5)\nx, y = c\nprint(x, y, list(c))\n{line}\n"),
        );
    }
}

/// An exception of `__next__` other than `StopIteration` goes out of each
/// consumer with the frames of CPython.
#[test]
fn an_exception_of_next_goes_out_of_each_consumer() {
    for (name, line) in [
        ("for", "for x in Bad():\n    pass"),
        ("list", "list(Bad())"),
        ("enumerate", "for i, x in enumerate(Bad()):\n    pass"),
        ("unpack", "a, b = Bad()"),
        ("print", "print(*Bad())"),
        ("generator", "sum(x for x in Bad())"),
        ("comprehension", "[x for x in Bad()]"),
        ("iter", "for x in Wrap():\n    pass"),
        ("list_iter", "list(Wrap())"),
    ] {
        same_as_cpython(
            &format!("an_exception_of_next_goes_out_of_each_consumer_{name}"),
            &format!(
                "{}{line}\n",
                indoc! {"
                    class Bad:
                        def __iter__(self) -> 'Bad':
                            return self

                        def __next__(self) -> int:
                            raise ValueError('bad')


                    class Wrap:
                        def __iter__(self) -> Bad:
                            raise KeyError('wrap')


                "}
            ),
        );
    }
}

/// The `__next__` of an object may give items again after a
/// `StopIteration`, and each consumer calls it again, as CPython does. A
/// subclass of `StopIteration` ends a `for` too, which leaves no context
/// for a later exception.
#[test]
fn next_may_give_items_after_a_stop_iteration() {
    same_as_cpython(
        "next_may_give_items_after_a_stop_iteration",
        indoc! {"
            class Blink:
                n: int

                def __init__(self) -> None:
                    self.n = 0

                def __iter__(self) -> 'Blink':
                    return self

                def __next__(self) -> int:
                    self.n += 1
                    if self.n % 3 == 0:
                        raise Done(self.n)
                    return self.n


            class Done(StopIteration):
                pass


            b = Blink()
            print(list(b), list(b), list(enumerate(b)), list(zip(b, 'abc')), next(b, -1))
            try:
                for x in Blink():
                    print(x)
                raise ValueError('after')
            except ValueError as e:
                print(repr(e), repr(e.__context__))
        "},
    );
}

/// `list`, `tuple`, `sorted`, `[*c]` and `f(*c)` ask for the length of an
/// object with `__len__` after its `__iter__`, as `PyObject_LengthHint`
/// of CPython does, and the other builtins do not. A negative length
/// raises `ValueError`, and a `TypeError` of `__len__` gives no length.
#[test]
fn a_builtin_asks_for_the_length_of_an_iterable_of_the_program() {
    same_as_cpython(
        "a_builtin_asks_for_the_length_of_an_iterable_of_the_program",
        indoc! {"
            class Sized:
                error: str
                i: int

                def __init__(self, error: str) -> None:
                    self.error = error
                    self.i = 0

                def __iter__(self) -> 'Sized':
                    print('iter')
                    return self

                def __next__(self) -> int:
                    self.i += 1
                    if self.i > 2:
                        raise StopIteration
                    return self.i

                def __len__(self) -> int:
                    print('len')
                    if self.error == 'type':
                        raise TypeError('type')
                    if self.error == 'value':
                        raise ValueError('value')
                    if self.error == 'negative':
                        return -1
                    return 2


            def total(*args: int) -> int:
                return sum(args)


            def run(name: str, error: str) -> None:
                s = Sized(error)
                try:
                    if name == 'list':
                        print(list(s))
                    elif name == 'tuple':
                        print(tuple(s))
                    elif name == 'sorted':
                        print(sorted(s, reverse=True))
                    elif name == 'star':
                        print([0, *s])
                    elif name == 'call':
                        print(total(*s))
                    elif name == 'print':
                        print(*s, sep='-')
                    else:
                        print(set(s), sum(Sized(error)), max(Sized(error)))
                        a, b = Sized(error)
                        print(a, b, list(enumerate(Sized(error))))
                except ValueError as e:
                    print(name, repr(e), repr(e.__context__))


            for name in ['list', 'tuple', 'sorted', 'star', 'call', 'print', 'other']:
                for error in ['', 'type', 'value', 'negative']:
                    run(name, error)
            list(Sized('negative'))
        "},
    );
}

/// The same for an object that comes as an `Iterable` or an `Iterator`.
#[test]
fn a_builtin_asks_for_the_length_of_an_iterable_of_typing() {
    succeeds_as_cpython(
        "a_builtin_asks_for_the_length_of_an_iterable_of_typing",
        indoc! {"
            from typing import Iterable, Iterator


            class Sized:
                def __init__(self, n: int) -> None:
                    self.n = n

                def __iter__(self) -> Iterator[int]:
                    print('iter')
                    return iter([1, 2])

                def __len__(self) -> int:
                    print('len')
                    if self.n == 0:
                        raise TypeError('type')
                    return self.n


            class Own:
                def __init__(self) -> None:
                    self.n = 0

                def __iter__(self) -> 'Own':
                    print('iter')
                    return self

                def __next__(self) -> int:
                    self.n += 1
                    if self.n > 2:
                        raise StopIteration
                    return self.n

                def __len__(self) -> int:
                    print('len')
                    return 3


            def total(*args: int) -> int:
                return sum(args)


            def show(xs: Iterable[int]) -> None:
                print(list(xs))
                print(tuple(xs))
                print(sorted(xs))
                ys = [0]
                ys.extend(xs)
                ys += xs
                print(ys, [*xs, 3], (*xs,), total(*xs))
                print(set(xs), sum(xs), max(xs), dict.fromkeys(xs), frozenset(xs))
                print(list(map(str, xs)), list(enumerate(xs)), list(zip(xs, xs)))
                a, *b = xs
                print(a, b)


            def iterator(xs: Iterator[int]) -> None:
                print(list(xs))
                print([*xs], tuple(xs))


            show(Sized(2))
            show(Sized(0))
            show([1])
            show((1, 2))
            show({1: 2})
            show({3})
            try:
                show(Sized(-1))
            except ValueError as e:
                print(e)
            iterator(Own())
            iterator(iter([1]))
            iterator(x for x in [1, 2])
        "},
    );
}

/// `str.join` asks for the length of the iterator that the iterable gives,
/// and not of the iterable, as `PySequence_Fast` of CPython does.
#[test]
fn join_asks_the_iterator_for_the_length() {
    succeeds_as_cpython(
        "join_asks_the_iterator_for_the_length",
        indoc! {"
            from typing import Iterable, Iterator


            class Words:
                def __iter__(self) -> Iterator[str]:
                    print('iter')
                    return iter(['a', 'b'])

                def __len__(self) -> int:
                    print('len')
                    return 1


            class Own:
                def __init__(self) -> None:
                    self.n = 0

                def __iter__(self) -> 'Own':
                    print('own iter')
                    return self

                def __next__(self) -> str:
                    self.n += 1
                    if self.n > 2:
                        raise StopIteration
                    return str(self.n)

                def __len__(self) -> int:
                    print('own len')
                    return 1


            class Gives:
                def __iter__(self) -> Own:
                    print('gives')
                    return Own()


            def join(xs: Iterable[str]) -> str:
                return ','.join(xs)


            print(','.join(Words()))
            print(join(Words()), join('ab'), join(['c']), join(x for x in 'de'))
            print(','.join(Own()))
            print(','.join(Gives()))
            print(join(Own()))
            print(join(Gives()))
        "},
    );
}

/// The `__next__` of a class may call `next` on an iterator of its own
/// and let its `StopIteration` out, as the lexer of pygments does.
#[test]
fn next_of_a_class_may_call_next() {
    same_as_cpython(
        "next_of_a_class_may_call_next",
        indoc! {"
            from typing import Iterable, Iterator


            class Lookahead:
                iter: Iterator[str]
                last: str | None

                def __init__(self, x: Iterable[str]) -> None:
                    self.iter = iter(x)
                    self.last = None

                def __iter__(self) -> 'Lookahead':
                    return self

                def __next__(self) -> str:
                    value = next(self.iter)
                    self.last = value
                    return value


            words = Lookahead(['a', 'b'])
            for w in words:
                print(w, words.last)
            print(list(Lookahead('xy')), next(Lookahead(''), 'empty'))
        "},
    );
}

/// `in` over an object without `__contains__` takes the items of its
/// `__iter__` until one is equal, with the item on the left of `==`, as
/// CPython does. An exception of `__next__` goes out of the `in`.
#[test]
fn in_takes_the_items_of_iter() {
    for (name, last) in [
        ("found", "print(3 in Up(4))"),
        ("error", "print(1 in Bad())"),
    ] {
        same_as_cpython(
            &format!("in_takes_the_items_of_iter_{name}"),
            &format!(
                "{COUNT}{}{last}\n",
                indoc! {"


                    from typing import Iterator


                    class Point:
                        n: int

                        def __init__(self, n: int) -> None:
                            self.n = n

                        def __eq__(self, other: object) -> bool:
                            print('eq', self.n)
                            return isinstance(other, Point) and other.n == self.n


                    class Points:
                        def __iter__(self) -> Iterator[Point]:
                            return iter([Point(1), Point(2)])


                    class Up(Count):
                        pass


                    class Bad:
                        def __iter__(self) -> 'Bad':
                            return self

                        def __next__(self) -> int:
                            raise ValueError('bad')


                    c = Count(5)
                    print(2 in c, 2 in c, 9 not in Count(2), 4 in c, list(c))
                    print(Point(2) in Points(), Point(7) in Points(), 'a' in Points())
                "}
            ),
        );
    }
}

/// CPython goes over an object with `__getitem__` and `__len__` alone by
/// the index, in a `for`, in `in` and in `reversed`. The compiler refuses
/// that protocol.
#[test]
fn the_protocol_of_getitem_is_refused() {
    for (line, what, at) in [
        ("for x in s:\n    pass", "a for over this type: Seq", "s"),
        ("print(1 in s)", "this operation on an object", "1 in s"),
        (
            "print(list(reversed(s)))",
            "an iterable of this type: Seq",
            "s",
        ),
    ] {
        let source = format!(
            "{}{line}\n",
            indoc! {"
                class Seq:
                    def __getitem__(self, i: int) -> int:
                        if i >= 3:
                            raise IndexError
                        return i

                    def __len__(self) -> int:
                        return 3


                s = Seq()
            "}
        );
        assert_eq!(unsupported_at(&source), (what.to_owned(), at));
    }
}

#[test]
fn an_iter_of_the_type_iterator_runs_once() {
    same_as_cpython(
        "an_iter_of_the_type_iterator_runs_once",
        indoc! {"
            from typing import Iterable, Iterator

            class Down:
                def __init__(self, n: int) -> None:
                    self.n = n

                def __iter__(self) -> Iterator[int]:
                    print('iter', self.n)
                    return self

                def __next__(self) -> int:
                    if self.n == 0:
                        raise StopIteration
                    self.n -= 1
                    return self.n

            class Other:
                def __init__(self, kind: int) -> None:
                    self.kind = kind

                def __iter__(self) -> Iterator[int]:
                    print('other', self.kind)
                    if self.kind == 0:
                        return Down(2)
                    if self.kind == 1:
                        return iter([5, 6])
                    return (x * 2 for x in range(2))

            def each(xs: Iterable[int]) -> Iterator[int]:
                yield from xs

            def show(xs: Iterable[int]) -> None:
                for x in xs:
                    print(x)

            for x in Down(2):
                print(x)
            for kind in range(3):
                for x in Other(kind):
                    print(x)
                show(Other(kind))
                print(list(Other(kind)), sum(Other(kind)), sorted(Other(kind)))
                print([*Other(kind)], set(Other(kind)), 5 in Other(kind))
                xs = [1]
                xs.extend(Other(kind))
                xs += Other(kind)
                print(xs)
                print(list(each(Other(kind))))
                print([x for x in Other(kind)])
                print(list(x for x in Other(kind)))
                print(list(zip(Other(kind), Down(3))))
                a, b = Other(kind)
                print(a, b)
            show(Down(2))
            print([x for x in Down(2)])
            print(list(x for x in Down(2)))
            print(list(each(Down(2))))
            it = iter(Down(2))
            print(next(it), list(it))
        "},
    );
}

/// `in` on an `Iterable` calls the `__contains__` of a class of the
/// program, and goes over the items of a class with `__iter__` alone.
#[test]
fn in_takes_a_class_of_the_program_as_an_iterable() {
    same_as_cpython(
        "in_takes_a_class_of_the_program_as_an_iterable",
        indoc! {"
            from typing import Iterable, Iterator


            class Letters:
                def __init__(self, text: str) -> None:
                    self.text = text

                def __iter__(self) -> Iterator[str]:
                    print('iter')
                    return iter(self.text)


            class Bag:
                def __init__(self, items: list[str]) -> None:
                    self.items = items

                def __iter__(self) -> Iterator[str]:
                    return iter(self.items)

                def __contains__(self, x: str) -> bool:
                    print('contains', x)
                    return x in self.items


            def has(xs: Iterable[str], x: str) -> bool:
                return x in xs


            print(has(Letters('abc'), 'b'), has(Letters('abc'), 'z'))
            print(has(Bag(['p']), 'p'), has(Bag(['p']), 'q'), has(['m'], 'm'))
        "},
    );
}

#[test]
fn in_with_a_contains_that_does_not_take_the_item_is_unsupported() {
    let source = indoc! {"
        from typing import Iterable, Iterator


        class Box:
            def __iter__(self) -> Iterator[int]:
                return iter([1, 2])

            def __contains__(self, x: list[int]) -> bool:
                return True


        def has(xs: Iterable[object], x: object) -> bool:
            return x in xs


        print(has(Box(), 1))
    "};
    assert_eq!(
        unsupported_at(source),
        ("an argument of this type".to_owned(), "xs")
    );
}

/// The `__next__` of an `Iterator` is a value that holds the object, of a
/// class of the program or of a builtin iterator. Each read gives a new
/// object, equal to another one of the same iterator.
#[test]
fn the_next_of_an_iterator_is_a_value() {
    same_as_cpython(
        "the_next_of_an_iterator_is_a_value",
        indoc! {"
            from typing import Callable, Iterator, Protocol


            class C:
                def __init__(self) -> None:
                    self.n = 0

                def __iter__(self) -> 'C':
                    return self

                def __next__(self) -> int:
                    self.n += 1
                    if self.n > 3:
                        raise StopIteration
                    return self.n


            def g() -> Iterator[int]:
                yield 7
                yield 8


            def todos(f: Callable[[], int]) -> list[int]:
                xs = []
                try:
                    while True:
                        xs.append(f())
                except StopIteration:
                    return xs


            its: list[Iterator[int]] = [iter([1, 2]), C(), g(), iter({5: 6}), iter(range(2))]
            for it in its:
                f = it.__next__
                print(f == it.__next__, f is it.__next__, f == its[0].__next__)
                print(f(), next(it))
                print(todos(f))
        "},
    );
}

/// The class of the object gives the `__next__`, also when a base has
/// another one, and an exception goes out of the call of the value.
#[test]
fn the_next_of_an_iterator_is_the_one_of_the_class_of_the_object() {
    same_as_cpython(
        "the_next_of_an_iterator_is_the_one_of_the_class_of_the_object",
        indoc! {"
            from typing import Callable, Iterator


            def nome(x: object) -> str:
                return type(x).__name__


            class C:
                def __init__(self, n: int) -> None:
                    self.n = n

                def __iter__(self) -> Iterator[int]:
                    return self

                def __next__(self) -> int:
                    self.n -= 1
                    return 10 // self.n


            class E(C):
                def __next__(self) -> int:
                    return super().__next__() * 100


            def fib() -> Iterator[int]:
                a, b = 0, 1
                while True:
                    yield a
                    a, b = b, a + b


            c = C(4)
            n = c.__next__
            print(n(), n(), n == c.__next__, n == C(4).__next__)
            print(nome(n))
            m = E(4).__next__
            print(m())
            it: Iterator[int] = E(3)
            k = it.__next__
            x: object = k
            print(k(), nome(x))
            print(x == it.__next__)
            h = fib().__next__
            print([h() for _ in range(8)])
            print(sorted([3, 1, 2], key=lambda _: h()))
            d: dict[str, Callable[[], int]] = {'a': iter([5, 6]).__next__, 'b': c.__next__}
            print(d['a'](), d['a']())
            gen = (i * i for i in range(3))
            p = gen.__next__
            print(p(), p(), next(gen))
            r = reversed([1, 2]).__next__
            print(r(), r())
            mm = map(str, [1, 2]).__next__
            print(mm() + mm())
            it2 = iter({'a': 1}.items())
            q = it2.__next__
            k()
        "},
    );
}

/// A `list` of the `__next__` of many iterators is the stack of a search,
/// as `graphlib` has it. A generator that calls its own `__next__` raises
/// the exception of `next`.
#[test]
fn a_list_holds_the_next_of_iterators() {
    same_as_cpython(
        "a_list_holds_the_next_of_iterators",
        indoc! {"
            from typing import Callable, Iterator


            def itens(xs: dict[str, list[str]]) -> None:
                itstack: list[Callable[[], str]] = []
                itstack.append(iter(xs['a']).__next__)
                while itstack:
                    try:
                        x = itstack[-1]()
                        print(x)
                        if x in xs:
                            itstack.append(iter(xs[x]).__next__)
                    except StopIteration:
                        print('fim')
                        itstack.pop()


            class T:
                def __init__(self, it: Iterator[str]) -> None:
                    self.it = it
                    self.prox = it.__next__

                def dois(self) -> str:
                    return self.prox()


            itens({'a': ['b', 'c'], 'b': ['d'], 'c': []})
            t = T(iter('xyz'))
            print(t.dois(), t.prox(), t.prox == t.it.__next__)


            def g() -> Iterator[int]:
                yield 1
                raise ValueError('erro')


            n = g().__next__
            print(n())
            try:
                n()
            except ValueError as e:
                print(e)


            def cont() -> Iterator[int]:
                x = n2()
                yield x


            it = cont()
            n2: Callable[[], int] = it.__next__
            n2()
        "},
    );
}

/// A builtin iterator with a class of its own, as `enumerate`, has the
/// same `__next__`, and past the last item the call has the traceback of
/// a builtin.
#[test]
fn the_next_of_a_builtin_iterator_is_a_value() {
    same_as_cpython(
        "the_next_of_a_builtin_iterator_is_a_value",
        indoc! {"
            from typing import Callable

            xs = [3, 4]
            pares = enumerate(xs).__next__
            i, x = pares()
            print(i, x + 1, pares())
            n = iter('ab').__next__
            print(n() + n())
            nexts: list[Callable[[], object]] = [iter([1]).__next__, iter(['a']).__next__]
            print(nexts[0](), nexts[1]())
            z = zip([1], 'a').__next__
            print(z())
            z()
        "},
    );
}

/// `in` looks for `__contains__` and `list` for `__len__` in the class of the
/// object.
#[test]
fn a_method_that_only_a_subclass_has_runs_through_its_base() {
    succeeds_as_cpython(
        "a_method_that_only_a_subclass_has_runs_through_its_base",
        indoc! {"
            from typing import Iterator


            class A:
                def __iter__(self) -> Iterator[int]:
                    print('iter')
                    return iter([1, 2])


            class Has(A):
                def __contains__(self, x: object) -> bool:
                    print('contains')
                    return x == 5


            class Sized(A):
                def __len__(self) -> int:
                    print('len')
                    return 2


            class Both(Sized):
                def __iter__(self) -> Iterator[int]:
                    print('both')
                    return iter([5])

                def __contains__(self, x: object) -> bool:
                    print('both contains')
                    return False


            class Negative(A):
                def __len__(self) -> int:
                    return -1


            def item(n: int) -> int:
                print('item', n)
                return n


            def total(*args: int) -> int:
                return sum(args)


            def show(a: A) -> None:
                print(item(5) in a, 1 in a, 'x' not in a)
                print(list(a), sorted(a), [*a, 3], tuple(a), total(*a))
                xs = [0]
                xs.extend(a)
                xs += a
                print(xs, set(a), sum(a))


            show(A())
            show(Has())
            show(Sized())
            show(Both())
            try:
                show(Negative())
            except ValueError as e:
                print(e)
        "},
    );
}
