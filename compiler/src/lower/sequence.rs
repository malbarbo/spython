//! The length and the items of a `str`, a tuple of any length and a list,
//! read in place, without an iterator.

use super::Lowering;
use crate::ir::{ClassId, Expr, Rep, Site};

/// A type whose length and items the code reads in place.
#[derive(Clone, Copy)]
pub(super) enum Sequence {
    /// A tuple of the class, a copy of `Tuple`.
    Tuple(ClassId),
    /// A list of the class, a copy of `List`.
    List(ClassId),
    Str,
}

impl Lowering<'_, '_> {
    /// How the items of a value of `rep` are read, for a `str`, a tuple of
    /// any length and a list, and `None` for another rep.
    pub(super) fn sequence(&self, rep: Rep) -> Option<Sequence> {
        match rep {
            Rep::Str => Some(Sequence::Str),
            Rep::Object(class) if self.any_tuple_or_none(rep).is_some() => {
                Some(Sequence::Tuple(class))
            }
            Rep::Object(class) if self.list_only(rep).is_some() => Some(Sequence::List(class)),
            _ => None,
        }
    }

    /// The length of `value`, a value of `sequence`.
    pub(super) fn sequence_len(&self, sequence: Sequence, value: Expr, site: Site) -> Expr {
        match sequence {
            Sequence::Tuple(class) => Expr::ArrayLen(Box::new(self.any_tuple_items(value, class))),
            Sequence::List(class) => self.list_field(value, class, "length"),
            Sequence::Str => Expr::Len {
                operand: Box::new(value),
                site,
            },
        }
    }

    /// The item of `value`, a value of `sequence`, at `index`, which is not
    /// negative and is less than the length.
    pub(super) fn sequence_item(
        &self,
        sequence: Sequence,
        value: Expr,
        index: Expr,
        site: Site,
    ) -> Expr {
        let index = Box::new(index);
        match sequence {
            Sequence::Tuple(class) => Expr::Item {
                array: Box::new(self.any_tuple_items(value, class)),
                index,
                rep: self.any_tuple_item_rep(class),
            },
            Sequence::List(class) => Expr::Item {
                array: Box::new(self.list_field(value, class, "items")),
                index,
                rep: self.list_item_rep(Rep::Object(class)).expect("a list"),
            },
            Sequence::Str => Expr::Index {
                value: Box::new(value),
                index,
                site,
            },
        }
    }

    /// The field `name` of `list`, a list of the copy `class` of `List`.
    fn list_field(&self, list: Expr, class: ClassId, name: &str) -> Expr {
        let (field, rep) = self.named_field(class, name);
        Expr::Field {
            object: Box::new(list),
            class,
            field,
            rep,
        }
    }
}
