# Running a file

To run a Python file with type checking:

```sh
spython run file.py
```

Spython checks type annotations and allowed constructs for the teaching level before execution. If there are errors, execution is blocked and errors are displayed.

```python
# hello.py
def main() -> None:
    print("Hello world!")

main()
```

```sh
$ spython run --level 5 hello.py
Hello world!
```


## Teaching levels

Spython restricts which Python constructs are available based on the teaching level. The default level is 5, the whole language.

| Level | Name       | Added constructs                                                      |
|-------|------------|-----------------------------------------------------------------------|
| 0     | Functions  | `def`, `return`, scalars, `str` indexing                              |
| 1     | Selection  | `if`/`elif`/`else`, `x if c else y`                                   |
| 2     | User types | `class` (Enum / `@dataclass`), `match`                                |
| 3     | Repetition | `list` literals, `for`, `while`, `+=`                                 |
| 4     | Classes    | `class` with methods, `dict`/`set`, comprehensions, `lambda`          |
| 5     | Full       | unrestricted (only annotations are still required)                    |

To specify the level:

```sh
spython run --level 2 file.py
```

For example, at level 0, using `if` produces an error:

```python
# cond.py
def f(x: int) -> int:
    if x > 0:
        return x
    return 0
```

```sh
$ spython run --level 0 cond.py
error[forbidden-selection]: `if` statement is not allowed at level 0 (Functions)
```


## Additional restrictions at levels 0–3

Beyond controlling which constructs are available, levels 0 through 3 apply
extra restrictions designed to catch common beginner mistakes. All of these
are lifted at level 4.

- The test of `if`/`elif`/`while`/ternary/`assert`, the guard of a `case`,
  and the operands of `and`/`or`/`not` must have type `bool`. Implicit
  truthiness (`if x:` with `x: int`) is rejected.
- `bool` values are not allowed as operands of `+`, `-`, `*`, `/`, `//`,
  `%`, `**`, `<<`, `>>`, augmented assignment, or unary `+`/`-`. This
  catches student bugs like `x + True`, which Python runs by reading `True`
  as `1`.
- An `int` beside a `float` in an arithmetic operator is rejected, and so is
  an `int` assigned to, returned as, or passed as a `float`. `3 * r` with
  `r: float` is written `3.0 * r`, and `float(n)` turns an `int` into a
  `float`.
- A `bool` assigned to, returned as, or passed as an `int` or a `float` is
  rejected, so `x: int = True` and a function annotated `-> int` that
  returns `3 > 2` are errors.
- `a < b < c` and `a == b != c` must be split with `and`, since Python's
  chained-comparison semantics are surprising for beginners.
- An expression whose result is discarded (anything other than a function
  call, a docstring, or `...`) is rejected, catching cases like `x + 1`
  where the student forgot to assign or print.
- Function parameters cannot have default values; every argument must be
  passed explicitly.

From level 4 on, numbers follow Python. A `bool` in arithmetic counts as
`0` or `1`, as in `total += x > 0`, and an `int` goes where a `float` goes.

At levels 0 to 4, a value is compared only with one of its own type, by `==`,
`!=`, `<`, `<=`, `>` and `>=`. A `bool`, an `int` and a `float` are of three
types, so `x > 0` with `x: float` is an error, and `x > 0.0` is the way to
write it. The type `int | float` is the same as `float`. A value of type
`int | None` compares with an `int`, and an instance of a class compares with
one of a base of the class. `in` looks only for a value with the type of the
items, so `"1" in [1, 2]` is an error.

At every level, a `float` exponent needs a base that is never negative,
because Python gives a complex number for `(-8) ** 0.5`. So `a ** 0.5` with
`a: float` is an error, and `math.sqrt(a)` is the way to write it.
`16.0 ** 0.5` and `x ** 2.0` are fine. A power of two `int` values can be a
`float`, because `2 ** -1` is `0.5`, and an error shows its type as `float`.
So `x: int = 2 ** n` is an error, and `int(2 ** n)` is the way to write it
when `n` is never negative.

At every level, `is` needs `None` on one side, or objects whose identity
Python fixes, such as members of an `Enum`, instances of a class, and lists.
With numbers, strings, `bytes` and tuples, whether two equal values are the
same object depends on the implementation, so `n is 0` is an error and
`n == 0` is the way to write it. At levels 0 to 4, `b is True` is also an
error, and the way to write it is `b`. At level 5, `is` takes a `bool` on one
side, as in `x is True` with `x: bool | None`.


## Required annotations

At all levels, spython requires complete type annotations:

- Every function parameter (except `self`/`cls`) must have a type annotation
- Every function must have a return type annotation
- Every class-body variable assignment must have a type annotation

```python
# no_annotation.py
def double(x):
    return x * 2
```

```sh
$ spython run no_annotation.py
error[missing-parameter-annotation]: Parameter `x` is missing a type annotation
error[missing-return-annotation]: Function `double` is missing a return type annotation
```

The correct version:

```python
# double.py
def double(x: int) -> int:
    return x * 2

print(double(5))
```

```sh
$ spython run --level 5 double.py
10
```


## Style

Spython also checks the style of the code. At levels 0 to 4, a problem of
style is an error. At level 5 it is a warning: the message appears and the
program runs.

- The name of a function, of a parameter and of a variable in a function is
  in lower case, the name of a class is as in `BankAccount`, and the name of a
  member of an `Enum` is in upper case.
- The first parameter of a method is `self`, and the one of a `@classmethod`
  is `cls`.
- `x == None` is written `x is None`, and `b == True`, with a `bool`, is
  written `b`.
- `not x in xs` is written `x not in xs`, and `not x is None` is written
  `x is not None`.
- An `if` that only returns `True` or `False` is written as a `return` of the
  condition.
- An f-string has at least one place in braces, and a `pass` is alone in its
  block.

For example, with the name `Double`:

```sh
$ spython run double.py
warning[invalid-function-name]: Function name `Double` should be lowercase
10
```


# Interactive mode (REPL)

To enter interactive mode:

```sh
spython
```

In the REPL, you can type expressions and definitions:

```
>>> 1 + 2
3
>>> x: int = 10
>>> x * 2
20
```

The REPL checks types and annotations on each input. Definitions without annotations are rejected:

```
>>> def f(x): return x
error[missing-parameter-annotation]: Parameter `x` is missing a type annotation
error[missing-return-annotation]: Function `f` is missing a return type annotation
```

The correct version:

```
>>> def f(x: int) -> int:
...     return x * 2
...
>>> f(5)
10
```

To specify the teaching level in the REPL:

```sh
spython repl --level 3
```

You can also load a file, making its definitions available in the REPL.
For example, given the file `double.py`:

```python
def double(x: int) -> int:
    """
    >>> double(0)
    0
    >>> double(3)
    6
    """
    return x * 2
```

You can use the `double` function in the REPL:

```sh
spython repl --level 5 double.py
```

```
>>> double(5)
10
>>> double(3) + 1
7
```

The file is checked (types and doctests) before being loaded.


## REPL commands

`:help` — Shows available commands.

`:type` — Shows the static type of an expression without evaluating it:

```
>>> :type 1 + 2
int
>>> :type [1, 2, 3]
list[int]
>>> :type "hello"
str
```

`:time` — Evaluates an expression and shows its execution time:

```
>>> :time 2 ** 100000
... large number ...
Time: 5 ms
```

`:theme` — Shows or changes the syntax highlighting theme (`light` or `dark`):

```
>>> :theme
dark
>>> :theme light
light
```

The theme is saved to the user's configuration directory.

`:quit` — Exits the REPL (or `Ctrl+d`).


# Tests (doctests)

To run the doctests of a file:

```sh
spython test file.py
```

Doctests are type-checked before they are run, following the same rules
as the surrounding teaching level.

Tests are written as doctests in docstrings:

```python
# test.py
def double(x: int) -> int:
    """
    >>> double(0)
    0
    >>> double(3)
    6
    """
    return x * 2
```

```sh
$ spython test --level 5 test.py
Running tests...
  double
2 tests, 2 successes, 0 failures and 0 errors.
```

Examples follow the rules of Python's `doctest` module. The expected
output ends at a blank line or at the next `>>>`, so a blank line inside
the output is written as `<BLANKLINE>`. An example that raises an exception
expects the last line of the traceback, either alone or after a
`Traceback (most recent call last):` line:

```python
def first(xs: list[int]) -> int:
    """
    >>> first([7, 8])
    7
    >>> first([])
    Traceback (most recent call last):
    ...
    IndexError: list index out of range
    """
    return xs[0]
```

Each example holds one statement. The examples of a docstring see the
names of the module and the names that the examples before them define,
and a name defined in one docstring does not exist in the others. The
runner has no options, so a `# doctest:` directive is an error. A doctest
that would never run is an error too. This happens in a function defined
inside another function, in a definition under a check of `__name__`, and
in a `__test__` dictionary.

Use `--verbose` to see all tests (not just failures):

```sh
spython test --level 5 --verbose test.py
```


# Checking

To check the types of a file without running it:

```sh
spython check file.py
```

If there are no errors or warnings, no output is produced. Otherwise, they are displayed. The command fails only when there is an error.


# Formatting

To format Python files:

```sh
spython format file.py
```

Or to format all `.py` files in a directory:

```sh
spython format directory/
```

To find out which files are not formatted, without changing any of them:

```sh
spython format --check directory/
```

Each file that is not formatted is named, and the command ends with a
failing status. This is what a continuous integration job runs.

With no path, `format` reads the code from the standard input and writes the
formatted code to the standard output. This is what an editor calls to format
the file it has open:

```sh
spython format < file.py
```


# Commands

| Command | Description |
|---------|-------------|
| `spython` | Interactive mode (REPL) |
| `spython repl [file]` | Interactive mode (REPL) |
| `spython run file` | Run the file with type checking |
| `spython check file` | Check the types without running |
| `spython test files` | Run doctests |
| `spython format [--check] paths` | Format code, or say what is not formatted |
| `spython help [command]` | Show help, of the program or of a command |

# Options

| Option | Description |
|--------|-------------|
| `--level N` | Teaching level (0-5, default: 5) |
| `--verbose` | Show all tests (with `test`) |
| `--version` | Print version |

The options come before the file, as in `spython run --level 2 file.py`.
