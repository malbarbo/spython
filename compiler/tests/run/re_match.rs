//! The engine of the regular expressions of the prelude, which runs in
//! CPython on the code of CPython and has to match as `_sre` does.

use super::re_script_passes;

#[test]
fn the_prelude_matches_a_pattern_as_cpython() {
    re_script_passes("re_match", "match_codes.py");
}
