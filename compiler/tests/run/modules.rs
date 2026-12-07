//! Programs of more than one file.

use std::path::{Path, PathBuf};

use indoc::{formatdoc, indoc};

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
            ("m.py", "print('m')\n"),
        ],
    );
}

#[test]
fn a_module_runs_once_at_its_first_import() {
    same_as_cpython_files(
        "a_module_runs_once_at_its_first_import",
        &[
            (
                "main.py",
                indoc! {"
        print('main', __name__)
        import m
        import m as k, n

        print(m.x, k.y, m.__name__, n.m.x)
        for i in range(2):
            import late

            print(i, late.z)
    "},
            ),
            (
                "m.py",
                indoc! {"
        print('m', __name__)
        x = 1
        y = 'a'
    "},
            ),
            (
                "n.py",
                indoc! {"
        import m

        print('n', m.x)
    "},
            ),
            (
                "late.py",
                indoc! {"
        print('late')
        z = 3
    "},
            ),
        ],
    );
}

#[test]
fn a_variable_of_a_module_is_an_operand() {
    same_as_cpython_files(
        "a_variable_of_a_module_is_an_operand",
        &[
            (
                "main.py",
                indoc! {"
        import m

        m.xs.append(4)
        m.d['a'] = m.k
        print(m.xs, m.xs[0], len(m.xs), m.d, f'{m.k:03}', -m.k, m.k in m.xs)
        print(sum(x * m.k for x in m.xs), sorted(m.xs, key=lambda x: -x * m.k))
        for a, b in m.pairs:
            print(a, b.upper())
        m.p.x = 5
        print(m.p, m.p.double(), type(m.p), m.c)


        def f(m: str) -> str:
            return m.upper()


        print(f('a'), [m * 2 for m in m.xs])
    "},
            ),
            (
                "m.py",
                indoc! {"
        from dataclasses import dataclass
        from enum import Enum, auto


        @dataclass
        class P:
            x: int

            def double(self) -> int:
                return 2 * self.x


        class Cor(Enum):
            AZUL = auto()


        k = 2
        xs = [1, 2]
        d = {'b': 1}
        pairs = [(1, 'a'), (2, 'b')]
        p = P(1)
        c = Cor.AZUL
    "},
            ),
        ],
    );
}

/// A function of the module assigns the variables after the import.
#[test]
fn a_variable_of_a_module_has_its_value_at_the_read() {
    same_as_cpython_files(
        "a_variable_of_a_module_has_its_value_at_the_read",
        &[
            (
                "main.py",
                indoc! {"
        import m

        print(m.x, m.flag, m.s)
        m.fs[0]()
        print(m.x, m.flag, m.s)
        print('none' if m.x is None else 'some', 'on' if m.flag else 'off', m.s == 'a')
    "},
            ),
            (
                "m.py",
                indoc! {"
        from typing import Callable

        x = None
        flag = False
        s = 'a'


        def f() -> None:
            global x, flag, s
            x = 5
            flag = True
            s = 'b'


        fs: list[Callable[[], None]] = [f]
    "},
            ),
        ],
    );
}

#[test]
fn two_modules_have_classes_of_one_name() {
    same_as_cpython_files(
        "two_modules_have_classes_of_one_name",
        &[
            (
                "main.py",
                indoc! {"
        import a
        import b


        class C:
            pass


        print(a.c, b.c, type(a.c) is type(b.c), type(a.c), isinstance(a.c, C))
    "},
            ),
            (
                "a.py",
                indoc! {"
        class C:
            def __repr__(self) -> str:
                return 'a'


        c = C()
    "},
            ),
            (
                "b.py",
                indoc! {"
        class C:
            def __repr__(self) -> str:
                return 'b'


        c = C()
    "},
            ),
        ],
    );
}

#[test]
fn the_traceback_has_the_frames_of_the_imports() {
    same_as_cpython_files(
        "the_traceback_has_the_frames_of_the_imports",
        &[
            (
                "main.py",
                indoc! {"
        import m; print(1)
    "},
            ),
            (
                "m.py",
                indoc! {"
        import n
    "},
            ),
            (
                "n.py",
                indoc! {"
        class Erro(Exception):
            pass


        def f() -> None:
            raise Erro('x')


        f()
    "},
            ),
        ],
    );
}

#[test]
fn a_module_raises_the_exception_that_the_import_handles() {
    same_as_cpython_files(
        "a_module_raises_the_exception_that_the_import_handles",
        &[
            (
                "main.py",
                indoc! {"
        try:
            print([1][2])
        except IndexError:
            import m
    "},
            ),
            (
                "m.py",
                indoc! {"
        raise
    "},
            ),
        ],
    );
}

#[test]
fn a_module_exits_the_program() {
    same_as_cpython_files(
        "a_module_exits_the_program",
        &[
            (
                "main.py",
                indoc! {"
        import m

        print('never')
    "},
            ),
            (
                "m.py",
                indoc! {"
        exit(3)
    "},
            ),
        ],
    );
}

/// CPython counts the frames of `importlib`.
#[test]
fn an_import_takes_frames_of_the_limit_of_the_recursion() {
    same_as_cpython_files(
        "an_import_takes_frames_of_the_limit_of_the_recursion",
        &[
            (
                "main.py",
                indoc! {"
        try:
            import a
        except RecursionError as e:
            print(e)


        def count(n: int) -> None:
            d[0] = n
            count(n + 1)


        d = [0]
        try:
            count(1)
        except RecursionError:
            print(d)
        import b
    "},
            ),
            (
                "a.py",
                indoc! {"
        def f() -> None:
            f()


        f()
    "},
            ),
            (
                "b.py",
                indoc! {"
        import c
    "},
            ),
            (
                "c.py",
                indoc! {"
        def g() -> None:
            g()


        g()
    "},
            ),
        ],
    );
}

#[test]
fn a_generator_of_a_module_turns_a_stop_iteration_into_a_runtime_error() {
    same_as_cpython_files(
        "a_generator_of_a_module_turns_a_stop_iteration_into_a_runtime_error",
        &[
            (
                "main.py",
                indoc! {"
        import m
    "},
            ),
            (
                "m.py",
                indoc! {"
        def f() -> int:
            raise StopIteration


        print(sum(f() for _ in [1]))
    "},
            ),
        ],
    );
}

#[test]
fn a_module_in_a_cycle_reads_what_the_other_has() {
    same_as_cpython_files(
        "a_module_in_a_cycle_reads_what_the_other_has",
        &[
            (
                "main.py",
                indoc! {"
        import a

        print(a.x, a.b.y)
    "},
            ),
            (
                "a.py",
                indoc! {"
        print('a')
        x = False
        s = 'a'
        n = 1
        import b

        x = True
        s = 'b'
        n = 1.5
        print(b.y)
    "},
            ),
            (
                "b.py",
                indoc! {"
        import a

        print('b', 'on' if a.x else 'off', a.s == 'b', a.n)
        y = 2
    "},
            ),
        ],
    );
}

#[test]
fn a_read_in_a_cycle_raises_attribute_error() {
    same_as_cpython_files(
        "a_read_in_a_cycle_raises_attribute_error",
        &[
            (
                "main.py",
                indoc! {"
        import a
    "},
            ),
            (
                "a.py",
                indoc! {"
        import b

        xx = 1
    "},
            ),
            (
                "b.py",
                indoc! {"
        import a

        try:
            print(a.xx)
        except AttributeError as e:
            print(e)
        print(a.xx)
    "},
            ),
        ],
    );
}

#[test]
fn a_read_of_a_module_of_a_module_raises_attribute_error() {
    same_as_cpython_files(
        "a_read_of_a_module_of_a_module_raises_attribute_error",
        &[
            (
                "main.py",
                indoc! {"
        import a
    "},
            ),
            (
                "a.py",
                indoc! {"
        import c
        import b
    "},
            ),
            (
                "b.py",
                indoc! {"
        x = 1
    "},
            ),
            (
                "c.py",
                indoc! {"
        import a

        print(a.b.x)
    "},
            ),
        ],
    );
}

/// The names at one distance go in the order of the alphabet.
#[test]
fn the_attribute_error_suggests_the_first_name_in_order() {
    same_as_cpython_files(
        "the_attribute_error_suggests_the_first_name_in_order",
        &[
            (
                "main.py",
                indoc! {"
        import m

        print(m.xyd)
    "},
            ),
            (
                "m.py",
                indoc! {"
        xyd = 1
        xyc = 2
        xyb = 3


        def drop() -> None:
            global xyd
            del xyd


        drop()
    "},
            ),
        ],
    );
}

#[test]
fn the_attribute_error_suggests_a_private_name_for_a_private_name() {
    same_as_cpython_files(
        "the_attribute_error_suggests_a_private_name_for_a_private_name",
        &[
            (
                "main.py",
                indoc! {"
        import m

        print(m._nam)
    "},
            ),
            (
                "m.py",
                indoc! {"
        _nam = 1
        _na = 1
        nam = 2


        def drop() -> None:
            global _nam
            del _nam


        drop()
    "},
            ),
        ],
    );
}

#[test]
fn the_attribute_error_of_a_public_name_suggests_no_private_name() {
    same_as_cpython_files(
        "the_attribute_error_of_a_public_name_suggests_no_private_name",
        &[
            (
                "main.py",
                indoc! {"
        import m

        print(m.nam)
    "},
            ),
            (
                "m.py",
                indoc! {"
        nam = 1
        _nam = 1


        def drop() -> None:
            global nam
            del nam


        drop()
    "},
            ),
        ],
    );
}

/// A `finally` gives `xyb` its value after the read raises.
#[test]
fn the_attribute_error_suggests_a_name_at_the_traceback() {
    same_as_cpython_files(
        "the_attribute_error_suggests_a_name_at_the_traceback",
        &[
            (
                "main.py",
                indoc! {"
        import m

        try:
            print(m.xyc)
        finally:
            m.fs[0]()
    "},
            ),
            (
                "m.py",
                indoc! {"
        from typing import Callable


        def drop() -> None:
            global xyc, xyb
            del xyc, xyb


        def give() -> None:
            global xyb
            xyb = 2


        xyc = 1
        xyb = 1
        fs: list[Callable[[], None]] = [give]
        drop()
    "},
            ),
        ],
    );
}

#[test]
fn the_attribute_error_of_a_module_named_as_one_of_the_library() {
    same_as_cpython_files(
        "the_attribute_error_of_a_module_named_as_one_of_the_library",
        &[
            (
                "main.py",
                indoc! {"
        import queue

        print(queue.size)
    "},
            ),
            (
                "queue.py",
                indoc! {"
        size = 1


        def drop() -> None:
            global size
            del size


        drop()
    "},
            ),
        ],
    );
}

#[test]
fn a_module_that_raised_keeps_the_messages_of_a_loaded_one() {
    same_as_cpython_files(
        "a_module_that_raised_keeps_the_messages_of_a_loaded_one",
        &[
            (
                "main.py",
                indoc! {"
        try:
            import a
        except IndexError as e:
            print(e)
        import b

        try:
            print(b.a.z)
        except AttributeError as e:
            print(e)
    "},
            ),
            (
                "a.py",
                indoc! {"
        import b

        xs = [0]
        print(xs[2])
        z = 1
    "},
            ),
            (
                "b.py",
                indoc! {"
        import a
    "},
            ),
        ],
    );
}

/// An imported module has `__annotations__` only with an annotation.
#[test]
fn the_name_error_of_an_imported_module_has_its_globals() {
    same_as_cpython_files(
        "the_name_error_of_an_imported_module_has_its_globals",
        &[
            (
                "main.py",
                indoc! {"
        try:
            import m
        except NameError as e:
            print(e)
        import n
    "},
            ),
            (
                "m.py",
                indoc! {"
        def f() -> int:
            return __annotation__


        print(f())
        __annotation__ = 1
    "},
            ),
            (
                "n.py",
                indoc! {"
        x: int = 1


        def f() -> int:
            return __annotation__


        print(f())
        __annotation__ = 1
    "},
            ),
        ],
    );
}

#[test]
fn the_name_error_of_an_imported_module_without_annotations() {
    same_as_cpython_files(
        "the_name_error_of_an_imported_module_without_annotations",
        &[
            (
                "main.py",
                indoc! {"
        import m
    "},
            ),
            (
                "m.py",
                indoc! {"
        def f() -> int:
            return __annotation__


        print(f())
        __annotation__ = 1
    "},
            ),
        ],
    );
}

#[test]
fn a_read_of_a_module_before_its_import_raises_name_error() {
    same_as_cpython_files(
        "a_read_of_a_module_before_its_import_raises_name_error",
        &[
            (
                "main.py",
                indoc! {"
        def f() -> int:
            return m.x


        print(f())
        import m
    "},
            ),
            (
                "m.py",
                indoc! {"
        x = 1
    "},
            ),
        ],
    );
}

#[test]
fn an_annotation_that_cpython_does_not_read_names_a_class_of_a_module() {
    same_as_cpython_files(
        "an_annotation_that_cpython_does_not_read_names_a_class_of_a_module",
        &[
            (
                "main.py",
                indoc! {"
        import m


        def f(c: 'm.C') -> int:
            d: m.C = c
            return d.n


        print(f(m.c))
    "},
            ),
            (
                "m.py",
                indoc! {"
        class C:
            n = 1


        c = C()
    "},
            ),
        ],
    );
}

/// The limit of 750 names counts the names that the module has.
#[test]
fn the_attribute_error_of_a_large_module_has_no_suggestion() {
    for (name, count) in [("module_names_749", 747), ("module_names_750", 748)] {
        let names: String = (0..count).map(|i| format!("v{i:04}q = {i}\n")).collect();
        let module = formatdoc! {"
            {names}xyaa = 1


            def drop() -> None:
                global xyaz
                del xyaz


            xyaz = 1
            drop()
        "};
        let main = indoc! {"
            import m

            print(m.xyaz)
        "};
        same_as_cpython_files(name, &[("main.py", main), ("m.py", &module)]);
    }
}

/// The messages have the directory of the file that the link names.
#[cfg(unix)]
#[test]
fn a_main_file_behind_a_link_imports_from_its_own_directory() {
    let name = "module_behind_a_link";
    let main = write_files(
        name,
        &[
            ("it's/main.py", "import a\n"),
            ("it's/a.py", "import b\nx = 1\n"),
            ("it's/b.py", "import a\nprint(a.x)\n"),
            ("other/x.py", ""),
        ],
    );
    let dir = main.parent().and_then(Path::parent).expect("the directory");
    let link = dir.join("other/link.py");
    std::os::unix::fs::symlink(&main, &link).expect("the link made");
    let module = compile_file(&link).expect("the program to compile");
    assert_same(&run_module(name, &module), &cpython(&link));
}

/// Asserts that the program of `files` stops with the text `limit`.
fn stops_with(name: &str, files: &[(&str, &str)], limit: &str) {
    let module = compile_file(&write_files(name, files)).expect("the program to compile");
    let output = run_module(name, &module);
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(error.ends_with(&format!("\nspython: {limit}\n")), "{error}");
}

/// CPython runs the code of the module again.
#[test]
fn a_second_import_of_a_module_that_raised_stops_the_program() {
    stops_with(
        "module_again",
        &[
            (
                "main.py",
                indoc! {"
        try:
            import m
        except IndexError as e:
            print(e)
        import m
    "},
            ),
            (
                "m.py",
                indoc! {"
        xs = [0]
        print(xs[2])
    "},
            ),
        ],
        "the program imports again a module whose code raised an exception",
    );
}

/// The checker gives `a.x` its type at the end of `a`.
#[test]
fn a_read_in_a_cycle_of_a_value_of_another_type_stops_the_program() {
    let b = "import a\nprint(a.x)\n";
    let text = "the variable of the module has a value of another type than the checker gives it";
    for (name, a) in [
        ("module_stale_none", "x = None\nimport b\nx = 5\n"),
        ("module_stale_str", "x = 'a'\nimport b\nx = 5\n"),
    ] {
        stops_with(
            name,
            &[("main.py", "import a\n"), ("a.py", a), ("b.py", b)],
            text,
        );
    }
}

#[test]
fn an_import_outside_what_the_compiler_covers_has_its_own_message() {
    let cases: &[(&[(&str, &str)], &str)] = &[
        (
            &[("main.py", "from m import x\n"), ("m.py", "x = 1\n")],
            "an import from this module",
        ),
        (
            &[("main.py", "import m\n"), ("m.py", "import main\n")],
            "an import of the main file",
        ),
        (
            &[("main.py", "import p\n"), ("p/__init__.py", "")],
            "an import of a package",
        ),
        (
            &[
                ("main.py", "import p.a\n"),
                ("p/__init__.py", ""),
                ("p/a.py", ""),
            ],
            "an import of a package",
        ),
        (
            &[("main.py", "import p\n"), ("p/a.py", "")],
            "an import of a namespace package",
        ),
        (
            &[
                ("main.py", "import m\n"),
                ("m.py", "x = 1\n"),
                ("m.pyi", "x: int\n"),
            ],
            "an import of a module with a stub",
        ),
        (
            &[("main.py", "import __doctest__\n"), ("__doctest__.py", "")],
            "an import of a file with the name of a module of CPython",
        ),
        (
            &[
                ("main.py", "import a as m\nimport b as m\n"),
                ("a.py", ""),
                ("b.py", ""),
            ],
            "a name of two imports",
        ),
        (
            &[
                ("main.py", "def f() -> None:\n    import m\n"),
                ("m.py", ""),
            ],
            "an import in a function",
        ),
    ];
    for (i, (files, what)) in cases.iter().enumerate() {
        assert_eq!(
            unsupported_files(&format!("module_import_{i}"), files),
            *what
        );
    }
}

#[test]
fn a_use_of_a_module_outside_what_the_compiler_covers_has_its_own_message() {
    let m = indoc! {"
        from enum import Enum, auto
        from typing import NewType
        import math


        class C:
            n = 1


        class Cor(Enum):
            AZUL = auto()


        def f() -> int:
            return 1


        c = C()
        x: int = 1
        xs = [1]
        xs = ['a']
        Id = NewType('Id', int)
        print(math.pi)
    "};
    for (i, (code, what)) in [
        ("print(m)", "a name of an import as a value"),
        ("print(m.f)", "a function of a module"),
        ("print(m.C())", "a class of a module"),
        ("print(m.Cor.AZUL)", "a class of a module"),
        ("print(isinstance(m.c, m.C))", "a class of a module"),
        ("print(m.Id)", "a type of a module"),
        ("print(m.math)", "a name that a module imports"),
        (
            "print(m.xs)",
            "a variable of a module with values of two types",
        ),
        ("print(m.__doc__)", "this attribute of a module"),
        ("m.x = 2", "this target"),
        ("del m.x", "a del of this target"),
        (
            "def g(c: m.C) -> None:\n    pass",
            "a module in an annotation",
        ),
        ("c: m.C = m.c", "a module in an annotation"),
        ("T = m.C | None", "a module in an annotation"),
    ]
    .into_iter()
    .enumerate()
    {
        let main = format!("import m\n{code}\n");
        let files = [("main.py", main.as_str()), ("m.py", m)];
        assert_eq!(
            unsupported_files(&format!("module_use_{i}"), &files),
            what,
            "{code}"
        );
    }
}

#[test]
fn a_class_and_a_protocol_of_two_modules_are_refused() {
    let files = &[
        (
            "main.py",
            indoc! {"
        import m


        class C:
            def f(self) -> int:
                return 1


        m.xs.append(C())
    "},
        ),
        (
            "m.py",
            indoc! {"
        from typing import Protocol


        class P(Protocol):
            def f(self) -> int: ...


        xs: list[P] = []
    "},
        ),
    ];
    assert_eq!(
        unsupported_files("module_protocol", files),
        "a class and a Protocol of two modules"
    );
}
