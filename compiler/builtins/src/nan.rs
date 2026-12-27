//! The nan that a function gives back.

/// The first nan of `args`, which are in the order in which the C of
/// CPython looks for one. The arithmetic of wasm leaves the sign of a nan
/// open, so a function returns this one instead.
pub fn first_nan<const N: usize>(args: [f64; N]) -> Option<f64> {
    args.into_iter().find(|arg| arg.is_nan())
}
