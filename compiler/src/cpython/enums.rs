//! The texts of the module `enum` of CPython 3.13 on Linux.

use super::frames::{LibraryFrame, PreludeFunction};

/// The path of the module `enum` of CPython 3.13 on Linux.
const ENUM: &str = lib_path!("enum.py");

/// The methods of `EnumType` and of `FlagType` of the prelude that a traceback shows as a
/// function of `enum.py`. A method of the prelude raises only at the line of
/// its frame.
pub(crate) const FRAMES: [PreludeFunction; 6] = [
    PreludeFunction {
        own: "EnumType.call",
        frame: LibraryFrame {
            path: ENUM,
            name: "__call__",
            line: 726,
            code: concat!(
                "    return cls.__new__(cls, value)\n",
                "           ~~~~~~~~~~~^^^^^^^^^^^^\n",
            ),
        },
        call: None,
    },
    PreludeFunction {
        own: "EnumType.new",
        frame: LibraryFrame {
            path: ENUM,
            name: "__new__",
            line: 1203,
            code: "    raise ve_exc\n",
        },
        call: None,
    },
    // `__new__` catches the exception of `_missing_` and raises it again,
    // and the traceback has a frame for each line.
    PreludeFunction {
        own: "FlagType.new",
        frame: LibraryFrame {
            path: ENUM,
            name: "__new__",
            line: 1211,
            code: concat!(
                "    raise exc\n",
                frame!("enum.py", 1188, "__new__"),
                "    result = cls._missing_(value)\n",
            ),
        },
        call: None,
    },
    PreludeFunction {
        own: "FlagType.missing",
        frame: LibraryFrame {
            path: ENUM,
            name: "_missing_",
            line: 1484,
            code: concat!(
                "    raise ValueError(\n",
                "    ...<2 lines>...\n",
                "                ))\n",
            ),
        },
        call: None,
    },
    PreludeFunction {
        own: "FlagType.not_int",
        frame: LibraryFrame {
            path: ENUM,
            name: "_missing_",
            line: 1467,
            code: concat!(
                "    raise ValueError(\n",
                "            \"%r is not a valid %s\" % (value, cls.__qualname__)\n",
                "            )\n",
            ),
        },
        call: None,
    },
    PreludeFunction {
        own: "EnumType.__getitem__",
        frame: LibraryFrame {
            path: ENUM,
            name: "__getitem__",
            line: 793,
            code: concat!(
                "    return cls._member_map_[name]\n",
                "           ~~~~~~~~~~~~~~~~^^^^^^\n",
            ),
        },
        call: None,
    },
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
