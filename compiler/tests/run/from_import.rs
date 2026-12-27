//! The names that `from m import x` gives.

use indoc::indoc;

use crate::{
    compile_file, python, run_module, same_as_cpython_314_files, same_as_cpython_files,
    unsupported_files, write_files,
};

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
