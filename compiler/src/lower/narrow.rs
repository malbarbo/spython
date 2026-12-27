//! The narrowing of a uniform value to the rep of a type, once a test has seen that
//! it has the type.

use ruff_python_ast as ast;

use super::Lowering;
use super::build::{generated_call, param, quiet_call, read, switch};
use crate::Error;
use crate::cpython::Class;
use crate::ir::{ClassId, Expr, FuncId, Rep, Site, Stmt};

/// What the program does with a tuple.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TupleUse {
    /// It may see the tuple, with its class.
    Seen,
    /// It reads only the items.
    Items,
}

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
        self.narrow_for(value, rep, site, TupleUse::Seen)
    }

    /// [`Self::narrow`] for a program that does `used` with the tuple. When
    /// it reads only the items, a `NamedTuple` may become a tuple of the
    /// class of `rep`.
    pub(super) fn narrow_for(&self, value: Expr, rep: Rep, site: Site, used: TupleUse) -> Expr {
        let value = match rep.class() {
            Some(target) if value.rep() == Rep::Uniform && self.is_tuple_like(target) => {
                let func = self.normalizer(target, used);
                match used {
                    TupleUse::Seen => Expr::SeenTuple {
                        value: Box::new(value),
                        class: target,
                        func,
                        site,
                    },
                    TupleUse::Items => generated_call(func, vec![value], Rep::Uniform, site),
                }
            }
            // The class `str` as a function is an adapter that holds the
            // class.
            Some(class) if value.rep() == Rep::Uniform && self.is_type_class(class) => {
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

    /// `value`, whose text the program reads, or the uniform value before
    /// the conversion of its tuple, where a `NamedTuple` keeps its class.
    /// The value may then be a tuple of any class, so each class gets its
    /// `str`. A program without a `NamedTuple` keeps the conversion.
    pub(super) fn as_seen(&self, mut value: Expr) -> Expr {
        match self.before_conversion(&mut value) {
            Some(before) => std::mem::replace(before, Expr::None),
            None => value,
        }
    }

    /// `value`, which goes on to a uniform place, as [`Self::as_seen`] gives
    /// it, after the test of an [`Expr::Expect`]: what reads the place takes
    /// the value for one of the type of the test.
    pub(super) fn goes_on(&self, mut value: Expr) -> Expr {
        if !matches!(value, Expr::Expect { .. }) {
            return self.as_seen(value);
        }
        let Some(before) = self.before_conversion(&mut value) else {
            return value;
        };
        let mut stmts = Vec::new();
        let held = self.hold(&mut stmts, std::mem::replace(before, Expr::None));
        *before = read(held);
        stmts.push(Stmt::Expr(self.items_only(value)));
        Expr::block(stmts, read(held))
    }

    /// The uniform value in `value` that an [`Expr::SeenTuple`] converts, in
    /// a program with a `NamedTuple`, whose class the conversion loses.
    fn before_conversion<'e>(&self, value: &'e mut Expr) -> Option<&'e mut Expr> {
        let Expr::SeenTuple { value, .. } = seen_tuple(value)? else {
            return None;
        };
        if !(self.all_classes()).any(|class| self.is_named_tuple_class(class)) {
            return None;
        }
        self.object_str.set(true);
        Some(value)
    }

    /// The value of `node`, whose items the program reads and which it does
    /// not see, as [`Self::items_only`] gives it.
    pub(super) fn items_expr(&self, node: &ast::Expr) -> Result<Expr, Error> {
        Ok(self.items_only(self.expr(node)?))
    }

    /// `value`, whose items the program reads and which the program does
    /// not see, so a `NamedTuple` converts as [`Self::narrow_for`] says.
    pub(super) fn items_only(&self, mut value: Expr) -> Expr {
        if let Some(tuple) = seen_tuple(&mut value)
            && let Expr::SeenTuple {
                value: before,
                class,
                site,
                ..
            } = std::mem::replace(tuple, Expr::None)
        {
            let func = self.normalizer(class, TupleUse::Items);
            *tuple = generated_call(func, vec![*before], Rep::Uniform, site);
        }
        value
    }

    /// The function that gives a uniform value back, with a tuple of a
    /// class that converts to `target` as a tuple of `target`. When the
    /// program sees the tuple, a `NamedTuple` of another type stops the
    /// program, since a new tuple would lose its class. Its code waits for a
    /// later round.
    pub(super) fn normalizer(&self, target: ClassId, used: TupleUse) -> FuncId {
        let found = self
            .classes
            .borrow()
            .normalizers
            .iter()
            .find(|(class, shown, _)| *class == target && *shown == used)
            .map(|(_, _, func)| *func);
        found.unwrap_or_else(|| {
            let func = self.reserve_quiet(vec![Rep::Uniform], Rep::Uniform);
            (self.classes.borrow_mut().normalizers).push((target, used, func));
            self.define_later(
                func,
                false,
                |this| this.class_count(),
                move |this, count| Ok(this.normalizer_body(target, used, count)),
            );
            func
        })
    }

    /// The code of [`Self::normalizer`] of `target` and `used`, for the
    /// first `count` classes of the program.
    fn normalizer_body(&self, target: ClassId, used: TupleUse, count: usize) -> Vec<Stmt> {
        let uniform = || param(0, Rep::Uniform);
        let mut arms = vec![(target, Normalize::Keep)];
        for class in (0..count).map(ClassId::new) {
            if class == target || !self.is_tuple_like(class) {
                continue;
            }
            let arm = if self.descends(class, target) {
                Normalize::Keep
            } else if used == TupleUse::Seen && self.is_named_tuple_class(class) {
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

/// The [`Expr::SeenTuple`] of `value`, a uniform value that a test of its
/// type narrows to a tuple, and `None` for another value.
fn seen_tuple(value: &mut Expr) -> Option<&mut Expr> {
    match value {
        Expr::Narrow { value, .. } | Expr::Expect { value, .. } => {
            matches!(**value, Expr::SeenTuple { .. }).then_some(value)
        }
        _ => None,
    }
}
