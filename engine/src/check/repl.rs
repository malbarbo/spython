//! The check of an input of the REPL, against what the session ran before
//! it, and the type of an expression there.

use ruff_db::Db as _;
use ruff_db::diagnostic::{Annotation, Diagnostic, Span, SubDiagnostic, UnifiedFile};
use ruff_db::file_revision::FileRevision;
use ruff_db::files::{File, system_path_to_file};
use ruff_db::parsed::parsed_module;
use ruff_db::system::SystemPath;
use ruff_python_ast::{ExprRef, Stmt};
use ruff_text_size::{TextRange, TextSize};
use salsa::Setter;
use ty_project::ProjectDatabase;
use ty_python_semantic::Db as _;
use ty_python_semantic::types::Type;
use ty_python_semantic::{HasType, SemanticModel};

use crate::{Backend, Level};

use super::{USER_FILE, check_project, in_memory_project, print_type_errors};

/// The REPL input alone, which a type error of the REPL points into.
const INPUT_FILE: &str = "/source/<repl>";

/// The in-memory project the REPL checks its inputs in. It lasts as long as
/// the session, so what ty inferred about the standard library and the
/// history stays from one input to the next.
pub(crate) struct ReplProject {
    db: ProjectDatabase,
    user_file: File,
    /// The revision of the last write. ty takes the time a file was
    /// modified as its revision, and the clock of the page does not move
    /// between two inputs, so the writes number the revisions themselves.
    revision: u128,
}

impl ReplProject {
    /// A project with `modules`, the first-party files the session started
    /// from, each a path relative to the directory it came from and its text.
    pub(crate) fn new(modules: &[(String, String)]) -> ReplProject {
        let (db, user_file) = in_memory_project("", modules, Backend::RustPython);
        ReplProject {
            db,
            user_file,
            revision: 0,
        }
    }

    /// Write `text` to the file at `path`, and tell ty that it changed.
    fn write(&mut self, path: &str, text: &str) -> File {
        let path = SystemPath::new(path);
        self.db
            .system()
            .as_writable()
            .expect("the in-memory system is writable")
            .write_file(path, text)
            .expect("writing to in-memory filesystem should never fail");
        let file = system_path_to_file(&self.db, path).expect("the file was just written");
        // A revision equal to the one the file has would hide the change.
        loop {
            self.revision += 1;
            if file.revision(&self.db) != FileRevision::new(self.revision) {
                break;
            }
        }
        file.set_revision(&mut self.db)
            .to(FileRevision::new(self.revision));
        file
    }
}

/// Type-check a REPL input in the context of previously accumulated source.
///
/// Checks `accumulated + "\n" + new_input` for cross-reference correctness,
/// resolving imports against `modules`, the first-party files the session
/// started from, which are not on any filesystem the checker can see.
/// Diagnostics about the input are printed with their line numbers relative
/// to it; diagnostics about the accumulated source are dropped.
///
/// Returns `true` if the input passed type checking, `false` if errors were found.
pub(crate) fn type_check_repl_input(
    project: &mut ReplProject,
    accumulated: &str,
    new_input: &str,
    level: Level,
    use_color: bool,
) -> bool {
    let accumulated = accumulated.trim_end_matches('\n');
    let new_input = new_input.trim_end_matches('\n');
    let combined = if accumulated.is_empty() {
        new_input.to_owned()
    } else {
        format!("{accumulated}\n{new_input}")
    };

    // Where the input starts in `combined`. What lands before it is about the
    // accumulated source, which no prompt can reach: printing it would blame
    // what the user just typed for code they cannot fix from here.
    let input_offset = combined.len() - new_input.len();
    let input_start = TextSize::try_from(input_offset).unwrap_or(TextSize::new(u32::MAX));

    project.write(USER_FILE, &combined);
    let (diagnostics, _) = check_project(
        &project.db,
        project.user_file,
        level,
        Some(input_start),
        Backend::RustPython,
    );
    // Warnings don't block execution.
    if !diagnostics
        .iter()
        .any(|d| d.severity() == ruff_db::diagnostic::Severity::Error)
    {
        return true;
    }
    let input_file = project.write(INPUT_FILE, new_input);
    let input = Input {
        user_file: project.user_file,
        input_file,
        range: TextRange::new(input_start, TextSize::of(combined.as_str())),
    };
    let in_input: Vec<Diagnostic> = diagnostics
        .iter()
        .filter(|diag| match diagnostic_start(diag) {
            // No range means the diagnostic is about the check as a whole,
            // not about a line of history, so it stays.
            None => true,
            Some(start) => input.range.contains_inclusive(start),
        })
        .map(|diag| input.move_onto(diag))
        .collect();
    if !in_input
        .iter()
        .any(|d| d.severity() == ruff_db::diagnostic::Severity::Error)
    {
        return true;
    }

    print_type_errors(&project.db, &in_input, use_color);

    false
}
/// Infer the static type of a Python expression in the REPL context.
///
/// Builds a source with `accumulated + "\n" + expr`, type-checks it in
/// `project` the way [`type_check_repl_input`] does, and returns the display
/// string of the inferred type for the expression.
pub(crate) fn infer_expression_type(
    project: &mut ReplProject,
    accumulated: &str,
    expr: &str,
) -> Option<String> {
    let source = if accumulated.is_empty() {
        expr.to_owned()
    } else {
        format!("{}\n{}", accumulated.trim_end_matches('\n'), expr)
    };

    let file = project.write(USER_FILE, &source);
    let db = &project.db;

    let program_file = db.program_file(file);
    let parsed = parsed_module(db, program_file.python_file(db));
    let module = parsed.load(db);
    // The last statement belongs to the history when `expr` holds none.
    let expr_start = TextSize::try_from(source.len() - expr.len()).ok()?;
    let expr_node = match module.suite().last()? {
        Stmt::Expr(expr_stmt) if expr_stmt.range.start() == expr_start => &*expr_stmt.value,
        _ => return None,
    };

    let model = SemanticModel::new(db, program_file);
    let env = model.program_environment();
    let ty = ExprRef::from(expr_node).inferred_type(&model)?;
    // A student wants `int` for `1`, but a function would show as a
    // `Callable` instead of its `def` once promoted.
    let ty = match ty {
        Type::FunctionLiteral(_) => ty,
        _ => ty.promote(db, &env),
    };
    Some(ty.display(db, &env).to_string())
}
/// Where a diagnostic starts.
///
/// `None` for one that carries no range. ty reports an unreadable file that
/// way. It is nowhere in particular, which is not the same as being at the
/// start, and the caller has to keep the two apart.
fn diagnostic_start(diag: &Diagnostic) -> Option<TextSize> {
    diag.primary_span()
        .and_then(|span| span.range())
        .map(|range| range.start())
}
/// The REPL input inside the source the REPL checks, which puts the code of
/// the session before it, and the file that holds the input alone.
struct Input {
    user_file: File,
    input_file: File,
    range: TextRange,
}

impl Input {
    /// A copy of `diag` with its annotations moved from the input in the
    /// checked source onto the input file, so the error shows the lines and
    /// columns of what the user typed. An annotation that points into the
    /// session before the input goes, as the user cannot fix that code from
    /// the prompt, and so does a sub-diagnostic that only pointed there. An
    /// annotation without a range moves to the input file without one, and an
    /// annotation that points into another file stays.
    fn move_onto(&self, diag: &Diagnostic) -> Diagnostic {
        let mut moved = Diagnostic::new(diag.id(), diag.severity(), diag.headline_message());
        moved.set_documentation_url(diag.documentation_url().map(str::to_owned));
        for annotation in diag.annotations() {
            if let Some(annotation) = self.move_annotation(annotation) {
                moved.annotate(annotation);
            }
        }
        for sub in diag.sub_diagnostics() {
            let mut moved_sub = SubDiagnostic::new(sub.severity(), sub.headline_message());
            for annotation in sub.annotations() {
                if let Some(annotation) = self.move_annotation(annotation) {
                    moved_sub.annotate(annotation);
                }
            }
            if sub.annotations().is_empty() || !moved_sub.annotations().is_empty() {
                moved.sub(moved_sub);
            }
        }
        moved
    }

    fn move_annotation(&self, annotation: &Annotation) -> Option<Annotation> {
        let span = annotation.get_span();
        if span.file() != &UnifiedFile::Ty(self.user_file) {
            return Some(annotation.clone());
        }
        let range = match span.range() {
            None => None,
            Some(range) if self.range.contains_range(range) => Some(range - self.range.start()),
            Some(_) => return None,
        };
        let mut annotation = annotation.clone();
        annotation.set_span(Span::from(self.input_file).with_optional_range(range));
        Some(annotation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check_source;

    /// [`type_check_repl_input`] in a project of its own.
    fn check_input(
        accumulated: &str,
        input: &str,
        level: Level,
        use_color: bool,
        modules: &[(String, String)],
    ) -> bool {
        let mut project = ReplProject::new(modules);
        type_check_repl_input(&mut project, accumulated, input, level, use_color)
    }

    /// [`infer_expression_type`] in a project of its own.
    fn infer_type(accumulated: &str, expr: &str, modules: &[(String, String)]) -> Option<String> {
        infer_expression_type(&mut ReplProject::new(modules), accumulated, expr)
    }

    fn helpers() -> Vec<(String, String)> {
        vec![(
            "helpers.py".to_owned(),
            "def helper(x: int) -> int:\n    return x * 2\n".to_owned(),
        )]
    }

    #[test]
    fn input_resolves_a_module_the_session_started_from() {
        assert!(check_input(
            "import helpers",
            "helpers.helper(1)",
            Level::Full,
            false,
            &helpers(),
        ));
    }

    #[test]
    fn input_resolves_a_module_under_a_package() {
        let modules = vec![(
            "pkg/util.py".to_owned(),
            "def twice(x: int) -> int:\n    return x * 2\n".to_owned(),
        )];
        assert!(check_input(
            "from pkg.util import twice",
            "twice(1)",
            Level::Full,
            false,
            &modules,
        ));
    }

    #[test]
    fn a_module_named_like_the_checked_file_does_not_replace_it() {
        let modules = vec![(
            "user.py".to_owned(),
            "def helper(x: int) -> int:\n    return x * 2\n".to_owned(),
        )];
        // The input is still what gets checked...
        assert!(!check_input(
            "import user",
            "undefined_name",
            Level::Full,
            false,
            &modules,
        ));
        // ...and the module is still what `user` names.
        assert!(check_input(
            "import user",
            "user.helper(1)",
            Level::Full,
            false,
            &modules,
        ));
    }

    #[test]
    fn a_module_the_session_never_saw_is_still_an_error() {
        assert!(!check_input("", "import helpers", Level::Full, false, &[],));
    }

    #[test]
    fn an_import_finds_nothing_the_session_does_not_run() {
        for import in [
            "import _spython_lib",
            "import modules",
            "import source",
            "import user",
        ] {
            assert!(
                !check_input("", import, Level::Full, false, &helpers()),
                "{import}"
            );
            assert!(
                check_source(import, Level::Full, Backend::RustPython).is_err(),
                "{import}"
            );
        }
    }

    #[test]
    fn input_is_not_blamed_for_an_error_in_what_ran_before() {
        // The error is on line 1, which belongs to the accumulated source; the
        // input itself is fine, and is what the user can still fix.
        assert!(check_input(
            "undefined_name",
            "1 + 1",
            Level::Full,
            false,
            &[],
        ));
    }

    #[test]
    fn an_error_in_the_input_is_still_reported() {
        assert!(!check_input(
            "x: int = 1",
            "undefined_name",
            Level::Full,
            false,
            &[],
        ));
    }

    #[test]
    fn input_can_replace_a_function_of_an_earlier_input() {
        assert!(check_input(
            "def f() -> int:\n    return 1\n",
            "def f() -> int:\n    return 2\n",
            Level::Functions,
            false,
            &[],
        ));
    }

    #[test]
    fn a_function_defined_twice_in_one_input_is_still_an_error() {
        assert!(!check_input(
            "x: int = 1",
            "def f() -> int:\n    return 1\n\ndef f() -> int:\n    return 2\n",
            Level::Functions,
            false,
            &[],
        ));
    }

    #[test]
    fn a_type_is_inferred_through_a_module_the_session_started_from() {
        assert_eq!(
            infer_type("import helpers", "helpers.helper(1)", &helpers()),
            Some("int".to_owned())
        );
    }

    #[test]
    fn a_type_shows_the_class_of_each_literal_in_it() {
        let session = "b = len(input()) > 0";
        for (expr, expected) in [
            ("1", "int"),
            ("1 if b else \"a\"", "int | str"),
            ("True if b else 1", "int"),
            ("\"a\" if b else None", "str | None"),
            ("(1, \"a\")", "tuple[int, str]"),
            ("b\"x\"", "bytes"),
        ] {
            assert_eq!(
                infer_type(session, expr, &[]).as_deref(),
                Some(expected),
                "{expr}"
            );
        }
    }

    #[test]
    fn a_function_shows_as_its_def() {
        assert_eq!(
            infer_type("", "len", &[]).as_deref(),
            Some("def len(obj: Sized, /) -> int")
        );
    }

    #[test]
    fn a_text_with_no_statement_gets_no_type_from_the_history() {
        assert_eq!(infer_type("\"abc\"", "# c", &[]), None);
    }

    #[test]
    fn a_project_checks_each_input_against_the_history_it_is_given() {
        let mut project = ReplProject::new(&[]);
        let check = |project: &mut ReplProject, accumulated: &str, input: &str| {
            type_check_repl_input(project, accumulated, input, Level::Full, false)
        };
        assert!(check(&mut project, "", "x = 1"));
        assert!(!check(&mut project, "x = 1", "x + \"a\""));
        assert!(check(&mut project, "x = \"b\"", "x + \"a\""));
        assert_eq!(
            infer_expression_type(&mut project, "x = \"b\"", "x").as_deref(),
            Some("str")
        );
        assert!(!check(&mut project, "", "x"));
        assert!(!check(&mut project, "", "y"));
        assert!(check(&mut project, "y = 1", "y"));
    }

    #[test]
    fn a_reserved_name_in_the_input_is_reported() {
        assert!(!type_check_repl_input(
            &mut ReplProject::new(&[]),
            "",
            "__spython_doctest_0__ = 1",
            Level::Full,
            false,
        ));
    }
}
