//! The lists.

use indoc::{formatdoc, indoc};

use super::{run, same_as_cpython, stops_with_limit, succeeds_as_cpython, unsupported};

#[test]
fn a_list_has_a_length_an_identity_and_a_truth() {
    same_as_cpython(
        "a_list_has_a_length_an_identity_and_a_truth",
        indoc! {"
            def size(xs: list[int]) -> int:
                return len(xs)


            def empty() -> list[str]:
                return []


            xs = [1, 2, 3]
            ys: list[int] = []
            zs: list[bool] = [True, False]
            ws: list[list[int]] = [[1, 0], [0, 1], []]
            ss = ['a', 'b']
            fs = [1.5]
            print(len(xs), len(ys), len(zs), len(ws), len(ss), len(fs), len(empty()))
            print(xs is xs, xs is ys, xs is not ys, bool(xs), bool(ys), not ys, size([4]))
            if xs and not ys:
                print('xs')
            def pick(i: int) -> list[int] | None:
                if i == 0:
                    return None
                return xs if i == 1 else ys
            print(pick(0) is None, bool(pick(0)), bool(pick(1)), bool(pick(2)), pick(1) is xs)
            print(len(xs or ys))
        "},
    );
}

#[test]
fn a_literal_evaluates_its_items_in_order() {
    same_as_cpython(
        "a_literal_evaluates_its_items_in_order",
        indoc! {"
            def item(n: int) -> int:
                print(n)
                return n


            short = [item(1), item(2), item(3)]
            print(len(short))
        "},
    );
}

#[test]
fn a_literal_of_many_items_sets_each_item() {
    let items: Vec<String> = (0..70).map(|i| i.to_string()).collect();
    let items = items.join(", ");
    let source = formatdoc! {"
        def item(n: int) -> int:
            print(n)
            return n


        xs = [{items}, item(70)]
        print(len(xs))
    "};
    same_as_cpython("a_literal_of_many_items_sets_each_item", &source);
}

#[test]
fn what_a_list_lacks_yet_is_unsupported() {
    assert_eq!(
        unsupported("xs: list[None] = [None]\n"),
        "a list of this type: list[None]"
    );
}

#[test]
fn append_adds_an_item_at_the_end() {
    same_as_cpython(
        "append_adds_an_item_at_the_end",
        indoc! {"
            def fill(xs: list[int], n: int) -> None:
                i = 0
                while i < n:
                    xs.append(i)
                    i += 1


            xs: list[int] = []
            fill(xs, 1000)
            print(len(xs), xs.append(5), len(xs))
            ys = [1, 2]
            zs = ys
            zs.append(3)
            print(len(ys), ys is zs)
            ss: list[str] = []
            ss.append('a')
            fs = [1.5]
            fs.append(2.5)
            ws: list[list[int]] = []
            ws.append(xs)
            ws.append([])
            bs = [True]
            bs.append(False)
            us: list[int | None] = []
            us.append(None)
            us.append(7)
            print(len(ss), len(fs), len(ws), len(bs), len(us))
        "},
    );
}

#[test]
fn print_repr_and_str_write_a_list_as_python() {
    same_as_cpython(
        "print_repr_and_str_write_a_list_as_python",
        indoc! {r#"
            from dataclasses import dataclass
            from enum import Enum


            class Cor(Enum):
                AZUL = 1
                VERDE = 2


            @dataclass
            class P:
                x: int
                s: str | None


            xs = [1, -2, 1073741823]
            empty: list[int] = []
            nested: list[list[int]] = [[]]
            print(xs, empty, [[1, 0], [0, 1]], nested)
            print(['a', "it's", 'say "hi"', '\n'], [1.5, -0.0, 1e16], [True, False])
            print([Cor.AZUL, Cor.VERDE], [P(1, None), P(2, 'b')])
            print(repr(xs), str(xs), f'{xs} {xs!r}', len(repr(empty)))
            n: list[str] | None = None
            print(n, repr(n))
            n = ['x']
            print(n, repr(n), str(n), f'{n}')
            def maybe(b: bool) -> list[int] | None:
                return [1] if b else None
            print(maybe(True), maybe(False), repr(maybe(True)), repr(maybe(False)), str(maybe(True)))
            ws: list[list[str]] = [['a'], []]
            ws.append(['b', 'c'])
            print(ws)
        "#},
    );
}

#[test]
fn join_puts_the_str_between_the_items() {
    same_as_cpython(
        "join_puts_the_str_between_the_items",
        indoc! {"
            empty: list[str] = []
            print(repr(', '.join(['a', 'b', 'c'])), repr(''.join(['x', 'y'])), repr('-'.join(['z'])))
            print(repr('ab'.join(empty)), repr('-'.join(['', ''])), 'ç'.join(['ã', 'õ']))
        "},
    );
}

#[test]
fn join_takes_the_strs_of_any_iterable() {
    same_as_cpython(
        "join_takes_the_strs_of_any_iterable",
        indoc! {"
            def name(n: int) -> str:
                print('name', n)
                return str(n)

            d = {'k': 1, 'j': 2}
            empty: tuple[str, ...] = ()
            print(','.join(map(name, [1, 2])))
            print('-'.join(('a', 'b', 'c')), repr('.'.join(empty)), ''.join('xyz'))
            print('/'.join(d), '/'.join(d.keys()), ' '.join(reversed(['p', 'q'])))
            print(' '.join(frozenset(['z'])), '+'.join(sorted({'b', 'a'})))
            print(', '.join(name(x) for x in range(3)))
        "},
    );
}

/// The first argument of `str.join` is the separator, which stays a `str`.
#[test]
fn join_through_str_takes_the_separator_first() {
    same_as_cpython(
        "join_through_str_takes_the_separator_first",
        indoc! {r#"
            sep = "+"
            print(str.join("-", ["a", "b"]))
            print(str.join(sep, ("1", "2")), str.join(sep, "abc"))
            print(str.join(", ", (c for c in "xyz")))
        "#},
    );
}

#[test]
fn print_writes_the_arguments_before_a_list_whose_repr_raises() {
    same_as_cpython(
        "print_writes_the_arguments_before_a_list_whose_repr_raises",
        indoc! {"
            from dataclasses import dataclass


            @dataclass
            class N:
                n: 'N | None'


            deep: N | None = None
            i = 0
            while i < 1100:
                deep = N(deep)
                i += 1
            ns: list[N | None] = [deep]
            print(1, 'a', ns)
        "},
    );
}

#[test]
fn an_index_reads_an_item_from_the_start_or_from_the_end() {
    same_as_cpython(
        "an_index_reads_an_item_from_the_start_or_from_the_end",
        indoc! {"
            def at(xs: list[int], i: int) -> int:
                return xs[i]


            def show(n: int) -> int:
                print('index', n)
                return n


            xs = [10, 20, 30]
            print(xs[0], xs[2], xs[-1], xs[-3], at(xs, 1), xs[show(1)])
            ws: list[list[int]] = [[1, 2], [3]]
            print(ws[0][1], ws[-1][0], ws[1], len(ws[0]))
            ss = ['a']
            print(ss[0] + 'b', [True][0], [1.5][0])
            ys: list[int | None] = [1, None]
            y = ys[0]
            if y is not None:
                print(y + 1)
            if ys[0] is not None:
                print(ys[0] + 2)
            print(ys[1] is None)
        "},
    );
}

#[test]
fn an_index_out_of_range_raises_index_error() {
    for (name, read) in [
        ("an_index_past_the_end_raises_index_error", "xs[3]"),
        ("an_index_before_the_start_raises_index_error", "xs[-4]"),
        ("an_index_of_an_inner_list_raises_index_error", "ws[0][2]"),
        ("an_index_of_an_empty_list_raises_index_error", "empty[0]"),
    ] {
        same_as_cpython(
            name,
            &formatdoc! {"
                xs = [10, 20, 30]
                ws: list[list[int]] = [[1, 2]]
                empty: list[str] = []
                print({read})
            "},
        );
    }
}

#[test]
fn an_assignment_to_an_index_sets_the_item() {
    same_as_cpython(
        "an_assignment_to_an_index_sets_the_item",
        indoc! {"
            def show(s: str, n: int) -> int:
                print(s)
                return n


            def lists(xs: list[int]) -> list[int]:
                print('list')
                return xs


            xs = [10, 20, 30]
            xs[0] = 1
            xs[-1] = 3
            ys = xs
            ys[1] = 2
            print(xs)
            lists(xs)[show('index', 1)] = show('value', 5)
            print(xs)
            ws: list[list[int]] = [[1, 2], [3]]
            ws[0][1] = 7
            ws[1] = []
            ss = ['a', 'b']
            ss[1] = 'c'
            us: list[int | None] = [1, None]
            us[0] = None
            us[1] = 4
            print(ws, ss, us)
        "},
    );
}

#[test]
fn an_assignment_out_of_range_raises_index_error() {
    for (name, target) in [
        ("an_assignment_past_the_end_raises_index_error", "xs[3]"),
        (
            "an_assignment_before_the_start_raises_index_error",
            "xs[-4]",
        ),
        (
            "an_assignment_to_an_inner_list_raises_index_error",
            "ws[0][2]",
        ),
    ] {
        same_as_cpython(
            name,
            &formatdoc! {"
                xs = [10, 20, 30]
                ws: list[list[int]] = [[1, 2]]
                {target} = 5
            "},
        );
    }
}

#[test]
fn an_item_of_a_dict_that_a_call_assigns_after_the_test_stops() {
    let output = run(
        "an_item_of_a_dict_that_a_call_assigns_after_the_test_stops",
        indoc! {"
            def clear(d: dict[str, int | None]) -> None:
                d['k'] = None


            d: dict[str, int | None] = {'k': 1}
            if d['k'] is not None:
                clear(d)
                print(d['k'] + 1)
        "},
    );
    stops_with_limit(
        &output,
        "",
        indoc! {"
        \", line 8, in <module>
            print(d['k'] + 1)
                  ~^^^^^
    "},
        "the item changed after the test that narrowed its type",
    );
}

#[test]
fn an_augmented_item_of_a_dict_that_a_call_assigns_after_the_test_stops() {
    let output = run(
        "an_augmented_item_of_a_dict_that_a_call_assigns_after_the_test_stops",
        indoc! {"
            def clear(d: dict[str, int | None]) -> None:
                d['k'] = None


            d: dict[str, int | None] = {'k': 1}
            if d['k'] is not None:
                clear(d)
                d['k'] += 1
                print(d)
        "},
    );
    stops_with_limit(
        &output,
        "",
        "",
        "the item changed after the test that narrowed its type",
    );
}

#[test]
fn an_item_of_a_union_that_a_call_assigns_after_the_test_stops() {
    let output = run(
        "an_item_of_a_union_that_a_call_assigns_after_the_test_stops",
        indoc! {"
            def clear(xs: list[int | None]) -> None:
                xs[0] = None


            xs: list[int | None] = [1]
            if xs[0] is not None:
                clear(xs)
                print(xs[0] + 1)
        "},
    );
    stops_with_limit(
        &output,
        "",
        indoc! {"
        \", line 8, in <module>
            print(xs[0] + 1)
                  ~~^^^
    "},
        "the item changed after the test that narrowed its type",
    );
}

#[test]
fn equal_lists_have_equal_items_in_the_same_order() {
    same_as_cpython(
        "equal_lists_have_equal_items_in_the_same_order",
        indoc! {"
            from dataclasses import dataclass
            from enum import Enum


            class Cor(Enum):
                AZUL = 1
                VERDE = 2


            @dataclass
            class P:
                x: int
                s: str | None


            def pick(b: bool) -> list[int] | None:
                return [1, 2] if b else None


            xs = [1, 2, 3]
            ys = xs
            empty: list[int] = []
            other: list[int] = []
            print(xs == [1, 2, 3], xs != [1, 2, 3], xs == [1, 2], xs == [3, 2, 1], xs == ys, xs != ys)
            print(empty == other, empty == xs, xs == empty)
            ws: list[list[int]] = [[1], []]
            print(ws == [[1], other], [[1], [2]] == [[1], [3]], ['a', 'b'] == ['a', 'b'], ['a'] == ['b'])
            print([True] == [True], [True] == [False], [1.5, -0.0] == [1.5, 0.0], [0.1 + 0.2] == [0.3])
            print([Cor.AZUL] == [Cor.AZUL], [Cor.AZUL] == [Cor.VERDE])
            print([P(1, None)] == [P(1, None)], [P(1, 'a')] == [P(1, 'b')])
            ns: list[int | None] = [1, None]
            ms: list[int | None] = [1, None]
            rs: list[int | None] = [None, 1]
            print(ns == ms, ns == rs)
            ss: list[str | None] = ['a', None]
            ts: list[str | None] = ['a', None]
            us: list[str | None] = [None, 'a']
            print(ss == ts, ss == us)
            ps: list[P | None] = [None, P(2, None)]
            qs: list[P | None] = [None, P(2, None)]
            os: list[P | None] = [P(2, None), None]
            print(ps == qs, ps == os)
            print(pick(True) == [1, 2], pick(False) == [1, 2], [2, 1] != pick(True))
            print(pick(False) == pick(False), pick(True) == pick(True), [1, 2] == pick(True))
        "},
    );
}

#[test]
fn an_equality_of_items_that_empties_the_lists_leaves_the_lengths_to_decide() {
    same_as_cpython(
        "an_equality_of_items_that_empties_the_lists_leaves_the_lengths_to_decide",
        indoc! {"
            class X:
                xs: list['X']
                ys: list['X']

                def __init__(self, xs: list['X'], ys: list['X']) -> None:
                    self.xs = xs
                    self.ys = ys

                def __eq__(self, other: object) -> bool:
                    self.xs.clear()
                    self.ys.clear()
                    return False


            a: list[X] = []
            b: list[X] = []
            a.append(X(a, b))
            b.append(X(a, b))
            print(a == b, a != b)
            a.append(X(a, b))
            b.append(X(a, b))
            print(a != b)
        "},
    );
}

#[test]
fn lists_compare_by_their_first_items_that_differ() {
    same_as_cpython(
        "lists_compare_by_their_first_items_that_differ",
        indoc! {"
            class P:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __lt__(self, other: 'P') -> bool:
                    print('lt', self.n, other.n)
                    return self.n < other.n


            def words(a: str, b: str) -> bool:
                return a.split() < b.split()


            print([1, 2] < [1, 3], [1, 2] <= [1, 2], [1, 2] > [1], [2] > [1, 5], [1] >= [1, 0])
            print([1.5] < [1.5, 0.0], ['b'] < ['a', 'z'], [True] > [False])
            print([[1, 2], [3]] < [[1, 2], [4]], [[1]] >= [[1], [2]], [1] < [2] < [3])
            print(words('a b', 'a c'), words('b', 'a c'))
            ps = [P(1), P(2)]
            qs = [ps[0], P(3)]
            print(ps < qs, ps > qs, [P(5)] > [P(4)], ps < ps[:1])
            m = [[3, 1], [1, 2], [1]]
            m.sort()
            print(m, sorted([['b'], ['a', 'c']]), max([[1], [0, 9]]), min([[2], [1, 7]]))
        "},
    );
}

#[test]
fn sorted_of_a_union_without_an_order_raises_type_error() {
    same_as_cpython(
        "sorted_of_a_union_without_an_order_raises_type_error",
        indoc! {"
            ys: list[int | str] = [2, 1]
            print(sorted(ys), max(ys))
            xs: list[int | str] = [1, 'a']
            print(sorted(xs))
        "},
    );
}

#[test]
fn lists_of_a_union_compare_their_items_by_class() {
    same_as_cpython(
        "lists_of_a_union_compare_their_items_by_class",
        indoc! {"
            xs: list[int | str] = [1, 'a']
            ys: list[int | str] = [1, 'b']
            zs: list[int | str] = [1, 2]
            print(xs < ys, xs >= ys, zs < zs[:1], max([xs, ys]))
            print(xs < zs)
        "},
    );
}

#[test]
fn an_order_of_lists_of_items_without_the_order_raises() {
    same_as_cpython(
        "an_order_of_lists_of_items_without_the_order_raises",
        indoc! {"
            class P:
                def __lt__(self, other: 'P') -> bool:
                    return True


            p = P()
            print([p] <= [p], [p] < [p, p])
            b = [P()] <= [P()]
        "},
    );
}

#[test]
fn a_list_of_int_takes_items_of_bool() {
    same_as_cpython(
        "a_list_of_int_takes_items_of_bool",
        indoc! {"
            xs = [1, 2]
            xs[0:] = [True]
            print(xs, xs[0] + 1)
            ys = [1]
            ys.extend([True, False])
            print(ys, sum(ys))
        "},
    );
}

/// Two lists of two types are equal when their items are, as `[1]` and
/// `[1.0]`, and an object or a union may hold a list of any type.
#[test]
fn lists_of_two_types_compare_their_items() {
    same_as_cpython(
        "lists_of_two_types_compare_their_items",
        indoc! {"
            def same(x: object, y: object) -> bool:
                return x == y


            xs: list[int | None] = [1]
            empty: list[str] = []
            nothing: list[int] = []
            print([1] == [True], xs == [1], [1] == xs, [1, 2] != [1.0, 2.0])
            print(empty == nothing, [[1], [2]] == [[1.0], [2.0]], ['1'] == [1])
            print(same([1], [1.0]), same([1, 2], [1.0, 2.5]), same([1], [1, 2]))
            print(same([[1.5]], [[1.5]]), same(['a'], ['a']), same([1], 'a'))
        "},
    );
}

#[test]
fn pop_insert_and_extend_change_the_list_in_place() {
    same_as_cpython(
        "pop_insert_and_extend_change_the_list_in_place",
        indoc! {"
            xs = [1, 2, 3, 4, 5]
            print(xs.pop(), xs, xs.pop(0), xs, xs.pop(-2), xs, xs.pop(1), xs)
            ys = xs
            print(ys.pop(), xs, len(xs))
            for i in [0, -1, 10, -10, 1, 2]:
                xs.insert(i, i)
                print(xs)
            empty: list[str] = []
            empty.insert(5, 'a')
            empty.insert(-5, 'b')
            print(empty)
            zs: list[int] = []
            i = 0
            while i < 100:
                zs.insert(0, i)
                i += 1
            print(len(zs), zs[0], zs[-1], zs.pop(50))
            ws: list[int] = [1, 2]
            ws.extend([3, 4])
            ws.extend(ws)
            other: list[int] = []
            ws.extend(other)
            other.extend(ws)
            print(ws, other)
            bs = [True]
            bs.extend([False])
            bs.insert(0, False)
            print(bs, bs.pop())
            ls: list[list[int]] = [[1]]
            ls.extend([[2], []])
            print(ls.pop(), ls)
            vs = [1, 2, 3, 4]
            for v in vs:
                print(v, vs.pop())
            print(vs)
        "},
    );
}

#[test]
fn pop_and_remove_of_references_keep_the_other_items() {
    same_as_cpython(
        "pop_and_remove_of_references_keep_the_other_items",
        indoc! {"
            from dataclasses import dataclass


            @dataclass
            class P:
                x: int


            ss = ['a', 'b', 'c', 'd']
            print(ss.pop(), ss.pop(0), ss)
            ss.remove('b')
            ss.append('e')
            ss.insert(0, 'f')
            print(ss, len(ss))
            ps = [P(1), P(2), P(3)]
            print(ps.pop(1), ps)
            ps.remove(P(1))
            ps.append(P(4))
            print(ps, ps.pop(), ps.pop(), ps)
            ls = [[1], [2], [3]]
            ls.remove([2])
            print(ls.pop(), ls)
            us: list[int | str] = [1, 'a', 2]
            us.remove('a')
            print(us.pop(), us)
        "},
    );
}

#[test]
fn pop_of_an_empty_list_or_out_of_range_raises_index_error() {
    for (name, source) in [
        (
            "pop_of_an_empty_list_raises_index_error",
            indoc! {"
                xs: list[int] = []
                xs.pop()
            "},
        ),
        (
            "pop_of_an_empty_list_with_an_index_raises_index_error",
            indoc! {"
                xs: list[int] = []
                print(xs.pop(5))
            "},
        ),
        (
            "pop_past_the_end_raises_index_error",
            indoc! {"
                xs = [1]
                xs.pop(1)
            "},
        ),
        (
            "pop_before_the_start_raises_index_error",
            indoc! {"
                xs = [1, 2]
                xs.pop(-3)
            "},
        ),
    ] {
        same_as_cpython(name, source);
    }
}

#[test]
fn in_index_count_and_remove_look_for_an_equal_item() {
    same_as_cpython(
        "in_index_count_and_remove_look_for_an_equal_item",
        indoc! {"
            from dataclasses import dataclass


            @dataclass
            class P:
                x: int
                y: int


            def show(s: str, n: int) -> int:
                print(s)
                return n


            def lista(xs: list[int]) -> list[int]:
                print('lista')
                return xs


            xs = [1, 2, 3, 2, 1]
            print(2 in xs, 5 in xs, 5 not in xs, 2 not in xs, show('x', 3) in lista(xs))
            print(xs.index(2), xs.index(1, 1), xs.index(2, -2), xs.index(2, 0, 2), xs.index(3, -10, 10))
            print(xs.count(1), xs.count(3), xs.count(7), [[1], [2], [1]].count([1]))
            xs.remove(2)
            print(xs)
            xs.remove(1)
            xs.remove(1)
            print(xs, 'a' in ['a', 'b'], 'c' in ['a'], [1] in [[0], [1]], True in [False])
            ps = [P(1, 2), P(3, 4)]
            print(P(3, 4) in ps, P(4, 3) in ps, ps.index(P(3, 4)), ps.count(P(1, 2)))
            ps.remove(P(1, 2))
            print(ps)
            ns: list[str | None] = ['a', None]
            print(None in ns, 'a' in ns, ns.index(None), ns.count('b'))
            empty: list[int] = []
            print(1 in empty, empty.count(1))
        "},
    );
}

#[test]
fn index_and_remove_of_a_missing_item_raise_value_error() {
    for (name, source) in [
        (
            "index_of_a_missing_item_raises_value_error",
            indoc! {"
                xs = [1]
                xs.index(9)
            "},
        ),
        (
            "index_of_a_missing_str_raises_value_error_with_its_repr",
            indoc! {"
                xs = ['a']
                print(xs.index('b'))
            "},
        ),
        (
            "index_of_an_item_out_of_the_range_raises_value_error",
            indoc! {"
                xs = [1, 2]
                xs.index(1, 1)
            "},
        ),
        (
            "remove_of_a_missing_item_raises_value_error",
            indoc! {"
                xs = [1]
                xs.remove(9)
            "},
        ),
    ] {
        same_as_cpython(name, source);
    }
}

/// The search goes on over the items that an `__eq__` puts in the list, up to
/// the `stop` of `index`, which may be after the end.
#[test]
fn a_search_sees_the_items_that_a_comparison_appends() {
    same_as_cpython(
        "a_search_sees_the_items_that_a_comparison_appends",
        indoc! {"
            from typing import Sequence


            class A:
                def __init__(self, n: int) -> None:
                    self.n = n

                def __eq__(self, other: object) -> bool:
                    if len(xs) < 3:
                        xs.append(A(len(xs) + 1))
                    return isinstance(other, A) and self.n == other.n


            def fresh() -> list[A]:
                xs.clear()
                xs.append(A(1))
                return xs


            def as_sequence() -> Sequence[A]:
                return fresh()


            def show(stop: int) -> None:
                try:
                    print(stop, fresh().index(A(3), 0, stop))
                except ValueError:
                    print(stop, 'no')
                try:
                    print(stop, as_sequence().index(A(3), 0, stop))
                except ValueError:
                    print(stop, 'no')


            xs: list[A] = []
            print(A(3) in fresh(), len(xs))
            print(A(4) in fresh(), len(xs))
            print(A(3) in as_sequence(), len(xs))
            print(fresh().index(A(3)), fresh().index(A(2), 0), as_sequence().index(A(3)))
            print(fresh().count(A(3)))
            fresh().remove(A(3))
            print([x.n for x in xs])
            for stop in [-5, -1, 0, 1, 2, 3, 100]:
                show(stop)
        "},
    );
}

/// The `__eq__` that finds the item of `remove` may leave the list shorter.
#[test]
fn remove_of_an_item_whose_eq_shortens_the_list() {
    succeeds_as_cpython(
        "remove_of_an_item_whose_eq_shortens_the_list",
        indoc! {"
            class A:
                def __init__(self, name: str, keep: int) -> None:
                    self.name = name
                    self.keep = keep

                def __eq__(self, other: object) -> bool:
                    while len(xs) > self.keep:
                        xs.pop()
                    return self.name == 'b'


            def show(keep: int) -> None:
                xs[:] = [A('a', 9), A('b', keep), A('c', 9), A('d', 9)]
                xs.remove(A('x', 9))
                print([x.name for x in xs])


            xs: list[A] = []
            for keep in range(5):
                show(keep)
        "},
    );
}

#[test]
fn clear_copy_and_reverse_of_a_list() {
    same_as_cpython(
        "clear_copy_and_reverse_of_a_list",
        indoc! {"
            xs = [1, 2, 3]
            ys = xs.copy()
            ys.append(4)
            print(xs, ys, xs is ys, xs == [1, 2, 3])
            xs.reverse()
            ys.reverse()
            print(xs, ys)
            ws: list[list[int]] = [[1], [2, 3]]
            vs = ws.copy()
            vs[0].append(5)
            print(ws, vs, ws[0] is vs[0])
            empty: list[str] = []
            print(empty.copy(), empty.copy() is empty, empty.reverse(), empty)
            zs = xs
            xs.clear()
            print(xs, zs, len(zs), xs.clear())
            xs.append(7)
            xs.extend([8, 9])
            print(zs)
            one = ['a']
            one.reverse()
            print(one)
        "},
    );
}

#[test]
fn plus_of_two_lists_gives_a_new_list() {
    same_as_cpython(
        "plus_of_two_lists_gives_a_new_list",
        indoc! {"
            def lista(s: str, xs: list[int]) -> list[int]:
                print(s)
                return xs


            xs = [1, 2]
            ys = xs + [3]
            empty: list[int] = []
            print(xs, ys, xs + empty, empty + xs, empty + empty, (xs + empty) is xs)
            zs = lista('a', xs) + lista('b', ys)
            zs.append(9)
            print(zs, xs, ys)
            ws: list[list[str]] = [['a']]
            vs = ws + ws
            vs[0].append('b')
            print(vs, ws, ['x'] + ['y', 'z'], [True] + [False])
            n = 0
            acc: list[int] = []
            while n < 5:
                acc = acc + [n]
                n += 1
            print(acc)
        "},
    );
}

#[test]
fn a_slice_of_a_list_is_a_new_list() {
    same_as_cpython(
        "a_slice_of_a_list_is_a_new_list",
        indoc! {"
            def show(n: int) -> int:
                print('bound', n)
                return n


            xs = [0, 1, 2, 3, 4, 5]
            print(xs[1:3], xs[:2], xs[4:], xs[:], xs[:] is xs, xs[-2:], xs[:-2], xs[-10:10], xs[4:2])
            print(xs[::2], xs[1::2], xs[::-1], xs[4:1:-1], xs[-1:-4:-2], xs[::10], xs[10::-3])
            print(xs[None:2], xs[1:None:None], xs[show(1):show(4):show(2)])
            ys = xs[1:4]
            ys[0] = 9
            print(xs, ys)
            ws: list[list[int]] = [[1], [2]]
            vs = ws[:1]
            vs[0].append(3)
            print(ws, vs)
            empty: list[str] = []
            print(empty[1:], empty[::-1], ['a', 'b'][1:], [True, False][::-1])
        "},
    );
}

#[test]
fn a_slice_of_a_list_with_a_step_of_zero_raises_value_error() {
    same_as_cpython(
        "a_slice_of_a_list_with_a_step_of_zero_raises_value_error",
        indoc! {"
            xs = [1, 2]
            k = len(xs) - 2
            print(xs[::k])
        "},
    );
}

#[test]
fn an_operator_with_assignment_updates_an_item() {
    same_as_cpython(
        "an_operator_with_assignment_updates_an_item",
        indoc! {"
            class Grid:
                cells: list[list[int]]

                def __init__(self) -> None:
                    self.cells = [[0, 0], [0, 0]]


            def f() -> None:
                xs = [1, 2, 3]
                xs[0] += 10
                xs[-1] *= 2
                xs[1] -= 5
                print(xs)
                fs = [1.5, 2.0]
                fs[0] += 1.0
                fs[1] /= 4.0
                print(fs)
                ss = ['a', 'b']
                ss[1] += 'c'
                print(ss)


            f()
            m = [[1, 2], [3, 4]]
            m[0][1] += 9
            m[1][0] //= 2
            print(m)
            g = Grid()
            g.cells[1][1] += 7
            g.cells[0] = [5, 5]
            g.cells[0][0] **= 2
            print(g.cells)
        "},
    );
}

#[test]
fn an_operator_with_assignment_on_an_item_runs_each_part_once_in_order() {
    same_as_cpython(
        "an_operator_with_assignment_on_an_item_runs_each_part_once_in_order",
        indoc! {"
            xs = [1, 2, 3]
            m = [[1, 2], [3, 4]]


            def seq() -> list[int]:
                print('seq')
                return xs


            def at(i: int) -> int:
                print('index', i)
                return i


            def value() -> int:
                print('value', xs)
                return 10


            seq()[at(1)] += value()
            m[at(0)][at(1)] += value()
            print(xs, m)
        "},
    );
}

#[test]
fn an_operator_with_assignment_on_an_item_out_of_range_raises() {
    same_as_cpython(
        "an_operator_with_assignment_on_an_item_out_of_range_raises",
        indoc! {"
            xs = [1, 2]
            xs[2] += 1
        "},
    );
}

#[test]
fn an_operator_with_assignment_on_an_item_of_objects_calls_their_methods() {
    same_as_cpython(
        "an_operator_with_assignment_on_an_item_of_objects_calls_their_methods",
        indoc! {"
            class Counter:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __iadd__(self, k: int) -> 'Counter':
                    print('iadd', self.n, k)
                    self.n += k
                    return self

                def __mul__(self, k: int) -> 'Counter':
                    return Counter(self.n * k)


            cs = [Counter(1), Counter(2)]
            first = cs[0]
            cs[0] += 5
            cs[1] *= 3
            print(cs[0] is first, cs[0].n, cs[1].n)
        "},
    );
}

#[test]
fn an_operator_with_assignment_changes_a_list_in_place() {
    same_as_cpython(
        "an_operator_with_assignment_changes_a_list_in_place",
        indoc! {"
            from dataclasses import dataclass


            @dataclass
            class P:
                xs: list[int]


            def f() -> None:
                xs = [1]
                ys = xs
                xs += [2, 3]
                xs += xs
                ys *= 2
                print(xs, ys, xs is ys)
                zs = ys
                zs *= 0
                zs += [4]
                print(ys)
                ws = ['a']
                ws *= 1
                print(ws)
                ws *= -1
                print(ws)


            f()
            m = [[1], [2]]
            first = m[0]
            m[0] += [3]
            m[1] *= 3
            print(m, first)
            p = P([1])
            q = p.xs
            p.xs += [2]
            print(p, q)
        "},
    );
}

/// `+=` and `extend` take the items of any iterable. A list goes in at once,
/// so a list takes its own items once.
#[test]
fn a_list_takes_the_items_of_any_iterable() {
    same_as_cpython(
        "a_list_takes_the_items_of_any_iterable",
        indoc! {"
            from enum import Enum, StrEnum
            from typing import Iterable, NamedTuple


            class P(NamedTuple):
                x: int
                y: int


            class Cor(Enum):
                A = 1
                B = 2


            class S(StrEnum):
                A = 'xy'


            def double(x: int) -> int:
                return x * 2


            def put(xs: list[int], ys: Iterable[int]) -> None:
                xs += ys
                xs.extend(ys)
                print(xs)


            def either(xs: list[int], ys: list[int] | range | set[int]) -> None:
                xs += ys
                xs.extend(ys)
                print(xs)


            def more(t: tuple[int, ...]) -> list[int]:
                xs = [0]
                xs += t
                xs.extend(t)
                return xs


            xs = [9]
            ys = xs
            xs += range(3)
            xs.extend(range(2))
            xs += map(double, [3, 4])
            xs += (5, 6)
            xs.extend(())
            xs += ()
            xs += P(7, 8)
            xs += {1}
            xs.extend(frozenset([2]))
            xs += reversed(xs)
            list.extend(xs, range(2))
            print(xs, ys is xs, more((4, 5)))
            d = {'a': 1, 'b': 2}
            names = ['z']
            names += d
            names += 'cd'
            names.extend(d.keys())
            names.extend(S.A)
            print(names)
            pairs = [('z', 0)]
            pairs += d.items()
            pairs.extend(zip('ab', [1, 2]))
            print(pairs)
            floats: list[float] = [0.5]
            floats += range(2)
            floats.extend((2, 3.5))
            print(floats)
            mixed: list[int | str] = []
            mixed += (2, 'a')
            print(mixed)
            colors: list[Cor] = []
            colors += Cor
            print(colors)
            m = [[1], [2]]
            m[0] += range(2)
            m[1][1:] += (5,)
            print(m)
            same = [1, 2]
            put(same, same)
            put([1], (2, 3))
            put([1], iter([2]))
            put([1], {3: 4})
            either(same, same)
            either([1], {3})
            either([1], range(2))
        "},
    );
}

/// An iterator of the program sees each item in the list as it comes, and
/// an exception leaves the items before it.
#[test]
fn a_list_takes_the_items_one_by_one() {
    same_as_cpython(
        "a_list_takes_the_items_one_by_one",
        indoc! {"
            from typing import Iterator

            log: list[int] = []


            class C:
                def __init__(self, n: int) -> None:
                    self.n = n

                def __iter__(self) -> 'C':
                    print('iter')
                    return self

                def __len__(self) -> int:
                    print('len')
                    return 3

                def __next__(self) -> int:
                    print('next', log)
                    if self.n == 0:
                        raise StopIteration
                    self.n -= 1
                    return self.n


            log += C(2)
            print(log)
            log.extend(C(2))
            print(log)


            def inverse(x: int) -> int:
                return 1 // x


            xs = [9]
            try:
                xs += map(inverse, [1, 0, 2])
            except ZeroDivisionError as e:
                print(e, xs)
            try:
                xs.extend(map(inverse, [1, 0, 2]))
            except ZeroDivisionError as e:
                print(e, xs)
            if xs:    xs += map(inverse, [0]); print(1)
        "},
    );
}

/// The `__radd__` of an object comes before the items of the object, which
/// the list takes after a `NotImplemented`.
#[test]
fn radd_comes_before_the_items_of_an_iterable() {
    same_as_cpython(
        "radd_comes_before_the_items_of_an_iterable",
        indoc! {"
            from typing import Iterator, Iterable, Protocol


            class C:
                def __iter__(self) -> Iterator[int]:
                    return iter([5, 6])

                def __radd__(self, o: list[int]) -> list[int]:
                    if len(o) > 1:
                        return NotImplemented
                    return [7]


            def f(c: Iterable[int]) -> None:
                xs = [9]
                ys = xs
                xs += c
                print(xs, ys)
                xs += [1]
                ys = xs
                xs += c
                print(xs, ys)


            f(C())
            f([8])
            f(range(2))


            class D:
                def __iter__(self) -> Iterator[int]:
                    return iter([3])


            class E(D):
                def __radd__(self, o: object) -> list[int]:
                    return [7]


            class V(D):
                def __radd__(self, o: float) -> float:
                    return o


            def g(d: D) -> None:
                xs = [9]
                xs += d
                print(xs)


            g(D())
            g(E())
            print(1 + V())
        "},
    );
}

/// The static type of the operand has no `__iter__`, which a subclass of it
/// has, and CPython takes the items after the `NotImplemented`.
#[test]
fn a_list_of_a_protocol_and_an_object_with_iter_in_a_subclass_stop() {
    let output = run(
        "a_list_of_a_protocol_and_an_object_with_iter_in_a_subclass_stop",
        indoc! {"
            from typing import Iterator, Protocol


            class HasLen(Protocol):
                def __len__(self) -> int: ...


            class A:
                def __radd__(self, other: HasLen) -> HasLen:
                    return NotImplemented


            class B(A):
                def __iter__(self) -> Iterator[int]:
                    return iter([1])


            def f(p: HasLen, a: A) -> None:
                p += a
                print(len(p))


            f([1], B())
        "},
    );
    stops_with_limit(
        &output,
        "",
        "",
        "the wasmgc backend does not support += of a list and an object of a type without __iter__",
    );
}

#[test]
fn a_list_times_an_int_repeats_its_items() {
    same_as_cpython(
        "a_list_times_an_int_repeats_its_items",
        indoc! {"
            print([0] * 3, 3 * [1, 2], [1, 2] * 0, [1] * -2, [2.5] * 1)
            print([1, 2, 3] * 7)
            n = 4
            row = [[0] * 2 for _ in range(2)]
            row[0][1] = 5
            shared = [[0] * 2] * 2
            shared[0][0] = 7
            empty: list[str] = []
            print(row, shared, empty * n, n * ['ab', 'c'])
        "},
    );
}

#[test]
fn plus_of_lists_of_two_types_gives_a_list_of_both() {
    same_as_cpython(
        "plus_of_lists_of_two_types_gives_a_list_of_both",
        indoc! {"
            class P:
                def __repr__(self) -> str:
                    return 'P'


            class Q:
                def __repr__(self) -> str:
                    return 'Q'


            a = [1, 2]
            b = [True]
            c = a + b
            d = b + a
            e: list[int | bool] = [1, 2, True]
            print(c, d, c == d, c == e, len(c))
            c.append(False)
            print(c, c[2], c.count(1), 1 in d)
            print([1.5] + [2], [1] + ['a'], [P()] + [Q(), Q()], [[1]] + [['a']])
            n: list[int | None] = [None, 1]
            print(n + [2.5], [2.5] + n)
            f = lambda: a + b
            print(f(), [x + [False] for x in [[1], [2]]])
        "},
    );
}

#[test]
fn an_assignment_to_a_slice_puts_the_items_in_place_of_the_slice() {
    same_as_cpython(
        "an_assignment_to_a_slice_puts_the_items_in_place_of_the_slice",
        indoc! {"
            def at(i: int) -> int:
                print('at', i)
                return i


            def items(ys: list[int]) -> list[int]:
                print('items', ys)
                return ys


            empty: list[int] = []
            xs = [1, 2, 3]
            xs[1:] = [9]
            print(xs)
            xs[:0] = [7, 8]
            xs[10:] = [5]
            xs[-2:-1] = empty
            print(xs)
            xs[3:1] = [0]
            print(xs)
            xs[:] = xs
            xs[1:3] = xs
            print(xs)
            xs[::2] = [-1, -2, -3, -4]
            print(xs)
            xs[::-1] = xs
            print(xs)
            xs[1:None:1] = [4]
            print(xs)
            xs[at(0):at(1)] = items([6, 6])
            print(xs)
            big = [0, 1, 2]
            big[1:2] = [10] * 100
            print(len(big), big[:4], big[-3:])
            big[5:] = empty
            print(big)
        "},
    );
}

#[test]
fn an_assignment_to_an_extended_slice_of_another_size_raises_value_error() {
    same_as_cpython(
        "an_assignment_to_an_extended_slice_of_another_size_raises_value_error",
        indoc! {"
            xs = [1, 2, 3]
            xs[::-1] = [4, 5, 6]
            print(xs)
            xs[::2] = [5]
        "},
    );
}

#[test]
fn an_assignment_to_a_slice_with_a_step_of_zero_raises_value_error() {
    same_as_cpython(
        "an_assignment_to_a_slice_with_a_step_of_zero_raises_value_error",
        indoc! {"
            xs = [1, 2, 3]
            k = 0
            xs[::k] = [5]
        "},
    );
}

#[test]
fn an_assignment_to_a_slice_of_another_type_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            xs = ['a']
            xs[0:] = 'bc'
        "}),
        "an assignment to a slice of a value of this type: list[str]"
    );
}

#[test]
fn an_operator_with_assignment_on_a_slice_assigns_the_new_slice() {
    same_as_cpython(
        "an_operator_with_assignment_on_a_slice_assigns_the_new_slice",
        indoc! {"
            def at(i: int) -> int:
                print('at', i)
                return i


            def more() -> list[int]:
                print('more')
                return [9]


            xs = [1, 2, 3]
            xs[1:] += [4]
            print(xs)
            xs[:2] *= 2
            print(xs)
            xs[at(1):at(3)] += more()
            print(xs)
            xs[::2] *= 1
            print(xs)
            ys = xs
            xs[:] += xs
            print(ys)
            xs[::2] += [0]
        "},
    );
}

#[test]
fn an_empty_list_takes_its_type_from_the_list_it_goes_in() {
    same_as_cpython(
        "an_empty_list_takes_its_type_from_the_list_it_goes_in",
        indoc! {"
            def cut(ys: list[str]) -> None:
                ys[1:] = []


            xs = [1, 2, 3, 4]
            xs[1:3] = []
            m = [[1], [2]]
            m[0] = []
            m.append([])
            d = {'a': [1]}
            d['b'] = []
            ws = ['a', 'b']
            cut(ws)
            print(xs, m, d, ws)
        "},
    );
}

/// A list inside its own `repr` writes `[...]`, through another list, a
/// tuple or a `dict` too, and an empty list writes `[]` even there.
#[test]
fn a_list_inside_its_own_repr_writes_dots() {
    same_as_cpython(
        "a_list_inside_its_own_repr_writes_dots",
        indoc! {"
            xs: list[object] = [1]
            xs.append(xs)
            print(xs, len(xs))
            ys: list[object] = [2]
            zs: list[object] = [ys]
            ys.append(zs)
            print(ys, zs)
            dentro: list[object] = []
            t = (dentro, 'fim')
            dentro.append(t)
            print(dentro, t)
            d: dict[str, object] = {}
            ws: list[object] = [d]
            d['ws'] = ws
            print(ws, d)
            nada: list[int] = []
            vazia: list[object] = [nada]
            vazia.append(vazia)
            print(vazia, str(xs))
        "},
    );
}

#[test]
fn a_union_of_int_and_bool_is_an_index_of_an_assignment() {
    same_as_cpython(
        "a_union_of_int_and_bool_is_an_index_of_an_assignment",
        indoc! {"
            def put(xs: list[str], i: int | bool) -> None:
                xs[i] = 'x'
                xs.insert(i, 'y')
                print(xs, xs.pop(i))


            put(['a', 'b', 'c'], True)
            put(['a', 'b', 'c'], 2)
        "},
    );
}

#[test]
fn a_list_of_a_union_compares_items_of_any_class() {
    same_as_cpython(
        "a_list_of_a_union_compares_items_of_any_class",
        indoc! {"
            from dataclasses import dataclass


            @dataclass
            class A:
                x: int


            @dataclass
            class B:
                y: str


            class C:
                z: int

                def __init__(self, z: int) -> None:
                    self.z = z

                def __eq__(self, other: object) -> bool:
                    return isinstance(other, C) and other.z % 10 == self.z % 10


            xs: list[A | int] = [A(1), 2]
            ys: list[B | int] = [B('a'), 3]
            zs: list[C | str] = [C(15), 'c']
            print(A(1) in xs, A(2) in xs, 2 in xs, B('a') in ys, B('b') in ys)
            print(C(5) in zs, C(6) in zs, 'c' in zs)
            print(xs.index(A(1)), ys.count(B('a')), zs.index(C(25)))


            def later() -> None:
                ws: list[object] = [(1, 'a'), [1], {2: 3}, A(1), C(7)]
                print((1, 'a') in ws, [1] in ws, {2: 3} in ws, A(1) in ws, C(17) in ws)
                print(ws.index([1]), ws.count((1, 'b')))


            later()
        "},
    );
}

#[test]
fn list_makes_a_new_list_of_any_iterable() {
    same_as_cpython(
        "list_makes_a_new_list_of_any_iterable",
        indoc! {"
            d = {1: 'a', 2: 'b'}
            print(list(d), list(d.keys()), list(d.values()), list(d.items()))
            print(list(range(3)), list(range(2, 8, 2)))
            print(list({3}), list(frozenset([4])))
            print(list((1, 2)), list((1, 'a')), list('ab'))
            xs = [5]
            ys = list(xs)
            ys.append(6)
            print(xs, ys, xs is ys)
            vazia: list[int] = list()
            print(vazia)
            print(list(x * 2 for x in xs))
            print(list(enumerate('ab')), list(zip([1], 'a')))
            print(list(reversed([1, 2])), list(filter(None, [0, 1])))
            IntList = list[int]
            print(IntList(xs), IntList())
        "},
    );
}

#[test]
fn list_takes_each_type_of_a_union_apart() {
    same_as_cpython(
        "list_takes_each_type_of_a_union_apart",
        indoc! {"
            def f(x: list[int] | range) -> list[int]:
                return list(x)

            print(f([1]), f(range(2)))
        "},
    );
}

#[test]
fn sorted_sorts_the_items_of_any_iterable() {
    same_as_cpython(
        "sorted_sorts_the_items_of_any_iterable",
        indoc! {"
            d = {2: 'b', 1: 'a'}
            print(sorted(d), sorted(d.keys()), sorted(d.values()), sorted(d.items()))
            print(sorted(range(3), reverse=True), sorted('cab'), sorted((3, 1)))
            print(sorted({3, 1}), sorted(frozenset([2, 1])))
            print(sorted(enumerate('ba'), key=lambda p: p[1]))

            def chave(x: int) -> int:
                print('chave', x)
                return -x

            def inverte() -> bool:
                print('inverte')
                return False

            def mostra(x: int) -> int:
                print('mostra', x)
                return x

            print(sorted(map(mostra, [1, 2]), key=chave, reverse=inverte()))

            def f(x: list[int] | range) -> list[int]:
                return sorted(x)

            print(f([2, 1]), f(range(2)))
        "},
    );
}

/// CPython copies the `frozenset` of a display of constants into a new
/// `set` for an argument, and the copy has a table of another size.
#[test]
fn a_display_of_a_set_in_a_call_has_the_order_of_cpython() {
    same_as_cpython(
        "a_display_of_a_set_in_a_call_has_the_order_of_cpython",
        indoc! {"
            print(list({8, 16, 24, 0, 32, 1, 9, 40, 48, 56, 64, 72, 80, 88, 96, 104, 112, 120}))
            print(tuple({8, 16, 24, 0, 32, 1, 9, 40, 48, 56, 64, 72, 80, 88, 96, 104, 112, 120}))
            print(sorted({8, 16, 24, 0, 32, 1, 9, 40, 48, 56, 64, 72, 80, 88, 96, 104}, key=lambda x: x % 3))
            print(set({8, 16, 24, 0, 32, 1, 9, 40, 48, 56, 64, 72, 80, 88, 96, 104, 112, 120}))
            print([x for x in {8, 16, 24, 0, 32, 1, 9, 40, 48, 56, 64, 72, 80, 88, 96, 104, 112, 120}])
            print(list(enumerate({8, 16, 24, 0, 32, 1, 9, 40, 48, 56, 64, 72, 80, 88, 96, 104, 112, 120})))
            print(list(zip({8, 16, 24, 0, 32, 1, 9, 40, 48, 56, 64, 72, 80, 88, 96, 104, 112, 120}, range(20))))
            print(list(map(lambda x: -x, {8, 16, 24, 0, 32, 1, 9, 40, 48, 56, 64, 72, 80, 88, 96, 104, 112, 120})))
            print(list(filter(None, {8, 16, 24, 0, 32, 1, 9, 40, 48, 56, 64, 72, 80, 88, 96, 104, 112, 120})))
            print(list(filter(lambda x: x > 1, {8, 16, 24, 0, 32, 1, 9, 40, 48, 56, 64, 72, 80, 88, 96, 104, 112, 120})))
        "},
    );
}

#[test]
fn a_list_display_takes_the_items_of_a_starred_iterable() {
    same_as_cpython(
        "a_list_display_takes_the_items_of_a_starred_iterable",
        indoc! {"
            from typing import NamedTuple


            class P(NamedTuple):
                x: int
                y: str


            def f(n: int) -> int:
                print('f', n)
                return n


            xs = [1, 2]
            t = (3, 'a')
            print([0, *xs, 3], [*xs, *t, *'bc', *range(2)], [*{4: 1}, *{5}])
            ys: list[int | str] = [*xs]
            ys.append('b')
            print(ys, xs)
            print([f(0), *[f(1), f(2)], f(3), *(f(4),)])
            zs = [*xs]
            print(zs == xs, zs is xs)
            b = (True, 2)
            print([0, *b], [*P(1, 'a'), *b], [*P(f(5), 'b')])
        "},
    );
}

#[test]
fn a_starred_empty_tuple_puts_no_item_in_a_display() {
    same_as_cpython(
        "a_starred_empty_tuple_puts_no_item_in_a_display",
        indoc! {"
            def e() -> tuple[()]:
                print('e')
                return ()


            t = ()
            print([*t, 1], {*t, 2}, [*e(), 3], {4, *e()}, (*t, 5), [*(), 6])
        "},
    );
}

#[test]
fn a_del_removes_an_item_of_a_list() {
    same_as_cpython(
        "a_del_removes_an_item_of_a_list",
        indoc! {"
            class I:
                def __index__(self) -> int:
                    return 1

            xs = [1, 2, 3, 4, 5]
            del xs[0]
            print(xs)
            del xs[-1]
            print(xs)
            del xs[True]
            print(xs)
            del xs[I()]
            print(xs, len(xs))
            xs.append(6)
            print(xs)
            del xs[0], xs[0]
            print(xs)
            try:
                del xs[1]
            except IndexError as e:
                print(e)
            del xs[-2]
        "},
    );
}

#[test]
fn a_del_of_an_item_runs_the_list_before_the_index() {
    same_as_cpython(
        "a_del_of_an_item_runs_the_list_before_the_index",
        indoc! {"
            xs = [1, 2, 3]

            def items() -> list[int]:
                print('items')
                return xs

            def index() -> int:
                print('index')
                return 0

            del items()[index()]
            print(xs)
        "},
    );
}

#[test]
fn a_del_removes_a_slice_of_a_list() {
    let bounds = ["", "-9", "-7", "-3", "-1", "0", "1", "2", "5", "7", "9"];
    let steps = ["", "-3", "-2", "-1", "1", "2", "3", "8"];
    let mut dels = String::new();
    for start in bounds {
        for stop in bounds {
            dels += &formatdoc! {"
                xs = list(range(7))
                del xs[{start}:{stop}]
                print(xs)
            "};
            for step in steps {
                dels += &formatdoc! {"
                    xs = list(range(7))
                    del xs[{start}:{stop}:{step}]
                    xs.append(7)
                    print(xs)
                "};
            }
        }
    }
    same_as_cpython(
        "a_del_removes_a_slice_of_a_list",
        &formatdoc! {"
            {dels}
            zs = [1, 2, 3]
            del zs[:]
            print(zs)
            try:
                del zs[::0]
            except ValueError as e:
                print(e)
        "},
    );
}

/// A sort whose comparison or `key` raises gives the items back to the
/// list, in the order the sort left them and turned back for
/// `reverse=True`, and raises the exception of the comparison or of the
/// `key`. What a `key` adds to the list before it raises goes away.
#[test]
fn a_sort_that_raises_gives_the_items_back() {
    same_as_cpython(
        "a_sort_that_raises_gives_the_items_back",
        indoc! {"
            calls = [0, 0]


            class K:
                def __init__(self, v: int) -> None:
                    self.v = v

                def __lt__(self, other: 'K') -> bool:
                    calls[0] += 1
                    if calls[0] == calls[1]:
                        raise ValueError(calls[0])
                    return self.v < other.v

                def __repr__(self) -> str:
                    return str(self.v)


            def build() -> list[K]:
                return [K(v) for v in [5, 3, 9, 1, 7, 2, 8, 6, 4, 0]]


            for stop in [1, 4, 12]:
                for reverse in [False, True]:
                    xs = build()
                    calls[0] = 0
                    calls[1] = stop
                    try:
                        xs.sort(reverse=reverse)
                    except ValueError as e:
                        print(stop, reverse, 'raised', e, xs)
                    ys = build()
                    calls[0] = 0
                    try:
                        ys.sort(key=lambda k: k, reverse=reverse)
                    except ValueError as e:
                        print(stop, reverse, 'key raised', e, ys)

            ns = [4, 2, 7, 1]


            def key(n: int) -> int:
                ns.append(n)
                if n == 7:
                    raise KeyError(n)
                return -n


            try:
                ns.sort(key=key)
            except KeyError as e:
                print('key', e, ns)
            print(sorted(ns, reverse=True), ns)
            calls[0] = 0
            calls[1] = 3
            zs = build()
            zs.sort(key=lambda k: k.v)
            print(zs)
            zs = build()
            zs.sort()
        "},
    );
}

#[test]
fn a_merge_that_raises_gives_the_items_back() {
    same_as_cpython(
        "a_merge_that_raises_gives_the_items_back",
        indoc! {"
            calls = [0, 0]


            class K:
                def __init__(self, v: int, i: int) -> None:
                    self.v = v
                    self.i = i

                def __lt__(self, other: 'K') -> bool:
                    calls[0] += 1
                    if calls[0] == calls[1]:
                        raise ValueError(calls[0])
                    return self.v < other.v


            def build() -> list[K]:
                vs = [i * 7919 % 211 for i in range(200)]
                vs += list(range(150, 50, -1))
                vs += [i % 13 for i in range(60)]
                vs += list(range(40))
                return [K(v, i) for i, v in enumerate(vs)]


            for reverse in [False, True]:
                calls[0] = 0
                calls[1] = 0
                build().sort(reverse=reverse)
                total = calls[0]
                for stop in range(1, total, total // 40):
                    xs = build()
                    calls[0] = 0
                    calls[1] = stop
                    try:
                        xs.sort(reverse=reverse)
                    except ValueError as e:
                        print(reverse, e, [k.i for k in xs])
                    ys = build()
                    calls[0] = 0
                    try:
                        ys.sort(key=lambda k: k, reverse=reverse)
                    except ValueError as e:
                        print(reverse, 'key', e, [k.i for k in ys])
        "},
    );
}
