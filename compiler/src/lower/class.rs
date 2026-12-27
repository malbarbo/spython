//! The classes of the module. The compiler reads a fixed form of a
//! dataclass, of an `Enum`, of a `NamedTuple` and of a class with an
//! `__init__` in the text and asks the checker for the names and the
//! types. The compiled program runs no code of the decorator, of the base
//! nor of the annotations.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::convert::Infallible;

use super::shapes::{
    ArgBinding, ClassId as CheckerClass, ClassInfo, Shape, call_bindings, class_info,
    declared_shape, declares_type_var, expr_shape, function_info,
};
use ruff_db::files::File;
use ruff_python_ast as ast;
use ruff_python_ast::helpers::ReturnStatementVisitor;
use ruff_python_ast::statement_visitor::StatementVisitor;
use ruff_python_ast::visitor::{Visitor, walk_expr};
use ruff_text_size::{Ranged, TextRange, TextSize};
use ty_module_resolver::KnownModule;
use ty_python_semantic::SemanticModel;
use ty_python_semantic::types::KnownClass;

use super::binding::unpacks;
use super::call::is_module;
use super::class_flow::{Flow, Held as HeldNames, attribute_names, changed_names, runs_in_body};
use super::class_value::{TYPE_FIELDS, object_literals};
use super::closure::return_body;
use super::enums::{NAME, StrTest, VALUE};
use super::expr::int_literal;
use super::flow::{imported_name, names_in, reads_in};
use super::imported::LibraryRead;
use super::init::{
    Base, Init, SetterCall, check_enum_init, check_init, check_post_init, may_override,
};
use super::modules::without_literals;
use super::prelude::prelude_fills;
use super::resolve::{Named, TypeForm};
use super::special::{COMPARE, order_methods};
use super::tuple::is_literal;
use super::{
    ClassBody, ClassName, ClassValue, Comprehension, Fill, HashSet, Held, Imported, Locals,
    Lowering, ParamKind, Scope, Sig, TypeArg, Unit, bound_param, check_type_params, fill,
    func_params, params_of, private, read, read_held, unsupported,
};
use crate::Error;
use crate::cpython::dataclasses::{
    CLASS_NAMESPACE, DATACLASSES, REPLACE_FRAMES, mutable_default, mutable_default_frames,
};
use crate::cpython::{Class, names, traceback};
use crate::ir::{
    Binding, ClassId, CmpOp, Expr, FUNCTION_REPR, Func, FuncId, Hinted, Literal, LogicOp, ModuleId,
    Place, Rep, Site, Stmt, Undefined, UserClass, VarId,
};

/// The classes of the module.
#[derive(Default)]
pub(super) struct Classes<'a, 'db> {
    /// The class of each class of the checker.
    pub ids: HashMap<CheckerClass, ClassId>,
    pub list: Vec<Declared<'a, 'db>>,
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
    /// The function that converts a tuple of a class to a tuple of another
    /// class, by the two classes, and `None` for two classes without one.
    pub conversions: HashMap<(ClassId, ClassId), Option<FuncId>>,
    /// The function that converts a tuple of a class or `None` to a tuple
    /// of another class or `None`, by the two classes.
    pub optional_conversions: HashMap<(ClassId, ClassId), FuncId>,
    /// The function that converts a uniform value that holds a tuple to a
    /// tuple of a class, by the class and whether the program sees the
    /// tuple.
    pub normalizers: Vec<(ClassId, bool, FuncId)>,
    /// The function that tells whether a uniform value holds a tuple.
    pub tuple_test: Option<FuncId>,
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
    /// The function that gives the item of a tuple of a class at an index
    /// that the checker does not know, by the class.
    pub tuple_indexes: HashMap<ClassId, FuncId>,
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
    /// one. A member of a `StrEnum` is the `str` in its field [`OWN`].
    pub str_member: Option<ClassId>,
    /// The function that gives the member of a `StrEnum` whose field [`OWN`]
    /// is a `str`, by the class.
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

/// The field with the `str` that a member of a `StrEnum` is. No attribute
/// of the program has the name.
const OWN: &str = "$own";

/// Why the lowering refuses a value that every type argument of a generic
/// class shares.
const SHARED: &str = "a value of the class for an attribute with a type variable";

/// Where an attribute that may have no value is. An object or its class has
/// it when the field or one of the globals has a value.
#[derive(Clone, Default, PartialEq, Eq, Hash)]
pub(super) struct Holder {
    /// The field of the object, with the first class that has the field.
    pub field: Option<(ClassId, u32)>,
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
                        .statement
                        .is_some_and(|def| def.body.iter().any(ast::Stmt::is_ann_assign_stmt))
                }))
            || (names::OBJECT_ATTRIBUTES.binary_search(&name).is_ok()
                && !(declared.kind == Kind::NamedTuple
                    && matches!(name, "__dict__" | "__weakref__")))
            || (declared.kind.is_dataclass()
                && names::DATACLASS_ATTRIBUTES.binary_search(&name).is_ok())
            // The default of an `InitVar` is an attribute of the class.
            || (declared.init_vars.iter())
                .any(|(init_var, _, default)| init_var == name && default.is_some())
            || (declared.kind == Kind::NamedTuple
                && names::NAMED_TUPLE_ATTRIBUTES.binary_search(&name).is_ok())
            // The members of an `Enum` are attributes of each member.
            || (declared.kind == Kind::Enum
                && (names::ENUM_ATTRIBUTES.binary_search(&name).is_ok()
                    || declared.members.iter().any(|member| member.is_named(name))))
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
    pub fn has_class_attribute(&self, class: ClassId, name: &str) -> bool {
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
        let defs = || (self.chain(class)).filter_map(|class| self.get(class).statement);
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
                .zip(declared.defaults.iter().zip(&declared.field_options))
                .filter(|(_, (default, options))| default.is_some() && !options.factory)
                .map(|((name, _), _)| name.as_str());
            let init_vars = (declared.init_vars.iter())
                .filter(|(_, _, default)| default.is_some())
                .map(|(name, _, _)| name.as_str());
            let written = names::DATACLASS_ATTRIBUTES.iter().copied();
            let annotations = (declared.statement)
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
        for (i, (field, _)) in self.get(class).fields.iter().enumerate().skip(copied) {
            let name = private::in_cpython(defs(), field);
            let at = u32::try_from(i).expect("fewer than 2^32 fields");
            if !self.is_optional(class, at) {
                listed.insert(name, None);
            } else if let Some(holder) = listed.entry(name).or_insert_with(Holder::some) {
                let owner = (self.chain(class))
                    .take_while(|class| self.field_index(*class, field).is_some())
                    .last();
                holder.field = Some((owner.expect("the class itself"), at));
            }
        }
        listed
    }

    /// The index of the field `name` of `class`.
    pub fn field_index(&self, class: ClassId, name: &str) -> Option<u32> {
        let field = (self.get(class).fields.iter()).position(|(field, _)| field == name)?;
        Some(u32::try_from(field).expect("fewer than 2^32 fields"))
    }

    /// Returns `true` if the field at `field` of `class` may have no
    /// value, `false` otherwise.
    pub fn is_optional(&self, class: ClassId, field: u32) -> bool {
        let optional = &self.get(class).optional;
        optional
            .get(usize::try_from(field).expect("a field"))
            .is_some_and(|optional| *optional)
    }

    /// The index of the field `name` of `class`, when the field may have
    /// no value.
    pub fn optional_named(&self, class: ClassId, name: &str) -> Option<u32> {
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
        (0..self.list.len())
            .map(ClassId::new)
            .filter(|other| self.chain(*other).any(|c| c == class))
            .collect()
    }

    /// Returns `true` if another class descends from `class`, `false`
    /// otherwise.
    pub fn has_subclass(&self, class: ClassId) -> bool {
        (0..self.list.len())
            .map(ClassId::new)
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
        for class in (0..self.list.len()).map(ClassId::new) {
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
        let root = |id: usize| self.root(ClassId::new(id)).index();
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
        for (id, class) in self.list.iter().enumerate() {
            if class.kind == Kind::Plain {
                *plain_tree.get_mut(root(id)).expect("a class") = true;
            }
        }
        let unset: Vec<bool> = (0..self.list.len())
            .map(|id| *plain_tree.get(root(id)).expect("a class"))
            .collect();
        let dataclass_chain: Vec<bool> = (0..self.list.len())
            .map(|id| {
                (self.chain(ClassId::new(id))).any(|class| self.get(class).kind.is_dataclass())
            })
            .collect();
        let mut classes: Vec<UserClass> = self
            .list
            .into_iter()
            .enumerate()
            .map(|(id, class)| UserClass {
                mutable: class.kind.is_assignable() || class.has_init_fields(),
                ordered: class.ordered,
                base: class.base,
                optional: {
                    let mut optional = class.optional;
                    optional.resize(class.fields.len(), false);
                    optional
                },
                fields: class.fields.iter().map(|(_, rep)| *rep).collect(),
                tuple: class.kind.is_tuple(),
                unset: *unset.get(id).expect("a class"),
                members: {
                    let str = self.str_member.is_some() && class.base == self.str_member;
                    (class.members.into_iter())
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
                            literals.extend(assigned.map(|(_, rep)| Literal::Unset(*rep)));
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
    /// The `class` statement of the class, and `None` for the class of a
    /// tuple, which the compiler makes.
    pub statement: Option<&'a ast::StmtClassDef>,
    /// The file of `statement`.
    pub unit: Option<&'a Unit<'a, 'db>>,
    /// As [`crate::ir::Var::ordered`].
    pub ordered: Option<ModuleId>,
    pub kind: Kind,
    /// The class that the class extends, of the program or of the prelude.
    pub base: Option<ClassId>,
    /// `true` when the `__init__` of a class of [`Kind::Plain`], its own
    /// or the one that it takes, lets `self` escape.
    pub init_escapes: bool,
    /// Each call of a setter on `self` in the own `__init__` of a class of
    /// [`Kind::Plain`].
    pub init_calls: InitCalls,
    /// The fields that the body of a dataclass or of a class of
    /// [`Kind::Plain`] annotates, in the order of the body.
    pub checked: Checked,
    /// The `InitVar`s that the body of a dataclass annotates, in the order
    /// of the body.
    pub own_init_vars: Checked,
    /// Each `InitVar` of a dataclass and of the classes that it descends
    /// from, in order, with its rep and the variable of the module that
    /// holds its default when it has one. The `__init__` takes it and
    /// passes it to `__post_init__`.
    pub init_vars: Vec<(String, Rep, Option<VarId>)>,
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
    /// The type of each field, in the order of `fields`.
    pub shapes: Vec<Shape>,
    /// Whether each field may have no value, in the order of `fields`. The
    /// class whose body declares the field first decides, for each class
    /// that descends from it.
    pub optional: Vec<bool>,
    /// The name and the rep of each field of an object of the class. A
    /// member of an `Enum` has `name` and `value`.
    pub fields: Vec<(String, Rep)>,
    pub members: Vec<Member>,
    /// How a `Flag` or an `IntFlag` takes a value with a bit of no member,
    /// and `None` for another class.
    pub flag: Option<Boundary>,
    /// Whether the class has `global_enum`, as the `RegexFlag` of `re`
    /// does. Its members use `global_flag_repr`.
    pub global_enum: bool,
    /// The function that gives an `Enum` as a value, once a read of the
    /// class needs it.
    pub value: Option<FuncId>,
    /// The `str` that the compiler writes for an object of exactly the
    /// class, as the one of a member of an `Enum`.
    pub own_str: Option<FuncId>,
    /// The `repr` that the compiler writes for an object of exactly the
    /// class, and that a class without `__repr__` has.
    pub own_repr: Option<FuncId>,
    /// The `format` that the compiler writes for an object of exactly the
    /// class, which `object.__format__` or `Enum.__format__` gives.
    pub own_format: Option<FuncId>,
    /// The truth that the compiler writes for an object of a class whose
    /// truth comes from the `__len__` of this class, or, for a class
    /// without a base, from neither `__bool__` nor `__len__`.
    pub own_truth: Option<FuncId>,
    /// The `hash` of an object of a class whose `hash` comes from this
    /// class, once a table needs it.
    pub own_hash: Option<FuncId>,
    /// The function that makes an object from a value for each field of a
    /// dataclass, or for each parameter of the `__init__` of a class of
    /// [`Kind::Plain`], once a call needs it.
    pub init: Option<FuncId>,
    /// The `__init__` of a dataclass, which assigns each field of an object
    /// of the class or of a subclass, once a call of `super().__init__`
    /// needs it.
    pub reinit: Option<FuncId>,
    /// The methods of the class, in the order of the body.
    pub methods: Vec<Method<'a>>,
    /// The function `__eq__` of a dataclass, once a comparison needs it.
    pub eq: Option<FuncId>,
    /// The method of each order of an object of a dataclass with an order,
    /// once a comparison needs it.
    pub orders: HashMap<CmpOp, FuncId>,
    /// The function that compares two values of a dataclass that may be
    /// `None`, once a comparison needs it.
    pub eq_or_none: Option<FuncId>,
    /// The function that gives the `str` of an object of the class or
    /// `None`, once a conversion needs it.
    pub str_or_none: Option<FuncId>,
    /// The function that gives the `repr` of an object of the class or
    /// `None`, once a conversion needs it.
    pub repr_or_none: Option<FuncId>,
    /// The variable of the module that holds the default of each field of
    /// a dataclass that has one. The `class` statement gives it its value.
    pub defaults: Vec<Option<VarId>>,
    /// The options of each field, which `field()` gives in a dataclass.
    pub field_options: Vec<FieldOptions>,
    /// The name of each field and of each `InitVar` of a dataclass, those
    /// of its bases first, as the `__init__` takes them, and whether the
    /// `__init__` may leave it out.
    pub init_order: Vec<(&'a str, bool)>,
    /// The attributes that the body of a class of [`Kind::Plain`] assigns.
    pub attributes: Vec<Attribute>,
    /// What the class copies, for a copy of a generic class of the prelude.
    pub copy: Option<ClassCopy>,
}

impl Declared<'_, '_> {
    /// A class of `kind` with `fields`, without a statement, a base, a
    /// method or a function of the compiler yet.
    fn new(kind: Kind, fields: Vec<(String, Rep)>) -> Self {
        Declared {
            statement: None,
            unit: None,
            ordered: None,
            kind,
            base: None,
            init_escapes: false,
            init_calls: InitCalls::default(),
            checked: Vec::new(),
            own_init_vars: Vec::new(),
            init_vars: Vec::new(),
            implicit: Vec::new(),
            unset: Vec::new(),
            shapes: Vec::new(),
            optional: Vec::new(),
            fields,
            members: Vec::new(),
            flag: None,
            global_enum: false,
            value: None,
            own_str: None,
            own_repr: None,
            own_format: None,
            own_truth: None,
            own_hash: None,
            init: None,
            reinit: None,
            methods: Vec::new(),
            eq: None,
            orders: HashMap::new(),
            eq_or_none: None,
            str_or_none: None,
            repr_or_none: None,
            defaults: Vec::new(),
            field_options: Vec::new(),
            init_order: Vec::new(),
            attributes: Vec::new(),
            copy: None,
        }
    }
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
            cond: Box::new(Expr::Bound(Binding::Global(*var))),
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
                cond: Expr::Bound(Binding::Global(*var)),
                then: found(load_global(*var, self.rep))?,
                else_,
            }])
        })
    }
}

/// What an object of `class` has with a name. `field` is the index of its
/// field of the name, and `attribute` is the attribute of the name that its
/// class has.
struct Found {
    class: ClassId,
    field: Option<u32>,
    attribute: Option<Inherited>,
}

/// A field that the body of no class annotates, or that an assignment
/// through an object gives to an attribute of the class, with the type
/// that the checker gives and the first assignment of the field, which
/// may be in another file than the class.
#[derive(Clone)]
pub(super) struct Implicit<'a> {
    pub name: String,
    pub shape: Shape,
    pub range: TextRange,
    /// The path of the file of `range`.
    path: &'a str,
}

/// What a copy of a generic class of the prelude has, with the types of
/// the copy: its base, its fields as the checker and the lowering give
/// them, and its methods.
struct CopyForm<'a> {
    base: Option<ClassId>,
    checked: Checked,
    methods: Vec<Method<'a>>,
    shapes: Vec<Shape>,
    fields: Vec<(String, Rep)>,
}

/// What [`Lowering::plain_form`] finds in a class without a decorator.
struct PlainForm<'a> {
    /// The fields that the body annotates.
    checked: Checked,
    /// The fields that a method assigns on `self` without an annotation.
    implicit: Vec<Implicit<'a>>,
    methods: Vec<Method<'a>>,
    /// `true` when the `__init__` lets `self` escape.
    escapes: bool,
    /// The fields, of the class or of a base, that the `__init__` may
    /// leave without a value where a read may see them.
    unset: Vec<String>,
    /// Each call of a setter on `self` in the own `__init__`.
    calls: InitCalls,
}

/// Each call of a setter on `self` in an `__init__`, with the fields that
/// the `__init__` sees.
#[derive(Default)]
pub(super) struct InitCalls {
    pub calls: Vec<SetterCall>,
    pub fields: Vec<String>,
    /// The fields of [`Base::given`].
    pub given: Vec<String>,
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
    /// Returns `true` if the class is an `Enum` with `__init__`, which may
    /// give each member fields after the name and the value, `false`
    /// otherwise.
    pub fn has_init_fields(&self) -> bool {
        self.kind == Kind::Enum
            && (self.methods.iter()).any(|method| method.def.name.as_str() == "__init__")
    }

    /// The `class` statement of a class that is not the class of a tuple.
    pub fn def(&self) -> &'a ast::StmtClassDef {
        self.statement.expect("a class with a class statement")
    }

    /// The file of a class that is not the class of a tuple.
    pub fn unit(&self) -> &'a Unit<'a, 'db> {
        self.unit.expect("a class with a class statement")
    }

    /// The name of a class of the program after the name of its module.
    pub fn full_name(&self) -> String {
        self.unit().qualified(self.name())
    }

    /// The name of the class, which is `tuple` for the class of a tuple.
    pub fn name(&self) -> &str {
        self.statement.map_or("tuple", |def| def.name.as_str())
    }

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

    /// Returns `true` if an object of the class is a tuple, `false`
    /// otherwise.
    fn is_tuple(self) -> bool {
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

/// The arguments of the decorator of a dataclass that the compiler takes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Options {
    /// `false` for `eq=False`, whose objects compare by their identity.
    pub eq: bool,
    /// `true` for `order=True`, whose objects of the same class compare by
    /// `<` as tuples of their fields.
    pub order: bool,
    /// `true` for `frozen=True`, whose fields keep their first value.
    pub frozen: bool,
    /// `true` for `unsafe_hash=True`, whose objects have the `hash` of
    /// their fields even when they may change.
    pub unsafe_hash: bool,
    /// `true` for `kw_only=True`, whose `__init__` takes the fields of the
    /// body by name alone.
    pub kw_only: bool,
}

impl Options {
    /// Returns `true` if the decorator writes a `__hash__` of the fields,
    /// `false` otherwise.
    pub fn hashes(self) -> bool {
        self.unsafe_hash || self.eq && self.frozen
    }

    /// Each method that the decorator writes, in the order of the text
    /// that the module `dataclasses` writes, with its count of lines and
    /// the place of its code among them. The code of the `__init__` has
    /// `init` lines.
    pub fn methods(self, init: usize) -> impl Iterator<Item = (&'static str, usize, usize)> {
        [
            Some(("__init__", 1 + init, 2)),
            Some(("__repr__", 3, 3)),
            self.eq.then_some(("__eq__", 6, 5)),
            self.order.then_some(("__lt__", 4, 3)),
            self.order.then_some(("__le__", 4, 3)),
            self.order.then_some(("__gt__", 4, 3)),
            self.order.then_some(("__ge__", 4, 3)),
            self.frozen.then_some(("__setattr__", 4, 3)),
            self.frozen.then_some(("__delattr__", 4, 3)),
            self.hashes().then_some(("__hash__", 2, 2)),
        ]
        .into_iter()
        .flatten()
    }
}

/// A parameter of the `__init__` of a dataclass or of a `NamedTuple`.
pub(super) struct InitParam {
    pub name: String,
    pub rep: Rep,
    pub default: InitDefault,
    pub source: InitSource,
}

/// What gives a parameter of an `__init__` the value that a call leaves out.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum InitDefault {
    /// Nothing, so each call gives the value.
    Required,
    /// The global that holds the default.
    Value(VarId),
    /// The factory of the field. The global stands for the value that the
    /// call leaves out, and no code reads it.
    Factory(VarId),
}

impl InitDefault {
    fn new(var: Option<VarId>, factory: bool) -> Self {
        match var {
            None => InitDefault::Required,
            Some(var) if factory => InitDefault::Factory(var),
            Some(var) => InitDefault::Value(var),
        }
    }

    /// The global that a call passes in place of the value that it leaves
    /// out.
    fn var(self) -> Option<VarId> {
        match self {
            InitDefault::Required => None,
            InitDefault::Value(var) | InitDefault::Factory(var) => Some(var),
        }
    }

    pub fn is_factory(self) -> bool {
        matches!(self, InitDefault::Factory(_))
    }
}

/// What a parameter of an `__init__` is.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum InitSource {
    /// The field at the index in [`Declared::fields`].
    Field(usize),
    InitVar,
}

/// The form of a dataclass, as [`Lowering::dataclass_form`] gives it.
struct DataclassForm<'a> {
    /// The name and the type of each field of the body.
    checked: Checked,
    /// The name and the type of each `InitVar` of the body.
    init_vars: Checked,
    methods: Vec<Method<'a>>,
    /// What [`Declared::init_order`] holds.
    init_order: Vec<(&'a str, bool)>,
}

/// The parameters of the `__init__` of a dataclass, as
/// [`Lowering::init_params`] gives them.
struct InitParams {
    /// The rep and the default of each parameter.
    params: Vec<(Rep, Option<VarId>)>,
    /// The value that the code gives each field, and `None` for a field
    /// that it leaves alone.
    values: Vec<Option<Expr>>,
    /// The value of each `InitVar`, which goes to `__post_init__`.
    init_vars: Vec<Expr>,
}

/// The options of a field of a dataclass, which `field()` gives.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct FieldOptions {
    /// `false` for `init=False`, which leaves the field out of the
    /// parameters of the `__init__`.
    pub init: bool,
    /// `false` for `repr=False`, which leaves the field out of the `repr`.
    pub repr: bool,
    /// `false` for `compare=False`, which leaves the field out of `==`, of
    /// the order and of the `hash`.
    pub compare: bool,
    /// `true` for `default_factory`, whose call gives the field a new
    /// `list`, `dict` or `set`.
    pub factory: bool,
}

impl Default for FieldOptions {
    fn default() -> Self {
        FieldOptions {
            init: true,
            repr: true,
            compare: true,
            factory: false,
        }
    }
}

impl Default for Options {
    fn default() -> Self {
        Options {
            eq: true,
            order: false,
            frozen: false,
            unsafe_hash: false,
            kw_only: false,
        }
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

/// How a flag takes a value with a bit of no member, as `_boundary_` of
/// `enum.py` says.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Boundary {
    /// A `Flag` raises `ValueError`.
    Strict,
    /// An `IntFlag` keeps the bit.
    Keep,
}

/// A member of an `Enum`, with its value.
pub(super) struct Member {
    pub name: String,
    pub value: Literal,
    /// The names of the later assignments of the value in the class, which
    /// give the member too.
    pub aliases: Vec<String>,
}

impl Member {
    /// Returns `true` if the class gives the member under `name`, `false`
    /// otherwise.
    pub fn is_named(&self, name: &str) -> bool {
        self.name == name || self.aliases.iter().any(|alias| alias == name)
    }
}

impl<'a, 'db> Lowering<'a, 'db> {
    /// Declares the class of `def`, a `class` statement of the module. The
    /// fields of a dataclass wait for [`Self::declare_fields`], since they
    /// may hold an object of a class that comes later.
    pub(super) fn declare_class(&self, def: &'a ast::StmtClassDef) -> Result<(), Error> {
        let name = def.name.as_str();
        if self.namespace().borrow().imports.contains_key(name) {
            return Err(unsupported(&def.name, "a name of an import and of a class"));
        }
        if self.namespace().borrow().type_forms.contains_key(name) {
            return Err(unsupported(&def.name, "a name of a class and of a type"));
        }
        check_type_params(def.type_params.as_deref())?;
        // A decorator other than `dataclass` may make the class something
        // else, which the checker does not describe.
        let options = self.dataclass_decorator(def)?;
        self.check_class_object(def)?;
        let info = class_info(self.model(), def).ok_or_else(|| unsupported(def, "this class"))?;
        let mut base = self.program_base(def, &info, options)?;
        let mut init_escapes = false;
        let mut init_calls = InitCalls::default();
        let mut implicit = Vec::new();
        let mut unset = Vec::new();
        let mut own_init_vars = Vec::new();
        let mut init_order = Vec::new();
        let mut flag = None;
        let (kind, checked, fields, members, methods) = if self.is_named_tuple(def) {
            if options.is_some() {
                return Err(unsupported(def, "a NamedTuple with a decorator"));
            }
            let (checked, methods) = self.named_tuple_form(def)?;
            (Kind::NamedTuple, checked, Vec::new(), Vec::new(), methods)
        } else if let Some(options) = options {
            let form = self.dataclass_form(def, &info, base, options)?;
            own_init_vars = form.init_vars;
            init_order = form.init_order;
            let (checked, methods) = (form.checked, form.methods);
            let kind = Kind::Dataclass(options);
            (kind, checked, Vec::new(), Vec::new(), methods)
        } else if base.is_some() || self.has_no_base(def, &info) {
            let form = self.plain_form(def, &info, base)?;
            init_escapes = form.escapes;
            init_calls = form.calls;
            implicit = form.implicit;
            unset = form.unset;
            (
                Kind::Plain,
                form.checked,
                Vec::new(),
                Vec::new(),
                form.methods,
            )
        } else {
            let (members, methods, known) =
                self.enum_members(def, &info.mro, info.enum_members.as_deref())?;
            let value = members
                .first()
                .map_or(Rep::Int, |member| member.value.rep());
            // A pseudo-member of a flag without the bits of a member has
            // no name, and an `IntEnum` shares its base with `IntFlag`.
            let name = match known {
                KnownClass::Flag | KnownClass::IntFlag | KnownClass::IntEnum => Rep::StrOrNone,
                _ => Rep::Str,
            };
            flag = match known {
                KnownClass::Flag => Some(Boundary::Strict),
                KnownClass::IntFlag => Some(Boundary::Keep),
                _ => None,
            };
            let mut fields = vec![("name".to_owned(), name), ("value".to_owned(), value)];
            fields.extend(self.enum_init_fields(def, &info, &members, &methods)?);
            match known {
                KnownClass::IntEnum | KnownClass::IntFlag => base = Some(self.int_member()),
                KnownClass::StrEnum => {
                    base = Some(self.str_member());
                    fields.push((OWN.to_owned(), Rep::Str));
                }
                _ => {}
            }
            (Kind::Enum, Vec::new(), fields, members, methods)
        };
        if kind != Kind::Enum
            && let Some(unique) = (def.decorator_list.iter()).find(|d| self.is_unique(def, d))
        {
            return Err(unsupported(unique, "this decorator of a class"));
        }
        // The prelude writes `global_enum` only on the `IntFlag` of `re`.
        let global_enum = (def.decorator_list.iter()).find(|d| self.is_global_enum(d));
        if let Some(decorator) = global_enum
            && flag != Some(Boundary::Keep)
        {
            return Err(unsupported(decorator, "this decorator of a class"));
        }
        let mut classes = self.classes.borrow_mut();
        let id = ClassId::new(classes.list.len());
        classes.list.push(Declared {
            statement: Some(def),
            unit: Some(self.context.unit.get()),
            flag,
            global_enum: global_enum.is_some(),
            base,
            init_escapes,
            init_calls,
            checked,
            own_init_vars,
            init_order,
            implicit,
            unset,
            members,
            methods,
            ..Declared::new(kind, fields)
        });
        if matches!(kind, Kind::Dataclass(options) if options.eq) {
            classes.eq_dataclasses = true;
        }
        if kind == Kind::Enum && !classes.get(id).members.is_empty() {
            classes.instantiated.insert(id);
        }
        // The `__init__` that the decorator writes passes `self` to
        // `__post_init__`, where a method of a subclass may read its fields.
        if kind.is_dataclass() {
            let escapes = classes.find_method(id, "__post_init__").is_some();
            classes.get_mut(id).init_escapes = escapes;
        }
        (self.namespace().borrow_mut().classes)
            .entry(name.to_owned())
            .or_default()
            .push(id);
        classes.ids.insert(info.id, id);
        drop(classes);
        // A uniform `int` may be a member, whose `str` and `repr` the
        // writing of a uniform value finds by its class.
        if self.is_int_enum(id) {
            self.class_conversion(id, false);
            self.class_conversion(id, true);
        }
        // The `repr` of a `str` finds a member of a `StrEnum` by its `own`
        // field and gives the `repr` of the member.
        if self.is_str_enum(id) {
            self.class_conversion(id, true);
        }
        Ok(())
    }

    /// The fields that the `__init__` among `methods` of `def`, an `Enum`
    /// with `members`, assigns, which CPython calls for each member when
    /// it makes the class. The checker gives them in `info`.
    fn enum_init_fields(
        &self,
        def: &ast::StmtClassDef,
        info: &ClassInfo,
        members: &[Member],
        methods: &[Method<'a>],
    ) -> Result<Vec<(String, Rep)>, Error> {
        let Some(init) = (methods.iter()).find(|method| method.def.name.as_str() == "__init__")
        else {
            return Ok(Vec::new());
        };
        // CPython calls the `__init__` of a new member for an alias too, and
        // then throws the member away.
        if members.iter().any(|member| !member.aliases.is_empty()) {
            return Err(unsupported(def, "an alias in an Enum with __init__"));
        }
        let mut fields = Vec::new();
        for attribute in &info.instance_attributes {
            let name = attribute.name.as_str();
            if ["name", "value", "_name_", "_value_"].contains(&name) {
                return Err(unsupported(
                    init.def,
                    "an __init__ that assigns the name or the value",
                ));
            }
            // The module starts each member with a value of the field that
            // no read sees before the call, which these reps have.
            let rep = self.rep_of(Some(attribute.shape.clone()));
            let Some(rep @ (Rep::Int | Rep::Float | Rep::Bool | Rep::Str | Rep::Uniform)) = rep
            else {
                return Err(unsupported(init.def, "a field of this type in an Enum"));
            };
            fields.push((attribute.name.clone(), rep));
        }
        let names: Vec<&str> = ["name", "value"]
            .into_iter()
            .chain(fields.iter().map(|(name, _)| name.as_str()))
            .collect();
        if !check_enum_init(init.def, &names)?.is_empty() {
            return Err(unsupported(
                init.def,
                "an __init__ of an Enum that may leave a field without a value",
            ));
        }
        Ok(fields)
    }

    /// The base of each `IntEnum` and `IntFlag`, which the first call
    /// declares. It has the fields of a member of an `IntEnum`, and no
    /// object of its own. A pseudo-member of an `IntFlag` may have no name.
    fn int_member(&self) -> ClassId {
        let fields = vec![
            ("name".to_owned(), Rep::StrOrNone),
            ("value".to_owned(), Rep::Int),
        ];
        self.member_base(|classes| &mut classes.int_member, fields)
    }

    /// The base of each `StrEnum`, which the first call declares. It has
    /// the fields of a member of a `StrEnum`, and no object of its own.
    fn str_member(&self) -> ClassId {
        let fields = ["name", "value", OWN].map(|name| (name.to_owned(), Rep::Str));
        self.member_base(|classes| &mut classes.str_member, fields.into())
    }

    /// The base of members in `slot` of the classes, which the first call
    /// declares with `fields`.
    fn member_base(
        &self,
        slot: for<'c> fn(&'c mut Classes<'a, 'db>) -> &'c mut Option<ClassId>,
        fields: Vec<(String, Rep)>,
    ) -> ClassId {
        let mut classes = self.classes.borrow_mut();
        if let Some(class) = *slot(&mut classes) {
            return class;
        }
        let id = ClassId::new(classes.list.len());
        classes.list.push(Declared::new(Kind::Enum, fields));
        *slot(&mut classes) = Some(id);
        id
    }

    /// Returns `true` if `class` is a `StrEnum`, whose members are `str`s,
    /// `false` otherwise.
    pub(super) fn is_str_enum(&self, class: ClassId) -> bool {
        self.has_member_base(class, self.classes.borrow().str_member)
    }

    /// Returns `true` if `class` is an `IntEnum`, whose members are `int`s,
    /// `false` otherwise.
    pub(super) fn is_int_enum(&self, class: ClassId) -> bool {
        self.has_member_base(class, self.classes.borrow().int_member)
    }

    /// Returns `true` if `base`, a base of members, is the base of `class`,
    /// `false` otherwise.
    fn has_member_base(&self, class: ClassId, base: Option<ClassId>) -> bool {
        base.is_some() && self.classes.borrow().get(class).base == base
    }

    /// The class of the program of a value of `shape`, a member or an
    /// object of the class, and `None` for another shape.
    pub(super) fn class_of_shape(&self, shape: &Shape) -> Option<ClassId> {
        let (Shape::Instance(class, _) | Shape::EnumMember(class, _)) = shape else {
            return None;
        };
        self.classes.borrow().ids.get(class).copied()
    }

    /// The `IntEnum` or the `StrEnum` of a value of `shape`, a member or an
    /// object of the class, and `None` for another shape. A member of such
    /// a class is an `int` or a `str` of the program.
    pub(super) fn primitive_enum_of(&self, shape: &Shape) -> Option<ClassId> {
        (self.class_of_shape(shape))
            .filter(|class| self.is_int_enum(*class) || self.is_str_enum(*class))
    }

    /// The `IntEnum` of a value of `shape`, a member or an object of the
    /// class, and `None` for another shape.
    pub(super) fn int_enum_of(&self, shape: &Shape) -> Option<ClassId> {
        self.class_of_shape(shape)
            .filter(|class| self.is_int_enum(*class))
    }

    /// The copy of the generic class `name` of `unit`, a module of the
    /// prelude, for a type whose type arguments are `args`. `None` when the
    /// module has no such class, or an argument has no rep, which the
    /// program could not hold.
    pub(super) fn prelude_class(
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

    /// The copy of the class `name` of the module `module` of the prelude.
    /// The prelude has to have the class.
    pub(super) fn prelude_class_named(&self, module: &str, name: &str) -> ClassId {
        let unit = self.prelude_unit(module).expect("a module of the prelude");
        self.prelude_class_of(unit, name)
            .expect("a class of the prelude")
    }

    /// The copy of the generic class `name` of the module of `unit`, and
    /// `None` when no call of [`Self::prelude_class_of`] has created it.
    pub(super) fn existing_copy(&self, unit: &Unit, name: &str) -> Option<ClassId> {
        let key = (unit.file, name.to_owned());
        self.classes.borrow().copies.get(&key).copied()
    }

    /// The copy of the generic class `name` of the module of `unit`, which
    /// the first call for it creates. Each type variable of the prelude
    /// stands for a uniform value.
    pub(super) fn prelude_class_of(&self, unit: &'a Unit<'a, 'db>, name: &str) -> Option<ClassId> {
        let def = *unit.classes.get(name)?;
        if let Some(class) = self.existing_copy(unit, name) {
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
            let id = ClassId::new(classes.list.len());
            classes.list.push(Declared {
                statement: Some(def),
                unit: Some(unit),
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
            shapes,
            fields,
        } = form;
        let mut classes = self.classes.borrow_mut();
        classes.forming.remove(&id);
        let declared = classes.get_mut(id);
        declared.base = base;
        declared.checked = checked;
        declared.shapes = shapes;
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
        let id = ClassId::new(classes.list.len());
        let fields = items
            .iter()
            .enumerate()
            .map(|(i, rep)| (i.to_string(), *rep))
            .collect();
        classes.list.push(Declared::new(Kind::Tuple, fields));
        classes.tuples.insert(items, id);
        id
    }

    /// Returns `true` if `class` is the class of the empty tuple, `false`
    /// otherwise.
    pub(super) fn is_empty_tuple(&self, class: ClassId) -> bool {
        let classes = self.classes.borrow();
        let declared = classes.get(class);
        declared.kind.is_tuple() && declared.fields.is_empty()
    }

    /// Returns `true` if `class` is the class of a tuple of a fixed length
    /// or a `NamedTuple`, `false` otherwise.
    pub(super) fn is_tuple(&self, class: ClassId) -> bool {
        self.classes.borrow().get(class).kind.is_tuple()
    }

    /// Returns `true` if `class` is a `NamedTuple`, `false` otherwise.
    pub(super) fn is_named_tuple_class(&self, class: ClassId) -> bool {
        self.classes.borrow().get(class).kind == Kind::NamedTuple
    }

    /// The base, the fields and the methods of `def`, a generic class of
    /// the module of the prelude that the lowering is in, with the types of
    /// the copy that the lowering declares. Each field has the rep of its
    /// type, which a list of a type variable always has.
    fn copy_form(&self, def: &'a ast::StmtClassDef) -> CopyForm<'a> {
        let info = class_info(self.model(), def).expect("a class of the prelude");
        // A class of the prelude extends another class of the prelude, or
        // `object`.
        let base = match self.rep_of(info.base.clone()) {
            Some(Rep::Object(base)) if self.copy_file(base).is_some() => Some(base),
            _ => None,
        };
        // A subclass takes the fields of its base, so a field of the base
        // cannot hold the subclass.
        assert!(
            base.is_none_or(|base| !self.classes.borrow().forming.contains(&base)),
            "a class of the prelude whose base has its form"
        );
        let PlainForm {
            checked,
            implicit,
            methods,
            unset,
            ..
        } = self
            .plain_form(def, &info, base)
            .expect("a class of the prelude of the plain form");
        assert!(
            implicit.is_empty(),
            "a class of the prelude annotates each field"
        );
        // The creation of an exception gives `args` its value without the
        // `__init__` of `Raisable`, as `BaseException_new` of CPython does.
        // `Raisable` is the class of `exceptions.py` without a base.
        let exception = || match base {
            Some(base) => self.descends(base, self.raisable()),
            None => self.is_exceptions_file(self.context.unit.get().file),
        };
        assert!(
            unset.is_empty() || unset.iter().all(|field| field == "args") && exception(),
            "the __init__ of a class of the prelude assigns each field"
        );
        assert!(
            dataclass_fields(def).all(|node| node.value.is_none()),
            "a class of the prelude without attributes of the class"
        );
        // The fields of the base come first.
        let (mut fields, mut shapes) = base.map_or_else(Default::default, |base| {
            let classes = self.classes.borrow();
            let base = classes.get(base);
            (base.fields.clone(), base.shapes.clone())
        });
        for (name, shape) in &checked {
            if fields.iter().any(|(field, _)| field == name) {
                continue;
            }
            let rep = self
                .rep_of(Some(shape.clone()))
                .expect("a field of a class of the prelude with a rep");
            fields.push((name.clone(), rep));
            shapes.push(shape.clone());
        }
        CopyForm {
            base,
            checked,
            methods,
            shapes,
            fields,
        }
    }

    /// Runs `f` in the file of `class`, a class of the program.
    fn in_class<T>(
        &self,
        class: ClassId,
        f: impl FnOnce() -> Result<T, Error>,
    ) -> Result<T, Error> {
        let unit = self.classes.borrow().get(class).unit();
        self.in_unit(unit, f)
    }

    /// The classes of the program so far, without the copies of the
    /// prelude and the classes that the compiler makes.
    fn program_classes(&self) -> Vec<ClassId> {
        let classes = self.classes.borrow();
        (self.all_classes())
            .filter(|class| {
                let declared = classes.get(*class);
                declared.unit.is_some() && declared.copy.is_none()
            })
            .collect()
    }

    /// Gives each field of each class of the program with fields that the
    /// checker gives the rep of its values, once every class has an id.
    pub(super) fn declare_fields(&self) -> Result<(), Error> {
        let mut class_stores = HashMap::new();
        // A store may give a field that a `del` then deletes, so the `del`s
        // come after the stores.
        for unit in self.units {
            self.in_context(unit, Vec::new(), Vec::new(), || {
                self.declare_stores(&mut class_stores);
            });
        }
        for unit in self.units {
            self.in_context(unit, Vec::new(), Vec::new(), || {
                self.declare_attribute_deletes();
            });
        }
        let unset = self.classes.borrow().unset_fields();
        let classes = self.program_classes();
        for class in &classes {
            let stores = class_stores.get(class).map_or(&[][..], Vec::as_slice);
            self.in_class(*class, || self.declare_class_fields(*class, stores, &unset))?;
        }
        for (class, name) in unset {
            self.in_class(class, || self.check_unset_field(class, &name))?;
        }
        for class in classes {
            self.in_class(class, || self.check_post_init_of(class))?;
        }
        Ok(())
    }

    /// Declares what each assignment to an attribute in the file gives an
    /// object, and adds the ones through a class to `class_stores`.
    fn declare_stores(&self, class_stores: &mut HashMap<ClassId, Vec<&'a str>>) {
        for attr in written_attributes(self.context.unit.get().suite) {
            if attr.ctx.is_del() {
                continue;
            }
            if let Some(class) = self.object_in_scan(&attr.value) {
                self.declare_object_attribute(class, attr);
            } else if let Some(class) = self.class_in_scan(&attr.value) {
                class_stores.entry(class).or_default().push(&attr.attr);
            }
        }
    }

    /// Declares what each `del` of an attribute in the file takes from an
    /// object.
    fn declare_attribute_deletes(&self) {
        for attr in written_attributes(self.context.unit.get().suite) {
            if !attr.ctx.is_del() {
                continue;
            }
            let Some(class) = self.object_in_scan(&attr.value) else {
                continue;
            };
            let mut classes = self.classes.borrow_mut();
            if classes.deletable(class, &attr.attr) {
                classes.get_mut(class).unset.push(attr.attr.to_string());
            }
        }
    }

    /// The class of the object that `value` gives. A class as a value is an
    /// object of `Type`, which has no attribute that the program assigns.
    fn object_in_scan(&self, value: &ast::Expr) -> Option<ClassId> {
        match self.rep_of(expr_shape(self.model(), value)) {
            Some(Rep::Object(class)) if !self.is_class_object(class) => Some(class),
            _ => None,
        }
    }

    /// [`Self::class_named`] for code that has no scope yet, where only the
    /// checker knows the class that a function imports.
    fn class_in_scan(&self, value: &ast::Expr) -> Option<ClassId> {
        match expr_shape(self.model(), value) {
            Some(Shape::Class(class)) => self.classes.borrow().ids.get(&class).copied(),
            _ => self.class_named(value),
        }
    }

    /// Gives each field of `class` its rep, as [`Self::declare_fields`]
    /// says. `stores` are the attributes that the program assigns through
    /// the class, and `unset` are the fields that may have no value.
    fn declare_class_fields(
        &self,
        class: ClassId,
        stores: &[&'a str],
        unset: &[(ClassId, String)],
    ) -> Result<(), Error> {
        let (def, kind, checked, implicit, base) = {
            let classes = self.classes.borrow();
            let declared = classes.get(class);
            if declared.kind == Kind::Enum {
                return Ok(());
            }
            let base = declared.base.map(|base| {
                let base = classes.get(base);
                (
                    base.fields.clone(),
                    base.defaults.clone(),
                    base.field_options.clone(),
                    base.shapes.clone(),
                    base.optional.clone(),
                )
            });
            (
                declared.def(),
                declared.kind,
                declared.checked.clone(),
                declared.implicit.clone(),
                base,
            )
        };
        // The fields of the base come first, and a field that the class
        // declares again keeps its place, with the default of the class.
        let (mut fields, mut defaults, mut field_options, mut shapes, mut optional) =
            base.unwrap_or_default();
        let inherited = fields.len();
        // A copy of the prelude, as a class of `exceptions.py`, has
        // fields without defaults or options.
        defaults.resize(inherited, None);
        field_options.resize_with(inherited, FieldOptions::default);
        shapes.resize(inherited, Shape::Any);
        optional.resize(inherited, false);
        for (name, shape) in checked {
            let node = annotation_of(def, &name);
            let rep = self
                .rep_of(Some(shape.clone()))
                .filter(|rep| *rep != Rep::None)
                .ok_or_else(|| unsupported(node, "a field of this type"))?;
            // The value of a field of a class of the plain form is an
            // attribute of the class, which `__init__` does not read.
            let (value, options) = match kind {
                Kind::Dataclass(_) => self.field_spec(node)?,
                _ => (node.value.as_deref(), FieldOptions::default()),
            };
            if options.factory && self.factory_class(rep).is_none() {
                return Err(unsupported(node, "a default_factory of this type"));
            }
            // The object reads the default from the class, and CPython binds
            // a function to the object.
            if !options.init
                && let Some(value) = value
                && expr_shape(self.model(), value).is_none_or(|shape| self.takes_function(&shape))
            {
                return Err(unsupported(
                    value,
                    "a function as the default of a field with init=False",
                ));
            }
            // The call fills a field of a factory that it leaves out
            // with a new value in place of the variable, which no code
            // reads.
            let default = ((value.is_some() || options.factory) && kind != Kind::Plain)
                .then(|| self.vars.borrow_mut().add_unnamed(rep));
            match fields.iter().position(|(field, _)| *field == name) {
                Some(i) => {
                    let inherited = fields.get(i).expect("a field of the base").1;
                    // The checker rejects a field of another type, which
                    // the struct of a subclass cannot have.
                    if inherited != rep {
                        return Err(unsupported(
                            node,
                            "a field of another type than in the base",
                        ));
                    }
                    *defaults.get_mut(i).expect("a field of the base") = default;
                    *field_options.get_mut(i).expect("a field of the base") = options;
                    *shapes.get_mut(i).expect("a field of the base") = shape;
                }
                None => {
                    fields.push((name, rep));
                    defaults.push(default);
                    field_options.push(options);
                    shapes.push(shape);
                }
            }
        }
        for field in implicit {
            let Implicit {
                name,
                shape,
                range,
                path,
            } = field;
            // A base may hold the field for an assignment through an
            // object of the base.
            if fields.iter().any(|(field, _)| *field == name) {
                continue;
            }
            let rep = self
                .rep_of(Some(shape.clone()))
                .filter(|rep| *rep != Rep::None)
                .ok_or_else(|| unsupported(&range, "a field of this type").in_file(path))?;
            fields.push((name, rep));
            defaults.push(None);
            field_options.push(FieldOptions::default());
            shapes.push(shape);
        }
        // An attribute of an object hides a method of its class, and
        // the compiler would call the method in its place.
        for (name, _) in &fields {
            let Some((owner, method)) = self.classes.borrow().find_method(class, name) else {
                continue;
            };
            let message = "a field with the name of a method";
            return Err(match find_annotation(def, name) {
                Some(node) if owner != class => unsupported(node, message),
                _ => {
                    let path = self.classes.borrow().get(owner).unit().path;
                    unsupported(&method.def.name, message).in_file(path)
                }
            });
        }
        optional.extend(
            (fields.get(inherited..).unwrap_or_default().iter())
                .map(|(name, _)| unset.iter().any(|(c, n)| *c == class && n == name)),
        );
        // A `NamedTuple` goes where the tuple of its reps goes.
        let named = self.is_named_tuple_class(class);
        let tuple = named.then(|| self.tuple_class(fields.iter().map(|(_, rep)| *rep).collect()));
        let init_vars = self.declare_init_vars(class, &fields)?;
        let has_attributes = matches!(kind, Kind::Plain | Kind::Dataclass(_));
        let mut attributes = if has_attributes {
            self.class_attributes(def, class, kind)?
        } else {
            Vec::new()
        };
        // An assignment through the class to an attribute of a base, or
        // to a name that an annotation without a value declares, gives
        // the class an attribute of its own from then on. A `ClassVar`
        // without a value declares such an attribute even when no
        // assignment comes.
        let base = self.classes.borrow().get(class).base;
        let class_vars = (dataclass_fields(def))
            .filter(|node| node.value.is_none() && self.is_class_var(node))
            .filter_map(|node| Some(node.target.as_name_expr()?.id.as_str()));
        for name in class_vars
            .chain(stores.iter().copied())
            .filter(|_| has_attributes)
        {
            if attributes.iter().any(|a| a.name == *name) {
                continue;
            }
            let inherited = base.and_then(|base| self.classes.borrow().inherited(base, name));
            let rep = match inherited {
                Some(inherited) => inherited.rep,
                None => match self.declared_attribute(class, name)? {
                    Some(rep) => rep,
                    None => continue,
                },
            };
            let mut vars = self.vars.borrow_mut();
            let var = vars.add_unnamed(rep);
            vars.get_mut(var).flagged = true;
            attributes.push(Attribute {
                name: name.to_owned(),
                rep,
                var,
                flagged: true,
            });
        }
        let mut classes = self.classes.borrow_mut();
        let declared = classes.get_mut(class);
        declared.fields = fields;
        declared.defaults = defaults;
        declared.field_options = field_options;
        declared.init_vars = init_vars;
        declared.shapes = shapes;
        declared.optional = optional;
        declared.attributes = attributes;
        if tuple.is_some() {
            declared.base = tuple;
        }
        drop(classes);
        if (kind.is_dataclass() || named) && self.init_param_count(class) > super::MAX_PARAMS {
            let what = "a class whose __init__ has more than 1000 parameters";
            return Err(unsupported(&def.name, what));
        }
        Ok(())
    }

    /// The rep of the attribute `name` that an assignment through `class`
    /// gives the class, when an annotation without a value in the body of
    /// `class` or of a base declares the name, and `None` otherwise. The
    /// class may then have no attribute of the name. A dataclass makes the
    /// value of an annotation an attribute of the class, which the compiler
    /// does not keep, so a value in any class of the chain gives `None`.
    fn declared_attribute(&self, class: ClassId, name: &str) -> Result<Option<Rep>, Error> {
        let defs: Vec<_> = {
            let classes = self.classes.borrow();
            (classes.chain(class))
                .map(|class| {
                    let declared = classes.get(class);
                    Some((declared.unit?, declared.statement?))
                })
                .collect::<Option<_>>()
                .unwrap_or_default()
        };
        if defs.is_empty() || (defs.iter()).any(|(_, def)| body_attribute(def, name).is_some()) {
            return Ok(None);
        }
        let Some((unit, node)) =
            (defs.iter()).find_map(|(unit, def)| Some((unit, find_annotation(def, name)?)))
        else {
            return Ok(None);
        };
        self.rep_of(declared_shape(unit.model, node))
            .filter(|rep| *rep != Rep::None)
            .map(Some)
            .ok_or_else(|| {
                unsupported(node, "an attribute of a class of this type").in_file(unit.path)
            })
    }

    /// Makes the attribute `attr` of an object of `class` a field without a
    /// value, when the object has no field of the name and the body of a
    /// class of the object assigns the name. The assignment gives the object
    /// an attribute that hides the one of the class. The field goes in the
    /// class nearest to the root, among `class` and its bases, whose body
    /// assigns the name. A dataclass keeps the attribute of its class.
    fn declare_object_attribute(&self, class: ClassId, attr: &ast::ExprAttribute) {
        let name = attr.attr.as_str();
        let mut classes = self.classes.borrow_mut();
        if classes.chain_declares(class, name) || !classes.plain_hierarchy(class) {
            return;
        }
        let Some((owner, (stmt, first))) = (classes.chain(class))
            .filter_map(|class| Some((class, body_attribute(classes.get(class).def(), name)?)))
            .last()
        else {
            return;
        };
        let Some(shape) = attribute_shape(classes.get(owner).unit().model, stmt, first) else {
            return;
        };
        let declared = classes.get_mut(owner);
        declared.implicit.push(Implicit {
            name: name.to_owned(),
            shape,
            range: attr.range(),
            path: self.context.unit.get().path,
        });
        declared.unset.push(name.to_owned());
    }

    /// The attributes that the body of `def`, a class of `kind`, assigns,
    /// each with the rep of its values and a new global that holds its
    /// value. The other assignments in the body of a dataclass give the
    /// defaults of its fields, so a dataclass has the `ClassVar`s alone.
    fn class_attributes(
        &self,
        def: &ast::StmtClassDef,
        class: ClassId,
        kind: Kind,
    ) -> Result<Vec<Attribute>, Error> {
        let base = self.classes.borrow().get(class).base;
        // Each name keeps the rep that the base gives it.
        let mut found: Vec<(&ast::ExprName, Rep, Option<Rep>)> = Vec::new();
        let names = (def.body.iter())
            .flat_map(|stmt| (attribute_names(stmt).into_iter()).map(move |name| (stmt, name)));
        for (stmt, name) in names {
            // CPython gives the class itself one of these names from the
            // body, and its objects and subclasses another.
            if TYPE_FIELDS.contains(&name.id.as_str()) && !self.in_prelude() {
                return Err(unsupported(stmt, "an assignment to this name in a class"));
            }
            if kind != Kind::Plain
                && !matches!(stmt, ast::Stmt::AnnAssign(node) if self.is_class_var(node))
            {
                continue;
            }
            if let ast::Stmt::AnnAssign(node) = stmt
                && declares_type_var(self.model(), node)
            {
                return Err(unsupported(name, SHARED));
            }
            let rep = self
                .value_rep(attribute_shape(self.model(), stmt, name))
                .ok_or_else(|| unsupported(name, "an attribute of a class of this type"))?;
            let entry = found.iter_mut().find(|(first, ..)| first.id == name.id);
            let declared = match &entry {
                Some((.., declared)) => *declared,
                None => self.base_attribute_rep(def, base, name)?,
            };
            // A read through the base takes the rep of the base, so a tuple
            // that converts to it goes in with that rep.
            let rep = match declared {
                Some(declared) if self.converts(declared, rep) => declared,
                _ => rep,
            };
            match entry {
                Some((_, joined, _)) => {
                    *joined = self.join(*joined, rep).ok_or_else(|| {
                        unsupported(name, "an attribute with values of two types")
                    })?;
                }
                None => found.push((name, rep, declared)),
            }
        }
        // A body that does not end makes no class.
        let held = match kind {
            Kind::Plain => Flow::default().body(&def.body, HeldNames::new()),
            _ => None,
        };
        let attribute = |(name, mut rep, declared): (&ast::ExprName, Rep, Option<Rep>)| {
            self.check_statement_names(def, base, name)?;
            let flagged = (held.as_ref()).is_some_and(|held| held.get(&*name.id) != Some(&true));
            // The checker takes the type of the base for a name without an
            // annotation in the body, so an assignment through the class
            // may give it any value of that type.
            if let Some(declared) = declared {
                rep = (self.join(rep, declared))
                    .ok_or_else(|| unsupported(name, "an attribute with values of two types"))?;
            }
            if rep == Rep::None {
                return Err(unsupported(name, "an attribute of a class of this type"));
            }
            // A read may give the value of the base, which may have another
            // type than the annotation of this one.
            if flagged
                && let Some(base) = base
                && let Some(inherited) = self.classes.borrow().inherited(base, &name.id)
                && (inherited.rep != rep || find_annotation(def, &name.id).is_some())
            {
                return Err(unsupported(
                    name,
                    "an attribute that may have no value, with another declaration in the base",
                ));
            }
            let mut vars = self.vars.borrow_mut();
            let var = vars.add_unnamed(rep);
            vars.get_mut(var).flagged = flagged;
            Ok(Attribute {
                name: name.id.to_string(),
                rep,
                var,
                flagged,
            })
        };
        found.into_iter().map(attribute).collect()
    }

    /// The rep that `base` gives to `name`, an attribute that the body of
    /// `def` assigns, and `None` when the body annotates the name or no
    /// base declares it.
    fn base_attribute_rep(
        &self,
        def: &ast::StmtClassDef,
        base: Option<ClassId>,
        name: &ast::ExprName,
    ) -> Result<Option<Rep>, Error> {
        let Some(base) = base else {
            return Ok(None);
        };
        if find_annotation(def, &name.id).is_some() {
            return Ok(None);
        }
        let inherited = self.classes.borrow().inherited(base, &name.id);
        match inherited {
            Some(inherited) => Ok(Some(inherited.rep)),
            None => self.declared_attribute(base, &name.id),
        }
    }

    /// Refuses `name`, an attribute that the body of `def` assigns, when its
    /// values may have a type that the attribute of `base` does not have. The
    /// checker compares the two only when the body of a base declares the
    /// name or assigns it alone.
    fn check_statement_names(
        &self,
        def: &ast::StmtClassDef,
        base: Option<ClassId>,
        name: &ast::ExprName,
    ) -> Result<(), Error> {
        let classes = self.classes.borrow();
        let bases: Vec<_> = (base.into_iter().flat_map(|base| classes.chain(base)))
            .filter_map(|class| Some((classes.get(class).unit?, classes.get(class).statement?)))
            .collect();
        if bases.iter().any(|(_, def)| {
            find_annotation(def, &name.id).is_some()
                || body_attribute(def, &name.id).is_some()
                    && statement_name(def, &name.id).is_none()
        }) {
            return Ok(());
        }
        let inherited = bases.iter().find_map(|(unit, def)| {
            let shapes = body_shapes(unit.model, def, &name.id);
            (!shapes.is_empty()).then_some(shapes)
        });
        let own = body_shapes(self.model(), def, &name.id);
        match inherited {
            Some(inherited) if !own.iter().all(|shape| inherited.contains(shape)) => {
                Err(unsupported(
                    name,
                    "an attribute of another type than the one of the base",
                ))
            }
            _ => Ok(()),
        }
    }

    /// Refuses the field `name` that `class` declares first and that may
    /// have no value when `class` is a dataclass, as the functions that the
    /// decorator writes read each field.
    fn check_unset_field(&self, class: ClassId, name: &str) -> Result<(), Error> {
        let classes = self.classes.borrow();
        let declared = classes.get(class);
        if !declared.kind.is_dataclass() {
            return Ok(());
        }
        let range = field_declaration(declared.def(), name).unwrap_or(declared.def().range());
        Err(unsupported(
            &range,
            "a field of a dataclass that the __init__ of a subclass may leave without a value",
        ))
    }

    /// Declares each method of each class, once each field has its rep.
    pub(super) fn declare_methods(&self) -> Result<(), Error> {
        // A call declares a method of a copy, with the types of the copy.
        for class in self.program_classes() {
            self.in_class(class, || self.declare_class_methods(class))?;
        }
        Ok(())
    }

    fn declare_class_methods(&self, class: ClassId) -> Result<(), Error> {
        let mut methods = self.classes.borrow().get(class).methods.clone();
        for method in &mut methods {
            method.func = Some(self.declare_method(*method, class)?);
            if let Some(setter) = method.setter() {
                let func = self.declare_method(setter, class)?;
                method.setter = Some((setter.def, Some(func)));
            }
        }
        self.classes.borrow_mut().get_mut(class).methods = methods.clone();
        for method in methods.iter().flat_map(Method::accessors) {
            self.check_special(class, method)?;
        }
        // A field or an attribute of the class with the name would hide
        // the method, or the method would hide it.
        let descendants = self.classes.borrow().descendants(class);
        for method in &methods {
            let name = method.def.name.as_str();
            let classes = self.classes.borrow();
            let Some(decorator) = method.kind.decorator() else {
                // The checker compares the method with the other attributes.
                let bound = |class| {
                    classes
                        .get(class)
                        .statement
                        .and_then(|def| statement_name(def, name))
                };
                let hidden = (descendants.iter())
                    .flat_map(|&object| classes.chain(object))
                    .find_map(|class| Some((bound(class)?, class)));
                if let Some((bound, class)) = hidden {
                    return Err(unsupported(bound, "an attribute with the name of a method")
                        .in_file(classes.get(class).unit().path));
                }
                continue;
            };
            if descendants.iter().any(|&object| {
                classes.field_index(object, name).is_some()
                    || (classes.chain(object)).any(|class| {
                        (classes.get(class).attributes.iter())
                            .any(|attribute| attribute.name == name)
                    })
                    || (classes.get(object).members.iter()).any(|member| member.is_named(name))
            }) {
                return Err(unsupported(
                    method.def,
                    &format!("a {decorator} with the name of an attribute"),
                ));
            }
        }
        let base = self.classes.borrow().get(class).base;
        for method in (methods.iter().flat_map(Method::accessors))
            .filter(|method| method.def.name.as_str() != "__init__")
        {
            let name = method.def.name.as_str();
            if let Some(base) = base
                && method.kind != MethodKind::Setter
            {
                self.check_init_setters(base, method)?;
            }
            // A setter overrides the nearest setter, even past a getter
            // without one, so each setter of a slot takes the same rep.
            let overridden = match method.kind {
                MethodKind::Setter => base.and_then(|base| {
                    let classes = self.classes.borrow();
                    (classes.chain(base)).find_map(|class| classes.own_setter(class, name))
                }),
                _ => base.and_then(|base| self.method(base, name)),
            };
            let Some(overridden) = overridden else {
                continue;
            };
            // A call through the class takes the `staticmethod` of the
            // class, and a call through an object checks the classes
            // that descend from the class of the object.
            match (method.kind, overridden.kind) {
                (MethodKind::Static, MethodKind::Static) => {
                    let mut classes = self.classes.borrow_mut();
                    let (owner, _) = classes
                        .find_method(base.expect("a base"), name)
                        .expect("the overridden method");
                    let methods = &mut classes.get_mut(owner).methods;
                    (methods.iter_mut())
                        .filter(|method| method.def.name.as_str() == name)
                        .for_each(|method| method.overridden = true);
                }
                (ours, theirs) if ours == theirs => self.check_override(method, overridden)?,
                _ => {
                    return Err(unsupported(
                        method.def,
                        "an override of a method by a method of another kind",
                    ));
                }
            }
        }
        Ok(())
    }

    /// Checks that the setter of `method`, a method of a class with the
    /// base `base`, may run in the place of the setter that an `__init__`
    /// of `base` or of a class that it descends from calls on `self`,
    /// which the check of the `__init__` took for the one that runs. A
    /// method without a setter leaves the call none.
    fn check_init_setters(&self, base: ClassId, method: Method<'a>) -> Result<(), Error> {
        let name = method.def.name.as_str();
        let setter = method.setter();
        let classes = self.classes.borrow();
        for owner in classes.chain(base) {
            let declared = classes.get(owner);
            let InitCalls {
                calls,
                fields,
                given,
            } = &declared.init_calls;
            let mut calls = calls.iter().filter(|call| call.name == name).peekable();
            if calls.peek().is_none() {
                continue;
            }
            let fields: Vec<&str> = fields.iter().map(String::as_str).collect();
            let given: Vec<&str> = given.iter().map(String::as_str).collect();
            for call in calls {
                let fits = match setter {
                    Some(setter) => may_override(
                        setter.def,
                        call,
                        (&fields, &given),
                        &declared.unset,
                        declared.init_escapes,
                    )?,
                    None => false,
                };
                if !fits {
                    return Err(unsupported(
                        method.def,
                        "an override of a setter that an __init__ of a base calls, with other fields",
                    ));
                }
            }
        }
        Ok(())
    }

    /// Returns `true` if `name`, a read in a frame whose `self` is an object
    /// of `class`, may run before the object has a value in its field of the
    /// name, though the field is not optional, `false` otherwise. Such a
    /// read is in the code of an `__init__`, of a setter that an `__init__`
    /// calls, or of a `__post_init__`.
    pub(super) fn may_lack_field(&self, class: ClassId, name: &ast::ExprName) -> bool {
        let classes = self.classes.borrow();
        let declared = classes.get(class);
        if declared
            .unit
            .is_none_or(|unit| unit.file != self.context.unit.get().file)
        {
            return false;
        }
        let Some(method) = (declared.methods.iter().flat_map(Method::accessors))
            .find(|method| method.def.range().contains_range(name.range()))
        else {
            return false;
        };
        let descendants = classes.descendants(class);
        let own = method.def.name.as_str();
        let post_init = own == "__post_init__" && declared.kind.is_dataclass();
        // The `__init__` of a class may call a setter of a base.
        let runs = match method.kind {
            MethodKind::Setter => (descendants.iter())
                .flat_map(|class| classes.chain(*class))
                .any(|class| {
                    let InitCalls { calls, .. } = &classes.get(class).init_calls;
                    calls.iter().any(|call| call.name == own)
                }),
            _ => own == "__init__" || post_init,
        };
        runs && descendants.iter().any(|class| {
            let declared = classes.get(*class);
            let field = classes.field_index(*class, &name.id);
            field.is_some_and(|field| {
                let at = field as usize;
                // The `__init__` of a dataclass gives a field its value
                // before it calls `__post_init__`, except for this one.
                let late = declared.defaults.get(at).is_some_and(Option::is_none)
                    && declared
                        .field_options
                        .get(at)
                        .is_some_and(|options| !options.init);
                !classes.is_optional(*class, field) && (!post_init || late)
            })
        })
    }

    /// Checks that `method` may take the place of `overridden`, a method of
    /// a class that the class of `method` descends from, in a call through
    /// a value of that class. A call with an argument for each parameter of
    /// `overridden`, by place, goes through a slot, so the parameters of
    /// both keep their names and kinds, and the slot converts the arguments
    /// and the result of another rep, as a `T` of a generic base. A method may add parameters
    /// with defaults after them, which the slot fills, and a call that
    /// leaves out a default or names an argument binds by the method that
    /// runs, as [`Self::binds_by_method`] says. A method of another kind
    /// than an instance method takes no default.
    fn check_override(&self, method: Method<'a>, overridden: Method<'a>) -> Result<(), Error> {
        // The conversion of a function or of a tuple may add a function.
        let reps = |method: Method| {
            let funcs = self.funcs.borrow();
            let sig = funcs.get(method.func());
            (sig.params.clone(), sig.ret)
        };
        let ((our_reps, our_ret), (their_reps, their_ret)) = (reps(method), reps(overridden));
        let params = |def: &'a ast::StmtFunctionDef| {
            params_of(def)
                .skip(1)
                .map(|param| {
                    (
                        param.name().to_string(),
                        param.kind,
                        param.default().is_some(),
                    )
                })
                .collect::<Vec<_>>()
        };
        let (our_params, their_params) = (params(method.def), params(overridden.def));
        let defaults = |params: &[(String, ParamKind, bool)]| params.iter().any(|param| param.2);
        if method.kind != MethodKind::Instance && (defaults(&our_params) || defaults(&their_params))
        {
            return Err(unsupported(
                method.def,
                "an override of a method with defaults",
            ));
        }
        // The slot converts the arguments and the result, whose types the
        // checker compares.
        let converts = |from: Rep, to: Rep| {
            from == to || self.convert(param(0, from), to, Site::NONE).is_some()
        };
        let (same, added) = our_params.split_at(their_params.len().min(our_params.len()));
        let same = (same.iter().zip(&their_params)).all(
            |((ours, our_kind, _), (theirs, their_kind, _))| {
                ours == theirs && our_kind == their_kind
            },
        );
        let added = (added.iter()).all(|(_, kind, default)| *default && !kind.gathers());
        // The function of a `classmethod` has no parameter for `cls`.
        let skip = usize::from(method.kind.takes_self());
        let count = skip + their_params.len();
        if our_params.len() < their_params.len()
            || !same
            || !added
            || !(our_reps.iter().zip(&their_reps))
                .take(count)
                .skip(skip)
                .all(|(ours, theirs)| converts(*theirs, *ours))
            || !converts(our_ret, their_ret)
        {
            return Err(unsupported(
                method.def,
                "an override with other parameters or result",
            ));
        }
        Ok(())
    }

    /// The value of a `return` of `def` that the checker types as one of
    /// `shapes`, `bool` or `int`, or as a union with one of them, and
    /// `None` when no `return` has one.
    fn returned<'d>(
        &self,
        def: &'d ast::StmtFunctionDef,
        shapes: &[Shape],
    ) -> Option<&'d ast::Expr> {
        let is_one = |shape: &Shape| {
            let shape = match shape {
                Shape::BoolLit(_) => &Shape::Bool,
                Shape::IntLit(_) => &Shape::Int,
                shape => shape,
            };
            shapes.contains(shape)
        };
        return_values(def)
            .into_iter()
            .find(|value| match expr_shape(self.model(), *value) {
                Some(Shape::Union(members)) => members.iter().any(is_one),
                shape => shape.as_ref().is_some_and(is_one),
            })
    }

    /// Refuses a special method of `class` whose parameters and result
    /// differ from the ones that the operator gives and takes. `__eq__`
    /// and `__ne__` take any value, and the methods of an order take one
    /// value, and each of them gives a `bool`. The method of an arithmetic
    /// operator takes one value, and `__neg__`, `__pos__`, `__invert__`,
    /// `__abs__`, `__reversed__`, `__iter__`, `__next__`, `__len__`,
    /// `__bool__`, `__hash__`, `__index__`, `__int__` and `__float__` take
    /// none. `__len__`, `__hash__`, `__index__` and
    /// `__int__` give an `int`, `__float__` a `float` and `__bool__` a
    /// `bool`. `__contains__` takes a value and gives a `bool`, `__getitem__`
    /// takes a key, `__setitem__` takes a key and a value and gives `None`,
    /// and `__delitem__` takes a key and gives `None`. `__format__` takes a
    /// `str` and gives a `str`. `__call__` and `__round__` take any
    /// parameters.
    fn check_special(&self, class: ClassId, method: Method<'a>) -> Result<(), Error> {
        let name = method.def.name.as_str();
        let funcs = self.funcs.borrow();
        let sig = funcs.get(method.func());
        // A default, `*args` or `**kwargs` lets the count of the arguments
        // vary, and an operator gives the same count each time.
        let defaults =
            params_of(method.def).any(|param| param.default().is_some() || param.kind.gathers());
        let unary = match name {
            "__neg__" | "__pos__" | "__invert__" | "__abs__" | "__reversed__" | "__iter__"
            | "__next__" => Some(None),
            "__len__" => Some(Some(Rep::Int)),
            "__bool__" => Some(Some(Rep::Bool)),
            "__hash__" | "__index__" | "__int__" => Some(Some(Rep::Int)),
            "__float__" => Some(Some(Rep::Float)),
            _ => None,
        };
        if let Some(ret) = unary {
            // An `int` of the program is a uniform value, which a call
            // narrows to an `int`.
            let gives = |ret: Rep| {
                let shape = match ret {
                    Rep::Int => Shape::Int,
                    _ => Shape::Float,
                };
                sig.ret == ret
                    || matches!(ret, Rep::Int | Rep::Float)
                        && sig.ret == Rep::Uniform
                        && function_info(self.model(), method.def)
                            .is_some_and(|info| info.ret == shape)
            };
            if defaults || sig.params.len() != 1 || ret.is_some_and(|ret| !gives(ret)) {
                return Err(unsupported(
                    method.def,
                    "a special method of one operand other than (self)",
                ));
            }
            // CPython takes the `int` of a `bool` that `__index__` or
            // `__int__` gives, with a `DeprecationWarning` that the compiler
            // does not write, and raises `TypeError` for an `int` that
            // `__float__` gives.
            let wrong = match name {
                "__index__" | "__int__" => self.returned(method.def, &[Shape::Bool]),
                "__float__" => self.returned(method.def, &[Shape::Bool, Shape::Int]),
                _ => None,
            };
            if let Some(value) = wrong {
                return Err(unsupported(
                    value,
                    &format!("a {name} that gives a value of this type"),
                ));
            }
            return Ok(());
        }
        if name == "__format__" {
            if defaults || sig.params.get(1..) != Some(&[Rep::Str]) || sig.ret != Rep::Str {
                return Err(unsupported(
                    method.def,
                    "a __format__ other than (self, format_spec: str) -> str",
                ));
            }
            return Ok(());
        }
        let other = match name {
            "__call__" | "__round__" | "__enter__" | "__exit__" => return Ok(()),
            "__eq__" | "__ne__" => Some(Rep::Uniform),
            "__lt__" | "__le__" | "__gt__" | "__ge__" => None,
            "__contains__" | "__getitem__" | "__setitem__" | "__delitem__" => {
                let (count, ret) = match name {
                    "__contains__" => (2, Some(Rep::Bool)),
                    "__getitem__" => (2, None),
                    "__delitem__" => (2, Some(Rep::None)),
                    _ => (3, Some(Rep::None)),
                };
                if defaults || sig.params.len() != count || ret.is_some_and(|ret| sig.ret != ret) {
                    return Err(unsupported(
                        method.def,
                        "a method of an item of another form",
                    ));
                }
                return Ok(());
            }
            _ if COMPILED_SPECIAL.contains(&name) => {
                if defaults || sig.params.len() != 2 {
                    return Err(unsupported(
                        method.def,
                        "a method of an operator other than (self, other)",
                    ));
                }
                return Ok(());
            }
            _ => return Ok(()),
        };
        let params = match (&*sig.params, other) {
            ([object, _], None) => *object == Rep::Object(class),
            ([object, param], Some(other)) => *object == Rep::Object(class) && *param == other,
            _ => false,
        };
        // A method that may give `NotImplemented` gives a uniform value,
        // whose other values are its declared `bool`.
        let gives_bool = self.declared_ret(method.func()) == Rep::Bool;
        if defaults || !params || !gives_bool {
            let what = match other {
                Some(_) => "an __eq__ or __ne__ other than (self, other: object) -> bool",
                None => "a method of an order other than (self, other) -> bool",
            };
            return Err(unsupported(method.def, what));
        }
        Ok(())
    }

    /// The kind of `def`, a method, which a decorator `staticmethod`,
    /// `classmethod`, `property` or `setter` gives. A method takes one
    /// decorator at most, besides the markers, and the getter and the
    /// setter of a `property` take the parameters of CPython.
    fn method_kind(&self, def: &ast::StmtFunctionDef) -> Result<MethodKind, Error> {
        let mut decorators = (def.decorator_list.iter())
            .filter(|decorator| !self.is_marker(decorator))
            .map(|decorator| self.decorator_kind(def, &decorator.expression));
        let kind = match (decorators.next(), decorators.next()) {
            (None, _) => MethodKind::Instance,
            (Some(Some(kind)), None) => kind,
            _ => return Err(unsupported(def, "this def")),
        };
        let parameters = &*def.parameters;
        if kind == MethodKind::Property && params_of(def).nth(1).is_some() {
            return Err(unsupported(parameters, "a property with parameters"));
        }
        if kind == MethodKind::Setter
            && (params_of(def).count() != 2
                || params_of(def).any(|param| param.default().is_some()))
        {
            return Err(unsupported(
                parameters,
                "a setter without exactly self and a value",
            ));
        }
        Ok(kind)
    }

    /// Adds `method` to `methods`, the methods of a class before it.
    fn push_method(
        &self,
        methods: &mut Vec<Method<'a>>,
        method: &'a ast::StmtFunctionDef,
    ) -> Result<(), Error> {
        let kind = self.method_kind(method)?;
        let known =
            (methods.iter_mut()).find(|known| known.def.name.as_str() == method.name.as_str());
        // The setter takes the place of the `property` of its getter, the
        // method of the name before it.
        match known {
            None if kind == MethodKind::Setter => {
                return Err(unsupported(method, "a setter without its getter"));
            }
            None => {}
            Some(getter)
                if kind == MethodKind::Setter
                    && getter.kind == MethodKind::Property
                    && getter.setter.is_none() =>
            {
                getter.setter = Some((method, None));
                return Ok(());
            }
            Some(_) => return Err(unsupported(method, "two methods of the same name")),
        }
        if let Some(decorator) = kind.decorator()
            && is_special(&method.name)
        {
            return Err(unsupported(
                method,
                &format!("a special method that is a {decorator}"),
            ));
        }
        methods.push(Method {
            def: method,
            func: None,
            kind,
            setter: None,
            overridden: false,
        });
        Ok(())
    }

    /// The kind that `decorator`, a decorator of `def`, gives the method,
    /// and `None` for a decorator of no kind. The setter of a `property`
    /// reads the getter by the name of `def`.
    pub(super) fn decorator_kind(
        &self,
        def: &ast::StmtFunctionDef,
        decorator: &ast::Expr,
    ) -> Option<MethodKind> {
        if let ast::Expr::Attribute(attr) = decorator
            && let ast::Expr::Name(name) = &*attr.value
        {
            return (name.id == def.name.id && attr.attr.as_str() == "setter")
                .then_some(MethodKind::Setter);
        }
        match self.builtin_name(decorator)?.as_str() {
            "staticmethod" => Some(MethodKind::Static),
            "classmethod" => Some(MethodKind::Class),
            "property" => Some(MethodKind::Property),
            _ => None,
        }
    }

    /// Declares `method`, a method of `class`.
    fn declare_method(&self, method: Method<'a>, class: ClassId) -> Result<FuncId, Error> {
        let def = method.def;
        if matches!(def.name.as_str(), "__index__" | "__float__") {
            self.converts.set(true);
        }
        let (id, params, declared) = self.signature(def, Some((class, method.kind)))?;
        let not_implemented = self.may_not_implement(class, def.name.as_str());
        let ret = if not_implemented {
            Rep::Uniform
        } else {
            declared
        };
        let fills = {
            let mut vars = self.vars.borrow_mut();
            func_params(def, method.kind == MethodKind::Class)
                .zip(&params)
                .map(|(param, rep)| fill(param, *rep, &mut vars))
                .collect()
        };
        let func = self.funcs.borrow_mut().add(
            id,
            Sig {
                cls: (method.kind == MethodKind::Class).then_some(class),
                declared: not_implemented.then_some(declared),
                ..Sig::new(self.context.unit.get(), Some(def), (params, fills, ret))
            },
        );
        Ok(func)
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
        let bindings = self.param_bindings(call, (def, 1), true)?;
        let mut sig = self.funcs.borrow().get(init).clone();
        sig.def = Some(def);
        let (args, order) = self.arguments(call, &sig, Some(&bindings))?;
        Ok(Expr::Call {
            func: init,
            args,
            order,
            rep: Rep::Object(class),
            site: Some(self.site(call.range())),
            check: None,
        })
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

    /// The method `name` of `class` as [`Self::method`] gives it, for a
    /// class of the program, and `None` for a copy of a class of the
    /// prelude.
    pub(super) fn program_method(&self, class: ClassId, name: &str) -> Option<Method<'a>> {
        if self.copy_file(class).is_some() {
            return None;
        }
        self.method(class, name)
    }

    /// The file of the generic class of the prelude that `class` copies,
    /// and `None` for a class of the program.
    pub(super) fn copy_file(&self, class: ClassId) -> Option<File> {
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
    pub(super) fn named_field(&self, class: ClassId, name: &str) -> (u32, Rep) {
        let classes = self.classes.borrow();
        let (field, (_, rep)) = classes
            .get(class)
            .fields
            .iter()
            .enumerate()
            .find(|(_, (field, _))| *field == name)
            .expect("a field of the class");
        (u32::try_from(field).expect("few fields"), *rep)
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
        classes
            .list
            .iter()
            .position(|declared| declared.statement.is_some_and(|own| std::ptr::eq(own, def)))
            .map(ClassId::new)
            .ok_or_else(|| unsupported(def, "a class in an if or a while"))
    }

    /// The code that the `class` statement of `def` runs before it binds
    /// the name. The body of a dataclass evaluates the defaults, in a frame
    /// with the name of the class. The decorator then raises `ValueError`
    /// for the first default that is an object of a dataclass.
    pub(super) fn class_body(&self, def: &'a ast::StmtClassDef) -> Result<Vec<Stmt>, Error> {
        let class = self.class_of(def)?;
        let (kind, fields, defaults, attributes) = {
            let classes = self.classes.borrow();
            let declared = classes.get(class);
            (
                declared.kind,
                declared.fields.clone(),
                declared.defaults.clone(),
                declared.attributes.clone(),
            )
        };
        let mut namespace: Vec<ClassName> = CLASS_NAMESPACE.map(ClassName::unread).into();
        if kind == Kind::Enum {
            namespace.push(ClassName::unread("_generate_next_value_"));
        }
        if def.body.iter().any(ast::Stmt::is_ann_assign_stmt) {
            namespace.push(ClassName::unread("__annotations__"));
        }
        if def.body.first().is_some_and(
            |stmt| matches!(stmt, ast::Stmt::Expr(e) if e.value.is_string_literal_expr()),
        ) {
            namespace.push(ClassName::unread("__doc__"));
        }
        *self.context.scope.borrow_mut() = Some(Scope {
            params: 0,
            doctest: None,
            name: def.name.to_string(),
            ret: Rep::None,
            locals: HashSet::new(),
            order: Vec::new(),
            unbound: HashSet::new(),
            resuming: Vec::new(),
            assigns_self: false,
            handlers: 0,
            expression: false,
            vars: Locals::default(),
            namespace,
            imports: HashMap::new(),
            class: Some(ClassBody {
                id: class,
                start: def.start(),
                names: HashMap::new(),
            }),
            inner: Default::default(),
            captures: Vec::new(),
            comprehension: Comprehension::default(),
            cls: None,
            frame: None,
            not_implemented: false,
            items: None,
            yields: None,
        });
        let body = self.class_statements(def, class, &fields, &defaults, &attributes);
        let scope = self.context.scope.take().expect("the scope of the class");
        let (body, mutable) = body?;
        let mut stmts = Vec::new();
        // The name of a base in the file of `def` always has a value.
        if let [base] = *self.bases(def)
            && let Some(origin) = self.origin(base)
            && (origin.import.is_some() || base.is_attribute_expr())
        {
            let id = (self.class_named(base))
                .ok_or_else(|| unsupported(base, "a base with two `class` statements"))?;
            stmts.extend(self.name_check(Binding::Class(id), base)?);
        }
        stmts = self.base_reads(def, stmts)?;
        if !body.is_empty() {
            let func = self.reserve(Vec::new(), Rep::None);
            // The variables of the body are the hidden ones that hold a
            // value, as for a split of a union by type.
            let code = Func::new(true, 0, scope.vars.vars.list, Rep::None, body);
            self.lowered.borrow_mut().insert(func.index(), code);
            let range = self.statement_range(def);
            let site = match &def.type_params {
                Some(_) => {
                    let name = format!("<generic parameters of {}>", def.name);
                    let Unit { path, lines, .. } = self.context.unit.get();
                    let number = traceback::line(lines, range);
                    let inner = traceback::frame(path, &name, number, lines, range);
                    self.site_with(range, &inner)
                }
                None => self.site(range),
            };
            stmts.push(Stmt::Expr(generated_call(
                func,
                Vec::new(),
                Rep::None,
                site,
            )));
        }
        stmts.extend(mutable);
        if kind == Kind::Enum {
            stmts.extend(self.enum_inits(def, class, self.statement_range(def))?);
        }
        stmts.extend(self.unique_raise(def, class));
        Ok(stmts)
    }

    /// `reads`, the checks of the names of the bases of `def`, and then the
    /// ones of their type arguments.
    pub(super) fn base_reads(
        &self,
        def: &ast::StmtClassDef,
        mut reads: Vec<Stmt>,
    ) -> Result<Vec<Stmt>, Error> {
        for base in def.bases().iter().filter_map(ast::Expr::as_subscript_expr) {
            reads.extend(self.type_reads(&base.slice)?);
        }
        // CPython runs the bases and the body of a class with type parameters
        // in a function of their own.
        if let Some(params) = def.type_params.as_deref()
            && !reads.is_empty()
        {
            return Err(unsupported(
                params,
                "a class with type parameters and a base that may have no value",
            ));
        }
        Ok(reads)
    }

    /// The range of `def` that CPython shows for the statement, from the
    /// keyword on, without the decorator.
    fn statement_range(&self, def: &ast::StmtClassDef) -> TextRange {
        let start = self.source()[..usize::from(def.name.start())]
            .rfind("class")
            .expect("the keyword of a class");
        TextRange::new(
            TextSize::try_from(start).expect("a file shorter than 4 GiB"),
            def.end(),
        )
    }

    /// The code of the body of `def`, the class `class` with `fields`,
    /// `defaults` and `attributes`, in the scope of the body. The body
    /// evaluates the default of each field and the value of each attribute,
    /// and the `def` of each method evaluates the defaults of its
    /// parameters. The second value is the raise of the decorator of a
    /// dataclass for the first default that is an object of a mutable
    /// dataclass.
    fn class_statements(
        &self,
        def: &'a ast::StmtClassDef,
        class: ClassId,
        fields: &[(String, Rep)],
        defaults: &[Option<VarId>],
        attributes: &[Attribute],
    ) -> Result<(Vec<Stmt>, Option<Stmt>), Error> {
        let mut body = Vec::new();
        let mut mutable = None;
        for (i, stmt) in def.body.iter().enumerate() {
            if let ast::Stmt::AnnAssign(node) = stmt
                && self.is_dataclass(class)
            {
                body.extend(self.marker_checks(node)?);
            }
            match stmt {
                ast::Stmt::FunctionDef(method) if self.is_overload(method) => {
                    body.extend(self.overload(method, def.body.get(i + 1))?);
                }
                ast::Stmt::Assign(node)
                    if let [ast::Expr::Name(name)] = &*node.targets
                        && let Some(attribute) = attributes
                            .iter()
                            .find(|attribute| name.id == attribute.name) =>
                {
                    body.push(self.class_default(
                        class,
                        &node.value,
                        &attribute.name,
                        attribute.rep,
                        attribute.var,
                        None,
                    )?);
                }
                // A member of an `Enum` joins the namespace.
                ast::Stmt::Assign(member) if let [ast::Expr::Name(name)] = &*member.targets => {
                    self.add_class_name(ClassName::unread(&name.id));
                }
                ast::Stmt::AnnAssign(node)
                    if let Some(value) = node.value.as_deref()
                        && let Some(attribute) = attributes.iter().find(|attribute| {
                            node.target
                                .as_name_expr()
                                .is_some_and(|name| name.id == attribute.name)
                        }) =>
                {
                    body.push(self.class_default(
                        class,
                        value,
                        &attribute.name,
                        attribute.rep,
                        attribute.var,
                        None,
                    )?);
                }
                // A `ClassVar` without a value gives the class neither a
                // field nor a value, and neither does `KW_ONLY`.
                ast::Stmt::AnnAssign(node)
                    if node.value.is_none()
                        && (self.is_class_var(node) || self.is_kw_only(node))
                        && !(fields.iter()).any(|(name, _)| {
                            node.target
                                .as_name_expr()
                                .is_some_and(|target| target.id == name.as_str())
                        }) => {}
                ast::Stmt::AnnAssign(node)
                    if self.is_dataclass(class) && self.is_init_var(node) =>
                {
                    let target = node.target.as_name_expr().expect("a name").id.as_str();
                    let init_var = (self.classes.borrow().get(class).init_vars.iter())
                        .find(|(name, _, _)| name == target)
                        .cloned();
                    let (name, rep, var) = init_var.expect("an InitVar of the class");
                    if let (Some(value), Some(var)) = (node.value.as_deref(), var) {
                        // The decorator takes any default of an `InitVar`.
                        body.push(self.class_default(class, value, &name, rep, var, None)?);
                    }
                }
                ast::Stmt::AnnAssign(node) => {
                    let target = node.target.as_name_expr().expect("a name").id.as_str();
                    let i = fields
                        .iter()
                        .position(|(name, _)| name == target)
                        .expect("a field of the class");
                    let (name, rep) = fields.get(i).expect("a field of the class");
                    let var = defaults.get(i).expect("a field of the class");
                    let value = if self.is_dataclass(class) {
                        self.field_spec(node)?.0
                    } else {
                        node.value.as_deref()
                    };
                    if let (Some(value), Some(var)) = (value, var) {
                        body.push(self.class_default(
                            class,
                            value,
                            name,
                            *rep,
                            *var,
                            Some(&mut mutable),
                        )?);
                    }
                }
                ast::Stmt::FunctionDef(method) => {
                    let declared = self
                        .method(class, method.name.as_str())
                        .expect("a method of the class");
                    body.extend(self.default_values(method, declared.func())?);
                    let plain = self.classes.borrow().get(class).kind == Kind::Plain;
                    let value = match declared.kind {
                        MethodKind::Static if plain => ClassValue::Static(class),
                        _ => ClassValue::Unread,
                    };
                    self.add_class_name(ClassName {
                        name: method.name.to_string(),
                        value,
                    });
                }
                stmt => body.extend(self.body_statement(class, stmt)?),
            }
        }
        Ok((body, mutable))
    }

    /// The code of `stmt`, a statement of the body of `class` that
    /// [`runs_in_body`] accepts. The names that it gives a value join the
    /// namespace, and the ones that it deletes leave it. A name that has a
    /// value on some paths alone is not read.
    fn body_statement(&self, class: ClassId, stmt: &'a ast::Stmt) -> Result<Vec<Stmt>, Error> {
        let changed: BTreeSet<&str> = (changed_names(stmt).into_iter())
            .map(|name| name.id.as_str())
            .collect();
        let names = |held: HeldNames| -> Vec<ClassName> {
            (changed.iter())
                .map(|&name| ClassName {
                    name: name.to_owned(),
                    value: match (held.get(name), self.body_attribute(class, name)) {
                        (None, _) => ClassValue::Missing,
                        (Some(true), Some((var, rep))) => ClassValue::Attribute(var, rep),
                        _ => ClassValue::Unread,
                    },
                })
                .collect()
        };
        let before: HeldNames = (changed.iter())
            .filter_map(|name| {
                let value = self.body_value(name)?;
                Some((*name, matches!(value, ClassValue::Attribute(..))))
            })
            .collect();
        let mut flow = Flow::default();
        let after = flow.body(std::slice::from_ref(stmt), before);
        let at = (flow.at.into_iter())
            .map(|(start, held)| (start, names(held)))
            .collect();
        if let Some(body) = self
            .context
            .scope
            .borrow_mut()
            .as_mut()
            .and_then(|s| s.class.as_mut())
        {
            body.names = at;
        }
        let lowered = self.body(std::slice::from_ref(stmt))?;
        for name in after.map_or(Vec::new(), names) {
            self.add_class_name(name);
        }
        Ok(lowered)
    }

    /// What `lower` gives for `stmt`, with the names that the namespace of
    /// the class has there when `stmt` is in the body of a class.
    pub(super) fn with_names_at<T>(&self, stmt: &ast::Stmt, lower: impl FnOnce() -> T) -> T {
        let outer = (self.context.scope.borrow_mut().as_mut()).and_then(|scope| {
            let names = scope.class.as_ref()?.names.get(&stmt.start())?;
            let outer = scope.namespace.len();
            scope.namespace.extend(names.iter().cloned());
            Some(outer)
        });
        let lowered = lower();
        if let Some(outer) = outer
            && let Some(scope) = self.context.scope.borrow_mut().as_mut()
        {
            scope.namespace.truncate(outer);
        }
        lowered
    }

    /// The global and the rep of the attribute `name` that the body of
    /// `class` assigns.
    pub(super) fn body_attribute(&self, class: ClassId, name: &str) -> Option<(VarId, Rep)> {
        let classes = self.classes.borrow();
        let mut attributes = classes.get(class).attributes.iter();
        let attribute = attributes.find(|attribute| attribute.name == name)?;
        Some((attribute.var, attribute.rep))
    }

    /// The assignment of `value`, the default of the field `name` of `class`
    /// or the value of its attribute `name`, to `var`, which holds values
    /// of `rep`. For a field, `mutable` gets the raise of the decorator of
    /// a dataclass when the default is the first that is an object without
    /// a hash. An attribute has `None`, since the decorator skips it.
    fn class_default(
        &self,
        class: ClassId,
        value: &ast::Expr,
        name: &str,
        rep: Rep,
        var: VarId,
        mutable: Option<&mut Option<Stmt>>,
    ) -> Result<Stmt, Error> {
        let def = self.classes.borrow().get(class).def();
        let lowered = self.expr(value)?;
        // A `NamedTuple` takes any default.
        let Some(mutable) = mutable.filter(|_| self.dataclass(def).is_some()) else {
            return self.assign_default(class, (value, lowered), name, rep, var);
        };
        let unhashable = match lowered.rep() {
            // CPython raises for the first default without a hash, and
            // the later defaults need no test.
            Rep::Object(class) if mutable.is_none() => {
                // CPython tests the class of the value, and only a call of
                // the class itself fixes that class.
                let exact = value
                    .as_call_expr()
                    .and_then(|call| self.class_named(&*call.func))
                    == Some(class);
                let classes = if exact {
                    vec![class]
                } else {
                    self.descendants(class)
                };
                match classes.iter().filter(|c| self.is_unhashable(**c)).count() {
                    0 => None,
                    1 if classes.len() == 1 => Some(class),
                    _ => {
                        return Err(unsupported(
                            value,
                            "a default that may be an object without a hash",
                        ));
                    }
                }
            }
            Rep::ObjectOrNone(_) | Rep::Uniform
                if self.may_be_unhashable(expr_shape(self.model(), value)) =>
            {
                return Err(unsupported(
                    value,
                    "a default that may be an object without a hash",
                ));
            }
            _ => None,
        };
        if let Some(class) = unhashable {
            let decorator = &self
                .dataclass(def)
                .expect("the decorator of a dataclass")
                .expression;
            let frames = mutable_default_frames(decorator.is_call_expr());
            let site = self.site_with(decorator.range(), &frames);
            // CPython names a class of the program with its module.
            let class_name = match self.copy_file(class) {
                Some(_) => {
                    let load = load_global(var, rep);
                    self.type_name(load, value, site)?
                }
                None => Expr::Str(self.classes.borrow().get(class).full_name()),
            };
            let (before, after) = mutable_default(name);
            let text = Expr::Concat {
                left: Box::new(Expr::Concat {
                    left: Box::new(Expr::Str(before)),
                    right: Box::new(class_name),
                    site,
                }),
                right: Box::new(Expr::Str(after)),
                site,
            };
            *mutable = Some(self.raise_stmt(Class::ValueError, Some(text), site));
        }
        self.assign_default(class, (value, lowered), name, rep, var)
    }

    /// The assignment of `lowered`, the value of `value`, to `var`, which
    /// holds values of `rep` for the name `name` of the body of `class`.
    fn assign_default(
        &self,
        class: ClassId,
        (value, lowered): (&ast::Expr, Expr),
        name: &str,
        rep: Rep,
        var: VarId,
    ) -> Result<Stmt, Error> {
        if let ast::Expr::Name(read) = value
            && self.body_static(&read.id).is_some()
        {
            return Err(unsupported(value, "a staticmethod in an attribute"));
        }
        let lowered = self
            .coerce(lowered, rep)
            .ok_or_else(|| unsupported(value, "a default of this type"))?;
        let lowered = self.not_staticmethod(value, lowered)?;
        // In the body of a dataclass, the name may give the object of
        // `field(...)`, which the compiler does not have.
        let value = match self.classes.borrow().get(class).kind {
            Kind::Plain => ClassValue::Attribute(var, rep),
            _ => ClassValue::Unread,
        };
        self.add_class_name(ClassName {
            name: name.to_owned(),
            value,
        });
        Ok(Stmt::Assign {
            targets: vec![Place::Global(var)],
            value: lowered,
        })
    }

    /// Adds `name` to the namespace of the class whose body the lowering is
    /// in.
    fn add_class_name(&self, name: ClassName) {
        let mut scope = self.context.scope.borrow_mut();
        let scope = scope.as_mut().expect("the scope of the class body");
        scope.namespace.push(name);
    }

    /// Returns `true` if a value of `shape` may be a list or another object
    /// without a hash, `false` otherwise.
    fn may_be_unhashable(&self, shape: Option<Shape>) -> bool {
        let list = match &shape {
            Some(Shape::List(_)) => true,
            Some(Shape::Union(shapes)) => {
                shapes.iter().any(|shape| matches!(shape, Shape::List(_)))
            }
            _ => false,
        };
        list || self
            .classes_in(shape)
            .into_iter()
            .any(|class| self.is_unhashable(class))
    }

    /// The value of `attr`, an attribute of a class, which has to be a
    /// member of an `Enum` or an attribute that the body of the class or of
    /// a base assigns.
    pub(super) fn class_attribute(
        &self,
        attr: &ast::ExprAttribute,
        class: ClassId,
    ) -> Result<Expr, Error> {
        let value = self.class_attribute_value(attr, class)?;
        self.after(Binding::Class(class), &*attr.value, value)
    }

    /// [`Self::class_attribute`] without the test that the name of the
    /// class has a value.
    pub(super) fn class_attribute_value(
        &self,
        attr: &ast::ExprAttribute,
        class: ClassId,
    ) -> Result<Expr, Error> {
        let member = self
            .classes
            .borrow()
            .get(class)
            .members
            .iter()
            .position(|member| member.is_named(&attr.attr));
        let value = match member {
            Some(member) => Expr::member(class, member),
            None => {
                let inherited = (self.classes.borrow())
                    .inherited(class, attr.attr.as_str())
                    .ok_or_else(|| match self.method(class, &attr.attr) {
                        Some(method)
                            if matches!(method.kind, MethodKind::Static | MethodKind::Class) =>
                        {
                            unsupported(attr, "a method of this kind as a value")
                        }
                        _ => unsupported(attr, "this attribute of a class"),
                    })?;
                let value = if inherited.complete {
                    inherited.load()
                } else {
                    let result = self.hidden_var(inherited.rep);
                    let site = self.site(attr.range());
                    let class_name = self.classes.borrow().get(class).name().to_owned();
                    let stmts = inherited.select(
                        |value| {
                            Ok::<_, Error>(vec![Stmt::Assign {
                                targets: vec![result],
                                value,
                            }])
                        },
                        || {
                            let name = self.attr_name(attr);
                            Ok(self.raise_hinted(
                                self.exception_class(Class::AttributeError),
                                Expr::Str(format!(
                                    "type object '{class_name}' has no attribute '{name}'"
                                )),
                                self.class_hint(class, name),
                                site,
                            ))
                        },
                    )?;
                    Expr::block(stmts, read((result, inherited.rep)))
                };
                // Any function may assign the attribute between the test of
                // the value and the read.
                self.narrowed_place(attr, value, "the attribute", attr.range())?
            }
        };
        Ok(value)
    }

    /// The assignment of `value` to `attr`, an attribute that the body of
    /// `class` assigns. The class has to have a value once `value` runs.
    pub(super) fn assign_class_attribute(
        &self,
        attr: &ast::ExprAttribute,
        class: ClassId,
        value: Expr,
    ) -> Result<Stmt, Error> {
        let (var, rep) = self.own_attribute(attr, class)?;
        let value = self.not_staticmethod(attr, self.coerced(attr, value, rep)?)?;
        let checks = self.name_check(Binding::Class(class), &*attr.value)?;
        let value = if checks.is_empty() {
            value
        } else {
            // CPython reads the class after the value.
            let mut stmts = Vec::new();
            let held = self.hold(&mut stmts, value);
            stmts.extend(checks);
            Expr::block(stmts, read(held))
        };
        Ok(Stmt::Assign {
            targets: vec![Place::Global(var)],
            value,
        })
    }

    /// The global and the rep of `attr`, an attribute of `class`
    /// itself. An assignment that the scan of the module missed, as in a
    /// doctest, to an attribute that only a base assigns has no attribute of
    /// the class to go to.
    pub(super) fn own_attribute(
        &self,
        attr: &ast::ExprAttribute,
        class: ClassId,
    ) -> Result<(VarId, Rep), Error> {
        let classes = self.classes.borrow();
        let own = classes
            .get(class)
            .attributes
            .iter()
            .find(|attribute| attribute.name == attr.attr.as_str());
        match own {
            Some(attribute) => Ok((attribute.var, attribute.rep)),
            None if classes.inherited(class, attr.attr.as_str()).is_some() => Err(unsupported(
                attr,
                "an assignment to an attribute of a base of the class",
            )),
            None => Err(unsupported(attr, "this target")),
        }
    }

    /// `expr`, the read of `attr`, an attribute of an object of `class`,
    /// which `object` gives, as [`Self::narrowed_field`] says. A `property`
    /// calls its getter.
    pub(super) fn object_attribute(
        &self,
        expr: &ast::Expr,
        attr: &ast::ExprAttribute,
        object: Expr,
        class: ClassId,
    ) -> Result<Expr, Error> {
        let (value, noun) = match self.method(class, &attr.attr) {
            Some(method) if method.kind == MethodKind::Property => {
                (self.getter_call(attr, object, class, method), "property")
            }
            Some(method) => return self.bound_method(attr, object, class, method),
            None => (self.stored_attribute(attr, object, class)?, "field"),
        };
        self.narrowed_field(expr, attr, noun, value)
    }

    /// The value of `attr`, an attribute of an object of `class` other
    /// than a `property`, which `object` gives. A member of an `Enum` has
    /// `name` and `value`, and an object of a dataclass has its fields. A
    /// field without a value, or an object without the field, gives the
    /// attribute of the class of the object.
    pub(super) fn stored_attribute(
        &self,
        attr: &ast::ExprAttribute,
        object: Expr,
        class: ClassId,
    ) -> Result<Expr, Error> {
        let name = attr.attr.as_str();
        let (own, rep) = match self.field_of(attr, class) {
            Ok((field, rep)) => (Some(field), rep),
            Err(error) => match self.classes.borrow().inherited(class, name) {
                Some(inherited) => (None, inherited.rep),
                None => return Err(error),
            },
        };
        let text = format!(
            "'NoneType' object has no attribute '{}'",
            self.attr_name(attr)
        );
        let object = self.not_none(object, text, attr);
        if let Some(field) = own
            && !self.classes.borrow().is_optional(class, field)
        {
            return Ok(Expr::Field {
                object: Box::new(object),
                class,
                field,
                rep,
            });
        }
        let mut arms = self.attribute_arms(class, name);
        if own.is_some() {
            // The test of the field comes before the switch.
            for arm in &mut arms {
                arm.field = None;
            }
        }
        // Each object gives the same value when no object holds the
        // attribute and no subclass assigns it again. The one arm left then
        // runs for an object of any of the classes.
        let one = matches!(arms.as_slice(), [first, rest @ ..]
            if first.field.is_none()
                && (rest.iter()).all(|arm| arm.field.is_none() && arm.attribute == first.attribute));
        if one {
            arms.truncate(1);
        }
        let mut stmts = Vec::new();
        let held = self.hold(&mut stmts, object);
        let result = self.hidden_var(rep);
        let assign = |value: Expr| -> Result<Vec<Stmt>, Error> {
            Ok(vec![Stmt::Assign {
                targets: vec![result],
                value: self.coerced(attr, value, rep)?,
            }])
        };
        let shared = |value: Expr| -> Result<Vec<Stmt>, Error> {
            let mut stmts = assign(value)?;
            stmts.extend(self.check_not_function(attr, (result, rep))?);
            Ok(stmts)
        };
        let mut switch = try_switch(
            || read(held),
            arms.into_iter().map(|arm| (arm.class, arm)),
            |Found {
                 class: object,
                 field,
                 attribute,
             },
             _| {
                let missing = || {
                    let hint = self.object_hint(attr, held, class)?;
                    self.no_attribute(attr, held, (!one).then_some(object), hint)
                };
                let fallback = || match &attribute {
                    Some(inherited) => inherited.select(shared, missing),
                    None => missing(),
                };
                let Some(field) = field else {
                    return fallback();
                };
                let exact = || Expr::AsExact {
                    value: Box::new(read(held)),
                    class: object,
                };
                let value = self.field_at(exact(), object, field as usize);
                if !self.classes.borrow().is_optional(object, field) {
                    return assign(value);
                }
                Ok(vec![if_has_value(
                    exact(),
                    (object, field),
                    assign(value)?,
                    fallback()?,
                )])
            },
        )?;
        if let Stmt::Switch { complete, .. } = &mut switch {
            *complete = true;
        }
        match own {
            Some(field) => stmts.push(if_has_value(
                read(held),
                (class, field),
                assign(self.field_at(read(held), class, field as usize))?,
                vec![switch],
            )),
            None => stmts.push(switch),
        }
        Ok(Expr::Block {
            stmts,
            value: Box::new(read((result, rep))),
        })
    }

    /// The statement that stops the program when `held`, the value that
    /// the class of an object gives `attr`, is a function, which CPython
    /// binds to the object. A bound method stays as it is in CPython. The
    /// lowering refuses `attr` when its type is a function.
    fn check_not_function(
        &self,
        attr: &ast::ExprAttribute,
        held: (Place, Rep),
    ) -> Result<Option<Stmt>, Error> {
        let what = "a function in an attribute of the class, read through an object";
        if let Rep::Func(_) = held.1 {
            return Err(unsupported(attr, what));
        }
        if held.1 != Rep::Uniform
            || expr_shape(self.model(), attr).is_some_and(|shape| !self.takes_function(&shape))
        {
            return Ok(None);
        }
        let func = self.is_function();
        Ok(Some(Stmt::If {
            cond: generated_call(func, vec![read(held)], Rep::Bool, Site::NONE),
            then: vec![self.raise_stmt(
                Class::Limit,
                Some(Expr::Str(what.to_owned())),
                self.site(attr.range()),
            )],
            else_: Vec::new(),
        }))
    }

    /// The read of `attr`, the `property` of `method`, on `object`, an
    /// object of `class`. The read calls the getter of the exact class of
    /// the object.
    fn getter_call(
        &self,
        attr: &ast::ExprAttribute,
        object: Expr,
        class: ClassId,
        method: Method<'a>,
    ) -> Expr {
        let text = format!(
            "'NoneType' object has no attribute '{}'",
            self.attr_name(attr)
        );
        let object = self.not_none(object, text, attr);
        self.direct_call(self.method_slot(class, method), vec![object], attr)
    }

    /// The call of `func` with `args`, in their order, at `node`.
    fn direct_call(&self, func: FuncId, args: Vec<Expr>, node: &impl Ranged) -> Expr {
        Expr::Call {
            func,
            args,
            order: None,
            rep: self.funcs.borrow().get(func).ret,
            site: self.call_site(func, node),
            check: None,
        }
    }

    /// `value` as a value of `rep`, the rep of the attribute `attr`.
    pub(super) fn coerced(
        &self,
        attr: &ast::ExprAttribute,
        value: Expr,
        rep: Rep,
    ) -> Result<Expr, Error> {
        self.coerce(value, rep)
            .ok_or_else(|| unsupported(attr, "an attribute with values of two types"))
    }

    /// What each class that is `class` or descends from it has with the
    /// name `name`.
    fn attribute_arms(&self, class: ClassId, name: &str) -> Vec<Found> {
        let descendants = self.classes.borrow().descendants(class);
        (descendants.into_iter())
            .map(|object| Found {
                class: object,
                field: self.classes.borrow().field_index(object, name),
                attribute: self.classes.borrow().inherited(object, name),
            })
            .collect()
    }

    /// The statement that runs `then` when the field `attr` of the object
    /// in `held`, the field at `field` of `class`, has a value, and raises
    /// `AttributeError` otherwise.
    fn with_value(
        &self,
        attr: &ast::ExprAttribute,
        held: (Place, Rep),
        class: ClassId,
        field: u32,
        then: Vec<Stmt>,
    ) -> Result<Stmt, Error> {
        Ok(if_has_value(
            read(held),
            (class, field),
            then,
            self.no_attribute(attr, held, None, None)?,
        ))
    }

    /// The `AttributeError` of CPython for the attribute `attr` of the
    /// object in `held`, which has no attribute of the name. The object is
    /// of exactly the class of `exact`, when the caller knows it. The
    /// traceback adds `hint` to the text.
    fn no_attribute(
        &self,
        attr: &ast::ExprAttribute,
        held: (Place, Rep),
        exact: Option<ClassId>,
        hint: Option<Expr>,
    ) -> Result<Vec<Stmt>, Error> {
        let site = self.site(attr.range());
        let type_name = match exact {
            Some(class) => self.type_name_of(
                class,
                Expr::AsExact {
                    value: Box::new(read(held)),
                    class,
                },
            ),
            None => self.type_name(read(held), &attr.value, site)?,
        };
        let text = Expr::Concat {
            left: Box::new(Expr::Concat {
                left: Box::new(Expr::Str("'".to_owned())),
                right: Box::new(type_name),
                site,
            }),
            right: Box::new(Expr::Str(format!(
                "' object has no attribute '{}'",
                self.attr_name(attr)
            ))),
            site,
        };
        let error = self.exception_class(Class::AttributeError);
        Ok(self.raise_hinted(error, text, hint, site))
    }

    /// The `del` of `attr`, a field of an object of a class of
    /// [`Kind::Plain`] that may have no value. The `AttributeError` of
    /// CPython for a field without a value suggests no name here.
    pub(super) fn delete_field(&self, attr: &ast::ExprAttribute) -> Result<Stmt, Error> {
        let class = match self.rep_of(expr_shape(self.model(), &*attr.value)) {
            Some(Rep::Object(class)) => class,
            _ => return Err(unsupported(attr, "a del of this target")),
        };
        // A field that the scan of the `del`s missed, as in a doctest, has
        // no way to show that it has no value.
        if !self.classes.borrow().deletable(class, attr.attr.as_str()) {
            return Err(unsupported(attr, "a del of this target"));
        }
        let (field, _) = self.field_of(attr, class)?;
        if !self.classes.borrow().is_optional(class, field) {
            return Err(unsupported(attr, "a del of this target"));
        }
        let mut stmts = Vec::new();
        let text = format!(
            "'NoneType' object has no attribute '{}' and no __dict__ for setting new attributes",
            self.attr_name(attr)
        );
        let object = self.not_none(self.expr(&attr.value)?, text, attr);
        let held = self.hold(&mut stmts, object);
        let clear = Stmt::ClearField {
            object: read(held),
            class,
            field,
        };
        stmts.push(self.with_value(attr, held, class, field, vec![clear])?);
        Ok(Stmt::Expr(Expr::Block {
            stmts,
            value: Box::new(Expr::None),
        }))
    }

    /// `object`, which raises `AttributeError` with `text` at the site of
    /// `attr` when it is `None`. A member of an `Enum` is never `None`, and
    /// neither is the `self` of a method of the prelude.
    pub(super) fn not_none(&self, object: Expr, text: String, attr: &ast::ExprAttribute) -> Expr {
        let own = || (attr.value.as_name_expr()).is_some_and(|name| name.id == "self");
        if matches!(object, Expr::Member { .. }) || self.in_prelude() && own() {
            return object;
        }
        Expr::NotNone {
            value: Box::new(or_null(object)),
            text,
            site: self.site(attr.range()),
        }
    }

    /// The assignment of `value` to `attr`, a field of an object of a
    /// dataclass.
    pub(super) fn assign_field(
        &self,
        attr: &ast::ExprAttribute,
        value: Expr,
    ) -> Result<Stmt, Error> {
        if let Some(class) = self.class_named(&*attr.value) {
            return self.assign_class_attribute(attr, class, value);
        }
        if let Some(types) = self.attribute_union(&attr.value, &attr.attr) {
            return self.assign_union_field(attr, value, types);
        }
        if let Some(link) = self.link_of(&attr.value, &attr.attr) {
            return self.assign_link(attr, link, value);
        }
        if let Some(class) = self.property_class(attr) {
            // The value runs before the object, as in CPython.
            let mut stmts = Vec::new();
            let held = self.hold_value(&mut stmts, value);
            let object = self.expr(&attr.value)?;
            stmts.push(Stmt::Expr(self.setter_call(
                attr,
                object,
                class,
                read_held(held),
            )?));
            return Ok(Stmt::Expr(Expr::block(stmts, Expr::None)));
        }
        let target = self.updated_field(attr)?;
        self.set_field(attr, target, value)
    }

    /// The class of the object of `attr` when `attr` is a `property` of
    /// an object of the class, and `None` otherwise.
    pub(super) fn property_class(&self, attr: &ast::ExprAttribute) -> Option<ClassId> {
        let Some(Rep::Object(class)) = self.rep_of(expr_shape(self.model(), &*attr.value)) else {
            return None;
        };
        (self.classes.borrow().is_property(class, &attr.attr)).then_some(class)
    }

    /// `a`, the augmented assignment of `attr`, a `property` of an object
    /// of `class`. The object runs once, then the getter, the value, the
    /// operator and the setter, as in CPython.
    pub(super) fn augmented_property(
        &self,
        a: &ast::StmtAugAssign,
        attr: &ast::ExprAttribute,
        class: ClassId,
    ) -> Result<Stmt, Error> {
        let mut stmts = Vec::new();
        let text = format!(
            "'NoneType' object has no attribute '{}'",
            self.attr_name(attr)
        );
        let object = self.not_none(self.expr(&attr.value)?, text, attr);
        let object = self.hold(&mut stmts, object);
        let left = self.object_attribute(&a.target, attr, read(object), class)?;
        let right = self.expr(&a.value)?;
        let value = self.augmented(a, a.op, (left, &a.target), (right, &a.value))?;
        stmts.push(Stmt::Expr(self.setter_call(
            attr,
            read(object),
            class,
            value,
        )?));
        Ok(Stmt::Expr(Expr::block(stmts, Expr::None)))
    }

    /// The call of the setter of `attr`, a `property` of `object`, an
    /// object of `class`, with `value`. The call runs the setter of the
    /// exact class of the object.
    fn setter_call(
        &self,
        attr: &ast::ExprAttribute,
        object: Expr,
        class: ClassId,
        value: Expr,
    ) -> Result<Expr, Error> {
        let name = attr.attr.as_str();
        let setter = (self.classes.borrow().setter(class, name))
            .ok_or_else(|| unsupported(attr, "an assignment to a property without a setter"))?;
        let rep = *(self.funcs.borrow().get(setter.func()).params.get(1))
            .expect("a setter takes a value");
        let value = self.coerced(attr, value, rep)?;
        let text = format!(
            "'NoneType' object has no attribute '{}' and no __dict__ for setting new attributes",
            self.attr_name(attr)
        );
        let params = vec![Rep::Object(class), rep];
        let func = self.slot(
            class,
            Key::Setter(name.to_owned()),
            params,
            Rep::None,
            Vec::new(),
        );
        Ok(self.direct_call(func, vec![self.not_none(object, text, attr), value], attr))
    }

    /// The function that an assignment to the `property` `name` of an
    /// object of exactly `class` calls when its getter has no setter. It
    /// takes a value of `rep` and raises the `AttributeError` of CPython.
    fn no_setter(&self, class: ClassId, name: &str, rep: Rep) -> FuncId {
        let key = (class, name.to_owned(), rep);
        if let Some(&func) = self.classes.borrow().no_setters.get(&key) {
            return func;
        }
        let text = format!(
            "property '{name}' of '{}' object has no setter",
            self.classes.borrow().get(class).name()
        );
        let func = self.generated(
            vec![Rep::Object(class), rep],
            Rep::None,
            vec![self.raise_stmt(Class::AttributeError, Some(Expr::Str(text)), Site::NONE)],
        );
        self.classes.borrow_mut().no_setters.insert(key, func);
        func
    }

    /// The assignment of `value` to the field `attr` of `object`, the field
    /// at `field` of an object of `class`, of `rep`.
    fn set_field(
        &self,
        attr: &ast::ExprAttribute,
        (object, class, field, rep): (Expr, ClassId, u32, Rep),
        value: Expr,
    ) -> Result<Stmt, Error> {
        self.assigned_field(class, &attr.attr);
        let value = self
            .coerce(value, rep)
            .ok_or_else(|| unsupported(attr, "a field with values of two types"))?;
        let text = format!(
            "'NoneType' object has no attribute '{}' and no __dict__ for setting new attributes",
            self.attr_name(attr)
        );
        Ok(Stmt::SetField {
            object: self.not_none(object, text, attr),
            class,
            field,
            value,
        })
    }

    /// The assignment of `value` to the field `attr` of a uniform value of
    /// one of `types`, which sets the field of the class of the value. The
    /// value runs before the object, as in CPython.
    fn assign_union_field(
        &self,
        attr: &ast::ExprAttribute,
        value: Expr,
        types: Vec<Shape>,
    ) -> Result<Stmt, Error> {
        let reps = self.assigned_reps(attr, types)?;
        let mut stmts = Vec::new();
        let held = self.hold_value(&mut stmts, value);
        let object = self.uniform(self.expr(&attr.value)?);
        stmts.push(Stmt::Expr(self.set_union_field(attr, object, reps, held)?));
        Ok(Stmt::Expr(Expr::Block {
            stmts,
            value: Box::new(Expr::None),
        }))
    }

    /// `a`, the augmented assignment of the field `attr` of a uniform value
    /// of one of `types`. The object runs once, then the read of the field,
    /// the value, the operator and the store, as in CPython.
    pub(super) fn augmented_union_field(
        &self,
        a: &ast::StmtAugAssign,
        attr: &ast::ExprAttribute,
        types: Vec<Shape>,
    ) -> Result<Stmt, Error> {
        let reps = self.assigned_reps(attr, types)?;
        let mut stmts = Vec::new();
        let object = self.uniform(self.expr(&attr.value)?);
        let object = self.hold(&mut stmts, object);
        let left = self.union_field(&a.target, attr, read(object), reps.clone())?;
        let right = self.expr(&a.value)?;
        let value = self.augmented(a, a.op, (left, &a.target), (right, &a.value))?;
        let held = self.hold_value(&mut stmts, value);
        stmts.push(Stmt::Expr(self.set_union_field(
            attr,
            read(object),
            reps,
            held,
        )?));
        Ok(Stmt::Expr(Expr::Block {
            stmts,
            value: Box::new(Expr::None),
        }))
    }

    /// The rep of each class of `types`, the types of a union, whose field
    /// `attr` a statement assigns.
    pub(super) fn assigned_reps(
        &self,
        attr: &ast::ExprAttribute,
        types: Vec<Shape>,
    ) -> Result<Vec<Rep>, Error> {
        self.member_reps(types)
            .filter(|reps| {
                let classes = self.classes.borrow();
                reps.iter().all(|rep| {
                    rep.class().is_some_and(|class| {
                        let declared = classes.get(class);
                        (declared.kind.is_assignable() || declared.has_init_fields())
                            && !self.is_class_object(class)
                    })
                })
            })
            .ok_or_else(|| unsupported(attr, "this target"))
    }

    /// The assignment of the value of `held` to the field `attr` of
    /// `object`, a uniform value whose class has one of `reps`.
    pub(super) fn set_union_field(
        &self,
        attr: &ast::ExprAttribute,
        object: Expr,
        reps: Vec<Rep>,
        held: Held,
    ) -> Result<Expr, Error> {
        self.by_reps(self.site(attr.range()), [(object, reps)], &|[object]| {
            let class = object.rep().class().expect("an object");
            let (field, rep) = self.field_of(attr, class)?;
            let set = self.set_field(attr, (object, class, field, rep), read_held(held))?;
            Ok(Expr::Block {
                stmts: vec![set],
                value: Box::new(Expr::None),
            })
        })
    }

    /// The object of `attr`, a field that a statement assigns, together
    /// with the class of the object, the index of the field and its rep.
    pub(super) fn updated_field(
        &self,
        attr: &ast::ExprAttribute,
    ) -> Result<(Expr, ClassId, u32, Rep), Error> {
        // The checker rejects an assignment to a field of a frozen
        // dataclass, whose fields the struct keeps immutable. The object of
        // a class is a global that no assignment changes.
        let class = match self.rep_of(expr_shape(self.model(), &*attr.value)) {
            Some(Rep::Object(class)) if self.is_class_object(class) => {
                return Err(unsupported(attr, "this target"));
            }
            Some(Rep::Object(class)) if self.classes.borrow().get(class).kind.is_assignable() => {
                class
            }
            // A member of an `Enum` with `__init__` takes an assignment to
            // a field after the name and the value.
            Some(Rep::Object(class))
                if self.classes.borrow().get(class).has_init_fields()
                    && !matches!(attr.attr.as_str(), "name" | "value") =>
            {
                class
            }
            _ => return Err(unsupported(attr, "this target")),
        };
        let object = or_null(self.expr(&attr.value)?);
        let (field, rep) = self.field_of(attr, class)?;
        Ok((object, class, field, rep))
    }

    /// The index and the rep of the field of `class` that `attr` names.
    fn field_of(&self, attr: &ast::ExprAttribute, class: ClassId) -> Result<(u32, Rep), Error> {
        let classes = self.classes.borrow();
        let declared = classes.get(class);
        // The fields of a copy are the data of a builtin of CPython, which
        // only the code of the prelude reads, but for a property of the
        // builtin with the name of a field, as `start` of a `range`. The
        // checker gives a method of the builtin, as `keys` of a `dict`, a
        // type of its own.
        let property = matches!(
            expr_shape(self.model(), attr),
            Some(shape) if !matches!(shape, Shape::BoundMethod(..) | Shape::Function(_))
        );
        if declared.copy.is_some() && !self.in_prelude() && !property {
            return Err(unsupported(attr, "this attribute of an object"));
        }
        let field = (classes.field_index(class, attr.attr.as_str()))
            .ok_or_else(|| unsupported(attr, "this attribute of an object"))?;
        let (_, rep) = (declared
            .fields
            .get(usize::try_from(field).expect("a field")))
        .expect("a field of the class");
        Ok((field, *rep))
    }

    /// The function that gives the `repr` of a value of `class` when
    /// `repr` is `true`, and the one that gives the `str` otherwise. An
    /// object of a subclass may have its own.
    pub(super) fn class_conversion(&self, class: ClassId, repr: bool) -> FuncId {
        let key = if repr { Key::Repr } else { Key::Str };
        self.slot(class, key, vec![Rep::Object(class)], Rep::Str, Vec::new())
    }

    /// The function that gives the truth of a value of `class`. An object
    /// of a subclass may have its own.
    pub(super) fn class_truth(&self, class: ClassId) -> FuncId {
        self.slot(
            class,
            Key::Truth,
            vec![Rep::Object(class)],
            Rep::Bool,
            Vec::new(),
        )
    }

    /// The function that gives the `hash` of a value of `class`. An object
    /// of a subclass may have its own.
    pub(super) fn class_hash(&self, class: ClassId) -> FuncId {
        self.slot(
            class,
            Key::Hash,
            vec![Rep::Object(class)],
            Rep::I64,
            Vec::new(),
        )
    }

    /// The function that gives the `format` of a value of `class` with a
    /// format, a `str`. An object of a subclass may have its own.
    pub(super) fn class_format(&self, class: ClassId) -> FuncId {
        self.slot(
            class,
            Key::Format,
            vec![Rep::Object(class), Rep::Str],
            Rep::Str,
            Vec::new(),
        )
    }

    /// The function that a call of `key` through a value of `class` calls,
    /// with a parameter of each rep of `params`, the first an object of
    /// `class`, the global of each default in `defaults`, and a result of
    /// `ret`. The first call reserves it.
    pub(super) fn slot(
        &self,
        class: ClassId,
        key: Key,
        params: Vec<Rep>,
        ret: Rep,
        fills: Vec<Fill>,
    ) -> FuncId {
        if let Some(&slot) = self.classes.borrow().slot_ids.get(&(class, key.clone())) {
            return self.classes.borrow().slots.get(slot).expect("a slot").func;
        }
        let fills = if fills.is_empty() {
            params.iter().map(|_| Fill::Required).collect()
        } else {
            fills
        };
        let func = self.reserve_with(params, ret, fills, true);
        let mut classes = self.classes.borrow_mut();
        let slot = classes.slots.len();
        classes.slot_ids.insert((class, key.clone()), slot);
        classes.slots.push(Slot {
            class,
            key,
            func,
            made: None,
        });
        func
    }

    /// Defines the function of each slot whose classes changed, with the
    /// function that each class that the program makes has for the call,
    /// and returns `true` if a slot changed, `false` otherwise. A slot
    /// without a class gives code that never runs, a slot of one function
    /// calls it in its place, and a slot of more functions tests the exact
    /// class of the object. The code of a function that a slot calls may
    /// make an object of a class that the slots did not see, and then the
    /// slots of its ancestors change again.
    pub(super) fn resolve_slots(&self) -> Result<bool, Error> {
        let mut changed = false;
        let mut index = 0;
        loop {
            let Some(class) = (self.classes.borrow().slots.get(index)).map(|slot| slot.class)
            else {
                break;
            };
            let made: Vec<ClassId> = (self.made_classes().into_iter())
                .filter(|&exact| self.descends(exact, class))
                .collect();
            let next = (self.classes.borrow_mut().slots.get_mut(index)).and_then(|slot| {
                (slot.made.as_ref() != Some(&made)).then(|| {
                    slot.made = Some(made.clone());
                    (slot.key.clone(), slot.func)
                })
            });
            index += 1;
            let Some((key, func)) = next else {
                continue;
            };
            changed = true;
            let sig = self.funcs.borrow().get(func).clone();
            let arms = made
                .into_iter()
                .map(|exact| {
                    let method = |name: &str| {
                        self.method(exact, name)
                            .expect("a method of a class that descends from the class of the call")
                    };
                    let body = match &key {
                        Key::Method(name) => {
                            let method = method(name);
                            match method.kind {
                                MethodKind::Class => self.bound_class_method(exact, method.func()),
                                _ => method.func(),
                            }
                        }
                        Key::Binder(name) => self.binder(method(name).func(), true),
                        Key::Name(name) => self.name_of(method(name).func()),
                        Key::ClassMethod(func) => self.bound_class_method(exact, *func),
                        Key::Setter(name) => {
                            let setter = self.classes.borrow().setter(exact, name);
                            match setter {
                                Some(setter) => setter.func(),
                                None => {
                                    let rep = sig.params.get(1).expect("a setter takes a value");
                                    self.no_setter(exact, name, *rep)
                                }
                            }
                        }
                        Key::Str => self.exact_str(exact)?,
                        Key::Repr => self.exact_repr(exact)?,
                        Key::Truth => self.exact_truth(exact)?,
                        Key::Hash => self.exact_hash(exact)?,
                        Key::Format => self.exact_format(exact)?,
                    };
                    Ok((exact, body))
                })
                .collect::<Result<Vec<_>, Error>>()?;
            let Some(&(_, first)) = arms.first() else {
                self.define(func, false, vec![Stmt::Unreachable]);
                continue;
            };
            let receiver = self.receiver(first);
            // An override that adds parameters takes more than the slot.
            let fits = self.funcs.borrow().get(first).params.len() == sig.params.len();
            if arms.iter().all(|(_, body)| *body == first) && self.descends(class, receiver) && fits
            {
                self.alias(func, first);
            } else {
                let body = self.dispatch_body(class, arms, &sig.params, sig.ret)?;
                self.define(func, false, body);
            }
        }
        Ok(changed)
    }

    /// The rep of the first parameter of `func`, a method.
    pub(super) fn self_rep(&self, func: FuncId) -> Rep {
        *self
            .funcs
            .borrow()
            .get(func)
            .params
            .first()
            .expect("a method has self")
    }

    /// The class of the first parameter of `func`, a method.
    pub(super) fn receiver(&self, func: FuncId) -> ClassId {
        self.self_rep(func).class().expect("self is an object")
    }

    /// The code of a function with `params`, the first an object of
    /// `class`, that calls the function beside the exact class of the
    /// object in `arms`, which has a class for each class that is `class`
    /// or descends from it. The function that serves `class` takes any
    /// object without a cast, and serves the classes that the tests leave
    /// out. When no function serves `class`, the switch is complete.
    fn dispatch_body(
        &self,
        class: ClassId,
        mut arms: Vec<(ClassId, FuncId)>,
        params: &[Rep],
        ret: Rep,
    ) -> Result<Vec<Stmt>, Error> {
        // A method of a class of the prelude whose base is a generic class
        // with a type for its type variable, as `Enumerate[T]` is
        // `Iter[tuple[int, T]]`, takes and gives values of other reps than
        // the method of the base.
        let call = |func: FuncId, object: Expr| {
            let (own, own_ret, fills) = {
                let funcs = self.funcs.borrow();
                let sig = funcs.get(func);
                (sig.params.clone(), sig.ret, sig.fills.clone())
            };
            // A value of `float` may be an `int`, so a uniform value does
            // not convert to a parameter or a result of `float`.
            let unsupported = || unsupported(&TextRange::default(), "a method of this type");
            // An override takes the default of each parameter that it adds.
            let added =
                (own.iter().zip(&fills).skip(params.len())).map(|(rep, fill)| fill.load(*rep));
            let args = std::iter::once(Some(widen(object, self.self_rep(func))))
                .chain(
                    (params.iter().zip(&own).enumerate().skip(1))
                        .map(|(i, (rep, own))| self.convert(param(i, *rep), *own, Site::NONE)),
                )
                .chain(added)
                .collect::<Option<_>>()
                .ok_or_else(unsupported)?;
            let value = self
                .convert(
                    generated_call(func, args, own_ret, Site::NONE),
                    ret,
                    Site::NONE,
                )
                .ok_or_else(unsupported)?;
            Ok(return_body(value, ret))
        };
        let default = (arms.iter())
            .map(|(_, func)| *func)
            .find(|func| self.descends(class, self.receiver(*func)));
        if let Some(default) = default {
            arms.retain(|(_, func)| *func != default);
        }
        let mut body = vec![try_switch(|| own(class), arms, call)?];
        match default {
            Some(default) => body.extend(call(default, own(class))?),
            None => {
                if let Some(Stmt::Switch { complete, .. }) = body.first_mut() {
                    *complete = true;
                }
            }
        }
        Ok(body)
    }

    /// The function that gives the `str` of an object of exactly `class`,
    /// which a member of an `Enum` writes as `Cor.VERDE`. The `str` of an
    /// object of a dataclass is its `repr`, and so is the one of an object
    /// of a class without `__str__`. The class `Enum` has its own.
    fn exact_str(&self, class: ClassId) -> Result<FuncId, Error> {
        if let Some(func) = self.conversion(class, "__str__")? {
            return Ok(func);
        }
        let (name, kind, own_str, global_enum) = {
            let classes = self.classes.borrow();
            let declared = classes.get(class);
            let name = declared.name().to_owned();
            (name, declared.kind, declared.own_str, declared.global_enum)
        };
        if kind != Kind::Enum || global_enum {
            return self.exact_repr(class);
        }
        if let Some(func) = own_str {
            return Ok(func);
        }
        // The `str` of a member of an `IntEnum` is the one of its value.
        let text = if self.is_int_enum(class) {
            Expr::StrOf {
                operand: Box::new(self.own_field(class, VALUE)),
                site: Site::NONE,
            }
        } else {
            let named = |member: Expr| Expr::Concat {
                left: Box::new(Expr::Str(format!("{name}."))),
                right: Box::new(member),
                site: Site::NONE,
            };
            let value = self.repr_at(self.own_field(class, VALUE), Site::NONE)?;
            self.by_name(class, named, || Expr::Join {
                parts: vec![
                    Expr::Str(format!("{name}(")),
                    value,
                    Expr::Str(")".to_owned()),
                ],
                site: Site::NONE,
            })
        };
        let body = vec![Stmt::Return(Some(text))];
        let func = self.generated(vec![Rep::Object(class)], Rep::Str, body);
        self.classes.borrow_mut().get_mut(class).own_str = Some(func);
        Ok(func)
    }

    /// The text that `named` gives for the name of `own`, a member of
    /// `class`, and the one of `unnamed` for a pseudo-member of a flag
    /// without a name.
    fn by_name(
        &self,
        class: ClassId,
        named: impl FnOnce(Expr) -> Expr,
        unnamed: impl FnOnce() -> Expr,
    ) -> Expr {
        let name = self.own_field(class, NAME);
        if name.rep() == Rep::Str {
            return named(name);
        }
        Expr::IfElse {
            cond: Box::new(Expr::IsNone(Box::new(self.own_field(class, NAME)))),
            then: Box::new(unnamed()),
            else_: Box::new(named(Expr::Narrow {
                value: Box::new(name),
                rep: Rep::Str,
            })),
        }
    }

    /// The function that gives the `format` of an object of exactly
    /// `class` with a format, its `__format__`. Without one, the
    /// `__format__` of `Enum` formats the `str` of the object as a `str`,
    /// the one of `IntEnum` formats its value as an `int`, and the one of
    /// `object` takes only an empty format and gives the `str`.
    fn exact_format(&self, class: ClassId) -> Result<FuncId, Error> {
        if let Some(method) = self.method(class, "__format__") {
            return Ok(method.func());
        }
        let (kind, own_format) = {
            let classes = self.classes.borrow();
            let declared = classes.get(class);
            (declared.kind, declared.own_format)
        };
        if let Some(func) = own_format {
            return Ok(func);
        }
        let text = generated_call(
            self.exact_str(class)?,
            vec![own(class)],
            Rep::Str,
            Site::NONE,
        );
        let spec = param(1, Rep::Str);
        let body = if self.is_int_enum(class) {
            let (name, global_enum) = {
                let classes = self.classes.borrow();
                let declared = classes.get(class);
                (Expr::Str(declared.name().to_owned()), declared.global_enum)
            };
            let value = self.own_field(class, VALUE);
            let text = if global_enum {
                let args = vec![text, value, spec, name];
                self.prelude_call_at("enum", "global_flag_format", args, Site::NONE)?
            } else {
                let args = vec![value, spec, name];
                self.prelude_call_at("format", "format_int_of", args, Site::NONE)?
            };
            vec![Stmt::Return(Some(text))]
        } else if kind == Kind::Enum {
            let text =
                self.prelude_call_at("format", "format_str", vec![text, spec], Site::NONE)?;
            vec![Stmt::Return(Some(text))]
        } else {
            let check = self.prelude_call_at(
                "format",
                "format_object",
                vec![self.type_name_of(class, own(class)), spec],
                Site::NONE,
            )?;
            vec![Stmt::Expr(check), Stmt::Return(Some(text))]
        };
        let func = self.generated(vec![Rep::Object(class), Rep::Str], Rep::Str, body);
        self.classes.borrow_mut().get_mut(class).own_format = Some(func);
        Ok(func)
    }

    /// The name of the class of `object`, an object of exactly `class`, as
    /// `type(x).__name__` gives it. A copy of a class of the prelude gives
    /// the name of its builtin with its method `type_name`, or else has the
    /// name of its class in lowercase, as `List` is `list`. A class of
    /// `exceptions.py` has the name of its builtin already.
    pub(super) fn type_name_of(&self, class: ClassId, object: Expr) -> Expr {
        let file = self.copy_file(class);
        if let Some(method) = self.method(class, "type_name").filter(|_| file.is_some()) {
            let func = method.func.expect("a method without type variables");
            return self.call_own(func, object, Vec::new(), Site::NONE);
        }
        let classes = self.classes.borrow();
        let declared = classes.get(class);
        let name = match file.is_some_and(|file| !self.is_exceptions_file(file)) {
            true => declared.name().to_lowercase(),
            false => declared.name().to_owned(),
        };
        Expr::after(object, Expr::Str(name))
    }

    /// The function of the method `name` of `class`, `__str__` or
    /// `__repr__`, and `None` when neither the class nor a class that it
    /// descends from defines it. A dataclass takes no `__repr__` from its
    /// base.
    fn conversion(&self, class: ClassId, name: &str) -> Result<Option<FuncId>, Error> {
        let Some(method) = self.method(class, name) else {
            return Ok(None);
        };
        let func = method.func();
        let sig = self.funcs.borrow().get(func).clone();
        if sig.params.len() != 1 || sig.ret != Rep::Str {
            return Err(
                unsupported(method.def, "a conversion with these parameters")
                    .in_file(sig.unit.path),
            );
        }
        Ok(Some(func))
    }

    /// Returns `true` if the `str` of an object of `class` or of a
    /// subclass needs the `repr` of a function, `false` otherwise. With
    /// `repr`, the test is for the `repr` of the object.
    pub(super) fn needs_function_repr(&self, class: ClassId, repr: bool) -> bool {
        self.descendants(class).into_iter().any(|class| {
            let own_str = !repr && self.method(class, "__str__").is_some();
            !own_str && !self.has_repr(class)
        })
    }

    /// Returns `true` if the `repr` of an object of exactly `class` needs
    /// no `repr` of a function, `false` otherwise. CPython writes a
    /// function with its address, which spython does not give it.
    pub(super) fn has_repr(&self, class: ClassId) -> bool {
        self.has_repr_in(class, &mut HashSet::new())
    }

    /// [`Self::has_repr`], where `seen` holds the classes that the test
    /// already takes, as the class of a field of an object of its own class.
    fn has_repr_in(&self, class: ClassId, seen: &mut HashSet<ClassId>) -> bool {
        if !seen.insert(class) {
            return true;
        }
        // The items of a copy of the prelude are uniform values, which
        // have a `repr`.
        if self.copy_file(class).is_some() {
            return true;
        }
        let (kind, own_repr) = {
            let classes = self.classes.borrow();
            (
                classes.get(class).kind,
                classes.own_method(class, "__repr__").is_some(),
            )
        };
        // A `__repr__` of the program writes what it wants.
        if own_repr || !kind.is_dataclass() && self.method(class, "__repr__").is_some() {
            return true;
        }
        if kind == Kind::Plain {
            return true;
        }
        // The class of a tuple of a function of the builtins is the one of a
        // tuple of another function, which stops the program at its `repr`.
        let fields: Vec<Rep> = if kind == Kind::Tuple {
            let mut reps = self.field_reps(class);
            reps.retain(|rep| rep.func().is_none());
            reps
        } else {
            let classes = self.classes.borrow();
            classes
                .get(class)
                .fields
                .iter()
                .map(|(_, rep)| *rep)
                .collect()
        };
        fields.into_iter().all(|rep| self.rep_has_repr(rep, seen))
    }

    /// Returns `true` if the `repr` of a value of `rep` needs no `repr` of
    /// a function, `false` otherwise. A uniform value finds the `repr` of
    /// its class when the program runs.
    fn rep_has_repr(&self, rep: Rep, seen: &mut HashSet<ClassId>) -> bool {
        match rep {
            Rep::Func(_) => false,
            Rep::Object(class) | Rep::ObjectOrNone(class) => self
                .descendants(class)
                .into_iter()
                .all(|class| self.has_repr_in(class, seen)),
            _ => true,
        }
    }

    /// The function that gives the `repr` of an object of exactly `class`,
    /// which a member of an `Enum` writes as `<Cor.VERDE: 1>`, with the
    /// `repr` of its value.
    fn exact_repr(&self, class: ClassId) -> Result<FuncId, Error> {
        if let Some(func) = self.conversion(class, "__repr__")? {
            return Ok(func);
        }
        let (def, kind, own_repr) = {
            let classes = self.classes.borrow();
            let declared = classes.get(class);
            (declared.statement, declared.kind, declared.own_repr)
        };
        if let Some(func) = own_repr {
            return Ok(func);
        }
        // A uniform value may hold an object whose fields hold a function.
        if !self.has_repr(class) {
            let text = Some(Expr::Str(FUNCTION_REPR.to_owned()));
            let body = vec![self.raise_stmt(Class::Limit, text, Site::NONE)];
            let func = self.generated(vec![Rep::Object(class)], Rep::Str, body);
            self.classes.borrow_mut().get_mut(class).own_repr = Some(func);
            return Ok(func);
        }
        let Some(def) = def else {
            return self.tuple_repr(class);
        };
        if let Some(owner) = self.writer(class, "__repr__") {
            return self.dataclass_repr(class, owner);
        }
        if kind == Kind::NamedTuple {
            return self.named_tuple_repr(class);
        }
        let name = def.name.to_string();
        if kind == Kind::Plain {
            let args = vec![
                Expr::Str(self.classes.borrow().get(class).full_name()),
                self.identity(own(class), Site::NONE),
            ];
            let repr = self.prelude_call_at("format", "default_repr", args, Site::NONE)?;
            let body = vec![Stmt::Return(Some(repr))];
            let func = self.generated(vec![Rep::Object(class)], Rep::Str, body);
            self.classes.borrow_mut().get_mut(class).own_repr = Some(func);
            return Ok(func);
        }
        if self.classes.borrow().get(class).global_enum {
            return self.global_flag_repr(class);
        }
        // The local after the object holds the `repr` of the value, which
        // both texts write.
        let value = self.repr_at(self.own_field(class, VALUE), Site::NONE)?;
        let held = (Place::Local(VarId::new(1)), value.rep());
        let named = |member: Expr| Expr::Join {
            parts: vec![
                Expr::Str(format!("<{name}.")),
                member,
                Expr::Str(": ".to_owned()),
                read(held),
                Expr::Str(">".to_owned()),
            ],
            site: Site::NONE,
        };
        let text = self.by_name(class, named, || Expr::Join {
            parts: vec![
                Expr::Str(format!("<{name}: ")),
                read(held),
                Expr::Str(">".to_owned()),
            ],
            site: Site::NONE,
        });
        let body = vec![
            Stmt::Assign {
                targets: vec![held.0],
                value,
            },
            Stmt::Return(Some(text)),
        ];
        let func = self.reserve(vec![Rep::Object(class)], Rep::Str);
        self.define_with(func, false, &[held.1], body);
        self.classes.borrow_mut().get_mut(class).own_repr = Some(func);
        Ok(func)
    }

    /// The function that gives the `repr` of a member of `class`, the
    /// `IntFlag` with `global_enum`, as `re.IGNORECASE|re.MULTILINE`.
    fn global_flag_repr(&self, class: ClassId) -> Result<FuncId, Error> {
        let (name, module) = {
            let classes = self.classes.borrow();
            let declared = classes.get(class);
            (
                declared.name().to_owned(),
                declared.unit().name().to_owned(),
            )
        };
        let args = vec![
            Expr::Str(module),
            Expr::Str(name),
            self.own_field(class, NAME),
            self.own_field(class, VALUE),
        ];
        let repr = self.prelude_call_at("enum", "global_flag_repr", args, Site::NONE)?;
        let func = self.generated(
            vec![Rep::Object(class)],
            Rep::Str,
            vec![Stmt::Return(Some(repr))],
        );
        self.classes.borrow_mut().get_mut(class).own_repr = Some(func);
        Ok(func)
    }

    /// The function that gives the `repr` of an object of exactly
    /// `class`, which takes the `__repr__` that the decorator of `owner`
    /// writes, and writes `Tempo(horas=1, minutos=0)` with the name of the
    /// class and the `repr` of each field of `owner`. As in CPython, the
    /// function `wrapper` of `reprlib` calls the function `__repr__` that
    /// the module `dataclasses` writes, and each one has a frame in a
    /// traceback.
    fn dataclass_repr(&self, class: ClassId, owner: ClassId) -> Result<FuncId, Error> {
        let (name, fields) = {
            let classes = self.classes.borrow();
            let declared = classes.get(owner);
            let name = classes.get(class).def().name.to_string();
            (name, declared.fields.clone())
        };
        let params = vec![Rep::Object(class)];
        let wrapper = self.reserve(params.clone(), Rep::Str);
        let repr = self.reserve(params, Rep::Str);
        // A field may hold an object of the class itself.
        self.classes.borrow_mut().get_mut(class).own_repr = Some(wrapper);
        let (wrapper_site, repr_site) = self.repr_sites(owner);
        // The `wrapper` of `reprlib.recursive_repr` gives `...` for an
        // object whose `repr` runs.
        let call = generated_call(repr, vec![own(class)], Rep::Str, wrapper_site);
        self.define(
            wrapper,
            true,
            vec![Stmt::Return(Some(Expr::IfElse {
                cond: Box::new(Expr::InRepr(Box::new(own(class)))),
                then: Box::new(Expr::Str("...".to_owned())),
                else_: Box::new(Expr::DuringRepr {
                    object: Box::new(own(class)),
                    value: Box::new(call),
                }),
            }))],
        );
        let mut parts = vec![Expr::Str(format!("{name}("))];
        let shown = self.fields_where(owner, |options| options.repr);
        for (n, i) in shown.into_iter().enumerate() {
            if n > 0 {
                parts.push(Expr::Str(", ".to_owned()));
            }
            let name = &fields.get(i).expect("a field").0;
            parts.push(Expr::Str(format!("{name}=")));
            let field = u32::try_from(i).expect("fewer than 2^32 fields");
            parts.push(self.repr_at(self.own_field(class, field), repr_site)?);
        }
        parts.push(Expr::Str(")".to_owned()));
        self.define(
            repr,
            true,
            vec![Stmt::Return(Some(Expr::Join {
                parts,
                site: repr_site,
            }))],
        );
        Ok(wrapper)
    }

    /// The function that gives the `repr` of an object of `class`, a
    /// `NamedTuple`, which writes `P(x=1, y=2)` with the `repr` of each
    /// field. The `__repr__` of `collections` writes no `...` for an object
    /// inside its own `repr`, so a list among the fields stops the
    /// recursion.
    fn named_tuple_repr(&self, class: ClassId) -> Result<FuncId, Error> {
        let (def, fields) = {
            let classes = self.classes.borrow();
            let declared = classes.get(class);
            (declared.def(), declared.fields.clone())
        };
        let func = self.reserve(vec![Rep::Object(class)], Rep::Str);
        // A field may hold an object of the class itself.
        self.classes.borrow_mut().get_mut(class).own_repr = Some(func);
        let indent = " ".repeat(37);
        let site = self.add_site(
            format!("{COLLECTIONS}\n__repr__"),
            471,
            format!(
                "  File \"{COLLECTIONS}\", line 471, in __repr__\n    \
                 return self.__class__.__name__ + repr_fmt % self\n\
                 {indent}~~~~~~~~~^~~~~~\n"
            ),
        );
        let mut parts = vec![Expr::Str(format!("{}(", def.name))];
        for (i, (name, _)) in fields.iter().enumerate() {
            let separator = if i > 0 { ", " } else { "" };
            parts.push(Expr::Str(format!("{separator}{name}=")));
            let field = u32::try_from(i).expect("fewer than 2^32 fields");
            parts.push(self.repr_at(self.own_field(class, field), site)?);
        }
        parts.push(Expr::Str(")".to_owned()));
        self.define(
            func,
            true,
            vec![Stmt::Return(Some(Expr::Join { parts, site }))],
        );
        Ok(func)
    }

    /// The function that gives the `repr` of a tuple of `class`, which
    /// writes `(1, 'a')`, `(1,)` and `()`. A tuple inside its own `repr`,
    /// which a list among its items may hold, writes `(...)`, as in
    /// CPython.
    fn tuple_repr(&self, class: ClassId) -> Result<FuncId, Error> {
        let count = self.field_count(class);
        let body = if count == 0 {
            Expr::Str("()".to_owned())
        } else {
            let mut parts = vec![Expr::Str("(".to_owned())];
            for field in 0..count {
                if field > 0 {
                    parts.push(Expr::Str(", ".to_owned()));
                }
                let field = u32::try_from(field).expect("fewer than 2^32 items");
                parts.push(self.repr_at(self.own_field(class, field), Site::NONE)?);
            }
            let end = if count == 1 { ",)" } else { ")" };
            parts.push(Expr::Str(end.to_owned()));
            let text = Expr::Join {
                parts,
                site: Site::NONE,
            };
            // Only an item that holds an object may hold the tuple again.
            let primitive = self.field_reps(class).iter().all(|rep| {
                matches!(
                    rep,
                    Rep::Int | Rep::Float | Rep::Bool | Rep::Str | Rep::None | Rep::StrOrNone
                )
            });
            if primitive {
                text
            } else {
                Expr::IfElse {
                    cond: Box::new(Expr::InRepr(Box::new(own(class)))),
                    then: Box::new(Expr::Str("(...)".to_owned())),
                    else_: Box::new(Expr::DuringRepr {
                        object: Box::new(own(class)),
                        value: Box::new(text),
                    }),
                }
            }
        };
        let func = self.generated(
            vec![Rep::Object(class)],
            Rep::Str,
            vec![Stmt::Return(Some(body))],
        );
        self.classes.borrow_mut().get_mut(class).own_repr = Some(func);
        Ok(func)
    }

    /// The site of the call in the function `wrapper` of `reprlib`, and the
    /// site of the code of the `__repr__` of `class`, a dataclass.
    fn repr_sites(&self, class: ClassId) -> (Site, Site) {
        let wrapper = self.add_site(
            format!("{REPRLIB}\nwrapper"),
            21,
            format!(
                "  File \"{REPRLIB}\", line 21, in wrapper\n    result = user_function(self)\n"
            ),
        );
        let repr = self.dataclass_site(class, "__repr__", 0);
        (wrapper, repr)
    }

    /// The line of the code of the method `name` in the text that the
    /// module `dataclasses` writes for `class`. The text defines
    /// `__create_fn__` on its first line, and then each method that the
    /// decorator writes, in order.
    fn dataclass_line(&self, class: ClassId, name: &str) -> usize {
        let Kind::Dataclass(options) = self.classes.borrow().get(class).kind else {
            unreachable!("a dataclass")
        };
        let post_init = usize::from(self.method(class, "__post_init__").is_some());
        // The `__init__` has `pass` when it has no other line.
        let init = (self.assigned_fields(class) + post_init).max(1);
        let mut line = 1;
        for (method, lines, code) in options.methods(init) {
            if method == name {
                return line + code;
            }
            line += lines;
        }
        unreachable!("a method that the decorator writes")
    }

    /// The site of the line `line` of the code of the method `name` that
    /// the module `dataclasses` writes for `class`, from 0. The text of the
    /// method has the file `<string>`.
    pub(super) fn dataclass_site(&self, class: ClassId, name: &str, line: usize) -> Site {
        let line = self.dataclass_line(class, name) + line;
        self.add_site(
            format!("<string>\n{name}"),
            line,
            format!("  File \"<string>\", line {line}, in {name}\n"),
        )
    }

    /// The object of `class` that `call` makes. The checker rejects a
    /// missing argument, an extra one and one that two names give, and an
    /// argument of a class without `__init__`, except in code that it finds
    /// unreachable.
    pub(super) fn construct(&self, call: &ast::ExprCall, class: ClassId) -> Result<Expr, Error> {
        let value = self.construct_object(call, class, true)?;
        self.after(Binding::Class(class), &*call.func, value)
    }

    /// [`Self::construct`] without the test that the name of the class has
    /// a value. `checker` tells whether the bindings of the checker hold
    /// for `call`, as [`Self::bindings_by_name`] takes it.
    pub(super) fn construct_object(
        &self,
        call: &ast::ExprCall,
        class: ClassId,
        checker: bool,
    ) -> Result<Expr, Error> {
        if self.is_program_exception(class) {
            return self.construct_exception(call, class);
        }
        if unpacks(call) {
            let name = self.classes.borrow().get(class).full_name();
            let name = || Expr::Str(name.clone());
            return self.run_time_construct(call, class, Vec::new(), (&name, None));
        }
        let kind = self.classes.borrow().get(class).kind;
        if kind != Kind::Enum {
            self.classes.borrow_mut().instantiated.insert(class);
        }
        let (init, bindings) = match kind {
            Kind::Enum => return Err(unsupported(call, "a call of this class")),
            Kind::Plain => {
                let Some((def, init)) = self.plain_init(class) else {
                    return match self.writer(class, "__init__") {
                        Some(owner) => self.inherited_init(call, (class, owner), checker),
                        None if call.arguments.is_empty() => Ok(Expr::Empty(class)),
                        None => Err(unsupported(call, "a call with these arguments")),
                    };
                };
                (init, self.param_bindings(call, (def, 1), checker)?)
            }
            Kind::Dataclass(_) | Kind::NamedTuple => (
                self.class_init(class),
                self.field_bindings(call, class, checker)?,
            ),
            Kind::Tuple => unreachable!("the class of a tuple has no name"),
        };
        let sig = self.funcs.borrow().get(init).clone();
        let (mut args, order) = self.arguments(call, &sig, Some(&bindings))?;
        if kind.is_dataclass() {
            self.fill_factories(class, call, &mut args, order.as_deref());
        }
        Ok(Expr::Call {
            func: init,
            args,
            order,
            rep: Rep::Object(class),
            site: self.call_site(init, call),
            check: None,
        })
    }

    /// The call of `method`, a method of `class`, with the object that
    /// `receiver` gives as `self`. The object runs before the arguments,
    /// and `None` raises `AttributeError` there.
    pub(super) fn call_method(
        &self,
        call: &ast::ExprCall,
        attr: &ast::ExprAttribute,
        receiver: Expr,
        method: Method<'a>,
    ) -> Result<Expr, Error> {
        if method.kind == MethodKind::Property {
            return Err(unsupported(call, "a call of a property"));
        }
        let text = format!(
            "'NoneType' object has no attribute '{}'",
            self.attr_name(attr)
        );
        let class = receiver.rep().class().expect("an object");
        if method.kind == MethodKind::Class {
            let key = Key::Method(attr.attr.to_string());
            let func = self.class_method_slot(class, key, method.func());
            return self.call_with(call, self.not_none(receiver, text, attr), method, func);
        }
        if method.kind == MethodKind::Static {
            if method.overridden {
                return Err(unsupported(
                    call,
                    "a call of a staticmethod that a subclass overrides",
                ));
            }
            let receiver = Stmt::Expr(self.not_none(receiver, text, attr));
            return Ok(Expr::block(
                vec![receiver],
                self.class_call(call, (method, class), true)?,
            ));
        }
        if method.def.name.as_str() == "__init__" {
            self.check_init_overrides(call, class, method)?;
            self.check_raisable_init(call, class, method)?;
        }
        let func = self.method_slot(class, method);
        self.call_with(call, self.not_none(receiver, text, attr), method, func)
    }

    /// The call `call` of `method`, a `staticmethod`, a `classmethod` with
    /// `cls` for `class`, or a method through its class, which takes the
    /// object as its first argument, with the arguments of the call.
    /// `checker` tells whether the bindings of the checker hold for `call`.
    pub(super) fn class_call(
        &self,
        call: &ast::ExprCall,
        (method, class): (Method<'a>, ClassId),
        checker: bool,
    ) -> Result<Expr, Error> {
        let func = match method.kind {
            MethodKind::Class => self.class_method(class, method.func()),
            _ => method.func(),
        };
        let sig = self.funcs.borrow().get(func).clone();
        if unpacks(call) {
            if method.kind == MethodKind::Class {
                return Err(unsupported(call, "a call with these arguments"));
            }
            let value = self.run_time_call(call, func)?;
            return self.call_result(call, value, sig.def.map(|def| (sig.unit.model, def)));
        }
        let skip = usize::from(method.kind == MethodKind::Class);
        let bindings = self.param_bindings(call, (method.def, skip), checker)?;
        let (args, order) = self.arguments(call, &sig, Some(&bindings))?;
        let value = Expr::Call {
            func,
            args,
            order,
            rep: sig.ret,
            site: self.call_site(func, call),
            check: None,
        };
        self.call_result(call, value, sig.def.map(|def| (sig.unit.model, def)))
    }

    /// The copy of `func`, the function of a `classmethod`, with `cls` for
    /// `class`.
    pub(super) fn class_method(&self, class: ClassId, func: FuncId) -> FuncId {
        if self.funcs.borrow().get(func).cls == Some(class) {
            return func;
        }
        if let Some(&copy) = self.classes.borrow().class_methods.get(&(class, func)) {
            return copy;
        }
        let mut sig = self.funcs.borrow().get(func).clone();
        sig.cls = Some(class);
        let copy = self.funcs.borrow_mut().add_generated(sig, true);
        let mut classes = self.classes.borrow_mut();
        classes.class_methods.insert((class, func), copy);
        copy
    }

    /// The function that a slot calls for the `classmethod` of `func` on
    /// an object of exactly `class`. It takes the object before the
    /// arguments and calls the copy of the method for `class`.
    fn bound_class_method(&self, class: ClassId, func: FuncId) -> FuncId {
        let copy = self.class_method(class, func);
        if let Some(&bound) = self.classes.borrow().bound_class_methods.get(&copy) {
            return bound;
        }
        let (params, ret) = {
            let funcs = self.funcs.borrow();
            let sig = funcs.get(copy);
            (sig.params.clone(), sig.ret)
        };
        let args = (params.iter().enumerate())
            .map(|(i, rep)| param(i + 1, *rep))
            .collect();
        let body = return_body(generated_call(copy, args, ret, Site::NONE), ret);
        let params = std::iter::once(Rep::Object(class)).chain(params).collect();
        let bound = self.generated(params, ret, body);
        let mut classes = self.classes.borrow_mut();
        classes.bound_class_methods.insert(copy, bound);
        bound
    }

    /// The slot of `key` for a `classmethod`, whose function is `func`,
    /// through an object of `class`. The slot takes the object before the
    /// arguments of `func`.
    fn class_method_slot(&self, class: ClassId, key: Key, func: FuncId) -> FuncId {
        let sig = self.funcs.borrow().get(func).clone();
        let params = std::iter::once(Rep::Object(class))
            .chain(sig.params)
            .collect();
        let fills = std::iter::once(Fill::Required).chain(sig.fills).collect();
        self.slot(class, key, params, sig.ret, fills)
    }

    /// Checks that each `__init__` of a class that descends from `class`
    /// may take the place of `init` in the call `call`. A class may change
    /// the parameters of its `__init__`, which [`Self::declare_methods`]
    /// lets through, but a call of `__init__` through an object of `class`
    /// binds the arguments by the parameters of `init`.
    fn check_init_overrides(
        &self,
        call: &ast::ExprCall,
        class: ClassId,
        init: Method<'a>,
    ) -> Result<(), Error> {
        for descendant in self.descendants(class) {
            if let Some(own) = self.method(descendant, "__init__")
                && !std::ptr::eq(own.def, init.def)
            {
                self.check_override(own, init).map_err(|_| {
                    unsupported(
                        call,
                        "a call of __init__ that a subclass overrides otherwise",
                    )
                })?;
            }
        }
        Ok(())
    }

    /// The function that a call of `method` through an object of `class`
    /// calls, which finds the method of the exact class of the object.
    pub(super) fn method_slot(&self, class: ClassId, method: Method<'a>) -> FuncId {
        let (params, ret, fills) = {
            let funcs = self.funcs.borrow();
            let func = funcs.get(method.func());
            let params = std::iter::once(Rep::Object(class))
                .chain(func.params.iter().skip(1).copied())
                .collect();
            (params, func.ret, func.fills.clone())
        };
        let key = Key::Method(method.def.name.to_string());
        self.slot(class, key, params, ret, fills)
    }

    /// The call `call` of `func`, a function with the parameters of
    /// `method`, with `receiver`, an object, as `self`.
    pub(super) fn call_with(
        &self,
        call: &ast::ExprCall,
        receiver: Expr,
        method: Method<'a>,
        func: FuncId,
    ) -> Result<Expr, Error> {
        self.check_not_implemented(call, method)?;
        // Only a slot dispatches on the class of the object.
        let dispatch = func != method.func();
        let binds = |class| dispatch && self.binds_by_method(call, class, method);
        if unpacks(call) || receiver.rep().class().is_some_and(binds) {
            return self.run_time_method_call(call, receiver, method, dispatch);
        }
        let bindings = self.param_bindings(call, (method.def, 1), true)?;
        self.call_self(call, receiver, func, None, &bindings)
    }

    /// Returns `true` if `call`, a call of `method` through an object of
    /// `class`, leaves out a parameter or names an argument, and a class
    /// that descends from `class` overrides `method`, where one of the two
    /// has a default, `false` otherwise. CPython takes the names and the
    /// defaults of the method that runs.
    fn binds_by_method(&self, call: &ast::ExprCall, class: ClassId, method: Method<'a>) -> bool {
        let params = (params_of(method.def).skip(1)).filter(|param| !param.kind.gathers());
        if call.arguments.keywords.is_empty() && call.arguments.args.len() >= params.count() {
            return false;
        }
        let name = method.def.name.as_str();
        let defaults =
            |def: &ast::StmtFunctionDef| params_of(def).any(|param| param.default().is_some());
        let overrides: Vec<_> = (self.descendants(class).into_iter())
            .filter_map(|descendant| self.classes.borrow().own_method(descendant, name))
            .filter(|own| !std::ptr::eq(own.def, method.def))
            .collect();
        !overrides.is_empty()
            && (defaults(method.def) || overrides.iter().any(|own| defaults(own.def)))
    }

    /// The call `call` of `method`, the method of the exact class of
    /// `receiver`, with the positional arguments of the call bound in order
    /// to its parameters, as a call through a protocol binds them. The
    /// result keeps the rep of the method, since the checker gives `call`
    /// the type of the method of the protocol.
    pub(super) fn call_positional(
        &self,
        call: &ast::ExprCall,
        receiver: Expr,
        method: Method<'a>,
    ) -> Result<Expr, Error> {
        self.check_not_implemented(call, method)?;
        let bindings = self.param_bindings(call, (method.def, 1), false)?;
        self.self_call(call, receiver, method.func(), None, &bindings)
    }

    /// Refuses `call`, a call of `method`, when the method may give
    /// `NotImplemented`. The checker gives the call the declared result,
    /// and the method may give `NotImplemented` in its place.
    pub(super) fn check_not_implemented(
        &self,
        call: &ast::ExprCall,
        method: Method<'a>,
    ) -> Result<(), Error> {
        if self.gives_not_implemented(method.func()) {
            return Err(unsupported(
                call,
                "a call of a method that may give NotImplemented",
            ));
        }
        Ok(())
    }

    /// The call of `func`, a method, with `receiver` as `self` and the
    /// arguments of `call` after it, which `bindings` binds. `dataclass` is
    /// the dataclass whose `__init__` `func` is, whose factories need the
    /// flags of the arguments that the call gives.
    fn call_self(
        &self,
        call: &ast::ExprCall,
        receiver: Expr,
        func: FuncId,
        dataclass: Option<ClassId>,
        bindings: &[ArgBinding],
    ) -> Result<Expr, Error> {
        let value = self.self_call(call, receiver, func, dataclass, bindings)?;
        let (def, unit) = {
            let funcs = self.funcs.borrow();
            let sig = funcs.get(func);
            (sig.def, sig.unit)
        };
        self.call_result(call, value, def.map(|def| (unit.model, def)))
    }

    /// [`Self::call_self`] without the narrowing of its result, which
    /// stays in the rep of `func`.
    fn self_call(
        &self,
        call: &ast::ExprCall,
        receiver: Expr,
        func: FuncId,
        dataclass: Option<ClassId>,
        bindings: &[ArgBinding],
    ) -> Result<Expr, Error> {
        let sig = self.funcs.borrow().get(func).clone();
        let mut rest = sig.clone();
        rest.params.remove(0);
        rest.fills.remove(0);
        let (mut args, order) = self.arguments(call, &rest, Some(bindings))?;
        if let Some(class) = dataclass {
            self.fill_factories(class, call, &mut args, order.as_deref());
        }
        let receiver = widen(receiver, self.self_rep(func));
        let order = order.map(|order| {
            std::iter::once(0)
                .chain(order.into_iter().map(|arg| arg + 1))
                .collect()
        });
        Ok(Expr::Call {
            func,
            args: std::iter::once(receiver).chain(args).collect(),
            order,
            rep: sig.ret,
            site: self.call_site(func, call),
            check: None,
        })
    }

    /// The binding of each argument of `call` to a parameter of `def`, a
    /// method, after the first `skip` parameters.
    pub(super) fn param_bindings(
        &self,
        call: &ast::ExprCall,
        (def, skip): (&ast::StmtFunctionDef, usize),
        checker: bool,
    ) -> Result<Vec<ArgBinding>, Error> {
        let params: Vec<(&str, ParamKind)> = params_of(def)
            .skip(skip)
            .map(|param| (param.name().as_str(), param.kind))
            .collect();
        self.bindings_by_name(call, &params, checker)
    }

    /// The call `call` of the method of `attr`, whose object is `sup`,
    /// which is `super()`. The method comes from the base of the class of
    /// the method that the call is in, and the call goes to it directly,
    /// with the object of `self`. The `__init__` of a dataclass assigns the
    /// fields of the base, and the `__init__` of `object` does nothing.
    pub(super) fn super_call(
        &self,
        call: &ast::ExprCall,
        attr: &ast::ExprAttribute,
        sup: &ast::ExprCall,
    ) -> Result<Expr, Error> {
        let (class, kind, found) = self.super_method(attr, sup)?;
        let base = self.classes.borrow().get(class).base;
        match kind {
            // CPython takes the first argument of a `staticmethod` for `self`.
            MethodKind::Static => return Err(unsupported(sup, "super() in a staticmethod")),
            // `cls` stays the class of the call. The scope of a function
            // inside the method has no `cls`.
            MethodKind::Class => {
                let cls = (self.context.scope.borrow().as_ref())
                    .and_then(|scope| scope.cls.as_ref())
                    .map(|(_, cls)| *cls);
                return match (cls, found) {
                    (None, _) => Err(unsupported(sup, "super() in a function in a classmethod")),
                    (Some(cls), Some(method)) if !method.kind.takes_self() => {
                        self.class_call(call, (method, cls), true)
                    }
                    _ => Err(unsupported(
                        attr,
                        "this attribute of super() in a classmethod",
                    )),
                };
            }
            MethodKind::Instance | MethodKind::Property | MethodKind::Setter => {}
        }
        // `super()` reads the first variable of the frame, which no
        // method assigns, as `check_self` tells.
        let object = param(0, Rep::Object(class));
        match found {
            // The call drops `self`, whose read has no effect.
            Some(method) if method.kind == MethodKind::Static => {
                self.class_call(call, (method, class), true)
            }
            // `cls` is the class of `self`, which the slot finds.
            Some(method) if method.kind == MethodKind::Class => {
                let key = Key::ClassMethod(method.func());
                let func = self.class_method_slot(class, key, method.func());
                self.call_with(call, object, method, func)
            }
            Some(method) if method.kind == MethodKind::Property => {
                Err(unsupported(attr, "a property of super()"))
            }
            Some(method) => {
                self.check_raisable_init(call, class, method)?;
                self.call_with(call, object, method, method.func())
            }
            None if attr.attr.as_str() == "__init__" => {
                match base.and_then(|base| self.writer(base, "__init__")) {
                    Some(owner) => self.dataclass_reinit(call, object, owner),
                    None => Ok(Expr::None),
                }
            }
            None => Err(unsupported(attr, "this attribute of super()")),
        }
    }

    /// The read of `attr`, an attribute of `sup`, a call of `super()`. The
    /// read of a `property` of the base calls its getter with `self`.
    pub(super) fn super_attribute(
        &self,
        attr: &ast::ExprAttribute,
        sup: &ast::ExprCall,
    ) -> Result<Expr, Error> {
        let (class, kind, found) = self.super_method(attr, sup)?;
        match found {
            Some(method) if kind.takes_self() && method.kind == MethodKind::Property => {
                let func = method.func();
                let object = widen(param(0, Rep::Object(class)), self.self_rep(func));
                Ok(self.direct_call(func, vec![object], attr))
            }
            _ => Err(unsupported(attr, "this attribute of super()")),
        }
    }

    /// The class of the method around `sup`, a call of `super()` whose
    /// attribute is `attr`, with the kind of the method and the method of
    /// the name of `attr` that the base of the class has or takes.
    fn super_method(
        &self,
        attr: &ast::ExprAttribute,
        sup: &ast::ExprCall,
    ) -> Result<(ClassId, MethodKind, Option<Method<'a>>), Error> {
        if !sup.arguments.is_empty() {
            return Err(unsupported(sup, "super with arguments"));
        }
        let (class, method) = self
            .enclosing_method(attr)
            .ok_or_else(|| unsupported(sup, "super() outside a method"))?;
        let base = self.classes.borrow().get(class).base;
        let found = base.and_then(|base| self.method(base, attr.attr.as_str()));
        Ok((class, method.kind, found))
    }

    /// The call `call` of the `__init__` of `class`, a dataclass, with
    /// `object` as `self`.
    fn dataclass_reinit(
        &self,
        call: &ast::ExprCall,
        object: Expr,
        class: ClassId,
    ) -> Result<Expr, Error> {
        // The struct of a frozen dataclass keeps its fields immutable.
        if !self.classes.borrow().get(class).kind.is_assignable() {
            return Err(unsupported(call, "super().__init__ of a frozen dataclass"));
        }
        let bindings = self.field_bindings(call, class, true)?;
        let init = self.reinit_at(call, class)?;
        self.call_self(call, object, init, Some(class), &bindings)
    }

    /// The function [`Declared::reinit`] of `class` for a call at `node`.
    pub(super) fn reinit_at(&self, node: &impl Ranged, class: ClassId) -> Result<FuncId, Error> {
        // The object is one more parameter.
        if self.init_param_count(class) >= super::MAX_PARAMS {
            let what = "a call of an __init__ with 1000 parameters after self";
            return Err(unsupported(node, what));
        }
        Ok(self.reinit(class))
    }

    /// The count of the parameters of [`Self::init_params`] for `class`,
    /// with a flag for each field with a factory.
    fn init_param_count(&self, class: ClassId) -> usize {
        let layout = self.init_layout(class);
        let factories = layout.iter().filter(|param| param.default.is_factory());
        layout.len() + factories.count()
    }

    /// The function [`Declared::reinit`] of `class`.
    fn reinit(&self, class: ClassId) -> FuncId {
        if let Some(func) = self.classes.borrow().get(class).reinit {
            return func;
        }
        // The object comes before the parameters of the fields.
        let InitParams {
            params,
            values,
            init_vars,
        } = self.init_params(class, |i, rep| param(i + 1, rep));
        let (reps, defaults): (Vec<Rep>, Vec<Option<VarId>>) =
            std::iter::once((Rep::Object(class), None))
                .chain(params)
                .unzip();
        let mut body: Vec<Stmt> = (values.into_iter().enumerate())
            .filter_map(|(i, value)| {
                Some(Stmt::SetField {
                    object: param(0, Rep::Object(class)),
                    class,
                    field: u32::try_from(i).expect("a field of a struct"),
                    value: value?,
                })
            })
            .collect();
        let post_init = self.post_init_call(class, param(0, Rep::Object(class)), init_vars);
        let raises = post_init.is_some()
            || !self
                .fields_where(class, |options| options.factory)
                .is_empty();
        body.extend(post_init.map(Stmt::Expr));
        body.push(Stmt::Return(Some(Expr::None)));
        // The function assigns the fields, and raises only in the call of a
        // factory or of `__post_init__`, which has a site.
        let fills = defaults.into_iter().map(Fill::from).collect();
        let func = self.reserve_with(reps, Rep::None, fills, raises);
        self.define(func, raises, body);
        self.classes.borrow_mut().get_mut(class).reinit = Some(func);
        func
    }

    /// The class and the method of the program whose code `node` is in,
    /// when the lowering is in the code of that method. The setter of a
    /// `property` is a method of its own.
    fn enclosing_method(&self, node: &impl Ranged) -> Option<(ClassId, Method<'a>)> {
        if self.in_prelude() {
            return None;
        }
        let classes = self.classes.borrow();
        let file = self.context.unit.get().file;
        let mut own = (classes.list.iter().enumerate())
            .filter(|(_, declared)| declared.unit.is_some_and(|unit| unit.file == file));
        let (class, method) = own.find_map(|(i, declared)| {
            (declared.methods.iter().flat_map(Method::accessors))
                .find(|method| method.def.range().contains_range(node.range()))
                .map(|method| (ClassId::new(i), method))
        })?;
        let scope = self.context.scope.borrow();
        let scope = scope.as_ref()?;
        // The code of an example of a docstring is in the range of the
        // `def` too.
        (scope.doctest.is_none() && scope.name == method.def.name.as_str())
            .then_some((class, method))
    }

    /// The bindings of the checker for the arguments of `call`, a call of
    /// the `__init__` of `class`, a dataclass, whose parameters are the
    /// fields.
    fn field_bindings(
        &self,
        call: &ast::ExprCall,
        class: ClassId,
        checker: bool,
    ) -> Result<Vec<ArgBinding>, Error> {
        let layout = self.init_layout(class);
        let params: Vec<(&str, ParamKind)> = (layout.iter())
            .map(|param| (param.name.as_str(), ParamKind::Positional))
            .collect();
        self.bindings_by_name(call, &params, checker)
    }

    /// The parameters of the `__init__` of `class`, a dataclass or a
    /// `NamedTuple`, in the order of CPython, without `self`.
    pub(super) fn init_layout(&self, class: ClassId) -> Vec<InitParam> {
        let classes = self.classes.borrow();
        let declared = classes.get(class);
        let field = |i: usize| {
            let (name, rep) = declared.fields.get(i).expect("a field");
            let options = declared.field_options.get(i);
            options
                .is_none_or(|options| options.init)
                .then(|| InitParam {
                    name: name.clone(),
                    rep: *rep,
                    default: InitDefault::new(
                        declared.defaults.get(i).copied().flatten(),
                        options.is_some_and(|options| options.factory),
                    ),
                    source: InitSource::Field(i),
                })
        };
        if !declared.kind.is_dataclass() {
            return (0..declared.fields.len()).filter_map(field).collect();
        }
        (declared.init_order.iter())
            .filter_map(|(name, _)| {
                if let Some(i) = declared.fields.iter().position(|(field, _)| field == name) {
                    return field(i);
                }
                let (name, rep, default) = (declared.init_vars.iter())
                    .find(|(init_var, _, _)| init_var == name)
                    .expect("a field or an InitVar of the class");
                Some(InitParam {
                    name: name.clone(),
                    rep: *rep,
                    default: InitDefault::new(*default, false),
                    source: InitSource::InitVar,
                })
            })
            .collect()
    }

    /// The index of each field of `class`, a dataclass, whose options
    /// `keep` takes.
    pub(super) fn fields_where(
        &self,
        class: ClassId,
        keep: impl Fn(FieldOptions) -> bool,
    ) -> Vec<usize> {
        (self.classes.borrow().get(class).field_options.iter())
            .enumerate()
            .filter(|(_, options)| keep(**options))
            .map(|(i, _)| i)
            .collect()
    }

    /// The index of each field of `class`, a dataclass, that its `__init__`
    /// leaves alone, which has a default in the class when `default` is
    /// `true` and has none when `default` is `false`.
    fn left_alone(&self, class: ClassId, default: bool) -> Vec<usize> {
        let fields = self.fields_where(class, |options| !options.init && !options.factory);
        let classes = self.classes.borrow();
        let defaults = &classes.get(class).defaults;
        (fields.into_iter())
            .filter(|i| defaults.get(*i).expect("a field").is_some() == default)
            .collect()
    }

    /// The parameters of the `__init__` of `class`, a dataclass, as the
    /// rep and the default of each one, together with the value that the
    /// code of the `__init__` gives each field, where `param` gives the
    /// parameter at an index. After the parameters of [`Self::init_layout`]
    /// come the ones that tell whether the call gives each field of a
    /// factory, which [`Self::fill_factories`] writes. A field that the call
    /// leaves out, or with `init=False`, takes a new value from its factory. The code
    /// leaves alone a field with `init=False` without a factory, and `None`
    /// stands for it. Such a field reads the default from the class, which
    /// an object takes as the first value.
    fn init_params(&self, class: ClassId, param: impl Fn(usize, Rep) -> Expr) -> InitParams {
        let fields: Vec<(Rep, FieldOptions)> = {
            let classes = self.classes.borrow();
            let declared = classes.get(class);
            (declared.fields.iter().zip(&declared.field_options))
                .map(|((_, rep), options)| (*rep, *options))
                .collect()
        };
        let layout = self.init_layout(class);
        let place = |i| {
            (layout.iter())
                .position(|param| param.source == InitSource::Field(i))
                .expect("a parameter")
        };
        let mut flags = Vec::new();
        let mut values = Vec::new();
        let mut line = 0;
        for (i, (rep, options)) in fields.into_iter().enumerate() {
            let site = || self.dataclass_site(class, "__init__", line);
            let given = || param(place(i), rep);
            let value = match (options.init, options.factory) {
                (true, false) => Some(given()),
                (true, true) => {
                    let flag = param(layout.len() + flags.len(), Rep::Bool);
                    // The call writes each flag, and no code reads this
                    // variable.
                    flags.push((
                        Rep::Bool,
                        Some(self.vars.borrow_mut().add_unnamed(Rep::Bool)),
                    ));
                    Some(Expr::IfElse {
                        cond: Box::new(flag),
                        then: Box::new(given()),
                        else_: Box::new(self.factory_value(rep, site())),
                    })
                }
                (false, true) => Some(self.factory_value(rep, site())),
                (false, false) => None,
            };
            if value.is_some() {
                line += 1;
            }
            values.push(value);
        }
        let init_vars = (layout.iter().enumerate())
            .filter(|(_, init_var)| init_var.source == InitSource::InitVar)
            .map(|(at, init_var)| param(at, init_var.rep))
            .collect();
        let params = (layout.iter())
            .map(|param| (param.rep, param.default.var()))
            .chain(flags)
            .collect();
        InitParams {
            params,
            values,
            init_vars,
        }
    }

    /// The call `call` of the member `member` of `dataclasses`, through
    /// `imported`. The compiler takes `replace`.
    pub(super) fn dataclasses_call(
        &self,
        call: &ast::ExprCall,
        read: LibraryRead,
        member: &str,
    ) -> Result<Expr, Error> {
        let value = match member {
            "replace" => self.dataclass_replace(call)?,
            _ => return Err(unsupported(call, "a call of this name of dataclasses")),
        };
        self.after_member(read, value)
    }

    /// `replace(obj, **changes)`, a new object of the class of `obj`, a
    /// dataclass, whose `__init__` takes each `InitVar` and each field
    /// with `init` from `changes`, or else the field from `obj` and the
    /// `InitVar` from its default. As in CPython, the `__init__` runs in
    /// the frames of `replace` and `_replace` of `dataclasses.py`. The
    /// compiler refuses a change that `_replace` or the `__init__` of a
    /// class that `obj` may be rejects with `TypeError`.
    fn dataclass_replace(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let refuse = || unsupported(call, "a call of replace with these arguments");
        let [obj] = &*call.arguments.args else {
            return Err(refuse());
        };
        let names: Vec<&str> = (call.arguments.keywords.iter())
            .map(|keyword| keyword.arg.as_ref().map(ast::Identifier::as_str))
            .collect::<Option<_>>()
            .ok_or_else(refuse)?;
        let target = self.expr(obj)?;
        let class = match target.rep() {
            Rep::Object(class) if self.is_dataclass(class) => class,
            _ => {
                return Err(unsupported(
                    obj,
                    "a call of replace on a value of this type",
                ));
            }
        };
        if !(self.descendants(class).into_iter()).all(|class| self.is_dataclass(class)) {
            return Err(unsupported(
                obj,
                "a call of replace on an object that may be of a class without the decorator",
            ));
        }
        let values = (call.arguments.keywords.iter())
            .map(|keyword| self.expr(&keyword.value))
            .collect::<Result<Vec<_>, _>>()?;
        let changed: Vec<Rep> = values.iter().map(Expr::rep).collect();
        let values: Vec<Expr> = (values.into_iter())
            .map(|value| self.as_arg(value))
            .collect();
        let reps: Vec<Rep> = std::iter::once(Rep::Object(class))
            .chain(values.iter().map(Expr::rep))
            .collect();
        let change = |name: &str, rep: Rep| -> Result<Option<Expr>, Error> {
            let Some(k) = names.iter().position(|n| *n == name) else {
                return Ok(None);
            };
            let value = match changed.get(k).expect("a change") {
                Rep::None => Expr::None,
                rep => param(1 + k, *rep),
            };
            let value = self.coerce(value, rep).ok_or_else(refuse)?;
            Ok(Some(value))
        };
        let [outer_site, inner_site] = REPLACE_FRAMES
            .map(|(name, line, code)| self.library_site(DATACLASSES, name, line, code));
        let object = || param(0, Rep::Object(class));
        let arms = (self.descendants(class).into_iter()).map(|exact| (exact, exact));
        let switch = try_switch(object, arms, |exact, _| {
            let own = || Expr::AsExact {
                value: Box::new(object()),
                class: exact,
            };
            let layout = self.init_layout(exact);
            let factories = layout
                .iter()
                .filter(|param| param.default.is_factory())
                .count();
            // `_replace` raises for a field with `init=False` and for an
            // `InitVar` without a default, and the `__init__` for any other
            // name.
            if !(names.iter()).all(|name| layout.iter().any(|param| param.name == *name)) {
                return Err(refuse());
            }
            let mut args = Vec::new();
            for InitParam {
                name,
                rep,
                default,
                source,
            } in &layout
            {
                let value = match (change(name, *rep)?, source, default) {
                    (Some(value), _, _) => value,
                    (None, InitSource::Field(i), _) => self.field_at(own(), exact, *i),
                    (None, InitSource::InitVar, InitDefault::Value(default)) => {
                        load_global(*default, *rep)
                    }
                    (None, InitSource::InitVar, _) => return Err(refuse()),
                };
                args.push(value);
            }
            // The call gives each field with `init`.
            args.extend((0..factories).map(|_| Expr::Bool(true)));
            let init = self.class_init(exact);
            let new = generated_call(init, args, Rep::Object(exact), inner_site);
            Ok(vec![Stmt::Return(Some(widen(new, Rep::Object(class))))])
        })?;
        let inner = self.reserve(reps.clone(), Rep::Object(class));
        self.define(inner, true, vec![switch]);
        let outer = self.reserve(reps.clone(), Rep::Object(class));
        let args = (reps.iter().enumerate())
            .map(|(i, rep)| param(i, *rep))
            .collect();
        let forward = generated_call(inner, args, Rep::Object(class), outer_site);
        self.define(outer, true, vec![Stmt::Return(Some(forward))]);
        Ok(generated_call(
            outer,
            std::iter::once(target).chain(values).collect(),
            Rep::Object(class),
            self.site(call.range()),
        ))
    }

    /// The call at the end of the `__init__` of `class`, a dataclass, of
    /// the `__post_init__` of `object` with `init_vars`, the values of the
    /// `InitVar`s, and `None` when the class has none. The object may be an
    /// object of a subclass, whose `__post_init__` runs.
    fn post_init_call(&self, class: ClassId, object: Expr, init_vars: Vec<Expr>) -> Option<Expr> {
        let method = self.method(class, "__post_init__")?;
        let func = self.method_slot(class, method);
        let site = self.dataclass_site(class, "__init__", self.assigned_fields(class));
        // The checker proves that each parameter after the `InitVar`s has a
        // default.
        let sig = self.funcs.borrow().get(func).clone();
        let skip = 1 + init_vars.len();
        let init_vars = (init_vars.into_iter().zip(sig.params.iter().skip(1)))
            .map(|(value, rep)| self.coerce(value, *rep).expect("an InitVar of its type"))
            .collect::<Vec<_>>();
        let defaults = (sig.params.iter().zip(&sig.fills).skip(skip))
            .map(|(rep, fill)| fill.load(*rep).expect("a parameter with a default"));
        let args = std::iter::once(object)
            .chain(init_vars)
            .chain(defaults)
            .collect();
        Some(generated_call(func, args, Rep::None, site))
    }

    /// The count of the fields that the `__init__` that the module
    /// `dataclasses` writes for `class` assigns, each on a line of its
    /// own.
    fn assigned_fields(&self, class: ClassId) -> usize {
        self.fields_where(class, |options| options.init || options.factory)
            .len()
    }

    /// The class of the `list`, the `dict` or the `set` that a factory of
    /// a field of `rep` gives, and `None` for another rep.
    fn factory_class(&self, rep: Rep) -> Option<ClassId> {
        let class = rep.class()?;
        (self.list_class(Rep::Object(class)).is_some()
            || self.is_copy(class, "dict", "Dict")
            || self.is_copy(class, "set", "Set"))
        .then_some(class)
    }

    /// A new value of a field of `rep` from its factory, an empty `list`,
    /// `dict` or `set`, at `site`.
    pub(super) fn factory_value(&self, rep: Rep, site: Site) -> Expr {
        let class = self.factory_class(rep).expect("a field of a factory");
        let value = if self.list_class(Rep::Object(class)).is_some() {
            self.list_from(class, Vec::new(), site)
        } else {
            self.new_copy(class, Vec::new(), site)
        };
        widen(value, rep)
    }

    /// Writes in `args`, the arguments of `call`, a call of the `__init__`
    /// of `class`, a dataclass, whether the call gives each field of a
    /// factory, as [`Self::init_params`] says. The arguments after the
    /// ones of `call` are the defaults, and `order` gives the argument of
    /// each parameter.
    fn fill_factories(
        &self,
        class: ClassId,
        call: &ast::ExprCall,
        args: &mut [Expr],
        order: Option<&[u32]>,
    ) {
        let given = call.arguments.len();
        let layout = self.init_layout(class);
        let arg = |param: usize| {
            order.map_or(param, |order| {
                *order.get(param).expect("an argument of each parameter") as usize
            })
        };
        let flags = (layout.iter().enumerate())
            .filter(|(_, param)| param.default.is_factory())
            .map(|(i, _)| i);
        for (k, param) in flags.enumerate() {
            let flag = arg(layout.len() + k);
            *args.get_mut(flag).expect("an argument") = Expr::Bool(arg(param) < given);
        }
    }

    /// The first value of the field at `field` of an object of `class`, a
    /// dataclass, which the `__init__` leaves alone. It is the default that
    /// the class holds. A field without a default gets its value from the
    /// `__post_init__`, as [`Self::check_post_init_of`] proves, and no read
    /// sees the first one.
    fn class_value(&self, class: ClassId, field: usize) -> Expr {
        let (var, rep) = {
            let classes = self.classes.borrow();
            let declared = classes.get(class);
            let var = declared.defaults.get(field).copied().flatten();
            (var, declared.fields.get(field).expect("a field").1)
        };
        match var {
            Some(var) => load_global(var, rep),
            None => self.unset(rep),
        }
    }

    /// Checks that the `__post_init__` of `class`, a dataclass, takes the
    /// value of each `InitVar` in its place and has a default for each
    /// other parameter. CPython raises `TypeError` otherwise, and the
    /// checker tests the `__post_init__` of the body alone.
    fn check_post_init_params(&self, class: ClassId) -> Result<(), Error> {
        let Some(post_init) = self.method(class, "__post_init__") else {
            return Ok(());
        };
        let count = self.classes.borrow().get(class).init_vars.len();
        let parameters = &post_init.def.parameters;
        let positional = (parameters.posonlyargs.iter())
            .chain(&parameters.args)
            .skip(1);
        let fits = parameters.vararg.is_none()
            && parameters.kwarg.is_none()
            && positional.clone().count() >= count
            && positional.skip(count).all(|param| param.default.is_some())
            && parameters
                .kwonlyargs
                .iter()
                .all(|param| param.default.is_some());
        if fits {
            return Ok(());
        }
        let def = self.classes.borrow().get(class).def();
        Err(unsupported(
            def,
            "a dataclass whose __post_init__ does not take its InitVars",
        ))
    }

    /// The `InitVar`s of `class`, as [`Declared::init_vars`] says, where
    /// the class has `fields`. The `InitVar`s of the base come first.
    fn declare_init_vars(
        &self,
        class: ClassId,
        fields: &[(String, Rep)],
    ) -> Result<Vec<(String, Rep, Option<VarId>)>, Error> {
        let (def, base, own) = {
            let classes = self.classes.borrow();
            let declared = classes.get(class);
            let base = declared
                .base
                .map(|base| classes.get(base).init_vars.clone());
            (declared.def(), base, declared.own_init_vars.clone())
        };
        let mut init_vars = base.unwrap_or_default();
        // CPython keeps the place of a name that the base declares, with
        // the kind of the subclass.
        for (name, _) in fields {
            if init_vars.iter().any(|(init_var, _, _)| init_var == name) {
                let message = "a field of the name of an InitVar of the base";
                return Err(match find_annotation(def, name) {
                    Some(node) => unsupported(node, message),
                    None => unsupported(&def.name, message),
                });
            }
        }
        for (name, shape) in own {
            let node = annotation_of(def, &name);
            if fields.iter().any(|(field, _)| *field == name)
                || init_vars.iter().any(|(init_var, _, _)| *init_var == name)
            {
                return Err(unsupported(node, "an InitVar of a name of the base"));
            }
            let rep = self
                .rep_of(Some(shape))
                .filter(|rep| *rep != Rep::None)
                .ok_or_else(|| unsupported(node, "an InitVar of this type"))?;
            let default = node
                .value
                .is_some()
                .then(|| self.vars.borrow_mut().add_unnamed(rep));
            init_vars.push((name, rep, default));
        }
        Ok(init_vars)
    }

    /// Checks that the `__post_init__` of `class`, a dataclass, gives a
    /// value to each field with `init=False` and without a default before
    /// a read of the field and before `self` escapes. Without a value, a
    /// read of the field raises `AttributeError` in CPython.
    fn check_post_init_of(&self, class: ClassId) -> Result<(), Error> {
        self.check_post_init_params(class)?;
        let names: Vec<String> = {
            let classes = self.classes.borrow();
            let declared = classes.get(class);
            (self.left_alone(class, false).into_iter())
                .map(|i| declared.fields.get(i).expect("a field").0.clone())
                .collect()
        };
        let Some(first) = names.first() else {
            return Ok(());
        };
        let def = self.classes.borrow().get(class).def();
        let refuse = |name: &str| {
            let (node, path) = (self.ancestors(Some(class)).into_iter())
                .find_map(|(unit, def)| Some((find_annotation(def, name)?.range(), unit.path)))
                .unwrap_or((def.range(), self.context.unit.get().path));
            unsupported(
                &node,
                "a field with init=False and without a default that __post_init__ may leave \
                 without a value",
            )
            .in_file(path)
        };
        let post_init = self.classes.borrow().find_method(class, "__post_init__");
        let Some((owner, post_init)) = post_init else {
            return Err(refuse(first));
        };
        let fields: Vec<String> = {
            let classes = self.classes.borrow();
            (classes.get(class).fields.iter())
                .map(|(name, _)| name.clone())
                .collect()
        };
        let fields: Vec<&str> = fields.iter().map(String::as_str).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let unit = self.classes.borrow().get(owner).unit();
        let unset = unit.name_file(check_post_init(post_init.def, &fields, &names))?;
        match unset.first() {
            Some(name) => Err(refuse(name)),
            None => Ok(()),
        }
    }

    /// The bindings of the checker for the arguments of `call`, with the
    /// index of each parameter in `params`, which pair the name of each
    /// parameter with its kind. The index of the checker may count `self`,
    /// and the name finds the parameter. The checker binds no argument of a
    /// call of an overloaded method, and then a positional argument goes to
    /// the parameter in its place, or to `*args` after the parameters that
    /// a position fills, and a keyword argument to the parameter of its
    /// name, or to `**kwargs` without one. Without `checker`, as in an arm
    /// of a call of a class value, the arguments bind the same way, as
    /// CPython binds them to the `__init__` of the class of the arm.
    fn bindings_by_name(
        &self,
        call: &ast::ExprCall,
        params: &[(&str, ParamKind)],
        checker: bool,
    ) -> Result<Vec<ArgBinding>, Error> {
        let rest = params.iter().position(|(_, kind)| *kind == ParamKind::Args);
        let keywords = params
            .iter()
            .position(|(_, kind)| *kind == ParamKind::Kwargs);
        let checked = match checker {
            true => call_bindings(self.model(), call),
            false => None,
        };
        let Some(bindings) = checked else {
            return call
                .arguments
                .iter_source_order()
                .enumerate()
                .map(|(i, arg)| {
                    let parameter = bound_param(i, &arg, (rest, keywords), |name| {
                        (params.iter())
                            .position(|(param, kind)| kind.takes_name() && *param == name)
                    });
                    let parameter_name = match arg {
                        ast::ArgOrKeyword::Arg(_) => {
                            parameter.and_then(|i| params.get(i)).map(|(name, _)| *name)
                        }
                        ast::ArgOrKeyword::Keyword(keyword) => {
                            keyword.arg.as_ref().map(ast::Identifier::as_str)
                        }
                    };
                    let parameter_name = parameter_name
                        .ok_or_else(|| unsupported(call, "a call with these arguments"))?;
                    Ok(ArgBinding {
                        parameter,
                        parameter_name: Some(parameter_name.to_owned()),
                        parameter_shape: None,
                    })
                })
                .collect();
        };
        Ok(bindings
            .into_iter()
            .map(|binding| ArgBinding {
                parameter: binding.parameter_name.as_deref().and_then(|bound| {
                    (params.iter())
                        .position(|(name, kind)| bound.strip_prefix(kind.prefix()) == Some(*name))
                }),
                parameter_name: binding.parameter_name,
                parameter_shape: None,
            })
            .collect())
    }

    /// The `def` of the `__init__` of `class`, a class of [`Kind::Plain`],
    /// with the function that makes an empty object, calls the `__init__`
    /// with it and the arguments, and returns it. The function has no
    /// frame, and `None` stands for a class without `__init__`.
    pub(super) fn plain_init(&self, class: ClassId) -> Option<(&'a ast::StmtFunctionDef, FuncId)> {
        let init = self.method(class, "__init__")?;
        let (def, method) = (init.def, init.func());
        if let Some(func) = self.classes.borrow().get(class).init {
            return Some((def, func));
        }
        let sig = self.funcs.borrow().get(method).clone();
        let params = sig.params.get(1..).unwrap_or_default().to_vec();
        let mut fills = sig.fills.get(1..).unwrap_or_default().to_vec();
        let object = Rep::Object(class);
        // An exception takes the tuple of the arguments by place after the
        // parameters, and keeps it in `args` before its `__init__` runs.
        let args_tuple =
            (self.is_program_exception(class)).then(|| Rep::Object(self.uniform_copy()));
        let mut reps = params.clone();
        reps.extend(args_tuple);
        fills.extend(args_tuple.map(|_| Fill::Required));
        let local = reps.len();
        let func = self.reserve_with(reps, object, fills, true);
        let self_rep = *sig.params.first().expect("a method has self");
        let args = std::iter::once(widen(param(local, object), self_rep))
            .chain(params.iter().enumerate().map(|(i, rep)| param(i, *rep)))
            .collect();
        let mut body = vec![Stmt::Assign {
            targets: vec![Place::Local(VarId::new(local))],
            value: Expr::Empty(class),
        }];
        if let Some(rep) = args_tuple {
            body.push(self.set_args(class, param(local, object), param(params.len(), rep)));
        }
        body.extend(self.class_values(class, || param(local, object)));
        body.extend([
            Stmt::Expr(generated_call(method, args, Rep::None, Site::NONE)),
            Stmt::Return(Some(param(local, object))),
        ]);
        self.define_with(func, false, &[object], body);
        self.classes.borrow_mut().get_mut(class).init = Some(func);
        Some((def, func))
    }

    /// A new object of `class`, a class without the decorator, whose
    /// `__init__` is the one that the decorator of `owner` writes, with the
    /// arguments of `call`.
    fn inherited_init(
        &self,
        call: &ast::ExprCall,
        (class, owner): (ClassId, ClassId),
        checker: bool,
    ) -> Result<Expr, Error> {
        let mut stmts = Vec::new();
        let object = self.hold(&mut stmts, Expr::Empty(class));
        stmts.extend(self.class_values(class, || read(object)));
        let bindings = self.field_bindings(call, owner, checker)?;
        let init = self.reinit_at(call, owner)?;
        stmts.push(Stmt::Expr(self.call_self(
            call,
            read(object),
            init,
            Some(owner),
            &bindings,
        )?));
        Ok(Expr::block(stmts, read(object)))
    }

    /// The assignment to each field of `object`, a new object of `class`,
    /// that a dataclass of the chain of the class declares and its
    /// `__init__` leaves alone, of the default that the class holds.
    pub(super) fn class_values(&self, class: ClassId, object: impl Fn() -> Expr) -> Vec<Stmt> {
        (self.left_alone(class, true).into_iter())
            .map(|i| Stmt::SetField {
                object: object(),
                class,
                field: u32::try_from(i).expect("a field of a struct"),
                value: self.class_value(class, i),
            })
            .collect()
    }

    /// The function that makes an object of `class`, a dataclass, with the
    /// value of each field in its parameters.
    pub(super) fn class_init(&self, class: ClassId) -> FuncId {
        if let Some(func) = self.classes.borrow().get(class).init {
            return func;
        }
        let InitParams {
            params,
            values,
            init_vars,
        } = self.init_params(class, param);
        let (reps, fills): (Vec<Rep>, _) = (params.into_iter())
            .map(|(rep, default)| (rep, Fill::from(default)))
            .unzip();
        let fields = (values.into_iter().enumerate())
            .map(|(i, value)| value.unwrap_or_else(|| self.class_value(class, i)))
            .collect();
        let new = Expr::New { class, fields };
        let object = || param(reps.len(), Rep::Object(class));
        let body = match self.post_init_call(class, object(), init_vars) {
            None => vec![Stmt::Return(Some(new))],
            Some(call) => vec![
                Stmt::Assign {
                    targets: vec![Place::Local(VarId::new(reps.len()))],
                    value: new,
                },
                Stmt::Expr(call),
                Stmt::Return(Some(object())),
            ],
        };
        // CPython runs the `__init__` or the `__new__` that the class gets
        // in a frame, which counts against the limit of the recursion. Only
        // the call of a factory or of `__post_init__` has a site, where the
        // frame shows in a traceback.
        let locals = [Rep::Object(class)];
        let func = self.reserve_with(reps, Rep::Object(class), fills, true);
        self.define_with(func, true, &locals, body);
        self.classes.borrow_mut().get_mut(class).init = Some(func);
        func
    }

    /// The function that gives the `str`, or the `repr` when `repr` is
    /// `true`, of an object of `class` or `None`. The function has no
    /// frame, and the conversion of the object has the frame of the call.
    pub(super) fn or_none_conversion(&self, class: ClassId, repr: bool) -> Result<FuncId, Error> {
        if let Some(func) = *self.classes.borrow_mut().get_mut(class).or_none(repr) {
            return Ok(func);
        }
        let convert = self.class_conversion(class, repr);
        let param = || param(0, Rep::ObjectOrNone(class));
        let body = vec![Stmt::Return(Some(Expr::IfElse {
            cond: Box::new(Expr::IsNone(Box::new(param()))),
            then: Box::new(Expr::Str("None".to_owned())),
            else_: Box::new(generated_call(
                convert,
                vec![Expr::Narrow {
                    value: Box::new(param()),
                    rep: Rep::Object(class),
                }],
                Rep::Str,
                Site::NONE,
            )),
        }))];
        let func = self.generated(vec![Rep::ObjectOrNone(class)], Rep::Str, body);
        *self.classes.borrow_mut().get_mut(class).or_none(repr) = Some(func);
        Ok(func)
    }

    /// The field at `field` of the object of `class` that the first
    /// parameter of a function of the compiler holds.
    pub(super) fn own_field(&self, class: ClassId, field: u32) -> Expr {
        self.field_at(own(class), class, field as usize)
    }

    /// The field at `field` of `object`, an object of `class`.
    pub(super) fn field_at(&self, object: Expr, class: ClassId, field: usize) -> Expr {
        let rep = self
            .classes
            .borrow()
            .get(class)
            .fields
            .get(field)
            .expect("a field of the class")
            .1;
        Expr::Field {
            object: Box::new(object),
            class,
            field: u32::try_from(field).expect("fewer than 2^32 fields"),
            rep,
        }
    }

    /// Returns `true` if the lowered operands `left` and `right`, each with
    /// its node, may be objects of the same dataclass, `false` otherwise.
    pub(super) fn share_dataclass(
        &self,
        left: &(Expr, &ast::Expr),
        right: &(Expr, &ast::Expr),
    ) -> bool {
        let right = self.dataclasses_of(right);
        self.dataclasses_of(left)
            .iter()
            .any(|class| right.contains(class))
    }

    /// The dataclasses whose objects the lowered `operand`, with its node,
    /// may be.
    fn dataclasses_of(&self, (lowered, node): &(Expr, &ast::Expr)) -> Vec<ClassId> {
        self.dataclasses_in(lowered.rep(), || expr_shape(self.model(), *node))
    }

    /// The dataclasses with an `__eq__` of the decorator whose objects a
    /// value of `rep` may be, where `shape` gives the type of a uniform
    /// value.
    pub(super) fn dataclasses_in(
        &self,
        rep: Rep,
        shape: impl FnOnce() -> Option<Shape>,
    ) -> Vec<ClassId> {
        if !self.classes.borrow().eq_dataclasses {
            return Vec::new();
        }
        match rep {
            Rep::Object(class) | Rep::ObjectOrNone(class) => {
                let mut classes = self.classes.borrow().descendants(class);
                classes.retain(|class| self.eq_owner(*class).is_some());
                classes
            }
            Rep::Uniform => self.uniform_dataclasses(shape()),
            _ => Vec::new(),
        }
    }

    /// The dataclass whose `__eq__` an object of exactly `class` takes,
    /// the first class of its chain whose decorator writes one, and `None`
    /// when the object compares by its identity.
    pub(super) fn eq_owner(&self, class: ClassId) -> Option<ClassId> {
        self.writer(class, "__eq__")
    }

    /// The dataclass of the chain of `class` whose decorator writes the
    /// method `name`, before any body that defines it, and `None` without
    /// one.
    pub(super) fn writer(&self, class: ClassId, name: &str) -> Option<ClassId> {
        match self.classes.borrow().nearest(class, name) {
            Some((class, None)) => Some(class),
            _ => None,
        }
    }

    /// The method `name` of an order of an object of exactly `class`, as
    /// the decorator of a dataclass writes it, and `None` when the object
    /// has no such method. A later round writes its code.
    pub(super) fn order_method(&self, class: ClassId, name: &str) -> Option<FuncId> {
        let op = COMPARE
            .into_iter()
            .find(|op| order_methods(*op).is_some_and(|(method, _)| method == name))?;
        self.writer(class, name)?;
        if let Some(&func) = self.classes.borrow().get(class).orders.get(&op) {
            return Some(func);
        }
        let func = self.reserve(vec![Rep::Object(class), Rep::Uniform], Rep::Uniform);
        (self.classes.borrow_mut().get_mut(class).orders).insert(op, func);
        // The code reads nothing that changes with the classes.
        self.define_later(
            func,
            true,
            |_| (),
            move |this, ()| this.order_body(class, op),
        );
        Some(func)
    }

    /// The code of the method of the order `op` of an object of exactly
    /// `class`, as CPython 3.13 writes it. An object of the same class
    /// compares as a tuple of the fields of the class of
    /// [`Self::writer`] of the method, and any other value gives
    /// `NotImplemented`.
    fn order_body(&self, class: ClassId, op: CmpOp) -> Result<Vec<Stmt>, Error> {
        let name = order_methods(op).expect("an order").0;
        let owner = self.writer(class, name).expect("a class with an order");
        let def = self.classes.borrow().get(owner).def();
        // A subclass puts its own fields after the fields of the owner.
        let fields = self.fields_where(owner, |options| options.compare);
        // The checker rejects an order of tuples whose items may be `None`,
        // so a field that may be `None` goes in the tuple as a uniform value.
        let item_rep = |rep| match rep {
            Rep::StrOrNone | Rep::ObjectOrNone(_) => Rep::Uniform,
            rep => rep,
        };
        let reps = self.field_reps(class);
        let reps = (fields.iter())
            .map(|i| item_rep(*reps.get(*i).expect("a field of the owner")))
            .collect();
        let tuple = self.tuple_class(reps);
        let other = || param(1, Rep::Uniform);
        let theirs = || Expr::AsExact {
            value: Box::new(other()),
            class,
        };
        let items = |object: &dyn Fn() -> Expr| {
            (fields.iter())
                .map(|i| {
                    let value = self.field_at(object(), class, *i);
                    let rep = item_rep(value.rep());
                    self.coerce(value, rep)
                        .expect("a uniform value holds any value")
                })
                .collect()
        };
        let (ours, theirs) = (items(&|| own(class)), items(&theirs));
        let order = self.tuple_order(def, tuple, tuple, op)?;
        let test = generated_call(
            order,
            vec![self.new_tuple(tuple, ours), self.new_tuple(tuple, theirs)],
            Rep::Bool,
            self.dataclass_site(owner, name, 0),
        );
        Ok(vec![
            Stmt::If {
                cond: Expr::IsExact {
                    value: Box::new(other()),
                    class,
                },
                then: vec![Stmt::Return(Some(widen(test, Rep::Uniform)))],
                else_: Vec::new(),
            },
            Stmt::Return(Some(Expr::NotImplemented)),
        ])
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
        (0..self.classes.borrow().list.len()).map(ClassId::new)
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
                found.extend(made.filter(|class| self.is_type_copy(*class)));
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

    /// The dataclasses with an `__eq__` of the decorator that a uniform
    /// value of `shape` may be, in the order of their ids.
    pub(super) fn uniform_dataclasses(&self, shape: Option<Shape>) -> Vec<ClassId> {
        self.uniform_classes(shape, |class| self.eq_owner(class).is_some())
    }

    /// Declares the `__eq__` of each copy of a generic class of the prelude
    /// whose objects the program makes, which two uniform values of the
    /// copy call. Returns `true` if it declares a function, `false` otherwise.
    pub(super) fn declare_copy_eqs(&self) -> bool {
        let mut declared = false;
        for class in self.all_classes() {
            let waits = {
                let classes = self.classes.borrow();
                classes.get(class).copy.is_some()
                    && classes.instantiated.contains(&class)
                    && classes
                        .own_method(class, "__eq__")
                        .is_some_and(|method| method.func.is_none())
            };
            if waits {
                self.method(class, "__eq__");
                declared = true;
            }
        }
        declared
    }

    /// The module of the prelude that defines `class` when it is a generic
    /// class of the prelude, and `None` otherwise.
    pub(super) fn generic_unit(&self, class: &CheckerClass) -> Option<&'a Unit<'a, 'db>> {
        let unit = self.prelude.iter().find(|unit| unit.file == class.file)?;
        unit.classes
            .get(class.name.as_str())?
            .type_params
            .as_ref()?;
        Some(unit)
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

    /// The comparison `c`, with `ops` and the lowered `operands`, where two
    /// operands may be objects of the same dataclass. The `__eq__` of the
    /// class compares them.
    pub(super) fn dataclass_compare(
        &self,
        c: &ast::ExprCompare,
        ops: Vec<CmpOp>,
        operands: Vec<(Expr, &ast::Expr)>,
    ) -> Result<Expr, Error> {
        let what = (
            "a chain of comparisons of dataclasses",
            "an order of objects",
        );
        self.equality(c, (ops, operands), what, |left, right| {
            let theirs = self.dataclasses_of(&right);
            let mut shared = self.dataclasses_of(&left);
            shared.retain(|class| theirs.contains(class));
            self.dataclass_eq(left.0, right.0, shared, self.site(c.range()))
        })
    }

    /// `left == right` at `site`, where both may be objects of the
    /// dataclasses `classes`. The `__eq__` of a class compares two objects
    /// of the class.
    pub(super) fn dataclass_eq(
        &self,
        left: Expr,
        right: Expr,
        classes: Vec<ClassId>,
        site: Site,
    ) -> Result<Expr, Error> {
        if let (Some(a), Some(b)) = (left.rep().class(), right.rep().class())
            && a == b
        {
            // An object may be null, which `__eq__` does not take.
            let rep = Rep::ObjectOrNone(a);
            let coerced = |value| self.coerce(value, rep).expect("an object or None");
            return Ok(generated_call(
                self.eq_or_none(a)?,
                vec![coerced(left), coerced(right)],
                Rep::Bool,
                site,
            ));
        }
        let eqs = classes
            .into_iter()
            .map(|class| Ok((class, self.eq_or_none(class)?)))
            .collect::<Result<_, Error>>()?;
        let uniform = |value| {
            Box::new(
                self.coerce(value, Rep::Uniform)
                    .expect("a uniform value holds any value"),
            )
        };
        Ok(Expr::UniformEq {
            left: uniform(left),
            right: uniform(right),
            eqs,
            site,
        })
    }

    /// The function `__eq__` of an object of exactly `class`, a dataclass,
    /// as CPython 3.13 writes it. Two objects are equal when they are the
    /// same object, or when each field of the class of [`Self::eq_owner`]
    /// is equal in both, in order. Without that class, two objects are
    /// equal when they are the same object.
    fn class_eq(&self, class: ClassId) -> Result<FuncId, Error> {
        if let Some(func) = self.classes.borrow().get(class).eq {
            return Ok(func);
        }
        let object = Rep::Object(class);
        let func = self.reserve(vec![object, object], Rep::Bool);
        // A field may hold an object of the class itself.
        self.classes.borrow_mut().get_mut(class).eq = Some(func);
        let other = || param(1, object);
        let same = Expr::Is(Box::new(own(class)), Box::new(other()));
        let Some(owner) = self.eq_owner(class) else {
            self.define(func, false, vec![Stmt::Return(Some(same))]);
            return Ok(func);
        };
        let site = self.dataclass_site(owner, "__eq__", 0);
        let compared: Vec<(usize, Shape)> = {
            let fields = self.fields_where(owner, |options| options.compare);
            let classes = self.classes.borrow();
            let shapes = &classes.get(owner).shapes;
            (fields.into_iter())
                .map(|i| (i, shapes.get(i).expect("a field").clone()))
                .collect()
        };
        let equal = compared
            .into_iter()
            .map(|(i, shape)| {
                let theirs = self.field_at(other(), class, i);
                let field = u32::try_from(i).expect("fewer than 2^32 fields");
                self.field_eq(self.own_field(class, field), theirs, site, shape)
            })
            .collect::<Result<Vec<_>, Error>>()?
            .into_iter()
            .reduce(|before, eq| Expr::logic(LogicOp::And, before, eq));
        let body = Expr::logic(LogicOp::Or, same, equal.unwrap_or(Expr::Bool(true)));
        self.define(func, true, vec![Stmt::Return(Some(body))]);
        Ok(func)
    }

    /// Whether `ours` and `theirs`, the values of a field of two objects
    /// of a dataclass, are equal, as a `bool`. The field has the type
    /// `shape`, and the code at `site` compares the values.
    fn field_eq(&self, ours: Expr, theirs: Expr, site: Site, shape: Shape) -> Result<Expr, Error> {
        let rep = ours.rep();
        if self.calls_eq(
            (rep, || Some(shape.clone())),
            (rep, || Some(shape.clone())),
            CmpOp::Eq,
        ) {
            return self.special_eq(
                &TextRange::default(),
                CmpOp::Eq,
                (ours, Some(shape.clone())),
                (theirs, Some(shape)),
                site,
            );
        }
        let classes = self.uniform_dataclasses(Some(shape));
        if !classes.is_empty() {
            return self.dataclass_eq(ours, theirs, classes, site);
        }
        // A union compares by the types of its values.
        if matches!(rep, Rep::StrOrNone | Rep::Uniform) {
            let uniform = |value| self.coerce(value, Rep::Uniform).expect("a uniform value");
            return Ok(Expr::Compare(
                Box::new(uniform(ours)),
                vec![(CmpOp::Eq, uniform(theirs))],
            ));
        }
        Ok(Expr::Compare(Box::new(ours), vec![(CmpOp::Eq, theirs)]))
    }

    /// The function that compares two values of `class`, a dataclass, that
    /// may be `None`. A value is equal to `None` when it is `None`, and the
    /// `__eq__` of the class of an object compares it with another object
    /// of the same class. Objects of two classes are equal when they are
    /// the same object, since the `__eq__` of each gives `NotImplemented`.
    /// The function has no frame.
    fn eq_or_none(&self, class: ClassId) -> Result<FuncId, Error> {
        if let Some(func) = self.classes.borrow().get(class).eq_or_none {
            return Ok(func);
        }
        let param = |i| param(i, Rep::ObjectOrNone(class));
        let narrow = |i| Expr::Narrow {
            value: Box::new(param(i)),
            rep: Rep::Object(class),
        };
        let mut body = vec![Stmt::If {
            cond: Expr::logic(
                LogicOp::Or,
                Expr::IsNone(Box::new(param(0))),
                Expr::IsNone(Box::new(param(1))),
            ),
            then: vec![Stmt::Return(Some(Expr::Is(
                Box::new(param(0)),
                Box::new(param(1)),
            )))],
            else_: Vec::new(),
        }];
        let classes = self.descendants(class);
        if let [only] = *classes {
            let eq = self.class_eq(only)?;
            body.push(Stmt::Return(Some(generated_call(
                eq,
                vec![narrow(0), narrow(1)],
                Rep::Bool,
                Site::NONE,
            ))));
        } else {
            let arms = (classes.into_iter())
                .map(|exact| Ok((exact, (exact, self.class_eq(exact)?))))
                .collect::<Result<Vec<_>, Error>>()?;
            body.push(switch(
                || narrow(0),
                arms,
                |(exact, eq), a| {
                    vec![if_exact(
                        || narrow(1),
                        exact,
                        |b| {
                            vec![Stmt::Return(Some(generated_call(
                                eq,
                                vec![a, b],
                                Rep::Bool,
                                Site::NONE,
                            )))]
                        },
                    )]
                },
            ));
            body.push(Stmt::Return(Some(Expr::Is(
                Box::new(param(0)),
                Box::new(param(1)),
            ))));
        }
        let or_none = Rep::ObjectOrNone(class);
        let func = self.generated(vec![or_none, or_none], Rep::Bool, body);
        self.classes.borrow_mut().get_mut(class).eq_or_none = Some(func);
        Ok(func)
    }

    /// The class that `name` stands for when it is the `cls` of the copy
    /// of a `classmethod` that the lowering is in, and `None` otherwise.
    pub(super) fn class_of_cls(&self, name: &ast::ExprName) -> Option<ClassId> {
        let id = name.id.as_str();
        if self.comprehension_var(id).is_some() {
            return None;
        }
        let scope = self.context.scope.borrow();
        let (cls, class) = scope.as_ref()?.cls.as_ref()?;
        (cls == id).then_some(*class)
    }

    /// The reads of `value`, the value of a type, that may raise, in order.
    /// Outside a function, a name that may have no value yet is refused.
    pub(super) fn type_reads(&self, value: &ast::Expr) -> Result<Vec<Stmt>, Error> {
        let in_function =
            (self.context.scope.borrow().as_ref()).is_some_and(|scope| scope.class.is_none());
        let mut reads = Vec::new();
        let is_member = |expr: &ast::Expr| {
            (expr.as_attribute_expr()).is_some_and(|attr| self.module_of(&attr.value).is_some())
        };
        for read in reads_in(value, &is_member) {
            let name = match read {
                ast::Expr::Name(name) => name,
                read => {
                    reads.extend(self.module_type_check(read)?);
                    continue;
                }
            };
            let id = name.id.as_str();
            if self.context.unit.get().names_type_param(name) {
                continue;
            }
            let local = self.local_import(id);
            let module = match &local {
                Some((_, imported)) => matches!(imported, Imported::Module(_)),
                None => self.namespace().borrow().program_import(id).is_some(),
            };
            if module {
                return Err(unsupported(name, "a module in a type"));
            }
            if let Some((binding, _)) = local {
                reads.extend(self.name_check(binding, name)?);
                continue;
            }
            let is_class = self.namespace().borrow().classes.contains_key(id)
                || (self.protocol_of(name)).is_some_and(|class| class.name == id);
            let named = self.resolve(name);
            let what = if self.binds_locally(id) {
                continue;
            } else if is_class {
                "a class in a type before its `class` statement"
            } else if self.is_imported(name) {
                "a name in a type before its import"
            } else if matches!(named, Some(Named::Type { .. })) {
                "a type in a type before its assignment"
            } else if self.global_var(id).is_some() {
                "a variable in a type before its assignment"
            } else {
                continue;
            };
            if self.global_check(name)?.is_none() {
                continue;
            }
            let binding = (named.as_ref())
                .and_then(Named::binding)
                .or_else(|| Some(Binding::Global(self.global_var(id)?.0)));
            match binding {
                Some(binding) if in_function => reads.extend(self.name_check(binding, name)?),
                _ => return Err(unsupported(name, what)),
            }
        }
        Ok(reads)
    }

    /// The check of the annotation of `node`, in the body of a dataclass,
    /// when it is `ClassVar`, `InitVar` or `KW_ONLY` to the checker. The
    /// decorator of CPython 3.14 evaluates the annotations after the body,
    /// and takes one that raises as the annotation of a field. Inside the
    /// brackets, a name without a value does not raise there. An annotation
    /// that raises is refused, and an attribute that the module does not
    /// have yet stops the program.
    fn marker_checks(&self, node: &ast::StmtAnnAssign) -> Result<Vec<Stmt>, Error> {
        if !(self.is_class_var(node) || self.is_init_var(node) || self.is_kw_only(node)) {
            return Ok(Vec::new());
        }
        let refuse = |node: &ast::Expr| unsupported(node, "this annotation in a dataclass");
        let annotation = &*node.annotation;
        let name = match annotation {
            ast::Expr::StringLiteral(string) => {
                string_head(string.value.to_str()).map(|(name, _)| name)
            }
            annotation => (names_in(annotation).first()).map(|name| name.id.as_str()),
        };
        if !name.is_some_and(|name| self.imported_before(name, node.start())) {
            return Err(refuse(annotation));
        }
        let is_attribute = |expr: &ast::Expr| {
            (expr.as_attribute_expr()).is_some_and(|attr| self.module_of(&attr.value).is_some())
        };
        let mut checks = Vec::new();
        for part in reads_in(annotation, &|expr| {
            raises_as_type(expr) || is_attribute(expr)
        }) {
            if raises_as_type(part) {
                return Err(refuse(part));
            }
            let ast::Expr::Attribute(attr) = part else {
                continue;
            };
            let binding = (self.resolve(part).as_ref()).and_then(Named::binding);
            let (Some(binding), ast::Expr::Name(_)) = (binding, &*attr.value) else {
                return Err(refuse(part));
            };
            if let Some((binding, mut check)) = self.read_check(binding, part)? {
                let text = "the decorator of a dataclass reads a class that its module does not \
                            have yet";
                check.error = Undefined::Hinted(Box::new(Hinted {
                    class: Class::Limit,
                    text: Expr::Str(text.to_owned()),
                    hint: None,
                }));
                checks.push(Stmt::Expr(Expr::checked(
                    Some((binding, check)),
                    Expr::None,
                )));
            }
        }
        Ok(checks)
    }

    /// The members of `def` in the order of the class, together with its
    /// methods and its base, `Enum`, `IntEnum`, `StrEnum`, `Flag` or
    /// `IntFlag`, when `def` has the form of an `Enum` that the compiler
    /// takes. `mro` and `checked` are what the checker gives for the class.
    fn enum_members(
        &self,
        def: &'a ast::StmtClassDef,
        mro: &[CheckerClass],
        checked: Option<&[(String, Shape)]>,
    ) -> Result<(Vec<Member>, Vec<Method<'a>>, KnownClass), Error> {
        // The `mro` of an `IntEnum` has `int`, `ReprEnum` and `Enum` after
        // the base, and the one of a `StrEnum` has `str` in place of `int`.
        let known = match mro.get(1).and_then(|base| base.known) {
            Some(KnownClass::Enum) if mro.len() == 3 => Some(KnownClass::Enum),
            Some(KnownClass::Flag) if mro.len() == 4 => Some(KnownClass::Flag),
            Some(known @ (KnownClass::IntEnum | KnownClass::StrEnum | KnownClass::IntFlag)) => {
                Some(known)
            }
            _ => None,
        };
        let known = known.filter(|known| {
            def.type_params.is_none()
                && def.arguments.as_deref().is_some_and(|arguments| {
                    match (&*arguments.args, &*arguments.keywords) {
                        ([base], []) => self.names_known(def, base, *known),
                        _ => false,
                    }
                })
        });
        let Some(known) = known else {
            return Err(unsupported(
                def,
                "a class other than a dataclass or an Enum",
            ));
        };
        let flag = matches!(known, KnownClass::Flag | KnownClass::IntFlag);
        let int = matches!(known, KnownClass::IntEnum | KnownClass::IntFlag);
        let str = known == KnownClass::StrEnum;
        let mut members: Vec<Member> = Vec::new();
        let mut methods = Vec::new();
        let mut greatest: Option<i32> = None;
        for (i, stmt) in def.body.iter().enumerate() {
            let (target, value) = match stmt {
                ast::Stmt::FunctionDef(method) if self.is_overload(method) => continue,
                // The class `Enum` defines the special methods. The
                // `__init__` of an `Enum` gives each member fields.
                ast::Stmt::FunctionDef(method)
                    if is_special(&method.name)
                        && !is_conversion(&method.name)
                        && !(method.name.as_str() == "__init__" && known == KnownClass::Enum) =>
                {
                    return Err(unsupported(method, "a special method in an Enum"));
                }
                // A value of an `IntEnum` or of a `StrEnum` writes itself as
                // an `int` or a `str` wherever the program does not know its
                // class.
                ast::Stmt::FunctionDef(method) if (int || str) && is_special(&method.name) => {
                    let what = match int {
                        true => "a special method in an IntEnum",
                        false => "a special method in a StrEnum",
                    };
                    return Err(unsupported(method, what));
                }
                ast::Stmt::FunctionDef(method) => {
                    self.push_method(&mut methods, method)?;
                    continue;
                }
                _ if is_filler(i, stmt) => continue,
                ast::Stmt::Assign(ast::StmtAssign { targets, value, .. }) => match &**targets {
                    [ast::Expr::Name(target)] if !target.id.starts_with('_') => (target, value),
                    _ => return Err(unsupported(stmt, "this target in an Enum")),
                },
                _ => return Err(unsupported(stmt, "this statement in an Enum")),
            };
            let value = match &**value {
                ast::Expr::Call(call)
                    if call.arguments.is_empty()
                        && self.names_known(def, &call.func, KnownClass::Auto) =>
                {
                    auto_value(call, target.id.as_str(), (str, flag), greatest)?
                }
                // `self.expr` folds the minus of a literal. `StrEnum` takes
                // only a `str`.
                literal if is_int_literal(literal) && !str => self.expr(value)?,
                // `IntEnum` converts a `str` to an `int`.
                literal if literal.is_string_literal_expr() && !int && !flag => self.expr(value)?,
                ast::Expr::Tuple(tuple)
                    if !int
                        && !str
                        && !flag
                        && tuple
                            .elts
                            .iter()
                            .all(|item| is_literal(item) || item.is_string_literal_expr()) =>
                {
                    // The tuple has the class of its type in the program,
                    // whose items may be uniform values.
                    let Some(class) = self
                        .rep_of(expr_shape(self.model(), &**value))
                        .and_then(|rep| self.tuple_object(rep))
                    else {
                        return Err(unsupported(&**value, "a member of an Enum with this value"));
                    };
                    let reps: Vec<Rep> = (self.classes.borrow().get(class).fields.iter())
                        .map(|(_, rep)| *rep)
                        .collect();
                    let fields = (tuple.elts.iter().zip(reps))
                        .map(|(item, rep)| {
                            let item = self.expr(item)?;
                            Ok(self.coerce(item, rep).expect("a literal in its item"))
                        })
                        .collect::<Result<Vec<_>, Error>>()?;
                    self.new_tuple(class, fields)
                }
                _ => return Err(unsupported(&**value, "a member of an Enum with this value")),
            };
            let value = literal_of(value);
            if let Literal::Int(n) = value {
                greatest = Some(greatest.map_or(n, |greatest| greatest.max(n)));
                // The masks of `enum.py` take a negative member as an
                // endless run of bits.
                if flag && n < 0 {
                    return Err(unsupported(stmt, "a negative member of a Flag"));
                }
            }
            if let Some(first) = members.first()
                && first.value.rep() != value.rep()
            {
                return Err(unsupported(stmt, "an Enum with values of two types"));
            }
            if members.iter().any(|member| member.is_named(&target.id)) {
                return Err(unsupported(
                    stmt,
                    "two members of an Enum with the same name",
                ));
            }
            // A later name of a value is another name of the member.
            if let Some(member) = members.iter_mut().find(|member| member.value == value) {
                member.aliases.push(target.id.to_string());
                continue;
            }
            members.push(Member {
                name: target.id.to_string(),
                value,
                aliases: Vec::new(),
            });
        }
        // The checker reasons about another Enum when it computes a value
        // otherwise.
        // The checker has no members for an `Enum` without them.
        let checked = checked.unwrap_or_default();
        let agrees = checked.len() == members.len()
            && (checked.iter().zip(&members)).all(|((name, shape), member)| {
                *name == member.name && agrees(shape, &member.value)
            });
        if !agrees {
            return Err(unsupported(
                def,
                "an Enum whose values the checker computes otherwise",
            ));
        }
        // `_iter_member_` of `enum.py` finds the member of each bit of a
        // value, and a bit that only a member of more bits has gives `None`
        // there, which the prelude does not follow.
        if flag {
            let bits = |single: bool| {
                (members.iter())
                    .filter_map(|member| match member.value {
                        Literal::Int(n) if !single || n.count_ones() == 1 => Some(n),
                        _ => None,
                    })
                    .fold(0, |mask, n| mask | n)
            };
            if bits(false) != bits(true) {
                return Err(unsupported(
                    def,
                    "a Flag with a bit that only a member of more bits has",
                ));
            }
        }
        Ok((members, methods, known))
    }

    /// The bases of `def` without their type arguments and without `Generic`,
    /// which gives an object nothing.
    pub(super) fn bases<'d>(&self, def: &'d ast::StmtClassDef) -> Vec<&'d ast::Expr> {
        (def.bases().iter())
            .map(|base| match base {
                ast::Expr::Subscript(subscript) => &*subscript.value,
                base => base,
            })
            .filter(|base| {
                self.member_before("typing", base, def.start()).as_deref() != Some("Generic")
            })
            .collect()
    }

    /// Returns `true` if `def` names no base, or names `object` alone,
    /// `false` otherwise. `info` is what the checker gives for the class.
    fn has_no_base(&self, def: &ast::StmtClassDef, info: &ClassInfo) -> bool {
        info.mro.len() == 2
            && def.keywords().is_empty()
            && match *self.bases(def) {
                [] => true,
                [base @ ast::Expr::Name(_)] => matches!(
                    expr_shape(self.model(), base),
                    Some(Shape::Class(class)) if class.known == Some(KnownClass::Object)
                ),
                _ => false,
            }
    }

    /// Returns `true` if `expr` reads the class `known` of the standard
    /// library through a name that an import binds before `def`, as `Enum`
    /// or `enum.Enum` does, `false` otherwise.
    fn names_known(&self, def: &ast::StmtClassDef, expr: &ast::Expr, known: KnownClass) -> bool {
        matches!(
            self.imported_shape(def, expr),
            Some(Shape::Class(class)) if class.known == Some(known)
        )
    }

    /// The type of `expr`, when `expr` reads a name that an import binds
    /// before `def`, as `Enum` or `enum.Enum` does, and `None` otherwise.
    fn imported_shape(&self, def: &ast::StmtClassDef, expr: &ast::Expr) -> Option<Shape> {
        let name = match expr {
            ast::Expr::Name(name) => name,
            ast::Expr::Attribute(ast::ExprAttribute { value, .. }) => value.as_name_expr()?,
            _ => return None,
        };
        self.imported_before(name.id.as_str(), def.start())
            .then(|| expr_shape(self.model(), expr))
            .flatten()
    }

    /// The decorator of `def` that is not a marker of `typing`, which has
    /// to be `dataclass`, and `None` when `def` has no other decorator.
    fn dataclass<'d>(&self, def: &'d ast::StmtClassDef) -> Option<&'d ast::Decorator> {
        def.decorator_list
            .iter()
            .find(|decorator| !self.is_class_marker(def, decorator))
    }

    /// Checks that the one decorator of `def` other than the markers of
    /// `typing` is `dataclass`, which the compiler takes without arguments
    /// or with options of [`Options`] that are `True` or `False`, and
    /// returns its options. `None` when `def` has no decorator other than
    /// the markers.
    fn dataclass_decorator(&self, def: &ast::StmtClassDef) -> Result<Option<Options>, Error> {
        let mut decorators = def
            .decorator_list
            .iter()
            .filter(|decorator| !self.is_class_marker(def, decorator));
        let decorator = match (decorators.next(), decorators.next()) {
            (None, _) => return Ok(None),
            (Some(decorator), None) => &decorator.expression,
            _ => return Err(unsupported(def, "a class with these decorators")),
        };
        let (func, arguments) = match decorator {
            ast::Expr::Call(call) => (&*call.func, Some(&call.arguments)),
            func => (func, None),
        };
        if !self.names_dataclass(def, func) {
            return Err(unsupported(decorator, "this decorator of a class"));
        }
        let mut options = Options::default();
        let Some(arguments) = arguments else {
            return Ok(Some(options));
        };
        let refuse = || unsupported(decorator, "a dataclass with these arguments");
        if !arguments.args.is_empty() {
            return Err(refuse());
        }
        for keyword in &arguments.keywords {
            let ast::Expr::BooleanLiteral(value) = &keyword.value else {
                return Err(refuse());
            };
            let option = match keyword.arg.as_ref().map(ast::Identifier::as_str) {
                Some("eq") => &mut options.eq,
                Some("order") => &mut options.order,
                Some("frozen") => &mut options.frozen,
                Some("unsafe_hash") => &mut options.unsafe_hash,
                Some("kw_only") => &mut options.kw_only,
                _ => return Err(refuse()),
            };
            *option = value.value;
        }
        Ok(Some(options))
    }

    /// Checks that `def`, a class with a decorator, with `base` or without
    /// a base, has the form of a dataclass that the compiler takes, and
    /// gives its fields, its `InitVar`s and its methods. `info` is what the
    /// checker gives for the class, and `options` are the options of its
    /// decorator.
    fn dataclass_form(
        &self,
        def: &'a ast::StmtClassDef,
        info: &ClassInfo,
        base: Option<ClassId>,
        options: Options,
    ) -> Result<DataclassForm<'a>, Error> {
        if base.is_none() && !self.has_no_base(def, info) {
            return Err(unsupported(def, "a dataclass with a base"));
        }
        let Some(checked) = &info.dataclass_fields else {
            return Err(unsupported(def, "this class"));
        };
        let mut fields = Vec::new();
        let mut init_vars = Vec::new();
        let mut methods = Vec::new();
        for (i, stmt) in def.body.iter().enumerate() {
            match stmt {
                ast::Stmt::FunctionDef(method) if self.is_overload(method) => {}
                // The decorator writes the special methods, and keeps one
                // that the class defines.
                // The compiler calls no other special method for an operator
                // or a builtin yet, and the decorator keeps an `__init__` of
                // the body, which assigns the fields itself.
                ast::Stmt::FunctionDef(method)
                    if is_special(&method.name)
                        && !COMPILED_SPECIAL.contains(&method.name.as_str())
                        && !PICKLE_SPECIAL.contains(&method.name.as_str())
                        && !is_conversion(&method.name)
                        && method.name.as_str() != "__post_init__" =>
                {
                    return Err(unsupported(method, "this special method in a dataclass"));
                }
                // CPython raises `TypeError` for a `__hash__` of the body.
                ast::Stmt::FunctionDef(method)
                    if method.name.as_str() == "__hash__" && options.unsafe_hash =>
                {
                    return Err(unsupported(
                        method,
                        "a __hash__ in a dataclass with unsafe_hash",
                    ));
                }
                ast::Stmt::FunctionDef(method) => self.push_method(&mut methods, method)?,
                _ if is_filler(i, stmt) => {}
                // CPython keeps the last annotation of a name, with the
                // value of the last assignment.
                ast::Stmt::AnnAssign(node)
                    if let Some(name) = node.target.as_name_expr()
                        && !std::ptr::eq(annotation_of(def, &name.id), node) =>
                {
                    return Err(unsupported(stmt, "a dataclass field annotated twice"));
                }
                // A `ClassVar` gives the class an attribute, not a field, and
                // `KW_ONLY` makes the fields after it keyword-only, which the
                // checker reads.
                ast::Stmt::AnnAssign(node) if self.is_class_var(node) || self.is_kw_only(node) => {}
                ast::Stmt::AnnAssign(
                    node @ ast::StmtAnnAssign {
                        target,
                        simple: true,
                        ..
                    },
                ) => {
                    let ast::Expr::Name(name) = &**target else {
                        return Err(unsupported(stmt, "this statement in a dataclass"));
                    };
                    // The `__init__` of CPython takes `self` and the fields.
                    if name.id.as_str() == "self" {
                        return Err(unsupported(stmt, "a field named self"));
                    }
                    fields.push((name.id.as_str(), self.has_default(node)?));
                    if self.is_init_var(node) {
                        if node
                            .value
                            .as_deref()
                            .is_some_and(|v| self.field_call(v).is_some())
                        {
                            return Err(unsupported(stmt, "an InitVar with field()"));
                        }
                        init_vars.push(name.id.as_str());
                    }
                }
                _ => return Err(unsupported(stmt, "this statement in a dataclass")),
            }
        }
        // The fields of the base come first, and a field that the class
        // declares again keeps its place with the default of the class. A
        // class without a decorator takes the fields of its base.
        let mut merged = {
            let classes = self.classes.borrow();
            (base.into_iter())
                .flat_map(|base| classes.chain(base))
                .find(|class| classes.get(*class).kind.is_dataclass())
                .map(|class| classes.get(class).init_order.clone())
                .unwrap_or_default()
        };
        for (name, default) in &fields {
            merge_field(&mut merged, name, *default);
        }
        // The checker leaves out of the fields an annotation such as
        // `ClassVar`, which the text alone does not tell apart.
        let agrees = checked.len() == merged.len()
            && checked.iter().zip(&merged).all(|(field, (name, default))| {
                field.name == *name && field.has_default == *default
            });
        if !agrees {
            return Err(unsupported(
                def,
                "a dataclass whose fields the checker computes otherwise",
            ));
        }
        let shape = |name: &str| {
            let field = (checked.iter())
                .find(|field| field.name == name)
                .expect("a field that the checker knows");
            (name.to_owned(), field.shape.clone())
        };
        let own = (fields.iter())
            .filter(|(name, _)| !init_vars.contains(name))
            .map(|(name, _)| shape(name))
            .collect();
        let init_vars = init_vars.into_iter().map(shape).collect();
        Ok(DataclassForm {
            checked: own,
            init_vars,
            methods,
            init_order: merged,
        })
    }

    /// The default of the field that `node` declares in the body of a
    /// dataclass, together with its options. A call of `field` of
    /// `dataclasses` gives them by its arguments, and any other value is
    /// the default.
    fn field_spec<'n>(
        &self,
        node: &'n ast::StmtAnnAssign,
    ) -> Result<(Option<&'n ast::Expr>, FieldOptions), Error> {
        let mut options = FieldOptions::default();
        let Some(value) = node.value.as_deref() else {
            return Ok((None, options));
        };
        let Some(call) = self.field_call(value) else {
            return Ok((Some(value), options));
        };
        let refuse = || unsupported(call, "a field with these arguments");
        if !call.arguments.args.is_empty() {
            return Err(refuse());
        }
        let mut default = None;
        for keyword in &call.arguments.keywords {
            let name = keyword.arg.as_ref().map(ast::Identifier::as_str);
            if name == Some("default") {
                default = Some(&keyword.value);
                continue;
            }
            if name == Some("default_factory") {
                let builtin = self.builtin_name(&keyword.value);
                if !matches!(builtin.as_deref(), Some("list" | "dict" | "set")) {
                    return Err(unsupported(
                        &keyword.value,
                        "a default_factory other than list, dict and set",
                    ));
                }
                options.factory = true;
                continue;
            }
            let ast::Expr::BooleanLiteral(flag) = &keyword.value else {
                return Err(refuse());
            };
            let option = match name {
                Some("init") => &mut options.init,
                Some("repr") => &mut options.repr,
                Some("compare") => &mut options.compare,
                // The checker reads `kw_only`, which changes the parameters
                // of the `__init__` alone.
                Some("kw_only") => continue,
                _ => return Err(refuse()),
            };
            *option = flag.value;
        }
        Ok((default, options))
    }

    /// The call of `field` of `dataclasses` that `value` is, through a name
    /// that an import binds before it, and `None` for another value.
    pub(super) fn field_call<'v>(&self, value: &'v ast::Expr) -> Option<&'v ast::ExprCall> {
        let call = value.as_call_expr()?;
        (self
            .member_before("dataclasses", &call.func, value.start())
            .as_deref()
            == Some("field"))
        .then_some(call)
    }

    /// Returns `true` if the `__init__` of a dataclass may leave out the
    /// field that `node` declares, `false` otherwise.
    fn has_default(&self, node: &ast::StmtAnnAssign) -> Result<bool, Error> {
        let (default, options) = self.field_spec(node)?;
        Ok(default.is_some() || options.factory || !options.init)
    }

    /// The name in `module` that the annotation of `node` reads, through a
    /// name that an import binds. A subscript reads the name of its value,
    /// and a string reads the name at its start, which [`string_head`]
    /// finds.
    fn annotation_member(&self, module: &str, node: &ast::StmtAnnAssign) -> Option<String> {
        let annotation = match &*node.annotation {
            ast::Expr::StringLiteral(string) => {
                let (name, attr) = string_head(string.value.to_str())?;
                let (from, member) = self.import_member(name, attr)?;
                return (from == module).then_some(member);
            }
            ast::Expr::Subscript(subscript) => &*subscript.value,
            annotation => annotation,
        };
        Some(self.member_of(module, annotation)?.1)
    }

    /// Returns `true` if the annotation of `node` is `InitVar` of
    /// `dataclasses`, `false` otherwise.
    fn is_init_var(&self, node: &ast::StmtAnnAssign) -> bool {
        self.annotation_member("dataclasses", node).as_deref() == Some("InitVar")
    }

    /// Returns `true` if the annotation of `node` is `KW_ONLY` of
    /// `dataclasses`, `false` otherwise.
    pub(super) fn is_kw_only(&self, node: &ast::StmtAnnAssign) -> bool {
        self.annotation_member("dataclasses", node).as_deref() == Some("KW_ONLY")
    }

    /// Returns `true` if the annotation of `node` is `ClassVar` of
    /// `typing`, `false` otherwise.
    fn is_class_var(&self, node: &ast::StmtAnnAssign) -> bool {
        self.annotation_member("typing", node).as_deref() == Some("ClassVar")
    }

    /// Returns `true` if the one base of `def` is `NamedTuple` of `typing`,
    /// through a name that an import binds before `def`, `false`
    /// otherwise.
    fn is_named_tuple(&self, def: &ast::StmtClassDef) -> bool {
        let ([base], []) = (&*self.bases(def), def.keywords()) else {
            return false;
        };
        self.member_before("typing", base, def.start()).as_deref() == Some("NamedTuple")
    }

    /// Returns `true` if `def` is a `TypedDict`, whose objects are `dict`s,
    /// `false` otherwise. Each base is `TypedDict` or a `TypedDict` that
    /// comes before.
    pub(super) fn is_typed_dict(&self, def: &ast::StmtClassDef) -> bool {
        let bases = self.bases(def);
        !bases.is_empty()
            && bases.iter().all(|base| {
                self.member_before("typing", base, def.start()).as_deref() == Some("TypedDict")
                    || base
                        .as_name_expr()
                        .is_some_and(|name| self.is_typed_dict_name(name.id.as_str()))
            })
    }

    /// Returns `true` if `name` is the global of a `TypedDict`, `false`
    /// otherwise.
    pub(super) fn is_typed_dict_name(&self, name: &str) -> bool {
        let origin = self.origin_of(self.context.unit.get(), name);
        origin.unit.names.borrow().type_forms.get(&origin.name) == Some(&TypeForm::TypedDict)
    }

    /// Declares the global of `def`, a `TypedDict`, which is a type form.
    /// Its body has the annotations of the keys alone, and a docstring.
    pub(super) fn declare_typed_dict(&self, def: &'a ast::StmtClassDef) -> Result<(), Error> {
        check_type_params(def.type_params.as_deref())?;
        if let Some(decorator) = def.decorator_list.first() {
            return Err(unsupported(decorator, "this decorator of a class"));
        }
        let keywords = def.arguments.as_deref().map_or(&[][..], |a| &a.keywords);
        if let Some(keyword) = keywords
            .iter()
            .find(|keyword| keyword.arg.as_deref() != Some("total"))
        {
            return Err(unsupported(keyword, "this keyword of a TypedDict"));
        }
        for (i, stmt) in def.body.iter().enumerate() {
            match stmt {
                ast::Stmt::AnnAssign(ann) if ann.value.is_none() && ann.target.is_name_expr() => {}
                ast::Stmt::Expr(e) if i == 0 && e.value.is_string_literal_expr() => {}
                ast::Stmt::Pass(_) => {}
                _ => return Err(unsupported(stmt, "this statement in a TypedDict")),
            }
        }
        let name = def.name.as_str();
        self.declare_var(name, Rep::Object(self.type_class()), def)?;
        (self.namespace().borrow_mut().type_forms).insert(name.to_owned(), TypeForm::TypedDict);
        Ok(())
    }

    /// The `class` statement of `def`, a `TypedDict`, which evaluates its
    /// bases and then gives its global a value.
    pub(super) fn typed_dict_stmt(&self, def: &ast::StmtClassDef) -> Result<Option<Stmt>, Error> {
        if self.context.scope.borrow().is_some() {
            return Err(unsupported(def, "a class in a function"));
        }
        let bases = self.bases(def);
        for base in bases.into_iter().filter_map(ast::Expr::as_name_expr) {
            if matches!(self.resolve(base), Some(Named::Type { .. }))
                && self.global_check(base)?.is_some()
            {
                return Err(unsupported(
                    base,
                    "a TypedDict before its `class` statement",
                ));
            }
        }
        let reads = self.base_reads(def, Vec::new())?;
        let name = def.name.as_str();
        let type_rep = Rep::Object(self.type_class());
        let place = match self.find_var(name) {
            Some((place, rep)) if rep == type_rep && self.is_typed_dict_name(name) => place,
            _ => return Err(unsupported(def, "a class in an if or a while")),
        };
        // No class has the id -1, and no id lies between -1 and -2, so the
        // `TypedDict` is no subclass of a class of the program.
        let args = [
            Expr::Str(name.to_owned()),
            Expr::Str(self.context.unit.get().name().to_owned()),
            Expr::Int(-1),
            Expr::Int(-2),
        ];
        let class = self.prelude_class_named("type", "TypedDictType");
        let value = self.new_copy(class, args.into(), Site::NONE);
        Ok(Some(Stmt::Assign {
            targets: vec![place],
            value: Expr::block(reads, widen(value, type_rep)),
        }))
    }

    /// Checks that `def`, a class with the base `NamedTuple`, has the form
    /// that the compiler takes, and gives the name and the type of each
    /// field of its body, together with its methods. The checker rejects a
    /// field that starts with `_` and a field without a default after one
    /// with a default.
    fn named_tuple_form(
        &self,
        def: &'a ast::StmtClassDef,
    ) -> Result<(Checked, Vec<Method<'a>>), Error> {
        let mut fields = Vec::new();
        let mut methods = Vec::new();
        for (i, stmt) in def.body.iter().enumerate() {
            match stmt {
                ast::Stmt::FunctionDef(method) if self.is_overload(method) => {}
                // The class `tuple` defines the special methods.
                ast::Stmt::FunctionDef(method)
                    if is_special(&method.name) && !is_conversion(&method.name) =>
                {
                    return Err(unsupported(method, "a special method in a NamedTuple"));
                }
                ast::Stmt::FunctionDef(method) => self.push_method(&mut methods, method)?,
                _ if is_filler(i, stmt) => {}
                ast::Stmt::AnnAssign(
                    node @ ast::StmtAnnAssign {
                        target,
                        simple: true,
                        ..
                    },
                ) => {
                    let ast::Expr::Name(name) = &**target else {
                        return Err(unsupported(stmt, "this statement in a NamedTuple"));
                    };
                    let shape = declared_shape(self.model(), node)
                        .ok_or_else(|| unsupported(node, "a field of this type"))?;
                    fields.push((name.id.to_string(), shape));
                }
                _ => return Err(unsupported(stmt, "this statement in a NamedTuple")),
            }
        }
        Ok((fields, methods))
    }

    /// The `class` statement of `base` and of each class that it descends
    /// from, with its file, from the first one, and none without a base.
    fn ancestors(&self, base: Option<ClassId>) -> Vec<(&'a Unit<'a, 'db>, &'a ast::StmtClassDef)> {
        let classes = self.classes.borrow();
        let mut ancestors: Vec<_> = base
            .into_iter()
            .flat_map(|base| classes.chain(base))
            .map(|class| classes.get(class))
            .map(|class| (class.unit(), class.def()))
            .collect();
        ancestors.reverse();
        ancestors
    }

    /// The class of the program that `def` extends, when its one base reads
    /// such a class, by its name or through its module, and `None`
    /// otherwise. `info` is what the checker gives for the class, and
    /// `options` are the options of a dataclass, and `None` stands for a
    /// class without a decorator. A dataclass extends a dataclass, frozen as
    /// it is, or a class without a decorator and without fields. A class
    /// without a decorator extends another one, or a dataclass that is not
    /// frozen.
    fn program_base(
        &self,
        def: &ast::StmtClassDef,
        info: &ClassInfo,
        options: Option<Options>,
    ) -> Result<Option<ClassId>, Error> {
        self.check_protocol_bases(def, &info.mro)?;
        let ([name], []) = (&*self.bases(def), def.keywords()) else {
            return Ok(None);
        };
        let name = *name;
        if !name.is_name_expr() && self.class_named(name).is_none() {
            return Ok(None);
        }
        // A class of `exceptions.py` is a base through its copy. The
        // `__init__` of a dataclass would not fill `args` as CPython does.
        if let Some(copy) = info.mro.get(1).and_then(|class| self.exception_copy(class)) {
            return match options {
                None => Ok(Some(copy)),
                Some(_) => Err(unsupported(name, "an exception as the base of a dataclass")),
            };
        }
        let classes = self.classes.borrow();
        let Some(&base) = info.mro.get(1).and_then(|class| classes.ids.get(class)) else {
            return Ok(None);
        };
        // The `__init__` of a dataclass assigns no field of a base without
        // the decorator.
        let without_fields = classes.chain(base).all(|class| {
            let declared = classes.get(class);
            declared.kind == Kind::Plain
                && declared.checked.is_empty()
                && declared.implicit.is_empty()
        });
        match (classes.get(base).kind, options) {
            (Kind::Plain, None) => Ok(Some(base)),
            (Kind::Dataclass(theirs), Some(ours)) if theirs.frozen == ours.frozen => Ok(Some(base)),
            (Kind::Enum, _) => Err(unsupported(name, "an Enum as a base")),
            (Kind::NamedTuple, _) => Err(unsupported(name, "a NamedTuple as a base")),
            (Kind::Tuple, _) => unreachable!("the class of a tuple has no class of the checker"),
            (Kind::Dataclass(theirs), None) if !theirs.frozen => Ok(Some(base)),
            // The `__setattr__` of a frozen dataclass lets a subclass assign
            // a name other than a field.
            (Kind::Dataclass(_), None) => Err(unsupported(
                name,
                "a frozen dataclass as the base of a class without a decorator",
            )),
            (Kind::Plain, Some(_)) if without_fields => Ok(Some(base)),
            (Kind::Plain, Some(_)) => Err(unsupported(
                name,
                "a class without a decorator with fields as the base of a dataclass",
            )),
            // The checker rejects such a base, which raises `TypeError`.
            (Kind::Dataclass(_), Some(_)) => Err(unsupported(
                name,
                "a dataclass with a base that is frozen otherwise",
            )),
        }
    }

    /// The fields and the methods of `def`, a class without a decorator,
    /// with `base` or without a base. `info` is what the checker gives for
    /// the class. A field has an annotation in the body of the class or of
    /// a class that it descends from, or a method assigns it on `self`.
    fn plain_form(
        &self,
        def: &'a ast::StmtClassDef,
        info: &ClassInfo,
        base: Option<ClassId>,
    ) -> Result<PlainForm<'a>, Error> {
        let mut checked = Vec::new();
        let mut methods: Vec<Method> = Vec::new();
        for (i, stmt) in def.body.iter().enumerate() {
            match stmt {
                _ if is_filler(i, stmt) => {}
                // A `ClassVar` without a value declares an attribute of the
                // class, which no object holds.
                ast::Stmt::AnnAssign(node) if node.value.is_none() && self.is_class_var(node) => {}
                ast::Stmt::AnnAssign(
                    field @ ast::StmtAnnAssign {
                        target,
                        value: None,
                        simple: true,
                        ..
                    },
                ) if target.is_name_expr() => {
                    let name = target.as_name_expr().expect("a name").id.to_string();
                    let shape = declared_shape(self.model(), field)
                        .ok_or_else(|| unsupported(stmt, "a field of this type"))?;
                    checked.push((name, shape));
                }
                // An annotation with a value gives the class an attribute,
                // and it also declares a field when a method assigns the
                // name on `self`.
                ast::Stmt::AnnAssign(
                    field @ ast::StmtAnnAssign {
                        target,
                        value: Some(_),
                        simple: true,
                        ..
                    },
                ) if target.is_name_expr() => {
                    let name = target.as_name_expr().expect("a name").id.to_string();
                    if info
                        .instance_attributes
                        .iter()
                        .any(|attribute| attribute.name == name)
                    {
                        let shape = declared_shape(self.model(), field)
                            .ok_or_else(|| unsupported(stmt, "a field of this type"))?;
                        checked.push((name, shape));
                    }
                }
                // An assignment without an annotation gives the class an
                // attribute, and the checker gives the type of a field when
                // a method assigns the name on `self`.
                ast::Stmt::Assign(node) if matches!(&*node.targets, [ast::Expr::Name(_)]) => {}
                ast::Stmt::FunctionDef(method) if self.is_overload(method) => {}
                // The compiler calls no special method other than `__init__`
                // for an operator or a builtin yet. The prelude calls the
                // special methods that it declares by their names.
                ast::Stmt::FunctionDef(method)
                    if is_special(&method.name)
                        && !self.in_prelude()
                        && method.name.as_str() != "__init__"
                        && !COMPILED_SPECIAL.contains(&method.name.as_str())
                        && !PICKLE_SPECIAL.contains(&method.name.as_str())
                        && !is_conversion(&method.name) =>
                {
                    return Err(unsupported(method, "this special method"));
                }
                ast::Stmt::FunctionDef(method) => self.push_method(&mut methods, method)?,
                stmt if runs_in_body(stmt) => {
                    let mut names = changed_names(stmt).into_iter();
                    if let Some(name) = names.find(|name| is_special(&name.id)) {
                        return Err(unsupported(name, "this name in a class"));
                    }
                }
                _ => return Err(unsupported(stmt, "this statement in a class")),
            }
        }
        // The fields of the classes that the class descends from come
        // first.
        let mut fields: Vec<String> = Vec::new();
        let add = |fields: &mut Vec<String>, name: &str| {
            if !fields.iter().any(|field| field == name) {
                fields.push(name.to_owned());
            }
        };
        let (ancestors, base_escapes) = {
            let classes = self.classes.borrow();
            let chain: Vec<_> = base
                .into_iter()
                .flat_map(|base| classes.chain(base))
                .map(|class| {
                    let declared = classes.get(class);
                    (declared.checked.clone(), declared.implicit.clone())
                })
                .collect();
            let escapes = base.is_some_and(|base| classes.get(base).init_escapes);
            (chain.into_iter().rev().collect::<Vec<_>>(), escapes)
        };
        for (checked, implicit) in ancestors {
            for (name, _) in checked {
                add(&mut fields, &name);
            }
            for field in implicit {
                add(&mut fields, &field.name);
            }
        }
        let inherited = fields.len();
        for (name, _) in &checked {
            add(&mut fields, name);
        }
        // An assignment to a `property` on `self` calls its setter.
        let property = |name: &str| {
            let classes = self.classes.borrow();
            (methods
                .iter()
                .find(|method| method.def.name.as_str() == name))
            .copied()
            .or_else(|| Some(classes.find_method(base?, name)?.1))
            .is_some_and(|method| method.kind == MethodKind::Property)
        };
        let mut implicit = Vec::new();
        for attribute in &info.instance_attributes {
            if fields.contains(&attribute.name) || property(&attribute.name) {
                continue;
            }
            let range = first_assignment(&methods, &attribute.name).unwrap_or(def.name.range());
            fields.push(attribute.name.clone());
            implicit.push(Implicit {
                name: attribute.name.clone(),
                shape: attribute.shape.clone(),
                range,
                path: self.context.unit.get().path,
            });
        }
        // The setter of the class, or of the nearest class in the chain
        // with a getter of the name.
        let setters = |name: &str| {
            let classes = self.classes.borrow();
            let own = methods
                .iter()
                .find(|method| method.def.name.as_str() == name);
            if let Some(method) = own {
                return Some((self.context.unit.get().path, method.setter()?.def));
            }
            let (owner, _) = classes.find_method(base?, name)?;
            let setter = classes.own_setter(owner, name)?;
            Some((classes.get(owner).unit().path, setter.def))
        };
        let fields: Vec<&str> = fields.iter().map(String::as_str).collect();
        let init = methods
            .iter()
            .find(|method| method.def.name.as_str() == "__init__");
        // The `__init__` of `object` assigns nothing and lets nothing
        // escape.
        let given: Vec<&str> = {
            let classes = self.classes.borrow();
            let defs: Vec<_> = (base.into_iter().flat_map(|base| classes.chain(base)))
                .filter_map(|class| classes.get(class).statement)
                .chain([def])
                .collect();
            let gives = |name: &str| {
                defs.iter().any(|def| {
                    body_attribute(def, name).is_some() && statement_name(def, name).is_none()
                })
            };
            (fields.iter().copied())
                .filter(|name| gives(name))
                .collect()
        };
        let base = Base {
            fields: fields.get(..inherited).unwrap_or_default(),
            given: &given,
            escapes: base_escapes,
        };
        // A class without `__init__` takes the one of its base, which
        // assigns the fields of the base alone.
        let init = match init {
            Some(init) => check_init(init.def, &fields, base, &setters)?,
            None => {
                let own = fields.get(inherited..).unwrap_or_default();
                Init {
                    escapes: base_escapes,
                    unset: own.iter().map(|name| (*name).to_owned()).collect(),
                    calls: Vec::new(),
                }
            }
        };
        Ok(PlainForm {
            checked,
            implicit,
            methods,
            escapes: init.escapes,
            unset: init.unset,
            calls: InitCalls {
                calls: init.calls,
                fields: fields.iter().map(|name| (*name).to_owned()).collect(),
                given: given.iter().map(|name| (*name).to_owned()).collect(),
            },
        })
    }

    /// Returns `true` if `decorator` of `def` is a marker of `typing`,
    /// `unique` of `enum` or the `global_enum` of a class of the prelude,
    /// `false` otherwise.
    fn is_class_marker(&self, def: &ast::StmtClassDef, decorator: &ast::Decorator) -> bool {
        self.is_marker(decorator)
            || self.is_unique(def, decorator)
            || self.is_global_enum(decorator)
    }

    /// Returns `true` if `decorator` of a class of the prelude is
    /// `global_enum` of `enum`, which gives each member the `repr` of a
    /// global of the module, `false` otherwise.
    pub(super) fn is_global_enum(&self, decorator: &ast::Decorator) -> bool {
        self.in_prelude()
            && matches!(&decorator.expression, ast::Expr::Name(name)
                if name.id.as_str() == "global_enum" && self.prelude_imports("enum", "global_enum"))
    }

    /// Returns `true` if `decorator` of `def` is `unique` of `enum`, which
    /// raises for an `Enum` with an alias, `false` otherwise.
    pub(super) fn is_unique(&self, def: &ast::StmtClassDef, decorator: &ast::Decorator) -> bool {
        matches!(
            self.imported_shape(def, &decorator.expression),
            Some(Shape::Function(func))
                if func.name == "unique"
                    && is_module(self.model().db(), func.file, KnownModule::Enum)
        )
    }

    /// Returns `true` if `expr` reads the function `dataclass` of the
    /// standard library through a name that an import binds before `def`,
    /// as `dataclass` or `dataclasses.dataclass` does, `false` otherwise.
    fn names_dataclass(&self, def: &ast::StmtClassDef, expr: &ast::Expr) -> bool {
        matches!(
            self.imported_shape(def, expr),
            Some(Shape::Function(func))
                if func.name == "dataclass"
                    && is_module(self.model().db(), func.file, KnownModule::Dataclasses)
        )
    }
}

/// `object`, the object of an attribute, which gives a null for a `None` that
/// a call put in its place after the test of the type. The attribute raises
/// the `AttributeError` of CPython for the null.
fn or_null(mut object: Expr) -> Expr {
    let result = object.result_mut();
    if let Expr::Expect { value, rep, .. } = result
        && let (Rep::Uniform | Rep::ObjectOrNone(_), Rep::Object(class)) = (value.rep(), *rep)
    {
        let value = if value.rep() == Rep::ObjectOrNone(class) {
            std::mem::replace(&mut **value, Expr::None)
        } else {
            *rep = Rep::ObjectOrNone(class);
            std::mem::replace(result, Expr::None)
        };
        *result = Expr::Narrow {
            value: Box::new(value),
            rep: Rep::Object(class),
        };
    }
    object
}

impl Lowering<'_, '_> {
    /// Returns `true` if an import in the code of the module, out of any
    /// `if` or `while`, binds `name` before `start`, `false` otherwise. A
    /// `class` statement or a decorator reads the name when it runs, and
    /// the read raises `NameError` before the import. No other statement
    /// binds a name of an import. An import of a function hides the name.
    pub(super) fn imported_before(&self, name: &str, start: TextSize) -> bool {
        self.local_import(name).is_none()
            && (self.context.unit.get().imported.get(name)).is_some_and(|end| *end <= start)
    }

    /// Returns `true` if a statement of the code of the module, out of any
    /// `if` or `while`, binds `name` before `start`, `false` otherwise. The
    /// module runs each such statement before the code at `start`, and no
    /// statement takes the value of a name away.
    pub(super) fn bound_before(&self, name: &str, start: TextSize) -> bool {
        self.context
            .unit
            .get()
            .bound
            .get(name)
            .is_some_and(|end| *end <= start)
    }
}

/// Returns `true` if `expr`, a type to the checker, raises `TypeError`
/// when CPython evaluates it, `false` otherwise. These builtins take no
/// brackets, and `|` takes no string and no two `None`.
fn raises_as_type(expr: &ast::Expr) -> bool {
    match expr {
        ast::Expr::Subscript(subscript) => (subscript.value.as_name_expr()).is_some_and(|name| {
            ["filter", "map", "reversed", "slice", "zip"].contains(&name.id.as_str())
        }),
        ast::Expr::BinOp(op) => {
            op.left.is_string_literal_expr()
                || op.right.is_string_literal_expr()
                || op.left.is_none_literal_expr() && op.right.is_none_literal_expr()
        }
        _ => false,
    }
}

/// The attributes that each assignment or `del` of `suite` assigns or
/// deletes, in the functions and the classes of `suite` too.
fn written_attributes(suite: &[ast::Stmt]) -> Vec<&ast::ExprAttribute> {
    struct Writes<'a>(Vec<&'a ast::ExprAttribute>);
    impl<'a> Visitor<'a> for Writes<'a> {
        fn visit_expr(&mut self, expr: &'a ast::Expr) {
            if let ast::Expr::Attribute(attr) = expr
                && (attr.ctx.is_store() || attr.ctx.is_del())
            {
                self.0.push(attr);
            }
            walk_expr(self, expr);
        }
    }
    let mut writes = Writes(Vec::new());
    writes.visit_body(suite);
    writes.0
}

/// The type of the value that `stmt`, a statement of the body of a class,
/// gives `name`, one of its [`attribute_names`], by `model`, the types of
/// its file. An assignment without an annotation takes the type of its
/// value.
fn attribute_shape(model: &SemanticModel, stmt: &ast::Stmt, name: &ast::ExprName) -> Option<Shape> {
    match stmt {
        ast::Stmt::AnnAssign(node) => declared_shape(model, node),
        ast::Stmt::Assign(node)
            if (node.targets.iter()).any(|target| target.range() == name.range()) =>
        {
            expr_shape(model, &*node.value)
        }
        _ => expr_shape(model, name),
    }
}

/// The types of the values that the body of `def` gives the attribute
/// `name`, without the literals, by `model`, the types of its file.
fn body_shapes(model: &SemanticModel, def: &ast::StmtClassDef, name: &str) -> Vec<Option<Shape>> {
    let mut shapes = Vec::new();
    for stmt in &def.body {
        for bound in (attribute_names(stmt).into_iter()).filter(|bound| bound.id == name) {
            match attribute_shape(model, stmt, bound) {
                Some(Shape::Union(members)) => {
                    shapes.extend(members.iter().map(|shape| Some(without_literals(shape))));
                }
                shape => shapes.push(shape.as_ref().map(without_literals)),
            }
        }
    }
    shapes
}

/// The name `name` that a statement of the body of `def` binds or deletes,
/// other than an assignment to the name alone.
fn statement_name<'d>(def: &'d ast::StmtClassDef, name: &str) -> Option<&'d ast::ExprName> {
    (def.body.iter())
        .filter(|stmt| match stmt {
            ast::Stmt::AnnAssign(_) => false,
            ast::Stmt::Assign(a) => !matches!(&*a.targets, [ast::Expr::Name(_)]),
            _ => true,
        })
        .flat_map(changed_names)
        .find(|changed| changed.id == name)
}

/// The first statement of the body of `def` that gives the class the
/// attribute `name`, and the name there.
fn body_attribute<'d>(
    def: &'d ast::StmtClassDef,
    name: &str,
) -> Option<(&'d ast::Stmt, &'d ast::ExprName)> {
    (def.body.iter()).find_map(|stmt| {
        let mut names = attribute_names(stmt).into_iter();
        Some((stmt, names.find(|bound| bound.id == name)?))
    })
}

/// The end of the first statement of `suite` that binds each name, out of
/// any `if` or `while`, first for the imports alone and then for every
/// statement.
pub(super) fn first_bindings(
    suite: &[ast::Stmt],
) -> (HashMap<&str, TextSize>, HashMap<&str, TextSize>) {
    let (mut imported, mut bound) = (HashMap::new(), HashMap::new());
    for stmt in suite {
        let mut names = Vec::new();
        match stmt {
            ast::Stmt::FunctionDef(def) => names.push(def.name.as_str()),
            ast::Stmt::ClassDef(def) => names.push(def.name.as_str()),
            ast::Stmt::Assign(a) => names.extend(a.targets.iter().filter_map(name_of)),
            ast::Stmt::AnnAssign(a) if a.value.is_some() => names.extend(name_of(&a.target)),
            ast::Stmt::AugAssign(a) => names.extend(name_of(&a.target)),
            ast::Stmt::Import(ast::StmtImport { names: aliases, .. })
            | ast::Stmt::ImportFrom(ast::StmtImportFrom { names: aliases, .. }) => {
                names.extend(aliases.iter().map(imported_name));
            }
            _ => {}
        }
        let import = matches!(stmt, ast::Stmt::Import(_) | ast::Stmt::ImportFrom(_));
        for name in names {
            if import {
                imported.entry(name).or_insert(stmt.end());
            }
            bound.entry(name).or_insert(stmt.end());
        }
    }
    (imported, bound)
}

/// The name that `target` binds when it is a plain name.
fn name_of(target: &ast::Expr) -> Option<&str> {
    match target {
        ast::Expr::Name(name) => Some(name.id.as_str()),
        _ => None,
    }
}

/// Adds the field `name` to `fields`, the name of each field of a dataclass
/// with whether it has a default. A field that `fields` has keeps its
/// place and takes the default.
fn merge_field<'n>(fields: &mut Vec<(&'n str, bool)>, name: &'n str, default: bool) {
    match fields.iter_mut().find(|(field, _)| *field == name) {
        Some(field) => field.1 = default,
        None => fields.push((name, default)),
    }
}

/// The special methods that only `copy` and `pickle` call. A program
/// cannot import either module, so each one is a plain method.
const PICKLE_SPECIAL: &[&str] = &[
    "__copy__",
    "__deepcopy__",
    "__getnewargs__",
    "__getnewargs_ex__",
    "__getstate__",
    "__reduce__",
    "__reduce_ex__",
    "__setstate__",
];

/// The special methods other than `__init__`, `__str__` and `__repr__`
/// that an operator or a builtin calls.
pub(super) const COMPILED_SPECIAL: &[&str] = &[
    "__eq__",
    "__ne__",
    "__lt__",
    "__le__",
    "__gt__",
    "__ge__",
    "__add__",
    "__radd__",
    "__sub__",
    "__rsub__",
    "__mul__",
    "__rmul__",
    "__truediv__",
    "__rtruediv__",
    "__floordiv__",
    "__rfloordiv__",
    "__mod__",
    "__rmod__",
    "__pow__",
    "__rpow__",
    "__or__",
    "__ror__",
    "__and__",
    "__rand__",
    "__xor__",
    "__rxor__",
    "__matmul__",
    "__rmatmul__",
    "__lshift__",
    "__rlshift__",
    "__rshift__",
    "__rrshift__",
    "__neg__",
    "__pos__",
    "__invert__",
    "__abs__",
    "__index__",
    "__int__",
    "__float__",
    "__len__",
    "__bool__",
    "__hash__",
    "__contains__",
    "__getitem__",
    "__setitem__",
    "__iadd__",
    "__isub__",
    "__imul__",
    "__itruediv__",
    "__ifloordiv__",
    "__imod__",
    "__ipow__",
    "__ior__",
    "__iand__",
    "__ixor__",
    "__imatmul__",
    "__ilshift__",
    "__irshift__",
    "__call__",
    "__round__",
    "__reversed__",
    "__iter__",
    "__next__",
    "__delitem__",
    "__enter__",
    "__exit__",
];

/// Returns `true` if `name` is the name of a special method, as `__eq__`
/// is, `false` otherwise.
pub(super) fn is_special(name: &str) -> bool {
    name.len() > 4 && name.starts_with("__") && name.ends_with("__")
}

/// Returns `true` if `name` is `__str__`, `__repr__` or `__format__`, the
/// methods that give the text of an object, `false` otherwise.
fn is_conversion(name: &str) -> bool {
    matches!(name, "__str__" | "__repr__" | "__format__")
}

/// The object in the first parameter of a function of the compiler for an
/// object of `class`.
fn own(class: ClassId) -> Expr {
    param(0, Rep::Object(class))
}

/// `object`, an object of a class, as a value of `rep`, an object of the
/// class or of a class that it descends from.
pub(super) fn widen(object: Expr, rep: Rep) -> Expr {
    if object.rep() == rep {
        return object;
    }
    Expr::Widen {
        value: Box::new(object),
        rep,
    }
}

/// The value of each `return` of `def` that has one.
pub(super) fn return_values(def: &ast::StmtFunctionDef) -> Vec<&ast::Expr> {
    let mut returns = ReturnStatementVisitor::default();
    returns.visit_body(&def.body);
    (returns.returns.into_iter())
        .filter_map(|ret| ret.value.as_deref())
        .collect()
}

/// The value of the global `var`, of `rep`.
pub(super) fn load_global(var: VarId, rep: Rep) -> Expr {
    Expr::Load {
        place: Place::Global(var),
        rep,
        check: None,
    }
}

/// The parameter at `i` of a function of the compiler, a value of `rep`.
pub(super) fn param(i: usize, rep: Rep) -> Expr {
    Expr::Load {
        place: Place::Local(VarId::new(i)),
        rep,
        check: None,
    }
}

/// The call of `func`, a function of the compiler, with `args`, which
/// gives a value of `rep` and raises at `site`.
pub(super) fn generated_call(func: FuncId, args: Vec<Expr>, rep: Rep, site: Site) -> Expr {
    Expr::Call {
        func,
        args,
        order: None,
        rep,
        site: Some(site),
        check: None,
    }
}

/// The [`Stmt::Switch`] of one arm that runs `then` when the class of
/// `value()` is exactly `class`. `then` takes the value as an object of
/// `class`.
pub(super) fn if_exact(
    value: impl Fn() -> Expr,
    class: ClassId,
    then: impl FnOnce(Expr) -> Vec<Stmt>,
) -> Stmt {
    switch(value, [(class, then)], |then, object| then(object))
}

/// The [`Stmt::Switch`] on `value()` with an arm for each class of
/// `arms`. `arm` makes the code of an arm from what `arms` holds beside the
/// class and the value as an object of the class.
pub(super) fn switch<T>(
    value: impl Fn() -> Expr,
    arms: impl IntoIterator<Item = (ClassId, T)>,
    mut arm: impl FnMut(T, Expr) -> Vec<Stmt>,
) -> Stmt {
    let Ok(stmt) = try_switch(value, arms, |item, object| {
        Ok::<_, Infallible>(arm(item, object))
    });
    stmt
}

/// The statement that runs `then` when the field at `field` of `object`,
/// an object of `class`, has a value, and `else_` otherwise.
fn if_has_value(
    object: Expr,
    (class, field): (ClassId, u32),
    then: Vec<Stmt>,
    else_: Vec<Stmt>,
) -> Stmt {
    Stmt::If {
        cond: Expr::HasValue {
            object: Box::new(object),
            class,
            field,
        },
        then,
        else_,
    }
}

/// [`switch`] with an `arm` that may fail.
pub(super) fn try_switch<T, E>(
    value: impl Fn() -> Expr,
    arms: impl IntoIterator<Item = (ClassId, T)>,
    mut arm: impl FnMut(T, Expr) -> Result<Vec<Stmt>, E>,
) -> Result<Stmt, E> {
    let arms = (arms.into_iter())
        .map(|(class, item)| {
            let object = Expr::AsExact {
                value: Box::new(value()),
                class,
            };
            Ok((class, arm(item, object)?))
        })
        .collect::<Result<_, E>>()?;
    Ok(Stmt::Switch {
        value: value(),
        arms,
        complete: false,
    })
}

/// The path of the module `reprlib` of CPython 3.13 on Linux.
const REPRLIB: &str = crate::cpython::lib_path!("reprlib.py");

/// The path of the module `collections` of CPython 3.13 on Linux, which
/// writes the methods of a `NamedTuple`.
const COLLECTIONS: &str = crate::cpython::lib_path!("collections/__init__.py");

/// The target of the first assignment of the field `name` on the first
/// parameter of a method of `methods`.
fn first_assignment(methods: &[Method], name: &str) -> Option<TextRange> {
    struct Finder<'n> {
        receiver: &'n str,
        name: &'n str,
        found: Option<TextRange>,
    }
    impl<'a> Visitor<'a> for Finder<'_> {
        fn visit_expr(&mut self, expr: &'a ast::Expr) {
            if self.found.is_some() {
                return;
            }
            match expr {
                ast::Expr::Attribute(attr)
                    if attr.ctx.is_store()
                        && attr.attr.as_str() == self.name
                        && matches!(&*attr.value, ast::Expr::Name(n) if n.id.as_str() == self.receiver) =>
                {
                    self.found = Some(attr.range());
                }
                expr => walk_expr(self, expr),
            }
        }
    }
    methods
        .iter()
        .flat_map(Method::accessors)
        .find_map(|method| {
            let receiver = params_of(method.def).next()?.name().as_str();
            let mut finder = Finder {
                receiver,
                name,
                found: None,
            };
            finder.visit_body(&method.def.body);
            finder.found
        })
}

/// The node of each field of `def`, a dataclass of the accepted form, in
/// order.
fn dataclass_fields(def: &ast::StmtClassDef) -> impl Iterator<Item = &ast::StmtAnnAssign> {
    def.body.iter().filter_map(|stmt| match stmt {
        ast::Stmt::AnnAssign(field) => Some(field),
        _ => None,
    })
}

/// The range of the annotation of the field `name` in `def`.
fn field_declaration(def: &ast::StmtClassDef, name: &str) -> Option<TextRange> {
    find_annotation(def, name).map(Ranged::range)
}

/// The annotation of `name` in the body of `def`.
fn find_annotation<'d>(def: &'d ast::StmtClassDef, name: &str) -> Option<&'d ast::StmtAnnAssign> {
    dataclass_fields(def).find(|field| {
        field
            .target
            .as_name_expr()
            .is_some_and(|target| target.id == name)
    })
}

/// The annotation of `name` in the body of `def`, which annotates it.
fn annotation_of<'d>(def: &'d ast::StmtClassDef, name: &str) -> &'d ast::StmtAnnAssign {
    find_annotation(def, name).expect("an annotation in the body of the class")
}

/// The value that `call`, an `auto()` of the member `target`, gives after
/// the members whose greatest value is `greatest`. `StrEnum` gives the name
/// in lower case when `str` is `true`, a `Flag` gives the power of 2 above
/// `greatest` when `flag` is `true`, and `Enum` gives `greatest` plus 1.
fn auto_value(
    call: &ast::ExprCall,
    target: &str,
    (str, flag): (bool, bool),
    greatest: Option<i32>,
) -> Result<Expr, Error> {
    if str {
        return Ok(Expr::Str(target.to_lowercase()));
    }
    let next = match (greatest, flag) {
        (None, _) => Some(1),
        (Some(greatest), true) => 1i32
            .checked_shl(greatest.unsigned_abs().bit_width())
            .filter(|next| *next > 0),
        (Some(greatest), false) => greatest.checked_add(1),
    };
    let next = next.ok_or_else(|| unsupported(call, "an int that does not fit in 31 bits"))?;
    int_literal(call, Some(i64::from(next)))
}

/// `value`, the lowered value of a member of an `Enum`, a literal or a
/// tuple of literals, as a [`Literal`].
fn literal_of(value: Expr) -> Literal {
    match value {
        Expr::Int(n) => Literal::Int(n),
        Expr::Float(x) => Literal::Float(x),
        Expr::FloatNeg(x) => match *x {
            Expr::Float(x) => Literal::Float(-x),
            _ => unreachable!("the minus of a float literal"),
        },
        Expr::Bool(b) => Literal::Bool(b),
        Expr::Str(text) => Literal::Str(text),
        // A `str` is a uniform value as it is.
        Expr::Widen { value, .. } => match literal_of(*value) {
            Literal::Str(text) => Literal::Str(text),
            literal => Literal::Boxed(Box::new(literal)),
        },
        Expr::New { class, fields } => {
            Literal::Tuple(class, fields.into_iter().map(literal_of).collect())
        }
        _ => unreachable!("a literal or a tuple of literals"),
    }
}

/// Returns `true` if `shape`, the type that the checker gives the value of
/// a member, is the type of `value`, `false` otherwise.
fn agrees(shape: &Shape, value: &Literal) -> bool {
    match (shape, value) {
        (shape, Literal::Boxed(value)) => agrees(shape, value),
        (Shape::IntLit(a), Literal::Int(b)) => *a == i64::from(*b),
        (Shape::StrLit(a), Literal::Str(b)) => a == b,
        (Shape::BoolLit(a), Literal::Bool(b)) => a == b,
        (Shape::Float, Literal::Float(_)) => true,
        (Shape::Tuple(shapes), Literal::Tuple(_, items)) => {
            shapes.len() == items.len()
                && shapes
                    .iter()
                    .zip(items)
                    .all(|(shape, item)| agrees(shape, item))
        }
        _ => false,
    }
}

/// Returns `true` if `expr` is an `int` literal, or the minus of one,
/// `false` otherwise.
fn is_int_literal(expr: &ast::Expr) -> bool {
    let expr = match expr {
        ast::Expr::UnaryOp(ast::ExprUnaryOp {
            op: ast::UnaryOp::USub,
            operand,
            ..
        }) => operand,
        expr => expr,
    };
    matches!(
        expr,
        ast::Expr::NumberLiteral(ast::ExprNumberLiteral {
            value: ast::Number::Int(_),
            ..
        })
    )
}

/// Returns `true` if `stmt`, the statement `i` of the body of a class, is
/// `pass`, `...` or the docstring, which do nothing, `false` otherwise.
fn is_filler(i: usize, stmt: &ast::Stmt) -> bool {
    match stmt {
        ast::Stmt::Pass(_) => true,
        ast::Stmt::Expr(e) => {
            e.value.is_ellipsis_literal_expr() || (i == 0 && e.value.is_string_literal_expr())
        }
        _ => false,
    }
}

/// The name at the start of `text`, the text of a string annotation, and
/// the name after a dot when one follows. `dataclasses.py` reads a string
/// annotation through the regex `^(?:\s*(\w+)\s*\.)?\s*(\w+)` and looks
/// up the names it matches, so `'InitVar[int]'` is an `InitVar` and
/// `'ClassVar'` is a `ClassVar`.
fn string_head(text: &str) -> Option<(&str, Option<&str>)> {
    fn word(text: &str) -> (&str, &str) {
        let text = text.trim_start();
        let end = text
            .find(|c: char| !(c.is_alphanumeric() || c == '_'))
            .unwrap_or(text.len());
        text.split_at(end)
    }
    let (first, rest) = word(text);
    let second = rest
        .trim_start()
        .strip_prefix('.')
        .map(|rest| word(rest).0)
        .filter(|second| !second.is_empty());
    (!first.is_empty()).then_some((first, second))
}
