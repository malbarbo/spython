//! A run, or the doctests, of a file through the compiler to WasmGC, with
//! the module run in the deno on the `PATH`.

use std::ffi::{OsStr, OsString};
use std::io::Write as _;
use std::num::NonZeroU8;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};

use compiler::NOT_SUPPORTED;
use engine::check::{check_file, import_dir};
use engine::doctests::DoctestPlaces;
use engine::{Backend, Level, SpythonError, color_stderr, read_file};

/// Checks `file` at `level`, compiles it, and runs the module with `args`
/// after the path of `file` in `sys.argv`. An argument that is not UTF-8
/// is an error, because a `str` of the compiler cannot hold the bytes that
/// CPython keeps with `surrogateescape`.
pub fn run(file: &Path, level: Level, args: &[OsString]) -> Result<(), SpythonError> {
    if let Some(arg) = args.iter().find(|arg| arg.to_str().is_none()) {
        return Err(other(format!(
            "the argument {arg:?} of the program is not UTF-8"
        )));
    }
    let checked = check_file(file, level, Backend::WasmGc)?;
    checked.show(color_stderr());
    let name = file.to_string_lossy();
    let main = compiler::MainFile {
        file: checked.file,
        path: &name,
        dir: &import_dir(file)?,
    };
    let module = compiler::compile(&checked.db, main, compiler::Options::default())
        .map_err(|error| compile_error(&error, None))?;
    match execute(&module, file.as_os_str(), args)? {
        None => Ok(()),
        Some(code) => Err(SpythonError::ProgramFailed(code)),
    }
}

/// Checks each of `files` at `level`, and runs its doctests in a module of
/// its own, as the `test` command of the interpreter does. With `verbose`,
/// the report has the examples that pass too.
pub fn test(files: &[PathBuf], level: Level, verbose: bool) -> Result<(), SpythonError> {
    // No file runs before the checker accepts every file.
    let checked = files
        .iter()
        .map(|file| {
            let checked = check_file(file, level, Backend::WasmGc)?;
            checked.show(color_stderr());
            Ok(checked)
        })
        .collect::<Result<Vec<_>, SpythonError>>()?;
    let mut passed = true;
    for (file, checked) in files.iter().zip(checked) {
        let name = file.to_string_lossy();
        if files.len() > 1 {
            let mut stdout = std::io::stdout();
            writeln!(stdout, "{name}")
                .and_then(|()| stdout.flush())
                .map_err(|err| other(format!("cannot write the name of the file: {err}")))?;
        }
        let program = checked.into_doctests();
        let docstrings: Vec<compiler::Docstring> = program
            .docstrings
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
            .collect();
        let module = compiler::compile_tests(
            &program.db,
            compiler::MainFile {
                file: program.file,
                path: &name,
                dir: &import_dir(file)?,
            },
            &docstrings,
            &program.copies,
            verbose,
            compiler::Options::default(),
        )
        .map_err(|error| compile_error(&error, Some((&name, &program.places))))?;
        passed &= execute(&module, file.as_os_str(), &[])?.is_none();
    }
    if passed {
        Ok(())
    } else {
        Err(SpythonError::TestsFailed)
    }
}

/// The error of a program that the compiler does not compile. An invalid
/// module panics, since it is a bug of spython. `doctests` has the path of the
/// file whose doctests are the program, and the places of its code.
fn compile_error(
    error: &compiler::Error,
    doctests: Option<(&str, &DoctestPlaces)>,
) -> SpythonError {
    match error {
        compiler::Error::Unsupported(compiler::Unsupported {
            path,
            source,
            range,
            what,
            ..
        }) => {
            let mut offset = range.start();
            if let Some((_, places)) = doctests.filter(|(file, _)| file == path) {
                offset = places.in_file(offset);
            }
            let place = match source {
                Some(source) => line_and_column(source, offset.into()),
                None => match read_file(Path::new(path)) {
                    Ok(source) => line_and_column(&source, offset.into()),
                    Err(error) => return error,
                },
            };
            let place = place.map_or(String::new(), |(line, column)| format!(":{line}:{column}"));
            other(format!("{path}{place}: {NOT_SUPPORTED}{what}"))
        }
        compiler::Error::Invalid(err) => panic!("the compiler made an invalid module: {err}"),
    }
}

/// Runs `module` in the deno on the `PATH`, through the runner of the
/// compiler, with `argv0` and `args` as the `sys.argv` of the program.
/// Returns the exit code of the program, and `None` for 0. An error that no
/// program causes panics, as any other bug of spython does.
fn execute(
    module: &compiler::Module,
    argv0: &OsStr,
    args: &[OsString],
) -> Result<Option<NonZeroU8>, SpythonError> {
    let dir = tempfile::Builder::new()
        .prefix("spython-")
        .tempdir()
        .map_err(|err| other(format!("cannot create the directory of the module: {err}")))?;
    let wasm = dir.path().join("module.wasm");
    let runner = dir.path().join("wasi.ts");
    std::fs::write(&wasm, &module.bytes)
        .and_then(|()| std::fs::write(&runner, compiler::RUNNER))
        .map_err(|err| other(format!("cannot write the module: {err}")))?;

    // The runner reads only the module. `--no-prompt` keeps deno from
    // asking for a permission on a terminal, and `--no-config` from reading
    // a `deno.json` of the directory of the program. The runner reads
    // `WASI_TIMES`, which deno refuses without `--allow-env`. Deno keeps a
    // copy of the runner in `DENO_DIR` for each path it runs, so the
    // directory of the run holds it. The runner writes only the file of a
    // trap.
    let mut allow_read = OsString::from("--allow-read=");
    allow_read.push(dir.path());
    let trap = dir.path().join("module.wasm.trap");
    let mut allow_write = OsString::from("--allow-write=");
    allow_write.push(&trap);
    let status = Command::new("deno")
        .args(["run", "--quiet", "--no-prompt", "--no-config"])
        .arg(allow_read)
        .arg(allow_write)
        .arg("--allow-env=WASI_TIMES")
        .arg(&runner)
        .arg(&wasm)
        .arg(argv0)
        .args(args)
        .env("DENO_DIR", dir.path())
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
        .map_err(|err| other(format!("cannot run deno: {err}")))?;
    // The module wrote the traceback of a program that failed, unless a
    // trap stopped it.
    match std::fs::read_to_string(&trap) {
        Ok(error) => {
            let traceback = (module.trap_traceback(&error))
                .unwrap_or_else(|| panic!("the module stopped with an error of its own: {error}"));
            std::io::stderr()
                .write_all(traceback.as_bytes())
                .map_err(|err| other(format!("cannot write the error: {err}")))?;
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => return Err(other(format!("cannot read the trap: {err}"))),
    }
    Ok(NonZeroU8::new(exit_code(status)))
}

/// The exit code of `status`, and 128 plus the signal for a process that a
/// signal ended, as a shell gives it.
fn exit_code(status: ExitStatus) -> u8 {
    #[cfg(unix)]
    let signal = std::os::unix::process::ExitStatusExt::signal(&status);
    #[cfg(not(unix))]
    let signal = None;
    let code = signal.map_or_else(|| status.code(), |signal| Some(128 + signal));
    // The module keeps the low byte of its code, so a larger one is an error
    // of Windows.
    code.and_then(|code| u8::try_from(code).ok()).unwrap_or(1)
}

/// The line and the column of `offset` in `source`, both from 1, where the
/// column counts code points. `None` when `source` has no such offset.
fn line_and_column(source: &str, offset: usize) -> Option<(usize, usize)> {
    let before = source.get(..offset)?;
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    let line = before.matches('\n').count() + 1;
    let column = before.get(line_start..)?.chars().count() + 1;
    Some((line, column))
}

fn other(message: String) -> SpythonError {
    SpythonError::Other(message.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `wasm` in place of the module of a program.
    fn execute_bytes(wasm: &[u8]) -> Result<Option<NonZeroU8>, SpythonError> {
        let dir = tempfile::tempdir().expect("a directory");
        let file = dir.path().join("main.py");
        std::fs::write(&file, "print(1)\n").expect("the program written to disk");
        let checked = check_file(&file, Level::Full, Backend::WasmGc)
            .unwrap_or_else(|_| panic!("a program that the checker accepts"));
        let main = compiler::MainFile {
            file: checked.file,
            path: "main.py",
            dir: &import_dir(&file).unwrap_or_else(|_| panic!("the directory of the program")),
        };
        let mut module = compiler::compile(&checked.db, main, compiler::Options::default())
            .expect("a program that compiles");
        module.bytes = wasm.to_vec();
        execute(&module, OsStr::new("main.py"), &[])
    }

    /// The module has the exports of a compiled one, and its `_start`
    /// divides by zero.
    #[test]
    #[should_panic(expected = "divide by zero")]
    fn an_error_of_v8_that_no_program_causes_is_a_bug() {
        let wasm = b"\x00asm\x01\x00\x00\x00\x01\x08\x02`\x00\x00`\x00\x01\x7f\x03\x03\x02\x00\x01\x05\x03\x01\x00\x01\x07\x1e\x03\x06memory\x02\x00\x06_start\x00\x00\x08flush_io\x00\x01\x0a\x0f\x02\x08\x00A\x01A\x00n\x1a\x0b\x04\x00A\x00\x0b";
        drop(execute_bytes(wasm));
    }

    #[test]
    #[should_panic(expected = "CompileError")]
    fn a_module_that_v8_refuses_is_a_bug() {
        drop(execute_bytes(b"\x00asm\x01\x00\x00\x00\xff"));
    }
}
