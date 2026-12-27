//! Statements.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;

use super::build::{read, read_held};
use super::class_value::Copies;
use super::exceptions::set_cause;
use super::expr::index_nodes;
use super::flow::{Declared, imported_name, is_added_import, is_pattern, live_body, live_clauses};
use super::params::{check_type_params, func_params};
use super::scope::ClassValue;
use super::shapes::{Shape, declared_shape, expr_shape, is_builtins};
use super::special::is_not_implemented;
use super::split::{HeldNode, Substitute};
use super::unpack::dict_part;
use super::yields::yield_from_value;
use super::{Lowering, unsupported};
use crate::Error;
use crate::cpython::Class;
use crate::ir::{ArithOp, Binding, ClassId, CmpOp, Expr, FuncId, Place, Rep, Site, Stmt};

/// The modules that a program may import. No import runs code in the
/// compiled program.
const MODULES: [&str; 6] = ["math", "enum", "dataclasses", "typing", "re", "sys"];

/// Returns `true` if `module` is a module of the library that a program may
/// import, `false` otherwise.
pub(super) fn is_library(module: &str) -> bool {
    MODULES.contains(&module)
}

/// The names of `typing` that the program reads in an annotation alone.
const ANNOTATION_NAMES: [&str; 25] = [
    "Callable",
    "ClassVar",
    "Dict",
    "Final",
    "Generator",
    "Iterable",
    "ItemsView",
    "Iterator",
    "KeysView",
    "List",
    "Literal",
    "LiteralString",
    "Mapping",
    "Never",
    "NoReturn",
    "NotRequired",
    "Optional",
    "Self",
    "Required",
    "Sequence",
    "Set",
    "Tuple",
    "TypeAlias",
    "Union",
    "ValuesView",
];

impl<'a> Lowering<'a, '_> {
    pub(super) fn body(&self, body: &'a [ast::Stmt]) -> Result<Vec<Stmt>, Error> {
        let mut lowered = Vec::new();
        for (i, stmt) in body.iter().enumerate() {
            if let ast::Stmt::FunctionDef(def) = stmt
                && self.is_overload(def)
            {
                lowered.extend(self.overload(def, body.get(i + 1))?);
                continue;
            }
            if let ast::Stmt::FunctionDef(def) = stmt
                && self.context.scope.borrow().is_none()
            {
                lowered.extend(self.defaults(def)?);
            }
            if let ast::Stmt::ClassDef(def) = stmt
                && !self.is_typed_dict(def)
                && !self.is_declared_protocol(def)
            {
                lowered.extend(self.class_body(def)?);
            }
            lowered.extend(match yield_from_value(stmt) {
                Some(y) => self.with_yield_from(y, || self.stmts(stmt))?,
                None => self.with_names_at(stmt, || self.stmts(stmt))?,
            });
            if let ast::Stmt::FunctionDef(def) = stmt
                && self.context.scope.borrow().is_none()
            {
                lowered.extend(self.bind_current(def));
            }
        }
        Ok(lowered)
    }

    /// The code of `stmt`, without what a `def` or a `class` adds to it.
    fn stmts(&self, stmt: &'a ast::Stmt) -> Result<Vec<Stmt>, Error> {
        match stmt {
            ast::Stmt::For(f) => self.for_(f),
            ast::Stmt::With(w) => self.with_(w),
            ast::Stmt::Expr(e) if let ast::Expr::YieldFrom(y) = &*e.value => {
                self.yield_from(y).map(|(stmts, _)| stmts)
            }
            stmt if is_added_import(stmt) => Ok(Vec::new()),
            ast::Stmt::Import(i) => self.import_modules(i),
            ast::Stmt::ImportFrom(i)
                if let Some(module) = self.source_of(self.context.unit.get(), i) =>
            {
                self.import_from(i, module)
            }
            ast::Stmt::ImportFrom(i) => self.import_library(i),
            // Each target of `a = b = value` may need its own conversion
            // of the value, and so its own assignment.
            ast::Stmt::Assign(a)
                if a.targets.iter().any(is_pattern)
                    || (a.targets.len() > 1 && !self.holds_type(Declared::Targets, &a.value)) =>
            {
                self.assign_all(a)
            }
            _ => Ok(self.stmt(stmt)?.into_iter().collect()),
        }
    }

    /// The assignment of the place of `def` among the `def`s of its name to
    /// the global that tells which function the name has, when the name has
    /// more than one `def`.
    fn bind_current(&self, def: &ast::StmtFunctionDef) -> Option<Stmt> {
        let func = self.def_func(def);
        let names = self.namespace().borrow();
        let (current, defs) = names.redefined.get(def.name.as_str())?;
        let place = defs.iter().position(|other| *other == func);
        let place = i32::try_from(place.expect("a def of the name")).expect("few defs");
        Some(Stmt::Assign {
            targets: vec![Place::Global(*current)],
            value: Expr::Int(place),
        })
    }

    /// The assignment of the default of each parameter of `def`, which the
    /// `def` evaluates once, in the order of the parameters.
    fn defaults(&self, def: &ast::StmtFunctionDef) -> Result<Vec<Stmt>, Error> {
        if !self
            .namespace()
            .borrow()
            .funcs
            .contains_key(def.name.as_str())
        {
            return Ok(Vec::new());
        }
        let func = self.def_func(def);
        let mut stmts = self.default_values(def, func)?;
        if !stmts.is_empty() {
            stmts.push(Stmt::Expr(self.value_refresher(func)));
        }
        Ok(stmts)
    }

    /// The assignment of the default of each parameter of `def`, the
    /// function `id`, in the order of the parameters.
    pub(super) fn default_values(
        &self,
        def: &ast::StmtFunctionDef,
        id: FuncId,
    ) -> Result<Vec<Stmt>, Error> {
        let sig = self.funcs.borrow().get(id).clone();
        func_params(def, sig.cls.is_some())
            .zip(&sig.fills)
            .filter_map(|(param, fill)| Some((param.default()?, fill.default()?)))
            .map(|(default, var)| {
                let rep = self.vars.borrow().get(var).rep;
                let value = self
                    .coerce(self.expr(default)?, rep)
                    .ok_or_else(|| unsupported(default, "a default of this type"))?;
                Ok(Stmt::Assign {
                    targets: vec![Place::Global(var)],
                    value,
                })
            })
            .collect()
    }

    fn stmt(&self, stmt: &'a ast::Stmt) -> Result<Option<Stmt>, Error> {
        match stmt {
            // An example of a docstring writes `Ellipsis` or the `repr` of a
            // `str`. Elsewhere the statement does nothing, as a docstring.
            ast::Stmt::Expr(e)
                if (e.value.is_ellipsis_literal_expr() || e.value.is_string_literal_expr())
                    && !self.in_doctest() =>
            {
                Ok(None)
            }
            ast::Stmt::Expr(e) if let ast::Expr::Yield(y) = &*e.value => self.yield_(y).map(Some),
            ast::Stmt::Expr(e) => {
                let value = self.expr(&e.value)?;
                // An example of a docstring writes the `repr` of the value
                // of each expression statement that is not `None`, as the
                // interactive prompt does.
                if self.in_doctest() && value.rep() != Rep::None {
                    // The prompt writes nothing for a value that is `None`
                    // when the example runs.
                    if self.may_be_none(value.rep(), &e.value) {
                        return Err(unsupported(&*e.value, "an example whose value may be None"));
                    }
                    let text = self.repr_of(value, &e.value, e.range())?;
                    let site = self.site(e.range());
                    let write = self.prelude_call_at("builtins", "write_line", vec![text], site)?;
                    return Ok(Some(Stmt::Expr(write)));
                }
                Ok(Some(Stmt::Expr(value)))
            }
            ast::Stmt::Assign(a) if a.targets.iter().any(|t| t.is_subscript_expr()) => {
                let [ast::Expr::Subscript(target)] = &*a.targets else {
                    return Err(unsupported(a, "this target"));
                };
                let value = self.expr(&a.value)?;
                self.assign_item(target, value).map(Some)
            }
            ast::Stmt::Assign(a) if self.holds_type(Declared::Targets, &a.value) => {
                self.type_assignment(&a.targets, Some(&a.value))
            }
            ast::Stmt::AnnAssign(
                ann @ ast::StmtAnnAssign {
                    value: Some(value), ..
                },
            ) if self.holds_type(Declared::Annotation(ann), value) => {
                self.type_assignment(std::slice::from_ref(&*ann.target), Some(value))
            }
            ast::Stmt::TypeAlias(t) => {
                check_type_params(t.type_params.as_deref())?;
                self.type_assignment(std::slice::from_ref(&*t.name), None)
            }
            ast::Stmt::Assign(a) if self.module_copy(&a.targets, &a.value).is_some() => {
                let (target, from) = self
                    .module_copy(&a.targets, &a.value)
                    .expect("a copy of a name of the module");
                let (from, rep) = self
                    .global_var(from)
                    .ok_or_else(|| unsupported(&*a.value, "a variable of this type"))?;
                // The copy asks whether `from` has a value.
                self.vars.borrow_mut().get_mut(from).flagged = true;
                let (to, _) = self.place(target, rep)?;
                Ok(Some(Stmt::Copy { from, to }))
            }
            ast::Stmt::Assign(a) => {
                let value = self.expr(&a.value)?;
                let [target] = &*a.targets else {
                    unreachable!("an assignment to one target");
                };
                if let ast::Expr::Attribute(attr) = target {
                    return self.assign_field(attr, value).map(Some);
                }
                let (place, value) = self.target(target, value)?;
                Ok(Some(Stmt::Assign {
                    targets: vec![place],
                    value,
                }))
            }
            // An annotation alone binds nothing.
            ast::Stmt::AnnAssign(ast::StmtAnnAssign { value: None, .. }) => Ok(None),
            ast::Stmt::AnnAssign(
                ann @ ast::StmtAnnAssign {
                    target,
                    value: Some(value),
                    ..
                },
            ) => {
                let annotation = if self.in_prelude() && value.is_call_expr() {
                    self.rep_of(declared_shape(self.model(), ann))
                        .map(|rep| (self.context.unit.get().file, value.range(), rep))
                } else {
                    None
                };
                let outer = self.context.annotation.replace(annotation);
                let lowered = self.expr(value);
                self.context.annotation.set(outer);
                if let ast::Expr::Attribute(attr) = &**target {
                    return self.assign_field(attr, lowered?).map(Some);
                }
                let (target, value) = self.target(target, lowered?)?;
                Ok(Some(Stmt::Assign {
                    targets: vec![target],
                    value,
                }))
            }
            ast::Stmt::AugAssign(a)
                if let ast::Expr::Attribute(attr) = &*a.target
                    && let Some(class) = self.class_named(&*attr.value) =>
            {
                let (var, rep) = self.own_attribute(attr, class)?;
                let left = self.class_attribute(attr, class)?;
                let right = self.expr(&a.value)?;
                let value = self.augmented(a, a.op, (left, &a.target), (right, &a.value))?;
                let value = self.not_staticmethod(attr, self.coerced(attr, value, rep)?)?;
                Ok(Some(Stmt::Assign {
                    targets: vec![Place::Global(var)],
                    value,
                }))
            }
            ast::Stmt::AugAssign(a)
                if let ast::Expr::Attribute(attr) = &*a.target
                    && let Some(types) = self.attribute_union(&attr.value, &attr.attr) =>
            {
                self.augmented_union_field(a, attr, types).map(Some)
            }
            ast::Stmt::AugAssign(a)
                if let ast::Expr::Attribute(attr) = &*a.target
                    && let Some(class) = self.property_class(attr) =>
            {
                self.augmented_property(a, attr, class).map(Some)
            }
            ast::Stmt::AugAssign(ast::StmtAugAssign {
                target, op, value, ..
            }) if let ast::Expr::Attribute(attr) = &**target => {
                let (object, class, field, rep) = self.updated_field(attr)?;
                self.assigned_field(class, &attr.attr);
                let left = self.object_attribute(target, attr, Expr::Target(class), class)?;
                let right = self.expr(value)?;
                let value = self.augmented(stmt, *op, (left, &**target), (right, &**value))?;
                let value = self
                    .coerce(value, rep)
                    .ok_or_else(|| unsupported(attr, "a field with values of two types"))?;
                Ok(Some(Stmt::UpdateField {
                    object,
                    class,
                    field,
                    value,
                }))
            }
            ast::Stmt::AugAssign(a) if let ast::Expr::Subscript(target) = &*a.target => {
                self.augmented_item(a, target).map(Some)
            }
            ast::Stmt::AugAssign(a) => {
                let ast::Expr::Name(name) = &*a.target else {
                    return Err(unsupported(&*a.target, "this target"));
                };
                let left = self.load(name)?;
                let right = self.expr(&a.value)?;
                let value = self.augmented(a, a.op, (left, &a.target), (right, &a.value))?;
                let (target, value) = self.target(&a.target, value)?;
                Ok(Some(Stmt::Assign {
                    targets: vec![target],
                    value,
                }))
            }
            ast::Stmt::If(i) => {
                let mut else_ = Vec::new();
                // Each `elif` is an `if` in the `else` of the clause before it.
                for (test, body) in live_clauses(i).rev() {
                    else_ = match test {
                        Some(test) => vec![Stmt::If {
                            cond: self.truth_of(test)?,
                            then: self.body(body)?,
                            else_,
                        }],
                        None => self.body(body)?,
                    };
                }
                Ok(else_.pop())
            }
            ast::Stmt::While(w) => Ok(Some(Stmt::While {
                cond: self.truth_of(&w.test)?,
                body: self.body(live_body(&w.test, true, &w.body))?,
                else_: self.body(live_body(&w.test, false, &w.orelse))?,
            })),
            ast::Stmt::Break(_) => Ok(Some(Stmt::Break)),
            ast::Stmt::Continue(_) => Ok(Some(Stmt::Continue)),
            // `declare_vars` and `func` read the names.
            ast::Stmt::Pass(_) | ast::Stmt::Global(_) => Ok(None),
            ast::Stmt::FunctionDef(def) => {
                if self.context.scope.borrow().is_some() {
                    return self.inner_def(def).map(Some);
                }
                Ok(Some(Stmt::Def(self.def_func(def))))
            }
            ast::Stmt::ClassDef(def) if self.is_typed_dict(def) => self.typed_dict_stmt(def),
            ast::Stmt::ClassDef(def) if self.is_declared_protocol(def) => {
                self.protocol_stmt(def).map(Some)
            }
            ast::Stmt::ClassDef(def) => Ok(Some(Stmt::Class(self.class_of(def)?))),
            ast::Stmt::Return(r) => self.return_(r).map(Some),
            ast::Stmt::Raise(r) => self.raise(r).map(Some),
            ast::Stmt::Try(t) => self.try_(t).map(Some),
            ast::Stmt::Assert(a) => {
                let arg = a
                    .msg
                    .as_deref()
                    .map(|msg| self.exception_arg(msg))
                    .transpose()?;
                // The traceback marks the condition, and the program
                // evaluates the text only when the condition is false.
                Ok(Some(Stmt::If {
                    cond: self.truth_of(&a.test)?,
                    then: Vec::new(),
                    else_: vec![self.raise_object(
                        self.prelude_class_named("exceptions", "AssertionError"),
                        arg,
                        self.site(a.test.range()),
                    )],
                }))
            }
            // CPython deletes each target in order, after the targets
            // before it.
            ast::Stmt::Delete(d) => {
                let stmts = (d.targets.iter())
                    .map(|target| match target {
                        ast::Expr::Name(name) => self.delete_name(name),
                        ast::Expr::Attribute(attr) => self.delete_field(attr),
                        ast::Expr::Subscript(sub) => self.delete_item(sub),
                        target => Err(unsupported(target, "a del of this target")),
                    })
                    .collect::<Result<_, _>>()?;
                Ok(Some(Stmt::Expr(Expr::Block {
                    stmts,
                    value: Box::new(Expr::None),
                })))
            }
            _ => Err(unsupported(stmt, "this statement")),
        }
    }

    /// The `del` of the variable `name`, which raises the error of a read
    /// when the variable has no value, as in CPython.
    fn delete_name(&self, name: &ast::ExprName) -> Result<Stmt, Error> {
        if self.reads_class_names() {
            // The `del` deletes no name of the module.
            let Some(ClassValue::Attribute(var, _)) = self.body_value(&name.id) else {
                return Err(unsupported(name, "a del of this name in a class"));
            };
            self.vars.borrow_mut().get_mut(var).flagged = true;
            return Ok(Stmt::Unbind(Place::Global(var)));
        }
        let read = self.load(name)?;
        let Some((place, _)) = self.find_var(name.id.as_str()) else {
            return Err(unsupported(name, "a del of this target"));
        };
        Ok(Stmt::Expr(Expr::Block {
            stmts: vec![Stmt::Expr(read), Stmt::Unbind(place)],
            value: Box::new(Expr::None),
        }))
    }

    /// The `del` of `target`, an item of an object with `__delitem__` or a
    /// slice of a list. The object runs before the index, as in CPython.
    /// The compiler has no object of `slice` to give the method.
    fn delete_item(&self, target: &ast::ExprSubscript) -> Result<Stmt, Error> {
        self.converting(target, || {
            let object = self.expr(&target.value)?;
            if let Some(protocol) = self.protocol_value(&object, &target.value) {
                let (args, held) = self.protocol_operands(vec![object], &index_nodes(target))?;
                let (owned, class) = (target.clone(), protocol.clone());
                let call = self.protocol_op(
                    target,
                    &protocol,
                    (args, 0, Rep::None),
                    move |this, mut ops| {
                        let object = ops.swap_remove(0);
                        let method = (&class, "__delitem__");
                        let operands = (vec![&*owned.slice], &*held);
                        this.in_arm(&owned, method, operands, object, |object| {
                            let stmt = this.delete_item_of(&owned, object)?;
                            Ok(Expr::block(vec![stmt], Expr::None))
                        })
                    },
                )?;
                return Ok(Stmt::Expr(call));
            }
            self.delete_item_of(target, object)
        })
    }

    /// The `del` of `target`, an item of `object`, the lowered value of the
    /// target.
    fn delete_item_of(&self, target: &ast::ExprSubscript, object: Expr) -> Result<Stmt, Error> {
        if let ast::Expr::Slice(slice) = &*target.slice {
            if self.list_object(object.rep()).is_none() {
                return Err(unsupported(target, "a del of this target"));
            }
            let name = match slice.step {
                Some(_) => "del_slice_step",
                None => "del_slice",
            };
            let args = std::iter::once(object)
                .chain(self.list_slice_bounds(slice)?)
                .collect();
            return self.list_call(target, name, args).map(Stmt::Expr);
        }
        let deletes =
            (object.rep().class()).is_some_and(|class| self.method(class, "__delitem__").is_some());
        if !deletes {
            return Err(unsupported(target, "a del of this target"));
        }
        let index = self.item_index(&object, target)?;
        self.special_delitem(target, object, index).map(Stmt::Expr)
    }

    /// The index of `target`, an item of `container`. A list takes an
    /// `int`, and the call of its method converts an object with
    /// `__index__` itself.
    fn item_index(&self, container: &Expr, target: &ast::ExprSubscript) -> Result<Expr, Error> {
        let index = self.expr(&target.slice)?;
        if self.list_object(container.rep()).is_some() && !self.indexes(index.rep()) {
            return self.int_value(index, &*target.slice);
        }
        Ok(index)
    }

    /// The assignment of a type to `targets`, which the program reads in
    /// an annotation and in a call alone. The `value` of the
    /// type reads its names, and a `type` statement gives no value, since it
    /// reads the value when the program asks for it. Each target holds `True`, which tells that it has a value.
    fn type_assignment(
        &self,
        targets: &[ast::Expr],
        value: Option<&ast::Expr>,
    ) -> Result<Option<Stmt>, Error> {
        let reads = value.map_or(Ok(Vec::new()), |value| self.type_reads(value))?;
        let targets = targets
            .iter()
            .map(|target| Ok(self.place(target, Rep::Bool)?.0))
            .collect::<Result<_, Error>>()?;
        Ok(Some(Stmt::Assign {
            targets,
            value: Expr::block(reads, Expr::Bool(true)),
        }))
    }

    /// Returns `true` if `node`, a value of `rep`, may be `None`, `false`
    /// otherwise. A uniform value may be `None` unless its type is a union
    /// without `None`.
    fn may_be_none(&self, rep: Rep, node: &ast::Expr) -> bool {
        match rep {
            Rep::StrOrNone | Rep::ObjectOrNone(_) => true,
            Rep::Uniform => match expr_shape(self.model(), node) {
                Some(Shape::Union(shapes)) => shapes.iter().any(|s| matches!(s, Shape::None)),
                shape => !self.is_number_shape(shape),
            },
            _ => false,
        }
    }

    fn for_(&self, f: &'a ast::StmtFor) -> Result<Vec<Stmt>, Error> {
        if f.is_async {
            return Err(unsupported(f, "this statement"));
        }
        let items = (self.context.scope.borrow().as_ref())
            .and_then(|scope| scope.items.as_ref())
            .filter(|items| items.loops.contains(&f.range))
            .map(|items| items.vars.clone());
        // A body that the items do not fit, as `x + 1` for an item of
        // `str` in a branch that never runs for it, goes back to the loop.
        if let Some(items) = items {
            if let Ok(stmts) = self.for_items(f, &items) {
                return Ok(stmts);
            }
            let read = (self.context.scope.borrow().as_ref())
                .and_then(|scope| scope.items.as_ref())
                .is_some_and(|items| items.tuple);
            if !read {
                self.declare_rest_tuple(f)?;
            }
        }
        let iter = (&*f.iter, false);
        self.for_loop(&f.target, iter, &mut || self.body(&f.body), &f.orelse)
    }

    /// `f`, a `for` over `*args` in a copy with a parameter for each item,
    /// with the body once for each of `items`, where a read of the target
    /// reads the item. Without a `break` or a `continue`, the bodies follow
    /// one another, and otherwise a counter picks the body at each turn.
    fn for_items(
        &self,
        f: &'a ast::StmtFor,
        items: &[(crate::ir::VarId, Rep)],
    ) -> Result<Vec<Stmt>, Error> {
        let ast::Expr::Name(target) = &*f.target else {
            unreachable!("a for over the items with a name as the target");
        };
        let reads = super::flow::reads_of(&f.body, target.id.as_str());
        let mut bodies = Vec::new();
        for (var, rep) in items {
            let loads = reads
                .iter()
                .map(|range| (*range, Substitute::Local(*var, *rep)));
            self.context.substitutes.borrow_mut().extend(loads);
            let body = self.body(&f.body);
            (self.context.substitutes.borrow_mut()).retain(|(range, _)| !reads.contains(range));
            bodies.push(body?);
        }
        let else_ = self.body(&f.orelse)?;
        if !super::flow::jumps(&f.body) {
            return Ok(bodies.into_iter().flatten().chain(else_).collect());
        }
        let counter = self.hidden_var(Rep::Int);
        let chosen = (bodies.into_iter().enumerate().rev()).fold(Vec::new(), |rest, (i, body)| {
            let i = i32::try_from(i).expect("fewer than 2^31 items");
            vec![Stmt::If {
                cond: Expr::Compare(
                    Box::new(Expr::Load {
                        place: counter,
                        rep: Rep::Int,
                        check: None,
                    }),
                    vec![(CmpOp::Eq, Expr::Int(i))],
                ),
                then: body,
                else_: rest,
            }]
        });
        let count = i32::try_from(items.len()).expect("fewer than 2^31 items");
        Ok(vec![Stmt::ForRange {
            var: counter,
            start: Expr::Int(0),
            stop: Expr::Int(count),
            step: Expr::Int(1),
            body: chosen,
            else_,
            site: self.site(f.iter.range()),
        }])
    }

    /// The iterator of a `for` with `target` over `seq`, the value of
    /// `iter`, a uniform value of one of `reps`. Each type gives its own
    /// iterator, as a copy of `Iter` for the items of the target, which
    /// [`Self::loop_iter`] gives.
    fn union_iter(
        &self,
        target: &ast::Expr,
        (iter, twice): (&ast::Expr, bool),
        (seq, reps): (Expr, Vec<Rep>),
        site: Site,
    ) -> Result<Expr, Error> {
        self.loop_item_shape(target, iter)
            .and_then(|shape| self.type_arg(shape))
            .ok_or_else(|| unsupported(iter, "a for over this type"))?;
        let class = Rep::Object(self.prelude_class_named("iterators", "Iter"));
        self.each_iter((iter, seq), Some(reps), class, &|seq| {
            self.loop_iter((iter, twice), seq, site)
        })
    }

    /// `for target in iter` with the code that `body` gives, which the
    /// lowering lowers once the target has its value, and the `else` of
    /// `else_`. A loop over a list or a `str` is a `while` over an index.
    /// The test reads the length of the list each time, so an `append` in
    /// the body makes the loop longer, as the iterator of CPython does.
    /// The iterable runs once, before the loop. `twice` is `true` for a
    /// loop of a comprehension, as [`Self::loop_iter`] takes it.
    pub(super) fn for_loop(
        &self,
        target: &ast::Expr,
        (iter, twice): (&ast::Expr, bool),
        body: &mut dyn FnMut() -> Result<Vec<Stmt>, Error>,
        else_: &'a [ast::Stmt],
    ) -> Result<Vec<Stmt>, Error> {
        if let Some(range) = self.range_call(iter) {
            return self
                .for_range(target, range, body, else_)
                .map(|stmt| vec![stmt]);
        }
        let site = self.site(iter.range());
        if self.dict_loop(iter).is_some() {
            let value = self.loop_iterable(iter)?;
            let it = self.iter_from(iter, value, site)?;
            return self.for_iter((target, iter), it, site, body, else_);
        }
        let mut seq = self.loop_iterable(iter)?;
        if let Some(reps) = self.union_reps(&seq, iter) {
            let it = self.union_iter(target, (iter, twice), (seq, reps), site)?;
            return self.for_iter((target, iter), it, site, body, else_);
        }
        // A loop over a list or a tuple reads the items by an index, which
        // costs less than the iterator of the class.
        let by_iterator = self.flag_of(iter).is_some()
            || match seq.rep() {
                Rep::Object(class) => {
                    self.list_object(seq.rep()).is_none()
                        && self.tuple_copy(seq.rep()).is_none()
                        && (self.is_iterator(class)
                            || self.own_iter(class).is_some()
                            || self.program_method(class, "__iter__").is_some())
                }
                Rep::Uniform => self.structure(iter).is_some() || self.protocol_of(iter).is_some(),
                _ => false,
            };
        if by_iterator {
            let it = self.loop_iter((iter, twice), seq, site)?;
            return self.for_iter((target, iter), it, site, body, else_);
        }
        // A tuple of a fixed length becomes a tuple of the copy of `Tuple`
        // for the join of the types of its items, as the target takes.
        if let Some(class) = self.tuple_object(seq.rep()) {
            // The body of a `for` over `()` never runs, and the checker
            // gives its target no type.
            if self.is_empty_tuple(class) {
                let mut stmts = vec![Stmt::Expr(seq)];
                stmts.extend(self.body(else_)?);
                return Ok(stmts);
            }
            seq = self.as_copy(iter, seq)?.1;
        }
        let rep = seq.rep();
        let list = self.list_object(rep);
        let copy = self.tuple_copy(rep);
        if rep != Rep::Str && list.is_none() && copy.is_none() {
            return Err(unsupported(iter, "a for over this type"));
        }
        let (seq_var, index) = (self.hidden_var(rep), self.hidden_var(Rep::Int));
        let read = |place, rep| {
            Box::new(Expr::Load {
                place,
                rep,
                check: None,
            })
        };
        // A list reads its length and its array at each turn, as the
        // iterator of a list of CPython does.
        let (item, len) = match (list, copy) {
            (Some(class), _) => {
                let field = |name| {
                    let (field, field_rep) = self.named_field(class, name);
                    Box::new(Expr::Field {
                        object: read(seq_var, rep),
                        class,
                        field,
                        rep: field_rep,
                    })
                };
                let item = Expr::Item {
                    array: field("items"),
                    index: read(index, Rep::Int),
                    rep: self.list_item_of(rep).expect("a list"),
                };
                (item, *field("length"))
            }
            (None, Some(class)) => {
                let items = || self.copy_items(*read(seq_var, rep), class);
                let item = Expr::Item {
                    array: Box::new(items()),
                    index: read(index, Rep::Int),
                    rep: self.copy_item(class),
                };
                (item, Expr::ArrayLen(Box::new(items())))
            }
            (None, None) => {
                let item = Expr::Index {
                    value: read(seq_var, rep),
                    index: read(index, Rep::Int),
                    site,
                };
                let len = Expr::Len {
                    operand: read(seq_var, rep),
                    site,
                };
                (item, len)
            }
        };
        let mut lowered = self.assign_to(target, self.loop_value(target, iter, item)?)?;
        lowered.push(Stmt::Assign {
            targets: vec![index],
            value: Expr::Arith {
                op: ArithOp::Add,
                left: read(index, Rep::Int),
                right: Box::new(Expr::Int(1)),
                site,
            },
        });
        lowered.extend(body()?);
        Ok(vec![
            Stmt::Assign {
                targets: vec![seq_var],
                value: seq,
            },
            Stmt::Assign {
                targets: vec![index],
                value: Expr::Int(0),
            },
            Stmt::While {
                cond: Expr::Compare(read(index, Rep::Int), vec![(CmpOp::Lt, len)]),
                body: lowered,
                else_: self.body(else_)?,
            },
        ])
    }

    /// The assignment of `value` to `target`, an item or a slice. The value
    /// runs first, then the container and then the index, as in CPython.
    pub(super) fn assign_item(
        &self,
        target: &ast::ExprSubscript,
        value: Expr,
    ) -> Result<Stmt, Error> {
        self.converting(target, || {
            let container = self.expr(&target.value)?;
            if let Some(protocol) = self.protocol_value(&container, &target.value) {
                let (args, held) =
                    self.protocol_operands(vec![value, container], &index_nodes(target))?;
                let (owned, class) = (target.clone(), protocol.clone());
                let call = self.protocol_op(
                    target,
                    &protocol,
                    (args, 1, Rep::None),
                    move |this, mut ops| {
                        let container = ops.remove(1);
                        let value = (this.item_in_arm(&class, container.rep(), ops.remove(0)))
                            .ok_or_else(|| unsupported(&owned, "an assignment of this type"))?;
                        let method = (&class, "__setitem__");
                        let operands = (vec![&*owned.slice], &*held);
                        this.in_arm(&owned, method, operands, container, |container| {
                            let stmt = this.assign_item_of(&owned, value, container)?;
                            Ok(Expr::block(vec![stmt], Expr::None))
                        })
                    },
                )?;
                return Ok(Stmt::Expr(call));
            }
            self.assign_item_of(target, value, container)
        })
    }

    /// The assignment of `value` to `target`, an item or a slice of
    /// `container`, the lowered value of the target.
    fn assign_item_of(
        &self,
        target: &ast::ExprSubscript,
        value: Expr,
        container: Expr,
    ) -> Result<Stmt, Error> {
        if let ast::Expr::Slice(slice) = &*target.slice
            && self.list_object(container.rep()).is_some()
        {
            return self.assign_slice(target, slice, container, value);
        }
        if container.rep().class().is_some() {
            let index = self.expr(&target.slice)?;
            let call = self.special_setitem(target, value, container, index)?;
            return Ok(Stmt::Expr(call));
        }
        match container.rep() {
            // A builder of the prelude is a `str` that its code writes one
            // code point at a time.
            Rep::Str if self.in_prelude() => Ok(Stmt::StrSet {
                builder: container,
                index: self.expr(&target.slice)?,
                value,
            }),
            _ => Err(unsupported(target, "an assignment to an item of this type")),
        }
    }

    /// `container[slice] = items` of `target`, where `container` is a
    /// list, which puts the items of `items`, a list of the same type, in
    /// place of the items of the slice. The items run first, then the
    /// list and then the bounds, as in CPython.
    fn assign_slice(
        &self,
        target: &ast::ExprSubscript,
        slice: &ast::ExprSlice,
        container: Expr,
        items: Expr,
    ) -> Result<Stmt, Error> {
        if items.rep() != container.rep() {
            return Err(unsupported(
                target,
                "an assignment to a slice of a value of this type",
            ));
        }
        let name = match slice.step {
            Some(_) => "set_slice_step",
            None => "set_slice",
        };
        let args = [items, container]
            .into_iter()
            .chain(self.list_slice_bounds(slice)?)
            .collect();
        self.list_call(target, name, args).map(Stmt::Expr)
    }

    /// `a`, an operator with assignment on the item `target`, as
    /// `xs[i] += 1`. The container and the index run once, and then come
    /// `__getitem__`, the value on the right, the operator and
    /// `__setitem__`, as in CPython. An index of a class with `__index__`
    /// gives its `int` to each of the two methods.
    fn augmented_item(
        &self,
        a: &ast::StmtAugAssign,
        target: &ast::ExprSubscript,
    ) -> Result<Stmt, Error> {
        self.converting(target, || {
            let container = self.expr(&target.value)?;
            if container.rep().class().is_none() {
                return Err(unsupported(target, "an assignment to an item of this type"));
            }
            if let ast::Expr::Slice(slice) = &*target.slice {
                return self.augmented_slice(a, target, slice, container);
            }
            let index = self.item_index(&container, target)?;
            let mut stmts = Vec::new();
            let container = self.hold(&mut stmts, container);
            let index = self.hold(&mut stmts, index);
            let item = self.special_getitem(target, read(container), read(index))?;
            let left = self.narrowed_place(&*a.target, item, "the item", target.range())?;
            let right = self.expr(&a.value)?;
            let value = self.augmented(a, a.op, (left, &a.target), (right, &a.value))?;
            let set = self.special_setitem(target, value, read(container), read(index))?;
            Ok(Stmt::Expr(Expr::Block {
                stmts,
                value: Box::new(set),
            }))
        })
    }

    /// `a`, an operator with assignment on the slice `slice` of
    /// `container`, as `xs[1:] += ys`. The list and the bounds run once,
    /// and then come the slice, the value on the right, the operator on the
    /// slice and the assignment to the slice, as in CPython.
    fn augmented_slice(
        &self,
        a: &ast::StmtAugAssign,
        target: &ast::ExprSubscript,
        slice: &ast::ExprSlice,
        container: Expr,
    ) -> Result<Stmt, Error> {
        if self.list_object(container.rep()).is_none() {
            return Err(unsupported(
                target,
                "an operator with assignment on a slice of this type",
            ));
        }
        // CPython gives the `int` of a bound of a class with `__index__`
        // to the slice and again to the assignment.
        let bounds = [&slice.lower, &slice.upper, &slice.step];
        if let Some(bound) = (bounds.into_iter().flatten()).find(|bound| self.has_index(bound)) {
            return Err(unsupported(
                &**bound,
                "an operator with assignment on a slice with a bound of this type",
            ));
        }
        let mut stmts = Vec::new();
        let container = self.hold(&mut stmts, container);
        // A bound of `None` stays a constant, which no variable holds.
        let bounds: Vec<Option<(Place, Rep)>> = self
            .list_slice_bounds(slice)?
            .into_iter()
            .map(|bound| match bound {
                Expr::None => None,
                bound => Some(self.hold(&mut stmts, bound)),
            })
            .collect();
        let bounds = || bounds.iter().map(|bound| bound.map_or(Expr::None, read));
        let (get, set) = match slice.step {
            Some(_) => ("slice_step", "set_slice_step"),
            None => ("slice_of", "set_slice"),
        };
        let args = std::iter::once(read(container)).chain(bounds());
        let left = self.list_call(target, get, args.collect())?;
        let right = self.expr(&a.value)?;
        let value = self.augmented(a, a.op, (left, &a.target), (right, &a.value))?;
        if value.rep() != container.1 {
            return Err(unsupported(
                a,
                "an operator with assignment on a slice of this type",
            ));
        }
        let args = [value, read(container)].into_iter().chain(bounds());
        let set = self.list_call(target, set, args.collect())?;
        Ok(Stmt::Expr(Expr::Block {
            stmts,
            value: Box::new(set),
        }))
    }

    /// The `dict` or `set` of `iter` and the part of the `dict` that a loop
    /// over `iter` goes over, when the loop takes the iterator of the
    /// prelude: `d` and `Some("items")` for `d.items()`, and `s` and `None`
    /// for a `set` `s`. `None` for another `iter`.
    pub(super) fn dict_loop<'e>(
        &self,
        iter: &'e ast::Expr,
    ) -> Option<(&'e ast::Expr, Option<&'e str>)> {
        let (value, part) = dict_part(iter);
        match expr_shape(self.model(), value) {
            Some(Shape::Dict(..)) => Some((value, Some(part))),
            Some(Shape::Set(_)) if part == "keys" => Some((value, None)),
            _ => None,
        }
    }

    /// The call of `range` by its own name that `iter` is, which only a
    /// `for` takes.
    pub(super) fn range_call<'e>(&self, iter: &'e ast::Expr) -> Option<&'e ast::ExprCall> {
        let ast::Expr::Call(call) = iter else {
            return None;
        };
        (self.builtin_name(&call.func).as_deref() == Some("range") && !self.is_alias(&call.func))
            .then_some(call)
    }

    /// `for target in range(...)`.
    fn for_range(
        &self,
        target: &ast::Expr,
        range: &ast::ExprCall,
        body: &mut dyn FnMut() -> Result<Vec<Stmt>, Error>,
        else_: &'a [ast::Stmt],
    ) -> Result<Stmt, Error> {
        let [start, stop, step] = self.range_args(range)?;
        let (var, _) = self.place(target, Rep::Int)?;
        Ok(Stmt::ForRange {
            var,
            start,
            stop,
            step,
            body: body()?,
            else_: self.body(else_)?,
            site: self.site(range.range()),
        })
    }

    /// The target and the name of the global of `a`, when `a` is a copy
    /// of a name of the module that the examples of the docstrings assign.
    /// The runner gives the examples a copy of the globals of the module,
    /// and a name without a value stays without one in the copy.
    pub(super) fn module_copy<'s>(
        &self,
        targets: &'s [ast::Expr],
        value: &'s ast::Expr,
    ) -> Option<(&'s ast::Expr, &'s str)> {
        let ([target @ ast::Expr::Name(to)], ast::Expr::Name(from)) = (targets, value) else {
            return None;
        };
        let copies = self.tests.as_ref()?.copies;
        let copy = |name: &ast::ExprName| copies.iter().any(|copy| *copy == name.id.as_str());
        (copy(to) || copy(from)).then_some((target, from.id.as_str()))
    }

    /// The text of an exception that `arg` gives, which has to be a `str`.
    fn exception_arg(&self, arg: &ast::Expr) -> Result<Expr, Error> {
        let lowered = self.expr(arg)?;
        if lowered.rep() != Rep::Str {
            return Err(unsupported(arg, "an exception with this argument"));
        }
        Ok(lowered)
    }

    /// The statement `i`, a `from` import from a module of the library.
    fn import_library(&self, i: &ast::StmtImportFrom) -> Result<Vec<Stmt>, Error> {
        let module = i.module.as_ref().map(|module| module.as_str());
        let Some(module) = module.filter(|module| i.level == 0 && MODULES.contains(module)) else {
            return Err(unsupported(i, "an import from this module"));
        };
        if let Some(alias) = i.names.iter().find(|alias| alias.name.as_str() == "*") {
            return Err(unsupported(alias, "an import of every name"));
        }
        // The compiler reads `Enum`, `IntEnum`, `StrEnum`, `Flag`,
        // `IntFlag`, `auto`, `unique`, `dataclass`, `field`, `KW_ONLY`,
        // `InitVar` and `NamedTuple` in the form of a class alone, the other
        // names of `typing` in an annotation or at their use, and every name
        // of `math` at its use.
        let known = |name: &str| match module {
            "enum" => [
                "Enum", "IntEnum", "StrEnum", "Flag", "IntFlag", "auto", "unique",
            ]
            .contains(&name),
            "dataclasses" => {
                ["dataclass", "field", "KW_ONLY", "InitVar", "replace"].contains(&name)
            }
            "typing" => {
                ANNOTATION_NAMES.contains(&name)
                    || [
                        "Generic",
                        "NamedTuple",
                        "NewType",
                        "Protocol",
                        "TypeVar",
                        "TypedDict",
                        "assert_never",
                        "final",
                        "overload",
                        "override",
                    ]
                    .contains(&name)
            }
            _ => true,
        };
        if let Some(alias) = i.names.iter().find(|alias| !known(alias.name.as_str())) {
            return Err(unsupported(alias, "an import of this name"));
        }
        Ok((i.names.iter())
            .map(|alias| self.bind_import(imported_name(alias)))
            .collect())
    }

    /// `raise E`, `raise E(...)`, `raise c` and `raise e`, where `E` is a
    /// class of the builtins, `c` a class value of one and `e` an object of
    /// one, each with a cause after `from` or without.
    fn raise(&self, r: &ast::StmtRaise) -> Result<Stmt, Error> {
        let site = self.site(r.range());
        let Some(exc) = r.exc.as_deref() else {
            // The exception of a handler is the handled exception, so the
            // handler needs no test.
            if self.in_handler() {
                return Ok(Stmt::Reraise);
            }
            let text = Expr::Str("No active exception to reraise".to_owned());
            let class = self.exception_class(Class::RuntimeError);
            return Ok(Stmt::RaiseHandled {
                missing: self.exception_object(class, Some(text), site),
                site,
            });
        };
        let raised = self.raised(exc, site)?;
        let Some(cause) = r.cause.as_deref() else {
            let value = self.raised_object(exc, raised)?;
            return Ok(Stmt::Raise { value, site });
        };
        self.chained.set(true);
        // The operand and the cause run before the second phase of each.
        let mut stmts = Vec::new();
        let raised = self.hold_raised(&mut stmts, raised);
        let caused = self.raised(cause, site)?;
        let caused = self.hold_raised(&mut stmts, caused);
        let value = self.raised_object(exc, raised)?;
        let object = self.hold(&mut stmts, value);
        let value = self.raised_value(cause, caused)?;
        let value = (self.exception_or_none(value))
            .ok_or_else(|| unsupported(cause, "a cause of this type"))?;
        set_cause(&mut stmts, object, value);
        let value = Expr::block(stmts, read(object));
        Ok(Stmt::Raise { value, site })
    }

    /// `raised` with the value that the first phase evaluated in a hidden
    /// local, so that the second phase runs after `stmts`.
    fn hold_raised(&self, stmts: &mut Vec<Stmt>, raised: Raised) -> Raised {
        match raised {
            Raised::Object(value) => Raised::Object(read_held(self.hold_value(stmts, value))),
            Raised::Value(value, found) => Raised::Value(read(self.hold(stmts, value)), found),
            Raised::Class(reads, class) => {
                stmts.extend(reads);
                Raised::Class(Vec::new(), class)
            }
        }
    }

    /// The first phase of the `raise` of `exc` at `site`, which evaluates
    /// `exc`. A call of a class and a builtin class create their object
    /// here. A class of the program and a class value wait for
    /// [`Self::raised_object`], as `do_raise` of CPython creates them after
    /// it evaluates the cause. A builtin class runs no code of the program,
    /// so the order does not show.
    fn raised(&self, exc: &ast::Expr, site: Site) -> Result<Raised, Error> {
        let refused = || unsupported(exc, "a raise of this exception");
        let call = match exc {
            ast::Expr::Call(call) => Some(call),
            _ => None,
        };
        let class = call.map_or(exc, |call| &*call.func);
        Ok(match (expr_shape(self.model(), class), call) {
            (Some(Shape::Class(id)), _)
                if !self.is_alias(class)
                    && let Some(class) = self.exception_copy(&id) =>
            {
                let args = call.map_or(&[][..], |call| &call.arguments.args);
                let keywords = call.is_some_and(|call| !call.arguments.keywords.is_empty());
                Raised::Object(match args {
                    [] if !keywords => self.exception_object(class, None, site),
                    [arg] if !keywords && !arg.is_starred_expr() => {
                        let value = self.expr(arg)?;
                        let key = self.is_key_error(class);
                        if value.rep() == Rep::Str && !key {
                            self.exception_object(class, Some(value), site)
                        } else {
                            let args = self.tuple_of_args(vec![(arg, value)], key)?;
                            self.new_with_args(class, args)
                        }
                    }
                    _ => {
                        let call = call.expect("a call, since a class alone has no argument");
                        self.new_exception(call, class)?
                    }
                })
            }
            // The name of a class of the program needs no class object.
            (Some(Shape::Class(_)), None)
                if let Some(class) = self.class_named(exc)
                    && self.is_program_exception(class) =>
            {
                Raised::Class(self.name_check(Binding::Class(class), exc)?, class)
            }
            // A class value, which a call may give too.
            _ if let Some(found) = self.class_value_of(exc)
                && self.descends(found.0, self.raisable()) =>
            {
                Raised::Value(self.expr(exc)?, found)
            }
            // A builtin class that `exceptions.py` does not define.
            (Some(Shape::Class(id) | Shape::SubclassOf(id)), _)
                if is_builtins(self.model().db(), id.file)
                    && self.exception_copy(&id).is_none() =>
            {
                return Err(refused());
            }
            _ => Raised::Object(self.expr(exc)?),
        })
    }

    /// The second phase of the `raise` of `exc`, which creates the object
    /// of the class or the class value that `raised` holds and gives the
    /// exception as a `Raisable`.
    fn raised_object(&self, exc: &ast::Expr, raised: Raised) -> Result<Expr, Error> {
        let value = self.raised_value(exc, raised)?;
        let root = self.raisable();
        match value.rep() {
            Rep::Object(class) if self.descends(class, root) => {
                Ok(self.coerce(value, Rep::Object(root)).expect("an exception"))
            }
            _ => Err(unsupported(exc, "a raise of this exception")),
        }
    }

    /// The value of `exc` that the second phase gives, with the object of
    /// the class or the class value that `raised` holds.
    fn raised_value(&self, exc: &ast::Expr, raised: Raised) -> Result<Expr, Error> {
        Ok(match raised {
            Raised::Object(value) => value,
            Raised::Class(reads, class) => {
                Expr::block(reads, self.exception_without_args(exc, class)?)
            }
            // A raise of a class value raises an object made without
            // arguments.
            Raised::Value(value, (class, exact)) => {
                let copies = |value: Expr, _: &[HeldNode]| {
                    self.new_of_value(exc, value, (self.empty_args(), false), (class, exact))
                };
                let rep = (exc, Rep::Object(class), Some(&copies as Copies<'_>));
                self.switch_on_class_as((value, None), (class, exact), rep, |arm, _| {
                    self.exception_without_args(exc, arm).map(Ok)
                })?
            }
        })
    }

    fn return_(&self, r: &ast::StmtReturn) -> Result<Stmt, Error> {
        let yields = (self.context.scope.borrow().as_ref()).and_then(|scope| scope.yields);
        if let Some(yields) = yields {
            return self.return_of_generator(r, yields);
        }
        let (ret, not_implemented) = match self.context.scope.borrow().as_ref() {
            Some(scope) if scope.doctest.is_none() => (scope.ret, scope.not_implemented),
            _ => return Err(unsupported(r, "a return outside a function")),
        };
        match r.value.as_deref() {
            Some(value) if not_implemented && is_not_implemented(value) => {
                Ok(Stmt::Return(Some(Expr::NotImplemented)))
            }
            None | Some(ast::Expr::NoneLiteral(_)) if ret == Rep::None => Ok(Stmt::Return(None)),
            None => self
                .coerce(Expr::None, ret)
                .map(|value| Stmt::Return(Some(value)))
                .ok_or_else(|| unsupported(r, "a return of None")),
            Some(value) => self
                .coerce(self.expr(value)?, ret)
                .map(|value| Stmt::Return(Some(value)))
                .ok_or_else(|| unsupported(value, "a return of this type")),
        }
    }
}

/// The operand of a `raise` after the first phase.
enum Raised {
    /// An object of an exception.
    Object(Expr),
    /// A class of the program that the `raise` names, with the statements
    /// that check the name.
    Class(Vec<Stmt>, ClassId),
    /// A class value of a class, or of a class that descends from it unless
    /// the flag is `true`.
    Value(Expr, (ClassId, bool)),
}
