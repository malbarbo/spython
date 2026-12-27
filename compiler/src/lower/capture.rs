//! What the functions inside a function capture from it: the variables of
//! the function that each one reads, and which of them live in a cell.

use std::collections::{HashMap, HashSet};

use ruff_python_ast as ast;
use ruff_python_ast::visitor::{Visitor, walk_expr, walk_stmt};
use ruff_text_size::{Ranged, TextRange};

use super::flow::{
    Bindings, imported_name, is_pattern, lambda_defaults, named_in, named_target, names_in,
    pattern_elts,
};

/// What the functions inside a function capture from it.
#[derive(Default)]
pub(super) enum Captures {
    /// The function is a `lambda`, or one that the compiler writes. Its
    /// parameters always have a value and never change.
    #[default]
    Lambda,
    /// The function is a `def`, and each function inside it is recorded.
    Def(Captured),
    /// The function is a generator expression, and only the functions that
    /// read a name of its loops are recorded.
    Generator(Captured),
}

impl Captures {
    /// Returns `true` if the variable `name` lives in a cell, `false`
    /// otherwise.
    pub(super) fn in_cell(&self, name: &str) -> bool {
        match self {
            Captures::Lambda => false,
            Captures::Def(captured) | Captures::Generator(captured) => {
                captured.cells.contains(name)
            }
        }
    }

    /// Returns `true` if the function at `function`, which captures `name`,
    /// may read it before it has a value, `false` otherwise.
    pub(super) fn may_lack_value(&self, function: TextRange, name: &str) -> bool {
        match self {
            Captures::Lambda => false,
            Captures::Def(captured) => captured
                .unbound(function, name)
                .expect("a recorded capture of a def"),
            Captures::Generator(captured) => captured.unbound(function, name).unwrap_or(false),
        }
    }

    /// The names that the functions inside capture.
    pub(super) fn names(&self) -> HashSet<&str> {
        let captured = match self {
            Captures::Lambda => return HashSet::new(),
            Captures::Def(captured) | Captures::Generator(captured) => captured,
        };
        (captured.funcs.values().flatten())
            .map(|captured| captured.name.as_str())
            .collect()
    }
}

/// The captures of the functions inside a body.
#[derive(Default)]
pub(super) struct Captured {
    /// The variables of the body that live in a cell.
    pub cells: HashSet<String>,
    /// The variables of the body that each function inside it captures, by
    /// the range of the function, in the order of their first read.
    pub funcs: HashMap<TextRange, Vec<CapturedName>>,
}

/// A variable that a function captures.
pub(super) struct CapturedName {
    pub name: String,
    /// `true` if the function may read the variable before it has a value.
    pub unbound: bool,
}

impl Captured {
    /// Whether the function at `function` may read `name` before it has a
    /// value, and `None` when the capture is not recorded.
    fn unbound(&self, function: TextRange, name: &str) -> Option<bool> {
        let found = (self.funcs.get(&function)?.iter()).find(|found| found.name == name)?;
        Some(found.unbound)
    }
}

/// The captures of the functions inside `body`, whose parameters are
/// `params`, whose locals are the names that `is_local` accepts, and whose
/// statements take the value of the names in `unbound`.
///
/// A captured variable holds a copy of its value when it has one binding,
/// outside a loop, and has a value at each capture, since then the value
/// never changes after a capture. Any other captured variable lives in a
/// cell, which the function and the code of the value share.
pub(super) fn captures<'a>(
    params: &[&'a str],
    body: &'a [ast::Stmt],
    is_local: &dyn Fn(&str) -> bool,
    unbound: &HashSet<String>,
) -> Captured {
    let mut walk = Walk {
        is_local,
        bindings: params.iter().map(|param| (*param, 1)).collect(),
        loops: 0,
        found: Vec::new(),
        unbound,
    };
    let mut assigned: HashSet<&str> = params.iter().copied().collect();
    walk.stmts(body, &mut assigned);
    // Whether each captured variable has a value at every capture.
    let mut always: HashMap<&str, bool> = HashMap::new();
    for capture in walk.found.iter().flat_map(|(_, names)| names) {
        *always.entry(capture.name).or_insert(true) &= capture.before;
    }
    let cells = always
        .into_iter()
        .filter(|(name, always)| !(*always && walk.bindings.get(name).copied() == Some(1)))
        .map(|(name, _)| name.to_owned())
        .collect();
    let funcs = walk
        .found
        .into_iter()
        .map(|(range, names)| {
            let names = names
                .into_iter()
                .map(|capture| {
                    // The `def` of a function that reads its own name binds
                    // the name before the function can run.
                    CapturedName {
                        name: capture.name.to_owned(),
                        unbound: !capture.before && !capture.own,
                    }
                })
                .collect();
            (range, names)
        })
        .collect();
    Captured { cells, funcs }
}

/// The names that `body`, the body of a module, may bind more than once.
pub(super) fn rebound(body: &[ast::Stmt]) -> HashSet<String> {
    let mut walk = Walk {
        is_local: &|_| false,
        bindings: HashMap::new(),
        loops: 0,
        found: Vec::new(),
        unbound: &HashSet::new(),
    };
    walk.stmts(body, &mut HashSet::new());
    (walk.bindings.into_iter())
        .filter(|(_, count)| *count > 1)
        .map(|(name, _)| name.to_owned())
        .collect()
}

/// A variable that a function inside the body captures.
struct Found<'a> {
    name: &'a str,
    /// Whether the variable has a value on every path to the capture.
    before: bool,
    /// Whether the function is the `def` that binds the variable, and no
    /// `del` takes its value.
    own: bool,
}

struct Walk<'a, 'f> {
    is_local: &'f dyn Fn(&str) -> bool,
    /// The number of bindings of each local, where a binding in a loop
    /// counts as two, since it may run more than once.
    bindings: HashMap<&'a str, u32>,
    /// The number of loops around the code.
    loops: u32,
    /// The captures of each function inside the body, by its range.
    found: Vec<(TextRange, Vec<Found<'a>>)>,
    /// The names that a statement of the body takes the value of, such as
    /// the name of an `except` when the handler ends, so a function may
    /// read them without a value.
    unbound: &'f HashSet<String>,
}

impl<'a> Walk<'a, '_> {
    /// Walks `body`, with `assigned` the names that have a value on every
    /// path to it, and adds to it the names that have one after it.
    fn stmts(&mut self, body: &'a [ast::Stmt], assigned: &mut HashSet<&'a str>) {
        for stmt in body {
            self.stmt(stmt, assigned);
        }
    }

    fn stmt(&mut self, stmt: &'a ast::Stmt, assigned: &mut HashSet<&'a str>) {
        match stmt {
            ast::Stmt::Assign(a) => {
                self.exprs(&a.value, assigned);
                for target in &a.targets {
                    self.target(target, assigned);
                }
            }
            ast::Stmt::AnnAssign(a) => {
                if let Some(value) = &a.value {
                    self.exprs(value, assigned);
                    self.target(&a.target, assigned);
                }
            }
            ast::Stmt::AugAssign(a) => {
                self.exprs(&a.value, assigned);
                self.target(&a.target, assigned);
            }
            ast::Stmt::If(i) => {
                self.exprs(&i.test, assigned);
                let mut outs = Vec::new();
                let mut branch = assigned.clone();
                self.stmts(&i.body, &mut branch);
                outs.push(branch);
                for clause in &i.elif_else_clauses {
                    if let Some(test) = &clause.test {
                        self.exprs(test, assigned);
                    }
                    let mut branch = assigned.clone();
                    self.stmts(&clause.body, &mut branch);
                    outs.push(branch);
                }
                // Without an `else`, a path goes through no branch.
                let complete = i
                    .elif_else_clauses
                    .last()
                    .is_some_and(|clause| clause.test.is_none());
                if complete {
                    let mut outs = outs.into_iter();
                    let first = outs.next().expect("an if has a body");
                    *assigned = outs.fold(first, |all, out| &all & &out);
                }
            }
            // The body of a loop may never run, and a later run of the body
            // sees what an earlier one assigned.
            ast::Stmt::While(w) => {
                self.exprs(&w.test, assigned);
                self.loops += 1;
                self.stmts(&w.body, &mut assigned.clone());
                self.loops -= 1;
                self.stmts(&w.orelse, &mut assigned.clone());
            }
            ast::Stmt::For(f) => {
                self.exprs(&f.iter, assigned);
                self.loops += 1;
                let mut body = assigned.clone();
                self.target(&f.target, &mut body);
                self.stmts(&f.body, &mut body);
                self.loops -= 1;
                self.stmts(&f.orelse, &mut assigned.clone());
            }
            ast::Stmt::FunctionDef(def) => {
                for param in def.parameters.iter_non_variadic_params() {
                    if let Some(default) = &param.default {
                        self.exprs(default, assigned);
                    }
                }
                let names = free_names_of_def(def);
                self.capture(def.range(), names, Some(def.name.as_str()), assigned);
                self.bind(def.name.as_str());
                assigned.insert(def.name.as_str());
            }
            ast::Stmt::Import(ast::StmtImport { names, .. })
            | ast::Stmt::ImportFrom(ast::StmtImportFrom { names, .. }) => {
                for alias in names {
                    let name = imported_name(alias);
                    self.bind(name);
                    assigned.insert(name);
                }
            }
            ast::Stmt::Expr(e) => self.exprs(&e.value, assigned),
            ast::Stmt::Return(r) => {
                if let Some(value) = &r.value {
                    self.exprs(value, assigned);
                }
            }
            ast::Stmt::Raise(r) => {
                for value in r.exc.iter().chain(&r.cause) {
                    self.exprs(value, assigned);
                }
            }
            // Any statement of the body may raise, so a handler and the
            // `finally` see only what the code assigned before the `try`.
            ast::Stmt::Try(t) => {
                let entry = assigned.clone();
                let mut outs = Vec::new();
                let mut body = assigned.clone();
                self.stmts(&t.body, &mut body);
                self.stmts(&t.orelse, &mut body);
                outs.push(body);
                for handler in &t.handlers {
                    let ast::ExceptHandler::ExceptHandler(handler) = handler;
                    if let Some(type_) = &handler.type_ {
                        self.exprs(type_, assigned);
                    }
                    let mut branch = assigned.clone();
                    if let Some(name) = &handler.name {
                        self.bind(name.as_str());
                        branch.insert(name.as_str());
                    }
                    self.stmts(&handler.body, &mut branch);
                    if let Some(name) = &handler.name {
                        branch.remove(name.as_str());
                    }
                    outs.push(branch);
                }
                let mut outs = outs.into_iter();
                let first = outs.next().expect("a try has a body");
                *assigned = outs.fold(first, |all, out| &all & &out);
                let mut cleanup = entry.clone();
                self.stmts(&t.finalbody, &mut cleanup);
                assigned.extend(cleanup.difference(&entry));
                assigned.retain(|name| cleanup.contains(name) || !entry.contains(name));
            }
            ast::Stmt::Assert(a) => {
                self.exprs(&a.test, assigned);
                if let Some(msg) = &a.msg {
                    self.exprs(msg, assigned);
                }
            }
            // An `__exit__` may keep an exception of the body from going on,
            // so the code after the `with` sees only what the code assigned
            // before the body.
            ast::Stmt::With(w) => {
                for item in &w.items {
                    self.exprs(&item.context_expr, assigned);
                    if let Some(target) = &item.optional_vars {
                        self.target(target, assigned);
                    }
                }
                self.stmts(&w.body, &mut assigned.clone());
            }
            ast::Stmt::Delete(d) => {
                for target in &d.targets {
                    match target {
                        ast::Expr::Name(name) => {
                            assigned.remove(name.id.as_str());
                        }
                        target => self.exprs(target, assigned),
                    }
                }
            }
            ast::Stmt::Pass(_)
            | ast::Stmt::Break(_)
            | ast::Stmt::Continue(_)
            | ast::Stmt::Global(_) => {}
            // The lowering refuses a function with one of them.
            ast::Stmt::ClassDef(_)
            | ast::Stmt::Match(_)
            | ast::Stmt::Nonlocal(_)
            | ast::Stmt::TypeAlias(_)
            | ast::Stmt::IpyEscapeCommand(_) => {}
        }
    }

    /// Binds each name of `target`, after the expressions in it run.
    fn target(&mut self, target: &'a ast::Expr, assigned: &mut HashSet<&'a str>) {
        match target {
            ast::Expr::Name(name) => {
                self.bind(name.id.as_str());
                assigned.insert(name.id.as_str());
            }
            ast::Expr::Starred(starred) => self.target(&starred.value, assigned),
            target if is_pattern(target) => {
                for elt in pattern_elts(target) {
                    self.target(elt, assigned);
                }
            }
            target => self.exprs(target, assigned),
        }
    }

    fn bind(&mut self, name: &'a str) {
        let count = if self.loops > 0 { 2 } else { 1 };
        *self.bindings.entry(name).or_insert(0) += count;
    }

    /// Finds each `lambda` and each generator expression of `expr`, which
    /// capture what they read, and binds the name of each `:=` of `expr`.
    /// A `:=` may not run, as in `a and (n := 1)`, so its name does not go
    /// to `assigned`.
    fn exprs(&mut self, expr: &'a ast::Expr, assigned: &HashSet<&'a str>) {
        for named in named_in(expr) {
            self.bind(named_target(named).id.as_str());
        }
        #[derive(Default)]
        struct Functions<'a> {
            lambdas: Vec<&'a ast::ExprLambda>,
            generators: Vec<&'a ast::ExprGenerator>,
        }
        impl<'a> Visitor<'a> for Functions<'a> {
            fn visit_expr(&mut self, expr: &'a ast::Expr) {
                match expr {
                    // The defaults run in the code around the `lambda`.
                    ast::Expr::Lambda(lambda) => {
                        self.lambdas.push(lambda);
                        for default in lambda_defaults(lambda) {
                            self.visit_expr(default);
                        }
                    }
                    // The first iterable runs in the code around the
                    // generator.
                    ast::Expr::Generator(generator) => {
                        self.generators.push(generator);
                        if let Some(first) = generator.generators.first() {
                            self.visit_expr(&first.iter);
                        }
                    }
                    expr => walk_expr(self, expr),
                }
            }
        }
        let mut functions = Functions::default();
        functions.visit_expr(expr);
        for lambda in functions.lambdas {
            self.capture(lambda.range(), free_names_of_lambda(lambda), None, assigned);
        }
        for generator in functions.generators {
            let names = free_names_of_generator(generator);
            self.capture(generator.range(), names, None, assigned);
        }
    }

    /// Records what the function at `range` captures of the names `names`
    /// that it reads. `own` is the name that the function binds, for a
    /// `def`.
    fn capture(
        &mut self,
        range: TextRange,
        names: Vec<&'a str>,
        own: Option<&str>,
        assigned: &HashSet<&'a str>,
    ) {
        let found = names
            .into_iter()
            .filter(|name| (self.is_local)(name))
            .map(|name| Found {
                name,
                before: assigned.contains(name) && !self.unbound.contains(name),
                own: own == Some(name) && !self.unbound.contains(name),
            })
            .collect();
        self.found.push((range, found));
    }
}

/// Each name that `lambda` reads and does not bind, once, in the order of
/// the code, with the names that a function inside it reads and does not
/// bind.
pub(super) fn free_names_of_lambda(lambda: &ast::ExprLambda) -> Vec<&str> {
    let mut free = Free::default();
    free.lambda(lambda);
    free.names()
}

/// [`free_names_of_lambda`] of the function of the generator expression
/// `generator`, which takes the first iterable from the code around it.
pub(super) fn free_names_of_generator(generator: &ast::ExprGenerator) -> Vec<&str> {
    let mut free = Free::default();
    free.comprehension(&generator.generators, &[&generator.elt], true);
    free.names()
}

/// [`free_names_of_lambda`] of the function of `def`. A name that the
/// function declares `global` is not a variable of the function around it.
pub(super) fn free_names_of_def(def: &ast::StmtFunctionDef) -> Vec<&str> {
    let mut free = Free::default();
    free.def(def);
    free.names()
}

/// A read of a name of a comprehension, or of a generator expression, in a
/// function inside it.
pub(super) struct InnerRead<'a> {
    pub name: &'a str,
    /// The range of the outermost function that reads the name.
    pub function: TextRange,
    /// Whether the function may read the name before it has a value.
    pub unbound: bool,
}

/// The reads in the functions inside the code of a comprehension with the
/// loops of `generators` and the values `values`, without the ones in the
/// first iterable, which runs in the code around the comprehension.
pub(super) fn inner_reads<'a>(
    generators: &'a [ast::Comprehension],
    values: &[&'a ast::Expr],
) -> Vec<InnerRead<'a>> {
    let targets = |clause: &'a ast::Comprehension| {
        let names = names_in(&clause.target);
        names.into_iter().map(|name| name.id.as_str())
    };
    let names: HashSet<&str> = generators.iter().flat_map(targets).collect();
    let mut bound = HashSet::new();
    let mut reads = Vec::new();
    let mut visit = |expr: &'a ast::Expr, bound: &HashSet<&str>| {
        let mut free = Free::default();
        free.visit_expr(expr);
        for found in free.found {
            if let Some(function) = found.function
                && names.contains(found.name)
            {
                reads.push(InnerRead {
                    name: found.name,
                    function,
                    unbound: !bound.contains(found.name),
                });
            }
        }
    };
    for (i, clause) in generators.iter().enumerate() {
        if i > 0 {
            visit(&clause.iter, &bound);
        }
        bound.extend(targets(clause));
        for test in &clause.ifs {
            visit(test, &bound);
        }
    }
    for value in values {
        visit(value, &bound);
    }
    reads
}

/// The read of a name that the code does not bind.
struct FreeRead<'a> {
    name: &'a str,
    /// The range of the outermost function around the read.
    function: Option<TextRange>,
}

#[derive(Default)]
struct Free<'a> {
    /// The names that each function around the code binds.
    bound: Vec<HashSet<&'a str>>,
    found: Vec<FreeRead<'a>>,
    /// The range of the outermost function around the code, below the one
    /// where the visit starts.
    function: Option<TextRange>,
}

impl<'a> Free<'a> {
    fn names(self) -> Vec<&'a str> {
        let mut seen = HashSet::new();
        self.found
            .into_iter()
            .map(|read| read.name)
            .filter(|name| seen.insert(*name))
            .collect()
    }

    fn lambda(&mut self, lambda: &'a ast::ExprLambda) {
        let params = (lambda.parameters.iter())
            .flat_map(|parameters| parameters.iter())
            .map(|param| param.name().as_str())
            .collect();
        self.bound.push(params);
        self.visit_expr(&lambda.body);
        self.bound.pop();
    }

    fn def(&mut self, def: &'a ast::StmtFunctionDef) {
        let bindings = Bindings::of(&def.body);
        let bound = def
            .parameters
            .iter()
            .map(|param| param.name().as_str())
            .chain(bindings.assigned.iter().copied())
            .chain(bindings.globals.iter().copied())
            .collect();
        self.bound.push(bound);
        for stmt in &def.body {
            self.visit_stmt(stmt);
        }
        self.bound.pop();
    }
}

impl<'a> Visitor<'a> for Free<'a> {
    fn visit_stmt(&mut self, stmt: &'a ast::Stmt) {
        match stmt {
            // The defaults run in the function around the `def`.
            ast::Stmt::FunctionDef(def) => {
                for param in def.parameters.iter_non_variadic_params() {
                    if let Some(default) = &param.default {
                        self.visit_expr(default);
                    }
                }
                self.def(def);
            }
            stmt => walk_stmt(self, stmt),
        }
    }

    fn visit_expr(&mut self, expr: &'a ast::Expr) {
        match expr {
            ast::Expr::Name(name)
                if name.ctx.is_load()
                    && !self
                        .bound
                        .iter()
                        .any(|bound| bound.contains(name.id.as_str())) =>
            {
                self.found.push(FreeRead {
                    name: name.id.as_str(),
                    function: self.function,
                });
            }
            // The defaults run in the code around the `lambda`.
            ast::Expr::Lambda(lambda) => {
                for default in lambda_defaults(lambda) {
                    self.visit_expr(default);
                }
                let outer = self.function;
                self.function.get_or_insert(lambda.range());
                self.lambda(lambda);
                self.function = outer;
            }
            ast::Expr::ListComp(comp) => {
                self.comprehension(&comp.generators, &[&comp.elt], false);
            }
            ast::Expr::SetComp(comp) => {
                self.comprehension(&comp.generators, &[&comp.elt], false);
            }
            // The first iterable runs in the code around the generator.
            ast::Expr::Generator(comp) => {
                if let Some(first) = comp.generators.first() {
                    self.visit_expr(&first.iter);
                }
                let outer = self.function;
                self.function.get_or_insert(comp.range());
                self.comprehension(&comp.generators, &[&comp.elt], true);
                self.function = outer;
            }
            ast::Expr::DictComp(comp) => {
                let values: Vec<&ast::Expr> = comp
                    .key
                    .as_deref()
                    .into_iter()
                    .chain([&*comp.value])
                    .collect();
                self.comprehension(&comp.generators, &values, false);
            }
            expr => walk_expr(self, expr),
        }
    }
}

impl<'a> Free<'a> {
    /// Visits a comprehension, whose first iterable reads the names of the
    /// code around it, and skips the first iterable when `inside`. The
    /// names that a loop binds are not free in the tests, the iterables and
    /// the values after it.
    fn comprehension(
        &mut self,
        generators: &'a [ast::Comprehension],
        values: &[&'a ast::Expr],
        inside: bool,
    ) {
        for (i, generator) in generators.iter().enumerate() {
            if !(inside && i == 0) {
                self.visit_expr(&generator.iter);
            }
            let mut names = HashSet::new();
            for name in names_in(&generator.target) {
                names.insert(name.id.as_str());
            }
            self.bound.push(names);
            for test in &generator.ifs {
                self.visit_expr(test);
            }
        }
        for value in values {
            self.visit_expr(value);
        }
        self.bound.truncate(self.bound.len() - generators.len());
    }
}
