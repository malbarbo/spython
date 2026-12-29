//! The value of an `int` literal of any size, and the arithmetic that the
//! members of an `Enum` need of it.

use std::cmp::Ordering;

use crate::ir::{INT_MAX, INT_MIN, Literal};

/// The bits of a digit of a `BigInt`.
const DIGIT_BITS: usize = 32;

/// An `int` of any size, as its sign and the digits of its absolute value.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct IntValue {
    /// `false` for 0.
    negative: bool,
    /// The digits of [`DIGIT_BITS`] bits, the least first. The last one is
    /// not 0.
    digits: Vec<u32>,
}

impl IntValue {
    /// `digits` has a last one that is not 0.
    pub(crate) fn new(negative: bool, digits: Vec<u32>) -> Self {
        assert!(digits.last() != Some(&0), "a 0 on the left");
        IntValue {
            negative: negative && !digits.is_empty(),
            digits,
        }
    }

    pub(crate) fn of_i64(value: i64) -> Self {
        let mut rest = value.unsigned_abs();
        let mut digits = Vec::new();
        while rest != 0 {
            digits.push(u32::try_from(rest & u64::from(u32::MAX)).expect("32 bits"));
            rest >>= DIGIT_BITS;
        }
        IntValue {
            negative: value < 0,
            digits,
        }
    }

    /// The fields `value` and `digits` of the `BigInt` of the value, as the
    /// class has them.
    pub(crate) fn fields(&self) -> (i64, &[u32]) {
        match self.as_i64() {
            Some(value) => (value, &[]),
            None => (if self.negative { -1 } else { 1 }, &self.digits),
        }
    }

    /// The `int` of `literal`, a value of a member of an `Enum`, and `None`
    /// for one that is no `int`.
    pub(crate) fn of_literal(literal: &Literal) -> Option<Self> {
        match literal {
            Literal::Int(value) => Some(Self::of_i64(i64::from(*value))),
            Literal::BigInt(literal) => Some(literal.value.clone()),
            _ => None,
        }
    }

    pub(crate) fn power_of_2(exp: usize) -> Self {
        let mut digits = vec![0; exp / DIGIT_BITS];
        digits.push(1 << (exp % DIGIT_BITS));
        IntValue {
            negative: false,
            digits,
        }
    }

    pub(crate) fn is_negative(&self) -> bool {
        self.negative
    }

    /// The value as an `i64`, and `None` when it does not fit there.
    pub(crate) fn as_i64(&self) -> Option<i64> {
        let value = (self.digits.iter().rev()).try_fold(0i128, |value, digit| {
            value
                .checked_mul(1 << DIGIT_BITS)?
                .checked_add(i128::from(*digit))
        })?;
        i64::try_from(if self.negative { -value } else { value }).ok()
    }

    pub(crate) fn as_small(&self) -> Option<i32> {
        small(self.as_i64()?)
    }

    /// The number of bits of the absolute value.
    pub(crate) fn bit_length(&self) -> usize {
        match self.digits.split_last() {
            Some((last, rest)) => {
                let bits = u32::BITS - last.leading_zeros();
                rest.len() * DIGIT_BITS + usize::try_from(bits).expect("the bits of a digit")
            }
            None => 0,
        }
    }

    /// Returns `true` if the absolute value has a single bit, `false`
    /// otherwise.
    pub(crate) fn has_one_bit(&self) -> bool {
        self.digits
            .iter()
            .map(|digit| digit.count_ones())
            .sum::<u32>()
            == 1
    }

    /// The value plus 1.
    pub(crate) fn successor(&self) -> Self {
        let mut digits = self.digits.clone();
        // The absolute value of a negative number goes down.
        let step = if self.negative { -1 } else { 1 };
        let full = if self.negative { 0 } else { u32::MAX };
        // The step goes on after each digit that wraps around.
        let at = digits.iter().position(|digit| *digit != full);
        for digit in digits.iter_mut().take(at.map_or(usize::MAX, |at| at + 1)) {
            *digit = digit.wrapping_add_signed(step);
        }
        if at.is_none() {
            digits.push(1);
        }
        if digits.last() == Some(&0) {
            digits.pop();
        }
        IntValue {
            negative: self.negative && !digits.is_empty(),
            digits,
        }
    }

    /// `self | other` of two values that are not negative.
    pub(crate) fn union(&self, other: &Self) -> Self {
        let count = self.digits.len().max(other.digits.len());
        let digit = |value: &Self, i| value.digits.get(i).copied().unwrap_or(0);
        IntValue {
            negative: false,
            digits: (0..count)
                .map(|i| digit(self, i) | digit(other, i))
                .collect(),
        }
    }
}

impl Ord for IntValue {
    fn cmp(&self, other: &Self) -> Ordering {
        let absolute = |value: &Self| {
            (
                value.digits.len(),
                value.digits.iter().rev().copied().collect::<Vec<_>>(),
            )
        };
        match (self.negative, other.negative) {
            (false, true) => Ordering::Greater,
            (true, false) => Ordering::Less,
            (false, false) => absolute(self).cmp(&absolute(other)),
            (true, true) => absolute(other).cmp(&absolute(self)),
        }
    }
}

impl PartialOrd for IntValue {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// `value` when it fits in 31 bits.
pub(crate) fn small(value: i64) -> Option<i32> {
    let fits = (INT_MIN..=INT_MAX).contains(&value);
    fits.then(|| i32::try_from(value).expect("31 bits fit in an i32"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_int_value_counts_as_an_int() {
        let values: Vec<i64> = (0..62)
            .flat_map(|exp| [-2, -1, 0, 1, 2].map(|d| (1i64 << exp) + d))
            .flat_map(|value| [value, -value])
            .collect();
        for &value in &values {
            let int = IntValue::of_i64(value);
            assert_eq!(int.as_i64(), Some(value));
            assert_eq!(int.successor().as_i64(), Some(value + 1), "{value}");
            let bits = 64 - value.unsigned_abs().leading_zeros();
            assert_eq!(int.bit_length(), bits as usize, "{value}");
            assert_eq!(int.has_one_bit(), value.unsigned_abs().is_power_of_two());
            for &other in &values {
                assert_eq!(
                    int.cmp(&IntValue::of_i64(other)),
                    value.cmp(&other),
                    "{value} {other}"
                );
                if value >= 0 && other >= 0 {
                    assert_eq!(
                        int.union(&IntValue::of_i64(other)).as_i64(),
                        Some(value | other)
                    );
                }
            }
        }
        assert_eq!(IntValue::of_i64(i64::MAX).successor().as_i64(), None);
        assert_eq!(IntValue::of_i64(i64::MIN).as_i64(), Some(i64::MIN));
        assert!(IntValue::power_of_2(200).bit_length() == 201);
        assert!(IntValue::power_of_2(200) > IntValue::of_i64(i64::MAX));
        assert!(IntValue::power_of_2(45) == IntValue::of_i64(1 << 45));
    }
}
