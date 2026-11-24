//! The `hash` of a value, which the tables of `dict` and `set` in the
//! prelude ask for.

use std::collections::HashSet;

use ruff_text_size::{Ranged, TextRange};

use ty_python_semantic::types::lowering::Shape;

use super::class::{Kind, generated_call, if_exact, param, widen};
use super::{Error, Lowering, unsupported};
use crate::ir::{ClassId, Expr, FuncId, Rep, Site, Stmt};

/// Where the `hash` of an object of a class comes from.
enum Source {
    /// The method `__hash__` of the program.
    Method(FuncId),
    /// The method `hash` of a copy of the class `Tuple` of the prelude,
    /// which gives a `hash`.
    Copy(FuncId),
    /// The fields of a frozen dataclass or the items of a tuple, as a
    /// tuple of them.
    Fields(ClassId),
    /// The name of a member of an `Enum`.
    Name(ClassId),
    /// None: the object has no `hash`.
    Unhashable,
    /// The identity of the object, which a class without `__eq__` and
    /// without `__hash__` takes from `object`.
    Identity,
}

impl Lowering<'_, '_> {
    /// The `hash` of `value` at `node`, as CPython gives it. A `__hash__`
    /// of the program raises at `site`.
    pub(super) fn hash_value(
        &self,
        node: &impl Ranged,
        value: Expr,
        site: Site,
    ) -> Result<Expr, Error> {
        match value.rep() {
            Rep::Int | Rep::Bool | Rep::Float | Rep::None | Rep::Str | Rep::StrOrNone => {
                Ok(Expr::Hash(Box::new(value)))
            }
            Rep::Object(class) => Ok(generated_call(
                self.class_hash(class),
                vec![value],
                Rep::Hash,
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
                        Rep::Hash,
                        Site::NONE,
                    ))),
                ];
                let func = self.generated(vec![rep], Rep::Hash, body);
                Ok(generated_call(func, vec![value], Rep::Hash, site))
            }
            Rep::Uniform => Ok(generated_call(
                self.uniform_hash(),
                vec![value],
                Rep::Hash,
                site,
            )),
            Rep::Array(_) | Rep::Hash | Rep::Func(_) => {
                Err(unsupported(node, "the hash of this type"))
            }
        }
    }

    /// Returns `true` if each value of `shape` has a `hash`, `false`
    /// otherwise. An object has one when each class that its class may be
    /// has one, and a frozen dataclass needs one for each field. A value
    /// of `object` may be a `dict`, a `set` or a list, which have none.
    pub(super) fn hashable(&self, shape: &Shape) -> bool {
        self.hashable_in(shape, &mut HashSet::new())
    }

    /// [`Self::hashable`], where `seen` holds the dataclasses whose fields
    /// the test already takes, as the ones that a field of a dataclass of
    /// its own class reaches again.
    fn hashable_in(&self, shape: &Shape, seen: &mut HashSet<ClassId>) -> bool {
        match shape {
            Shape::Union(shapes) => {
                return shapes.iter().all(|shape| self.hashable_in(shape, seen));
            }
            Shape::None => return true,
            // A tuple has a `hash` when each item has one. The test reads
            // the type of each item, since the class of a tuple serves items
            // of more than one type.
            Shape::Tuple(items) => return items.iter().all(|item| self.hashable_in(item, seen)),
            Shape::TupleOf(item) => return self.hashable_in(item, seen),
            Shape::Instance(class, _) if self.is_object(class) => return false,
            Shape::Dict(..) | Shape::Set(_) | Shape::List(_) => return false,
            _ => {}
        }
        match self.rep_of(Some(shape.clone())) {
            Some(Rep::Int | Rep::Bool | Rep::Float | Rep::None | Rep::Str | Rep::StrOrNone) => true,
            Some(Rep::Uniform | Rep::Object(_) | Rep::ObjectOrNone(_)) => self
                .classes_in(Some(shape.clone()))
                .into_iter()
                .all(|class| self.class_hashable(class, seen)),
            Some(Rep::Array(_) | Rep::Hash | Rep::Func(_)) | None => false,
        }
    }

    /// Returns `true` if an object of exactly `class` has a `hash`,
    /// `false` otherwise.
    fn class_hashable(&self, class: ClassId, seen: &mut HashSet<ClassId>) -> bool {
        match self.hash_source(class) {
            Source::Method(_) | Source::Name(_) => true,
            // A copy of a class of the prelude has a `hash` when each of its
            // type variables stands for values with a `hash`.
            Source::Copy(func) => self
                .copy_args(self.receiver(func))
                .unwrap_or_default()
                .into_iter()
                .all(|arg| self.rep_hashable(arg.rep, seen)),
            // The checker gives no type to the items of a class of a tuple.
            Source::Fields(owner) if self.is_tuple(owner) => self
                .field_reps(owner)
                .into_iter()
                .all(|rep| self.rep_hashable(rep, seen)),
            Source::Fields(owner) => {
                let fields: Vec<Shape> = {
                    let classes = self.classes.borrow();
                    let nodes = &classes.get(owner).nodes;
                    nodes.iter().map(|(_, shape)| shape.clone()).collect()
                };
                !seen.insert(owner) || fields.iter().all(|shape| self.hashable_in(shape, seen))
            }
            Source::Unhashable | Source::Identity => false,
        }
    }

    /// Returns `true` if each value of `rep` has a `hash`, `false`
    /// otherwise. The `hash` of a uniform value raises `TypeError` for a
    /// value without one, as CPython does.
    fn rep_hashable(&self, rep: Rep, seen: &mut HashSet<ClassId>) -> bool {
        match rep {
            Rep::Int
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
            Rep::Array(_) | Rep::Hash | Rep::Func(_) => false,
        }
    }

    /// The function that gives the `hash` of a uniform value, which
    /// [`Self::define_uniform_hash`] writes.
    fn uniform_hash(&self) -> FuncId {
        let known = (self.uniform_hash.borrow().as_ref()).map(|(func, _)| *func);
        known.unwrap_or_else(|| {
            let func = self.reserve(vec![Rep::Uniform], Rep::Hash);
            *self.uniform_hash.borrow_mut() = Some((func, None));
            func
        })
    }

    /// Returns `true` if the program made an object of a class that the
    /// code of [`Self::uniform_hash`] does not test, `false` otherwise.
    pub(super) fn uniform_hash_stale(&self) -> bool {
        (self.uniform_hash.borrow().as_ref())
            .is_some_and(|(_, made)| made.as_ref() != Some(&self.made_classes()))
    }

    /// Writes the code of [`Self::uniform_hash`] when its classes changed.
    /// The code tests the exact class of an object against each class whose
    /// objects the program makes, and a value of another type has the
    /// `hash` of its type. Returns `true` if it writes the code, `false`
    /// otherwise.
    pub(super) fn define_uniform_hash(&self) -> Result<bool, Error> {
        let made = self.made_classes();
        // An arm may make a class, and the code gets its arm in the next
        // round.
        let func = (self.uniform_hash.borrow_mut().as_mut()).and_then(|(func, known)| {
            (known.as_ref() != Some(&made)).then(|| {
                *known = Some(made.clone());
                *func
            })
        });
        let Some(func) = func else {
            return Ok(false);
        };
        let uniform = || param(0, Rep::Uniform);
        let mut body = Vec::new();
        let mut unhashable = Vec::new();
        for class in made {
            let hash = match self.hash_source(class) {
                Source::Identity => continue,
                Source::Unhashable => {
                    unhashable.push(class);
                    continue;
                }
                _ => self.exact_hash(class)?,
            };
            body.push(if_exact(uniform, class, |object| {
                vec![Stmt::Return(Some(generated_call(
                    hash,
                    vec![widen(object, self.self_rep(hash))],
                    Rep::Hash,
                    Site::NONE,
                )))]
            }));
        }
        // An object without a `hash` raises, so its test goes after the
        // tests of the objects that have one.
        for class in unhashable {
            let raise = self.prelude_call_at("dict", "unhashable", vec![uniform()], Site::NONE)?;
            body.push(if_exact(uniform, class, |_| {
                vec![Stmt::Return(Some(raise))]
            }));
        }
        body.push(Stmt::Return(Some(Expr::Hash(Box::new(uniform())))));
        self.define(func, false, body);
        Ok(true)
    }

    /// Where the `hash` of an object of exactly `class` comes from, the
    /// first class of its chain that says it. A `__hash__` of the body
    /// says it. The decorator of a dataclass gives a frozen one the `hash`
    /// of its fields and takes it away from the others, and an `Enum`
    /// gives its members the `hash` of their names. A body with `__eq__`
    /// and without `__hash__` takes the `hash` away.
    fn hash_source(&self, class: ClassId) -> Source {
        let chain: Vec<ClassId> = self.classes.borrow().chain(class).collect();
        for class in chain {
            let classes = self.classes.borrow();
            if let Some(method) = classes.own_method(class, "__hash__") {
                return Source::Method(method.func());
            }
            // A copy declares its method when a call asks for it.
            if classes.get(class).copy.is_some() && classes.own_method(class, "hash").is_some() {
                drop(classes);
                let func = self.method_func(class, "hash").expect("a method hash");
                return Source::Copy(func);
            }
            let eq = classes.own_method(class, "__eq__").is_some();
            match classes.get(class).kind {
                Kind::Dataclass { frozen: true } | Kind::Tuple | Kind::NamedTuple => {
                    return Source::Fields(class);
                }
                Kind::Dataclass { frozen: false } => return Source::Unhashable,
                Kind::Enum | Kind::Plain if eq => return Source::Unhashable,
                Kind::Enum => return Source::Name(class),
                Kind::Plain => {}
            }
        }
        Source::Identity
    }

    /// The function that gives the `hash` of an object of exactly `class`.
    /// Each class whose `hash` comes from the same class shares it.
    pub(super) fn exact_hash(&self, class: ClassId) -> Result<FuncId, Error> {
        let owner = match self.hash_source(class) {
            Source::Method(func) | Source::Copy(func) => self.receiver(func),
            Source::Fields(owner) | Source::Name(owner) => owner,
            // A field of a tuple in the `hash` of a uniform value may be an
            // object without a `hash`, which raises, or with the `hash` of
            // its identity.
            source @ (Source::Unhashable | Source::Identity) => {
                if let Some(func) = self.classes.borrow().get(class).own_hash {
                    return Ok(func);
                }
                let object = widen(param(0, Rep::Object(class)), Rep::Uniform);
                let hash = match source {
                    Source::Unhashable => {
                        self.prelude_call_at("dict", "unhashable", vec![object], Site::NONE)?
                    }
                    _ => Expr::Hash(Box::new(object)),
                };
                let func = self.generated(
                    vec![Rep::Object(class)],
                    Rep::Hash,
                    vec![Stmt::Return(Some(hash))],
                );
                self.classes.borrow_mut().get_mut(class).own_hash = Some(func);
                return Ok(func);
            }
        };
        if let Some(func) = self.classes.borrow().get(owner).own_hash {
            return Ok(func);
        }
        let (def, fields) = {
            let classes = self.classes.borrow();
            let declared = classes.get(owner);
            (declared.statement, declared.fields.len())
        };
        let hash = match self.hash_source(owner) {
            // `__hash__` gives an `int`, whose `hash` takes -1 to -2.
            Source::Method(func) => Expr::Hash(Box::new(
                self.int_call(func, vec![param(0, Rep::Object(owner))]),
            )),
            Source::Copy(func) => generated_call(
                func,
                vec![param(0, Rep::Object(owner))],
                Rep::Hash,
                Site::NONE,
            ),
            Source::Name(_) => Expr::Hash(Box::new(self.own_field(owner, 0))),
            _ => Expr::HashTuple(
                (0..fields)
                    .map(|field| {
                        let field = u32::try_from(field).expect("fewer than 2^32 fields");
                        let node = def.map_or(TextRange::default(), Ranged::range);
                        self.hash_value(&node, self.own_field(owner, field), Site::NONE)
                    })
                    .collect::<Result<_, _>>()?,
            ),
        };
        let func = self.generated(
            vec![Rep::Object(owner)],
            Rep::Hash,
            vec![Stmt::Return(Some(hash))],
        );
        self.classes.borrow_mut().get_mut(owner).own_hash = Some(func);
        Ok(func)
    }
}
