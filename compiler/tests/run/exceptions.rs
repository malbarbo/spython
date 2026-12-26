//! An exception as a value, and a class of exception of the program.

use indoc::indoc;

use super::{same_as_cpython, succeeds_as_cpython, unsupported};

/// A builtin class of exception is a type that a parameter, a list and
/// `isinstance` take.
#[test]
fn a_builtin_exception_class_is_a_type() {
    same_as_cpython(
        "a_builtin_exception_class_is_a_type",
        indoc! {"
            def lookup(e: Exception) -> bool:
                return isinstance(e, LookupError)


            def count(es: list[Exception]) -> int:
                return len(es)


            es: list[LookupError] = []
            print(count([]), len(es))
        "},
    );
}

/// A call of a builtin class of exception makes an exception with any
/// argument by place, which `isinstance` tests and `print` writes.
#[test]
fn a_call_of_a_builtin_exception_class_makes_an_exception() {
    same_as_cpython(
        "a_call_of_a_builtin_exception_class_makes_an_exception",
        indoc! {"
            def lookup(e: Exception) -> bool:
                return isinstance(e, LookupError)


            e = IndexError('x')
            print(lookup(e), lookup(ValueError()), isinstance(e, IndexError))
            print(ValueError('a'), ValueError(), repr(TypeError('b')))
            xs = ['c', 'd']
            print(TypeError(*xs[:1]), IOError('a'), isinstance(IOError(), OSError))
            es: list[Exception] = [e, ValueError('a')]
            print(len(es), isinstance(es[1], ValueError), isinstance(es[0], ValueError))
            print(isinstance(ValueError(1, 2.5, None), Exception))
        "},
    );
}

/// CPython makes a subclass of `OSError` from two arguments or more, and
/// an exception of the builtins takes no argument by name.
#[test]
fn a_call_of_an_exception_class_refuses_these_arguments() {
    assert_eq!(
        unsupported("e = NameError('a', name='x')\n"),
        "an exception with an argument by name"
    );
    for call in [
        "OSError(2, 'a')",
        "FileNotFoundError(2, 'a')",
        "OSError(*[2])",
    ] {
        assert_eq!(
            unsupported(&format!("e = {call}\n")),
            "an OSError with more than one argument"
        );
    }
}

/// `str` and `repr` of an exception write its arguments as CPython does,
/// the one argument alone and the tuple of more than one.
#[test]
fn an_exception_writes_each_argument() {
    same_as_cpython(
        "an_exception_writes_each_argument",
        indoc! {"
            print(ValueError(), ValueError('a'), ValueError(1), ValueError(1, 'a', None))
            print(repr(ValueError()), repr(ValueError('a')), repr(ValueError(1.5)))
            print(repr(ValueError(1, 'a', None)), repr(ValueError((1, 2))))
            print(ValueError((1, 2)), ValueError([1, 'x']), ValueError(''))
            print([ValueError('x'), TypeError(2, 3)])
        "},
    );
}

/// The `str` of an exception converts any argument once a program creates
/// one exception with an argument that is not a `str`, or assigns to
/// `args` of an exception, wherever it does.
#[test]
fn an_exception_writes_its_arguments_in_any_program() {
    for (name, source) in [
        (
            "only_str_arguments",
            "print(ValueError('a'), ValueError())\n",
        ),
        ("two_str_arguments", "print(ValueError('a', 'b'))\n"),
        ("unpacked_arguments", "print(ValueError(*['a', 'b']))\n"),
        (
            "an_int_argument_in_a_function",
            indoc! {"
                def error(x: int) -> ValueError:
                    return ValueError(x)

                print(ValueError('a'), error(3))
            "},
        ),
        (
            "an_assignment_to_args",
            indoc! {"
                e = ValueError('a')
                e.args = (1,)
                print(e)
                e.args += (2,)
                print(e)
            "},
        ),
        (
            "an_assignment_to_args_in_init",
            indoc! {"
                class E(Exception):
                    def __init__(self) -> None:
                        self.args = (1, 2)

                print(E())
            "},
        ),
    ] {
        same_as_cpython(name, source);
    }
}

/// A `KeyError` keeps its key as its argument, and its `str` is the
/// `repr` of the key, as in CPython.
#[test]
fn a_key_error_keeps_its_key() {
    same_as_cpython(
        "a_key_error_keeps_its_key",
        indoc! {"
            print(KeyError('a'), KeyError(1), KeyError((1, 2)), KeyError())
            print(repr(KeyError('a')), repr(KeyError(1, 2)), KeyError('a', 'b'))
            print([KeyError('a')])
        "},
    );
}

/// The traceback of a `KeyError` of a `dict` writes the `repr` of its key.
#[test]
fn a_dict_raises_a_key_error_with_its_key() {
    for (name, source) in [
        ("a_str_key", "d = {'a': 1}\nprint(d['b'])\n"),
        ("an_int_key", "d = {1: 1}\nprint(d[2])\n"),
        ("a_tuple_key", "d = {(1, 'a'): 1}\nprint(d[(2, 'b')])\n"),
        ("an_empty_dict", "d: dict[str, int] = {}\nd.popitem()\n"),
    ] {
        same_as_cpython(name, source);
    }
}

/// A builtin exception class is an object of `type`, with the ids of its
/// copy, which `type(e)`, `issubclass` and a call of the class value use.
#[test]
fn a_builtin_exception_class_is_a_value() {
    same_as_cpython(
        "a_builtin_exception_class_is_a_value",
        indoc! {"
            def make(c: type[Exception], x: object) -> Exception:
                return c(x)

            def test(c: type[LookupError], x: object) -> bool:
                return isinstance(x, c)

            e: Exception = KeyError(1)
            print(type(e) is KeyError, type(e) is LookupError, type(e), type(e).__name__)
            print(ValueError, repr(OSError), IOError is OSError)
            print(issubclass(KeyError, LookupError), issubclass(LookupError, KeyError))
            print(repr(make(ValueError, 'z')), repr(make(KeyError, 2)), repr(make(OSError, 'o')))
            print(test(KeyError, KeyError()), test(IndexError, KeyError()), test(LookupError, 1))
            c = ZeroDivisionError
            print(repr(c(*['a', 'b'])), type(c()) is c)
        "},
    );
}

/// A call of a class value takes more than one argument when the value
/// holds no `OSError`, whose class object the program does not make.
#[test]
fn a_class_value_takes_many_arguments() {
    same_as_cpython(
        "a_class_value_takes_many_arguments",
        indoc! {"
            def make(c: type[Exception]) -> Exception:
                return c(1, 'a')

            print(repr(make(ValueError)), make(KeyError))
        "},
    );
}

/// A class value of a class of the builtins may hold a class of the
/// program, which takes the arguments in its `__init__`.
#[test]
fn a_class_value_may_hold_a_program_exception() {
    same_as_cpython(
        "a_class_value_may_hold_a_program_exception",
        indoc! {"
            class E(Exception):
                def __init__(self, x: str) -> None:
                    super().__init__(x + '!')

            class F(ValueError):
                pass

            def make(c: type[Exception], x: str) -> Exception:
                return c(x)

            for c in [E, F, ValueError, KeyError]:
                e = make(c, 'a')
                print(repr(e), e)
        "},
    );
}

/// `raise` takes a class of the builtins with any argument by place, a
/// class value, which it calls without arguments, and an exception object
/// that a function makes.
#[test]
fn a_raise_takes_a_class_a_class_value_or_an_object() {
    for (name, source) in [
        ("a_class", "raise ValueError\n"),
        ("arguments", "raise ValueError(1, 'a')\n"),
        ("an_unpacked_argument", "raise TypeError(*['a', 1])\n"),
        ("a_key", "raise KeyError(('a', 1))\n"),
        ("an_object", "e = KeyError('k')\nraise e\n"),
        (
            "a_class_value",
            indoc! {"
                def fail(c: type[Exception]) -> None:
                    raise c

                fail(TypeError)
            "},
        ),
        (
            "a_call_of_a_class_value",
            indoc! {"
                def fail(c: type[Exception]) -> None:
                    raise c('x', 1)

                fail(ValueError)
            "},
        ),
        (
            "an_object_of_a_function",
            indoc! {"
                def make(x: int) -> Exception:
                    return IndexError(x)

                def fail() -> None:
                    raise make(3)

                fail()
            "},
        ),
    ] {
        same_as_cpython(name, source);
    }
}

/// The `__init__` of an exception keeps its arguments in `args`, as
/// `BaseException_init` of CPython does.
#[test]
fn the_init_of_an_exception_keeps_its_arguments() {
    same_as_cpython(
        "the_init_of_an_exception_keeps_its_arguments",
        indoc! {"
            e = ValueError('a')
            e.__init__('b', 2)
            print(e, repr(e))
            e.__init__()
            print(repr(e), e.__str__())
            k = KeyError('a')
            k.__init__(1)
            print(k)
        "},
    );
}

/// `super().__init__` may give an exception an argument that is not a
/// `str`, though the creation gives a `str`.
#[test]
fn super_init_gives_an_argument_of_any_type() {
    same_as_cpython(
        "super_init_gives_an_argument_of_any_type",
        indoc! {"
            class E(Exception):
                def __init__(self, m: str) -> None:
                    super().__init__(len(m))

            print(E('abc'), repr(E('ab')))
        "},
    );
}

/// A class of the program with `OSError` as its base and its own
/// `__init__` starts with no arguments, and takes them from
/// `super().__init__`, as `OSError_new` of CPython does.
#[test]
fn a_program_os_error_takes_its_arguments_from_init() {
    same_as_cpython(
        "a_program_os_error_takes_its_arguments_from_init",
        indoc! {"
            class E(OSError):
                def __init__(self, x: int) -> None:
                    self.x = x


            class F(OSError):
                def __init__(self, x: int) -> None:
                    super().__init__(f'f {x}')


            class G(OSError):
                pass


            print(repr(E(3)), E(3).x, repr(F(1)), F(2), repr(G('g')))
        "},
    );
}

/// An `OSError` reads two arguments or more as an errno and a text, and
/// its `__init__` reads the arguments only for a class with its own
/// `__init__`, which the compiler refuses.
#[test]
fn an_os_error_refuses_these_arguments() {
    for source in [
        indoc! {"
            class E(OSError):
                pass

            e = E(2, 'x')
        "},
        indoc! {"
            def make(c: type[OSError]) -> OSError:
                return c(2, 'x')
        "},
        indoc! {"
            def make(c: type[Exception]) -> Exception:
                return c(2, 'x')

            print(make(OSError))
        "},
        indoc! {"
            class E(OSError):
                def __init__(self) -> None:
                    super().__init__(2, 'x')

            e = E()
        "},
    ] {
        assert_eq!(
            unsupported(source),
            "an OSError with more than one argument"
        );
    }
    for source in [
        indoc! {"
            e = OSError('a')
            e.__init__('b')
        "},
        indoc! {"
            class E(OSError):
                def reset(self) -> None:
                    super().__init__('b')
        "},
    ] {
        assert_eq!(unsupported(source), "a call of the __init__ of an OSError");
    }
}

/// A class of the program extends a class of `exceptions.py`. The
/// arguments by place of the call go to `args` before its `__init__`
/// runs, and `super().__init__` sets them again.
#[test]
fn a_program_class_extends_an_exception() {
    same_as_cpython(
        "a_program_class_extends_an_exception",
        indoc! {"
            class E(Exception):
                def __init__(self, a: int, b: int = 2) -> None:
                    self.a = a


            class F(ValueError):
                pass


            class G(LookupError):
                code: int = 7

                def __str__(self) -> str:
                    return 'G ' + str(self.code)


            class H(KeyError):
                pass


            class I(F):
                def __init__(self, v: int) -> None:
                    super().__init__(f'value {v}', v)
                    self.v = v


            print(repr(E(1)), repr(E(a=1)), repr(E(1, b=3)), E(1).a)
            print(repr(F()), repr(F('x', 2)), F('y'), str(F(1)))
            print(G('q'), repr(G()), H('k'), repr(H(1, 2)))
            print(I(3), repr(I(4)), I(5).v)
            print(isinstance(I(1), ValueError), isinstance(F(), TypeError))
            print(issubclass(I, F), issubclass(F, LookupError), isinstance(H(), LookupError))
            print(type(F()), repr(I), type(I(1)).__name__)
            c: type[F] = I
            print(repr(c(1)))
            e: Exception = G()
            print(e)
        "},
    );
}

/// `raise` takes a class of the program, an object of one and a class
/// value of one, and calls a class without arguments.
#[test]
fn a_raise_takes_a_program_exception() {
    for (name, source) in [
        (
            "a_class_of_the_program",
            indoc! {"
                class E(Exception):
                    pass

                raise E
            "},
        ),
        (
            "a_class_with_a_default",
            indoc! {"
                class E(Exception):
                    def __init__(self, x: int = 3) -> None:
                        super().__init__(x * 2)

                raise E
            "},
        ),
        (
            "a_class_value_of_the_program",
            indoc! {"
                class E(Exception):
                    pass

                class F(E):
                    pass

                def fail(c: type[E]) -> None:
                    raise c

                fail(F)
            "},
        ),
        (
            "a_builtin_class_value_of_the_program",
            indoc! {"
                class E(Exception):
                    def __init__(self, x: int = 4) -> None:
                        super().__init__(x)

                def fail(c: type[Exception]) -> None:
                    raise c

                print(repr(E()))
                fail(E)
            "},
        ),
        (
            "an_object_of_the_program",
            indoc! {"
                class E(IndexError):
                    def __init__(self, n: int) -> None:
                        super().__init__('n', n)

                e = E(3)
                raise e
            "},
        ),
    ] {
        same_as_cpython(name, source);
    }
}

/// A class of the program with an exception as its base stays out where
/// the compiler cannot give the result of CPython.
#[test]
fn a_program_exception_refuses_these_uses() {
    assert_eq!(
        unsupported(indoc! {"
            class E(Exception):
                def __init__(self, x: int) -> None:
                    pass

            raise E
        "}),
        "a raise of a class whose __init__ takes arguments"
    );
    assert_eq!(
        unsupported(indoc! {"
            from dataclasses import dataclass

            @dataclass
            class E(Exception):
                x: int
        "}),
        "an exception as the base of a dataclass"
    );
    assert_eq!(
        unsupported(indoc! {"
            class E(Exception):
                pass

            def make(c: type[Exception]) -> Exception:
                return c(*[1])

            print(make(E))
        "}),
        "a call of a class value with this argument"
    );
    assert_eq!(
        unsupported(indoc! {"
            class E(Exception):
                pass

            e = E(*[1])
        "}),
        "a call of an exception class of the program with these arguments"
    );
}

/// The class of the object may have a method of its own.
#[test]
fn a_method_through_a_builtin_exception_is_the_one_of_that_class() {
    succeeds_as_cpython(
        "a_method_through_a_builtin_exception_is_the_one_of_that_class",
        indoc! {"
            class E(ValueError):
                def __str__(self) -> str:
                    return 'mine ' + ValueError.__str__(self)


            class K(KeyError):
                pass


            def show(e: Exception) -> None:
                print(Exception.__str__(e), BaseException.__repr__(e), str(e))


            def key(e: KeyError) -> None:
                print(LookupError.__str__(e), KeyError.__str__(e), Exception.__str__(e))


            show(E('a'))
            show(KeyError('k'))
            show(ValueError(1, 'b'))
            key(K('z'))
            key(KeyError('k'))
            print(E.__repr__(E('b')), LookupError.__str__(KeyError('c')))
        "},
    );
}

#[test]
fn a_method_through_object_is_unsupported() {
    for call in ["object.__eq__(xs, xs)", "object.__repr__(xs)"] {
        assert_eq!(
            unsupported(&format!("xs = [1]\nprint({call})\n")),
            "a call of this method",
            "{call}"
        );
    }
}
