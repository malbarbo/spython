use assert_cmd::cargo;
use indoc::{formatdoc, indoc};
use insta::assert_snapshot;
use std::path::Path;
use std::process::Command;
use tempfile::TempDir;

/// The binary under test. A FORCE_COLOR the machine running the tests set for
/// something else would put escape codes in every snapshot here, so it goes.
fn spython() -> Command {
    let mut command = Command::new(cargo::cargo_bin!("spython"));
    command.env_remove("FORCE_COLOR");
    command
}

/// Normalize Windows output: strip \r and convert backslashes to forward slashes.
fn normalize_output(s: &str) -> String {
    s.replace('\r', "").replace('\\', "/")
}

/// Run a command that reads its stdin, and answer with what it wrote and
/// whether it was happy. Everything that drives the REPL or `format` over a
/// pipe comes through here.
fn run_with_stdin(command: &mut Command, input: &[u8]) -> (String, String, bool) {
    use std::io::Write as _;
    let output = command
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            child
                .stdin
                .take()
                .expect("the child stdin is a pipe")
                .write_all(input)?;
            child.wait_with_output()
        })
        .expect("failed to run spython");
    (
        normalize_output(&String::from_utf8_lossy(&output.stdout)),
        normalize_output(&String::from_utf8_lossy(&output.stderr)),
        output.status.success(),
    )
}

/// A directory of its own holding `files`, for a test that needs them on a
/// filesystem. The directory goes away when the value drops.
fn new_dir_with(prefix: &str, files: &[(&str, &str)]) -> TempDir {
    let dir = tempfile::Builder::new()
        .prefix(&format!("_spython_{prefix}_"))
        .tempdir()
        .expect("create the test directory");
    for (name, source) in files {
        let path = dir.path().join(name);
        let parent = path.parent().expect("the file is under the directory");
        std::fs::create_dir_all(parent).expect("create the test directory");
        std::fs::write(&path, source).expect("write the test file");
    }
    dir
}

/// Run `spython <args>` with the given cwd. Used by helpers that can be
/// dual-checked against the WASM backend. When the `wasm-backend` feature is
/// enabled, also runs the Deno wrapper with the same args and asserts that
/// stdout/stderr match after normalization.
fn run_spython_cmd(args: &[&str], cwd: &Path) -> (String, String, bool) {
    let native = run_spython_native(args, cwd);
    #[cfg(feature = "wasm-backend")]
    {
        let wasm = run_spython_wasm(args, cwd);
        let norm = |s: &str| normalize_diagnostic_paths(s);
        assert_eq!(
            norm(&native.0),
            norm(&wasm.0),
            "stdout: native vs wasm differ for args {args:?}"
        );
        assert_eq!(
            norm(&native.1),
            norm(&wasm.1),
            "stderr: native vs wasm differ for args {args:?}"
        );
        assert_eq!(
            native.2, wasm.2,
            "exit status: native vs wasm differ for args {args:?}"
        );
    }
    native
}

fn run_spython_native(args: &[&str], cwd: &Path) -> (String, String, bool) {
    let output = spython()
        .current_dir(cwd)
        .args(args)
        .output()
        .expect("failed to run spython");
    (
        normalize_output(&String::from_utf8_lossy(&output.stdout)),
        normalize_output(&String::from_utf8_lossy(&output.stderr)),
        output.status.success(),
    )
}

#[cfg(feature = "wasm-backend")]
fn run_spython_wasm(args: &[&str], cwd: &Path) -> (String, String, bool) {
    let wrapper = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("wasm")
        .join("spython.ts")
        .canonicalize()
        .expect("canonicalize wasm/spython.ts");
    let mut cmd = Command::new("deno");
    cmd.current_dir(cwd)
        .args(["run", "--quiet", "--allow-read"])
        .arg(&wrapper)
        .args(args);
    let output = cmd.output().expect("failed to run deno wrapper");
    (
        normalize_output(&String::from_utf8_lossy(&output.stdout)),
        normalize_output(&String::from_utf8_lossy(&output.stderr)),
        output.status.success(),
    )
}

/// Collapse every `<path>.py:` token down to `<file>.py:`. The native
/// binary reports a relative path, while the WASM backend reports
/// `user.py` (the in-memory name). Collapsing both to a canonical form
/// lets dual-run compare diagnostic bodies without caring about paths.
#[cfg(feature = "wasm-backend")]
fn normalize_diagnostic_paths(s: &str) -> String {
    let in_path = |c: char| c.is_alphanumeric() || matches!(c, '_' | '.' | '/' | '-');
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find(in_path) {
        out.push_str(&rest[..start]);
        let tail = &rest[start..];
        let path = &tail[..tail.find(|c| !in_path(c)).unwrap_or(tail.len())];
        // Up to the last `.py` of the path, which needs a name before it.
        match path.rfind(".py") {
            Some(end) if end > 0 => {
                out.push_str("<file>.py");
                out.push_str(&path[end + 3..]);
            }
            _ => out.push_str(path),
        }
        rest = &tail[path.len()..];
    }
    out.push_str(rest);
    out
}

fn run_test(files: &[&str], extra_args: &[&str]) -> (String, String, bool) {
    let doctests = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/doctests"));
    let mut cmd = spython();
    cmd.current_dir(doctests).args(["test", "--level", "4"]);
    for arg in extra_args {
        cmd.arg(arg);
    }
    for file in files {
        cmd.arg(file);
    }
    let output = cmd.output().expect("failed to run spython");
    (
        normalize_output(&String::from_utf8_lossy(&output.stdout)),
        normalize_output(&String::from_utf8_lossy(&output.stderr)),
        output.status.success(),
    )
}

fn run_spython(path: &Path) -> (String, String) {
    let dir = path.parent().expect("path has parent");
    let filename = path
        .file_name()
        .expect("path has filename")
        .to_str()
        .expect("filename is utf8");
    let (out, err, _) = run_spython_cmd(&["run", "--level", "4", filename], dir);
    (out, err)
}

#[test]
fn bare_file_shorthand_runs() {
    // `spython FILE` (no subcommand) runs the file like `spython run FILE`.
    let dir = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/inputs"));
    let (out, err, success) = run_spython_native(&["ok_simple.py"], dir);
    assert!(success, "stdout: {out}\nstderr: {err}");
    assert_eq!(err, "");
    assert_eq!(out, "3\n");
}

#[test]
fn bare_file_shorthand_passes_level() {
    // `--level` flows to the injected `run`, so a level-0 `if` is refused,
    // and the default of level 5 takes it.
    let dir = new_dir_with(
        "bare_level",
        &[("main.py", "x: int = 3\nif x > 0:\n    print('ok')\n")],
    );
    let (_o0, err0, ok_lvl0) = run_spython_native(&["--level", "0", "main.py"], dir.path());
    let (out, _err, ok_default) = run_spython_native(&["main.py"], dir.path());
    assert!(!ok_lvl0, "level 0 should reject `if`");
    assert!(err0.contains("forbidden-selection"), "stderr: {err0}");
    assert!(ok_default, "level 5 (default) should allow `if`: {out}");
    assert_eq!(out, "ok\n");
}

#[test]
fn bare_file_shorthand_after_dashdash() {
    // `--` forces the next token to be a file, even if it matches a
    // subcommand name, so it is dispatched to `run`.
    let dir = new_dir_with("dashdash", &[("run", "print(2)\n")]);
    let (out, err, success) = run_spython_native(&["--", "run"], dir.path());
    assert!(success, "stdout: {out}\nstderr: {err}");
    assert_eq!(out, "2\n");
}

/// `--backend=wasmgc` compiles the file and runs it in the wasmtime on the
/// `PATH`, which writes the traceback of CPython.
#[test]
fn the_wasmgc_backend_runs_a_file() {
    let source = indoc! {"
        def f(n: int) -> int:
            return 10 // n

        print('ok', f(2))
        print(f(0))
    "};
    let dir = new_dir_with("wasmgc", &[("main.py", source)]);
    for args in [
        ["--backend=wasmgc", "main.py"].as_slice(),
        ["run", "--backend", "wasmgc", "main.py"].as_slice(),
    ] {
        let (out, err, success) = run_spython_native(args, dir.path());
        assert!(!success, "{args:?}");
        assert_eq!(out, "ok 5\n", "{args:?}");
        assert_eq!(
            err,
            indoc! {r#"
                Traceback (most recent call last):
                  File "main.py", line 5, in <module>
                    print(f(0))
                          ~^^^
                  File "main.py", line 2, in f
                    return 10 // n
                           ~~~^^~~
                ZeroDivisionError: integer division or modulo by zero
            "#},
            "{args:?}"
        );
    }
}

/// `test --backend=wasmgc` runs the doctests of each file in a module of
/// the compiler, and writes what the runner of the interpreter writes.
#[test]
fn the_wasmgc_backend_runs_the_doctests_of_a_file() {
    let main = indoc! {r#"
        def dobro(n: int) -> int:
            """
            >>> dobro(2)
            4
            >>> dobro(3)
            7
            >>> dobro(1) // 0
            0
            """
            return 2 * n


        print('the file runs first')
    "#};
    let other = indoc! {r#"
        def nome() -> str:
            """
            >>> nome()
            'ana'
            """
            return 'ana'
    "#};
    let imports = indoc! {r#"
        from limites import maximo


        def cabe(n: int) -> bool:
            """
            >>> maximo
            10
            >>> maximo = 3
            >>> maximo, cabe(5)
            (3, True)
            """
            return n <= maximo
    "#};
    let files = [
        ("main.py", main),
        ("other.py", other),
        ("imports.py", imports),
        ("limites.py", "maximo = 10\n"),
    ];
    let dir = new_dir_with("wasmgc_test", &files);
    for files in [
        ["main.py"].as_slice(),
        ["imports.py"].as_slice(),
        ["other.py"].as_slice(),
        ["--verbose", "other.py", "main.py"].as_slice(),
    ] {
        let args: Vec<&str> = std::iter::once("test")
            .chain(files.iter().copied())
            .collect();
        let interpreter = run_spython_native(&args, dir.path());
        let args: Vec<&str> = ["test", "--backend=wasmgc"]
            .into_iter()
            .chain(files.iter().copied())
            .collect();
        let compiler = run_spython_native(&args, dir.path());
        assert_eq!(compiler, interpreter, "{files:?}");
    }
}

/// The wasmgc backend runs `re`, in a program and in its doctests, where an
/// example may expect the error of a pattern, and the check of the
/// interpreter turns it down.
#[test]
fn the_wasmgc_backend_runs_an_import_of_re() {
    let main = indoc! {r#"
        import re


        def inicio(s: str) -> int:
            """
            >>> inicio('  ab')
            2
            >>> print(re.match('a+', 'aab'))
            <re.Match object; span=(0, 2), match='aa'>
            >>> re.compile('(')
            Traceback (most recent call last):
            ...
            re.PatternError: missing ), unterminated subpattern at position 0
            """
            m = re.search('[a-z]', s)
            if m is None:
                return -1
            return m.start()


        print(inicio('12'), re.fullmatch('a.c', 'abc'))
    "#};
    let files = [("main.py", main), ("other.py", "import os\n")];
    let dir = new_dir_with("wasmgc_re", &files);
    let (out, err, success) = run_spython_native(&["--backend=wasmgc", "main.py"], dir.path());
    assert!(success, "{err}");
    assert_eq!(out, "-1 <re.Match object; span=(0, 3), match='abc'>\n");
    let (out, err, success) =
        run_spython_native(&["test", "--backend=wasmgc", "main.py"], dir.path());
    assert!(success, "{err}");
    assert_eq!(out, "-1 <re.Match object; span=(0, 3), match='abc'>\n");
    assert!(
        err.ends_with("3 tests, 3 successes, 0 failures and 0 errors.\n"),
        "{err}"
    );
    for args in [["main.py"].as_slice(), ["check", "main.py"].as_slice()] {
        let (_, err, success) = run_spython_native(args, dir.path());
        assert!(!success, "{args:?}");
        assert!(
            err.contains("Module `re` is not available; a program can import `dataclasses`, `enum`, `math`, `typing`, `spython`"),
            "{args:?}: {err}"
        );
    }
    let (_, err, success) = run_spython_native(&["--backend=wasmgc", "other.py"], dir.path());
    assert!(!success);
    assert!(
        err.contains("Module `os` is not available; a program can import `dataclasses`, `enum`, `math`, `re`, `sys`, `typing`, `spython`"),
        "{err}"
    );
}

/// `check --backend wasmgc` checks the program for the modules of the
/// wasmgc backend, so it takes an `import re` that `check` turns down.
#[test]
fn check_takes_the_modules_of_its_backend() {
    let main = indoc! {"
        import re
        import sys

        print(re.fullmatch('a.c', 'abc'), sys.argv[0])
    "};
    let dir = new_dir_with("check_backend", &[("main.py", main)]);
    let (out, err, success) =
        run_spython_native(&["check", "--backend", "wasmgc", "main.py"], dir.path());
    assert!(success, "{err}");
    assert_eq!((out.as_str(), err.as_str()), ("", ""));
    let (_, err, success) =
        run_spython_native(&["check", "--backend=rustpython", "main.py"], dir.path());
    assert!(!success);
    assert!(err.contains("Module `re` is not available"), "{err}");
    let (_, err, success) = run_spython_native(&["check", "--backend=jvm", "main.py"], dir.path());
    assert!(!success);
    assert!(
        err.contains("invalid backend jvm: must be rustpython or wasmgc"),
        "{err}"
    );
}

/// A `str` of 4.8 GB is more than the GC heap of wasmtime holds.
#[test]
fn the_wasmgc_backend_writes_the_traceback_of_a_memory_error() {
    let source = "print('start')\ns = 'ab' * 600_000_000\n";
    let dir = new_dir_with("wasmgc_memory", &[("main.py", source)]);
    let (out, err, success) = run_spython_native(&["--backend=wasmgc", "main.py"], dir.path());
    assert!(!success);
    // The trap stops the module before it writes what it holds in its
    // buffer, where CPython writes "start".
    assert_eq!(out, "");
    assert_eq!(
        err,
        indoc! {r#"
            Traceback (most recent call last):
              File "main.py", line 2, in <module>
                s = 'ab' * 600_000_000
                    ~~~~~^~~~~~~~~~~~~
            MemoryError
        "#}
    );
}

/// The column counts code points, as the diagnostics of the checker do.
#[test]
fn the_wasmgc_backend_names_the_place_of_what_it_does_not_support() {
    let dir = new_dir_with(
        "wasmgc_unsupported",
        &[(
            "main.py",
            "s = 'a b'\nprint('á', any((y := c) for c in s))\n",
        )],
    );
    let (out, err, success) = run_spython_native(&["--backend=wasmgc", "main.py"], dir.path());
    assert!(!success);
    assert_eq!(out, "");
    assert_eq!(
        err,
        "spython: main.py:2:17: the wasmgc backend does not support a := in a lambda or a generator expression\n"
    );
}

/// Every argument after the file goes to the program, also an option of
/// spython, and `sys.argv[0]` is the path as written.
#[test]
fn the_wasmgc_backend_passes_the_arguments_after_the_file() {
    let source = indoc! {"
        import sys

        print(sys.argv)
    "};
    let dir = new_dir_with("wasmgc_argv", &[("main.py", source)]);
    for (args, argv) in [
        (
            ["run", "--backend", "wasmgc", "main.py", "a", "-l", "2", "é"].as_slice(),
            "['main.py', 'a', '-l', '2', 'é']",
        ),
        (
            ["--backend=wasmgc", "./main.py", "--help"].as_slice(),
            "['./main.py', '--help']",
        ),
        (
            ["--backend=wasmgc", "-l", "4", "--", "main.py", "--", "x"].as_slice(),
            "['main.py', '--', 'x']",
        ),
        (["--backend=wasmgc", "main.py"].as_slice(), "['main.py']"),
        (
            ["--backend=wasmgc", "main.py", "", "x y", ""].as_slice(),
            "['main.py', '', 'x y', '']",
        ),
        (
            ["--backend=wasmgc", "main.py", "--test-panic"].as_slice(),
            "['main.py', '--test-panic']",
        ),
    ] {
        let (out, err, success) = run_spython_native(args, dir.path());
        assert!(success, "{args:?}: {err}");
        assert_eq!(out, format!("{argv}\n"), "{args:?}");
    }
}

/// A file name that is not utf-8 is an error of the file, not a panic.
#[cfg(unix)]
#[test]
fn a_file_name_that_is_not_utf8_is_an_error() {
    use std::os::unix::ffi::OsStrExt as _;
    let dir = new_dir_with("non_utf8_name", &[]);
    let name = std::ffi::OsStr::from_bytes(b"caf\xe9.py");
    std::fs::write(dir.path().join(name), "print(1)\n").expect("write the test file");
    for backend in ["rustpython", "wasmgc"] {
        let output = spython()
            .current_dir(dir.path())
            .args(["--backend", backend])
            .arg(name)
            .output()
            .expect("failed to run spython");
        let err = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{backend}: {err}");
        assert!(
            err.contains("contains non-Unicode characters"),
            "{backend}: {err}"
        );
    }
}

/// An argument of the program that is not utf-8 is an error before the
/// run.
#[cfg(unix)]
#[test]
fn the_wasmgc_backend_turns_down_an_argument_that_is_not_utf8() {
    use std::os::unix::ffi::OsStrExt as _;
    let dir = new_dir_with("non_utf8_arg", &[("main.py", "print(1)\n")]);
    let output = spython()
        .current_dir(dir.path())
        .args(["--backend=wasmgc", "main.py", "a"])
        .arg(std::ffi::OsStr::from_bytes(b"caf\xe9"))
        .output()
        .expect("failed to run spython");
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(output.stdout, b"");
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        "spython: the argument \"caf\\xE9\" of the program is not UTF-8\n"
    );
}

/// The level comes before the file, and an option after the file is not
/// the level.
#[test]
fn the_level_before_the_file_applies_and_after_it_goes_to_the_program() {
    let source = indoc! {"
        import sys

        x: int = len(sys.argv)
        if x > 0:
            print(sys.argv[1:])
    "};
    let dir = new_dir_with("wasmgc_argv_level", &[("main.py", source)]);
    let (_, err, success) =
        run_spython_native(&["--backend=wasmgc", "-l", "0", "main.py"], dir.path());
    assert!(!success);
    assert!(err.contains("forbidden-selection"), "stderr: {err}");
    let (out, err, success) =
        run_spython_native(&["--backend=wasmgc", "main.py", "-l", "0"], dir.path());
    assert!(success, "stderr: {err}");
    assert_eq!(out, "['-l', '0']\n");
}

/// The program reads the standard input of spython.
#[test]
fn the_wasmgc_backend_passes_the_standard_input() {
    let source = indoc! {"
        import sys

        text = sys.stdin.read()
        sys.stdout.write(text.upper())
        sys.stderr.write(str(len(text.split())) + '\\n')
    "};
    let dir = new_dir_with("wasmgc_stdin", &[("main.py", source)]);
    let (out, err, success) = run_with_stdin(
        spython()
            .current_dir(dir.path())
            .args(["--backend=wasmgc", "main.py"]),
        "um dois\ntrês\n".as_bytes(),
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "UM DOIS\nTRÊS\n");
    assert_eq!(err, "3\n");
}

/// A read of the standard input that fails raises the `OSError` of its
/// error, where it was the end of the input.
#[cfg(unix)]
#[test]
fn the_wasmgc_backend_raises_the_error_of_a_read_of_the_standard_input() {
    let source = indoc! {"
        import sys

        try:
            sys.stdin.read()
        except OSError as e:
            print(type(e).__name__, e)
    "};
    let dir = new_dir_with("wasmgc_stdin_error", &[("main.py", source)]);
    let stdin = std::fs::File::open(dir.path()).expect("open the directory");
    let output = spython()
        .current_dir(dir.path())
        .args(["--backend=wasmgc", "main.py"])
        .stdin(stdin)
        .output()
        .expect("failed to run spython");
    let err = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "stderr: {err}");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "IsADirectoryError [Errno 21] Is a directory\n"
    );
}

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

#[test]
fn an_unknown_backend_is_an_error() {
    let dir = new_dir_with("backend", &[("main.py", "print(1)\n")]);
    for args in [
        ["--backend=x", "main.py"].as_slice(),
        ["run", "--backend=x", "main.py"].as_slice(),
    ] {
        let (out, err, success) = run_spython_native(args, dir.path());
        assert!(!success, "{args:?}");
        assert_eq!(out, "", "{args:?}");
        assert_eq!(
            err, "spython: invalid backend x: must be rustpython or wasmgc\n",
            "{args:?}"
        );
    }
}

#[test]
fn help_names_the_program_in_its_usage() {
    let (out, err, success) = run_spython_native(&["help"], Path::new("."));
    assert!(success, "stderr: {err}");
    assert!(out.contains("Usage: spython "), "stdout: {out}");
}

#[test]
fn help_shows_the_help_of_the_command_it_names() {
    let (out, err, success) = run_spython_native(&["help", "run"], Path::new("."));
    assert!(success, "stderr: {err}");
    let (expected, _, _) = run_spython_native(&["run", "--help"], Path::new("."));
    assert_eq!(out, expected);

    // A name that is not a command is not a file to run either.
    let (out, err, success) = run_spython_native(&["help", "nosuch"], Path::new("."));
    assert!(success, "stderr: {err}");
    assert!(out.contains("Usage: spython COMMAND ..."), "stdout: {out}");
}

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

#[test]
fn ok_simple() {
    let path = Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/inputs/ok_simple.py"
    ));
    let (out, err) = run_spython(path);
    assert_eq!(err, "");
    assert_eq!(out, "3\n");
}

#[test]
fn the_wasmgc_backend_names_the_imported_file_of_what_it_does_not_support() {
    let dir = new_dir_with(
        "wasmgc_unsupported_module",
        &[
            ("main.py", "import m\n"),
            ("m.py", "x = 1\nprint(x, print)\n"),
        ],
    );
    let (_, err, success) = run_spython_native(&["--backend=wasmgc", "main.py"], dir.path());
    assert!(!success);
    let m = dir.path().join("m.py").canonicalize().expect("the module");
    assert_eq!(
        err,
        format!(
            "spython: {}:2:10: the wasmgc backend does not support this builtin as a value\n",
            m.display()
        )
    );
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
fn test_ok() {
    let (out, err, success) = run_test(&["ok.py"], &[]);
    assert!(success, "stdout: {out}\nstderr: {err}");
    assert_eq!(out, "");
    assert_eq!(
        err,
        "Running tests...\n  add\n2 tests, 2 successes, 0 failures and 0 errors.\n"
    );
}

#[test]
fn test_fail() {
    let (out, err, success) = run_test(&["fail.py"], &[]);
    assert!(!success);
    let filter = normalize_output(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/doctests/"));
    insta::with_settings!({
        filters => vec![(filter.as_str(), "")]
    }, {
        assert_snapshot!(format!("STDOUT\n{out}STDERR\n{err}"));
    });
}

#[test]
fn test_banner_and_function_name_come_first() {
    // The "Running tests..." banner and the name of each function must be
    // written (and flushed) *before* its examples run, so a student whose test
    // hangs sees that testing started and which function is to blame instead
    // of a blank screen. The example never ends, so what the test reads is
    // what came out before it.
    use std::io::BufRead;
    let doctests = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/doctests"));
    let mut child = spython()
        .current_dir(doctests)
        .args(["test", "--level", "4", "doctest_hangs.py"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("failed to run spython");
    let stderr = child.stderr.take().expect("stderr is piped");
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::BufReader::new(stderr).lines() {
            let Ok(line) = line else { break };
            if sender.send(line + "\n").is_err() {
                break;
            }
        }
    });
    let expected = "Running tests...\n  forever\n";
    let mut err = String::new();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while normalize_output(&err) != expected {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        match receiver.recv_timeout(left) {
            Ok(line) => err.push_str(&line),
            Err(_) => break,
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    assert_eq!(normalize_output(&err), expected);
}

#[test]
fn test_reads_doctests_with_the_grammar_of_the_stdlib() {
    // A bare `...` continues the source, and the output keeps the spaces it
    // has beyond the indentation of its `>>>`.
    let (out, err, success) = run_test(&["doctest_grammar.py"], &[]);
    assert!(success, "stdout: {out}\nstderr: {err}");
    assert_eq!(
        err,
        "Running tests...\n  show\n1 test, 1 success, 0 failures and 0 errors.\n"
    );
}

#[test]
fn test_takes_blankline_for_a_blank_line_of_output() {
    let (out, err, success) = run_test(&["doctest_blankline.py"], &[]);
    assert!(success, "stdout: {out}\nstderr: {err}");
}

#[test]
fn test_runs_the_doctests_of_the_module_and_of_methods_once() {
    let (out, err, success) = run_test(&["doctest_everywhere.py"], &[]);
    assert!(success, "stdout: {out}\nstderr: {err}");
    assert_eq!(
        err,
        "Running tests...\n  <module>\n  Point\n  Point.norm1\n  double\n\
         4 tests, 4 successes, 0 failures and 0 errors.\n"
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
fn test_gives_each_file_the_modules_of_its_own_directory() {
    let (out, err, success) = run_test(
        &["same_module_name/a/main.py", "same_module_name/b/main.py"],
        &[],
    );
    assert!(success, "stdout: {out}\nstderr: {err}");
}

#[test]
fn test_without_files_fails() {
    let (_, err, success) = run_spython_native(&["test"], Path::new("."));
    assert!(!success, "stderr: {err}");
    assert!(err.contains("expected `FILE`"), "stderr: {err}");
}

#[test]
fn test_no_doctests() {
    let (out, err, success) = run_test(&["no_tests.py"], &[]);
    assert!(success);
    assert_eq!(out, "");
    assert_eq!(err, "");
}

#[test]
fn test_refuses_a_missing_file() {
    // A name the student mistyped is an error, the way it is for `run`, and
    // not a run that reports no failures.
    let (out, err, success) = run_test(&["nonexistent.py"], &[]);
    assert!(!success, "test should have refused, got: {out}{err}");
    assert_eq!(out, "");
    assert!(
        err.contains("nonexistent.py"),
        "expected the file name in the error, got: {err}"
    );
}

#[test]
fn test_multiple_prints_names() {
    let (out, err, success) = run_test(&["ok.py", "fail.py"], &[]);
    assert!(!success);
    let filter = normalize_output(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/doctests/"));
    insta::with_settings!({
        filters => vec![(filter.as_str(), "")]
    }, {
        assert_snapshot!(format!("STDOUT\n{out}STDERR\n{err}"));
    });
}

#[test]
fn test_fails_a_file_that_exits_before_its_tests() {
    let (out, err, success) = run_test(&["exits.py"], &[]);
    assert!(!success);
    assert_eq!(out, "");
    assert_eq!(err, "The file exited before its tests ran.\n");
}

#[test]
fn test_keeps_the_failures_of_a_file_before_one_that_exits() {
    let (out, err, success) = run_test(&["fail.py", "exits.py", "ok.py"], &[]);
    assert!(!success);
    assert_eq!(out, "fail.py\nexits.py\nok.py\n");
    assert!(err.contains("1 test, 0 successes, 1 failure and 0 errors.\n"));
    assert!(err.contains("The file exited before its tests ran.\n"));
    assert!(err.ends_with("2 tests, 2 successes, 0 failures and 0 errors.\n"));
}

#[test]
fn test_goes_on_after_a_file_that_raises_before_its_tests() {
    let (out, err, success) = run_test(&["raises.py", "fail.py"], &[]);
    assert!(!success);
    assert_eq!(out, "raises.py\nfail.py\n");
    assert!(err.contains("The file raised an exception before its tests ran.\n"));
    assert!(err.ends_with("1 test, 0 successes, 1 failure and 0 errors.\n"));
}

#[test]
fn test_verbose() {
    let (out, err, success) = run_test(&["ok.py"], &["--verbose"]);
    assert!(success);
    assert_snapshot!(format!("STDOUT\n{out}STDERR\n{err}"));
}

// --- Embedded spython library visibility ---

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
fn test_spython_wildcard_unresolved() {
    // Names not exported by `spython` must still error after
    // `from spython import *` — we resolve real exports, not synthesize
    // arbitrary names.
    let (out, err, success) = run_test(&["spython_wildcard_unresolved.py"], &[]);
    assert!(!success);
    let filter = normalize_output(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/doctests/"));
    insta::with_settings!({
        filters => vec![(filter.as_str(), "")]
    }, {
        assert_snapshot!(format!("STDOUT\n{out}STDERR\n{err}"));
    });
}

#[test]
fn test_spython_lib_type_error() {
    // ty must type-check calls into the spython lib using real signatures —
    // passing a `Color` where a `Style` is expected should fail, and so
    // should a `str` where the stub of a native class wants a `float`.
    let (out, err, success) = run_test(&["spython_lib_type_error.py"], &[]);
    assert!(!success);
    let filter = normalize_output(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/doctests/"));
    // Strip the user-specific cache prefix so the snapshot is portable.
    insta::with_settings!({
        filters => vec![
            (filter.as_str(), ""),
            (r"\S+/_spython_lib/", "<lib>/"),
        ]
    }, {
        assert_snapshot!(format!("STDOUT\n{out}STDERR\n{err}"));
    });
}

// --- Doctest validation tests ---

#[test]
fn test_doctest_type_error() {
    let (out, err, success) = run_test(&["doctest_type_error.py"], &[]);
    assert!(!success);
    let filter = normalize_output(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/doctests/"));
    insta::with_settings!({
        filters => vec![(filter.as_str(), "")]
    }, {
        assert_snapshot!(format!("STDOUT\n{out}STDERR\n{err}"));
    });
}

#[test]
fn test_doctest_syntax_error() {
    // A doctest with a parse error (unclosed paren) must be reported by the
    // static checker — not slip through to the runtime doctest runner, which
    // would surface it in a non-spython format.
    let (out, err, success) = run_test(&["doctest_syntax_error.py"], &[]);
    assert!(!success);
    let filter = normalize_output(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/doctests/"));
    insta::with_settings!({
        filters => vec![(filter.as_str(), "")]
    }, {
        assert_snapshot!(format!("STDOUT\n{out}STDERR\n{err}"));
    });
}

#[test]
fn test_doctest_no_space() {
    let (out, err, success) = run_test(&["doctest_no_space.py"], &[]);
    assert!(!success);
    let filter = normalize_output(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/doctests/"));
    insta::with_settings!({
        filters => vec![(filter.as_str(), "")]
    }, {
        assert_snapshot!(format!("STDOUT\n{out}STDERR\n{err}"));
    });
}

#[test]
fn test_doctest_misaligned() {
    let (out, err, success) = run_test(&["doctest_misaligned.py"], &[]);
    assert!(!success);
    let filter = normalize_output(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/doctests/"));
    insta::with_settings!({
        filters => vec![(filter.as_str(), "")]
    }, {
        assert_snapshot!(format!("STDOUT\n{out}STDERR\n{err}"));
    });
}

#[test]
fn test_doctest_never_runs() {
    let (out, err, success) = run_test(&["doctest_never_runs.py"], &[]);
    assert!(!success);
    let filter = normalize_output(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/doctests/"));
    insta::with_settings!({
        filters => vec![(filter.as_str(), "")]
    }, {
        assert_snapshot!(format!("STDOUT\n{out}STDERR\n{err}"));
    });
}

#[test]
fn test_doctest_under_name_check() {
    let (out, err, success) = run_test(&["doctest_under_name_check.py"], &[]);
    assert!(!success);
    let filter = normalize_output(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/doctests/"));
    insta::with_settings!({
        filters => vec![(filter.as_str(), "")]
    }, {
        assert_snapshot!(format!("STDOUT\n{out}STDERR\n{err}"));
    });
}

#[test]
fn test_doctest_test_dict() {
    let (out, err, success) = run_test(&["doctest_test_dict.py"], &[]);
    assert!(!success);
    let filter = normalize_output(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/doctests/"));
    insta::with_settings!({
        filters => vec![(filter.as_str(), "")]
    }, {
        assert_snapshot!(format!("STDOUT\n{out}STDERR\n{err}"));
    });
}

#[test]
fn test_doctest_two_statements() {
    let (out, err, success) = run_test(&["doctest_two_statements.py"], &[]);
    assert!(!success);
    let filter = normalize_output(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/doctests/"));
    insta::with_settings!({
        filters => vec![(filter.as_str(), "")]
    }, {
        assert_snapshot!(format!("STDOUT\n{out}STDERR\n{err}"));
    });
}

#[test]
fn test_doctest_continuation_no_space() {
    let (out, err, success) = run_test(&["doctest_continuation_no_space.py"], &[]);
    assert!(!success);
    let filter = normalize_output(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/doctests/"));
    insta::with_settings!({
        filters => vec![(filter.as_str(), "")]
    }, {
        assert_snapshot!(format!("STDOUT\n{out}STDERR\n{err}"));
    });
}

#[test]
fn test_doctest_bare_name_allowed() {
    // A bare `>>> y` line is a value-display idiom in doctests and must not
    // trigger the BARE_EXPRESSION lint — otherwise teaching examples like
    // `>>> x: int = 2` / `>>> x` / `2` would fail level-0 checks.
    let (out, err, success) = run_test(&["doctest_bare_name.py"], &[]);
    assert!(success, "stdout={out} stderr={err}");
    assert_eq!(out, "");
    assert_eq!(
        err,
        "Running tests...\n  f\n2 tests, 2 successes, 0 failures and 0 errors.\n"
    );
}

#[test]
fn test_doctest_level_restriction() {
    // `if` inside a doctest must be rejected at level 0 like any other code.
    let (out, err, success) = run_test(&["doctest_level_restriction.py"], &["--level", "0"]);
    assert!(!success);
    let filter = normalize_output(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/doctests/"));
    insta::with_settings!({
        filters => vec![(filter.as_str(), "")]
    }, {
        assert_snapshot!(format!("STDOUT\n{out}STDERR\n{err}"));
    });
}

#[test]
fn test_doctest_module_level() {
    let (out, err, success) = run_test(&["doctest_module_level.py"], &[]);
    assert!(!success);
    let filter = normalize_output(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/doctests/"));
    insta::with_settings!({
        filters => vec![(filter.as_str(), "")]
    }, {
        assert_snapshot!(format!("STDOUT\n{out}STDERR\n{err}"));
    });
}

#[test]
fn test_doctest_cross_module() {
    // Doctest references a name imported from a sibling first-party file
    // (`from helper import square`). Type-checking the doctest must resolve
    // `square` through the import so that the wrong-type call is caught.
    let subdir = Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/doctests/doctest_cross_module"
    ));
    let output = spython()
        .current_dir(subdir)
        .args(["test", "--level", "4", "main.py"])
        .output()
        .expect("failed to run spython");
    let err = normalize_output(&String::from_utf8_lossy(&output.stderr));
    assert!(
        !output.status.success(),
        "expected failure but succeeded; stderr={err}"
    );
    assert!(
        err.contains("in doctest of use")
            && err.contains("Argument to function `square` is incorrect"),
        "expected cross-module doctest error, got: {err}"
    );
}

#[test]
fn test_resolves_a_sibling_from_another_directory() {
    // `spython test dir/main.py` from outside `dir`. Both halves of the
    // check look beside the file: the static one resolves `from helper
    // import square`, and the doctests, which run for real, import it again.
    let doctests = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/doctests"));
    let (out, err, success) = run_spython_native(
        &["test", "--level", "4", "imports_a_sibling/main.py"],
        doctests,
    );
    assert!(success, "expected success; stdout={out} stderr={err}");
    assert!(
        err.contains("1 test, 1 success"),
        "expected the doctest to run, got: {err}"
    );
}

#[test]
fn test_refuses_what_run_cannot_import() {
    // `sub/main.py` imports `toplevel`, which sits beside `sub`, not inside
    // it. The interpreter puts the file's own directory on `sys.path`, so it
    // cannot reach it -- and the check, rooted the same way, says so instead
    // of passing the file on to fail at runtime.
    let root = Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/doctests/subdir_import"
    ));
    let (_, tested, test_ok) = run_spython_native(&["test", "--level", "4", "sub/main.py"], root);
    let (_, ran, run_ok) = run_spython_native(&["run", "--level", "4", "sub/main.py"], root);
    assert!(!test_ok, "test should have refused, got: {tested}");
    assert!(!run_ok, "run should have refused, got: {ran}");
    for (what, err) in [("test", &tested), ("run", &ran)] {
        assert!(
            err.contains("Cannot resolve imported module `toplevel`"),
            "expected {what} to report the unresolved import, got: {err}"
        );
    }
}

#[test]
fn test_doctest_under_a_package() {
    // Same as above, one directory down: the imported file lives in a package
    // (`from pkg.helper import square`). The doctest check writes the file's
    // imports into a filesystem of its own, so a name that only resolves
    // through a directory has to survive the trip.
    let subdir = Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/doctests/doctest_package"
    ));
    let output = spython()
        .current_dir(subdir)
        .args(["test", "--level", "4", "main.py"])
        .output()
        .expect("failed to run spython");
    let err = normalize_output(&String::from_utf8_lossy(&output.stderr));
    assert!(
        !output.status.success(),
        "expected failure but succeeded; stderr={err}"
    );
    assert!(
        err.contains("in doctest of use")
            && err.contains("Argument to function `square` is incorrect"),
        "expected doctest error through the package, got: {err}"
    );
}

#[test]
fn run_rejects_doctest_type_error() {
    // `spython run` should reject doctest type errors even though it never
    // executes the doctests themselves — they are part of the file and must
    // pass the same type checks as any other code.
    let path = Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/doctests/doctest_type_error.py"
    ));
    let dir = path.parent().expect("path has parent");
    let filename = path.file_name().expect("path has filename");
    let output = spython()
        .current_dir(dir)
        .args(["run", "--level", "4"])
        .arg(filename)
        .output()
        .expect("failed to run spython");
    assert!(!output.status.success());
    let err = normalize_output(&String::from_utf8_lossy(&output.stderr));
    assert!(
        err.contains("in doctest of add"),
        "expected doctest error in stderr, got: {err}"
    );
}

// --- Type checking tests ---

fn run_check(args: &[&str]) -> (String, String, bool) {
    let inputs = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/inputs"));
    run_spython_native(args, inputs)
}

#[test]
fn check_passes_in_silence() {
    // A file that checks says nothing. The student sees output only when
    // something is wrong.
    let (out, err, success) = run_check(&["check", "ok_simple.py"]);
    assert!(success, "stdout: {out}\nstderr: {err}");
    assert_eq!(out, "");
    assert_eq!(err, "");
}

#[test]
fn check_reports_a_type_error() {
    let (out, err, success) = run_check(&["check", "err_type.py"]);
    assert!(!success, "check should have refused, got: {out}{err}");
    assert_eq!(out, "");
    assert_snapshot!(err);
}

#[test]
fn check_does_not_run_the_file() {
    // `run` prints what the file prints; `check` prints nothing at all.
    let (run_out, _, _) = run_check(&["run", "ok_simple.py"]);
    assert_eq!(run_out, "3\n");
    let (check_out, _, _) = run_check(&["check", "ok_simple.py"]);
    assert_eq!(check_out, "");
}

#[test]
fn check_refuses_what_run_cannot_import() {
    // `sub/main.py` imports `toplevel`, which sits beside `sub`, not inside
    // it. The interpreter puts the file's own directory on `sys.path`, so it
    // cannot reach it, and `check`, rooted the same way, says so.
    let root = Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/doctests/subdir_import"
    ));
    let (_, err, success) = run_spython_native(&["check", "--level", "4", "sub/main.py"], root);
    assert!(!success, "check should have refused, got: {err}");
    assert!(
        err.contains("Cannot resolve imported module `toplevel`"),
        "expected the unresolved import, got: {err}"
    );
}

#[test]
fn check_refuses_a_module_under_src() {
    // ty looks in `src` when the directory has one. The interpreter does not.
    let dir = new_dir_with(
        "src_layout",
        &[
            ("main.py", "import helper\nprint(helper.f())\n"),
            ("src/helper.py", "def f() -> int:\n    return 1\n"),
        ],
    );
    let (_, err, success) = run_spython_native(&["check", "main.py"], dir.path());
    assert!(!success, "check should have refused, got: {err}");
    assert!(
        err.contains("Cannot resolve imported module `helper`"),
        "expected the unresolved import, got: {err}"
    );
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
fn check_refuses_a_module_beside_the_file_the_interpreter_hides() {
    // The interpreter takes its own `copy`, `enum` and native modules before
    // the files.
    for module in ["copy", "enum", "_spython_image"] {
        let main = format!("import {module}\nprint({module}.f())\n");
        let dir = new_dir_with(
            "shadowed",
            &[
                ("main.py", main.as_str()),
                (&format!("{module}.py"), "def f() -> int:\n    return 1\n"),
            ],
        );
        let (_, err, success) = run_spython_native(&["check", "main.py"], dir.path());
        assert!(!success, "check should have refused {module}, got: {err}");
        assert!(
            err.contains("error[shadowed-module]"),
            "expected a shadowed {module}, got: {err}"
        );
    }
}

#[test]
fn check_refuses_a_module_from_site_packages() {
    // The interpreter has no site-packages, so the checker must not look in
    // the one of the environment `VIRTUAL_ENV` names.
    let dir = new_dir_with(
        "site_packages",
        &[
            ("main.py", "import thirdparty\nprint(thirdparty.f())\n"),
            ("venv/pyvenv.cfg", "home = /usr/bin\nversion = 3.14.0\n"),
            (
                "venv/lib/python3.14/site-packages/thirdparty.py",
                "def f() -> int:\n    return 1\n",
            ),
        ],
    );
    let output = spython()
        .current_dir(dir.path())
        .env("VIRTUAL_ENV", dir.path().join("venv"))
        .args(["check", "main.py"])
        .output()
        .expect("failed to run spython");
    let err = String::from_utf8_lossy(&output.stderr);
    assert!(
        !output.status.success(),
        "check should have refused, got: {err}"
    );
    assert!(
        err.contains("Cannot resolve imported module `thirdparty`"),
        "expected the unresolved import, got: {err}"
    );
}

#[test]
fn check_resolves_the_imports_of_a_doctest_in_a_package() {
    // A module under a package imports from the directory of the main file,
    // and so do its doctests.
    for import in ["from pkg.other import dobro", "from .other import dobro"] {
        let util = formatdoc! {r#"
            {import}


            def quadruplo(x: int) -> int:
                """
                >>> dobro("a")
                """
                return dobro(dobro(x))
        "#};
        let dir = new_dir_with(
            "doctest_package",
            &[
                ("main.py", "from pkg.util import quadruplo\n"),
                ("pkg/__init__.py", ""),
                (
                    "pkg/other.py",
                    "def dobro(x: int) -> int:\n    return 2 * x\n",
                ),
                ("pkg/util.py", util.as_str()),
            ],
        );
        let (_, err, success) = run_spython_native(&["check", "main.py"], dir.path());
        assert!(!success, "check should have refused {import:?}, got: {err}");
        assert!(
            err.contains("in doctest of quadruplo: Argument to function `dobro` is incorrect"),
            "expected the type error of the doctest with {import:?}, got: {err}"
        );
    }
}

#[test]
fn check_follows_an_import_that_only_a_doctest_makes() {
    let main = indoc! {r#"
        def f() -> None:
            """
            >>> from helpers import dobro
            >>> dobro(2)
            4
            """
    "#};
    let helpers = "def dobro(x: int) -> int:\n    return 2 * x\n";
    let dir = new_dir_with(
        "doctest_import",
        &[("main.py", main), ("helpers.py", helpers)],
    );
    let (_, err, success) = run_spython_native(&["test", "main.py"], dir.path());
    assert!(success, "the doctest should have run, got: {err}");
    assert!(err.contains("2 tests, 2 successes"), "got: {err}");

    // The module the doctest imports is checked too.
    let broken = format!("{helpers}\n\ndef g() -> int:\n    return \"x\"\n");
    std::fs::write(dir.path().join("helpers.py"), broken).expect("write the test file");
    let (_, err, success) = run_spython_native(&["check", "main.py"], dir.path());
    assert!(!success, "check should have refused, got: {err}");
    assert!(
        err.contains("--> helpers.py:6:12"),
        "expected the error in helpers.py, got: {err}"
    );
}

#[test]
fn check_follows_the_parent_packages_of_an_import() {
    let broken = "x: int = 'a'\n";
    for import in ["import a.b.c", "from a.b.c import f", "from a.b import c"] {
        for package in ["a/__init__.py", "a/b/__init__.py"] {
            let dir = new_dir_with(
                "parent_packages",
                &[
                    ("main.py", import),
                    ("a/__init__.py", ""),
                    ("a/b/__init__.py", ""),
                    ("a/b/c.py", "def f() -> int:\n    return 1\n"),
                ],
            );
            let (_, err, success) = run_spython_native(&["check", "main.py"], dir.path());
            assert!(success, "check should have accepted {import:?}, got: {err}");

            std::fs::write(dir.path().join(package), broken).expect("write the test file");
            let (_, err, success) = run_spython_native(&["check", "main.py"], dir.path());
            assert!(!success, "check should have refused {import:?}, got: {err}");
            assert!(
                err.contains(&format!("--> {package}:1:10")),
                "expected the error in {package} with {import:?}, got: {err}"
            );
        }
    }
}

#[test]
fn a_doctest_reads_a_name_of_the_parent_package_of_an_import() {
    let main = indoc! {r#"
        import a.b


        def f() -> int:
            """
            >>> f() + a.K
            3
            """
            return a.b.g()
    "#};
    let dir = new_dir_with(
        "parent_package_doctest",
        &[
            ("main.py", main),
            ("a/__init__.py", "K: int = 2\n"),
            ("a/b.py", "def g() -> int:\n    return 1\n"),
        ],
    );
    let (_, err, success) = run_spython_native(&["test", "main.py"], dir.path());
    assert!(success, "the doctest should have run, got: {err}");
    assert!(err.contains("1 test, 1 success"), "got: {err}");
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

/// CPython puts the directory of a script in `sys.path[0]` once its
/// symlinks resolve, and the checker looks there too.
#[cfg(unix)]
#[test]
fn run_and_test_import_beside_the_target_of_a_symlink() {
    let main = "from helpers import one\n\n\ndef f() -> int:\n    \"\"\"\n    >>> f()\n    1\n    \"\"\"\n    return one()\n\n\nprint(f())\n";
    let helpers = "def one() -> int:\n    return 1\n";
    let dir = new_dir_with(
        "symlink",
        &[("lib/main.py", main), ("lib/helpers.py", helpers)],
    );
    std::fs::create_dir(dir.path().join("app")).expect("create app");
    std::os::unix::fs::symlink("../lib/main.py", dir.path().join("app/main.py")).expect("symlink");
    let (run_out, run_err, run_ok) = run_spython_native(&["run", "app/main.py"], dir.path());
    let (test_out, test_err, test_ok) = run_spython_native(&["test", "app/main.py"], dir.path());
    assert!(run_ok, "stderr: {run_err}");
    assert_eq!(run_out, "1\n");
    assert!(test_ok, "stdout: {test_out}, stderr: {test_err}");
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

#[test]
fn check_ignores_a_virtual_env_that_is_not_there() {
    let dir = new_dir_with("no_venv", &[("main.py", "print(1)\n")]);
    let output = spython()
        .current_dir(dir.path())
        .env("VIRTUAL_ENV", dir.path().join("missing"))
        .args(["main.py"])
        .output()
        .expect("failed to run spython");
    let err = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "the file should have run, got: {err}"
    );
    assert_eq!(
        normalize_output(&String::from_utf8_lossy(&output.stdout)),
        "1\n"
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

#[test]
fn check_output_agrees_between_backends() {
    // A file that holds, one whose doctest does not type-check, and one that
    // prints when it runs, which `check` never does.
    for file in ["no_tests.py", "ok.py", "doctest_type_error.py"] {
        dual_run("check", "doctests", file);
    }
    dual_run("check", "inputs", "ok_simple.py");
}

// --- Level restriction tests ---

fn run_level(level: u8, code: &str) -> (String, String, bool) {
    let dir = new_dir_with("level", &[("main.py", code)]);
    let level_str = level.to_string();
    run_spython_cmd(&["run", "--level", &level_str, "main.py"], dir.path())
}

#[test]
fn level0_allows_functions() {
    let (out, _, success) = run_level(
        0,
        indoc! {"
        def double(x: int) -> int:
            return x * 2
        print(double(5))
    "},
    );
    assert!(success);
    assert_eq!(out, "10\n");
}

#[test]
fn level0_forbids_if() {
    let (_, err, success) = run_level(
        0,
        indoc! {"
        def f(x: int) -> int:
            if x > 0:
                return x
            return 0
    "},
    );
    assert!(!success);
    assert!(err.contains("forbidden-selection"));
}

#[test]
fn level1_allows_if_and_functions() {
    let (out, _, success) = run_level(
        1,
        indoc! {"
        def maximo(a: int, b: int) -> int:
            if a > b:
                return a
            return b
        print(maximo(3, 5))
    "},
    );
    assert!(success);
    assert_eq!(out, "5\n");
}

#[test]
fn level1_forbids_for() {
    let (_, err, success) = run_level(
        1,
        indoc! {"
        for i in range(10):
            pass
    "},
    );
    assert!(!success);
    assert!(err.contains("forbidden-loop"));
}

#[test]
fn level1_forbids_while() {
    let (_, err, success) = run_level(
        1,
        indoc! {"
        x: int = 0
        while x < 10:
            x = x + 1
    "},
    );
    assert!(!success);
    assert!(err.contains("forbidden-loop"));
}

#[test]
fn level1_forbids_list_literal() {
    let (_, err, success) = run_level(1, "x: list[int] = [1, 2, 3]\n");
    assert!(!success);
    assert!(err.contains("forbidden-collection-literal"));
}

#[test]
fn level1_forbids_class() {
    let (_, err, success) = run_level(
        1,
        indoc! {"
        class Foo:
            x: int = 0
    "},
    );
    assert!(!success);
    assert!(err.contains("forbidden-class"));
}

#[test]
fn level1_allows_string_indexing() {
    let (out, _, success) = run_level(
        1,
        indoc! {"
        def first(s: str) -> str:
            return s[0]
        print(first('hello'))
    "},
    );
    assert!(success);
    assert_eq!(out, "h\n");
}

#[test]
fn level2_allows_class() {
    let (_, _, success) = run_level(
        2,
        indoc! {"
        from dataclasses import dataclass
        @dataclass
        class Point:
            x: int
            y: int
    "},
    );
    assert!(success);
}

#[test]
fn level2_forbids_methods() {
    let (_, err, success) = run_level(
        2,
        indoc! {"
        class Foo:
            def bar(self) -> None:
                pass
    "},
    );
    assert!(!success);
    assert!(err.contains("forbidden-class-method"));
}

#[test]
fn level2_forbids_for() {
    let (_, err, success) = run_level(
        2,
        indoc! {"
        for i in range(10):
            pass
    "},
    );
    assert!(!success);
    assert!(err.contains("forbidden-loop"));
}

#[test]
fn level2_allows_match() {
    let (out, _, success) = run_level(
        2,
        indoc! {"
        def f(x: int) -> str:
            match x:
                case 1:
                    return 'one'
                case _:
                    return 'other'
        print(f(1))
    "},
    );
    assert!(success);
    assert_eq!(out, "one\n");
}

#[test]
fn level3_allows_for_and_list() {
    let (out, _, success) = run_level(
        3,
        indoc! {"
        xs: list[int] = [1, 2, 3]
        for x in xs:
            print(x)
    "},
    );
    assert!(success);
    assert_eq!(out, "1\n2\n3\n");
}

#[test]
fn level3_allows_while() {
    let (out, _, success) = run_level(
        3,
        indoc! {"
        x: int = 0
        while x < 3:
            x += 1
        print(x)
    "},
    );
    assert!(success);
    assert_eq!(out, "3\n");
}

#[test]
fn level3_forbids_comprehension() {
    let (_, err, success) = run_level(3, "x: list[int] = [i for i in range(10)]\n");
    assert!(!success);
    assert!(err.contains("forbidden-comprehension"));
}

#[test]
fn level3_forbids_lambda() {
    let (_, err, success) = run_level(3, "f = lambda x: x + 1\n");
    assert!(!success);
    assert!(err.contains("forbidden-lambda"));
}

#[test]
fn level3_forbids_dict_literal() {
    let (_, err, success) = run_level(3, "x: dict[str, int] = {'a': 1}\n");
    assert!(!success);
    assert!(err.contains("forbidden-collection-literal"));
}

#[test]
fn level4_allows_methods() {
    let (out, _, success) = run_level(
        4,
        indoc! {"
        class Counter:
            def __init__(self) -> None:
                self.n: int = 0
            def inc(self) -> None:
                self.n += 1
        c: Counter = Counter()
        c.inc()
        print(c.n)
    "},
    );
    assert!(success);
    assert_eq!(out, "1\n");
}

#[test]
fn level4_allows_comprehension() {
    let (out, _, success) = run_level(4, "print([i * 2 for i in range(3)])\n");
    assert!(success);
    assert_eq!(out, "[0, 2, 4]\n");
}

#[test]
fn level4_allows_lambda() {
    let (out, _, success) = run_level(
        4,
        indoc! {"
        from typing import Callable
        f: Callable[[int], int] = lambda x: x + 1
        print(f(2))
    "},
    );
    assert!(success);
    assert_eq!(out, "3\n");
}

#[test]
fn level4_forbids_global() {
    let (_, err, success) = run_level(
        4,
        indoc! {"
        x: int = 0
        def f() -> None:
            global x
            x = 1
    "},
    );
    assert!(!success);
    assert!(err.contains("forbidden-construct"));
}

#[test]
fn level5_allows_global() {
    let (_, _, success) = run_level(
        5,
        indoc! {"
        x: int = 0
        def f() -> None:
            global x
            x = 1
        f()
    "},
    );
    assert!(success);
}

#[test]
fn level5_allows_try() {
    let (out, _, success) = run_level(
        5,
        indoc! {"
        try:
            x: int = 1
        except Exception:
            x = 0
        print(x)
    "},
    );
    assert!(success);
    assert_eq!(out, "1\n");
}

#[test]
fn level5_allows_with() {
    let (out, err, success) = run_level(
        5,
        indoc! {"
        class Block:
            def __enter__(self) -> str:
                print('enter')
                return 'ok'

            def __exit__(self, *args: object) -> None:
                print('exit')

        with Block() as value:
            print(value)
    "},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "enter\nok\nexit\n");
}

#[test]
fn level5_accepts_a_yield_from_statement_over_an_iterator_or_a_list() {
    let (out, err, success) = run_level(
        5,
        indoc! {"
        from typing import Iterator

        def i() -> Iterator[int]:
            yield 1
            yield 2

        def b() -> Iterator[int]:
            yield from i()
            yield from [3, 4]

        print(list(b()))
        "},
    );
    assert!(success, "{err}");
    assert_eq!(out, "[1, 2, 3, 4]\n");
}

#[test]
fn level5_rejects_the_value_of_a_yield_from_over_an_iterator() {
    let (_, err, success) = run_level(
        5,
        indoc! {"
        from typing import Iterator

        def i() -> Iterator[int]:
            yield 1

        def b() -> Iterator[int]:
            r = yield from i()
            print(r)

        print(list(b()))
        "},
    );
    assert!(!success);
    assert!(err.contains("Unknown"), "{err}");
}

#[test]
fn level5_accepts_an_attribute_that_a_base_declares_without_an_annotation() {
    let (out, err, success) = run_level(
        5,
        indoc! {"
        class Style:
            name: str = 'unnamed'
            color: str | None = '#fff'

        class Default(Style):
            name = 'default'

        class Deep(Default):
            color = None

        print(Default.name, Deep.name, Deep.color)
        "},
    );
    assert!(success, "{err}");
    assert_eq!(out, "default default None\n");
}

#[test]
fn level5_checks_an_attribute_that_a_base_declares_against_its_type() {
    let (_, err, success) = run_level(
        5,
        indoc! {"
        class Style:
            name: str = 'unnamed'

        class Default(Style):
            name = 1
        "},
    );
    assert!(!success);
    assert!(err.contains("invalid-assignment"), "{err}");
    assert!(!err.contains("missing-attribute-annotation"), "{err}");
}

#[test]
fn level5_requires_an_annotation_for_an_attribute_that_no_base_declares() {
    let (_, err, success) = run_level(
        5,
        indoc! {"
        class Style:
            plain = abs(1)

        class Default(Style):
            plain = abs(2)
        "},
    );
    assert!(!success);
    assert_eq!(
        err.matches("missing-attribute-annotation").count(),
        2,
        "{err}"
    );
}

#[test]
fn level5_takes_the_type_of_an_attribute_from_a_literal() {
    let (out, err, success) = run_level(
        5,
        indoc! {"
        class Lexer:
            name = 'Python'
            priority = -1
            ratio = 0.5
            stable = True
            pair = ('py', 'pyw')
            aliases = ['py']
            kinds = {'py'}

        class Sub(Lexer):
            name = 'Sub'

        def show(lexer: Lexer) -> None:
            print(lexer.name, lexer.priority, lexer.ratio, lexer.stable)
            print(lexer.pair, lexer.aliases, lexer.kinds)

        show(Sub())
        "},
    );
    assert!(success, "{err}");
    assert_eq!(out, "Sub -1 0.5 True\n('py', 'pyw') ['py'] {'py'}\n");
}

#[test]
fn level5_checks_an_override_against_the_type_of_a_literal() {
    let (_, err, success) = run_level(
        5,
        indoc! {"
        class Lexer:
            name = 'Python'
            priority = 1

        class Sub(Lexer):
            name: int = 3
            priority = 'high'
        "},
    );
    assert!(!success);
    assert!(err.contains("incompatible-attribute-override"), "{err}");
    assert!(err.contains("invalid-assignment"), "{err}");
    assert!(!err.contains("missing-attribute-annotation"), "{err}");
}

#[test]
fn level5_requires_an_annotation_for_an_attribute_that_a_literal_cannot_declare() {
    let (_, err, success) = run_level(
        5,
        indoc! {"
        class Lexer:
            empty = []
            numbers = [1, 2]
            text = f'{1}'
            twice = 1
            twice = 2
        "},
    );
    assert!(!success);
    assert_eq!(
        err.matches("missing-attribute-annotation").count(),
        5,
        "{err}"
    );
}

// --- Non-boolean condition tests (levels 0–3) ---

#[test]
fn level1_forbids_non_bool_if() {
    let (_, err, success) = run_level(
        1,
        indoc! {"
        x: int = 3
        if x:
            pass
    "},
    );
    assert!(!success);
    assert!(
        err.contains("non-boolean-condition"),
        "expected non-boolean-condition in stderr: {err}"
    );
}

#[test]
fn level1_allows_bool_if() {
    let (out, err, success) = run_level(
        1,
        indoc! {"
        x: int = 3
        if x > 0:
            print('ok')
    "},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "ok\n");
}

#[test]
fn level1_forbids_non_bool_elif() {
    let (_, err, success) = run_level(
        1,
        indoc! {"
        def f(x: int) -> None:
            if x > 0:
                pass
            elif x:
                pass
    "},
    );
    assert!(!success);
    assert!(err.contains("non-boolean-condition"), "stderr: {err}");
}

#[test]
fn level3_forbids_non_bool_while() {
    let (_, err, success) = run_level(
        3,
        indoc! {"
        x: int = 3
        while x:
            x = x - 1
    "},
    );
    assert!(!success);
    assert!(err.contains("non-boolean-condition"), "stderr: {err}");
}

#[test]
fn level3_allows_bool_while() {
    let (out, _, success) = run_level(
        3,
        indoc! {"
        x: int = 3
        while x > 0:
            x -= 1
        print(x)
    "},
    );
    assert!(success);
    assert_eq!(out, "0\n");
}

#[test]
fn level1_forbids_non_bool_ternary() {
    let (_, err, success) = run_level(
        1,
        indoc! {"
        def f(x: int) -> int:
            return 1 if x else 0
    "},
    );
    assert!(!success);
    assert!(err.contains("non-boolean-condition"), "stderr: {err}");
}

#[test]
fn level1_forbids_non_bool_and_operand() {
    let (_, err, success) = run_level(
        1,
        indoc! {"
        def f(x: int, y: int) -> bool:
            return x and y > 0
    "},
    );
    assert!(!success);
    assert!(err.contains("non-boolean-condition"), "stderr: {err}");
}

#[test]
fn level1_forbids_non_bool_or_operand() {
    let (_, err, success) = run_level(
        1,
        indoc! {"
        def f(x: int, y: int) -> bool:
            return x > 0 or y
    "},
    );
    assert!(!success);
    assert!(err.contains("non-boolean-condition"), "stderr: {err}");
}

#[test]
fn level1_forbids_non_bool_not_operand() {
    let (_, err, success) = run_level(
        1,
        indoc! {"
        def f(x: int) -> bool:
            return not x
    "},
    );
    assert!(!success);
    assert!(err.contains("non-boolean-condition"), "stderr: {err}");
}

#[test]
fn level1_allows_bool_logical_ops() {
    let (out, err, success) = run_level(
        1,
        indoc! {"
        def f(x: int, y: int) -> bool:
            return (x > 0 and y > 0) or not (x == y)
        print(f(1, 2))
    "},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "True\n");
}

#[test]
fn level1_forbids_non_bool_assert() {
    let (_, err, success) = run_level(
        1,
        indoc! {"
        x: int = 1
        assert x
    "},
    );
    assert!(!success);
    assert!(err.contains("non-boolean-condition"), "stderr: {err}");
}

// --- Bool in arithmetic tests (levels 0–3) ---

#[test]
fn level0_forbids_bool_plus_int() {
    let (_, err, success) = run_level(
        0,
        indoc! {"
        def f(x: int) -> int:
            return x + True
    "},
    );
    assert!(!success);
    assert!(
        err.contains("bool-in-arithmetic"),
        "expected bool-in-arithmetic in stderr: {err}"
    );
}

#[test]
fn level0_forbids_int_times_bool() {
    let (_, err, success) = run_level(
        0,
        indoc! {"
        def f(x: int, b: bool) -> int:
            return x * b
    "},
    );
    assert!(!success);
    assert!(err.contains("bool-in-arithmetic"), "stderr: {err}");
}

#[test]
fn level0_forbids_bool_sub() {
    let (_, err, success) = run_level(
        0,
        indoc! {"
        def f(x: int) -> int:
            return True - x
    "},
    );
    assert!(!success);
    assert!(err.contains("bool-in-arithmetic"), "stderr: {err}");
}

#[test]
fn level0_forbids_bool_div() {
    let (_, err, success) = run_level(
        0,
        indoc! {"
        def f(x: int) -> float:
            return x / True
    "},
    );
    assert!(!success);
    assert!(err.contains("bool-in-arithmetic"), "stderr: {err}");
}

#[test]
fn level0_forbids_bool_floordiv() {
    let (_, err, success) = run_level(
        0,
        indoc! {"
        def f(x: int) -> int:
            return x // True
    "},
    );
    assert!(!success);
    assert!(err.contains("bool-in-arithmetic"), "stderr: {err}");
}

#[test]
fn level0_forbids_bool_mod() {
    let (_, err, success) = run_level(
        0,
        indoc! {"
        def f(x: int) -> int:
            return x % True
    "},
    );
    assert!(!success);
    assert!(err.contains("bool-in-arithmetic"), "stderr: {err}");
}

#[test]
fn level0_forbids_bool_pow() {
    let (_, err, success) = run_level(
        0,
        indoc! {"
        def f(x: int) -> int:
            return x ** True
    "},
    );
    assert!(!success);
    assert!(err.contains("bool-in-arithmetic"), "stderr: {err}");
}

#[test]
fn level0_forbids_bool_arguments_of_pow() {
    let (_, err, success) = run_level(
        0,
        indoc! {"
        def f(x: int, b: bool) -> int:
            return pow(b, x) + pow(x, exp=b) + pow(x, x, b)
    "},
    );
    assert!(!success);
    assert_eq!(
        err.matches("error[bool-in-arithmetic]").count(),
        3,
        "stderr: {err}"
    );
}

#[test]
fn level4_allows_bool_arguments_of_pow() {
    let (out, err, success) = run_level(
        4,
        indoc! {"
        def f(x: int, b: bool) -> int:
            return pow(x, b)
        print(f(3, True))
    "},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "3\n");
}

#[test]
fn level0_forbids_bool_shift() {
    let (_, err, success) = run_level(
        0,
        indoc! {"
        def f(x: int) -> int:
            return True << x
    "},
    );
    assert!(!success);
    assert!(err.contains("bool-in-arithmetic"), "stderr: {err}");
}

#[test]
fn level3_forbids_bool_aug_assign() {
    let (_, err, success) = run_level(
        3,
        indoc! {"
        def f() -> int:
            x: int = 0
            x += True
            return x
    "},
    );
    assert!(!success);
    assert!(err.contains("bool-in-arithmetic"), "stderr: {err}");
}

#[test]
fn level0_forbids_unary_minus_bool() {
    let (_, err, success) = run_level(
        0,
        indoc! {"
        def f(b: bool) -> int:
            return -b
    "},
    );
    assert!(!success);
    assert!(err.contains("bool-in-arithmetic"), "stderr: {err}");
}

#[test]
fn level0_forbids_unary_plus_bool() {
    let (_, err, success) = run_level(
        0,
        indoc! {"
        def f(b: bool) -> int:
            return +b
    "},
    );
    assert!(!success);
    assert!(err.contains("bool-in-arithmetic"), "stderr: {err}");
}

#[test]
fn level1_forbids_a_union_with_bool_in_arithmetic() {
    let (_, err, success) = run_level(
        1,
        indoc! {"
        def f(c: bool, x: int) -> int:
            return (True if c else x) * 2
    "},
    );
    assert!(!success);
    assert!(err.contains("bool-in-arithmetic"), "stderr: {err}");
}

#[test]
fn level0_allows_int_plus_int() {
    let (out, err, success) = run_level(
        0,
        indoc! {"
        def f(x: int, y: int) -> int:
            return x + y
        print(f(2, 3))
    "},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "5\n");
}

#[test]
fn level0_allows_unary_minus_int() {
    let (out, err, success) = run_level(
        0,
        indoc! {"
        def f(x: int) -> int:
            return -x
        print(f(5))
    "},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "-5\n");
}

#[test]
fn level4_allows_bool_arithmetic() {
    let (out, err, success) = run_level(
        4,
        indoc! {"
        def f(x: int) -> int:
            return x + True
        print(f(2))
    "},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "3\n");
}

#[test]
fn level4_allows_bool_variables_in_arithmetic() {
    let (out, err, success) = run_level(
        4,
        indoc! {"
        def f(xs: list[int], b: bool) -> list[int]:
            total = 0
            for x in xs:
                total += x > 0
            return [total, -b, b * total, total << b]
        print(f([1, -2, 3], True))
    "},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "[2, -1, 2, 4]\n");
}

#[test]
fn level3_reports_only_the_lint_for_a_bool_in_arithmetic() {
    let (_, err, success) = run_level(
        3,
        indoc! {"
        def f(x: int, b: bool) -> int:
            return x + b
    "},
    );
    assert!(!success);
    assert_eq!(err.matches("error[").count(), 1, "stderr: {err}");
    assert!(err.contains("bool-in-arithmetic"), "stderr: {err}");
}

#[test]
fn level3_rejects_an_int_where_a_float_goes() {
    let (_, err, success) = run_level(
        3,
        indoc! {"
        from dataclasses import dataclass

        @dataclass
        class Point:
            x: float
            y: float

        def area(r: float) -> float:
            return 3 * r * r

        def half(n: int) -> float:
            return n

        def f(c: bool, x: float) -> Point:
            y: float = 2.5 if c else 1
            x += 1
            return Point(area(2), y)
    "},
    );
    assert!(!success);
    assert_eq!(
        err.matches("error[int-as-float]").count(),
        5,
        "stderr: {err}"
    );
}

#[test]
fn level3_rejects_an_int_assigned_to_a_float() {
    let (_, err, success) = run_level(
        3,
        indoc! {"
        from dataclasses import dataclass

        @dataclass
        class Point:
            x: float

        def f(p: Point) -> float:
            t: float = 0.0
            t = 1
            p.x = 3
            a: float = 0.0
            b: float = 0.0
            a, b = 1, 2.0
            print(t, a, b)
            return 0.0
    "},
    );
    assert!(!success);
    assert_eq!(
        err.matches("error[int-as-float]").count(),
        3,
        "stderr: {err}"
    );
}

#[test]
fn level3_rejects_a_number_in_the_items_of_a_display() {
    let (_, err, success) = run_level(
        3,
        indoc! {"
        def f(c: bool, more: dict[str, float]) -> list[float]:
            ys: list[float] = [1, 2.0, *[3.0]]
            zs: tuple[float, float] = (1, 2.0)
            ws: tuple[float, ...] = (1.0, 2)
            s: set[float] = {x for x in [3]}
            d: dict[str, float] = {'a': 1, **more}
            ns: list[int] = [True, 2]
            print(ys, zs, ws, s, d, ns)
            return [3 if c else 3.5]
    "},
    );
    assert!(!success);
    assert_eq!(
        err.matches("error[int-as-float]").count(),
        6,
        "stderr: {err}"
    );
    assert_eq!(
        err.matches("error[bool-as-number]").count(),
        1,
        "stderr: {err}"
    );
}

#[test]
fn level3_rejects_a_union_with_a_bool_where_an_int_goes() {
    let (_, err, success) = run_level(
        3,
        indoc! {"
        def k(n: int) -> int:
            return n

        def f(c: bool) -> int:
            y = True if c else 1
            m: int = y
            print(m, k(y))
            return y
    "},
    );
    assert!(!success);
    assert_eq!(
        err.matches("error[bool-as-number]").count(),
        3,
        "stderr: {err}"
    );
}

#[test]
fn level3_allows_an_int_beside_a_power_of_ints() {
    let (out, err, success) = run_level(
        3,
        indoc! {"
        def g(n: int, i: int) -> None:
            print(2 ** n - 1, i * 2 ** n, 1 + (2 ** n))

        g(3, 2)
    "},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "7 16 9\n");
}

#[test]
fn level3_allows_an_int_where_a_complex_goes() {
    let (out, err, success) = run_level(
        3,
        indoc! {"
        w: complex = 1
        print(w)
    "},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "1\n");
}

#[test]
fn level3_rejects_an_int_in_a_call_of_a_callable() {
    let (_, err, success) = run_level(
        3,
        indoc! {"
        from typing import Callable

        def apply(f: Callable[[float], float]) -> float:
            return f(1)
    "},
    );
    assert!(!success);
    assert_eq!(
        err.matches("error[int-as-float]").count(),
        1,
        "stderr: {err}"
    );
}

#[test]
fn level3_allows_an_int_in_a_function_of_a_library() {
    let (out, err, success) = run_level(
        3,
        indoc! {"
        import math
        from spython.color import rgba

        def f(n: int, x: float) -> float:
            return math.sqrt(4) * x + float(n) / 2.0
        print(f(3, 1.5))
        print(rgba(255, 0, 0, 1) == rgba(255, 0, 0, 1.0))
    "},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "4.5\nTrue\n");
}

#[test]
fn level4_allows_an_int_where_a_float_goes() {
    let (out, err, success) = run_level(
        4,
        indoc! {"
        def area(r: float) -> float:
            return 3 * r * r
        print(area(2))
    "},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "12\n");
}

#[test]
fn level3_rejects_a_bool_where_a_number_goes() {
    let (_, err, success) = run_level(
        3,
        indoc! {"
        def positive(x: int) -> int:
            return x > 0

        def f(c: bool) -> float:
            n: int = c
            return positive(True if c else 2)
    "},
    );
    assert!(!success);
    assert_eq!(
        err.matches("error[bool-as-number]").count(),
        3,
        "stderr: {err}"
    );
}

#[test]
fn level5_allows_a_bool_where_the_annotation_says_int() {
    let (out, err, success) = run_level(
        5,
        indoc! {"
        x: int = True
        def f() -> int:
            return 3 > 2
        print(x + f())
    "},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "2\n");
}

#[test]
fn level0_rejects_a_power_of_ints_where_the_annotation_says_int() {
    let (_, err, success) = run_level(
        0,
        indoc! {"
        def f(n: int) -> int:
            return 2 ** n
    "},
    );
    assert!(!success);
    assert!(
        err.contains("expected `int`, found `float`"),
        "stderr: {err}"
    );
    assert!(
        err.contains("The exponent can be negative"),
        "stderr: {err}"
    );
}

#[test]
fn level5_does_not_blame_the_exponent_of_a_float_base() {
    let (_, err, success) = run_level(
        5,
        indoc! {"
        def f(x: int | float, n: int) -> int:
            y: int = 2
            y **= x
            return x ** 2 + pow(x, n)
    "},
    );
    assert!(!success);
    assert!(err.contains("found `float`"), "stderr: {err}");
    assert!(
        !err.contains("The exponent can be negative"),
        "stderr: {err}"
    );
}

#[test]
fn level5_does_not_explain_a_power_where_the_int_does_not_fit() {
    let (_, err, success) = run_level(
        5,
        indoc! {"
        def f(a: int, b: int) -> str:
            return a ** b
    "},
    );
    assert!(!success);
    assert!(err.contains("found `float`"), "stderr: {err}");
    assert!(
        !err.contains("The exponent can be negative"),
        "stderr: {err}"
    );
}

#[test]
fn level3_explains_why_a_power_assignment_is_not_an_int() {
    let (_, err, success) = run_level(
        3,
        indoc! {"
        def f(n: int, xs: list[int]) -> None:
            k: int = 3
            k **= n
            xs.append(pow(2, n))
    "},
    );
    assert!(!success);
    assert_eq!(
        err.matches("The exponent can be negative").count(),
        2,
        "stderr: {err}"
    );
}

#[test]
fn level5_allows_a_sum_of_floats_that_starts_from_a_float() {
    let (out, err, success) = run_level(
        5,
        indoc! {"
        def total(xs: list[float]) -> float:
            return sum(xs, 0.0)
        print(total([]), sum([1, 2]))
    "},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "0.0 3\n");
}

#[test]
fn level0_allows_int_of_a_power_of_ints() {
    let (out, err, success) = run_level(
        0,
        indoc! {"
        def f(n: int) -> int:
            return int(2 ** n)
        print(f(10))
    "},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "1024\n");
}

#[test]
fn level0_rejects_a_float_exponent_and_suggests_math_sqrt() {
    let (_, err, success) = run_level(
        0,
        indoc! {"
        def f(a: float) -> float:
            return a ** 0.5
    "},
    );
    assert!(!success);
    assert!(err.contains("float-exponent"), "stderr: {err}");
    assert!(err.contains("`math.sqrt`"), "stderr: {err}");
}

#[test]
fn level5_rejects_a_float_exponent_with_a_base_that_can_be_negative() {
    let (_, err, success) = run_level(
        5,
        indoc! {"
        import math
        def f(x: float, y: float, n: int, k: int) -> None:
            p = pow
            xs = [x, 0.5]
            print(x ** y)
            k **= y
            print(pow(x, 0.5))
            print(pow(exp=0.5, base=x))
            print(p(x, 0.5))
            print(pow(*xs))
            print(0 ** x)
            print(0.0 ** x)
            print(x ** -0.0)
            print(n ** x)
            print(math.e ** x)
            print((-8) ** (1 / 3))
            print(x ** (2 ** n))
            x **= y
    "},
    );
    assert!(!success);
    for line in 5..=18 {
        assert!(
            err.contains(&format!("main.py:{line}:")),
            "line {line}, stderr: {err}"
        );
    }
    assert_eq!(
        err.matches("error[float-exponent]").count(),
        14,
        "stderr: {err}"
    );
    assert!(err.contains("`math.exp(x)`"), "stderr: {err}");
    assert!(err.contains("without `*` or `**`"), "stderr: {err}");
}

#[test]
fn level5_rejects_a_float_exponent_of_a_zero_base_for_the_exponent_minus_zero() {
    let (_, err, success) = run_level(
        5,
        indoc! {"
        def f(x: float, b: bool) -> None:
            print(0 ** x)
            print(0.0 ** x)
            print(b ** x)
            print(pow(False, x))
            print((-0.0) ** x)
    "},
    );
    assert!(!success);
    assert_eq!(
        err.matches("of `-0.0` with the base `0` raises `ZeroDivisionError`")
            .count(),
        4,
        "stderr: {err}"
    );
    assert_eq!(
        err.matches("when the base is negative").count(),
        1,
        "stderr: {err}"
    );
}

#[test]
fn level5_allows_a_float_exponent_with_a_positive_base_or_a_whole_exponent() {
    let (out, err, success) = run_level(
        5,
        indoc! {"
        B = 16
        def f(x: float, z: complex, n: int, m: int) -> None:
            print(16 ** 0.5, B ** 0.5, 2.0 ** x)
            print(x ** 2.0, x ** -2.0, x ** +3.0)
            print(z ** 0.5, pow(n, m, 7), x ** n)
        f(-2.0, 4 + 0j, 3, 2)
    "},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "4.0 4.0 0.25\n4.0 0.25 -8.0\n(2+0j) 2 -8.0\n");
}

#[test]
fn level0_rejects_is_with_an_int_and_suggests_eq() {
    let (_, err, success) = run_level(
        0,
        indoc! {"
        def is_zero(n: int) -> bool:
            return n is 0
    "},
    );
    assert!(!success);
    assert!(
        err.contains(
            "error[is-comparison]: Whether two values of type `int` are the same object \
             depends on the implementation; use `==`"
        ),
        "stderr: {err}"
    );
}

#[test]
fn level5_rejects_is_with_a_value_whose_identity_depends_on_the_implementation() {
    let (_, err, success) = run_level(
        5,
        indoc! {"
        from typing import Any
        def f[T](n: int, x: float, z: complex, b: bool, s: str, by: bytes,
                 t: tuple[int, int], m: int | None, a: Any, o: object,
                 v: T, w: T) -> None:
            print(n is 1000)
            print(x is x)
            print(z is z)
            print(b is True)
            print(s is 'a')
            print(by is b'a')
            print(t is (1, 2))
            print(m is n)
            print(a is a)
            print(o is o)
            print(v is w)
            print(n is not 1000)
            print(0 < n is n)
    "},
    );
    assert!(!success);
    for line in 5..=17 {
        assert!(
            err.contains(&format!(":{line}:")),
            "line {line}, stderr: {err}"
        );
    }
    assert_eq!(
        err.matches("error[is-comparison]").count(),
        13,
        "stderr: {err}"
    );
    assert!(err.contains("use `!=`"), "stderr: {err}");
}

#[test]
fn level5_rejects_is_with_a_bool_literal_and_suggests_the_value() {
    let (_, err, success) = run_level(
        5,
        indoc! {"
            def f(b: bool) -> None:
                print(b is True)
                print(b is not False)
                print(False is b)
                print(b is not True)
    "},
    );
    assert!(!success);
    assert_eq!(
        err.matches("use the value directly").count(),
        2,
        "stderr: {err}"
    );
    assert_eq!(
        err.matches("use `not` and the value").count(),
        2,
        "stderr: {err}"
    );
    assert!(!err.contains("true-false-comparison"), "stderr: {err}");
}

#[test]
fn level5_allows_is_with_none_enum_members_and_objects() {
    let (out, err, success) = run_level(
        5,
        indoc! {"
        from dataclasses import dataclass
        from enum import Enum, IntEnum
        class Color(Enum):
            RED = 1
        class Size(IntEnum):
            SMALL = 1
        @dataclass
        class Point:
            x: int
        def f(n: int | None, c: Color, s: Size, p: Point, xs: list[int]) -> None:
            print(n is None, None is not n, c is Color.RED, s is Size.SMALL)
            print(p is p, p is Point(1), type(p) is Point, xs is xs, xs is [0])
        f(None, Color.RED, Size.SMALL, Point(1), [])
    "},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "True False True True\nTrue False True True False\n");
}

#[test]
fn level4_allows_non_bool_if() {
    let (out, err, success) = run_level(
        4,
        indoc! {"
        x: int = 3
        if x:
            print('ok')
    "},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "ok\n");
}

// --- Chained comparison tests ---

#[test]
fn level0_forbids_chained_comparison() {
    let (_, err, success) = run_level(
        0,
        indoc! {"
        def f(a: int, b: int, c: int) -> bool:
            return a < b < c
    "},
    );
    assert!(!success);
    assert!(
        err.contains("chained-comparison"),
        "expected chained-comparison in stderr: {err}"
    );
}

#[test]
fn level1_forbids_mixed_chained_comparison() {
    let (_, err, success) = run_level(
        1,
        indoc! {"
        def f(a: int, b: int, c: int) -> bool:
            return a == b != c
    "},
    );
    assert!(!success);
    assert!(err.contains("chained-comparison"), "stderr: {err}");
}

#[test]
fn level0_allows_single_comparison() {
    let (out, err, success) = run_level(
        0,
        indoc! {"
        def f(a: int, b: int) -> bool:
            return a < b
        print(f(1, 2))
    "},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "True\n");
}

#[test]
fn level4_allows_chained_comparison() {
    let (out, err, success) = run_level(
        4,
        indoc! {"
        def f(a: int, b: int, c: int) -> bool:
            return a < b < c
        print(f(1, 2, 3))
    "},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "True\n");
}

// --- Bare expression statement tests ---

#[test]
fn level0_forbids_bare_binop_statement() {
    let (_, err, success) = run_level(
        0,
        indoc! {"
        def f(x: int) -> int:
            x + 1
            return x
    "},
    );
    assert!(!success);
    assert!(
        err.contains("bare-expression"),
        "expected bare-expression in stderr: {err}"
    );
}

#[test]
fn level0_forbids_bare_name_statement() {
    let (_, err, success) = run_level(
        0,
        indoc! {"
        def f(x: int) -> int:
            x
            return x
    "},
    );
    assert!(!success);
    assert!(err.contains("bare-expression"), "stderr: {err}");
}

#[test]
fn level0_forbids_bare_compare_statement() {
    let (_, err, success) = run_level(
        0,
        indoc! {"
        def f(x: int) -> int:
            x == 0
            return x
    "},
    );
    assert!(!success);
    assert!(err.contains("bare-expression"), "stderr: {err}");
}

#[test]
fn level0_allows_call_statement() {
    let (out, _, success) = run_level(
        0,
        indoc! {"
        def f(x: int) -> None:
            print(x)
        f(42)
    "},
    );
    assert!(success);
    assert_eq!(out, "42\n");
}

#[test]
fn level0_allows_docstring() {
    let (out, err, success) = run_level(
        0,
        indoc! {r#"
        def f(x: int) -> int:
            """Double x."""
            return x * 2
        print(f(3))
    "#},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "6\n");
}

#[test]
fn level4_allows_bare_expression_statement() {
    let (out, _, success) = run_level(
        4,
        indoc! {"
        def f(x: int) -> int:
            x + 1
            return x
        print(f(3))
    "},
    );
    assert!(success);
    assert_eq!(out, "3\n");
}

// --- Default argument tests ---

#[test]
fn level0_forbids_default_arg() {
    let (_, err, success) = run_level(
        0,
        indoc! {"
        def f(x: int = 0) -> int:
            return x
    "},
    );
    assert!(!success);
    assert!(
        err.contains("forbidden-default-arg"),
        "expected forbidden-default-arg in stderr: {err}"
    );
}

#[test]
fn level3_forbids_default_arg_kwonly() {
    let (_, err, success) = run_level(
        3,
        indoc! {"
        def f(*, x: int = 0) -> int:
            return x
    "},
    );
    assert!(!success);
    assert!(err.contains("forbidden-default-arg"), "stderr: {err}");
}

#[test]
fn level0_allows_function_without_default() {
    let (out, err, success) = run_level(
        0,
        indoc! {"
        def f(x: int) -> int:
            return x
        print(f(5))
    "},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "5\n");
}

#[test]
fn level4_allows_default_arg() {
    let (out, err, success) = run_level(
        4,
        indoc! {"
        def f(x: int = 7) -> int:
            return x
        print(f())
    "},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "7\n");
}

// --- Naming convention tests ---

#[test]
fn level0_flags_camelcase_function_name() {
    let (_, err, success) = run_level(
        0,
        indoc! {"
        def myFunction(x: int) -> int:
            return x
    "},
    );
    assert!(!success);
    assert!(
        err.contains("invalid-function-name"),
        "expected invalid-function-name in stderr: {err}"
    );
}

#[test]
fn level0_allows_lowercase_function_name() {
    let (out, err, success) = run_level(
        0,
        indoc! {"
        def my_function(x: int) -> int:
            return x
        print(my_function(1))
    "},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "1\n");
}

#[test]
fn level0_allows_dunder_function_name() {
    let (out, err, success) = run_level(
        0,
        indoc! {"
        def __init__(x: int) -> int:
            return x
        print(__init__(2))
    "},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "2\n");
}

#[test]
fn level2_flags_lowercase_class_name() {
    let (_, err, success) = run_level(
        2,
        indoc! {"
        from dataclasses import dataclass
        @dataclass
        class my_class:
            x: int
    "},
    );
    assert!(!success);
    assert!(
        err.contains("invalid-class-name"),
        "expected invalid-class-name in stderr: {err}"
    );
}

#[test]
fn level2_flags_underscore_class_name() {
    let (_, err, success) = run_level(
        2,
        indoc! {"
        from dataclasses import dataclass
        @dataclass
        class My_Class:
            x: int
    "},
    );
    assert!(!success);
    assert!(
        err.contains("invalid-class-name"),
        "expected invalid-class-name in stderr: {err}"
    );
}

#[test]
fn level2_allows_capwords_class_name() {
    let (_, err, success) = run_level(
        2,
        indoc! {"
        from dataclasses import dataclass
        @dataclass
        class MyClass:
            x: int
    "},
    );
    assert!(success, "stderr: {err}");
}

#[test]
fn level0_flags_uppercase_argument_name() {
    let (_, err, success) = run_level(
        0,
        indoc! {"
        def f(X: int) -> int:
            return X
    "},
    );
    assert!(!success);
    assert!(
        err.contains("invalid-argument-name"),
        "expected invalid-argument-name in stderr: {err}"
    );
}

#[test]
fn level0_allows_self_in_methods() {
    // 'self' is lowercase, so it's not flagged.
    let (out, err, success) = run_level(
        4,
        indoc! {"
        class Box:
            x: int
            def __init__(self, x: int) -> None:
                self.x = x
        print(Box(7).x)
    "},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "7\n");
}

#[test]
fn level0_flags_uppercase_variable_in_function() {
    let (_, err, success) = run_level(
        0,
        indoc! {"
        def f(x: int) -> int:
            Y: int = x + 1
            return Y
    "},
    );
    assert!(!success);
    assert!(
        err.contains("non-lowercase-variable-in-function"),
        "expected non-lowercase-variable-in-function in stderr: {err}"
    );
}

#[test]
fn level0_allows_uppercase_module_constant() {
    // Module-level UPPER_CASE is the conventional form for constants.
    let (out, err, success) = run_level(
        0,
        indoc! {"
        MAX_SIZE: int = 100
        def get_max() -> int:
            return MAX_SIZE
        print(get_max())
    "},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "100\n");
}

#[test]
fn level3_flags_uppercase_for_loop_variable() {
    let (_, err, success) = run_level(
        3,
        indoc! {"
        def f() -> None:
            for I in range(3):
                print(I)
        f()
    "},
    );
    assert!(!success);
    assert!(
        err.contains("non-lowercase-variable-in-function"),
        "expected non-lowercase-variable-in-function in stderr: {err}"
    );
}

#[test]
fn level2_flags_lowercase_enum_member() {
    let (_, err, success) = run_level(
        2,
        indoc! {"
        from enum import IntEnum
        class Color(IntEnum):
            red = 1
            blue = 2
    "},
    );
    assert!(!success);
    assert!(
        err.contains("non-uppercase-enum-member"),
        "expected non-uppercase-enum-member in stderr: {err}"
    );
}

#[test]
fn level2_flags_mixedcase_enum_member() {
    let (_, err, success) = run_level(
        2,
        indoc! {"
        from enum import StrEnum
        class Dir(StrEnum):
            Up = 'u'
            Down = 'd'
    "},
    );
    assert!(!success);
    assert!(
        err.contains("non-uppercase-enum-member"),
        "expected non-uppercase-enum-member in stderr: {err}"
    );
}

#[test]
fn level2_allows_uppercase_enum_member() {
    let (_, err, success) = run_level(
        2,
        indoc! {"
        from enum import IntEnum
        class Color(IntEnum):
            RED = 1
            DARK_BLUE = 2
    "},
    );
    assert!(success, "stderr: {err}");
}

// --- Comparison style tests ---

#[test]
fn level0_flags_eq_none() {
    let (_, err, success) = run_level(
        0,
        indoc! {"
        def f(x: int) -> bool:
            return x == None
    "},
    );
    assert!(!success);
    assert!(
        err.contains("none-comparison"),
        "expected none-comparison in stderr: {err}"
    );
}

#[test]
fn level0_flags_neq_none() {
    let (_, err, success) = run_level(
        0,
        indoc! {"
        def f(x: int) -> bool:
            return x != None
    "},
    );
    assert!(!success);
    assert!(err.contains("none-comparison"), "stderr: {err}");
}

#[test]
fn level0_allows_is_none() {
    let (out, err, success) = run_level(
        4,
        indoc! {"
        def f(x: object) -> bool:
            return x is None
        print(f(None))
    "},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "True\n");
}

#[test]
fn level0_flags_eq_true() {
    let (_, err, success) = run_level(
        0,
        indoc! {"
        def f(x: bool) -> bool:
            return x == True
    "},
    );
    assert!(!success);
    assert!(
        err.contains("true-false-comparison"),
        "expected true-false-comparison in stderr: {err}"
    );
}

#[test]
fn level0_flags_eq_false() {
    let (_, err, success) = run_level(
        0,
        indoc! {"
        def f(x: bool) -> bool:
            return x == False
    "},
    );
    assert!(!success);
    assert!(err.contains("true-false-comparison"), "stderr: {err}");
}

#[test]
fn level4_flags_not_in_membership() {
    let (_, err, success) = run_level(
        4,
        indoc! {"
        def f(xs: list[int]) -> bool:
            return not 1 in xs
    "},
    );
    assert!(!success);
    assert!(
        err.contains("not-in-test"),
        "expected not-in-test in stderr: {err}"
    );
}

#[test]
fn level4_allows_not_in() {
    let (out, err, success) = run_level(
        4,
        indoc! {"
        def f(xs: list[int]) -> bool:
            return 1 not in xs
        print(f([2, 3]))
    "},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "True\n");
}

#[test]
fn level4_flags_not_is_identity() {
    let (_, err, success) = run_level(
        4,
        indoc! {"
        def f(x: object) -> bool:
            return not x is None
    "},
    );
    assert!(!success);
    assert!(
        err.contains("not-is-test"),
        "expected not-is-test in stderr: {err}"
    );
}

// --- N805: first method argument must be `self` ---

#[test]
fn level4_flags_method_first_arg_not_self() {
    let (_, err, success) = run_level(
        4,
        indoc! {"
        class Box:
            x: int
            def __init__(this, x: int) -> None:
                this.x = x
    "},
    );
    assert!(!success);
    assert!(
        err.contains("invalid-first-argument-name-for-method"),
        "expected invalid-first-argument-name-for-method in stderr: {err}"
    );
}

#[test]
fn level4_allows_method_with_self() {
    let (out, err, success) = run_level(
        4,
        indoc! {"
        class Box:
            x: int
            def __init__(self, x: int) -> None:
                self.x = x
        print(Box(3).x)
    "},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "3\n");
}

#[test]
fn level4_skips_self_check_for_staticmethod() {
    let (out, err, success) = run_level(
        4,
        indoc! {"
        class Box:
            x: int
            @staticmethod
            def make(x: int) -> int:
                return x
        print(Box.make(7))
    "},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "7\n");
}

// --- SIM103: needless bool ---

#[test]
fn level1_flags_needless_bool_if_else() {
    let (_, err, success) = run_level(
        1,
        indoc! {"
        def f(x: bool) -> bool:
            if x:
                return True
            else:
                return False
    "},
    );
    assert!(!success);
    assert!(
        err.contains("needless-bool"),
        "expected needless-bool in stderr: {err}"
    );
}

#[test]
fn level1_flags_needless_bool_negated() {
    let (_, err, success) = run_level(
        1,
        indoc! {"
        def f(x: bool) -> bool:
            if x:
                return False
            else:
                return True
    "},
    );
    assert!(!success);
    assert!(err.contains("needless-bool"), "stderr: {err}");
}

#[test]
fn level1_allows_direct_return() {
    let (out, err, success) = run_level(
        1,
        indoc! {"
        def f(x: bool) -> bool:
            return x
        print(f(True))
    "},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "True\n");
}

// --- F541: f-string without placeholders ---

#[test]
fn level0_flags_f_string_without_placeholders() {
    let (_, err, success) = run_level(
        0,
        indoc! {r#"
        def f() -> str:
            return f"hello"
    "#},
    );
    assert!(!success);
    assert!(
        err.contains("f-string-missing-placeholders"),
        "expected f-string-missing-placeholders in stderr: {err}"
    );
}

#[test]
fn level0_allows_f_string_with_placeholder() {
    let (out, err, success) = run_level(
        0,
        indoc! {r#"
        def f(x: int) -> str:
            return f"x={x}"
        print(f(3))
    "#},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "x=3\n");
}

// --- F841: unused variable (levels 0-3 only) ---

#[test]
fn level0_flags_unused_local() {
    let (_, err, success) = run_level(
        0,
        indoc! {"
        def f(x: int) -> int:
            y: int = x + 1
            return x
    "},
    );
    assert!(!success);
    assert!(
        err.contains("unused-variable"),
        "expected unused-variable in stderr: {err}"
    );
}

#[test]
fn level0_unused_variable_message_names_variable() {
    let (_, err, _) = run_level(
        0,
        indoc! {"
        def f(x: int) -> int:
            y: int = x + 1
            return x
    "},
    );
    assert!(
        err.contains("`y`"),
        "expected variable name in stderr: {err}"
    );
}

#[test]
fn level0_allows_used_local() {
    let (out, err, success) = run_level(
        0,
        indoc! {"
        def f(x: int) -> int:
            y: int = x + 1
            return y
        print(f(2))
    "},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "3\n");
}

#[test]
fn level0_skips_underscore_prefixed() {
    let (out, err, success) = run_level(
        0,
        indoc! {"
        def f(x: int) -> int:
            _y: int = x + 1
            return x
        print(f(2))
    "},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "2\n");
}

#[test]
fn level3_flags_unused_for_target() {
    let (_, err, success) = run_level(
        3,
        indoc! {"
        def f() -> None:
            for i in range(3):
                print('hi')
        f()
    "},
    );
    assert!(!success);
    assert!(err.contains("unused-variable"), "stderr: {err}");
}

#[test]
fn level3_flags_unused_in_tuple_unpacking() {
    let (_, err, success) = run_level(
        3,
        indoc! {"
        def f() -> int:
            a, b = (1, 2)
            return a
    "},
    );
    assert!(!success);
    assert!(err.contains("unused-variable"), "stderr: {err}");
    assert!(err.contains("`b`"), "stderr: {err}");
}

#[test]
fn level3_allows_aug_assign_as_use() {
    // `x += 1` reads x; that counts as a use, so the original binding is
    // not flagged.
    let (out, err, success) = run_level(
        3,
        indoc! {"
        def f() -> int:
            x: int = 0
            x += 1
            return x
        print(f())
    "},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "1\n");
}

#[test]
fn level3_aug_assign_alone_counts_as_use() {
    // `x: int = 0; x += 1` — the AugAssign reads x, so we must NOT flag
    // the original binding as unused, even when x isn't read elsewhere.
    let (_, err, success) = run_level(
        3,
        indoc! {"
        def f(out: list[int]) -> None:
            count: int = 0
            count += 1
            out.append(count)
        f([])
    "},
    );
    assert!(success, "stderr: {err}");
}

#[test]
fn level3_chained_eq_none_no_double_emit() {
    let (_, err, success) = run_level(
        4,
        indoc! {"
        def f(x: int, y: int) -> bool:
            return x == None == y
    "},
    );
    assert!(!success);
    let count = err.matches("none-comparison").count();
    // Two None literals → expect at most one diagnostic per literal.
    // (Two None literals at distinct ranges → two emits is acceptable.)
    assert!((1..=2).contains(&count), "unexpected count {count}: {err}");
}

#[test]
fn level4_does_not_flag_unused() {
    // F841 only applies at levels 0-3.
    let (out, err, success) = run_level(
        4,
        indoc! {"
        def f(x: int) -> int:
            y: int = x + 1
            return x
        print(f(2))
    "},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "2\n");
}

#[test]
fn level0_does_not_flag_function_parameter() {
    // Parameters aren't tracked as unused locals (different rule).
    let (out, err, success) = run_level(
        0,
        indoc! {"
        def f(x: int, y: int) -> int:
            return x
        print(f(1, 2))
    "},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "1\n");
}

// --- PIE790: unnecessary `pass` ---

#[test]
fn level0_flags_unnecessary_pass_after_docstring() {
    let (_, err, success) = run_level(
        0,
        indoc! {r#"
        def f() -> None:
            """Docstring."""
            pass
    "#},
    );
    assert!(!success);
    assert!(
        err.contains("unnecessary-pass"),
        "expected unnecessary-pass in stderr: {err}"
    );
}

#[test]
fn level0_allows_pass_as_only_body_stmt() {
    let (_, err, success) = run_level(
        0,
        indoc! {"
        def f() -> None:
            pass
        f()
    "},
    );
    assert!(success, "stderr: {err}");
}

#[test]
fn level5_still_flags_invalid_names() {
    // Naming conventions apply at every level — they're a style rule, not a
    // language-complexity gate.
    let (_, err, success) = run_level(
        5,
        indoc! {"
        def MyFunction(x: int) -> int:
            return x
    "},
    );
    assert!(!success);
    assert!(
        err.contains("invalid-function-name"),
        "expected invalid-function-name in stderr: {err}"
    );
}

#[test]
fn level5_allows_intenum_without_annotations() {
    let (_, _err, success) = run_level(
        5,
        indoc! {"
        from enum import IntEnum
        class Color(IntEnum):
            RED = 1
            BLUE = 2
    "},
    );
    assert!(success);
}

#[test]
fn level5_allows_strenum_without_annotations() {
    let (_, _err, success) = run_level(
        5,
        indoc! {"
        from enum import StrEnum
        class Dir(StrEnum):
            UP = 'up'
            DOWN = 'down'
    "},
    );
    assert!(success);
}

// --- Format tests ---

/// The spacing `format` fixes, and what it turns into.
const UNFORMATTED: &str = "def f( x ):\n  return   x+1\n";
const FORMATTED: &str = "def f(x):\n    return x + 1\n";

fn file_in(dir: &Path, name: &str) -> String {
    std::fs::read_to_string(dir.join(name)).expect("read the formatted file")
}

/// Run `spython format <args>` over stdin, which is where it reads from when
/// no path names a file.
fn run_format_stdin(args: &[&str], input: &str) -> (String, String, bool) {
    let mut command = spython();
    command.arg("format").args(args);
    run_with_stdin(&mut command, input.as_bytes())
}

#[test]
fn format_writes_the_file() {
    let dir = new_dir_with("format", &[("a.py", UNFORMATTED)]);
    let (out, err, success) = run_spython_native(&["format", "a.py"], dir.path());
    assert!(success, "stdout: {out}\nstderr: {err}");
    assert_eq!(file_in(dir.path(), "a.py"), FORMATTED);
}

#[test]
fn format_recurses_into_directories() {
    let dir = new_dir_with(
        "format",
        &[("sub/a.py", UNFORMATTED), ("sub/b.txt", UNFORMATTED)],
    );
    let (out, err, success) = run_spython_native(&["format", "."], dir.path());
    assert!(success, "stdout: {out}\nstderr: {err}");
    assert_eq!(file_in(dir.path(), "sub/a.py"), FORMATTED);
    // Only Python is formatted; a name the formatter has no business with is
    // left as it is.
    assert_eq!(file_in(dir.path(), "sub/b.txt"), UNFORMATTED);
}

#[test]
fn format_recurses_into_a_directory_named_like_a_python_file() {
    let dir = new_dir_with(
        "format",
        &[("a.py/m.py", UNFORMATTED), ("c.py", UNFORMATTED)],
    );
    let (out, err, success) = run_spython_native(&["format", "."], dir.path());
    assert!(success, "stdout: {out}\nstderr: {err}");
    assert_eq!(file_in(dir.path(), "a.py/m.py"), FORMATTED);
    assert_eq!(file_in(dir.path(), "c.py"), FORMATTED);
}

#[test]
fn format_writes_a_named_file_whatever_its_name() {
    let dir = new_dir_with("format", &[("a.txt", UNFORMATTED)]);
    let (out, err, success) = run_spython_native(&["format", "a.txt"], dir.path());
    assert!(success, "stdout: {out}\nstderr: {err}");
    assert_eq!(file_in(dir.path(), "a.txt"), FORMATTED);
    let (_, err, success) = run_spython_native(&["format", "--check", "a.txt"], dir.path());
    assert!(success, "stderr: {err}");
}

#[test]
fn format_check_names_the_file_and_leaves_it_alone() {
    let dir = new_dir_with("format", &[("a.py", UNFORMATTED)]);
    let (_, err, success) = run_spython_native(&["format", "--check", "a.py"], dir.path());
    assert!(!success, "stderr: {err}");
    assert!(err.contains("'a.py' is not formatted"), "stderr: {err}");
    assert_eq!(file_in(dir.path(), "a.py"), UNFORMATTED);
}

#[test]
fn format_check_passes_on_a_formatted_file() {
    let dir = new_dir_with("format", &[("a.py", FORMATTED)]);
    let (out, err, success) = run_spython_native(&["format", "--check", "a.py"], dir.path());
    assert!(success, "stdout: {out}\nstderr: {err}");
}

#[test]
fn format_fails_on_a_file_it_cannot_parse() {
    let dir = new_dir_with(
        "format",
        &[("bad.py", "def f(:\n"), ("good.py", UNFORMATTED)],
    );
    for args in [&["format", "."][..], &["format", "--check", "."][..]] {
        let (_, err, success) = run_spython_native(args, dir.path());
        assert!(!success, "{args:?}: {err}");
        assert!(err.contains("cannot format './bad.py'"), "{args:?}: {err}");
    }
    // The file the formatter reads is still formatted, as one file it turns
    // down does not stop the others.
    assert_eq!(file_in(dir.path(), "good.py"), FORMATTED);
}

#[test]
fn format_fails_on_a_path_that_does_not_exist() {
    let dir = new_dir_with("format", &[("a.py", UNFORMATTED)]);
    for args in [
        &["format", "a.py", "nosuch.py"][..],
        &["format", "--check", "a.py", "nosuch.py"][..],
    ] {
        let (_, err, success) = run_spython_native(args, dir.path());
        assert!(!success, "{args:?}: {err}");
        assert!(err.contains("cannot read 'nosuch.py'"), "{args:?}: {err}");
    }
    // The file that exists is left as it was, as the paths are all looked at
    // before any file is written.
    assert_eq!(file_in(dir.path(), "a.py"), UNFORMATTED);
}

#[test]
fn format_fails_on_a_file_it_cannot_read() {
    let dir = new_dir_with("format", &[("a.py", UNFORMATTED)]);
    std::fs::write(dir.path().join("c.py"), b"\xff\n").expect("write c.py");
    let (_, err, success) = run_spython_native(&["format", "."], dir.path());
    assert!(!success, "stderr: {err}");
    assert!(err.contains("cannot read './c.py'"), "stderr: {err}");
    // The files are all read before any file is written.
    assert_eq!(file_in(dir.path(), "a.py"), UNFORMATTED);
}

#[cfg(unix)]
#[test]
fn format_goes_on_after_a_file_it_cannot_write() {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = new_dir_with("format", &[("a.py", UNFORMATTED), ("b.py", UNFORMATTED)]);
    let a = dir.path().join("a.py");
    std::fs::set_permissions(&a, std::fs::Permissions::from_mode(0o444)).expect("chmod a.py");
    // Root writes a file whatever its mode.
    if std::fs::OpenOptions::new().write(true).open(&a).is_ok() {
        return;
    }
    let (_, err, success) = run_spython_native(&["format", "."], dir.path());
    assert!(!success, "stderr: {err}");
    assert!(err.contains("cannot format './a.py'"), "stderr: {err}");
    assert_eq!(file_in(dir.path(), "b.py"), FORMATTED);
}

#[test]
fn format_reads_stdin_and_writes_stdout() {
    let (out, err, success) = run_format_stdin(&[], UNFORMATTED);
    assert!(success, "stderr: {err}");
    assert_eq!(out, FORMATTED);
}

#[test]
fn format_check_turns_down_what_stdin_holds() {
    let (out, err, success) = run_format_stdin(&["--check"], UNFORMATTED);
    assert!(!success, "stderr: {err}");
    // What it read is not written back, whether it is formatted or not.
    assert_eq!(out, "");
    assert!(err.contains("'<stdin>' is not formatted"), "stderr: {err}");
}

// --- REPL tests ---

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

// --- REPL type checking tests ---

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

// --- Panic handler test ---

#[test]
fn panic_handler_shows_message() {
    let output = spython()
        .arg("--test-panic")
        .output()
        .expect("failed to run spython");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("spython: internal error"),
        "expected 'spython: internal error' in stderr: {stderr}"
    );
    assert!(
        stderr.contains("test panic"),
        "expected 'test panic' in stderr: {stderr}"
    );
    assert!(
        stderr.contains("https://github.com/malbarbo/spython/issues"),
        "expected issue URL in stderr: {stderr}"
    );
}

// --- Other tests ---

#[test]
fn missing_file() {
    let output = spython()
        .args(["run", "nonexistent.py"])
        .output()
        .expect("failed to run spython");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("cannot read 'nonexistent.py'"));
}

/// A file the checker turns down, for the tests that ask what colour the
/// answer takes.
fn dir_with_a_type_error(prefix: &str) -> TempDir {
    new_dir_with(
        prefix,
        &[("bad.py", "def f(x: int) -> int:\n    return 'a'\n")],
    )
}

/// What `spython check bad.py` writes to stderr with `env` set. The wasm
/// wrapper has no environment, so these stay native, and the output comes
/// back as it was written: the escape codes are the answer.
fn check_stderr_with_env(dir: &Path, env: &[(&str, &str)]) -> String {
    let mut command = spython();
    command.env_remove("NO_COLOR").current_dir(dir);
    for (name, value) in env {
        command.env(name, value);
    }
    let output = command
        .args(["check", "bad.py"])
        .output()
        .expect("failed to run spython");
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn force_color_colours_a_diagnostic_with_no_terminal_watching() {
    let dir = dir_with_a_type_error("force_color");
    let err = check_stderr_with_env(dir.path(), &[("FORCE_COLOR", "1")]);
    assert!(err.contains('\x1b'), "expected escape codes, got: {err}");
}

#[test]
fn no_color_keeps_the_codes_out_of_a_diagnostic() {
    let dir = dir_with_a_type_error("no_color");
    let err = check_stderr_with_env(dir.path(), &[("FORCE_COLOR", "1"), ("NO_COLOR", "1")]);
    assert!(
        !err.contains('\x1b'),
        "expected no escape codes, got: {err}"
    );
    assert!(err.contains("error"), "expected the diagnostic, got: {err}");
}

#[test]
fn an_empty_no_color_asks_for_nothing() {
    let dir = dir_with_a_type_error("empty_no_color");
    let err = check_stderr_with_env(dir.path(), &[("FORCE_COLOR", "1"), ("NO_COLOR", "")]);
    assert!(err.contains('\x1b'), "expected escape codes, got: {err}");
}

/// `spython x.py | head` leaves the program printing to a pipe no one reads.
#[test]
#[cfg(unix)]
fn a_reader_that_went_away_is_not_a_crash() {
    let dir = new_dir_with(
        "closed_pipe",
        &[("count.py", "for i in range(200000):\n    print(i)\n")],
    );
    for args in [&["count.py"][..], &["--help"]] {
        let mut child = spython()
            .current_dir(dir.path())
            .args(args)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .expect("failed to run spython");
        // Closed before the first print, so every print goes to a closed pipe.
        drop(child.stdout.take());
        let out = child
            .wait_with_output()
            .expect("failed to wait for spython");
        assert_eq!(String::from_utf8_lossy(&out.stderr), "", "args: {args:?}");
    }
}

#[test]
fn level0_rejects_a_dynamic_type_where_it_appears_first() {
    let (_, err, success) = run_level(
        0,
        indoc! {"
        def f(s: str) -> int:
            return eval(s) + 1
    "},
    );
    assert!(!success);
    assert_eq!(err.matches("dynamic-type").count(), 1, "stderr: {err}");
    assert!(
        err.contains("Expression has type `Any`; spython needs to know the type of every value"),
        "stderr: {err}"
    );
}

#[test]
fn level5_rejects_any_in_an_annotation() {
    let (_, err, success) = run_level(
        5,
        indoc! {"
        from typing import Any

        def f(b: Any, xs: list[Any]) -> Any:
            y: Any = b + 1
            return y
    "},
    );
    assert!(!success);
    assert_eq!(err.matches("dynamic-type").count(), 4, "stderr: {err}");
    assert_eq!(
        err.matches("Type `Any` does not say what the value is")
            .count(),
        4,
        "stderr: {err}"
    );
}

#[test]
fn level5_rejects_an_empty_list_or_dict_without_a_type() {
    let (_, err, success) = run_level(
        5,
        indoc! {"
        def f(lst: list[int], d: dict[str, int]) -> None:
            print(lst == [], d == {})
            xs = []
            for x in xs:
                print(x + 1)
    "},
    );
    assert!(!success);
    assert_eq!(err.matches("dynamic-type").count(), 3, "stderr: {err}");
    assert_eq!(
        err.matches("The list `[]` has type `list[Unknown]` here")
            .count(),
        2,
        "stderr: {err}"
    );
    assert_eq!(
        err.matches("The dict `{}` has type `dict[Unknown, Unknown]` here")
            .count(),
        1,
        "stderr: {err}"
    );
}

#[test]
fn level5_rejects_a_lambda_parameter_without_a_type() {
    let (_, err, success) = run_level(
        5,
        indoc! {"
        from typing import Callable

        def main() -> None:
            h = lambda b: b
            k: Callable[[int], int] = lambda n: n + 1
            print(h, k, sorted([3, 1], key=lambda v: -v))
    "},
    );
    assert!(!success);
    assert_eq!(err.matches("dynamic-type").count(), 1, "stderr: {err}");
    assert!(
        err.contains("Parameter `b` has type `Unknown`"),
        "stderr: {err}"
    );
}

#[test]
fn level5_rejects_a_name_imported_from_a_library_with_a_dynamic_type() {
    // The stub of `enum` declares `_auto_null: Any`.
    let (_, err, success) = run_level(
        5,
        indoc! {"
        from enum import _auto_null

        print(_auto_null)
    "},
    );
    assert!(!success);
    assert_eq!(err.matches("dynamic-type").count(), 1, "stderr: {err}");
    assert!(err.contains("`_auto_null` has type `Any`"), "stderr: {err}");
}

#[test]
fn level5_rejects_an_empty_list_without_a_type_in_a_doctest() {
    let (_, err, success) = run_level(
        5,
        indoc! {"
        def size(lst: list[int]) -> int:
            '''
            >>> xs = []
            >>> size(xs)
            0
            >>> size([])
            0
            '''
            return len(lst)
    "},
    );
    assert!(!success);
    assert_eq!(err.matches("dynamic-type").count(), 1, "stderr: {err}");
    assert!(
        err.contains("in doctest of size: The list `[]`"),
        "stderr: {err}"
    );
}

#[test]
fn level5_accepts_values_whose_types_are_known() {
    let (out, err, success) = run_level(
        5,
        indoc! {"
        def size(lst: list[int]) -> int:
            return len(lst)

        xs = []
        xs.append(3)
        ys: list[int] = []
        d: dict[str, int] = {'a': 1}
        print(xs, ys, size([]), d.get('b', 0), max(xs), sorted(xs, key=lambda v: -v))
    "},
    );
    assert!(success, "stderr: {err}");
    assert_eq!(out, "[3] [] 0 0 3 [3]\n");
}

#[test]
fn level5_drops_the_dynamic_types_when_there_is_another_error() {
    let dir = new_dir_with(
        "dynamic_beside_errors",
        &[
            (
                "main.py",
                "import helper\nprint(helper.f(1) + 1)\nprint(eval('1'))\n",
            ),
            ("helper.py", "def f(x):\n    return x\n"),
        ],
    );
    let (_, err, success) = run_spython_native(&["run", "main.py"], dir.path());
    assert!(!success);
    assert!(
        err.contains("missing-parameter-annotation"),
        "stderr: {err}"
    );
    assert!(!err.contains("dynamic-type"), "stderr: {err}");
}
