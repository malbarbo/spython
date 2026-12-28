//! Whether two values have one type, for the lint `comparison-of-two-types`.

use ruff_db::parsed::parsed_module;
use ruff_python_ast::visitor::{Visitor, walk_stmt};
use ruff_python_ast::{Expr, ExprName, Stmt, StmtClassDef};
use ruff_text_size::Ranged;
use ty_python_core::definition::{DefinitionKind, ParameterDefinitionNodeKind};
use ty_python_semantic::types::KnownClass;
use ty_python_semantic::types::lowering::{ClassId, Shape, class_info, expr_shape, slot_shape};
use ty_python_semantic::{HasType, ImportAliasResolution, SemanticModel, definitions_for_name};

use crate::checker::{is_power_of_ints, number_of_member, shape_members, union_members};

/// Returns `true` if `left` and `right` can be values of one type, or one is
/// of a base of the class of the other, `false` otherwise. A `bool`, an `int`
/// and a `float` are of three types. A side with a union needs one member
/// with the type of the other side.
pub(crate) fn have_one_type(model: &SemanticModel, left: &Expr, right: &Expr) -> bool {
    let (Some(left_shapes), Some(right_shapes)) =
        (shapes_of_value(model, left), shapes_of_value(model, right))
    else {
        return true;
    };
    let mut pairs =
        (left_shapes.iter()).flat_map(|left| right_shapes.iter().map(move |right| (left, right)));
    // A shape `Other` has only the name of the type, which is not enough here.
    let is_named =
        |shape: &Shape| (shape_members(shape).iter()).any(|shape| matches!(shape, Shape::Other(_)));
    let is_narrowed = left_shapes.len() > 1 || right_shapes.len() > 1;
    if !is_narrowed && pairs.clone().any(|(a, b)| is_named(a) || is_named(b)) {
        return is_one_assignable(model, left, right);
    }
    pairs.any(|(left, right)| are_related(model, left, right))
}

/// Returns `true` if `container` can have an item of the type of `value`, as
/// [`have_one_type`] says, `false` otherwise. The container is one of the
/// builtins, and any other takes every value.
pub(crate) fn can_have_item(model: &SemanticModel, value: &Expr, container: &Expr) -> bool {
    let (Some(values), Some(containers)) = (
        shapes_of_value(model, value),
        shapes_of_value(model, container),
    ) else {
        return true;
    };
    (containers.iter().flat_map(shape_members)).any(|container| match item_shapes(container) {
        Some(items) => {
            items.is_empty()
                || (items.iter())
                    .any(|item| values.iter().any(|value| are_related(model, value, item)))
        }
        None => true,
    })
}

/// The shapes that the value of `expr` can have for a comparison: the one
/// where `expr` appears, and the declared one when it is another. After
/// `x: float = 0`, ty gives `int` to `x`, and `x` still compares with a
/// `float`. A power of two `int`s has the type `float`, and is an `int` when
/// the exponent is not negative.
fn shapes_of_value(model: &SemanticModel, expr: &Expr) -> Option<Vec<Shape>> {
    let mut shapes = vec![expr_shape(model, expr)?];
    if is_power_of_ints(model, expr) {
        shapes.push(Shape::Int);
    }
    if let Some(declared) = declared_shape(model, expr)
        && !shapes.contains(&declared)
    {
        shapes.push(declared);
    }
    Some(shapes)
}

/// The declared shape of the variable, the attribute or the item that `expr`
/// reads, and `None` when nothing declares it.
fn declared_shape(model: &SemanticModel, expr: &Expr) -> Option<Shape> {
    match expr {
        Expr::Name(name) => declared_shape_of_name(model, name),
        Expr::Attribute(_) => slot_shape(model, expr),
        Expr::Subscript(subscript) if !subscript.slice.is_slice_expr() => {
            match declared_shape(model, &subscript.value)
                .or_else(|| expr_shape(model, &*subscript.value))?
            {
                Shape::List(item) | Shape::Dict(_, item) => Some(*item),
                _ => None,
            }
        }
        _ => None,
    }
}

/// The shape in the annotation of the variable or of the parameter `name`,
/// and `None` when it has none.
fn declared_shape_of_name(model: &SemanticModel, name: &ExprName) -> Option<Shape> {
    let db = model.db();
    let resolve = ImportAliasResolution::ResolveAliases;
    definitions_for_name(model, &name.id, name.into(), resolve)
        .iter()
        .filter_map(|definition| definition.definition())
        .find_map(|definition| {
            let module = parsed_module(db, definition.python_file(db)).load(db);
            let model = SemanticModel::new(db, definition.program_file(db));
            match definition.kind(db) {
                DefinitionKind::AnnotatedAssignment(assignment) => {
                    expr_shape(&model, assignment.annotation(&module))
                }
                DefinitionKind::Parameter(ParameterDefinitionNodeKind::Parameter(parameter)) => {
                    expr_shape(&model, parameter.node(&module))
                }
                _ => None,
            }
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
    if let (Some(item), Some(other_item)) = (item_of_set(left), item_of_set(right))
        && (is_view(left) || is_view(right))
    {
        return are_related(model, &item, &other_item);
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
                descends_from(model, a, |base| base == b)
                    || descends_from(model, b, |base| base == a)
            }
        }
        (Shape::Instance(class, _) | Shape::EnumMember(class, _), other)
        | (other, Shape::Instance(class, _) | Shape::EnumMember(class, _)) => {
            class.known == Some(KnownClass::Object)
                || is_abstract(model, class)
                || builtin_class(other).is_some_and(|builtin| {
                    descends_from(model, class, |base| base.known == Some(builtin))
                })
        }
        _ => is_object_of_code(left) && is_object_of_code(right),
    }
}

/// Returns `true` if `shape` is a view of a `dict` that is equal to a set with
/// the same items, `false` otherwise.
fn is_view(shape: &Shape) -> bool {
    matches!(shape, Shape::Instance(class, _)
        if matches!(class.name.as_str(), "dict_keys" | "dict_items"))
}

/// The shape of the items of a set or of a view of a `dict` that is equal to
/// one, and `None` for any other value.
fn item_of_set(shape: &Shape) -> Option<Shape> {
    let is_set = match shape {
        Shape::Set(_) => true,
        Shape::Instance(class, _) => class.name == "frozenset" || is_view(shape),
        _ => false,
    };
    is_set
        .then(|| item_shapes(shape))
        .flatten()
        .and_then(|items| items.into_iter().next())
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
        Shape::Class(_) | Shape::SubclassOf(_) => KnownClass::Type,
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

/// Returns `true` if `is_base` accepts `class` or a class that it descends
/// from, `false` otherwise. The bases of a class without a definition, as one
/// that a call makes, are not known, and any class can be one of them.
fn descends_from(
    model: &SemanticModel,
    class: &ClassId,
    is_base: impl Fn(&ClassId) -> bool,
) -> bool {
    with_definition(model, class, class_info)
        .flatten()
        .is_none_or(|info| info.mro.iter().any(is_base))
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
