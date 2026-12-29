//! The classes of the module. The compiler reads a fixed form of a
//! dataclass, of an `Enum`, of a `NamedTuple` and of a class with an
//! `__init__` in the text and asks the checker for the names and the
//! types. The compiled program runs no code of the decorator, of the base
//! nor of the annotations.

pub(super) mod attribute;
mod body;
mod call;
pub(super) mod dataclass;
pub(super) mod declare;
pub(super) mod enum_members;
mod eq;
mod form;
mod init;
mod text;

use std::collections::{BTreeMap, HashMap};

use ruff_db::files::File;
use ruff_python_ast as ast;
use ruff_text_size::Ranged;
use ty_python_semantic::types::KnownClass;

use super::build::{generated_call, load_global};
use super::class_value::object_literals;
use super::enums::StrTest;
use super::narrow::TupleUse;
use super::params::{Sig, bound_params_of};
use super::prelude::prelude_fills;
use super::prelude_class::PreludeClass;
use super::reps::TypeArg;
use super::shapes::{ClassId as CheckerClass, Shape};
use super::{HashSet, Lowering, Unit, private, unsupported};
use crate::Error;
use crate::cpython::names;
use crate::ir::{
    self, Binding, ClassId, CmpOp, Expr, FieldId, FuncId, Literal, ModuleId, Rep, Site, Stmt,
    UserClass, VarId,
};
use dataclass::{FieldOptions, Options};
use declare::Implicit;
use enum_members::{Boundary, Member};
use form::CopyForm;
use init::InitCalls;

/// The classes of the module.
#[derive(Default)]
pub(super) struct Classes<'a, 'db> {
    /// The class of each class of the checker.
    pub ids: HashMap<CheckerClass, ClassId>,
    list: Vec<Declared<'a, 'db>>,
    /// `true` once the program declares a dataclass with `eq`, without
    /// which no object compares by the `__eq__` of a decorator.
    pub eq_dataclasses: bool,
    /// The classes whose objects the program makes, in a call of the class
    /// or as the members of an `Enum`.
    pub instantiated: HashSet<ClassId>,
    /// The calls of a method through a value of a class, which wait for
    /// the classes that the program makes.
    pub slots: Vec<Slot>,
    /// The place of each slot in `slots`.
    pub slot_ids: HashMap<(ClassId, Key), usize>,
    /// The copy of each generic class of the prelude, by the file and the
    /// name of the class.
    pub copies: HashMap<(File, String), ClassId>,
    /// The copies whose form the lowering is still building.
    pub forming: HashSet<ClassId>,
    /// The class of each tuple of a fixed length, by the rep of each item.
    pub tuples: HashMap<Vec<Rep>, ClassId>,
    /// The function that converts a uniform value that holds a tuple to a
    /// tuple of a class, by the class and what the program does with the
    /// tuple.
    pub normalizers: Vec<(ClassId, TupleUse, FuncId)>,
    /// The function that gives `x is y` for two uniform values.
    pub uniform_is: Option<FuncId>,
    /// The function that tells whether a tuple of a class and a tuple of
    /// another class are equal, by the two classes.
    pub tuple_eqs: HashMap<(ClassId, ClassId), FuncId>,
    /// The function that tells whether an order holds between a tuple of a
    /// class and a tuple of another class, by the two classes and the
    /// order.
    pub tuple_orders: HashMap<(ClassId, ClassId, CmpOp), FuncId>,
    /// The function that tells whether a tuple of a class is equal to a
    /// uniform value, by the class.
    pub uniform_eqs: HashMap<ClassId, FuncId>,
    /// The function of each order of two uniform values that may be tuples.
    pub uniform_orders: HashMap<CmpOp, FuncId>,
    /// The function of the `format` of a value of a union, by its rep and,
    /// for a uniform value, the classes that it may be.
    pub union_formats: HashMap<(Rep, Vec<ClassId>), FuncId>,
    /// The function of `%` with a template and a value of a union, by the
    /// rep of the value and the classes with arguments of their own.
    pub percent_unions: HashMap<(Rep, Vec<ClassId>), FuncId>,
    /// The function of `%` with a template and a tuple of a fixed length,
    /// by the class of the tuple.
    pub percents: HashMap<ClassId, FuncId>,
    /// The function of each generic method of a copy, by the copy, the
    /// name of the method and what each of its type variables stands for.
    pub generic_methods: HashMap<(ClassId, String, Vec<TypeArg>), FuncId>,
    /// The copy of each `classmethod` for a class that `cls` stands for,
    /// by the class and the function of the class that defines it.
    pub class_methods: HashMap<(ClassId, FuncId), FuncId>,
    /// The function that a slot calls for the copy of a `classmethod`, by
    /// the copy.
    pub bound_class_methods: HashMap<FuncId, FuncId>,
    /// The function that an assignment to a `property` without a setter
    /// calls, by the exact class, the name and the rep of the value.
    pub no_setters: HashMap<(ClassId, String, Rep), FuncId>,
    /// The base of each `IntEnum`, which the compiler makes for the first
    /// one. A uniform value that is an object of it is an `int`.
    pub int_member: Option<ClassId>,
    /// The base of each `StrEnum`, which the compiler makes for the first
    /// one. A member of a `StrEnum` is the `str` in its field
    /// [`enum_members::OWN`].
    pub str_member: Option<ClassId>,
    /// The function that gives the member of a `StrEnum` whose field
    /// [`enum_members::OWN`] is a `str`, by the class.
    pub str_members: HashMap<ClassId, FuncId>,
    /// The function of each test of a `str` that may be a member of a
    /// `StrEnum`.
    pub str_tests: HashMap<StrTest, FuncId>,
    /// The objects of `Type` for the classes of the program, once the
    /// program reads one.
    pub objects: Option<Objects>,
    /// The function that gives the table of the objects of the builtin
    /// classes, once the program reads one.
    pub builtins: Option<FuncId>,
    /// The function that gives the object of each builtin class that the
    /// program names, by the name.
    pub builtin_objects: HashMap<String, FuncId>,
    /// The function of the intrinsic `new_member`, which makes a
    /// pseudo-member of a flag.
    pub new_member: Option<FuncId>,
}

/// The classes of the program whose object of `Type` the program reads.
pub(super) struct Objects {
    /// The copy of `Type`, whose members are the objects.
    pub type_class: ClassId,
    /// The classes, in the order of the members of `Type`.
    pub classes: Vec<ClassId>,
    /// The index of each class of `classes`.
    pub index: HashMap<ClassId, usize>,
}

/// What a call through a value of a class calls.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) enum Key {
    /// A method of the program, by its name.
    Method(String),
    /// The `str` of the object.
    Str,
    /// The `repr` of the object.
    Repr,
    /// The truth of the object.
    Truth,
    /// The `hash` of the object.
    Hash,
    /// The `format` of the object, with a format.
    Format,
    /// The `classmethod` of a class, by its function, with `cls` for the
    /// class of the object, which `super()` calls in a method.
    ClassMethod(FuncId),
    /// The setter of a `property`, by its name.
    Setter(String),
    /// The binder of a method, by its name, which a call with `*xs` or
    /// `**d` calls.
    Binder(String),
    /// The name of a method, by its name, which the error of an argument
    /// by name that a call gives twice has.
    Name(String),
}

/// The function that a call of `key` through a value of `class` calls,
/// which [`Lowering::resolve_slots`] defines once the lowering knows the
/// classes that the program makes.
pub(super) struct Slot {
    class: ClassId,
    key: Key,
    func: FuncId,
    /// The classes that the function of the slot tests, and `None` until
    /// [`Lowering::resolve_slots`] defines it.
    made: Option<Vec<ClassId>>,
}

/// Why the lowering refuses a value that every type argument of a generic
/// class shares.
const SHARED: &str = "a value of the class for an attribute with a type variable";

/// Where an attribute that may have no value is. An object or its class has
/// it when the field or one of the globals has a value.
#[derive(Clone, Default, PartialEq, Eq, Hash)]
pub(super) struct Holder {
    /// The field of the object, with the first class that has the field.
    pub field: Option<(ClassId, FieldId)>,
    /// The global of the attribute of each class.
    pub globals: Vec<VarId>,
}

impl Holder {
    fn some() -> Option<Holder> {
        Some(Holder::default())
    }
}

/// The names of the attributes of an object or of a class, in the order of
/// `dir`. A name that always has a value has `None`.
pub(super) type Listed = BTreeMap<String, Option<Holder>>;

impl<'a, 'db> Classes<'a, 'db> {
    /// Adds `declared` to the classes, and gives its id.
    pub fn add(&mut self, declared: Declared<'a, 'db>) -> ClassId {
        let id = ClassId::new(self.list.len());
        self.list.push(declared);
        id
    }

    /// The number of the classes.
    pub fn len(&self) -> usize {
        self.list.len()
    }

    /// The ids of the classes, in their order.
    pub fn all(&self) -> impl Iterator<Item = ClassId> + use<> {
        (0..self.list.len()).map(ClassId::new)
    }

    pub fn get(&self, id: ClassId) -> &Declared<'a, 'db> {
        self.list.get(id.index()).expect("a class of the module")
    }

    pub fn get_mut(&mut self, id: ClassId) -> &mut Declared<'a, 'db> {
        self.list
            .get_mut(id.index())
            .expect("a class of the module")
    }

    /// Returns `true` if an object of `class` has the attribute `name`
    /// once its `__init__` returns, whatever the program does, `false`
    /// otherwise. An optional field and an attribute that only an
    /// assignment through the class gives may have no value.
    pub fn has_attribute(&self, class: ClassId, name: &str) -> bool {
        let declared = self.get(class);
        (self.field_index(class, name)).is_some_and(|field| !self.is_optional(class, field))
            || self.has_class_attribute(class, name)
            || self.find_method(class, name).is_some()
            || (name == "__annotations__"
                && self.chain(class).any(|class| {
                    self.get(class)
                        .statement()
                        .is_some_and(|def| def.body.iter().any(ast::Stmt::is_ann_assign_stmt))
                }))
            || (names::OBJECT_ATTRIBUTES.binary_search(&name).is_ok()
                && !(declared.kind == Kind::NamedTuple
                    && matches!(name, "__dict__" | "__weakref__")))
            || (declared.kind.is_dataclass()
                && names::DATACLASS_ATTRIBUTES.binary_search(&name).is_ok())
            // The default of an `InitVar` is an attribute of the class.
            || (declared.init_vars.iter())
                .any(|init_var| init_var.name == name && init_var.default.is_some())
            || (declared.kind == Kind::NamedTuple
                && names::NAMED_TUPLE_ATTRIBUTES.binary_search(&name).is_ok())
            // The members of an `Enum` are attributes of each member.
            || (declared.kind == Kind::Enum
                && (names::ENUM_ATTRIBUTES.binary_search(&name).is_ok()
                    || declared.members().iter().any(|member| member.is_named(name))))
            || (declared.base.is_some() && declared.base == self.int_member)
                && names::INT_ATTRIBUTES.binary_search(&name).is_ok()
            || (declared.base.is_some() && declared.base == self.str_member)
                && names::STR_ATTRIBUTES.binary_search(&name).is_ok()
            || (self.chain(class).map(|class| self.get(class)))
                .filter(|class| class.copy.is_some())
                .any(|class| names::exception_attributes(class.name()).contains(&name))
    }

    /// Returns `true` if `class` is a class of the program whose objects may
    /// have the attribute `name` from the code of the class or of a base,
    /// `false` otherwise.
    pub fn may_have_attribute(&self, class: ClassId, name: &str) -> bool {
        self.get(class).copy.is_none()
            && (self.field_index(class, name).is_some()
                || self.find_method(class, name).is_some()
                || self.inherited(class, name).is_some())
    }

    /// Returns `true` if the body of `class` or of a base gives the class
    /// the attribute `name`, `false` otherwise. An attribute that only an
    /// assignment through the class gives may have no value, and does not
    /// count.
    fn has_class_attribute(&self, class: ClassId, name: &str) -> bool {
        self.chain(class).any(|class| {
            (self.get(class).attributes.iter())
                .find(|attribute| attribute.name == name)
                .is_some_and(|attribute| !attribute.flagged)
        })
    }

    /// The attribute `name` of `class`, from the nearest class among
    /// `class` and its bases that has one.
    pub fn inherited(&self, class: ClassId, name: &str) -> Option<Inherited> {
        let mut chain = Vec::new();
        let mut rep = None;
        for class in self.chain(class) {
            let attribute = (self.get(class).attributes.iter()).find(|a| a.name == name);
            if let Some(attribute) = attribute {
                chain.push(attribute.var);
                let rep = *rep.get_or_insert(attribute.rep);
                assert!(rep == attribute.rep, "one rep for the globals of a chain");
                if !attribute.flagged {
                    return Some(Inherited {
                        chain,
                        rep: attribute.rep,
                        complete: true,
                    });
                }
            }
        }
        rep.map(|rep| Inherited {
            chain,
            rep,
            complete: false,
        })
    }

    /// The names that `dir` lists for `class`, or for an object of exactly
    /// `class` when `instance` is `true`, as CPython writes them.
    pub fn listed(&self, class: ClassId, instance: bool) -> Listed {
        let defs = || (self.chain(class)).filter_map(|class| self.get(class).statement());
        let mut listed: Listed = (names::OBJECT_ATTRIBUTES.iter())
            .map(|name| ((*name).to_owned(), None))
            .collect();
        for declared in self.chain(class).map(|class| self.get(class)) {
            if declared.copy.is_some() {
                let error = declared.name();
                let written = (error == "OSError").then_some("characters_written");
                listed.extend(
                    (names::exception_attributes(error).iter().copied())
                        .chain(written)
                        .map(|name| (name.to_owned(), None)),
                );
                continue;
            }
            let dataclass = declared.kind.is_dataclass();
            let methods = declared
                .methods
                .iter()
                .map(|method| method.def.name.as_str());
            // A default is an attribute of the class.
            let defaults = (declared.fields.iter())
                .filter(|field| field.default.is_some() && !field.options.factory)
                .map(|field| field.name.as_str());
            let init_vars = (declared.init_vars.iter())
                .filter(|init_var| init_var.default.is_some())
                .map(|init_var| init_var.name.as_str());
            let written = names::DATACLASS_ATTRIBUTES.iter().copied();
            let annotations = (declared.statement())
                .is_some_and(|def| def.body.iter().any(ast::Stmt::is_ann_assign_stmt))
                .then_some("__annotations__");
            let always = methods
                .chain(
                    defaults
                        .chain(init_vars)
                        .chain(written)
                        .filter(|_| dataclass),
                )
                .chain(annotations);
            listed.extend(always.map(|name| (private::in_cpython(defs(), name), None)));
            for attribute in &declared.attributes {
                let name = private::in_cpython(defs(), &attribute.name);
                if !attribute.flagged {
                    listed.insert(name, None);
                } else if let Some(holder) = listed.entry(name).or_insert_with(Holder::some) {
                    holder.globals.push(attribute.var);
                }
            }
        }
        if !instance {
            return listed;
        }
        // The fields of a copy are not the attributes of CPython.
        let copied = (self.chain(class).map(|class| self.get(class)))
            .find(|declared| declared.copy.is_some())
            .map_or(0, |declared| declared.fields.len());
        for (i, field) in self.get(class).fields.iter().enumerate().skip(copied) {
            let name = private::in_cpython(defs(), &field.name);
            let at = FieldId::new(i);
            if !self.is_optional(class, at) {
                listed.insert(name, None);
            } else if let Some(holder) = listed.entry(name).or_insert_with(Holder::some) {
                let owner = (self.chain(class))
                    .take_while(|class| self.field_index(*class, &field.name).is_some())
                    .last();
                holder.field = Some((owner.expect("the class itself"), at));
            }
        }
        listed
    }

    /// The index of the field `name` of `class`.
    pub fn field_index(&self, class: ClassId, name: &str) -> Option<FieldId> {
        let field = (self.get(class).fields.iter()).position(|field| field.name == name)?;
        Some(FieldId::new(field))
    }

    /// Returns `true` if the field at `field` of `class` may have no
    /// value, `false` otherwise.
    pub fn is_optional(&self, class: ClassId, field: FieldId) -> bool {
        self.get(class).field(field).optional
    }

    /// The index of the field `name` of `class`, when the field may have
    /// no value.
    pub fn optional_named(&self, class: ClassId, name: &str) -> Option<FieldId> {
        self.field_index(class, name)
            .filter(|field| self.is_optional(class, *field))
    }

    /// The method `name` that the body of `class` defines, which for a
    /// `property` is its getter.
    pub fn own_method(&self, class: ClassId, name: &str) -> Option<Method<'a>> {
        self.get(class)
            .methods
            .iter()
            .find(|method| method.def.name.as_str() == name)
            .copied()
    }

    /// The setter of the `property` `name` that the body of `class`
    /// defines.
    pub fn own_setter(&self, class: ClassId, name: &str) -> Option<Method<'a>> {
        self.own_method(class, name)?.setter()
    }

    /// The setter of the `property` `name` of `class`, which the nearest
    /// class in the chain of `class` with a method `name` defines, and
    /// `None` when that method is no `property` or has no setter.
    pub fn setter(&self, class: ClassId, name: &str) -> Option<Method<'a>> {
        let (owner, _) = self.find_method(class, name)?;
        self.own_setter(owner, name)
    }

    /// The method `name` of the nearest class in the chain of `class` that
    /// defines one, together with that class. `None` when a dataclass
    /// nearer to `class` writes the method, or when no class has it.
    pub fn find_method(&self, class: ClassId, name: &str) -> Option<(ClassId, Method<'a>)> {
        let (class, method) = self.nearest(class, name)?;
        Some((class, method?))
    }

    /// The nearest class in the chain of `class` that defines the method
    /// `name` in its body, or whose decorator writes it in the place of
    /// the one of a base, together with the method of the body. The method
    /// is `None` when the decorator writes it.
    pub fn nearest(&self, class: ClassId, name: &str) -> Option<(ClassId, Option<Method<'a>>)> {
        self.chain(class)
            .find_map(|class| match self.own_method(class, name) {
                Some(method) => Some((class, Some(method))),
                None => self.writes(class, name).then_some((class, None)),
            })
    }

    /// Returns `true` if the decorator of `class`, a dataclass, writes the
    /// method `name` in the class, `false` otherwise.
    pub fn writes(&self, class: ClassId, name: &str) -> bool {
        let Kind::Dataclass(options) = self.get(class).kind else {
            return false;
        };
        // With `eq` and without `frozen`, the decorator sets `__hash__` to
        // `None`.
        options.methods(0).any(|(method, _, _)| method == name)
            || (name == "__hash__" && options.eq)
    }

    /// Returns `true` if the method `name` of `class` is a `property`,
    /// `false` otherwise.
    pub fn is_property(&self, class: ClassId, name: &str) -> bool {
        (self.find_method(class, name))
            .is_some_and(|(_, method)| method.kind == MethodKind::Property)
    }

    /// `class` and then each class that it descends from, in order.
    pub fn chain(&self, class: ClassId) -> impl Iterator<Item = ClassId> {
        std::iter::successors(Some(class), |class| self.get(*class).base)
    }

    /// The class without a base that `class` descends from, or `class`
    /// itself when it has no base.
    pub fn root(&self, class: ClassId) -> ClassId {
        self.chain(class)
            .last()
            .expect("the chain starts at the class")
    }

    /// The classes that are `class` or descend from it, in the order of
    /// their ids.
    pub fn descendants(&self, class: ClassId) -> Vec<ClassId> {
        self.all()
            .filter(|other| self.chain(*other).any(|c| c == class))
            .collect()
    }

    /// Returns `true` if another class descends from `class`, `false`
    /// otherwise.
    pub fn has_subclass(&self, class: ClassId) -> bool {
        self.all()
            .any(|other| other != class && self.chain(other).any(|c| c == class))
    }

    /// Returns `true` if the body of `class` declares the field `name`,
    /// `false` otherwise.
    fn declares(&self, class: ClassId, name: &str) -> bool {
        let declared = self.get(class);
        declared.checked.iter().any(|(field, _)| field == name)
            || declared.implicit.iter().any(|field| field.name == name)
    }

    /// Returns `true` if `class` or a base declares the field `name`,
    /// `false` otherwise.
    fn chain_declares(&self, class: ClassId, name: &str) -> bool {
        self.chain(class).any(|class| self.declares(class, name))
    }

    /// Returns `true` if `class`, its bases and its subclasses are all of
    /// [`Kind::Plain`], `false` otherwise. Only such a class lets a field
    /// have no value, and an object of the class may be of a subclass.
    fn plain_hierarchy(&self, class: ClassId) -> bool {
        let plain = |class: ClassId| self.get(class).kind == Kind::Plain;
        self.chain(class).all(plain) && self.descendants(class).into_iter().all(plain)
    }

    /// Returns `true` if a `del` may delete the field `name` of an object
    /// of `class`, `false` otherwise.
    pub fn deletable(&self, class: ClassId, name: &str) -> bool {
        self.chain_declares(class, name) && self.plain_hierarchy(class)
    }

    /// The fields that may have no value, each with the class whose body
    /// declares it first, in the order of the classes and of the fields.
    fn unset_fields(&self) -> Vec<(ClassId, String)> {
        let mut found: Vec<(ClassId, String)> = Vec::new();
        for class in self.all() {
            for name in &self.get(class).unset {
                let owner = (self.chain(class))
                    .filter(|class| self.declares(*class, name))
                    .last()
                    .expect("a class that declares the field");
                found.push((owner, name.clone()));
            }
        }
        found.sort_by_cached_key(|(class, name)| {
            let fields = &self.get(*class).checked;
            let at = fields.iter().position(|(field, _)| field == name);
            (class.index(), at.unwrap_or(usize::MAX), name.clone())
        });
        found.dedup();
        found
    }

    /// The classes of the IR.
    pub fn into_ir(self) -> Vec<UserClass> {
        let slot = |id: usize, key: Key| {
            let slot = *self.slot_ids.get(&(ClassId::new(id), key))?;
            Some(self.slots.get(slot).expect("a slot").func)
        };
        // The struct of a subclass has the types of the fields of its base,
        // so the classes of a tree agree on how a field holds a reference.
        let root = |id: ClassId| self.root(id).index();
        let objects = self.objects.as_ref().map(|objects| {
            let literals: Vec<Vec<Literal>> = (objects.classes.iter())
                .map(|class| {
                    // Only a copy of a class of `exceptions.py` has an object.
                    let declared = self.get(*class);
                    let module = match declared.copy {
                        Some(_) => "builtins",
                        None => declared.unit().name(),
                    };
                    object_literals(*class, declared.name(), module)
                })
                .collect();
            (objects.type_class, literals)
        });
        let mut plain_tree = vec![false; self.list.len()];
        for id in self.all() {
            if self.get(id).kind == Kind::Plain {
                *plain_tree.get_mut(root(id)).expect("a class") = true;
            }
        }
        let unset: Vec<bool> = (self.all())
            .map(|id| *plain_tree.get(root(id)).expect("a class"))
            .collect();
        let dataclass_chain: Vec<bool> = (self.all())
            .map(|id| (self.chain(id)).any(|class| self.get(class).kind.is_dataclass()))
            .collect();
        let mut classes: Vec<UserClass> = self
            .list
            .into_iter()
            .enumerate()
            .map(|(id, class)| UserClass {
                mutable: class.kind.is_assignable() || class.has_init_fields(),
                ordered: class.ordered,
                base: class.base,
                fields: (class.fields.iter())
                    .map(|field| ir::Field {
                        rep: field.rep,
                        optional: field.optional,
                    })
                    .collect(),
                tuple: class.kind.is_fixed_tuple(),
                unset: *unset.get(id).expect("a class"),
                members: {
                    let str = self.str_member.is_some() && class.base == self.str_member;
                    let members = match class.data {
                        KindData::Enum(data) => data.members,
                        _ => Vec::new(),
                    };
                    (members.into_iter())
                        .map(|member| {
                            let own = match &member.value {
                                Literal::Str(text) if str => Some(Literal::Own(text.clone())),
                                _ => None,
                            };
                            let mut literals: Vec<Literal> =
                                [Literal::Str(member.name), member.value]
                                    .into_iter()
                                    .chain(own)
                                    .collect();
                            // The `__init__` of the class assigns the other
                            // fields.
                            let assigned = class.fields.iter().skip(literals.len());
                            literals.extend(assigned.map(|field| Literal::Unset(field.rep)));
                            literals
                        })
                        .collect()
                },
                str: slot(id, Key::Str),
                repr: slot(id, Key::Repr),
                repr_guard: *dataclass_chain.get(id).expect("a class")
                    || class.kind == Kind::Tuple
                    || class.copy.is_some(),
                copy_eq: class
                    .copy
                    .as_ref()
                    .and_then(|_| {
                        class
                            .methods
                            .iter()
                            .find(|method| method.def.name.as_str() == "__eq__")
                    })
                    .and_then(|method| method.func),
                tuple_eq: self.uniform_eqs.get(&ClassId::new(id)).copied(),
            })
            .collect();
        if let Some((type_class, literals)) = objects {
            let declared = classes.get_mut(type_class.index()).expect("the class Type");
            declared.members = literals;
        }
        classes
    }
}

/// The name and the type of each field of a class, as the checker gives
/// them.
type Checked = Vec<(String, Shape)>;

/// A class of the module, with what the lowering knows of it.
pub(super) struct Declared<'a, 'db> {
    /// The `class` statement of the class, and `None` for a class that the
    /// compiler makes, as the class of a tuple.
    pub source: Option<Source<'a, 'db>>,
    /// As [`crate::ir::Var::ordered`].
    pub ordered: Option<ModuleId>,
    pub kind: Kind,
    /// What only a class of this `kind` has.
    pub data: KindData<'a>,
    /// The class that the class extends, of the program or of the prelude.
    pub base: Option<ClassId>,
    /// `true` when the `__init__` of a class of [`Kind::Plain`], its own
    /// or the one that it takes, lets `self` escape.
    pub init_escapes: bool,
    /// Each call of a setter on `self` in the own `__init__` of a class of
    /// [`Kind::Plain`].
    pub init_calls: InitCalls,
    /// The fields that the body of a dataclass, of a `NamedTuple` or of a
    /// class of [`Kind::Plain`], a copy too, annotates, in the order of the
    /// body.
    pub checked: Checked,
    /// Each `InitVar` of a dataclass and of the classes that it descends
    /// from, in order.
    pub init_vars: Vec<InitVar>,
    /// The fields of a class of [`Kind::Plain`] that a method assigns on
    /// `self` without an annotation in the body of the class or of a base,
    /// and the fields that an assignment through an object gives to an
    /// attribute of the class.
    pub implicit: Vec<Implicit<'a>>,
    /// The fields, of the class or of a base, that the `__init__` of a
    /// class of [`Kind::Plain`] may leave without a value where a read may
    /// see them, that a `del` deletes on an object of the class, or that an
    /// assignment through an object gives to an attribute of the class.
    pub unset: Vec<String>,
    /// The fields of an object of the class, the ones of the base first. A
    /// member of an `Enum` has `name` and `value`.
    pub fields: Vec<Field>,
    /// The methods of the class, in the order of the body.
    pub methods: Vec<Method<'a>>,
    /// The attributes of a class of [`Kind::Plain`] or of a dataclass: the
    /// ones that its body assigns, but for the default of a field, the
    /// `ClassVar`s, and the ones that an assignment through the class gives.
    pub attributes: Vec<Attribute>,
    /// What the class copies, for a copy of a generic class of the prelude.
    pub copy: Option<ClassCopy>,
    /// The functions that the compiler writes for the class.
    pub funcs: ClassFuncs,
}

impl Declared<'_, '_> {
    /// A class of `kind` with `fields`, without a statement, a base, a
    /// method or a function of the compiler yet.
    fn new(kind: Kind, fields: Vec<Field>) -> Self {
        Declared {
            source: None,
            ordered: None,
            kind,
            data: match kind {
                Kind::Enum => KindData::Enum(EnumData::default()),
                Kind::Dataclass(_) => KindData::Dataclass(DataclassData::default()),
                Kind::Plain | Kind::NamedTuple | Kind::Tuple => KindData::Other,
            },
            base: None,
            init_escapes: false,
            init_calls: InitCalls::default(),
            checked: Vec::new(),
            init_vars: Vec::new(),
            implicit: Vec::new(),
            unset: Vec::new(),
            fields,
            methods: Vec::new(),
            attributes: Vec::new(),
            copy: None,
            funcs: ClassFuncs::default(),
        }
    }
}

/// What only some kinds of class have, beside [`Kind`], which is `Copy`.
pub(super) enum KindData<'a> {
    Enum(EnumData),
    Dataclass(DataclassData<'a>),
    /// A class of another kind.
    Other,
}

/// What an `Enum` has. The base of the members of each `IntEnum` or of each
/// `StrEnum` is an `Enum` without members.
#[derive(Default)]
pub(super) struct EnumData {
    pub members: Vec<Member>,
    /// How a `Flag` or an `IntFlag` takes a value with a bit of no member,
    /// and `None` for another `Enum`.
    pub flag: Option<Boundary>,
    /// Whether the class has `global_enum`, as the `RegexFlag` of `re`
    /// does. Its members use `global_flag_repr`.
    pub global_enum: bool,
    /// The function that gives the class as a value, once a read of it
    /// needs the function.
    pub value: Option<FuncId>,
}

/// What a dataclass has.
#[derive(Default)]
pub(super) struct DataclassData<'a> {
    /// The `InitVar`s that the body annotates, in the order of the body.
    pub own_init_vars: Checked,
    /// Each field and each `InitVar`, those of the bases first, as the
    /// `__init__` takes them.
    pub init_order: Vec<InitField<'a>>,
}

/// A field or an `InitVar` of a dataclass, for the `__init__`.
#[derive(Clone, Copy)]
pub(super) struct InitField<'a> {
    pub name: &'a str,
    /// Whether the `__init__` may leave it out.
    pub has_default: bool,
    /// Whether the `__init__` takes it by name alone, through
    /// `kw_only=True`, `KW_ONLY` or `field(kw_only=...)`.
    pub keyword_only: bool,
}

/// The functions that the compiler writes for a class, each one once the
/// code needs it.
#[derive(Default)]
pub(super) struct ClassFuncs {
    /// The `str` that the compiler writes for an object of exactly the
    /// class, as the one of a member of an `Enum`.
    pub str: Option<FuncId>,
    /// The `repr` that the compiler writes for an object of exactly the
    /// class, and that a class without `__repr__` has.
    pub repr: Option<FuncId>,
    /// The `format` that the compiler writes for an object of exactly the
    /// class, which `object.__format__` or `Enum.__format__` gives.
    pub format: Option<FuncId>,
    /// The truth that the compiler writes for an object of a class whose
    /// truth comes from the `__len__` of this class, or, for a class
    /// without a base, from neither `__bool__` nor `__len__`.
    pub truth: Option<FuncId>,
    /// The `hash` of an object of a class whose `hash` comes from this
    /// class, once a table needs it.
    pub hash: Option<FuncId>,
    /// The function that makes an object from a value for each field of a
    /// dataclass, or for each parameter of the `__init__` of a class of
    /// [`Kind::Plain`], once a call needs it.
    pub init: Option<FuncId>,
    /// The `__init__` of a dataclass, which assigns each field of an object
    /// of the class or of a subclass, once a call of `super().__init__`
    /// needs it.
    pub reinit: Option<FuncId>,
    /// The function `__eq__` of a dataclass, once a comparison needs it.
    pub eq: Option<FuncId>,
    /// The method of each order of an object of a dataclass with an order,
    /// once a comparison needs it.
    pub orders: HashMap<CmpOp, FuncId>,
    /// The function that compares two objects of a dataclass with
    /// subclasses, once a comparison needs it.
    pub objects_eq: Option<FuncId>,
    /// The function that compares two values of a dataclass that may be
    /// `None`, once a comparison needs it.
    pub eq_or_none: Option<FuncId>,
    /// The function that gives the `str` of an object of the class or
    /// `None`, once a conversion needs it.
    pub str_or_none: Option<FuncId>,
    /// The function that gives the `repr` of an object of the class or
    /// `None`, once a conversion needs it.
    pub repr_or_none: Option<FuncId>,
}

impl ClassFuncs {
    /// The function that gives the `repr` of an object or `None` when
    /// `repr` is `true`, and the one that gives the `str` otherwise.
    fn or_none(&mut self, repr: bool) -> &mut Option<FuncId> {
        if repr {
            &mut self.repr_or_none
        } else {
            &mut self.str_or_none
        }
    }
}

/// The `class` statement of a class and its file.
#[derive(Clone, Copy)]
pub(super) struct Source<'a, 'db> {
    pub def: &'a ast::StmtClassDef,
    pub unit: &'a Unit<'a, 'db>,
}

/// A field of an object of a class.
#[derive(Clone)]
pub(super) struct Field {
    pub name: String,
    pub rep: Rep,
    /// The type that the checker gives the field, and `None` for a field
    /// that the compiler makes, as an item of a tuple or the `name` of a
    /// member of an `Enum`.
    pub shape: Option<Shape>,
    /// Whether the field may have no value. The class whose body declares
    /// the field first decides, for each class that descends from it.
    pub optional: bool,
    /// The variable of the module that holds the default of a field of a
    /// dataclass. The `class` statement gives it its value.
    pub default: Option<VarId>,
    /// What `field()` gives in a dataclass.
    pub options: FieldOptions,
}

impl Field {
    /// A field `name` that always has a value, without a default.
    pub fn new(name: String, rep: Rep, shape: Option<Shape>) -> Self {
        Field {
            name,
            rep,
            shape,
            optional: false,
            default: None,
            options: FieldOptions::default(),
        }
    }
}

/// An `InitVar` of a dataclass, which the `__init__` takes and passes to
/// `__post_init__`.
#[derive(Clone)]
pub(super) struct InitVar {
    pub name: String,
    pub rep: Rep,
    /// The variable of the module that holds the default.
    pub default: Option<VarId>,
}

/// An attribute that the body of a class assigns. The `class` statement
/// gives `var`, a variable of the module, its value. An attribute that may
/// have no value when the body ends is `flagged`, and so is its `var`. It is
/// one that only some paths of the body assign, that a `del` deletes, or
/// that only an assignment through the class gives.
#[derive(Clone)]
pub(super) struct Attribute {
    pub name: String,
    pub rep: Rep,
    pub var: VarId,
    pub flagged: bool,
}

/// The attribute of a name that a class has, as the global of each
/// [`Attribute`] of the name among the class and its bases, up to the first
/// that is not flagged, and the rep of their values. `complete` is `false`
/// when each global is flagged, so the class may have no attribute of the
/// name.
#[derive(Clone, PartialEq)]
pub(super) struct Inherited {
    pub chain: Vec<VarId>,
    pub rep: Rep,
    complete: bool,
}

impl Inherited {
    /// The value of the attribute, from the first class whose global has a
    /// value. The chain has to be complete.
    fn load(&self) -> Expr {
        assert!(self.complete, "an attribute that is not flagged");
        let mut chain = self.chain.iter().rev();
        let last = chain.next().expect("a global in the chain");
        chain.fold(load_global(*last, self.rep), |value, var| Expr::IfElse {
            cond: Box::new(Expr::HasBinding(Binding::Global(*var))),
            then: Box::new(load_global(*var, self.rep)),
            else_: Box::new(value),
        })
    }

    /// The statements that run `found` with the value of the attribute,
    /// from the first class whose global has a value, and `missing` when no
    /// global has one.
    fn select<E>(
        &self,
        found: impl Fn(Expr) -> Result<Vec<Stmt>, E>,
        missing: impl FnOnce() -> Result<Vec<Stmt>, E>,
    ) -> Result<Vec<Stmt>, E> {
        if self.complete {
            return found(self.load());
        }
        (self.chain.iter().rev()).try_fold(missing()?, |else_, var| {
            Ok(vec![Stmt::If {
                cond: Expr::HasBinding(Binding::Global(*var)),
                then: found(load_global(*var, self.rep))?,
                else_,
            }])
        })
    }
}

/// A generic class of the prelude, in the file of its module, with what
/// each of its type variables stands for in a copy.
#[derive(Clone)]
pub(super) struct ClassCopy {
    pub file: File,
    pub types: Vec<(String, TypeArg)>,
    /// `true` when a class of the prelude extends the generic class.
    pub extended: bool,
}

impl<'a, 'db> Declared<'a, 'db> {
    /// The field at `field` of an object of the class.
    pub fn field(&self, field: FieldId) -> &Field {
        (self.fields.get(field.index())).expect("a field of the class")
    }

    /// Returns `true` if the class is an `Enum` with `__init__`, which may
    /// give each member fields after the name and the value, `false`
    /// otherwise.
    pub fn has_init_fields(&self) -> bool {
        self.kind == Kind::Enum
            && (self.methods.iter()).any(|method| method.def.name.as_str() == "__init__")
    }

    /// What the class has as an `Enum`, and `None` for another class.
    pub fn enum_data(&self) -> Option<&EnumData> {
        match &self.data {
            KindData::Enum(data) => Some(data),
            _ => None,
        }
    }

    /// The members of an `Enum`, and none for another class.
    pub fn members(&self) -> &[Member] {
        self.enum_data().map_or(&[], |data| &data.members)
    }

    /// The boundary of a `Flag` or of an `IntFlag`, and `None` for another
    /// class.
    pub fn flag(&self) -> Option<Boundary> {
        self.enum_data()?.flag
    }

    /// Returns `true` if the class is an `Enum` with `global_enum`, `false`
    /// otherwise.
    pub fn global_enum(&self) -> bool {
        self.enum_data().is_some_and(|data| data.global_enum)
    }

    /// What the class has as a dataclass, and `None` for another class.
    pub fn dataclass_data(&self) -> Option<&DataclassData<'a>> {
        match &self.data {
            KindData::Dataclass(data) => Some(data),
            _ => None,
        }
    }

    /// The `class` statement of the class, and `None` for a class that the
    /// compiler makes.
    pub fn statement(&self) -> Option<&'a ast::StmtClassDef> {
        self.source.map(|source| source.def)
    }

    /// The `class` statement of a class of the program, with its file, and
    /// `None` for a copy of the prelude and for a class that the compiler
    /// makes.
    pub fn program_source(&self) -> Option<Source<'a, 'db>> {
        self.source.filter(|_| self.copy.is_none())
    }

    /// The `class` statement of a class that is not the class of a tuple.
    pub fn def(&self) -> &'a ast::StmtClassDef {
        self.statement().expect("a class with a class statement")
    }

    /// The file of a class that is not the class of a tuple.
    pub fn unit(&self) -> &'a Unit<'a, 'db> {
        self.source.expect("a class with a class statement").unit
    }

    /// The name of a class of the program after the name of its module.
    pub fn full_name(&self) -> String {
        self.unit().qualified(self.name())
    }

    /// The name of the class, which is `tuple` for the class of a tuple.
    pub fn name(&self) -> &str {
        self.statement().map_or("tuple", |def| def.name.as_str())
    }
}

/// The forms of a class that the compiler takes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Enum,
    Dataclass(Options),
    /// A class without a decorator, with the fields that its body
    /// annotates or that a method assigns on `self`, and with a base of the
    /// same form or none.
    Plain,
    /// The class of a tuple of a fixed length, with a field for each item.
    Tuple,
    /// A class with the one base `NamedTuple`, whose objects are tuples. It
    /// extends the class of the tuple with the reps of its fields.
    NamedTuple,
}

impl Kind {
    pub fn is_dataclass(self) -> bool {
        matches!(self, Kind::Dataclass(_))
    }

    /// Returns `true` if an object of the class is a tuple of a fixed length
    /// or of a `NamedTuple`, `false` otherwise.
    fn is_fixed_tuple(self) -> bool {
        matches!(self, Kind::Tuple | Kind::NamedTuple)
    }

    /// Returns `true` if a program may assign the fields of an object of
    /// the class, `false` otherwise.
    fn is_assignable(self) -> bool {
        matches!(
            self,
            Kind::Dataclass(Options { frozen: false, .. }) | Kind::Plain
        )
    }
}

/// A method of a class, with its function once
/// [`Lowering::declare_methods`] declares it.
#[derive(Clone, Copy)]
pub(super) struct Method<'a> {
    pub def: &'a ast::StmtFunctionDef,
    pub func: Option<FuncId>,
    pub kind: MethodKind,
    /// The setter of a `property`, with its function.
    pub setter: Option<(&'a ast::StmtFunctionDef, Option<FuncId>)>,
    /// `true` for a `staticmethod` that a method of a subclass overrides.
    pub overridden: bool,
}

/// What a method takes as its first parameter.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum MethodKind {
    /// The object, as `self`.
    Instance,
    /// Nothing, in a `staticmethod`, whose function has no `self`.
    Static,
    /// The class, as `cls`, in a `classmethod`. Its function has no
    /// parameter for `cls` and has a copy for each class that `cls` may
    /// stand for.
    Class,
    /// The object, as `self`, in the getter of a `property`, which a read
    /// of the attribute calls.
    Property,
    /// The object, as `self`, and the value, in the setter of a
    /// `property`, which an assignment to the attribute calls.
    Setter,
}

impl MethodKind {
    /// The name of the decorator of the kind, and `None` for
    /// [`MethodKind::Instance`], which has none.
    pub fn decorator(self) -> Option<&'static str> {
        match self {
            MethodKind::Instance => None,
            MethodKind::Static => Some("staticmethod"),
            MethodKind::Class => Some("classmethod"),
            MethodKind::Property | MethodKind::Setter => Some("property"),
        }
    }

    /// Returns `true` if the function of the kind takes the object as
    /// `self`, `false` otherwise.
    pub fn takes_self(self) -> bool {
        matches!(
            self,
            MethodKind::Instance | MethodKind::Property | MethodKind::Setter
        )
    }
}

impl<'a> Method<'a> {
    pub fn func(&self) -> FuncId {
        self.func.expect("a declared method")
    }

    /// The setter of a `property`, as a method of its own.
    pub fn setter(&self) -> Option<Method<'a>> {
        let (def, func) = self.setter?;
        Some(Method {
            def,
            func,
            kind: MethodKind::Setter,
            setter: None,
            overridden: false,
        })
    }

    /// The method, and then its setter when it has one.
    pub fn accessors(&self) -> impl Iterator<Item = Method<'a>> {
        std::iter::once(*self).chain(self.setter())
    }
}

impl<'a, 'db> Lowering<'a, 'db> {
    /// The class of the program of a value of `shape`, a member or an
    /// object of the class, and `None` for another shape.
    pub(super) fn class_of_shape(&self, shape: &Shape) -> Option<ClassId> {
        let (Shape::Instance(class, _) | Shape::EnumMember(class, _)) = shape else {
            return None;
        };
        self.classes.borrow().ids.get(class).copied()
    }

    /// The copy of the generic class `name` of `unit`, a module of the
    /// prelude, for a type whose type arguments are `args`. `None` when the
    /// module has no such class, or an argument has no rep, which the
    /// program could not hold.
    pub(super) fn prelude_class_with(
        &self,
        unit: &'a Unit<'a, 'db>,
        name: &str,
        args: Vec<Shape>,
    ) -> Option<ClassId> {
        for shape in args {
            self.type_arg(shape)?;
        }
        self.prelude_class_of(unit, name)
    }

    /// The copy of `class`.
    pub(super) fn prelude_class(&self, class: PreludeClass) -> ClassId {
        let unit = (self.prelude_unit(class.module())).expect("a module of the prelude");
        self.prelude_class_of(unit, class.name())
            .expect("a class of the prelude")
    }

    /// The class `name` of the module of `unit`, a module of the prelude, and
    /// `None` when no call of [`Self::prelude_class_of`] has created it.
    pub(super) fn known_prelude_class(&self, unit: &Unit, name: &str) -> Option<ClassId> {
        let key = (unit.file, name.to_owned());
        self.classes.borrow().copies.get(&key).copied()
    }

    /// The copy of the generic class `name` of the module of `unit`, which
    /// the first call for it creates. Each type variable of the prelude
    /// stands for a uniform value.
    pub(super) fn prelude_class_of(&self, unit: &'a Unit<'a, 'db>, name: &str) -> Option<ClassId> {
        let def = *unit.classes.get(name)?;
        if let Some(class) = self.known_prelude_class(unit, name) {
            return Some(class);
        }
        let types: Vec<(String, TypeArg)> = def
            .type_params
            .iter()
            .flat_map(|params| &params.type_params)
            .map(|param| (param.name().to_string(), TypeArg { rep: Rep::Uniform }))
            .collect();
        // The copy has its id before its form, because a field may hold
        // the class itself, directly or not.
        let id = {
            let mut classes = self.classes.borrow_mut();
            let id = classes.add(Declared {
                source: Some(Source { def, unit }),
                copy: Some(ClassCopy {
                    file: unit.file,
                    types: types.clone(),
                    extended: self.extended.contains(&(unit.file, name.to_owned())),
                }),
                ..Declared::new(Kind::Plain, Vec::new())
            });
            classes.copies.insert((unit.file, name.to_owned()), id);
            classes.forming.insert(id);
            id
        };
        let form = self.in_context(unit, types, Vec::new(), || self.copy_form(def));
        let CopyForm {
            base,
            checked,
            methods,
            fields,
        } = form;
        let mut classes = self.classes.borrow_mut();
        classes.forming.remove(&id);
        let declared = classes.get_mut(id);
        declared.base = base;
        declared.checked = checked;
        declared.methods = methods;
        declared.fields = fields;
        Some(id)
    }

    /// The class of a tuple with an item of each rep of `items`, which the
    /// first call for it declares.
    pub(super) fn tuple_class(&self, items: Vec<Rep>) -> ClassId {
        let mut classes = self.classes.borrow_mut();
        if let Some(&class) = classes.tuples.get(&items) {
            return class;
        }
        let fields = items
            .iter()
            .enumerate()
            .map(|(i, rep)| Field::new(i.to_string(), *rep, None))
            .collect();
        let id = classes.add(Declared::new(Kind::Tuple, fields));
        classes.tuples.insert(items, id);
        id
    }

    /// Returns `true` if `class` is the class of the empty tuple, `false`
    /// otherwise.
    pub(super) fn is_empty_tuple(&self, class: ClassId) -> bool {
        let classes = self.classes.borrow();
        let declared = classes.get(class);
        declared.kind.is_fixed_tuple() && declared.fields.is_empty()
    }

    /// Returns `true` if `class` is the class of a tuple of a fixed length
    /// or a `NamedTuple`, `false` otherwise.
    pub(super) fn is_fixed_tuple(&self, class: ClassId) -> bool {
        self.classes.borrow().get(class).kind.is_fixed_tuple()
    }

    /// Returns `true` if `class` is a `NamedTuple`, `false` otherwise.
    pub(super) fn is_named_tuple_class(&self, class: ClassId) -> bool {
        self.classes.borrow().get(class).kind == Kind::NamedTuple
    }

    /// The method `name` of `class`, which the class defines or takes from
    /// the nearest class that it descends from. `None` when no such class
    /// has a method of the name, or when a dataclass nearer to `class`
    /// writes the method.
    pub(super) fn method(&self, class: ClassId, name: &str) -> Option<Method<'a>> {
        let (owner, method) = self.classes.borrow().find_method(class, name)?;
        let copy = self.classes.borrow().get(owner).copy.clone();
        match copy {
            // A generic method waits for the types of a call.
            Some(copy) if method.func.is_none() && method.def.type_params.is_none() => {
                Some(Method {
                    func: Some(self.declare_copy_method(owner, copy, method.def)),
                    ..method
                })
            }
            _ => Some(method),
        }
    }

    /// Declares `def`, a method of `class`, a copy of a generic class of
    /// the prelude, with the types of the copy. A call gives a parameter
    /// with a default the value of the default.
    fn declare_copy_method(
        &self,
        class: ClassId,
        copy: ClassCopy,
        def: &'a ast::StmtFunctionDef,
    ) -> FuncId {
        let func = self.copy_method_func(class, copy.file, copy.types, def);
        let mut classes = self.classes.borrow_mut();
        let method = classes
            .get_mut(class)
            .methods
            .iter_mut()
            .find(|method| std::ptr::eq(method.def, def))
            .expect("a method of the class");
        method.func = Some(func);
        func
    }

    /// The function of `def`, a method of `class`, a copy of a generic
    /// class of the prelude in `file`, with `types` for its type variables.
    fn copy_method_func(
        &self,
        class: ClassId,
        file: File,
        types: Vec<(String, TypeArg)>,
        def: &'a ast::StmtFunctionDef,
    ) -> FuncId {
        let unit = self.prelude_unit_of(file);
        let signature = self.in_context(unit, types.clone(), Vec::new(), || {
            self.signature(def, Some((class, MethodKind::Instance)))
        });
        // The prelude joins a type variable only with `None`, which every
        // rep joins, or with another type variable.
        let (_, params, ret) = signature.expect("a method of the prelude with a signature");
        // A call through the program, as of the `__init__` of an
        // exception, binds the arguments of `*args` and takes the defaults.
        let fills = prelude_fills(def);
        let sig = Sig {
            types,
            ..Sig::new(unit, Some(def), (params, fills, ret))
        };
        self.funcs.borrow_mut().add_generated(sig, true)
    }

    /// The function of `def`, a generic method of `class`, a copy of a
    /// generic class of the prelude, whose own type variables stand for
    /// what `args` gives in order. The first call with these types declares
    /// it.
    pub(super) fn generic_copy_method(
        &self,
        class: ClassId,
        def: &'a ast::StmtFunctionDef,
        args: Vec<TypeArg>,
    ) -> FuncId {
        let key = (class, def.name.to_string(), args.clone());
        if let Some(&func) = self.classes.borrow().generic_methods.get(&key) {
            return func;
        }
        let copy = self
            .classes
            .borrow()
            .get(class)
            .copy
            .clone()
            .expect("a copy of a class of the prelude");
        let mut types = copy.types;
        types.extend(
            def.type_params
                .iter()
                .flat_map(|params| &params.type_params)
                .map(|param| param.name().to_string())
                .zip(args),
        );
        let func = self.copy_method_func(class, copy.file, types, def);
        self.classes.borrow_mut().generic_methods.insert(key, func);
        func
    }

    /// A new object of `class`, a copy of a generic class of the prelude,
    /// whose `__init__` takes `args`. The call may run out of memory at
    /// `site`.
    pub(super) fn new_copy(&self, class: ClassId, args: Vec<Expr>, site: Site) -> Expr {
        self.try_new_copy(class, args, site)
            .expect("an argument of the rep of its parameter")
    }

    /// The object of `class`, a copy of a class of the prelude, that `call`
    /// in the code of the prelude makes. A parameter without an argument
    /// takes the literal of its default.
    pub(super) fn prelude_construct(
        &self,
        call: &ast::ExprCall,
        class: ClassId,
    ) -> Result<Expr, Error> {
        self.classes.borrow_mut().instantiated.insert(class);
        let (def, init) = self.plain_init(class).expect("a copy with __init__");
        let bound = bound_params_of(call, (def, 1));
        let mut sig = self.funcs.borrow().get(init).clone();
        sig.def = Some(def);
        Ok(self.arguments(call, &sig, &bound)?.call(
            init,
            Rep::Object(class),
            self.site(call.range()),
        ))
    }

    /// [`Self::new_copy`], and the index of the first argument that the
    /// parameter of `__init__` cannot hold, when there is one.
    pub(super) fn try_new_copy(
        &self,
        class: ClassId,
        args: Vec<Expr>,
        site: Site,
    ) -> Result<Expr, usize> {
        self.classes.borrow_mut().instantiated.insert(class);
        let (_, init) = self.plain_init(class).expect("a copy with __init__");
        let params = self.funcs.borrow().get(init).params.clone();
        // An object of a class that descends from the class of a parameter
        // goes as an object of that class.
        let args = args
            .into_iter()
            .zip(params)
            .enumerate()
            .map(|(i, (arg, rep))| self.coerce(arg, rep).ok_or(i))
            .collect::<Result<Vec<_>, usize>>()?;
        Ok(generated_call(init, args, Rep::Object(class), site))
    }

    /// Returns `true` if a class of the prelude extends the generic class
    /// that `class` copies, `false` otherwise.
    fn is_extended(&self, class: ClassId) -> bool {
        let classes = self.classes.borrow();
        classes
            .get(class)
            .copy
            .as_ref()
            .is_some_and(|copy| copy.extended)
    }

    /// The function that a call of `method`, a method of `class`, a copy,
    /// calls. A class of the prelude may override the method, and then
    /// the call goes through the slot of the method.
    pub(super) fn dispatched(&self, class: ClassId, method: Method<'a>) -> FuncId {
        match self.is_extended(class) {
            true => self.method_slot(class, method),
            false => method.func(),
        }
    }

    /// The function that a call of the method `name` of `class`, a copy,
    /// calls, and `None` when the class has no such method.
    pub(super) fn dispatched_func(&self, class: ClassId, name: &str) -> Option<FuncId> {
        Some(self.dispatched(class, self.method(class, name)?))
    }

    /// The method `name` of `class` as [`Self::method`] gives it, for a
    /// class of the program, and `None` for a copy of a class of the
    /// prelude.
    pub(super) fn program_method(&self, class: ClassId, name: &str) -> Option<Method<'a>> {
        if self.prelude_file(class).is_some() {
            return None;
        }
        self.method(class, name)
    }

    /// The file of `class`, a class of the prelude, and `None` for a class
    /// of the program or for the class of a tuple of a fixed length.
    pub(super) fn prelude_file(&self, class: ClassId) -> Option<File> {
        Some(self.classes.borrow().get(class).copy.as_ref()?.file)
    }

    /// What each type variable of the class of `class` stands for, in the
    /// order of the variables, when `class` is a copy of a generic class of
    /// the prelude, and `None` otherwise.
    pub(super) fn copy_args(&self, class: ClassId) -> Option<Vec<TypeArg>> {
        let classes = self.classes.borrow();
        let copy = classes.get(class).copy.as_ref()?;
        Some(copy.types.iter().map(|(_, arg)| arg.clone()).collect())
    }

    /// The place and the rep of the field `name` of `class`, which the
    /// class has.
    pub(super) fn named_field(&self, class: ClassId, name: &str) -> (FieldId, Rep) {
        let classes = self.classes.borrow();
        let (i, field) = (classes.get(class).fields.iter().enumerate())
            .find(|(_, field)| field.name == name)
            .expect("a field of the class");
        (FieldId::new(i), field.rep)
    }

    /// The function of [`Self::method`], once the lowering declares it.
    pub(super) fn method_func(&self, class: ClassId, name: &str) -> Option<FuncId> {
        self.method(class, name)?.func
    }

    /// The classes that are `class` or descend from it.
    pub(super) fn descendants(&self, class: ClassId) -> Vec<ClassId> {
        // A later function may make a copy that extends a class of the
        // prelude, as `map` of two lists extends `map`.
        if self.is_extended(class) {
            self.reads_classes.set(true);
        }
        self.classes.borrow().descendants(class)
    }

    /// Returns `true` if another class descends from `class`, `false`
    /// otherwise.
    pub(super) fn has_subclass(&self, class: ClassId) -> bool {
        self.classes.borrow().has_subclass(class)
    }

    /// Returns `true` if `class` is `ancestor` or descends from it, `false`
    /// otherwise.
    pub(super) fn descends(&self, class: ClassId, ancestor: ClassId) -> bool {
        self.classes.borrow().chain(class).any(|c| c == ancestor)
    }

    /// The class of `def`, a `class` statement that the lowering finds in
    /// the code.
    pub(super) fn class_of(&self, def: &ast::StmtClassDef) -> Result<ClassId, Error> {
        if self.context.scope.borrow().is_some() {
            return Err(unsupported(def, "a class in a function"));
        }
        let classes = self.classes.borrow();
        (classes.all())
            .find(|id| (classes.get(*id).statement()).is_some_and(|own| std::ptr::eq(own, def)))
            .ok_or_else(|| unsupported(def, "a class in an if or a while"))
    }

    /// Returns `true` if `class` is the `object` of the builtins, `false`
    /// otherwise.
    pub(super) fn is_object(&self, class: &CheckerClass) -> bool {
        class.known == Some(KnownClass::Object)
    }

    /// Returns `true` if a value of `class` may be an object of any class
    /// of the program, as a value of `object`, of a structural type or of
    /// a protocol, `false` otherwise.
    pub(super) fn holds_any_class(&self, class: &CheckerClass) -> bool {
        self.is_object(class) || self.is_structural(class) || self.is_protocol(class)
    }

    pub(super) fn is_enum(&self, class: ClassId) -> bool {
        self.classes.borrow().get(class).kind == Kind::Enum
    }

    pub(super) fn is_dataclass(&self, class: ClassId) -> bool {
        self.classes.borrow().get(class).kind.is_dataclass()
    }

    /// The classes of the program, in the order of their ids.
    pub(super) fn all_classes(&self) -> impl Iterator<Item = ClassId> + use<> {
        self.classes.borrow().all()
    }

    /// The classes whose objects the program makes, in the order of their
    /// ids. A function that tests the exact class of a value has an arm for
    /// some of them, and the lowering writes it again when they change.
    pub(super) fn made_classes(&self) -> Vec<ClassId> {
        let classes = self.classes.borrow();
        (self.all_classes())
            .filter(|class| classes.instantiated.contains(class))
            .collect()
    }

    /// The class of each object that a value of `shape` may be, for the
    /// `str` of the value. A value of `object` may be an object of a copy
    /// that the lowering makes later, and the end of the lowering makes
    /// the `str` of each one.
    pub(super) fn str_classes_in(&self, shape: Option<Shape>) -> Vec<ClassId> {
        self.reading_str_classes(|| self.classes_in(shape))
    }

    /// What `classes` gives, the classes of the objects that a `str` takes.
    fn reading_str_classes(&self, classes: impl FnOnce() -> Vec<ClassId>) -> Vec<ClassId> {
        let (classes, any) = self.reading_classes(classes);
        if any {
            self.object_str.set(true);
        }
        classes
    }

    /// Returns `true` if the type variable `name` of the copy that the
    /// lowering is in stands for a uniform value, which may be an object of
    /// any class, `false` otherwise.
    fn any_type_var(&self, name: &str) -> bool {
        let types = self.context.types.borrow();
        types
            .iter()
            .any(|(var, arg)| var == name && arg.rep == Rep::Uniform)
    }

    /// Returns `true` if a value of `shape` may be an object of any class,
    /// `false` otherwise.
    fn holds_any_object(&self, shape: &Shape) -> bool {
        match shape {
            // The checker gives the type `~list` to `x` in the `else` of
            // `isinstance(x, list)`, and the compiler has no shape for it.
            Shape::Any | Shape::Other(_) => true,
            Shape::Instance(class, _) => self.holds_any_class(class),
            Shape::TypeVar(var) => self.any_type_var(&var.name),
            _ => false,
        }
    }

    /// The class of each object that a value of `shape` may be.
    pub(super) fn classes_in(&self, shape: Option<Shape>) -> Vec<ClassId> {
        let mut found = Vec::new();
        self.add_classes_in(shape, &mut found);
        found
    }

    /// The class of each object that a uniform value of `shape` may be, for
    /// the `str` of the value, as [`Self::str_classes_in`] says.
    pub(super) fn str_classes_in_uniform(&self, shape: Shape) -> Vec<ClassId> {
        self.reading_str_classes(|| {
            let mut found = Vec::new();
            self.add_classes_in_uniform(shape, &mut found);
            found
        })
    }

    /// Adds what [`Self::add_classes_in`] adds for a uniform value. A tuple
    /// of another class whose type converts to `shape` keeps its class
    /// there, as `(True,)` does for a `tuple[int] | str`.
    fn add_classes_in_uniform(&self, shape: Shape, found: &mut Vec<ClassId>) {
        let is_tuple = matches!(shape, Shape::Tuple(_) | Shape::TupleOf(_));
        self.add_classes_in(Some(shape), found);
        if is_tuple {
            self.reads_classes.set(true);
            for class in self.made_classes() {
                if self.is_tuple_like(class) && !found.contains(&class) {
                    found.push(class);
                }
            }
        }
    }

    fn add_classes_in(&self, shape: Option<Shape>, found: &mut Vec<ClassId>) {
        match shape {
            // A value is an object of a class that the program makes, and
            // the late functions see a class that the program makes later.
            Some(shape) if self.holds_any_object(&shape) => {
                self.reads_classes.set(true);
                found.extend(self.made_classes());
            }
            Some(Shape::Union(shapes)) => {
                for shape in shapes {
                    self.add_classes_in_uniform(shape, found);
                }
            }
            // An `int` of the program may be a member of an `IntEnum`.
            Some(Shape::Int | Shape::IntLit(_) | Shape::Float)
                if !self.in_prelude() && self.classes.borrow().int_member.is_some() =>
            {
                for class in self.made_classes() {
                    if self.is_int_enum(class) && !found.contains(&class) {
                        found.push(class);
                    }
                }
            }
            Some(ref shape) if let Some(class) = self.int_enum_of(shape) => {
                if !found.contains(&class) {
                    found.push(class);
                }
            }
            // A class is a function too, and its value is an object of `Type`.
            Some(Shape::Callable(..)) => {
                self.reads_classes.set(true);
                let made = self.made_classes().into_iter();
                found.extend(made.filter(|class| self.is_type_class(*class)));
            }
            // A value of a class may be an object of a subclass. A `list`,
            // a `dict` and a `set` are objects of a copy of the prelude.
            shape => {
                if let Some(class) = self.rep_of(shape).and_then(|rep| rep.class()) {
                    found.extend(self.descendants(class));
                }
            }
        }
    }

    /// The module of the prelude that defines `class`, when the class has
    /// copies: a generic class of the prelude, or any other one that the code
    /// of the prelude names. `None` otherwise.
    pub(super) fn copied_unit(&self, class: &CheckerClass) -> Option<&'a Unit<'a, 'db>> {
        let unit = self.prelude.iter().find(|unit| unit.file == class.file)?;
        let def = unit.classes.get(class.name.as_str())?;
        (def.type_params.is_some() || self.in_prelude()).then_some(unit)
    }

    /// The classes that a uniform value of `shape` may be and that `keep`
    /// takes, in the order of their ids.
    pub(super) fn uniform_classes(
        &self,
        shape: Option<Shape>,
        keep: impl Fn(ClassId) -> bool,
    ) -> Vec<ClassId> {
        let mut found = self.classes_in(shape);
        found.retain(|class| keep(*class));
        found.sort_by_key(|class| class.index());
        found.dedup();
        found
    }

    /// The rep of each field of an object of `class`.
    pub(super) fn field_reps(&self, class: ClassId) -> Vec<Rep> {
        let classes = self.classes.borrow();
        classes
            .get(class)
            .fields
            .iter()
            .map(|field| field.rep)
            .collect()
    }

    /// The fields of an object of `class`, in order.
    pub(super) fn field_ids(
        &self,
        class: ClassId,
    ) -> impl DoubleEndedIterator<Item = FieldId> + use<> {
        (0..self.field_count(class)).map(FieldId::new)
    }

    /// The number of fields of an object of `class`.
    pub(super) fn field_count(&self, class: ClassId) -> usize {
        self.classes.borrow().get(class).fields.len()
    }
}
