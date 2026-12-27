# Plan: the findings of the review that are not bugs

Status: draft

The review of all the code (`plans/017-a-review-of-all-the-code.md`) left 189
findings in `plans/review-findings.md` after plan 018 closed the bugs: 1 of high
severity, 22 of medium and 166 of low. This plan takes 186 of them, in three
waves. The other three go against a recorded decision (R022, R171 and R172), and
the user settles them one at a time, outside this plan.

Plan 017 thought of one plan for each front. The user chose one plan for all on
2026-12-26: the 23 of high and medium severity first, but for the two that wait
for a decision, and then the low ones by the code that they touch and not by
their theme, so that each file is opened once.

This file does not repeat the findings. It says the order, what goes together,
and where the work differs from the proposal.

## Rules

- Each finding is checked against the code of the day before its change. Only a
  sample of them was checked by hand, and 41 hold only in part. A finding is
  refused when it no longer holds, when the change is not shorter or clearer
  than what is there, or when it costs speed or size that nothing pays for. The
  refusal and its reason go to the list "Refused" of this plan.
- A finding that is closed or refused leaves `plans/review-findings.md` in the
  same commit, with its line of `PENDING.md`, if it has one.
- A commit closes one finding, or the ones that are one change. A move is a
  commit of its own, with no other change, and so is a rename.
- A move, a rename or a change of types gives the same bytes. Step 1 makes the
  command that compares them. A change that is meant to give other bytes says
  so in its commit, with the size of the corpus before and after.
- A change of behavior has a test that is seen failing first, and the expected
  result comes from CPython 3.13.5. A refactor needs no new test when the
  present ones cover it.
- A program that runs right today keeps running. A finding whose change would
  refuse one goes to the user.
- A bug found on the way is fixed in a commit of its own, before the refactor
  that met it.
- No step of plans 014 and 016 runs at the same time.

## Steps

### Wave A, the findings of high and medium severity

1. The net under the refactors:
   - R263: two tests stop sharing the name of their files.
   - `scripts/same_modules.sh`, which hashes the modules that `make test-rs`
     leaves in `target/tmp` and compares them with the hashes of an earlier
     run. Two runs on one commit come first, to show that the modules are
     stable.
   - R261: a probe says why it is refused.
2. R232, `struct Context`: one cell and one `entering`, in place of the 13
   cells. The caller names what crosses over. It comes before the moves, since
   it changes the functions that step 3 moves.
3. One subject in each file of `lower/`, moves only, one commit for each file
   that is made. The low findings on where the code of `lower/` lives go here,
   as they are the same moves:
   - out of `class.rs`: R199, R005, R207, R211;
   - out of `mod.rs`: R208, R202, R200;
   - out of `expr.rs`, `call.rs` and `stmt.rs`: R204, R201, R205, R206, R210,
     R212, R047, R093;
   - out of `prelude.rs`: R209.
4. The types that hold a class and a call, after the moves:
   - R218, `struct Field` in place of five parallel vectors;
   - R031, what only one kind of class has goes to that kind;
   - R222, `PreludeClass` in place of pairs of strings;
   - R073, `CallArgs`;
   - R147, `Site` with three variants;
   - R079, with R086: the use of a narrowed tuple is a value, not the shape of
     the IR. Programs that stop today run, so it has tests.
5. The decisions that are taken twice:
   - R032, one `special_form`, with R067, which joins the two lists of
     operators;
   - R041, `lower_program` runs until no step does work;
   - R048, one constructor of a comparison;
   - R134, with R135: `Layout` has the order of the rec group and of the fields
     before the ones of a class.
6. What the user and the reader see:
   - R247, with R089: `library` is the files of CPython, and the six others are
     the enum `KnownModule`;
   - R256, a refusal names the type.

### Wave B, the low findings of `lower/`

7. Classes: R004, R006, R007, R008, R009, R010, R034, R035, R036, R114, R237,
   R243, R250, R252.
8. Scopes, modules and the state of the lowering: R042, R043, R072, R077, R078,
   R090, R101, R105, R106, R213, R220, R240, R242.
9. Reps and conversions: R049, R069, R083, R084, R085, R226, R238, R246, R248.
10. Calls, operands and the copies of the prelude: R044, R045, R056, R059, R060,
    R061, R062, R063, R074, R075, R234, R239, R241, R245.
11. Special methods and protocols: R066, R068, R070, R223, R257, R258.
12. Containers and iteration: R040, R050, R080, R081, R082, R098, R099, R100,
    R249.
13. Exceptions and format: R088, R113, R244.
14. R262, the list of the messages of refusal without a test.

### Wave C, the low findings of the rest

15. The IR: R146, R152, R153, R225, R228.
16. The representations of the emitter: R025, R116, R118, R119, R121, R122,
    R123, R124, R125, R126, R127, R215, R251.
17. The rest of the emitter, the traps and the runner: R130, R131, R132, R136,
    R137, R138, R139, R140, R141, R142, R145, R214, R217, R255.
18. The tables of CPython: R149, R150, R151.
19. The prelude: R016, R017, R018, R019, R020, R155, R156, R157, R160, R162,
    R164, R165, R166, R167. The ones on the engine of `re` and on the search of
    a container are measured in V8.
20. `compiler/builtins` and `compiler/library`: R104, R107, R108, R192, R193,
    R194, R195, R196, R197, R198, R267.
21. The engine: R169, R170, R173, R174, R175, R176, R177, R178, R184, R185,
    R188, R191.
22. The CLI, the tests and the docs: R186, R187, R189, R190, R264, R265, R266,
    R268, R269, R270.

Each wave ends with `make check`, `make test`, `make coverage`, `/code-review
medium` and `/simplify`, with the size of the corpus before and after. Wave C
also runs `make check-interpreter` and `make test-interpreter`, since it changes
the engine. The plan is done when `plans/review-findings.md` has at most the
three findings that wait for the user; without them the file is deleted.

## Options

### How to cut the work

- One plan for each front of the review, as plan 017 proposed. Each file of
  `lower/` would be opened in up to six fronts, and the first front, the
  interfaces, has only low findings.
- One plan, the high and medium findings first and the low ones by the code
  that they touch (chosen by the user).
- Only the high and medium ones. The low ones age with each move, and many are
  a few lines in a file that is open anyway.

### The moves before or after the types

- The types first: the diffs are read in the files of today, and then all of it
  moves.
- The moves first, but for R232 (chosen). A move is checked by the bytes alone,
  and the changes of types are then read in small files.

## Out of scope

- R022, R171 and R172.
- The lines of `PENDING.md` that are not findings of the review.
- The modules of the standard library: `bisect` waits for the end of this plan.

## Refused

None yet.

## Decisions of the user

None is known yet; the reviewers of this plan look for them.
