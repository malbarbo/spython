//! The `int`s that do not fit in 31 bits: the literals, the arithmetic, the compares, the `hash`,
//! the truth, the tests of the type and the text.

use indoc::{formatdoc, indoc};

use super::{
    prelude_script_passes, run, same_as_cpython, stops_with_limit, succeeds_as_cpython, unsupported,
};

#[test]
fn the_module_big_of_the_prelude_follows_python() {
    prelude_script_passes("big", "big.py");
}

/// The powers of 2 at the edges of a digit, of 31 bits, of the bits of a
/// `float`, of the prime of `hash`, of 64 bits and of the range of a
/// `float`, each with its neighbors, in both signs.
fn edges() -> String {
    let mut literals = Vec::new();
    for bit in [15, 30, 31, 45, 53, 54, 60, 61, 62, 63, 64, 122, 1023, 1024] {
        let (zeros, top) = (bit / 4, 1 << (bit % 4));
        let below = match top {
            1 => String::new(),
            top => format!("{:x}", top - 1),
        };
        literals.push(format!("0x{below}{}", "f".repeat(zeros)));
        literals.push(format!("0x{top}{}", "0".repeat(zeros)));
        literals.push(format!("0x{top}{}1", "0".repeat(zeros - 1)));
    }
    let negative: Vec<_> = literals.iter().map(|text| format!("-{text}")).collect();
    literals.extend(negative);
    literals.join(", ")
}

#[test]
fn an_int_literal_of_any_size_prints_as_in_python() {
    let source = formatdoc! {"
        print(1073741823, 1073741824, -1073741824, -1073741825, 4294967296)
        print(0XFFFF_FFFF_FFFF, 0o7777777777777777, -0B1000000000000000000000000000000000)
        print(1{zeros}, -1{zeros}, {nines})
        print({edges})
        ",
        zeros = "0".repeat(400),
        nines = "9".repeat(4300),
        edges = edges(),
    };
    same_as_cpython("an_int_literal_of_any_size_prints_as_in_python", &source);
}

/// Each operator on each pair of [`edges`], and with a `bool`, a member and
/// a `float`.
#[test]
fn the_arithmetic_of_ints_of_any_size_follows_python() {
    let source = formatdoc! {"
        from enum import IntEnum

        class E(IntEnum):
            X = 1073741823

        def show(a: int, b: int) -> None:
            print(a + b, a - b, a * b)

        xs = [0, 1, -1, 3, True, E.X, {edges}]
        for a in xs:
            print(-a, +a, -1 - a == ~(a + 0), abs(a))
            for b in xs[:6]:
                show(a, b)
                show(b, a)
        for a in xs[::5]:
            for b in xs:
                show(a, b)
        ",
        edges = edges(),
    };
    same_as_cpython("the_arithmetic_of_ints_of_any_size_follows_python", &source);
}

/// `//`, `%`, `divmod` and `/` on each pair of [`edges`], and with a `bool`
/// and a member.
#[test]
fn the_division_of_ints_of_any_size_follows_python() {
    let source = formatdoc! {"
        from enum import IntEnum

        class E(IntEnum):
            X = 1073741823

        def show(a: int, b: int) -> None:
            try:
                print(a // b, a % b, divmod(a, b))
                print(a / b)
            except (OverflowError, ZeroDivisionError) as e:
                print(type(e).__name__, e)

        xs = [0, 1, -1, 7, -7, True, E.X, {edges}]
        for a in xs:
            for b in xs[:7]:
                show(a, b)
                show(b, a)
        for a in xs[::5]:
            for b in xs:
                show(a, b)
        n = 1
        for i in range(1, 100):
            n *= i
        m = n
        m //= 1000003
        print(m)
        m %= 1000000007
        print(m, n / (n + 1), 1 / n, 1 / (n * n), (n * n) / 1 - 1.0)
        ",
        edges = edges(),
    };
    same_as_cpython("the_division_of_ints_of_any_size_follows_python", &source);
}

#[test]
fn the_errors_of_the_division_of_ints_follow_python() {
    for (name, division) in [
        ("floor", "n // zero"),
        ("mod", "n % zero"),
        ("divmod", "divmod(n, zero)"),
        ("true", "n / zero"),
        ("small_floor", "7 // zero"),
        ("small_mod", "7 % zero"),
        ("small_true", "7 / zero"),
        ("too_large", "0x1{zeros} / 1"),
    ] {
        let division = division.replace("{zeros}", &"0".repeat(256));
        let source = formatdoc! {"
            n = 98765432109876543210
            zero = int('0')
            print(n)
            print({division})
        "};
        same_as_cpython(
            &format!("the_errors_of_the_division_of_ints_follow_python_{name}"),
            &source,
        );
    }
}

/// `&`, `|`, `^`, `<<` and `>>` on [`edges`], and with a `bool` and a member.
#[test]
fn the_bits_of_ints_of_any_size_follow_python() {
    let source = formatdoc! {"
        from enum import IntEnum

        class E(IntEnum):
            X = 1073741823

        def show(a: int, b: int) -> None:
            print(a & b, a | b, a ^ b)

        def shift(a: int, count: int) -> None:
            print(a << count, a >> count)

        xs = [0, 1, -1, 7, -7, True, E.X, -1073741824, {edges}]
        for a in xs:
            for b in xs[:8]:
                show(a, b)
                show(b, a)
            for count in [0, True, 14, 15, 16, 29, 30, 31, 32, 33, 60, 100, 1030]:
                shift(a, count)
        for a in xs[::5]:
            for b in xs:
                show(a, b)
        n = 1
        n <<= 100
        n |= 1
        n ^= -1
        print(n, ~n, n & 0xffff_ffff_ffff)
        n >>= 90
        n &= 0xffff_ffff_ffff
        print(n)
        ",
        edges = edges(),
    };
    same_as_cpython("the_bits_of_ints_of_any_size_follow_python", &source);
}

#[test]
fn the_shifts_by_a_large_count_follow_python() {
    same_as_cpython(
        "the_shifts_by_a_large_count_follow_python",
        indoc! {"
            def show(a: int, count: int) -> None:
                try:
                    print(a >> count)
                    print(a << count)
                except (MemoryError, OverflowError, ValueError) as e:
                    print(type(e).__name__, e)

            for count in [1 << 45, 1 << 63, 1 << 70, (2305843009213693944) * 30 + 1, -1, -(1 << 70)]:
                for a in [0, 1, -5, 1 << 100, -1 << 100]:
                    show(a, count)
        "},
    );
    for (i, source) in ["1 << n", "n << -1", "0 >> -n"].into_iter().enumerate() {
        let source = formatdoc! {"
            n = 1180591620717411303424
            print({source})
        "};
        same_as_cpython(&format!("the_shifts_by_a_large_count_raise_{i}"), &source);
    }
}

/// CPython has the memory for the result of the last shift, of 252 MB.
#[test]
fn a_shift_without_memory_for_the_result_raises_memory_error() {
    let output = run(
        "a_shift_without_memory_for_the_result_raises_memory_error",
        indoc! {"
            def shift(count: int) -> None:
                try:
                    print((1 << count) >> count)
                except MemoryError:
                    print('MemoryError')

            shift(1073741824)
            shift(2013265920)
        "},
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "1\nMemoryError\n");
}

#[test]
fn a_union_with_an_int_of_any_size_takes_the_operators() {
    same_as_cpython(
        "a_union_with_an_int_of_any_size_takes_the_operators",
        indoc! {"
            def twice(x: int | str) -> int | str:
                return x * 2

            def scale(x: int | float) -> int | float:
                return x * 65536 - 1

            for x in [3, True, 1073741823, 98765432109876543210, 'ab']:
                print(twice(x))
            for y in [1, True, 1073741823, 98765432109876543210, 0.5]:
                print(scale(y))

            def low(x: int | set[int], y: int | set[int]) -> None:
                if isinstance(x, int) and isinstance(y, int):
                    print(x & y, x | y, x ^ y)
                elif isinstance(x, set) and isinstance(y, set):
                    print(x & y, x | y, x ^ y)

            low(True, True)
            low(True, 98765432109876543210)
            low({1, 2}, {2})
            n = 1
            for i in range(1, 100):
                n *= i
            print(n, n - n, n * 0, {n: 1}[n + 0], len('ab') * 1073741823)
        "},
    );
}

/// The method of an object sees the value itself, which may be a `bool` or a
/// member of an `IntEnum`.
#[test]
fn an_operator_of_an_object_takes_an_int_as_it_is() {
    same_as_cpython(
        "an_operator_of_an_object_takes_an_int_as_it_is",
        indoc! {"
            from enum import IntEnum

            class E(IntEnum):
                X = 3

            class A:
                def __add__(self, other: int) -> str:
                    return f'add {type(other).__name__} {other!r}'

                def __radd__(self, other: int) -> str:
                    return f'radd {type(other).__name__} {other!r}'

                def __rsub__(self, other: float) -> str:
                    return f'rsub {type(other).__name__} {other!r}'

                def __iadd__(self, other: int) -> 'A':
                    print('iadd', type(other).__name__, repr(other))
                    return self

            def f(n: int, x: float) -> None:
                a = A()
                a += n
                print(a + n, n + a, n - a, x - a)
                print([1] * (n - n + 2), 'ab' * (n - n + 2))

            f(True, True)
            f(E.X, E.X)
            f(2, 2.5)
            f(4294967296, 4294967296)
        "},
    );
}

// The parser of CPython raises SyntaxError.
#[test]
fn a_decimal_literal_of_more_than_4300_digits_is_unsupported() {
    assert_eq!(
        unsupported(&format!("print({})\n", "9".repeat(4301))),
        "an int literal of more than 4300 digits"
    );
}

#[test]
fn the_text_of_an_int_of_more_than_4300_digits_raises_value_error() {
    let source = formatdoc! {"
        x = 0x{ones}
        print(x > 0)
        for make in [lambda: str(x), lambda: repr(x), lambda: f'{{x}}', lambda: str([x])]:
            try:
                print(make())
            except ValueError as e:
                print(e)
        print(x)
        ",
        ones = "f".repeat(3600),
    };
    same_as_cpython(
        "the_text_of_an_int_of_more_than_4300_digits_raises_value_error",
        &source,
    );
}

#[test]
fn the_compares_of_ints_of_any_size_follow_python() {
    let source = formatdoc! {"
        xs = [0, 1, -1, {edges}]
        for x in xs:
            for y in xs:
                print(x == y, x != y, x < y, x <= y, x > y, x >= y)
        print(sorted(xs), min(xs), max(xs))
        ",
        edges = edges(),
    };
    same_as_cpython("the_compares_of_ints_of_any_size_follow_python", &source);
}

#[test]
fn the_compares_of_a_large_int_and_a_float_are_exact() {
    let source = formatdoc! {"
        xs = [{edges}]
        ys = [0.0, 0.5, -0.5, 1073741824.0, 1073741824.5, -1073741824.5, 9007199254740992.0,
              9007199254740994.0, 2305843009213693952.0, 9.223372036854775807e18,
              -9.223372036854775808e18, 1.8446744073709552e19, 5.316911983139664e36,
              8.98846567431158e307, 1.7976931348623157e308, -1.7976931348623157e308,
              float('inf'), float('-inf'), float('nan'), 5e-324]
        for x in xs:
            for y in ys:
                print(x == y, x != y, x < y, x <= y, x > y, x >= y)
                print(y == x, y != x, y < x, y <= x, y > x, y >= x)
        ",
        edges = edges(),
    };
    same_as_cpython("the_compares_of_a_large_int_and_a_float_are_exact", &source);
}

#[test]
fn a_large_int_differs_from_a_value_of_another_type() {
    same_as_cpython(
        "a_large_int_differs_from_a_value_of_another_type",
        indoc! {"
            def same(x: object, y: object) -> bool:
                return x == y

            big = 1073741824
            for y in [True, 'a', None, (big,), [big], big, 1073741824.0]:
                print(same(big, y), same(y, big))
            print((1, big) == (1, 1073741824), (1, big) < (1, 1073741825), [big] == [big])
            print(True < big, big > False)
        "},
    );
}

// A `hash` that does not fit in an `int` still stops the program, so the
// numbers here are near a multiple of the prime of the `hash`.
#[test]
fn the_hash_of_a_large_int_follows_python() {
    same_as_cpython(
        "the_hash_of_a_large_int_follows_python",
        indoc! {"
            print(hash(2305843009213693951))
            print(hash(2305843009213693952), hash(2305843009213693953), hash(4611686018427387909))
            print(hash(-2305843009213693951), hash(-2305843009213693952))
            print(hash(-2305843009213693953), hash(-4611686018427387902))
            print(hash(0x3ffffffffffffffe0000000000000001), hash(0x3ffffffffffffffe0000000000000008))
        "},
    );
}

#[test]
fn a_large_int_is_a_key_equal_to_its_float() {
    let source = formatdoc! {"
        xs = [{edges}]
        d = {{x: i for i, x in enumerate(xs)}}
        print(len(d), len(set(xs)), all(d[x] == i for i, x in enumerate(xs)))
        floats = {{1073741824.0, 9007199254740992.0, -1.8446744073709552e19, 8.98846567431158e307}}
        print([x in floats for x in xs])
        print({{1073741824: 'a', 1073741824.0: 'b'}}, 7 in d)
        ",
        edges = edges(),
    };
    same_as_cpython("a_large_int_is_a_key_equal_to_its_float", &source);
}

#[test]
fn a_large_int_is_true() {
    same_as_cpython(
        "a_large_int_is_true",
        indoc! {"
            big = 1073741824
            if big:
                print('yes')
            print(not big, bool(big), bool(-1073741825), big and 2, big or 2, 0 or big)
            print(all([big, 1]), any([0, big]), 1 if big else 2)
        "},
    );
}

#[test]
fn a_large_int_has_the_type_int() {
    same_as_cpython(
        "a_large_int_has_the_type_int",
        indoc! {"
            def kind(x: object) -> str:
                if isinstance(x, bool):
                    return 'bool'
                if isinstance(x, int):
                    return f'int {x}'
                if isinstance(x, float):
                    return 'float'
                return 'other'

            def number(x: int | str) -> int:
                if isinstance(x, int):
                    return x
                return 0

            for x in [1, 1073741824, -1073741825, True, 2.5, 'a', None]:
                print(kind(x), type(x), type(x) == int)
            print(number(1073741824), number('a'), type(1073741824).__name__)
        "},
    );
}

#[test]
fn a_large_int_goes_through_the_places_of_a_value() {
    same_as_cpython(
        "a_large_int_goes_through_the_places_of_a_value",
        indoc! {"
            from dataclasses import dataclass

            @dataclass(frozen=True)
            class Point:
                x: int
                y: float

            def default(n: int = 1073741824, *rest: int, **named: int) -> None:
                print(n, rest, named)

            print(Point(1073741824, 1073741824), Point(1, 1073741824) == Point(1, 1073741824.0))
            print(len({Point(1099511627776, 1.0), Point(1099511627776, 1)}))
            default()
            default(1, 1073741824, z=-1073741825)
            x: float = 99999999999999999999999
            print(x, x == 1e23, isinstance(x, float))
            print([1, 1073741824].index(1073741824), (1073741824,).count(1073741824))
            print({1: 1073741824}.get(1), {1: 2}.get(1073741824))
            print(str(1073741824), repr(1073741824), f'{1073741824} {1073741824!r}')
        "},
    );
}

#[test]
fn str_translate_refuses_a_large_int() {
    same_as_cpython(
        "str_translate_refuses_a_large_int",
        indoc! {"
            print('abc'.translate({97: 1073741824}))
        "},
    );
}

#[test]
fn a_sum_with_a_large_int_stops_the_program() {
    for (i, call) in [
        "sum([1, 1073741824])",
        "sum([1], 1073741824)",
        "math.prod([1, 1073741824])",
        "math.prod([1], start=1073741824)",
        "math.sumprod([1, 1073741824], [1, 1])",
        "math.sumprod([1.5, 1073741824], [1, 1.5])",
    ]
    .into_iter()
    .enumerate()
    {
        let name = format!("a_sum_with_a_large_int_stops_the_program_{i}");
        let output = run(&name, &format!("import math\nprint({call})\n"));
        let limit = "this operation takes an int from -1073741824 to 1073741823 alone";
        stops_with_limit(&output, "", "", limit);
    }
}

#[test]
fn an_exit_with_a_large_int_stops_the_program() {
    let output = run(
        "an_exit_with_a_large_int_stops_the_program",
        indoc! {"
            raise SystemExit(1073741824)
        "},
    );
    let limit = "this operation takes an int from -1073741824 to 1073741823 alone";
    stops_with_limit(&output, "", "", limit);
}

#[test]
fn a_large_int_meets_a_member_and_none() {
    same_as_cpython(
        "a_large_int_meets_a_member_and_none",
        indoc! {"
            from enum import IntEnum

            class N(IntEnum):
                A = 1

            def same(x: object, y: object) -> bool:
                return x == y

            print(N.A == 1073741824, N.A < 1073741824, 1073741824 > N.A, same(1073741824, N.A))
            print(sorted([1073741824, N.A]))
            xs: list[int | None] = [None, 1073741824]
            print(xs, xs[1] is None, xs[1] == 1073741824, xs.count(1073741824))
        "},
    );
}

#[test]
fn the_powers_of_ints_of_any_size_follow_python() {
    succeeds_as_cpython(
        "the_powers_of_ints_of_any_size_follow_python",
        indoc! {"
            from enum import IntEnum

            class N(IntEnum):
                A = 3

            def show(b: int, e: int) -> None:
                try:
                    print(b ** e, pow(b, e))
                except (ArithmeticError, MemoryError) as error:
                    print(type(error).__name__, error)

            def either(x: int | float, y: int) -> None:
                print(x ** y)

            print(2 ** 29, 2 ** 30, (-2) ** 30, 2 ** 31, (-2) ** 31, 10 ** 100, (-3) ** 101)
            print((2 ** 100) ** 3, (2 ** 100) ** 0, (2 ** 100) ** True, (2 ** 40) ** -1)
            for b in [0, 1, -1, 2, -6, 32768, 1073741823, -1073741824, 2 ** 70 + 1, 2 ** 2000]:
                for e in [0, 1, 2, 7, -1, -2]:
                    show(b, e)
            for b in [0, 1, -1]:
                for e in [2 ** 70, 2 ** 70 + 1, -(2 ** 70), -(2 ** 2000)]:
                    show(b, e)
            show(True, 2 ** 70)
            show(N.A, 40)
            either(10, 30)
            either(2 ** 40, 2)
            either(10, -2)
            either(2.5, 2)
            n = 3
            n **= 50
            print(n)
            print({2 ** 30: 'a'}[1073741824], 2 ** 30 - 1, 2 ** 40 % 1000)
        "},
    );
}

/// CPython takes the memory of the result, or a time without end.
#[test]
fn a_power_without_memory_for_the_result_raises_memory_error() {
    let output = run(
        "a_power_without_memory_for_the_result_raises_memory_error",
        indoc! {"
            for b in [2, 3, -6]:
                try:
                    print(b ** 2 ** 40)
                except MemoryError:
                    print('no memory')
        "},
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "no memory\nno memory\nno memory\n"
    );
}

#[test]
fn pow_with_a_modulus_of_any_size_follows_python() {
    succeeds_as_cpython(
        "pow_with_a_modulus_of_any_size_follows_python",
        indoc! {"
            def show(b: int, e: int, m: int) -> None:
                try:
                    print(pow(b, e, m))
                except ValueError as error:
                    print(error)

            def either(x: int | bool, m: int) -> None:
                print(pow(x, x, m))

            p = 2 ** 61 - 1
            for m in [p, -p, 7, -7, 1, -1, 0, 2 ** 64, 1000000007]:
                for e in [0, 1, 5, -1, -3, p - 2, 2 ** 70, -(2 ** 70)]:
                    show(3, e, m)
                    show(-(10 ** 30), e, m)
                    show(0, e, m)
            show(True, True, 2 ** 40)
            either(True, 5)
            either(12, 10 ** 12)
        "},
    );
}
