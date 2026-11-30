"""The class of an `Enum` as a value, which follows `EnumType` of `enum.py` in CPython 3.13."""

from __spython_prelude__.intrinsics import same_class
from __spython_prelude__.list import List, ListIter


class EnumType[M]:
    """The class `name` of the program, with its members in the order of the class. The members
    have the values of `values`, in the same order."""

    name: str
    members: List[M]
    values: List[object]

    def __init__(self, name: str, members: List[M], values: List[object]) -> None:
        self.name = name
        self.members = members
        self.values = values

    def __bool__(self) -> bool:
        """A class is true, even an `Enum` without members."""
        return True

    def __len__(self) -> int:
        return len(self.members)

    def iter(self) -> ListIter[M]:
        return self.members.iter()

    def __contains__(self, x: object) -> bool:
        """Returns `True` if `x` is a member or the value of a member, `False` otherwise. A value
        is in the class when it is equal to the value of a member, with the value on the left."""
        if len(self.members) > 0 and same_class(self.members[0], x):
            return True
        return x in self.values

    def __repr__(self) -> str:
        return "<enum '" + self.name + "'>"
