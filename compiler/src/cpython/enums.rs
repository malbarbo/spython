//! The texts of the module `enum` of CPython 3.13 on Linux.

use super::frames::{LibraryFrame, PreludeFunction};

/// The path of the module `enum` of CPython 3.13 on Linux.
const ENUM: &str = lib_path!("enum.py");

/// The method `own`, which a traceback shows as the function `name` at
/// `line` of `enum.py`, with the text `code`.
const fn raised(
    own: &'static str,
    name: &'static str,
    line: usize,
    code: &'static str,
) -> PreludeFunction {
    PreludeFunction {
        own,
        frame: LibraryFrame {
            path: ENUM,
            name,
            line,
            code,
        },
        call: None,
    }
}

/// The methods of `EnumType` and of `FlagType` of the prelude that a
/// traceback shows as a function of `enum.py`. A method of the prelude raises
/// only at the line of its frame.
pub(crate) const FRAMES: [PreludeFunction; 6] = [
    raised(
        "EnumType.call",
        "__call__",
        726,
        concat!(
            "    return cls.__new__(cls, value)\n",
            "           ~~~~~~~~~~~^^^^^^^^^^^^\n",
        ),
    ),
    raised("EnumType.new", "__new__", 1203, "    raise ve_exc\n"),
    // `__new__` catches the exception of `_missing_` and raises it again,
    // and the traceback has a frame for each line.
    raised(
        "FlagType.new",
        "__new__",
        1211,
        concat!(
            "    raise exc\n",
            frame!("enum.py", 1188, "__new__"),
            "    result = cls._missing_(value)\n",
        ),
    ),
    raised(
        "FlagType.missing",
        "_missing_",
        1484,
        concat!(
            "    raise ValueError(\n",
            "    ...<2 lines>...\n",
            "                ))\n",
        ),
    ),
    raised(
        "FlagType.not_int",
        "_missing_",
        1467,
        concat!(
            "    raise ValueError(\n",
            "            \"%r is not a valid %s\" % (value, cls.__qualname__)\n",
            "            )\n",
        ),
    ),
    raised(
        "EnumType.__getitem__",
        "__getitem__",
        793,
        concat!(
            "    return cls._member_map_[name]\n",
            "           ~~~~~~~~~~~~~~~~^^^^^^\n",
        ),
    ),
];

/// The frames of `enum.py` between the `class` statement of an `Enum` and
/// the `__init__` of a member.
pub(crate) const INIT_FRAMES: &str = concat!(
    frame!("enum.py", 568, "__new__"),
    "    enum_class = super().__new__(metacls, cls, bases, classdict, **kwds)\n",
    frame!("enum.py", 284, "__set_name__"),
    "    enum_member.__init__(*args)\n",
    "    ~~~~~~~~~~~~~~~~~~~~^^^^^^^\n",
);

/// The frame of `unique` of `enum.py` that raises for an `Enum` with an
/// alias.
pub(crate) const UNIQUE_FRAME: &str = concat!(
    frame!("enum.py", 1668, "unique"),
    "    raise ValueError('duplicate values found in %r: %s' %\n",
    "            (enumeration, alias_details))\n",
);
