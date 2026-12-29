"""The format mini-language of CPython, as `Python/formatter_unicode.c` reads a format and writes
an `int`, a `float` and a `str` with it, for `format`, an f-string and `str.format`. The digits of a
`float` come from `float_digits`, which gives what `_Py_dg_dtoa` gives `format_float_short` in
`Python/pystrtod.c`. A character of a format is its code point here, and 0 stands for none."""

from typing import NoReturn

from __spython_prelude__.big import BigInt, Integer, float_of
from __spython_prelude__.builtins import in_base, integer_in_base
from __spython_prelude__.int import is_ascii_digit
from __spython_prelude__.intrinsics import (
    code_point,
    decimal_value,
    float_digits,
    plain,
    type_name,
)
from __spython_prelude__.sizes import fits
from __spython_prelude__.str import chr_of, upper


class Spec:
    """A format, as `parse_internal_render_format_spec` reads it."""

    fill: int
    align: int
    sign: int
    no_neg_0: bool
    alternate: bool
    # -1 when the format has none.
    width: int
    # The largest `int` for a width that does not fit, which `wide` marks.
    wide: bool
    precision: int
    # 0 when the precision fits in an `int`, 1 when it fits in the `int` of C, and 2 above it.
    long_precision: int
    # The separator of each group of digits, with `group` digits in each, or 0.
    separator: int
    group: int
    kind: int

    def __init__(self) -> None:
        self.fill = 32
        self.align = 0
        self.sign = 0
        self.no_neg_0 = False
        self.alternate = False
        self.width = -1
        self.wide = False
        self.precision = -1
        self.long_precision = 0
        self.separator = 0
        self.group = 0
        self.kind = 0


def parse(text: str, name: str, kind: int, align: int) -> Spec:
    """The format `text` of a value of the type `name`, with the type `kind` and the alignment
    `align` when the format leaves them out."""
    spec = Spec()
    spec.kind = kind
    spec.align = align
    n = len(text)
    i = 0
    fill_given = False
    align_given = False
    if n >= 2 and is_alignment(code_point(text, 1)):
        spec.fill = code_point(text, 0)
        spec.align = code_point(text, 1)
        fill_given = True
        align_given = True
        i = 2
    elif n >= 1 and is_alignment(code_point(text, 0)):
        spec.align = code_point(text, 0)
        align_given = True
        i = 1
    if i < n and is_sign(code_point(text, i)):
        spec.sign = code_point(text, i)
        i += 1
    if i < n and code_point(text, i) == 122:  # z
        spec.no_neg_0 = True
        i += 1
    if i < n and code_point(text, i) == 35:  # #
        spec.alternate = True
        i += 1
    if not fill_given and i < n and code_point(text, i) == 48:  # 0
        spec.fill = 48
        if not align_given and align == 62:  # > becomes =
            spec.align = 61
        i += 1
    end = count_end(text, i)
    if end > i:
        size = count_size(text, i, end)
        spec.width = count_value(text, i, end, size)
        spec.wide = size > 0
        i = end
    comma = False
    if i < n and code_point(text, i) == 44:  # ,
        comma = True
        i += 1
    if i < n and code_point(text, i) == 95:  # _
        if comma:
            raise ValueError("Cannot specify both ',' and '_'.")
        spec.separator = 95
        i += 1
    elif comma:
        spec.separator = 44
    if i < n and code_point(text, i) == 44 and spec.separator == 95:
        raise ValueError("Cannot specify both ',' and '_'.")
    if i < n and code_point(text, i) == 46:  # .
        i += 1
        end = count_end(text, i)
        if end == i:
            raise ValueError("Format specifier missing precision")
        spec.long_precision = count_size(text, i, end)
        spec.precision = count_value(text, i, end, spec.long_precision)
        i = end
    if n - i > 1:
        raise ValueError(
            "Invalid format specifier '" + text + "' for object of type '" + name + "'"
        )
    if n - i == 1:
        spec.kind = code_point(text, i)
    if spec.separator != 0:
        spec.group = 3
        k = spec.kind
        # b, o, x and X take groups of 4 with _.
        if k == 98 or k == 111 or k == 120 or k == 88:
            if spec.separator == 44:
                invalid_separator(spec)
            spec.group = 4
        # d, e, f, g, E, G, %, F and none take groups of 3.
        elif not (
            k == 100
            or k == 101
            or k == 102
            or k == 103
            or k == 69
            or k == 71
            or k == 37
            or k == 70
            or k == 0
        ):
            invalid_separator(spec)
    return spec


def is_alignment(c: int) -> bool:
    # <, >, = and ^
    return c == 60 or c == 62 or c == 61 or c == 94


def is_sign(c: int) -> bool:
    # space, + and -
    return c == 32 or c == 43 or c == 45


def count_end(text: str, i: int) -> int:
    """The end of the decimal digits of `text` from `i`, which may be digits of any script."""
    n = len(text)
    while i < n and decimal_value(code_point(text, i)) >= 0:
        i += 1
    return i


def count_size(text: str, start: int, end: int) -> int:
    """0 when the number of the digits of `text` from `start` to `end` fits in an `int`, 1 when it
    fits in the `int` of C, and 2 when it fits in the `Py_ssize_t` of CPython. A larger one raises
    the `ValueError` of CPython."""
    while start < end and decimal_value(code_point(text, start)) == 0:
        start += 1
    if above(text, start, end, "9223372036854775807"):
        raise ValueError("Too many decimal digits in format string")
    if above(text, start, end, "2147483647"):
        return 2
    if above(text, start, end, "1073741823"):
        return 1
    return 0


def above(text: str, start: int, end: int, limit: str) -> bool:
    """Returns `True` if the digits of `text` from `start` to `end`, with no zero in front, are a
    number above `limit`, `False` otherwise."""
    if end - start != len(limit):
        return end - start > len(limit)
    i = 0
    while start + i < end:
        d = decimal_value(code_point(text, start + i))
        c = code_point(limit, i) - 48
        if d != c:
            return d > c
        i += 1
    return False


def count_value(text: str, start: int, end: int, size: int) -> int:
    """The number of the digits of `text` from `start` to `end`, or the largest `int` for a `size`
    that is not 0."""
    if size != 0:
        return 1073741823
    value = 0
    while start < end:
        value = value * 10 + decimal_value(code_point(text, start))
        start += 1
    return value


def invalid_separator(spec: Spec) -> NoReturn:
    sep = chr_of(spec.separator)
    raise ValueError("Cannot specify '" + sep + "' with " + code_text(spec.kind) + ".")


def unknown(kind: int, name: str) -> NoReturn:
    raise ValueError(
        "Unknown format code " + code_text(kind) + " for object of type '" + name + "'"
    )


def code_text(c: int) -> str:
    """The code point `c` between quotes, as `%c` writes it, or as an escape `\\x` when it is not
    printable ASCII, as CPython writes it."""
    if 32 < c < 128:
        return "'" + chr_of(c) + "'"
    return "'\\x" + in_base(c, 4, 0) + "'"


def format_int(n: Integer, text: str) -> str:
    """`format(n, text)`."""
    return format_int_of(n, text, "int")


def format_int_of(n: Integer, text: str, name: str) -> str:
    """`format(n, text)` for an `int` of the class `name`, as a member of an `IntEnum`."""
    if len(text) == 0:
        return str(n)
    return int_with(n, parse(text, name, 100, 62), name)


def format_bool(b: bool, text: str) -> str:
    """`format(b, text)`, which writes `b` as an `int` with a format that is not empty."""
    if len(text) == 0:
        return str(b)
    n = 0
    if b:
        n = 1
    return int_with(n, parse(text, "bool", 100, 62), "bool")


def int_with(n: Integer, spec: Spec, name: str) -> str:
    """`n` with `spec`, a format of a value of the type `name`."""
    k = spec.kind
    # b, c, d, o, x, X and n
    if k == 98 or k == 99 or k == 100 or k == 111 or k == 120 or k == 88 or k == 110:
        return int_digits(n, spec)
    # e, E, f, F, g, G and %
    if k == 101 or k == 69 or k == 102 or k == 70 or k == 103 or k == 71 or k == 37:
        return float_with(float_of(n), spec)
    unknown(k, name)


def int_digits(n: Integer, spec: Spec) -> str:
    """`n` with `spec`, a format with a type of `int`, as `format_long_internal` writes it."""
    if spec.precision != -1:
        raise ValueError("Precision not allowed in integer format specifier")
    if spec.no_neg_0:
        raise ValueError(
            "Negative zero coercion (z) not allowed in integer format specifier"
        )
    k = spec.kind
    if k == 99:  # c
        if spec.sign != 0:
            raise ValueError("Sign not allowed with integer format specifier 'c'")
        if spec.alternate:
            raise ValueError(
                "Alternate form (#) not allowed with integer format specifier 'c'"
            )
        if isinstance(n, BigInt) and not fits(n, 63):
            raise OverflowError("Python int too large to convert to C long")
        if isinstance(n, BigInt) or n < 0 or n > 0x10FFFF:
            raise OverflowError("%c arg not in range(0x110000)")
        return number(spec, False, "", "", False, chr_of(n))
    bits = 0
    letter = ""
    if k == 98:
        bits = 1
        letter = "b"
    elif k == 111:
        bits = 3
        letter = "o"
    elif k == 120 or k == 88:
        bits = 4
        letter = "x"
    digits = ""
    if bits == 0:
        digits = str(n)
    else:
        digits = integer_in_base(n, bits, 0)
    negative = code_point(digits, 0) == 45
    if negative:
        digits = digits[1:]
    prefix = ""
    if spec.alternate and bits != 0:
        prefix = "0" + letter
    if k == 88:
        digits = upper(digits)
        prefix = upper(prefix)
    return number(spec, negative, prefix, digits, False, "")


def format_float(x: float, text: str) -> str:
    """`format(x, text)`."""
    if len(text) == 0:
        return str(x)
    spec = parse(text, "float", 0, 62)
    k = spec.kind
    # none, e, E, f, F, g, G, n and %
    if (
        k == 0
        or k == 101
        or k == 69
        or k == 102
        or k == 70
        or k == 103
        or k == 71
        or k == 110
        or k == 37
    ):
        return float_with(x, spec)
    unknown(k, "float")


def float_with(x: float, spec: Spec) -> str:
    """`x` with `spec`, a format with a type of `float`, as `format_float_internal` writes it."""
    if spec.long_precision == 2:
        raise ValueError("precision too big")
    precision = spec.precision
    k = spec.kind
    default = 6
    dot_0 = False
    if k == 0:
        # Without a type, the format is `repr`, or `g` with a digit after the point.
        dot_0 = True
        k = 114  # r
        default = 0
    if k == 110:  # n is g
        k = 103
    percent = False
    if k == 37:  # % is f of 100 times x
        k = 102
        x = x * 100.0
        percent = True
    if precision < 0:
        precision = default
    elif k == 114:
        k = 103
    # A precision of an `int` of C that does not fit gives zeros past what an `int` holds, except
    # for `g`, which drops them.
    if spec.long_precision == 1 and (spec.alternate or (k != 103 and k != 71)):
        no_memory()
    text = short(x, k, precision, spec.alternate, spec.no_neg_0, dot_0)
    if percent:
        text = text + "%"
    negative = code_point(text, 0) == 45
    if negative:
        text = text[1:]
    n = len(text)
    i = 0
    while i < n and is_ascii_digit(code_point(text, i)):
        i += 1
    point = i < n and code_point(text, i) == 46
    rest = i
    if point:
        rest += 1
    return number(spec, negative, "", text[:i], point, text[rest:])


def short(
    x: float, k: int, precision: int, alternate: bool, no_neg_0: bool, dot_0: bool
) -> str:
    """`x` as `format_float_short` writes it for the type `k`, with the sign of a negative `x`."""
    # E, F and G write in capitals.
    big = k == 69 or k == 70 or k == 71
    if big:
        k += 32
    if x != x:  # noqa: PLR0124 -- only NaN differs from itself, and math is not imported
        if big:
            return "NAN"
        return "nan"
    negative = x < 0.0 or (x == 0.0 and str(x) == "-0.0")
    if x - x != 0.0:
        sign = ""
        if negative:
            sign = "-"
        if big:
            return sign + "INF"
        return sign + "inf"
    mode = 2
    if k == 101:  # e
        precision += 1
    elif k == 102:  # f
        mode = 3
    elif k == 103:  # g
        if precision == 0:
            precision = 1
    else:
        mode = 0
    found = float_digits(x, mode, precision)
    e = len(found) - 1
    while code_point(found, e) != 101:  # e
        e -= 1
    digits = found[:e]
    point = int(found[e + 1 :])
    count = len(digits)
    if no_neg_0 and negative and (count == 0 or digits == "0"):
        negative = False
    end = count
    exp = False
    if k == 101:
        exp = True
        end = precision
    elif k == 102:
        end = point + precision
    elif k == 103:
        limit = precision
        if dot_0:
            limit = precision - 1
        if point <= -4 or point > limit:
            exp = True
        if alternate:
            end = precision
    elif point <= -4 or point > 16:
        exp = True
    power = 0
    if exp:
        power = point - 1
        point = 1
    start = 0
    if point <= 0:
        start = point - 1
    if not exp and dot_0:
        end = max(end, point + 1)
    else:
        end = max(end, point)
    text = ""
    if negative:
        text = "-"
    if point <= 0:
        text = text + "0" * (point - start) + "." + "0" * -point
    else:
        text = text + "0" * -start
    if 0 < point <= count:
        text = text + digits[:point] + "." + digits[point:]
    else:
        text = text + digits
    if count < point:
        text = text + "0" * (point - count) + "." + "0" * (end - point)
    else:
        text = text + "0" * (end - count)
    if not alternate and code_point(text, len(text) - 1) == 46:
        text = text[:-1]
    if exp:
        text = text + "e"
        if big:
            text = text[:-1] + "E"
        if power < 0:
            text = text + "-"
            power = -power
        else:
            text = text + "+"
        if power < 10:
            text = text + "0"
        text = text + str(power)
    return text


def format_str(s: str, text: str) -> str:
    """`format(s, text)`, as `format_string_internal` writes it."""
    if len(text) == 0:
        # A member of a `StrEnum` is a `str` of its own.
        return plain(s)
    name = type_name(s)
    spec = parse(text, name, 115, 60)
    if spec.kind != 115:  # s
        unknown(spec.kind, name)
    if spec.sign == 32:
        raise ValueError("Space not allowed in string format specifier")
    if spec.sign != 0:
        raise ValueError("Sign not allowed in string format specifier")
    if spec.no_neg_0:
        raise ValueError(
            "Negative zero coercion (z) not allowed in string format specifier"
        )
    if spec.alternate:
        raise ValueError("Alternate form (#) not allowed in string format specifier")
    if spec.align == 61:
        raise ValueError("'=' alignment not allowed in string format specifier")
    if spec.precision >= 0 and len(s) > spec.precision:
        s = s[: spec.precision]
    return padded(spec, s, len(s))


def default_repr(name: str, number: int) -> str:
    """The `repr` of `object` for an object of the type `name` whose identity is `number`. Its
    address is 16 times the identity, so its hexadecimal digits are the ones of the identity and
    a 0, and the text needs no number past 31 bits. The caller takes the identity of an object of
    its class, so only the objects of that class need a field for it."""
    return "<" + name + " object at " + in_base(number, 4, 120) + "0>"


def format_object(name: str, text: str) -> None:
    """Raises the `TypeError` of `object.__format__` for an object of the type `name` and a format
    `text` that is not empty."""
    if len(text) != 0:
        raise TypeError("unsupported format string passed to " + name + ".__format__")


def no_memory() -> None:
    """The error of a `str` with a width or a precision that does not fit in an `int`."""
    raise MemoryError()


def padded(spec: Spec, s: str, n: int) -> str:
    """`s`, of `n` code points, with the fill of `spec` up to its width, as `calc_padding`
    places it."""
    if spec.width <= n:
        return s
    if spec.wide:
        no_memory()
    fill = chr_of(spec.fill)
    total = spec.width - n
    left = 0
    if spec.align == 62:
        left = total
    elif spec.align == 94:
        left = total // 2
    return fill * left + s + fill * (total - left)


def number(
    spec: Spec, negative: bool, prefix: str, digits: str, point: bool, rest: str
) -> str:
    """A number with `spec`, as `calc_number_widths` and `fill_number` write it: the sign, the
    `prefix`, the `digits` that the separator groups, the point when `point` is `True`, and the
    `rest`, which is the digits after the point, or the exponent."""
    sign = ""
    if spec.sign == 43:
        sign = "+"
    elif spec.sign == 32:
        sign = " "
    if negative:
        sign = "-"
    fixed = len(sign) + len(prefix) + len(rest)
    if point:
        fixed += 1
    width = spec.width
    if spec.wide:
        no_memory()
    least = 0
    if spec.fill == 48 and spec.align == 61:
        least = width - fixed
    grouped = ""
    if len(digits) > 0:
        grouped = group(digits, least, spec.group, spec.separator)
    after = rest
    if point:
        after = "." + rest
    padding = width - fixed - len(grouped)
    if padding <= 0:
        return sign + prefix + grouped + after
    fill = chr_of(spec.fill)
    if spec.align == 60:
        return sign + prefix + grouped + after + fill * padding
    if spec.align == 94:
        left = padding // 2
        return fill * left + sign + prefix + grouped + after + fill * (padding - left)
    if spec.align == 61:
        return sign + prefix + fill * padding + grouped + after
    return fill * padding + sign + prefix + grouped + after


def group(digits: str, least: int, size: int, separator: int) -> str:
    """`digits` with zeros in front up to `least` code points, and with `separator` between groups
    of `size` digits from the right, as `_PyUnicode_InsertThousandsGrouping` writes them. A `size`
    of 0 makes one group."""
    remaining = len(digits)
    least = max(least, 0)
    if size == 0:
        width = max(max(remaining, least), 1)
        return "0" * (width - remaining) + digits
    # The groups from the right.
    parts: list[str] = []
    while True:
        width = min(size, max(max(remaining, least), 1))
        chars = min(remaining, width)
        parts.append("0" * (width - chars) + digits[remaining - chars : remaining])
        remaining -= chars
        least -= width
        if remaining <= 0 and least <= 0:
            parts.reverse()
            return chr_of(separator).join(parts)
        least -= 1


def template_error(text: str) -> str:
    """Raises the `ValueError` of a template of `str.format` that CPython does not read."""
    raise ValueError(text)


def missing_index(index: str) -> str:
    """Raises the `IndexError` of a field of `str.format` without its argument."""
    raise IndexError(
        "Replacement index " + index + " out of range for positional args tuple"
    )


def missing_key(name: str) -> str:
    """Raises the `KeyError` of a field of `str.format` without its argument."""
    raise KeyError(name)
