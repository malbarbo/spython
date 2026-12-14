# Plan: the findings on the way, and V8 in place of wasmtime

Status: done, on 2026-12-14, from 04a151de to 6faf2f89, with waves 5 to 7
left out.

Reviewed: a subagent checked wave 1 against the code and ran a
probe of V8 in the deno of the flake: it completed "What runs today"
with the helpers and tests the draft missed, put the facts of V8 into
wave 1, made the compiler export the runner and its flags, kept the
reader of wasmtime in `trap.rs` until the CLI moves so each commit
passes, gave the CLI its deno flags and `DENO_DIR`, and rewrote open
decision 1 on what V8 does with a full heap. A second subagent ran each
finding of waves 2 to 7 with the built binary, on deno, and against
CPython and upstream ty: 7 findings no longer happen (F4, F5, F6, F8,
F10, F16, F20) and leave with one commit, F12, F9 and F14 changed, F26
was split between the engine and the checker, F4 left wave 7, the
overlap with slice 7 was settled, wave 2 got a way to find slow tests
on the stable toolchain, F21 turned out to be the design of ty, and
open decisions 2 to 7 were added.

The section "Found on the way, not fixed" of `PENDING.md` has 29 items,
written down one at a time over slice 7 and the port of pygments; the
labels F1 to F32 are this plan's. This
plan groups them into waves, and orders the waves. The user decided on
2026-12-13 that wasmtime goes away: the tests of the compiler and the
CLI run a compiled module in deno, on V8, the engine of the browser,
which is the target. So the first wave is that change, and three
findings that are about wasmtime close with it.

Each wave ends as the rules say: `make check`, `make test`, `make
coverage`, then `/code-review medium` and `/simplify` over the commits
of the wave, with their findings fixed in commits of their own. A fix of
a bug starts with a test that fails, seen failing. No step of this plan
runs wasmtime, to measure or to compare.

## What runs today

- `compiler/tests/run/main.rs` runs each module twice: `wasmtime_command`
  runs it in the `wasmtime` on the `PATH` (or `WASMTIME`), with
  `collector=drc`, `opt-level=0`, a stack of 8 MiB and a backtrace of 2000
  frames, and `deno_command` runs it in `compiler/tests/wasi.ts`.
  `run_module_with` asserts that both give the same output, and only the
  output of wasmtime goes through `trap.rs`. `fails_to_write`,
  `writes_as_cpython` and `merges_as` call `wasmtime_command` and
  `deno_command` side by side. Some tests run wasmtime through
  `wasmtime(name, module, heap)`: `doctests.rs` (3 calls), `corpus.rs`
  (2), `recursion.rs` (1), `system_exit.rs` (1) and `runs_out_of_memory`
  in `main.rs`, which sets a GC heap of 32 MiB for the 7 tests of
  `memory.rs` that call it. `wasmtime_command` is also what writes the
  module to disk: `deno(name)` runs the file that it left, and the three
  doctests assert "deno and wasmtime" on it. `system_exit.rs` asserts
  that wasmtime refuses an exit code from 126 on, the divergence that
  plan 009 kept to wasmtime. A test in
  `compiler/src/emit/module/builtins.rs` runs wasmtime, through
  `WASMTIME`, and deno, through the path of `tests/wasi.ts`.
- `deno_command_of` runs `deno run --quiet --allow-read
  --allow-env=WASI_TIMES` with the runner, the module and `argv0`;
  `pygments.rs` and `measure.rs` call it too, and `measure.rs` passes
  its V8 flags in `DENO_V8_FLAGS`. `make check` formats, lints and
  checks `compiler/tests/*.ts` by that path.
- `cli/src/wasmgc.rs` `execute`, for a run and for the doctests, runs
  the module in the `wasmtime` on the `PATH`, with the same flags, the
  standard input and output inherited and the standard error piped, and
  turns its error into a traceback. `cli/tests/cli.rs` has the tests of
  `--backend=wasmgc`, among them a memory error of `'ab' *
  600_000_000`. The CLI crate depends on `compiler` by path.
- `compiler/src/trap.rs` reads the error of wasmtime: `memory_error` for
  "GC heap out of memory" and "allocation size too large",
  `recursion_error` for "call stack exhausted", and the offsets of the
  backtrace, as `0x70e` in `1: 0x70e - <unknown>!<wasm function 26>`,
  which `map.sites` turns into the frames of a CPython traceback.
- `wasi.ts` translates no trap: a recursion that fills the stack under
  deno ends with the uncaught `RangeError` of V8.
- `flake.nix` has `wasmtime`. CI installs it with
  `bytecodealliance/actions/wasmtime/setup@v1` in the job of the compiler
  and in the job of the WASM, for `--backend=wasmgc`. The test matrix of
  Linux, Windows and macOS skips `the_wasmgc_backend` tests, with a
  comment that they need wasmtime; it has no deno.
- Comments name wasmtime: the doc comment of `backend_arg` in
  `cli/src/main.rs`, `cli/src/wasmgc.rs`, `cli/tests/cli.rs`,
  `compiler/src/cpython/mod.rs` (the errors of WASI that `fd_write` can
  give), `compiler/src/emit/runtime/exc.rs`, `compiler/src/emit/mod.rs`,
  `compiler/src/trap.rs`, `wasi.ts`, the tests of `print.rs`,
  `probes.rs`, `corpus.rs` and `doctests.rs`, the doc comments of the
  helpers in `main.rs`, three comments of `.github/workflows/ci.yaml`,
  and the item F1 of `PENDING.md`. `AGENTS.md`, the README, `docs/` and
  the release workflow do not name it.

## The waves

### Wave 1: V8 in place of wasmtime

The findings it closes:

- (F17) A recursion that fills the stack becomes `RecursionError` under
  wasmtime only; deno and the browser do not translate the trap.
- (F18) The CLI runs wasmtime with `drc`, which never frees a cycle.
  V8 has a tracing collector, which frees cycles. The item and its "way
  back" (reduce the program that `copying` breaks, report it) go away.
- (F1) The flaky fuzz test of `re` timed out in wasmtime. It is measured
  again under deno; if it still runs near its limit, it moves to wave 2.

What V8 gives was measured with the deno of the flake (2.9.8, V8
15.0), on a module written by hand in the text format, built with the
`wasm-as` of binaryen, and run by a script like `wasi.ts`:

- A recursion that fills the stack throws a `RangeError` ("Maximum call
  stack size exceeded"), which JavaScript catches. Its `stack` has a
  line per wasm frame, as `at <anonymous>
  (wasm://wasm/3f25e2ca:wasm-function[0]:0x45)`, where the offset is in
  the bytes of the module, as in the backtrace of wasmtime. It keeps 10
  frames unless `Error.stackTraceLimit` asks for more; with `Infinity`
  it kept all of them, 142415 frames of a small function.
- The default stack holds 18511 frames of that function, and
  `--stack-size=7800` (in KiB) 142415. Both `--v8-flags=` and
  `DENO_V8_FLAGS` pass it. A `--stack-size` larger than the stack of the
  main thread does not throw: deno ends with "thread 'main' has
  overflowed its stack" and exit 134. On Linux that stack is `ulimit
  -s`: under 8 MiB, 8100 KiB still threw the `RangeError` and 16000 KiB
  aborted. The stack of the main thread on Windows and macOS was not
  measured.
- `array.new` of 536870911 items of one byte works, and of 1073741823
  throws a `RuntimeError` ("requested new array is too large"), which
  JavaScript catches, with the offsets in its `stack`.
- A heap that fills, with `--max-heap-size=64` or
  `--max-old-space-size=64` (in MiB), is not an exception: V8 writes
  "Fatal JavaScript out of memory: Reached heap limit", after a list of
  the last collections and before a native backtrace, and deno ends
  with exit 133. Nothing in the runner can catch it, so the `MemoryError`
  of a full heap is open decision 1.

The steps:

1. A probe with the compiler, before any change, run through `wasi.ts`
   with `Error.stackTraceLimit = Infinity`: the stack size, under the
   8 MiB of a default Linux, at which a recursion of 1000 frames of the
   usual size still runs and the recursion of 900 parameters of
   `recursion.rs` fills the stack before the limit; what `'ab' *
   600_000_000` (the test of the CLI) and each test of `memory.rs` give
   without a heap limit, an array too large or a full heap; the time
   of the fuzz test of `re` under deno; and the time a run of a small
   program loses when `DENO_DIR` is empty, as step 6 has it. The numbers
   go into this plan.
2. `wasi.ts` moves to `compiler/runner/wasi.ts`, out of `tests/`, since
   the CLI needs it. The compiler exports it, and the V8 flags of step 1,
   as constants, so the tests and the CLI run the same runner with the
   same flags and the CLI does not name a path inside another crate.
   `deno_command_of`, the test of `emit/module/builtins.rs`, `measure.rs`
   and the paths of `make check` follow it. `deno_command_of` passes the
   V8 flags with `--v8-flags=`, before the runner, since an argument
   after it goes to the program.
3. The runner sets `Error.stackTraceLimit = Infinity`, and catches the
   `RangeError` of a full stack and the `RuntimeError` of an array too
   large. It writes, after what the program wrote, one line that names
   the trap and the offsets of the wasm frames, in a form of its own,
   and exits with 1. Any other error it throws again, as today. The
   runner stays the one place that knows the text of V8.
4. `trap.rs` gets a reader of the line of the runner, beside the reader
   of wasmtime, with its tests. `memory_error` and `recursion_error`
   keep their result. The reader of wasmtime stays until step 6, so
   each commit passes its tests.
5. The tests of the compiler run deno only. A deno helper writes the
   module, runs it, and turns the line of the runner into a traceback,
   as `wasmtime_output` does now. `wasmtime`, `wasmtime_command` and
   `wasmtime_output` go; `run_module_with`, `fails_to_write`,
   `writes_as_cpython`, `merges_as`, the doctests, the corpus,
   `recursion.rs` and `system_exit.rs` call the deno helper. The
   assertions that deno and wasmtime agree go, and so does the one that
   wasmtime refuses an exit code from 126 on: the comparison of that
   test with CPython stays. `runs_out_of_memory` follows open decision
   1. The test in `emit/module/builtins.rs` runs deno only. The count of
   tests that ran stays the same, unless decision 1 drops some.
6. The CLI runs deno. `execute` writes the module and the runner to a
   temporary directory and runs `deno run --quiet --no-prompt
   --no-config --allow-read=<dir> --allow-env=WASI_TIMES
   --v8-flags=<flags> <runner> <module> <argv0> <args>`, with `DENO_DIR`
   set to that directory. `--no-prompt` keeps deno from asking for a
   permission on a terminal; `--allow-env` is there because the runner
   reads `WASI_TIMES` at its start, and deno refuses the read without
   it; `DENO_DIR` keeps out of the cache of the user the copy of the
   runner that deno transpiles, which it would keep once per temporary
   path. The standard input and output stay inherited, and the standard
   error piped, as now. The error "cannot run wasmtime" becomes "cannot
   run deno". `cli/tests/cli.rs` keeps its tests, with the one of the
   memory error as step 1 found. The reader of wasmtime in `trap.rs`
   goes. The test matrix of CI, which skips `the_wasmgc_backend` because
   it needs wasmtime, gets `denoland/setup-deno` and runs those tests, so
   the stack size is checked on Windows and macOS, where it was not
   measured.
7. wasmtime leaves `flake.nix`, CI (the two `setup` steps) and the
   comments that name it. `PENDING.md` loses F17, F18 and F1.

What step 1 found, on 2026-12-14, with the modules that the tests of
`recursion.rs`, `memory.rs` and `re_module.rs` write, in the deno of the
flake on a machine of 28 cores with `ulimit -s` of 8 MiB:

- The default stack of V8, 984 KiB, is enough, and the plan passes no
  stack flag, as in the browser, where no flag can be passed. Of every
  module whose test is about the recursion limit, `repr` or a limit,
  only the recursion of 900 parameters fills the stack: a `RangeError`
  after 49 wasm frames, whose first frame has the offset
  `wasm-function[0]:0x241f`. The others stop at the recursion limit of
  the compiler, as CPython does; `count(998)` runs. So the constants of
  step 2 hold the runner alone.
- `print(s * 1073741823)`, `a_list_too_long_for_an_int` and
  `a_list_repeated_in_place_beyond_an_int` raise the `MemoryError` of
  the compiler, which tests the size before it allocates, in deno as in
  wasmtime. The `MemoryError` of `a_memory_error_in_a_recursion` is a
  `RuntimeError` of V8, "requested new array is too large", with 30
  wasm frames, which step 3 catches.
- Without a heap flag, `'ab' * 100_000_000` and the two programs that
  double a `str` of 2 MB twice, in a call or in an f-string, run to the
  end, since the heap of V8 holds them, where wasmtime with a heap of 32
  MiB gave `MemoryError`;
  the dataclass that grows ran 79 s before V8 ended the process with
  exit 133. With `--max-heap-size=32`, `'ab' * 100_000_000` still runs to
  the end, in 570 ms, so the flag does not count the array of a `str`,
  and the other two end with exit 133 within a second. Open decision 1
  stays open: no flag gives the `MemoryError` of a full heap with its
  traceback.
- The fuzz test of `re` runs in 0.75 s under deno, against its limit of
  10 s, so F1 closes with step 7.
- A run of a small program takes 25 ms with an empty `DENO_DIR` and 22
  ms with the one of the user, so the cost of step 6's `DENO_DIR` is 3
  ms.

### Wave 2: the test commands

- (F1) The fuzz test of `re`, if wave 1 left it. It is not random from
  run to run: `fuzz_program.py` seeds `random.Random(23)` and writes 300
  patterns, so the test is slow, and it fails when the load pushes it
  over its limit of 10 s.
- (F30) `make test-rs` takes about 4 minutes, and the default test
  command should take under one.

The list of slow tests comes from a run made after wave 1, since the
engine changes the times. The toolchain of the flake is stable Rust
1.100.1, where libtest refuses `-Z unstable-options`; with
`RUSTC_BOOTSTRAP=1` in the environment of a test binary, `--report-time`
works (checked on a small test built with that rustc). So each binary
that `cargo test --workspace --no-run --message-format=json` names, read
as `scripts/coverage.sh` reads them, runs as `RUSTC_BOOTSTRAP=1 <binary>
-Z unstable-options --report-time`, and the time of each binary is noted
beside. The variable goes to the binaries, not to `cargo`, so nothing
is built again. A test over a second is a candidate, and the candidates
run again with `--test-threads=1`, to tell a slow test from one that
waited for a core. The corpus, the fuzz tests, the doctests of the
prelude and the CLI tests that run the wasmgc backend are the likely
ones.

A slow test gets `#[ignore = "slow: <why>"]`, so `make test-rs` leaves
it out with no new mechanism. `make test-images` already runs every
ignored test but the pygments one, the measures of `measure.rs` among
them, so it becomes `make test-slow`, and `make test` runs it as now.
The `Makefile` and `AGENTS.md` change the name, and `AGENTS.md` gets
the times of `make test-rs` and `make test-slow`, from a run; CI calls
neither target by name. The fuzz test of `re` gets a limit that holds
under load, or fewer patterns in the default run, and it runs alone
once after the change, to tell flaky from broken.

`make coverage` runs `make test-rs` instrumented (`scripts/coverage.sh`),
so a test that leaves `make test-rs` leaves the coverage too, as the
rules want. The wave runs `make coverage`; if it falls under 80%, a
faster test of the code that lost its cover is written, or the slow
test that covers it stays in the default command. The minimum does not
go down.

### Wave 3: the hygiene of the Rust code

- (F3) `/usr/lib/python3.13` is written 14 times in `compiler/src`: in
  the constants `INIT` and `PARSER` of `cpython/re.rs`, `ENUM` of
  `cpython/enums.rs`, `DATACLASSES` of `cpython/dataclasses.rs`, and
  `REPRLIB` and `COLLECTIONS` of `lower/class.rs`, and in 8 lines of
  frames written with `concat!` in `cpython/enums.rs` and
  `cpython/dataclasses.rs`. `debian_layout` in
  `compiler/tests/run/main.rs` builds it again from a `PYTHON_VERSION` of
  its own. A `const` cannot
  go into `concat!`, so the directory is a `macro_rules!` that gives the
  literal, used by the constants and the frames, and a public constant
  from it is what `debian_layout` reads, since the tests in
  `compiler/tests/` see only the public API.
- (F31) Counted in each `Cargo.toml`, 45 entries have no comment on them
  or on the line above: 10 in `cli`, 9 in `compiler`, 4 in
  `compiler/builtins`, 21 in `engine` and 1 in `wasm`. The count of 44
  leaves out the `rustpython` of wasm32 in `engine`, whose comment says
  which features it drops, not why the crate is there; the comment of
  the native section of `engine` speaks of the checker, not of `dirs`,
  `dunce` or `walkdir`. Each entry gets its comment, and the default
  features it does not use are turned off, as the rules say. A feature
  turned off is checked by `make check` and `make test-rs`.
- (F32) Three `#![allow]` cover a whole module: `clippy::unwrap_used` in
  `engine/build.rs`, `clippy::missing_safety_doc` in `wasm/src/lib.rs`,
  and `clippy::excessive_precision` in `compiler/builtins/src/gamma.rs`.
  Each moves to the items that need it, with the reason; a `# Safety`
  section where the lint asks for one. `wasm/` and `compiler/builtins/`
  are outside the default workspace, but `make check` runs clippy on
  both, so it checks the move.
- (F2) CI installs its tools with actions, not with the flake. The Linux
  jobs run in `nix develop` (the jobs of Windows and macOS cannot, and
  keep their actions). This one touches CI only; the exception in
  `AGENTS.md` changes with it.

### Wave 4: programs the compiler refuses

Seven findings no longer happen. Each program of the item ran with the
debug binary of the tree, the module run by `wasi.ts` in deno, and was
compared with CPython 3.13:

- (F4) `V() * True`, with `__mul__(self, n: int)`, runs and prints
  `True`, as CPython, at levels 4 and 5. The `bool-as-number` lint that
  refuses `f(True)` lives in the engine (`reject_number_in_place` in
  `engine/src/checker.rs`), not in the fork, and acts only under level
  4, where a class has no methods; so no level refuses one and accepts
  the other.
- (F5) `x.f()` with `x: A | B` runs
  (`a_method_of_a_union_calls_the_method_of_the_type_of_its_value` in
  `compiler/tests/run/union.rs`).
- (F6) `(n,) == (n,)`, `[n] == [n]` and `n in [n]` of a `nan` give
  `True`, since a `float` of the program is an object
  (`a_nan_in_a_dict_is_equal_to_itself` in `dict.rs`).
- (F8) `isinstance(x, tuple)` runs, for a tuple of any type
  (`isinstance_finds_a_tuple_of_any_type` in `isinstance.rs`).
- (F10) A module of the prelude has its globals, since 6fe441e6;
  `MAXREPEAT` of `re_constants.py` is one.
- (F16) A method of the program that returns `NotImplemented` runs (the
  `not_implemented_*` tests of `special.rs`). What stays refused, a
  `NotImplemented` outside the `return` of a method of an operator, is
  in "O que fica de fora" of plan 009.
- (F20) `f: dict[str | int, int] = {**d, 1: 2}` passes the check and
  prints what CPython prints, at levels 4 and 5.

The first commit of the wave drops their lines from `PENDING.md`, with a
test for F4 and F20, which have none: a test of the compiler of
`V() * True` against CPython, and a test of the checker that accepts the
display of F20.

The findings that stay:

- (F7) `[i for i in ()]` is refused with "a list of this type", because
  the checker gives it `list[Never]`. The compiler takes `list[Never]` as
  a list of any item, as an empty display.
- (F9) A `NamedTuple` whose fields have the reps of the wider tuple
  converts (`a_named_tuple_of_int_is_a_tuple_of_a_wider_type`). A field
  whose rep changes is refused, as `P(x: str, y: str)` where
  `tuple[str | None, str]` goes, and so is `tuple[int, ...]` from a
  `NamedTuple` (`a_named_tuple_as_a_wider_tuple_is_unsupported` in
  `named_tuple.rs`).
- (F27) `a, b = g()` of a generator, and `a, b = (x for x in xs)`, are
  refused with "an unpacking of a value of this type"; `program_items`
  in `lower/unpack.rs` is the place.
- (F15) `%` with an object of a class with `__getitem__` is refused with
  "% with an object that has __getitem__" (`lower/percent.rs`).
- (F26, the `yield`) `def h() -> Iterable[int]: yield 1`, and the same
  with `-> object`, fail the `dynamic-type` lint, because ty gives
  `Unknown` to the value of a `yield` in a function that does not
  declare a `Generator`. The lint is the engine's: `Stmt::Expr` in
  `engine/src/checker.rs` already skips the value of a `yield from`
  statement, and a `yield` statement drops its value the same way. The
  compiler then has to take a generator with a result of `Iterable[T]`
  or `object`; whether it does today is not known, since the lint stops
  the program first. This is the probe `iterable_ann`, which `probes.rs`
  lists as rejected for "slice 11", and the fix takes it out of the
  list.

None of the open items of slice 7 in `plans/009-slice-7-language.md`
covers these. Items 39, 40, 42, 45 and 28 to 31 are the generic class,
the class inside a function or a class, multiple inheritance,
`nonlocal` and `match`. Item 55 asks for a diagnostic of the checker for
each refusal of the compiler, so each fix here takes a refusal out of
what item 55 has to cover. Item 56 empties the list of the probes, and
F26 takes `iterable_ann` out of it.

### Wave 5: results that differ from CPython

- (F12) `c.xs += [1]` after a call that puts `None` in the narrowed
  field no longer raises the `AttributeError` of `extend`: since
  973a49c6 the program stops with "the field 'xs' changed after the test
  that narrowed its type", the limit of a place that becomes `None`
  after its test. A stop at run time is a refusal, which "match or
  refuse" allows, so the item closes in the first commit of wave 4,
  unless the user wants the `TypeError` of CPython (open decision 2).
- (F25) A string with an invalid escape, as `"\d"`, writes a
  `SyntaxWarning` in CPython, and the wasmgc backend writes nothing. The
  rustpython backend writes one, with the text of RustPython (`"\d" is
  an invalid escape sequence. Such sequences will not work in the
  future. ...`), not the one of CPython 3.13 (`invalid escape sequence
  '\d'`). Open decision 3.
- (F28) A traceback names the main file by the path the user typed, and
  CPython by the absolute path. The rustpython backend names it by the
  typed path too, so the two backends agree today, and the snapshots of
  `cli/tests/snapshots/` hold no path of the machine. Open decision 4.
- (F24) A file beside the program with the name of a module that
  `traceback`, `dataclasses` or `enum` imports, as `copy.py`, runs in
  CPython even when the program does not import it, and the compiler
  ignores it. The compiler never runs those modules; it writes their
  frames. Running the file would run code at a point where the program
  imports nothing, so matching is out; refusing it is open decision 5.

Each one is matched or refused: the compiler may refuse a program, but
what it runs gives the result of CPython. No open item of slice 7 covers
these; item 54, the file of each module in a traceback, is done.

### Wave 6: the limits of the prelude

These make the prelude harder to write, not a program of the student
wrong:

- (F13) A type variable of the prelude takes no `None`, and a function
  takes no parameter of the type `None`; `percent.py` has `step_none`
  and `percent_none` for it.
- (F14) A call in the prelude had to pass every argument. Since 0faaee0c
  a signature of the prelude gives a parameter with a literal default
  its own fill (`prelude_fills` in `lower/prelude.rs`), and `bound_call`
  passes the literal; `literal` takes `None`, a `bool`, a `str` and an
  `int` of 31 bits. A default that is not a literal still has to be
  passed. The calls that pass `None, None` by hand, as `find(s, sep,
  None, None)` in `str.py` and `find(s, "\n", start, len(s))` in
  `doctest.py`, are the test: without the extra arguments they show
  whether the item is down to a default that is not a literal. Not
  checked here, since it needs a build.
- (F19) `operator_arm` in `lower/special.rs` tests a uniform operand with
  `IsExact`, and refuses a parameter whose class has subclasses
  (`descendants(class) == [class]`). No such method exists today; the
  range test of the class id, `IsInstance` with `Rep::Object(class)`,
  takes the subclasses.

When a limit goes, the workaround in the prelude that it forced goes in
the same commit (`step_none`, `percent_none`, the arguments passed by
hand). No open item of slice 7 covers these; item 39, the generic class
of the student, uses type variables of the program, not of the prelude.

### Wave 7: the checker

These need a change in the fork of ruff (`spython-0.6`), pushed, and a
`cargo update -p` here, as `AGENTS.md` says. The ty of the flake, 1.1.0,
which `make check` runs, is upstream ty, and each case was run in it
with `reveal_type`:

- (F11) In a function of a type variable, `isinstance(x, int)` after a
  test `isinstance(x, bool)` that failed gives `x` the type `Never`,
  where `T & ~bool & int` is not empty; without the test of `bool`, ty
  gives `T & int`. Upstream ty 1.1.0 does the same, so it is a bug of
  ty. `percent.py` works around it with the intrinsic `kind_of`.
- (F21) The narrowing of a field, as `self.ch == 46`, survives a call of
  a method that assigns the field (`Percent.next_ch` works around it).
  This is ty's design, not a bug: its tests
  (`narrow/complex_target.md` in `ty_python_semantic`) reset the
  narrowing of an attribute only at an assignment to it or to the
  object, as mypy and pyright do, and upstream ty 1.1.0 keeps
  `Literal[0]` after the call. Dropping the narrowing at each call of a
  method would change the types in the programs of the students too, so
  it is open decision 6.
- (F26, the display) `[(x for x in xs)]` without an annotation has the
  type `list[GeneratorType[int, None, None | Unknown]]`, and the
  `dynamic-type` lint refuses it; `(x for x in xs)` alone has
  `GeneratorType[int, None, None]`. Upstream ty 1.1.0 gives the same
  `Unknown`.

F11 and the display of F26 get a directory in `bugs/` each, with the
reproduction on upstream ty; a report upstream is open decision 7.

## Options

### The order of the waves

Wave 1 comes first because the user asked for it, and because every
later wave runs its tests through it: fixing tests twice, once for
wasmtime and once for deno, is waste. Wave 2 comes next so the later
waves run a default test command under a minute. Wave 3 is mechanical
and has no dependency. Wave 4 opens with the findings that no longer
happen, and then the refusals a student sees; it goes before item 55
of plan 009, which would otherwise write a diagnostic of the checker
for each of them. Wave 5 is mostly open decisions, so it waits for the
answers without holding wave 4. Wave 6 is for the prelude. Wave 7
needs the fork, which costs a push and a `cargo update -p` per round,
so it is last and batched. F4 and the `yield` of F26 are lints of the
engine, not of the fork, so they left wave 7.

### Where the runner lives

`compiler/tests/wasi.ts` is a test file today. The CLI needs it, so it
moves to `compiler/runner/wasi.ts`, outside `tests/`, and the compiler
exports it with `include_str!` as a constant. An `include_str!` in
`cli/` of a path in `compiler/` would tie the CLI to the layout of
another crate, and `cargo package` would leave the file out. The
alternative, writing the runner in Rust as a string, puts TypeScript
where `deno check` and `deno lint` do not see it.

### How the trap reaches Rust

The runner could build the traceback itself, but the map of the sites
lives in `compiler::Module`, in Rust; passing it to the runner would put
a second reader of it in TypeScript. So the runner writes a line with
the kind of trap and the offsets, and `trap.rs` keeps the one reader.
The offsets of V8 are in the bytes of the module, as those of wasmtime,
so `map.sites` reads them as it reads them today.

### Deno in the CLI

The CLI needs `deno` on the `PATH`, as it needs `wasmtime` today. The
alternative, embedding V8 through the `v8` crate, adds a large
dependency and a build of V8; not in this plan.

The runner is TypeScript, which deno transpiles and keeps in its cache
under the path of the file. The CLI writes the runner to a new temporary
directory on each run, so it sets `DENO_DIR` to that directory, and the
cache goes with it. The other way, a runner at a fixed path in the cache
directory of the user, keeps the code cache of V8 between runs, but
leaves a file to keep in step with the version of the CLI. The cost of
transpiling the runner on each run is measured in step 1 of wave 1, and
if it shows, the fixed path comes back as a choice for the user.

## Open decisions

1. Taken: it stays as it is, as "Decisions" says. The `MemoryError` of a
   full heap. V8 ends the process on a full heap
   (exit 133, "Fatal JavaScript out of memory: Reached heap limit"), and
   nothing in the runner catches it; an array too large is a
   `RuntimeError` that the runner catches, with its frames. The choices:
   (a) the Rust side, the CLI and the tests, sees the fatal message and
   writes `MemoryError` alone, with no frames, and what the program
   wrote before it; (b) keep a limit inside the program, as a count of
   the bytes allocated, which costs a check at each allocation and
   gives the traceback; (c) drop the tests of a full heap and keep the
   ones of an array too large. Without a heap flag the limit of V8
   depends on the memory of the machine, so a test of a full heap needs
   `--max-heap-size` in any of them. The question goes to the user with
   what step 1 finds for each test of `memory.rs`.
2. F12: the program now stops with the limit of a field that became
   `None` after its test, where CPython raises `TypeError`. (a) Close the
   item, since a stop is a refusal; (b) raise the `TypeError` of
   CPython, which means a test of `None` at each `+=` on a narrowed
   field. The plan takes (a) unless the user says otherwise.
3. F25, the `SyntaxWarning` of `"\d"`: (a) the wasmgc backend writes the
   warning of CPython 3.13 before the run, and the rustpython backend
   keeps the text of RustPython, or gets the same text; (b) a lint of the
   checker refuses the escape, for both backends, and says to write
   `"\\d"` or a raw string. (b) is one place and fits a student; (a)
   matches CPython.
4. F28, the path of the main file in a traceback: (a) keep the path the
   user typed, as the rustpython backend does, and list it as a
   difference from CPython; (b) write the absolute path in both
   backends, as CPython does, with a filter in the snapshots of the CLI
   for the directory of the test. (a) is shorter for a student to read.
5. F24, a file beside the program named as a module that `traceback`,
   `dataclasses` or `enum` imports: (a) a lint refuses the program, for
   both backends, with the name of the file; (b) list it as a
   difference. Running the file as CPython does is not an option, since
   the compiler does not run those modules. The rules point to (a); the
   question is which names: the modules that CPython 3.13 imports
   before the program, or only those of the modules a program can
   import.
6. F21: (a) keep ty's narrowing, and `Percent.next_ch`; (b) change the
   fork to drop the narrowing of the attributes of an object at a call
   of one of its methods, which makes the checker of the students wider
   than ty, mypy and pyright.
7. Whether F11 and the display of F26, bugs of upstream ty 1.1.0, are
   reported upstream. F21 is ty's design, not a bug.

## Commits

Wave 1:

1. `plans: record the stack and heap the compiled modules need in V8`
   (step 1)
2. `compiler: move wasi.ts to compiler/runner and export it`
3. `compiler: write the trap of V8 as a line in wasi.ts`
4. `compiler: read the trap from the line of the runner`
5. `compiler: run the modules of the tests in deno only`
6. `cli: run the module of the wasmgc backend in deno`, with the reader
   of wasmtime in `trap.rs` and the skip of the test matrix
7. `all: drop wasmtime from the flake, CI and comments`

Wave 2:

8. `all: move the slow tests to make test-slow`
9. `compiler: <the fix of the fuzz test of re>`, if wave 1 left it

Wave 3:

10. `compiler: write the CPython library path in one macro`
11. `all: say why the project needs each dependency`, one commit per
    crate if the diff is large
12. `all: move the three module-wide allows to their items`
13. `ci: run the Linux jobs in nix develop`

Wave 4:

14. `all: drop the findings that no longer happen from PENDING`, with
    the tests of F4 and F20, and F12 if decision 2 is (a)
15. Then one commit per finding: F7, F9, F27, F15, and the `yield` of
    F26 (`engine:` for the lint and `compiler:` for the generator, if
    the compiler needs a change).

Wave 5, one commit per finding, as the decisions say: F25, F28, F24,
and F12 if decision 2 is (b).

Wave 6, one commit per finding: F13, F14, F19.

Wave 7: one commit in the fork per finding (F11, the display of F26,
and F21 if decision 6 is (b)), one push, then one `cargo update -p`
commit here with the tests of each finding. The directories of
`bugs/` for F11 and the display of F26 go in a commit of their own,
with their lines in `bugs/README.md`.

## Decisions

Of the user:

- Open decision 1, on 2026-12-14: the full heap stays as it is. The wasm
  engine of the project is not chosen yet, and V8 is only where the tests
  run, so nothing is built around how V8 ends on a full heap. The 7 tests
  of `runs_out_of_memory` stay in wasmtime, so wasmtime stays in the
  flake and in CI, and step 7 only takes F1, F17 and F18 out of
  `PENDING.md`.

Small ones taken in the work:

- Step 5 found that V8 points the innermost frame of a full stack at the
  function whose entry check failed, a function that has not run, with
  an offset in no site. The runner leaves that frame out, since only it
  knows V8, and `recursion.rs` passes with the traceback of the caller.
- Step 6 found that the runner gave `EIO` for a read of a directory,
  where wasmtime gave `EISDIR`; the runner gives `EISDIR` now, and the
  test of the CLI passes.
- The constant `RUNNER` came with step 6, its first user, not step 2.
- The 7 tests of `runs_out_of_memory` still run wasmtime, with
  `wasmtime`, `wasmtime_command` and the reader of wasmtime in
  `trap.rs`.

## What landed

Waves 1 to 4. The tests and the CLI run a compiled module in deno, with
the runner `compiler/runner/wasi.ts` and the trap of V8 read by
`trap.rs`. CI runs the Linux jobs in the flake, each dependency says why
the project needs it, and the module-wide allows are gone. F7, F15, F27
and the `yield` of F26 run now, and the seven findings that no longer
happened left `PENDING.md`.

Left out, all in `PENDING.md`:

- The 7 tests of a full heap stay in wasmtime, by the decision above.
- F9 in wave 4 was not done: a field of a `NamedTuple` whose rep changes
  is still refused.
- `make test-slow` of wave 2: the slow tests are still in `make test-rs`.
- Waves 5 to 7, with the open decisions 2 to 7. The user decided on
  2026-12-14 to close the plan without them, since spython is now a
  compiler of general use, and these decisions were argued for students.
  They are weighed again when a module of the standard library meets one,
  or after plan 014.
