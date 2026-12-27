//! The tuples of a fixed length, each an object of a class that the
//! compiler makes for the reps of its items.

use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange};

use super::build::{generated_call, if_exact, param, quiet_call, read, switch};
use super::class::Kind;
use super::number::{float_value, int_of};
use super::shapes::{Shape, expr_shape, object_shape};
use super::special::{Operand, order_methods};
use super::{Lowering, unsupported};
use crate::Error;
use crate::cpython::Class;
use crate::ir::{
    ArithOp, ArrayId, ClassId, CmpOp, Expr, FuncId, LogicOp, Place, Rep, Site, Stmt, VarId,
};

/// The most items of a tuple of a fixed length that has a class of its
/// own, with a field for each item. A longer tuple has the class of a
/// `tuple[T, ...]`, whose functions do not grow with the length.
pub(super) const MAX_FIELDS: usize = 16;

/// A lowered value that generated code reads more than once, as a field
/// of a parameter.
type Read<'r> = &'r dyn Fn() -> Expr;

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
    /// The class of the tuple that `rep` holds, and `None` for a rep of
    /// another type or one that may hold `None` too.
    pub(super) fn tuple_object(&self, rep: Rep) -> Option<ClassId> {
        match rep {
            Rep::Object(class) if self.is_tuple(class) => Some(class),
            _ => None,
        }
    }

    /// The copy of the class `Tuple` of the prelude whose objects `rep`
    /// holds, the class of a `tuple[T, ...]`, which may hold `None` too,
    /// and `None` for a rep of another type.
    pub(super) fn tuple_copy(&self, rep: Rep) -> Option<ClassId> {
        rep.class()
            .filter(|class| self.is_copy(*class, "tuple", "Tuple"))
    }

    /// Returns `true` if `class` is the class of a tuple of a fixed length
    /// or a copy of the class `Tuple`, `false` otherwise.
    pub(super) fn is_tuple_like(&self, class: ClassId) -> bool {
        self.is_tuple(class) || self.tuple_copy(Rep::Object(class)).is_some()
    }

    /// The rep of the items of a tuple of `class`, a copy of `Tuple`.
    pub(super) fn copy_item(&self, class: ClassId) -> Rep {
        self.copy_args(class)
            .and_then(|args| args.first().map(|arg| arg.rep))
            .expect("a copy of Tuple")
    }

    /// `left op right` for an order `op` at `node` and at `site`, where
    /// both are tuples of the copy of `Tuple`.
    pub(super) fn copy_order(
        &self,
        node: &impl Ranged,
        op: CmpOp,
        left: Expr,
        right: Expr,
        site: Site,
    ) -> Result<Expr, Error> {
        let name = order_methods(op).expect("an order").0.trim_matches('_');
        self.module_call_at("tuple", node, name, vec![left, right], site)
    }

    /// `value`, the tuple of fixed length of `node`, as a tuple of the copy
    /// of `Tuple`, with the copy.
    pub(super) fn as_copy(&self, node: &ast::Expr, value: Expr) -> Result<(ClassId, Expr), Error> {
        let copy = self.uniform_copy();
        let value = self
            .items_as(value, copy)
            .ok_or_else(|| unsupported(node, "a tuple of this type"))?;
        Ok((copy, value))
    }

    /// `value`, a tuple, as a tuple of `target` that gives its items to an
    /// operation, and `None` when an item has no conversion. The program
    /// never sees the tuple, so a `NamedTuple` converts too.
    pub(super) fn items_as(&self, value: Expr, target: ClassId) -> Option<Expr> {
        let rep = Rep::Object(target);
        let value = self.items_only(value);
        if self.holds(rep, value.rep()) {
            return self.coerce(value, rep);
        }
        let Rep::Object(class) = value.rep() else {
            return None;
        };
        let convert = self.tuple_conversion(class, target)?;
        Some(quiet_call(convert, vec![value], rep))
    }

    /// The type of `node`, with the type of a `NamedTuple` as the type of
    /// the tuple of its fields.
    pub(super) fn tuple_shape(&self, node: &ast::Expr) -> Option<Shape> {
        expr_shape(self.model(), node).map(|shape| self.fields_shape(shape))
    }

    /// `shape`, with the type of a `NamedTuple` as the type of the tuple of
    /// its fields.
    pub(super) fn fields_shape(&self, shape: Shape) -> Shape {
        let Shape::Instance(class, _) = &shape else {
            return shape;
        };
        let classes = self.classes.borrow();
        (classes.ids.get(class))
            .map(|id| classes.get(*id))
            .filter(|declared| declared.kind == Kind::NamedTuple)
            .map(|declared| Shape::Tuple(declared.shapes.clone()))
            .unwrap_or(shape)
    }

    /// `sub in s`, where `s` is a tuple of `class` of a fixed length. Each
    /// item compares with `sub` in order, with the item on the left, up to
    /// the first one that is equal, as `tuplecontains` does. A method
    /// `__eq__` raises at `site`.
    pub(super) fn tuple_contains(
        &self,
        sub: Expr,
        s: Expr,
        (class, site): (ClassId, Site),
    ) -> Result<Expr, Error> {
        let mut stmts = Vec::new();
        let sub = self.hold(&mut stmts, sub);
        let s = self.hold(&mut stmts, s);
        let mut found = Expr::Bool(false);
        for field in (0..self.field_count(class)).rev() {
            let item = || self.field_at(read(s), class, field);
            let eq = self.item_eq(&item, &|| read(sub), site)?;
            found = match found {
                Expr::Bool(false) => eq,
                found => Expr::logic(LogicOp::Or, eq, found),
            };
        }
        Ok(Expr::Block {
            stmts,
            value: Box::new(found),
        })
    }

    /// The call of the method `count` or `index` of `value`, the tuple of a
    /// fixed length of `attr`, which the copy of `Tuple` for its items
    /// makes.
    pub(super) fn tuple_method(
        &self,
        call: &ast::ExprCall,
        attr: &ast::ExprAttribute,
        value: Expr,
    ) -> Result<Expr, Error> {
        if !matches!(attr.attr.as_str(), "count" | "index") {
            return Err(unsupported(call, "a call of this method"));
        }
        let (copy, value) = self.as_copy(&attr.value, value)?;
        let file = self.copy_file(copy).expect("a copy of Tuple");
        self.copy_method_call(call, (attr, &call.arguments.args), value, (copy, file))
    }

    /// The slice `sub` of `value`, a tuple of `class` of a fixed length. A
    /// slice whose bounds the checker knows is a tuple of a fixed length,
    /// and another one is a slice of the copy of `Tuple` for its items.
    pub(super) fn fixed_slice(
        &self,
        sub: &ast::ExprSubscript,
        value: Expr,
        class: ClassId,
        slice: &ast::ExprSlice,
    ) -> Result<Expr, Error> {
        let Some(Shape::Tuple(_)) = expr_shape(self.model(), sub) else {
            let (_, value) = self.as_copy(&sub.value, value)?;
            return self.copy_slice(sub, value, slice);
        };
        let bound = |part: &Option<Box<ast::Expr>>| -> Result<Option<i64>, Error> {
            match part.as_deref() {
                None | Some(ast::Expr::NoneLiteral(_)) => Ok(None),
                Some(part) => match expr_shape(self.model(), part) {
                    Some(Shape::IntLit(i)) => Ok(Some(i)),
                    Some(Shape::BoolLit(b)) => Ok(Some(i64::from(b))),
                    _ => Err(unsupported(part, "a bound of a slice of a tuple")),
                },
            }
        };
        let (start, stop, step) = (
            bound(&slice.lower)?,
            bound(&slice.upper)?,
            bound(&slice.step)?,
        );
        let mut stmts = Vec::new();
        let held = self.hold(&mut stmts, value);
        // The bounds run after the tuple.
        for part in [&slice.lower, &slice.upper, &slice.step] {
            if let Some(part) = part.as_deref()
                && !is_literal(part)
                && !part.is_none_literal_expr()
            {
                stmts.push(Stmt::Expr(self.int_operand(part)?));
            }
        }
        let rep = self
            .rep_of(expr_shape(self.model(), sub))
            .ok_or_else(|| unsupported(sub, "a slice of this type"))?;
        let count = self.field_count(class);
        let Some(fields) = slice_fields(count, start, stop, step) else {
            stmts.push(self.raise_stmt(
                Class::ValueError,
                Some(Expr::Str("slice step cannot be zero".to_owned())),
                self.site(sub.range()),
            ));
            return Ok(Expr::Block {
                stmts,
                value: Box::new(self.unset(rep)),
            });
        };
        let fields = fields
            .into_iter()
            .map(|field| self.field_at(read(held), class, field))
            .collect();
        let value = self
            .tuple_with(rep, fields)
            .ok_or_else(|| unsupported(sub, "a slice of this type"))?;
        Ok(Expr::Block {
            stmts,
            value: Box::new(value),
        })
    }

    /// `left op right` at `node`, each with its node, where an operand is
    /// a tuple of a fixed length. The result has the type that the checker
    /// gives it, from the types of the operands. `+` of two tuples of a
    /// fixed length has a fixed length too, and so has `() * n`, and the
    /// rest is a tuple of the copy of `Tuple`.
    pub(super) fn tuple_binary(
        &self,
        node: &impl Ranged,
        op: ast::Operator,
        (left, left_node): (Expr, &ast::Expr),
        (right, right_node): (Expr, &ast::Expr),
    ) -> Result<Expr, Error> {
        let shape = tuple_result(
            op,
            self.tuple_shape(left_node),
            self.tuple_shape(right_node),
        );
        let expr = node;
        let rep = self
            .rep_of(shape)
            // An operand of a union of tuples is a tuple of the copy.
            .or_else(|| {
                let operands = [left.rep(), right.rep()];
                operands
                    .into_iter()
                    .find(|rep| self.tuple_copy(*rep).is_some())
            })
            .ok_or_else(|| unsupported(expr, "an operator on tuples"))?;
        let site = self.site(expr.range());
        let mut stmts = Vec::new();
        let [left, right] = [left, right].map(|side| self.hold(&mut stmts, self.items_only(side)));
        let value = match (op, self.tuple_object(rep), self.tuple_copy(rep)) {
            (ast::Operator::Add, Some(target), _) => {
                let mut fields = Vec::new();
                for (side, node) in [(left, left_node), (right, right_node)] {
                    // The checker narrows a variable of `tuple[int, ...]` to
                    // the type of its value.
                    let side = match self.tuple_object(side.1) {
                        Some(_) => side,
                        None => {
                            let fixed = self
                                .rep_of(expr_shape(self.model(), node))
                                .filter(|rep| self.tuple_object(*rep).is_some())
                                .and_then(|rep| self.coerce(read(side), rep))
                                .ok_or_else(|| unsupported(expr, "an operator on tuples"))?;
                            self.hold(&mut stmts, fixed)
                        }
                    };
                    let class = self.tuple_object(side.1).expect("a tuple");
                    for field in 0..self.field_count(class) {
                        fields.push(self.field_at(read(side), class, field));
                    }
                }
                let reps = self.field_reps(target);
                let fields = fields
                    .into_iter()
                    .zip(reps)
                    .map(|(field, rep)| {
                        self.coerce(field, rep)
                            .ok_or_else(|| unsupported(expr, "an operator on tuples"))
                    })
                    .collect::<Result<Vec<_>, Error>>()?;
                self.new_tuple(target, fields)
            }
            // The checker knows the length of the result of `() * n`.
            (ast::Operator::Mult, Some(target), _) => {
                let side = match self.tuple_object(left.1) {
                    Some(_) => left,
                    None => right,
                };
                let class = self.tuple_object(side.1).expect("a tuple");
                let items = self.field_reps(class);
                let reps = self.field_reps(target);
                if !reps.is_empty() && items.is_empty() {
                    return Err(unsupported(expr, "an operator on tuples"));
                }
                let fields = reps
                    .into_iter()
                    .enumerate()
                    .map(|(i, rep)| {
                        let field = i % items.len().max(1);
                        let item = self.field_at(read(side), class, field);
                        self.coerce(item, rep)
                            .ok_or_else(|| unsupported(expr, "an operator on tuples"))
                    })
                    .collect::<Result<Vec<_>, Error>>()?;
                self.new_tuple(target, fields)
            }
            (ast::Operator::Add, None, Some(copy)) => {
                let convert = |side: (Place, Rep)| {
                    self.items_as(read(side), copy)
                        .ok_or_else(|| unsupported(expr, "an operator on tuples"))
                };
                let add = self
                    .method_func(copy, "__add__")
                    .expect("Tuple has __add__");
                generated_call(add, vec![convert(left)?, convert(right)?], rep, site)
            }
            (ast::Operator::Mult, None, Some(copy)) => {
                let (tuple, count, name) = match self.tuple_object(left.1) {
                    Some(_) => (left, right, "__mul__"),
                    None => (right, left, "__rmul__"),
                };
                let tuple = self
                    .items_as(read(tuple), copy)
                    .ok_or_else(|| unsupported(expr, "an operator on tuples"))?;
                let count = int_of(read(count), expr)?;
                let mul = self.method_func(copy, name).expect("Tuple has __mul__");
                generated_call(mul, vec![tuple, count], rep, site)
            }
            _ => return Err(unsupported(expr, "an operator on tuples")),
        };
        Ok(Expr::Block {
            stmts,
            value: Box::new(value),
        })
    }

    /// The array of the items of `object`, a tuple of `class`, a copy of
    /// `Tuple`.
    pub(super) fn copy_items(&self, object: Expr, class: ClassId) -> Expr {
        let (field, rep) = self.named_field(class, "items");
        Expr::Field {
            object: Box::new(object),
            class,
            field,
            rep,
        }
    }

    /// A new tuple of `class`, a copy of `Tuple`, with `items`, whose values
    /// run in order.
    pub(super) fn copy_of_items(&self, class: ClassId, items: Vec<Expr>) -> Expr {
        let array = self.copy_array(class);
        self.copy_with(class, Expr::Array { array, items })
    }

    /// A new tuple of `class`, a copy of `Tuple`, with `items`, an array of
    /// its items.
    fn copy_with(&self, class: ClassId, items: Expr) -> Expr {
        self.new_copy(class, vec![items], Site::NONE)
    }

    /// The `tuple[object, ...]` that two tuples of other types become, to
    /// compare as uniform values.
    pub(super) fn uniform_copy(&self) -> ClassId {
        self.prelude_class_named("tuple", "Tuple")
    }

    /// A literal of a tuple, whose items run in order.
    pub(super) fn tuple(&self, expr: &ast::Expr, tuple: &ast::ExprTuple) -> Result<Expr, Error> {
        let shape = expr_shape(self.model(), expr);
        let starred = tuple.elts.iter().any(ast::Expr::is_starred_expr);
        let rep = self.rep_of(shape.clone());
        if starred {
            return match (shape, rep.and_then(|rep| self.tuple_object(rep))) {
                (_, Some(class)) => self.spread_tuple(class, tuple),
                (Some(Shape::TupleOf(item)), _) => self.starred_tuple(expr, tuple, rep, *item),
                (Some(Shape::Tuple(items)), _) => {
                    self.starred_tuple(expr, tuple, rep, Shape::Union(items))
                }
                _ => Err(unsupported(tuple, "a tuple of this type")),
            };
        }
        let count = tuple.elts.len();
        let Some((rep, reps)) = rep.and_then(|rep| Some((rep, self.item_reps(rep, count)?))) else {
            return Err(unsupported(tuple, "a tuple of this type"));
        };
        let fields = tuple
            .elts
            .iter()
            .zip(reps)
            .map(|(elt, rep)| self.literal_item(elt, rep))
            .collect::<Result<_, _>>()?;
        self.tuple_with(rep, fields)
            .ok_or_else(|| unsupported(tuple, "a tuple of this type"))
    }

    /// The rep of each item of a tuple of `count` items that `rep` holds, of
    /// a fixed length or of the copy of `Tuple`, and `None` for a rep of
    /// another type.
    fn item_reps(&self, rep: Rep, count: usize) -> Option<Vec<Rep>> {
        match rep {
            Rep::Object(class) if self.is_tuple(class) => Some(self.field_reps(class)),
            Rep::Object(class) if self.tuple_copy(rep).is_some() => {
                Some(vec![self.copy_item(class); count])
            }
            _ => None,
        }
    }

    /// A new tuple of `rep` with the values of `items`, which run in order,
    /// and `None` when an item has no conversion.
    fn tuple_with(&self, rep: Rep, items: Vec<Expr>) -> Option<Expr> {
        let reps = self.item_reps(rep, items.len())?;
        let items = (items.into_iter().zip(reps))
            .map(|(item, rep)| self.coerce(item, rep))
            .collect::<Option<_>>()?;
        let class = rep.class()?;
        Some(match self.is_tuple(class) {
            true => self.new_tuple(class, items),
            false => self.copy_of_items(class, items),
        })
    }

    /// A literal of a tuple with a starred item, of a length that the
    /// checker does not know or over [`MAX_FIELDS`], of `rep` and with items
    /// of `item`. As in CPython, the items go in a list, and then the list
    /// becomes the tuple.
    fn starred_tuple(
        &self,
        expr: &ast::Expr,
        tuple: &ast::ExprTuple,
        rep: Option<Rep>,
        item: Shape,
    ) -> Result<Expr, Error> {
        let unsupported_here = || unsupported(tuple, "a tuple of this type");
        let rep = rep.ok_or_else(unsupported_here)?;
        let list = self
            .rep_of(Some(Shape::List(Box::new(item))))
            .and_then(|rep| self.list_class(rep))
            .ok_or_else(unsupported_here)?;
        let list = self.list_of_items(list, &tuple.elts, self.site(expr.range()))?;
        let value = self.module_call(expr, "tuple", "list_tuple", vec![list])?;
        self.coerce(value, rep).ok_or_else(unsupported_here)
    }

    /// A literal of a tuple of `class` with a starred item, where each
    /// starred item has a length that the checker knows. The fields of a
    /// tuple and the characters of a `str` go in turn. A list literal with
    /// no starred item builds no list, since its items go in its place and
    /// run in the same order.
    fn spread_tuple(&self, class: ClassId, tuple: &ast::ExprTuple) -> Result<Expr, Error> {
        let mut reps = self.field_reps(class).into_iter();
        let mut stmts = Vec::new();
        let mut fields = Vec::new();
        let elts = tuple.elts.iter().flat_map(|elt| match elt {
            ast::Expr::Starred(starred) => match &*starred.value {
                ast::Expr::List(list) if !list.elts.iter().any(ast::Expr::is_starred_expr) => {
                    &list.elts[..]
                }
                _ => std::slice::from_ref(elt),
            },
            elt => std::slice::from_ref(elt),
        });
        for elt in elts {
            let ast::Expr::Starred(starred) = elt else {
                let rep = reps.next().expect("a field for each item");
                let value = self.literal_item(elt, rep)?;
                fields.push(self.kept(&mut stmts, value));
                continue;
            };
            let value = self.expr(&starred.value)?;
            let items: Vec<Expr> =
                if let Some(Shape::StrLit(text)) = expr_shape(self.model(), &*starred.value) {
                    stmts.push(Stmt::Expr(value));
                    text.chars()
                        .map(|char| Expr::Str(char.to_string()))
                        .collect()
                } else if let Some(spread) = self.tuple_object(value.rep()) {
                    let held = self.hold(&mut stmts, value);
                    (0..self.field_count(spread))
                        .map(|i| self.field_at(read(held), spread, i))
                        .collect()
                } else {
                    return Err(unsupported(elt, "a starred item of this type"));
                };
            for item in items {
                let rep = reps.next().expect("a field for each item");
                let item = self
                    .coerce_item(item, rep)
                    .ok_or_else(|| unsupported(elt, "a starred item of this type"))?;
                fields.push(item);
            }
        }
        Ok(Expr::block(stmts, self.new_tuple(class, fields)))
    }

    /// A new tuple of `class` with the values of `fields`, which run in
    /// order.
    pub(super) fn new_tuple(&self, class: ClassId, fields: Vec<Expr>) -> Expr {
        self.classes.borrow_mut().instantiated.insert(class);
        Expr::New { class, fields }
    }

    /// A value of `rep` that no read sees. A tuple is a new tuple of such
    /// values, so that it spreads as any other new tuple does.
    /// A field whose class is around it stays without a tuple.
    pub(super) fn unset(&self, rep: Rep) -> Expr {
        self.unset_in(rep, &mut Vec::new())
    }

    fn unset_in(&self, rep: Rep, around: &mut Vec<ClassId>) -> Expr {
        match rep {
            Rep::Object(class) if self.is_tuple(class) && !around.contains(&class) => {
                around.push(class);
                let fields = (self.field_reps(class).into_iter())
                    .map(|rep| self.unset_in(rep, around))
                    .collect();
                around.pop();
                self.new_tuple(class, fields)
            }
            rep => Expr::Unset(rep),
        }
    }

    /// The rep of each field of an object of `class`.
    pub(super) fn field_reps(&self, class: ClassId) -> Vec<Rep> {
        let classes = self.classes.borrow();
        classes
            .get(class)
            .fields
            .iter()
            .map(|(_, rep)| *rep)
            .collect()
    }

    /// The number of fields of an object of `class`.
    pub(super) fn field_count(&self, class: ClassId) -> usize {
        self.classes.borrow().get(class).fields.len()
    }

    /// The item of `value`, a tuple of `class`, at the index of `sub`. An
    /// index that the checker knows reads the field, and another one calls
    /// a function that picks it.
    pub(super) fn tuple_item(
        &self,
        sub: &ast::ExprSubscript,
        value: Expr,
        class: ClassId,
    ) -> Result<Expr, Error> {
        if let ast::Expr::Slice(slice) = &*sub.slice {
            return self.fixed_slice(sub, value, class, slice);
        }
        let count = self.field_count(class);
        let site = self.site(sub.range());
        let known = match expr_shape(self.model(), &*sub.slice) {
            Some(Shape::IntLit(index)) => Some(index),
            Some(Shape::BoolLit(index)) => Some(i64::from(index)),
            _ => None,
        };
        let Some(index) = known else {
            let index = self.int_operand(&sub.slice)?;
            return self.tuple_index(sub, class, value, index, site);
        };
        let mut stmts = Vec::new();
        let object = if is_literal(&sub.slice) {
            value
        } else {
            // The tuple runs before the index.
            let held = read(self.hold(&mut stmts, value));
            stmts.push(Stmt::Expr(self.int_operand(&sub.slice)?));
            held
        };
        let field = if index < 0 {
            index + i64::try_from(count).expect("fewer than 2^63 items")
        } else {
            index
        };
        // The checker rejects an index out of range that it knows.
        let field = u32::try_from(field)
            .ok()
            .filter(|field| (*field as usize) < count)
            .ok_or_else(|| unsupported(&*sub.slice, "an index out of range"))?;
        let item = self.field_at(object, class, field as usize);
        Ok(Expr::block(stmts, item))
    }

    /// The item of `value`, a tuple of `class`, at `index`, an `int`, which
    /// goes from the end when negative. The item has the join of the reps
    /// of the items, and an index out of range raises `IndexError`.
    fn tuple_index(
        &self,
        sub: &ast::ExprSubscript,
        class: ClassId,
        value: Expr,
        index: Expr,
        site: Site,
    ) -> Result<Expr, Error> {
        let reps = self.field_reps(class);
        let rep = self
            .join_all(reps.iter().copied())
            .ok_or_else(|| unsupported(sub, "an item of this type"))?;
        if let Some(&func) = self.classes.borrow().tuple_indexes.get(&class) {
            return Ok(generated_call(func, vec![value, index], rep, site));
        }
        let count = i32::try_from(reps.len()).expect("fewer than 2^31 items");
        let i = || param(1, Rep::Int);
        let compare = |op, n| Expr::Compare(Box::new(i()), vec![(op, Expr::Int(n))]);
        // A negative index counts from the end.
        let mut body = vec![Stmt::If {
            cond: compare(CmpOp::Lt, 0),
            then: vec![Stmt::Assign {
                targets: vec![Place::Local(VarId::new(1))],
                value: Expr::Arith {
                    op: ArithOp::Add,
                    left: Box::new(i()),
                    right: Box::new(Expr::Int(count)),
                    site: Site::NONE,
                },
            }],
            else_: Vec::new(),
        }];
        for field in 0..reps.len() {
            let at = i32::try_from(field).expect("fewer than 2^31 items");
            let item = self.field_at(param(0, Rep::Object(class)), class, field);
            body.push(Stmt::If {
                cond: compare(CmpOp::Eq, at),
                then: vec![Stmt::Return(Some(
                    self.coerce(item, rep).expect("the join holds each item"),
                ))],
                else_: Vec::new(),
            });
        }
        body.push(self.raise_stmt(
            Class::IndexError,
            Some(Expr::Str("tuple index out of range".to_owned())),
            Site::NONE,
        ));
        let func = self.generated(vec![Rep::Object(class), Rep::Int], rep, body);
        self.classes.borrow_mut().tuple_indexes.insert(class, func);
        Ok(generated_call(func, vec![value, index], rep, site))
    }

    /// `value`, a tuple or a tuple or `None`, as a value of `rep`, a tuple
    /// of another class or such a tuple or `None`, and `None` when an item
    /// has no conversion. A tuple is covariant, so `(1, 2)` is a value of
    /// `tuple[int | str, int]`, whose class keeps a uniform value in its
    /// first field. The conversion makes a new tuple, so a tuple that may
    /// be a `NamedTuple` has none. A new tuple becomes a new tuple of the
    /// target class, with each field converted, so that the value stays a
    /// new tuple, as `(False, None)` for a `tuple[bool, str | None]` does.
    pub(super) fn convert_tuple(&self, value: Expr, rep: Rep) -> Option<Expr> {
        let from = value.rep();
        let (Some(class), Some(target)) = (from.class(), rep.class()) else {
            return None;
        };
        let plain = self.is_plain_tuple(class) || self.is_new_plain_tuple(&value);
        if !plain || !self.is_tuple_like(target) {
            return None;
        }
        if self.is_tuple(class)
            && self.is_tuple(target)
            && !self.may_be_named(target)
            && let Expr::New { fields, .. } = value
        {
            let reps = self.field_reps(target);
            if reps.len() != fields.len() {
                return None;
            }
            let fields = (fields.into_iter().zip(reps))
                .map(|(field, rep)| self.coerce_item(field, rep))
                .collect::<Option<_>>()?;
            return self.coerce(self.new_tuple(target, fields), rep);
        }
        let func = self.tuple_conversion(class, target)?;
        let converted = |value| quiet_call(func, vec![value], Rep::Object(target));
        match (from, rep) {
            (Rep::Object(_), _) => self.coerce(converted(value), rep),
            (Rep::ObjectOrNone(_), Rep::ObjectOrNone(_)) => {
                let key = (class, target);
                if let Some(&func) = self.classes.borrow().optional_conversions.get(&key) {
                    return Some(quiet_call(func, vec![value], rep));
                }
                let object = Expr::Narrow {
                    value: Box::new(param(0, from)),
                    rep: Rep::Object(class),
                };
                let body = vec![Stmt::Return(Some(Expr::IfElse {
                    cond: Box::new(Expr::IsNone(Box::new(param(0, from)))),
                    then: Box::new(Expr::Widen {
                        value: Box::new(Expr::None),
                        rep,
                    }),
                    else_: Box::new(Expr::Widen {
                        value: Box::new(converted(object)),
                        rep,
                    }),
                }))];
                let func = self.quiet(vec![from], rep, body);
                self.classes
                    .borrow_mut()
                    .optional_conversions
                    .insert(key, func);
                Some(quiet_call(func, vec![value], rep))
            }
            _ => None,
        }
    }

    /// Returns `true` if a tuple of `from`, which may be `None` too,
    /// converts to a value of `rep`, `false` otherwise.
    pub(super) fn converts(&self, rep: Rep, from: Rep) -> bool {
        match (from, rep) {
            (Rep::Object(class), Rep::Object(target) | Rep::ObjectOrNone(target))
            | (Rep::ObjectOrNone(class), Rep::ObjectOrNone(target)) => {
                self.is_plain_tuple(class)
                    && self.is_tuple_like(target)
                    && self.tuple_conversion(class, target).is_some()
            }
            _ => false,
        }
    }

    /// Returns `true` if a tuple of `class` is a tuple and never a
    /// `NamedTuple`, `false` otherwise.
    pub(super) fn is_plain_tuple(&self, class: ClassId) -> bool {
        self.is_tuple_like(class) && !self.may_be_named(class)
    }

    /// Returns `true` if `value` makes a new tuple of a class that is not a
    /// `NamedTuple` in each case, `false` otherwise. Such a tuple is no
    /// `NamedTuple`, even when its class has a `NamedTuple` as a subclass.
    pub(super) fn is_new_plain_tuple(&self, value: &Expr) -> bool {
        match value {
            Expr::Block { value, .. } => self.is_new_plain_tuple(value),
            Expr::IfElse { then, else_, .. } => {
                self.is_new_plain_tuple(then) && self.is_new_plain_tuple(else_)
            }
            Expr::New { class, .. } => self.is_tuple(*class) && !self.is_named_tuple_class(*class),
            _ => false,
        }
    }

    /// Returns `true` if a tuple of `class` may be a `NamedTuple`, `false`
    /// otherwise.
    fn may_be_named(&self, class: ClassId) -> bool {
        self.is_named_tuple_class(class) || self.has_subclass(class)
    }

    /// The function that converts a tuple of `class` to a tuple of
    /// `target`, and `None` when an item has no conversion. A tuple of a
    /// fixed length converts to one of the same length and to the copy of
    /// `Tuple`, and the copy converts to a tuple of a fixed length.
    fn tuple_conversion(&self, class: ClassId, target: ClassId) -> Option<FuncId> {
        if let Some(func) = self.classes.borrow().conversions.get(&(class, target)) {
            return *func;
        }
        let body = match (self.is_tuple(class), self.is_tuple(target)) {
            (true, true) => self.fields_conversion(class, target),
            (true, false) => self
                .items_of_fields(class, self.copy_item(target))
                .map(|items| {
                    let array = self.copy_array(target);
                    vec![Stmt::Return(Some(
                        self.copy_with(target, Expr::Array { array, items }),
                    ))]
                }),
            // A copy of `Tuple` is the one copy, which needs no conversion.
            (false, false) => None,
            (false, true) => self.length_conversion(class, target),
        };
        let func = body.map(|body| {
            let func = self.reserve_quiet(vec![Rep::Object(class)], Rep::Object(target));
            self.define_with(func, false, &[], body);
            func
        });
        self.classes
            .borrow_mut()
            .conversions
            .insert((class, target), func);
        func
    }

    /// The code that converts a tuple of `class` to a tuple of `target`,
    /// both of a fixed length, and `None` when the lengths differ or an
    /// item has no conversion.
    fn fields_conversion(&self, class: ClassId, target: ClassId) -> Option<Vec<Stmt>> {
        let (from, to) = (self.field_reps(class), self.field_reps(target));
        if from.len() != to.len() {
            return None;
        }
        let fields = (0..from.len())
            .zip(&to)
            .map(|(field, to)| self.convert(self.param_field(0, class, field), *to, Site::NONE))
            .collect::<Option<Vec<_>>>()?;
        Some(vec![Stmt::Return(Some(self.new_tuple(target, fields)))])
    }

    /// The code that converts a tuple of `class`, a copy of `Tuple`, to a
    /// tuple of `target`, of a fixed length, and `None` when an item has no
    /// conversion. The checker gives a variable of `tuple[int, ...]` the
    /// type `tuple[int, int]` after `t = (1, 2)`, and a tuple of another
    /// length is a type that does not hold, which stops the program.
    fn length_conversion(&self, class: ClassId, target: ClassId) -> Option<Vec<Stmt>> {
        let item = self.copy_item(class);
        let items = || self.copy_items(param(0, Rep::Object(class)), class);
        let reps = self.field_reps(target);
        let fields = reps
            .iter()
            .enumerate()
            .map(|(i, rep)| {
                let read = || Expr::Item {
                    array: Box::new(items()),
                    index: Box::new(Expr::Int(i32::try_from(i).expect("fewer than 2^31 items"))),
                    rep: item,
                };
                match self.coerce(read(), *rep) {
                    Some(value) => Some(value),
                    None if self.holds(item, *rep) => Some(self.narrow(read(), *rep, Site::NONE)),
                    None => None,
                }
            })
            .collect::<Option<Vec<_>>>()?;
        let len = Expr::Int(i32::try_from(reps.len()).expect("fewer than 2^31 items"));
        Some(vec![
            Stmt::If {
                cond: Expr::Compare(
                    Box::new(Expr::ArrayLen(Box::new(items()))),
                    vec![(CmpOp::Ne, len)],
                ),
                then: vec![self.raise_stmt(
                    Class::Limit,
                    Some(Expr::Str(
                        "the tuple has another length than its type".to_owned(),
                    )),
                    Site::NONE,
                )],
                else_: Vec::new(),
            },
            Stmt::Return(Some(self.new_tuple(target, fields))),
        ])
    }

    /// The items of the parameter 0, a tuple of `class` of a fixed length,
    /// each as a value of `rep`, and `None` when one has no conversion.
    fn items_of_fields(&self, class: ClassId, rep: Rep) -> Option<Vec<Expr>> {
        (0..self.field_count(class))
            .map(|field| self.coerce(self.param_field(0, class, field), rep))
            .collect()
    }

    /// The type of the array of the items of a tuple of `class`, a copy of
    /// `Tuple`.
    fn copy_array(&self, class: ClassId) -> ArrayId {
        self.named_field(class, "items")
            .1
            .array()
            .expect("the items of a copy of Tuple are an array")
    }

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
    fn normalizer(&self, target: ClassId, seen: bool) -> FuncId {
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
                Site::NONE,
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

    /// `isinstance(value, tuple)` for a uniform `value`. The code of the
    /// function waits for a later round, which sees each class of a tuple.
    pub(super) fn tuple_test(&self, value: Expr) -> Expr {
        let found = self.classes.borrow().tuple_test;
        let func = found.unwrap_or_else(|| {
            let func = self.reserve_quiet(vec![Rep::Uniform], Rep::Bool);
            self.classes.borrow_mut().tuple_test = Some(func);
            self.define_later(
                func,
                false,
                |this| this.class_count(),
                |this, count| {
                    let tuples = (0..count)
                        .map(ClassId::new)
                        .filter(|class| this.is_tuple_like(*class))
                        .map(|class| (class, ()));
                    let found = switch(
                        || param(0, Rep::Uniform),
                        tuples,
                        |(), _| vec![Stmt::Return(Some(Expr::Bool(true)))],
                    );
                    Ok(vec![found, Stmt::Return(Some(Expr::Bool(false)))])
                },
            );
            func
        });
        quiet_call(func, vec![value], Rep::Bool)
    }

    /// A function that the compiler writes, as [`Self::generated`] does,
    /// whose code never raises.
    fn quiet(&self, params: Vec<Rep>, ret: Rep, body: Vec<Stmt>) -> FuncId {
        let func = self.reserve_quiet(params, ret);
        self.define(func, false, body);
        func
    }

    /// The comparison `c`, with `ops` and the lowered `operands`, where an
    /// operand is a tuple. A chain compares each pair of operands, and
    /// stops at the first pair that is not true.
    pub(super) fn tuple_compare(
        &self,
        c: &ast::ExprCompare,
        ops: Vec<CmpOp>,
        operands: Vec<(Expr, &ast::Expr)>,
    ) -> Result<Expr, Error> {
        let site = self.site(c.range());
        let operands = (operands.into_iter())
            .map(|(lowered, node)| (lowered, expr_shape(self.model(), node)))
            .collect();
        self.chain(ops, operands, |op, left, right| {
            self.tuple_pair_test(c, op, left, right, site)
        })
    }

    /// `left op right` of the comparison `c` at `site`, where an operand
    /// is a tuple. Two tuples compare item by item. A tuple is equal to no
    /// value of another type, unless the `__eq__` of the value says so,
    /// and a tuple or `None` compares as a uniform value.
    fn tuple_pair_test(
        &self,
        c: &ast::ExprCompare,
        op: CmpOp,
        left: Operand,
        right: Operand,
        site: Site,
    ) -> Result<Expr, Error> {
        // A class of the program other than a tuple has the only `__eq__`
        // that takes a tuple of a fixed length.
        let method = |class| {
            (self.copy_file(class).is_none() && !self.is_tuple(class))
                .then(|| self.eq_method(class, op))
                .flatten()
        };
        let calls = matches!(op, CmpOp::Eq | CmpOp::Ne)
            && [&left, &right]
                .iter()
                .flat_map(|(value, shape)| self.classes_of(value.rep(), || shape.clone()))
                .any(|class| method(class).is_some());
        if calls {
            return self.special_eq(c, op, left, right, site);
        }
        let ((left, _), (right, _)) = (left, right);
        if let (Some(ours), Some(theirs)) = (
            self.tuple_object(left.rep()),
            self.tuple_object(right.rep()),
        ) {
            let func = match op {
                CmpOp::Eq | CmpOp::Ne => self.tuple_eq(ours, theirs)?,
                _ => self.tuple_order(c, ours, theirs, op)?,
            };
            let test = generated_call(func, vec![left, right], Rep::Bool, site);
            return Ok(match op {
                CmpOp::Ne => Expr::Not(Box::new(test)),
                _ => test,
            });
        }
        if !matches!(op, CmpOp::Eq | CmpOp::Ne) {
            // A tuple of a fixed length becomes a tuple of the copy of
            // `Tuple` on the other side.
            let copy = self
                .tuple_copy(left.rep())
                .or_else(|| self.tuple_copy(right.rep()))
                .filter(|_| {
                    [left.rep(), right.rep()]
                        .iter()
                        .all(|rep| matches!(rep, Rep::Object(_)))
                });
            let Some(class) = copy else {
                return Err(unsupported(c, "an order of a tuple and a value of a union"));
            };
            let (Some(left), Some(right)) =
                (self.items_as(left, class), self.items_as(right, class))
            else {
                return Err(unsupported(c, "an order of tuples of two types"));
            };
            return self.copy_order(c, op, left, right, site);
        }
        let uniform = |value| {
            self.coerce(value, Rep::Uniform)
                .expect("a uniform value holds any value")
        };
        Ok(Expr::Compare(
            Box::new(uniform(left)),
            vec![(op, uniform(right))],
        ))
    }

    /// The function that tells whether a tuple of `class` and a tuple of
    /// `other` are equal, as a `bool`. The items compare in order, up to
    /// the first pair that is not equal, and two tuples of different
    /// lengths are not equal.
    pub(super) fn tuple_eq(&self, class: ClassId, other: ClassId) -> Result<FuncId, Error> {
        if let Some(&func) = self.classes.borrow().tuple_eqs.get(&(class, other)) {
            return Ok(func);
        }
        let func = self.reserve(vec![Rep::Object(class), Rep::Object(other)], Rep::Bool);
        self.classes
            .borrow_mut()
            .tuple_eqs
            .insert((class, other), func);
        let (ours, theirs) = (self.field_reps(class), self.field_reps(other));
        let mut same = Expr::Bool(true);
        for field in (0..ours.len().min(theirs.len())).rev() {
            let eq = self.item_eq(
                &|| self.param_field(0, class, field),
                &|| self.param_field(1, other, field),
                Site::NONE,
            )?;
            same = match same {
                Expr::Bool(true) => eq,
                same => Expr::logic(LogicOp::And, eq, same),
            };
        }
        // The items of two tuples of different lengths compare up to the
        // first pair that is not equal, as in `tuplerichcompare`.
        let body = if ours.len() == theirs.len() {
            same
        } else {
            Expr::after(same, Expr::Bool(false))
        };
        self.define(func, false, vec![Stmt::Return(Some(body))]);
        Ok(func)
    }

    /// The function that tells whether `left op right` holds for an order
    /// `op`, a tuple of `class` on the left and a tuple of `other` on the
    /// right, as a `bool`. The first pair of items that are not equal
    /// decides, and the lengths decide when one tuple starts with the
    /// other, as in `tuplerichcompare`. The order of an item comes from
    /// its type, and `node` is the code that refuses an item without one.
    pub(super) fn tuple_order(
        &self,
        node: &impl Ranged,
        class: ClassId,
        other: ClassId,
        op: CmpOp,
    ) -> Result<FuncId, Error> {
        let key = (class, other, op);
        if let Some(&func) = self.classes.borrow().tuple_orders.get(&key) {
            return Ok(func);
        }
        // An item may have the class of its tuple.
        let func = self.reserve(vec![Rep::Object(class), Rep::Object(other)], Rep::Bool);
        self.classes.borrow_mut().tuple_orders.insert(key, func);
        let (ours, theirs) = (self.field_reps(class), self.field_reps(other));
        let mut body = Vec::new();
        for field in 0..ours.len().min(theirs.len()) {
            let left = || self.param_field(0, class, field);
            let right = || self.param_field(1, other, field);
            let order = self.item_order(node, left(), right(), op)?;
            body.push(Stmt::If {
                cond: Expr::Not(Box::new(self.item_eq(&left, &right, Site::NONE)?)),
                then: vec![Stmt::Return(Some(order))],
                else_: Vec::new(),
            });
        }
        let length = |count: usize| Expr::Int(i32::try_from(count).expect("fewer than 2^31 items"));
        body.push(Stmt::Return(Some(Expr::Compare(
            Box::new(length(ours.len())),
            vec![(op, length(theirs.len()))],
        ))));
        self.define(func, false, body);
        Ok(func)
    }

    /// The field at `field` of the parameter `i`, a tuple of `class`.
    fn param_field(&self, i: usize, class: ClassId, field: usize) -> Expr {
        self.field_at(param(i, Rep::Object(class)), class, field)
    }

    /// Whether the items that `ours` and `theirs` read, at the same index
    /// of two tuples, are equal, as a `bool`. Two items that are the same
    /// object are equal without the comparison, as in
    /// `PyObject_RichCompareBool`. A method `__eq__` raises at `site`.
    fn item_eq(&self, ours: Read, theirs: Read, site: Site) -> Result<Expr, Error> {
        let (a, b) = (ours().rep(), theirs().rep());
        if let (Some(class), Some(other)) = (self.tuple_object(a), self.tuple_object(b)) {
            let func = self.tuple_eq(class, other)?;
            return Ok(generated_call(
                func,
                vec![ours(), theirs()],
                Rep::Bool,
                site,
            ));
        }
        if primitive_pair(a, b) {
            return self.primitive_compare(CmpOp::Eq, ours(), theirs());
        }
        // A uniform item may hold an object of any class.
        let shape = |rep| (rep == Rep::Uniform).then(|| object_shape(self.model()));
        let eq = if self.calls_eq((a, || shape(a)), (b, || shape(b)), CmpOp::Eq) {
            self.special_eq(
                &TextRange::default(),
                CmpOp::Eq,
                (ours(), shape(a)),
                (theirs(), shape(b)),
                site,
            )?
        } else {
            let shared: Vec<ClassId> = {
                let theirs = self.dataclasses_in(b, || shape(b));
                let mut shared = self.dataclasses_in(a, || shape(a));
                shared.retain(|class| theirs.contains(class));
                shared
            };
            if !shared.is_empty() {
                self.dataclass_eq(ours(), theirs(), shared, site)?
            } else {
                // Two objects of classes without `__eq__` compare their
                // identity, and the rest compare as uniform values.
                let rep = match self.join(a, b) {
                    Some(rep @ (Rep::Object(_) | Rep::ObjectOrNone(_) | Rep::Func(_)))
                        if !self.holds_tuple(rep) =>
                    {
                        rep
                    }
                    _ => Rep::Uniform,
                };
                let coerce = |value| self.coerce(value, rep).expect("the join holds both values");
                Expr::Compare(
                    Box::new(coerce(ours())),
                    vec![(CmpOp::Eq, coerce(theirs()))],
                )
            }
        };
        let reference = |rep: Rep| rep == Rep::Uniform || rep.class().is_some();
        if !(reference(a) && reference(b) && self.join(a, b).is_some()) {
            return Ok(eq);
        }
        let rep = self.join(a, b).expect("a join");
        let coerce = |value| self.coerce(value, rep).expect("the join holds both values");
        Ok(Expr::logic(
            LogicOp::Or,
            Expr::Is(Box::new(coerce(ours())), Box::new(coerce(theirs()))),
            eq,
        ))
    }

    /// Whether `ours op theirs` holds for an order `op` of two items of
    /// tuples, as a `bool`. A number and a `str` have an order, and an
    /// object takes it from its class, as a list or a tuple does. `node` is
    /// the code that refuses an item of another type.
    fn item_order(
        &self,
        node: &impl Ranged,
        ours: Expr,
        theirs: Expr,
        op: CmpOp,
    ) -> Result<Expr, Error> {
        let (a, b) = (ours.rep(), theirs.rep());
        if let (Some(class), Some(other)) = (self.tuple_object(a), self.tuple_object(b)) {
            let func = self.tuple_order(node, class, other, op)?;
            return Ok(generated_call(
                func,
                vec![ours, theirs],
                Rep::Bool,
                Site::NONE,
            ));
        }
        if primitive_pair(a, b) {
            return self.primitive_compare(op, ours, theirs);
        }
        // A uniform item finds its order by its class when the program runs.
        if a.class().is_some() || b.class().is_some() || a == Rep::Uniform || b == Rep::Uniform {
            return self.special_order(node, op, (ours, None), (theirs, None), Site::NONE);
        }
        Err(unsupported(
            node,
            "an order of tuples with items of this type",
        ))
    }

    /// `ours op theirs` for two numbers or two `str`, which
    /// `primitive_pair` tells apart.
    pub(super) fn primitive_compare(
        &self,
        op: CmpOp,
        ours: Expr,
        theirs: Expr,
    ) -> Result<Expr, Error> {
        let anywhere = TextRange::default();
        let (ours, theirs) = match (ours.rep(), theirs.rep()) {
            (Rep::Str, Rep::Str) => (ours, theirs),
            (Rep::Float, _) | (_, Rep::Float) => (
                float_value(ours, &anywhere)?,
                float_value(theirs, &anywhere)?,
            ),
            _ => (int_of(ours, &anywhere)?, int_of(theirs, &anywhere)?),
        };
        Ok(Expr::Compare(Box::new(ours), vec![(op, theirs)]))
    }

    /// Gives each tuple of a class that the program makes, of a fixed
    /// length or a copy of `Tuple`, the function that tells whether it is
    /// equal to a uniform value, which the `==` of two uniform values
    /// calls. Returns `true` if it gives one, `false` otherwise.
    pub(super) fn declare_tuple_eqs(&self) -> Result<bool, Error> {
        let mut declared = false;
        for class in self.all_classes() {
            let waits = self.is_tuple_like(class) && {
                let classes = self.classes.borrow();
                classes.instantiated.contains(&class) && !classes.uniform_eqs.contains_key(&class)
            };
            if waits {
                let func = self.uniform_tuple_eq(class)?;
                self.classes.borrow_mut().uniform_eqs.insert(class, func);
                declared = true;
            }
        }
        Ok(declared)
    }

    /// The function that tells whether a tuple of `class` is equal to a
    /// uniform value, as a `bool`. A tuple of another class becomes a
    /// `tuple[object, ...]`, as the tuple of `class` does, and the two
    /// compare item by item. A value of another type is not equal.
    fn uniform_tuple_eq(&self, class: ClassId) -> Result<FuncId, Error> {
        let uniforms = self.uniform_copy();
        let own = || param(0, Rep::Object(class));
        let other = || param(1, Rep::Uniform);
        let held = || param(2, Rep::Uniform);
        let same_class = if self.is_tuple(class) {
            let theirs = Expr::AsExact {
                value: Box::new(other()),
                class,
            };
            let eq = self.tuple_eq(class, class)?;
            generated_call(eq, vec![own(), theirs], Rep::Bool, Site::NONE)
        } else {
            let eq = self.method_func(class, "__eq__").expect("Tuple has __eq__");
            generated_call(eq, vec![own(), other()], Rep::Bool, Site::NONE)
        };
        let converted = if class == uniforms {
            own()
        } else {
            let convert = self
                .tuple_conversion(class, uniforms)
                .expect("each item converts to a uniform value");
            quiet_call(convert, vec![own()], Rep::Object(uniforms))
        };
        let eq = self
            .method_func(uniforms, "__eq__")
            .expect("Tuple has __eq__");
        let body = vec![
            if_exact(other, class, |_| vec![Stmt::Return(Some(same_class))]),
            Stmt::Assign {
                targets: vec![Place::Local(VarId::new(2))],
                value: quiet_call(
                    self.normalizer(uniforms, false),
                    vec![other()],
                    Rep::Uniform,
                ),
            },
            if_exact(held, uniforms, |_| {
                vec![Stmt::Return(Some(generated_call(
                    eq,
                    vec![converted, held()],
                    Rep::Bool,
                    Site::NONE,
                )))]
            }),
            Stmt::Return(Some(Expr::Bool(false))),
        ];
        let func = self.reserve(vec![Rep::Object(class), Rep::Uniform], Rep::Bool);
        self.define_with(func, false, &[Rep::Uniform], body);
        Ok(func)
    }

    /// The function that gives `x op y` for an order `op` of two uniform
    /// values, as a uniform value, or `NotImplemented` when one of them is
    /// not a tuple. Each tuple becomes a `tuple[object, ...]`, so the code
    /// has no arm for a pair of classes. `node` is the code that refuses
    /// the order.
    pub(super) fn uniform_order(&self, node: &impl Ranged, op: CmpOp) -> Result<FuncId, Error> {
        if let Some(&func) = self.classes.borrow().uniform_orders.get(&op) {
            return Ok(func);
        }
        let func = self.reserve(vec![Rep::Uniform, Rep::Uniform], Rep::Uniform);
        self.classes.borrow_mut().uniform_orders.insert(op, func);
        let uniforms = self.uniform_copy();
        let held = |i: usize| param(i + 2, Rep::Uniform);
        let normalize = |i: usize| Stmt::Assign {
            targets: vec![Place::Local(VarId::new(i + 2))],
            value: quiet_call(
                self.normalizer(uniforms, false),
                vec![param(i, Rep::Uniform)],
                Rep::Uniform,
            ),
        };
        let tuple = |i: usize| Expr::AsExact {
            value: Box::new(held(i)),
            class: uniforms,
        };
        let order = self.copy_order(node, op, tuple(0), tuple(1), Site::NONE)?;
        let order = self
            .coerce(order, Rep::Uniform)
            .expect("a uniform value holds a bool");
        let both = if_exact(|| held(1), uniforms, |_| vec![Stmt::Return(Some(order))]);
        let body = vec![
            normalize(0),
            if_exact(|| held(0), uniforms, |_| vec![normalize(1), both]),
            Stmt::Return(Some(Expr::NotImplemented)),
        ];
        self.define_with(func, false, &[Rep::Uniform, Rep::Uniform], body);
        Ok(func)
    }

    /// The type of the value of `a`, an augmented assignment, when its
    /// operator is the one of a tuple, and `None` otherwise.
    pub(super) fn augmented_tuple(&self, a: &ast::StmtAugAssign) -> Option<Shape> {
        tuple_result(
            a.op,
            self.tuple_shape(&a.target),
            self.tuple_shape(&a.value),
        )
    }

    /// Returns `true` if `rep` holds tuples, which may be `None` too,
    /// `false` otherwise.
    pub(super) fn holds_tuple(&self, rep: Rep) -> bool {
        rep.class().is_some_and(|class| self.is_tuple(class))
    }

    /// The length of `operand`, a tuple of `class`, which runs.
    pub(super) fn tuple_len(&self, operand: Expr, class: ClassId) -> Expr {
        let count = self.field_count(class);
        Expr::after(
            operand,
            Expr::Int(i32::try_from(count).expect("fewer than 2^31 items")),
        )
    }

    /// `tuple()`, the empty tuple, or `tuple(x)`, a new tuple of the items
    /// of the iterable `x`. A tuple that is never a `NamedTuple` gives
    /// itself, as CPython does for an exact `tuple`. The checker gives the
    /// call a fixed length when it knows the length, as for a `str` literal.
    pub(super) fn tuple_builtin(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let rep = self
            .rep_of(expr_shape(self.model(), call))
            .ok_or_else(|| unsupported(call, "a tuple of this type"))?;
        let arg = match (&call.arguments.args[..], &call.arguments.keywords[..]) {
            ([], []) => {
                let class = self
                    .tuple_object(rep)
                    .ok_or_else(|| unsupported(call, "a tuple of this type"))?;
                return Ok(self.new_tuple(class, Vec::new()));
            }
            ([arg], []) if !arg.is_starred_expr() => arg,
            _ => return Err(unsupported(call, "a call of tuple with these arguments")),
        };
        let value = self.expr(arg)?;
        let value = match value.rep() {
            Rep::Object(class) if self.is_plain_tuple(class) => value,
            rep if self.list_class(rep).is_some() => {
                self.module_call(call, "tuple", "list_tuple", vec![value])?
            }
            _ => {
                let it = self.iter_hinted(arg, value, self.site(arg.range()))?;
                self.module_call(call, "tuple", "tuple_of", vec![it])?
            }
        };
        self.coerce(value, rep)
            .ok_or_else(|| unsupported(call, "a tuple of this type"))
    }
}

/// Returns `true` if `expr` is a number or a `bool` in the text, which
/// runs no code, `false` otherwise.
pub(super) fn is_literal(expr: &ast::Expr) -> bool {
    match expr {
        ast::Expr::NumberLiteral(_) | ast::Expr::BooleanLiteral(_) => true,
        ast::Expr::UnaryOp(ast::ExprUnaryOp {
            op: ast::UnaryOp::USub,
            operand,
            ..
        }) => matches!(&**operand, ast::Expr::NumberLiteral(_)),
        _ => false,
    }
}

/// The fields that `[start:stop:step]` takes of a tuple of `count` items,
/// in order, as `PySlice_AdjustIndices` gives them, and `None` for a step
/// of 0, which raises.
fn slice_fields(
    count: usize,
    start: Option<i64>,
    stop: Option<i64>,
    step: Option<i64>,
) -> Option<Vec<usize>> {
    let n = i64::try_from(count).expect("fewer than 2^63 items");
    let step = step.unwrap_or(1);
    if step == 0 {
        return None;
    }
    let adjust = |bound: i64, low: i64, high: i64| {
        let bound = if bound < 0 { bound + n } else { bound };
        bound.clamp(low, high)
    };
    let (start, stop) = if step > 0 {
        (
            start.map_or(0, |start| adjust(start, 0, n)),
            stop.map_or(n, |stop| adjust(stop, 0, n)),
        )
    } else {
        (
            start.map_or(n - 1, |start| adjust(start, -1, n - 1)),
            stop.map_or(-1, |stop| adjust(stop, -1, n - 1)),
        )
    };
    let mut fields = Vec::new();
    let mut i = start;
    while (step > 0 && i < stop) || (step < 0 && i > stop) {
        fields.push(usize::try_from(i).expect("an index in range"));
        i += step;
    }
    Some(fields)
}

/// The type of each item of a tuple of `shape`, and `None` for a type of
/// another kind.
fn tuple_items(shape: Shape) -> Option<Vec<Shape>> {
    match shape {
        Shape::Tuple(items) => Some(items),
        Shape::TupleOf(item) => Some(vec![*item]),
        _ => None,
    }
}

/// The type of `left op right`, of an operand of the type `left` and one
/// of the type `right`, where an operand is a tuple, as the checker gives
/// it, and `None` for an operator of other types. `+` of two tuples of a
/// fixed length has a fixed length too, and so has `() * n`.
fn tuple_result(op: ast::Operator, left: Option<Shape>, right: Option<Shape>) -> Option<Shape> {
    match (op, left?, right?) {
        (ast::Operator::Add, Shape::Tuple(a), Shape::Tuple(b)) => {
            Some(Shape::Tuple([a, b].concat()))
        }
        (ast::Operator::Add, a, b) => {
            let items = [tuple_items(a)?, tuple_items(b)?].concat();
            Some(Shape::TupleOf(Box::new(Shape::Union(items))))
        }
        (ast::Operator::Mult, Shape::Tuple(items), _)
        | (ast::Operator::Mult, _, Shape::Tuple(items))
            if items.is_empty() =>
        {
            Some(Shape::Tuple(Vec::new()))
        }
        (ast::Operator::Mult, shape @ (Shape::Tuple(_) | Shape::TupleOf(_)), _)
        | (ast::Operator::Mult, _, shape @ (Shape::Tuple(_) | Shape::TupleOf(_))) => {
            Some(Shape::TupleOf(Box::new(Shape::Union(tuple_items(shape)?))))
        }
        _ => None,
    }
}

/// Returns `true` if items of `a` and `b` are two numbers or two `str`,
/// which `primitive_compare` compares, `false` otherwise.
fn primitive_pair(a: Rep, b: Rep) -> bool {
    let number = |rep| matches!(rep, Rep::Int | Rep::Bool | Rep::Float);
    (number(a) && number(b)) || (a == Rep::Str && b == Rep::Str)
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
