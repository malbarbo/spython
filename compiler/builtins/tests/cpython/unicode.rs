use builtins::unicode::{
    str_decimal_value, str_fold_at, str_is_alpha, str_is_case_ignorable, str_is_cased,
    str_is_decimal, str_is_digit, str_is_lowercase, str_is_numeric, str_is_printable,
    str_is_uppercase, str_is_xid_continue, str_is_xid_start, str_lower_at, str_title_at,
    str_upper_at,
};

use crate::common::{assert_same, cpython};

/// Every code point, as `chr` of CPython takes them.
fn code_points() -> Vec<u32> {
    (0..0x11_0000).collect()
}

fn label(cp: &u32) -> String {
    format!("U+{cp:04X}")
}

/// Compares `property` with `expression` of CPython, which reads the `str`
/// `c` of a code point, on every code point.
fn same_as_cpython(property: extern "C" fn(u32) -> u32, expression: &str) {
    let program = format!(
        "import sys\n\
         sys.stdout.write('\\n'.join('1' if {expression} else '0' \
         for c in map(chr, range(0x110000))))"
    );
    let want = cpython(&program, String::new());
    assert_same(&code_points(), &want, |&cp| property(cp).to_string(), label);
}

#[test]
fn is_printable_matches_cpython() {
    same_as_cpython(str_is_printable, "c.isprintable()");
}

/// Compares `mapping` with `method` of `str` of CPython on every code
/// point, where `mapping` gives each code point of the result, and -1 after
/// the last one.
fn same_mapping_as_cpython(mapping: extern "C" fn(u32, u32) -> i32, method: &str) {
    let program = format!(
        "import sys\n\
         sys.stdout.write('\\n'.join(' '.join(str(ord(x)) for x in chr(c).{method}()) \
         for c in range(0x110000)))"
    );
    let want = cpython(&program, String::new());
    let got = |&cp: &u32| {
        let mapped: Vec<String> = (0..4)
            .map(|i| mapping(cp, i))
            .take_while(|to| *to >= 0)
            .map(|to| to.to_string())
            .collect();
        mapped.join(" ")
    };
    assert_same(&code_points(), &want, got, label);
}

#[test]
fn upper_matches_cpython() {
    same_mapping_as_cpython(str_upper_at, "upper");
}

#[test]
fn lower_matches_cpython() {
    same_mapping_as_cpython(str_lower_at, "lower");
}

/// `str.lower` of CPython gives the final sigma for a capital sigma after a
/// code point that is cased and not case ignorable, and after an `a` and a
/// code point that is cased or case ignorable. The two tell whether a code
/// point is case ignorable, and whether one that is not is cased, which is
/// all that `str.lower` asks.
#[test]
fn cased_and_case_ignorable_match_cpython() {
    extern "C" fn cased_alone(cp: u32) -> u32 {
        u32::from(str_is_cased(cp) == 1 && str_is_case_ignorable(cp) == 0)
    }
    extern "C" fn cased_or_ignorable(cp: u32) -> u32 {
        u32::from(str_is_cased(cp) == 1 || str_is_case_ignorable(cp) == 1)
    }
    same_as_cpython(cased_alone, "(c + '\\u03a3').lower().endswith('\\u03c2')");
    same_as_cpython(
        cased_or_ignorable,
        "('a' + c + '\\u03a3').lower().endswith('\\u03c2')",
    );
}

#[test]
fn title_matches_cpython() {
    same_mapping_as_cpython(str_title_at, "title");
}

#[test]
fn is_uppercase_and_is_lowercase_match_cpython() {
    same_as_cpython(str_is_uppercase, "c.isupper()");
    same_as_cpython(str_is_lowercase, "c.islower()");
}

#[test]
fn casefold_matches_cpython() {
    same_mapping_as_cpython(str_fold_at, "casefold");
}

#[test]
fn is_alpha_decimal_digit_and_numeric_match_cpython() {
    same_as_cpython(str_is_alpha, "c.isalpha()");
    same_as_cpython(str_is_decimal, "c.isdecimal()");
    same_as_cpython(str_is_digit, "c.isdigit()");
    same_as_cpython(str_is_numeric, "c.isnumeric()");
}

#[test]
fn xid_start_and_xid_continue_match_cpython() {
    // `_` starts an identifier in Python, but it does not have `XID_Start`.
    same_as_cpython(str_is_xid_start, "c.isidentifier() and c != '_'");
    same_as_cpython(str_is_xid_continue, "('a' + c).isidentifier()");
}

#[test]
fn decimal_value_matches_cpython() {
    let program = "import sys, unicodedata\n\
         sys.stdout.write('\\n'.join(str(unicodedata.decimal(chr(c), -1)) \
         for c in range(0x110000)))";
    let want = cpython(program, String::new());
    assert_same(
        &code_points(),
        &want,
        |&cp| str_decimal_value(cp).to_string(),
        label,
    );
}
