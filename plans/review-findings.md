# Findings of the review of the code of 2026-12-26

This is not a plan: it is the input for the plans of the fronts of the review
(`plans/done/017-a-review-of-all-the-code.md`). It had 231 findings, 42 of them
bugs: 8 of high severity, 49 of medium and 174 of low. The lines are the ones of
fcb5db85.

`plans/done/018-the-bugs-of-the-review.md` closed the bugs.

Agents read all the code and others tried to refute each finding. One was
refuted. 41 hold only in part: "Seen" then says what is there. "Seen" and
"Proposal" are the words of the agent that checked. The bugs were run again
after that. The rest was checked only by sample, so a plan checks a finding again before it uses it, and may
refuse the proposal. It deletes a finding from this file when it closes or
refuses it, and its line of `PENDING.md`.

High is a wrong result, a crash or an internal error that an ordinary program
can meet, or a design that already made a change wrong. Medium is a wrong result
that only a rare program meets, or what costs time in most changes near it. Low
is the rest.

## Repeated decisions and long functions

- **R169**, low, in part, `engine/src/checker.rs:1451`: Four functions walk the
  targets of an assignment, and the lint of variable names knows fewer binding
  forms than the scope walker.
  Also: `engine/src/checker.rs:1470`, `engine/src/checker.rs:2547`,
  `engine/src/checker.rs:2561`, `engine/src/checker.rs:1486` and 2 more.
  Seen: visit_assign_target_subexprs and visit_target_reads have the same body
  on two visitors, and the lint of names misses the walrus: a program with `(Y
  := x)` in a function gives no naming error, and `Y = x` does. The recursions
  are about eight lines each. The lint also has a fault that the finding does
  not name: `global X` and then `X = 2` in a function is refused as "Variable
  `X` in function should be lowercase", though X is a name of the module. The
  bindings of the walker cannot be used as they are. They hold the names of
  nested `def` and `class`, which have lints of their own, and the captures of
  a pattern and the imports go only to locals, without a range.
  Proposal: Write one free function that gives the names of a target and one
  that gives its subscripts and attributes, and use them in both visitors. Have
  the scope walker record each binding with its range and its kind (variable,
  def or class, import, capture). Run the lint of names over the variables and
  the captures of a function, without the names in `global` and `nonlocal`, and
  drop the calls of check_assign_target_names from visit_stmt. unused-variable
  keeps reading only the kinds it reports today.

## Against a recorded decision

Only the user reopens the decision.

- **R022**, medium, `compiler/prelude/__spython_prelude__/dict.py:898`:
  `set_like_contains` stops at a view of the pairs that
  `DictItems.contains_object` already answers.
  Also: `compiler/prelude/__spython_prelude__/dict.py:837`,
  `compiler/prelude/__spython_prelude__/dict.py:780`,
  `compiler/prelude/__spython_prelude__/dict.py:882`,
  `compiler/prelude/__spython_prelude__/dict.py:926` and 1 more.
  Decision: plan 009, item 25: the prelude could not take apart a pair of a
  value of any type. `DictItems.contains_object` now does.
  Seen: Ran `d.items() >= s`, `s <= d.items()`, `d.keys() <= e.items()` and
  `{(1, 2): 0}.keys() == {1: 2}.items()`: spython stops in all four and CPython
  prints True. The message speaks of a view of the keys that the first two do
  not have. The reason in the comment, in plan 009 (item 25, 'o prelude não
  desfaz um par de um valor de qualquer tipo') and in the test no longer holds,
  since `DictItems.contains_object` in the same file takes the tuple apart, and
  `(1, 2) in xs` of an Iterable of the items prints True.
  Proposal: In `set_like_contains`, add `if isinstance(other, DictItems):
  return other.contains_object(x)`, remove the comment, and end with an error
  for a value that `set_like_len` does not take, so no wrong value passes in
  silence. `DictItems.within` may keep its branch, which saves the tuple. Turn
  the test of tests/run/dict.rs into `same_as_cpython` and add the four
  comparisons above.
  Joined: R015, The reason why a view of keys cannot compare with a view of
  pairs no longer holds, and the program still stops there.
- **R171**, medium, `engine/src/checker.rs:1721`: `needless-bool` and
  `true-false-comparison` give an advice that changes the program when the
  value is not a `bool`.
  Also: `engine/src/checker.rs:1520`, `engine/src/lints.rs:687`,
  `engine/src/lints.rs:755`.
  Decision: decision 2 of plan 014: the lints of level 5 stay as they are. It
  is about which ones run, not about a wrong advice.
  Seen: I ran them at level 5. `if xs: return True else: return False` with a
  `list[int]` is refused with "Return the condition directly", and `return xs`
  is then refused as invalid-explicit-return. `x == False` with `bool | None`
  is refused with the advice `not value`, which changes the result for None. `x
  == True` with an `object` and `n == True` with an `int` are refused too, and
  `f(1, 2)` prints True in CPython, where the test is not redundant. Decision 2
  of plan 014 keeps the lints of level 5 as they are, but it is about which
  lints run and not about a wrong claim of a message. An ordinary valid program
  is refused, and the advice changes what it does.
  Proposal: Move the test of check_bool_ctx to a method is_bool(expr). In
  check_needless_bool, report only when the condition is a `bool`. In
  check_literal_comparisons, report TRUE_FALSE_COMPARISON only when the other
  side of the pair is a `bool`. An expression without an inferred type is not
  reported. Say in the docs of both lints that they need a `bool`. Tell the
  user, since decision 2 of plan 014 touches it.
- **R172**, low, `engine/src/checker.rs:893`: `float-exponent` refuses `0 ** x`
  in the wasmgc backend for an error that only RustPython has.
  Also: `engine/src/checker.rs:900`, `engine/src/checker.rs:858`,
  `engine/src/lints.rs:380`.
  Decision: decision 2 of plan 014, as R171.
  Proposal: In the branch !can_be_negative, report only when the backend is
  RustPython, behind the cfg of the feature, and return with no error for
  WasmGc. Correct the doc of check_float_exponent and decision 11. Move the CLI
  test of the zero base to the feature. In
  level5_rejects_a_float_exponent_with_a_base_that_can_be_negative, take out
  the lines `0 ** x` and `0.0 ** x` and lower the count. Add a test of the
  compiler that compares `0 ** x`, `0.0 ** x`, `b ** x` and `pow(False, x)`
  with CPython for x of -0.0, 0.5 and -1.0, and check that a `bool` base
  lowers.
