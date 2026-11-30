"""The class of an `Enum` as a value, which follows `EnumType` of `enum.py` in CPython 3.13."""

from __spython_prelude__.dict import Dict
from __spython_prelude__.intrinsics import same, same_class, widen
from __spython_prelude__.list import List, ListIter


class EnumType[M]:
    """The class `name` of the program, with its members in the order of the class and their
    values in `values`. Each name of `names` gives the member of `named` in the same place, and a
    member has a name for each later assignment of its value in the class."""

    name: str
    members: List[M]
    values: List[object]
    by_name: Dict[str, M]
    by_value: Dict[object, M]

    def __init__(
        self,
        name: str,
        members: List[M],
        values: List[object],
        names: List[str],
        named: List[M],
    ) -> None:
        self.name = name
        self.members = members
        self.values = values
        by_name: Dict[str, M] = Dict()
        by_value: Dict[object, M] = Dict()
        for i in range(len(members)):
            by_value[values[i]] = members[i]
        for i in range(len(names)):
            by_name[names[i]] = named[i]
        self.by_name = by_name
        self.by_value = by_value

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
        if self.is_member(x):
            return True
        return x in self.values

    def __getitem__(self, name: str) -> M:
        return self.by_name[name]

    def call(self, value: object) -> M:
        """The member that `Cor(value)` gives. The class has members."""
        return self.new(value)

    def new(self, value: object) -> M:
        """The member that is `value` or whose value `value` is, as `Enum.__new__` gives it. The
        compiler passes no value without a `hash`."""
        if self.is_member(value):
            return widen(value)
        member = self.by_value.get_or_none(value)
        if member is None:
            raise ValueError(repr(value) + " is not a valid " + self.name)
        return member

    def is_member(self, x: object) -> bool:
        """Returns `True` if `x` is a member, `False` otherwise. A member of a `StrEnum` is a `str`
        of its own, which no other `str` is."""
        if len(self.members) == 0 or not same_class(self.members[0], x):
            return False
        if not isinstance(x, str):
            return True
        for member in self.members:
            if same(member, x):
                return True
        return False

    def __repr__(self) -> str:
        return "<enum '" + self.name + "'>"
