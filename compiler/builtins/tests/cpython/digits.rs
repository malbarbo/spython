use std::io::Write;
use std::process::{Command, Stdio};

use builtins::{DIGITS_TEXT_MAX, digits};

/// Compares the digits of a float with the ones that CPython writes with
/// `repr`, with `format(x, '.{n-1}e')` for mode 2 and with
/// `format(x, '.{n}f')` for mode 3, on special values, short decimals with
/// their ties, subnormals, values near the largest float and random bits.
#[test]
fn digits_match_cpython() {
    let cases = cases();
    let input: String = cases
        .iter()
        .map(|(x, mode, n)| format!("{:x} {mode} {n}\n", x.to_bits()))
        .collect();
    let mut python = Command::new(std::env::var("PYTHON").unwrap_or_else(|_| "python3".into()))
        .args(["-c", SCRIPT])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("python3 should run");
    let mut stdin = python.stdin.take().expect("stdin is piped");
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
    let output = python.wait_with_output().expect("python3 should finish");
    writer
        .join()
        .expect("the writer should not panic")
        .expect("python3 should read");
    let expected = String::from_utf8(output.stdout).expect("the digits are ASCII");

    let mut lines = expected.lines();
    let mut mismatches = Vec::new();
    for &(x, mode, n) in &cases {
        let mut out = [0; DIGITS_TEXT_MAX];
        let len = digits(x, mode, n, &mut out);
        let got = String::from_utf8_lossy(out.get(..len).expect("len fits"));
        let want = lines.next().expect("one line per case");
        if got != want {
            mismatches.push(format!("digits({x:?}, {mode}, {n}): {got} != {want}"));
        }
    }
    assert_eq!(lines.next(), None);
    assert!(
        mismatches.is_empty(),
        "{} mismatches:\n{}",
        mismatches.len(),
        mismatches
            .iter()
            .take(20)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// Reads the digits and the place of the point back from what CPython
/// writes. A value that rounds to nothing in mode 3 has the place `-n`.
const SCRIPT: &str = "\
import sys, struct
f = lambda h: abs(struct.unpack('<d', struct.pack('<Q', int(h, 16)))[0])
for line in sys.stdin:
    h, mode, n = line.split()
    x, mode, n = f(h), int(mode), int(n)
    if x == 0:
        print('0e1')
        continue
    if mode == 3:
        whole, _, fraction = format(x, f'.{n}f').partition('.')
        text = (whole + fraction).lstrip('0')
        point = len(whole) - (len(whole + fraction) - len(text))
        text = text.rstrip('0')
        print(f'{text}e{point if text else -n}')
        continue
    s = repr(x) if mode == 0 else format(x, f'.{max(n, 1) - 1}e')
    mantissa, _, exp = s.partition('e')
    whole, _, fraction = mantissa.partition('.')
    text = (whole + fraction).lstrip('0')
    point = len(whole) - (len(whole + fraction) - len(text)) + int(exp or 0)
    print(f\"{text.rstrip('0')}e{point}\")
";

fn cases() -> Vec<(f64, i32, i32)> {
    let specials = [
        0.0,
        5e-324,
        1e-323,
        1e-310,
        f64::MIN_POSITIVE,
        f64::MAX,
        9.5e307,
        f64::EPSILON,
        0.5,
        1.5,
        2.5,
        0.125,
        0.375,
        2.675,
        9.995,
        99.5,
        0.0001,
        1e16,
        1e22,
        123456789.0,
    ];
    let places = [0, 1, 2, 3, 5, 6, 16, 17, 20, 50, 400, 1100];
    let mut cases = Vec::new();
    for &x in &specials {
        for &n in &places {
            cases.push((x, 2, n));
            cases.push((-x, 3, n));
        }
        cases.push((x, 0, 0));
    }
    let mut random = SplitMix64(7);
    for _ in 0..3000 {
        // Short decimals and their ties, as in `f'{0.125:.2f}'`.
        let at = (random.next() % 6) as i32;
        let x = format!("{}e-{at}", random.next() % 10_000_000)
            .parse::<f64>()
            .expect("a float");
        cases.push((x, 3, at - 1 - (random.next() % 2) as i32));
        cases.push((x, 2, 1 + (random.next() % 8) as i32));
        // Random bits, finite ones only.
        let x = f64::from_bits(random.next() & !(1 << 62));
        cases.push((x, 0, 0));
        cases.push((x, 2, 1 + (random.next() % 20) as i32));
        let exp = x.abs().log10().floor() as i32;
        cases.push((x, 3, (-exp + (random.next() % 30) as i32 - 5).max(0)));
        // Subnormals.
        let x = f64::from_bits(random.next() % (1 << 54));
        cases.push((x, 3, 300 + (random.next() % 30) as i32));
    }
    cases.retain(|&(_, mode, n)| mode == 0 || n >= 0);
    cases
}

struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
}
