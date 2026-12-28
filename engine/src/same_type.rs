//! Whether two values have one type, for the lint `comparison-of-two-types`.

use ruff_db::parsed::parsed_module;
use ruff_python_ast::visitor::{Visitor, walk_stmt};
use ruff_python_ast::{Expr, Stmt, StmtClassDef};
use ruff_text_size::Ranged;
use ty_python_semantic::types::KnownClass;
use ty_python_semantic::types::lowering::{ClassId, Shape, class_info, expr_shape};
use ty_python_semantic::{HasType, SemanticModel};

use crate::checker::{number_of_member, shape_members, union_members};

/// Returns `true` if `left` and `right` can be values of one type, or one is
/// of a base of the class of the other, `false` otherwise. A `bool`, an `int`
/// and a `float` are of three types. A side with a union needs one member
/// with the type of the other side.
pub(crate) fn have_one_type(model: &SemanticModel, left: &Expr, right: &Expr) -> bool {
    let (Some(left_shape), Some(right_shape)) = (expr_shape(model, left), expr_shape(model, right))
    else {
        return true;
    };
    let is_named =
        |shape: &Shape| (shape_members(shape).iter()).any(|shape| matches!(shape, Shape::Other(_)));
    // Such a shape has only the name of the type, which is not enough here.
    if is_named(&left_shape) || is_named(&right_shape) {
        return is_one_assignable(model, left, right);
    }
    are_related(model, &left_shape, &right_shape)
}

/// Returns `true` if `container` can have an item of the type of `value`, as
/// [`have_one_type`] says, `false` otherwise. The container is one of the
/// builtins, and any other takes every value.
pub(crate) fn can_have_item(model: &SemanticModel, value: &Expr, container: &Expr) -> bool {
    let (Some(value), Some(container)) = (expr_shape(model, value), expr_shape(model, container))
    else {
        return true;
    };
    shape_members(&container)
        .iter()
        .any(|container| match item_shapes(container) {
            Some(items) => {
                items.is_empty() || items.iter().any(|item| are_related(model, &value, item))
            }
            None => true,
        })
}

/// The shapes of the items of a `container` of the builtins, and `None` for
/// any other value.
fn item_shapes(container: &Shape) -> Option<Vec<Shape>> {
    Some(match container {
        Shape::List(item) | Shape::Set(item) | Shape::TupleOf(item) | Shape::Dict(item, _) => {
            vec![(**item).clone()]
        }
        Shape::Tuple(items) => items.clone(),
        Shape::Instance(class, args) => match (class.name.as_str(), &args[..]) {
            ("range", []) => vec![Shape::Int],
            ("frozenset", [item]) | ("dict_keys", [item, _]) | ("dict_values", [_, item]) => {
                vec![item.clone()]
            }
            ("dict_items", [key, item]) => vec![Shape::Tuple(vec![key.clone(), item.clone()])],
            _ => return None,
        },
        _ => return None,
    })
}

/// Returns `true` if a type of `left` can be a type of `right`, by their
/// shapes alone, `false` otherwise.
fn are_related(model: &SemanticModel, left: &Shape, right: &Shape) -> bool {
    if let (Some(left), Some(right)) = (number_of_member(left), number_of_member(right)) {
        return left == right;
    }
    match (left, right) {
        (Shape::Union(members), other) | (other, Shape::Union(members)) => {
            (members.iter()).any(|member| are_related(model, member, other))
        }
        // Nothing says that a value of these types is of another type.
        (Shape::Any | Shape::Never | Shape::Other(_), _)
        | (_, Shape::Any | Shape::Never | Shape::Other(_)) => true,
        (Shape::TypeVar(a), Shape::TypeVar(b)) if a == b => true,
        (Shape::TypeVar(variable), other) | (other, Shape::TypeVar(variable)) => {
            are_related(model, &variable.upper_bound, other)
        }
        (Shape::Str | Shape::StrLit(_), Shape::Str | Shape::StrLit(_))
        | (Shape::None, Shape::None) => true,
        (Shape::List(a), Shape::List(b))
        | (Shape::Set(a), Shape::Set(b))
        | (Shape::TupleOf(a), Shape::TupleOf(b)) => are_related(model, a, b),
        (Shape::Dict(key, item), Shape::Dict(other_key, other_item)) => {
            are_related(model, key, other_key) && are_related(model, item, other_item)
        }
        (Shape::Tuple(items), Shape::Tuple(others)) => {
            items.len() == others.len()
                && (items.iter().zip(others)).all(|(a, b)| are_related(model, a, b))
        }
        (Shape::Tuple(items), Shape::TupleOf(other))
        | (Shape::TupleOf(other), Shape::Tuple(items)) => {
            items.iter().all(|item| are_related(model, item, other))
        }
        (
            Shape::Instance(a, _) | Shape::EnumMember(a, _),
            Shape::Instance(b, _) | Shape::EnumMember(b, _),
        ) if a == b => match (left, right) {
            (Shape::Instance(_, args), Shape::Instance(_, others)) => {
                (args.iter().zip(others)).all(|(a, b)| are_related(model, a, b))
            }
            _ => true,
        },
        (
            Shape::Instance(a, _) | Shape::EnumMember(a, _),
            Shape::Instance(b, _) | Shape::EnumMember(b, _),
        ) => {
            is_abstract(model, a) || is_abstract(model, b) || {
                bases(model, a).contains(b) || bases(model, b).contains(a)
            }
        }
        (Shape::Instance(class, _) | Shape::EnumMember(class, _), other)
        | (other, Shape::Instance(class, _) | Shape::EnumMember(class, _)) => {
            class.known == Some(KnownClass::Object)
                || is_abstract(model, class)
                || builtin_class(other).is_some_and(|builtin| {
                    (bases(model, class).iter()).any(|base| base.known == Some(builtin))
                })
        }
        _ => is_object_of_code(left) && is_object_of_code(right),
    }
}

/// Returns `true` if `shape` is a class, a function, a module or a type,
/// `false` otherwise.
fn is_object_of_code(shape: &Shape) -> bool {
    matches!(
        shape,
        Shape::Class(_)
            | Shape::SubclassOf(_)
            | Shape::Function(_)
            | Shape::BoundMethod(..)
            | Shape::Callable(..)
            | Shape::Module(_)
            | Shape::TypeForm
    )
}

/// The class of a value of `shape`, a type of the builtins.
fn builtin_class(shape: &Shape) -> Option<KnownClass> {
    Some(match shape {
        Shape::Int | Shape::IntLit(_) => KnownClass::Int,
        Shape::Float => KnownClass::Float,
        Shape::Bool | Shape::BoolLit(_) => KnownClass::Bool,
        Shape::Str | Shape::StrLit(_) => KnownClass::Str,
        Shape::List(_) => KnownClass::List,
        Shape::Dict(..) => KnownClass::Dict,
        Shape::Set(_) => KnownClass::Set,
        Shape::Tuple(_) | Shape::TupleOf(_) => KnownClass::Tuple,
        _ => return None,
    })
}

/// Returns `true` if a value of the type of one of `left` and `right` goes
/// where the type of the other one goes, `false` otherwise.
fn is_one_assignable(model: &SemanticModel, left: &Expr, right: &Expr) -> bool {
    let (Some(left), Some(right)) = (left.inferred_type(model), right.inferred_type(model)) else {
        return true;
    };
    let db = model.db();
    let env = model.program_environment();
    union_members(db, &left).iter().any(|&a| {
        (union_members(db, &right).iter())
            .any(|&b| a.is_assignable_to(db, &env, b) || b.is_assignable_to(db, &env, a))
    })
}

/// Returns `true` if `class` is a protocol or a class of `typing`, whose
/// values are of other classes, `false` otherwise.
fn is_abstract(model: &SemanticModel, class: &ClassId) -> bool {
    let db = model.db();
    class.file.path(db).as_str().ends_with("typing.pyi")
        || with_definition(model, class, |_, def| {
            def.bases().iter().any(|base| {
                let base = match base {
                    Expr::Subscript(subscript) => &*subscript.value,
                    base => base,
                };
                match base {
                    Expr::Name(name) => name.id.as_str() == "Protocol",
                    Expr::Attribute(attribute) => attribute.attr.as_str() == "Protocol",
                    _ => false,
                }
            })
        })
        .unwrap_or(false)
}

/// The classes that `class` descends from, with itself, and none when the
/// class has no definition.
fn bases(model: &SemanticModel, class: &ClassId) -> Vec<ClassId> {
    with_definition(model, class, |model, def| {
        class_info(model, def).map(|info| info.mro)
    })
    .flatten()
    .unwrap_or_default()
}

/// What `read` gives for the definition of `class`, with the model of its
/// file, and `None` when the class has none, as one that a call makes.
fn with_definition<T>(
    model: &SemanticModel,
    class: &ClassId,
    read: impl FnOnce(&SemanticModel, &StmtClassDef) -> T,
) -> Option<T> {
    let db = model.db();
    let program_file = db.program_file(class.file);
    let module = parsed_module(db, program_file.python_file(db)).load(db);
    let mut finder = Finder { class, found: None };
    finder.visit_body(module.suite());
    Some(read(&SemanticModel::new(db, program_file), finder.found?))
}

/// Looks for the definition of `class` in its file.
struct Finder<'a> {
    class: &'a ClassId,
    found: Option<&'a StmtClassDef>,
}

impl<'a> Visitor<'a> for Finder<'a> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        if let Stmt::ClassDef(def) = stmt
            && self.class.range.contains_range(def.name.range())
        {
            self.found = Some(def);
        } else if self.found.is_none() {
            walk_stmt(self, stmt);
        }
    }

    // A class is a statement.
    fn visit_expr(&mut self, _: &'a Expr) {}
}
