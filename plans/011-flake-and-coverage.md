# Plan: a flake for the build and a minimum line coverage

Status: draft

The agent template of the user gained two rules on 2026-12-12: a
`flake.nix` gives every tool the build and the checks need, and the
default tests reach a minimum line coverage, checked by a command of its
own. This plan brings the two rules to spython. The rest of `AGENTS.md`
already follows the template.

## What changes

- `AGENTS.md` gets the two rules word for word, the coverage command and
  its minimum under "Project", and an exception for the minimum.
- `flake.nix` and `flake.lock` give a dev shell with every tool the
  Makefile, the tests and CI use. `nix develop -c make check` and the
  test targets run in it with nothing else on the `PATH`.
- `make coverage` runs the tests of `make test-rs` under
  `cargo llvm-cov` and fails below the minimum.
- `PENDING.md` gets an item to raise the minimum to 80%.

## The tools

What the build, the checks and the tests call today, from the Makefile,
`.github/workflows/ci.yaml` and the `Command::new` of the tests:

| Tool | Used by | Version today | nixpkgs-unstable |
| --- | --- | --- | --- |
| rustc, cargo, clippy, rustfmt | everything | stable 1.100.1 | no wasm targets |
| targets `wasm32-wasip1`, `wasm32-unknown-unknown` | `make wasm`, `compiler/builtins` | | |
| deno | `test-wasm`, compiler tests | 2.x | 2.9.8 |
| wasm-opt (binaryen) | `make wasm` | 132 | 133 |
| wasmtime | compiler tests, `--backend=wasmgc` | 48.0.0, pinned | 51.0.1 |
| CPython 3.14 | annotation and pygments tests | 3.14 | 3.14.10 |
| CPython 3.13.5 | tests that compare with CPython 3.13 | 3.13.5, pinned | 3.13.18 |
| ruff | `make check` | any | 0.17.4 |
| cargo-llvm-cov | `make coverage` (new) | 0.6.13 | 0.9.4 |
| objcopy (binutils) | `make release` | | yes |
| git | `engine/build.rs`, pygments test | | yes |

`ty` is not on this list: the project checks programs with the fork of
ruff, inside the binary. The pygments test also needs the port in
`../pygments`, which stays outside the flake, as it is today.

## Options

### Where the Rust toolchain comes from

1. nixpkgs `rustc` and `cargo`. They have no standard library for the
   wasm targets, so `make wasm` and `compiler/builtins` fail.
2. `oxalica/rust-overlay`, with a `rust-toolchain.toml` that names the
   channel, the components and the two targets. rustup reads the same
   file, so a machine without nix gets the same toolchain.
3. `nix-community/fenix`. It does the same as 2, with a different
   format for the targets.

Chosen: 2, with `rust-toolchain.toml`, so the flake and rustup agree on
one file. It adds a flake input, which is a dependency, and the user
decides.

### The pinned versions

wasmtime is pinned at 48.0.0 because the tests use the `drc` collector
with `opt-level=0` after a wrong result of the `copying` collector in
48, and CI pins the same version. CPython 3.13.5 is pinned because 3.13.15
and later change the suggestion of a `NameError` in a module of many
names. nixpkgs-unstable has neither version.

1. A second nixpkgs input, at a commit that had each version.
2. An override of the version and the hash of the nixpkgs package.
3. Move to the versions of nixpkgs, and fix what changes in the tests.

Chosen: 2 for wasmtime, from the release binary of 48.0.0, which is
what CI installs. For CPython 3.13.5, 1, since an override of the
interpreter rebuilds it and its packages. The user decides.

### CI

1. Keep the actions of today, which install the same tools by hand.
2. Run each job of `ci.yaml` in `nix develop`, with
   `DeterminateSystems/nix-installer-action` and a cache action.

Chosen: 1 in this plan, and 2 as an item in `PENDING.md`. The Windows
and macOS jobs cannot run the same flake, and moving CI is a change of
its own.

### What the coverage measures

The default test command is `make test-rs`: `cargo test --workspace`
and the tests of `compiler/builtins`, which is a workspace of its own.
`cargo llvm-cov` measures the binaries the tests start, such as
`spython`, through `LLVM_PROFILE_FILE`.

1. Only the workspace, which is most of the code.
2. Both, with `cargo llvm-cov --no-report` in each and one
   `cargo llvm-cov report` that joins them.

Chosen: 2, so the command runs the same tests as `make test-rs`.

## The minimum

`make test-rs` has <MEASURED>% line coverage today, measured with
`cargo llvm-cov` 0.6.13 on <COMMIT>. That is the starting minimum, under
"Exceptions", and the item in `PENDING.md` raises it to 80%.

## Commits

1. `all: add rust-toolchain.toml with the two wasm targets`
2. `all: add a flake with the tools of the build and the tests`
3. `all: add make coverage with the minimum of today`
4. `all: bring the flake and the coverage rules to AGENTS.md`, with the
   exception and the `PENDING.md` items for CI and the 80%.

Each commit runs `make check` and `make test-rs` inside
`nix develop`, and the last one also runs `make test` and
`make coverage`.

## Open decisions

- The flake input for Rust, option 2 of the toolchain.
- How to pin wasmtime 48.0.0 and CPython 3.13.5.
- CI stays on the actions in this plan.
