//! Programs of more than one file.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use indoc::{formatdoc, indoc};

use crate::{
    Input, assert_runs_to_the_end, compile_file, path, python, python_314_command, python_command,
    refused, run_module, same_as, stops_with_limit,
};

/// Writes `files`, each a path and its text, to an empty directory of the
/// test `name`, and returns the path of the first one, the main file.
pub(super) fn write_files(name: &str, files: &[(&str, &str)]) -> PathBuf {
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
/// prints what CPython prints, and exits as CPython exits. Returns the
/// output of CPython.
pub(super) fn same_as_cpython_files(name: &str, files: &[(&str, &str)]) -> Output {
    let main = write_files(name, files);
    same_files(python_command(&main), name, &main)
}

/// [`same_as_cpython_files`] with CPython 3.14, as [`python_314_command`]
/// says.
fn same_as_cpython_314_files(name: &str, files: &[(&str, &str)]) {
    let main = write_files(name, files);
    same_files(python_314_command(&main), name, &main);
}

/// Asserts that the program in `main` runs as `python`, the command of a
/// CPython with it, as [`same_as`] says.
fn same_files(python: Command, name: &str, main: &Path) -> Output {
    let module = compile_file(main).expect("the program to compile");
    same_as(python, name, &module, Input::default())
}

/// What the compiler refuses in the program of `files`, whose first file is
/// the main one.
fn unsupported_files(name: &str, files: &[(&str, &str)]) -> String {
    refused(compile_file(&write_files(name, files))).what
}

#[test]
fn a_module_gives_a_name_that_it_imports_from_the_library() {
    same_as_cpython_files(
        "library_through_module",
        &[
            (
                "main.py",
                indoc! {"
                    import m
                    from m import sqrt, math, tau as t
                    print(m.sqrt(4), m.pi, sqrt(9), math.floor(2.5), t)
                    def f() -> None:
                        from m import sqrt
                        print(sqrt(16))
                    f()
                "},
            ),
            ("m.py", "import math\nfrom math import sqrt, pi, tau\n"),
        ],
    );
}

/// CPython evaluates the annotation of a parameter, of a return, of a
/// global and of a class attribute.
#[test]
fn an_annotation_reads_a_class_of_re_through_a_module() {
    same_as_cpython_files(
        "re_through_module",
        &[
            (
                "main.py",
                indoc! {"
                    import a
                    import re

                    m: a.re.Match[str] | None = a.PAT.match('xxy')


                    def f(x: a.re.Match[str] | None, y: re.Match | None) -> a.re.Pattern[str]:
                        print(x, y)
                        return a.PAT


                    class C:
                        p: a.re.Pattern[str] = a.PAT


                    print(m, f(a.PAT.match('x'), None), C.p)
                "},
            ),
            ("a.py", "import re\n\nPAT = re.compile('x+')\n"),
        ],
    );
}

#[test]
fn a_module_that_runs_still_lacks_a_name_that_it_imports_after() {
    for (i, read) in ["import m\nprint(m.pi)", "from m import pi"]
        .into_iter()
        .enumerate()
    {
        same_as_cpython_files(
            &format!("library_through_partial_module_{i}"),
            &[
                ("main.py", "import m\n"),
                ("m.py", "import n\nfrom math import pi\n"),
                ("n.py", &format!("{read}\n")),
            ],
        );
    }
}

#[test]
fn a_function_of_the_library_through_a_module_is_no_value() {
    let refused = unsupported_files(
        "library_function_through_module",
        &[
            ("main.py", "import m\nprint(m.sqrt)\n"),
            ("m.py", "from math import sqrt\n"),
        ],
    );
    assert_eq!(refused, "this name of math");
}

/// The module `m` gives the function `escape`, which it imports from `re`.
#[test]
fn a_function_of_re_through_a_module_is_a_value() {
    same_as_cpython_files(
        "re_function_through_module",
        &[
            (
                "main.py",
                indoc! {"
        import re

        import m

        print(list(map(m.escape, ['a.b'])), list(map(m.esc, ['c+'])))
        print(m.escape is re.escape, m.esc is m.escape)
    "},
            ),
            (
                "m.py",
                "from re import escape\nfrom re import escape as esc\n",
            ),
        ],
    );
}

#[test]
fn a_function_of_re_through_the_re_of_a_module_is_unsupported() {
    let refused = unsupported_files(
        "re_function_through_re_of_module",
        &[
            (
                "main.py",
                "import m\n\nprint(list(map(m.re.escape, ['a.b'])))\n",
            ),
            ("m.py", "import re\n"),
        ],
    );
    assert_eq!(refused, "this expression");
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

/// The two literals of the first value are one type once the literals go.
#[test]
fn a_variable_of_a_module_takes_tuples_of_literals() {
    same_as_cpython_files(
        "a_variable_of_a_module_takes_tuples_of_literals",
        &[
            ("main.py", "import a\n\nprint(a.v, len(a.v))\n"),
            (
                "a.py",
                indoc! {"
        def flag() -> bool:
            return len('ab') > 1


        v = ('a',) if flag() else ('b',)
        v = ('c',)
    "},
            ),
        ],
    );
}

/// A fixed tuple of one item type is also a `tuple[X, ...]`, as in
/// `_postgres_builtins.py` of pygments, whose `PSEUDO_TYPES` the module
/// `sql.py` reads.
#[test]
fn a_variable_of_a_module_takes_a_fixed_tuple_and_a_tuple_of_any_length() {
    same_as_cpython_files(
        "a_variable_of_a_module_takes_a_fixed_tuple_and_a_tuple_of_any_length",
        &[
            (
                "main.py",
                indoc! {"
        import a

        print('|'.join(a.TYPES), len(a.TYPES))
        print(a.pairs, a.colors, len(a.lengths))
        print(a.show())
    "},
            ),
            (
                "a.py",
                indoc! {"
        from enum import Enum


        class Color(Enum):
            RED = 1
            BLUE = 2


        TYPES = ('any', 'record', 'void')
        TYPES = tuple(sorted(set(TYPES) - {'void'}))
        pairs = (('a', 'b'), ('c', 'd'))
        pairs = tuple(pairs[1:])
        def blues() -> tuple[Color, ...]:
            return (Color.BLUE,)


        colors = (Color.RED, Color.BLUE)
        colors = blues()
        lengths = ('x', 'y')
        lengths = ('x', 'y', 'z')


        def show() -> str:
            return ' '.join(TYPES)
    "},
            ),
        ],
    );
}

/// The module `b` reads `a.TYPES` between the two assignments, in a cycle
/// of imports.
#[test]
fn a_read_in_a_cycle_converts_a_fixed_tuple() {
    same_as_cpython_files(
        "a_read_in_a_cycle_converts_a_fixed_tuple",
        &[
            ("main.py", "import a\n\nprint(a.TYPES)\n"),
            (
                "a.py",
                indoc! {"
        TYPES = ('a', 'b')
        import b

        TYPES = tuple(sorted(set(TYPES) - {'b'}))
    "},
            ),
            (
                "b.py",
                indoc! {"
        import a

        print('|'.join(a.TYPES), len(a.TYPES))
    "},
            ),
        ],
    );
}

/// The checker gives the read in the cycle the type of the last value, a
/// fixed tuple, and the value that the read finds has another length.
#[test]
fn a_read_in_a_cycle_of_a_tuple_of_another_length_stops_the_program() {
    for (i, (first, limit)) in [
        (
            "tuple(sorted({'b', 'c', 'd'}))",
            "the tuple has another length than its type",
        ),
        (
            "('b', 'c', 'd')",
            "the variable of the module has a value of another type than the checker gives it",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let a = format!("TYPES = {first}\nimport b\n\nTYPES = ('a', 'b')\n");
        stops_with(
            &format!("cycle_tuple_length_{i}"),
            &[
                ("main.py", "import a\n"),
                ("a.py", &a),
                ("b.py", "import a\n\nprint(len(a.TYPES))\n"),
            ],
            "",
            limit,
        );
    }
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

#[test]
fn a_call_of_a_function_of_a_module() {
    same_as_cpython_files(
        "a_call_of_a_function_of_a_module",
        &[
            (
                "main.py",
                indoc! {"
        import m
        import n


        def main() -> None:
            print(m.f(1), m.f(1, c='z'), m.f(b=3, a=2), m.rest(1, 2, 'a'), m.kw(x=1, y=2), m.kwonly(k=2))
            t = [4, 5]
            u: list[int] = [1]
            print(m.kwonly(**{'k': 1}), m.neg(*u), m.rest(*t))
            print(n.m.f(7), list(map(m.sq, t)), sorted(t, key=m.neg), m.apply(m.sq, 3), m.apply(lambda x: x + 1, 3))
            m.inc()
            m.inc()
            print(m.count, m.get(), m.xs, n.use())


        main()
        print(m.f(1), m.sq(m.sq(2)), [m.sq(x) for x in range(3)], sum(m.sq(x) for x in range(3)))
        h = m.sq
        print(h(3), h is m.sq, m.sq == n.m.sq, h == m.neg)
        print(m.lam(2), m.alias(3), m.fs[0](4), m.maybe(1), m.maybe(0), m.pair()[1])
        r = m.maybe(1)
        if r is not None:
            print(r + 1)
        print(m.swap(1) + 1, m.swap('a') + 'b', m.kinds(m.xs))
        print(m.prt('a'))
    "},
            ),
            (
                "m.py",
                indoc! {"
        from typing import Callable, overload


        def f(a: int, b: int = 2, c: str = 'x') -> str:
            return f'{a} {b} {c}'


        def rest(*a: object) -> int:
            return len(a)


        def kw(**a: int) -> list[str]:
            return list(a)


        def kwonly(*, k: int) -> int:
            return k


        def sq(x: int) -> int:
            return x * x


        def neg(x: int) -> int:
            return -x


        def apply(g: Callable[[int], int], x: int) -> int:
            return g(x)


        count = 0
        xs: list[int] = []


        def inc() -> None:
            global count
            count += 1
            xs.append(count)


        def get() -> int:
            return count


        def maybe(x: int) -> int | None:
            return x if x else None


        def pair() -> tuple[int, str]:
            return 1, 'a'


        def kinds(x: list[int]) -> str:
            return 'k' + str(len(x))


        @overload
        def swap(x: int) -> int: ...
        @overload
        def swap(x: str) -> str: ...
        def swap(x: int | str) -> int | str:
            return x


        def prt(x: object) -> None:
            print('prt', x)


        lam: Callable[[int], int] = lambda x: x + 1
        alias = sq
        fs = [sq]
    "},
            ),
            (
                "n.py",
                indoc! {"
        import m


        def use() -> int:
            return m.sq(m.count)
    "},
            ),
        ],
    );
}

#[test]
fn a_function_of_a_module_is_an_operand_in_each_place_of_a_program() {
    same_as_cpython_files(
        "a_function_of_a_module_is_an_operand_in_each_place_of_a_program",
        &[
            (
                "main.py",
                indoc! {"
        from typing import ClassVar
        import m


        def outer(k: int) -> int:
            def inner(x: int) -> int:
                return m.add(x, k)
            return m.apply(inner, 2)


        class A:
            v: ClassVar[int] = m.add(1, 2)

            def __init__(self) -> None:
                self.x = m.add(3, 4)


        def dflt(x: int = m.add(5, 5)) -> int:
            return x


        print(outer(3), A.v, A().x, dflt())
        f = m.mk(4)
        print(f(1), m.mk(4)(2))
        m.add(1, 2)
        x, y = m.two()
        print(x, y, *m.two())
    "},
            ),
            (
                "m.py",
                indoc! {"
        from typing import Callable


        def add(a: int, b: int) -> int:
            return a + b


        def apply(f: Callable[[int], int], x: int) -> int:
            return f(x)


        def mk(k: int) -> Callable[[int], int]:
            def g(x: int) -> int:
                return x + k
            return g


        def two() -> tuple[int, int]:
            return 1, 2
    "},
            ),
        ],
    );
}

#[test]
fn a_function_of_a_module_gives_objects_of_its_classes() {
    same_as_cpython_files(
        "a_function_of_a_module_gives_objects_of_its_classes",
        &[
            (
                "main.py",
                indoc! {"
        import m


        class D:
            pass


        p = m.make(3)
        print(p.x, p, m.make(2) == m.make(2), type(p), m.name(p))
        m.move(p)
        print(p.x)
        print(m.area(m.circle(2.0)), m.azul(), m.azul().name, m.show(D) if False else '')
        with m.ctx() as c:
            print(c)
        try:
            m.err()
        except Exception as e:
            print(type(e), repr(e))
        raise m.mk()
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


        @dataclass
        class Circle:
            r: float


        @dataclass
        class Sq:
            r: float


        class Cor(Enum):
            AZUL = auto()


        class Ctx:
            def __enter__(self) -> int:
                return 4

            def __exit__(self, a: object, b: object, c: object) -> None:
                print('exit')


        class Er(Exception):
            pass


        def make(x: int) -> P:
            return P(x)


        def move(p: P) -> None:
            p.x += 1


        def name(p: object) -> str:
            return repr(p)


        def circle(r: float) -> Circle | Sq:
            return Circle(r) if r > 1 else Sq(r)


        def area(s: Circle | Sq) -> float:
            if isinstance(s, Circle):
                return 3 * s.r
            return s.r


        def azul() -> Cor:
            return Cor.AZUL


        def ctx() -> Ctx:
            return Ctx()


        def err() -> None:
            raise Er('a')


        def mk() -> Er:
            return Er('mk')


        def show(x: object) -> str:
            return 'a'
    "},
            ),
        ],
    );
}

#[test]
fn a_call_of_a_variable_of_a_module() {
    same_as_cpython_files(
        "a_call_of_a_variable_of_a_module",
        &[
            (
                "main.py",
                indoc! {"
        import m
        import n
        c = m.get()
        print(c(3).x, m.o(2), m.kl(5).x)
        print(n.o(1))
    "},
            ),
            (
                "m.py",
                indoc! {"
        class P:
            def __init__(self, x: int) -> None:
                self.x = x
            def __call__(self, y: int) -> int:
                return self.x + y
        def get() -> type[P]:
            return P
        def k2(y: int) -> int:
            return y
        o = P(1)
        kl: type[P] = P
    "},
            ),
            (
                "n.py",
                indoc! {"
        import m
        o = m.k2
    "},
            ),
        ],
    );
}

#[test]
fn the_traceback_of_a_call_of_a_function_of_a_module() {
    same_as_cpython_files(
        "the_traceback_of_a_call_of_a_function_of_a_module",
        &[
            (
                "main.py",
                indoc! {"
        import m


        def g(x: int) -> int:
            return m.f(
                x
            )


        print(g(0) + m.f(1))
    "},
            ),
            (
                "m.py",
                indoc! {"
        def f(x: int) -> int:
            return 1 // x
    "},
            ),
        ],
    );
}

#[test]
fn the_traceback_of_a_call_through_two_modules() {
    same_as_cpython_files(
        "the_traceback_of_a_call_through_two_modules",
        &[
            (
                "main.py",
                indoc! {"
        import a
        print((a
          .b
          .f(0)))
    "},
            ),
            (
                "a.py",
                indoc! {"
        import b
    "},
            ),
            (
                "b.py",
                indoc! {"
        def f(x: int) -> int:
            return 1 // x
    "},
            ),
        ],
    );
}

#[test]
fn the_type_error_of_a_function_of_a_module_names_the_function() {
    same_as_cpython_files(
        "the_type_error_of_a_function_of_a_module_names_the_function",
        &[
            (
                "main.py",
                indoc! {"
        import m
        d = {'a': 1}
        try:
            m.f(1, **d)
        except TypeError as e:
            print(e)
        xs: list[int] = [1, 2, 3]
        m.f(*xs[:0])
    "},
            ),
            (
                "m.py",
                indoc! {"
        def f(a: int, b: int = 1) -> None:
            pass
    "},
            ),
        ],
    );
}

#[test]
fn a_call_of_a_function_without_a_value_raises_before_the_arguments() {
    same_as_cpython_files(
        "a_call_of_a_function_without_a_value_raises_before_the_arguments",
        &[
            (
                "main.py",
                indoc! {"
        import oa
    "},
            ),
            (
                "oa.py",
                indoc! {"
        import ob


        def f(x: int) -> int:
            return x
    "},
            ),
            (
                "ob.py",
                indoc! {"
        import oa


        def g() -> int:
            print('g')
            return 1


        try:
            oa.f(g())
        except AttributeError as e:
            print(e)
        try:
            k = oa.f
        except AttributeError as e:
            print(e)
        try:
            oa.f(*[g()])
        except AttributeError as e:
            print(e)
        oa.f(g())
    "},
            ),
        ],
    );
}

#[test]
fn a_call_of_a_function_without_a_value_raises_before_an_argument_with_index() {
    same_as_cpython_files(
        "a_call_of_a_function_without_a_value_raises_before_an_argument_with_index",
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
        def f(x: 'b.I', y: int) -> int:
            return y
    "},
            ),
            (
                "b.py",
                indoc! {"
        import a
        class I:
            def __index__(self) -> int:
                return 1
        def g() -> int:
            print('g')
            return 1
        print(range(I(), g()))
        a.f(I(), g())
    "},
            ),
        ],
    );
}

#[test]
fn a_call_through_a_module_before_its_import_raises_name_error() {
    same_as_cpython_files(
        "a_call_through_a_module_before_its_import_raises_name_error",
        &[
            (
                "main.py",
                indoc! {"
        def g() -> int:
            print('g')
            return 1


        def h() -> int:
            return m.f(g())


        h()
        import m
    "},
            ),
            (
                "m.py",
                indoc! {"
        def f(x: int) -> int:
            return x
    "},
            ),
        ],
    );
}

#[test]
fn a_call_in_a_cycle_takes_the_last_def_that_ran() {
    same_as_cpython_files(
        "a_call_in_a_cycle_takes_the_last_def_that_ran",
        &[
            (
                "main.py",
                indoc! {"
        import a
        print(a.f(1))


        def g() -> int:
            return a.f(2)


        print(g(), list(map(a.f, [1])))
    "},
            ),
            (
                "a.py",
                indoc! {"
        def f(x: int) -> int:
            return x + 1


        import b


        def f(x: int) -> int:
            return x + 2
    "},
            ),
            (
                "b.py",
                indoc! {"
        import a


        def h() -> int:
            print('h')
            return 1


        print(a.f(h()), a.f(x=5), list(map(a.f, [1])))
    "},
            ),
        ],
    );
}

#[test]
fn a_call_in_a_cycle_before_every_def_raises_attribute_error() {
    same_as_cpython_files(
        "a_call_in_a_cycle_before_every_def_raises_attribute_error",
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


        def f(x: int) -> int:
            return x + 1


        def f(x: int) -> int:
            return x + 2
    "},
            ),
            (
                "b.py",
                indoc! {"
        import a


        def h() -> int:
            print('h')
            return 1


        print(a.f(h()))
    "},
            ),
        ],
    );
}

#[test]
fn a_function_may_end_in_a_call_of_a_function_of_never_of_a_module() {
    same_as_cpython_files(
        "a_function_may_end_in_a_call_of_a_function_of_never_of_a_module",
        &[
            (
                "main.py",
                indoc! {"
        import m


        def f(x: int) -> int:
            if x > 0:
                return 1
            m.fail('a')


        print(f(1))
        print(f(0))
    "},
            ),
            (
                "m.py",
                indoc! {"
        from typing import Never


        class E(Exception):
            pass


        def fail(s: str) -> Never:
            raise E(s)
    "},
            ),
        ],
    );
}

#[test]
fn a_recursion_through_two_modules_raises_recursion_error() {
    same_as_cpython_files(
        "a_recursion_through_two_modules_raises_recursion_error",
        &[
            (
                "main.py",
                indoc! {"
        import m


        def f(n: int) -> int:
            return m.g(f, n)


        try:
            f(0)
        except RecursionError as e:
            print(e, m.top[0])
    "},
            ),
            (
                "m.py",
                indoc! {"
        from typing import Callable

        top = [0]


        def g(f: Callable[[int], int], n: int) -> int:
            top[0] = n
            return f(n + 1)
    "},
            ),
        ],
    );
}

#[test]
fn a_local_hides_the_name_of_a_module() {
    same_as_cpython_files(
        "a_local_hides_the_name_of_a_module",
        &[
            (
                "main.py",
                indoc! {"
        import m
        def f(m: list[int]) -> None:
            m.append(1)
            print(m)
        f([])
        print([m.upper() for m in ['a']], m.upper())
    "},
            ),
            (
                "m.py",
                indoc! {"
        def upper() -> int:
            return 1
    "},
            ),
        ],
    );
}

/// The checker gives `a.f` the type of the last `def`.
#[test]
fn the_classes_of_a_module_in_each_place_of_a_program() {
    same_as_cpython_files(
        "module_class_forms",
        &[
            (
                "main.py",
                indoc! {"
                    from dataclasses import dataclass
                    import m


                    class C:
                        n = 9


                    class E(m.Base):
                        z: int

                        def __init__(self, x: int) -> None:
                            super().__init__(x)
                            self.z = x + 1

                        def nome(self) -> str:
                            return 'E' + super().nome() + m.Base.nome(self)


                    @dataclass
                    class Q(m.P):
                        c: m.Cor = m.Cor.VERDE


                    def mostra(b: m.Base, c: m.Cor | None = None) -> m.Base:
                        print(b.nome(), b.x, c)
                        return b


                    b = m.Base(3)
                    e = E(4)
                    mostra(b)
                    mostra(e, m.Cor.AZUL)
                    m.mostra(e)
                    print(C.n, m.C.n, m.C().n, m.C.__name__, m.C.__module__, m.C.__qualname__)
                    m.C.n = 5
                    m.C.n += 2
                    print(C.n, m.C.n, m.le())
                    print(isinstance(b, m.Base), isinstance(e, m.Base), isinstance(b, E), isinstance(e, (C, m.C, m.Base)))
                    print(issubclass(E, m.Base), issubclass(m.Base, E), issubclass(m.C, m.C))
                    print(m.P(1, 2), Q(1, 2), m.P(1, 2) == m.P(1, 2), Q(1, 2) == m.P(1, 2))
                    print(m.Cor.AZUL, repr(m.Cor.AZUL), m.Cor.AZUL.value, m.Cor(2), m.Cor['AZUL'], len(m.Cor))
                    print([c.name for c in m.Cor])
                    print(m.Base.cria(8).x, m.Base.soma(1, 2))
                    print(m.N(1, 'a'), m.N(1, 'a').b)
                    t: type[m.Base] = m.Base
                    print(t(5).nome(), t)
                    t = E
                    print(t(5).nome(), t)
                    print(m.C, E, type(b), type(b) is m.Base)
                    print(m.Peso.KG, m.Peso.KG + 1, m.Nome.A, m.Nome.A + 'x', m.Perm.R | m.Perm.W)
                    print(isinstance(m.Nome.A, m.Nome), isinstance(m.Peso.KG, m.Peso))
                    xs: list[m.P] = [m.P(i, i) for i in range(3)]
                    d: dict[m.Cor, m.P] = {m.Cor.AZUL: xs[1]}
                    print(xs, d)
                    u: 'm.P | None' = None
                    print(u)
                "},
            ),
            (
                "m.py",
                indoc! {"
                    from dataclasses import dataclass
                    from enum import Enum, IntEnum, StrEnum, Flag, auto
                    from typing import NamedTuple


                    class C:
                        n = 1


                    def le() -> int:
                        return C.n


                    class Base:
                        def __init__(self, x: int) -> None:
                            self.x = x

                        def nome(self) -> str:
                            return 'Base'

                        @classmethod
                        def cria(cls, x: int) -> 'Base':
                            return cls(x)

                        @staticmethod
                        def soma(a: int, b: int) -> int:
                            return a + b


                    @dataclass
                    class P:
                        x: int
                        y: int


                    class N(NamedTuple):
                        a: int
                        b: str


                    class Cor(Enum):
                        AZUL = auto()
                        VERDE = auto()


                    class Peso(IntEnum):
                        KG = 1


                    class Nome(StrEnum):
                        A = 'a'


                    class Perm(Flag):
                        R = auto()
                        W = auto()


                    def mostra(b: Base) -> None:
                        print('m', b.nome(), isinstance(b, Base))
                "},
            ),
        ],
    );
}

#[test]
fn the_attributes_and_the_special_methods_of_a_class_of_a_module() {
    same_as_cpython_files(
        "module_class_attrs",
        &[
            (
                "main.py",
                indoc! {"
                    import m


                    class D(m.C):
                        def h(self) -> int:
                            self._v += 1
                            return self._v + self.n


                    d = D()
                    print(d.h(), d.total, d)
                    d.total = 8
                    print(d.total, d._v, D.n, m.C.n)
                    m.C.n = 3
                    print(D.n, m.C().n)
                    print(m.conta())
                    c = m.Pilha()
                    c.push(1)
                    c.push(2)
                    print(len(c), c[0], [x for x in c], c == c, c + c, 2 in c)
                    with m.Ctx() as k:
                        print(k)
                "},
            ),
            (
                "m.py",
                indoc! {"
                    class C:
                        n = 1
                        _v: int

                        def __init__(self) -> None:
                            self._v = 0

                        @property
                        def total(self) -> int:
                            return self._v * 2

                        @total.setter
                        def total(self, v: int) -> None:
                            self._v = v

                        def __str__(self) -> str:
                            return f'<{self._v}>'


                    def conta() -> int:
                        return C.n


                    class Pilha:
                        def __init__(self) -> None:
                            self.xs: list[int] = []
                            self.i = 0

                        def push(self, x: int) -> None:
                            self.xs.append(x)

                        def __len__(self) -> int:
                            return len(self.xs)

                        def __getitem__(self, i: int) -> int:
                            return self.xs[i]

                        def __iter__(self) -> 'Pilha':
                            self.i = 0
                            return self

                        def __next__(self) -> int:
                            if self.i == len(self.xs):
                                raise StopIteration
                            self.i += 1
                            return self.xs[self.i - 1]

                        def __contains__(self, x: int) -> bool:
                            return x in self.xs

                        def __add__(self, o: 'Pilha') -> int:
                            return len(self) + len(o)


                    class Ctx:
                        def __enter__(self) -> int:
                            print('in')
                            return 4

                        def __exit__(self, a: object, b: object, c: object) -> None:
                            print('out')
                "},
            ),
        ],
    );
}

#[test]
fn an_exception_of_a_module() {
    same_as_cpython_files(
        "module_class_exc",
        &[
            (
                "main.py",
                indoc! {"
                    import m


                    class F(m.Erro):
                        pass


                    def f(n: int) -> None:
                        if n == 0:
                            raise m.Erro
                        if n == 1:
                            raise m.Erro('x')
                        if n == 2:
                            raise m.Outro(3) from m.Erro
                        if n == 3:
                            raise F('f')
                        if n == 4:
                            raise ValueError('v')


                    for i in range(6):
                        try:
                            f(i)
                        except (m.Outro, KeyError) as e:
                            print('outro', e)
                        except m.Erro as e:
                            print('erro', repr(e), e)
                        except ValueError as e:
                            print('valor', e)
                    raise m.Outro(7)
                "},
            ),
            (
                "m.py",
                indoc! {"
                    class Erro(Exception):
                        pass


                    class Outro(Exception):
                        def __init__(self, n: int) -> None:
                            super().__init__(f'n={n}')
                            self.n = n
                "},
            ),
        ],
    );
}

#[test]
fn the_traceback_of_an_exception_of_a_module() {
    same_as_cpython_files(
        "module_class_exc2",
        &[
            (
                "main.py",
                indoc! {"
                    import m


                    class F(m.Erro):
                        pass


                    try:
                        raise F('f')
                    except m.Erro:
                        raise m.Erro
                "},
            ),
            (
                "m.py",
                indoc! {"
                    class Erro(Exception):
                        pass
                "},
            ),
        ],
    );
}

#[test]
fn an_alias_of_a_builtin_exception_of_a_module() {
    same_as_cpython_files(
        "module_class_aliasexc",
        &[
            (
                "main.py",
                indoc! {"
                    import m


                    for i in range(3):
                        try:
                            if i == 0:
                                raise m.V('x')
                            elif i == 1:
                                raise m.V
                            raise m.W(3)
                        except m.W as e:
                            print('w', e)
                        except ValueError as e:
                            print(e)
                "},
            ),
            (
                "m.py",
                indoc! {"
                    class W(Exception):
                        pass


                    V = ValueError
                "},
            ),
        ],
    );
}

#[test]
fn a_base_without_a_value_in_a_cycle_raises_attribute_error() {
    same_as_cpython_files(
        "module_class_cyclebase",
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


                    class A:
                        def f(self) -> int:
                            return 1


                    print(b.g())
                "},
            ),
            (
                "b.py",
                indoc! {"
                    import a


                    def g() -> int:
                        return 1


                    class B(a.A):
                        pass
                "},
            ),
        ],
    );
}

#[test]
fn a_class_of_a_module_in_a_cycle_of_imports() {
    same_as_cpython_files(
        "module_class_cycleok",
        &[
            (
                "main.py",
                indoc! {"
                    import a
                    print(a.D().f(), a.D().g())
                "},
            ),
            (
                "a.py",
                indoc! {"
                    class A:
                        def f(self) -> int:
                            return 1


                    import b


                    class D(b.B):
                        def g(self) -> int:
                            return super().g() + 1
                "},
            ),
            (
                "b.py",
                indoc! {"
                    import a


                    class B(a.A):
                        def g(self) -> int:
                            return self.f() + 10
                "},
            ),
        ],
    );
}

#[test]
fn the_bases_of_a_class_come_from_two_modules() {
    same_as_cpython_files(
        "module_class_diamond",
        &[
            (
                "main.py",
                indoc! {"
                    import x
                    import y
                    import base
                    ks: list[base.B] = [x.X(), y.Y(), base.B()]
                    for k in ks:
                        print(k.nome(), type(k).__name__, k.__class__.__module__)
                    print(base.todos([x.X(), y.Y()]))
                "},
            ),
            (
                "x.py",
                indoc! {"
                    import base


                    class X(base.B):
                        def nome(self) -> str:
                            return 'X'
                "},
            ),
            (
                "y.py",
                indoc! {"
                    import base


                    class Y(base.B):
                        def nome(self) -> str:
                            return 'Y' + super().nome()
                "},
            ),
            (
                "base.py",
                indoc! {"
                    class B:
                        def nome(self) -> str:
                            return 'B'


                    def todos(bs: list[B]) -> list[str]:
                        return [b.nome() for b in bs]
                "},
            ),
        ],
    );
}

#[test]
fn the_annotations_of_a_def_name_a_class_that_a_module_lacks() {
    same_as_cpython_314_files(
        "module_class_anndef",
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


                    class A:
                        pass
                "},
            ),
            (
                "b.py",
                indoc! {"
                    import a


                    def d(s: str) -> int:
                        print(s)
                        return 1


                    def g(x: int = d('x'), y: 'a.A | None' = None, z: a.A | None = None) -> None:
                        pass
                "},
            ),
        ],
    );
}

#[test]
fn the_annotation_of_a_variable_names_a_class_that_a_module_lacks() {
    same_as_cpython_314_files(
        "module_class_annvar",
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


                    class A:
                        pass
                "},
            ),
            (
                "b.py",
                indoc! {"
                    import a


                    def d(s: str) -> None:
                        print(s)


                    def s() -> None:
                        print(x)


                    try:
                        x: a.A | None = d('val')
                    except AttributeError as e:
                        print(e)
                        s()
                "},
            ),
        ],
    );
}

#[test]
fn the_annotation_of_a_field_names_a_class_that_a_module_lacks() {
    same_as_cpython_314_files(
        "module_class_annfield",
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


                    class A:
                        pass
                "},
            ),
            (
                "b.py",
                indoc! {"
                    from dataclasses import dataclass
                    import a


                    def d(s: str) -> None:
                        print(s)


                    @dataclass
                    class K:
                        y: int = 1
                        x: a.A | None = d('val')
                        z: int = 2
                "},
            ),
        ],
    );
}

#[test]
fn the_annotations_of_a_method_name_a_class_that_a_module_lacks() {
    same_as_cpython_314_files(
        "module_class_annmethod",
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


                    class A:
                        pass
                "},
            ),
            (
                "b.py",
                indoc! {"
                    import a


                    class K:
                        def f(self, x: 'a.A') -> None:
                            pass

                        def g(
                            self,
                            x: list[a.A]
                        ) -> None:
                            pass
                "},
            ),
        ],
    );
}

#[test]
fn the_annotations_of_an_inner_def_name_a_class_that_a_module_lacks() {
    same_as_cpython_314_files(
        "module_class_anninner",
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


                    class A:
                        pass


                    print(b.f())
                "},
            ),
            (
                "b.py",
                indoc! {"
                    import a


                    def d(s: int) -> int:
                        print(s)
                        return s


                    def f() -> int:
                        z: a.A | None = None

                        def g(x: int = d(1), y: int = d(2), w: a.A | None = None) -> int:
                            return x + y
                        return g()


                    try:
                        f()
                    except AttributeError as e:
                        print(e)
                "},
            ),
        ],
    );
}

#[test]
fn an_alias_reads_the_classes_of_a_module() {
    same_as_cpython_files(
        "module_class_anntype",
        &[
            (
                "main.py",
                indoc! {"
                    import a
                    import b
                    print(b.k(None))
                "},
            ),
            (
                "a.py",
                indoc! {"
                    import b


                    class A:
                        pass
                "},
            ),
            (
                "b.py",
                indoc! {"
                    import a

                    type T = a.A


                    def k(x: T | None) -> str:
                        return 'k' if x is None else 'a'


                    try:
                        X = a.A | None
                    except AttributeError as e:
                        print(e)
                    try:
                        Y = list[a.A]
                    except AttributeError as e:
                        print(e)
                    L = a.A
                "},
            ),
        ],
    );
}

#[test]
fn the_types_of_a_module_in_annotations() {
    same_as_cpython_files(
        "module_class_typeforms",
        &[
            (
                "main.py",
                indoc! {"
                    import m


                    def f(x: m.Id, y: m.U, t: m.TD, p: m.T) -> m.Id:
                        print(x, y, t, p)
                        return x


                    f(m.mk(1), 's', {'a': 1}, 3)
                    m.use(m.K())


                    def g(p: m.P) -> int:
                        return p.f()


                    print(g(m.K()))
                "},
            ),
            (
                "m.py",
                indoc! {"
                    from typing import NewType, Protocol, TypedDict

                    Id = NewType('Id', int)
                    U = int | str
                    type T = int


                    class TD(TypedDict):
                        a: int


                    class P(Protocol):
                        def f(self) -> int: ...


                    class K:
                        def f(self) -> int:
                            return 3


                    def mk(x: int) -> Id:
                        return Id(x)


                    def use(p: P) -> None:
                        print(p.f())
                "},
            ),
        ],
    );
}

#[test]
fn the_fields_of_a_named_tuple_name_a_class_that_a_module_lacks() {
    same_as_cpython_314_files(
        "module_class_nt",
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


                    class A:
                        pass
                "},
            ),
            (
                "b.py",
                indoc! {"
                    from typing import NamedTuple
                    import a


                    class N(NamedTuple):
                        y: int
                        x: a.A
                "},
            ),
        ],
    );
}

/// A `ClassVar` of a dataclass that names a class that its module does not
/// have is a field in CPython.
#[test]
fn a_class_var_of_a_dataclass_names_a_class_of_a_module() {
    let b = indoc! {"
        from dataclasses import dataclass
        from typing import ClassVar
        import a


        @dataclass
        class K:
            x: int
            c: ClassVar[list[a.A] | None] = None


        print(K(1), K.c)
    "};
    let name = "a_class_var_of_a_dataclass_names_a_class_of_a_module";
    same_as_cpython_files(name, &[("main.py", b), ("a.py", "class A:\n    pass\n")]);
    let files = [
        ("main.py", "import a\n"),
        ("a.py", "import b\nclass A:\n    pass\n"),
        ("b.py", b),
    ];
    let name = "a_class_var_of_a_dataclass_names_a_class_of_a_module_1";
    let module = compile_file(&write_files(name, &files)).expect("the program to compile");
    let output = run_module(name, &module);
    stops_with_limit(
        &output,
        "",
        "",
        "the decorator of a dataclass reads a class that its module does not have yet",
    );
}

#[test]
fn a_named_tuple_with_a_class_of_a_module() {
    same_as_cpython_files(
        "module_class_nt2",
        &[
            (
                "main.py",
                indoc! {"
                    from typing import NamedTuple, ClassVar, Final
                    import m


                    class N(NamedTuple):
                        y: int
                        x: m.A


                    class Z:
                        k: ClassVar[m.A] = m.A()
                        w: ClassVar[m.A]


                    F: Final[m.A] = m.A()
                    print(N(1, m.A()).x.v, Z.k.v, F.v)
                "},
            ),
            (
                "m.py",
                indoc! {"
                    class A:
                        v = 1
                "},
            ),
        ],
    );
}

#[test]
fn a_literal_of_a_member_of_an_enum_of_a_module() {
    same_as_cpython_files(
        "module_class_literal",
        &[
            (
                "main.py",
                indoc! {"
                    from typing import Literal
                    import m


                    def f(c: Literal[m.Cor.X]) -> None:
                        print(c)


                    f(m.Cor.X)
                "},
            ),
            (
                "m.py",
                indoc! {"
                    from enum import Enum


                    class Cor(Enum):
                        X = 1
                        Y = 2
                "},
            ),
        ],
    );
}

#[test]
fn isinstance_reads_the_module_after_the_value() {
    same_as_cpython_files(
        "module_class_isorder",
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


                    class A:
                        pass
                "},
            ),
            (
                "b.py",
                indoc! {"
                    import a


                    def v() -> object:
                        print('v')
                        return 'x'


                    for k in range(2):
                        try:
                            if k == 0:
                                print(isinstance(v(), a.A))
                            else:
                                print(isinstance(v(), (str, a.A)))
                        except AttributeError as e:
                            print(e)
                "},
            ),
        ],
    );
}

#[test]
fn an_except_reads_each_class_of_a_module_before_the_tests() {
    same_as_cpython_files(
        "module_class_excorder",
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


                    class A(Exception):
                        pass
                "},
            ),
            (
                "b.py",
                indoc! {"
                    import a


                    try:
                        raise ValueError('q')
                    except (ValueError, a.A) as e:
                        print(e)
                "},
            ),
        ],
    );
}

#[test]
fn a_raise_reads_the_class_of_a_module_before_the_cause() {
    same_as_cpython_files(
        "module_class_raisem",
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


                    class A(Exception):
                        pass


                    b.f()
                "},
            ),
            (
                "b.py",
                indoc! {"
                    import a


                    def g() -> ValueError:
                        print('g')
                        return ValueError('x')


                    def f() -> None:
                        raise a.A from g()


                    try:
                        f()
                    except AttributeError as e:
                        print(e)
                    try:
                        raise a.A('x') from g()
                    except AttributeError as e:
                        print(e)
                "},
            ),
        ],
    );
}

#[test]
fn an_enum_of_a_module_in_a_cycle_of_imports() {
    same_as_cpython_files(
        "module_class_enumcycle",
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
                    from enum import Enum


                    class Cor(Enum):
                        X = 1


                    b.f()
                "},
            ),
            (
                "b.py",
                indoc! {"
                    import a


                    def p() -> int:
                        print('p')
                        return 1


                    def f() -> None:
                        for k in range(6):
                            try:
                                if k == 0:
                                    print(a.Cor(p()))
                                elif k == 1:
                                    print(a.Cor.X)
                                elif k == 2:
                                    print([c for c in a.Cor])
                                elif k == 3:
                                    print(a.Cor['X'], len(a.Cor))
                                elif k == 4:
                                    print(a.Cor.X in a.Cor)
                                else:
                                    print(a.Cor, a.Cor.__name__)
                            except AttributeError as e:
                                print('err', e)


                    f()
                "},
            ),
        ],
    );
}

#[test]
fn a_store_in_a_class_of_a_module_in_a_cycle_of_imports() {
    same_as_cpython_files(
        "module_class_storecycle",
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


                    class C:
                        n = 1

                        @staticmethod
                        def s(x: int) -> int:
                            return x

                        @classmethod
                        def c(cls, x: int) -> int:
                            return x

                        def i(self) -> int:
                            return 5


                    b.f()
                    print(C.n)
                "},
            ),
            (
                "b.py",
                indoc! {"
                    import a


                    def p(x: int) -> int:
                        print('p', x)
                        return x


                    def f() -> None:
                        for k in range(6):
                            try:
                                if k == 0:
                                    a.C.n = p(3)
                                elif k == 1:
                                    a.C.n += p(4)
                                elif k == 2:
                                    print(a.C.s(p(5)))
                                elif k == 3:
                                    print(a.C.c(p(6)))
                                elif k == 4:
                                    print(a.C().i(), a.C.i(a.C()))
                                else:
                                    print(issubclass(a.C, a.C))
                            except AttributeError as e:
                                print(e)


                    f()
                "},
            ),
        ],
    );
}

#[test]
fn a_class_through_a_module_before_its_import_raises_name_error() {
    same_as_cpython_files(
        "module_class_before",
        &[
            (
                "main.py",
                indoc! {"
                    def f() -> None:
                        print(m.C())


                    def g() -> None:
                        try:
                            raise ValueError('x')
                        except m.E:
                            pass


                    def h(x: object) -> bool:
                        return isinstance(x, m.C)


                    for k in range(3):
                        try:
                            if k == 0:
                                f()
                            elif k == 1:
                                g()
                            else:
                                h(1)
                        except NameError as e:
                            print(e)
                    import m
                    print(h(m.C()))
                "},
            ),
            (
                "m.py",
                indoc! {"
                    class C:
                        pass


                    class E(Exception):
                        pass
                "},
            ),
        ],
    );
}

#[test]
fn a_class_without_a_value_raises_before_an_argument_with_index() {
    same_as_cpython_files(
        "module_class_idx2",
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


                    class C:
                        n = 1
                "},
            ),
            (
                "b.py",
                indoc! {"
                    import a


                    class I:
                        def __index__(self) -> int:
                            print('index')
                            return 1


                    try:
                        print([1, 2, 3].index(1, I(), a.C.n))
                    except AttributeError as e:
                        print(e)


                    def f(n: int, c: object) -> int:
                        return 1


                    try:
                        print('abc'.center(I(), str(a.C)))
                    except AttributeError as e:
                        print(e)
                "},
            ),
        ],
    );
}

#[test]
fn the_traceback_of_a_method_of_a_class_of_a_module() {
    same_as_cpython_files(
        "module_class_tbclass",
        &[
            (
                "main.py",
                indoc! {"
                    import m


                    class D(m.C):
                        def f(self) -> int:
                            return super().f() // self.z()

                        def z(self) -> int:
                            return 0


                    print(D().g())
                "},
            ),
            (
                "m.py",
                indoc! {"
                    class C:
                        def f(self) -> int:
                            return 1

                        def g(self) -> int:
                            return self.f()
                "},
            ),
        ],
    );
}

#[test]
fn the_type_error_of_a_class_of_a_module() {
    same_as_cpython_files(
        "module_class_missing",
        &[
            (
                "main.py",
                indoc! {"
                    import m
                    c = m.C(1)
                    try:
                        print(c.y)
                    except AttributeError as e:
                        print(e)
                    d = {'x': 1}
                    print(m.C(**d).x)
                    e = {'z': 1}
                    print(m.C(**e).x)
                "},
            ),
            (
                "m.py",
                indoc! {"
                    class C:
                        def __init__(self, x: int) -> None:
                            self.x = x
                            if x > 1:
                                self.y = 1
                "},
            ),
        ],
    );
}

#[test]
fn an_alias_of_a_builtin_in_a_cycle_raises_attribute_error() {
    same_as_cpython_files(
        "module_alias",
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
                    V = ValueError
                    L = list
                    I = int
                    b.todos()
                "},
            ),
            (
                "b.py",
                indoc! {"
                    import a


                    def f(k: int) -> None:
                        if k == 0:
                            print(isinstance(KeyError(), a.V))
                        elif k == 1:
                            raise a.V('x')
                        elif k == 2:
                            raise a.V
                        else:
                            try:
                                raise ValueError('q')
                            except (ValueError, a.V) as e:
                                print('caught', e)


                    def todos() -> None:
                        for k in range(4):
                            try:
                                f(k)
                            except (AttributeError, ValueError) as e:
                                print(k, type(e), e)


                    todos()
                "},
            ),
        ],
    );
}

#[test]
fn a_function_of_a_module_with_defs_of_two_types_is_refused() {
    let overloads = indoc! {"
        from typing import overload
        import b


        @overload
        def f(x: int) -> int: ...
        @overload
        def f(x: str) -> str: ...
        def f(x: int | str) -> int | str:
            return x


        @overload
        def f(x: int) -> int: ...
        @overload
        def f(x: str) -> list[str]: ...
        def f(x: int | str) -> int | list[str]:
            return x if isinstance(x, int) else [x]
    "};
    let results = indoc! {"
        def f(x: int) -> list[int]:
            return [x]


        import b


        def f(x: int) -> list[str]:
            return [str(x)]
    "};
    for (name, a) in [("module_defs", results), ("module_overloads", overloads)] {
        let b = "import a\nprint(a.f(1))\n";
        let files = [("main.py", "import a\n"), ("a.py", a), ("b.py", b)];
        assert_eq!(
            unsupported_files(name, &files),
            "a function of a module with defs of two types"
        );
    }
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
    same_as(python_command(&link), name, &module, Input::default());
}

#[test]
fn a_submodule_takes_the_name_of_a_builtin() {
    same_as_cpython_files(
        "submodule_builtin",
        &[
            (
                "main.py",
                indoc! {"
                    import p.filter
                    from p import filter
                    from p.filter import keep
                    from p.other import evens

                    print(p.filter.keep(3), filter.keep(4), keep(5))
                    print(evens([1, 2, 3, 4]), p.total([1, 2]))
                "},
            ),
            (
                "p/__init__.py",
                indoc! {"
                    def total(xs: list[int]) -> int:
                        return sum(xs)
                "},
            ),
            (
                "p/filter.py",
                indoc! {"
                    def keep(n: int) -> bool:
                        return n % 2 == 0
                "},
            ),
            (
                "p/other.py",
                indoc! {"
                    from p.filter import keep


                    def evens(xs: list[int]) -> list[int]:
                        return list(filter(keep, xs))
                "},
            ),
        ],
    );
}

/// Asserts that the program of `files` prints `stdout`, then stops with the
/// limit `limit`.
fn stops_with(name: &str, files: &[(&str, &str)], stdout: &str, limit: &str) {
    let module = compile_file(&write_files(name, files)).expect("the program to compile");
    stops_with_limit(&run_module(name, &module), stdout, "", limit);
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
        "list index out of range\n",
        "the program imports again a module whose code raised an exception",
    );
}

/// The checker gives `x` of `a` its type at the end of `a`.
#[test]
fn a_read_in_a_cycle_of_a_value_of_another_type_stops_the_program() {
    let text = "the variable of the module has a value of another type than the checker gives it";
    let (none, str) = ("x = None\nimport b\nx = 5\n", "x = 'a'\nimport b\nx = 5\n");
    let (attribute, variable) = ("import a\nprint(a.x)\n", "from a import x\nprint(x)\n");
    for (name, a, b) in [
        ("module_stale_none", none, attribute),
        ("module_stale_str", str, attribute),
        ("from_stale_none", none, variable),
        ("from_stale_str", str, variable),
    ] {
        stops_with(
            name,
            &[("main.py", "import a\n"), ("a.py", a), ("b.py", b)],
            "",
            text,
        );
    }
}

#[test]
fn an_import_outside_what_the_compiler_covers_has_its_own_message() {
    let cases: &[(&[(&str, &str)], &str)] = &[
        (
            &[("main.py", "import m\n"), ("m.py", "import main\n")],
            "an import of the main file",
        ),
        (
            &[("main.py", "import p.__init__\n"), ("p/__init__.py", "")],
            "an import of __init__",
        ),
        (
            &[
                ("main.py", "import p.x\n"),
                (
                    "p/__init__.py",
                    indoc! {"
                    def x() -> None:
                        pass
                "},
                ),
                ("p/x.py", ""),
            ],
            "a name of an import and of a function",
        ),
        (
            &[
                ("main.py", "import p.max\n"),
                ("p/__init__.py", "def f() -> int:\n    return max(1, 2)\n"),
                ("p/max.py", ""),
            ],
            "an import of a submodule with this name",
        ),
        (
            &[
                ("main.py", "import p.__doc__\n"),
                ("p/__init__.py", ""),
                ("p/__doc__.py", ""),
            ],
            "an import of a submodule with this name",
        ),
        (
            &[
                ("main.py", "from p import x\n"),
                ("p/__init__.py", "x = 1\n"),
                ("p/x/y.py", ""),
            ],
            "an import of a namespace package",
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
        // The file hides the module of the library, as the checker reads it.
        (
            &[
                ("main.py", "import re\n\nprint(re.compile('a'))\n"),
                ("re.py", "def compile(p: str) -> str:\n    return p\n"),
            ],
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
        from typing import NewType
        import math


        class C:
            n = 1


        class Dois:
            n = 1


        class Dois:
            n = 2


        def f() -> int:
            return 1


        c = C()
        x: int = 1
        xs = [1]
        xs = ['a']
        mixed = ('a', 1)
        mixed = tuple(['a'])
        repeated = ('a',) if f() == 1 else [1, 2, 3]
        repeated = ('b',) if f() == 1 else ('b', 'c')
        Id = NewType('Id', int)
        print(math.pi)
    "};
    for (i, (code, what)) in [
        ("print(m)", "a name of an import as a value"),
        ("print(m.f)", "print of a function"),
        ("print(m.Dois())", "a class as a value"),
        (
            "class D(m.Dois):\n    pass",
            "a base with two `class` statements",
        ),
        ("print(m.Id)", "a type of a module"),
        ("print(m.math)", "a name that a module imports"),
        (
            "print(m.xs)",
            "a variable of a module with values of two types",
        ),
        (
            "print(m.mixed)",
            "a variable of a module with values of two types",
        ),
        (
            "print(m.repeated)",
            "a variable of a module with values of two types",
        ),
        ("print(m.__doc__)", "this attribute of a module"),
        ("m.x = 2", "this target"),
        ("del m.x", "a del of this target"),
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
fn a_protocol_takes_the_classes_of_every_module() {
    same_as_cpython_files(
        "module_protocol_two",
        &[
            (
                "main.py",
                indoc! {"
                    import forma
                    import formas


                    class Meu:
                        def area(self) -> float:
                            return 9.0

                        def soma(self, o: forma.Forma) -> forma.Ponto:
                            return forma.Ponto(int(self.area() + o.area()))

                        def __len__(self) -> int:
                            return 7


                    class Nada:
                        def area(self) -> str:
                            return 'x'


                    def mostra(f: forma.Forma, k: object) -> None:
                        print(f.area(), f.soma(f).x, len(f), isinstance(k, Nada))


                    fs: list[forma.Forma] = [Meu(), formas.Quadrado(3), forma.Base()]
                    for f in fs:
                        mostra(f, f)
                        print(forma.total([f, f]), type(f))
                    forma.xs.append(Meu())
                    print(forma.todas(), formas.junta(Meu(), formas.Quadrado(2)))
                "},
            ),
            (
                "forma.py",
                indoc! {"
                    from typing import Protocol


                    class Ponto:
                        def __init__(self, x: int) -> None:
                            self.x = x


                    class Forma(Protocol):
                        def area(self) -> float: ...

                        def soma(self, o: 'Forma', /) -> Ponto: ...

                        def __len__(self) -> int: ...


                    class Base:
                        def area(self) -> float:
                            return 1.5

                        def soma(self, o: Forma) -> Ponto:
                            return Ponto(len(o))

                        def __len__(self) -> int:
                            return 2


                    def total(fs: list[Forma]) -> float:
                        t = 0.0
                        for f in fs:
                            t += f.area()
                        return t


                    xs: list[Forma] = []


                    def todas() -> list[float]:
                        return [x.area() for x in xs]
                "},
            ),
            (
                "formas.py",
                indoc! {"
                    import forma


                    class Quadrado(forma.Base):
                        def __init__(self, n: int) -> None:
                            self.n = n

                        def area(self) -> float:
                            return float(self.n * self.n)


                    def junta(a: forma.Forma, b: forma.Forma) -> int:
                        return a.soma(b).x
                "},
            ),
        ],
    );
}

#[test]
fn the_special_methods_of_a_protocol_of_a_module() {
    same_as_cpython_files(
        "module_protocol_ops",
        &[
            (
                "main.py",
                indoc! {"
                    import p


                    class V:
                        def __init__(self, n: int) -> None:
                            self.n = n

                        def __add__(self, o: int) -> int:
                            return self.n + o

                        def __lt__(self, o: object) -> bool:
                            return True

                        def __call__(self, x: int) -> str:
                            return 'v' * x


                    def dobra(x: int) -> str:
                        return str(2 * x)


                    print(p.mais(V(2)), p.mais(3), p.chama(V(1)), p.chama(dobra))
                    print(p.q(V(5)))
                "},
            ),
            (
                "p.py",
                indoc! {"
                    from typing import Protocol


                    class Mais(Protocol):
                        def __add__(self, o: int, /) -> int: ...


                    class Chama(Protocol):
                        def __call__(self, x: int, /) -> str: ...


                    def mais(m: Mais) -> int:
                        return m + 1


                    def chama(c: Chama) -> str:
                        return c(3)


                    def q(m: Mais) -> int:
                        return m + 10
                "},
            ),
        ],
    );
}

#[test]
fn the_traceback_of_a_call_through_a_protocol_of_a_module() {
    same_as_cpython_files(
        "module_protocol_tb",
        &[
            (
                "main.py",
                indoc! {"
                    import p


                    class A:
                        def f(self) -> int:
                            return 1 // len([0][1:])


                    p.g(A())
                "},
            ),
            (
                "p.py",
                indoc! {"
                    from typing import Protocol


                    class Q(Protocol):
                        def f(self) -> int: ...


                    def g(q: Q) -> None:
                        print(q.f())
                "},
            ),
        ],
    );
}

#[test]
fn a_name_from_a_module_in_each_place_of_a_program() {
    same_as_cpython_files(
        "from_forms",
        &[
            (
                "main.py",
                indoc! {"
                    from dataclasses import dataclass
                    from m import f, g as h, C, P, Cor, Erro, cria, some, muitos
                    from m import C as D
                    import m


                    @dataclass
                    class Q(P):
                        z: int = 3


                    class E(C):
                        def nome(self) -> str:
                            return 'E' + super().nome() + C.nome(self)


                    def usa(c: C, cor: Cor = Cor.AZUL) -> C:
                        print(c.nome(), cor, f(2), h())
                        return D(5)


                    print(f(1), h(), h('b'), f(x=3), some(1, 2, 3), some(*[1, 2]), some(), muitos(a=1, b='x'))
                    print(C, D is C, C is m.C, D(1).x, isinstance(usa(E(1)), D), isinstance(E(2), (P, C)), issubclass(E, D))
                    print(P(1, 2), Q(1, 2), P(1, 2) == P(1, 2), [P(i, i) for i in range(2)])
                    print(Cor.AZUL, Cor(2), Cor['AZUL'], len(Cor), [c.name for c in Cor])
                    print(C.n, C.cria(4).x, C.soma(1, 2))
                    C.n = 7
                    D.n += 1
                    print(m.C.n, C.n, m.le())
                    try:
                        raise Erro('a')
                    except (ValueError, Erro) as e:
                        print(repr(e), type(e))
                    k = f
                    print(k(4), sorted([3, 1], key=f), list(map(h, ['x'])), f is m.f)
                    t: type[C] = D
                    print(t(3).x, cria(t).x)


                    def local(f: int) -> int:
                        return f + 1


                    print(local(1), [f for f in range(2)])
                    raise Erro('fim')
                "},
            ),
            (
                "m.py",
                indoc! {"
                    from dataclasses import dataclass
                    from enum import Enum


                    def f(x: int) -> int:
                        return -x


                    def g(s: str = 'g') -> str:
                        return s * 2


                    def some(*xs: int) -> int:
                        return sum(xs)


                    def muitos(**kw: object) -> int:
                        return len(kw)


                    class C:
                        n = 1

                        def __init__(self, x: int) -> None:
                            self.x = x

                        def nome(self) -> str:
                            return 'C'

                        @classmethod
                        def cria(cls, x: int) -> 'C':
                            return cls(x)

                        @staticmethod
                        def soma(a: int, b: int) -> int:
                            return a + b


                    def le() -> int:
                        return C.n


                    def cria(c: type[C]) -> C:
                        return c(9)


                    @dataclass
                    class P:
                        x: int
                        y: int


                    class Cor(Enum):
                        AZUL = 1
                        VERDE = 2


                    class Erro(Exception):
                        pass
                "},
            ),
        ],
    );
}

#[test]
fn a_module_gives_the_names_that_it_imports() {
    same_as_cpython_files(
        "from_reexport",
        &[
            (
                "main.py",
                indoc! {"
                    from n import f, C as K, o, o2
                    import n

                    print(f(), K(), o.f(), o2.C.x, n.f(), n.C.x, n.o.C.x)
                    print(isinstance(n.C(), K), n.f is f)
                    y: n.C = K()


                    class Z(n.C):
                        pass


                    print(Z.x)
                    try:
                        raise n.E
                    except n.E as e:
                        print(repr(e))
                "},
            ),
            (
                "n.py",
                indoc! {"
                    import o
                    import o as o2
                    from o import f, C, E
                "},
            ),
            (
                "o.py",
                indoc! {"
                    def f() -> int:
                        return 1


                    class C:
                        x = 3

                        def __repr__(self) -> str:
                            return 'C!'


                    class E(Exception):
                        pass
                "},
            ),
        ],
    );
}

#[test]
fn an_import_takes_a_module_that_a_module_imports() {
    same_as_cpython_files(
        "from_mod_in_from",
        &[
            (
                "main.py",
                indoc! {"
                    from n import o
                    from n import o as p

                    print(o.x, p.x, o.f())
                "},
            ),
            (
                "n.py",
                indoc! {"
                    import o
                "},
            ),
            (
                "o.py",
                indoc! {"
                    x = 3


                    def f() -> int:
                        return x
                "},
            ),
        ],
    );
}

#[test]
fn the_types_of_a_module_by_their_names() {
    same_as_cpython_files(
        "from_types",
        &[
            (
                "main.py",
                indoc! {"
                    from typing import Iterable
                    from m import Num, Id as I, TD, Par, Tem, T2, L
                    import m


                    class A:
                        def nome(self) -> str:
                            return 'a'


                    class TD2(TD):
                        z: int


                    def f(x: Num, y: I, t: Tem, p: Par, l: L) -> TD:
                        print(x, y, t.nome(), p, l)
                        return TD(a=1)


                    d = f(1.5, I(3), A(), (1, 'a'), [1])
                    print(d, d['a'], TD, TD2(a=1, z=2))
                    z: T2 = 'a'
                    print(z)
                    g = TD
                    print(g)
                "},
            ),
            (
                "m.py",
                indoc! {"
                    from typing import NewType, Protocol, TypedDict

                    Num = int | float
                    Id = NewType('Id', int)
                    Par = tuple[int, str]
                    L = list[int]
                    type T2 = int | str


                    class TD(TypedDict):
                        a: int


                    class Tem(Protocol):
                        def nome(self) -> str: ...
                "},
            ),
        ],
    );
}

#[test]
fn the_special_forms_of_the_names_from_a_module() {
    same_as_cpython_files(
        "from_generic",
        &[
            (
                "main.py",
                indoc! {"
                    from m import prim, ov, Cont, Pt, aplica, tam as prim2
                    print(ov(1), ov('a'), prim([3, 4]))
                    with Cont() as c:
                        print(c.x)
                    a, b = Pt(1, 2)
                    print(a, b, Pt(3, 4), aplica(prim2, 'abc'))


                    def f() -> Pt:
                        return Pt(8, 9)


                    print(f())
                "},
            ),
            (
                "m.py",
                indoc! {"
                    from typing import Callable, NamedTuple, overload


                    def prim(xs: list[int]) -> int:
                        return xs[0]


                    def tam(s: str) -> int:
                        return len(s)


                    def aplica(f: Callable[[str], int], s: str) -> int:
                        return f(s)


                    @overload
                    def ov(x: int) -> int: ...
                    @overload
                    def ov(x: str) -> str: ...
                    def ov(x: int | str) -> int | str:
                        return x


                    class Pt(NamedTuple):
                        x: int
                        y: int


                    class Cont:
                        def __enter__(self) -> 'Cont':
                            self.x = 1
                            return self

                        def __exit__(self, a: object, b: object, c: object) -> None:
                            print('fim')
                "},
            ),
        ],
    );
}

#[test]
fn an_import_from_a_module_loads_it_first() {
    same_as_cpython_files(
        "from_order",
        &[
            (
                "main.py",
                indoc! {"
                    print('main')
                    from a import f, g
                    from b import h
                    print(f(), g(), h())
                "},
            ),
            (
                "a.py",
                indoc! {"
                    print('a')
                    import b


                    def f() -> int:
                        return 1


                    print('a2')


                    def g() -> int:
                        return b.h()
                "},
            ),
            (
                "b.py",
                indoc! {"
                    print('b')


                    def h() -> int:
                        return 2
                "},
            ),
        ],
    );
}

#[test]
fn a_name_goes_through_a_chain_of_modules() {
    same_as_cpython_files(
        "from_chain",
        &[
            (
                "main.py",
                indoc! {"
                    from a import x1
                    print(x1())
                "},
            ),
            (
                "a.py",
                indoc! {"
                    from b import x1
                "},
            ),
            (
                "b.py",
                indoc! {"
                    from c import x1
                "},
            ),
            (
                "c.py",
                indoc! {"
                    print('c')


                    def x1() -> str:
                        return __name__
                "},
            ),
        ],
    );
}

#[test]
fn a_name_that_a_module_fails_to_import_raises_import_error() {
    same_as_cpython_files(
        "from_chainmissing",
        &[
            (
                "main.py",
                indoc! {"
                    from a import x1
                "},
            ),
            (
                "a.py",
                indoc! {"
                    try:
                        from b import x1
                    except ImportError as e:
                        print('a', e)
                "},
            ),
            (
                "b.py",
                indoc! {"
                    import math

                    if math.pi < 3:

                        def x1() -> int:
                            return 1


                    x2 = 3
                "},
            ),
        ],
    );
}

#[test]
fn the_import_error_of_a_name_without_a_value() {
    same_as_cpython_files(
        "from_cond",
        &[
            (
                "main.py",
                indoc! {"
                    try:
                        from m import fa
                    except ImportError as e:
                        print(e, repr(e))
                    x = 1; from m import (
                        fb, fa,
                        fc)
                "},
            ),
            (
                "m.py",
                indoc! {"
                    import math


                    def fb() -> int:
                        return 1


                    if math.pi < 3:

                        def fa() -> int:
                            return 2


                    def fc() -> int:
                        return 3
                "},
            ),
        ],
    );
}

#[test]
fn the_names_before_the_one_that_fails_have_a_value() {
    same_as_cpython_files(
        "from_partial",
        &[
            (
                "main.py",
                indoc! {"
                    def usa() -> int:
                        return fb()


                    def usa2() -> int:
                        return fa()


                    try:
                        print(usa())
                    except NameError as e:
                        print(e)
                    try:
                        from m import fb, fa
                    except ImportError:
                        print(usa())
                    print(usa2())
                "},
            ),
            (
                "m.py",
                indoc! {"
                    import math


                    def fb() -> int:
                        return 1


                    if math.pi < 3:

                        def fa() -> int:
                            return 2
                "},
            ),
        ],
    );
}

#[test]
fn each_use_of_a_name_before_its_import_raises_name_error() {
    same_as_cpython_files(
        "from_unbound",
        &[
            (
                "main.py",
                indoc! {"
                    from typing import Callable
                    import math


                    def a() -> None:
                        print(C)


                    def b() -> None:
                        f(print('arg'))


                    def c() -> None:
                        print(isinstance(print('v'), C))


                    def d() -> None:
                        raise C


                    def e() -> None:
                        C.n = int(str(print('val'))[:0] + '1')


                    def f2() -> None:
                        s(*[1], print('arg'))


                    def g() -> None:
                        s(1, print('arg'))


                    def h() -> None:
                        print(N(len(str(print('arg')))))


                    def i() -> None:
                        print(T(x=len(str(print('arg')))))


                    def j() -> None:
                        try:
                            raise ValueError
                        except C:
                            pass


                    def k() -> None:
                        print(C.n, C(print('arg')))


                    def l() -> None:
                        print(list(map(f, [1])))


                    def m2() -> None:
                        print(Cor.A)


                    def n() -> None:
                        print(Cor(1))


                    def o() -> None:
                        print(mm.f(print('arg')))


                    def p() -> None:
                        print(T)


                    def q() -> None:
                        print(issubclass(C, C))


                    def r() -> None:
                        print(C.sm(print('arg')))


                    def ss() -> None:
                        print(D(1))


                    fs: list[Callable[[], None]] = [a, b, c, d, e, f2, g, h, i, j, k, l, m2, n, o, p, q, r, ss]
                    for y in fs:
                        try:
                            y()
                        except NameError as ex:
                            print(ex)
                    if math.pi < 4:
                        from m import C, f, s, N, T, Cor, D
                        from k import mm
                    for y in fs:
                        try:
                            y()
                        except Exception as ex:
                            print(type(ex), ex)
                "},
            ),
            (
                "m.py",
                indoc! {"
                    from dataclasses import dataclass
                    from enum import Enum
                    from typing import NewType, TypedDict

                    N = NewType('N', int)


                    class T(TypedDict):
                        x: int


                    class Cor(Enum):
                        A = 1


                    @dataclass
                    class D:
                        x: int


                    class C(Exception):
                        n = 2

                        @staticmethod
                        def sm(x: object) -> int:
                            return 3


                    def f(x: object) -> int:
                        return 1


                    def s(*xs: object) -> int:
                        return len(xs)
                "},
            ),
            (
                "k.py",
                indoc! {"
                    import m as mm
                "},
            ),
        ],
    );
}

#[test]
fn a_call_before_the_import_raises_before_its_arguments() {
    same_as_cpython_files(
        "from_idx",
        &[
            (
                "main.py",
                indoc! {"
                    import math


                    class I:
                        def __index__(self) -> int:
                            print('idx')
                            return 1


                    def h() -> str:
                        return rep('a', [1, 2][I()])


                    def h2() -> int:
                        return soma(abs(len('a')), y=[1, 2][I()])


                    try:
                        h()
                    except NameError as e:
                        print(e)
                    try:
                        h2()
                    except NameError as e:
                        print(e)
                    from m import rep, soma
                    print(h(), h2())
                "},
            ),
            (
                "m.py",
                indoc! {"
                    def rep(x: str, n: int) -> str:
                        return x * n


                    def soma(x: int, y: int) -> int:
                        return x + y
                "},
            ),
        ],
    );
}

#[test]
fn the_type_error_of_a_function_from_a_module() {
    same_as_cpython_files(
        "from_callerr",
        &[
            (
                "main.py",
                indoc! {"
                    from m import C, f
                    fs: list[object] = []
                    try:
                        print(f(*fs))
                    except TypeError as e:
                        print(e)
                    try:
                        print(C(*fs))
                    except TypeError as e:
                        print(e)
                    f(*fs)
                "},
            ),
            (
                "m.py",
                indoc! {"
                    def f(x: object) -> int:
                        return 1


                    class C:
                        def __init__(self, x: object) -> None:
                            pass
                "},
            ),
        ],
    );
}

#[test]
fn the_recursion_error_of_a_function_from_a_module() {
    same_as_cpython_files(
        "from_recursion",
        &[
            (
                "main.py",
                indoc! {"
                    from m import f
                    print(f(900))
                    f(5000)
                "},
            ),
            (
                "m.py",
                indoc! {"
                    def f(n: int) -> int:
                        return 0 if n == 0 else 1 + f(n - 1)
                "},
            ),
        ],
    );
}

#[test]
fn an_import_error_in_a_cycle_is_a_context() {
    same_as_cpython_files(
        "from_cyclectx",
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
                    from b import g


                    def f() -> int:
                        return 1
                "},
            ),
            (
                "b.py",
                indoc! {"
                    def g() -> int:
                        return 2


                    try:
                        from a import f
                    except ImportError:
                        raise ValueError('x')
                "},
            ),
        ],
    );
}

#[test]
fn the_names_of_modules_in_a_cycle_of_imports() {
    same_as_cpython_files(
        "from_cycleok",
        &[
            (
                "main.py",
                indoc! {"
                    from a import fa, A
                    print(fa(3), A().b())
                "},
            ),
            (
                "a.py",
                indoc! {"
                    import b


                    def fa(n: int) -> int:
                        return 0 if n == 0 else b.fb(n - 1)


                    class A:
                        def b(self) -> str:
                            return 'A' + b.B().s()
                "},
            ),
            (
                "b.py",
                indoc! {"
                    import a


                    def fb(n: int) -> int:
                        from_a = a.fa
                        return from_a(n)


                    class B:
                        def s(self) -> str:
                            return 'B' + str(a.fa(0))
                "},
            ),
        ],
    );
}

#[test]
fn the_import_error_of_a_module_with_a_name_of_the_library() {
    same_as_cpython_files(
        "from_stdlib",
        &[
            (
                "main.py",
                indoc! {"
                    try:
                        from queue import g
                    except ImportError as e:
                        print(e)
                    from queue import g
                "},
            ),
            (
                "queue.py",
                indoc! {"
                    import math

                    if math.pi < 3:

                        def g() -> int:
                            return 1
                "},
            ),
        ],
    );
}

#[test]
fn the_import_error_of_a_private_name_suggests_another() {
    same_as_cpython_files(
        "from_underscore",
        &[
            (
                "main.py",
                indoc! {"
                    from m import _fa
                "},
            ),
            (
                "m.py",
                indoc! {"
                    import math

                    if math.pi < 3:

                        def _fa() -> int:
                            return 1


                    def _fb() -> int:
                        return 1
                "},
            ),
        ],
    );
}

#[test]
fn the_import_error_suggests_a_name_that_a_finally_assigns() {
    same_as_cpython_files(
        "from_finally",
        &[
            (
                "main.py",
                indoc! {"
                    import m

                    try:
                        from m import fa
                    finally:
                        m.fim()
                "},
            ),
            (
                "m.py",
                indoc! {"
                    import math

                    if math.pi < 3:

                        def fa() -> int:
                            return 1

                    fc = 0
                    del fc


                    def fim() -> None:
                        global fc
                        fc = 1
                "},
            ),
        ],
    );
}

#[test]
fn the_import_error_of_a_module_that_another_module_imports() {
    same_as_cpython_files(
        "from_samefail",
        &[
            (
                "main.py",
                indoc! {"
                    try:
                        from m import f
                    except ValueError as e:
                        print(e)
                    try:
                        import k
                    except ImportError as e:
                        print('k', e)
                    import k2
                "},
            ),
            (
                "m.py",
                indoc! {"
                    def f() -> int:
                        return 1


                    raise ValueError('a')
                "},
            ),
            (
                "k.py",
                indoc! {"
                    from o import z
                "},
            ),
            (
                "k2.py",
                indoc! {"
                    from o import zz
                "},
            ),
            (
                "o.py",
                indoc! {"
                    import math

                    if math.pi < 3:

                        def z() -> int:
                            return 1

                        def zz() -> int:
                            return 1
                "},
            ),
        ],
    );
}

#[test]
fn a_protocol_by_its_name_from_a_module() {
    same_as_cpython_files(
        "from_protobase",
        &[
            (
                "main.py",
                indoc! {"
                    from m import Forma


                    class Q:
                        def area(self) -> float:
                            return 2.0


                    def dobro(f: Forma) -> float:
                        return f.area() * 2


                    print(dobro(Q()))
                "},
            ),
            (
                "m.py",
                indoc! {"
                    from typing import Protocol


                    class Forma(Protocol):
                        def area(self) -> float: ...
                "},
            ),
        ],
    );
}

#[test]
fn an_import_from_a_module_outside_what_the_compiler_covers_is_refused() {
    let cases: &[(&[(&str, &str)], &str)] = &[
        (
            &[
                (
                    "main.py",
                    indoc! {"
                    import m
                    from m import x
                    print(x)
                "},
                ),
                (
                    "m.py",
                    indoc! {"
                    x = [1]
                    x = ['a']
                "},
                ),
            ],
            "a variable of a module with values of two types",
        ),
        (
            &[
                ("main.py", "import a\n"),
                (
                    "a.py",
                    indoc! {"
                    class B:
                        pass


                    class C:
                        pass


                    D = B
                    import b
                    D = C
                "},
                ),
                (
                    "b.py",
                    indoc! {"
                    from a import D
                    print(D())
                "},
                ),
            ],
            "a variable of a module with values of two types",
        ),
        (
            &[
                (
                    "main.py",
                    indoc! {"
                    from m import x
                    x = 3
                    print(x)
                "},
                ),
                ("m.py", "x = 3\n"),
            ],
            "a name of an import and of a variable",
        ),
        (
            &[
                (
                    "main.py",
                    indoc! {"
                    from m import x


                    def f() -> None:
                        global x
                        x = 4


                    f()
                    print(x)
                "},
                ),
                ("m.py", "x = 3\n"),
            ],
            "a name of an import and of a variable",
        ),
        (
            &[
                (
                    "main.py",
                    indoc! {"
                    from m import x
                    print(x)
                "},
                ),
                ("m.py", "x = None\n"),
            ],
            "an import of this name of a module",
        ),
        (
            &[
                ("main.py", "from m import f\n"),
                (
                    "m.py",
                    indoc! {"
                    def f() -> int:
                        return 1
                    def f() -> int:
                        return 2
                "},
                ),
            ],
            "an import of a function with more than one def",
        ),
        (
            &[
                ("main.py", "from m import f\n"),
                (
                    "m.py",
                    indoc! {"
                    if True:
                        for i in range(2):
                            def f(x: int = i) -> int:
                                return x
                "},
                ),
            ],
            "an import of a function with a def in a loop",
        ),
        (
            &[
                ("main.py", "from m import C\n"),
                (
                    "m.py",
                    indoc! {"
                    class C:
                        pass
                    class C:
                        x = 1
                "},
                ),
            ],
            "an import of a name of two classes",
        ),
        (
            &[
                ("main.py", "from m import *\n"),
                (
                    "m.py",
                    indoc! {"
                    def f() -> int:
                        return 1
                "},
                ),
            ],
            "an import of every name",
        ),
        (
            &[("main.py", "from m import __name__ as n\n"), ("m.py", "")],
            "an import of this name of a module",
        ),
        (
            &[
                ("main.py", "from a import x\n"),
                ("a.py", "from b import x\n"),
                ("b.py", "from a import x\n"),
            ],
            "an import of a name that no module defines",
        ),
        (
            &[
                (
                    "main.py",
                    indoc! {"
                    from m import f
                    def f() -> int:
                        return 1
                "},
                ),
                (
                    "m.py",
                    indoc! {"
                    def f() -> int:
                        return 1
                "},
                ),
            ],
            "a name of an import and of a function",
        ),
        (
            &[
                (
                    "main.py",
                    indoc! {"
                    from m import f
                    del f
                "},
                ),
                (
                    "m.py",
                    indoc! {"
                    def f() -> int:
                        return 1
                "},
                ),
            ],
            "a del of this target",
        ),
    ];
    for (i, (files, what)) in cases.iter().enumerate() {
        assert_eq!(
            unsupported_files(&format!("from_refused_{i}"), files),
            *what
        );
    }
}

/// The traceback of CPython runs the code of `a` again to find a
/// suggestion, and the program does not.
#[test]
fn the_import_error_of_a_cycle_does_not_run_the_module_again() {
    let files = [
        ("main.py", "import a\n"),
        (
            "a.py",
            "print('a')\nimport b\n\n\ndef fa() -> int:\n    return 1\n",
        ),
        ("b.py", "fb = 1\nfrom a import fa\n"),
    ];
    let name = "from_cycle";
    let main = write_files(name, &files);
    let module = compile_file(&main).expect("the program to compile");
    let (ours, theirs) = (run_module(name, &module), python(&main));
    assert_eq!(ours.stderr, theirs.stderr);
    assert_eq!(String::from_utf8_lossy(&ours.stdout), "a\n");
}

#[test]
fn an_annotation_in_a_function_names_an_imported_class() {
    same_as_cpython_files(
        "from_annotation_in_function",
        &[
            (
                "main.py",
                indoc! {"
                    def f() -> int:
                        def h(c: C) -> int:
                            return c.x
                        return h(C())


                    try:
                        f()
                    except NameError as e:
                        print(e)
                    from m import C
                    print(f())
                "},
            ),
            (
                "m.py",
                indoc! {"
                    class C:
                        x = 1
                "},
            ),
        ],
    );
}

#[test]
fn a_variable_from_a_module_keeps_the_value_of_the_import() {
    same_as_cpython_files(
        "from_var_forms",
        &[
            (
                "main.py",
                indoc! {"
                    from m import n, f, s, b, o, xs, d, t, p, g, cor, un, K, _priv, __version__, muda, fs, nt, e, lam
                    from m import n as n2, xs as ys
                    import m


                    def usa() -> int:
                        xs.append(n)
                        return n + len(xs)


                    class A:
                        z: int = n
                        def w(self) -> int:
                            return n * 2


                    print(n, f, s, b, o, xs, d, t, p, g(2), cor, un, K, _priv, __version__, n2, nt, nt.a, repr(e), lam(3))
                    muda()
                    print(n, m.n, o, m.o, xs is m.xs, ys is xs, s, m.s)
                    if o is None:
                        print('none')
                    if isinstance(un, int):
                        print(un + 1)
                    else:
                        print(un.upper())
                    print(usa(), A.z, A().w(), [n + i for i in range(n)], (lambda: n)(), f'{n:03d} {f:.2f}')
                    for k in d:
                        print(k, d[k])
                    a, c = t
                    print(a, c, fs[0](4))
                    d['z'] = 9
                    print(m.d, sorted(d), n if b else f)
                    from m import n, o
                    print(n, o)
                    if o is not None:
                        print(o + 1)
                    try:
                        raise e
                    except ValueError as x:
                        print(x)
                "},
            ),
            (
                "m.py",
                indoc! {"
                    from enum import Enum
                    from typing import Callable, Final, NamedTuple
                    from dataclasses import dataclass


                    class Cor(Enum):
                        AZUL = 1


                    class NT(NamedTuple):
                        a: int
                        b: str


                    @dataclass
                    class P:
                        x: int


                    n = 3
                    f = 1.5
                    s = 'abc'
                    b = True
                    o: int | None = None
                    xs = [1, 2]
                    d = {'a': 1}
                    t = (1, 'x')
                    p = P(4)


                    def dobra(x: int) -> int:
                        return 2 * x


                    g = dobra
                    cor = Cor.AZUL
                    un: int | str = 'u'
                    K: Final = 10
                    _priv = 5
                    __version__ = '1.0'
                    fs: list[Callable[[int], int]] = [dobra]
                    nt = NT(1, 'b')
                    e = ValueError('boom')
                    lam: Callable[[int], int] = lambda x: x + 1


                    def muda() -> None:
                        global n, o, s
                        n += 10
                        o = 7
                        s = s + '!'
                "},
            ),
        ],
    );
}

#[test]
fn a_variable_goes_through_a_module_that_imports_it() {
    same_as_cpython_files(
        "from_var_reexport",
        &[
            (
                "main.py",
                indoc! {"
                    import b
                    from b import x, y
                    from a import x as z
                    from c import muda
                    import a
                    print(x, y, z, b.x, a.x)
                    muda()
                    from a import x as z
                    print(x, z, b.x, b.y, a.x)
                    from b import x
                    print(x)
                "},
            ),
            (
                "b.py",
                indoc! {"
                    from a import x, x as y
                    from c import muda
                    muda()
                    from a import x
                "},
            ),
            (
                "c.py",
                indoc! {"
                    import a


                    def muda() -> None:
                        a.inc()
                "},
            ),
            (
                "a.py",
                indoc! {"
                    x = 1


                    def inc() -> None:
                        global x
                        x += 1
                "},
            ),
        ],
    );
}

#[test]
fn a_variable_in_a_cycle_has_the_value_of_the_import() {
    same_as_cpython_files(
        "from_var_cycle",
        &[
            (
                "main.py",
                indoc! {"
                    import a
                    print(a.x, a.fim())
                "},
            ),
            (
                "a.py",
                indoc! {"
                    x: int | str = 1
                    v = 10
                    import b
                    x = 'a'
                    v = 20


                    def fim() -> str:
                        return f'{b.le()} {v}'
                "},
            ),
            (
                "b.py",
                indoc! {"
                    from a import x, v
                    print(x, v)


                    def le() -> str:
                        return f'{x} {v}'
                "},
            ),
        ],
    );
}

#[test]
fn the_checker_sees_another_value_of_a_variable_in_a_cycle() {
    same_as_cpython_files(
        "from_var_bool",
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
                    from typing import Final
                    debug = False
                    import b
                    debug = True
                "},
            ),
            (
                "b.py",
                indoc! {"
                    from a import debug
                    if debug:
                        print('sim')
                    else:
                        print('nao')
                    print(debug, not debug, 'x' if debug else 'y')
                "},
            ),
        ],
    );
}

#[test]
fn the_checker_sees_another_member_of_a_variable_in_a_cycle() {
    same_as_cpython_files(
        "from_var_enum",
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
                    from enum import Enum


                    class E(Enum):
                        X = 1
                        Y = 2


                    cor = E.X
                    t = (1, 2)
                    import b
                    cor = E.Y
                    t = (3, 4)
                "},
            ),
            (
                "b.py",
                indoc! {"
                    from a import cor, t, E
                    if cor is E.Y:
                        print('Y')
                    else:
                        print('X')
                    print(cor, cor == E.Y, t, cor.value, cor.name)
                    match_ = {E.X: 1, E.Y: 2}[cor]
                    print(match_)
                "},
            ),
        ],
    );
}

#[test]
fn a_variable_in_a_cycle_holds_an_object_of_a_base() {
    same_as_cpython_files(
        "from_var_sub",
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
                    class B:
                        def n(self) -> str:
                            return 'B'


                    class C(B):
                        def n(self) -> str:
                            return 'C'

                        def so(self) -> str:
                            return 'so'


                    x: B = B()
                    import b
                    x = C()
                    print(b.le())
                "},
            ),
            (
                "b.py",
                indoc! {"
                    from a import x


                    def le() -> str:
                        return x.n()


                    print(x.n())
                "},
            ),
        ],
    );
}

#[test]
fn a_class_and_a_default_read_a_variable_from_a_module() {
    same_as_cpython_files(
        "from_var_cls",
        &[
            (
                "main.py",
                indoc! {"
                    from m import x, ok


                    class A:
                        y: int = x


                    def g(a: int = x) -> int:
                        def h() -> int:
                            return a + x
                        return h()


                    print(A.y, g(), g(1))
                "},
            ),
            (
                "m.py",
                indoc! {"
                    x = 1
                    ok = True
                "},
            ),
        ],
    );
}

#[test]
fn the_import_error_of_a_variable_without_a_value() {
    same_as_cpython_files(
        "from_var_sugg",
        &[
            (
                "main.py",
                indoc! {"
                    try:
                        from m import valo, valor
                    except ImportError:
                        print('ie')
                        raise
                "},
            ),
            (
                "m.py",
                indoc! {"
                    import s
                    valo = 1
                    if s.ok():
                        valor = 3
                "},
            ),
            (
                "s.py",
                indoc! {"
                    def ok() -> bool:
                        return False
                "},
            ),
        ],
    );
}

#[test]
fn the_variables_before_the_one_that_fails_have_a_value() {
    same_as_cpython_files(
        "from_var_partial2",
        &[
            (
                "main.py",
                indoc! {"
                    def f() -> int:
                        return valor + valo


                    try:
                        from m import valo, valor
                    except ImportError as e:
                        print(e)
                    print(f())
                "},
            ),
            (
                "m.py",
                indoc! {"
                    import s
                    valo = 1
                    if s.ok():
                        valor = 3
                "},
            ),
            (
                "s.py",
                indoc! {"
                    def ok() -> bool:
                        return False
                "},
            ),
        ],
    );
}

#[test]
fn a_read_of_a_variable_before_its_import_raises_name_error() {
    same_as_cpython_files(
        "from_var_unbound2",
        &[
            (
                "main.py",
                indoc! {"
                    def f() -> int:
                        return valo


                    f()
                    from m import valor, valo
                "},
            ),
            (
                "m.py",
                indoc! {"
                    valor = 1
                    valo = 2
                "},
            ),
        ],
    );
}

#[test]
fn the_aliases_of_classes_and_functions_from_a_module() {
    same_as_cpython_files(
        "from_var_aliases",
        &[
            (
                "main.py",
                indoc! {"
                    from m import V, D, I, C, sq
                    import m


                    class E(Exception):
                        pass


                    try:
                        raise V('x')
                    except V as e:
                        print(repr(e), V)
                    c = D(3)
                    print(c.x, D is C, isinstance(c, D), D, I('3'), isinstance(3, I), sq(3))


                    def h(d: D) -> int:
                        return d.x


                    print(h(c))
                "},
            ),
            (
                "m.py",
                indoc! {"
                    from typing import Callable

                    V = ValueError


                    class C:
                        def __init__(self, x: int) -> None:
                            self.x = x


                    D = C
                    I = int
                    sq: Callable[[int], int] = lambda x: x * x
                "},
            ),
        ],
    );
}

#[test]
fn an_alias_from_a_module_is_a_base() {
    same_as_cpython_files(
        "from_var_aliasbase",
        &[
            (
                "main.py",
                indoc! {"
                    from m import D


                    class E(D):
                        pass


                    print(E().x())
                "},
            ),
            (
                "m.py",
                indoc! {"
                    class C:
                        def x(self) -> int:
                            return 1


                    D = C
                "},
            ),
        ],
    );
}

#[test]
fn an_annotation_in_a_function_before_the_import_of_an_alias() {
    same_as_cpython_314_files(
        "from_var_before5",
        &[
            (
                "main.py",
                indoc! {"
                    def f() -> None:
                        def h(c: T) -> None:
                            pass
                        h(C())


                    f()
                    from m import T, C
                "},
            ),
            (
                "m.py",
                indoc! {"
                    class C:
                        pass


                    T = C
                "},
            ),
        ],
    );
}

#[test]
fn a_del_of_a_variable_from_a_module() {
    same_as_cpython_files(
        "from_var_delr",
        &[
            (
                "main.py",
                indoc! {"
                    from m import x, y
                    import b
                    print(x)
                    del x


                    def f() -> int:
                        return x


                    try:
                        f()
                    except NameError as e:
                        print(e)
                    from m import x
                    print(f(), b.z)
                    try:
                        b.z2()
                    except NameError as e:
                        print(e)
                "},
            ),
            (
                "m.py",
                indoc! {"
                    x = 3
                    y = 4
                "},
            ),
            (
                "b.py",
                indoc! {"
                    from m import x as z, x as w
                    del w


                    def z2() -> int:
                        return w
                "},
            ),
        ],
    );
}

#[test]
fn an_annotation_gives_a_wider_type_to_a_variable_from_a_module() {
    same_as_cpython_files(
        "from_var_declunion",
        &[
            (
                "main.py",
                indoc! {"
                    x: int | str
                    from m import x
                    y: object
                    from m import y
                    xs: object
                    from m import xs


                    def f() -> int | str:
                        z = x
                        ys = [x, 'a']
                        print(ys, z, {x: 1}, (x, y), y)
                        if isinstance(x, str):
                            return 'str'
                        else:
                            return x + 1


                    def g(o: object) -> object:
                        return [o, xs, y]


                    print(f(), g(x), x == 3, y is None, xs)
                "},
            ),
            (
                "m.py",
                indoc! {"
                    x = 3
                    y = 4
                    xs = [1]
                "},
            ),
        ],
    );
}

#[test]
fn a_second_import_gives_a_variable_its_new_value() {
    same_as_cpython_files(
        "from_var_loopimp",
        &[
            (
                "main.py",
                indoc! {"
                    import m
                    for i in range(3):
                        from m import x
                        if x is not None:
                            print(x + 1)
                        else:
                            print('none')
                        m.inc()
                "},
            ),
            (
                "m.py",
                indoc! {"
                    x: int | None = None


                    def inc() -> None:
                        global x
                        x = 1 if x is None else x + 1
                "},
            ),
        ],
    );
}

#[test]
fn the_targets_of_a_module_are_variables_to_import() {
    same_as_cpython_files(
        "from_var_loopvar",
        &[
            (
                "main.py",
                indoc! {"
                    from m import i, a, c, w, r
                    print(i, a, c, w, r)
                "},
            ),
            (
                "m.py",
                indoc! {"
                    for i in range(3):
                        pass
                    a, *c = 1, 2, 3
                    if (w := 5) > 2:
                        r = w
                "},
            ),
        ],
    );
}

#[test]
fn the_tuples_and_functions_in_variables_from_a_module() {
    same_as_cpython_files(
        "from_var_tupfn2",
        &[
            (
                "main.py",
                indoc! {"
                    from m import t, h, u, nested
                    a, b = t
                    print(a, b, h(1), h(), u, t == (1, 2.0), t + (3,), u[0], nested['a'][0])
                    k = h
                    print(k(2), k is h)
                    for q in u:
                        print(q)
                    with_ = [*u, *t]
                    print(with_)
                "},
            ),
            (
                "m.py",
                indoc! {"
                    t = (1, 2.0)


                    def z(x: int = 5) -> int:
                        return x


                    h = z
                    u = [1, 2]
                    nested = {'a': [1, 2]}
                "},
            ),
        ],
    );
}

#[test]
fn a_protocol_holds_a_variable_from_a_module() {
    same_as_cpython_files(
        "from_var_iface",
        &[
            (
                "main.py",
                indoc! {"
                    from m import P, v, usa


                    class A:
                        def n(self) -> int:
                            return 2


                    print(v.n(), usa(v), usa(A()))
                "},
            ),
            (
                "m.py",
                indoc! {"
                    from typing import Protocol


                    class P(Protocol):
                        def n(self) -> int: ...


                    class Q:
                        def n(self) -> int:
                            return 1


                    v: P = Q()


                    def usa(p: P) -> int:
                        return p.n()
                "},
            ),
        ],
    );
}

#[test]
fn a_module_of_a_package_in_each_form_of_import() {
    same_as_cpython_files(
        "a_module_of_a_package_in_each_form_of_import",
        &[
            (
                "main.py",
                indoc! {"
        print('main')
        import a.b.c
        import a.d as d
        from a.b import c as cc, K
        from a import e, V
        from a.b.c import f, C
        import a.b

        print(a.b.c.f(2), f(3), cc.f(4), d.x, K, V, e.z, a.b.K, a.b.c.__name__, a.__name__, cc.__name__)
        print(a.b.c.C(1), C(2), type(C(3)), a.b.c.C.__module__, isinstance(C(1), a.b.c.C))
        def g(x: a.b.c.C) -> int:
            return x.n + a.b.c.C(2).n
        print(g(C(3)))
        try:
            raise a.b.c.E('x')
        except a.b.c.E as err:
            print(err, repr(err))
        raise cc.E('boom')
    "},
            ),
            (
                "a/__init__.py",
                indoc! {"
        print('a', __name__)
        V = 1
    "},
            ),
            (
                "a/b/__init__.py",
                indoc! {"
        print('b', __name__)
        K = 'k'
    "},
            ),
            (
                "a/b/c.py",
                indoc! {"
        from dataclasses import dataclass
        print('c', __name__)
        def f(n: int) -> int:
            return n * 2
        @dataclass
        class C:
            n: int
        class E(Exception):
            pass
    "},
            ),
            (
                "a/d.py",
                indoc! {"
        print('d')
        x = 1
    "},
            ),
            (
                "a/e.py",
                indoc! {"
        print('e')
        z = 2
    "},
            ),
        ],
    );
}

#[test]
fn a_package_imports_its_own_modules() {
    same_as_cpython_files(
        "a_package_imports_its_own_modules",
        &[
            (
                "main.py",
                indoc! {"
        import a
        from a import f, b
        print(a.f(), a.b.g(), f(), b.g(), a.X)
    "},
            ),
            (
                "a/__init__.py",
                indoc! {"
        print('a')
        from a.b import g as f
        from a import b, c
        import a.c
        X = b.g() + c.h() + a.c.h()
    "},
            ),
            (
                "a/b.py",
                indoc! {"
        print('b')
        def g() -> int:
            return 1
    "},
            ),
            (
                "a/c.py",
                indoc! {"
        print('c')
        from a.b import g
        import a.b
        def h() -> int:
            return g() + a.b.g()
    "},
            ),
        ],
    );
}

#[test]
fn a_package_loads_the_module_before_the_import_does() {
    same_as_cpython_files(
        "a_package_loads_the_module_before_the_import_does",
        &[
            (
                "main.py",
                indoc! {"
        import p.x
        print(p.x.n)
        import p.x as x, p.y
        print(x.n, p.y.m)
    "},
            ),
            (
                "p/__init__.py",
                indoc! {"
        import p.x
        print('p', p.x.n)
    "},
            ),
            (
                "p/x.py",
                indoc! {"
        print('x')
        n = 1
    "},
            ),
            ("p/y.py", "m = 2\n"),
        ],
    );
}

#[test]
fn the_modules_of_nested_packages() {
    same_as_cpython_files(
        "the_modules_of_nested_packages",
        &[
            (
                "main.py",
                indoc! {"
        import util.text as t, util.num
        from util.deep.er.mod import val
        print(t.up('a'), util.num.inc(1), val)
    "},
            ),
            ("util/__init__.py", "K = 1\n"),
            (
                "util/text.py",
                indoc! {"
        def up(s: str) -> str:
            return s.upper()
    "},
            ),
            (
                "util/num.py",
                indoc! {"
        def inc(n: int) -> int:
            return n + 1
    "},
            ),
            ("util/deep/__init__.py", ""),
            ("util/deep/er/__init__.py", ""),
            (
                "util/deep/er/mod.py",
                indoc! {"
        from util.num import inc
        import util.deep.er
        val = inc(41)
        print(util.deep.er.__name__)
    "},
            ),
        ],
    );
}

#[test]
fn the_classes_of_the_modules_of_a_package() {
    same_as_cpython_files(
        "the_classes_of_the_modules_of_a_package",
        &[
            (
                "main.py",
                indoc! {"
        import zoo.base
        import zoo.cat as cat
        from zoo import dog
        from zoo.cat import Cat
        class Puma(zoo.cat.Cat):
            k: zoo.base.Animal = Cat()
            def s(self) -> str:
                return 'puma' + super().s()
        xs: list[zoo.base.Animal] = [Cat(), dog.Dog(), Puma()]
        for x in xs:
            print(x.s(), type(x), isinstance(x, zoo.cat.Cat))
        print(zoo.base.Cor.A, zoo.base.Cor.A is cat.base.Cor.A, zoo.base.NS, zoo.f(xs[0]))
        zoo.base.NS.append(2)
        print(cat.base.NS)
    "},
            ),
            (
                "zoo/__init__.py",
                indoc! {"
        from zoo.base import Animal
        from zoo import cat, dog
        def f(a: Animal) -> str:
            return 'f' + a.s()
    "},
            ),
            (
                "zoo/base.py",
                indoc! {"
        from enum import Enum
        class Cor(Enum):
            A = 1
        NS = [1]
        class Animal:
            def s(self) -> str:
                return '?'
    "},
            ),
            (
                "zoo/cat.py",
                indoc! {"
        from zoo import base
        class Cat(base.Animal):
            def s(self) -> str:
                return 'miau'
    "},
            ),
            (
                "zoo/dog.py",
                indoc! {"
        import zoo.base as b
        class Dog(b.Animal):
            def s(self) -> str:
                return 'au'
    "},
            ),
        ],
    );
}

#[test]
fn a_package_gives_the_names_of_its_modules() {
    same_as_cpython_files(
        "a_package_gives_the_names_of_its_modules",
        &[
            (
                "main.py",
                indoc! {"
        from p import q, b
        from p.b import k
        k += 1
        print(q, k, b.k)
    "},
            ),
            ("p/__init__.py", "from p.b import k as q\n"),
            ("p/b.py", "k = 3\n"),
        ],
    );
}

#[test]
fn a_module_gives_the_modules_of_a_package() {
    same_as_cpython_files(
        "a_module_gives_the_modules_of_a_package",
        &[
            (
                "main.py",
                indoc! {"
        from m import b, a, c
        import m
        print(b.n, a.b.n, m.a.b.n, c.n, m.c.n, m.b.n)
    "},
            ),
            (
                "m.py",
                indoc! {"
        import a.b
        import a.c as c
        from a import b
    "},
            ),
            ("a/__init__.py", ""),
            ("a/b.py", "n = 1\n"),
            ("a/c.py", "n = 2\n"),
        ],
    );
}

#[test]
fn a_module_of_a_package_has_the_name_of_one_of_the_library() {
    same_as_cpython_files(
        "a_module_of_a_package_has_the_name_of_one_of_the_library",
        &[
            (
                "main.py",
                indoc! {"
        import p.math
        from p import math as m
        import math
        print(math.sqrt(4.0), p.math.n, m.n)
    "},
            ),
            ("p/__init__.py", ""),
            ("p/math.py", "n = 1\n"),
        ],
    );
}

#[test]
fn a_function_reads_a_module_of_a_package() {
    same_as_cpython_files(
        "a_function_reads_a_module_of_a_package",
        &[
            (
                "main.py",
                indoc! {"
        import p.x
        class A:
            p = 1
            def f(self, p: str) -> str:
                return p
        def h() -> int:
            return [p.x.n for i in range(2)][0] + (lambda: p.x.n)()
        print(A().f('a'), h())
    "},
            ),
            ("p/__init__.py", ""),
            ("p/x.py", "n = 2\n"),
        ],
    );
}

#[test]
fn a_file_comes_before_a_directory_without_init() {
    same_as_cpython_files(
        "a_file_comes_before_a_directory_without_init",
        &[
            (
                "main.py",
                indoc! {"
        from m import x
        print(x)
    "},
            ),
            ("m.py", "x = 1\n"),
            ("m/x.py", ""),
        ],
    );
}

#[test]
fn a_package_comes_before_a_file() {
    same_as_cpython_files(
        "a_package_comes_before_a_file",
        &[
            (
                "main.py",
                indoc! {"
        from m import x
        print(x)
    "},
            ),
            ("m.py", "x = 2\n"),
            ("m/__init__.py", "x = 1\n"),
        ],
    );
}

#[test]
fn the_attribute_error_of_a_package_in_a_cycle() {
    same_as_cpython_files(
        "the_attribute_error_of_a_package_in_a_cycle",
        &[
            ("main.py", "import a.b\n"),
            (
                "a/__init__.py",
                indoc! {"
        import a.b
        X = 1
    "},
            ),
            (
                "a/b.py",
                indoc! {"
        import a
        print(a.X)
    "},
            ),
        ],
    );
}

#[test]
fn the_attribute_error_of_a_module_of_a_package_in_a_cycle() {
    same_as_cpython_files(
        "the_attribute_error_of_a_module_of_a_package_in_a_cycle",
        &[
            ("main.py", "import p.x\n"),
            ("p/__init__.py", ""),
            (
                "p/x.py",
                indoc! {"
        import p.y
        hh = 1
    "},
            ),
            (
                "p/y.py",
                indoc! {"
        import p.x as x
        print(x.hh)
    "},
            ),
        ],
    );
}

#[test]
fn the_errors_of_a_module_of_a_package_in_a_cycle() {
    same_as_cpython_files(
        "the_errors_of_a_module_of_a_package_in_a_cycle",
        &[
            ("main.py", "import p.x\n"),
            ("p/__init__.py", ""),
            (
                "p/x.py",
                indoc! {"
        import p.y
        def hh() -> int:
            return 1
    "},
            ),
            (
                "p/y.py",
                indoc! {"
        import p.x as x
        try:
            print(x.hh())
        except AttributeError as e:
            print(e)
        try:
            from p.x import hh
        except ImportError as e:
            print(e)
    "},
            ),
        ],
    );
}

#[test]
fn a_read_of_a_module_whose_code_runs_raises_attribute_error() {
    same_as_cpython_files(
        "a_read_of_a_module_whose_code_runs_raises_attribute_error",
        &[
            ("main.py", "import q.x\n"),
            ("q/__init__.py", ""),
            (
                "q/x.py",
                indoc! {"
        import q.y
        h = 1
    "},
            ),
            (
                "q/y.py",
                indoc! {"
        import q.x
        try:
            print(q.x.h)
        except AttributeError as e:
            print(e)
        print(q.x.h)
    "},
            ),
        ],
    );
}

#[test]
fn a_read_of_a_module_of_a_package_whose_code_runs_raises_attribute_error() {
    same_as_cpython_files(
        "a_read_of_a_module_of_a_package_whose_code_runs_raises_attribute_error",
        &[
            ("main.py", "import q\n"),
            ("q/__init__.py", "import q.x\n"),
            (
                "q/x.py",
                indoc! {"
        import q.y
        h = 1
    "},
            ),
            (
                "q/y.py",
                indoc! {"
        import q.x
        print(q.x.h)
    "},
            ),
        ],
    );
}

#[test]
fn the_import_error_of_a_module_of_a_package_in_a_cycle() {
    same_as_cpython_files(
        "the_import_error_of_a_module_of_a_package_in_a_cycle",
        &[
            ("main.py", "import p.x\n"),
            ("p/__init__.py", "hhh = 1\n"),
            (
                "p/x.py",
                indoc! {"
        import p.y
        hh = 1
    "},
            ),
            ("p/y.py", "from p.x import hh\n"),
        ],
    );
}

#[test]
fn an_import_takes_a_module_whose_code_runs() {
    same_as_cpython_files(
        "an_import_takes_a_module_whose_code_runs",
        &[
            ("main.py", "import p.x\n"),
            ("p/__init__.py", ""),
            (
                "p/x.py",
                indoc! {"
        import p.y
        H = 1
    "},
            ),
            (
                "p/y.py",
                indoc! {"
        from p import x
        import p.x as z
        print(x.__name__, z.__name__)
        def late() -> int:
            return x.H
    "},
            ),
        ],
    );
}

#[test]
fn the_import_error_suggests_a_name_of_the_top_package() {
    same_as_cpython_files(
        "the_import_error_suggests_a_name_of_the_top_package",
        &[
            (
                "main.py",
                indoc! {"
        from p.x import hh
        print(hh)
    "},
            ),
            (
                "p/__init__.py",
                indoc! {"
        hhh = 1
        gg = 1
    "},
            ),
            (
                "p/x.py",
                indoc! {"
        if __name__ == 'z':
            hh = 1
    "},
            ),
        ],
    );
}

#[test]
fn the_import_error_does_not_suggest_the_name_itself() {
    same_as_cpython_files(
        "the_import_error_does_not_suggest_the_name_itself",
        &[
            (
                "main.py",
                indoc! {"
        from p.x import hh
        print(hh)
    "},
            ),
            ("p/__init__.py", "hh = 1\n"),
            (
                "p/x.py",
                indoc! {"
        if __name__ == 'z':
            hh = 1
    "},
            ),
        ],
    );
}

#[test]
fn the_import_error_suggests_a_module_of_the_package() {
    same_as_cpython_files(
        "the_import_error_suggests_a_module_of_the_package",
        &[
            (
                "main.py",
                indoc! {"
        import p.hx
        from p.x import hh
    "},
            ),
            ("p/__init__.py", ""),
            ("p/hx.py", ""),
            (
                "p/x.py",
                indoc! {"
        if __name__ == 'z':
            hh = 1
    "},
            ),
        ],
    );
}

#[test]
fn the_import_error_of_a_package_that_raised_suggests_no_name() {
    same_as_cpython_files(
        "the_import_error_of_a_package_that_raised_suggests_no_name",
        &[
            ("main.py", "import a\n"),
            (
                "a/__init__.py",
                indoc! {"
        h = 1
        from a.b import hh
    "},
            ),
            (
                "a/b.py",
                indoc! {"
        if __name__ == 'z':
            hh = 1
    "},
            ),
        ],
    );
}

#[test]
fn the_attribute_error_suggests_a_module_of_the_package() {
    same_as_cpython_files(
        "the_attribute_error_suggests_a_module_of_the_package",
        &[
            (
                "main.py",
                indoc! {"
        import p.hx
        import p.x
        print(p.hy, p.x.ab)
    "},
            ),
            (
                "p/__init__.py",
                indoc! {"
        if __name__ == 'z':
            hy = 1
    "},
            ),
            ("p/hx.py", ""),
            ("p/x.py", "ab = 1\n"),
        ],
    );
}

#[test]
fn the_attribute_error_suggests_a_module_that_a_finally_imports() {
    same_as_cpython_files(
        "the_attribute_error_suggests_a_module_that_a_finally_imports",
        &[
            (
                "main.py",
                indoc! {"
        import p.x
        try:
            print(p.hy)
        finally:
            import p.hx
    "},
            ),
            (
                "p/__init__.py",
                indoc! {"
        if __name__ == 'z':
            hy = 1
    "},
            ),
            ("p/x.py", ""),
            ("p/hx.py", ""),
        ],
    );
}

#[test]
fn the_attribute_error_of_a_package_suggests_path() {
    same_as_cpython_files(
        "the_attribute_error_of_a_package_suggests_path",
        &[
            (
                "main.py",
                indoc! {"
        import p
        print(p.__pathh__)
    "},
            ),
            (
                "p/__init__.py",
                indoc! {"
        if __name__ == 'z':
            __pathh__ = 1
    "},
            ),
        ],
    );
}

#[test]
fn the_name_error_of_a_package_suggests_its_module() {
    same_as_cpython_files(
        "the_name_error_of_a_package_suggests_its_module",
        &[
            (
                "main.py",
                indoc! {"
        import p.hxx
        p.f()
    "},
            ),
            (
                "p/__init__.py",
                indoc! {"
        def f() -> None:
            print(hx)
        if __name__ == 'z':
            hx = 1
    "},
            ),
            ("p/hxx.py", ""),
        ],
    );
}

#[test]
fn the_name_error_of_a_package_suggests_path() {
    same_as_cpython_files(
        "the_name_error_of_a_package_suggests_path",
        &[
            (
                "main.py",
                indoc! {"
        import p, q
        for f in [p.f, q.f]:
            try:
                f()
            except NameError as e:
                print(e)
        p.f()
    "},
            ),
            (
                "p/__init__.py",
                indoc! {"
        def f() -> None:
            print(__pth__)
        if __name__ == 'z':
            __pth__ = 1
    "},
            ),
            (
                "q.py",
                indoc! {"
        def f() -> None:
            print(__pth__)
        if __name__ == 'z':
            __pth__ = 1
    "},
            ),
        ],
    );
}

#[test]
fn the_name_error_of_a_module_does_not_suggest_path() {
    same_as_cpython_files(
        "the_name_error_of_a_module_does_not_suggest_path",
        &[
            (
                "main.py",
                indoc! {"
        import q
        q.f()
    "},
            ),
            (
                "q.py",
                indoc! {"
        def f() -> None:
            print(__pth__)
        if __name__ == 'z':
            __pth__ = 1
    "},
            ),
        ],
    );
}

#[test]
fn the_attribute_error_of_a_package_named_as_one_of_the_library() {
    same_as_cpython_files(
        "the_attribute_error_of_a_package_named_as_one_of_the_library",
        &[
            (
                "main.py",
                indoc! {"
        import queue.x
        print(queue.x.n, queue.k)
    "},
            ),
            (
                "queue/__init__.py",
                indoc! {"
        if __name__ == 'z':
            k = 1
    "},
            ),
            ("queue/x.py", "n = 1\n"),
        ],
    );
}

#[test]
fn the_traceback_of_a_package_that_raises() {
    same_as_cpython_files(
        "the_traceback_of_a_package_that_raises",
        &[
            ("main.py", "import p.x.y\n"),
            (
                "p/__init__.py",
                indoc! {"
        def f() -> None:
            raise ValueError('a')
        f()
    "},
            ),
            ("p/x/__init__.py", ""),
            ("p/x/y.py", ""),
        ],
    );
}

#[test]
fn the_traceback_of_a_module_of_a_package_that_raises() {
    same_as_cpython_files(
        "the_traceback_of_a_module_of_a_package_that_raises",
        &[
            ("main.py", "import p.x.y\n"),
            ("p/__init__.py", ""),
            ("p/x/__init__.py", ""),
            ("p/x/y.py", "raise ValueError('y')\n"),
        ],
    );
}

#[test]
fn the_traceback_of_a_from_import_that_loads_a_module() {
    same_as_cpython_files(
        "the_traceback_of_a_from_import_that_loads_a_module",
        &[
            (
                "main.py",
                indoc! {"
        def main() -> None:
            pass
        x = 1; from p import (a,
          y)
    "},
            ),
            ("p/__init__.py", ""),
            ("p/a.py", "print('a')\n"),
            ("p/y.py", "raise ValueError('y')\n"),
        ],
    );
}

#[test]
fn a_from_import_loads_every_module_before_it_binds_a_name() {
    same_as_cpython_files(
        "a_from_import_loads_every_module_before_it_binds_a_name",
        &[
            (
                "main.py",
                indoc! {"
        def show() -> None:
            print(s1.__name__)
            print(s2.__name__)
        try:
            from p import s1, nope, s2
        except ImportError as e:
            print(e)
            show()
    "},
            ),
            (
                "p/__init__.py",
                indoc! {"
        if __name__ == 'z':
            nope = 1
    "},
            ),
            ("p/s1.py", "print('s1')\n"),
            ("p/s2.py", "print('s2')\n"),
        ],
    );
}

#[test]
fn the_exception_of_a_package_is_a_context() {
    same_as_cpython_files(
        "the_exception_of_a_package_is_a_context",
        &[
            (
                "main.py",
                indoc! {"
        try:
            import p.x
        except ValueError as e:
            try:
                raise
            except ValueError:
                raise KeyError('k')
    "},
            ),
            ("p/__init__.py", "raise ValueError('a')\n"),
            ("p/x.py", ""),
        ],
    );
}

#[test]
fn the_traceback_of_a_call_through_a_package_on_many_lines() {
    same_as_cpython_files(
        "the_traceback_of_a_call_through_a_package_on_many_lines",
        &[
            (
                "main.py",
                indoc! {"
        import p.x
        (p
         .x
         .f(1))
    "},
            ),
            ("p/__init__.py", ""),
            (
                "p/x.py",
                indoc! {"
        def f(n: int) -> None:
            raise ValueError(n)
    "},
            ),
        ],
    );
}

#[test]
fn the_attribute_error_through_a_package_on_many_lines() {
    same_as_cpython_files(
        "the_attribute_error_through_a_package_on_many_lines",
        &[
            (
                "main.py",
                indoc! {"
        import p.x
        (p
         .x
         .n)
    "},
            ),
            ("p/__init__.py", ""),
            (
                "p/x.py",
                indoc! {"
        if __name__ == 'z':
            n = 1
    "},
            ),
        ],
    );
}

/// CPython counts the frames of `importlib`, and an import of a module that
/// loads its package has more of them.
#[test]
fn the_import_of_a_package_takes_frames_of_the_limit_of_the_recursion() {
    same_as_cpython_files(
        "the_import_of_a_package_takes_frames_of_the_limit_of_the_recursion",
        &[
            (
                "main.py",
                indoc! {"
        d = [0]
        def count(n: int) -> None:
            d[0] = n
            count(n + 1)
        def run(s: str) -> None:
            try:
                count(1)
            except RecursionError:
                print(s, d)
        run('main')
        try:
            import p.x.y
        except RecursionError as e:
            print('r')
        run('main')
        from p.x import z, w
        run('main')
        try:
            import q.r.s
        except ValueError:
            run('v')
        try:
            from q2 import s
        except ValueError:
            run('v2')
        run('main')
    "},
            ),
            (
                "cnt.py",
                indoc! {"
        d = [0]
        def count(n: int) -> None:
            d[0] = n
            count(n + 1)
        def run(s: str) -> None:
            try:
                count(1)
            except RecursionError:
                print(s, d)
    "},
            ),
            (
                "p/__init__.py",
                indoc! {"
        from cnt import run
        run('p')
    "},
            ),
            (
                "p/x/__init__.py",
                indoc! {"
        from cnt import run
        run('p.x')
    "},
            ),
            (
                "p/x/y.py",
                indoc! {"
        from cnt import run
        run('p.x.y')
    "},
            ),
            (
                "p/x/z.py",
                indoc! {"
        from cnt import run
        run('p.x.z')
    "},
            ),
            (
                "p/x/w/__init__.py",
                indoc! {"
        from cnt import run
        run('p.x.w')
    "},
            ),
            ("q/__init__.py", "raise ValueError('a')\n"),
            ("q/r/__init__.py", ""),
            ("q/r/s.py", ""),
            ("q2/__init__.py", ""),
            ("q2/s.py", "raise ValueError('b')\n"),
        ],
    );
}

#[test]
fn a_module_stays_loaded_after_its_package_raises() {
    same_as_cpython_files(
        "a_module_stays_loaded_after_its_package_raises",
        &[
            (
                "main.py",
                indoc! {"
        try:
            import a
        except ValueError as e:
            print(e)
        from a.b import n
        print(n)
    "},
            ),
            (
                "a/__init__.py",
                indoc! {"
        import a.b
        raise ValueError('a')
    "},
            ),
            ("a/b.py", "n = 1\n"),
        ],
    );
}

#[test]
fn a_second_import_of_a_package_that_raised_stops_the_program() {
    stops_with(
        "a_second_import_of_a_package_that_raised_stops_the_program",
        &[
            (
                "main.py",
                indoc! {"
        try:
            import a
        except ValueError as e:
            print(e)
        import a.b
    "},
            ),
            (
                "a/__init__.py",
                indoc! {"
        import a.b
        print('a')
        raise ValueError('a')
    "},
            ),
            ("a/b.py", "n = 1\n"),
        ],
        "a\na\n",
        "the program imports again a module whose code raised an exception",
    );
}

#[test]
fn an_import_with_as_through_a_package_that_raised_stops_the_program() {
    stops_with(
        "an_import_with_as_through_a_package_that_raised_stops_the_program",
        &[
            (
                "main.py",
                indoc! {"
        try:
            import a.b
        except ValueError as e:
            print(e)
        import a.b.c
        print(a.__name__)
        try:
            print(a.b.c.n)
        except AttributeError as e:
            print(e)
        import a.b.c as z
    "},
            ),
            ("a/__init__.py", ""),
            (
                "a/b/__init__.py",
                indoc! {"
        import a.b.c
        raise ValueError('b')
    "},
            ),
            ("a/b/c.py", "n = 1\n"),
        ],
        "b\na\nmodule 'a' has no attribute 'b'\n",
        "the program imports again a module whose code raised an exception",
    );
}

#[test]
fn a_second_import_of_a_module_of_a_package_that_raised_stops_the_program() {
    stops_with(
        "a_second_import_of_a_module_of_a_package_that_raised_stops_the_program",
        &[
            (
                "main.py",
                indoc! {"
        import a
        print('ok', a.t)
        from a import b
    "},
            ),
            (
                "a/__init__.py",
                indoc! {"
        t = 1
        try:
            import a.b
        except ValueError as e:
            print(e)
    "},
            ),
            (
                "a/b.py",
                indoc! {"
        print('b')
        raise ValueError('b')
    "},
            ),
        ],
        "b\nb\nok 1\n",
        "the program imports again a module whose code raised an exception",
    );
}

/// CPython gives the name of a module to its package when the module loads,
/// so the value of the name depends on the order of the imports.
#[test]
fn a_package_that_binds_the_name_of_its_module_is_refused() {
    let typed = |base: &str, body: &str| {
        formatdoc! {"
            from typing import {base}


            class Xx({base}):
                {body}
        "}
    };
    let cases = [
        (
            "from p.Xx import f as Xx\n".to_owned(),
            "a name of two imports",
        ),
        ("import math as Xx\n".to_owned(), "a name of two imports"),
        (
            "Xx = 1\n".to_owned(),
            "a name of an import and of a variable",
        ),
        ("Xx = None\n".to_owned(), "a variable of this type: None"),
        (
            "Xx = int | str\n".to_owned(),
            "a name of an import and of a variable",
        ),
        (
            "type Xx = int\n".to_owned(),
            "a name of an import and of a variable",
        ),
        (
            indoc! {"
                class Xx:
                    pass
            "}
            .to_owned(),
            "a name of an import and of a class",
        ),
        (
            typed("Protocol", "def f(self) -> int: ..."),
            "a name of an import and of a variable",
        ),
        (
            typed("TypedDict", "n: int"),
            "a name of an import and of a variable",
        ),
        (
            indoc! {"
                from p import Xx
                del Xx
            "}
            .to_owned(),
            "a name of an import as a value",
        ),
    ];
    for (i, (package, what)) in cases.iter().enumerate() {
        let files = [
            ("main.py", "import p.Xx\n"),
            ("p/__init__.py", package.as_str()),
            ("p/Xx.py", "f = 1\n"),
        ];
        assert_eq!(
            unsupported_files(&format!("package_name_{i}"), &files),
            *what
        );
    }
}

#[test]
fn a_relative_import_in_each_form() {
    same_as_cpython_files(
        "a_relative_import_in_each_form",
        &[
            (
                "main.py",
                indoc! {"
        print('main')
        import p, p.q.deep
        from p.q import w, deep
        from p import y as why
        print(p.f(), p.b.K, w(), deep.r(), why.g(), p.C(1), p.math.sqrt(2), p.sq(3))
        print(type(p.C(2)), p.q.deep.up.K)
        raise p.E('x')
    "},
            ),
            (
                "p/__init__.py",
                indoc! {"
        print('p')
        from . import b, y as y2
        from .y import g as f, C, E
        from .math import sqrt as sq
        from . import math
    "},
            ),
            (
                "p/b.py",
                indoc! {"
        print('b')
        K = 'k'
    "},
            ),
            (
                "p/math.py",
                indoc! {"
        print('pmath')
        def sqrt(x: int) -> str:
            return f'mine {x}'
    "},
            ),
            (
                "p/y.py",
                indoc! {"
        print('y')
        from dataclasses import dataclass
        from math import sqrt
        from .b import K
        from . import b as bb
        @dataclass
        class C:
            n: int
        class E(Exception):
            pass
        def g() -> str:
            return K + bb.K + str(sqrt(4))
    "},
            ),
            (
                "p/q/__init__.py",
                indoc! {"
        print('q')
        from ..y import g as w
        from .. import b
        from . import deep
    "},
            ),
            (
                "p/q/deep.py",
                indoc! {"
        print('deep')
        from .. import f, b as up
        from ..b import K
        from . import b as bq
        def r() -> str:
            return f() + K + up.K + bq.K
    "},
            ),
        ],
    );
}

#[test]
fn a_relative_import_is_not_of_the_library() {
    same_as_cpython_files(
        "a_relative_import_is_not_of_the_library",
        &[
            (
                "main.py",
                indoc! {"
        import p.a
        print(p.a.f([1]))
    "},
            ),
            ("p/__init__.py", ""),
            (
                "p/typing.py",
                indoc! {"
        def cast(x: int) -> int:
            return x + 1
        class Final:
            pass
        class Protocol:
            pass
    "},
            ),
            (
                "p/enum.py",
                indoc! {"
        class Enum:
            pass
    "},
            ),
            (
                "p/dataclasses.py",
                indoc! {"
        def dataclass(x: int) -> int:
            return x
        def replace(x: int) -> int:
            return x
    "},
            ),
            (
                "p/a.py",
                indoc! {"
        from .typing import Final, cast, Protocol
        from .enum import Enum
        from .dataclasses import dataclass, replace
        from typing import List
        from . import enum, typing
        class A(Enum):
            X = 1
        class B(Protocol):
            Y = 2
        def f(x: List[int]) -> int:
            print(A.X, A().X, cast(1), typing.cast(2), B().Y, replace(2), type(Final()))
            return dataclass(x[0])
    "},
            ),
        ],
    );
}

#[test]
fn a_relative_import_of_names_that_a_module_imports() {
    same_as_cpython_files(
        "a_relative_import_of_names_that_a_module_imports",
        &[
            (
                "main.py",
                indoc! {"
        from p import T, h, v
        import p
        def k(x: T) -> int:
            return x
        print(h(1), v, k(2), p.h(2))
    "},
            ),
            ("p/__init__.py", "from .m import T, h, v\n"),
            ("p/m.py", "from .q.n import T, h, v\n"),
            ("p/q/__init__.py", ""),
            (
                "p/q/n.py",
                indoc! {"
        T = int
        v = [1]
        def h(x: T) -> int:
            return x + len(v)
    "},
            ),
        ],
    );
}

#[test]
fn a_relative_import_binds_the_module_in_its_package() {
    same_as_cpython_files(
        "a_relative_import_binds_the_module_in_its_package",
        &[
            (
                "main.py",
                indoc! {"
        import p
        print(p.k(p.y.C(3)), p.y.K)
    "},
            ),
            (
                "p/__init__.py",
                indoc! {"
        from .y import K as J
        print(J, y.K, y.g())
        def k(c: y.C) -> int:
            return c.n + y.K
    "},
            ),
            (
                "p/y.py",
                indoc! {"
        K = 1
        class C:
            def __init__(self, n: int) -> None:
                self.n = n
        def g() -> int:
            return 5
    "},
            ),
        ],
    );
}

#[test]
fn a_read_before_a_relative_import_raises_name_error() {
    same_as_cpython_files(
        "a_read_before_a_relative_import_raises_name_error",
        &[
            ("main.py", "import p\n"),
            (
                "p/__init__.py",
                indoc! {"
        def show() -> None:
            print(y.K)
        try:
            show()
        except NameError as e:
            print(e)
        from .y import K
        show()
    "},
            ),
            ("p/y.py", "K = 1\n"),
        ],
    );
}

#[test]
fn a_module_imports_itself_with_a_relative_import() {
    same_as_cpython_files(
        "a_module_imports_itself_with_a_relative_import",
        &[
            (
                "main.py",
                indoc! {"
        import p.x
        p.x.s()
    "},
            ),
            ("p/__init__.py", ""),
            (
                "p/x.py",
                indoc! {"
        from . import x as me
        n = 1
        def s() -> None:
            print(me.n, __name__)
        s()
        me.s()
    "},
            ),
        ],
    );
}

#[test]
fn a_relative_import_in_a_cycle_takes_the_module() {
    same_as_cpython_files(
        "a_relative_import_in_a_cycle_takes_the_module",
        &[
            (
                "main.py",
                indoc! {"
        import p.x
        print(p.x.y.s())
    "},
            ),
            ("p/__init__.py", ""),
            (
                "p/x.py",
                indoc! {"
        from . import y
        h = 1
    "},
            ),
            (
                "p/y.py",
                indoc! {"
        from . import x
        def s() -> int:
            return x.h
    "},
            ),
        ],
    );
}

#[test]
fn the_import_error_of_a_relative_import_from_a_package() {
    same_as_cpython_files(
        "the_import_error_of_a_relative_import_from_a_package",
        &[
            ("main.py", "import p\n"),
            (
                "p/__init__.py",
                indoc! {"
        from . import x
        def f() -> int:
            return 1
    "},
            ),
            ("p/x.py", "from . import f\n"),
        ],
    );
}

#[test]
fn the_import_error_of_a_relative_import_from_a_module() {
    same_as_cpython_files(
        "the_import_error_of_a_relative_import_from_a_module",
        &[
            ("main.py", "import p.x\n"),
            ("p/__init__.py", ""),
            (
                "p/x.py",
                indoc! {"
        from .y import g
        h = 1
    "},
            ),
            (
                "p/y.py",
                indoc! {"
        from .x import h
        def g() -> int:
            return h
    "},
            ),
        ],
    );
}

#[test]
fn the_traceback_of_a_relative_import() {
    same_as_cpython_files(
        "the_traceback_of_a_relative_import",
        &[
            ("main.py", "import p\n"),
            (
                "p/__init__.py",
                indoc! {"
        from .q import (
            x, y)
    "},
            ),
            ("p/q/__init__.py", ""),
            ("p/q/y.py", ""),
            (
                "p/q/x.py",
                indoc! {"
        from ..z import k
        print(k(0))
    "},
            ),
            (
                "p/z.py",
                indoc! {"
        def k(n: int) -> int:
            return 1 // n
    "},
            ),
        ],
    );
}

#[test]
fn a_relative_import_takes_frames_of_the_limit_of_the_recursion() {
    same_as_cpython_files(
        "a_relative_import_takes_frames_of_the_limit_of_the_recursion",
        &[
            (
                "main.py",
                indoc! {"
        def f(n: int) -> None:
            if n > 0:
                f(n - 1)
        import p
    "},
            ),
            (
                "p/__init__.py",
                indoc! {"
        from .q import x
        print(x.depth())
    "},
            ),
            ("p/q/__init__.py", "from . import x\n"),
            (
                "p/q/x.py",
                indoc! {"
        def rec(n: int) -> int:
            try:
                return rec(n + 1)
            except RecursionError:
                return n
        D = rec(0)
        def depth() -> int:
            return D
    "},
            ),
        ],
    );
}

#[test]
fn a_relative_import_that_the_compiler_refuses() {
    let cases = [
        ("from .x import *\n", "an import of every name"),
        ("from .x import x\n", "a name of two imports"),
        ("from .d import y\n", "an import of a namespace package"),
    ];
    for (i, (package, what)) in cases.iter().enumerate() {
        let files = [
            ("main.py", "import p\n"),
            ("p/__init__.py", *package),
            ("p/x.py", "x = 1\n"),
            ("p/d/y.py", "y = 1\n"),
        ];
        let name = format!("relative_refused_{i}");
        assert_eq!(unsupported_files(&name, &files), *what);
    }
}

#[test]
fn an_import_in_a_function_in_each_form() {
    same_as_cpython_files(
        "an_import_in_a_function_in_each_form",
        &[
            (
                "main.py",
                indoc! {"
        print('main')
        def f(n: int) -> str:
            import m
            import m as k, p.q
            from m import g, C, x, T, xs as ys, E
            from p import q as qq, r
            from p.q import h
            import math
            from math import sqrt, pi as PI
            c = C(n)
            xs = [m.g(i) + k.g(i) for i in range(2)]
            try:
                raise E('boom')
            except (E, m.E) as e:
                print('E', e, repr(e))
            return f'{m.x} {k.x} {g(n)} {c} {c.n} {x + 1} {ys} {p.q.h()} {qq.h()} {r.z} {h()} {math.sqrt(4)} {sqrt(9)} {PI} {math.pi} {xs} {isinstance(c, C)} {type(c)} {C.__name__}'
        print('before')
        print(f(1))
        print(f(2))
        def w() -> None:
            from m import E
            raise E('last')
        w()
    "},
            ),
            (
                "m.py",
                indoc! {"
        print('m')
        from dataclasses import dataclass
        x = 10
        xs = [1, 2]
        T = int | str
        @dataclass
        class C:
            n: int
        class E(Exception):
            pass
        def g(n: int) -> int:
            return n + x
    "},
            ),
            ("p/__init__.py", "print('p')\n"),
            (
                "p/q.py",
                indoc! {"
        print('q')
        def h() -> str:
            return 'h'
    "},
            ),
            (
                "p/r.py",
                indoc! {"
        print('r')
        z = 5
    "},
            ),
        ],
    );
}

#[test]
fn an_import_in_a_method() {
    same_as_cpython_files(
        "an_import_in_a_method",
        &[
            (
                "main.py",
                indoc! {"
        class A:
            def run(self) -> int:
                import m
                from m import g
                return m.x + g(2)
            @staticmethod
            def s() -> int:
                from m import x
                return x
            @classmethod
            def c(cls) -> int:
                from m import x
                return x
            @property
            def p(self) -> int:
                from m import x
                return x
        print(A().run(), A.s(), A.c(), A().p)
    "},
            ),
            (
                "m.py",
                indoc! {"
        x = 1
        def g(n: int) -> int:
            return n
    "},
            ),
        ],
    );
}

#[test]
fn a_relative_import_in_a_function() {
    same_as_cpython_files(
        "a_relative_import_in_a_function",
        &[
            (
                "main.py",
                indoc! {"
        import p, p.x
        print(p.f(), p.x.k())
    "},
            ),
            (
                "p/__init__.py",
                indoc! {"
        def f() -> int:
            from .x import v
            from . import x
            return v + x.v
    "},
            ),
            (
                "p/x.py",
                indoc! {"
        v = 1
        def k() -> int:
            from . import f
            from .y import z
            return f() + z
    "},
            ),
            ("p/y.py", "z = 3\n"),
        ],
    );
}

#[test]
fn an_import_in_a_function_of_names_that_a_package_imports() {
    same_as_cpython_files(
        "an_import_in_a_function_of_names_that_a_package_imports",
        &[
            (
                "main.py",
                indoc! {"
        def f() -> None:
            from p import g, v, C, s, T
            from p import m as mm
            def k(x: T) -> int:
                return 1
            print(g(1), v, C().n, s.z, mm.v, k(1))
        f()
    "},
            ),
            (
                "p/__init__.py",
                indoc! {"
        from .m import g, v, C, T
        from . import s, m
    "},
            ),
            ("p/s.py", "z = 9\n"),
            (
                "p/m.py",
                indoc! {"
        T = int | str
        v = 3
        def g(n: int) -> int:
            return n
        class C:
            n = 1
    "},
            ),
        ],
    );
}

#[test]
fn the_types_that_a_function_imports() {
    same_as_cpython_files(
        "the_types_that_a_function_imports",
        &[
            (
                "main.py",
                indoc! {"
        def f() -> None:
            from m import P, TD, Color, N, NT
            a: P = P(1, 2)
            d: TD = {'a': 1}
            e = TD(a=3)
            print(a, d, e, Color.RED, Color['RED'], list(Color), N(3), NT(1, 'a'))
        f()
    "},
            ),
            (
                "m.py",
                indoc! {"
        from typing import NamedTuple, TypedDict, NewType
        from dataclasses import dataclass
        from enum import Enum
        @dataclass
        class P:
            x: int
            y: int
        class TD(TypedDict):
            a: int
        class Color(Enum):
            RED = 1
        N = NewType('N', int)
        class NT(NamedTuple):
            a: int
            b: str
    "},
            ),
        ],
    );
}

#[test]
fn the_attributes_of_a_class_that_a_function_imports() {
    same_as_cpython_files(
        "the_attributes_of_a_class_that_a_function_imports",
        &[
            (
                "main.py",
                indoc! {"
        def f() -> None:
            from m import C, B
            C.n += 1
            class_ = C()
            print(C.n, C.s(2), C.k(), class_.n, issubclass(C, B), isinstance(class_, (int, B)))
            assert C.n == 5, 'bad'
        f()
    "},
            ),
            (
                "m.py",
                indoc! {"
        class B:
            n = 1
        class C(B):
            n = 1
            @staticmethod
            def s(n: int) -> int:
                return n
            @classmethod
            def k(cls) -> str:
                return cls.__name__
    "},
            ),
        ],
    );
}

#[test]
fn a_protocol_that_a_function_imports() {
    same_as_cpython_files(
        "a_protocol_that_a_function_imports",
        &[
            (
                "main.py",
                indoc! {"
        def f() -> None:
            from m import P, use, A
            def g(p: P) -> int:
                return p.k()
            x: P = A()
            print(g(x), use(A()))
        f()
    "},
            ),
            (
                "m.py",
                indoc! {"
        from typing import Protocol
        class P(Protocol):
            def k(self) -> int: ...
        class A:
            def k(self) -> int:
                return 3
        def use(p: P) -> int:
            return p.k()
    "},
            ),
        ],
    );
}

#[test]
fn an_alias_of_an_exception_that_a_function_imports() {
    same_as_cpython_files(
        "an_alias_of_an_exception_that_a_function_imports",
        &[
            (
                "main.py",
                indoc! {"
        def f() -> None:
            from m import V
            try:
                raise V('a')
            except V as e:
                print(repr(e))
        f()
    "},
            ),
            ("m.py", "V = ValueError\n"),
        ],
    );
}

#[test]
fn the_values_that_a_function_imports() {
    same_as_cpython_files(
        "the_values_that_a_function_imports",
        &[
            (
                "main.py",
                indoc! {"
        def f() -> None:
            from m import h, d, t, e, o
            print(h(2), d, t, e, o)
            d['b'] = 3
            from m import d as dd
            print(d is dd)
        f()
    "},
            ),
            (
                "m.py",
                indoc! {"
        from enum import Enum
        class E(Enum):
            A = 1
        from typing import Callable, Final
        h: Callable[[int], int] = lambda n: n
        d = {'a': 1}
        t = (1, 'a')
        e = E.A
        o: object = 4
    "},
            ),
        ],
    );
}

#[test]
fn the_variables_of_a_union_that_a_function_imports() {
    same_as_cpython_files(
        "the_variables_of_a_union_that_a_function_imports",
        &[
            (
                "main.py",
                indoc! {"
        def f() -> None:
            from m import u, v, o, flag
            print(u, v, o is None, flag)
            if isinstance(u, int):
                print(u + 1)
            if o is not None:
                print(o + 1)
        f()
        import m
        m.change()
        f()
    "},
            ),
            (
                "m.py",
                indoc! {"
        u: int | str = 1
        v = 2.5
        o: int | None = None
        flag = True
        def change() -> None:
            global u, o
            u = 'a'
            o = 4
    "},
            ),
        ],
    );
}

#[test]
fn a_function_that_a_function_imports_is_a_value() {
    same_as_cpython_files(
        "a_function_that_a_function_imports_is_a_value",
        &[
            (
                "main.py",
                indoc! {"
        def f() -> None:
            from m import g, C
            cs = [C, C]
            print([c().n for c in cs], sorted([3, 1], key=g), list(map(g, [1])))
            h = g
            print(h(1))
        f()
    "},
            ),
            (
                "m.py",
                indoc! {"
        def g(n: int) -> int:
            return -n
        class C:
            n = 4
    "},
            ),
        ],
    );
}

#[test]
fn replace_of_dataclasses_in_a_function() {
    same_as_cpython_files(
        "replace_of_dataclasses_in_a_function",
        &[
            (
                "main.py",
                indoc! {"
        def f() -> None:
            from dataclasses import replace
            from m import P
            print(replace(P(1), x=2))
        f()
    "},
            ),
            (
                "m.py",
                indoc! {"
        from dataclasses import dataclass
        @dataclass
        class P:
            x: int
    "},
            ),
        ],
    );
}

#[test]
fn an_import_in_a_function_with_args() {
    same_as_cpython_files(
        "an_import_in_a_function_with_args",
        &[
            (
                "main.py",
                indoc! {"
        def f(*args: int, **kw: int) -> None:
            from m import v, g
            for a in args:
                print(a + v, g(*args), g(1, 2, 3))
        f(1, 2)
    "},
            ),
            (
                "m.py",
                indoc! {"
        v = 1
        def g(*xs: int) -> int:
            return sum(xs)
    "},
            ),
        ],
    );
}

#[test]
fn an_import_in_a_function_hides_a_global() {
    same_as_cpython_files(
        "an_import_in_a_function_hides_a_global",
        &[
            (
                "main.py",
                indoc! {"
        x = 'global'
        import math
        def g() -> str:
            return 'global g'
        class C:
            n = 'global C'
        def f() -> None:
            from m import x, g, C
            import m as math
            print(x, g(1), C().n, C.n, math.x)
            max = 3
            print(max)
        def h() -> None:
            from m import max, list as lst
            print(max(1), lst(3))
        f()
        h()
        print(x, g(), C().n, C.n, math.pi)
    "},
            ),
            (
                "m.py",
                indoc! {"
        x = 1
        def max(n: int) -> str:
            return 'my max'
        def list(n: int) -> str:
            return 'my list'
        def g(n: int) -> str:
            return 'm g'
        class C:
            n = 'm C'
    "},
            ),
        ],
    );
}

#[test]
fn a_comprehension_hides_a_name_that_a_function_imports() {
    same_as_cpython_files(
        "a_comprehension_hides_a_name_that_a_function_imports",
        &[
            (
                "main.py",
                indoc! {"
        def f() -> None:
            from m import g
            print([g for g in range(2)], g(5), [(lambda: 1)() for i in range(1)])
        f()
    "},
            ),
            (
                "m.py",
                indoc! {"
        def g(n: int) -> int:
            return n
    "},
            ),
        ],
    );
}

#[test]
fn a_function_captures_the_names_of_an_import() {
    same_as_cpython_files(
        "a_function_captures_the_names_of_an_import",
        &[
            (
                "main.py",
                indoc! {"
        from typing import Callable
        def f(xs: list[int]) -> Callable[[int], int]:
            import m
            import math
            from m import g, x, C
            print(sum(m.g(i) for i in xs), sum(math.sqrt(i) for i in xs), sum(g(i) + x for i in xs))
            print(list(map(lambda i: m.g(i) + g(i) + x + C(i).n, xs)))
            def inner(n: int) -> int:
                def deep(k: int) -> int:
                    return m.g(k) + g(k) + x + int(math.sqrt(16)) + sum(g(j) for j in xs)
                return deep(n) + C(n).n
            return inner
        print(f([1, 2])(3))
    "},
            ),
            (
                "m.py",
                indoc! {"
        x = 10
        def g(n: int) -> int:
            return n + x
        class C:
            def __init__(self, n: int) -> None:
                self.n = n
    "},
            ),
        ],
    );
}

#[test]
fn a_lambda_in_a_loop_captures_the_names_of_an_import() {
    same_as_cpython_files(
        "a_lambda_in_a_loop_captures_the_names_of_an_import",
        &[
            (
                "main.py",
                indoc! {"
        from typing import Callable
        def f() -> None:
            fs: list[Callable[[int], int]] = []
            for i in range(3):
                import m
                from m import h, v
                g: Callable[[int], int] = lambda n: h(n) + m.v + v
                fs.append(g)
                print(g(i))
                m.up()
            print([g(0) for g in fs])
        f()
    "},
            ),
            (
                "m.py",
                indoc! {"
        v = 3
        def h(n: int) -> int:
            return n
        def up() -> None:
            global v
            v += 1
    "},
            ),
        ],
    );
}

#[test]
fn a_function_inside_imports_the_same_module() {
    same_as_cpython_files(
        "a_function_inside_imports_the_same_module",
        &[
            (
                "main.py",
                indoc! {"
        def f() -> None:
            import m
            def g() -> None:
                import m
                from m import v
                print(m.v, v)
            g()
            print(m.v)
        f()
    "},
            ),
            ("m.py", "v = 1\n"),
        ],
    );
}

#[test]
fn a_captured_module_without_a_value_raises_name_error() {
    same_as_cpython_files(
        "a_captured_module_without_a_value_raises_name_error",
        &[
            (
                "main.py",
                indoc! {"
        def f(b: bool) -> None:
            def g() -> int:
                return m.x
            if b:
                import m
            print(g())
        f(True)
        f(False)
    "},
            ),
            ("m.py", "x = 1\n"),
        ],
    );
}

#[test]
fn a_captured_function_of_an_import_without_a_value_raises_name_error() {
    same_as_cpython_files(
        "a_captured_function_of_an_import_without_a_value_raises_name_error",
        &[
            (
                "main.py",
                indoc! {"
        def f(b: bool) -> None:
            def g() -> int:
                return h(1)
            if b:
                from m import h
            print(g())
        f(True)
        try:
            f(False)
        except NameError as e:
            print(e)
        f(False)
    "},
            ),
            (
                "m.py",
                indoc! {"
        def h(n: int) -> int:
            return n
    "},
            ),
        ],
    );
}

#[test]
fn the_annotation_of_a_class_that_a_function_did_not_import() {
    same_as_cpython_314_files(
        "the_annotation_of_a_class_that_a_function_did_not_import",
        &[
            (
                "main.py",
                indoc! {"
        def f(b: bool) -> None:
            from m import C, T
            import m
            from typing import List
            def g(c: C, t: T, d: m.C, l: List[int]) -> C:
                return c
            print(g(C(), 1, C(), []).n)
            if b:
                from m import D
            def h(d: D) -> int:
                return 1
            print('h')
        f(True)
        f(False)
    "},
            ),
            (
                "m.py",
                indoc! {"
        T = int | str
        class C:
            n = 1
        class D:
            n = 1
    "},
            ),
        ],
    );
}

#[test]
fn the_annotation_of_a_type_that_a_function_did_not_import() {
    same_as_cpython_314_files(
        "the_annotation_of_a_type_that_a_function_did_not_import",
        &[
            (
                "main.py",
                indoc! {"
        def f(b: bool) -> None:
            if b:
                from m import T
                from typing import List
                import m
            def h(d: T) -> int:
                return 1
            print('h')
        f(True)
        f(False)
    "},
            ),
            ("m.py", "T = int | str\n"),
        ],
    );
}

#[test]
fn the_annotation_of_typing_that_a_function_did_not_import() {
    same_as_cpython_314_files(
        "the_annotation_of_typing_that_a_function_did_not_import",
        &[(
            "main.py",
            indoc! {"
        def f(b: bool) -> None:
            if b:
                from typing import List
            def h(d: List[int]) -> int:
                return 1
            print('h')
        f(True)
        f(False)
    "},
        )],
    );
}

#[test]
fn the_annotation_through_a_module_that_a_function_did_not_import() {
    same_as_cpython_314_files(
        "the_annotation_through_a_module_that_a_function_did_not_import",
        &[
            (
                "main.py",
                indoc! {"
        def f(b: bool) -> None:
            if b:
                import m
            def h(d: m.C) -> int:
                return 1
            print('h')
        f(True)
        f(False)
    "},
            ),
            (
                "m.py",
                indoc! {"
        class C:
            n = 1
    "},
            ),
        ],
    );
}

#[test]
fn a_del_of_a_function_that_a_function_imports() {
    same_as_cpython_files(
        "a_del_of_a_function_that_a_function_imports",
        &[
            (
                "main.py",
                indoc! {"
        def f(n: int) -> None:
            from m import g, v
            for i in range(2):
                print(i)
                try:
                    print(g(1), v)
                except UnboundLocalError as e:
                    print(e)
                if i == 0 and n > 0:
                    del g
                    from m import g
                if i == 1:
                    del g
                    return
        f(1)
    "},
            ),
            (
                "m.py",
                indoc! {"
        v = 1
        def g(n: int) -> int:
            return n
    "},
            ),
        ],
    );
}

#[test]
fn a_function_imports_or_assigns_a_variable() {
    same_as_cpython_files(
        "a_function_imports_or_assigns_a_variable",
        &[
            (
                "main.py",
                indoc! {"
        def f(b: bool) -> int:
            if b:
                from m import x
            else:
                x = 5
            return x
        def g(b: bool) -> int | None:
            try:
                from m import y
            except ImportError:
                y = 7
            return y
        print(f(True), f(False), g(True))
    "},
            ),
            (
                "m.py",
                indoc! {"
        x = 1
        y: int | None = 2
    "},
            ),
        ],
    );
}

#[test]
fn the_name_error_suggests_a_module_that_the_function_imports() {
    same_as_cpython_files(
        "the_name_error_suggests_a_module_that_the_function_imports",
        &[
            (
                "main.py",
                indoc! {"
        def f(n: int) -> None:
            if n > 0:
                import valua
            print(value)
        try:
            f(1)
        finally:
            pass
        value = 1
    "},
            ),
            ("valua.py", "z = 1\n"),
        ],
    );
}

#[test]
fn the_name_error_suggests_a_module_that_the_function_around_imports() {
    same_as_cpython_files(
        "the_name_error_suggests_a_module_that_the_function_around_imports",
        &[
            (
                "main.py",
                indoc! {"
        def f(n: int) -> None:
            import values
            def g() -> None:
                print(values.z, valuess)
            g()
        f(1)
        valuess = 1
    "},
            ),
            ("values.py", "z = 1\n"),
        ],
    );
}

#[test]
fn the_attribute_error_in_a_function_in_a_cycle() {
    same_as_cpython_files(
        "the_attribute_error_in_a_function_in_a_cycle",
        &[
            ("main.py", "import a\n"),
            (
                "a.py",
                indoc! {"
        def f() -> int:
            import b
            return b.late
        import b
    "},
            ),
            (
                "b.py",
                indoc! {"
        import a
        a.f()
        late = 1
    "},
            ),
        ],
    );
}

#[test]
fn the_import_error_in_a_function_in_a_cycle() {
    same_as_cpython_files(
        "the_import_error_in_a_function_in_a_cycle",
        &[
            ("main.py", "import a\n"),
            (
                "a.py",
                indoc! {"
        def f() -> int:
            from b import late
            return late
        import b
    "},
            ),
            (
                "b.py",
                indoc! {"
        import a
        a.f()
        late = 1
    "},
            ),
        ],
    );
}

#[test]
fn an_import_in_a_function_breaks_a_cycle() {
    same_as_cpython_files(
        "an_import_in_a_function_breaks_a_cycle",
        &[
            (
                "main.py",
                indoc! {"
        import a
        print(a.f())
    "},
            ),
            (
                "a.py",
                indoc! {"
        import b
        def f() -> int:
            return b.g() + 1
        base = 5
    "},
            ),
            (
                "b.py",
                indoc! {"
        def g() -> int:
            from a import base
            from a import f
            import a
            return base + a.base
    "},
            ),
        ],
    );
}

#[test]
fn the_traceback_of_an_import_in_a_function() {
    same_as_cpython_files(
        "the_traceback_of_an_import_in_a_function",
        &[
            (
                "main.py",
                indoc! {"
        def f() -> None:
            import m; from q import (
               z)
        f()
    "},
            ),
            ("m.py", ""),
            (
                "q.py",
                indoc! {"
        def k(n: int) -> int:
            return 1 // n
        z = k(0)
    "},
            ),
        ],
    );
}

#[test]
fn the_exception_of_an_import_in_a_function() {
    same_as_cpython_files(
        "the_exception_of_an_import_in_a_function",
        &[
            (
                "main.py",
                indoc! {"
        def f() -> None:
            import bad
        try:
            f()
        except ValueError as e:
            print(e)
        def g() -> None:
            from bad2 import x
            print(x)
        g()
    "},
            ),
            ("bad.py", "raise ValueError('no')\n"),
            (
                "bad2.py",
                indoc! {"
        x = 1
        def k() -> None:
            raise KeyError('k')
        k()
    "},
            ),
        ],
    );
}

#[test]
fn the_traceback_of_a_call_through_a_module_that_a_function_imports() {
    same_as_cpython_files(
        "the_traceback_of_a_call_through_a_module_that_a_function_imports",
        &[
            (
                "main.py",
                indoc! {"
        def f() -> None:
            import m
            from m import k
            (m
              .g(
                0))
        def f2() -> None:
            import m
            print(m
              .h(
                0).zz(
                  0))
        try:
            f()
        finally:
            f2()
    "},
            ),
            (
                "m.py",
                indoc! {"
        class K:
            def zz(self, n: int) -> int:
                return 1 // n
        def g(n: int) -> int:
            return 1 // n
        def h(n: int) -> K:
            return K()
        k = 1
    "},
            ),
        ],
    );
}

#[test]
fn the_traceback_of_a_call_through_a_module_that_both_import() {
    same_as_cpython_files(
        "the_traceback_of_a_call_through_a_module_that_both_import",
        &[
            (
                "main.py",
                indoc! {"
        import m
        def f() -> None:
            import m
            (m
              .g(
                0))
        def f2() -> None:
            (m
              .g(
                0))
        try:
            f()
        finally:
            f2()
    "},
            ),
            (
                "m.py",
                indoc! {"
        def g(n: int) -> int:
            return 1 // n
    "},
            ),
        ],
    );
}

#[test]
fn an_import_in_a_function_takes_frames_of_the_limit_of_the_recursion() {
    same_as_cpython_files(
        "an_import_in_a_function_takes_frames_of_the_limit_of_the_recursion",
        &[
            (
                "main.py",
                indoc! {"
        def rec(n: int) -> int:
            try:
                return rec(n + 1)
            except RecursionError:
                return n
        def f() -> int:
            from q import D
            return D
        print(f())
    "},
            ),
            (
                "q.py",
                indoc! {"
        def rec(n: int) -> int:
            try:
                return rec(n + 1)
            except RecursionError:
                return n
        D = rec(0)
    "},
            ),
        ],
    );
}

#[test]
fn an_import_in_a_function_that_the_compiler_refuses() {
    let cases: [(&[(&str, &str)], &str); 9] = [
        (
            &[
                (
                    "main.py",
                    indoc! {"
        def f() -> None:
            global m
            import m
        f()
    "},
                ),
                ("m.py", "x = 1\n"),
            ],
            "an import of a global in a function",
        ),
        (
            &[
                (
                    "main.py",
                    indoc! {"
        class A:
            import m
            y = 1
        print(A.y)
    "},
                ),
                ("m.py", "x = 1\n"),
            ],
            "this statement in a class",
        ),
        (
            &[
                (
                    "main.py",
                    indoc! {"
        def f(x: int) -> None:
            from m import x
            print(x)
        f(2)
    "},
                ),
                ("m.py", "x = 1\n"),
            ],
            "an import that binds a parameter",
        ),
        (
            &[
                (
                    "main.py",
                    indoc! {"
        def f() -> None:
            import m as self
        f()
    "},
                ),
                ("m.py", ""),
            ],
            "an import that binds self",
        ),
        (
            &[
                (
                    "main.py",
                    indoc! {"
        def f() -> None:
            import m
            print(m.v)
            del m
        f()
    "},
                ),
                ("m.py", "v = 1\n"),
            ],
            "a name of an import as a value",
        ),
        (
            &[
                (
                    "main.py",
                    indoc! {"
        def f(b: bool) -> int:
            if b:
                from m import g
            else:
                def g(n: int) -> int:
                    return n
            return g(2)
        print(f(True))
    "},
                ),
                (
                    "m.py",
                    indoc! {"
        def g(n: int) -> int:
            return -n
    "},
                ),
            ],
            "a name of an import and of a variable",
        ),
        (
            &[
                (
                    "main.py",
                    indoc! {"
        def f() -> None:
            try:
                import m
            except ImportError:
                m = None
            print(m)
        f()
    "},
                ),
                ("m.py", ""),
            ],
            "a name of an import and of a variable",
        ),
        (
            &[
                (
                    "main.py",
                    indoc! {"
        def f(b: bool) -> int:
            if b:
                from m import g
            else:
                from n import g
            return g(2)
        print(f(True))
    "},
                ),
                (
                    "m.py",
                    indoc! {"
        def g(n: int) -> int:
            return -n
    "},
                ),
                (
                    "n.py",
                    indoc! {"
        def g(n: int) -> int:
            return n
    "},
                ),
            ],
            "a name of two imports",
        ),
        (
            &[
                (
                    "main.py",
                    indoc! {"
        def f() -> None:
            from m import g
        f()
    "},
                ),
                (
                    "m.py",
                    indoc! {"
        for i in range(2):
            def g(n: int = i) -> int:
                return n
    "},
                ),
            ],
            "an import of a function with a def in a loop",
        ),
    ];
    for (i, (files, what)) in cases.iter().enumerate() {
        let name = format!("function_import_{i}");
        assert_eq!(unsupported_files(&name, files), *what);
    }
}

#[test]
fn round_calls_the_method_of_a_class_of_a_module() {
    same_as_cpython_files(
        "round_calls_the_method_of_a_class_of_a_module",
        &[
            (
                "main.py",
                indoc! {"
                    from m import R, T, U


                    def f(r: R) -> int:
                        return round(r)


                    t: T = U()
                    print(round(t), round(t, 2), round(T()), f(t), f(T()))
                "},
            ),
            (
                "m.py",
                indoc! {"
                    from typing import Protocol


                    class R(Protocol):
                        def __round__(self, n: int = 0) -> int: ...


                    class T:
                        def __round__(self, n: int = 0) -> int:
                            return 7 + n


                    class U(T):
                        def __round__(self, n: int = 0) -> int:
                            return -7 - n
                "},
            ),
        ],
    );
}

#[test]
fn a_function_assigns_an_attribute_of_a_class_that_it_imports() {
    same_as_cpython_files(
        "a_function_assigns_an_attribute_of_a_class_that_it_imports",
        &[
            (
                "main.py",
                indoc! {"
                    class A:
                        n: int = 5


                    class B(A):
                        pass


                    def f() -> None:
                        from m import B
                        from m import B as C
                        import m
                        B.n = 2
                        C.n += 1
                        m.D.n = 4
                        print(B.n, m.D.n, m.A.n)


                    f()
                    A.n = 7
                    print(B.n, A.n)
                "},
            ),
            (
                "m.py",
                indoc! {"
                    class A:
                        n: int = 0


                    class B(A):
                        pass


                    class D(A):
                        pass
                "},
            ),
        ],
    );
}

#[test]
fn a_private_name_of_a_module_outside_the_classes() {
    same_as_cpython_files(
        "a_private_name_of_a_module_outside_the_classes",
        &[
            (
                "main.py",
                indoc! {"
                    import m


                    class C:
                        def __init__(self) -> None:
                            self.__x = 4

                        def get(self) -> int:
                            return self.__x


                    def f() -> int:
                        import m as k
                        return k.__x + m.__f()


                    print(m.__x, f(), C().get())
                "},
            ),
            (
                "m.py",
                indoc! {"
                    __x = 3


                    def __f() -> int:
                        return 1
                "},
            ),
        ],
    );
}

#[test]
fn a_variable_of_a_module_that_changes_after_a_test_stops_the_program() {
    stops_with(
        "variable_after_test",
        &[
            (
                "main.py",
                indoc! {"
                    import m
                    if m.g is not None:
                        m.reset()
                        print(m.g.upper())
                "},
            ),
            (
                "m.py",
                indoc! {"
                    g: str | None = 'a'


                    def reset() -> None:
                        global g
                        g = None
                "},
            ),
        ],
        "",
        "the variable of the module has a value of another type than the checker gives it",
    );
}

#[cfg(unix)]
#[test]
fn the_import_error_has_the_repr_of_the_path() {
    let dirs = ["it's", "it's \"x\"", "a\\b\tc\u{1}\u{7f}", "ação\u{a0}'"];
    for (i, dir) in dirs.into_iter().enumerate() {
        let file = |name: &str| format!("{dir}/{name}.py");
        same_as_cpython_files(
            &format!("import_error_repr_{i}"),
            &[
                (&file("main"), "import a\n"),
                (&file("a"), "import b\n\nx = 1\n"),
                (&file("b"), "from a import x\n\nprint(x)\n"),
            ],
        );
    }
}

#[test]
fn a_program_takes_the_generators_of_a_module() {
    same_as_cpython_files(
        "a_program_takes_the_generators_of_a_module",
        &[
            (
                "main.py",
                indoc! {"
                    import m
                    from m import K, g

                    for x in g(2):
                        print(x)
                    print(list(m.g(3)), list(K()))
                    list(m.bad())
                "},
            ),
            (
                "m.py",
                indoc! {"
                    from typing import Iterator


                    def g(n: int) -> Iterator[int]:
                        for i in range(n):
                            yield i


                    class K:
                        def __iter__(self) -> Iterator[str]:
                            yield 'k'


                    def bad() -> Iterator[int]:
                        yield [1][3]
                "},
            ),
        ],
    );
}

#[test]
fn a_yield_in_a_try_with_an_except_of_a_module() {
    same_as_cpython_files(
        "a_yield_in_a_try_with_an_except_of_a_module",
        &[
            (
                "main.py",
                indoc! {"
                    from typing import Iterator
                    import m
                    from m import E as Z
                    def g() -> Iterator[int]:
                        from m import E as L
                        try:
                            yield 1
                            raise m.E('a')
                        except Z as e:
                            yield 2
                            print(repr(e))
                        try:
                            yield 3
                            raise m.E('b')
                        except m.E as e:
                            print(repr(e))
                        try:
                            yield 4
                            raise m.E('c')
                        except L as e:
                            print(repr(e))
                    print(list(g()))
                "},
            ),
            (
                "m.py",
                indoc! {"
                    class E(Exception):
                        pass
                "},
            ),
        ],
    );
}

#[test]
fn an_import_that_a_constant_test_leaves_out_loads_nothing() {
    same_as_cpython_files(
        "an_import_that_a_constant_test_leaves_out_loads_nothing",
        &[
            (
                "main.py",
                indoc! {"
                    if 0:
                        import m
                        print(m.x)
                    if 1:
                        import n
                    else:
                        import m
                    print(n.x)
                "},
            ),
            // The compiler does not take this module.
            ("m.py", "def x() -> None:\n    pass\ndel x\n"),
            ("n.py", "x = 1\n"),
        ],
    );
}

/// The names of a generic class, of its aliases and of a generic `type`
/// statement of a module.
#[test]
fn a_module_gives_the_aliases_of_a_generic_class() {
    same_as_cpython_files(
        "aliases_through_module",
        &[
            (
                "main.py",
                indoc! {"
                    import lib
                    from lib import A, C, L
                    Z = lib.C[str]
                    W = C[str]
                    print(A(1).x + 1, lib.A(2).x + 1, Z('a').x + 'b', W('q').x)
                    def f(x: L[int], y: lib.L[str]) -> int:
                        return x[0] + len(y)
                    print(f([1], ['a']))
                    def g() -> int:
                        return A(3).x + lib.A(4).x
                    print(g())
                "},
            ),
            (
                "lib.py",
                indoc! {"
                    class C[T]:
                        def __init__(self, x: T) -> None:
                            self.x = x
                    A = C[int]
                    type L[T] = list[T]
                "},
            ),
        ],
    );
}

/// Another name of a function takes a keyword through the module and through
/// an import.
#[test]
fn a_call_through_a_name_of_a_module_takes_a_keyword() {
    same_as_cpython_files(
        "name_of_function_keyword",
        &[
            (
                "main.py",
                indoc! {"
                    import m
                    from m import insort

                    print(insort([1, 3], 2, key=lambda n: -n))
                    print(m.insort([1, 3], 2, lo=1))
                "},
            ),
            (
                "m.py",
                indoc! {"
                    from typing import Callable


                    def insort_right(
                        a: list[int],
                        x: int,
                        lo: int = 0,
                        *,
                        key: Callable[[int], int] | None = None,
                    ) -> str:
                        return f'{a} {x} {lo} {x if key is None else key(x)}'


                    insort = insort_right
                "},
            ),
        ],
    );
}

/// The comprehension is the first use of `re` in the program, and the
/// module of the prelude loads while the module of the program does.
#[test]
fn a_comprehension_of_an_imported_module_loads_the_prelude() {
    let theirs = same_as_cpython_files(
        "comprehension_of_module_loads_prelude",
        &[
            ("main.py", "import m\nprint(m.xs)\n"),
            (
                "m.py",
                "import re\nxs = [re.sub('a', 'z', s) for s in ['banana']]\n",
            ),
        ],
    );
    assert_runs_to_the_end(&theirs);
}
