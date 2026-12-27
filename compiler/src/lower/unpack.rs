//! The unpacking of a value into a tuple or a list of targets, as in
//! `a, b = t`, `a, *rest = xs` and `for k, v in pairs`.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;
use ty_python_semantic::SemanticModel;

use super::build::{read, read_held};
use super::flow::{is_pattern, pattern_elts};
use super::shapes::{Shape, expr_shape};
use super::{Held, Lowering, unsupported};
use crate::Error;
use crate::ir::{ArithOp, ClassId, Expr, FieldId, Place, Rep, Stmt};

/// The type of a value of a length that an unpacking checks when it runs.
#[derive(Clone, Copy)]
enum Sequence {
    /// A tuple of the class, a copy of `Tuple`.
    Tuple(ClassId),
    /// A list of the class, a copy of `List`.
    List(ClassId),
    Str,
}

impl Lowering<'_, '_> {
    /// `a`, an assignment with several targets or with a tuple or a list
    /// among them. The value runs once, and the targets take it from left
    /// to right.
    pub(super) fn assign_all(&self, a: &ast::StmtAssign) -> Result<Vec<Stmt>, Error> {
        if let [target] = &a.targets[..]
            && let Some(stmts) = self.unpack_literal(target, &a.value)?
        {
            return Ok(stmts);
        }
        let value = match a.targets.iter().all(is_pattern) {
            true => self.items_expr(&a.value)?,
            false => self.expr(&a.value)?,
        };
        if let [target] = &a.targets[..] {
            if is_pattern(target)
                && let Some(reps) = self.union_reps(&value, &a.value)
            {
                return self.unpack_union(target, &a.value, value, reps);
            }
            let value = self.items_of_node(target, (&a.value, value))?;
            return self.assign_to(target, value);
        }
        let mut stmts = Vec::new();
        let held = self.hold_value(&mut stmts, value);
        for target in &a.targets {
            let value = self.items_of_node(target, (&a.value, read_held(held)))?;
            stmts.extend(self.assign_to(target, value)?);
        }
        Ok(stmts)
    }

    /// `value`, the value of `node`, or the list of its items when `target`
    /// unpacks it and it is an iterable other than a tuple, a list or a
    /// `str`. The checker gives the type of a value, as the `Iterator` of
    /// a generator, that only the node of the value has.
    fn items_of_node(
        &self,
        target: &ast::Expr,
        (node, value): (&ast::Expr, Expr),
    ) -> Result<Expr, Error> {
        if is_pattern(target) && self.is_other_iterable(&value) {
            return self.program_items(target, (node, value));
        }
        Ok(value)
    }

    /// The assignment of `value` to `target`, which unpacks the value when
    /// `target` is a tuple or a list of targets.
    pub(super) fn assign_to(&self, target: &ast::Expr, value: Expr) -> Result<Vec<Stmt>, Error> {
        match target {
            ast::Expr::Attribute(attr) => Ok(vec![self.assign_attribute(attr, value)?]),
            ast::Expr::Subscript(sub) => Ok(vec![self.assign_item(sub, value)?]),
            target if is_pattern(target) => self.unpack(target, value),
            target => {
                let (place, value) = self.target(target, value)?;
                Ok(vec![Stmt::Assign {
                    targets: vec![place],
                    value,
                }])
            }
        }
    }

    /// `target = value`, where `target` is a tuple or a list of targets
    /// and `value` is a tuple in the text with an item for each target,
    /// as in `a, b = b, a`. The items run in order, and then the targets
    /// take them, with no tuple in between. `None` for another assignment.
    fn unpack_literal(
        &self,
        target: &ast::Expr,
        value: &ast::Expr,
    ) -> Result<Option<Vec<Stmt>>, Error> {
        let elts = pattern_elts(target);
        let ast::Expr::Tuple(tuple) = value else {
            return Ok(None);
        };
        if !is_pattern(target)
            || elts.len() != tuple.elts.len()
            || elts
                .iter()
                .chain(&tuple.elts)
                .any(ast::Expr::is_starred_expr)
        {
            return Ok(None);
        }
        let Some(Shape::Tuple(shapes)) = expr_shape(self.model(), value) else {
            return Ok(None);
        };
        let reps = (shapes.into_iter()).map(|shape| self.value_rep(Some(shape)));
        let Some(reps) = reps.collect::<Option<Vec<_>>>() else {
            return Ok(None);
        };
        let mut stmts = Vec::new();
        let mut items = Vec::new();
        for (elt, rep) in tuple.elts.iter().zip(reps) {
            let item = self.literal_item(elt, rep)?;
            items.push(read_held(self.hold_value(&mut stmts, item)));
        }
        for (target, item) in elts.iter().zip(items) {
            stmts.extend(self.assign_to(target, item)?);
        }
        Ok(Some(stmts))
    }

    /// `target = value`, where `target` is a tuple or a list of targets,
    /// with a `*` target or not. The unpacking takes each item of the value
    /// and checks the count, and then the targets take the items from left
    /// to right, as in CPython. So `i, xs[i] = 2, 9` writes in `xs[2]`.
    fn unpack(&self, target: &ast::Expr, value: Expr) -> Result<Vec<Stmt>, Error> {
        let mut stmts = Vec::new();
        let items = self.unpacked(target, value, &mut stmts)?;
        stmts.extend(self.assign_items(target, items)?);
        Ok(stmts)
    }

    /// The assignment of each of `items` to its target of `target`, a tuple
    /// or a list of targets, from left to right.
    fn assign_items(
        &self,
        target: &ast::Expr,
        items: impl IntoIterator<Item = Expr>,
    ) -> Result<Vec<Stmt>, Error> {
        let mut stmts = Vec::new();
        for (elt, item) in pattern_elts(target).iter().zip(items) {
            let elt = match elt {
                ast::Expr::Starred(starred) => &*starred.value,
                elt => elt,
            };
            // A list gives its items as uniform values, and a field may hold
            // the type that the checker gives the item alone.
            let item = match elt {
                ast::Expr::Attribute(_) if item.rep() == Rep::Uniform => {
                    match self.rep_of(expr_shape(self.model(), elt)) {
                        Some(rep) if self.narrows_to(rep) => {
                            self.narrow(item, rep, self.site(elt.range()))
                        }
                        _ => item,
                    }
                }
                _ => item,
            };
            stmts.extend(self.assign_to(elt, item)?);
        }
        Ok(stmts)
    }

    /// `target = value`, the unpacking of `value`, the lowered `node`, a
    /// value of a union whose types have `reps`. The items of the type of
    /// the value go to hidden variables of the type of the items of the
    /// union, and then the targets take them.
    fn unpack_union(
        &self,
        target: &ast::Expr,
        node: &ast::Expr,
        value: Expr,
        reps: Vec<Rep>,
    ) -> Result<Vec<Stmt>, Error> {
        let unsupported_here =
            || self.unsupported_type_of(target, "an unpacking of a value of this type", node);
        let item = expr_shape(self.model(), node)
            .and_then(|shape| self.item_shape(shape))
            .ok_or_else(unsupported_here)?;
        let elts = pattern_elts(target);
        let vars = elts
            .iter()
            .map(|elt| {
                let shape = match elt {
                    ast::Expr::Starred(_) => Shape::List(Box::new(item.clone())),
                    _ => item.clone(),
                };
                let rep = self.rep_of(Some(shape)).ok_or_else(unsupported_here)?;
                Ok((rep != Rep::None).then(|| (self.hidden_var(rep), rep)))
            })
            .collect::<Result<Vec<Held>, Error>>()?;
        let site = self.site(node.range());
        let split = self.by_reps(site, [(value, reps)], &|[value]| {
            let mut stmts = Vec::new();
            for (var, item) in vars.iter().zip(self.unpacked(target, value, &mut stmts)?) {
                let rep = var.map_or(Rep::None, |(_, rep)| rep);
                // A list gives its items as uniform values.
                let item = self
                    .coerce_or_narrow(item, rep, site)
                    .ok_or_else(|| unsupported(target, "items of two types"))?;
                stmts.push(match var {
                    Some((var, _)) => Stmt::Assign {
                        targets: vec![*var],
                        value: item,
                    },
                    None => Stmt::Expr(item),
                });
            }
            Ok(Expr::Block {
                stmts,
                value: Box::new(Expr::None),
            })
        })?;
        let mut stmts = vec![Stmt::Expr(split)];
        stmts.extend(self.assign_items(target, vars.into_iter().map(read_held))?);
        Ok(stmts)
    }

    /// How the items of a value of `rep` are read, for a `str`, a tuple of
    /// any length and a list.
    fn sequence(&self, rep: Rep) -> Option<Sequence> {
        match rep {
            Rep::Str => Some(Sequence::Str),
            Rep::Object(class) if self.any_tuple_or_none(rep).is_some() => {
                Some(Sequence::Tuple(class))
            }
            Rep::Object(class) if self.list_only(rep).is_some() => Some(Sequence::List(class)),
            _ => None,
        }
    }

    /// Returns `true` if the unpacking of `value` reads its items through
    /// an iterator, `false` for a tuple, a list or a `str`, whose items it
    /// reads in place.
    fn is_other_iterable(&self, value: &Expr) -> bool {
        let rep = value.rep();
        self.has_program_method(value, "__iter__")
            || self.fixed_tuple(rep).is_none() && self.sequence(rep).is_none()
    }

    /// The item of `value` for each target of `target`, which the code at
    /// the end of `stmts` reads and checks the count of, as [`Self::unpack`]
    /// says.
    fn unpacked(
        &self,
        target: &ast::Expr,
        value: Expr,
        stmts: &mut Vec<Stmt>,
    ) -> Result<Vec<Expr>, Error> {
        let mut value = value;
        // Another iterable, as an object of the program with `__iter__` or
        // a `dict`, gives its items to a list, which takes the count as
        // CPython takes it of an iterator. Its class says how it iterates.
        // A value without a class, as a generator, needs its node, which a
        // nested target or the target of a `for` does not have.
        if self.is_other_iterable(&value) {
            if !matches!(value.rep(), Rep::Object(_)) {
                return Err(unsupported(target, "an unpacking of a value of this type"));
            }
            value = self.program_items(target, (target, value))?;
        }
        let rep = value.rep();
        let held = self.reread(stmts, value);
        let items = match self.fixed_tuple(rep) {
            Some(class) => self.fields_of(target, class, &held)?,
            None => {
                let sequence = self
                    .sequence(rep)
                    .expect("a list of the items of an iterable");
                self.items_of(target, sequence, &held, stmts)?
            }
        };
        // The items run before the first target takes its item, since a
        // target may change a list that the unpacking reads.
        Ok(items
            .into_iter()
            .map(|item| read_held(self.hold_value(stmts, item)))
            .collect())
    }

    /// The list of the items of `value`, the value of `node`, an iterable
    /// other than a tuple, a list or a `str`, that `target` takes. A count
    /// of items that does not fit the targets raises `ValueError` at
    /// `target`.
    fn program_items(
        &self,
        target: &ast::Expr,
        (node, value): (&ast::Expr, Expr),
    ) -> Result<Expr, Error> {
        let elts = pattern_elts(target);
        let (before, after) = counts(elts);
        let star = elts.iter().any(ast::Expr::is_starred_expr);
        let site = self.site(target.range());
        let it = self.iter_from(node, value, site)?;
        let int = |n: usize| Expr::Int(i32::try_from(n).expect("fewer than 2^31 targets"));
        let args = vec![it, int(before), int(after), Expr::Bool(star)];
        self.prelude_call_at(target, ("tuple", "unpack_items"), args, site)
    }

    /// `value` as the unpacking reads it, once for each item. A read of a
    /// variable, with fields or not, reads the variable again, so a `for`
    /// that unpacks the item of a step keeps the step apart in its fields.
    /// Another value goes in a hidden variable at the end of `stmts`.
    fn reread(&self, stmts: &mut Vec<Stmt>, value: Expr) -> Source {
        if !is_read(&value) {
            return Source {
                var: self.hold(stmts, value),
                path: Vec::new(),
            };
        }
        let mut path = Vec::new();
        let mut value = value;
        loop {
            match value {
                Expr::Field {
                    object,
                    class,
                    field,
                    rep,
                } => {
                    path.push((class, field, rep));
                    value = *object;
                }
                Expr::Load {
                    place,
                    rep,
                    check: None,
                } => {
                    path.reverse();
                    return Source {
                        var: (place, rep),
                        path,
                    };
                }
                _ => unreachable!("a read of a variable"),
            }
        }
    }

    /// The item of `held`, a tuple of `class` of a fixed length, for each
    /// target of `target`, and the list of the items that the `*` target
    /// takes. The checker rejects a tuple with a count of items that the
    /// targets do not take.
    fn fields_of(
        &self,
        target: &ast::Expr,
        class: ClassId,
        held: &Source,
    ) -> Result<Vec<Expr>, Error> {
        let elts = pattern_elts(target);
        let reps = self.field_reps(class);
        let (before, after) = counts(elts);
        let star = elts.iter().find_map(ast::Expr::as_starred_expr);
        let fits = match star {
            Some(_) => reps.len() >= before + after,
            None => reps.len() == before,
        };
        if !fits {
            return Err(unsupported(
                target,
                "an unpacking of a tuple of another length",
            ));
        }
        let field = |i: usize| self.field_at(held.read(), class, FieldId::new(i));
        let mut items: Vec<Expr> = (0..before).map(field).collect();
        if let Some(star) = star {
            let list = self
                .starred_list(star)
                .ok_or_else(|| self.unsupported_type(star, "a starred target of this type"))?;
            let item = self.list_item_of(Rep::Object(list)).expect("a list");
            let rest = (before..reps.len() - after)
                .map(|i| {
                    self.coerce(field(i), item)
                        .ok_or_else(|| self.unsupported_type(star, "a starred target of this type"))
                })
                .collect::<Result<_, _>>()?;
            items.push(self.new_done(list, [rest], self.site(star.range())));
        }
        items.extend((reps.len() - after..reps.len()).map(field));
        Ok(items)
    }

    /// The item of `held`, a tuple of a copy of `Tuple`, a list or a `str`
    /// as `sequence` says, for each target of `target`, and the list of the
    /// items that the `*` target takes. The code that `stmts` gets checks
    /// the count of the items first, which raises `ValueError` at `target`.
    fn items_of(
        &self,
        target: &ast::Expr,
        sequence: Sequence,
        held: &Source,
        stmts: &mut Vec<Stmt>,
    ) -> Result<Vec<Expr>, Error> {
        let elts = pattern_elts(target);
        let (before, after) = counts(elts);
        let star = elts.iter().any(ast::Expr::is_starred_expr);
        let site = self.site(target.range());
        let len = match sequence {
            Sequence::Tuple(class) => {
                Expr::ArrayLen(Box::new(self.any_tuple_items(held.read(), class)))
            }
            Sequence::List(class) => self.list_field(held.read(), class, "length"),
            Sequence::Str => Expr::Len {
                operand: Box::new(held.read()),
                site,
            },
        };
        let len = self.hold(stmts, len);
        let (check, expected) = match star {
            true => ("check_unpack_star", before + after),
            false => ("check_unpack", before),
        };
        let expected = Expr::Int(i32::try_from(expected).expect("fewer than 2^31 targets"));
        stmts.push(Stmt::Expr(self.prelude_call_at(
            target,
            ("tuple", check),
            vec![read(len), expected],
            site,
        )?));
        let int = |n: usize| Expr::Int(i32::try_from(n).expect("fewer than 2^31 targets"));
        // The index `n` from the end, which is not negative after the check.
        let from_end = |n: usize| Expr::Arith {
            op: ArithOp::Sub,
            left: Box::new(read(len)),
            right: Box::new(int(n)),
            site,
        };
        let item = |index: Expr| match sequence {
            Sequence::Tuple(class) => Expr::Item {
                array: Box::new(self.any_tuple_items(held.read(), class)),
                index: Box::new(index),
                rep: self.any_tuple_item(class),
            },
            Sequence::List(class) => Expr::Item {
                array: Box::new(self.list_field(held.read(), class, "items")),
                index: Box::new(index),
                rep: self.list_item_of(Rep::Object(class)).expect("a list"),
            },
            Sequence::Str => Expr::Index {
                value: Box::new(held.read()),
                index: Box::new(index),
                site,
            },
        };
        let mut items: Vec<Expr> = (0..before).map(|i| item(int(i))).collect();
        if star {
            let (module, name) = match sequence {
                Sequence::Tuple(_) => ("tuple", "rest_of"),
                Sequence::List(_) => ("list", "slice_of"),
                Sequence::Str => ("str", "chars"),
            };
            let args = vec![held.read(), int(before), from_end(after)];
            items.push(self.prelude_call_at(target, (module, name), args, site)?);
        }
        items.extend((1..=after).rev().map(|n| item(from_end(n))));
        Ok(items)
    }

    /// The list class of `star`, a `*` target, which the variable of its
    /// name gives when the checker gives the target `list[Never]`.
    fn starred_list(&self, star: &ast::ExprStarred) -> Option<ClassId> {
        let checked = self.rep_of(expr_shape(self.model(), &*star.value));
        let rep = checked.or_else(|| {
            let name = star.value.as_name_expr()?;
            Some(self.find_var(name.id.as_str())?.1)
        })?;
        self.list_only(rep)
    }

    /// The field `name` of `list`, a list of the copy `class` of `List`.
    fn list_field(&self, list: Expr, class: ClassId, name: &str) -> Expr {
        let (field, rep) = self.named_field(class, name);
        Expr::Field {
            object: Box::new(list),
            class,
            field,
            rep,
        }
    }
}

/// The count of the targets of `elts` before the `*` target, or of all of
/// them without a `*` target, and the count of the targets after it.
fn counts(elts: &[ast::Expr]) -> (usize, usize) {
    match elts.iter().position(ast::Expr::is_starred_expr) {
        Some(star) => (star, elts.len() - star - 1),
        None => (elts.len(), 0),
    }
}

/// A value that the unpacking can read more than once. The fields of
/// `path` go from the variable to the value.
struct Source {
    var: (Place, Rep),
    path: Vec<(ClassId, FieldId, Rep)>,
}

impl Source {
    fn read(&self) -> Expr {
        self.path
            .iter()
            .fold(read(self.var), |object, &(class, field, rep)| Expr::Field {
                object: Box::new(object),
                class,
                field,
                rep,
            })
    }
}

/// Returns `true` if `value` reads a variable that has a value, through
/// fields or not, `false` otherwise. Such a read has no effect.
fn is_read(value: &Expr) -> bool {
    match value {
        Expr::Field { object, .. } => is_read(object),
        Expr::Load { check, .. } => check.is_none(),
        _ => false,
    }
}

/// Each name of `target`, the target of a `for` over `iter`, with the type
/// of its values, when `iter` is a `dict`, its `keys()`, its `values()`,
/// or its `items()` with two names as the target, or a `set`. `None` for
/// another `for`.
pub(super) fn dict_loop<'e>(
    model: &SemanticModel<'_>,
    target: &'e ast::Expr,
    iter: &ast::Expr,
) -> Option<Vec<(&'e ast::Expr, Shape)>> {
    let (value, part) = dict_part(iter);
    let (key, value) = match expr_shape(model, value)? {
        Shape::Dict(key, value) => (key, value),
        Shape::Set(item) if part == "keys" => return Some(vec![(target, *item)]),
        _ => return None,
    };
    match (part, target) {
        ("keys", target) => Some(vec![(target, *key)]),
        ("values", target) => Some(vec![(target, *value)]),
        ("items", ast::Expr::Tuple(tuple)) => match &tuple.elts[..] {
            [k, v] => Some(vec![(k, *key), (v, *value)]),
            _ => None,
        },
        _ => None,
    }
}

/// The type of the item of a value of the type `value` that the target
/// `elts[i]` of an unpacking takes, and the type of a list of such items
/// for a `*` target. A `*` target that takes no item of a tuple takes a
/// list of the type of all its items.
pub(super) fn unpacked_shape(value: &Shape, elts: &[ast::Expr], i: usize) -> Option<Shape> {
    let star = elts.iter().position(ast::Expr::is_starred_expr);
    match value {
        Shape::Tuple(items) => match star {
            Some(star) if i == star => {
                let after = elts.len() - star - 1;
                let rest = items.get(star..items.len().checked_sub(after)?)?;
                let rest = if rest.is_empty() { items } else { rest };
                Some(Shape::List(Box::new(Shape::Union(rest.to_vec()))))
            }
            Some(star) if i > star => items.get(items.len().checked_sub(elts.len() - i)?).cloned(),
            _ => items.get(i).cloned(),
        },
        Shape::List(item) | Shape::TupleOf(item) if star == Some(i) => {
            Some(Shape::List(item.clone()))
        }
        Shape::List(item) | Shape::TupleOf(item) => Some((**item).clone()),
        Shape::Str | Shape::StrLit(_) if star == Some(i) => Some(Shape::List(Box::new(Shape::Str))),
        Shape::Str | Shape::StrLit(_) => Some(Shape::Str),
        _ => None,
    }
}

/// The value of `iter`, the iterable of a `for`, that may be a `dict`, and
/// what the loop takes of it: `keys` for the value itself, and `keys`,
/// `values` or `items` for a call of the method of the name without
/// arguments.
pub(super) fn dict_part(iter: &ast::Expr) -> (&ast::Expr, &str) {
    match iter {
        ast::Expr::Call(call)
            if call.arguments.is_empty()
                && let ast::Expr::Attribute(attr) = &*call.func
                && matches!(attr.attr.as_str(), "keys" | "values" | "items") =>
        {
            (&*attr.value, attr.attr.as_str())
        }
        value => (value, "keys"),
    }
}
