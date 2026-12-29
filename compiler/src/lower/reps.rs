//! The rep of a value: the choice of one for a type, the conversion of a value from
//! one to another, and the rep that holds the values of two.

use std::collections::HashMap;

use ty_python_semantic::types::KnownClass;

use super::build::generated_call;
use super::params::MAX_PARAMS;
use super::prelude_class::PreludeClass;
use super::shapes::Shape;
use super::{Lowering, tuple};
use crate::ir::{ArrayId, ClassId, Expr, FuncId, FuncType, FuncTypeId, Rep, Site, Stmt};

/// What a type variable of a copy of a generic function of the prelude
/// stands for. A uniform value of the variable may be an object of any
/// class.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct TypeArg {
    pub(super) rep: Rep,
}

/// The types of the arrays of the program.
#[derive(Default)]
pub(super) struct Arrays {
    /// The type of an array of each type of item.
    pub(super) ids: HashMap<TypeArg, ArrayId>,
    /// The type of the items of each type of array, by its id.
    pub(super) args: Vec<TypeArg>,
}

/// The types of the functions that the program holds as values.
#[derive(Default)]
pub(super) struct FuncTypes {
    pub(super) ids: HashMap<FuncType, FuncTypeId>,
    pub(super) list: Vec<FuncType>,
}

impl Lowering<'_, '_> {
    /// [`Self::rep_of`], with the rep [`Rep::None`] for the value `None`.
    pub(super) fn value_rep(&self, shape: Option<Shape>) -> Option<Rep> {
        match shape {
            Some(Shape::None) => Some(Rep::None),
            shape => self.rep_of(shape),
        }
    }

    /// The rep of an object of `class` for the type arguments `args`.
    /// CPython raises `TypeError` for a key or an item without a `hash` when
    /// it runs, and the compiler refuses the type of such a `dict`, `set` or
    /// `frozenset`.
    fn prelude_object(&self, class: PreludeClass, args: Vec<Shape>) -> Option<Rep> {
        let hashed = matches!(
            class,
            PreludeClass::Dict | PreludeClass::Set | PreludeClass::FrozenSet
        );
        if hashed && !args.first().is_some_and(|key| self.hashable(key)) {
            return None;
        }
        let unit = self.prelude_unit(class.module())?;
        self.prelude_class_with(unit, class.name(), args)
            .map(Rep::Object)
    }

    /// The rep of the values of `shape`, and `None` when the compiler has no
    /// rep for them.
    pub(super) fn rep_of(&self, shape: Option<Shape>) -> Option<Rep> {
        match shape? {
            // In the program, an `int` may be a `bool` and a `float` may be
            // an `int`, so the value keeps its class in a uniform value.
            Shape::Int | Shape::IntLit(_) | Shape::Float if !self.in_prelude() => {
                Some(Rep::Uniform)
            }
            Shape::Int | Shape::IntLit(_) => Some(Rep::Int),
            Shape::Float => Some(Rep::Float),
            Shape::Bool | Shape::BoolLit(_) => Some(Rep::Bool),
            Shape::Str | Shape::StrLit(_) => Some(Rep::Str),
            // A builder of the prelude is a `str` that its code still
            // writes.
            Shape::Instance(class, _)
                if Some(class.file) == self.intrinsics && class.name == "StrBuilder" =>
            {
                Some(Rep::Str)
            }
            Shape::Instance(class, _)
                if Some(class.file) == self.intrinsics && class.name == "I64" =>
            {
                Some(Rep::I64)
            }
            Shape::Instance(class, _)
                if Some(class.file) == self.intrinsics && class.name == "I32" =>
            {
                Some(Rep::I32)
            }
            // The copy of the function knows the operator, and the argument
            // is its code.
            shape if self.is_op(&shape) => Some(Rep::Int),
            // The checker gives an unknown type to the items of `x` after
            // `isinstance(x, list)`. Such an item may be any object.
            Shape::Any => Some(Rep::Uniform),
            Shape::Instance(class, args)
                if Some(class.file) == self.intrinsics && class.name == "Array" =>
            {
                let [item] = <[Shape; 1]>::try_from(args).ok()?;
                Some(Rep::Array(self.array_of(self.type_arg(item)?)))
            }
            Shape::Instance(ref class, ref args)
                if let Some((class, args)) = self.builtin_iterator(class, args) =>
            {
                self.prelude_object(class, args.to_vec())
            }
            Shape::Instance(class, _) if self.is_structural(&class) || self.is_protocol(&class) => {
                Some(Rep::Uniform)
            }
            // An `Enum` of the prelude is an `Enum` of the program.
            Shape::Instance(class, args)
                if !self.classes.borrow().ids.contains_key(&class)
                    && let Some(unit) =
                        self.prelude.iter().find(|unit| unit.file == class.file) =>
            {
                self.prelude_class_with(unit, &class.name, args)
                    .map(Rep::Object)
            }
            Shape::Dict(key, value) => self.prelude_object(PreludeClass::Dict, vec![*key, *value]),
            Shape::Set(item) => self.prelude_object(PreludeClass::Set, vec![*item]),
            Shape::Instance(class, _) if let Some(copy) = self.builtin_exception(&class) => {
                Some(Rep::Object(copy))
            }
            Shape::Instance(class, _) if self.is_object(&class) => Some(Rep::Uniform),
            // An `int` of the prelude is a `Rep::Int`, which holds the value
            // of a member of an `IntEnum` and not the member.
            shape if self.in_prelude() && self.int_enum_of(&shape).is_some() => Some(Rep::Uniform),
            // A member of an `IntEnum` is an `int` of the program, and a
            // member of a `StrEnum` is a `str`.
            shape if self.primitive_enum_of(&shape).is_some() => {
                self.rep_of(Some(self.primitive_shape(shape)))
            }
            Shape::Class(class)
                if (self.classes.borrow().ids.get(&class)).is_some_and(|id| self.is_enum(*id)) =>
            {
                Some(Rep::Object(self.enum_type()))
            }
            Shape::Class(class) | Shape::SubclassOf(class)
                if (self.classes.borrow().ids.get(&class).copied())
                    .is_some_and(|id| self.has_type_object(id))
                    || self.is_builtin_class(&class) =>
            {
                Some(Rep::Object(self.type_class()))
            }
            Shape::Class(class) if self.is_typed_dict_class(&class) => {
                Some(Rep::Object(self.type_class()))
            }
            // `type[object]` is an instance of `type`.
            Shape::Instance(class, _)
                if class.known == Some(KnownClass::Type) && self.is_builtin_class(&class) =>
            {
                Some(Rep::Object(self.type_class()))
            }
            Shape::Instance(class, _) | Shape::EnumMember(class, _) => self
                .classes
                .borrow()
                .ids
                .get(&class)
                .copied()
                .map(Rep::Object),
            Shape::Tuple(items) => {
                let items = items
                    .into_iter()
                    .map(|item| self.value_rep(Some(item)))
                    .collect::<Option<Vec<_>>>()?;
                Some(Rep::Object(match items.len() > tuple::MAX_FIELDS {
                    true => self.object_tuple_class(),
                    false => self.tuple_class(items),
                }))
            }
            Shape::TupleOf(item) => self.prelude_object(PreludeClass::Tuple, vec![*item]),
            Shape::List(item) => self.prelude_object(PreludeClass::List, vec![*item]),
            Shape::Callable(params, ret, defaults) if params.len() < MAX_PARAMS => {
                let params = params
                    .into_iter()
                    .map(|param| self.rep_of(Some(param)))
                    .collect::<Option<Vec<_>>>()?;
                let ret = self.value_rep(Some(*ret))?;
                Some(Rep::Func(self.func_type_with(params, ret, defaults)))
            }
            Shape::Function(def) if let Some((_, ty)) = self.inner_defs.borrow().get(&def) => {
                Some(Rep::Func(*ty))
            }
            shape if let Some(builtin) = self.builtin_func_in(&shape) => {
                Some(Rep::Func(self.builtin_func_type(builtin)))
            }
            Shape::Function(def) => {
                let func = *self.funcs.borrow().ids.get(&def)?;
                if self.funcs.borrow().get(func).gathers() {
                    return None;
                }
                Some(Rep::Func(self.value_type(func)))
            }
            Shape::BoundMethod(receiver, def)
                if let Some(Rep::Object(class)) = self.rep_of(Some((*receiver).clone()))
                    && self.prelude_file(class).is_some() =>
            {
                self.bound_builtin(class, &def).map(Rep::Func)
            }
            Shape::BoundMethod(receiver, def)
                if let Some(ty) = self.protocol_method_type(&receiver, &def) =>
            {
                Some(Rep::Func(ty))
            }
            // The function of a method has `self` first. A decorated
            // method, as a `classmethod`, has no bound method as a value.
            Shape::BoundMethod(_, def) => {
                let func = *self.funcs.borrow().ids.get(&def)?;
                let decorated = (self.funcs.borrow().get(func).def)
                    .is_none_or(|def| !def.decorator_list.is_empty());
                if decorated {
                    return None;
                }
                self.bound_type(func).map(Rep::Func)
            }
            Shape::TypeVar(var) => self
                .context
                .types
                .borrow()
                .iter()
                .find(|(name, _)| *name == var.name)
                .map(|(_, arg)| arg.rep),
            Shape::Union(shapes) => {
                let reps = shapes
                    .into_iter()
                    .map(|shape| self.value_rep(Some(shape)))
                    .collect::<Option<Vec<_>>>()?;
                self.join_all(reps)
            }
            _ => None,
        }
    }

    /// The type of a function with parameters of `params` and a result of
    /// `ret`, which the first call for it creates.
    pub(super) fn func_type(&self, params: Vec<Rep>, ret: Rep) -> FuncTypeId {
        self.func_type_with(params, ret, 0)
    }

    /// [`Self::func_type`] where the last `defaults` parameters have a
    /// default. The type with one default less comes first, since the
    /// struct of a value of the type is a subtype of its struct.
    pub(super) fn func_type_with(&self, params: Vec<Rep>, ret: Rep, defaults: usize) -> FuncTypeId {
        let ty = FuncType {
            params,
            ret,
            defaults,
        };
        if let Some(id) = self.func_types.borrow().ids.get(&ty) {
            return *id;
        }
        if let Some(fewer) = defaults.checked_sub(1) {
            self.func_type_with(ty.params.clone(), ty.ret, fewer);
        }
        let mut types = self.func_types.borrow_mut();
        let id = FuncTypeId::new(types.list.len());
        types.list.push(ty.clone());
        types.ids.insert(ty, id);
        id
    }

    /// The parameters and the result of the type of function `ty`.
    pub(super) fn func_type_of(&self, ty: FuncTypeId) -> FuncType {
        self.func_types
            .borrow()
            .list
            .get(ty.index())
            .expect("a type of function of the program")
            .clone()
    }

    /// The type of an array whose items have the type `arg`, which the
    /// first call for it creates.
    fn array_of(&self, arg: TypeArg) -> ArrayId {
        let mut arrays = self.arrays.borrow_mut();
        if let Some(array) = arrays.ids.get(&arg) {
            return *array;
        }
        let array = ArrayId::new(arrays.args.len());
        arrays.args.push(arg.clone());
        arrays.ids.insert(arg, array);
        array
    }

    /// What a type variable stands for when a generic class of the prelude
    /// takes `shape` for it. A type variable of the copy that the lowering
    /// is in stands for what it stands for there.
    pub(super) fn type_arg(&self, shape: Shape) -> Option<TypeArg> {
        if let Shape::TypeVar(var) = &shape {
            let types = self.context.types.borrow();
            return types
                .iter()
                .find(|(name, _)| *name == var.name)
                .map(|(_, arg)| arg.clone());
        }
        // No value has the type `Never`, so an argument of it, as the item
        // of the `list[Never]` of `[i for i in ()]`, may take any object.
        if shape == Shape::Never {
            return Some(TypeArg { rep: Rep::Uniform });
        }
        let rep = self.rep_of(Some(shape))?;
        Some(TypeArg { rep })
    }

    /// The type of each item of an array of the type `array`.
    pub(super) fn array_arg(&self, array: ArrayId) -> TypeArg {
        self.arrays
            .borrow()
            .args
            .get(array.index())
            .expect("a type of array of the program")
            .clone()
    }

    /// The arrays that `func`, a method of the prelude, takes after `self`.
    pub(super) fn array_params<const N: usize>(&self, func: FuncId) -> [ArrayId; N] {
        let funcs = self.funcs.borrow();
        let params = funcs.get(func).params.iter().skip(1);
        let arrays: Vec<ArrayId> = params
            .map(|rep| match rep {
                Rep::Array(array) => *array,
                _ => unreachable!("the method takes arrays alone"),
            })
            .collect();
        arrays.try_into().expect("the method takes N arrays")
    }

    /// A new object of `class`, a copy of `List`, `Set` or `Dict`, with
    /// `items`, which the method `done` puts in. `Dict.done` takes the keys
    /// and then the values. The items have the rep of the ones of the array.
    pub(super) fn new_done<const N: usize>(
        &self,
        class: ClassId,
        items: [Vec<Expr>; N],
        site: Site,
    ) -> Expr {
        let done = self.method_func(class, "done").expect("a class with done");
        let arrays = (self.array_params::<N>(done).into_iter().zip(items))
            .map(|(array, items)| Expr::Array { array, items });
        let object = self.new_copy(class, Vec::new(), site);
        let args = std::iter::once(object).chain(arrays).collect();
        generated_call(done, args, Rep::Object(class), site)
    }

    /// Returns `true` if a uniform value may hold a value of `rep`, `false`
    /// otherwise. An array and an integer of the machine are values of the
    /// prelude alone.
    fn in_uniform(&self, rep: Rep) -> bool {
        !matches!(rep, Rep::Array(_) | Rep::I64 | Rep::I32)
    }

    /// `value`, which every rep with a class or a number has, as a uniform
    /// value.
    pub(super) fn uniform(&self, value: Expr) -> Expr {
        self.coerce(value, Rep::Uniform).expect("a uniform value")
    }

    /// `value` as an argument of a function of the compiler, for a
    /// parameter of the rep of [`arg_rep`].
    pub(super) fn as_arg(&self, value: Expr) -> Expr {
        match value.rep() {
            Rep::None => self.uniform(value),
            _ => value,
        }
    }

    /// `value` as a value of `rep`, and `None` when a variable of `rep`
    /// does not hold it. A tuple goes to a tuple of another class through
    /// a conversion.
    pub(super) fn coerce(&self, value: Expr, rep: Rep) -> Option<Expr> {
        let from = value.rep();
        if from == rep {
            return Some(value);
        }
        if !self.holds(rep, from) {
            if let (Rep::Func(from), Rep::Func(to)) = (from, rep) {
                return self.adapt_func(value, from, to);
            }
            if let Rep::Func(to) = rep {
                return self.str_as_func(value, to);
            }
            return self.convert_tuple(value, rep);
        }
        // The value goes on as it was before the conversion of its tuple,
        // so a `NamedTuple` keeps its class.
        let value = match rep {
            Rep::Uniform => self.goes_on(value),
            _ => value,
        };
        if value.rep() == rep {
            return Some(value);
        }
        Some(Expr::Widen {
            value: Box::new(value),
            rep,
        })
    }

    /// `value` as a value of `rep`, and `None` when no conversion gives
    /// it. A uniform value narrows to `rep`, a type that the checker gives
    /// the value, which may stop the program at `site`.
    pub(super) fn coerce_or_narrow(&self, value: Expr, rep: Rep, site: Site) -> Option<Expr> {
        match value.rep() {
            Rep::Uniform if self.narrows_to(rep) => Some(self.narrow(value, rep, site)),
            _ => self.coerce(value, rep),
        }
    }

    /// Returns `true` if a uniform value of a type that the checker gives
    /// `rep` narrows to `rep`, `false` otherwise. A value of `float` may be
    /// an `int`, which stays a uniform value.
    pub(super) fn narrows_to(&self, rep: Rep) -> bool {
        !matches!(rep, Rep::Uniform | Rep::Float) && self.holds(Rep::Uniform, rep)
    }

    /// Returns `true` if a variable of `rep` holds the values of `value`,
    /// `false` otherwise. A variable of a class holds an object of a class
    /// that descends from it.
    pub(super) fn holds(&self, rep: Rep, value: Rep) -> bool {
        match (rep, value) {
            (Rep::Func(to), Rep::Func(from)) => {
                let types = self.func_types.borrow();
                let get = |ty: FuncTypeId| types.list.get(ty.index()).expect("a type of function");
                let (to, from) = (get(to), get(from));
                to.params == from.params && to.ret == from.ret && to.defaults <= from.defaults
            }
            (Rep::Object(class), Rep::Object(other))
            | (Rep::ObjectOrNone(class), Rep::Object(other) | Rep::ObjectOrNone(other)) => {
                self.descends(other, class)
            }
            (Rep::ObjectOrNone(_), Rep::None) => true,
            (Rep::StrOrNone, _) => matches!(value, Rep::Str | Rep::None | Rep::StrOrNone),
            (Rep::Uniform, _) => self.in_uniform(value),
            (Rep::Integer, _) => matches!(value, Rep::Int | Rep::Integer),
            _ => rep == value,
        }
    }

    /// The narrowest rep that holds the values of `a` and the values of
    /// `b`, and `None` when an array meets a value of another type, which
    /// no rep holds.
    pub(super) fn join(&self, a: Rep, b: Rep) -> Option<Rep> {
        let pair = [a, b];
        Some(if self.holds(a, b) {
            a
        } else if self.holds(b, a) {
            b
        } else if pair
            .iter()
            .all(|rep| matches!(rep, Rep::Str | Rep::None | Rep::StrOrNone))
        {
            Rep::StrOrNone
        } else if let Some(class) = self.common_class(a, b) {
            match pair.iter().all(|rep| matches!(rep, Rep::Object(_))) {
                true => Rep::Object(class),
                false => Rep::ObjectOrNone(class),
            }
        } else if pair.iter().all(|rep| self.in_uniform(*rep)) {
            Rep::Uniform
        } else {
            return None;
        })
    }

    /// The nearest class that the objects of `a` and of `b` descend from,
    /// where `None` may stand in either, and `None` when they have no such
    /// class.
    fn common_class(&self, a: Rep, b: Rep) -> Option<ClassId> {
        match (a.class(), b.class()) {
            (Some(class), None) if b == Rep::None => Some(class),
            (None, Some(class)) if a == Rep::None => Some(class),
            (Some(a), Some(b)) => self
                .classes
                .borrow()
                .chain(a)
                .find(|class| self.descends(b, *class)),
            _ => None,
        }
    }

    /// `then` when `cond` holds and `else_` otherwise, as a value of the
    /// join of the two, and `None` when they have no join.
    pub(super) fn either(&self, cond: Expr, then: Expr, else_: Expr) -> Option<Expr> {
        let rep = self.join(then.rep(), else_.rep())?;
        let widen = |value| Box::new(self.coerce(value, rep).expect("the join holds both values"));
        Some(Expr::IfElse {
            cond: Box::new(cond),
            then: widen(then),
            else_: widen(else_),
        })
    }

    /// The join of all of `reps`, and `None` when `reps` is empty or has
    /// no join.
    pub(super) fn join_all(&self, reps: impl IntoIterator<Item = Rep>) -> Option<Rep> {
        let mut reps = reps.into_iter();
        let first = reps.next()?;
        reps.try_fold(first, |a, b| self.join(a, b))
    }

    /// `value`, which a test of the prelude found to be of `rep`. A value of
    /// a rep that never holds one of `rep` never gets past the test.
    pub(super) fn as_rep(&self, value: Expr, rep: Rep) -> Expr {
        if value.rep() == rep {
            return value;
        }
        if self.holds(value.rep(), rep) {
            return Expr::Narrow {
                value: Box::new(value),
                rep,
            };
        }
        let none = match rep {
            Rep::Bool => Expr::Bool(false),
            Rep::Float => Expr::Float(0.0),
            Rep::Str => Expr::Str(String::new()),
            _ => Expr::Int(0),
        };
        Expr::Block {
            stmts: vec![Stmt::Expr(value), Stmt::Unreachable],
            value: Box::new(none),
        }
    }
}

/// The rep of the parameter of a function of the compiler for an argument
/// of `rep`. A value of `None` has no local of its own, so its parameter
/// is uniform.
pub(super) fn arg_rep(rep: Rep) -> Rep {
    if rep == Rep::None { Rep::Uniform } else { rep }
}
