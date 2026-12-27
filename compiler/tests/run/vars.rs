//! Variables and assignments.

use indoc::indoc;

use super::{path, run, same_as_cpython, stops_at_the_int_limit, unsupported};

#[test]
fn a_variable_holds_an_int_a_bool_or_a_str() {
    same_as_cpython(
        "a_variable_holds_an_int_a_bool_or_a_str",
        indoc! {"
            n = 7
            s = 'olá'
            b = n > 3
            print(n, s, b)
            n = n * 2
            s = 'mundo'
            print(n, s, b, n // 4)
            t: int = -3
            u: str
            print(t // 2, t % 2)
        "},
    );
}

#[test]
fn a_chained_assignment_gives_the_value_to_every_target() {
    same_as_cpython(
        "a_chained_assignment_gives_the_value_to_every_target",
        indoc! {"
            a = b = c = 1 + 2
            print(a, b, c)
            a = 0
            print(a, b, c)
        "},
    );
}

#[test]
fn an_augmented_assignment_follows_python() {
    same_as_cpython(
        "an_augmented_assignment_follows_python",
        indoc! {"
            n = 10
            n += 5
            n -= 1
            n *= 3
            print(n)
            n //= 4
            print(n)
            n %= -4
            print(n)
        "},
    );
}

#[test]
fn the_sum_of_two_strs_joins_them() {
    same_as_cpython(
        "the_sum_of_two_strs_joins_them",
        indoc! {"
            s = 'ab' + 'çd'
            print(s + '' + s)
            print('' + '')
            t = 'x'
            t += s
            t += t
            print(t)
        "},
    );
}

#[test]
fn an_augmented_assignment_by_zero_raises_zero_division_error() {
    same_as_cpython(
        "an_augmented_assignment_by_zero_raises_zero_division_error",
        indoc! {"
            n = 7
            n //= 0  # ty: ignore[division-by-zero]
        "},
    );
}

#[test]
fn an_augmented_assignment_outside_31_bits_stops_the_program() {
    stops_at_the_int_limit(
        "an_augmented_assignment_outside_31_bits_stops_the_program",
        indoc! {"
            n = 1073741823
            print(n)
            n += 1
        "},
        indoc! {"
            1073741823
        "},
        3,
        "    n += 1\n",
        "1073741824",
    );
}

// The checker rejects a read before the assignment, unless a comment
// silences the error.
#[test]
fn a_read_before_the_assignment_raises_name_error() {
    same_as_cpython(
        "a_read_before_the_assignment_raises_name_error",
        indoc! {"
            print(1)
            print(2, x)  # ty: ignore[unresolved-reference]
            x = 3
        "},
    );
}

#[test]
fn an_augmented_assignment_before_the_assignment_raises_name_error() {
    same_as_cpython(
        "an_augmented_assignment_before_the_assignment_raises_name_error",
        indoc! {"
            s = int('1')
            if s > 5:
                n = 3
            s += n  # ty: ignore[possibly-unresolved-reference]
            n = 3
        "},
    );
}

#[test]
fn a_read_before_the_assignment_of_a_builtin_name_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            print(abs)  # ty: ignore[unresolved-reference]
            abs = 3
        "}),
        "a name that may be a builtin"
    );
}

#[test]
fn a_function_reads_a_global_that_hides_a_builtin() {
    same_as_cpython(
        "a_function_reads_a_global_that_hides_a_builtin",
        indoc! {"
            def f(x: int) -> str:
                return format(x)


            def format(x: int) -> str:
                return 'n' + str(x)


            class A:
                y: str = format(2)


            print(f(3), A.y)
        "},
    );
}

#[test]
fn a_global_that_hides_a_builtin_without_a_value_stops_the_program() {
    let name = "a_global_that_hides_a_builtin_without_a_value_stops_the_program";
    let output = run(
        name,
        indoc! {"
            def f(x: int) -> str:
                return format(x)


            print(f(3))


            def format(x: int) -> str:
                return 'n' + str(x)
        "},
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "", "stdout");
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        format!(
            "Traceback (most recent call last):\n  \
             File \"{file}\", line 5, in <module>\n    \
             print(f(3))\n          \
             ~^^^\n  \
             File \"{file}\", line 2, in f\n    \
             return format(x)\n           \
             ^^^^^^\n\
             spython: the global format hides a builtin and has no value yet\n",
            file = path(name, "py").display()
        ),
        "stderr"
    );
    assert_eq!(output.status.code(), Some(1), "exit code");
}

#[test]
fn a_variable_holds_values_of_two_types() {
    same_as_cpython(
        "a_variable_holds_values_of_two_types",
        indoc! {"
            x = 1
            print(x + 1)
            x = 'a'
            print(x + 'b')
        "},
    );
}

#[test]
fn a_variable_holds_values_of_three_types_in_a_loop() {
    same_as_cpython(
        "a_variable_holds_values_of_three_types_in_a_loop",
        indoc! {"
            def f() -> None:
                x = None
                for i in range(4):
                    print(x)
                    if i % 2 == 0:
                        x = i
                    else:
                        x = str(i) + '!'
                print(x)
                y = 1.5
                y = 2
                print(y, y == 2, isinstance(y, int))

            f()
        "},
    );
}

#[test]
fn a_variable_of_none_and_a_value_keeps_the_largest() {
    same_as_cpython(
        "a_variable_of_none_and_a_value_keeps_the_largest",
        indoc! {"
            def largest(xs: list[int]) -> int | None:
                m = None
                for x in xs:
                    if m is None or x > m:
                        m = x
                return m

            def longest(xs: list[str]) -> str:
                m = None
                for x in xs:
                    if m is None or len(x) > len(m):
                        m = x
                if m is None:
                    return ''
                return m

            class P:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

            def first(ps: list[P]) -> int:
                m = None
                for p in ps:
                    if m is None:
                        m = p
                if m is None:
                    return -1
                return m.n

            print(largest([3, 1, 4]), largest([]))
            print(longest(['a', 'abc', 'ab']), longest([]))
            print(first([P(7), P(8)]), first([]))
        "},
    );
}

#[test]
fn a_variable_of_floats_and_lists_reads_each_value() {
    same_as_cpython(
        "a_variable_of_floats_and_lists_reads_each_value",
        indoc! {"
            v = 2.5
            print(v * 2.0)
            v = [1, 2]
            v.append(3)
            print(v, len(v))
            v = {'a': 1}
            print(v['a'], v)
        "},
    );
}

#[test]
fn a_variable_of_none_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
        x = print(1)
    "}),
        "a variable of this type: None"
    );
}

#[test]
fn a_read_takes_the_type_of_the_values_that_reach_it() {
    same_as_cpython(
        "a_read_takes_the_type_of_the_values_that_reach_it",
        indoc! {"
            def f(c: bool) -> None:
                x = None
                if c:
                    x = 'a'
                y = 3
                if c:
                    y = None
                    print(y)
                    y = 'z'
                if x is not None:
                    print(x.upper())
                print(y, x)
                z = 1
                while z is not None:
                    z = None if z == 3 else z + 1
                    print(z)

            f(True)
            f(False)
        "},
    );
}

#[test]
fn a_variable_of_two_types_holds_a_function_and_is_captured() {
    same_as_cpython(
        "a_variable_of_two_types_holds_a_function_and_is_captured",
        indoc! {"
            def double(n: int) -> int:
                return 2 * n


            def g(c: int) -> None:
                x = 1
                if c == 1:
                    x = 'a'
                elif c == 2:
                    x = None
                if not isinstance(x, int):
                    print(x)
                if isinstance(x, int):
                    x += 1
                f = None
                if c > 0:
                    f = double
                if f is not None:
                    print(f(c))

                def show() -> None:
                    print('show', x)

                show()


            for c in range(3):
                g(c)
        "},
    );
}

#[test]
fn a_named_expression_assigns_and_gives_the_value() {
    same_as_cpython(
        "a_named_expression_assigns_and_gives_the_value",
        indoc! {"
            def f(n: int) -> int:
                return (m := n + 1) * m


            print(f(5))
            xs = [1, 2, 3]
            if (n := len(xs)) > 2:
                print(n)
            i = 0
            while (j := i * i) < 20:
                i += 1
            print(i, j)
            print((a := (b := 2) + 1), a, b)
            s = 'x'
            print((s := s + 'y'), s)


            def g(k: int = (d := 7)) -> int:
                return k


            print(g(), d)
            count = 0


            def bump() -> int:
                global count
                return (count := count + 1)


            print(bump(), bump(), count)
        "},
    );
}

#[test]
fn a_named_expression_in_a_comprehension_assigns_the_name_around_it() {
    same_as_cpython(
        "a_named_expression_in_a_comprehension_assigns_the_name_around_it",
        indoc! {"
            print([y for x in [1, 2, 3] if (y := x * 2) > 2], y)


            def last(xs: list[int]) -> int:
                total = 0
                sums = [(total := total + x) for x in xs]
                print(sums)
                return total


            print(last([4, 5, 6]))


            def count(words: list[str]) -> None:
                n = 0
                ys = {w: (n := n + 1) for w in words for c in w if c == 'a'}
                print(ys, n)

                def show() -> None:
                    print('n', n)

                show()


            count(['ab', 'aa', 'c'])
        "},
    );
}

#[test]
fn a_named_expression_joins_the_types_of_the_variable() {
    same_as_cpython(
        "a_named_expression_joins_the_types_of_the_variable",
        indoc! {"
            def first_long(words: list[str]) -> None:
                found = None
                for w in words:
                    if len(found := w) > 2:
                        break
                print(found)


            first_long([])
            first_long(['a', 'abc', 'd'])
            v = 1.5
            print((v := 2), v)
            w: int | str
            print((w := 3), w)
            w = 'b'
            print(w)


            def show_w() -> None:
                u: int | str
                print((u := 5) + 1, u)
                u = 'c'
                print(u)


            show_w()
        "},
    );
}

#[test]
fn a_named_expression_in_a_lambda_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            from typing import Callable

            f: Callable[[int], int] = lambda x: (y := x + 1) * y
            print(f(1))
        "}),
        "a := in a lambda or a generator expression"
    );
}

#[test]
fn a_named_expression_in_a_generator_expression_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            y = 100


            def f(xs: list[int]) -> None:
                print(any((y := x) > 1 for x in xs))
                print(y)


            f([1, 2, 3])
            print(y)
        "}),
        "a := in a lambda or a generator expression"
    );
}

#[test]
fn a_named_expression_in_the_body_of_a_class_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            from dataclasses import dataclass

            y = 0


            @dataclass
            class C:
                x: int = (y := 5)


            print(y, C().x)
        "}),
        "a := in the body of a class"
    );
    assert_eq!(
        unsupported(indoc! {"
            y = 0


            class C:
                def m(self, k: int = (y := 3)) -> int:
                    return k


            print(y, C().m())
        "}),
        "a := in the body of a class"
    );
}

#[test]
fn a_function_inside_reads_the_value_of_a_named_expression() {
    same_as_cpython(
        "a_function_inside_reads_the_value_of_a_named_expression",
        indoc! {"
            def f() -> None:
                n = 0

                def show() -> None:
                    print(n)

                if (n := 5) > 0:
                    show()


            def g(xs: list[int]) -> None:
                last = 0

                def show() -> None:
                    print('last', last)

                for x in xs:
                    if (last := x) > 0:
                        show()


            def h() -> None:
                def show() -> None:
                    print(m)

                print((m := 3))
                show()


            f()
            g([1, 2])
            h()
        "},
    );
}

#[test]
fn a_del_takes_the_value_of_a_local() {
    same_as_cpython(
        "a_del_takes_the_value_of_a_local",
        indoc! {"
            def f(c: bool) -> int:
                x = 1
                if c:
                    del x
                return x  # ty: ignore[possibly-unresolved-reference]

            print(f(False))
            print(f(True))
        "},
    );
    same_as_cpython(
        "a_del_of_a_local_without_a_value_raises",
        indoc! {"
            def f(c: bool) -> None:
                if c:
                    x = 1
                del x  # ty: ignore[possibly-unresolved-reference]
                print('del')

            f(True)
            f(False)
        "},
    );
}

#[test]
fn a_del_in_a_loop_takes_the_value_each_time() {
    same_as_cpython(
        "a_del_in_a_loop_takes_the_value_each_time",
        indoc! {"
            def f(n: int) -> None:
                for i in range(n):
                    x = i
                    print(x)
                    del x
                print(x)  # ty: ignore[unresolved-reference]

            f(2)
        "},
    );
}

#[test]
fn a_del_takes_the_value_of_a_global() {
    same_as_cpython(
        "a_del_of_the_module_takes_the_value_of_a_global",
        indoc! {"
            x = 1

            def f() -> int:
                return x

            print(f())
            del x
            print(f())
        "},
    );
    same_as_cpython(
        "a_del_of_a_function_takes_the_value_of_a_global",
        indoc! {"
            x = 1

            def f() -> None:
                global x
                del x

            def g(c: bool) -> None:
                if c:
                    f()
                print(x)

            g(False)
            g(True)
        "},
    );
}

#[test]
fn a_del_of_a_global_without_a_value_raises() {
    same_as_cpython(
        "a_del_of_a_global_without_a_value_raises",
        indoc! {"
            x = 1

            def f() -> None:
                global x
                del x
                print('del')

            f()
            f()
        "},
    );
}

#[test]
fn a_del_of_a_global_leaves_it_out_of_the_suggestions() {
    same_as_cpython(
        "a_del_of_a_global_leaves_it_out_of_the_suggestions",
        indoc! {"
            totals = 1
            del totals

            def f() -> int:
                return total

            print(f())
            total = 2
        "},
    );
}

#[test]
fn a_function_inside_sees_the_del_of_a_variable() {
    same_as_cpython(
        "a_function_inside_sees_the_del_of_a_variable",
        indoc! {"
            from typing import Callable

            def f() -> Callable[[], int]:
                x = 1
                g = lambda: x
                print(g())
                del x
                return g

            print(f()())
        "},
    );
}

#[test]
fn a_class_sees_the_del_of_a_global() {
    same_as_cpython(
        "a_class_sees_the_del_of_a_global",
        indoc! {"
            def f(c: bool) -> None:
                global x
                if c:
                    del x

            x = 1
            f(True)

            class A:
                y: int = x
        "},
    );
}

/// A method and a `def` inside a function declare a global as a `def` of
/// the module does. A `del`, an `except` with a name and an assignment
/// there change the variable of the module.
#[test]
fn a_method_and_an_inner_def_change_a_global() {
    same_as_cpython(
        "a_method_and_an_inner_def_change_a_global",
        indoc! {"
            x = 1
            y = 2
            z = None


            class A:
                def f(self) -> None:
                    global x
                    del x

                def h(self) -> None:
                    global y
                    try:
                        raise ValueError('v')
                    except ValueError as y:
                        print(y)

                def k(self) -> None:
                    global z
                    z = 'a'


            def outer() -> None:
                def inner() -> None:
                    global x, z
                    del x
                    z = 'b'

                inner()


            A().h()
            try:
                print(y)
            except NameError as e:
                print('y', e)
            A().f()
            try:
                print(x)
            except NameError as e:
                print('x', e)
            print(z)
            A().k()
            print(z)
            x = 3
            outer()
            print(z)
            try:
                print(x)
            except NameError as e:
                print('x', e)
        "},
    );
}

/// A global of the program may have the name of a function of the prelude,
/// as `same` and `exact`, which the code of the prelude still calls.
#[test]
fn a_global_may_have_the_name_of_a_function_of_the_prelude() {
    same_as_cpython(
        "a_global_may_have_the_name_of_a_function_of_the_prelude",
        indoc! {"
            same = [1]
            exact = int | str
            xs: list[exact] = [1, 'a']
            t: tuple[int, ...] = (1, 2)
            print(xs == [1, 'a'], t == (1, 2), same)
        "},
    );
}
