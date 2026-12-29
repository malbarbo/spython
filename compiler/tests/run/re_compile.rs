//! The compiler of the regular expressions of the prelude, which runs in
//! CPython beside the one of CPython and has to give the same code.

use super::prelude_script_passes;

#[test]
fn the_prelude_compiles_a_pattern_as_cpython() {
    prelude_script_passes("re_compile", "compile_codes.py");
}
