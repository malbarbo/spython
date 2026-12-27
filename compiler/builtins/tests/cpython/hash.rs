use crate::common::{SplitMix64, assert_same, cpython};

/// Compares the hash of a float with CPython on special values, every
/// power of 2 and of 10, integers, short decimals and random bits.
#[test]
fn the_hash_of_a_float_matches_cpython() {
    let floats = floats();
    let input = floats
        .iter()
        .map(|f| format!("{:x}\n", f.to_bits()))
        .collect();
    let want = cpython(
        "import sys, struct\n\
         for line in sys.stdin:\n    \
             print(hash(struct.unpack('<d', struct.pack('<Q', int(line, 16)))[0]))",
        input,
    );
    assert_same(
        &floats,
        &want,
        |&f| builtins::hash::float(f).to_string(),
        |f| format!("{:x}", f.to_bits()),
    );
}

/// CPython takes the hash of a NaN from the address of the object.
#[test]
fn the_hash_of_a_nan_is_0() {
    assert_eq!(builtins::hash::float(f64::NAN), 0);
    assert_eq!(builtins::hash::float(-f64::NAN), 0);
}

fn floats() -> Vec<f64> {
    let mut floats = vec![
        0.0,
        -0.0,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::MIN_POSITIVE,
        f64::MAX,
        f64::MIN,
        f64::EPSILON,
        5e-324,
        -1.0,
        -2.0,
        0.5,
        1.5,
        -2.5e-7,
        0.1 + 0.2,
        2305843009213693951.0,
        2305843009213693952.0,
        -2305843009213693952.0,
        123456789012345678.0,
    ];
    floats.extend((-1074..1024).map(|e| 2f64.powi(e)));
    floats.extend((-1074..1024).map(|e| -(2f64.powi(e))));
    floats.extend((-324..309).map(|e| format!("1e{e}").parse::<f64>().expect("a float")));
    let mut random = SplitMix64(1);
    for _ in 0..50_000 {
        let f = f64::from_bits(random.next());
        if !f.is_nan() {
            floats.push(f);
        }
    }
    for _ in 0..20_000 {
        let digits = random.next() % 20;
        let n = (random.next() % 10u64.pow(digits as u32)) as f64;
        floats.push(if random.next().is_multiple_of(2) {
            n
        } else {
            -n
        });
    }
    for _ in 0..20_000 {
        let digits = random.next() % 17 + 1;
        let mantissa = random.next() % 10u64.pow(digits as u32);
        let exp = (random.next() % 61) as i32 - 30;
        floats.push(format!("{mantissa}e{exp}").parse::<f64>().expect("a float"));
    }
    floats
}

/// Compares the hash of a `str` with CPython on `str`s of 1, 2 and 4 bytes
/// per code point, of each length up to 40, which covers each length of
/// the last block of SipHash.
#[test]
fn the_hash_of_a_str_matches_cpython() {
    let mut random = SplitMix64(2);
    let mut strs = vec![String::new(), "a".to_owned(), "it's".to_owned()];
    for max in [0x7f, 0xff, 0xffff, 0x10ffff] {
        for len in 0..40 {
            let s: String = (0..len)
                .filter_map(|_| char::from_u32((random.next() % (max + 1)) as u32))
                .collect();
            strs.push(s);
        }
    }
    let label = |s: &String| {
        let points: Vec<String> = s.chars().map(|c| format!("{:x}", c as u32)).collect();
        points.join(" ")
    };
    let want = cpython(
        "import sys\n\
         for line in sys.stdin:\n    \
             print(hash(''.join(chr(int(c, 16)) for c in line.split())))",
        strs.iter().map(|s| label(s) + "\n").collect(),
    );
    let hash = |s: &String| builtins::hash::str(s.chars().map(|c| c as u32)).to_string();
    assert_same(&strs, &want, hash, label);
}
