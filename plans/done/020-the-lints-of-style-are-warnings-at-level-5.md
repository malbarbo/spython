# 020: The lints of style are warnings at level 5

Status: done on 2026-12-28, from f62e522b to a56410af. Reviewed on 2026-12-27 by
a subagent, which ran more than 100 programs without the lints against CPython,
and checked the table, the places that report or show a diagnostic, and the
tests and docs that change. It found the two bugs below, the warning that shows
twice, and decisions 2 and 3. The user took the three decisions, and approved
the start on 2026-12-27.

## Goal

Level 5 is the whole language and the default of the CLI, and the compiler is of
general use. Today each lint of spython is an error, so a program that CPython
runs, and that the compiler takes, does not run because of a name such as `Y` in
a function. At level 5 the lints that are only of style become warnings: the
message shows and the program runs. At the levels 0 to 4 these lints stay errors,
and a comparison takes only two values of the same type, which is new.

The user decided it on 2026-12-27. It reopens decision 2 of plan 014, which kept
the lints of level 5 for the code of a user. The library of CPython already has
no lint of style.

Plan 019, which changed the same files, is done.

## The lints

A lint is of style when the program without the change that it asks for gives
the result of CPython, and no part of the compiler or of the checker needs it.
The lints of the left column run at every level today.

| Warning at level 5 | Error at each level where it runs |
|---|---|
| `invalid-function-name` | `missing-parameter-annotation`, `missing-return-annotation`, `missing-attribute-annotation` |
| `invalid-class-name` | `missing-type-parameter`, `dynamic-type`, `unchecked-code` |
| `invalid-argument-name` | `unavailable-module`, `shadowed-module` |
| `non-lowercase-variable-in-function` | `unsupported-sys-member`, `deep-expression` |
| `non-uppercase-enum-member` | `reserved-name`, `ignore-comment` |
| `invalid-first-argument-name-for-method` | `is-comparison`, whose result depends on the implementation |
| `none-comparison`, `true-false-comparison` | `float-exponent`, which guards a complex result |
| `not-in-test`, `not-is-test` | the seven `doctest-*` lints, for examples that would not run as written |
| `needless-bool` | the errors of ty |
| `f-string-missing-placeholders` | |
| `unnecessary-pass` | |

The other lints do not run at level 5: each `forbidden-*`,
`non-boolean-condition`, `bool-in-arithmetic`, `int-as-float`, `bool-as-number`,
`chained-comparison`, `bare-expression`, `unused-variable` and
`redefined-function-or-class`.

## What the compiler does without the lints

The review ran more than 100 small programs without the lints, and compared them
with CPython 3.13.5. The checker skips every file under a directory
`_spython_lib/spython/` (`is_lib_path` in `engine/src/spython_lib.rs`), and the
compiler still takes it, so no build was needed.

Two programs that the lints refused gave a wrong result, and both bugs are
fixed (step 1):

- `a == True` with `a: int`. ty narrows `a` to `Literal[True]`, and the compiler
  then reads the `int` as a `bool`: `if a == True: print(a, a + 1)` prints
  `False 1` for 1, where CPython prints `1 2`. `while a == True: a = a + 1` does
  not end. `a == False` prints `False` for 0. The lint hides only a part of the
  bug: `a == t` with `t: bool` passes the check at levels 4 and 5 today and
  prints the same wrong values.
- A member `mro` of an `Enum`, an `IntEnum`, a `StrEnum` or a `Flag`. CPython
  raises `ValueError` at the class, and the compiler runs the program.
  `enum_members` in `compiler/src/lower/class/enum_members.rs` refuses only the
  names that start with `_`.

These gave the result of CPython: `== None` and `!= None` with an `__eq__` or an
`__ne__` of the program and with values of the builtins; `not x in y` and
`not x is y`; a first parameter with another name, in a method, a property, a
special method, a dataclass and a `classmethod`; an f-string without a place,
also as a default, a key and in the place of a docstring; `pass` anywhere;
members in lower case, also `name`, `value` and the methods of `str` and `int`;
a class with the name of a builtin, such as `list` or `property`; and a
parameter or a variable with the name of a class.

The compiler refuses these with a message, and they stay so: `==` of a `str` and
a `bool`, an f-string as the value of a member, a member that starts with `_`,
`_value_: int` in an `Enum`, and a function inside a `classmethod` that captures
its first parameter when the name is `self`.

## Steps

1. Correct the two bugs, each in a commit of its own that starts with a failing
   test. The one of `a == t` needs no lint off, so it did not wait for this
   plan: the correction is in the fork of ruff, on 2026-12-27. A test of `mro`
   needs `compile_file_with` of `compiler/tests/run/main.rs`, which lets lints
   through, until step 2. `mro` is refused with a message.
2. A function of the lint and the level gives the severity, and
   `make_lint_diagnostic` takes the level, so no place that reports a lint
   decides alone. Its callers are `Checker::push` and `check_unused_variables`
   in `checker.rs`, `problem_diagnostic` in `doctests.rs` and `deep_expressions`
   in `depth.rs`; the last two have no level today. A test of the engine goes
   over each lint of the left column at levels 4 and 5. The groups of programs
   above become tests of the compiler.
3. A warning shows on the standard error of `run`, `test` and `check`, and does
   not change the exit code. `Checked::show` does it today for the warnings of
   ty. One thing is wrong there: `spython test a.py helper.py`, where `a.py`
   imports `helper`, shows each warning of `helper.py` twice, because each file
   of the command is checked with its imports. `test` shows a warning once for
   each place. Tests in `cli/tests/cli.rs` cover the three commands, the exit
   code and this case.
4. The user guide has no text on these lints today. `cli.md` and `web.md`, in
   `docs/en/` and `docs/pt-br/`, get a section that lists them and says that
   they are warnings at level 5. The docs of each lint of the left column in
   `lints.rs` say it too.

5. A lint for the levels 0 to 4, `comparison-of-two-types`, refuses `==`, `!=`,
   `<`, `<=`, `>` and `>=` between values of two types, and `in` and `not in`
   between a value and items of another type. Today level 4 takes `int == str`,
   `int == float`, `int < bool` and `list[int] == tuple[int, ...]`. The message
   names the two types, and comes in place of `true-false-comparison` when the
   other side is no `bool`.
    - An `int` and a `float` are two types, so `x == 0` with `x: float` is an
      error, and `x == 0.0` is the way to write it.
    - A side with a union, such as `int | None`, compares with a value of one of
      its types. Two classes compare when one is a base of the other.
    - Before the lint lands, a run over `cli/tests/inputs` and the corpus at
      their levels counts the programs that it refuses, and the count goes to
      the user.
      It ran on 2026-12-27 on 129 files at level 4, and refuses one,
      `aprovados.py` of the corpus, for `aluno.media >= 6` with a `float`. The
      user took it on 2026-12-28.
    - The lint compares the items of a list, a set, a tuple, a dict and a
      generic class too, so a `list[int]` and a `list[float]` are of two types,
      and so are two tuples of different lengths.
    - A `None` that the program writes is left to `none-comparison`. A protocol,
      a class of `typing` and `object` compare with any value.
    - `in` looks at the items of the builtins, and any other container takes
      every value.
    - A variable, an attribute or an item compares by the type that ty gives
      where it is read, which the last assignment narrows, and by the declared
      type. A power of two `int`s compares as an `int` and as a `float`.
    - ty reads `int | float` as `float`, so a parameter with that annotation
      does not compare with an `int`. The guide says so.
    - A `dict_keys` or a `dict_items` compares with a set of the same items, and
      a class that a call makes, whose bases are not known, with any instance.
    - `needless-bool` and `true-false-comparison` report only a `bool`, and
      `needless-bool` with another type leaves the program to
      `non-boolean-condition` at the levels that have it.

6. `non-lowercase-variable-in-function` does not look at a variable that an
   example of a doctest assigns, at every level. A function that an example
   defines is still a function, so the lint looks at its variables.

## What does not change

- `remap_diagnostics` keeps the severity of a diagnostic of a doctest, and drops
  the ones in the copy of the module, so a file and its doctests do not repeat a
  warning.
- `drop_dynamic_types_beside_errors` looks only at errors. A lint of style no
  longer hides a `dynamic-type` at level 5, which is right, since it does not
  cause one.
- `type_errors_text` counts only the errors, and shows the warnings beside them.
- The page shows the warnings, by `Checked::show` in `wasm/src/lib.rs`.

## Tests that change

- `level5_still_flags_invalid_names` in `engine/tests/levels.rs` expects an
  error at level 5. It is the only one there; the others of the left column run
  at levels 0 to 4.
- `the_tests_of_cpython_pass` in `compiler/tests/run/library.rs` no longer lets
  `invalid-class-name` and `invalid-function-name` through.
- The tests in `checker.rs` compare only the names of the lints, and stay.
- No snapshot changes: none has a lint of the left column, and the files of
  `cli/tests/inputs` run at level 4. No expected refusal of the probes or of the
  corpus has one either.

## Options

- Warnings at level 5 (chosen by the user).
- The lints of style off at level 5. The user loses an advice that costs
  nothing.
- Errors, as today. Each lint refuses valid programs.

## Decisions of the user

1. R171 of the review: `needless-bool` and
   `true-false-comparison` give an advice that changes the program when the
   value is not a `bool`. Decided on 2026-12-27: at the levels 0 to 4 a value is
   compared only with one of its own type, so `n == True` with `n: int` stays an
   error, with a message that names the two types (step 5). At level 5 the two
   lints report only a value of the type `bool`.
2. A variable of a doctest. `>>> Y = 1` gives
   `non-lowercase-variable-in-function`, because the check puts the examples in
   a function, but CPython runs them as code of a module, where the lint says
   nothing. Decided on 2026-12-27: no lint there, at every level (step 6).
3. A way to turn a warning off. There is none: `ignore-comment` refuses the
   comments, and the CLI has no option. A program shows its warnings at each
   run. Decided on 2026-12-27: none in this plan.
4. The REPL drops the warnings of an input without errors
   (`type_check_repl_input`), so at level 5 these lints would say nothing there.
   Suggestion: leave it so while the interpreter is off, with a line in
   `PENDING.md`.

## What landed

The six steps. The lints of style are warnings at level 5 and errors at the
levels 0 to 4, `spython test` shows each one once, and the guide lists them in
both languages. `comparison-of-two-types` runs at the levels 0 to 4, and the
variables of a doctest take any name.

`/code-review medium` found five comparisons that the new lint refused and that
are right, and all are fixed: a variable whose last value narrows its type, a
value of `type` with a class, the keys of a `dict` with a set, a power of two
ints, and a named tuple that a call makes. An `int | float` stays, as step 5
says. `/simplify` gave four commits.

The corpus has 80 programs before and after. `aprovados.py` left it, and
`nova_posicao.py`, whose doctests assign variables in upper case, came in. The
other 79 give the same bytes. In all it went from 1464752 to 1465300 bytes, both
measured in a directory of the same length, since a module has the path of its
source. `make check`, `make test`, `make coverage` (95.99% of the lines) and
`make test-interpreter` passed.

Left in `PENDING.md`: the warnings that the REPL drops, and the queries of the
fork of ruff that would make `same_type.rs` shorter.
