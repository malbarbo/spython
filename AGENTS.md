# AGENTS.md

## This file

This file holds what an agent needs to work on the project today: no
history, no counts that a run changes, no log of a session. Those live in a
plan, in `PENDING.md`, or in git. Reference material, such as a schema or a
protocol, lives in `docs/`, and "Project" points to it. Keep "Project" under
about 150 lines.

## Dependencies

A dependency has a comment next to its entry that says why the project
needs it. Turn off the default features you do not use.

## Types

Make invalid states unrepresentable. If a value the type allows makes no
sense, change the type.

- An enum with data, not flags or `Option` fields of which only some
  combinations make sense.
- A newtype for a value with a rule of its own, such as an id, a non-empty
  list, or a checked path. Its constructor checks the rule once, and the rest
  of the code trusts the type.
- Parse, don't validate. Turn raw input into a typed value at the edge, and
  pass the typed value inward.
- No strings for what has a fixed set of values.

`unsafe` is used only in the areas listed under "Exceptions", such as an
FFI module, each with its reason.

## Functions

Prefer pure functions: a function takes what it needs as arguments and
returns the result. I/O, the clock, the environment, and global state stay
at the edges of the program, out of the logic in the middle. A pure
function is tested without setup.

Before you write logic the code already has, call the function that has it,
and move it to a shared place if you need to.

## Errors

A failure says what failed and stops. No error is swallowed, and no fallback
hides it. Input the program does not support is refused with a message,
never ignored. Code that is not done yet fails with a message that names
what is missing, such as `todo!("...")`. Do not write code for a case
nothing uses yet: no speculative parameter, field, or shim.

## Comments

A comment says why, not what the code already says. Never tell history in a
comment.

## Build and test

The project has a `flake.nix` that makes the build reproducible: it gives
the toolchain and every tool and system library that the build and the
checks need, and `flake.lock` is committed. The build and the checks do not
depend on anything installed on the machine outside the flake. A new tool
goes into the flake in the same commit that starts to use it, and an update
of `flake.lock` is a commit of its own.

Before you call a change done, run the checks of its language. If the
project has a target that wraps them, such as `make check`, use it. Extra
commands, such as for wasm or Windows, are listed under "Project".

Rust:

```sh
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test
```

New code that runs in a browser or under Deno is TypeScript, not
JavaScript. A file that a tool requires in JavaScript, such as a Gleam FFI
`.mjs`, stays JavaScript and is listed under "Exceptions".

```sh
deno fmt
deno lint
deno check
```

Python code has type annotations, and `ty` checks them:

```sh
ruff format
ruff check
ty check
```

A warning is an error, and so is code that a formatter would change, even
when it was there before your change. Fix such old problems in a commit of
their own, before the change. If the fix is large or changes behavior, add
it to `PENDING.md` and tell the user instead; then you may commit with only
those old warnings failing, and the commit message says so.

The project's lints live in `[lints]` of `Cargo.toml`. To silence a lint for
some code, put the `#[allow]` or `#[expect]` on the item, with a comment
that says why; the same holds for `# type: ignore`, `noqa` and
`deno-lint-ignore`. Never on a whole module or crate. An old `#![allow]` on
a module or crate goes to `PENDING.md`; it is not removed as part of another
change.

A unit test lives in a `#[cfg(test)]` module in the file it tests, and may
use private items. An integration test lives in `tests/` and uses only the
public API of the crate or its binary.

The default test command, the one you run after each change, finishes in
under a minute. Slow tests, such as integration tests, a corpus or image
snapshots, stay out of it, behind `--ignored`, a feature or a target of
their own. "Project" says how to run them, how long they take, and when,
such as at the end of a plan. If the default command takes more than a
minute, say so, and add an item to `PENDING.md` to move the slow tests out.

The default test command, without the slow tests, reaches the minimum line
coverage set under "Project". Coverage is measured by a command of its own,
also listed there, which runs the same tests and fails below the minimum.
Run it at the end of a plan or a wave, and, outside a plan, after a change
that adds code. When it fails, write the missing tests; never lower the
minimum or exclude code to make it pass.

A project that existed before this rule may start with a lower minimum: the
coverage it has when it adopts the rule. That minimum is listed under
"Exceptions", with an item in `PENDING.md` to reach the standard one. It
only goes up.

New behavior gets its tests in the same commit. A bug fix starts with a
failing test, when one can be written. Write the test first and see it fail,
then write the fix; the test and the fix go in the same commit.

A new test or assertion must be seen failing before you trust it: run it
against the code without the fix, or break the code on purpose. After you
add tests, check that the count of tests that ran went up.

Never make a failing test pass by weakening its assertion, deleting it, or
ignoring it. Fix the code, or list the test as a known failure with the
reason. A listed test that starts to pass fails the run.

A test that needs a missing tool or file fails, or prints that it skipped.
It never passes in silence.

A test that fails only some of the time is a bug. Never hide it with a
sleep, a retry, or a longer timeout. Run it alone once to tell a flaky test
from a broken one, and put a flaky one in `PENDING.md` with the output of
the failure.

When a test fails, find the cause and look for its other effects before you
patch the one case that failed.

When a reference program exists, such as the original of a port, CPython or
the JVM, the expected result of a test comes from running it, not from
writing it by hand.

A change made for speed is measured before and after, with the same build
and flags, and the numbers go in the commit message.

## Generated and vendored files

Never edit a generated file or a snapshot by hand. Change its source,
regenerate it with the project's command in the same commit, and read the
diff of what was regenerated. Do not edit a vendored copy of another project
either: updating it is a commit of its own, and formatters and lints stay
off it. "Project" lists the generated and vendored paths and the command
that regenerates each.

## Plans

Something new, such as a feature, starts with a plan in `plans/NNN-slug.md`,
numbered in the order the plans are written. A plan is one file, and the
options it weighed are its "Options" section. There is no `changelog/`: the
reason for a decision lives in the plan or in the commit message. The
first paragraph after the title is the status line:

- `Status: draft`
- `Status: reviewed`, with each reviewer (the user, or a subagent), what each
  one checked, and what changed because of it
- `Status: in progress, from <commit>`, the commit the work starts from
- `Status: done`, with the date and the last commit of the work
- `Status: dropped`, with the reason

When the work is done, close the plan. It gets a last section, "What
landed", and what was left out goes to `PENDING.md`. The same commit sets
the status to done and moves the plan to `plans/done/` with `git mv`.

## Commits

An agent commits on its own once a change is done and its checks pass,
inside a plan or outside one. One change per commit. Write the subject
before you start; if it does not fit in one concrete line, split the
change. A refactor and the fix it prepares are two commits. A change that
makes `AGENTS.md`, the README, or a doc untrue updates it in the same
commit.

The subject says what the change does to the code:

- A prefix for the part of the tree, then a lowercase sentence:
  `cli: say that a directory is not a module`. The prefixes are listed
  under "Project"; a small project with no parts may drop the prefix.
- Imperative mood, active voice.
- Name the concrete thing that changed and what happened to it, such as a
  function, a command, a flag or a message, so the reader knows what to
  look for in the diff.
- No rhetorical contrast, no metaphor, no joke.
- Under about 65 characters, no period at the end.

The body is optional. Write one when the subject leaves something out,
which is usually why. Say what was wrong, then what the change does, in two
to four sentences, one paragraph, wrapped at 72 columns. No bullet lists, no
list of files, no narration of the process (`also`, `while at it`,
`cleaned up`).

No trailers in a commit message or in the description of a pull request:
no `Co-Authored-By`, no `Signed-off-by`, no `Generated with`, no session
link. This rule overrides the default attribution of any tool.

Never commit a credential, a personal address, the name of a machine, or an
absolute path from your machine. Never rewrite a commit that was pushed.

## Pending and bugs

`PENDING.md` is the index of what is open: a bug, a problem found on the
way, something a session could not finish, and something the user put off.
One line per item, with where its detail lives: a plan, `bugs/`, or the line
itself. The line goes in the commit that puts the work off, or in a commit
of its own, and the commit that closes the item deletes the line.

A bug found in another project, such as an upstream or a dependency, gets a
directory of its own in `bugs/`, listed in `bugs/README.md`. The directory
holds a `README.md` with the kind, the component, the version, whether it
was reported, and how to reproduce it, and the files the reproduction needs.
If the bug affects this project, it also gets a line in `PENDING.md`.

## Language

Everything in the repository is in English, whatever the language of the
conversation: names in the code, comments, messages of the program, commit
messages, docs, and the files of the agent (`AGENTS.md`, `PENDING.md`,
`plans/`, `bugs/`). Documentation for the users of the program may be in
their language, as "Project" says.

## Project

spython is a compiler of general use from Python to WasmGC. It checks a
program with `ty`, from a fork of ruff, and compiles it to a module that
the `spython` binary runs in deno. A program that it accepts gives the
result of CPython, and one that it does not support is refused with a
message. The next target is the Python code of the standard library of
CPython. How rare a case is in the programs of students is no reason to
leave it out.

spython started as a version of Python for students, and the published
version still is one, as the README, `docs/` and the help of the CLI say
until the next release. It has levels that restrict the language, a REPL,
and libraries for images and interactive programs, and it runs a program
on RustPython, in the binary and in the browser. The levels are part of
the checker today. RustPython, the REPL, the images and the page are off,
behind the feature `interpreter` of the crates `engine` and `cli`
(`plans/done/015-the-interpreter-behind-a-feature.md`). What these rules
say of them and of the rustpython backend holds only with the feature.

### Layout

- `engine/`: checks a file, runs it on RustPython, and answers the REPL.
- `cli/`: the `spython` binary. `cli/tests/integration.rs` has one test per
  file under `cli/tests/inputs` and `cli/tests/images`; `cli/build.rs`
  writes the list, so adding a file is enough. The expected output lives in
  `cli/tests/snapshots/`, written by `insta`.
- `wasm/`: exports the engine for the browser; `wasm/tests/` runs it under
  Deno. The crate is outside the default workspace, so `cargo build`,
  `cargo test`, and `cargo clippy` do not touch it.
- `compiler/`: the compiler from Python to WasmGC, the wasmgc backend.
  `compiler/prelude/` is the Python that the compiler compiles along with
  a program, the package in `compiler/prelude/__spython_prelude__/`,
  `compiler/library/` has files of the standard library of CPython and their
  join with the types of their stubs
  (`plans/014-the-leaf-modules-of-the-standard-library.md`), and
  `compiler/builtins/` is a crate of its own, outside the workspace, with
  the builtins in Rust compiled for `wasm32`: the text and the hash of a
  `float`, the functions of `math`, the hash of a `str`, and the tables of
  Unicode.
  `compiler/tests/library/` has the tests of CPython for those files, changed
  as the first lines of each one say, and a small `unittest` for them.
- `lib/spython/`: the Python library that ships in the binary. The stubs
  beside it, such as `lib/_spython_image.pyi`, give the types of the native
  modules that the engine gives it; the checker of a program reads them too.
- `docs/`: the user guide, in `docs/en/` and `docs/pt-br/`. `make docs`
  builds it into `dist/docs`.
- `plans/` and `PENDING.md` as the rules above say.

Generated: the snapshots in `cli/tests/snapshots/` (review them with
`cargo insta review`, never edit them by hand).

Vendored: `compiler/library/Lib/`, files of CPython 3.13.5 byte for byte,
copied by hand from the library of `$PYTHON`; `scripts/check_library.py`, in
`make check`, compares them. The types that typeshed does not have go in
`compiler/library/stubs/`.

### Commands

Every command runs in the shell of the flake: `nix develop` opens it,
and `nix develop -c make check` runs one command in it.

```sh
make check        # clippy, cargo fmt, ruff, ty, deno fmt, deno lint, deno check
make test-rs      # cargo test on the workspace but wasm, and compiler/builtins
make test         # test-rs and test-measures
make test-measures  # the ignored tests of the compiler but pygments
make test-interpreter  # all of what the feature `interpreter` turns on
make check-interpreter  # clippy with the feature, and of the crate wasm
make wasm         # the WASM binary
make test-wasm    # the deno tests on the WASM binary
make test-wasm-cli  # the CLI tests on the native and the WASM binary
make test-images  # the image snapshots
make test-pygments  # the compiled pygmentize of ../pygments and CPython 3.14
make coverage     # test-rs instrumented; fails under the minimum
cargo test -p spython --test integration   # snapshots of what the binary prints
```

`make test-rs` is the default test command. It takes about 4 minutes
once the tests are built, over the minute the rules above allow. Run
`make check` and `make test-rs` before you call a change done, and `make
test` at the end of a plan or a wave. `make test-pygments` runs at the
end of each step of the port of pygments. `make test-interpreter` runs by
hand, and no other target or job of CI runs it. A command over the workspace
takes no `--workspace`: the crate `wasm`, which is not a default member,
turns the feature on for the others.

`scripts/same_modules.sh NEW BASE` runs `make test-rs` and compares the
modules that the tests write with the ones of an earlier run, for a
refactor of the compiler that must not change them.

`scripts/measure_int.py` compares the time of the large `int`s with the one of
CPython, for a change of `big.py`. It takes about 40 seconds.

`scripts/check_refusals.py`, in `make check`, looks for a test of each
message with which the compiler refuses a program. The messages without one
are in `scripts/untested_refusals.txt`, which only gets shorter: a new refusal
comes with its test. After a change of a text, `--write` writes the list
again.

`make coverage` runs the tests of `make test-rs` with the code
instrumented, in `target/coverage`, and fails when they cover less than
80% of the lines of the code; `scripts/coverage.sh` sets the minimum.
It takes about 25 minutes from a clean build, and its build takes about
26 GB of disk. Run it at the end of a plan or a wave, with `make test`.

If the REPL fails with `ImportError: No such frozen object named
_frozen_importlib`, the frozen stdlib cache is stale. Run `cargo clean -p
rustpython-pylib`.

### Conventions in the code

- RustPython and ruff come from forks under `malbarbo/` on GitHub, on the
  branch named after the spython version they were rebased for. Today
  RustPython is on `spython-0.4` and ruff is on `spython-0.6`. Prefer a
  change in `engine` or `cli` to a change in a fork. After you push to a
  fork, run `cargo update -p <crate>` here to take the new commit. The two
  forks and the `LIBS_VERSION` in `engine/build.rs` change together.
- A bare file on the command line means `run`, and bare options mean
  `repl`, or the help when there is no REPL. `cli()` in `cli/src/main.rs` reads the three as alternatives.
- Every argument after the file of a run goes to the program, as in
  CPython. `split_at_the_file` in `cli/src/main.rs` cuts the line before
  the parser sees it, and the rustpython backend turns the arguments down.
- The CLI saves the theme in `config_dir()/spython/config`, as a
  `key=value` line. The level comes from `--level` alone, and is 5 without
  it. See `cli/src/config.rs`.
- A program can import `dataclasses`, `enum`, `math`, `typing`, `spython`,
  and the modules beside it, and also `re`, `sys` and the modules of
  `compiler/library/Lib/` with the wasmgc backend. `available_modules` in `engine/src/checker.rs` gives the modules
  of the standard library for each backend, and the `unavailable-module`
  lint rejects the rest. The freeze filter and `typeshed_allowlist.txt`
  let through more, which the interpreter and the stubs need for
  themselves.
- Colour is decided by `color_stderr` and `color_stdout` in
  `engine/src/error.rs`, and nowhere else. A non-empty `NO_COLOR` keeps the
  escape codes out of both streams, as <https://no-color.org> asks, and a
  non-empty `FORCE_COLOR` asks for them where no terminal is watching. The
  page passes what it wants by hand.
- `repl_new` of the WASM exports takes a config of `key=value` pairs
  separated by spaces, and `level=<0-5>` is the one key today.

### Commits

Prefixes: `engine:`, `cli:`, `repl:`, `wasm:`, `compiler:`, `lib:`,
`docs:`, `ci:`, `plans:`, and `all:` when a change crosses them.

The notes of a GitHub release open with the first sentence of the README,
then the link to the web version, then the list of changes. Each change is
the subject of a commit, or the subjects of a few commits joined, and not a
rewrite of them.

### Language

`docs/pt-br/` is in Portuguese.

### Exceptions

- The plans from `001` to `010` are in Portuguese. They hold about 14
  thousand lines, written before the shared template, and translating them
  is not worth the cost. A new plan is in English.
- The test jobs of CI for each target, and the release, install their
  tools with the actions of GitHub, not with the flake: the flake has no
  toolchain for Windows, macOS or musl. The other jobs run in the flake.
- The pygments test reads the port in `../pygments`, a repository of its
  own beside this one, outside the flake.
- The two tests of the corpus of the compiler, and `measure_corpus`, read the
  programs of `../na-programacao`, a repository beside this one, outside the
  flake. Without it they run on `cli/tests/inputs` alone, and say so in an
  output that cargo hides when the test passes.
- `unsafe` is allowed in these places, for the reason given:
  - `wasm/src/lib.rs`: the functions the browser's JavaScript calls, which
    pass pointers and lengths.
  - `engine/src/host/wasm.rs`: the `check_interrupt` that the host imports
    into the wasm.
  - `cli/src/main.rs`: `libc::signal` to restore `SIGPIPE`.
  - `compiler/builtins/`: the `#[unsafe(no_mangle)]` and `extern "C"`
    functions that the compiled program calls, such as `f64_parse` and
    `str_hash`, and the test that calls them.

### Reference

- `ENGINE.md` of the simplecode repository: the engine protocol that the
  WASM exports follow.
