//! The prelude, the Python that the compiler compiles along with a program.
//! The checker reads it as a package, and no program may import it.

/// The name of the package of the prelude.
pub const PACKAGE: &str = "__spython_prelude__";

/// Each file of the package, with its text.
pub const FILES: &[(&str, &str)] = &[
    ("__init__.py", include_str!("../python/__init__.py")),
    ("arrays.py", include_str!("../python/arrays.py")),
    ("builtins.py", include_str!("../python/builtins.py")),
    ("calls.py", include_str!("../python/calls.py")),
    ("consumers.py", include_str!("../python/consumers.py")),
    ("dict.py", include_str!("../python/dict.py")),
    ("doctest.py", include_str!("../python/doctest.py")),
    ("enum.py", include_str!("../python/enum.py")),
    ("exceptions.py", include_str!("../python/exceptions.py")),
    ("float.py", include_str!("../python/float.py")),
    ("format.py", include_str!("../python/format.py")),
    ("int.py", include_str!("../python/int.py")),
    ("intrinsics.pyi", include_str!("../python/intrinsics.pyi")),
    ("iterators.py", include_str!("../python/iterators.py")),
    ("list.py", include_str!("../python/list.py")),
    ("math.py", include_str!("../python/math.py")),
    ("number.py", include_str!("../python/number.py")),
    ("operators.py", include_str!("../python/operators.py")),
    ("percent.py", include_str!("../python/percent.py")),
    ("range.py", include_str!("../python/range.py")),
    ("re.py", include_str!("../python/re.py")),
    ("re_casefix.py", include_str!("../python/re_casefix.py")),
    ("re_compiler.py", include_str!("../python/re_compiler.py")),
    ("re_constants.py", include_str!("../python/re_constants.py")),
    ("re_engine.py", include_str!("../python/re_engine.py")),
    ("re_parser.py", include_str!("../python/re_parser.py")),
    ("sequence.py", include_str!("../python/sequence.py")),
    ("set.py", include_str!("../python/set.py")),
    ("slices.py", include_str!("../python/slices.py")),
    ("sort.py", include_str!("../python/sort.py")),
    ("str.py", include_str!("../python/str.py")),
    ("sys.py", include_str!("../python/sys.py")),
    ("tuple.py", include_str!("../python/tuple.py")),
    ("type.py", include_str!("../python/type.py")),
    ("values.py", include_str!("../python/values.py")),
];
