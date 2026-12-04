//! `SystemExit`, which ends the program with its code when nothing
//! catches it.

use std::fs;

use engine::Level;
use indoc::{formatdoc, indoc};

use super::corpus::{Outcome, run_at};
use super::doctests::same_as_the_runner;
use super::{compile, cpython, deno, path, run, same_as_cpython, wasmtime};

/// An uncaught `SystemExit` writes nothing for a code of `None` or of an
/// `int`, and ends with the code. Linux keeps the low 8 bits of the code.
/// A code of another type goes to the standard error, and the program
/// ends with 1.
#[test]
fn an_uncaught_system_exit_ends_the_program_with_its_code() {
    let args = [
        "", "None", "0", "3", "True", "False", "256", "-256", "'bye'", "''", "1, 2", "4.5",
    ];
    for (i, args) in args.iter().enumerate() {
        same_as_cpython(
            &format!("an_uncaught_system_exit_ends_the_program_with_its_code_{i}"),
            &formatdoc! {"
                print('before')
                raise SystemExit({args})
            "},
        );
    }
}

/// A `str` of the code that raises leaves the line empty, as
/// `_Py_HandleSystemExit` of CPython clears the error.
#[test]
fn a_code_whose_str_raises_writes_an_empty_line() {
    same_as_cpython(
        "a_code_whose_str_raises_writes_an_empty_line",
        indoc! {"
            class Code:
                def __str__(self) -> str:
                    print('str')
                    raise ValueError('no')


            raise SystemExit(Code())
        "},
    );
}

/// A handler sees the `code` of a `SystemExit`, which `except Exception`
/// does not catch, and a `finally` runs before the program ends. A class
/// of the program that descends from `SystemExit` gets the code from the
/// `__init__` of `SystemExit`, or keeps `None` when its own `__init__` does
/// not call it.
#[test]
fn a_handler_sees_the_code_and_a_finally_runs_before_the_end() {
    same_as_cpython(
        "a_handler_sees_the_code_and_a_finally_runs_before_the_end",
        indoc! {"
            class Done(SystemExit):
                pass


            class Twice(SystemExit):
                def __init__(self, code: int) -> None:
                    super().__init__(code, code * 2)


            class Quiet(SystemExit):
                def __init__(self) -> None:
                    print('quiet')


            for e in [SystemExit(), SystemExit(3), SystemExit('m'), SystemExit(1, 2)]:
                print(e.code, repr(e), str(e))
            for e in [Done(4), Twice(5), Quiet()]:
                print(type(e).__name__, e.code, repr(e))
            print(type(Done(1))(7).code)
            try:
                raise SystemExit
            except SystemExit as e:
                print('caught', e.code)
            try:
                try:
                    raise SystemExit(2)
                except Exception:
                    print('wrong')
            except BaseException as e:
                print('right', isinstance(e, SystemExit), repr(e))
            try:
                raise Done('done')
            finally:
                print('finally')
        "},
    );
}

/// The code goes to `proc_exit` as CPython gives it. deno ends with it,
/// and wasmtime refuses a code from 126 on.
#[test]
fn a_code_from_126_on_ends_deno_as_cpython() {
    for (i, code) in ["126", "255", "-1"].iter().enumerate() {
        let name = format!("a_code_from_126_on_ends_deno_as_cpython_{i}");
        let source = formatdoc! {"
            print('before')
            raise SystemExit({code})
        "};
        let module = compile(&source, &path(&name, "py")).expect("the program to compile");
        let host = wasmtime(&name, &module, None);
        assert!(
            String::from_utf8_lossy(&host.stderr)
                .contains("exit with invalid exit status outside of [0..126)"),
            "the error of wasmtime"
        );
        let ours = deno(&name);
        let theirs = cpython(&name, &source);
        assert_eq!(ours.stdout, theirs.stdout, "stdout");
        assert_eq!(ours.stderr, theirs.stderr, "stderr");
        assert_eq!(ours.status.code(), theirs.status.code(), "exit code");
    }
}

/// A `SystemExit` before the doctests ends the file with 1, after its text,
/// as the runner of the engine ends it. An example catches a `SystemExit`
/// as any other exception.
#[test]
fn a_system_exit_before_the_doctests_ends_the_file() {
    let doc = indoc! {"
        def f(code: int) -> int:
            '''
            >>> f(1)
            1
            >>> f(3)
            Traceback (most recent call last):
            ...
            SystemExit: 3
            '''
            if code > 1:
                raise SystemExit(code)
            return code


    "};
    same_as_the_runner("a_system_exit_before_the_doctests_ends_the_file_0", doc);
    for (i, args) in ["", "0", "3", "'bye'"].iter().enumerate() {
        same_as_the_runner(
            &format!("a_system_exit_before_the_doctests_ends_the_file_{}", i + 1),
            &format!("{doc}print('before')\nraise SystemExit({args})\n"),
        );
    }
}

/// A limit of spython in the `str` of the code ends the program in place
/// of the exit.
#[test]
fn a_limit_in_the_str_of_the_code_ends_the_program() {
    let name = "a_limit_in_the_str_of_the_code_ends_the_program";
    let output = run(
        name,
        indoc! {"
            class Code:
                def __str__(self) -> str:
                    print('str')
                    return str(1 << 40)


            raise SystemExit(Code())
        "},
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "str\n", "stdout");
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        format!(
            "Traceback (most recent call last):\n  \
             File \"{}\", line 4, in __str__\n    \
             return str(1 << 40)\n               ~~^^~~~\n\
             spython: the result of << does not fit in an int, \
             which goes from -1073741824 to 1073741823\n",
            path(name, "py").display()
        ),
        "stderr"
    );
    assert_eq!(output.status.code(), Some(1), "exit code");
}

/// `exit` and `quit` raise `SystemExit` with their argument, so `exit()`
/// gives a `SystemExit` whose code is `None`. The checker takes a code of
/// `str`, `int` or `None` alone.
#[test]
fn exit_and_quit_end_the_program_with_their_code() {
    let calls = [
        "exit()",
        "exit(None)",
        "exit(0)",
        "exit(3)",
        "exit(True)",
        "exit('msg')",
        "quit()",
        "quit(4)",
    ];
    for (i, call) in calls.iter().enumerate() {
        same_as_cpython(
            &format!("exit_and_quit_end_the_program_with_their_code_{i}"),
            &formatdoc! {"
                print('before')
                {call}
                print('after')
            "},
        );
    }
}

/// A call of `exit` ends the body of a function with a result, goes in an
/// expression, and a handler sees its code. The `__exit__` of a `with`
/// runs before the program ends.
#[test]
fn a_call_of_exit_is_an_expression_that_never_returns() {
    same_as_cpython(
        "a_call_of_exit_is_an_expression_that_never_returns",
        indoc! {"
            class Block:
                def __enter__(self) -> None:
                    print('enter')

                def __exit__(self, kind: object, value: object, tb: object) -> None:
                    print('exit', repr(value))


            def positive(x: int) -> int:
                if x > 0:
                    return x
                quit(2)


            print(positive(1))
            a = 1
            print(a or exit())
            try:
                exit(5)
            except SystemExit as e:
                print(e.code, repr(e))
            with Block():
                print(positive(0))
            print('after')
        "},
    );
}

/// A `def exit` of the program hides the builtin.
#[test]
fn a_def_of_exit_hides_the_builtin() {
    same_as_cpython(
        "a_def_of_exit_hides_the_builtin",
        indoc! {"
            def exit(code: int) -> int:
                return code + 1


            print(exit(1))
        "},
    );
}

/// An example that calls `exit` expects `SystemExit` with its code, and an
/// `exit` before the doctests ends the file.
#[test]
fn exit_in_a_doctest_raises_system_exit() {
    let doc = indoc! {"
        def stop(code: int) -> int:
            '''
            >>> stop(0)
            Traceback (most recent call last):
            ...
            SystemExit: 0
            >>> stop(1)
            1
            '''
            if code == 0:
                exit(code)
            return code


    "};
    same_as_the_runner("exit_in_a_doctest_raises_system_exit_0", doc);
    same_as_the_runner(
        "exit_in_a_doctest_raises_system_exit_1",
        &format!("{doc}print('before')\nexit()\n"),
    );
}

/// A program of level 0 calls `exit`.
#[test]
fn a_program_of_level_0_calls_exit() {
    let name = "a_program_of_level_0_calls_exit";
    let file = path(name, "py");
    let source = indoc! {"
        def stop(code: int) -> None:
            print('stop')
            exit(code)


        stop(3)
    "};
    fs::write(&file, source).expect("the file of the test");
    assert_eq!(run_at(&file, Level::Functions), Outcome::Same);
}
