//! The read, the assignment and the deletion of `x[i]` and of a slice.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;

use super::build::read;
use super::number::{Small, before_integer};
use super::prelude_class::PreludeClass;
use super::shapes::{ClassId as CheckerClass, expr_shape};
use super::structural::{Kind, Method, Structure};
use super::{Lowering, unsupported};
use crate::Error;
use crate::ir::{Expr, Place, Rep, Stmt};

impl<'a> Lowering<'a, '_> {
    /// The call of `method`, a method of the class of `protocol` that takes
    /// the index of `sub`, which gives a value of `ret`. The object is the
    /// last of `leading`, after the value that an assignment stores. `arm`
    /// lowers `sub` for that value and the object of one class.
    pub(super) fn item_op(
        &self,
        sub: &ast::ExprSubscript,
        (protocol, method): (&CheckerClass, &'static str),
        leading: Vec<Expr>,
        ret: Rep,
        arm: impl Fn(&Self, &ast::ExprSubscript, Option<Expr>, Expr) -> Result<Expr, Error> + 'a,
    ) -> Result<Expr, Error> {
        let at = leading.len() - 1;
        let (args, held) = self.protocol_operands(leading, &index_nodes(sub))?;
        let (owned, class) = (sub.clone(), protocol.clone());
        self.protocol_op(
            sub,
            (protocol, method),
            (args, at, ret),
            move |this, mut ops| {
                ops.truncate(at + 1);
                let object = ops.pop().expect("the object of the subscript");
                let operands = (vec![&*owned.slice], &*held);
                this.in_arm(&owned, (&class, method), operands, object, |object| {
                    arm(this, &owned, ops.pop(), object)
                })
            },
        )
    }

    /// The slice `sub` of `value`, an object of a copy of a class of the
    /// prelude, which the function `slice_of` or `slice_step` of the module
    /// of the class gives, as for a `list`, a `tuple` or a `range`.
    pub(super) fn copy_slice(
        &self,
        sub: &ast::ExprSubscript,
        value: Expr,
        slice: &ast::ExprSlice,
    ) -> Result<Expr, Error> {
        let class = value.rep().class().expect("a copy");
        let unit = self.prelude_unit_of(self.prelude_file(class).expect("a copy"));
        let name = match slice.step {
            Some(_) => "slice_step",
            None => "slice_of",
        };
        let Some(module) = unit.prelude().filter(|_| unit.defs.contains_key(name)) else {
            return Err(self.unsupported_type(&*sub.value, "a subscript of this type"));
        };
        let bounds = match self.is_prelude_class(class, PreludeClass::Range) {
            true => self.slice_bounds(slice, "range")?,
            false => self.slice_bounds(slice, "slices")?,
        };
        let args = std::iter::once(value).chain(bounds).collect();
        self.prelude_call_at(sub, (module, name), args, self.site(sub.range()))
    }

    /// `sub`, the subscript `expr` of `value`, a uniform value of the
    /// `Sequence` of `structure`. A slice gives a value of the class of
    /// `value`.
    fn sequence_subscript(
        &self,
        expr: &ast::Expr,
        sub: &ast::ExprSubscript,
        value: Expr,
        structure: Structure,
    ) -> Result<Expr, Error> {
        let site = self.site(sub.range());
        if let ast::Expr::Slice(slice) = &*sub.slice {
            let mut bounds = self.slice_bounds(slice, "range")?;
            bounds.resize_with(3, || Expr::None);
            let bounds = bounds
                .into_iter()
                .map(|bound| self.uniform(bound))
                .collect();
            let call = (value, bounds);
            let ret = (Rep::Uniform, None);
            let structure = (&*sub.value, structure);
            return Ok(self.structural_method(structure, Method::Slice, call, ret, site));
        }
        let index = self.integer_value(self.expr(&sub.slice)?, &*sub.slice)?;
        let call = (value, vec![index]);
        let ret = (structure.item.rep, None);
        let structure = (&*sub.value, structure);
        let item = self.structural_method(structure, Method::Item, call, ret, site);
        self.narrowed_place(expr, item, "the item", sub.range())
    }

    /// The bounds of `slice`, each an `int` of any size, with the step when
    /// the slice has one. A bound that the slice leaves out, or that is
    /// `None`, goes to the prelude as `None`, and one that may be `None`
    /// goes as it is. The function `step_of` of
    /// `module` tests the step.
    fn slice_bounds(&self, slice: &ast::ExprSlice, module: &str) -> Result<Vec<Expr>, Error> {
        let int_of = |value: Expr, part: &ast::Expr| {
            if self.is_optional_bound(&value, part) {
                return Ok(value);
            }
            (self.integer_value(value, part)).map(|int| self.uniform(before_integer(int)))
        };
        let parts = match &slice.step {
            Some(_) => vec![&slice.lower, &slice.upper, &slice.step],
            None => vec![&slice.lower, &slice.upper],
        };
        let parts: Vec<Option<&ast::Expr>> = (parts.into_iter())
            .map(|part| part.as_deref().filter(|part| !part.is_none_literal_expr()))
            .collect();
        if slice.step.is_none() || !parts.iter().flatten().any(|part| self.has_index(part)) {
            return (parts.into_iter())
                .map(|part| part.map_or(Ok(Expr::None), |part| int_of(self.expr(part)?, part)))
                .collect();
        }
        // `PySlice_Unpack` takes the `int` of the step, and tests it, before
        // the ones of the bounds. The parts run in order, and the code
        // before the first bound gives each its `int`.
        let mut stmts = Vec::new();
        let mut held = Vec::new();
        for part in &parts {
            held.push(match part {
                Some(part) => Some((*part, self.hold(&mut stmts, self.expr(part)?))),
                None => None,
            });
        }
        let mut ints: Vec<Expr> = parts.iter().map(|_| Expr::None).collect();
        for i in [2, 0, 1] {
            if let Some((part, held)) = held.get(i).copied().flatten() {
                let mut int = int_of(read(held), part)?;
                if i == 2 {
                    let site = self.conversion_site(part);
                    int = self.prelude_call_at(part, (module, "step_of"), vec![int], site)?;
                }
                *ints.get_mut(i).expect("a part") = read(self.hold(&mut stmts, int));
            }
        }
        let first = ints.first_mut().expect("a lower bound");
        *first = Expr::Block {
            stmts,
            value: Box::new(std::mem::replace(first, Expr::None)),
        };
        Ok(ints)
    }

    /// Returns `true` if `value`, the bound `node` of a slice, is an `int`
    /// or `None`, `false` otherwise.
    fn is_optional_bound(&self, value: &Expr, node: &ast::Expr) -> bool {
        value.rep() == Rep::Uniform && self.is_int_or_none(node)
    }

    /// Returns `true` if the checker gives `node` a union of `int` and
    /// `None`, `false` otherwise.
    fn is_int_or_none(&self, node: &ast::Expr) -> bool {
        !self.is_int_only(node) && self.is_optional_int(node)
    }

    /// `expr`, the subscript `sub` of `value`, the lowered `sub.value`.
    pub(super) fn subscript(
        &self,
        expr: &ast::Expr,
        sub: &ast::ExprSubscript,
        value: Expr,
    ) -> Result<Expr, Error> {
        if let Some(class) = self.fixed_tuple(value.rep()) {
            return self.tuple_item(sub, value, class);
        }
        if let Some(class) = value.rep().class()
            && self.prelude_file(class).is_some()
            && let ast::Expr::Slice(slice) = &*sub.slice
        {
            let sliced = self.copy_slice(sub, value, slice)?;
            // The checker may know the length of a slice of a tuple.
            let rep = (self.any_tuple_or_none(sliced.rep()))
                .and_then(|_| self.rep_of(expr_shape(self.model(), expr)))
                .filter(|rep| self.fixed_tuple(*rep).is_some());
            return match rep {
                Some(rep) => (self.coerce(sliced, rep))
                    .ok_or_else(|| self.unsupported_type(expr, "a slice of this type")),
                None => Ok(sliced),
            };
        }
        if self.any_tuple_or_none(value.rep()).is_some() {
            let index = self.expr(&sub.slice)?;
            return self.special_getitem(sub, value, index);
        }
        if value.rep().class().is_some() {
            let is_range = (value.rep().class())
                .is_some_and(|class| self.is_prelude_class(class, PreludeClass::Range));
            let index = self.expr(&sub.slice)?;
            let index = match is_range {
                true => self.integer_value(index, &*sub.slice)?,
                false => index,
            };
            let item = self.special_getitem(sub, value, index)?;
            return self.narrowed_place(expr, item, "the item", sub.range());
        }
        let structure = match value.rep() {
            Rep::Uniform => self.structure(&sub.value),
            _ => None,
        };
        match structure {
            Some(structure) if structure.kind == Kind::Sequence => {
                return self.sequence_subscript(expr, sub, value, structure);
            }
            Some(structure) if structure.kind == Kind::Mapping => {
                let ret = self
                    .value_rep(expr_shape(self.model(), expr))
                    .ok_or_else(|| self.unsupported_type(expr, "a subscript of this type"))?;
                let call = (value, vec![self.expr(&sub.slice)?]);
                let site = self.site(sub.range());
                let structure = (&*sub.value, structure);
                let ret = (ret, None);
                return Ok(self.structural_method(structure, Method::Item, call, ret, site));
            }
            _ => {}
        }
        if value.rep() == Rep::StrOrNone {
            return self.optional_subscript(expr, sub, value);
        }
        if value.rep() != Rep::Str {
            return Err(self.unsupported_type(&*sub.value, "a subscript of this type"));
        }
        if let ast::Expr::Slice(slice) = &*sub.slice {
            let optional = [&slice.lower, &slice.upper]
                .into_iter()
                .filter_map(|bound| bound.as_deref())
                .any(|bound| !bound.is_none_literal_expr() && self.is_int_or_none(bound));
            let name = match slice.step {
                Some(_) => Some("slice_step"),
                None => optional.then_some("slice_of"),
            };
            if let Some(name) = name {
                let bounds = self.slice_bounds(slice, "slices")?;
                let args = std::iter::once(value).chain(bounds).collect();
                return self.prelude_call(sub, ("str", name), args);
            }
            // `None` stands for a bound that the slice leaves out.
            let bound = |bound: &Option<Box<ast::Expr>>| match bound.as_deref() {
                None | Some(ast::Expr::NoneLiteral(_)) => Ok(None),
                Some(bound) => {
                    let value = self.small_value(self.expr(bound)?, bound, Small::Bound)?;
                    Ok(Some(Box::new(value)))
                }
            };
            return Ok(Expr::Slice {
                value: Box::new(value),
                start: bound(&slice.lower)?,
                stop: bound(&slice.upper)?,
                site: self.site(sub.range()),
            });
        }
        let index = self.small_value(self.expr(&sub.slice)?, &*sub.slice, Small::Index)?;
        Ok(Expr::Index {
            value: Box::new(value),
            index: Box::new(index),
            site: self.site(sub.range()),
        })
    }

    /// [`Self::subscript`] of `value`, a `str` or `None`. The nodes of the
    /// index run before the test of the `None`, and the `__index__` of an
    /// object after it, as in CPython.
    fn optional_subscript(
        &self,
        expr: &ast::Expr,
        sub: &ast::ExprSubscript,
        value: Expr,
    ) -> Result<Expr, Error> {
        let mut stmts = Vec::new();
        let value = self.hold(&mut stmts, value);
        let nodes = index_nodes(sub).into_iter();
        let nodes = nodes.filter(|node| !self.is_fixed(node));
        let held = self.hold_nodes(&mut stmts, nodes)?;
        let text = Expr::Str("'NoneType' object is not subscriptable".to_owned());
        let value = self.str_or_type_error(&mut stmts, value, text, self.site(sub.range()));
        let value = self.substituting(expr, &held, || self.subscript(expr, sub, value))?;
        Ok(Expr::block(stmts, value))
    }

    /// The `del` of `target`, an item of an object with `__delitem__` or a
    /// slice of a list. The object runs before the index, as in CPython.
    /// The compiler has no object of `slice` to give the method.
    pub(super) fn delete_item(&self, target: &ast::ExprSubscript) -> Result<Stmt, Error> {
        self.converting(target, || {
            let object = self.expr(&target.value)?;
            if let Some(protocol) = self.protocol_value(&object, &target.value) {
                let method = (&protocol, "__delitem__");
                let call = self.item_op(
                    target,
                    method,
                    vec![object],
                    Rep::None,
                    |this, target, _, object| {
                        let stmt = this.delete_item_lowered(object, target)?;
                        Ok(Expr::block(vec![stmt], Expr::None))
                    },
                )?;
                return Ok(Stmt::Expr(call));
            }
            self.delete_item_lowered(object, target)
        })
    }

    /// The `del` of `target`, an item of `object`, the lowered value of the
    /// target.
    fn delete_item_lowered(
        &self,
        object: Expr,
        target: &ast::ExprSubscript,
    ) -> Result<Stmt, Error> {
        if let ast::Expr::Slice(slice) = &*target.slice {
            if self.list_only(object.rep()).is_none() {
                return Err(unsupported(target, "a del of this target"));
            }
            let name = match slice.step {
                Some(_) => "del_slice_step",
                None => "del_slice",
            };
            let args = std::iter::once(object)
                .chain(self.slice_bounds(slice, "slices")?)
                .collect();
            return self
                .prelude_call(target, ("list", name), args)
                .map(Stmt::Expr);
        }
        let deletes =
            (object.rep().class()).is_some_and(|class| self.method(class, "__delitem__").is_some());
        if !deletes {
            return Err(unsupported(target, "a del of this target"));
        }
        let index = self.expr(&target.slice)?;
        self.special_delitem(target, object, index).map(Stmt::Expr)
    }

    /// Returns `true` if the method `name` of `object`, an object of a class
    /// of the prelude, takes its first argument as an `int` of 31 bits,
    /// `false` otherwise.
    pub(super) fn takes_small(&self, object: Rep, name: &str) -> bool {
        (object.class())
            .filter(|class| self.prelude_file(*class).is_some())
            .and_then(|class| self.method(class, name))
            .is_some_and(|method| {
                self.funcs.borrow().get(method.func()).params.get(1) == Some(&Rep::Int)
            })
    }

    /// `index`, the value of `node`, as the argument of the method `name` of
    /// `container`, which takes the index of an item.
    fn item_index(
        &self,
        (container, name): (Rep, &str),
        index: Expr,
        node: &ast::Expr,
    ) -> Result<Expr, Error> {
        if self.takes_small(container, name) {
            return self.small_value(index, node, Small::Index);
        }
        Ok(index)
    }

    /// The assignment of `value` to `target`, an item or a slice. The value
    /// runs first, then the container and then the index, as in CPython.
    pub(super) fn assign_item(
        &self,
        target: &ast::ExprSubscript,
        value: Expr,
    ) -> Result<Stmt, Error> {
        self.converting(target, || {
            let container = self.expr(&target.value)?;
            if let Some(protocol) = self.protocol_value(&container, &target.value) {
                let class = protocol.clone();
                let method = (&protocol, "__setitem__");
                let leading = vec![value, container];
                let call = self.item_op(target, method, leading, Rep::None, {
                    move |this, target, value, container| {
                        let value = (value
                            .and_then(|v| this.item_in_arm(&class, container.rep(), v)))
                        .ok_or_else(|| {
                            this.unsupported_type(target, "an assignment of this type")
                        })?;
                        let stmt = this.assign_item_lowered(container, target, value)?;
                        Ok(Expr::block(vec![stmt], Expr::None))
                    }
                })?;
                return Ok(Stmt::Expr(call));
            }
            self.assign_item_lowered(container, target, value)
        })
    }

    /// The assignment of `value` to `target`, an item or a slice of
    /// `container`, the lowered value of the target.
    fn assign_item_lowered(
        &self,
        container: Expr,
        target: &ast::ExprSubscript,
        value: Expr,
    ) -> Result<Stmt, Error> {
        if let ast::Expr::Slice(slice) = &*target.slice
            && self.list_only(container.rep()).is_some()
        {
            return self.assign_slice(target, slice, container, value);
        }
        if container.rep().class().is_some() {
            let index = self.expr(&target.slice)?;
            let call = self.special_setitem(target, value, container, index)?;
            return Ok(Stmt::Expr(call));
        }
        match container.rep() {
            // A builder of the prelude is a `str` that its code writes one
            // code point at a time.
            Rep::Str if self.in_prelude() => Ok(Stmt::StrSet {
                builder: container,
                index: self.expr(&target.slice)?,
                value,
            }),
            _ => Err(self.unsupported_type_of(
                target,
                "an assignment to an item of this type",
                &*target.value,
            )),
        }
    }

    /// `container[slice] = items` of `target`, where `container` is a
    /// list, which puts the items of `items`, a list of the same type, in
    /// place of the items of the slice. The items run first, then the
    /// list and then the bounds, as in CPython.
    fn assign_slice(
        &self,
        target: &ast::ExprSubscript,
        slice: &ast::ExprSlice,
        container: Expr,
        items: Expr,
    ) -> Result<Stmt, Error> {
        if items.rep() != container.rep() {
            return Err(self.unsupported_type_of(
                target,
                "an assignment to a slice of a value of this type",
                &*target.value,
            ));
        }
        let name = match slice.step {
            Some(_) => "set_slice_step",
            None => "set_slice",
        };
        let args = [items, container]
            .into_iter()
            .chain(self.slice_bounds(slice, "slices")?)
            .collect();
        self.prelude_call(target, ("list", name), args)
            .map(Stmt::Expr)
    }

    /// `a`, an operator with assignment on the item `target`, as
    /// `xs[i] += 1`. The container and the index run once, and then come
    /// `__getitem__`, the value on the right, the operator and
    /// `__setitem__`, as in CPython. An index of a class with `__index__`
    /// gives its `int` to each of the two methods.
    pub(super) fn augmented_item(
        &self,
        a: &ast::StmtAugAssign,
        target: &ast::ExprSubscript,
    ) -> Result<Stmt, Error> {
        self.converting(target, || {
            let container = self.expr(&target.value)?;
            if container.rep().class().is_none() {
                return Err(self.unsupported_type_of(
                    target,
                    "an assignment to an item of this type",
                    &*target.value,
                ));
            }
            if let ast::Expr::Slice(slice) = &*target.slice {
                return self.augmented_slice(a, target, slice, container);
            }
            let index = self.expr(&target.slice)?;
            let mut stmts = Vec::new();
            let container = self.hold(&mut stmts, container);
            let index = self.hold(&mut stmts, index);
            let item = self.special_getitem(target, read(container), read(index))?;
            let left = self.narrowed_place(&*a.target, item, "the item", target.range())?;
            let right = self.expr(&a.value)?;
            let value = self.augmented(a, a.op, (left, &a.target), (right, &a.value))?;
            let set = self.special_setitem(target, value, read(container), read(index))?;
            Ok(Stmt::Expr(Expr::Block {
                stmts,
                value: Box::new(set),
            }))
        })
    }

    /// `a`, an operator with assignment on the slice `slice` of
    /// `container`, as `xs[1:] += ys`. The list and the bounds run once,
    /// and then come the slice, the value on the right, the operator on the
    /// slice and the assignment to the slice, as in CPython.
    fn augmented_slice(
        &self,
        a: &ast::StmtAugAssign,
        target: &ast::ExprSubscript,
        slice: &ast::ExprSlice,
        container: Expr,
    ) -> Result<Stmt, Error> {
        if self.list_only(container.rep()).is_none() {
            return Err(self.unsupported_type_of(
                target,
                "an operator with assignment on a slice of this type",
                &*target.value,
            ));
        }
        // CPython gives the `int` of a bound of a class with `__index__`
        // to the slice and again to the assignment.
        let bounds = [&slice.lower, &slice.upper, &slice.step];
        if let Some(bound) = (bounds.into_iter().flatten()).find(|bound| self.has_index(bound)) {
            return Err(self.unsupported_type(
                &**bound,
                "an operator with assignment on a slice with a bound of this type",
            ));
        }
        let mut stmts = Vec::new();
        let container = self.hold(&mut stmts, container);
        // A bound of `None` stays a constant, which no variable holds.
        let bounds: Vec<Option<(Place, Rep)>> = self
            .slice_bounds(slice, "slices")?
            .into_iter()
            .map(|bound| match bound {
                Expr::None => None,
                bound => Some(self.hold(&mut stmts, bound)),
            })
            .collect();
        let bounds = || bounds.iter().map(|bound| bound.map_or(Expr::None, read));
        let (get, set) = match slice.step {
            Some(_) => ("slice_step", "set_slice_step"),
            None => ("slice_of", "set_slice"),
        };
        let args = std::iter::once(read(container)).chain(bounds());
        let left = self.prelude_call(target, ("list", get), args.collect())?;
        let right = self.expr(&a.value)?;
        let value = self.augmented(a, a.op, (left, &a.target), (right, &a.value))?;
        if value.rep() != container.1 {
            return Err(self.unsupported_type_of(
                a,
                "an operator with assignment on a slice of this type",
                &*target.value,
            ));
        }
        let args = [value, read(container)].into_iter().chain(bounds());
        let set = self.prelude_call(target, ("list", set), args.collect())?;
        Ok(Stmt::Expr(Expr::Block {
            stmts,
            value: Box::new(set),
        }))
    }

    /// `object[index]` of `sub`, which calls `__getitem__` of the class of
    /// the object.
    fn special_getitem(
        &self,
        sub: &ast::ExprSubscript,
        object: Expr,
        index: Expr,
    ) -> Result<Expr, Error> {
        let index = self.item_index((object.rep(), "__getitem__"), index, &sub.slice)?;
        let ints = [false, self.is_int_only(&*sub.slice)];
        self.call_special(sub, "__getitem__", vec![object, index], (&[0, 1], &ints))
    }

    /// `del object[index]` of `target`, which calls `__delitem__` of the
    /// class of the object.
    fn special_delitem(
        &self,
        target: &ast::ExprSubscript,
        object: Expr,
        index: Expr,
    ) -> Result<Expr, Error> {
        let index = self.item_index((object.rep(), "__delitem__"), index, &target.slice)?;
        let ints = [false, self.is_int_only(&*target.slice)];
        self.call_special(target, "__delitem__", vec![object, index], (&[0, 1], &ints))
    }

    /// `object[index] = value` of `target`, which calls `__setitem__` of the
    /// class of the object. The value runs first, then the object and then
    /// the index, as in CPython.
    fn special_setitem(
        &self,
        target: &ast::ExprSubscript,
        value: Expr,
        object: Expr,
        index: Expr,
    ) -> Result<Expr, Error> {
        let index = self.item_index((object.rep(), "__setitem__"), index, &target.slice)?;
        let ints = [false, false, self.is_int_only(&*target.slice)];
        self.call_special(
            target,
            "__setitem__",
            vec![value, object, index],
            (&[2, 0, 1], &ints),
        )
    }
}

/// The nodes of the index of `sub`, the bounds of a slice or the index.
pub(super) fn index_nodes(sub: &ast::ExprSubscript) -> Vec<&ast::Expr> {
    match &*sub.slice {
        ast::Expr::Slice(slice) => [&slice.lower, &slice.upper, &slice.step]
            .into_iter()
            .filter_map(|bound| bound.as_deref())
            .collect(),
        index => vec![index],
    }
}
