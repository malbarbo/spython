"""The protocol of the operators on an object of a class of the program, as
`abstract.c` of CPython has it. The compiler calls these functions where an
operand is such an object, and does the operation itself between two
builtin values."""

from __spython_prelude__.intrinsics import (
    Op,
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
        raise TypeError(
            "unsupported operand type(s) for "
            + op_symbol(op)
            + ": '"
            + type_name(a)
            + "' and '"
            + type_name(b)
            + "'"
        )
    return r
