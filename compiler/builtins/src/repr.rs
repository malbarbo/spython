//! The `repr` of a float, from the shortest digits of ryu.

use crate::buffer::Buffer;

/// The longest `repr` of a float, `-2.2250738585072014e-308`.
pub const REPR_MAX: usize = 24;

/// Writes `repr(f)` as CPython writes it to `out` and returns its length.
///
/// # Safety
///
/// `out` has to point to [`REPR_MAX`] writable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn f64_repr(f: f64, out: *mut [u8; REPR_MAX]) -> usize {
    repr(f, unsafe { &mut *out })
}

/// Writes `repr(f)` as CPython writes it to `out` and returns its length.
///
/// CPython takes the shortest digits that read back as `f`, the same digits
/// that ryu gives. It writes them in fixed notation when the exponent is in
/// `-4..16`, and in scientific notation otherwise, with a sign and at least
/// two digits in the exponent.
pub fn repr(f: f64, out: &mut [u8; REPR_MAX]) -> usize {
    let mut text = Buffer::<REPR_MAX>::new();
    if f.is_nan() {
        text.extend(b"nan");
    } else if f.is_infinite() {
        text.extend(if f < 0.0 { b"-inf" } else { b"inf" });
    } else {
        let mut buffer = ryu::Buffer::new();
        let d = Decimal::parse(buffer.format_finite(f).as_bytes());
        d.write(&mut text);
    }
    text.copy_to(out)
}

/// A finite float as `0.d1d2...dn * 10^point`, with no zero at either end of
/// the digits. Zero has no digits.
pub struct Decimal {
    negative: bool,
    digits: Buffer<17>,
    point: i32,
}

impl Decimal {
    /// Reads what `ryu::Buffer::format_finite` writes, such as `-1.5e-7`,
    /// `0.001` or `100.0`.
    pub fn parse(s: &[u8]) -> Decimal {
        let mut d = Decimal {
            negative: false,
            digits: Buffer::new(),
            point: 0,
        };
        let mut before_point = true;
        // Zeros after a significant digit, kept back until a nonzero digit
        // shows that they are not at the end.
        let mut zeros = 0;
        let mut exp_sign = 1;
        let mut exp = 0;
        let mut in_exp = false;
        for &c in s {
            match c {
                b'-' if in_exp => exp_sign = -1,
                b'-' => d.negative = true,
                b'.' => before_point = false,
                b'e' => in_exp = true,
                b'0'..=b'9' if in_exp => exp = exp * 10 + i32::from(c - b'0'),
                _ => {
                    if before_point {
                        d.point += 1;
                    }
                    if c == b'0' {
                        if d.digits.bytes().is_empty() {
                            d.point -= 1;
                        } else {
                            zeros += 1;
                        }
                    } else {
                        d.digits.zeros(zeros);
                        zeros = 0;
                        d.digits.push(c);
                    }
                }
            }
        }
        d.point += exp_sign * exp;
        d
    }

    /// The digits, and the place of the point.
    pub fn parts(&self) -> (&[u8], i32) {
        (self.digits.bytes(), self.point)
    }

    fn write(&self, text: &mut Buffer<REPR_MAX>) {
        if self.negative {
            text.push(b'-');
        }
        let digits = self.digits.bytes();
        if digits.is_empty() {
            text.extend(b"0.0");
            return;
        }
        let e = self.point - 1;
        if (-4..16).contains(&e) {
            if self.point <= 0 {
                text.extend(b"0.");
                text.zeros(self.point.unsigned_abs() as usize);
                text.extend(digits);
            } else {
                // `point` is from 1 to 16.
                let whole = self.point.unsigned_abs() as usize;
                match digits.split_at_checked(whole) {
                    Some((whole, fraction)) if !fraction.is_empty() => {
                        text.extend(whole);
                        text.push(b'.');
                        text.extend(fraction);
                    }
                    _ => {
                        text.extend(digits);
                        text.zeros(whole - digits.len());
                        text.extend(b".0");
                    }
                }
            }
        } else {
            let (first, rest) = digits.split_at_checked(1).unwrap_or_default();
            text.extend(first);
            if !rest.is_empty() {
                text.push(b'.');
                text.extend(rest);
            }
            text.extend(if e < 0 { b"e-" } else { b"e+" });
            let e = e.unsigned_abs();
            if e >= 100 {
                text.push(b'0' + (e / 100) as u8);
            }
            text.push(b'0' + (e / 10 % 10) as u8);
            text.push(b'0' + (e % 10) as u8);
        }
    }
}
