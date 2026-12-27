//! What each scope of a function binds and reads.

use std::collections::HashSet;

use ruff_python_ast::visitor::{Visitor, walk_expr, walk_pattern, walk_stmt};
use ruff_python_ast::{Comprehension, Expr, ExprContext, Parameters, Pattern, Stmt, TypeParams};
use ruff_text_size::{Ranged, TextRange};

/// What a single scope binds and reads. A nested scope gets one of its own,
/// and only the names it reads from outside reach the one of its parent.
#[derive(Default)]
pub(crate) struct Scope<'a> {
    /// The bindings that [`Self::unread`] gives when nothing reads them.
    bindings: Vec<(&'a str, TextRange)>,
    /// Every name the scope binds, reported or not. A nested scope that binds
    /// a name reads its own and not the one outside.
    locals: HashSet<&'a str>,
    /// The names the scope reads, and the ones its nested scopes read from it.
    uses: HashSet<&'a str>,
    globals: HashSet<&'a str>,
    nonlocals: HashSet<&'a str>,
    kind: ScopeKind,
    /// The names that the scopes nested in a class body read from outside.
    /// They skip the class body, whose names they do not see.
    past_class: HashSet<&'a str>,
    /// The targets of a walrus in a comprehension. They bind in the scope
    /// around the comprehension.
    escaped: Vec<(&'a str, TextRange)>,
}

#[derive(Default, PartialEq)]
enum ScopeKind {
    #[default]
    Function,
    Class,
    Comprehension,
}

impl<'a> Scope<'a> {
    /// The scope of a function, or of a module, with `body`.
    pub fn of(body: &'a [Stmt]) -> Self {
        let mut scope = Self::default();
        scope.visit_body(body);
        scope
    }

    /// The names that the scope binds as its own, and not as a `global` or a
    /// `nonlocal` name.
    pub fn local_names(&self) -> impl Iterator<Item = &'a str> {
        (self.locals.iter().copied()).filter(|name| self.is_own(name))
    }

    /// The local variables that nothing reads, each one at its first
    /// binding. A name is read when the scope reads it, or when a nested
    /// scope reads it without binding its own name of the same spelling.
    pub fn unread(&self) -> impl Iterator<Item = (&'a str, TextRange)> {
        let mut seen = HashSet::new();
        (self.bindings.iter().copied()).filter(move |(name, _)| {
            self.is_own(name) && !self.uses.contains(name) && seen.insert(*name)
        })
    }

    /// Returns `false` if `name` is a name of another scope, which that
    /// scope may read, `true` otherwise.
    fn is_own(&self, name: &str) -> bool {
        !self.globals.contains(name) && !self.nonlocals.contains(name)
    }

    fn new(kind: ScopeKind) -> Self {
        Self {
            kind,
            ..Self::default()
        }
    }

    fn bind(&mut self, name: &'a str, range: TextRange) {
        self.bindings.push((name, range));
        self.locals.insert(name);
    }

    /// Record every `Name` reachable through tuple/list/starred unpacking
    /// as a binding. Attribute / subscript targets aren't local bindings.
    fn add_target(&mut self, target: &'a Expr) {
        match target {
            Expr::Name(n) => self.bind(n.id.as_str(), n.range()),
            Expr::Tuple(t) => t.elts.iter().for_each(|v| self.add_target(v)),
            Expr::List(l) => l.elts.iter().for_each(|v| self.add_target(v)),
            Expr::Starred(s) => self.add_target(&s.value),
            _ => {}
        }
    }

    /// For an assignment target like `x[i] = 1` or `obj.attr = 1`, the
    /// outer expression isn't a binding but the inner names *are* read.
    /// Walk into Subscript/Attribute targets so those uses are recorded;
    /// recurse through tuple/list/starred wrappers to reach nested ones.
    fn visit_target_reads(&mut self, target: &'a Expr) {
        match target {
            Expr::Subscript(_) | Expr::Attribute(_) => self.visit_expr(target),
            Expr::Tuple(t) => t.elts.iter().for_each(|v| self.visit_target_reads(v)),
            Expr::List(l) => l.elts.iter().for_each(|v| self.visit_target_reads(v)),
            Expr::Starred(s) => self.visit_target_reads(&s.value),
            _ => {}
        }
    }

    /// The names the scope reads from the scopes around it.
    fn free_names(self) -> impl Iterator<Item = &'a str> {
        let Self {
            locals,
            uses,
            globals,
            nonlocals,
            past_class,
            ..
        } = self;
        uses.into_iter()
            .filter(move |n| !locals.contains(n) && !globals.contains(n))
            .chain(nonlocals)
            .chain(past_class)
    }

    fn add_nested(&mut self, mut nested: Scope<'a>) {
        for (name, range) in std::mem::take(&mut nested.escaped) {
            if self.kind == ScopeKind::Comprehension {
                self.escaped.push((name, range));
            } else {
                self.bind(name, range);
            }
        }
        // A scope nested in a class body does not see the names the class
        // binds, so its reads go past the class.
        if self.kind == ScopeKind::Class {
            self.past_class.extend(nested.free_names());
        } else {
            self.uses.extend(nested.free_names());
        }
    }

    /// The defaults and annotations of the parameters are evaluated here, and
    /// the names of the parameters are bound in `nested`.
    fn visit_parameters_of(&mut self, parameters: &'a Parameters, nested: &mut Scope<'a>) {
        for parameter in parameters {
            if let Some(default) = parameter.default() {
                self.visit_expr(default);
            }
            if let Some(annotation) = parameter.annotation() {
                self.visit_annotation(annotation);
            }
            nested.locals.insert(parameter.name().as_str());
        }
    }

    fn bind_type_params(nested: &mut Scope<'a>, type_params: Option<&'a TypeParams>) {
        for type_param in type_params.into_iter().flat_map(|t| t.iter()) {
            nested.locals.insert(type_param.name().as_str());
        }
    }

    /// The iterable of the first `for` is evaluated here, and everything else
    /// in the comprehension is evaluated in a scope of its own.
    fn visit_comprehension_scope(&mut self, generators: &'a [Comprehension], parts: &[&'a Expr]) {
        let mut nested = Scope::new(ScopeKind::Comprehension);
        for (i, generator) in generators.iter().enumerate() {
            if i == 0 {
                self.visit_expr(&generator.iter);
            } else {
                nested.visit_expr(&generator.iter);
            }
            nested.add_target(&generator.target);
            nested.visit_target_reads(&generator.target);
            for condition in &generator.ifs {
                nested.visit_expr(condition);
            }
        }
        for part in parts {
            nested.visit_expr(part);
        }
        // The targets of a comprehension are not variables the check reports.
        nested.bindings.clear();
        self.add_nested(nested);
    }
}

impl<'a> Visitor<'a> for Scope<'a> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        match stmt {
            Stmt::Assign(a) => {
                for t in &a.targets {
                    self.add_target(t);
                    // Targets like `x[i]` or `obj.attr` aren't bindings, but
                    // the inner names are reads of `x` / `i` / `obj`. Walk
                    // them so those uses are recorded.
                    self.visit_target_reads(t);
                }
                self.visit_expr(&a.value);
            }
            Stmt::AnnAssign(a) => {
                self.add_target(&a.target);
                self.visit_target_reads(&a.target);
                if let Some(v) = &a.value {
                    self.visit_expr(v);
                }
                // Skip the annotation: we don't track whether type names are
                // "used", as that's the type checker's concern.
            }
            Stmt::AugAssign(a) => {
                // `x += 1` reads then writes x. The target's `Name` carries
                // ctx=Store, so the default visitor would skip it; record
                // the read explicitly here.
                if let Expr::Name(n) = a.target.as_ref() {
                    self.uses.insert(n.id.as_str());
                    self.locals.insert(n.id.as_str());
                } else {
                    self.visit_expr(&a.target);
                }
                self.visit_expr(&a.value);
            }
            Stmt::For(f) => {
                self.add_target(&f.target);
                self.visit_target_reads(&f.target);
                self.visit_expr(&f.iter);
                self.visit_body(&f.body);
                self.visit_body(&f.orelse);
            }
            Stmt::FunctionDef(func) => {
                self.bind(func.name.as_str(), func.name.range());
                for d in &func.decorator_list {
                    self.visit_decorator(d);
                }
                let mut nested = Scope::new(ScopeKind::Function);
                Self::bind_type_params(&mut nested, func.type_params.as_deref());
                self.visit_parameters_of(&func.parameters, &mut nested);
                if let Some(returns) = &func.returns {
                    self.visit_annotation(returns);
                }
                nested.visit_body(&func.body);
                self.add_nested(nested);
            }
            Stmt::ClassDef(cls) => {
                self.bind(cls.name.as_str(), cls.name.range());
                for d in &cls.decorator_list {
                    self.visit_decorator(d);
                }
                if let Some(args) = &cls.arguments {
                    self.visit_arguments(args);
                }
                let mut nested = Scope::new(ScopeKind::Class);
                Self::bind_type_params(&mut nested, cls.type_params.as_deref());
                nested.visit_body(&cls.body);
                self.add_nested(nested);
            }
            Stmt::With(w) => {
                for item in &w.items {
                    self.visit_expr(&item.context_expr);
                    if let Some(v) = &item.optional_vars {
                        self.add_target(v);
                        self.visit_target_reads(v);
                    }
                }
                self.visit_body(&w.body);
            }
            Stmt::Try(t) => {
                self.visit_body(&t.body);
                for handler in &t.handlers {
                    let ruff_python_ast::ExceptHandler::ExceptHandler(h) = handler;
                    if let Some(typ) = &h.type_ {
                        self.visit_expr(typ);
                    }
                    if let Some(name) = &h.name {
                        self.bind(name.as_str(), name.range());
                    }
                    self.visit_body(&h.body);
                }
                self.visit_body(&t.orelse);
                self.visit_body(&t.finalbody);
            }
            Stmt::Import(import) => {
                for alias in &import.names {
                    let name = alias.asname.as_ref().map_or_else(
                        || alias.name.split('.').next().unwrap_or_default(),
                        |asname| asname.as_str(),
                    );
                    self.locals.insert(name);
                }
            }
            Stmt::ImportFrom(import) => {
                for alias in &import.names {
                    self.locals
                        .insert(alias.asname.as_ref().unwrap_or(&alias.name).as_str());
                }
            }
            Stmt::Global(g) => self.globals.extend(g.names.iter().map(|n| n.as_str())),
            Stmt::Nonlocal(n) => self.nonlocals.extend(n.names.iter().map(|n| n.as_str())),
            _ => walk_stmt(self, stmt),
        }
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Name(n) => match n.ctx {
                ExprContext::Load => {
                    self.uses.insert(n.id.as_str());
                }
                // A store reaches here only where `add_target` is not called,
                // and `del x` makes `x` local too.
                ExprContext::Store | ExprContext::Del => {
                    self.locals.insert(n.id.as_str());
                }
                ExprContext::Invalid => {}
            },
            Expr::Named(named) => {
                // Walrus `(target := value)` binds target and reads value.
                if let (ScopeKind::Comprehension, Expr::Name(n)) = (&self.kind, &*named.target) {
                    self.escaped.push((n.id.as_str(), n.range()));
                } else {
                    self.add_target(&named.target);
                }
                self.visit_expr(&named.value);
            }
            Expr::Lambda(lambda) => {
                let mut nested = Scope::new(ScopeKind::Function);
                if let Some(parameters) = &lambda.parameters {
                    self.visit_parameters_of(parameters, &mut nested);
                }
                nested.visit_expr(&lambda.body);
                // A lambda binds only its parameters, which are not variables
                // the check reports.
                nested.bindings.clear();
                self.add_nested(nested);
            }
            Expr::ListComp(c) => self.visit_comprehension_scope(&c.generators, &[&c.elt]),
            Expr::SetComp(c) => self.visit_comprehension_scope(&c.generators, &[&c.elt]),
            Expr::Generator(c) => self.visit_comprehension_scope(&c.generators, &[&c.elt]),
            Expr::DictComp(c) => {
                let mut parts: Vec<&'a Expr> = vec![&c.value];
                parts.extend(c.key.as_deref());
                self.visit_comprehension_scope(&c.generators, &parts);
            }
            _ => walk_expr(self, expr),
        }
    }

    fn visit_pattern(&mut self, pattern: &'a Pattern) {
        let name = match pattern {
            Pattern::MatchAs(p) => p.name.as_ref(),
            Pattern::MatchStar(p) => p.name.as_ref(),
            Pattern::MatchMapping(p) => p.rest.as_ref(),
            _ => None,
        };
        if let Some(name) = name {
            self.locals.insert(name.as_str());
        }
        walk_pattern(self, pattern);
    }
}
