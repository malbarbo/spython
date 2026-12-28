The web playground lets you use spython directly in the browser, with no installation required.


# Layout

The interface is split into two panels:

- **Editor panel** (left or top): where you write Python code
- **REPL panel** (right or bottom): where output is displayed

The initial layout is chosen automatically based on screen dimensions: horizontal for wide screens and vertical for tall screens.


# Toolbar

- **Run** (▶): Formats and runs the definitions
- **Stop** (■): Interrupts execution
- **Theme** (☀): Toggles between light and dark themes
- **Layout**: Toggles between horizontal and vertical layout
- **Level**: Selects the teaching level (0-5)


# Keyboard shortcuts

| Shortcut | Description |
|----------|-------------|
| `Ctrl+r` | Run definitions |
| `Ctrl+f` | Format code |
| `Ctrl+j` | Focus on editor panel |
| `Ctrl+k` | Focus on REPL panel |
| `Ctrl+d` | Show/hide editor panel |
| `Ctrl+i` | Show/hide REPL panel |
| `Ctrl+l` | Toggle horizontal/vertical layout |
| `Ctrl+t` | Toggle light/dark theme |
| `Ctrl+?` | Show help dialog |
| `Esc` | Close help dialog |


# How to use

1. Write your definitions in the editor panel
2. Press `Ctrl+r` or click **Run**
3. Use the REPL to evaluate expressions using the definitions

The **Run** button (or `Ctrl+r`) formats the code, checks types and annotations, runs doctests, and loads definitions into the REPL. After that, you can call the functions defined in the editor directly in the REPL.

The REPL checks types and annotations on each input. Definitions without annotations or with constructs forbidden for the selected level are rejected before execution.


# Teaching levels

The level selector in the toolbar controls which Python constructs are allowed:

| Level | Name       | Added constructs                                                      |
|-------|------------|-----------------------------------------------------------------------|
| 0     | Functions  | `def`, `return`, scalars, `str` indexing                              |
| 1     | Selection  | `if`/`elif`/`else`, `x if c else y`                                   |
| 2     | User types | `class` (Enum / `@dataclass`), `match`                                |
| 3     | Repetition | `list` literals, `for`, `while`, `+=`                                 |
| 4     | Classes    | `class` with methods, `dict`/`set`, comprehensions, `lambda`          |
| 5     | Full       | unrestricted (only annotations are still required)                    |

Levels 0 through 3 apply extra restrictions aimed at common beginner
mistakes, all lifted at level 4:

- The test of `if`/`elif`/`while`/ternary/`assert`, the guard of a `case`,
  and the operands of `and`/`or`/`not` must have type `bool`.
- `bool` values are not allowed in `+`, `-`, `*`, `/`, `//`, `%`, `**`,
  `<<`, `>>`, augmented assignment, or unary `+`/`-`.
- An `int` beside a `float` in an arithmetic operator is rejected, and so is
  an `int` assigned to, returned as, or passed as a `float`. `3 * r` with
  `r: float` is written `3.0 * r`, and `float(n)` turns an `int` into a
  `float`.
- A `bool` assigned to, returned as, or passed as an `int` or a `float` is
  rejected, so `x: int = True` and a function annotated `-> int` that
  returns `3 > 2` are errors.
- `a < b < c` must be split with `and`.
- An expression whose result is discarded (other than a function call, a
  docstring, or `...`) is rejected.
- Function parameters cannot have defaults.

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


# REPL commands

`:type` — Shows the static type of an expression without evaluating it:

```
>>> :type 1 + 2
int
>>> :type [1, 2, 3]
list[int]
```

`:time` — Evaluates an expression and shows its execution time:

```
>>> :time 2 ** 100000
... large number ...
Time: 5 ms
```


# Themes

The playground supports two themes based on the Zed editor:

- **One Light** -- light theme (default)
- **One Dark** -- dark theme

The preference is saved in the browser.
