"""The module `sys`: the arguments of the program, the read of `sys.stdin`, and the writes of
`sys.stdout` and `sys.stderr`."""

from __spython_prelude__.exceptions import UnicodeDecodeError
from __spython_prelude__.intrinsics import (
    I32,
    Array,
    args_bytes,
    array_get,
    array_len,
    array_new,
    array_set,
    builder_done,
    builder_new,
    i32,
    i32_int,
    memory_byte,
    read_stdin_bytes,
    write,
    write_err,
)
from __spython_prelude__.str import escape_letter, hex_byte


class Bytes:
    """The `bytes` in the `args` of a `UnicodeDecodeError`, which a program sees only through the
    `repr` of the exception. The compiler has no `bytes`."""

    data: Array[I32]

    def __init__(self, data: Array[I32]) -> None:
        self.data = data

    def __repr__(self) -> str:
        """`PyBytes_Repr` of CPython, which takes `"` as the quote only when the bytes have a `'`
        and no `"`."""
        n = array_len(self.data)
        single = False
        double = False
        for i in range(n):
            b = i32_int(array_get(self.data, i))
            single = single or b == 39
            double = double or b == 34
        quote = 34 if single and not double else 39
        parts = ["b", chr(quote)]
        for i in range(n):
            b = i32_int(array_get(self.data, i))
            if b == quote or b == 92:
                parts.append("\\" + chr(b))
            elif b == 9 or b == 10 or b == 13:
                parts.append("\\" + chr(escape_letter(b)))
            elif b < 32 or b >= 127:
                parts.append("\\x" + hex_byte(b))
            else:
                parts.append(chr(b))
        parts.append(chr(quote))
        return "".join(parts)


def decode(first: int, n: int) -> str:
    """The text of the bytes of the free memory from `first` to `n`, bytes of UTF-8, as
    `bytes.decode` gives it. An invalid sequence raises `UnicodeDecodeError` at its longest valid start, as the
    decoder of CPython does. A traceback shows this function as the `decode` of `codecs.py`, so the
    `raise` is in its body."""
    count = 0
    i = first
    while i < n:
        c = memory_byte(i)
        # The size of the sequence, and the range of its second byte.
        size, low, high = 1, 0x80, 0xBF
        if 0xC2 <= c <= 0xDF:
            size = 2
        elif 0xE0 <= c <= 0xEF:
            size = 3
            if c == 0xE0:
                low = 0xA0
            elif c == 0xED:
                high = 0x9F
        elif 0xF0 <= c <= 0xF4:
            size = 4
            if c == 0xF0:
                low = 0x90
            elif c == 0xF4:
                high = 0x8F
        elif c >= 0x80:
            raise decode_error(first, n, i, i + 1, "invalid start byte")  # ty: ignore[invalid-raise] -- an exception of the prelude
        for k in range(1, size):
            if i + k == n:
                raise decode_error(first, n, i, n, "unexpected end of data")  # ty: ignore[invalid-raise] -- an exception of the prelude
            b = memory_byte(i + k)
            if not low <= b <= high:
                raise decode_error(first, n, i, i + k, "invalid continuation byte")  # ty: ignore[invalid-raise] -- an exception of the prelude
            low, high = 0x80, 0xBF
        count += 1
        i += size
    text = builder_new(count)
    at = 0
    i = first
    while i < n:
        c = memory_byte(i)
        size = 1
        if c >= 0xF0:
            c, size = c & 0x07, 4
        elif c >= 0xE0:
            c, size = c & 0x0F, 3
        elif c >= 0x80:
            c, size = c & 0x1F, 2
        for k in range(i + 1, i + size):
            c = c << 6 | memory_byte(k) & 0x3F
        text[at] = c
        at += 1
        i += size
    return builder_done(text)


def decode_error(
    first: int, n: int, start: int, end: int, reason: str
) -> UnicodeDecodeError:
    """The error of the bytes of the free memory from `start` to `end`, in the bytes from `first`
    to `n` that `decode` reads. It copies the bytes first, before the exception can use the free
    memory."""
    part: Array[I32] = array_new(n - first)
    for i in range(first, n):
        array_set(part, i - first, i32(memory_byte(i)))
    e = UnicodeDecodeError("utf-8", Bytes(part), start - first, end - first, reason)
    e.encoding = "utf-8"
    e.start = start - first
    e.end = end - first
    e.reason = reason
    e.byte = i32_int(array_get(part, start - first))
    return e


def arguments() -> list[str]:
    """The arguments of the program, its path first."""
    args: list[str] = []
    start = 0
    for end in range(args_bytes()):
        if memory_byte(end) == 0:
            args.append(decode(start, end))
            start = end + 1
    return args


def read_stdin() -> str:
    """`sys.stdin.read()`, which reads up to the end of the input. The text keeps each `\\r\\n`,
    as the standard input of CPython on Linux."""
    return decode(0, read_stdin_bytes())


def write_stdout(s: str) -> int:
    """`sys.stdout.write(s)`, which shares the buffer of `print`."""
    write(s)
    return len(s)


def write_stderr(s: str) -> int:
    """`sys.stderr.write(s)`, with the line buffering of `sys.stderr`."""
    write_err(s)
    return len(s)


argv = arguments()
