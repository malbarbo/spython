//! Checking a file on disk: the database it builds around the file's own
//! directory, and the check the `run`, `test` and `check` commands run.

use std::collections::HashSet;
use std::path::Path;

use ruff_db::files::{File, system_path_to_file};
use ruff_db::system::SystemPathBuf;
use ty_project::{Db as _, ProjectDatabase};

use crate::depth::deep_expressions;
use crate::error::color_stderr;
use crate::{Backend, Level, SpythonError, checker};

use super::{
    DoctestProgram, TypeErrors, annotation_check, check_file_doctests, collect_import_files,
    module_files, modules_beside, print_type_errors, project_database, type_check, user_files,
};

/// The spython lib, served from memory to a checker that looks on disk for it.
mod overlay;

/// A file that passed the check, with the database that checked it.
pub struct CheckedFile {
    pub db: ProjectDatabase,
    /// The file in `db`.
    pub file: File,
    /// The first-party files it imports, each a path relative to its own
    /// directory and its text.
    pub modules: Vec<(String, String)>,
    /// The doctests of the file, when it has an example.
    pub doctests: Option<DoctestProgram>,
}

impl CheckedFile {
    /// The doctests of the file as a program, which has no docstring when
    /// the file has no example.
    pub fn into_doctests(self) -> DoctestProgram {
        DoctestProgram::or_empty(self.doctests, self.db, self.file)
    }
}

/// Type-check a Python file for `backend`: validates the path, builds the ty
/// database, runs the annotation checker, then runs ty's type checker.
///
/// Returns the first-party files it imports, each a path relative to its own
/// directory and its text, for a REPL that has to keep checking against them.
pub fn check_file(
    file: &Path,
    level: Level,
    backend: Backend,
) -> Result<Vec<(String, String)>, SpythonError> {
    check_file_keeping_db(file, level, backend).map(|checked| checked.modules)
}

/// What [`check_file`] checks, for a program of `backend`, with the database
/// that a compiler of the file reads.
pub fn check_file_keeping_db(
    file: &Path,
    level: Level,
    backend: Backend,
) -> Result<CheckedFile, SpythonError> {
    use ruff_db::diagnostic::Severity;

    let abs_file = dunce::canonicalize(file).map_err(|err| SpythonError::FileRead {
        path: file.to_path_buf(),
        err,
    })?;
    if !abs_file.is_file() {
        return Err(SpythonError::PathIsNotAFile {
            path: file.to_path_buf(),
        });
    }

    let abs_sys = SystemPathBuf::from_path_buf(abs_file)
        .map_err(|path| SpythonError::NonUtf8Path { path })?;
    // The file's own directory, not the process's: `import helpers` looks
    // beside the file that wrote it, which is also where the interpreter
    // looks when it runs (`sys.path[0]`). Rooting the check anywhere else
    // makes `spython test dir/main.py` disagree with `cd dir` for no reason
    // the student can see.
    let root = abs_sys.parent().unwrap_or(&abs_sys).to_path_buf();
    let mut db = build_db(root.as_std_path(), backend)?;
    let main_file =
        system_path_to_file(&db, &abs_sys).map_err(|e| SpythonError::Database(e.to_string()))?;

    let mut files = HashSet::new();
    files.insert(main_file);
    collect_import_files(&db, main_file, &mut files);

    let sys_files: Vec<SystemPathBuf> = files
        .iter()
        .filter_map(|f| f.path(&db).as_system_path().map(|p| p.to_path_buf()))
        .collect();
    db.project().set_included_paths(&mut db, sys_files);

    let deep = deep_expressions(&db, &user_files(&db, files.iter().copied()));
    if !deep.is_empty() {
        return Err(SpythonError::TypeErrors(Box::new(TypeErrors {
            db,
            file: main_file,
            diagnostics: deep,
        })));
    }

    let mut diagnostics = annotation_check(&db, level, None, backend);
    diagnostics.extend(type_check(&db));
    // Validate and type-check doctests inside each user file's docstrings.
    let user_files = user_files(&db, files.iter().copied());
    let mut doctests = None;
    for f in &user_files {
        let (found, program) = check_file_doctests(&db, *f, &root, level, backend);
        diagnostics.extend(found);
        if *f == main_file {
            doctests = program;
        }
    }
    checker::drop_dynamic_types_beside_errors(&mut diagnostics);
    // An error stops the file; a warning is printed and the file goes on, as in
    // the in-memory check the page runs.
    if diagnostics.iter().any(|d| d.severity() == Severity::Error) {
        return Err(SpythonError::TypeErrors(Box::new(TypeErrors {
            db,
            file: main_file,
            diagnostics,
        })));
    }
    print_type_errors(&db, &diagnostics, color_stderr());

    let modules = modules_beside(
        &db,
        &root,
        user_files.into_iter().filter(|f| *f != main_file),
    );
    Ok(CheckedFile {
        db,
        file: main_file,
        modules,
        doctests,
    })
}

/// The directory a file's imports resolve from, which is the one it sits in
/// once its symlinks resolve. CPython puts that directory in `sys.path[0]`,
/// and the checker looks there too.
pub fn import_dir(file: &Path) -> Result<String, SpythonError> {
    let path = dunce::canonicalize(file).map_err(|err| SpythonError::FileRead {
        path: file.to_path_buf(),
        err,
    })?;
    let dir = path.parent().unwrap_or(&path);
    Ok(dir.to_string_lossy().into_owned())
}

/// Build a ty ProjectDatabase for a program of `backend` in `cwd`.
fn build_db(cwd: &Path, backend: Backend) -> Result<ProjectDatabase, SpythonError> {
    let cwd_sys = SystemPathBuf::from_path_buf(cwd.to_path_buf())
        .map_err(|path| SpythonError::NonUtf8Path { path })?;

    let beside = |name: &str| (module_files(name).iter()).any(|file| cwd.join(file).is_file());
    let (system, lib_root) =
        overlay::OverlaySystem::new(&cwd_sys, &crate::spython_lib::modules(backend, beside));
    project_database(cwd_sys.clone(), vec![cwd_sys], vec![lib_root], system)
        .map_err(SpythonError::Database)
}
