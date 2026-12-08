//! The pass over the IR that finds the variables that each `yield` saves.

use crate::ir::{Expr, Func, Place, Program, Stmt, VarId, Visit};

/// Fills the variables of each [`Stmt::Yield`]. A parameter and a variable
/// that the program names, or whose flag it reads, go in every `yield`. The
/// lowering makes a hidden variable for many statements, and it goes only
/// in a `yield` between its uses.
pub(crate) fn live(program: &mut Program) {
    for func in program.funcs.iter_mut().filter(|func| func.generator) {
        fill(func);
    }
}

fn fill(func: &mut Func) {
    let ranges = func.vars.iter().enumerate().map(|(i, var)| {
        let always = i < func.params as usize || !var.hidden || var.flagged;
        match always {
            true => Range::Always,
            false => Range::Unused,
        }
    });
    let mut uses = Uses {
        place: 0,
        ranges: ranges.collect(),
        loops: Vec::new(),
        ends: Vec::new(),
        yields: Vec::new(),
    };
    uses.body(&mut func.body);
    let Uses {
        ranges,
        ends,
        yields,
        ..
    } = uses;
    let vars = (ranges.into_iter().enumerate())
        .filter_map(|(i, range)| {
            let (first, last) = match range {
                Range::Always => (0, u32::MAX),
                Range::Unused => return None,
                Range::Between { first, last, loop_ } => {
                    let end = loop_.and_then(|loop_| ends.get(loop_));
                    (first, end.map_or(last, |end| last.max(*end)))
                }
            };
            Some((VarId::new(i), first, last))
        })
        .collect();
    Saved {
        yields: yields.into_iter(),
        vars,
    }
    .body(&mut func.body);
}

/// The places where a variable may have a value that a read needs.
#[derive(Clone, Copy)]
enum Range {
    Always,
    Unused,
    Between {
        first: u32,
        last: u32,
        /// The outermost loop that starts after `first` and has a use,
        /// which may read the variable again in the next turn.
        loop_: Option<usize>,
    },
}

/// Finds the first and the last use of each variable, where `place` counts
/// the statements in the order of the code. Every read comes after an
/// assignment in each path of the code, so a variable whose uses are all in
/// one turn of a loop gets a new value before the reads of the next turn.
struct Uses {
    place: u32,
    ranges: Vec<Range>,
    /// The loops around the code, from the outermost one, each with its
    /// index in `ends` and the place where it starts.
    loops: Vec<(usize, u32)>,
    /// The place where each loop ends.
    ends: Vec<u32>,
    /// The place of each `yield`.
    yields: Vec<u32>,
}

impl Uses {
    fn use_(&mut self, place: Place) {
        let Place::Local(var) = place else {
            return;
        };
        let range = self.ranges.get_mut(var.index()).expect("a variable");
        match range {
            Range::Always => {}
            Range::Unused => {
                *range = Range::Between {
                    first: self.place,
                    last: self.place,
                    loop_: None,
                }
            }
            Range::Between { first, last, loop_ } => {
                *last = self.place;
                let outer = self.loops.iter().find(|(_, start)| start > first);
                if let Some((index, _)) = outer {
                    // A later loop ends after an earlier one.
                    *loop_ = Some(loop_.map_or(*index, |old| old.max(*index)));
                }
            }
        }
    }

    fn loop_(&mut self, lower: impl FnOnce(&mut Self)) {
        self.place += 1;
        self.loops.push((self.ends.len(), self.place));
        let index = self.ends.len();
        self.ends.push(0);
        lower(self);
        self.loops.pop();
        self.place += 1;
        *self.ends.get_mut(index).expect("the loop") = self.place;
    }
}

impl Visit for Uses {
    fn stmt(&mut self, stmt: &mut Stmt) {
        self.place += 1;
        match stmt {
            Stmt::While { cond, body, else_ } => {
                self.loop_(|this| {
                    this.expr(cond);
                    this.body(body);
                });
                self.body(else_);
            }
            Stmt::ForRange {
                var,
                start,
                stop,
                step,
                body,
                else_,
                ..
            } => {
                for value in [start, stop, step] {
                    self.expr(value);
                }
                self.loop_(|this| {
                    this.use_(*var);
                    this.body(body);
                });
                self.body(else_);
            }
            Stmt::Yield { value, .. } => {
                self.expr(value);
                self.place += 1;
                self.yields.push(self.place);
            }
            _ => {
                stmt.walk(self);
                match stmt {
                    Stmt::Assign { targets, .. } | Stmt::Spread { targets, .. } => {
                        for target in targets {
                            self.use_(*target);
                        }
                    }
                    Stmt::Copy { to: place, .. }
                    | Stmt::Bound { place, .. }
                    | Stmt::Unbind(place)
                    | Stmt::NewCell(place) => self.use_(*place),
                    _ => {}
                }
            }
        }
    }

    fn expr(&mut self, expr: &mut Expr) {
        if let Expr::Load { place, .. } = expr {
            self.use_(*place);
        }
        expr.walk(self);
    }
}

/// Fills the variables of each `yield`.
struct Saved {
    /// The place of each `yield`, in the order of the code.
    yields: std::vec::IntoIter<u32>,
    /// Each variable that a `yield` may save, with its first and its last
    /// place.
    vars: Vec<(VarId, u32, u32)>,
}

impl Visit for Saved {
    fn stmt(&mut self, stmt: &mut Stmt) {
        if let Stmt::Yield { saved, .. } = stmt {
            let place = self.yields.next().expect("the place of the yield");
            *saved = (self.vars.iter())
                .filter(|(_, first, last)| (*first..*last).contains(&place))
                .map(|(var, ..)| *var)
                .collect();
        }
        stmt.walk(self);
    }
}
