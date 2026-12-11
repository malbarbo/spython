//! The module `sys` of the prelude, as a program sees it.

use indoc::indoc;

use super::{Input, compile_file, merges_as_cpython_file, path, refused, same_as_cpython_with};

#[test]
fn argv_has_the_path_of_the_program_and_its_arguments() {
    let source = indoc! {"
        import sys

        print(sys.argv[1:], len(sys.argv), sys.argv[0].endswith('.py'))
    "};
    same_as_cpython_with("sys_argv_empty", source, Input::default());
    let args = ["um", "ação", "-l", "2", ""];
    same_as_cpython_with(
        "sys_argv_args",
        source,
        Input {
            args: &args,
            ..Input::default()
        },
    );
}

#[test]
fn argv_is_one_list() {
    let source = indoc! {"
        import sys


        def first() -> str:
            return sys.argv.pop(0)


        name = first()
        print(sys.argv, name == sys.argv[0])
        args = sys.argv
        args.append('x')
        print(sys.argv)
    "};
    same_as_cpython_with(
        "sys_argv_pop",
        source,
        Input {
            args: &["a", "b"],
            ..Input::default()
        },
    );
}

/// A module imports from WASI only the functions that its program calls.
#[test]
fn a_module_imports_only_the_functions_of_wasi_that_it_calls() {
    for (name, source, args, stdin) in [
        ("sys_imports_none", "print(1)\n", false, false),
        (
            "sys_imports_unread",
            "import sys\n\nsys.stdout.write('a')\n",
            false,
            false,
        ),
        (
            "sys_imports_argv",
            "import sys\n\nprint(sys.argv[1:])\n",
            true,
            false,
        ),
        (
            "sys_imports_stdin",
            "import sys\n\nprint(sys.stdin.read())\n",
            false,
            true,
        ),
    ] {
        let file = path(name, "py");
        std::fs::write(&file, source).expect("the program written to disk");
        let module = compile_file(&file).expect("the program to compile");
        let imports = imports(&module.bytes);
        let has = |name: &str| imports.iter().any(|import| import == name);
        assert_eq!(has("args_get"), args, "{source}");
        assert_eq!(has("args_sizes_get"), args, "{source}");
        assert_eq!(has("fd_read"), stdin, "{source}");
    }
}

/// The names of the functions that `module` imports.
fn imports(module: &[u8]) -> Vec<String> {
    let mut names = Vec::new();
    for payload in wasmparser::Parser::new(0).parse_all(module) {
        if let wasmparser::Payload::ImportSection(section) = payload.expect("a valid module") {
            for import in section.into_imports() {
                names.push(import.expect("an import").name.to_owned());
            }
        }
    }
    names
}

#[test]
fn a_write_to_stdout_shares_the_buffer_of_print() {
    let source = indoc! {r"
        import sys

        n = sys.stdout.write('a')
        print('b', end='')
        m = sys.stdout.write('c\n')
        print(n, m, sys.stdout.write(''), sys.stdout.write('ação\r\n'))
    "};
    same_as_cpython_with("sys_stdout_write", source, Input::default());
}

#[test]
fn a_write_to_stderr_goes_before_the_traceback() {
    let source = indoc! {r"
        import sys

        print(sys.stderr.write('x'), sys.stderr.write('y\n'))
        sys.stderr.write('z\r')
        sys.stderr.write('w')
        raise ValueError('v')
    "};
    same_as_cpython_with("sys_stderr_write", source, Input::default());
}

/// `sys.stderr` flushes at a write with a `\n` or a `\r`, and the standard
/// output of a pipe waits for the end of the program.
#[test]
fn a_write_to_stderr_flushes_at_a_line() {
    let source = indoc! {r"
        import sys

        sys.stderr.write('x')
        print('p')
        sys.stderr.write('y\n')
        print('q')
        sys.stderr.write('z')
        sys.stderr.write('\r')
        sys.stderr.write('w')
        print('r')
        sys.stderr.write('end')
    "};
    merges_as_cpython_file("sys_stderr_lines", source);
}

/// CPython flushes the standard error and then the standard output after
/// the code of the module, before it writes the traceback or the text of a
/// `SystemExit`.
#[test]
fn the_end_of_the_module_flushes_stderr_first() {
    for (name, end) in [
        ("sys_end_normal", "print('q')"),
        ("sys_end_raise", "raise ValueError('v')"),
        ("sys_end_exit", "raise SystemExit('bye')"),
        ("sys_end_exit_code", "raise SystemExit(3)"),
    ] {
        let source = format!("import sys\n\nprint('p')\nsys.stderr.write('w')\n{end}\n");
        merges_as_cpython_file(name, &source);
    }
}

#[test]
fn read_gives_the_text_of_the_standard_input() {
    let source = indoc! {"
        import sys

        text = sys.stdin.read()
        print(repr(text), len(text), text.split())
        print(repr(sys.stdin.read()))
    "};
    for (name, stdin) in [
        ("sys_stdin_ascii", "one two\nthree\n".as_bytes()),
        ("sys_stdin_accents", "ação é 😀 ü\n".as_bytes()),
        ("sys_stdin_crlf", b"a\r\nb\r\n".as_slice()),
        ("sys_stdin_empty", b"".as_slice()),
    ] {
        same_as_cpython_with(
            name,
            source,
            Input {
                stdin,
                ..Input::default()
            },
        );
    }
}

/// The input is longer than one read of the host.
#[test]
fn read_gives_a_long_input_whole() {
    let source = indoc! {"
        import sys

        lines = sys.stdin.read().splitlines()
        print(len(lines), lines[0], lines[-1])
    "};
    let stdin: String = (0..20000).map(|i| format!("linha {i} ação\n")).collect();
    let input = Input {
        stdin: stdin.as_bytes(),
        ..Input::default()
    };
    same_as_cpython_with("sys_stdin_long", source, input);
}

/// The invalid inputs, with the errors of CPython 3.13.5.
const INVALID: [&[u8]; 12] = [
    b"ab\xff",
    b"ab\xe0\x80z",
    b"ab\xed\xa0\x80",
    b"ab\xe2\x82",
    b"ab\xe2\x82z",
    b"ab\xc3",
    b"ab\xc0\x80",
    b"ab\xf4\x90\x80\x80",
    b"ab\xf0\x80\x80\x80",
    b"ab\xf0\x9f\x98",
    b"ab\xf0\x9f\x98z",
    b"\x80'\"\\\t\n\r\x7f~ \xc3\xa9",
];

#[test]
fn invalid_utf_8_raises_unicode_decode_error() {
    let source = indoc! {"
        import sys

        try:
            sys.stdin.read()
        except UnicodeDecodeError as e:
            print(repr(e))
            print(str(e))
            print(e.encoding, e.start, e.end, e.reason)
            print(type(e), isinstance(e, ValueError), isinstance(e, UnicodeError))
    "};
    for (i, stdin) in INVALID.into_iter().enumerate() {
        let input = Input {
            stdin,
            ..Input::default()
        };
        same_as_cpython_with(&format!("sys_stdin_invalid_{i}"), source, input);
    }
}

#[test]
fn an_uncaught_unicode_decode_error_has_the_frame_of_codecs() {
    let source = indoc! {"
        import sys


        def read() -> str:
            return sys.stdin.read()


        print('start')
        text = read()
    "};
    for (name, stdin) in [
        ("sys_stdin_uncaught_byte", INVALID[0]),
        ("sys_stdin_uncaught_bytes", INVALID[4]),
    ] {
        let input = Input {
            stdin,
            ..Input::default()
        };
        same_as_cpython_with(name, source, input);
    }
}

#[test]
fn except_value_error_catches_unicode_decode_error() {
    let source = indoc! {"
        import sys

        try:
            text = sys.stdin.read()
        except ValueError as e:
            print('ValueError', e)
    "};
    let input = Input {
        stdin: INVALID[5],
        ..Input::default()
    };
    same_as_cpython_with("sys_stdin_value_error", source, input);
}

/// The compiler has no `bytes`, so it refuses `object` of the error, and
/// the program does not get an `AttributeError` when it runs.
#[test]
fn the_object_of_a_unicode_decode_error_is_refused() {
    let source = indoc! {"
        import sys

        try:
            sys.stdin.read()
        except UnicodeDecodeError as e:
            print(e.object)
    "};
    let file = path("sys_stdin_object", "py");
    std::fs::write(&file, source).expect("the program written to disk");
    assert_eq!(
        refused(compile_file(&file)).what,
        "this attribute of an object"
    );
}
