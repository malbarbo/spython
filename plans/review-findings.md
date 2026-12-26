# Findings of the review of the code of 2026-12-26

This is not a plan: it is the input for the plans of the fronts of the review
(`plans/017-a-review-of-all-the-code.md`). It has 231 findings, 42 of them
bugs: 8 of high severity, 49 of medium and 174 of low. The lines are the ones of
fcb5db85.

Agents read all the code and others tried to refute each finding. One was
refuted. 41 hold only in part: "Seen" then says what is there. "Seen" and
"Proposal" are the words of the agent that checked. The bugs were run again
after that. The rest was checked only by sample, so a plan checks a finding again before it uses it, and may
refuse the proposal. It deletes a finding from this file when it closes or
refuses it, and its line of `PENDING.md`.

High is a wrong result, a crash or an internal error that an ordinary program
can meet, or a design that already made a change wrong. Medium is a wrong result
that only a rare program meets, or what costs time in most changes near it. Low
is the rest.

## Bugs

- **R001**, high, `compiler/src/lower/class.rs:5652`: A dataclass with an
  InitVar before a field binds positional arguments to the wrong parameters
  through a class value or *args.
  Also: `compiler/src/lower/class.rs:6155`,
  `compiler/src/lower/class_value.rs:645`, `compiler/src/lower/class.rs:782`.
  Seen: I ran it again. `P(1, 10, 3)` is right, while `make(P)` through type[P]
  and `P(*args)` print P(x=3, y=10) where CPython prints P(x=10, y=3), with
  exit 0 and no message. With args = [1] the TypeError names 'y' and 'scale'
  where CPython has 'scale' and 'y'. With a list field after the InitVar, `c(2,
  10, [4])` through a class value is refused as "an argument of this type",
  though CPython runs it. init_params (class.rs:5703), field_bindings (5646),
  fill_factories (5965), dataclass_replace (5869), field_params
  (class_value.rs:645) and field_values (568) each write fields, then
  init_vars, then the flags. Declared::init_order has the order of CPython,
  with the bases first, and only the merge in dataclass_form reads it. Neither
  PENDING.md nor plans/ records it.
  Proposal: Build one layout for each class, `init_layout(class)`: the
  parameters in the order of Declared::init_order without the fields with
  init=False, each with its name, rep, default and `source: Field(index) |
  InitVar(index)`, and then the flags of the factories. init_order is empty for
  a NamedTuple, which field_bindings and field_params also serve, so there the
  layout is its fields in order. init_params, field_bindings, fill_factories,
  dataclass_replace, field_params and field_values all read it. The values of
  the fields stay in the order of the struct, and __post_init__ gets the
  InitVars in the order of init_vars. Test first the class value, *args, a
  class without a decorator that inherits the __init__, a base with an InitVar
  and a subclass with fields, a factory after an InitVar, replace, and the text
  of the missing arguments.
  Joined: R110, A dataclass with an InitVar before a field binds positional
  arguments to the wrong parameters when the call goes through a class value or
  `*xs`; R002, The layout of the parameters of a dataclass __init__ (fields,
  InitVars, factory flags) is written by hand in six functions.

  ```python
  from dataclasses import InitVar, dataclass


  @dataclass
  class P:
      x: int
      scale: InitVar[int]
      y: int

      def __post_init__(self, scale: int) -> None:
          self.x *= scale


  def make(c: type[P]) -> P:
      return c(1, 10, 3)


  print(make(P))
  ```
- **R128**, high, `compiler/src/emit/mod.rs:839`: A return that a finally
  cancels inside another finally replaces the value of the outer pending
  return.
  Also: `compiler/src/emit/mod.rs:325`, `compiler/src/emit/mod.rs:615`,
  `compiler/src/emit/mod.rs:862`.
  Seen: I ran three programs: a break in the inner finally, an exception of the
  inner finally that the outer cleanup catches, and a continue with a tuple.
  CPython prints 1, 1 and (1, 'one'), and spython prints 2, 2 and (2, 'two'),
  all with exit 0 and no message. The cause is as described: Code::returned is
  one set of locals for the function, and a return inside the cleanup of the
  outer finally stores over the value that is still pending. No plan or line of
  PENDING.md records it.
  Proposal: Move the locals to Cleanup as `returned: Option<Vec<(Rep,
  LocalIdx)>>`. A Stmt::Return under a finally stores into the locals of the
  innermost cleanup. After a cleanup, finally passes the locals of the state it
  popped to leave_function, which runs the exits and then either copies them to
  the locals of the next outer cleanup and jumps to it, or loads them and
  returns. Add the three programs to compiler/tests/run/finally.rs, compared
  with CPython.

  ```python
  def f() -> int:
      try:
          return 1
      finally:
          while True:
              try:
                  return 2
              finally:
                  break


  print(f())
  ```
- **R133**, high, `cli/src/wasmgc.rs:184`: The CLI ends with 1 for every exit
  code other than 0, so `raise SystemExit(3)` and the 120 of a failed flush are
  lost.
  Also: `cli/src/wasmgc.rs:31`, `cli/src/main.rs:303`,
  `compiler/src/emit/runtime/exc.rs:1361`.
  Seen: Ran both: `raise SystemExit(3)` gives exit 1 in spython and 3 in
  CPython; SystemExit(300) gives 1 and 44; with >/dev/full the texts are equal
  and the exits are 1 and 120. wasi.ts does Deno.exit(error.code), but execute
  returns only status.success(), run maps false to ProgramFailed, and main
  gives ExitCode::FAILURE. Plan 009 (line 3901) says that the module passes the
  code of CPython in every host and restricts the divergence to wasmtime.
  Neither it nor PENDING.md records the loss in the CLI. R179 is the same
  problem.
  Proposal: execute returns the code of the process, with 128 + the signal for
  one that a signal ended. run carries it as data in
  SpythonError::ProgramFailed, with a type that has no 0, such as NonZeroU8,
  and main maps it with ExitCode::from. The interpreter behind the feature
  gives 1 there. `test` keeps the comparison with 0. Tests in cli/tests/cli.rs
  with SystemExit(3) and SystemExit(300).
  Joined: R179, The CLI turns every non-zero exit code of a compiled program
  into 1.

  ```python
  raise SystemExit(3)
  ```
- **R180**, high, `engine/src/doctests.rs:1069`: The synthetic source of the
  doctests adds 4 spaces inside a multi-line string of an example.
  Also: `engine/src/doctests.rs:927`, `engine/src/check.rs:406`.
  Seen: I ran it again: `f("""a` with `... b""")` passes in CPython and spython
  says Expected 3, Got 7, exit 1. `print("""a` with `... b""")` prints four
  spaces before `b`, and an assignment of such a string to a name fails too.
  build_synthetic_source puts four spaces before each line, and doctest_program
  gives that source to the compiler, so the value of the string changes with no
  message. A correct doctest with a string over two lines is ordinary Python.
  Nothing in plans/ or PENDING.md records it.
  Proposal: In build_synthetic_source, find the ranges of the string tokens in
  the code of the snippet, the parts of f-strings included, and write without
  the indentation each line that starts inside one.
  SyntheticLine::SyntheticBody carries the indentation of its line, and
  remap_range_within_line subtracts that in place of the constant. Correct the
  doc of SYNTHETIC_BODY_INDENT. Test `print`, `len` and an f-string over two
  lines against CPython, and a diagnostic on a line inside such an example.

  ```python
  def f(s: str) -> int:
      '''
      >>> f("""a
      ... b""")
      3
      '''
      return len(s)
  ```
- **R260**, high, `compiler/src/lower/exceptions.rs:221`: The compiler takes
  `except*` for `except`, so the program gives another result without a
  message.
  Also: `compiler/src/lower/exceptions.rs:198`,
  `compiler/tests/run/probes.rs:98`.
  Seen: I ran the program again: spython prints `ValueError` and CPython prints
  `a group`, both with exit 0. `is_star` is read nowhere in compiler/ or
  engine/. Plan 009 (lines 35, 426 and 3573) leaves `except*` out, for the
  checker to refuse in part 7k, so the intent is a refusal and not this silent
  result. `except* ValueError as e` with a read of `e` is refused only by
  accident, as "a name that the module does not assign". The probe
  `o_except_star` stops at its `ExceptionGroup`, so it does not cover the
  statement. The statement is accepted as another one, against the rule that
  what is not supported is refused.
  Proposal: In `Lowering::try_`, return `unsupported(t, "except*")` when
  `t.is_star`, before the `finally` branch. Add a test of the refusal with a
  plain `raise ValueError`, with and without `as`, and keep the probe for
  `ExceptionGroup`.

  ```python
  try:
      try:
          raise ValueError('x')
      except* ValueError:
          raise
  except ValueError:
      print('ValueError')
  except Exception:
      print('a group')
  ```
- **R271**, high, `compiler/src/lower/prelude.rs:2738`: A module-level
  comprehension that is the first to use sys.argv, re or math.hypot makes the
  globals of the prelude module hidden variables, and the program crashes.
  Also: `compiler/src/lower/comprehension.rs:268`,
  `compiler/src/lower/comprehension.rs:300`,
  `compiler/prelude/__spython_prelude__/sys.py:163`,
  `compiler/prelude/__spython_prelude__/math.py:60` and 4 more.
  Seen: Reproduced on both sides with the current binary. `print([a.upper() for
  a in sys.argv[1:]])` as the first use gives AttributeError 'NoneType' object
  has no attribute 'length', exit 1, and CPython prints []. `[math.hypot(x,
  1.0, 2.0) for x in [1.0]]` traps, a dict comprehension with it traps, `[x for
  x in re.findall('a', 'aa')]` gives AttributeError ... 'get', `{re.escape(x)
  for x in ['a.b']}` traps, and a module of the program with such a
  comprehension traps. With `print(len(sys.argv))` before, the result is right,
  and a generator expression is right. The cause is in the code:
  `load_prelude_globals` (prelude.rs:2738) takes only `scope`. With no scope,
  `with_comprehension` (comprehension.rs:268) falls back to
  `self.comprehension`, still open for the module-level code, so
  `comprehension_target` gives each global that the prelude module assigns a
  hidden variable. Neither PENDING.md nor plans/ records it. `module_handlers`
  stays in the same way, but only a bare `raise` reads it, so it has no effect
  today.
  Proposal: In `load_prelude_globals`, set aside `self.comprehension` (replace
  it with the default) and `self.module_handlers` (0) beside
  `self.scope.take()`, and put them back after the body. To keep the two from
  being missed again, join them in one struct for the state of module-level
  code, for example `ModuleCode { comprehension, handlers }`, taken and put
  back by one function that `load_prelude_globals` calls. `lower_modules` does
  not need it: it runs after the main body, with no scope, comprehension or
  handler open. Write the failing tests first, each the first use in its
  program: `sys.argv` as the iterable, `re.escape` as the element, `re.match`
  in the `if`, `math.hypot`, a set and a dict comprehension, a lambda inside a
  comprehension, and a module of the program with the comprehension.
  Joined: R037, The first call of `re` inside a comprehension of the module
  leaves the globals of the prelude without a value; R230, A comprehension of
  the module that is the first to use re or sys.argv leaves the globals of the
  prelude without a value.

  ```python
  import sys
  print([a.upper() for a in sys.argv[1:]])
  ```
- **R274**, high, `compiler/src/lower/call.rs:901`: `print(*xs)` ends in a trap
  of wasm when an item is a member of an Enum, or when it is an object and
  the program has an Enum.
  Seen: `print(*C)`, `print(*[C.A, C.B])`, `print(*list(C))` and `print(*xs)` of
  a `list[object]` end in "RuntimeError: unreachable" of wasm, where CPython
  prints the members. In a program with an Enum, `print(*[P()])` of a plain
  class ends the same way. After a `print(C.A)` or a `str(C.A)` the result is
  right. From reading the code, `print_unpacked` asks for the `str` of the classes in the type of the
  iterable, which is the list and not its items, so nothing asks for the `str`
  of the Enum. Found while checking R249.
  Proposal: Ask for the classes in the type of the items, with
  `iterated_shape`, which knows the class of an Enum.

  ```python
  from enum import Enum


  class C(Enum):
      A = 1
      B = 2


  print(*[C.A, C.B])
  ```
- **R011**, medium, `compiler/prelude/__spython_prelude__/dict.py:86`: `del
  d[k]` of an empty dict never takes the hash of the key, so an unhashable key
  raises KeyError instead of TypeError.
  Also: `compiler/prelude/__spython_prelude__/dict.py:391`.
  Seen: Ran both sides: `del d[[1]]` of an empty dict gives KeyError in spython
  and TypeError in CPython, and a `__hash__` that prints runs in CPython and
  not in spython. `d.pop(k)` and `d.pop(k, 3)` of an empty dict take no hash in
  either, so the rule in `remove` is right for `pop` alone. It takes an empty
  dict and an unhashable key or a `__hash__` with an effect, so it is rare.
  Proposal: `__delitem__` calls `self.remove_hashed(key, hash_of(key))`.
  `remove` keeps the test of `used == 0` for `pop`, `pop_or` and `pop_or_none`,
  and its docstring names `dict.pop`. Add the test with `hash` printed for
  `del` and for `pop`.

  ```python
  def f(d: dict[object, int], k: object) -> None:
      del d[k]


  f({}, [1])
  ```
- **R012**, medium, `compiler/prelude/__spython_prelude__/list.py:255`:
  `xs.remove(x)` raises IndexError when the `__eq__` that finds the item
  shortens the list.
  Also: `compiler/prelude/__spython_prelude__/list.py:250`.
  Seen: Ran both sides: spython raises IndexError: pop from empty list with
  exit 1, and CPython prints 0. `list.remove` of CPython deletes the slice
  i:i+1, clamped to the list. It takes an `__eq__` that shortens the list, so
  it is rare.
  Proposal: In `List.remove`, replace `self.pop(i)` with `if i < self.length:
  self.remove_at(i)`, with a comment that the comparison may have shortened the
  list, which CPython allows by deleting a slice. Add the test.

  ```python
  class A:
      def __eq__(self, other: object) -> bool:
          xs.clear()
          return True


  xs: list[A] = [A(), A()]
  xs.remove(A())
  print(len(xs))
  ```
- **R013**, medium, `compiler/prelude/__spython_prelude__/dict.py:445`: A
  StrEnum key does not turn a str-only dict into a general one, so a loop over
  the dict sees other items than in CPython.
  Also: `compiler/prelude/__spython_prelude__/dict.py:434`,
  `compiler/prelude/__spython_prelude__/dict.py:443`,
  `compiler/prelude/__spython_prelude__/dict.py:345`.
  Seen: Ran both sides: `d[C.A] = 10` in the loop gives ['y', 'a', 'b', 'c']
  against ['y', 'b', 'c'] of CPython. `d.setdefault(C.A, 3)` differs the same
  way. So does a dict[object, int] whose `insert` finds the key and returns. It
  takes a StrEnum key in a dict of plain str, a removed entry and an insertion
  in the middle of a loop, so it is rare.
  Proposal: Add `is_exact_str(key)`, `isinstance(key, str) and member_repr(key)
  is None`, and use it in `done`, `insert_new` and for the table of an empty
  dict. `insert` and `setdefault` move a table with `unicode` to a general one,
  by `resize(self.used * 3, False)`, before `find`, when the table is not
  empty. Test `self.unicode` first, so that a dict of other keys pays nothing.
  A dict of str pays one test at each insertion, so measure a loop of
  insertions.

  ```python
  from enum import StrEnum


  class C(StrEnum):
      A = 'a'


  d = {'x': 1, 'y': 2, 'a': 3, 'b': 4, 'c': 5}
  del d['x']
  seen: list[str] = []
  for k in d:
      seen.append(k)
      if k == 'y':
          d[C.A] = 10
  print(seen)
  ```
- **R027**, medium, `compiler/src/lower/init.rs:97`: A `return` in the __init__
  of an Enum hides the fields that it leaves without a value.
  Also: `compiler/src/lower/init.rs:290`, `compiler/src/lower/init.rs:162`,
  `compiler/src/lower/class.rs:1439`.
  Seen: Ran the program: CPython prints xx and raises AttributeError with exit
  1, and spython prints xx and 0 with exit 0. With an int field, spython stops
  with the false text 'the field 'moons' changed after the test that narrowed
  its type'. In init.rs, Stmt::Return with `init == None` stores the state in
  `returned`, and check_enum_init calls `body`, so nobody reads it. The same
  __init__ written with `if n > 1:` and no return is refused as 'an __init__ of
  an Enum that may leave a field without a value', so the early return is a
  hole in a check that exists. Only a program that fails in CPython gets the
  wrong result.
  Proposal: Make the one entry `method_body` (setter_body renamed), used by
  check_init, check_enum_init, check_post_init, may_override and the setters:
  every `return` goes to `returned`, and all_assigned runs on the meet that it
  gives. That is equivalent for check_init, since a field missing at any exit
  is missing in the meet. The match on self.init in Stmt::Return goes away. The
  test with the early return must be refused.

  ```python
  from enum import Enum


  class Planet(Enum):
      SUN = 1
      EARTH = 2

      def __init__(self, n: int) -> None:
          if n == 1:
              return
          self.label = 'x' * n


  print(Planet.EARTH.label)
  print(len(Planet.SUN.label))
  ```
- **R028**, medium, `compiler/src/lower/class.rs:1864`: A dataclass field
  annotated twice takes the options of field() from the first annotation.
  Also: `compiler/src/lower/class.rs:1872`, `compiler/src/lower/class.rs:8488`,
  `compiler/src/lower/class.rs:8498`, `compiler/src/lower/class.rs:7379`.
  Seen: I ran both programs again. spython prints `A(x=2, y=5)` and `True`, and
  CPython prints `A(y=5)` and `False`, with exit 0 on both sides.
  dataclass_form pushes `fields` once for each annotation, `checked` repeats
  the name, and declare_class_fields (class.rs:1864) and declare_init_vars
  (6062) look the node up with annotation_of, which gives the first one. Only
  options that change between the two annotations are wrong. `x: int = 1`
  followed by a bare `x: int` is already refused by the comparison with the
  checker (run), and a NamedTuple with a name annotated twice gives the result
  of CPython (run).
  Proposal: Refuse the second annotation of a name in dataclass_form, for
  example with "a dataclass field annotated twice". It is one test over
  `fields`. Keeping the node with each field would also work, but replacing the
  entry by the last annotation alone is not the rule of CPython: a later
  annotation without a value keeps the earlier default. annotation_of also
  serves the plain form and NamedTuple, so it does not simply go away.

  ```python
  from dataclasses import dataclass, field
  @dataclass
  class A:
      x: int = 1
      y: int = 5
      x: int = field(default=2, repr=False)
  print(A())
  ```
- **R029**, medium, `compiler/src/lower/class.rs:7159`: A member of an Enum
  that the body gives twice with the same value is accepted, and CPython raises
  TypeError.
  Seen: I ran it again. `A = 1` twice prints `E.A 1` with exit 0, and CPython
  raises TypeError "'A' already defined as 1" with exit 1. `RED = 'red'` and
  then `RED = auto()` in a StrEnum prints `red`, and CPython raises TypeError.
  class.rs:7159 looks only for the value and pushes the name as an alias, and
  the comparison with the checker still agrees, since it has one member. Only
  an invalid program meets it. Nothing in PENDING.md or plans/ records it.
  Proposal: In enum_members, before the search by value, refuse the statement
  when `members.iter().any(|member| member.is_named(&target.id))`, which covers
  the aliases too, with a message such as "two members of an Enum with the same
  name". Add tests for a repeated literal, for auto() and for a repeated alias.

  ```python
  from enum import Enum
  class E(Enum):
      A = 1
      A = 1
  print(E.A, len(list(E)))
  ```
- **R038**, medium, `compiler/src/lower/mod.rs:757`: A substitute is keyed by
  the range alone, so a function of the prelude lowered under it takes the
  value of the program.
  Also: `compiler/src/lower/mod.rs:3025`, `compiler/src/lower/mod.rs:3009`,
  `compiler/src/lower/prelude.rs:1421`, `compiler/src/lower/stmt.rs:581`.
  Seen: The table `substitutes` finds a node by its range, with no file.
  `prelude_copy` and `load_prelude_globals` lower code of another file in the
  middle of an expression of the program and leave the table as it is, so a
  node of the prelude at the same offset takes the value of the program. A
  comment long enough puts the two at one offset: the program ends in a trap of
  wasm ("dereferencing a null pointer") or in "the compiler made an invalid
  module", and one more character in the comment makes it right. The script
  that builds a program is: take the offset of the `s` of `len(s)` in `repr_of`
  of str.py, and pad a comment until the `x` of `repr(x)`, in `def f(k: str,
  *xs: int | str) -> None: for x in xs: print(repr(x))`, is at that offset.
  Proposal: Set the table aside in `prelude_copy` and in
  `load_prelude_globals`, as they do with `scope`. The key (File, TextRange)
  alone is not enough, since a generic function of the prelude can be lowered
  again inside itself. The struct Context of R232 closes it for good.
  Joined: R231, The table substitutes finds a node by its range without its
  file, so a function of the prelude takes a value of the program; R272, The
  table of substitutes finds a node by its range alone, so an expression of
  another file with the same range matches.
- **R039**, medium, `compiler/src/lower/mod.rs:2981`: `hold_after` reads a name
  after the arguments that follow it have run, so an argument that assigns the
  name changes it.
  Also: `compiler/src/lower/mod.rs:4098`, `compiler/src/lower/prelude.rs:378`,
  `compiler/src/lower/expr.rs:447`.
  Seen: Ran both programs. The walrus one prints `707 77` where CPython prints
  `107 17`, and the global one raises `ValueError: substring not found` where
  CPython gives 1 for `'ab'`. `hold_after` filters out the plain nodes, and
  `is_plain` takes a Name, so the read of the name happens in the arm, after
  the held nodes. The two callers are the method call on a union
  (prelude.rs:378) and the subscript of a union (expr.rs:447). It is a silent
  wrong result, but it needs a union receiver, a name and a later argument that
  assigns that name.
  Proposal: In `hold_after`, find the last node that is not plain, and hold
  every Name before it too, when the name reads a variable. A name of a class,
  a builtin or a function that the conversion of the argument lowers by itself
  stays for the arms, since it cannot be held as a value and its read has no
  order to keep, unless the program rebinds it. The names after the last held
  node also stay. Leave the test of prelude.rs:371 with `is_plain`, and correct
  the doc of `is_plain`, which speaks of the size and not of the order. Add the
  two programs and a subscript as tests.

  ```python
  class A:
      def m(self, x: int, y: int) -> int:
          return x * 100 + y


  class B:
      def m(self, x: int, y: int) -> int:
          return x * 10 + y


  def go(p: A | B, n: int) -> int:
      return p.m(n, (n := 7))


  print(go(A(), 1), go(B(), 1))
  ```
- **R052**, medium, `compiler/src/lower/prelude.rs:202`: A method that an
  IntEnum or a StrEnum overrides is not called when the static type of the
  receiver is int or str.
  Also: `compiler/src/lower/prelude.rs:338`.
  Seen: I ran the program: spython prints 3 and ABC, CPython 77 and over, both
  with exit 0. It also happens for `x.upper()` in a loop over `list[str]` that
  holds S.A, and for `x: str | int` narrowed by isinstance. A property is wrong
  too: with `real` overridden in an IntEnum, `x.real` of an `x: int` gives 5
  instead of 77, through number_property. class.rs:7079-7093 refuses only names
  of the form __x__, with a comment that a value of an IntEnum writes itself as
  an int where the class is not known. So the reason is known there but was not
  applied to ordinary methods. The section on StrEnum in plan 009 lists where
  the member is searched for and does not mention this case. The program has to
  override a method of int or str and call it through the base type, which is
  rare.
  Proposal: Short fix: where the class body of an IntEnum, IntFlag or StrEnum
  is declared (class.rs, beside 'a special method in an IntEnum'), refuse a
  method or a property whose name is in names::INT_ATTRIBUTES or
  names::STR_ATTRIBUTES. This also refuses programs that work today, such as
  `def title(self)` in a StrEnum always called on the enum type. If those
  matter, dispatch instead: when some declared enum overrides `name`,
  method_call_on and number_property, for a receiver of int or str, call a
  generated function that finds the member first and calls its method, and
  otherwise the function of the prelude. Only programs with such an override
  pay for it. Test the method and the property.

  ```python
  from enum import IntEnum

  class I(IntEnum):
      A = 5
      def bit_length(self) -> int:
          return 77

  def h(x: int) -> None:
      print(x.bit_length())

  h(I.A)
  ```
- **R053**, medium, `compiler/src/lower/prelude.rs:151`: `object.method(x)` on
  a list, dict or set runs the method of the class of x and not the one of
  object.
  Seen: Ran it: `object.__eq__(xs, ys)` and `object.__repr__(xs) == repr(xs)`
  print True and True, where CPython prints NotImplemented and False, and
  `object.__repr__` of a dict does the same. The problem is wider than
  `object`: `Exception.__str__(KeyError('a'))`,
  `LookupError.__str__(KeyError('b'))` and `BaseException.__str__(e)` with a
  KeyError print the text with quotes, where CPython prints it without, since
  the branch takes the copy of the argument and never looks at the class that
  was written. `range.__len__(r)` and `range.index(r, 1)` use the same branch
  and are right.
  Proposal: Take the branch only when the written class is the builtin type of
  `copy`: list, dict, set, frozenset, tuple, range and the iterators by their
  own names, not only the five of the finding. For an exception, look the
  method up from the class that was written and call that function directly, or
  refuse it when the class of the value may have a method of its own. Any other
  pair falls to `unsupported(call, "a call of this method")`. Test
  `object.__eq__`, `object.__repr__`, `Exception.__str__` of a KeyError and
  `range.index`.

  ```python
  def f(xs: list[int], ys: list[int]) -> None:
      print(object.__eq__(xs, ys))
      print(object.__repr__(xs) == repr(xs))
  f([1], [1])
  ```
- **R064**, medium, `compiler/src/lower/structural.rs:694`: `x in it` with a
  member of a Flag in an `Iterable` goes over the members instead of calling
  Flag.__contains__.
  Also: `compiler/src/lower/structural.rs:570`,
  `compiler/src/lower/structural.rs:600`, `compiler/src/lower/enums.rs:515`.
  Seen: Run again: has(F.A|F.B, F.A|F.B), has(F.A|F.B, F(0)), the same with
  Iterable[F] and with an IntFlag give False where CPython gives True. has(F.A,
  1) gives False where CPython raises `unsupported operand type(s) for 'in':
  'int' and 'F'`. The direct `in` is right. contains_arm has cases for str, for
  a tuple and for a copy of the prelude, and a flag falls to the arm of iter,
  which goes over the single-bit members. Nothing records it. It is medium
  because a member of a Flag passed as an Iterable and then tested with `in` is
  rare.
  Proposal: In contains_arm, before the arm of the iterator, when
  classes.get(class).flag is some, test whether x is an exact object of that
  class, compare the bits, and raise the TypeError of Flag.__contains__ for any
  other x. Take the comparison out of flag_contains into a function of two
  lowered bits that both paths call. Add members of a Flag and of an IntFlag,
  with F(0), a composite and a value of another type, to
  in_calls_the_contains_of_an_enum_class.

  ```python
  from enum import Flag
  from typing import Iterable
  class F(Flag):
      A = 1
      B = 2
  def has(items: Iterable[object], x: object) -> bool:
      return x in items
  print(has(F.A | F.B, F.A | F.B))
  ```
- **R065**, medium, `compiler/src/lower/structural.rs:568`: `index` and `count`
  that a NamedTuple defines are ignored when the value is a `Sequence`.
  Also: `compiler/src/lower/structural.rs:741`,
  `compiler/src/lower/structural.rs:795`, `compiler/src/lower/tuple.rs:166`.
  Seen: Run again: CPython prints `42 43`, `42 43` and, for the tuple[int]
  parameter, `43`. spython prints `42 43`, `0 1` and `1`, exit 0. program_arm
  (structural.rs:568) ends in `_ => return None`, and object_method sends every
  class with is_tuple to the module sequence. A NamedTuple with a field named
  `count`, passed as Sequence[int], also gives 1 for s.count(1) where CPython
  raises TypeError. PENDING.md and plans/ have nothing on it.
  Proposal: Write program_arm without a wildcard, so that each Method says
  whether a class of the program may have it, with Index and Count calling the
  method of the class. For the sibling through tuple[int], where the static
  class hides the override, the closed and simple rule is to refuse a `def` of
  index or count, and a field of that name, in a NamedTuple, beside 'a special
  method in a NamedTuple' (class.rs:7663). With the refusal the arm is not
  needed.

  ```python
  from typing import NamedTuple, Sequence
  class N(NamedTuple):
      x: int
      def index(self, v: object, a: object = 0, b: object = 9, /) -> int:
          return 42
  def f(s: Sequence[int]) -> None:
      print(s.index(1))
  f(N(1))
  ```
- **R071**, medium, `compiler/src/lower/capture.rs:69`: A nested function that
  calls itself does not raise NameError after `del` of its name.
  Also: `compiler/src/lower/capture.rs:368`,
  `compiler/src/lower/closure.rs:270`.
  Seen: I ran both programs. The one with del f prints 0 and 0 with exit 0,
  where CPython prints 0 and then a NameError with exit 1. With the del under
  an if and a try, spython prints 7 where CPython prints the NameError.
  capture.rs:69 uses !before && !own, and own (line 374) ignores self.unbound,
  which before uses one line above. The variable is in a cell already, since
  before is false, so only the check of the read is missing. A del of the name
  of a recursive inner function is rare, so medium.
  Proposal: In Walk::capture, set own: own == Some(name) &&
  !self.unbound.contains(name), and say in the doc of Found::own that no
  statement takes the value of the name. Add the two programs to the tests that
  compare with CPython. The check comes only for a name in unbound, so other
  programs keep their size.

  ```python
  def outer() -> None:
      def f(n: int) -> int:
          if n == 0:
              return 0
          return f(n - 1)
      g = f
      del f
      print(g(0))
      print(g(3))

  outer()
  ```
- **R087**, medium, `compiler/src/lower/exceptions.rs:296`: `except ():` ends
  the compiler with an internal error.
  Also: `compiler/src/lower/exceptions.rs:318`.
  Seen: I ran it again: spython panics at exceptions.rs:296 with exit 101, and
  CPython prints 1. The same panic comes with `except () as e` followed by
  another `except`. `except_reads` gives the empty `elts`, so `reduce` gives
  `None` and the `expect` fires. `isinstance` with an empty tuple already uses
  `unwrap_or(Expr::Bool(false))` (call.rs, in `isinstance`), so the code has
  the form to copy.
  Proposal: Replace the `expect` with `.unwrap_or(Expr::Bool(false))`, with a
  comment that `except ()` catches nothing. Test `except ()`, `except () as e`,
  and `except ()` followed by an `except` that catches. For `as e`, check that
  `bind_caught` takes the type `Never` of `e`; if it does not, skip the arm of
  an empty tuple.

  ```python
  def f(n: int) -> int:
      try:
          return 1 // n
      except ():
          return 0


  print(f(1))
  ```
- **R094**, medium, `compiler/src/lower/iterators.rs:396`: list, sorted and the
  other builtins that ask for a length do not call __len__ of an object that
  comes as an Iterable or an Iterator.
  Also: `compiler/src/lower/iterators.rs:387`,
  `compiler/src/lower/consumer.rs:217`, `compiler/src/lower/expr.rs:844`,
  `compiler/src/lower/expr.rs:1755` and 1 more.
  Seen: Ran both programs. list(xs) with xs: Iterable[int] prints only 'iter'
  in spython, and 'iter', 'len' in CPython. A __len__ of -1 gives [1] in
  spython and ValueError in CPython. sorted, tuple, extend, += and [*xs] of an
  Iterable[int] also skip __len__, while the same calls on a parameter of the
  class A match CPython. iter_hinted tests only has_program_method, which needs
  Rep::Object, and falls to iter_from. plans/009 (from line 4524) says that
  these consumers call __len__ and records no exception for a structural type.
  Only a __len__ with an effect or an error shows it.
  Proposal: Add Method::IterHinted to structural.rs: in structural_method it
  takes the kind and the types as Method::Iter does, in gives_items too, and in
  structural_arm the classes without a method of the program use iter_arm. In
  program_arm it calls iter_hinted's own steps: the __iter__, program_iter, and
  length_hint when the class has __len__. iter_hinted uses it for a uniform
  value with a structure of kind Iterable or Iterator. Extend the test in
  user_iterators.rs with list, sorted, extend and [*xs] on Iterable[int], and
  with an Iterator[int].

  ```python
  from typing import Iterable, Iterator


  class A:
      def __iter__(self) -> Iterator[int]:
          print('iter')
          return iter([1, 2])

      def __len__(self) -> int:
          print('len')
          return 2


  def f(xs: Iterable[int]) -> list[int]:
      return list(xs)


  print(f(A()))
  ```
- **R095**, medium, `compiler/src/lower/consumer.rs:48`: sum(xs, start) with a
  str start drops the call of iter on xs.
  Also: `compiler/src/lower/consumer.rs:43`.
  Seen: I ran the program again: CPython prints `iter` and then the TypeError,
  and spython prints only the TypeError. With an `__iter__` that raises
  ValueError, CPython gives the ValueError and spython gives the TypeError. In
  consumer.rs:46 to 51 the arm of `Rep::Str` returns without using `it`. The
  body of a generator does not run in CPython either, so the comment is right
  on that part, and a generator expression over `range(g(3))` gives the same
  output in both. Only an `__iter__` of the program with an effect or an
  exception shows the bug, in a call that fails anyway, so it is rare.
  Proposal: In the arm of `Rep::Str`, hold `start` in `stmts`, push
  `Stmt::Expr(it)`, and then call `sum_str` with the held start. The comment
  says that CPython calls `iter`, then looks at the start, and never runs the
  iterator. Add both programs to the tests of the consumers.

  ```python
  from typing import Iterator


  class C:
      def __iter__(self) -> Iterator[str]:
          print('iter')
          return iter(['a'])


  try:
      print(sum(C(), ''))
  except TypeError as e:
      print(e)
  ```
- **R096**, medium, `compiler/src/lower/closure.rs:110`: A def inside a
  function with the name of a parameter or of another variable ends in an
  internal error.
  Also: `compiler/src/lower/mod.rs:2276`.
  Seen: I ran the program again: CPython prints 4, and spython panics at
  closure.rs:110 with exit 101. I also ran `g = None` before `if c: def g()`,
  `def args()` in a function with `*args`, and a `def` repeated with another
  signature inside an `if`. All three end in the same panic, and CPython runs
  them. `declare_inner` (mod.rs:2276) passes `Rep::Func` through the join of
  `declare_var`, and `inner_def` takes the joined rep for a function. A read
  already gets its own type from `inner_defs` (mod.rs:3402, and call.rs:473 for
  the callee), so a uniform variable can be narrowed. PENDING.md and plans/
  have nothing on it.
  Proposal: In `inner_def`, take the `FuncTypeId` from `inner_defs` by the id
  of the def, not from the rep of the variable. Convert the `Expr::Closure` to
  the rep of the variable, as an assignment does, and return `unsupported(def,
  "a variable with values of two types")` when it does not convert. Tests: a
  parameter, `*args`, a `None` before the def, a def under an `if`, and two
  defs of different types with one name. Compare each with CPython.

  ```python
  def f(a: int) -> int:
      def a() -> int:
          return 4

      return a()


  print(f(1))
  ```
- **R111**, medium, `compiler/src/lower/percent.rs:39`: `str % a` ignores a
  `__getitem__` that only a subclass of the static class of `a` defines.
  Also: `compiler/src/lower/percent.rs:136`,
  `compiler/src/lower/percent.rs:208`.
  Seen: Ran it: `h(B())` with `a: A` raises `TypeError: format requires a
  mapping`, and so does `a: A | None`, where CPython prints 3 and `a: A | int`
  works. `percent` computes `own` with the descendants, and the arm of
  `Rep::Object(class)` ignores it. `percent_union_body` for
  `ObjectOrNone(class)` also goes to `percent_object` with the static class,
  which asks `program_method` of the base alone. It is a wrong result, in a
  program where only a subclass has `__getitem__` and the object is the right
  side of a `%`.
  Proposal: In `percent`, keep the direct arm of `Rep::Object(class)` when
  `class` is in `own` or `own` is empty, and send the rest to `percent_union`.
  In `percent_union_body`, for `ObjectOrNone(class)`, keep the test of None
  first, then use the direct call under the same condition and otherwise the
  `try_switch` over `own` that ends in `percent_one`. Test `A`, `A | None`, a
  template with `%(key)s` and one without a key.

  ```python
  class A:
      pass


  class B(A):
      def __getitem__(self, k: str) -> int:
          return len(k)


  def h(a: A) -> str:
      return "%(abc)s" % a


  print(h(B()))
  ```
- **R112**, medium, in part, `compiler/src/lower/enums.rs:454`: `&`, `|` and
  `^` of a `bool` or an `IntEnum` member on the left and an `IntFlag` on the
  right give a member of the flag, not an `int`.
  Also: `compiler/src/lower/expr.rs:2788`.
  Seen: I ran the program again: spython gives `<P.X: 1> <P.X: 1> <P.R|X: 5>`
  and CPython gives `1 1 5`. The static case is real, but the proposed fix is
  not enough. With `def f(a: int): print(repr(a | P.R))`, `f(True)` and
  `f(N.ONE)` print `<P.R|X: 5>` in spython and `5` in CPython, though this path
  already goes through `int_flag_binary`. The reason is that `int_flag_binary`
  starts from `plain`, which calls `binary`, and `binary` goes back to
  `flag_binary` because the right node is a flag. So sending more cases to
  `int_flag_binary` keeps the wrong result as its default arm.
  Proposal: Put the rule in `flag_binary`, which `plain` reaches too. When the
  left node is not a flag and the class is an `IntFlag`, a left operand of rep
  `Bool`, or of the type of another `IntEnum`, gives the plain `Expr::Bits` as
  an `int`. Any other left operand that may hold a `bool` or a member at run
  time is held and tested with `exact_int`, which picks the flag member or the
  plain bits. The checker types `a | P.R` of an `a: int` as `P`, so check what
  a later read does with a plain `int` there, and stop with a limit if it
  cannot be represented. Tests: `True & P.X`, `N.ONE | P.R`, the same through
  an `int` parameter, and the augmented forms.

  ```python
  from enum import IntEnum, IntFlag


  class P(IntFlag):
      R = 4
      X = 1


  class N(IntEnum):
      ONE = 1


  print(repr(True & P.X), repr(False ^ P.X), repr(N.ONE | P.R))
  ```
- **R129**, medium, `compiler/src/spread.rs:100`: spread::widest overflows the
  stack on a NamedTuple whose field has its own class.
  Also: `compiler/src/spread.rs:27`, `compiler/src/spread.rs:310`,
  `compiler/src/spread.rs:361`.
  Seen: Run again: the program with n: "N" aborts with 'has overflowed its
  stack', exit 134, and CPython prints ok. The mutual case A/B aborts too, and
  so does a program whose function has a local or a loop variable of N, through
  tuple_vars. widest recurses with no test of the path. With n: "N | None" the
  rep is ObjectOrNone, which tuple_class does not take, and the program runs
  right. A NamedTuple with a direct field of its own class can have no finite
  value, so only a rare program has one, but the abort has no message.
  Proposal: Give widest the path of the classes that it is inside and give None
  for a field whose class is in the path, in all three callers: spread,
  tuple_vars and Reads::form. meet already handles a None on either side. Check
  Lowering::unset (tuple.rs:526) as well, which recurses over the fields of a
  fixed tuple in the same way. Add the direct, the mutual and the
  local-variable case as tests.

  ```python
  from typing import NamedTuple


  class N(NamedTuple):
      v: int
      n: "N"


  def f(n: N) -> N:
      return n


  print("ok")
  ```
- **R143**, medium, `compiler/src/trap.rs:56`: A program that a trap stops
  loses all that it wrote to stdout and stderr before the trap.
  Also: `cli/src/wasmgc.rs:177`, `compiler/runner/wasi.ts:235`,
  `compiler/tests/run/main.rs:768`.
  Seen: Run again: print('out') and then [0] * 200000000 gives an empty stdout
  and MemoryError. With 20000 printed lines before it, the output is cut in the
  middle of line 19634. The 900-parameter recursion loses 'out' and the flushed
  line 'a line' of stderr. wasi.ts writes the trap line and exits with no
  flush, and execute writes the traceback in place of the whole stderr. An
  ordinary deep recursion is right, since the compiler raises that
  RecursionError itself. The doc of runs_out_of_memory describes the loss as
  what wasmtime does, not as a choice, and the plans have nothing on it. A trap
  needs an array too large or very large frames, so I put it at medium, though
  the loss is silent.
  Proposal: Export flush_io from the module and have wasi.ts call it before the
  trap line, ignoring its error, and start that line with a newline of its own
  when needed. Today a stderr that ends without a newline would also hide the
  trap line from runner_trap, which reads the last line. trap.rs returns the
  text before the trap line with the traceback, and the CLI and with_traceback
  write both. The tests of runs_out_of_memory run in wasmtime with --invoke
  _start, which cannot call the export after a trap, so they keep the empty
  stdout; the new behavior gets tests in deno, one for an array too large and
  one in recursion.rs for the full stack.

  ```python
  print('out')
  xs = [0] * 200000000
  print(len(xs))
  ```
- **R144**, medium, `compiler/src/cpython/constants.rs:175`: 0 << n with n of
  128 or more is no constant, so a set display with it has another order than
  in CPython.
  Seen: I ran it: `{0 << 200, 40, 8, 16, 32}` prints {0, 32, 8, 40, 16} in
  spython and {0, 32, 16, 8, 40} in CPython. With 0 << 100 and with 0 >> 200
  both agree. The code skips the size test for a left operand of 0 and then
  calls i128 checked_shl, which is None from 128 on. It is a wrong result that
  only a rare program meets.
  Proposal: In the LShift arm, return None for b < 0, then
  Some(Constant::Int(0)) for a == 0, and only then test the bits against
  MAX_INT_BITS and shift. Add the program to tests/run/set.rs, compared with
  CPython.

  ```python
  print({0 << 200, 40, 8, 16, 32})
  ```
- **R158**, medium, `compiler/prelude/__spython_prelude__/percent.py:421`:
  `%d`, `%x`, `%c` and `%f` of an object with `__int__`, `__index__` or
  `__float__` raise TypeError.
  Also: `compiler/prelude/__spython_prelude__/percent.py:493`,
  `compiler/prelude/__spython_prelude__/percent.py:503`.
  Seen: Ran both sides, and also with a parameter of `object`: `%d`, `%x`, `%c`
  and `%f` of an object with `__int__`, `__index__` or `__float__` raise
  TypeError in spython and give 8, 7, \x07 and 2.500000 in CPython. `%d` and
  `%f` also take `__index__`. PENDING.md and the plans do not record it. The
  proposal is wrong in one point: `int(x)` and `float(x)` of a uniform value
  that may be an object do not exist. In lower/call.rs `Rep::Uniform` runs only
  for a union of numbers, and `number_of` in index.rs takes a value of
  `Rep::Object` alone. The checker also refuses `int(x)` of a type variable or
  of an `object`.
  Proposal: Add to the prelude an intrinsic that gives the number of any value
  by a list of methods, a late function with one arm for each class of the
  program that has one, built on `number_of`, and that says when there is none.
  In the last branch of `give`, when the value of a numeric conversion is
  wanted, use `__index__` for o, x, X and c, `__int__` and then `__index__` for
  d, i and u, and `__float__` and then `__index__` for the float ones, then
  call `give_int` or `give_float`. The TypeError stays for a class with none,
  and `[%*d]` keeps `* wants int`. Until then, refuse in `Lowering::percent` an
  operand of a class with one of these methods.

  ```python
  class I:
      def __index__(self) -> int:
          return 7
      def __int__(self) -> int:
          return 8
  class F:
      def __float__(self) -> float:
          return 2.5
  print("%d" % I())
  print("%f" % F())
  ```
- **R181**, medium, `engine/src/doctests.rs:413`: `spython test` runs the
  docstring of a definition that does not exist, against another definition of
  the same name.
  Also: `engine/src/doctests.rs:372`, `engine/src/doctest_runner.py:211`.
  Seen: I ran it again: with try/else, CPython exits 0 with no output and
  spython reports one failure and exits 1. A single `def g` with a doctest
  under an `if` that did not run gives `NameError: name 'g' is not defined`,
  exit 1, where CPython exits 0. Two plain definitions of `f` in a row fail the
  same way. The commit of the runner (50681f4c) weighs decorators without wraps
  and the setters of a property, and no plan or item of PENDING.md has this
  case. The smaller step of the proposal is worse. A lint for a repeated
  qualified name refuses the getter and the setter of a property, which
  cli/tests/doctests/doctest_lost_docstring.py covers on purpose, and it
  refuses the module with a fallback that should pass.
  Proposal: Decide when the module runs. For each docstring of a definition
  under an `if`, a `try`, a loop or a `match`, or whose qualified name another
  definition of the same scope binds again, the module of the tests sets a flag
  when the `def` or the `class` runs. The report skips a docstring whose
  definition did not run, and one that a later plain definition replaced. The
  accessors of a property and the definitions that a decorator wraps keep
  running, as the commit chose. Do not add the lint. Compare the programs with
  `python3 -m doctest` in a test.

  ```python
  try:
      n = int('x')
  except ValueError:
      def f() -> int:
          """
          >>> f()
          2
          """
          return 2
  else:
      def f() -> int:
          """
          >>> f()
          1
          """
          return 1
  ```
- **R254**, medium, `compiler/src/lower/expr.rs:195`: A long expression
  overflows the stack of the compiler, which aborts without a message.
  Also: `compiler/src/lower/expr.rs:371`, `cli/src/main.rs:229`.
  Seen: I ran it again. With 1000 terms spython overflows its stack and aborts
  with exit 134, and CPython prints 1000. 1500 `str` literals joined with `+`
  abort too. The thresholds depend on the stack of the shell: here `ulimit -s`
  is 16 MB, so 600 terms and 400 chained calls pass, which fits the finding's
  failures at 8 MB. Nothing in cli/, engine/ or compiler/ sets the size of a
  stack. PENDING.md has only the recursive type alias, which is another cause.
  An abort with no message breaks the rule that a failure says what failed.
  Only the debug binary was tested.
  Proposal: Run the check and the compile of the CLI in a thread with a fixed
  large stack, so the limit does not depend on `ulimit` or on the platform.
  Count the depth in `Lowering::expr` and refuse over a limit with
  `unsupported`. Choose the limit from a measure of the debug build that also
  covers the emit, which recurses over the same `Expr`, and the drop of the
  tree. Add tests with 1000 terms and 400 chained calls, and one over the limit
  that is refused.
- **R273**, medium, `compiler/src/lower/tuple.rs`: A comparison in a chain
  whose middle operand is a call that gives None ends in an internal error.
  Also: `compiler/src/emit/mod.rs:2650`.
  Seen: spython panics at emit/mod.rs:2650, "an operand has a value", with exit
  101, where CPython prints n and True. Only `special_compare` turns an operand
  of None into a uniform value; the loops of `tuple_compare` and `union_chain`
  do not. Found while checking R048.
  Proposal: The one `chain` of R048, which owns the coercion of an operand of
  None.

  ```python
  def n() -> None:
      print('n')


  def f(u: tuple[int, int]) -> bool:
      return u != n() != u


  print(f((1, 2)))
  ```
- **R014**, low, `compiler/prelude/__spython_prelude__/range.py:51`:
  `range.index` of a bool or of an IntEnum member that is absent gives the
  message of an int.
  Also: `compiler/prelude/__spython_prelude__/range.py:70`.
  Seen: Ran both sides: `range(2, 5).index(True)` says '1 is not in range'
  against 'True is not in range', and an absent IntEnum member gives '9 is not
  in range', or '<E.A: 9> is not in range' through a Sequence, against
  'sequence.index(x): x not in sequence'. The same happens inside a function
  with `x: int` that gets a bool or a member. The exception and every value
  found are the same; only the message differs.
  Proposal: In `index_object`, send a value with `is_int_member(x)` to the
  generic search and message. Have the lowering of `r.index(x)` call
  `index_object` with the argument as a uniform value, unless the argument is
  known to be a plain int, as a literal or an arithmetic result: a parameter
  `x: int` may hold a bool or a member, so the static type `int` is not enough.
  Correct the docstring of `contains_object` to say 'an exact `int` or a
  `bool`'.

  ```python
  try:
      print(range(2, 5).index(True))
  except ValueError as e:
      print(e)
  ```
- **R054**, low, `compiler/src/lower/math.rs:100`: math.isclose and math.log(x,
  base) convert their arguments in an order or at a moment other than CPython.
  Also: `compiler/src/lower/math.rs:160`.
  Seen: Ran it. isclose with abs_tol before rel_tol prints 'float abs', 'float
  rel' in spython and 'float rel', 'float abs' in CPython. math.log(0.0,
  P('base')) prints 'float base' before the error, and CPython never converts
  the base. With a __float__ that raises KeyError, math.log(-1.0, P()) ends in
  KeyError in spython and in ValueError in CPython.
  Proposal: IsClose: hold the values of the keywords in the order of the
  source, and convert them as two fields, rel and abs. A swap of the two
  expressions alone is wrong, since after_operands holds the operands only when
  one before the last converts, so it would change the order in which plain
  arguments run. log: hold the values of x and of base, then convert x and take
  its log, and only then convert base and take its log, as a division of two
  calls of log with the ZeroDivisionError of CPython. Tests with the programs
  above.

  ```python
  import math

  class P:
      def __init__(self, n: str) -> None:
          self.n = n

      def __float__(self) -> float:
          print('float', self.n)
          return 1.0

  print(math.isclose(1.0, 1.0, abs_tol=P('abs'), rel_tol=P('rel')))
  ```
- **R055**, low, `compiler/src/lower/math.rs:215`: math.dist asks for the
  iterator of q before it takes the items of p.
  Seen: Ran it. CPython prints iter p, item p, item p, iter q, item q, item q,
  and spython prints iter p, iter q, then the items. The comment of two_iters
  claims the order of CPython for both functions, and it holds only for
  sumprod. Also, PySequence_Tuple asks for the length: with a class that has
  __iter__ and __len__, CPython prints iter p, len p, iter q, len q, and
  spython prints only the two iters.
  Proposal: Give `dist` its own lowering: hold the values of p and q, then make
  the list of the items of p and then the one of q with items_list of
  consumer.rs, which uses iter_hinted and so calls __len__ too. `dist` of
  math.py takes the two lists. two_iters stays for sumprod, without the
  parameter `name`. Test with a class with __len__.

  ```python
  import math

  class Items:
      def __init__(self, n: str) -> None:
          self.n = n
          self.i = 0
      def __iter__(self) -> 'Items':
          print('iter', self.n)
          return self
      def __next__(self) -> float:
          if self.i == 2:
              raise StopIteration
          self.i += 1
          print('item', self.n)
          return 1.0

  print(math.dist(Items('p'), Items('q')))
  ```
- **R154**, low, `compiler/prelude/__spython_prelude__/re.py:303`: An uncaught
  ValueError or OverflowError of re.compile writes a traceback without the
  frames of _compiler.py and _parser.py.
  Also: `compiler/prelude/__spython_prelude__/re_parser.py:1067`,
  `compiler/prelude/__spython_prelude__/re_parser.py:1071`,
  `compiler/prelude/__spython_prelude__/re_parser.py:430`,
  `compiler/prelude/__spython_prelude__/re_constants.py:46`.
  Seen: I ran the three programs. For re.A | re.U, re.L and a{4294967295},
  spython prints the traceback without the frames of _compiler.py and
  _parser.py, while re.compile('(') stops with the limit. The exit is 1 on both
  sides and the last line is equal, so only the text of the traceback differs.
  `_compiled` in re.py:303 marks only PatternError. Plan 009 (lines 6943-6956)
  names the OverflowError and the ValueError of fix_flags as errors that must
  stop, so the code departs from the plan. No line of PENDING.md records it.
  Proposal: Smallest change that keeps the promise of the plan: put the mark of
  `parsed` on the base exception of the prelude, read by `__spython_stops__`,
  and let `_compiled` set it for PatternError, ValueError and OverflowError.
  All three then stop with the limit, also inside a chain. The real frames for
  the two ValueErrors (compile 748, parse 981, fix_flags 958 and 962) can come
  after that as an improvement, since their path is fixed. Do not use a
  subclass of OverflowError for the mark, since type(e) would show it. Add the
  three programs beside the test at re_module.rs:282.

  ```python
  import re

  re.compile("a", re.A | re.U)
  ```
- **R159**, low, `compiler/prelude/__spython_prelude__/calls.py:12`: The
  TypeError of an unknown keyword argument leaves out the "Did you mean" of
  CPython 3.13.
  Also: `compiler/prelude/__spython_prelude__/calls.py:171`,
  `compiler/src/lower/class_value.rs:850`.
  Seen: Ran both sides: CPython adds ". Did you mean 'name'?" to str(e) and to
  the last line of the traceback, for a function, a method, a keyword-only
  parameter and P(**kw); spython never does. No plan or line of PENDING.md
  records the omission (plan 009 speaks of suggestions only for NameError,
  AttributeError and ImportError). Only the message differs, so low. CPython
  also offers `self`: `P(**{'slf': 1})` gives "Did you mean 'self'?", and it
  leaves out the positional-only names.
  Proposal: Give `unexpected_keyword` a third parameter with
  `p.names[p.positional_only:]`, the keyword-only names included and `self` too
  for a method, and add a prelude function with the rule of `suggest.rs` (UTF-8
  bytes, 40 bytes, 750 candidates, a case costs 1), with a test against
  CPython. In `binding_error` of class_value.rs both sides are known, so pass a
  list with 'self' before `by_place` and `params.keyword`, or compute the text
  with `suggest::distance`.

  ```python
  def f(name: int = 0, other: int = 1) -> int:
      return name + other
  def go(kw: dict[str, int]) -> None:
      try:
          print(f(**kw))
      except TypeError as e:
          print(e)
  go({"nam": 1})
  ```
- **R168**, low, `engine/src/checker.rs:2090`: The checker never visits the
  expressions of `del` and `type`, so every lint is off inside them.
  Also: `engine/src/checker.rs:2095`, `engine/src/checker.rs:2099`,
  `engine/src/checker.rs:1969`.
  Seen: The last arm of visit_stmt has Delete and TypeAlias under "no
  sub-expressions to recurse into". In runs, `del d[a is b]` passes the check
  and stops when it runs with "is between two values that CPython may share".
  `del d[x ** y]` passes float-exponent and stops with the message about a
  complex. `type L = list` and `def f[T: list]` pass, where the same `list` in
  a parameter is an error. In the runs the compiler ended with a message that
  says why, or with the right result, so nothing is silently wrong. A read of
  an item of the alias is still caught, as dynamic-type far from its line.
  Proposal: Give Stmt::Delete an arm that reports the level under 5 and then
  calls visit_assign_target_subexprs on each target. Give Stmt::TypeAlias an
  arm that checks its value as an annotation, and check the bounds, the
  constraints and the defaults of the type_params of a function, a class and an
  alias the same way. Leave in the last arm only the statements without
  expressions. Test `del d[a is b]`, `type L = list`, `def f[T: list]` and a
  recursive alias.

  ```python
  def f(d: dict[bool, int], a: int, b: int) -> None:
      del d[a is b]


  e: dict[bool, int] = {True: 1, False: 2}
  f(e, 100000000, 10 ** 8)
  print(e)
  ```
- **R182**, low, `engine/src/doctests.rs:747`: An example with only blank or
  comment lines over two lines passes as a test, where CPython fails it.
  Also: `engine/src/doctests.rs:823`, `engine/src/doctests.rs:1065`.
  Seen: I ran `>>> # a` followed by `... # b`, and an empty `>>>` followed by
  two lines `...`. CPython fails each with a SyntaxError and exits 1, and
  spython counts each one as a success and exits 0. is_blank_or_comment takes
  only a source of one line, as the regular expression of the stdlib, so the
  source stays an example, and the body of the function has nothing to run.
  Proposal: In parse_doc, when every line of a source of more than one line is
  blank or a comment, report it: EmptyPrompt when all are blank, and a kind of
  its own for comments, whose message says that the example has no statement.
  Take the branch with `pass` out of build_synthetic_source after a check that
  no snippet can then be empty, and change the tests that give it one.

  ```python
  def f() -> int:
      """
      >>> # a
      ... # b
      >>> f()
      1
      """
      return 1
  ```
- **R253**, low, `compiler/src/lower/mod.rs:2330`: The limit of 1000 parameters
  is checked on a def alone, so a dataclass, a NamedTuple or a function value
  past it gives an invalid module.
  Also: `compiler/src/lower/mod.rs:3180`, `compiler/src/lower/mod.rs:3877`,
  `compiler/src/lower/class.rs:6313`, `compiler/src/lower/class.rs:5613` and 3
  more.
  Seen: Ran the three programs. A dataclass of 1001 fields, a NamedTuple of
  1100 and `g = f; g()` with 1000 parameters all end in "the compiler made an
  invalid module: function params size is out of bounds", where CPython prints
  7, 7 and 999. Only `signature_of` tests MAX_PARAMS for a refusal, and
  call.rs:759 uses it to choose the general path of `*args`. It is a failure
  with a message and never a wrong result, and only for a function of a
  thousand parameters.
  Proposal: Refuse with a range where the node is known: the number of fields
  in the declaration of a dataclass or a NamedTuple (`class_init` and
  `reinit`), and `MAX_PARAMS - 1` where a def becomes a function value or an
  inner function, since its code takes the struct as one more parameter. Making
  `reserve_with` return a Result would reach about 50 callers with few
  parameters; an assertion there that names the count is enough. Extend the
  test in functions.rs with the three cases.

## Interfaces

- **R008**, low, `compiler/src/lower/class.rs:3786`: A complete Switch is made
  by a pattern match that sets a flag on the Stmt that try_switch gives.
  Also: `compiler/src/lower/class.rs:4523`, `compiler/src/lower/class.rs:8405`,
  `compiler/src/lower/protocol.rs:976`, `compiler/src/lower/index.rs:103`.
  Proposal: Give switch and try_switch a parameter such as `rest: Rest { Falls,
  Unreachable }`, or add try_complete_switch and complete_switch, that build
  the Stmt::Switch with its flag. The four callers drop the match, and
  dispatch_body chooses the form from `default` before it builds the switch.
- **R019**, low, `compiler/prelude/__spython_prelude__/iterators.py:18`: The
  base `Iter.next` gives an ended iterator, so a subclass that lacks `next` is
  an empty iterator in silence.
  Also: `compiler/prelude/__spython_prelude__/iterators.py:39`,
  `compiler/prelude/__spython_prelude__/iterators.py:395`,
  `compiler/prelude/__spython_prelude__/iterators.py:602`,
  `compiler/prelude/__spython_prelude__/dict.py:511` and 1 more.
  Proposal: The body of `Iter.next` and of `Iter.type_name` becomes `raise
  NotImplementedError`. Each copy of Iter then has a body that raises, so check
  the size gate of the small programs; if it grows too much, `stop` with a
  message serves too.
- **R043**, low, `compiler/src/lower/mod.rs:96`: The doctests go into `lower`
  as a tuple of three values whose doc names two, though the struct `Tests` has
  them.
  Also: `compiler/src/lower/mod.rs:109`, `compiler/src/lower/mod.rs:90`,
  `compiler/src/lower/mod.rs:146`, `compiler/src/lib.rs:207`.
  Proposal: A `TestInput<'a> { docstrings, copies, verbose }` with a doc for
  each field, built by compile_tests, taken by lower as Option<TestInput>, and
  held by Tests beside its three variables.
- **R140**, low, `compiler/src/emit/module/builtins.rs:149`: The linker of the
  builtins ignores a table and an indirect call instead of refusing them.
  Also: `compiler/src/emit/module/builtins.rs:132`,
  `compiler/src/emit/module/builtins.rs:174`,
  `compiler/src/emit/module/builtins.rs:273`.
  Proposal: In Library::parse, panic on Payload::ElementSection with
  "builtins.wasm calls no function through a table". Do not panic on the table
  section, since the Rust linker may emit an empty one. Override
  Relink::table_index with a panic, as data_index does.
- **R145**, low, `compiler/src/trap.rs:31`: Module gives one method per kind of
  trap, and every caller has to chain the two.
  Also: `compiler/src/trap.rs:43`, `cli/src/wasmgc.rs:177`,
  `compiler/tests/run/main.rs:186`, `compiler/src/lib.rs:68`.
  Proposal: One Module::trap_traceback(&self, stderr) -> Option<String>, with a
  method of Trap that gives its Message. Remove the two methods and the two
  parameters, and update the docs of RUNNER in lib.rs and of with_traceback. Do
  it with R143, which changes the same interface.
- **R186**, low, `cli/src/wasmgc.rs:108`: A refusal inside a doctest has no
  line, since the engine drops the map that would give it, and the CLI guesses
  that it is a doctest.
  Also: `cli/src/wasmgc.rs:119`, `engine/src/check.rs:454`,
  `engine/src/check.rs:535`.
  Proposal: Keep the SyntheticMap and the snippets in DoctestProgram, and offer
  the place in the original file for an offset of the synthetic source, with
  the code that remap_diagnostics uses (the whole docstring when the snippet is
  not `exact`). `test` passes that to compile_error, which prints
  path:line:column. A read that fails becomes an error of its own.
- **R217**, low, `compiler/src/emit/mod.rs:6`: Some 35 functions of lower are
  visible to other files without a user there, and all of emit::module is open
  to the crate for CodeMap alone.
  Also: `compiler/src/emit/module.rs:27`, `compiler/src/emit/repr/mod.rs:65`,
  `compiler/src/emit/repr/mod.rs:172`, `compiler/src/emit/runtime/host.rs:34`
  and 40 more.
  Proposal: Make the listed functions private to their files. Make `mod module`
  private to emit, re-export only CodeMap from emit, and give CodeMap a method
  for the site of an offset and one that tells whether an offset is in the
  frame of the module, which trap.rs calls. Narrow the rest of emit from
  pub(crate) only where a line is touched anyway.
- **R255**, low, `compiler/runner/wasi.ts:222`: The compiler's own bugs end in
  three ways, and a trap of wasm looks like the failure of the program.
  Also: `cli/src/wasmgc.rs:124`, `cli/src/wasmgc.rs:176`,
  `compiler/src/trap.rs:62`, `engine/src/panic.rs:6`.
  Proposal: In wasi.ts, write a `wasm trap:` line of a third kind with the
  message of V8 for any other WebAssembly.RuntimeError, and read it in trap.rs
  as a kind with that text. Add SpythonError::Internal(String), used for it and
  for Error::Invalid, printed by a function taken out of
  engine::panic::add_handler, with an exit code other than 1. Do not give the
  internal error to a full stack or a large array whose traceback cannot be
  built: those are failures of the program, and today their raw `wasm trap:`
  line goes to the user, so they need a message of their own.

## Where the code lives

- **R005**, medium, `compiler/src/lower/class.rs:4888`: The methods that the
  decorator of a dataclass writes are scattered through class.rs between the
  code of every other class.
  Also: `compiler/src/lower/class.rs:5031`, `compiler/src/lower/class.rs:5564`,
  `compiler/src/lower/class.rs:5643`, `compiler/src/lower/class.rs:5764` and 6
  more.
  Seen: dataclass_repr, the dataclass_line and dataclass_site text,
  init_params, reinit, class_init, inherited_init, fill_factories,
  post_init_call, replace, declare_init_vars, check_post_init_*, dataclass_form
  and field_spec are spread between lines 1864 and 7520 of an 8622-line file,
  among code for every class. field_values, field_params and
  has_keyword_only_fields of the same __init__ are in class_value.rs:555-670.
  The wrong order of the InitVars (R001) sits in both files, in init_params and
  field_bindings and again in field_params. The claim that class.rs had it
  right is not exact: only the direct call is right, since the checker binds it
  by name.
  Proposal: Make lower/dataclass.rs with the functions named, plus
  declare_init_vars, check_post_init_of, check_post_init_params, fields_where,
  left_alone, the defaults (class_value, class_values), factory_class,
  factory_value, Options and FieldOptions, and with field_values, field_params
  and has_keyword_only_fields from class_value.rs. Do it after the fix of R001,
  so that the layout of the parameters moves as one piece.
- **R199**, medium, `compiler/src/lower/class.rs:1`: class.rs (8622 lines) and
  mod.rs (4202 lines) hold most subjects of the lowering, so the file name no
  longer says where code is: proposed layout of lower/.
  Also: `compiler/src/lower/mod.rs:1`, `compiler/src/lower/expr.rs:1`,
  `compiler/src/lower/prelude.rs:1`, `compiler/src/lower/call.rs:1` and 2 more.
  Seen: wc gives class.rs 8622 lines, mod.rs 4202, expr.rs 3616, prelude.rs
  2850, call.rs 1954, special.rs 1855 and tuple.rs 1631. Plan 003 says that
  lower/ has one file for each subject. class.rs has the table of the classes,
  their declaration, attributes, slots, repr, calls, __init__, __eq__ and
  TypedDict, all as methods of Lowering. No plan records the size of the file
  as a choice. A move does not change the emitted bytes.
  Proposal: The layout as a guide, one commit for each file that moves, with
  the bytes of the corpus compared. Start with class/, since it is the largest:
  table, form, declare, attribute, init, call, text, eq. A method used from a
  sibling file needs pub(super) or pub(in crate::lower). Decide the small
  files, such as typed_dict or op, when the code is there, and take the numbers
  of lines as estimates. Do it after the bugs, and before the changes of types
  of 31 and 218.
- **R202**, medium, `compiler/src/lower/mod.rs:3276`: The choice of a rep, its
  conversions and its join are spread over mod.rs, class.rs, expr.rs,
  prelude.rs and vars.rs.
  Also: `compiler/src/lower/mod.rs:3106`, `compiler/src/lower/mod.rs:3254`,
  `compiler/src/lower/mod.rs:3456`, `compiler/src/lower/mod.rs:3494` and 12
  more.
  Seen: mod.rs has 4202 lines. `rep_of`, `value_rep`, the func types, the
  arrays, `in_uniform`, `list_class`, `coerce`, `convert`, `narrows_to`,
  `holds`, `join`, `common_class`, `either` and `join_all` stand in it between
  `reserve`/`define`, sites and `hold_after`, while `as_rep`, `expect_type`,
  `narrowed` and `or_none_conversion` are in four other files. `holds` ends in
  `_ => rep == value`, so a new Rep gets no error of the Rust compiler there.
  No plan gives a reason for the split.
  Proposal: Move to `lower/reps.rs`, as a pure move in one commit, the
  functions from a type to a rep, `holds`, `narrows_to`, `join` and its
  helpers, and `coerce`, `convert`, `as_rep` and `as_arg`. The narrowing of a
  read (`narrowed`, `narrowed_rep`, `narrowed_place`, `expect_type`) may stay
  with the variables and fields that it reads.
- **R204**, medium, `compiler/src/lower/expr.rs:571`: A builtin function has
  its name and its arguments in expr.rs and its body in call.rs.
  Also: `compiler/src/lower/expr.rs:475`, `compiler/src/lower/expr.rs:527`,
  `compiler/src/lower/expr.rs:38`, `compiler/src/lower/call.rs:865` and 16
  more.
  Seen: Each of `print`, `len`, `abs`, `hash`, `type_call`, `object_call`,
  `pow`, `divmod`, `round`, `bool`, `float`, `int`, `repr`, `ord` and `chr` of
  call.rs has `call_expr` (expr.rs:571) as its only caller by `self.`.
  `min_max` has it twice, and `str` has one more caller in call.rs.
  `split_call` and `PROTOCOL_BUILTINS` hold more lists of the same names in
  expr.rs, and `list_builtin` and `tuple_builtin` are there too. In call.rs the
  bodies fill about lines 865 to 1847, between `each_argument` (604) and its
  helpers `push_rest`, `expand_rest` and `collapse_rest` (1897 on). For the
  merged finding: `func_arg`, `value_item`, `method_value` and `type_name` are
  in closure.rs, while `BuiltinFunc` is in builtin_value.rs. PENDING.md plans
  to remove the name list of `split_call`, but does not say where the code
  should live.
  Proposal: lower/builtins.rs with the match on the name as `builtin_call`,
  `split_call`, `protocol_builtin`, `PROTOCOL_BUILTINS` and the bodies of the
  builtins. lower/instance.rs with `isinstance`, `issubclass` and their
  helpers, so that builtins.rs stays under about 1000 lines. `func_arg`,
  `value_item`, `method_value` and `type_name` go to builtin_value.rs.
  `is_builtins`, `is_module`, `module_of` and `is_site_builtins` go to
  shapes.rs. call.rs keeps the choice of the function and the binding of its
  arguments. A move alone gives the same bytes.
  Joined: R076, The builtin functions are lowered in call.rs, and builtins as
  values are split between closure.rs and builtin_value.rs.
- **R208**, medium, `compiler/src/lower/mod.rs:869`: mod.rs of lower holds six
  subjects beside the entry: scopes, declarations, signatures, the table of
  functions, unpacking of dicts and sites.
  Also: `compiler/src/lower/mod.rs:1290`, `compiler/src/lower/mod.rs:2634`,
  `compiler/src/lower/mod.rs:2685`, `compiler/src/lower/mod.rs:2778` and 15
  more.
  Seen: mod.rs of lower has 4202 lines and 391 commits. Its function list
  confirms the subjects: Namespace to Items and def_scope to declare_cells,
  declare_program to declare_import, Sig and Fill at 1153-1285 with ParamKind,
  Param, params_of, bound_param and fill at 3727-3867, func_of, generated,
  reserve, define and lower_queue, attr_ranges at 558 with SiteKey and the
  sites at 3620-3719. The free dict_loop (4131) and the method dict_loop
  (stmt.rs:973) share a name and dict_part. No plan records the file as a
  choice.
  Proposal: Move each subject to a file with its types and methods, one commit
  each and with no other change: params.rs (Sig, Fill, Param, signature_of),
  sites.rs, scope.rs, declare.rs, funcs.rs. The splitting of operands and
  `substituting` (2798-3110) and the reps, coerce, holds and join (3254-3576
  and 3879-4020) are two more subjects that the list leaves out, for split.rs
  and reps.rs. Items that move need pub(super), since they are now private to
  mod.rs and seen by its children. dict_loop, dict_part and unpacked_shape go
  to unpack.rs, and the method of stmt.rs becomes for_dict. Do it after the
  Context of 232, which changes the same functions.
- **R209**, medium, `compiler/src/lower/prelude.rs:2304`: prelude.rs mixes the
  copies of the prelude with the intrinsics, and has 150 lines of code after
  its tests.
  Also: `compiler/src/lower/prelude.rs:2707`,
  `compiler/src/lower/prelude.rs:2726`, `compiler/src/lower/prelude.rs:2762`,
  `compiler/src/lower/prelude.rs:2773` and 13 more.
  Seen: The second `impl Lowering` (prelude_global, load_prelude_globals,
  prelude_place, ordered_prelude_loads, order_load) and four free functions are
  at the end of the file, after two `#[cfg(test)]` modules (from lines 2303 and
  2535), out of 2850 lines. In the other files of lower/ that have tests, the
  test module is the last item. The same file holds the dispatch of the method
  calls of the program (method_call to number_property), the class tests
  (type_name, class_test, Leaf), and `intrinsic`, a match of about 300 lines,
  whose machine helpers (machine_binary, machine_compare, machine,
  count_in_width) are in expr.rs. type_map has no doc, as in R059.
  Proposal: In commits that only move code: (1) the globals after the tests go
  to lower/prelude_globals.rs, or at least above the tests; (2) intrinsic,
  operator_intrinsic, operator_code, machine_of_int, annotated_array, kind_of,
  as_rep, OperatorIntrinsic, machine_literal with its tests, and the machine
  functions of expr.rs go to lower/intrinsics.rs; (3) the dispatch of method
  calls (method_call, special_method, special_call, method_call_on,
  union_method_call, missing_method, number_property) goes to
  lower/method_call.rs; (4) class_test, type_of and Leaf go to class_value.rs.
  prelude.rs keeps the loading, the copies, type_map, and the calls with their
  arguments. The doc of type_map is R059.
  Joined: R058, lower/prelude.rs holds five subjects, and an impl of the module
  comes after its tests.
- **R047**, low, `compiler/src/lower/expr.rs:2297`: compare holds the whole
  rule of `is` in its body, while identity.rs has only its helpers.
  Also: `compiler/src/lower/expr.rs:2271`, `compiler/src/lower/expr.rs:2330`,
  `compiler/src/lower/identity.rs:56`, `compiler/src/lower/identity.rs:73` and
  1 more.
  Proposal: Move the block to identity.rs as `is_compare(c, left, right) ->
  Result<Expr, Error>`, with the `None` case in a function of its own, and make
  `is_needs_test`, `uniform_is` and `never_shared` private there. Move the
  block of `in` beside `contains` as `membership`. Put the part of the comment
  about `NotImplemented` above `fixed`. `compare` dispatches to the two, and
  its doc says so and then describes the chain.
- **R086**, low, `compiler/src/lower/tuple.rs:881`: tuple.rs holds the
  narrowing of any uniform value and helpers that have nothing to do with
  tuples.
  Also: `compiler/src/lower/tuple.rs:888`, `compiler/src/lower/tuple.rs:1529`,
  `compiler/src/lower/tuple.rs:1057`, `compiler/src/lower/tuple.rs:543` and 3
  more.
  Proposal: Make lower/narrow.rs with narrow, narrow_seen, seen_tuple, as_seen,
  items_only, normalizer, normalizer_body, before_narrow and Normalize,
  together with the change of R079, which rewrites the same functions. Put
  quiet_call and quiet beside generated_call and generated, field_reps and
  field_count in class.rs, and is_literal with the tests of nodes.
  primitive_compare can stay, since the order of the items of a tuple uses it.
- **R093**, low, `compiler/src/lower/stmt.rs:1093`: The lowering of `raise` is
  in `stmt.rs`, apart from `try`, the cause and the creation of exceptions in
  `exceptions.rs`.
  Also: `compiler/src/lower/stmt.rs:1131`, `compiler/src/lower/stmt.rs:1148`,
  `compiler/src/lower/stmt.rs:1207`, `compiler/src/lower/stmt.rs:1267` and 3
  more.
  Proposal: Move raise, hold_raised, raised, raised_object, raised_value and
  Raised to exceptions.rs, with raise as pub(super) for the statement match.
  Make private what only they and exceptions.rs use: set_cause, in_handler,
  exception_without_args, exception_or_none and new_of_value. The header of
  exceptions.rs says that it holds try, raise and the creation of exceptions.
- **R113**, low, `compiler/src/lower/format.rs:333`: The reader of a
  `str.format` template is mixed with the lowering of its fields, with its
  state passed through seven parameters.
  Also: `compiler/src/lower/format.rs:269`, `compiler/src/lower/format.rs:484`,
  `compiler/src/lower/format.rs:192`, `compiler/src/lower/format.rs:332`.
  Proposal: As proposed: a pure `read_template(&str) -> (Vec<Piece>,
  Option<&'static str>)`, and the loop over the pieces in Lowering, with args
  and numbering in one struct and an enum for the error of a field. Read the
  format of a field with a second call of read_template only when the loop
  lowers that field, so that the limit of the recursion and the numbering keep
  their order. Unit tests of read_template can take their cases from CPython.
- **R174**, low, `engine/src/checker.rs:2505`: The analysis of scopes lives
  inside the checker, under the name of one of its two users.
  Also: `engine/src/checker.rs:2487`, `engine/src/checker.rs:2462`,
  `engine/src/checker.rs:2524`, `engine/src/doctests.rs:1096`.
  Proposal: Move the walker to engine/src/scope.rs as Scope, with
  Scope::of(body), a method for the local names without the ones in `global`
  and `nonlocal`, and one for the bindings that nothing reads.
  check_unused_variables stays in the checker and builds the diagnostics. Do it
  together with the change of R169, which adds to the same type.
- **R194**, low, in part, `compiler/builtins/src/lib.rs:50`: The `repr` of a
  float is in the root of the crate, and `round.rs` uses its private parser and
  has a second byte buffer.
  Also: `compiler/builtins/src/lib.rs:84`, `compiler/builtins/src/lib.rs:187`,
  `compiler/builtins/src/round.rs:57`, `compiler/builtins/src/round.rs:310`.
  Seen: repr, Decimal and Writer fill lib.rs while every other builtin has a
  module. round.rs reads the private fields of Decimal, and Writer::byte,
  Buffer::push and Decimal::push are the same bounded push. The proposed buffer
  over a borrowed array does not fit two of the uses: `exact` returns its
  Buffer by value, and Decimal owns its digits, so both would need storage
  passed in by the caller.
  Proposal: Move repr, REPR_MAX, f64_repr and Decimal to repr.rs. Keep one
  owned Buffer<N>, with push, extend, zeros and decimal, in a small module.
  Decimal holds its digits in a Buffer<17>, and repr writes to a
  Buffer<REPR_MAX> that it copies to `out` at the end, as `digits` already
  does. Writer and Decimal::push go.
- **R200**, low, `compiler/src/lower/class.rs:8304`: The functions that build
  IR nodes are in nine files of other subjects, which puts 22 files of lower/
  in one import cycle and hides them from who needs them.
  Also: `compiler/src/lower/class.rs:8310`, `compiler/src/lower/class.rs:8330`,
  `compiler/src/lower/class.rs:8339`, `compiler/src/lower/class.rs:8349` and 21
  more.
  Proposal: Create lower/build.rs with own, widen, load_global, param,
  generated_call, quiet_call, if_exact, switch, try_switch, if_has_value, when,
  when_is, if_rep, return_body, read and the other pure builders of Expr and
  Stmt that more than one file uses. Leave a helper with one user in its file.
  Delete uniform of structural.rs and load_int of doctest.rs in favour of widen
  and load_global, and call param at mod.rs:2614. first_bindings and its
  neighbours go as R211 says.
  Joined: R033, The builders of IR that all of lower/ uses, and the first
  bindings of a module, live in the file of the classes.
- **R201**, low, `compiler/src/lower/call.rs:1871`: The queries on the module
  of a checker type are in call.rs, though shapes.rs says that every such
  question goes through it, and shapes.rs imports call.rs back.
  Also: `compiler/src/lower/call.rs:1877`, `compiler/src/lower/call.rs:1882`,
  `compiler/src/lower/call.rs:1887`, `compiler/src/lower/shapes.rs:1` and 2
  more.
  Proposal: Move the four to shapes.rs, and rename the free module_of to
  defining_module.
- **R205**, low, in part, `compiler/src/lower/call.rs:1283`: The test of the
  class of a value is written in call.rs, prelude.rs and exceptions.rs.
  Also: `compiler/src/lower/call.rs:1313`, `compiler/src/lower/call.rs:1346`,
  `compiler/src/lower/call.rs:1369`, `compiler/src/lower/call.rs:1402` and 13
  more.
  Seen: The tests of a class are in call.rs (1283-1560) and prelude.rs
  (973-1200), so a file of their own is a good move. The second half does not
  hold: classes_in flattens nested tuples for isinstance, while except_reads
  reads one level only, and an except gives class ids of exceptions with the
  statements that check each read, run lazily. The two readers differ on
  purpose.
  Proposal: Create lower/class_test.rs with isinstance, issubclass,
  instance_test and its helpers, type_name, type_of, class_test,
  class_test_body, func_class, Leaf, kind_of and the primitive names. Leave
  except_classes and instance_of_class in exceptions.rs, and do not join the
  two readers. Do it as part of R199.
- **R206**, low, `compiler/src/lower/expr.rs:1968`: The read, the assignment
  and the deletion of a subscript are in four files, and index.rs is about
  another subject.
  Also: `compiler/src/lower/expr.rs:649`, `compiler/src/lower/expr.rs:692`,
  `compiler/src/lower/expr.rs:723`, `compiler/src/lower/expr.rs:3526` and 15
  more.
  Proposal: lower/subscript.rs with the functions of expr.rs and stmt.rs,
  `special_getitem`, `special_setitem` and `special_delitem`, and one helper
  for the arm of a protocol that takes the method, the operands, the position
  of the object and the result rep. `tuple_item`, `tuple_index` and
  `fixed_slice` may stay in tuple.rs, since they read the layout of a tuple.
  Rename index.rs to number.rs and move there `int_operand`, `int_value`,
  `index_or_int`, `is_int_only`, `int_arg`, `number_reps`, `is_number_union`
  and `is_number_shape`.
- **R207**, low, `compiler/src/lower/class.rs:1401`: The code of enums is half
  in class.rs, and three files know the order of the fields of a member.
  Also: `compiler/src/lower/class.rs:1451`, `compiler/src/lower/class.rs:1461`,
  `compiler/src/lower/class.rs:1468`, `compiler/src/lower/class.rs:1485` and 13
  more.
  Proposal: Move the reading of the members (enum_members, enum_init_fields,
  auto_value, literal_of, agrees, is_int_literal, Member, Boundary) and the
  queries of enums out of class.rs into enums.rs or a lower/enum_members.rs.
  Put one function that gives the list of fields of a member next to NAME,
  VALUE and OWN, with one index type. Name the string OWN_NAME. Push $own right
  after value and before the fields of the __init__, as the base has it. Let
  the emitter take the index of VALUE from the same constant, declared in ir.rs
  if needed.
  Joined: R115, The fields of an enum member are numbered in enums.rs, away
  from where class.rs declares them, with two constants called `OWN`.
- **R210**, low, in part, `compiler/src/lower/stmt.rs:24`: The rules on names
  of the library and of typing are in stmt.rs, prelude.rs, imported.rs and
  class.rs, while typing.rs has one function.
  Also: `compiler/src/lower/stmt.rs:28`, `compiler/src/lower/stmt.rs:33`,
  `compiler/src/lower/prelude.rs:45`, `compiler/src/lower/imported.rs:280` and
  5 more.
  Seen: The scattering is there: MODULES, is_library and ANNOTATION_NAMES are
  in stmt.rs, LIBRARIES is in prelude.rs, the rule on overloads is in
  imported.rs with `implementations` in mod.rs, and typing.rs has only
  typing_call and assert_never. The header of imported.rs says 'The names that
  an import binds, read as values', which the decorators do not fit. But the
  proposed new file lower/library.rs already exists, with another subject:
  LibraryFrame, the frames of the prelude in a traceback.
  Proposal: Move typing_decorator, is_marker, is_overload_decorator,
  is_overload and overload from imported.rs, and implementations from mod.rs,
  to lower/typing.rs, and change its header to the names of typing.
  prelude_imports can go along with typing_decorator. The lists of modules go
  to modules.rs, or beside the enum, with R089. Do not create a second
  lower/library.rs.
  Joined: R109, imported.rs holds the lowering of `overload` and of the
  decorators of `typing`, which its header does not name.
- **R211**, low, in part, `compiler/src/lower/class.rs:8159`: Questions on the
  statements of a body are in class.rs and mod.rs, with a second list of what a
  statement binds beside the one of flow.rs.
  Also: `compiler/src/lower/flow.rs:86`, `compiler/src/lower/class.rs:8081`,
  `compiler/src/lower/class.rs:8133`, `compiler/src/lower/class.rs:8146` and 5
  more.
  Seen: The place is right: first_bindings (class.rs:8159) has one user,
  mod.rs:450, and written_attributes, statement_name, body_attribute, name_of
  and first_assignment ask only the syntax tree. The merge is not.
  first_bindings takes only the statements at the top of the module that always
  bind a plain name, with the end of the statement, and it leaves out `if`,
  `while`, `for`, `with` and an unpacking on purpose, since bound_before means
  that the name surely has a value. Bindings::add goes into the `if`s, the
  loops and the `try`s, counts a declaration without a value and a `del` as
  assigned, and keeps no position, so a first_bindings over it would say that a
  name bound under an `if` is bound. A kind of statement missing from
  first_bindings is only a more careful answer, not an error. imported_before
  and bound_before are methods of Lowering over the unit, not questions of the
  tree.
  Proposal: Move first_bindings, name_of, written_attributes, statement_name,
  body_attribute, return_values and first_assignment to flow.rs, and
  bindings_within of mod.rs too. Keep first_bindings with its own match, and
  say in its doc that it takes only the statements that always bind a name.
  imported_before and bound_before can go to binding.rs.
- **R212**, low, `compiler/src/lower/expr.rs:766`: expr.rs holds the displays
  of list, dict and set, the f-string and the operators, while set.rs,
  format.rs and special.rs hold the other half of each.
  Also: `compiler/src/lower/expr.rs:916`, `compiler/src/lower/expr.rs:1117`,
  `compiler/src/lower/expr.rs:1355`, `compiler/src/lower/expr.rs:1480` and 10
  more.
  Proposal: New lower/list.rs and lower/dict.rs, and set.rs, take the displays,
  constructors and helpers of each container, with `SetUse`, `BIG_SET` and
  `DICT_RUN`. `put_items`, `put_rest`, `kept` and `literal_item`, which more
  than one container uses, go together in one of them or stay in expr.rs.
  `tuple_builtin` goes to tuple.rs. The f-string, `str_of` and `object_str` go
  to format.rs. The operators go to operators.rs, with the types and tables of
  special.rs beside them. The comparison of tuples goes to tuple_compare.rs.
  expr.rs keeps the dispatch, names, attributes, conditionals and boolean
  operators.
  Joined: R046, The construction of list, dict and set lives in expr.rs, away
  from the modules of the containers.
- **R214**, low, in part, `compiler/src/emit/layout.rs:7`: In emit, layout,
  repr, dispatch and runtime import each other for a few types of values.
  Also: `compiler/src/emit/layout.rs:8`, `compiler/src/emit/dispatch.rs:13`,
  `compiler/src/emit/runtime/exc.rs:18`, `compiler/src/emit/runtime/exc.rs:19`
  and 5 more.
  Seen: The imports are as listed: layout.rs takes UNIFORM and needs_flag from
  repr and CAUGHT from runtime::exc, dispatch.rs takes UNIFORM, exc.rs takes
  UNIFORM and StrRepr, and repr/mod.rs takes all of them. But what crosses is
  four constants and one match over Rep, so nobody needs all of repr in mind to
  change the layout. The move does not end the cycle either: exc.rs still names
  StrRepr of repr, which uses exc, and dispatch.rs uses super::Emitter.
  Proposal: Move EQ, UNIFORM, STRUCT, CAUGHT and needs_flag to a small
  emit/types.rs, as a cheap tidying that frees layout.rs from repr and exc. Do
  it together with a change of layout.rs (134 or 135), and leave the import of
  StrRepr in exc.rs.
- **R215**, low, `compiler/src/emit/repr/mod.rs:681`: The operations on a
  uniform value are in ten places of repr/mod.rs, not in repr/uniform.rs.
  Also: `compiler/src/emit/repr/mod.rs:708`,
  `compiler/src/emit/repr/mod.rs:724`, `compiler/src/emit/repr/mod.rs:751`,
  `compiler/src/emit/repr/mod.rs:1348` and 10 more.
  Proposal: Move these functions to repr/dynamic.rs as another `impl Reprs`,
  and the functions of the fields and members of objects to repr/object.rs. Do
  it together with 125 and 126, with one helper for the walk that truth and
  hash share. Compare keeps its own order, and str, repr and write stay on
  add_uniform_dispatch.

## Types and state

- **R232**, high, `compiler/src/lower/mod.rs:661`: The context of the code
  being lowered is 13 separate cells, and each place that changes to other code
  saves a different part of them.
  Also: `compiler/src/lower/mod.rs:2480`, `compiler/src/lower/prelude.rs:1421`,
  `compiler/src/lower/prelude.rs:2738`, `compiler/src/lower/late.rs:192` and 7
  more.
  Seen: All four bugs reproduce. `print([re.sub('a','z',s) for s in
  ['banana']])` ends in a false AttributeError with exit 1. `print([len(a) > 0
  for a in sys.argv])` ends in a null pointer trap. The program built for
  repr_of of str.py ends in a null pointer trap. The one with zfill and a
  comment of 18863 characters gives 'the compiler made an invalid module', and
  with one byte of difference it is right. Both causes are as described:
  load_prelude_globals takes the scope, so with_comprehension falls to the
  comprehensions of the module of the program, and `substitute` compares only
  the range, while prelude_copy lowers another file in the middle of the
  expression. in_context replaces only unit, types and ops. set_use is also
  keyed by the range alone, and conversion_site tests `converting` with
  contains_range without a file.
  Proposal: Two fixes first, each with its tests: load_prelude_globals and
  prelude_copy take out and put back comprehension, module_handlers,
  substitutes, set_use and converting along with the scope. The tests are `re`
  and `sys.argv` in a comprehension of the module, and a program that computes
  its offset from the source of the prelude. Then the struct Context in one
  cell, with one `entering(context, f)` that replaces all of it, used by
  in_context, prelude_copy, load_prelude_globals, func and define_late. The
  caller names what crosses over: program_node, which an error of the prelude
  needs, `converting` for a late function, and `raises`, which prelude_copy
  reads after the body. Pass SetUse to `set` as an argument.
- **R031**, medium, in part, `compiler/src/lower/class.rs:677`: Declared has
  the data of every kind of class side by side, with only comments to say which
  kind uses each field.
  Also: `compiler/src/lower/class.rs:1006`, `compiler/src/lower/class.rs:1273`,
  `compiler/src/lower/class.rs:1349`, `compiler/src/lower/class.rs:974` and 1
  more.
  Seen: Declared (class.rs:677-783) has about 38 flat fields, and the comments
  say which kind uses many of them. statement and unit are both Some or both
  None, read through def() and unit() that expect. declare_class has seven
  accumulators and a tuple of five values. But some fields are shared by kinds:
  declare_class sets init_escapes for a dataclass with __post_init__ too
  (1376), checked is of a dataclass, a plain class, a NamedTuple and the copies
  of the prelude, and init serves the dataclass and the plain class. Kind is
  Copy and is compared by == in many places, so data that is not Copy inside it
  changes about 95 uses.
  Proposal: In steps: (1) source: Option<Source { def, unit }> in place of
  statement and unit, with copy beside it, or an origin enum { Program,
  Prelude, Tuple }; (2) the memo functions in a struct ClassFuncs; (3) EnumForm
  { members, flag, global_enum, value } and DataclassInfo { options,
  own_init_vars, init_vars, init_order, reinit, orders, eq, eq_or_none } in a
  separate enum form, or in Kind with methods is_enum() and is_plain() in place
  of ==. Keep checked, init_escapes and init common.
  Joined: R219, `Declared` has fields that only some kinds of class use, told
  apart by comments.
- **R073**, medium, `compiler/src/lower/call.rs:1893`: The arguments of a call
  are two parallel vectors and a range that each caller keeps in step.
  Also: `compiler/src/lower/call.rs:604`, `compiler/src/lower/call.rs:576`,
  `compiler/src/lower/call.rs:737`, `compiler/src/lower/call.rs:1897` and 6
  more.
  Seen: call.rs:1893-1954 has the tuple type EachArgument and five free
  functions that edit args and order together. push_rest and push_arg push the
  value even when order.get_mut finds no slot. The range of *args is computed
  again at the end from sig.params.len(). self_call (class.rs:5429) shifts the
  order by hand to put the receiver first. exceptions.rs:463 pushes an argument
  at the end and does not shift, as the finding says. prelude.rs:641-686 uses
  push_arg and in_place too, and bound_call writes the same slots by hand.
  Proposal: struct CallArgs { args, places: Vec<Option<u32>>, rest:
  Option<Rest> } in its own module, with push(param, value) that panics on an
  unknown parameter, push_rest, with_receiver, push_last (for exceptions.rs),
  collapse_rest, expand_rest and finish. each_argument, self_call,
  exceptions.rs, and generic_call and bound_call of prelude.rs use it.
  fill_factories, which reads args and order, takes it also. The flag spread
  becomes an enum.
- **R079**, medium, `compiler/src/lower/tuple.rs:918`: Whether the program sees
  a narrowed tuple is recovered from the shape of the IR, so a valid read of a
  NamedTuple stops or runs by how it is written.
  Also: `compiler/src/lower/tuple.rs:934`, `compiler/src/lower/tuple.rs:946`,
  `compiler/src/lower/tuple.rs:1624`, `compiler/src/lower/expr.rs:489` and 2
  more.
  Seen: Run again: len(v) of a local runs and len(h.v) stops with 'the
  NamedTuple cannot become a tuple of another type'. `a, b = c, d = v` and `v *
  2` stop too, while v[0], v + (1,) and `a, *b = v` run. I found one more:
  v.count(1) stops. seen_tuple, items_only and before_narrow match the exact
  shape Narrow(Call(normalizer)), so a hidden variable hides it, as in a `*` or
  an assignment of several targets, and split_call asks for arg.is_name_expr().
  No comment or plan gives a reason for that test. The program stops with a
  message, so it is not a wrong result, but a correct program stops by how it
  is written, and each new consumer has to remember the call.
  Proposal: Replace the bool by an enum TupleUse { Seen, Items } in
  narrow_seen, normalizer and classes.normalizers. Consumers that know before
  the lowering that they read items alone go through one items_expr(node):
  split_call for any argument, subscript, display_in, the methods count and
  index, and an assignment whose targets are all patterns. An operator finds
  out only after it lowers its operands, so the late choice needs an explicit
  node, Expr::NarrowTuple { value, target, use_ }, in place of the shape that
  before_narrow recovers; the operands must get their use before they go to a
  hidden variable. A first step that stands alone is to drop is_name_expr() in
  split_call and to call items_only before hold_value in assign_all when every
  target is a pattern.
- **R147**, medium, `compiler/src/ir.rs:184`: The IR has two spellings for no
  site, Site::NONE and an Option<Site> of None, and the emitter cannot tell a
  mistake from either.
  Also: `compiler/src/ir.rs:713`, `compiler/src/emit/mod.rs:1412`,
  `compiler/src/emit/mod.rs:1639`, `compiler/src/lower/call.rs:512` and 1 more.
  Seen: Site::NONE is documented as the site of a function without a frame, but
  `at` in the emitter also takes it in a function with a frame as "raises
  nothing", and Expr::Call has an Option<Site> besides. call.rs:512 writes
  Some(Site::NONE), and quiet_call writes None. The lowering has about 150
  uses. Commits 1a6b1e42, edf0b9b3 and 8dda9fb6 show the history: a NONE in a
  function with a frame used to panic in the emitter, and now it is silent, so
  a node that raises there keeps the line of the previous site. I did not find
  a program with a wrong line. Option<Site> alone, as in the first proposal,
  would keep the two meanings in one None.
  Proposal: Use the enum of R221: Site::At(id), Site::Caller for code of a
  function without a frame, and Site::Never for code that does not raise. `at`
  asserts that Caller comes only when the code has no site local, and leaves
  the site for Never. Lowering::site returns Caller in the prelude without a
  frame. Call takes a plain Site, with Never in quiet_call, and Fma gets a flag
  or a variant for the fma of C.
  Joined: R221, `Site::NONE` is a sentinel with two meanings, beside an
  `Option<Site>`.
- **R218**, medium, `compiler/src/lower/class.rs:716`: A field of a class is
  spread over five parallel vectors that may have different lengths.
  Also: `compiler/src/lower/class.rs:720`, `compiler/src/lower/class.rs:723`,
  `compiler/src/lower/class.rs:776`, `compiler/src/lower/class.rs:778` and 14
  more.
  Seen: class.rs:716-778 has shapes, optional, fields, defaults and
  field_options as parallel vectors. declare_class_fields clones the five,
  resizes four (1859-1862), pushes in two branches, and extends optional later.
  into_ir resizes optional again (618). prelude_class_of fills fields and
  shapes only, and an Enum or a tuple only fields. Readers use zip (357, 5707,
  layout.rs:114, repr/mod.rs:477) or get(i).is_some_and (416, 2442,
  class_value.rs:653), which hide a short vector. UserClass in ir.rs repeats
  the pair fields and optional.
  Proposal: struct Field { name, rep, shape: Option<Shape>, optional: bool,
  default: Option<VarId>, options: FieldOptions } and fields: Vec<Field> in
  Declared, built whole at each push, with a constructor Field::new(name, rep)
  for tuples, enums and copies of the prelude. shape is None where the lowering
  knows none, in place of the padding with Shape::Any. The variable of a
  factory, which no code reads, can become an enum FieldDefault { None,
  Value(VarId), Factory } in a second commit. In the IR, fields: Vec<Field {
  rep, optional }>. init_vars gets a struct of its own.
  Joined: R030, The fields of a class are five parallel vectors that may have
  different lengths; R003, A field of a class is split over five parallel
  vectors in Declared, joined by index at each use; R148, UserClass keeps
  whether a field may have no value in a vector parallel to its fields.
- **R222**, medium, `compiler/src/lower/mod.rs:3551`: The classes of the
  prelude are named by pairs of strings, though an enum of them exists.
  Also: `compiler/src/lower/protocol.rs:1075`,
  `compiler/src/lower/protocol.rs:1090`, `compiler/src/lower/iterators.rs:25`,
  `compiler/src/lower/iterators.rs:1022` and 16 more.
  Seen: `is_copy(class, "m", "C")` has about 35 uses in 12 files, compares
  strings and gives false for a pair that does not exist. The same pairs are in
  `COPY_KINDS`, `builtin_collection`, `builtin_iterator` and `rep_of`, and
  `iterator_item_shape` matches the strings again with `_ =>
  loop_item(Kind::Iterable, args)`. `CopyKind` is private to protocol.rs. It is
  not a one to one name of a class: `Tuple` also covers the tuples of a fixed
  length, `Iterator` every descendant of `Iter`, `Generator` two classes, and
  `Exception` a whole file, so it cannot simply replace the pairs. AGENTS.md
  asks for no strings for a fixed set.
  Proposal: Two enums in a module of their own. `PreludeClass` names one class
  each (List, Dict, DictKeys, DictValues, DictItems, Set, FrozenSet, Range,
  Tuple, Iter, NextIter, Enumerate, Map, Filter, Zip(n), Generator,
  ResultGenerator), with `module()` and `name()`. `is_copy`, `prelude_object`,
  `prelude_class_named` and the tables take it, and the copy keeps it when it
  is declared. `builtin_iterator` returns it with the args, and
  `iterator_item_shape` matches it without a wildcard. `CopyKind` stays as the
  wider builtin type of CPython, computed from `PreludeClass`, and becomes
  `pub(super)` for the places that ask that question, as `is_shared_class` and
  the chain of percent.rs.
  Joined: R023, Which builtin type a prelude class is gets decided by pairs of
  strings in more than ten files, beside the enum `CopyKind`; R097,
  builtin_iterator names a class of the prelude by two strings, and
  iterator_item_shape decides by them with a fallback that takes any new one.
- **R004**, low, `compiler/src/lower/class.rs:5090`: A bare bool `checker` goes
  through seven functions to say how the arguments of a call are bound.
  Also: `compiler/src/lower/class.rs:5189`, `compiler/src/lower/class.rs:5446`,
  `compiler/src/lower/class.rs:5646`, `compiler/src/lower/class.rs:6141` and 5
  more.
  Proposal: `enum Binds { ByChecker, ByPosition }` in place of the bool in the
  six functions, with the text of bindings_by_name on the variants. Name the
  second one for what it does, since it also binds keywords by name, for
  example `Binds::ByCpython` or `ByPlace`.
- **R006**, low, in part, `compiler/src/lower/class.rs:5622`: enclosing_method
  finds the method of a super() by a scan of all the classes and a match of the
  name of the scope.
  Also: `compiler/src/lower/class.rs:5554`, `compiler/src/lower/class.rs:5478`.
  Seen: enclosing_method (class.rs:5622) scans classes.list and compares
  scope.name with the name of the method, as described. An inner `def f` in the
  method `f` passes the test, but the checker refuses the program with
  unavailable-implicit-super-arguments (run), a lambda and a generator
  expression have scope names of their own, and the prelude is excluded. So no
  program gets a wrong result. The proposal needs more than the finding says:
  func_of builds the Scope from a Sig, which has the def and `cls` but neither
  the class nor the kind of the method, so the Sig needs them too, for instance
  and setter functions.
  Proposal: Give Sig the owner of a method, `method: Option<(ClassId,
  MethodKind)>`, set where the methods are declared, and copy it to Scope in
  func_of when the function has no doctest. super_method reads it from the
  scope and enclosing_method goes away. It is worth doing with the next change
  to Sig or super(), not as a fix.
- **R010**, low, `compiler/src/lower/class.rs:6353`: The index of a field is
  u32 in some functions and usize in others, so each caller converts it.
  Also: `compiler/src/lower/class.rs:6348`, `compiler/src/lower/class.rs:3774`,
  `compiler/src/lower/class.rs:3793`, `compiler/src/lower/class.rs:4924` and 6
  more.
  Proposal: A newtype FieldId(u32) in ir.rs, with new(usize) and index(), in
  Expr::Field, Expr::HasValue, Stmt::SetField, Stmt::ClearField, field_index,
  field_of, fields_where, left_alone, own_field, field_at, and in NAME, VALUE
  and OWN. The emitter takes it at its boundary. Do it with the constants of
  R207.
- **R018**, low, `compiler/prelude/__spython_prelude__/range.py:64`: range.py
  and sequence.py test an `object` with the numbers of `kind_of`, where
  `isinstance` narrows it.
  Also: `compiler/prelude/__spython_prelude__/range.py:71`,
  `compiler/prelude/__spython_prelude__/range.py:83`,
  `compiler/prelude/__spython_prelude__/range.py:255`,
  `compiler/prelude/__spython_prelude__/sequence.py:57` and 2 more.
  Proposal: `if isinstance(x, str): return is_in(x, s)` in the three functions
  of sequence.py. In range.py, `if isinstance(x, int):` with `x` as the int,
  keeping the `repr` of the object for the message, and remove `int_of`. Do it
  together with R014, which changes `index_object`. `kind_of` stays in
  percent.py and enum.py.
- **R042**, low, `compiler/src/lower/mod.rs:1321`: The names of the body of a
  class are a field of every `Scope`, so the scope of a class is a literal of
  all the fields.
  Also: `compiler/src/lower/mod.rs:1328`, `compiler/src/lower/mod.rs:1351`,
  `compiler/src/lower/class.rs:3082`, `compiler/src/lower/vars.rs:204` and 1
  more.
  Proposal: Move `namespace` into `ClassBody`, and add `Scope::class_body(name,
  body)` built on `Scope::function` with empty locals and `Rep::None`. The
  readers go through `scope.class.as_ref()`. `with_names_at` takes
  `class.as_mut()` and borrows `names` and `namespace` as two separate fields
  of it.
- **R044**, low, `compiler/src/lower/expr.rs:493`: split_call and
  protocol_builtin push Substitute::Once by hand, without the removal and the
  check that substituting makes.
  Also: `compiler/src/lower/expr.rs:510`, `compiler/src/lower/expr.rs:516`,
  `compiler/src/lower/expr.rs:546`, `compiler/src/lower/expr.rs:563` and 4
  more.
  Proposal: Move `Substitute`, `substitutes`, `substitute`, `substituting`,
  `hold_after`, the `by_*` functions, `split_operands`, `constraint_reps`,
  `split_reps`, `union_reps`, `attribute_union`, `members`, `member_reps` and
  `union_field` to lower/split.rs, with a doc that says which entry fits which
  operation. Keep the list private there behind two scoped entries:
  `with_value(node, value, lower)`, for one read, which removes the entry on
  success and on error and refuses an unread one; and `with_locals(ranges, var,
  rep, lower)`, for many reads, for `for_items` and the `yield from`. The five
  places of expr.rs use `with_value`. Run the whole of the tests, since the new
  check may refuse a builtin that never read its argument.
  Joined: R203, The split of a value by its types is half in mod.rs and half in
  expr.rs, and four files push the substitutes by hand.
- **R050**, low, `compiler/src/lower/expr.rs:1338`: How a set display is used
  goes from display_in to set through a Cell of the whole lowering.
  Also: `compiler/src/lower/expr.rs:1355`, `compiler/src/lower/mod.rs:805`.
  Proposal: Split from `expr` the part that sets and restores `program_node`
  and calls `at_node` and `read_as_checked`, as `lowered_with(expr, lower)`.
  `expr` passes `lower_expr`. `display_in` passes `self.set(node, set,
  Some(used))` for an `ast::Expr::Set`, and calls `expr` for the rest. Keep the
  test of `substitute` that `lower_expr` does first, by putting it in
  `lowered_with`, so that a display that a split holds is not lowered twice.
  `set` takes `Option<SetUse>`, and the field goes.
- **R061**, low, `compiler/src/lower/prelude.rs:2240`: OperatorIntrinsic::of
  gives SameClass for any name that it does not know.
  Also: `compiler/src/lower/prelude.rs:1621`.
  Proposal: Make `OperatorIntrinsic::of(name: &str) -> Option<fn(Op) -> Self>`
  for the five names that take an operator. In `intrinsic`, use one arm for
  "same_class" and one `_ if let Some(make) = OperatorIntrinsic::of(name)`, and
  move the code after the choice of the intrinsic, which reads the shapes and
  makes the late call, to a helper that both arms call.
- **R062**, low, `compiler/src/lower/prelude.rs:165`: A method called through
  its type is a call of a function to bound_call, so str.join(sep, xs) breaks
  its separator.
  Also: `compiler/src/lower/prelude.rs:480`,
  `compiler/src/lower/prelude.rs:514`.
  Proposal: In the loop of bound_call, `param` is already computed before the
  value is lowered. Unwrap the slot first, then use the guard `value if join &&
  param == Some(1)`, with 1 the index of the iterable in `def join` of str.py.
  Add a test of `str.join(sep, xs)` against CPython. Changing the word
  'function' to 'method' for a call through the type is optional.
- **R063**, low, `compiler/src/lower/prelude.rs:1944`: The kinds that kind_of
  gives are bare numbers in the lowering and in five modules of the prelude.
  Also: `compiler/src/lower/prelude.rs:1201`,
  `compiler/prelude/__spython_prelude__/percent.py:410`,
  `compiler/prelude/__spython_prelude__/enum.py:188`,
  `compiler/prelude/__spython_prelude__/enum.py:331` and 2 more.
  Proposal: Use primitive_kind(Rep::Str) in kind_of. In the prelude, prefer
  small predicates next to the readers, such as `is_int(x)` (a bool or an int)
  and `is_str(x)`, over constants: a global of a prelude module is loaded by a
  function at the start of the program, so constants add code to every module
  that uses `%`, a range or a Sequence. With predicates, enum.py, range.py and
  sequence.py lose all their numbers, and percent.give keeps its chain with a
  comment for each kind. If constants are chosen, measure the size at level 0
  before and after. In str.py, give the methods of recase and the cases names
  or distinct numbers.
  Joined: R161, Sets of cases travel as bare integers that only a docstring
  decodes.
- **R066**, low, in part, `compiler/src/lower/structural.rs:35`: `Call.types`
  of a structural function is a list whose meaning depends on the kind, the
  method and the position.
  Also: `compiler/src/lower/structural.rs:279`,
  `compiler/src/lower/structural.rs:818`,
  `compiler/src/lower/structural.rs:871`,
  `compiler/src/lower/structural.rs:901` and 1 more.
  Seen: The list is as described. structural_method fills it with the item,
  with nothing, or with the arguments of the type followed by the default.
  get_arm reads types.get(2), may_reach returns false for an empty list, and
  structural_body then drops Ok(None) and Err arms, which leaves
  Stmt::Unreachable. The defect is latent: for a Sequence without a type (Len,
  Index, Count, Contains) every class in `takes` has an arm, since
  index_object, count_object and contains_object take any value, and the
  finding found no failing program either. The cost is only for a later change.
  The proposal needs one correction: Method is Copy and is compared with == in
  many places, so it should not carry a TypeArg.
  Proposal: Replace types: Vec<TypeArg> by an enum in Call, such as
  Types::None, Types::Item(TypeArg), Types::Mapping { key, value, default:
  Option<TypeArg> } and Types::View(Vec<TypeArg>). Leave Method as a Copy enum
  without data. get_arm reads the default from the enum. may_reach matches it
  and returns true for Types::None on a Sequence, so that an arm that does not
  lower refuses the program in place of a trap.
- **R070**, low, `compiler/src/lower/special.rs:1040`: special_truth and
  uniform_truth return `Result<Result<Expr, Expr>, Error>`, where the inner Err
  is not an error.
  Also: `compiler/src/lower/special.rs:1082`, `compiler/src/lower/expr.rs:114`.
  Proposal: Move the fallback into the callee: make the free `truth` of expr.rs
  pub(super) under a name that differs from the method, such as `plain_truth`;
  special_truth and uniform_truth return Result<Expr, Error> and call it where
  they give Ok(Err(value)) today. special_truth then takes the place of
  truth_of_shape, with its name and its order of parameters.
- **R072**, low, `compiler/src/lower/capture.rs:280`: The analysis of the
  captures skips what it does not know, and the lookup of its result takes a
  missing function as safe.
  Also: `compiler/src/lower/closure.rs:270`,
  `compiler/src/lower/capture.rs:485`, `compiler/src/lower/capture.rs:497`.
  Proposal: List the remaining statements in Walk::stmt with no wildcard. Bind
  every parameter in Free::lambda and Free::def, with the variadic ones.
  Captures::of(function, name) panics when the scope is of a def and has no
  record of the function. For a lambda, whose scope has Captures::default(),
  and for a generator expression, which records only the reads of its own
  names, a missing record means that the value is always there, so they need a
  variant that says so.
- **R082**, low, `compiler/src/lower/set.rs:27`: SetMethod loses which test the
  method is, so the name of the method goes on as a string and is parsed twice.
  Also: `compiler/src/lower/set.rs:40`, `compiler/src/lower/set.rs:54`,
  `compiler/src/lower/set.rs:76`, `compiler/src/lower/set.rs:96` and 2 more.
  Proposal: `enum SetCall { Test(SetTest), Combine { op: SetOp, update: bool }
  }`, where SetTest gives the two names of the prelude as literals.
  Special::SetIterable carries the SetCall that is_set_iterable_method, now
  returning Option<SetCall>, parsed. Split set_iterable_method into the test
  and the combination, with matches on `op` without `_`. Keep the start of
  Difference and Intersection without arguments as a copy, and the test of
  `union` with the receiver itself.
- **R104**, low, in part, `compiler/library/src/stub.rs:151`: The join takes a
  name that a stub binds in a form it does not read for a builtin, and copies
  it into the text.
  Also: `compiler/library/src/typed.rs:495`, `compiler/library/src/stub.rs:68`,
  `compiler/library/src/stub.rs:111`, `compiler/library/src/stub.rs:262`.
  Seen: Stub::read drops every Assign that is no TypeVar of `typing`, and
  Join::name takes a name without an entry for a builtin, so a `_P` of
  atexit.pyi, abc.pyi or _operator.pyi goes bare into the text. Two of the
  examples are wrong: contextlib.pyi, functools.pyi and types.pyi have a
  TypeVar of `typing` with `default=`, which type_var already refuses with
  Error::Stub. No module of today is affected, and
  the_checker_finds_nothing_in_the_library fails for a name that is not
  defined, so the cost is a worse error for who adds a module. Taking
  typing_extensions as typing would make warnings.pyi fail at once, for `_W_co`
  with `default=`, even when no type of the file reads it.
  Proposal: Record an Assign at the top of a stub that the join does not read,
  a dunder apart, as Name::Unread with its text, and give Error::Stub(text)
  when a type reads it. Do the same for a TypeVar with a `default`, so the
  error comes only when a type reads it, and only then accept typing_extensions
  in typing_name; the test of the join with TypeVar('T', default=int) has to
  read T. Overload and TypeAlias can go through typing_name. The table of
  builtins is optional after that.
- **R105**, low, `compiler/src/lower/mod.rs:871`: The id and the load of a
  module are in the `RefCell` of its names, where a module of the prelude has
  the id of the main one.
  Also: `compiler/src/lower/mod.rs:873`, `compiler/src/lower/mod.rs:133`,
  `compiler/src/lower/mod.rs:527`, `compiler/src/ir.rs:204` and 5 more.
  Proposal: Put the id in the enum that `Unit::new` receives:
  `Module::Main(name)`, `Module::Imported { id, name }`,
  `Module::Prelude(name)`. Remove `Default` from `ModuleId`.
  `Unit::module_id()` gives `Option<ModuleId>`, `None` for the prelude, and
  `first_globals` matches on the variant. `declare_loads` fills a table of
  `Load` in `Lowering` indexed by module, and one `imported_units()` replaces
  the four `skip(1)`. The two places in name_error.rs that take `names.module`
  ask the unit.
- **R107**, low, `compiler/library/src/typed.rs:352`: The errors of the join
  name another problem than the one it found.
  Also: `compiler/library/src/typed.rs:342`,
  `compiler/library/src/typed.rs:122`, `compiler/library/src/typed.rs:343`,
  `compiler/library/src/stub.rs:92` and 1 more.
  Proposal: Variants for a decorated function that needs overloads, for a
  module without a stub, for a function with several signatures where one is
  needed, and for one with overloads in typeshed and no signature of ours.
  Error::Stub keeps only the text of a statement. Put file.path in the panic of
  modules(). The test what_the_join_does_not_take_is_an_error changes with
  them, and gets the case of the decorator, which it does not have.
- **R114**, low, `compiler/src/lower/class_value.rs:226`: The class that a
  class value holds travels as a `(ClassId, bool)` whose `bool` each doc
  comment has to explain.
  Also: `compiler/src/lower/class_value.rs:87`,
  `compiler/src/lower/class_value.rs:144`,
  `compiler/src/lower/class_value.rs:192`,
  `compiler/src/lower/class_value.rs:215` and 5 more.
  Proposal: enum HeldClass { Exactly(ClassId), Descendant(ClassId) } in
  class_value.rs, with class() and a method of Lowering that gives the
  candidate classes. class_value_of returns it, and the functions of
  class_value.rs, exceptions.rs and Raised::Value take it.
  Joined: R091, A class value is a `(ClassId, bool)` whose flag only the docs
  name.
- **R118**, low, `compiler/src/emit/repr/float.rs:20`: The check that the
  digits of a float fit in the scratch area tests a copied number, not the
  constant of the builtins.
  Also: `compiler/src/emit/repr/float.rs:434`,
  `compiler/builtins/src/round.rs:24`.
  Proposal: Move DIGITS and DIGITS_TEXT_MAX to compiler/builtins/src/limits.rs,
  a file with constants only. Include it from the compiler with `#[path]`, with
  a comment that says why, and delete the copy in float.rs.
- **R121**, low, `compiler/src/emit/repr/mod.rs:2362`: The facade of int relies
  on an int being an i32 in several places, though IntRepr is there to take
  another variant.
  Also: `compiler/src/emit/repr/mod.rs:2378`,
  `compiler/src/emit/repr/mod.rs:2635`, `compiler/src/emit/repr/mod.rs:1736`,
  `compiler/src/emit/repr/mod.rs:1763` and 4 more.
  Proposal: Fix the places that cost nothing now: an i32 comparison for the
  order of two strs, as_i32 on the names in add_func_eq, the i32 kept in
  add_identity with small_as_int at the returns, and the doc of box_int. For
  str_set and float_digits, use temporaries as str_slice does. If the extra
  locals are not wanted before the variant exists, keep a comment there that
  names the assumption.
- **R123**, low, `compiler/src/emit/repr/mod.rs:649`: Reprs can be used before
  it is linked, and a table that nobody set reads as an empty one.
  Also: `compiler/src/emit/repr/mod.rs:657`,
  `compiler/src/emit/repr/mod.rs:670`, `compiler/src/emit/repr/mod.rs:676`,
  `compiler/src/emit/repr/mod.rs:1778` and 3 more.
  Proposal: One struct with the tables, built whole in emit/mod.rs and given to
  one `link` with the data of the exceptions. Reprs keeps it in an Option read
  by an accessor that expects it. func_repr and str_repr stay Option inside it,
  since a program may have none.
- **R127**, low, `compiler/src/emit/repr/mod.rs:51`: How an optional field
  shows that it has no value is decided in needs_flag and again in mark_absent,
  and None in a place means three things.
  Also: `compiler/src/emit/repr/mod.rs:483`,
  `compiler/src/emit/repr/mod.rs:131`, `compiler/src/emit/repr/mod.rs:950`,
  `compiler/src/emit/repr/mod.rs:1032`.
  Proposal: One `absence(rep)` that both layout.rs and mark_absent use, with
  needs_flag as `absence(rep) == Flag`. Rename empty_fields to `places` with a
  named struct for the place. Fill the kind of each place in one step after the
  sentinels exist, or keep Option<Absent> with a doc that says what None means.
- **R130**, low, `compiler/src/emit/mod.rs:812`: The exit of a finally is a
  bare i32, and leave_loop takes every value but WHICH_BREAK for a continue.
  Also: `compiler/src/emit/mod.rs:389`, `compiler/src/emit/mod.rs:877`,
  `compiler/src/emit/mod.rs:1088`, `compiler/src/emit/mod.rs:384`.
  Proposal: An `enum LoopExit { Break, Continue }` for leave_loop and an `enum
  Jump { Return, Loop(LoopExit) }` with a method that gives its i32, for
  jump_to_cleanup and for Cleanup::jumps. finally walks the jumps recorded, in
  a fixed order so that the module does not change. The codes of the end and of
  the raise stay as constants used in finally alone. Do it in the same area as
  128, after its fix.
  Joined: R227, The way out of a `try` with a `finally` is an `i32` constant in
  the emitter.
- **R132**, low, `compiler/src/emit/mod.rs:314`: The handlers of Code::caught
  are a pair with a bool that no comment explains.
  Also: `compiler/src/emit/mod.rs:686`, `compiler/src/emit/mod.rs:1024`,
  `compiler/src/emit/generator.rs:306`.
  Proposal: A `struct Caught { exception: LocalIdx, has_frame: bool }`, Copy,
  with a doc on each field, in Code::caught, handler and Stmt::Reraise. Rename
  Generator::frame to `saved`.
- **R138**, low, `compiler/src/emit/module.rs:643`: `FuncState::free` takes a
  local that is not in use, so a second `free` hands the same local to two
  temporaries.
  Also: `compiler/src/emit/module.rs:629`, `compiler/src/emit/module.rs:619`.
  Proposal: In free, find the local in `used`, take it out with expect("a
  temporary in use"), and push the entry with its type to `free`. It is a few
  lines and covers a double free and a free of a plain local. The type Temp
  that free consumes is not worth it, since the locals are Copy and are read
  many times between temp and free.
- **R139**, low, `compiler/src/emit/module.rs:99`: `ModuleState` counts by hand
  the globals, tags, data segments and imports that the sections already count.
  Also: `compiler/src/emit/module.rs:105`, `compiler/src/emit/module.rs:107`,
  `compiler/src/emit/module.rs:112`,
  `compiler/src/emit/module/builtins.rs:296`.
  Proposal: Remove the four fields. Read `len()` of the section before the push
  for the new index, use `self.data.len()` in DataCountSection, and
  `self.imports.len()` behind a small method for the number of imported
  functions, which module.rs uses in five places.
- **R142**, low, in part, `compiler/src/emit/module/builtins.rs:237`:
  `ModuleState::builtin` takes the name of a builtin as a string, checked only
  when a program that uses it compiles.
  Also: `compiler/src/emit/repr/float.rs:313`,
  `compiler/src/emit/repr/float.rs:574`, `compiler/src/emit/repr/mod.rs:2532`.
  Seen: ModuleState::builtin takes a &str and panics for an unknown name. But
  most of the set is already typed: MathFunc::ALL, FloatFunc2::ALL,
  MathFunc2::builtin, CodePointSet and Case hold the names, and only about 12
  literals are left in float.rs, str.rs and repr/mod.rs. An enum of 59 variants
  would list the names of those enums a second time. What is missing is an
  early check that the names exist.
  Proposal: Keep the typed enums as the source of the names, and give MathFunc
  and FloatFunc2 a `builtin()` with the full name, as MathFunc2, CodePointSet
  and Case have, so a grep finds it and format! goes away. Turn the few
  remaining literals into constants or a small enum in module/builtins.rs. Add
  a unit test that every name is in LIBRARY.exports.
- **R146**, low, `compiler/src/ir.rs:344`: ir::Func holds an alias, a plain
  function and the code of a value in one struct, where most combinations make
  no sense.
  Also: `compiler/src/emit/mod.rs:40`, `compiler/src/emit/mod.rs:94`,
  `compiler/src/emit/mod.rs:125`, `compiler/src/emit/mod.rs:248` and 2 more.
  Proposal: enum Func { Alias(FuncId), Code(Code) } with role: Role { Plain,
  Value { ty, captures, kind }, Generator { ty, captures } } in Code. Code::new
  stays the constructor of the plain role. `ordered` is filled for every id at
  lower/mod.rs:320, so it goes in Code and an alias has none, or it stays
  beside the enum. Also update spread.rs (the forms and targets), live.rs (the
  generator filter) and program_func of emit. One accessor captures() serves
  the two loops at the start of emit.
  Joined: R224, `Func` allows combinations of value, captures, kind, alias and
  generator that only comments exclude.
- **R149**, low, `compiler/src/cpython/re.rs:17`: The tables of the frames of
  the standard library are tuples of strings, with a different order in each
  file.
  Also: `compiler/src/cpython/re.rs:133`, `compiler/src/cpython/enums.rs:10`,
  `compiler/src/cpython/codecs.rs:12`, `compiler/src/cpython/dataclasses.rs:48`
  and 1 more.
  Proposal: In cpython/mod.rs, define a struct with named fields for a row
  (own, path, name, line, code, and an Option of a struct for the call with
  other marks). Use it for re, enums and codecs, with one lookup in
  library_frame by module and qualified name, and delete own_frame and CALLS.
  For REPLACE_FRAMES use only the part without `own`, as a struct of path,
  name, line and code that the row contains. Let traceback::frame and
  library_site share the function that writes the File line. The macro frame!
  stays, since it works in concat!.
  Joined: R051, The tables of frames of the standard library are tuples of
  strings whose first field means another thing in each table.
- **R160**, low, `compiler/prelude/__spython_prelude__/percent.py:45`:
  `Percent` keeps the same pause in three different numberings: the result of
  `need`, `wanted` and `stage`.
  Also: `compiler/prelude/__spython_prelude__/percent.py:96`,
  `compiler/prelude/__spython_prelude__/percent.py:165`,
  `compiler/prelude/__spython_prelude__/percent.py:204`,
  `compiler/prelude/__spython_prelude__/percent.py:242` and 1 more.
  Proposal: Delete `stage`. `need` picks the continuation from the old `wanted`
  (KEY to `flags`, WIDTH to `next_ch` and `precision_part`, PRECISION to
  `next_ch` and `conversion`, else the text), and stores in `wanted` the result
  it returns, in one place, with the body in a method that only returns. Name
  the values with module constants END, WIDTH, PRECISION, VALUE and KEY, as
  re_constants.py does, and check the size of a program with `%`.
- **R164**, low, `compiler/prelude/__spython_prelude__/enum.py:35`: `EnumType`
  holds the state of a flag for every enum, behind three `bool`s that depend on
  each other.
  Also: `compiler/prelude/__spython_prelude__/enum.py:51`,
  `compiler/prelude/__spython_prelude__/enum.py:118`,
  `compiler/prelude/__spython_prelude__/enum.py:123`,
  `compiler/prelude/__spython_prelude__/enum.py:135` and 3 more.
  Proposal: Make `FlagType[M](EnumType[M])` with the flag fields, methods and
  overrides. `enum_value` makes a FlagType when `declared.flag` is set, and
  `enum_method` looks up `flag_of`, `flag_iter` and `invert` in FlagType. The
  type of a class as a value stays `EnumType`, the base. `keep` and `hex` stay
  as fields of FlagType, or become one boundary with three values, as `hex`
  only comes with `keep`. Measure the size of a program with a Flag and of one
  with a plain Enum.
- **R167**, low, `compiler/prelude/__spython_prelude__/percent.py:503`: Helpers
  that always raise or stop are typed as `-> None` or `-> str`.
  Also: `compiler/prelude/__spython_prelude__/int.py:272`,
  `compiler/prelude/__spython_prelude__/int.py:279`,
  `compiler/prelude/__spython_prelude__/float.py:32`,
  `compiler/prelude/__spython_prelude__/format.py:204` and 1 more.
  Proposal: Give `-> NoReturn` to `wrong_type`, `invalid`, `too_large`,
  `ratio_too_large`, `invalid_separator`, `unknown` and `zip_error`, and call
  `unknown(k, name)` without `return` in format.py. Check that the code after
  each call still compiles, since the checker gives no types to code that it
  sees as unreachable.
- **R176**, low, `engine/src/checker.rs:425`: Two booleans say which scope the
  checker is in, and one of their four values is impossible.
  Also: `engine/src/checker.rs:426`, `engine/src/checker.rs:430`,
  `engine/src/checker.rs:1792`, `engine/src/checker.rs:1845`.
  Proposal: Use enum Scope { Module, Class, Function { return_type:
  Option<Shape> } } in one field, with a method in_scope(scope, body) that
  replaces the field, visits the body and puts the old scope back. in_doctest
  stays a field of its own, saved by the def arm. The arm of Stmt::Return
  clones the shape, or takes it out and puts it back as it does now.
- **R188**, low, `engine/src/doctests.rs:205`: What is wrong with a docstring
  is split in four lists and four functions, though `Malformed` with its kind
  already says it.
  Also: `engine/src/doctests.rs:846`, `engine/src/doctests.rs:861`,
  `engine/src/doctests.rs:876`, `engine/src/doctests.rs:892` and 1 more.
  Proposal: Use one Vec<DoctestProblem> with a kind, and one
  problem_diagnostics whose match gives the lint and the text. parse_doc finds
  only the malformed lines, so keep its enum and wrap it, as
  DoctestProblemKind::Malformed(MalformedKind) beside NeverRuns, UnderNameCheck
  and TestDict, so that parse_doc cannot give a kind it never finds. Check that
  the diagnostics keep their order.
- **R193**, low, `compiler/builtins/src/round.rs:50`: The mode of `digits` is a
  bare `i32`, and a mode that does not exist rounds as mode 3.
  Also: `compiler/builtins/src/round.rs:82`,
  `compiler/builtins/src/round.rs:87`.
  Proposal: An enum Mode { Shortest, Significant(NonZeroU32), AfterPoint(u32) }
  that `digits` takes, and that f64_digits builds from the two i32s. The crate
  cannot panic, so a pair that is no mode gives the length 0, and the emitted
  code or format.py has to stop on it with a message, since today the loop that
  looks for the `e` in format.py would run off the start of an empty text.
- **R213**, low, `compiler/src/lower/mod.rs:661`: The memo tables of every
  module are fields of Lowering and of Classes, though most have one file as
  their user.
  Also: `compiler/src/lower/mod.rs:141`, `compiler/src/lower/class.rs:58`.
  Proposal: One struct with Default and private fields for each file that owns
  its memos, held as one field of Lowering, starting with closure.rs,
  exceptions.rs, name_error.rs and tuple.rs. A field with a second reader gets
  a method of the owner. Do it after the Context of 232, which takes other
  fields out of Lowering, one file per commit.
- **R220**, low, `compiler/src/lower/mod.rs:3589`: A reserved function that
  never gets its code becomes an empty function in silence.
  Also: `compiler/src/lower/mod.rs:3604`, `compiler/src/lower/mod.rs:296`,
  `compiler/src/lower/mod.rs:3167`, `compiler/src/lower/mod.rs:3190`.
  Proposal: Keep `Vec<Option<Func>>` through the rounds, and after the loop
  turn it into `Vec<Func>` with a panic that names the FuncId and its
  signature. First run the whole test suite with the check, since a function
  reserved and never called may have no code on purpose; such a place should
  then reserve later or define a `Stmt::Unreachable`. The readers of `funcs`
  between the rounds must take the Option. Correct the text of the assertion to
  "code without a function".
- **R223**, low, in part, `compiler/src/lower/special.rs:776`: Pairs and tuples
  with a `bool` that has no name.
  Also: `compiler/src/lower/special.rs:25`,
  `compiler/src/lower/special.rs:451`, `compiler/src/lower/special.rs:1509`,
  `compiler/src/lower/class_value.rs:192` and 10 more.
  Seen: Beyond the class value of 114, the pairs are of few places. (FuncId,
  bool) for the method of == and its negation is in special.rs (25, 451, 776,
  1509), where ((func, not), fixed): ((FuncId, bool), bool) is hard to read.
  Captures.funcs has true for a read that may come before the value, while
  Found.before in the same file is the opposite. late_seen is a tuple that the
  code only compares as a whole, so names add little there.
  Proposal: A struct for the method of an operator, { func, negated }, used by
  eq_method, operator_method, operator_arm and Found of special.rs. In
  capture.rs, a struct { name, unbound } in Captures.funcs. Leave late_seen and
  the pair in the normalizers as they are. The class value is R114.
- **R225**, low, in part, `compiler/src/ir.rs:1321`: The IR allows empty and
  impossible nodes that the emitter meets with `expect` and `unreachable!`.
  Also: `compiler/src/ir.rs:1326`, `compiler/src/ir.rs:1784`,
  `compiler/src/ir.rs:2040`, `compiler/src/emit/mod.rs:2543` and 2 more.
  Seen: Expr::MinMax has an expect in Expr::rep and an unreachable in emit.
  Only call.rs:1107 builds it, and the first value is apart there already.
  Literal::Boxed(Box<Literal>) accepts any literal and ends in unreachable at
  emit/repr/mod.rs:625. For Compare, the unreachable is real, but about 30
  sites build it with vec![(op, x)] of one item, so one more field at each site
  makes them longer for no known mistake.
  Proposal: MinMax { op, first: Box<Expr>, rest: Vec<Expr> }, and Boxed(Number)
  with enum Number { Int, Float, Bool }. For Compare, first add a constructor
  Expr::compare(left, op, right) that the sites of one comparison use, and then
  split the first link in the variant, so only the constructor and the chain of
  expr.rs change.
- **R234**, low, `compiler/src/lower/prelude.rs:1418`: prelude_copy records a
  function before its body lowers, so an error that a caller drops comes back
  at the end and refuses the program.
  Also: `compiler/src/lower/mod.rs:3585`, `compiler/src/lower/protocol.rs:930`,
  `compiler/src/lower/structural.rs:475`, `compiler/src/lower/special.rs:870`
  and 1 more.
  Proposal: In prelude_copy, when the body gives an error, remove the key from
  prelude_funcs and store for `func` in `lowered` a body of Stmt::Unreachable,
  then return the error. The next call then lowers again and gets the same
  error, and the queue has nothing left to refuse. The recursive callers inside
  the failed body get the error too, so they become unreachable the same way.
  Add a unit test with a call that fails and is dropped, if a prelude function
  that refuses a type can be found.

## Repeated decisions and long functions

- **R032**, medium, `compiler/src/lower/class.rs:8221`: What the compiler does
  with a special method is written in several lists that have to agree.
  Also: `compiler/src/lower/class.rs:2561`, `compiler/src/lower/class.rs:8208`,
  `compiler/src/lower/class.rs:8298`, `compiler/src/lower/class.rs:7341` and 3
  more.
  Seen: COMPILED_SPECIAL (class.rs:8221) and the matches of check_special
  (2561) both list the names, and a name only in the first falls to `_ if
  COMPILED_SPECIAL.contains(&name)` and is checked as a binary operator. The
  guard is written twice with the same four terms, at 7341 and 7830, with the
  exception of __post_init__ in one and of __init__ and the prelude in the
  other. LOWERED_SPECIAL (protocol.rs:1154) lists 24 names again. ARITH and
  OPERATORS (special.rs) have the same 13 operators in two orders, where only
  ARITH needs its order, for the codes, and the users of OPERATORS
  (protocol.rs:174 and a test) do not depend on it. The test at special.rs:1829
  ties only the operators. plans/009 names the lists to edit for a new method
  (line 4764) but gives no reason for having several. LOWERED_SPECIAL is a
  different set on purpose, since a Protocol does not lower __hash__ or __eq__.
  Proposal: One `special_form(name) -> Option<SpecialForm>` in special.rs with
  variants for unary with its result, equality, order, binary operator, item
  with its count and result, format, text, free and pickle, taking the names of
  the operators from arith_methods and inplace_method. check_special matches on
  it, and one test replaces the two guards, with the exceptions of each body
  (__init__, __post_init__, the prelude) kept at the caller. COMPILED_SPECIAL,
  PICKLE_SPECIAL and is_conversion go away. For the Protocol, keep the set of
  what it lowers as a match on the form, plus the few names that it leaves out.
  Replace OPERATORS by ARITH. Move the list of the doc of check_special to the
  variants.
  Joined: R024, Three hand-written lists and a signature match decide which
  special methods exist and what form each has.
- **R041**, medium, `compiler/src/lower/mod.rs:248`: The loop of
  `lower_program` that waits for late code lists its conditions apart from the
  work, and only a debug build sees a miss.
  Also: `compiler/src/lower/mod.rs:282`, `compiler/src/lower/mod.rs:294`,
  `compiler/src/lower/mod.rs:3582`, `compiler/src/lower/mod.rs:856`.
  Seen: The loop of lower_program has a step for each kind of late work and a
  break of eight negated conditions, with `pending`, `pending_str`, with_repr,
  with_str and late_seen beside it. lower_queue leaves an empty function for
  one without code, and only a debug_assert on `lowered` looks at the end. For
  233: late_state counts late functions, classes, instantiated classes, builtin
  objects and any_args, and its doc says that nothing else matters, while the
  keys of func_normalizer and is_function read func_types.list.len(), and
  others read staticmethods, value_getters and classes.objects. Commits
  7978d9de and 99a1af79 each had to add a missing term to late_state. No
  program that reaches a missed round was found, so it is a trap for the next
  change and not a known wrong result.
  Proposal: As proposed: `finish(&self, ..)` with `while changed`, where each
  step returns whether it did work. lower_queue must return true when it
  lowered or replaced any function, since it runs after define_late and may add
  a class, a type of function or a staticmethod. The last round then does
  nothing, and late_seen, late_state and late_stale go away, because each Late
  already compares its own key when define_late runs. lower_queue records the
  reserved ids without code, and an `assert!` at the end names the ones left.
  Joined: R233, late_state lists by hand what the late functions read, says
  that they read nothing else, and leaves out four things that they read.
- **R048**, medium, `compiler/src/lower/expr.rs:2607`: The shape of a
  comparison is built by hand in each branch: four Expr::Compare tails and
  three loops of Expr::Chain.
  Also: `compiler/src/lower/expr.rs:2633`, `compiler/src/lower/expr.rs:2661`,
  `compiler/src/lower/expr.rs:2673`, `compiler/src/lower/expr.rs:2465` and 3
  more.
  Seen: The four Compare tails (expr.rs 2596-2690) and the three Chain loops
  (expr.rs union_chain, tuple.rs tuple_compare, special.rs special_compare) are
  as described, and no `list_compare` exists. The copies already diverged into
  a bug. Only special_compare turns an operand of None into a uniform value.
  With `def n() -> None: print('n')` and `def f(u: tuple[int, int]) -> bool:
  return u != n() != u`, `print(f((1, 2)))` gives n / True in CPython, and
  spython ends with an internal error, exit 101, panic at
  compiler/src/emit/mod.rs:2650 'an operand has a value'. The same chain over
  `int | str` values works. The checker refuses a literal `== None`, so the
  program needs a call that gives None.
  Proposal: First commit, with the program above as a failing test: one `chain`
  method that owns the loop, the coercion of an operand of None to Uniform and
  the update of the left side, used by tuple_compare, special_compare and
  union_chain. union_chain carries (reps, node) and the others carry a shape,
  so make the data beside each operand generic: `chain<T: Clone>(first: (Expr,
  T), rest: Vec<(CmpOp, (Expr, T))>, test: impl FnMut(CmpOp, (Expr, T), (Expr,
  T)) -> Result<Expr, Error>)`. Keep the check of union_chain that each test is
  a bool. Second commit: a helper that coerces the operands to a rep and builds
  Expr::Compare, for the four tails, with a correct text in the expect.
- **R134**, medium, `compiler/src/emit/layout.rs:85`: The order of the types of
  the rec group is decided once in `Layout` and again in `Reprs::new`, joined
  by a tuple of four `usize`.
  Also: `compiler/src/emit/layout.rs:423`, `compiler/src/emit/layout.rs:430`,
  `compiler/src/emit/layout.rs:439`, `compiler/src/emit/layout.rs:446` and 4
  more.
  Seen: Layout::array, func, closure, cell and repr_node each repeat the sum of
  the counts before them, and Reprs::new pushes the composites by hand in the
  same order in another file. The debug_assert_eq! checks cover only the
  arrays, the root and the classes, so exact types, functions, closures, cells
  and the node are not compared. The counts arrive as a tuple of four usize.
  The group has grown before, as with the closures and cells of b8ce1647, and
  each kind means edits in both files.
  Proposal: Give Layout a struct with named counts and compute the start of
  each section once, so each accessor is a start plus an index. Build the group
  with a small builder whose push takes the expected TypeIdx (layout.class,
  exact, array, func, closure, cell, repr_node) and asserts that it is the next
  index. The slicing with split_off, truncate and pop and the three debug
  asserts then go away. Move the building out of Reprs::new to a function of
  its own.
  Joined: R120, The order of the types in the rec group is written in Layout
  and again in Reprs::new, and only the arrays and the classes are compared.
- **R007**, low, in part, `compiler/src/lower/class.rs:4775`: Each function
  that a class gets from the compiler repeats its own cache, and exact_repr
  stores its result at seven places.
  Also: `compiler/src/lower/class.rs:4792`, `compiler/src/lower/class.rs:4813`,
  `compiler/src/lower/class.rs:4850`, `compiler/src/lower/class.rs:4877` and 8
  more.
  Seen: own_repr is stored at seven places (class.rs:4792, 4813, 4850, 4877,
  4899, 4952, 5027), three after an own body in exact_repr and four in the
  functions that it calls, some before the body and some after. No store is
  missing or late today. The wide proposal does not fit the others: class_init
  and reinit reserve with fills and with a frame flag, dataclass_repr reserves
  two functions and caches the wrapper, own_truth and own_hash are cached by
  the class that writes the method (hash.rs:309-398, special.rs:1187), and
  has_repr_in reads the presence of own_repr (4726). One helper for all of them
  would need parameters for the frame, the locals, the fills and the owner. The
  other fields have one or two stores each.
  Proposal: Limit the change to the repr. exact_repr reserves the function,
  stores it in own_repr before any body, and then defines it with what the form
  gives: the body, the locals and whether it has a frame. tuple_repr,
  global_flag_repr, named_tuple_repr and the arms of a plain class and of an
  Enum return only that. dataclass_repr returns the body of the wrapper and
  keeps its inner function to itself. Leave the other caches as they are.
- **R009**, low, `compiler/src/lower/class.rs:3984`: The text of the
  AttributeError of None is formatted by hand before each call of not_none.
  Also: `compiler/src/lower/class.rs:3705`, `compiler/src/lower/class.rs:3844`,
  `compiler/src/lower/class.rs:3963`, `compiler/src/lower/class.rs:4048` and 4
  more.
  Proposal: `not_none(object, access: Access, attr)` with `enum Access { Read,
  Store }`, which formats the text. The eight callers pass Access::Read or
  Access::Store.
- **R016**, low, `compiler/prelude/__spython_prelude__/list.py:300`: Each
  search of a container is written twice, once for `T` and once for `object`,
  though one generic function serves both.
  Also: `compiler/prelude/__spython_prelude__/list.py:287`,
  `compiler/prelude/__spython_prelude__/list.py:217`,
  `compiler/prelude/__spython_prelude__/list.py:239`,
  `compiler/prelude/__spython_prelude__/list.py:208` and 12 more.
  Proposal: `find_item[T, U]` and `count_item[T, U]` in list.py and tuple.py, a
  `holds[U]` in `DictValues` and a `has_pair[A, B]` in `DictItems`. The methods
  that the lowering finds by name (`__contains__`, `index`, `count`,
  `contains_object`, `index_object`, `count_object`, `contains_pair`) stay as
  calls of one line. Measure `x in xs` of a list, since its loop goes behind a
  call.
- **R017**, low, in part, `compiler/prelude/__spython_prelude__/set.py:374`:
  The test of a slot in use, `states[i] == 1`, is written in 16 places of
  set.py beside `next_slot`, which answers it.
  Also: `compiler/prelude/__spython_prelude__/set.py:51`,
  `compiler/prelude/__spython_prelude__/set.py:107`,
  `compiler/prelude/__spython_prelude__/set.py:253`,
  `compiler/prelude/__spython_prelude__/set.py:280` and 16 more.
  Seen: The 16 places in set.py are there, and next_slot and next_entry have
  the same loop. The loops do not differ on purpose: the hand-written ones also
  read the table again at each step. The cost is small, though, since each copy
  is one test. The three methods is_used, is_empty and is_removed would put a
  call in the probe loops of find and insert, which are the hot code, only to
  give names to three numbers.
  Proposal: Use next_slot in the loops of set.py that read the table from the
  object (frozen, merge, items_repr, __eq__, items_hash, issubset, __and__,
  __sub__, remove_all, toggle_all, SetIter.next). Use next_entry in Dict.__eq__
  (twice), Dict.items_repr and DictIterBase.step. Leave resize and the probe
  loops as they are. Name the states with module constants such as _EMPTY,
  _USED and _REMOVED, as re_engine.py does with its steps, instead of methods.
  Measure a loop over a set and over a dict before and after.
- **R025**, low, in part, `compiler/src/emit/repr/int.rs:17`: The limits of
  `int` are literal numbers in seven modules of the prelude and constants in
  two files of the compiler.
  Also: `compiler/src/lower/expr.rs:24`,
  `compiler/prelude/__spython_prelude__/int.py:217`,
  `compiler/prelude/__spython_prelude__/int.py:223`,
  `compiler/prelude/__spython_prelude__/int.py:281` and 13 more.
  Seen: The copies are real: MIN/MAX in emit/repr/int.rs, INT_MIN/INT_MAX in
  lower/expr.rs, the range test written three times in int.rs, VALUE and
  INT_MEMBER_VALUE, about 30 numbers in the prelude, and the texts of the width
  and the precision in format.py and percent.py. plans/010 plans the wider int.
  Two parts of the proposal do not work as written. The default of a parameter
  of a library method has to be a literal (lower/prelude.rs:527 refuses the
  call otherwise), so `endpos: int = 1073741823` in re.py stays. A constant of
  a prelude module is a global that a load function of the module sets, so
  using it in int.py, list.py and format.py adds that load to most programs and
  a global read in hot code such as list.grow. Messages built with str(INT_MAX)
  add code too.
  Proposal: In Rust, put INT_MIN and INT_MAX in ir.rs and use them in int.rs
  and lower/expr.rs. Add push_outside for add_check, add_pow and add_lshift,
  and one function for the end of the range text. Pass the place of the value
  of an int member to the emitter from enums::VALUE and delete
  INT_MEMBER_VALUE. In the prelude, give the texts of the width and the
  precision one function each in format.py, which percent.py imports, make
  number_of use count_value, and rename Percent.long_precision. Put the numbers
  in one small module with only the limits, and measure the size and the time
  of list.grow before using it there. Keep the literal defaults of re.py, with
  a comment that names the constant.
  Joined: R117, The range of an int, its test and the text of its error are
  each written in several places; R216, The range of int and the place of the
  value of an int member are written in lower and again in emit, not in ir.rs;
  R163, The largest `int` and the message of a format past it are written by
  hand in each reader.
- **R034**, low, `compiler/src/lower/class.rs:1348`: Each place that declares a
  class computes the ClassId from the length of the list and pushes by hand.
  Also: `compiler/src/lower/class.rs:1477`, `compiler/src/lower/class.rs:1574`,
  `compiler/src/lower/class.rs:1615`, `compiler/src/lower/class.rs:508` and 2
  more.
  Proposal: Add `Classes::add(&mut self, declared) -> ClassId`,
  `Classes::all(&self)` and `Classes::len(&self)`, and make `list` private. The
  four declarations call `add`, the loops at 508, 517, 554, 601 and 604 and
  `Lowering::all_classes` call `all`, and late.rs and mod.rs call `len`.
- **R040**, low, in part, `compiler/src/lower/mod.rs:4131`: The items of a
  `dict` in a `for` have two functions of the same name, and the type and the
  rep of the target are decided apart.
  Also: `compiler/src/lower/mod.rs:1776`, `compiler/src/lower/mod.rs:1784`,
  `compiler/src/lower/mod.rs:1824`, `compiler/src/lower/stmt.rs:973`.
  Seen: Both functions named `dict_loop` exist, and `declare_loops` finds the
  rep by one chain and the type by `loop_item_shape`. `for k, *v in d.items()`
  is refused with "a variable of this type", and `for k, *v in list(d.items())`
  gives what CPython gives. `iterator_item_shape` already gives the key, the
  value or the pair for the views, so the free function is redundant. One part
  of the proposal is not safe: the chain takes the rep from the class of the
  iterable, and it differs from `rep_of` of the type for an item of `Never`,
  which `type_arg` makes Uniform and `rep_of` does not take (PENDING.md records
  that split).
  Proposal: Delete the free `dict_loop`, and let a loop over a `dict`, a `set`
  or a view take its item from `iterated_shape`, so a pattern goes to
  `declare_pattern`, which handles the `*` target. In `declare_loops`, compute
  the shape once, and keep the rep that the list or the iterator of the
  iterable gives before falling to `rep_of(shape)`. Rename the method of
  stmt.rs to `dict_iterable`, and add the `for k, *v in d.items()` program as a
  test.
- **R045**, low, `compiler/src/lower/call.rs:1126`: pow() skips the split by
  type of **, and number_arith with six functions of number.py remains only for
  it.
  Also: `compiler/src/lower/expr.rs:2810`, `compiler/src/lower/expr.rs:2916`,
  `compiler/src/lower/expr.rs:3120`, `compiler/src/lower/expr.rs:3143` and 2
  more.
  Proposal: Move the split and the protocol step of the BinOp arm to a function
  that takes the node, the operator and the two operands with their nodes, and
  call it from lower_expr and pow. Then delete the prelude calls of
  number_arith with add, sub, mul, truediv, floordiv, mod and power, and neg
  with the uniform branches of unary_on. Keep as_float, as_int, absolute,
  rounded and rounded_to, which other code calls. Keep the refusal for a
  uniform operand that is no number, as a value of `object`. Put an unreachable
  in place of the deleted code first and run the tests.
- **R049**, low, `compiler/src/lower/expr.rs:1083`: The array reps of a prelude
  method are read by position out of its params in four places.
  Also: `compiler/src/lower/expr.rs:1278`, `compiler/src/lower/expr.rs:1365`,
  `compiler/src/lower/expr.rs:1608`.
  Proposal: `array_params<const N: usize>(&self, func: FuncId) -> [ArrayId;
  N]`, with the one `unreachable!`, used by `new_done`, `set` and `dict_args`.
  `new_done<const N: usize>(&self, class, items: [Vec<Expr>; N], site) -> Expr`
  builds the object and the call. `list_from` and `dict_done` become calls of
  it or go away, and `set` calls it after it lowers its items by
  `array_arg(array_params(done)[0]).rep`.
- **R056**, low, in part, `compiler/src/lower/prelude.rs:461`: bound_call and
  copy_method_call each match the arguments of a call to the parameters of the
  prelude, with different rules.
  Also: `compiler/src/lower/prelude.rs:580`,
  `compiler/src/lower/prelude.rs:648`.
  Seen: The duplication is there: bound_call writes by hand the push of
  push_arg and the test of in_place, both of which are in call.rs and used by
  copy_method_call. The two loops over slots, keywords and defaults are alike.
  The claim of a silent None is weaker than stated. The comment in
  copy_method_call says that 'None stands for a default that is not a literal'.
  The None then goes through prelude_args, so a parameter of int or float
  refuses it. The checker has already rejected a missing required argument. The
  defaults that I found in the methods of list.py and tuple.py are all None.
  Only a uniform parameter could take the None with no message, and no method
  does that today. Some differences are on purpose: bound_call takes the names
  of the stubs through the bindings and has the case of join, and
  copy_method_call picks the variants _or and _or_none and resolves the
  function after the arguments.
  Proposal: Use push_arg and in_place in bound_call. Move the fill of the
  defaults to one helper, `fill_defaults(params, &mut slots, &mut args, &mut
  kinds) -> Option<()>`, called by both, which refuses a parameter without a
  literal default instead of giving None. Write `= None` in the def of any
  prelude method that relied on it. Keep the two ways to find the parameter of
  a keyword and the choice of the function in each caller.
- **R060**, low, `compiler/src/lower/math.rs:43`: math_call lists the functions
  of math in `known` and again in the match below it.
  Also: `compiler/src/lower/math.rs:79`, `compiler/src/lower/math.rs:269`.
  Proposal: An enum of the functions of math with `of(member: &str) ->
  Option<Self>`, with MathFunc, MathFunc2 and FloatFunc2 as variants with data.
  None gives 'this function of math', and an arm that does not match the
  arguments gives the other message. math_unary takes the enum too.
- **R067**, low, `compiler/src/lower/special.rs:1544`: The 13 arithmetic
  operators are written in two lists of the same file, in different orders.
  Also: `compiler/src/lower/special.rs:1694`,
  `compiler/src/lower/special.rs:1837`, `compiler/src/lower/protocol.rs:174`.
  Proposal: Delete OPERATORS and use ARITH and COMPARE in the test. Add
  `Op::has_method(self, name: &str) -> bool` for the direct, the reflected and
  the inplace method, and call it in may_not_implement over ARITH and COMPARE,
  and in check_protocol_method over ARITH alone, since the comparisons there
  are decided by LOWERED_SPECIAL. ARITH becomes pub(super).
- **R068**, low, `compiler/src/lower/special.rs:478`: special_of and
  special_code each gather the arms of a special method, and special_of repeats
  which arms exist.
  Also: `compiler/src/lower/special.rs:512`,
  `compiler/src/lower/special.rs:482`, `compiler/src/lower/special.rs:567`.
  Proposal: Add `struct SpecialArms { fixed, with, builtins, tuples }` with
  `is_empty`, made by one `special_arms(node, method, reps, (classes,
  others))`. special_of reads `with` and `fixed` for its direct call and then
  gives the struct to special_body, and special_code is special_arms followed
  by special_body.
- **R069**, low, `compiler/src/lower/structural.rs:961`: The conversion to a
  uniform value has four spellings, and two of them skip the step that keeps
  the class of a NamedTuple.
  Also: `compiler/src/lower/special.rs:119`,
  `compiler/src/lower/special.rs:397`, `compiler/src/lower/special.rs:731`,
  `compiler/src/lower/special.rs:788` and 3 more.
  Proposal: Use self.uniform at these sites and in the other closures of the
  same name (binding.rs:290, class.rs:6820), delete the free function and the
  closures, and move the method from enums.rs to mod.rs beside coerce.
- **R074**, low, in part, `compiler/src/lower/call.rs:604`: Which parameter a
  keyword argument goes to is decided again in four functions.
  Also: `compiler/src/lower/call.rs:1850`, `compiler/src/lower/call.rs:896`,
  `compiler/src/lower/class.rs:6141`, `compiler/src/lower/prelude.rs:476`.
  Seen: each_argument (call.rs:624) and bindings_by_name (class.rs:6141) both
  use the shared bound_param with a search by name, so the rule itself is
  shared already and only the search is repeated. The ArgBindings with
  parameter_shape None exist only to feed each_argument. bound_call
  (prelude.rs:476) differs on purpose: a positional parameter may have another
  name in the prelude, and its messages name a method or a function.
  print_unpacked binds only keywords, after a run-time list of positionals.
  redefined_call goes through each_argument. No method passes None today. d.py
  and mv.py, with positional-only names, **kwargs, classmethod and print, match
  CPython.
  Proposal: Make bindings_by_name return Vec<Option<usize>>, the place of each
  argument, as a free function over &[(&str, ParamKind)] beside bound_param,
  and let each_argument take that slice with no Option. named_call passes the
  places of the checker or the ones of this function. bound_call and
  print_unpacked use only a shared search of a parameter by name, and keep
  their own loop.
- **R075**, low, `compiler/src/lower/call.rs:322`: `call_callee` lowers four
  kinds of callee in one function of 125 lines.
  Also: `compiler/src/lower/call.rs:149`.
  Proposal: Keep call_callee as the choice, with call_protocol_value,
  call_object, call_str_class and call_function_value. Keep the order of the
  tests, and the condition that the str case applies only when the rep of the
  callee is no function. In call_function_value, bind the arguments to
  parameters first and then lower them. The arguments still have to be kept in
  variables when their order differs from the one of the parameters.
- **R077**, low, `compiler/src/lower/binding.rs:395`: The qualified name of a
  `def` has two implementations with different answers.
  Also: `compiler/src/lower/yields.rs:537`.
  Proposal: Delete Lowering::qualified, and let binder and full_name call
  qualified_name(sig.unit.suite, def). Move Around and qualified_name to a file
  of their own, or to flow.rs. The message of a call with *xs of a method has
  to stay C.m, which the present tests of binding cover.
- **R080**, low, `compiler/src/lower/unpack.rs:27`: assign_all lowers a single
  target by one path and several targets by another that knows less.
  Also: `compiler/src/lower/unpack.rs:34`, `compiler/src/lower/unpack.rs:47`,
  `compiler/src/lower/unpack.rs:279`.
  Proposal: One assign_value(target, node, value) that does the union, the
  other iterable or the plain sequence, and then assign_to. assign_all calls it
  with the value for one target and with read_held(held) for each of several.
  items_only has to run before the value is held, and only when every target is
  a pattern, since a plain name sees the tuple. unpack_union evaluates its
  value once per call, which a held read allows.
- **R081**, low, `compiler/src/lower/unpack.rs:15`: How to read the length and
  an item of a list, a tuple or a str in place is written in unpack.rs and
  again in the for loop.
  Also: `compiler/src/lower/unpack.rs:224`, `compiler/src/lower/unpack.rs:399`,
  `compiler/src/lower/unpack.rs:428`, `compiler/src/lower/unpack.rs:471` and 1
  more.
  Proposal: Move Sequence out of unpack.rs beside list_object and tuple_copy,
  with sequence(rep), sequence_len(sequence, value, site) and
  sequence_item(sequence, value, index, site), and call them in items_of and in
  the for. list_field stays as the one helper that both use, and the closure
  `field` goes away. The for keeps its conversion of a tuple of a fixed length
  before the call.
- **R083**, low, in part, `compiler/src/lower/hash.rs:416`: Four matches of
  hash.rs say which reps have a hash, and the last one says yes to any rep it
  does not name.
  Also: `compiler/src/lower/hash.rs:57`, `compiler/src/lower/hash.rs:134`,
  `compiler/src/lower/hash.rs:175`.
  Seen: has_hash (hash.rs:416) is a negation, so a new Rep silently has a hash,
  and hash_value then falls into its last arm, where the debug_assert fails, or
  a release build refuses the program instead of using limit_hash
  (hash.rs:381). hashable_in and rep_hashable are exhaustive, so the compiler
  of Rust points at them. They also differ on purpose for Uniform: one looks at
  the classes of the shape, the other says true. A RepHash enum repeats most of
  Rep and still leaves a match in each function.
  Proposal: Write has_hash as an exhaustive match without a wildcard, so a new
  Rep has to answer there, and list the reps without a hash in the last arm of
  hash_value in place of `rep =>` with the debug_assert. The enum is not
  needed.
- **R084**, low, `compiler/src/lower/identity.rs:98`: Which values CPython may
  share is decided by two lists in identity.rs, one for id and one for is.
  Also: `compiler/src/lower/identity.rs:142`,
  `compiler/src/lower/identity.rs:155`.
  Proposal: In has_identity keep the tests of the shape alone (a structural
  type and `object`) and ask `!self.is_shared_class(class)` for each class of
  classes_in. Check two cases with tests: `id(range(3))` and `id(frozenset())`
  must stay refused, which needs classes_in to give the copy of the class, and
  `id` of a value of a Protocol now also looks at FrozenSet and Range among the
  classes made so far, so it may refuse more programs, as it does today for
  tuples.
- **R088**, low, `compiler/src/lower/stmt.rs:1034`: The message of an `assert`
  has its own rule for its argument, narrower than the one of `raise`.
  Also: `compiler/src/lower/stmt.rs:380`, `compiler/src/lower/stmt.rs:1162`,
  `compiler/tests/run/raise.rs:167`.
  Proposal: Take the `[arg]` arm of `raised` out as `exception_with_arg(class,
  arg, site) -> Result<Expr, Error>`, with the test of KeyError inside, and
  call it from `raised` and from the Assert arm. In the Assert arm the value of
  new_with_args has the rep of its class, so coerce it to the root of the
  exceptions, as raised_object does, before Stmt::Raise with the site of the
  condition. Delete exception_arg. Turn the test of the refusal into
  comparisons with CPython for an int, None, a tuple and an object of the
  program as the message.
- **R089**, low, `compiler/src/lower/stmt.rs:24`: The modules of the library,
  and the names each one has, are listed in the lowering of statements and
  again in the checker.
  Also: `compiler/src/lower/stmt.rs:33`, `compiler/src/lower/stmt.rs:1051`,
  `compiler/src/lower/stmt.rs:1056`, `engine/src/checker.rs:54` and 2 more.
  Proposal: First, `pub const BUILT_IN: [&str; 6]` in the crate library, read
  by available_modules and by is_library. Then, in the compiler, `enum
  KnownModule { Math, Enum, Dataclasses, Typing, Re, Sys }` with `named(&str)
  -> Option<Self>`, `name()` and `in_prelude()`, which takes the place of
  LIBRARIES. Imported::Library, library_member, import_member and member_of
  carry it, and the matches lose their wildcard. A test compares the enum with
  BUILT_IN. imported_modules lets an unknown module fall in the same variant
  before import_library refuses it, so that refusal has to come where the
  variant is made. Move is_library, ANNOTATION_NAMES and import_library to
  modules.rs, and cut the comment to why a name outside the list is refused.
  Joined: R026, The library modules that a program may import are listed
  separately in the checker and in the compiler; R102, The modules that the
  compiler knows itself (math, enum, dataclasses, typing, re, sys) are strings,
  listed again in four places.
- **R090**, low, `compiler/src/lower/name_error.rs:33`: `name_error_with` does
  the whole `NameError` hint in one function of about 280 lines, under six
  borrows of the state.
  Also: `compiler/src/lower/name_error.rs:41`,
  `compiler/src/lower/name_error.rs:59`,
  `compiler/src/lower/name_error.rs:147`,
  `compiler/src/lower/name_error.rs:167` and 1 more.
  Proposal: Split it into `frame_locals(&Scope)`, `candidate_groups(name,
  locals, first_globals, globals)` as a pure function, `self_attribute(name)`
  that gives one enum for a builtin value or an object with its classes,
  computed once and used by the refusal of a property too, and `flag_globals`
  with its own borrows. Do it as a refactor before the quadratic item of
  PENDING.md, with the order of the candidates unchanged.
  Joined: R235, name_error_with does five jobs in 284 lines while it holds six
  RefCells of the lowering borrowed.
- **R098**, low, `compiler/src/lower/comprehension.rs:32`: list_comp writes by
  hand the loop that filled does for the set and the dict comprehensions.
  Also: `compiler/src/lower/comprehension.rs:110`,
  `compiler/src/lower/comprehension.rs:119`.
  Proposal: `filled(start: Expr, loops, put)` holds `start` with `self.hold`
  and reads it with `read(held)`. `list_comp` passes `list_of_items(..)`, and
  `set_comp` and `dict_comp` pass `new_copy(..)`. The parameters `expr` and
  `class` of `filled` go.
- **R099**, low, `compiler/src/lower/iterators.rs:429`: The handler that
  catches one class of the prelude and raises the others again is written by
  hand at each site.
  Also: `compiler/src/lower/iterators.rs:771`,
  `compiler/src/lower/with.rs:128`.
  Proposal: Add `catch_class(&self, class: ClassId, then: Vec<Stmt>) ->
  Vec<Stmt>` beside instance_of_class in exceptions.rs, with the reason for the
  Reraise in its doc, and use it in the three places. Leave Stmt::Try in each
  one, since `frame` and the bodies differ.
- **R106**, low, in part, `compiler/src/lower/modules.rs:706`: The case of a
  missing name of a module is chosen twice, once for `ImportError` and once for
  `AttributeError`.
  Also: `compiler/src/lower/modules.rs:1026`.
  Seen: The two functions do share the order of the choice: `shadows(unit)`,
  then Loading, then the dot in the name. All else differs on purpose: the
  texts, the `repr` of the path against the plain one, the case of a submodule
  still loading, which only the AttributeError has, and a Result against a
  plain value. The common part is three tests. A `missing_text` that takes four
  ready texts would also force `import_error` to build the `repr` of a path out
  of ASCII, with the tables of Unicode, in the cases that do not use it.
  Proposal: One small function gives the case by the unit, as an enum
  `MissingName { Shadows, MayShadow, Partial }`, where the last two hold while
  the module loads, and the two callers match on it and build their own texts.
  Add a comment at `attribute_check` that CPython writes the path as it is
  there and with its `repr` in the ImportError.
- **R108**, low, in part, `compiler/library/src/typed.rs:315`: `Join::function`
  decides which signatures a program sees in one match and finds out again
  after it which case it took.
  Also: `compiler/library/src/typed.rs:329`,
  `compiler/library/src/typed.rs:346`, `compiler/library/src/typed.rs:350`.
  Seen: In Join::function the inner has_keywords is what makes `seen` be Some
  when ours is absent, and the outer one derives it again as ours.is_none() &&
  seen.is_some(). That is right today, since the arm (None, Some) is the only
  source, but it reads as a puzzle, and a new reason in that arm would turn off
  half of the check of the parameters. The function is about 75 lines with
  comments, in one place, and the split in three with a struct Signatures moves
  more than the problem needs.
  Proposal: Let each arm of the match say what it took: give has_keywords out
  of the match, or check the parameters inside each arm. Taking the writing of
  the overloads out to a function of its own is a fair second step. No struct
  is needed.
- **R116**, low, `compiler/src/emit/repr/float.rs:735`: The rule that turns a
  nan or an infinity of a math builtin into an exception is written again in
  each add_ function, and math.fmod has a whole path of its own that math_2
  already covers.
  Also: `compiler/src/emit/repr/float.rs:573`,
  `compiler/src/emit/repr/float.rs:609`, `compiler/src/emit/repr/float.rs:645`,
  `compiler/src/emit/repr/float.rs:766` and 6 more.
  Proposal: Add MathFunc2::Fmod ("fmod", "f64_fmod") and delete Expr::Fmod with
  its whole path, including the name in `known`. Add `lost_number(f, r, args)`
  beside lost_finite. Write one add_checked with the builtin, the parameter
  types, the f64 parameters to test, `domain: Option<Message>` and `overflow:
  Option<Message>`, and call it for math, math2, fma, ldexp and round_digits.
  Pass None as the overflow of fmod, so its function does not grow by a test
  that never passes.
- **R119**, low, `compiler/src/emit/repr/str.rs:743`: Each write of the program
  ends twice: the functions of the representations call end_write, and the
  emitter calls it again.
  Also: `compiler/src/emit/repr/float.rs:880`, `compiler/src/emit/mod.rs:2709`,
  `compiler/src/emit/runtime/host.rs:77`.
  Proposal: Remove the call in Emitter::write and say in the doc of
  Reprs::write that it ends the write, as one call of `write` in CPython.
- **R122**, low, `compiler/src/emit/repr/mod.rs:627`: The value of a rep that
  no read sees is written in four places, and the narrowest one makes the
  lowering refuse fields of an Enum.
  Also: `compiler/src/emit/repr/mod.rs:568`,
  `compiler/src/emit/repr/mod.rs:1424`, `compiler/src/emit/repr/mod.rs:1408`,
  `compiler/src/emit/repr/mod.rs:3010` and 1 more.
  Proposal: Let Literal::Unset(rep) push `zero` of value_type(rep), nothing for
  Rep::None, and drop its case in literal_texts. Make Reprs::unset use `zero`
  for every rep but Str. Remove the list in enum_init_fields and refuse only a
  field without a rep. Add tests with a list, a `str | None`, an object and a
  function as fields. Leave Reprs::global as it is.
- **R125**, low, `compiler/src/emit/repr/mod.rs:1348`: The test of the type of
  a uniform value has four forms, and only some of them know that a member of
  an IntEnum is an int.
  Also: `compiler/src/emit/repr/mod.rs:1378`,
  `compiler/src/emit/repr/mod.rs:1557`, `compiler/src/emit/repr/mod.rs:773`,
  `compiler/src/emit/repr/mod.rs:1915` and 2 more.
  Proposal: Delete test_uniform and its `ty`. Give truth and hash one walk over
  Int, Float, Bool and Str that calls test_box for the first three and ref_test
  for Str, which avoids the extra local that `has` would add. Make the reps of
  the boxes a constant list, take the type with box_type in the dispatch, and
  add the comment about the IntEnum member there.
- **R126**, low, `compiler/src/emit/repr/mod.rs:682`: Each function of a
  uniform value that is made on first use needs a field, a None in new and the
  same lookup by hand.
  Also: `compiler/src/emit/repr/mod.rs:695`,
  `compiler/src/emit/repr/mod.rs:1072`, `compiler/src/emit/repr/mod.rs:1643`,
  `compiler/src/emit/repr/mod.rs:1658` and 6 more.
  Proposal: An enum of the helpers with their wasm signatures in the docs, one
  map, and one `helper(m, which)` that looks up, defines on first use and
  stores. The arm of FuncEq asks for the helper Unwrap first, as func_eq does
  now.
- **R131**, low, `compiler/src/emit/generator.rs:76`: The locals of a variable
  and the start of a parameter are written once for a function and again for a
  generator.
  Also: `compiler/src/emit/generator.rs:166`, `compiler/src/emit/mod.rs:435`,
  `compiler/src/emit/mod.rs:460`.
  Proposal: One function that makes the Slots of the variables, with a closure
  for the local of a parameter, used by both. Move start_vars to emit/mod.rs,
  and let func call it right after it sets self.code, before check_recursion
  and also before the body of a function without a frame.
- **R135**, low, `compiler/src/emit/layout.rs:395`: The fields before the
  fields of a class have their order written in three places.
  Also: `compiler/src/emit/layout.rs:333`, `compiler/src/emit/layout.rs:341`,
  `compiler/src/emit/layout.rs:349`, `compiler/src/emit/layout.rs:357` and 2
  more.
  Proposal: An enum HeaderField and one function of Layout that gives the
  fields of a class in order. The type and the first value come from a match on
  the enum, and the place is the position in that order. header_fields, the
  accessors and Reprs::header read it. The accessors keep their debug_assert.
- **R136**, low, `compiler/src/emit/runtime/exc.rs:278`: `Exceptions::link` is
  one function of 370 lines that writes five wasm functions, with the whole
  traceback inside `uncaught`.
  Also: `compiler/src/emit/runtime/exc.rs:418`,
  `compiler/src/emit/runtime/exc.rs:523`,
  `compiler/src/emit/runtime/exc.rs:986`.
  Proposal: One method for each body, taking &Raisable, with link left as the
  list of m.define. Split uncaught into the part that lists the chain and the
  part that writes the tracebacks, each with its own locals and with `chain`
  passed between them. In finish, take out the encoding of the sites and the
  body of write_frame.
  Joined: R236, Exceptions::link writes four functions of the wasm in one body
  of 370 lines that uses the same names for each.
- **R150**, low, in part, `compiler/src/cpython/names.rs:52`: Which table of
  attributes a builtin type has is decided in four places.
  Also: `compiler/src/cpython/names.rs:82`,
  `compiler/src/lower/name_error.rs:1147`,
  `compiler/src/lower/prelude.rs:1921`, `compiler/src/lower/prelude.rs:444` and
  1 more.
  Seen: has_attribute (name_error.rs:1147) and lacks_method (prelude.rs:1921)
  are the same match from four reps to four tables, and BOOL_ATTRIBUTES is
  equal to INT_ATTRIBUTES, which I checked. The other two are different
  questions. number_property also picks the module of the prelude and takes
  only numbers, and builtin_module goes from the name of a class and the name
  of a method to a module, with translate as a special case and `bool` sent to
  `int`. A shared function by rep does not serve builtin_module without a
  change of its argument.
  Proposal: Write `primitive_attributes(rep) -> Option<&'static [&'static
  str]>` once in lower/, used by has_attribute and lacks_method, and by
  number_property for its list. Leave builtin_module as it is. Define `pub
  const BOOL_ATTRIBUTES: &[&str] = INT_ATTRIBUTES;`.
- **R155**, low, in part,
  `compiler/prelude/__spython_prelude__/re_engine.py:750`: _match writes by
  hand at each site the failure of an arm and the entry in an inner context,
  which the original has once as macros.
  Also: `compiler/prelude/__spython_prelude__/re_engine.py:777`,
  `compiler/prelude/__spython_prelude__/re_engine.py:1053`,
  `compiler/prelude/__spython_prelude__/re_engine.py:1074`,
  `compiler/prelude/__spython_prelude__/re_engine.py:1103` and 13 more.
  Seen: The counts are right: 33 failures written as `ret = False` / `step =
  _EXIT`, and 16 calls of _save with the same nine arguments. `ret` does stay
  True when _JUMP_ASSERT, _JUMP_ATOMIC_GROUP and the possessive repeat go back
  to _DISPATCH. No arm is wrong today, and the arms mirror sre_lib.h line by
  line, which plan 009 wants. `_FAIL` is a clear gain at the cost of one more
  turn of the loop for each failed context. `_CALL` is weaker: it adds a turn
  to every inner context in the hottest loop, and next_toplevel becomes a
  second value that stays between arms. An arm that forgets to set it would
  have the same kind of fault that the finding wants to remove.
  Proposal: Add the step `_FAIL`, tested just before `_EXIT`, which sets `ret =
  False` and goes on to `_EXIT`, and write `step = _FAIL` in the 33 places. Do
  the `_CALL` step only if measure_re shows no loss. In that case `_CALL`
  itself sets next_toplevel back to `toplevel` (or the arm passes a flag that
  `_CALL` clears), so an arm that says nothing keeps the context's own value.
- **R157**, low, `compiler/prelude/__spython_prelude__/re_engine.py:381`: The
  engine has its own copies of the tests for an ASCII space and an ASCII digit
  that the prelude already has.
  Also: `compiler/prelude/__spython_prelude__/re_engine.py:377`,
  `compiler/prelude/__spython_prelude__/int.py:245`,
  `compiler/prelude/__spython_prelude__/float.py:328`,
  `compiler/prelude/__spython_prelude__/percent.py:373`.
  Proposal: Put `is_ascii_digit` in int.py beside `is_ascii_space`, and use
  both in re_engine.py, float.py and percent.py, without the four local copies.
  This closes the `is_digit` part of R165.
- **R162**, low, `compiler/prelude/__spython_prelude__/doctest.py:115`:
  `doctest.to_ascii` and `ascii_len` are a copy of `builtins.ascii_of` and
  `escape_len`.
  Also: `compiler/prelude/__spython_prelude__/doctest.py:140`,
  `compiler/prelude/__spython_prelude__/builtins.py:69`,
  `compiler/prelude/__spython_prelude__/builtins.py:95`.
  Proposal: Delete `to_ascii` and `ascii_len` from doctest.py, import
  `ascii_of` from `__spython_prelude__.builtins`, call it in `same_output`, and
  drop the imports that no longer have a use.
- **R169**, low, in part, `engine/src/checker.rs:1451`: Four functions walk the
  targets of an assignment, and the lint of variable names knows fewer binding
  forms than the scope walker.
  Also: `engine/src/checker.rs:1470`, `engine/src/checker.rs:2547`,
  `engine/src/checker.rs:2561`, `engine/src/checker.rs:1486` and 2 more.
  Seen: visit_assign_target_subexprs and visit_target_reads have the same body
  on two visitors, and the lint of names misses the walrus: a program with `(Y
  := x)` in a function gives no naming error, and `Y = x` does. The recursions
  are about eight lines each. The lint also has a fault that the finding does
  not name: `global X` and then `X = 2` in a function is refused as "Variable
  `X` in function should be lowercase", though X is a name of the module. The
  bindings of the walker cannot be used as they are. They hold the names of
  nested `def` and `class`, which have lints of their own, and the captures of
  a pattern and the imports go only to locals, without a range.
  Proposal: Write one free function that gives the names of a target and one
  that gives its subscripts and attributes, and use them in both visitors. Have
  the scope walker record each binding with its range and its kind (variable,
  def or class, import, capture). Run the lint of names over the variables and
  the captures of a function, without the names in `global` and `nonlocal`, and
  drop the calls of check_assign_target_names from visit_stmt. unused-variable
  keeps reading only the kinds it reports today.
- **R170**, low, `engine/src/checker.rs:542`: Each rule of a level writes its
  level twice, in the test and in the message.
  Also: `engine/src/checker.rs:1775`, `engine/src/checker.rs:1819`,
  `engine/src/checker.rs:1826`, `engine/src/checker.rs:1860` and 13 more.
  Proposal: Add require(min_level, lint, range, label), which tests self.level
  < min_level and pushes the message, in place of forbidden and of each pair,
  check_param_default included. Keep the else-if of `async for`, so that it
  gives one message and not two. The arms of the match on expressions lose
  their guards, except the one of CHAINED_COMPARISON, whose message has no
  level. Add Level::is_teaching() for the lints that stop at Classes.
- **R173**, low, `engine/src/checker.rs:1296`: `missing-type-parameter` finds
  bare `list` by its name, though `dynamic-type` finds every bare generic, and
  it hides the other reports.
  Also: `engine/src/checker.rs:1221`, `engine/src/checker.rs:1093`,
  `engine/src/checker.rs:1110`, `engine/src/checker.rs:2018` and 2 more.
  Proposal: Remove check_annotation. In check_dynamic_annotation, when the
  innermost dynamic part is a name or an attribute of a generic class without
  arguments, report MISSING_TYPE_PARAMETER with the name of the class. Any
  other part stays DYNAMIC_TYPE. Leave drop_dynamic_types_beside_errors as it
  is. Update the doc of the lint, which speaks of `list` alone, and the
  snapshots and tests that expect dynamic-type for a bare `dict` or `tuple`.
- **R184**, low, in part, `engine/src/check/native.rs:96`: The steps of a check
  are written twice, for a file on disk and for a source in memory, with two
  result types.
  Also: `engine/src/check.rs:234`, `engine/src/check.rs:262`,
  `engine/src/check.rs:64`, `engine/src/check/native.rs:23`.
  Seen: check_file_keeping_db (native.rs) and check_project plus check_source
  (check.rs) run the same steps in the same order: annotation_check,
  type_check, check_file_doctests, drop_dynamic_types_beside_errors, then the
  test for Severity::Error. into_doctests is copied, and native.rs prints the
  warnings to stderr from inside the engine. The copy is about ten lines and
  has not drifted. The compiler tests use both paths: check_file_keeping_db in
  corpus.rs, main.rs and measure.rs, and check_source elsewhere. So a check
  added to one path only would not go unseen as claimed. The proposed
  check_files takes the db by value, but type_check_repl_input lends
  &project.db to check_project and keeps the project, so that signature breaks
  the REPL.
  Proposal: Keep one borrowed function, check_files(db: &ProjectDatabase, main,
  files, root, level, repl_input, backend) -> (Vec<Diagnostic>,
  Option<DoctestProgram>), which has the steps. check_source,
  check_file_keeping_db and the REPL call it. Add one type Checked { db, file,
  diagnostics, doctests } in place of Warnings and CheckedFile. Its constructor
  gives Err(TypeErrors) when a diagnostic is an error, and it has the one
  into_doctests and show. The callers in the CLI and in run/native.rs call
  show(color_stderr()). check_file, which only the interpreter needs for its
  result, computes modules_beside from the db.
- **R185**, low, `engine/src/spython_lib.rs:84`: The library is mounted by two
  copies of the same loop, and both ignore every write error.
  Also: `engine/src/check/native/overlay.rs:50`.
  Proposal: Write one function spython_lib::write_library(mem:
  &MemoryFileSystem, lib_root: &SystemPath, modules) that calls
  mem.write_file_all(...).expect("writing to the in-memory filesystem") for the
  files of the packages and for the modules. in_memory_project_at calls it with
  system.fs() and the path of LIB_DIR, and OverlaySystem::new with its mem and
  synthetic root. Delete write_into and the comment that excuses the errors.
  Test that a module with a `/` in its path resolves in both systems.
  Joined: R259, Writing the embedded library ignores its errors, in two copies,
  while the program beside it expects them.
- **R187**, low, in part, `cli/src/wasmgc.rs:57`: The conversion of the
  doctests of the engine to the ones of the compiler is written in the CLI and
  again in the tests.
  Also: `compiler/tests/run/doctests.rs:46`, `engine/src/check.rs:481`,
  `engine/src/doctests.rs:98`.
  Seen: The map is written twice, in cli/src/wasmgc.rs:57 and
  compiler/tests/run/doctests.rs:46. The types are not the same, though: the
  Example of the engine has `lines` (the count that lays out the synthetic
  source) and the one of the compiler has `line` (where the code starts). The
  compiler does not depend on engine, only its tests do, so the two structs are
  the boundary of two crates. The copies are about 15 lines, and a new field
  fails to compile in both. `library` and `prelude` hold Python sources, and
  are no place for the types of a doctest.
  Proposal: Small gain. If it is done, put the record { owner, function,
  examples: [{ line, source, want, exc_msg }] } in a crate that both already
  use only if one fits its subject. Otherwise leave the two maps, since the
  compiler turns a forgotten field into an error.
- **R189**, low, in part, `cli/src/main.rs:172`: `split_at_the_file` repeats by
  hand the commands and the options with a value that the parser declares.
  Also: `cli/src/main.rs:173`, `cli/src/main.rs:46`.
  Seen: COMMANDS and WITH_VALUE in split_at_the_file repeat what Command,
  level_arg and backend_arg declare, and nothing ties them.
  the_wasmgc_backend_passes_the_arguments_after_the_file covers the options of
  today, not a new one. The proposed test through the help does not work: I ran
  `spython --help` and `spython run --help`, and the hidden `--backend` and the
  hidden `repl` are in neither, so the test would miss one of the three options
  and one of the five commands.
  Proposal: Name the options once: constants for the short and long names of
  the level and for `backend`, which level_arg, backend_arg and
  split_at_the_file read. For the commands, a function with an exhaustive match
  over Command that gives the name of each variant, or at least a comment on
  Command that the cut reads the list, with a unit test that the parser knows
  each name of COMMANDS.
- **R192**, low, `compiler/builtins/src/round.rs:124`: `round` and `rounded`
  each have their own copy of the rounding of the exact digits.
  Also: `compiler/builtins/src/round.rs:82`.
  Proposal: One function that rounds the exact digits after the first `keep`
  and gives the digits and the place of the point, with a signed place, which
  round and the modes 2 and 3 call. round keeps its limits and must keep two
  cases: when no digit is cut it returns x, with no parse, and when no digit
  stays the shared function gives an empty text, for which it must return 0.0 *
  x, since the parse of `e-2` fails and unwrap_or(x) would give back x. If R193
  is done too, the signed place belongs to this inner function and not to Mode.
- **R195**, low, `compiler/builtins/src/math.rs:14`: The guard that gives back
  a nan argument is written by hand in some functions and missing in others.
  Also: `compiler/builtins/src/tanh.rs:22`, `compiler/builtins/src/pow.rs:172`,
  `compiler/builtins/src/pow.rs:99`, `compiler/builtins/src/math.rs:45` and 3
  more.
  Proposal: Let `unary!` take a path and write the exports of exp, exp2, log,
  tanh, gamma and lgamma, with the guard once. A helper for the first nan of
  two arguments for pow (after the cases that give 1), math_pow, remainder and
  nextafter, and the same rule for the three arguments of f64_fma, which the
  proposal leaves out. Keep f64_atan2 and fmod, whose nan is different on
  purpose. Add the five functions to the test.
- **R196**, low, `compiler/builtins/src/div.rs:122`: `div.rs` has its own
  `floor`, though the crate already calls the one of `libm`.
  Also: `compiler/builtins/src/gamma.rs:16`.
  Proposal: Delete floor from div.rs and use libm::floor. The tests of //
  against CPython and the test that rejects `unreachable` cover the change.
- **R197**, low, `compiler/builtins/build.rs:99`: `build.rs` parses the lines
  of the Unicode files again in each function.
  Also: `compiler/builtins/build.rs:122`, `compiler/builtins/build.rs:82`,
  `compiler/builtins/build.rs:47`, `compiler/builtins/build.rs:163` and 1 more.
  Proposal: One parser of the files of ranges that gives (range, value), with
  listed and property_members over it, and one parse of UnicodeData.txt to
  records that the four readers use. The record also needs the name, since
  categories finds the ranges by `, First>` and `, Last>`, or has to be built
  after those pairs are joined, which must keep out of the decimal and case
  readers. A helper for a set from a Vec<bool>.
- **R226**, low, in part, `compiler/src/lower/mod.rs:3537`: Which rep fits in
  which is decided in the lowering and again in the emitter, and the two do not
  agree on I64 and I32.
  Also: `compiler/src/lower/mod.rs:3941`, `compiler/src/emit/repr/mod.rs:1458`.
  Seen: `in_uniform` is `!matches!(rep, Rep::Array(_))`, so `holds(Uniform,
  I64)` is true, and `widen` has no arm for I64 or I32 and ends in
  `unreachable!`. No program reaches it, only a mistake in the prelude, which
  stops the compiler in its own tests. The rest of the relation depends on
  `descends` of the classes and on the types of functions, which each side
  keeps in another structure, and `widen` already has an `unreachable!` with
  the two reps as its assertion, so a shared function in ir.rs would hold few
  pairs.
  Proposal: Make `in_uniform` also exclude `Rep::I64` and `Rep::I32` and
  correct its doc, so the lowering refuses the pair with a range of the
  prelude. Leave the emitter as it is.
- **R258**, low, `compiler/src/lower/protocol.rs:930`: The arms of a Protocol
  drop the error of the lowering and stop the program with a text that names no
  operation and no type.
  Also: `compiler/src/lower/protocol.rs:949`,
  `compiler/src/lower/protocol.rs:459`, `compiler/src/lower/protocol.rs:487`,
  `compiler/src/lower/protocol.rs:902`.
  Proposal: Add a helper that builds the limit from the dropped error, as `the
  compiler does not support {what} on a value of the type {type}`, and use it
  for the arm of a builtin, of a function and of arith_arm. For the copies,
  give each failed class an arm with its own limit in place of the shared
  `failed` cell, or keep the one shared arm and list the reasons in its text if
  the size matters, since each operation of a protocol writes a function of its
  own. An error other than Unsupported should be propagated, not dropped.
  Update the texts of the tests.

## Names

- **R247**, medium, `compiler/src/lower/stmt.rs:28`: "library" is the vendored
  files of CPython, the six modules that the compiler knows by name, two of
  them, and builtins.wasm.
  Also: `compiler/src/lower/stmt.rs:24`, `compiler/src/lower/stmt.rs:1043`,
  `compiler/src/lower/mod.rs:1144`, `compiler/src/lower/mod.rs:403` and 8 more.
  Seen: Unit::library, Loaded and ModuleFile::library are files of
  compiler/library, whose import gives Imported::Module. Imported::Library,
  library_member, LibraryRead and is_library cover the six modules that the
  compiler knows. The doc of is_library, 'a module of the library that a
  program may import', is untrue for colorsys or textwrap, and so is the one of
  MODULES, 'The modules that a program may import. No import runs code'. The
  doc of imported_modules says 'None of them is a module of the library', and
  the files of CPython are among them. lower/library.rs is a third meaning, and
  forces `::library` for the crate. The standard library is the current work,
  so each wave meets both. The name that the finding proposes, builtin_module,
  is already a function of prelude.rs, the module of a method of a builtin
  type, also used in closure.rs.
  Proposal: Keep `library` for the files of CPython. Call the six the known
  modules, which does not clash: KNOWN_MODULES, is_known_module,
  Imported::Known, KnownRead, known_member, known_global, import_known, with
  the enum KnownModule of R089 in the same change. LIBRARIES goes away with the
  enum. Rename lower/library.rs to prelude_frame.rs, with PreludeFrame. Correct
  the docs of MODULES, is_library and imported_modules. The Library of
  emit/module/builtins.rs and the is_library of engine/src/check.rs are private
  to their files and can stay.
  Joined: R103, `library` names two disjoint sets of modules in lower/: the
  ones built into the compiler and the files of CPython.
- **R020**, low, `compiler/prelude/__spython_prelude__/iterators.py:140`:
  `has_next` consumes the item that it finds, which neither its name nor its
  docstring says.
  Also: `compiler/prelude/__spython_prelude__/tuple.py:361`.
  Proposal: Rename it to `takes_one_more`, with the docstring 'Takes one more
  item of `it` and drops it. Returns `True` if there was one, `False`
  otherwise.', in iterators.py and tuple.py.
- **R035**, low, `compiler/src/lower/class.rs:8475`: `dataclass_fields` gives
  every annotation of any class, not the fields of a dataclass.
  Also: `compiler/src/lower/class.rs:8489`, `compiler/src/lower/class.rs:1973`,
  `compiler/src/lower/class.rs:1688`.
  Proposal: Rename it `annotations(def)`, with the doc "Each annotated
  assignment of the body of `def`, in order, a `ClassVar`, an `InitVar` and a
  `KW_ONLY` too". Rename `field_declaration` to `annotation_range`. It is
  private to class.rs, so only lines 1688, 1973, 2245 and 8483 to 8489 change.
- **R085**, low, `compiler/src/lower/tuple.rs:1500`: holds_tuple answers false
  for a tuple[T, ...], against its name and its doc.
  Also: `compiler/src/lower/tuple.rs:1293`, `compiler/src/lower/tuple.rs:41`,
  `compiler/src/lower/expr.rs:2579`.
  Proposal: Rename is_tuple to is_fixed_tuple, tuple_object to fixed_tuple and
  holds_tuple to holds_fixed_tuple, with 'of a fixed length' in each doc.
  tuple_copy and is_tuple_like stay.
- **R100**, low, `compiler/src/lower/consumer.rs:142`: The names of four
  functions of the prelude are built by adding _from to another name.
  Also: `compiler/src/lower/consumer.rs:442`.
  Proposal: `min_max_name(op, key: bool, first: bool) -> &'static str` with the
  eight names in one match. `min_max_named` calls it once with
  `step.is_some()`, and `min_max_of` passes `false, false`.
- **R137**, low, `compiler/src/emit/runtime/exc.rs:974`: In `Exceptions`, a
  method and a field of the same name do different things: `raise` and
  `reraise`.
  Also: `compiler/src/emit/runtime/exc.rs:100`,
  `compiler/src/emit/runtime/exc.rs:839`,
  `compiler/src/emit/runtime/exc.rs:70`, `compiler/src/emit/runtime/exc.rs:870`
  and 1 more.
  Proposal: Rename the field `reraise` to `leave_with` and the field `raise` to
  `raise_in_context`, and the method `throw` to `raise_object`, with the
  forwarding method of Reprs. Keep the method `reraise`.
- **R152**, low, `compiler/src/ir.rs:631`: Bound, Captured and is_constant name
  unrelated things in the same modules.
  Also: `compiler/src/ir.rs:686`, `compiler/src/ir.rs:676`,
  `compiler/src/ir.rs:447`, `compiler/src/ir.rs:1094` and 2 more.
  Proposal: The renames as proposed: Stmt::UnbindAfter, Expr::HasBinding,
  Expr::ExampleOutput, Expr::ExampleException, is_literal_default in
  protocol.rs, and folds_to_constant in constants.rs. Pure renames; the emitted
  bytes stay the same.
- **R156**, low, `compiler/prelude/__spython_prelude__/re_engine.py:7`:
  MAXREPEAT means -1 in the docs of the engine and 1073741823 in its code, so
  the engine writes the -1 as a bare literal.
  Also: `compiler/prelude/__spython_prelude__/re_engine.py:363`,
  `compiler/prelude/__spython_prelude__/re_engine.py:539`,
  `compiler/prelude/__spython_prelude__/re_engine.py:545`,
  `compiler/prelude/__spython_prelude__/re_engine.py:1091` and 4 more.
  Proposal: Add `_UNBOUNDED = -1` with a comment that it is the word of the
  MAXREPEAT of CPython read by `i32_int`, use it at lines 545, 1091, 1393, 1487
  and 1538 and in the doc of the count function, and correct the docstring of
  the module. In `u32_int`, name the bound as the largest `int` and drop the
  import of MAXREPEAT.
- **R165**, low, in part, `compiler/prelude/__spython_prelude__/number.py:68`:
  `as_int`, `as_float` and `is_digit` name different rules in different modules
  of the prelude.
  Also: `compiler/prelude/__spython_prelude__/math.py:342`,
  `compiler/prelude/__spython_prelude__/intrinsics.pyi:102`,
  `compiler/prelude/__spython_prelude__/number.py:7`,
  `compiler/prelude/__spython_prelude__/math.py:443` and 4 more.
  Seen: The three `as_int` and the three `as_float` do have different rules:
  number.py converts, math.py raises, the intrinsics trust the caller. But the
  swap is not free in every case, since the ones of number.py take a `Number`
  and the checker refuses an `object` there. The proposal misses the places
  that use the names of number.py: lower/call.rs:1568 and 1739,
  lower/expr.rs:2930, lower/math.rs:378 and values.py. The part of `is_digit`
  is the same problem as R157, and int.py, which float.py already imports for
  `is_ascii_space`, is a better home than str.py, where `is_digit` is the one
  of Unicode.
  Proposal: Rename `number.as_int` to `truncated`, with the string in call.rs
  and the use in values.py, and `as_int` and `as_float` of math.py to
  `int_or_raise` and `float_or_raise`. `number.as_float`, which only widens,
  and the intrinsics keep their names. The ASCII digit goes with R157.
- **R166**, low, `compiler/prelude/__spython_prelude__/str.py:328`:
  `found_at_most` has a name that says nothing of its rule, and it is
  `starts_at` again.
  Also: `compiler/prelude/__spython_prelude__/str.py:252`,
  `compiler/prelude/__spython_prelude__/str.py:314`,
  `compiler/prelude/__spython_prelude__/str.py:895`.
  Proposal: Delete found_at_most and call `starts_at(s, old, i, n)` in replace.
- **R237**, low, `compiler/src/lower/class.rs:957`: "copy" means any class of
  the prelude, a tuple of any length, a function for some reps, and a copied
  value.
  Also: `compiler/src/lower/class.rs:1529`, `compiler/src/lower/class.rs:1543`,
  `compiler/src/lower/class.rs:1551`, `compiler/src/lower/class.rs:1559` and 19
  more.
  Proposal: Keep copy for prelude_copy and rest_copy. Rename for a class of the
  prelude: ClassCopy to PreludeClass, copy_file to prelude_file, is_copy to
  is_prelude_class, existing_copy to known_prelude_class, exception_copy to
  builtin_exception. For prelude_copy_of and copy_of use names that do not read
  like the present prelude_class_of, such as prelude_class_of_type and
  prelude_class_of_node. In tuple.rs use any_tuple_* names. Do it last, after
  the moves, with the docs of the functions in the same commits.
- **R238**, low, `compiler/src/lower/mod.rs:3544`: The four functions that give
  the list or tuple class of a rep follow no common rule.
  Also: `compiler/src/lower/mod.rs:3559`, `compiler/src/lower/mod.rs:3567`,
  `compiler/src/lower/tuple.rs:41`, `compiler/src/lower/tuple.rs:51` and 1
  more.
  Proposal: Rename in one mechanical commit: `list_class(rep)` to
  `list_or_none(rep)`, `list_object` to `list_only`, `tuple_copy` to
  `any_tuple_or_none`, `tuple_object` to `fixed_tuple`, `list_copy()` to
  `list_class()`, and `uniform_copy()` to `object_tuple_class()`, as it gives
  `tuple[object, ...]`.
- **R239**, low, `compiler/src/lower/prelude.rs:35`: "special" is both a method
  of an operator and a builtin method that the compiler lowers itself.
  Also: `compiler/src/lower/prelude.rs:214`,
  `compiler/src/lower/prelude.rs:228`, `compiler/src/lower/special.rs:54`,
  `compiler/src/lower/special.rs:536` and 3 more.
  Proposal: Rename the enum to `LoweredMethod`, `special_method` to
  `lowered_method` and `special_call` to `lowered_method_call`.
- **R240**, low, in part, `compiler/src/lower/imported.rs:75`: "member" is a
  name of a module, a member of an Enum and a type of a union, with
  import_member and imported_member side by side.
  Also: `compiler/src/lower/imported.rs:87`,
  `compiler/src/lower/imported.rs:109`, `compiler/src/lower/imported.rs:234`,
  `compiler/src/lower/imported.rs:241` and 11 more.
  Seen: The confusing group is the one of modules. import_member(name, attr)
  and imported_member(expr) differ by a suffix that says nothing, and
  library_member is imported_member that also looks through a module of the
  program. plans/009 (lines 6985 and 7222) shows that the choice between them
  was corrected before. The docs of the four functions do say what each one
  does, and the signatures keep a wrong one from compiling in most places.
  'member' of an Enum is the word of Python, and `members(shape)` of a union is
  documented. About 53 lines name them. It is a matter of names only.
  Proposal: Rename the group of modules: import_member to import_target,
  imported_member to directly_imported_name, library_member to library_name,
  after_member to after_library_read. Rename `members` to union_types and
  `member_reps` to type_reps in expr.rs. Leave declare_member, member_binding
  and the names of Enum as they are.
- **R241**, low, `compiler/src/lower/prelude.rs:794`: module_call, module_args
  and module_global are the prelude, while the other module_* are the modules
  of the program.
  Also: `compiler/src/lower/prelude.rs:779`,
  `compiler/src/lower/prelude.rs:809`, `compiler/src/lower/prelude.rs:825`,
  `compiler/src/lower/prelude.rs:81` and 11 more.
  Proposal: Keep one converting family under one name, with one order:
  `prelude_call(node, (module, name), args)` and `prelude_call_at(node,
  (module, name), args, site)`, today's module_call*. The conversion does
  nothing when the reps are already exact, so most callers of the
  non-converting pair can move to it. Those with no node, or that need the
  exact reps, use `prelude_call_exact_at`, whose doc says that it converts
  nothing. Remove list_call and list_call_at. Rename module_args to
  prelude_call_args and module_global to prelude_global_value. Renaming the
  finders by their key is optional.
  Joined: R057, prelude_call and module_call do different things and their
  names and parameters do not say so.
- **R242**, low, in part, `compiler/src/lower/resolve.rs:199`: "check" and
  "refuse" do not say if the compiler refuses the program or the program tests
  a value when it runs.
  Also: `compiler/src/lower/private.rs:272`,
  `compiler/src/lower/resolve.rs:229`, `compiler/src/lower/resolve.rs:253`,
  `compiler/src/lower/modules.rs:769` and 14 more.
  Seen: The exceptions exist: check_not_function returns Option<Stmt> that
  stops the program when it runs, refuse_failed returns a Stmt::If, check_init
  returns Init, and refuse_function_repr returns Option<Shape>. The rest
  follows a rule by position: about thirty `check_x` refuse the program, nearly
  all with Result<(), Error>, and the `x_check` give a Check or statements that
  run. Renaming all the check_x to refuse_x would touch dozens of names that
  already follow the rule. The result of refuse_failed is used in each place
  that I read, and no bug came from the names.
  Proposal: Rename only the ones that break the rule: refuse_failed to
  failed_module_check, check_not_function to function_check, check_init (and
  check_post_init and check_enum_init, if they return the same) to init_effects
  or a like noun, refuse_function_repr to shape_without_function, and
  private.rs check_read to check_private_read, so that it does not mirror
  read_check. Keep `check_x` for a refusal at compile time and `x_check` for
  what runs in the program.
- **R243**, low, `compiler/src/lower/class.rs:6001`: class_value is the default
  of a dataclass field, while "class value" everywhere else is a class as a
  value, which has four more names.
  Also: `compiler/src/lower/class.rs:6267`, `compiler/src/lower/mod.rs:1369`,
  `compiler/src/lower/class_value.rs:76`,
  `compiler/src/lower/class_value.rs:226` and 10 more.
  Proposal: First free the name: class_value(class, field) to field_default,
  class_values to assign_field_defaults, and the enum ClassValue to BodyName.
  Then class_object to type_object and has_object to has_type_object, so that
  the difference from the Enum shows. value_of_class, class_value_of and
  has_value can stay, since giving value_of_class the old name class_value
  makes the history confusing for little.
- **R244**, low, `compiler/src/lower/exceptions.rs:531`: Nine names for making
  an exception of exceptions.py, among them new_exception and exception_new,
  and a class id named object.
  Also: `compiler/src/lower/exceptions.rs:775`,
  `compiler/src/lower/exceptions.rs:932`,
  `compiler/src/lower/exceptions.rs:597`,
  `compiler/src/lower/exceptions.rs:642` and 10 more.
  Proposal: Use one of the two lists of names, not both. Rename the parameter
  `object: ClassId` to `class`. Then: `exception_new` to `from_text_func`,
  `exception_object` to `exception_from_text`, `copy_new` to `from_args_func`,
  `new_with_args` to `exception_from_args`, `new_exception` to
  `exception_of_call`, `new_of_value` to `exception_of_class_value`,
  `raise_object` to `raise_class`, `raise_stmt` to `raise_builtin`, and
  `raised_object` to `operand_as_raisable`. Add `program_` to
  `construct_exception`, `object_without_init` and `exception_without_args`.
  Leave `is_program_exception` as it is, or fix only its doc: it is also true
  for `re`'s error by design.
  Joined: R092, The functions that create and raise exceptions have names that
  do not tell them apart, and call a class `object`.
- **R245**, low, `compiler/src/lower/expr.rs:59`: The variant of a lowering
  that takes a value already lowered has five endings, and _of also means other
  things.
  Also: `compiler/src/lower/expr.rs:98`, `compiler/src/lower/expr.rs:75`,
  `compiler/src/lower/expr.rs:1899`, `compiler/src/lower/expr.rs:2565` and 17
  more.
  Proposal: `_lowered` for the variant on a value already lowered, with the
  value before its node, for the truth, `repr`, `str`, `format`, `hash`,
  `divmod`, unary, method call and item functions. `_unchecked` for the
  variants without the check of the name (`instance_test_of`,
  `construct_object`, `class_attribute_value`). Rename `float_of` to
  `float_by_method`, and `float_value` and `int_of` to a pair such as
  `number_as_float` and `number_as_int`. Do it last, after the moves of the
  other fronts. `int_value` is a conversion and not a variant of an operation,
  so it can keep its name.
- **R246**, low, in part, `compiler/src/lower/mod.rs:3941`: Five predicates and
  seven converters from a rep to another have names that do not tell them
  apart.
  Also: `compiler/src/lower/mod.rs:3934`, `compiler/src/lower/vars.rs:102`,
  `compiler/src/lower/tuple.rs:728`, `compiler/src/lower/structural.rs:918` and
  10 more.
  Seen: The family is there: about 137 mentions of `coerce(` and 25 of
  `convert(`, with `converted`, `coerced`, `as_rep` and `narrow` beside them.
  The docs are not the same sentence as claimed, though: the one of
  `variable_takes` goes on to say that a function goes through an adapter, the
  one of `convert` says that a uniform value narrows and may stop the program
  at `site`, and `convert` takes a `Site` that `coerce` does not, so the
  signatures differ. The names that do mislead are `converts`, about tuples
  alone, `converted`, for the arm of a generic protocol, and `coerced`, for an
  attribute.
  Proposal: Rename only what misleads: `converts` to `tuple_converts`,
  `may_widen` to `checker_may_widen`, `converted` to `convert_in_arm`,
  `coerced` to `coerce_attribute`, and `convert` to `coerce_or_narrow`. Keep
  `coerce`, `holds`, `narrow` and `variable_takes`, and complete the doc of the
  last one with the tuples and the narrowing that its body also takes.
- **R248**, low, in part, `compiler/src/lower/mod.rs:830`: "conversion" is a
  change of rep, a call of __index__, and the str or repr of an object, and
  converts is both a field and a method.
  Also: `compiler/src/lower/mod.rs:834`, `compiler/src/lower/tuple.rs:728`,
  `compiler/src/lower/index.rs:115`, `compiler/src/lower/index.rs:124` and 7
  more.
  Seen: The clash is real in one place: the field `converts` (a Cell about
  __index__ and __float__, mod.rs:830) and the method `converts(rep, from)`
  about tuples (tuple.rs:728). `conversion`, `class_conversion` and
  `or_none_conversion` give the function of str or repr, beside class_truth,
  class_hash and class_format, which name what they give. `converting` and
  `conversion_site` are about the conversion of an operand to a number, which
  is what CPython calls it, and their docs say so. The field needs `.get()`, so
  a mix does not compile.
  Proposal: Rename the field `converts` to has_number_methods, class_conversion
  to class_str_or_repr, or_none_conversion to or_none_str_or_repr, and
  `conversion` to own_str_or_repr. Leave converting and conversion_site, and
  the conversions of tuples.
- **R249**, low, in part, `compiler/src/lower/mod.rs:1948`: The functions about
  the items of an iterable give a type, a rep or an expression, and the name
  does not say which.
  Also: `compiler/src/lower/mod.rs:1954`, `compiler/src/lower/mod.rs:1824`,
  `compiler/src/lower/mod.rs:1839`, `compiler/src/lower/mod.rs:3574` and 11
  more.
  Seen: The mixed names are there: `value_item`, `values_item`, `loop_item` and
  `item_of` give a Shape, `list_item_of`, `iterator_item`, `program_item` and
  `copy_item` give a Rep, and `program_items` of unpack.rs is not about a class
  of the program. Each has a doc that says what it gives, and the result type
  stops a confusion between Shape and Rep. The real cost is `item_of` beside
  `iterated_shape`. `list(map(str, C))` with an Enum `C` is refused with "this
  builtin as a value", since `map` asks `item_of`, which gives None for the
  class of an Enum. `min`, `enumerate`, `zip`, `filter(None, C)`, unpacking and
  `map` with a lambda over an Enum work. While probing this I met another
  problem, not in this finding: `print(*C)` with an Enum `C` of two members
  ends in a wasm trap (`RuntimeError: unreachable`), where CPython prints `C.A
  C.B`. `[*C]` and `g(*C)` with `def g(*xs: object)` work.
  Proposal: First make the callers of `item_of(node)` in iterators.rs,
  consumer.rs, math.rs and prelude.rs use `iterated_shape`, made `pub(super)`,
  and delete `item_of`, with a test of `list(map(str, C))`. Then rename the few
  that mislead: `program_items` to `iterated_items`, `list_item_of`,
  `iterator_item`, `program_item` and `copy_item` to names in `_item_rep`, and
  `value_item`, `values_item` and `loop_item` to names in `_item_shape`. Treat
  the trap of `print(*C)` as a bug of its own, with a test.
- **R250**, low, in part, `compiler/src/lower/class.rs:5393`: Pairs of methods
  of Lowering differ only in the order of the same words.
  Also: `compiler/src/lower/class.rs:5412`,
  `compiler/src/lower/iterators.rs:582`,
  `compiler/src/lower/structural.rs:848`,
  `compiler/src/lower/structural.rs:830` and 13 more.
  Seen: self_call and call_self are the real pair: same five parameters,
  adjacent, and they differ only in the narrowing of the result (class.rs:5393
  and 5412), which the doc says. own_method is also the name of a method of
  Classes that gives Option<Method>, so structural.rs:830, a call, clashes with
  it. The other pairs differ in signature and in file, most are private with
  one to a few callers, and a swap does not compile: class_func and func_class,
  module_load and load_module, extend_list and list_extend, operator_call and
  call_operator, attribute_union and union_attribute. The long names proposed
  for them cost more than they give.
  Proposal: Rename self_call to call_self_unnarrowed, structural.rs own_method
  to call_own_method and own_call to try_own_call, and union_attribute to
  read_union_attribute. Leave the other pairs.
- **R251**, low, in part, `compiler/src/emit/repr/mod.rs:65`: The emitter calls
  a representation Repr, the rest of the compiler calls it Rep, and repr is
  also the function of Python in the same type.
  Also: `compiler/src/emit/repr/mod.rs:69`, `compiler/src/emit/repr/mod.rs:84`,
  `compiler/src/emit/repr/mod.rs:657`, `compiler/src/emit/repr/mod.rs:681` and
  8 more.
  Seen: The clash is real inside Reprs: the field repr_uniform caches the
  function of the method uniform_repr, beside `uniform: UniformRepr`, and
  set_reprs, class_reprs, str_repr and func_repr are about the function repr of
  Python. But Reprs, IntRepr and emit/repr/ are the names of the design in
  plans/003 (section Valores), used in several plans and in clippy.toml's rule
  for the directory. Reps and IntRep beside ir::Rep and Rep::Int would be as
  easy to confuse. The gain is in the few names of the Python function.
  Proposal: Keep Reprs, the XRepr types and the directory. Rename the cached
  functions after their methods, as uniform_repr and uniform_str. Rename the
  tables and setters of the Python function so they say so, such as
  class_repr_funcs, str_repr_func and set_repr_funcs.
- **R252**, low, `compiler/src/lower/class.rs:3998`: assign_field and
  delete_field are the write and the del of any attribute, while the read is
  object_attribute.
  Also: `compiler/src/lower/class.rs:3948`, `compiler/src/lower/class.rs:4120`,
  `compiler/src/lower/class.rs:4234`, `compiler/src/lower/class.rs:3669` and 4
  more.
  Proposal: Rename assign_field to assign_attribute and correct its doc, rename
  assigned_field to note_args_assignment, and optionally updated_field to
  field_target. Keep set_field and delete_field, since the latter deletes only
  fields.

## Tests

- **R261**, medium, `compiler/tests/run/probes.rs:16`: The probes check that a
  program is refused or differs, and not why, so a probe passes for another
  reason than the one listed.
  Also: `compiler/tests/run/probes.rs:98`, `compiler/tests/run/corpus.rs:195`,
  `compiler/tests/run/corpus.rs:274`, `compiler/tests/run/corpus.rs:155`.
  Seen: Outcome has no data, run_at drops the Unsupported error and the
  diagnostics, and nothing checks the third column. I ran some of the listed
  probes. o_except_star is refused with 'a raise of this exception', not for
  except*. big_int and e_hash_str are listed as Differs and stop with a
  `spython: the result ... does not fit in an int` line, which PastLimit
  already names in the doctests of corpus.rs. maketrans, e_set_pop and
  print_func name parts of slice 7 that ended. So a probe that becomes a wrong
  result while it is Differs stays green.
  Proposal: Give run_at the outcome PastLimit for a stop with a `spython: `
  line, so that Differs is only a real difference, and let run_at return the
  reason: the `what` of Unsupported, the ids of the lints of Rejected, the text
  of the limit. EXPECTED holds the probe with the expected outcome and its
  text, without the column of the plan, and LEFT_OUT uses the same form.
  Outcome is Copy and is counted by ==, so either compare the kinds apart or
  keep the reason beside the kind.
- **R263**, medium, `compiler/tests/run/percent.rs:239`: Two tests of the
  binary `run` share the name of their files, so they write over each other
  when they run at the same time.
  Also: `compiler/tests/run/format.rs:553`, `compiler/tests/run/main.rs:165`,
  `compiler/tests/run/doctests.rs:149`.
  Seen: percent.rs:239 and format.rs:553 both pass "a_wrong_template_raises" to
  same_as_the_runner, which writes <name>.py, <name>.wasm and the driver under
  target/tmp and then runs deno and CPython on them. Tests of one binary run in
  threads of one process, so each may read the files of the other. A search of
  the literals finds this one repeat. AGENTS.md calls a test that fails some of
  the time a bug. I did not see it fail.
  Proposal: Rename one of the two now, such as a_wrong_percent_template_raises.
  To prevent another, let path() keep a static map from the name to the test
  that first asked for it and panic when another test asks. Do not build the
  file name from the thread name alone: it has `::`, which Windows refuses in a
  file name and CI runs there, and the threads that the corpus starts have no
  name of a test.
- **R151**, low, `compiler/src/cpython/names.rs:1`: No test compares the lists
  of names.rs with CPython, though the other tables of cpython/ have one.
  Also: `compiler/src/cpython/exception.rs:172`,
  `compiler/src/cpython/traceback/tests.rs:131`.
  Proposal: Add a test module in names.rs that uses run_python once. It
  compares each list with sorted(dir(value)), BUILTINS with the order of the
  dict of builtins, STDLIB_MODULES with sys.stdlib_module_names, and the
  exception attributes with what each class adds. The lists of several types
  compare with the union of their dir. It also checks that every list but
  MODULE_GLOBALS, IMPORTED_GLOBALS and BUILTINS is sorted. LOADED_MODULES
  depends on how python starts, so it needs a rule of its own or only the check
  of the order.
- **R190**, low, in part, `cli/build.rs:5`: The files that wait for the
  compiler are left out of the tests in silence, also after the compiler runs
  them.
  Also: `cli/build.rs:37`.
  Seen: The main cost is not there. LEFT_OUT in
  compiler/tests/run/corpus.rs:155 names the same three ok_ files, and
  assert_covered fails the default test with 'left out but no longer
  unsupported' when the compiler takes one of them. So the person does get a
  sign, though it does not mention cli/build.rs. What is left is a second list
  with nothing that ties it to LEFT_OUT, and a name in either list that is no
  file goes unnoticed.
  Proposal: No new generated tests. Have cli/build.rs panic for a name of
  NEED_INTERPRETER that is no file of tests/inputs, and have the message of
  assert_covered (or the doc of LEFT_OUT) say to take the name out of
  NEED_INTERPRETER in cli/build.rs too.
- **R262**, low, `compiler/src/lower/mod.rs:2273`: About half of the messages
  with which the lowering refuses a program are in no test.
  Also: `compiler/src/lower/class.rs:5482`, `compiler/src/lower/class.rs:7675`,
  `compiler/src/lower/tuple.rs:269`, `compiler/src/lower/call.rs:1429` and 5
  more.
  Proposal: Add a script in `scripts/`, run by `make check`, that lists the
  messages without a test and compares them with a committed list that may only
  shrink. Write the `unsupported()` cases as each file of lower/ is touched.
  Turn a guard into an `expect` or `unreachable!` only when it is shown that
  the checker excludes the program, since a wrong guess turns a refusal into an
  internal error.
- **R265**, low, `compiler/tests/run/main.rs:81`: The tests have two ways to
  check, compile and run a program, kept apart by a difference in the checker
  that no longer exists.
  Also: `compiler/tests/run/main.rs:95`, `compiler/tests/run/main.rs:526`,
  `compiler/tests/run/main.rs:617`, `compiler/tests/run/main.rs:688` and 5
  more.
  Proposal: Delete run and same_as_cpython of re_module.rs and
  merges_as_cpython_file, use those of main.rs, and correct the comments. Then
  join the bodies that write the file, compile, run and compare in one function
  over a small Program { name, files, input, python }, with the same_as_*
  helpers as calls of it. Keep compile_file for programs of more than one file
  and for the tests that need a file on disk.
- **R266**, low, `compiler/tests/run/main.rs:715`: The assertion that a program
  stops with a limit is written by hand in dozens of tests, and 25 or so do not
  check the exit code.
  Also: `compiler/tests/run/main.rs:743`, `compiler/tests/run/modules.rs:3515`,
  `compiler/tests/run/builtin_values.rs:628`,
  `compiler/tests/run/classes.rs:3882` and 9 more.
  Proposal: One helper in main.rs, stops_with_limit(output, stdout,
  end_of_traceback, limit), that checks the stdout, the end of the stderr with
  the line `spython: ...`, and exit 1. stops_at_the_int_limit,
  stops_at_the_named_tuple_limit and stops_with call it, and the tests by hand
  move to it.
- **R267**, low, `compiler/builtins/tests/math.rs:123`: The nine test files of
  compiler/builtins copy the driver of CPython and the random generator, and
  none checks the version of CPython.
  Also: `compiler/builtins/tests/digits.rs:17`,
  `compiler/builtins/tests/div.rs:16`, `compiler/builtins/tests/hash.rs:8`,
  `compiler/builtins/tests/parse.rs:46` and 6 more.
  Proposal: compiler/builtins/tests/common/mod.rs with cpython(script, input)
  -> Vec<String>, from hash.rs, which checks the version 3.13 once and the exit
  status with the stderr in the message, plus SplitMix64 and show. The nine
  files use it. PYTHONHASHSEED=0 can be set for all.
- **R268**, low, `compiler/tests/run/classes.rs:1`: classes.rs, modules.rs and
  dict.rs of the tests have several subjects each under a doc line that names
  one.
  Also: `compiler/tests/run/classes.rs:2666`,
  `compiler/tests/run/classes.rs:3162`, `compiler/tests/run/classes.rs:3951`,
  `compiler/tests/run/classes.rs:5838` and 7 more.
  Proposal: Split with moves only, one commit for each file: class_value.rs,
  class_methods.rs, inheritance.rs and identity.rs out of classes.rs;
  from_import.rs, packages.rs, relative_imports.rs and local_imports.rs out of
  modules.rs, with write_files, same_as_cpython_files, unsupported_files and
  stops_with in main.rs. Move the hash() tests to hash.rs and the tests of set
  alone to set.rs, and correct the doc line of dict.rs. Check that the count of
  tests stays the same.
- **R269**, low, `cli/tests/cli.rs:1495`: The tests of the lints of the engine
  are split between checker.rs and 157 tests that start the binary.
  Also: `cli/tests/cli.rs:1501`, `cli/tests/cli.rs:3945`,
  `cli/tests/cli.rs:4224`, `engine/src/checker.rs:3006`.
  Proposal: Move the levelN tests that expect a diagnostic to the engine, with
  a helper that gives the id and the message. Those that ty itself reports have
  to go through check_file, not only check_file_annotations. Keep in cli.rs the
  tests of commands, options, colours and exit, and a few levels for the
  comparison with wasm. Tests that a level allows a program and check its
  output can become checks without a run.

## Comments and docs

- **R256**, medium, `compiler/src/lower/mod.rs:4117`: About 180 refusals say
  "of this type" and never name the type.
  Also: `compiler/src/lower/call.rs:674`, `compiler/src/lower/call.rs:637`,
  `compiler/src/lower/call.rs:930`, `compiler/src/lower/prelude.rs:861` and 6
  more.
  Seen: Ran `app(int, "3")`: the message is only "does not support an argument
  of this type". By my count, 83 distinct texts with "of this type" are in 177
  places. `unsupported` takes a fixed text. No plan gives a reason, and plans
  014 and 016 have tables that pair each of these texts with the program that
  caused it, which is the work that the message leaves to the reader. The
  published behavior is only the text of a refusal.
  Proposal: Add `unsupported_type(node, what, ty)` beside `unsupported`, which
  writes the type that the checker displays for the node, and use it first for
  the texts with the most places: "an argument of this type", "a variable of
  this type", "an iterable of this type". For a failed `coerce`, add the wanted
  type only where the caller has the annotation, since a Rep does not say it.
  Cut a long display. The tests that compare the text change in the same
  commits.
- **R036**, low, `compiler/src/lower/class.rs:7827`: Comments on the forms of a
  class say what was true before the later kinds and special methods.
  Also: `compiler/src/lower/class.rs:7338`, `compiler/src/lower/class.rs:694`,
  `compiler/src/lower/class.rs:783`, `compiler/src/lower/init.rs:162` and 1
  more.
  Proposal: On both guards: "Nothing would call the method, so the class would
  change in silence". Name NamedTuple and the copies of the prelude in
  `checked`, and the ClassVars of a dataclass in `attributes`. In Check::init,
  say that None stands for the code of a setter, of the __init__ of an Enum and
  of a __post_init__. Move the first comment of 7169 to `if !agrees`. If R032
  lands first, the guards and their comments go with it.
- **R059**, low, `compiler/src/lower/prelude.rs:1879`: The doc of type_map is
  on the constant PRIMITIVES, and part of it says what the code does not do.
  Also: `compiler/src/lower/prelude.rs:1954`.
  Proposal: Move the paragraph to type_map and correct it: `item` gives what
  the items of an array stand for and `copy` the type arguments of a copy of a
  class of the prelude; a variable inside a list, an array or a class of the
  prelude takes the rep of the argument; one in a Callable is uniform; one that
  nothing binds is uniform; `None` when a variable gets two reps. Leave on
  PRIMITIVES only its own two sentences.
- **R078**, low, `compiler/src/lower/closure.rs:1213`: The docs of several
  functions name fewer inputs than the code takes.
  Also: `compiler/src/lower/call.rs:31`, `compiler/src/lower/call.rs:1280`,
  `compiler/src/lower/call.rs:1558`, `compiler/src/lower/call.rs:1586` and 1
  more.
  Proposal: As proposed. `lambda_params` says that it refuses `*args`,
  `**kwargs`, positional-only and keyword-only parameters, and that the caller
  lowers the defaults. `call` says that it is a call of anything but a builtin
  or a member of a library module, chosen by what `call.func` names.
  `isinstance`, `float`, `int` and `str` state the rule in place of a partial
  list.
- **R101**, low, `compiler/src/lower/flow.rs:54`: The docs of Bindings use the
  same words, out of its ifs, for the statements inside them and for the ones
  outside.
  Also: `compiler/src/lower/flow.rs:51`, `compiler/src/lower/flow.rs:40`,
  `compiler/src/lower/flow.rs:79`.
  Proposal: Bindings: 'What a body binds, with what its compound statements
  bind.' defs: 'The `def` statements of the body, with the ones inside its
  compound statements.' classes: 'The `class` statements at the top level of
  the body. `class_of` refuses a class inside another statement.'
- **R124**, low, `compiler/src/emit/repr/mod.rs:2572`: The doc of str_slice is
  on is_own_str, and the docs of the compare and the hash of a uniform value
  say what the code no longer does.
  Also: `compiler/src/emit/repr/mod.rs:2586`,
  `compiler/src/emit/repr/mod.rs:2746`, `compiler/src/emit/repr/mod.rs:74`,
  `compiler/src/emit/repr/mod.rs:91`.
  Proposal: Move the sentence to str_slice. Move the doc to add_compare_uniform
  and correct it with the copies, the tuples and the bound methods. Give
  compare_uniform one line, and add the functions to the doc of hash_uniform.
- **R141**, low, in part, `compiler/src/emit/runtime/exc.rs:1333`: An error of
  WASI out of `OS_ERRORS` traps with no message, under a comment that speaks
  only of `fd_write`.
  Also: `compiler/src/emit/runtime/host.rs:841`,
  `compiler/src/emit/runtime/host.rs:861`.
  Seen: The fall-through of add_os_error_line is a bare unreachable, and its
  comment names only fd_write, while Expr::ReadStdin sends errors of fd_read
  there too. The case is not reachable in the hosts in use:
  compiler/runner/wasi.ts gives only ENOSPC, EISDIR, EPIPE, EBADF or EIO, and
  OS_ERRORS covers the error-code of wasi:filesystem of wasmtime. My reads of a
  directory and of a write-only stdin gave a proper OSError. add_args_bytes
  does drop both results, which goes against the rule on errors but fails in no
  host in use.
  Proposal: Correct the comment to cover fd_read. End add_os_error_line with a
  text for an unknown error of WASI in place of the bare trap. In
  add_args_bytes, test the two results and stop the program when one is not 0.
  No new table is needed.
- **R153**, low, `compiler/src/ir.rs:1856`: The doc of Expr::block sits on
  Expr::member, and the doc of Visit::read leaves out the reads of a Binding.
  Also: `compiler/src/ir.rs:1875`, `compiler/src/ir.rs:2057`,
  `compiler/src/live.rs:18`, `compiler/src/spread.rs:307`.
  Proposal: Move the sentence to block. In the doc of Visit, say that the test
  of a Binding reads only the flag of its variable and is not reported, so a
  pass that drops or moves variables has to leave out those with `flagged`. A
  new method with no user is not needed.
  Joined: R229, The doc of `Expr::block` is above `Expr::member`.
- **R175**, low, in part, `engine/src/lints.rs:180`: The docs and messages of
  the lints describe the interpreter and not the backend in use.
  Also: `engine/src/lints.rs:184`, `engine/src/lints.rs:190`,
  `engine/src/lints.rs:193`, `engine/src/lints.rs:224` and 5 more.
  Seen: The docs are out of date as said. `import re` and `import textwrap`
  run, and the doc of UNAVAILABLE_MODULE gives `import re` as its example of an
  error. A class method with `self` is refused, though the doc of
  INVALID_FIRST_ARGUMENT_NAME_FOR_METHOD says that `@classmethod` is skipped.
  Level::Full is described as unrestricted, and lints of style refuse programs
  there. The message of shadowed-module speaks of an interpreter that does not
  exist. The new message proposed is false too: "spython has a module `copy` of
  its own" does not hold for wasmgc, which refuses `import copy` as
  unavailable, and CPython reads the copy.py beside the file and prints 1.
  PENDING.md already has the two lists of modules, but not the message.
  Proposal: Correct the docs of UNAVAILABLE_MODULE, of the first argument of a
  method, of Backend::WasmGc and of Level::Full as proposed. For
  shadowed-module under wasmgc, use a message that is true for each name of the
  list, as "`copy` is also the name of a module of Python, and spython does not
  import a file with that name; rename the file", and keep the text about the
  interpreter for RustPython alone. Change the comment of OWN_PACKAGES and the
  doc of check_module too. The join of the two lists stays with its item in
  PENDING.md.
- **R177**, low, `engine/src/checker.rs:2428`: The doc of `has_decorator_named`
  sits on `is_dunder`.
  Also: `engine/src/checker.rs:2431`, `engine/src/checker.rs:2437`.
  Proposal: Move the three lines to has_decorator_named.
- **R178**, low, `engine/src/checker.rs:2643`: Two `nested.bindings.clear()` do
  nothing, and their comments say they stop a report.
  Also: `engine/src/checker.rs:2644`, `engine/src/checker.rs:2791`,
  `engine/src/checker.rs:2793`, `engine/src/checker.rs:2587`.
  Proposal: Delete the two calls and their comments, and say in a doc of
  add_nested that the bindings of the nested scope do not reach its parent.
- **R191**, low, `engine/src/check.rs:116`: Comments give reasons of the
  interpreter for code that now serves the compiler, and some are false.
  Also: `engine/src/spython_lib.rs:1`, `cli/src/main.rs:34`,
  `engine/src/error.rs:27`, `engine/src/error.rs:77` and 1 more.
  Proposal: Write the reason of today in each: the annotations follow 3.14 and
  ty must not take the version of the Python of the machine (check.rs); the
  checker and the compiler read these sources (spython_lib.rs); the program or
  the runner wrote the traceback (error.rs, both places); the full list of the
  imports with args_sizes_get (wasi.ts). In main.rs say what still hides
  --backend, which the user should confirm, or show the option.
- **R198**, low, `compiler/builtins/src/lib.rs:1`: The headers of the crate and
  of `math.rs` describe less than what they hold.
  Also: `compiler/builtins/src/math.rs:1`.
  Proposal: In lib.rs: a builtin takes and returns numbers, or bytes in linear
  memory, gives the result of CPython for a float, a hash or a code point, and
  leaves the GC values and the exceptions to the emitted code. In math.rs:
  limit the last bit to the functions of `unary!` and f64_atan2, and say that
  nextafter, ldexp, fma, ulp and remainder are exact. Change the line of
  compiler/builtins/ in AGENTS.md with it.
- **R228**, low, `compiler/src/ir.rs:807`: The docs disagree on whether a value
  of `Rep::Object` may be null.
  Also: `compiler/src/emit/repr/mod.rs:1391`,
  `compiler/src/emit/dispatch.rs:148`, `compiler/src/emit/dispatch.rs:102`,
  `compiler/src/lower/class.rs:6728` and 1 more.
  Proposal: State at Rep::Object in ir.rs that a value is never null, except
  the operand of Expr::NotNone, which or_null makes with a Narrow from
  ObjectOrNone. Correct the comments listed. In a separate commit, check with
  an assertion that no null reaches dataclass_eq, repr_at and the write of an
  object, then let a Rep::Object skip the *_or_none function and the null test
  there.
- **R257**, low, `compiler/src/lower/hash.rs:305`: Many limits stop the program
  with a noun phrase that does not say that spython lacks something.
  Also: `compiler/src/lower/closure.rs:686`, `compiler/src/lower/enums.rs:502`,
  `compiler/src/lower/prelude.rs:1140`, `compiler/src/lower/class.rs:3813` and
  8 more.
  Proposal: Add `limit_unsupported(what, site)` beside `limit`, with the prefix
  'the wasmgc backend does not support ' in one constant that the CLI shares.
  Use one of the two in every site that raises Class::Limit by hand. In the
  prelude, add `stop_unsupported(what)` for the noun phrases and keep `stop`
  for sentences. Texts such as 'an internal error in the engine of the regular
  expressions' stay in `stop`, reworded as sentences. The tests that match the
  texts change in the same commit.
- **R264**, low, `PENDING.md:43`: PENDING.md lists as open several cases that
  the compiler already runs as CPython.
  Also: `PENDING.md:60`, `PENDING.md:106`, `PENDING.md:150`, `PENDING.md:171`
  and 3 more.
  Proposal: Delete the items at lines 171 and 361. Narrow these: line 43 to the
  order of a union of tuples, after a check of it; line 60 to a `type[T]`
  without a bound; F9 to the generic NamedTuple; line 150 to the program with
  dict[str, object]. Name the assertion on params_of in signature_of in place
  of the line number, and correct the date after a check of the whole file. Put
  each open program that compiles or is refused in compiler/tests/probes, with
  its outcome in EXPECTED of probes.rs. Before adding the ones that trap or end
  in an internal error, check that Outcome can describe them.
- **R270**, low, in part, `AGENTS.md:391`: The tests of the corpus read
  ../na-programacao, which AGENTS.md does not list among what is outside the
  flake, and a run without it passes with no visible sign.
  Also: `compiler/tests/run/corpus.rs:42`, `compiler/tests/run/corpus.rs:59`,
  `compiler/tests/run/corpus.rs:66`, `compiler/tests/run/measure.rs:705`.
  Seen: AGENTS.md lists only ../pygments under Exceptions, while corpus()
  (corpus.rs:42) adds ../na-programacao when it is there, for two default tests
  and measure_corpus, and no file of rules or CI names it. The skip is written
  with eprintln, which cargo hides for a test that passes. The choice itself is
  deliberate: the doc of corpus() says 'when it is there', and plan 009 (step
  25) cites corpus.rs as the model for a skip that is written. cli/tests/inputs
  stays covered and checked without the book.
  Proposal: List ../na-programacao in the Exceptions of AGENTS.md beside
  ../pygments, saying that the two corpus tests and measure_corpus read it and
  that without it they run on cli/tests/inputs alone. Splitting the book into
  tests of its own, so that the output of cargo shows whether they ran, is a
  second step. It also takes slow tests out of the default command, which
  PENDING.md asks for.

## Against a recorded decision

Only the user reopens the decision.

- **R022**, medium, `compiler/prelude/__spython_prelude__/dict.py:898`:
  `set_like_contains` stops at a view of the pairs that
  `DictItems.contains_object` already answers.
  Also: `compiler/prelude/__spython_prelude__/dict.py:837`,
  `compiler/prelude/__spython_prelude__/dict.py:780`,
  `compiler/prelude/__spython_prelude__/dict.py:882`,
  `compiler/prelude/__spython_prelude__/dict.py:926` and 1 more.
  Decision: plan 009, item 25: the prelude could not take apart a pair of a
  value of any type. `DictItems.contains_object` now does.
  Seen: Ran `d.items() >= s`, `s <= d.items()`, `d.keys() <= e.items()` and
  `{(1, 2): 0}.keys() == {1: 2}.items()`: spython stops in all four and CPython
  prints True. The message speaks of a view of the keys that the first two do
  not have. The reason in the comment, in plan 009 (item 25, 'o prelude não
  desfaz um par de um valor de qualquer tipo') and in the test no longer holds,
  since `DictItems.contains_object` in the same file takes the tuple apart, and
  `(1, 2) in xs` of an Iterable of the items prints True.
  Proposal: In `set_like_contains`, add `if isinstance(other, DictItems):
  return other.contains_object(x)`, remove the comment, and end with an error
  for a value that `set_like_len` does not take, so no wrong value passes in
  silence. `DictItems.within` may keep its branch, which saves the tuple. Turn
  the test of tests/run/dict.rs into `same_as_cpython` and add the four
  comparisons above.
  Joined: R015, The reason why a view of keys cannot compare with a view of
  pairs no longer holds, and the program still stops there.
- **R171**, medium, `engine/src/checker.rs:1721`: `needless-bool` and
  `true-false-comparison` give an advice that changes the program when the
  value is not a `bool`.
  Also: `engine/src/checker.rs:1520`, `engine/src/lints.rs:687`,
  `engine/src/lints.rs:755`.
  Decision: decision 2 of plan 014: the lints of level 5 stay as they are. It
  is about which ones run, not about a wrong advice.
  Seen: I ran them at level 5. `if xs: return True else: return False` with a
  `list[int]` is refused with "Return the condition directly", and `return xs`
  is then refused as invalid-explicit-return. `x == False` with `bool | None`
  is refused with the advice `not value`, which changes the result for None. `x
  == True` with an `object` and `n == True` with an `int` are refused too, and
  `f(1, 2)` prints True in CPython, where the test is not redundant. Decision 2
  of plan 014 keeps the lints of level 5 as they are, but it is about which
  lints run and not about a wrong claim of a message. An ordinary valid program
  is refused, and the advice changes what it does.
  Proposal: Move the test of check_bool_ctx to a method is_bool(expr). In
  check_needless_bool, report only when the condition is a `bool`. In
  check_literal_comparisons, report TRUE_FALSE_COMPARISON only when the other
  side of the pair is a `bool`. An expression without an inferred type is not
  reported. Say in the docs of both lints that they need a `bool`. Tell the
  user, since decision 2 of plan 014 touches it.
- **R183**, medium, `cli/src/wasmgc.rs:153`: `execute` holds the standard error
  until the program ends, for a reason that ended when the runner became ours.
  Also: `cli/src/wasmgc.rs:169`, `cli/src/wasmgc.rs:174`,
  `compiler/runner/wasi.ts:235`.
  Decision: plan 009, step 24: the error of wasmtime had to be replaced. The
  runner is now ours, and writes its error as the last line.
  Seen: Ran `sleep 6 | timeout 4` on the program: CPython writes `reading`
  before the kill, spython writes nothing, both exit 124. execute pipes the
  stderr and calls .output(). Plan 009 (line 7418) accepts this because the
  error of wasmtime had to be replaced. Since bc45b43a the program runs in
  wasi.ts, which writes the trap as one last line, and runner_trap reads only
  that last line, so the reason no longer holds for the rest of the stream.
  Proposal: Spawn deno, read the pipe while it runs and forward the bytes as
  they come, holding back only an unfinished line that is still a prefix of
  `wasm trap: ` or starts with it. At the end give the held line to
  memory_error and recursion_error, and write it as it is when both return
  None. Forward bytes, not lines, so a prompt without a newline shows at once.
  Update the comment in execute. The runner writes the trap after whatever the
  program left on its last line, so have it start the trap on a new line or
  send it on another channel.
- **R172**, low, `engine/src/checker.rs:893`: `float-exponent` refuses `0 ** x`
  in the wasmgc backend for an error that only RustPython has.
  Also: `engine/src/checker.rs:900`, `engine/src/checker.rs:858`,
  `engine/src/lints.rs:380`.
  Decision: decision 2 of plan 014, as R171.
  Proposal: In the branch !can_be_negative, report only when the backend is
  RustPython, behind the cfg of the feature, and return with no error for
  WasmGc. Correct the doc of check_float_exponent and decision 11. Move the CLI
  test of the zero base to the feature. In
  level5_rejects_a_float_exponent_with_a_base_that_can_be_negative, take out
  the lines `0 ** x` and `0.0 ** x` and lower the count. Add a test of the
  compiler that compares `0 ** x`, `0.0 ** x`, `b ** x` and `pow(False, x)`
  with CPython for x of -0.0, 0.5 and -1.0, and check that a `bool` base
  lowers.
