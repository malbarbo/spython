# Plan: the bugs of the review

Status: done, on 2026-12-26, in 7bb08121, from 4ad5d4f3. The user approved it on
2026-12-26. Three subagents checked it on 2026-12-26, one for each wave, against
a6bbe23d, each with a prototype and programs of its own compared with CPython 3.13.5. All the
fixes but those of R182 and R253 were tried. The one of wave A found that
`print(*xs)` traps without an Enum and that the proposal broke a program, that a
generator has the bug of R128 too, and that a file for the trap is simpler than
a line of the standard error. The one of wave B put R039 before the dispatch of
R052 and R065, found two more recursions beside R129, two more bugs of a method
that only a subclass has, and the limit of R254. The one of wave C found that
the proposal of R014 made a program almost three times larger, that R154 costs
every program, that a recursive alias can run, and that one change gives a
traceback to every failed cast.

The prototypes are the local branches `prototype-018-a`, `prototype-018-b` and
`prototype-018-c`. They have no tests and are not to be merged: each step takes
from them what it checks again. The programs of the reviewers are in
`prototype-programs` of each one.

The review of all the code (`plans/done/017-a-review-of-all-the-code.md`) found 42
bugs: 7 of high severity, 27 of medium and 8 of low. Each has its place, what
was seen, a proposal and most of the time a program in
`plans/review-findings.md`, under its id. This plan fixes 41 of them and leaves
R154 as it is (decision 6). It is the first front of the review, before the ones
that move code, so that a move changes no behavior and can be checked by the
bytes of the modules.

This file does not repeat the findings. It says the order, what goes together,
where the work differs from the proposal, and the choices.

## Rules

- A commit closes one finding, or the ones with one cause. It has the test, the
  fix, and the removal of the finding from `plans/review-findings.md` and of its
  line from `PENDING.md`. A refactor that a fix needs is a commit before it.
- The test comes first and is seen failing. It is the program of the finding
  and the neighbours that its text names, compared with CPython 3.13.5. For
  each one the plan asks for the other places with the same cause, and they
  close in the same commit.
- `same_as_cpython` passes when both sides end with the same error. The first
  commit of the plan gives all the tests the helper of `library.rs` that asks
  for the exit 0, and the new tests use it.
- A change in the fork of ruff is a commit there, a push that the user
  approves, and an update of the lock here.
- A program that the compiler does not take after a fix is refused with a
  message, never run with another result. A refusal of a program that runs
  right today is a choice of the user (see "Decisions of the user").
- A finding whose fix is a cost in speed is measured in V8 before and after:
  R013 and R158. The size of a program is measured for R158 and R159. In the
  prototypes `%` grew a program by about 1.2 KB, and `f(**kw)` by 2.5 KB.
- Each fix is the small one. The designs that would prevent the class of the
  bug, such as `struct Context` (R232), stay for the front of the types.
- No step of plan 016 runs at the same time.

## Steps

Wave A, the bugs of high severity and what shares their code:

1. R274, `print(*xs)`. An Enum is not needed: `print(*zip([1], ['a']))` traps in
   a program without classes, since the tuple that `zip` gives is of another
   class than the one of its type. `iterated_shape` alone leaves this case and
   breaks `print(*reversed([C.A]), *enumerate(C))`, which is right today. The
   `str` is asked for the classes of a union with the item in it, which adds
   every class of a tuple, and of any object when the item has no shape. Tests:
   an Enum, an object beside an Enum, `zip`, `enumerate`, `d.items()`, the
   `*args` of a function and of a generic one, and `sep` and `end`.
   `str.format(*xs)`, `raise E(*xs)` and `%` are refused or right today.
2. R271 and R038, in one commit: `load_prelude_globals` and `prelude_copy` go
   through one function that sets aside `scope`, the comprehension of the
   module, `module_handlers`, `substitutes`, `set_use` and `converting`.
   `program_node` crosses over.
3. R260 and R087, two commits: `except*` is refused, and `except ()` catches
   nothing. `except () as e` gives `e` no type, so `try_except` skips the arm
   of an empty tuple, in place of the `unwrap_or` of the proposal.
4. R128: the locals of a pending `return` go from `Code` to each `Cleanup`. A
   generator has the same bug in another place, as the `return` writes the
   field `result` before the cleanup runs: `try_` keeps the field in a hidden
   variable at the start of the cleanup and puts it back at its end.
5. R001: a refactor first, the one `init_layout` that the six functions read,
   in the order of today, with the modules of the corpus the same byte for
   byte. Then the order of CPython, with the tests that the finding lists. The
   layout skips the fields with `init=False`.
6. The end of a run:
   - R133: `ProgramFailed` carries the exit code as a `NonZeroU8`. It touches
     code behind the feature `interpreter`, so `make check-interpreter` runs.
   - R143: the module exports `flush_io`, and the runner calls it after every
     trap, also one that `trapKind` does not know. The runner writes the trap
     to a file in the directory of the run, not to the last line of the
     standard error (see "Options"). The test in `cli/tests/cli.rs` that
     asserts an empty stdout for a `MemoryError` changes to what the program
     wrote, as CPython does. A trap with a full disk gives 1, not 120.
   - R183: the program inherits the standard error (decision 3).
7. The doctests:
   - R180: a line that starts inside a string has no indentation. For an
     f-string that is the whole of it, from its first token to its last,
     since the text of `{y = }` is part of the value.
   - R182: an example without a statement is an error.
   - R181: the driver in `compiler/src/lower/doctest.rs` tests, before each
     docstring, that its `def` is the one that the name has. The compiler
     keeps that already for a name defined twice, so no `def` gets a flag. Of
     two classes with one name, the last one runs. The runner of RustPython
     keeps the bug, with a line in `PENDING.md`.

Wave A landed on 2026-12-26, in 39962e37. `/code-review` found two bugs, fixed
in c41b3dc0, and `/simplify` gave nine commits. The tests cover 95.90% of the
lines, and the 80 programs of the corpus went from 1,465,369 to 1,466,249 bytes.
The same source gave another module from one compilation to the next, since the
names that a `NameError` suggests came in the order of a hash map; c2606017
sorts them.

Wave B, the lowering:

8. The order in which code runs:
   - R039, a name read after a walrus. Keyword arguments and the slices of a
     union have the same bug and the same fix. It comes before R052 and R065,
     whose dispatch calls `hold_after`.
   - R095, the `iter` of `sum`.
   - R094, the `__len__` of an `Iterable`. `','.join(obj)` calls `__len__`
     today where CPython does not, and closes in the same commit.
9. Enums: R029, a name given twice; R027, the `return` in an `__init__`; R064,
   `in` with a member of a Flag; R112, an IntFlag on the right of `&`, `|` and
   `^`. For R112 the rule goes in `flag_binary` and in the default arm of
   `int_flag_binary`. The checker types `a | P.R` of an `a: int` as `int`, so no
   limit is needed.
10. Classes:
    - R028: a field annotated twice is refused, with a `ClassVar` or an
      `InitVar` among the annotations too.
    - R053, `object.method(x)`. The call is virtual today, so
      `ValueError.__str__(e)` runs the method of a subclass as well. A method
      of an exception is called on the class that was written, with its
      arguments, so that `Exception.add_note(e, 'n')` runs. `object.__eq__` and
      `object.__repr__` of a builtin value are refused.
    - R052, a method of `int` or `str` that an enum overrides (decision 1).
    - R065, `index` and `count` of a NamedTuple (decision 2). A field of that
      name, called through a `Sequence`, raises the `TypeError` of CPython.
11. Functions inside functions: R071, a `del` of a recursive one; R096, a `def`
    with the name of another variable, where `rest_tuple` has to convert too
    for a `def args()` beside `*args`.
12. R273, the chain of comparisons with a call that gives `None`. Only
    `tuple_compare` panics. The one `chain` of the first commit of R048 closes
    it. The second commit of R048 stays for the front of the repeated decisions.
13. A method that only a subclass of the static class has: R111, `%` with a
    `__getitem__`; and two found by the review of this plan, `5 in a` with
    `__contains__`, and `list(a)`, `sorted(a)` and `[*a]` with `__len__`.
14. The limits of the compiler:
    - R129, a NamedTuple with a field of its own class. `tuple_order` and
      `Lowering::unset` recurse without end too.
    - R254, a long expression (see "Options").
    - R253, the thousand parameters. The count is of the parameters of the
      `__init__`, with the flags of the factories, and not of the fields.
15. R144, the constant `0 << n`. Each set of the test is in a program of its
    own: CPython merges equal sets of constants of a module, and the compiler
    does not, which goes to `PENDING.md`.

Wave B landed on 2026-12-26, in b53963dc. `/code-review` found that a field of a
NamedTuple named `index` or `count` made the compiler refuse programs that ran,
fixed in 133a92e2 and 430c838e, and `/simplify` gave ten commits, up to
f98cb48e. The tests cover 95.94% of the lines, and the 80 programs of the corpus
stay at 1,466,249 bytes.

Wave C, the prelude, the checker, and the crashes of `PENDING.md`:

16. Containers:
    - R011, `del d[k]` of an empty dict, and R012, `xs.remove`.
    - R013, a StrEnum key in a dict of `str`. The entries move to a
      table of any keys before the search, as in `insertdict` of CPython, so
      `find` runs once and the index needs no count.
    - R014, the message of `range.index`, after a commit for `prelude_arg`,
      which turns a `bool` into an `int` for a parameter of the type `object`.
      `Range.index` takes an `object` and picks the message. To send every
      call to `index_object`, as the finding says, took a program of one line
      from 14290 to 40416 bytes; this takes about 215.
17. R158, `%d` of an object with `__int__`, through a late function with an arm
    for each class. CPython puts its own message in place of a `TypeError`
    raised inside `__int__` or `__index__` for `%d`, `%x` and `%c`, and not for
    `%f`.
18. `math`: R054, the order of `isclose` and `log`, which leaves
    `Expr::LogBase` without use; R055, `dist`.
19. R159, "Did you mean" for a keyword argument, with the distance of
    `suggest.rs` in the prelude.
20. R168, the lints inside `del` and `type` (decision 4).
21. The crashes of `PENDING.md`:
    - A failed cast and an `unreachable` end with a traceback and a message
      that a value is not of the type that the checker gives it. The runner
      sends the offsets of these traps too, and `trap.rs` makes the traceback,
      without the innermost frame, whose cast has no site. It needs step 6. It
      answers the `dict` with other keys under `isinstance`, where the types of
      Python have a hole, and the variable of a module read in a cycle of
      imports.
    - `**kwargs: Unpack[K]` is refused: the checker gives one parameter for
      each key, and `signature_of` pairs them by place.
    - A recursive alias (decision 5). An alias inside itself, or met again
      inside another recursive one, becomes `Shape::Any`, in the fork of ruff.
      The prototype cut only the first case, and eight aliases that name each
      other did not finish in 120 s.
      `TypeAliasType::is_recursive` of ty tells which alias to cut.
    - A class as the argument of a `Callable | None`: its call stops with a
      limit. `print(p)` of such a parameter, found by the review of this plan,
      ends in `unreachable`, since `classes_in` gives no class for a
      `Callable`; it gives the class of the classes.
    - The overload with `float` over a Protocol stops with a limit.

Wave C landed on 2026-12-26, in 7bb08121. `/code-review` found nothing, and
`/simplify` gave six commits. The tests cover 95.86% of the lines, and the 80
programs of the corpus stay at 1,466,249 bytes.

Each wave ends with `make check`, `make test`, `make coverage`, `/code-review
medium` and `/simplify`, with the size of the corpus of programs before and
after. The plan is done when no bug of the review is left in
`plans/review-findings.md` and `PENDING.md`, or each one left has a reason that
the user accepted.

## Options

### All the bugs, or only the ones of high severity

- Only the 7 of high severity, and then the organization. The structure is
  right sooner, but 35 known wrong results stay in the code that moves, and
  their lines and proposals age with each move.
- All of them (chosen). Most are small and have a program and a proposal ready.

### The small fix, or the design that prevents the bug

- The design first: `struct Context` before R271 and R038, the enum of the
  prelude classes before R053. A fix waits for a refactor of many files.
- The small fix with its tests (chosen). The tests then guard the design when
  its front comes. R001 and R273 are the exceptions: there the shared function
  is the fix.

### A long expression (R254)

- Count the depth and refuse over a limit, on the stack that the shell gives.
  The limit would depend on `ulimit`, or be too low.
- Run the check and the compile in a thread with a stack of 256 MB, and refuse
  an expression of over 10000 nodes of depth, counted right after the parse
  (chosen). CPython 3.13.5 refuses over 9997 terms of `+` and 4997 chained
  calls, so the limit is its own. A debug build took 9900 terms and 4900 calls
  with this stack, and the lowering was what overflowed first with less. The
  tests go through the CLI, since a test runs in a thread with a small stack.
  The lowering of `+` is quadratic, 45 s for 9900 terms in a debug build, which
  goes to `PENDING.md`.

### How the runner tells of a trap (R143, R183)

- The last line of the standard error, as today. The CLI has to hold the
  stream, or read it while it comes and hold back what may be that line. The
  line needs a newline of its own, and a program can write one like it.
- A file in the temporary directory of the run (chosen). The CLI reads it at the
  end and touches the streams of the program no more. The runner gets the
  permission to write that one path.

## Out of scope

- The four findings against a recorded decision, but for R183.
- The findings that are not bugs, even in the files that a step touches.
- The other lines of `PENDING.md`: programs that are refused, and differences
  that the user already weighed.

## Decisions of the user

None is open.

1. R052: a method or a property of an IntEnum, an IntFlag or a StrEnum with the
   name of one of `int` or `str`, as `def title(self)` in a StrEnum, is not
   called through a value of the type `str`. Refuse such a definition, which
   refuses programs that run right today, or find the member at run time. The
   prototype of the second is about 120 lines, and a program without such a
   method has the same bytes; one call grew by 161. The user chose to find it
   at run time, on 2026-12-26.
2. R065: the same for `index` and `count` of a NamedTuple, in about 60 lines.
   The user chose to find it at run time, on 2026-12-26. A small program with
   such a method grew by 16 KB in the prototype, and the step finds out why.
3. R183: write the standard error as it comes, against step 24 of plan 009,
   whose reason ended with the runner of our own. The user reopened that
   decision on 2026-12-26 and chose this.
4. R168: `type L = list`, `def f[T: list]` and an unused `type A = Any` pass
   today, and run. Refuse them, as in any other annotation, or leave the lint
   for `del` alone. The user chose to refuse them, on 2026-12-26.
5. A recursive alias: support it, with a change in the fork, or refuse it.
   The user chose to support it, on 2026-12-26.
6. R154: an uncaught `ValueError` or `OverflowError` of `re.compile` writes a
   traceback without the frames of `_compiler.py` and `_parser.py`, where plan
   009 has the program stop with a limit. The mark that makes it stop costs 162
   bytes in each program. The user chose on 2026-12-26 to leave it: the
   exception, its message and the exit code are right, and the limit would take
   away a traceback that still helps.

## What landed

The 21 steps, in the three waves above. Of the 42 bugs of the review, 41 are
fixed and R154 stays as decision 6 says. The crashes of `PENDING.md` that step
21 lists are gone: a program that they stopped now runs, is refused with a
message, or stops with a limit and a traceback. The fork of ruff has one new
commit, the shape of a recursive alias.

Left out, in `PENDING.md`:

- A class other than `str` in a `Callable` of a union or of a container is a
  value, and its call stops with a limit.
- An overload that gives a `float` to a Protocol, and a `dict` with keys that
  are not `str` under `isinstance`, stop with a limit.
- `**kwargs: Unpack[K]` is refused.
- A field of a value that `isinstance` finds to be of a generic class is refused
  in a union, which the tests of the recursive alias showed.
