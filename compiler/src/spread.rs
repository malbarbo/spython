//! The pass over the IR that gives a new tuple as values of the wasm. A
//! new tuple has no other reference, so the call that makes it from the
//! values gives the same program, with the same `is`, and a call that
//! only reads the fields makes no tuple.

use std::collections::VecDeque;

use crate::ir::{
    ClassId, Expr, Func, FuncId, Place, Program, Rep, Spread, Stmt, UserClass, Var, VarId, Visit,
};

/// Marks each function whose every `return` gives a new tuple, as
/// [`crate::ir::Func::spread`] says, which covers the dispatch of a method
/// and the recursion. A field spreads when every `return` gives a new
/// tuple in it, and a call spreads only what its function spreads. A
/// function that is the code of a value stays out, since
/// every function of its type shares the type of the code. An alias keeps
/// no form, since a call of it runs its function.
pub(crate) fn spread(program: &mut Program) {
    let classes = &program.classes;
    let targets = targets(&program.funcs);
    let mut forms: Vec<Option<Spread>> = program
        .funcs
        .iter()
        .map(|func| {
            let class = tuple_class(classes, func.ret)?;
            (func.value.is_none() && func.alias.is_none()).then(|| widest(classes, class))
        })
        .collect();
    let returns: Vec<Vec<Shape>> = (program.funcs.iter_mut().zip(&forms))
        .map(|(func, form)| {
            let mut returns = Returns(Vec::new());
            if form.is_some() {
                returns.body(&mut func.body);
            }
            returns.0
        })
        .collect();
    // The functions whose form may narrow when the form of each one does.
    let mut callers = vec![Vec::new(); forms.len()];
    for (i, shapes) in returns.iter().enumerate() {
        let mut calls = Vec::new();
        for shape in shapes {
            shape.calls(&mut calls);
        }
        for func in calls {
            let target = targets.get(func.index()).expect("a function");
            callers.get_mut(target.index()).expect("a function").push(i);
        }
    }
    // Each form starts with every field that may spread, and narrows by
    // the returns until no form changes.
    let mut queued: Vec<bool> = forms.iter().map(Option::is_some).collect();
    let mut queue: VecDeque<usize> = (queued.iter().enumerate())
        .filter_map(|(i, queued)| queued.then_some(i))
        .collect();
    while let Some(i) = queue.pop_front() {
        *queued.get_mut(i).expect("a function") = false;
        let given = Given {
            classes,
            forms: &forms,
            targets: &targets,
        };
        let form = forms.get(i).expect("a function");
        let shapes = returns.get(i).expect("a function");
        let narrowed = shapes.iter().fold(form.clone(), |form, shape| {
            let form = form?;
            let given = given.shape(shape)?;
            (given.class == form.class).then(|| meet(&form, &given))
        });
        if narrowed != *form {
            *forms.get_mut(i).expect("a function") = narrowed;
            for caller in callers.get(i).expect("a function") {
                let queued = queued.get_mut(*caller).expect("a function");
                if !*queued {
                    *queued = true;
                    queue.push_back(*caller);
                }
            }
        }
    }
    for (func, form) in program.funcs.iter_mut().zip(forms) {
        func.spread = form;
    }
}

/// The class of a tuple of `rep`, which `None` does not hold.
fn tuple_class(classes: &[UserClass], rep: Rep) -> Option<ClassId> {
    let Rep::Object(class) = rep else {
        return None;
    };
    classes
        .get(class.index())
        .expect("a class of the program")
        .tuple
        .then_some(class)
}

/// The form of `class` where each field that holds a tuple spreads.
fn widest(classes: &[UserClass], class: ClassId) -> Spread {
    let fields = &classes.get(class.index()).expect("a class").fields;
    Spread {
        class,
        fields: (fields.iter())
            .map(|rep| tuple_class(classes, *rep).map(|class| widest(classes, class)))
            .collect(),
    }
}

/// The form that spreads the fields that both `a` and `b` spread, two
/// forms of the same class.
fn meet(a: &Spread, b: &Spread) -> Spread {
    Spread {
        class: a.class,
        fields: (a.fields.iter().zip(&b.fields))
            .map(|pair| match pair {
                (Some(a), Some(b)) if a.class == b.class => Some(meet(a, b)),
                _ => None,
            })
            .collect(),
    }
}

/// The id of the function that a call of each function of `funcs` runs,
/// which is the function that its alias names, when it has one.
fn targets(funcs: &[Func]) -> Vec<FuncId> {
    (funcs.iter().enumerate())
        .map(|(i, func)| func.alias.unwrap_or(FuncId::new(i)))
        .collect()
}

/// The form that a value gives as a new tuple.
struct Given<'a> {
    classes: &'a [UserClass],
    /// The form of each function that gives its tuple as values, by the id
    /// of the function that [`targets`] gives.
    forms: &'a [Option<Spread>],
    targets: &'a [FuncId],
}

impl Given<'_> {
    /// The form that `value` gives as a new tuple, and `None` when it is
    /// no new tuple.
    fn of(&self, value: &Expr) -> Option<Spread> {
        self.shape(&Shape::of(value))
    }

    /// The form that a value of `shape` gives as a new tuple, and `None`
    /// when it is no new tuple. A new tuple is an [`Expr::New`] of a tuple
    /// or a call of functions that all give their tuple as values, in the
    /// fields that all of them spread.
    fn shape(&self, shape: &Shape) -> Option<Spread> {
        match shape {
            Shape::New(class, fields) => {
                tuple_class(self.classes, Rep::Object(*class))?;
                Some(Spread {
                    class: *class,
                    fields: fields.iter().map(|field| self.shape(field)).collect(),
                })
            }
            Shape::Call(funcs) => {
                let form = |func: &FuncId| {
                    let target = self.targets.get(func.index()).expect("a function");
                    self.forms.get(target.index()).cloned().flatten()
                };
                let (first, rest) = funcs.split_first().expect("a function");
                rest.iter().try_fold(form(first)?, |given, func| {
                    let other = form(func)?;
                    (other.class == given.class).then(|| meet(&given, &other))
                })
            }
            Shape::Other => None,
        }
    }
}

/// The part of a value that decides the form that [`Given`] gives. A call
/// has the functions that it may run.
enum Shape {
    New(ClassId, Vec<Shape>),
    Call(Vec<FuncId>),
    Other,
}

impl Shape {
    fn of(value: &Expr) -> Shape {
        match value {
            Expr::New { class, fields } => {
                Shape::New(*class, fields.iter().map(Shape::of).collect())
            }
            Expr::Call { func, .. } => Shape::Call(vec![*func]),
            Expr::Dispatch { arms, default, .. } => Shape::Call(
                (arms.iter().map(|(_, func)| *func))
                    .chain(*default)
                    .collect(),
            ),
            _ => Shape::Other,
        }
    }

    /// Adds each function that a call of the shape calls to `funcs`.
    fn calls(&self, funcs: &mut Vec<FuncId>) {
        match self {
            Shape::New(_, fields) => {
                for field in fields {
                    field.calls(funcs);
                }
            }
            Shape::Call(called) => funcs.extend(called),
            Shape::Other => {}
        }
    }
}

/// The shape of the value of each `return` of a function, and
/// [`Shape::Other`] for a `return` with no value.
struct Returns(Vec<Shape>);

impl Visit for Returns {
    fn stmt(&mut self, stmt: &mut Stmt) {
        if let Stmt::Return(value) = stmt {
            self.0.push(value.as_ref().map_or(Shape::Other, Shape::of));
        }
        stmt.walk(self);
    }
}

/// Keeps each variable that holds a tuple as one variable per field, when
/// each assignment to it gives a new tuple and each read of it reads a
/// field. The assignment becomes a [`Stmt::Spread`], and the read of a
/// field a read of its variable. A field that holds a tuple has one
/// variable per field of its own when each read of it reads a field of
/// it, and one variable for the whole tuple otherwise, which the
/// assignment makes once. The first field keeps the id of the variable. A
/// variable with a flag, in a cell or that is a parameter stays. In the
/// module, only a hidden variable changes, since the REPL will compile
/// code that reads a named global after this pass.
pub(crate) fn unpack(program: &mut Program) {
    let Program {
        body,
        tests,
        vars,
        funcs,
        classes,
        ..
    } = program;
    // The forms leave the functions while the bodies change, and go back.
    let forms: Vec<Option<Spread>> = funcs.iter_mut().map(|func| func.spread.take()).collect();
    let targets = targets(funcs);
    let given = Given {
        classes,
        forms: &forms,
        targets: &targets,
    };
    let module = tuple_vars(vars, 0, classes, |var| var.hidden);
    let mut bodies: Vec<&mut [Stmt]> = vec![body, tests.as_deref_mut().unwrap_or_default()];
    bodies.extend(funcs.iter_mut().map(|func| &mut func.body[..]));
    unpack_scope(false, &given, vars, module, &mut bodies);
    for func in funcs.iter_mut() {
        let locals = tuple_vars(&func.vars, func.params as usize, classes, |_| true);
        unpack_scope(true, &given, &mut func.vars, locals, &mut [&mut func.body]);
    }
    for (func, form) in funcs.iter_mut().zip(forms) {
        func.spread = form;
    }
}

/// Splits each variable of `candidates` whose assignments and reads in
/// `bodies` allow it, among `vars`, the variables of the scope that `local`
/// says.
fn unpack_scope(
    local: bool,
    given: &Given,
    vars: &mut Vec<Var>,
    candidates: Vec<Option<Candidate>>,
    bodies: &mut [&mut [Stmt]],
) {
    if candidates.iter().all(Option::is_none) {
        return;
    }
    let mut uses = Uses {
        local,
        given,
        vars: candidates,
    };
    for body in bodies.iter_mut() {
        uses.body(body);
    }
    let splits = split(vars, uses.vars, given.classes);
    if splits.iter().all(Option::is_none) {
        return;
    }
    let mut rewrite = Rewrite {
        local,
        vars: splits,
    };
    for body in bodies.iter_mut() {
        rewrite.body(body);
    }
}

/// A variable that may hold its tuple as one variable per field.
struct Candidate {
    reads: Reads,
    /// The form that every assignment to the variable gives.
    given: Spread,
}

/// Each variable of `vars` that may hold its tuple as one variable per
/// field, which `keep` picks among those after the first `params`, with
/// no read and no assignment yet.
fn tuple_vars(
    vars: &[Var],
    params: usize,
    classes: &[UserClass],
    keep: impl Fn(&Var) -> bool,
) -> Vec<Option<Candidate>> {
    (vars.iter().enumerate())
        .map(|(i, var)| {
            let class = tuple_class(classes, var.rep)?;
            let free = !var.flagged && !var.cell && !var.ordered && i >= params;
            (free && keep(var)).then(|| Candidate {
                reads: Reads::default(),
                given: widest(classes, class),
            })
        })
        .collect()
}

/// The reads of a tuple, by the fields that they go through.
#[derive(Default)]
struct Reads {
    /// `true` when a read takes the whole tuple.
    whole: bool,
    /// The reads of each field, by its index.
    fields: Vec<(u32, Reads)>,
}

impl Reads {
    /// Adds the read that goes through the fields of `path`, from the
    /// outer tuple.
    fn add(&mut self, path: &[u32]) {
        let Some((first, rest)) = path.split_first() else {
            self.whole = true;
            return;
        };
        let at = match self.fields.iter().position(|(field, _)| field == first) {
            Some(at) => at,
            None => {
                self.fields.push((*first, Reads::default()));
                self.fields.len() - 1
            }
        };
        self.fields.get_mut(at).expect("a field").1.add(rest);
    }

    /// The reads of the field at `field`.
    fn field(&self, field: u32) -> Option<&Reads> {
        let found = self.fields.iter().find(|(other, _)| *other == field);
        found.map(|(_, reads)| reads)
    }

    /// The form of a tuple of `class` with these reads, where a field that
    /// holds a tuple spreads when each read of it reads a field of it, or
    /// when no read reads it, since no read then needs the tuple.
    fn form(&self, classes: &[UserClass], class: ClassId) -> Spread {
        let fields = &classes.get(class.index()).expect("a class").fields;
        Spread {
            class,
            fields: (fields.iter().enumerate())
                .map(|(i, rep)| {
                    let class = tuple_class(classes, *rep)?;
                    match self.field(u32::try_from(i).expect("fewer than 2^32 fields")) {
                        Some(reads) => (!reads.whole).then(|| reads.form(classes, class)),
                        None => Some(widest(classes, class)),
                    }
                })
                .collect(),
        }
    }
}

/// A variable that holds a tuple as one variable per field.
struct Split {
    form: Spread,
    /// The variable of each field, as [`Slot`] says.
    slots: Vec<Slot>,
    /// The variable of each value of the form, in the order of
    /// [`Spread::leaves`].
    vars: Vec<VarId>,
}

/// Where a field of a tuple that [`Split`] holds goes.
enum Slot {
    /// One variable, and `None` for a field of the rep `None`.
    Var(Option<VarId>),
    /// One slot for each field of the tuple of the field.
    Fields(Vec<Slot>),
}

/// Makes the variables of each field of each variable of `candidates`, by
/// the form of its reads and of its assignments. A tuple with no field of
/// a value stays.
fn split(
    vars: &mut Vec<Var>,
    candidates: Vec<Option<Candidate>>,
    classes: &[UserClass],
) -> Vec<Option<Split>> {
    let mut splits = Vec::new();
    for (i, candidate) in candidates.into_iter().enumerate() {
        let Some(Candidate { reads, given }) = candidate else {
            splits.push(None);
            continue;
        };
        let form = meet(&reads.form(classes, given.class), &given);
        let reps = form.leaves(classes);
        if reps.is_empty() {
            splits.push(None);
            continue;
        }
        let mut first = Some(VarId::new(i));
        let ids: Vec<VarId> = (reps.into_iter())
            .map(|rep| {
                if let Some(id) = first.take() {
                    vars.get_mut(id.index()).expect("a variable").rep = rep;
                    return id;
                }
                vars.push(Var {
                    rep,
                    flagged: false,
                    ordered: false,
                    cell: false,
                    hidden: true,
                });
                VarId::new(vars.len() - 1)
            })
            .collect();
        let slots = slots(classes, &form, &mut ids.iter().copied());
        splits.push(Some(Split {
            form,
            slots,
            vars: ids,
        }));
    }
    splits
}

/// The slots of a tuple of `form`, whose variables come from `ids`.
fn slots(classes: &[UserClass], form: &Spread, ids: &mut impl Iterator<Item = VarId>) -> Vec<Slot> {
    let reps = &classes.get(form.class.index()).expect("a class").fields;
    (reps.iter().zip(&form.fields))
        .map(|(rep, sub)| match sub {
            Some(sub) => Slot::Fields(slots(classes, sub, ids)),
            None if *rep == Rep::None => Slot::Var(None),
            None => Slot::Var(Some(ids.next().expect("a variable for each field"))),
        })
        .collect()
}

/// The id of the variable of `place` when it is a variable of the scope,
/// a local one when `local` is `true`, and a global one otherwise.
fn in_scope(local: bool, place: Place) -> Option<usize> {
    match (place, local) {
        (Place::Local(var), true) | (Place::Global(var), false) => Some(var.index()),
        _ => None,
    }
}

/// The variable that `expr` reads a field of, directly or through other
/// fields, when `expr` is such a read.
fn field_root(expr: &Expr) -> Option<Place> {
    let Expr::Field { object, .. } = expr else {
        return None;
    };
    match &**object {
        Expr::Load {
            place, check: None, ..
        } => Some(*place),
        object => field_root(object),
    }
}

/// Adds the fields that `expr`, a read of a field that [`field_root`]
/// finds, goes through to `path`, from the outer tuple.
fn field_path(expr: &Expr, path: &mut Vec<u32>) {
    if let Expr::Field { object, field, .. } = expr {
        field_path(object, path);
        path.push(*field);
    }
}

/// Finds the variables of the scope whose every assignment gives a new
/// tuple of their class and whose every read reads a field, with the
/// fields that each read goes through and the form of the assignments.
/// Each one that fails leaves `vars`.
struct Uses<'a> {
    local: bool,
    given: &'a Given<'a>,
    vars: Vec<Option<Candidate>>,
}

impl Uses<'_> {
    fn drop(&mut self, place: Place) {
        if let Some(var) = in_scope(self.local, place).and_then(|i| self.vars.get_mut(i)) {
            *var = None;
        }
    }
}

impl Visit for Uses<'_> {
    fn stmt(&mut self, stmt: &mut Stmt) {
        match stmt {
            Stmt::Assign { targets, value } => match targets.as_slice() {
                [place] => {
                    let var = in_scope(self.local, *place).and_then(|i| self.vars.get_mut(i));
                    if let Some(Some(candidate)) = var {
                        let given = self.given.of(value);
                        match given.filter(|given| given.class == candidate.given.class) {
                            Some(given) => candidate.given = meet(&candidate.given, &given),
                            None => self.drop(*place),
                        }
                    }
                }
                places => {
                    for place in places.iter().copied() {
                        self.drop(place);
                    }
                }
            },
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
        if let Some(place) = field_root(expr)
            && let Some(var) = in_scope(self.local, place).and_then(|i| self.vars.get_mut(i))
        {
            if let Some(candidate) = var {
                let mut path = Vec::new();
                field_path(expr, &mut path);
                candidate.reads.add(&path);
            }
            return;
        }
        match expr {
            Expr::Load { place, .. } => self.drop(*place),
            _ => expr.walk(self),
        }
    }
}

/// Changes each assignment to a variable of `vars` into a
/// [`Stmt::Spread`], and each read of a field of it into a read of the
/// variable of the field.
struct Rewrite {
    local: bool,
    vars: Vec<Option<Split>>,
}

impl Rewrite {
    /// The variables of the variable of `place`, when it holds its tuple as
    /// one variable per field.
    fn split(&self, place: Place) -> Option<&Split> {
        let i = in_scope(self.local, place)?;
        self.vars.get(i)?.as_ref()
    }

    /// The place of `var`, a variable of the scope.
    fn place(&self, var: VarId) -> Place {
        if self.local {
            Place::Local(var)
        } else {
            Place::Global(var)
        }
    }

    /// Changes `expr`, a read of a field of a tuple that [`Split`] holds,
    /// into a read of the variable of the field, and gives the slots of
    /// the tuple that `expr` reads when it is a tuple that spreads.
    fn read(&self, expr: &mut Expr) -> Option<&[Slot]> {
        let Expr::Field {
            object, field, rep, ..
        } = expr
        else {
            return match expr {
                Expr::Load { place, .. } => self.split(*place).map(|split| &split.slots[..]),
                _ => None,
            };
        };
        let slots = self.read(object)?;
        match slots.get(*field as usize).expect("a field of the tuple") {
            Slot::Fields(slots) => Some(slots),
            Slot::Var(var) => {
                *expr = match var {
                    Some(var) => Expr::Load {
                        place: self.place(*var),
                        rep: *rep,
                        check: None,
                    },
                    None => Expr::None,
                };
                None
            }
        }
    }
}

impl Visit for Rewrite {
    fn stmt(&mut self, stmt: &mut Stmt) {
        if let Stmt::Assign { targets, value } = stmt
            && let [place] = targets.as_slice()
            && let Some(split) = self.split(*place)
        {
            *stmt = Stmt::Spread {
                value: std::mem::replace(value, Expr::None),
                form: split.form.clone(),
                targets: split.vars.iter().map(|var| self.place(*var)).collect(),
            };
        }
        stmt.walk(self);
    }

    fn expr(&mut self, expr: &mut Expr) {
        if let Some(place) = field_root(expr)
            && self.split(place).is_some()
        {
            let rest = self.read(expr);
            debug_assert!(rest.is_none(), "a read of a field that spreads");
            return;
        }
        expr.walk(self);
    }
}
