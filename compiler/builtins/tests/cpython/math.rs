use builtins::{exp, exp2, gamma, lgamma, log, tanh};

use crate::common::{SplitMix64, assert_same_by, cpython, show};

/// Compares `math.exp` with CPython on special values, integers, short
/// decimals, values near 0 and random values in and out of range.
#[test]
fn exp_matches_cpython() {
    let mut random = SplitMix64(1);
    let mut values = specials();
    for _ in 0..200_000 {
        values.push((random.next() % 1501) as f64 - 750.0);
        values.push((random.next() % 2_000_000) as f64 / 1000.0 - 1000.0);
        values.push(((random.next() % 2_000_000) as f64 - 1e6) * 1e-12);
        values.push(random.uniform(-746.0, 710.0));
        values.push(f64::from_bits(random.next()));
    }
    compare("exp", exp, true, (|_| false, 0), &values);
}

/// Compares `math.exp2` with CPython on special values, integers, short
/// decimals, values near 0 and random values in and out of range.
#[test]
fn exp2_matches_cpython() {
    let mut random = SplitMix64(3);
    let mut values = specials();
    for _ in 0..200_000 {
        values.push((random.next() % 2201) as f64 - 1100.0);
        values.push((random.next() % 2_200_000) as f64 / 1000.0 - 1100.0);
        values.push(((random.next() % 2_000_000) as f64 - 1e6) * 1e-12);
        values.push(random.uniform(-1080.0, 1030.0));
        values.push(f64::from_bits(random.next()));
    }
    compare("exp2", exp2, true, (|_| false, 0), &values);
}

/// Compares `math.log` with CPython on special values, integers, short
/// decimals, values near 1 and random positive values.
#[test]
fn log_matches_cpython() {
    let mut random = SplitMix64(2);
    let mut values = specials();
    for _ in 0..200_000 {
        values.push((random.next() % 1_000_000) as f64);
        values.push((random.next() % 1_000_000) as f64 / 1000.0);
        values.push(1.0 + ((random.next() % 2_000_000) as f64 - 1e6) * 1e-7);
        values.push(random.uniform(0.9, 1.1));
        values.push(f64::from_bits(random.next() >> 1));
    }
    compare("log", log, false, (|_| false, 0), &values);
}

/// Compares `math.tanh` with CPython on special values, short decimals,
/// values near 0 and 1 and random values in and out of the range where
/// `tanh` is not 1. Below 1 the port calls the `expm1` of the `libm` crate,
/// which differs from the `expm1` of glibc in the last bit, and `-t / (t + 2)`
/// makes that difference up to 3 ulps.
#[test]
fn tanh_matches_cpython() {
    let mut random = SplitMix64(4);
    let mut values = specials();
    for _ in 0..200_000 {
        values.push((random.next() % 50_000) as f64 / 1000.0 - 25.0);
        values.push(((random.next() % 2_000_000) as f64 - 1e6) * 1e-12);
        values.push(random.uniform(-1.1, 1.1));
        values.push(random.uniform(-23.0, 23.0));
        values.push(f64::from_bits(random.next()));
    }
    compare("tanh", tanh, false, (|x| x.abs() < 1.0, 3), &values);
}

/// Compares `math.gamma` with CPython on special values, integers, short
/// decimals, values near the poles and random values in and out of range.
/// Below 0 the port calls the `sin` and `cos` of the `libm` crate, which
/// differ from those of glibc in the last bit, and the result can differ by
/// up to 4 ulps there.
#[test]
fn gamma_matches_cpython() {
    compare("gamma", gamma, true, (|x| x < 0.0, 4), &gamma_values(5));
}

/// Compares `math.lgamma` with CPython on the values of `gamma`. Below 0
/// the difference in `sin` and `cos` that `gamma` has is up to 32 ulps,
/// because `lgamma` crosses 0 there and a result near 0 has small ulps.
#[test]
fn lgamma_matches_cpython() {
    compare("lgamma", lgamma, true, (|x| x < 0.0, 32), &gamma_values(6));
}

fn gamma_values(seed: u64) -> Vec<f64> {
    let mut random = SplitMix64(seed);
    let mut values = specials();
    for _ in 0..40_000 {
        values.push((random.next() % 401) as f64 - 200.0);
        values.push((random.next() % 400_000) as f64 / 1000.0 - 200.0);
        values.push(
            ((random.next() % 400) as f64 - 200.0)
                + ((random.next() % 2001) as f64 - 1000.0) * 1e-9,
        );
        values.push(random.uniform(-190.0, 180.0));
        values.push(f64::from_bits(random.next()));
    }
    values
}

/// Compares `f` with `math.<name>` of CPython at each of `values`. A
/// result that CPython gives as an error has to be the one that the
/// emitted code turns into that error, by the rule of `math_1` in CPython.
/// With `ulps` as `(near, n)`, a result at an `x` where `near(x)` holds can
/// differ from CPython by up to `n` ulps.
fn compare(
    name: &str,
    f: fn(f64) -> f64,
    can_overflow: bool,
    ulps: (fn(f64) -> bool, u64),
    values: &[f64],
) {
    let input: String = values
        .iter()
        .map(|x| format!("{:x}\n", x.to_bits()))
        .collect();
    let script = format!(
        "import math, sys, struct\n\
                 for line in sys.stdin:\n    \
                     x = struct.unpack('<d', struct.pack('<Q', int(line, 16)))[0]\n    \
                     try:\n        \
                         print(repr(math.{name}(x)))\n    \
                     except Exception as e:\n        \
                         print(type(e).__name__)"
    );
    let want = cpython(&script, input);
    let got = |&x: &f64| {
        let r = f(x);
        if r.is_nan() && !x.is_nan() {
            "ValueError".into()
        } else if r.is_infinite() && x.is_finite() {
            if can_overflow {
                "OverflowError"
            } else {
                "ValueError"
            }
            .into()
        } else {
            show(r)
        }
    };
    let (near, max) = ulps;
    assert_same_by(
        values,
        &want,
        got,
        |x| format!("{name}({x:?})"),
        |&x, got, want| got == want || near(x) && ulps_apart(got, want) <= max,
    );
}

/// The distance in ulps between the floats with reprs `a` and `b`, or
/// `u64::MAX` if one of them is not a float.
fn ulps_apart(a: &str, b: &str) -> u64 {
    match (a.parse::<f64>(), b.parse::<f64>()) {
        (Ok(a), Ok(b)) if a.is_sign_negative() == b.is_sign_negative() => {
            a.to_bits().abs_diff(b.to_bits())
        }
        _ => u64::MAX,
    }
}

fn specials() -> Vec<f64> {
    let specials = [
        0.0,
        f64::INFINITY,
        f64::NAN,
        5e-324,
        1e-310,
        f64::MIN_POSITIVE,
        f64::MAX,
        f64::EPSILON,
        1e-300,
        0.1,
        0.5,
        1.0,
        1.0 + f64::EPSILON,
        1.0 - f64::EPSILON / 2.0,
        2.0,
        3.0,
        10.0,
        100.0,
        512.0,
        700.0,
        709.782712893384,
        709.7827128933841,
        708.3964185322641,
        745.1332191019411,
        745.1332191019412,
        1024.0,
        1e300,
    ];
    specials.iter().flat_map(|&x| [x, -x]).collect()
}
