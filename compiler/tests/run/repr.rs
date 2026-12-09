//! `repr` of each type.

use std::path::Path;

use indoc::{formatdoc, indoc};

use super::{compile, path, run, same_as_cpython, unsupported_at};

#[test]
fn repr_of_a_number_follows_python() {
    same_as_cpython(
        "repr_of_a_number_follows_python",
        indoc! {"
            n = -12
            x = 2.5
            inf = 1e308 * 10.0
            print(repr(0), repr(n), repr(1073741823), repr(True), repr(n < 0 and x < 0.0))
            print(repr(x), repr(1e16), repr(-0.0), repr(1 / 3), repr(5e-324), repr(inf), repr(inf - inf))
            print(repr(n) + '!' + repr(x), len(repr(1.0)), len(repr(n)), repr(x) == '2.5')
        "},
    );
}

#[test]
fn ascii_escapes_the_repr_past_ascii() {
    same_as_cpython(
        "ascii_escapes_the_repr_past_ascii",
        indoc! {"
            class P:
                nome: str

                def __init__(self, nome: str) -> None:
                    self.nome = nome

                def __repr__(self) -> str:
                    return 'P(' + repr(self.nome) + ')'


            print(ascii('á'), ascii('abc'), ascii('ação\\n\\t\\'\"'), ascii('\\U0001f600 €'), ascii('\\x85\\xff'))
            print(ascii(1), ascii(2.5), ascii(True), ascii([1, 2]), ascii(['é', 'x']))
            print(ascii(P('João')), ascii([P('ç')]), ascii({'á': 1}))
        "},
    );
}

#[test]
fn repr_of_a_union_tests_the_type_of_the_value() {
    same_as_cpython(
        "repr_of_a_union_tests_the_type_of_the_value",
        indoc! {r#"
            from dataclasses import dataclass
            from enum import Enum


            class Cor(Enum):
                AZUL = 'azul'


            @dataclass
            class P:
                x: int | str
                s: str | None
                q: 'P | Cor | None'


            def f() -> None:
                pass


            def pick(i: int) -> int | float | bool | str | None:
                if i == 0:
                    return 1
                if i == 1:
                    return 2.5
                if i == 2:
                    return True
                if i == 3:
                    return "it's"
                return None


            print(repr(f()), repr(pick(0)), repr(pick(1)), repr(pick(2)), repr(pick(3)), repr(pick(4)))
            s: str | None = 'a'
            print(repr(s), f'{s!r}', f'{pick(3)!r}')
            s = None
            print(repr(s), f'{s!r}')
            p = P('x', None, P(1, 'b', Cor.AZUL))
            print(p, repr(p))
        "#},
    );
}

#[test]
fn repr_of_a_str_follows_python() {
    same_as_cpython(
        "repr_of_a_str_follows_python",
        indoc! {r#"
            print(repr(''), repr('abc'), repr("it's"), repr('say "hi"'), repr('\'"'), repr("''"))
            print(repr('a\tb\nc\rd\\e'), repr('\x00\x01\x1f\x7f'), repr('\x80\xa0\xad\xff'))
            print(repr('ação'), repr('\u0100\u2028\u200b\ufeff'), repr('\U0001f600\U000e0001\U0010ffff'))
            print(repr(' ~'), repr('\u3000\u00a0'), repr('日本語'), repr('\u0378'))
            s = 'a' + "'" * 2
            print(repr(s), len(repr(s)), repr(repr(s)), repr(s + '"'))
            print(repr('x' * 3) + repr(1) + repr(''))
        "#},
    );
}

#[test]
fn repr_of_a_str_or_none_leaves_out_the_repr_of_the_classes() {
    let program = |t: &str| {
        formatdoc! {r#"
            from dataclasses import dataclass


            @dataclass
            class P:
                x: int
                y: float
                nome: str


            @dataclass
            class Q:
                p: P
                n: int


            def f(s: {t}) -> str:
                return repr(s)


            p = Q(P(1, 2.5, 'a'), 3)
            print(f('a'), p.n)
        "#}
    };
    let size = |t| {
        compile(&program(t), Path::new("size.py"))
            .expect("the program to compile")
            .bytes
            .len()
    };
    let (str, or_none) = (size("str"), size("str | None"));
    assert!(or_none < str + 200, "{str} and {or_none}");
}

#[test]
fn the_repr_of_a_function_is_unsupported_where_the_code_asks_for_it() {
    let source = indoc! {"
        from dataclasses import dataclass
        from typing import Callable


        @dataclass
        class Passo:
            f: Callable[[int], int]


        def dobro(x: int) -> int:
            return 2 * x


        print(PLACE)
    "};
    for (place, code) in [
        ("repr(dobro)", "repr(dobro)"),
        ("Passo(dobro)", "print(Passo(dobro))"),
        ("[Passo(dobro)]", "print([Passo(dobro)])"),
        ("[dobro]", "print([dobro])"),
        ("f'{[dobro]}'", "{[dobro]}"),
        ("f'{ {1: dobro} }'", "{ {1: dobro} }"),
        ("str({1: dobro})", "str({1: dobro})"),
        ("repr([[dobro]])", "repr([[dobro]])"),
    ] {
        assert_eq!(
            unsupported_at(&source.replace("PLACE", place)),
            ("the repr of a function".to_owned(), code)
        );
    }
}

/// A union that may hold a function stops the program at the `repr` of
/// the function.
#[test]
fn the_repr_of_a_union_with_a_function_stops_at_the_function() {
    let name = "the_repr_of_a_union_with_a_function_stops_at_the_function";
    let output = run(
        name,
        indoc! {"
            from typing import Callable


            def cb(s: str) -> str:
                return s


            def check(tdef: tuple[str, str] | tuple[str, Callable[[str], str]] | str) -> None:
                print(f'rule {tdef!r}', str(tdef))


            check('a')
            check(('a', 'b'))
            check(('a', cb))
        "},
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "rule 'a' a\nrule ('a', 'b') ('a', 'b')\n",
        "stdout"
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        format!(
            "Traceback (most recent call last):\n  \
             File \"{file}\", line 14, in <module>\n    \
             check(('a', cb))\n    \
             ~~~~~^^^^^^^^^^^\n  \
             File \"{file}\", line 9, in check\n    \
             print(f'rule {{tdef!r}}', str(tdef))\n                 \
             ^^^^^^^^\n\
             spython: a function has no str, because spython gives it no address\n",
            file = path(name, "py").display()
        ),
        "stderr"
    );
    assert_eq!(output.status.code(), Some(1), "exit code");
}

/// The `repr` of a uniform value takes no class whose `repr` needs the
/// `repr` of a function, so a program that has one writes the rest.
#[test]
fn the_repr_of_a_union_leaves_out_a_class_of_functions() {
    same_as_cpython(
        "the_repr_of_a_union_leaves_out_a_class_of_functions",
        indoc! {"
            from dataclasses import dataclass
            from typing import Callable


            @dataclass
            class Passo:
                f: Callable[[int], int]


            def dobro(x: int) -> int:
                return 2 * x


            fs = [dobro]
            p = Passo(dobro)
            xs: list[int | str] = [1, 'a']
            print(xs, fs[0](2), len([p]))
        "},
    );
}

/// A uniform value that holds a list of functions stops the program at
/// its `repr`.
#[test]
fn the_repr_of_a_union_stops_at_a_list_of_functions() {
    let name = "the_repr_of_a_union_stops_at_a_list_of_functions";
    let output = run(
        name,
        indoc! {"
            def dobro(x: int) -> int:
                return 2 * x


            xs: list[object] = [1, [dobro]]
            print(len(xs))
            print(xs)
        "},
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "2\n", "stdout");
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        format!(
            "Traceback (most recent call last):\n  \
             File \"{file}\", line 7, in <module>\n    \
             print(xs)\n    \
             ~~~~~^^^^\n\
             spython: a function has no str, because spython gives it no address\n",
            file = path(name, "py").display()
        ),
        "stderr"
    );
    assert_eq!(output.status.code(), Some(1), "exit code");
}
