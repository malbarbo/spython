//! The probes of slice 7, small programs of one construction each,
//! compared with CPython.

use std::path::{Path, PathBuf};

use engine::Level;

use super::corpus::Outcome::{Differs, Rejected, Unsupported};
use super::corpus::{Outcome, each_file, python_files, run_at};

/// The probes whose outcome is not the output of CPython, each with its
/// outcome and the part of the plan or the slice that changes it. Each
/// part of slice 7 takes its probes out of the list, and the probes that
/// stay are the ones the checker rejects and the later slices.
const EXPECTED: &[(&str, Outcome, &str)] = &[
    ("abc", Rejected, "part 7f"),
    ("abc_abstract", Rejected, "part 7f"),
    ("abs_special", Unsupported, "part 7f"),
    ("ann_in_init", Unsupported, "part 7f"),
    ("assert_never", Unsupported, "part 7e"),
    ("attr_maybe_unset", Unsupported, "part 7f"),
    ("attr_set_in_other_method", Unsupported, "part 7f"),
    ("big_int", Differs, "slice 8"),
    ("bound_method_ann", Unsupported, "part 7g"),
    ("bound_method_value", Unsupported, "part 7f"),
    ("call_star", Unsupported, "part 7d"),
    ("callable", Rejected, "the checker rejects it"),
    ("callable_ellipsis", Rejected, "the checker rejects it"),
    ("cast", Rejected, "the checker rejects it"),
    ("cast_lie", Rejected, "the checker rejects it"),
    ("class_attr_mutated_via_class", Unsupported, "part 7f"),
    ("class_attr_value", Unsupported, "part 7f"),
    ("class_counter_classvar", Unsupported, "part 7f"),
    ("class_default_field", Unsupported, "part 7f"),
    ("class_default_field_init", Unsupported, "part 7f"),
    ("class_docstring_ellipsis", Unsupported, "part 7f"),
    ("class_in_func", Unsupported, "part 7f"),
    ("class_unannotated", Unsupported, "part 7f"),
    ("classmethod", Unsupported, "part 7f"),
    ("classmethod_ann", Unsupported, "part 7f"),
    ("comparison_objects_chain", Unsupported, "part 7f"),
    ("dataclass_default_list", Unsupported, "part 7f"),
    ("dataclass_field", Unsupported, "part 7f"),
    ("dataclass_frozen", Differs, "slice 8"),
    ("dataclass_order", Unsupported, "part 7f"),
    ("dataclass_post_init", Unsupported, "part 7f"),
    ("dataclass_replace", Unsupported, "part 7f"),
    ("dc_add", Unsupported, "part 7f"),
    ("dc_asdict", Rejected, "the checker rejects it"),
    ("dc_eq_false", Unsupported, "part 7f"),
    ("dc_eq_override", Unsupported, "part 7f"),
    ("dc_field_init_false", Unsupported, "part 7f"),
    ("dc_inherit_plain", Unsupported, "part 7f"),
    ("dc_initvar", Unsupported, "part 7f"),
    ("dc_kw_only", Unsupported, "part 7f"),
    ("dc_len", Unsupported, "part 7f"),
    ("dc_lt", Unsupported, "part 7f"),
    ("dc_plain_base", Unsupported, "part 7f"),
    ("decorator_func", Unsupported, "part 7g"),
    ("del_dict_item", Unsupported, "part 7h"),
    ("del_list_item", Unsupported, "part 7h"),
    ("del_name", Unsupported, "part 7h"),
    ("del_slice", Unsupported, "part 7h"),
    ("delitem", Unsupported, "part 7f"),
    ("dict_get_key", Rejected, "the checker rejects it"),
    ("dict_methods", Unsupported, "part 7d"),
    ("dict_of_lists", Unsupported, "part 7d"),
    ("dict_unpack", Unsupported, "part 7d"),
    ("dunder_call", Unsupported, "part 7f"),
    ("dunder_hash_identity", Unsupported, "part 7f"),
    ("e_bool_of_list", Rejected, "the checker rejects it"),
    ("e_dict_fromkeys", Unsupported, "part 7d"),
    ("e_hash_str", Differs, "slice 8"),
    ("e_id_eq", Rejected, "the checker rejects it"),
    ("e_set_isdisjoint", Unsupported, "part 7d"),
    ("e_set_pop", Unsupported, "part 7d"),
    ("e_set_union_m", Unsupported, "part 7d"),
    ("ellipsis_stmt", Unsupported, "part 7f"),
    ("empty_class", Unsupported, "part 7f"),
    ("enum_flag", Unsupported, "part 7f"),
    ("enum_in", Unsupported, "part 7f"),
    ("enum_iter", Unsupported, "part 7f"),
    ("enum_mixed", Unsupported, "part 7f"),
    ("enum_tuple", Unsupported, "part 7f"),
    ("enum_unique", Unsupported, "part 7f"),
    ("exc_args", Rejected, "the checker rejects it"),
    ("exc_class_attr", Unsupported, "part 7h"),
    ("exc_during_handling", Unsupported, "part 7h"),
    ("exc_note", Unsupported, "part 7h"),
    ("exc_subclass_init", Unsupported, "part 7h"),
    ("except_name_l5_print", Unsupported, "part 7h"),
    ("exception_class_l2_raise", Unsupported, "part 7h"),
    (
        "exec_accepted",
        Unsupported,
        "a diagnostic of the checker, in 7k",
    ),
    ("exit_builtin", Unsupported, "part 7h"),
    ("exit_code_str", Unsupported, "part 7h"),
    ("exit_l0_print", Unsupported, "part 7h"),
    ("fact13", Differs, "slice 8"),
    ("field_maybe_unassigned", Unsupported, "part 7f"),
    ("field_never_assigned", Unsupported, "part 7f"),
    ("finally_break", Unsupported, "part 7h"),
    ("finally_return", Unsupported, "part 7h"),
    (
        "format_runtime_attr",
        Unsupported,
        "a diagnostic of the checker, in 7k",
    ),
    ("future_ann", Rejected, "part 7f"),
    ("generator_ann", Unsupported, "slice 11"),
    ("generator_func", Unsupported, "slice 11"),
    ("generic_class", Unsupported, "part 7f"),
    ("generic_func_pep695", Unsupported, "part 7f"),
    ("generic_func_typevar", Unsupported, "part 7f"),
    ("genexpr_value", Unsupported, "part 7d"),
    ("id_print", Unsupported, "part 7f"),
    ("import_in_func", Unsupported, "part 7j"),
    (
        "import_star",
        Unsupported,
        "a diagnostic of the checker, in 7k",
    ),
    ("input_l0", Unsupported, "slice 10"),
    ("int_big_mult", Differs, "slice 8"),
    ("int_special", Unsupported, "part 7f"),
    ("intenum", Unsupported, "part 7f"),
    ("issubclass", Unsupported, "part 7f"),
    ("iter_next", Unsupported, "part 7d"),
    ("iterable_ann", Rejected, "slice 11"),
    ("key_len", Unsupported, "part 7g"),
    ("keyerror_str", Unsupported, "part 7h"),
    ("kwargs", Unsupported, "part 7g"),
    ("l0_dict_call", Unsupported, "part 7d"),
    ("l0_exit", Unsupported, "part 7h"),
    ("l0_generic", Unsupported, "part 7f"),
    ("l0_intpow", Rejected, "the checker rejects it"),
    ("l0_list_call", Unsupported, "part 7d"),
    ("l0_print_end", Unsupported, "part 7g"),
    ("l0_reversed_str", Unsupported, "part 7d"),
    ("l0_sorted_keylen", Unsupported, "part 7g"),
    ("l2_dc_order", Unsupported, "part 7f"),
    ("l2_enum_len", Unsupported, "part 7f"),
    ("l2_for_enum", Unsupported, "part 7f"),
    ("l2_match_split", Unsupported, "part 7e"),
    ("l2_match_tuple_subject", Unsupported, "part 7e"),
    ("l2_post_init", Unsupported, "part 7f"),
    ("l4_set_methods", Unsupported, "part 7d"),
    ("l4_unannot", Unsupported, "part 7f"),
    ("lambda_default", Rejected, "the checker rejects it"),
    ("lambda_default_full", Unsupported, "part 7g"),
    ("lambda_default_in_call", Unsupported, "part 7g"),
    ("lambda_noarg_default", Unsupported, "part 7g"),
    ("main_guard", Unsupported, "part 7j"),
    ("maketrans", Unsupported, "part 7a"),
    ("match_dataclass", Unsupported, "part 7e"),
    ("match_enum", Unsupported, "part 7e"),
    ("match_literal", Unsupported, "part 7e"),
    ("match_sequence", Unsupported, "part 7e"),
    ("match_str", Unsupported, "part 7e"),
    ("match_union_class", Unsupported, "part 7e"),
    ("math_fact_big", Differs, "slice 8"),
    ("matmul", Unsupported, "part 7f"),
    ("max_key_gen", Unsupported, "part 7d"),
    ("multiple_inheritance", Unsupported, "part 7f"),
    ("nested_class", Unsupported, "part 7f"),
    ("nested_def_default", Unsupported, "part 7g"),
    ("none_attr", Rejected, "the checker rejects it"),
    ("none_attr_2", Rejected, "the checker rejects it"),
    ("nonlocal", Unsupported, "part 7g"),
    ("not_implemented", Unsupported, "part 7f"),
    ("not_implemented_ann", Unsupported, "part 7f"),
    ("o_async", Unsupported, "a diagnostic of the checker, in 7k"),
    ("o_bytes", Unsupported, "a diagnostic of the checker, in 7k"),
    (
        "o_compile",
        Unsupported,
        "a diagnostic of the checker, in 7k",
    ),
    (
        "o_complex",
        Unsupported,
        "a diagnostic of the checker, in 7k",
    ),
    (
        "o_del_attr",
        Unsupported,
        "a diagnostic of the checker, in 7k",
    ),
    (
        "o_delattr",
        Unsupported,
        "a diagnostic of the checker, in 7k",
    ),
    ("o_dict_attr", Rejected, "the checker rejects it"),
    ("o_dir", Unsupported, "a diagnostic of the checker, in 7k"),
    (
        "o_encode",
        Unsupported,
        "a diagnostic of the checker, in 7k",
    ),
    ("o_eval", Rejected, "the checker rejects it"),
    (
        "o_except_star",
        Unsupported,
        "a diagnostic of the checker, in 7k",
    ),
    ("o_gen_send", Unsupported, "slice 11"),
    ("o_getattr", Rejected, "the checker rejects it"),
    ("o_getattr_default", Rejected, "the checker rejects it"),
    (
        "o_getattr_dunder",
        Unsupported,
        "a diagnostic of the checker, in 7k",
    ),
    ("o_globals", Rejected, "the checker rejects it"),
    (
        "o_hasattr",
        Unsupported,
        "a diagnostic of the checker, in 7k",
    ),
    (
        "o_import",
        Unsupported,
        "a diagnostic of the checker, in 7k",
    ),
    ("o_locals", Rejected, "the checker rejects it"),
    (
        "o_metaclass",
        Unsupported,
        "a diagnostic of the checker, in 7k",
    ),
    ("o_new", Unsupported, "after pygments"),
    ("o_open", Rejected, "the checker rejects it"),
    ("o_redeclare_field", Rejected, "the checker rejects it"),
    (
        "o_setattr",
        Unsupported,
        "a diagnostic of the checker, in 7k",
    ),
    ("o_shadow_class_attr", Unsupported, "part 7f"),
    ("o_slots", Rejected, "the checker rejects it"),
    ("o_super_args", Unsupported, "part 7f"),
    (
        "o_to_bytes",
        Unsupported,
        "a diagnostic of the checker, in 7k",
    ),
    ("o_type3", Rejected, "the checker rejects it"),
    ("o_type_param_value", Unsupported, "part 7f"),
    ("o_typeddict", Unsupported, "part 7f"),
    ("o_vars", Rejected, "the checker rejects it"),
    ("object_sentinel", Rejected, "the checker rejects it"),
    ("optional_object_attr", Unsupported, "part 7f"),
    ("parens", Unsupported, "part 7a"),
    ("pow_big_l0", Differs, "slice 8"),
    ("print_end", Unsupported, "part 7g"),
    ("print_flush", Unsupported, "part 7g"),
    ("print_func", Unsupported, "part 7f"),
    ("print_obj_default_repr", Differs, "part 7f"),
    ("print_sep", Unsupported, "part 7g"),
    ("print_sep_end", Unsupported, "part 7g"),
    ("print_star", Unsupported, "part 7d"),
    ("property", Unsupported, "part 7f"),
    ("property_ann", Unsupported, "part 7f"),
    ("protocol", Unsupported, "part 7i"),
    ("protocol_ellipsis", Unsupported, "part 7i"),
    ("protocol_fixed", Unsupported, "part 7i"),
    ("raise_from", Unsupported, "part 7h"),
    ("raise_reraise", Unsupported, "part 7h"),
    ("raise_user_l2", Unsupported, "part 7h"),
    ("raise_user_l4", Unsupported, "part 7h"),
    ("recursion_caught", Unsupported, "part 7h"),
    ("reduce_like_any_lambda", Rejected, "the checker rejects it"),
    ("reversed_special", Unsupported, "part 7f"),
    ("set_methods", Unsupported, "part 7d"),
    ("slice_obj", Rejected, "the checker rejects it"),
    ("star_args", Unsupported, "part 7g"),
    ("star_print", Unsupported, "part 7g"),
    ("staticmethod", Unsupported, "part 7f"),
    ("stopiter_value", Rejected, "the checker rejects it"),
    ("str_iter_join_map", Unsupported, "part 7d"),
    ("systemexit_code", Unsupported, "part 7h"),
    ("try_as", Unsupported, "part 7h"),
    ("try_bare_except", Unsupported, "part 7h"),
    ("try_basic", Unsupported, "part 7h"),
    ("try_else_finally", Unsupported, "part 7h"),
    ("try_exception_base", Unsupported, "part 7h"),
    ("try_tuple", Unsupported, "part 7h"),
    ("type_builtin", Unsupported, "part 7f"),
    ("type_checking", Rejected, "the checker rejects it"),
    ("typing_counter", Rejected, "the checker rejects it"),
    ("typing_defaultdict", Rejected, "the checker rejects it"),
    ("typing_deque", Rejected, "the checker rejects it"),
    ("unannot_list_attr", Rejected, "the checker rejects it"),
    ("unannot_none_later", Unsupported, "part 7f"),
    ("unannot_two_types", Unsupported, "part 7f"),
    ("user_exception", Unsupported, "part 7h"),
    ("user_exception_fields", Unsupported, "part 7h"),
    ("user_exception_uncaught", Unsupported, "part 7h"),
    ("user_iter", Unsupported, "part 7i"),
    ("with_class", Unsupported, "part 7h"),
    ("with_multi", Unsupported, "part 7h"),
    ("yield_from", Unsupported, "slice 11"),
    ("yield_from_gen", Unsupported, "slice 11"),
    ("yield_from_list", Unsupported, "slice 11"),
    ("zero_div", Rejected, "the checker rejects it"),
];

/// Each probe that the checker accepts at the last level prints what
/// CPython prints, and exits as CPython exits, in wasmtime and in deno,
/// except the probes of [`EXPECTED`], which have the outcome there.
#[test]
fn each_probe_has_its_outcome() {
    let files = python_files(&probes());
    let outcomes = each_file(&files, |file| run_at(file, Level::Full));
    let wrong: Vec<_> = outcomes
        .iter()
        .filter_map(|(file, outcome)| {
            let name = name(file);
            let expected = EXPECTED
                .iter()
                .find(|(probe, _, _)| *probe == name)
                .map_or(Outcome::Same, |(_, outcome, _)| *outcome);
            (expected != *outcome).then(|| format!("{name}: {outcome:?}, not {expected:?}"))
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
