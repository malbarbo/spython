//! The prelude, the Python that the compiler compiles along with a program.
//! The checker reads it as a package, and no program may import it.

/// The name of the package of the prelude.
pub const PACKAGE: &str = "__spython_prelude__";

/// A file of the package, with its text.
macro_rules! module {
    ($name:literal) => {
        (
            $name,
            include_str!(concat!("../__spython_prelude__/", $name)),
        )
    };
}

/// Each file of the package, with its text.
pub const FILES: &[(&str, &str)] = &[
    module!("__init__.py"),
    module!("arrays.py"),
    module!("big.py"),
    module!("builtins.py"),
    module!("calls.py"),
    module!("consumers.py"),
    module!("dict.py"),
    module!("digits.py"),
    module!("doctest.py"),
    module!("enum.py"),
    module!("exceptions.py"),
    module!("float.py"),
    module!("format.py"),
    module!("int.py"),
    module!("integer.py"),
    module!("intrinsics.pyi"),
    module!("iterators.py"),
    module!("list.py"),
    module!("math.py"),
    module!("number.py"),
    module!("operators.py"),
    module!("percent.py"),
    module!("products.py"),
    module!("range.py"),
    module!("re.py"),
    module!("re_casefix.py"),
    module!("re_compiler.py"),
    module!("re_constants.py"),
    module!("re_engine.py"),
    module!("re_parser.py"),
    module!("sequence.py"),
    module!("set.py"),
    module!("sizes.py"),
    module!("slices.py"),
    module!("sort.py"),
    module!("str.py"),
    module!("sys.py"),
    module!("translate.py"),
    module!("tuple.py"),
    module!("type.py"),
    module!("values.py"),
];
