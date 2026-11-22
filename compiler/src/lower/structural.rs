//! The structural types of `typing`, as `Iterable[T]`, whose values keep
//! their own objects in the uniform rep. A call on such a value is the
//! call of a function that the compiler writes once it knows every class
//! that the program makes. The function has an arm for each class whose
//! objects the type takes, and the arm converts the result to the rep of
//! the function.

use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange};
use ty_module_resolver::KnownModule;
use ty_python_semantic::types::lowering::{ClassId as CheckerClass, Shape, expr_shape};

use super::call::is_module;
use super::class::{generated_call, if_exact, param};
use super::{Lowering, unsupported};
use crate::Error;
use crate::ir::{ClassId, Expr, FuncId, Rep, Site, Stmt};

/// A function that calls a method on a uniform value of a structural type,
/// which [`Lowering::define_structural`] writes.
pub(super) struct Structural {
    method: Method,
    /// The node of the first call, where a refusal of the code points.
    node: TextRange,
    ret: Rep,
    func: FuncId,
    /// The number of classes that the program made when the code of the
    /// function was written, and `None` before.
    with: Option<usize>,
}

/// The method of a [`Structural`].
#[derive(Clone, Copy, PartialEq, Eq)]
enum Method {
    /// `iter`, which gives an iterator of the rep of the function.
    Iter,
}

impl Lowering<'_, '_> {
    /// Returns `true` if `class` is a structural type of `typing` that the
    /// compiler takes, `Iterable`, `false` otherwise.
    pub(super) fn is_structural(&self, class: &CheckerClass) -> bool {
        is_module(self.model().db(), class.file, KnownModule::Typing) && class.name == "Iterable"
    }

    /// The copy of `Iter[T]` of the prelude for `node`, an `Iterable[T]`,
    /// and `None` for a value of another type.
    pub(super) fn structural_iterator(&self, node: &ast::Expr) -> Option<ClassId> {
        let Shape::Instance(class, args) = expr_shape(self.model(), node)? else {
            return None;
        };
        let ([item], true) = (&*args, self.is_structural(&class)) else {
            return None;
        };
        let item = self.type_arg(item.clone())?;
        Some(self.prelude_class_named("iterators", "Iter", vec![item]))
    }

    /// The iterator of `iter`, a copy of `Iter[T]`, that `iter` gives for
    /// `value`, a uniform value of an `Iterable[T]`.
    pub(super) fn structural_iter(
        &self,
        node: &ast::Expr,
        value: Expr,
        iter: ClassId,
        site: Site,
    ) -> Expr {
        let rep = Rep::Object(iter);
        let func = self.structural_func(node, Method::Iter, rep);
        generated_call(func, vec![value], rep, site)
    }

    /// The function of `method` with a result of `ret`, which the lowering
    /// declares at the first call, the one of `node`.
    fn structural_func(&self, node: &ast::Expr, method: Method, ret: Rep) -> FuncId {
        let known = self
            .structurals
            .borrow()
            .iter()
            .find(|call| call.method == method && call.ret == ret)
            .map(|call| call.func);
        known.unwrap_or_else(|| {
            let func = self.reserve(vec![Rep::Uniform], ret);
            self.structurals.borrow_mut().push(Structural {
                method,
                node: node.range(),
                ret,
                func,
                with: None,
            });
            func
        })
    }

    /// Writes the code of each function of [`Self::structural_func`] that
    /// does not know every class that the program makes. Returns `true` if
    /// it writes a function, `false` otherwise.
    pub(super) fn define_structural(&self) -> Result<bool, Error> {
        let mut defined = false;
        let mut i = 0;
        loop {
            let made = self.classes.borrow().instantiated.len();
            let Some((method, node, ret, func, with)) = (self.structurals.borrow().get(i))
                .map(|call| (call.method, call.node, call.ret, call.func, call.with))
            else {
                break;
            };
            if with != Some(made) {
                // An arm may make a class, as an adapter of an iterator, and
                // the function gets the arm of the class in the next round.
                if let Some(call) = self.structurals.borrow_mut().get_mut(i) {
                    call.with = Some(made);
                }
                let body = self.structural_body(method, node, ret)?;
                self.define(func, false, body);
                defined = true;
            }
            i += 1;
        }
        Ok(defined)
    }

    /// The code of the function of `method` with a result of `ret`, with an
    /// arm for a `str` and for each class that the program makes whose
    /// objects give a value of `ret`. The checker passes an object whose
    /// items the compiler does not convert, as a tuple that may be a
    /// `NamedTuple` or a function, and the code is unsupported at `node`
    /// when such a class has no arm.
    fn structural_body(
        &self,
        method: Method,
        node: TextRange,
        ret: Rep,
    ) -> Result<Vec<Stmt>, Error> {
        let value = || param(0, Rep::Uniform);
        let mut body = Vec::new();
        let text = self.as_rep(value(), Rep::Str);
        if let Some(arm) = self.structural_arm(method, text, ret) {
            body.push(Stmt::If {
                cond: Expr::IsInstance {
                    value: Box::new(value()),
                    rep: Some(Rep::Str),
                    check: None,
                },
                then: vec![Stmt::Return(Some(arm))],
                else_: Vec::new(),
            });
        }
        let made: Vec<ClassId> = {
            let classes = self.classes.borrow();
            self.all_classes()
                .filter(|class| classes.instantiated.contains(class))
                .collect()
        };
        for class in made {
            let object = Expr::AsExact {
                value: Box::new(value()),
                class,
            };
            match self.structural_arm(method, object, ret) {
                Some(arm) => body.push(if_exact(value, class, |_| vec![Stmt::Return(Some(arm))])),
                None if self.may_reach(class, ret) => {
                    return Err(unsupported(&node, "an iterable whose items do not convert"));
                }
                None => {}
            }
        }
        body.push(Stmt::Unreachable);
        Ok(body)
    }

    /// The call of `method` on `object`, a `str` or an object of a class,
    /// as a value of `ret`, and `None` when the objects of the class do not
    /// give one.
    fn structural_arm(&self, method: Method, object: Expr, ret: Rep) -> Option<Expr> {
        match method {
            Method::Iter => {
                let it = self.iter_arm(object, ret)?;
                self.coerce(it, ret)
            }
        }
    }

    /// The iterator that `iter` gives for `object`, a `str` or an object of
    /// a class, and `None` for an object of a class that is no iterable. A
    /// tuple of a fixed length goes as a tuple of the copy of `Tuple` that
    /// the iterator of `ret` needs.
    fn iter_arm(&self, object: Expr, ret: Rep) -> Option<Expr> {
        if object.rep() == Rep::Str {
            let class = self.prelude_class_named("iterators", "StrIter", Vec::new());
            return Some(self.new_copy(class, vec![object], Site::NONE));
        }
        let class = object.rep().class()?;
        if self.is_iterator(class) {
            return Some(object);
        }
        if self.is_tuple(class) {
            let item = self.copy_args(ret.class()?)?.remove(0);
            let copy = self.prelude_class_named("tuple", "Tuple", vec![item]);
            let tuple = self.items_as(object, copy)?;
            let iter = self.own_iter(copy)?;
            return Some(self.call_own(iter, tuple, Site::NONE));
        }
        let iter = self.own_iter(class)?;
        Some(self.call_own(iter, object, Site::NONE))
    }

    /// Returns `true` if the checker may take an object of `class` as a
    /// value of the iterable whose iterator has the rep `ret`, `false`
    /// otherwise.
    fn may_reach(&self, class: ClassId, ret: Rep) -> bool {
        let Some(item) = ret.class().and_then(|iter| self.copy_args(iter)?.pop()) else {
            return false;
        };
        let item = item.rep;
        let items = match self.is_tuple(class) {
            true => self.field_reps(class),
            false => match self.iterator_item(Rep::Object(class)) {
                Some(from) => vec![from],
                None => return false,
            },
        };
        items.into_iter().all(|from| self.may_widen(item, from))
    }

    /// Returns `true` if the checker may take a value of `from` as a value
    /// of `to`, `false` otherwise. A variable of `to` may not hold the value,
    /// as a tuple that may be a `NamedTuple` in a tuple of another class,
    /// or a function in a function of another type.
    fn may_widen(&self, to: Rep, from: Rep) -> bool {
        if self.holds(to, from) || matches!((to, from), (Rep::Func(_), Rep::Func(_))) {
            return true;
        }
        let (Some(to), Some(from)) = (to.class(), from.class()) else {
            return false;
        };
        if self.is_tuple_like(to) && self.is_tuple_like(from) {
            let items = |class| match self.is_tuple(class) {
                true => self.field_reps(class),
                false => vec![self.copy_item(class)],
            };
            let (to_items, from_items) = (items(to), items(from));
            if self.is_tuple(to) && self.is_tuple(from) {
                return to_items.len() == from_items.len()
                    && (to_items.iter().zip(&from_items))
                        .all(|(to, from)| self.may_widen(*to, *from));
            }
            return from_items
                .iter()
                .all(|from| to_items.iter().all(|to| self.may_widen(*to, *from)));
        }
        if self.is_iterator(from) && self.is_copy(to, "iterators", "Iter") {
            let item = self.copy_args(to).map(|mut args| args.remove(0).rep);
            let from = self.iterator_item(Rep::Object(from));
            return item
                .zip(from)
                .is_some_and(|(to, from)| self.may_widen(to, from));
        }
        false
    }
}
