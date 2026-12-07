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
        ("print(m.f)", "print of a function"),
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
