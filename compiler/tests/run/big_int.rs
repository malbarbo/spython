//! The `int`s that do not fit in 31 bits: the literals, the arithmetic, the compares, the `hash`,
//! the truth, the tests of the type and the text.

use indoc::{formatdoc, indoc};

use super::{prelude_script_passes, run, same_as_cpython, succeeds_as_cpython, unsupported};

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

/// The numbers around the limits of the three forms of an `int`, by each
/// instruction that the compiled operators use.
#[test]
fn the_operators_around_the_limits_of_31_and_64_bits() {
    same_as_cpython(
        "the_operators_around_the_limits_of_31_and_64_bits",
        indoc! {"
            def show(a: int, b: int) -> None:
                print(a, b, a + b, a - b, a * b, a & b, a | b, a ^ b, a < b, a == b)
                if b != 0:
                    print(a // b, a % b, divmod(a, b), a / b)

            def one(a: int) -> None:
                print(-a, ~a, abs(a), hash(a), float(a), a.bit_length(), hex(a), bin(a))
                for k in [0, 1, 31, 32, 33, 63, 64, 65]:
                    print(a << k, a >> k)

            edges = [0, 1, 3]
            for k in [30, 31, 32, 53, 61, 62, 63, 64, 96]:
                edges += [2**k - 1, 2**k, 2**k + 1]
            edges += [-n for n in edges]
            for a in edges:
                one(a)
                for b in edges:
                    show(a, b)
            for x in [2.0**62, 2.0**63, -2.0**63, -2.0**63 - 2048.0, 2.0**64, 1e300, 1.5]:
                print(int(x), round(x), x == int(x), x < 2**63, x > -2**63)
        "},
    );
}

/// The first 64 bits of a power of 2 less 1 round up to the next power.
#[test]
fn the_logarithm_around_a_power_of_2_past_the_floats() {
    same_as_cpython(
        "the_logarithm_around_a_power_of_2_past_the_floats",
        indoc! {"
            import math

            for k in [1023, 1024, 1025, 5000]:
                for d in [-1, 0, 1, 12345678901234567890]:
                    n = 2**k + d
                    print(math.log(n), math.log2(n), math.log10(n))
        "},
    );
}

/// CPython has the memory for the result of the last shift, of 512 MB.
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
            shift(4294967296)
            print((1 << 1073741824).bit_length())
        "},
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "1\n1\nMemoryError\n1073741825\n"
    );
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

#[test]
fn a_float_becomes_an_int_of_any_size() {
    succeeds_as_cpython(
        "a_float_becomes_an_int_of_any_size",
        indoc! {"
            import math

            def show(x: float) -> None:
                print(int(x), round(x), math.floor(x), math.ceil(x), math.trunc(x))
                print(x.as_integer_ratio())

            xs = [
                1073741823.5, 1073741824.0, -1073741824.5, -1073741825.0, 2147483648.5, 1e15 + 0.5,
                2.0 ** 53, 1e22, 1e23, -1e100, 1.7976931348623157e308, 5e-324, 0.1, -0.0, 2.5,
            ]
            for x in xs:
                show(x)
            show(2 ** 70)
            print(list(map(int, xs)), list(map(int, [1e30])))
            for x in [math.nan, math.inf, -math.inf]:
                for f in range(5):
                    try:
                        if f == 0:
                            print(int(x))
                        elif f == 1:
                            print(round(x))
                        elif f == 2:
                            print(math.floor(x))
                        elif f == 3:
                            print(math.ceil(x))
                        else:
                            print(math.trunc(x))
                    except (ValueError, OverflowError) as error:
                        print(type(error).__name__, error)
        "},
    );
}

/// An operator with a `float` rounds the `int` to the nearest `float` first.
#[test]
fn an_int_of_any_size_meets_a_float() {
    succeeds_as_cpython(
        "an_int_of_any_size_meets_a_float",
        &formatdoc! {"
            def show(n: int, x: float) -> None:
                print(float(n), n + x, x - n, n / x, n // x, n % x, x % n, divmod(n, x))
                print(n == x, n < x, x <= n, (n, 1) == (x, 1), (n, 1) < (x, 1))
                try:
                    print(n * x, x ** n)
                except OverflowError as error:
                    print(error)

            for n in [{}]:
                if -(2 ** 1023) < n < 2 ** 1023 and n != 0:
                    show(n, 2.5)
                    show(n, -1e300)
            print(list(map(float, [2 ** 70, 3])), sorted([2 ** 70, 1, 5], key=float))
            x = 1.5
            x += 2 ** 65
            print(x)
        ", edges()},
    );
}

/// The conversion comes after both operands run, as in CPython.
#[test]
fn an_int_past_the_range_of_a_float_raises_overflow_error() {
    succeeds_as_cpython(
        "an_int_past_the_range_of_a_float_raises_overflow_error",
        indoc! {"
            class Index:
                def __index__(self) -> int:
                    return -(10 ** 400)

            def seen(x: float) -> float:
                print('seen', x)
                return x

            def number(n: int | float, i: int) -> object:
                if i == 0:
                    return n * seen(1.5)
                if i == 1:
                    return seen(1.5) - n
                if i == 2:
                    return n / seen(0.0)
                if i == 3:
                    return n // 2.0
                if i == 4:
                    return 2.0 % n
                if i == 5:
                    return divmod(n, seen(2.0))
                return float(n)

            def of(n: int, i: int) -> object:
                if i == 0:
                    return n * seen(1.5)
                if i == 1:
                    return seen(1.5) - n
                if i == 2:
                    return n / seen(0.0)
                if i == 3:
                    return n // 2.0
                if i == 4:
                    return 2.0 % n
                if i == 5:
                    return divmod(n, seen(2.0))
                if i == 6:
                    return float(Index())
                if i == 7:
                    return 1.0 ** n
                return float(n)

            for n in [2 ** 1024 - 2 ** 970 - 1, 2 ** 1024 - 2 ** 970, -(10 ** 400)]:
                for i in range(9):
                    for f in [of, number]:
                        try:
                            print(f(n, i))
                        except (OverflowError, ZeroDivisionError) as error:
                            print(type(error).__name__, error)
        "},
    );
}

#[test]
fn the_error_of_a_conversion_has_the_place_of_the_operator() {
    for (i, source) in [
        "print(2 ** 2000 + 0.5)",
        "print(float(2 ** 2000))",
        "print(int(1e400))",
        "print(round(-1e400))",
        "print(int('9' * 5000))",
    ]
    .into_iter()
    .enumerate()
    {
        let name = format!("the_error_of_a_conversion_has_the_place_of_the_operator_{i}");
        same_as_cpython(&name, &format!("{source}\n"));
    }
}

#[test]
fn round_of_an_int_of_any_size_follows_python() {
    succeeds_as_cpython(
        "round_of_an_int_of_any_size_follows_python",
        &formatdoc! {"
            for n in [{}]:
                print([round(n, -k) for k in [0, 1, 2, 9, 10, 11, 19, 30, 308]])
                print(round(n), round(n, None), round(n, 3), round(n, 2 ** 70))
            for k in [1, 9, 10, 40]:
                for n in [5, 15, 25, -5, -15, -25]:
                    m = n * 10 ** (k - 1)
                    print(round(m, -k), round(m + 1, -k), round(m - 1, -k))
            print(round(1073741823, -8), round(-(10 ** 400), -400), round(10 ** 400, -401))
        ", edges()},
    );
}

/// CPython computes the power of 10 first, which has no end here.
#[test]
fn round_of_an_int_to_a_huge_power_of_10_is_0() {
    let output = run(
        "round_of_an_int_to_a_huge_power_of_10_is_0",
        "print(round(2 ** 80, -(2 ** 70)), round(7, -(2 ** 30)))\n",
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "0 0\n", "stdout");
    assert_eq!(output.status.code(), Some(0), "exit code");
}

#[test]
fn a_str_becomes_an_int_of_any_size() {
    succeeds_as_cpython(
        "a_str_becomes_an_int_of_any_size",
        &formatdoc! {"
            for n in [{}]:
                print(int(str(n)), int(' +' + str(abs(n)) + ' '), int(str(n), 16), int(str(n), 36))
            print(int('1073741823'), int('1073741824'), int('-1073741824'), int('-1073741825'))
            print(int('f' * 40, 16), int('-0b' + '10' * 50, 0), int('0o' + '7' * 30, 8))
            print(int('z' * 25, 36), int('1_0' * 20), int('v' * 31, 32), int('3' * 33, 4))
            print(int('0' * 50 + '12'), int('0' * 50 + '12', 8), int('1' * 5000, 2) == 2 ** 5000 - 1)
            print(int('9' * 4300) == 10 ** 4300 - 1, list(map(int, ['1' * 30, '-7'])))
        ", edges()},
    );
}

/// The methods give the `int` of a `bool` and of a member of an `IntEnum`.
#[test]
fn the_methods_of_an_int_of_any_size_follow_python() {
    succeeds_as_cpython(
        "the_methods_of_an_int_of_any_size_follow_python",
        &formatdoc! {"
            import math
            from enum import IntEnum

            class N(IntEnum):
                A = 3

            class Large:
                def __int__(self) -> int:
                    return 10 ** 30

                def __float__(self) -> float:
                    return 2.5

            class Index:
                def __index__(self) -> int:
                    return 2 ** 70

            def show(n: int) -> None:
                print(n.bit_length(), n.bit_count(), n.conjugate(), n.as_integer_ratio())
                print(n.real, n.imag, n.numerator, n.denominator, n.is_integer())
                print(int(n), round(n), math.floor(n), math.ceil(n), math.trunc(n))

            def either(v: int | float) -> None:
                print(int(v), round(v), math.floor(v), math.ceil(v), math.trunc(v), float(v))
                print(v.conjugate(), v.real, v.as_integer_ratio(), v.is_integer())
                print(round(v, -2), round(v, 1))

            for n in [{}]:
                show(n)
            for n in [True, N.A, 2 ** 70]:
                show(n)
                either(n)
            either(1e30)
            print(int(Large()), float(Large()), int(Index()), float(Index()))
            ns: list[int] = [2 ** 70, True, N.A, -5]
            print(list(map(int, ns)), list(map(abs, ns)), list(map(float, ns)))
            print(list(map(int.bit_length, ns)), list(map(int.conjugate, ns)))
        ", edges()},
    );
}

#[test]
fn a_for_over_a_range_takes_bounds_of_any_size() {
    same_as_cpython(
        "a_for_over_a_range_takes_bounds_of_any_size",
        indoc! {"
            from enum import IntEnum
            from typing import Iterator

            class E(IntEnum):
                A = 3

            class N:
                def __index__(self) -> int:
                    return 2**70

            B = 2**70

            def loop(start: int, stop: int, step: int) -> None:
                n = 0
                for i in range(start, stop, step):
                    n += 1
                    if n == 2:
                        continue
                    print(i, end=' ')
                    if n == 4:
                        break
                else:
                    print('end', end=' ')
                print(n)

            def items(n: int) -> Iterator[int]:
                for i in range(n, n + 3):
                    yield i
                    if i % 2 == 0:
                        continue
                    yield -i
                else:
                    yield 0

            loop(0, 3, 1)
            loop(B, B + 3, 1)
            loop(B, B - 6, -2)
            loop(2**30 - 2, 2**30 + 1, 1)
            loop(-(2**30), -(2**30) - 3, -1)
            loop(0, 2**80, 2**78)
            loop(5, 1, B)
            loop(5, 1, -B)
            loop(B, 0, 1)
            loop(0, B, 1)
            loop(2**30 - 3, 2**30 - 1, 2**30 - 1)
            for start in (B, 1, B):
                for i in range(start, start + 2):
                    print(i)
                    i += B
            for i in range(True, E.A):
                print(i)
            for i in range(N(), B + 1):
                print(i)
            print(list(items(4)), list(items(B)), list(items(2**30 - 2)))
            print([i * 2 for i in range(B, B + 2)], list(-i for i in range(B, B + 3)))
            print([[j for j in range(i, i + 2)] for i in range(B, B + 2)])
            fs = [lambda: i for i in range(B, B + 2)]
            print([f() for f in fs])
            for step in (0, B - B):
                try:
                    for i in range(B, B, step):
                        print(i)
                except ValueError as e:
                    print(e)
            "},
    );
}

/// Each operation of a `range` with small and large bounds, by its own type
/// and by the type `Sequence`.
#[test]
fn a_range_of_any_size_follows_python() {
    same_as_cpython(
        "a_range_of_any_size_follows_python",
        indoc! {"
            from enum import IntEnum
            from typing import Sequence

            class E(IntEnum):
                A = 3

            class N:
                def __init__(self, n: int) -> None:
                    self.n = n

                def __index__(self) -> int:
                    return self.n

            B = 2**70

            def own(r: range, i: int) -> None:
                print(r, r.start, r.stop, r.step, bool(r), i in r, r.count(i))
                print(r[i:], r[:i], r[::-1], r[::i], r[i:0:-2], r[:N(i)], r[::N(i)])
                try:
                    print(len(r))
                except OverflowError as e:
                    print(e)
                try:
                    print(r[i])
                except IndexError as e:
                    print(e)
                try:
                    print(r.index(i))
                except ValueError as e:
                    print(e)

            def sequence(xs: Sequence[int], i: int) -> None:
                print(xs[i:], xs[:i], xs[::i], i in xs, xs.count(i), 1.0 in xs[:3])
                try:
                    print(len(xs))
                except OverflowError as e:
                    print(e)
                try:
                    print(xs[i])
                except IndexError as e:
                    print(e)
                try:
                    print(xs.index(i))
                except ValueError as e:
                    print(e)

            ranges = [
                range(B),
                range(B, B + 3),
                range(-B, B, B),
                range(B, -B, -B),
                range(B, 0),
                range(0, 10, B),
                range(1, B, 2),
                range(2**30 - 2, 2**30 + 2),
                range(-(2**30) + 1, -(2**30) - 3, -1),
                range(-(2**30), 2**30 - 1),
                range(2**63 - 1),
                range(2**63),
                range(7),
            ]
            for r in ranges:
                for i in (1, -1, 3, 2**30, -(2**30), 2**62 + 1, B, -B):
                    own(r, i)
                    sequence(r, i)
                print([r == other for other in ranges])
            print(range(True), range(E.A), range(B)[E.A], range(B)[True], range(N(B))[N(-1)])
            print(True in range(B), E.A in range(B), range(B).index(E.A), range(B).index(True))
            for x in (True, E.A):
                try:
                    print(range(B, B + 1).index(x))
                except ValueError as e:
                    print(e)
            print(len({range(B), range(0, B), range(B, B + 1), range(B, B + 2, 7), range(0, 1)}))
            print(range(B, 5) == range(0), range(0, B - 1, 2) == range(0, B, 2))
            a, b = range(B, B + 2)
            c, *d = range(B, B + 4)
            print(a, b, c, d, list(zip(range(B), 'ab')), max(range(B, B + 4)))
            print(sorted(range(B, B - 3, -1)), [*range(B, B + 2)], set(range(B, B + 1)))
            try:
                print(range(B, B + 1, B - B))
            except ValueError as e:
                print(e)
            try:
                print(range(B)[:: B - B])
            except ValueError as e:
                print(e)
            "},
    );
}

#[test]
fn a_list_of_a_range_too_long_raises_overflow_error() {
    same_as_cpython(
        "a_list_of_a_range_too_long_raises_overflow_error",
        indoc! {"
            from typing import Callable

            r = range(2**63)
            xs: list[int] = []
            makers: list[Callable[[], object]] = [
                lambda: list(r),
                lambda: tuple(r),
                lambda: sorted(r),
                lambda: [*r],
                lambda: list(iter(r)),
                lambda: list(reversed(r)),
                lambda: xs.extend(r),
            ]
            for make in makers:
                try:
                    make()
                except OverflowError as e:
                    print(e)
            "},
    );
}

/// CPython has an iterator that counts in a C `long`, and another one for
/// the other ranges, and shows which one it is.
#[test]
fn the_iterator_of_a_range_has_the_name_of_cpython() {
    same_as_cpython(
        "the_iterator_of_a_range_has_the_name_of_cpython",
        indoc! {"
            L = 2**63

            def name(it: object) -> str:
                return repr(it).split()[0]

            for start in (0, 5, -7, L - 1, L - 4, -L, -L + 1, -L + 4):
                for stop in (0, 3, L - 1, L, L - 3, -L, -L - 1, -L + 2):
                    for step in (1, -1, 2, -5, L - 1, L, -L, -L - 1, 3 * 2**40):
                        r = range(start, stop, step)
                        print(r, name(iter(r)), name(reversed(r)))
                        it, back = iter(r), reversed(r)
                        print([next(it, None) for _ in 'abc'], [next(back, None) for _ in 'abc'])
            "},
    );
}

/// The least and the greatest `int` of 31 bits, which an argument of any
/// size becomes.
#[test]
fn an_argument_of_a_method_may_be_a_limit_of_31_bits() {
    same_as_cpython(
        "an_argument_of_a_method_may_be_a_limit_of_31_bits",
        indoc! {"
            for n in (-(2**30), 2**30 - 1):
                if n < 0:
                    print(['ab'.ljust(n), 'ab'.rjust(n), 'ab'.center(n, '*'), 'ab'.zfill(n)])
                for i in (0, 2, -1, -3):
                    xs = [1, 2, 3, 4, 5]
                    del xs[i::n]
                    ys = [1, 2, 3, 4, 5]
                    ys[i::n] = [9]
                    print(xs, ys, [1, 2, 3, 4, 5][i::n], 'abcde'[i::n])
            "},
    );
}

/// The integers around the limits of 31 bits, of the C `int` and of
/// `Py_ssize_t`, for the tests of an argument of any size.
const LIMITS: &str = indoc! {"
    LIMITS: list[int] = [
        2**30 - 1, 2**30, -(2**30), -(2**30) - 1,
        2**31 - 1, 2**31, -(2**31), -(2**31) - 1,
        2**63 - 1, 2**63, -(2**63), -(2**63) - 1, 2**70, -(2**70), 3 * 2**62, 2**64 + 1,
    ]


    class N:
        def __init__(self, n: int) -> None:
            self.n = n

        def __index__(self) -> int:
            return self.n

        def tag(self) -> None:
            pass


    def show(name: str, f: Callable[[], object]) -> None:
        try:
            print(name, repr(f()))
        except (ArithmeticError, LookupError, MemoryError, TypeError, ValueError) as e:
            print(name, type(e).__name__, e)


"};

/// Runs `program` after [`LIMITS`], whose names it takes, as
/// [`same_as_cpython`].
fn same_at_the_limits(name: &str, imports: &str, program: &str) {
    same_as_cpython(name, &format!("{imports}\n\n{LIMITS}{program}"));
}

#[test]
fn a_subscript_takes_an_index_of_any_size() {
    same_at_the_limits(
        "a_subscript_takes_an_index_of_any_size",
        "from typing import Callable, Protocol, Sequence",
        indoc! {"
            class Index(Protocol):
                def __index__(self) -> int: ...

                def tag(self) -> None: ...

            def of_protocol(xs: list[int], s: str, i: Index, first: bool) -> object:
                return xs[i] if first else s[i]

            def of_sequence(xs: Sequence[object], i: int) -> object:
                return xs[i]

            def assign(xs: list[int], n: int) -> None:
                xs[n] = 9

            def assign_by(xs: list[int], n: int) -> None:
                xs[N(n)] = 9

            def augment(xs: list[int], n: int) -> None:
                xs[n] += 9

            def augment_by(xs: list[int], n: int) -> None:
                xs[N(n)] += 9

            def delete(xs: list[int], n: int) -> None:
                del xs[n]

            def delete_by(xs: list[int], n: int) -> None:
                del xs[N(n)]

            def value() -> int:
                print('value')
                return 1

            def assign_value(xs: list[int], n: int) -> None:
                xs[n] = value()

            xs = [1, 2, 3]
            t = tuple(xs)
            for n in LIMITS + [1, -1]:
                print(n)
                show('str', lambda: 'abc'[n])
                show('list', lambda: xs[n])
                show('tuple', lambda: t[n])
                show('pair', lambda: (1, 2)[n])
                show('str by', lambda: 'abc'[N(n)])
                show('list by', lambda: xs[N(n)])
                show('tuple by', lambda: t[N(n)])
                show('pair by', lambda: (1, 2)[N(n)])
                show('protocol', lambda: of_protocol(xs, 'abc', N(n), True))
                show('protocol', lambda: of_protocol(xs, 'abc', N(n), False))
                show('sequence', lambda: of_sequence(xs, n))
                show('sequence', lambda: of_sequence('abc', n))
                show('sequence', lambda: of_sequence(t, n))
                show('sequence', lambda: of_sequence((1, 2), n))
                show('assign', lambda: assign(xs, n))
                show('assign by', lambda: assign_by(xs, n))
                show('assign value', lambda: assign_value(xs, n))
                show('augment', lambda: augment(xs, n))
                show('augment by', lambda: augment_by(xs, n))
                show('delete', lambda: delete(xs + xs, n))
                show('delete by', lambda: delete_by(xs + xs, n))
            print(xs, 'abc'[True], xs[False], t[True])
            print(xs[2**70])
            "},
    );
}

#[test]
fn a_bound_takes_an_int_of_any_size() {
    same_at_the_limits(
        "a_bound_takes_an_int_of_any_size",
        "from typing import Callable, Sequence",
        indoc! {"
            def replaced(n: int, m: int, k: int) -> list[int]:
                xs = [1, 2, 3, 4]
                xs[n:m] = [8, 9]
                xs[2::k] = xs[2::k]
                return xs

            def deleted(n: int, k: int) -> list[int]:
                xs = [1, 2, 3, 4, 5, 6, 7]
                del xs[n:]
                xs += [8, 9, 10]
                del xs[1::k]
                del xs[N(n)::2]
                return xs

            def augmented(n: int, k: int) -> list[int]:
                xs = [1, 2, 3]
                xs[n:] += [4]
                xs[:n:k] += []
                return xs

            def index_in(xs: Sequence[object], x: object, n: int, m: int) -> int:
                return xs.index(x, n, m)

            def slice_of(xs: Sequence[object], n: int, k: int) -> object:
                return xs[n:], xs[:n], xs[::k], xs[n:n:k]

            s = 'abcabc'
            xs = [1, 2, 3, 1, 2]
            t = tuple(xs)
            for n in LIMITS + [1, -1]:
                print(n)
                print(s[n:], s[:n], s[n:n], s[::n], s[2::n], s[n::2], s[:n:-2])
                print(xs[n:], xs[:n], xs[n:n], xs[::n], xs[2::n], xs[n::2], xs[:n:-2])
                print(t[n:], t[:n], t[n:n], t[::n], t[2::n], t[n::2], t[:n:-2])
                print(s[N(n):N(n)], s[:N(n)], s[N(n)::N(n)], xs[:N(n)], t[::N(n)], xs[N(n):])
                print(replaced(n, n, 1), replaced(0, n, 1), deleted(n, n), augmented(n, 1))
                print(slice_of(s, n, n), slice_of(xs, n, n), slice_of(t, n, n), slice_of(range(9), n, n))
                print(s.find('b', n), s.find('b', 0, n), s.rfind('b', n), s.rfind('b', 0, n))
                print(s.count('b', n), s.count('b', 0, n), s.find('b', N(n)), s.find('b', None, N(n)))
                print(s.startswith('a', n), s.startswith('a', 0, n), s.startswith(('x', 'a'), N(n)))
                print(s.endswith('c', n), s.endswith('c', 0, n), s.endswith(('x', 'c'), N(n)))
                show('index', lambda: s.index('b', n))
                show('index', lambda: s.index('b', 0, n))
                show('rindex', lambda: s.rindex('b', n))
                show('rindex', lambda: s.rindex('b', 0, n))
                show('list', lambda: xs.index(2, n))
                show('list', lambda: xs.index(2, 0, n))
                show('list by', lambda: xs.index(2, N(n), N(n)))
                show('tuple', lambda: t.index(2, n))
                show('tuple', lambda: t.index(2, 0, n))
                show('pair', lambda: (1, 2).index(2, 0, n))
                show('sequence', lambda: index_in(s, 'b', 0, n))
                show('sequence', lambda: index_in(xs, 2, n, n))
                show('sequence', lambda: index_in(t, 2, 0, n))
            print((1, 2, 3)[: 2**40], (1, 2, 3)[-(2**70) :: 2**30])
            "},
    );
}

/// The greatest counts raise before the memory runs out, in CPython too.
#[test]
fn a_repetition_takes_a_count_of_any_size() {
    same_at_the_limits(
        "a_repetition_takes_a_count_of_any_size",
        "from enum import IntEnum\nfrom typing import Callable",
        indoc! {"
            class E(IntEnum):
                A = 2

            def value(s: str) -> str:
                print('value')
                return s

            def by_value(n: int) -> str:
                return n * value('')

            def in_place(s: str, xs: list[int], n: int) -> object:
                s *= n
                xs *= n
                return s, xs

            def in_place_by(s: str, xs: list[int], n: int) -> object:
                s *= N(n)
                xs *= N(n)
                return s, xs

            e: list[int] = []
            t = tuple(e)
            for n in LIMITS + [0, 1, 2, -1]:
                print(n)
                show('str', lambda: '' * n)
                show('str', lambda: n * '')
                show('str by', lambda: '' * N(n))
                show('str by', lambda: N(n) * '')
                show('list', lambda: e * n)
                show('list', lambda: n * e)
                show('list by', lambda: e * N(n))
                show('list by', lambda: N(n) * e)
                show('tuple', lambda: t * n)
                show('tuple', lambda: n * t)
                show('tuple by', lambda: t * N(n))
                show('tuple by', lambda: N(n) * t)
                show('empty', lambda: () * n)
                show('empty by', lambda: N(n) * ())
                show('value', lambda: by_value(n))
                show('in place', lambda: in_place('', [], n))
                show('in place by', lambda: in_place_by('', [], n))
                if n < 3 or n > 2**60:
                    show('long str', lambda: 'a' * n)
                    show('long str', lambda: n * 'ab')
                    show('long str', lambda: 'ab' * N(n))
                    show('long list', lambda: [1] * n)
                    show('long tuple', lambda: (1, 2) * n)
                    show('long tuple by', lambda: N(n) * tuple([1, 2]))
            for n in (2**61, 2**62 - 1, 2**62, 2**63 // 3, 2**63 // 3 + 1):
                show('ab', lambda: 'ab' * n)
                show('abc', lambda: 'abc' * n)
            print('ab' * E.A, E.A * [1], (1, 2) * E.A, True * 'a', [1] * False)
            print('a' * 2**70)
            "},
    );
}

#[test]
fn a_size_takes_an_int_of_any_size() {
    same_at_the_limits(
        "a_size_takes_an_int_of_any_size",
        "import re\nfrom typing import Callable",
        indoc! {"
            def insert(n: int, by: bool) -> list[int]:
                xs = [1, 2]
                if by:
                    xs.insert(N(n), 9)
                else:
                    xs.insert(n, 9)
                return xs

            e: list[int] = []
            s = 'a b c'
            a = re.compile('a')
            for n in LIMITS + [0, 1, -1]:
                print(n)
                show('pop', lambda: [1, 2].pop(n))
                show('pop', lambda: e.pop(n))
                show('pop by', lambda: [1, 2].pop(N(n)))
                show('insert', lambda: insert(n, False))
                show('insert by', lambda: insert(n, True))
                show('split', lambda: s.split(None, n))
                show('split', lambda: s.split(' ', n))
                show('split', lambda: s.split('', n))
                show('split', lambda: s.split(maxsplit=n))
                show('split by', lambda: s.split(' ', N(n)))
                show('rsplit', lambda: s.rsplit(None, n))
                show('rsplit', lambda: s.rsplit(' ', n))
                show('rsplit by', lambda: s.rsplit(None, N(n)))
                show('replace', lambda: s.replace(' ', '-', n))
                show('replace by', lambda: s.replace('', '-', N(n)))
                show('findall', lambda: a.findall('aaa', n))
                show('findall', lambda: a.findall('aaa', 0, n))
                show('search', lambda: a.search('baa', n))
                show('match', lambda: a.match('aaa', n))
                show('fullmatch', lambda: a.fullmatch('a', 0, n))
                show('finditer', lambda: [m.start() for m in a.finditer('aaa', n)])
                show('split', lambda: re.split('a', 'xaxax', maxsplit=n))
                show('split', lambda: a.split('xaxax', n))
                show('sub', lambda: re.sub('a', 'b', 'aaa', count=n))
                show('sub', lambda: a.sub('b', 'aaa', n))
                show('subn', lambda: a.subn('b', 'aaa', n))
                if n < 9 or n > 2**60:
                    show('ljust', lambda: s.ljust(n))
                    show('ljust', lambda: s.ljust(n, 'ab'))
                    show('ljust by', lambda: s.ljust(N(n), '*'))
                    show('rjust', lambda: s.rjust(n))
                    show('center', lambda: s.center(n))
                    show('zfill', lambda: s.zfill(n))
                if n < -(2**60) or n > 2**60:
                    show('percent', lambda: '%*d' % (n, 5))
                    show('percent', lambda: '%-*s' % (n, s))
            print(re.split('a', 'xax', maxsplit=2**70))
            "},
    );
}

/// A precision that needs a `str` of more than 2^30 code points is left
/// out, since CPython may have the memory for it.
#[test]
fn an_int_of_c_takes_an_int_of_any_size() {
    same_at_the_limits(
        "an_int_of_c_takes_an_int_of_any_size",
        "from typing import Callable",
        indoc! {"
            for n in LIMITS + [0, 1, -1]:
                print(n)
                show('expandtabs', lambda: 'ab'.expandtabs(n))
                show('expandtabs by', lambda: 'ab'.expandtabs(N(n)))
                show('expandtabs', lambda: 'ab'.expandtabs(tabsize=n))
                show('text', lambda: '%.*s|%.*r' % (n, 'abc', n, 'abc'))
                show('general', lambda: '%.*g' % (n, 1.5))
                if n < 9:
                    show('tab', lambda: 'a\\tb'.expandtabs(n))
                if n < 9 or n > 2**31 - 3:
                    show('int', lambda: '%.*d' % (n, 5))
                if n < 9 or n > 2**31 - 1:
                    show('float', lambda: '%.*f' % (n, 1.5))
            show('int', lambda: '%.*d' % (2**31 - 3, 5))
            "},
    );
}

#[test]
fn a_number_with_a_range_of_its_own_takes_an_int_of_any_size() {
    same_at_the_limits(
        "a_number_with_a_range_of_its_own_takes_an_int_of_any_size",
        "import math\nimport re\nfrom typing import Callable",
        indoc! {"
            def match() -> re.Match[str]:
                m = re.match('(?P<x>a)(b)?', 'a')
                assert m is not None
                return m

            def number(x: int | float) -> int | float:
                return x

            m = match()
            for n in LIMITS + [0, 1, -1, 97]:
                print(n)
                show('chr', lambda: chr(n))
                show('chr by', lambda: chr(N(n)))
                show('chr of map', lambda: list(map(chr, [n])))
                show('%c', lambda: '%c' % n)
                show('int', lambda: int('11', n))
                show('int by', lambda: int('11', N(n)))
                show('int', lambda: int('11', base=n))
                show('group', lambda: m.group(n))
                show('item', lambda: m[n])
                show('start', lambda: m.start(n))
                show('end', lambda: m.end(n))
                show('span', lambda: m.span(n))
                show('expand', lambda: m.expand('<\\\\1>'))
                show('translate', lambda: 'abc'.translate({97: n}))
                show('round', lambda: round(1.25, n))
                show('round by', lambda: round(-1.25, N(n)))
                show('round of a union', lambda: round(number(2.5), n))
                show('ldexp', lambda: math.ldexp(1.5, n))
                show('ldexp', lambda: math.ldexp(-0.0, n))
            "},
    );
}

#[test]
fn a_length_of_an_object_has_any_size() {
    same_at_the_limits(
        "a_length_of_an_object_has_any_size",
        "from typing import Callable, Iterator, Protocol",
        indoc! {"
            class L:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __len__(self) -> int:
                    return self.n

                def __iter__(self) -> Iterator[int]:
                    return iter([1])

                def tag(self) -> int:
                    return 1

            class HasLen(Protocol):
                def __len__(self) -> int: ...

                def tag(self) -> int: ...

            def protocol(x: HasLen) -> int:
                return len(x)

            def extended(x: L) -> list[int]:
                xs: list[int] = []
                xs.extend(x)
                return xs

            for n in LIMITS + [0, 1, -1, True]:
                print(n)
                show('len', lambda: len(L(n)))
                show('len of a protocol', lambda: protocol(L(n)))
                show('len of map', lambda: list(map(len, [L(n)])))
                show('bool', lambda: bool(L(n)))
                show('not', lambda: not L(n))
                show('if', lambda: 1 if L(n) else 2)
                show('while', lambda: [x for x in [1] if L(n)])
                # CPython takes the memory for each item of the hint.
                if n < 2**20 or n > 2**62:
                    show('list', lambda: list(L(n)))
                    show('tuple', lambda: tuple(L(n)))
                    show('sorted', lambda: sorted(L(n)))
                    show('extend', lambda: extended(L(n)))
            "},
    );
}

/// A bound of the type `int | None` is `None` or the `int` as the program
/// runs.
#[test]
fn a_bound_of_a_slice_may_be_none() {
    same_as_cpython(
        "a_bound_of_a_slice_may_be_none",
        indoc! {"
            from enum import IntEnum

            class E(IntEnum):
                A = 1

            def f(o: int | None, p: int | None, b: bool | None) -> None:
                xs = [1, 2, 3, 4]
                s = 'abcd'
                t: tuple[int, ...] = (1, 2, 3, 4)
                r = range(10)
                print(xs[o:], xs[:o], xs[o:p], xs[p:o], xs[b:], xs[::o or 1], xs[o:p:2])
                print(s[o:], s[:o], s[o:p], s[p:o], s[b:], s[::p], s[o:p:-1], s[1:p])
                print(t[o:], t[:o], t[o:p], t[::p], r[o:], r[:p], r[o:p:2], r[::p])
                ys = xs[:]
                ys[o:p] = [9]
                print(ys)
                ys[p:] += [8]
                print(ys)
                del ys[:o]
                print(ys)

            for o in (None, 0, 2, -1, 2**40, -(2**70), E.A):
                for p in (None, 1, -2, 2**70):
                    f(o, p, None if o is None else o > 1)
            def zero(z: int | None) -> None:
                try:
                    print('abc'[::z])
                except ValueError as e:
                    print(e)

            zero(0)
            zero(None)

            def g(q: str | None, o: int | None) -> None:
                print(q[o:] if q else q)
                m = 'x-y'
                print(m[m.find('-') :], m[(None if o is None else o + 1) :])
            g('abc', 2)
            g('abc', None)
        "},
    );
}

/// Numbers on each side of a digit of `BigInt` and of a digit of each base,
/// and one past the range of a `float`, for the tests of the text of a
/// number. They come after [`LIMITS`].
const TEXT_NUMBERS: &str = indoc! {"
    NUMBERS = LIMITS + [0, 1, -1, 1234567, 10**30, 10**400, -(10**400)]
    for k in [14, 15, 16, 44, 45, 46, 59, 60, 61, 90, 120]:
        NUMBERS += [2**k - 1, 2**k, -(2**k) - 1, 0x123456789abcdef << k]

"};

#[test]
fn bin_oct_and_hex_take_an_int_of_any_size() {
    same_at_the_limits(
        "bin_oct_and_hex_take_an_int_of_any_size",
        "from typing import Callable",
        &format!(
            "{TEXT_NUMBERS}{}",
            indoc! {"
                for n in NUMBERS:
                    print(bin(n), oct(n), hex(n), bin(N(n)), oct(N(n)), hex(N(n)))
                    print(int(bin(n), 2) == n, int(oct(n), 0) == n, int(hex(n), 16) == n)
                # A base that is a power of 2 has no limit of digits.
                n = 10**4300
                print(len(bin(n)), len(oct(n)), len(hex(-n)), hex(n)[-300:])
            "}
        ),
    );
}

#[test]
fn an_int_of_any_size_takes_a_format() {
    same_at_the_limits(
        "an_int_of_any_size_takes_a_format",
        "from typing import Callable",
        &format!(
            "{TEXT_NUMBERS}{}",
            indoc! {"
                def of_union(x: int | str | None, spec: str) -> str:
                    return format(x, spec)

                SPECS = ['', 'd', 'n', ',', '_', 'x', 'X', 'o', 'b', '#x', '#X', '#o', '#b']
                SPECS += ['_x', '#_b', '_o', '+d', ' d', '050d', '050,', '=+60_d', '<60', '^60x']
                SPECS += ['#0100_x', 'e', '.3f', 'g', '%', 'E', 'G', '.30e', ',.2f', '020.1e']
                SPECS += ['c', '5c', '+c', '#c', '.2d', 'zd', ',x', 's', 'q']
                for n in NUMBERS:
                    for spec in SPECS:
                        show(spec, lambda: format(n, spec))
                    show('union', lambda: of_union(n, '50,'))
                    print(f'{n}|{n:x}|{n:>50,}|{n!r:>50}|{n=}|{n=:_}|{n:{50}d}')
                    print('{}|{:_d}|{a:#b}'.format(n, n, a=n))
                # 4300 digits are the most that a decimal text has.
                for n in [10**4300 - 1, 10**4300, -(10**4300)]:
                    for spec in ['', 'd', 'n', ',', '_', 'x', 'o', 'b', '_x', 'e', 'c']:
                        show(spec, lambda: format(n, spec)[-100:])
                print(f'{10**4300:d}')
            "}
        ),
    );
}

#[test]
fn percent_takes_an_int_of_any_size() {
    same_at_the_limits(
        "percent_takes_an_int_of_any_size",
        "from typing import Callable",
        &format!(
            "{TEXT_NUMBERS}{}",
            indoc! {"
                class M:
                    def __init__(self, n: int) -> None:
                        self.n = n

                    def __int__(self) -> int:
                        return self.n

                PLACES = ['%d', '%i', '%u', '%x', '%X', '%o', '%#x', '%#X', '%#o', '%c', '%e']
                PLACES += ['%f', '%g', '%.3E', '%50d', '%-50d|', '%050d', '%+d', '% d', '%.50d']
                PLACES += ['%60.50d', '%-60.50x|', '%#060x', '%#60x', '%+.50o', '%ld']
                for t in PLACES:
                    for n in NUMBERS:
                        show(t, lambda: t % n)
                        show(t, lambda: t % (n,))
                        show(t, lambda: t % N(n))
                        show(t, lambda: t % M(n))
                    for x in [1e30, -1e30, 1e300, 2.0**30, -(2.0**30) - 1, 2.0**31, 1.5]:
                        show(t, lambda: t % x)
                for t in ['%s', '%r', '%a', '%.3s', '%50.12r']:
                    for n in NUMBERS:
                        show(t, lambda: t % n)
                for t in ['%d', '%s', '%x', '%o', '%.5d', '%f', '%c']:
                    show(t, lambda: (t % 10**4300)[-100:])
                print('%(a)d %(b)x' % {'a': 2**70, 'b': -(2**80)})
                print('%d' % -(10**4300))
            "}
        ),
    );
}

/// The functions of `math` on `int`s, around the limits of 31 and of 64
/// bits.
#[test]
fn the_int_functions_of_math_take_an_int_of_any_size() {
    same_as_cpython(
        "the_int_functions_of_math_take_an_int_of_any_size",
        indoc! {"
            import math
            from enum import IntEnum

            class N(IntEnum):
                A = 6

            class I:
                def __index__(self) -> int:
                    print('index')
                    return 2**80

            def show(name: str, a: int, b: int) -> None:
                try:
                    if name == 'comb':
                        print(name, a, b, math.comb(a, b))
                    elif name == 'perm':
                        print(name, a, b, math.perm(a, b))
                    elif name == 'isqrt':
                        print(name, a, math.isqrt(a))
                    else:
                        print(name, a, math.factorial(a))
                except (ValueError, OverflowError) as error:
                    print(name, type(error).__name__, error)

            edges = [0, 1, 6, 2**15, 46341, 2**30 - 1, 2**30, 2**63 - 1, 2**64, 10**30, 10**400, 3**700]
            edges += [-n for n in edges]
            for a in edges:
                for b in edges:
                    print(math.gcd(a, b), math.lcm(a, b))
                for d in [-1, 0, 1]:
                    show('isqrt', a + d, 0)
                    show('isqrt', a * a + d, 0)
                for k in [-(2**70), -1, 0, 1, 2, 3, 9, 40]:
                    show('comb', a, k)
                    show('perm', a, k)
                    show('comb', a, a - k)
            for n in [*range(-1, 30), 500, -(2**80), 2**63, 2**80]:
                show('factorial', n, 0)
            for k in range(35):
                show('comb', 34, k)
                show('perm', 34, k)
            for k in [2**63, 2**80, 2**80 + 1, 2**79, 2**63 + 1, 2**80 - 2]:
                show('comb', 2**80, k)
                if k == 2**63 or k >= 2**80:
                    show('perm', 2**80, k)
            print(math.gcd(), math.gcd(-(2**70)), math.gcd(2**70, 6 * 2**60, I()), math.gcd(True, N.A))
            print(math.lcm(), math.lcm(-(2**70)), math.lcm(2**70, 6, I()), math.lcm(True, N.A))
            print(math.isqrt(I()), math.factorial(N.A), math.perm(40), math.comb(I(), N.A))
            print(math.gcd(-1073741824, 0), math.lcm(65536, 65535, 65533, 7))
        "},
    );
}

/// The logarithms of an `int` past the range of a `float`, which have a
/// value, and the other functions of `math`, which raise there after every
/// argument ran.
#[test]
fn the_float_functions_of_math_take_an_int_of_any_size() {
    same_as_cpython(
        "the_float_functions_of_math_take_an_int_of_any_size",
        indoc! {"
            import math
            from enum import IntEnum

            class N(IntEnum):
                A = 6

            class I:
                def __init__(self, n: int) -> None:
                    self.n = n

                def __index__(self) -> int:
                    print('index')
                    return self.n

            def told(n: int) -> int:
                print('told')
                return n

            edges = [1, 10, 2**30, 2**53 + 1, 2**64, 2**1024 - 2**970 - 1, 2**1024 - 2**970, 2**1024]
            edges += [10**400, 3**700, 7**5000, (2**54 - 1) * 2**3000, 2**5000 - 1]
            floats: list[int | float] = [0, -1, -(2**70), -(10**400), True, N.A, 2.5, -1.5, math.inf, math.nan]
            for x in edges + floats:
                try:
                    print(math.log(x), math.log2(x), math.log10(x), math.log(x, 3), math.log(7, x))
                except (ValueError, ZeroDivisionError) as error:
                    print(type(error).__name__, error)
                try:
                    print(math.sqrt(x), math.isnan(x), math.fabs(x), math.frexp(x), math.hypot(x, 1))
                    print(math.copysign(3, x), math.fmod(x, 7), math.isclose(x, 1), math.ldexp(x, 2))
                except (ValueError, OverflowError) as error:
                    print(type(error).__name__, error)
                try:
                    print(math.floor(x), math.ceil(x), math.trunc(x))
                except (ValueError, OverflowError) as error:
                    print(type(error).__name__, error)
            for n in edges:
                print(math.log(n), math.log2(n), math.log10(n), math.floor(n), math.ceil(n), math.trunc(n))
            big = 10**400
            for i in range(10):
                try:
                    if i == 0:
                        print(math.atan2(big, told(1)))
                    elif i == 1:
                        print(math.fma(1.0, big, told(1)))
                    elif i == 2:
                        print(math.hypot(2, big, told(1)))
                    elif i == 3:
                        print(math.ldexp(big, told(1)))
                    elif i == 4:
                        print(math.isclose(1, told(1), abs_tol=big, rel_tol=told(1)))
                    elif i == 5:
                        print(math.copysign(10**400, told(1)))
                    elif i == 6:
                        print(math.dist([1, big], [told(1), 2]))
                    elif i == 7:
                        print(math.fsum([1.5, big]))
                    elif i == 8:
                        print(math.log(I(big)))
                    else:
                        print(math.log(I(2**70)), math.log2(I(2**1000)), math.exp(I(3)))
                except OverflowError as error:
                    print(type(error).__name__, error)
            print(math.fsum([2**60, 1.5, 2**70, -(2**70)]), math.dist([2**70, 1], [2**69, 5]))
            print(math.sqrt(10**400))
        "},
    );
}

/// A value of a protocol takes the function of its type, so an `int` keeps
/// its digits.
#[test]
fn a_function_of_math_takes_a_large_int_of_a_protocol() {
    same_as_cpython(
        "a_function_of_math_takes_a_large_int_of_a_protocol",
        indoc! {"
            import math
            from typing import Protocol

            class Index(Protocol):
                def __index__(self) -> int: ...

            def show(x: Index) -> None:
                print(math.log(x), math.floor(x), math.ceil(x))
                print(math.sqrt(x))

            show(True)
            show(2**70 + 1)
            show(10**400)
        "},
    );
}

/// `sum`, `math.prod` and `math.sumprod` around the 64 bits of the numbers
/// of C, where CPython ends the compensation of the `float`s, as it does
/// at a member of an `IntEnum`.
#[test]
fn the_sums_take_an_int_of_any_size() {
    same_as_cpython(
        "the_sums_take_an_int_of_any_size",
        indoc! {"
            import math
            from enum import IntEnum

            class N(IntEnum):
                A = 6

            tenths: list[int | float] = [0.1 for _ in range(10)]
            lists: list[list[int | float]] = [
                [],
                [1, 2**30],
                [2**62, -(2**62)] + tenths,
                [2**62, 2**62, -(2**63)] + tenths,
                [2**63 - 1, 1, -(2**63)] + tenths,
                [-(2**63), 2**63 - 1, 1] + tenths,
                [-(2**63) - 1, 2**63 + 1] + tenths,
                tenths[5:] + [2**63 - 1, -(2**63)] + tenths,
                tenths[5:] + [2**63, -(2**63)] + tenths,
                [1e16, 1.0, 2**70, 1.0, -1e16],
                [N.A] + tenths,
                [0.1, N.A] + tenths,
                [True] + tenths,
                [1.0, 10**400],
                [10**400, 1.0],
                [10**400, -(10**400), 1.5],
                [math.inf, 1, 2**70],
            ]
            for xs in lists:
                for start in [0, 5, 2**63 - 1, 2**63, -(2**63), 10**400, 0.0, 1.5]:
                    try:
                        print(sum(xs, start), math.prod(xs, start=start))
                    except OverflowError as error:
                        print(error)
                try:
                    print(sum(xs, N.A), math.prod(xs, start=N.A))
                    print(sum(xs), math.fsum(xs))
                except (OverflowError, ValueError) as error:
                    print(error)
            pool: list[int | float] = [0, -3, N.A, True, 2**31, -(2**32), 2**62, 2**63 - 1, -(2**63), 2**63, 2**70]
            pool += [0.1, 1e16, -1e16, 2.5e-9, 1e300, math.inf, 10**400]
            for i in range(300):
                p = [pool[(i * k + k) % 18] for k in range(1, 7)]
                q = [pool[(i * k + i // 18) % 17] for k in range(3, 9)]
                try:
                    print(math.sumprod(p, q))
                    print(math.sumprod(q, p))
                except OverflowError as error:
                    print(error)
            print(sum((x for x in [2**40, 1]), 2**40), sum(range(2**70, 2**70 + 5)))
            print(sum([1.0, 10**400]))
        "},
    );
}

/// The fields, the special methods, the generators, the generic code and the
/// protocols of a program.
#[test]
fn the_classes_of_a_program_take_an_int_of_any_size() {
    same_as_cpython(
        "the_classes_of_a_program_take_an_int_of_any_size",
        indoc! {"
            from dataclasses import dataclass, replace
            from typing import Callable, Iterator, NamedTuple, Protocol


            @dataclass(order=True, frozen=True)
            class P:
                x: int
                y: int = 2**40


            class N(NamedTuple):
                a: int
                b: int = 2**50


            class C:
                limit: int = 2**65

                def __init__(self, v: int) -> None:
                    self.v = v

                def __int__(self) -> int:
                    return self.v

                def __index__(self) -> int:
                    return self.v

                def __round__(self, n: int = 0) -> int:
                    return self.v + n

                def __abs__(self) -> int:
                    return self.v

                def __invert__(self) -> int:
                    return ~self.v

                def __add__(self, o: int) -> int:
                    return self.v + o

                def __radd__(self, o: int) -> int:
                    return self.v - o

                def __getitem__(self, i: int) -> int:
                    return i + self.v

                def __contains__(self, i: object) -> bool:
                    return i == self.v

                def __lt__(self, o: int) -> bool:
                    return self.v < o

                def __call__(self, k: int) -> int:
                    return k * self.v


            class Box[T]:
                def __init__(self, x: T) -> None:
                    self.x = x

                def get(self) -> T:
                    return self.x


            class HasIndex(Protocol):
                def __index__(self) -> int: ...


            class HasInt(Protocol):
                def __int__(self) -> int: ...


            def powers(n: int) -> Iterator[int]:
                while n < 2**70:
                    yield n
                    n *= 2**20


            def total(a: int = 2**99, *xs: int, k: int = 3**50, **kw: int) -> int:
                return a + sum(xs) + k + sum(kw.values())


            def apply(f: Callable[[int], int], x: int) -> int:
                return f(x)


            def double[T: (int, str)](x: T) -> T:
                return x + x


            def at(h: HasIndex) -> None:
                try:
                    print([10, 20][h])
                except IndexError as error:
                    print(error)


            def to_int(h: HasInt) -> int:
                return int(h)


            for n in [2**70, -(2**70), 2**30, -(2**30) - 1]:
                print(P(n), P(n) < P(n, 3), P(n) == P(n), replace(P(1), y=n))
                print(hash(P(n)) == hash(P(n)), N(n), N(n) == (n, 2**50), {N(n): 1}[N(n)])
                c = C(n)
                print(int(c), hex(c), round(c), round(c, n), abs(c), ~c, c + 1, 1 + c)
                print(c[n], n in c, c < n, c(n), C.limit, c.limit)
                print(list(powers(abs(n) >> 40 | 1)), total(), total(1, n, n, k=2, z=n))
                print(apply(lambda x: x * x, n), apply(abs, n), double(n))
                print(Box(n).get() + 1, Box([n]).x[0] - 1, to_int(n), to_int(c))
                at(n)
                at(c)
                print((n, 1) < (n, True), (1.5, n) < (1.5, n + 1), (n,) == (float(n),))
                first, *rest = (n, n, 1)
                print(first, rest, *[n], sep=';')
        "},
    );
}

/// An index of a type variable, which a list, a tuple and a `str` take as an
/// index of 31 bits, a `range` as it is and a `dict` as a key.
#[test]
fn a_generic_protocol_takes_an_index_of_any_size() {
    same_as_cpython(
        "a_generic_protocol_takes_an_index_of_any_size",
        indoc! {"
            from typing import Protocol


            class Get[K, V](Protocol):
                def __getitem__(self, k: K, /) -> V: ...


            class Set[K, V](Protocol):
                def __setitem__(self, k: K, v: V, /) -> None: ...


            class Del[K](Protocol):
                def __delitem__(self, k: K, /) -> None: ...


            def g[K, V](x: Get[K, V], k: K) -> None:
                try:
                    print(x[k])
                except Exception as e:
                    print(type(e).__name__, e)


            def s[K, V](x: Set[K, V], k: K, v: V) -> None:
                try:
                    x[k] = v
                    print(\"set\")
                except Exception as e:
                    print(type(e).__name__, e)


            def d[K](x: Del[K], k: K) -> None:
                try:
                    del x[k]
                    print(\"del\")
                except Exception as e:
                    print(type(e).__name__, e)


            for n in [1, -1, 5, 2**30, 2**31, -(2**31), 2**63, 2**70, -(2**70)]:
                xs = [1, 2]
                u: tuple[int, ...] = (1, 2, 3)
                g(xs, n)
                g(u, n)
                g(\"ab\", n)
                g(range(10), n)
                g(range(2**80), n)
                g({n: 3}, n)
                s(xs, n, 4)
                s({n: 3}, n, 5)
                d(xs, n)
                d({n: 3}, n)
                print(xs)


            g([1, 2], True)
        "},
    );
}

/// A call by name of the methods of `xs[i]` and `xs * n` converts the number
/// after every argument runs.
#[test]
fn a_call_of_a_special_method_takes_an_int_of_any_size() {
    same_as_cpython(
        "a_call_of_a_special_method_takes_an_int_of_any_size",
        indoc! {"
            from typing import Callable


            class I:
                def __init__(self, n: int) -> None:
                    self.n = n

                def __index__(self) -> int:
                    print(\"index\")
                    return self.n


            def t(f: Callable[[], object]) -> None:
                try:
                    print(f())
                except Exception as e:
                    print(type(e).__name__, e)


            def seven() -> int:
                print(\"seven\")
                return 7


            def two(n: int) -> int:
                print(\"two\")
                return n


            for n in [1, -1, 5, 2**30, -(2**30) - 1, 2**31, -(2**31), 2**63, 2**70, -(2**70)]:
                xs = [1, 2]
                u: tuple[int, ...] = (1, 2, 3)
                print(n)
                t(lambda: xs.__getitem__(n))
                t(lambda: xs.__getitem__(I(n)))
                t(lambda: xs.__setitem__(two(n), seven()))
                t(lambda: xs.__setitem__(I(n), seven()))
                print(xs)
                t(lambda: u.__getitem__(n))
                t(lambda: u.__getitem__(I(n)))
                t(lambda: xs.__delitem__(n))
                t(lambda: xs.__delitem__(I(n)))
                print(xs)
                if n < 2**30:
                    t(lambda: xs.__mul__(n))
                    t(lambda: xs.__rmul__(n))
                    t(lambda: xs.__mul__(I(n)))
                    t(lambda: u.__mul__(n))
                    t(lambda: u.__rmul__(n))
                    t(lambda: u.__mul__(I(n)))
                    t(lambda: xs.__imul__(n))
                    t(lambda: xs.__imul__(I(n)))


            print([1, 2].__getitem__(True), {2**70: 1}.__getitem__(2**70))
            for n in [2**63, 2**70, -(2**70)]:
                t(lambda: [1].__mul__(n))
                t(lambda: [1].__rmul__(n))
                t(lambda: [1].__imul__(n))
                t(lambda: u.__mul__(n))
                t(lambda: [1].__mul__(I(n)))
                t(lambda: [2].__mul__(n))
        "},
    );
}

/// A number of 30 bits rounds in 31 bits, and one next to it does not.
#[test]
fn round_of_a_small_int_to_a_power_of_10_follows_python() {
    same_as_cpython(
        "round_of_a_small_int_to_a_power_of_10_follows_python",
        indoc! {"
            for n in [0, 5, 15, 25, 50, 149, 150, 250, 350, 450000000, 550000000, True]:
                for m in [n, -n]:
                    print(m, [round(m, digits) for digits in range(-12, 3)])
            for n in [2**29 - 1, 2**29, 2**30 - 1, 2**30, 2**70]:
                for m in [n, -n, -n - 1]:
                    print(m, [round(m, digits) for digits in range(-12, 3)])
        "},
    );
}
