# Pending

What is open, one line each, with where its detail lives. This file is an
index: the plan or doc it cites is the source of truth. The commit that
closes an item deletes its line; the commit that opens one adds it. Checked
against the tree on 2026-11-18, at `45ac4e3`.

## Next

- **Slice 7b, tuples** (`docs/pt-br/plano-fatia-7-linguagem.md`, "7b"):
  7a is done, reviewed and simplified; item 14, the tuple type with its
  operations, comes first.

## Waiting on a decision (the user's)

- **The pygments request, part (a)**: an unannotated method that overrides
  an annotated method of the base, with the same parameters, skips
  missing-parameter-annotation and missing-return-annotation.
- **The pygments request, part (b)**: a class attribute assigned a literal
  needs no annotation (str, int, bool and float literals, and a tuple,
  list or set of str literals). The pygments session wants the hash of the
  commit.
- **Push**: `wasmgc` is 95 commits ahead of `origin/wasmgc`, and `main` is
  2 ahead of `origin/main`.
- **The backup branches**: `backup-before-reword` and
  `backup-before-reword-2` can go.

## Found on the way, not fixed

- The checker refuses `f(True)` for an `int` parameter, but accepts
  `V() * True` when `__mul__` takes `n: int`; the wasmgc backend then
  refuses it with "an operator with an operand of this type".
- A method call on a union of the student's classes (`x.f()` with
  `x: A | B`) is refused with "a call of this method".
- A recursion that fills the stack becomes `RecursionError` under
  wasmtime only (`compiler/src/trap.rs`); deno and the browser do not
  translate the trap.

## The compiler, left for later

- `None` as a common `Rep` with one join per name, and `names_in` with
  `named_in` in one pass (the review of 7a items 7 and 8).
- The flexible representation of PEP 393 (i8/i16/i32) for `str`, once
  `str` has more operations (the compiler review of 2026-11-08, item 7).
- `math.fsum`, `prod`, `sumprod` and `dist`; `frexp` and `modf` are 7b
  item 17.
- CPython 3.13.15 deletes `__file__` and `__cached__` before the
  traceback, so the NameError candidates change; when Debian moves past
  3.13.5, the two tests of the 750 limit and the table of globals change.

## The image library, left for later

- The docs page of the library, with the values that raise ValueError.
- The alignment of an odd stroke wider than 1, decided together with
  sgleam.
- A huge finite number that becomes inf mid-computation (1e308) still
  raises OverflowError in `to_svg`.
- Step 5 of the image port, in sgleam: questions 2 to 8 of
  `~/projetos/sgleam/IMAGE.md`.
- Nested `Combination` and a lazy scale node, as Racket's 2htdp does, to
  make `beside` and `scale` in a loop linear.
