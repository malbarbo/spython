//! The unpacking of a value into a tuple or a list of targets.

use indoc::indoc;

use super::{same_as_cpython, unsupported};

#[test]
fn an_assignment_unpacks_a_tuple() {
    same_as_cpython(
        "an_assignment_unpacks_a_tuple",
        indoc! {"
            def ponto() -> tuple[int, str]:
                return (3, 'x')

            a, b = ponto()
            print(a, b)
            a, b = 1, 'y'
            print(a, b)
            c, d = d, c = 5, 6
            print(c, d)
            (e, f), g = (1.5, None), [2]
            f = 'f'
            print(e, f, g)
            [h, i] = 'ab'
            print(h, i)
            j, k = [7, 8]
            print(j, k)
            n = 1
            m, n = n, m = 2, n
            print(m, n)
            t: tuple[int, ...] = (4, 5)
            p, q = t
            print(p, q)
        "},
    );
}

#[test]
fn a_swap_runs_the_value_first() {
    same_as_cpython(
        "a_swap_runs_the_value_first",
        indoc! {"
            a, b = 1, 2
            a, b = b, a
            print(a, b)
            xs = [1, 2, 3]
            i = 0
            i, xs[i] = 2, 9
            print(i, xs)
            xs[0], xs[1] = xs[1], xs[0]
            print(xs)
            ys = [10, 20]
            ys[0], ys[1] = ys
            print(ys)

            class P:
                x: int
                y: int

                def __init__(self, x: int, y: int) -> None:
                    self.x, self.y = x, y

            p = P(1, 2)
            p.x, p.y = p.y, p.x
            print(p.x, p.y)
        "},
    );
}

#[test]
fn a_starred_target_takes_a_list() {
    same_as_cpython(
        "a_starred_target_takes_a_list",
        indoc! {"
            a, *b = (1, 'x', 2.5)
            print(a, b)
            *c, d = [1, 2, 3, 4]
            print(c, d)
            e, *f, g = 'abcde'
            print(e, f, g)
            t: tuple[int, ...] = (1, 2)
            h, *i, j = t
            print(h, i, j)
            *k, = [5]
            print(k)
            l, *m = (1,)
            print(l, m)
        "},
    );
}

#[test]
fn a_for_unpacks_each_item() {
    same_as_cpython(
        "a_for_unpacks_each_item",
        indoc! {"
            pares = [(1, 'a'), (2, 'b')]
            for n, s in pares:
                print(n, s)
            for k, (x, y) in {'p': (1, 2)}.items():
                print(k, x, y)
            print([x + y for x, y in [(1, 2), (3, 4)]])
            print({k: v for k, v in [('a', 1)]})
            for primeiro, *resto in [[1, 2, 3], [4]]:
                print(primeiro, resto)

            def soma(ps: list[tuple[int, int]]) -> int:
                total = 0
                for a, b in ps:
                    total += a * b
                return total

            print(soma([(1, 2), (3, 4)]))
        "},
    );
}

#[test]
fn an_unpacking_with_more_items_raises() {
    same_as_cpython(
        "an_unpacking_with_more_items_raises",
        indoc! {"
            def separa(s: str) -> str:
                x, y = s
                return y + x

            print(separa('ab'))
            print(separa('abc'))
        "},
    );
}

#[test]
fn an_unpacking_with_fewer_items_raises() {
    same_as_cpython(
        "an_unpacking_with_fewer_items_raises",
        indoc! {"
            ts: list[tuple[int, ...]] = [(1, 2), (3,), (4, 5)]
            for p, q in ts:
                print(p, q)
        "},
    );
}

#[test]
fn a_starred_unpacking_with_fewer_items_raises() {
    same_as_cpython(
        "a_starred_unpacking_with_fewer_items_raises",
        indoc! {"
            def pontas(xs: list[int]) -> tuple[int, int]:
                primeiro, *meio, ultimo = xs
                print(meio)
                return primeiro, ultimo

            print(pontas([1, 2, 3, 4]))
            print(pontas([1, 2]))
            t = pontas([1]); print(t)
        "},
    );
}

#[test]
fn a_nested_unpacking_raises_at_its_tuple() {
    same_as_cpython(
        "a_nested_unpacking_raises_at_its_tuple",
        indoc! {"
            def f() -> list[int]:
                return [1]

            a, (b, c) = f(), f()
        "},
    );
}

#[test]
fn an_unpacking_binds_globals_and_captured_names() {
    same_as_cpython(
        "an_unpacking_binds_globals_and_captured_names",
        indoc! {"
            total, nome = 0, ''

            def soma(ps: list[tuple[str, int]]) -> None:
                global total, nome
                for nome, n in ps:
                    total += n

            soma([('a', 1), ('b', 2)])
            print(total, nome)

            def contador() -> int:
                a, b = 1, 2
                f = lambda: a + b
                a, b = b, a + b
                return f()

            print(contador())
            print(sum(x * y for x, y in [(1, 2), (3, 4)]))
            print([r for _, *r in [(1, 2, 3), (4, 5, 6)]])
            xs = [0, 0]
            d = {'a': 0}
            for xs[0], d['a'] in [(1, 2), (3, 4)]:
                print(xs, d)
            v, w = 1, 2
            v, w = 'um', 'dois'
            print(v, w)
            m: int | None = None
            m, k = 3, 4
            print(m, k)
        "},
    );
}

#[test]
fn what_an_unpacking_lacks_yet_is_unsupported() {
    let source = indoc! {"
        a, b = {1: 'x', 2: 'y'}
    "};
    assert_eq!(unsupported(source), "an unpacking of a value of this type");
}
