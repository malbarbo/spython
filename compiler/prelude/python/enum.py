"""The class of an `Enum` as a value, which follows `EnumType` of `enum.py` in CPython 3.13."""

from __spython_prelude__.list import List, ListIter


class EnumType[M]:
    """The class `name` of the program, with its members in the order of the class."""

    name: str
    members: List[M]

    def __init__(self, name: str, members: List[M]) -> None:
        self.name = name
        self.members = members

    def __bool__(self) -> bool:
        """A class is true, even an `Enum` without members."""
        return True

    def __len__(self) -> int:
        return len(self.members)

    def iter(self) -> ListIter[M]:
        return self.members.iter()

    def __repr__(self) -> str:
        return "<enum '" + self.name + "'>"
