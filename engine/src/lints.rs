//! Custom lint rules for spython.
//!
//! This module defines lint rules specific to spython's educational focus:
//! annotation requirements and construct restriction levels.
//!
//! The default level of a lint is the one that it has at level 5 of the
//! language, `Warn` for a lint of style. Each lint is an error at the other
//! levels, as [`severity`] says.

use ruff_db::diagnostic::Severity;
use ty_python_semantic::declare_lint;
use ty_python_semantic::lint::{Level, LintMetadata, LintStatus};

/// How serious a problem of `lint` is at `level`. A program with an error
/// does not run, and one with only warnings does.
pub(crate) fn severity(lint: &LintMetadata, level: crate::Level) -> Severity {
    match (level, lint.default_level()) {
        (crate::Level::Full, Level::Warn) => Severity::Warning,
        _ => Severity::Error,
    }
}

declare_lint! {
    /// ## What it does
    /// Checks that every function parameter (other than the implicit receiver
    /// `self` / `cls` of a method) carries a type annotation.
    ///
    /// ## Why is this bad?
    /// Unannotated parameters prevent the type checker from verifying call sites
    /// and make it harder for readers to understand what types a function expects.
    ///
    /// ## Example
    /// ```python
    /// def add(x, y):       # error: x and y are unannotated
    ///     return x + y
    /// ```
    ///
    /// Use instead:
    /// ```python
    /// def add(x: int, y: int) -> int:
    ///     return x + y
    /// ```
    pub(crate) static MISSING_PARAMETER_ANNOTATION = {
        summary: "missing type annotation for a function parameter",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// ## What it does
    /// Checks that every function and method declares a return type annotation.
    ///
    /// ## Why is this bad?
    /// Without a return type the type checker cannot verify that callers use the
    /// return value correctly, and the intent of the function is harder to understand.
    ///
    /// ## Example
    /// ```python
    /// def greet(name: str):   # error: no return type
    ///     print(f"Hello, {name}!")
    /// ```
    ///
    /// Use instead:
    /// ```python
    /// def greet(name: str) -> None:
    ///     print(f"Hello, {name}!")
    /// ```
    pub(crate) static MISSING_RETURN_ANNOTATION = {
        summary: "missing return type annotation for a function",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// ## What it does
    /// Checks that every variable assigned directly in a class body carries
    /// a type annotation. A variable that a base declares needs none, and
    /// neither does one bound once to a `str`, `int`, `float` or `bool`
    /// literal, or to a tuple, list or set of `str` literals. The literal
    /// declares its type, as the annotation would.
    ///
    /// ## Why is this bad?
    /// Unannotated class-level assignments are treated as having type `Unknown`
    /// by the type checker, which weakens its ability to reason about the class
    /// and its instances.
    ///
    /// ## Example
    /// ```python
    /// class Point:
    ///     x = abs(-1)   # error: no annotation
    /// ```
    ///
    /// Use instead:
    /// ```python
    /// class Point:
    ///     x: int = abs(-1)
    /// ```
    pub(crate) static MISSING_ATTRIBUTE_ANNOTATION = {
        summary: "missing type annotation for a class-body variable assignment",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

// --- Construct restriction lints ---

declare_lint! {
    /// Forbids `if`/`elif`/`else` and the conditional expression before level
    /// 1 (Selection).
    pub(crate) static FORBIDDEN_SELECTION = {
        summary: "`if` not allowed at this level",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// Forbids `for` and `while` loops before level 3.
    pub(crate) static FORBIDDEN_LOOP = {
        summary: "loop not allowed at this level",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// Forbids list/tuple/dict/set literals before the appropriate level.
    pub(crate) static FORBIDDEN_COLLECTION_LITERAL = {
        summary: "collection literal not allowed at this level",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// Forbids `class` definitions before level 2.
    pub(crate) static FORBIDDEN_CLASS = {
        summary: "`class` not allowed at this level",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// Forbids methods inside classes before level 4.
    pub(crate) static FORBIDDEN_CLASS_METHOD = {
        summary: "method in class not allowed at this level",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// Forbids list/set/dict comprehensions and generator expressions before level 4.
    pub(crate) static FORBIDDEN_COMPREHENSION = {
        summary: "comprehension not allowed at this level",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// Forbids `lambda` expressions before level 4.
    pub(crate) static FORBIDDEN_LAMBDA = {
        summary: "`lambda` not allowed at this level",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// Forbids augmented assignment (`+=`, `-=`, etc.) before level 3.
    pub(crate) static FORBIDDEN_AUG_ASSIGN = {
        summary: "augmented assignment not allowed at this level",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// Forbids `global`, `nonlocal`, `with`, `try`, `async`, `await`, `yield`
    /// and `del` below level 5.
    pub(crate) static FORBIDDEN_CONSTRUCT = {
        summary: "construct not allowed",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// ## What it does
    /// Rejects an import of a module of the standard library that the backend
    /// does not have. The message lists the ones it has.
    ///
    /// ## Why is this bad?
    /// A program can import only these modules, the `spython` library and the
    /// modules beside the file, so it could not run with another one.
    ///
    /// ## Example
    /// ```python
    /// import socket    # error: not available
    /// ```
    pub(crate) static UNAVAILABLE_MODULE = {
        summary: "import of a module that spython does not have",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// ## What it does
    /// Rejects an expression with more than 10000 levels, one inside the
    /// other.
    ///
    /// ## Why is this bad?
    /// The checker and the compiler recurse over the levels, and CPython
    /// refuses such an expression too.
    ///
    /// ## Example
    /// ```python
    /// x = 1 + 1 + 1  # and 9998 more terms: error
    /// ```
    pub(crate) static DEEP_EXPRESSION = {
        summary: "expression with too many levels",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// ## What it does
    /// Rejects a use of `sys` other than `sys.argv`, `sys.stdin.read()`,
    /// `sys.stdout.write(s)` and `sys.stderr.write(s)`, with the wasmgc
    /// backend.
    ///
    /// ## Why is this bad?
    /// The compiler has only these four parts of `sys`. A `from sys import`
    /// or an `import sys as` gives the module or its parts another name,
    /// which the compiler does not follow.
    ///
    /// ## Example
    /// ```python
    /// import sys
    /// sys.exit(1)    # error: not available
    /// ```
    pub(crate) static UNSUPPORTED_SYS_MEMBER = {
        summary: "use of a part of `sys` the compiler does not have",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// ## What it does
    /// Rejects an import of a module beside the file whose name is also the
    /// name of a module that Python loads on its own, such as `enum` or
    /// `copy`.
    ///
    /// ## Why is this bad?
    /// The interpreter takes its own module first and never reads the file,
    /// so the program runs with a module other than the one it was checked
    /// against. The compiler refuses the same names.
    ///
    /// ## Example
    /// ```python
    /// import copy    # error: with a `copy.py` beside the file
    /// ```
    pub(crate) static SHADOWED_MODULE = {
        summary: "import of a module beside the file with the name of one of Python",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// ## What it does
    /// Rejects a name that starts with `__spython_`.
    ///
    /// ## Why is this bad?
    /// The check of the doctests of a file adds functions and variables with
    /// that prefix, and a name of the program with the same prefix would be
    /// taken for one of them.
    ///
    /// ## Example
    /// ```python
    /// __spython_doctest_0__ = 1    # error
    /// ```
    pub(crate) static RESERVED_NAME = {
        summary: "name with the prefix that spython reserves",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// Forbids `match` statements before level 2.
    pub(crate) static FORBIDDEN_MATCH = {
        summary: "`match` not allowed at this level",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// ## What it does
    /// Checks that conditions in `if` / `elif` / `while` / ternary expressions,
    /// the guard of a `case`, operands of `and` / `or` / `not`, and `assert`
    /// tests have type `bool` at teaching levels 0–3.
    ///
    /// ## Why is this bad?
    /// Python's truthiness rules (non-zero int is truthy, non-empty string is
    /// truthy, etc.) are a common source of bugs for students. At the teaching
    /// levels, requiring explicit boolean expressions forces students to write
    /// the comparison they actually mean.
    ///
    /// ## Example
    /// ```python
    /// x: int = 3
    /// if x:          # error: condition is int, not bool
    ///     pass
    /// ```
    ///
    /// Use instead:
    /// ```python
    /// x: int = 3
    /// if x > 0:
    ///     pass
    /// ```
    pub(crate) static NON_BOOLEAN_CONDITION = {
        summary: "condition is not a boolean value",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// ## What it does
    /// Rejects `bool` operands in arithmetic operators (`+`, `-`, `*`, `/`,
    /// `//`, `%`, `**`) and shifts (`<<`, `>>`), augmented assignment with
    /// those operators, and unary `+` / `-` at teaching levels 0–3.
    ///
    /// ## Why is this bad?
    /// Python treats `bool` as a subclass of `int`, so `True + 1` silently
    /// evaluates to `2`. This hides bugs where a student used a boolean
    /// where they meant a number.
    ///
    /// ## Example
    /// ```python
    /// def f(x: int) -> int:
    ///     return x + True   # error: bool operand in arithmetic
    /// ```
    pub(crate) static BOOL_IN_ARITHMETIC = {
        summary: "bool operand in arithmetic expression",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// ## What it does
    /// Rejects an `int` where a `float` goes at teaching levels 0–3. That is
    /// an arithmetic operator with an `int` on one side and a `float` on the
    /// other, and an `int` assigned to a variable, returned from a function
    /// or passed to a parameter of the program whose type is `float`.
    ///
    /// ## Why is this bad?
    /// Python turns the `int` into a `float` without a word, so a student
    /// does not see where a number stops being exact. ty reads an annotation
    /// `int | float` as `float`, so the lint rejects an `int` there too.
    ///
    /// ## Example
    /// ```python
    /// def area(r: float) -> float:
    ///     return 3 * r * r   # error: int operand with a float
    /// ```
    ///
    /// Use instead:
    /// ```python
    /// def area(r: float) -> float:
    ///     return 3.0 * r * r
    /// ```
    pub(crate) static INT_AS_FLOAT = {
        summary: "int used as a float",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// ## What it does
    /// Rejects a `bool` assigned to a variable, returned from a function or
    /// passed to a parameter of the program whose type is `int` or `float`,
    /// at teaching levels 0–3.
    ///
    /// ## Why is this bad?
    /// Python treats `bool` as a subclass of `int`, so `x: int = True` gives
    /// `x` the value `1`. This hides bugs where a student used a comparison
    /// where they meant a number.
    ///
    /// ## Example
    /// ```python
    /// def count(x: int) -> int:
    ///     return x > 0   # error: bool where an int goes
    /// ```
    pub(crate) static BOOL_AS_NUMBER = {
        summary: "bool used as a number",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// ## What it does
    /// Rejects `**`, `**=` and `pow` with a `float` exponent and an `int` or
    /// `float` base that can be negative, at every level. A base that is a
    /// `bool` or a literal that is not negative, and an exponent that is a
    /// whole `float` literal, such as `16.0 ** 0.5` and `x ** 2.0`, are fine.
    ///
    /// ## Why is this bad?
    /// Python gives a `complex` for `(-8) ** 0.5`, where the student expects
    /// a `float`. `math.sqrt` and `math.pow` give a `float`, and raise
    /// `ValueError` for a negative base.
    ///
    /// ## Example
    /// ```python
    /// def hypotenuse(a: float, b: float) -> float:
    ///     return (a * a + b * b) ** 0.5   # error: float exponent
    /// ```
    ///
    /// Use instead:
    /// ```python
    /// import math
    ///
    /// def hypotenuse(a: float, b: float) -> float:
    ///     return math.sqrt(a * a + b * b)
    /// ```
    pub(crate) static FLOAT_EXPONENT = {
        summary: "float exponent with a base that can be negative",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// ## What it does
    /// Rejects `is` and `is not` at every level when a side can be an `int`,
    /// a `float`, a `complex`, a `bool`, a `str`, a `bytes` or a `tuple`,
    /// unless the other side is `None`. At level 5 the other side can also be a
    /// `bool`, since `True` and `False` are one object each.
    ///
    /// ## Why is this bad?
    /// Whether two equal values of these classes are the same object depends
    /// on the implementation. With `n = 1000`, `n is 1000` is `True` in
    /// CPython and `False` in spython.
    ///
    /// ## Example
    /// ```python
    /// def is_zero(n: int) -> bool:
    ///     return n is 0   # error: is comparison
    /// ```
    ///
    /// Use instead:
    /// ```python
    /// def is_zero(n: int) -> bool:
    ///     return n == 0
    /// ```
    pub(crate) static IS_COMPARISON = {
        summary: "is comparison with a value whose identity depends on the implementation",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// ## What it does
    /// Rejects `==`, `!=`, `<`, `<=`, `>` and `>=` between values of two types,
    /// and `in` and `not in` between a value and items of another type, at
    /// levels 0–4. A `bool`, an `int` and a `float` are of three types. A side
    /// with a union needs one type of the other side, and an instance of a
    /// class compares with one of a base of the class.
    ///
    /// ## Why is this bad?
    /// `==` of values of two types is `False` for most types, so the program
    /// has a test that never holds. A number is equal to one of another type,
    /// and the program hides that it mixes them.
    ///
    /// ## Example
    /// ```python
    /// def is_answer(s: str) -> bool:
    ///     return s == 42   # error: str and int
    /// ```
    ///
    /// Use instead:
    /// ```python
    /// def is_answer(s: str) -> bool:
    ///     return int(s) == 42
    /// ```
    pub(crate) static COMPARISON_OF_TWO_TYPES = {
        summary: "comparison of values of two types",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// ## What it does
    /// Rejects chained comparisons like `a < b < c` or `a == b != c` at
    /// teaching levels 0–3.
    ///
    /// ## Why is this bad?
    /// Python interprets `a == b != c` as `(a == b) and (b != c)`, which is
    /// surprising for beginners who expect left-to-right evaluation. Requiring
    /// explicit `and` / `or` forces students to write what they mean.
    ///
    /// ## Example
    /// ```python
    /// if a < b < c:          # error: chained comparison
    ///     pass
    /// ```
    ///
    /// Use instead:
    /// ```python
    /// if a < b and b < c:
    ///     pass
    /// ```
    pub(crate) static CHAINED_COMPARISON = {
        summary: "chained comparison",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// ## What it does
    /// Rejects expression statements whose result is discarded (other than
    /// function calls and string/ellipsis literals) at teaching levels 0–3.
    ///
    /// ## Why is this bad?
    /// An expression statement like `x + 1` has no effect. The value is
    /// computed and thrown away. It usually means the student forgot an
    /// assignment or a `print`. Calls are allowed because they may have side
    /// effects, and string literals are allowed as docstrings.
    ///
    /// ## Example
    /// ```python
    /// def f(x: int) -> int:
    ///     x + 1        # error: result is discarded
    ///     return x
    /// ```
    pub(crate) static BARE_EXPRESSION = {
        summary: "bare expression statement has no effect",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// ## What it does
    /// Rejects default values on function parameters at teaching levels 0–3.
    ///
    /// ## Why is this bad?
    /// Default arguments add subtle behavior, especially mutable defaults
    /// that are shared between calls, and hide which values a function
    /// actually needs. At the teaching levels, students should pass every
    /// argument explicitly.
    ///
    /// ## Example
    /// ```python
    /// def f(x: int = 0) -> int:   # error: default argument
    ///     return x
    /// ```
    pub(crate) static FORBIDDEN_DEFAULT_ARG = {
        summary: "default argument value is not allowed at this level",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// ## What it does
    /// Checks that function names follow the `snake_case` naming convention
    /// (lowercase letters, digits, and underscores).
    ///
    /// An error at levels 0–4 and a warning at level 5.
    ///
    /// ## Why is this bad?
    /// PEP 8 recommends `snake_case` for function names. Mixing styles makes
    /// student code harder to read and inconsistent with most Python libraries.
    ///
    /// Methods explicitly decorated with `@override` or `@overload` are
    /// exempt, as they are defined elsewhere with the original name.
    ///
    /// ## Example
    /// ```python
    /// def myFunction() -> None:    # error: should be lowercase
    ///     pass
    /// ```
    ///
    /// Use instead:
    /// ```python
    /// def my_function() -> None:
    ///     pass
    /// ```
    pub(crate) static INVALID_FUNCTION_NAME = {
        summary: "function name should be lowercase",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Warn,
    }
}

declare_lint! {
    /// ## What it does
    /// Checks that class names follow the `CapWords` (CamelCase) convention.
    ///
    /// An error at levels 0–4 and a warning at level 5.
    ///
    /// ## Why is this bad?
    /// PEP 8 recommends `CapWords` for class names. The check accepts an
    /// optional leading underscore and rejects names containing underscores
    /// after the first character (e.g. `My_Class`) or names starting with a
    /// lowercase letter (e.g. `my_class`).
    ///
    /// ## Example
    /// ```python
    /// class my_class:    # error: should use CapWords
    ///     pass
    /// ```
    ///
    /// Use instead:
    /// ```python
    /// class MyClass:
    ///     pass
    /// ```
    pub(crate) static INVALID_CLASS_NAME = {
        summary: "class name should use CapWords convention",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Warn,
    }
}

declare_lint! {
    /// ## What it does
    /// Checks that function and method parameters use `snake_case` (no
    /// uppercase letters).
    ///
    /// An error at levels 0–4 and a warning at level 5.
    ///
    /// ## Why is this bad?
    /// PEP 8 recommends lowercase parameter names, matching variable and
    /// function naming. Methods explicitly decorated with `@override` are
    /// exempt, as the parameter names there mirror the parent class.
    ///
    /// ## Example
    /// ```python
    /// def f(X: int) -> int:    # error: argument should be lowercase
    ///     return X
    /// ```
    ///
    /// Use instead:
    /// ```python
    /// def f(x: int) -> int:
    ///     return x
    /// ```
    pub(crate) static INVALID_ARGUMENT_NAME = {
        summary: "argument name should be lowercase",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Warn,
    }
}

declare_lint! {
    /// ## What it does
    /// Checks that variables assigned inside a function (including loop
    /// targets) use `snake_case`. Module-level `UPPER_CASE` constants are
    /// allowed and not flagged, and so are the variables that the examples of
    /// a doctest assign.
    ///
    /// An error at levels 0–4 and a warning at level 5.
    ///
    /// ## Why is this bad?
    /// PEP 8 recommends lowercase names for local variables. Uppercase or
    /// mixedCase locals confuse the reader: `UPPER_CASE` is the convention
    /// for module-level constants.
    ///
    /// ## Example
    /// ```python
    /// def f(x: int) -> int:
    ///     Y: int = x + 1    # error: variable should be lowercase
    ///     return Y
    /// ```
    ///
    /// Use instead:
    /// ```python
    /// def f(x: int) -> int:
    ///     y: int = x + 1
    ///     return y
    /// ```
    pub(crate) static NON_LOWERCASE_VARIABLE_IN_FUNCTION = {
        summary: "variable in function should be lowercase",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Warn,
    }
}

declare_lint! {
    /// ## What it does
    /// Checks that members of an `Enum` (or `IntEnum`, `StrEnum`, `Flag`,
    /// `IntFlag`) subclass use `UPPER_CASE` names.
    ///
    /// An error at levels 0–4 and a warning at level 5.
    ///
    /// ## Why is this bad?
    /// PEP 8 treats enum members as class-level constants and recommends
    /// `UPPER_CASE_WITH_UNDERSCORES` for them. Methods on the enum class are
    /// not flagged.
    ///
    /// ## Example
    /// ```python
    /// from enum import IntEnum
    ///
    /// class Color(IntEnum):
    ///     red = 1     # error: should be uppercase
    ///     blue = 2
    /// ```
    ///
    /// Use instead:
    /// ```python
    /// from enum import IntEnum
    ///
    /// class Color(IntEnum):
    ///     RED = 1
    ///     BLUE = 2
    /// ```
    pub(crate) static NON_UPPERCASE_ENUM_MEMBER = {
        summary: "enum member should be uppercase",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Warn,
    }
}

declare_lint! {
    /// ## What it does
    /// Rejects equality comparisons against `None` (`x == None`, `x != None`).
    ///
    /// An error at levels 0–4 and a warning at level 5.
    ///
    /// ## Why is this bad?
    /// PEP 8 says comparisons to singletons like `None` should always use
    /// `is` / `is not`, never `==` / `!=`. The two are not always equivalent
    /// (custom `__eq__` can lie), and `is None` is the idiomatic Python.
    pub(crate) static NONE_COMPARISON = {
        summary: "comparison to `None` should use `is` / `is not`",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Warn,
    }
}

declare_lint! {
    /// ## What it does
    /// Rejects equality comparisons against `True` or `False` (e.g.
    /// `x == True`), when the other side is a `bool`.
    ///
    /// An error at levels 0–4 and a warning at level 5.
    ///
    /// ## Why is this bad?
    /// Comparing a boolean to `True` is redundant. Write `x` instead of
    /// `x == True`, and `not x` instead of `x == False`.
    pub(crate) static TRUE_FALSE_COMPARISON = {
        summary: "comparison to `True` / `False` is redundant",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Warn,
    }
}

declare_lint! {
    /// ## What it does
    /// Rejects `not <a> in <b>`; suggests `<a> not in <b>`.
    ///
    /// An error at levels 0–4 and a warning at level 5.
    ///
    /// ## Why is this bad?
    /// The `not in` operator reads more naturally and is what PEP 8
    /// recommends. `not x in y` looks like `(not x) in y` to a careless
    /// reader.
    pub(crate) static NOT_IN_TEST = {
        summary: "test for membership should use `not in`",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Warn,
    }
}

declare_lint! {
    /// ## What it does
    /// Rejects `not <a> is <b>`; suggests `<a> is not <b>`.
    ///
    /// An error at levels 0–4 and a warning at level 5.
    ///
    /// ## Why is this bad?
    /// `is not` reads more naturally than `not ... is ...` and is the form
    /// PEP 8 recommends.
    pub(crate) static NOT_IS_TEST = {
        summary: "test for object identity should use `is not`",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Warn,
    }
}

declare_lint! {
    /// ## What it does
    /// Checks that the first parameter of an instance method is named
    /// `self`, and the one of a `@classmethod` `cls`. A `@staticmethod` is
    /// skipped.
    ///
    /// An error at levels 0–4 and a warning at level 5.
    ///
    /// ## Why is this bad?
    /// PEP 8 says: "Always use `self` for the first argument to instance
    /// methods." Diverging confuses readers and tools that expect the
    /// convention.
    ///
    /// ## Example
    /// ```python
    /// class Box:
    ///     x: int
    ///     def __init__(this, x: int) -> None:    # error
    ///         this.x = x
    /// ```
    pub(crate) static INVALID_FIRST_ARGUMENT_NAME_FOR_METHOD = {
        summary: "first argument of an instance method should be `self`",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Warn,
    }
}

declare_lint! {
    /// ## What it does
    /// Detects an `if` whose only purpose is to return `True` or `False`,
    /// like `if cond: return True else: return False`, where `cond` is a
    /// `bool`.
    ///
    /// An error at levels 0–4 and a warning at level 5.
    ///
    /// ## Why is this bad?
    /// `return cond` (or `return not cond`) says the same thing in one
    /// line. The longer form suggests the author didn't realize a boolean
    /// expression is already a value.
    ///
    /// ## Example
    /// ```python
    /// def positive(x: int) -> bool:
    ///     if x > 0:
    ///         return True
    ///     else:
    ///         return False
    /// ```
    ///
    /// Use instead:
    /// ```python
    /// def positive(x: int) -> bool:
    ///     return x > 0
    /// ```
    pub(crate) static NEEDLESS_BOOL = {
        summary: "return the condition directly instead of `if cond: return True else: return False`",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Warn,
    }
}

declare_lint! {
    /// ## What it does
    /// Detects f-strings that have no placeholder expressions
    /// (e.g. `f"hello"`).
    ///
    /// An error at levels 0–4 and a warning at level 5.
    ///
    /// ## Why is this bad?
    /// An f-string without placeholders is just a regular string, and the
    /// `f` prefix is misleading: a reader might expect interpolations that
    /// aren't there. It can also indicate that the author forgot to add
    /// the `{...}` they meant to.
    pub(crate) static F_STRING_MISSING_PLACEHOLDERS = {
        summary: "f-string has no placeholders; use a regular string",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Warn,
    }
}

declare_lint! {
    /// ## What it does
    /// Detects local variables in a function that are assigned to but
    /// never read. Only enabled at teaching levels 0–3, since at higher
    /// levels closures and shadowing make the simple AST-based detection
    /// unreliable.
    ///
    /// Variables whose name starts with `_` are exempt (the conventional
    /// "I know it's unused" marker).
    ///
    /// ## Example
    /// ```python
    /// def f(x: int) -> int:
    ///     y: int = x + 1   # error: y is never read
    ///     return x
    /// ```
    pub(crate) static UNUSED_VARIABLE = {
        summary: "local variable is assigned but never used",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// ## What it does
    /// Detects `pass` statements in a body that already contains other
    /// statements (e.g. a docstring followed by `pass`). `pass` is a
    /// placeholder for an empty body and is unnecessary in that case.
    ///
    /// An error at levels 0–4 and a warning at level 5.
    ///
    /// ## Example
    /// ```python
    /// def f() -> None:
    ///     """Docstring."""
    ///     pass    # error: unnecessary
    /// ```
    pub(crate) static UNNECESSARY_PASS = {
        summary: "unnecessary `pass` statement",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Warn,
    }
}

declare_lint! {
    /// ## What it does
    /// Rejects a value whose type is `Any` or `Unknown`, or has one of them
    /// inside it, as `list[Unknown]` does. The error goes where the type
    /// first appears: an expression whose parts all have known types, an
    /// annotation, a parameter of a lambda, or a name in an import.
    ///
    /// ## Why is this bad?
    /// spython checks every operation before the program runs. With a
    /// dynamic type, the checker accepts any operation, and the error shows
    /// up only when the program runs.
    ///
    /// ## Example
    /// ```python
    /// def f(xs: list[int]) -> bool:
    ///     return xs == []     # error: `[]` is `list[Unknown]`
    /// ```
    ///
    /// Use instead:
    /// ```python
    /// def f(xs: list[int]) -> bool:
    ///     return len(xs) == 0
    /// ```
    pub(crate) static DYNAMIC_TYPE = {
        summary: "value whose type is not fully known",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// ## What it does
    /// Rejects the ways to turn off a part of the check in the code:
    /// `typing.cast`, `@typing.no_type_check` and the name `TYPE_CHECKING`.
    ///
    /// ## Why is this bad?
    /// spython checks every operation before the program runs. Each of these
    /// asks the checker to trust the code, or to read code that does not
    /// run, and the error shows up only when the program runs.
    ///
    /// ## Example
    /// ```python
    /// from typing import cast
    ///
    /// def half(x: object) -> int:
    ///     return cast(int, x) // 2   # error: `cast`
    /// ```
    ///
    /// Use instead:
    /// ```python
    /// def half(x: object) -> int:
    ///     assert isinstance(x, int)
    ///     return x // 2
    /// ```
    pub(crate) static UNCHECKED_CODE = {
        summary: "code that turns off a part of the check",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// ## What it does
    /// Rejects a generic class, such as `list` or `dict`, used as a type
    /// annotation without its parameters. Write `list[int]` (or whatever
    /// element type you mean) instead of bare `list`.
    ///
    /// ## Why is this bad?
    /// `list` by itself doesn't say what element type the list holds, which
    /// defeats the point of having type annotations. The type checker can't
    /// tell you whether `xs[0] + 1` is valid if `xs: list`. Always
    /// parameterize the generic.
    ///
    /// The check fires anywhere a type appears: function parameters, return
    /// types, variable annotations, class attributes, and nested generic
    /// arguments (e.g. `dict[str, list]` flags the inner `list`). An
    /// annotation with `Any` is a `dynamic-type` instead.
    ///
    /// ## Example
    /// ```python
    /// def f(xs: list) -> None:        # error: bare `list`
    ///     return None
    /// ```
    ///
    /// Use instead:
    /// ```python
    /// def f(xs: list[int]) -> None:
    ///     return None
    /// ```
    pub(crate) static MISSING_TYPE_PARAMETER = {
        summary: "generic type used without a type parameter",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// ## What it does
    /// Detects a function or class definition whose name was already defined
    /// by an earlier function or class in the same block.
    ///
    /// ## Why is this bad?
    /// Redefining a function or class in the same scope silently replaces the
    /// earlier one. It almost always indicates a copy-paste mistake or a
    /// leftover from an earlier version of the code, and the unreachable
    /// definition makes the code confusing to read.
    ///
    /// Functions decorated with `@overload` are exempt: the pattern is to
    /// declare several overload stubs and one implementation under the same
    /// name.
    ///
    /// ## Example
    /// ```python
    /// def area(side: int) -> int:
    ///     return side * side
    ///
    /// def area(side: int) -> int:   # error: redefines `area`
    ///     return side * 4
    /// ```
    pub(crate) static REDEFINED_FUNCTION_OR_CLASS = {
        summary: "function or class is redefined",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// ## What it does
    /// Rejects docstring lines that start with `>>>` or `...` but are not
    /// followed by a single space (e.g. `>>>foo`), a `>>>` with nothing
    /// after it, and a `>>>` with a `...` that have only comments and blank
    /// lines. The doctest runner refuses a docstring with the first, as the
    /// stdlib `doctest` module does, and skips the second, which is almost
    /// always a test the student forgot to write. The third fails as a
    /// `SyntaxError` in the stdlib, since it has no statement to run.
    ///
    /// ## Example
    /// ```python
    /// def add(x: int, y: int) -> int:
    ///     """
    ///     >>>add(1, 2)    # error: missing space after `>>>`
    ///     3
    ///     """
    ///     return x + y
    /// ```
    ///
    /// Use instead:
    /// ```python
    /// def add(x: int, y: int) -> int:
    ///     """
    ///     >>> add(1, 2)
    ///     3
    ///     """
    ///     return x + y
    /// ```
    pub(crate) static DOCTEST_MALFORMED_PROMPT = {
        summary: "malformed doctest prompt",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// ## What it does
    /// Rejects a `...` line that does not start in the column of its `>>>`,
    /// and a line of expected output that starts to the left of it. The
    /// doctest runner refuses such a docstring, as the stdlib `doctest`
    /// module does, so none of its tests would run.
    ///
    /// ## Example
    /// ```python
    /// def add(x: int, y: int) -> int:
    ///     """
    ///     >>> add(1,
    ///       ... 2)    # error: `...` is not under `>>>`
    ///     3
    ///     """
    ///     return x + y
    /// ```
    ///
    /// Use instead:
    /// ```python
    /// def add(x: int, y: int) -> int:
    ///     """
    ///     >>> add(1,
    ///     ... 2)
    ///     3
    ///     """
    ///     return x + y
    /// ```
    pub(crate) static DOCTEST_INCONSISTENT_INDENTATION = {
        summary: "doctest line out of line with its prompt",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// ## What it does
    /// Rejects a doctest in the docstring of a function or a class defined
    /// inside a function. The examples run in the namespace of the module,
    /// where a name defined inside a function does not exist, so the doctest
    /// runner leaves such a test out.
    ///
    /// ## Example
    /// ```python
    /// def outer() -> int:
    ///     def inner() -> int:
    ///         """
    ///         >>> inner()    # error: never runs
    ///         1
    ///         """
    ///         return 1
    ///     return inner()
    /// ```
    pub(crate) static DOCTEST_NEVER_RUNS = {
        summary: "doctest that never runs",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// ## What it does
    /// Rejects a doctest in the docstring of a definition under a check of
    /// `__name__`. The `test` command runs the file under a name of its own,
    /// and the page runs it as `__main__`, so the definition would exist for
    /// one and not for the other. The doctest runner leaves such a test out.
    ///
    /// ## Example
    /// ```python
    /// if __name__ == "__main__":
    ///     def main() -> None:
    ///         """
    ///         >>> main()    # error: never runs
    ///         """
    /// ```
    pub(crate) static DOCTEST_UNDER_NAME_CHECK = {
        summary: "doctest under a check of `__name__`",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// ## What it does
    /// Rejects a binding of the name `__test__`. The stdlib `doctest` runs
    /// the strings and the functions of a `__test__` dictionary as doctests,
    /// and the doctest runner of spython does not, so the tests in it would
    /// never run.
    ///
    /// ## Example
    /// ```python
    /// __test__ = {"double": ">>> 2 * 2\n4\n"}    # error: never runs
    /// ```
    pub(crate) static DOCTEST_TEST_DICT = {
        summary: "dictionary of doctests that never run",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// ## What it does
    /// Rejects a `# doctest:` directive in an example, such as `# doctest:
    /// +ELLIPSIS`. The doctest runner of spython has no options, so the
    /// directive would change nothing and the test would not do what the
    /// student meant.
    ///
    /// ## Example
    /// ```python
    /// def names() -> list[str]:
    ///     """
    ///     >>> names()  # doctest: +ELLIPSIS    # error: no options
    ///     ['ana', ...]
    ///     """
    ///     return ["ana", "bia"]
    /// ```
    pub(crate) static DOCTEST_DIRECTIVE = {
        summary: "doctest option directive",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// ## What it does
    /// Rejects a doctest example with a second statement on a later line.
    /// The doctest runner compiles an example as the interactive prompt reads
    /// one statement, as the stdlib `doctest` module does, and refuses it.
    ///
    /// ## Example
    /// ```python
    /// def double(n: int) -> int:
    ///     """
    ///     >>> x = 2
    ///     ... double(x)    # error: a second statement
    ///     4
    ///     """
    ///     return 2 * n
    /// ```
    ///
    /// Use instead:
    /// ```python
    /// def double(n: int) -> int:
    ///     """
    ///     >>> x = 2
    ///     >>> double(x)
    ///     4
    ///     """
    ///     return 2 * n
    /// ```
    pub(crate) static DOCTEST_MULTIPLE_STATEMENTS = {
        summary: "doctest example with more than one statement",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}

declare_lint! {
    /// ## What it does
    /// Rejects a `# type: ignore` or `# ty: ignore` comment, on a line or at
    /// the top of the file.
    ///
    /// ## Why is this bad?
    /// The comment hides the errors the checker finds, and they show up only
    /// when the program runs.
    ///
    /// ## Example
    /// ```python
    /// x: int = "a"  # type: ignore   # error
    /// ```
    ///
    /// Use instead:
    /// ```python
    /// x: str = "a"
    /// ```
    pub(crate) static IGNORE_COMMENT = {
        summary: "comment that hides errors from the checker",
        status: LintStatus::stable("0.0.0"),
        default_level: Level::Error,
    }
}
