//! The engine of the regular expressions of the prelude, which runs in
//! CPython on the code of CPython and has to match as `_sre` does.

use std::path::Path;

use super::{cpython_command, path, python_output};

#[test]
fn the_prelude_matches_a_pattern_as_cpython() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let work = path("re_match", "dir");
    std::fs::create_dir_all(&work).expect("the directory of the package");
    let mut command = cpython_command();
    command
        .arg("-I")
        .arg(dir.join("tests/re/match_codes.py"))
        .arg(dir.join("prelude/python"))
        .arg(&work);
    let output = python_output(command);
    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
