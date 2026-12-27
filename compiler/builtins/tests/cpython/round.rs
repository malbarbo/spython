use builtins::round;

use crate::common::{SplitMix64, assert_same, cpython, show};

/// Compares `round(x, n)` with CPython on special values, short decimals
/// with their ties, integers, subnormals, values near the largest float
/// and random bits, each with numbers of digits around where it rounds.
/// Where CPython raises `OverflowError`, the result has to be the infinity
/// that the emitted code turns into the error.
#[test]
fn round_matches_cpython() {
    let cases = cases();
    let input: String = cases
        .iter()
        .map(|(x, n)| format!("{:x} {n}\n", x.to_bits()))
        .collect();
    let want = cpython(
        "import sys, struct\n\
             f = lambda h: struct.unpack('<d', struct.pack('<Q', int(h, 16)))[0]\n\
             for line in sys.stdin:\n    \
                 x, n = line.split()\n    \
                 try:\n        \
                     print(repr(round(f(x), int(n))))\n    \
                 except Exception as e:\n        \
                     print(type(e).__name__)",
        input,
    );
    assert_same(
        &cases,
        &want,
        |&(x, n)| outcome(x, n),
        |(x, n)| format!("round({x:?}, {n})"),
    );
}

/// What the emitted code gives for `round(x, n)`. An infinite result of a
/// finite value is an error.
fn outcome(x: f64, n: i32) -> String {
    let r = round(x, n);
    if x.is_finite() && r.is_infinite() {
        "OverflowError".into()
    } else {
        show(r)
    }
}

fn cases() -> Vec<(f64, i32)> {
    let specials = [
        0.0,
        f64::INFINITY,
        f64::NAN,
        5e-324,
        1e-323,
        2.5e-323,
        1e-310,
        f64::MIN_POSITIVE,
        f64::MAX,
        1.7976931348623157e308 / 2.0,
        9.5e307,
        f64::EPSILON,
        0.5,
        1.5,
        2.5,
        2.675,
        0.125,
        0.375,
        1e15 + 0.5,
        4503599627370495.5,
        9007199254740993.0,
        1e22,
        5e22,
        1e300,
    ];
    let digits = [
        -400, -309, -308, -307, -305, -300, -23, -22, -16, -3, -2, -1, 0, 1, 2, 3, 15, 16, 17, 300,
        307, 308, 309, 320, 322, 323, 324, 400,
    ];
    let mut cases: Vec<(f64, i32)> = specials
        .iter()
        .flat_map(|&x| [x, -x])
        .flat_map(|x| digits.iter().map(move |&n| (x, n)))
        .collect();
    let mut random = SplitMix64(1);
    for _ in 0..4000 {
        // Short decimals and their ties, as in `round(2.675, 2)`.
        let places = (random.next() % 6) as i32;
        let x = format!("{}e-{places}", random.next() % 10_000_000)
            .parse::<f64>()
            .expect("a float");
        let n = places - 1 - (random.next() % 3) as i32;
        cases.push((x, n));
        cases.push((-x, n));
        // Ties of `int` values, as in `round(25.0, -1)`.
        let x = (random.next() % 2_000_000) as f64 - 1e6;
        cases.push((x, -((random.next() % 7) as i32)));
        // Random bits, with digits near the first one.
        let x = f64::from_bits(random.next());
        let exp = if x.is_finite() && x != 0.0 {
            x.abs().log10().floor() as i32
        } else {
            0
        };
        let n = -exp + (random.next() % 40) as i32 - 20;
        cases.push((x, n));
        // Subnormals and tiny normals.
        let x = f64::from_bits(random.next() % (1 << 54));
        cases.push((x, 300 + (random.next() % 26) as i32));
        // Near the largest float.
        let x = f64::from_bits(0x7fef_ffff_ffff_ffff - random.next() % (1 << 48));
        cases.push((x, -300 - (random.next() % 10) as i32));
    }
    cases
}
