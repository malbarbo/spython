//! The compiler from the Python of spython to a WasmGC module.
//!
//! `lower` turns the syntax tree and the types of the checker into the IR
//! of `ir`, and `emit` turns the IR into wasm. The layout keeps these rules:
//!
//! - `lower` never uses `wasm_encoder`, and `emit` never uses ruff or ty.
//!   The IR is all that goes from one to the other.
//! - `emit` makes up no message of an exception and no line of a
//!   traceback. They come in the IR or from `cpython`, except the messages
//!   of the limits of a representation, as the range of an `int` and the
//!   lack of a `complex` for `**` on `float`.
//! - `lower` turns a construct into nodes that the IR already has whenever
//!   it can, as `x += 1` becomes an assignment of a sum, so `emit` grows only
//!   with a new kind of node.
//! - `spread` changes the IR between the two, where a change needs the
//!   whole program, as which functions give a new tuple.
//! - Every file opens with a `//!` that says what it holds.

mod cpython;
mod emit;
mod int_value;
mod ir;
mod live;
mod lower;
mod spread;
mod trap;

use ruff_db::files::File;
use ruff_text_size::{TextRange, TextSize};
use ty_python_semantic::Db;
use wasmparser::{BinaryReaderError, Validator, WasmFeatures};

/// The text of `file` of the prelude, as `int.py`.
fn prelude_file(file: &str) -> Option<&'static str> {
    let (_, source) = ::prelude::FILES.iter().find(|(name, _)| *name == file)?;
    Some(source)
}

/// The statements of the module `file` of the prelude, as `int.py`.
#[cfg(test)]
fn prelude_body(file: &str) -> ruff_python_ast::Suite {
    let source = prelude_file(file).expect("the module in the prelude");
    ruff_python_parser::parse_module(source)
        .expect("a prelude that parses")
        .into_syntax()
        .body
}

/// The path of `file` of the prelude in an error, as
/// `__spython_prelude__/int.py`.
fn prelude_path(file: &str) -> String {
    format!("{}/{file}", ::prelude::PACKAGE)
}

/// The text of `path`, the path of a module of the prelude in an error,
/// and `None` for the path of another file.
fn prelude_source(path: &str) -> Option<&'static str> {
    prelude_file(path.strip_prefix(::prelude::PACKAGE)?.strip_prefix('/')?)
}

/// The directory of the standard library of CPython 3.13 on Linux, with
/// the `/` at the end, where the Debian package puts it: the frames of the
/// modules that the compiler copies name their files in it.
pub const CPYTHON_LIBRARY: &str = cpython::lib_path!("");

/// The script that runs a compiled module in deno, `runner/wasi.ts`, with
/// the path of the module, then the arguments of the program, the first
/// one the path of its source. A trap of V8 writes a line that
/// [`Module::trap_traceback`] reads to a file with the path of the module
/// and `.trap` at its end.
pub const RUNNER: &str = include_str!("../runner/wasi.ts");

/// Why a program did not compile.
#[derive(Debug)]
pub enum Error {
    /// The program uses something the compiler does not cover yet.
    Unsupported(Unsupported),
    /// The compiler made an invalid module, which is a bug in the compiler.
    Invalid(BinaryReaderError),
}

impl Error {
    /// The error, with `path` as the path of its file when it has none.
    fn in_file(mut self, path: &str) -> Self {
        if let Error::Unsupported(error) = &mut self
            && error.path.is_empty()
        {
            path.clone_into(&mut error.path);
        }
        self
    }

    /// The error, with the text of its file when the file is ours, and the
    /// range in that text. `program_in_library` says whether the files of the
    /// program are the ones in the directory of the library of CPython.
    fn with_source(mut self, program_in_library: bool) -> Self {
        let Error::Unsupported(error) = &mut self else {
            return self;
        };
        error.source = prelude_source(&error.path);
        let library = (error.path.strip_prefix(CPYTHON_LIBRARY))
            .filter(|_| !program_in_library)
            .and_then(library::module);
        if let Some(module) = library {
            let place = |offset| module.typed.source_offset(offset);
            error.range = TextRange::new(place(error.range.start()), place(error.range.end()));
            error.source = Some(module.source);
        }
        self
    }
}

/// The start of the text that says that the compiler does not support
/// something, before the name of the thing.
pub const NOT_SUPPORTED: &str = "the wasmgc backend does not support ";

/// Something in the program that the compiler does not cover yet.
#[derive(Debug)]
pub struct Unsupported {
    /// The path of the file of `range`, as a traceback names it, or the
    /// path of a module of the prelude. It is empty until the error leaves
    /// the lowering of the file.
    pub path: String,
    /// The text of the file, when it is a module of the prelude or of the
    /// library of CPython, and `None` for a file of the program.
    pub source: Option<&'static str>,
    /// The code that asks for it.
    pub range: TextRange,
    pub what: String,
    /// Whether `range` is in a module of the prelude, which the lowering
    /// replaces with the expression of the program that asked for it.
    in_prelude: bool,
}

/// A compiled program.
pub struct Module {
    /// The module, a WASI command whose `_start` runs the program.
    pub bytes: Vec<u8>,
    map: emit::CodeMap,
    sites: Vec<ir::SiteFrame>,
}

/// The choices of a compile.
#[derive(Debug, Clone, Copy)]
pub struct Options {
    /// Whether a call of a function with `*args` calls a copy of the
    /// function for the reps of its arguments.
    pub copy_varargs: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options { copy_varargs: true }
    }
}

/// The main file of a program.
#[derive(Debug, Clone, Copy)]
pub struct MainFile<'a> {
    pub file: File,
    /// The path that a traceback shows for the file.
    pub path: &'a str,
    /// The directory of the file, absolute and without symbolic links,
    /// where CPython looks for the modules of the program.
    pub dir: &'a str,
}

/// The module of the program of `main`, which the checker has accepted.
pub fn compile(db: &dyn Db, main: MainFile, options: Options) -> Result<Module, Error> {
    module(lower::lower(db, main, None, options)?)
}

/// A docstring of a file that has doctests. The checker of spython writes
/// the file with a function for each docstring, whose body is the code of
/// the examples.
pub struct Docstring {
    /// Where the `def` or the `class` of the docstring starts. `None` for the
    /// docstring of the module.
    pub definition: Option<TextSize>,
    /// The name of what the docstring belongs to, as the report of the
    /// tests shows it.
    pub owner: String,
    /// The name of the function that has the code of the examples.
    pub function: String,
    pub examples: Vec<Example>,
}

/// An example of a docstring, as the runner of spython reads it.
pub struct Example {
    /// The line of the file where the code of the example starts, from 1.
    /// The code goes up to the line of the next example of the docstring.
    pub line: usize,
    /// The code, which ends in a `\n`.
    pub source: String,
    /// The output that the example expects, which is empty or ends in a
    /// `\n`.
    pub want: String,
    /// The last lines of the traceback that the example expects, when it
    /// expects one.
    pub exc_msg: Option<String>,
}

/// The module that runs the doctests of the program of `main`, as the
/// `test` command of spython runs them. The file has a function for each of
/// `docstrings`. `copies` holds the variables of the module where the file
/// copies a name of the module for the examples. With `verbose`, the report
/// has the examples that pass too.
pub fn compile_tests(
    db: &dyn Db,
    main: MainFile,
    docstrings: &[Docstring],
    copies: &[String],
    verbose: bool,
    options: Options,
) -> Result<Module, Error> {
    module(lower::lower(
        db,
        main,
        Some(lower::TestInput {
            docstrings,
            copies,
            verbose,
        }),
        options,
    )?)
}

fn module(mut program: ir::Program) -> Result<Module, Error> {
    spread::spread(&mut program);
    spread::unpack(&mut program);
    live::live(&mut program);
    let (bytes, map) = emit::emit(&program);
    validate(&bytes).map_err(Error::Invalid)?;
    Ok(Module {
        bytes,
        map,
        sites: program.sites,
    })
}

/// Returns `Ok` if `bytes` is a valid module for the features the compiler
/// uses, and the reason it is not otherwise.
fn validate(bytes: &[u8]) -> Result<(), BinaryReaderError> {
    let features = WasmFeatures::default()
        | WasmFeatures::GC
        | WasmFeatures::FUNCTION_REFERENCES
        | WasmFeatures::EXCEPTIONS;
    Validator::new_with_features(features).validate_all(bytes)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{CPYTHON_LIBRARY, Error, Unsupported, prelude_path, prelude_source};
    use ruff_text_size::{TextRange, TextSize};

    #[test]
    fn an_error_in_the_library_has_the_place_in_the_file_of_cpython() {
        let module = library::module("colorsys.py").expect("colorsys in the library");
        let name = "hls_to_rgb(h, l, s)";
        let at = |text: &str, name: &str| {
            let start = text.find(name).expect("the def of the function");
            TextSize::try_from(start).expect("a small file")
        };
        let start = at(module.typed.text(), "hls_to_rgb(h: float");
        let error = |program_in_library| {
            let error = Error::Unsupported(Unsupported {
                path: format!("{CPYTHON_LIBRARY}colorsys.py"),
                source: None,
                range: TextRange::empty(start),
                what: String::new(),
                in_prelude: false,
            });
            match error.with_source(program_in_library) {
                Error::Unsupported(error) => error,
                Error::Invalid(error) => panic!("{error}"),
            }
        };
        assert_eq!(error(false).source, Some(module.source));
        assert_eq!(error(false).range.start(), at(module.source, name));
        assert_ne!(error(false).range.start(), start);
        assert_eq!(error(true).source, None);
        assert_eq!(error(true).range.start(), start);
    }

    #[test]
    fn the_path_of_a_module_of_the_prelude_gives_its_text() {
        assert_eq!(prelude_path("dict.py"), "__spython_prelude__/dict.py");
        let dict = prelude_source(&prelude_path("dict.py")).expect("the text of dict.py");
        assert!(dict.contains("class Dict"));
        assert!(prelude_source("dict.py").is_none());
        assert!(prelude_source("__spython_prelude__/absent.py").is_none());
        assert!(prelude_source("lib/__spython_prelude__/dict.py").is_none());
    }
}
