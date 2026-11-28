//! The fields that an `__init__` may leave without a value where a read
//! may see them, as the definite assignment of Java finds. A read of such a
//! field tests for a value and raises `AttributeError` without one.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;

use ruff_python_ast as ast;
use ruff_python_ast::visitor::{Visitor, walk_expr, walk_stmt};

use super::flow::{is_pattern, pattern_elts};
use super::unsupported;
use crate::Error;

/// What `super().__init__(...)` does in an `__init__`, which calls the
/// `__init__` of the base, or the one of `object` without a base.
#[derive(Clone, Copy)]
pub(super) struct Base<'f> {
    /// The fields that the `__init__` of the base assigns, which are the
    /// first fields of the subclass.
    pub fields: &'f [&'f str],
    /// `true` when the `__init__` of the base lets `self` escape, where a
    /// method of the subclass may read a field of the subclass.
    pub escapes: bool,
}

/// Whether `self` may escape from `init`, and the fields of `fields` that
/// `init` may leave without a value at a read of the field, where `self`
/// escapes, or where `init` returns. `self` escapes in an argument, in an
/// assignment to another variable or field, in `super()`, and in any use
/// other than the read or the assignment of a field. `super().__init__(...)`
/// as a statement assigns the fields of `base`, and lets `self` escape when
/// the `__init__` of the base does. The fields come in the order of
/// `fields`.
pub(super) fn check_init(
    init: &ast::StmtFunctionDef,
    fields: &[&str],
    base: Base,
) -> Result<(bool, Vec<String>), Error> {
    let receiver = init
        .parameters
        .args
        .first()
        .expect("a method with self")
        .name()
        .as_str();
    let check = Check {
        receiver,
        fields,
        base,
        escaped: Cell::new(false),
        unset: RefCell::new(HashSet::new()),
    };
    let after = check.body(&init.body, Some(HashSet::new()))?;
    check.all_assigned(after.as_ref());
    let unset = check.unset.borrow();
    let unset = (fields.iter())
        .filter(|name| unset.contains(*name))
        .map(|name| (*name).to_owned());
    Ok((check.escaped.get(), unset.collect()))
}

struct Check<'a> {
    /// The name of the first parameter of `__init__`.
    receiver: &'a str,
    fields: &'a [&'a str],
    base: Base<'a>,
    /// Whether `self` escaped somewhere.
    escaped: Cell<bool>,
    /// The fields that a read may see without a value.
    unset: RefCell<HashSet<&'a str>>,
}

/// The fields that have a value at a point of the code, and `None` at a
/// point that the code never reaches.
type Assigned<'a> = Option<HashSet<&'a str>>;

impl<'a> Check<'a> {
    fn body(&self, body: &'a [ast::Stmt], mut state: Assigned<'a>) -> Result<Assigned<'a>, Error> {
        for stmt in body {
            state = self.stmt(stmt, state)?;
        }
        Ok(state)
    }

    fn stmt(&self, stmt: &'a ast::Stmt, state: Assigned<'a>) -> Result<Assigned<'a>, Error> {
        let Some(mut assigned) = state else {
            return Ok(None);
        };
        match stmt {
            ast::Stmt::Expr(e) => match super_init(&e.value) {
                Some(call) => {
                    self.reads_all(call, &assigned)?;
                    if self.base.escapes {
                        let own = self
                            .fields
                            .get(self.base.fields.len()..)
                            .unwrap_or_default();
                        self.escapes_with(&assigned, own);
                    }
                    assigned.extend(self.base.fields);
                }
                None => self.reads(&e.value, &assigned)?,
            },
            ast::Stmt::Assign(a) => {
                self.reads(&a.value, &assigned)?;
                for target in &a.targets {
                    self.assign(target, &mut assigned)?;
                }
            }
            // An annotation without a value reads and assigns nothing.
            ast::Stmt::AnnAssign(a) => {
                if let Some(value) = &a.value {
                    self.reads(value, &assigned)?;
                    self.assign(&a.target, &mut assigned)?;
                }
            }
            // The update reads the field first.
            ast::Stmt::AugAssign(a) => {
                self.reads(&a.target, &assigned)?;
                self.reads(&a.value, &assigned)?;
            }
            ast::Stmt::If(i) => {
                self.reads(&i.test, &assigned)?;
                let mut after = self.body(&i.body, Some(assigned.clone()))?;
                let mut covered = false;
                for clause in &i.elif_else_clauses {
                    if let Some(test) = &clause.test {
                        self.reads(test, &assigned)?;
                    } else {
                        covered = true;
                    }
                    let branch = self.body(&clause.body, Some(assigned.clone()))?;
                    after = meet(after, branch);
                }
                if !covered {
                    after = meet(after, Some(assigned));
                }
                return Ok(after);
            }
            // A loop may run its body no time, and a `break` may leave it
            // before the `else`.
            ast::Stmt::While(w) => {
                self.reads(&w.test, &assigned)?;
                self.body(&w.body, Some(assigned.clone()))?;
                self.body(&w.orelse, Some(assigned.clone()))?;
            }
            ast::Stmt::For(f) => {
                self.reads(&f.iter, &assigned)?;
                self.reads(&f.target, &assigned)?;
                self.body(&f.body, Some(assigned.clone()))?;
                self.body(&f.orelse, Some(assigned.clone()))?;
            }
            ast::Stmt::Return(r) => {
                if let Some(value) = &r.value {
                    self.reads(value, &assigned)?;
                }
                self.all_assigned(Some(&assigned));
                return Ok(None);
            }
            ast::Stmt::Raise(r) => {
                for value in r.exc.iter().chain(&r.cause) {
                    self.reads(value, &assigned)?;
                }
                return Ok(None);
            }
            ast::Stmt::Break(_) | ast::Stmt::Continue(_) => return Ok(None),
            // Any other statement may run its parts in any order, so `self`
            // escapes in each use.
            stmt => {
                let mut uses = Uses {
                    receiver: self.receiver,
                    found: false,
                };
                uses.visit_stmt(stmt);
                if uses.found {
                    self.escapes(&assigned);
                }
            }
        }
        Ok(Some(assigned))
    }

    /// Adds the field that `target` assigns to `assigned`, in the order of
    /// the targets of an unpacking, and checks the uses of `self` in any
    /// other target.
    fn assign(&self, target: &'a ast::Expr, assigned: &mut HashSet<&'a str>) -> Result<(), Error> {
        if let Some(field) = self.field_of(target) {
            assigned.insert(field);
            return Ok(());
        }
        match target {
            ast::Expr::Starred(starred) => self.assign(&starred.value, assigned),
            target if is_pattern(target) => {
                for elt in pattern_elts(target) {
                    self.assign(elt, assigned)?;
                }
                Ok(())
            }
            target => self.reads(target, assigned),
        }
    }

    /// The field that `target` names, when it is a field of `self`.
    fn field_of(&self, target: &'a ast::Expr) -> Option<&'a str> {
        let ast::Expr::Attribute(attr) = target else {
            return None;
        };
        let is_self =
            matches!(&*attr.value, ast::Expr::Name(name) if name.id.as_str() == self.receiver);
        let field = attr.attr.as_str();
        (is_self && self.fields.contains(&field)).then_some(field)
    }

    /// Checks each use of `self` in `expr`, with the fields in `assigned`.
    fn reads(&self, expr: &'a ast::Expr, assigned: &HashSet<&'a str>) -> Result<(), Error> {
        let mut reads = Reads {
            check: self,
            assigned,
            error: None,
        };
        reads.visit_expr(expr);
        reads.error.map_or(Ok(()), Err)
    }

    /// Checks each argument of `call` with the fields in `assigned`.
    fn reads_all(&self, call: &'a ast::ExprCall, assigned: &HashSet<&'a str>) -> Result<(), Error> {
        for arg in &call.arguments.args {
            self.reads(arg, assigned)?;
        }
        for keyword in &call.arguments.keywords {
            self.reads(&keyword.value, assigned)?;
        }
        Ok(())
    }

    /// Notes that `self` escapes with the fields in `assigned`.
    fn escapes(&self, assigned: &HashSet<&str>) {
        self.escapes_with(assigned, self.fields);
    }

    /// Notes that `self` escapes where a method may read `fields`, with the
    /// fields in `assigned`.
    fn escapes_with(&self, assigned: &HashSet<&str>, fields: &'a [&'a str]) {
        self.escaped.set(true);
        self.unset_but(assigned, fields);
    }

    /// Notes each field without a value where `__init__` returns.
    fn all_assigned(&self, assigned: Option<&HashSet<&str>>) {
        if let Some(assigned) = assigned {
            self.unset_but(assigned, self.fields);
        }
    }

    /// Notes each field of `fields` that `assigned` does not have.
    fn unset_but(&self, assigned: &HashSet<&str>, fields: &'a [&'a str]) {
        let missing = fields.iter().filter(|name| !assigned.contains(*name));
        self.unset.borrow_mut().extend(missing);
    }
}

/// The fields that have a value after two paths that join.
fn meet<'a>(a: Assigned<'a>, b: Assigned<'a>) -> Assigned<'a> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.intersection(&b).copied().collect()),
        (a, None) => a,
        (None, b) => b,
    }
}

/// The visitor of the uses of `self` in an expression.
struct Reads<'c, 'a> {
    check: &'c Check<'a>,
    assigned: &'c HashSet<&'a str>,
    error: Option<Error>,
}

impl<'a> Visitor<'a> for Reads<'_, 'a> {
    fn visit_expr(&mut self, expr: &'a ast::Expr) {
        if self.error.is_some() {
            return;
        }
        match expr {
            ast::Expr::Attribute(_) if let Some(field) = self.check.field_of(expr) => {
                if !self.assigned.contains(field) {
                    self.check.unset.borrow_mut().insert(field);
                }
            }
            // `super()` reads `self` without its name.
            ast::Expr::Call(call) if is_super(call) => self.check.escapes(self.assigned),
            ast::Expr::Name(name) if name.id.as_str() == self.check.receiver => {
                if name.ctx.is_load() {
                    self.check.escapes(self.assigned);
                } else {
                    self.error = Some(unsupported(name, "an assignment to self in __init__"));
                }
            }
            // The body of a `lambda` runs later, when its function may read
            // any field.
            ast::Expr::Lambda(_) => {
                let mut uses = Uses {
                    receiver: self.check.receiver,
                    found: false,
                };
                uses.visit_expr(expr);
                if uses.found {
                    self.check.escapes(self.assigned);
                }
            }
            expr => walk_expr(self, expr),
        }
    }
}

/// The visitor that finds whether a statement uses `self`.
struct Uses<'a> {
    receiver: &'a str,
    found: bool,
}

impl<'a> Visitor<'a> for Uses<'_> {
    fn visit_stmt(&mut self, stmt: &'a ast::Stmt) {
        if !self.found {
            walk_stmt(self, stmt);
        }
    }

    fn visit_expr(&mut self, expr: &'a ast::Expr) {
        match expr {
            ast::Expr::Name(name) if name.id.as_str() == self.receiver => self.found = true,
            ast::Expr::Call(call) if is_super(call) => self.found = true,
            expr => walk_expr(self, expr),
        }
    }
}

/// Returns `true` if `call` is `super()`, `false` otherwise.
fn is_super(call: &ast::ExprCall) -> bool {
    matches!(&*call.func, ast::Expr::Name(name) if name.id.as_str() == "super")
}

/// The call of `expr`, when `expr` is `super().__init__(...)`.
fn super_init(expr: &ast::Expr) -> Option<&ast::ExprCall> {
    let ast::Expr::Call(call) = expr else {
        return None;
    };
    let ast::Expr::Attribute(attr) = &*call.func else {
        return None;
    };
    match &*attr.value {
        ast::Expr::Call(sup) if attr.attr.as_str() == "__init__" && is_super(sup) => Some(call),
        _ => None,
    }
}
