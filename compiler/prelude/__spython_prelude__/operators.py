"""The protocol of the operators on an object of a class of the program, as
CPython has it. The compiler calls these functions where an operand is such
an object, and does the operation itself between two builtin values."""

from __spython_prelude__.intrinsics import (
    Op,
    inplace,
    inplace_symbol,
    object_eq,
    op_symbol,
    reflected,
    reflected_first,
    same_class,
    special,
    type_name,
)


def binary_op1[T, U](a: T, b: U, op: Op) -> object:
    """`a op b`, or `NotImplemented` when no method of `a` or `b` gives a
    value, as `binary_op1` of CPython, with `slot_nb_add` for an object."""
    if reflected_first(a, op, b):
        r = reflected(b, op, a)
        if r is not NotImplemented:
            return r
        return special(a, op, b)
    r = special(a, op, b)
    if r is not NotImplemented or same_class(a, b):
        return r
    return reflected(b, op, a)


def binary_op[T, U](a: T, b: U, op: Op) -> object:
    """`a op b` for an arithmetic operator `op`."""
    r = binary_op1(a, b, op)
    if r is NotImplemented:
        raise TypeError(unsupported(op_symbol(op), a, b))
    return r


def inplace_op[T, U](a: T, b: U, op: Op) -> object:
    """`a op= b` for an arithmetic operator `op`, the value that the target
    gets, as `binary_iop1` of CPython. The method of the assignment, as
    `__iadd__`, comes first, and then the protocol of `a op b`."""
    r = inplace(a, op, b)
    if r is NotImplemented:
        r = binary_op1(a, b, op)
        if r is NotImplemented:
            raise TypeError(unsupported(inplace_symbol(op), a, b))
    return r


def richcompare1[T, U](a: T, b: U, op: Op) -> object:
    """`a op b` for a comparison `op`, or `NotImplemented` when no method of
    `a` or `b` gives a value, as `do_richcompare` of CPython. The reflected
    method of an object of a subclass on the right comes first, and the
    reflected method runs even for two objects of the same class."""
    checked = reflected_first(a, op, b)
    if checked:
        r = reflected(b, op, a)
        if r is not NotImplemented:
            return r
    r = special(a, op, b)
    if r is not NotImplemented or checked:
        return r
    return reflected(b, op, a)


def richcompare[T, U](a: T, b: U, op: Op) -> object:
    """`a op b` for an order `op`, as `<`."""
    r = richcompare1(a, b, op)
    if r is NotImplemented:
        raise TypeError(
            "'"
            + op_symbol(op)
            + "' not supported between instances of '"
            + type_name(a)
            + "' and '"
            + type_name(b)
            + "'"
        )
    return r


def equal[T, U](a: T, b: U, op: Op) -> object:
    """`a op b` for `op` `==` or `!=`. Without a method that gives a value,
    `==` is the identity, as `object.__eq__` of CPython has it."""
    r = richcompare1(a, b, op)
    if r is NotImplemented:
        return object_eq(a, op, b)
    return r


def ne_of(eq: object) -> object:
    """The value of `object.__ne__` of CPython from the value `eq` of
    `__eq__`, `NotImplemented` when `eq` is, and `not eq` otherwise."""
    if eq is NotImplemented:
        return eq
    return not eq


def unsupported[T, U](symbol: str, a: T, b: U) -> str:
    """The message of the `TypeError` of the operator of `symbol` on `a` and
    `b`."""
    return (
        "unsupported operand type(s) for "
        + symbol
        + ": '"
        + type_name(a)
        + "' and '"
        + type_name(b)
        + "'"
    )


def cannot_concatenate[T, U](a: T, b: U) -> str:
    """The message of the `TypeError` of `a + b` for a `str`, a list or a
    tuple `a` that does not take `b`."""
    return (
        "can only concatenate "
        + type_name(a)
        + ' (not "'
        + type_name(b)
        + '") to '
        + type_name(a)
    )


def cannot_repeat[T](n: T) -> str:
    """The message of the `TypeError` of a sequence times `n`, which is no
    `int`."""
    return "can't multiply sequence by non-int of type '" + type_name(n) + "'"


def with_type_name[T](text: str, x: T) -> str:
    """`text` and then the name of the type of `x`."""
    return text + type_name(x)


def not_iterable[T](x: T) -> str:
    """The message of the `TypeError` of a value `x` that is not iterable."""
    return "'" + type_name(x) + "' object is not iterable"
