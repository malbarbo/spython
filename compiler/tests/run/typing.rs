//! The names of `typing`.

use indoc::indoc;

use super::{
    path, run, same_as_cpython, same_as_cpython_314, stops_with_limit, succeeds_as_cpython,
    unsupported, unsupported_at,
};

#[test]
fn the_old_names_of_typing_annotate_as_the_builtins_do() {
    same_as_cpython(
        "the_old_names_of_typing_annotate_as_the_builtins_do",
        indoc! {"
            from typing import Dict, List, Literal, Optional, Self, Set, Union


            class P:
                x: int

                def __init__(self, x: int) -> None:
                    self.x = x

                def same(self) -> Self:
                    return self


            def f(xs: List[int], d: Dict[str, int], s: Set[str], o: Optional[int]) -> int:
                if o is None:
                    return len(xs) + len(d) + len(s)
                return o


            def g(u: Union[int, str], m: Literal['a', 'b']) -> Union[int, str]:
                if isinstance(u, int):
                    return u + 1
                return m


            print(f([1], {'a': 1}, {'b'}, None), f([], {}, set(), 5))
            print(g(1, 'a'), g('x', 'b'))
            print(P(3).same().x)
        "},
    );
}

#[test]
fn a_final_variable_takes_the_type_of_its_value() {
    same_as_cpython(
        "a_final_variable_takes_the_type_of_its_value",
        indoc! {"
            from typing import Final

            N: Final = 3
            NAME: Final = 'ana'
            RATE: Final[float] = 2.0


            def f() -> float:
                limit: Final = 0.5
                return float(N) * RATE + limit


            print(N, NAME, RATE, f())
        "},
    );
}

#[test]
fn a_call_of_a_function_that_never_returns_ends_the_body() {
    same_as_cpython(
        "a_call_of_a_function_that_never_returns_ends_the_body",
        indoc! {"
            from typing import NoReturn


            def fail(m: str) -> NoReturn:
                raise ValueError(m)


            def f(x: int) -> int:
                if x > 0:
                    return x
                fail('negative')


            print(f(1))
            print(f(-1))
        "},
    );
}

#[test]
fn a_call_of_a_function_of_never_ends_a_branch() {
    same_as_cpython(
        "a_call_of_a_function_of_never_ends_a_branch",
        indoc! {"
            from typing import Never


            def stop() -> Never:
                while True:
                    raise RuntimeError('stop')


            def g(x: int) -> str:
                if x > 0:
                    return 'a'
                else:
                    stop()


            print(g(1))
            print(g(-1))
        "},
    );
}

#[test]
fn a_method_of_never_ends_a_branch() {
    same_as_cpython(
        "a_method_of_never_ends_a_branch",
        indoc! {"
            from typing import NoReturn


            class Stop:
                def stop(self) -> NoReturn:
                    raise RuntimeError('stop')


            def g(x: int, s: Stop) -> str:
                if x > 0:
                    return 'a'
                s.stop()


            print(g(1, Stop()))
            print(g(-1, Stop()))
        "},
    );
}

#[test]
fn final_and_override_give_back_what_they_decorate() {
    same_as_cpython(
        "final_and_override_give_back_what_they_decorate",
        indoc! {"
            from dataclasses import dataclass
            from typing import final, override


            class A:
                def f(self) -> int:
                    return 1


            @final
            class B(A):
                @override
                @final
                def f(self) -> int:
                    return 2


            @final
            @dataclass
            class P:
                x: int


            @dataclass
            @final
            class Q:
                y: str


            print(B().f(), P(3), Q('a'))
        "},
    );
}

#[test]
fn a_decorator_of_typing_before_its_import_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            class A:
                @override  # ty: ignore[unresolved-reference]
                def __str__(self) -> str:
                    return 'a'


            from typing import override
        "}),
        "this def"
    );
}

#[test]
fn a_call_of_an_overloaded_function_runs_the_implementation() {
    same_as_cpython(
        "a_call_of_an_overloaded_function_runs_the_implementation",
        indoc! {"
            from typing import overload


            def note(x: int) -> int:
                print('default', x)
                return x


            @overload
            def f(x: int, scale: int = note(1)) -> int: ...
            @overload
            def f(x: str, scale: int = note(2)) -> str: ...
            def f(x: int | str, scale: int = note(3)) -> int | str:
                if isinstance(x, int):
                    return x * scale
                return x * scale


            class C:
                @overload
                def get(self, k: int) -> int: ...
                @overload
                def get(self, k: str) -> str: ...
                def get(self, k: int | str) -> int | str:
                    return k


            def outer() -> str:
                @overload
                def g(v: int) -> int: ...
                @overload
                def g(v: str) -> str: ...
                def g(v: int | str) -> int | str:
                    return v

                return str(g(2) + 1) + g('b').upper()


            n = f(2)
            s = f('ab', scale=2)
            print(n + 1, s.upper(), f(x=4, scale=2))
            c = C()
            print(c.get(1) + 1, c.get(k='k').upper())
            print(outer())
        "},
    );
}

#[test]
fn an_overload_apart_from_its_implementation_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            from typing import overload


            @overload
            def f(x: int) -> int: ...
            print('between')
            @overload
            def f(x: str) -> str: ...
            def f(x: int | str) -> int | str:
                return x
        "}),
        "an overload without a def of its name after it"
    );
}

#[test]
fn an_overload_in_a_function_names_a_later_class() {
    same_as_cpython_314(
        "overload_later_class",
        indoc! {"
            from typing import overload


            def f() -> None:
                @overload
                def g(x: A) -> int: ...
                @overload
                def g(x: str) -> str: ...
                def g(x: object) -> int | str:
                    return 'a'
                print(g('a'))


            f()


            class A:
                pass
        "},
    );
}

#[test]
fn an_alias_of_a_type_annotates_as_its_type() {
    same_as_cpython(
        "an_alias_of_a_type_annotates_as_its_type",
        indoc! {"
            from dataclasses import dataclass
            from typing import Literal, Optional, TypeAlias


            @dataclass
            class A:
                x: int


            @dataclass
            class B:
                y: str


            Forma = A | B
            Velha: TypeAlias = A | B
            Matriz = list[list[int]]
            Talvez = Optional[int]
            Dir = Literal['N', 'S']
            type Nova = A | B
            type Nome = str


            def f(v: Forma, w: Velha, z: Nova, n: Nome) -> str:
                if isinstance(v, A) and isinstance(w, B) and isinstance(z, A):
                    return str(v.x) + w.y + str(z.x) + n
                return n


            def g(m: Matriz, t: Talvez, d: Dir) -> int:
                if t is None:
                    return len(m)
                return t


            print(f(A(1), B('b'), A(2), 'n'), g([[1], [2]], None, 'N'), g([], 7, 'S'))
        "},
    );
}

#[test]
fn a_new_type_gives_back_its_argument() {
    same_as_cpython(
        "a_new_type_gives_back_its_argument",
        indoc! {"
            from typing import NewType

            Id = NewType('Id', int)
            Name = NewType('Name', str)


            def next_id(i: Id) -> Id:
                return Id(i + 1)


            print(next_id(Id(3)), Name('ana').upper())
        "},
    );
}

#[test]
fn a_call_of_a_new_type_before_its_assignment_raises_name_error() {
    same_as_cpython(
        "a_call_of_a_new_type_before_its_assignment_raises_name_error",
        indoc! {"
            from typing import NewType


            def make() -> int:
                return Id(3)


            print(make())
            Id = NewType('Id', int)
        "},
    );
}

#[test]
fn a_type_as_a_value_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            Forma = int | str
            print(Forma)
        "}),
        "a type as a value"
    );
}

#[test]
fn a_call_of_an_alias_of_a_builtin_class_makes_an_object_of_the_class() {
    same_as_cpython(
        "a_call_of_an_alias_of_a_builtin_class_makes_an_object_of_the_class",
        indoc! {"
            from typing import TypeAlias

            IntList = list[int]
            Contagem: TypeAlias = dict[str, int]
            xs = [1, 2]
            d = {'a': 1}
            print(IntList(xs), IntList(xs) is xs, Contagem(d), Contagem(d) is d)
        "},
    );
}

#[test]
fn an_annotation_of_the_module_names_a_later_type() {
    same_as_cpython_314(
        "an_annotation_of_the_module_names_a_later_type",
        indoc! {"
            from typing import Protocol, TypedDict


            def f(v: Forma, p: P | None = None) -> T | None:
                print(v)
                return None


            class P(Protocol):
                def m(self, c: C) -> C: ...


            class T(TypedDict):
                c: C


            f(1)


            class C:
                def m(self, c: C) -> C:
                    return c


            type Forma = int | str
            t: T = {'c': C()}
            print(f('a', C()), len(t))
        "},
    );
}

#[test]
fn assert_never_ends_the_body() {
    same_as_cpython(
        "assert_never_ends_the_body",
        indoc! {"
            from typing import assert_never


            def f(x: int | str) -> str:
                if isinstance(x, int):
                    return 'int'
                elif isinstance(x, str):
                    return 'str'
                else:
                    assert_never(x)


            print(f(1), f('a'))
        "},
    );
}

#[test]
fn a_call_of_an_object_whose_call_returns_never_ends_the_body() {
    same_as_cpython(
        "a_call_of_an_object_whose_call_returns_never_ends_the_body",
        indoc! {"
            from typing import NoReturn


            class Fail:
                def __call__(self) -> NoReturn:
                    raise ValueError('stop')


            def f(x: int, fail: Fail) -> int:
                if x > 0:
                    return x
                fail()


            print(f(1, Fail()))
            print(f(0, Fail()))
        "},
    );
}

#[test]
fn an_overload_of_none_gives_none() {
    same_as_cpython(
        "an_overload_of_none_gives_none",
        indoc! {"
            from typing import overload


            @overload
            def f(x: int) -> None: ...
            @overload
            def f(x: str) -> str: ...
            def f(x: int | str) -> str | None:
                if isinstance(x, int):
                    return None
                return x


            f(1)
            print(f('a').upper())
        "},
    );
}

/// An item of a list, of a tuple and of a `dict` holds an overloaded
/// function, whose call gives the type of the overload.
#[test]
fn an_overloaded_function_in_a_container() {
    same_as_cpython(
        "an_overloaded_function_in_a_container",
        indoc! {"
            from typing import overload

            ms = [str.lower, str.upper]
            for m in ms:
                print(m('aB'), m is str.upper)


            @overload
            def f(x: int) -> int: ...
            @overload
            def f(x: str, n: int = 2) -> str: ...
            def f(x: int | str, n: int = 2) -> int | str:
                if isinstance(x, int):
                    return x + n
                return x * n


            @overload
            def g(x: int) -> int: ...
            @overload
            def g(x: str, n: int = 2) -> str: ...
            def g(x: int | str, n: int = 3) -> int | str:
                if isinstance(x, int):
                    return x * n
                return x + str(n)


            fs = [f, g]
            for h in fs:
                a = h(1)
                b = h('a')
                print(a + 1, b + '!', h('b', 5), h is f, h == g)
            d = {'f': f, 'g': g}
            print(d['g'](7) + 1, d['f']('x', 3) + 'y')
            t = (f, 1)
            print(t[0](4) + t[1])
            one = [f]
            one.append(g)
            print(one[1]('z'), f in one, one.index(g))
            ps = [(f, 1, 'a'), (g, 2, 'b')]
            for q, i, s in ps:
                print(q(i), q(s))


            def pick(n: int) -> None:
                @overload
                def k(x: int) -> int: ...
                @overload
                def k(x: str) -> str: ...
                def k(x: int | str) -> int | str:
                    return x if isinstance(x, str) else x + n
                ks = [k]
                print(ks[0](1) + 1, ks[0]('a'))


            pick(3)
        "},
    );
}

#[test]
fn an_overloaded_function_in_a_list_that_gives_another_type_stops() {
    let name = "an_overloaded_function_in_a_list_that_gives_another_type_stops";
    let output = run(
        name,
        indoc! {"
            from typing import overload


            @overload
            def f(x: int) -> int: ...
            @overload
            def f(x: str) -> str: ...
            def f(x: int | str) -> int | str:
                return 1


            fs = [f]
            print(fs[0](1))
            s = fs[0]('a')
        "},
    );
    stops_with_limit(
        &output,
        "1\n",
        &format!(
            "Traceback (most recent call last):\n  \
             File \"{}\", line 14, in <module>\n    \
             s = fs[0]('a')\n",
            path(name, "py").display()
        ),
        "the result of the call is not of the type of its overload",
    );
}

/// The type of the value of a method keeps the overloads alone.
#[test]
fn an_overloaded_method_in_a_list_is_unsupported() {
    let source = indoc! {"
        from typing import overload


        class C:
            @overload
            def m(self, x: int) -> int: ...
            @overload
            def m(self, x: str) -> str: ...
            def m(self, x: int | str) -> int | str:
                return x


        ms = [C().m]
    "};
    assert_eq!(
        unsupported(source),
        "a list of this type: list[Overload[(x: int) -> int, (x: str) -> str]]"
    );
}

#[test]
fn a_result_of_another_type_than_its_overload_stops_the_program() {
    let name = "a_result_of_another_type_than_its_overload_stops_the_program";
    let output = run(
        name,
        indoc! {"
            from typing import overload


            @overload
            def f(x: int) -> int: ...
            @overload
            def f(x: str) -> str: ...
            def f(x: int | str) -> int | str:
                return 'lie'


            n = f(1)
            print(n + 1)
        "},
    );
    stops_with_limit(
        &output,
        "",
        &format!(
            "Traceback (most recent call last):\n  \
             File \"{}\", line 12, in <module>\n    \
             n = f(1)\n",
            path(name, "py").display()
        ),
        "the result of the call is not of the type of its overload",
    );
}

#[test]
fn the_annotations_of_a_def_in_a_function_name_the_types_of_the_module() {
    same_as_cpython(
        "annotations_inner_def",
        indoc! {"
            from typing import Protocol, NewType


            class C:
                def __init__(self, x: int) -> None:
                    self.x = x

                def v(self) -> int:
                    return self.x


            class P(Protocol):
                def v(self) -> int: ...


            type T = int | str
            N = NewType('N', int)
            D = C
            U = int | str


            def f(n: int) -> int:
                def h(c: C, p: P, cs: list[C]) -> C:
                    return C(c.x + p.v() + len(cs))

                def k(t: T, d: D, u: U, n: N) -> list[C]:
                    print(t, u, n)
                    return [d, C(1)]
                a = C(n)
                return h(a, a, [a]).x + len(k(1, a, 'x', N(3)))


            class Q:
                def m(self) -> int:
                    def h(c: C) -> int:
                        return c.x
                    return h(C(3))


            print(f(2), Q().m())
        "},
    );
}

#[test]
fn an_annotation_in_a_function_before_its_class_raises_name_error() {
    same_as_cpython(
        "annotations_before_class",
        indoc! {"
            def f() -> None:
                print('f')

                def h(x: int, c: Coisa) -> None:
                    print(x)
                h(1, Coisa())


            try:
                f()
            except NameError as e:
                print(e)


            class Coisa:
                pass


            f()
        "},
    );
}

#[test]
fn an_annotation_in_a_function_before_its_alias() {
    same_as_cpython_314(
        "annotations_before_alias",
        indoc! {"
            def f() -> None:
                def h(
                    x: int,
                    c: list[D] = []
                ) -> D:
                    return C()
                h(1)


            class C:
                pass


            Dx = 1
            f()
            D = C
        "},
    );
}

#[test]
fn an_annotation_in_a_function_before_its_type() {
    same_as_cpython_314(
        "annotations_before_type",
        indoc! {"
            def f() -> None:
                def h(c: T) -> None:
                    pass
                h(1)


            f()
            type T = int | str
        "},
    );
}

#[test]
fn a_literal_string_is_a_str() {
    same_as_cpython(
        "a_literal_string_is_a_str",
        indoc! {"
            from typing import LiteralString


            def tag(s: LiteralString) -> LiteralString:
                return s + '!'


            X: LiteralString = 'abc'
            xs: list[LiteralString] = ['a', 'b']
            print(tag('x'), X, xs, tag(X).upper(), '|'.join(xs))
        "},
    );
}

/// Asserts that the compiled `source` prints `stdout`, then stops with the
/// limit `text` and a traceback of `frames`, without the indentation that
/// all of its lines share, where `{file}` stands for the path of the
/// program. CPython runs the program to its end, or raises where another
/// type has no such operation.
fn stops_with_a_limit(name: &str, source: &str, stdout: &str, frames: &str, text: &str) {
    let output = run(name, source);
    let file = path(name, "py").display().to_string();
    let frames: String = (frames.lines())
        .map(|line| format!("  {}\n", line.replace("{file}", &file)))
        .collect();
    stops_with_limit(
        &output,
        stdout,
        &format!("Traceback (most recent call last):\n{frames}"),
        text,
    );
}

/// The checker gives `dict[Unknown, Unknown]` to a `dict` that `isinstance`
/// finds in an `object`, and takes it as a `dict` with keys of `str`. The
/// cast has no site, so the traceback starts at the caller.
#[test]
fn a_failed_cast_stops_with_a_traceback() {
    stops_with_a_limit(
        "a_failed_cast_stops_with_a_traceback",
        indoc! {"
            def g(d: dict[str, object]) -> None:
                for k in d:
                    print(k.upper())


            def f(o: object) -> None:
                if isinstance(o, dict):
                    g(o)


            f({'a': 1})
            f({1: 1})
        "},
        "A\n",
        indoc! {r#"
              File "{file}", line 12, in <module>
                f({1: 1})
                ~^^^^^^^^
              File "{file}", line 8, in f
                g(o)
                ~^^^
        "#},
        "a value is not of the type that the checker gives it",
    );
}

/// The checker gives a parameter for each key of the `TypedDict`.
#[test]
fn kwargs_with_unpack_are_unsupported() {
    let source = indoc! {"
        from typing import TypedDict, Unpack


        class K(TypedDict):
            a: int
            b: str


        def f(**kwargs: Unpack[K]) -> None:
            print(kwargs)


        f(a=1, b='x')
    "};
    assert_eq!(
        unsupported_at(source),
        ("a parameter with Unpack".to_owned(), "**kwargs: Unpack[K]")
    );
}

/// A `Callable` in a union may be a class, for its `str`, its truth and its
/// comparisons.
#[test]
fn a_class_in_a_union_with_callable_is_a_value() {
    succeeds_as_cpython(
        "a_class_in_a_union_with_callable_is_a_value",
        indoc! {"
            from typing import Callable


            class C:
                pass


            class D(C):
                pass


            def f(p: Callable[[], C] | None, x: Callable[[str], int] | str) -> None:
                if p:
                    print('sim')
                print(not p, bool(x), p == C, p is C, p != D, str(p)[:7], '%s' % (p is None))
                print(f'{p}', '%s' % p, '{}'.format(p), type(p))


            f(C, int)
            f(D, 'a')
            f(None, '')
        "},
    );
}

/// Only the class `str` has a function that calls it.
#[test]
fn a_call_of_a_class_in_a_union_with_callable_stops() {
    stops_with_a_limit(
        "a_call_of_a_class_in_a_union_with_callable_stops",
        indoc! {"
            from typing import Callable


            def f(p: Callable[[str], object] | None) -> None:
                if p is not None:
                    print(p('7'))


            f(None)
            f(len)
            f(str)
            f(int)
        "},
        "1\n7\n",
        indoc! {r#"
              File "{file}", line 12, in <module>
                f(int)
                ~^^^^^
              File "{file}", line 6, in f
                print(p('7'))
                      ^
        "#},
        "the wasmgc backend does not support a call of a class as a function",
    );
}

/// A `float` is no `CanAdd`, since its annotation is `int | float`, and the
/// checker does not see it when another overload comes first.
#[test]
fn an_overload_with_a_type_outside_the_protocol_stops() {
    stops_with_a_limit(
        "an_overload_with_a_type_outside_the_protocol_stops",
        indoc! {"
            from typing import Protocol, Self, overload


            class CanAdd(Protocol):
                def __add__(self, other: Self, /) -> Self: ...


            @overload
            def add[T: CanAdd](a: T, b: T, /) -> T: ...
            @overload
            def add(a: float, b: float, /) -> float: ...
            def add(a: CanAdd, b: CanAdd, /) -> CanAdd:
                return a + b


            print(add(1, 2), add('a', 'b'))
            print(add(1.5, 2.5))
        "},
        "3 ab\n",
        indoc! {r#"
              File "{file}", line 17, in <module>
                print(add(1.5, 2.5))
                      ~~~^^^^^^^^^^
              File "{file}", line 13, in add
                return a + b
                       ~~^~~
        "#},
        "the wasmgc backend does not support + on a value of the type float",
    );
}

/// A part of a value of the alias has the type of the alias again.
#[test]
fn a_recursive_alias_of_json() {
    succeeds_as_cpython(
        "a_recursive_alias_of_json",
        indoc! {r#"
            type Json = dict[str, Json] | list[Json] | str | int | float | bool | None


            def dump(v: Json) -> str:
                if v is None:
                    return 'null'
                if isinstance(v, bool):
                    return 'true' if v else 'false'
                if isinstance(v, str):
                    return '"' + v + '"'
                if isinstance(v, (int, float)):
                    return str(v)
                if isinstance(v, list):
                    return '[' + ', '.join([dump(x) for x in v]) + ']'
                return '{' + ', '.join(['"' + k + '": ' + dump(x) for k, x in v.items()]) + '}'


            v: Json = {'a': [1, 2.5, None, True, {'b': []}], 'c': 'x'}
            print(dump(v))
            print(v)
            w: Json = {'a': [1, 2.5, None, True, {'b': []}], 'c': 'x'}
            print(v == w, v != w, v is w)
            if isinstance(v, dict):
                a = v['a']
                if isinstance(a, list):
                    a.append('z')
                    a[0] = [7]
                    print(len(a), a[-1], a)
                    for x in a:
                        print(x, end=';')
                    print()
                v['n'] = {'k': 1}
                print(sorted(v), len(v), 'a' in v)
            print(dump(v), v == w)
        "#},
    );
}

/// A loop goes into the value, and a function builds another one.
#[test]
fn a_path_into_a_recursive_alias() {
    succeeds_as_cpython(
        "a_path_into_a_recursive_alias",
        indoc! {r#"
            type J = dict[str, J] | list[J] | str | int


            def get(v: J, *path: str | int) -> J:
                for p in path:
                    if isinstance(v, dict) and isinstance(p, str):
                        v = v[p]
                    elif isinstance(v, list) and isinstance(p, int):
                        v = v[p]
                    else:
                        raise KeyError(p)
                return v


            def up(v: J) -> J:
                if isinstance(v, str):
                    return v.upper()
                if isinstance(v, int):
                    return v + 1
                if isinstance(v, list):
                    return [up(x) for x in v]
                return {k: up(x) for k, x in v.items()}


            doc: J = {'a': ['x', {'b': 3}], 'c': 'y'}
            print(get(doc, 'a', 1, 'b'), up(doc), doc)
            xs: list[J] = [1, 'a', [2, ['b']]]
            xs.append(doc)
            print([up(x) for x in xs], xs.index([2, ['b']]), xs.count('a'))
            g = (up(x) for x in xs)
            print(next(g), *g)
            try:
                get(doc, 0)
            except KeyError as e:
                print(repr(e))
            print(f'{doc}', str(xs[2]), max([len(x) for x in xs if isinstance(x, str)]))
        "#},
    );
}

/// The aliases of a tree, of two that name each other and of a list of itself.
#[test]
fn recursive_aliases_of_tuples_and_lists() {
    succeeds_as_cpython(
        "recursive_aliases_of_tuples_and_lists",
        indoc! {r#"
            from dataclasses import dataclass

            type Tree = tuple[Tree, int, Tree] | None
            type A = list[B] | int
            type B = dict[str, A] | str
            type Nest = list[Nest]
            type Chain = tuple[int, Chain | None]


            def insert(t: Tree, x: int) -> Tree:
                if t is None:
                    return (None, x, None)
                left, y, right = t
                if x < y:
                    return (insert(left, x), y, right)
                return (left, y, insert(right, x))


            def walk(t: Tree) -> list[int]:
                if t is None:
                    return []
                return walk(t[0]) + [t[1]] + walk(t[2])


            t: Tree = None
            for i in [5, 2, 8, 1, 9, 3]:
                t = insert(t, i)
            print(walk(t), t)


            def size(a: A) -> int:
                if isinstance(a, int):
                    return a
                n = 0
                for b in a:
                    if isinstance(b, str):
                        n += len(b)
                    else:
                        for v in b.values():
                            n += size(v)
                return n


            print(size([{'a': 1, 'b': ['xy', {'c': 5}]}, 'abc']))


            def depth(n: Nest) -> int:
                return 1 + max([depth(x) for x in n], default=0)


            n: Nest = [[], [[]]]
            n.append([[[[]]]])
            print(depth(n), n, len(n[2][0]))


            def total(c: Chain) -> int:
                x, rest = c
                return x if rest is None else x + total(rest)


            print(total((1, (2, (3, None)))))


            @dataclass
            class Doc:
                body: A
                docs: list[Nest]


            d = Doc([{'k': 3}], [[], [[]]])
            print(d, d == Doc([{'k': 3}], [[], [[]]]), size(d.body), depth(d.docs[1]))
        "#},
    );
}

/// A function that gives a function of its own type.
#[test]
fn a_recursive_alias_of_a_callable() {
    succeeds_as_cpython(
        "a_recursive_alias_of_a_callable",
        indoc! {r#"
            from typing import Callable

            type K = Callable[[int], K]


            def f(n: int) -> K:
                print('f', n)
                return g


            def g(n: int) -> K:
                print('g', n)
                return f


            k: K = f
            for i in range(4):
                k = k(i)
            ks: list[K] = [f, g]
            for k in ks:
                k(9)(8)
        "#},
    );
}

/// An alias may go through a class, and a tuple of any length.
#[test]
fn a_recursive_alias_of_a_class() {
    succeeds_as_cpython(
        "a_recursive_alias_of_a_class",
        indoc! {r#"
            type S = Step | None
            type M = dict[str, M | int]
            type T3 = tuple[T3, ...]


            class Step:
                def __init__(self, n: int, to: S) -> None:
                    self.n = n
                    self.to = to


            def m(x: M) -> int:
                n = 0
                for k, v in x.items():
                    n += v if isinstance(v, int) else m(v)
                return n


            print(m({'a': 1, 'b': {'c': 2, 'd': {}}}))
            s: S = Step(1, Step(2, None))
            while s:
                print(s.n)
                s = s.to


            def c(t: T3) -> int:
                return 1 + sum([c(x) for x in t])


            print(c(((), ((), ()))), ((), ((), ())))
        "#},
    );
}

/// The shape of each alias ends at the first alias inside it. A shape that
/// goes into the others grows with the paths between the eight.
#[test]
fn eight_aliases_that_name_each_other() {
    succeeds_as_cpython(
        "eight_aliases_that_name_each_other",
        indoc! {r#"
            type A1 = list[A1] | list[A2] | list[A3] | list[A4] | list[A5] | list[A6] | list[A7] | list[A8] | int
            type A2 = dict[str, A1] | dict[str, A3] | dict[str, A4] | dict[str, A5] | dict[str, A6] | dict[str, A7] | dict[str, A8] | str
            type A3 = list[A1] | list[A2] | list[A4] | list[A5] | list[A6] | list[A7] | list[A8] | float
            type A4 = list[A1] | list[A2] | list[A3] | list[A5] | list[A6] | list[A7] | list[A8] | None
            type A5 = list[A1] | list[A2] | list[A3] | list[A4] | list[A6] | list[A7] | list[A8] | bool
            type A6 = set[int] | list[A1] | list[A2] | list[A3] | list[A4] | list[A5] | list[A7] | list[A8]
            type A7 = tuple[A1, A2] | list[A1] | list[A3] | list[A4] | list[A5] | list[A6] | list[A8]
            type A8 = tuple[A7, A6] | list[A1] | list[A2] | list[A3] | list[A4] | list[A5] | list[A6]


            def f(a: A1, b: A8) -> None:
                print(a, b)
                if isinstance(a, int):
                    print(a + 1)


            f(1, [1, 2])
            f([1, 2], [])
        "#},
    );
}
