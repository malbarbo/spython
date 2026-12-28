//! What the lowering reads from a body before it lowers it: the names that
//! the body binds, their order in the code, and whether the body always
//! returns, raises or breaks.

use std::collections::{HashMap, HashSet};

use ruff_python_ast as ast;
use ruff_python_ast::helpers::ReturnStatementVisitor;
use ruff_python_ast::statement_visitor::{self, StatementVisitor};
use ruff_python_ast::visitor::{Visitor, walk_except_handler, walk_expr, walk_pattern, walk_stmt};
use ruff_text_size::{Ranged, TextRange, TextSize};

use super::class::Method;
use super::class_flow::{attribute_names, changed_names};
use super::params::params_of;

/// The name that `alias` binds. `import a.b` binds `a`.
pub(super) fn imported_name(alias: &ast::Alias) -> &str {
    match &alias.asname {
        Some(asname) => asname.as_str(),
        None => alias.name.split('.').next().unwrap_or_default(),
    }
}

/// The targets of an assignment, with the value and what declares the
/// type of the targets.
pub(super) type Assigned<'a> = (&'a [ast::Expr], &'a ast::Expr, Declared<'a>);

/// What declares the type of the targets of an assignment.
#[derive(Clone, Copy)]
pub(super) enum Declared<'a> {
    /// The checker, which knows the declaration of each target.
    Targets,
    /// The annotation of the assignment.
    Annotation(&'a ast::StmtAnnAssign),
    /// The checker, which knows the declaration of the target of the `:=`
    /// by the node of the `:=`.
    Named(&'a ast::ExprNamed),
    /// A `type` statement, whose target holds a type.
    TypeAlias,
    /// An augmented assignment, whose value is the result of its operator.
    Augmented(&'a ast::StmtAugAssign),
}

/// What a body binds, with what its compound statements bind.
#[derive(Default)]
pub(super) struct Bindings<'a> {
    /// Each assignment of a value.
    pub assignments: Vec<Assigned<'a>>,
    /// The target and the iterable of each `for`.
    pub loops: Vec<(&'a ast::Expr, &'a ast::Expr)>,
    /// The target of each item of a `with` with `as`.
    pub withs: Vec<&'a ast::Expr>,
    /// Each `except` with a name, and the name.
    pub handlers: Vec<(&'a ast::Identifier, &'a ast::ExceptHandlerExceptHandler)>,
    /// The `def` statements of the body, with the ones inside its compound
    /// statements.
    pub defs: Vec<&'a ast::StmtFunctionDef>,
    /// The `class` statements at the top level of the body.
    /// [`super::Lowering::class_of`] refuses a class inside another statement.
    pub classes: Vec<&'a ast::StmtClassDef>,
    /// Each name that an import binds, with the alias that binds it and
    /// the statement of a `from` import.
    pub imports: Vec<(&'a str, &'a ast::Alias, Option<&'a ast::StmtImportFrom>)>,
    /// Each name that a `del` of the body takes the value of.
    pub deletes: Vec<&'a str>,
    /// The names of the `global` statements.
    pub globals: HashSet<&'a str>,
    /// Each name that the body assigns, with `=`, `:=` or `type`, imports,
    /// takes as the target of a `for` or of an `except`, binds with a
    /// `def`, or deletes. Any other way to bind a name makes the lowering
    /// of the function fail.
    pub assigned: HashSet<&'a str>,
    /// Each name of the body in the order of the code that CPython makes
    /// for it, which gives the order of the locals of a frame. The value of
    /// an assignment comes before its targets.
    pub order: Vec<&'a str>,
}

impl<'a> Bindings<'a> {
    pub fn of(body: &'a [ast::Stmt]) -> Self {
        let mut bindings = Bindings::default();
        bindings.add(body);
        bindings.classes = body
            .iter()
            .filter_map(ast::Stmt::as_class_def_stmt)
            .collect();
        bindings
    }

    fn add(&mut self, body: &'a [ast::Stmt]) {
        for stmt in body {
            match stmt {
                ast::Stmt::Expr(e) => self.visit(&e.value),
                ast::Stmt::Assign(a) => {
                    self.visit(&a.value);
                    for target in &a.targets {
                        self.visit(target);
                        self.assign(target);
                    }
                    self.assignments
                        .push((&a.targets, &a.value, Declared::Targets));
                }
                ast::Stmt::AnnAssign(a) => {
                    // CPython makes no code for a declaration without a value.
                    if let Some(value) = &a.value {
                        self.visit(value);
                        self.visit(&a.target);
                        self.assignments.push((
                            std::slice::from_ref(&a.target),
                            value,
                            Declared::Annotation(a),
                        ));
                    }
                    self.assign(&a.target);
                }
                ast::Stmt::AugAssign(a) => {
                    self.visit(&a.target);
                    self.visit(&a.value);
                    self.assignments.push((
                        std::slice::from_ref(&a.target),
                        &a.value,
                        Declared::Augmented(a),
                    ));
                    self.assign(&a.target);
                }
                ast::Stmt::If(i) => {
                    for clause in clauses(i) {
                        self.add_when(clause.tested, |bindings| {
                            (clause.test.into_iter()).for_each(|test| bindings.visit(test));
                        });
                        self.add_when(clause.runs, |bindings| bindings.add(clause.body));
                    }
                }
                ast::Stmt::While(w) => {
                    self.visit(&w.test);
                    let truth = constant_truth(&w.test);
                    self.add_when(truth != Some(false), |bindings| bindings.add(&w.body));
                    self.add_when(truth != Some(true), |bindings| bindings.add(&w.orelse));
                }
                ast::Stmt::For(f) => {
                    self.visit(&f.iter);
                    self.visit(&f.target);
                    self.assign(&f.target);
                    self.loops.push((&f.target, &f.iter));
                    self.add(&f.body);
                    self.add(&f.orelse);
                }
                ast::Stmt::Return(r) => {
                    if let Some(value) = &r.value {
                        self.visit(value);
                    }
                }
                ast::Stmt::Try(t) => {
                    // CPython compiles the `else` before the handlers.
                    self.add(&t.body);
                    self.add(&t.orelse);
                    for handler in &t.handlers {
                        let ast::ExceptHandler::ExceptHandler(handler) = handler;
                        if let Some(type_) = &handler.type_ {
                            self.visit(type_);
                        }
                        if let Some(name) = &handler.name {
                            self.assigned.insert(name.as_str());
                            self.order.push(name.as_str());
                            self.handlers.push((name, handler));
                        }
                        self.add(&handler.body);
                    }
                    self.add(&t.finalbody);
                }
                ast::Stmt::Assert(a) => {
                    self.visit(&a.test);
                    if let Some(msg) = &a.msg {
                        self.visit(msg);
                    }
                }
                ast::Stmt::Raise(r) => {
                    for value in r.exc.iter().chain(&r.cause) {
                        self.visit(value);
                    }
                }
                // The alias evaluates its value when the program reads it.
                ast::Stmt::TypeAlias(t) => {
                    self.visit(&t.name);
                    self.assign(&t.name);
                    self.assignments.push((
                        std::slice::from_ref(&*t.name),
                        &t.value,
                        Declared::TypeAlias,
                    ));
                }
                ast::Stmt::With(w) => {
                    for item in &w.items {
                        self.visit(&item.context_expr);
                        if let Some(target) = &item.optional_vars {
                            self.visit(target);
                            self.assign(target);
                            self.withs.push(target);
                        }
                    }
                    self.add(&w.body);
                }
                ast::Stmt::Delete(d) => {
                    for target in &d.targets {
                        self.visit(target);
                        if let ast::Expr::Name(name) = target {
                            self.assigned.insert(name.id.as_str());
                            self.deletes.push(name.id.as_str());
                        }
                    }
                }
                ast::Stmt::Global(g) => self
                    .globals
                    .extend(g.names.iter().map(|name| name.id.as_str())),
                ast::Stmt::FunctionDef(def) => {
                    // The defaults run in the code around the `def`.
                    for param in def.parameters.iter_non_variadic_params() {
                        if let Some(default) = &param.default {
                            self.visit(default);
                        }
                    }
                    self.defs.push(def);
                    self.assigned.insert(def.name.as_str());
                    self.order.push(def.name.as_str());
                }
                ast::Stmt::Import(i) => {
                    for alias in &i.names {
                        self.import(alias, None);
                    }
                }
                ast::Stmt::ImportFrom(i) => {
                    for alias in &i.names {
                        self.import(alias, Some(i));
                    }
                }
                _ => {}
            }
        }
    }

    /// Adds what `add` adds when `runs`, whether a constant test lets the
    /// code run. Code that never runs binds nothing, but a name that it
    /// assigns is a local of the function, as in CPython.
    fn add_when(&mut self, runs: bool, add: impl FnOnce(&mut Self)) {
        if runs {
            return add(self);
        }
        let mut dead = Bindings::default();
        add(&mut dead);
        self.globals.extend(dead.globals);
        self.assigned.extend(dead.assigned);
        self.order.extend(dead.order);
    }

    /// Adds each name of `expr` to the order, and each `:=` of `expr` to the
    /// assignments.
    fn visit(&mut self, expr: &'a ast::Expr) {
        self.order
            .extend(names_in(expr).into_iter().map(|name| name.id.as_str()));
        for named in named_in(expr) {
            self.assignments.push((
                std::slice::from_ref(&*named.target),
                &named.value,
                Declared::Named(named),
            ));
            self.assign(&named.target);
        }
    }

    fn import(&mut self, alias: &'a ast::Alias, from: Option<&'a ast::StmtImportFrom>) {
        let name = imported_name(alias);
        self.imports.push((name, alias, from));
        self.assigned.insert(name);
        self.order.push(name);
    }

    fn assign(&mut self, target: &'a ast::Expr) {
        self.assigned.extend(
            target_names(target)
                .into_iter()
                .filter_map(|name| Some(name.as_name_expr()?.id.as_str())),
        );
    }
}

/// Returns `true` if `stmt` is an import that the join of a file of the
/// library with its stub adds, for the types of the stub, `false` otherwise.
/// It is not in the file of CPython, so it loads nothing and its name, which
/// only the types read, has no value.
pub(super) fn is_added_import(stmt: &ast::Stmt) -> bool {
    let (ast::Stmt::Import(ast::StmtImport { names, .. })
    | ast::Stmt::ImportFrom(ast::StmtImportFrom { names, .. })) = stmt
    else {
        return false;
    };
    (names.iter()).all(|alias| is_added_name(imported_name(alias)))
}

/// Returns `true` if the join of a file of the library with its stub adds
/// `name`, `false` otherwise.
pub(super) fn is_added_name(name: &str) -> bool {
    name.starts_with(library::RESERVED_PREFIX)
}

/// Returns `true` if `body` never reaches its end, `false` when it may.
/// The answer is `false` in a case this check cannot decide. `never` says
/// whether an expression never gives a value, as a call of a function of
/// `NoReturn` does, and `suppresses` whether a `with` may keep an exception
/// of its body from going on.
pub(super) fn always_returns(
    body: &[ast::Stmt],
    never: &dyn Fn(&ast::Expr) -> bool,
    suppresses: &dyn Fn(&ast::StmtWith) -> bool,
) -> bool {
    // The statement that ends a body is most often the last one.
    body.iter().rev().any(|stmt| match stmt {
        ast::Stmt::Return(_) | ast::Stmt::Raise(_) => true,
        ast::Stmt::Expr(e) => never(&e.value),
        ast::Stmt::Assert(a) => constant_truth(&a.test) == Some(false),
        ast::Stmt::If(i) => {
            let clauses = clauses(i);
            clauses.iter().any(Clause::is_last)
                && (clauses.iter())
                    .all(|clause| !clause.runs || always_returns(clause.body, never, suppresses))
        }
        // The `else` runs when the loop ends without a `break`.
        ast::Stmt::For(f) => !breaks(&f.body) && always_returns(&f.orelse, never, suppresses),
        ast::Stmt::While(w) => {
            !breaks(&w.body)
                && (constant_truth(&w.test) == Some(true)
                    || always_returns(&w.orelse, never, suppresses))
        }
        ast::Stmt::With(w) => always_returns(&w.body, never, suppresses) && !suppresses(w),
        // The body may raise anywhere, so each handler has to return too.
        ast::Stmt::Try(t) => {
            always_returns(&t.finalbody, never, suppresses)
                || ((always_returns(&t.body, never, suppresses)
                    || always_returns(&t.orelse, never, suppresses))
                    && t.handlers.iter().all(|handler| {
                        let ast::ExceptHandler::ExceptHandler(handler) = handler;
                        always_returns(&handler.body, never, suppresses)
                    }))
        }
        _ => false,
    })
}

/// The truth of `expr`, a literal of `bool`, `None`, `int` or `str`, an
/// `and` with a false one or an `or` with a true one, and `None` for another
/// expression.
pub(super) fn constant_truth(expr: &ast::Expr) -> Option<bool> {
    match expr {
        ast::Expr::BooleanLiteral(b) => Some(b.value),
        ast::Expr::NoneLiteral(_) => Some(false),
        ast::Expr::NumberLiteral(n) => Some(*n.value.as_int()? != ast::Int::ZERO),
        ast::Expr::StringLiteral(s) => Some(!s.value.is_empty()),
        ast::Expr::BoolOp(b) => {
            let decides = b.op == ast::BoolOp::Or;
            (b.values.iter())
                .any(|value| constant_truth(value) == Some(decides))
                .then_some(decides)
        }
        _ => None,
    }
}

// The checker gives no type to code that a constant test keeps from running,
// so the lowering reads only what these functions give.

/// `body`, which runs when `test` is `truth`, without its statements when
/// `test` is never `truth`.
pub(super) fn live_body<'a>(
    test: &ast::Expr,
    truth: bool,
    body: &'a [ast::Stmt],
) -> &'a [ast::Stmt] {
    if constant_truth(test) == Some(!truth) {
        &[]
    } else {
        body
    }
}

/// A clause of an `if`.
pub(super) struct Clause<'a> {
    /// The test, which an `else` does not have.
    test: Option<&'a ast::Expr>,
    pub body: &'a [ast::Stmt],
    /// `false` when the test never runs, after one that is always true.
    tested: bool,
    /// `false` when the body never runs.
    pub runs: bool,
    /// `true` when the body runs each time that the test does.
    always: bool,
}

impl Clause<'_> {
    /// Returns `true` if the `if` never goes past the clause, `false`
    /// otherwise.
    pub fn is_last(&self) -> bool {
        self.tested && self.always
    }
}

/// Each clause of `stmt`.
pub(super) fn clauses(stmt: &ast::StmtIf) -> Vec<Clause<'_>> {
    let mut clauses = vec![(Some(&*stmt.test), &*stmt.body)];
    let others = stmt.elif_else_clauses.iter();
    clauses.extend(others.map(|clause| (clause.test.as_ref(), &*clause.body)));
    let mut tested = true;
    (clauses.into_iter())
        .map(|(test, body)| {
            let truth = test.map_or(Some(true), constant_truth);
            let clause = Clause {
                test,
                body,
                tested,
                runs: tested && truth != Some(false),
                always: truth == Some(true),
            };
            tested &= !clause.always;
            clause
        })
        .collect()
}

/// Each clause of `stmt` whose test may run, with its test, which an `else`
/// does not have, and the statements of it that may run.
pub(super) fn live_clauses(
    stmt: &ast::StmtIf,
) -> impl DoubleEndedIterator<Item = (Option<&ast::Expr>, &[ast::Stmt])> {
    (clauses(stmt).into_iter())
        .filter(|clause| clause.tested)
        .map(|clause| (clause.test, if clause.runs { clause.body } else { &[] }))
}

/// The operands of `b` that may run: the ones up to the first that always
/// gives the result.
pub(super) fn live_operands(b: &ast::ExprBoolOp) -> &[ast::Expr] {
    let decides = b.op == ast::BoolOp::Or;
    let mut ends = b.values.iter();
    let last = ends.position(|value| constant_truth(value) == Some(decides));
    last.and_then(|last| b.values.get(..=last))
        .unwrap_or(&b.values)
}

/// Returns `true` if `body` has a `break` of the loop whose body it is,
/// `false` otherwise.
fn breaks(body: &[ast::Stmt]) -> bool {
    leaves(body, false)
}

/// Returns `true` if `target` is a tuple or a list of targets, which
/// unpacks its value, `false` otherwise.
pub(super) fn is_pattern(target: &ast::Expr) -> bool {
    matches!(target, ast::Expr::Tuple(_) | ast::Expr::List(_))
}

/// The targets inside `target`, a tuple or a list of targets.
pub(super) fn pattern_elts(target: &ast::Expr) -> &[ast::Expr] {
    match target {
        ast::Expr::Tuple(tuple) => &tuple.elts,
        ast::Expr::List(list) => &list.elts,
        _ => &[],
    }
}

/// Each name that `target`, the target of an assignment, binds, inside
/// the tuples, the lists and the `*` of an unpacking too.
pub(super) fn target_names(target: &ast::Expr) -> Vec<&ast::Expr> {
    match target {
        ast::Expr::Name(_) => vec![target],
        ast::Expr::Starred(starred) => target_names(&starred.value),
        target => pattern_elts(target).iter().flat_map(target_names).collect(),
    }
}

/// Each name of `expr` in the order of the code, out of the frames of its
/// `lambda`s and generator expressions. The defaults of a `lambda` and the
/// first iterable of a generator expression run in the frame of `expr`.
pub(super) fn names_in(expr: &ast::Expr) -> Vec<&ast::ExprName> {
    (reads_in(expr, &|_| false).into_iter())
        .filter_map(ast::Expr::as_name_expr)
        .collect()
}

/// [`names_in`] with each expression that `whole` accepts in place of the
/// names in it.
pub(super) fn reads_in<'a>(
    expr: &'a ast::Expr,
    whole: &dyn Fn(&ast::Expr) -> bool,
) -> Vec<&'a ast::Expr> {
    struct Reads<'a, 'f> {
        found: Vec<&'a ast::Expr>,
        whole: &'f dyn Fn(&ast::Expr) -> bool,
    }
    impl<'a> Visitor<'a> for Reads<'a, '_> {
        fn visit_expr(&mut self, expr: &'a ast::Expr) {
            if expr.is_name_expr() || (self.whole)(expr) {
                self.found.push(expr);
                return;
            }
            match expr {
                ast::Expr::Lambda(lambda) => {
                    for default in lambda_defaults(lambda) {
                        self.visit_expr(default);
                    }
                    return;
                }
                ast::Expr::Generator(generator) => {
                    if let Some(first) = generator.generators.first() {
                        self.visit_expr(&first.iter);
                    }
                    return;
                }
                _ => {}
            }
            walk_expr(self, expr);
        }
    }
    let mut reads = Reads {
        found: Vec::new(),
        whole,
    };
    reads.visit_expr(expr);
    reads.found
}

/// The names of the type parameters of each `def` and `class` of `body`.
pub(super) fn type_param_names(body: &[ast::Stmt]) -> HashSet<&str> {
    struct Names<'a>(HashSet<&'a str>);
    impl<'a> StatementVisitor<'a> for Names<'a> {
        fn visit_stmt(&mut self, stmt: &'a ast::Stmt) {
            let names = type_params(stmt).map(|param| param.name().id.as_str());
            self.0.extend(names);
            statement_visitor::walk_stmt(self, stmt);
        }
    }
    let mut names = Names(HashSet::new());
    names.visit_body(body);
    names.0
}

/// The type parameters of `stmt`, a `def` or a `class`, and none of another
/// statement.
fn type_params(stmt: &ast::Stmt) -> impl Iterator<Item = &ast::TypeParam> {
    let params = match stmt {
        ast::Stmt::FunctionDef(def) => def.type_params.as_deref(),
        ast::Stmt::ClassDef(def) => def.type_params.as_deref(),
        _ => None,
    };
    params.into_iter().flat_map(|params| params.iter())
}

/// Returns `true` if `name`, in `body`, reads a type parameter of a `def` or
/// of a `class` around it, `false` otherwise.
pub(super) fn names_type_param(body: &[ast::Stmt], name: &ast::ExprName) -> bool {
    struct Around<'n> {
        name: &'n ast::ExprName,
        found: bool,
    }
    impl<'a> StatementVisitor<'a> for Around<'_> {
        fn visit_stmt(&mut self, stmt: &'a ast::Stmt) {
            if !stmt.range().contains_range(self.name.range()) {
                return;
            }
            self.found |= type_params(stmt).any(|param| param.name().id == self.name.id);
            statement_visitor::walk_stmt(self, stmt);
        }
    }
    let mut around = Around { name, found: false };
    around.visit_body(body);
    around.found
}

/// The defaults of the parameters of `lambda`, which run in the code around
/// it.
pub(super) fn lambda_defaults(lambda: &ast::ExprLambda) -> impl Iterator<Item = &ast::Expr> {
    (lambda.parameters.iter())
        .flat_map(|parameters| parameters.iter_non_variadic_params())
        .filter_map(|param| param.default.as_deref())
}

/// The names of each `global` statement in a function, a method or a class
/// body of `body`, the body of a module. A `global` of the module itself
/// does nothing.
pub(super) fn global_names(body: &[ast::Stmt]) -> HashSet<&str> {
    struct Globals<'a> {
        names: HashSet<&'a str>,
        nested: bool,
    }
    impl<'a> Visitor<'a> for Globals<'a> {
        fn visit_stmt(&mut self, stmt: &'a ast::Stmt) {
            match stmt {
                ast::Stmt::Global(g) if self.nested => {
                    self.names
                        .extend(g.names.iter().map(|name| name.id.as_str()));
                }
                ast::Stmt::FunctionDef(_) | ast::Stmt::ClassDef(_) if !self.nested => {
                    self.nested = true;
                    walk_stmt(self, stmt);
                    self.nested = false;
                }
                _ => walk_stmt(self, stmt),
            }
        }
    }
    let mut globals = Globals {
        names: HashSet::new(),
        nested: false,
    };
    globals.visit_body(body);
    globals.names
}

/// The name that `named` assigns. The parser accepts no other target.
pub(super) fn named_target(named: &ast::ExprNamed) -> &ast::ExprName {
    named
        .target
        .as_name_expr()
        .expect("the target of a := is a name")
}

/// Each `:=` of `expr`, in the order of the code. A `:=` in a comprehension
/// binds a name of the code around it. `named_in` leaves out a `:=` in a
/// `lambda`, which binds a name of the `lambda`.
pub(super) fn named_in(expr: &ast::Expr) -> Vec<&ast::ExprNamed> {
    struct Named<'a>(Vec<&'a ast::ExprNamed>);
    impl<'a> Visitor<'a> for Named<'a> {
        fn visit_expr(&mut self, expr: &'a ast::Expr) {
            match expr {
                ast::Expr::Lambda(_) => {}
                ast::Expr::Named(named) => {
                    walk_expr(self, expr);
                    self.0.push(named);
                }
                expr => walk_expr(self, expr),
            }
        }
    }
    let mut named = Named(Vec::new());
    named.visit_expr(expr);
    named.0
}

/// The `for` statements of `body`, the body of a function whose `*args` is
/// `rest`, that may run their body once for each item of `*args`, with the
/// target read as the item. The target is a name that the function reads
/// in the body of the `for` alone, outside any function, class or
/// comprehension, and binds in the `for` alone. The body has no function,
/// class or comprehension, and the function never binds `rest`. The flag
/// tells whether the function reads `rest` in no other place.
pub(super) fn item_loops(body: &[ast::Stmt], rest: &str) -> (Vec<TextRange>, bool) {
    let names = Uses::of(body);
    if (names.iter()).any(|name| name.id == rest && name.binds) {
        return (Vec::new(), false);
    }
    let mut loops = Loops(Vec::new());
    loops.visit_body(body);
    let loops: Vec<&ast::StmtFor> = (loops.0.into_iter())
        .filter(|f| matches!(&*f.iter, ast::Expr::Name(iter) if iter.id == rest))
        .filter(|f| !f.is_async && !has_scope(&f.body))
        .filter(|f| {
            let ast::Expr::Name(target) = &*f.target else {
                return false;
            };
            let inside = |range: TextRange| {
                (f.body.first().zip(f.body.last())).is_some_and(|(first, last)| {
                    first.start() <= range.start() && range.end() <= last.end()
                })
            };
            names
                .iter()
                .filter(|name| name.id == target.id)
                .all(|name| {
                    name.range == target.range
                        || (!name.binds && !name.nested && inside(name.range))
                })
        })
        .collect();
    let alone = (names.iter().filter(|name| name.id == rest))
        .all(|name| loops.iter().any(|f| f.iter.range() == name.range));
    (loops.iter().map(|f| f.range).collect(), alone)
}

/// The ranges of the reads of `name` in `body`.
pub(super) fn reads_of(body: &[ast::Stmt], name: &str) -> Vec<TextRange> {
    (Uses::of(body).into_iter())
        .filter(|use_| use_.id == name && !use_.binds)
        .map(|use_| use_.range)
        .collect()
}

/// Returns `true` if `body`, the body of a loop, has a `break` or a
/// `continue` of the loop, `false` otherwise.
pub(super) fn jumps(body: &[ast::Stmt]) -> bool {
    leaves(body, true)
}

/// Returns `true` if `body`, the body of a loop, has a `break` of the loop,
/// or a `continue` of it when `continues`, `false` otherwise.
fn leaves(body: &[ast::Stmt], continues: bool) -> bool {
    struct Leaves {
        continues: bool,
        found: bool,
    }
    impl<'a> Visitor<'a> for Leaves {
        fn visit_stmt(&mut self, stmt: &'a ast::Stmt) {
            match stmt {
                ast::Stmt::Break(_) => self.found = true,
                ast::Stmt::Continue(_) if self.continues => self.found = true,
                // A jump in the body of an inner loop goes to that loop, and
                // one in its `else` goes to this one.
                ast::Stmt::For(ast::StmtFor { orelse, .. })
                | ast::Stmt::While(ast::StmtWhile { orelse, .. }) => self.visit_body(orelse),
                ast::Stmt::FunctionDef(_) | ast::Stmt::ClassDef(_) => {}
                _ => walk_stmt(self, stmt),
            }
        }
        fn visit_expr(&mut self, _: &'a ast::Expr) {}
    }
    let mut leaves = Leaves {
        continues,
        found: false,
    };
    leaves.visit_body(body);
    leaves.found
}

/// Returns `true` if `body` has a function, a class, a `lambda` or a
/// comprehension, `false` otherwise.
fn has_scope(body: &[ast::Stmt]) -> bool {
    struct Scopes(bool);
    impl<'a> Visitor<'a> for Scopes {
        fn visit_stmt(&mut self, stmt: &'a ast::Stmt) {
            match stmt {
                ast::Stmt::FunctionDef(_) | ast::Stmt::ClassDef(_) => self.0 = true,
                _ => walk_stmt(self, stmt),
            }
        }
        fn visit_expr(&mut self, expr: &'a ast::Expr) {
            match opens_scope(expr) {
                true => self.0 = true,
                false => walk_expr(self, expr),
            }
        }
    }
    let mut scopes = Scopes(false);
    scopes.visit_body(body);
    scopes.0
}

/// Returns `true` if `expr` is a `lambda` or a comprehension, which has a
/// scope of its own, `false` otherwise.
fn opens_scope(expr: &ast::Expr) -> bool {
    matches!(
        expr,
        ast::Expr::Lambda(_)
            | ast::Expr::Generator(_)
            | ast::Expr::ListComp(_)
            | ast::Expr::SetComp(_)
            | ast::Expr::DictComp(_)
    )
}

/// The `for` statements of a body, out of its functions and classes.
struct Loops<'a>(Vec<&'a ast::StmtFor>);

impl<'a> Visitor<'a> for Loops<'a> {
    fn visit_stmt(&mut self, stmt: &'a ast::Stmt) {
        match stmt {
            ast::Stmt::FunctionDef(_) | ast::Stmt::ClassDef(_) => {}
            ast::Stmt::For(f) => {
                self.0.push(f);
                walk_stmt(self, stmt);
            }
            _ => walk_stmt(self, stmt),
        }
    }
}

/// A use of a name in a body.
struct Use<'a> {
    id: &'a str,
    range: TextRange,
    /// Whether the use binds the name, as a target, a `del`, a `global` or
    /// a `nonlocal` does.
    binds: bool,
    /// Whether the use is in a function, a class, a `lambda` or a
    /// comprehension inside the body.
    nested: bool,
}

/// Each use of a name in a body, inner scopes included.
struct Uses<'a> {
    list: Vec<Use<'a>>,
    depth: usize,
}

impl<'a> Uses<'a> {
    fn of(body: &'a [ast::Stmt]) -> Vec<Use<'a>> {
        let mut uses = Uses {
            list: Vec::new(),
            depth: 0,
        };
        uses.visit_body(body);
        uses.list
    }

    fn push_names(&mut self, names: impl IntoIterator<Item = &'a ast::Identifier>) {
        for name in names {
            self.list.push(Use {
                id: name.as_str(),
                range: name.range,
                binds: true,
                nested: self.depth > 0,
            });
        }
    }
}

impl<'a> Visitor<'a> for Uses<'a> {
    fn visit_stmt(&mut self, stmt: &'a ast::Stmt) {
        match stmt {
            ast::Stmt::Global(global) => self.push_names(&global.names),
            ast::Stmt::Nonlocal(nonlocal) => self.push_names(&nonlocal.names),
            ast::Stmt::Import(ast::StmtImport { names, .. })
            | ast::Stmt::ImportFrom(ast::StmtImportFrom { names, .. }) => {
                self.push_names(
                    names
                        .iter()
                        .map(|alias| alias.asname.as_ref().unwrap_or(&alias.name)),
                );
            }
            ast::Stmt::FunctionDef(def) => {
                // A parameter of an inner function binds the name there.
                for param in def.parameters.iter() {
                    self.list.push(Use {
                        id: param.name().as_str(),
                        range: param.name().range,
                        binds: true,
                        nested: true,
                    });
                }
                self.depth += 1;
                walk_stmt(self, stmt);
                self.depth -= 1;
            }
            ast::Stmt::ClassDef(_) => {
                self.depth += 1;
                walk_stmt(self, stmt);
                self.depth -= 1;
            }
            _ => walk_stmt(self, stmt),
        }
    }

    fn visit_expr(&mut self, expr: &'a ast::Expr) {
        match expr {
            ast::Expr::Name(name) => self.list.push(Use {
                id: name.id.as_str(),
                range: name.range,
                binds: !matches!(name.ctx, ast::ExprContext::Load),
                nested: self.depth > 0,
            }),
            expr if opens_scope(expr) => {
                self.depth += 1;
                walk_expr(self, expr);
                self.depth -= 1;
            }
            _ => walk_expr(self, expr),
        }
    }

    fn visit_except_handler(&mut self, handler: &'a ast::ExceptHandler) {
        let ast::ExceptHandler::ExceptHandler(handler_) = handler;
        self.push_names(&handler_.name);
        walk_except_handler(self, handler);
    }

    fn visit_pattern(&mut self, pattern: &'a ast::Pattern) {
        match pattern {
            ast::Pattern::MatchAs(ast::PatternMatchAs { name, .. })
            | ast::Pattern::MatchStar(ast::PatternMatchStar { name, .. }) => self.push_names(name),
            ast::Pattern::MatchMapping(ast::PatternMatchMapping { rest, .. }) => {
                self.push_names(rest);
            }
            _ => {}
        }
        walk_pattern(self, pattern);
    }
}

/// Returns `true` if the code of `suite`, a module, annotates a name,
/// `false` otherwise.
pub(super) fn has_annotation(suite: &[ast::Stmt]) -> bool {
    struct Annotation(bool);
    impl<'a> Visitor<'a> for Annotation {
        fn visit_stmt(&mut self, stmt: &'a ast::Stmt) {
            match stmt {
                ast::Stmt::AnnAssign(_) => self.0 = true,
                ast::Stmt::FunctionDef(_) | ast::Stmt::ClassDef(_) => {}
                stmt => walk_stmt(self, stmt),
            }
        }

        fn visit_expr(&mut self, _: &'a ast::Expr) {}
    }
    let mut annotation = Annotation(false);
    annotation.visit_body(suite);
    annotation.0
}

/// The attributes that each assignment or `del` of `suite` assigns or
/// deletes, in the functions and the classes of `suite` too.
pub(super) fn written_attributes(suite: &[ast::Stmt]) -> Vec<&ast::ExprAttribute> {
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

/// The name `name` that a statement of the body of `def` binds or deletes,
/// other than an assignment to the name alone.
pub(super) fn statement_name<'d>(
    def: &'d ast::StmtClassDef,
    name: &str,
) -> Option<&'d ast::ExprName> {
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
pub(super) fn body_attribute<'d>(
    def: &'d ast::StmtClassDef,
    name: &str,
) -> Option<(&'d ast::Stmt, &'d ast::ExprName)> {
    (def.body.iter()).find_map(|stmt| {
        let mut names = attribute_names(stmt).into_iter();
        Some((stmt, names.find(|bound| bound.id == name)?))
    })
}

/// The end of the first statement of `suite` that surely binds each name,
/// first for the imports alone and then for every statement. It takes only
/// the statements that always bind a plain name, so a name that an `if`, a
/// loop, a `with` or an unpacking binds is not there.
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

/// The value of each `return` of `def` that has one.
pub(super) fn return_values(def: &ast::StmtFunctionDef) -> Vec<&ast::Expr> {
    let mut returns = ReturnStatementVisitor::default();
    returns.visit_body(&def.body);
    (returns.returns.into_iter())
        .filter_map(|ret| ret.value.as_deref())
        .collect()
}

/// The target of the first assignment of the field `name` on the first
/// parameter of a method of `methods`.
pub(super) fn first_assignment(methods: &[Method], name: &str) -> Option<TextRange> {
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

/// The bindings of the body of each `def` of `defs` and of the bodies of
/// `classes`, and of each `def` inside them, directly or not. A `global` of
/// any of them names a variable of the module.
pub(super) fn bindings_within<'a>(
    defs: &[&'a ast::StmtFunctionDef],
    classes: &[&'a ast::StmtClassDef],
) -> Vec<Bindings<'a>> {
    let methods = (classes.iter())
        .flat_map(|class| (class.body.iter()).filter_map(ast::Stmt::as_function_def_stmt));
    let mut pending: Vec<_> = defs.iter().copied().chain(methods).collect();
    let mut all = Vec::new();
    while let Some(def) = pending.pop() {
        let bindings = Bindings::of(&def.body);
        pending.extend(&bindings.defs);
        all.push(bindings);
    }
    all
}
