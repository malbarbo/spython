//! The statements in the body of a class, and which names of the class have
//! a value at each of them.

use std::collections::{BTreeMap, HashMap};

use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextSize};

use super::flow::{
    Clause, clauses, constant_truth, is_pattern, live_body, live_clauses, pattern_elts,
    target_names,
};

/// The names of the class that may have a value at some point of the body,
/// each with `true` when it has one on every path to the point. A name
/// outside the map has none on any path.
pub(super) type Held<'a> = BTreeMap<&'a str, bool>;

/// Returns `true` if `stmt`, a statement of the body of a class or of a
/// statement in it, is one that the body runs as the code of a module does,
/// `false` otherwise. An assignment with an annotation is not, since it
/// declares a field.
pub(super) fn runs_in_body(stmt: &ast::Stmt) -> bool {
    let all = |body: &[ast::Stmt]| body.iter().all(runs_in_body);
    match stmt {
        ast::Stmt::Expr(_)
        | ast::Stmt::Assert(_)
        | ast::Stmt::Pass(_)
        | ast::Stmt::Break(_)
        | ast::Stmt::Continue(_) => true,
        ast::Stmt::Assign(a) => a.targets.iter().all(is_body_target),
        ast::Stmt::AugAssign(a) => a.target.is_name_expr() || a.target.is_subscript_expr(),
        ast::Stmt::Delete(d) => {
            (d.targets.iter()).all(|target| target.is_name_expr() || target.is_subscript_expr())
        }
        ast::Stmt::If(i) => {
            all(&i.body) && (i.elif_else_clauses.iter()).all(|clause| all(&clause.body))
        }
        ast::Stmt::While(w) => all(&w.body) && all(&w.orelse),
        ast::Stmt::For(f) => {
            !f.is_async && is_body_target(&f.target) && all(&f.body) && all(&f.orelse)
        }
        _ => false,
    }
}

fn is_body_target(target: &ast::Expr) -> bool {
    match target {
        ast::Expr::Name(_) | ast::Expr::Subscript(_) => true,
        ast::Expr::Starred(starred) => is_body_target(&starred.value),
        target => is_pattern(target) && pattern_elts(target).iter().all(is_body_target),
    }
}

/// Each name in `target`, a target of an assignment, of a `for` or of a
/// `del`.
fn names(target: &ast::Expr) -> Vec<&ast::ExprName> {
    (target_names(target).into_iter())
        .filter_map(ast::Expr::as_name_expr)
        .collect()
}

/// Each name that `stmt`, a statement of the body of a class, gives a value
/// to, once for each place. A `def` and an annotation alone give none.
pub(super) fn attribute_names(stmt: &ast::Stmt) -> Vec<&ast::ExprName> {
    let mut names = changed_names(stmt);
    names.retain(|name| !name.ctx.is_del());
    names
}

/// Each of the [`attribute_names`] of `stmt`, together with each name that a
/// `del` in `stmt` deletes.
pub(super) fn changed_names(stmt: &ast::Stmt) -> Vec<&ast::ExprName> {
    match stmt {
        ast::Stmt::AnnAssign(a) if a.value.is_some() => names(&a.target),
        ast::Stmt::Assign(a) => a.targets.iter().flat_map(names).collect(),
        ast::Stmt::AugAssign(a) => names(&a.target),
        ast::Stmt::Delete(d) => d.targets.iter().flat_map(names).collect(),
        ast::Stmt::If(i) => live_clauses(i)
            .flat_map(|(_, body)| body)
            .flat_map(changed_names)
            .collect(),
        ast::Stmt::While(w) => (live_body(&w.test, true, &w.body).iter())
            .chain(live_body(&w.test, false, &w.orelse))
            .flat_map(changed_names)
            .collect(),
        ast::Stmt::For(f) => (names(&f.target).into_iter())
            .chain(f.body.iter().chain(&f.orelse).flat_map(changed_names))
            .collect(),
        _ => Vec::new(),
    }
}

/// The names that have a value at each statement in a statement of the body
/// of a class.
#[derive(Default)]
pub(super) struct Flow<'a> {
    /// The names at the start of each statement that some path gets to, by
    /// the place where the statement starts. For a `while`, they are the
    /// names at each test.
    pub at: HashMap<TextSize, Held<'a>>,
    /// What each `break` of each loop around the code leaves.
    breaks: Vec<Option<Held<'a>>>,
}

impl<'a> Flow<'a> {
    /// The names after `body`, where `held` are the names before it, and
    /// `None` when no path gets to the end of `body`.
    pub fn body(&mut self, body: &'a [ast::Stmt], held: Held<'a>) -> Option<Held<'a>> {
        (body.iter()).try_fold(held, |held, stmt| self.stmt(stmt, held))
    }

    fn stmt(&mut self, stmt: &'a ast::Stmt, mut held: Held<'a>) -> Option<Held<'a>> {
        if let ast::Stmt::While(w) = stmt {
            held = at_each_turn(stmt, held);
            self.at.insert(stmt.start(), held.clone());
            let ends = constant_truth(&w.test) != Some(true);
            let body = live_body(&w.test, true, &w.body);
            return self.looped(body, &w.orelse, held.clone(), ends.then_some(held));
        }
        self.at.insert(stmt.start(), held.clone());
        match stmt {
            ast::Stmt::Assert(a) if constant_truth(&a.test) == Some(false) => None,
            ast::Stmt::Break(_) => {
                let breaks = self.breaks.pop().expect("a loop around the break");
                self.breaks.push(join(breaks, Some(held)));
                None
            }
            ast::Stmt::Continue(_) => None,
            ast::Stmt::If(i) => {
                let clauses = clauses(i);
                let mut after = None;
                for clause in clauses.iter().filter(|clause| clause.runs) {
                    after = join(after, self.body(clause.body, held.clone()));
                }
                let goes_past = !clauses.iter().any(Clause::is_last);
                join(after, goes_past.then_some(held))
            }
            ast::Stmt::For(f) => {
                let held = at_each_turn(stmt, held);
                let mut body = held.clone();
                bind(&mut body, names(&f.target));
                self.looped(&f.body, &f.orelse, body, Some(held))
            }
            stmt => {
                bind(&mut held, changed_names(stmt));
                Some(held)
            }
        }
    }

    /// The names after a loop with `body` and the `else` of `orelse`, where
    /// `turn` are the names at the start of the body, and `end` the ones
    /// when the loop has no more turns.
    fn looped(
        &mut self,
        body: &'a [ast::Stmt],
        orelse: &'a [ast::Stmt],
        turn: Held<'a>,
        end: Option<Held<'a>>,
    ) -> Option<Held<'a>> {
        self.breaks.push(None);
        self.body(body, turn);
        let breaks = self.breaks.pop().expect("the breaks of the loop");
        join(breaks, end.and_then(|held| self.body(orelse, held)))
    }
}

/// The names at the start of any turn of `stmt`, a loop, where `held` are
/// the ones before the loop.
fn at_each_turn<'a>(stmt: &'a ast::Stmt, mut held: Held<'a>) -> Held<'a> {
    for name in changed_names(stmt) {
        if !name.ctx.is_del() {
            held.entry(name.id.as_str()).or_insert(false);
        } else if let Some(always) = held.get_mut(name.id.as_str()) {
            *always = false;
        }
    }
    held
}

/// Gives each of `names` a value, or takes it out for a name of a `del`.
fn bind<'a>(held: &mut Held<'a>, names: Vec<&'a ast::ExprName>) {
    for name in names {
        if name.ctx.is_del() {
            held.remove(name.id.as_str());
        } else {
            held.insert(name.id.as_str(), true);
        }
    }
}

/// The names where two paths meet.
fn join<'a>(a: Option<Held<'a>>, b: Option<Held<'a>>) -> Option<Held<'a>> {
    let (mut a, b) = match (a, b) {
        (Some(a), Some(b)) => (a, b),
        (a, b) => return a.or(b),
    };
    for (name, always) in &mut a {
        *always &= b.get(name) == Some(&true);
    }
    for name in b.into_keys() {
        a.entry(name).or_insert(false);
    }
    Some(a)
}
