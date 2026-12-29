# Plan: the leaf modules of the standard library

Status: in progress, from 83d3cbe7. The user approved it on 2026-12-14.

Reviewed by two subagents on 2026-12-14. One read the mechanism against the
code of the engine, the compiler and our fork of ruff. It gave the join its
rules for imports, for `**kwargs` and for an overloaded function, found that
a parameter that only binds needs the index of ty and the compiler too, and
listed the places that read a line or an offset. The other joined every
module with its stub and ran it, each obstacle worked around by a temporary
change of the text. All of them gave the output of CPython 3.13.5 that way.
It wrote the list of obstacles that the waves follow, and corrected three
statements: on the empty values, on the parameter that only binds and on
`None`. Neither tested the parts in C, `map`, or the time of the join. The
main session ran the two crashes that they found again.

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

More than three entries for one file stop the work on it: the entries go
to the user with where each one comes from.

## What was measured

On 2026-12-14, with CPython 3.13.5, the typeshed of our fork (dfe5014) and
ty 1.1.0. A script put the signatures of typeshed in the files of CPython.

- typeshed has a signature for 170 of the 209 functions and methods of the
  17 modules that were tried. The other 39 are almost all private. Ten more
  functions of the modules of this plan are inside another function, where
  typeshed has no place for a signature.
- ty gives a local variable that starts as `[]`, `{}` or `set()` the type
  that a call of its method on the name gives, as `list[str]` after
  `out.append(w)`. It does not when the method goes through another name
  (`_append = chunks.append`), when the value only goes to a call, when the
  name is bound again, for a variable of the module, or for an attribute.
- Some stubs are ahead of 3.13.5: `TextWrapper.x` and
  `HTMLParser.scripting` are not in its classes.

The second review ran each joined module on the wasmgc backend. The entries
are the changes to the file that stay once the checker and the compiler
learn the rest, as it estimates:

| File | Entries | For |
| --- | --- | --- |
| `colorsys`, `keyword`, `textwrap`, `html`, `html.entities`, `html.parser` | 0 | |
| `json.decoder`, `json.scanner` | 0 | |
| `stat` | 2 | `SF_SETTABLE` and `SF_DATALESS`, over 31 bits |
| `_markupbase` | 1 | `getattr(self, "_parse_doctype_" + name)` |
| `string` | 1 | `getattr(obj, i)` and `obj[i]` in `get_field` |
| `json.encoder` | 1 | `HAS_UTF8`, a pattern of `bytes` that nothing reads |
| `json/__init__` | 3 | `import codecs`, `detect_encoding`, and the `else` of `loads`, all for `bytes` |

| What ty refused | Module | Where the fix goes |
| --- | --- | --- |
| `report: bool` with the default `1`, `goahead(0)` | `_markupbase`, `html.parser` | typeshed, `int` |
| no `rawdata`, `handle_decl` or `handle_comment` in `ParserBase` | `_markupbase` | stubs of ours |
| the private functions with no signature, and the ones inside others | several | stubs of ours, beside the files |
| a `str` where `capwords` gives a type variable of `LiteralString` | `string` | typeshed |
| `s = s.group(1)`, a parameter that gets a value of another type | `html` | checker and compiler: the annotation of typeshed tells what a caller passes and does not limit an assignment |
| `.end()`, `[2:]`, `len` or `+` of a value that may be `None`, or the value as an argument | `html`, `html.parser`, `string`, `json` | checker and compiler: in a file of the library the operation takes the `T` of `T \| None`, and a `None` there raises the error of CPython |
| `i` is an `Unknown` in `while i < n` of `goahead` | `html.parser` | our fork: ty gives up on the types of a loop in a scope with more than 4096 nodes (`infer_loop_header_definition`) |
| `hsv_to_rgb` may end without a `return` | `colorsys` | checker and compiler, which refuse it both: in a file of the library the function stops the program if a run gets there |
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

The signatures that typeshed cannot have, of private functions and of
functions inside others, are in stubs of ours in the crate, by qualified
name. A program does not see them.

### One text with the types

`library::typed` is a pure function that gives a `Typed { text, map }`: the
source with its changes and the types of the stub. It takes the source, our
stub, and a way to read the stubs of typeshed, since `stat.pyi` only imports
the functions of `_stat.pyi`. Both the checker and the compiler read this
text in place of the stub.

It parses with the parser of ruff, takes the side of each `if
sys.version_info` and `sys.platform` for 3.13 on Linux, though ty runs as
3.14, and pairs each `def` and `class` by its qualified name. Then:

- A parameter with no annotation gets the one of the stub, by name, or by
  position when the stub has a positional one under another name, and the
  `def` gets the result. A `def` of the stub for a name that the file
  assigns, as `keyword.iskeyword`, is left out: the value gives the type.
- `Any` becomes `object` in a parameter, a result or a callback.
- Of the overloads of a function, the widest one goes on the `def`, and
  those of `LiteralString` are dropped. The ones of `string` need no more.
  A function with a type variable is for the plan of the generics, and
  `capwords` gets a correction in typeshed.
- When the stub names keywords that the file takes in `**kwargs`, as the ten
  of `textwrap.wrap`, the signature of the stub goes before the `def` as an
  `@overload`. A wrong argument is then an error in the program. Without it,
  `wrap("a b c", 10, placeholder=3, max_lines=1)` passed the check and ended
  in an illegal cast.
- An attribute that the file assigns on `self` or `cls`, or that our stub
  names, as `rawdata`, goes in the class as an annotation without a value.
  An attribute with a value in the class gets the type of the stub, without
  `Final`. A name of the stub that nothing in the file binds is left out, so
  `TextWrapper.x` is an error in a program, as in CPython.
- `handle_decl` and `handle_comment`, which `ParserBase` calls and only its
  subclass has, go in as methods that raise the `AttributeError` of CPython.
- Each import that the annotations need is bound to a reserved name, as
  `from re import Pattern as __spython_Pattern`, after the docstring and the
  `from __future__`. The compiler skips these statements: they load nothing,
  bind nothing and give no hint. So the program cannot import them, no name
  clashes, and the cycle of `json.scanner` and `json.decoder` is not run.

A function that neither stub describes is an error of a test.

`map` goes from a place in the text to the place in the file of CPython. An
insertion maps to the place where it went in, and a change to the start of
its `old`. The places that use it:

- `Unit.lines` (`compiler/src/lower/mod.rs`) has the lines of the file of
  CPython, and `site`, `site_with` and `attr_ranges` map their ranges. What
  reads the text itself stays in its offsets, as `statement_range` and
  `first_bindings`.
- `compile_error` in `cli/src/wasmgc.rs` opens the path on disk, which would
  be the Python of the machine, if it has one. It takes the file of the
  crate.
- `print_type_errors` in `engine/src/check.rs`: the "Method defined here" of
  ty shows the text and the path of our cache. A note in a file of the
  library maps its place and has the path of `lib_path!`.

The other way is to leave the stub and the file apart, as ty does, where
`resolve_module` gives the stub and `resolve_real_module` the file. A class
such as `TextWrapper` would then be two classes, the one that a program
names and the one that the compiler reads, and every type would need a
conversion between them. One text has one class.

### The path of a module

- `spython_lib::modules` gives the joined texts of the wasmgc backend, next
  to `re.pyi`, in the directory that is already in `extra-paths`, which ty
  reads before its typeshed. `write_into` and `OverlaySystem::new` write a
  module as one file today, and need the directory of `json/decoder.py`.
- The texts are made once for the process, when a program is first checked.
  Wave 1 measures the time. If it passes 10 ms in the release build for all
  the modules, only the modules that the program can reach are made.
- The stub comes from the typeshed of `ty_vendored`, which the binary has.
  `typeshed_allowlist.txt` gets the stubs of the modules and of what they
  import.
- A `_json`, `_stat` or `_string` is never left out, since CPython has them
  before it looks beside the program. Any other
  module that the program has beside it is left out by its first name, so
  a `json.py` of the program hides `json/decoder.py` too. `beside` in
  `build_db` says yes today for any directory with the name, and has to ask
  for `<name>.py` or `<name>/__init__.py`, as CPython does, in `build_db`
  and in `in_memory_project_at`.
- `module_source` in `compiler/src/lower/modules.rs` takes a file of the
  library besides a first-party one, with the path of `lib_path!`, as
  `/usr/lib/python3.13/json/decoder.py`. `Unit` says whether its file is of
  the library. `attribute_check` and `import_error` then leave out the text
  "consider renaming", and the refusal of `LOADED_MODULES` does not apply.
- A file of the program that only the library imports, as a `_markupbase.py`
  beside it, would reach the compiler unchecked, since `visit_module`
  follows only the files of the program. It follows the imports of the
  library too, without its lints.
- `available_modules` in `engine/src/checker.rs` adds the top names of the
  files that do not start with `_`, and `check_module` refuses an import of
  the others in a program, which an extra path accepts today.
- `modules` gives `&'static str`, so the texts are in a static cell. The
  crate `library` takes `ruff_python_parser` and `ruff_python_ast`, and the
  engine takes `ty_vendored`, all of our fork and in the build today.

### What the checker asks of a file of the library

The rules that the compiler needs, and none of those of style or teaching:
no lint of names, no missing annotation, no `is-comparison`, no
`possibly-unresolved-reference`. A test of
`engine` checks every file this way, with the project of a wasmgc program,
so a program never sees an error in a file of the library. A type that stays
unknown is an error of that test, fixed by the order above.

An annotation that came from the stub is a binding and not a declaration:
the parameter has that type on entry, and an assignment takes it as context,
so `memo = {}` still gets its type, but may give another. In our fork that
is `DefinitionKind::category` in the index, with its callers, and the three
functions that infer a parameter. No file of the plan has an annotation of
its own, so a setting with the directory of the library is enough. In the
compiler, a parameter whose variable takes other types keeps its
representation in the signature and is copied on entry to a variable of the
joined one; today `declare_var` would change the parameter under its callers.

### The parts in C

The result to match is the one of CPython with its C. The functions in C are
Python of ours, in `_stat.py`, `_string.py` and `_json.py`. ty takes these
names only from its typeshed, whatever an extra path holds
(`is_non_shadowable` in `ty_module_resolver`), so in our fork an extra
path, and not a file of the program, comes before the typeshed for them, and the `from _json import scanstring` of CPython
stays as it is. Their frames do not show, and an exception takes the site of
the call, as for a function of the prelude without a frame.

| Module | In C | Where the C differs |
| --- | --- | --- |
| `_stat` | the 13 functions and the constants | a negative mode is `OverflowError: can't convert negative value to unsigned int`, and one too large is "mode out of range"; `filemode(0o777777)` starts with `?` and not with `l` |
| `_json` | `scanstring`, `make_scanner`, `make_encoder`, `encode_basestring`, `encode_basestring_ascii` | "Invalid \escape: " has no character after it and gives the position of the `\`, one less; the same for "Invalid control character at"; an index out of the string is `ValueError: end is out of bounds`; `encode_basestring(5)` is "first argument must be a string, not int" |
| `_string` | `formatter_parser`, `formatter_field_name_split` | no Python version |

The imports of them in CPython are `try: from _json import f as c_f`, with an
`except ImportError` that binds `c_f = None`, which is dead code when the
module is ours, and `from _stat import *` after the `def`s of the same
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
included. The calls come from `Lib/test/test_<module>.py`, which goes in
`compiler/tests/library/` with its classes, its methods and the values that it
expects. The `unittest` of CPython does not compile, so a small one beside the
files has the methods that they use. Each file runs in CPython and in the
compiler, and its first lines say what changed and which tests are out.

Wave 1, the mechanism:

1. `beside` asks for a module and not for any directory.
2. The crate `library` with `typed` and its `map`, tested on small sources
   and stubs, and on every module of the plan: the tree of the text without
   what was added is the tree of the file.
3. The parameter that only binds, in the fork and in the compiler, with a
   test of an `int` parameter that gets a `str`, and the rules for a file of
   the library.
4. `colorsys`, with the search path, the loader of the compiler, the skipped
   imports, the list of available modules, the places through `map`,
   `check_library.py`, and a function that may end without a `return`.
5. `keyword`, after a method of an object as a value, as
   `frozenset(kwlist).__contains__`, and the import of such a value.
6. `textwrap`, after a method of a `Pattern` as a value, `str.translate`,
   `is` with `True` and `False`, and the code under `if 0`.

Then the plan of the generic functions and classes, with `bisect`, `heapq`,
`operator` and `graphlib`. The waves below come after it.

Wave 2, `None` and `html`: an operation on a `T | None` in a file of the
library, and then `html` and `html.entities`.

The next ones wait for a feature with a plan of its own (decisions 8 and 9):
`stat` for the larger `int`, after `import *` and a name bound again;
`_markupbase` and `html.parser` for the dynamic values, after `m.group(1, 2,
3)`, the `del` of a module and the limit of ty on a loop.

Wave 3: `string`, which waits for the dynamic values, after the types of the empty values that ty leaves
unknown, `is` between any two values, `__init_subclass__`, the assignment to
an attribute of `cls` and `cls.__dict__`. `collections` is no leaf, so
`ChainMap` is a class of ours that only the library reads, until that module
comes.

Wave 4: `json`, which waits for a plan of `bytes` (decision 8), after:

- the `try` with `except ImportError` above, an attribute of the object over
  a method (`self.default = default`), and the type of an attribute that
  starts as `{}`;
- a parameter `int=int` read as the builtin, and `ValueError.__init__(self,
  msg)`, `id`, `float.__repr__` and a class as a value;
- the use of a nested value of an `object` that `isinstance` tested, and
  `for` and `list` over a union of iterables;
- `err.value` of a `StopIteration`, and `cls(**kw)` with a `**kw` of
  `object`;
- `SupportsWrite[str]`, a generic Protocol, as a parameter. The correction
  is a Protocol with no type variable;
- in a program, a `[]` or a `{"a": None}` that goes to a parameter of the
  type `object`, which the lint `dynamic-type` refuses today, so that
  `json.dumps([])` runs: its items are of the type `object`. And `sys.stdout`
  as a value, for `json.dump(x, sys.stdout)`.

typeshed gives `Any` to `loads`, and the text of the library gives `object`,
as the user decided.

Wave 5, the report: the entries of `CHANGES`, the corrections to typeshed
and the features that the compiler learned, what each one stands for in the
rest of the library, and a draft of the plan of the dynamic values.

At the end of each wave: `make check`, `make test`, `make coverage`,
`/code-review medium` and `/simplify`. Wave 1 measures the time of `spython
check` and the size of the binary, before and after.

## Wave 2 in detail: `html` and `html.entities`

Status of the section: done on 2026-12-28, from f48ba085 to 08f9fc7c, after the
ok of the user. "Notes of the work" has what the work changed. The section was
written that day at 48e894f0, and two subagents reviewed it. One read and ran
the fork, the join and the checker. It found that a program could write the
mark as `Literal["a", "binds"]`, so the mark needs the name that only the join
writes, and it gave the whole list of the diagnostics, the path of the test on
Windows and the double name in `library::packages`. The other built a second
prototype of the operations. It found that the test of `None` at the start of
`binary` breaks `'%s' % s` and `obj + s` of a program, that the messages for
`+` and for an order depend on both operands, and that two kinds of marked
parameter make an invalid module. The main session ran the two programs, the
`Literal` and the messages again.

### What was measured

A prototype on 2026-12-28 had the two files of CPython as they are, with one
stub of ours, and was undone after it. `html.escape`, `html.unescape` and the
four tables of `html.entities` gave the output of CPython, and so did the two
tests of `Lib/test/test_html.py`, without the line of the large number below,
in a run with the parameter `s` split by hand. The prototype had three parts:

| Where | What stops without it |
| --- | --- |
| `s = s.group(1)` in `_replace_charref`, where `s` is a `Match` | "a variable with values of two types", since ty keeps the declared type `Match` after the assignment |
| `s[0]`, `s[1]`, `s[2:]`, `s[:x]`, `len(s)` and `'&' + s`, where `s` is a `str \| None` | "a subscript of this type", "len of this type" and "this operator" |
| the stubs `html` and `html.entities` in `typeshed_allowlist.txt` | a panic in `library::modules` |

What needs no work, seen in the prototype:

- A package: `import html`, `import html.entities`, `from html import entities`,
  `html.entities` after `import html` alone, and `__name__`. A directory `html/`
  beside the program hides the one of the library.
- `codepoint2name = {}` and `entitydefs = {}` of the module, which ty gives the
  types of the assignments below them, and the `del name, codepoint` at the end:
  `html.entities.name` is an error in the program, as in CPython.
- `s in d` and `d[s]` with a `None`, which give `False` and `KeyError: None`.
- The compiler, for the parameter of `_replace_charref`, which is an object in a
  function of a module. An `int`, a `float`, a `str` or an object, with
  defaults, keywords, a call before the `def`, a function as a value, a
  recursion, an assignment in one branch, a generator and an override, gave the
  output of CPython too. Two cases do not work, as "A parameter with two types
  in the compiler" says.

One wrong answer came up. `None < 'z'`, with a `None` in a `str | None`, gives a
`bool`, where CPython raises `TypeError`. The checker refuses it in a program,
so only a file of the library could reach it, and none does today. The other
uses of such a value that a program may have gave the output of CPython: `==`,
`in`, a key, an f-string, `%`, `print`, `str`, `repr`, an item of a list that
`<` or `sorted` compares, and a field of a dataclass with `order=True`.

### The parameter that only binds

A stub of ours marks the parameter:

    def _replace_charref(s: Annotated[Match[str], "binds"]) -> str: ...

The join copies it as `__spython_Annotated[__spython_Match[str], "binds"]`,
with the two imports, which the compiler skips.

In the fork, `ParameterDefinitionNodeKind::category` gives `Binding`, and not
`DeclarationAndBinding`, for this annotation, and `infer_parameter_definition`
binds the parameter to `T` without a declaration. A caller still sees `T`. ty
has the type of each later assignment, as for a name without an annotation.
`s = s.group(1)` then gives `str | None`.

`category` runs while ty builds the index, before any type, so it reads the
syntax: a subscript of the name `__spython_Annotated` whose last item is the
string `"binds"`. The name is part of the test. The prototype looked only at
the last item, and took `Literal["a", "binds"]` and `dict[str, "binds"]` of a
program for the mark: an assignment of another type passed the check and ran.
`*args` and `**kwargs` keep their declaration, since no file needs the mark
there.

The mark goes only on a parameter that takes another type. With it, an empty
display loses its context: `m = {}`, for a `dict[str, int] | None`, is a
`dict[Unknown, Unknown]`. No parameter of the files that are in needs both.

A program cannot write the mark, since the checker refuses each name that
starts with `__spython_` (`reserved-name`), in an import and after a dot too. An
`Annotated[str, "binds"]` of a program is a declaration, as any other. A test of
`engine` has the four annotations: with `Literal`, `dict` and `Annotated`, the
assignment of another type is an error, and with `__spython_Annotated` the name
is.

### An operation on a `str | None`

The compiler tests the value of `Rep::StrOrNone` at each operation, and raises
the `TypeError` of CPython at the site of the operation. A and B stand for the
types of the two operands, `NoneType` or `str`:

| Operation | Message for a `None` |
| --- | --- |
| `s[i]`, `s[a:b]`, `s[a:b:c]` | `'NoneType' object is not subscriptable` |
| `len(s)` | `object of type 'NoneType' has no len()` |
| `s + t`, with the `None` on the right alone, and `s += t` | `can only concatenate str (not "NoneType") to str` |
| `s + t`, with a `None` on the left | `unsupported operand type(s) for +: 'NoneType' and 'B'` |
| `s += t`, with a `None` on the left | `unsupported operand type(s) for +=: 'NoneType' and 'B'` |
| `s < t`, with a `None` on any side, and `<=`, `>` and `>=` | `'<' not supported between instances of 'A' and 'B'` |

The message of two operands depends on both values when the program runs, so
`Expr::NotNone`, whose text is fixed, does not fit, and it stays as it is. The
prelude has the messages: `unsupported` and `cannot_concatenate` of
`operators.py` for `+`, and `richcompare` for an order, which
`orders_in_prelude` picks for a `Rep::StrOrNone` or a `Rep::None` too.
`raise_builtin` raises the error. In a chain, as `'a' <= s < t`, each pair goes
to `richcompare`, also a pair of two `str`s. A chain with a `==` beside the
order of a `None` is refused, and `s == t < 'z'`, which a program may have,
stays as it is.

CPython runs the index, the bounds and the other operand before the error, and
so the test of `None` comes after them: `s[1 // 0]` raises `ZeroDivisionError`.
The value and the operands are held first (`hold`, and `hold_nodes` with
`substituting` for the parts of a subscript, without a bound that is the literal
`None`). The `__index__` of an index or of a bound, and the test of a step of
zero, come after the test of `None`: CPython does not call `__index__` for a
`None`.

The tests go in the arm of `+` for a `str`, and in the last case of `subscript`
and of `len`, where the compiler refuses the type today. They do not go at the
start of `binary`, where the prototype had them. A program reaches `binary` with
a `None` that is right, as `'%s' % s`, or `obj + s` with an `__add__` that takes
a `str | None`, and the prototype raised an error for both. A test has the two.

The rule does not ask whether the file is of the library. The checker refuses
these operations in a program, before the compiler reads it. A type that a call
makes old, as the one of a field after a test, is not a `Rep::StrOrNone`: the
value is narrowed first, and stops with the limit that it has today.

A second prototype, on 2026-12-28, had this design, and gave the output of
CPython for each row, with a `None` on each side and on both, and with the
effects above. With it and the mark of the first prototype, the two files as
they are passed the two tests of `test_html.py`.

Every other operation on a value that may be `None` stays refused, as `s * 2`,
`x in s`, `for c in s`, `int(s)`, `int | None` in arithmetic, or an item of a
`list | None`. No file of this wave has one. `html.parser`, `string` and `json`
bring theirs.

### A parameter with two types in the compiler

The variable of the parameter holds the join of the two types, and the
signature keeps the type of the parameter. `emit` gives the parameter of the
wasm function the type of the variable, and nothing converts the argument. This
works when a value of the first is one of the second in wasm. Two cases make an
invalid module, a panic of spython:

- a `bool`, which is an `i32`, in any function;
- any parameter whose type changes its `Rep`, as a `str` or a `Match`, in a
  `def` inside a function, whose wasm type comes from the type of its value. An
  `int` works there, since its parameter is a uniform value.

No file of this wave has one, so the compiler refuses the two with "a parameter
that takes a value of another type". A `def` inside a function that captures
such a parameter reads the join of the types, and an operator on it is refused,
as today.

### What the checker says of the files

The errors of ty stay in the test `the_checker_finds_nothing_in_the_library`,
as entries with the file, the lint and the line. A run of the test with the two
files gave 19 diagnostics, and no other lint:

| Lint | Lines |
| --- | --- |
| `not-subscriptable` | the six lines with `s[...]`, one of them with two |
| `invalid-argument-type` | the line with `len(s)` |
| `unsupported-operator` | `return '&' + s` |
| `dynamic-type` | the same six lines, for `str \| Unknown`, and `return '&' + s`, for `Unknown` |
| `possibly-unresolved-reference` | `del name, codepoint`, twice |

An entry covers all the diagnostics of its lint in its line, so they are 16
entries. An entry that nothing uses fails the test. The compiler takes the type
of a result from the value and not from ty.

The test compares the end of a path as a string with `/`, but a path of ty has
`\` on Windows, where the CI of `main` runs the tests of `engine`. It takes
`SystemPath::ends_with`, which compares by component. The entries of `bisect.py`
need this too.

`library::packages` gives `html` once for each file, so the message of
`unavailable-module` has it twice. It has to give each name once.

### A number over 31 bits

`html.unescape('&#1000000000000000000;')` gives `'\ufffd'` in CPython. The
compiled program stops in the `int(...)` of `_replace_charref`, with the message
that the result does not fit in an `int`, as for each number from 1073741824
on, which CPython gives as `'\ufffd'`. This is the limit of "Out of scope",
which `json.loads('12345678901')` has too. It is a stop and not a wrong
result, so `html` comes in with it. The line of `test_html.py` that needs it is
out, since its literal does not compile either, and a test of ours has the
number in the text and expects the stop.

Plan 021 lifted the limit: an `int` has any size, and the line is back.

### Steps

1. The order of a `str | None` raises `TypeError`, by `richcompare`. The tests
   are in `compiler/tests/run/unknown.rs`, with the lint of ty let through: a
   `None` on each side and on both, the four orders, and a chain that stops
   before the `None`.
2. The subscript, `len` and `+` of a `str | None`, in a commit for each. The
   tests have a `None` and a `str` for each row of the table, an index, a bound
   and an operand with an effect or an error, an `__index__`, a step of zero,
   and the two operations of a program that take a `None`.
3. In the fork, the mark `"binds"`, with an mdtest: the type after the
   assignment, the type that a caller sees, a parameter without the mark, and
   `Annotated[T, "binds"]` and `Literal["a", "binds"]`, which are no mark.
   The push to `spython-0.6` needs the ok of the user. Then
   `cargo update -p ty_python_semantic` here, and the refusal of the two
   parameters of "A parameter with two types in the compiler". Its tests write
   the mark with `Annotated` imported as `__spython_Annotated`, in an import of
   its own, and let the lint `reserved-name` through.
4. `html` and `html.entities`: the two files, `stubs/html/__init__.pyi`, the
   allowlist, the entries of the checker, and `test_html.py` in
   `compiler/tests/library/`. Before them, in commits of their own, the paths of
   the test of the checker and the names of `library::packages`. The message in
   `cli/tests/cli.rs` that lists the modules gets `html`. Tests of ours: each
   form of the import, a program with an `html/` beside it, the stop of the
   large number, and the refusal of `html.parser`, which CPython has and we do
   not. `README.md` and `docs/`, when they list the modules.
5. The end of the wave, as "Steps" says, with the time of `spython check` for
   `print(1)` and for `import html`, the size of the binary, and the size of the
   module of `import html`. `html/entities.py` has 75 KB, and the join reads it
   at each run, also for `print(1)`. The times are the medians of 60 runs of the
   release build, as in wave 1, at the first commit of the wave and at the last,
   on the same machine. In a debug build, `print(1)` went from about 30 to about
   32 ms with the prototype. When the time of `print(1)` grows by more than 10%,
   about 2 ms, the item of `PENDING.md` on the join comes next.

### Options

How ty learns of the parameter:

- (a) A mark in the annotation, under a name that only the join writes. Chosen:
  the fork changes in two functions, and no other file changes its types.
- (b) A setting with the directory of the library, as the first plan said. It
  goes through the index of ty, reaches every parameter of the library, and
  each `m = {}` of one loses its type.
- (c) Another name for the parameter in the file. The join only inserts text,
  and the file stays as it is.

Where the `None` goes:

- (a) A test at each operation, in the compiler. Chosen: the error is the one of
  CPython, at its place.
- (b) `Match.group` that gives `str` in the library alone. A `None` would then go
  on as a `str`, and the types would say something false.
- (c) A type for the variable in our stub, `s: str`. The error would come from
  the assignment, where CPython has none.

## Options

### Where the types of a file of CPython come from

- (a) A copy annotated by hand, with a mark at each change. The first draft,
  refused by the user.
- (b) One text made from the file and the stub, with a map of places. Chosen:
  the file in the repository is the one of CPython, a class is one class, and
  ty changes little: the parameter that only binds, the place of three
  names, and the limit on a loop.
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
- (b) In stubs of ours beside the files. Only for what typeshed cannot have,
  the private functions and the ones inside others.

## Out of scope

- An `int` over 31 bits. `json.loads('12345678901')` stops the program with
  the limit. It is the next large decision after this plan. Plan 021 lifted
  this limit.
- `bytes`, which has a plan of its own before wave 4.
- `getattr` with a name from run time.
- The `unittest` of CPython, and its tests without a change.
- The rustpython backend, which is behind a feature.

## Decisions of the user

On 2026-12-14:

1. `AGENTS.md` says now that spython is a compiler of general use, and the
   README and the help of the CLI change at the next release.
2. The lints of level 5 stay as they are for the code of a user. The plan of
   the dynamic values splits what the compiler needs from what is style.
   Reopened on 2026-12-27: the lints of style become warnings (plan 020).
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
7. The plan of the generic functions and classes comes after wave 1, with the
   mechanism proven, and the other waves of this plan come after it. The feature
   serves every program, and `heapq` and `bisect` need it.

8. `json` waits for `bytes`, and then comes with no entry in `CHANGES`: the
   user does not want a change that is made to be undone later.

9. The same holds for every file with an entry: `stat` waits for an `int`
   over 31 bits, and `_markupbase`, with the `html.parser` that needs it,
   and `string` wait for the `getattr` of the dynamic values. `CHANGES` is
   then empty for every module that lands.
10. The user approved the dependencies `ty_vendored`, `ruff_python_parser`
    and `ruff_python_ast` of our fork, and the push of the changes of wave 1
    to its branch.
11. `operator` waits for the plan of the dynamic values, and not for the
    plan of the generic functions, which changes decision 5 (decision 4 of
    `plans/done/016-generic-functions-and-classes.md`).

## Notes of the work

- `CHANGES` is not in the crate: no file of the plan has an entry, and code
  for a case that nothing uses does not go in. The first entry brings it.
- `typed` takes what the files of waves 1 and 2 have. An overload, an alias,
  a condition or a function from another stub, in a stub, is an error of the
  join, until the module that has it comes. The same goes for `Any`, for a
  parameter with another name in the stub, and for an attribute with a value
  in the class.
- The crate also takes `ruff_text_size`, of our fork and in the build today:
  the trees of `ruff_python_ast` give their places in its types.
- Of the files of wave 1, none assigns another type to a parameter, so the
  parameter that only binds, of step 3, goes to wave 2 with `html`, which
  needs it. The rules for a file of the library are the test
  `the_checker_finds_nothing_in_the_library` of `engine`.
- `colorsys` is in, and needs no import of its stub, no private module, no
  package and no import of another module of the library. The skipped
  imports come with `textwrap`, and the directories in `write_into` and
  `OverlaySystem::new`, the refusal of a private module in `check_module`
  and the imports of the library in `visit_module` with the first module
  that has each one.
- `keyword` is in, with no change and no stub of ours. `iskeyword` has the
  type of `frozenset.__contains__`, so it takes any object, as in CPython,
  and not only the `str` that typeshed gives.
- `textwrap` is in, with no change and no stub of ours. The added imports
  keep their names in the module, which the decorator `overload` needs, and
  load nothing. The attributes with a value in the class keep the type that
  ty infers from it, so the join adds none. The rules for the code that a
  person writes do not hold in the library, as the annotations that are
  missing, and the test of `engine` names them.
- The compiler reads no code that a constant test leaves out, in any form,
  since the checker gives no type to it.
- The checker takes `is` with a `bool` on one side at level 5, in a program
  too, by a decision of the user. The levels below refuse it.
- `split`, `rsplit` and `splitlines` of a literal give a `list[str]`, by a
  change of typeshed in the fork of ruff.
- Wave 1 costs no time that a run shows: `spython check` of `print(1)` in the
  release build has a median of 21.5 ms at 83d3cbe7 and of 21.3 ms at
  75501b22, over 60 runs each, and 23.0 ms with an import of `textwrap`. So
  the texts of all the modules are still made once. The binary goes from
  28256904 to 28410760 bytes.
- The tests of CPython for the three modules of wave 1 pass, 66 of
  `textwrap`, 7 of `colorsys` and 7 of the 11 of `keyword`. The other four
  need `exec` and an assignment to a name of a module.
- An error of the compiler carries the text of its file when the file is
  ours, so `prelude_source` is private and the CLI opens only the files of
  the program.
- `html` and `html.entities` are in, with no change and one stub of ours, for
  the parameter of `_replace_charref`. The two tests of `test_html.py` pass,
  without the line of the number over 31 bits.
- Two rows of the wave reach a program. A chain as `'a' < 'b' < x`, where the
  class of `x` has the method of the order, compiles, since each pair of a chain
  with a special method goes to `richcompare`. A step of zero in a slice raises
  its error before the `__index__` of a bound, an old difference from CPython
  that the tests of the subscript found.
- A parameter with the mark in a `def` inside a function also works for a
  `float`. The refusal covers a `bool` anywhere, and there every other type that
  is not an `int`, a `float` or a uniform value.
- Wave 2 costs the run little: `spython check` of `print(1)` in the release build
  has a median of 22.8 ms at f48ba085 and of 23.3 ms at 08f9fc7c, over 60 runs
  each, in turns, and 23.4 ms with an import of `html`. The binary goes from
  28991880 to 29095784 bytes. The module of a program that imports `html` has
  about 412 KB, with the tables of the entities and `re`. The modules of the
  corpus have 1463748 bytes, as before.
- `/code-review medium` of wave 2 found nothing, and `/simplify` gave three
  commits. The tests cover 96.04% of the lines. Two runs of `make coverage`
  failed by the limit of 10 seconds of `PENDING.md`, with other programs on the
  machine, so the number joins the second run with one of the tests that it
  left out.
