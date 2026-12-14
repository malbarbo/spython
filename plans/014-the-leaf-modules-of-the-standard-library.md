# Plan: the leaf modules of the standard library

Status: draft again since 2026-12-14, to be rewritten and reviewed.

The user did not approve the annotated copies below, and gave the rule for
the next draft: the files of CPython change as little as possible, the types
come from typeshed wherever it has them, with corrections to typeshed where
it needs them, and a module that asks for many changes is a question about
where they come from, which may be the compiler.

Measured the same day for that draft, with the typeshed of our fork of ruff
(dfe5014) and CPython 3.13.5:

- typeshed has a signature for 170 of the 209 functions and methods of the
  modules of this plan. The other 39 are almost all private.
- A script put those signatures in the files of CPython, and ty 1.1.0
  checked them. `textwrap`, `graphlib`, `json.encoder`, `json.scanner` and
  `keyword` had no error. The errors of the others come from:
  - typeshed, to correct there: `report: bool` with a default of `1`,
    `rawdata`, `handle_decl` and `handle_comment` missing from
    `ParserBase`, the private functions of `_heapq`, the `LiteralString`
    of `string`;
  - the checker: a parameter that gets a value of another type, as `s =
    s.group(1)`, is an error since the annotation of typeshed counts as a
    declaration, and it only describes what a caller passes;
  - the checker or the compiler: `.end()` of a match that may be `None`,
    and the end of `hsv_to_rgb`, which no call reaches;
  - generic functions with overloads: almost every error of `bisect` and
    `heapq`.
- ty resolves a module to its stub or to its real file
  (`resolve_module` and `resolve_real_module` in `ty_module_resolver`),
  and the compiler asks only for the first. So a program can be checked
  against typeshed while the compiler reads the file of CPython, whose
  parameters take the types of the stub. The parameters are typed in
  `infer_parameter_definition`, in our fork.

What follows is the draft that was not approved.

Reviewed: a subagent checked the mechanism against the code of the
engine, the compiler and ty. It found that ty never resolves `_heapq` and
the other names in C from our files, which gave them names of our own,
and that the compiler refuses a generic function outside the prelude. It
also moved the line numbers of a frame into the marks, kept the
annotations off the lines that a traceback shows, and added the places
that take a module of the library for a file of the program. A second
subagent ran an annotated copy of each module but `colorsys` against
CPython: it wrote the tables of refusals, found the overloads that serve
`bisect` and `heapq` without a generic function, ordered the waves by
what runs today, and took `operator` and `graphlib` out of them. The main
session ran the form of the overloads, the refusal of a method as a value
and the crash of `Unpack` again, with the same results.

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
  it read as a value.
- CPython replaces part of these modules with C, and the two differ:
  `heappop([])` raises "index out of range" in C and "pop from empty
  list" in Python, `heappush(heap=[], item=1)` is a `TypeError` in C
  alone, and a C function has no frame in the traceback.

The second review put an annotated copy of each module under another
name, as `mod_heapq.py`, beside a small program, and ran both with the
wasmgc backend of commit 270976a9 and with CPython 3.13.5. The code in C
was left out, so both ran the Python of the copy. The lints of style
apply to such a copy, and each one was worked around. "Changed" counts
the functions and methods whose syntax tree is not the one of CPython
after the annotations go, without those nested in others:

| Module | Ran with the output of CPython | Changed |
| --- | --- | --- |
| `keyword` | no, the two names it gives are refused | - |
| `bisect` | yes, on `int`, `str`, tuples and objects of the program | 0 of 4 |
| `heapq` | yes, with `merge` written again | 3 of 15 |
| `stat` | yes, with two constants out | 0 of 13 |
| `operator` | no | 31 of 51 functions have an operator with no type |
| `textwrap` | yes, with no `**kwargs` | 7 of 14 |
| `html`, `html.entities` | yes | 1 of 3 |
| `_markupbase` | yes | 6 of 14 |
| `html.parser` | yes, with `goahead` cut in two | 3 of 26 |
| `graphlib` | yes, with `str` as the type of every node | 1 of 11 |
| `string` | yes, with the pattern of `Template` written by hand | 5 of 17 |
| `json.decoder` | yes | 8 of 9 |
| `json.scanner` | yes | 1 of 1 |
| `json.encoder` | yes, with `check_circular=False` | 4 of 7 |
| `json` | yes, with no `**kw` and no `bytes` | 5 of 5 |

The two constants of `stat` are `SF_SETTABLE` and `SF_DATALESS`, which
do not fit in the `int`. Most of the changes come from a few refusals,
in the table below, and go away when the compiler learns them.

## The modules

| Module | Lines | Needs | In C in CPython |
| --- | --- | --- | --- |
| `keyword` | 64 | | |
| `colorsys` | 166 | | |
| `bisect` | 118 | | the four functions (`_bisect`) |
| `heapq` | 603 | | 8 of its 15 functions (`_heapq`), not `merge`, `nsmallest` and `nlargest` |
| `stat` | 207 | | all (`_stat`) |
| `operator` | 467 | `builtins`, `functools.partial` | all (`_operator`) |
| `textwrap` | 497 | `re` | |
| `html`, `html.entities` | 2645 | `re` | |
| `_markupbase`, `html.parser` | 870 | `re`, `html` | |
| `graphlib` | 250 | `types.GenericAlias` | |
| `string` | 309 | `re`, `_string`, `collections.ChainMap` | `_string` |
| `json` | 1240 | `re`, `codecs` | `scanstring`, the scanner, the encoder of a whole text and the two of a string (`_json`) |

Left out, with the reason: `token` (fills `__all__` from `globals()`, and
its one user is `tokenize`), `numbers` and `abc` (a metaclass), `copyreg`
(serves `pickle`), `linecache` and `fnmatch` (`os`), `shlex`
(`collections.deque`, `io`, `os`), `quopri` (`bytes`), `nturl2path` and
`__future__` (no use here).

### What the compiler refuses

Each message comes from a run. The compiler stops at the first refusal,
so the next ones were found after a change that took the first one out.

| Message | Code | Modules |
| --- | --- | --- |
| "a method of this type as a value" | `frozenset(kwlist).__contains__`, `re.compile(...).match`, `chunks.append`, `rawdata.startswith`, `_CONSTANTS.__getitem__`, `float.__repr__` | `keyword`, `textwrap`, `_markupbase`, `html.parser`, `json` |
| "a method of a value of a Protocol as a value" | `it.__next__` | `heapq` (`merge`), `graphlib` |
| "this def", "a generic class", "a generic Protocol" | `def f[T]`, `class C[T]`, `class P[T](Protocol)` | `graphlib`, `operator` |
| "a parameter of this type" | a `TypeVar`, `SupportsAbs[int]`, `dict[object, object]` | `graphlib`, `operator`, `json` |
| "a call of a function value with these arguments" | `insort = insort_right`, then `insort(xs, 5, key=f)` | `bisect` |
| "a key of this type" | `min(it, key=key)` where `key` may be `None`; a key that is an object with `__call__` | `heapq`; `sorted(xs, key=itemgetter(1))` |
| "this builtin as a value" | `key=abs`, `map(len, xs)`, `ord`, `repr` | the programs that call `heapq` and `bisect` |
| "an import of this name" | `Any`, `Unpack`, `Sized`, `Hashable` of `typing` | `textwrap`, `heapq` |
| `internal error`, the assertion at `lower/mod.rs:2288` | `**kwargs: Unpack[Options]`, also in a program with no library | `textwrap` |
| "a call of this method" | `text.translate(...)`, `str.maketrans`, `format_map`, `ValueError.__init__(self, msg)`, `int.__repr__(x)`, `a.__index__()` | `textwrap`, `json`, `operator` |
| "a call with these arguments" | a `for` over `text.split("\n")` under `if 0 and margin:` | `textwrap` |
| "a name of an import as a value" | `del re` in a module | `_markupbase` |
| "an order of a union with an object" | `while i < n` in `goahead`, where the checker gives `i` the type `Literal[0] \| Unknown` | `html.parser` |
| "this special method" | `__init_subclass__` | `string` |
| "this target" | `cls.x = v` in a `classmethod` | `string` |
| "a dict of a mapping of this type", "this operator on an object" | `dict(m)` of a `Mapping[str, object]`; `a \| b` of two dicts | `string`, for `ChainMap` |
| "this statement in a Protocol" | an attribute in a Protocol, as `strict: bool` | `json.scanner` |
| "a field with values of two types" | `self.parse_float = parse_float or float` | `json.decoder` |
| "id of this type" | `id` of an `object`, of a tuple, or of a list or a tuple | `json.encoder` |
| "isinstance with this class" | a parameter `int=int` read by `isinstance` | `json.encoder` |
| "isinstance of an object with int" | in a program that has an `IntEnum` | `json.encoder` |
| "an import of every name" | `from _heapq import *` | `bisect`, `heapq`, `stat`, `operator` |

The checker refuses these, and no lint of style is among them:

| Lint | Code | Modules |
| --- | --- | --- |
| `dynamic-type` | `Any` in an annotation; `getattr` of any form; `err.value` of a `StopIteration`; `e.args`; `cls.__dict__` | `string`, `_markupbase`, `json`, `graphlib` |
| `is-comparison` | `x is True`, `x is sentinel` of an `object()` | `textwrap`, `heapq`, `string`, `json`, `operator` |
| `invalid-argument-type` and others | `m.group(1)` is a `str \| None` in `engine/src/re.pyi`, and `pattern.match(s)` may be `None` | `html`, `html.parser`, `json` |
| `no-matching-overload` | `m.group(1, 2, 3)`, which `re.pyi` lacks | `html.parser` |
| `invalid-assignment` | a parameter with a value of another type, as `s = s.group(1)`; an import over a `def` | `html`, `bisect`, `heapq` |
| `invalid-argument-type` | `len(iterable)` of an `Iterable`, for its `TypeError` | `heapq` |
| `missing-attribute` | `self.rawdata` and `self.handle_decl`, which only the subclass has | `_markupbase` |
| `unchecked-code` | `TYPE_CHECKING`, for the type of `context`, whose module imports this one | `json.scanner` |
| `unsupported-operator` | an operator on an `object` | `operator` |
| `import-not-found` | `doctest` under `if __name__ == "__main__"` | `heapq` |

The compiler has no `is` between a `bool` or an `object()` held as an
`object` and another value ("is between values that are not objects" in
`lower/expr.rs`). That comes from the code and not from a run, since the
lint stops the program before.

### The types of a generic function

`bisect` and `heapq` run today with no generic function in the compiler.
The type variables go in overloads, which the compiler does not lower,
and the `def` takes a Protocol:

```python
class Lt(Protocol):
    def __lt__(self, other: Self, /) -> bool: ...

@overload
def heappop[T: Lt](heap: list[T]) -> T: ...
def heappop(heap: list[Lt]) -> Lt:
```

A call with a `list[int]` gives an `int`, and `insort` inserts in a
`list[int]`, since a list has one representation for every type of item.
ty warns of one overload alone (`single-overload`), which is not an
error. 300 thousand `heappush` and as many `heappop` of an `int` took
1.2 and 1.7 s in two runs with this form, and 1.4 and 2.1 s with
`list[int]` in the `def`, in the debug build, the compilation included.
CPython took 0.6 s with the Python of `heapq`.

The form does not serve `graphlib`, whose class holds a `dict[T,
_NodeInfo]`: a key of type `object` has no hash in the compiler ("a
field of this type", "hash of this type"). It does not serve `operator`
either: a Protocol with `__add__(self, other: Self) -> Self` takes an
`int` and a `str`, and neither a `float` nor a `list`.

## How a module of the library works

### A module of the program, not of the prelude

`re` and `sys` live in the prelude, and the compiler names them in
`LIBRARIES`, `MODULES`, `imported.rs` and `library.rs`. A module of this
plan is an ordinary module instead, found, loaded, typed and lowered by
the code that serves a module beside the program (`modules.rs`), so a
new module adds a file, its line in `FILES`, and no other Rust.

- The files live in `compiler/library/`, with the paths of CPython, as
  `compiler/library/json/decoder.py`, and the `LICENSE` of CPython
  beside them. A crate `library`, like `prelude`, lists them in `FILES`.
- `spython_lib::modules` gives them for the wasmgc backend, next to
  `re.pyi`, so they go in the directory that is already in
  `extra-paths`, which ty reads before its typeshed. Two places write
  that directory, `write_into` and `OverlaySystem::new`, both in memory.
  Today both write a module as one file with no directory, and a path as
  `json/decoder.py` needs its directory first.
- A module that the program has beside it is left out by its first name,
  so a `json.py` of the program hides `json/decoder.py` too. `beside` in
  `build_db` says yes today for any directory with the name. A directory
  of data named `json` or `html` would then hide the library, while in
  CPython a directory without `__init__.py` loses to a module of the
  library. It has to ask for `<name>.py` or `<name>/__init__.py`, in
  `build_db` and in `in_memory_project_at`, and the second one has to
  count the file that it checks, which is not among its `modules`.
- `module_source` in `compiler/src/lower/modules.rs` takes a file of the
  library besides a first-party one, with the path of `lib_path!`, as
  `/usr/lib/python3.13/json/decoder.py`. A file is of the library when
  its search path is neither first-party nor the typeshed and `FILES`
  has its path: `SearchPath::is_extra` is private to ty, and `spython`
  and the prelude are in the same directory. Of the refusals made for a
  file of the program, the one of `LOADED_MODULES` does not apply. The
  others stay, as the one of a submodule whose name hides a builtin,
  since they are about the meaning of the code.
- `Unit` says whether its file is of the library. `attribute_check` and
  `import_error` take a module with a name of `STDLIB_MODULES` for a
  file that hides the one of CPython, and give the text "consider
  renaming". A module of the library takes the text without it.
  `first_globals` gives it no `__annotations__`, and the hints skip the
  names that the added imports of `typing` bind.
- `compile_error` in `cli/src/wasmgc.rs` finds the line of an error in
  the file at its path, which for the library is the file of the CPython
  of the machine, or none. `prelude_source` has to know the library too.
- `available_modules` in `engine/src/checker.rs` serves the message of
  `unavailable-module`: a module of the library is in an extra path, so
  `check_module` accepts it without the list. For the wasmgc backend it
  becomes a sorted `Vec` with the top names of `FILES` that do not start
  with `_`.
- The engine does not lint these files when it checks a program:
  `visit_module` takes only first-party files, and does not follow the
  imports of the others. A test in `engine` checks them once, with the
  project of a wasmgc program, the rules the compiler needs and without
  those of style. A file of the program that only the library imports,
  as a `_markupbase.py` beside it, would reach the compiler unchecked,
  so the compiler refuses an import of the library that takes a file of
  the program.

ty resolves the rest as the plan needs. With ty 1.1.0 and an extra path
that has `heapq.py`, `keyword.py`, `stat.py`, `operator.py`, `string.py`
and a package `json`, each one wins over the typeshed, the relative
imports of `json` work, and the only loss is `string.templatelib`, which
a file `string.py` hides and the stubs of our binary lack anyway. None
of these modules is a `KnownModule`. The binary has only the stubs of
`typeshed_allowlist.txt`, so an import in a copy resolves only to a
module of `FILES` or of that list, as `collections`, `types` or
`typing`: `codecs`, which `json` imports, is in neither.

### What the compiler has only for the prelude

A module of the program cannot have a generic function or a generic
class: the compiler refuses both, "this def" and "a generic class", also
when no code calls them, because it lowers every function of a module
that the program imports. Only the prelude has the copy of a function
for the types of a call. `heappush(heap: list[T], item: T)` does not
need one: an overload has the type variable and the `def` takes a
Protocol, and `bisect` and `heapq` ran in that form with the compiler of
today (see "The types of a generic function"). A generic class has no
such form, so the copies of a class have to work in a module of the
program before `graphlib`, the one module that needs them.

### The changes that a copy may have

A copy is the file of 3.13.5 with:

1. annotations, and the type parameters of a `def` or a `class`, none of
   which adds a line, however long the line gets;
2. statements added for types alone, in four forms: a `from typing
   import`, an overload, a `class` of a `Protocol` or of a `TypedDict`,
   and the annotation of a variable without a value, as `i: int`;
3. each other change, after a comment on a line of its own, `# spython:
   <category> <first>-<last>`, with the lines of the file of CPython
   that the next statement replaces. The category is one of a fixed
   list, as `star-import`, `getattr`, `kwargs` or `unreachable`.
   `left-out` replaces the lines with nothing, and `+` in place of the
   lines marks a statement that replaces nothing.

The copies of the review also needed these categories: `narrow`, an
`assert x is not None` after a `m.group(1)` or a `pattern.match(s)`;
`retype`, a new name for a variable that gets a value of another type,
as `s = s.group(1)`; `sentinel`, for `x is True` and the `object()` of
`nsmallest`; `split`, for the part of `goahead` that goes to a method of
its own, since the checker loses the types in a loop of that size; and
`subclass-member`, for the `handle_decl` that `ParserBase` calls and
only its subclass has. A `split` takes the lines of many statements, and
the script reads them in the original as the ones that the mark names. A
`narrow` adds the one `AssertionError` that CPython would not raise, so
it only serves where the `None` cannot happen, as in a group that every
match has. In `WHITESPACE.match(s, i).end()`, which never gives `None`,
the `assert` takes a function of its own or a line for each of the ten
calls of `json.decoder`.

`scripts/check_library.py`, run by `make check`, compares each copy with
the file of the Python of the flake, `$PYTHON`: without the annotations,
the added statements, the marked statements of the copy and the lines
that the marks name in the original, the two syntax trees are the same.
A mark in a function excuses its own statement and not the function. An
`x: int = 0` counts as `x = 0`, and the script refuses the other two
ways for an annotation to change the program: an `i: int` for a name
that the function does not assign, which makes the name a local, and an
annotation in the body of a class with a decorator or a base that reads
it. Without the lines in the mark, the script could not tell what a
change took out, and a `def` lost by accident would pass.

The script also writes the table of the marks by category, which is the
report that this plan ends with. The formatters and the lints stay off
the directory, as for any vendored code, and `AGENTS.md` lists it with
the command. `ty check` does not read it: its `re` is the one of the
typeshed and not `engine/src/re.pyi`, and with `compiler/library` in the
`extra-paths` of `ty.toml` every script of the repository that imports
`json` would take the types of the copy. The test of `engine` above
checks the types, with the ty that the compiler uses.

A name that stays out, as `operator.methodcaller` may, is in the table
`LEFT_OUT` of the crate with its reason, and the check of a program that
reads it says so. It is never silently absent. ty gives the error of a
name that the module lacks, and `explain_errors` in
`engine/src/checker.rs` adds the reason to it.

The licence of Python lets us change and ship these files when the copy
keeps the licence, the copyright notices, as the one of Gregory P. Ward
in `textwrap.py`, and a brief summary of the changes. `LICENSE` is the
`LICENSE.txt` of the Python of the flake, the marks and a paragraph at
the top of the crate are the summary, and the section on the licence in
the README names the directory, as it names `compiler/builtins/NOTICE`.

### Tracebacks

A frame shows the line of CPython, not of the copy:

- the number comes from the copy alone. The compiler does not count the
  added statements, which it knows by their form, nor the comments of
  the marks, and after a marked statement it counts from the last line
  that the mark names. No other comment is necessary. The script
  computes the same numbers and compares them with the line of each
  statement in the original;
- the text is the line as it is, with no annotation to take out. A frame
  shows the line of a call, of an operation or of a `raise`, and the one
  such line that has an annotation is an assignment to a new variable. A
  copy writes it in two, `total: int` and then `total = f(x)`, which the
  compiler runs today. The annotation stays on the line when the value
  cannot raise, as in `self.items: list[str] = []`, where the checker
  needs it: `self.items: list[str]` on a line before leaves the `[]` as
  a `list[Unknown]`. The script refuses an annotation on a line whose
  value is not a constant, a name or a display of them.

A frame in a marked statement shows the text of the copy, which is not
the one of CPython. The test of the module says which calls meet one.

### The parts in C

The result to match is the one of `import heapq` in CPython, with its C.
The functions in C go to modules of their own, written by us from the C
code. They cannot have the names of CPython: ty resolves `_bisect`,
`_heapq`, `_stat`, `_operator`, `_json` and `_string` only in its
typeshed, whatever an extra path holds (`is_builtin_module` in
`ruff_python_stdlib`), and five of the six are not even in the stubs of
our binary. They are `_spython_bisect.py`, `_spython_heapq.py` and so
on, as `_spython_image` is, and `is_native` keeps a program from
importing them. The compiler shows such a module under its name in
CPython, as `_heapq` or `operator`, where the program can see it, as in
the `repr` of a class.

Their frames do not show, and their errors have the text of C. The code
for it exists: in a module of these, `site` gives `Site::NONE` and the
function has `frame: false`, as a function of the prelude without a
frame, and an exception takes the site of the call. A `__lt__` of the
program that they call still has its frame, as in CPython. `heapq.py`
then imports the names from them one by one, since the compiler has no
`import *`, and loses the `def`s that the import replaces, with a mark.

The functions, and where the C of 3.13.5 and the Python of the same
module gave two results in the runs of the review:

| Module | In C | Where the C differs |
| --- | --- | --- |
| `_bisect` | `bisect_left`, `bisect_right`, `insort_left`, `insort_right` | `hi=-1` is the same as `None`; `lo='a'` is "'str' object cannot be interpreted as an integer" |
| `_heapq` | `heappush`, `heappop`, `heapreplace`, `heappushpop`, `heapify`, `_heappop_max`, `_heapreplace_max`, `_heapify_max` | an empty heap is "index out of range"; a `__lt__` that empties the list is `RuntimeError: list changed size during iteration` in `heapify`, and an `IndexError` in Python; a tuple is "heappop() argument must be list, not tuple"; no argument by name |
| `_stat` | the 13 functions and the constants | a negative mode is `OverflowError: can't convert negative value to unsigned int`, and one too large is "mode out of range"; `filemode(0o777777)` starts with `?` and not with `l` |
| `_operator` | every function and the 3 classes, and a `_compare_digest` of `hmac` | "argument of type 'int' is not iterable" in `countOf` and `indexOf`; `index(1.5)` is a `TypeError` and not an `AttributeError`; "itemgetter expected 1 argument, got 0" |
| `_json` | `scanstring`, `make_scanner`, `make_encoder`, `encode_basestring`, `encode_basestring_ascii` | "Invalid \escape: " has no character after it and gives the position of the `\`, one less; the same for "Invalid control character at"; an index out of the string is `ValueError: end is out of bounds`; `encode_basestring(5)` is "first argument must be a string, not int" |
| `_string` | `formatter_parser`, `formatter_field_name_split` | no Python version |

The messages of a call with a wrong number of arguments also differ, but
the checker refuses such a call. 38 texts that `json.loads` takes or
refuses and 16 values for `JSONEncoder` gave the same in both.

With the parts in C, `json.decoder` and `json.scanner` lose the code
that no program reaches in CPython but by name: `py_scanstring`,
`_decode_uXXXX`, `JSONObject`, `JSONArray` and `py_make_scanner`. The
table `LEFT_OUT` has them, and `_json` is written with the types that
the compiler takes. `_make_iterencode` stays, since `json.dump` and an
`iterencode` of a program use it and not the C.

## Steps

Each module is one commit, or more when the compiler has to learn
something first: that goes in a commit of its own before it, with its
test. A module is done when the calls of its test give the output of
CPython 3.13 (`same_as_cpython`), errors included. The calls come from
`Lib/test/test_<module>.py`, written as a program that prints, since
`unittest` does not compile.

Wave 1, the mechanism:

1. `beside` asks for a module and not for any directory, with a test of
   a program that has a directory of data named `re`.
2. `compiler/library/` with `colorsys`, the crate, the files in the two
   systems of the engine, the resolver of the compiler, the list of
   available modules, the texts of a missing name, the place of an error
   of the compiler, and the test of the types.
3. `scripts/check_library.py` in `make check`.
4. The number of the line of a frame, with `colorsys`.
5. A method of a builtin object as a value, as `xs.append` and
   `frozenset(kwlist).__contains__`, and then `keyword`, whose two
   functions are such methods. Seven of the files read one.
6. `bisect` and its part in C, with the frames that do not show and the
   overloads of a type variable. The compiler first learns a call by
   name of an alias, as `insort(xs, 5, key=f)`.

Wave 2, the modules that run today with few changes, the easiest first:

1. `stat`, whose `SF_SETTABLE` and `SF_DATALESS` wait for the larger
   `int` in `LEFT_OUT`.
2. `heapq`, after a `key` that may be `None` in `min`, `max` and
   `sorted`. `merge` is written again with tuples and `next(it)`, since
   its lists hold an item, an `int` and a method.
3. `html` and `html.entities`. The program of the review that imports
   them took 1.0 s in the debug build, and an empty one 0.3 s, so the
   time of the tables is worth a measure.

Wave 3, the modules of text that need a feature first:

1. `textwrap`, after `**kwargs: Unpack[Options]`, `str.translate` and
   the code under a condition that is always false.
2. `_markupbase` and `html.parser`, after `m.group(1, 2, 3)` and the
   `del` of a module.
3. `string`, after `is` between any two values, `__init_subclass__` and
   the assignment to an attribute of `cls`. Without the last two a
   subclass of `Template` with a `delimiter` of its own, the documented
   use, does not work. `get_field` needs the `getattr` and the `[]` of
   an `object`: a field as `{0.name}` waits for the dynamic values.

Wave 4: `json`, after the use of a nested value of an `object` that
`isinstance` tested (decision 7), `id` of any object, a class as the value of a
field of a `Callable` type, the `__init__` of a base called by the name
of the class, and the type of `StopIteration.value`.

Two modules meet the rule below and leave the waves, as the user decided
(decisions 5 and 6): `operator` and `graphlib`, which come after the plan
of the generic functions and classes. `json` meets it too in the count of the review. With its C apart and the
features above, the changes left in it are the `**kw` of `dump`,
`dumps`, `load` and `loads`, the `bytes`, and the types of
`_make_iterencode`.

Wave 5, the report: the table of the marks, what each one stands for in
the rest of the library (counted by the script over its files), and a
draft of the plan of the dynamic values.

A step stops and asks the user when a module needs a third of its
functions changed beyond the types, or a new feature of the language
that takes more than a few commits. The module then waits for the plan
of the dynamic values.

At the end of each wave: `make check`, `make test`, `make coverage`,
`/code-review medium` and `/simplify`, as the rules say. Wave 1 measures
the time of `spython check` and the size of the binary and of the
`spython.wasm` of the page, before and after. The files of all the
modules have 248 KB in CPython, the prelude has 473 KB, and a check
writes them in memory and parses only those that the program imports.
The page runs only RustPython and carries them for nothing, so the crate
can stay out of the build for wasm if the size matters.

## Options

### Where the modules live

- (a) In the prelude, as `re`. Each one needs code in the compiler for
  its names, and its frames come from tables written by hand. In return,
  a generic function works there, and the compiled program has only the
  functions that it calls.
- (b) As modules of the program, in a directory of their own. Chosen:
  the path exists, and it is the one that serves a whole library. The
  cost is that the compiler lowers each function of a module that the
  program imports, so one function that it does not support refuses the
  whole module, and a program that calls `heappush` alone has the code
  of `merge` too. Step 6 of wave 1 measures the size of the compiled
  module.

### The names of the parts in C

- (a) Names of our own, `_spython_heapq`. Chosen: nothing changes in ty.
- (b) The names of CPython, with a change in our fork of ruff that lets
  an extra path hide a builtin module. The line of the import in the
  copy would then be closer to the one of CPython, which is marked
  anyway because of its `*`, and the rules prefer a change here to one
  in a fork.
- (c) Modules of the prelude, `__spython_prelude__.heapq`. A generic
  function and a frame that does not show work there today. But the
  generic functions of `heapq.py` itself, as `merge` and `nsmallest`,
  need their overloads all the same.

### A copy, or the original with stubs

- (a) An annotated copy, checked against the original. Chosen by the
  user.
- (b) The file of CPython untouched, with the types in a `.pyi` beside
  it. A stub has no types for what is inside a function, and the checker
  reads the stub or the file, not both.

## Out of scope

- An `int` over 31 bits. `json.loads('12345678901')` stops the program
  with the limit, as an `int` literal does today. It is the next large
  decision after this plan.
- `bytes`: `json.loads` takes a `str` alone, `detect_encoding` and the
  `codecs` it reads stay out, and `quopri` waits.
- `getattr` with a name from run time, so `attrgetter`, `methodcaller`
  and the fields with an attribute of `string.Formatter`.
- An `object` with a hash as the key of a `dict` or the item of a `set`.
- `unittest`, and the tests of CPython as they are.
- The rustpython backend, whose available modules do not change.

## Decisions of the user

1. Decided by the user on 2026-12-14: the text of `AGENTS.md`, which said
   that spython is a version of Python for students, changes now, and the
   README and the help of the CLI at the next release.
2. Decided by the user on 2026-12-14: the lints that the checker applies to
   a program at level 5, as a missing annotation or the style of a name,
   stay as they are for the code of a user, and only the library escapes the
   ones of style. The plan of the dynamic values splits what the compiler
   needs from what is style for teaching.
3. Decided by the user on 2026-12-14: a generic function in a module of a
   program stays out of this plan, since the overloads serve `bisect` and
   `heapq`. It gets a plan of its own, together with the generic class of
   item 39 of slice 7, because both depend on the same choice of how the
   code of a type variable is compiled.
4. Decided by the user on 2026-12-14: plan 013 closes after wave 4, and
   the findings of its waves 5 to 7 stay in `PENDING.md`, to be weighed
   again for general use.
5. Decided by the user on 2026-12-14: `operator` comes right after the plan
   of the generic functions and classes, with its arithmetic and its
   comparisons, and is a test of that plan. `attrgetter`, `methodcaller` and
   `itemgetter` wait for the dynamic values. The probes of the same day
   corrected the review, which took every operator for dynamic. With `def
   __add__(self, other: Self, /) -> Self` in a Protocol and an `@overload`,
   `add` runs today for two `int`, `str`, lists or objects of one class.
   `Self` refuses an object plus an `int`, two tuples of other lengths, and
   two `float`, whose type is `int | float`. The checker takes the three
   with a generic Protocol, `CanAdd[O, R]`, which the compiler refuses. An
   `int` plus a `float` needs an overload for `__radd__` too.
6. Decided by the user on 2026-12-14: `graphlib` waits for the plan of the
   generic functions and classes, and comes with `operator` right after it.
   Its class keeps the nodes in a `dict` and gives them back, so the type of
   a node is part of the type of the class, and nodes of the type `str`
   alone are not the module of CPython.
7. Decided by the user on 2026-12-14: `json` comes in wave 4, with a `loads`
   that gives an `object`, since the checker refuses a value of type `Any`.
   A program tests each value with `isinstance`, and the docs say that
   `json.loads(s)['a']` waits for the dynamic values. Wave 4 first makes the
   compiler take a nested value after its test, as `len(n)` of an `n` that
   came from a `dict` and that `isinstance` found to be a `list`, which is
   refused today. A recursive type in place of `object` was probed: it
   overflows the stack of the compiler, and a `dumps` that takes it refuses
   a `list[int]`. `json.dumps([])` is refused too, for the `[]` with no
   type.
