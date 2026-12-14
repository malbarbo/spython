# Plan: the leaf modules of the standard library

Status: draft.

The user decided on 2026-12-14 that spython is a Python compiler of
general use, no longer a language for students, and that the next target
is to compile the Python code of the standard library of CPython, with
small changes where they are needed. The same day the user chose where to
start: the leaf modules, those that need no module written in C that we
lack, in a copy with type annotations. What the copies cannot express
with types says which dynamic features the compiler needs, and the
project then moves to a mix: the types of the code, of typeshed and of
inference where they exist, and dynamic values for the rest. This plan
covers the leaf modules and ends with that report.

## What was measured

On 2026-12-14, on the library of the CPython 3.13.5 of the flake, the
version the compiler follows:

- 423 of the 19833 parameters of its 184 pure Python modules have an
  annotation (2%). `idlelib`, `tkinter` and `turtle` are in the count.
- The stubs of typeshed describe 6750 of 13143 functions (51%), matched
  by qualified name, without `idlelib`, `tkinter`, `turtle`, `ensurepip`
  and `pydoc_data`. The rest are private, nested, or missing from them.
- `spython check --backend=wasmgc` on 27 modules accepted `keyword`
  alone. Most errors are missing annotations; then come the lints of
  style, as `invalid-function-name`, and imports that do not resolve.
- `colorsys`, with the annotations of typeshed, those of `_v` by hand and
  an `assert False` at the end of `hsv_to_rgb`, gave the output of CPython
  in two calls.
- `textwrap`, with its types, stopped at `**kwargs: Any`, then at
  `text.translate(...)`, then at `re.compile(...).split` or a method like
  it read as a value. It was not seen running.
- CPython replaces part of these modules with C, and the two differ:
  `heappop([])` raises "index out of range" in C and "pop from empty
  list" in Python, `heappush(heap=[], item=1)` is a `TypeError` in C
  alone, and a C function has no frame in the traceback.

## The modules

| Module | Lines | Needs | In C in CPython |
| --- | --- | --- | --- |
| `keyword` | 64 | | |
| `colorsys` | 166 | | |
| `bisect` | 118 | | the four functions (`_bisect`) |
| `heapq` | 603 | | `heappush`, `heappop`, ... (`_heapq`) |
| `stat` | 207 | | all (`_stat`) |
| `operator` | 467 | | nearly all (`_operator`) |
| `textwrap` | 497 | `re` | |
| `html`, `html.entities` | 2645 | `re` | |
| `_markupbase`, `html.parser` | 870 | `re`, `html` | |
| `graphlib` | 250 | `types.GenericAlias` | |
| `string` | 309 | `re`, `_string`, `collections.ChainMap` | `_string` |
| `json` | 1240 | `re`, `codecs` | `scanstring`, the scanner, the encoder (`_json`) |

Left out, with the reason: `token` (fills `__all__` from `globals()`, and
its one user is `tokenize`), `numbers` and `abc` (a metaclass), `copyreg`
(serves `pickle`), `linecache` and `fnmatch` (`os`), `shlex`
(`collections.deque`, `io`, `os`), `quopri` (`bytes`), `nturl2path` and
`__future__` (no use here).

## How a module of the library works

### A module of the program, not of the prelude

`re` and `sys` live in the prelude, and the compiler names them in
`LIBRARIES`, `MODULES`, `imported.rs` and `library.rs`. A module of this
plan is an ordinary module instead, found, loaded, typed and lowered by
the code that serves a module beside the program (`modules.rs`), so a
new module adds a file and no Rust.

- The files live in `compiler/library/`, with the paths of CPython, as
  `compiler/library/json/decoder.py`, and the `LICENSE` of CPython beside
  them. A crate `library`, like `prelude`, lists them in `FILES`.
- `spython_lib::write_into` writes them for the wasmgc backend in a
  directory of `extra-paths` of their own, which ty reads before its
  typeshed. A module that the program has beside it is left out, as
  `modules(backend, beside)` does for `re`.
- `module_source` in `compiler/src/lower/modules.rs` takes a file of that
  directory besides a first-party one, with the path of `lib_path!`, as
  `/usr/lib/python3.13/json/decoder.py`. The refusals made for a file of
  the program, as the name of a module that CPython loads, do not apply.
- `available_modules` in `engine/src/checker.rs` takes the names from
  `FILES` for the wasmgc backend.
- The engine does not lint these files when it checks a program:
  `visit_module` takes only first-party files. A test checks them once,
  with the rules the compiler needs and without those of style.

### The changes that a copy may have

A copy is the file of 3.13.5 with:

1. annotations, and the type parameters of a `def` or a `class`;
2. lines added for types alone: imports of `typing`, and overloads;
3. each other change, marked by a comment `# spython: <category>` on the
   line, where the category is one of a fixed list, as `star-import`,
   `getattr`, `kwargs`, `unreachable` or `left-out`.

`scripts/check_library.py`, run by `make check`, compares each copy with
the file of the Python of the flake: without the annotations, the added
lines and the marked statements, the two syntax trees are the same. It
also writes the table of the marks by category, which is the report that
this plan ends with. The formatters and the lints stay off the directory,
as for any vendored code; `ty check` reads it.

A name that stays out, as `operator.methodcaller` may, is in the table
`LEFT_OUT` with its reason, and the check of a program that reads it says
so. It is never silently absent.

### Tracebacks

A frame shows the line of CPython, not of the copy:

- the number does not count the lines added for types. The comment
  `# cpython: <number>` after a block of added lines says the number of
  the next line, and the script checks it;
- the text is the line without its annotations, and the marks under it
  move with it. The compiler knows the ranges of the annotations from the
  syntax tree.

### The parts in C

The result to match is the one of `import heapq` in CPython, with its C.
The functions in C go to modules named as in CPython, `_bisect.py`,
`_heapq.py`, `_stat.py`, `_operator.py`, `_json.py` and `_string.py`,
written by us from the C code. Their frames do not show, as those of the
prelude, and their errors have the text of C. `heapq.py` then imports
them as CPython does, and loses the `def`s that the import replaces, with
a mark.

## Steps

Each module is one commit, or more when the compiler has to learn
something first: that goes in a commit of its own before it, with its
test. A module is done when the calls of its test give the output of
CPython 3.13 (`same_as_cpython`), errors included. The calls come from
`Lib/test/test_<module>.py`, written as a program that prints, since
`unittest` does not compile.

Wave 1, the mechanism:

1. `compiler/library/` with `keyword`, the crate, the directory in
   `extra-paths`, the resolver of the compiler and the list of available
   modules.
2. `scripts/check_library.py` in `make check`.
3. `colorsys`, with the line and the text of a frame without the
   annotations.

Wave 2, the modules that CPython has in C: `_bisect` and `bisect`,
`_heapq` and `heapq`, `_stat` and `stat`, `_operator` and `operator`.

Wave 3, the modules of text: `textwrap`, `html` and `html.entities`,
`_markupbase` and `html.parser`, `graphlib`, `string`.

Wave 4: `json`.

Wave 5, the report: the table of the marks, what each one stands for in
the rest of the library (counted by the script over its files), and a
draft of the plan of the dynamic values.

A step stops and asks the user when a module needs a third of its
functions changed beyond the types, or a new feature of the language that
takes more than a few commits. The module then waits for the plan of the
dynamic values.

At the end of each wave: `make check`, `make test`, `make coverage`,
`/code-review medium` and `/simplify`, as the rules say. Wave 1 measures
the time of `spython check` and the size of the binary before and after,
since every check writes the files of the library.

## Options

### Where the modules live

- (a) In the prelude, as `re`. Each one needs code in the compiler for
  its names, and its frames come from tables written by hand.
- (b) As modules of the program, in a directory of their own. Chosen: the
  path exists, and it is the one that serves a whole library.

### A copy, or the original with stubs

- (a) An annotated copy, checked against the original. Chosen by the user.
- (b) The file of CPython untouched, with the types in a `.pyi` beside
  it. A stub has no types for what is inside a function, and the checker
  reads the stub or the file, not both.

## Out of scope

- An `int` over 31 bits. `json.loads('12345678901')` stops the program
  with the limit, as an `int` literal does today. It is the next large
  decision after this plan.
- `bytes`: `json.loads` takes a `str` alone, and `quopri` waits.
- `unittest`, and the tests of CPython as they are.
- The rustpython backend, whose available modules do not change.

## Open decisions

1. `AGENTS.md`, the README and the help of the CLI say that spython is a
   version of Python for students. Whether this plan changes the text of
   `AGENTS.md` now, and the README and the help at a release, or all
   together later. The plan takes the first.
2. The lints that the checker applies to a program at level 5, as a
   missing annotation or the style of a name. The plan leaves them as they
   are for the code of a user, and only the library escapes the ones of
   style; code of general use needs them split, which fits the plan of the
   dynamic values.
3. Plan 013: whether it closes after wave 4, with waves 5 to 7 and its
   open decisions in `PENDING.md` to be weighed again for general use. The
   plan takes that.
