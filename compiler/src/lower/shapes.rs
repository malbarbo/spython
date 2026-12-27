//! The queries of the checker, with no type variable but the ones of the
//! prelude. Every module of the lowering asks for a type here, and none asks
//! the checker itself, so no other code knows that a program has type
//! variables.
//!
//! A function or a class of a program has one copy, where a value of a type
//! variable may be of any type that the variable takes. A place that holds
//! one, as a parameter, a field, a result or an item of a tuple, has the type
//! `object`, whatever the bound: a caller with a class below the bound
//! narrows the value that it reads to its class. An expression has the type
//! of the bound, which the read narrows the value to. The items of a
//! container, as a `list`, are uniform values for every type, and keep the
//! bound too.
//!
//! The variables of the prelude stay, since its functions have a copy for
//! each rep.

use ruff_db::files::File;
use ruff_python_ast as ast;
use ty_module_resolver::{KnownModule, Module, file_to_module};
use ty_python_semantic::types::lowering;
pub(super) use ty_python_semantic::types::lowering::{
    ArgBinding, Builtin, CallTarget, ClassId, ClassInfo, DefId, Field, FunctionInfo, Param, Shape,
    TypeVarShape, builtins_satisfying, class_object_satisfies, is_definitely_bound,
    is_implicit_global, object_shape, satisfies,
};
use ty_python_semantic::{Db, HasType, SemanticModel};

/// What a type is the type of.
#[derive(Clone, Copy)]
enum Role {
    /// A place that holds a value for any type argument.
    Place,
    /// A value that an expression reads, or an item of a container.
    Value,
}

/// [`lowering::expr_shape`] without the type variables of the program.
pub(super) fn expr_shape<T: HasType + ?Sized>(
    model: &SemanticModel<'_>,
    expr: &T,
) -> Option<Shape> {
    lowering::expr_shape(model, expr).map(|shape| erase(model, shape, Role::Value))
}

/// The most characters of a type in a message.
const TYPE_LIMIT: usize = 80;

/// The type of `node` as the checker writes it in its messages, cut when it
/// is long. `None` for a node without a type.
pub(super) fn type_text<T: HasType + ?Sized>(
    model: &SemanticModel<'_>,
    node: &T,
) -> Option<String> {
    let ty = node.inferred_type(model)?;
    let text = (ty.display(model.db(), &model.program_environment())).to_string();
    Some(cut(text, TYPE_LIMIT))
}

/// `text`, with `...` for what is after its first `limit` characters.
fn cut(mut text: String, limit: usize) -> String {
    if let Some((end, _)) = text.char_indices().nth(limit) {
        text.truncate(end);
        text.push_str("...");
    }
    text
}

/// [`lowering::declared_shape`] without the type variables of the program.
pub(super) fn declared_shape(model: &SemanticModel<'_>, ann: &ast::StmtAnnAssign) -> Option<Shape> {
    lowering::declared_shape(model, ann).map(|shape| erase(model, shape, Role::Place))
}

/// [`lowering::slot_shape`] without the type variables of the program.
pub(super) fn slot_shape(model: &SemanticModel<'_>, target: &ast::Expr) -> Option<Shape> {
    lowering::slot_shape(model, target).map(|shape| erase(model, shape, Role::Place))
}

/// [`lowering::named_shape`] without the type variables of the program.
pub(super) fn named_shape(model: &SemanticModel<'_>, named: &ast::ExprNamed) -> Option<Shape> {
    lowering::named_shape(model, named).map(|shape| erase(model, shape, Role::Place))
}

/// [`lowering::function_info`] without the type variables of the program.
pub(super) fn function_info(
    model: &SemanticModel<'_>,
    def: &ast::StmtFunctionDef,
) -> Option<FunctionInfo> {
    let FunctionInfo { id, params, ret } = lowering::function_info(model, def)?;
    let params = params.into_iter().map(|param| Param {
        shape: erase(model, param.shape, Role::Place),
        ..param
    });
    Some(FunctionInfo {
        id,
        params: params.collect(),
        ret: erase(model, ret, Role::Place),
    })
}

/// [`lowering::class_info`] without the type variables of the program.
pub(super) fn class_info(model: &SemanticModel<'_>, def: &ast::StmtClassDef) -> Option<ClassInfo> {
    let info = lowering::class_info(model, def)?;
    let fields = |fields: Vec<Field>| -> Vec<Field> {
        (fields.into_iter())
            .map(|field| Field {
                shape: erase(model, field.shape, Role::Place),
                ..field
            })
            .collect()
    };
    Some(ClassInfo {
        base: info.base.map(|base| erase(model, base, Role::Value)),
        instance_attributes: fields(info.instance_attributes),
        dataclass_fields: info.dataclass_fields.map(fields),
        ..info
    })
}

/// [`lowering::call_target`] without the type variables of the program.
pub(super) fn call_target(model: &SemanticModel<'_>, call: &ast::ExprCall) -> Option<CallTarget> {
    Some(match lowering::call_target(model, call)? {
        CallTarget::Method {
            receiver,
            class,
            def,
        } => CallTarget::Method {
            receiver: erase(model, receiver, Role::Value),
            class,
            def,
        },
        CallTarget::Other(shape) => CallTarget::Other(erase(model, shape, Role::Value)),
        target @ (CallTarget::Function(_) | CallTarget::Constructor(_)) => target,
    })
}

/// [`lowering::call_bindings`] without the type variables of the program.
pub(super) fn call_bindings(
    model: &SemanticModel<'_>,
    call: &ast::ExprCall,
) -> Option<Vec<ArgBinding>> {
    let bindings = lowering::call_bindings(model, call)?.into_iter();
    let erased = bindings.map(|binding| ArgBinding {
        parameter_shape: (binding.parameter_shape).map(|shape| erase(model, shape, Role::Place)),
        ..binding
    });
    Some(erased.collect())
}

/// [`lowering::shared_constraints`] without the type variables of the
/// program.
pub(super) fn shared_constraints(
    model: &SemanticModel<'_>,
    left: &ast::Expr,
    right: &ast::Expr,
) -> Option<Vec<Shape>> {
    let constraints = lowering::shared_constraints(model, left, right)?.into_iter();
    let erased = constraints.map(|shape| erase(model, shape, Role::Value));
    Some(erased.collect())
}

/// Returns `true` if the annotation of `ann` has a type variable of the
/// program, `false` otherwise.
pub(super) fn declares_type_var(model: &SemanticModel<'_>, ann: &ast::StmtAnnAssign) -> bool {
    // The erasure changes nothing but the type variables.
    lowering::declared_shape(model, ann)
        .is_some_and(|shape| erase(model, shape.clone(), Role::Place) != shape)
}

/// `shape`, the type of `role`, with the upper bound or `object` in the
/// place of each type variable that the prelude does not define.
fn erase(model: &SemanticModel<'_>, shape: Shape, role: Role) -> Shape {
    let all = |shapes: Vec<Shape>, role| -> Vec<Shape> {
        (shapes.into_iter())
            .map(|shape| erase(model, shape, role))
            .collect()
    };
    let boxed = |shape: Box<Shape>, role| Box::new(erase(model, *shape, role));
    match shape {
        Shape::TypeVar(var) if is_of_prelude(model.db(), &var) => Shape::TypeVar(var),
        Shape::TypeVar(var) => match role {
            Role::Place => object_shape(model),
            Role::Value => *var.upper_bound,
        },
        Shape::Tuple(items) => Shape::Tuple(all(items, Role::Place)),
        Shape::Callable(params, ret, defaults) => {
            Shape::Callable(all(params, Role::Place), boxed(ret, Role::Place), defaults)
        }
        Shape::Union(shapes) => Shape::Union(all(shapes, role)),
        Shape::List(item) => Shape::List(boxed(item, Role::Value)),
        Shape::Set(item) => Shape::Set(boxed(item, Role::Value)),
        Shape::TupleOf(item) => Shape::TupleOf(boxed(item, Role::Value)),
        Shape::Dict(key, value) => Shape::Dict(boxed(key, Role::Value), boxed(value, Role::Value)),
        Shape::Instance(class, args) => Shape::Instance(class, all(args, Role::Value)),
        Shape::BoundMethod(receiver, def) => Shape::BoundMethod(boxed(receiver, Role::Value), def),
        Shape::Int
        | Shape::IntLit(_)
        | Shape::Float
        | Shape::Bool
        | Shape::BoolLit(_)
        | Shape::Str
        | Shape::StrLit(_)
        | Shape::None
        | Shape::Class(_)
        | Shape::SubclassOf(_)
        | Shape::EnumMember(..)
        | Shape::Function(_)
        | Shape::Module(_)
        | Shape::TypeForm
        | Shape::Never
        | Shape::Any
        | Shape::Other(_) => shape,
    }
}

/// Returns `true` if a module of the prelude defines `var`, `false`
/// otherwise.
fn is_of_prelude(db: &dyn Db, var: &TypeVarShape) -> bool {
    let of_prelude = |file: File| {
        defining_module(db, file).is_some_and(|module| {
            let name = module.name(db).as_str();
            name.split('.').next() == Some(::prelude::PACKAGE)
        })
    };
    var.file.is_some_and(of_prelude)
}

/// Returns `true` if `file` is the `builtins` module, `false` otherwise.
pub(super) fn is_builtins(db: &dyn Db, file: File) -> bool {
    is_module(db, file, KnownModule::Builtins)
}

/// Returns `true` if `file` is the module `_sitebuiltins` of typeshed,
/// `false` otherwise.
pub(super) fn is_site_builtins(db: &dyn Db, file: File) -> bool {
    defining_module(db, file).is_some_and(|m| m.name(db).as_str() == "_sitebuiltins")
}

/// Returns `true` if `file` is the module `known`, `false` otherwise.
pub(super) fn is_module(db: &dyn Db, file: File, known: KnownModule) -> bool {
    defining_module(db, file).is_some_and(|m| m.is_known(db, known))
}

/// The module of `file`, if `file` is one.
fn defining_module(db: &dyn Db, file: File) -> Option<Module<'_>> {
    file_to_module(db, db.program_file(file).resolver_file(db))
}

#[cfg(test)]
mod tests {
    use super::cut;

    #[test]
    fn a_text_is_cut_after_the_limit() {
        assert_eq!(cut("é[int]".to_owned(), 6), "é[int]");
        assert_eq!(cut("é[int]".to_owned(), 5), "é[int...");
    }
}
