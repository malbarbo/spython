//! The doctests of a file, compared with the runner of spython, which runs
//! here in CPython.

use std::path::Path;
use std::process::{Command, Output};

use engine::check::check_source;
use engine::{Backend, Level};
use indoc::indoc;

use super::{cpython_command, deno, in_debian_layout, output_within_limit, path, refused};

/// The runner of the `test` command of spython.
const RUNNER: &str = include_str!("../../../engine/src/doctest_runner.py");

/// The module that runs the doctests of `source`, which has to pass the
/// checker at the last level. A traceback names the file by `path`, and
/// the report has the examples that pass when `verbose` is `true`.
pub(super) fn compile_tests(
    source: &str,
    path: &Path,
    verbose: bool,
) -> Result<compiler::Module, compiler::Error> {
    let checked = match check_source(source, Level::Full, Backend::WasmGc) {
        Ok(checked) => checked,
        Err(errors) => panic!("the checker rejects the program: {:?}", errors.diagnostics),
    };
    let program = checked.into_doctests();
    let docstrings = docstrings(program.docstrings);
    let path = path.to_str().expect("a path in utf-8");
    compiler::compile_tests(
        &program.db,
        compiler::MainFile {
            file: program.file,
            path,
            dir: "",
        },
        &docstrings,
        &program.copies,
        verbose,
        compiler::Options::default(),
    )
}

/// The docstrings of the checker as the compiler takes them.
pub(super) fn docstrings(found: Vec<engine::check::DoctestFunction>) -> Vec<compiler::Docstring> {
    found
        .into_iter()
        .map(|docstring| compiler::Docstring {
            definition: docstring.definition,
            owner: docstring.owner,
            function: docstring.name,
            examples: docstring
                .examples
                .into_iter()
                .map(|(line, example)| compiler::Example {
                    line,
                    source: example.source,
                    want: example.want,
                    exc_msg: example.exc_msg,
                })
                .collect(),
        })
        .collect()
}

/// `text` as a literal of Python, with an escape for each character that is
/// not plain ASCII.
fn py_literal(text: &str) -> String {
    let mut literal = String::from("\"");
    for c in text.chars() {
        if (' '..='~').contains(&c) && c != '\\' && c != '"' {
            literal.push(c);
        } else {
            literal.push_str(&format!("\\U{:08x}", u32::from(c)));
        }
    }
    literal.push('"');
    literal
}

/// Runs the doctests of the file at `file`, which holds `source`, with the
/// runner of spython in CPython. The runner asks the checker for the
/// docstrings of the file, and gets them here from the extraction of the
/// checker.
///
/// The runner writes the traceback of a file that raises without its own
/// frame, which the interpreter of spython leaves out. CPython 3.13 writes
/// the frame, and the output here does not have it. `command` starts
/// CPython.
pub(super) fn runner(
    mut command: Command,
    name: &str,
    file: &Path,
    source: &str,
    verbose: bool,
) -> Output {
    let docstrings: String = engine::doctests::docstrings(source)
        .expect("a source that parses")
        .iter()
        .map(|(owner, doc)| format!("    [{}, {}],\n", py_literal(owner), py_literal(doc)))
        .collect();
    let driver = format!(
        "import sys, types\n\
         _ffi = types.ModuleType('_spython_ffi')\n\
         _ffi.doctest_docstrings = lambda source: [\n{docstrings}]\n\
         _ffi.keep_source = lambda path, source: None\n\
         sys.modules['_spython_ffi'] = _ffi\n\
         {RUNNER}\n\
         sys.exit(_main(sys.argv[1:]))\n"
    );
    let driver_path = path(name, "runner.py");
    std::fs::write(&driver_path, driver).expect("the driver written to disk");
    command.arg(&driver_path);
    if verbose {
        command.arg("--verbose");
    }
    command
        .arg(file)
        .arg(file.parent().expect("a file in a directory"));
    let mut output = in_debian_layout(output_within_limit(command));
    let stderr = String::from_utf8_lossy(&output.stderr);
    let frame = format!("  File \"{}\", line ", driver_path.display());
    let mut skip = 0;
    let lines: Vec<&str> = stderr
        .split_inclusive('\n')
        .filter(|line| {
            // The frame has the line of the file, the line of the code and
            // the line of the marks.
            if line.starts_with(&frame) {
                skip = 3;
            }
            let keep = skip == 0;
            skip = usize::saturating_sub(skip, 1);
            keep
        })
        .collect();
    output.stderr = lines.concat().into_bytes();
    output
}

/// Asserts that the module of the doctests of `source` writes what the
/// runner writes, and exits with 1 when the runner counts a failure.
pub(super) fn same_as_the_runner(name: &str, source: &str) {
    same_as_the_runner_with(name, source, false);
}

/// Asserts what [`same_as_the_runner`] asserts, for a report that has the
/// examples that pass when `verbose` is `true`.
fn same_as_the_runner_with(name: &str, source: &str, verbose: bool) {
    let file = path(name, "py");
    std::fs::write(&file, source).expect("the program written to disk");
    let module = compile_tests(source, &file, verbose).expect("the program to compile");
    let ours = deno(name, &module);
    let theirs = runner(cpython_command(), name, &file, source, verbose);
    assert_eq!(
        String::from_utf8_lossy(&ours.stdout),
        String::from_utf8_lossy(&theirs.stdout),
        "stdout"
    );
    assert_eq!(
        String::from_utf8_lossy(&ours.stderr),
        String::from_utf8_lossy(&theirs.stderr),
        "stderr"
    );
    assert_eq!(
        ours.status.code(),
        theirs.status.code().map(|code| code.min(1)),
        "exit code"
    );
}

#[test]
fn the_examples_that_pass_give_the_summary_alone() {
    same_as_the_runner(
        "the_examples_that_pass_give_the_summary_alone",
        indoc! {r#"
            """
            >>> dobro(2)
            4
            """


            def dobro(n: int) -> int:
                """
                O dobro de n.

                >>> dobro(3)
                6
                >>> dobro(-1) + 1
                -1
                """
                return 2 * n


            def nome(s: str) -> str:
                """
                >>> nome('ana')
                'Ana?'
                >>> print(nome('b'))
                B?
                >>> nome('') == '?'
                True
                >>> 1 / 4
                0.25
                """
                if s == '':
                    return '?'
                return maiuscula(s[0]) + sem_primeira(s) + '?'


            def maiuscula(c: str) -> str:
                if c == 'a':
                    return 'A'
                if c == 'b':
                    return 'B'
                return c


            def sem_primeira(s: str) -> str:
                r = ''
                i = 1
                while i < len(s):
                    r = r + s[i]
                    i = i + 1
                return r


            print('the module runs first')
        "#},
    );
}

#[test]
fn an_example_that_fails_shows_what_it_expected_and_what_it_got() {
    same_as_the_runner(
        "an_example_that_fails_shows_what_it_expected_and_what_it_got",
        indoc! {r#"
            def dobro(n: int) -> int:
                """
                >>> dobro(3)
                7
                >>> dobro(1)
                2
                >>> print(dobro(1), 'x')
                2 y
                >>> print('a')
                >>> dobro(2)
                >>> x = dobro(5)
                10
                >>> if dobro(1) == 2:
                ...     dobro(4)
                ...     print('yes')
                8
                no
                """
                return 2 * n


            def texto() -> str:
                """
                >>> texto()
                'a b'
                >>> texto()
                "a'b"
                """
                return "a'b"
        "#},
    );
}

#[test]
fn an_example_that_raises_is_an_error_unless_it_expects_the_exception() {
    same_as_the_runner(
        "an_example_that_raises_is_an_error_unless_it_expects_the_exception",
        indoc! {r#"
            def inverso(n: int) -> float:
                """
                >>> inverso(4)
                0.25
                >>> inverso(0)
                0.0
                >>> inverso(0)
                Traceback (most recent call last):
                    ...
                ZeroDivisionError: division by zero
                >>> inverso(0)
                Traceback (most recent call last):
                ValueError: other
                >>> inverso(2)
                Traceback (most recent call last):
                ZeroDivisionError: division by zero
                >>> print('before'); inverso(0)
                before
                ZeroDivisionError: division by zero
                >>> x = inverso(0)
                >>> x
                1.0
                >>> y = 3
                >>> y
                3
                """
                return 1 / n


            def checa(n: int) -> int:
                """
                >>> checa(-1)
                Traceback (most recent call last):
                ValueError
                >>> checa(-2)
                Traceback (most recent call last):
                ValueError: negativo: -2
                >>> checa(1)
                1
                """
                if n == -1:
                    raise ValueError
                assert n > 0, 'negativo: ' + str(n)
                return n
        "#},
    );
}

/// The last line of a `KeyError` has the `repr` of the key, which an
/// example may expect.
#[test]
fn an_example_may_expect_a_key_error() {
    same_as_the_runner(
        "an_example_may_expect_a_key_error",
        indoc! {r#"
            def nota(notas: dict[str, int], nome: str) -> int:
                """
                >>> nota({'ana': 7}, 'ana')
                7
                >>> nota({'ana': 7}, 'bia')
                Traceback (most recent call last):
                KeyError: 'bia'
                >>> nota({'ana': 7}, 'caio')
                Traceback (most recent call last):
                KeyError: 'bia'
                """
                return notas[nome]
        "#},
    );
}

/// An example writes the `repr` of a list, and one that differs fails.
#[test]
fn an_example_writes_the_repr_of_a_list() {
    same_as_the_runner(
        "an_example_writes_the_repr_of_a_list",
        indoc! {r#"
            def dobra(xs: list[int]) -> list[int]:
                """
                >>> dobra([1, 2])
                [1, 2, 1, 2]
                >>> dobra([])
                []
                >>> dobra([3])
                [3]
                """
                ys: list[int] = []
                i = 0
                while i < 2:
                    j = 0
                    while j < len(xs):
                        ys.append(len(xs) + j)
                        j += 1
                    i += 1
                return ys
        "#},
    );
}

/// An example writes the `repr` of a member, and compares members.
#[test]
fn an_example_writes_the_repr_of_a_member_of_an_enum() {
    same_as_the_runner(
        "an_example_writes_the_repr_of_a_member_of_an_enum",
        indoc! {r#"
            from enum import Enum, auto

            class Cor(Enum):
                VERDE = auto()
                AZUL = auto()

            def troca(c: Cor) -> Cor:
                """
                >>> troca(Cor.VERDE)
                <Cor.AZUL: 2>
                >>> troca(Cor.AZUL).name
                'VERDE'
                >>> troca(Cor.AZUL) == Cor.VERDE
                True
                >>> troca(Cor.AZUL)
                <Cor.AZUL: 2>
                """
                if c == Cor.VERDE:
                    return Cor.AZUL
                return Cor.VERDE
        "#},
    );
}

/// An example writes the `repr` of an object of a dataclass.
#[test]
fn an_example_writes_the_repr_of_a_dataclass() {
    same_as_the_runner(
        "an_example_writes_the_repr_of_a_dataclass",
        indoc! {r#"
            from dataclasses import dataclass

            @dataclass
            class Tempo:
                horas: int
                minutos: int

            def tempo(minutos: int) -> Tempo:
                """
                >>> tempo(130)
                Tempo(horas=2, minutos=10)
                >>> tempo(10)
                Tempo(horas=0, minutos=1)
                >>> tempo(10).minutos
                10
                """
                return Tempo(minutos // 60, minutos % 60)
        "#},
    );
}

/// An exception inside a `repr` leaves no object among the objects whose
/// `repr` runs, as the `finally` of `reprlib` in CPython.
#[test]
fn an_example_after_an_exception_in_a_repr_writes_the_whole_repr() {
    same_as_the_runner(
        "an_example_after_an_exception_in_a_repr_writes_the_whole_repr",
        indoc! {r#"
            from dataclasses import dataclass

            @dataclass
            class No:
                v: int

            t = No(0)

            def f() -> str:
                """
                >>> f()
                Traceback (most recent call last):
                  ...
                RecursionError: maximum recursion depth exceeded
                >>> t
                No(v=0)
                """
                return repr(t) + f()
        "#},
    );
}

/// An example catches an exception with a `try`, and an `except` that
/// does not match and a bare `raise` raise it again, as the example
/// expects. The `repr` whose item raised takes its object out of the
/// objects whose `repr` runs.
#[test]
fn an_example_catches_an_exception() {
    same_as_the_runner(
        "an_example_catches_an_exception",
        indoc! {r#"
            class Once:
                def __init__(self) -> None:
                    self.raised = False

                def __repr__(self) -> str:
                    if not self.raised:
                        self.raised = True
                        raise TypeError('once')
                    return 'Once'

            xs = [Once()]

            def g(n: int) -> int:
                """
                >>> try:
                ...     g(5)
                ... except ValueError as e:
                ...     print(e)
                big
                >>> try:
                ...     g(5)
                ... except KeyError:
                ...     print('never')
                Traceback (most recent call last):
                  ...
                ValueError: big
                >>> try:
                ...     g(5)
                ... except ValueError:
                ...     print('again')
                ...     raise
                Traceback (most recent call last):
                  ...
                ValueError: big
                >>> for _ in range(1):
                ...     try:
                ...         print(xs)
                ...     except TypeError as e:
                ...         print(e)
                ...     print(xs)
                once
                [Once]
                """
                if n > 2:
                    raise ValueError('big')
                return n
        "#},
    );
}

/// An example expects the text of `_safe_string` of CPython for an
/// exception whose `str` raises.
#[test]
fn an_example_expects_the_text_of_a_str_that_failed() {
    same_as_the_runner(
        "an_example_expects_the_text_of_a_str_that_failed",
        indoc! {r#"
            class E(Exception):
                def __str__(self) -> str:
                    raise ValueError('no str')

            def f() -> None:
                """
                >>> f()
                Traceback (most recent call last):
                  ...
                E: <exception str() failed>
                >>> f()
                Traceback (most recent call last):
                  ...
                E: x
                """
                raise E()
        "#},
    );
}

#[test]
fn the_output_of_an_example_may_have_blank_lines_and_code_points_beyond_ascii() {
    same_as_the_runner(
        "the_output_of_an_example_may_have_blank_lines_and_code_points_beyond_ascii",
        indoc! {r#"
            def linhas(s: str) -> None:
                """
                >>> linhas('a')
                a
                <BLANKLINE>
                a
                >>> linhas('b')
                b
                <BLANKLINE>
                c
                >>> linhas('ação')
                ação
                <BLANKLINE>
                ação
                >>> linhas('é')
                e
                <BLANKLINE>
                é
                >>> print('  ')
                <BLANKLINE>
                >>> print('x  ')
                x
                >>> print('  ', 'y')
                y
                >>> 'ação' + '日本'
                'ação日本'
                >>> print('<BLANKLINE>x')
                <BLANKLINE>x
                >>> print('<BLANKLINE>x')
                <BLANKLINE>
                >>> print()
                """
                print(s)
                print()
                print(s)
        "#},
    );
}

#[test]
fn the_examples_of_a_docstring_share_their_names_and_copy_the_names_of_the_module() {
    same_as_the_runner(
        "the_examples_of_a_docstring_share_their_names_and_copy_the_names_of_the_module",
        indoc! {r#"
            """
            >>> total
            10
            >>> total = total + 1
            >>> total
            11
            >>> soma(total)
            21
            """

            total = 10


            def soma(n: int) -> int:
                """
                >>> a = 2
                >>> b = soma(a)
                >>> a + b
                14
                >>> total
                10
                """
                return n + total


            def zeta() -> None:
                """
                >>> zeta()
                z 10
                """
                print('z', total)


            def alfa() -> None:
                """No example here."""


            print('total', total)
        "#},
    );
}

#[test]
fn an_example_that_assigns_a_name_of_the_module_without_a_value_starts_without_it() {
    same_as_the_runner(
        "an_example_that_assigns_a_name_of_the_module_without_a_value_starts_without_it",
        indoc! {r#"
            def zero() -> int:
                return 0


            if zero() > 0:
                x = 1
                s = 'a'


            def f() -> None:
                """
                >>> x = 2
                >>> x
                2
                >>> print(s)
                >>> s = 'b'
                >>> s
                'b'
                """
        "#},
    );
}

#[test]
fn a_file_without_an_example_writes_nothing_of_the_tests() {
    same_as_the_runner(
        "a_file_without_an_example_writes_nothing_of_the_tests",
        indoc! {r#"
            def f() -> None:
                """Nothing to run."""


            print('only the module')
        "#},
    );
}

#[test]
fn a_file_that_raises_before_its_tests_says_so() {
    same_as_the_runner(
        "a_file_that_raises_before_its_tests_says_so",
        indoc! {r#"
            def inverso(n: int) -> float:
                """
                >>> inverso(4)
                0.25
                """
                return 1 / n


            print('before')
            print(inverso(0))
        "#},
    );
}

#[test]
fn an_example_that_leaves_the_limit_of_an_int_stops_the_program() {
    let name = "an_example_that_leaves_the_limit_of_an_int_stops_the_program";
    let source = indoc! {r#"
        def sucessor(n: int) -> int:
            """
            >>> sucessor(1)
            3
            >>> if sucessor(0) == 1:
            ...     print('before')
            ...     sucessor(1073741823)
            0
            >>> sucessor(2)
            3
            """
            return n + 1
    "#};
    let file = path(name, "py");
    let module = compile_tests(source, &file, false).expect("the program to compile");
    let output = deno(name, &module);
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "before\n",
        "stdout"
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        format!(
            indoc! {r#"
                Running tests...
                  sucessor
                    Failed example:
                      sucessor(1)
                    Expected:
                      3
                    Got:
                      2
                Traceback (most recent call last):
                  File "<doctest sucessor[1]>", line 3, in <module>
                    sucessor(1073741823)
                    ~~~~~~~~^^^^^^^^^^^^
                  File "{file}", line 12, in sucessor
                    return n + 1
                           ~~^~~
                spython: the result 1073741824 does not fit in an int, which goes from -1073741824 to 1073741823
            "#},
            file = file.display()
        ),
        "stderr"
    );
    assert_eq!(output.status.code(), Some(1), "exit code");
}

/// An exception of `spython` that the `str` of the exception of an
/// example raises stops the program, as the exception of the example would.
#[test]
fn a_limit_in_the_str_of_the_exception_of_an_example_stops_the_program() {
    let name = "a_limit_in_the_str_of_the_exception_of_an_example_stops_the_program";
    let source = indoc! {r#"
        class E(Exception):
            def __str__(self) -> str:
                return str(int('1073741824'))

        def f() -> None:
            """
            >>> f()
            Traceback (most recent call last):
              ...
            E: x
            >>> print('never')
            never
            """
            print('before')
            raise E()
    "#};
    let module = compile_tests(source, &path(name, "py"), false).expect("the program to compile");
    let output = deno(name, &module);
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "before\n",
        "stdout"
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stderr).lines().last(),
        Some(
            "spython: the result of int does not fit in an int, which goes from \
             -1073741824 to 1073741823"
        ),
        "stderr"
    );
    assert_eq!(output.status.code(), Some(1), "exit code");
}

/// What the compiler refuses in the doctests of `source`.
fn unsupported(source: &str) -> String {
    refused(compile_tests(source, Path::new("unsupported.py"), false)).what
}

#[test]
fn a_return_in_an_example_is_unsupported() {
    let source = indoc! {r#"
        def f() -> None:
            """
            >>> return
            """
    "#};
    assert_eq!(unsupported(source), "a return outside a function");
}

#[test]
fn an_example_whose_value_may_be_none_is_unsupported() {
    let source = indoc! {r#"
        def f(s: str | None) -> str | None:
            """
            >>> f(None)
            """
            return s
    "#};
    assert_eq!(unsupported(source), "an example whose value may be None");
}

#[test]
fn an_example_whose_value_may_be_an_object_or_none_is_unsupported() {
    let source = indoc! {r#"
        from dataclasses import dataclass


        @dataclass
        class Ponto:
            x: int


        def acha(pontos: list[Ponto]) -> Ponto | None:
            """
            >>> acha([])
            """
            if len(pontos) == 0:
                return None
            return pontos[0]
    "#};
    assert_eq!(unsupported(source), "an example whose value may be None");
}

#[test]
fn an_example_writes_a_value_of_a_union_without_none() {
    same_as_the_runner(
        "an_example_writes_a_value_of_a_union_without_none",
        indoc! {r#"
            def f(n: int) -> int | str:
                """
                >>> f(1)
                1
                >>> f(0)
                'zero'
                """
                if n == 0:
                    return 'zero'
                return n
        "#},
    );
}

#[test]
fn a_verbose_report_has_the_first_line_of_each_example_that_passes() {
    same_as_the_runner_with(
        "a_verbose_report_has_the_first_line_of_each_example_that_passes",
        indoc! {r#"
            def dobro(n: int) -> int:
                """
                >>> dobro(3)
                6
                >>> if dobro(1) == 2:
                ...     print('yes')
                yes
                >>> dobro(2)
                5
                """
                return 2 * n
        "#},
        true,
    );
}

#[test]
fn an_example_assigns_a_name_that_the_module_assigns_in_a_dead_branch() {
    same_as_the_runner(
        "an_example_assigns_a_name_that_the_module_assigns_in_a_dead_branch",
        indoc! {r#"
            n = 0
            if n > 0:
                s = 'a'


            def f() -> None:
                """
                >>> s = 'b'
                >>> s
                'b'
                """
        "#},
    );
}

#[test]
fn an_example_assigns_a_name_that_the_checker_narrows_in_the_module() {
    same_as_the_runner(
        "an_example_assigns_a_name_that_the_checker_narrows_in_the_module",
        indoc! {r#"
            x: str | None = None
            x = 'a'


            def f() -> None:
                """
                >>> x
                'a'
                >>> x = 'b'
                >>> x
                'b'
                """
        "#},
    );
}

#[test]
fn an_example_assigns_a_name_with_a_named_expression() {
    same_as_the_runner(
        "an_example_assigns_a_name_with_a_named_expression",
        indoc! {r#"
            def dobro(n: int) -> int:
                """
                >>> (a := 3) + 1
                4
                >>> dobro(a)
                6
                >>> [b for x in [1, 2] if (b := x * 10) > 10]
                [20]
                >>> b
                20
                """
                return 2 * n
        "#},
    );
}

/// A doctest compares the text of a `NameError` without the suggestion of
/// CPython, and the error of an example shows that text too.
#[test]
fn a_doctest_leaves_the_suggestion_out_of_a_name_error() {
    same_as_the_runner(
        "a_doctest_leaves_the_suggestion_out_of_a_name_error",
        indoc! {"
            total = 1
            tota = 2


            def g() -> None:
                global tota
                del tota


            def f() -> int:
                '''
                >>> g()
                >>> f()
                Traceback (most recent call last):
                NameError: name 'tota' is not defined
                >>> f()
                3
                '''
                return tota
        "},
    );
}

#[test]
fn the_module_of_the_file_is_doctest() {
    same_as_the_runner(
        "the_module_of_the_file_is_doctest",
        indoc! {r#"
            from enum import Enum
            from typing import TypedDict


            class Erro(Exception):
                pass


            class Cor(Enum):
                AZUL = 1


            class Dados(TypedDict):
                x: int


            def falha(n: int) -> None:
                """
                >>> falha(1)
                Traceback (most recent call last):
                Erro: x
                >>> falha(2)
                >>> Erro
                <class '__main__.Erro'>
                >>> Erro.__module__
                '__doctest__'
                >>> __name__
                '__doctest__'
                >>> print(Dados, type(Cor.AZUL).__module__)
                <class '__doctest__.Dados'> __doctest__
                >>> repete({'n': 2})
                Traceback (most recent call last):
                TypeError: __doctest__.vezes() got multiple values for keyword argument 'n'
                """
                raise Erro("x")


            def vezes(**kw: int) -> None:
                print(kw)


            def repete(d: dict[str, int]) -> None:
                vezes(**d, **d)


            if __name__ == "__main__":
                print("main")
        "#},
    );
}

#[test]
fn an_import_in_an_example_binds_a_name_for_the_next_ones() {
    same_as_the_runner(
        "an_import_in_an_example_binds_a_name_for_the_next_ones",
        indoc! {r#"
            def f(n: float) -> float:
                """
                >>> import math
                >>> f(math.pi) > 6
                True
                >>> from math import sqrt
                >>> f(sqrt(4))
                4.0
                >>> [sqrt(i) for i in [4, 9]]
                [2.0, 3.0]
                """
                return n * 2
        "#},
    );
}

#[test]
fn an_example_after_a_raise_makes_an_object() {
    same_as_the_runner(
        "an_example_after_a_raise_makes_an_object",
        indoc! {r#"
            from dataclasses import dataclass


            class E(Exception):
                pass


            @dataclass
            class D:
                x: int
                y: float = 1.0


            def f() -> None:
                """
                >>> raise E('a')
                Traceback (most recent call last):
                E: a
                >>> E('a')
                E('a')
                >>> D(3)
                D(x=3, y=1.0)
                >>> D(y=2.0, x=3)
                D(x=3, y=2.0)
                """
        "#},
    );
}

/// The checker does not check the arguments of such a call.
#[test]
fn an_example_after_a_raise_with_an_extra_argument_is_unsupported() {
    let source = indoc! {r#"
        class A:
            pass


        def f() -> None:
            """
            >>> raise ValueError('a')
            Traceback (most recent call last):
            ValueError: a
            >>> A(1)
            """
    "#};
    assert_eq!(unsupported(source), "a call with these arguments");
}

/// A line of an example that starts inside a string keeps its text, in a
/// plain string, a formatted one, after a `\\` and in a block.
#[test]
fn an_example_has_a_string_of_more_than_one_line() {
    same_as_the_runner(
        "an_example_has_a_string_of_more_than_one_line",
        indoc! {r#"
            def f(s: str) -> int:
                r'''
                >>> f("""a
                ... b""")
                3
                >>> x = """p
                ...   q
                ... """
                >>> x
                'p\n  q\n'
                >>> y = 3
                >>> f"""{
                ...    y = }
                ... z{f"""
                ... {y}"""}"""
                '\n   y = 3\nz\n3'
                >>> print('a\
                ... b')
                ab
                >>> if y:
                ...     print("""m
                ... n""")
                ...     print(
                ...         y)
                m
                n
                3
                '''
                return len(s)
        "#},
    );
}

/// Asserts that the tests of `source` pass, that they are the docstrings of
/// `owners`, and that they have as many examples as CPython finds. CPython
/// finds a docstring in the value that a name has at the end of the module,
/// so a definition that did not run, or whose name a later one took, has
/// none. The runner of spython reads the text of the file and runs all.
fn runs_the_doctests_of(name: &str, source: &str, owners: &[&str]) {
    let file = path(name, "py");
    std::fs::write(&file, source).expect("the program written to disk");
    let mut command = cpython_command();
    command.args(["-m", "doctest", "-v"]).arg(&file);
    let theirs = output_within_limit(command);
    let stdout = String::from_utf8_lossy(&theirs.stdout);
    assert!(theirs.status.success(), "{stdout}");
    let passed = (stdout.lines())
        .find_map(|line| line.strip_suffix(" passed."))
        .expect("the number of examples that pass");
    let module = compile_tests(source, &file, false).expect("the program to compile");
    let ours = deno(name, &module);
    let owners: String = owners.iter().map(|owner| format!("  {owner}\n")).collect();
    assert_eq!(
        String::from_utf8_lossy(&ours.stderr),
        format!(
            "Running tests...\n{owners}\
             {passed} tests, {passed} successes, 0 failures and 0 errors.\n"
        )
    );
    assert_eq!(ours.status.code(), Some(0), "exit code");
}

#[test]
fn a_definition_that_the_module_does_not_have_runs_no_example() {
    runs_the_doctests_of(
        "a_definition_that_the_module_does_not_have_runs_no_example",
        indoc! {r#"
            try:
                n = int('x')
            except ValueError:
                def f() -> int:
                    """
                    >>> 1
                    1
                    """
                    return 2
            else:
                def f() -> int:
                    """
                    >>> 1
                    2
                    """
                    return 1

            k = len('')
            if k:
                def g() -> int:
                    """
                    >>> 1
                    3
                    """
                    return 1
            if not k:
                def g2() -> int:
                    """
                    >>> 1
                    1
                    """
                    return 1



            def h() -> int:
                """
                >>> 1
                4
                """
                return 1


            def h() -> int:
                """
                >>> 1
                1
                """
                return 2


            class A:
                """
                >>> 1
                5
                """
                def m(self) -> int:
                    """
                    >>> 1
                    6
                    """
                    return 1


            class A:
                """
                >>> 1
                1
                """
                def n(self) -> int:
                    """
                    >>> 1
                    1
                    >>> 1
                    1
                    """
                    return 1
    "#},
        &["A", "A.n", "f", "g2", "h"],
    );
}

#[test]
fn an_overload_runs_no_example() {
    runs_the_doctests_of(
        "an_overload_runs_no_example",
        indoc! {r#"
            from typing import overload


            def f(x: int) -> int:
                """
                >>> 1
                2
                """
                return 1


            @overload
            def f(x: int) -> int:
                """
                >>> 1
                3
                """


            @overload
            def f(x: str) -> int: ...


            def f(x: int | str) -> int:
                """
                >>> 1
                1
                """
                return 1


            @overload
            def g(x: int) -> int:
                """
                >>> 1
                4
                """


            @overload
            def g(x: str) -> int: ...


            def g(x: int | str) -> int:
                """
                >>> 1
                1
                """
                return 1
        "#},
        &["f", "g"],
    );
}

#[test]
fn a_definition_under_a_false_test_runs_no_example() {
    runs_the_doctests_of(
        "a_definition_under_a_false_test_runs_no_example",
        indoc! {r#"
            if False:
                def f() -> int:
                    """
                    >>> 1
                    2
                    """
                    return 1

                def g() -> int:
                    """
                    >>> 1
                    3
                    """
                    return 1

                def h() -> int:
                    """
                    >>> 1
                    4
                    """
                    return 1

                class A:
                    """
                    >>> 1
                    5
                    """


            def f() -> int:
                """
                >>> 1
                6
                """
                return 1


            def f() -> int:
                """
                >>> 1
                1
                """
                return 1


            def g() -> int:
                """
                >>> 1
                1
                """
                return 1
        "#},
        &["f", "g"],
    );
}

#[test]
fn an_overload_and_a_setter_of_a_class_run_no_example() {
    runs_the_doctests_of(
        "an_overload_and_a_setter_of_a_class_run_no_example",
        indoc! {r#"
            from typing import overload


            class C:
                @overload
                def m(self, x: int) -> int:
                    """
                    >>> 1
                    2
                    """

                @overload
                def m(self, x: str) -> int: ...

                def m(self, x: int | str) -> int:
                    """
                    >>> 1
                    1
                    """
                    return 1

                @property
                def p(self) -> int:
                    """
                    >>> 1
                    1
                    """
                    return 1

                @p.setter
                def p(self, v: int) -> None:
                    """
                    >>> 1
                    3
                    """
        "#},
        &["C.m", "C.p"],
    );
}

#[test]
fn a_protocol_and_a_typed_dict_run_their_examples() {
    runs_the_doctests_of(
        "a_protocol_and_a_typed_dict_run_their_examples",
        indoc! {r#"
            from typing import NamedTuple, Protocol, TypedDict


            class N(NamedTuple):
                """
                >>> 1
                1
                """
                x: int


            class P(Protocol):
                """
                >>> 1
                1
                """
                def m(self) -> int:
                    """
                    >>> 1
                    1
                    """
                    ...


            class T(TypedDict):
                """
                >>> 1
                1
                """
                x: int


            if False:
                class U(TypedDict):
                    """
                    >>> 1
                    2
                    """
                    x: int
        "#},
        &["N", "P", "P.m", "T"],
    );
}
