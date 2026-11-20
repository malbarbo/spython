//! The pass over the IR that gives a new tuple as values of the wasm. A
//! new tuple has no other reference, so the call that makes it from the
//! values gives the same program, with the same `is`, and a call that
//! only reads the fields makes no tuple.

use crate::ir::{
    Captured, ClassId, Expr, FuncId, Place, Program, Rep, Spread, Stmt, UserClass, Var, VarId,
    Visit,
};

/// Marks each function whose every `return` gives a new tuple, as
/// [`crate::ir::Func::spread`] says. A new tuple is an [`Expr::New`] of the
/// class of the result, or a call of another marked function of the same
/// form, which covers the function of the dispatch of a method and the
/// recursion. The pass starts from every candidate and drops the one with
/// another `return` until nothing changes. The code of a value has the
/// type of its type of function, which every function of the type shares,
/// so it gives one value. An alias gives what its function gives.
pub(crate) fn spread(program: &mut Program) {
    let targets: Vec<FuncId> = (program.funcs.iter().enumerate())
        .map(|(i, func)| func.alias.unwrap_or(FuncId::new(i)))
        .collect();
    let mut forms: Vec<Option<Spread>> = program
        .funcs
        .iter()
        .map(|func| {
            let Rep::Object(class) = func.ret else {
                return None;
            };
            let tuple = program.classes.get(class.index())?.tuple;
            (tuple && func.value.is_none() && func.alias.is_none()).then_some(Spread { class })
        })
        .collect();
    loop {
        let mut changed = false;
        for (i, func) in program.funcs.iter_mut().enumerate() {
            let Some(form) = forms.get(i).cloned().flatten() else {
                continue;
            };
            let mut returns = Returns {
                form: &form,
                forms: &forms,
                targets: &targets,
                new: true,
            };
            returns.body(&mut func.body);
            if !returns.new {
                *forms.get_mut(i).expect("a function of the program") = None;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    for (func, target) in program.funcs.iter_mut().zip(&targets) {
        func.spread = forms.get(target.index()).cloned().flatten();
    }
}

/// Finds whether every `return` of a function gives a new tuple of
/// `form`.
struct Returns<'a> {
    form: &'a Spread,
    forms: &'a [Option<Spread>],
    targets: &'a [FuncId],
    new: bool,
}

impl Visit for Returns<'_> {
    fn stmt(&mut self, stmt: &mut Stmt) {
        if let Stmt::Return(value) = stmt {
            self.new &= match value {
                Some(Expr::New { class, .. }) => *class == self.form.class,
                Some(Expr::Call { func, .. }) => {
                    let target = self.targets.get(func.index()).expect("a function");
                    self.forms.get(target.index()).and_then(Option::as_ref) == Some(self.form)
                }
                _ => false,
            };
        }
        stmt.walk(self);
    }
}

/// Keeps each variable that holds a tuple as one variable per field, when
/// each assignment to it gives a new tuple and each read of it reads a
/// field. The assignment becomes a [`Stmt::Spread`], and the read of a
/// field a read of its variable. The first field keeps the id of the
/// variable. A variable with a flag, in a cell or that is a parameter
/// stays. In the module, only a hidden variable changes, since a name may
/// read the whole tuple where the compiler does not look.
pub(crate) fn unpack(program: &mut Program) {
    let Program {
        body,
        tests,
        vars,
        funcs,
        classes,
        ..
    } = program;
    let forms: Vec<Option<ClassId>> = funcs
        .iter()
        .map(|func| func.spread.as_ref().map(|spread| spread.class))
        .collect();
    let candidates = tuple_vars(vars, 0, classes, |var| var.hidden);
    let mut uses = Uses {
        local: false,
        forms: &forms,
        vars: candidates,
    };
    uses.body(body);
    uses.body(tests.as_deref_mut().unwrap_or_default());
    for func in funcs.iter_mut() {
        uses.body(&mut func.body);
    }
    let mut rewrite = Rewrite {
        local: false,
        vars: split(vars, &uses.vars, classes),
    };
    rewrite.body(body);
    rewrite.body(tests.as_deref_mut().unwrap_or_default());
    for func in funcs.iter_mut() {
        rewrite.body(&mut func.body);
    }
    for func in funcs.iter_mut() {
        let candidates = tuple_vars(&func.vars, func.params as usize, classes, |_| true);
        let mut uses = Uses {
            local: true,
            forms: &forms,
            vars: candidates,
        };
        uses.body(&mut func.body);
        let mut rewrite = Rewrite {
            local: true,
            vars: split(&mut func.vars, &uses.vars, classes),
        };
        rewrite.body(&mut func.body);
    }
}

/// The class of each variable of `vars` that may hold its tuple as one
/// variable per field, which `keep` picks among those after the first
/// `params`.
fn tuple_vars(
    vars: &[Var],
    params: usize,
    classes: &[UserClass],
    keep: impl Fn(&Var) -> bool,
) -> Vec<Option<ClassId>> {
    (vars.iter().enumerate())
        .map(|(i, var)| {
            let Rep::Object(class) = var.rep else {
                return None;
            };
            let tuple = classes.get(class.index())?.tuple;
            let free = !var.flagged && !var.cell && !var.ordered && i >= params;
            (tuple && free && keep(var)).then_some(class)
        })
        .collect()
}

/// Makes the variables of each field of each variable that `classes` has
/// a class for, and gives the variable of each field, which is `None` for
/// a field of the rep `None`. A tuple with no field of a value stays.
fn split(
    vars: &mut Vec<Var>,
    candidates: &[Option<ClassId>],
    classes: &[UserClass],
) -> Vec<Option<Vec<Option<VarId>>>> {
    let mut fields = Vec::new();
    for (i, class) in candidates.iter().enumerate() {
        let reps = class.map(|class| &classes.get(class.index()).expect("a class").fields);
        let Some(reps) = reps.filter(|reps| reps.iter().any(|rep| *rep != Rep::None)) else {
            fields.push(None);
            continue;
        };
        let mut first = Some(VarId::new(i));
        let ids = reps
            .iter()
            .map(|rep| {
                if *rep == Rep::None {
                    return None;
                }
                if let Some(id) = first.take() {
                    vars.get_mut(id.index()).expect("a variable").rep = *rep;
                    return Some(id);
                }
                vars.push(Var {
                    rep: *rep,
                    flagged: false,
                    ordered: false,
                    cell: false,
                    hidden: true,
                });
                Some(VarId::new(vars.len() - 1))
            })
            .collect();
        fields.push(Some(ids));
    }
    fields
}

/// The id of the variable of `place` when it is a variable of the scope,
/// a local one when `local` is `true`, and a global one otherwise.
fn in_scope(local: bool, place: Place) -> Option<usize> {
    match (place, local) {
        (Place::Local(var), true) | (Place::Global(var), false) => Some(var.index()),
        _ => None,
    }
}

/// Finds the variables of the scope whose every assignment gives a new
/// tuple of their class and whose every read reads a field. Each one that
/// fails loses its class in `vars`.
struct Uses<'a> {
    local: bool,
    /// The class of the tuple of each function that gives it as values.
    forms: &'a [Option<ClassId>],
    vars: Vec<Option<ClassId>>,
}

impl Uses<'_> {
    fn drop(&mut self, place: Place) {
        if let Some(class) = in_scope(self.local, place).and_then(|i| self.vars.get_mut(i)) {
            *class = None;
        }
    }

    /// Returns `true` if `value` is a new tuple of `class`, `false`
    /// otherwise.
    fn new_tuple(&self, value: &Expr, class: ClassId) -> bool {
        match value {
            Expr::New { class: other, .. } => *other == class,
            Expr::Call { func, .. } => {
                self.forms.get(func.index()).copied().flatten() == Some(class)
            }
            _ => false,
        }
    }
}

impl Visit for Uses<'_> {
    fn stmt(&mut self, stmt: &mut Stmt) {
        match stmt {
            Stmt::Assign { targets, value } => match targets.as_slice() {
                [place] => {
                    let i = in_scope(self.local, *place);
                    let class = i.and_then(|i| self.vars.get(i).copied().flatten());
                    if class.is_some_and(|class| !self.new_tuple(value, class)) {
                        self.drop(*place);
                    }
                }
                places => {
                    for place in places.iter().copied() {
                        self.drop(place);
                    }
                }
            },
            Stmt::Spread { targets, .. } => {
                for place in targets.iter().copied() {
                    self.drop(place);
                }
            }
            Stmt::Copy { from, to } => {
                self.drop(Place::Global(*from));
                self.drop(*to);
            }
            Stmt::ForRange { var, .. } => self.drop(*var),
            _ => {}
        }
        stmt.walk(self);
    }

    fn expr(&mut self, expr: &mut Expr) {
        match expr {
            Expr::Field { object, .. }
                if matches!(
                    &**object,
                    Expr::Load { place, check: None, .. }
                        if in_scope(self.local, *place).is_some()
                ) => {}
            Expr::Load { place, .. } => self.drop(*place),
            Expr::Closure {
                captures: Some(captures),
                ..
            } => {
                for captured in captures.iter() {
                    if let Captured::Cell(var) = captured {
                        self.drop(Place::Local(*var));
                    }
                }
                expr.walk(self);
            }
            _ => expr.walk(self),
        }
    }
}

/// Changes each assignment to a variable of `vars` into a
/// [`Stmt::Spread`], and each read of a field of it into a read of the
/// variable of the field.
struct Rewrite {
    local: bool,
    vars: Vec<Option<Vec<Option<VarId>>>>,
}

impl Rewrite {
    /// The variable of each field of the variable of `place`, when it
    /// holds its tuple as one variable per field.
    fn fields(&self, place: Place) -> Option<&[Option<VarId>]> {
        let i = in_scope(self.local, place)?;
        self.vars.get(i)?.as_deref()
    }

    /// The place of `var`, a variable of the scope.
    fn place(&self, var: VarId) -> Place {
        if self.local {
            Place::Local(var)
        } else {
            Place::Global(var)
        }
    }
}

impl Visit for Rewrite {
    fn stmt(&mut self, stmt: &mut Stmt) {
        if let Stmt::Assign { targets, value } = stmt
            && let [place] = targets.as_slice()
            && let Some(fields) = self.fields(*place)
        {
            let targets = fields
                .iter()
                .flatten()
                .map(|var| self.place(*var))
                .collect();
            let value = std::mem::replace(value, Expr::None);
            *stmt = Stmt::Spread { value, targets };
        }
        stmt.walk(self);
    }

    fn expr(&mut self, expr: &mut Expr) {
        if let Expr::Field {
            object, field, rep, ..
        } = expr
            && let Expr::Load { place, .. } = &**object
            && let Some(fields) = self.fields(*place)
        {
            let var = fields.get(*field as usize).copied().flatten();
            *expr = match var {
                Some(var) => Expr::Load {
                    place: self.place(var),
                    rep: *rep,
                    check: None,
                },
                None => Expr::None,
            };
            return;
        }
        expr.walk(self);
    }
}
