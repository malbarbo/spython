//! A function of the builtins as a value, and `str` as a function.

use indoc::{formatdoc, indoc};

use super::{
    Input, compile_file_with, python_command, run, run_module, same_as, same_as_cpython,
    stops_with_limit, unsupported_at, write_files,
};

/// Each function of the builtins is one object that takes a value of any
/// type, with the `repr` and the class of CPython.
#[test]
fn a_function_of_the_builtins_is_one_object() {
    same_as_cpython(
        "a_function_of_the_builtins_is_one_object",
        indoc! {r#"
            from typing import Callable, Iterator


            class Pilha:
                def __init__(self, n: int) -> None:
                    self.n = n

                def __len__(self) -> int:
                    return self.n

                def __abs__(self) -> str:
                    return "abs"

                def __repr__(self) -> str:
                    return f"Pilha({self.n})"


            class Conta:
                def __iter__(self) -> Iterator[int]:
                    yield 1
                    yield 2


            f = len
            print(f([1, 2]), f("abc"), f((1, "a")), f({1: 2}), f({1, 2, 3}), f(range(4)), f(Pilha(7)))
            g = abs
            print(g(-3), g(-2.5), g(True), g(Pilha(1)))
            h = repr
            print(h("a"), h([1]), h(Pilha(2)), h(None))
            o = ord
            print(o("a"))
            print(f is len, f is f, g is abs)
            print(f, g, h, o, iter)
            print(str(f), repr(g), f"{h}")
            print(type(f), type(len) is type(abs))


            def tam(f: Callable[[str], int], x: str) -> int:
                print(f is len, type(f))
                return f(x)


            print(tam(len, "abcd"), tam(ord, "a"))


            def ap[T, U](f: Callable[[T], U], x: T) -> U:
                return f(x)


            print(ap(len, [1, 2]), ap(repr, "x"), ap(abs, -4) + 1, ap(ord, "b") + 1)
            print(ap(str, 12) + "!")


            def app(f: Callable[[int], str], x: int) -> str:
                print(f is str)
                return f(x)


            print(app(str, 1), app(repr, 2))


            def its(f: Callable[[list[int]], Iterator[int]], x: list[int]) -> list[int]:
                return list(f(x))


            print(its(iter, [1, 2]))


            def itc(f: Callable[[Conta], Iterator[int]]) -> list[int]:
                return list(f(Conta()))


            print(itc(iter))
        "#},
    );
}

/// `len` and `abs` as values call the method of the class of the object, and
/// take a number and a tuple of each form.
#[test]
fn len_and_abs_as_values_find_the_method_of_the_object() {
    same_as_cpython(
        "len_and_abs_as_values_find_the_method_of_the_object",
        indoc! {r#"
            from typing import Callable


            class V:
                def __init__(self, x: int) -> None:
                    self.x = x

                def __abs__(self) -> "V":
                    return V(abs(self.x))

                def __len__(self) -> int:
                    return self.x


            class W(V):
                def __len__(self) -> int:
                    return 10 * self.x


            def ab(f: Callable[[V], V], v: V) -> int:
                return f(v).x


            def ta(f: Callable[[V], int], v: V) -> int:
                return f(v)


            print(ab(abs, V(-2)), ta(len, V(3)), ta(len, W(3)))


            def num(f: Callable[[float], float]) -> None:
                print(f(-1), f(-1.5), f(-0.0))


            num(abs)


            def boo(f: Callable[[bool], int]) -> None:
                print(f(True))


            boo(abs)
            t: Callable[[tuple[int, str]], int] = len
            print(t((1, "a")))
            v: Callable[[tuple[()]], int] = len
            print(v(()))
        "#},
    );
}

/// `iter` as a value takes each iterable, gives an iterator back, and calls
/// the `__iter__` of the program.
#[test]
fn iter_as_a_value_takes_every_iterable() {
    same_as_cpython(
        "iter_as_a_value_takes_every_iterable",
        indoc! {r#"
            from typing import Callable, Iterable, Iterator


            def gera(n: int) -> Iterator[int]:
                i = 0
                while i < n:
                    yield i
                    i = i + 1


            def primeiro[T](f: Callable[[Iterable[T]], Iterator[T]], xs: Iterable[T]) -> T:
                return next(f(xs))


            print(primeiro(iter, [3, 4]), primeiro(iter, "ab"), primeiro(iter, {5: 1}), primeiro(iter, gera(3)))
            print(primeiro(iter, (1, 2)), primeiro(iter, range(7, 9)), primeiro(iter, {9}))
            g = gera(2)


            def mesmo(f: Callable[[Iterator[int]], Iterator[int]]) -> bool:
                return f(g) is g


            print(mesmo(iter))


            class Volta:
                def __init__(self) -> None:
                    self.n = 0

                def __iter__(self) -> "Volta":
                    return self

                def __next__(self) -> int:
                    self.n += 1
                    if self.n > 3:
                        raise StopIteration
                    return self.n


            def usa(f: Callable[[Volta], Iterator[int]]) -> None:
                for x in f(Volta()):
                    print(x)


            usa(iter)
        "#},
    );
}

/// A member of a `Flag` has a length and an iterator, and a member of an
/// `IntEnum` is a number.
#[test]
fn the_members_of_an_enum_in_len_abs_and_iter_as_values() {
    same_as_cpython(
        "the_members_of_an_enum_in_len_abs_and_iter_as_values",
        indoc! {"
            from enum import Flag, IntEnum
            from typing import Callable, Iterator


            class P(Flag):
                R = 1
                W = 2


            class N(IntEnum):
                A = -3


            def f(g: Callable[[P], int]) -> int:
                return g(P.R | P.W)


            def a(g: Callable[[N], int]) -> int:
                return g(N.A)


            def i(g: Callable[[P], Iterator[P]]) -> list[P]:
                return list(g(P.R | P.W))


            print(f(len), a(abs))
            print(i(iter))
        "},
    );
}

/// A variable, an item, a default and the result of a function hold
/// a function of the builtins or `str`.
#[test]
fn a_function_of_the_builtins_in_a_variable() {
    same_as_cpython(
        "a_function_of_the_builtins_in_a_variable",
        indoc! {r#"
            from typing import Callable


            def junta(xs: list[int], conv: Callable[[int], str] = str) -> str:
                return ",".join([conv(x) for x in xs])


            print(junta([1, 2]), junta([1, 2], repr), junta([3], conv=str))


            def pega(n: int) -> Callable[[int], str]:
                if n > 0:
                    return str
                return repr


            print(pega(1)(5), pega(0)(6), pega(1) is str)


            d: dict[str, Callable[[object], str]] = {"s": str, "r": repr}
            for k in ["s", "r"]:
                print(d[k]("x"), d[k] is str)


            def main() -> None:
                f: Callable[[object], str] | None = None
                print(f is None)
                f = str
                print(f(2))
                n: Callable[[str], int] = len
                print(n("abc"))
                n = ord
                print(n("a"))


            main()
            print((len, 1)[0]([1]))
        "#},
    );
}

/// A field holds a function of the builtins or `str`.
#[test]
fn a_function_of_the_builtins_in_a_field() {
    same_as_cpython(
        "a_function_of_the_builtins_in_a_field",
        indoc! {r#"
            from dataclasses import dataclass
            from typing import Callable


            @dataclass
            class C:
                conv: Callable[[object], str]
                tam: Callable[[str], int] = len


            c = C(str)
            print(c.conv(3), c.tam("abc"), c.tam is len, c.conv is str)
            c.conv = repr
            print(c.conv("a"))
        "#},
    );
}

/// A variable of a type of function takes `str` after another function, and a
/// read of it is `str` still.
#[test]
fn a_variable_of_a_function_takes_str() {
    same_as_cpython(
        "a_variable_of_a_function_takes_str",
        indoc! {r#"
            from typing import Callable

            f: Callable[[object], str] = lambda x: "l"
            print(f(1))
            f = str
            print(f(1))


            def main(c: bool) -> None:
                g: Callable[[object], str] = repr
                if c:
                    g = str
                print(g("a"))


            main(True)
            main(False)


            h: Callable[[int], str] = str
            print(h(1), h is str)
        "#},
    );
}

/// `str` given to a `Callable` is the class: `is`, `==`, `repr`, `type`,
/// `isinstance` and a key of a `dict` find it.
#[test]
fn str_as_a_function_is_the_class() {
    same_as_cpython(
        "str_as_a_function_is_the_class",
        indoc! {"
            from typing import Callable


            def show(x: object) -> None:
                print(x, type(x), [x])


            def mostra(f: Callable[[object], str]) -> None:
                show(f)
                print(type(f))
                print(f is str, f == str, f == repr, str is f)


            show(len)
            show(str)
            mostra(str)
            mostra(repr)


            def chave(x: object) -> None:
                d: dict[object, int] = {str: 1, len: 2, repr: 3}
                print(d[x], x in {str}, x == str, hash(x) == hash(str))


            def app(f: Callable[[object], str]) -> None:
                chave(f)


            chave(len)
            chave(str)
            app(str)
            app(repr)


            def inst(f: Callable[[object], str]) -> None:
                x: object = f
                print(isinstance(x, type), bool(f))
                if isinstance(x, type):
                    print(x)


            inst(str)
            inst(repr)
        "},
    );
}

/// `str` as a function calls the `__str__` of the class of the object.
#[test]
fn str_as_a_function_calls_the_str_of_the_object() {
    same_as_cpython(
        "str_as_a_function_calls_the_str_of_the_object",
        indoc! {r#"
            from typing import Callable


            class P:
                def __init__(self, x: object) -> None:
                    self.x = x

                def __str__(self) -> str:
                    return f"P({self.x})"


            f: Callable[[object], str] = str
            f = lambda x: "l"


            def app(f: Callable[[P], str], x: P) -> str:
                return f(x)


            print(app(str, P(1)), f(1))
            fs: list[Callable[[P], str]] = [str, f]
            for g in fs:
                print(g(P(2)))
        "#},
    );
}

/// A method of `str` read on the class is one object, with the `repr` and
/// the class of CPython.
#[test]
fn a_method_of_str_is_one_object() {
    same_as_cpython(
        "a_method_of_str_is_one_object",
        indoc! {"
            from typing import Callable

            f = str.lower
            print(f('ABC'), f, f is str.lower, f == str.upper, type(f), str(f))
            keyfunc = abs
            arr = sorted([2, -4, 6], key=keyfunc)
            print(arr, list(map(keyfunc, arr)))
            keyfunc = str.casefold
            s = sorted('aBcDeE', key=keyfunc)
            print(s, list(map(keyfunc, s)), max(s, key=keyfunc), list(filter(str.isupper, s)))


            def app(g: Callable[[str], str], x: str) -> str:
                print(g is str.upper, g is str.lower)
                return g(x)


            def show(x: object) -> None:
                print(x, type(x), type(x) is type(len))


            print(app(str.upper, 'straße'), app(str.casefold, 'straße'))
            ps: dict[str, Callable[[str], bool]] = {'d': str.isdigit, 'a': str.isalpha}
            for k, p in ps.items():
                print(k, p('12'), p('ab'), p is str.isdigit)
            show(str.isdigit)
            show(keyfunc)
            gs: list[Callable[[str], str]] = [str.upper, str.lower]
            for g in gs:
                print(g('aB'))


            def main() -> None:
                h = str.swapcase if len(arr) > 5 else str.title
                print(h('a b'))


            class C:
                conv: Callable[[str], str]

                def __init__(self) -> None:
                    self.conv = str.swapcase


            print(C().conv('aB'))
            d: dict[object, int] = {str.lower: 1, len: 2}
            print(d[str.lower], str.upper in d, isinstance(str.lower, str))
        "},
    );
}

/// `map`, `min` and `sorted` take the function for any type when the items
/// have no single one.
#[test]
fn a_key_of_values_of_two_types() {
    same_as_cpython(
        "a_key_of_values_of_two_types",
        indoc! {r#"
            from typing import Iterator

            us: list[str | list[int]] = ["a", [1, 2]]
            print(list(map(len, us)), min("a", [1, 3], key=len), sorted(us, key=len))
            its: Iterator[Iterator[int]] = map(iter, [[1], [2, 3]])
            for it in its:
                print(list(it))
        "#},
    );
}

/// A negative length raises where the value is called.
#[test]
fn an_error_in_a_call_of_len_as_a_value() {
    same_as_cpython(
        "an_error_in_a_call_of_len_as_a_value",
        indoc! {"
            from typing import Callable


            class Ruim:
                def __len__(self) -> int:
                    return -1


            def f(g: Callable[[Ruim], int]) -> int:
                return g(Ruim())


            f(len)
        "},
    );
}

/// The traceback has the frame of the method that `len` calls.
#[test]
fn a_method_that_raises_under_len_as_a_value() {
    same_as_cpython(
        "a_method_that_raises_under_len_as_a_value",
        indoc! {"
            from typing import Callable


            class Ruim:
                def __len__(self) -> int:
                    xs: list[int] = []
                    return xs[3]


            def f(g: Callable[[Ruim], int]) -> int:
                return g(Ruim())


            f(len)
        "},
    );
}

/// `ord` as a value raises for a `str` of two characters.
#[test]
fn an_error_in_a_call_of_ord_as_a_value() {
    same_as_cpython(
        "an_error_in_a_call_of_ord_as_a_value",
        indoc! {r#"
            from typing import Callable


            def f(g: Callable[[str], int]) -> int:
                return g("ab")


            f(ord)
        "#},
    );
}

#[test]
fn a_builtin_as_a_function_in_these_forms_is_unsupported() {
    for (body, what, at) in [
        (
            "print(app(int, '3'))",
            "an argument of this type: <class 'int'>",
            "int",
        ),
        (
            "xs = [len, repr]",
            "a list of this type: list[((obj: Sized, /) -> int) | ((obj: object, /) -> str)]",
            "[len, repr]",
        ),
        ("f = hash", "this builtin as a value", "hash"),
    ] {
        let source = formatdoc! {"
            from typing import Callable


            def app(f: Callable[[str], int], x: str) -> int:
                return f(x)


            {body}
        "};
        assert_eq!(unsupported_at(&source), (what.to_owned(), at), "{body}");
    }
}

/// `object()` is a new object with the `repr`, the class, the hash and the
/// equality of an object without a method of its own.
#[test]
fn a_call_of_object_makes_an_object_of_its_own() {
    same_as_cpython(
        "a_call_of_object_makes_an_object_of_its_own",
        indoc! {r##"
            a = object()
            b = object()
            print(a == a, a == b, a != b, a == 1, 1 == a)
            print(type(a), type(a) is object, type(a).__name__, type(object()))
            print(isinstance(a, object), isinstance(a, str))
            print(hash(a) == hash(a), a in [b, a], [b, a].index(a))
            d = {a: 1, b: 2, 3: 4}
            print(d[a], d[b], a in d, object() in d, len({a, b, a}))
            print(repr(a).startswith("<object object at 0x"), str(a) == repr(a), f"{a}" == repr(a))
            print(repr(a) == repr(b), bool(a), "v" if a else "f")
            print(f"{a:>3}")
        "##},
    );
}

/// A name that holds an `object()` finds it with `is`, whatever the other
/// side holds. The checker refuses `is` of a value of the type `object`,
/// which may be an `int`, outside the library.
#[test]
fn an_object_of_object_is_a_sentinel() {
    let name = "an_object_of_object_is_a_sentinel";
    let source = indoc! {r#"
        a = object()
        b = object()
        print(a is a, a is b, a is not b)


        def primeiro(xs: list[int], padrao: object = a) -> object:
            achado = min(xs, default=padrao, key=None)
            if achado is a:
                return "nada"
            return achado


        print(primeiro([]), primeiro([2, 1]), primeiro([], b) is b, primeiro([], None))


        class Caixa:
            vazia: object = object()

            def __init__(self) -> None:
                self.valor: object = Caixa.vazia

            def cheia(self) -> bool:
                return self.valor is not Caixa.vazia


        c = Caixa()
        print(c.cheia())
        c.valor = 3
        print(c.cheia())


        def igual(x: object, y: object) -> None:
            print(x is y, x is not y)


        xs = [1]
        igual(xs, xs)
        igual(xs, [1])
        igual(1, xs)
        igual("a", a)
        igual((1, 2), xs)
        igual(None, a)
        igual(None, None)
        igual(True, True)
        igual(True, 1)
        igual(igual, igual)
        igual(len, len)
        igual(str, str)
        igual(int, a)
    "#};
    let main = write_files(name, &[("main.py", source)]);
    let module = compile_file_with(&main, &["is-comparison"]).expect("the program to compile");
    same_as(python_command(&main), name, &module, Input::default());
}

/// CPython may keep one object for two equal immutable values, so `is` of two
/// of them, which only the run finds, stops the program.
#[test]
fn is_of_two_values_that_cpython_may_share_stops_the_program() {
    for (i, value) in [
        "1000",
        "'ab'",
        "2.5",
        "(1, 2)",
        "range(3)",
        "frozenset([1])",
    ]
    .into_iter()
    .enumerate()
    {
        let name = format!("is_of_two_values_that_cpython_may_share_{i}");
        let source = formatdoc! {"
            def igual(x: object, y: object) -> bool:
                return x is y


            print(igual({value}, []))
            print(igual({value}, {value}))
        "};
        let main = write_files(&name, &[("main.py", &source)]);
        let module = compile_file_with(&main, &["is-comparison"]).expect("the program to compile");
        let output = run_module(&name, &module);
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "False\n",
            "{value}"
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("is between two values that CPython may share"),
            "{value}: {stderr}"
        );
    }
}

/// A call may change an attribute after the assignment that narrows its
/// type, and the value of the attribute tells what `str`, `repr` and a call
/// give.
#[test]
fn an_attribute_that_a_call_changes_gives_its_new_builtin() {
    same_as_cpython(
        "an_attribute_that_a_call_changes_gives_its_new_builtin",
        indoc! {r#"
            from typing import Callable


            class C:
                def __init__(self) -> None:
                    self.conv: Callable[[object], str] = repr
                    self.tam: Callable[[str], int] = len

                def troca(self) -> None:
                    self.conv = repr
                    self.tam = ord

                def classe(self) -> None:
                    self.conv = str


            c = C()
            c.conv = str
            print(c.conv("a"))
            c.troca()
            print(c.conv("a"))
            c.tam = len
            print(c.tam, c.tam("a"))
            c.troca()
            print(c.tam, repr(c.tam), f"{c.tam}", str(c.tam), c.tam("a"))
            c.conv = repr
            print(c.conv("a"))
            c.classe()
            print(c.conv("a"))
            print(c.conv, repr(c.conv), f"{c.conv!r}", str(c.conv))
        "#},
    );
}

/// The class `str` in an attribute of a type of class, which a call changes
/// to another class.
#[test]
fn a_call_of_str_in_an_attribute_that_changed_stops_the_program() {
    let output = run(
        "a_call_of_str_in_an_attribute_that_changed_stops_the_program",
        indoc! {"
            class C:
                def __init__(self) -> None:
                    self.conv: type[object] = int

                def troca(self) -> None:
                    self.conv = int


            c = C()
            c.conv = str
            print(c.conv(1) + '!')
            c.conv = str
            c.troca()
            print(c.conv(1))
        "},
    );
    stops_with_limit(
        &output,
        "1!\n",
        "",
        "the function of the call changed after the test that narrowed its type",
    );
}

/// The `repr` of a tuple writes the functions of the builtins that it holds.
#[test]
fn the_repr_of_a_tuple_writes_a_function_of_the_builtins() {
    same_as_cpython(
        "the_repr_of_a_tuple_writes_a_function_of_the_builtins",
        indoc! {r#"
            t = (1, len)
            print(t, (str, len), ((abs,), None))
            print(str(t), repr(t), f"{t}")
            x: object = t
            print(x)
        "#},
    );
}
