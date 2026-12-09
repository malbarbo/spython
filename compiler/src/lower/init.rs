//! The fields that an `__init__` may leave without a value where a read
//! may see them, as the definite assignment of Java finds. A read of such a
//! field tests for a value and raises `AttributeError` without one.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;

use ruff_python_ast as ast;
use ruff_python_ast::visitor::{Visitor, walk_expr, walk_stmt};

use super::flow::{is_pattern, pattern_elts};
use super::{params_of, unsupported};
use crate::Error;

/// What `super().__init__(...)` does in an `__init__`, which calls the
/// `__init__` of the base, or the one of `object` without a base.
#[derive(Clone, Copy)]
pub(super) struct Base<'f> {
    /// The fields that the `__init__` of the base assigns, which are the
    /// first fields of the subclass.
    pub fields: &'f [&'f str],
    /// The fields whose name is also an attribute that the class always
    /// has, which a read of the field without a value gives.
    pub given: &'f [&'f str],
    /// `true` when the `__init__` of the base lets `self` escape, where a
    /// method of the subclass may read a field of the subclass.
    pub escapes: bool,
}

/// What [`check_init`] finds in an `__init__`.
pub(super) struct Init {
    /// `true` when `self` may escape.
    pub escapes: bool,
    /// The fields that the `__init__` may leave without a value at a read
    /// of the field, where `self` escapes, or where the `__init__` returns,
    /// in the order of the fields.
    pub unset: Vec<String>,
    /// Each call of a setter through an assignment on `self`.
    pub calls: Vec<SetterCall>,
}

/// A call of the setter of a `property` in an `__init__`.
#[derive(Clone)]
pub(super) struct SetterCall {
    pub name: String,
    /// The fields that have a value before the call.
    pub before: Vec<String>,
    /// The fields that the code after the call takes to have a value.
    pub after: Vec<String>,
}

/// A setter, with the path of its file.
type Setter<'a> = (&'a str, &'a ast::StmtFunctionDef);

/// The setter of the `property` of a name on `self`, and `None` for a name
/// of no `property` with a setter.
pub(super) type Setters<'s, 'a> = &'s dyn Fn(&str) -> Option<Setter<'a>>;

/// What `init` does with `fields`, as [`Init`] says. `self` escapes in an
/// argument, in an assignment to another variable or field, in `super()`,
/// and in any use other than the read or the assignment of a field. It also
/// escapes in a read that may raise `AttributeError`, whose traceback looks
/// at the fields with a value.
/// `super().__init__(...)` as a statement assigns the fields of `base`, and
/// lets `self` escape when the `__init__` of the base does. An assignment
/// to a `property` on `self` runs the code of the setter that `setters`
/// gives, with the fields that have a value there.
pub(super) fn check_init<'a>(
    init: &'a ast::StmtFunctionDef,
    fields: &'a [&'a str],
    base: Base<'a>,
    setters: Setters<'_, 'a>,
) -> Result<Init, Error> {
    let check = Check::new(init, (fields, base.given), Some((base, setters)));
    let after = check.body(&init.body, Some(HashSet::new()))?;
    check.all_assigned(after.as_ref());
    let unset = check.unset.borrow();
    let unset = (fields.iter())
        .filter(|name| unset.contains(*name))
        .map(|name| (*name).to_owned());
    Ok(Init {
        escapes: check.escaped.get(),
        unset: unset.collect(),
        calls: check.calls.take(),
    })
}

/// The fields that `init`, the `__init__` of an `Enum` with `fields`, may
/// leave without a value at a read of the field, where `self` escapes, or
/// where it returns. The name and the value of a member have a value when
/// it starts.
pub(super) fn check_enum_init<'a>(
    init: &'a ast::StmtFunctionDef,
    fields: &'a [&'a str],
) -> Result<Vec<String>, Error> {
    let check = Check::new(init, (fields, &[]), None);
    let after = check.body(&init.body, Some(HashSet::from(["name", "value"])))?;
    check.all_assigned(after.as_ref());
    let unset = check.unset.borrow();
    Ok((fields.iter())
        .filter(|name| unset.contains(*name))
        .map(|name| (*name).to_owned())
        .collect())
}

/// The fields of `unset` that `post_init`, the `__post_init__` of a
/// dataclass with `fields`, may leave without a value at a read of the
/// field, where `self` escapes, or where it returns. The other fields have
/// a value when it starts, and `super()` lets `self` escape.
pub(super) fn check_post_init<'a>(
    post_init: &'a ast::StmtFunctionDef,
    fields: &'a [&'a str],
    unset: &[&str],
) -> Result<Vec<String>, Error> {
    let check = Check::new(post_init, (fields, &[]), None);
    let assigned = (fields.iter())
        .filter(|field| !unset.contains(field))
        .copied()
        .collect();
    let after = check.setter_body(post_init, assigned)?;
    check.all_assigned(after.as_ref());
    let found = check.unset.borrow();
    Ok((unset.iter())
        .filter(|name| found.contains(*name))
        .map(|name| (*name).to_owned())
        .collect())
}

/// Returns `true` if `setter` may run in the place of the setter of
/// `call`, a call in an `__init__` with `fields`, where the class always
/// has an attribute for each name of `given`, `false` otherwise. The
/// `__init__` leaves `unset` without a value where a read may see them,
/// and lets `self` escape when `escapes`. The setter has to read no field
/// that the `__init__` takes to have a value, let `self` escape only where
/// the `__init__` does, and give a value to the fields that the code after
/// the call reads.
pub(super) fn may_override(
    setter: &ast::StmtFunctionDef,
    call: &SetterCall,
    (fields, given): (&[&str], &[&str]),
    unset: &[String],
    escapes: bool,
) -> Result<bool, Error> {
    let before: HashSet<&str> = (call.before.iter()).map(String::as_str).collect();
    let check = Check::new(setter, (fields, given), None);
    let after = check.setter_body(setter, before.clone())?;
    let optional = |field: &&str| unset.iter().any(|name| name == field);
    let reads = check.unset.borrow().iter().all(optional);
    let escape = !check.escaped.get()
        || escapes && (fields.iter()).all(|field| before.contains(field) || optional(field));
    let assigns =
        after.is_none_or(|after| (call.after.iter()).all(|field| after.contains(field.as_str())));
    Ok(reads && escape && assigns)
}

struct Check<'s, 'a> {
    /// The name of the first parameter of the method.
    receiver: &'a str,
    fields: &'a [&'a str],
    /// The fields of [`Base::given`].
    given: &'a [&'a str],
    /// The base and the setters of `__init__`, and `None` in the code of a
    /// setter, where `super()` and an assignment to a `property` let
    /// `self` escape.
    init: Option<(Base<'a>, Setters<'s, 'a>)>,
    /// Whether `self` escaped somewhere.
    escaped: Cell<bool>,
    /// The fields that a read may see without a value.
    unset: RefCell<HashSet<&'a str>>,
    /// Each call of a setter in the code.
    calls: RefCell<Vec<SetterCall>>,
    /// The fields that have a value where the code of a setter returns,
    /// which ends the setter alone.
    returned: RefCell<Assigned<'a>>,
}

/// The fields that have a value at a point of the code, and `None` at a
/// point that the code never reaches.
type Assigned<'a> = Option<HashSet<&'a str>>;

impl<'s, 'a> Check<'s, 'a> {
    fn new(
        method: &'a ast::StmtFunctionDef,
        (fields, given): (&'a [&'a str], &'a [&'a str]),
        init: Option<(Base<'a>, Setters<'s, 'a>)>,
    ) -> Self {
        let receiver = (params_of(method).next())
            .expect("a method with self")
            .name()
            .as_str();
        Check {
            receiver,
            fields,
            given,
            init,
            escaped: Cell::new(false),
            unset: RefCell::new(HashSet::new()),
            calls: RefCell::new(Vec::new()),
            returned: RefCell::new(None),
        }
    }

    /// The fields that have a value after the code of `setter`, the method
    /// of the check, which runs with the fields in `assigned`.
    fn setter_body(
        &self,
        setter: &'a ast::StmtFunctionDef,
        assigned: HashSet<&'a str>,
    ) -> Result<Assigned<'a>, Error> {
        let after = self.body(&setter.body, Some(assigned))?;
        Ok(meet(after, self.returned.take()))
    }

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
            ast::Stmt::Expr(e) => match super_init(&e.value).zip(self.init) {
                Some((call, (base, _))) => {
                    self.reads_all(call, &assigned)?;
                    if base.escapes {
                        let own = self.fields.get(base.fields.len()..).unwrap_or_default();
                        self.escapes_with(&assigned, own);
                    }
                    assigned.extend(base.fields);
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
                match self.init {
                    Some(_) => self.all_assigned(Some(&assigned)),
                    None => {
                        let returned = self.returned.take();
                        self.returned.replace(meet(returned, Some(assigned)));
                    }
                }
                return Ok(None);
            }
            ast::Stmt::Raise(r) => {
                for value in r.exc.iter().chain(&r.cause) {
                    self.reads(value, &assigned)?;
                }
                return Ok(None);
            }
            // Any statement of the body may raise, so a handler and the
            // `finally` start from the fields that the code assigned before
            // the `try`.
            ast::Stmt::Try(t) => {
                let body = self.body(&t.body, Some(assigned.clone()))?;
                let mut after = self.body(&t.orelse, body)?;
                for handler in &t.handlers {
                    let ast::ExceptHandler::ExceptHandler(handler) = handler;
                    if let Some(type_) = &handler.type_ {
                        self.reads(type_, &assigned)?;
                    }
                    let branch = self.body(&handler.body, Some(assigned.clone()))?;
                    after = meet(after, branch);
                }
                let cleanup = self.body(&t.finalbody, Some(assigned))?;
                return Ok(after.zip(cleanup).map(|(mut after, cleanup)| {
                    after.extend(cleanup);
                    after
                }));
            }
            // An `__exit__` may keep an exception of the body from going on,
            // so the code after the `with` may see only the fields that the
            // code assigned before the body.
            ast::Stmt::With(w) => {
                for item in &w.items {
                    self.reads(&item.context_expr, &assigned)?;
                    if let Some(target) = &item.optional_vars {
                        self.assign(target, &mut assigned)?;
                    }
                }
                let body = self.body(&w.body, Some(assigned.clone()))?;
                return Ok(meet(body, Some(assigned)));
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
        if let Some((name, setter)) = self.setter_of(target) {
            let before = names(assigned);
            // A setter that always raises leaves code that never runs.
            if let Some(after) = self.setter(setter, assigned.clone())? {
                *assigned = after;
            }
            self.calls.borrow_mut().push(SetterCall {
                name: name.to_owned(),
                before,
                after: names(assigned),
            });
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

    /// The name of the attribute that `target` names, when it is an
    /// attribute of `self`.
    fn self_attribute(&self, target: &'a ast::Expr) -> Option<&'a str> {
        let ast::Expr::Attribute(attr) = target else {
            return None;
        };
        matches!(&*attr.value, ast::Expr::Name(name) if name.id.as_str() == self.receiver)
            .then_some(attr.attr.as_str())
    }

    /// The field that `target` names, when it is a field of `self`.
    fn field_of(&self, target: &'a ast::Expr) -> Option<&'a str> {
        self.self_attribute(target)
            .filter(|field| self.fields.contains(field))
    }

    /// The name of the `property` that `target` names on `self`, with its
    /// setter, when the code is the one of `__init__`.
    fn setter_of(&self, target: &'a ast::Expr) -> Option<(&'a str, Setter<'a>)> {
        let name = self.self_attribute(target)?;
        let (_, setters) = self.init?;
        Some((name, setters(name)?))
    }

    /// The fields that have a value after the code of `setter`, which runs
    /// with the fields in `assigned`.
    fn setter(
        &self,
        (path, setter): Setter<'a>,
        assigned: HashSet<&'a str>,
    ) -> Result<Assigned<'a>, Error> {
        let check = Check::new(setter, (self.fields, self.given), None);
        let after = (check.setter_body(setter, assigned)).map_err(|error| error.in_file(path))?;
        if check.escaped.get() {
            self.escaped.set(true);
        }
        self.unset.borrow_mut().extend(check.unset.take());
        Ok(after)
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

/// The fields of `assigned`, in no order.
fn names(assigned: &HashSet<&str>) -> Vec<String> {
    assigned.iter().map(|name| (*name).to_owned()).collect()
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
struct Reads<'c, 's, 'a> {
    check: &'c Check<'s, 'a>,
    assigned: &'c HashSet<&'a str>,
    error: Option<Error>,
}

impl<'a> Visitor<'a> for Reads<'_, '_, 'a> {
    fn visit_expr(&mut self, expr: &'a ast::Expr) {
        if self.error.is_some() {
            return;
        }
        match expr {
            ast::Expr::Attribute(_) if let Some(field) = self.check.field_of(expr) => {
                if self.assigned.contains(field) {
                    return;
                }
                self.check.unset.borrow_mut().insert(field);
                if !self.check.given.contains(&field) {
                    self.check.escapes(self.assigned);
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
