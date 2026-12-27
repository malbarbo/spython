//! The classes of `Protocol` of the program.

use indoc::{formatdoc, indoc};

use super::{path, run, same_as_cpython, unsupported, unsupported_at};

/// The protocol of the tests, which the other classes satisfy.
const WRITER: &str = indoc! {"
    from typing import Protocol


    class Writer(Protocol):
        \"\"\"A writer.\"\"\"

        def write(self, s: str, /) -> object: ...
"};

/// A value of a protocol keeps the object, whose class gives its truth,
/// its `repr`, its `==` and its identity.
#[test]
fn a_value_of_a_protocol_keeps_its_object() {
    same_as_cpython(
        "a_value_of_a_protocol_keeps_its_object",
        &format!(
            "from dataclasses import dataclass\n{WRITER}{}",
            indoc! {"


                class Buf:
                    def __init__(self) -> None:
                        self.parts: list[str] = []

                    def write(self, s: str) -> None:
                        self.parts.append(s)

                    def __len__(self) -> int:
                        return len(self.parts)

                    def __repr__(self) -> str:
                        return f'Buf({self.parts})'


                @dataclass
                class Out:
                    n: int

                    def write(self, s: str) -> object:
                        return None


                def pick(w: Writer | None, other: Writer) -> Writer:
                    if not w:
                        print('vazio', w)
                        return other
                    return w


                b = Buf()
                o = Out(1)
                print(pick(None, o))
                print(pick(b, o))
                x = pick(o, b)
                print(x is o, x is b, x == Out(1), x != o, x)
                ws: list[Writer] = [b, o]
                print(ws, ws[1] == o)
                d: dict[str, Writer] = {'a': b}
                print(d)
            "}
        ),
    );
}

#[test]
fn a_protocol_of_these_forms_is_unsupported() {
    for (body, what, at) in [
        (
            indoc! {"
                class Q(Protocol):
                    def g(self) -> int: ...
                class P(Q, Protocol):
                    def f(self) -> int: ...
            "},
            "a Protocol that extends another class",
            indoc! {"
                class P(Q, Protocol):
                    def f(self) -> int: ..."},
        ),
        (
            indoc! {"
                class P(Protocol):
                    x: int
            "},
            "this statement in a Protocol",
            "x: int",
        ),
        (
            indoc! {"
                class P(Protocol):
                    @property
                    def x(self) -> int: ...
            "},
            "this decorator in a Protocol",
            "@property",
        ),
        (
            indoc! {"
                class P(Protocol):
                    @staticmethod
                    def x() -> int: ...
            "},
            "this decorator in a Protocol",
            "@staticmethod",
        ),
        (
            indoc! {"
                class P(Protocol):
                    def __ceil__(self) -> int: ...
            "},
            "a special method in a Protocol",
            "__ceil__",
        ),
        (
            indoc! {"
                class P(Protocol):
                    def __len__(self) -> int: ...
                def f(p: P) -> int:
                    return p.__len__()
            "},
            "a call of a special method of a Protocol",
            "p.__len__()",
        ),
        (
            indoc! {"
                class P(Protocol):
                    def __add__(self, other: int, /) -> int: ...
                class A:
                    def __add__(self, other: int) -> int:
                        return other
                    def __iadd__(self, other: int) -> 'A':
                        return self
                def f(p: P) -> None:
                    p += 1
                f(A())
            "},
            "an augmented assignment of a Protocol without the method of the assignment that a class has",
            "p += 1",
        ),
        (
            indoc! {"
                class P(Protocol):
                    def __hash__(self) -> int: ...
            "},
            "a special method in a Protocol",
            "__hash__",
        ),
        (
            indoc! {"
                def d() -> int:
                    return 1
                class P(Protocol):
                    def f(self, x: int = d()) -> int: ...
            "},
            "this default in a Protocol",
            "d()",
        ),
        (
            indoc! {"
                from typing import runtime_checkable
                @runtime_checkable
                class P(Protocol):
                    def f(self) -> int: ...
            "},
            "this decorator of a Protocol",
            "@runtime_checkable",
        ),
        (
            indoc! {"
                class P(Protocol):
                    def f(self) -> int: ...
                class B(P):
                    def f(self) -> int:
                        return 1
            "},
            "a class with a Protocol as a base",
            "P",
        ),
        (
            indoc! {"
                class P(Protocol):
                    def f(self) -> int: ...
                def g() -> None:
                    print(P)
            "},
            "a Protocol as a value",
            "P",
        ),
        (
            indoc! {"
                class P(Protocol):
                    def f(self) -> int: ...
                def g(x: P) -> int:
                    return P.f(x)
            "},
            "a call of a method of a class",
            "P.f(x)",
        ),
        (
            indoc! {"
                def g() -> None:
                    class P(Protocol):
                        def f(self) -> int: ...
            "},
            "a class in a function",
            indoc! {"
                class P(Protocol):
                        def f(self) -> int: ..."},
        ),
        (
            indoc! {"
                class A:
                    def f(self) -> int:
                        return 1
                class P(Protocol):
                    def f(self, x: A, /) -> int: ...
                def g(p: P) -> int:
                    return p.f(A())
                print(g(A))
            "},
            "a Protocol that a class object satisfies",
            indoc! {"
                class P(Protocol):
                    def f(self, x: A, /) -> int: ..."},
        ),
        (
            indoc! {"
                from dataclasses import dataclass
                from typing import Callable
                class P(Protocol):
                    def f(self) -> int: ...
                @dataclass
                class A:
                    f: Callable[[], int]
            "},
            "a Protocol that a class object satisfies",
            indoc! {"
                class P(Protocol):
                    def f(self) -> int: ..."},
        ),
    ] {
        let source = format!("from typing import Protocol\n{body}");
        assert_eq!(unsupported_at(&source), (what.to_owned(), at), "{body}");
    }
}

/// A call through a protocol calls the method of the class of the object,
/// with the arguments in order, whatever the names of the parameters, and
/// the defaults of the method of the class.
#[test]
fn a_call_of_a_method_of_a_protocol_calls_the_method_of_the_object() {
    same_as_cpython(
        "a_call_of_a_method_of_a_protocol_calls_the_method_of_the_object",
        indoc! {"
            from dataclasses import dataclass
            from enum import Enum
            from typing import Protocol


            class Shape(Protocol):
                def area(self) -> float: ...

                def scaled(self, k: float, /) -> object: ...

                def describe(self, prefix: str = '', /) -> str: ...


            def log(msg: str) -> str:
                print('log', msg)
                return msg


            class Sq:
                def __init__(self, side: float) -> None:
                    self.side = side

                def area(self) -> float:
                    return self.side * self.side

                def scaled(self, factor: float) -> 'Sq':
                    return Sq(self.side * factor)

                def describe(self, before: str = 'Sq ', after: str = '!') -> str:
                    return before + str(self.side) + after

                def __repr__(self) -> str:
                    return f'Sq({self.side})'


            class Big(Sq):
                def area(self) -> float:
                    return 1000.0


            @dataclass
            class Circle:
                r: float

                def area(self) -> float:
                    return 3.0 * self.r * self.r

                def scaled(self, k: float, /) -> None:
                    print('scaled circle', k)

                def describe(self, prefix: str = 'C') -> str:
                    return prefix + 'circle'


            class Unit(Enum):
                ONE = 1

                def area(self) -> float:
                    return 1.0

                def scaled(self, k: float) -> int:
                    return 7

                def describe(self, p: str = 'u', /) -> str:
                    return p + self.name


            class Holder:
                def __init__(self, s: Shape) -> None:
                    self.s = s

                def total(self) -> float:
                    return self.s.area() + self.s.area()


            def show(s: Shape) -> None:
                print(s.area(), s.scaled(float(len(log('x')))), s.describe())
                print(s.describe(log('p:')))


            shapes: list[Shape] = [Sq(2.0), Big(1.0), Circle(1.0), Unit.ONE]
            for s in shapes:
                show(s)
            print(Holder(Circle(2.0)).total(), Holder(Big(3.0)).total())
        "},
    );
}

/// The call of a method of a protocol takes `None`, a default that is not
/// a literal, a method with `*args`, and a call of the same method inside
/// it. The object runs first, then each argument, and an exception of the
/// method has the frames of CPython.
/// `Self` in a method of a protocol names the protocol, and CPython reads
/// it from `typing`.
#[test]
fn a_method_of_a_protocol_may_give_self() {
    same_as_cpython(
        "a_method_of_a_protocol_may_give_self",
        indoc! {"
            from typing import Protocol, Self


            class Grows(Protocol):
                def grown(self) -> Self: ...


            class P:
                def __init__(self, n: int) -> None:
                    self.n = n

                def grown(self) -> 'P':
                    return P(self.n + 1)

                def __repr__(self) -> str:
                    return f'P({self.n})'


            def twice(g: Grows) -> Grows:
                return g.grown().grown()


            print(twice(P(1)))
        "},
    );
}

#[test]
fn a_call_of_a_method_of_a_protocol_takes_any_argument() {
    for (name, last) in [("ok", ""), ("error", "show(Tree(2), 'a')\n")] {
        same_as_cpython(
            &format!("a_call_of_a_method_of_a_protocol_takes_any_argument_{name}"),
            &format!(
                "{}{last}",
                indoc! {"
                    from typing import Protocol


                    class Node(Protocol):
                        def size(self, label: str | None, /) -> int: ...


                    def start() -> list[int]:
                        print('start')
                        return [1]


                    class Leaf:
                        def size(self, label: str | None, base: list[int] = start(), *rest: int) -> int:
                            print('leaf', label, base, rest)
                            return 1


                    class Tree:
                        n: int

                        def __init__(self, n: int) -> None:
                            self.n = n

                        def size(self, label: str | None) -> int:
                            if label == 'a':
                                raise ValueError(label)
                            child: Node = Leaf() if self.n <= 1 else Tree(self.n - 1)
                            return 1 + child.size(None) + child.size(label)


                    def pick(n: Node) -> Node:
                        print('pick')
                        return n


                    def arg(s: str) -> str:
                        print('arg', s)
                        return s


                    def show(n: Node, label: str | None) -> None:
                        print(n.size(label))


                    print(pick(Tree(3)).size(arg('x')), pick(Leaf()).size(None))
                    show(Tree(2), None)
                "}
            ),
        );
    }
}

/// A value of a protocol may be a value of a builtin type, and a call of a
/// method of the protocol calls the method of that type.
#[test]
fn a_protocol_takes_the_values_of_the_builtins() {
    for (name, source) in [
        (
            "str",
            indoc! {"
                from typing import Protocol


                class Upper(Protocol):
                    def upper(self) -> str: ...


                class Shout:
                    def upper(self) -> str:
                        return 'SHOUT'


                for u in ['abc', Shout(), 'é']:
                    print(u.upper())
            "},
        ),
        (
            "int",
            indoc! {"
                from typing import Protocol


                class Bits(Protocol):
                    def bit_length(self) -> int: ...


                class Wide:
                    def bit_length(self) -> int:
                        return 64


                bits: list[Bits] = [True, 255, Wide(), -1, False]
                print([b.bit_length() for b in bits])
            "},
        ),
        (
            "list",
            indoc! {"
                from typing import Protocol


                class Sink(Protocol):
                    def append(self, x: int, /) -> None: ...


                class Log:
                    def append(self, x: int) -> None:
                        print('log', x)


                def fill(s: Sink) -> None:
                    for i in range(3):
                        s.append(i)


                def later() -> list[int]:
                    xs: list[int] = []
                    fill(xs)
                    return xs


                fill(Log())
                print(later())
            "},
        ),
        (
            "count",
            indoc! {"
                from typing import Protocol


                class Counts(Protocol):
                    def count(self, x: int, /) -> int: ...


                class Zero:
                    def count(self, x: int) -> int:
                        return 0


                cs: list[Counts] = [[1, 2, 1], (1, 1, 1), Zero(), (1, 'a')]
                print([c.count(1) for c in cs])
            "},
        ),
        (
            "any",
            indoc! {"
                from typing import Protocol


                class Anything(Protocol):
                    pass


                xs: list[Anything] = [1, 'a', [1, 2], None, 2.5, True, {'a': 1}, (1, 2)]
                print(len(xs), xs[:3], xs[3:6], xs[6:])
                print([x == 1 for x in xs])
                print(hash(xs[0]), hash(xs[5]))
                try:
                    print(hash(xs[2]))
                except TypeError as e:
                    print(e)
            "},
        ),
    ] {
        same_as_cpython(
            &format!("a_protocol_takes_the_values_of_the_builtins_{name}"),
            source,
        );
    }
}

#[test]
fn a_call_of_a_method_of_a_protocol_of_these_forms_is_unsupported() {
    for (body, what, at) in [
        (
            indoc! {"
                class A:
                    def f(self, x: int = 0) -> int:
                        return x
                def g(p: P) -> int:
                    return p.f(x=1)
            "},
            "a keyword argument of a method of a Protocol",
            "x=1",
        ),
        (
            indoc! {"
                class H:
                    def __call__(self, x: int = 0) -> int:
                        return x
                class A:
                    @property
                    def f(self) -> H:
                        return H()
                def g(p: P) -> int:
                    return p.f(1)
            "},
            "a method of a Protocol that a class has as a decorated method",
            "p.f(1)",
        ),
        (
            indoc! {"
                from enum import IntEnum
                class A(IntEnum):
                    X = 1
                    def f(self, x: int = 0) -> int:
                        return x
                def g(p: P) -> int:
                    return p.f(1)
            "},
            "an operation on a Protocol that an IntEnum or a StrEnum satisfies",
            "p.f(1)",
        ),
    ] {
        let source = formatdoc! {"
            from typing import Protocol
            class P(Protocol):
                def f(self, x: int = 0) -> int: ...
            {body}"};
        assert_eq!(unsupported_at(&source), (what.to_owned(), at), "{body}");
    }
    let source = indoc! {"
        from typing import NamedTuple, Protocol


        class P(Protocol):
            def _asdict(self) -> dict[str, object]: ...


        class A(NamedTuple):
            x: int


        def g(p: P) -> None:
            print(p._asdict())
    "};
    assert_eq!(
        unsupported_at(source),
        (
            "a method of a Protocol that a class has without a def".to_owned(),
            "p._asdict()"
        )
    );
}

#[test]
fn a_protocol_takes_the_special_methods_of_one_value() {
    for (name, source) in [
        (
            "len",
            indoc! {"
            from typing import Protocol


            class Sized(Protocol):
                def __len__(self) -> int: ...


            class Three:
                def __len__(self) -> int:
                    print('len')
                    return 3


            def size(s: Sized) -> int:
                return len(s)


            def later() -> None:
                print(size({1: 'a'}), size(range(4)), size(frozenset([1, 2])))


            for s in [[1, 2], 'abc', Three(), (1, 2, 3, 4), {'a': 1}, {1.5}]:
                print(size(s), 'cheio' if s else 'vazio')
            later()
            print(size(''), bool(Three()))
        "},
        ),
        (
            "iter",
            indoc! {"
            from typing import Iterator, Protocol


            class Many(Protocol):
                def __iter__(self) -> Iterator[int]: ...


            class Count:
                def __init__(self, n: int) -> None:
                    self.n = n

                def __iter__(self) -> Iterator[int]:
                    return iter(range(self.n))


            class Sized3:
                def __iter__(self) -> Iterator[int]:
                    print('iter')
                    return iter([7, 8, 9])

                def __len__(self) -> int:
                    print('len')
                    return 3


            class Down:
                def __init__(self, n: int) -> None:
                    self.n = n

                def __iter__(self) -> 'Down':
                    return self

                def __next__(self) -> int:
                    if self.n == 0:
                        raise StopIteration
                    self.n -= 1
                    return self.n


            def show(m: Many) -> None:
                for x in m:
                    print(x, end=' ')
                print('|', sum(m), list(m), sorted(m, reverse=True), 2 in m)
                it = iter(m)
                print(next(it), next(it, -1), [*m], min(m))


            def later() -> None:
                show({4: 'a', 5: 'b'})
                show(frozenset([6]))


            for m in [[1, 2, 3], Count(3), (4, 5), range(2, 5), {9, 10}]:
                show(m)
            show(Sized3())
            show(Down(3))
            later()
        "},
        ),
        (
            "next",
            indoc! {"
            from typing import Protocol


            class Step(Protocol):
                def __next__(self) -> int: ...


            class Up:
                def __init__(self) -> None:
                    self.n = 0

                def __next__(self) -> int:
                    self.n += 1
                    if self.n > 2:
                        raise StopIteration
                    return self.n


            def take(s: Step) -> None:
                print(next(s), next(s, None), next(s, -1))


            take(Up())
            take(iter([5, 6, 7, 8]))
            take(iter(range(1)))
            take(iter({8: 'x'}))
        "},
        ),
        (
            "items",
            indoc! {"
                from typing import Protocol


                class Get(Protocol):
                    def __getitem__(self, i: int, /) -> object: ...

                    def __contains__(self, x: object, /) -> bool: ...


                class Table(Protocol):
                    def __setitem__(self, i: int, v: int, /) -> None: ...

                    def __delitem__(self, i: int, /) -> None: ...


                class Grid:
                    def __init__(self) -> None:
                        self.cells = {0: 5}

                    def __getitem__(self, i: int) -> int:
                        print('get', i)
                        return self.cells[i]

                    def __setitem__(self, i: int, v: int) -> None:
                        print('set', i, v)
                        self.cells[i] = v

                    def __delitem__(self, i: int) -> None:
                        print('del', i)
                        del self.cells[i]

                    def __contains__(self, x: object) -> bool:
                        return x in self.cells

                    def __repr__(self) -> str:
                        return f'Grid({self.cells})'


                def at(i: int) -> int:
                    print('at', i)
                    return i


                def look(g: Get) -> None:
                    print(g[at(0)], g[-1] if 1 in g else None, 'a' in g, 0 in g)


                def change(t: Table) -> None:
                    t[at(0)] = 7
                    del t[at(0)]
                    print(t)


                look([1, 2])
                look((1, 'a'))
                look(range(3))
                look({0: 'zero', 1: 'um', -1: 'menos'})
                look(Grid())
                change([1, 2, 3])
                change({0: 1, 1: 2})
                change(Grid())
                empty: list[int] = []
                try:
                    look(empty)
                except IndexError as e:
                    print('erro', e)
                g = Grid()
                del g[0]
                look(g)
            "},
        ),
        (
            "truth",
            indoc! {"
                from typing import Protocol


                class Truth(Protocol):
                    def __bool__(self) -> bool: ...


                class Never:
                    def __bool__(self) -> bool:
                        return False


                ts: list[Truth] = [0, 1, 0.0, 2.5, None, True, Never()]
                print([bool(t) for t in ts], [1 if t else 0 for t in ts])
            "},
        ),
    ] {
        same_as_cpython(
            &format!("a_protocol_takes_the_special_methods_{name}"),
            source,
        );
    }
}

/// An order of values of a protocol follows the protocol of CPython for the
/// types of the two values, with the reflected method of a subclass on the
/// right first, and the `TypeError` for two types without an order.
#[test]
fn a_protocol_takes_an_order() {
    same_as_cpython(
        "a_protocol_takes_an_order",
        indoc! {"
            from dataclasses import dataclass
            from typing import Protocol, Self


            class Ord(Protocol):
                def __lt__(self, other: Self, /) -> bool: ...


            class Greater(Protocol):
                def __gt__(self, other: Self, /) -> bool: ...


            class V:
                def __init__(self, n: int) -> None:
                    self.n = n

                def __lt__(self, other: 'V') -> bool:
                    print('V.lt')
                    return self.n < other.n

                def __gt__(self, other: 'V') -> bool:
                    print('V.gt')
                    return self.n > other.n

                def __repr__(self) -> str:
                    return f'V({self.n})'


            class W(V):
                def __gt__(self, other: V) -> bool:
                    print('W.gt')
                    return self.n > other.n


            class X(V):
                pass


            class G:
                def __init__(self, n: int) -> None:
                    self.n = n

                def __gt__(self, other: 'G') -> bool:
                    print('G.gt')
                    return self.n > other.n


            @dataclass(order=True)
            class D:
                n: int


            def less(a: Ord, b: Ord) -> bool:
                return a < b


            def chain(a: Ord, b: Ord, c: Ord) -> bool:
                return a < b < c


            def greater(a: Greater, b: Greater) -> bool:
                return a < b


            print(less(1, 2.5), less(2.5, True), less(False, 1), less('b', 'a'))
            print(less([1, 2], [1, 3]), less((1, 'a'), (1, 'b')), less({1}, {1, 2}))
            print(less(V(1), V(2)), less(V(1), W(2)), less(W(1), V(2)), less(V(1), X(2)))
            print(less(D(1), D(2)), greater(G(1), G(2)), greater(3, 2))
            print(chain(1, 2, 3), chain(V(1), V(3), V(2)))
            o: Ord = 1
            print(o < 2, 0 < o, o < 1.5)
            xs: list[Ord] = [3, 1.5, True, 2]
            print(sorted(xs), min(xs), max(xs), max(D(1), D(3)))
            pairs: list[tuple[Ord, Ord]] = [(1, 'a'), ('a', [1]), ([1], (1,)), (2.5, 'b')]
            for a, b in pairs:
                try:
                    print(less(a, b))
                except TypeError as e:
                    print(e)
            ys: list[Ord] = [1, 'a']
            ys.sort()
        "},
    );
}

/// An operator on values of a protocol, on either side, is the operator on
/// the types of the values. Two builtin types without the operator raise the
/// `TypeError` of CPython, with the message of a concatenation or of a
/// repetition for a `str`, a list and a tuple.
#[test]
fn a_protocol_takes_the_operators() {
    same_as_cpython(
        "a_protocol_takes_the_operators",
        indoc! {"
            from typing import Protocol, Self


            class Add(Protocol):
                def __add__(self, other: Self, /) -> Self: ...


            class Mul(Protocol):
                def __mul__(self, other: int, /) -> object: ...


            class Sub(Protocol):
                def __sub__(self, other: Self, /) -> Self: ...


            class Less(Protocol):
                def __sub__(self, other: 'Money', /) -> 'Money': ...


            class Money:
                def __init__(self, cents: int) -> None:
                    self.cents = cents

                def __add__(self, other: 'Money') -> 'Money':
                    return Money(self.cents + other.cents)

                def __sub__(self, other: 'Money') -> 'Money':
                    print('Money.sub')
                    return Money(self.cents - other.cents)

                def __rsub__(self, other: 'Money') -> 'Money':
                    print('Money.rsub')
                    return Money(other.cents - self.cents)

                def __repr__(self) -> str:
                    return f'Money({self.cents})'


            class Tip(Money):
                def __rsub__(self, other: Money) -> Money:
                    print('Tip.rsub')
                    return Money(0)


            def plus(a: Add, b: Add) -> Add:
                return a + b


            def times(a: Mul, n: int) -> object:
                return a * n


            def minus(a: Sub, b: Sub) -> Sub:
                return a - b


            def less(a: Less, b: Money) -> Money:
                return a - b


            adds: list[tuple[Add, Add]] = [
                (1, 2), ('a', 'b'), ([1], [2]), (Money(1), Money(2)),
                (1, 'a'), ('a', 1), ([1], 'a'), ('a', [1]), ([1], 1), (1, [1]),
            ]
            for a, b in adds:
                try:
                    print(plus(a, b))
                except TypeError as e:
                    print('TypeError:', e)
            muls: list[Mul] = [3, 'ab', [1], (1, 2), 1.5, True]
            print([times(m, 2) for m in muls], times('x', True))
            subs: list[tuple[Sub, Sub]] = [
                (5, 3), ({1, 2}, {1}), (Money(5), Money(2)), ({1}, 1), (1, {1}),
            ]
            for a, b in subs:
                try:
                    print(minus(a, b))
                except TypeError as e:
                    print('TypeError:', e)
            print(less(Money(5), Tip(2)), less(Tip(5), Money(2)))
            def bump(a: Add, b: Add) -> Add:
                a += b
                return a


            xs = [1]
            print(bump(xs, [2]), xs, bump('x', 'y'), bump(Money(1), Money(2)), bump(3, 4))
            bumps: list[tuple[Add, Add]] = [('x', 1), (3, 'a'), ([1], 2)]
            for a, b in bumps:
                try:
                    print(bump(a, b))
                except TypeError as e:
                    print('TypeError:', e)
        "},
    );
}

/// A list of `int` does not hold a `str`, which `+=` of a protocol of
/// `Self` may give it, so the program stops when it runs.
#[test]
fn a_protocol_takes_a_method_that_another_type_of_a_copy_has() {
    same_as_cpython(
        "a_protocol_takes_a_method_that_another_type_of_a_copy_has",
        indoc! {"
            from typing import Protocol


            class Sized(Protocol):
                def __len__(self) -> int: ...


            class Words(Protocol):
                def split(self) -> list[str]: ...


            def size(s: Sized) -> int:
                return len(s)


            def count(w: Words) -> int:
                return len(w.split())


            k = type(3)
            print(k, size([1, 2]), size('abc'))
            print(count('a b c'))
        "},
    );
}

#[test]
fn a_method_of_a_protocol_that_the_compiler_does_not_take_on_a_copy_stops_the_program() {
    let name = "a_method_of_a_protocol_that_the_compiler_does_not_take_on_a_copy_stops_the_program";
    let output = run(
        name,
        indoc! {"
            from typing import Protocol


            class Notes(Protocol):
                def add_note(self, note: str, /) -> None: ...


            def note(n: Notes) -> None:
                n.add_note('a')


            print('start')
            note(ValueError())
        "},
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "start\n", "stdout");
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        format!(
            "Traceback (most recent call last):\n  \
             File \"{file}\", line 13, in <module>\n    \
             note(ValueError())\n    \
             ~~~~^^^^^^^^^^^^^^\n  \
             File \"{file}\", line 9, in note\n    \
             n.add_note('a')\n    \
             ~~~~~~~~~~^^^^^\n\
             spython: the wasmgc backend does not support the method add_note on a value of the type ValueError\n",
            file = path(name, "py").display()
        ),
        "stderr"
    );
    assert_eq!(output.status.code(), Some(1), "exit code");
}

#[test]
fn an_operator_on_copies_that_the_compiler_does_not_hold_together_stops_the_program() {
    let name = "an_operator_on_copies_that_the_compiler_does_not_hold_together_stops_the_program";
    let output = run(
        name,
        indoc! {"
            from typing import Protocol, Self


            class Or(Protocol):
                def __or__(self, other: Self, /) -> Self: ...


            def bump(a: Or, b: Or) -> Or:
                a |= b
                return a


            print(bump(1, 2))
            print(bump({1: 2}, {3: 4}))
        "},
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "3\n", "stdout");
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        format!(
            "Traceback (most recent call last):\n  \
             File \"{file}\", line 14, in <module>\n    \
             print(bump({{1: 2}}, {{3: 4}}))\n          \
             ~~~~^^^^^^^^^^^^^^^^\n  \
             File \"{file}\", line 9, in bump\n    \
             a |= b\n\
             spython: the wasmgc backend does not support |= on these values of the types dict and dict\n",
            file = path(name, "py").display()
        ),
        "stderr"
    );
    assert_eq!(output.status.code(), Some(1), "exit code");
}

/// The other operand is of a type variable, whose type only the program
/// knows.
#[test]
fn an_operator_on_an_operand_of_another_type_says_the_type() {
    let output = run(
        "an_operator_on_an_operand_of_another_type_says_the_type",
        indoc! {"
            from typing import Protocol


            class Or[T](Protocol):
                def __or__(self, other: T, /) -> object: ...


            def both[T](a: Or[T], b: T) -> object:
                return a | b


            print(both(1, 2))
            print(both({1: 2}.keys(), [1]))
        "},
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "3\n", "stdout");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("line 9, in both")
            && stderr.ends_with(
                "\nspython: the wasmgc backend does not support | with an operand of the type list\n"
            ),
        "{stderr}"
    );
    assert_eq!(output.status.code(), Some(1), "exit code");
}

/// The `+=` of a list takes the items of a value of a protocol, after the
/// `__radd__` of an object.
#[test]
fn a_list_in_a_protocol_takes_the_items_of_another_value() {
    same_as_cpython(
        "a_list_in_a_protocol_takes_the_items_of_another_value",
        indoc! {"
            from typing import Iterator, Protocol, Self


            class Add(Protocol):
                def __add__(self, other: Self, /) -> Self: ...


            class Items(Protocol):
                def __iter__(self) -> Iterator[int]: ...


            class Plain:
                def __add__(self, o: 'Plain') -> 'Plain':
                    return self


            class Never:
                def __add__(self, o: 'Never') -> 'Never':
                    return self

                def __radd__(self, o: object) -> int:
                    return NotImplemented


            class Radd:
                def __add__(self, o: 'Radd') -> 'Radd':
                    return self

                def __radd__(self, o: list[int]) -> list[int]:
                    return [7]


            class Both:
                def __add__(self, o: 'Both') -> 'Both':
                    return self

                def __iter__(self) -> Iterator[int]:
                    return iter([3])


            def bump(a: Add, b: Add) -> None:
                try:
                    a += b
                    print(a)
                except TypeError as e:
                    print('TypeError:', e)


            def put(xs: list[int], ys: Items) -> None:
                xs += ys
                xs.extend(ys)
                print(xs)


            bump([1], 'ab')
            bump([1], Plain())
            bump([1], Never())
            bump([1], Radd())
            bump([1], Both())
            xs = [1, 2]
            put(xs, xs)
            put([1], range(2))
            put([1], Both())
        "},
    );
}

/// `-`, `+` and `~` on a value of a protocol call the method of the type of
/// the value.
#[test]
fn a_protocol_takes_the_unary_operators() {
    same_as_cpython(
        "a_protocol_takes_the_unary_operators",
        indoc! {"
            from typing import Protocol


            class Neg(Protocol):
                def __neg__(self) -> object: ...


            class Inv(Protocol):
                def __invert__(self) -> int: ...


            class Pos(Protocol):
                def __pos__(self) -> object: ...


            class V:
                def __init__(self, n: int) -> None:
                    self.n = n

                def __neg__(self) -> 'V':
                    return V(-self.n)

                def __pos__(self) -> 'V':
                    print('pos')
                    return self

                def __invert__(self) -> int:
                    return 99

                def __repr__(self) -> str:
                    return f'V({self.n})'


            def neg(x: Neg) -> object:
                return -x


            def inv(x: Inv) -> int:
                return ~x


            def pos(x: Pos) -> object:
                return +x


            print(neg(3), neg(2.5), neg(True), neg(V(4)))
            print(inv(5), inv(V(1)), inv(-1))
            print(pos(3), pos(-2.5), pos(False), pos(V(2)))
        "},
    );
}

/// `with` over a value of a protocol calls `__enter__` and `__exit__` of the
/// class of the value, and `__exit__` keeps an exception from going on when
/// it gives a true value.
#[test]
fn a_protocol_takes_a_with() {
    same_as_cpython(
        "a_protocol_takes_a_with",
        indoc! {"
            from typing import Protocol, Self


            class Managed(Protocol):
                def __enter__(self) -> Self: ...

                def __exit__(
                    self,
                    kind: type[BaseException] | None,
                    error: BaseException | None,
                    tb: object,
                    /,
                ) -> bool | None: ...


            class Quiet:
                def __init__(self, name: str) -> None:
                    self.name = name

                def __enter__(self) -> 'Quiet':
                    print('enter', self.name)
                    return self

                def __exit__(
                    self,
                    kind: type[BaseException] | None,
                    error: BaseException | None,
                    tb: object,
                ) -> bool:
                    print('exit', self.name, kind, error)
                    return True


            class Loud:
                def __enter__(self) -> 'Loud':
                    print('enter loud')
                    return self

                def __exit__(
                    self,
                    kind: type[BaseException] | None,
                    error: BaseException | None,
                    tb: object,
                ) -> None:
                    print('exit loud', kind, error)


            def use(m: Managed, fail: bool) -> None:
                with m as n:
                    print(n is m)
                    if fail:
                        raise ValueError('bad')
                print('after')


            for m in [Quiet('a'), Loud()]:
                for fail in [False, True]:
                    try:
                        use(m, fail)
                    except ValueError as e:
                        print('ValueError:', e)
            ms: list[Managed] = [Quiet('b'), Loud()]
            with ms[0], ms[1]:
                print('body')


            class Counted(Protocol):
                def __enter__(self) -> int: ...

                def __exit__(self, kind: object, error: object, tb: object, /) -> None: ...


            class Counter:
                def __enter__(self) -> int:
                    return 41

                def __exit__(self, kind: object, error: object, tb: object) -> None:
                    print('exit counter', error)


            def count(c: Counted) -> int:
                with c as n:
                    return n + 1


            print(count(Counter()))
        "},
    );
}

/// A call of a value of a protocol of `__call__` calls the object of a class
/// with `__call__` or the function that the value is, either of which may
/// take its last argument from a default.
#[test]
fn a_protocol_takes_a_call() {
    same_as_cpython(
        "a_protocol_takes_a_call",
        indoc! {"
            from typing import Callable, Protocol


            class F(Protocol):
                def __call__(self, x: int, /) -> int: ...


            class Add:
                def __init__(self, n: int) -> None:
                    self.n = n

                def __call__(self, x: int) -> int:
                    return x + self.n

                def __repr__(self) -> str:
                    return f'Add({self.n})'


            class Scale:
                def __init__(self, k: int) -> None:
                    self.k = k

                def times(self, x: int) -> int:
                    return x * self.k


            def double(x: int) -> int:
                return 2 * x


            def times(x: int, e: int = 3) -> int:
                return x * e


            def apply(f: F, x: int) -> int:
                return f(x)


            a = Add(1)
            less: Callable[[int], int] = lambda x: x - 1
            fs: list[F] = [a, double, times, Scale(5).times, less]
            print([apply(f, 2) for f in fs], [f(3) for f in fs])
            print(fs[0], fs[0] is a, fs[1] is double)


            class G(Protocol):
                def __call__(self, x: int, y: str, /) -> object: ...


            class Join:
                def __call__(self, x: int, y: str, z: bool = True) -> str:
                    return y * x if z else y


            def make(g: G, x: int) -> object:
                return g(x, 'ab')


            def pair(x: int, y: str) -> tuple[int, str]:
                return (x, y)


            def first(x: object, y: object) -> object:
                return x


            def nothing(x: int, y: str) -> None:
                print('nothing', x, y)


            gs: list[G] = [Join(), pair, first, nothing]
            for g in gs:
                print(make(g, 2))
            k: Callable[[int, str], float] = lambda x, y: x / 4
            print(make(k, 3))
        "},
    );
}

/// The `__index__` of a protocol gives the `int` of the type of the value,
/// after every operand runs, as CPython converts the operands in the
/// builtin.
#[test]
fn a_protocol_takes_an_index() {
    same_as_cpython(
        "a_protocol_takes_an_index",
        indoc! {"
            import math
            from typing import Protocol


            class Indexable(Protocol):
                def __index__(self) -> int: ...


            class Two:
                def __index__(self) -> int:
                    print('index')
                    return 2


            def f() -> int:
                print('f')
                return 4


            def show(p: Indexable, q: Indexable) -> None:
                xs = [10, 20, 30, 40, 50]
                print(xs[p], xs[p:q], xs[q:p:-1], list(range(p)))
                print([0] * p, p * [1], math.factorial(p), repr(chr(p)))
                print(round(1.23456, p), round(12345, p), repr(range(p)))
                print(xs[p:f()], list(range(p, f())), xs[0:5:p])


            for p in [Two(), 3, True]:
                show(p, Two())
                show(1, p)
        "},
    );
}

#[test]
fn an_index_of_a_protocol_of_these_forms_is_unsupported() {
    for (body, what, at) in [
        (
            indoc! {"
                def g(p: P) -> int:
                    return [1, 2].pop(p)
            "},
            "an argument of this type",
            "[1, 2].pop(p)",
        ),
        (
            indoc! {"
                from enum import IntEnum
                class A(IntEnum):
                    X = 1
                def g(p: P) -> int:
                    return [1, 2][p]
            "},
            "an operation on a Protocol that an IntEnum or a StrEnum satisfies",
            "p",
        ),
        (
            indoc! {"
                from enum import IntFlag
                class A(IntFlag):
                    X = 1
                def g(p: P) -> int:
                    return [1, 2][p]
            "},
            "an operation on a Protocol that an IntEnum or a StrEnum satisfies",
            "p",
        ),
    ] {
        let source = formatdoc! {"
            from typing import Protocol
            class P(Protocol):
                def __index__(self) -> int: ...
            {body}"};
        assert_eq!(unsupported_at(&source), (what.to_owned(), at), "{body}");
    }
}

/// `abs` of a value of a protocol gives the `abs` of the type of the value,
/// and an `int` stays an `int` in a protocol whose `__abs__` gives a
/// `float`.
#[test]
fn a_protocol_takes_abs() {
    same_as_cpython(
        "a_protocol_takes_abs",
        indoc! {"
            from typing import Protocol


            class Absolute(Protocol):
                def __abs__(self) -> int: ...


            class FloatAbsolute(Protocol):
                def __abs__(self) -> float: ...


            class Minus:
                def __init__(self, n: int) -> None:
                    self.n = n

                def __abs__(self) -> int:
                    print('abs', self.n)
                    return -self.n


            def absolute(p: Absolute) -> int:
                return abs(p)


            def float_absolute(p: FloatAbsolute) -> float:
                return abs(p)


            for p in [-3, True, False, Minus(-4)]:
                print(absolute(p))
            for q in [-3, True, -0.0, -2.5, Minus(-5)]:
                x = float_absolute(q)
                print(x, type(x).__name__)
        "},
    );
}

/// `round` of a value of a protocol gives the `round` of the type of the
/// value. The `__round__` of a class takes the digits as they are, and the
/// one of a number takes their `__index__`, after the digits run.
#[test]
fn a_protocol_takes_round() {
    same_as_cpython(
        "a_protocol_takes_round",
        indoc! {"
            from typing import Protocol


            class Whole(Protocol):
                def __round__(self) -> int: ...


            class Digits(Protocol):
                def __round__(self, n: int, /) -> float: ...


            class Indexable(Protocol):
                def __index__(self) -> int: ...


            class Money:
                def __round__(self, n: int = 0) -> int:
                    print('round', n)
                    return 7


            class One:
                def __index__(self) -> int:
                    print('index')
                    return 1


            def whole(p: Whole) -> int:
                return round(p)


            def whole_none(p: Whole) -> int:
                return round(p, None)


            def digits(p: Digits, n: int) -> float:
                return round(p, n)


            def digits_true(p: Digits) -> float:
                return round(p, True)


            def n() -> int:
                print('n')
                return -1


            for p in [2.5, 3.5, -0.5, True, 7, Money()]:
                print(whole(p), whole_none(p))
            for q in [2.675, -0.4, 15, 25, -15, 5, True, 1.25, Money()]:
                for k in [2, 1, 0, -1]:
                    x = digits(q, k)
                    print(x, type(x).__name__)
                print(digits_true(q), round(q, n()) if isinstance(q, float) else 0)
            for f in [float('inf'), float('nan')]:
                try:
                    print(whole(f))
                except (OverflowError, ValueError) as e:
                    print(type(e).__name__, e)
        "},
    );
}

/// `round(p, q)` of numbers takes the `__index__` of `q` after both
/// operands run.
#[test]
fn a_protocol_takes_round_to_an_index() {
    same_as_cpython(
        "a_protocol_takes_round_to_an_index",
        indoc! {"
            from typing import Protocol


            class Digits(Protocol):
                def __round__(self, n: int, /) -> float: ...


            class Indexable(Protocol):
                def __index__(self) -> int: ...


            class One:
                def __index__(self) -> int:
                    print('index')
                    return 1


            def indexed(p: Digits, q: Indexable) -> float:
                return round(p, q)


            for q in [2.675, 15, True]:
                print(indexed(q, One()), indexed(q, 1), indexed(q, True))
        "},
    );
}

#[test]
fn a_round_of_a_protocol_to_an_index_of_a_class_is_unsupported() {
    let source = indoc! {"
        from typing import Protocol


        class Digits(Protocol):
            def __round__(self, n: int, /) -> float: ...


        class Indexable(Protocol):
            def __index__(self) -> int: ...


        class Money:
            def __round__(self, n: int) -> float:
                return 1.0


        def indexed(p: Digits, q: Indexable) -> float:
            return round(p, q)
    "};
    assert_eq!(
        unsupported_at(source),
        ("round to this number of digits".to_owned(), "q")
    );
}

/// `int` of a value of a protocol gives the `int` of the type of the
/// value, by `__int__` before `__index__`.
#[test]
fn a_protocol_takes_int() {
    same_as_cpython(
        "a_protocol_takes_int",
        indoc! {"
            from typing import Protocol


            class Integral(Protocol):
                def __int__(self) -> int: ...


            class Indexable(Protocol):
                def __index__(self) -> int: ...


            class Both:
                def __int__(self) -> int:
                    print('int')
                    return 1

                def __index__(self) -> int:
                    print('index')
                    return 2


            class Index:
                def __index__(self) -> int:
                    print('index')
                    return 3


            def integral(p: Integral) -> int:
                return int(p)


            def indexable(p: Indexable) -> int:
                return int(p)


            for p in [-3.9, 3.9, True, 5, Both()]:
                print(integral(p))
            for q in [True, 5, Both(), Index()]:
                print(indexable(q))
            for f in [float('inf'), float('nan')]:
                try:
                    print(integral(f))
                except (OverflowError, ValueError) as e:
                    print(type(e).__name__, e)
        "},
    );
}

/// `float` of a value of a protocol gives the `float` of the type of the
/// value, by `__float__` before `__index__`, even when the protocol
/// declares only `__index__`.
#[test]
fn a_protocol_takes_float() {
    same_as_cpython(
        "a_protocol_takes_float",
        indoc! {"
            from typing import Protocol


            class Real(Protocol):
                def __float__(self) -> float: ...


            class Indexable(Protocol):
                def __index__(self) -> int: ...


            class Both:
                def __float__(self) -> float:
                    print('float')
                    return 1.5

                def __index__(self) -> int:
                    print('index')
                    return 2


            class Index:
                def __index__(self) -> int:
                    return 3


            def real(p: Real) -> float:
                return float(p)


            def indexable(p: Indexable) -> float:
                return float(p)


            for p in [-3.5, True, 5, Both()]:
                print(real(p))
            for q in [True, 5, Both(), Index()]:
                print(indexable(q))
        "},
    );
}

/// A `__float__` that raises through a protocol points at the line of
/// the call, as CPython does.
#[test]
fn a_float_of_a_protocol_that_raises_shows_the_call() {
    let program = indoc! {"
        from typing import Protocol


        class Real(Protocol):
            def __float__(self) -> float: ...


        class Bad:
            def __float__(self) -> float:
                raise ValueError('bad')


        def two(a: Real, b: Real) -> float:
            return float(a) + float(b)


        def lines(a: Real, b: Real) -> float:
            return (
                float(a)
                +
                float(b)
            )


        def one(p: Real) -> None:
            y = float(p)
            print(y)


    "};
    for (i, call) in ["two(1.0, Bad())", "lines(1.0, Bad())", "one(Bad())"]
        .iter()
        .enumerate()
    {
        same_as_cpython(
            &format!("a_float_of_a_protocol_that_raises_shows_the_call_{i}"),
            &format!("{program}{call}\n"),
        );
    }
}

/// A function of `math` takes the `float` of a value of a protocol, and
/// `math.floor` of an `int` gives the `int`.
#[test]
fn a_protocol_takes_the_math_functions() {
    same_as_cpython(
        "a_protocol_takes_the_math_functions",
        indoc! {"
            import math
            from typing import Protocol


            class Real(Protocol):
                def __float__(self) -> float: ...


            class Quarter:
                def __float__(self) -> float:
                    print('float')
                    return 2.25


            def show(p: Real) -> None:
                print(math.sqrt(p), math.floor(p), math.ceil(p))
                print(math.isnan(p), math.hypot(p, 1), math.fabs(p), math.log(p, 2))


            for p in [4, 6.25, True, Quarter()]:
                show(p)
        "},
    );
}

/// `reversed` of a value of a protocol gives the `reversed` of the type of
/// the value, by `__reversed__` or by the items of a sequence.
#[test]
fn a_protocol_takes_reversed() {
    same_as_cpython(
        "a_protocol_takes_reversed",
        indoc! {"
            from typing import Iterator, Protocol


            class Reversible(Protocol):
                def __reversed__(self) -> Iterator[object]: ...


            class Sequence(Protocol):
                def __len__(self) -> int: ...

                def __getitem__(self, i: int, /) -> object: ...


            class Back:
                def __reversed__(self) -> Iterator[object]:
                    print('reversed')
                    return iter([3, 2, 1])


            def back(p: Reversible) -> list[object]:
                return list(reversed(p))


            def items(p: Sequence) -> list[object]:
                return list(reversed(p))


            d = {'a': 1, 'b': 2}
            for p in [Back(), [1, 2], 'ab', (1, 2, 3), range(3), d, d.keys(), d.values(), d.items()]:
                print(back(p))
            for q in [[1, 2], 'ab', (1, 2, 3), range(3)]:
                print(items(q))
        "},
    );
}

#[test]
fn a_reversed_of_a_protocol_of_these_forms_is_unsupported() {
    let source = indoc! {"
        from typing import Protocol


        class Sequence(Protocol):
            def __len__(self) -> int: ...

            def __getitem__(self, i: int, /) -> int: ...


        class Items:
            def __len__(self) -> int:
                return 1

            def __getitem__(self, i: int) -> int:
                return i


        def items(p: Sequence) -> list[int]:
            return list(reversed(p))
    "};
    assert_eq!(
        unsupported_at(source),
        ("an iterable of this type: Sequence".to_owned(), "p")
    );
    let source = indoc! {"
        from enum import StrEnum
        from typing import Iterator, Protocol


        class Reversible(Protocol):
            def __reversed__(self) -> Iterator[str]: ...


        class Color(StrEnum):
            RED = 'red'


        def back(p: Reversible) -> list[str]:
            return list(reversed(p))
    "};
    assert_eq!(
        unsupported_at(source),
        (
            "a Protocol that a class object satisfies".to_owned(),
            indoc! {"
                class Reversible(Protocol):
                    def __reversed__(self) -> Iterator[str]: ..."}
        )
    );
}

/// The suggestion of a `NameError` takes the name of a protocol once its
/// `class` statement runs.
#[test]
fn the_name_error_suggests_a_protocol_after_its_class() {
    let source = |before: &str, after: &str| {
        formatdoc! {"
            from typing import Protocol


            def f() -> None:
                print(Writre)


            {before}
            class Writer(Protocol):
                def write(self, s: str, /) -> object: ...


            {after}
            if len('a') == 2:
                Writre = 1
        "}
    };
    for (name, source) in [
        ("the_name_error_before_a_protocol", source("f()", "")),
        ("the_name_error_after_a_protocol", source("", "f()")),
    ] {
        same_as_cpython(name, &source);
    }
}

#[test]
fn a_protocol_and_a_typed_dict_name_a_class_above_them() {
    same_as_cpython(
        "a_protocol_and_a_typed_dict_name_a_class_above_them",
        indoc! {"
            from typing import Protocol, TypedDict


            class Ponto:
                x = 2


            U = int | Ponto


            class Forma(Protocol):
                def soma(self, p: Ponto, /) -> Ponto: ...

                def u(self) -> U: ...


            class D(TypedDict):
                p: Ponto
                u: U
                f: Forma


            class K:
                def soma(self, p: Ponto) -> Ponto:
                    return p

                def u(self) -> U:
                    return 3


            def g(f: Forma) -> None:
                print(f.soma(Ponto()).x, f.u())


            d: D = {'p': Ponto(), 'u': 1, 'f': K()}
            g(d['f'])
            print(d['p'].x, d['u'])
        "},
    );
}

#[test]
fn a_name_of_a_class_and_of_a_protocol_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            from typing import Protocol


            class P(Protocol):
                def f(self) -> int: ...


            class P:
                def g(self) -> int:
                    return 3


            print(P().g())
        "}),
        "a name of a class and of a type"
    );
}

/// A function is a key of a Protocol with `__call__`. Two bound methods of
/// the same object are the same key, and an adapter is the function that it
/// calls.
#[test]
fn a_function_is_a_key_of_a_protocol() {
    same_as_cpython(
        "a_function_is_a_key_of_a_protocol",
        indoc! {"
            from typing import Callable, Protocol


            class Acao(Protocol):
                def __call__(self, n: int, /) -> int: ...


            class A:
                def __init__(self, n: int) -> None:
                    self.n = n

                def soma(self, n: int) -> int:
                    return self.n + n

                def __call__(self, n: int) -> int:
                    return n


            def dobro(n: int) -> int:
                return 2 * n


            def mais(n: int, k: int = 1) -> int:
                return n + k


            def faz(k: int) -> Callable[[int], int]:
                def g(n: int) -> int:
                    return n + k

                return g


            def verdade(n: int) -> bool:
                return n > 0


            def poe(d: dict[Acao, str], f: Acao, nome: str) -> None:
                d[f] = nome


            a, b = A(1), A(2)
            f, g = faz(1), faz(1)
            d: dict[Acao, str] = {dobro: 'dobro', mais: 'mais'}
            poe(d, f, 'f')
            poe(d, g, 'g')
            poe(d, a.soma, 'a')
            poe(d, b.soma, 'b')
            poe(d, a, 'objeto')
            poe(d, verdade, 'verdade')
            print(len(d), d[dobro], d[mais], d[f], d[g], d[a.soma], d[b.soma], d[a], d[verdade])
            poe(d, a.soma, 'outro')
            poe(d, verdade, 'outra')
            print(len(d), list(d.values()), faz(1) in d, A(1).soma in d, [k(3) for k in d])
            del d[dobro]
            print(dobro in d, mais in d)
            muitas: set[Acao] = {faz(i) for i in range(1000)}
            print(len(muitas), sum(k(0) for k in muitas))
        "},
    );
}

/// The parameters of `__call__` of a class may have the names of the ones of
/// the protocol in another order.
#[test]
fn a_call_of_a_protocol_binds_by_place() {
    same_as_cpython(
        "a_call_of_a_protocol_binds_by_place",
        indoc! {"
            from typing import Protocol
            class Fn(Protocol):
                def __call__(self, a: int, b: int, /) -> int: ...
            def ap(f: Fn) -> int:
                return f(10, 3)
            class S:
                def __call__(self, b: int, a: int) -> int:
                    return b - a
            print(ap(S()))
        "},
    );
}

/// The value of a function may have a type that the result of the protocol
/// holds.
#[test]
fn a_function_gives_a_narrower_type_than_the_protocol() {
    same_as_cpython(
        "a_function_gives_a_narrower_type_than_the_protocol",
        indoc! {"
            from typing import Protocol
            class Fn(Protocol):
                def __call__(self, a: int, /) -> object: ...
            def ap(f: Fn) -> object:
                return f(3)
            def l(x: int) -> list[int]:
                return [x]
            def o(x: int | None) -> str | None:
                return None if x is None else str(x)
            print(ap(l), ap(o))
        "},
    );
}

/// A method of a value of a protocol is a value, the bound method of the
/// class of the object, which the read finds. The parameters and the
/// result convert, as those of a call do.
#[test]
fn a_method_of_a_value_of_a_protocol_is_a_value() {
    same_as_cpython(
        "a_method_of_a_value_of_a_protocol_is_a_value",
        indoc! {"
            from typing import Callable, Protocol


            class P(Protocol):
                def f(self, x: int, s: str) -> object: ...
                def g(self) -> float: ...


            class A:
                def __init__(self, n: int) -> None:
                    self.n = n

                def f(self, x: int, s: str) -> str:
                    return s * (x + self.n)

                def g(self) -> float:
                    return self.n / 2


            class B(A):
                def f(self, x: int, s: str) -> str:
                    return 'B' + super().f(x, s)


            class D:
                def f(self, x: float, s: object) -> int:
                    return int(x) + 1

                def g(self) -> int:
                    return 3


            class Q[T](Protocol):
                def get(self, k: int) -> T: ...


            class R:
                def get(self, k: int) -> str:
                    return 'r' * k


            class S:
                def get(self, k: int) -> int:
                    return k + 1


            def aplica(h: Callable[[int, str], object], x: int) -> object:
                return h(x, 'ab')


            def usa[T](q: Q[T]) -> T:
                h = q.get
                return h(3)


            def conta(q: Q[int]) -> int:
                h = q.get
                return h(3) + h(4)


            ps: list[P] = [A(1), B(2), D()]
            fs = [p.f for p in ps]
            for p in ps:
                f = p.f
                print(f(2, 'x'), aplica(p.f, 1), p.g(), f == p.f, f is p.f, f == ps[0].f)
                g = p.g
                print(g() + 1, g() * 2, g())
            print([f(1, 'z') for f in fs])
            print(usa(R()) + '!', usa(S()) + 1, conta(S()))
            # the class of the value is looked up at the read
            p = ps[0]
            f = p.f
            p = ps[2]
            print(f(1, 'k'), p.f(1, 'k'))


            class HasNext(Protocol):
                def __next__(self) -> int: ...


            def tira(h: HasNext) -> int:
                n = h.__next__
                return n() + n()


            print(tira(iter([1, 2, 3])), tira(iter(range(5, 9))))
        "},
    );
}

#[test]
fn a_method_of_a_protocol_as_a_value_in_these_forms_is_unsupported() {
    for (method, class, what, at) in [
        (
            "def f(self, x: int = 0) -> int: ...",
            "def f(self, x: int = 0) -> int:\n        return x",
            "a method of this kind as a value",
            "p.f",
        ),
        (
            "def f(self, x: int) -> int: ...",
            "def f(self, x: int, y: int = 1) -> int:\n        return x + y",
            "a method of this kind as a value",
            "p.f",
        ),
        (
            "def f(self, x: int, /) -> int: ...",
            "@property\n    def f(self) -> Callable[[int], int]:\n        return abs",
            "a method of a Protocol that a class has as a decorated method",
            "p.f",
        ),
        (
            "def __len__(self) -> int: ...",
            "def __len__(self) -> int:\n        return 1",
            "a method of this kind as a value",
            "p.__len__",
        ),
    ] {
        let source = formatdoc! {"
            from typing import Callable, Protocol


            class P(Protocol):
                {method}


            class A:
                {class}


            def g(p: P) -> bool:
                h = {at}
                return h == h


            print(g(A()))
        "};
        assert_eq!(unsupported_at(&source), (what.to_owned(), at), "{class}");
    }
}

/// The value may be of a builtin type whose method the compiler does not
/// bind for the protocol, and the read stops the program there.
#[test]
fn a_method_of_a_builtin_value_of_a_protocol_as_a_value_stops_the_program() {
    let output = run(
        "a_method_of_a_builtin_value_of_a_protocol_as_a_value",
        indoc! {"
            from typing import Protocol


            class Upper(Protocol):
                def upper(self) -> str: ...


            class A:
                def upper(self) -> str:
                    return 'A'


            def f(x: Upper) -> str:
                g = x.upper
                return g()


            print(f(A()))
            print(f('abc'))
        "},
    );
    assert_eq!(output.stdout, b"A\n");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("line 14, in f")
            && stderr.ends_with(
                "spython: the wasmgc backend does not support the method upper on a value of the type str\n"
            ),
        "{stderr}"
    );
}
