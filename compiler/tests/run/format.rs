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
                print(format(n), format(n, ''), format(n, 'd'), format(n, '5'), format(n, '<6'))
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

/// `=` writes the text of the field, and then the `repr` of the value
/// when the field has neither a conversion nor a format.
#[test]
fn a_field_with_an_equals_sign_writes_its_text() {
    same_as_cpython(
        "a_field_with_an_equals_sign_writes_its_text",
        indoc! {"
            x = 2.5
            nome = 'Ana'
            print(f'{x=}|{ x = }|{x=:>6}|{x=!s}|{nome=}|{nome = !s:>5}|{x + 1=}|{len(nome)=:03}')
        "},
    );
}

#[test]
fn a_format_that_raises_has_the_frame_of_the_line() {
    for (name, source) in [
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

#[test]
fn a_format_of_a_function_is_unsupported() {
    let source = indoc! {"
        def f() -> None:
            pass

        print(f'{f:>5}')
    "};
    assert_eq!(unsupported(source), "a format of this type");
}
