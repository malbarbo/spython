//! The sizes of the texts of the builtins. The emitter of the compiler
//! includes this file, so it has only constants.

/// The most digits of the exact value of a float, which `m * 5^1074` of
/// the least normal float has. A float of at least 1 has at most 309.
pub const DIGITS: usize = 767;

/// The longest text of `digits`, with each digit of the exact value of a
/// float, a carry in front, and `e` with the place of the point.
pub const DIGITS_TEXT_MAX: usize = DIGITS + 13;
