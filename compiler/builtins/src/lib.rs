//! The builtins that the compiler links into the modules it emits: the
//! arithmetic, the text and the hash of a float, the functions of `math`,
//! the hash of a `str`, and the properties of a code point.
//!
//! A builtin takes numbers, or bytes at an address in linear memory, and
//! returns numbers or writes bytes there. It gives the result of CPython, and
//! a value that the emitted code turns into an exception when CPython raises
//! one. It knows nothing of GC values, and it raises nothing itself.
//!
//! Every function here has to be free of panics. The test of the `.wasm`
//! rejects an `unreachable`, which is where a panic would go.

#![cfg_attr(target_arch = "wasm32", no_std)]

#[cfg(target_arch = "wasm32")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

mod buffer;
mod div;
mod gamma;
pub mod hash;
mod limits;
mod log;
mod math;
mod nan;
mod pow;
mod repr;
mod round;
mod tanh;
pub mod unicode;

pub use div::{floor_div, fmod, modulo};
pub use gamma::{gamma, lgamma};
pub use limits::DIGITS_TEXT_MAX;
pub use log::log;
pub use pow::{exp, exp2, pow};
pub use repr::{REPR_MAX, repr};
pub use round::{digits, round};
pub use tanh::tanh;

/// The `float` of the `len` bytes of ASCII at `text`, which have the form of
/// a float of Python without underscores: a sign, then digits with a point
/// and an exponent, or `inf`, `infinity` or `nan` in any case. A text of
/// another form gives a NaN.
///
/// # Safety
///
/// `text` has to point to `len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn f64_parse(text: *const u8, len: usize) -> f64 {
    let text = unsafe { core::slice::from_raw_parts(text, len) };
    fast_float2::parse(text).unwrap_or(f64::NAN)
}
