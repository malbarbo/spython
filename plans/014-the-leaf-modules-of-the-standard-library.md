# Plan: the leaf modules of the standard library

Status: draft, the second one.

The user decided on 2026-12-14 that spython is a Python compiler of
general use, and that the next target is to compile the Python code of the
standard library of CPython, starting with the leaf modules, those that
need no module written in C that we lack.

The first draft had a copy of each module annotated by hand. The user did
not approve it, and gave the rule that this draft follows: the files of
CPython change as little as possible; the types come from typeshed wherever
it has them, with corrections to typeshed where it needs them; and a module
that asks for many changes is a question about where they come from, which
may be the compiler. What the types cannot express says which dynamic
features the compiler needs, and that report ends the plan. The first draft
is in git, at 37f4443a.

## The order in which a problem is solved

When a module does not check, does not compile or gives another result,
the first of these that fits is the fix:

1. the signature in typeshed is wrong, too narrow or missing: correct it
   in the typeshed of our fork of ruff;
2. the code is valid Python that a program of a user could have: teach the
   checker or the compiler, in a commit of its own with its test;
3. only then change the file of CPython, with an entry in `CHANGES` that
   has the reason.

More than three entries for one module stop the work on it: the entries go
to the user with where each one comes from.

## What was measured

On 2026-12-14, with CPython 3.13.5, the typeshed of our fork (dfe5014) and
ty 1.1.0. A script put the signatures of typeshed in the files of CPython.

- typeshed has a signature for 170 of the 209 functions and methods of the
  17 modules that were tried. The other 39 are almost all private.
- `textwrap`, `graphlib`, `json.encoder`, `json.scanner` and `keyword` had
  no error in ty after that. This is ty alone: none of these files was
  compiled or run.
- ty gives a local variable that starts as `[]`, `{}` or `set()` the type
  that its uses give, as `list[str]` after `out.append(w)`. It does not for
  an attribute, as `self.memo = {}`. The modules have 23 such values, and
  three of them are attributes.

| What ty refused | Module | Where the fix goes |
| --- | --- | --- |
| `report: bool` with the default `1`, `goahead(0)` | `_markupbase`, `html.parser` | typeshed, `int` |
| no `rawdata`, `handle_decl` or `handle_comment` in `ParserBase` | `_markupbase` | typeshed |
| the 39 functions with no signature | several | typeshed |
| a `str` where `capwords` gives a type variable of `LiteralString` | `string` | typeshed |
| `s = s.group(1)`, a parameter that gets a value of another type | `html` | checker: the annotation of typeshed tells what a caller passes and does not declare the variable |
| `.end()` of a match that may be `None` | `json.decoder` | checker and compiler: an attribute of `None` raises the `AttributeError` of CPython |
| `hsv_to_rgb` may end without a `return` | `colorsys` | checker: in a file of the library the function gives `None` there, and the compiler stops if a run gets there |
| a `Mapping` where `ChainMap` takes a `MutableMapping` | `string` | typeshed or the compiler, to find out in its step |
| almost all the errors of `bisect` and `heapq` | | the plan of the generic functions |

### What the compiler refuses

Each message comes from a run of the review of the first draft, with the
module annotated by hand. The compiler stops at the first refusal,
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

By the order above, almost every line of these tables is work for the
compiler or the checker, not a change in a file.

## The modules

| Module | Lines | Needs | In C in CPython |
| --- | --- | --- | --- |
| `keyword` | 64 | | |
| `colorsys` | 166 | | |
| `textwrap` | 497 | `re` | |
| `stat` | 207 | | all (`_stat`) |
| `html`, `html.entities` | 2645 | `re` | |
| `_markupbase`, `html.parser` | 870 | `re`, `html` | |
| `string` | 309 | `re`, `_string`, `collections.ChainMap` | `_string` |
| `json` | 1240 | `re`, `codecs` | `scanstring`, the scanner, the encoder of a whole text and the two of a string (`_json`) |

`bisect`, `heapq`, `operator` and `graphlib` need generic functions or
classes and wait for that plan, which has them as its tests.

Left out, with the reason: `token` (fills `__all__` from `globals()`, and
its one user is `tokenize`), `numbers` and `abc` (a metaclass), `copyreg`
(serves `pickle`), `linecache` and `fnmatch` (`os`), `shlex`
(`collections.deque`, `io`, `os`), `quopri` (`bytes`), `nturl2path` and
`__future__` (no use here).

## How a module of the library works

### The files

`compiler/library/` has the files of CPython 3.13.5 as they are, with their
paths, as `json/decoder.py`, and the `LICENSE.txt` of CPython. A crate
`library` lists them. `scripts/check_library.py`, in `make check`, compares
each file with the one of `$PYTHON`, byte by byte. The formatters and the
lints stay off the directory, and `AGENTS.md` lists it as vendored.

`CHANGES` in the crate is a table of `Change { module, reason, old, new }`.
The text `old` is in the file exactly once, and a test of the crate checks
it. The change is made when the module is read, and never in the file, so
the list of what we changed is the table itself. `reason` is an enum whose
variants come with their first use.

### One text with the types

`library::typed(source, stub)` is a pure function that gives a `Typed { text,
map }`: the source with its changes and the types of the stub. Both the
checker and the compiler read this text in place of the stub.

- It parses both with the parser of ruff, takes the side of each `if
  sys.version_info` and `sys.platform` of the stub for 3.13 on Linux, and
  pairs each `def` and `class` by its qualified name.
- A parameter with no annotation gets the one of the stub, by name, or by
  position when the stub has a positional one under another name, and the
  `def` gets the result.
- An overloaded function gets the overloads of the stub before it.
- An attribute that the stub declares and the source does not goes in the
  class as an annotation without a value.
- The imports, type variables, aliases and private classes that the
  annotations name go at the top of the file. A name of the stub that the
  source binds to something else is an error of `typed`.
- A function in the source that the stub lacks is an error of a test, so
  the list of what typeshed lacks is always empty for a shipped module.

`map` goes from a place in the text to the place in the file of CPython.
Every line, column and piece of source that the compiler writes in a
traceback, and that the CLI writes in an error, goes through it, so a frame
shows the number, the line and the carets of CPython. An insertion maps to
the place where it went in, and a change to the start of its `old`.

The other way is to leave the stub and the file apart, as ty does, where
`resolve_module` gives the stub and `resolve_real_module` the file. A class
such as `TextWrapper` would then be two classes, the one that a program
names and the one that the compiler reads, and every type would need a
conversion between them. One text has one class.

### The path of a module

- `spython_lib::modules` gives the typed texts of the wasmgc backend, next
  to `re.pyi`, in the directory that is already in `extra-paths`, which ty
  reads before its typeshed. `write_into` and `OverlaySystem::new` write a
  module as one file today, and need the directory of `json/decoder.py`.
- The texts are made once for the process, when a program is first checked.
  Wave 1 measures the time. If it passes 10 ms in the release build for all
  the modules, only the modules that the program can reach are made.
- The stub comes from the typeshed of `ty_vendored`, which the binary has.
  `typeshed_allowlist.txt` gets the stubs of the modules and of what they
  import.
- A module that the program has beside it is left out by its first name, so
  a `json.py` of the program hides `json/decoder.py` too. `beside` in
  `build_db` says yes today for any directory with the name, and has to ask
  for `<name>.py` or `<name>/__init__.py`, as CPython does, in `build_db`
  and in `in_memory_project_at`.
- `module_source` in `compiler/src/lower/modules.rs` takes a file of the
  library besides a first-party one, with the path of `lib_path!`, as
  `/usr/lib/python3.13/json/decoder.py`. `Unit` says whether its file is of
  the library. `attribute_check` and `import_error` then leave out the text
  "consider renaming".
- `available_modules` in `engine/src/checker.rs` adds the top names of the
  files that do not start with `_`.

### What the checker asks of a file of the library

The rules that the compiler needs, and none of those of style or teaching:
no lint of names, no missing annotation, no `is-comparison`. A test of
`engine` checks every file this way, with the project of a wasmgc program,
so a program never sees an error in a file of the library. A type that stays
unknown is an error of that test, fixed by the order above.

An annotation that came from the stub is a binding and not a declaration:
the parameter has that type on entry, and an assignment gives it another.
That is a change in `infer_parameter_definition` of our fork, which asks
whether the file is of the library.

### The parts in C

The result to match is the one of CPython with its C. The functions in C are
Python of ours, in `_stat.py`, `_string.py` and `_json.py`. ty takes these
names only from its typeshed, whatever an extra path holds
(`is_non_shadowable` in `ty_module_resolver`), so our fork lets the file of
the library win for them, and the `from _json import scanstring` of CPython
stays as it is. Their frames do not show, and an exception takes the site of
the call, as for a function of the prelude without a frame.

| Module | In C | Where the C differs |
| --- | --- | --- |
| `_stat` | the 13 functions and the constants | a negative mode is `OverflowError: can't convert negative value to unsigned int`, and one too large is "mode out of range"; `filemode(0o777777)` starts with `?` and not with `l` |
| `_json` | `scanstring`, `make_scanner`, `make_encoder`, `encode_basestring`, `encode_basestring_ascii` | "Invalid \escape: " has no character after it and gives the position of the `\`, one less; the same for "Invalid control character at"; an index out of the string is `ValueError: end is out of bounds`; `encode_basestring(5)` is "first argument must be a string, not int" |
| `_string` | `formatter_parser`, `formatter_field_name_split` | no Python version |

The imports of them in CPython are `try: from _json import x`, with an
`except ImportError`, and `from _stat import *` after the `def`s of the same
names. The compiler learns both forms: the `import *` of a module that it
knows, and a name of a module bound again.

### The licence

The licence of Python lets us ship these files when they keep the licence,
the copyright notices and a brief summary of the changes. The files keep
their notices, `CHANGES` is the summary, and the section on the licence in
the README names the directory.

## Steps

Each feature of the compiler is a commit of its own before the module that
needs it, with its test. A module is done when the calls of its test give
the output of CPython 3.13 (`same_as_cpython`), errors and tracebacks
included. The calls come from `Lib/test/test_<module>.py`, written as a
program that prints, since `unittest` does not compile.

Wave 1, the mechanism:

1. `beside` asks for a module and not for any directory.
2. The crate `library` with `typed` and its `map`, tested on small sources
   and stubs, and on every module of the plan: the tree of the text without
   what was added is the tree of the file.
3. The binding of a parameter in the fork, and the rules for a file of the
   library.
4. `colorsys`, with the search path, the loader of the compiler, the list of
   available modules, the places through `map`, and `check_library.py`.
5. `keyword`, after a method of a builtin object as a value, as
   `frozenset(kwlist).__contains__`.
6. `textwrap`, after `**kwargs` of any type that go to a call,
   `str.translate`, and the code under `if 0`.

Wave 2: `stat`, after `import *` and a name bound again; `html` and
`html.entities`, after the attribute of a value that may be `None`;
`_markupbase` and `html.parser`, after `m.group(1, 2, 3)` and `del` of a
module.

Wave 3: `string`, after `is` between any two values, `__init_subclass__` and
the assignment to an attribute of `cls`. A field as `{0.name}` waits for the
dynamic values.

Wave 4: `json`, after the type of an attribute that starts as `{}`, the use
of a nested value of an `object` that `isinstance` tested, `id` of any
object, a class as the value of a field, and the `__init__` of a base called
by the name of the class. typeshed gives `Any` to `loads`, which the checker
refuses in a program. The text of the library gets `object` there, as the
user decided.

Wave 5, the report: the entries of `CHANGES`, the corrections to typeshed
and the features that the compiler learned, what each one stands for in the
rest of the library, and a draft of the plan of the dynamic values.

At the end of each wave: `make check`, `make test`, `make coverage`,
`/code-review medium` and `/simplify`. Wave 1 measures the time of `spython
check` and the size of the binary, before and after.

## Options

### Where the types of a file of CPython come from

- (a) A copy annotated by hand, with a mark at each change. The first draft,
  refused by the user.
- (b) One text made from the file and the stub, with a map of places. Chosen:
  the file in the repository is the one of CPython, a class is one class, and
  nothing in ty changes but the binding of a parameter.
- (c) The file and the stub apart, joined inside ty. No text is made, but a
  class has two identities, and the code would follow each update of ty.

### When the text is made

- (a) When a program is checked. Chosen: the build needs nothing new, and
  the text cannot be older than its sources.
- (b) In `build.rs`, which would compile the parser of ruff for the build
  too.

### Where a correction to typeshed goes

- (a) In the typeshed of our fork, as the `TextIO` of the streams of `sys`
  went. Chosen: every program sees the correction.
- (b) In stubs of ours beside the files, which would be a second place for
  the same thing.

## Out of scope

- An `int` over 31 bits. `json.loads('12345678901')` stops the program with
  the limit. It is the next large decision after this plan.
- `bytes`: `json.loads` takes a `str` alone, and `detect_encoding` stays out.
- `getattr` with a name from run time.
- `unittest`, and the tests of CPython as they are.
- The rustpython backend, which is behind a feature.

## Decisions of the user

On 2026-12-14:

1. `AGENTS.md` says now that spython is a compiler of general use, and the
   README and the help of the CLI change at the next release.
2. The lints of level 5 stay as they are for the code of a user. The plan of
   the dynamic values splits what the compiler needs from what is style.
3. Generic functions and classes have a plan of their own, with item 39 of
   slice 7. `bisect` and `heapq` wait for it, since they ran before only with
   types written by hand that are not the ones of typeshed.
4. Plan 013 closes after wave 4, and its findings stay in `PENDING.md`.
5. `operator` and `graphlib` come with that plan too. `attrgetter`,
   `methodcaller` and `itemgetter` wait for the dynamic values. With `Self`
   in a Protocol, `add` refuses an object plus an `int`, two tuples of other
   lengths and two `float`; the checker takes the three with a generic
   Protocol `CanAdd[O, R]`, which the compiler refuses.
6. `json.loads` gives an `object`, and a program tests each value with
   `isinstance`. A recursive type was probed: it overflows the stack of the
   compiler, and a `dumps` that takes it refuses a `list[int]`.

## Open decisions

1. When the plan of the generic functions comes: after wave 1, with the
   mechanism proven, or after wave 5. The recommendation is after wave 1,
   since the feature serves every program and `heapq` and `bisect` are used
   more than `stat` or `html.parser`.
