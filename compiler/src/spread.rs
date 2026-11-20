//! The pass over the IR that gives a new tuple as values of the wasm. A
//! new tuple has no other reference, so the call that makes it from the
//! values gives the same program, with the same `is`, and a call that
//! only reads the fields makes no tuple.

use crate::ir::{Expr, FuncId, Program, Rep, Spread, Stmt, Visit};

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
