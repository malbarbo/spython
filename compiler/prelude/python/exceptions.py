"""The builtin exceptions, which follow the classes of CPython 3.13.

The builtins have more classes. An exception group and `KeyboardInterrupt` do not end the
program with the usual traceback, `SyntaxError` and the classes that derive from it write
the place of the error, and the three errors of Unicode take five arguments."""

from __spython_prelude__.format import default_repr
from __spython_prelude__.intrinsics import (
    I32,
    Array,
    arg_str,
    array_get,
    array_len,
    i32_int,
    identity,
    stop,
    traceback_name,
    type_name,
)
from __spython_prelude__.str import escape_letter, hex_digit


class Raisable:
    """The root of every exception, which a program does not see. The compiler fills `args` with
    the positional arguments of the creation of an exception, as `BaseException_new` of CPython
    does, and the creation calls no `__init__` of this class."""

    args: tuple[object, ...]

    def __init__(self, *args: object) -> None:
        self.args = args

    def __str__(self) -> str:
        if len(self.args) == 0:
            return ""
        if len(self.args) == 1:
            return arg_str(self.args[0])
        return arg_str(self.args)

    def __repr__(self) -> str:
        """`BaseException_repr`, which writes the name of the class without its module."""
        name = type_name(self)
        name = name[name.rfind(".") + 1 :]
        if len(self.args) == 1:
            return name + "(" + repr(self.args[0]) + ")"
        return name + repr(self.args)

    def __spython_stops__(self) -> bool:
        """Returns `True` if the exception stops the program when nothing catches it, since
        spython cannot write its traceback, `False` otherwise."""
        return False


class BaseException(Raisable):
    pass


class GeneratorExit(BaseException):
    pass


class SystemExit(BaseException):
    """The exception that ends the program with the exit code of `code`. The compiler calls this
    `__init__` with the tuple of the arguments, as `SystemExit_init` of CPython runs, and it fills
    `args` and `code`."""

    code: object

    def __init__(self, *args: object) -> None:
        self.args = args
        if len(args) == 0:
            self.code = None
        elif len(args) == 1:
            self.code = args[0]
        else:
            self.code = args


class Exception(BaseException):
    pass


class ArithmeticError(Exception):
    pass


class FloatingPointError(ArithmeticError):
    pass


class OverflowError(ArithmeticError):
    pass


class ZeroDivisionError(ArithmeticError):
    pass


class AssertionError(Exception):
    pass


class AttributeError(Exception):
    pass


class BufferError(Exception):
    pass


class EOFError(Exception):
    pass


class ImportError(Exception):
    pass


class ModuleNotFoundError(ImportError):
    pass


class LookupError(Exception):
    pass


class IndexError(LookupError):
    pass


class KeyError(LookupError):
    """The `str` of a `KeyError` with one argument, its key, is the `repr` of the key, as
    `KeyError_str` of CPython gives it."""

    def __str__(self) -> str:
        if len(self.args) == 0:
            return ""
        if len(self.args) == 1:
            return repr(self.args[0])
        return arg_str(self.args)


class MemoryError(Exception):
    pass


class NameError(Exception):
    pass


class UnboundLocalError(NameError):
    pass


class OSError(Exception):
    pass


IOError = OSError
EnvironmentError = OSError


class BlockingIOError(OSError):
    pass


class ChildProcessError(OSError):
    pass


class ConnectionError(OSError):
    pass


class BrokenPipeError(ConnectionError):
    pass


class ConnectionAbortedError(ConnectionError):
    pass


class ConnectionRefusedError(ConnectionError):
    pass


class ConnectionResetError(ConnectionError):
    pass


class FileExistsError(OSError):
    pass


class FileNotFoundError(OSError):
    pass


class InterruptedError(OSError):
    pass


class IsADirectoryError(OSError):
    pass


class NotADirectoryError(OSError):
    pass


class PermissionError(OSError):
    pass


class ProcessLookupError(OSError):
    pass


class TimeoutError(OSError):
    pass


class ReferenceError(Exception):
    pass


class RuntimeError(Exception):
    pass


class NotImplementedError(RuntimeError):
    pass


class PythonFinalizationError(RuntimeError):
    pass


class RecursionError(RuntimeError):
    pass


class StopAsyncIteration(Exception):
    pass


class StopIteration(Exception):
    pass


class SystemError(Exception):
    pass


class TypeError(Exception):
    pass


class ValueError(Exception):
    pass


class UnicodeError(ValueError):
    pass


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


def hex_byte(b: int) -> str:
    """The two hexadecimal digits of the byte `b`, without the format machinery of `:02x`."""
    return chr(hex_digit(b // 16)) + chr(hex_digit(b % 16))


class UnicodeDecodeError(UnicodeError):
    """An error of a decoder, which only the prelude makes. The class has no `object`, the `bytes`
    of CPython, so the compiler refuses to read it, and `args` has a `Bytes` in its place. `byte`
    is the byte at `start`. The prelude sets the fields after it makes the exception."""

    encoding: str
    start: int
    end: int
    reason: str
    byte: int

    def __init__(self, *args: object) -> None:
        """The compiler calls it with the tuple of the arguments."""
        self.args = args
        self.encoding = ""
        self.start = 0
        self.end = 0
        self.reason = ""
        self.byte = 0

    def __str__(self) -> str:
        """`UnicodeDecodeError_str` of CPython. The prelude makes the exception with a `start`
        inside the bytes."""
        if self.end == self.start + 1:
            return (
                f"'{self.encoding}' codec can't decode byte 0x"
                + hex_byte(self.byte)
                + f" in position {self.start}: {self.reason}"
            )
        return (
            f"'{self.encoding}' codec can't decode bytes in position {self.start}-{self.end - 1}: "
            + self.reason
        )


class Warning(Exception):
    pass


class BytesWarning(Warning):
    pass


class DeprecationWarning(Warning):
    pass


class EncodingWarning(Warning):
    pass


class FutureWarning(Warning):
    pass


class ImportWarning(Warning):
    pass


class PendingDeprecationWarning(Warning):
    pass


class ResourceWarning(Warning):
    pass


class RuntimeWarning(Warning):
    pass


class SyntaxWarning(Warning):
    pass


class UnicodeWarning(Warning):
    pass


class UserWarning(Warning):
    pass


class spython(Raisable):
    """The exception of a program that leaves a limit of spython. It descends from no
    `BaseException`, so no `except` catches it."""


class traceback:
    """The traceback of an exception, which a program sees only as the third argument of
    `__exit__`, without its frames."""

    def __init__(self) -> None:
        pass

    def __repr__(self) -> str:
        return default_repr("traceback", identity(self))


def uncaught_line(e: Raisable) -> str:
    """The `last_line` of `e`, which nothing caught. An exception whose traceback has frames that
    the prelude does not keep stops the program."""
    if e.__spython_stops__():
        stop("an exception of the parser of re that nothing caught")
    return last_line(e)


def last_line(e: Raisable) -> str:
    """The last line of the traceback of `e`, which is the name of its class alone when its text
    is empty. A `str` that raises gives the text of `_safe_string` of CPython, and an exception
    of `spython`, which no `except` catches, goes on."""
    name = traceback_name(e)
    try:
        text = str(e)
    except:
        text = "<exception str() failed>"
    if text == "":
        return name
    return name + ": " + text


def exit_code(e: SystemExit) -> tuple[int, str]:
    """The exit code of `e`, which nothing caught, and the text that the program writes to the
    standard error, as `_Py_HandleSystemExit` of CPython gives them. Linux keeps the low 8 bits of
    an `int`, and a `str` that raises leaves the line empty."""
    code = e.code
    if code is None:
        return 0, ""
    if isinstance(code, int):
        return code % 256, ""
    try:
        text = str(code)
    except:
        text = ""
    return 1, text + "\n"
