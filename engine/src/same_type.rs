//! Whether two values have one type, for the lint `comparison-of-two-types`.

use ruff_db::files::File;
use ruff_db::parsed::parsed_module;
use ruff_python_ast::find_node::covering_node;
use ruff_python_ast::{AnyNodeRef, Expr, ExprName, StmtClassDef};
use ruff_text_size::Ranged;
use ty_module_resolver::{KnownModule, file_to_module};
use ty_python_core::definition::{DefinitionKind, ParameterDefinitionNodeKind};
use ty_python_semantic::types::lowering::{ClassId, Shape, class_info, expr_shape, slot_shape};
use ty_python_semantic::types::{KnownClass, KnownInstanceType, SpecialFormType, Type};
use ty_python_semantic::{HasType, ImportAliasResolution, SemanticModel, definitions_for_name};

use crate::checker::{is_power_of_ints, number_of_member, shape_members, union_members};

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
    // A shape `Other` has only the name of the type, which is not enough here.
    let is_related = if is_named(&left_shape) || is_named(&right_shape) {
        is_one_assignable(model, left, right)
    } else {
        are_related(model, &left_shape, &right_shape)
    };
    if is_related {
        return true;
    }
    let mut left_shapes = wider_shapes(model, left, &left_shape);
    let mut right_shapes = wider_shapes(model, right, &right_shape);
    if left_shapes.is_empty() && right_shapes.is_empty() {
        return false;
    }
    left_shapes.push(left_shape);
    right_shapes.push(right_shape);
    (left_shapes.iter())
        .any(|left| (right_shapes.iter()).any(|right| are_related(model, left, right)))
}

/// Returns `true` if `container` can have an item of the type of `value`, as
/// [`have_one_type`] says, `false` otherwise. The container is one of the
/// builtins, and any other takes every value.
pub(crate) fn can_have_item(model: &SemanticModel, value: &Expr, container: &Expr) -> bool {
    let (Some(value_shape), Some(container_shape)) =
        (expr_shape(model, value), expr_shape(model, container))
    else {
        return true;
    };
    let mut values = wider_shapes(model, value, &value_shape);
    values.push(value_shape);
    let mut containers = wider_shapes(model, container, &container_shape);
    containers.push(container_shape);
    (containers.iter().flat_map(shape_members)).any(|container| {
        items_of(model, container).is_none_or(|(_, items)| {
            items.is_empty()
                || (items.iter())
                    .any(|item| values.iter().any(|value| are_related(model, value, item)))
        })
    })
}

/// The shapes that the value of `expr` can have for a comparison, beside
/// `shape`, the one where `expr` appears. After `x: float = 0`, ty gives `int`
/// to `x`, and `x` still compares with a `float`, the declared type. A power of
/// two `int`s has the type `float`, and is an `int` when the exponent is not
/// negative.
fn wider_shapes(model: &SemanticModel, expr: &Expr, shape: &Shape) -> Vec<Shape> {
    let power = is_power_of_ints(model, expr).then_some(Shape::Int);
    (power.into_iter())
        .chain(declared_shape(model, expr))
        .filter(|wider| wider != shape)
        .collect()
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

/// How a container of the builtins compares with another one.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ContainerKind {
    Set,
    /// A view of a `dict` that is equal to a set with the same items.
    SetView,
    /// Only with one of its own class.
    Other,
}

/// The kind of a `container` of the builtins with the shapes of its items,
/// and `None` for any other value.
fn items_of(model: &SemanticModel, container: &Shape) -> Option<(ContainerKind, Vec<Shape>)> {
    let one = |kind, item: &Shape| Some((kind, vec![item.clone()]));
    match container {
        Shape::Set(item) => one(ContainerKind::Set, item),
        Shape::List(item) | Shape::TupleOf(item) | Shape::Dict(item, _) => {
            one(ContainerKind::Other, item)
        }
        Shape::Tuple(items) => Some((ContainerKind::Other, items.clone())),
        Shape::Instance(class, args) => match (class.known, &args[..]) {
            (Some(KnownClass::Range), []) => one(ContainerKind::Other, &Shape::Int),
            (Some(KnownClass::FrozenSet), [item]) => one(ContainerKind::Set, item),
            (_, [key, item])
                if is_module(model, class.file, KnownModule::CollectionsAbcInternal) =>
            {
                match class.name.as_str() {
                    "dict_keys" => one(ContainerKind::SetView, key),
                    "dict_values" => one(ContainerKind::Other, item),
                    "dict_items" => {
                        let pair = Shape::Tuple(vec![key.clone(), item.clone()]);
                        one(ContainerKind::SetView, &pair)
                    }
                    _ => None,
                }
            }
            _ => None,
        },
        _ => None,
    }
}

/// Returns `true` if a type of `left` can be a type of `right`, by their
/// shapes alone, `false` otherwise.
fn are_related(model: &SemanticModel, left: &Shape, right: &Shape) -> bool {
    if let (Some(left), Some(right)) = (number_of_member(left), number_of_member(right)) {
        return left == right;
    }
    if let (Some((kind, items)), Some((other_kind, others))) =
        (items_of(model, left), items_of(model, right))
        && matches!(
            (kind, other_kind),
            (ContainerKind::SetView, ContainerKind::Set)
                | (
                    ContainerKind::Set | ContainerKind::SetView,
                    ContainerKind::SetView
                )
        )
    {
        return (items.iter().zip(&others)).all(|(a, b)| are_related(model, a, b));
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
        (Shape::Instance(a, args), Shape::Instance(b, others)) if a == b => {
            (args.iter().zip(others)).all(|(a, b)| are_related(model, a, b))
        }
        (
            Shape::Instance(a, _) | Shape::EnumMember(a, _),
            Shape::Instance(b, _) | Shape::EnumMember(b, _),
        ) => {
            is_abstract(model, a)
                || is_abstract(model, b)
                || descends_from(model, a, |base| base == b)
                || descends_from(model, b, |base| base == a)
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
    is_module(model, class.file, KnownModule::Typing)
        || with_definition(model, class, |model, def| {
            def.bases().iter().any(|base| {
                matches!(
                    base.inferred_type(model),
                    Some(
                        Type::SpecialForm(SpecialFormType::Protocol)
                            | Type::KnownInstance(KnownInstanceType::SubscriptedProtocol(_))
                    )
                )
            })
        })
        .unwrap_or(false)
}

/// Returns `true` if `file` is the file of the module `known`, `false`
/// otherwise.
fn is_module(model: &SemanticModel, file: File, known: KnownModule) -> bool {
    let db = model.db();
    file_to_module(db, db.program_file(file).resolver_file(db))
        .is_some_and(|module| module.is_known(db, known))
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
    // The range of a class that a call makes is the one of the call.
    let node = covering_node(module.syntax().into(), class.range)
        .find_first(|node| match node {
            AnyNodeRef::StmtClassDef(def) => class.range.contains_range(def.name.range()),
            _ => false,
        })
        .ok()?
        .node();
    let AnyNodeRef::StmtClassDef(def) = node else {
        return None;
    };
    Some(read(&SemanticModel::new(db, program_file), def))
}
