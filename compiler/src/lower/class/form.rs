//! The form of a class of the program: its bases, its decorators and what the
//! markers of `typing` say of its body.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;
use ty_module_resolver::KnownModule;
use ty_python_semantic::types::KnownClass;

use super::dataclass::{Options, dataclass_fields};
use super::declare::{COMPILED_SPECIAL, Implicit, is_special};
use super::init::InitCalls;
use super::text::is_conversion;
use super::{Checked, Kind, Method, MethodKind};
use crate::Error;
use crate::cpython::Class;
use crate::ir::{Binding, ClassId, Expr, Hinted, Rep, Site, Stmt, Undefined};
use crate::lower::build::widen;
use crate::lower::class_flow::{changed_names, runs_in_body};
use crate::lower::declare::Imported;
use crate::lower::flow::{body_attribute, first_assignment, names_in, reads_in, statement_name};
use crate::lower::init::{Base, Init, check_init};
use crate::lower::params::check_type_params;
use crate::lower::resolve::{Named, TypeForm};
use crate::lower::shapes::{ClassInfo, Shape, class_info, declared_shape, expr_shape, is_module};
use crate::lower::{Lowering, Unit, unsupported};

/// What a copy of a generic class of the prelude has, with the types of
/// the copy: its base, its fields as the checker and the lowering give
/// them, and its methods.
pub(super) struct CopyForm<'a> {
    pub(super) base: Option<ClassId>,
    pub(super) checked: Checked,
    pub(super) methods: Vec<Method<'a>>,
    pub(super) shapes: Vec<Shape>,
    pub(super) fields: Vec<(String, Rep)>,
}

/// What [`Lowering::plain_form`] finds in a class without a decorator.
pub(super) struct PlainForm<'a> {
    /// The fields that the body annotates.
    pub(super) checked: Checked,
    /// The fields that a method assigns on `self` without an annotation.
    pub(super) implicit: Vec<Implicit<'a>>,
    pub(super) methods: Vec<Method<'a>>,
    /// `true` when the `__init__` lets `self` escape.
    pub(super) escapes: bool,
    /// The fields, of the class or of a base, that the `__init__` may
    /// leave without a value where a read may see them.
    pub(super) unset: Vec<String>,
    /// Each call of a setter on `self` in the own `__init__`.
    pub(super) calls: InitCalls,
}

/// The special methods that only `copy` and `pickle` call. A program
/// cannot import either module, so each one is a plain method.
pub(super) const PICKLE_SPECIAL: &[&str] = &[
    "__copy__",
    "__deepcopy__",
    "__getnewargs__",
    "__getnewargs_ex__",
    "__getstate__",
    "__reduce__",
    "__reduce_ex__",
    "__setstate__",
];

impl<'a, 'db> Lowering<'a, 'db> {
    /// The base, the fields and the methods of `def`, a generic class of
    /// the module of the prelude that the lowering is in, with the types of
    /// the copy that the lowering declares. Each field has the rep of its
    /// type, which a list of a type variable always has.
    pub(super) fn copy_form(&self, def: &'a ast::StmtClassDef) -> CopyForm<'a> {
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

    /// The class that `name` stands for when it is the `cls` of the copy
    /// of a `classmethod` that the lowering is in, and `None` otherwise.
    pub(in crate::lower) fn class_of_cls(&self, name: &ast::ExprName) -> Option<ClassId> {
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
    pub(in crate::lower) fn type_reads(&self, value: &ast::Expr) -> Result<Vec<Stmt>, Error> {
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
    pub(super) fn marker_checks(&self, node: &ast::StmtAnnAssign) -> Result<Vec<Stmt>, Error> {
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

    /// The bases of `def` without their type arguments and without `Generic`,
    /// which gives an object nothing.
    pub(in crate::lower) fn bases<'d>(&self, def: &'d ast::StmtClassDef) -> Vec<&'d ast::Expr> {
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
    pub(super) fn has_no_base(&self, def: &ast::StmtClassDef, info: &ClassInfo) -> bool {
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
    pub(super) fn names_known(
        &self,
        def: &ast::StmtClassDef,
        expr: &ast::Expr,
        known: KnownClass,
    ) -> bool {
        matches!(
            self.imported_shape(def, expr),
            Some(Shape::Class(class)) if class.known == Some(known)
        )
    }

    /// The type of `expr`, when `expr` reads a name that an import binds
    /// before `def`, as `Enum` or `enum.Enum` does, and `None` otherwise.
    pub(super) fn imported_shape(
        &self,
        def: &ast::StmtClassDef,
        expr: &ast::Expr,
    ) -> Option<Shape> {
        let name = match expr {
            ast::Expr::Name(name) => name,
            ast::Expr::Attribute(ast::ExprAttribute { value, .. }) => value.as_name_expr()?,
            _ => return None,
        };
        self.imported_before(name.id.as_str(), def.start())
            .then(|| expr_shape(self.model(), expr))
            .flatten()
    }

    /// The name in `module` that the annotation of `node` reads, through a
    /// name that an import binds. A subscript reads the name of its value,
    /// and a string reads the name at its start, which [`string_head`]
    /// finds.
    pub(super) fn annotation_member(
        &self,
        module: &str,
        node: &ast::StmtAnnAssign,
    ) -> Option<String> {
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

    /// Returns `true` if the annotation of `node` is `ClassVar` of
    /// `typing`, `false` otherwise.
    pub(super) fn is_class_var(&self, node: &ast::StmtAnnAssign) -> bool {
        self.annotation_member("typing", node).as_deref() == Some("ClassVar")
    }

    /// Returns `true` if the one base of `def` is `NamedTuple` of `typing`,
    /// through a name that an import binds before `def`, `false`
    /// otherwise.
    pub(super) fn is_named_tuple(&self, def: &ast::StmtClassDef) -> bool {
        let ([base], []) = (&*self.bases(def), def.keywords()) else {
            return false;
        };
        self.member_before("typing", base, def.start()).as_deref() == Some("NamedTuple")
    }

    /// Returns `true` if `def` is a `TypedDict`, whose objects are `dict`s,
    /// `false` otherwise. Each base is `TypedDict` or a `TypedDict` that
    /// comes before.
    pub(in crate::lower) fn is_typed_dict(&self, def: &ast::StmtClassDef) -> bool {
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
    pub(in crate::lower) fn is_typed_dict_name(&self, name: &str) -> bool {
        let origin = self.origin_of(self.context.unit.get(), name);
        origin.unit.names.borrow().type_forms.get(&origin.name) == Some(&TypeForm::TypedDict)
    }

    /// Declares the global of `def`, a `TypedDict`, which is a type form.
    /// Its body has the annotations of the keys alone, and a docstring.
    pub(in crate::lower) fn declare_typed_dict(
        &self,
        def: &'a ast::StmtClassDef,
    ) -> Result<(), Error> {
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
    pub(in crate::lower) fn typed_dict_stmt(
        &self,
        def: &ast::StmtClassDef,
    ) -> Result<Option<Stmt>, Error> {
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
    pub(super) fn named_tuple_form(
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
    pub(super) fn ancestors(
        &self,
        base: Option<ClassId>,
    ) -> Vec<(&'a Unit<'a, 'db>, &'a ast::StmtClassDef)> {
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
    pub(super) fn program_base(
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
    pub(super) fn plain_form(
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
    pub(super) fn is_class_marker(
        &self,
        def: &ast::StmtClassDef,
        decorator: &ast::Decorator,
    ) -> bool {
        self.is_marker(decorator)
            || self.is_unique(def, decorator)
            || self.is_global_enum(decorator)
    }

    /// Returns `true` if `decorator` of a class of the prelude is
    /// `global_enum` of `enum`, which gives each member the `repr` of a
    /// global of the module, `false` otherwise.
    pub(in crate::lower) fn is_global_enum(&self, decorator: &ast::Decorator) -> bool {
        self.in_prelude()
            && matches!(&decorator.expression, ast::Expr::Name(name)
                if name.id.as_str() == "global_enum" && self.prelude_imports("enum", "global_enum"))
    }

    /// Returns `true` if `decorator` of `def` is `unique` of `enum`, which
    /// raises for an `Enum` with an alias, `false` otherwise.
    pub(in crate::lower) fn is_unique(
        &self,
        def: &ast::StmtClassDef,
        decorator: &ast::Decorator,
    ) -> bool {
        matches!(
            self.imported_shape(def, &decorator.expression),
            Some(Shape::Function(func))
                if func.name == "unique"
                    && is_module(self.model().db(), func.file, KnownModule::Enum)
        )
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

/// Returns `true` if `stmt`, the statement `i` of the body of a class, is
/// `pass`, `...` or the docstring, which do nothing, `false` otherwise.
pub(super) fn is_filler(i: usize, stmt: &ast::Stmt) -> bool {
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
