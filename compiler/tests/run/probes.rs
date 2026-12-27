//! The probes of slice 7, small programs of one construction each,
//! compared with CPython.

use std::path::{Path, PathBuf};

use engine::Level;

use super::corpus::Outcome::{Differs, PastLimit, Rejected, Unsupported};
use super::corpus::{Outcome, each_file, python_files, run_at};

/// The probes whose outcome is not the output of CPython, each with its
/// outcome and the reason of [`super::corpus::Ran`].
const EXPECTED: &[(&str, Outcome, &str)] = &[
    ("abc", Rejected, "unavailable-module"),
    ("abc_abstract", Rejected, "unavailable-module"),
    ("assert_never", Unsupported, "this statement"),
    (
        "big_int",
        PastLimit,
        "the result of ** does not fit in an int, which goes from -1073741824 to 1073741823",
    ),
    ("callable", Rejected, "dynamic-type"),
    ("callable_ellipsis", Rejected, "dynamic-type"),
    ("cast", Rejected, "unchecked-code"),
    ("cast_lie", Rejected, "unchecked-code"),
    (
        "chained_call_of_overload",
        PastLimit,
        "the wasmgc backend does not support + on a value of the type float",
    ),
    (
        "class_as_callable",
        Unsupported,
        "an argument of this type: <class 'int'>",
    ),
    ("class_in_func", Unsupported, "a class in a function"),
    (
        "class_in_list_of_callables",
        PastLimit,
        "the wasmgc backend does not support a call of a class as a function",
    ),
    (
        "class_in_union_of_callable",
        PastLimit,
        "the wasmgc backend does not support a call of a class as a function",
    ),
    ("constraint_iadd", Rejected, "unsupported-operator"),
    (
        "dataclass_frozen",
        PastLimit,
        "the result -6644214454873602895 does not fit in an int, which goes from -1073741824 to 1073741823",
    ),
    ("dc_asdict", Rejected, "dynamic-type"),
    ("decorator_func", Unsupported, "this def"),
    ("dict_get_key", Rejected, "no-matching-overload"),
    (
        "dict_item_of_object",
        Unsupported,
        "len of this type: Unknown & list[Unknown]",
    ),
    ("e_bool_of_list", Rejected, "dynamic-type"),
    (
        "e_hash_str",
        PastLimit,
        "the result 4644417185603328019 does not fit in an int, which goes from -1073741824 to 1073741823",
    ),
    ("e_id_eq", Rejected, "dynamic-type"),
    ("e_set_pop", Unsupported, "a call of this method"),
    (
        "enum_mixed",
        Unsupported,
        "an Enum with values of two types",
    ),
    // CPython has one object for the two sets.
    ("equal_set_constants", Differs, ""),
    ("exc_args", Rejected, "dynamic-type"),
    ("exc_note", Unsupported, "a call of this method"),
    (
        "exec_accepted",
        Unsupported,
        "a call of a function that the module does not define",
    ),
    (
        "fact13",
        PastLimit,
        "the result 6227020800 does not fit in an int, which goes from -1073741824 to 1073741823",
    ),
    ("field_builtin", Unsupported, "a field of this type"),
    (
        "field_function_keyword",
        Unsupported,
        "a call of a function value with these arguments",
    ),
    ("field_narrowed_past_call", Unsupported, "this expression"),
    (
        "field_none_after_test",
        PastLimit,
        "the field 'xs' changed after the test that narrowed its type",
    ),
    (
        "format_runtime_attr",
        Unsupported,
        "str.format with a template that is not a literal",
    ),
    (
        "function_value_keyword_only",
        Unsupported,
        "a call of a function value with these arguments",
    ),
    ("future_ann", Rejected, "unavailable-module"),
    (
        "generator_of_never",
        Unsupported,
        "a variable of this type: Never",
    ),
    ("generic_class_alias", Unsupported, "a type as a value"),
    (
        "generic_class_static",
        Unsupported,
        "a class with type arguments as a value",
    ),
    (
        "generic_named_tuple",
        Unsupported,
        "an argument of this type: P[Literal[1], Literal[\"a\"]]",
    ),
    (
        "hash_of_tuple",
        PastLimit,
        "the result -3550055125485641917 does not fit in an int, which goes from -1073741824 to 1073741823",
    ),
    ("import_star", Unsupported, "an import of every name"),
    (
        "input_l0",
        Unsupported,
        "a call of a function that the module does not define",
    ),
    (
        "int_big_mult",
        PastLimit,
        "the result 10000000000 does not fit in an int, which goes from -1073741824 to 1073741823",
    ),
    (
        "int_of_union_with_base",
        Unsupported,
        "int of this type: A | B",
    ),
    ("isinstance_generic_field", Unsupported, "this expression"),
    (
        "isinstance_type_var",
        Unsupported,
        "isinstance of an object with int",
    ),
    ("kwargs_unpack", Unsupported, "a parameter with Unpack"),
    ("l0_intpow", Rejected, "invalid-explicit-return"),
    ("l2_match_split", Unsupported, "this statement"),
    ("l2_match_tuple_subject", Unsupported, "this statement"),
    ("lambda_default", Rejected, "dynamic-type"),
    (
        "list_of_builtins",
        Unsupported,
        "a list of this type: list[((obj: Sized, /) -> int) | ([_T](x: SupportsAbs[_T], /) -> _T)]",
    ),
    ("list_of_generators", Rejected, "dynamic-type"),
    ("maketrans", Unsupported, "a call of this function"),
    (
        "mapping_keys_value",
        Unsupported,
        "a method of a value of a Protocol as a value",
    ),
    ("match_dataclass", Unsupported, "this statement"),
    ("match_enum", Unsupported, "this statement"),
    ("match_literal", Unsupported, "this statement"),
    ("match_sequence", Unsupported, "this statement"),
    ("match_str", Unsupported, "this statement"),
    ("match_union_class", Unsupported, "this statement"),
    // An OverflowError, where CPython has no limit.
    ("math_fact_big", Differs, ""),
    ("math_function_value", Unsupported, "this name of math"),
    (
        "method_value_default",
        Unsupported,
        "a method of this kind as a value",
    ),
    (
        "method_value_keyword",
        Unsupported,
        "a call of a function value with these arguments",
    ),
    (
        "multiple_inheritance",
        Unsupported,
        "a class other than a dataclass or an Enum",
    ),
    (
        "narrowed_union_named_tuple",
        PastLimit,
        "the NamedTuple cannot become a tuple of another type",
    ),
    ("nested_class", Unsupported, "this statement in a class"),
    ("none_attr", Rejected, "missing-union-attribute"),
    ("none_attr_2", Rejected, "dynamic-type"),
    ("nonlocal", Unsupported, "this statement"),
    ("o_async", Unsupported, "this def"),
    ("o_bytes", Unsupported, "this expression"),
    (
        "o_compile",
        Unsupported,
        "a call of a function that the module does not define",
    ),
    ("o_complex", Unsupported, "this number"),
    (
        "o_delattr",
        Unsupported,
        "a call of a function that the module does not define",
    ),
    ("o_dict_attr", Rejected, "dynamic-type"),
    (
        "o_dir",
        Unsupported,
        "a call of a function that the module does not define",
    ),
    ("o_encode", Unsupported, "a call of this method"),
    ("o_eval", Rejected, "dynamic-type"),
    ("o_except_star", Unsupported, "except*"),
    ("o_gen_send", Unsupported, "a call of this method"),
    ("o_getattr", Rejected, "dynamic-type"),
    ("o_getattr_default", Rejected, "dynamic-type"),
    ("o_getattr_dunder", Unsupported, "this special method"),
    ("o_globals", Rejected, "dynamic-type"),
    (
        "o_hasattr",
        Unsupported,
        "a call of a function that the module does not define",
    ),
    (
        "o_import",
        Unsupported,
        "a call of a function that the module does not define",
    ),
    ("o_locals", Rejected, "dynamic-type"),
    (
        "o_metaclass",
        Unsupported,
        "a class other than a dataclass or an Enum",
    ),
    ("o_new", Unsupported, "this special method"),
    ("o_open", Rejected, "dynamic-type"),
    (
        "o_redeclare_field",
        Rejected,
        "incompatible-mutable-override",
    ),
    (
        "o_setattr",
        Unsupported,
        "a call of a function that the module does not define",
    ),
    ("o_slots", Rejected, "missing-attribute-annotation"),
    ("o_super_args", Unsupported, "super with arguments"),
    ("o_to_bytes", Unsupported, "a call of this method"),
    ("o_type3", Rejected, "dynamic-type"),
    ("o_vars", Rejected, "dynamic-type"),
    (
        "object_dict_of_int_keys",
        PastLimit,
        "a value is not of the type that the checker gives it",
    ),
    ("object_is_member", Rejected, "is-comparison"),
    ("object_sentinel", Rejected, "is-comparison"),
    (
        "percent_getitem_object",
        Unsupported,
        "% with an object that has __getitem__",
    ),
    (
        "pow_big_l0",
        PastLimit,
        "the result of ** does not fit in an int, which goes from -1073741824 to 1073741823",
    ),
    ("print_func", Unsupported, "print of a function"),
    (
        "protocol_or_of_dicts",
        PastLimit,
        "the wasmgc backend does not support | on these values of the types dict and dict",
    ),
    ("reduce_like_any_lambda", Rejected, "dynamic-type"),
    ("sentinel", Rejected, "is-comparison"),
    ("slice_obj", Rejected, "dynamic-type"),
    ("stopiter_value", Rejected, "dynamic-type"),
    ("translate_list", Unsupported, "an argument of this type"),
    ("tuple_union_order", Rejected, "unsupported-operator"),
    ("type_checking", Rejected, "unchecked-code"),
    (
        "type_var_call",
        Unsupported,
        "a call of a value of this type: type[T@f]",
    ),
    ("type_var_field", Unsupported, "a field of this type"),
    (
        "type_var_isinstance",
        Unsupported,
        "isinstance with this class",
    ),
    ("typing_counter", Rejected, "not-callable"),
    ("typing_defaultdict", Rejected, "not-callable"),
    ("typing_deque", Rejected, "not-callable"),
    ("unannot_list_attr", Rejected, "dynamic-type"),
    (
        "unpack_generator_nested",
        Unsupported,
        "an unpacking of a value of this type",
    ),
    (
        "update_with_empty_tuple",
        Unsupported,
        "an iterable of this type: tuple[()]",
    ),
    ("zero_div", Rejected, "division-by-zero"),
];

/// Each probe that the checker accepts at the last level prints what
/// CPython prints, and exits as CPython exits, except the probes of
/// [`EXPECTED`], which have the outcome and the reason there.
#[test]
fn each_probe_has_its_outcome() {
    let files = python_files(&probes());
    let outcomes = each_file(&files, |file| run_at(file, Level::Full));
    let wrong: Vec<_> = outcomes
        .iter()
        .filter_map(|(file, ran)| {
            let name = name(file);
            let (outcome, reason) = EXPECTED
                .iter()
                .find(|(probe, _, _)| *probe == name)
                .map_or((Outcome::Same, ""), |(_, outcome, reason)| {
                    (*outcome, *reason)
                });
            ((outcome, reason) != (ran.outcome, &ran.reason))
                .then(|| format!("{name}: {ran:?}, not {outcome:?} for {reason:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "probes with another outcome: {wrong:#?}");
    let gone: Vec<_> = EXPECTED
        .iter()
        .filter(|(probe, _, _)| !files.iter().any(|file| name(file) == *probe))
        .collect();
    assert!(gone.is_empty(), "no file for these probes: {gone:#?}");
}

/// The directory of the probes. Each file starts with `probe_`, so that a
/// probe never takes the name of a module of the standard library.
fn probes() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/probes")
}

/// The name of the probe in `file`, without `probe_` and `.py`.
fn name(file: &Path) -> &str {
    file.file_stem()
        .and_then(|stem| stem.to_str())
        .and_then(|stem| stem.strip_prefix("probe_"))
        .expect("a probe named probe_*.py")
}
