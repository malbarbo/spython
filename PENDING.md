# Pending

What is open, one line each, with where its detail lives. This file is an
index: the plan or doc it cites is the source of truth. The commit that
closes an item deletes its line; the commit that opens one adds it. Checked
against the tree on 2026-11-27, at the commit that edits this line.

## Next

- **The rest of slice 7** (`plans/009-slice-7-language.md`, "O
  que a fatia entrega"): items 39, 40, 42, 45, 28 to 31, 55 and 56, and
  the `abc` and the `__future__` of item 41.
- **Slice 7b, tuples**: items 14 to 18 are done. The probe S2 of the plan
  still has to measure a tuple of a fixed length against a
  `tuple[T, ...]`. A union of tuples, as `t: tuple[int, str] |
  tuple[str, int]` or the items of `[(1, 'a'), (2, 3)]`, has no `len`,
  index, order or unpacking yet.

## Waiting on a decision (the user's)

- **Push**: `main` is 2 commits ahead of `origin/main`.

## Found on the way, not fixed

- Flaky: `re_module::the_compiled_engine_matches_random_patterns_as_cpython`
  takes about 10 s alone, at its limit of 10 s, and under the load of
  `make test` on 28 cores it failed with `"wasmtime" ... ran for more than
  10s` (`compiler/tests/run/main.rs:456`). A second run passed.

- CI installs its tools with actions, not with `flake.nix`; the Linux
  jobs could run in `nix develop` (`plans/done/011-flake-and-coverage.md`).
- The directory `/usr/lib/python3.13` of the frames that the compiler
  copies is written in each constant of `compiler/src/cpython/` and
  `lower/class.rs`, and again in `debian_layout` of
  `compiler/tests/run/main.rs`; one public constant could hold it.
- The checker refuses `f(True)` for an `int` parameter, but accepts
  `V() * True` when `__mul__` takes `n: int`; the wasmgc backend then
  refuses it with "an operator with an operand of this type".
- A method call on a union of the student's classes (`x.f()` with
  `x: A | B`) is refused with "a call of this method".
- `n = math.nan; (n,) == (n,)` gives `False`, and so does `[n] == [n]`,
  where CPython gives `True`, since a `float` has no identity in the
  compiler.
- `[i for i in ()]` is refused with "a list of this type", since the
  checker gives it the type `list[Never]`.
- `isinstance(x, tuple)` is refused with "isinstance with this class",
  for a tuple of any type.
- A tuple of the types of the fields of a `NamedTuple` has no conversion
  to a wider tuple, as `tuple[int | str, int]`, since it may be the
  `NamedTuple`; the compiler refuses it with the message of the place,
  as "an argument of this type".
- A module of the prelude has no global of its own, as `LARGEST =
  1073741823`; a call of the program that reaches the function that reads
  it fails with "a name that the module does not assign".
- The checker takes `isinstance(x, int)` for an `x` of a type variable
  for a test that never passes, so the code under it has no types;
  `percent.py` tests the type with the intrinsic `kind_of`.
- The checker keeps the narrowing of a field, as `self.ch == 46`, past a
  call of a method that assigns the field, so a later test of the field
  looks like one that never passes; `Percent.next_ch` gives the value.
- `c.xs += [1]` after a call that puts `None` in the narrowed field `c.xs`
  raises the `AttributeError` of `extend`, and CPython raises `TypeError`.
- A type variable of the prelude takes no `None`, and a function takes no
  parameter of the type `None`; `percent.py` has `step_none` and
  `percent_none` for it.
- `%` with an object of a class of the program with `__getitem__` is
  refused with "% with an object that has __getitem__", since the method
  would take the key of `%(key)` as a `str`.
- A call in the prelude has to pass every argument, since the defaults of
  a function of the prelude are not globals; `find(s, sep)` fails with "a
  call with these arguments" at the call of the program.
- A program that reads `NotImplemented`, as a `return NotImplemented` in
  `__eq__`, is refused with "a name that the module does not assign".
  Only the prelude reads it, since the compiler has no `repr` of it and a
  method of the program gives no `NotImplemented` to the protocol.
- With a declared type, the checker gives `{**d, 1: 2}` of a
  `d: dict[str, int]` the type `dict[str | int, int | str]`, with the
  keys of `d` among the values, so `f: dict[str | int, int] = {**d, 1: 2}`
  fails the check.
- A recursion that fills the stack becomes `RecursionError` under
  wasmtime only (`compiler/src/trap.rs`); deno and the browser do not
  translate the trap.
- The CLI runs wasmtime with the `drc` collector, which never frees a
  cycle of objects, as the nodes of a doubly linked list. A program that
  drops many of them ends in `MemoryError`. The `copying` collector of
  wasmtime 48 frees them, but gives a wrong result in another program.
  The way back to it is to reduce that program and report the bug.
- `operator_arm` in `compiler/src/lower/special.rs` refuses a method of
  an operator of a builtin type of the prelude whose parameter is a class
  with subclasses, since it tests a uniform operand with `IsExact`. No
  such method exists today. The range test of the class id, `IsInstance`
  with `Rep::Object(class)`, would take the subclasses too.
- A file beside the program with the name of a module that `traceback`,
  `dataclasses` or `enum` imports, as `textwrap.py` or `copy.py`, runs in
  CPython even when the program does not import it. The compiler ignores
  the file (the second review of the plan of items 51 to 54).
- A string with an invalid escape, as `"\d"`, writes a `SyntaxWarning` in
  CPython, which the compiler does not write.
- The checker refuses a `yield` in a function with a result of
  `Iterable[T]` or `object`, and a display of generator expressions
  without an annotation, as `[(x for x in xs)]`.
- `a, b = g()` of a generator is refused, and so is `a, b = (x for x in
  xs)`. `program_items` in `compiler/src/lower/unpack.rs` is the place for
  it.
- A traceback of the wasmgc backend names the main file by the path that
  the user typed, and CPython by the absolute path.
- `make check` does not run `ruff check`, `ty check`, `deno lint` or
  `deno check`, which `AGENTS.md` asks for.
- `make test-rs` takes about 4 minutes, and the default test command
  should take under one. Its slow tests have to move behind a target of
  their own.
- 44 dependencies in the `Cargo.toml` files have no comment that says why
  the project needs them.
- Three `#![allow]` cover a whole module: `clippy::unwrap_used` in
  `engine/build.rs`, `clippy::missing_safety_doc` in `wasm/src/lib.rs`,
  and `clippy::excessive_precision` in `compiler/builtins/src/gamma.rs`.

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
