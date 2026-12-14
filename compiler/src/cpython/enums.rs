//! The texts of the module `enum` of CPython 3.13 on Linux.

/// The path of the module `enum` of CPython 3.13 on Linux.
pub(crate) const ENUM: &str = lib_path!("enum.py");

/// Each method of `EnumType` of the prelude that a traceback shows as a
/// function of `enum.py`, by its qualified name in the prelude, with the
/// name of the function of `enum.py`, the line of the frame and the code
/// of the line. A method of the prelude raises only at that line.
pub(crate) const FRAMES: [(&str, &str, usize, &str); 6] = [
    (
        "EnumType.call",
        "__call__",
        726,
        concat!(
            "    return cls.__new__(cls, value)\n",
            "           ~~~~~~~~~~~^^^^^^^^^^^^\n",
        ),
    ),
    ("EnumType.new", "__new__", 1203, "    raise ve_exc\n"),
    // `__new__` catches the exception of `_missing_` and raises it again,
    // and the traceback has a frame for each line.
    (
        "EnumType.flag_new",
        "__new__",
        1211,
        concat!(
            "    raise exc\n",
            "  File \"",
            lib_path!("enum.py"),
            "\", line 1188, in __new__\n",
            "    result = cls._missing_(value)\n",
        ),
    ),
    (
        "EnumType.missing",
        "_missing_",
        1484,
        concat!(
            "    raise ValueError(\n",
            "    ...<2 lines>...\n",
            "                ))\n",
        ),
    ),
    (
        "EnumType.not_int",
        "_missing_",
        1467,
        concat!(
            "    raise ValueError(\n",
            "            \"%r is not a valid %s\" % (value, cls.__qualname__)\n",
            "            )\n",
        ),
    ),
    (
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
    "  File \"",
    lib_path!("enum.py"),
    "\", line 568, in __new__\n",
    "    enum_class = super().__new__(metacls, cls, bases, classdict, **kwds)\n",
    "  File \"",
    lib_path!("enum.py"),
    "\", line 284, in __set_name__\n",
    "    enum_member.__init__(*args)\n",
    "    ~~~~~~~~~~~~~~~~~~~~^^^^^^^\n",
);

/// The frame of `unique` of `enum.py` that raises for an `Enum` with an
/// alias.
pub(crate) const UNIQUE_FRAME: &str = concat!(
    "  File \"",
    lib_path!("enum.py"),
    "\", line 1668, in unique\n",
    "    raise ValueError('duplicate values found in %r: %s' %\n",
    "            (enumeration, alias_details))\n",
);
