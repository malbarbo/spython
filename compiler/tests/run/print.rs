//! `print` and what a statement of an expression writes.

use std::fs::File;
use std::process::Stdio;

use indoc::{formatdoc, indoc};

use super::{
    compile, merges_as_cpython, path, same_as_cpython, stops_at_the_int_limit, succeeds_as_cpython,
    unsupported, writes_as_cpython,
};

#[test]
fn an_empty_program_prints_nothing() {
    same_as_cpython("an_empty_program_prints_nothing", "");
}

#[test]
fn print_writes_a_str_and_a_newline() {
    same_as_cpython(
        "print_writes_a_str_and_a_newline",
        indoc! {"
        print('olá')
    "},
    );
}

#[test]
fn print_without_arguments_writes_a_newline() {
    same_as_cpython(
        "print_without_arguments_writes_a_newline",
        indoc! {"
        print()
    "},
    );
}

#[test]
fn print_separates_its_arguments_with_a_space() {
    same_as_cpython(
        "print_separates_its_arguments_with_a_space",
        indoc! {"
            print('a', '', 'ção', '日本', '😀')
            print('a')
        "},
    );
}

#[test]
fn print_writes_a_str_longer_than_the_buffer() {
    let text: String = "ab€😀".repeat(20_000);
    same_as_cpython(
        "print_writes_a_str_longer_than_the_buffer",
        &formatdoc! {"
            print('{text}', '{text}')
            print('{text}')
        "},
    );
}

#[test]
fn a_str_expression_as_a_statement_prints_nothing() {
    same_as_cpython(
        "a_str_expression_as_a_statement_prints_nothing",
        indoc! {"
            'nada'
            print('nada')
            'nada'
        "},
    );
}

#[test]
fn a_literal_keeps_its_code_points_at_each_width() {
    let many: String = (0..300).map(|i| format!("'w{i}', ")).collect();
    same_as_cpython(
        "a_literal_keeps_its_code_points_at_each_width",
        &formatdoc! {"
            from dataclasses import dataclass
            from enum import Enum, StrEnum


            class Cor(Enum):
                AZUL = 'azul é'
                VERDE = '绿 🌿'


            class Tom(StrEnum):
                CLARO = 'clàro'


            @dataclass
            class P:
                nome: str = 'ÿ\\x00\\x7f\\x80'


            textos = ['', 'a', 'é', 'ação', '\\xff', 'Ā', '中文', '🐍', 'x🐍é', {many}]
            print(textos[:9], [len(t) for t in textos[:9]], len(textos), textos[-1])
            print([ord(c) for c in ''.join(textos[:9])])
            print(Cor.AZUL.value, Cor.VERDE.value, Tom.CLARO, Tom.CLARO == 'clàro', P())
            print('é' == textos[2], 'w299' in textos, 'ação'[1:])
        "},
    );
}

#[test]
fn a_str_with_the_replacement_character_prints_it() {
    same_as_cpython(
        "a_str_with_the_replacement_character_prints_it",
        indoc! {"
            a = '\\ufffd'
            b = 'x\\N{REPLACEMENT CHARACTER}y'
            c = '\u{fffd}'
            d = '\\\\ud800\\ufffd'
            print(len(a), len(b), len(c), a == c, d, ascii(a + b + c + d))
            print(f'{a}\\ufffd!', 'a{}'.format('\\ufffd'), '\\ufffd%s' % 1)
        "},
    );
}

#[test]
fn a_str_with_the_escape_of_a_surrogate_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            print('\\ud800')
        "}),
        "a str with the escape of a surrogate"
    );
    assert_eq!(
        unsupported(indoc! {"
            print(f'\\U0000dfff {1}')
        "}),
        "a str with the escape of a surrogate"
    );
}

#[test]
fn print_to_a_file_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            class Escrita:
                def write(self, s: str) -> int:
                    return len(s)


            print('a', file=Escrita())
        "}),
        "print to a file"
    );
}

#[test]
fn print_evaluates_every_argument_before_it_writes() {
    stops_at_the_int_limit(
        "print_evaluates_every_argument_before_it_writes",
        indoc! {"
            print('a', 1073741823 + 1)
        "},
        "",
        1,
        "    print('a', 1073741823 + 1)\n               ~~~~~~~~~~~^~~\n",
        "1073741824",
    );
}

/// The output waits in the buffers, so the error comes at the exit.
#[test]
#[cfg(target_os = "linux")]
fn print_to_a_full_device_fails_at_the_exit() {
    writes_as_cpython(
        "print_to_a_full_device_fails_at_the_exit",
        indoc! {"
            def show(s: str) -> None:
                print(s, s)


            show('a')
        "},
        full_device,
    );
}

/// The `print` of 5000 bytes passes the 8192 of the `TextIOWrapper`, so
/// the text before it goes to the `BufferedWriter`, which writes it at
/// once, as it is larger than the 4096 of a block.
#[test]
#[cfg(target_os = "linux")]
fn print_raises_os_error_when_the_buffers_go_to_a_full_device() {
    writes_as_cpython(
        "print_raises_os_error_when_the_buffers_go_to_a_full_device",
        indoc! {"
            def show(n: int) -> None:
                print('x' * n)


            show(4000)
            show(95)
            show(1)
            show(5000)
            show(10000)
        "},
        full_device,
    );
}

/// A `print` with 8192 bytes or more goes to the host on its own.
#[test]
#[cfg(target_os = "linux")]
fn a_long_print_raises_os_error_on_a_full_device() {
    writes_as_cpython(
        "a_long_print_raises_os_error_on_a_full_device",
        indoc! {"
            print('a')
            print('é' * 5000)
            print('b')
        "},
        full_device,
    );
}

#[test]
#[cfg(target_os = "linux")]
fn the_exit_fails_on_a_full_device_after_a_traceback() {
    writes_as_cpython(
        "the_exit_fails_on_a_full_device_after_a_traceback",
        indoc! {"
            print('a')
            print(1 // 0)  # ty: ignore[division-by-zero]
        "},
        full_device,
    );
}

#[cfg(target_os = "linux")]
fn full_device() -> Stdio {
    Stdio::from(File::create("/dev/full").expect("/dev/full"))
}

/// The first program fails in the flush of the exit, and the second one in
/// a `print`.
#[test]
fn print_to_a_closed_pipe_raises_broken_pipe_error() {
    let closed_pipe = || {
        let (reader, writer) = std::io::pipe().expect("a pipe");
        drop(reader);
        Stdio::from(writer)
    };
    writes_as_cpython(
        "print_to_a_closed_pipe_at_the_exit",
        indoc! {"
            print('a')
        "},
        closed_pipe,
    );
    writes_as_cpython(
        "print_to_a_closed_pipe_in_a_loop",
        indoc! {"
            for i in range(20000):
                print(i)
        "},
        closed_pipe,
    );
}

/// The writes go through both buffers of CPython, in each of their paths.
#[test]
fn a_long_output_arrives_whole_and_in_order() {
    same_as_cpython(
        "a_long_output_arrives_whole_and_in_order",
        indoc! {"
            i = 0
            while i < 3000:
                print(i, 'é' * (i % 7), i * i)
                if i % 1000 == 999:
                    print('ã' * 5000)
                    print('x' * 20000, i)
                i += 1
        "},
    );
}

/// CPython flushes the standard output before it writes the traceback.
#[test]
fn the_traceback_comes_after_the_output_in_one_pipe() {
    merges_as_cpython(
        "the_traceback_comes_after_the_output_in_one_pipe",
        indoc! {"
            print('a')
            print(1 // 0)  # ty: ignore[division-by-zero]
        "},
    );
}

/// Each argument of `print` takes a temporary local, and so do an `and`,
/// a chain of comparisons, a repetition and an index. A function has at
/// most 50000 locals. A module this large takes minutes in wasmtime, so
/// the test only compiles it.
#[test]
fn many_prints_reuse_their_locals() {
    let head = indoc! {"
        s = 'ab'
        n = 1
    "};
    let args = "n, ".repeat(1000);
    let line = format!("print(n and 2, 0 < n < 2, 2 * s, s[0], {args})\n");
    let source = format!("{head}{}", line.repeat(50));
    compile(&source, &path("many_prints_reuse_their_locals", "py"))
        .expect("the program to compile");
}

/// `print` takes `sep`, `end`, `flush` and a `file` of `None`, and a `*xs`.
/// It writes the `sep` before it converts a value, so a `__str__` that
/// prints writes after the `sep`.
#[test]
fn print_takes_sep_end_flush_and_star_args() {
    same_as_cpython(
        "print_takes_sep_end_flush_and_star_args",
        indoc! {r#"
            class P:
                def __str__(self) -> str:
                    print("[str]", end="")
                    return "p"


            def efeito(s: str) -> str:
                print("efeito", s)
                return s


            xs = [1, 2, 3]
            print()
            print(1, "a", 2.5, None, True, [1, 2], (3, "x"), P())
            print(1, 2, sep="-", end="!\n")
            print(1, 2, sep=None, end=None)
            print("a", sep="", end="", flush=True)
            print()
            print(*xs)
            print(0, *xs, 4, sep=",")
            print(*xs, sep=efeito(":"))
            print(efeito("a"), sep=efeito("b"), end=efeito("c\n"))
            print("x", file=None)
            o: object = 3
            print(o, o, P(), sep="|")
        "#},
    );
}

/// `print` writes the `str` of each item of a `*xs`, so the module has the
/// `str` of the classes of the items. Each program has one `print`, since
/// another one could ask for the `str` that this one needs.
#[test]
fn print_unpacks_objects() {
    let head = indoc! {"
        from enum import Enum


        class C(Enum):
            A = 1
            B = 2


        class P:
            def __str__(self) -> str:
                return 'p'


    "};
    let programs = [
        "print(*C)\n",
        "print(*[C.A, C.B], sep=', ', end='.\\n')\n",
        "print(0, *[P()], *(C.A, 2))\n",
        "xs: list[object] = [C.A, P(), (1, C.B)]\nprint(*xs)\n",
        "print(*enumerate(C))\n",
        "print(*reversed([C.A]), *enumerate(C))\n",
        "print(*{C.A: 1, C.B: 2})\n",
        "print(*{C.A: P}.keys())\n",
        "print(*{1: C.B}.items())\n",
        "print(*{1: C.B}.values())\n",
        "print(*(c for c in C))\n",
        "print(*zip([C.A], ['a']))\n",
        indoc! {"
            def f(*args: C) -> None:
                print(*args)


            f(C.A, C.B)
        "},
        indoc! {"
            def f[T](*args: T) -> None:
                print(*args)


            f(C.A)
            f(P(), P())
            f((1, 'x'))
        "},
    ];
    for (i, program) in programs.iter().enumerate() {
        succeeds_as_cpython(
            &format!("print_unpacks_objects_{i}"),
            &format!("{head}{program}"),
        );
    }
}

/// The tuples that an iterator of the prelude gives are not of the class
/// that the type of its items has.
#[test]
fn print_unpacks_tuples_of_the_prelude() {
    let programs = [
        "print(*zip([1], ['a']))\n",
        "print(*enumerate(['a']))\n",
        "print(*{1: 'a'}.items())\n",
        "print(0, *zip([1], [2.5]), sep='-')\n",
    ];
    for (i, program) in programs.iter().enumerate() {
        succeeds_as_cpython(&format!("print_unpacks_tuples_{i}"), program);
    }
}
