//! The functions of `math`. The ones that `unary!` takes from the `libm`
//! crate, and `atan2`, can differ in the last bit from the libm of glibc,
//! which CPython calls. The ones of `exp`, `exp2`, `log`, `tanh`, `gamma` and
//! `lgamma` are ports of what CPython calls, in modules of their own, and the
//! other functions here are exact.

use crate::div::fmod;
use crate::gamma::{gamma, lgamma};
use crate::log::log;
use crate::nan::first_nan;
use crate::pow::{exp, exp2};
use crate::tanh::tanh;

macro_rules! unary {
    ($($export:ident = $func:path;)*) => {
        $(
            #[unsafe(no_mangle)]
            pub extern "C" fn $export(x: f64) -> f64 {
                first_nan([x]).unwrap_or_else(|| $func(x))
            }
        )*
    };
}

unary! {
    f64_exp = exp;
    f64_exp2 = exp2;
    f64_log = log;
    f64_tanh = tanh;
    f64_gamma = gamma;
    f64_lgamma = lgamma;
    f64_expm1 = libm::expm1;
    f64_log2 = libm::log2;
    f64_log10 = libm::log10;
    f64_log1p = libm::log1p;
    f64_sin = libm::sin;
    f64_cos = libm::cos;
    f64_tan = libm::tan;
    f64_asin = libm::asin;
    f64_acos = libm::acos;
    f64_atan = libm::atan;
    f64_sinh = libm::sinh;
    f64_cosh = libm::cosh;
    f64_asinh = libm::asinh;
    f64_acosh = libm::acosh;
    f64_atanh = libm::atanh;
    f64_cbrt = libm::cbrt;
    f64_erf = libm::erf;
    f64_erfc = libm::erfc;
}

#[unsafe(no_mangle)]
pub extern "C" fn f64_nextafter(x: f64, y: f64) -> f64 {
    first_nan([y, x]).unwrap_or_else(|| libm::nextafter(x, y))
}

/// `math.ulp(x)`, as `math_ulp` of CPython computes it. The notice of
/// CPython is in `NOTICE`.
#[unsafe(no_mangle)]
pub extern "C" fn f64_ulp(x: f64) -> f64 {
    if x.is_nan() {
        return x;
    }
    let x = libm::fabs(x);
    if x.is_infinite() {
        return x;
    }
    let next = libm::nextafter(x, f64::INFINITY);
    if next.is_infinite() {
        // The greatest float has no next one, so its ulp is the gap below.
        return x - libm::nextafter(x, -f64::INFINITY);
    }
    next - x
}

#[unsafe(no_mangle)]
pub extern "C" fn f64_ldexp(x: f64, i: i32) -> f64 {
    libm::ldexp(x, i)
}

/// `math.remainder(x, y)`, as `m_remainder` of CPython computes it. The
/// result is exact, and a tie goes to the even multiple of `y`. A `y` of 0
/// and an infinite `x` give nan. The notice of CPython is in `NOTICE`.
#[unsafe(no_mangle)]
pub extern "C" fn f64_remainder(x: f64, y: f64) -> f64 {
    if x.is_finite() && y.is_finite() {
        if y == 0.0 {
            return f64::NAN;
        }
        let (absx, absy) = (libm::fabs(x), libm::fabs(y));
        let m = fmod(absx, absy);
        let c = absy - m;
        let r = if m < c {
            m
        } else if m > c {
            -c
        } else {
            // A tie. `absx - m` is an exact multiple of `absy`, and the
            // `fmod` tells whether half of it is an odd multiple.
            m - 2.0 * fmod(0.5 * (absx - m), absy)
        };
        return libm::copysign(1.0, x) * r;
    }
    if let Some(nan) = first_nan([x, y]) {
        return nan;
    }
    if x.is_infinite() {
        return f64::NAN;
    }
    x
}

#[unsafe(no_mangle)]
pub extern "C" fn f64_fma(x: f64, y: f64, z: f64) -> f64 {
    first_nan([y, x, z]).unwrap_or_else(|| libm::fma(x, y, z))
}

#[unsafe(no_mangle)]
pub extern "C" fn f64_atan2(y: f64, x: f64) -> f64 {
    // `m_atan2` of CPython gives its own nan, whose sign is clear.
    if x.is_nan() || y.is_nan() {
        return f64::NAN;
    }
    libm::atan2(y, x)
}
