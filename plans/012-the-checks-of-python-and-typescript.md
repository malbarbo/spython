# Plan: the checks of Python and TypeScript in make check

Status: draft

`AGENTS.md` asks for `ruff format`, `ruff check` and `ty check` on
Python code, and `deno fmt`, `deno lint` and `deno check` on TypeScript.
`make check` runs only the two formatters, so the other four checks have
never run. `PENDING.md` lists it. This plan adds them to `make check`
and fixes or silences what they find today.

## What runs today

Counted on 17e25ac0, inside `nix develop -i`, with ruff 0.17.4 of the
flake, ty 1.1.0 of nixos-26.11 (not in the flake) and deno 2.9.8:

| Directory | `ruff check` | `ty check` |
| --- | --- | --- |
| `lib/spython/` | 152 | 17 |
| `compiler/prelude/python/` | 182 | 249 |
| `compiler/tests/re/` | 22 | 16 |
| `engine/src/` (`doctest_runner.py` and its test) | 47 | 71 |
| `scripts/` | 2 | 0 |
| `examples/` | 0 | not run |

`deno lint wasm/ compiler/tests/wasi.ts` finds 5: two
`no-unversioned-import`, two `prefer-const` and one `no-control-regex`.
`deno check --config wasm/tests/deno.json` over `wasm/spython.ts`,
`wasm/tests/*.ts` and `compiler/tests/wasi.ts` passes; without the
config it cannot resolve the imports of `sinteract/`.

ruff 0.17 enables about 400 rules by default, and `ruff.toml` selects
none, so that is the set. What it finds:

- `lib/spython/`: 138 `PYI041` (`int | float`, which PEP 484 makes
  `float`), and 14 unused imports, import order and an unused `noqa`.
  All 152 have a safe fix.
- `compiler/prelude/python/`: 126 `F821`. The names are classes of the
  prelude, as `Set`, `List`, `Dict`, `Pattern` and `Match`, that a
  module uses without importing, since the compiler compiles the modules
  of the prelude together. Then 30 `UP031` (`%` formatting), and a few
  of `SIM102`, `FURB166`, `PLR0124`, `E722` and others.
- `engine/src/`: 35 `F821`. `doctest_runner_test.py` uses the names of
  `doctest_runner.py`, as `_sys`, `_Capture` and `_parse`, which the
  test runs in the same namespace. Then 4 `S102` (`exec`), 3 `BLE001`
  and 3 `UP031`.
- `compiler/tests/re/`: 8 `UP031`, 7 unused `noqa`, 6 `BLE001`.

What ty finds:

- `compiler/prelude/python/`: 126 `unresolved-reference`, the same names
  as `F821`, and 106 `import-not-found`, for
  `__spython_prelude__.intrinsics`. The package is named
  `__spython_prelude__` only inside the compiler, and its intrinsics are
  in `intrinsics.pyi`, beside the modules.
- `engine/src/`: 38 `unresolved-reference`, as for ruff, and 33
  `import-not-found`.
- `lib/spython/`: 9 `invalid-implicit-return-in-function-with-stub-body`
  and 7 `import-not-found`, for the native modules that the engine gives.
- `compiler/tests/re/`: 11 `import-not-found` and 4
  `missing-module-member`.

The programs under `cli/tests/` and `compiler/tests/probes/` stay out:
they are the input of tests, many of them wrong on purpose, and their
expected output depends on their text.

## Options

### What `ruff check` and `ty check` cover

1. The Python that the project writes and runs: `lib/spython/`,
   `compiler/prelude/python/`, `compiler/tests/re/`, `engine/src/` and
   `scripts/`, the same as `ruff format` plus three directories.
2. Only `lib/spython/` and `scripts/`, the code that runs in CPython or
   RustPython as is, and the prelude as an exception.

Proposed: 1. The prelude is the largest Python of the project, and a
check that skips it would leave most of the code out.

### The names that a module of the prelude does not import

1. An import in each module of what it uses, as `from
   __spython_prelude__.set import Set`. It changes the text the compiler
   compiles. Whether the compiler takes such imports, and whether they
   change the size of a program, has to be measured.
2. A `builtins` list in `ruff.toml` for the prelude (ruff has
   `lint.pyflakes.extend-generics`, not builtins per directory; check
   what exists) and an `intrinsics.pyi`-like stub of the shared names for
   ty.
3. `F821` and `unresolved-reference` off for the prelude, in
   `per-file-ignores` and in the ty config, with a comment that says why.

Proposed: 1 if the compiler takes the imports at no cost, else 3. A
check that turns off undefined names in the largest directory hides real
mistakes.

### How ty finds `__spython_prelude__`

1. A ty config (`[tool.ty]` in a `pyproject.toml`, or `ty.toml`) with
   an extra search path that names the package. A directory named
   `__spython_prelude__` does not exist, so it needs a link or a
   directory of its own; check what ty offers.
2. ty over the prelude off, as an exception.

To decide after checking ty's options.

### ty in the flake

ty is a new tool of the flake. nixos-26.11 has 1.1.0. The fork of ruff
under `malbarbo/` holds a ty too, inside the binary, but it has no
command line of its own.

Proposed: `pkgs.ty` from nixos-26.11. The user decides, since it is a
new tool.

### The rules of ruff

1. The default set of ruff 0.17, with each rule that does not fit the
   project turned off in `ruff.toml` with a comment, such as `UP031` if
   `%` stays in the prelude because the compiler lowers it.
2. A small `select`, as `E`, `F`, `I` and `B`.

Proposed: 1. It follows the template, which says nothing of a smaller
set.

## Commits

Each fix of old findings is a commit of its own, before the commit that
adds the check, as the rules ask. Sketch:

1. `lib: apply the safe fixes of ruff check to lib/spython`
2. One commit per directory for the rest of ruff, with the rules turned
   off in `ruff.toml` in the commit that needs it.
3. `wasm: fix what deno lint finds`
4. `all: run ruff check and deno lint and deno check in make check`
5. The ty commits, after the decisions above: the config, the fixes per
   directory, then `all: run ty check in make check`, with ty in the
   flake.

A fix in the prelude changes the compiled wasm; the commit runs the size
gates of the compiler and `make test`, and a change in size goes in its
message.

## Decisions

Open: the three options above that the user decides, one at a time.
