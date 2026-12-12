//! The `for` loops.

use indoc::{formatdoc, indoc};

use super::doctests::same_as_the_runner;
use super::same_as_cpython;

#[test]
fn for_takes_each_item_of_a_list_and_each_code_point_of_a_str() {
    same_as_cpython(
        "for_takes_each_item_of_a_list_and_each_code_point_of_a_str",
        indoc! {"
            def total(xs: list[int]) -> int:
                soma = 0
                for x in xs:
                    soma += x
                return soma


            def vogais(s: str) -> int:
                n = 0
                for c in s:
                    if c in 'aeiou':
                        n += 1
                return n


            print(total([1, 2, 3]), total([]), vogais('programação'), vogais(''))
            for s in ['a', 'bc']:
                for c in s + 'ç':
                    print(s, c)
            ws: list[list[int]] = [[1, 2], [], [3]]
            for w in ws:
                print(len(w), w)
            for b in [True, False]:
                print(b, not b)
            for f in [1.5, -0.0]:
                print(f)
            us: list[int | None] = [1, None]
            for u in us:
                if u is not None:
                    print(u + 1)
                else:
                    print(u)
        "},
    );
}

#[test]
fn break_continue_and_else_of_a_for() {
    same_as_cpython(
        "break_continue_and_else_of_a_for",
        indoc! {"
            def busca(xs: list[int], v: int) -> int:
                i = 0
                for x in xs:
                    if x == v:
                        break
                    i += 1
                else:
                    print('não achou', v)
                    return -1
                return i


            print(busca([4, 5, 6], 5), busca([4, 5, 6], 7), busca([], 1))
            for c in 'abcde':
                if c == 'b':
                    continue
                if c == 'd':
                    break
                print(c)
            else:
                print('fim')
            for c in 'xy':
                print(c)
            else:
                print('fim')
            for x in [1, 2]:
                for y in [3, 4]:
                    if y == 4:
                        break
                    print(x, y)
                else:
                    print('nunca')
        "},
    );
}

#[test]
fn the_list_of_a_for_is_the_one_before_the_loop_with_its_length_at_each_test() {
    same_as_cpython(
        "the_list_of_a_for_is_the_one_before_the_loop_with_its_length_at_each_test",
        indoc! {"
            def lista(xs: list[int]) -> list[int]:
                print('lista')
                return xs


            xs = [1, 2, 3]
            for x in lista(xs):
                if x < 3:
                    xs.append(x * 10)
                xs[0] = 7
                print(x)
            ys = [1, 2]
            for y in ys:
                ys = [5, 6, 7]
                print(y)
            print(ys, xs)
            s = 'ab'
            for c in s:
                s = s + c
                print(c)
            print(s)
        "},
    );
}

/// A `for` over a tuple takes each item, and the target of a tuple of a
/// fixed length takes the union of the types of its items.
#[test]
fn for_takes_each_item_of_a_tuple() {
    same_as_cpython(
        "for_takes_each_item_of_a_tuple",
        indoc! {"
            def soma(t: tuple[int, ...]) -> int:
                s = 0
                for x in t:
                    s += x
                return s


            def exclama(t: tuple[str, ...]) -> list[str]:
                return [s + '!' for s in t]


            print(soma((1, 2, 3)), soma(()), exclama(('a', 'b')))
            for x in (1, 2):
                print(x)
            for y in (1, 2.5, 'a', None, (3, 4)):
                print(y)
            for z in (1, 2.5):
                print(z, isinstance(z, int))
            for a, b in ((1, 'x'), (2, 'y')):
                print(a, b)
            p = (1, 'b')
            print([w for w in p], [v for v in (3, 4) if v > 3], sum(c for c in (1, 2)))
            for i in ():
                print(i)
            else:
                print('fim')
        "},
    );
}

/// The checker rejects a read of the variable after the loop in the same
/// scope, but not in a function.
#[test]
fn the_variable_of_an_empty_loop_has_no_value() {
    same_as_cpython(
        "the_variable_of_an_empty_loop_has_no_value",
        indoc! {"
            def ultimo() -> int:
                return x


            xs: list[int] = []
            for x in xs:
                print(x)
            print(ultimo())
        "},
    );
}

#[test]
fn a_for_in_an_example_assigns_its_variable() {
    same_as_the_runner(
        "a_for_in_an_example_assigns_its_variable",
        indoc! {r#"
            def soma(xs: list[int]) -> int:
                """
                >>> for x in [1, 2]:
                ...     print(soma([x, x]))
                2
                4
                >>> x
                2
                """
                s = 0
                for x in xs:
                    s += x
                return s
        "#},
    );
}

#[test]
fn for_over_a_range_counts_from_the_start_to_the_stop_by_the_step() {
    same_as_cpython(
        "for_over_a_range_counts_from_the_start_to_the_stop_by_the_step",
        indoc! {"
            def arg(s: str, n: int) -> int:
                print(s)
                return n


            def soma(n: int) -> int:
                s = 0
                for i in range(n):
                    s += i
                return s


            print(soma(5), soma(0), soma(-3))
            xs = [10, 20, 30]
            for i in range(len(xs)):
                print(i, xs[i])
            for i in range(2, 5):
                print(i)
            for i in range(5, 2):
                print('nunca')
            for i in range(10, 0, -3):
                print(i)
            for i in range(arg('start', 1), arg('stop', 8), arg('step', 2)):
                print(i)
            for i in range(arg('start', 8), arg('stop', 1), arg('step', -2)):
                print(i)
            for i in range(3):
                i += 10
                print(i)
            print(i)
            for i in range(1073741820, 1073741823):
                print(i)
            for i in range(-1073741824, -1073741822):
                print(i)
            for i in range(1073741823, -1073741824, -1073741824):
                print(i)
            for i in range(-5, 1073741823, 1073741823):
                print(i)
        "},
    );
}

#[test]
fn break_continue_and_else_of_a_for_over_a_range() {
    same_as_cpython(
        "break_continue_and_else_of_a_for_over_a_range",
        indoc! {"
            def primo(n: int) -> bool:
                for d in range(2, n):
                    if n % d == 0:
                        break
                else:
                    return n > 1
                return False


            for n in range(12):
                if not primo(n):
                    continue
                print(n)
            else:
                print('fim')
            u: int | None = None
            for u in range(2):
                print(u)
            print(u)
        "},
    );
}

#[test]
fn a_step_of_zero_raises_value_error() {
    for (name, step) in [
        ("a_literal_step_of_zero_raises_value_error", "0"),
        ("a_step_of_zero_raises_value_error", "len('')"),
    ] {
        same_as_cpython(
            name,
            &formatdoc! {"
                print('a')
                for i in range(0, 5, {step}):
                    print(i)
            "},
        );
    }
}

/// A `for` over `*args` in a copy of a function for the shape of a call
/// runs its body once for each item, with a `break`, a `continue` and an
/// `else` as in a loop. A body that an item does not fit, in a branch that
/// never runs for it, goes back to the loop over the tuple.
#[test]
fn a_for_over_star_args_runs_its_body_once_per_item() {
    same_as_cpython(
        "a_for_over_star_args_runs_its_body_once_per_item",
        indoc! {r#"
            def mostra(*xs: object) -> None:
                s = ""
                for x in xs:
                    s = s + str(x) + " "
                print(s)


            def ate_none(*xs: object) -> str:
                r = ""
                for x in xs:
                    if x is None:
                        break
                    if x == 0:
                        continue
                    r = r + "<" + str(x) + ">"
                else:
                    r = r + "fim"
                return r


            def tamanhos(*xs: object) -> int:
                t = 0
                for x in xs:
                    if isinstance(x, str):
                        t += len(x)
                return t


            mostra(1, "a", 2.5, [1], None)
            mostra()
            print(ate_none(1, "a", 0, 2.5))
            print(ate_none(1, None, "b"))
            print(ate_none())
            print(tamanhos(1, "dois", 3, "quatro", True))
        "#},
    );
}

#[test]
fn a_for_over_star_args_inside_another_reads_the_outer_item() {
    same_as_cpython(
        "a_for_over_star_args_inside_another_reads_the_outer_item",
        indoc! {r#"
            def pares(*xs: object) -> None:
                for a in xs:
                    for b in xs:
                        print(a, b)


            def soma(*xs: int) -> int:
                n = 0
                for a in xs:
                    for b in xs:
                        if b == 0:
                            continue
                        n += a * b
                return n


            pares(1, "a")
            print(soma(1, 2, 3))
            print(soma(1, 0, 3))
        "#},
    );
}

/// A function may end in a `for` or a `while` whose `else` returns, when
/// no `break` leaves the loop.
#[test]
fn a_function_may_end_in_a_loop_whose_else_returns() {
    same_as_cpython(
        "a_function_may_end_in_a_loop_whose_else_returns",
        indoc! {"
            def first_even(xs: list[int]) -> int:
                for x in xs:
                    if x % 2 == 0:
                        return x
                else:
                    return -1


            def find(name: str, names: list[str]) -> str:
                if name:
                    for n in names:
                        if n.startswith(name):
                            return n
                    else:
                        return '?'
                else:
                    return ''


            def countdown(n: int) -> str:
                while n > 0:
                    if n == 3:
                        return 'three'
                    n -= 1
                else:
                    return 'none'


            def inner(xs: list[list[int]]) -> int:
                for row in xs:
                    for x in row:
                        if x < 0:
                            break
                    if row and row[0] == 9:
                        return 9
                else:
                    return 0


            print(first_even([1, 3, 4]), first_even([1, 3]))
            print(find('b', ['a', 'bc']), find('z', ['a']), find('', ['a']))
            print(countdown(5), countdown(2))
            print(inner([[1, -1], [9, 2]]), inner([[1, -1]]))
        "},
    );
}
