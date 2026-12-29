//! The `hash` of a value, which the tables of `dict` and `set` in the
//! prelude ask for.

use std::collections::HashSet;

use ruff_text_size::{Ranged, TextRange};

use super::build::{generated_call, param, try_switch, unwrap_first, widen};
use super::class::Kind;
use super::class::dataclass::Options;
use super::class::enum_members::{NAME, VALUE};
use super::shapes::Shape;
use super::{Error, Lowering, unsupported};
use crate::ir::{ClassId, Expr, FieldId, FuncId, Rep, Site, Stmt};

/// Where the `hash` of an object of a class comes from.
enum Source {
    /// The method `__hash__` of the program.
    Method(FuncId),
    /// The method `hash` of a copy of the class `Tuple` of the prelude,
    /// which gives a `hash`. The copy declares its method when a call asks
    /// for it, so the variant holds the class that has the method.
    Copy(ClassId),
    /// The fields of a frozen dataclass or the items of a tuple, as a
    /// tuple of them.
    Fields(ClassId),
    /// The name of a member of an `Enum`, or the value of a member of an
    /// `IntEnum`, which has the `hash` of its `int`.
    Name(ClassId),
    /// None: the object has no `hash`.
    Unhashable,
    /// The identity of the object, which a class without `__eq__` and
    /// without `__hash__` takes from `object`.
    Identity,
}

/// What [`Lowering::uniform_hash`] does for an object of one class.
#[derive(Clone, Copy)]
enum Arm {
    /// Calls the function that gives the `hash`.
    Hash(FuncId),
    /// Raises `TypeError`, since the object has no `hash`.
    Unhashable,
}

impl Lowering<'_, '_> {
    /// The `hash` of `value` at `node`, as CPython gives it. A `__hash__`
    /// of the program raises at `site`.
    pub(super) fn hash_lowered(
        &self,
        value: Expr,
        node: &impl Ranged,
        site: Site,
    ) -> Result<Expr, Error> {
        match value.rep() {
            Rep::Int | Rep::Bool | Rep::Float | Rep::None | Rep::Str | Rep::StrOrNone => {
                Ok(Expr::Hash(Box::new(value)))
            }
            Rep::Object(class) => Ok(generated_call(
                self.class_hash(class),
                vec![value],
                Rep::I64,
                site,
            )),
            rep @ Rep::ObjectOrNone(class) => {
                let object = Expr::Narrow {
                    value: Box::new(param(0, rep)),
                    rep: Rep::Object(class),
                };
                let body = vec![
                    Stmt::If {
                        cond: Expr::IsNone(Box::new(param(0, rep))),
                        then: vec![Stmt::Return(Some(Expr::Hash(Box::new(Expr::None))))],
                        else_: Vec::new(),
                    },
                    Stmt::Return(Some(generated_call(
                        self.class_hash(class),
                        vec![object],
                        Rep::I64,
                        Site::Caller,
                    ))),
                ];
                let func = self.generated(vec![rep], Rep::I64, body);
                Ok(generated_call(func, vec![value], Rep::I64, site))
            }
            Rep::Uniform | Rep::Integer => Ok(generated_call(
                self.uniform_hash(),
                vec![self.uniform(value)],
                Rep::I64,
                site,
            )),
            Rep::Array(_) | Rep::I64 | Rep::I32 | Rep::Func(_) => {
                Err(unsupported(node, "the hash of this type"))
            }
        }
    }

    /// Returns `true` if each value of `shape` has a `hash`, `false`
    /// otherwise. An object has one when each class that its class may be
    /// has one, and a frozen dataclass needs one for each field.
    pub(super) fn hashable(&self, shape: &Shape) -> bool {
        self.hashable_in(shape, &mut HashSet::new())
    }

    /// [`Self::hashable`], where `seen` holds the classes whose fields the
    /// test already takes, as the ones that a field of a dataclass or of a
    /// `NamedTuple` of its own class reaches again.
    fn hashable_in(&self, shape: &Shape, seen: &mut HashSet<ClassId>) -> bool {
        match shape {
            Shape::Union(shapes) => {
                return shapes.iter().all(|shape| self.hashable_in(shape, seen));
            }
            Shape::None => return true,
            // An unknown type, a protocol and `object` are uniform values, and the
            // hash of a value without one raises `TypeError` when it runs,
            // as in CPython.
            // No value has the type `Never`, as the item of the
            // `set[Never]` of `{i for i in ()}`.
            Shape::Any | Shape::Never => return true,
            Shape::Instance(class, _) if self.is_protocol(class) || self.is_object(class) => {
                return true;
            }
            // A tuple has a `hash` when each item has one. The test reads
            // the type of each item, since the class of a tuple serves items
            // of more than one type.
            Shape::Tuple(items) => return items.iter().all(|item| self.hashable_in(item, seen)),
            Shape::TupleOf(item) => return self.hashable_in(item, seen),
            Shape::Dict(..) | Shape::Set(_) | Shape::List(_) => return false,
            _ => {}
        }
        match self.rep_of(Some(shape.clone())) {
            Some(
                Rep::Int
                | Rep::Integer
                | Rep::Bool
                | Rep::Float
                | Rep::None
                | Rep::Str
                | Rep::StrOrNone,
            ) => true,
            Some(Rep::Uniform | Rep::Object(_) | Rep::ObjectOrNone(_)) => self
                .classes_in(Some(shape.clone()))
                .into_iter()
                .all(|class| self.class_hashable(class, seen)),
            Some(Rep::Array(_) | Rep::I64 | Rep::I32 | Rep::Func(_)) | None => false,
        }
    }

    /// Returns `true` if an object of exactly `class` has a `hash`,
    /// `false` otherwise.
    fn class_hashable(&self, class: ClassId, seen: &mut HashSet<ClassId>) -> bool {
        match self.hash_source(class) {
            // The items of a copy of the prelude are uniform values, whose
            // hash raises `TypeError` when it runs for a value without one.
            Source::Method(_) | Source::Name(_) | Source::Copy(_) => true,
            Source::Fields(owner) if !seen.insert(owner) => true,
            // The checker gives no type to the items of a class of a tuple.
            Source::Fields(owner) if self.is_fixed_tuple(owner) => self
                .field_reps(owner)
                .into_iter()
                .all(|rep| self.rep_hashable(rep, seen)),
            Source::Fields(owner) => {
                let shapes: Vec<Shape> = {
                    let classes = self.classes.borrow();
                    let declared = classes.get(owner);
                    (self.hashed_fields(owner).into_iter())
                        .map(|field| declared.field(field).shape.clone())
                        .map(|shape| shape.expect("a field of the program"))
                        .collect()
                };
                shapes.iter().all(|shape| self.hashable_in(shape, seen))
            }
            Source::Identity => true,
            Source::Unhashable => false,
        }
    }

    /// Returns `true` if each value of `rep` has a `hash`, `false`
    /// otherwise. The `hash` of a uniform value raises `TypeError` for a
    /// value without one, as CPython does.
    fn rep_hashable(&self, rep: Rep, seen: &mut HashSet<ClassId>) -> bool {
        match rep {
            Rep::Int
            | Rep::Integer
            | Rep::Bool
            | Rep::Float
            | Rep::None
            | Rep::Str
            | Rep::StrOrNone
            | Rep::Uniform => true,
            Rep::Object(class) | Rep::ObjectOrNone(class) => self
                .descendants(class)
                .into_iter()
                .all(|class| self.class_hashable(class, seen)),
            Rep::Array(_) | Rep::I64 | Rep::I32 | Rep::Func(_) => false,
        }
    }

    /// The function that gives the `hash` of a uniform value. The code
    /// tests the exact class of an object against each class whose objects
    /// the program makes, and a value of another type has the `hash` of its
    /// type.
    fn uniform_hash(&self) -> FuncId {
        if let Some(func) = self.uniform_hash.get() {
            return func;
        }
        let func = self.reserve(vec![Rep::Uniform], Rep::I64);
        self.uniform_hash.set(Some(func));
        self.define_later(
            func,
            false,
            |this| (this.made_classes(), this.has_str_class()),
            |this, (made, str)| {
                let mut body = this.uniform_hash_body(made)?;
                // The class `str` as a function has the hash of the class.
                if str {
                    body.insert(0, unwrap_first());
                }
                Ok(body)
            },
        );
        func
    }

    /// The code of [`Self::uniform_hash`] for the classes of `made`.
    fn uniform_hash_body(&self, made: Vec<ClassId>) -> Result<Vec<Stmt>, Error> {
        let uniform = || param(0, Rep::Uniform);
        let mut arms = Vec::new();
        for class in made {
            match self.hash_source(class) {
                Source::Unhashable => arms.push((class, Arm::Unhashable)),
                _ => arms.push((class, Arm::Hash(self.exact_hash(class)?))),
            }
        }
        Ok(vec![
            try_switch(uniform, arms, |arm, object| {
                let stmt = match arm {
                    Arm::Hash(hash) => Stmt::Return(Some(generated_call(
                        hash,
                        vec![widen(object, self.self_rep(hash))],
                        Rep::I64,
                        Site::Caller,
                    ))),
                    Arm::Unhashable => Stmt::Return(Some(self.prelude_call_exact_at(
                        ("dict", "unhashable"),
                        vec![uniform()],
                        Site::Caller,
                    )?)),
                };
                Ok(vec![stmt])
            })?,
            Stmt::Return(Some(Expr::Hash(Box::new(uniform())))),
        ])
    }

    /// Where the `hash` of an object of exactly `class` comes from, the
    /// first class of its chain that says it. A `__hash__` of the body
    /// says it. The decorator of a dataclass with `unsafe_hash`, or with
    /// `eq` and `frozen`, gives it the `hash` of its fields, and one with
    /// `eq` alone takes the `hash` away. An `Enum` gives its members the
    /// `hash` of their names, and an `IntEnum` the `hash` of their values.
    /// A body with `__eq__` and without `__hash__` takes the `hash` away.
    fn hash_source(&self, class: ClassId) -> Source {
        let chain: Vec<ClassId> = self.classes.borrow().chain(class).collect();
        for class in chain {
            if self
                .classes
                .borrow()
                .own_method(class, "__hash__")
                .is_some()
            {
                let method = self.method(class, "__hash__").expect("a method __hash__");
                return Source::Method(method.func());
            }
            let classes = self.classes.borrow();
            if classes.get(class).copy.is_some() && classes.own_method(class, "hash").is_some() {
                return Source::Copy(class);
            }
            let eq = classes.own_method(class, "__eq__").is_some();
            match classes.get(class).kind {
                Kind::Tuple | Kind::NamedTuple => return Source::Fields(class),
                // The table `_hash_action` of the module `dataclasses`. A
                // class with `eq=False` keeps the `hash` of its base.
                Kind::Dataclass(options) if options.hashes() => return Source::Fields(class),
                // A body with `__eq__` takes the `hash` away.
                Kind::Dataclass(Options { eq: false, .. }) if eq => return Source::Unhashable,
                Kind::Dataclass(Options { eq: false, .. }) => {}
                Kind::Dataclass(_) => return Source::Unhashable,
                Kind::Enum | Kind::Plain if eq => return Source::Unhashable,
                Kind::Enum => return Source::Name(class),
                Kind::Plain => {}
            }
        }
        Source::Identity
    }

    /// Returns `true` if an object of exactly `class` has no `hash`, `false`
    /// otherwise. The decorator of a dataclass calls a default of such a
    /// class mutable.
    pub(super) fn is_unhashable(&self, class: ClassId) -> bool {
        matches!(self.hash_source(class), Source::Unhashable)
    }

    /// The function of the `hash` of an object of `owner`, which stops the
    /// program.
    fn limit_hash(&self, owner: ClassId) -> FuncId {
        let func = self.generated(
            vec![Rep::Object(owner)],
            Rep::I64,
            vec![self.limit_unsupported("the hash of this type", Site::Caller)],
        );
        self.classes.borrow_mut().get_mut(owner).funcs.hash = Some(func);
        func
    }

    /// The function that gives the `hash` of an object of exactly `class`.
    /// Each class whose `hash` comes from the same class shares it.
    pub(super) fn exact_hash(&self, class: ClassId) -> Result<FuncId, Error> {
        let owner = match self.hash_source(class) {
            Source::Method(func) => self.receiver(func),
            Source::Copy(owner) | Source::Fields(owner) | Source::Name(owner) => owner,
            // A field of a tuple in the `hash` of a uniform value may be an
            // object without a `hash`, which raises. The `hash` of the
            // identity of an object is the identity, as CPython on Linux
            // gives `id(x) >> 4`.
            source @ (Source::Unhashable | Source::Identity) => {
                if let Some(func) = self.classes.borrow().get(class).funcs.hash {
                    return Ok(func);
                }
                let object = param(0, Rep::Object(class));
                let hash = match source {
                    Source::Unhashable => self.prelude_call_exact_at(
                        ("dict", "unhashable"),
                        vec![self.uniform(object)],
                        Site::Caller,
                    )?,
                    _ => Expr::Hash(Box::new(self.identity(object, Site::Caller))),
                };
                let func = self.generated(
                    vec![Rep::Object(class)],
                    Rep::I64,
                    vec![Stmt::Return(Some(hash))],
                );
                self.classes.borrow_mut().get_mut(class).funcs.hash = Some(func);
                return Ok(func);
            }
        };
        if let Some(func) = self.classes.borrow().get(owner).funcs.hash {
            return Ok(func);
        }
        let def = self.classes.borrow().get(owner).statement();
        let fields = self.hashed_fields(owner);
        let source = self.hash_source(owner);
        // The `__hash__` that the module `dataclasses` writes has a frame.
        let frame = self.is_dataclass(owner) && matches!(source, Source::Fields(_));
        let site = if frame {
            self.dataclass_site(owner, "__hash__", 0)
        } else {
            Site::Caller
        };
        let field = |field| self.own_field(owner, field);
        let hash = match source {
            Source::Method(func) => {
                let ret = self.funcs.borrow().get(func).ret;
                let object = param(0, Rep::Object(owner));
                match generated_call(func, vec![object], ret, Site::Caller) {
                    // A method of the prelude.
                    int if int.rep() == Rep::Int => Expr::Hash(Box::new(int)),
                    int => self.prelude_call_exact_at(
                        ("big", "method_hash"),
                        vec![self.uniform(int)],
                        Site::Never,
                    )?,
                }
            }
            Source::Copy(class) => generated_call(
                self.method_func(class, "hash").expect("a method hash"),
                vec![param(0, Rep::Object(owner))],
                Rep::I64,
                Site::Caller,
            ),
            Source::Name(_) => {
                let field = if self.is_int_enum(owner) { VALUE } else { NAME };
                self.hash_lowered(
                    self.own_field(owner, field),
                    &TextRange::default(),
                    Site::Never,
                )?
            }
            // A class whose `hash` the compiler cannot write, as a tuple
            // with a function, stops the program only when the program
            // asks for its `hash`.
            _ if fields.iter().any(|i| !has_hash(field(*i).rep())) => {
                return Ok(self.limit_hash(owner));
            }
            _ => {
                let node = def.map_or(TextRange::default(), Ranged::range);
                let tuple =
                    |name, args| self.prelude_call_exact_at(("tuple", name), args, Site::Never);
                let mut hash = tuple("hash_start", Vec::new())?;
                for &i in &fields {
                    let item = self.hash_lowered(field(i), &node, site)?;
                    hash = tuple("hash_add", vec![hash, item])?;
                }
                let len = i32::try_from(fields.len()).expect("fewer than 2^31 fields");
                tuple("hash_end", vec![hash, Expr::Int(len)])?
            }
        };
        let func = self.reserve(vec![Rep::Object(owner)], Rep::I64);
        self.define(func, frame, vec![Stmt::Return(Some(hash))]);
        self.classes.borrow_mut().get_mut(owner).funcs.hash = Some(func);
        Ok(func)
    }

    /// The index of each field of `owner` whose value the `hash` of the
    /// fields of an object takes. A dataclass leaves out a field with
    /// `compare=False`.
    fn hashed_fields(&self, owner: ClassId) -> Vec<FieldId> {
        if self.is_dataclass(owner) {
            self.fields_where(owner, |options| options.compare)
        } else {
            self.field_ids(owner).collect()
        }
    }
}

/// Returns `true` if [`Lowering::hash_lowered`] writes the `hash` of a value
/// of `rep`, `false` otherwise.
fn has_hash(rep: Rep) -> bool {
    match rep {
        Rep::Int
        | Rep::Integer
        | Rep::Bool
        | Rep::Float
        | Rep::None
        | Rep::Str
        | Rep::StrOrNone
        | Rep::Object(_)
        | Rep::ObjectOrNone(_)
        | Rep::Uniform => true,
        Rep::Array(_) | Rep::I64 | Rep::I32 | Rep::Func(_) => false,
    }
}
