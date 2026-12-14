# Plan: the findings on the way, and V8 in place of wasmtime

Status: draft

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
  `run_module_with` asserts that both give the same output. Some tests
  run wasmtime alone through `wasmtime(name, module, heap)`:
  `doctests.rs` (3 calls), `corpus.rs` (2), `recursion.rs` (1),
  `system_exit.rs` (1) and `runs_out_of_memory` in `main.rs`, which sets
  a GC heap of 32 MiB. A test in `compiler/src/emit/module/builtins.rs`
  runs wasmtime too.
- `cli/src/wasmgc.rs` `execute` runs the module in the `wasmtime` on the
  `PATH`, with the same flags, and turns its error into a traceback.
- `compiler/src/trap.rs` reads the error of wasmtime: `memory_error` for
  "GC heap out of memory" and "allocation size too large",
  `recursion_error` for "call stack exhausted", and the offsets of the
  backtrace, as `0x70e` in `1: 0x70e - <unknown>!<wasm function 26>`,
  which `map.sites` turns into the frames of a CPython traceback.
- `wasi.ts` translates no trap: a recursion that fills the stack under
  deno ends with the uncaught `RangeError` of V8.
- `flake.nix` has `wasmtime`. CI installs it with
  `bytecodealliance/actions/wasmtime/setup@v1` in the job of the compiler
  and in the job of the WASM, for `--backend=wasmgc`.
- Comments and docs name wasmtime: `cli/src/main.rs` (the help of
  `--backend`), `compiler/src/cpython/mod.rs` (the errors of WASI that
  `fd_write` can give), `compiler/src/emit/runtime/exc.rs`,
  `compiler/src/emit/mod.rs`, `AGENTS.md`, and the doc comments of the
  test helpers.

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

The steps:

1. A probe, before any change: compile three programs and run them in
   the deno of the flake, through `wasi.ts`, with the error of V8 written
   out whole. The programs: a recursion that fills the stack before the
   recursion limit (the one of `recursion.rs:80`), `'ab' * 600_000_000`
   (the test of the CLI), and a list that grows until the heap is full
   (the one of `runs_out_of_memory`). The probe answers: what V8 throws
   for each, whether JavaScript can catch it, whether `error.stack` has
   the wasm offsets, as `wasm-function[26]:0x70e`, and how many frames it
   keeps with `Error.stackTraceLimit = Infinity`; what flag of V8 limits
   the heap (`--max-heap-size` or `--max-old-space-size`) and what V8
   does when a wasm GC allocation reaches it; and what flag gives the
   stack of 8 MiB (`--stack-size`). The answers go into this plan, under
   "Decisions", before step 2. If V8 ends the process on a full heap
   with no way to catch it, the `MemoryError` of a full heap becomes a
   decision for the user (see "Open decisions").
2. `wasi.ts` moves out of `compiler/tests/`, since the CLI needs it, to
   `compiler/runner/wasi.ts`, and catches what V8 throws for a full stack
   and for an allocation too large. It writes, after what the program
   wrote, one line that names the trap and the offsets of the frames, in
   a form of its own that `trap.rs` reads. The runner stays the one
   place that knows V8's error; `trap.rs` reads the line of the runner,
   not the text of V8.
3. `trap.rs` reads the line of the runner in place of the error of
   wasmtime. Its tests change to the new form. `memory_error` and
   `recursion_error` keep their names and their result.
4. The tests of the compiler run deno only. `run_module_with` runs deno,
   and turns a trap into a traceback as `wasmtime_output` does now.
   `wasmtime`, `wasmtime_command` and `wasmtime_output` go, and their
   callers call the deno helper. `runs_out_of_memory` passes the heap
   limit that step 1 found, or follows the decision on the full heap.
   The test in `emit/module/builtins.rs` runs deno. The count of tests
   that ran stays the same: only the engine changes.
5. The CLI runs deno. `execute` writes the module and the runner to a
   temporary directory, the runner from an `include_str!` of
   `compiler/runner/wasi.ts`, and runs `deno run --quiet
   --allow-read=<dir> <runner> <module> <argv0> <args>`, with the V8
   flags of step 1 in `DENO_V8_FLAGS`. The error "cannot run wasmtime"
   becomes "cannot run deno". `cli/tests/cli.rs` keeps its tests; the
   one of the memory error follows step 1.
6. wasmtime leaves `flake.nix`, CI (the two `setup` steps), the help of
   `--backend`, the comments and docs that name it, and `AGENTS.md`.
   `PENDING.md` loses F17 and F18, and F1 if step 4 shows the fuzz test
   well under its limit, alone and under `make test`.

### Wave 2: the test commands

- (F1) The flaky fuzz test of `re`, if wave 1 left it.
- (F30) `make test-rs` takes about 4 minutes, and the default test
  command should take under one.

The slow tests move to a target of their own, as `make test-slow`, with
a list of the tests that take over a second, measured with
`cargo test -- -Z unstable-options --report-time` or by the time each
binary takes; the corpus, the fuzz tests, `measure_*` (already ignored)
and the doctests of the prelude are the likely ones. `make test` runs
both. `AGENTS.md` gets the new command and its time. The fuzz test of
`re` gets a limit that holds under load, or fewer patterns per run, and
it is run alone once after the change to tell flaky from broken, as the
rules say. Coverage keeps its minimum with the default command alone; if
it falls under 80%, the tests that cover the code stay in the default
command.

### Wave 3: the hygiene of the Rust code

- (F3) `/usr/lib/python3.13` is written in each constant of
  `compiler/src/cpython/` and `lower/class.rs`, and again in
  `debian_layout` of `compiler/tests/run/main.rs`. One public constant
  holds it.
- (F31) 44 dependencies have no comment that says why the project needs
  them. Each gets its comment, and the default features it does not use
  are turned off, as the rules say. A feature turned off is checked by
  `make check` and `make test-rs`.
- (F32) Three `#![allow]` cover a whole module: `clippy::unwrap_used` in
  `engine/build.rs`, `clippy::missing_safety_doc` in `wasm/src/lib.rs`,
  and `clippy::excessive_precision` in `compiler/builtins/src/gamma.rs`.
  Each moves to the items that need it, with the reason; a `# Safety`
  section where the lint asks for one.
- (F2) CI installs its tools with actions, not with the flake. The Linux
  jobs run in `nix develop` (the jobs of Windows and macOS cannot, and
  keep their actions). This one touches CI only; the exception in
  `AGENTS.md` changes with it.

### Wave 4: programs the compiler refuses

Each one is a program that CPython runs and the compiler refuses with a
message. Each fix makes the compiler accept it and give the result of
CPython, with a test that compares to CPython.

- (F5) A method call on a union of the student's classes, `x.f()` with
  `x: A | B`, is refused with "a call of this method".
- (F7) `[i for i in ()]` is refused with "a list of this type", because
  the checker gives it `list[Never]`. The compiler takes `list[Never]` as
  a list of any item, as an empty display.
- (F8) `isinstance(x, tuple)` is refused with "isinstance with this
  class".
- (F9) A tuple of the types of the fields of a `NamedTuple` has no
  conversion to a wider tuple, as `tuple[int | str, int]`.
- (F27) `a, b = g()` of a generator, and `a, b = (x for x in xs)`, are
  refused; `program_items` in `lower/unpack.rs` is the place.
- (F15) `%` with an object of a class with `__getitem__` is refused.
- (F16) A program that reads `NotImplemented` is refused; a method of the
  program that returns it has to reach the protocol of the operators.

Before the wave starts, each item is checked against the items of slice
7 still open in `plans/009-slice-7-language.md` (39, 40, 42, 45, 28 to
31, 55, 56): an item that one of them already covers stays there and
leaves this plan.

### Wave 5: results that differ from CPython

- (F6) `n = math.nan; (n,) == (n,)` gives `False`, and so does
  `[n] == [n]`; CPython gives `True`, since its comparison of items tests
  identity first. A `float` has no identity in the compiler.
- (F12) `c.xs += [1]` after a call that puts `None` in the narrowed field
  raises `AttributeError` where CPython raises `TypeError`.
- (F25) A string with an invalid escape, as `"\d"`, writes a
  `SyntaxWarning` in CPython, and the compiler writes nothing.
- (F28) A traceback names the main file by the path the user typed, and
  CPython by the absolute path.
- (F24) A file beside the program with the name of a module that
  `traceback`, `dataclasses` or `enum` imports, as `copy.py`, runs in
  CPython even when the program does not import it, and the compiler
  ignores it.

Each one, as the memory of the project says, is matched or refused: the
compiler may refuse a program, but what it runs gives the result of
CPython. F25 and F24 are candidates to refuse, with a message, rather
than to match; see "Open decisions".

### Wave 6: the limits of the prelude

These make the prelude harder to write, not a program of the student
wrong:

- (F10) A module of the prelude has no global of its own, as `LARGEST =
  1073741823`.
- (F13) A type variable of the prelude takes no `None`, and a function
  takes no parameter of the type `None`; `percent.py` has `step_none`
  and `percent_none` for it.
- (F14) A call in the prelude has to pass every argument, since the
  defaults of a function of the prelude are not globals.
- (F19) `operator_arm` in `lower/special.rs` tests a uniform operand with
  `IsExact`, so it would refuse a method whose parameter is a class with
  subclasses. No such method exists today; the range test of the class
  id, `IsInstance` with `Rep::Object(class)`, takes the subclasses.

When a limit goes, the workaround in the prelude that it forced goes in
the same commit (`step_none`, `percent_none`, the arguments passed by
hand).

### Wave 7: the checker

These need a change in the fork of ruff (`spython-0.6`), pushed, and a
`cargo update -p` here, as `AGENTS.md` says:

- (F4) The checker refuses `f(True)` for an `int` parameter, but accepts
  `V() * True` when `__mul__` takes `n: int`; the compiler then refuses
  it. The checker refuses both.
- (F20) `{**d, 1: 2}` with a declared type gives the keys of `d` among
  the values.
- (F11) `isinstance(x, int)` of a type variable is taken for a test that
  never passes.
- (F21) The narrowing of a field survives a call of a method that
  assigns the field (`Percent.next_ch` works around it).
- (F26) A `yield` in a function with a result of `Iterable[T]` or
  `object`, and a display of generator expressions without an
  annotation, are refused.

F11 and F21 are bugs of ty itself, as much as of the fork; each gets a
directory in `bugs/` with a reproduction, and a report upstream is the
user's call.

## Options

### The order of the waves

Wave 1 comes first because the user asked for it, and because every
later wave runs its tests through it: fixing tests twice, once for
wasmtime and once for deno, is waste. Wave 2 comes next so the later
waves run a default test command under a minute. Wave 3 is mechanical
and has no dependency. Waves 4 and 5 are the ones a student sees. Wave
6 is for the prelude, and wave 7 needs the fork, which costs a push per
change, so it is last and batched.

### Where the runner lives

`compiler/tests/wasi.ts` is a test file today. The CLI embeds it with
`include_str!`, so it moves to `compiler/runner/wasi.ts`, outside
`tests/`. The alternative, writing the runner in Rust as a string, puts
TypeScript where `deno check` and `deno lint` do not see it.

### How the trap reaches Rust

The runner could build the traceback itself, but the map of the sites
lives in `compiler::Module`, in Rust; passing it to the runner would put
a second reader of it in TypeScript. So the runner writes a line with
the kind of trap and the offsets, and `trap.rs` keeps the one reader.

### Deno in the CLI

The CLI needs `deno` on the `PATH`, as it needs `wasmtime` today. The
alternative, embedding V8 through the `v8` crate, adds a large
dependency and a build of V8; not in this plan.

## Open decisions

1. The `MemoryError` of a full heap, if the probe of wave 1 shows that V8
   ends the process with no way to catch it: (a) drop the traceback and
   write `MemoryError` alone, from the fatal message of V8; (b) keep a
   limit inside the program, as a count of the bytes allocated, which
   costs a check at each allocation; (c) drop the test of a full heap and
   keep the one of an allocation too large. The probe comes first; the
   question goes to the user with its numbers.
2. F25, the `SyntaxWarning` of `"\d"`: write the warning as CPython does,
   or refuse the escape with a message of the checker.
3. F24, a file beside the program named as a module of the standard
   library: run it as CPython does, or refuse the program with a message.
4. Whether F11 and F21 are reported to ty upstream.

## Commits

Wave 1:

1. `plans: record what V8 gives for a full stack and heap` (the probe)
2. `compiler: move wasi.ts to compiler/runner`
3. `compiler: write the trap of V8 as a line in wasi.ts`
4. `compiler: read the trap from the line of the runner`
5. `compiler: run the modules of the tests in deno only`
6. `cli: run the module of the wasmgc backend in deno`
7. `all: drop wasmtime from the flake, CI and docs`

Wave 2:

8. `all: move the slow tests to make test-slow`
9. `compiler: <the fix of the fuzz test of re>`, if wave 1 left it

Wave 3:

10. `compiler: keep the CPython library path in one constant`
11. `all: say why the project needs each dependency`, one commit per
    crate if the diff is large
12. `all: move the three module-wide allows to their items`
13. `ci: run the Linux jobs in nix develop`

Wave 4, one commit per finding: F5, F7, F8, F9, F27, F15, F16.

Wave 5, one commit per finding: F6, F12, F25, F28, F24.

Wave 6, one commit per finding: F10, F13, F14, F19.

Wave 7: one commit in the fork per finding, then one `cargo update -p`
commit here per push, with the tests of each finding.

## Decisions

None yet.
