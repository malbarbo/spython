//! The `int`s that do not fit in 31 bits: their literals, and the class `BigInt` of
//! `big.py` in the program that may make one.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;

use super::build::load_global;
use super::prelude_class::PreludeClass;
use super::{Lowering, unsupported};
use crate::Error;
use crate::int_value::{IntValue, small};
use crate::ir::{ArrayId, BigInt, BigLiteral, ClassId, Expr, Literal, Place, Rep, Stmt, VarId};

/// The digits that CPython takes in a decimal literal, the default of
/// `sys.get_int_max_str_digits`.
const MAX_DECIMAL_DIGITS: usize = 4300;

/// The large literals of the program, each with the global that holds its
/// object, and the assignment of the global.
#[derive(Default)]
pub(super) struct BigLiterals {
    list: Vec<(IntValue, VarId)>,
    stmts: Vec<Stmt>,
}

impl Lowering<'_, '_> {
    /// The `int` of `value`, a literal, or its opposite when `negative` is
    /// `true`. CPython folds the minus of a literal.
    pub(super) fn int_literal(
        &self,
        node: &impl Ranged,
        value: &ast::Int,
        negative: bool,
    ) -> Result<Expr, Error> {
        if let Some(small) = small_literal(value, negative) {
            return Ok(Expr::Int(small));
        }
        assert!(!self.in_prelude(), "a large int literal in the prelude");
        let digits = digits_of(&value.to_string())
            .ok_or_else(|| unsupported(node, "an int literal of more than 4300 digits"))?;
        Ok(self.int_of(IntValue::new(negative, digits)))
    }

    /// `value` as an `int` of the program. One that does not fit in 31 bits
    /// is in a global.
    pub(super) fn int_of(&self, value: IntValue) -> Expr {
        if let Some(small) = value.as_small() {
            return Expr::Int(small);
        }
        let known = (self.big_literals.borrow().list.iter())
            .find(|(other, _)| *other == value)
            .map(|(_, var)| *var);
        load_global(
            known.unwrap_or_else(|| self.big_literal(value)),
            Rep::Integer,
        )
    }

    /// The class `BigInt` and the type of its digits.
    fn big_int_class(&self) -> (ClassId, ArrayId) {
        let class = self.prelude_class(PreludeClass::BigInt);
        let digits = (self.classes.borrow().get(class).fields.iter())
            .find_map(|field| match field.rep {
                Rep::Array(array) => Some(array),
                _ => None,
            })
            .expect("the digits of a BigInt");
        (class, digits)
    }

    /// The value of `var`, a global of [`Self::int_of`], in a member of an
    /// `Enum`, which the program makes before it fills `var`. `None` for
    /// another global.
    pub(super) fn literal_in(&self, var: VarId) -> Option<Literal> {
        let value = (self.big_literals.borrow().list.iter())
            .find(|(_, other)| *other == var)
            .map(|(value, _)| value.clone())?;
        let (class, array) = self.big_int_class();
        Some(Literal::BigInt(BigLiteral {
            class,
            array,
            value,
        }))
    }

    /// A new global with the object of `value`, which the program makes
    /// before any other code.
    fn big_literal(&self, value: IntValue) -> VarId {
        let (class, array) = self.big_int_class();
        let (number, digits) = value.fields();
        let args = vec![
            Expr::MachineConst {
                value: number,
                rep: Rep::I64,
            },
            Expr::Array {
                array,
                items: (digits.iter())
                    .map(|digit| Expr::MachineConst {
                        value: i64::from(digit.cast_signed()),
                        rep: Rep::I32,
                    })
                    .collect(),
            },
        ];
        let object = self.new_copy(class, args, self.hidden_site());
        let var = self.vars.borrow_mut().add_unnamed(Rep::Integer);
        let mut literals = self.big_literals.borrow_mut();
        literals.list.push((value, var));
        literals.stmts.push(Stmt::Assign {
            targets: vec![Place::Global(var)],
            value: Expr::Widen {
                value: Box::new(object),
                rep: Rep::Integer,
            },
        });
        var
    }

    /// The assignments of the globals of the large literals.
    pub(super) fn take_big_literals(&self) -> Vec<Stmt> {
        std::mem::take(&mut self.big_literals.borrow_mut().stmts)
    }

    /// Gives the program the functions that the emitter calls for a large
    /// `int`, once the program may make one. Returns `true` if it gives
    /// them, `false` otherwise.
    pub(super) fn declare_big_int(&self) -> Result<bool, Error> {
        if self.big_int.get().is_some() {
            return Ok(false);
        }
        let unit = (self.prelude_unit(PreludeClass::BigInt.module())).expect("the module big");
        let made = (self.known_prelude_class(unit, PreludeClass::BigInt.name()))
            .filter(|class| self.classes.borrow().instantiated.contains(class));
        let Some(class) = made else {
            return Ok(false);
        };
        let compare = (self.prelude_named(PreludeClass::BigInt.module(), "compare")?)
            .expect("a function of the prelude");
        // The `str` of an `int` of the program may be the one of a `BigInt`.
        self.class_str_or_repr(class, false);
        self.big_int.set(Some(BigInt { class, compare }));
        Ok(true)
    }
}

/// The value of the literal `value`, or its opposite when `negative` is
/// `true`, and `None` when it does not fit in 31 bits.
fn small_literal(value: &ast::Int, negative: bool) -> Option<i32> {
    let value = value.as_i64()?;
    small(if negative { -value } else { value })
}

/// The digits of `text`, a literal of an `int` as the parser gives it, with
/// the prefix of its base, and `None` for a decimal one with more digits than
/// CPython takes.
fn digits_of(text: &str) -> Option<Vec<u32>> {
    let (radix, text) = match text.get(..2) {
        Some("0x" | "0X") => (16, text.get(2..)?),
        Some("0o" | "0O") => (8, text.get(2..)?),
        Some("0b" | "0B") => (2, text.get(2..)?),
        _ => (10, text),
    };
    if radix == 10 && text.chars().filter(char::is_ascii_digit).count() > MAX_DECIMAL_DIGITS {
        return None;
    }
    let mut digits: Vec<u32> = Vec::new();
    for digit in text.chars().filter_map(|c| c.to_digit(radix)) {
        let mut carry = digit;
        for digit in &mut digits {
            (*digit, carry) = digit.carrying_mul(radix, carry);
        }
        if carry > 0 {
            digits.push(carry);
        }
    }
    Some(digits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_literal_has_the_digits_of_its_base() {
        let one_and_zeros = |zeros| {
            let mut digits = vec![0; zeros];
            digits.push(1);
            Some(digits)
        };
        assert_eq!(digits_of("4294967296"), one_and_zeros(1));
        assert_eq!(digits_of("0x1_00000000_00000000"), one_and_zeros(2));
        assert_eq!(digits_of("0O4_0000000000"), one_and_zeros(1));
        assert_eq!(digits_of(&format!("0b11_{:0>32}", "101")), Some(vec![5, 3]));
        assert_eq!(digits_of("0xFfFfFfFfFf"), Some(vec![u32::MAX, 255]));
    }

    #[test]
    fn a_decimal_literal_has_at_most_4300_digits() {
        assert!(digits_of(&"9".repeat(4300)).is_some());
        assert_eq!(digits_of(&"9".repeat(4301)), None);
        assert!(digits_of(&format!("0x{}", "f".repeat(5000))).is_some());
    }
}
