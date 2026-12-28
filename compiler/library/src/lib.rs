//! The modules of the standard library of CPython that the compiler compiles
//! from their Python, and the join that gives them the types of their stubs.
//!
//! `Lib/` has the files of CPython 3.13.5 as they are, with the licence of
//! CPython, and `stubs/` the signatures that typeshed does not have: the ones
//! of private functions.

use std::sync::LazyLock;

mod stub;
mod typed;

pub use typed::{Error, RESERVED_PREFIX, Typed, typed};

/// A file of the library of CPython, and our stub of it, which is empty when
/// typeshed has every name.
struct File {
    path: &'static str,
    source: &'static str,
    stub: &'static str,
}

/// The modules of the standard library that a program may import and that
/// have no file here, since the compiler knows them by name.
pub const KNOWN: [&str; 6] = ["dataclasses", "enum", "math", "re", "sys", "typing"];

const FILES: &[File] = &[
    File {
        path: "bisect.py",
        source: include_str!("../Lib/bisect.py"),
        stub: include_str!("../stubs/bisect.pyi"),
    },
    File {
        path: "colorsys.py",
        source: include_str!("../Lib/colorsys.py"),
        stub: include_str!("../stubs/colorsys.pyi"),
    },
    File {
        path: "graphlib.py",
        source: include_str!("../Lib/graphlib.py"),
        stub: include_str!("../stubs/graphlib.pyi"),
    },
    File {
        path: "heapq.py",
        source: include_str!("../Lib/heapq.py"),
        stub: include_str!("../stubs/heapq.pyi"),
    },
    File {
        path: "html/__init__.py",
        source: include_str!("../Lib/html/__init__.py"),
        stub: include_str!("../stubs/html/__init__.pyi"),
    },
    File {
        path: "html/entities.py",
        source: include_str!("../Lib/html/entities.py"),
        stub: "",
    },
    File {
        path: "keyword.py",
        source: include_str!("../Lib/keyword.py"),
        stub: "",
    },
    File {
        path: "textwrap.py",
        source: include_str!("../Lib/textwrap.py"),
        stub: "",
    },
];

/// A module of the library.
#[derive(Debug)]
pub struct Module {
    /// The path of the file in the library of CPython.
    pub path: &'static str,
    /// The file of CPython.
    pub source: &'static str,
    /// The file with its types, which the checker and the compiler read.
    pub typed: Typed,
}

/// Each module of the library, in the order of its path.
pub fn modules() -> &'static [Module] {
    static MODULES: LazyLock<Vec<Module>> = LazyLock::new(|| {
        (FILES.iter())
            .map(|file| {
                let typeshed = format!("stdlib/{}i", file.path);
                let typeshed = (ty_vendored::file_system().read_to_string(&typeshed))
                    .unwrap_or_else(|error| panic!("the stub of {}: {error}", file.path));
                let typed = typed(file.source, file.stub, &typeshed, &stub_of_typeshed)
                    .unwrap_or_else(|error| panic!("the join of {}: {error:?}", file.path));
                Module {
                    path: file.path,
                    source: file.source,
                    typed,
                }
            })
            .collect()
    });
    &MODULES
}

/// The stub of typeshed of `module`, a module or a package.
fn stub_of_typeshed(module: &str) -> Option<String> {
    let path = format!("stdlib/{}", module.replace('.', "/"));
    [format!("{path}.pyi"), format!("{path}/__init__.pyi")]
        .iter()
        .find_map(|path| ty_vendored::file_system().read_to_string(path).ok())
}

/// The module of the library in the file `path`, as `colorsys.py`.
pub fn module(path: &str) -> Option<&'static Module> {
    modules().iter().find(|module| module.path == path)
}

/// The names of the modules of the library outside any package, and of its
/// packages, each once.
pub fn packages() -> impl Iterator<Item = &'static str> {
    // The files are in order, so the ones of a package are together.
    let mut last = "";
    (FILES.iter())
        .map(|file| package_of(file.path))
        .filter(move |name| std::mem::replace(&mut last, name) != *name)
}

/// The name of the module in the file `path`, or of the first package that
/// the file is in.
pub fn package_of(path: &str) -> &str {
    path.split(['/', '.']).next().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ruff_text_size::{TextLen, TextSize};

    #[test]
    fn each_file_has_the_types_of_its_stubs() {
        assert_eq!(modules().len(), FILES.len());
        assert!(modules().is_sorted_by_key(|module| module.path));
    }

    #[test]
    fn a_package_has_its_name_once() {
        assert!(packages().is_sorted_by(|a, b| a < b));
    }

    #[test]
    fn a_module_maps_its_end_to_the_end_of_its_file() {
        for module in modules() {
            let end = module.typed.source_offset(module.typed.text().text_len());
            assert_eq!(end, module.source.text_len(), "{}", module.path);
            assert_eq!(
                module.typed.source_offset(TextSize::default()),
                TextSize::default()
            );
        }
    }

    #[test]
    fn a_path_gives_its_module() {
        assert!(
            module("colorsys.py").is_some_and(|module| module.typed.text().contains("-> float"))
        );
        assert!(module("colorsys").is_none());
    }
}
