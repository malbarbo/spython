//! The module `sys` of the prelude, as a program sees it.

use indoc::indoc;

use super::{Input, compile_file, path, same_as_cpython_with};

#[test]
fn argv_has_the_path_of_the_program_and_its_arguments() {
    let source = indoc! {"
        import sys

        print(sys.argv[1:], len(sys.argv), sys.argv[0].endswith('.py'))
    "};
    same_as_cpython_with("sys_argv_empty", source, Input::default());
    let args = ["um", "ação", "-l", "2", ""];
    same_as_cpython_with("sys_argv_args", source, Input { args: &args });
}

#[test]
fn argv_is_one_list() {
    let source = indoc! {"
        import sys


        def first() -> str:
            return sys.argv.pop(0)


        name = first()
        print(sys.argv, name == sys.argv[0])
        args = sys.argv
        args.append('x')
        print(sys.argv)
    "};
    same_as_cpython_with("sys_argv_pop", source, Input { args: &["a", "b"] });
}

/// A module imports from WASI only the functions that its program calls.
#[test]
fn a_program_that_does_not_read_argv_does_not_import_args_get() {
    for (name, source, imports) in [
        ("sys_imports_none", "print(1)\n", false),
        ("sys_imports_unread", "import sys\n\nprint(1)\n", false),
        (
            "sys_imports_argv",
            "import sys\n\nprint(sys.argv[1:])\n",
            true,
        ),
    ] {
        let file = path(name, "py");
        std::fs::write(&file, source).expect("the program written to disk");
        let module = compile_file(&file).expect("the program to compile");
        let has = |import: &[u8]| (module.bytes.windows(import.len())).any(|bytes| bytes == import);
        assert_eq!(has(b"args_get"), imports, "{source}");
        assert_eq!(has(b"args_sizes_get"), imports, "{source}");
    }
}
