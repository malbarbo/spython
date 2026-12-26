"""The class of a class as a value, which follows `type` in CPython 3.13."""

from __spython_prelude__.dict import Dict
from __spython_prelude__.format import default_repr
from __spython_prelude__.intrinsics import class_id, identity


class Object:
    """What `object()` gives."""

    def __init__(self) -> None:
        pass

    def __repr__(self) -> str:
        return default_repr("object", identity(self))


class Type:
    """A class of the program or a builtin as a value. The objects of a class of the program are
    globals that the compiler makes. `first` is the id of the class and `last` is the id of the
    last class that descends from it, so a class descends from it when its id is between the
    two."""

    __name__: str
    __qualname__: str
    __module__: str
    first: int
    last: int

    def __init__(self, name: str, module: str, first: int, last: int) -> None:
        self.__name__ = name
        self.__qualname__ = name
        self.__module__ = module
        self.first = first
        self.last = last

    def type_name(self) -> str:
        """The name of the class of the builtin, as `type(x).__name__` gives it."""
        return "type"

    def full_name(self) -> str:
        """The name of the class after its module, which a builtin leaves out."""
        if self.__module__ == "builtins":
            return self.__qualname__
        return self.__module__ + "." + self.__qualname__

    def __repr__(self) -> str:
        return "<class '" + self.full_name() + "'>"


class TypedDictType(Type):
    """A `TypedDict` of the program as a value, whose class is `typing._TypedDictMeta`."""

    def type_name(self) -> str:
        return "_TypedDictMeta"


class Builtins:
    """The objects of the builtin classes, by the name that `type_name` gives. The first read of a
    name makes its object, with an id below -1, the id of no class, and apart from the ids of the
    other builtins."""

    by_name: Dict[str, Type]

    def __init__(self) -> None:
        self.by_name = Dict()

    def of(self, name: str) -> Type:
        """The object of the class `name`. A name with a dot, as `re.Pattern`, is the `tp_name` of
        a class of C, which has the module before the dot."""
        found = self.by_name.get(name)
        if found is not None:
            return found
        id = -2 - len(self.by_name)
        module = "builtins"
        short = name
        dot = name.rfind(".")
        if dot >= 0:
            module = name[:dot]
            short = name[dot + 1 :]
        elif name == "EnumType":
            module = "enum"
        elif name == "_TypedDictMeta":
            module = "typing"
        made = Type(short, module, id, id)
        self.by_name[name] = made
        return made


def is_instance(x: object, c: Type) -> bool:
    """`isinstance(x, c)` for a class of the program, whose descendants have the ids from
    `c.first` to `c.last`."""
    i = class_id(x)
    return c.first <= i <= c.last


def is_subclass(b: Type, a: Type) -> bool:
    """`issubclass(b, a)` for two classes of the program."""
    return a.first <= b.first and b.first <= a.last
