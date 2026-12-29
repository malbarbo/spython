"""What the prelude asks of the compiler. Each function is an instruction of the module."""

from typing import LiteralString, NoReturn, Protocol, Self

from __spython_prelude__.big import BigInt

class StrBuilder:
    """A `str` that the prelude still writes, one code point at a time."""

    def __setitem__(self, index: int, code_point: int) -> None: ...

type Number = int | BigInt | float
"""An `int` or a `float` in the uniform value, where the annotation `float` is an f64."""

class Ordered(Protocol):
    """A value that `<` compares with a value of its type, which `sort`, `min` and `max`
    take."""

    def __lt__(self, other: Self, /) -> bool: ...

class Comparable(Protocol):
    """A value that `<`, `<=`, `>` and `>=` compare with a value of its type, which the order of
    two lists takes."""

    def __lt__(self, other: Self, /) -> bool: ...
    def __le__(self, other: Self, /) -> bool: ...
    def __gt__(self, other: Self, /) -> bool: ...
    def __ge__(self, other: Self, /) -> bool: ...

class I64:
    """An integer of 64 bits, which only the prelude holds. Its operators are the instructions of
    WASM, which wrap around the width."""

    def __add__(self, other: I64, /) -> I64: ...
    def __sub__(self, other: I64, /) -> I64: ...
    def __mul__(self, other: I64, /) -> I64: ...
    def __and__(self, other: I64, /) -> I64: ...
    def __or__(self, other: I64, /) -> I64: ...
    def __xor__(self, other: I64, /) -> I64: ...
    def __lshift__(self, other: I64, /) -> I64: ...
    def __rshift__(self, other: I64, /) -> I64: ...
    def __lt__(self, other: I64, /) -> bool: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __ne__(self, other: object, /) -> bool: ...

def i64(n: int) -> I64:
    """`n` as an `I64`. A literal goes from -2^63 to 2^64 - 1, and one above 2^63 - 1 wraps to a
    negative value."""

def i64_int(x: I64) -> int:
    """`x` as an `int`. A value outside 31 bits stops the program."""

def i64_shr_u(x: I64, k: I64) -> I64:
    """`x` shifted right by `k` bits, with zeros in the high bits, for a `k` from 0 to 63."""

def i64_rotl(x: I64, k: I64) -> I64:
    """`x` rotated left by `k` bits, for a `k` from 0 to 63."""

def i64_lt_u(x: I64, y: I64) -> bool:
    """Returns `True` if `x` is below `y` as numbers without a sign, `False` otherwise."""

def i64_div_s(x: I64, y: I64) -> I64:
    """`x` divided by `y`, without the fraction. A `y` of 0, or -2^63 by -1, traps, with no error of
    Python."""

def i64_div_u(x: I64, y: I64) -> I64:
    """The same for numbers without a sign. A `y` of 0 traps."""

def i64_rem_s(x: I64, y: I64) -> I64:
    """The rest of `i64_div_s`, with the sign of `x`. A `y` of 0 traps, and -2^63 by -1 gives 0."""

def i64_rem_u(x: I64, y: I64) -> I64:
    """The rest of `i64_div_u`. A `y` of 0 traps."""

def i64_clz(x: I64) -> I64:
    """The number of the high bits of `x` that are 0, 64 for 0."""

def i64_i32(x: I64) -> I32:
    """The low 32 bits of `x`."""

def u32_i64(x: I32) -> I64:
    """`x`, a number without a sign, as an `I64`."""

def i64_float(x: I64) -> float:
    """The `float` nearest to `x`, a tie to the even."""

def u64_float(x: I64) -> float:
    """The `float` nearest to `x`, a number without a sign, a tie to the even."""

def float_i64(x: float) -> I64:
    """`x` without its fraction. An `x` that is not from -2^63 to below 2^63 traps, with no error of
    Python."""

class I32:
    """An integer of 32 bits, which only the prelude holds. Its operators are the instructions of
    WASM, which wrap around the width."""

    def __and__(self, other: I32, /) -> I32: ...
    def __or__(self, other: I32, /) -> I32: ...
    def __lshift__(self, other: I32, /) -> I32: ...
    def __rshift__(self, other: I32, /) -> I32: ...

def i32(n: int) -> I32:
    """`n` as an `I32`. A literal goes from -2^31 to 2^32 - 1, and one above 2^31 - 1 wraps to a
    negative value."""

def i32_int(x: I32) -> int:
    """`x` as an `int`. A value outside 31 bits stops the program."""

def i32_lt_u(x: I32, y: I32) -> bool:
    """Returns `True` if `x` is below `y` as numbers without a sign, `False` otherwise."""

def hash_of[T](x: T) -> I64:
    """The `hash` of `x`, as CPython gives it with `PYTHONHASHSEED=0`."""

def unset[T]() -> T:
    """A value that no read sees, as the item that `next` of an iterator gives past the last one."""

def widen[T](x: object) -> T:
    """`x` as a value of `T`, the type of the variable that the call assigns, which holds each value
    of the type of `x`."""

def type_name[T](x: T) -> str:
    """The name of the class of `x`, as `type(x).__name__` gives it."""

def traceback_name[T](x: T) -> str:
    """The name of the class of `x` in the last line of a traceback, which has the module of a
    class of a module that the program imports."""

def kind_of[T](x: T) -> int:
    """1 when `x` is a `bool`, 2 when it is another `int`, 3 for a `float`, 4 for a `str` and 0
    for a value of any other type."""

def number_by[T](x: T, methods: int) -> object:
    """The number of `x`, an object of a class of the program, by its `__index__` when `methods` is
    0, by its `__int__` or else its `__index__` when it is 1, and by its `__float__` or else its
    `__index__` when it is 2, and `None` for a value without one. `methods` is a literal."""

def fma(x: float, y: float, z: float) -> float:
    """`x * y + z` with one rounding, as the `fma` of C, which raises nothing."""

def nearest(x: float) -> float:
    """The whole `float` nearest to `x`, a tie to the even one."""

def sqrt(x: float) -> float:
    """The square root of `x`, as `math.sqrt`, which raises `ValueError` below 0."""

def float_log(x: float) -> float:
    """`math.log(x)` of a `float`, which raises `ValueError` for 0 and below."""

def float_log2(x: float) -> float:
    """`math.log2(x)` of a `float`, which raises `ValueError` for 0 and below."""

def float_log10(x: float) -> float:
    """`math.log10(x)` of a `float`, which raises `ValueError` for 0 and below."""

def as_bool[T](x: T) -> bool:
    """`x`, which `kind_of` found to be a `bool`."""

def as_int[T](x: T) -> int:
    """`x`, which `kind_of` found to be an `int`."""

def as_float[T](x: T) -> float:
    """`x`, which `kind_of` found to be a `float`."""

def as_str[T](x: T) -> str:
    """`x`, which `kind_of` found to be a `str`."""

def arg_str(x: object) -> str:
    """The `str` of `x`, an argument of an exception or the tuple of the arguments. The program
    gets the `str` of any value only when it creates an exception with an argument that is not a
    `str` or with more than one argument, or assigns to `args` of an exception."""

def exact[T](x: T, other: object) -> T | None:
    """`other` as a value of the type of `x`, an object, when the class of `other` is exactly the
    class of `x`, and `None` otherwise. `x` has no effect."""

def new_member[T](like: T, name: str | None, value: object) -> T:
    """A new pseudo-member of the flag of `like`, a member, with `name` and `value`, an `int` of the
    program."""

def class_id(x: object) -> int:
    """The id of the class of `x`, an object, and -1 for a value that is no object, which no class
    has."""

def identity(x: object) -> int:
    """The identity of `x`, an object, a number from 1 that `x` takes the first time the program
    asks for it."""

def is_int_member(x: object) -> bool:
    """Returns `True` if `x` is a member of an `IntEnum` or of an `IntFlag`, `False` otherwise."""

def plain(s: str) -> str:
    """`s`, or a copy of `s` when it is a member of a `StrEnum`, whose identity is the member."""

def member_repr(s: str) -> str | None:
    """The `repr` of the member of a `StrEnum` that `s` is, and `None` for another `str`."""

def in_repr[T](x: T) -> bool:
    """Returns `True` if the `repr` of `x`, an object, runs, `False` otherwise."""

def during_repr[T](x: T, text: str) -> str:
    """`text`, which the program evaluates with `x`, an object, among the objects whose `repr`
    runs."""

def same[T](a: T, b: T) -> bool:
    """Returns `True` if `a` and `b` are the same object, `False` otherwise. A value of a type
    without a reference, as an `int`, is never the same object. Neither argument has an effect."""

def builder_new(length: int) -> StrBuilder:
    """A builder of `length` code points, each of them 0."""

def builder_done(builder: StrBuilder) -> str:
    """The `str` of the builder, which nothing writes from here on."""

def args_bytes() -> int:
    """Writes the UTF-8 bytes of the arguments of the program, its path first, at the start of the
    free memory, and gives their number. A 0 ends each argument."""

def read_stdin_bytes() -> int:
    """Writes the bytes of the standard input up to its end at the start of the free memory, and
    gives their number. A read that fails raises the `OSError` of its error."""

def memory_byte(offset: int) -> int:
    """The byte at `offset` from the start of the free memory. It reads the bytes of `args_bytes`
    or `read_stdin_bytes` before any other use of the free memory, such as the hash of a `str` or
    the parse of a `float`."""

def code_point(s: str, index: int) -> int:
    """The code point of `s` at `index`, which is not negative and is below `len(s)`."""

def is_printable(code_point: int) -> bool:
    """Returns `True` if `str.isprintable` accepts the code point, `False` otherwise."""

def write_err(text: str) -> None:
    """Writes `text` to the standard error, and flushes it when `text` has a `\\n` or a `\\r`."""

def write[T](x: T) -> None:
    """Writes `x` to the standard output as `str` gives it, as one call of `write` of the file."""

def flush() -> None:
    """Flushes the standard output."""

def captured_output() -> str:
    """What the last example of a docstring wrote to the standard output."""

def captured_exception() -> str:
    """The last line of the traceback of the exception that ended the last example of a
    docstring, with its line feed. An example that raised nothing gives an empty `str`."""

def upper_at(code_point: int, index: int) -> int:
    """The code point at `index` of `str.upper` of the code point, or -1 past its end."""

def lower_at(code_point: int, index: int) -> int:
    """The code point at `index` of `str.lower` of the code point, or -1 past its end. A capital
    sigma gives the small sigma that is not the final one."""

def is_cased(code_point: int) -> bool:
    """Returns `True` if the code point has the property `Cased` of Unicode,
    `False` otherwise."""

def is_case_ignorable(code_point: int) -> bool:
    """Returns `True` if the code point has the property `Case_Ignorable` of Unicode,
    `False` otherwise."""

def mul_mod(a: int, b: int, m: int) -> int:
    """`a * b % m` for an `m` that is not 0, without a product outside 31 bits."""

def title_at(code_point: int, index: int) -> int:
    """The code point at `index` of the title case of the code point, or -1 past its end."""

def is_uppercase(code_point: int) -> bool:
    """Returns `True` if the code point has the property `Uppercase` of Unicode,
    `False` otherwise."""

def is_lowercase(code_point: int) -> bool:
    """Returns `True` if the code point has the property `Lowercase` of Unicode,
    `False` otherwise."""

def fold_at(code_point: int, index: int) -> int:
    """The code point at `index` of `str.casefold` of the code point, or -1 past its end."""

def is_alpha(code_point: int) -> bool:
    """Returns `True` if `str.isalpha` accepts the code point, `False` otherwise."""

def is_decimal(code_point: int) -> bool:
    """Returns `True` if `str.isdecimal` accepts the code point, `False` otherwise."""

def is_digit(code_point: int) -> bool:
    """Returns `True` if `str.isdigit` accepts the code point, `False` otherwise."""

def is_numeric(code_point: int) -> bool:
    """Returns `True` if `str.isnumeric` accepts the code point, `False` otherwise."""

def is_xid_start(code_point: int) -> bool:
    """Returns `True` if the code point has the property `XID_Start` of Unicode,
    `False` otherwise."""

def is_xid_continue(code_point: int) -> bool:
    """Returns `True` if the code point has the property `XID_Continue` of Unicode,
    `False` otherwise."""

def stop(text: str) -> NoReturn:
    """Stops the program with the error of spython of `text`, for what CPython does and spython
    cannot. The text is a sentence."""

def stop_unsupported(what: LiteralString) -> NoReturn:
    """Stops the program because spython does not support `what`, a literal with the name of a
    thing, as the text of a refusal has."""

def decimal_value(code_point: int) -> int:
    """The value of the code point as a decimal digit, or -1 when `str.isdecimal` does not accept it."""

def parse_float(text: str) -> float:
    """The `float` of `text`, which is ASCII in the form of a float of Python without underscores."""

class Array[T]:
    """A mutable array of a fixed length, whose items have the default of their type until the
    prelude sets them."""

def array_new[T](length: int) -> Array[T]:
    """A new array of `length` items. The type of the target of the call gives `T`. An `I32` or an
    `I64` of the array is 0 until the code writes it."""

def array_len[T](a: Array[T]) -> int:
    """The number of items of `a`."""

def array_get[T](a: Array[T], index: int) -> T:
    """The item of `a` at `index`, which is not negative and is below `len(a)`. The item has to
    be one that the prelude set."""

def array_set[T](a: Array[T], index: int, x: T) -> None:
    """Sets the item of `a` at `index`, which is not negative and is below `len(a)`, to `x`."""

def array_copy[T](
    dst: Array[T], at: int, src: Array[T], start: int, count: int
) -> None:
    """Copies `count` items of `src`, from `start`, to `dst`, from `at`, as if through a buffer, so
    the two ranges may overlap. Both ranges are in range."""

def array_clear[T](a: Array[T], start: int, count: int) -> None:
    """Sets `count` items of `a`, from `start`, to the default of their type, so the items that
    were there may go. The range is in range."""

def float_digits(x: float, mode: int, n: int) -> str:
    """The digits of `|x|`, a finite `float`, as `_Py_dg_dtoa` of CPython gives them, with no zero
    at either end, then `e` and the place of the point, so `314e1` is 3.14 and zero is `0e1`. Mode 0
    gives the shortest digits that read back as `x`, mode 2 gives `n` significant digits, at least
    1, and mode 3 gives the digits up to the `n`-th after the point, for an `n` that is not
    negative. A value that rounds to nothing in mode 3 gives no digits and the place `-n`."""

class Op:
    """An operator, as `+` or `<`. A function with a parameter of `Op` has a copy for each operator
    that a call passes, and the copy knows the operator."""

def special[T, U](x: T, op: Op, y: U) -> object:
    """`x.__add__(y)` for `+`, with the method of `op` of the class of `x`, or `NotImplemented`
    when the class has no such method."""

def reflected[T, U](x: T, op: Op, y: U) -> object:
    """`x.__radd__(y)` for `+`, with the reflected method of `op` of the class of `x`, or
    `NotImplemented` when the class has no such method."""

def inplace[T, U](x: T, op: Op, y: U) -> object:
    """`x.__iadd__(y)` for `+`, with the method of the augmented assignment of `op` of the class of
    `x`, or `NotImplemented` when the class has no such method."""

def reflected_first[T, U](x: T, op: Op, y: U) -> bool:
    """Returns `True` if the class of `y` descends from the class of `x` and has a reflected
    method of `op` of its own, which CPython calls before the method of `x`, `False` otherwise."""

def object_eq[T, U](x: T, op: Op, y: U) -> bool:
    """`x == y`, or `x != y` for `!=`, without a method that gives a value, as the identity of two
    objects, the fields of two objects of a dataclass or the values of two builtin values."""

def same_class[T, U](x: T, y: U) -> bool:
    """Returns `True` if `x` and `y` are objects of the same class, `False` otherwise."""

def op_symbol(op: Op) -> str:
    """The symbol of `op` in the message of its `TypeError`, as `+`."""

def inplace_symbol(op: Op) -> str:
    """The symbol of the augmented assignment of `op` in the message of its `TypeError`, as
    `+=`."""
