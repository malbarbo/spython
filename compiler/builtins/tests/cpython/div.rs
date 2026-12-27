use builtins::{floor_div, fmod, modulo};

use crate::common::{SplitMix64, assert_same, cpython, show};

/// Compares `//` and `%` with CPython on pairs of special values, of small
/// numbers, of short decimals and of random bits, with every combination of
/// signs.
#[test]
fn floor_div_and_modulo_match_cpython() {
    let pairs = pairs();
    let input: String = pairs
        .iter()
        .map(|(a, b)| format!("{:x} {:x}\n", a.to_bits(), b.to_bits()))
        .collect();
    let want = cpython(
        "import sys, struct\n\
             f = lambda h: struct.unpack('<d', struct.pack('<Q', int(h, 16)))[0]\n\
             for line in sys.stdin:\n    \
                 a, b = map(f, line.split())\n    \
                 print(repr(a // b), repr(a % b))",
        input,
    );
    let got = |&(a, b): &(f64, f64)| format!("{} {}", show(floor_div(a, b)), show(modulo(a, b)));
    assert_same(&pairs, &want, got, |(a, b)| format!("{a:?} {b:?}"));
}

/// Compares the port of `fmod` with the `%` of Rust, which calls the `fmod`
/// of the platform, also on a divisor of 0.
#[test]
fn fmod_matches_the_platform() {
    let mut pairs = pairs();
    pairs.extend([(1.0, 0.0), (-1.0, -0.0), (f64::NAN, 0.0), (0.0, 0.0)]);
    for (a, b) in pairs {
        let (got, want) = (fmod(a, b), a % b);
        assert!(
            got.to_bits() == want.to_bits() || (got.is_nan() && want.is_nan()),
            "fmod({a:?}, {b:?}) = {got:?}, not {want:?}"
        );
    }
}

fn pairs() -> Vec<(f64, f64)> {
    let specials = [
        0.0,
        f64::INFINITY,
        f64::NAN,
        5e-324,
        f64::MIN_POSITIVE,
        f64::MAX,
        f64::EPSILON,
        1e-300,
        1e300,
        0.1,
        0.5,
        1.0,
        1.5,
        2.0,
        3.0,
        7.5,
        10.0,
        1e16,
        9007199254740993.0,
        1073741823.0,
    ];
    let mut values: Vec<f64> = specials.iter().flat_map(|&x| [x, -x]).collect();
    let mut random = SplitMix64(1);
    for _ in 0..40 {
        let mantissa = random.next() % 100_000;
        let exp = (random.next() % 13) as i32 - 6;
        let x = format!("{mantissa}e{exp}").parse::<f64>().expect("a float");
        values.extend([x, -x]);
    }
    let mut pairs: Vec<(f64, f64)> = values
        .iter()
        .flat_map(|&a| values.iter().map(move |&b| (a, b)))
        .collect();
    for _ in 0..100_000 {
        pairs.push((f64::from_bits(random.next()), f64::from_bits(random.next())));
    }
    pairs.retain(|&(_, b)| b != 0.0);
    pairs
}
