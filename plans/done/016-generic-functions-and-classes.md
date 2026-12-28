# Plan: generic functions and classes

Status: done on 2026-12-28, from 8f539f18 to 787eb594. The user approved it on
2026-12-14. Two subagents checked it on that day, with the prototype and over
100 probes of their own, against CPython 3.13.5.

One read the generics of a program against the compiler and the fork. It
found that an override with the types of a generic base is refused, that a
`T` bound to a class of the program breaks the uniform representation (now
open for the user), that the erasure must reach `call_bindings` and the
shapes inside a result, and that the variables of typeshed are erased too.
It added six forms to the table of what did not run, and corrected the
rows of `isinstance` and of the override.

The other joined `bisect`, `graphlib` and `heapq` by hand under the rules of
the join. It found that the functions of `bisect` and `heapq` are only in
`_bisect.pyi` and `_heapq.pyi` (rule 7), that the bound of typeshed refuses
`heap[0] < item` (rules 1 to 3), that an overload of `bisect` that the
implementation does not take ended in an illegal cast, that a reserved name
in a class is private and that the names under `if 0` are still bound. It
rewrote "C and Python in CPython", where `hi=-1` of `bisect` gives another
result in C, and listed which official tests stay.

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
  `frozen`, `order` and `field`, `class B(A[int])` with an override of a
  method with a `T` (an `int` is uniform in a program, as a `T` is),
  `class B(A[str])` without one, `class B[T](A[list[T]])`,
  `super()`, a generic method of a generic class, special methods,
  properties, static methods, an attribute of the class, an exception, and a
  bound method as a value;
- generic Protocols, also with `__len__` and `__getitem__`, and `type X[T]`;
- values through a `T`: `float`, `bool`, a member of an `Enum` or an
  `IntEnum`;
- a `list`, `dict` or `set` of a `str` given to and returned from a `T`,
  which keeps its identity and its changes; a `Callable` with a `T` given a
  `def` of `str`, `bool` or a tuple, and given back as one; a closure that
  captures a `T`; `yield from` with a result; a generic exception; `with`;
  the `TypeError` of `set(xs)` for an unhashable item; a generic class and a
  `TypeVar` imported from another module.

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
| `isinstance(x, int)` with `x: object` or an `x` of a `T` without a bound | "isinstance of an object with int", refused today for every `object` (`call.rs`, `isinstance`) |
| `class S(A[str])` whose `def get(self) -> str` overrides `def get(self) -> T`, and the same with a parameter, or with `bool`, a `list` or a class in place of `str` | "an override with other parameters or result" |
| `p, q = f(c)` and `t = f(c)` with `f[A: Animal](a: A) -> tuple[A, A]`, `c` a `Cao` | "a variable with values of two types" |
| `ap(usa, Cao())` with `ap[A: Animal](f: Callable[[A], int], a: A)`, `usa(c: Cao)` | "an argument of this type" |
| a bound that is a Protocol of `typing`, as `K: Hashable`, `T: Sized`, `T: SupportsIndex` | "a parameter of this type", as for `x: Hashable` today |
| `class B(typing.Generic[T])` | "a class other than a dataclass or an Enum": the prototype finds `Generic` by its name |
| `x + y` with `T: (float, str)`, called with `(1, 2.5)` | "this operator" |
| `items: list[T] = []` in the body of `class C[T]`, one list for `C[int]` and `C[str]` | ty takes it; the run stops with "the item changed after the test that narrowed its type", where CPython raises `AttributeError` |
| `@memo`, a generic decorator | item 44a of slice 7 |
| `C.of(3).x + 1`, with `of` a class method | ty gives `Unknown` through the class without arguments |
| `def f[**P]` | the lint `dynamic-type` |
| `def f[*Ts]` | ran, by accident: nothing refuses it and nothing was made for it |

The lints of level 5 took every generic program but the one with `**P`.

### The modules

Each module was joined by hand under the rules of "The join": the file of
CPython with insertions only, the overloads of typeshed, and the signatures
of a stub of ours. `spython check` took the three texts, and each refusal of
the compiler was passed with a change made for the probe alone, until the
output was the one of CPython without its C.

| Module | Lines | What stopped it, besides the generics |
| --- | --- | --- |
| `bisect` | 118 | the keyword argument through `insort = insort_right`; an overload that the implementation does not take (below) |
| `graphlib` | 250 | `iter(xs).__next__` as a value; `items()` of `SupportsItems`, an `AbstractSet`, under `*predecessors` ("a value of this type"); `from types import GenericAlias` ("an import from this module"); `__class_getitem__ = classmethod(GenericAlias)` ("an attribute of a class of this type") |
| `heapq` | 603 | the list below |

The signatures of our stub that ran:

- `bisect_left` and `bisect_right`: `[T: LT](a: SupportsLenAndGetItem[T], x:
  LT, lo: int = 0, hi: int | None = None, *, key: Callable[[T], LT] | None =
  None) -> int`, where `LT` is a Protocol with `__lt__(self, other: Any, /)`.
  The type of `a` changes to `SupportsGetItem[int, T]` (below).
- `insort_left` and `insort_right`: `[T: LT](a: list[T], x: T, ...) -> None`.
  `MutableSequence[T]` is "a parameter of this type", and a program has no
  other `MutableSequence` than a `list`: a subclass of `list` is "a class
  other than a dataclass or an Enum".
- the push, the pop, the replace, the heapify, their `_max` forms and the
  `_sift` functions of `heapq`: `[T: LT]` over `list[T]`.
- `nsmallest` and `nlargest`: `[T: LT](n: int, iterable: Iterable[T], key:
  Callable[[T], LT] | None = None) -> list[Any]`; `merge`: `[T](*iterables:
  Iterable[T], key: Callable[[T], LT] | None = None, reverse: bool = False)
  -> Generator[T]`.
- `TopologicalSorter` with the attributes of the class, and `_NodeInfo[T]`
  with `node: T`, `npredecessors: int` and `successors: list[T]` beside its
  `__slots__`.

The bound of typeshed, `SupportsRichComparison`, is `SupportsDunderLT[Any] |
SupportsDunderGT[Any]`, and with it ty refuses `heap[0] < item`: "`<` is not
supported between objects of type `GT` and `LT`". With `LT` the bodies check,
and the overloads of typeshed still take a class with only `__gt__`: its
values go through `x < a[mid]` and `heap[0] < item` with the output of
CPython, in `bisect` and in `heapq`. A value of a type that only a `key`
reads, as a `dict` in `insort_right(ds, {"a": 2}, key=f)`, goes through the
bound `LT` too.

The overloads of `bisect_left` and `bisect_right` take a `SupportsGetItem`
with `lo` and `hi` and no `__len__`, and C reads `len` only when `hi` is
`None`. The implementation above takes a `SupportsLenAndGetItem`, ty does not
check that an implementation takes what its overloads take, and
`bisect_left(GetOnly(), 7, 0, 100)` passed the checker and ended in
`RuntimeError: illegal cast`. The implementation takes `a:
SupportsGetItem[int, T]`, and its `hi = len(a)` is a `len` of the library
below.

With `Any` in place of `T`, the bodies of `nsmallest` and `nlargest` needed an
order between unknown values. So the signature that our stub gives decides
how much of the compiler is dynamic, and these need nothing dynamic but in
`merge`. What is left in `heapq`:

| Code | Message |
| --- | --- |
| `map(iter, iterables)` | "this builtin as a value" |
| `it.__next__` | "a method of a value of a Protocol as a value" |
| `next()` of an item of a `list[Any]` | "a call of a value of this type" |
| `yield from next.__self__` | not reached |
| `sentinel = object()` | "a call of a function that the module does not define" |
| `min(it, default=sentinel, key=key)` | "min or max with these keyword arguments" |
| `sorted(iterable, key=key)` with a `key` that may be `None` | "a key of this type" |
| `len(iterable)` of an `Iterable`, for its `TypeError` | ty refuses it. With the parameter as `Intersection[Iterable[T], Any]` ty takes it, and the compiler says "a parameter of this type" |
| `try: if 0: from _heapq import _heappop_max` after `def _heappop_max` | "a name of an import and of a function": the compiler skips the code under `if 0` but binds its names |

ty takes all of these forms when the stub has the types above and `h`, the
list of `merge`, is a `list[list[Any]]`. It warns `single-overload` on the
one overload of typeshed for each function of `_heapq` (rule 1).

`graphlib` needs nothing dynamic when our stub annotates the four locals of
`_find_cycle` (rule 4): `stack: list[T]`, `itstack: list[Callable[[], T]]`,
`seen: set[T]` and `node2stacki: dict[T, int]`. Without them ty gives
`list[Unknown]`, `set[Unknown]` and `dict[Unknown, Unknown]`, and
`stack[node2stacki[node]:]` is "an operator on a value that is not an int".
With them, and the obstacles of the table passed, the program of the
official test gave the output of CPython, also for `TopologicalSorter()`
without a type argument and `ts.add(dict(), 1)`, whose `TypeError: unhashable
type` comes from the hash of `object`.

### C and Python in CPython

A run of each function with the same arguments, in the Python and in the C of
CPython 3.13.5, gave these differences for the calls that the checker takes:

- `bisect`: `hi=-1` means `len(a)` in C, so `bisect_left([1, 2, 3], 5, 0,
  -1)` is 3 in C and 0 in Python, and `insort_left([1, 2, 3], 5, 0, -1)`
  gives `[1, 2, 3, 5]` in C and `[5, 1, 2, 3]` in Python.
- `heapq`: `heappop([])` and `_heappop_max([])` are "index out of range" in C
  and "pop from empty list" in Python, and `heapreplace([], x)` and
  `_heapreplace_max` are "index out of range" and "list index out of range".
  When a comparison empties the list, `heappush`, `heappop`, `heapify` and
  `heapreplace` raise `RuntimeError: list changed size during iteration` in C
  and an `IndexError` in Python.
- The functions of `_heapq` take no keyword argument, and the Python ones do.
  The overload of typeshed has `/`, so the checker refuses `heappush(heap=h,
  item=1)` as C does.

A function in C has no frame in a traceback, and the Python one has.
`graphlib` has no C.

## The design

### A type variable of a program is its upper bound

The values of a type variable have one representation, `Rep::Uniform`, as in
the one copy that the prelude has of most functions. In a program it stands
for a type that the compiler knows already: its bound, the union of its
constraints, or `object`. The checker gives the type of each expression of a
caller, as `int` for `first([1, 2])`, and `read_as_checked` narrows the uniform
value to it, as it does for an item of a list today. So no function has a
second copy, and a class has one struct and one id.

A bound that is a class of the program breaks the first sentence: erased to
its bound, a `T: Animal` is `Rep::Object(Animal)`, and `read_as_checked`
gives an object back as it is (`expr.rs`), so nothing narrows it to the
`Cao` that the caller has. A list or a dict of it works, but a tuple of it
and a `Callable` with it are refused (the table above). The user chose
(a) (decision 1):

- (a) A place that holds a `T`, as a parameter, a field, a result or an item
  of a tuple, is uniform whatever the bound: the erasure gives `object` in
  `function_info`, `class_info`, `call_bindings` and the declared shapes,
  and the bound in `expr_shape`, so a read in the body narrows the uniform
  value to the bound as a read in the caller narrows it to `Cao`.
  The first sentence then holds, and the conversions of tuples
  and functions from a uniform value exist already.
- (b) Erase to the bound everywhere, and teach `read_as_checked`, the
  conversion of a tuple and `adapt_func` to narrow an object to a subclass.

A bound is never generic, since ty refuses `T: Lt[T]`, so the upper bound is
always a finite type. A bound that is a Protocol of `typing`, as `Hashable`
or `Sized`, has no rep, as the same type of a parameter has none today, and
stays refused.

In the fork, `Shape::TypeVar` carries the upper bound and the file that
defines the variable, besides its name, as `ClassId` and `DefId` carry
theirs; the compiler compares the file with the files of the prelude. A flag
"the prelude defines it" would put the path of the prelude in the fork, the
reason the erasure in the fork was not chosen ("Options"). The compiler
erases the other variables in one module with the functions that give a
shape (`expr_shape`, `declared_shape`, `slot_shape`, `named_shape`,
`function_info`, `class_info`, `call_target`, `call_bindings`), down into
the shapes that
their results hold, as `ClassInfo.base`, the fields, the receiver of
`CallTarget::Method` and `ArgBinding.parameter_shape`. The 32 files of the
compiler that import from `ty_python_semantic::types::lowering` import from
it instead. So no place but that one knows that a program has type
variables. The variables of typeshed are erased too, as in the prototype:
`takes_as_stub` in `closure.rs` reads one as a uniform value, which is the
rep of `object`, and a method of a stub with a bound or constrained one, as
`AnyStr`, no longer fits there.

A test narrows a variable to `T & str` or `T & ~str`, for which the fork had
no shape or the one of the whole `T`. It gives the variable with the bound
that is left after the test, and `object` when only a negative part is left.
The items of a container, as `list[T]`, are uniform whatever their type, so
they keep the bound in a parameter or a field too.

What is erased is not checked at run time, as in CPython. `cast` and `Any` are
refused in a program, so a value that is not of the type that ty gives can
only come from a hole of ty, which `read_as_checked` already stops.

### What each form becomes

| Form | What the compiler does |
| --- | --- |
| `def f[T]`, a `TypeVar` in a signature | the function with the upper bounds |
| `class C[T]`, `Generic[T]` | the class; `Generic[T]` is no base, found by the checker and not by its name, so `typing.Generic[T]` is one too |
| `class B(A[int])` | the base `A`. An override today needs the reps of the parameters of the base and a result that the base's holds (`check_override` in `class.rs`), so `def get(self) -> str` over `def get(self) -> T` is refused. Here the slot, the function that a call through the base takes, converts: a parameter comes in uniform and narrows to its type, and the result widens to uniform. The method keeps its own reps, which a call through its class uses |
| `items: list[T] = []` in the body of a generic class | refused: one value serves every type argument |
| `C[int](...)` | the call of `C` |
| `class P[T](Protocol)`, `Protocol[T]` | the Protocol |
| `type X[T] = ...`, `A = C[int]` | a type alias, and `A(2)` is the call of `C` |
| `T = TypeVar("T", bound=...)` | a type form, as an alias: `print(T)` stays refused |
| `class P[T](NamedTuple)`, `class D[T](TypedDict)` | the class, as without the `T` |
| `def f[*Ts]`, `def f[**P]`, `TypeVarTuple`, `ParamSpec` | refused by name |

`x + y` with a `T` of constraints tries the pairs of one constraint alone,
since both values have the same one. The test of a constraint is
`isinstance`, and the constraint `float` takes an `int` too, so with `T:
(float, str)` the call `add(1, 2.5)` is the pair of an `int` and a `float`.

`object` gets a hash, as it has in CPython, with the `TypeError:
unhashable type` at run time. `set[object]` and `dict[object, V]` are
accepted with it, in a program and in the body of a generic function.

### The join

`library::typed` refuses an overload, a type variable and a condition in a
stub today. It learns these, and nothing else:

1. The overloads of typeshed go before the `def` as `@overload`, and our stub
   gives the signature of the `def` itself. A function with overloads and
   without a signature of ours is an error. When our stub has a function
   that typeshed has with one signature, that one goes before the `def` as
   the one `@overload`: the five of `_heapq` need it, since their bound is
   `SupportsRichComparison` and their parameters are positional-only, with
   `heap` where the file of `heapify` has `x`. ty warns `single-overload`,
   which the checker of a file of the library leaves out. The parameters of
   the file are compared with those of our stub, not with the overloads. A
   test of the join checks with ty that the signature of the `def` takes the
   parameters of each overload, which ty does not check (the `bisect` above).
2. A `TypeVar` of a stub becomes a parameter of the function or the class that
   uses it, as `def heappush[__spython_T: __spython_LT](...)`, with its bound,
   also one that the stub imports under another name, as `from _typeshed
   import SupportsRichComparisonT as _T` in `_heapq.pyi`. A class of our stub
   with `Generic[_T]` gets the parameter after its name in the file, as
   `class TopologicalSorter[__spython_T]:`.
3. A Protocol or an alias that a stub defines or imports goes in the text
   under a reserved name, with what it names, down to the end:
   `SupportsRichComparison` of `_typeshed` is an alias of `SupportsDunderLT`
   and `SupportsDunderGT`, whose results are `SupportsBool`. The join reads
   `_typeshed/__init__.pyi` for them.
4. Our stub can name a local variable, with the body `h: list[list[Any]]` in
   its `def merge`, and the first assignment of the name in the file takes the
   annotation. typeshed has no place for it, and the type cannot come from ty.
   The four locals of `graphlib._find_cycle` take theirs this way.
5. `Any` stays `Any`, where plan 014 made it `object`: in a result it
   is what makes `return result` of `nsmallest` pass. A program never sees
   it, because it sees the overloads.
6. `try: from _heapq import *` becomes `try: if 0: from _heapq import *`, and
   `if __name__ == "__main__":` becomes `if 0 and __name__ == "__main__":`.
   The checker and the compiler skip both, as they skip `if 0` today, and
   the file in the repository is the one of CPython. The insertion before
   `from` is `if 0:`, a new line and eight spaces, which is valid in the
   four `try` of `heapq` and the one of `bisect`. The compiler skips the
   code under `if 0` but declares its names today, so the three `try: if 0:
   from _heapq import _heappop_max` after their `def`s are "a name of an
   import and of a function": the names under such a test are not bound
   either.
7. A `from _heapq import *` of a stub reads the stub of that module, as
   `bisect.pyi` and `heapq.pyi` do: the four functions of `bisect` and the
   five of `heapq` are only in `_bisect.pyi` and `_heapq.pyi`. Today the join
   reads `stdlib/<path>i` alone, and these functions would be
   `NoSignature`.

Each is an insertion, so the map of places does not change its form.

A reserved name is private in a class, since it starts with `__`: CPython
reads `__spython_T` in the body of `TopologicalSorter` as
`_TopologicalSorter__spython_T`, and `private::check_names`, which runs on a
unit of the library too, refuses it as "a private name in a class". The text
puts one in a class for a type parameter, an annotation of a method, as
`graph: __spython_SupportsItems[...]`, and the methods of the Protocols of
rule 3. CPython never runs the text, so the check leaves the reserved names
out.

### What the library may do and a program may not

In a file of the library, and refused in a program as today:

- a call without arguments of a value of unknown type: the value is tested to
  be a function that takes none, with the `TypeError` of CPython if not;
- `f.__self__` of a value of unknown type that is a bound method;
- `len` of a value whose type has no `__len__`, as the `Iterable` of
  `nsmallest` and the `SupportsGetItem` of `bisect_left`, with the
  `TypeError` of CPython for a type without it;
- `from types import GenericAlias` and `__class_getitem__ =
  classmethod(GenericAlias)`, which do nothing: `C[int]` is read from the
  source.

The order, the arithmetic and the other operations on unknown values are for
the plan of the dynamic values.

## Steps

Each feature is a commit of its own with its tests, seen failing first.

Wave A, generics in a program:

1. `Shape::TypeVar` with its upper bound and its file, in the fork, and the
   module of the compiler that erases it, with every place that holds a `T`
   uniform (decision 1).
2. Generic functions, `TypeVar`, and the refusal of `*Ts` and `**P`.
3. `object` as a key and as an item of a set.
4. Generic classes, `Generic`, the base with arguments and `C[int](...)`,
   and the refusal of a value of the class for an attribute with a `T`.
   Then, in a commit of its own, an override that takes the reps of the
   method of a generic base. The same code takes an override of a base
   without type variables, as `def get(self) -> str` over `def get(self) ->
   object`, refused today (decision 2).
5. Generic dataclasses, `NamedTuple` and `TypedDict`.
6. Generic Protocols and aliases, and the call of an alias.
7. An operator on a type variable with constraints.
8. The lines of `PENDING.md` and of slice 7 that close. The documentation is
   out: `docs/` is the guide of the published version for students, and says
   nothing of this backend until the next release (the user, on 2026-12-25).

Wave B, what the modules need and a program has too:

9. A builtin as a value: `len`, `iter`, `abs`, `repr`, `str`, `ord`. Those that a
   value of a type already makes, as the numeric ones, use the code there is.
   Today such a builtin is a value only as the function of `map` or
   `filter` or a `key` (`func_arg` in `closure.rs`), a function of the
   prelude for the type of the items. As a general value it is one object,
   with the `repr` `<built-in function len>`. `str` is a value already, the
   class object (`f = str; f(3)` runs), and given to a `Callable`, as
   `app(str, 1)`, it is "an argument of this type": the step converts a
   class object to a function value, and `f is str` in `app` must still be
   `True`, as it is in CPython.
   Done: `builtin_value.rs` has one function for each of `len`, `iter`,
   `abs`, `repr` and `ord`, which takes a uniform value, and `map`, `filter`
   and a `key` keep the function for the type of the items when there is
   one. `str` as a function is an adapter that holds the class, so what
   looks at a uniform value (`is`, `hash`, `repr`, `type`, `isinstance`)
   finds the class. Another class given to a `Callable` stays refused.
10. A keyword argument in a call through another name of a function, which
    goes to the parameter in the same place in every function that the name
    may hold there.
    Done: the checker gives the functions, so a name bound under an `if`, or
    changed by a function with `global`, works too, and the call goes
    through the value, which has the defaults. Refused are a name with a
    `Callable`, whose type has no names, a keyword in two places, and a field
    of an object, whose type the checker keeps without the names.
11. A method of a value of a Protocol as a value, as `it.__next__`.
    Done: the read binds the method of the class of the object, for a method
    of a protocol of the program and for the `__next__` of an `Iterator`, of a
    builtin iterator and of an object of a class. The value of `__next__` gives
    a uniform value, so a list holds the ones of iterators of any items.
    Refused are a method with a default or with a keyword-only parameter,
    another special method, and another method of a type of `typing`, as
    `keys` of a `Mapping`.
12. `object()`, and `default` with `key` in `min` and `max`, and a `key` that
    may be `None` in them and in `sorted`.
    Done: `object()` is an object of the class `Object` of the prelude. A
    value of the type `object` takes `is`, which `heapq` needs to find its
    sentinel. Two values that CPython may share, as two `int`s, stop the
    program there with a limit. `min` and `max` take a `default` with a
    `key` or without one, and `sort` takes a `key` that may be `None` too,
    which the program tests when it runs. The `key` and the `reverse` of
    `sorted` and `sort` ran in this order whatever the order of the call,
    and now follow the call. The checker still refuses `is` of a value of
    the type `object` outside the library, with the lint `is-comparison`.

Wave C, the modules:

13. The join, with the seven rules above, the test of the overloads against
    the `def`, the reserved names out of the check of private names, and the
    names under `if 0` left unbound.
    Done: `stub.rs` reads a stub and `typed.rs` joins it. A private function
    takes the types of our stub alone: typeshed has `_heapify_max` with a
    `list[SupportsRichComparison]`, which refuses the calls that `heapq`
    makes of it. ty compares the overloads with the `def` only when neither
    has a type variable, so the test puts `Any` in place of each one, and
    the bounds are not compared. A stub may have a condition on
    `sys.version_info`, and any other condition is an error. The code that a
    constant test skips binds no name in a `while` or an `elif` either.
    With draft stubs, the three modules joined, and the errors of ty were
    the four `len` of a value without `__len__`. `bisect_left` and `bisect`
    of a list ran, `graphlib` stopped at `__class_getitem__`, and `heapq` at
    the `next()` of `merge`. The test of the overloads found what steps 14
    and 16 have to answer: `insort` of typeshed takes a `MutableSequence`
    and ours a `list`, and the `key` of `merge`, `nsmallest` and `nlargest`
    may give a value with `__gt__` alone. The stubs of the modules, and
    `_bisect` and `_heapq`, go in `typeshed_allowlist.txt` with each one.
14. `bisect`, with `test_bisect.py`, after an overloaded function as an item
    of a list of tuples, as the `(bisect_right, [1], 0, 0)` of the test ("a
    list of this type"), and a method of a class as a value, as `keyfunc =
    str.casefold` ("a method of this type as a value").
    Done: the file compiles as it is, with a stub of ours for the four
    functions. The type of an item with an overloaded function has the
    signatures of the overloads alone, so the fork finds the implementation
    and gives its shape. A method that has overloads stays refused there. A
    method of `str` that takes the text alone is a value, with one object for
    each, and `str.strip` and the others with a default stay refused. `len` of
    an object without `__len__` raises the `TypeError` of CPython. The
    implementation of `insort` takes a `list`, and the test of the overloads
    reads `MutableSequence` as `list`, since a program has no other one. The
    tests leave out of the lints of the library the classes and the `Any` of a
    stub, and the `len` above. They run CPython with a `_bisect.py` that raises
    `ImportError`, so it takes the Python of `bisect`. The official test has a
    `random.py` of ours beside it, `test_cmp_err` has a loop for each type of
    result, since a call of a union of functions that give two types is
    refused, and `insort` takes `CmpErr()` and not 10, which the checker
    refuses in a `list[CmpErr]`.
15. `graphlib`, with `test_graphlib.py`, after the iteration of the
    `AbstractSet` that `items()` of a `SupportsItems` gives.
    Done: the file compiles as it is. The `AbstractSet` needs no iteration of
    its own: our stub has a Protocol whose `items()` gives an `Iterable`, which
    is all that the file reads, and a program sees the overloads of typeshed.
    The join puts `if 0: ` before the import of `GenericAlias` and before the
    `__class_getitem__`, in place of a rule of the compiler for the library,
    and the body of a class now leaves out the names of code that never runs.
    `TopologicalSorter.__class_getitem__` as a value is refused by the checker.
    The official test runs with 13 of its 15 tests, and a test of ours has the
    graphs of `test_cycle`. A Protocol that the class object of an `Enum`
    satisfies, as `SupportsBool`, is refused at an operation on it and not at
    its declaration, which had refused `bisect` in a program with an `Enum`.
16. `heapq`, with `test_heapq.py`.
    Done: the file compiles as it is, with the four `try` and the
    `__main__` of rule 6. `h`, the list of `merge`, is a `list[list[Any]]`
    of our stub, and ty gives no type to `it` in `map(iter, iterables)`, so
    the compiler takes four things of a value of unknown type: its
    `__next__`, as the one of an `Iterator`, a call without arguments, its
    `__self__`, and a `yield from` over it. A value that is no function or
    no bound method stops the program with a limit and not with the
    `TypeError` of CPython, since `heapq` never has one there. None of them
    asks whether the file is one of the library: the lint `dynamic-type`
    refuses such a value in a program. `len` of an `Iterable` or of an
    `Iterator` is the function that `len` as a value calls. A `yield from`
    over an iterator with a `close` was refused by the type of the
    iterable, which would refuse `heapq` in any program with a class of
    this kind, so over an unknown value it stops the program when it gets
    there. The test of the overloads reads `SupportsRichComparison` as
    `Any`, and a test of ours has a `key` that gives a value with `__gt__`
    alone. 18 of the 26 official tests run, over the Python of CPython. A
    class given as the `key`, as `key=G`, stops the program, as it does in
    `bisect` and in a function of the program with a `Callable | None`.

Each wave ends with `make check`, `make test`, `make coverage`, `/code-review
medium` and `/simplify`. Wave A measures the size of the corpus of programs
before and after, which must not change, and the time of a generic function
against the same one with its types written. Wave C measures the time of
`spython check` and the size of the binary.

Wave A ended on 2026-12-25, at `512509f1`. The 80 programs of the corpus went
from 1465562 to 1464010 bytes. For 10^8 turns of a loop in V8, the shortest of
six runs, without the time of a run with no turns:

| Program | Generic | Types written |
|---|---|---|
| The larger of two values of `T: (int, float)` | 419 ms | 321 ms |
| One of two values of `T` | 810 ms | 782 ms |
| `Box(i).get()` of a `Box[T]` | 835 ms | 883 ms |

The official tests are 420 lines for `bisect`, 252 for `graphlib` and 476 for
`heapq`. They have no `random`, `UserList`, `chain` or `itemgetter` here, so
small ones go beside `unittest.py`, which gets `assertRaisesRegex`, an
`assertRaises` with a tuple of classes, and an `assertIn` over a `str`. What
passes a wrong argument on purpose, as `assertRaises(TypeError, f, 10)`, is
refused by the checker, and goes out with the reason in the first lines of
the file, as in wave 1 of plan 014. A module in an attribute of a class,
`module = py_bisect`, is "an attribute of a class of this type", so a test
names the module, and the classes for C go out: they would run the same
file. Each test was read against the checker and the probes:

- `test_bisect`: the doc examples, `test_negative_lo`, `test_random`,
  `test_backcompatibility`, `test_insort`, `test_lt_returns_notimplemented`,
  `test_vsBuiltinSort` with a `list` alone, `test_precomputed` and
  `test_optionalSlicing` with a `UserList` of `__len__` and `__getitem__`,
  `test_keyword_args` (step 10), `test_lookups_with_key_function` (`abs` of
  step 9 and `str.casefold` of step 14), and `test_cmp_err` with `def`s in
  place of `__gt__ = __lt__` ("an attribute of a class of this type") stay.
  Out: `test_large_range` and `test_large_pyrange`, with `sys.maxsize`, an
  `int` over 31 bits; `test_listDerived`, a subclass of `list`;
  `test_lt_returns_non_bool`, whose `__lt__` gives a `str`, which ty refuses
  against `SupportsBool`; `test_insort_keynotNone`, `test_non_sequence`,
  `test_len_only`, `test_get_only` and `test_arg_parsing`, by the checker.
- `test_graphlib`: 13 of its 15 tests ran with the output of CPython on the
  probe, without the lints, with `assertRaises` as a context. `test_cycle`
  unpacks `e.args`, a `tuple[Any, ...]` that the lint `dynamic-type`
  refuses, and `seq * 2` of it is "this operator on a union"; it waits for
  the dynamic values. `test_static_order_does_not_change_with_the_hash_seed`
  runs a process of Python and goes out.
- `test_heapq`: out are `TestModules` (`getattr` and `__module__`),
  `load_tests` (`doctest`), `test_merge_stability` and the two
  `test_comparison_operator_modifiying_heap` (a subclass of `int`),
  `test_non_sequence`, `test_len_only` and `test_arg_parsing` (the checker),
  and in `test_iterable_args` the classes `G`, `X` and `N`, which ty does not
  take as an `Iterable`. The lines that pass `None` or a wrong number of
  arguments leave `test_push_pop`, `test_heapify`, `test_nbest`,
  `test_empty_merges` and `test_comparison_operator`. `test_heappushpop`
  annotates `h: list[float] = [10]`: ty refuses a `float` for a `list[int]`.
  `test_cmp_err` defines the comparisons with `def`, and gives a `CmpErr()`
  to `heappush` and `heapreplace`, since `heappush(seq, 10)` of a
  `list[CmpErr]` is refused. The rest stays.

## Options

### How a generic function is compiled

- (a) One copy, with each type variable as its upper bound. Chosen: the
  values inside a container are uniform already, the prototype took 25
  lines, and the program does not grow with the number of types. The
  prototype leaves out the override and the class bound of the table above.
- (b) A copy for each group of types of a call, as C++ and Rust do. An `int`
  is uniform in a program already (`rep_of` in `lower/mod.rs`), so only a
  `str`, a `bool` or an object would lose its box in `max2(a, b)`. But a
  class would have many structs and ids with one `type(x)`, a recursion with a growing type has no end, and a
  function as a value has no copy to choose. It can come later, for a function
  that a measure shows to be slow, without a change in what a program sees.

### Where the type variable is erased

- (a) In one module of the compiler. Chosen: the fork keeps giving the types
  as they are, with the bound and the file of a variable. The 32 files that
  import the queries of the fork move to the module.
- (b) In the fork, by the path of the prelude, as the prototype did. It is
  shorter, but puts a name of the compiler in the checker.
- (c) At each use of `Shape::TypeVar`. Ten places match on it, and the others
  fall in a `_` that would refuse a program with a message about something
  else.

### `bisect` and `heapq`: the C or the Python

The user chose (a) (decision 3). The rule of plan 014 is that the result to
match is the one of CPython with its C.

- (a) The Python of CPython. Chosen: it is the file that we ship, its
  official tests run over both versions and accept both, and the differences
  are the ones of "C and Python in CPython": the messages, the
  `RuntimeError` of a list that a comparison changes, the frames, and the
  `hi=-1` of `bisect`, the one that changes a result and not an error. The
  tests compare with CPython without `_bisect` and `_heapq`.
- (b) A `_bisect.py` and a `_heapq.py` of ours with the behavior of C and no
  frames. They copy in Python of ours what the files of CPython have
  already, with the checks that C makes on the list.

### `operator`

The user chose (a) (decision 4). Decision 5 of plan 014 brought `operator`
here, without its three getters.

- (a) Leave it for the plan of the dynamic values. Chosen: almost all of
  its 51 functions are an operation on values with no type, as `return a +
  b`, so without dynamic operations each one needs a Protocol of its own,
  and the ones probed refused valid calls, as an object plus an `int`.
  `attrgetter`, `methodcaller` and `itemgetter` are in the same file: the
  first two need `getattr`, and `itemgetter` gives `obj[item]` of an `obj`
  of no type and a tuple of any length. Decision 9 of plan 014 lets no entry
  in `CHANGES` take them out.
- (b) Bring it here with Protocols and with the getters cut by `CHANGES`. It
  goes against decision 9 of plan 014, as (a) goes against decision 5, so
  either one changes a decision of the user.

## Out of scope

- The dynamic operations on unknown values, but the ones listed.
- Decorators, of item 44a, also the generic ones.
- `TypeVarTuple` and `ParamSpec`.
- `type[T]` in a field, as the class of an `isinstance`, or called when `T`
  has no class of the program as its bound, and `type(x)("3")`.
- `isinstance` with `int` of an `object`, which waits for its own line.
- `C.of(3)`, whose type ty does not give.
- `__orig_class__`, `__type_params__`, `__parameters__` and `get_args`.

## Decisions of the user

On 2026-12-14:

1. A place that holds a `T`, as a parameter, a field, a result or an item of
   a tuple, is uniform whatever the bound, option (a) of the class bound.
2. The override that takes the reps of the base serves a base without type
   variables too: a rule for the `T` alone would be the longer one.
3. `bisect` and `heapq` give the result of the Python of CPython, without
   `_bisect` and `_heapq`, an exception to the rule of plan 014 that the
   result to match is the one of CPython with its C.
4. `operator` waits for the plan of the dynamic values, which changes
   decision 5 of plan 014.

## What landed

The 16 steps, in three waves. A program and the library may have functions and
classes with type variables, and `bisect`, `graphlib` and `heapq` run from the
files of CPython, byte for byte, with the types of their stubs. Of the official
tests, 18 of the 26 of `heapq` run, and steps 14 and 15 say which ones of
`bisect` and `graphlib` do.

The `/code-review` of wave C had two findings, both a program refused or
stopped for a class that it never gives to the library:

- A class whose `items` is a `classmethod` or a field refused `graphlib`. In
  the library, a class that an operation on a Protocol does not take now stops
  the program when a value of it gets there (35d3a279).
- A class with a `close` stopped a `heapq.merge` over another iterator. The
  test now looks at the iterator that `__iter__` gives (52157ce2).

The `/simplify` landed in ten commits, up to 787eb594. One of them takes more
programs: a read in the body of a class of a name that an `if 1:` assigns.

At the end, `make coverage` gave 96.12% of the lines, and the 80 programs of
the corpus take 1463748 bytes. `spython check` was measured over 60 runs, in a
debug build without debug information, on a machine with other work:

| | 8f539f18 | 787eb594 |
|---|---|---|
| `check` of `print(1)`, median | 26.5 ms | 29.3 ms |
| `check` of a call of `heapq.nsmallest`, median | | 34.8 ms |
| Size of the binary | 83077112 bytes | 86817912 bytes |

Left out, in `PENDING.md`: `operator`, which waits for the plan of the dynamic
values, the join of the whole library at each run, and the functions of a
module that nothing calls.
