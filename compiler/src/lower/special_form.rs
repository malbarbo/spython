//! What the compiler does with each special method of a class.

use super::operators::{ARITH, Op};
use crate::ir::Rep;

/// The parameters and the result of a special method, by who calls it. A
/// class declares only a method with a form, besides its `__init__`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SpecialForm {
    /// An operator or a builtin of one operand calls it with `self` alone.
    /// It gives a value of the rep, or of any type when there is none.
    Unary(Option<Rep>),
    /// `__eq__` or `__ne__`, which takes any value and gives a `bool`.
    Equality,
    /// The method of `<`, `<=`, `>` or `>=`, which takes one value and gives
    /// a `bool`.
    Order,
    /// The direct, the reflected or the augmented method of an arithmetic
    /// operator, which takes one value.
    Arith,
    /// The method of an item of a container, which has `params` parameters
    /// with `self`. It gives a value of `ret`, or of any type when there is
    /// none.
    Item { params: usize, ret: Option<Rep> },
    /// `__str__` or `__repr__`, the text of an object.
    Text,
    /// `__format__`, which takes a `str` and gives a `str`.
    Format,
    /// A call of the program gives its arguments, so it takes any
    /// parameters.
    Free,
    /// Only `copy` and `pickle` call it. A program cannot import either
    /// module, so it is a plain method.
    Pickle,
}

/// The form of the special method `name`, and `None` for a name that the
/// compiler calls for no operator and for no builtin.
pub(super) fn special_form(name: &str) -> Option<SpecialForm> {
    Some(match name {
        "__neg__" | "__pos__" | "__invert__" | "__abs__" | "__reversed__" | "__iter__"
        | "__next__" => SpecialForm::Unary(None),
        "__len__" | "__hash__" | "__index__" | "__int__" => SpecialForm::Unary(Some(Rep::Int)),
        "__bool__" => SpecialForm::Unary(Some(Rep::Bool)),
        "__float__" => SpecialForm::Unary(Some(Rep::Float)),
        "__eq__" | "__ne__" => SpecialForm::Equality,
        "__lt__" | "__le__" | "__gt__" | "__ge__" => SpecialForm::Order,
        "__contains__" => SpecialForm::Item {
            params: 2,
            ret: Some(Rep::Bool),
        },
        "__getitem__" => SpecialForm::Item {
            params: 2,
            ret: None,
        },
        "__setitem__" => SpecialForm::Item {
            params: 3,
            ret: Some(Rep::None),
        },
        "__delitem__" => SpecialForm::Item {
            params: 2,
            ret: Some(Rep::None),
        },
        "__str__" | "__repr__" => SpecialForm::Text,
        "__format__" => SpecialForm::Format,
        "__call__" | "__round__" | "__enter__" | "__exit__" => SpecialForm::Free,
        "__copy__" | "__deepcopy__" | "__getnewargs__" | "__getnewargs_ex__" | "__getstate__"
        | "__reduce__" | "__reduce_ex__" | "__setstate__" => SpecialForm::Pickle,
        _ if ARITH.into_iter().any(|op| Op::Arith(op).has_method(name)) => SpecialForm::Arith,
        _ => return None,
    })
}

/// Returns `true` if `name` is the name of a special method, as `__eq__`
/// is, `false` otherwise.
pub(super) fn is_special(name: &str) -> bool {
    name.len() > 4 && name.starts_with("__") && name.ends_with("__")
}

/// Returns `true` if `name` is `__str__`, `__repr__` or `__format__`, the
/// methods that give the text of an object, `false` otherwise.
pub(super) fn is_conversion(name: &str) -> bool {
    matches!(
        special_form(name),
        Some(SpecialForm::Text | SpecialForm::Format)
    )
}

/// Returns `true` if `name` is the name of a special method without a form,
/// as `__init__` is, `false` otherwise.
pub(super) fn is_uncalled(name: &str) -> bool {
    is_special(name) && special_form(name).is_none()
}

/// Returns `true` if the compiler calls the special method `name` on a
/// value of a protocol, `false` otherwise. The comparisons, the `hash` and
/// the text of such a value do not ask the protocol for the method.
pub(super) fn protocol_calls(name: &str) -> bool {
    match special_form(name) {
        Some(SpecialForm::Unary(_)) => name != "__hash__",
        Some(
            SpecialForm::Order | SpecialForm::Arith | SpecialForm::Item { .. } | SpecialForm::Free,
        ) => true,
        Some(
            SpecialForm::Equality | SpecialForm::Text | SpecialForm::Format | SpecialForm::Pickle,
        )
        | None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lower::operators::COMPARE;

    /// A class may define each method that an operator calls.
    #[test]
    fn each_method_of_an_operator_has_a_form() {
        let form = |op| match op {
            Op::Arith(_) => vec![SpecialForm::Arith],
            Op::Compare(_) => vec![SpecialForm::Equality, SpecialForm::Order],
        };
        for op in (ARITH.map(Op::Arith).into_iter()).chain(COMPARE.map(Op::Compare)) {
            let (name, reflected) = op.methods();
            for name in [Some(name), Some(reflected), op.inplace()]
                .into_iter()
                .flatten()
            {
                let found = special_form(name).unwrap_or_else(|| panic!("{name} has no form"));
                assert!(form(op).contains(&found), "{name}: {found:?}");
            }
        }
    }
}
