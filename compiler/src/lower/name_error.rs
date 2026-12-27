//! The `NameError` and the `UnboundLocalError` of a name without a value,
//! and the errors of a name that a module, a class or an object lacks, with
//! the suggestion of CPython.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use ruff_python_ast as ast;
use ruff_python_ast::visitor::{Visitor, walk_stmt};
use ruff_text_size::{Ranged, TextRange};

use super::build::{param, read};
use super::class::{Holder, Listed};
use super::scope::{BodyName, Scope};
use super::shapes::{Shape, expr_shape, is_builtins};
use super::{Lowering, Unit, unsupported};
use crate::Error;
use crate::cpython::{Class, names, suggest};
use crate::ir::{
    ArithOp, Binding, Capture, Captured, CellStart, ClassId, CmpOp, Expr, FieldId, FuncCode,
    FuncId, FuncTypeId, Hinted, LogicOp, ModuleId, Place, Rep, Role, Site, Stmt, ValueKind, VarId,
};

/// The hints that the lowering made for the names without a value.
#[derive(Default)]
pub(super) struct Hints {
    /// The function of each hint that captures nothing.
    suggestions: RefCell<HashMap<(Suggestion, Vec<Capture>), FuncId>>,
    /// What [`Lowering::module_hint`] gave so far.
    modules: RefCell<HashMap<Missing, Option<Hint>>>,
    /// The search of the name that the `AttributeError` of an attribute that
    /// an object lacks suggests, by the class and the name of the attribute.
    searches: RefCell<HashMap<(ClassId, String), Rc<Searches>>>,
}

impl<'a> Lowering<'a, '_> {
    /// The `NameError` of `name` in the frame that the lowering is in, with
    /// the candidates of the suggestion of CPython. Each candidate that the
    /// program asks about gets a flag.
    pub(super) fn name_error(&self, name: &ast::ExprName) -> Result<Hinted, Error> {
        let id = name.id.as_str();
        self.name_error_with(name, format!("name '{id}' is not defined"))
    }

    /// [`Self::name_error`] with `base` as the text of the error.
    pub(super) fn name_error_with(
        &self,
        node: &ast::ExprName,
        base: String,
    ) -> Result<Hinted, Error> {
        let name = node.id.as_str();
        let self_attribute = self.self_attribute(node)?;
        // No traceback shows the hint of an exception of a doctest.
        if self.in_doctest() {
            return Ok(name_error(base, None));
        }
        let unit = self.context.unit.get();
        let (first_globals, module) = (unit.first_globals(), unit.module_id());
        let globals = unit.names.borrow().globals();
        let mut scope = self.context.scope.borrow_mut();
        let locals = scope.as_ref().map_or_else(Vec::new, frame_locals);

        // CPython lists the locals, the globals and the builtins, and the
        // frame of the module lists its globals as its locals too.
        let factor = if scope.is_some() { 1 } else { 2 };
        let most =
            locals.len() + factor * (first_globals.len() + globals.len()) + names::BUILTINS.len();
        let limited = most >= suggest::MAX_CANDIDATE_ITEMS;
        // The number of globals of the module with a value is the number of
        // its ordered globals with a value.
        if limited {
            self.flag_globals(&globals, module);
        }
        let groups = candidate_groups(name, &locals, &first_globals, &globals);
        for group in &groups {
            let ordered = module.filter(|_| group.globals.len() > 1);
            self.flag_globals(&group.globals, ordered);
        }

        let mut frame = Frame {
            scope: scope.as_mut(),
            range: node.range(),
            captured: Vec::new(),
            captures: Vec::new(),
        };
        let mut steps = Vec::new();
        if let Some(attribute) = self_attribute {
            let test = self.self_test(&mut frame, attribute);
            steps.push(Step::first(test, format!("self.{name}")));
        }
        if limited && !found(&steps) {
            let mut always = factor * first_globals.len() + names::BUILTINS.len();
            let mut tests = Vec::new();
            for (binding, local) in &locals {
                match frame.bound(*binding, local) {
                    Test::Always => always += 1,
                    test => tests.push(test),
                }
            }
            // Only the frame of the module counts a global twice, and it
            // has no locals.
            let left = suggest::MAX_CANDIDATE_ITEMS.saturating_sub(always);
            steps.push(Step::Limit {
                max: i32::try_from(left.div_ceil(factor)).expect("a small limit"),
                module,
                tests,
            });
        }
        for group in groups {
            for (binding, local) in group.locals {
                if found(&steps) {
                    break;
                }
                steps.push(Step::first(frame.bound(binding, &local), local));
            }
            // What comes after a name that always has a value never runs.
            if found(&steps) {
                break;
            }
            match group.globals.len() {
                0 => {}
                1 => steps.extend(
                    (group.globals.into_iter())
                        .map(|(binding, global)| Step::first(Test::Binding(binding), global)),
                ),
                _ => steps.push(Step::Oldest(group.globals)),
            }
            if let Some(always) = group.always {
                steps.push(Step::first(Test::Always, always));
            }
        }
        let Frame {
            captured, captures, ..
        } = frame;
        let (import, or_import) = if names::STDLIB_MODULES.binary_search(&name).is_ok() {
            (
                format!(". Did you forget to import '{name}'?"),
                format!(" Or did you forget to import '{name}'?"),
            )
        } else {
            (String::new(), String::new())
        };
        drop(scope);
        let suggestion = Suggestion {
            steps,
            suggested: format!("'?{or_import}"),
            otherwise: import,
        };
        let hint = self.hint(suggestion, captures);
        Ok(name_error(base, hint.map(|hint| hint.value(captured))))
    }

    /// The attribute that the name `node` is when it comes after `self.`,
    /// and `None` when the frame has no `self` that may have it. CPython
    /// suggests `self.x` when `hasattr(self, "x")`, which runs the getter of
    /// a `property` as it prints the traceback, so a `property` is refused.
    fn self_attribute(&self, node: &ast::ExprName) -> Result<Option<SelfAttribute>, Error> {
        let name = node.id.as_str();
        let scope = self.context.scope.borrow();
        let own = match scope.as_ref() {
            Some(scope) => scope.self_var().map(|(binding, rep)| (binding, Some(rep))),
            None => {
                let names = self.namespace().borrow();
                match (names.vars.get("self"), names.funcs.get("self")) {
                    (Some(id), _) => {
                        Some((Binding::Global(*id), Some(self.vars.borrow().get(*id).rep)))
                    }
                    (_, Some(id)) => Some((Binding::Func(*id), None)),
                    _ => None,
                }
            }
        };
        let Some((binding, rep)) = own else {
            return Ok(None);
        };
        let class = match rep {
            Some(Rep::Object(class)) if scope.is_some() => class,
            rep => return Ok(has_attribute(rep, name).then_some(SelfAttribute::Always(binding))),
        };
        let classes = self.classes.borrow();
        let descendants = classes.descendants(class);
        if (descendants.iter()).any(|object| classes.is_property(*object, name)) {
            return Err(unsupported(
                node,
                "a name without a value that names a property of self",
            ));
        }
        let count = descendants.len();
        let objects: Vec<Holding> = (descendants.into_iter())
            .filter_map(|class| {
                if classes.has_attribute(class, name) {
                    return Some(Holding {
                        class,
                        field: None,
                        globals: Vec::new(),
                    });
                }
                let field = classes.optional_named(class, name);
                let globals = (classes.inherited(class, name))
                    .map_or_else(Vec::new, |inherited| inherited.chain);
                (field.is_some() || !globals.is_empty()).then_some(Holding {
                    class,
                    field,
                    globals,
                })
            })
            .collect();
        if objects.is_empty() {
            return Ok(None);
        }
        // An object of a subclass may have a field that the class of `self`
        // lacks, and a field without a value hides no attribute of the class.
        let every = objects.len() == count && objects.iter().all(Holding::always);
        Ok(Some(match every {
            true => SelfAttribute::Always(binding),
            false => SelfAttribute::Object {
                binding,
                class,
                objects,
            },
        }))
    }

    /// The test of whether `self` has `attribute`, in the frame `frame`.
    fn self_test(&self, frame: &mut Frame, attribute: SelfAttribute) -> Test {
        match attribute {
            SelfAttribute::Always(binding @ (Binding::Local(_) | Binding::Capture(_))) => {
                frame.bound(binding, "self")
            }
            SelfAttribute::Always(binding) => {
                self.flag_global(binding, None);
                Test::Binding(binding)
            }
            SelfAttribute::Object {
                binding,
                class,
                objects,
            } => Test::Attribute {
                index: frame.self_value(binding, Rep::Object(class)),
                class,
                objects,
            },
        }
    }

    /// Gives each global of `globals` a flag, and the order in which it gets
    /// a value among the globals of `ordered`.
    fn flag_globals(&self, globals: &[(Binding, String)], ordered: Option<ModuleId>) {
        for (binding, _) in globals {
            self.flag_global(*binding, ordered);
        }
    }

    /// [`Self::flag_globals`] for one global.
    fn flag_global(&self, binding: Binding, ordered: Option<ModuleId>) {
        match binding {
            Binding::Global(id) => {
                let mut vars = self.vars.borrow_mut();
                let var = vars.get_mut(id);
                var.flagged = true;
                var.ordered = var.ordered.or(ordered);
            }
            Binding::Func(id) => {
                let mut funcs = self.funcs.borrow_mut();
                let order = (funcs.ordered.get_mut(id.index())).expect("a function of the module");
                *order = order.or(ordered);
            }
            Binding::Import(id) => {
                let mut imports = self.imports.borrow_mut();
                let import = (imports.get_mut(id.index())).expect("an import of the program");
                import.ordered = import.ordered.or(ordered);
            }
            Binding::Class(id) => {
                let mut classes = self.classes.borrow_mut();
                let class = classes.get_mut(id);
                class.ordered = class.ordered.or(ordered);
            }
            Binding::Local(_) | Binding::Capture(_) => unreachable!("a global"),
        }
    }

    /// The `AttributeError` with `text` for the attribute `name` of the
    /// module `unit`, with the suggestion of CPython among the names of the
    /// module.
    pub(super) fn attribute_error(&self, unit: &Unit, name: &str, text: Expr) -> Hinted {
        let error = |hint| Hinted {
            class: Class::AttributeError,
            text,
            hint,
        };
        if self.in_doctest() {
            return error(None);
        }
        error(self.module_hint(unit, name, Vec::new()))
    }

    /// The hint of the `ImportError` of `name`, which suggests a name of the
    /// module `unit`. It suggests nothing when a global of `failed` has the
    /// value that comes with it.
    pub(super) fn import_hint(
        &self,
        unit: &Unit,
        name: &str,
        failed: Vec<(VarId, i32)>,
    ) -> Option<Expr> {
        self.module_hint(unit, name, failed)
    }

    /// The hint for `name`, which the module `unit` lacks, as
    /// [`Self::import_hint`] gives it.
    fn module_hint(&self, unit: &Unit, name: &str, failed: Vec<(VarId, i32)>) -> Option<Expr> {
        let missing = (unit.module_id(), name.to_owned(), failed);
        let known = self.hints.modules.borrow().get(&missing).cloned();
        let hint = known.unwrap_or_else(|| {
            let mut steps = self.module_steps(unit, name);
            if !steps.is_empty() {
                steps.splice(0..0, missing.2.iter().copied().map(Step::Stop));
            }
            let suggestion = Suggestion {
                steps,
                suggested: "'?".to_owned(),
                otherwise: String::new(),
            };
            let hint = self.hint(suggestion, Vec::new());
            (self.hints.modules.borrow_mut()).insert(missing, hint.clone());
            hint
        });
        hint.map(|hint| hint.value(Vec::new()))
    }

    /// The search of the name of the module `unit` that CPython suggests for
    /// `name`.
    fn module_steps(&self, unit: &Unit, name: &str) -> Vec<Step> {
        // CPython leaves out the names with `_` for a name without it.
        let listed = |candidate: &str| name.starts_with('_') || !candidate.starts_with('_');
        let always: Vec<_> = (unit.first_globals().into_iter())
            .filter(|global| listed(global))
            .collect();
        let globals: Vec<_> = (unit.names.borrow().globals().into_iter())
            .filter(|(_, global)| listed(global))
            .collect();
        for (binding, _) in &globals {
            if let Binding::Global(id) = binding {
                self.vars.borrow_mut().get_mut(*id).flagged = true;
            }
        }
        let always = (always.into_iter()).map(|global| (Test::Always, global.to_owned()));
        let globals = (globals.into_iter()).map(|(binding, name)| (Test::Binding(binding), name));
        near_steps(name, always.chain(globals).collect())
    }

    /// The hint of the `AttributeError` of `name`, an attribute that `class`
    /// itself lacks.
    pub(super) fn class_hint(&self, class: ClassId, name: &str) -> Option<Expr> {
        if self.in_doctest() {
            return None;
        }
        let listed = self.classes.borrow().listed(class, false);
        let suggestion = Suggestion {
            steps: listed_steps(class, &listed, name, name.starts_with('_')),
            suggested: "'?".to_owned(),
            otherwise: String::new(),
        };
        let hint = self.hint(suggestion, Vec::new());
        hint.map(|hint| hint.value(Vec::new()))
    }

    /// The hint of the `AttributeError` of `attr`, an attribute that the
    /// object in `held`, of `class`, lacks. CPython suggests a name with `_`
    /// for a name without it only when the `self` of the frame is the
    /// object.
    pub(super) fn object_hint(
        &self,
        attr: &ast::ExprAttribute,
        held: (Place, Rep),
        class: ClassId,
    ) -> Result<Option<Expr>, Error> {
        if self.in_doctest() {
            return Ok(None);
        }
        let name = self.attr_name(attr);
        let key = (class, name.to_owned());
        let known = self.hints.searches.borrow().get(&key).cloned();
        let steps = known.unwrap_or_else(|| {
            let listed = |all| self.object_steps_of(class, name, all);
            let all = listed(true);
            let public = match name.starts_with('_') {
                true => all.clone(),
                false => listed(false),
            };
            let steps = Rc::new(Searches { public, all });
            (self.hints.searches.borrow_mut()).insert(key, Rc::clone(&steps));
            steps
        });
        let Searches { public, all } = &*steps;
        let mut scope = self.context.scope.borrow_mut();
        let mut frame = Frame {
            scope: scope.as_mut(),
            range: attr.range(),
            captured: Vec::new(),
            captures: Vec::new(),
        };
        // The tests of the steps read the first capture.
        frame.capture(Captured::Value(read(held)), held.1);
        let steps = if public == all {
            all.clone()
        } else {
            match self.frame_self(&mut frame, attr, class)? {
                None => public.clone(),
                Some(Test::Always) => all.clone(),
                Some(test) => (std::iter::once(Step::When(test, all.clone())))
                    .chain(public.iter().cloned())
                    .collect(),
            }
        };
        let Frame {
            captured, captures, ..
        } = frame;
        drop(scope);
        let suggestion = Suggestion {
            steps,
            suggested: "'?".to_owned(),
            otherwise: String::new(),
        };
        let hint = self.hint(suggestion, captures);
        Ok(hint.map(|hint| hint.value(captured)))
    }

    /// The search of the name that CPython suggests for `name`, an attribute
    /// that an object of `class` lacks, among the names with `_` too when
    /// `all` is `true`. The classes whose objects have the same search share
    /// it, and the one of the most classes comes last, without a test.
    fn object_steps_of(&self, class: ClassId, name: &str, all: bool) -> Vec<Step> {
        let classes = self.classes.borrow();
        let mut searches: Vec<(Vec<Step>, Vec<ClassId>)> = Vec::new();
        let mut places = HashMap::new();
        for object in classes.descendants(class) {
            let listed = classes.listed(object, true);
            // An object that always has the attribute raises no error.
            if matches!(listed.get(name), Some(None)) {
                continue;
            }
            let steps = listed_steps(class, &listed, name, all);
            let place = *places.entry(steps.clone()).or_insert(searches.len());
            match searches.get_mut(place) {
                Some((_, objects)) => objects.push(object),
                None => searches.push((steps, vec![object])),
            }
        }
        searches.sort_by_key(|(_, objects)| objects.len());
        let (last, _) = searches.pop().unwrap_or_default();
        (searches.into_iter())
            .map(|(steps, objects)| Step::When(Test::Exact { class, objects }, steps))
            .chain(last)
            .collect()
    }

    /// How the function of a hint finds whether the `self` of `frame` is the
    /// object of `attr`, of `class`, which its first capture holds. `None`
    /// tells that it is another value.
    fn frame_self(
        &self,
        frame: &mut Frame,
        attr: &ast::ExprAttribute,
        class: ClassId,
    ) -> Result<Option<Test>, Error> {
        let Some(scope) = frame.scope.as_ref() else {
            return Ok(None);
        };
        if let Some(class) = &scope.class {
            let bound = class
                .namespace
                .iter()
                .rev()
                .find(|name| name.name == "self");
            return match bound.map(|bound| bound.value) {
                None | Some(BodyName::Missing) => Ok(None),
                Some(_) => Err(unsupported(attr, "a name self in the body of a class")),
            };
        }
        let Some((binding, Rep::Object(own))) = scope.self_var() else {
            return Ok(None);
        };
        let related = {
            let classes = self.classes.borrow();
            classes.chain(own).any(|base| base == class)
                || classes.chain(class).any(|base| base == own)
        };
        if !related {
            return Ok(None);
        }
        let reads_self = (attr.value.as_name_expr()).is_some_and(|name| name.id == "self");
        if reads_self && !scope.assigns_self && matches!(binding, Binding::Local(_)) {
            return Ok(Some(Test::Always));
        }
        let index = frame.self_value(binding, Rep::Object(own));
        Ok(Some(Test::Same { index, own, class }))
    }

    /// The hint of `suggestion`, whose tests read `captures`.
    fn hint(&self, suggestion: Suggestion, captures: Vec<Capture>) -> Option<Hint> {
        match suggestion.steps.as_slice() {
            [] if suggestion.otherwise.is_empty() => return None,
            [] => return Some(Hint::Text(suggestion.otherwise)),
            [
                Step::First {
                    test: Test::Always,
                    name,
                },
            ] => return Some(Hint::Text(suggestion.text(name))),
            _ => {}
        }
        let ty = self.func_type(Vec::new(), Rep::Str);
        if self.hint_call.get().is_none() {
            let call = Expr::CallValue {
                callee: Box::new(param(0, Rep::Func(ty))),
                args: Vec::new(),
                rep: Rep::Str,
                site: Site::Caller,
                limit: Site::Caller,
            };
            let body = vec![Stmt::Return(Some(call))];
            let call = self.generated(vec![Rep::Func(ty)], Rep::Str, body);
            self.hint_call.set(Some((ty, call)));
        }
        let key = (suggestion, captures);
        let known = self.hints.suggestions.borrow().get(&key).copied();
        let func = known.unwrap_or_else(|| {
            let code = self.reserve_quiet(Vec::new(), Rep::Str);
            let func = FuncCode {
                role: Role::Value {
                    ty,
                    captures: key.1.clone(),
                    kind: ValueKind::Plain,
                },
                ..self.func_of_sig(code, false, &[Rep::Int], key.0.body())
            };
            self.set_code(code, func);
            self.hints.suggestions.borrow_mut().insert(key, code);
            code
        });
        Some(Hint::Func(func, ty))
    }

    /// The code of `body`, the body of a function, after which the function
    /// may run more code of its own when the code raises a `NameError` or an
    /// `AttributeError`: the
    /// code around a `finally`, the body of a `try` that may catch the
    /// exception or of a `with`, and a handler whose name loses its value
    /// at its end.
    pub(super) fn resuming(&self, body: &[ast::Stmt]) -> Vec<TextRange> {
        struct Ranges<'l, 'a, 'db> {
            lowering: &'l Lowering<'a, 'db>,
            found: Vec<TextRange>,
        }
        impl Ranges<'_, '_, '_> {
            fn add(&mut self, body: &[ast::Stmt]) {
                if let (Some(first), Some(last)) = (body.first(), body.last()) {
                    self.found.push(first.range().cover(last.range()));
                }
            }
        }
        impl<'s> Visitor<'s> for Ranges<'_, '_, '_> {
            fn visit_stmt(&mut self, stmt: &'s ast::Stmt) {
                match stmt {
                    // Each one has a frame of its own.
                    ast::Stmt::FunctionDef(_) | ast::Stmt::ClassDef(_) => return,
                    ast::Stmt::Try(t) if !t.finalbody.is_empty() => self.found.push(t.range()),
                    ast::Stmt::Try(t) => {
                        for handler in &t.handlers {
                            let ast::ExceptHandler::ExceptHandler(handler) = handler;
                            if self.lowering.catches_name_error(handler.type_.as_deref()) {
                                self.add(&t.body);
                            }
                            if handler.name.is_some() {
                                self.add(&handler.body);
                            }
                        }
                    }
                    ast::Stmt::With(w) => {
                        if let Some(first) = w.items.first() {
                            self.found.push(TextRange::new(first.end(), w.end()));
                        }
                    }
                    _ => {}
                }
                walk_stmt(self, stmt);
            }

            fn visit_expr(&mut self, _: &'s ast::Expr) {}
        }
        let mut ranges = Ranges {
            lowering: self,
            found: Vec::new(),
        };
        ranges.visit_body(body);
        ranges.found
    }

    /// Returns `true` if an `except` of `type_` may catch a `NameError` or an
    /// `AttributeError`, `false` otherwise.
    fn catches_name_error(&self, type_: Option<&ast::Expr>) -> bool {
        match type_ {
            None => true,
            Some(ast::Expr::Tuple(tuple)) => {
                (tuple.elts.iter()).any(|elt| self.catches_name_error(Some(elt)))
            }
            Some(class) => match expr_shape(self.model(), class) {
                Some(Shape::Class(class)) => {
                    is_builtins(self.model().db(), class.file)
                        && matches!(
                            class.name.as_str(),
                            "NameError" | "AttributeError" | "Exception" | "BaseException"
                        )
                }
                _ => true,
            },
        }
    }
}

/// The `NameError` with `text` and `hint`.
fn name_error(text: String, hint: Option<Expr>) -> Hinted {
    Hinted {
        class: Class::NameError,
        text: Expr::Str(text),
        hint,
    }
}

/// A name that a module lacks, with the globals that
/// [`Lowering::import_hint`] tests.
pub(super) type Missing = (Option<ModuleId>, String, Vec<(VarId, i32)>);

/// What a traceback adds after the text of an error.
#[derive(Clone)]
pub(super) enum Hint {
    Text(String),
    /// The function that gives the text.
    Func(FuncId, FuncTypeId),
}

impl Hint {
    /// The value of [`Hinted::hint`], where `captured` is what the function
    /// captures.
    fn value(self, captured: Vec<Captured>) -> Expr {
        match self {
            Hint::Text(text) => Expr::Str(text),
            Hint::Func(func, ty) => Expr::Closure {
                func,
                ty,
                captures: (!captured.is_empty()).then_some(captured),
                defaults: Vec::new(),
            },
        }
    }
}

/// How the `self` of a frame has an attribute.
enum SelfAttribute {
    /// The object always has it, when `self` has a value.
    Always(Binding),
    /// `self`, of `class`, has it when it is one of `objects`.
    Object {
        binding: Binding,
        class: ClassId,
        objects: Vec<Holding>,
    },
}

/// A class whose objects have an attribute: while the field has a value or a
/// global of the class has one, and always when there is none of them.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Holding {
    class: ClassId,
    field: Option<FieldId>,
    globals: Vec<VarId>,
}

impl Holding {
    fn always(&self) -> bool {
        self.field.is_none() && self.globals.is_empty()
    }
}

/// How the function of a hint finds whether a name has a value.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Test {
    /// The name has a value.
    Always,
    /// The capture at the index, a `bool`, tells it.
    Flag(u32),
    /// A global, or the cell of a capture of the function of the hint, has
    /// a value.
    Binding(Binding),
    /// The `self` in the cell or in the value of the capture at `index`, of
    /// `class`, is an object of one of `objects`, with the value that the
    /// attribute needs.
    Attribute {
        index: u32,
        class: ClassId,
        objects: Vec<Holding>,
    },
    /// The object of the first capture, of `class`, or its class holds an
    /// attribute.
    Held { class: ClassId, holder: Holder },
    /// The object of the first capture, of `class`, is of exactly one of
    /// `objects`.
    Exact {
        class: ClassId,
        objects: Vec<ClassId>,
    },
    /// The `self` in the cell or in the value of the capture at `index`, of
    /// the class `own`, is the object of the first capture, of `class`.
    Same {
        index: u32,
        own: ClassId,
        class: ClassId,
    },
}

/// The object of `class` that the capture at `index` holds.
fn captured_object(index: u32, class: ClassId) -> Expr {
    Expr::Capture {
        index,
        rep: Rep::Object(class),
        check: None,
    }
}

/// Whether one of `tests` passes.
fn any(tests: impl DoubleEndedIterator<Item = Expr>) -> Expr {
    tests
        .rev()
        .fold(Expr::Bool(false), |rest, test| Expr::IfElse {
            cond: Box::new(test),
            then: Box::new(Expr::Bool(true)),
            else_: Box::new(rest),
        })
}

impl Test {
    fn cond(&self) -> Expr {
        match self {
            Test::Always => Expr::Bool(true),
            Test::Flag(index) => Expr::Capture {
                index: *index,
                rep: Rep::Bool,
                check: None,
            },
            Test::Binding(binding) => Expr::HasBinding(*binding),
            Test::Held { class, holder } => {
                let field = holder.field.map(|(owner, field)| {
                    let object = captured_object(0, *class);
                    let object = match owner == *class {
                        true => object,
                        false => Expr::Narrow {
                            value: Box::new(object),
                            rep: Rep::Object(owner),
                        },
                    };
                    Expr::HasValue {
                        object: Box::new(object),
                        class: owner,
                        field,
                    }
                });
                let globals = holder.globals.iter();
                any((field.into_iter())
                    .chain(globals.map(|var| Expr::HasBinding(Binding::Global(*var)))))
            }
            Test::Exact { class, objects } => any(objects.iter().map(|object| Expr::IsExact {
                value: Box::new(captured_object(0, *class)),
                class: *object,
            })),
            Test::Same { index, own, class } => Expr::IfElse {
                cond: Box::new(Expr::HasBinding(Binding::Capture(*index))),
                then: Box::new(Expr::Is(
                    Box::new(captured_object(*index, *own)),
                    Box::new(captured_object(0, *class)),
                )),
                else_: Box::new(Expr::Bool(false)),
            },
            Test::Attribute {
                index,
                class,
                objects,
            } => {
                let load = || captured_object(*index, *class);
                let either = |test, rest| Expr::IfElse {
                    cond: Box::new(test),
                    then: Box::new(Expr::Bool(true)),
                    else_: Box::new(rest),
                };
                let has = (objects.iter().rev()).fold(Expr::Bool(false), |else_, object| {
                    let Holding {
                        class: object,
                        field,
                        globals,
                    } = object;
                    let field = field.map(|field| Expr::HasValue {
                        object: Box::new(Expr::AsExact {
                            value: Box::new(load()),
                            class: *object,
                        }),
                        class: *object,
                        field,
                    });
                    let globals =
                        (globals.iter()).map(|var| Expr::HasBinding(Binding::Global(*var)));
                    let always = field.is_none() && globals.len() == 0;
                    let then = (field.into_iter().chain(globals).rev())
                        .fold(Expr::Bool(always), |rest, test| either(test, rest));
                    Expr::IfElse {
                        cond: Box::new(Expr::IsExact {
                            value: Box::new(load()),
                            class: *object,
                        }),
                        then: Box::new(then),
                        else_: Box::new(else_),
                    }
                });
                // A `self` without a value has no attribute.
                Expr::IfElse {
                    cond: Box::new(Expr::HasBinding(Binding::Capture(*index))),
                    then: Box::new(has),
                    else_: Box::new(Expr::Bool(false)),
                }
            }
        }
    }
}

/// A step of the search of a suggestion.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Step {
    /// Suggests `name` when `test` passes.
    First { test: Test, name: String },
    /// Goes on with the steps alone when the test passes.
    When(Test, Vec<Step>),
    /// Ends the search when the global, an `int`, has the value.
    Stop((VarId, i32)),
    /// Suggests the global that got a value first.
    Oldest(Vec<(Binding, String)>),
    /// Ends the search when the globals of `module` with a value and the
    /// tests of `tests` that pass are `max` or more.
    Limit {
        max: i32,
        module: Option<ModuleId>,
        tests: Vec<Test>,
    },
}

impl Step {
    fn first(test: Test, name: String) -> Step {
        Step::First { test, name }
    }
}

/// The search of the name that CPython suggests for `name` among
/// `candidates`, all different, when the nearest one wins and the order of
/// the names decides between two.
fn near_steps(name: &str, candidates: Vec<(Test, String)>) -> Vec<Step> {
    let mut steps = Vec::new();
    if candidates.len() >= suggest::MAX_CANDIDATE_ITEMS {
        let tests: Vec<_> = (candidates.iter())
            .map(|(test, _)| test.clone())
            .filter(|test| *test != Test::Always)
            .collect();
        let always = candidates.len() - tests.len();
        let max = suggest::MAX_CANDIDATE_ITEMS.saturating_sub(always);
        steps.push(Step::Limit {
            max: i32::try_from(max).expect("a small limit"),
            module: None,
            tests,
        });
    }
    let mut near: Vec<_> = (candidates.into_iter())
        .filter_map(|(test, candidate)| Some((distance(name, &candidate)?, candidate, test)))
        .collect();
    if near.is_empty() {
        return Vec::new();
    }
    near.sort_by(|(a, x, _), (b, y, _)| (a, x).cmp(&(b, y)));
    for (_, candidate, test) in near {
        if found(&steps) {
            break;
        }
        steps.push(Step::first(test, candidate));
    }
    steps
}

/// [`near_steps`] among the names of `listed`, which an object of `class`
/// or the class itself has. The names with `_` count only when `all` is
/// `true`.
fn listed_steps(class: ClassId, listed: &Listed, name: &str, all: bool) -> Vec<Step> {
    let candidates = (listed.iter())
        .filter(|(candidate, _)| all || !candidate.starts_with('_'))
        .map(|(candidate, holder)| {
            let test = match holder.clone() {
                None => Test::Always,
                Some(holder) => Test::Held { class, holder },
            };
            (test, candidate.clone())
        });
    near_steps(name, candidates.collect())
}

/// Returns `true` if the last step of `steps` always suggests its name,
/// `false` otherwise.
fn found(steps: &[Step]) -> bool {
    matches!(
        steps.last(),
        Some(Step::First {
            test: Test::Always,
            ..
        })
    )
}

/// The searches of the name that CPython suggests for an attribute that an
/// object lacks, among the names without `_` and among every name.
pub(super) struct Searches {
    public: Vec<Step>,
    all: Vec<Step>,
}

/// The search of the suggestion for a name without a value.
#[derive(PartialEq, Eq, Hash)]
pub(super) struct Suggestion {
    steps: Vec<Step>,
    /// The text after the name in the hint with a suggestion.
    suggested: String,
    /// The hint without a suggestion.
    otherwise: String,
}

impl Suggestion {
    /// The hint that suggests `name`.
    fn text(&self, name: &str) -> String {
        format!(". Did you mean: '{name}{}", self.suggested)
    }

    /// The code of the function that gives the hint, whose one local holds
    /// an `int`.
    fn body(&self) -> Vec<Stmt> {
        self.code(&self.steps)
    }

    fn code(&self, steps: &[Step]) -> Vec<Stmt> {
        let local = Place::Local(VarId::new(0));
        let load = || read((local, Rep::Int));
        let set = |value| Stmt::Assign {
            targets: vec![local],
            value,
        };
        let when = |cond, then| Stmt::If {
            cond,
            then,
            else_: Vec::new(),
        };
        let give = |text| vec![Stmt::Return(Some(Expr::Str(text)))];
        let mut body = Vec::new();
        for step in steps {
            match step {
                Step::First {
                    test: Test::Always,
                    name,
                } => {
                    body.extend(give(self.text(name)));
                    return body;
                }
                Step::First { test, name } => body.push(when(test.cond(), give(self.text(name)))),
                Step::When(test, steps) => body.push(when(test.cond(), self.code(steps))),
                Step::Stop((var, value)) => {
                    let var = read((Place::Global(*var), Rep::Int));
                    let stop = Expr::compare(var, CmpOp::Eq, Expr::Int(*value));
                    body.push(when(stop, give(self.otherwise.clone())));
                }
                Step::Oldest(globals) => {
                    body.push(set(Expr::Int(0)));
                    for (global, _) in globals {
                        let place = || Expr::BindingPlace(*global);
                        let older = Expr::logic(
                            LogicOp::Or,
                            Expr::compare(load(), CmpOp::Eq, Expr::Int(0)),
                            Expr::compare(place(), CmpOp::Lt, load()),
                        );
                        body.push(when(
                            Expr::HasBinding(*global),
                            vec![when(older, vec![set(place())])],
                        ));
                    }
                    let found = (globals.iter())
                        .map(|(global, name)| {
                            let cond =
                                Expr::compare(Expr::BindingPlace(*global), CmpOp::Eq, load());
                            when(cond, give(self.text(name)))
                        })
                        .collect();
                    body.push(when(Expr::compare(load(), CmpOp::Ne, Expr::Int(0)), found));
                }
                Step::Limit { max, module, tests } => {
                    body.push(set(module.map_or(Expr::Int(0), Expr::BoundGlobals)));
                    for test in tests {
                        let more = Expr::Arith {
                            op: ArithOp::Add,
                            left: Box::new(load()),
                            right: Box::new(Expr::Int(1)),
                            site: Site::Caller,
                        };
                        body.push(when(test.cond(), vec![set(more)]));
                    }
                    let full = Expr::compare(load(), CmpOp::Ge, Expr::Int(*max));
                    body.push(when(full, give(self.otherwise.clone())));
                }
            }
        }
        body.extend(give(self.otherwise.clone()));
        body
    }
}

/// The frame of a read that raises a `NameError`, whose hint runs after the
/// frame ends.
struct Frame<'s> {
    scope: Option<&'s mut Scope>,
    /// The range of the read.
    range: TextRange,
    /// What the function of the hint captures.
    captured: Vec<Captured>,
    captures: Vec<Capture>,
}

impl Frame<'_> {
    fn capture(&mut self, captured: Captured, rep: Rep) -> u32 {
        let cell = !matches!(captured, Captured::Value(_));
        self.captured.push(captured);
        self.captures.push(Capture { rep, cell });
        u32::try_from(self.captures.len() - 1).expect("fewer than 2^32 captures")
    }

    /// The scope, where a local or a capture is.
    fn scope(&mut self) -> &mut Scope {
        self.scope.as_mut().expect("the scope of a local")
    }

    /// Returns `true` if the frame may run more of its code after the read
    /// raises, `false` otherwise.
    fn resumes(&mut self) -> bool {
        let range = self.range;
        (self.scope().resuming.iter()).any(|code| code.contains_range(range))
    }

    /// Returns `true` if `name` is a parameter that no statement takes the
    /// value of, `false` otherwise.
    fn is_param(&mut self, name: &str) -> bool {
        let scope = self.scope();
        (scope.order.iter().take(scope.params)).any(|param| param == name)
            && !scope.unbound.contains(name)
    }

    /// The capture of the cell of `var`, which the local moves to.
    fn cell(&mut self, var: VarId) -> u32 {
        let local = self.scope().vars.get_mut(var);
        local.cell.get_or_insert(CellStart::Func);
        let rep = local.rep;
        self.capture(Captured::Cell(Place::Local(var)), rep)
    }

    /// Whether `binding`, the local or the capture `name`, has a value when
    /// the program writes the traceback.
    fn bound(&mut self, binding: Binding, name: &str) -> Test {
        match binding {
            Binding::Local(_) if self.is_param(name) => Test::Always,
            Binding::Local(var) => {
                // A function inside may assign the variable in a cell later.
                if self.scope().vars.get_mut(var).cell.is_some() || self.resumes() {
                    return Test::Binding(Binding::Capture(self.cell(var)));
                }
                self.scope().vars.get_mut(var).flagged = true;
                let flag = Captured::Value(Expr::HasBinding(binding));
                Test::Flag(self.capture(flag, Rep::Bool))
            }
            Binding::Capture(index) => match self.outer(index) {
                (true, rep) => {
                    let index = self.capture(Captured::Outer(index), rep);
                    Test::Binding(Binding::Capture(index))
                }
                (false, _) => Test::Always,
            },
            _ => unreachable!("a local of the frame"),
        }
    }

    /// Whether the capture at `index` of the function of the frame is a
    /// cell, with its rep.
    fn outer(&mut self, index: u32) -> (bool, Rep) {
        let capture = self.scope().capture_at(index);
        (capture.cell, capture.rep)
    }

    /// The capture of `binding`, the `self` of the frame, an object of
    /// `rep`.
    fn self_value(&mut self, binding: Binding, rep: Rep) -> u32 {
        match binding {
            Binding::Local(var) => {
                let moves = self.scope().vars.get_mut(var).cell.is_some()
                    || !self.is_param("self")
                    || (self.scope().assigns_self && self.resumes());
                match moves {
                    true => self.cell(var),
                    false => self.capture(Captured::Value(read((Place::Local(var), rep))), rep),
                }
            }
            Binding::Capture(index) => match self.outer(index) {
                (true, _) => self.capture(Captured::Outer(index), rep),
                (false, _) => {
                    let value = Expr::Capture {
                        index,
                        rep,
                        check: None,
                    };
                    self.capture(Captured::Value(value), rep)
                }
            },
            _ => unreachable!("a self of a class outside a function"),
        }
    }
}

/// The candidates at one distance from the name.
struct Group {
    /// The first local with a value wins, in the order of the frame. A
    /// local is a variable of the function or a capture.
    locals: Vec<(Binding, String)>,
    /// Otherwise the global that got a value first wins.
    globals: Vec<(Binding, String)>,
    /// Otherwise a name that the frame always has wins.
    always: Option<String>,
}

/// Returns `true` if a value of `rep` has the attribute `name`, `false`
/// otherwise. A `rep` of `None` stands for a function.
fn has_attribute(rep: Option<Rep>, name: &str) -> bool {
    let attributes = match rep {
        Some(Rep::Int) => names::INT_ATTRIBUTES,
        Some(Rep::Float) => names::FLOAT_ATTRIBUTES,
        Some(Rep::Bool) => names::BOOL_ATTRIBUTES,
        Some(Rep::Str) => names::STR_ATTRIBUTES,
        Some(Rep::None) => unreachable!("a variable of rep None"),
        Some(
            Rep::StrOrNone
            | Rep::Uniform
            | Rep::Object(_)
            | Rep::ObjectOrNone(_)
            | Rep::Array(_)
            | Rep::I64
            | Rep::I32
            | Rep::Func(_),
        ) => {
            unreachable!("a self of a union, of a class, of an I64 or of a function")
        }
        None => names::FUNCTION_ATTRIBUTES,
    };
    attributes.binary_search(&name).is_ok()
}

/// Returns `true` if CPython may suggest `candidate` for `name`, `false`
/// otherwise.
pub(super) fn may_suggest(name: &str, candidate: &str) -> bool {
    distance(name, candidate).is_some()
}

/// The distance from `name` to `candidate`, and `None` when CPython would
/// not suggest `candidate` for `name`.
fn distance(name: &str, candidate: &str) -> Option<usize> {
    if candidate == name {
        return None;
    }
    let max = suggest::max_distance(name, candidate);
    let distance = suggest::distance(name, candidate, max);
    (distance <= max).then_some(distance)
}

/// The locals of the frame of `scope`, in the order of CPython. The frame
/// lists the variables that its code captures after its own, in the order of
/// their names.
fn frame_locals(scope: &Scope) -> Vec<(Binding, String)> {
    let mut captures: Vec<(Binding, String)> = (scope.captures.iter().enumerate())
        .map(|(i, capture)| {
            let index = u32::try_from(i).expect("fewer than 2^32 captures");
            (Binding::Capture(index), capture.name.clone())
        })
        .collect();
    captures.sort_by(|(_, a), (_, b)| a.cmp(b));
    // CPython keeps each local that a function inside captures in a cell,
    // even where the compiler keeps a copy. A cell that is not a parameter
    // comes after the other locals, in the order of the names.
    let captured = scope.inner.names();
    let mut locals: Vec<_> = (scope.order.iter().enumerate())
        .filter_map(|(i, local)| {
            let id = scope.vars.find(local)?.0;
            let cell = i >= scope.params && captured.contains(local.as_str());
            Some((cell, (Binding::Local(id), local.clone())))
        })
        .collect();
    // The sort is stable, so the locals that are not cells keep their order.
    locals.sort_by(|(a, (_, x)), (b, (_, y))| a.then_some(x).cmp(&b.then_some(y)));
    (locals.into_iter().map(|(_, local)| local))
        .chain(captures)
        .collect()
}

/// The candidates for `name`, from the nearest group on, up to the first group
/// with a name that always has a value. The globals `first` of the module come
/// before the globals of the program.
fn candidate_groups(
    name: &str,
    locals: &[(Binding, String)],
    first: &[&str],
    globals: &[(Binding, String)],
) -> Vec<Group> {
    let mut by_distance: BTreeMap<usize, Group> = BTreeMap::new();
    for (id, local) in locals {
        if let Some(group) = group_of(&mut by_distance, name, local) {
            group.locals.push((*id, local.clone()));
        }
    }
    for global in first {
        if let Some(group) = group_of(&mut by_distance, name, global) {
            group.always.get_or_insert_with(|| (*global).to_owned());
        }
    }
    for (binding, global) in globals {
        if let Some(group) = group_of(&mut by_distance, name, global)
            && group.always.is_none()
        {
            group.globals.push((*binding, global.clone()));
        }
    }
    for builtin in names::BUILTINS {
        if let Some(group) = group_of(&mut by_distance, name, builtin) {
            group.always.get_or_insert_with(|| (*builtin).to_owned());
        }
    }
    let mut groups = Vec::new();
    for group in by_distance.into_values() {
        let last = group.always.is_some();
        groups.push(group);
        if last {
            break;
        }
    }
    groups
}

/// The group of the distance from `name` to `candidate`, and `None` when
/// CPython would not suggest `candidate` for `name`.
fn group_of<'m>(
    groups: &'m mut BTreeMap<usize, Group>,
    name: &str,
    candidate: &str,
) -> Option<&'m mut Group> {
    distance(name, candidate).map(|distance| {
        groups.entry(distance).or_insert_with(|| Group {
            locals: Vec::new(),
            globals: Vec::new(),
            always: None,
        })
    })
}

pub(super) fn unbound_local(name: &str) -> String {
    format!("cannot access local variable '{name}' where it is not associated with a value")
}

pub(super) fn free_variable(name: &str) -> String {
    format!(
        "cannot access free variable '{name}' where it is not associated with a value in \
         enclosing scope"
    )
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::group_of;
    use crate::ir::{Binding, VarId};

    /// The candidate that the `NameError` suggests for `name` when every
    /// candidate has a value, the first one of the nearest group.
    fn suggestion<'a>(candidates: &[&'a str], name: &str) -> Option<&'a str> {
        let mut groups = BTreeMap::new();
        for candidate in candidates {
            if let Some(group) = group_of(&mut groups, name, candidate) {
                group
                    .locals
                    .push((Binding::Local(VarId::new(0)), (*candidate).to_owned()));
            }
        }
        let (_, group) = groups.into_iter().next()?;
        let (_, first) = group.locals.into_iter().next()?;
        candidates
            .iter()
            .copied()
            .find(|candidate| *candidate == first)
    }

    /// Each name with its candidates, and what CPython 3.13 suggests.
    #[test]
    fn suggests_what_cpython_suggests() {
        assert_eq!(suggestion(&["abd", "abe"], "abc"), Some("abd"));
        assert_eq!(suggestion(&["xyz"], "abc"), None);
        assert_eq!(suggestion(&["total", "totals"], "Total"), Some("total"));
        assert_eq!(suggestion(&["Total", "tota"], "total"), Some("Total"));
        assert_eq!(suggestion(&["round", "counter"], "count"), Some("round"));
        assert_eq!(suggestion(&["name", "nomes", "none"], "nome"), Some("name"));
        assert_eq!(suggestion(&["y", "xx"], "x"), Some("xx"));
        assert_eq!(
            suggestion(
                &["aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaax"],
                "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaay"
            ),
            Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaax")
        );
        assert_eq!(
            suggestion(
                &[
                    "yayayayayayayayayayayayayayayayayayayayaya",
                    "xaxaxaxaxaxaxaxaxaxaxaxaxaxaxaxaxaxaxaxaxab"
                ],
                "xaxaxaxaxaxaxaxaxaxaxaxaxaxaxaxaxaxaxaxaxa"
            ),
            Some("xaxaxaxaxaxaxaxaxaxaxaxaxaxaxaxaxaxaxaxaxab")
        );
        assert_eq!(suggestion(&["cafe", "cafè"], "café"), Some("cafè"));
        assert_eq!(suggestion(&["abc", "abd"], "abc"), Some("abd"));
    }
}
