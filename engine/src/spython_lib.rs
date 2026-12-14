//! Embedded copy of `lib/spython/*.py`, the prelude of the compiler and the
//! stubs of the native modules, so ty's resolver can see them at type-check
//! time. The frozen RustPython bytecode handles runtime; these embedded
//! sources are only consumed by the type checker.
//!
//! They are written to a `_spython_lib/` directory under whatever root the
//! caller provides, then that directory is added to ty's `extra-paths`.

use ruff_db::system::{SystemPath, SystemPathBuf, WritableSystem};

use crate::Backend;

/// Name of the directory we add to `extra-paths`. It holds the packages of
/// [`packages`] and the modules of [`modules`].
pub const LIB_DIR: &str = "_spython_lib";

/// Files that make up `lib/spython/`, embedded at compile time.
pub const FILES: &[(&str, &str)] = &[
    ("__init__.py", include_str!("../../lib/spython/__init__.py")),
    ("color.py", include_str!("../../lib/spython/color.py")),
    ("font.py", include_str!("../../lib/spython/font.py")),
    ("image.py", include_str!("../../lib/spython/image.py")),
    ("style.py", include_str!("../../lib/spython/style.py")),
    ("system.py", include_str!("../../lib/spython/system.py")),
    ("world.py", include_str!("../../lib/spython/world.py")),
];

/// Each package that goes under the directory of the library, with its
/// files. The prelude of the compiler is one of them, so the compiler finds
/// it in the database of the checker.
pub fn packages() -> [(&'static str, &'static [(&'static str, &'static str)]); 2] {
    [("spython", FILES), (prelude::PACKAGE, prelude::FILES)]
}

/// The stubs of the native modules that the engine gives `spython`, from
/// which the library takes the types of its classes.
const NATIVE: [(&str, &str); 3] = [
    (
        "_spython_image.pyi",
        include_str!("../../lib/_spython_image.pyi"),
    ),
    (
        "_spython_display.pyi",
        include_str!("../../lib/_spython_display.pyi"),
    ),
    (
        "_spython_ffi.pyi",
        include_str!("../../lib/_spython_ffi.pyi"),
    ),
];

/// Each module that goes in the directory of the library itself, for a
/// program of `backend`: the stubs of the native modules, the stub of `re`,
/// which gives a program of the wasmgc backend the `re` of the
/// prelude and the modules of the library of CPython. ty looks in this
/// directory before the program, so a module the program has beside it, as
/// `beside` says of its name, is left out: the program imports its own `re`,
/// as in CPython, and the checker sees the file that hides a native module.
pub fn modules(
    backend: Backend,
    beside: impl Fn(&str) -> bool,
) -> Vec<(&'static str, &'static str)> {
    let mut modules = NATIVE.to_vec();
    if backend == Backend::WasmGc {
        modules.push(("re.pyi", include_str!("re.pyi")));
        modules
            .extend((library::modules().iter()).map(|module| (module.path, module.typed.text())));
    }
    modules.retain(|(file, _)| {
        let package = file.split(['/', '.']).next();
        !package.is_some_and(&beside)
    });
    modules
}

/// Returns `true` if `module` is one of the native modules that the engine
/// gives `spython`, which a program does not import.
pub fn is_native(module: &str) -> bool {
    NATIVE
        .iter()
        .any(|(file, _)| file.strip_suffix(".pyi") == Some(module))
}

/// Write the embedded packages into `system` under `root/_spython_lib/`,
/// with `modules`, as [`modules`] gives them. Returns the path to add to
/// `extra-paths` (i.e. `root/_spython_lib`).
pub fn write_into<S: WritableSystem>(
    system: &S,
    root: &SystemPath,
    modules: &[(&str, &str)],
) -> SystemPathBuf {
    let lib_root = root.join(LIB_DIR);
    for (package, files) in packages() {
        let pkg_dir = lib_root.join(package);
        let _ = system.create_directory_all(&pkg_dir);
        for (name, content) in files {
            let _ = system.write_file(&pkg_dir.join(name), content);
        }
    }
    for (name, content) in modules {
        let _ = system.write_file(&lib_root.join(name), content);
    }
    lib_root
}

/// Returns `true` if `path` points inside the embedded `spython` package,
/// `false` otherwise.
pub fn is_lib_path(path: &SystemPath) -> bool {
    let s = path.as_str().replace('\\', "/");
    s.contains(&format!("/{LIB_DIR}/spython/"))
}
