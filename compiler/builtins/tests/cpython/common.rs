//! What the comparisons with CPython share.

use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::Once;

use builtins::{REPR_MAX, repr};

/// The lines that CPython 3.13 prints for `script`, which reads `input` from
/// the standard input. The key of the hash of a `str` is the one of
/// `PYTHONHASHSEED=0`.
pub fn cpython(script: &str, input: String) -> Vec<String> {
    static VERSION: Once = Once::new();
    VERSION.call_once(|| {
        let version = run(
            "import sys; print('%d.%d' % sys.version_info[:2])",
            String::new(),
        );
        assert_eq!(version, ["3.13"], "the version of $PYTHON");
    });
    run(script, input)
}

fn run(script: &str, input: String) -> Vec<String> {
    let mut python = Command::new(std::env::var("PYTHON").unwrap_or_else(|_| "python3".into()))
        .args(["-c", script])
        .env("PYTHONHASHSEED", "0")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("python3 should run");
    let mut stdin = python.stdin.take().expect("stdin is piped");
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
    let output = python.wait_with_output().expect("python3 should finish");
    let written = writer.join().expect("the writer should not panic");
    assert!(
        output.status.success(),
        "python3 gives {}:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    written.expect("python3 should read");
    String::from_utf8(output.stdout)
        .expect("the lines are ASCII")
        .lines()
        .map(str::to_owned)
        .collect()
}

/// Asserts that `got` gives the line of `want` for each of `cases`, and
/// shows the first cases that differ, as `label` writes them.
pub fn assert_same<C>(
    cases: &[C],
    want: &[String],
    got: impl Fn(&C) -> String,
    label: impl Fn(&C) -> String,
) {
    assert_same_by(cases, want, got, label, |_, got, want| got == want);
}

/// [`assert_same`], where `same` tells whether the text that a case gives is
/// the one that CPython wants.
pub fn assert_same_by<C>(
    cases: &[C],
    want: &[String],
    got: impl Fn(&C) -> String,
    label: impl Fn(&C) -> String,
    same: impl Fn(&C, &str, &str) -> bool,
) {
    assert_eq!(cases.len(), want.len(), "one line per case");
    let mismatches: Vec<String> = (cases.iter().zip(want))
        .filter_map(|(case, want)| {
            let got = got(case);
            (!same(case, &got, want)).then(|| format!("{}: {got} != {want}", label(case)))
        })
        .collect();
    let first = mismatches.get(..20).unwrap_or(&mismatches);
    assert!(
        mismatches.is_empty(),
        "{} mismatches:\n{}",
        mismatches.len(),
        first.join("\n")
    );
}

/// The `repr` of `f`.
pub fn show(f: f64) -> String {
    let mut out = [0; REPR_MAX];
    let len = repr(f, &mut out);
    String::from_utf8_lossy(out.get(..len).expect("len fits")).into_owned()
}

/// A generator of random numbers, the same ones for the same seed.
pub struct SplitMix64(pub u64);

impl SplitMix64 {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }

    /// A float in `[low, high)`.
    pub fn uniform(&mut self, low: f64, high: f64) -> f64 {
        low + (self.next() >> 11) as f64 / (1u64 << 53) as f64 * (high - low)
    }
}
