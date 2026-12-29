# Plan: a fast int of any size

Status: done on 2026-12-29, from f74dbf07 to f4b7d195. The user approved it on
the same day, with Karatsuba, after two subagents reviewed it.

One read the representation and the steps against the compiler. It found that
the empty array needs nothing new, that limits of `**`, `<<`, the text and the
literals count digits, which modules read the digits and the sign outside
`big.py`, and that the time of the start has to come off with the same program.

The other ran prototypes of each algorithm against CPython and wrote "The
algorithms". It found that the test of 31 bits of an index makes the product of
school 40% slower, that the last test of the hash would be wrong with 64 bits,
and a division without a borrow, and it set the goal of each line by measures.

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

On the same machine and versions, more prototypes, which gave the results of
CPython on 11 thousand cases of random and edge digits. The time is the least of
25 runs. A number of the prelude is an `int` of 31 bits whose overflow stops the
program, so each step of an index costs a test: "checked" is the same prototype
with that test in each `+` and `-` of an index and without `wasm-opt`, which is
what the prelude can reach. The loss of `wasm-opt` alone changed the long loops
by less than 7%. CPython was measured by `timeit`, in the process.

| Digits of 32 bits | Prototype | Checked | CPython |
| --- | --- | --- | --- |
| product, 32 by 32 | 0.57 us | 0.80 us | 0.58 us |
| square, 32 | 0.36 us | 0.58 us | 0.33 us |
| `divmod`, 64 by 32 | 0.77 us | 1.00 us | 1.30 us |
| product, 313 by 313 | 53 us | 74 us | |
| the same, Karatsuba from 48 | 26 us | 42 us | 25 us |
| square, 313 | 27 us | 39 us | |
| the same, Karatsuba from 48 | 16 us | 31 us | 19 us |
| `divmod`, 626 by 313 | 55 us | 76 us | 68 us |
| product, 3125 by 3125 | 5.1 ms | 7.2 ms | |
| the same, Karatsuba from 48 | 0.93 ms | 1.7 ms | 1.06 ms |
| text of 436 digits, 4200 decimal | 133 us | 133 us | 167 us |
| `int(s)` of 4200 decimal digits | 46 us | 64 us | 49 us |
| `pow(a, b, m)`, 1024 bits, by bits | 1.94 ms | 2.62 ms | |
| the same, a window of 5 bits | 1.48 ms | 2.04 ms | 2.04 ms |

The tests of an `int` are also about half of the time of today: 300 products of
9500 by 9300 bits took 0.17 s in the module that spython writes and 0.09 s in
the same module with plain instructions in `multiply`, both with the start of
deno. An `I64` has no such test, so with digits in it only the index keeps one.

One step of Karatsuba and the product of school take the same time at 24 to 28
digits in the prototype and at 40 to 48 in the checked one. For the square it is
56 to 64 digits, and 80 to 96.

## The strategy, for another compiler

1. **Three sizes, one form for each value.** An `i31ref` when the value fits in
   31 bits, an object with an `i64` when it fits in 64 bits with a sign and not
   in 31, and an object with a sign and digits otherwise. Equality of two forms
   is false without a look at the value.
2. **Digits of 32 bits in an array of `i32`**, the least first, the last one not
   0, with the products in an `i64`: `x * y + r + carry` is at most
   `(2^32 - 1)^2 + 2 * (2^32 - 1)`, which is 2^64 - 1, so no bit is lost. The
   arithmetic of the digits is without a sign, but for the borrow of a
   difference, which is `i64.shr_s` by 32.
3. **The generated code has the fast path of 31 bits alone.** It calls a
   function of the runtime for the rest, which tests the 64 bits first.
4. **An overflow of 64 bits needs no wider type.** A sum overflows when both
   operands have a sign other than its own, and a difference `a - b` when `a`
   has a sign other than the ones of `b` and of the difference. A product of `a`
   and `b` fits for sure when `clz(|a|) + clz(|b|)` is 65 or more, with `|a|`
   without a sign, so that the one of -2^63 is 2^63. The others go to the
   digits. Some of them fit, as 2^31 * 2^31 and 0 * -2^63 do, and the function
   that makes the one form gives them their 64 bits.
5. **The algorithms by size**: the product of school, a square that computes
   each pair of digits once, and Karatsuba from a measured size up; algorithm D
   of Knuth; the division by one digit with `i64.div_u`; the text by 10^9. One
   function, which adds a digit times a row of digits to another row, does the
   work of the product, of the division and of `int(s)`.
6. **The tests** compare each function with a reference on numbers around the
   powers of 2 that limit the forms: 2^30, 2^31, 2^32, 2^62, 2^63, 2^64, each
   more and less 1, with both signs, and on digits of 0, 1, 2^31, 2^32 - 1 and
   random ones. Random digits almost never reach the step of algorithm D that
   adds back, so the tests count that they reach it.

In V8 the function around an inner loop has to be small. V8 inlines calls up to
a budget of about 4.5 times the size of the function, and each sum of indexes
with the test of 31 bits is a call. When `product` had the code of Karatsuba and
of the square inside, calls of the inner loop were left out, and each `pow` took
25% more time. `--trace-wasm-inlining` shows it.

These choices hold for an engine without the compiler of V8. In iwasm 2.4.3 of
WAMR, with `--interp`, a step of the product took about 15 ns, 25 times the one
of V8, so few and wide digits matter more. Karatsuba began to pay at 24 to 32
digits, and a window of 5 bits took a quarter off `pow`, as in V8. The text took
0.77 ms with two rests in a pass and 1.20 ms by the way of CPython, and to split
the number first made it slower, 1.79 ms. The instructions `array.fill` and
`array.copy` take the place of a loop. On a processor of 32 bits, `i64.mul` and
`i64.div_u` are more than one instruction, and nothing was measured there.

What another compiler changes is who writes the functions. Here it is the
prelude, in Python.

## The representation

```python
@final
class BigInt:
    value: I64  # the number when there are no digits, or else its sign, -1 or 1
    digits: Array[I32]  # empty when the number fits in an I64
```

`BigInt` stays one class, so the tests of `int` in the prelude and in the
emitter, and the alias `Integer`, do not change. The digits of a number that
fits in an `I64` are one empty array, which all of them share: `array_new(0)`
with a literal 0 already gives the one that the module makes once
(`compiler/src/emit/repr/array.rs`), so it allocates nothing and the prelude
needs no global. The test of the form is `array_len(x.digits) == 0`. The sign
is the one of `value` in both forms.

An `int` of the program comes from the constructor in two functions alone:
`int_of_i64`, which exists, takes an `I64` and gives an `int` or a `BigInt`
without digits, and `normal` takes a sign and digits, drops the last zeros and
calls the first one when 64 bits are enough, with -2^63 among them and 2^63 not.
Today `absolute`, `big_of`, `int_of_float` and `scaled` call the constructor
too. In place of `big_of`, a function gives the digits of the absolute value of
an `int` of any form, for the operators that mix a number of 64 bits and a
larger one.

## The algorithms

Each was run against CPython, on the limits of item 6 of the strategy and on
random numbers. The guess and the subtraction of algorithm D were also checked
for every divisor of three digits in the base 8, with all the rests before it.

- **The row**: `row(out, k, y, j, m, d, carry)` adds `d` times the `m` digits of
  `y` from `j` on, and `carry`, to `out` from `k` on, and returns the last
  carry, which is below 2^32. The loop reads each field once, before it, and has
  one index for each array, which grows by 1, in place of `i + j`.
- **The square**: twice a product and a carry do not fit in 64 bits. So the
  first pass adds each `x[i] * x[j]` with `i < j` once, by `row`, and a second
  pass doubles the result and adds the squares, 32 bits at a time:
  `2 * out[k] + half + carry`, where `half` is the low or the high half of
  `x[i]^2`, is below 2^34. Twice the first pass is not above the square, so it
  needs no digit more.
- **Algorithm D**: `clz` of the last digit of the divisor gives the shift. The
  guess is the first two digits of the rest by the first one of the divisor,
  with `i64.div_u`, and it is at most 2^32 + 1. While the guess is 2^32 or more,
  or the guess times the second digit of the divisor is above the rest of that
  division with the next digit, the guess goes down by 1, at most twice, and it
  stops when that rest is 2^32 or more. With the test of the guess first, both
  sides fit in 64 bits. The guess is then the digit or 1 more.
- **Its subtraction** needs no borrow: with `~v` as the divisor with each digit
  inverted, `u - g * v` is `u + g * ~v + g - g * 2^(32 n)`. So it is a `row` by
  the digits of `~v` with `g` as the first carry, and the top digit of `u` plus
  the last carry less `g`, in an `i64` with a sign, is below 0 when the guess
  was 1 more. It took 0.77 us in place of 1.11 for 64 by 32 digits.
- **Karatsuba** takes `|x0 - x1|` and `|y1 - y0|`, which need no digit more, as
  the sums do. The lower halves have the odd digit. One array of `4 * n + 128`
  digits holds what all the levels need, and the results go to slices of the
  result, so a level allocates nothing.
- **The division of 64 bits** is `i64.div_s` and the rest `a - q * b`; when the
  rest is not 0 and its sign is not the one of `b`, the quotient goes down by 1
  and `b` is added to the rest. Neither overflows. `i64.div_s` stops the program
  for -2^63 by -1, whose quotient is 2^63, so it goes to the digits;
  `i64.rem_s` gives 0 there.
- **The shifts of 64 bits**: `a << k` fits for sure when `k < clz(|a|)`, and
  `a >> k` is `i64.shr_s` by `min(k, 63)`. WASM takes a count modulo 64, so the
  tests come first and see the whole count.
- **The hash**: `|a|` of 64 bits folds to `(h & p) + (h >> 61)`, with `p` as
  2^61 - 1, which may be `p + 3`: the last test is `h >= p`, with a subtraction,
  and not the `h == p` of today. A digit of 32 bits enters by
  `((h << 32) & p) + (h >> 29) + d`, which stays below 2^62.
- **A sum of two numbers of 64 bits that overflows** may need three digits:
  -2^63 + -2^63 is -2^64.
- **`float(n)`** of 64 bits is `f64.convert_i64_s`, which rounds to the nearest,
  a tie to the even. A larger number gives its first 64 bits, with the last one
  as 1 when a bit after them is 1, to `f64.convert_i64_u`, and then takes a
  power of 2, so it rounds once. `int(x)` is `i64.trunc_f64_s` from -2^63 to
  below 2^63.
- **`a / b`** is a division of two `float`s when both have up to 53 bits. The
  others keep the way of today, with a quotient of 63 or 64 bits, the last one
  as 1 when the rest is not 0, and one conversion. Below the least normal
  `float` the quotient still rounds by hand, or it would round twice.
- **The text** divides a copy of the digits by 10^9 twice in one pass, the
  second time the quotient of the first, and keeps the two rests. It took 133 us
  for 4200 decimal digits. The way of CPython, where each digit enters all the
  parts, took 151, and one rest in each pass 246. There is no division by 10^18
  of a digit and a rest in 64 bits.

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
- **Montgomery for `pow(a, b, m)`.** CPython has none. With a window of 5 bits,
  1024 bits took 1.15 ms with it and 1.48 ms with the division in the prototype,
  and it is only for an odd `m`. Out of scope.
- **Two digits of an operand in one pass** took 35 us in place of 53 for 313 by
  313 digits, and 0.40 us in place of 0.57 for 32. It is a second loop beside
  `row`, for the product alone, so it waits for a line that misses the goal.
- **An index without the test of 31 bits** in the prelude would take about a
  quarter off the loops of the product and of the division. It is a change of
  the compiler, for all of the prelude, and the goal does not need it. Out of
  scope.
- **Toom-Cook, a division below quadratic time and a text below it.** CPython
  has no Toom-Cook. Its `_pylong`, in Python, divides when the divisor has more
  than 300 digits of 30 bits and the quotient more than 150, and writes a number
  of more than 1000, which is above its limit of 4300 decimal digits. At 626 by
  313 digits the division of school took 76 us, checked, and CPython 68; above
  that the distance grows. To split a number of 4200 decimal digits by powers of
  10^9 took 102 us, checked, in place of 133, and it is slower in WAMR. Out of
  scope.

## The steps

Each step runs `make check` and `make test-rs`, and its commit has the times of
the lines of the table that it changes, before and after.

1. **The programs of the table in the repository.** `scripts/measure_int.py`
   writes the eight programs, runs each on spython and on CPython, compares the
   output and prints the table. It takes under a minute. The time to take off is
   the one of the same program with one iteration: a program with a large `int`
   compiles more of the prelude, which took 20 to 35 ms more than the program
   that does nothing, as much as the goal of the shortest lines.

   As landed: it takes 30 s with 3 runs, and the iterations are more than the
   ones of the first table, so that CPython takes 40 ms or more in each line.
   The sum takes `a = 2**40`, since the one of the first table leaves 64 bits
   after two iterations. The times before the next steps, with the debug build
   of f74dbf07:

   | Program | Iterations | spython | CPython | Ratio |
   | --- | --- | --- | --- | --- |
   | add: sum, 41 to 61 bits | 2000000 | 109 ms | 64 ms | 1.7 |
   | mul: product and rest, 62 bits | 500000 | 198 ms | 42 ms | 4.8 |
   | div: 2000 by 1000 bits | 40000 | 358 ms | 56 ms | 6.4 |
   | mul1k: product, 1000 bits | 60000 | 383 ms | 44 ms | 8.6 |
   | str: 4200 decimal digits | 400 | 689 ms | 75 ms | 9.2 |
   | pow: 1024 bits | 20 | 575 ms | 45 ms | 12.9 |
   | mul10k: product, 10 thousand bits | 2000 | 1078 ms | 65 ms | 16.6 |
   | mul100k: product, 100 thousand bits | 40 | 2107 ms | 49 ms | 43.1 |

2. **The instructions.** `I64` gets `-`, `<` with a sign, a `<` without one, the
   division and the rest with and without a sign, the shift with a sign and
   `clz`, the conversions with an `I32` without a sign, and the ones with a
   `float`: `f64.convert_i64_s` and `f64.convert_i64_u`, which round to the
   nearest as `float(n)` does, and `i64.trunc_f64_s`. Each is an instruction of
   WASM, with its model in `compiler/tests/prelude/intrinsics.py`, which also
   lacks the `*` of `I64` today, and a test of its limits. The ones with two
   operands are a `MachineOp`; `clz` and the conversions have one operand and
   need a new `Expr`. The divisions are functions, not `//` and `%`, which go
   down in Python. A divisor of 0, -2^63 by -1 in the division with a sign, and
   a `float` outside 64 bits trap, with no error of Python, so the prelude tests
   for them before and the model fails. The rest of -2^63 by -1 is 0. The test
   of a constant count of a shift, in `machine`, already has the shift with a
   sign.

   As landed: the model in Python has the test of the limits. No program can
   name an intrinsic, so the tests of the compiled instructions are the ones of
   the operators that use them, from step 3 on.
3. **Digits of 32 bits**, in one commit, with the field `negative` as it is. The
   field and the functions of `big.py` go from `Array[int]` to `Array[I32]`, and
   a digit is an `I64` once it is read, so `I32` needs no arithmetic. Besides
   `big.py`, it changes:
   - `large_of_str`, `fill_by_bits`, `times_plus` and `bit_count` of `int.py`,
     and `integer_in_base` of `builtins.py`. `sizes.py`, `format.py`,
     `percent.py`, `exceptions.py` and `math.py` go by `fits`, `bit_count` and
     `scaled`, whose results stay the same.
   - `IntValue` and `digits_of` in `compiler/src/lower/big_int.rs`, with digits
     of `u32`, and the two places that write a literal, there and at
     `Literal::BigInt` of `compiler/src/emit/repr/object.rs`: a digit no longer
     fits in an `Expr::Int`, so it is a constant of `Rep::I32`.
   - The limits that count digits: `odd_power` refuses an exponent of more than
     two digits, which has to be one of more than 30 bits; `text` tests the
     bits, not the digits; the 2^27 digits of a shift are now 2^32 bits, so
     `1 << 2013265920` works, as in CPython, and its test takes 2^32;
     `BIG_LITERAL_MAX` lets a member of an `Enum` have 320000 bits, and the test
     of the refusal takes a longer literal.
   - `text` and `int(s)` keep the base 10^4 and the groups of 15 bits, with the
     products in an `I64`, up to step 6.

   The model `compiler/tests/prelude/big.py` gets the numbers of item 6 of the
   strategy, and its `to_big`, `quotients` and `shifts`, which are written for
   15 bits, change with the digits.

   As landed: the text and `int(s)` got their final form here, the one of step
   6, since each line of them changed. `bit_count` gives an `I64`, so
   `bit_length` has no limit of 31 bits. `scaled` gives 64 bits in place of 55.
   `measure_int.py` takes turns between the two programs, with 5 runs, since the
   machine had other work.

   | Program | Before | After | CPython | Ratio |
   | --- | --- | --- | --- | --- |
   | add | 109 ms | 71 ms | 62 ms | 1.1 |
   | mul | 198 ms | 44 ms | 42 ms | 1.0 |
   | div | 358 ms | 60 ms | 55 ms | 1.1 |
   | mul1k | 383 ms | 62 ms | 43 ms | 1.4 |
   | str | 689 ms | 77 ms | 73 ms | 1.1 |
   | pow | 575 ms | 77 ms | 44 ms | 1.8 |
   | mul10k | 1078 ms | 151 ms | 52 ms | 2.9 |
   | mul100k | 2107 ms | 274 ms | 49 ms | 5.6 |

4. **The numbers of 64 bits**: the field `value` in the place of `negative`, and
   a first test in the sum, the difference, the product, the division, the rest,
   the shifts, the bits, the order, the hash, the text and the conversions with
   a `float`. `fits`, `scaled`, `bit_length` and `method_hash` get the test too.
   The readers of `negative` and of `digits` outside `big.py` are in `int.py`,
   `builtins.py`, `sizes.py`, `math.py` and `percent.py`, and they go by
   functions of `big.py` for the sign, the bits and the digits. The literals of
   step 3 and `BigLiteral` get the `value`, and the comment on the sign in
   `compiler/tests/run/identity.rs` changes. The text may use
   `StrRepr::decimal`, which writes an `i64` already.

   As landed: `fits`, `sign` and the order read `value` alone. The text goes by
   the digits in the two forms, with no test of its own. `big_of` is gone:
   `digits_of` gives the digits of any `int` and `is_negative` its sign. The
   times are now the user time of the processes, with three times the
   iterations, and "before" is step 3 in the time of the clock, by iteration.

   | Program | Before | After | CPython | Ratio |
   | --- | --- | --- | --- | --- |
   | add | 36 ns | 20 ns | 29 ns | 0.7 |
   | mul | 88 ns | 95 ns | 73 ns | 1.3 |
   | div | 1.5 us | 1.5 us | 1.3 us | 1.2 |
   | mul1k | 1.0 us | 1.0 us | 0.7 us | 1.5 |
   | str | 193 us | 168 us | 172 us | 1.0 |
   | pow | 3.9 ms | 4.5 ms | 2.0 ms | 2.2 |
   | mul10k | 76 us | 72 us | 27 us | 2.7 |
   | mul100k | 6.9 ms | 7.1 ms | 1.1 ms | 6.4 |

5. **The square and `pow`**: a square of its own, and `pow(a, b, m)` with a
   window of 5 bits, as CPython has, for an exponent of more than 60 bits. The
   window took 22% off the time of 1024 bits in the prototype.

   As landed: the product and the square are in a module of their own,
   `products.py`, and `multiply` takes the square when the two numbers are the
   same object. The line of `pow` went from 268 to 128 ms, and CPython takes 122
   to 133.
6. **The text and `int(s)`** by 10^9, with two rests in each pass of the text,
   and for another base that is not a power of 2 in groups below 2^32. Done in
   step 3.
7. **Karatsuba**, for two numbers with more digits than a size measured in this
   step, near 48, with the longer one cut into pieces of the size of the shorter
   one when the sizes differ. The square goes by the same functions, with a size
   of its own, near 96. It enters each program with a `*` of two `int`s, so the
   step also gives the bytes that it adds: it was 2.1 KB in the prototype, and
   2.5 KB with a second function for the square.

   As landed: one function does the product and the square, with the sizes 48
   and 96, which a run with 32, 48, 64 and none confirmed. The 80 files of the
   corpus go from 1813829 to 1838634 bytes. A product of 10 thousand bits went
   from 72 to 41 us, and one of 100 thousand from 7.1 to 1.3 ms.
8. **The end**: the table again, the size of the corpus, which was 1811901 bytes
   at the end of plan 021, `make test`, `make coverage`, `/code-review medium`
   and `/simplify`.

## The goal

| Line | Ratio to CPython |
| --- | --- |
| `acc + a + i`, 62 bits | 1 |
| `(a + i) * (a - i) % m`, 62 bits | 2 |
| `//` of 2000 by 1000 bits, `*` of 1000 bits, `str` | 1.5 |
| `pow` of 1024 bits | 1.5 |
| products of 10 thousand and of 100 thousand bits | 2 |

The checked prototypes give 0.8 to 1.4 in the lines of 1.5, and 1.6 and 1.7 in
the products of the last line. What is left is room for the objects and for the
first calls, which run before V8 optimizes them. The second line has a product
of four digits and a division by two, about 70 ns in the prototype, where
CPython takes 93 ns for the whole iteration. Without Karatsuba the products
would stay at about 2 and 4. A line that stays above its goal is explained in
"What landed".

## Out of scope

- `int.to_bytes` and `int.from_bytes`, which wait for `bytes`.
- The change of the compiler of Gleam, which gets a plan in its repository.

## What landed

The eight steps. The time of one iteration, by `scripts/measure_int.py`.
"Before" is the table of step 1, by the clock, and "after" is the user time, the
least of 8 runs with three times the iterations:

| Program | Before | After | CPython | Ratio | Goal |
| --- | --- | --- | --- | --- | --- |
| add | 55 ns | 20 ns | 30 ns | 0.7 | 1 |
| mul | 396 ns | 88 ns | 79 ns | 1.1 | 2 |
| div | 9.0 us | 1.2 us | 1.3 us | 0.9 | 1.5 |
| mul1k | 6.4 us | 0.96 us | 0.61 us | 1.6 | 1.5 |
| str | 1.7 ms | 0.18 ms | 0.18 ms | 1.0 | 1.5 |
| pow | 29 ms | 2.3 ms | 2.2 ms | 1.1 | 1.5 |
| mul10k | 539 us | 41 us | 26 us | 1.6 | 2 |
| mul100k | 53 ms | 1.5 ms | 1.2 ms | 1.3 | 2 |

`mul1k` is the one line above its goal, from 1.5 to 1.7 in different runs. An
iteration has two sums of 1000 bits beside the product, and the product takes
one digit of an operand in each pass. Two digits in a pass is the next thing to
try, and it is in `PENDING.md`.

`/code-review medium` found nothing. `/simplify` gave seven commits: the loops
over digits are written once, in `digits.py`, a sum and an opposite make no
copy, `BigLiteral` holds an `IntValue`, and `product` is small, as "The
strategy" says. It left three things. A division makes both the quotient and the
rest, and `pow` prepares the same divisor for each product, in lines that meet
their goals. The instruction `i64_rem_u` of step 2 has no use yet.

The corpus has 80 programs and went from 1811901 to 1835245 bytes. `make check`,
`make test`, `make coverage` (96.08% of the lines) and `make test-pygments`
passed.
