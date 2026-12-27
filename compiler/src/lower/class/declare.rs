//! The declaration of a class: its fields, its methods and the attributes that the
//! program gives it.

use std::collections::HashMap;

use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange};
use ty_python_semantic::SemanticModel;
use ty_python_semantic::types::KnownClass;

use super::dataclass::{FieldOptions, dataclass_fields, field_declaration};
use super::enum_members::Boundary;
use super::init::InitCalls;
use super::{Attribute, Declared, Kind, Method, MethodKind, OWN, SHARED};
use crate::Error;
use crate::ir::{ClassId, FuncId, Rep, Site};
use crate::lower::build::param;
use crate::lower::class_flow::{Flow, Held as HeldNames, attribute_names};
use crate::lower::class_value::TYPE_FIELDS;
use crate::lower::flow::{body_attribute, return_values, statement_name, written_attributes};
use crate::lower::init::may_override;
use crate::lower::modules::without_literals;
use crate::lower::params::{
    MAX_PARAMS, ParamKind, Sig, check_type_params, fill, func_params, params_of,
};
use crate::lower::shapes::{
    Shape, class_info, declared_shape, declares_type_var, expr_shape, function_info,
};
use crate::lower::{Lowering, unsupported};

/// A field that the body of no class annotates, or that an assignment
/// through an object gives to an attribute of the class, with the type
/// that the checker gives and the first assignment of the field, which
/// may be in another file than the class.
#[derive(Clone)]
pub(in crate::lower) struct Implicit<'a> {
    pub name: String,
    pub shape: Shape,
    pub range: TextRange,
    /// The path of the file of `range`.
    pub(super) path: &'a str,
}

/// The special methods other than `__init__`, `__str__` and `__repr__`
/// that an operator or a builtin calls.
pub(in crate::lower) const COMPILED_SPECIAL: &[&str] = &[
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

impl<'a> Lowering<'a, '_> {
    /// Declares the class of `def`, a `class` statement of the module. The
    /// fields of a dataclass wait for [`Self::declare_fields`], since they
    /// may hold an object of a class that comes later.
    pub(in crate::lower) fn declare_class(&self, def: &'a ast::StmtClassDef) -> Result<(), Error> {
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
    pub(in crate::lower) fn declare_fields(&self) -> Result<(), Error> {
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
        if (kind.is_dataclass() || named) && self.init_param_count(class) > MAX_PARAMS {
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
    pub(in crate::lower) fn declare_methods(&self) -> Result<(), Error> {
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
    pub(super) fn check_override(
        &self,
        method: Method<'a>,
        overridden: Method<'a>,
    ) -> Result<(), Error> {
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
    pub(super) fn push_method(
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
    pub(in crate::lower) fn decorator_kind(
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

/// Returns `true` if `name` is the name of a special method, as `__eq__`
/// is, `false` otherwise.
pub(in crate::lower) fn is_special(name: &str) -> bool {
    name.len() > 4 && name.starts_with("__") && name.ends_with("__")
}

/// The annotation of `name` in the body of `def`.
pub(super) fn find_annotation<'d>(
    def: &'d ast::StmtClassDef,
    name: &str,
) -> Option<&'d ast::StmtAnnAssign> {
    dataclass_fields(def).find(|field| {
        field
            .target
            .as_name_expr()
            .is_some_and(|target| target.id == name)
    })
}

/// The annotation of `name` in the body of `def`, which annotates it.
pub(super) fn annotation_of<'d>(def: &'d ast::StmtClassDef, name: &str) -> &'d ast::StmtAnnAssign {
    find_annotation(def, name).expect("an annotation in the body of the class")
}
