"""The class of an `Enum` as a value, which follows `EnumType` of `enum.py` in CPython 3.13."""

from __spython_prelude__.big import Integer, left_shift
from __spython_prelude__.builtins import bin, hex
from __spython_prelude__.dict import Dict
from __spython_prelude__.format import format_int_of
from __spython_prelude__.int import bit_count, bit_length, is_bool, is_int
from __spython_prelude__.integer import (
    below,
    both,
    either,
    inverted,
    minus,
    plus,
    same_int,
)
from __spython_prelude__.intrinsics import (
    is_int_member,
    new_member,
    same,
    same_class,
    stop_unsupported,
    widen,
)
from __spython_prelude__.list import List, ListIter
from __spython_prelude__.operators import unsupported
from __spython_prelude__.range import integer_of
from __spython_prelude__.type import Type


class EnumType[M](Type):
    """The class `name` of the program, with its members in the order of the class and their
    values in `values`. Each name of `names` gives the member of `named` in the same place, and a
    member has a name for each later assignment of its value in the class. The names of a member
    come together in `names`, its own name first."""

    members: List[M]
    values: List[object]
    by_name: Dict[str, M]
    by_value: Dict[object, M]

    def __init__(
        self,
        name: str,
        module: str,
        members: List[M],
        values: List[object],
        names: List[str],
        named: List[M],
        first: int,
        last: int,
    ) -> None:
        self.__name__ = name
        self.__qualname__ = name
        self.__module__ = module
        self.first = first
        self.last = last
        self.members = members
        self.values = values
        self.by_name = table_of(names, named)
        self.by_value = table_of(values, members)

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
        return self.is_member(x) or x in self.values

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
            raise ValueError(repr(value) + " is not a valid " + self.__name__)
        return member

    def is_member(self, x: object) -> bool:
        """Returns `True` if `x` is a member, `False` otherwise. A member of a `StrEnum` is a `str`
        of its own, which no other `str` is."""
        if len(self.members) == 0 or not same_class(self.members[0], x):
            return False
        if not isinstance(x, str):
            return True
        member = self.by_value.get_or_none(x)
        return member is not None and same(member, x)

    def type_name(self) -> str:
        return "EnumType"

    def __repr__(self) -> str:
        return "<enum '" + self.__name__ + "'>"


class FlagType[M](EnumType[M]):
    """The class of a `Flag` or of an `IntFlag` of the program.

    `keep` is `True` for an `IntFlag`, which keeps a bit of no member where a `Flag` raises. `hex`
    is `True` for the `RegexFlag` of `re`, whose `_numeric_repr_` is `hex`, so the name of a
    pseudo-member writes those bits in hex. The class has the value of each member in `bits` and
    its own name in `canonical`, and `by_value` keeps each pseudo-member that a value makes. The
    iteration of the class gives the members of `singles`, which have a single bit, with their
    values in `single_bits` and their own names in `single_names`."""

    keep: bool
    hex: bool
    bits: List[Integer]
    canonical: List[str]
    singles: List[M]
    single_bits: List[Integer]
    single_names: List[str]
    flag_mask: Integer
    singles_mask: Integer
    all_bits: Integer

    def __init__(
        self,
        name: str,
        module: str,
        members: List[M],
        values: List[object],
        names: List[str],
        named: List[M],
        first: int,
        last: int,
        keep: bool,
        hex: bool,
    ) -> None:
        self.__name__ = name
        self.__qualname__ = name
        self.__module__ = module
        self.first = first
        self.last = last
        self.members = members
        self.values = values
        self.by_name = table_of(names, named)
        self.by_value = table_of(values, members)
        self.keep = keep
        self.hex = hex
        bits: List[Integer] = List()
        canonical: List[str] = List()
        singles: List[M] = List()
        single_bits: List[Integer] = List()
        single_names: List[str] = List()
        flag_mask: Integer = 0
        singles_mask: Integer = 0
        # The own name of a member comes first among its names.
        j = 0
        for i in range(len(members)):
            b = integer_of(values[i])
            bits.append(b)
            canonical.append(names[j])
            while j < len(names) and same(named[j], members[i]):
                j += 1
            flag_mask = either(flag_mask, b)
            if bit_count(b) == 1:
                singles_mask = either(singles_mask, b)
                singles.append(members[i])
                single_bits.append(b)
                single_names.append(canonical[i])
        self.bits = bits
        self.canonical = canonical
        self.singles = singles
        self.single_bits = single_bits
        self.single_names = single_names
        self.flag_mask = flag_mask
        self.singles_mask = singles_mask
        self.all_bits = minus(left_shift(1, bit_length(flag_mask)), 1)

    def __len__(self) -> int:
        return len(self.singles)

    def iter(self) -> ListIter[M]:
        return self.singles.iter()

    def __contains__(self, x: object) -> bool:
        """`__contains__` of a flag, where an `int` is also in the class when it is a valid value,
        as `_missing_` finds."""
        if self.is_member(x):
            return True
        if is_int(x):
            if self.by_value.get_or_none(x) is not None:
                return True
            return self.fits(self.exact(x))
        return x in self.values

    def __repr__(self) -> str:
        return "<flag '" + self.__name__ + "'>"

    def new(self, value: object) -> M:
        """The member or the pseudo-member that `value` is or whose value `value` is, as
        `Enum.__new__` gives it for a flag, which calls `_missing_` for a value without a
        member."""
        if self.is_member(value):
            return widen(value)
        member = self.by_value.get_or_none(value)
        if member is not None:
            return member
        if not is_int(value):
            return self.not_int(value)
        return self.missing(self.exact(value))

    def not_int(self, value: object) -> M:
        """Raises for `value`, which is not an `int`, as `Flag._missing_` does."""
        raise ValueError(repr(value) + " is not a valid " + self.__name__)

    def flag_of(self, value: Integer) -> M:
        """The member or the pseudo-member of `value`, a valid value, as `self.__class__(value)`
        in an operator of `Flag` gives it."""
        member = self.by_value.get_or_none(value)
        if member is not None:
            return member
        return self.missing(value)

    def invert(self, value: Integer) -> M:
        """`~member` for a member of the flag with `value`, as `Flag.__invert__` gives it. A
        `Flag` keeps only the bits of its members with a single bit."""
        if self.keep:
            return self.flag_of(inverted(value))
        return self.flag_of(both(self.singles_mask, inverted(value)))

    def exact(self, x: object) -> Integer:
        """`x`, an `int`, which `_missing_` keeps as the value of a pseudo-member. A `bool` or a
        member of an `IntEnum` would keep its class there, which the compiler does not do."""
        if not exact_int(x):
            stop_unsupported(
                "a value of a Flag that is a bool or a member of an IntEnum"
            )
        return integer_of(x)

    def fits(self, value: Integer) -> bool:
        """Returns `True` if `value` is a valid value of the flag, `False` otherwise. A `Flag`
        takes only the bits of its members, and an `IntFlag` takes each `int`."""
        return self.keep or self.in_bits(value)

    def in_bits(self, value: Integer) -> bool:
        """Returns `True` if `value` has only the bits of the members, `False` otherwise. A
        negative `value` stands for its bits in two's complement."""
        all_bits = self.all_bits
        if below(value, inverted(all_bits)) or below(all_bits, value):
            return False
        return same_int(both(value, minus(all_bits, self.flag_mask)), 0)

    def missing(self, value: Integer) -> M:
        """The pseudo-member of `value`, a value without a member, as `Flag._missing_` makes it.
        The compiler takes a flag whose members with more than one bit have bits of members with
        one bit, so a valid value of a `Flag` has no bit outside its members."""
        all_bits = self.all_bits
        if not self.in_bits(value):
            if not self.keep:
                flag_mask = self.flag_mask
                max_bits = max(bit_length(value), bit_length(flag_mask))
                raise ValueError(
                    "<flag '"
                    + self.__name__
                    + "'> invalid value "
                    + str(value)
                    + "\n    given "
                    + flag_bin(value, max_bits)
                    + "\n  allowed "
                    + flag_bin(flag_mask, max_bits)
                )
            if below(value, 0):
                bits = max(bit_length(all_bits), bit_length(value))
                value = plus(left_shift(1, bits), value)
        negative = below(value, 0)
        neg_value = value
        if negative:
            value = plus(plus(all_bits, 1), value)
        member = self.by_value.get_or_none(value)
        if member is None:
            member = new_member(self.members[0], self.pseudo_name(value), value)
            self.by_value[value] = member
        if negative:
            self.by_value[neg_value] = member
        return member

    def pseudo_name(self, value: Integer) -> str | None:
        """The name of the pseudo-member of `value`, a value of the flag that is not negative, as
        `Flag._missing_` gives it, and `None` for a value without the bits of a member."""
        if same_int(value, 0):
            return None
        member_value = both(value, self.singles_mask)
        names: list[str] = []
        combined: Integer = 0
        for i in range(len(self.singles)):
            b = self.single_bits[i]
            if not same_int(both(member_value, b), 0):
                names.append(self.single_names[i])
                combined = either(combined, b)
        # The members of more bits inside the value come after, and each
        # member of one bit inside it is already there.
        if not same_int(member_value, value):
            for i in range(len(self.members)):
                b = self.bits[i]
                if bit_count(b) > 1 and holds(b, value):
                    names.append(self.canonical[i])
                    combined = either(combined, b)
        if same_int(combined, 0):
            return None
        text = "|".join(names)
        unknown = minus(value, combined)
        if not same_int(unknown, 0):
            return text + "|" + (hex(unknown) if self.hex else str(unknown))
        return text

    def flag_iter(self, value: Integer) -> ListIter[M]:
        """The members with a single bit in `value`, the value of a member of a flag, in the order
        of the class, as the iteration of the member gives them."""
        members: List[M] = List()
        for i in range(len(self.singles)):
            if holds(self.single_bits[i], value):
                members.append(self.singles[i])
        return members.iter()


def table_of[K, M](keys: List[K], members: List[M]) -> Dict[K, M]:
    """Each key of `keys` with the member at the same index of `members`."""
    table: Dict[K, M] = Dict()
    for i in range(len(keys)):
        table[keys[i]] = members[i]
    return table


def global_flag_repr(module: str, name: str, member: str | None, value: Integer) -> str:
    """`global_flag_repr` of `enum.py` of CPython, the `repr` of a member of the `IntFlag` `name`
    of `module` with `global_enum`, whose name is `member` and whose value is `value`."""
    if member is None:
        return module + "." + name + "(" + str(value) + ")"
    if bit_count(value) <= 1:
        return module + "." + member
    names: list[str] = []
    for part in member.split("|"):
        if part[0].isdigit():
            names.append(part)
        else:
            names.append(module + "." + part)
    return "|".join(names)


def global_flag_format(text: str, value: Integer, spec: str, name: str) -> str:
    """`int.__format__` of a member of the `IntFlag` `name` with `global_enum`, whose `str` is
    `text`, its `repr`. An empty `spec` gives the `str`, and any other gives the format of
    `value`."""
    if len(spec) == 0:
        return text
    return format_int_of(value, spec, name)


def no_contains(x: object, flag: object) -> bool:
    """The `TypeError` of `Flag.__contains__` of `flag` for an `x` of another class."""
    raise TypeError(unsupported("'in'", x, flag))


def holds(bits: Integer, value: Integer) -> bool:
    """Returns `True` if `value` has each bit of `bits`, `False` otherwise."""
    return same_int(both(bits, value), bits)


def exact_int(x: object) -> bool:
    """Returns `True` if `x` is an `int` other than a `bool` and a member of an `IntEnum` or of an
    `IntFlag`, `False` otherwise."""
    return is_int(x) and not is_bool(x) and not is_int_member(x)


def flag_bin(num: Integer, max_bits: int) -> str:
    """`num` in base 2, as `bin` of `enum.py` writes it, with the bit of the sign apart and at
    least `max_bits` digits after it."""
    ceiling = left_shift(1, bit_length(num))
    s = ""
    if not below(num, 0):
        s = bin(plus(num, ceiling)).replace("1", "0", 1)
    else:
        # `~num ^ (ceiling - 1) + ceiling` of `enum.py`, whose sum comes first. The low bits are
        # the ones of `num` in two's complement.
        s = bin(plus(plus(num, ceiling), ceiling))
    sign = s[:3]
    digits = s[3:]
    if len(digits) < max_bits:
        digits = (sign[-1] * max_bits + digits)[-max_bits:]
    return sign + " " + digits
