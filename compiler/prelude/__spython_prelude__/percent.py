"""The `%` of `str`, as `PyUnicode_Format` of `Objects/unicodeobject.c` reads a template and
writes each argument with it. The arguments come one at a time and in order. `need` reads the
template up to the next place that takes one, and `give` writes the argument there. A character
of the template is its code point here."""

# The checker of spython takes `Callable` from `typing` alone.
from typing import Callable, NoReturn

from __spython_prelude__.big import (
    BigInt,
    Integer,
    add,
    bit_count,
    int_of_float,
    stop_big,
)
from __spython_prelude__.builtins import ascii_of, in_base
from __spython_prelude__.dict import Dict
from __spython_prelude__.format import (
    above,
    count_value,
    no_memory,
    short,
)
from __spython_prelude__.int import is_ascii_digit
from __spython_prelude__.intrinsics import (
    array_get,
    as_bool,
    as_float,
    as_int,
    as_str,
    code_point,
    hash_of,
    kind_of,
    number_by,
    type_name,
)
from __spython_prelude__.list import List
from __spython_prelude__.range import Range
from __spython_prelude__.sizes import c_int, fits, size
from __spython_prelude__.str import chr_of, upper
from __spython_prelude__.tuple import Tuple

# What a place of the template wants, as `need` of `Percent` gives it: the end of the template wants
# nothing, a `*` wants a width or a precision, a conversion wants its value, and `%(key)` wants the
# value of the key, which `keyed` takes.
_END = 0
_WIDTH = 1
_PRECISION = 2
_VALUE = 3
_KEY = 4


class Percent:
    """A template that `%` reads, with what it wrote so far and the conversion that it reads."""

    text: str
    # The position of the next code point of the template, and how many code points the template
    # has from there, which goes below 0 past its end, as `fmtpos` and `fmtcnt` of CPython.
    pos: int
    count: int
    parts: list[str]
    # As `arglen` and `argidx` of CPython. A single argument has the length -1 and starts at -2.
    arglen: int
    argidx: int
    # Returns `True` if the argument takes `%(key)s`, as a `dict` does, `False` otherwise.
    mapping: bool
    key: str
    # What the last `need` asked for, from where the next one goes on.
    wanted: int
    ch: int
    ljust: bool
    sign: bool
    blank: bool
    alternate: bool
    zero: bool
    # -1 when the conversion has none, and the largest `int` for a width that does not fit, which
    # `wide` marks.
    width: int
    wide: bool
    precision: int
    # How far the precision is past an `int`: 0 when it fits, 1 above it, and 2 above the precision
    # that `_PyUnicode_FormatLong` takes.
    precision_excess: int

    def __init__(self, text: str, arglen: int, mapping: bool) -> None:
        self.text = text
        self.pos = 0
        self.count = len(text)
        parts: list[str] = []
        self.parts = parts
        self.arglen = arglen
        self.argidx = 0
        if arglen < 0:
            self.argidx = -2
        self.mapping = mapping
        self.key = ""
        self.wanted = _END
        self.ch = 0
        self.ljust = False
        self.sign = False
        self.blank = False
        self.alternate = False
        self.zero = False
        self.width = -1
        self.wide = False
        self.precision = -1
        self.precision_excess = 0

    def read(self) -> int:
        """The code point at `pos`, or 0 at the end, as CPython reads the end of a `str`."""
        if self.pos < len(self.text):
            return code_point(self.text, self.pos)
        return 0

    def need(self) -> int:
        """Reads the template up to the next place that takes an argument, takes the argument and
        gives what the place wants, one of `_END` to `_KEY`."""
        self.wanted = self.next_place()
        return self.wanted

    def next_place(self) -> int:
        """Reads the template from the place of `wanted` up to the next one, for `need`."""
        if self.wanted == _KEY:
            return self.flags()
        if self.wanted == _WIDTH:
            self.next_ch()
            return self.precision_part()
        if self.wanted == _PRECISION:
            self.next_ch()
            return self.conversion()
        while True:
            self.count -= 1
            if self.count < 0:
                return _END
            if self.read() != 37:  # %
                start = self.pos
                self.pos += 1
                while self.count >= 0 and self.read() != 37:
                    self.pos += 1
                    self.count -= 1
                if self.count < 0:
                    self.pos -= 1
                self.parts.append(self.text[start : self.pos])
                continue
            self.pos += 1
            self.ch = self.read()
            if self.ch == 37:
                self.pos += 1
                self.count -= 1
                self.parts.append("%")
                continue
            self.ljust = False
            self.sign = False
            self.blank = False
            self.alternate = False
            self.zero = False
            self.width = -1
            self.wide = False
            self.precision = -1
            self.precision_excess = 0
            if self.ch == 40:  # (
                return self.key_part()
            return self.flags()

    def key_part(self) -> int:
        """Reads the key of `%(key)`, between balanced parentheses."""
        if not self.mapping:
            raise TypeError("format requires a mapping")
        self.pos += 1
        self.count -= 1
        start = self.pos
        depth = 1
        while depth > 0:
            self.count -= 1
            if self.count < 0:
                break
            self.ch = self.read()
            if self.ch == 41:  # )
                depth -= 1
            elif self.ch == 40:  # (
                depth += 1
            self.pos += 1
        if self.count < 0 or depth > 0:
            raise ValueError("incomplete format key")
        self.key = self.text[start : self.pos - 1]
        return _KEY

    def keyed(self) -> None:
        """Takes the value of the key as the single argument of the conversions from here on."""
        self.arglen = -1
        self.argidx = -2

    def next_ch(self) -> int:
        """Reads the next code point, when the template has one, and gives `ch`. The checker
        keeps a test of `ch` past a call of a method, so a caller tests what this gives."""
        self.count -= 1
        if self.count >= 0:
            self.ch = self.read()
            self.pos += 1
        return self.ch

    def flags(self) -> int:
        """Reads the flags and the width."""
        while True:
            self.count -= 1
            if self.count < 0:
                break
            self.ch = self.read()
            self.pos += 1
            if self.ch == 45:  # -
                self.ljust = True
            elif self.ch == 43:  # +
                self.sign = True
            elif self.ch == 32:  # space
                self.blank = True
            elif self.ch == 35:  # #
                self.alternate = True
            elif self.ch == 48:  # 0
                self.zero = True
            else:
                break
        if self.ch == 42:  # *
            self.next_arg()
            return _WIDTH
        if is_ascii_digit(self.ch):
            digits = self.digits()
            if above(digits, 0, len(digits), "9223372036854775807"):
                raise ValueError("width too big")
            self.width = number_of(digits)
            self.wide = self.width < 0
            if self.wide:
                self.width = 1073741823
        return self.precision_part()

    def digits(self) -> str:
        """Reads the digits from the one before `pos`, and gives them without zeros in front."""
        start = self.pos - 1
        while True:
            self.count -= 1
            if self.count < 0:
                break
            self.ch = self.read()
            self.pos += 1
            if not is_ascii_digit(self.ch):
                break
        end = self.pos
        if self.count >= 0:
            end -= 1
        while start < end and code_point(self.text, start) == 48:  # 0
            start += 1
        return self.text[start:end]

    def precision_part(self) -> int:
        """Reads the precision and the length modifier."""
        if self.ch == 46:  # .
            self.precision = 0
            ch = self.next_ch()
            if ch == 42:  # *
                self.next_arg()
                return _PRECISION
            if is_ascii_digit(ch):
                digits = self.digits()
                if above(digits, 0, len(digits), "2147483647"):
                    raise ValueError("precision too big")
                self.precision = number_of(digits)
                if self.precision < 0:
                    self.precision = 1073741823
                    self.precision_excess = 1
                    if above(digits, 0, len(digits), "2147483644"):
                        self.precision_excess = 2
        return self.conversion()

    def conversion(self) -> int:
        """Reads the length modifier and takes the value of the conversion."""
        # h, l and L
        if self.count >= 0 and (self.ch == 104 or self.ch == 108 or self.ch == 76):
            self.next_ch()
        if self.count < 0:
            raise ValueError("incomplete format")
        self.next_arg()
        c = self.ch
        if not (is_text(c) or is_int(c) or is_index(c) or is_float(c) or c == 99):
            shown = "?"
            if 31 <= c <= 126:
                shown = chr_of(c)
            raise ValueError(
                "unsupported format character '"
                + shown
                + "' (0x"
                + in_base(c, 4, 0)
                + ") at index "
                + str(self.pos - 1)
            )
        return _VALUE

    def next_arg(self) -> None:
        """Takes the next argument, as `unicode_format_getnextarg` does."""
        if self.argidx < self.arglen:
            self.argidx += 1
            return
        raise TypeError("not enough arguments for format string")

    def star(self, n: int) -> None:
        """Takes `n` as the width or the precision of `*`."""
        if self.wanted == _WIDTH:
            self.star_width(n)
        else:
            self.star_precision(n)

    def star_width(self, n: Integer) -> None:
        """Takes `n` as the width of `*`. A width that does not fit in 31 bits is `wide`."""
        width = size(n)
        if width < 0:
            self.ljust = True
            width = -max(width, -1073741823)
        self.wide = isinstance(n, BigInt) or n == -1073741824
        if isinstance(n, BigInt) and bit_count(n.digits) > 63:
            # The opposite of -2^63 is -2^63 itself in C, which pads nothing.
            width = 0
        self.width = width

    def star_precision(self, n: Integer) -> None:
        """Takes `n` as the precision of `*`."""
        self.precision = max(c_int(n), 0)
        if isinstance(n, BigInt) and not n.negative:
            self.precision_excess = 1
            most = add(n, 3)
            if isinstance(most, BigInt) and not fits(most, 31):
                self.precision_excess = 2

    def end(self) -> str:
        """The `str` that the template gives, once the arguments run out."""
        self.need()
        if self.argidx < self.arglen and not self.mapping:
            raise TypeError("not all arguments converted during string formatting")
        return "".join(self.parts)

    def write(self, s: str, number: bool) -> None:
        """Writes `s`, the text of the argument, with the flags, the width and the precision, as
        `unicode_format_arg_output` does. A `number` takes a sign and zeros in front."""
        fill = " "
        if number and self.zero:
            fill = "0"
        n = len(s)
        c = self.ch
        if (
            (self.width == -1 or self.width <= n)
            and (self.precision == -1 or self.precision >= n)
            and not self.sign
            and not self.blank
        ):
            self.parts.append(s)
            return
        if is_text(c) and self.precision >= 0 and n > self.precision:
            n = self.precision
        start = 0
        sign = ""
        if number:
            first = code_point(s, 0)
            if first == 45 or first == 43:  # - and +
                sign = chr_of(first)
                n -= 1
                start = 1
            elif self.sign:
                sign = "+"
            elif self.blank:
                sign = " "
            else:
                number = False
        width = max(self.width, n)
        if width > n and self.wide:
            no_memory()
        out = ""
        prefixed = self.alternate and is_index(c)
        if number:
            if fill != " ":
                out = sign
            if width > n:
                width -= 1
        if prefixed:
            if fill != " ":
                out = out + "0" + chr_of(c)
                start += 2
            width = max(width - 2, 0)
            n -= 2
        if width > n and not self.ljust:
            out = out + fill * (width - n)
            width = n
        if fill == " ":
            if number:
                out = out + sign
            if prefixed:
                out = out + "0" + chr_of(c)
                start += 2
        out = out + s[start : start + n]
        if width > n:
            out = out + " " * (width - n)
        self.parts.append(out)


def is_text(c: int) -> bool:
    # s, r and a
    return c == 115 or c == 114 or c == 97


def is_int(c: int) -> bool:
    # i, d and u
    return c == 105 or c == 100 or c == 117


def is_index(c: int) -> bool:
    # o, x and X
    return c == 111 or c == 120 or c == 88


def is_float(c: int) -> bool:
    # e, E, f, F, g and G
    return c == 101 or c == 69 or c == 102 or c == 70 or c == 103 or c == 71


def number_of(digits: str) -> int:
    """The number of the ASCII `digits`, or -1 above the largest `int`."""
    if above(digits, 0, len(digits), "1073741823"):
        return -1
    return count_value(digits, 0, len(digits), 0)


def give[T](p: Percent, x: T) -> None:
    """Writes `x` where the last `need` of `p` asked for an argument."""
    kind = kind_of(x)
    if p.wanted == _WIDTH and isinstance(x, BigInt):
        p.star_width(x)
    elif p.wanted == _PRECISION and isinstance(x, BigInt):
        p.star_precision(x)
    elif p.wanted == _VALUE and p.ch == 99 and isinstance(x, BigInt):  # c
        char_error()
    elif kind == 1:  # bool
        give_bool(p, as_bool(x))
    elif kind == 2 and p.wanted == _VALUE and (p.ch == 114 or p.ch == 97):  # r, a
        # The `repr` of a member of an `IntEnum` is not the one of its `int`.
        give_repr(p, repr(x), p.ch)
    elif kind == 2:  # int
        give_int(p, as_int(x))
    elif kind == 3:  # float
        give_float(p, as_float(x))
    elif kind == 4:  # str
        give_str(p, as_str(x))
    elif p.wanted == _VALUE and not is_text(p.ch):
        give_number(p, x)
    else:
        c = text_of_other(p, type_name(x))
        if c == 115:  # s
            p.write(str(x), False)
        else:
            give_repr(p, repr(x), c)


def give_number[T](p: Percent, x: T) -> None:
    """Writes the number of `x`, which is no number, for a conversion of a number. CPython takes a
    `TypeError` of `__int__` or of `__index__` for a value that has none."""
    c = p.ch
    n: object = None
    if is_float(c):
        n = number_by(x, 2)
    else:
        try:
            if is_int(c):
                n = number_by(x, 1)
            else:
                n = number_by(x, 0)
        except TypeError:
            pass
    kind = kind_of(n)
    if kind == 1:  # bool
        give_bool(p, as_bool(n))
    elif kind == 2:  # int
        give_int(p, as_int(n))
    elif kind == 3:  # float
        give_float(p, as_float(n))
    else:
        wrong_type(c, type_name(x))


def give_repr(p: Percent, text: str, c: int) -> None:
    """Writes `text`, a `repr`, for the conversion `c`, which is `r` or `a`."""
    if c == 97:  # a
        text = ascii_of(text)
    p.write(text, False)


def give_int(p: Percent, n: int) -> None:
    if p.wanted != _VALUE:
        p.star(n)
        return
    c = p.ch
    if is_text(c):
        p.write(str(n), False)
    elif is_float(c):
        p.write(float_text(p, float(n)), True)
    elif c == 99:  # c
        if n < 0 or n > 0x10FFFF:
            char_error()
        p.write(chr_of(n), False)
    else:
        p.write(int_text(p, n), True)


def char_error() -> NoReturn:
    raise OverflowError("%c arg not in range(0x110000)")


def give_bool(p: Percent, b: bool) -> None:
    n = 0
    if b:
        n = 1
    if p.wanted == _VALUE and is_text(p.ch):
        p.write(str(b), False)
    else:
        give_int(p, n)


def give_float(p: Percent, x: float) -> None:
    if p.wanted != _VALUE:
        raise TypeError("* wants int")
    c = p.ch
    if is_text(c):
        p.write(repr(x), False)
    elif is_float(c):
        p.write(float_text(p, x), True)
    elif is_int(c):
        n = int_of_float(x)
        if isinstance(n, BigInt):
            stop_big()
        p.write(int_text(p, n), True)
    else:
        wrong_type(c, "float")


def give_str(p: Percent, s: str) -> None:
    if p.wanted != _VALUE:
        raise TypeError("* wants int")
    c = p.ch
    if c == 115:  # s
        p.write(s, False)
    elif c == 114:  # r
        p.write(repr(s), False)
    elif c == 97:  # a
        p.write(ascii_of(repr(s)), False)
    elif c == 99 and len(s) == 1:  # c
        p.write(s, False)
    else:
        wrong_type(c, type_name(s))


def text_of_other(p: Percent, name: str) -> int:
    """The conversion of a value of the type `name`, which is not a number nor a `str`: `s`, `r`
    or `a`, the ones that take any value. Another one raises."""
    if p.wanted != _VALUE:
        raise TypeError("* wants int")
    if not is_text(p.ch):
        wrong_type(p.ch, name)
    return p.ch


def wrong_type(c: int, name: str) -> NoReturn:
    """Raises the `TypeError` of the conversion `c` of a value of the type `name`."""
    if c == 99:  # c
        raise TypeError("%c requires int or char")
    if is_float(c):
        raise TypeError("must be real number, not " + name)
    what = "a real number"
    if is_index(c):
        what = "an integer"
    raise TypeError("%" + chr_of(c) + " format: " + what + " is required, not " + name)


def int_text(p: Percent, n: int) -> str:
    """`n` as `_PyUnicode_FormatLong` writes it, with zeros in front up to the precision."""
    if p.precision_excess == 2:
        raise OverflowError("precision too large")
    c = p.ch
    digits = ""
    prefix = ""
    if c == 111:  # o
        digits = in_base(n, 3, 0)
        prefix = "0o"
    elif c == 120 or c == 88:  # x and X
        digits = in_base(n, 4, 0)
        prefix = "0x"
    else:
        digits = str(n)
    sign = ""
    if n < 0:
        sign = "-"
        digits = digits[1:]
    if not p.alternate:
        prefix = ""
    if p.precision > len(digits):
        if p.precision_excess != 0:
            no_memory()
        digits = "0" * (p.precision - len(digits)) + digits
    text = sign + prefix + digits
    if c == 88:  # X
        return upper(text)
    return text


def float_text(p: Percent, x: float) -> str:
    """`x` as `formatfloat` writes it."""
    c = p.ch
    precision = p.precision
    if precision < 0:
        precision = 6
    # A precision that does not fit gives zeros past what an `int` holds, except for `g`, which
    # drops them.
    if p.precision_excess != 0 and (p.alternate or (c != 103 and c != 71)):
        no_memory()
    return short(x, c, precision, p.alternate, False, False)


def percent_one[T](text: str, x: T, mapping: bool, refusal: str) -> str:
    """`text % x` for an `x` that is not a tuple. An `x` that takes a key, when `mapping` is
    `True`, raises the `TypeError` of `refusal` at a key, as a `list` does."""
    p = Percent(text, -1, mapping)
    if feed(p, x) == _KEY:
        raise TypeError(refusal)
    return p.end()


def percent_tuple[T](text: str, xs: Tuple[T]) -> str:
    """`text % xs` for a tuple of variable length."""
    p = Percent(text, len(xs), False)
    while p.need() != _END:
        give(p, array_get(xs.items, p.argidx - 1))
    return p.end()


def percent_list[T](text: str, xs: List[T]) -> str:
    """`text % xs` for a `list`, which takes a key, as any value with `__getitem__` does, and
    raises at it."""
    return percent_one(
        text, xs, True, "list indices must be integers or slices, not str"
    )


def percent_keyed[T, V](text: str, x: T, get: Callable[[str], V]) -> str:
    """`text % x` for an `x` of the program with `__getitem__`, which `get` calls with the key of
    each `%(key)`."""
    p = Percent(text, -1, True)
    need = feed(p, x)
    while need == _KEY:
        value = get(p.key)
        p.keyed()
        need = feed(p, value)
    return p.end()


def percent_range(text: str, r: Range) -> str:
    """`text % r` for a `range`, which takes a key, as a `list` does."""
    return percent_one(
        text, r, True, "range indices must be integers or slices, not str"
    )


def percent_dict[K, V](text: str, d: Dict[K, V]) -> str:
    """`text % d`, where `%(key)` writes the value of the key."""

    def value(key: str) -> V:
        ix = d.find_object(key, hash_of(key))
        if ix < 0:
            raise KeyError(key)
        return array_get(d.value_array, ix)

    return percent_keyed(text, d, value)


def start(text: str, arglen: int) -> Percent:
    """The template `text`, with a tuple of `arglen` arguments."""
    return Percent(text, arglen, False)


def step[T](p: Percent, x: T) -> None:
    """Gives `x`, the next item of a tuple, to the template of `p`, which may not need it."""
    if p.need() != _END:
        give(p, x)


def feed[T](p: Percent, x: T) -> int:
    """Gives `x`, the single argument, to each place of the template up to its end or to the next
    key, and gives `_END` or `_KEY`, as `need` does."""
    while True:
        need = p.need()
        if need == _END or need == _KEY:
            return need
        give(p, x)


def finish(p: Percent) -> str:
    """The `str` of the template of `p`, after the last item of a tuple."""
    return p.end()


def step_none(p: Percent) -> None:
    """`step` of `None`, which a type variable does not take."""
    if p.need() != _END:
        text_of_other(p, "NoneType")
        p.write("None", False)


def percent_none(text: str) -> str:
    """`text % None`."""
    p = Percent(text, -1, False)
    while p.need() != _END:
        text_of_other(p, "NoneType")
        p.write("None", False)
    return p.end()
