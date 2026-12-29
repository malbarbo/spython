//! Each test compiles a program, runs it in deno and in CPython, and
//! compares what the two print and how they exit.

use std::collections::BTreeMap;
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Output, Stdio};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use engine::check::{TypeErrors, check_file, check_source};
use engine::{Backend, Level, SpythonError};
use ruff_db::diagnostic::Severity;
use ruff_db::files::File;
use ty_python_semantic::Db;

mod attribute_error;
mod big_int;
mod builtin_values;
mod class_methods;
mod class_value;
mod classes;
mod closures;
mod comprehensions;
mod control;
mod corpus;
mod dataclasses;
mod dict;
mod doctests;
mod enums;
mod exceptions;
mod finally;
mod float;
mod format;
mod from_import;
mod functions;
mod generator_expressions;
mod generators;
mod generics;
mod hash;
mod identity;
mod imports;
mod inheritance;
mod int;
mod isinstance;
mod iterators;
mod library;
mod list;
mod local_imports;
mod loops;
mod math;
mod measure;
mod memory;
mod module_names;
mod modules;
mod name_error;
mod named_tuple;
mod numeric;
mod packages;
mod percent;
mod print;
mod private;
mod probes;
mod protocols;
mod pygments;
mod raise;
mod raise_from;
mod re_compile;
mod re_match;
mod re_module;
mod recursion;
mod relative_imports;
mod repr;
mod set;
mod special;
mod stop_iteration;
mod str;
mod style;
mod sys_module;
mod system_exit;
mod try_except;
mod tuple;
mod typing;
mod union;
mod unknown;
mod unpack;
mod user_iterators;
mod vars;
mod with;

/// The module of `source`, which has to pass the checker at the last level.
/// A traceback names the file by `path`.
fn compile(source: &str, path: &Path) -> Result<compiler::Module, compiler::Error> {
    let path = path.to_str().expect("a path in utf-8");
    match check_source(source, Level::Full, Backend::WasmGc) {
        Ok(checked) => compile_main(
            &checked.db,
            (checked.file, path, ""),
            compiler::Options::default(),
        ),
        Err(errors) => compile_ignored(&errors, path, "", &[]),
    }
}

/// The module of the program in `file`, as [`compile`] gives it, with the
/// modules beside the file.
fn compile_file(file: &Path) -> Result<compiler::Module, compiler::Error> {
    compile_file_with(file, &[])
}

/// [`compile_file`], which lets the errors of `lints` through.
fn compile_file_with(file: &Path, lints: &[&str]) -> Result<compiler::Module, compiler::Error> {
    let path = file.to_str().expect("a path in utf-8");
    let dir = program_dir(file);
    match check_file(file, Level::Full, engine::Backend::WasmGc) {
        Ok(checked) => compile_main(
            &checked.db,
            (checked.file, path, &dir),
            compiler::Options::default(),
        ),
        Err(SpythonError::TypeErrors(errors)) => compile_ignored(&errors, path, &dir, lints),
        Err(_) => panic!("the checker cannot read {path}"),
    }
}

/// The module of a program that the checker rejects only for an ignore
/// comment.
///
/// A test may hide an error of the checker with an ignore comment, to reach
/// an error that the program raises when it runs, as a `NameError`. The
/// checker rejects the comment itself, and only that error is let through,
/// with the ones of `lints`.
fn compile_ignored(
    errors: &TypeErrors,
    path: &str,
    dir: &str,
    lints: &[&str],
) -> Result<compiler::Module, compiler::Error> {
    assert!(
        errors
            .diagnostics
            .iter()
            .filter(|d| d.severity() == Severity::Error)
            .all(|d| {
                d.id().is_lint_named("ignore-comment")
                    || lints.iter().any(|lint| d.id().is_lint_named(lint))
            }),
        "the checker rejects the program: {:?}",
        errors.diagnostics
    );
    compile_main(
        &errors.db,
        (errors.file, path, dir),
        compiler::Options::default(),
    )
}

/// The module of the program whose main file has `path`, with the modules
/// of the directory `dir`.
fn compile_main(
    db: &dyn Db,
    (file, path, dir): (File, &str, &str),
    options: compiler::Options,
) -> Result<compiler::Module, compiler::Error> {
    compiler::compile(db, compiler::MainFile { file, path, dir }, options)
}

/// The directory of `file` without symbolic links.
fn program_dir(file: &Path) -> String {
    let file = file.canonicalize().expect("a file on disk");
    let dir = file.parent().and_then(Path::to_str);
    dir.expect("a directory in utf-8").to_owned()
}

/// The path of a file for the test `name`. Tests run at the same time, so
/// each one has its own, as [`claim`] checks.
fn path(name: &str, extension: &str) -> PathBuf {
    claim(name);
    tmp_file(name, extension)
}

/// The path of a file that every test may use.
fn tmp_file(name: &str, extension: &str) -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.{extension}"))
}

/// Panics when a test other than the one that runs asked for the files of
/// `name` before. The name of the thread is the one of the test. A thread
/// that a test starts has no name, and is left out.
fn claim(name: &str) {
    static OWNERS: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());
    let thread = std::thread::current();
    let Some(test) = thread.name() else {
        return;
    };
    let owner = OWNERS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .entry(name.to_owned())
        .or_insert_with(|| test.to_owned())
        .clone();
    assert_eq!(owner, test, "two tests use the files of `{name}`");
}

/// Runs `module` in the wasmtime on the `PATH`, or in the one that
/// `WASMTIME` names, with a GC heap of `heap` bytes, as [`with_traceback`]
/// says. Only [`runs_out_of_memory`] runs it, since deno has no limit of
/// the heap that ends in a trap.
fn wasmtime(name: &str, module: &compiler::Module, heap: u32) -> Output {
    let command = wasmtime_command(name, module, heap);
    with_traceback(module, output_within_limit(command))
}

/// `output` of a run of `module`, with the traceback of
/// [`compiler::Module::trap_traceback`] in place of its standard error when
/// a trap stopped it. The run exits with 1, as the CLI does.
fn with_traceback(module: &compiler::Module, mut output: Output) -> Output {
    let stderr = String::from_utf8_lossy(&output.stderr);
    if let Some(traceback) = module.trap_traceback(&stderr) {
        output.stderr = traceback.into_bytes();
        output.status = exit_status_1();
    }
    output
}

/// The status of a process that exited with 1.
fn exit_status_1() -> ExitStatus {
    #[cfg(unix)]
    let status = std::os::unix::process::ExitStatusExt::from_raw(1 << 8);
    #[cfg(windows)]
    let status = std::os::windows::process::ExitStatusExt::from_raw(1);
    status
}

/// The command that runs `module` in wasmtime, as [`wasmtime`] says. The
/// first argument of the program is the path of its source, as in CPython.
/// The stack of 8 MiB holds 1000 frames of the usual size, the recursion
/// limit of CPython, and a backtrace of 2000 frames holds them too. The
/// `copying` collector, the default of wasmtime 48, makes some programs
/// give a wrong result. Cranelift takes many seconds to optimize a large
/// function with the code of `drc`.
fn wasmtime_command(name: &str, module: &compiler::Module, heap: u32) -> Command {
    let wasm = path(name, "wasm");
    std::fs::write(&wasm, &module.bytes).expect("the module written to disk");
    let wasmtime = std::env::var("WASMTIME").unwrap_or_else(|_| "wasmtime".to_owned());
    let mut command = Command::new(wasmtime);
    command
        .args([
            "run",
            "-W",
            "gc=y,function-references=y,exceptions=y,max-wasm-stack=8388608",
            "-C",
            "collector=drc",
            "-O",
            "opt-level=0",
            "-D",
            "max-backtrace=2000",
        ])
        .args(["--invoke", "_start"])
        .arg("--argv0")
        .arg(path(name, "py"));
    command.args([
        "-O",
        &format!("gc-heap-reservation={heap},gc-heap-reservation-for-growth=0,gc-heap-may-move=n"),
    ]);
    command.arg(&wasm);
    command
}

/// Runs `source` in the python3 on the `PATH`, or in the one that `PYTHON`
/// names.
fn cpython(name: &str, source: &str) -> Output {
    let path = path(name, "py");
    std::fs::write(&path, source).expect("the program written to disk");
    python(&path)
}

/// Runs the program in `file` in the python3 on the `PATH`, or in the one
/// that `PYTHON` names. CPython gets a longer limit, since a deep traceback
/// takes it seconds, and more on a machine that runs the other tests.
fn python(file: &Path) -> Output {
    python_output(python_command(file))
}

/// The command that runs the program in `file` in CPython 3.14, which does not
/// evaluate an annotation when the statement that has it runs.
fn python_314_command(file: &Path) -> Command {
    let mut command = cpython_314_command();
    command.arg(file);
    command
}

fn python_output(command: Command) -> Output {
    python_output_with(command, b"")
}

/// Runs `command` of a CPython 3.13 with `stdin` as its standard input, and
/// returns its output in the layout of Debian, as [`in_debian_layout`]
/// says.
fn python_output_with(command: Command, stdin: &[u8]) -> Output {
    in_debian_layout(output_with_limit(
        command,
        Stdio::piped(),
        Duration::from_secs(60),
        stdin,
    ))
}

/// The command that runs the program in `file`, as [`python`] says.
fn python_command(file: &Path) -> Command {
    let mut command = cpython_command();
    command.arg(file);
    command
}

/// Runs the script `tests/prelude/<script>` in CPython over the Python of the
/// prelude, with a directory of its own for the test `name`, and asserts
/// that the script passes.
fn prelude_script_passes(name: &str, script: &str) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let work = path(name, "dir");
    std::fs::create_dir_all(&work).expect("the directory of the package");
    let mut command = cpython_command();
    command
        .arg("-I")
        .arg(dir.join("tests/prelude").join(script))
        .arg(dir.join("prelude/__spython_prelude__"))
        .arg(&work);
    let output = python_output(command);
    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// A command that runs the python3 on the `PATH`, or the one that `PYTHON`
/// names, with the key of `hash` fixed, so
/// the order of a `set` of `str` is the same in each run and in the
/// compiled program. CPython writes no `.pyc` beside the files.
fn cpython_command() -> Command {
    command_of(&cpython_313().program)
}

/// [`cpython_command`] with the python3.14 on the `PATH`, or the one that
/// `PYTHON314` names.
fn cpython_314_command() -> Command {
    static PYTHON_314: OnceLock<Python> = OnceLock::new();
    command_of(
        &PYTHON_314
            .get_or_init(|| python_program("PYTHON314", "python3.14", "3.14"))
            .program,
    )
}

/// The CPython of [`cpython_command`].
fn cpython_313() -> &'static Python {
    static PYTHON_313: OnceLock<Python> = OnceLock::new();
    PYTHON_313.get_or_init(|| python_program("PYTHON", "python3", PYTHON_VERSION))
}

/// A CPython that the tests compare with.
struct Python {
    program: String,
    /// The directory of its standard library, without the `/` at the end.
    stdlib: String,
}

fn command_of(program: &str) -> Command {
    let mut command = Command::new(program);
    command.env("PYTHONHASHSEED", "0").arg("-B");
    command
}

/// Returns `output` of the CPython of [`cpython_command`] in the layout of
/// Debian, as [`debian_layout`] says.
fn in_debian_layout(mut output: Output) -> Output {
    for bytes in [&mut output.stdout, &mut output.stderr] {
        *bytes = debian_layout(bytes);
    }
    output
}

/// Returns `bytes`, which the CPython of [`cpython_command`] wrote, with
/// the directory of its standard library in a frame replaced by the one of
/// the Debian package. The compiler writes the frames of `dataclasses.py`
/// and the other modules it copies with the path of that package, and a
/// CPython from elsewhere, as the one of nix, has its library in another
/// directory.
fn debian_layout(bytes: &[u8]) -> Vec<u8> {
    let theirs = format!("\"{}/", cpython_313().stdlib);
    let debian = format!("\"{}", compiler::CPYTHON_LIBRARY);
    replaced(bytes, theirs.as_bytes(), debian.as_bytes())
}

/// Returns `bytes` with each `from` replaced by `to`, and every other byte
/// as it was, valid UTF-8 or not.
fn replaced(bytes: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    let mut result = Vec::with_capacity(bytes.len());
    let mut rest = bytes;
    while let Some(at) = rest.windows(from.len()).position(|window| window == from) {
        let (before, after) = rest.split_at(at);
        result.extend_from_slice(before);
        result.extend_from_slice(to);
        rest = after.strip_prefix(from).expect("the match starts here");
    }
    result.extend_from_slice(rest);
    result
}

#[test]
fn replaced_keeps_the_bytes_that_are_not_utf8() {
    assert_eq!(
        replaced(b"\xff \"/a/x.py\" /a/", b"\"/a/", b"\"/b/"),
        b"\xff \"/b/x.py\" /a/"
    );
}

/// The version of CPython that the expected output follows, except for the
/// annotations. Another version differs in the Unicode data, the dedent of
/// a traceback, and the colour.
const PYTHON_VERSION: &str = "3.13";

/// The program that the variable `var` of the environment names, or
/// `default`. The program has to be CPython `version`, so a test fails
/// with that reason and not with a diff.
fn python_program(var: &str, default: &str, version: &str) -> Python {
    let program = std::env::var(var).unwrap_or_else(|_| default.to_owned());
    let output = Command::new(&program)
        .args([
            "-c",
            "import sys, sysconfig; print(*sys.version_info[:2], sep='.'); \
             print(sysconfig.get_path('stdlib'))",
        ])
        .output()
        .unwrap_or_else(|error| {
            panic!("{program} does not run: {error}. Set {var} to a python{version}.")
        });
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut lines = stdout.lines();
    let found = lines.next().unwrap_or_default().trim().to_owned();
    assert_eq!(
        found, version,
        "the test compares with CPython {version}, and {program} is {found}. \
         Set {var} to a python{version}."
    );
    let stdlib = lines
        .next()
        .expect("the directory of the standard library")
        .to_owned();
    Python { program, stdlib }
}

/// Runs `command` with the standard output and the standard error in one
/// pipe, as `2>&1` does, and returns what it wrote there.
fn merged_output(mut command: Command) -> String {
    let (mut reader, writer) = std::io::pipe().expect("a pipe");
    command
        .stdin(Stdio::null())
        .stdout(writer.try_clone().expect("a copy of the pipe"))
        .stderr(writer);
    let mut child = command.spawn().expect("the program to start");
    // The command holds the writers until it is dropped, and the reader
    // waits for the last writer to close.
    drop(command);
    let mut text = String::new();
    reader
        .read_to_string(&mut text)
        .expect("the output of the program");
    child.wait().expect("the program to end");
    text
}

/// Runs `command` and collects what it prints. A test fails when the
/// program runs for more than 10 seconds, which is a program that never
/// ends, so the other tests still run.
fn output_within_limit(command: Command) -> Output {
    output_with_stdout(command, Stdio::piped())
}

/// Runs `command` as [`output_within_limit`] does, with `stdout` as its
/// standard output. The output has what the program printed only when
/// `stdout` is a pipe.
fn output_with_stdout(command: Command, stdout: Stdio) -> Output {
    output_with_limit(command, stdout, Duration::from_secs(10), b"")
}

/// Runs `command` as [`output_with_stdout`] does, with `stdin` as its
/// standard input, and fails the test when the program runs for more than
/// `limit`. A program that reads the standard input never waits for the
/// terminal of the tests.
fn output_with_limit(command: Command, stdout: Stdio, limit: Duration, stdin: &[u8]) -> Output {
    let program = format!("{command:?}");
    output_within(command, stdout, limit, stdin)
        .unwrap_or_else(|limit| panic!("{program} ran for more than {limit:?}"))
}

/// Runs `command` as [`output_with_limit`] does, but stops a program that
/// runs for more than `limit` and gives the limit as the error.
fn output_within(
    mut command: Command,
    stdout: Stdio,
    limit: Duration,
    stdin: &[u8],
) -> Result<Output, Duration> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(stdout)
        .stderr(Stdio::piped())
        .spawn()
        .expect("the program to start");
    // The writer closes the pipe at the end, and a program that does not
    // read it gets an error that the writer ignores.
    let mut input = child.stdin.take().expect("a piped stdin");
    let stdin = stdin.to_vec();
    let writer = std::thread::spawn(move || {
        let _ = input.write_all(&stdin);
    });
    // Each pipe has its own reader, so a program that fills one pipe does
    // not stop while the test waits on the other.
    let stdout = child.stdout.take().map(read_in_thread);
    let stderr = read_in_thread(child.stderr.take().expect("a piped stderr"));
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().expect("the status of the program") {
            break status;
        }
        if start.elapsed() > limit {
            child.kill().expect("the program to stop");
            child.wait().expect("the program to stop");
            return Err(limit);
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    writer.join().expect("the writer of stdin");
    Ok(Output {
        status,
        stdout: stdout.map_or_else(Vec::new, |stdout| {
            stdout.join().expect("the reader of stdout")
        }),
        stderr: stderr.join().expect("the reader of stderr"),
    })
}

fn read_in_thread(mut pipe: impl Read + Send + 'static) -> JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        pipe.read_to_end(&mut bytes)
            .expect("the output of the program");
        bytes
    })
}

/// Asserts that the compiled `source` prints what CPython prints, and exits
/// as CPython exits.
fn same_as_cpython(name: &str, source: &str) {
    let (file, module) = written(name, source);
    same_as(python_command(&file), name, &module, Input::default());
}

/// [`same_as_cpython`] for a program that runs to its end, as
/// [`assert_runs_to_the_end`] says.
fn succeeds_as_cpython(name: &str, source: &str) {
    let (file, module) = written(name, source);
    let theirs = same_as(python_command(&file), name, &module, Input::default());
    assert_runs_to_the_end(&theirs);
}

/// [`same_as_cpython`] for a program that runs with `input`.
fn same_as_cpython_with(name: &str, source: &str, input: Input) {
    let (file, module) = written(name, source);
    let mut python = python_command(&file);
    python.env("PYTHONIOENCODING", "utf-8:strict");
    same_as(python, name, &module, input);
}

/// Writes `source` to the file of the test `name`, and compiles it. Returns
/// the path of the file and the module.
fn written(name: &str, source: &str) -> (PathBuf, compiler::Module) {
    let file = path(name, "py");
    std::fs::write(&file, source).expect("the program written to disk");
    let module = compile(source, &file).expect("the program to compile");
    (file, module)
}

/// Asserts that `module`, the one of the test `name`, prints with `input` what
/// `python`, the command of a CPython with the same program, prints, and exits
/// as it exits. Returns the output of CPython.
fn same_as(mut python: Command, name: &str, module: &compiler::Module, input: Input) -> Output {
    let ours = run_module_with(name, module, input);
    python.args(input.args);
    let theirs = python_output_with(python, input.stdin);
    assert_same(&ours, &theirs);
    theirs
}

/// Asserts that CPython runs a program to its end, whose output is
/// `theirs`. An error that the test does not expect ends both programs in
/// the same place, before the calls that come after it.
fn assert_runs_to_the_end(theirs: &Output) {
    let stderr = String::from_utf8_lossy(&theirs.stderr);
    assert!(theirs.status.success(), "CPython: {stderr}");
}

/// Asserts that CPython ends a program, whose output is `theirs`, with an
/// error.
fn assert_fails(theirs: &Output) {
    assert!(!theirs.status.success(), "CPython runs to the end");
}

/// [`same_as_cpython`] with CPython 3.14, as [`python_314_command`] says.
fn same_as_cpython_314(name: &str, source: &str) {
    let (file, module) = written(name, source);
    same_as(python_314_command(&file), name, &module, Input::default());
}

/// Asserts that the two outputs and the two exit codes are the same, apart
/// from the addresses that [`masked`] replaces.
fn assert_same(ours: &Output, theirs: &Output) {
    assert_eq!(masked(&ours.stdout), masked(&theirs.stdout), "stdout");
    assert_eq!(masked(&ours.stderr), masked(&theirs.stderr), "stderr");
    assert_eq!(ours.status.code(), theirs.status.code(), "exit code");
}

/// Returns `output` with ` at 0x?>` in place of the address that ends a
/// default repr, which changes from run to run. Any other hexadecimal
/// number stays, so a wrong `hex` still shows.
fn masked(output: &[u8]) -> String {
    let output = String::from_utf8_lossy(output);
    let mut masked = String::with_capacity(output.len());
    let mut rest = &*output;
    while let Some(start) = rest.find(" at 0x") {
        let (before, after) = rest.split_at(start + " at 0x".len());
        masked.push_str(before);
        let digits = after
            .find(|c: char| !matches!(c, '0'..='9' | 'a'..='f'))
            .unwrap_or(after.len());
        if digits > 0 && after[digits..].starts_with('>') {
            masked.push('?');
            rest = &after[digits..];
        } else {
            rest = after;
        }
    }
    masked.push_str(rest);
    masked
}

#[test]
fn masked_replaces_only_the_address_of_a_repr() {
    assert_eq!(
        masked(b"<__main__.P object at 0x7f3a10> 0xff at 0x10 at 0x1f>"),
        "<__main__.P object at 0x?> 0xff at 0x10 at 0x?>"
    );
}

/// Compiles `source` and runs it in deno, as [`run_module`] says.
fn run(name: &str, source: &str) -> Output {
    let module = compile(source, &path(name, "py")).expect("the program to compile");
    run_module(name, &module)
}

/// Runs `module` in deno, as [`deno`] says.
fn run_module(name: &str, module: &compiler::Module) -> Output {
    run_module_with(name, module, Input::default())
}

/// What a program gets when it runs, besides its source.
#[derive(Clone, Copy, Default)]
struct Input<'a> {
    /// The arguments after the path of the program.
    args: &'a [&'a str],
    /// The bytes of the standard input.
    stdin: &'a [u8],
}

/// [`run_module`] with `input`.
fn run_module_with(name: &str, module: &compiler::Module, input: Input) -> Output {
    let mut command = module_command(name, module);
    command.args(input.args);
    let limit = Duration::from_secs(10);
    let output = output_with_limit(command, Stdio::piped(), limit, input.stdin);
    with_trap(name, module, output)
}

/// `output` of a run in deno of `module`, the module of the test `name`,
/// with the traceback of the trap that stopped it, if one did, after what
/// the program wrote, as the CLI does.
fn with_trap(name: &str, module: &compiler::Module, mut output: Output) -> Output {
    let error = match std::fs::read_to_string(path(name, "wasm.trap")) {
        Ok(error) => error,
        Err(error) if error.kind() == ErrorKind::NotFound => return output,
        Err(error) => panic!("the file of the trap: {error}"),
    };
    let traceback = (module.trap_traceback(&error))
        .unwrap_or_else(|| panic!("the module of `{name}` stopped: {error}"));
    output.stderr.extend(traceback.into_bytes());
    output
}

/// Runs `module`, the module of the test `name`, in the deno on the
/// `PATH`, or in the one that `DENO` names, as [`with_trap`] says.
fn deno(name: &str, module: &compiler::Module) -> Output {
    let output = output_within_limit(module_command(name, module));
    with_trap(name, module, output)
}

/// Writes `module`, the module of the test `name`, to disk, and gives the
/// command that runs it in deno, as [`deno_command`] says. The trap of an
/// earlier run goes away.
fn module_command(name: &str, module: &compiler::Module) -> Command {
    if let Err(error) = std::fs::remove_file(path(name, "wasm.trap")) {
        assert_eq!(error.kind(), ErrorKind::NotFound, "{error}");
    }
    std::fs::write(path(name, "wasm"), &module.bytes).expect("the module written to disk");
    deno_command(name)
}

/// The command that runs the module of the test `name`, which
/// [`module_command`] wrote, in deno, with the path of the source as the
/// first argument of the program.
fn deno_command(name: &str) -> Command {
    deno_command_of(&path(name, "wasm"), &path(name, "py"))
}

/// The deno that runs the modules: the one that `DENO` names, or the one on
/// the `PATH`.
fn deno_program() -> String {
    std::env::var("DENO").unwrap_or_else(|_| "deno".to_owned())
}

/// The command that runs the module in `wasm` in deno, as [`deno`] says,
/// with `argv0` as the first argument of the program. The tests have a
/// cache of their own, since a run waits for seconds when another deno of
/// the machine has the common one.
fn deno_command_of(wasm: &Path, argv0: &Path) -> Command {
    let runner = Path::new(env!("CARGO_MANIFEST_DIR")).join("runner/wasi.ts");
    let mut command = Command::new(deno_program());
    command
        .args(["run", "--quiet", "--allow-read", "--allow-write"])
        .arg("--allow-env=WASI_TIMES")
        .env("DENO_DIR", tmp_file("deno", "cache"))
        .arg(runner)
        .arg(wasm)
        .arg(argv0);
    command
}

/// Asserts that the compiled `source`, run in deno with the standard
/// output that `stdout` gives, writes to the standard error what CPython
/// writes, and exits as CPython exits.
fn writes_as_cpython(name: &str, source: &str, stdout: impl Fn() -> Stdio) {
    let (file, module) = written(name, source);
    let theirs = in_debian_layout(output_with_stdout(python_command(&file), stdout()));
    let ours = output_with_stdout(module_command(name, &module), stdout());
    assert_eq!(
        String::from_utf8_lossy(&ours.stderr),
        String::from_utf8_lossy(&theirs.stderr),
        "stderr"
    );
    assert_eq!(ours.status.code(), theirs.status.code(), "exit code");
}

/// Asserts that the compiled `source`, run in deno with both outputs in
/// one pipe, writes there what CPython writes.
fn merges_as_cpython(name: &str, source: &str) {
    let (file, module) = written(name, source);
    let theirs = merged_output(python_command(&file));
    let theirs = String::from_utf8(debian_layout(theirs.as_bytes())).expect("the output in UTF-8");
    assert_eq!(merged_output(module_command(name, &module)), theirs);
}

/// Asserts that a program whose output is `output` printed `stdout`, then
/// stopped with the limit `limit`, a line of the standard error after
/// `traceback`. A `traceback` that starts at its first line is all of what the
/// program wrote before the limit, and another is the end of it.
fn stops_with_limit(output: &Output, stdout: &str, traceback: &str, limit: &str) {
    assert_eq!(String::from_utf8_lossy(&output.stdout), stdout, "stdout");
    let stderr = String::from_utf8_lossy(&output.stderr);
    let line = format!("spython: {limit}");
    assert_eq!(stderr.lines().last(), Some(line.as_str()), "{stderr}");
    let end = format!("{traceback}{line}\n");
    if traceback.starts_with("Traceback ") {
        assert_eq!(stderr, end, "stderr");
    } else {
        assert!(stderr.ends_with(&end), "{stderr:?} ends without {end:?}");
    }
    assert_eq!(output.status.code(), Some(1), "exit code");
}

/// Asserts that a program whose output is `output` printed `stdout`, then
/// raised a `MemoryError` with `traceback`.
fn raises_memory_error(output: &Output, stdout: &str, traceback: &str) {
    assert_eq!(String::from_utf8_lossy(&output.stdout), stdout, "stdout");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(stderr, format!("{traceback}MemoryError\n"), "stderr");
    assert_eq!(output.status.code(), Some(1), "exit code");
}

/// Asserts that the compiled `source` prints `stdout`, then stops with the
/// error of an `int` outside 31 bits at `line`, with `lines` under the
/// `File` line of the traceback.
fn stops_at_the_int_limit(
    name: &str,
    source: &str,
    stdout: &str,
    line: u32,
    lines: &str,
    result: &str,
) {
    let file = path(name, "py");
    let traceback = format!(
        "Traceback (most recent call last):\n  File \"{}\", line {line}, in <module>\n{lines}",
        file.display()
    );
    let limit = format!(
        "the result {result} does not fit in an int, which goes from -1073741824 to 1073741823"
    );
    stops_with_limit(&run(name, source), stdout, &traceback, &limit);
}

/// Asserts that the compiled `source` prints `stdout`, then stops with the
/// limit that a `NamedTuple` cannot become a tuple of another type, with a
/// traceback of `frames`, where `{file}` stands for the path of the
/// program.
fn stops_at_the_named_tuple_limit(name: &str, source: &str, stdout: &str, frames: &str) {
    let file = path(name, "py").display().to_string();
    let traceback = format!(
        "Traceback (most recent call last):\n{}",
        frames.replace("{file}", &file)
    );
    let limit = "the NamedTuple cannot become a tuple of another type";
    stops_with_limit(&run(name, source), stdout, &traceback, limit);
}

/// Writes `files`, each a path and its text, to an empty directory of the
/// test `name`, and returns the path of the first one, the main file.
fn write_files(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = path(name, "files");
    if dir.exists() {
        std::fs::remove_dir_all(&dir).expect("the old files removed");
    }
    for (file, source) in files {
        let file = dir.join(file);
        std::fs::create_dir_all(file.parent().expect("a file in the directory"))
            .expect("the directory of the file");
        std::fs::write(file, source).expect("the file written to disk");
    }
    let (main, _) = files.first().expect("a main file");
    dir.join(main)
}

/// Asserts that the program of `files`, whose first file is the main one,
/// prints what CPython prints, and exits as CPython exits. Returns the
/// output of CPython.
fn same_as_cpython_files(name: &str, files: &[(&str, &str)]) -> Output {
    let main = write_files(name, files);
    same_files(python_command(&main), name, &main)
}

/// [`same_as_cpython_files`] with CPython 3.14, as [`python_314_command`]
/// says.
fn same_as_cpython_314_files(name: &str, files: &[(&str, &str)]) {
    let main = write_files(name, files);
    same_files(python_314_command(&main), name, &main);
}

/// Asserts that the program in `main` runs as `python`, the command of a
/// CPython with it, as [`same_as`] says.
fn same_files(python: Command, name: &str, main: &Path) -> Output {
    let module = compile_file(main).expect("the program to compile");
    same_as(python, name, &module, Input::default())
}

/// What the compiler refuses in the program of `files`, whose first file is
/// the main one.
fn unsupported_files(name: &str, files: &[(&str, &str)]) -> String {
    refused(compile_file(&write_files(name, files))).what
}

/// Asserts that the program of `files` prints `stdout`, then stops with the
/// limit `limit`.
fn stops_with(name: &str, files: &[(&str, &str)], stdout: &str, limit: &str) {
    let module = compile_file(&write_files(name, files)).expect("the program to compile");
    stops_with_limit(&run_module(name, &module), stdout, "", limit);
}

/// Asserts that the compiled `source`, with a GC heap of 32 MiB, stops
/// with a `MemoryError` whose traceback has `frames`, where `{file}` stands
/// for the path of the program. CPython writes the same traceback when it
/// runs out of memory at the same place, as a run under `ulimit -v` showed
/// once. wasmtime ends the program with what it printed still in the
/// buffers of the module, so the standard output loses it.
fn runs_out_of_memory(name: &str, source: &str, frames: &str) {
    let module = compile(source, &path(name, "py")).expect("the program to compile");
    let output = wasmtime(name, &module, 32 << 20);
    assert_eq!(String::from_utf8_lossy(&output.stdout), "", "stdout");
    let file = path(name, "py");
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        format!(
            "Traceback (most recent call last):\n{}MemoryError\n",
            frames.replace("{file}", &file.display().to_string())
        ),
        "stderr"
    );
    assert_eq!(output.status.code(), Some(1), "exit code");
}

fn unsupported(source: &str) -> String {
    unsupported_at(source).0
}

/// What the compiler refuses in `source`, and the code that the error
/// points at.
fn unsupported_at(source: &str) -> (String, &str) {
    let error = refused(compile(source, Path::new("unsupported.py")));
    (error.what, &source[error.range])
}

/// The error of a program that the compiler refuses.
fn refused(compiled: Result<compiler::Module, compiler::Error>) -> compiler::Unsupported {
    match compiled {
        Err(compiler::Error::Unsupported(error)) => error,
        Err(error) => panic!("an invalid module: {error:?}"),
        Ok(_) => panic!("the program compiled"),
    }
}

/// The sum of `count` over the bodies of the functions of the module of
/// `source`.
fn sum_over_bodies(source: &str, count: impl Fn(&wasmparser::FunctionBody) -> usize) -> usize {
    let module = compile(source, Path::new("sum_over_bodies.py")).expect("the program compiled");
    let (_, bodies) = imported_and_bodies(&module.bytes);
    bodies.iter().map(count).sum()
}

/// How many functions the module `bytes` imports, and the bodies of the
/// functions it defines. A function index counts the imported ones first.
fn imported_and_bodies(bytes: &[u8]) -> (usize, Vec<wasmparser::FunctionBody<'_>>) {
    let mut imported = 0;
    let mut bodies = Vec::new();
    for payload in wasmparser::Parser::new(0).parse_all(bytes) {
        match payload.expect("a valid module") {
            wasmparser::Payload::ImportSection(imports) => {
                for import in imports.into_imports() {
                    if matches!(
                        import.expect("a valid import").ty,
                        wasmparser::TypeRef::Func(_) | wasmparser::TypeRef::FuncExact(_)
                    ) {
                        imported += 1;
                    }
                }
            }
            wasmparser::Payload::CodeSectionEntry(body) => bodies.push(body),
            _ => {}
        }
    }
    (imported, bodies)
}

/// The count of the locals that the functions of the module of `source`
/// declare, without their parameters.
fn declared_locals(source: &str) -> usize {
    sum_over_bodies(source, body_locals)
}

/// The count of the locals that `body` declares, without its parameters.
fn body_locals(body: &wasmparser::FunctionBody) -> usize {
    body.get_locals_reader()
        .expect("a valid body")
        .into_iter()
        .map(|locals| locals.expect("valid locals").0 as usize)
        .sum()
}

/// The count of `struct.new` in the code of the module of `source`, one for
/// each place in the code that builds an object.
fn struct_news(source: &str) -> usize {
    sum_over_bodies(source, |body| {
        let mut operators = body.get_operators_reader().expect("a valid body");
        let mut count = 0;
        while !operators.eof() {
            let operator = operators.read().expect("a valid operator");
            if matches!(operator, wasmparser::Operator::StructNew { .. }) {
                count += 1;
            }
        }
        count
    })
}
