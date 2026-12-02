//! The classes of `Protocol` of the program.

use indoc::indoc;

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
            "class P[T](Protocol):\n    def f(self) -> T: ...\n",
            "a generic Protocol",
            "class P[T](Protocol):\n    def f(self) -> T: ...",
        ),
        (
            "class Q(Protocol):\n    def g(self) -> int: ...\n\
             class P(Q, Protocol):\n    def f(self) -> int: ...\n",
            "a Protocol that extends another class",
            "class P(Q, Protocol):\n    def f(self) -> int: ...",
        ),
        (
            "class P(Protocol):\n    x: int\n",
            "this statement in a Protocol",
            "x: int",
        ),
        (
            "class P(Protocol):\n    @property\n    def x(self) -> int: ...\n",
            "this decorator in a Protocol",
            "@property",
        ),
        (
            "class P(Protocol):\n    @staticmethod\n    def x() -> int: ...\n",
            "this decorator in a Protocol",
            "@staticmethod",
        ),
        (
            "class P(Protocol):\n    def __len__(self) -> int: ...\n",
            "a special method in a Protocol",
            "__len__",
        ),
        (
            "class P(Protocol):\n    def __call__(self) -> int: ...\n",
            "a special method in a Protocol",
            "__call__",
        ),
        (
            "class P(Protocol):\n    def upper(self) -> str: ...\n",
            "a Protocol that a value of a builtin type satisfies",
            "class P(Protocol):\n    def upper(self) -> str: ...",
        ),
        (
            "def d() -> int:\n    return 1\n\
             class P(Protocol):\n    def f(self, x: int = d()) -> int: ...\n",
            "this default in a Protocol",
            "d()",
        ),
        (
            "from typing import runtime_checkable\n\
             @runtime_checkable\nclass P(Protocol):\n    def f(self) -> int: ...\n",
            "this decorator of a Protocol",
            "@runtime_checkable",
        ),
        (
            "class P(Protocol):\n    def f(self) -> int: ...\n\
             class B(P):\n    def f(self) -> int:\n        return 1\n",
            "a class with a Protocol as a base",
            "P",
        ),
        (
            "class P(Protocol):\n    def f(self) -> int: ...\n\
             def g() -> None:\n    print(P)\n",
            "a Protocol as a value",
            "P",
        ),
        (
            "class P(Protocol):\n    def f(self) -> int: ...\n\
             def g(x: P) -> int:\n    return P.f(x)\n",
            "a call of a method of a class",
            "P.f(x)",
        ),
        (
            "class P(Protocol):\n    def f(self) -> int: ...\n\
             def g(x: P) -> int:\n    return hash(x)\n",
            "hash of this type",
            "x",
        ),
        (
            "def g(x: P) -> None:\n    pass\n\
             class P(Protocol):\n    def f(self) -> int: ...\n",
            "a class in an annotation before its `class` statement",
            "P",
        ),
        (
            "def g() -> None:\n    class P(Protocol):\n        def f(self) -> int: ...\n",
            "a class in a function",
            "class P(Protocol):\n        def f(self) -> int: ...",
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

                def scaled(self, k: float) -> None:
                    print('scaled circle', k)

                def describe(self, prefix: str = 'C') -> str:
                    return prefix + 'circle'


            class Unit(Enum):
                ONE = 1

                def area(self) -> float:
                    return 1.0

                def scaled(self, k: float) -> int:
                    return 7

                def describe(self, p: str = 'u') -> str:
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

#[test]
fn a_call_of_a_method_of_a_protocol_of_these_forms_is_unsupported() {
    for (body, what, at) in [
        (
            "class A:\n    def f(self, x: int = 0) -> int:\n        return x\n\
             def g(p: P) -> int:\n    return p.f(x=1)\n",
            "a keyword argument of a method of a Protocol",
            "x=1",
        ),
        (
            "class H:\n    def __call__(self, x: int = 0) -> int:\n        return x\n\
             class A:\n    @property\n    def f(self) -> H:\n        return H()\n\
             def g(p: P) -> int:\n    return p.f(1)\n",
            "a call of a method of a Protocol that a class has as a decorated method",
            "p.f(1)",
        ),
        (
            "from enum import IntEnum\n\
             class A(IntEnum):\n    X = 1\n    def f(self, x: int = 0) -> int:\n        return x\n\
             def g(p: P) -> int:\n    return p.f(1)\n",
            "a call of a method of a Protocol that an IntEnum or a StrEnum satisfies",
            "p.f(1)",
        ),
        (
            "def g(p: P) -> int:\n    return p.f(1)\n",
            "a call of a method of a Protocol that no class satisfies",
            "p.f(1)",
        ),
    ] {
        let source = format!(
            "from typing import Protocol\n\
             class P(Protocol):\n    def f(self, x: int = 0) -> int: ...\n{body}"
        );
        assert_eq!(unsupported_at(&source), (what.to_owned(), at), "{body}");
    }
    for (source, what) in [
        (
            indoc! {"
                from typing import NamedTuple, Protocol


                class P(Protocol):
                    def _asdict(self) -> dict[str, object]: ...


                class A(NamedTuple):
                    x: int


                def g(p: P) -> None:
                    print(p._asdict())
            "},
            "a call of a method of a Protocol that a class has without a def",
        ),
        (
            indoc! {"
                from typing import Protocol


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
        ),
        (
            indoc! {"
                from dataclasses import dataclass
                from typing import Callable, Protocol


                class P(Protocol):
                    def f(self) -> int: ...


                @dataclass
                class A:
                    f: Callable[[], int]
            "},
            "a Protocol that a class object satisfies",
        ),
    ] {
        assert_eq!(unsupported_at(source).0, what, "{source}");
    }
}
