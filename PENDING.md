# Pending

What is open, one line each, with where its detail lives. This file is an
index: the plan or doc it cites is the source of truth. The commit that
closes an item deletes its line; the commit that opens one adds it. Checked
against the tree on 2026-11-27, at the commit that edits this line.

## Next

- **The interpreter is off** (`plans/done/015-the-interpreter-behind-a-feature.md`):
  RustPython, the REPL, the images and the page are behind the feature
  `interpreter`, and only `make test-interpreter`, by hand, runs their
  tests. To turn them back on, make the feature a default one, remove the
  `if: false` of the job `wasm` of CI, and put the targets back in `make
  test` and `make check`.
- **The rest of slice 7** (`plans/009-slice-7-language.md`, "O
  que a fatia entrega"): items 40, 42, 45, 28 to 31, 55 and 56, and
  the `abc` and the `__future__` of item 41.
- **Wave C of the generics**
  (`plans/016-generic-functions-and-classes.md`): from step 14 on,
  `bisect`, `graphlib` and `heapq`.
  `operator` waits for the plan of the dynamic values (its decision 4).
- **A sentinel of `object()` in a program**: the lint `is-comparison`
  refuses `x is sentinel`, since a value of the type `object` may be an
  `int`. The compiler takes it, and stops the program for two values that
  CPython may share, so the lint could let a side of `object` through.
- **The adapters of the functions**: each place that looks at a uniform
  value takes the adapters off, in `hash`, `is`, `isinstance`, `repr` and
  others, and a `hash` pays it for every key in a program with the class
  `str` as a function. To take them off where a function becomes a uniform
  value removes these cases, and needs a measure of a loop that calls the
  functions of a `list[Callable]`, which would make an adapter at each read.
- **The kind of a function of the builtins**: `repr` and `type` compare the
  value with each builtin that the program reads. A `ValueKind` of its own,
  with the name in the value, removes the two late functions.
- **`Sized`**: `len` as a value has a switch of its own beside the one of
  `Sequence` and `Mapping` in `structural.rs`. A `Kind::Sized` joins the
  two and lets a program take a value of `Sized`.
- **The type `bytes`**: a plan of its own, which `json` waits for (decision
  8 of `plans/014-the-leaf-modules-of-the-standard-library.md`).
- **Slice 7b, tuples**: items 14 to 18 are done. The probe S2 of the plan
  still has to measure a tuple of a fixed length against a
  `tuple[T, ...]`. A union of tuples, as `t: tuple[int, str] |
  tuple[str, int]` or the items of `[(1, 'a'), (2, 3)]`, has no `len`,
  index, order or unpacking yet.

## Found on the way, not fixed

The user closed plan 013 on 2026-12-14 with its waves 5 to 7 not done
(`plans/done/013-the-findings-on-the-way.md`). Their findings stay here,
marked with the label that the plan gives them, such as F25. The plan has
the detail and the choices of each one, but it weighed them for the programs
of students. Each one is weighed again for general use when a module of the
standard library meets it, or after plan 014.

- `C[int].of(x)`, a static or a class method through a class with type
  arguments, is refused as "a class with type arguments as a value". ty gives
  its type, where `C.of(x)` has `Unknown` in it. After `A = C[int]`, `A.of(x)`
  and `B = A` are refused as "a type as a value".
- A `type[T]` is refused in a field ("a field of this type") and as the class
  of an `isinstance` ("isinstance with this class"), and its call, `c()`, runs
  only when `T` has a class of the program as its bound.
- A class other than `str` given to a `Callable`, as `app(int, "3")` or
  `app(Point, 1)`, is refused as "an argument of this type". In a container
  of functions, as `fs: list[Callable[[str], int]] = [int]`, nothing refuses it
  and the read stops the program with "the item changed after the test that
  narrowed its type". `str` stops with a limit when it goes to a Protocol of
  `__call__`.
- A keyword argument in a call of a method as a value, as `m = p.move;
  m(x=1)`, and of a function in a field, as `self.op = f` and then
  `self.op(x=1)`, is refused as "a call of a function value with these
  arguments". So is one after a default that is left out and a keyword-only
  parameter without a default, as `g(1, k=2)` with `g = f` and
  `def f(x: int, a: int = 0, *, k: int)`.
- A method as a value is refused as "a method of this kind as a value" when it
  has a default, as `m = p.move` with `def move(self, x: int = 0)`, and a
  method of a type of `typing` other than `__next__`, as `d.keys` of a
  `Mapping`, as "a method of a value of a Protocol as a value". The method of
  a builtin value of a Protocol, as `x.upper` of a `str`, may stop the program
  with a limit at the read.
- `xs = [len, abs]` without an annotation is refused as "a list of this type",
  and so is `self.f = len`, "a field of this type": the checker gives them a
  `Callable` that takes a `Sized`, a type without a rep.
- The compile is quadratic in the globals of a module: each read of a global in
  a function builds the hint of its `NameError` from the list of all of them
  (`name_error_with` in `compiler/src/lower/name_error.rs`). A module of 200
  functions took 2.6 s in a debug build, and one of 1500 took 36 s.
- A program that hashes a uniform value, as any with a `dict`, and has a bound
  method as a value gives every object the field of the identity, even when no
  function is ever a key. The field is needed only when a function becomes a
  uniform value, by an `Expr::Widen`, a `Stmt::Assign` or a `Stmt::Copy` (the
  /simplify of wave A of plan 016).
- An operation of a generic Protocol on a builtin value stops the program with
  a limit when the compiler does not take an operand of a type variable there,
  as `a | b` of two `dict`s with `a: Or[T], b: T`. A program that never runs
  the operation on such a value is right, so nothing refuses it.
- The checker refuses `a += b` of two values of `T: (int, list[int])`, where it
  takes `a + b`: it looks for `__iadd__` in each constraint with the whole `T`
  as the operand.
- Two lists say which modules hide a file beside a program of the wasmgc
  backend: `OWN_PACKAGES` in `engine/src/checker.rs`, with the names of
  RustPython, and `LOADED_MODULES` in `compiler/src/cpython/names.rs`, with
  the ones of CPython. So a `copy.py` is the error `shadowed-module`, and an
  `os.py` passes the check and stops in the compiler. One list, of CPython,
  can serve both (the /simplify of plan 015).
- (F9) A tuple of the types of the fields of a `NamedTuple` has no conversion
  to a wider tuple, as `tuple[int | str, int]`, since it may be the
  `NamedTuple`; the compiler refuses it with the message of the place,
  as "an argument of this type". A `P[int, str]` of a generic `NamedTuple`
  has none to `tuple[int, str]` either, since its fields are uniform values.
- (F11) The checker takes `isinstance(x, int)` for an `x` of a type variable
  for a test that never passes, so the code under it has no types;
  `percent.py` tests the type with the intrinsic `kind_of`.
- (F21) The checker keeps the narrowing of a field, as `self.ch == 46`, past a
  call of a method that assigns the field, so a later test of the field
  looks like one that never passes; `Percent.next_ch` gives the value.
- (F12) `c.xs += [1]` after a call that puts `None` in the narrowed field
  `c.xs` stops the program with "the field 'xs' changed after the test that
  narrowed its type", and CPython raises `TypeError`.
- (F13) A type variable of the prelude takes no `None`, and a function takes no
  parameter of the type `None`; `percent.py` has `step_none` and
  `percent_none` for it.
- `%` with an object of a class of the program whose `__getitem__` takes
  a key other than a `str`, as `object` or `str | int`, is refused with
  "% with an object that has __getitem__", since the test reads the rep
  of the key and not whether a `str` converts to it.
- An unpacking of a list that `unpack_items` built checks its count
  again, and a `*` target copies the middle of it, though `unpack_items`
  already checked the count (`compiler/src/lower/unpack.rs`).
- (F14) A call in the prelude has to pass each argument whose default is
  not a literal. Calls that pass a literal one by hand, as `find(s, sep,
  None, None)` in `str.py`, may no longer need it, which nobody checked.
- A call of an overload that takes `float`, of a function whose
  implementation takes `CanAdd`, a Protocol with `def __add__(self, other:
  Self, /) -> Self`, ends with "illegal cast" of V8 and no traceback. A
  `float` is not a `CanAdd`, as its annotation is `int | float`. The checker
  says so ("Overload signature is not consistent with implementation") when
  that overload is the first, and nothing when `def add[T: CanAdd](a: T, b:
  T, /) -> T` comes before it. Found in the probes of `operator` for plan
  014, with `add(1.5, 2.5)`.
- A recursive type alias, as `type Json = dict[str, Json] | list[Json] |
  str | int | float | bool | None`, overflows the stack of the compiler when
  a function gives a `Json` and the program tests it with `isinstance`. The
  check passes. Found in the probes of `json` for plan 014.
- An item of a `dict` that `isinstance` found in an `object` is of no use
  after a test of its own: with `v: object`, `isinstance(v, dict)` and then
  `isinstance(v['xs'], list)` through a variable `n`, `len(n)` is refused
  with "len of this type", and `n['a']` of a `dict` with "a subscript of this
  type". Found in the same probes.
- Two programs pass the check and end with "illegal cast" of V8, with no
  traceback (the trial of plan 014). A class as the argument of a parameter
  `p: Callable[[str], object] | None`, as `f(str)`, when `f` calls `p`;
  without the `| None` the compiler refuses the argument. And `def f(o:
  object)` that tests `isinstance(o, dict)` and gives `o` to a parameter
  `dict[str, object]`, when the call is `f({1: 1})`: the keys are not `str`,
  and the checker does not see it.
- `def f(**kwargs: Unpack[K])`, with `K` a `TypedDict`, passes the check
  and ends the compiler with "internal error", at the assertion of the
  arguments in `compiler/src/lower/mod.rs:2288` (plan 014, wave 3).
- A compiled program that fills the heap of V8 ends with the fatal error
  of V8 and exit 133, with no `MemoryError`, and its 7 tests run in
  wasmtime. The user put it off on 2026-12-14, until the wasm engine of
  the project is chosen (plan 013, decisions).
- A method of a class of the program with a default, or with a parameter that
  is not positional, is no value: `f = d.m` is "a method of this kind as a
  value" (`check_bound` in `compiler/src/lower/closure.rs`). A method of the
  library with defaults is one.
- `s.translate(table)` takes a `dict` alone. CPython takes any object with
  `__getitem__`, as a `list` or an object of a class of the program, which
  are "an argument of this type".
- `print(f(p=lambda s: s.isspace()) if c else '')` is an error of
  `dynamic-type`: ty gives no type to the parameter of a `lambda` inside a
  conditional expression that is an argument. Outside of it, it does.
- `o is Cor.RED` with `o: object` is an error of the checker at level 5,
  while `o is True` is not, though a member of an enum is one object too.
  `check_is_comparison` would have one rule for both.
- `Error::with_source` finds the file of an error again from its path, with
  a special case for a program in the directory of the library of CPython.
  `in_file` could take the unit, which knows where its file comes from.
- `m.x = value`, an assignment to a name of a module, is "this target". Two
  tests of `Lib/test/test_keyword.py` need it.
- `same_as_cpython` of `compiler/tests/run` passes when both programs end
  with the same error, so an error that the test does not expect hides the
  code after it. The one of `library.rs` asks for a run to the end; the
  other files do not.
- (F19) `operator_arm` in `compiler/src/lower/special.rs` refuses a method of
  an operator of a builtin type of the prelude whose parameter is a class
  with subclasses, since it tests a uniform operand with `IsExact`. No
  such method exists today. The range test of the class id, `IsInstance`
  with `Rep::Object(class)`, would take the subclasses too.
- (F24) A file beside the program with the name of a module that `traceback`,
  `dataclasses` or `enum` imports, as `textwrap.py` or `copy.py`, runs in
  CPython even when the program does not import it. The compiler ignores
  the file (the second review of the plan of items 51 to 54).
- (F25) A string with an invalid escape, as `"\d"`, writes a `SyntaxWarning` in
  CPython, which the compiler does not write.
- (F26) The checker refuses a display of generator expressions without an
  annotation, as `[(x for x in xs)]`.
- The type `Never` has two reps: `type_arg` gives an item of it `Uniform`,
  and a generator expression over a call of `NoReturn` gives its item
  `None`, and a variable of it has none, so `sum(1 for _ in (boom() for x
  in xs))` is refused with "a variable of this type". `rep_of` giving
  `Never` the rep `Uniform` breaks `a_yield_in_a_try_with_an_except_of_the_program`
  with a narrowing of an object to `Uniform`.
- A generator, or another value whose class the compiler does not know,
  in a nested target or the target of a `for` is refused with "an
  unpacking of a value of this type", as `(p, q), r = (g(), 3)` or
  `for a, b in [g()]:`, since only the node of a value gives its type.
- (F28) A traceback of the wasmgc backend names the main file by the path that
  the user typed, and CPython by the absolute path.
- `make test-rs` takes about 4 minutes, and the default test command
  should take under one. Its slow tests have to move behind a target of
  their own.

## Bugs found by the review of the code

Each one has its program and a proposal in `plans/review-findings.md`, under its
id. The other findings of the review are only there.

- **R001**, high: A dataclass with an InitVar before a field binds positional
  arguments to the wrong parameters through a class value or *args.
- **R128**, high: A return that a finally cancels inside another finally
  replaces the value of the outer pending return.
- **R133**, high: The CLI ends with 1 for every exit code other than 0, so
  `raise SystemExit(3)` and the 120 of a failed flush are lost.
- **R180**, high: The synthetic source of the doctests adds 4 spaces inside a
  multi-line string of an example.
- **R260**, high: The compiler takes `except*` for `except`, so the program
  gives another result without a message.
- **R271**, high: A module-level comprehension that is the first to use
  sys.argv, re or math.hypot makes the globals of the prelude module hidden
  variables, and the program crashes.
- **R274**, high: `print(*xs)` ends in a trap of wasm when an item is a member
  of an Enum, or when it is an object and the program has an Enum.
- **R011**, medium: `del d[k]` of an empty dict never takes the hash of the
  key, so an unhashable key raises KeyError instead of TypeError.
- **R012**, medium: `xs.remove(x)` raises IndexError when the `__eq__` that
  finds the item shortens the list.
- **R013**, medium: A StrEnum key does not turn a str-only dict into a general
  one, so a loop over the dict sees other items than in CPython.
- **R027**, medium: A `return` in the __init__ of an Enum hides the fields that
  it leaves without a value.
- **R028**, medium: A dataclass field annotated twice takes the options of
  field() from the first annotation.
- **R029**, medium: A member of an Enum that the body gives twice with the same
  value is accepted, and CPython raises TypeError.
- **R038**, medium: A substitute is keyed by the range alone, so a function of
  the prelude lowered under it takes the value of the program.
- **R039**, medium: `hold_after` reads a name after the arguments that follow
  it have run, so an argument that assigns the name changes it.
- **R052**, medium: A method that an IntEnum or a StrEnum overrides is not
  called when the static type of the receiver is int or str.
- **R053**, medium: `object.method(x)` on a list, dict or set runs the method
  of the class of x and not the one of object.
- **R064**, medium: `x in it` with a member of a Flag in an `Iterable` goes
  over the members instead of calling Flag.__contains__.
- **R065**, medium: `index` and `count` that a NamedTuple defines are ignored
  when the value is a `Sequence`.
- **R071**, medium: A nested function that calls itself does not raise
  NameError after `del` of its name.
- **R087**, medium: `except ():` ends the compiler with an internal error.
- **R094**, medium: list, sorted and the other builtins that ask for a length
  do not call __len__ of an object that comes as an Iterable or an Iterator.
- **R095**, medium: sum(xs, start) with a str start drops the call of iter on
  xs.
- **R096**, medium: A def inside a function with the name of a parameter or of
  another variable ends in an internal error.
- **R111**, medium: `str % a` ignores a `__getitem__` that only a subclass of
  the static class of `a` defines.
- **R112**, medium: `&`, `|` and `^` of a `bool` or an `IntEnum` member on the
  left and an `IntFlag` on the right give a member of the flag, not an `int`.
- **R129**, medium: spread::widest overflows the stack on a NamedTuple whose
  field has its own class.
- **R143**, medium: A program that a trap stops loses all that it wrote to
  stdout and stderr before the trap.
- **R144**, medium: 0 << n with n of 128 or more is no constant, so a set
  display with it has another order than in CPython.
- **R158**, medium: `%d`, `%x`, `%c` and `%f` of an object with `__int__`,
  `__index__` or `__float__` raise TypeError.
- **R181**, medium: `spython test` runs the docstring of a definition that does
  not exist, against another definition of the same name.
- **R183**, medium: `execute` holds the standard error until the program ends,
  for a reason that ended when the runner became ours.
- **R254**, medium: A long expression overflows the stack of the compiler,
  which aborts without a message.
- **R273**, medium: A comparison in a chain whose middle operand is a call that
  gives None ends in an internal error.
- **R014**, low: `range.index` of a bool or of an IntEnum member that is absent
  gives the message of an int.
- **R054**, low: math.isclose and math.log(x, base) convert their arguments in
  an order or at a moment other than CPython.
- **R055**, low: math.dist asks for the iterator of q before it takes the items
  of p.
- **R154**, low: An uncaught ValueError or OverflowError of re.compile writes a
  traceback without the frames of _compiler.py and _parser.py.
- **R159**, low: The TypeError of an unknown keyword argument leaves out the
  "Did you mean" of CPython 3.13.
- **R168**, low: The checker never visits the expressions of `del` and `type`,
  so every lint is off inside them.
- **R182**, low: An example with only blank or comment lines over two lines
  passes as a test, where CPython fails it.
- **R253**, low: The limit of 1000 parameters is checked on a def alone, so a
  dataclass, a NamedTuple or a function value past it gives an invalid module.

## The compiler, left for later

- `None` as a common `Rep` with one join per name, and `names_in` with
  `named_in` in one pass (the review of 7a items 7 and 8).
- The emitter has no slot for a value of type `None`, so about 18
  `local_type(..).expect` in `emit`, the function types, the cells and
  the `Chain` treat it as a case of its own. A slot for it would also
  accept a variable or parameter of type `None`, which the compiler
  refuses today. Step 3 of the object model plan, with the
  representation of a place, is the place to decide it (the /simplify of
  step 2a, item 3).
- The flexible representation of PEP 393 (i8/i16/i32) for `str`, once
  `str` has more operations (the compiler review of 2026-11-08, item 7).
- A `str` keeps no hash, so `str_hash` runs SipHash at each call. The
  set methods that take a dict (`issubset`, `intersection`,
  `difference_update`) and `DictKeys.within` hash again the keys that
  the dict holds, and `intersect` of the views hashes each item twice.
  The general fix keeps the hash in the `str`, as CPython does (the
  /simplify of item 25, findings 14 and 15).
- A structure item, after item 26 of slice 7: a base `AnySet[T]` of `Set`
  and `FrozenSet` that takes `mixed_sets`, `mixed_set_arith` and
  `mixed_set_order` out of `lower/`; a rule that lets a parameter
  `Iter[T]` of the prelude take any iterable, which removes the wrappers
  of `fsum`, `prod`, `sumprod`, `dist`, `join` and `fromkeys`; and then
  the operators of the views and the logic of each set method as methods
  of `DictSetView` and `Set` (the /simplify of item 25, findings 16 to
  18).
- A `for` over a tuple of a fixed length, and its `count` and `index`,
  copy the tuple to a `Tuple` of the join of its items first. The cost
  is one small allocation for each run of the loop, which V8 takes well.
  If a profile shows it, the general fix is to skip a copy that does not
  escape (the review of 7b and 7c, item 7).
- A tuple of a fixed length has no `__len__`, `object_at` or other method
  of its own, so about 12 places of `lower/` test for it by hand, and
  `uniform_tuple_eq` copies both tuples to a `Tuple` of `object` to
  compare a tuple with one of another class. The general fix gives the
  tuple those methods, and lets an `__eq__` of the prelude give the
  `NotImplemented` that the prelude has now. `first` and `operator_arm`
  in `lower/special.rs` then lose their rules for a container and for a
  tuple of a fixed length (the /simplify of 7b and 7c, S18, S20 and S21).
- An empty tuple has no type of item, so `iter_from` refuses it. A
  display and a `for` skip a starred or iterated `()` by hand, but
  `s.update(())` and the other consumers still refuse it. The general fix
  passes the type of item that the consumer wants to `iter_from` (the
  /simplify of item 26, finding 10).
- Each operation on a value of a Protocol writes a function of its own,
  with an arm for each class and copy, so the module grows with the
  sites times the arms. A conversion in an arm multiplies them, so
  `round(p, q)`, with a value of a protocol in `p` and in `q`, writes a
  function of `__index__` for `q` in each arm of a number of `p`, and
  each `math` call or index of a value of a protocol writes the same
  conversion again (the /simplify of finding 26, G and K). The arm
  lowers the node of the operation again,
  and the call of a method, the call of a value, the operators and `[]`
  read the node in dozens of places. A lowering that reads from the node
  only what the checker knows, and then works on values, would let one
  function serve every site, with the site on the call, as
  `structural_func` has, and would also serve findings 27 and 31. The
  protocol also splits its values on a path beside the one of a closed
  union, so `abs`, `round`, `int` and `float` of a union `A | B` of
  classes stay refused. The arithmetic of a protocol copies the
  table of CPython in `builtins_have` and `type_error_text`, where the
  order goes to `richcompare`; arms of arithmetic in `builtin_arms`
  would leave it to `binary_op` of the prelude. An arm that does not
  lower refuses the program for a class of the program and stops it
  for another type, and arms chosen by what lowers, as `may_reach` does,
  would need no rule. About nine places ask whether an object of the program
  has `__iter__`, where one query of the class would serve. A late
  function that writes its code again leaves the functions of the old
  code, as those of `length_hint`, in the module. Each arm clones the
  node that it lowers again, where some need only its range (the
  /simplify of items 27 and 50, findings 25 to 31).
- A module of the program costs text and code that could be shared. A
  literal of ASCII could be bytes in the module, as a frame of a
  traceback is, which needs a measure of the start of the program in V8.
  The check of an import that cannot fail could go, when the imports have
  no cycle and the module binds the name outside any `if`, with care for
  a submodule and for a module that raised. Each import of `a.b.c` writes
  the loads of `a` and of `a.b`, where one function for each module would
  serve, and each read of `m.x` writes the text of its `AttributeError`,
  where one function for each name would. A module with 750 names or more
  counts its names in the hint of each missing name, where one function
  would count them (the /simplify of items 51 to 54).
- `Namespace` has a map for each kind of name, and a rule for each pair of
  them that may conflict. One map from the name to what it binds would
  have one rule, and one lookup would then follow the order of the scopes,
  which `load`, `is_variable`, `import_of` and `binds_locally` each know a
  part of (the /simplify of items 51 to 54).
- A global that may change between a test and its read has two rules. A
  module refuses the read of its own global, and tests the value of a
  variable of another module. One rule would change which programs
  compile, so it is a decision of the user (the /simplify of items 51 to
  54).
- `without_literals` in `lower/modules.rs` and `plain` in `lower/set.rs`
  both take the literals out of a type, and differ in the types that they
  enter. One function would change what the compiler accepts, also in
  `same_items` (the /simplify of items 51 to 54).
- `~` on a `bool` writes a `DeprecationWarning` in CPython 3.12 and
  later, which the compiler does not write (the plan of finding 26 of
  the /simplify of items 27 and 50).
- CPython 3.13.15 deletes `__file__` and `__cached__` before the
  traceback, so the NameError candidates change; when Debian moves past
  3.13.5, the two tests of the 750 limit and the table of globals change.
- The checker gives the type `Unknown` to a read of a place that a big
  loop assigns, as in `_parse` of `re_parser.py`, and the
  `dynamic-type` lint refuses the read. `_digits` and
  `_lookbehindgroups` take the code out of the loop (step 23 of slice 7).
- A `__hash__` of the program that returns the `hash` of a tuple stops
  the program, because the hash does not fit in the `int` of 31 bits
  (step 23 of slice 7, the `__hash__` of `Item` in `re_parser.py`).
- `a.re.compile(...)`, with the `re` that a module `a` imports, is
  refused as a name that a module imports, where CPython runs it (step
  23 of slice 7).
- A function of `math` as a value, as `map(math.sqrt, xs)`, is refused
  with "this name of math". The functions are intrinsics without a
  `def`, and each value would need a function that calls one. A function
  of `re` is a value since step 25 of the pygments port.
- A read of a variable of a module whose type is a union of types that
  the rep tells apart, as `str | list[int]`, takes no test in
  `checked_variable`. In a cycle of imports the read may find an earlier
  value of another type, as `7` before `v = 's' if c else [1, 2]`, and
  `len(a.v)` stops in a cast trap of wasm instead of the limit. A test
  of each member in `expect_type` gave false limits, since
  `member_reps` does not tell every member apart, as a tuple (step 25 of
  the pygments port).
- `Rep::I32` and `Rep::I64` go together in 12 patterns, and 100 places
  name one of them. One variant for a machine int, with its width, would
  write each pair once (the /simplify of step 23 of slice 7, finding 12).
- The lint `unsupported-sys-member` knows `sys` by the shape of the
  expression (`sys.argv`, `sys.stdin.read()`, `sys.stdout.write(s)`),
  and the compiler lowers each shape by hand. When a program needs more
  of `sys`, such as `print(file=sys.stderr)` or `readline`, the three
  streams can become `TextIO` objects of the prelude with real methods,
  and the lint by shape goes away. The cost is a new class in the
  prelude, a module attribute read as an object, and the `| MaybeNone`
  of the typeshed (the /simplify of step 24 of slice 7, finding 8).
- `int(x)`, `float(x)`, `abs(x)` and `round(x)` of a union `A | B` of
  classes with a common base are refused when only the subclasses define
  the method, such as `__int__`. The compiler holds such a value as an
  object of the base, and `split_call` takes apart only a uniform value
  (step 25 of slice 7). The split also guesses by the names `int`,
  `float`, `abs` and `round` which lowerings refuse a union, while each
  lowering tests `is_number_union` itself. The lowering of the builtin
  can split the value by type where it meets one it does not take, and
  the list of names in `split_call` goes away (the /simplify of step 25,
  finding 9).
- `note_type` takes a fixed tuple whose items have one type as
  `tuple[X, ...]` by its shape, while a read converts a tuple by
  `converts`, which also takes `tuple[int, bool]` to `tuple[int, ...]`.
  So `t = (1, True)` and then `t = tuple([1])` in a module is refused
  as a variable with values of two types. The rule can compare the reps
  by `converts`, once it says which of the two types the checker gives
  the read at the end of the module (the /simplify of step 25, finding
  8).
- `Reprs` in `compiler/src/emit/repr/mod.rs` has about 20 methods that
  only forward to `self.exc`, as `begin_try`, `catch`, `reraise`,
  `throw` and `captured`, each with a copy of the doc of the method it
  calls, and the copies drift. An accessor `exc()` can take their place,
  and the methods that also use `self.str` stay (the /simplify of step
  28, finding 2).

## The image library, left for later

- The docs page of the library, with the values that raise ValueError.
- The alignment of an odd stroke wider than 1, decided together with
  sgleam.
- A huge finite number that becomes inf mid-computation (1e308) still
  raises OverflowError in `to_svg`.
- Step 5 of the image port, in sgleam: questions 2 to 8 of
  `~/projetos/sgleam/IMAGE.md`.
- Nested `Combination` and a lazy scale node, as Racket's 2htdp does, to
  make `beside` and `scale` in a loop linear.
