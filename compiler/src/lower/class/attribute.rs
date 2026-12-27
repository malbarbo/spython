//! The read, the assignment and the deletion of an attribute of an object or of a
//! class.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;

use super::init::InitCalls;
use super::{Inherited, Key, Method, MethodKind};
use crate::Error;
use crate::cpython::Class;
use crate::ir::{Binding, ClassId, Expr, FuncId, Place, Rep, Site, Stmt, VarId};
use crate::lower::build::{generated_call, if_has_value, own, read, read_held, try_switch};
use crate::lower::shapes::{Shape, expr_shape};
use crate::lower::{Held, Lowering, unsupported};

/// What an object of `class` has with a name. `field` is the index of its
/// field of the name, and `attribute` is the attribute of the name that its
/// class has.
pub(super) struct Found {
    pub(super) class: ClassId,
    pub(super) field: Option<u32>,
    pub(super) attribute: Option<Inherited>,
}

impl<'a> Lowering<'a, '_> {
    /// Returns `true` if `name`, a read in a frame whose `self` is an object
    /// of `class`, may run before the object has a value in its field of the
    /// name, though the field is not optional, `false` otherwise. Such a
    /// read is in the code of an `__init__`, of a setter that an `__init__`
    /// calls, or of a `__post_init__`.
    pub(in crate::lower) fn may_lack_field(&self, class: ClassId, name: &ast::ExprName) -> bool {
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

    /// The value of `attr`, an attribute of a class, which has to be a
    /// member of an `Enum` or an attribute that the body of the class or of
    /// a base assigns.
    pub(in crate::lower) fn class_attribute(
        &self,
        attr: &ast::ExprAttribute,
        class: ClassId,
    ) -> Result<Expr, Error> {
        let value = self.class_attribute_value(attr, class)?;
        self.after(Binding::Class(class), &*attr.value, value)
    }

    /// [`Self::class_attribute`] without the test that the name of the
    /// class has a value.
    pub(in crate::lower) fn class_attribute_value(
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
    pub(in crate::lower) fn assign_class_attribute(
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
    pub(in crate::lower) fn own_attribute(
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
    pub(in crate::lower) fn object_attribute(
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
    pub(in crate::lower) fn stored_attribute(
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
    pub(super) fn direct_call(&self, func: FuncId, args: Vec<Expr>, node: &impl Ranged) -> Expr {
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
    pub(in crate::lower) fn coerced(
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
    pub(in crate::lower) fn delete_field(&self, attr: &ast::ExprAttribute) -> Result<Stmt, Error> {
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
    pub(in crate::lower) fn not_none(
        &self,
        object: Expr,
        text: String,
        attr: &ast::ExprAttribute,
    ) -> Expr {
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
    pub(in crate::lower) fn assign_field(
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
    pub(in crate::lower) fn property_class(&self, attr: &ast::ExprAttribute) -> Option<ClassId> {
        let Some(Rep::Object(class)) = self.rep_of(expr_shape(self.model(), &*attr.value)) else {
            return None;
        };
        (self.classes.borrow().is_property(class, &attr.attr)).then_some(class)
    }

    /// `a`, the augmented assignment of `attr`, a `property` of an object
    /// of `class`. The object runs once, then the getter, the value, the
    /// operator and the setter, as in CPython.
    pub(in crate::lower) fn augmented_property(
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
    pub(super) fn no_setter(&self, class: ClassId, name: &str, rep: Rep) -> FuncId {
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
    pub(in crate::lower) fn augmented_union_field(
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
    pub(in crate::lower) fn assigned_reps(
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
    pub(in crate::lower) fn set_union_field(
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
    pub(in crate::lower) fn updated_field(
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

    /// The field at `field` of the object of `class` that the first
    /// parameter of a function of the compiler holds.
    pub(in crate::lower) fn own_field(&self, class: ClassId, field: u32) -> Expr {
        self.field_at(own(class), class, field as usize)
    }

    /// The field at `field` of `object`, an object of `class`.
    pub(in crate::lower) fn field_at(&self, object: Expr, class: ClassId, field: usize) -> Expr {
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
