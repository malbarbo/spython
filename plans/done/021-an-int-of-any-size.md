# Plan: an int of any size

Status: done on 2026-12-29, from 6238e02a to 1ed804ba. The user approved it on
2026-12-28.

Two subagents reviewed it on 2026-12-28. One read the representation and the
steps against the compiler. It found that `Narrow` gives 0 for a large `int` in
silence, that `+True` and the arm of an `int | str` need a `Rep::Integer`, which
the draft refused, and that `sum`, `prod` and four other functions of the
prelude would go on with a wrong result.

The other ran about 400 expressions in CPython 3.13.5 and each algorithm on an
`int` that fails outside 31 bits. It corrected the table of the conversions,
wrote "The algorithms", and added what `sum`, `sumprod`, `hash` and `sys.exit`
do past 64 bits. It found that `ljust` and `del xs[2::k]` stop today with a
limit as the argument.

An `int` of the wasmgc backend holds 31 bits. An operation with a result
outside them stops the program, and a literal outside them is refused:

```python
print(1000000 * 1000000)  # spython: the result 1000000000000 does not fit in an int
print(3000000000)  # refused
```

This plan gives an `int` any size, as in CPython. It is the item that `plans/010-object-model.md` puts
"after pygments and before the standard library", and `stat`, the numbers of
`json` and the plan of the dynamic values wait for it, since it changes what an
`int` inside an `object` is.

The user chose on 2026-12-28 the small `int` with an object for the large one,
and the arithmetic of the large one in Python, in the prelude.

## What was measured

On 2026-12-28, at 5de80289, with deno 2.9.8 and CPython 3.13.5. The programs
and the changed modules are in no commit.

**The small path does not get slower.** In a program, an `int` is already a
uniform value, `(ref null eq)`, since it may be a `bool`. So an operator of
today has up to four arms in line, `int` or `bool` on each side, and each one
unboxes, calls the function of the operator on `i32`, and boxes. The prototype
changed the module of this loop by hand, so that each operator is one function
of two uniform values. The function tests that both are `i31ref`, does the
operation, tests the range, and calls the slow path in every other case.

```python
while i < n:
    s = (s + i * 3) % 1000003
    i += 1
```

| Module | 10^8 iterations, 5 runs |
| --- | --- |
| today | 976 to 1112 ms |
| the function called | 689 to 716 ms |
| the function in line | 671 to 693 ms |

The times have the start of deno. The call loses almost nothing to the code in
line, and it is smaller, so the operators are functions.

**The simple algorithms are enough to start.** A program for the compiler of
today has the product of school, the division by one digit, algorithm D of
Knuth and the text by divisions by 10000, on a `list[int]` of digits of 15
bits. It gave 1500! and 2700 divisions right against CPython, with many digits
of 0, 16384 and 32767. With `f` = 1500!, a number of 4115 decimal digits:

| Operation | spython, the program | CPython |
| --- | --- | --- |
| `f * f` | 3.3 ms | 0.04 ms |
| `str(f)` | 5.4 ms | 0.15 ms |
| `divmod(f * f, f)`, with the product | 6.8 ms | 0.14 ms, without it |
| 1500! by products | 4.1 ms | 0.18 ms |

The prelude has arrays of `i32` without the tests of a `list`, so it should be
faster. That is not measured, and step 3 measures it. CPython refuses the text
of more than 4300 digits, so the quadratic `str` has a limit of its own.

**What CPython does with a large `int`** was read from a run of about 90
operations with 2\*\*31, 2\*\*40, 2\*\*70 and -2\*\*70. "The conversions" and the steps
have the results.

## The representation

An `int` of a program is a uniform value that is one of:

- an `i31ref`, when it fits in 31 bits, and only then;
- an object of `BigInt`, a class of the prelude in a new module `big.py`,
  otherwise.

One value has one form, so `==` between a small and a large `int` is false
without a look at the digits. Each function that makes a `BigInt` ends in
`normal`, which gives the small form when the value fits.

```python
class BigInt:
    negative: bool
    digits: Array[int]  # 15 bits each, the least first, the last one not 0
```

With digits of 15 bits, `x * y + r + carry` is at most `32767 * 32767 + 2 *
32767`, which is 1073741823, exactly the largest `int` of the prelude. The
algorithms need no `I64`.

`BigInt` is an object with an id of class, as a member of an `IntEnum` is
today, but no program sees the class: `type(x)` is `int`, `isinstance(x, int)`
is true, and the name in an error is `int`.

### In the prelude

`int` in the prelude stays the `i32` of 31 bits, which indexes, lengths and
code points need. A new alias names a value of any size:

```python
type Integer = int | BigInt
type Number = int | BigInt | float
```

In the prelude `isinstance(x, int)` finds the small form alone, and narrows an
`Integer` to it. `BigInt` is `@final`, so that the `else` has the type `BigInt`
and not `BigInt & ~int`. It declares the operators for the checker, with the
reflected ones for a small `int` on the left. An operator whose operand is an
`Integer` is the one of a program, and never the split of a union, whose arm
for two `int`s would stop. An operator of two `int`s of the prelude stays the
one of today, and stops the program when it leaves 31 bits, which is then an
error of the prelude or the limit of a length.

The lowering gets a `Rep::Integer`, the rep of the alias in the prelude and of
the `int` of an operator in a program. Its value is an `i31ref` or a `BigInt`,
and never a `bool`, a member of an `IntEnum` or `None`. A variable, a field, an
item and a capture of a program stay `Rep::Uniform`. Three things need it:

- An operator on an `int | str` has an arm for each rep (`split_reps`), and
  `binary` refuses a uniform operand. The arm of the `int` needs a rep that is
  not the `i32`.
- The test for `Rep::Int` finds the small form, and the one for `Rep::Integer`
  finds each `int` of a program, with a `bool` and a member.
- `+x`, `int(x)`, `round(x)` and `x.real` of `True` give 1, and of a member its
  value. Today the narrowing to `Rep::Int` does it. The one to `Rep::Integer`
  does it too, and a uniform value would stay `True`.

Where the prelude takes an `int`, as in `chr(n + 1)`, `number_as_int` and
`int_arg` narrow a `Rep::Integer`, as they narrow a uniform `int` today.

The compiler of Rust shows each `match` over `Rep` without the new arm. The
ones with a `_` and the lists of reps it does not show: `PRIMITIVES`,
`type_reps`, `number_reps`, `builtin_order`, `primitive_pair`, `builtin_type`,
`primitive_format`, `takes_int`, `has_number_member` and the `matches!` of
`builtins.rs`.

A function of the prelude that tests a `Number` or an `object` for `int` would
go on in silence with a `BigInt`. `sum_numbers` and `prod` would skip the item,
`int_or_raise`, `float_or_raise` and `translate` would raise a wrong
`TypeError`, and `exit_code` would write the number. Step 1 gives each one, and
each function of `number.py`, an arm for a `BigInt` that calls `stop`, until
the step of the function. `kind_of` gives 2 for a `BigInt`, and then `as_int`
stops.

### In the program

- `Expr::Arith`, `Expr::Bits` and `Expr::Compare` on `int`s of a program take
  uniform operands, and the first two give a `Rep::Integer`. A `Rep::Int`, as
  the result of `len`, is boxed first. The nodes on two `Rep::Int` stay for the
  prelude.
- The emitter writes the fast function of each operator the first time the
  module uses it. It calls the slow function of `big.py`, which takes a
  `bool`, a member of an `IntEnum`, a small and a large `int`. The lowering
  asks for the slow function with the operator, and `Program` names it, as
  `Raising` names the ones of `exceptions.py`. The four arms for `bool`, from
  `union_types`, go away, but not for `&`, `|` and `^`, where two `bool`s give
  a `bool`.
- The IR gets `Expr::BigInt`, a literal, built once when the module starts, as
  the literal of a `str`. It puts `BigInt` among the classes that the program
  makes (`instantiated`), or no late function has an arm for it. The parser
  keeps a literal of 2^64 or more as its text, with the prefix of the base.
- A test of an `int` finds a `BigInt`: `test_box`, `IsInstance`, `kind_of`, and
  the `repr`, the truth and the compare of `dynamic.rs`. The compare matters
  most: two equal `BigInt`s are two objects, and the code of today would call
  them different.
- `BigInt` needs no base as `int_member`. The dispatch by the id of the class
  takes it with four methods: `type_name` gives `int`, `hash` gives the hash (a
  class with `__eq__` and without `hash` is unhashable), `__eq__` goes to
  `copy_eqs`, and `__repr__` gives the text.
- The field of the value of an `Enum` with an `int` becomes `Rep::Integer`, and
  so do `Literal` and the parameters of `new_member` and of `FlagType`.
- `Program` has the class only when the program makes a `BigInt`. Without it,
  the tests and the narrowing are the ones of today, and `print("oi")` does not
  grow. A program with one `+` on `int`s may make one, and carries the slow
  function and `normal`, with the text when it writes an `int`.

### The conversions

`Expr::Narrow` to `Rep::Int` unboxes today. A place that needs a small number
says instead what a large one means, with a node that has a site:

| Use | In the C type | Outside it | Where |
| --- | --- | --- | --- |
| subscript | the nearest small limit, which is out of range | `IndexError: cannot fit 'int' into an index-sized integer` | `xs[n]`, `s[n]`, `t[n]`, and `=` and `del` of them |
| bound | the nearest small limit | the same | the bounds and the step of a slice of a `str`, a `list` or a tuple, and the bounds of `index`, `find`, `rfind`, `rindex`, `count`, `startswith` and `endswith` |
| repetition | the nearest small limit | `OverflowError: cannot fit 'int' into an index-sized integer` | `s * n`, `xs * n`, `t * n` and `*=`, also of an empty one |
| size | the nearest small limit | `OverflowError: Python int too large to convert to C ssize_t` | `pop`, `insert`, `ljust`, `rjust`, `center`, `zfill`, `split`, `rsplit`, `replace`, the width of `%*d`, and the `pos`, `endpos`, `count` and `maxsplit` of `re` |
| C `int` | the nearest small limit | `OverflowError: Python int too large to convert to C int` | `expandtabs`, and the precision of `%.*f`, `%.*d` and `%.*s` |
| any | the nearest small limit | the same | `chr`, `%c`, the base of `int(s, base)`, the group of a match, the values of `translate`, the digits of `round` of a `float`, the exponent of `ldexp` |

The C type is `Py_ssize_t`, from -2^63 to 2^63 - 1, and for the row of the C
`int` it goes from -2^31 to 2^31 - 1. Outside it there is the same error on the
negative side. The functions of the row "any" give their own error, or the same
result, for each value past the limit. The `int` in the message of a subscript
and of a repetition is the name of the class, for an object with `__index__`
and for a member of an `IntEnum`. The error comes before the ones of the
function: `[].pop(2**70)` is the `OverflowError`.

The limit is right because no length reaches 2^30: the engine refuses an array
of 536870880 items already. The program stops at a length outside 31 bits, as
today. A result that needs one, as `"abc" * 2**40`, is a `MemoryError` in both.
One case shows the number: a `str` of two code points or more whose length
times `n` passes 2^63 - 1, as `"ab" * 2**62`, is `OverflowError: repeated string
is too long`. A list and a tuple give `MemoryError` there.

Some functions of the prelude leave 31 bits with a limit as the argument, and
stop the program today: `ljust`, `rjust` and `center` with -2^30, in
`width - len(s)`, and `del xs[2::2**30 - 1]`, in `del_slice_step`. Step 8 fixes
them first, and runs each function of the table with both limits.

A `range` is in no row. `r[n]`, `r[a:b:c]`, `in`, `index` and `count` compute
with the numbers themselves, since `range(10)[::2**70]` is
`range(0, 10, 1180591620717411303424)`, and `r[n]` out of range is always "range
object index out of range". The flags of `re` are in no row either: `repr` of
the pattern shows an unknown flag. From 2^31 up they are the error of the C
`int`, after the one of `LOCALE`.

`Narrow` stays for a value that is known to be small, and stops the program for
a large one. This is new: today its last arm takes any other object for a
`bool`, by `ref.eq` with `True`, so a `BigInt` would be 0 in silence. The node
has no site, so step 1 makes the arm a `ref.cast` to `$Bool`, whose trap
`trap.rs` already reports as a limit. So a place that no step has reached yet
stops, and never gives a wrong result. The last step finds no such place left.

These places narrow too, and have no row above: the result of `__len__`,
`__index__`, `__int__` and `__hash__` of a program, the flags of `re`, the code
of `SystemExit`, and an `int` that goes to a builtin as a value or to a bound
method of the prelude (`as_rep` in `closure.rs`).

### The algorithms

Each one below ran in CPython on an `int` that fails outside 31 bits, with
about 60000 random and extreme numbers, and gave the result of CPython.

- **Digits of a small `int`.** They come from `m = -abs(n)`, by `q = -(m //
  -32768)` and the digit `q * 32768 - m`, since -2^30 has no opposite. `normal`
  adds them up below 0 too, and -2^30 is the one small value of three digits.
- **Algorithm D.** `u1 * 32768 + u0` and `rest * 32768 + u2` are at most
  1073741823. The first guess of the digit is at most 32769, and `32769 * 32767`
  is 1073741823 again. The correction repeats while
  `q >= 32768 or q * v2 > rest * 32768 + u2`, and stops when the rest reaches
  32768, before that product. The step that subtracts keeps one carry, 0 or
  negative: `t = u - q * v + carry`, the digit `t & 32767`, the carry `t >> 15`.
  The tests need cases that add back.
- **Hash.** From the last digit, `h = ((h << 15) & P) + (h >> 46) + d` in `I64`,
  with `P` = 2^61 - 1, which stays below 2^62. At the end `h = (h & P) + (h >>
  61)`, and `P` becomes 0. The opposite is `(h ^ -1) + 1`. It needs no order
  and no subtraction, which `I64` does not have.
- **`int` to `float`.** Up to 60 bits, `float(d3 * 32768 + d2) * 2.0**30 +
  float(d1 * 32768 + d0)`: both sides are exact, so the sum rounds once. Above,
  the same on the first 55 bits, with the last one set when a bit that went
  away is 1, times a power of 2. More than 1024 bits, or an infinity, is the
  error.
- **`/`.** With both sides up to 53 bits, the quotient of the two `float`s.
  Otherwise `k = max(bits(a) - bits(b), -1021) - 55`, `q` is `a // (b * 2**k)`
  or `(a * 2**-k) // b`, with the last bit set when there is a rest, and `q`
  becomes a `float` as above. When `k` is -1076 and `q` has up to 55 bits, the
  result is subnormal: `q` rounds first to a multiple of 4, a tie to the even.
  `2.0**k` may be 0, so the scale goes in two products. `0 / -5` and
  `-1 / 2**2000` are -0.0.
- **`float` to `int`.** For `k` from `(e - 1) // 15` down to 0, with the `e` of
  `frexp`, the digit is `int(x / 2.0**(15 * k))`, and it leaves `x`. Each step
  is exact. `round(x)` rounds to a whole `float` first.
- **An `int` with a `float`.** NaN is unequal and has no order, and an infinity
  goes by its sign. Otherwise the whole part of the `float` becomes an `int`,
  and when the two are equal the fraction decides.
- **Text.** The division by 10000 and the product by the largest power of the
  base up to 32768, for `int(s, base)`, stay below 2^30.
- **`isqrt`** starts at `1 << ((bits + 1) // 2)`. From `n // 2 + 1`, as today,
  10^1200 takes 2002 divisions and not about 12.

## Steps

Each step is a commit or a few, with its tests against CPython.

1. **The value.** `BigInt`, `Integer`, the literal, the tests of the type,
   `==`, the orders, the truth, the hash (the rest by 2^61 - 1, with the sign,
   and -2 for -1), `str`, `repr` and `print`. A text of more than 4300 digits
   is the `ValueError` of CPython. An order or an equality with a `float` is
   exact: `2**53 + 1 == float(2**53 + 1)` is `False`, where the compare of
   today goes by `f64`. `Rep::Integer`, the stop of `Narrow` and the arms
   that call `stop` come here, before the literal. `Enum` goes on refusing a
   large value until step 11, since `literal_of` panics on another node.

   As landed: a large literal is a global of its own, one for each value, that
   the program fills before any other code, so the IR has no node for it. A
   decimal literal of more than 4300 digits, a `SyntaxError` in CPython, is
   refused. In the prelude, `isinstance(x, int)` comes before the test of
   `BigInt`: without the `BigInt`, the rest of `int | BigInt | float` is the
   `float` of an annotation, which is an `f64`. Until its step comes, an
   operation on a large `int` stops the program, some without the line.
2. **`+`, `-`, `*`, the unary `-`, `+` and `~`, and `abs`**, with the fast
   functions. The module of each program changes here, so the step measures
   the corpus, the three programs of the measures and the loop above.

   As landed: the node of the operator names its slow function, so `Program`
   does not. `-x` is `0 - x` and `~x` is `-1 - x`. The target of a `for` over a
   `range` is a uniform value now, since `i += x` may give it any `int`. The
   method of an object, as `__add__`, sees the member of an `IntEnum` itself,
   which was its `int` before.

   Measured on 2026-12-28 against 05df5dee, with deno 2.9.8, as the time of
   the CPU in the user mode with the compile, the least of 7 runs:

   | Program | before | after |
   | --- | --- | --- |
   | the loop above, 10^8 iterations | 2100 ms | 1403 ms |
   | `for i in range(n): s = s + i * 3 - s`, 10^8 iterations | 877 ms | 494 ms |
   | `fib(35)`, by the recursion | 167 ms | 311 ms |
   | the corpus, 80 files | 1468165 bytes | 1653809 bytes |
   | level 0 that prints an `int`, a `str` and a `float` | 28716 bytes | 32374 bytes |
   | level 0 that prints an `int` | 29230 bytes | 32900 bytes |
   | level 0 that prints nothing | 12640 bytes | 16213 bytes |

   `fib` loses because V8 put the old operators in line there. Without the
   inlining of V8, `fib(40)` takes 3563 ms and took 4048 ms. CPython takes
   533 ms for `fib(35)`.
3. **`//`, `%`, `divmod` and `/`.** `/` of two `int`s is the nearest `float`
   of the exact quotient, and "integer division result too large for a float"
   past the range. The step measures the table of 1500! again. `//` and
   `divmod` by 0 are "integer division or modulo by zero", `%` is "integer
   modulo by zero" and `/` is "division by zero".

   As landed: `//` and `%` have a fast function, as `+`. `/` and `divmod` are
   functions of `big.py`, which test for two small `int`s first, so the IR has
   no node for them.

   Measured on 2026-12-28 with deno 2.9.8, as the time of the CPU in the user
   mode. The table of 1500!, `f`, by 500 turns less the time of an empty loop:

   | Operation | spython | CPython |
   | --- | --- | --- |
   | `f * f` | 1.03 ms | 0.03 ms |
   | `str(f)` | 1.61 ms | 0.17 ms |
   | `divmod(f * f, f)`, without the product | 1.13 ms | 0.13 ms |
   | 1500! by products | 1.61 ms | 0.24 ms |

   Against 3f931e5b, with the compile, the least of 5 runs:

   | Program | before | after |
   | --- | --- | --- |
   | the loop above, 10^8 iterations | 1464 ms | 1507 ms |
   | `s = s + n // i - i // 7`, 3 * 10^7 iterations | 1461 ms | 1421 ms |
   | `s = s + i / 7`, 10^8 iterations | 498 ms | 733 ms |
   | the corpus, 80 files | 1655361 bytes | 1695976 bytes |
4. **`<<`, `>>`, `&`, `|` and `^`**, with the two's complement of a negative
   number. `1 << 2**70` is `OverflowError: too many digits in integer`,
   `0 << 2**70` is 0 and `-5 >> 2**70` is -1. A negative count is
   `ValueError: negative shift count`, for `0 << -1` too. For `a << n` with `a`
   not 0, the error of the digits comes when the digits of 30 bits of `a`, plus
   `n // 30`, plus 1 when `n % 30` is not 0, pass 2^61 - 7. A smaller count
   without memory for the result, as `1 << 2**63`, is a `MemoryError`.

   As landed: the five have a fast function, as `+`, for two `int`s of 31 bits.
   The one of `&`, `|` and `^` gives a `bool` for two `bool`s, so an operand of
   the type `int` needs no arm of its own for a `bool`. A shift to the left by
   15 * 2^27 = 2013265920 or more is a `MemoryError`, where CPython has the
   memory for some of them. The operators of an `IntFlag` still take 31 bits,
   up to step 11.

   Measured on 2026-12-28 as in step 3, against 54392476:

   | Program | before | after |
   | --- | --- | --- |
   | `s = (s ^ i) & 1048575 \| 3`, 10^8 iterations | 417 ms | 677 ms |
   | `s = s + (i >> 7) - (3 << (i & 15)) - (i >> 7)`, 10^8 iterations | 1661 ms | 1738 ms |
   | the corpus, 80 files | 1695976 bytes | 1697593 bytes |
5. **`**` and `pow` with two and three arguments.** `mul_mod` goes away for a
   large modulus. The bases 0, 1 and -1 take any exponent, as `(-1)**(2**70)`.
   A negative exponent goes by `float`, so `(2**2000)**-1` and `1**-(2**2000)`
   are "int too large to convert to float".

   As landed: `**` has a fast function, as `+`, for a power that fits in 31
   bits, and `IntPow` leaves the IR. The slow one takes the factor of 2 out of
   the base and shifts the power of the rest, so `2 ** n` is a shift. `pow` with
   a modulus keeps `mul_mod` for three `int`s of 31 bits. The `float` of an
   `int` of any size, `big_float`, comes here, and step 6 gives it to the other
   operators. An exponent from 2^30 up is a `MemoryError` for an odd factor
   other than 1 and -1, since the result has more than 2^30 bits and its
   products would not end here.

   Measured on 2026-12-28 as in step 3, against 7a896650, the least of 9 runs
   on a busy machine. No program of the corpus has a `**` of two `int`s.

   | Program | before | after |
   | --- | --- | --- |
   | `s = (s + (i & 1023) ** 2) % 1048576`, 3 * 10^7 iterations | 382 ms | 396 ms |
   | `pow(i, 65537, 1000003) + (i & 7) ** 9` in the sum, 3 * 10^6 iterations | 573 ms | 543 ms |
   | the corpus, 80 files | 1697593 bytes | 1697593 bytes |
6. **The conversions with `float` and `str`.** `int(x)`, `round(x)`,
   `math.floor`, `ceil` and `trunc` of a `float` are exact, and the
   `OverflowError` of spython goes away. `float(n)` rounds to the nearest, a tie
   to the even, and past the range is "int too large to convert to float", which
   each operator with a `float` gives too. `int(s, base)` of any length, up to
   the 4300 digits, which a base that is a power of 2 does not have.
   `round(n, -k)`, a tie to the even, is 0 without the power when `n` has fewer
   than `k` digits, where CPython computes `10**k`. `as_integer_ratio` of a
   `float` counts the exponent, since the denominator of 5e-324 is 2^1074, which
   no `float` holds. The other methods of `int`, as `bit_length`, `bit_count`
   and `conjugate`. In the prelude, `int(x)` of a `float` stays the small one,
   and the large one is a function of `big.py`.

   As landed: a program converts by functions of `big.py`, and `IntRound` leaves
   the IR. `FloatAsInt` stays for the prelude, without the error. In an operator
   with a `float`, the conversion of the left `int` comes after the right operand
   runs, as in CPython. `round(n, -k)` is 0 without the power when `3 * k` passes
   the bits of `n`. A function of `math` that takes a `float` still stops for an
   `int` outside 31 bits, up to step 10, and so do the digits of `round` of a
   `float` and the `int` of a protocol with `__index__`, up to step 8. `'%d'` of a
   `float` outside 31 bits stops too, up to step 9. `int.bit_length` and
   `int.conjugate` go to `map` now. The tests that took `int('1073741824')` as the
   example of a limit take `chr(55296)`, a surrogate, which stays one.

   Measured on 2026-12-28 as in step 3, against 5c8b6e83, the least of 7 runs
   on a busy machine:

   | Program | before | after |
   | --- | --- | --- |
   | `s = s + i * 0.5 - i`, 3 * 10^7 iterations | 730 ms | 810 ms |
   | `int(x) + round(x)` of a `float` in the sum, 3 * 10^7 iterations | 920 ms | 950 ms |
   | `s += round(i, -2) % 7`, 2 * 10^6 iterations | 300 ms | 920 ms |
   | the corpus, 80 files | 1697593 bytes | 1753774 bytes |
7. **`range` and `for`.** The fields of `Range` and of its two iterators become
   `Integer`. `len` of a `range` of 2^63 items or more is "Python int too large
   to convert to C ssize_t", and so are `list` and `tuple` of it, but its truth
   is `True`. A `for` over a call of `range` keeps one copy of
   its body: with small bounds it counts in an `i32`, as today, and otherwise
   each item is the last one plus the step, by the function of `+`. A flag that
   the loop reads tells the two apart, and the step measures its cost.

   As landed: the flag of the loop is an iterator, `None` for small bounds, that
   `large_range` of `range.py` gives before the loop. A loop whose bounds all have
   31 bits by their type, as `range(len(xs))`, has no flag. One class,
   `RangeIter`, goes both ways, and its `repr` says `longrange_iterator` where
   CPython has another class. `len` of a `range` and of a `Sequence` is an
   `Integer`; the one of an object of the program waits for step 8. `list` and
   what goes by it ask the iterator for its length first, by `check_length`.
   `test_range.py` of CPython passes, without the tests that its first lines
   name. `hash` of a `range` in a program waits for step 11, and `sum` of large
   items for step 10.

   Measured on 2026-12-29 as in step 3, against 0d5a8afb, the least of 9 runs
   on a busy machine:

   | Program | before | after |
   | --- | --- | --- |
   | `for i in range(n): s = i - s`, 3 * 10^8 iterations | 860 ms | 880 ms |
   | `for i in range(n): s = s + i * 3 - s`, 6 * 10^7 iterations | 540 ms | 580 ms |
   | `r = range(n)` and `for i in r: s = i`, 2 * 10^7 iterations | 190 ms | 350 ms |
   | the corpus, 80 files | 1753774 bytes | 1768670 bytes |
8. **The conversions of the table above**, and the places after it. One commit
   for each use. `len` of an object is an `Integer`: a result of `__len__` from
   2^63 up is `OverflowError: cannot fit 'int' into an index-sized integer`, for
   `bool(x)` too, and any negative one is the `ValueError` of today. `sys.exit`
   takes `n % 256` inside 64 bits, and 255 outside.

   As landed: `sizes.py` of the prelude has a function for each row. A subscript,
   the slice of a `str` and a repetition convert at the caller, and a method or a
   function converts the parameter itself, an `Integer`, so the errors come in
   the order of CPython. A `str` with a width or a precision past 31 bits raises
   `MemoryError`, which a program catches, where a format stopped the program. A
   repetition does the same. `list(x)` raises it too for a `__len__` from 2^60
   up, as CPython does. `flags` of a `re.Pattern` outside 31 bits is a limit, in
   `PENDING.md`. A bound of a slice may have the type `int | None`, which was
   refused before.

   Measured on 2026-12-29 as in step 3, against 04dc532e, the least of 7 runs
   on a busy machine:

   | Program | before | after |
   | --- | --- | --- |
   | `s = xs[i % 1000] - s`, 6 * 10^7 iterations | 1210 ms | 1260 ms |
   | a pass of a bubble sort over 1000 items, 2 * 10^4 times | 590 ms | 670 ms |
   | `s[i] == 'e'` over 260 characters and a slice, 2 * 10^5 times | 520 ms | 590 ms |
   | the corpus, 80 files | 1768670 bytes | 1790451 bytes |
9. **The text of a number**: `format`, the f-strings, `%`, `hex`, `oct` and
   `bin`, with `,` and `_`. `e`, `f`, `g` and `%` go by `float`, with the error
   of step 6. The limit of 4300 digits holds for `d`, `n` and `,`, and not for
   `x`, `o` and `b`. `format(n, 'c')` is "%c arg not in range(0x110000)" inside
   64 bits and "Python int too large to convert to C long" outside, where `%c`
   has the first message alone. `'%d' % 1e30` is exact.

   As landed: `integer_in_base` of `builtins.py` writes the digits of `bin`,
   `oct` and `hex`, and of the same types of `format` and `%`. The check of a
   big number of `test_html.py` is back. A member of an `IntEnum` with a large
   value waits for step 11.

   Measured on 2026-12-29 as in step 3, against c6d78495, the least of 13 runs
   on a busy machine, where two measures of a program differ by up to 20%:

   | Program | before | after |
   | --- | --- | --- |
   | `n += len(f'{i:8d}')`, 2 * 10^6 iterations | 1250 ms | 1030 ms |
   | `n += len('%05d' % i)`, 2 * 10^6 iterations | 1000 ms | 1030 ms |
   | `n += len(hex(i))`, 3 * 10^6 iterations | 1150 ms | 1200 ms |
   | the corpus, 80 files | 1790451 bytes | 1790415 bytes |
10. **`math` and the sums**: `gcd`, `lcm`, `comb`, `perm`, `factorial`, `isqrt`,
    `prod`, `sumprod`, `sum` and the start of `enumerate`. `log`, `log2` and
    `log10` of an `int` past the range of a `float` give a number, as
    `math.log(10**400)`: with `n = m * 2**e` and `m` from 0.5 to 1, it is
    `log(m) + log(2.0) * e`. `floor`, `ceil` and `trunc` give the `int`. The
    other functions, `isnan` too, are "int too large to convert to float".
    `factorial(n)` from 2^63 up is "factorial() argument should not exceed
    9223372036854775807". `perm(n, k)` and `comb(n, k)` have "k must not exceed"
    and "min(n - k, k) must not exceed" with the same number.

    `sum` and `sumprod` need the 64 bits of a C `long`, since the result of a
    `float` shows it. In `sum`, an item or a sum of `int`s outside them ends the
    compensation for good: it goes into the total, and each later item is a
    plain `+`. So `sum([2**62, -2**62] + [0.1] * 10)` is 1.0, and with 2^63 it
    is 0.9999999999999999. In `sumprod`, an `int`, a product or a sum of `int`s
    outside them ends the first run, and that pair, which has no `float`, ends
    the run of triple length too.

    The `i64` functions of `gcd`, `lcm`, `comb`, `perm`, `pow` and `round`
    leave `int.rs` when the prelude has them.

    As landed: `math.py` of the prelude has `isqrt`, `gcd`, `lcm`, `factorial`,
    `perm` and `comb`, and `integer.py` the operators on two `int`s of any size
    with the test of the small ones, which were in `range.py`. A result with 2^30
    factors or more is a `MemoryError`. A function of `math` with two or more
    arguments converts them to `float` after all of them ran, as CPython does.
    `math.floor` and `ceil` of a value of a protocol keep the digits of an `int`,
    which went by `float` before. In `sum`, a member of an `IntEnum`, as an item or as
    the start, ends the compensation too, and in `sumprod` it ends the two runs. `perm(n, None)` is `factorial(n)`. `test_math.py`
    has the official tests of these functions. `math.cbrt` and `math.atan2` differ
    from glibc by the last bit for some values, which is older than this plan and
    is in `PENDING.md`.

    Measured on 2026-12-29 as in step 3, against 888e6ad7, the least of 5 runs on
    a busy machine:

    | Program | before | after |
    | --- | --- | --- |
    | `n += math.gcd(i, 360360)`, 3 * 10^6 iterations | 474 ms | 487 ms |
    | `n += math.comb(20, i & 15) & 7`, 5 * 10^5 iterations | 350 ms | 355 ms |
    | `n += math.factorial(i & 7) & 7`, 2 * 10^6 iterations | 266 ms | 456 ms |
    | `n += math.isqrt(i)`, 3 * 10^6 iterations | 702 ms | 452 ms |
    | `x += math.log(i + 1)`, 3 * 10^6 iterations | 539 ms | 536 ms |
    | `x += math.sqrt(i) + math.atan2(i, 3)`, 3 * 10^6 iterations | 373 ms | 410 ms |
    | `sum` of 500 `int`s, 2 * 10^4 times | 363 ms | 402 ms |
    | `sum` of 500 `float`s, 2 * 10^4 times | 320 ms | 365 ms |
    | `math.sumprod` of 500 pairs of `int`s, 10^4 times | 423 ms | 434 ms |
    | `for j, v in enumerate(xs)` of 500 items, 2 * 10^4 times | 474 ms | 536 ms |
    | the corpus, 80 files | 1790415 bytes | 1801157 bytes |
11. **`hash(x)`, `id(x)` and the enums.** The result of `hash` is an `int` of 64
    bits, and `BigInt` is made from an `I64` by its bits, -2^63 too. A
    `__hash__` that returns an `int` inside 64 bits gives that value, with -2
    for -1, and outside them the hash of the `int`: 2^61 - 1 stays, and 2^63
    gives 4. So `hash` no longer stops the program, and a `__hash__` that
    returns the `hash` of a tuple runs, which closes its line of `PENDING.md`.
    The values of `Enum`, `IntEnum`, `Flag` and `IntFlag`, with `auto()`, have
    any size.

    As landed: `int_of_i64` and `method_hash` of `big.py` give the two results of
    `hash`, and `id` multiplies the identity by 16 at any size. The value of a
    member is an `int` of the program, and a large one is an object with a
    constant array of digits, since `_start` makes the members before the globals
    of the large literals. V8 takes at most 10000 items in that array, so a
    member with more digits, a literal of over 37500 digits in hex, is refused.
    In the prelude a member with a large value passes `isinstance(x, BigInt)` and
    gives its number, as a small one does with `int`. The errors of an index and
    of a repetition too large name the class of the member. `flags` of a
    `re.Pattern` outside 31 bits stays in `PENDING.md`.

    Measured on 2026-12-29 as in step 3, against 1f51dcf9, the least of 7 runs on
    a busy machine. The operators of a flag have the masks of any size now, about
    23 ns more for each one:

    | Program | before | after |
    | --- | --- | --- |
    | `hash(i) == hash(i + 1)`, 3 * 10^7 iterations | 231 ms | 360 ms |
    | `hash((i, 'a')) == hash((i + 1, 'a'))`, 3 * 10^6 iterations | stops | 190 ms |
    | `total ^= id(a)`, 2 * 10^7 iterations | 107 ms | 118 ms |
    | `total += k; k > K.A` of an `IntEnum`, 10^7 iterations | 436 ms | 459 ms |
    | five operators of an `IntFlag`, 2 * 10^6 iterations | 153 ms | 383 ms |
    | the corpus, 80 files | 1801157 bytes | 1819381 bytes |
12. **The end.** Each `Narrow` that still stops is found and gets its use. The
    lines of the official tests that were out for the limit come back. The docs
    and `PENDING.md` say what is true. The text "does not fit in an int" stays
    only for a length.

    As landed: the steps before had given each `Narrow` of a program its use, but
    the `flags` of a `re.Pattern`, which stay in `PENDING.md`. About 1000 lines of
    programs with large `int`s in every operator, builtin, method, container,
    class and protocol gave the result of CPython, and
    `the_classes_of_a_program_take_an_int_of_any_size` keeps the part that no test
    had. The text "does not fit in an int" comes from the operators of the
    prelude alone. The official tests are `test_long.py`, `test_int.py`,
    `test_pow.py`, `HashTest` of `test_numeric_tower.py`, four tests of
    `test_builtin.py` and `TestLongStart` of `test_enumerate.py`. `test_bisect.py`
    has its two large tests, and `test_range.py` compares the hashes. The first
    lines of each file say what is out. None of them found an error in the
    compiler. A loop with `xs[n] = xs[n] + 1` and `xs = xs * 2` is refused by a
    cycle of ty, which has nothing to do with the size, and is in `PENDING.md`.

`stat` and `json` do not come with this plan. `json` still waits for `bytes`.

## Tests

- `big.py` is Python, so a test runs its functions in CPython, with the
  intrinsics of `compiler/tests/prelude/intrinsics.py` as a model, on random
  numbers against the `int` of CPython. It is quick and covers the division.
- Each step has programs in `compiler/tests/run/` that run in V8 and in
  CPython, with a table of numbers around 2^15, 2^30, 2^31, 2^53, 2^62, 2^63,
  2^64 and 10^400, of both signs, on each side of each operator.
- The official tests of CPython, adapted as in plan 014, with the subclasses of
  `int`, `Fraction`, `bytes` and pickle out. `test_long.py` is the most useful:
  the division, the identities of the bits, `test_float_conversion`,
  `test_mixed_compares`, `test_correctly_rounded_true_division`, the shifts,
  `test_round` and `test__format__`. Then `test_int.py` (`test_basic` and the
  limit of the digits), `test_range.py` (`test_large_operands`,
  `test_large_range`, `test_strided_limits`, `test_slice`), `test_pow.py`,
  `HashTest` of `test_numeric_tower.py`, and of `test_math.py` the tests of
  `comb`, `perm`, `factorial`, `gcd`, `lcm`, `isqrt`, `log`, `log2`, `log10`,
  `prod` and `sumprod`. Of `test_builtin.py`, `test_sum`, `test_pow`,
  `test_divmod` and `test_round_large`, and of `test_enumerate.py`,
  `TestLongStart`.
- The tests that expect a limit today, in about 30 files, change to the result
  of CPython in the step that lifts the limit.

## Options

- **The representation.** An `i64` in the variables with an escape for the
  large numbers is faster for the numbers between 2^30 and 2^63, but an item
  of a `list` and a value of an `object` need a box, and a program has uniform
  numbers now. A large object for every `int` allocates in each operation.
- **Who computes.** `num-bigint`, in the crate of the builtins, is tested and
  faster, but it needs an allocator in the linear memory and a copy of the
  digits on each side of each operation. The `BigInt` of JavaScript ties the
  module to an engine with JavaScript, which is not decided.
- **The digit.** 30 bits, as CPython has, make a fourth of the products, but
  they need `I64` with a subtraction, a division and an order, which the
  prelude does not have. The digit is a matter of `big.py` alone, so it may
  change later.
- **The product.** Karatsuba, which CPython takes from 70 digits of 30 bits
  up, waits for a program that needs it.
- **No `Rep` for `Integer`**, with the uniform value in its place. Each arm of a
  split would carry the type that it tested beside the value, each conversion
  of a `bool` to its `int` would need a node, and the two tests of `int` would
  need two names. "In the prelude" says why the plan has the `Rep`.

## Out of scope

- `int.to_bytes` and `int.from_bytes`, which wait for `bytes`.
- `sys.set_int_max_str_digits`.
- A `str`, a `list` or a `dict` with 2^30 items or more.
- An unboxed `int` in the variables of a program.
- `sys.maxsize`, which is refused today.
- The `OverflowError` of `bisect` with a `lo` or a `hi` past 64 bits, which is
  of `_bisect`. The Python file gives a result, as plan 016 decided.

## What landed

The twelve steps. An `int` of a program has any size, in each operator, builtin,
method and container, and gives the result of CPython. What a step left out is
in its "As landed" note. The tests of CPython for a large `int` run in
`compiler/tests/library/`.

`/code-review medium` found two uses where an `int` outside 31 bits still
stopped the program: an index whose type is a type variable, in a generic
`Protocol`, and a call by name as `xs.__getitem__(n)`. So the note of step 12,
that the `flags` of a `re.Pattern` were the only one left, was wrong. Both are
fixed, and a debug build of the compiler stops now when it narrows an `int` of
the program to 31 bits (`assert_narrows` in `number.rs`), for a small number
too, so any test that compiles such a use finds it.

`/simplify` gave ten commits, the assertion among them. The emitter keeps of the
31-bit `int` only what the prelude uses, and the prelude has one function for
each test and conversion of an `int`. Five programs, the least user time of 7
runs in deno on 2026-12-29, before and after its last four commits:

| Program | before | after |
| --- | --- | --- |
| `i < n` and `i == c`, 3 * 10^7 iterations | 433 ms | 249 ms |
| `&`, `\|` and `^`, 10^8 iterations | 545 ms | 403 ms |
| `i / 7`, 10^8 iterations | 631 ms | 493 ms |
| `round(i, -2)`, 2 * 10^6 iterations | 510 ms | 43 ms |
| six operators on 60 bits, 3 * 10^6 iterations | 890 ms | 711 ms |

The corpus has 80 programs before and after, and went from 1468165 to 1811901
bytes. `make check`, `make test`, `make coverage` (96.08% of the lines) and
`make test-pygments` passed.

Left in `PENDING.md`: the `flags` of a `re.Pattern` outside 31 bits, the last
bit of `math.cbrt` and `math.atan2`, `**` with a member of an `IntEnum`, and the
cycle of ty that refuses a loop over a list. The dynamic values, `bytes` and
`json` come in plans of their own.
