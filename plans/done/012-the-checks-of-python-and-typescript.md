# Plan: the checks of Python and TypeScript in make check

Status: done on 2026-12-13, last commit 3ca9008f, from 856bd109.
Reviewed: a subagent ran each tool
again, checked the options of ruff 0.17.4 and ty 1.1.0 by running them,
and read how the compiler names the prelude. It found that the undefined
names of the prelude are classes used above their definition, which
Python 3.14 takes, added the Python version per directory, a way for ty
to find `__spython_prelude__`, the test of the doctest runner, the ty
findings of `lib/spython/`, the pins of CI, the `deno lint` command, and
`examples/` and the format of 7 files to the scope. Then the user
decided the open options one at a time, as "Decisions" lists: one Python
version, 3.14, for every directory, in place of the version per
directory, and the rename of the prelude directory for ty.

`AGENTS.md` asks for `ruff format`, `ruff check` and `ty check` on
Python code, and `deno fmt`, `deno lint` and `deno check` on TypeScript.
`make check` runs only the two formatters, so the other four checks have
never run. `PENDING.md` lists it. This plan adds them to `make check`
and fixes or silences what they find today.

## What runs today

Counted on cea79089, inside `nix develop -i`, with ruff 0.17.4 and
deno 2.9.8 of the flake, and ty 1.1.0 of nixos-26.11 (not in the flake;
the nixpkgs that `flake.lock` pins has the same 1.1.0). ruff and ty ran
with no config of their own beyond today's `ruff.toml`, so ruff took its
default `target-version`, `py311`:

| Directory | `ruff check` | `ty check` | `ruff format --check` |
| --- | --- | --- | --- |
| `lib/spython/` | 152 | 17 | in `make check`, clean |
| `compiler/prelude/python/` | 182 | 249 | in `make check`, clean |
| `compiler/tests/re/` | 22 | 16 | 4 files to reformat |
| `engine/src/` | 47 | 71 | 2 files to reformat |
| `scripts/` | 2 | 0 | clean |
| `examples/` | 0 | 1 | 1 file to reformat |

`engine/src/` holds three Python files: `doctest_runner.py`,
`doctest_runner_test.py` and `re.pyi`, the stub of `re` that the
checker gives a program of the wasmgc backend.

`deno lint wasm/ compiler/tests/wasi.ts` checks 6 files and finds 5:
two `no-unversioned-import` (`jsr:@std/assert` in
`wasm/tests/sinteract_test.ts` and `wasm/tests/wasm_test.ts`), two
`prefer-const` (`wasm/spython.ts` and `wasm/tests/wasm_test.ts`) and one
`no-control-regex` (`wasm/tests/wasm_test.ts`). With `--config
wasm/tests/deno.json` it also finds two `no-import-prefix` on the same
two imports, 7 in all, but only when the files are named: given the
directory `wasm/`, it checks only the 4 files of `wasm/tests/` and skips
`wasm/spython.ts`. `deno check --config wasm/tests/deno.json` over
`wasm/spython.ts`, `wasm/tests/*.ts` and `compiler/tests/wasi.ts`
passes; without the config it finds 6 errors, since it cannot resolve
the imports of `sinteract/`. With the config it reads `sinteract/` from
`raw.githubusercontent.com`, so it needs the network or the cache of
deno, as `make test-wasm` already does.

ruff 0.17 enables 407 rules by default (`ruff check --show-settings`),
and `ruff.toml` selects none, so that is the set. What it finds:

- `lib/spython/`: 138 `PYI041` (`int | float`, which PEP 484 makes
  `float`), 8 `F401` (unused import), 5 `I001` (import order) and 1
  `RUF100` (unused `noqa`). All 152 have a safe fix.
- `compiler/prelude/python/`: 126 `F821`. Each name is a class defined
  further down in the same module, used in an annotation above it, as
  `def keys(self) -> DictKeys[K, V]` in `dict.py` before `class
  DictKeys`, or `Set` in the methods of `class Set` itself. None of the
  126 comes from another module. Then 30 `UP031` (`%` formatting), 6
  `SIM102`, 4 `FURB166`, 4 `I001`, 3 `PLR0124`, 2 `E722`, 2 `PLC0206`,
  2 `PLR1730`, and one each of `PLR1716`, `UP035` and `PLE0309`.
- `engine/src/`: 35 `F821`, all in `doctest_runner_test.py`, the names
  of `doctest_runner.py`, as `_sys`, `_Capture` and `_parse`. The test
  in `engine/src/run.rs` runs the text of the runner and the text of the
  test as one script. Then 4 `S102` (`exec`), 3 `BLE001`, 3 `UP031`, 1
  `FURB188` and 1 `I001`.
- `compiler/tests/re/`: 8 `UP031`, 7 unused `noqa`, 6 `BLE001` and 1
  `S110`.
- `scripts/`: 1 `SIM102` and 1 `EXE001`, a shebang in
  `find_stdlib_deps.py`, which git does not mark executable.

With `target-version = "py314"` the 126 `F821` of the prelude go away,
since Python 3.14 evaluates annotations late (PEP 649), and ruff finds
56 in the prelude. `lib/spython/` then gets 6 `UP037` (quoted
annotations in `world.py`), 158 in all. The other directories do not
change.

What ty finds:

- `compiler/prelude/python/`: 126 `unresolved-reference`, the same names
  as `F821`; 106 `import-not-found`, for `__spython_prelude__` and its
  modules; 7 `invalid-explicit-return`, 4 `invalid-implicit-return`, 1
  `not-iterable` and 5 `unused-ignore-comment`. The package is named
  `__spython_prelude__` only by the compiler and the checker
  (`compiler/prelude/src/lib.rs`), and its intrinsics are in
  `intrinsics.pyi`, beside the modules. With Python 3.14 and the
  package found, as "How ty finds `__spython_prelude__`" says, ty finds
  nothing in the prelude: the other 17 came from the types that ty
  could not read.
- `engine/src/`: 38 `unresolved-reference` in `doctest_runner_test.py`,
  as for ruff, and 33 `import-not-found`: 31 in `re.pyi`, for
  `__spython_prelude__.re` and `__spython_prelude__.re_constants`, which
  the package path resolves, and 2 for `_spython_ffi` in
  `doctest_runner.py`.
- `lib/spython/`: 9 `invalid-implicit-return-in-function-with-stub-body`
  (the declarations under `if TYPE_CHECKING:` in `color.py` and
  `font.py`, with `...` as body), 7 `import-not-found` for the native
  modules that the engine gives (`_spython_image`, `_spython_display`,
  `_spython_ffi`), and 1 `missing-attribute` (`builtins._` in
  `system.py`). Each of the 8 lines already has a `# type:
  ignore[...]`, which ty 1.1.0 does not honour: it takes a bare `# type:
  ignore` and a `# ty: ignore[rule]`, not `# type: ignore[rule]`.
- `compiler/tests/re/`: 11 `import-not-found` (10 for
  `__spython_prelude__`, 1 for `_sre`), 4 `missing-module-member`
  (`re._compiler` and `re._parser`) and 1 `invalid-assignment`. With the
  package path the 10 go away, but 9 new ones come: these scripts run
  the prelude in CPython with the `intrinsics.py` of their own
  directory, which has `Stopped`, `OutOfSteps`, `steps` and an `I32`
  with a `value`, and ty reads `intrinsics.pyi` instead. 15 in all.
- `examples/`: 1 `import-not-found` for `spython`, which goes away with
  `lib` as a search path.

The programs under `cli/tests/` and `compiler/tests/probes/` stay out:
they are the input of tests, many of them wrong on purpose, and their
expected output depends on their text. `docs/theme-toggle.html` has a
script inside the HTML, which `deno lint` does not read; it stays out.

## Options

### What `ruff check` and `ty check` cover

1. The Python that the project writes and runs: `lib/spython/`,
   `compiler/prelude/python/`, `compiler/tests/re/`, `engine/src/`,
   `scripts/` and `examples/`. `ruff format` covers only the first two
   today, so it grows to the same set, and the 7 files it would change
   are formatted first.
2. Only `lib/spython/` and `scripts/`, the code that runs in CPython or
   RustPython as is, and the prelude as an exception.

Proposed: 1. The prelude is the largest Python of the project, and a
check that skips it would leave most of the code out.

### The Python version

The checker reads a program and the prelude as Python 3.14
(`SupportedPythonVersion::Py314` in `engine/src/check.rs`), and the
RustPython of the fork says 3.14 and compiles `__annotate__` (PEP 649).
CPython 3.13 runs `compiler/tests/re/` (the flake's `PYTHON` and the
pin of CI), with `from __future__ import annotations` put before each
module of the prelude, and runs `scripts/`. ruff formats for the target
version too: at `py314` it rewrites `except (SyntaxError,
UnicodeDecodeError):` in `scripts/find_stdlib_deps.py` as `except
SyntaxError, UnicodeDecodeError:` (PEP 758), which CPython 3.13 does
not parse.

1. ruff: `target-version = "py313"` in `ruff.toml` and
   `per-file-target-version` with `"compiler/prelude/python/**" =
   "py314"` (the option exists in ruff 0.17.4), and the same for
   `lib/spython/**` and `engine/src/**` if RustPython takes all of 3.14.
   ty: `python-version = "3.14"` in `[environment]`, for every
   directory, since a ty `[[overrides]]` takes `rules` and `analysis`
   but not `environment`. ty then does not flag an annotation that
   names a class defined further down in `compiler/tests/re/` or
   `scripts/`, which CPython 3.13 would fail on.
2. `py314` everywhere, for ruff and ty.

Proposed: 1. The version of each directory is the one of the Python
that runs it, and a 3.14 rewrite in `scripts/` would break it.

Decided by the user: 2, one version for the whole tree. In the scope
only two `except` have a parenthesized tuple, in
`scripts/find_stdlib_deps.py` and in `compiler/tests/re/match_codes.py`,
which the test `re_match` runs in CPython 3.13.5. Checked: at `py314`
`ruff format` rewrites `except (ValueError, KeyError):` as `except
ValueError, KeyError:`, and `ruff check` says nothing. A commit of its
own writes the two in a form the formatter leaves alone, before the
version changes. The risk stays: a new parenthesized `except` in a file
that CPython 3.13 or RustPython runs would be rewritten into a form it
cannot parse, and no check flags it; in `compiler/tests/re/` a test
fails, in `scripts/` only a run does.

### The names that a module of the prelude uses before their class

The 126 names are classes of the same module, so the plan's first idea,
an import of each from its module, does not apply: a module would
import itself. The prelude modules already import what they take from
each other, as `from __spython_prelude__.iterators import Iter` in
`set.py`, and the compiler compiles those imports. With Python 3.14 as
above, ruff and ty find none of the 126, and nothing is silenced.

Proposed: no change in the prelude; the version settles it. This
replaces the three options of the draft (imports, a `builtins` list,
`F821` off), which assumed the names came from other modules.

### How ty finds `__spython_prelude__`

ty has `[environment] extra-paths`, a list of directories searched
before the standard library. It needs a
directory that holds a directory named `__spython_prelude__`, and none
exists. Checked with a link in a scratch directory,
`__spython_prelude__ -> compiler/prelude/python`, passed as
`--extra-search-path`: ty resolves the package and the intrinsics from
`intrinsics.pyi`, and finds nothing in the prelude. A path that holds
`engine/src/` would not do: its `re.pyi` would then stand for `re` in
every file, as ty showed in a run.

1. A link in the repository, `compiler/prelude/__spython_prelude__ ->
   python`, and `extra-paths = ["compiler/prelude", "lib"]`. A checkout
   on Windows without links gets a text file there; no Windows job
   runs ty.
2. Rename `compiler/prelude/python/` to
   `compiler/prelude/__spython_prelude__/`, which changes the
   `include_str!` paths of `compiler/prelude/src/lib.rs`, the
   `Makefile`, `AGENTS.md` and the callers of the scripts of
   `compiler/tests/re/`, and needs no link.
3. The `Makefile` makes the link under `target/` before ty runs, and
   `extra-paths` names it.
4. ty over the prelude off, as an exception.

Decided by the user: 2. The directory takes the name that the compiler
already gives the package, there is no link, and ty run by hand finds
the package as `make check` does. `extra-paths = ["compiler/prelude",
"lib"]`. The rename is a commit of its own, with every path that names
the directory.

### Where the ty config lives

The project has no `pyproject.toml`, and `[tool.ty]` lives only there,
so the config is a `ty.toml` at the root, which ty finds by itself.
The options it needs exist in ty 1.1.0 and were run: `[environment]
python-version` and `extra-paths`, `[src] include` (the directories
of the first option above), and `[[overrides]]` with `include` and
`[overrides.rules]`. In the runs above, made outside the flake, ty also
searched the `site-packages` of the system's Python; inside the flake
it must find only the flake's, which the commit checks.

### The test of the doctest runner

`doctest_runner_test.py` is not imported: the test
`the_doctest_runner_passes_its_tests` in `engine/src/run.rs` runs
`DOCTEST_RUNNER` and the test as one text, so the test uses the
runner's globals, and the loop at its end calls each `test_*`.

1. Before the tests, `from typing import TYPE_CHECKING` and `if
   TYPE_CHECKING:` with `from .doctest_runner import _Capture, _sys,
   ...`, the names the test uses. ty resolves `.doctest_runner` beside
   the file (checked in a run, with the right types), the import never
   runs, and ruff takes the names; ruff then asks `TC004` on the import,
   which gets a `noqa` with the reason on that line.
2. `F821` and `unresolved-reference` off for this one file, in
   `per-file-ignores` and a ty override. `AGENTS.md` forbids silencing
   a whole module, so this is an exception to add.
3. Run the test as a module that imports the runner, with a change in
   `run.rs`.

Proposed: 1. It silences one line, not the file, and a wrong name in
the test still fails both checks. Decided by the user: 1.

### The findings of `lib/spython/` under ty

The 8 lines with `# type: ignore[...]` change to `# ty: ignore[rule]`,
one line each, as the rules ask. The 9 declarations with `...` bodies
are a choice: a `.pyi` of the native module (`_spython_image.pyi`) in
place of the `if TYPE_CHECKING:` classes, or a `# ty: ignore` on each.
To decide when the commit is written.

### ty in the flake and in CI

ty is a new tool of the flake. nixos-26.11 has 1.1.0, and the
nixpkgs that `flake.lock` pins already has it, so `flake.lock` does
not change. The fork of ruff under `malbarbo/` holds a ty too, inside
the binary, but it has no command line of its own.

CI runs `make check` with `pip install ruff`, the latest, and
`denoland/setup-deno` at `2.x`. The default rules of ruff change between
versions, so a new ruff in CI could fail a clean tree. The commit that
adds the checks pins `ruff==0.17.4` and installs `ty==1.1.0` in
`.github/workflows/ci.yaml`.

Proposed: `pkgs.ty` from nixos-26.11, and the pins in CI. The user
decides, since it is a new tool. Decided by the user: as proposed.

### The rules of ruff

1. The default set of ruff 0.17, with each rule that does not fit the
   project turned off in `ruff.toml` with a comment, such as `UP031` if
   `%` stays in the prelude because the compiler lowers it.
2. A small `select`, as `E`, `F`, `I` and `B`.

Proposed: 1. It follows the template, which says nothing of a smaller
set. Decided by the user: 1.

A rule turned off for a directory with `per-file-ignores` is off for
whole modules, which `AGENTS.md` forbids ("Never on a whole module or
crate"); such a line needs the user's yes as an exception. A rule that
does not fit the project at all is turned off for the whole tree in
`[lint] ignore`, which is the choice of the rule set, not a silence.

### The command of `deno lint`

`deno lint --config wasm/tests/deno.json wasm/spython.ts wasm/tests/
compiler/tests/wasi.ts`, the files named, so `wasm/spython.ts` is not
skipped, and the config that `deno check` and `make test-wasm` use.

## Commits

Each fix of old findings is a commit of its own, before the commit that
adds the check, as the rules ask. Sketch:

1. The two parenthesized `except` written in a form that `ruff format`
   at `py314` leaves alone.
2. `all: set the Python version of ruff to 3.14`, `target-version =
   "py314"` in `ruff.toml`.
3. `all: format compiler/tests/re, engine/src, scripts and examples`,
   the 7 files, before `ruff format` covers them.
4. `lib: apply the safe fixes of ruff check to lib/spython`
5. One commit per directory for the rest of ruff, with the rules turned
   off in `ruff.toml` in the commit that needs it.
6. `wasm: fix what deno lint finds`
7. `all: run ruff check, deno lint and deno check in make check`, which
   also grows the scope of `ruff format` and pins ruff in CI.
8. The ty commits: `compiler: rename the prelude directory to
   __spython_prelude__`, then `ty.toml`, the fixes per directory, then `all: run ty check in make
   check`, with ty in the flake and in CI in that same commit.

A fix in the prelude changes the compiled wasm; the commit runs the size
gates of the compiler and `make test`, and a change in size goes in its
message. A fix in `lib/spython/` or `engine/src/` runs `make test`,
since RustPython runs that code.

## Decisions

Decided by the user, one at a time, on 2026-12-13:

- The scope: the six directories, and `ruff format` grows to the same
  set.
- The Python version: 3.14 for the whole tree, in ruff and ty, with the
  two parenthesized `except` rewritten first.
- The package path of ty: rename `compiler/prelude/python/` to
  `compiler/prelude/__spython_prelude__/`.
- The test of the doctest runner: the import under `if TYPE_CHECKING:`,
  with a `noqa` for `TC004`.
- ty in the flake as `pkgs.ty`, and `ruff==0.17.4` and `ty==1.1.0`
  pinned in CI.
- The rules of ruff: the default set, with tree-wide ignores, each with
  its reason; a `per-file-ignores` comes back to the user as an
  exception.

Left to the commit: the `.pyi` or the `# ty: ignore` lines for the 9
stub bodies of `lib/spython/`, and the form of the two `except`.

## What landed

- `make check` runs `ruff format --check` and `ruff check` on
  `PYTHON_DIRS`, `ty check` with the `[src]` of `ty.toml`, and
  `deno fmt --check`, `deno lint` and `deno check` on the TypeScript.
  The flake has `pkgs.ty` 1.1.0, and CI pins `ruff==0.17.4` and
  `ty==1.1.0`. ruff and ty read Python 3.14 everywhere.
- The prelude directory is `compiler/prelude/__spython_prelude__/`, the
  name of its package, so ty finds it through `extra-paths`.
- The 9 stub bodies of `lib/spython/` became stubs of the native modules:
  `lib/_spython_image.pyi`, `_spython_display.pyi` and `_spython_ffi.pyi`.
  The checker of a program reads them too; `spython_lib::modules` leaves
  out the stub of a module the program has beside it, so such a file gets
  `shadowed-module`, and an import of a native module gets
  `unavailable-module`.
- No `ty: ignore` was added. The fixes went to the cause: the stubs, the
  scripts of `compiler/tests/re` that import `intrinsics` by its own name,
  `mock.patch.object` in `parse_trace`, `vars(builtins)["_"]` in
  `system.py`, and an override of `ty.toml` that allows the unresolved
  imports `_sre`, `re._compiler` and `re._parser` in `compiler/tests/re`
  alone, since typeshed has no types for them.
- ruff runs its default set with tree-wide ignores, each with its reason
  in `ruff.toml`: `PYI041`, `PLC0414`, `UP031`, `S102`, `BLE001`, `E722`
  and `UP035`. The rest of the suppressions are inline, each with its
  reason: the NaN tests `x != x`, `min_of` and `max_of`, the `__hash__`
  of `re.Pattern`, the `TC004` of the test of the doctest runner, and the
  five raises of the prelude that ty does not take as `BaseException`.
- The re fuzz test that runs at its time limit went to `PENDING.md`.
