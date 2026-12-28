# Plan: the findings of the review that are not bugs

Status: done, on 2026-12-27, from ecf321f4 to 4dae04df. The user approved it on
2026-12-26. Three
subagents checked it on 2026-12-26 against de48aae0, one for each wave, each
finding in the code of that day. The one of wave A ran the same tests twice and
got the same 3944 modules, found that plan 018 had closed the bugs of R232,
changed its struct from one `RefCell` to cells that are swapped whole, and
settled which file gets what in step 3. The one of wave B refused three
findings, put R234 before R220, and found six that make refused programs run.
The one of wave C refused four, found a bug in the sign of the nan of
`math.fma`, and gave R019 a test in place of a body that raises. The author ran
the programs of `fma`, `str.join` and R169 again, and corrected R169: `match` is
refused by the wasmgc backend. No prototype was built: that R232 and R041 keep
the bytes comes from reading the code.

The review of all the code (`plans/done/017-a-review-of-all-the-code.md`) left
189 findings in `plans/review-findings.md` after plan 018 closed the bugs: 1 of
high severity, 22 of medium and 166 of low. This plan looks at 186 of them: its
review refused 7, and 179 are in the steps, 34 in wave A, 66 in wave B and 79 in
wave C. The other three go against a recorded decision (R022, R171 and R172),
and the user settles them one at a time, outside this plan.

Plan 017 thought of one plan for each front. The user chose one plan for all on
2026-12-26: the 23 of high and medium severity first, but for the two that wait
for a decision, and then the low ones by the code that they touch and not by
their theme, so that each file is opened once.

This file does not repeat the findings. It says the order, what goes together,
and where the work differs from the proposal.

## Rules

- Each finding is checked against the code of the day before its change. Only a
  sample of them was checked by hand, and 41 hold only in part. A finding is
  refused when it no longer holds, when the change is not shorter or clearer
  than what is there, or when it costs speed or size that nothing pays for. The
  refusal and its reason go to the list "Refused" of this plan.
- A finding that is closed or refused leaves `plans/review-findings.md` in the
  same commit, with its line of `PENDING.md`, if it has one.
- A commit closes one finding, or the ones that are one change. A move is a
  commit of its own, with no other change, and so is a rename.
- A move, a rename or a change of types gives the same bytes. Step 1 makes the
  command that compares them. A change that is meant to give other bytes says
  so in its commit, with the size of the corpus before and after.
- A change of behavior has a test that is seen failing first, and the expected
  result comes from CPython 3.13.5. A refactor needs no new test when the
  present ones cover it.
- A program that runs right today keeps running. A finding whose change would
  refuse one goes to the user.
- A bug found on the way is fixed in a commit of its own, before the refactor
  that met it.
- No step of plans 014 and 016 runs at the same time.

## Steps

### Wave A, the findings of high and medium severity

1. The net under the refactors:
   - R263: two tests stop sharing the name of their files. `path()` then panics
     when a second test asks for a name. One test may ask twice, as two of
     `classes.rs` do, and the threads of the corpus have no name of a test.
   - `scripts/same_modules.sh`, which hashes the modules that `make test-rs`
     leaves in `target/tmp` and compares them with the hashes of an earlier
     run. The review of this plan ran one build of the tests twice, with 6 and
     with 4 threads: the 3944 modules were the same. The script follows from
     what it saw:
     - The directory keeps the modules of older runs, so the script takes only
       the files newer than its start, and a name that only one run has is a
       difference.
     - A module has the path of its source, and a module of the corpus has it
       in its name too, so both runs are in one checkout. The hashes stay in
       `target/`.
     - Of the programs that one test compiles under one name, only the last is
       compared. The sites of a traceback on a trap are not in the bytes. The
       tests cover both.
   - R261: a probe says why it is refused.
2. R232, `struct Context`. Plan 018 did the first half: `away` puts aside six
   cells for `prelude_copy` and `load_prelude_globals`, so the four bugs of the
   finding are closed. What is left is that `away`, `in_context`, `prelude_copy`
   and `define_late` each name their own part of the state. It comes before the
   moves, since it changes the functions that step 3 moves. In commits:
   - `set` takes its `SetUse` as an argument, and the cell `set_use` goes away.
     `display_in` still goes through what `expr` does around a node: the
     substitutes, `program_node`, `at_node` and `read_as_checked`.
   - `Context` holds `unit`, `types`, `ops`, `scope`, `comprehension`,
     `module_handlers`, `substitutes`, `converting`, `raises`, `annotation` and
     `program_node`. Each field stays a cell of its own, not one
     `RefCell<Context>`: about 20 places hold a `borrow_mut` of the scope while
     they may read another field, and `expr` changes `program_node` at each
     node. `entering(context, f)` swaps every field through one destructuring
     without `..`, so a field that is added and not swapped does not compile.
     It gives back the inner context too.
   - A context starts empty but for `unit`, `types`, `ops` and `program_node`,
     which its constructor asks for. `Asker` of `late.rs` holds also
     `converting`, in place of the closure that puts it back.
   - `reads_classes` stays out. It gathers what the code read, for
     `reading_classes`. If the read of a nested copy were lost, a late function
     would not be written again.
   - `raises` of a copy is read from the inner context. The load of the globals
     of the prelude leaves its `raises` in the function that read them first.
     The refactor keeps that, for the same bytes; to drop it is a commit of its
     own, if the bytes change for the better.
   - `in_unit` and the signatures run today with the scope around them.
     An empty scope there is a commit of its own too.
3. One subject in each file of `lower/`. A commit moves the code to one file
   and changes only paths and visibility. What a finding asks beside the move
   (a new function, a rename, a removed copy) is a later commit. Where two
   findings put a function in two files, the list below decides. In this order,
   as each group is used by the next:
   1. What the other files import:
      - `build.rs` (R200): the pure builders of `Expr` and `Stmt` that more than
        one file uses, with `quiet_call` of `tuple.rs`;
      - `flow.rs` (R211): the questions on a body; `binding.rs` gets
        `imported_before` and `bound_before`;
      - `shapes.rs` (R201): the four queries on a module, also asked by R204;
      - `typing.rs` (R210): the decorators of `typing` and the overloads. The
        lists of modules wait for R089, in step 6.
   2. Out of `mod.rs` (R208, R202): `params.rs`, `sites.rs`, `scope.rs`,
      `funcs.rs`, `declare.rs`, `split.rs` (the operands held and split, and
      the substitutes) and `reps.rs` (from a type to a rep, `holds`, `join`,
      `coerce`, and `as_rep` of `prelude.rs`). `dict_loop`, `dict_part` and
      `unpacked_shape` go to `unpack.rs`. `mod.rs` keeps the entry, `Unit`,
      `Lowering` and `Context`.
   3. Out of `prelude.rs` (R209, R205): `prelude_globals.rs`; `intrinsics.rs`,
      with the machine functions of `expr.rs`; `method_call.rs`; and
      `class_test.rs`, with `isinstance`, `issubclass`, `instance_test`,
      `type_of`, `class_test`, `Leaf`, `kind_of` and the method `type_name`.
      There is no `instance.rs` (R204), and `class_value.rs` does not get them
      (R209).
   4. Out of `expr.rs`, `call.rs`, `stmt.rs` and `tuple.rs`:
      - `number.rs`, the new name of `index.rs`, and `subscript.rs` (R206);
      - `list.rs`, `dict.rs`, and what `set.rs`, `format.rs` and `tuple.rs` get
        (R212), with `list_builtin` and `tuple_builtin`, which R204 wants in
        `builtins.rs`;
      - `builtins.rs` (R204): the choice by the name, `split_call` and the
        other bodies. `builtin_value.rs` gets `func_arg`, `value_item`,
        `method_value` and the free `type_name` of `closure.rs`;
      - `operators.rs` and `tuple_compare.rs` (R212);
      - `narrow.rs` (R086), before R079 changes the same functions;
      - `is` to `identity.rs` (R047), which first takes the block out of
        `compare`, and `raise` to `exceptions.rs` (R093).
   5. Out of `class.rs` (R199, R005, R207): the directory `class/`. `mod.rs`
      keeps the table and its types, so the files under it see their private
      fields. Then `form.rs`, `declare.rs`, `attribute.rs`, `init.rs`,
      `call.rs`, `text.rs`, `eq.rs`, `dataclass.rs`, with the three functions
      of `class_value.rs`, and `enum_members.rs`. It is last because the groups
      before it take code out of it. The one list of the fields of a member
      (R207) comes after the move. It gives the same bytes: `$own` is only of a
      `StrEnum`, which has no `__init__`.
4. The types that hold a class and a call, after the moves:
   - R218, `struct Field` in place of five parallel vectors;
   - R031, after R218, in the three steps of the finding. The data of an Enum
     and of a dataclass goes to an enum beside `Kind`, which stays `Copy`;
   - R222, `PreludeClass` in place of pairs of strings. `CopyKind` stays, as the
     wider question;
   - R073, `CallArgs`;
   - R147, `Site` with three variants. The bytes do not show a `Caller` in a
     function with a frame that no test compiles, so each use of `Site::NONE`
     is read, and `make test-pygments` runs with the assertion of `at`;
   - R079: the use of a narrowed tuple is a value, not the shape of the IR.
     Programs that stop today run, so it has tests. With `v` and `h.v` of
     `int | tuple[str | None, str]` that hold a NamedTuple of two `str`, these
     stop today: `len(h.v)`, `h.v[0]`, `for x in h.v`, `sorted(v, key=str)`,
     `v.count(x)`, `v.index(x)`, `v == (...)` and `a, b = c, d = v`. `v * 2`,
     `v + (...)` and `x in v` run.
5. The decisions that are taken twice:
   - R032, one `special_form`, after R067, which joins the two lists of
     operators. A Protocol leaves out `__eq__`, `__ne__` and `__hash__` of the
     forms, and the text of each refusal stays;
   - R041, `lower_program` runs until no step does work. `lower_queue` says
     whether it lowered or replaced a function. The panic for a reserved
     function without code is R220, in step 8, and not part of this;
   - R048, one constructor of a comparison, for the four tails of
     `compare_lowered`, which takes the operands already coerced;
   - R134, with R135: `Layout` has the order of the rec group and of the fields
     before the ones of a class.
6. What the user and the reader see:
   - R247, with R089: `library` is the files of CPython, and the six others are
     the enum `Known`, since `KnownModule` is a type of ty that the same files
     read. `ANNOTATION_NAMES` and `import_library` go to `modules.rs`, in a
     commit before the rename;
   - R256, a refusal names the type, in the form that the user chooses (see
     "Decisions of the user"). About 180 places have one of 86 texts, so it goes
     by text, the ones with the most places first.

Wave A landed on 2026-12-27, in b003b474. `/code-review` found two bugs, both
fixed, and 13 of the changes of `/simplify` keep the bytes. The corpus has
1466443 bytes before and after the wave.

### Wave B, the low findings of `lower/`

In each step the renames come last.

7. Classes: R008, R009, R010, R034, R035, R036, R114, R237, R243, R250, R252.
   - R009: two texts, the one of a read and the one of a store, which ends with
     "and no __dict__ for setting new attributes". Each site keeps its own.
   - R010 comes after R207 and R218, which move the constants and the fields.
   - R036: R032 removes the two guards and their comments. Left are the comments
     of `checked`, of `attributes` and of `Check::init`.
   - R237: the enum of R222 takes the name `PreludeClass`, so the struct
     `ClassCopy` gets another name or keeps its own.
8. Scopes, modules and the state of the lowering: R042, R043, R072, R077, R078,
   R090, R101, R105, R213, R220, R234, R240, R242.
   - R072: the match on the kinds of a parameter is exhaustive. No program shows
     the names that are missing today, since a `def` inside a function with
     `*args` is refused.
   - R077 changes no message: `f(*xs)` of a nested `def` is refused today. The
     text of a method, `C.m`, stays.
   - R090 keeps the order of the candidates.
   - R234 comes before R220. A Protocol arm drops the error of a copy that did
     not lower, and leaves the function reserved, without code. With R220 alone,
     a program that runs today could end in the panic. `make test` runs with
     the check of R220 before its commit.
   - R213 is a commit for each file.
9. Reps and conversions: R049, R069, R083, R084, R085, R226, R238, R246, R248.
   - R069 comes after R079, which rewrites `as_seen`. Two of the places use
     `widen` and skip `as_seen`, so the bytes of a program with a NamedTuple may
     change.
   - R083: no new enum. `has_hash` and the last arm of `hash_value` list the
     reps.
   - R084 refuses no program that runs: a Protocol and the other structural
     types are refused before the test. The test of `object` stays.
   - R085 and R238 rename the same functions, in one commit, with the names of
     R238.
   - R226: only `in_uniform`. The bytes are the same.
10. Calls, operands and the copies of the prelude: R004, R044, R045, R056, R059,
    R060, R061, R062, R063, R074, R075, R239, R241, R245.
    - R004 with R074, on the same functions. `bound_param` has the rule of
      CPython, so the branch that asks the checker, and the `bool` that chooses
      it, go away if the bytes stay. The enum of the finding is for the case
      that they do not. They stay: `keyword_only_fields` finds the keyword-only
      fields of a dataclass, which only the checker gave, in the statements of
      its classes.
    - R044: the move to `split.rs` is a commit of its own.
    - R045: `pow(x, y)` takes the path of `x ** y`. `pow(2, x)` with `x` of
      `bool | float` is refused today and `2 ** x` runs, so it has a test.
    - R056: R073 does the part of `push_arg`. Left is the fill of the defaults,
      in one function.
    - R060: no enum. All the functions of `math` of CPython 3.13 are handled, so
      the list of names and its refusal go away, if the checker rejects any
      other name.
    - R061: `OperatorIntrinsic::of` ends with an `unreachable!` that names the
      intrinsic, in place of an `Option`.
    - R062 changes behavior, so it has a test: `str.join('-', ['a', 'b'])` is
      refused today.
    - R063: the prelude already tests a uniform value with `isinstance`, so try
      it in place of `kind_of(x) == 4`, and measure the size. Constants with
      names are the other way. It works for `str` alone: `isinstance(x, int)`
      of an `object` is refused, since a member of an `IntEnum` is one. The
      other tests are `is_int` and `is_bool` of `int.py`.
    - R241 changes the bytes only where a conversion was missing.
11. Special methods and protocols: R066, R068, R070, R223, R257, R258.
    - R066 may turn a trap into a refusal, so all the tests run on it.
    - R257 waits for decision R257, and comes before R258.
    - R258: the copies keep one arm, with a text that names the operation and
      the types. An arm for each class would make each operation of a Protocol
      larger. `lower/` gives only `Unsupported`, so no other error is dropped.
      The program finds the name of the type when it runs, so the one arm at
      the end of the function names it, and the arm of a function goes there
      too. Each caller gives the name of its operation.
12. Containers and iteration: R040, R050, R080, R081, R082, R098, R099, R100,
    R249.
    - R050 is closed by the first commit of step 2. This step only checks it.
    - Three change behavior, so they have tests. These programs are refused
      today and run in CPython: `for k, *v in d.items()` (R040),
      `(a, b) = c = x` with `x` of `list[int] | tuple[int, int]` (R080), and
      `list(map(str, C))` of an Enum `C` (R249).
    - R080: R079 does the part of `items_only`.
13. Exceptions and format: R088, R113, R244.
    - R088 changes behavior, so it has tests: `assert x, 1` is refused today,
      and `raise AssertionError(1)` runs. The message runs only when the test
      is false.
    - R113: the format of a field is read when the loop lowers the field, so the
      errors keep their order.
14. R262, the list of the messages of refusal without a test. It comes after
    R256, R257 and R258, which change the texts. A rough search on 2026-12-26
    found 215 of 441 messages in no test. A message with a `{}` is compared by
    its fixed parts.

Wave B landed on 2026-12-27, in b3b2913c, with the changes of `/code-review` and
`/simplify`. The corpus went from 1466443 to 1469323 bytes.

### Wave C, the low findings of the rest

15. The IR: R146, R152, R153, R225, R228.
    - R225: `MinMax` and `Boxed` change as proposed. `Compare` keeps its form
      and gets a constructor, `Expr::compare(left, op, right)`, for the about 30
      places that build a pair. R048 of step 5 is another function, since it
      coerces the operands.
    - R228, in two commits: the comments first. Then the tests of null of an
      object go away, which gives fewer bytes. A null that still got there would
      be a raw trap of V8, so the tests of commit 973a49c6 run on it first.
      An assertion in each place found no null in the 2094 tests of the
      compiler. A field without a value of an object is null now, with no object
      of its own to mark it.
16. The representations of the emitter: R025, R116, R118, R119, R121, R122,
    R123, R124, R125, R126, R127, R215, R251.
    - R215 moves code, so it comes after R123, R125, R126 and R127, which
      shorten what it moves.
    - R025: the limits get names in Rust. The prelude reads them from one place
      only if the size of a program and the time of `list.append` stay.
    - R116 may give other bytes, and R119 gives fewer.
    - R121: only where the conversion emits nothing today. No local is added for
      a form of `int` that does not exist.
    - R122 changes behavior, so it has tests: an Enum whose `__init__` sets a
      field of `list[int]` or `str | None` is refused today and runs in CPython.
17. The rest of the emitter, the traps and the runner: R130, R131, R132, R136,
    R137, R138, R139, R140, R141, R142, R217, R255.
    - R131, and R136 if the order of its locals changes, give other bytes of the
      same size.
    - R140 refuses no program: `builtins.wasm` has no section of elements today.
    - R141: only the comment on `fd_read`, and the two results that
      `add_args_bytes` drops, which only a program with `sys.argv` pays for. No
      host gives the other errors.
    - R217 is the last one, and makes its list again from the code, after the
      moves of step 3 and of R215.
    - R255: plan 018 gave a traceback to a failed cast and to `unreachable`.
      Left are the other errors of WebAssembly, as a null reference, which deno
      prints on its own, and the raw line `wasm trap: ...` that the user sees
      when no traceback can be built. Decision R255 gives the exit code.
18. The tables of CPython: R149, R150, R151. R149 comes before R164, which
    changes rows of the same table.
19. The prelude: R016, R017, R018, R019, R020, R155, R156, R157, R160, R162,
    R164, R165, R166, R167. The ones on the engine of `re` and on the search of
    a container are measured in V8.
    - R016 puts the loop of a search behind a call: `x in xs` is measured, and
      the size of a program with it.
    - R019: no body that raises, since each copy of `Iter` would pay for it. A
      test reads the prelude and fails for a class that extends `Iter`, and that
      no other class extends, without a `next` below `Iter`. The same holds for
      `type_name`, but for `NextIter`, which a program never sees. All of them
      pass today.
    - R164: `cpython/enums.rs` names `EnumType.flag_new`, `EnumType.missing` and
      `EnumType.not_int`, so its rows change too. The size is measured on a
      program with a Flag and on one with a plain Enum.
20. `compiler/builtins` and `compiler/library`: R104, R107, R108, R192, R194,
    R195, R196, R197, R198, R267.
    - R104: the stub keeps the assignment that it does not read, and gives the
      error only when a type names it. The other forms wait for a module that
      needs them.
    - R195 has a bug in it, fixed first: `math.fma(nan, -nan, 1.0)` gives a nan
      with the sign of `x`, and CPython the one of `y`. The order is `y`, `x`,
      `z`, not the first nan of the three. The other functions tried give the
      sign of CPython, so for them it is a refactor.
    - R194 and R196 change the bytes of the builtins.
21. The engine: R169, R170, R173, R174, R175, R176, R177, R178, R184, R185,
    R188, R191.
    - R174 is a move and comes first, then R178 and R169, on the same code.
    - R169: a name that a function declares `global` or `nonlocal` is no local
      variable, so `global X` and `X = 2` stop being refused. A name of `:=` or
      of a `case` waits for decision R169.
    - R173 and R175 change ids and messages, and refuse no program that runs. A
      bare `dict` or `tuple` becomes `missing-type-parameter`, as a bare `list`
      is, and is no longer lost beside one. The message for a file beside the
      program with the name of a module, as `copy.py`, speaks of "the
      interpreter" today.
22. The CLI, the tests and the docs: R186, R189, R190, R264, R265, R266, R268,
    R269, R270.
    - R186 changes a message: a refusal in a doctest gets its path, line and
      column.
    - R264: checked on 2026-12-26 with the binary. The lines of `PENDING.md` on
      `print(f(p=lambda ...) if c else '')` and on `note_type` go away. Of a
      union of tuples only the order is left, which the checker refuses. The
      `isinstance` with a `type[T]` without a bound is still refused. The line
      numbers of the finding are of an older file.
    - R265 comes before R266, and both before the moves of R268.
    - R269: a test moves only if the engine alone gives its diagnostic. The
      tests of `cli.rs` that the comparison with wasm needs stay.
      What was done: 93 tests are in `engine/tests/levels.rs`, over
      `check_source`, and look at the text that the binary writes, which has
      the id, the message and the notes. One refusal of each level stays in
      `cli.rs` for that comparison, and so do the tests that look at the
      output of a program.

Each wave ends with `make check`, `make test`, `make coverage`, `/code-review
medium` and `/simplify`, with the size of the corpus before and after. Wave C
also runs `make check-interpreter` and `make test-interpreter`, since it changes
the engine. The plan is done when `plans/review-findings.md` has at most the
three findings that wait for the user; without them the file is deleted.

Wave C landed on 2026-12-27, in 4dae04df. `/code-review` found one bug, fixed: a
search in a list did not see the items that an `__eq__` appends. `/simplify`
gave 12 commits. The corpus went from 1469323 to 1464752 bytes. The runs of the
end serve for waves B and C: all pass, after the test of a refusal in a doctest
named its backend, and the tests cover 96.08% of the lines.

## Options

### How to cut the work

- One plan for each front of the review, as plan 017 proposed. Each file of
  `lower/` would be opened in up to six fronts, and the first front, the
  interfaces, has only low findings.
- One plan, the high and medium findings first and the low ones by the code
  that they touch (chosen by the user).
- Only the high and medium ones. The low ones age with each move, and many are
  a few lines in a file that is open anyway.

### The moves before or after the types

- The types first: the diffs are read in the files of today, and then all of it
  moves.
- The moves first, but for R232 (chosen). A move is checked by the bytes and by
  the tests, and the changes of types are then read in small files.

### The form of `Context`

- One `RefCell<Context>`. A `borrow_mut` of the scope would stop the reads of
  the unit and of the types, and the panic comes only when the program runs.
- A struct of cells that is swapped whole (chosen). The uses change only from
  `self.scope` to `self.context.scope`, and no new borrow can fail.
- An argument passed to each function. It changes the signature of nearly every
  method of `lower/`.

## Out of scope

- R022, R171 and R172.
- The lines of `PENDING.md` that are not findings of the review.
- The modules of the standard library: `bisect` waits for the end of this plan.

## Refused

- R006: it gives the wrong result to no program, and the function that it
  removes has about 24 lines and one caller. The proposal changes `Sig`, `Scope`
  and the declaration, and says itself to wait for a change of `super()`.
- R007: the seven stores are one line each, and none is missing. To reserve
  first changes the numbers of the functions and needs a new type for the body.
- R018: `sequence.py` has the `isinstance` since R014. In `range.py`, `index`
  has a copy for a member of an `IntEnum`, where the compiler does not support
  `isinstance(x, int)`, and its message needs the `bool` apart from the `int`.
- R106: the two functions share two tests. An enum, its function and two matches
  are longer, and the texts differ on purpose.
- R145: closed by plan 018, in commit 013e4c73.
- R155: a step `_FAIL` for the failure of an arm makes the lexer of `measure_re`
  3 to 5% slower in V8, with a turn of the loop of its own (953 and 1000 ms) or
  with the arm of `_EXIT` (978 and 1006 ms). No arm is wrong today.
- R187: the two structs are the boundary of two crates, the copy is about 15
  lines, and the compiler reports a forgotten field.
- R193: the one caller, in `format.py`, gives a fixed mode of the three. The
  check would add code to each program that formats a `float`.
- R196: the `floor` of the `libm` crate adds 108 bytes to a program with `//`,
  since it works on the bits of the float. The comment of the one here says it.
- R214: it only moves four constants and `needs_flag`. `exc.rs` still imports
  `StrRepr`, so the cycle stays, and R127 and R134 change what it would move.

## Decisions of the user

- R256: the text of a refusal, which the program that is refused shows. Today
  `app(int, "3")`, where `f` is a `type[int]`, gives `does not support a call of
  a value of this type`. Options: the type after the text, as `a call of a value
  of this type: type[int]`, cut when it is long; the type in place of "this
  type"; or no change. Suggestion: the type after the text. The fixed part
  stays, so the lists of plans 014 and 016 and a search still find it.
  Decided on 2026-12-27: the type after the text, cut after 80 characters. It
  is the type of a node of the program, as the checker writes it. Where only a
  rep says what is wrong, as an argument that a function of the prelude does
  not take, and in the code of the prelude, the text stays alone.
- R257: the text of a limit that stops a program. Today some are only the name
  of a thing, as `spython: the hash of a re.Pattern`, while a refusal says `the
  wasmgc backend does not support ...`. Options: the same start for the limits
  that are a name, which adds those bytes to the modules that have them, or
  leave them. Suggestion: the same start. The limits that are sentences, as `...
  does not fit in an int`, stay.
  Decided on 2026-12-27: the same start. The texts of an error of the compiler
  itself, as `an internal error in the engine of the regular expressions`, stay
  too.
- R169: should the rule of lower case names in a function also cover `(Y := x)`
  and `case (Ab, b)`? The first runs today and gives the result of CPython, and
  the finding would refuse it. The wasmgc backend has no `match` yet, so the
  second runs only on the interpreter. Options: refuse them, as `Y = x` is, or
  leave them. Suggestion: leave them, and only correct `global` and `nonlocal`.
  Closed on 2026-12-27: they stay. The user chose that the lints of style of
  level 5 become warnings (plan 020), so the rule does not grow.
- R255: the exit code when the compiler itself is wrong, as a module that is
  not valid. Today it is 1, the code of an error of the program, while a panic
  of the CLI gives 101. Options: 1 or 101. Suggestion: 101, with the text that a
  panic already has.
  Decided on 2026-12-27: 101, through the hook of the panics that the CLI
  already has. The release build aborts on a panic, so the hook of the CLI ends
  the program itself, with the same code in each build.

## What landed

The 22 steps, in the three waves above. Of the 179 findings, 176 are closed and
R018, R155 and R196 went to "Refused" when their code was read again. R169 is
closed as "Decisions of the user" says.

The user settled two of the three findings out of scope on 2026-12-27: R022 is
fixed, in the commit that takes it out of `plans/review-findings.md`, and R171
is in plan 020. R172 waits for the user and keeps that file.

While plan 020 was checked, a bug came up that is not of the review: `a == t`
with `a: int` and `t: bool` gave `a` the type `bool`. The fork of ruff corrects
it, and commit 3d3c069a takes it.
