//! The type checker: the ty project spython builds around a file or a source
//! string, the checks it runs over it, and the printing of what it found.

use std::collections::HashSet;
use std::panic::RefUnwindSafe;

use ruff_db::Db as SourceDb;
use ruff_db::diagnostic::{Diagnostic, DisplayDiagnosticConfig, Severity};
use ruff_db::files::{File, system_path_to_file};
use ruff_db::parsed::parsed_module;
use ruff_db::system::{InMemorySystem, MemoryFileSystem, System, SystemPath, SystemPathBuf};
use ruff_python_ast::Stmt;
use ruff_python_ast::name::Name;
use ruff_python_ast::statement_visitor::{StatementVisitor, walk_stmt};
use ruff_ranged_value::RangedValue;
use ruff_text_size::TextSize;
use ty_module_resolver::{
    FallibleStrategy, ImportingFile, ModuleName, SearchPathSettings, resolve_module,
};
use ty_project::metadata::Options;
use ty_project::metadata::options::{EnvironmentOptions, Rules};
use ty_project::metadata::python_version::SupportedPythonVersion;
use ty_project::{Db, ProjectDatabase, ProjectMetadata};
use ty_python_core::{global_scope, place_table};
use ty_python_semantic::Db as _;
use ty_python_semantic::lint::Level as TyLevel;

use crate::depth::deep_expressions;
use crate::doctests::DoctestPlaces;
use crate::{Backend, Level, checker, doctests, spython_lib};

/// The check of an input of the REPL.
#[cfg(feature = "interpreter")]
mod repl;
#[cfg(feature = "interpreter")]
pub(crate) use repl::{ReplProject, infer_expression_type, type_check_repl_input};

/// What only a check over the file system needs, which the page never runs.
#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
pub use native::{check_and_show, check_file, import_dir};

/// The directory of [`USER_FILE`], which no search path includes. The code
/// in the REPL and on the page is not a module at run time, so no import
/// may find it, and the directory holds nothing else an import could find.
const SOURCE_DIR: &str = "/source";
pub(crate) const USER_FILE: &str = "/source/user.py";
/// Where the modules a session started from go. A root of their own, so no
/// file the student wrote can land on [`USER_FILE`] and quietly replace the
/// code being checked.
pub(crate) const MODULE_ROOT: &str = "/modules";
/// Where the spython library goes. It is an extra path, and the parent
/// directory is on no search path, so `import _spython_lib` finds nothing.
const LIB_PARENT: &str = "/";
/// Errors returned when type checking finds problems in source code.
pub struct TypeErrors {
    pub db: ProjectDatabase,
    /// The file that holds the checked source.
    pub file: File,
    pub diagnostics: Vec<Diagnostic>,
}

/// A program that passed the check, with the database that checked it.
pub struct Checked {
    pub db: ProjectDatabase,
    /// The file of the program in `db`.
    pub file: File,
    /// What the check found, which does not stop the program.
    pub warnings: Vec<Diagnostic>,
    /// The doctests of the file, when it has an example.
    doctests: Option<DoctestProgram>,
}

impl Checked {
    /// The program `file` of `db`, for which [`check_files`] gave
    /// `diagnostics` and `doctests`, or its errors.
    fn new(
        db: ProjectDatabase,
        file: File,
        (diagnostics, doctests): (Vec<Diagnostic>, Option<DoctestProgram>),
    ) -> Result<Self, Box<TypeErrors>> {
        if has_errors(&diagnostics) {
            return Err(Box::new(TypeErrors {
                db,
                file,
                diagnostics,
            }));
        }
        Ok(Checked {
            db,
            file,
            warnings: diagnostics,
            doctests,
        })
    }

    /// The doctests of the file as a program, which has no docstring when
    /// the file has no example.
    pub fn into_doctests(self) -> DoctestProgram {
        self.doctests.unwrap_or_else(|| DoctestProgram {
            db: self.db,
            file: self.file,
            docstrings: Vec::new(),
            copies: Vec::new(),
            places: DoctestPlaces::of_the_file(),
        })
    }

    /// Print the warnings, and nothing when there is none.
    pub fn show(&self, use_color: bool) {
        print_type_errors(&self.db, &self.warnings, use_color);
    }
}

/// Returns `true` if one of `diagnostics` is an error, `false` otherwise.
fn has_errors(diagnostics: &[Diagnostic]) -> bool {
    (diagnostics.iter()).any(|diagnostic| diagnostic.severity() == Severity::Error)
}

/// A project rooted at `cwd`, over `system`, with spython's rules applied.
///
/// Promotes a few ty rules from `Ignore`/`Warn` to `Error` for the teaching
/// context: `possibly-unresolved-reference` (variable assigned only in some
/// branches) and `division-by-zero` (literal `/ 0`, `% 0`, etc.).
///
/// `roots` are the directories that hold the student's own modules, in the
/// order the interpreter looks in them. `extra_paths` come before them, and
/// hold the embedded spython library so `from spython import ...` resolves.
/// After them comes the standard library and nothing else.
pub fn project_database<S>(
    cwd: SystemPathBuf,
    roots: Vec<SystemPathBuf>,
    extra_paths: Vec<SystemPathBuf>,
    system: S,
) -> Result<ProjectDatabase, String>
where
    S: System + 'static + Send + Sync + RefUnwindSafe,
{
    let mut metadata = ProjectMetadata::new(Name::new("spython"), cwd);
    let rules = Rules::from_iter([
        (
            RangedValue::cli("possibly-unresolved-reference".to_string()),
            RangedValue::cli(TyLevel::Error),
        ),
        (
            RangedValue::cli("division-by-zero".to_string()),
            RangedValue::cli(TyLevel::Error),
        ),
    ]);
    let environment = EnvironmentOptions {
        // An annotation may name a class defined later, as in 3.14, since no
        // backend evaluates it. Without a version, ty takes the one of
        // whatever Python it finds on the machine.
        python_version: Some(RangedValue::cli(SupportedPythonVersion::Py314)),
        ..EnvironmentOptions::default()
    };
    metadata.set_override_options(Options {
        rules: Some(rules),
        environment: Some(environment),
        ..Options::default()
    });
    // ty looks for a Python installation on the machine and fails when
    // `VIRTUAL_ENV` names one that is not there. The search paths below
    // replace whatever it found, so a failure there does not matter.
    let mut db = ProjectDatabase::use_defaults(metadata, system);
    // Left to itself, ty also looks in `src` and `python` and in the
    // site-packages of the installation, where no backend looks.
    let search_paths = SearchPathSettings {
        extra_paths,
        src_roots: roots,
        ..SearchPathSettings::empty()
    }
    .to_search_paths(
        SourceDb::system(&db),
        SourceDb::vendored(&db),
        &FallibleStrategy,
    )
    .map_err(|err| err.to_string())?;
    let mut settings = db.project().program_settings(&db).clone();
    settings.search_paths = search_paths;
    // `name = "a"` in a class body declares `name: str`, so a subclass is
    // checked against it as against an annotation.
    settings.literal_declarations = true;
    db.project().update_program(&mut db, settings);
    Ok(db)
}

/// A project over an in-memory filesystem holding `source` as [`USER_FILE`],
/// the spython library, and `modules`.
///
/// `modules` are the first-party files the source imports, each a path
/// relative to the directory the source came from and its text. Nothing on
/// the real filesystem is reachable from here, so `import helpers` only
/// resolves if `helpers.py` is among them. They go under a root of their
/// own, out of reach of the source's own path, and are not included, so the
/// checker reads them to resolve names and reports nothing about them.
fn in_memory_project(
    source: &str,
    modules: &[(String, String)],
    backend: Backend,
) -> (ProjectDatabase, File) {
    in_memory_project_at(SystemPath::new(USER_FILE), source, modules, backend)
}

/// The files that give the module `name`, from the directory of the program.
/// A directory with neither is a namespace package, which loses to a module
/// of the library, as in CPython.
pub(crate) fn module_files(name: &str) -> [String; 2] {
    [format!("{name}/__init__.py"), format!("{name}.py")]
}

/// The [`in_memory_project`] that holds `source` at `file_path`. A path under
/// [`MODULE_ROOT`] makes `source` one of the modules, so its imports resolve
/// as they do for the file it stands for, the relative ones included. The
/// library has the modules of `backend`.
pub(crate) fn in_memory_project_at(
    file_path: &SystemPath,
    source: &str,
    modules: &[(String, String)],
    backend: Backend,
) -> (ProjectDatabase, File) {
    let cwd = SystemPathBuf::from(SOURCE_DIR);
    let system = InMemorySystem::from_memory_fs(MemoryFileSystem::with_current_directory(&cwd));
    system
        .fs()
        .write_file_all(file_path, source)
        .expect("writing to in-memory filesystem should never fail");
    for (path, module_source) in modules {
        // `write_file_all`, not `write_file`: a module under a package needs
        // its directory to exist first.
        system
            .fs()
            .write_file_all(
                SystemPathBuf::from(format!("{MODULE_ROOT}/{path}")),
                module_source,
            )
            .expect("writing to in-memory filesystem should never fail");
    }
    let checked = file_path.strip_prefix(MODULE_ROOT).ok();
    // `SystemPath` compares by component: a path has `\` on Windows.
    let beside = |name: &str| {
        (module_files(name).iter()).any(|file| {
            let file = SystemPath::new(file);
            checked == Some(file) || (modules.iter()).any(|(path, _)| SystemPath::new(path) == file)
        })
    };
    let lib_root = SystemPath::new(LIB_PARENT).join(spython_lib::LIB_DIR);
    let library = spython_lib::modules(backend, beside);
    spython_lib::write_library(system.fs(), &lib_root, &library);

    let mut roots = Vec::new();
    if !modules.is_empty() || file_path.starts_with(MODULE_ROOT) {
        roots.push(SystemPathBuf::from(MODULE_ROOT));
    }
    let mut db = project_database(cwd, roots, vec![lib_root], system)
        .expect("building ProjectDatabase with in-memory system should never fail");

    let user_file = system_path_to_file(&db, file_path)
        .expect("the source should be resolvable after writing it to the in-memory filesystem");

    db.project()
        .set_included_paths(&mut db, vec![file_path.to_path_buf()]);
    (db, user_file)
}

/// Type-check `source`, a program of `backend`, entirely in memory (no OS
/// filesystem access).
///
/// Used by the WASM shim, which has one file and nothing to import, and by
/// the tests of the compiler.
pub fn check_source(
    source: &str,
    level: Level,
    backend: Backend,
) -> Result<Checked, Box<TypeErrors>> {
    let (db, file) = in_memory_project(source, &[], backend);
    let found = check_files(&db, file, SystemPath::new(SOURCE_DIR), level, None, backend);
    Checked::new(db, file, found)
}

/// What the checks find in the files of `db` that the student wrote, and the
/// doctests of `main`, one of them. The imports resolve from `root`.
/// `repl_input` is where the REPL input starts in `main`, and `None` for a
/// file.
fn check_files(
    db: &ProjectDatabase,
    main: File,
    root: &SystemPath,
    level: Level,
    repl_input: Option<TextSize>,
    backend: Backend,
) -> (Vec<Diagnostic>, Option<DoctestProgram>) {
    let mut diagnostics = match run_checks(db, level, repl_input, backend) {
        Ok(diagnostics) => diagnostics,
        Err(deep) => return (deep, None),
    };
    // Doctests are code too, so validate the prompts and type-check the
    // snippets.
    // Skip in REPL context, where incremental input doesn't have docstrings.
    let mut doctests = None;
    if repl_input.is_none() {
        for file in user_files(db) {
            let (found, program) = check_file_doctests(db, file, root, level, backend);
            diagnostics.extend(found);
            if file == main {
                doctests = program;
            }
        }
    }
    checker::drop_dynamic_types_beside_errors(&mut diagnostics);
    (diagnostics, doctests)
}

/// What ty finds in `db`, with the notes spython adds to its errors.
pub(crate) fn type_check(db: &ProjectDatabase) -> Vec<Diagnostic> {
    let mut diagnostics = db.check();
    checker::explain_errors(db, &mut diagnostics);
    diagnostics
}

/// What the annotation checker and ty find in `db`, or the errors of the
/// expressions that are too deep for them and for any later pass.
fn run_checks(
    db: &ProjectDatabase,
    level: Level,
    repl_input: Option<TextSize>,
    backend: Backend,
) -> Result<Vec<Diagnostic>, Vec<Diagnostic>> {
    let deep = deep_expressions(db, &user_files(db), level);
    if !deep.is_empty() {
        return Err(deep);
    }
    let mut diagnostics = annotation_check(db, level, repl_input, backend);
    diagnostics.extend(type_check(db));
    Ok(diagnostics)
}

/// Run the annotation checker on all files registered in `db`.
pub fn annotation_check(
    db: &ProjectDatabase,
    level: Level,
    repl_input: Option<TextSize>,
    backend: Backend,
) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    for file in user_files(db) {
        diagnostics.extend(checker::check_file_annotations(
            db, file, level, repl_input, backend,
        ));
    }
    diagnostics
}

/// The files of `db` that the student wrote, sorted by path. The embedded
/// spython library is not one of them. The set these files come from is
/// backed by hashes, whose order is not the same from one platform to the
/// next, and the diagnostics follow that order into the snapshot tests.
fn user_files(db: &ProjectDatabase) -> Vec<File> {
    let mut files: Vec<File> = (db.project().files(db).into_iter())
        .filter(|f| {
            !f.path(db)
                .as_system_path()
                .is_some_and(spython_lib::is_lib_path)
        })
        .collect();
    files.sort_by_key(|f| f.path(db).as_str().to_owned());
    files
}

/// The files among `files` that a file in `root` can name, keyed by their
/// path relative to `root`. [`in_memory_project`] takes its modules in that
/// form.
///
/// An in-memory check cannot reach the real directory, so what the source
/// imports has to travel as text. A file outside `root` is left out: there
/// is no relative name that would reach it, so writing it would not help the
/// resolver either. Sorted, because `files` often comes from a `HashSet`.
pub fn modules_beside(
    db: &ProjectDatabase,
    root: &SystemPath,
    files: impl IntoIterator<Item = File>,
) -> Vec<(String, String)> {
    let mut modules: Vec<(String, String)> = files
        .into_iter()
        .filter_map(|f| {
            let relative = relative_path(db, f, root)?;
            let source = ruff_db::source::source_text(db, f);
            Some((relative, source.to_string()))
        })
        .collect();
    modules.sort();
    modules
}

/// The path of `file` relative to `root`, or `None` when `file` is not
/// under `root`.
fn relative_path(db: &ProjectDatabase, file: File, root: &SystemPath) -> Option<String> {
    let path = file.path(db).as_system_path()?;
    Some(path.strip_prefix(root).ok()?.as_str().to_owned())
}

/// Type-check and format-check doctests inside a file's docstrings.
///
/// Returns diagnostics for:
/// * malformed lines (`>>>x`, `...x`, a line to the left of its `>>>`) and
///   doctests inside a function, which never run. The check always reports these;
/// * annotation rules / level restrictions / ty type errors found inside the
///   doctest snippets, remapped to the original docstring locations.
///
/// Doctest diagnostics complement the ordinary file-level check; callers
/// should append this to their existing diagnostic list. The check returns
/// too the doctests as a program, when the file has an example.
///
/// `root` is the directory of the main file, which the imports of every file
/// resolve from.
pub fn check_file_doctests(
    db: &ProjectDatabase,
    file: File,
    root: &SystemPath,
    level: Level,
    backend: Backend,
) -> (Vec<Diagnostic>, Option<DoctestProgram>) {
    let parsed = parsed_module(db, db.program_file(file).python_file(db));
    let module = parsed.load(db);
    let source = ruff_db::source::source_text(db, file);
    let source_str = source.as_str();

    let extraction = doctests::extract_doctests(module.syntax(), source_str);

    let mut diagnostics: Vec<Diagnostic> = (extraction.problems.iter())
        .map(|problem| doctests::problem_diagnostic(file, level, problem))
        .collect();

    if extraction.snippets.is_empty() {
        return (diagnostics, None);
    }

    let (scratch, syn_file, syn_map) =
        synthetic_project(db, file, root, &extraction.snippets, backend);

    let raw = run_checks(&scratch, level, None, backend).unwrap_or_else(|deep| deep);

    let remapped = doctests::remap_diagnostics(raw, syn_file, file, &extraction.snippets, &syn_map);
    diagnostics.extend(remapped);
    let program = doctest_program(scratch, syn_file, extraction.snippets, syn_map);
    (diagnostics, Some(program))
}

/// The project of the synthetic source of `file`, which has the examples of
/// each of `snippets` as the body of a function, as
/// [`doctests::build_synthetic_source`] writes it. Returns the project, the
/// file of the synthetic source in it, and its map.
///
/// `root` is the directory of the main file, which the imports of every
/// file resolve from, and `backend` runs the doctests.
fn synthetic_project(
    db: &ProjectDatabase,
    file: File,
    root: &SystemPath,
    snippets: &[doctests::DoctestSnippet],
    backend: Backend,
) -> (ProjectDatabase, File, doctests::SyntheticMap) {
    let source = ruff_db::source::source_text(db, file);
    let module_names: HashSet<&str> = place_table(db, global_scope(db, db.program_file(file)))
        .symbols()
        .filter(|symbol| symbol.is_bound())
        .map(|symbol| symbol.name().as_str())
        .collect();
    let (syn_source, syn_map) =
        doctests::build_synthetic_source(source.as_str(), snippets, &module_names);

    // A doctest can name what the file around it imports, so the check gets
    // the file's first-party imports as the modules to resolve against --
    // the same in-memory project the REPL checks its inputs in. The doctests
    // take the place of the file, under the same path.
    let mut transitive: HashSet<File> = HashSet::new();
    collect_import_files(db, file, &mut transitive);
    transitive.remove(&file);
    let modules = modules_beside(db, root, transitive);

    let (scratch, syn_file) = match relative_path(db, file, root) {
        Some(relative) => in_memory_project_at(
            &SystemPathBuf::from(format!("{MODULE_ROOT}/{relative}")),
            &syn_source,
            &modules,
            backend,
        ),
        None => in_memory_project_at(SystemPath::new(USER_FILE), &syn_source, &modules, backend),
    };
    (scratch, syn_file, syn_map)
}

/// The doctests of a file as a program, for a compiler of the file.
pub struct DoctestProgram {
    /// The project of the synthetic source.
    pub db: ProjectDatabase,
    /// The file of the synthetic source, which has the file and then a
    /// function for each docstring.
    pub file: File,
    /// Each docstring with an example, in the order of the source.
    pub docstrings: Vec<DoctestFunction>,
    /// The variables of the module where the source copies a name of the
    /// module for the examples.
    pub copies: Vec<String>,
    /// Where the code of the synthetic source is in the file.
    pub places: DoctestPlaces,
}

/// The function of the synthetic source that has the examples of a
/// docstring.
pub struct DoctestFunction {
    /// What [`doctests::DoctestSnippet::definition`] holds.
    pub definition: Option<TextSize>,
    /// The name of what the docstring belongs to, as the report shows it.
    pub owner: String,
    /// The name of the function.
    pub name: String,
    /// Each example, with the line of the synthetic source where its code
    /// starts, from 1.
    pub examples: Vec<(usize, doctests::Example)>,
}

/// The [`DoctestProgram`] of the synthetic source in `file` of `db`, which
/// has the examples of `snippets` as [`doctests::build_synthetic_source`]
/// writes them, with `map` as its map.
fn doctest_program(
    db: ProjectDatabase,
    file: File,
    snippets: Vec<doctests::DoctestSnippet>,
    map: doctests::SyntheticMap,
) -> DoctestProgram {
    // The line, from 1, where the code of each snippet starts.
    let mut firsts = vec![0; snippets.len()];
    for (number, line) in map.lines.iter().enumerate() {
        if let doctests::SyntheticLine::SyntheticBody {
            snippet: index,
            line: 0,
            ..
        } = *line
            && let Some(first) = firsts.get_mut(index)
        {
            *first = number + 1;
        }
    }
    let docstrings = snippets
        .iter()
        .zip(firsts)
        .enumerate()
        .map(|(index, (snippet, first))| {
            let mut line = first;
            let examples = snippet
                .examples
                .iter()
                .map(|example| {
                    let start = line;
                    line += example.lines;
                    (start, example.clone())
                })
                .collect();
            DoctestFunction {
                definition: snippet.definition,
                owner: snippet.owner.clone(),
                name: doctests::synthetic_fn_name(index),
                examples,
            }
        })
        .collect();
    DoctestProgram {
        db,
        file,
        docstrings,
        copies: map.copies.clone(),
        places: DoctestPlaces::new(snippets, map),
    }
}

/// Recursively collect first-party files transitively imported by `file`.
pub fn collect_import_files(db: &ProjectDatabase, file: File, seen: &mut HashSet<File>) {
    let parsed = parsed_module(db, db.program_file(file).python_file(db));
    let module = parsed.load(db);
    visit_imports(db, file, module.suite(), seen);

    // A doctest imports from where its file does, when `spython test` runs it.
    let source = ruff_db::source::source_text(db, file);
    for snippet in doctests::extract_doctests(module.syntax(), source.as_str()).snippets {
        if let Ok(snippet) = ruff_python_parser::parse_module(&snippet.code) {
            visit_imports(db, file, snippet.suite(), seen);
        }
    }
}

/// Collect the first-party files that the imports in `body` name, with the
/// files they import, as [`collect_import_files`] does.
fn visit_imports(db: &ProjectDatabase, file: File, body: &[Stmt], seen: &mut HashSet<File>) {
    let mut imports = Imports(Vec::new());
    imports.visit_body(body);
    for stmt in imports.0 {
        match stmt {
            Stmt::Import(import) => {
                for alias in &import.names {
                    if is_library(&alias.name.id) {
                        continue;
                    }
                    if let Some(name) = ModuleName::new(alias.name.id.as_str()) {
                        visit_module(db, file, &name, seen);
                    }
                }
            }
            Stmt::ImportFrom(import_from) => {
                let module_str = import_from.module.as_deref();
                if module_str.is_some_and(is_library) {
                    continue;
                }
                if let Ok(name) = ModuleName::from_identifier_parts(
                    db,
                    importing_file(db, file),
                    module_str,
                    import_from.level,
                ) {
                    visit_module(db, file, &name, seen);
                    // `from pkg import util` can name a module as well as a
                    // name defined in `pkg`.
                    for alias in &import_from.names {
                        if let Some(child) = ModuleName::new(alias.name.id.as_str()) {
                            let mut submodule = name.clone();
                            submodule.extend(&child);
                            visit_module(db, file, &submodule, seen);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

/// The import statements of a module, including the ones inside a function
/// or a block. The interpreter runs those too.
struct Imports<'a>(Vec<&'a Stmt>);

impl<'a> StatementVisitor<'a> for Imports<'a> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        if matches!(stmt, Stmt::Import(_) | Stmt::ImportFrom(_)) {
            self.0.push(stmt);
        } else {
            walk_stmt(self, stmt);
        }
    }
}

/// Returns `true` if `module` is the spython library or one of its modules,
/// `false` otherwise. The library is not student code, but a student module
/// can still be named `spython_helpers`.
fn is_library(module: &str) -> bool {
    module == "spython" || module.starts_with("spython.")
}

/// Build the module-resolution key ty now requires for the importing file.
pub(crate) fn importing_file<'db>(db: &'db ProjectDatabase, file: File) -> ImportingFile<'db> {
    ImportingFile::ResolverFile(db.program_file(file).resolver_file(db))
}

/// Collect the files of the module `name` and of its parent packages, which
/// the interpreter runs before the module.
fn visit_module(
    db: &ProjectDatabase,
    importing: File,
    name: &ModuleName,
    seen: &mut HashSet<File>,
) {
    for name in name.ancestors() {
        if let Some(module) = resolve_module(db, importing_file(db, importing), &name)
            && module.search_path(db).is_some_and(|sp| sp.is_first_party())
            && let Some(mod_file) = module.file(db)
            && seen.insert(mod_file)
        {
            collect_import_files(db, mod_file, seen);
        }
    }
}

/// Print type errors to stderr. Pass `use_color = true` in WASM (ansi.ts renders
/// the ANSI codes), or `stderr().is_terminal()` from the CLI binary.
pub fn print_type_errors(db: &ProjectDatabase, diagnostics: &[Diagnostic], use_color: bool) {
    eprint!("{}", type_errors_text(db, diagnostics, use_color));
}

/// The text of `diagnostics`, with the count of the errors at the end, and
/// an empty one when there is none.
pub fn type_errors_text(
    db: &ProjectDatabase,
    diagnostics: &[Diagnostic],
    use_color: bool,
) -> String {
    use ruff_db::diagnostic::render::{FullRenderer, Renderer};
    use std::fmt::Write;
    if diagnostics.is_empty() {
        return String::new();
    }
    let config = DisplayDiagnosticConfig::new("spython").color(use_color);
    let n = diagnostics
        .iter()
        .filter(|d| d.severity() == Severity::Error)
        .count();
    let mut buf = format!("{}", FullRenderer::new(db, &config).display(diagnostics));
    if n > 0 {
        let s = if n == 1 { "" } else { "s" };
        let _ = writeln!(buf, "Found {n} error{s}.");
    }
    buf
}

#[cfg(test)]
mod reserved_name_tests {
    use super::*;
    use indoc::formatdoc;

    fn ids(te: &TypeErrors) -> Vec<String> {
        te.diagnostics
            .iter()
            .map(|d| d.id().as_str().to_owned())
            .collect()
    }

    #[test]
    fn the_names_the_doctests_generate_are_not_reported() {
        let source = "total = 0\n\n\ndef f(x: int) -> int:\n    \"\"\"\n    >>> total = f(1)\n    >>> total\n    2\n    \"\"\"\n    return x + 1\n";
        assert!(check_source(source, Level::Full, Backend::DEFAULT).is_ok());
    }

    #[test]
    fn a_reserved_name_in_a_doctest_is_reported() {
        let source = "total = 0\n\n\ndef f(x: int) -> int:\n    \"\"\"\n    >>> total = __spython_module_total__\n    >>> total\n    0\n    \"\"\"\n    return x + 1\n";
        let Err(te) = check_source(source, Level::Full, Backend::DEFAULT) else {
            panic!("a reserved name passed the check");
        };
        assert_eq!(ids(&te), ["reserved-name"]);
    }

    /// The mark of the stubs of the library, which lets a parameter take a
    /// value of another type, has a name that a program may not write.
    #[test]
    fn a_program_cannot_mark_a_parameter() {
        for (import, annotation, lint) in [
            ("Literal", "Literal['a', 'binds']", "invalid-assignment"),
            ("Any", "dict[str, 'binds']", "invalid-assignment"),
            ("Annotated", "Annotated[str, 'binds']", "invalid-assignment"),
            (
                "Annotated as __spython_Annotated",
                "__spython_Annotated[str, 'binds']",
                "reserved-name",
            ),
        ] {
            let source = formatdoc! {"
                from typing import {import}


                class binds:
                    pass


                def f(x: {annotation}) -> None:
                    x = 3
                    print(x)
            "};
            let Err(te) = check_source(&source, Level::Full, Backend::WasmGc) else {
                panic!("a program marked a parameter with {annotation}");
            };
            assert!(
                ids(&te).iter().any(|id| id == lint),
                "{annotation}: {:?}",
                ids(&te)
            );
        }
    }
}

#[cfg(test)]
mod display_tests {
    use super::*;
    use indoc::indoc;

    #[test]
    fn an_unpacked_dict_in_a_display_of_a_declared_type_passes_the_check() {
        let source = indoc! {"
            d: dict[str, int] = {'a': 1}
            f: dict[str | int, int] = {**d, 1: 2}
            print(f)
        "};
        assert!(check_source(source, Level::Full, Backend::DEFAULT).is_ok());
    }
}

/// Puts the files `names` of the directory of the library in the project of
/// `db`, so that a check reads them, and returns them.
#[cfg(test)]
fn include_in_project<'a>(
    db: &mut ProjectDatabase,
    names: impl Iterator<Item = &'a str>,
) -> Vec<File> {
    let root = SystemPath::new(LIB_PARENT).join(spython_lib::LIB_DIR);
    let paths: Vec<SystemPathBuf> = names.map(|name| root.join(name)).collect();
    let files = (paths.iter())
        .map(|path| system_path_to_file(db, path).expect("a file of the library"))
        .collect();
    db.project().set_included_paths(db, paths);
    files
}

#[cfg(test)]
mod library_tests {
    use super::*;
    use indoc::indoc;
    use ruff_db::source::source_text;
    use ruff_python_ast as ast;
    use ruff_python_ast::visitor::{Visitor, walk_expr, walk_parameter, walk_stmt};
    use ruff_text_size::{Ranged, TextRange};
    use std::collections::BTreeSet;

    #[test]
    fn the_checker_finds_nothing_in_the_library() {
        let (mut db, _) = in_memory_project("", &[], Backend::WasmGc);
        let files = include_in_project(&mut db, library::modules().iter().map(|m| m.path));
        let mut diagnostics = type_check(&db);
        for file in files {
            let lints =
                checker::check_file_annotations(&db, file, Level::Full, None, Backend::WasmGc);
            diagnostics.extend(lints);
        }
        let allowed = [
            // The compiler stops the program at the end of such a function.
            "invalid-implicit-return",
            // The join adds one overload, for the keywords of `**kwargs` or for
            // the one signature of typeshed.
            "single-overload",
            // The join adds imports with names of spython.
            "reserved-name",
            "unavailable-module",
            // The rules for the code that a person writes. ty infers what
            // has no annotation, and `dynamic-type` finds what it does not.
            "f-string-missing-placeholders",
            "missing-attribute-annotation",
            "missing-parameter-annotation",
            "unnecessary-pass",
        ];
        // Every other place with a diagnostic, with its line.
        let len = "invalid-argument-type";
        let mut places = BTreeSet::from([
            // The compiler raises the `TypeError` of a value without
            // `__len__`, which the library leaves to `len`.
            ("bisect.py", len, "hi = len(a)"),
            ("heapq.py", len, "size = len(iterable)"),
            // ty gives an empty list or dict no type from the attribute that
            // it goes in.
            ("graphlib.py", "dynamic-type", "self.successors = []"),
            ("graphlib.py", "dynamic-type", "self._node2info = {}"),
            // Our stub gives `Any` to the items of some lists of `heapq`, and
            // ty gives no type to `iter` as an argument.
            (
                "heapq.py",
                "dynamic-type",
                "h: list[list[__spython_Any]] = []",
            ),
            (
                "heapq.py",
                "dynamic-type",
                "for order, it in enumerate(map(iter, iterables)):",
            ),
            (
                "heapq.py",
                "dynamic-type",
                "return [] if result is sentinel else [result]",
            ),
            (
                "heapq.py",
                "dynamic-type",
                "return [elem for (elem, order) in result]",
            ),
            (
                "heapq.py",
                "dynamic-type",
                "return [elem for (k, order, elem) in result]",
            ),
            // The sentinel is an `object()`, which is no other value.
            (
                "heapq.py",
                "is-comparison",
                "return [] if result is sentinel else [result]",
            ),
        ]);
        // `s` is a `str` or the `None` of a group without a match, for which
        // the compiler raises the `TypeError` of CPython.
        let html = "html/__init__.py";
        for line in [
            "if s[0] == '#':",
            "if s[1] in 'xX':",
            "num = int(s[2:].rstrip(';'), 16)",
            "num = int(s[1:].rstrip(';'))",
            "if s[:x] in _html5:",
            "return _html5[s[:x]] + s[x:]",
        ] {
            places.extend([
                (html, "not-subscriptable", line),
                (html, "dynamic-type", line),
            ]);
        }
        places.extend([
            (html, len, "for x in range(len(s)-1, 1, -1):"),
            (html, "unsupported-operator", "return '&' + s"),
            (html, "dynamic-type", "return '&' + s"),
            // The loop above it binds the two names.
            (
                "html/entities.py",
                "possibly-unresolved-reference",
                "del name, codepoint",
            ),
        ]);
        let mut found = BTreeSet::new();
        diagnostics.retain(|diag| {
            let is = |lint| diag.id().is_lint_named(lint);
            let span = diag.primary_span().expect("a place in the library");
            let file = span.expect_ty_file();
            let source = source_text(&db, file);
            let (before, rest) = source.split_at(span.range().expect("a range").start().into());
            // A class and an `Any` of a stub, which the join names.
            let of_stub = rest.starts_with(library::RESERVED_PREFIX)
                && (is("dynamic-type") || is("invalid-class-name"));
            let start = before.rfind('\n').map_or(0, |at| at + 1);
            let line = source[start..].lines().next().unwrap_or_default().trim();
            // The import of the version in C, which the join leaves out.
            let no_c =
                line.trim_start_matches("if 0: ").starts_with("from _") && is("dynamic-type");
            if of_stub || no_c || allowed.into_iter().any(is) {
                return false;
            }
            let place = (places.iter()).find(|(path, lint, text)| {
                (file.path(&db).as_system_path()).is_some_and(|file| file.ends_with(path))
                    && is(lint)
                    && line == *text
            });
            found.extend(place);
            place.is_none()
        });
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(found, places, "a place without a diagnostic");
    }

    /// `text`, the one of a join, with `Any` in place of each type variable,
    /// and `list` in place of `MutableSequence`: a program has no other one.
    /// `Any` goes in place of `SupportsRichComparison` too: the `<` of a
    /// value of our `LT` takes a class with `__gt__` alone, as in CPython.
    fn without_type_variables(text: &str) -> String {
        #[derive(Default)]
        struct Variables {
            /// The names of the variables around the node.
            names: Vec<String>,
            /// Each range that changes, with its new text.
            edits: Vec<(TextRange, &'static str)>,
        }
        impl<'a> Visitor<'a> for Variables {
            fn visit_stmt(&mut self, stmt: &'a ast::Stmt) {
                let known = self.names.len();
                // A type that names a class gives it arguments, so the class
                // keeps its parameters.
                let params = match stmt {
                    ast::Stmt::FunctionDef(def) => {
                        let params = def.type_params.as_ref();
                        let edit = params.map(|params| (params.range(), ""));
                        self.edits.extend(edit);
                        params
                    }
                    ast::Stmt::ClassDef(def) => def.type_params.as_ref(),
                    _ => None,
                };
                let names = params.into_iter().flat_map(|params| params.iter());
                (self.names).extend(names.map(|param| param.name().to_string()));
                walk_stmt(self, stmt);
                self.names.truncate(known);
            }
            fn visit_type_params(&mut self, _: &'a ast::TypeParams) {}
            fn visit_parameter(&mut self, parameter: &'a ast::Parameter) {
                // The type of a `self` without one is a type variable.
                if parameter.annotation.is_none() {
                    let end = TextRange::empty(parameter.name.end());
                    self.edits.push((end, ": __spython_Any"));
                }
                walk_parameter(self, parameter);
            }
            fn visit_expr(&mut self, expr: &'a ast::Expr) {
                match expr {
                    ast::Expr::Name(name) if name.id == "__spython_MutableSequence" => {
                        self.edits.push((name.range(), "list"));
                    }
                    ast::Expr::Name(name)
                        if name.id == "__spython_SupportsRichComparison" && name.ctx.is_load() =>
                    {
                        self.edits.push((name.range(), "__spython_Any"));
                    }
                    ast::Expr::Name(name) if self.names.iter().any(|known| name.id == *known) => {
                        self.edits.push((name.range(), "__spython_Any"));
                    }
                    expr => walk_expr(self, expr),
                }
            }
        }
        let module = ruff_python_parser::parse_module(text).expect("the text of a join");
        let mut variables = Variables::default();
        variables.visit_body(module.suite());
        let mut edits = variables.edits;
        edits.sort_by_key(|(range, _)| range.start());
        let mut result = text.to_owned();
        for (range, new) in edits.into_iter().rev() {
            result.replace_range(std::ops::Range::<usize>::from(range), new);
        }
        format!("from typing import Any as __spython_Any\n{result}")
    }

    /// The errors of the overloads of `text`, the one of a join, whose `def`
    /// does not take what they take. The checker compares only the functions
    /// without type variables, so the bound of one is not compared.
    fn errors_of_overloads(text: &str) -> Vec<Diagnostic> {
        let (db, _) = in_memory_project(&without_type_variables(text), &[], Backend::WasmGc);
        let mut diagnostics = type_check(&db);
        let lint = "inconsistent-overload-implementation";
        diagnostics.retain(|diag| diag.id().is_lint_named(lint));
        diagnostics
    }

    #[test]
    fn the_checker_finds_an_overload_that_the_def_does_not_take() {
        let text = indoc! {"
            from typing import Protocol as __spython_Protocol
            from typing import overload as __spython_overload
            class __spython_Get[T](__spython_Protocol):
                def __getitem__(self, key: int, /) -> T: ...
            class __spython_LenGet[T](__spython_Protocol):
                def __len__(self) -> int: ...
                def __getitem__(self, key: int, /) -> T: ...
            @__spython_overload
            def f[T](a: __spython_LenGet[T], x: T, hi: None = None) -> int: ...
            @__spython_overload
            def f[T](a: __spython_Get[T], x: T, hi: int) -> int: ...
            def f[S: float](a: __spython_Get[S], x: S, hi: int | None = None) -> int:
                b: list[S] = []
                return len(b)
            class C[T]:
                @__spython_overload
                def f(self, a: None = None) -> None: ...
                @__spython_overload
                def f[S](self, a: list[T], b: S) -> None: ...
                def f[S](self, a: list[T] | None = None, b: S | None = None) -> None: ...
        "};
        assert_eq!(errors_of_overloads(text), []);
        for (from, to) in [
            ("(a: __spython_Get[S]", "(a: __spython_LenGet[S]"),
            ("hi: int | None", "hi: None"),
            ("a: list[T] | None", "a: set[T] | None"),
            (", b: S | None = None", ""),
        ] {
            assert_eq!(
                errors_of_overloads(&text.replace(from, to)).len(),
                1,
                "{to}"
            );
        }
    }

    #[test]
    fn the_def_of_a_function_of_the_library_takes_what_its_overloads_take() {
        for module in library::modules() {
            assert_eq!(
                errors_of_overloads(module.typed.text()),
                [],
                "{}",
                module.path
            );
        }
    }
}

#[cfg(test)]
mod prelude_tests {
    use super::*;

    #[test]
    fn the_checker_finds_nothing_in_the_prelude() {
        let (mut db, _) = in_memory_project("", &[], Backend::DEFAULT);
        let names: Vec<String> = (prelude::FILES.iter())
            .map(|(name, _)| format!("{}/{name}", prelude::PACKAGE))
            .collect();
        include_in_project(&mut db, names.iter().map(String::as_str));
        let diagnostics = db.check();
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
    }

    #[test]
    fn a_program_may_not_import_the_prelude() {
        let source = format!("import {}\n", prelude::PACKAGE);
        let Err(errors) = check_source(&source, Level::Full, Backend::DEFAULT) else {
            panic!("the import of the prelude passed the check");
        };
        assert!(
            errors
                .diagnostics
                .iter()
                .any(|d| d.id().as_str() == "reserved-name"),
            "{:?}",
            errors.diagnostics
        );
    }
}
