//! Reads and writes of variables, with the check that a name has a value.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;
use ty_python_semantic::HasType;

use super::build::{load_global, read};
use super::class::Method;
use super::flow::named_target;
use super::name_error::may_suggest;
use super::private::mangled;
use super::resolve::{Named, TypeForm};
use super::scope::{BodyName, Scope};
use super::shapes::{Shape, expr_shape, is_definitely_bound, is_implicit_global};
use super::{Lowering, unbound_local, unsupported};
use crate::Error;
use crate::cpython::Class;
use crate::ir::{Check, ClassId, Expr, Hinted, Place, Rep, Stmt, Undefined, VarId};

impl<'a> Lowering<'a, '_> {
    /// The variable that `target` names, with `value` as a value of its
    /// rep.
    pub(super) fn target(&self, target: &ast::Expr, value: Expr) -> Result<(Place, Expr), Error> {
        let value = match target {
            ast::Expr::Name(name) => self.fresh_tuple_for(name, value)?,
            _ => value,
        };
        let value = match target {
            ast::Expr::Name(name) if self.binds_attribute() => {
                self.not_staticmethod(name, value)?
            }
            _ => value,
        };
        let (place, rep) = self.place(target, value.rep())?;
        // A function goes to a variable of another type through an
        // adapter, which some types of function do not have.
        let value = self
            .coerce_or_narrow(value, rep, self.site(target.range()))
            .ok_or_else(|| unsupported(target, "a variable with values of two types"))?;
        Ok((place, value))
    }

    /// `value` as the variable that `target` names takes it. The rep alone
    /// does not tell a new tuple from a `NamedTuple` of a subclass, so a
    /// new tuple that the variable would not hold converts to the rep of
    /// the variable first. Another value stays as it is.
    fn fresh_tuple_for(&self, target: &ast::ExprName, value: Expr) -> Result<Expr, Error> {
        if !self.is_new_plain_tuple(&value) {
            return Ok(value);
        }
        let Some((_, rep)) = self.find_var(target.id.as_str()) else {
            return Ok(value);
        };
        if self.variable_takes(rep, value.rep()) {
            return Ok(value);
        }
        self.convert_tuple(value, rep)
            .ok_or_else(|| unsupported(target, "a variable with values of two types"))
    }

    /// Returns `true` if a target binds an attribute of the class whose body
    /// the code is, `false` otherwise.
    fn binds_attribute(&self) -> bool {
        (self.context.scope.borrow().as_ref())
            .is_some_and(|scope| scope.class.is_some() && scope.comprehension.open.is_empty())
    }

    /// The variable that `target` names, which holds the values of `value`,
    /// together with its rep.
    pub(super) fn place(&self, target: &ast::Expr, value: Rep) -> Result<(Place, Rep), Error> {
        let ast::Expr::Name(name) = target else {
            return Err(unsupported(target, "this target"));
        };
        if let Some((place, rep)) = self.comprehension_target(name.id.as_str(), value) {
            if !self.variable_takes(rep, value) {
                return Err(unsupported(target, "a variable with values of two types"));
            }
            return Ok((place, rep));
        }
        self.variable(name, value)
    }

    /// The variable of the function, or of the module, that `target` names,
    /// which holds the values of `value`, together with its rep. A
    /// comprehension around the code binds no name of its own here.
    pub(super) fn variable(
        &self,
        target: &ast::ExprName,
        value: Rep,
    ) -> Result<(Place, Rep), Error> {
        let name = target.id.as_str();
        match self.find_var(name) {
            Some((place, rep)) if self.variable_takes(rep, value) => Ok((place, rep)),
            Some(_) => Err(unsupported(target, "a variable with values of two types")),
            // The checker gives the value a type that no rep holds.
            None => Err(self.unsupported_type(target, "a variable of this type")),
        }
    }

    /// Returns `true` if a variable of `rep` takes a value of `value`,
    /// `false` otherwise. A variable of a type of function takes a function
    /// of another type, or the class `str`, through an adapter, which the
    /// assignment looks for. A tuple goes to a tuple of another class
    /// through a conversion, and a uniform value narrows, which may stop the
    /// program.
    fn variable_takes(&self, rep: Rep, value: Rep) -> bool {
        rep == value
            || self.holds(rep, value)
            || matches!((rep, value), (Rep::Func(_), Rep::Func(_)))
            || matches!((rep, value), (Rep::Func(_), Rep::Object(class)) if self.is_type_class(class))
            || self.tuple_converts(rep, value)
            || (value == Rep::Uniform && self.narrows_to(rep))
    }

    /// The variable that an assignment to `name` gives a value, together
    /// with its rep. It is a local of the function that the lowering is in,
    /// the attribute of the class in the body of one, or else a global of
    /// the module.
    pub(super) fn find_var(&self, name: &str) -> Option<(Place, Rep)> {
        match self.context.scope.borrow().as_ref() {
            Some(Scope {
                class: Some(body), ..
            }) => self
                .body_attribute(body.id, name)
                .map(|(id, rep)| (Place::Global(id), rep)),
            Some(scope) if scope.is_local(name) => scope
                .vars
                .find(name)
                .map(|(id, rep)| (Place::Local(id), rep)),
            _ => self
                .global_var(name)
                .map(|(id, rep)| (Place::Global(id), rep)),
        }
    }

    /// `target := value`, which assigns the value to the variable and gives
    /// it. In a comprehension, the variable is one of the code around it.
    /// A `:=` in a `lambda` or in a generator expression binds a variable of
    /// that function, and the lowering gives such a function only its
    /// parameters.
    pub(super) fn named(&self, named: &ast::ExprNamed) -> Result<Expr, Error> {
        let name = named_target(named);
        if let Some(scope) = self.context.scope.borrow().as_ref() {
            if scope.class.is_some() {
                return Err(unsupported(named, "a := in the body of a class"));
            }
            if scope.expression {
                return Err(unsupported(
                    named,
                    "a := in a lambda or a generator expression",
                ));
            }
        }
        let value = self.fresh_tuple_for(name, self.expr(&named.value)?)?;
        let rep = value.rep();
        let (place, held) = self.variable(name, rep)?;
        // A variable of a wider rep gets the value from a hidden variable of
        // the rep of the value, which gives the value back without a read of
        // the variable and a narrowing.
        let mut stmts = Vec::new();
        let (value, given) = if held == rep {
            (value, place)
        } else {
            let (hidden, _) = self.hold(&mut stmts, value);
            let value = self
                .coerce(read((hidden, rep)), held)
                .ok_or_else(|| unsupported(named, "a variable with values of two types"))?;
            (value, hidden)
        };
        stmts.push(Stmt::Assign {
            targets: vec![place],
            value,
        });
        Ok(Expr::Block {
            stmts,
            value: Box::new(read((given, rep))),
        })
    }

    /// Returns `true` if `name` reads a variable, `false` if it reads a
    /// function or a class. The sources are the ones of `load`.
    pub(super) fn is_variable(&self, name: &str) -> bool {
        self.local_import(name).is_none()
            && (self.binds_locally(name) || self.global_var(name).is_some())
    }

    /// The global named `name` of the module that the lowering is in, with
    /// its rep.
    pub(super) fn global_var(&self, name: &str) -> Option<(VarId, Rep)> {
        let var = *self.namespace().borrow().vars.get(name)?;
        Some((var, self.vars.borrow().get(var).rep))
    }

    /// Returns `true` if the code reads the names of the class, in its body,
    /// `false` otherwise. In a comprehension, only the first iterable does.
    pub(super) fn reads_class_names(&self) -> bool {
        self.context.scope.borrow().as_ref().is_some_and(|scope| {
            scope.class.is_some() && !scope.comprehension.open.iter().any(|open| open.started)
        })
    }

    /// What `name` gives when it reads a name of the class in its body.
    pub(super) fn body_value(&self, name: &str) -> Option<BodyName> {
        if !self.reads_class_names() {
            return None;
        }
        let scope = self.context.scope.borrow();
        let mut names = (scope.as_ref()?.class.as_ref()?.namespace.iter()).rev();
        let value = names.find(|bound| bound.name == name)?.value;
        (!matches!(value, BodyName::Missing)).then_some(value)
    }

    /// The `staticmethod` that `name` reads in the body of its class.
    pub(super) fn body_static(&self, name: &str) -> Option<(Method<'a>, ClassId)> {
        match self.body_value(name)? {
            BodyName::Static(class) => Some((self.method(class, name)?, class)),
            _ => None,
        }
    }

    /// Refuses `name` when it reads a name of the class in its body that is
    /// not an attribute, such as a method.
    fn refuse_class_name(&self, name: &ast::ExprName) -> Result<(), Error> {
        if self.body_value(&name.id).is_some() {
            return Err(unsupported(
                name,
                "a read of a name of the class in its body",
            ));
        }
        Ok(())
    }

    /// Returns `true` if `name` reads a comprehension variable, a local of
    /// the function, a capture, or an attribute or a `staticmethod` in the
    /// body of its class, `false` if it reads a global.
    pub(super) fn binds_locally(&self, name: &str) -> bool {
        self.comprehension_var(name).is_some()
            || (self.body_value(name)).is_some_and(|value| !matches!(value, BodyName::Unread))
            || self.captures(name)
            || self
                .context
                .scope
                .borrow()
                .as_ref()
                .is_some_and(|scope| scope.is_local(name))
    }

    /// Returns `true` if `name` reads a type parameter, `false` if it reads
    /// a variable or a class. The checker tells it from a variable of the
    /// function with the name of the type parameter, and from a default,
    /// which runs outside the `def`.
    pub(super) fn reads_type_param(&self, name: &ast::ExprName) -> bool {
        self.context.unit.get().names_type_param(name)
            && matches!(expr_shape(self.model(), name), Some(Shape::TypeForm))
    }

    /// The value of the variable that `name` reads.
    pub(super) fn load(&self, name: &ast::ExprName) -> Result<Expr, Error> {
        let id = name.id.as_str();
        // The program has no `repr` of `NotImplemented` yet, so only the
        // prelude reads it, and the `return` of a method of an operator
        // gives it.
        if id == "NotImplemented"
            && let Some(Shape::Instance(class, _)) = expr_shape(self.model(), name)
            && class.name == "NotImplementedType"
        {
            if !self.in_prelude() {
                return Err(unsupported(
                    name,
                    "NotImplemented outside the return of a method of an operator",
                ));
            }
            return Ok(Expr::NotImplemented);
        }
        if let Some((_, op)) = self
            .context
            .ops
            .borrow()
            .iter()
            .find(|(param, _)| param == id)
        {
            return Ok(Expr::Int(op.code()));
        }
        if let Some((place, rep)) = self.comprehension_var(id) {
            let load = Expr::Load {
                place,
                rep,
                check: None,
            };
            return self.narrowed(name, load);
        }
        // No other code has the class before its body ends, so the value
        // stays as the body left it.
        if let Some(BodyName::Attribute(var, rep)) = self.body_value(id) {
            return self.narrowed(name, load_global(var, rep));
        }
        if let Some((method, _)) = self.body_static(id) {
            return self.staticmethod_value(name, method);
        }
        self.refuse_class_name(name)?;
        if self.local_import(id).is_some() {
            self.refuse_type(name)?;
            let value = self.imported_value(name)?;
            return Ok(value.expect("a name of an import"));
        }
        if let Some(capture) = self.captured(name)? {
            return Ok(capture);
        }
        // `cls` in the copy of a `classmethod` for a class is the class.
        if let Some(class) = self.class_of_cls(name) {
            return Ok(self.value_of_class(class, self.site(name.range())));
        }
        let local = match self.context.scope.borrow().as_ref() {
            Some(scope) if scope.is_local(id) => Some(
                scope
                    .vars
                    .find(id)
                    .ok_or_else(|| self.unsupported_type(name, "a variable of this type"))?,
            ),
            _ => None,
        };
        if let Some((var, rep)) = local {
            let load = Expr::Load {
                place: Place::Local(var),
                rep,
                check: self.local_check(name, var)?,
            };
            return self.narrowed(name, load);
        }
        // `module_names` refuses a module that assigns it, so it always has
        // the name of the module.
        if id == "__name__" && !self.in_prelude() {
            return Ok(Expr::Str(self.context.unit.get().name().to_owned()));
        }
        self.refuse_type(name)?;
        let global = if self.in_prelude() {
            if let Some(value) = self.prelude_global(id)? {
                return self.narrowed(name, value);
            }
            None
        } else {
            self.global_var(id)
        };
        let Some((var, rep)) = global else {
            if let Some(value) = self.imported_value(name)? {
                return Ok(value);
            }
            if let Some(Shape::Class(class)) = expr_shape(self.model(), name)
                && self.is_builtin_class(&class)
            {
                return Ok(self.builtin_object(&class.name));
            }
            if let Some(shape) = expr_shape(self.model(), name)
                && let Some(builtin) = self.builtin_func_in(&shape)
            {
                return self.builtin_func_value(name, builtin);
            }
            if self.builtin_name_of(name).is_some() {
                return Err(unsupported(name, "this builtin as a value"));
            }
            if self.in_prelude()
                && let Some(value) = self.prelude_def_value(name.id.as_str())?
            {
                return Ok(value);
            }
            return Err(unsupported(name, "a name that the module does not assign"));
        };
        let check = self.global_check(name)?;
        if check.is_some() {
            self.vars.borrow_mut().get_mut(var).flagged = true;
        }
        let load = Expr::Load {
            place: Place::Global(var),
            rep,
            check,
        };
        if self.namespace().borrow().copied.contains(id) {
            return self.checked_variable(name, load);
        }
        // A call between the test of the value and the read may assign a
        // global that a function declares.
        if self.namespace().borrow().assigned.contains(id) {
            // A number keeps the uniform rep of the global, so the read
            // tests the value.
            if rep == Rep::Uniform {
                return self.narrowed_place(name, load, "the global", name.range());
            }
            let narrowed = self.narrowed(name, load)?;
            if narrowed.rep() != rep {
                return Err(unsupported(
                    name,
                    "a read of a global of a union that a test narrows",
                ));
            }
            return Ok(narrowed);
        }
        // The module may assign the global while a generator is stopped, and
        // the checker gives a name of a generator expression the type that
        // it has where the expression is.
        let later = (self.context.scope.borrow().as_ref())
            .is_some_and(|scope| scope.yields.is_some())
            && self.namespace().borrow().rebound.contains(id);
        match later {
            true => self.narrowed_place(name, load, "the global", name.range()),
            false => self.narrowed(name, load),
        }
    }

    /// Refuses `name`, read as a value, when it gives a type other than a
    /// class.
    fn refuse_type(&self, name: &ast::ExprName) -> Result<(), Error> {
        let what = match self.resolve(name) {
            Some(Named::Type {
                form: TypeForm::TypedDict,
                ..
            }) => return Ok(()),
            Some(Named::Type { .. }) if self.reads_protocol(name) => "a Protocol as a value",
            Some(Named::Type { .. }) => "a type as a value",
            _ => return Ok(()),
        };
        Err(unsupported(name, what))
    }

    /// The value of `name`, which reads no variable, when it gives a class,
    /// a function or a type of the program, or when an import binds it.
    fn imported_value(&self, name: &ast::ExprName) -> Result<Option<Expr>, Error> {
        if let Some(named) = self.resolve(name) {
            return self.named_value(name.into(), named).map(Some);
        }
        if self.import_of(&name.id).is_some() {
            return Err(unsupported(name, "a name of an import as a value"));
        }
        Ok(None)
    }

    /// The site where `name`, the read of the local `var`, raises
    /// `UnboundLocalError`, and `None` when the read always finds a value.
    pub(super) fn local_check(
        &self,
        name: &ast::ExprName,
        var: VarId,
    ) -> Result<Option<Check>, Error> {
        let id = name.id.as_str();
        // An example of a docstring that raises leaves the names that it
        // would assign without a value, and they are names of a module for
        // the examples after it.
        let doctest = self.in_doctest();
        // The checker sees no exit of a handler but its end, where the name
        // of the `except` loses its value, and the lowering reads the names
        // of a `del` the same way.
        let unbound =
            (self.context.scope.borrow().as_ref()).is_some_and(|scope| scope.unbound.contains(id));
        if !doctest && !unbound && is_definitely_bound(self.model(), name) {
            return Ok(None);
        }
        if let Some(scope) = self.context.scope.borrow_mut().as_mut() {
            scope.vars.get_mut(var).flagged = true;
        }
        let error = if doctest {
            Undefined::Hinted(Box::new(self.name_error(name)?))
        } else {
            Undefined::Local(unbound_local(id))
        };
        Ok(Some(Check {
            site: self.site(name.range()),
            error,
        }))
    }

    /// Returns `true` if the checker may give a narrower type to a value
    /// of `rep` after a test, as it does for a union and for a class with
    /// subclasses, `false` otherwise.
    fn may_narrow(&self, rep: Rep) -> bool {
        is_union(rep) || rep.class().is_some_and(|class| self.has_subclass(class))
    }

    /// `load`, the read `node` of a variable or of a field, as a value of
    /// the type that the checker gives to the read. The type is narrower
    /// than the type of a variable of a union, or of a class with
    /// subclasses, after a test of the value.
    pub(super) fn narrowed<N: HasType + Ranged>(
        &self,
        node: &N,
        load: Expr,
    ) -> Result<Expr, Error> {
        let rep = self.narrowed_rep(node, load.rep());
        Ok(if rep == load.rep() {
            load
        } else {
            self.narrow(load, rep, self.site(node.range()))
        })
    }

    /// The rep of what [`Self::narrowed`] gives for the read `node` of a
    /// value of `rep`.
    pub(super) fn narrowed_rep(&self, node: &impl HasType, rep: Rep) -> Rep {
        if !self.may_narrow(rep) {
            return rep;
        }
        match expr_shape(self.model(), node) {
            Some(Shape::None) => Rep::None,
            // A type without a rep, as the intersection `object & ~bool`
            // after a test that fails, or `Never`, leaves the value in the
            // rep of the variable, which holds it. So does a type wider than
            // the value, as the result of the method of a protocol for the
            // function that an arm calls.
            shape => (self.rep_of(shape))
                .map(|to| self.in_tuple_of(rep, to))
                .filter(|&to| self.holds(rep, to))
                .unwrap_or(rep),
        }
    }

    /// `to`, the rep of the type that the checker gives a value of `from`.
    /// A place of a `tuple[A, B]` of type variables holds a tuple of
    /// uniform values, whose items the reads narrow, so its class stays
    /// where the checker gives a `tuple[int, str]`.
    fn in_tuple_of(&self, from: Rep, to: Rep) -> Rep {
        match (from.class(), to.class()) {
            (Some(class), Some(target))
                if self.is_fixed_tuple(class)
                    && self.is_fixed_tuple(target)
                    && !self.descends(target, class) =>
            {
                match to {
                    Rep::ObjectOrNone(_) => Rep::ObjectOrNone(class),
                    _ => Rep::Object(class),
                }
            }
            _ => to,
        }
    }

    /// The site where the read of the global `name` raises `NameError`, and
    /// `None` when the read always finds a value. A function may run before
    /// the module assigns the global, so every read in a function checks.
    pub(super) fn global_check(&self, name: &ast::ExprName) -> Result<Option<Check>, Error> {
        // The globals of the prelude have their values before the program
        // runs.
        if self.in_prelude() {
            return Ok(None);
        }
        // `cls` is a parameter, which always has a value.
        if self.class_of_cls(name).is_some() {
            return Ok(None);
        }
        // The checker sees no exit of a handler but its end, where the name
        // of the `except` loses its value, and the lowering reads the names
        // of a `del` the same way.
        let unbound = (self.namespace().borrow().unbound).contains(name.id.as_str());
        // It does not tell it in a comprehension either, nor in the bases of a
        // class with type parameters.
        if self.context.scope.borrow().is_none()
            && !unbound
            && (is_definitely_bound(self.model(), name)
                || self.bound_before(name.id.as_str(), name.start()))
        {
            return Ok(None);
        }
        self.refuse_class_name(name)?;
        // The body of a class runs once, at the `class` statement, and the
        // checker does not tell which names of the module have a value there.
        let class = (self.context.scope.borrow().as_ref())
            .and_then(|scope| Some(scope.class.as_ref()?.start));
        if let Some(start) = class
            && !unbound
            && self.bound_before(name.id.as_str(), start)
        {
            return Ok(None);
        }
        if is_implicit_global(self.model(), name.id.as_str()) {
            // Without a value, the read takes the builtin of the name. The
            // module reads it in order, and a function or a class reads it
            // later, when the global almost always has its value.
            if self.context.scope.borrow().is_none() {
                return Err(unsupported(name, "a name that may be a builtin"));
            }
            let text = format!(
                "the global {} hides a builtin and has no value yet",
                name.id
            );
            return Ok(Some(Check {
                site: self.site(name.range()),
                error: Undefined::Hinted(Box::new(Hinted {
                    class: Class::Limit,
                    text: Expr::Str(text),
                    hint: None,
                })),
            }));
        }
        // The `NameError` in the body of a class suggests a name of the
        // namespace of the class, which the compiler does not keep.
        if let Some(scope) = self.context.scope.borrow().as_ref()
            && let Some(class) = &scope.class
            && class
                .namespace
                .iter()
                .filter(|bound| !matches!(bound.value, BodyName::Missing))
                .any(|bound| may_suggest(name.id.as_str(), &mangled(&scope.name, &bound.name)))
        {
            return Err(unsupported(name, "a name near a name of the class"));
        }
        // An object of an `Enum` has attributes such as `_value_` that the
        // compiler does not list.
        if name.id.starts_with('_')
            && let Some(scope) = self.context.scope.borrow().as_ref()
            && let Some((_, Rep::Object(class))) = scope.self_var()
            && self.is_enum(class)
        {
            return Err(unsupported(name, "a name with _ in a method of an Enum"));
        }
        // The suggestion of `self.x` depends on whether `__init__` has
        // assigned the field `x` yet.
        let self_class = (self.context.scope.borrow().as_ref()).and_then(Scope::self_var);
        if let Some((_, Rep::Object(class))) = self_class
            && self.may_lack_field(class, name)
        {
            return Err(unsupported(name, "the name of a field in __init__"));
        }
        Ok(Some(Check {
            site: self.site(name.range()),
            error: Undefined::Hinted(Box::new(self.name_error(name)?)),
        }))
    }
}

/// Returns `true` if a value of `rep` may have one of several types, which
/// a test of the value narrows, `false` otherwise.
fn is_union(rep: Rep) -> bool {
    matches!(rep, Rep::StrOrNone | Rep::Uniform | Rep::ObjectOrNone(_))
}
