"""The module `sys`: the arguments of the program, the read of `sys.stdin`, and the writes of
`sys.stdout` and `sys.stderr`."""

from __spython_prelude__.intrinsics import (
    I32,
    Array,
    arg_bytes,
    arg_count,
    array_get,
    array_len,
    builder_done,
    builder_new,
    i32_int,
    read_stdin_bytes,
    write,
    write_err_line,
)


def decode(data: Array[I32]) -> str:
    """The text of `data`, bytes of UTF-8, as `bytes.decode` gives it."""
    n = array_len(data)
    count = 0
    for i in range(n):
        if i32_int(array_get(data, i)) & 0xC0 != 0x80:
            count += 1
    text = builder_new(count)
    at = 0
    i = 0
    while i < n:
        c = i32_int(array_get(data, i))
        size = 1
        if c >= 0xF0:
            c, size = c & 0x07, 4
        elif c >= 0xE0:
            c, size = c & 0x0F, 3
        elif c >= 0x80:
            c, size = c & 0x1F, 2
        for k in range(i + 1, i + size):
            c = c << 6 | i32_int(array_get(data, k)) & 0x3F
        text[at] = c
        at += 1
        i += size
    return builder_done(text)


def arguments() -> list[str]:
    """The arguments of the program, its path first."""
    args: list[str] = []
    for i in range(arg_count()):
        data: Array[I32] = arg_bytes(i)
        args.append(decode(data))
    return args


def read_stdin() -> str:
    """`sys.stdin.read()`, which reads up to the end of the input. The text keeps each `\\r\\n`,
    as the standard input of CPython on Linux."""
    data: Array[I32] = read_stdin_bytes()
    return decode(data)


def write_stdout(s: str) -> int:
    """`sys.stdout.write(s)`, which shares the buffer of `print`."""
    write(s)
    return len(s)


def write_stderr(s: str) -> int:
    """`sys.stderr.write(s)`, with the line buffering of `sys.stderr`."""
    write_err_line(s)
    return len(s)


argv = arguments()
