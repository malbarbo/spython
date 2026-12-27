//! The `%` of `str`, as `PyUnicode_Format` of CPython reads a template.

use indoc::indoc;

use super::doctests::same_as_the_runner;
use super::{path, run, same_as_cpython, succeeds_as_cpython, unsupported};

#[test]
fn a_tuple_gives_the_arguments() {
    same_as_cpython(
        "a_tuple_gives_the_arguments",
        indoc! {"
            print('%d %s %r %a' % (3, 'é', 'é', 'é'))
            print('%#x|%#o|%#X|%+d|% d|%05d|%-5d|%.3d|%#.3x' % (255, 8, 255, 3, 3, -3, 3, 7, 5))
            print('%x|%X|%o|%#x|%#5x|%#05x|%-#6x|%-05d|%+ d|% +d' % (-255, -255, -8, -255, 255, 255, 255, 3, 3, 3))
            print('%+05.1f|%-8.2e|%g|%#g|%G|%.0e|%#.0f' % (3.14159, 1234.5, 1e-5, 1.0, 1e20, 5.0, 2.0))
            print('%010.2f|%+.0f|% 08.3e|%F|%f|%+f|%E' % (-1.5, 0.5, -0.0, float('inf'), float('-nan'), float('nan'), 1e300))
            print('%10.3s|%-6r|%c|%5c|%.3c|%05s|%05r' % ('abcdef', 'x', 0x1F600, 'z', 'a', 'a', 'b'))
            print('%*d|%-*d|%.*f|%*.*f|%*d|%.*f' % (5, 3, 4, 2, 2, 3.14159, 8, 1, 2.5, -5, 3, -2, 3.14159))
            print('%d %i %u' % (3.7, -3.7, True), '%s %r' % (True, None), '%x %e %c' % (True, True, True))
            print('%d' % 1e9, '%.f|%.d|%.s' % (1.5, 3, 'ab'), '%.007d|%.0003s' % (5, 'abcdef'))
            print('100%% %s' % ('sure',), '%s' % ((1, 2),), '%s|%r' % ([1, 2], {'a': 1}), '%s' % ())
        "},
    );
}

#[test]
fn an_object_may_be_of_a_class_that_a_later_function_makes() {
    same_as_cpython(
        "an_object_may_be_of_a_class_that_a_later_function_makes",
        indoc! {"
            def text(o: object) -> str:
                return '%s %r' % (o, o)

            def later() -> None:
                print(text({'a': 1}), text((1, 'b')), text([2.5]))

            print(text(1))
            later()
        "},
    );
}

/// A `map` may be of a class of the prelude that a later function makes,
/// as the `map` of two lists.
#[test]
fn a_map_may_be_of_a_class_that_a_later_function_makes() {
    same_as_cpython(
        "a_map_may_be_of_a_class_that_a_later_function_makes",
        indoc! {"
            def neg(x: int) -> int:
                return -x

            def add(x: int, y: int) -> int:
                return x + y

            def text(it: 'map[int]', go: bool) -> str:
                return '%d' % it if go else 'no'

            def later() -> None:
                print(text(map(add, [1], [2]), True))

            print(text(map(neg, [1, -2]), False))
            later()
        "},
    );
}

#[test]
fn a_tuple_that_a_later_function_makes_gives_the_arguments() {
    same_as_cpython(
        "a_tuple_that_a_later_function_makes_gives_the_arguments",
        indoc! {"
            def text(template: str, o: object) -> str:
                return template % o

            def later() -> None:
                print(text('%s', (7,)), text('%s-%r', (1, 'a')), text('%s', [1]))
                print(text('%(a)s', {'a': 2}), text('%s', {'a': 2}))

            print(text('%s', 1))
            later()
        "},
    );
}

#[test]
fn a_single_value_is_the_argument() {
    same_as_cpython(
        "a_single_value_is_the_argument",
        indoc! {"
            from dataclasses import dataclass

            @dataclass
            class P:
                x: int

            class Q:
                def __str__(self) -> str:
                    return 'q'

                def __repr__(self) -> str:
                    return 'Q()'

            print('%d|%5.1f|%s|%r|%x' % 7, '%s' % 2.5, '%5s|%-4r' % 'ab', '%c' % 'x', '%s' % True)
            print('%s' % P(1), '%r' % P(2), '%s %r %a' % ((Q(), Q(), Q())), '%s' % None, '%r' % None)
            ls: list[int | str] = [1, 'a']
            print('%s' % ls, '%s' % {1, 2}, '%s' % {'a': 2}, '%s %s' % {'a': 2, 'b': 3} if False else '')
            xs: list[int] = []
            d: dict[str, int] = {}
            print('' % xs, '' % d, 'x' % {'a': 1}, '%s' % xs)
        "},
    );
}

#[test]
fn a_dict_gives_the_values_of_the_keys() {
    same_as_cpython(
        "a_dict_gives_the_values_of_the_keys",
        indoc! {"
            d: dict[str, int | str | float] = {'a': 1, 'b': 'dois', 'c': 2.5, '': 0, 'x(y)': 4}
            print('%(a)d %(b)s %(c).2f %(a)05d %()s %(x(y))s' % d)
            print('%(a)s %s' % {'a': 1}, '%s %(a)s' % {'a': 1}, '%s' % d)
            n: dict[int, str] = {1: 'um'}
            print('%s' % n)
            for template in ['%(b)r', '%(c)e', '%(a)*d' if False else '%(a)x']:
                print(template % d)
        "},
    );
}

#[test]
fn a_template_may_come_from_a_variable() {
    same_as_cpython(
        "a_template_may_come_from_a_variable",
        indoc! {"
            def show(template: str, xs: tuple[int, ...]) -> str:
                return template % xs

            for t in ['%d %d %d', '%d-%d-%d', '%03d|%-3d|%+d']:
                print(show(t, (1, 2, 3)))
            s = 'a=%s'
            s %= 5
            print(s)
            u: int | str = 'x'
            v: int | tuple[int, str] | None = (1, 'a')
            ws: list[int | str | float | None] = [u, 3, 2.5, None]
            for w in ws:
                print('<%s>' % w)
            print('%s %s' % v)
            v = None
            print('%s' % v)
            v = 7
            print('%d' % v)
            t: tuple[int, str] | None = (2, 'b')
            print('%d %s' % t)
        "},
    );
}

/// A tuple, a `list` or a `dict` whose items are of a union gives each one
/// with the type that it has when the program runs.
#[test]
fn a_union_gives_its_arguments() {
    same_as_cpython(
        "a_union_gives_its_arguments",
        indoc! {"
            from dataclasses import dataclass
            from typing import NamedTuple

            @dataclass
            class P:
                x: int

            class N(NamedTuple):
                a: int
                b: str

            t: tuple[int | str, float] = ('a', 1.5)
            print('%s %s' % t)
            u: tuple[int | P, ...] = (1, P(2))
            print('%s %r' % u)
            xs: list[int | P] = [1, P(3)]
            print('%s' % xs, '%s' % N(1, 'b'), '%d %s' % N(2, 'c'))
            w: tuple[P | None, int] = (None, 3)
            print('%s %d' % w)
            d: dict[str, int | P] = {'a': P(1)}
            print('%(a)s' % d)
            o: P | tuple[int, int] | list[int] | None = P(4)
            print('%s' % o)
            o = (5, 6)
            print('%d-%d' % o)
            o = [7]
            print('%s' % o)
            o = None
            print('%s' % o)

            def show(o: P | tuple[int, str] | None, t: tuple[int | str, None]) -> str:
                n = 1
                return '%s|%s %s|%d' % (o, t[0], t[1], n) + ('%s' % o) + ('%s %s' % t)

            print(show((1, 'a'), ('b', None)), show(None, (2, None)), show(P(5), (3, None)))
        "},
    );
}

#[test]
fn the_arguments_run_before_the_template_raises() {
    same_as_cpython(
        "the_arguments_run_before_the_template_raises",
        indoc! {"
            class R:
                def __repr__(self) -> str:
                    print('repr')
                    return 'R'

            def f() -> None:
                print('f')

            def g() -> str:
                print('g')
                return '%s %r'

            def h() -> str:
                print('h')
                return '<%s>'

            print(g() % (f(), R()))
            print('%r' % R())
            print(h() % f())
        "},
    );
}

/// Each example of the docstring raises as CPython does.
#[test]
fn a_wrong_percent_template_raises() {
    same_as_the_runner(
        "a_wrong_percent_template_raises",
        indoc! {r#"
            def errors() -> None:
                """
                >>> '%5%' % ()
                Traceback (most recent call last):
                TypeError: not enough arguments for format string
                >>> '%5%' % (1,)
                Traceback (most recent call last):
                ValueError: unsupported format character '%' (0x25) at index 2
                >>> 'abc%' % ()
                Traceback (most recent call last):
                ValueError: incomplete format
                >>> '%(a)s %s' % {'a': 1}
                Traceback (most recent call last):
                TypeError: not enough arguments for format string
                >>> '%(a)s' % [1]
                Traceback (most recent call last):
                TypeError: list indices must be integers or slices, not str
                >>> '' % 5
                Traceback (most recent call last):
                TypeError: not all arguments converted during string formatting
                >>> '%s' % (1, 2)
                Traceback (most recent call last):
                TypeError: not all arguments converted during string formatting
                >>> '%s %s' % 'ab'
                Traceback (most recent call last):
                TypeError: not enough arguments for format string
                >>> '%*d' % (5.0, 3)
                Traceback (most recent call last):
                TypeError: * wants int
                >>> '%*s' % ('a', 'b')
                Traceback (most recent call last):
                TypeError: * wants int
                >>> '%*s' % (None, 'b')
                Traceback (most recent call last):
                TypeError: * wants int
                >>> '%c' % 1.0
                Traceback (most recent call last):
                TypeError: %c requires int or char
                >>> '%c' % 'ab'
                Traceback (most recent call last):
                TypeError: %c requires int or char
                >>> '%c' % -1
                Traceback (most recent call last):
                OverflowError: %c arg not in range(0x110000)
                >>> '%c' % 0x110000
                Traceback (most recent call last):
                OverflowError: %c arg not in range(0x110000)
                >>> '%f' % 'a'
                Traceback (most recent call last):
                TypeError: must be real number, not str
                >>> '%d' % 'a'
                Traceback (most recent call last):
                TypeError: %d format: a real number is required, not str
                >>> '%x' % 'a'
                Traceback (most recent call last):
                TypeError: %x format: an integer is required, not str
                >>> '%x' % 3.0
                Traceback (most recent call last):
                TypeError: %x format: an integer is required, not float
                >>> '%d' % None
                Traceback (most recent call last):
                TypeError: %d format: a real number is required, not NoneType
                >>> '%f' % None
                Traceback (most recent call last):
                TypeError: must be real number, not NoneType
                >>> '%X' % [1]
                Traceback (most recent call last):
                TypeError: %X format: an integer is required, not list
                >>> '%i' % ((1, 2),)
                Traceback (most recent call last):
                TypeError: %i format: a real number is required, not tuple
                >>> '%g' % {'a': 1}
                Traceback (most recent call last):
                TypeError: must be real number, not dict
                >>> '%z' % 1
                Traceback (most recent call last):
                ValueError: unsupported format character 'z' (0x7a) at index 1
                >>> '%z' % ()
                Traceback (most recent call last):
                TypeError: not enough arguments for format string
                >>> '%\x01' % 1
                Traceback (most recent call last):
                ValueError: unsupported format character '?' (0x1) at index 1
                >>> '%é' % 1
                Traceback (most recent call last):
                ValueError: unsupported format character '?' (0xe9) at index 1
                >>> '%lld' % 1
                Traceback (most recent call last):
                ValueError: unsupported format character 'l' (0x6c) at index 2
                >>> '%(a' % {'b': 1}
                Traceback (most recent call last):
                ValueError: incomplete format key
                >>> '%(a)s' % 5
                Traceback (most recent call last):
                TypeError: format requires a mapping
                >>> '%(a)s' % (5,)
                Traceback (most recent call last):
                TypeError: format requires a mapping
                >>> '%(a)s' % {'b': 1}
                Traceback (most recent call last):
                KeyError: 'a'
                >>> '%(a)(b)s' % {'a(b': 1}
                Traceback (most recent call last):
                KeyError: 'a'
                >>> '%(a)s' % {1: 2}
                Traceback (most recent call last):
                KeyError: 'a'
                >>> '%(a)' % {'a': 1}
                Traceback (most recent call last):
                ValueError: incomplete format
                >>> '%(a)*d' % {'a': 3}
                Traceback (most recent call last):
                TypeError: not enough arguments for format string
                >>> '%' % ()
                Traceback (most recent call last):
                ValueError: incomplete format
                >>> '%-' % (1,)
                Traceback (most recent call last):
                ValueError: incomplete format
                >>> '%5' % (1,)
                Traceback (most recent call last):
                ValueError: incomplete format
                >>> '%*' % (1,)
                Traceback (most recent call last):
                ValueError: incomplete format
                >>> '%.*' % (1,)
                Traceback (most recent call last):
                ValueError: incomplete format
                >>> '%*.*f' % (8, 2)
                Traceback (most recent call last):
                TypeError: not enough arguments for format string
                >>> '%d' % float('inf')
                Traceback (most recent call last):
                OverflowError: cannot convert float infinity to integer
                >>> '%d' % float('nan')
                Traceback (most recent call last):
                ValueError: cannot convert float NaN to integer
                >>> '%99999999999999999999d' % 1
                Traceback (most recent call last):
                ValueError: width too big
                >>> '%.9999999999d' % 1
                Traceback (most recent call last):
                ValueError: precision too big
                >>> '%.2147483645d' % 1
                Traceback (most recent call last):
                OverflowError: precision too large
                >>> '%.2147483645s|%.2147483647g' % ('ab', 1.5)
                'ab|1.5'
                """
            "#},
    );
}

/// A width or a precision past an `int` that CPython takes writes more
/// than a `str` of spython holds, so the program stops.
#[test]
fn a_width_past_an_int_stops_the_program() {
    let name = "percent_width_past_an_int";
    let output = run(
        name,
        indoc! {"
            print('%.1500000000g|%.1500000000s' % (1.5, 'ab'))
            print('%1500000000d' % 5)
        "},
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "1.5|ab\n",
        "stdout"
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        format!(
            "Traceback (most recent call last):\n  \
             File \"{file}\", line 2, in <module>\n    \
             print('%1500000000d' % 5)\n          \
             ~~~~~~~~~~~~~~~^~~\n\
             spython: the width of a format does not fit in an int, which goes up to \
             1073741823\n",
            file = path(name, "py").display()
        ),
        "stderr"
    );
}

/// `%(key)` calls the `__getitem__` of an object of the program with the
/// key, and `%s` writes the object, which then needs no place of its own,
/// as in CPython.
#[test]
fn an_object_with_getitem_gives_the_value_of_a_key() {
    same_as_cpython(
        "an_object_with_getitem_gives_the_value_of_a_key",
        indoc! {"
            class M:
                def __getitem__(self, key: str) -> int:
                    print('get', key)
                    return len(key)

                def __repr__(self) -> str:
                    return 'M()'


            class N:
                def __getitem__(self, key: str) -> str:
                    return key.upper()


            m = M()
            print('%(ab)s and %(c)d' % m)
            print('%s' % m)
            print('no place' % m)
            print('%(ab)s-%(cd)r' % N())
            print('%(x)s %s' % m)
        "},
    );
}

/// An object with `__getitem__` in a union gives its keys as alone, and
/// `None` raises the `TypeError` of a template that needs a mapping.
#[test]
fn an_object_with_getitem_in_a_union_gives_the_value_of_a_key() {
    same_as_cpython(
        "an_object_with_getitem_in_a_union_gives_the_value_of_a_key",
        indoc! {"
            class M:
                def __getitem__(self, key: str) -> int:
                    return len(key)


            def show(x: M | None, y: M | dict[str, int]) -> None:
                print('%(ab)s' % x)
                print('%(abc)s' % y)


            show(M(), M())
            show(None, {'abc': 7})
        "},
    );
}

/// CPython would call a `__getitem__` whose key is not a `str` with the
/// `str` of a key.
#[test]
fn an_object_with_getitem_is_unsupported() {
    let source = indoc! {"
        class A:
            def __getitem__(self, i: int) -> int:
                return i

        print('%s' % A())
    "};
    assert_eq!(unsupported(source), "% with an object that has __getitem__");
}

/// A tuple or `None` gives its items, and `None` is the single argument.
#[test]
fn a_tuple_or_none_gives_the_arguments() {
    same_as_cpython(
        "a_tuple_or_none_gives_the_arguments",
        indoc! {"
            def f(x: tuple[int, int] | None) -> str:
                return '%s %s' % x

            def g(x: tuple[int] | None) -> str:
                return '%s' % x

            print(f((1, 2)), g((3,)), g(None))
            print(f(None))
        "},
    );
}

/// Two `%` of the same union share a function, and the error of each one
/// gives the line of its own `%`.
#[test]
fn a_union_percent_raises_at_its_line() {
    same_as_cpython(
        "a_union_percent_raises_at_its_line",
        indoc! {"
            def f(x: tuple[int, int] | None) -> str:
                return '%d %d' % x

            def g(x: tuple[int, int] | None) -> str:
                return '%d' % x

            def h(x: tuple[int, int] | int) -> str:
                return '%d %d' % x

            print(f((1, 2)), h((3, 4)))
            print(g((5, 6)))
        "},
    );
}

#[test]
fn a_range_takes_a_key_in_percent() {
    same_as_cpython(
        "a_range_takes_no_argument_in_percent",
        indoc! {"
            r: range = range(3)
            print('x' % r)
            print('%s' % r)
        "},
    );
    same_as_cpython(
        "a_range_raises_at_a_key_in_percent",
        indoc! {"
            r: range = range(3)
            print('%(a)s' % r)
        "},
    );
}

/// The static type of the argument may be a base without the method.
#[test]
fn percent_takes_the_getitem_of_a_subclass() {
    succeeds_as_cpython(
        "percent_takes_the_getitem_of_a_subclass",
        indoc! {"
            class A:
                pass


            class B(A):
                def __getitem__(self, k: str) -> int:
                    return len(k)


            class C(B):
                def __getitem__(self, k: str) -> int:
                    return 100


            def base(a: A, t: str) -> None:
                try:
                    print(t % a)
                except TypeError as e:
                    print(e)


            def optional(a: A | None, t: str) -> None:
                try:
                    print(t % a)
                except TypeError as e:
                    print(e)


            def own(a: B | None, t: str) -> None:
                try:
                    print(t % a)
                except TypeError as e:
                    print(e)


            for t in ['%(abc)s', 'x', '%%', '%(a)s %(bb)d']:
                for x in [A(), B(), C()]:
                    base(x, t)
                    optional(x, t)
                optional(None, t)
                own(B(), t)
                own(C(), t)
                own(None, t)
        "},
    );
}

/// `%d` takes `__int__` or `__index__`, `%x` and `%c` take `__index__`, and
/// `%f` takes `__float__` or `__index__`.
#[test]
fn percent_of_a_number_takes_the_special_methods_of_an_object() {
    succeeds_as_cpython(
        "percent_of_a_number_takes_the_special_methods_of_an_object",
        indoc! {"
            class I:
                def __index__(self) -> int:
                    print('index')
                    return 7
                def __int__(self) -> int:
                    print('int')
                    return 8
            class J:
                def __index__(self) -> int:
                    return 65
            class F:
                def __float__(self) -> float:
                    return 2.5
            class N:
                pass
            class R:
                def __int__(self) -> int:
                    raise ValueError('no')
                def __float__(self) -> float:
                    raise KeyError('no')
            class S(J):
                def __int__(self) -> int:
                    return 99
            def show(t: str, x: object) -> None:
                for c in 'diouxXceEfFgGsra':
                    try:
                        r = (t + c) % x
                        print(c, r[:3] if c in 'sra' else r)
                    except (TypeError, ValueError, KeyError, OverflowError) as e:
                        print(c, type(e).__name__, e)
            for x in (I(), J(), F(), N(), R(), S()):
                print(type(x).__name__)
                show('%', x)
                show('%5.3', x)
            print('%d' % I())
            print('%f' % F())
            print('%d %x' % (I(), J()))
            print('%(a)d' % {'a': I()})
            try:
                print('%*d' % (J(), 3))
            except TypeError as e:
                print(e)
        "},
    );
}

/// Each class gives its number by its own method, and a class declared after
/// the function too.
#[test]
fn percent_of_a_number_takes_an_object_of_a_union_and_of_a_subclass() {
    succeeds_as_cpython(
        "percent_of_a_number_takes_an_object_of_a_union_and_of_a_subclass",
        indoc! {"
            from enum import IntEnum

            class N(IntEnum):
                TWO = 2

            class A:
                def __index__(self) -> int:
                    return 3

            class B(A):
                def __int__(self) -> int:
                    return 4

            class C(B):
                def __index__(self) -> int:
                    return 5

            def union(x: int | str | A) -> None:
                for t in ('%d', '%x', '%c', '%s', '%.1f', '%5d|', '%-5i|', '%+u', '%#o'):
                    try:
                        print(t, t % (x,) if t != '%s' else '-')
                    except TypeError as e:
                        print(t, e)

            def loose(x: object, y: object) -> None:
                print('%d %d' % (x, y))

            print('%x' % N.TWO)
            for x in (1, 'a', A(), B(), C()):
                union(x)
            loose(A(), B())
            print('%(a)d %(b)x' % {'a': A(), 'b': C()})
            print('%d %d %d' % tuple([A(), B(), C()]))

            class Late:
                def __int__(self) -> int:
                    return 44

            loose(Late(), 1)
        "},
    );
}

/// A `TypeError` of `__int__` or of `__index__` has the message of `%`, and
/// one of `__float__` stays.
#[test]
fn percent_puts_its_message_in_place_of_a_type_error() {
    succeeds_as_cpython(
        "percent_puts_its_message_in_place_of_a_type_error",
        indoc! {"
            class R:
                def __int__(self) -> int:
                    raise TypeError('mine')
                def __index__(self) -> int:
                    raise TypeError('mine2')
                def __float__(self) -> float:
                    raise TypeError('mine3')
            def show(t: str, x: object) -> None:
                try:
                    print(t % x)
                except TypeError as e:
                    print(t, e, e.__context__)
            for t in ('%d', '%x', '%c', '%f'):
                show(t, R())
        "},
    );
}

/// Another error of `__int__` goes to the caller, with its frame.
#[test]
fn an_error_of_int_goes_through_percent() {
    same_as_cpython(
        "an_error_of_int_goes_through_percent",
        indoc! {"
            class R:
                def __int__(self) -> int:
                    raise ValueError('mine')


            def show(x: object) -> None:
                print('%s and %d' % (1, x))


            show(R())
        "},
    );
}

/// `%(key)d` calls `__getitem__`, and `%d` calls `__int__`.
#[test]
fn percent_of_an_object_with_getitem_and_int_takes_both() {
    succeeds_as_cpython(
        "percent_of_an_object_with_getitem_and_int_takes_both",
        indoc! {"
            class G:
                def __getitem__(self, k: str) -> int:
                    return 4
                def __int__(self) -> int:
                    return 5
            print('%(a)d' % G(), '%d' % G())
            from dataclasses import dataclass
            @dataclass(frozen=True)
            class T:
                n: int
                def __index__(self) -> int:
                    return self.n
            print('%03x|%c' % (T(255), T(300)))
            try:
                print('%c' % T(-1))
            except OverflowError as e:
                print(e)
            xs = [T(1), T(2)]
            print('%d %d' % tuple(xs))
        "},
    );
}
