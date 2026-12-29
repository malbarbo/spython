//! The classes of the prelude that the lowering names.

/// A class of the prelude other than an exception, which
/// [`crate::cpython::Class`] names.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PreludeClass {
    List,
    Dict,
    DictKeys,
    DictValues,
    DictItems,
    Set,
    FrozenSet,
    Range,
    /// A tuple of any length. A tuple of a fixed length has a class of the
    /// compiler.
    Tuple,
    /// The base of each iterator.
    Iter,
    /// An iterator over an object of the program with `__next__`.
    NextIter,
    StrIter,
    StrRevIter,
    Enumerate,
    Zip1,
    Zip2,
    Zip3,
    Zip4,
    Zip5,
    /// The base of `Map1` to `Map5`.
    Map,
    Map1,
    Map2,
    Map3,
    Map4,
    Map5,
    /// The base of `FilterBy` and `FilterTrue`.
    Filter,
    FilterBy,
    FilterTrue,
    Generator,
    /// A generator whose `return` gives a value.
    ResultGenerator,
    /// The parameters of a function that a call with `*xs` or `**d` binds.
    Params,
    Traceback,
    /// A class as a value.
    Type,
    /// The table of the builtin classes as values.
    Builtins,
    /// An object of `object()`.
    Object,
    /// A `TypedDict` as a value.
    TypedDictType,
    /// An `Enum` as a value.
    EnumType,
    /// A `Flag` or an `IntFlag` as a value.
    FlagType,
    /// An `int` that does not fit in 31 bits.
    BigInt,
}

impl PreludeClass {
    /// The class of a `zip` of `n` iterables, and `None` when the prelude
    /// has none.
    pub(super) fn zip(n: usize) -> Option<Self> {
        match n {
            1 => Some(Self::Zip1),
            2 => Some(Self::Zip2),
            3 => Some(Self::Zip3),
            4 => Some(Self::Zip4),
            5 => Some(Self::Zip5),
            _ => None,
        }
    }

    /// The class of a `map` over `n` iterables, and `None` when the prelude
    /// has none.
    pub(super) fn map(n: usize) -> Option<Self> {
        match n {
            1 => Some(Self::Map1),
            2 => Some(Self::Map2),
            3 => Some(Self::Map3),
            4 => Some(Self::Map4),
            5 => Some(Self::Map5),
            _ => None,
        }
    }

    /// The class that stands for the builtin class `name` of a collection,
    /// and `None` for another name.
    pub(super) fn collection(name: &str) -> Option<Self> {
        match name {
            "list" => Some(Self::List),
            "dict" => Some(Self::Dict),
            "set" => Some(Self::Set),
            "frozenset" => Some(Self::FrozenSet),
            "range" => Some(Self::Range),
            _ => None,
        }
    }

    /// The module of the prelude that has the class.
    pub(super) fn module(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Dict | Self::DictKeys | Self::DictValues | Self::DictItems => "dict",
            Self::Set | Self::FrozenSet => "set",
            Self::Range => "range",
            Self::Tuple => "tuple",
            Self::Iter
            | Self::NextIter
            | Self::StrIter
            | Self::StrRevIter
            | Self::Enumerate
            | Self::Zip1
            | Self::Zip2
            | Self::Zip3
            | Self::Zip4
            | Self::Zip5
            | Self::Map
            | Self::Map1
            | Self::Map2
            | Self::Map3
            | Self::Map4
            | Self::Map5
            | Self::Filter
            | Self::FilterBy
            | Self::FilterTrue
            | Self::Generator
            | Self::ResultGenerator => "iterators",
            Self::Params => "calls",
            Self::Traceback => "exceptions",
            Self::Type | Self::Builtins | Self::Object | Self::TypedDictType => "type",
            Self::EnumType | Self::FlagType => "enum",
            Self::BigInt => "big",
        }
    }

    /// The name of the class in its module.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::List => "List",
            Self::Dict => "Dict",
            Self::DictKeys => "DictKeys",
            Self::DictValues => "DictValues",
            Self::DictItems => "DictItems",
            Self::Set => "Set",
            Self::FrozenSet => "FrozenSet",
            Self::Range => "Range",
            Self::Tuple => "Tuple",
            Self::Iter => "Iter",
            Self::NextIter => "NextIter",
            Self::StrIter => "StrIter",
            Self::StrRevIter => "StrRevIter",
            Self::Enumerate => "Enumerate",
            Self::Zip1 => "Zip1",
            Self::Zip2 => "Zip2",
            Self::Zip3 => "Zip3",
            Self::Zip4 => "Zip4",
            Self::Zip5 => "Zip5",
            Self::Map => "Map",
            Self::Map1 => "Map1",
            Self::Map2 => "Map2",
            Self::Map3 => "Map3",
            Self::Map4 => "Map4",
            Self::Map5 => "Map5",
            Self::Filter => "Filter",
            Self::FilterBy => "FilterBy",
            Self::FilterTrue => "FilterTrue",
            Self::Generator => "Generator",
            Self::ResultGenerator => "ResultGenerator",
            Self::Params => "Params",
            Self::Traceback => "traceback",
            Self::Type => "Type",
            Self::Builtins => "Builtins",
            Self::Object => "Object",
            Self::TypedDictType => "TypedDictType",
            Self::EnumType => "EnumType",
            Self::FlagType => "FlagType",
            Self::BigInt => "BigInt",
        }
    }
}
