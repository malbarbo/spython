//! The classes of `Protocol` of the program.

use indoc::{formatdoc, indoc};

use super::{same_as_cpython, unsupported_at};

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
                class P[T](Protocol):
                    def f(self) -> T: ...
            "},
            "a generic Protocol",
            indoc! {"
                class P[T](Protocol):
                    def f(self) -> T: ..."},
        ),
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
                    def __len__(self) -> int: ...
            "},
            "a special method in a Protocol",
            "__len__",
        ),
        (
            indoc! {"
                class P(Protocol):
                    def __call__(self) -> int: ...
            "},
            "a special method in a Protocol",
            "__call__",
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
                def g(x: P) -> None:
                    pass
                class P(Protocol):
                    def f(self) -> int: ...
            "},
            "a class in an annotation before its `class` statement",
            "P",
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
            "a call of a method of a Protocol that a class has as a decorated method",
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
            "a call of a method of a Protocol that an IntEnum or a StrEnum satisfies",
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
        from typing import Protocol


        class Notes(Protocol):
            def add_note(self, note: str, /) -> None: ...


        def note(n: Notes) -> None:
            n.add_note('a')


        note(ValueError())
    "};
    assert_eq!(
        unsupported_at(source),
        (
            "a call of this method of a Protocol on a value of a builtin type".to_owned(),
            "n.add_note('a')"
        )
    );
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
            "a call of a method of a Protocol that a class has without a def".to_owned(),
            "p._asdict()"
        )
    );
}
