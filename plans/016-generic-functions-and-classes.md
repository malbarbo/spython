# Plan: generic functions and classes

Status: draft

A program of the wasmgc backend cannot define a generic function, a generic
class or a generic Protocol, though the checker takes them and the prelude of
the compiler is made of them. This plan takes them in a program, which closes
item 39 of slice 7, and then brings the modules of the library that wait for
them: `bisect`, `graphlib` and `heapq` (decisions 3, 5 and 7 of
`plans/014-the-leaf-modules-of-the-standard-library.md`). The rules of plan
014 hold for a file of CPython: no entry in `CHANGES`, the types from
typeshed, and the official tests in `compiler/tests/library/`.

## What was measured

On 2026-12-14, at f02422fb, with CPython 3.13.5 and V8. A throwaway prototype
changed about 25 lines: a type variable defined outside the prelude became its
upper bound in the fork of ruff, and the tests that refuse a generic `def`,
class, Protocol and alias went out of the compiler. Nothing of it is in git.

The 1890 tests of `compiler` that run by default, in `tests/run`, gave 1887
that pass and 3 that fail. The three are the ones that expect the refusals,
`a_protocol_of_these_forms_is_unsupported`, `each_probe_has_its_outcome` and
`a_set_and_a_dict_key_without_a_hash_are_unsupported`.

These programs gave the output of CPython with the prototype, tracebacks
included:

- functions: the identity, over lists, over `dict[K, list[V]]`, with `T |
  None`, with `*xs: T`, with the default `T = int`, as a value, as a
  generator of `Iterator[T]`, and with a `TypeVar`;
- bounds: a class, and a Protocol with `Self`;
- classes: `class C[T]`, `Generic[T]`, a recursive node, the dataclasses with
  `frozen`, `order` and `field`, `class B(A[int])`, `class B[T](A[list[T]])`,
  `super()`, a generic method of a generic class, special methods,
  properties, static methods, an attribute of the class, an exception, and a
  bound method as a value;
- generic Protocols, also with `__len__` and `__getitem__`, and `type X[T]`;
- values through a `T`: `float`, `bool`, a member of an `Enum` or an
  `IntEnum`.

These did not:

| Code | Message or cause |
| --- | --- |
| `x + x` with `T: (int, str)` | "this operator" |
| `key=len`, `map(iter, xs)`, `str` or `abs` as a value | "this builtin as a value" |
| `type(x)("3")` with `x: T` | "a call of a value of this type" |
| `print(T)` of a `TypeVar` | "a type as a value" |
| `class P[T](NamedTuple)` | refused as a generic class |
| `A = C[int]`, then `A(2)` | "a call of a type alias" |
| `f(xs, 3, key=g)` where `f = insort_right` | "a call of a function value with these arguments" |
| `isinstance(x, int)` with `x: object` | refused today in a program with an `IntEnum` |
| `@memo`, a generic decorator | item 44a of slice 7 |
| `C.of(3).x + 1`, with `of` a class method | ty gives `Unknown` through the class without arguments |
| `def f[**P]` | the lint `dynamic-type` |
| `def f[*Ts]` | ran, by accident: nothing refuses it and nothing was made for it |

The lints of level 5 took every generic program but the one with `**P`.

### The modules

Each module was run as one file with its types written by hand, on the
prototype, and then cut until it gave the output of CPython.

| Module | Lines | What stopped it, besides the generics |
| --- | --- | --- |
| `bisect` | 118 | the keyword argument through `insort = insort_right` |
| `graphlib` | 250 | `iter(xs).__next__` as a value; a slice with a bound of unknown type; `__class_getitem__ = classmethod(GenericAlias)` |
| `heapq` | 603 | the list below |

In `heapq`, the push, the pop, the replace, the heapify and their `_max` forms
ran as they are. The bodies of `nsmallest` and `nlargest` ran too, with the
signature `[T: LT](n: int, iterable: Iterable[T], key: Callable[[T], LT] |
None) -> list[Any]`, where `LT` is a Protocol with `__lt__`. With `Any` in
place of `T`, they needed an order between unknown values. So the signature
that our stub gives decides how much of the compiler is dynamic, and this one
needs nothing dynamic. What is left:

| Code | Message |
| --- | --- |
| `map(iter, iterables)` | "this builtin as a value" |
| `it.__next__` | "a method of a value of a Protocol as a value" |
| `next()` of an item of a `list[Any]` | "a call of a value of this type" |
| `yield from next.__self__` | not reached |
| `sentinel = object()` | "a call of a function that the module does not define" |
| `min(it, default=sentinel, key=key)`, `sorted(it, key=key)` with a `key` that may be `None` | "a key of this type" |
| `len(iterable)` of an `Iterable`, for its `TypeError` | ty refuses it. With the parameter as `Intersection[Iterable[T], Any]` ty takes it, and the compiler says "a parameter of this type" |

ty takes all of these forms when the stub has the types above and `h`, the
list of `merge`, is a `list[list[Any]]`.

### C and Python in CPython

The Python of `bisect` gives the errors of its C. `heapq` differs in two
messages: `heappop([])` is "index out of range" in C and "pop from empty list"
in Python, and `heapreplace([], x)` is "index out of range" and "list index out
of range". A function in C has no frame in a traceback, and the Python one
has. `graphlib` has no C.

## The design

### A type variable of a program is its upper bound

The values of a type variable have one representation, `Rep::Uniform`, as in
the one copy that the prelude has of most functions. In a program it stands
for a type that the compiler knows already: its bound, the union of its
constraints, or `object`. The checker gives the type of each expression of a
caller, as `int` for `first([1, 2])`, and `read_as_checked` narrows the uniform
value to it, as it does for an item of a list today. So no function has a
second copy, and a class has one struct and one id.

A bound is never generic, since ty refuses `T: Lt[T]`, so the upper bound is
always a finite type.

In the fork, `Shape::TypeVar` carries the upper bound and whether the
prelude defines the variable, besides its name. The compiler erases the
variables that the prelude does not define in one module with the functions
that give a shape (`expr_shape`, `declared_shape`, `slot_shape`,
`named_shape`, `function_info`, `class_info`, `call_target`), and the rest of
the compiler imports them from it. So no place but that one knows that a
program has type variables.

What is erased is not checked at run time, as in CPython. `cast` and `Any` are
refused in a program, so a value that is not of the type that ty gives can
only come from a hole of ty, which `read_as_checked` already stops.

### What each form becomes

| Form | What the compiler does |
| --- | --- |
| `def f[T]`, a `TypeVar` in a signature | the function with the upper bounds |
| `class C[T]`, `Generic[T]` | the class; `Generic[T]` is no base |
| `class B(A[int])` | the base `A`; a method that overrides one with a `T` takes the representation of the base, as an override does today |
| `C[int](...)` | the call of `C` |
| `class P[T](Protocol)`, `Protocol[T]` | the Protocol |
| `type X[T] = ...`, `A = C[int]` | a type alias, and `A(2)` is the call of `C` |
| `T = TypeVar("T", bound=...)` | a type form, as an alias: `print(T)` stays refused |
| `class P[T](NamedTuple)`, `class D[T](TypedDict)` | the class, as without the `T` |
| `def f[*Ts]`, `def f[**P]`, `TypeVarTuple`, `ParamSpec` | refused by name |

`x + y` with a `T` of constraints tries the pairs of one constraint alone,
since both values have the same one.

`object` gets a hash, as it has in CPython, with the `TypeError:
unhashable type` at run time. `set[object]` and `dict[object, V]` are
accepted with it, in a program and in the body of a generic function.

### The join

`library::typed` refuses an overload, a type variable and a condition in a
stub today. It learns these, and nothing else:

1. The overloads of typeshed go before the `def` as `@overload`, and our stub
   gives the signature of the `def` itself. A function with overloads and
   without a signature of ours is an error.
2. A `TypeVar` of a stub becomes a parameter of the function or the class that
   uses it, as `def heappush[__spython_T: __spython_LT](...)`, with its bound.
3. A Protocol that a stub defines or imports, as `SupportsRichComparison` of
   `_typeshed`, goes in the text under a reserved name.
4. Our stub can name a local variable, with the body `h: list[list[Any]]` in
   its `def merge`, and the first assignment of the name in the file takes the
   annotation. typeshed has no place for it, and the type cannot come from ty.
5. `Any` stays `Any`, where plan 014 made it `object`: in a result it
   is what makes `return result` of `nsmallest` pass. A program never sees
   it, because it sees the overloads.
6. `try: from _heapq import *` becomes `try: if 0: from _heapq import *`, and
   `if __name__ == "__main__":` becomes `if 0 and __name__ == "__main__":`.
   The checker and the compiler skip both, as they skip `if 0` today, and
   the file in the repository is the one of CPython.

Each is an insertion, so the map of places does not change its form.

### What the library may do and a program may not

In a file of the library, and refused in a program as today:

- a call without arguments of a value of unknown type: the value is tested to
  be a function that takes none, with the `TypeError` of CPython if not;
- `f.__self__` of a value of unknown type that is a bound method;
- a slice with a bound of unknown type;
- `len` of an `Iterable`, with the `TypeError` of CPython for a type without
  `__len__`;
- `from types import GenericAlias` and `__class_getitem__ =
  classmethod(GenericAlias)`, which do nothing: `C[int]` is read from the
  source.

The order, the arithmetic and the other operations on unknown values are for
the plan of the dynamic values.

## Steps

Each feature is a commit of its own with its tests, seen failing first.

Wave A, generics in a program:

1. `Shape::TypeVar` with its upper bound, in the fork, and the module of the
   compiler that erases it.
2. Generic functions, `TypeVar`, and the refusal of `*Ts` and `**P`.
3. `object` as a key and as an item of a set.
4. Generic classes, `Generic`, the base with arguments and `C[int](...)`.
5. Generic dataclasses, `NamedTuple` and `TypedDict`.
6. Generic Protocols and aliases, and the call of an alias.
7. An operator on a type variable with constraints.
8. The documentation, in `docs/en/` and `docs/pt-br/`, and the lines of
   `PENDING.md` and of slice 7 that close.

Wave B, what the modules need and a program has too:

9. A builtin as a value: `len`, `iter`, `abs`, `repr`, `str`, `ord`. Those that a
   value of a type already makes, as the numeric ones, use the code there is.
10. A keyword argument in a call through another name of a function that is
    bound once.
11. A method of a value of a Protocol as a value, as `it.__next__`.
12. `object()`, and `default` with `key` in `min` and `max`, and a `key` that
    may be `None` in them and in `sorted`.

Wave C, the modules:

13. The join, with the six rules above.
14. `bisect`, with `test_bisect.py`.
15. `graphlib`, with `test_graphlib.py`.
16. `heapq`, with `test_heapq.py`.

Each wave ends with `make check`, `make test`, `make coverage`, `/code-review
medium` and `/simplify`. Wave A measures the size of the corpus of programs
before and after, which must not change, and the time of a generic function
against the same one with its types written. Wave C measures the time of
`spython check` and the size of the binary.

The official tests are 420 lines for `bisect`, 252 for `graphlib` and 476 for
`heapq`. They have no `random`, `UserList`, `chain` or `itemgetter` here, so
small ones go beside `unittest.py`. What passes a wrong argument on
purpose, as `assertRaises(TypeError, f, 10)`, is refused by the checker, and
goes out with the reason in the first lines of the file, as in wave 1 of
plan 014.

## Options

### How a generic function is compiled

- (a) One copy, with each type variable as its upper bound. Chosen: the
  values inside a container are uniform already, the prototype took 25
  lines, and the program does not grow with the number of types.
- (b) A copy for each group of types of a call, as C++ and Rust do. An `int`
  would not be boxed in `max2(a, b)`. But a class would have many structs and
  ids with one `type(x)`, a recursion with a growing type has no end, and a
  function as a value has no copy to choose. It can come later, for a function
  that a measure shows to be slow, without a change in what a program sees.

### Where the type variable is erased

- (a) In one module of the compiler. Chosen: the fork keeps giving the types
  as they are.
- (b) In the fork, by the path of the prelude, as the prototype did. It is
  shorter, but puts a name of the compiler in the checker.
- (c) At each use of `Shape::TypeVar`. Ten places match on it, and the others
  fall in a `_` that would refuse a program with a message about something
  else.

### `bisect` and `heapq`: the C or the Python

Open, for the user. The rule of plan 014 is that the result to match is the one
of CPython with its C.

- (a) The Python of CPython. Suggested: it is the file that we ship, its
  official tests run over both versions and accept both, and the differences
  are the two messages and the frames above. The tests compare with CPython
  without `_heapq`.
- (b) A `_heapq.py` of ours with the messages of C and no frames. It copies in
  Python of ours what the file of CPython has already.

### `operator`

Open, for the user. Decision 5 of plan 014 brings `operator` here, without its
three getters.

- (a) Leave it for the plan of the dynamic values. Suggested: almost
  all of its 51 functions are an operation on values with no type, as `return
  a + b`, so without dynamic operations each one needs a Protocol of its own, and the
  ones probed refused valid calls, as an object plus an `int`. `attrgetter`,
  `methodcaller` and `itemgetter` are in the same file and need `getattr`,
  and decision 9 of plan 014 lets no entry in `CHANGES` take them out.
- (b) Bring it here with Protocols and with the getters cut by `CHANGES`.

## Out of scope

- The dynamic operations on unknown values, but the ones listed.
- Decorators, of item 44a, also the generic ones.
- `TypeVarTuple` and `ParamSpec`.
- `type[T]` as a parameter that is called, and `type(x)("3")`.
- `isinstance` with `int` of an `object`, which waits for its own line.
- `C.of(3)`, whose type ty does not give.
- `__orig_class__`, `__type_params__`, `__parameters__` and `get_args`.
