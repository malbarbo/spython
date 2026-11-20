//! The iterators of the prelude and the builtins that make one.

use indoc::indoc;

use super::same_as_cpython;

#[test]
fn enumerate_counts_the_items_of_any_iterable() {
    same_as_cpython(
        "enumerate_counts_the_items_of_any_iterable",
        indoc! {"
            nomes = ['ana', 'bia']
            for i, nome in enumerate(nomes):
                print(i, nome)
            for i, c in enumerate('xy', 1):
                print(i, c)
            for i, x in enumerate((1, 'a', None), start=-2):
                print(i, x)
            t: tuple[float, ...] = (0.5, 1.5)
            for i, x in enumerate(t):
                print(i, x)
            idades = {'ana': 3, 'bia': 5}
            for i, nome in enumerate(idades):
                print(i, nome)
            for i, nome in enumerate(idades.keys()):
                print(i, nome)
            for i, idade in enumerate(idades.values(), 10):
                print(i, idade)
            for i, (nome, idade) in enumerate(idades.items()):
                print(i, nome, idade)
            for i, x in enumerate({7}):
                print(i, x)
            for i, (j, c) in enumerate(enumerate('ab', 5)):
                print(i, j, c)
            print([i * x for i, x in enumerate([3, 4])])
            for par in enumerate('ab'):
                print(par)
            vazia: list[int] = []
            for i, x in enumerate(vazia):
                print(i, x)
            else:
                print('vazio')
        "},
    );
}

/// An `enumerate` over a `list` and one over the keys of a `dict` of the
/// same type hold iterators of two classes, and `next` finds the method of
/// each one.
#[test]
fn enumerate_holds_an_iterator_of_any_class() {
    same_as_cpython(
        "enumerate_holds_an_iterator_of_any_class",
        indoc! {"
            def mostra(e: enumerate[str]) -> None:
                for i, s in e:
                    print(i, s)


            mostra(enumerate(['a', 'b']))
            mostra(enumerate({'c': 1, 'd': 2}))
            mostra(enumerate('ef'))
            e = enumerate([1, 2])
            for i, x in e:
                print(i, x)
            for i, x in e:
                print('de novo', i, x)
        "},
    );
}

/// The iterator of a `list` reads the length at each item, as the one of
/// CPython does, and a change of the size of a `dict` raises.
#[test]
fn enumerate_sees_a_change_of_its_iterable() {
    same_as_cpython(
        "enumerate_sees_a_change_of_its_iterable",
        indoc! {"
            xs = [1]
            for i, x in enumerate(xs):
                if x < 4:
                    xs.append(x + 1)
                print(i, x)
            d = {'a': 1}
            for i, k in enumerate(d):
                d[k + '!'] = i
        "},
    );
}
