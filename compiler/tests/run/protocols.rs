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
    ] {
        let source = format!("from typing import Protocol\n{body}");
        assert_eq!(unsupported_at(&source), (what.to_owned(), at), "{body}");
    }
}
