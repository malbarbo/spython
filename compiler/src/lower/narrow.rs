//! The narrowing of a uniform value to the rep of a type, once a test has seen that
//! it has the type.

use super::Lowering;
use super::build::{generated_call, param, quiet_call, switch};
use crate::cpython::Class;
use crate::ir::{ClassId, Expr, FuncId, Rep, Site, Stmt};

/// What a normalizer does with a tuple of a class.
enum Normalize {
    /// Returns the tuple, whose class is the target or descends from it.
    Keep,
    /// Raises the limit that a `NamedTuple` cannot become a tuple of
    /// another type.
    Refuse,
    /// Returns the tuple that the function makes from it.
    Convert(FuncId),
}

impl Lowering<'_, '_> {
    /// `value`, a uniform value, as a value of `rep`, the type that the
    /// checker narrows it to. A tuple of another class whose type the
    /// checker takes for the type of `rep` becomes a tuple of the class of
    /// `rep` first, which may stop the program at `site`.
    pub(super) fn narrow(&self, value: Expr, rep: Rep, site: Site) -> Expr {
        self.narrow_seen(value, rep, site, true)
    }

    /// [`Self::narrow`], where `seen` is `false` when the program reads
    /// only the items of the tuple, so a `NamedTuple` may become a tuple
    /// of the class of `rep`.
    pub(super) fn narrow_seen(&self, value: Expr, rep: Rep, site: Site, seen: bool) -> Expr {
        let value = match rep.class() {
            Some(target) if value.rep() == Rep::Uniform && self.is_tuple_like(target) => {
                generated_call(
                    self.normalizer(target, seen),
                    vec![value],
                    Rep::Uniform,
                    site,
                )
            }
            // The class `str` as a function is an adapter that holds the
            // class.
            Some(class) if value.rep() == Rep::Uniform && self.is_type_copy(class) => {
                Expr::Unwrap(Box::new(value))
            }
            _ => match rep {
                Rep::Func(ty) if value.rep() == Rep::Uniform => {
                    generated_call(self.func_normalizer(ty), vec![value], Rep::Uniform, site)
                }
                _ => value,
            },
        };
        Expr::Narrow {
            value: Box::new(value),
            rep,
        }
    }

    /// The class of the tuple that `value` gives, when `value` is what
    /// [`Self::narrow`] gives for a uniform value, and `None` otherwise.
    pub(super) fn seen_tuple(&self, value: &Expr) -> Option<ClassId> {
        let Expr::Narrow { value, .. } = value else {
            return None;
        };
        let Expr::Call { func, .. } = &**value else {
            return None;
        };
        (self.classes.borrow().normalizers.iter())
            .find(|(_, seen, normalizer)| *seen && normalizer == func)
            .map(|(class, ..)| *class)
    }

    /// `value`, or the uniform value before the conversion of its tuple,
    /// where a `NamedTuple` keeps its class. The value may then be a tuple
    /// of any class, so each class gets its `str`. A program without a
    /// `NamedTuple` keeps the conversion.
    pub(super) fn as_seen(&self, value: Expr) -> Expr {
        if self.seen_tuple(&value).is_none()
            || !(self.all_classes()).any(|class| self.is_named_tuple_class(class))
        {
            return value;
        }
        self.object_str.set(true);
        before_narrow(value)
    }

    /// `value`, whose items the program reads and which the program does
    /// not see, so a `NamedTuple` converts as [`Self::narrow_seen`] says.
    pub(super) fn items_only(&self, mut value: Expr) -> Expr {
        if let Some(class) = self.seen_tuple(&value)
            && let Expr::Narrow { value, .. } = &mut value
            && let Expr::Call { func, .. } = &mut **value
        {
            *func = self.normalizer(class, false);
        }
        value
    }

    /// The function that gives a uniform value back, with a tuple of a
    /// class that converts to `target` as a tuple of `target`. When `seen`
    /// is `true`, the program sees the tuple, and a `NamedTuple` of another
    /// type stops the program, since a new tuple would lose its class. Its
    /// code waits for a later round.
    pub(super) fn normalizer(&self, target: ClassId, seen: bool) -> FuncId {
        let found = self
            .classes
            .borrow()
            .normalizers
            .iter()
            .find(|(class, shown, _)| *class == target && *shown == seen)
            .map(|(_, _, func)| *func);
        found.unwrap_or_else(|| {
            let func = self.reserve_quiet(vec![Rep::Uniform], Rep::Uniform);
            (self.classes.borrow_mut().normalizers).push((target, seen, func));
            self.define_later(
                func,
                false,
                |this| this.class_count(),
                move |this, count| Ok(this.normalizer_body(target, seen, count)),
            );
            func
        })
    }

    /// The code of [`Self::normalizer`] of `target` and `seen`, for the
    /// first `count` classes of the program.
    fn normalizer_body(&self, target: ClassId, seen: bool, count: usize) -> Vec<Stmt> {
        let uniform = || param(0, Rep::Uniform);
        let mut arms = vec![(target, Normalize::Keep)];
        for class in (0..count).map(ClassId::new) {
            if class == target || !self.is_tuple_like(class) {
                continue;
            }
            let arm = if self.descends(class, target) {
                Normalize::Keep
            } else if seen && self.is_named_tuple_class(class) {
                if self.tuple_conversion(class, target).is_none() {
                    continue;
                }
                Normalize::Refuse
            } else {
                let Some(convert) = self.tuple_conversion(class, target) else {
                    continue;
                };
                Normalize::Convert(convert)
            };
            arms.push((class, arm));
        }
        let switch = switch(uniform, arms, |arm, object| match arm {
            Normalize::Keep => vec![Stmt::Return(Some(uniform()))],
            Normalize::Refuse => vec![self.raise_stmt(
                Class::Limit,
                Some(Expr::Str(
                    "the NamedTuple cannot become a tuple of another type".to_owned(),
                )),
                Site::Caller,
            )],
            Normalize::Convert(convert) => {
                let converted = quiet_call(convert, vec![object], Rep::Object(target));
                vec![Stmt::Return(Some(Expr::Widen {
                    value: Box::new(converted),
                    rep: Rep::Uniform,
                }))]
            }
        });
        vec![switch, Stmt::Return(Some(uniform()))]
    }
}

/// The uniform value that `value`, a [`Expr::Narrow`] of the call of a
/// normalizer, narrows.
fn before_narrow(value: Expr) -> Expr {
    if let Expr::Narrow { value, .. } = value
        && let Expr::Call { mut args, .. } = *value
    {
        return args.swap_remove(0);
    }
    unreachable!("a tuple that a narrow gives")
}
