//! The structural types of `typing`, as `Iterable[T]`, `Sequence[T]` and
//! `Mapping[K, V]`, whose values keep their own objects in the uniform rep.
//! A call on such a value is the call of a function that the compiler
//! writes once it knows every class that the program makes. The function
//! has an arm for each class whose objects the type takes, and the arm
//! converts the result to the rep of the function.

use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange};
use ty_module_resolver::KnownModule;

use super::build::{generated_call, param, switch, widen};
use super::class::MethodKind;
use super::class::enum_members::VALUE;
use super::number::before_integer;
use super::prelude_class::PreludeClass;
use super::reps::TypeArg;
use super::shapes::{Builtin, ClassId as CheckerClass, Shape, expr_shape, is_module};
use super::{Lowering, unsupported};
use crate::Error;
use crate::ir::{ClassId, Expr, FuncId, Rep, Site, Stmt};

/// A function that calls a method on a uniform value of a structural type.
pub(super) struct Structural {
    call: Call,
    func: FuncId,
}

/// What a [`Structural`] does, which tells two functions apart.
#[derive(Clone, PartialEq, Eq)]
struct Call {
    method: Method,
    /// The type whose classes get an arm.
    kind: Kind,
    /// The reps of the arguments after the value.
    args: Vec<Rep>,
    ret: Rep,
    types: Types,
}

/// The types of a structural type, for a method whose arm converts a value
/// of them.
#[derive(Clone, PartialEq, Eq)]
enum Types {
    /// The method converts no value.
    None,
    /// The item of an `Iterable`, an `Iterator` or a `Sequence`.
    Item(TypeArg),
    /// The types of a `Mapping`, and the type of the default of `get` when
    /// the call gives one.
    Mapping {
        key: TypeArg,
        value: TypeArg,
        default: Option<TypeArg>,
    },
    /// The types of a view of a `dict`.
    View(Vec<TypeArg>),
}

/// A structural type of `typing` that the compiler takes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Iterable,
    Iterator,
    Sequence,
    Mapping,
    KeysView,
    ValuesView,
    ItemsView,
}

impl Kind {
    fn named(name: &str) -> Option<Kind> {
        Some(match name {
            "Iterable" => Kind::Iterable,
            "Iterator" => Kind::Iterator,
            "Sequence" => Kind::Sequence,
            "Mapping" => Kind::Mapping,
            "KeysView" => Kind::KeysView,
            "ValuesView" => Kind::ValuesView,
            "ItemsView" => Kind::ItemsView,
            _ => return None,
        })
    }

    /// The class of the prelude whose copies the type takes, and `None` for `Iterable`, `Iterator` and `Sequence`.
    fn dict_class(self) -> Option<PreludeClass> {
        match self {
            Kind::Iterable | Kind::Iterator | Kind::Sequence => None,
            Kind::Mapping => Some(PreludeClass::Dict),
            Kind::KeysView => Some(PreludeClass::DictKeys),
            Kind::ValuesView => Some(PreludeClass::DictValues),
            Kind::ItemsView => Some(PreludeClass::DictItems),
        }
    }

    /// Returns `true` if a value of the type may be a `str` or a tuple,
    /// `false` otherwise.
    fn takes_str(self) -> bool {
        matches!(self, Kind::Iterable | Kind::Sequence)
    }

    /// Returns `true` if `len` takes a value of the type, `false`
    /// otherwise.
    pub(super) fn has_len(self) -> bool {
        !matches!(self, Kind::Iterable | Kind::Iterator)
    }
}

/// The items of a value of a structural type, as the `for` gives them, from
/// `args`, the types of the type.
pub(super) fn loop_item_shape(kind: Kind, mut args: Vec<Shape>) -> Option<Shape> {
    match kind {
        Kind::ItemsView => Some(Shape::Tuple(args)),
        _ => (!args.is_empty()).then(|| args.swap_remove(0)),
    }
}

/// The structural type of a value, with its types.
#[derive(Clone)]
pub(super) struct Structure {
    pub(super) kind: Kind,
    args: Vec<TypeArg>,
    /// The type of the items that the `for` gives.
    pub(super) item: TypeArg,
}

impl Structure {
    /// `Iterator` of items of `item`.
    pub(super) fn iterator(item: TypeArg) -> Structure {
        Structure {
            kind: Kind::Iterator,
            args: vec![item.clone()],
            item,
        }
    }
}

/// The method of a [`Structural`].
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Method {
    /// `iter`, which gives an iterator of the rep of the function. It has
    /// `hinted` for a builtin that asks for the length of the iterable
    /// after it, as [`Lowering::iter_hinted`] says.
    Iter {
        hinted: bool,
    },
    /// `iter` as a value, which gives the object itself for an iterator and
    /// a new iterator for another iterable, as a uniform value.
    IterValue,
    /// An iterator of the rep of the function that gives the items of an
    /// `Iterator`, without a call of its `__iter__`.
    AsIter,
    /// `next` without a default on an `Iterator`, which gives the item that
    /// `__next__` gives.
    Next,
    /// The `__next__` of an `Iterator` as a value, of the type
    /// [`Lowering::next_type`].
    NextValue,
    /// `reversed`, which gives an iterator of the rep of the function.
    Reversed,
    Len,
    /// `[]` with an `int` on a sequence, which gives an item, or with a key
    /// on a mapping, which gives its value.
    Item,
    /// `[]` with the start, the stop and the step of a slice, each an `int`
    /// or `None`, which gives a sequence of the class of the value.
    Slice,
    /// `in`, whose argument runs before the value.
    Contains,
    /// `index`, with the start and the stop that the call gives.
    Index,
    Count,
    /// `get` with a key, and with the default when the call gives one.
    Get,
    Keys,
    Values,
    Items,
}

impl Method {
    /// Returns `true` if the result of the method holds items of a
    /// sequence, which a tuple of a fixed length converts, `false`
    /// otherwise.
    fn gives_items(self) -> bool {
        matches!(
            self,
            Method::Iter { .. }
                | Method::IterValue
                | Method::AsIter
                | Method::Next
                | Method::NextValue
                | Method::Reversed
                | Method::Item
                | Method::Slice
        )
    }
}

impl Lowering<'_, '_> {
    /// The structural type of `typing` that `class` is, and `None` for a
    /// class that is not one.
    pub(super) fn structural_kind(&self, class: &CheckerClass) -> Option<Kind> {
        // A generator has the operations of an `Iterator`.
        if self.is_generator(class) {
            return Some(Kind::Iterator);
        }
        is_module(self.model().db(), class.file, KnownModule::Typing)
            .then(|| Kind::named(class.name.as_str()))
            .flatten()
    }

    /// Returns `true` if `class` is `Generator` of `typing` or
    /// `GeneratorType`, which the checker gives to a generator expression,
    /// `false` otherwise.
    fn is_generator(&self, class: &CheckerClass) -> bool {
        let module = match class.name.as_str() {
            "Generator" => KnownModule::Typing,
            "GeneratorType" => KnownModule::Types,
            _ => return false,
        };
        is_module(self.model().db(), class.file, module)
    }

    /// The type of the value that a generator of `shape` returns, and
    /// `None` for another type.
    pub(super) fn generator_result(&self, shape: &Shape) -> Option<Shape> {
        match shape {
            Shape::Instance(class, args) if self.is_generator(class) => args.get(2).cloned(),
            _ => None,
        }
    }

    /// Returns `true` if `class` is a structural type of `typing` that the
    /// compiler takes, `false` otherwise.
    pub(super) fn is_structural(&self, class: &CheckerClass) -> bool {
        self.structural_kind(class).is_some()
    }

    /// The structural type of `node`, and `None` for a value of another
    /// type.
    pub(super) fn structure(&self, node: &ast::Expr) -> Option<Structure> {
        self.structure_of(expr_shape(self.model(), node)?)
    }

    /// The structural type of `node` for a use that takes an iterator. A
    /// value of unknown type, which only the library has, is one of values
    /// of unknown type.
    pub(super) fn iterable_structure(&self, node: &ast::Expr) -> Option<Structure> {
        match expr_shape(self.model(), node)? {
            Shape::Any => Some(Structure::iterator(TypeArg { rep: Rep::Uniform })),
            shape => self.structure_of(shape),
        }
    }

    /// Returns `true` if the checker does not know the type of `node`,
    /// `false` otherwise.
    pub(super) fn is_unknown(&self, node: &ast::Expr) -> bool {
        expr_shape(self.model(), node) == Some(Shape::Any)
    }

    /// The structural type of a value of `shape`, and `None` for another
    /// type.
    pub(super) fn structure_of(&self, shape: Shape) -> Option<Structure> {
        let Shape::Instance(class, args) = shape else {
            return None;
        };
        let kind = self.structural_kind(&class)?;
        let item = self.type_arg(loop_item_shape(kind, args.clone())?)?;
        // Only a `yield from` reads the other types of a `Generator`.
        let count = if kind == Kind::Iterator {
            1
        } else {
            args.len()
        };
        let args = (args.into_iter().take(count))
            .map(|arg| self.type_arg(arg))
            .collect::<Option<_>>()?;
        Some(Structure { kind, args, item })
    }

    /// The iterator, a copy of `Iter[T]`, that `method`, `iter` or
    /// `reversed`, gives for `value`, a uniform value of `node`, whose
    /// `for` gives items of `T`.
    pub(super) fn structural_iter(
        &self,
        (node, structure): (&impl Ranged, Structure),
        value: Expr,
        method: Method,
        site: Site,
    ) -> Expr {
        let iter = self.prelude_class(PreludeClass::Iter);
        let ret = (Rep::Object(iter), None);
        self.structural_method((node, structure), method, (value, Vec::new()), ret, site)
    }

    /// The call of `method` on `value`, a uniform value of `node`, whose
    /// structural type is `structure`, with `args` after the value, as a
    /// value of `ret`. `default` is the type of the default of a `get`,
    /// when the call gives one.
    pub(super) fn structural_method(
        &self,
        (node, structure): (&impl Ranged, Structure),
        method: Method,
        (value, args): (Expr, Vec<Expr>),
        (ret, default): (Rep, Option<TypeArg>),
        site: Site,
    ) -> Expr {
        // Without a class to ask for the length, one function does for both.
        let method = match method {
            Method::Iter { hinted } => Method::Iter {
                hinted: hinted && self.sized_iterables.get(),
            },
            method => method,
        };
        // `iter` takes the classes of an `Iterable`, which the functions of
        // each structural type share, and of an `Iterator`, which has the
        // copies of `Iter` alone.
        let kind = match (method, structure.kind) {
            (Method::Iter { .. } | Method::IterValue, Kind::Iterator) => Kind::Iterator,
            (Method::Iter { .. } | Method::IterValue, _) => Kind::Iterable,
            (_, kind) => kind,
        };
        // The arm of `in` that goes over the items of an iterator takes them
        // as values of the item.
        let items = method.gives_items() || (method == Method::Contains && kind != Kind::Sequence);
        let types = match kind {
            Kind::Iterable | Kind::Iterator | Kind::Sequence if items => {
                Types::Item(structure.item)
            }
            Kind::Iterable | Kind::Iterator | Kind::Sequence => Types::None,
            Kind::Mapping => {
                let [key, value] = <[_; 2]>::try_from(structure.args)
                    .unwrap_or_else(|_| unreachable!("a Mapping has two types"));
                Types::Mapping {
                    key,
                    value,
                    default,
                }
            }
            Kind::KeysView | Kind::ValuesView | Kind::ItemsView => Types::View(structure.args),
        };
        // The key of `[]` and of `get` on a `Mapping` takes the rep of the
        // keys when that rep holds it, as a `None` of `str | None` does.
        let key = match (method, &types) {
            (Method::Item | Method::Get, Types::Mapping { key, .. }) => Some(key.rep),
            _ => None,
        };
        // A parameter of a function holds no value of `None`.
        let args: Vec<Expr> = (args.into_iter().enumerate())
            .map(|(i, arg)| match key {
                Some(key) if i == 0 && self.holds(key, arg.rep()) => widen(arg, key),
                _ => arg,
            })
            .map(|arg| match arg.rep() {
                Rep::None => self.uniform(arg),
                _ => arg,
            })
            .collect();
        let call = Call {
            method,
            kind,
            args: args.iter().map(Expr::rep).collect(),
            ret,
            types,
        };
        let mut args = args;
        args.insert(0, value);
        self.structural_call(node, call, args, site)
    }

    /// `call`, the call of the method `attr` on `receiver`, a uniform value
    /// of the structural type `structure`. The method is `index` or `count`
    /// of a `Sequence`, or `get`, `keys`, `values` or `items` of a
    /// `Mapping`. The arguments run in order, after the value.
    pub(super) fn structural_attr_call(
        &self,
        call: &ast::ExprCall,
        attr: &ast::ExprAttribute,
        (receiver, structure): (Expr, Structure),
    ) -> Result<Expr, Error> {
        let (method, least, most) = match (structure.kind, attr.attr.as_str()) {
            (Kind::Sequence, "index") => (Method::Index, 1, 3),
            (Kind::Sequence, "count") => (Method::Count, 1, 1),
            (Kind::Mapping, "get") => (Method::Get, 1, 2),
            (Kind::Mapping, "keys") => (Method::Keys, 0, 0),
            (Kind::Mapping, "values") => (Method::Values, 0, 0),
            (Kind::Mapping, "items") => (Method::Items, 0, 0),
            _ => return Err(unsupported(call, "a call of this method")),
        };
        let given = &call.arguments.args;
        if !call.arguments.keywords.is_empty() || given.len() < least || given.len() > most {
            return Err(unsupported(call, "a call of this method"));
        }
        let mut args = Vec::new();
        for (i, arg) in given.iter().enumerate() {
            args.push(match (method, i) {
                (Method::Index, 1..) => self.integer_value(self.expr(arg)?, arg)?,
                _ => self.expr(arg)?,
            });
        }
        let ret = match method {
            Method::Index | Method::Count => self.int_rep(),
            _ => self
                .rep_of(expr_shape(self.model(), &ast::Expr::Call(call.clone())))
                .ok_or_else(|| unsupported(call, "a call of this method"))?,
        };
        // The default of `get` gives its type to the method of the arm, and
        // a default of `None` goes to the method without it.
        let default = given.get(1).filter(|_| method == Method::Get);
        let default = match default.map(|node| (node, expr_shape(self.model(), node))) {
            None | Some((_, Some(Shape::None))) => None,
            Some((node, shape)) => Some(
                shape
                    .and_then(|shape| self.type_arg(shape))
                    .ok_or_else(|| self.unsupported_type(node, "an argument of this type"))?,
            ),
        };
        let site = self.site(call.range());
        let call = (receiver, args);
        let value = (&*attr.value, structure);
        Ok(self.structural_method(value, method, call, (ret, default), site))
    }

    /// The call of the function of `call` with `args`, the value first.
    /// The argument of `in` runs before the value.
    fn structural_call(&self, node: &impl Ranged, call: Call, args: Vec<Expr>, site: Site) -> Expr {
        let ret = call.ret;
        let contains = call.method == Method::Contains;
        let func = self.structural_func(node, call);
        if !contains {
            return generated_call(func, args, ret, site);
        }
        Expr::Call {
            func,
            args: args.into_iter().rev().collect(),
            order: Some(vec![1, 0]),
            rep: ret,
            site,
            check: None,
        }
    }

    /// The function that gives `iter` of a uniform value of any iterable,
    /// which `node` asks for.
    pub(super) fn iter_func(&self, node: &impl Ranged) -> FuncId {
        let call = Call {
            method: Method::IterValue,
            kind: Kind::Iterable,
            args: Vec::new(),
            ret: Rep::Uniform,
            types: Types::None,
        };
        self.structural_func(node, call)
    }

    /// The function of `call`, which the lowering declares at the first
    /// call, the one of `node`.
    fn structural_func(&self, node: &impl Ranged, call: Call) -> FuncId {
        let known = self
            .structurals
            .borrow()
            .iter()
            .find(|known| known.call == call)
            .map(|known| known.func);
        known.unwrap_or_else(|| {
            let params = std::iter::once(Rep::Uniform)
                .chain(call.args.iter().copied())
                .collect();
            let func = self.reserve(params, call.ret);
            let kind = call.kind;
            (self.structurals.borrow_mut()).push(Structural {
                call: call.clone(),
                func,
            });
            // A refusal of the code points at the first call. An arm may
            // make a class, as an adapter of an iterator, and the function
            // gets the arm of the class in a later round.
            let node = node.range();
            self.define_later(
                func,
                false,
                move |this| {
                    (this.made_classes().into_iter())
                        .filter(|&class| this.takes(kind, class))
                        .collect()
                },
                move |this, made| this.structural_body(&call, node, made),
            );
            func
        })
    }

    /// The code of the function of `call`, with an arm for a `str` and for
    /// each class of `made`, whose objects the method takes.
    /// The checker passes an object whose items the compiler does not
    /// convert, as a tuple that may be a `NamedTuple` or a function, and
    /// the code is unsupported at `node` when such a class has no arm. A
    /// method of a `Sequence` that converts no value does not know the items,
    /// so an object of such a class stops the program when it gets there.
    fn structural_body(
        &self,
        call: &Call,
        node: TextRange,
        made: Vec<ClassId>,
    ) -> Result<Vec<Stmt>, Error> {
        let value = || param(0, Rep::Uniform);
        let mut body = Vec::new();
        let text = || self.as_rep(value(), Rep::Str);
        if call.kind.takes_str()
            && let Some(arm) = self.structural_arm(call, &text, node)?
        {
            body.push(Stmt::If {
                cond: Expr::IsInstance {
                    value: Box::new(value()),
                    rep: Some(Rep::Str),
                    check: None,
                },
                then: vec![Stmt::Return(Some(arm))],
                else_: Vec::new(),
            });
        }
        let mut arms = Vec::new();
        for class in made {
            let object = || Expr::AsExact {
                value: Box::new(value()),
                class,
            };
            let arm = self.structural_arm(call, &object, node).and_then(|arm| {
                arm.ok_or_else(|| unsupported(&node, "an iterable whose items do not convert"))
            });
            match arm {
                Ok(arm) => arms.push((class, Stmt::Return(Some(arm)))),
                Err(error) if self.may_reach(class, call) => return Err(error),
                Err(Error::Unsupported(error))
                    if call.kind == Kind::Sequence && matches!(call.types, Types::None) =>
                {
                    arms.push((class, self.limit_unsupported(&error.what, Site::Caller)));
                }
                Err(_) => {}
            }
        }
        body.push(switch(value, arms, |arm, _| vec![arm]));
        body.push(Stmt::Unreachable);
        Ok(body)
    }

    /// Returns `true` if `node` has a structural type or a protocol whose
    /// values are all objects with an identity, `false` otherwise.
    pub(super) fn always_object(&self, node: &ast::Expr) -> bool {
        if let Some(protocol) = self.protocol_of(node) {
            // A function has an identity, as an object does.
            return (self.protocol_builtins(&protocol).iter())
                .all(|builtin| *builtin == Builtin::Function);
        }
        self.structure(node)
            .is_some_and(|structure| !structure.kind.takes_str())
    }

    /// Returns `true` if a value of `kind` may be an object of `class`,
    /// `false` otherwise. A `Sequence` takes a `list`, a `tuple` and a
    /// `range`, and a `Mapping` takes a `dict`.
    fn takes(&self, kind: Kind, class: ClassId) -> bool {
        // The program never sees a `NextIter`, which holds the `__next__`
        // of an object of the program for a loop.
        if self.is_prelude_class(class, PreludeClass::NextIter) {
            return false;
        }
        match kind {
            Kind::Iterable => true,
            Kind::Iterator => {
                self.is_iterator(class) || self.program_method(class, "__next__").is_some()
            }
            Kind::Sequence => {
                self.is_tuple_like(class)
                    || self.is_prelude_class(class, PreludeClass::List)
                    || self.is_prelude_class(class, PreludeClass::Range)
            }
            _ => kind
                .dict_class()
                .is_some_and(|copied| self.is_prelude_class(class, copied)),
        }
    }

    /// The call of `call` on `object`, a `str` or an object of a class, as
    /// a value of the rep of the function, and `None` when the objects of
    /// the class do not give one. The error of a method of the program
    /// goes to the caller.
    fn structural_arm(
        &self,
        call: &Call,
        object: Object,
        node: TextRange,
    ) -> Result<Option<Expr>, Error> {
        let own = match call.method {
            Method::Index | Method::Count => self.own_sequence_method(call, object, node),
            _ => self.program_arm(call, object(), node),
        };
        let value = match own {
            Some(value) => Some(value?),
            None => match call.method {
                Method::Iter { .. } | Method::IterValue | Method::AsIter => {
                    self.iter_arm(object(), call, ("iter", PreludeClass::StrIter))
                }
                Method::Reversed => {
                    self.iter_arm(object(), call, ("reversed", PreludeClass::StrRevIter))
                }
                Method::Next => self.call_own_method(object, "__next__", Vec::new()),
                Method::NextValue => self.bind_next(object()),
                Method::Len => Some(self.len_arm(object())),
                Method::Item => self.item_arm(object(), call),
                Method::Slice => self.slice_arm(object(), call, node),
                Method::Contains => self.contains_arm(object, call, node)?,
                Method::Index => self.index_arm(object, call),
                Method::Count => self.count_arm(object, call),
                Method::Get => self.get_arm(object(), call),
                Method::Keys => self.call_own_method(object, "keys", Vec::new()),
                Method::Values => self.call_own_method(object, "values", Vec::new()),
                Method::Items => self.call_own_method(object, "items", Vec::new()),
            },
        };
        Ok(value.and_then(|value| self.coerce_or_narrow(value, call.ret, Site::Caller)))
    }

    /// The call of `call` on `object`, an object of a class of the program
    /// with the method that `call` calls, and `None` for another object.
    /// `iter` calls `__iter__` as [`Self::iter_from`] does.
    fn program_arm(
        &self,
        call: &Call,
        object: Expr,
        node: TextRange,
    ) -> Option<Result<Expr, Error>> {
        let class = object.rep().class()?;
        let name = match call.method {
            Method::Iter { .. } | Method::IterValue => "__iter__",
            Method::Next | Method::NextValue | Method::AsIter => "__next__",
            Method::Contains => "__contains__",
            _ => return None,
        };
        let method = self.program_method(class, name)?;
        Some(match call.method {
            Method::AsIter => self.next_iter(&node, (object, class), method, Site::Caller),
            Method::NextValue => (self.check_bound(&node, class, method))
                .map(|()| self.bind_method(object, class, method)),
            Method::Contains => self.special_contains(&node, arg(call, 0), object, Site::Caller),
            Method::Iter { hinted: true } if self.program_method(class, "__len__").is_some() => {
                self.hinted_iter_of_class(&node, object, class, Site::Caller)
            }
            Method::Iter { .. } => self.iter_of_class(&node, object, class, Site::Caller),
            _ => self.special_unary_at(&node, name, object, Site::Caller),
        })
    }

    /// `index` or `count` of `call` on `object`, an object of a `NamedTuple`
    /// with a method or a field of the name, or a `str` that may be a member
    /// of a `StrEnum` with such a method, and `None` for another object.
    fn own_sequence_method(
        &self,
        call: &Call,
        object: Object,
        node: TextRange,
    ) -> Option<Result<Expr, Error>> {
        let name = match call.method {
            Method::Index => "index",
            _ => "count",
        };
        let method_call = |object: Expr, class: ClassId| -> Result<Expr, Error> {
            let args = (0..call.args.len()).map(|i| arg(call, i)).collect();
            (self.method(class, name))
                .filter(|method| method.kind == MethodKind::Instance)
                .and_then(|method| self.arm_call(method.func(), object, args))
                .ok_or_else(|| unsupported(&node, "a method index or count with these parameters"))
        };
        if object().rep() == Rep::Str {
            let own = self.str_enums_with(name);
            if own.is_empty() {
                return None;
            }
            return Some(self.by_own_class(
                (object(), own),
                (&node, Site::Caller),
                &|_| {
                    let value = match call.method {
                        Method::Index => self.index_arm(object, call),
                        _ => self.count_arm(object, call),
                    };
                    Ok(value.expect("a method of a str"))
                },
                &method_call,
            ));
        }
        let class = (object().rep().class()).filter(|class| self.is_fixed_tuple(*class))?;
        if !self.replaces_tuple_method(class, name) {
            return None;
        }
        Some(match self.method(class, name) {
            Some(_) => method_call(object(), class),
            None => Ok(self.call_of_field((object(), class, name), Site::Caller)),
        })
    }

    /// The iterator that `method` gives for `object`, a `str` or an object
    /// of a class, or an object of `str_iter` for a `str`, and `None` for an
    /// object of a class that gives none. A tuple of a fixed length goes as
    /// a tuple of the copy of `Tuple` for the items of `call`.
    fn iter_arm(
        &self,
        object: Expr,
        call: &Call,
        (method, str_iter): (&str, PreludeClass),
    ) -> Option<Expr> {
        if object.rep() == Rep::Str {
            let class = self.prelude_class(str_iter);
            return Some(self.new_copy(class, vec![object], Site::Caller));
        }
        let class = object.rep().class()?;
        if self.is_iterator(class) {
            return (call.method != Method::Reversed).then_some(object);
        }
        if self.classes.borrow().get(class).flag().is_some() {
            let bits = self.field_at(object, class, VALUE);
            return (call.method != Method::Reversed)
                .then(|| self.flag_iter_of(class, bits, Site::Caller));
        }
        // Only the second `iter` of a comprehension gets an iterator without
        // `__iter__`.
        if call.kind == Kind::Iterator && self.prelude_file(class).is_none() {
            return Some(self.sequence_prelude("iterators", "no_iter", vec![self.uniform(object)]));
        }
        let (copy, object) = self.as_tuple_of(object)?;
        self.try_own_call(copy, method, object, Vec::new())
    }

    /// `object`, an object of a class, as an object of the copy of `Tuple`
    /// when it is a tuple of a fixed length, with the class of the result.
    pub(super) fn as_tuple_of(&self, object: Expr) -> Option<(ClassId, Expr)> {
        let class = object.rep().class()?;
        if !self.is_fixed_tuple(class) {
            return Some((class, object));
        }
        let copy = self.prelude_class(PreludeClass::Tuple);
        Some((copy, self.items_as(object, copy)?))
    }

    /// The length of `object`, a `str` or an object of a sequence.
    pub(super) fn len_arm(&self, object: Expr) -> Expr {
        let rep = object.rep();
        if rep == Rep::Str {
            return Expr::Len {
                operand: Box::new(object),
                site: Site::Caller,
            };
        }
        if let Some(class) = self.fixed_tuple(rep) {
            return self.tuple_len(object, class);
        }
        let class = rep.class().expect("a sequence");
        self.try_own_call(class, "__len__", object, Vec::new())
            .expect("a sequence with __len__")
    }

    /// The item of `object`, a `str` or an object of a sequence, at the
    /// `int` of `call`.
    fn item_arm(&self, object: Expr, call: &Call) -> Option<Expr> {
        let index = arg(call, 0);
        if object.rep() == Rep::Str {
            return Some(Expr::Index {
                value: Box::new(object),
                index: Box::new(self.small_index(index)),
                site: Site::Caller,
            });
        }
        let (class, object) = self.as_tuple_of(object)?;
        // An index of a `range` may have any size.
        let index = match self.takes_small(Rep::Object(class), "__getitem__") {
            true => self.small_index(index),
            false => self.uniform(index),
        };
        self.try_own_call(class, "__getitem__", object, vec![index])
    }

    /// `index`, the key of a subscript, as one of 31 bits when it is an
    /// `int`.
    pub(super) fn small_index(&self, index: Expr) -> Expr {
        if index.rep() != Rep::Integer {
            return index;
        }
        let args = vec![self.uniform(before_integer(index))];
        self.prelude_call_exact_at(("sizes", "index"), args, Site::Caller)
            .expect("a function of the prelude")
    }

    /// The slice of `object`, a `str` or an object of a sequence, by the
    /// start, the stop and the step of `call`, as a value of the class of
    /// `object`. A tuple of a fixed length gives a tuple of a copy of
    /// `Tuple`.
    fn slice_arm(&self, object: Expr, call: &Call, node: TextRange) -> Option<Expr> {
        let bounds = (0..3).map(|i| arg(call, i));
        if object.rep() == Rep::Str {
            let args = std::iter::once(object).chain(bounds).collect();
            return Some(self.sequence_prelude("str", "slice_step", args));
        }
        let (class, object) = self.as_tuple_of(object)?;
        let module = self.prelude_unit_of(self.prelude_file(class)?).prelude()?;
        let args = std::iter::once(object).chain(bounds).collect();
        self.prelude_call_at(&node, (module, "slice_step"), args, Site::Caller)
            .ok()
    }

    /// `x in object`, with the `x` of `call`, where `object` is a `str` or an
    /// object of a class that the type of `call` takes. The arms follow
    /// the order of `PySequence_Contains`: the method of a class of the
    /// prelude, and then the items of the iterator of the object. The
    /// `__contains__` of a class of the program goes by [`Self::program_arm`].
    fn contains_arm(
        &self,
        object: Object,
        call: &Call,
        node: TextRange,
    ) -> Result<Option<Expr>, Error> {
        let x = || arg(call, 0);
        if object().rep() == Rep::Str {
            return Ok(Some(match x().rep() {
                Rep::Str => self.sequence_prelude("str", "is_in", vec![x(), object()]),
                _ => self.sequence_prelude(
                    "sequence",
                    "str_contains",
                    vec![object(), self.uniform(x())],
                ),
            }));
        }
        let Some(class) = object().rep().class() else {
            return Ok(None);
        };
        let names = ("__contains__", "contains_object");
        // CPython calls the `__contains__` of the class and never iterates
        // over it, so a copy without a method for `x` refuses the program.
        if self.is_fixed_tuple(class)
            || (self.prelude_file(class).is_some() && self.method_func(class, names.0).is_some())
        {
            return Ok(self.object_method(object, call, names, Vec::new));
        }
        if self.classes.borrow().get(class).flag().is_some() {
            return Ok(Some(self.flag_contains_any(class, &x, object)));
        }
        // CPython goes over the items of the iterator of the object.
        let iter = self.prelude_class(PreludeClass::Iter);
        let iter_call = Call {
            method: Method::Iter { hinted: false },
            kind: call.kind,
            args: Vec::new(),
            ret: Rep::Object(iter),
            types: call.types.clone(),
        };
        let Some(it) = self.structural_arm(&iter_call, object, node)? else {
            return Ok(None);
        };
        let func = self
            .method_func(iter, names.0)
            .expect("the __contains__ of Iter");
        let param = self.funcs.borrow().get(func).params.get(1).copied();
        Ok(match param {
            Some(rep) if self.holds(rep, x().rep()) => {
                self.try_own_call(iter, names.0, it, vec![x()])
            }
            _ => self.try_own_call(iter, names.1, it, vec![self.uniform(x())]),
        })
    }

    /// The call of the method `name` of the class of `object` with the `x`
    /// of `call` and `rest`, or of `object_name`, which takes an `x` of any
    /// type, when `name` does not take it, and `None` when the class has
    /// neither. A tuple of a fixed length goes to the function
    /// `object_name` of the module `sequence`, which goes over its items.
    fn object_method(
        &self,
        object: Object,
        call: &Call,
        (name, object_name): (&str, &str),
        rest: impl Fn() -> Vec<Expr>,
    ) -> Option<Expr> {
        let x = || arg(call, 0);
        let with = |x: Expr| std::iter::once(x).chain(rest()).collect();
        if self.holds_fixed_tuple(object().rep()) {
            let args = std::iter::once(self.uniform(object()))
                .chain(with(self.uniform(x())))
                .collect();
            return Some(self.sequence_prelude("sequence", object_name, args));
        }
        (self.call_own_method(object, name, with(x())))
            .or_else(|| self.call_own_method(object, object_name, with(self.uniform(x()))))
    }

    /// Returns `true` if a value of `rep` is a tuple of two items, which
    /// `in` on a view of the pairs of a `dict` takes, `false` otherwise.
    /// The checker takes a tuple of two items alone there.
    pub(super) fn is_pair(&self, rep: Rep) -> bool {
        self.fixed_tuple(rep)
            .is_some_and(|class| self.field_count(class) == 2)
    }

    /// `object.index(x)`, with the `x`, the start and the stop of `call`,
    /// where `object` is a `str` or an object of a sequence.
    fn index_arm(&self, object: Object, call: &Call) -> Option<Expr> {
        let x = || arg(call, 0);
        let bound = |i: usize| match call.args.get(i) {
            Some(_) => self.uniform(arg(call, i)),
            None => self.uniform(Expr::None),
        };
        if object().rep() == Rep::Str {
            let (name, x) = match x().rep() {
                Rep::Str => (("str", "index"), x()),
                _ => (("sequence", "str_index_of"), self.uniform(x())),
            };
            let args = vec![object(), x, bound(1), bound(2)];
            return Some(self.sequence_prelude(name.0, name.1, args));
        }
        let class = object().rep().class()?;
        let names = ("index", "index_object");
        if !self.is_prelude_class(class, PreludeClass::Range) {
            return self.object_method(object, call, names, || vec![bound(1), bound(2)]);
        }
        // The method of `range` takes neither a start nor a stop.
        let given = call.args.len();
        if given > 1 {
            let given = Expr::Int(i32::try_from(given).expect("few arguments"));
            return Some(self.sequence_prelude("sequence", "range_index_arguments", vec![given]));
        }
        // `index` of a range takes an `int` alone, as a value of any type.
        self.call_own_method(object, "index", vec![self.uniform(x())])
    }

    /// `object.count(x)`, with the `x` of `call`, where `object` is a `str`
    /// or an object of a sequence.
    fn count_arm(&self, object: Object, call: &Call) -> Option<Expr> {
        let x = || arg(call, 0);
        if object().rep() == Rep::Str {
            return Some(match x().rep() {
                Rep::Str => {
                    let args = vec![
                        object(),
                        x(),
                        self.uniform(Expr::None),
                        self.uniform(Expr::None),
                    ];
                    self.sequence_prelude("str", "count", args)
                }
                _ => self.sequence_prelude(
                    "sequence",
                    "str_count_of",
                    vec![object(), self.uniform(x())],
                ),
            });
        }
        self.object_method(object, call, ("count", "count_object"), Vec::new)
    }

    /// `object.get(key)` or `object.get(key, default)`, with the arguments of
    /// `call`, where `object` is an object of a `dict`. A default of `None`
    /// goes to `get`, and another one to `get_or`, whose type variable
    /// stands for the type of the default.
    fn get_arm(&self, object: Expr, call: &Call) -> Option<Expr> {
        let class = object.rep().class()?;
        let key = arg(call, 0);
        let Types::Mapping {
            default: Some(default),
            ..
        } = &call.types
        else {
            return self.try_own_call(class, "get", object, vec![key]);
        };
        let def = self.method(class, "get_or")?.def;
        let func = self.generic_copy_method(class, def, vec![default.clone()]);
        self.arm_call(func, object, vec![key, arg(call, 1)])
    }

    /// The call of the method `name` of the class of `object`, an object of
    /// a class of the prelude, with `args`, and `None` for a tuple of a
    /// fixed length or when a parameter does not hold its argument.
    fn call_own_method(&self, object: Object, name: &str, args: Vec<Expr>) -> Option<Expr> {
        let class = object().rep().class()?;
        if self.is_fixed_tuple(class) {
            return None;
        }
        self.try_own_call(class, name, object(), args)
    }

    /// The call of the function `name` of the module `module` of the
    /// prelude with `args`, in the code of a function of a structural type.
    fn sequence_prelude(&self, module: &str, name: &str, args: Vec<Expr>) -> Expr {
        self.prelude_call_exact_at((module, name), args, Site::Caller)
            .expect("a function of the prelude")
    }

    /// The call of the method `name` of `class`, a class of the prelude, on
    /// `object`, with `args`, and `None` when the class has no such method
    /// or a parameter does not hold its argument.
    fn try_own_call(
        &self,
        class: ClassId,
        name: &str,
        object: Expr,
        args: Vec<Expr>,
    ) -> Option<Expr> {
        self.prelude_file(class)?;
        self.arm_call(self.dispatched_func(class, name)?, object, args)
    }

    /// The call of `func`, a method, on `object`, with `args` and the
    /// defaults of the parameters after them, and `None` when a parameter
    /// has no argument or does not hold it.
    fn arm_call(&self, func: FuncId, object: Expr, mut args: Vec<Expr>) -> Option<Expr> {
        let params = {
            let funcs = self.funcs.borrow();
            let sig = funcs.get(func);
            let missing = (sig.fills.iter().zip(&sig.params)).skip(1 + args.len());
            args.extend(missing.map_while(|(fill, rep)| fill.load(*rep)));
            sig.params.clone()
        };
        if params.len() != 1 + args.len() {
            return None;
        }
        let args = (args.into_iter().zip(params.iter().skip(1)))
            .map(|(arg, rep)| self.coerce(arg, *rep))
            .collect::<Option<Vec<_>>>()?;
        Some(self.call_own(func, object, args, Site::Caller))
    }

    /// Returns `true` if the checker may take an object of `class` as a
    /// value of the structural type of `call`, `false` otherwise.
    fn may_reach(&self, class: ClassId, call: &Call) -> bool {
        let item = match &call.types {
            Types::None => return false,
            Types::Item(item) => item,
            Types::Mapping { key, value, .. } => {
                return self.copy_args(class).is_some_and(|args| match &args[..] {
                    // The keys have the type of the `Mapping`, and the
                    // values may widen.
                    [from_key, from_value] => {
                        key.rep == from_key.rep && self.checker_may_widen(value.rep, from_value.rep)
                    }
                    _ => false,
                });
            }
            Types::View(types) => return self.may_reach_view(class, call.kind, types),
        };
        let name = match call.method {
            Method::Next | Method::NextValue | Method::AsIter => "__next__",
            _ => "__iter__",
        };
        if self.program_method(class, name).is_some() {
            // The checker gives no item to an `__iter__` that gives a value
            // of an unknown type, which may hold any item.
            return (self.program_item_rep(class, name == "__next__"))
                .is_none_or(|from| self.checker_may_widen(item.rep, from));
        }
        let items = match self.is_fixed_tuple(class) {
            true => self.field_reps(class),
            false => match self.iterator_item_rep(Rep::Object(class)) {
                Some(from) => vec![from],
                None => return false,
            },
        };
        items
            .into_iter()
            .all(|from| self.checker_may_widen(item.rep, from))
    }

    /// [`Self::may_reach`] for `class`, a copy of a view of a `dict`, and a
    /// view of `kind` with `types`, which may widen.
    fn may_reach_view(&self, class: ClassId, kind: Kind, types: &[TypeArg]) -> bool {
        let Some(args) = self.copy_args(class) else {
            return false;
        };
        let args = match kind {
            Kind::ValuesView => args.get(1..),
            Kind::KeysView => args.get(..1),
            _ => Some(args.as_slice()),
        };
        (types.iter().zip(args.unwrap_or_default()))
            .all(|(to, from)| self.checker_may_widen(to.rep, from.rep))
    }

    /// Returns `true` if the checker may take a value of `from` as a value
    /// of `to`, `false` otherwise. A variable of `to` may not hold the value,
    /// as a tuple that may be a `NamedTuple` in a tuple of another class,
    /// or a function in a function of another type.
    fn checker_may_widen(&self, to: Rep, from: Rep) -> bool {
        if self.holds(to, from) || matches!((to, from), (Rep::Func(_), Rep::Func(_))) {
            return true;
        }
        let (Some(to), Some(from)) = (to.class(), from.class()) else {
            return false;
        };
        if self.is_tuple_like(to) && self.is_tuple_like(from) {
            let items = |class| match self.is_fixed_tuple(class) {
                true => self.field_reps(class),
                false => vec![self.any_tuple_item_rep(class)],
            };
            let (to_items, from_items) = (items(to), items(from));
            if self.is_fixed_tuple(to) && self.is_fixed_tuple(from) {
                return to_items.len() == from_items.len()
                    && (to_items.iter().zip(&from_items))
                        .all(|(to, from)| self.checker_may_widen(*to, *from));
            }
            return from_items
                .iter()
                .all(|from| to_items.iter().all(|to| self.checker_may_widen(*to, *from)));
        }
        if self.is_iterator(from) && self.is_prelude_class(to, PreludeClass::Iter) {
            let item = self.copy_args(to).map(|mut args| args.remove(0).rep);
            let from = self.iterator_item_rep(Rep::Object(from));
            return item
                .zip(from)
                .is_some_and(|(to, from)| self.checker_may_widen(to, from));
        }
        false
    }
}

/// The object of an arm of a function of a structural type, which the arm
/// may read more than once.
type Object<'o> = &'o dyn Fn() -> Expr;

/// The argument at `i` of the function of `call`, after the value.
fn arg(call: &Call, i: usize) -> Expr {
    param(i + 1, *call.args.get(i).expect("an argument of the call"))
}
