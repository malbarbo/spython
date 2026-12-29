"""The builtins as the function of `map`, of `filter` and the `key` of `sorted`, `min`, `max` and
`sort`. The compiler takes `{builtin}_value` for items of any type, and else
`{builtin}_of_{type}_value` for items of `type`. The parameter has the type of the items, so the
value takes each item as it comes. A `float` may be an `int`, so an item of `float` is a
`Number`."""

from __spython_prelude__.big import (
    Integer,
    absolute as absolute_int,
    float_of,
    plain_int,
)
from __spython_prelude__.dict import Dict
from __spython_prelude__.int import int_of_str
from __spython_prelude__.intrinsics import Number, type_name
from __spython_prelude__.list import List
from __spython_prelude__.number import absolute, as_float, truncated
from __spython_prelude__.set import Set
from __spython_prelude__.sizes import bound
from __spython_prelude__.tuple import Tuple


def str_value[T](x: T) -> str:
    return str(x)


def repr_value[T](x: T) -> str:
    return repr(x)


def bool_value[T](x: T) -> bool:
    return bool(x)


def len_of_str_value(x: str) -> int:
    return len(x)


def len_of_list_value[T](x: List[T]) -> int:
    return len(x)


def len_of_tuple_value[T](x: Tuple[T]) -> int:
    return len(x)


def len_of_dict_value[K, V](x: Dict[K, V]) -> int:
    return len(x)


def len_of_set_value[T](x: Set[T]) -> int:
    return len(x)


def abs_of_int_value(x: Integer) -> Integer:
    return absolute_int(x)


def abs_of_float_value(x: Number) -> Number:
    return absolute(x)


def int_of_str_value(x: str) -> Integer:
    return int_of_str(x, 10)


def int_of_int_value(x: Integer) -> Integer:
    return plain_int(x)


def int_of_float_value(x: Number) -> Integer:
    return truncated(x)


def float_of_str_value(x: str) -> float:
    return float(x)


def float_of_int_value(x: Integer) -> float:
    return float_of(x)


def float_of_float_value(x: Number) -> float:
    return as_float(x)


def ord_of_str_value(x: str) -> int:
    return ord(x)


def chr_of_int_value(x: Integer) -> str:
    return chr(bound(x))


def no_len(x: object) -> int:
    """The error of `len` of a value without a length."""
    raise TypeError("object of type '" + type_name(x) + "' has no len()")


def no_abs(x: object) -> object:
    """The error of `abs` as a value, called on a value without `__abs__`."""
    raise TypeError("bad operand type for abs(): '" + type_name(x) + "'")
