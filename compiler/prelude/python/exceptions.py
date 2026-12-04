"""The builtin exceptions, which follow the classes of CPython 3.13.

The builtins have more classes. An exception group, `KeyboardInterrupt` and `SystemExit` do not
end the program with the usual traceback, `SyntaxError` and the classes that derive from it write
the place of the error, and the three errors of Unicode take five arguments."""

from __spython_prelude__.format import default_repr
from __spython_prelude__.intrinsics import arg_str, type_name


class Raisable:
    """The root of every exception, which a program does not see. The compiler fills `args` with
    the positional arguments of the creation of an exception, as `BaseException_new` of CPython
    does, and the creation calls no `__init__` of this module."""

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
        name = type_name(self)
        if len(self.args) == 1:
            return name + "(" + repr(self.args[0]) + ")"
        return name + repr(self.args)


class BaseException(Raisable):
    pass


class GeneratorExit(BaseException):
    pass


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
        return default_repr("traceback", id(self) // 16)


def last_line(e: Raisable) -> str:
    """The last line of the traceback of `e`, which is the name of its class alone when its text
    is empty. A `str` that raises gives the text of `_safe_string` of CPython, and an exception
    of `spython`, which no `except` catches, goes on."""
    name = type_name(e)
    try:
        text = str(e)
    except:
        text = "<exception str() failed>"
    if text == "":
        return name
    return name + ": " + text
