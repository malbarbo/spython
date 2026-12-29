//! The function `hash`.

use indoc::indoc;

use super::{same_as_cpython, unsupported};

#[test]
fn hash_of_a_value_runs_as_cpython_does() {
    same_as_cpython(
        "hash_of_a_value_runs_as_cpython_does",
        indoc! {"
            class Ponto:
                x: int

                def __init__(self, x: int) -> None:
                    self.x = x

                def __eq__(self, other: object) -> bool:
                    return isinstance(other, Ponto) and self.x == other.x

                def __hash__(self) -> int:
                    return self.x

            def h(x: int | float | None) -> int:
                return hash(x)

            print(hash(0), hash(7), hash(-1), hash(-2), hash(1073741823), hash(-1073741824))
            print(hash(True), hash(False), hash(2.0), hash(-1.0), hash(-0.0), h(-1), h(3.0))
            print(hash(Ponto(5)), hash(Ponto(-1)), hash(Ponto(-7)))
        "},
    );
}

#[test]
fn an_error_of_hash_in_hash_has_the_traceback_of_cpython() {
    same_as_cpython(
        "an_error_of_hash_in_hash_has_the_traceback_of_cpython",
        indoc! {"
            class Ponto:
                x: int

                def __init__(self, x: int) -> None:
                    self.x = x

                def __eq__(self, other: object) -> bool:
                    return isinstance(other, Ponto) and self.x == other.x

                def __hash__(self) -> int:
                    return 10 // self.x

            print(hash(Ponto(5)))
            print(hash(Ponto(0)))
        "},
    );
}

/// `hash` gives an `int` of 64 bits, and a `__hash__` may give one of any
/// size, whose `hash` CPython takes past 64 bits.
#[test]
fn hash_gives_the_64_bits_of_cpython() {
    same_as_cpython(
        "hash_gives_the_64_bits_of_cpython",
        indoc! {r"
            from dataclasses import dataclass
            from enum import Enum, IntEnum


            class N(IntEnum):
                A = 7


            class C(Enum):
                X = 1


            @dataclass(frozen=True)
            class Q:
                x: int
                y: float


            class H:
                def __init__(self, n: int) -> None:
                    self.n = n

                def __eq__(self, other: object) -> bool:
                    return isinstance(other, H) and self.n == other.n

                def __hash__(self) -> int:
                    return self.n


            class T:
                def __init__(self, a: int, b: str) -> None:
                    self.a = a
                    self.b = b

                def __eq__(self, other: object) -> bool:
                    return isinstance(other, T) and (self.a, self.b) == (other.a, other.b)

                def __hash__(self) -> int:
                    return hash((self.a, self.b))


            class B:
                def __hash__(self) -> int:
                    return True


            ints: list[int] = []
            for e in [0, 14, 15, 29, 30, 31, 44, 45, 59, 60, 61, 62, 63, 64, 75, 122, 200]:
                for d in [-2, -1, 0, 1, 2]:
                    ints.append(2**e + d)
                    ints.append(-(2**e) + d)
            for n in ints:
                print(n, hash(n), hash(H(n)), hash((n, H(n))), hash(T(n, 'a')))
            for x in [0.0, 0.5, -1.0, 1e300, -2.5e-300, 3.7, 2.0**61, float('inf')]:
                print(hash(x), hash((x,)), hash(Q(3, x)))
            for s in ['', 'a', 'abc', 'é', '\U0001f600', 'x' * 100]:
                print(hash(s), hash((s, s)), hash(s) % 1000, hash(s) & 0xFFFF)
            print(hash(None), hash(True), hash(N.A), hash(C.X), hash(B()), hash(()))
            print(hash(frozenset({1, -2, 3})), hash(range(3, 9)), hash(range(2**70, 2**71, 5)))
            u: list[int | str | float | None | tuple[int, str]] = [1, 'a', 2.5, None, (1, 'b'), 2**80]
            print([hash(v) for v in u])
            d = {H(2**63): 'a', H(-1): 'b', T(1, 'x'): 'c'}
            print(d[H(2**63)], d[H(-1)], d[T(1, 'x')], len({H(i % 7 + 2**65) for i in range(50)}))
            class P:
                pass


            o = P()
            print(id(o) == id(o), id(o) % 16, id(o) // 16 == hash(o), (id(o) >> 4) + 0 == hash(o))
            print(max(hash('a'), hash('b')), sorted([hash('a'), hash('b'), 0]))
        "},
    );
}

#[test]
fn hash_of_a_value_without_a_hash_is_unsupported() {
    let source = indoc! {"
        from dataclasses import dataclass

        @dataclass
        class Ponto:
            x: int

        print(hash(Ponto(1)))
    "};
    assert_eq!(unsupported(source), "hash of this type: Ponto");
}
