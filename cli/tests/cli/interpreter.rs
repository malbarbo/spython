//! What needs RustPython: the REPL, the images, and the programs that the
//! compiler does not run or runs in another way.

use super::*;

/// The interpreter does not give the program its arguments, so it turns
/// them down, where the program would not see them.
#[test]
fn the_rustpython_backend_turns_down_the_arguments_after_the_file() {
    let dir = new_dir_with("rustpython_argv", &[("main.py", "print(1)\n")]);
    for args in [
        ["main.py", "a"].as_slice(),
        ["run", "main.py", "--help"].as_slice(),
    ] {
        let (out, err, success) = run_spython_native(args, dir.path());
        assert!(!success, "{args:?}");
        assert_eq!(out, "", "{args:?}");
        assert_eq!(
            err,
            "spython: the rustpython backend passes no arguments to the program; use --backend wasmgc\n",
            "{args:?}"
        );
    }
}

/// A Ctrl-C, which Python raises as `KeyboardInterrupt`, says so in a word,
/// as a Stop on the page does, after what the program printed.
#[test]
fn a_keyboard_interrupt_says_interrupted() {
    let dir = new_dir_with(
        "interrupt",
        &[("main.py", "print(1)\nraise KeyboardInterrupt\n")],
    );
    let (out, err, success) = run_spython_cmd(&["run", "main.py"], dir.path());
    assert_eq!(
        (out.as_str(), err.as_str(), success),
        ("1\n", "Interrupted.\n", false)
    );
}

#[test]
fn test_gives_a_doctest_a_copy_of_the_names_of_the_module() {
    let (out, err, success) = run_test(&["doctest_module_name.py"], &[]);
    assert!(success, "stdout: {out}\nstderr: {err}");
}

#[test]
fn test_runs_a_docstring_that_its_object_lost() {
    let (out, err, success) = run_test(&["doctest_lost_docstring.py"], &[]);
    assert!(success, "stdout: {out}\nstderr: {err}");
    assert_eq!(
        err,
        "Running tests...\n  Box.n\n  double\n\
         4 tests, 4 successes, 0 failures and 0 errors.\n"
    );
}

#[test]
fn test_spython_wildcard_ok() {
    // `from spython import *` must surface the lib's public names to ty's
    // resolver, so a valid call to `square` / `fill` / `red` type-checks.
    let (out, err, success) = run_test(&["spython_wildcard_ok.py"], &[]);
    assert!(success, "stdout: {out}\nstderr: {err}");
    assert_eq!(out, "");
    assert_eq!(err, "");
}

#[test]
fn run_imports_a_module_beside_the_file_named_after_the_stdlib() {
    // `re` is not available, but a `re.py` the student wrote is.
    let dir = new_dir_with(
        "beside_stdlib",
        &[
            ("main.py", "import re\nprint(re.f())\n"),
            ("re.py", "def f() -> int:\n    return 1\n"),
        ],
    );
    let (out, err, success) = run_spython_native(&["main.py"], dir.path());
    assert!(success, "the file should have run, got: {err}");
    assert_eq!(out, "1\n");
}

#[test]
fn show_svg_writes_in_order_with_print() {
    let source =
        "from spython import show_svg\n\nprint(\"first\")\nshow_svg(\"<svg/>\")\nprint(\"last\")\n";
    let dir = new_dir_with("show_svg", &[("main.py", source)]);
    let (out, err, success) = run_spython_native(&["main.py"], dir.path());
    assert!(success, "stderr: {err}");
    assert_eq!(out, "first\n<svg/>\nlast\n");
}

#[test]
fn to_svg_draws_a_scene_of_many_placed_images() {
    let source = indoc! {r##"
        from spython.image import Image, circle, empty_scene, place_image, to_svg, fill, red

        scene: Image = empty_scene(500, 500)
        for i in range(5000):
            scene = place_image(scene, i % 500, 250, circle(3, fill(red)))
        print(to_svg(scene).count('fill="#ff0000"'))
    "##};
    let dir = new_dir_with("deep_scene", &[("main.py", source)]);
    let (out, err, success) = run_spython_native(&["run", "--level", "5", "main.py"], dir.path());
    assert!(success, "stderr: {err}");
    assert_eq!(out, "5000\n");
}

/// The traceback shows the line that raised, in the file and in the library,
/// which a page has to take from the source it was given.
#[test]
fn run_output_agrees_between_backends() {
    let (_, err, _) = dual_run("run", "doctests", "raises.py");
    assert!(
        err.contains("line 9, in <module>\n    int(\"z\")\n"),
        "{err}"
    );
    let (_, err, _) = dual_run("run", "doctests", "raises_in_lib.py");
    assert!(
        err.contains("in square\n    return _native.square(side, join(*style_args))\n"),
        "{err}"
    );
}

/// A file under `cli/tests`, named the way both backends are given it: the
/// directory to run from, and the bare name to run.
fn dual_run(command: &str, dir: &str, file: &str) -> (String, String, bool) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join(dir);
    run_spython_cmd(&[command, "--level", "4", file], &dir)
}

/// Both backends are asked for the same file, and `run_spython_cmd` asserts
/// they agree. Each drives the export of its own command's name, so what one
/// prints the other prints too, whether the examples pass or fail.
#[test]
fn test_output_agrees_between_backends() {
    // A file whose examples pass, one whose example fails, one with no
    // examples at all, one that exits and one that raises before its
    // examples, and one that prints from the top level, which `test` does not
    // reach: the source runs under a name of its own, not as `__main__`.
    for file in ["ok.py", "fail.py", "no_tests.py", "exits.py", "raises.py"] {
        dual_run("test", "doctests", file);
    }
    dual_run("test", "inputs", "ok_simple.py");
}

#[test]
fn check_output_agrees_between_backends() {
    // A file that holds, one whose doctest does not type-check, and one that
    // prints when it runs, which `check` never does.
    for file in ["no_tests.py", "ok.py", "doctest_type_error.py"] {
        dual_run("check", "doctests", file);
    }
    dual_run("check", "inputs", "ok_simple.py");
}

#[test]
fn the_rustpython_backend_has_no_re() {
    let dir = new_dir_with("rustpython_re", &[("main.py", "import re\n")]);
    for command in ["run", "check", "test"] {
        let args = [command, "--backend=rustpython", "main.py"];
        let (_, err, success) = run_spython_native(&args, dir.path());
        assert!(!success, "{command}");
        assert!(
            err.contains("Module `re` is not available; a program can import `dataclasses`, `enum`, `math`, `typing`, `spython`"),
            "{command}: {err}"
        );
    }
}

// --- The REPL ---

#[test]
fn bare_level_starts_repl() {
    // `spython -l N` with no file or subcommand starts the REPL at level N
    // (the level flag is routed into an injected `repl`).
    let mut command = spython();
    command.args(["-l", "2"]);
    let (stdout, _, _) = run_with_stdin(&mut command, b":quit\n");
    assert!(
        stdout.contains("level 2 - User types"),
        "banner should report level 2, got: {stdout}"
    );
}

fn run_repl(input: &str) -> (String, String, bool) {
    run_repl_level(input, 0)
}

fn run_repl_level(input: &str, level: u8) -> (String, String, bool) {
    run_repl_in(input, &["repl", "--level", &level.to_string()], None)
}

/// A REPL that starts with `source` already executed, as `spython repl FILE` does.
fn run_repl_after_file(input: &str, level: u8, source: &str) -> (String, String, bool) {
    run_repl_after_files(input, level, &[("main.py", source)])
}

/// Write `files` into a directory of their own and start the REPL on the
/// first of them, so a file that imports its neighbours can be tested.
fn run_repl_after_files(input: &str, level: u8, files: &[(&str, &str)]) -> (String, String, bool) {
    let dir = new_dir_with("repl_preload", files);
    // From the directory the files are in, which is where ty looks for the
    // ones a file imports.
    run_repl_in(
        input,
        &[
            "repl",
            "--level",
            &level.to_string(),
            files.first().expect("at least one file").0,
        ],
        Some(dir.path()),
    )
}

fn run_repl_in(input: &str, args: &[&str], cwd: Option<&Path>) -> (String, String, bool) {
    let mut command = spython();
    if let Some(cwd) = cwd {
        command.current_dir(cwd);
    }
    command.args(args);
    let (stdout, stderr, success) = run_with_stdin(&mut command, input.as_bytes());
    // Strip the welcome banner (two lines: "Welcome to..." and "Type ctrl-d...")
    let stdout = match stdout.find("to exit.\n") {
        Some(pos) => stdout[pos + "to exit.\n".len()..].to_owned(),
        None => stdout,
    };
    (
        stdout.replace(">>> ", "").replace("... ", ""),
        stderr,
        success,
    )
}

/// The history outlives a session that ends with `:quit`, the way it outlives
/// one that ends with the end of its input. Linux only: `dirs::data_dir` is
/// the only one that reads `XDG_DATA_HOME`, so it is the only platform the
/// test can point somewhere of its own.
#[cfg(target_os = "linux")]
#[test]
fn the_repl_keeps_the_history_of_a_session_that_quit() {
    let data = new_dir_with("history", &[]);
    let mut command = spython();
    command.arg("repl").env("XDG_DATA_HOME", data.path());
    let (_, err, success) = run_with_stdin(&mut command, b"x = 1\n:quit\n");
    assert!(success, "stderr: {err}");
    let history = std::fs::read_to_string(data.path().join("spython").join("history"))
        .expect("read the history the session left");
    assert!(history.contains("x = 1"), "history: {history}");
}

#[test]
fn repl_expression() {
    let (out, _, success) = run_repl("1 + 2\n");
    assert!(success);
    assert_eq!(out, "3\n");
}

#[test]
fn repl_print() {
    let (out, _, success) = run_repl("print('hello')\n");
    assert!(success);
    assert_eq!(out, "hello\n");
}

#[test]
fn repl_multiline_function() {
    let (out, _, success) = run_repl("def f(x: int) -> int:\n    return x * 2\n\nf(3)\n");
    assert!(success);
    assert_eq!(out, "6\n");
}

#[test]
fn repl_syntax_error() {
    let (_, err, success) = run_repl("def\n");
    assert!(success); // REPL doesn't exit on errors
    assert!(
        err.contains("invalid-syntax"),
        "expected invalid-syntax in stderr: {err}"
    );
}

#[test]
fn repl_reads_on_after_a_decorator() {
    let input = "from dataclasses import dataclass\n@dataclass\nclass P:\n    x: int\n\nP(1).x\n";
    let (out, err, success) = run_repl_level(input, 2);
    assert!(success);
    assert!(!err.contains("invalid-syntax"), "stderr: {err}");
    assert_eq!(out, "1\n");
}

#[test]
fn repl_reads_on_inside_a_command() {
    let (out, _, success) = run_repl_level(":time [1,\n2]\n", 3);
    assert!(success);
    assert!(out.contains("[1, 2]"), "stdout: {out}");
}

#[test]
fn repl_runs_the_input_the_file_ended_in_the_middle_of() {
    let (_, err, success) = run_repl("def f() -> int:\n    return 1");
    assert!(success);
    assert!(err.is_empty(), "stderr: {err}");
}

#[test]
fn repl_name_error() {
    let (_, err, success) = run_repl("undefined_var\n");
    assert!(success);
    assert!(
        err.contains("unresolved-reference"),
        "expected unresolved-reference in stderr: {err}"
    );
}

#[test]
fn repl_traceback_shows_the_lines_of_each_input() {
    let input = "def f(n: int) -> int:\n    return n // (n - n)\n\nf(1)\n";
    let (_, err, _) = run_repl(input);
    assert!(
        err.contains(
            "  File \"<python-input-1>\", line 1, in <module>\n    f(1)\n  \
             File \"<python-input-0>\", line 2, in f\n    return n // (n - n)\n"
        ),
        "{err}"
    );
}

#[test]
fn repl_after_a_file_sees_what_it_defined() {
    let (out, err, success) =
        run_repl_after_file("f(3)\n", 0, "def f(x: int) -> int:\n    return x * 2\n");
    assert!(success);
    assert!(!err.contains("unresolved-reference"), "stderr: {err}");
    assert_eq!(out, "6\n");
}

#[test]
fn repl_after_a_file_that_calls_exit_ends_with_its_status() {
    let (out, err, success) = run_repl_after_file("print('prompt')\n", 0, "exit(2)\n");
    assert!(!success);
    assert!(!err.contains("SystemExit"), "stderr: {err}");
    assert!(!out.contains("prompt"), "stdout: {out}");
}

#[test]
fn repl_after_a_file_that_calls_exit_with_zero_succeeds() {
    let (out, err, success) = run_repl_after_file("print('prompt')\n", 0, "exit(0)\n");
    assert!(success, "stderr: {err}");
    assert!(!out.contains("prompt"), "stdout: {out}");
}

#[test]
fn repl_after_a_file_that_calls_exit_shows_its_message() {
    let (_, err, success) = run_repl_after_file("", 0, "exit('bye')\n");
    assert!(!success);
    assert_eq!(err, "bye\n");
}

#[test]
fn repl_after_a_file_sees_what_it_imported() {
    let (out, err, success) = run_repl_after_files(
        "g(1)\nhelpers.helper(5)\n",
        0,
        &[
            (
                "main.py",
                "import helpers\n\n\ndef g(x: int) -> int:\n    return helpers.helper(x)\n",
            ),
            (
                "helpers.py",
                "def helper(x: int) -> int:\n    return x * 2\n",
            ),
        ],
    );
    assert!(success);
    assert!(!err.contains("unresolved-import"), "stderr: {err}");
    assert_eq!(out, "2\n10\n");
}

#[test]
fn repl_after_a_file_sees_a_module_under_a_package() {
    let (out, err, success) = run_repl_after_files(
        "h(4)\n",
        0,
        &[
            (
                "main.py",
                "from pkg.util import twice\n\n\ndef h(x: int) -> int:\n    return twice(x)\n",
            ),
            ("pkg/__init__.py", ""),
            (
                "pkg/util.py",
                "def twice(x: int) -> int:\n    return x * 2\n",
            ),
        ],
    );
    assert!(success);
    assert!(!err.contains("unresolved-import"), "stderr: {err}");
    assert_eq!(out, "8\n");
}

#[test]
fn repl_multiple_statements() {
    let (out, _, success) = run_repl("x = 10\nx * 3\n");
    assert!(success);
    assert_eq!(out, "30\n");
}

#[test]
fn repl_time_command_evaluates_and_shows_elapsed() {
    let (out, _, success) = run_repl(":time 1 + 2\n");
    assert!(success);
    assert!(out.contains("3\n"), "expected expression output: {out}");
    assert!(
        out.contains("Time: "),
        "expected timing output for :time command: {out}"
    );
}

#[test]
fn repl_help_lists_the_commands_of_both_the_engine_and_the_terminal() {
    let (out, _, success) = run_repl(":help\n");
    assert!(success);
    for command in [":help", ":quit", ":type", ":time", ":theme"] {
        assert!(out.contains(command), "{command} missing from :help: {out}");
    }
}

/// `dirs` takes the configuration directory from `XDG_CONFIG_HOME` only on
/// Linux, and elsewhere the test would write the real file.
#[cfg(target_os = "linux")]
#[test]
fn repl_theme_changes_only_its_own_line_of_the_config() {
    let dir = new_dir_with(
        "theme_config",
        &[("spython/config", "level=2\ntheme=dark\n")],
    );
    let mut command = spython();
    command.env("XDG_CONFIG_HOME", dir.path()).arg("repl");
    let (_, err, success) = run_with_stdin(&mut command, b":theme light\n");
    let config = std::fs::read_to_string(dir.path().join("spython/config"));
    assert!(success, "{err}");
    assert_eq!(
        config.expect("the config is there"),
        "level=2\ntheme=light\n"
    );
}

#[test]
fn repl_unknown_command_is_refused() {
    let (_, err, success) = run_repl(":nope\n");
    assert!(success);
    assert!(err.contains("Unknown command :nope"), "stderr: {err}");
    assert!(!err.contains("invalid-syntax"), "stderr: {err}");
}

#[test]
fn repl_time_command_without_expression_says_what_it_takes() {
    let (_, err, success) = run_repl(":time\n");
    assert!(success);
    assert!(
        err.contains("The :time command takes an expression."),
        "stderr: {err}"
    );
}

#[test]
fn repl_missing_annotation_is_error() {
    let (_, err, success) = run_repl("def f(x): return x\n");
    assert!(success); // REPL doesn't exit on errors
    assert!(
        err.contains("missing-param-annotation") || err.contains("missing-return-annotation"),
        "expected annotation error in stderr: {err}"
    );
}

/// A type error points into the input alone, by the characters on the screen.
/// The earlier input that defines `f` stays out of it.
#[test]
fn repl_type_error_points_into_the_input() {
    let input = "def f(x: int) -> int:\n    return x\n\ny = 1\nif y > 0:\n\té = f(\"a\")\n\n";
    let (_, err, success) = run_repl_level(input, 1);
    assert!(success);
    let expected = indoc! {r#"
        error[invalid-argument-type]: Argument to function `f` is incorrect
         --> <repl>:2:8
          |
        1 | if y > 0:
        2 |     é = f("a")
          |           ^^^ Expected `int`, found `Literal["a"]`
    "#};
    assert!(err.contains(expected), "stderr: {err}");
    assert!(!err.contains("def f"), "stderr: {err}");
}

#[test]
fn repl_writes_the_output_of_an_input_before_what_comes_next() {
    // Over a pipe Python keeps its output in a buffer, and `:type` answers
    // from the REPL itself.
    let (out, err, success) = run_repl("print(1)\n:type 1\n1 + 1\n:type 1\n");
    assert!(success, "stderr: {err}");
    assert_eq!(out, "1\nint\n2\nint\n");

    let (out, err, success) = run_repl_after_file(":type 1\n", 0, "print(1)\n");
    assert!(success, "stderr: {err}");
    assert_eq!(out, "1\nint\n");
}

#[test]
fn repl_annotated_function_ok() {
    let (out, err, success) = run_repl("def f(x: int) -> int:\n    return x * 2\n\nf(3)\n");
    assert!(success);
    assert!(!err.contains("missing"), "unexpected error: {err}");
    assert_eq!(out, "6\n");
}

#[test]
fn repl_level0_forbids_if() {
    let (_, err, success) = run_repl_level("if True:\n    pass\n\n", 0);
    assert!(success);
    assert!(
        err.contains("forbidden-selection"),
        "expected forbidden-selection in stderr: {err}"
    );
}

#[test]
fn repl_level1_allows_if() {
    let (out, _, success) = run_repl_level("if True:\n    print('ok')\n\n", 1);
    assert!(success);
    assert_eq!(out, "ok\n");
}
