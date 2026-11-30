//! The texts of the module `enum` of CPython 3.13 on Linux.

/// The path of the module `enum` of CPython 3.13 on Linux.
pub(crate) const ENUM: &str = "/usr/lib/python3.13/enum.py";

/// Each method of `EnumType` of the prelude that a traceback shows as a
/// function of `enum.py`, by its name in the prelude, with the name of the
/// function of `enum.py`, the line of the frame and the code of the line.
/// A method of the prelude raises only at that line.
pub(crate) const FRAMES: [(&str, &str, usize, &str); 3] = [
    (
        "call",
        "__call__",
        726,
        concat!(
            "    return cls.__new__(cls, value)\n",
            "           ~~~~~~~~~~~^^^^^^^^^^^^\n",
        ),
    ),
    ("new", "__new__", 1203, "    raise ve_exc\n"),
    (
        "__getitem__",
        "__getitem__",
        793,
        concat!(
            "    return cls._member_map_[name]\n",
            "           ~~~~~~~~~~~~~~~~^^^^^^\n",
        ),
    ),
];

/// The frame of `unique` of `enum.py` that raises for an `Enum` with an
/// alias.
pub(crate) const UNIQUE_FRAME: &str = concat!(
    "  File \"/usr/lib/python3.13/enum.py\", line 1668, in unique\n",
    "    raise ValueError('duplicate values found in %r: %s' %\n",
    "            (enumeration, alias_details))\n",
);
