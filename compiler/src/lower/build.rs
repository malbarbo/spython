//! The functions that build a node of the IR and ask nothing of the lowering.

use std::convert::Infallible;

use super::Held;
use crate::ir::{ClassId, Expr, FieldId, FuncId, Place, Rep, Site, Stmt, VarId};

/// The object in the first parameter of a function of the compiler for an
/// object of `class`.
pub(super) fn own(class: ClassId) -> Expr {
    param(0, Rep::Object(class))
}

/// `object`, an object of a class, as a value of `rep`, an object of the
/// class or of a class that it descends from.
pub(super) fn widen(object: Expr, rep: Rep) -> Expr {
    if object.rep() == rep {
        return object;
    }
    Expr::Widen {
        value: Box::new(object),
        rep,
    }
}

/// The value of the global `var`, of `rep`.
pub(super) fn load_global(var: VarId, rep: Rep) -> Expr {
    Expr::Load {
        place: Place::Global(var),
        rep,
        check: None,
    }
}

/// The parameter at `i` of a function of the compiler, a value of `rep`.
pub(super) fn param(i: usize, rep: Rep) -> Expr {
    Expr::Load {
        place: Place::Local(VarId::new(i)),
        rep,
        check: None,
    }
}

/// The call of `func`, a function of the compiler, with `args`, which
/// gives a value of `rep` and raises at `site`.
pub(super) fn generated_call(func: FuncId, args: Vec<Expr>, rep: Rep, site: Site) -> Expr {
    Expr::Call {
        func,
        args,
        order: None,
        rep,
        site,
        check: None,
    }
}

/// The [`Stmt::Switch`] of one arm that runs `then` when the class of
/// `value()` is exactly `class`. `then` takes the value as an object of
/// `class`.
pub(super) fn if_exact(
    value: impl Fn() -> Expr,
    class: ClassId,
    then: impl FnOnce(Expr) -> Vec<Stmt>,
) -> Stmt {
    switch(value, [(class, then)], |then, object| then(object))
}

/// The [`Stmt::Switch`] on `value()` with an arm for each class of
/// `arms`. `arm` makes the code of an arm from what `arms` holds beside the
/// class and the value as an object of the class.
pub(super) fn switch<T>(
    value: impl Fn() -> Expr,
    arms: impl IntoIterator<Item = (ClassId, T)>,
    mut arm: impl FnMut(T, Expr) -> Vec<Stmt>,
) -> Stmt {
    let Ok(stmt) = try_switch(value, arms, |item, object| {
        Ok::<_, Infallible>(arm(item, object))
    });
    stmt
}

/// The statement that runs `then` when the field at `field` of `object`,
/// an object of `class`, has a value, and `else_` otherwise.
pub(super) fn if_has_value(
    object: Expr,
    (class, field): (ClassId, FieldId),
    then: Vec<Stmt>,
    else_: Vec<Stmt>,
) -> Stmt {
    Stmt::If {
        cond: Expr::HasValue {
            object: Box::new(object),
            class,
            field,
        },
        then,
        else_,
    }
}

/// [`switch`] with an `arm` that may fail.
pub(super) fn try_switch<T, E>(
    value: impl Fn() -> Expr,
    arms: impl IntoIterator<Item = (ClassId, T)>,
    arm: impl FnMut(T, Expr) -> Result<Vec<Stmt>, E>,
) -> Result<Stmt, E> {
    switch_with(value, arms, false, arm)
}

/// [`try_switch`], where the arms take every object when `complete` holds.
pub(super) fn switch_with<T, E>(
    value: impl Fn() -> Expr,
    arms: impl IntoIterator<Item = (ClassId, T)>,
    complete: bool,
    mut arm: impl FnMut(T, Expr) -> Result<Vec<Stmt>, E>,
) -> Result<Stmt, E> {
    let arms = (arms.into_iter())
        .map(|(class, item)| {
            let object = Expr::AsExact {
                value: Box::new(value()),
                class,
            };
            Ok((class, arm(item, object)?))
        })
        .collect::<Result<_, E>>()?;
    Ok(Stmt::Switch {
        value: value(),
        arms,
        complete,
    })
}

/// The statement that returns `then` when `value` is a value of `rep`.
pub(super) fn when(value: Expr, rep: Rep, then: Expr) -> Stmt {
    if_rep(value, rep, vec![Stmt::Return(Some(then))])
}

/// The statement that gives the first parameter, a uniform value, the
/// function that it calls when it is an adapter.
pub(super) fn unwrap_first() -> Stmt {
    Stmt::Assign {
        targets: vec![Place::Local(VarId::new(0))],
        value: Expr::Unwrap(Box::new(param(0, Rep::Uniform))),
    }
}

/// The statement that returns `then` when the first parameter, a uniform
/// value, is `object`.
pub(super) fn when_is(object: Expr, then: Expr) -> Stmt {
    Stmt::If {
        cond: Expr::Is(Box::new(param(0, Rep::Uniform)), Box::new(object)),
        then: vec![Stmt::Return(Some(then))],
        else_: Vec::new(),
    }
}

/// The statement that runs `then` when `value`, a uniform value, is a value
/// of `rep`.
pub(super) fn if_rep(value: Expr, rep: Rep, then: Vec<Stmt>) -> Stmt {
    Stmt::If {
        cond: Expr::IsInstance {
            value: Box::new(value),
            rep: Some(rep),
            check: None,
        },
        then,
        else_: Vec::new(),
    }
}

/// The body of a function of `ret` that gives `value`. A function of
/// `None` runs `value` and gives `None`.
pub(super) fn return_body(value: Expr, ret: Rep) -> Vec<Stmt> {
    match ret {
        Rep::None => vec![Stmt::Expr(value), Stmt::Return(None)],
        _ => vec![Stmt::Return(Some(value))],
    }
}

/// The call of `func`, a function that never raises, with `args`.
pub(super) fn quiet_call(func: FuncId, args: Vec<Expr>, rep: Rep) -> Expr {
    generated_call(func, args, rep, Site::Never)
}

/// The read of a variable that [`Lowering::hold`] gives.
pub(super) fn read((place, rep): (Place, Rep)) -> Expr {
    Expr::Load {
        place,
        rep,
        check: None,
    }
}

/// The value of `held`.
pub(super) fn read_held(held: Held) -> Expr {
    held.map_or(Expr::None, read)
}

/// `value`, what `narrow` gives, with `text` as the limit at `site` when the
/// value has another type.
pub(super) fn or_limit(value: Expr, text: String, site: Site) -> Expr {
    match value {
        Expr::Narrow { value, rep } => Expr::Expect {
            value,
            rep,
            text,
            site,
        },
        value => value,
    }
}
