"""The class of a class as a value, which follows `type` in CPython 3.13."""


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

    def __repr__(self) -> str:
        if self.__module__ == "builtins":
            return "<class '" + self.__qualname__ + "'>"
        return "<class '" + self.__module__ + "." + self.__qualname__ + "'>"
