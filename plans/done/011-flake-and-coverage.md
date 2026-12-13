# Plan: a flake for the build and a minimum line coverage

Status: done, 2026-12-13, last commit of the work f88078e8. Reviewed: a
subagent checked the tool list against the Makefile, CI, the build
scripts and the tests, the versions in nixpkgs, and the coverage
commands. It added llvm-tools, pandoc, the C compiler
and the two `python3`, moved the toolchain from a `rust-toolchain.toml`
to `flake.nix` so CI keeps its `stable`, wrote the commands that join
the two workspaces, described the wasmtime pin as a derivation of our
own, and moved each rule into the commit that makes it true.

The agent template of the user gained two rules on 2026-12-12: a
`flake.nix` gives every tool the build and the checks need, and the
default tests reach a minimum line coverage, checked by a command of its
own. This plan brings the two rules to spython. The rest of `AGENTS.md`
already follows the template.

## What changes

- `AGENTS.md` gets the two rules word for word, the coverage command and
  its minimum under "Project".
- `flake.nix` and `flake.lock` give a dev shell with every tool the
  Makefile, the tests and CI use. `nix develop -c make check` and the
  test targets run in it with nothing else on the `PATH`.
- `make coverage` runs the tests of `make test-rs` with the code
  instrumented and fails below the minimum.
- `PENDING.md` gets an item to run CI in the flake.

## The tools

What the build, the checks and the tests call today, from the Makefile,
`.github/workflows/ci.yaml` and the `Command::new` of the tests:

| Tool | Used by | Version today | nixos-26.11 |
| --- | --- | --- | --- |
| rustc, cargo, clippy, rustfmt, llvm-tools | everything; llvm-tools for `make coverage` | stable 1.100.1 | no wasm targets |
| targets `wasm32-wasip1`, `wasm32-unknown-unknown` | `make wasm`, `compiler/builtins` | | |
| deno | `test-wasm`, compiler tests, `cli/tests/cli.rs` | 2.x | 2.9.8 |
| wasm-opt (binaryen) | `make wasm`, `compiler/tests/run/measure.rs` | 132 | 133 |
| wasmtime | compiler tests, `--backend=wasmgc` | 48.0.0, pinned | 51.0.0 |
| CPython 3.14 | annotation and pygments tests | 3.14 | 3.14.10 |
| CPython 3.13.5 | tests that compare with CPython 3.13 | 3.13.5, pinned | 3.13.18 |
| ruff | `make check` | 0.16.6 here | 0.17.4 |
| objcopy (binutils) | `make release` | | yes |
| git | `engine/build.rs`, pygments test | | yes |
| pandoc | `make docs` (`docs/build-docs.sh`) | 3.1.11 here | 3.11 |
| C compiler | the `cc` build of `xz-sys` | | `mkShell` gives one |
| libffi | `libffi-sys` links it, for the ctypes of RustPython | | yes |

`ty` is not on this list: the project checks programs with the fork of
ruff, inside the binary. The pygments test also needs the port in
`../pygments`, which stays outside the flake, as it is today.

Out of scope: `x86_64-linux-musl-gcc`, which `.cargo/config.toml`
names for the musl target, and the other targets of the release
matrix. The release keeps building in CI, and the flake gives the
native build, the wasm builds and the tests.

The tests find CPython 3.13 as `python3`, or in `PYTHON`, and 3.14 as
`python3.14`, or in `PYTHON314` (`compiler/tests/run/main.rs`). Both
packages of nixpkgs install a `python3`, so the shell sets `PYTHON` and
`PYTHON314` to the store paths and puts 3.13 first on the `PATH`, for
the tests of `compiler/builtins`, which call `python3`.

ruff 0.17.4 may format the Python of `lib/spython/` and the prelude
differently from 0.16.6. If it does, the new format goes in a commit of
its own before the flake, as the rules ask for old formatting.

## Options

### Where the Rust toolchain comes from

1. nixpkgs `rustc` and `cargo`. They have no standard library for the
   wasm targets, so `make wasm` and `compiler/builtins` fail.
2. `oxalica/rust-overlay`, with the version, the components and the
   targets written in `flake.nix`:
   `rust-bin.stable."1.100.1".default.override { extensions =
   [ "llvm-tools" ]; targets = [ "wasm32-wasip1"
   "wasm32-unknown-unknown" ]; }`.
3. The same as 2, read from a `rust-toolchain.toml`. rustup reads the
   file too, so a machine without nix gets the same version. But a
   pinned channel in that file overrides the `stable` that
   `dtolnay/rust-toolchain` installs in each job of `ci.yaml` and
   `release.yaml`, and the targets of the release matrix are then not
   installed for it.
4. `nix-community/fenix`, which does the same as 2.

Chosen: 2. It pins the version in the flake alone and leaves CI as it
is. `llvm-tools` gives the `llvm-cov` and `llvm-profdata` of the LLVM
that rustc uses, which `make coverage` needs. It adds a flake input,
which is a dependency, and the user decides.

### The channel of nixpkgs

`nixos-26.11`, the stable release, as in the flake of `sc`. `flake.lock`
fixes the commit either way, but an update of a stable release brings
only fixes. For the tools of this plan it differs from
nixpkgs-unstable only in wasmtime 51.0.0 against 51.0.1 and
cargo-llvm-cov 0.9.2 against 0.9.4. The user decided it.

### The pinned versions

wasmtime is pinned at 48.0.0 because the tests use the `drc` collector
with `opt-level=0` after a wrong result of the `copying` collector in
48, and CI pins the same version. CPython 3.13.5 is pinned because 3.13.15
and later change the suggestion of a `NameError` in a module of many
names. nixos-26.11 has neither version.

1. A second nixpkgs input, at a commit that had each version.
2. A derivation of our own: for wasmtime, the release binary of 48.0.0,
   which is what CI installs, with `fetchurl` and `autoPatchelfHook`.
   An override of the nixpkgs package does not do, since it builds
   from source and also needs a new `cargoHash`.
3. Move to the versions of nixos-26.11, wasmtime 51.0.0 and CPython
   3.13.18, and fix what changes in the tests.

Chosen by the user: 3, then changed to 1 for CPython. With the CPython
3.13.18 of nixos-26.11, 30 of the default tests failed. Most were frames
of `dataclasses.py`, `enum.py`, `reprlib.py` and `collections`, which
the compiler copies with the lines of 3.13.5 and the path of the Debian
package, `/usr/lib/python3.13`. Four were behaviors that 3.13.x changed,
and the `tanh` of `compiler/builtins` differed in the last bit 4541
times. The user then chose CPython 3.13.5 from a second input,
`nixos-25.05`, whose `tanh` matches. wasmtime stays 51.0.0, with which
every test passes.

A CPython of nix has its library in the store, not in
`/usr/lib/python3.13`, so the tests now ask each CPython for its
stdlib directory and write Debian's in its place before they compare.
That also holds for the CPython of `setup-python` in CI.

### CI

1. Keep the actions of today, which install the same tools by hand.
2. Run each job of `ci.yaml` in `nix develop`, with
   `DeterminateSystems/nix-installer-action` and a cache action.

Chosen: 1 in this plan, and 2 as an item in `PENDING.md`. The Windows
and macOS jobs cannot run the same flake, and moving CI is a change of
its own. Until that item is done, CI is an exception to the rule that
the build depends on nothing outside the flake, and "Exceptions" says
so.

### What the coverage measures

The default test command is `make test-rs`: `cargo test --workspace`
and the tests of `compiler/builtins`, which is a workspace of its own.

1. Only the workspace, which is most of the code.
2. Both, in one report.

Chosen: 2, so the command runs the same tests as `make test-rs`.

### How it is measured

1. `cargo llvm-cov`, which the plan chose first. Its report reads only
   the binaries in `debug/` and `debug/deps/`, and cargo 1.100 writes a
   test binary to `debug/build/<package>/<hash>/out/`. With `-vv`, the
   report named a single object, the `spython` binary, so the code that
   only the test binaries run, such as all of `compiler/`, was missing.
   It also sets `cfg(coverage)`, and `tiny-xlib`, which `softbuffer` of
   `sinteract` pulls in, then asks for `#![feature(coverage_attribute)]`
   and fails on stable.
2. `scripts/coverage.sh`: build and run the tests with
   `-C instrument-coverage` in `target/coverage`, take the list of test
   binaries from the JSON messages of `cargo test --no-run`, for the
   two workspaces, and call the `llvm-profdata` and `llvm-cov` of the
   `llvm-tools` of the toolchain. It sets no `cfg(coverage)`.

Chosen: 2. It needs no tool beyond the toolchain, so `cargo-llvm-cov`
left the flake.

What gets measured: the test binaries, the code of the two workspaces
they link, and the `spython` that the cli tests start with
`cargo_bin!`, which is the instrumented build. A child that a signal or
a timeout kills loses its data. The builtins as wasm are not measured:
`compiler/build.rs` drops `RUSTFLAGS` before it builds them, and only
their native tests count. The report leaves out the code of the
standard library, of the dependencies, of `tests/` and of `target/`.

## The minimum

The first run, with `cargo llvm-cov` 0.6.13 on 009e3a2d, gave 92.85% of
47386 lines, but it read only the `spython` binary, as above. The run of
`make coverage` inside `nix develop -i`, from a clean `target`, covered
93.67% of the lines (3240 of 51185 missed), with the builtins, with 2400
tests passing and 186 ignored, in 24 minutes 29 seconds, and its build
took 26 GB of disk. That is above the 80% of the template, so the
minimum is 80% and needs no exception.

## Commits

1. `compiler: map the stdlib of CPython to Debian's in the tests`, and
   `ci: move the wasmtime of the compiler and wasm jobs to 51.0.0`.
2. `all: add a flake with the tools of the build and the tests`, with
   the flake rule in `AGENTS.md`, `nix develop` under "Commands", the
   CI exception, and the `PENDING.md` item for CI. Its checks run
   `nix develop -c make check`, `make test-rs` and `make wasm`, the
   build that has never run without the tools of this machine.
3. `all: add make coverage with a minimum of 80% of the lines`, with
   the coverage rule in `AGENTS.md`, and the command, its 80% minimum and
   its time under "Commands".

The last commit also runs `make test` and `make coverage` inside
`nix develop`.

## Decisions

- *Decided* (the user, 2026-12-12): Rust comes from `oxalica/rust-overlay`,
  with the version, the targets and the components in `flake.nix`.
- *Decided* (the user, 2026-12-12): nixpkgs is `nixos-26.11`, and its
  wasmtime 51.0.0 replaces the pin of 48.0.0. CPython 3.13.5 comes from
  a second input, `nixos-25.05`, after the 3.13.18 of 26.11 failed 30
  tests.
- *Decided* (the user, 2026-12-12): CI stays on the actions, as an
  exception, with an item in `PENDING.md` to move it to the flake.

## What landed

- `flake.nix` and `flake.lock`, with nixpkgs `nixos-26.11`, CPython
  3.13.5 from `nixos-25.05`, Rust 1.100.1 from `rust-overlay` with its
  wasm targets and `llvm-tools`, and `libffi`, which the link of
  `spython` needs. `make check` and `make test` pass in
  `nix develop -i`, and so did `make test-pygments`.
- The tests map the stdlib directory of CPython 3.13 to Debian's in
  every comparison with CPython, byte by byte.
- CI runs wasmtime 51.0.0.
- `make coverage`, through `scripts/coverage.sh`, with the minimum of
  80%; the last run covered 93.67% of the lines.
- The flake and coverage rules, the exceptions of CI and of
  `../pygments`, and the coverage command in `AGENTS.md`.

The review left two items in `PENDING.md`: running the Linux jobs of CI
in the flake, and one constant for the Debian stdlib directory that the
compiler and the tests write in several places. Two findings of the
review were left as they are: the mapping matches only `"<stdlib>/`,
and a program that prints that path itself is not a case a test can
hold; and the time and disk of `make coverage` stay in `AGENTS.md`,
since the rules ask "Project" for the time of a slow command.
