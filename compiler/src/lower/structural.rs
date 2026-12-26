//! The structural types of `typing`, as `Iterable[T]`, `Sequence[T]` and
//! `Mapping[K, V]`, whose values keep their own objects in the uniform rep.
//! A call on such a value is the call of a function that the compiler
//! writes once it knows every class that the program makes. The function
//! has an arm for each class whose objects the type takes, and the arm
//! converts the result to the rep of the function.

use super::shapes::{Builtin, ClassId as CheckerClass, Shape, expr_shape};
use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange};
use ty_module_resolver::KnownModule;

use super::call::is_module;
use super::class::{Method as ClassMethod, MethodKind, generated_call, param, switch, widen};
use super::enums::VALUE;
use super::{Lowering, TypeArg, read, unsupported};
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
    /// The types of the type, for a method whose arm converts a value of
    /// them, and then the type of the default of `get`.
    types: Vec<TypeArg>,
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

    /// The class of the module `dict` of the prelude whose copies the type
    /// takes, and `None` for `Iterable`, `Iterator` and `Sequence`.
    fn dict_class(self) -> Option<&'static str> {
        match self {
            Kind::Iterable | Kind::Iterator | Kind::Sequence => None,
            Kind::Mapping => Some("Dict"),
            Kind::KeysView => Some("DictKeys"),
            Kind::ValuesView => Some("DictValues"),
            Kind::ItemsView => Some("DictItems"),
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
pub(super) fn loop_item(kind: Kind, mut args: Vec<Shape>) -> Option<Shape> {
    match kind {
        Kind::ItemsView => Some(Shape::Tuple(args)),
        _ => (!args.is_empty()).then(|| args.swap_remove(0)),
    }
}

/// The structural type of a value, with its types.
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
    /// `iter`, which gives an iterator of the rep of the function.
    Iter,
    /// `Iter` for a builtin that asks for the length of the iterable after
    /// it, as [`Lowering::iter_hinted`] says.
    IterHinted,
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
            Method::Iter
                | Method::IterHinted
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

    /// The structural type of a value of `shape`, and `None` for another
    /// type.
    pub(super) fn structure_of(&self, shape: Shape) -> Option<Structure> {
        let Shape::Instance(class, args) = shape else {
            return None;
        };
        let kind = self.structural_kind(&class)?;
        let item = self.type_arg(loop_item(kind, args.clone())?)?;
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
        let iter = self.prelude_class_named("iterators", "Iter");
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
        // `iter` takes the classes of an `Iterable`, which the functions of
        // each structural type share, and of an `Iterator`, which has the
        // copies of `Iter` alone.
        let kind = match (method, structure.kind) {
            (Method::Iter | Method::IterHinted | Method::IterValue, Kind::Iterator) => {
                Kind::Iterator
            }
            (Method::Iter | Method::IterHinted | Method::IterValue, _) => Kind::Iterable,
            (_, kind) => kind,
        };
        // The arm of `in` that goes over the items of an iterator takes them
        // as values of the item.
        let items = method.gives_items() || (method == Method::Contains && kind != Kind::Sequence);
        let types = match kind {
            Kind::Iterable | Kind::Iterator | Kind::Sequence if items => vec![structure.item],
            Kind::Iterable | Kind::Iterator | Kind::Sequence => Vec::new(),
            _ => structure.args.into_iter().chain(default).collect(),
        };
        // The key of `[]` and of `get` on a `Mapping` takes the rep of the
        // keys when that rep holds it, as a `None` of `str | None` does.
        let key = match (method, types.first()) {
            (Method::Item | Method::Get, Some(key)) if kind.dict_class().is_some() => Some(key.rep),
            _ => None,
        };
        // A parameter of a function holds no value of `None`.
        let args: Vec<Expr> = (args.into_iter().enumerate())
            .map(|(i, arg)| match key {
                Some(key) if i == 0 && self.holds(key, arg.rep()) => widen(arg, key),
                _ => arg,
            })
            .map(|arg| match arg.rep() {
                Rep::None => uniform(arg),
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
                (Method::Index, 1..) => self.int_operand(arg)?,
                _ => self.expr(arg)?,
            });
        }
        let ret = match method {
            Method::Index | Method::Count => Rep::Int,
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
                    .ok_or_else(|| unsupported(node, "an argument of this type"))?,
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
            site: Some(site),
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
            types: Vec::new(),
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
    /// the code is unsupported at `node` when such a class has no arm.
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
            match self.structural_arm(call, &object, node) {
                Ok(Some(arm)) => arms.push((class, arm)),
                Ok(None) if self.may_reach(class, call) => {
                    return Err(unsupported(&node, "an iterable whose items do not convert"));
                }
                Err(error) if self.may_reach(class, call) => return Err(error),
                Ok(None) | Err(_) => {}
            }
        }
        body.push(switch(value, arms, |arm, _| vec![Stmt::Return(Some(arm))]));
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
        if self.is_copy(class, "iterators", "NextIter") {
            return false;
        }
        match kind {
            Kind::Iterable => true,
            Kind::Iterator => {
                self.is_iterator(class) || self.program_method(class, "__next__").is_some()
            }
            Kind::Sequence => {
                self.is_tuple_like(class)
                    || self.list_object(Rep::Object(class)).is_some()
                    || self.is_copy(class, "range", "Range")
            }
            _ => kind
                .dict_class()
                .is_some_and(|name| self.is_copy(class, "dict", name)),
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
                Method::Iter | Method::IterHinted | Method::IterValue | Method::AsIter => {
                    self.iter_arm(object(), call, ("iter", "StrIter"))
                }
                Method::Reversed => self.iter_arm(object(), call, ("reversed", "StrRevIter")),
                Method::Next => self.own_method(object, "__next__", Vec::new()),
                Method::NextValue => self.bind_next(object()),
                Method::Len => Some(self.len_arm(object())),
                Method::Item => self.item_arm(object(), call),
                Method::Slice => self.slice_arm(object(), call, node),
                Method::Contains => self.contains_arm(object, call, node)?,
                Method::Index => self.index_arm(object, call),
                Method::Count => self.count_arm(object, call),
                Method::Get => self.get_arm(object(), call),
                Method::Keys => self.own_method(object, "keys", Vec::new()),
                Method::Values => self.own_method(object, "values", Vec::new()),
                Method::Items => self.own_method(object, "items", Vec::new()),
            },
        };
        Ok(value.and_then(|value| self.convert(value, call.ret, Site::NONE)))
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
            Method::Iter | Method::IterHinted | Method::IterValue => "__iter__",
            Method::Next | Method::NextValue | Method::AsIter => "__next__",
            Method::Contains => "__contains__",
            _ => return None,
        };
        let method = self.program_method(class, name)?;
        Some(match call.method {
            Method::AsIter => self.next_iter(&node, (object, class), method, Site::NONE),
            Method::NextValue => (self.check_bound(&node, class, method))
                .map(|()| self.bind_method(object, class, method)),
            Method::Contains => self.special_contains(&node, arg(call, 0), object, Site::NONE),
            Method::Iter => self.iter_of_class(&node, object, class),
            Method::IterHinted if self.program_method(class, "__len__").is_some() => {
                self.hinted_iter_of_class(&node, object, class)
            }
            Method::IterHinted => self.iter_of_class(&node, object, class),
            _ => self.special_unary_at(&node, name, object, Site::NONE),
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
            let func = self.method_func(class, name).expect("a method");
            let args = {
                let funcs = self.funcs.borrow();
                let sig = funcs.get(func);
                let defaults = (sig.fills.iter().zip(&sig.params))
                    .skip(1 + call.args.len())
                    .map_while(|(fill, rep)| fill.load(*rep));
                let args = (0..call.args.len()).map(|i| arg(call, i)).chain(defaults);
                let args: Vec<Expr> = args.collect();
                (args.len() + 1 == sig.params.len()).then_some(args)
            };
            let instance = |method: ClassMethod<'_>| method.kind == MethodKind::Instance;
            (args.filter(|_| self.method(class, name).is_some_and(instance)))
                .and_then(|args| self.arm_call(func, object, args))
                .ok_or_else(|| unsupported(&node, "a method index or count with these parameters"))
        };
        if object().rep() == Rep::Str {
            let own = self.str_enums_with(name);
            if own.is_empty() {
                return None;
            }
            return Some(self.by_own_class(
                (object(), own),
                (&node, Site::NONE),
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
        let class = (object().rep().class()).filter(|class| self.is_tuple(*class))?;
        if !self.replaces_tuple_method(class, name) {
            return None;
        }
        Some(match self.method(class, name) {
            Some(_) => method_call(object(), class),
            None => self.call_of_field(&node, (object(), class, name), Site::NONE),
        })
    }

    /// The iterator that the `__iter__` of `class` gives for `object`.
    fn iter_of_class(&self, node: &TextRange, object: Expr, class: ClassId) -> Result<Expr, Error> {
        let it = self.special_unary_at(node, "__iter__", object, Site::NONE)?;
        self.program_iter(node, class, it, Site::NONE)
    }

    /// [`Self::iter_of_class`], with a call of the `__len__` of `class`
    /// after it.
    fn hinted_iter_of_class(
        &self,
        node: &TextRange,
        object: Expr,
        class: ClassId,
    ) -> Result<Expr, Error> {
        let mut stmts = Vec::new();
        let object = self.hold(&mut stmts, object);
        let it = self.iter_of_class(node, read(object), class)?;
        let it = self.hold(&mut stmts, it);
        stmts.push(Stmt::Expr(self.length_hint(
            node,
            read(object),
            Site::NONE,
        )?));
        Ok(Expr::block(stmts, read(it)))
    }

    /// The iterator that `method` gives for `object`, a `str` or an object
    /// of a class, or an object of `str_iter` for a `str`, and `None` for an
    /// object of a class that gives none. A tuple of a fixed length goes as
    /// a tuple of the copy of `Tuple` for the items of `call`.
    fn iter_arm(
        &self,
        object: Expr,
        call: &Call,
        (method, str_iter): (&str, &str),
    ) -> Option<Expr> {
        if object.rep() == Rep::Str {
            let class = self.prelude_class_named("iterators", str_iter);
            return Some(self.new_copy(class, vec![object], Site::NONE));
        }
        let class = object.rep().class()?;
        if self.is_iterator(class) {
            return (call.method != Method::Reversed).then_some(object);
        }
        if self.classes.borrow().get(class).flag.is_some() {
            let bits = self.field_at(object, class, VALUE as usize);
            return (call.method != Method::Reversed)
                .then(|| self.flag_iter_of(class, bits, Site::NONE));
        }
        // Only the second `iter` of a comprehension gets an iterator without
        // `__iter__`.
        if call.kind == Kind::Iterator && self.copy_file(class).is_none() {
            return Some(self.sequence_prelude("iterators", "no_iter", vec![uniform(object)]));
        }
        let (copy, object) = self.as_tuple_of(object)?;
        self.own_call(copy, method, object, Vec::new())
    }

    /// `object`, an object of a class, as an object of the copy of `Tuple`
    /// when it is a tuple of a fixed length, with the class of the result.
    pub(super) fn as_tuple_of(&self, object: Expr) -> Option<(ClassId, Expr)> {
        let class = object.rep().class()?;
        if !self.is_tuple(class) {
            return Some((class, object));
        }
        let copy = self.prelude_class_named("tuple", "Tuple");
        Some((copy, self.items_as(object, copy)?))
    }

    /// The length of `object`, a `str` or an object of a sequence.
    pub(super) fn len_arm(&self, object: Expr) -> Expr {
        let rep = object.rep();
        if rep == Rep::Str {
            return Expr::Len {
                operand: Box::new(object),
                site: Site::NONE,
            };
        }
        if let Some(class) = self.tuple_object(rep) {
            return self.tuple_len(object, class);
        }
        let class = rep.class().expect("a sequence");
        self.own_call(class, "__len__", object, Vec::new())
            .expect("a sequence with __len__")
    }

    /// The item of `object`, a `str` or an object of a sequence, at the
    /// `int` of `call`.
    fn item_arm(&self, object: Expr, call: &Call) -> Option<Expr> {
        let index = arg(call, 0);
        if object.rep() == Rep::Str {
            return Some(Expr::Index {
                value: Box::new(object),
                index: Box::new(index),
                site: Site::NONE,
            });
        }
        let (class, object) = self.as_tuple_of(object)?;
        self.own_call(class, "__getitem__", object, vec![index])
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
        let module = self.prelude_unit_of(self.copy_file(class)?).prelude()?;
        let args = std::iter::once(object).chain(bounds).collect();
        self.module_call_at(module, &node, "slice_step", args, Site::NONE)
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
                _ => {
                    self.sequence_prelude("sequence", "str_contains", vec![object(), uniform(x())])
                }
            }));
        }
        let Some(class) = object().rep().class() else {
            return Ok(None);
        };
        let names = ("__contains__", "contains_object");
        // CPython calls the `__contains__` of the class and never iterates
        // over it, so a copy without a method for `x` refuses the program.
        if self.is_tuple(class)
            || (self.copy_file(class).is_some() && self.method_func(class, names.0).is_some())
        {
            return Ok(self.object_method(object, call, names, Vec::new));
        }
        if self.classes.borrow().get(class).flag.is_some() {
            return Ok(Some(self.flag_contains_any(class, &x, object())));
        }
        // CPython goes over the items of the iterator of the object.
        let iter = self.prelude_class_named("iterators", "Iter");
        let iter_call = Call {
            method: Method::Iter,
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
            Some(rep) if self.holds(rep, x().rep()) => self.own_call(iter, names.0, it, vec![x()]),
            _ => self.own_call(iter, names.1, it, vec![uniform(x())]),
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
        if object()
            .rep()
            .class()
            .is_some_and(|class| self.is_tuple(class))
        {
            let args = std::iter::once(uniform(object()))
                .chain(with(uniform(x())))
                .collect();
            return Some(self.sequence_prelude("sequence", object_name, args));
        }
        (self.own_method(object, name, with(x())))
            .or_else(|| self.own_method(object, object_name, with(uniform(x()))))
    }

    /// Returns `true` if a value of `rep` is a tuple of two items, which
    /// `in` on a view of the pairs of a `dict` takes, `false` otherwise.
    /// The checker takes a tuple of two items alone there.
    pub(super) fn is_pair(&self, rep: Rep) -> bool {
        self.tuple_object(rep)
            .is_some_and(|class| self.field_count(class) == 2)
    }

    /// `object.index(x)`, with the `x`, the start and the stop of `call`,
    /// where `object` is a `str` or an object of a sequence.
    fn index_arm(&self, object: Object, call: &Call) -> Option<Expr> {
        let x = || arg(call, 0);
        let bound = |i: usize| match call.args.get(i) {
            Some(_) => uniform(arg(call, i)),
            None => uniform(Expr::None),
        };
        if object().rep() == Rep::Str {
            let (name, x) = match x().rep() {
                Rep::Str => (("str", "index"), x()),
                _ => (("sequence", "str_index_of"), uniform(x())),
            };
            let args = vec![object(), x, bound(1), bound(2)];
            return Some(self.sequence_prelude(name.0, name.1, args));
        }
        let class = object().rep().class()?;
        let names = ("index", "index_object");
        if !self.is_copy(class, "range", "Range") {
            return self.object_method(object, call, names, || vec![bound(1), bound(2)]);
        }
        // The method of `range` takes neither a start nor a stop.
        let given = call.args.len();
        if given > 1 {
            let given = Expr::Int(i32::try_from(given).expect("few arguments"));
            return Some(self.sequence_prelude("sequence", "range_index_arguments", vec![given]));
        }
        self.object_method(object, call, names, Vec::new)
    }

    /// `object.count(x)`, with the `x` of `call`, where `object` is a `str`
    /// or an object of a sequence.
    fn count_arm(&self, object: Object, call: &Call) -> Option<Expr> {
        let x = || arg(call, 0);
        if object().rep() == Rep::Str {
            return Some(match x().rep() {
                Rep::Str => {
                    let args = vec![object(), x(), uniform(Expr::None), uniform(Expr::None)];
                    self.sequence_prelude("str", "count", args)
                }
                _ => {
                    self.sequence_prelude("sequence", "str_count_of", vec![object(), uniform(x())])
                }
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
        let default = call.args.get(1).and(call.types.get(2));
        let Some(default) = default else {
            return self.own_call(class, "get", object, vec![key]);
        };
        let def = self.method(class, "get_or")?.def;
        let func = self.generic_copy_method(class, def, vec![default.clone()]);
        self.arm_call(func, object, vec![key, arg(call, 1)])
    }

    /// The call of the method `name` of the class of `object`, an object of
    /// a class of the prelude, with `args`, and `None` for a tuple of a
    /// fixed length or when a parameter does not hold its argument.
    fn own_method(&self, object: Object, name: &str, args: Vec<Expr>) -> Option<Expr> {
        let class = object().rep().class()?;
        if self.is_tuple(class) {
            return None;
        }
        self.own_call(class, name, object(), args)
    }

    /// The call of the function `name` of the module `module` of the
    /// prelude with `args`, in the code of a function of a structural type.
    fn sequence_prelude(&self, module: &str, name: &str, args: Vec<Expr>) -> Expr {
        self.prelude_call_at(module, name, args, Site::NONE)
            .expect("a function of the prelude")
    }

    /// The call of the method `name` of `class`, a class of the prelude, on
    /// `object`, with `args`, and `None` when the class has no such method
    /// or a parameter does not hold its argument.
    fn own_call(&self, class: ClassId, name: &str, object: Expr, args: Vec<Expr>) -> Option<Expr> {
        self.copy_file(class)?;
        self.arm_call(self.method_func(class, name)?, object, args)
    }

    /// The call of `func`, a method of a class of the prelude, on `object`,
    /// with `args`, and `None` when a parameter does not hold its argument.
    fn arm_call(&self, func: FuncId, object: Expr, args: Vec<Expr>) -> Option<Expr> {
        let params = self.funcs.borrow().get(func).params.clone();
        let args = args
            .into_iter()
            .zip(params.get(1..)?)
            .map(|(arg, rep)| self.coerce(arg, *rep))
            .collect::<Option<Vec<_>>>()?;
        Some(self.call_own(func, object, args, Site::NONE))
    }

    /// Returns `true` if the checker may take an object of `class` as a
    /// value of the structural type of `call`, `false` otherwise.
    fn may_reach(&self, class: ClassId, call: &Call) -> bool {
        if call.kind.dict_class().is_some() {
            return self.may_reach_dict(class, call);
        }
        let Some(item) = call.types.first() else {
            return false;
        };
        let name = match call.method {
            Method::Next | Method::NextValue | Method::AsIter => "__next__",
            _ => "__iter__",
        };
        if self.program_method(class, name).is_some() {
            // The checker gives no item to an `__iter__` that gives a value
            // of an unknown type, which may hold any item.
            return (self.program_item(class, name == "__next__"))
                .is_none_or(|from| self.may_widen(item.rep, from));
        }
        let items = match self.is_tuple(class) {
            true => self.field_reps(class),
            false => match self.iterator_item(Rep::Object(class)) {
                Some(from) => vec![from],
                None => return false,
            },
        };
        items.into_iter().all(|from| self.may_widen(item.rep, from))
    }

    /// [`Self::may_reach`] for `class`, a copy of `Dict` or of a view of
    /// it. The keys of a `Mapping` have the type of the `Mapping`, and the
    /// other types may widen.
    fn may_reach_dict(&self, class: ClassId, call: &Call) -> bool {
        let Some(args) = self.copy_args(class) else {
            return false;
        };
        let args = match call.kind {
            Kind::ValuesView => args.get(1..),
            Kind::KeysView => args.get(..1),
            _ => Some(args.as_slice()),
        };
        (call.types.iter().zip(args.unwrap_or_default()))
            .enumerate()
            .all(|(i, (to, from))| match (call.kind, i) {
                (Kind::Mapping, 0) => to.rep == from.rep,
                _ => self.may_widen(to.rep, from.rep),
            })
    }

    /// Returns `true` if the checker may take a value of `from` as a value
    /// of `to`, `false` otherwise. A variable of `to` may not hold the value,
    /// as a tuple that may be a `NamedTuple` in a tuple of another class,
    /// or a function in a function of another type.
    fn may_widen(&self, to: Rep, from: Rep) -> bool {
        if self.holds(to, from) || matches!((to, from), (Rep::Func(_), Rep::Func(_))) {
            return true;
        }
        let (Some(to), Some(from)) = (to.class(), from.class()) else {
            return false;
        };
        if self.is_tuple_like(to) && self.is_tuple_like(from) {
            let items = |class| match self.is_tuple(class) {
                true => self.field_reps(class),
                false => vec![self.copy_item(class)],
            };
            let (to_items, from_items) = (items(to), items(from));
            if self.is_tuple(to) && self.is_tuple(from) {
                return to_items.len() == from_items.len()
                    && (to_items.iter().zip(&from_items))
                        .all(|(to, from)| self.may_widen(*to, *from));
            }
            return from_items
                .iter()
                .all(|from| to_items.iter().all(|to| self.may_widen(*to, *from)));
        }
        if self.is_iterator(from) && self.is_copy(to, "iterators", "Iter") {
            let item = self.copy_args(to).map(|mut args| args.remove(0).rep);
            let from = self.iterator_item(Rep::Object(from));
            return item
                .zip(from)
                .is_some_and(|(to, from)| self.may_widen(to, from));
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

/// `value` as a uniform value.
fn uniform(value: Expr) -> Expr {
    widen(value, Rep::Uniform)
}
