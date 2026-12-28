pub mod check;
pub mod checker;
#[cfg(feature = "interpreter")]
pub mod completion;
pub mod depth;
#[cfg(feature = "interpreter")]
mod display;
pub mod doctests;
pub mod error;
#[cfg(feature = "interpreter")]
pub mod ffi;
pub mod format;
#[cfg(feature = "interpreter")]
pub mod host;
#[cfg(feature = "interpreter")]
mod image;
#[cfg(feature = "interpreter")]
pub mod input;
pub mod lints;
pub mod panic;
#[cfg(feature = "interpreter")]
pub mod repl;
#[cfg(feature = "interpreter")]
pub mod run;
mod same_type;
mod scope;
#[cfg(feature = "interpreter")]
pub mod shell;
pub mod spython_lib;

// What the frontends reach for. Everything else a module holds is reachable
// by its own path, such as `engine::check::annotation_check`.
#[cfg(feature = "interpreter")]
pub(crate) use check::{ReplProject, infer_expression_type, type_check_repl_input};
pub use check::{check_source, print_type_errors};
pub use checker::{Backend, Level};
pub use error::{SpythonError, color_stderr, color_stdout, read_file, show_error};
pub use format::format_source;
#[cfg(feature = "interpreter")]
pub use repl::{Failed, Loaded, NoType, Repl};
#[cfg(feature = "interpreter")]
pub use run::{run_source, run_test_source};
#[cfg(feature = "interpreter")]
pub use shell::{Shell, Status};

pub use ty_project::ProjectDatabase;

/// Package version from Cargo.toml.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Libraries bundled in this build (set by build.rs).
pub const LIBS_VERSION: &str = env!("LIBS_VERSION");
/// Build date in YYYY-MM-DD format (set by build.rs).
pub const BUILD_DATE: &str = env!("BUILD_DATE");
/// Short git commit hash (set by build.rs).
pub const GIT_HASH: &str = env!("GIT_HASH");

/// The version line the binary prints: `spython 0.3.0 (using rustpython ..., 2026-09-07, abc1234)`.
pub fn version() -> String {
    format!("spython {}", version_short())
}

/// The same without the name, for a caller that already said whose version it is.
pub fn version_short() -> String {
    format!("{VERSION} (using {LIBS_VERSION}, {BUILD_DATE}, {GIT_HASH})")
}
