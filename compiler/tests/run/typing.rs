//! The names of `typing`.

use indoc::indoc;

use super::same_as_cpython;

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
