//! Checking a file on disk: the database it builds around the file's own
//! directory, and the check the `run`, `test` and `check` commands run.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use ruff_db::diagnostic::{Diagnostic, DiagnosticId, Severity, UnifiedFile};
use ruff_db::files::system_path_to_file;
#[cfg(feature = "interpreter")]
use ruff_db::system::SystemPath;
use ruff_db::system::SystemPathBuf;
use ruff_text_size::TextRange;
use ty_project::{Db as _, ProjectDatabase};

use crate::{Backend, Level, SpythonError, color_stderr};

use super::{Checked, check_files, collect_import_files, module_files, project_database};
#[cfg(feature = "interpreter")]
use super::{modules_beside, user_files};

/// The spython lib, served from memory to a checker that looks on disk for it.
mod overlay;

#[cfg(feature = "interpreter")]
impl Checked {
    /// The first-party files that the file of the program imports, each a path
    /// relative to its own directory and its text, for a REPL that has to keep
    /// checking against them.
    pub fn modules(&self) -> Vec<(String, String)> {
        let path = self.file.path(&self.db).as_system_path();
        let root = path
            .and_then(SystemPath::parent)
            .unwrap_or(SystemPath::new(""));
        let imported = user_files(&self.db).into_iter().filter(|f| *f != self.file);
        modules_beside(&self.db, root, imported)
    }
}

/// Type-check a Python file for `backend`: validates the path, builds the ty
/// database, runs the annotation checker, then runs ty's type checker.
///
/// Returns the program with the database that a compiler of the file reads. The
/// caller shows its warnings.
pub fn check_file(file: &Path, level: Level, backend: Backend) -> Result<Checked, SpythonError> {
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

    let found = check_files(&db, main_file, &root, level, None, backend);
    Checked::new(db, main_file, found).map_err(SpythonError::TypeErrors)
}

/// Checks each of `files` as [`check_file`] does, up to the first one with an
/// error, and shows the warnings. A module that two of the files import is
/// checked with each one, and a warning in it shows once.
pub fn check_and_show(
    files: &[PathBuf],
    level: Level,
    backend: Backend,
) -> Result<Vec<Checked>, SpythonError> {
    let mut shown = HashSet::new();
    (files.iter())
        .map(|file| match check_file(file, level, backend) {
            Ok(mut checked) => {
                drop_shown_warnings(&checked.db, &mut checked.warnings, &mut shown);
                checked.show(color_stderr());
                Ok(checked)
            }
            Err(SpythonError::TypeErrors(mut errors)) => {
                drop_shown_warnings(&errors.db, &mut errors.diagnostics, &mut shown);
                Err(SpythonError::TypeErrors(errors))
            }
            Err(error) => Err(error),
        })
        .collect()
}

/// What tells a warning from another one in the files of two databases: its
/// file, its range, its lint and its message.
type WarningKey = (String, Option<TextRange>, DiagnosticId, String);

/// Drops the warnings of `diagnostics` that are in `shown`, and adds the
/// others to it.
fn drop_shown_warnings(
    db: &ProjectDatabase,
    diagnostics: &mut Vec<Diagnostic>,
    shown: &mut HashSet<WarningKey>,
) {
    diagnostics.retain(|diagnostic| {
        let Some(span) = diagnostic.primary_span() else {
            return true;
        };
        let UnifiedFile::Ty(file) = span.file() else {
            return true;
        };
        diagnostic.severity() == Severity::Error
            || shown.insert((
                file.path(db).as_str().to_owned(),
                span.range(),
                diagnostic.id(),
                diagnostic.headline_message().to_owned(),
            ))
    });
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
