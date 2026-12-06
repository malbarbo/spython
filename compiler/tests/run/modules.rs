//! Programs of more than one file.

use std::path::{Path, PathBuf};

use indoc::indoc;

use crate::{assert_same, compile_file, cpython_command, output_within_limit, path, run_module};

/// Writes `files`, each a path and its text, to an empty directory of the
/// test `name`, and returns the path of the first one, the main file.
fn write_files(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = path(name, "files");
    if dir.exists() {
        std::fs::remove_dir_all(&dir).expect("the old files removed");
    }
    for (file, source) in files {
        let file = dir.join(file);
        std::fs::create_dir_all(file.parent().expect("a file in the directory"))
            .expect("the directory of the file");
        std::fs::write(file, source).expect("the file written to disk");
    }
    let (main, _) = files.first().expect("a main file");
    dir.join(main)
}

/// Asserts that the program of `files`, whose first file is the main one,
/// prints what CPython prints, and exits as CPython exits.
fn same_as_cpython_files(name: &str, files: &[(&str, &str)]) {
    let main = write_files(name, files);
    let module = compile_file(&main).expect("the program to compile");
    assert_same(&run_module(name, &module), &cpython(&main));
}

/// Runs the program in `main` in CPython, which writes no `.pyc` beside it.
fn cpython(main: &Path) -> std::process::Output {
    let mut command = cpython_command();
    command.arg("-B").arg(main);
    output_within_limit(command)
}

/// What the compiler refuses in the program of `files`, whose first file is
/// the main one.
fn unsupported_files(name: &str, files: &[(&str, &str)]) -> String {
    match compile_file(&write_files(name, files)) {
        Err(compiler::Error::Unsupported(error)) => error.what,
        Err(error) => panic!("an invalid module: {error:?}"),
        Ok(_) => panic!("the program compiled"),
    }
}

const M: &str = indoc! {"
    print('m')


    def f() -> int:
        return 1
"};

#[test]
fn a_module_that_the_program_does_not_import_does_not_run() {
    same_as_cpython_files(
        "module_not_imported",
        &[
            (
                "main.py",
                indoc! {"
                    print('main')
                    raise ValueError('x')
                "},
            ),
            ("m.py", M),
        ],
    );
}

#[test]
fn an_import_of_a_module_of_the_program_is_refused() {
    assert_eq!(
        unsupported_files(
            "module_import",
            &[
                (
                    "main.py",
                    indoc! {"
                        import m

                        print(m.f())
                    "},
                ),
                ("m.py", M),
            ],
        ),
        "an import of this module"
    );
    assert_eq!(
        unsupported_files(
            "module_import_from",
            &[
                (
                    "main.py",
                    indoc! {"
                        from m import f

                        print(f())
                    "},
                ),
                ("m.py", M),
            ],
        ),
        "an import from this module"
    );
}
