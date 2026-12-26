# Plan: the bugs of the review

Status: draft

The review of all the code (`plans/017-a-review-of-all-the-code.md`) found 42
bugs: 7 of high severity, 27 of medium and 8 of low. Each has its place, what
was seen, a proposal and most of the time a program in
`plans/review-findings.md`, under its id. This plan closes all of them. It is
the first front of the review, before the ones that move code, so that a move
changes no behavior and can be checked by the bytes of the modules.

This file does not repeat the findings. It says the order, what goes together,
where the work differs from the proposal, and the choices.

## Rules

- A commit closes one finding, or the ones with one cause. It has the test, the
  fix, and the removal of the finding from `plans/review-findings.md` and of its
  line from `PENDING.md`. A refactor that a fix needs is a commit before it.
- The test comes first and is seen failing. It is the program of the finding
  and the neighbours that its text names, compared with CPython 3.13.5. For
  each one the plan asks for the other places with the same cause, and they
  close in the same commit.
- `same_as_cpython` passes when both sides end with the same error, so the
  test of a program that runs to its end also asserts the exit 0.
- A program that the compiler does not take after a fix is refused with a
  message, never run with another result. A refusal of a program that runs
  right today is a choice of the user (see "Decisions of the user").
- A finding whose fix is a cost in speed is measured in V8 before and after:
  R013 and R158.
- Each fix is the small one. The designs that would prevent the class of the
  bug, such as `struct Context` (R232), stay for the front of the types.
- No step of plan 016 runs at the same time.

## Steps

Wave A, the bugs of high severity and what shares their code:

1. R274, `print(*xs)` with an Enum. The program asks for the `str` of the
   classes of the items. The other places that take a `*xs` and write its items
   get a test too: `str.format(*xs)` and `sys.exit`.
2. R271 with R038: `load_prelude_globals` and `prelude_copy` set aside the
   comprehension of the module, the handlers, `substitutes`, `set_use` and
   `converting`, through one function that both call. Two commits, one for each
   finding.
3. R260 and R087: `except*` is refused, and `except ()` catches nothing. Two
   commits.
4. R128: the locals of a pending `return` go from `Code` to each `Cleanup`.
5. R001: a refactor first, the one `init_layout` that the six functions read,
   with the modules of the corpus the same byte for byte. Then the order of
   CPython, with the tests that the finding lists.
6. The end of a run, in `cli/src/wasmgc.rs` and `compiler/runner/wasi.ts`:
   R133, the exit code of the program; R143, what the program wrote before a
   trap; and R183, the standard error as it comes, if the user reopens the
   decision of plan 009. In this order, since R183 changes how the trap line of
   R143 is read.
7. The doctests, in `engine/src/doctests.rs`: R180, the string over two lines;
   R182, an example without a statement; and R181, the docstring of a
   definition that did not run. R181 is the largest and comes last.

Wave B, the lowering:

8. Enums: R029, a name given twice; R027, the `return` in an `__init__`; R064,
   `in` with a member of a Flag; R112, `&`, `|` and `^` with an IntFlag on the
   right.
9. Classes: R028, a field annotated twice; R065, `index` and `count` of a
   NamedTuple; R052, a method of `int` or `str` that an enum overrides; R053,
   `object.method(x)`.
10. The order in which code runs: R039, a name read after a walrus; R095, the
    `iter` of `sum`; R094, the `__len__` of an `Iterable`.
11. Functions inside functions: R071, a `del` of a recursive one; R096, a `def`
    with the name of another variable.
12. R273, the chain of comparisons with a call that gives `None`. The one
    `chain` of the first commit of R048 closes it. The second commit of R048
    stays for the front of the repeated decisions.
13. R111, `%` with a `__getitem__` of a subclass.
14. The limits of the compiler: R129, a NamedTuple with a field of its own
    class; R254, a long expression; R253, the thousand parameters.
15. R144, the constant `0 << n`.

Wave C, the prelude, the checker, and the crashes of `PENDING.md`:

16. Containers: R011, `del d[k]` of an empty dict; R012, `xs.remove`; R013, a
    StrEnum key in a dict of `str`; R014, the message of `range.index`.
17. R158, `%d` of an object with `__int__`.
18. `math`: R054, the order of `isclose` and `log`; R055, `dist`.
19. The texts of errors: R154, the traceback of `re.compile`; R159, "Did you
    mean" for a keyword argument.
20. R168, the lints inside `del` and `type`.
21. The lines of `PENDING.md` where a program that the checker takes crashes
    the compiler or ends without a traceback: `**kwargs: Unpack[K]`, a
    recursive alias, a class as the argument of a `Callable | None`, and the
    overload with `float` over a Protocol. Each one is refused with a message
    when the form is not supported. The fifth, a `dict` with other keys under
    `isinstance`, is a hole of the types of Python and stays.

Each wave ends with `make check`, `make test`, `make coverage`, `/code-review
medium` and `/simplify`, with the size of the corpus of programs before and
after. The plan is done when no bug of the review is left in
`plans/review-findings.md` and `PENDING.md`, or each one left has a reason that
the user accepted.

## Options

### All the bugs, or only the ones of high severity

- Only the 7 of high severity, and then the organization. The structure is
  right sooner, but 35 known wrong results stay in the code that moves, and
  their lines and proposals age with each move.
- All of them (chosen). Most are small and have a program and a proposal ready.

### The small fix, or the design that prevents the bug

- The design first: `struct Context` before R271 and R038, the enum of the
  prelude classes before R053. A fix waits for a refactor of many files.
- The small fix with its tests (chosen). The tests then guard the design when
  its front comes. R001 and R273 are the exceptions: there the shared function
  is the fix.

### A long expression (R254)

- Count the depth and refuse over a limit, on the stack that the shell gives.
  The limit would depend on `ulimit`, or be too low.
- Run the check and the compile in a thread with a large stack of fixed size,
  and refuse over a limit measured on it (chosen).

## Out of scope

- The four findings against a recorded decision, but for R183.
- The findings that are not bugs, even in the files that a step touches.
- The other lines of `PENDING.md`: programs that are refused, and differences
  that the user already weighed.

## Decisions of the user

1. R052: a method or a property of an IntEnum, an IntFlag or a StrEnum with the
   name of one of `int` or `str`, as `def title(self)` in a StrEnum, is not
   called through a value of the type `str`. Refuse such a definition, which
   refuses programs that run right today, or find the member at run time, in
   the programs that have such a method.
2. R065: the same for `index` and `count` of a NamedTuple.
3. R183: write the standard error as it comes, against step 24 of plan 009,
   whose reason ended with the runner of our own.
