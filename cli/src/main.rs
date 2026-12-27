#[cfg(target_arch = "wasm32")]
compile_error!("spython CLI cannot be compiled for wasm32; use spython-wasm instead");

use bpaf::{Bpaf, Parser};
#[cfg(feature = "interpreter")]
mod config;
#[cfg(feature = "interpreter")]
mod interactive;
#[cfg(feature = "interpreter")]
mod repl_reader;
mod wasmgc;

#[cfg(feature = "interpreter")]
use engine::run;
use engine::{Backend, Level, SpythonError, check, color_stderr, format, show_error};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// The short and the long name of the option of the level.
const LEVEL: (char, &str) = ('l', "level");

/// The name of the option of the backend.
const BACKEND: &str = "backend";

/// Teaching level (0-5). The parser turns down a level nobody teaches, where
/// it turns down every other bad argument.
fn level_arg() -> impl bpaf::Parser<Level> {
    bpaf::short(LEVEL.0)
        .long(LEVEL.1)
        .help("Teaching level (0-5): 0=functions, 1=selection, 2=user types, 3=repetition, 4=classes, 5=full")
        .argument::<u8>("LEVEL")
        .parse(|n| Level::from_u8(n).ok_or(format!("invalid level {n}: must be 0-5")))
}

/// The name of the backend a program is for, which `backend_of` reads. A
/// name the parser turned down would get the error of another shorthand of
/// `cli`, so the parser takes any name.
///
/// `wasmgc` is the compiler to WasmGC, with the module run in the deno on
/// the `PATH`. The option is hidden, since a program has no other backend
/// without the feature `interpreter`.
fn backend_arg() -> impl bpaf::Parser<Option<String>> {
    bpaf::long(BACKEND)
        .help("Backend the program is for: rustpython or wasmgc")
        .argument::<String>("BACKEND")
        .optional()
        .hide()
}

#[derive(Debug, Clone, Bpaf)]
enum Command {
    /// Start an interactive Python REPL (default)
    #[cfg_attr(feature = "interpreter", bpaf(command))]
    #[cfg_attr(not(feature = "interpreter"), bpaf(command, hide))]
    Repl {
        #[bpaf(external(level_arg), fallback(Level::Full))]
        level: Level,
        /// Optional Python file to execute before the REPL starts
        #[bpaf(positional("FILE"))]
        file: Option<PathBuf>,
    },
    /// Run a Python script
    #[bpaf(command)]
    Run {
        #[bpaf(external(level_arg), fallback(Level::Full))]
        level: Level,
        #[bpaf(external(backend_arg))]
        backend: Option<String>,
        /// Python script to run
        #[bpaf(positional("FILE"))]
        file: PathBuf,
    },
    /// Check the types of a Python file without running it
    #[bpaf(command)]
    Check {
        #[bpaf(external(level_arg), fallback(Level::Full))]
        level: Level,
        #[bpaf(external(backend_arg))]
        backend: Option<String>,
        /// Python file to check
        #[bpaf(positional("FILE"))]
        file: PathBuf,
    },
    /// Run doctests from the specified Python files
    #[bpaf(command)]
    Test {
        /// Show all test attempts, not just failures
        #[bpaf(short, long)]
        verbose: bool,
        #[bpaf(external(level_arg), fallback(Level::Full))]
        level: Level,
        #[bpaf(external(backend_arg))]
        backend: Option<String>,
        /// Python files to run doctests from
        #[bpaf(
            positional("FILE"),
            some("expected `FILE`, pass `--help` for usage information")
        )]
        files: Vec<PathBuf>,
    },
    /// Format Python files (reads stdin if no path is given)
    #[bpaf(command)]
    Format {
        /// Check if the files are formatted without changing them
        #[bpaf(long)]
        check: bool,
        /// Files or directories to format (directories are searched recursively)
        #[bpaf(positional("PATH"), many)]
        paths: Vec<PathBuf>,
    },
    /// Show help information
    #[bpaf(command)]
    Help {
        /// Command to show the help of
        #[bpaf(positional("COMMAND"), optional)]
        command: Option<String>,
    },
}

/// The backend that `name`, from [`backend_arg`], names.
fn backend_of(name: Option<&str>) -> Result<Backend, SpythonError> {
    let Some(name) = name else {
        return Ok(Backend::DEFAULT);
    };
    match name {
        #[cfg(feature = "interpreter")]
        "rustpython" => Ok(Backend::RustPython),
        #[cfg(not(feature = "interpreter"))]
        "rustpython" => Err(SpythonError::Other(
            "this spython has no rustpython backend, which the feature `interpreter` of cargo adds"
                .into(),
        )),
        "wasmgc" => Ok(Backend::WasmGc),
        _ => Err(SpythonError::Other(
            format!("invalid backend {name}: must be rustpython or wasmgc").into(),
        )),
    }
}

/// The parser, with the two shorthands the students use most as alternatives
/// to a named subcommand: a leading `FILE` is a `run`, and bare options with
/// no file are a `repl`, when the binary has one. The `optional` only puts
/// brackets around the usage, since the bare options already take an empty
/// command line.
fn cli() -> bpaf::OptionParser<Option<Command>> {
    let level = level_arg().fallback(Level::Full);
    let backend = backend_arg();
    let file = bpaf::positional::<PathBuf>("FILE");
    let file_as_run = bpaf::construct!(Command::Run {
        level,
        backend,
        file
    });

    #[cfg(feature = "interpreter")]
    let command = {
        let level = level_arg().fallback(Level::Full);
        let file = bpaf::pure(None);
        let options_as_repl = bpaf::construct!(Command::Repl { level, file });
        bpaf::construct!([command(), file_as_run, options_as_repl]).optional()
    };
    #[cfg(not(feature = "interpreter"))]
    let command = bpaf::construct!([command(), file_as_run]).optional();
    bpaf::construct!(command)
        .to_options()
        .version(engine::version_short().as_str())
        .descr("A student version of Python with type checking and teaching levels")
        .footer("Levels: 0=functions, 1=selection, 2=user types, 3=repetition, 4=classes, 5=full")
}

/// The name of each [`Command`] but `run`, whose line has no arguments of a
/// program.
const COMMANDS: [&str; 5] = ["repl", "check", "test", "format", "help"];

/// Returns `true` if `option` of the command line takes the next argument as
/// its value, `false` otherwise.
fn takes_a_value(option: &str) -> bool {
    match option.strip_prefix("--") {
        Some(long) => long == LEVEL.1 || long == BACKEND,
        None => option.strip_prefix('-') == Some(LEVEL.0.to_string().as_str()),
    }
}

/// Splits the command line of a run at its file, and returns the part up to
/// the file and the arguments of the program. Every argument after the file
/// goes to the program, also one that starts with `-`, as in CPython. The
/// parser would find an option anywhere in the line, so the cut comes
/// before it. A line of another command, or with no file, stays whole.
fn split_at_the_file(mut args: Vec<OsString>) -> (Vec<OsString>, Vec<OsString>) {
    let first = args.first().and_then(|arg| arg.to_str());
    if first.is_some_and(|arg| COMMANDS.contains(&arg)) {
        return (args, Vec::new());
    }
    let mut i = usize::from(first == Some("run"));
    let file = loop {
        match args.get(i).map(|arg| arg.to_str()) {
            None => return (args, Vec::new()),
            Some(Some("--")) => break i + 1,
            Some(Some(option)) if takes_a_value(option) => i += 2,
            Some(Some(option)) if option.starts_with('-') => i += 1,
            Some(_) => break i,
        }
    };
    let program = args.split_off((file + 1).min(args.len()));
    (args, program)
}

/// Print what `parser` answers to `args`, which ask it for its help.
fn show_help<T>(parser: bpaf::OptionParser<T>, args: &[&str]) -> ExitCode {
    let Err(err) = parser.run_inner(bpaf::Args::from(args).set_name("spython")) else {
        return ExitCode::SUCCESS;
    };
    err.print_message(80);
    if err.exit_code() == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// std ignores SIGPIPE before main, which turns a closed pipe into a panic.
#[cfg(unix)]
fn die_on_a_closed_pipe() {
    // SAFETY: SIG_DFL is no handler, so nothing of ours runs at signal time.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
}

#[cfg(not(unix))]
fn die_on_a_closed_pipe() {}

#[cfg(feature = "interpreter")]
fn run_repl(file: Option<&Path>, level: Level) -> Result<(), SpythonError> {
    interactive::run(file, level, config::load().theme)
}

#[cfg(not(feature = "interpreter"))]
fn run_repl(_: Option<&Path>, _: Level) -> Result<(), SpythonError> {
    Err(SpythonError::Other(
        "this spython has no REPL, which the feature `interpreter` of cargo adds".into(),
    ))
}

/// Runs the command in a thread, whose stack does not depend on the shell
/// or on the platform.
fn main() -> ExitCode {
    let run = std::thread::Builder::new()
        .name("main".to_owned())
        .stack_size(engine::depth::STACK_SIZE)
        .spawn(run_command)
        .expect("a thread for the command");
    // The panic handler has told of a panic.
    run.join().unwrap_or(ExitCode::from(101))
}

/// Makes a panic end the program with 101 after its report. The release
/// build aborts on a panic, which gives the code of a signal.
fn add_panic_handler() {
    engine::panic::add_handler();
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        report(info);
        std::process::exit(101);
    }));
}

fn run_command() -> ExitCode {
    die_on_a_closed_pipe();
    add_panic_handler();

    let (args, program_args) = split_at_the_file(std::env::args_os().skip(1).collect());

    // Hidden flag for testing the panic handler
    if args.iter().any(|a| a == "--test-panic") {
        panic!("test panic");
    }

    // The name of the executable ends in .exe on Windows.
    let command = match cli().run_inner(bpaf::Args::from(args.as_slice()).set_name("spython")) {
        Ok(cmd) => cmd,
        Err(err) => {
            err.print_message(80);
            return if err.exit_code() == 0 {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            };
        }
    };

    #[cfg(feature = "interpreter")]
    let command = command.unwrap_or(Command::Repl {
        level: Level::Full,
        file: None,
    });
    #[cfg(not(feature = "interpreter"))]
    let command = command.unwrap_or(Command::Help { command: None });

    let result = match command {
        Command::Help { command: None } => return show_help(cli(), &["--help"]),
        // The commands alone, without the shorthands, so that a name that is
        // not a command lists the commands and does not run as a file.
        Command::Help {
            command: Some(name),
        } => return show_help(crate::command().to_options(), &[&name, "--help"]),
        Command::Repl { file, level } => run_repl(file.as_deref(), level),
        Command::Run {
            file,
            level,
            backend,
        } => backend_of(backend.as_deref()).and_then(|backend| match backend {
            #[cfg(feature = "interpreter")]
            Backend::RustPython if !program_args.is_empty() => Err(SpythonError::Other(
                "the rustpython backend passes no arguments to the program; use --backend wasmgc"
                    .into(),
            )),
            #[cfg(feature = "interpreter")]
            Backend::RustPython => run::run_main(&file, level),
            Backend::WasmGc => wasmgc::run(&file, level, &program_args),
        }),
        Command::Check {
            file,
            level,
            backend,
        } => backend_of(backend.as_deref())
            .and_then(|backend| check::check_file(&file, level, backend))
            .map(|checked| checked.show(color_stderr())),
        Command::Format { check, paths } => format::run(check, &paths),
        Command::Test {
            files,
            verbose,
            level,
            backend,
        } => backend_of(backend.as_deref()).and_then(|backend| match backend {
            #[cfg(feature = "interpreter")]
            Backend::RustPython => run::run_test(&files, level, verbose),
            Backend::WasmGc => wasmgc::test(&files, level, verbose),
        }),
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            show_error(&e);
            match e {
                SpythonError::ProgramFailed(code) => ExitCode::from(code.get()),
                _ => ExitCode::FAILURE,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The name of the command of `args`, a line that the parser takes.
    fn command_of(args: &[&str]) -> &'static str {
        let command = cli().run_inner(args).expect("a line that the parser takes");
        // A new command goes to `COMMANDS` too.
        match command.expect("a command") {
            Command::Repl { .. } => "repl",
            Command::Run { .. } => "run",
            Command::Check { .. } => "check",
            Command::Format { .. } => "format",
            Command::Test { .. } => "test",
            Command::Help { .. } => "help",
        }
    }

    #[test]
    fn the_parser_has_each_name_of_commands() {
        for name in COMMANDS {
            let args = [name, "main.py"];
            assert_eq!(command_of(&args), name);
        }
    }

    #[test]
    fn a_line_is_cut_after_the_file_and_not_after_a_value() {
        let cut = |line: &str| {
            let args = line.split(' ').map(OsString::from).collect();
            let (_, program) = split_at_the_file(args);
            program.join(" ".as_ref())
        };
        assert_eq!(
            cut("-l 2 --level 3 --backend wasmgc a.py -l b.py"),
            "-l b.py"
        );
        assert_eq!(cut("run --level=3 a.py b.py"), "b.py");
        assert_eq!(cut("check a.py b.py"), "");
    }
}
