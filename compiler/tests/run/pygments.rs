//! The `pygmentize` of the port of pygments, compiled and run in deno,
//! writes what CPython 3.14 writes for each example file of the port.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use super::corpus::each_file;
use super::{compile_file, cpython_314_command, deno_command_of, masked, output_within, path};

/// The time a run of `pygmentize` may take, in deno or in CPython.
pub(super) const LIMIT: Duration = Duration::from_secs(60);

/// The arguments of `pygmentize` that write the default style, which is
/// mostly the start of the program.
pub(super) const DEFAULT_STYLE: [&str; 4] = ["-S", "default", "-f", "latex"];

/// For each example file of the port, the module of `spython_pygmentize.py`
/// with the lexer named by the directory of the file, as the `conftest.py`
/// of the examples names it, writes in LaTeX what CPython writes, and exits
/// as CPython exits. So does the definition of the default style.
///
/// The port is in the `pygments` beside this repository. CPython 3.14 is
/// the reference because the port leaves its annotations unevaluated, and
/// 3.13 evaluates them.
#[test]
#[ignore = "compiles and runs the port of pygments, which takes minutes"]
fn pygmentize_writes_what_cpython_writes() {
    let Some(port) = port() else {
        return;
    };

    // The same path on both sides, so that a traceback names the same file.
    let script = std::fs::canonicalize(port.join("spython_pygmentize.py"))
        .expect("the spython_pygmentize.py of the port");
    let module = compile_file(&script).expect("the port to compile");
    let wasm = path("pygmentize", "wasm");
    std::fs::write(&wasm, &module.bytes).expect("the module written to disk");
    cache(&port);
    let run = |args: &[&OsStr], stdin: &[u8]| difference(&script, &wasm, args, stdin);

    let style = DEFAULT_STYLE.map(OsStr::new);
    let mut differ: Vec<_> = run(&style, b"")
        .map(|difference| format!("-S default: {difference}"))
        .into_iter()
        .collect();

    let files = example_files(&port);
    let outcomes = each_file(&files, |file| {
        let alias = file.parent().and_then(Path::file_name).expect("a lexer");
        let stdin = std::fs::read(file).expect("the example file");
        let args = [
            OsStr::new("-l"),
            alias,
            OsStr::new("-f"),
            OsStr::new("latex"),
        ];
        run(&args, &stdin)
    });
    differ.extend(outcomes.into_iter().filter_map(|(file, outcome)| {
        outcome.map(|difference| format!("{}: {difference}", file.display()))
    }));
    eprintln!(
        "pygments: {} example files and the style, {} differ from CPython",
        files.len(),
        differ.len()
    );
    assert!(differ.is_empty(), "differ from CPython: {differ:#?}");
}

/// The port in the `pygments` beside this repository, after writing its
/// commit, or `None` after writing that it is missing, so that a test
/// without it says that it did not run.
pub(super) fn port() -> Option<PathBuf> {
    let port = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../pygments");
    if !port.is_dir() {
        eprintln!("{} is missing, so the test does not run", port.display());
        return None;
    }
    eprintln!(
        "pygments: the port at {}",
        git(&port, &["rev-parse", "HEAD"]).trim()
    );
    Some(port)
}

/// Writes the cache of CPython for the modules of the `port`. CPython runs
/// with `-B`, so without this each run would compile the modules of the
/// port that changed since their last cache.
pub(super) fn cache(port: &Path) {
    let compiled = cpython_314_command()
        .args(["-m", "compileall", "-q"])
        .arg(port.join("pygments"))
        .status()
        .expect("CPython to run");
    assert!(compiled.success(), "the cache of the port");
}

/// The files in git of each directory of the examples of the `port`, but
/// the expected outputs of the tests of the port. A file that git does not
/// track, such as the backup of an editor, would make the result depend on
/// more than the commit of the port.
fn example_files(port: &Path) -> Vec<PathBuf> {
    git(port, &["ls-files", "-z", "tests/examplefiles"])
        .split_terminator('\0')
        .map(Path::new)
        // `tests/examplefiles/<lexer>/<file>`, without the `conftest.py`.
        .filter(|file| file.components().count() == 4)
        .filter(|file| file.extension() != Some(OsStr::new("output")))
        .map(|file| port.join(file))
        .collect()
}

/// What `git` writes with `args` in the `port`.
fn git(port: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(port)
        .args(args)
        .output()
        .expect("git to run");
    assert!(output.status.success(), "git {args:?} in the port");
    String::from_utf8(output.stdout).expect("what git writes in utf-8")
}

/// What differs between the module in `wasm`, run in deno, and the
/// `script` in CPython, each with `args` and `stdin`, or `None` when they
/// write the same and exit the same. A run past the limit is a difference
/// too, so that the test still shows the others.
pub(super) fn difference(
    script: &Path,
    wasm: &Path,
    args: &[&OsStr],
    stdin: &[u8],
) -> Option<String> {
    let (ours, theirs) = commands(script, wasm, args);
    let ours = output_within(ours, Stdio::piped(), LIMIT, stdin);
    let theirs = output_within(theirs, Stdio::piped(), LIMIT, stdin);
    let (Ok(ours), Ok(theirs)) = (&ours, &theirs) else {
        let past: Vec<_> = [("deno", ours.is_err()), ("CPython", theirs.is_err())]
            .into_iter()
            .filter_map(|(program, past)| past.then_some(program))
            .collect();
        return Some(format!(
            "{} ran for more than {LIMIT:?}",
            past.join(" and ")
        ));
    };
    let differences: Vec<_> = [
        first_difference("stdout", &ours.stdout, &theirs.stdout),
        first_difference("stderr", &ours.stderr, &theirs.stderr),
        exit_difference(ours, theirs),
    ]
    .into_iter()
    .flatten()
    .collect();
    (!differences.is_empty()).then(|| differences.join("; "))
}

/// The command that runs the module in `wasm` in deno, and the one that
/// runs the `script` in CPython, each with `args`.
pub(super) fn commands(script: &Path, wasm: &Path, args: &[&OsStr]) -> (Command, Command) {
    let mut ours = deno_command_of(wasm, script);
    ours.args(args);
    let mut theirs = cpython_314_command();
    theirs
        .arg(script)
        .args(args)
        .env("PYTHONIOENCODING", "utf-8:strict");
    (ours, theirs)
}

/// The first line where `ours` and `theirs` differ, with both lines and
/// their ends.
fn first_difference(stream: &str, ours: &[u8], theirs: &[u8]) -> Option<String> {
    let (ours, theirs) = (masked(ours), masked(theirs));
    if ours == theirs {
        return None;
    }
    // The lines keep their ends, so a `\r` or a missing last `\n` shows.
    fn line(text: &str, index: usize) -> Option<&str> {
        text.split_inclusive('\n').nth(index).map(shortened)
    }
    let same = ours
        .split_inclusive('\n')
        .zip(theirs.split_inclusive('\n'))
        .take_while(|(a, b)| a == b)
        .count();
    Some(format!(
        "{stream} at line {}: {:?} and CPython {:?}",
        same + 1,
        line(&ours, same),
        line(&theirs, same)
    ))
}

fn exit_difference(ours: &Output, theirs: &Output) -> Option<String> {
    let (ours, theirs) = (ours.status.code(), theirs.status.code());
    (ours != theirs).then(|| format!("exit code {ours:?} and CPython {theirs:?}"))
}

/// `line` up to its 120th character.
fn shortened(line: &str) -> &str {
    line.char_indices()
        .nth(120)
        .map_or(line, |(end, _)| &line[..end])
}

/// A line that differs only in how it ends shows its end.
#[test]
fn a_difference_shows_the_end_of_the_line() {
    assert_eq!(
        first_difference("stdout", b"a\nb\r\n", b"a\nb\n").as_deref(),
        Some(r#"stdout at line 2: Some("b\r\n") and CPython Some("b\n")"#)
    );
    assert_eq!(
        first_difference("stderr", b"a", b"a\n").as_deref(),
        Some(r#"stderr at line 1: Some("a") and CPython Some("a\n")"#)
    );
}
