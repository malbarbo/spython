//! The format mini-language of CPython, in `format`, an f-string and
//! `str.format`.

use indoc::indoc;

use super::doctests::same_as_the_runner;
use super::{path, run, same_as_cpython, unsupported};

#[test]
fn an_int_takes_a_format() {
    same_as_cpython(
        "an_int_takes_a_format",
        indoc! {"
            for n in [0, 7, -7, 255, -255, 1234567, -1073741824, 1073741823]:
                print(format(n), format(n, ''), format(n, 'd'), format(n, '5'), format(n, '<05'))
                print(f'{n:>8}|{n:^9}|{n:=+8}|{n: }|{n:+}|{n:-}|{n:08}|{n:x<8}')
                print(f'{n:b}|{n:#b}|{n:o}|{n:#o}|{n:x}|{n:#x}|{n:X}|{n:#X}|{n:n}')
                print(f'{n:,}|{n:_}|{n:_x}|{n:#_b}|{n:012,}|{n:012_}|{n:#012_X}|{n:010,}')
                print(f'{n:e}|{n:.2f}|{n:%}|{n:g}|{n:.3E}|{n:G}|{n:F}')
            print(f'{65:c}|{0x1F600:c}|{233:^5c}|{97:*>4c}')
            print(f'{True}|{False:}|{True:d}|{True:>5}|{False:<5}|{True:x}|{True:.2f}')
            print(format(True), format(True, ''), format(True, '^7'))
        "},
    );
}

#[test]
fn a_float_takes_a_format() {
    same_as_cpython(
        "a_float_takes_a_format",
        indoc! {"
            xs = [0.0, -0.0, 1.0, -1.5, 0.125, 0.375, 2.675, 1e16, 1.5e-5, 123456.789,
                  1e300, 5e-324, 1/3, float('inf'), float('-inf'), float('nan'), 0.1, 99.5]
            for x in xs:
                print(format(x), format(x, ''), f'{x:}', f'{x:10}', f'{x:<12}|{x:^12}|{x:=+12}')
                print(f'{x:.2f}|{x:.0f}|{x:#.0f}|{x:f}|{x:F}|{x:.3e}|{x:E}|{x:.0e}|{x:#.0e}')
                print(f'{x:g}|{x:.3g}|{x:#g}|{x:#.3g}|{x:G}|{x:.0g}|{x:n}|{x:.10n}')
                print(f'{x:%}|{x:.1%}|{x:.2}|{x:.6}|{x:.17}|{x:,}|{x:_.2f}|{x:015,.2f}')
                print(f'{x:z.2f}|{x:z}|{x:+.1f}|{x: .1f}|{x:010.3f}|{x:010}|{x:#}')
            print(f'{1e22:f}|{1e22:,.1f}|{12345.678:,}|{0.000001:.20f}|{1.0:.30e}')
            print(f'{0.125:.2f}|{0.375:.2f}|{2.5:.0f}|{3.5:.0f}|{-0.0001:z.2f}|{-0.0:z}')
        "},
    );
}

#[test]
fn a_str_takes_a_format() {
    same_as_cpython(
        "a_str_takes_a_format",
        indoc! {"
            for s in ['', 'a', 'abc', 'çãé', '😀x']:
                print(format(s), format(s, ''), format(s, 's'), f'{s:5}|{s:>5}|{s:^5}|{s:*^6}')
                print(f'{s:.1}|{s:5.2}|{s:<05}|{s:0>4}|{s!r:>8}|{s!s:<4}|{s!a:>10}')
        "},
    );
}

#[test]
fn an_object_takes_a_format_of_a_class_that_a_later_function_makes() {
    same_as_cpython(
        "an_object_takes_a_format_of_a_class_that_a_later_function_makes",
        indoc! {"
            def text(o: object) -> str:
                return f'{o:>12}|'

            def later() -> None:
                print(text((7,)), text([1]), text({'a': 1}))

            print(text(1))
            later()
        "},
    );
}

/// Each example of the docstring raises, or gives a value, as CPython does.
#[test]
fn a_wrong_format_raises() {
    same_as_the_runner(
        "a_wrong_format_raises",
        indoc! {r#"
            def formatos() -> None:
                """
                >>> format(5, 'q')
                Traceback (most recent call last):
                ValueError: Unknown format code 'q' for object of type 'int'
                >>> format(2.5, 'q')
                Traceback (most recent call last):
                ValueError: Unknown format code 'q' for object of type 'float'
                >>> format('ab', 'q')
                Traceback (most recent call last):
                ValueError: Unknown format code 'q' for object of type 'str'
                >>> format(True, 'q')
                Traceback (most recent call last):
                ValueError: Unknown format code 'q' for object of type 'bool'
                >>> format(5, '5q')
                Traceback (most recent call last):
                ValueError: Unknown format code 'q' for object of type 'int'
                >>> format(5, 'xx')
                Traceback (most recent call last):
                ValueError: Invalid format specifier 'xx' for object of type 'int'
                >>> format(5, ',_')
                Traceback (most recent call last):
                ValueError: Cannot specify both ',' and '_'.
                >>> format(5, '_,')
                Traceback (most recent call last):
                ValueError: Cannot specify both ',' and '_'.
                >>> format(5, '_;')
                Traceback (most recent call last):
                ValueError: Cannot specify '_' with ';'.
                >>> format('ab', ',')
                Traceback (most recent call last):
                ValueError: Cannot specify ',' with 's'.
                >>> format(5, '_c')
                Traceback (most recent call last):
                ValueError: Cannot specify '_' with 'c'.
                >>> format(5, ',x')
                Traceback (most recent call last):
                ValueError: Cannot specify ',' with 'x'.
                >>> format(5, '_n')
                Traceback (most recent call last):
                ValueError: Cannot specify '_' with 'n'.
                >>> format(2.5, '_n')
                Traceback (most recent call last):
                ValueError: Cannot specify '_' with 'n'.
                >>> format(5, '.')
                Traceback (most recent call last):
                ValueError: Format specifier missing precision
                >>> format(2.5, '5.f')
                Traceback (most recent call last):
                ValueError: Format specifier missing precision
                >>> format(5, '.2d')
                Traceback (most recent call last):
                ValueError: Precision not allowed in integer format specifier
                >>> format(5, '.2')
                Traceback (most recent call last):
                ValueError: Precision not allowed in integer format specifier
                >>> format(5, 'zd')
                Traceback (most recent call last):
                ValueError: Negative zero coercion (z) not allowed in integer format specifier
                >>> format(5, '+c')
                Traceback (most recent call last):
                ValueError: Sign not allowed with integer format specifier 'c'
                >>> format(5, '#c')
                Traceback (most recent call last):
                ValueError: Alternate form (#) not allowed with integer format specifier 'c'
                >>> format('ab', ' ')
                Traceback (most recent call last):
                ValueError: Space not allowed in string format specifier
                >>> format('ab', '+')
                Traceback (most recent call last):
                ValueError: Sign not allowed in string format specifier
                >>> format('ab', '-')
                Traceback (most recent call last):
                ValueError: Sign not allowed in string format specifier
                >>> format('ab', 'z')
                Traceback (most recent call last):
                ValueError: Negative zero coercion (z) not allowed in string format specifier
                >>> format('ab', '#')
                Traceback (most recent call last):
                ValueError: Alternate form (#) not allowed in string format specifier
                >>> format('ab', '=5')
                Traceback (most recent call last):
                ValueError: '=' alignment not allowed in string format specifier
                >>> format('ab', 'd')
                Traceback (most recent call last):
                ValueError: Unknown format code 'd' for object of type 'str'
                >>> format(2.5, 'd')
                Traceback (most recent call last):
                ValueError: Unknown format code 'd' for object of type 'float'
                >>> format(2.5, 'c')
                Traceback (most recent call last):
                ValueError: Unknown format code 'c' for object of type 'float'
                >>> format(5, 'é')
                Traceback (most recent call last):
                ValueError: Unknown format code '\\xe9' for object of type 'int'
                >>> format(5, chr(1))
                Traceback (most recent call last):
                ValueError: Unknown format code '\\x1' for object of type 'int'
                >>> format(5, '9' * 20)
                Traceback (most recent call last):
                ValueError: Too many decimal digits in format string
                >>> format(2.5, '.' + '9' * 20)
                Traceback (most recent call last):
                ValueError: Too many decimal digits in format string
                >>> format(2.5, '.3000000000f')
                Traceback (most recent call last):
                ValueError: precision too big
                >>> format(5, '.3000000000f')
                Traceback (most recent call last):
                ValueError: precision too big
                >>> format('ab', '.3000000000')
                'ab'
                >>> format(5, '<>5')
                '<<<<5'
                >>> format(5, ',,')
                Traceback (most recent call last):
                ValueError: Cannot specify ',' with ','.
                >>> format(5, '__')
                Traceback (most recent call last):
                ValueError: Cannot specify '_' with '_'.
                >>> format(5, '#,o')
                Traceback (most recent call last):
                ValueError: Cannot specify ',' with 'o'.
                >>> format(5, 'z')
                Traceback (most recent call last):
                ValueError: Negative zero coercion (z) not allowed in integer format specifier
                >>> format(True, 'z')
                Traceback (most recent call last):
                ValueError: Negative zero coercion (z) not allowed in integer format specifier
                >>> format(True, '.1')
                Traceback (most recent call last):
                ValueError: Precision not allowed in integer format specifier
                >>> format(True, 'bb')
                Traceback (most recent call last):
                ValueError: Invalid format specifier 'bb' for object of type 'bool'
                >>> format(-1, 'c')
                Traceback (most recent call last):
                OverflowError: %c arg not in range(0x110000)
                >>> format(1114112, 'c')
                Traceback (most recent call last):
                OverflowError: %c arg not in range(0x110000)
                >>> format(None, '5')
                Traceback (most recent call last):
                TypeError: unsupported format string passed to NoneType.__format__
                >>> format(None, '')
                'None'
                >>> format(5, '٣')
                '  5'
                >>> format(2.5, '.٢f')
                '2.50'
                >>> format(5, '00005')
                '00005'
                >>> format(5, '0' * 30 + '5')
                '00005'
                >>> format(5, '%%')
                Traceback (most recent call last):
                ValueError: Invalid format specifier '%%' for object of type 'int'
                >>> format(5, '.9223372036854775807')
                Traceback (most recent call last):
                ValueError: Precision not allowed in integer format specifier
                >>> format(5, '9223372036854775808')
                Traceback (most recent call last):
                ValueError: Too many decimal digits in format string
                >>> format(2.5, '.2147483648')
                Traceback (most recent call last):
                ValueError: precision too big
                """
        "#},
    );
}

/// A field of a format runs after the conversion of the value.
#[test]
fn a_format_may_have_fields() {
    same_as_cpython(
        "a_format_may_have_fields",
        indoc! {"
            w = 3
            p = 2
            print(f'{3.14159:{w}.{p}f}|{\'x\':{\'^\'}{w + 4}}|{12:{w}{\'\'}}|{7:{\'\'}}')
            print(f'{3.14159!r:>{w * 4}}|{\'a\'!a:{p}}|{\'é\'!a:>{w}}')
        "},
    );
}

/// A `__format__` of the program takes the format, even an empty one.
/// Without one, the format of `object` takes only an empty format, and the
/// one of `Enum` formats the `str` of the member.
#[test]
fn an_object_takes_a_format() {
    same_as_cpython(
        "an_object_takes_a_format",
        indoc! {"
            from dataclasses import dataclass
            from enum import Enum
            from typing import NamedTuple

            class Moeda:
                valor: float

                def __init__(self, valor: float) -> None:
                    self.valor = valor

                def __format__(self, spec: str) -> str:
                    if spec == '':
                        return 'R$ ' + str(self.valor)
                    return 'R$ ' + format(self.valor, spec)

                def __str__(self) -> str:
                    return 'moeda'

                def __repr__(self) -> str:
                    return 'Moeda(' + repr(self.valor) + ')'

            class Real(Moeda):
                pass

            class Base:
                def __str__(self) -> str:
                    return 'base'

            class Filha(Base):
                def __format__(self, spec: str) -> str:
                    return 'filha ' + spec

            class Cor(Enum):
                VERDE = 1
                AZUL = 2

            @dataclass
            class P:
                x: int

            class T(NamedTuple):
                a: int

            m = Moeda(2.5)
            print(f'{m}|{m:.2f}|{m:>8}|{m!s}|{m!r:.4}|{Real(3.0):.1f}', format(m), format(m, '.3f'))
            b: Base = Filha()
            print(f'{b}|{b:x}|{Base()}|{Base():}', format(Base()), format(b, 'y'))
            print(f'{Cor.VERDE}|{Cor.AZUL:>12}|{Cor.VERDE:.3}|{P(1)}|{T(2)}|{[1, 2]}|{(1, 2)}')
            print(f'{ {1: 2} }|{ {3} }|{None}|{None:}|{[5]!r:>4}')
            xs: list[int | str | None | Moeda | float | bool] = [1, 'a', None, m, 2.5, True]
            for x in xs:
                print(f'{x}|{x!r}|{x:}')
            ys: list[int | str | float | bool | Cor] = [7, 'b', 1.5, False, Cor.AZUL]
            for y in ys:
                print(f'{y:>6}|{y:<6}|', format(y, '^6'))
            s: str | None = 'oi'
            print(f'{s:>4}|{s}')
            s = None
            print(f'{s}|{s:}')
            q: Moeda | None = m
            print(f'{q:.1f}|{q}')
            q = None
            print(f'{q}')
        "},
    );
}

/// `=` writes the text of the field, and then the `repr` of the value
/// when the field has neither a conversion nor a format.
#[test]
fn a_field_with_an_equals_sign_writes_its_text() {
    same_as_cpython(
        "a_field_with_an_equals_sign_writes_its_text",
        indoc! {"
            x = 2.5
            nome = 'Ana'
            print(f'{x=}|{ x = }|{x=:>6}|{x=!s}|{nome=}|{nome = !s:>5}|{x + 1.0=}|{len(nome)=:03}')
        "},
    );
}

#[test]
fn a_format_that_raises_has_the_frame_of_the_line() {
    for (name, source) in [
        (
            "the_format_of_an_object_raises_type_error",
            indoc! {"
                class A:
                    pass

                print('antes')
                print(f'{1:>3}{A():x}')
            "},
        ),
        (
            "a_format_function_raises_value_error",
            indoc! {"
                print('antes')
                x = 5
                print(format(x,
                             'q'))
            "},
        ),
        (
            "a_format_of_the_program_raises",
            indoc! {"
                class A:
                    def __format__(self, spec: str) -> str:
                        raise ValueError('formato ' + spec)

                def mostra(a: A) -> str:
                    return f'{a:>5}'

                print(mostra(A()))
            "},
        ),
        (
            "a_template_raises_after_the_fields_before_the_error",
            indoc! {"
                class A:
                    def __format__(self, spec: str) -> str:
                        print('format de A')
                        return 'a'

                print('{} {nome}'.format(A(),
                                         idade=3))
            "},
        ),
        (
            "a_field_of_a_format_raises",
            indoc! {"
                ws = [0]
                print(f'{3:{10 // ws[0]}}')
            "},
        ),
    ] {
        same_as_cpython(name, source);
    }
}

/// A width or a precision past an `int` gives a `str` that does not fit,
/// so the program stops, except for the precision of `g`, which drops the
/// zeros at the end.
#[test]
fn a_width_past_an_int_stops_the_program() {
    let name = "a_width_past_an_int_stops_the_program";
    let output = run(
        name,
        indoc! {"
            print(f'{1.5:.1500000000g}|{1.5:.1500000000}|{\"ab\":.1500000000}')
            print(f'{5:1500000000}')
        "},
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "1.5|1.5|ab\n",
        "stdout"
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        format!(
            "Traceback (most recent call last):\n  \
             File \"{file}\", line 2, in <module>\n    \
             print(f'{{5:1500000000}}')\n            \
             ^^^^^^^^^^^^^^\n\
             spython: the width of a format does not fit in an int, which goes up to \
             1073741823\n",
            file = path(name, "py").display()
        ),
        "stderr"
    );
    assert_eq!(output.status.code(), Some(1), "exit code");
}

/// The zeros of a wide format take the separators of their groups.
#[test]
fn a_wide_format_groups_its_zeros() {
    same_as_cpython(
        "a_wide_format_groups_its_zeros",
        indoc! {"
            s = f'{-5:0300000,}'
            print(len(s), s[:12], s[-12:])
            s = f'{2.5:0300000_.2f}'
            print(len(s), s[:12], s[-12:])
        "},
    );
}

/// The format of `object` takes only an empty format, and the one of
/// `Enum` formats the `str` of the member as a `str`.
#[test]
fn the_format_of_an_object_without_its_own_raises() {
    same_as_the_runner(
        "the_format_of_an_object_without_its_own_raises",
        indoc! {r#"
            from dataclasses import dataclass
            from enum import Enum
            from typing import NamedTuple

            class A:
                pass

            class Cor(Enum):
                VERDE = 1

            @dataclass
            class P:
                x: int

            class T(NamedTuple):
                a: int

            def formatos() -> None:
                """
                >>> format([1], 'x')
                Traceback (most recent call last):
                TypeError: unsupported format string passed to list.__format__
                >>> format({1: 2}, '>3')
                Traceback (most recent call last):
                TypeError: unsupported format string passed to dict.__format__
                >>> format({1}, 's')
                Traceback (most recent call last):
                TypeError: unsupported format string passed to set.__format__
                >>> format((1, 2), '5')
                Traceback (most recent call last):
                TypeError: unsupported format string passed to tuple.__format__
                >>> format(A(), '5')
                Traceback (most recent call last):
                TypeError: unsupported format string passed to A.__format__
                >>> format(P(1), 'x')
                Traceback (most recent call last):
                TypeError: unsupported format string passed to P.__format__
                >>> format(T(1), 'x')
                Traceback (most recent call last):
                TypeError: unsupported format string passed to T.__format__
                >>> format(Cor.VERDE, 'x')
                Traceback (most recent call last):
                ValueError: Unknown format code 'x' for object of type 'str'
                >>> format(Cor.VERDE, '>12')
                '   Cor.VERDE'
                >>> format([1], '')
                '[1]'
                >>> format(T(1), '')
                'T(a=1)'
                """
        "#},
    );
}

#[test]
fn a_format_of_another_form_is_unsupported() {
    for (source, what) in [
        (
            indoc! {"
                class A:
                    def __format__(self, spec: str, extra: int = 0) -> str:
                        return spec
            "},
            "a __format__ other than (self, format_spec: str) -> str",
        ),
        (
            indoc! {"
                def f() -> None:
                    pass

                print(f'{f:>5}')
            "},
            "a format of this type: def f() -> None",
        ),
    ] {
        assert_eq!(unsupported(source), what, "{source}");
    }
}

/// A template of `str.format` that CPython does not read raises its
/// error, and so does a field without its argument.
#[test]
fn a_wrong_template_raises() {
    same_as_the_runner(
        "a_wrong_template_raises",
        indoc! {r#"
            def modelos() -> None:
                """
                >>> '{'.format(1)
                Traceback (most recent call last):
                ValueError: Single '{' encountered in format string
                >>> '}'.format(1)
                Traceback (most recent call last):
                ValueError: Single '}' encountered in format string
                >>> 'a}b'.format(1)
                Traceback (most recent call last):
                ValueError: Single '}' encountered in format string
                >>> '{0'.format(1)
                Traceback (most recent call last):
                ValueError: expected '}' before end of string
                >>> '{0!'.format(1)
                Traceback (most recent call last):
                ValueError: end of string while looking for conversion specifier
                >>> '{0!r'.format(1)
                Traceback (most recent call last):
                ValueError: unmatched '{' in format spec
                >>> '{0!rx}'.format(1)
                Traceback (most recent call last):
                ValueError: expected ':' after conversion specifier
                >>> '{0!x}'.format(1)
                Traceback (most recent call last):
                ValueError: Unknown conversion specifier x
                >>> '{0!é}'.format(1)
                Traceback (most recent call last):
                ValueError: Unknown conversion specifier \\xe9
                >>> '{0:'.format(1)
                Traceback (most recent call last):
                ValueError: unmatched '{' in format spec
                >>> '{0:{'.format(1)
                Traceback (most recent call last):
                ValueError: unmatched '{' in format spec
                >>> '{a{}'.format(1)
                Traceback (most recent call last):
                ValueError: unexpected '{' in field name
                >>> '{}{0}'.format(1, 2)
                Traceback (most recent call last):
                ValueError: cannot switch from automatic field numbering to manual field specification
                >>> '{0}{}'.format(1, 2)
                Traceback (most recent call last):
                ValueError: cannot switch from manual field specification to automatic field numbering
                >>> '{2}'.format(1, 2)
                Traceback (most recent call last):
                IndexError: Replacement index 2 out of range for positional args tuple
                >>> '{}{}{}'.format(1, 2)
                Traceback (most recent call last):
                IndexError: Replacement index 2 out of range for positional args tuple
                >>> '{x}'.format(1)
                Traceback (most recent call last):
                KeyError: 'x'
                >>> '{x}'.format(1, y=2)
                Traceback (most recent call last):
                KeyError: 'x'
                >>> '{99999999999999999999}'.format(1)
                Traceback (most recent call last):
                ValueError: Too many decimal digits in format string
                >>> '{}{99999999999999999999}'.format(1)
                Traceback (most recent call last):
                ValueError: Too many decimal digits in format string
                >>> '{0:{1:{2}}}'.format(1, 2, 3)
                Traceback (most recent call last):
                ValueError: Max string recursion exceeded
                >>> '{:{}}'.format(5)
                Traceback (most recent call last):
                IndexError: Replacement index 1 out of range for positional args tuple
                >>> '{0:q}'.format(1)
                Traceback (most recent call last):
                ValueError: Unknown format code 'q' for object of type 'int'
                >>> '{:>{}}'.format('a')
                Traceback (most recent call last):
                IndexError: Replacement index 1 out of range for positional args tuple
                >>> '{0} {1:{9}}'.format(1, 2)
                Traceback (most recent call last):
                IndexError: Replacement index 9 out of range for positional args tuple
                >>> '{{}}{{'.format()
                '{}{'
                >>> '{00}{01}'.format('a', 'b')
                'ab'
                >>> '{ x}'.format(x=1)
                Traceback (most recent call last):
                KeyError: ' x'
                >>> '{!r}'.format('a')
                "'a'"
                >>> '{0!s:>4}{0!a:>6}'.format('é')
                "   é'\\\\xe9'"
                >>> '{:}'.format(None)
                'None'
                >>> '{!r:>6}'.format(None)
                '  None'
                >>> '{0!}'.format(1)
                Traceback (most recent call last):
                ValueError: unmatched '{' in format spec
                >>> '{!:}'.format(1)
                Traceback (most recent call last):
                ValueError: Unknown conversion specifier :
                """
        "#},
    );
}

/// A literal template of `str.format` takes its arguments by position, by
/// number and by name, and each argument runs once, before the template.
#[test]
fn a_literal_template_formats_its_arguments() {
    same_as_cpython(
        "a_literal_template_formats_its_arguments",
        indoc! {"
            def f(n: int) -> int:
                print('f', n)
                return n

            print('{} e {:.1f}'.format(1, 2.0))
            print('{0}{1}{0}|{nome:>5}|{x!r}|{x!s:^7}|{0:{w}.{p}f}'.format(3.14159, f(2), nome='Ana', x='a', w=8, p=f(3)))
            print('{:{}}|{:{}{}}'.format('a', 3, 7, '>', 4))
            print('sem campos {{}}'.format(f(9)), 'nada'.format())
            print('{0}{0}'.format([1, 2]), '{}'.format(None), '{:>4}'.format(True))
            print('ab' 'c{}'.format(1))
        "},
    );
}

#[test]
fn a_template_that_is_not_a_literal_is_unsupported() {
    for (source, what) in [
        (
            indoc! {"
                t = '{}'
                print(t.format(1))
            "},
            "str.format with a template that is not a literal",
        ),
        (
            indoc! {"
                print('{0.real}'.format(1))
            "},
            "a field of str.format with an attribute or an index",
        ),
        (
            indoc! {"
                print('{٠}'.format(1))
            "},
            "a field of str.format whose name may be a number",
        ),
    ] {
        assert_eq!(unsupported(source), what, "{source}");
    }
}

/// Two formats of the same union share a function, and the error of each
/// one gives the line of its own format.
#[test]
fn a_union_format_raises_at_its_line() {
    same_as_cpython(
        "a_union_format_raises_at_its_line",
        indoc! {"
            def f(x: int | str, spec: str) -> str:
                return format(x, spec)

            def g(x: int | str) -> str:
                return f'{x:q}'

            print(f(1, 'd'), f('a', 's'))
            print(g('a'))
        "},
    );
}
