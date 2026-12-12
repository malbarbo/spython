//! The programs of the corpus, compared with CPython.

use std::cell::OnceCell;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use engine::Level;

use super::doctests::{docstrings, runner};
use super::{
    compile_main, cpython_314_command, cpython_command, deno, masked, program_dir, python,
    python_314, wasmtime,
};

/// Each program of the corpus that the checker accepts at the level of its
/// chapter and the compiler covers prints what CPython prints, and exits as
/// CPython exits, in wasmtime and in deno.
#[test]
fn the_corpus_runs_as_in_cpython() {
    let files = corpus();
    let outcomes = each_file(&files, run_from_corpus);
    let count = |wanted: Outcome| outcomes.iter().filter(|(_, o)| *o == wanted).count();
    eprintln!(
        "corpus: {} files, {} rejected by the checker, {} unsupported, {} same as CPython",
        files.len(),
        count(Outcome::Rejected),
        count(Outcome::Unsupported),
        count(Outcome::Same),
    );
    let differ: Vec<_> = outcomes
        .iter()
        .filter(|(_, outcome)| *outcome == Outcome::Differs)
        .map(|(file, _)| file)
        .collect();
    assert!(differ.is_empty(), "differ from CPython: {differ:#?}");
    assert_covered(&outcomes);
}

/// The files of the corpus, which is `cli/tests/inputs` and the
/// `na-programacao` beside this repository, when it is there.
pub(super) fn corpus() -> Vec<PathBuf> {
    let mut files = python_files(&inputs());
    let book = book();
    if book.is_dir() {
        files.extend(python_files(&book));
    } else {
        eprintln!("{} is missing, so the corpus leaves it out", book.display());
    }
    files
}

/// The inputs of the integration tests of the binary.
fn inputs() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../cli/tests/inputs")
}

/// The `na-programacao` beside this repository.
fn book() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../na-programacao")
}

/// The level of each chapter of `na-programacao` that the compiler covers.
const CHAPTERS: &[(&str, Level)] = &[
    ("01-algoritmos-e-linguagens", Level::Functions),
    ("02-conceitos-basicos", Level::Functions),
    ("03-projeto-de-funcoes", Level::Functions),
    ("04-selecao", Level::Selection),
    ("05-tipos-de-dados", Level::UserTypes),
    ("06-repeticao-e-arranjos", Level::Repetition),
    ("07-outras-formas-de-repeticao", Level::Repetition),
    ("08-memoria-e-passagem-de-parametros", Level::Repetition),
    ("11-recursividade", Level::Repetition),
];

/// The level of the files of `cli/tests/inputs`, which the integration
/// tests of the binary run at that level.
const INPUTS: Level = Level::Classes;

/// The level of the chapter of `file`, the level of the integration tests
/// for a file of `cli/tests/inputs`, and the full level for another file.
pub(super) fn level(file: &Path) -> Level {
    if file.starts_with(inputs()) {
        return INPUTS;
    }
    let chapter = file
        .strip_prefix(book())
        .ok()
        .and_then(|path| path.components().next())
        .map(|chapter| chapter.as_os_str());
    CHAPTERS
        .iter()
        .find(|(name, _)| chapter == Some(name.as_ref()))
        .map_or(Level::Full, |(_, level)| *level)
}

/// The outcome of `run` for each of `files`, in the order of the files.
pub(super) fn each_file<T: Send>(
    files: &[PathBuf],
    run: impl Fn(&Path) -> T + Sync,
) -> Vec<(&PathBuf, T)> {
    let next = AtomicUsize::new(0);
    let outcomes = Mutex::new(Vec::new());
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                while let Some(file) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let outcome = run(file);
                    outcomes
                        .lock()
                        .expect("no panic with the lock")
                        .push((file, outcome));
                }
            });
        }
    });
    let mut outcomes = outcomes.into_inner().expect("no panic with the lock");
    outcomes.sort_by_key(|(file, _)| *file);
    outcomes
}

/// The doctests of each file of the corpus that the checker accepts and the
/// compiler covers write the report of the runner of spython, and exit as
/// it exits, in wasmtime and in deno. A file where an example leaves the
/// 31 bits of an `int` stops there, and the runner goes on, so the file is
/// out of the comparison.
#[test]
fn the_doctests_of_the_corpus_run_as_in_the_runner() {
    let files = corpus();
    let outcomes = each_file(&files, tests_from_corpus);
    let count = |wanted: Outcome| outcomes.iter().filter(|(_, o)| *o == wanted).count();
    eprintln!(
        "doctests of the corpus: {} files, {} rejected by the checker, {} unsupported, \
         {} past the limit of an int, {} same as the runner",
        files.len(),
        count(Outcome::Rejected),
        count(Outcome::Unsupported),
        count(Outcome::PastLimit),
        count(Outcome::Same),
    );
    let differ: Vec<_> = outcomes
        .iter()
        .filter(|(_, outcome)| *outcome == Outcome::Differs)
        .map(|(file, _)| file)
        .collect();
    assert!(differ.is_empty(), "differ from the runner: {differ:#?}");
    assert_covered(&outcomes);
}

/// The highest level whose programs the compiler covers.
const COVERED: Level = Level::Classes;

/// The files of `cli/tests/inputs` at a covered level that the compiler
/// refuses, each with the reason.
const LEFT_OUT: &[(&str, &str)] = &[
    ("ok_enum_bases.py", "an Enum as the base of another Enum"),
    ("ok_point_float.py", "spython.image, in slice 7"),
    ("ok_sequence_arguments.py", "spython.image, in slice 7"),
];

/// Returns `true` if `file` raises `NameError` in CPython 3.13, which
/// evaluates its annotations, `false` otherwise.
fn needs_314(file: &Path) -> bool {
    file == inputs().join("ok_forward_reference.py")
}

/// Returns `true` if `file` is one of [`LEFT_OUT`], `false` otherwise.
fn left_out(file: &Path) -> bool {
    LEFT_OUT.iter().any(|(name, _)| file == inputs().join(name))
}

/// Asserts that the compiler covers each file of `outcomes` that the
/// checker accepts at a level up to [`COVERED`], except the files of
/// [`LEFT_OUT`], and that it still refuses those.
fn assert_covered(outcomes: &[(&PathBuf, Outcome)]) {
    let unsupported: Vec<_> = outcomes
        .iter()
        .filter(|(file, outcome)| {
            *outcome == Outcome::Unsupported && level(file) <= COVERED && !left_out(file)
        })
        .map(|(file, _)| file)
        .collect();
    assert!(
        unsupported.is_empty(),
        "unsupported at a covered level: {unsupported:#?}"
    );
    let covered: Vec<_> = outcomes
        .iter()
        .filter(|(file, outcome)| *outcome != Outcome::Unsupported && left_out(file))
        .map(|(file, _)| file)
        .collect();
    assert!(
        covered.is_empty(),
        "left out but no longer unsupported: {covered:#?}"
    );
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Outcome {
    Rejected,
    Unsupported,
    /// The program stopped at the limit of an `int`.
    PastLimit,
    Same,
    Differs,
}

/// Checks `file`, compiles its doctests and runs them, and runs them with
/// the runner of spython too, in each mode of [`modes`].
fn tests_from_corpus(file: &Path) -> Outcome {
    let Ok(checked) =
        engine::check::check_file_keeping_db(file, level(file), engine::Backend::WasmGc)
    else {
        return Outcome::Rejected;
    };
    let path = file.to_str().expect("a path in utf-8");
    let program = checked.into_doctests();
    let docstrings = docstrings(program.docstrings);
    let source = std::fs::read_to_string(file).expect("a file of the corpus");
    let name = format!("corpus_tests_{}", path.replace(['/', '.'], "_"));
    let theirs = OnceCell::new();
    each_mode(|options, mode| {
        let module = match compiler::compile_tests(
            &program.db,
            compiler::MainFile {
                file: program.file,
                path,
                dir: &program_dir(file),
            },
            &docstrings,
            &program.copies,
            false,
            options,
        ) {
            Ok(module) => module,
            Err(compiler::Error::Unsupported(_)) => return Outcome::Unsupported,
            Err(err) => panic!("{path}: {err:?}"),
        };
        let name = format!("{name}_{mode}");
        let ours = wasmtime(&name, &module, None);
        if String::from_utf8_lossy(&ours.stderr).contains("\nspython: the result ") {
            return Outcome::PastLimit;
        }
        let theirs = theirs.get_or_init(|| {
            let python = match needs_314(file) {
                true => cpython_314_command(),
                false => cpython_command(),
            };
            runner(python, &name, file, &source, false)
        });
        if (&ours.stdout, &ours.stderr, ours.status.code())
            == (
                &theirs.stdout,
                &theirs.stderr,
                theirs.status.code().map(|code| code.min(1)),
            )
            && deno(&name) == ours
        {
            Outcome::Same
        } else {
            Outcome::Differs
        }
    })
}

/// Checks, compiles and runs `file`, and runs it in CPython too.
fn run_from_corpus(file: &Path) -> Outcome {
    run_at(file, level(file))
}

/// Checks `file` at `level`, compiles and runs it, and runs it in CPython
/// too, in each mode of [`modes`].
pub(super) fn run_at(file: &Path, level: Level) -> Outcome {
    let Ok(checked) = engine::check::check_file_keeping_db(file, level, engine::Backend::WasmGc)
    else {
        return Outcome::Rejected;
    };
    let path = file.to_str().expect("a path in utf-8");
    let dir = program_dir(file);
    let theirs = OnceCell::new();
    each_mode(|options, mode| {
        let module = match compile_main(&checked.db, (checked.file, path, &dir), options) {
            Ok(module) => module,
            Err(compiler::Error::Unsupported(_)) => return Outcome::Unsupported,
            Err(err) => panic!("{path}: {err:?}"),
        };
        let name = format!("corpus_{}_{mode}", path.replace(['/', '.'], "_"));
        let ours = wasmtime(&name, &module, None);
        let theirs = theirs.get_or_init(|| match needs_314(file) {
            true => python_314(file),
            false => python(file),
        });
        if (
            masked(&ours.stdout),
            masked(&ours.stderr),
            ours.status.code(),
        ) == (
            masked(&theirs.stdout),
            masked(&theirs.stderr),
            theirs.status.code(),
        ) && deno(&name) == ours
        {
            Outcome::Same
        } else {
            Outcome::Differs
        }
    })
}

/// The options of each mode of the compiler that the corpus and the probes
/// run in, with the name of the mode. The function without a copy for the
/// shape of a call has to give the same output as the copies.
fn modes() -> [(compiler::Options, &'static str); 2] {
    [
        (compiler::Options::default(), "copies"),
        (
            compiler::Options {
                copy_varargs: false,
            },
            "no_copies",
        ),
    ]
}

/// The outcome of `run` in each mode of [`modes`], which is
/// [`Outcome::Differs`] when two modes have two outcomes.
fn each_mode(run: impl Fn(compiler::Options, &str) -> Outcome) -> Outcome {
    let mut outcomes = modes()
        .into_iter()
        .map(|(options, mode)| run(options, mode));
    let first = outcomes.next().expect("a mode");
    if outcomes.all(|outcome| outcome == first) {
        first
    } else {
        Outcome::Differs
    }
}

/// The `.py` files under `dir`, in a fixed order.
pub(super) fn python_files(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut dirs = vec![dir.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).expect("a directory of the corpus") {
            let path = entry.expect("an entry of the corpus").path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.extension().is_some_and(|extension| extension == "py") {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}
