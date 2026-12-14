# 015: The interpreter behind a feature

Status: done, on 2026-12-14, from 0381dfd2 to 7f871368. The user approved the options and the table below in the
conversation of 2026-12-14, and asked for the plan and the work at once. No
subagent reviewed it.

## Goal

spython becomes a compiler for general use, and the next work is on the
compiler alone (plan 014). Until that work needs them again, RustPython, the
REPL, the images, the interactive programs and the page stay out of the
build, the tests and CI. Turning them back on is one flag.

## What stays and what goes

| Off without the feature | On |
|---|---|
| RustPython, its run and its doctests | the compiler and `--backend=wasmgc` |
| the REPL, its completion and its themes | `check`, with the levels, and `format` |
| the images, the display of a World and of animate | `test`, through the compiler |
| the crate `wasm`, `wasm/spython.ts` and their tests | the tests of the compiler, the checker and the builtins |

## Options

- (a) **Chosen.** A feature of cargo named `interpreter`, off by default, in
  the crates `engine` and `cli`. The code stays where it is, and
  `--features interpreter` gives the binary of before.
- (b) Delete the code, and take it back from git later. The tree is cleaner,
  but every change of the checker in the meantime would be a conflict on the
  way back.
- (c) Leave the build as it is and cut only the tests. It saves no build
  time, and the default backend would still be one that no test runs.

## Design

- `interpreter` in `engine` turns on the optional dependencies
  `rustpython`, `rustpython-vm`, `sinteract`, `salsa` and `num-traits`, and
  the modules that use them. In `cli` it turns on the one of `engine`, and
  `rustyline` and `dirs`. The crate `wasm` asks `engine` for it, so the
  commands that build the workspace leave `wasm` out: cargo joins the
  features of the packages it builds together.
- `rustpython-unicode` stays. It is the table of the characters of
  `str.isalnum`, which the checker reads a docstring with, and has no
  interpreter.
- Without the feature a run and a test take the wasmgc backend by default,
  `--backend rustpython` and the `repl` command are errors that name the
  feature, and no argument at all shows the help. With the feature the
  binary behaves as before, the default backend included.
- `shadowed-module` asks the interpreter which modules it has of its own.
  The compiler gets the same names from a constant, so the programs it
  accepts do not change. A test behind the feature compares the two.
- A test that needs the REPL, an image or RustPython itself is behind the
  feature. The others run in both builds, with the default backend of each.
  A program that the interpreter runs and the compiler refuses or runs in
  another way keeps its test behind the feature, and is listed here.
- `make test-interpreter` runs by hand what the default targets no longer
  run: the checks and tests with the feature, the images, and the page. It
  is in no other target and not in CI, whose jobs of the page are off.
- The release builds and tests with the feature, because what is published
  is still the teaching version, and CI does not test it.
- The README and `docs/` describe the published version. Only the commands
  that build and test it from the source change in the README.

## Steps

1. engine: the feature, the modules behind it, `import_dir` moved out of
   `run`, and the constant of `shadowed-module`.
2. cli: the feature, the default backend and the messages.
3. The tests of the CLI, the Makefile, CI, `scripts/coverage.sh`, the
   release and `AGENTS.md`.
4. The time of the build and of the tests before and after, and the list of
   the tests that no longer run by default.

## What no longer runs by default

- 41 tests of the CLI, in `cli/tests/cli/interpreter.rs`. Of them, 29 are
  of the REPL, two compare the CLI with the page, and one is new. The other
  nine need images, RustPython itself, or a program
  that the compiler refuses: `raise KeyboardInterrupt`, `from m import *`, a
  function with a decorator, and a `re.py` beside the program.
- Four files of `cli/tests/inputs`, named in `cli/build.rs`, and the 172
  images.
- 72 unit tests of the engine, of the REPL, the images, the completion, the
  runs, and the two that compare the checker of the doctests with the runner
  of RustPython. The seven unit tests of the CLI, of the REPL reader.
- The tests of the page, in `wasm/tests/`, and the second run of the CLI
  tests on it.

Five tests of the levels check their program and do not run it, because the
compiler refuses it: `match`, `complex` in two of them, `__exit__` with
`*args`, and an import of `spython.color`.

## What landed

The measures compare 0381dfd2 with the commit of the feature, in seconds of
CPU (user and system) and in debug, because other builds ran on the machine.

| | Before | After |
|---|---|---|
| crates in the build of the binary | 490 | 265 |
| `cargo build -p spython`, from a clean target | 1703 | 886 |
| the test binaries after it | 94 | 573 |
| the test binaries after a change of `checker.rs` | 46 | 20 |
| size of the debug binary | 1250 MB | 734 MB |

The test binaries cost more after the build of the binary alone, because
`insta` turns on a feature of `bstr`, and cargo builds ruff and ty again.
Before, RustPython had already turned it on. The two builds together went
from 1797 to 1459 seconds.

`make coverage` gives 95.64% of the lines. `make test` and `make
test-interpreter` pass, and the changes of CI and of the release were not
run, since nothing was pushed.

The work found two bugs. A write to a closed pipe raised `OSError` and not
`BrokenPipeError`, and the test of the doctests of both backends had a file
that the checker refused. Both are fixed. `PENDING.md` has what stays open:
turning the interpreter on again, the two lists of modules that hide a file,
and `rustpython-unicode`.
