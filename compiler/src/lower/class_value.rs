//! A class as a value, which is an object of the class `Type` of the
//! prelude.

use ruff_python_ast as ast;

use super::{Error, Lowering};
use crate::ir::{ClassId, Expr, Literal};

/// The attributes of a class that its object of `Type` holds.
const TYPE_FIELDS: [&str; 3] = ["__name__", "__qualname__", "__module__"];

impl<'a, 'db> Lowering<'a, 'db> {
    /// The copy of `Type` of the prelude, the class of a class as a value.
    pub(super) fn type_class(&self) -> ClassId {
        self.prelude_class_named("type", "Type")
    }

    /// Returns `true` if `class` has an object of `Type` as its value,
    /// which a class of the program other than an `Enum` has, `false`
    /// otherwise.
    pub(super) fn has_object(&self, class: ClassId) -> bool {
        !self.in_prelude() && !self.is_enum(class) && self.copy_file(class).is_none()
    }

    /// Returns `true` if `attr` is an attribute of `class` that its object
    /// of `Type` holds, `false` otherwise. A class that assigns the name
    /// itself keeps its own.
    pub(super) fn is_type_field(&self, attr: &ast::ExprAttribute, class: ClassId) -> bool {
        TYPE_FIELDS.contains(&attr.attr.as_str())
            && self.has_object(class)
            && (self.classes.borrow())
                .inherited(class, attr.attr.as_str())
                .is_none()
    }

    /// The value of `attr`, an attribute that [`Self::is_type_field`]
    /// accepts, in `object`, the object of a class.
    pub(super) fn type_field(
        &self,
        attr: &ast::ExprAttribute,
        object: Expr,
    ) -> Result<Expr, Error> {
        self.stored_attribute(attr, object, self.type_class())
    }

    /// The object of `Type` for `class`, a class of the program. The
    /// object is a global that the module makes when it starts.
    pub(super) fn class_object(&self, class: ClassId) -> Expr {
        let type_class = self.type_class();
        let mut classes = self.classes.borrow_mut();
        classes.instantiated.insert(type_class);
        classes.type_class = Some(type_class);
        let objects = &mut classes.objects;
        let index = match objects.iter().position(|object| *object == class) {
            Some(index) => index,
            None => {
                objects.push(class);
                objects.len() - 1
            }
        };
        Expr::member(type_class, index)
    }
}

/// The value of each field of the object of `Type` for `class`, a class
/// of the program named `name`.
pub(super) fn object_literals(class: ClassId, name: &str) -> Vec<Literal> {
    vec![
        Literal::Str(name.to_owned()),
        Literal::Str(name.to_owned()),
        Literal::Str("__main__".to_owned()),
        Literal::ClassId { class, last: false },
        Literal::ClassId { class, last: true },
    ]
}
