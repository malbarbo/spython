//! Names that CPython 3.13 knows, as python3.13 lists them.

/// The globals that the main module of CPython has before its code runs,
/// in order.
#[rustfmt::skip]
pub const MODULE_GLOBALS: &[&str] = &[
    "__name__", "__doc__", "__package__", "__loader__", "__spec__", "__annotations__",
    "__builtins__", "__file__", "__cached__",
];

/// The globals that an imported module of CPython has before its code runs,
/// in order. Only a package has `__path__`, and a module with an annotation
/// in its code has `__annotations__` after them.
#[rustfmt::skip]
pub const IMPORTED_GLOBALS: &[&str] = &[
    "__name__", "__doc__", "__package__", "__loader__", "__spec__", "__path__", "__file__",
    "__cached__", "__builtins__",
];

/// The builtins of CPython 3.13 with the `site` module, in order.
#[rustfmt::skip]
pub const BUILTINS: &[&str] = &[
    "__name__", "__doc__", "__package__", "__loader__", "__spec__", "__build_class__",
    "__import__", "abs", "all", "any", "ascii", "bin", "breakpoint", "callable", "chr", "compile",
    "delattr", "dir", "divmod", "eval", "exec", "format", "getattr", "globals", "hasattr", "hash",
    "hex", "id", "input", "isinstance", "issubclass", "iter", "aiter", "len", "locals", "max",
    "min", "next", "anext", "oct", "ord", "pow", "print", "repr", "round", "setattr", "sorted",
    "sum", "vars", "None", "Ellipsis", "NotImplemented", "False", "True", "bool", "memoryview",
    "bytearray", "bytes", "classmethod", "complex", "dict", "enumerate", "filter", "float",
    "frozenset", "property", "int", "list", "map", "object", "range", "reversed", "set", "slice",
    "staticmethod", "str", "super", "tuple", "type", "zip", "__debug__", "BaseException",
    "BaseExceptionGroup", "Exception", "GeneratorExit", "KeyboardInterrupt", "SystemExit",
    "ArithmeticError", "AssertionError", "AttributeError", "BufferError", "EOFError",
    "ImportError", "LookupError", "MemoryError", "NameError", "OSError", "ReferenceError",
    "RuntimeError", "StopAsyncIteration", "StopIteration", "SyntaxError", "SystemError",
    "TypeError", "ValueError", "Warning", "FloatingPointError", "OverflowError",
    "ZeroDivisionError", "BytesWarning", "DeprecationWarning", "EncodingWarning", "FutureWarning",
    "ImportWarning", "PendingDeprecationWarning", "ResourceWarning", "RuntimeWarning",
    "SyntaxWarning", "UnicodeWarning", "UserWarning", "BlockingIOError", "ChildProcessError",
    "ConnectionError", "FileExistsError", "FileNotFoundError", "InterruptedError",
    "IsADirectoryError", "NotADirectoryError", "PermissionError", "ProcessLookupError",
    "TimeoutError", "IndentationError", "_IncompleteInputError", "IndexError", "KeyError",
    "ModuleNotFoundError", "NotImplementedError", "PythonFinalizationError", "RecursionError",
    "UnboundLocalError", "UnicodeError", "BrokenPipeError", "ConnectionAbortedError",
    "ConnectionRefusedError", "ConnectionResetError", "TabError", "UnicodeDecodeError",
    "UnicodeEncodeError", "UnicodeTranslateError", "ExceptionGroup", "EnvironmentError", "IOError",
    "open", "quit", "exit", "copyright", "credits", "license", "help",
];

/// The attributes of an `int`, sorted for a binary search.
#[rustfmt::skip]
pub const INT_ATTRIBUTES: &[&str] = &[
    "__abs__", "__add__", "__and__", "__bool__", "__ceil__", "__class__", "__delattr__", "__dir__",
    "__divmod__", "__doc__", "__eq__", "__float__", "__floor__", "__floordiv__", "__format__",
    "__ge__", "__getattribute__", "__getnewargs__", "__getstate__", "__gt__", "__hash__",
    "__index__", "__init__", "__init_subclass__", "__int__", "__invert__", "__le__", "__lshift__",
    "__lt__", "__mod__", "__mul__", "__ne__", "__neg__", "__new__", "__or__", "__pos__", "__pow__",
    "__radd__", "__rand__", "__rdivmod__", "__reduce__", "__reduce_ex__", "__repr__",
    "__rfloordiv__", "__rlshift__", "__rmod__", "__rmul__", "__ror__", "__round__", "__rpow__",
    "__rrshift__", "__rshift__", "__rsub__", "__rtruediv__", "__rxor__", "__setattr__",
    "__sizeof__", "__str__", "__sub__", "__subclasshook__", "__truediv__", "__trunc__", "__xor__",
    "as_integer_ratio", "bit_count", "bit_length", "conjugate", "denominator", "from_bytes",
    "imag", "is_integer", "numerator", "real", "to_bytes",
];

/// The attributes of a `float`, sorted for a binary search.
#[rustfmt::skip]
pub const FLOAT_ATTRIBUTES: &[&str] = &[
    "__abs__", "__add__", "__bool__", "__ceil__", "__class__", "__delattr__", "__dir__",
    "__divmod__", "__doc__", "__eq__", "__float__", "__floor__", "__floordiv__", "__format__",
    "__ge__", "__getattribute__", "__getformat__", "__getnewargs__", "__getstate__", "__gt__",
    "__hash__", "__init__", "__init_subclass__", "__int__", "__le__", "__lt__", "__mod__",
    "__mul__", "__ne__", "__neg__", "__new__", "__pos__", "__pow__", "__radd__", "__rdivmod__",
    "__reduce__", "__reduce_ex__", "__repr__", "__rfloordiv__", "__rmod__", "__rmul__", "__round__",
    "__rpow__", "__rsub__", "__rtruediv__", "__setattr__", "__sizeof__", "__str__", "__sub__",
    "__subclasshook__", "__truediv__", "__trunc__", "as_integer_ratio", "conjugate", "fromhex",
    "hex", "imag", "is_integer", "real",
];

/// The attributes of a `bool`, which adds none to the ones of an `int`.
pub const BOOL_ATTRIBUTES: &[&str] = INT_ATTRIBUTES;

/// The attributes of a `str`, sorted for a binary search.
#[rustfmt::skip]
pub const STR_ATTRIBUTES: &[&str] = &[
    "__add__", "__class__", "__contains__", "__delattr__", "__dir__", "__doc__", "__eq__",
    "__format__", "__ge__", "__getattribute__", "__getitem__", "__getnewargs__", "__getstate__",
    "__gt__", "__hash__", "__init__", "__init_subclass__", "__iter__", "__le__", "__len__",
    "__lt__", "__mod__", "__mul__", "__ne__", "__new__", "__reduce__", "__reduce_ex__", "__repr__",
    "__rmod__", "__rmul__", "__setattr__", "__sizeof__", "__str__", "__subclasshook__",
    "capitalize", "casefold", "center", "count", "encode", "endswith", "expandtabs", "find",
    "format", "format_map", "index", "isalnum", "isalpha", "isascii", "isdecimal", "isdigit",
    "isidentifier", "islower", "isnumeric", "isprintable", "isspace", "istitle", "isupper", "join",
    "ljust", "lower", "lstrip", "maketrans", "partition", "removeprefix", "removesuffix",
    "replace", "rfind", "rindex", "rjust", "rpartition", "rsplit", "rstrip", "split", "splitlines",
    "startswith", "strip", "swapcase", "title", "translate", "upper", "zfill",
];

/// The attributes of a list, sorted for a binary search.
#[rustfmt::skip]
pub const LIST_ATTRIBUTES: &[&str] = &[
    "__add__", "__class__", "__class_getitem__", "__contains__", "__delattr__", "__delitem__",
    "__dir__", "__doc__", "__eq__", "__format__", "__ge__", "__getattribute__", "__getitem__",
    "__getstate__", "__gt__", "__hash__", "__iadd__", "__imul__", "__init__", "__init_subclass__",
    "__iter__", "__le__", "__len__", "__lt__", "__mul__", "__ne__", "__new__", "__reduce__",
    "__reduce_ex__", "__repr__", "__reversed__", "__rmul__", "__setattr__", "__setitem__",
    "__sizeof__", "__str__", "__subclasshook__", "append", "clear", "copy", "count", "extend",
    "index", "insert", "pop", "remove", "reverse", "sort",
];

/// The attributes of a `dict`, sorted for a binary search.
#[rustfmt::skip]
pub const DICT_ATTRIBUTES: &[&str] = &[
    "__class__", "__class_getitem__", "__contains__", "__delattr__", "__delitem__", "__dir__",
    "__doc__", "__eq__", "__format__", "__ge__", "__getattribute__", "__getitem__", "__getstate__",
    "__gt__", "__hash__", "__init__", "__init_subclass__", "__ior__", "__iter__", "__le__",
    "__len__", "__lt__", "__ne__", "__new__", "__or__", "__reduce__", "__reduce_ex__", "__repr__",
    "__reversed__", "__ror__", "__setattr__", "__setitem__", "__sizeof__", "__str__",
    "__subclasshook__", "clear", "copy", "fromkeys", "get", "items", "keys", "pop", "popitem",
    "setdefault", "update", "values",
];

/// The attributes of a `set`, sorted for a binary search.
#[rustfmt::skip]
pub const SET_ATTRIBUTES: &[&str] = &[
    "__and__", "__class__", "__class_getitem__", "__contains__", "__delattr__", "__dir__",
    "__doc__", "__eq__", "__format__", "__ge__", "__getattribute__", "__getstate__", "__gt__",
    "__hash__", "__iand__", "__init__", "__init_subclass__", "__ior__", "__isub__", "__iter__",
    "__ixor__", "__le__", "__len__", "__lt__", "__ne__", "__new__", "__or__", "__rand__",
    "__reduce__", "__reduce_ex__", "__repr__", "__ror__", "__rsub__", "__rxor__", "__setattr__",
    "__sizeof__", "__str__", "__sub__", "__subclasshook__", "__xor__", "add", "clear", "copy",
    "difference", "difference_update", "discard", "intersection", "intersection_update",
    "isdisjoint", "issubset", "issuperset", "pop", "remove", "symmetric_difference",
    "symmetric_difference_update", "union", "update",
];

/// The attributes of a `frozenset`, sorted for a binary search.
#[rustfmt::skip]
pub const FROZENSET_ATTRIBUTES: &[&str] = &[
    "__and__", "__class__", "__class_getitem__", "__contains__", "__delattr__", "__dir__",
    "__doc__", "__eq__", "__format__", "__ge__", "__getattribute__", "__getstate__", "__gt__",
    "__hash__", "__init__", "__init_subclass__", "__iter__", "__le__", "__len__", "__lt__",
    "__ne__", "__new__", "__or__", "__rand__", "__reduce__", "__reduce_ex__", "__repr__", "__ror__",
    "__rsub__", "__rxor__", "__setattr__", "__sizeof__", "__str__", "__sub__", "__subclasshook__",
    "__xor__", "copy", "difference", "intersection", "isdisjoint", "issubset", "issuperset",
    "symmetric_difference", "union",
];

/// The attributes of a tuple, sorted for a binary search.
#[rustfmt::skip]
pub const TUPLE_ATTRIBUTES: &[&str] = &[
    "__add__", "__class__", "__class_getitem__", "__contains__", "__delattr__", "__dir__",
    "__doc__", "__eq__", "__format__", "__ge__", "__getattribute__", "__getitem__",
    "__getnewargs__", "__getstate__", "__gt__", "__hash__", "__init__", "__init_subclass__",
    "__iter__", "__le__", "__len__", "__lt__", "__mul__", "__ne__", "__new__", "__reduce__",
    "__reduce_ex__", "__repr__", "__rmul__", "__setattr__", "__sizeof__", "__str__",
    "__subclasshook__", "count", "index",
];

/// The attributes of a `range`, sorted for a binary search.
#[rustfmt::skip]
pub const RANGE_ATTRIBUTES: &[&str] = &[
    "__bool__", "__class__", "__contains__", "__delattr__", "__dir__", "__doc__", "__eq__",
    "__format__", "__ge__", "__getattribute__", "__getitem__", "__getstate__", "__gt__", "__hash__",
    "__init__", "__init_subclass__", "__iter__", "__le__", "__len__", "__lt__", "__ne__", "__new__",
    "__reduce__", "__reduce_ex__", "__repr__", "__reversed__", "__setattr__", "__sizeof__",
    "__str__", "__subclasshook__", "count", "index", "start", "step", "stop",
];

/// The attributes of the view of the keys of a `dict`, sorted for a binary
/// search.
#[rustfmt::skip]
pub const DICT_KEYS_ATTRIBUTES: &[&str] = &[
    "__and__", "__class__", "__contains__", "__delattr__", "__dir__", "__doc__", "__eq__",
    "__format__", "__ge__", "__getattribute__", "__getstate__", "__gt__", "__hash__", "__init__",
    "__init_subclass__", "__iter__", "__le__", "__len__", "__lt__", "__ne__", "__new__", "__or__",
    "__rand__", "__reduce__", "__reduce_ex__", "__repr__", "__reversed__", "__ror__", "__rsub__",
    "__rxor__", "__setattr__", "__sizeof__", "__str__", "__sub__", "__subclasshook__", "__xor__",
    "isdisjoint", "mapping",
];

/// The attributes of the view of the values of a `dict`, sorted for a
/// binary search.
#[rustfmt::skip]
pub const DICT_VALUES_ATTRIBUTES: &[&str] = &[
    "__class__", "__delattr__", "__dir__", "__doc__", "__eq__", "__format__", "__ge__",
    "__getattribute__", "__getstate__", "__gt__", "__hash__", "__init__", "__init_subclass__",
    "__iter__", "__le__", "__len__", "__lt__", "__ne__", "__new__", "__reduce__", "__reduce_ex__",
    "__repr__", "__reversed__", "__setattr__", "__sizeof__", "__str__", "__subclasshook__",
    "mapping",
];

/// The attributes of the view of the items of a `dict`, sorted for a
/// binary search.
#[rustfmt::skip]
pub const DICT_ITEMS_ATTRIBUTES: &[&str] = &[
    "__and__", "__class__", "__contains__", "__delattr__", "__dir__", "__doc__", "__eq__",
    "__format__", "__ge__", "__getattribute__", "__getstate__", "__gt__", "__hash__", "__init__",
    "__init_subclass__", "__iter__", "__le__", "__len__", "__lt__", "__ne__", "__new__", "__or__",
    "__rand__", "__reduce__", "__reduce_ex__", "__repr__", "__reversed__", "__ror__", "__rsub__",
    "__rxor__", "__setattr__", "__sizeof__", "__str__", "__sub__", "__subclasshook__", "__xor__",
    "isdisjoint", "mapping",
];

/// The attributes of a class object, of `type` or of `EnumType`, sorted for
/// a binary search.
#[rustfmt::skip]
pub const TYPE_ATTRIBUTES: &[&str] = &[
    "__abstractmethods__", "__annotations__", "__base__", "__bases__", "__basicsize__", "__bool__",
    "__call__", "__class__", "__contains__", "__delattr__", "__dict__", "__dictoffset__", "__dir__",
    "__doc__", "__eq__", "__firstlineno__", "__flags__", "__format__", "__ge__", "__getattribute__",
    "__getitem__", "__getstate__", "__gt__", "__hash__", "__init__", "__init_subclass__",
    "__instancecheck__", "__itemsize__", "__iter__", "__le__", "__len__", "__lt__", "__members__",
    "__module__", "__mro__", "__name__", "__ne__", "__new__", "__or__", "__prepare__",
    "__qualname__", "__reduce__", "__reduce_ex__", "__repr__", "__reversed__", "__ror__",
    "__setattr__", "__sizeof__", "__static_attributes__", "__str__", "__subclasscheck__",
    "__subclasses__", "__subclasshook__", "__text_signature__", "__type_params__",
    "__weakrefoffset__", "_add_member_", "_check_for_existing_members_", "_convert_", "_create_",
    "_find_data_repr_", "_find_data_type_", "_find_new_", "_get_mixins_", "mro",
];

/// The attributes of an iterator of the builtins, of any of its types,
/// sorted for a binary search.
#[rustfmt::skip]
pub const ITERATOR_ATTRIBUTES: &[&str] = &[
    "__class__", "__class_getitem__", "__delattr__", "__dir__", "__doc__", "__eq__", "__format__",
    "__ge__", "__getattribute__", "__getstate__", "__gt__", "__hash__", "__init__",
    "__init_subclass__", "__iter__", "__le__", "__length_hint__", "__lt__", "__ne__", "__new__",
    "__next__", "__reduce__", "__reduce_ex__", "__repr__", "__setattr__", "__setstate__",
    "__sizeof__", "__str__", "__subclasshook__",
];

/// The attributes of a generator, sorted for a binary search.
#[rustfmt::skip]
pub const GENERATOR_ATTRIBUTES: &[&str] = &[
    "__class__", "__class_getitem__", "__del__", "__delattr__", "__dir__", "__doc__", "__eq__",
    "__format__", "__ge__", "__getattribute__", "__getstate__", "__gt__", "__hash__", "__init__",
    "__init_subclass__", "__iter__", "__le__", "__lt__", "__name__", "__ne__", "__new__",
    "__next__", "__qualname__", "__reduce__", "__reduce_ex__", "__repr__", "__setattr__",
    "__sizeof__", "__str__", "__subclasshook__", "close", "gi_code", "gi_frame", "gi_running",
    "gi_suspended", "gi_yieldfrom", "send", "throw",
];

/// The attributes of an exception of the builtins, of any of its types,
/// sorted for a binary search.
#[rustfmt::skip]
pub const EXCEPTION_ATTRIBUTES: &[&str] = &[
    "__cause__", "__class__", "__class_getitem__", "__context__", "__delattr__", "__dict__",
    "__dir__", "__doc__", "__eq__", "__format__", "__ge__", "__getattribute__", "__getstate__",
    "__gt__", "__hash__", "__init__", "__init_subclass__", "__le__", "__lt__", "__module__",
    "__ne__", "__new__", "__reduce__", "__reduce_ex__", "__repr__", "__setattr__", "__setstate__",
    "__sizeof__", "__str__", "__subclasshook__", "__suppress_context__", "__traceback__",
    "__weakref__", "add_note", "args", "characters_written", "code", "derive", "encoding", "end",
    "end_lineno", "end_offset", "errno", "exceptions", "filename", "filename2", "lineno", "message",
    "msg", "name", "name_from", "obj", "object", "offset", "path", "print_file_and_line", "reason",
    "split", "start", "strerror", "subgroup", "text", "value", "with_traceback",
];

/// The attributes that the class `name` of the exceptions adds to those of
/// its base, or of an object for `BaseException`. An `OSError` of one
/// argument has no `characters_written`.
pub fn exception_attributes(name: &str) -> &'static [&'static str] {
    match name {
        "BaseException" => &[
            "__cause__",
            "__context__",
            "__setstate__",
            "__suppress_context__",
            "__traceback__",
            "add_note",
            "args",
            "with_traceback",
        ],
        "AttributeError" => &["name", "obj"],
        "ImportError" => &["msg", "name", "name_from", "path"],
        "NameError" => &["name"],
        "OSError" => &["errno", "filename", "filename2", "strerror"],
        "StopIteration" => &["value"],
        "SystemExit" => &["code"],
        "UnicodeDecodeError" => &["encoding", "end", "object", "reason", "start"],
        _ => &[],
    }
}

/// The attributes of a function, sorted for a binary search.
#[rustfmt::skip]
pub const FUNCTION_ATTRIBUTES: &[&str] = &[
    "__annotations__", "__builtins__", "__call__", "__class__", "__closure__", "__code__",
    "__defaults__", "__delattr__", "__dict__", "__dir__", "__doc__", "__eq__", "__format__",
    "__ge__", "__get__", "__getattribute__", "__getstate__", "__globals__", "__gt__", "__hash__",
    "__init__", "__init_subclass__", "__kwdefaults__", "__le__", "__lt__", "__module__",
    "__name__", "__ne__", "__new__", "__qualname__", "__reduce__", "__reduce_ex__", "__repr__",
    "__setattr__", "__sizeof__", "__str__", "__subclasshook__", "__type_params__",
];

/// The attributes of an object of a class without a base, besides its
/// fields, its methods and `__annotations__`, sorted for a binary search.
#[rustfmt::skip]
pub const OBJECT_ATTRIBUTES: &[&str] = &[
    "__class__", "__delattr__", "__dict__", "__dir__", "__doc__", "__eq__", "__firstlineno__",
    "__format__", "__ge__", "__getattribute__", "__getstate__", "__gt__", "__hash__", "__init__",
    "__init_subclass__", "__le__", "__lt__", "__module__", "__ne__", "__new__", "__reduce__",
    "__reduce_ex__", "__repr__", "__setattr__", "__sizeof__", "__static_attributes__", "__str__",
    "__subclasshook__", "__weakref__",
];

/// The attributes of a member of an `Enum` besides those of an object and
/// besides `name` and `value`, sorted for a binary search.
#[rustfmt::skip]
pub const ENUM_ATTRIBUTES: &[&str] = &[
    "__copy__", "__deepcopy__", "__objclass__", "__signature__", "_add_alias_",
    "_add_value_alias_", "_generate_next_value_", "_hashable_values_", "_member_map_",
    "_member_names_", "_member_type_", "_missing_", "_name_", "_new_member_", "_sort_order_",
    "_unhashable_values_", "_unhashable_values_map_", "_use_args_", "_value2member_map_",
    "_value_", "_value_repr_",
];

/// The attributes of an object of a `NamedTuple` besides those of an
/// object, sorted for a binary search. The object has no `__dict__` and no
/// `__weakref__`.
#[rustfmt::skip]
pub const NAMED_TUPLE_ATTRIBUTES: &[&str] = &[
    "__add__", "__annotations__", "__class_getitem__", "__contains__", "__getitem__",
    "__getnewargs__", "__iter__", "__len__", "__match_args__", "__mul__", "__orig_bases__",
    "__replace__", "__rmul__", "__slots__", "_asdict", "_field_defaults", "_fields", "_make",
    "_replace", "count", "index",
];

/// The attributes that the decorator `dataclass` adds to an object, sorted
/// for a binary search.
pub const DATACLASS_ATTRIBUTES: &[&str] = &[
    "__dataclass_fields__",
    "__dataclass_params__",
    "__match_args__",
    "__replace__",
];

/// The modules of the standard library of CPython 3.13, sorted for a
/// binary search.
#[rustfmt::skip]
pub const STDLIB_MODULES: &[&str] = &[
    "__future__", "_abc", "_aix_support", "_android_support", "_apple_support", "_ast", "_asyncio",
    "_bisect", "_blake2", "_bz2", "_codecs", "_codecs_cn", "_codecs_hk", "_codecs_iso2022",
    "_codecs_jp", "_codecs_kr", "_codecs_tw", "_collections", "_collections_abc", "_colorize",
    "_compat_pickle", "_compression", "_contextvars", "_csv", "_ctypes", "_curses",
    "_curses_panel", "_datetime", "_dbm", "_decimal", "_elementtree", "_frozen_importlib",
    "_frozen_importlib_external", "_functools", "_gdbm", "_hashlib", "_heapq", "_imp",
    "_interpchannels", "_interpqueues", "_interpreters", "_io", "_ios_support", "_json", "_locale",
    "_lsprof", "_lzma", "_markupbase", "_md5", "_multibytecodec", "_multiprocessing", "_opcode",
    "_opcode_metadata", "_operator", "_osx_support", "_overlapped", "_pickle", "_posixshmem",
    "_posixsubprocess", "_py_abc", "_pydatetime", "_pydecimal", "_pyio", "_pylong", "_pyrepl",
    "_queue", "_random", "_scproxy", "_sha1", "_sha2", "_sha3", "_signal", "_sitebuiltins",
    "_socket", "_sqlite3", "_sre", "_ssl", "_stat", "_statistics", "_string", "_strptime",
    "_struct", "_suggestions", "_symtable", "_sysconfig", "_thread", "_threading_local",
    "_tkinter", "_tokenize", "_tracemalloc", "_typing", "_uuid", "_warnings", "_weakref",
    "_weakrefset", "_winapi", "_wmi", "_zoneinfo", "abc", "antigravity", "argparse", "array",
    "ast", "asyncio", "atexit", "base64", "bdb", "binascii", "bisect", "builtins", "bz2",
    "cProfile", "calendar", "cmath", "cmd", "code", "codecs", "codeop", "collections", "colorsys",
    "compileall", "concurrent", "configparser", "contextlib", "contextvars", "copy", "copyreg",
    "csv", "ctypes", "curses", "dataclasses", "datetime", "dbm", "decimal", "difflib", "dis",
    "doctest", "email", "encodings", "ensurepip", "enum", "errno", "faulthandler", "fcntl",
    "filecmp", "fileinput", "fnmatch", "fractions", "ftplib", "functools", "gc", "genericpath",
    "getopt", "getpass", "gettext", "glob", "graphlib", "grp", "gzip", "hashlib", "heapq", "hmac",
    "html", "http", "idlelib", "imaplib", "importlib", "inspect", "io", "ipaddress", "itertools",
    "json", "keyword", "linecache", "locale", "logging", "lzma", "mailbox", "marshal", "math",
    "mimetypes", "mmap", "modulefinder", "msvcrt", "multiprocessing", "netrc", "nt", "ntpath",
    "nturl2path", "numbers", "opcode", "operator", "optparse", "os", "pathlib", "pdb", "pickle",
    "pickletools", "pkgutil", "platform", "plistlib", "poplib", "posix", "posixpath", "pprint",
    "profile", "pstats", "pty", "pwd", "py_compile", "pyclbr", "pydoc", "pydoc_data", "pyexpat",
    "queue", "quopri", "random", "re", "readline", "reprlib", "resource", "rlcompleter", "runpy",
    "sched", "secrets", "select", "selectors", "shelve", "shlex", "shutil", "signal", "site",
    "smtplib", "socket", "socketserver", "sqlite3", "sre_compile", "sre_constants", "sre_parse",
    "ssl", "stat", "statistics", "string", "stringprep", "struct", "subprocess", "symtable", "sys",
    "sysconfig", "syslog", "tabnanny", "tarfile", "tempfile", "termios", "textwrap", "this",
    "threading", "time", "timeit", "tkinter", "token", "tokenize", "tomllib", "trace", "traceback",
    "tracemalloc", "tty", "turtle", "turtledemo", "types", "typing", "unicodedata", "unittest",
    "urllib", "uuid", "venv", "warnings", "wave", "weakref", "webbrowser", "winreg", "winsound",
    "wsgiref", "xml", "xmlrpc", "zipapp", "zipfile", "zipimport", "zlib", "zoneinfo",
];

/// The modules that CPython has before it looks at the directory of the
/// program, or that `traceback`, `dataclasses`, `enum` and `typing` import,
/// sorted for a binary search. Some are builtin only in some installations.
#[rustfmt::skip]
pub const LOADED_MODULES: &[&str] = &[
    "__future__", "__hello__", "__hello_alias__", "__hello_only__", "__main__", "__phello__",
    "__phello_alias__", "_abc", "_ast", "_bisect", "_blake2", "_codecs", "_collections",
    "_collections_abc", "_colorize", "_csv", "_datetime", "_elementtree", "_frozen_importlib",
    "_frozen_importlib_external", "_functools", "_heapq", "_imp", "_io", "_json", "_locale", "_md5",
    "_opcode", "_opcode_metadata", "_operator", "_pickle", "_posixsubprocess", "_random", "_sha1",
    "_sha2", "_sha3", "_signal", "_sitebuiltins", "_socket", "_sre", "_stat", "_statistics",
    "_string", "_struct", "_suggestions", "_symtable", "_sysconfig", "_thread", "_tokenize",
    "_tracemalloc", "_typing", "_warnings", "_weakref", "_weakrefset", "abc", "array", "ast",
    "atexit", "binascii", "builtins", "cmath", "codecs", "collections", "contextlib", "copy",
    "copyreg", "dataclasses", "dis", "encodings", "enum", "errno", "faulthandler", "fcntl",
    "functools", "gc", "genericpath", "grp", "importlib", "inspect", "io", "itertools", "keyword",
    "linecache", "marshal", "math", "ntpath", "opcode", "operator", "os", "posix", "posixpath",
    "pwd", "pyexpat", "re", "reprlib", "runpy", "select", "site", "sitecustomize", "stat", "sys",
    "syslog", "textwrap", "time", "token", "tokenize", "traceback", "types", "typing",
    "unicodedata", "usercustomize", "warnings", "weakref", "zipimport", "zlib",
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cpython::run_python;

    /// Writes a line with a name and the names of its list, for each list of
    /// this file that CPython gives. An object of `Plain` has the attributes of
    /// every object, which the lists of the last three lines leave out.
    const LISTS: &str = r#"
import builtins, dataclasses, enum, os, subprocess, sys, tempfile, typing

def function(): pass
def generator(): yield

class Plain: pass
class Color(enum.Enum):
    RED = 1
class Named(typing.NamedTuple): pass
@dataclasses.dataclass
class Data: pass

def show(name, names):
    print(name, *names)

def show_attributes(name, *values):
    show(name, sorted({n for value in values for n in dir(value)}))

def show_added(name, names):
    show(name, sorted(set(names) - set(dir(Plain()))))

d = {}
views = [d.keys(), d.values(), d.items()]
sequences = [[], (), range(0), d, *views]
iterators = [iter(v) for v in ["", "\u0100", set(), *sequences]]
iterators += [reversed(v) for v in ["", *sequences]]
iterators += [iter(function, 0), map(function, []), filter(function, []), zip(), enumerate([])]
errors = [c for c in vars(builtins).values() if isinstance(c, type) and issubclass(c, BaseException)]

with tempfile.TemporaryDirectory() as path:
    os.mkdir(os.path.join(path, "package"))
    main = os.path.join(path, "main.py")
    with open(main, "w") as file:
        file.write("print('MODULE_GLOBALS', *globals())\nimport package\n")
    with open(os.path.join(path, "package", "__init__.py"), "w") as file:
        file.write("print('IMPORTED_GLOBALS', *globals())\n")
    subprocess.run([sys.executable, main], check=True)
show("BUILTINS", vars(builtins))
show("STDLIB_MODULES", sorted(sys.stdlib_module_names))
show_attributes("INT", 0)
show_attributes("FLOAT", 0.0)
show_attributes("BOOL", True)
show_attributes("STR", "")
show_attributes("LIST", [])
show_attributes("DICT", d)
show_attributes("SET", set())
show_attributes("FROZENSET", frozenset())
show_attributes("TUPLE", ())
show_attributes("RANGE", range(0))
show_attributes("DICT_KEYS", d.keys())
show_attributes("DICT_VALUES", d.values())
show_attributes("DICT_ITEMS", d.items())
show("TYPE", sorted({*dir(type), *dir(enum.EnumType)}))
show_attributes("ITERATOR", *iterators)
show_attributes("GENERATOR", generator())
show_attributes("EXCEPTION", *errors)
show_attributes("FUNCTION", function)
show_attributes("OBJECT", Plain())
member = {n for c in Color.__mro__ for n in vars(c)} | set(vars(Color.RED))
show_added("ENUM", member - {"RED", "name", "value"})
show_added("NAMED_TUPLE", dir(Named()))
show_added("DATACLASS", dir(Data()))
"#;

    #[test]
    fn each_list_has_the_names_of_cpython() {
        // The order of `LISTS`. The lists of attributes are sorted there, so
        // they are sorted here too.
        let ours = [
            ("MODULE_GLOBALS", MODULE_GLOBALS),
            ("IMPORTED_GLOBALS", IMPORTED_GLOBALS),
            ("BUILTINS", BUILTINS),
            ("STDLIB_MODULES", STDLIB_MODULES),
            ("INT", INT_ATTRIBUTES),
            ("FLOAT", FLOAT_ATTRIBUTES),
            ("BOOL", BOOL_ATTRIBUTES),
            ("STR", STR_ATTRIBUTES),
            ("LIST", LIST_ATTRIBUTES),
            ("DICT", DICT_ATTRIBUTES),
            ("SET", SET_ATTRIBUTES),
            ("FROZENSET", FROZENSET_ATTRIBUTES),
            ("TUPLE", TUPLE_ATTRIBUTES),
            ("RANGE", RANGE_ATTRIBUTES),
            ("DICT_KEYS", DICT_KEYS_ATTRIBUTES),
            ("DICT_VALUES", DICT_VALUES_ATTRIBUTES),
            ("DICT_ITEMS", DICT_ITEMS_ATTRIBUTES),
            ("TYPE", TYPE_ATTRIBUTES),
            ("ITERATOR", ITERATOR_ATTRIBUTES),
            ("GENERATOR", GENERATOR_ATTRIBUTES),
            ("EXCEPTION", EXCEPTION_ATTRIBUTES),
            ("FUNCTION", FUNCTION_ATTRIBUTES),
            ("OBJECT", OBJECT_ATTRIBUTES),
            ("ENUM", ENUM_ATTRIBUTES),
            ("NAMED_TUPLE", NAMED_TUPLE_ATTRIBUTES),
            ("DATACLASS", DATACLASS_ATTRIBUTES),
        ];
        let theirs = run_python(["-c", LISTS]);
        assert_eq!(theirs.lines().count(), ours.len());
        for ((name, ours), theirs) in ours.into_iter().zip(theirs.lines()) {
            assert_eq!(format!("{name} {}", ours.join(" ")), theirs);
        }
    }

    // The modules that CPython loads change with how it starts.
    #[test]
    fn the_loaded_modules_are_sorted() {
        assert!(LOADED_MODULES.is_sorted());
    }
}
