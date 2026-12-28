# Plan: an int of any size

Status: draft

An `int` of the wasmgc backend holds 31 bits. An operation with a result
outside them stops the program, and a literal outside them is refused:

```python
print(1000000 * 1000000)  # spython: the result 1000000000000 does not fit in an int
print(3000000000)  # refused
```

This plan gives an `int` any size, as in CPython, for all backends of the
future as for this one. It is the item that `plans/010-object-model.md` puts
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

A union is a uniform value already, and `isinstance(x, int)` narrows it to the
small form, as `Number` works today. So there is no new `Rep`. An operator
whose operand is an `Integer` is the one of a program. An operator of two
`int`s of the prelude stays the one of today, and stops the program when it
leaves 31 bits, which is then an error of the prelude or the limit of a
length.

### In the program

- `Expr::Arith`, `Expr::Bits` and `Expr::Compare` on `int`s take uniform
  operands and give a uniform result. A `Rep::Int`, as the result of `len`, is
  boxed first.
- The emitter writes the fast function of each operator the first time the
  module uses it. It calls the slow function of `big.py`, which takes a
  `bool`, a small and a large `int`. The four arms for `bool` go away.
- The IR gets `Expr::BigInt`, a literal, built once when the module starts, as
  the literal of a `str`.
- A test of an `int` finds a `BigInt`: `test_box`, `IsInstance`, `kind_of`,
  `Stmt::Switch` and the hash, `repr`, truth and compare of `dynamic.rs`.
- The field of the value of an `Enum` with an `int` becomes uniform.

### The conversions

`Expr::Narrow` to `Rep::Int` unboxes today. A place that needs a small number
says instead what a large one means, with a node that has a site:

| Use | From 2^30 up to 2^63 | Beyond | Where |
| --- | --- | --- | --- |
| subscript | the nearest small limit, which is out of range | `IndexError: cannot fit 'int' into an index-sized integer` | `xs[n]`, `s[n]`, `t[n]`, and `=` and `del` of them |
| bound | the nearest small limit | the same | the slices, and the bounds of `index`, `find`, `count`, `startswith` and the others |
| repetition | the nearest small limit | `OverflowError: cannot fit 'int' into an index-sized integer` | `s * n`, `xs * n`, `t * n` |
| size | the nearest small limit | `OverflowError: Python int too large to convert to C ssize_t` | `pop`, `insert`, `ljust`, `center`, `zfill`, `split`, `replace` |
| C `int` | `OverflowError: Python int too large to convert to C int`, from 2^31 | the same | `expandtabs`, `%.*f` |

The limit is right because no length reaches 2^30: an array of the module is
shorter than that. The program stops at a length outside 31 bits, as today.
A result that needs one, as `"abc" * 2**40`, is a `MemoryError` in both.

`Narrow` stays for a value that is known to be small, and stops the program
with the error of today for a large one. So a place that no step has reached
yet stops, and never gives a wrong result. The last step finds no such place
left.

## Steps

Each step is a commit or a few, with its tests against CPython.

1. **The value.** `BigInt`, `Integer`, the literal, the tests of the type,
   `==`, the orders, the truth, the hash (the rest by 2^61 - 1, with the sign,
   and -2 for -1), `str`, `repr` and `print`. A text of more than 4300 digits
   is the `ValueError` of CPython. An order or an equality with a `float` is
   exact: `2**53 + 1 == float(2**53 + 1)` is `False`, where the compare of
   today goes by `f64`.
2. **`+`, `-`, `*`, the unary `-`, `+` and `~`, and `abs`**, with the fast
   functions. The module of each program changes here, so the step measures
   the corpus, the three programs of the measures and the loop above.
3. **`//`, `%`, `divmod` and `/`.** `/` of two `int`s is the nearest `float`
   of the exact quotient, and "integer division result too large for a float"
   past the range. The step measures the table of 1500! again.
4. **`<<`, `>>`, `&`, `|` and `^`**, with the two's complement of a negative
   number. `1 << 2**70` is `OverflowError: too many digits in integer`, `0 <<
   2**70` is 0 and `-5 >> 2**70` is -1.
5. **`**` and `pow` with two and three arguments.** `mul_mod` goes away for a
   large modulus.
6. **The conversions with `float` and `str`.** `int(x)`, `round(x)`,
   `math.floor`, `ceil` and `trunc` of a `float` are exact, and the
   `OverflowError` of spython goes away. `float(n)` rounds to the nearest, a
   tie to the even, and past the range is "int too large to convert to float",
   which each operator with a `float` gives too. `int(s, base)` of any length,
   up to the 4300 digits. `round(n, -k)`, `as_integer_ratio`, `bit_length` and
   `bit_count`.
7. **`range` and `for`.** The fields of `Range` and of its two iterators become
   `Integer`. `len` of a `range` of 2^63 items or more is "Python int too large
   to convert to C ssize_t". A `for` over a call of `range` keeps one copy of
   its body: with small bounds it counts in an `i32`, as today, and otherwise
   each item is the last one plus the step, by the function of `+`. A flag that
   the loop reads tells the two apart, and the step measures its cost.
8. **The conversions of the table above.** One commit for each use.
9. **The text of a number**: `format`, the f-strings, `%`, `hex`, `oct` and
   `bin`, with `,` and `_`. `e`, `f` and `g` go by `float`.
10. **`math` and the sums**: `gcd`, `lcm`, `comb`, `perm`, `factorial`,
    `isqrt`, `prod`, `sumprod`, `sum` and the start of `enumerate`. `log`,
    `log2` and `log10` of an `int` past the range of a `float` give a number,
    as `math.log(10**400)`. The `i64` functions of `gcd`, `lcm`, `comb`,
    `perm`, `pow` and `round` leave `int.rs` when the prelude has them.
11. **`hash(x)`, `id(x)` and the enums.** The result of `hash` is an `int` of
    64 bits, so it no longer stops the program, and a `__hash__` that returns
    the `hash` of a tuple runs, which closes its line of `PENDING.md`. The
    values of `Enum`, `IntEnum`, `Flag` and `IntFlag`, with `auto()`, have any
    size.
12. **The end.** Each `Narrow` that still stops is found and gets its use. The
    lines of the official tests that were out for the limit come back, as the
    one of `test_html.py`. The docs and `PENDING.md` say what is true. The
    text "does not fit in an int" stays only for a length.

`stat` and `json` do not come with this plan. `json` still waits for `bytes`.

## Tests

- `big.py` is Python, so a test runs its functions in CPython, with the
  intrinsics of `compiler/tests/re/intrinsics.py` as a model, on random
  numbers against the `int` of CPython. It is quick and covers the division.
- Each step has programs in `compiler/tests/run/` that run in V8 and in
  CPython, with a table of numbers around 2^15, 2^30, 2^31, 2^53, 2^62, 2^63,
  2^64 and 10^400, of both signs, on each side of each operator.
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
- **A `Rep` for `Integer`**, a reference that is never `bool` or `None`. It
  would save the test of a `bool` in the slow path alone, and each `match`
  over `Rep` would get an arm.

## Out of scope

- `int.to_bytes` and `int.from_bytes`, which wait for `bytes`.
- `sys.set_int_max_str_digits`.
- A `str`, a `list` or a `dict` with 2^30 items or more.
- An unboxed `int` in the variables of a program.
