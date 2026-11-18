//! The names of `typing`.

use indoc::indoc;

use super::{same_as_cpython, unsupported};

#[test]
fn the_old_names_of_typing_annotate_as_the_builtins_do() {
    same_as_cpython(
        "the_old_names_of_typing_annotate_as_the_builtins_do",
        indoc! {"
            from typing import Dict, List, Literal, Optional, Self, Set, Union


            class P:
                x: int

                def __init__(self, x: int) -> None:
                    self.x = x

                def same(self) -> Self:
                    return self


            def f(xs: List[int], d: Dict[str, int], s: Set[str], o: Optional[int]) -> int:
                if o is None:
                    return len(xs) + len(d) + len(s)
                return o


            def g(u: Union[int, str], m: Literal['a', 'b']) -> Union[int, str]:
                if isinstance(u, int):
                    return u + 1
                return m


            print(f([1], {'a': 1}, {'b'}, None), f([], {}, set(), 5))
            print(g(1, 'a'), g('x', 'b'))
            print(P(3).same().x)
        "},
    );
}

#[test]
fn a_final_variable_takes_the_type_of_its_value() {
    same_as_cpython(
        "a_final_variable_takes_the_type_of_its_value",
        indoc! {"
            from typing import Final

            N: Final = 3
            NAME: Final = 'ana'
            RATE: Final[float] = 2.0


            def f() -> float:
                limit: Final = 0.5
                return N * RATE + limit


            print(N, NAME, RATE, f())
        "},
    );
}

#[test]
fn a_call_of_a_function_that_never_returns_ends_the_body() {
    same_as_cpython(
        "a_call_of_a_function_that_never_returns_ends_the_body",
        indoc! {"
            from typing import NoReturn


            def fail(m: str) -> NoReturn:
                raise ValueError(m)


            def f(x: int) -> int:
                if x > 0:
                    return x
                fail('negative')


            print(f(1))
            print(f(-1))
        "},
    );
}

#[test]
fn a_call_of_a_function_of_never_ends_a_branch() {
    same_as_cpython(
        "a_call_of_a_function_of_never_ends_a_branch",
        indoc! {"
            from typing import Never


            def stop() -> Never:
                while True:
                    raise RuntimeError('stop')


            def g(x: int) -> str:
                if x > 0:
                    return 'a'
                else:
                    stop()


            print(g(1))
            print(g(-1))
        "},
    );
}

#[test]
fn type_checking_is_false_when_the_program_runs() {
    same_as_cpython(
        "type_checking_is_false_when_the_program_runs",
        indoc! {"
            from typing import TYPE_CHECKING

            if TYPE_CHECKING:
                print('checked')
            else:
                print('run')


            def f() -> bool:
                return not TYPE_CHECKING


            print(TYPE_CHECKING, f())
        "},
    );
}

#[test]
fn final_and_override_give_back_what_they_decorate() {
    same_as_cpython(
        "final_and_override_give_back_what_they_decorate",
        indoc! {"
            from dataclasses import dataclass
            from typing import final, override


            class A:
                def f(self) -> int:
                    return 1


            @final
            class B(A):
                @override
                @final
                def f(self) -> int:
                    return 2


            @final
            @dataclass
            class P:
                x: int


            @dataclass
            @final
            class Q:
                y: str


            print(B().f(), P(3), Q('a'))
        "},
    );
}

#[test]
fn a_decorator_of_typing_before_its_import_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            class A:
                @override  # ty: ignore[unresolved-reference]
                def __str__(self) -> str:
                    return 'a'


            from typing import override
        "}),
        "this def"
    );
}

#[test]
fn a_call_of_an_overloaded_function_runs_the_implementation() {
    same_as_cpython(
        "a_call_of_an_overloaded_function_runs_the_implementation",
        indoc! {"
            from typing import overload


            def note(x: int) -> int:
                print('default', x)
                return x


            @overload
            def f(x: int, scale: int = note(1)) -> int: ...
            @overload
            def f(x: str, scale: int = note(2)) -> str: ...
            def f(x: int | str, scale: int = note(3)) -> int | str:
                if isinstance(x, int):
                    return x * scale
                return x * scale


            class C:
                @overload
                def get(self, k: int) -> int: ...
                @overload
                def get(self, k: str) -> str: ...
                def get(self, k: int | str) -> int | str:
                    return k


            def outer() -> str:
                @overload
                def g(v: int) -> int: ...
                @overload
                def g(v: str) -> str: ...
                def g(v: int | str) -> int | str:
                    return v

                return str(g(2) + 1) + g('b').upper()


            n = f(2)
            s = f('ab', scale=2)
            print(n + 1, s.upper(), f(x=4, scale=2))
            c = C()
            print(c.get(1) + 1, c.get(k='k').upper())
            print(outer())
        "},
    );
}

#[test]
fn an_overload_apart_from_its_implementation_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            from typing import overload


            @overload
            def f(x: int) -> int: ...
            print('between')
            @overload
            def f(x: str) -> str: ...
            def f(x: int | str) -> int | str:
                return x
        "}),
        "an overload without a def of its name after it"
    );
}
