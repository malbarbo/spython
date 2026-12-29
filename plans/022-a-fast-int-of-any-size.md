# Plan: a fast int of any size

Status: draft

Plan 021 gave an `int` any size, with the simplest algorithms on digits of 15
bits. This plan makes them fast, with the same results. The backend of
WebAssembly of Gleam, which sgleam uses, has an `Int` of 64 bits that fails
when it overflows, and it is to get an `Int` of any size by the same strategy.
So each choice here holds for a module of WasmGC without JavaScript, and "The
strategy, for another compiler" says what does not depend on Python.

## What was measured

On 2026-12-29, at 6df32572, on an Intel Core Ultra 7 265K, with deno 2.9.8 (V8
15.0) and CPython 3.13.5. The time of a program is the least of 3 runs of the
whole process, less the time of a program that does nothing, so the small ones
of CPython are rough.

| Program | spython | CPython | Ratio |
| --- | --- | --- | --- |
| 3 million `acc + a + i`, 62 bits | 165 ms | 92 ms | 2 |
| 300 thousand `(a + i) * (a - i) % m`, 62 bits | 109 ms | 28 ms | 4 |
| 20 thousand `(a + i) // b`, 2000 by 1000 bits | 198 ms | 30 ms | 7 |
| 20 thousand `(a + i) * (a - i)`, 1000 bits | 153 ms | 19 ms | 8 |
| 200 `str(a + i)`, 4200 decimal digits | 372 ms | 40 ms | 9 |
| 2 `pow(a, m - 2, m)`, 1024 bits | 98 ms | 6 ms | 16 |
| 300 products of 10 thousand bits | 200 ms | 12 ms | 17 |
| 3 products of 100 thousand bits | 226 ms | 6 ms | 38 |

Prototypes in WAT of the product of school, in V8, the least of 5 runs, for one
product of two numbers of the same size:

| Bits | 15-bit digits | 30-bit | 32-bit | 32-bit, linear memory | CPython |
| --- | --- | --- | --- | --- | --- |
| 960 | 2445 ns | 602 ns | 492 ns | 462 ns | 470 ns |
| 9600 | 245.7 us | 60.8 us | 49.4 us | 52.3 us | 23.5 us |
| 96000 | 26.7 ms | 5.8 ms | 4.9 ms | 4.5 ms | 0.96 ms |

CPython takes Karatsuba in the last two lines. The same prototypes add two
numbers of 41 to 63 bits in 1.6 ns when the object holds an `i64` alone, and in
1.7 ns when it also has a sign and a null reference to digits. The first line
of the first table gives about 27 ns for each addition today.

## The strategy, for another compiler

1. **Three sizes, one form for each value.** An `i31ref` when the value fits in
   31 bits, an object with an `i64` when it fits in 64 bits with a sign and not
   in 31, and an object with a sign and digits otherwise. Equality of two forms
   is false without a look at the value.
2. **Digits of 32 bits in an array of `i32`**, the least first, the last one not
   0, with the products in an `i64`: `x * y + r + carry` is at most
   `(2^32 - 1)^2 + 2 * (2^32 - 1)`, which is 2^64 - 1, so no bit is lost. All
   the arithmetic of the digits is without a sign.
3. **The generated code has the fast path of 31 bits alone.** It calls a
   function of the runtime for the rest, which tests the 64 bits first.
4. **An overflow of 64 bits needs no wider type.** A sum overflows when both
   operands have a sign other than its own. A product of `a` and `b` fits when
   `clz(|a|) + clz(|b|)` is 65 or more; the others go to the digits.
5. **The algorithms by size**: the product of school, a square that computes
   each pair of digits once, and Karatsuba from a measured size up; algorithm D
   of Knuth; the division by one digit with `i64.div_u`; the text by 10^9.
6. **The tests** compare each function with a reference on numbers around the
   powers of 2 that limit the forms: 2^30, 2^31, 2^32, 2^62, 2^63, 2^64, each
   more and less 1, and on digits of 0, 1, 2^31, 2^32 - 1 and random ones.

What another compiler changes is who writes the functions. Here it is the
prelude, in Python.

## The representation

```python
@final
class BigInt:
    value: I64           # the number, when there are no digits, or else its sign, -1 or 1
    digits: Array[I32]   # empty when the number fits in an I64
```

`BigInt` stays one class, so the tests of `int` in the prelude and in the
emitter, and the alias `Integer`, do not change. The digits of a number that
fits in an `I64` are one empty array, which all of them share.

The constructor is called in two functions alone: one takes an `I64` and gives
an `int` or a `BigInt` without digits, and `normal` takes a sign and digits,
drops the last zeros and calls the first one when 64 bits are enough.

## Options

- **The digit.** 30 bits, as CPython has, keep a carry without care and took 22%
  more time than 32 in the prototype. 64 bits need the high half of a product,
  which is four products of 32 bits, until WASM has `i64.mul_wide_u`; so they
  gain nothing. 15 bits are the ones of today.
- **Two classes, or one.** A class for 64 bits and another for the digits have
  no invalid state, but each `isinstance` of the prelude and each test of the
  emitter would be two. The prototype shows no difference in time.
- **No form of 64 bits.** With digits of 32 bits alone, a sum of two numbers of
  62 bits still makes an object and an array and loops. These are the most
  usual large numbers: hashes, masks, times in microseconds, `random`.
- **An `i64` in the variables.** It is the fastest for such numbers, but an
  `int` lives in a uniform value, and the analysis that finds a variable with
  only numbers of 64 bits does not exist. Out of scope.
- **Rust in the linear memory**, by `num-bigint`. The product in linear memory
  takes the time of the one in a GC array, so what is left is a copy of the
  digits, an allocator and a dependency.
- **The `BigInt` of JavaScript.** sgleam runs on WAMR, which has none.
- **A crate that writes the functions for the two compilers.** They use
  different versions of `wasm-encoder`, Gleam writes its functions with
  `walrus`, and the prelude is in Python by an earlier decision. Only the
  strategy and the numbers of the tests are shared.
- **Montgomery for `pow(a, b, m)`.** CPython has none, and the product and the
  division of 1024 bits should come near its time. Out of scope.
- **Toom-Cook, the division of Burnikel and Ziegler, and a text below quadratic
  time.** They pay from thousands of digits up. CPython refuses the text of
  more than 4300 decimal digits, and it has no Toom-Cook. Out of scope.

## The steps

Each step runs `make check` and `make test-rs`, and its commit has the times of
the lines of the table that it changes, before and after.

1. **The programs of the table in the repository.** `scripts/measure_int.py`
   writes the eight programs, runs each on spython and on CPython, compares the
   output and prints the table. It takes under a minute.
2. **The instructions.** `I64` gets `-`, `<` with a sign, a `<` without one, the
   division and the rest with and without a sign, the shift with a sign and
   `clz`, and the conversions with an `I32` without a sign. Each is an
   instruction of WASM, with its model in `compiler/tests/prelude/intrinsics.py`
   and a test of its limits.
3. **Digits of 32 bits**, in `big.py`, in the literals of
   `compiler/src/lower/big_int.rs`, and in `int.py` and `builtins.py`, which
   write and read the digits of `int(s, base)`, `bin`, `hex` and `oct`. The
   model `compiler/tests/prelude/big.py` gets the numbers of item 6 of the
   strategy.
4. **The numbers of 64 bits**: the field `value`, and a first test in the sum,
   the difference, the product, the division, the rest, the shifts, the bits,
   the order, the hash, the text and the conversions with a `float`.
5. **The square and `pow`**: a square of its own, and `pow` with a window of
   bits of the exponent when the measure pays for it.
6. **The text and `int(s)`** by 10^9.
7. **Karatsuba**, for two numbers with more digits than a size measured in this
   step, with the longer one cut into pieces when the sizes differ. It enters
   each program with a `*` of two `int`s, so the step also gives the bytes that
   it adds.
8. **The end**: the table again, the size of the corpus, which was 1811901 bytes
   at the end of plan 021, `make test`, `make coverage`, `/code-review medium`
   and `/simplify`.

## The goal

Up to 2 times the time of CPython for the lines of 62 bits, of 1000 bits and of
`str`, and up to 4 times for the others. A line that stays above it is explained
in "What landed".

## Out of scope

- `int.to_bytes` and `int.from_bytes`, which wait for `bytes`.
- The change of the compiler of Gleam, which gets a plan in its repository.
