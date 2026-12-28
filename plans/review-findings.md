# Findings of the review of the code of 2026-12-26

This is not a plan: it is the input for the plans of the fronts of the review
(`plans/done/017-a-review-of-all-the-code.md`). It had 231 findings, 42 of them
bugs: 8 of high severity, 49 of medium and 174 of low. The lines are the ones of
fcb5db85.

`plans/done/018-the-bugs-of-the-review.md` closed the bugs, and
`plans/done/019-the-findings-of-the-review.md` the rest but the one below.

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

## Against a recorded decision

Only the user reopens the decision.

- **R172**, low, `engine/src/checker.rs:893`: `float-exponent` refuses `0 ** x`
  in the wasmgc backend for an error that only RustPython has.
  Also: `engine/src/checker.rs:900`, `engine/src/checker.rs:858`,
  `engine/src/lints.rs:380`.
  Decision: decision 2 of plan 014.
  Proposal: In the branch !can_be_negative, report only when the backend is
  RustPython, behind the cfg of the feature, and return with no error for
  WasmGc. Correct the doc of check_float_exponent and decision 11. Move the CLI
  test of the zero base to the feature. In
  level5_rejects_a_float_exponent_with_a_base_that_can_be_negative, take out
  the lines `0 ** x` and `0.0 ** x` and lower the count. Add a test of the
  compiler that compares `0 ** x`, `0.0 ** x`, `b ** x` and `pow(False, x)`
  with CPython for x of -0.0, 0.5 and -1.0, and check that a `bool` base
  lowers.
