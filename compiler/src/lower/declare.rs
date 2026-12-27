//! The declaration of the names that a body binds, before its code is lowered: a
//! variable with its rep, a function or a class for each one.

use std::cell::RefCell;
use std::collections::HashMap;

use ruff_python_ast as ast;
use ruff_text_size::Ranged;
use ty_python_semantic::SemanticModel;

use super::build::read;
use super::flow::{Assigned, Bindings, Declared, bindings_within, is_pattern, pattern_elts};
use super::modules::Known;
use super::narrow::TupleUse;
use super::params::{ParamKind, Sig, check_self, check_value_params, fill, params_of};
use super::resolve::TypeForm;
use super::scope::Namespace;
use super::shapes::{Shape, class_info, declared_shape, expr_shape, named_shape, slot_shape};
use super::unpack::{dict_loop, unpacked_shape};
use super::{Lowering, Unit, module_names, private, structural, unsupported};
use crate::Error;
use crate::ir::{Expr, FieldId, FuncId, Import, ImportId, ModuleId, Rep, Site};

/// What an import binds.
#[derive(Clone, PartialEq, Eq)]
pub(super) enum Imported {
    /// A module of the program.
    Module(ModuleId),
    /// The name `name` that the code of `module`, a module of the program,
    /// defines.
    Name { module: ModuleId, name: String },
    /// A module that the compiler knows, or a name in it.
    Known {
        module: Known,
        /// The name in the module, and `None` for the module itself.
        member: Option<String>,
    },
    /// A name that the join of a file of the library with its stub imports
    /// from another module, which only the types read.
    Type,
}

/// The assignments of `None`, by the name of the variable and the value.
pub(super) type Nones<'a> = Vec<(&'a str, &'a ast::Expr)>;

impl<'a, 'db> Lowering<'a, 'db> {
    /// Declares the names of the modules of the program. Each kind of name
    /// goes through every module before the next kind, since a class may
    /// hold an object of a class of another module, and the modules may
    /// import each other.
    pub(super) fn declare_program(&self) -> Result<(), Error> {
        let modules: Vec<_> = (self.units.iter())
            .map(|unit| (unit, Bindings::of(unit.suite)))
            .collect();
        let each = |declare: &mut dyn FnMut(&Bindings<'a>) -> Result<(), Error>| {
            (modules.iter())
                .try_for_each(|(unit, bindings)| self.in_unit(unit, || declare(bindings)))
        };
        for (unit, _) in &modules {
            unit.name_file(private::check_names(unit.suite))?;
            unit.name_file(module_names::check(unit.suite))?;
        }
        self.declare_submodules();
        each(&mut |bindings| {
            for (name, alias, from) in &bindings.imports {
                self.declare_import(name, alias, *from)?;
            }
            Ok(())
        })?;
        each(&mut |bindings| {
            for (name, alias, from) in &bindings.imports {
                self.follow_import(name, alias, *from)?;
            }
            Ok(())
        })?;
        // A class may hold a value of a protocol that comes later.
        each(&mut |bindings| {
            for class in (bindings.classes.iter()).filter(|class| self.is_protocol_def(class)) {
                self.declare_protocol(class)?;
            }
            Ok(())
        })?;
        self.declare_classes(&modules)?;
        self.declare_prelude_enums()?;
        self.check_private()?;
        self.declare_fields()?;
        self.declare_methods()?;
        each(&mut |bindings| {
            for def in self.implementations(&bindings.defs) {
                self.declare_func(def)?;
            }
            Ok(())
        })?;
        let variables = |bindings: &Bindings<'a>| {
            let mut nones = Vec::new();
            // The code of the module may read a global that a `def` assigns.
            for inner in bindings_within(&bindings.defs, &bindings.classes) {
                nones.extend(self.declare_bound(&inner, |name| inner.globals.contains(name))?);
            }
            nones.extend(self.declare_bound(bindings, |_| true)?);
            self.declare_nones(nones)
        };
        let (main, others) = modules.split_first().expect("the main module");
        for (unit, bindings) in others {
            self.in_unit(unit, || variables(bindings))?;
        }
        each(&mut |bindings| {
            for (name, alias, _) in &bindings.imports {
                self.declare_member(name, alias)?;
            }
            Ok(())
        })?;
        // No module imports a name of the main one, whose variables for the
        // doctests may copy a variable that it imports.
        let (unit, bindings) = main;
        self.in_unit(unit, || variables(bindings))
    }

    /// Declares the classes of `modules`, each one after the classes that it
    /// descends from, which may be in a module that comes later.
    pub(super) fn declare_classes(
        &self,
        modules: &[(&'a Unit<'a, 'db>, Bindings<'a>)],
    ) -> Result<(), Error> {
        let mut order = Vec::new();
        let mut pending = HashMap::new();
        for (unit, bindings) in modules {
            for &class in &bindings.classes {
                if self.is_declared_protocol(class) {
                    continue;
                }
                // A decorator may make the class something else, which
                // `declare_class` refuses.
                let Some(info) = class_info(unit.model, class) else {
                    self.in_unit(unit, || self.declare_class(class))?;
                    continue;
                };
                pending.insert(info.id, (*unit, class));
                order.push(info.mro);
            }
        }
        for mro in order {
            for class in mro.iter().rev() {
                let Some((unit, class)) = pending.remove(class) else {
                    continue;
                };
                self.in_unit(unit, || match self.is_typed_dict(class) {
                    true => self.declare_typed_dict(class),
                    false => self.declare_class(class),
                })?;
            }
        }
        Ok(())
    }

    /// Declares each `Enum` of the modules of the prelude as the `Enum` of a
    /// module of the program. The copy of a class of the prelude has no
    /// members.
    pub(super) fn declare_prelude_enums(&self) -> Result<(), Error> {
        for unit in self.prelude {
            for stmt in unit.suite.iter() {
                if let ast::Stmt::ClassDef(def) = stmt
                    && is_enum_def(unit.model, def)
                {
                    self.in_unit(unit, || self.declare_class(def))?;
                }
            }
        }
        Ok(())
    }

    /// Gives each variable that the code of a function assigns the rep of
    /// its values, which the checker infers. A read or a call may come
    /// before the assignment, as in a loop, so every variable has a rep
    /// before the lowering of the code starts. A `def` is a variable.
    pub(super) fn declare_vars(&self, bindings: &Bindings<'a>) -> Result<(), Error> {
        for def in self.implementations(&bindings.defs) {
            self.declare_inner(def)?;
        }
        let keep = |name: &str| {
            self.context
                .scope
                .borrow()
                .as_ref()
                .is_none_or(|scope| scope.is_local(name))
        };
        let nones = self.declare_bound(bindings, keep)?;
        self.declare_nones(nones)
    }

    /// Joins the `None` of each variable of `nones` to its other values,
    /// once they are all declared. A variable of `None` alone has no rep.
    pub(super) fn declare_nones(&self, nones: Nones<'a>) -> Result<(), Error> {
        for (name, value) in nones {
            if self.find_var(name).is_some() {
                self.declare_var(name, Rep::None, value)?;
            }
        }
        Ok(())
    }

    /// Declares each name that `bindings` binds and `keep` accepts.
    pub(super) fn declare_bound(
        &self,
        bindings: &Bindings<'a>,
        keep: impl Fn(&str) -> bool + Copy,
    ) -> Result<Nones<'a>, Error> {
        let mut nones = self.declare_assigned(&bindings.assignments, keep)?;
        self.declare_loops(&bindings.loops, keep)?;
        nones.extend(self.declare_withs(&bindings.withs, keep)?);
        self.declare_handlers(&bindings.handlers, keep)?;
        self.declare_deletes(&bindings.deletes, keep);
        Ok(nones)
    }

    /// Declares each name of the target of each item of a `with` of
    /// `targets` that `keep` accepts, with the rep of the value of its
    /// `__enter__`.
    pub(super) fn declare_withs(
        &self,
        targets: &[&'a ast::Expr],
        keep: impl Fn(&str) -> bool,
    ) -> Result<Nones<'a>, Error> {
        let mut nones = Vec::new();
        for &target in targets {
            let shape =
                slot_shape(self.model(), target).or_else(|| expr_shape(self.model(), target));
            if is_pattern(target) {
                nones.extend(self.declare_pattern(target, shape, &keep, target)?);
            } else if let ast::Expr::Name(name) = target
                && keep(name.id.as_str())
            {
                let rep = self.rep_of(shape.clone());
                self.declare_typed(name.id.as_str(), shape.as_ref(), rep, target)?;
            }
        }
        Ok(nones)
    }

    /// Declares the name of each `except` of `handlers` that `keep`
    /// accepts, with the rep of the classes of the `except`.
    pub(super) fn declare_handlers(
        &self,
        handlers: &[(&'a ast::Identifier, &'a ast::ExceptHandlerExceptHandler)],
        keep: impl Fn(&str) -> bool,
    ) -> Result<(), Error> {
        for &(name, handler) in handlers {
            if !keep(name.as_str()) {
                continue;
            }
            self.declare_unbound(name.as_str());
            let shape = expr_shape(self.model(), handler);
            let rep = self.rep_of(shape.clone());
            self.declare_typed(name.as_str(), shape.as_ref(), rep, name)?;
        }
        Ok(())
    }

    /// Declares that each name of `deletes` that `keep` accepts loses its
    /// value at a `del`.
    pub(super) fn declare_deletes(&self, deletes: &[&str], keep: impl Fn(&str) -> bool) {
        for name in deletes.iter().filter(|name| keep(name)) {
            self.declare_unbound(name);
        }
    }

    /// Declares that the variable `name` of the scope of the code may lose
    /// its value after the checker sees that it has one.
    pub(super) fn declare_unbound(&self, name: &str) {
        match self.context.scope.borrow_mut().as_mut() {
            Some(scope) => scope.unbound.insert(name.to_string()),
            None => (self.namespace().borrow_mut().unbound).insert(name.to_string()),
        };
    }

    /// Declares the target of each `for` of `loops` whose name `keep`
    /// accepts. The annotation of the name gives its rep, and the items of
    /// the iterable give it otherwise, which are `int`s for a `range`.
    pub(super) fn declare_loops(
        &self,
        loops: &[(&'a ast::Expr, &'a ast::Expr)],
        keep: impl Fn(&str) -> bool,
    ) -> Result<(), Error> {
        for (target, iter) in loops {
            let targets = match dict_loop(self.model(), target, iter) {
                Some(targets) => targets
                    .into_iter()
                    .map(|(target, shape)| {
                        let shape = slot_shape(self.model(), target).unwrap_or(shape);
                        (target, self.rep_of(Some(shape)))
                    })
                    .collect(),
                None => {
                    let rep = match slot_shape(self.model(), target) {
                        Some(shape) => self.rep_of(Some(shape)),
                        None if self.range_call(iter).is_some() => Some(Rep::Int),
                        // The tuple of `*args` in a copy with a parameter for
                        // each item may have no class, and the type of an
                        // item gives the rep.
                        None if self.is_rest_of_copy(iter) => {
                            self.rep_of(self.loop_item_shape(target, iter))
                        }
                        None => match self.rep_of(expr_shape(self.model(), *iter)) {
                            Some(Rep::Str) => Some(Rep::Str),
                            Some(rep) => self
                                .list_item_of(rep)
                                .or_else(|| self.iterator_item(rep))
                                .or_else(|| self.rep_of(self.loop_item_shape(target, iter))),
                            None => None,
                        },
                    };
                    vec![(*target, rep)]
                }
            };
            for (target, rep) in targets {
                if is_pattern(target) {
                    let shape = self.loop_item_shape(target, iter);
                    self.declare_pattern(target, shape, &keep, iter)?;
                } else if let ast::Expr::Name(name) = target
                    && keep(name.id.as_str())
                {
                    let shape = slot_shape(self.model(), target)
                        .or_else(|| self.loop_item_shape(target, iter));
                    self.declare_typed(name.id.as_str(), shape.as_ref(), rep, iter)?;
                }
            }
        }
        Ok(())
    }

    /// The type of the items that `target`, the target of a `for` over
    /// `iter` or a part of one, takes.
    pub(super) fn loop_item_shape(&self, target: &ast::Expr, iter: &ast::Expr) -> Option<Shape> {
        match dict_loop(self.model(), target, iter) {
            // The targets of `items` are the key and the value, and the
            // item is the pair of them.
            Some(targets) => match targets.iter().find(|(t, _)| std::ptr::eq(*t, target)) {
                Some((_, shape)) => Some(shape.clone()),
                None => Some(Shape::Tuple(
                    targets.into_iter().map(|(_, shape)| shape).collect(),
                )),
            },
            None => self.iterated_shape(iter),
        }
    }

    /// The type of the items that the iteration of `iter` gives.
    pub(super) fn iterated_shape(&self, iter: &ast::Expr) -> Option<Shape> {
        match expr_shape(self.model(), iter)? {
            // The iteration of a value of a flag gives members of its
            // class.
            Shape::Instance(class, _) | Shape::EnumMember(class, _)
                if self.flag_of(iter).is_some() =>
            {
                Some(Shape::Instance(class, Vec::new()))
            }
            // Only the class of an `Enum` is an iterable, of its members.
            Shape::Class(class) => Some(Shape::Instance(class, Vec::new())),
            _ => self.item_shape(self.tuple_shape(iter)?),
        }
    }

    /// `item`, an item of `iter` that a `for` gives `target`, as a value of
    /// the type that the checker gives the items. A generic of the prelude
    /// gives a uniform value for each item.
    pub(super) fn loop_value(
        &self,
        target: &ast::Expr,
        iter: &ast::Expr,
        item: Expr,
    ) -> Result<Expr, Error> {
        let from = item.rep();
        // Each name of a pattern without a pattern inside takes its item as
        // it is, with no tuple in between.
        let flat = is_pattern(target) && !pattern_elts(target).iter().any(is_pattern);
        let tuples = |rep: Rep| {
            !flat
                && [rep, from]
                    .iter()
                    .all(|rep| rep.class().is_some_and(|class| self.is_tuple_like(class)))
        };
        let shape = self.loop_item_shape(target, iter);
        match self.rep_of(shape.clone()) {
            Some(rep)
                if rep != from
                    && !self.holds(rep, from)
                    && (from == Rep::Uniform || tuples(rep)) =>
            {
                let site = self.site(iter.range());
                (shape.and_then(|shape| self.pattern_value(target, (shape, rep), item, site)))
                    .ok_or_else(|| self.unsupported_type(target, "items of this type"))
            }
            _ => Ok(item),
        }
    }

    /// `item` as a value of `shape`, the type that the checker gives
    /// `target`, whose rep is `rep`, and `None` when no conversion gives it.
    /// The program never sees a tuple that a pattern unpacks, so a
    /// `NamedTuple` may become a tuple of another type there, at each level
    /// of the pattern.
    pub(super) fn pattern_value(
        &self,
        target: &ast::Expr,
        (shape, rep): (Shape, Rep),
        item: Expr,
        site: Site,
    ) -> Option<Expr> {
        let from = item.rep();
        let elts = pattern_elts(target);
        let shapes = match shape {
            Shape::Tuple(shapes)
                if from != rep
                    && shapes.len() == elts.len()
                    && !elts.iter().any(ast::Expr::is_starred_expr) =>
            {
                shapes
            }
            _ => return self.coerce_or_narrow(item, rep, site),
        };
        if !elts.iter().any(is_pattern) {
            return match from {
                Rep::Uniform if self.narrows_to(rep) => {
                    Some(self.narrow_for(item, rep, site, TupleUse::Items))
                }
                _ => self.coerce_or_narrow(item, rep, site),
            };
        }
        let item = match from {
            Rep::Uniform => {
                let items = Rep::Object(self.tuple_class(vec![Rep::Uniform; elts.len()]));
                self.narrow_for(item, items, site, TupleUse::Items)
            }
            _ => item,
        };
        let Some(class) = (self.fixed_tuple(item.rep()))
            .filter(|class| self.field_reps(*class).len() == elts.len())
        else {
            return self.coerce_or_narrow(item, rep, site);
        };
        let mut stmts = Vec::new();
        let held = self.hold(&mut stmts, item);
        let fields = (elts.iter().zip(shapes).enumerate())
            .map(|(i, (elt, shape))| {
                let rep = self.rep_of(Some(shape.clone()))?;
                self.pattern_value(
                    elt,
                    (shape, rep),
                    self.field_at(read(held), class, FieldId::new(i)),
                    site,
                )
            })
            .collect::<Option<Vec<_>>>()?;
        let tuple = self.tuple_class(fields.iter().map(Expr::rep).collect());
        Some(Expr::Block {
            stmts,
            value: Box::new(self.new_tuple(tuple, fields)),
        })
    }

    /// The type of the items that a `for` takes from `iterable`.
    pub(super) fn item_of(&self, iterable: &ast::Expr) -> Option<Shape> {
        self.item_shape(expr_shape(self.model(), iterable)?)
    }

    /// The type of the items that a `for` takes from a value of `shape`. A
    /// value of a union takes the items of each type.
    pub(super) fn item_shape(&self, shape: Shape) -> Option<Shape> {
        match shape {
            Shape::List(item) | Shape::TupleOf(item) | Shape::Set(item) | Shape::Dict(item, _) => {
                Some(*item)
            }
            Shape::Tuple(items) => Some(Shape::Union(items)),
            Shape::Str | Shape::StrLit(_) => Some(Shape::Str),
            Shape::Instance(class, args) => match self.structural_kind(&class) {
                Some(kind) => structural::loop_item(kind, args),
                None => (self.iterator_item_shape(&class, args))
                    .or_else(|| self.program_item_shape(&class))
                    .or_else(|| self.protocol_item_shape(&class)),
            },
            Shape::Union(shapes) => (shapes.into_iter())
                .map(|shape| self.item_shape(self.fields_shape(shape)))
                .collect::<Option<_>>()
                .map(Shape::Union),
            _ => None,
        }
    }

    /// Declares each name of `target`, a tuple or a list of targets that
    /// unpacks a value of the type `value`, whose name `keep` accepts, with
    /// the type that the checker gives the name there. Gives the names
    /// whose value is `None`, which wait for the other values of their
    /// variable. `node` is where the value comes from.
    pub(super) fn declare_pattern(
        &self,
        target: &'a ast::Expr,
        value: Option<Shape>,
        keep: &impl Fn(&str) -> bool,
        node: &'a ast::Expr,
    ) -> Result<Nones<'a>, Error> {
        let elts = pattern_elts(target);
        let mut nones = Vec::new();
        for (i, elt) in elts.iter().enumerate() {
            let unpacked = value
                .as_ref()
                .and_then(|value| unpacked_shape(value, elts, i));
            if is_pattern(elt) {
                nones.extend(self.declare_pattern(elt, unpacked, keep, node)?);
                continue;
            }
            let (target, starred) = match elt {
                ast::Expr::Starred(starred) => (&*starred.value, true),
                elt => (elt, false),
            };
            let ast::Expr::Name(name) = target else {
                continue;
            };
            if !keep(name.id.as_str()) {
                continue;
            }
            let checked = slot_shape(self.model(), target)
                .filter(|shape| *shape != Shape::Any)
                .or_else(|| expr_shape(self.model(), target));
            // The checker gives `list[Never]` to a `*` target that takes no
            // item, as in `a, *b = (1,)`.
            let shape = match checked {
                Some(Shape::List(item)) if starred && *item == Shape::Any => unpacked,
                checked => checked.or(unpacked),
            };
            let rep = self.rep_of(shape.clone());
            self.declare_typed(name.id.as_str(), shape.as_ref(), rep, node)?;
            if rep.is_none() && shape == Some(Shape::None) {
                nones.push((name.id.as_str(), node));
            }
        }
        Ok(nones)
    }

    /// Declares each variable of `assigned` whose name `keep` accepts, in
    /// the scope that the lowering is in, and gives the assignments of
    /// `None`, which wait for the other values of their variable.
    pub(super) fn declare_assigned(
        &self,
        assigned: &[Assigned<'a>],
        keep: impl Fn(&str) -> bool,
    ) -> Result<Nones<'a>, Error> {
        let mut nones = Vec::new();
        for (targets, value, declared) in assigned {
            for target in *targets {
                if is_pattern(target) {
                    let shape = expr_shape(self.model(), *value);
                    nones.extend(self.declare_pattern(target, shape, &keep, value)?);
                    continue;
                }
                // An annotation declares the rep of the variable, and the
                // value gives it otherwise. The lowering of the assignment
                // rejects a value without a rep.
                if let ast::Expr::Name(name) = target
                    && self.holds_type(*declared, value)
                {
                    if self.context.scope.borrow().is_some() {
                        return Err(unsupported(value, "a type in a variable of a function"));
                    }
                    self.declare_var(name.id.as_str(), Rep::Bool, value)?;
                    let form = match declared {
                        Declared::TypeAlias => TypeForm::Other,
                        _ => self.type_form(value),
                    };
                    (self.namespace().borrow_mut().type_forms)
                        .entry(name.id.to_string())
                        .and_modify(|known| {
                            if *known != form {
                                *known = TypeForm::Mixed;
                            }
                        })
                        .or_insert(form);
                    continue;
                }
                let declared = match declared {
                    Declared::TypeAlias => None,
                    Declared::Targets => slot_shape(self.model(), target),
                    Declared::Annotation(ann) => declared_shape(self.model(), ann),
                    Declared::Named(named) => named_shape(self.model(), named),
                    // Only the operator of a tuple may give the variable a
                    // value of another class.
                    Declared::Augmented(a) => match self.augmented_tuple(a) {
                        Some(shape) => Some(shape),
                        None => continue,
                    },
                };
                // A bare `Final` declares no type, and the checker gives it
                // as `Any`.
                let declared = declared.filter(|shape| *shape != Shape::Any);
                let shape = declared.or_else(|| expr_shape(self.model(), *value));
                // The checker gives a copy of a name of the module the type
                // of the name at the copy. That type may be narrower than
                // the variable, or empty for a name that the module assigns
                // only in a branch that the checker deems dead.
                let copied = self
                    .module_copy(targets, value)
                    .and_then(|(_, from)| self.global_var(from))
                    .map(|(_, rep)| rep);
                let none = shape == Some(Shape::None);
                let rep = match (self.rep_of(shape.clone()), copied) {
                    (Some(rep), Some(copied)) => Some(
                        self.join(rep, copied)
                            .ok_or_else(|| unsupported(value, "a value of two types"))?,
                    ),
                    (rep, copied) => rep.or(copied),
                };
                let ast::Expr::Name(name) = target else {
                    continue;
                };
                if !keep(name.id.as_str()) {
                    continue;
                }
                self.declare_typed(name.id.as_str(), shape.as_ref(), rep, value)?;
                if rep.is_none() && none {
                    nones.push((name.id.as_str(), *value));
                }
            }
        }
        Ok(nones)
    }

    /// Returns `true` if an assignment of `value`, which `declared`
    /// declares, gives its target a type, `false` otherwise. The checker
    /// gives `list[int]` the type of the class `list`.
    pub(super) fn holds_type(&self, declared: Declared, value: &ast::Expr) -> bool {
        let declared = match declared {
            Declared::TypeAlias => return true,
            Declared::Annotation(ann) => declared_shape(self.model(), ann),
            Declared::Targets | Declared::Named(_) | Declared::Augmented(_) => None,
        };
        match declared.or_else(|| expr_shape(self.model(), value)) {
            Some(Shape::TypeForm) => true,
            Some(Shape::Class(_)) => value.is_subscript_expr(),
            _ => false,
        }
    }

    /// Declares the variable `name`, which takes a value of `shape`, with
    /// `rep`, the rep of the value. `node` is where the value comes from.
    pub(super) fn declare_typed(
        &self,
        name: &str,
        shape: Option<&Shape>,
        rep: Option<Rep>,
        node: &impl Ranged,
    ) -> Result<(), Error> {
        self.note_type(name, shape);
        match rep {
            Some(rep) => self.declare_var(name, rep, node),
            None => Ok(()),
        }
    }

    pub(super) fn declare_var(
        &self,
        name: &str,
        rep: Rep,
        value: &impl Ranged,
    ) -> Result<(), Error> {
        let mut scope = self.context.scope.borrow_mut();
        let mut names = self.namespace().borrow_mut();
        let mut module = self.vars.borrow_mut();
        let (ids, vars) = match scope.as_mut() {
            Some(scope) => {
                if scope.imports.contains_key(name) {
                    return Err(unsupported(value, "a name of an import and of a variable"));
                }
                (&mut scope.vars.ids, &mut scope.vars.vars)
            }
            None => {
                if names.funcs.contains_key(name) {
                    return Err(unsupported(value, "a name of a function and of a variable"));
                }
                if names.imports.contains_key(name) || names.copied.contains(name) {
                    return Err(unsupported(value, "a name of an import and of a variable"));
                }
                if names.classes.contains_key(name) {
                    return Err(unsupported(value, "a name of a class and of a variable"));
                }
                (&mut names.vars, &mut *module)
            }
        };
        match ids.get(name) {
            // A variable with values of more than one type holds them all,
            // and each read narrows to the type the checker gives it there.
            Some(id) => {
                let var = vars.get_mut(*id);
                let joined = self
                    .join(var.rep, rep)
                    .ok_or_else(|| unsupported(value, "a variable with values of two types"))?;
                check_self(name, joined, value)?;
                var.rep = joined;
                Ok(())
            }
            None => {
                check_self(name, rep, value)?;
                ids.insert(name.to_owned(), vars.add_named(rep));
                Ok(())
            }
        }
    }

    pub(super) fn declare_func(&self, def: &'a ast::StmtFunctionDef) -> Result<(), Error> {
        let (id, params, ret) = self.signature(def, None)?;
        let name = def.name.as_str();
        let mut names = self.namespace().borrow_mut();
        if names.vars.contains_key(name) {
            return Err(unsupported(def, "a name of a function and of a variable"));
        }
        if names.imports.contains_key(name) {
            return Err(unsupported(def, "a name of an import and of a function"));
        }
        if names.classes.contains_key(name) {
            return Err(unsupported(def, "a name of a class and of a function"));
        }
        let mut funcs = self.funcs.borrow_mut();
        let mut vars = self.vars.borrow_mut();
        let fills = params_of(def)
            .zip(&params)
            .map(|(param, rep)| fill(param, *rep, &mut vars))
            .collect();
        let doctest = self.tests.as_ref().and_then(|tests| {
            tests
                .input
                .docstrings
                .iter()
                .find(|docstring| docstring.function == name)
        });
        let func = funcs.add(
            id,
            Sig {
                doctest,
                ..Sig::new(self.context.unit.get(), Some(def), (params, fills, ret))
            },
        );
        if let Some(first) = names.funcs.insert(name.to_owned(), func) {
            let (_, defs) = names.redefined.entry(name.to_owned()).or_insert_with(|| {
                let current = vars.add_unnamed(Rep::Int);
                vars.get_mut(current).flagged = true;
                (current, vec![first])
            });
            defs.push(func);
        }
        Ok(())
    }

    /// Declares the variable of `def`, a `def` inside a function, which
    /// holds a value of the function.
    pub(super) fn declare_inner(&self, def: &'a ast::StmtFunctionDef) -> Result<(), Error> {
        // The type of a function value has no `*args` and no `**kwargs`.
        if let Some(param) = params_of(def).find(|param| param.kind.gathers()) {
            let what = match param.kind {
                ParamKind::Args => "*args in a def inside a function",
                _ => "**kwargs in a def inside a function",
            };
            return Err(unsupported(&param, what));
        }
        // A value of a function holds the defaults of its last parameters.
        let params: Vec<_> = params_of(def).collect();
        let defaults = (params.iter().rev())
            .take_while(|param| param.default().is_some())
            .count();
        if let Some(param) =
            (params.iter().rev().skip(defaults)).find(|param| param.default().is_some())
        {
            return Err(unsupported(
                param,
                "a default of a def inside a function before a parameter without one",
            ));
        }
        let (id, params, ret) = self.signature(def, None)?;
        check_value_params(&def.name, params.len())?;
        let ty = self.func_type_with(params, ret, defaults);
        self.inner_defs.borrow_mut().insert(id, (def, ty));
        let local = self
            .context
            .scope
            .borrow()
            .as_ref()
            .is_some_and(|scope| scope.is_local(def.name.as_str()));
        if !local {
            return Err(unsupported(&def.name, "a def of a global in a function"));
        }
        self.declare_var(def.name.as_str(), Rep::Func(ty), &def.name)
    }

    /// The function of `def`, a `def` of the module.
    pub(super) fn def_func(&self, def: &ast::StmtFunctionDef) -> FuncId {
        let funcs = self.funcs.borrow();
        let name = def.name.as_str();
        let names = self.namespace().borrow();
        let last = *names.funcs.get(name).expect("a declared function");
        names
            .redefined
            .get(name)
            .and_then(|(_, defs)| {
                defs.iter()
                    .copied()
                    .find(|func| funcs.get(*func).def.is_some_and(|d| std::ptr::eq(d, def)))
            })
            .unwrap_or(last)
    }

    /// Declares `name`, which `alias` imports in the module, in the
    /// statement `from` for a `from` import. The first import of a name
    /// tells what it stands for. The suggestion of a `NameError` would need
    /// the attributes of a `self` that an import binds.
    pub(super) fn declare_import(
        &self,
        name: &str,
        alias: &ast::Alias,
        from: Option<&ast::StmtImportFrom>,
    ) -> Result<(), Error> {
        if name == "self" {
            return Err(unsupported(alias, "an import that binds self"));
        }
        let imported = self.imported(alias, from)?;
        let names = self.namespace();
        if !names.borrow().imports.contains_key(name) {
            self.add_import(names, name, imported);
        }
        Ok(())
    }

    /// Gives `name`, which `alias` imports, what it stands for in the module
    /// that defines it, once each module has its imports. Every import of
    /// the name has to give the same.
    pub(super) fn follow_import(
        &self,
        name: &str,
        alias: &ast::Alias,
        from: Option<&ast::StmtImportFrom>,
    ) -> Result<(), Error> {
        let names = self.namespace();
        let declared = (names.borrow().imports.get(name))
            .map(|(_, declared)| declared.clone())
            .expect("a declared import");
        let found = self.followed(alias, self.imported(alias, from)?)?;
        if self.followed(alias, declared)? != found {
            return Err(unsupported(alias, "a name of two imports"));
        }
        if let Some((_, declared)) = names.borrow_mut().imports.get_mut(name) {
            *declared = found;
        }
        Ok(())
    }

    /// Declares that an import binds the name `name` of `names`, which
    /// stands for `imported`.
    pub(super) fn add_import(&self, names: &RefCell<Namespace>, name: &str, imported: Imported) {
        let mut imports = self.imports.borrow_mut();
        let id = ImportId::new(imports.len());
        imports.push(Import { ordered: None });
        (names.borrow_mut().imports).insert(name.to_owned(), (id, imported));
    }
}

/// Returns `true` if `def`, in the file of `model`, is an `Enum`, `false`
/// otherwise. A class without bases is not one, which saves the checker a
/// look at most classes of the prelude.
pub(super) fn is_enum_def(model: &SemanticModel, def: &ast::StmtClassDef) -> bool {
    !def.bases().is_empty()
        && class_info(model, def).is_some_and(|info| info.enum_members.is_some())
}
