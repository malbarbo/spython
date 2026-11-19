//! The tuples of a fixed length, each an object of a class that the
//! compiler makes for the reps of its items.

use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange};
use ty_python_semantic::types::KnownClass;
use ty_python_semantic::types::lowering::{ClassId as CheckerClass, Shape, expr_shape};

use super::class::{Kind, generated_call, param};
use super::expr::float_value;
use super::{Lowering, read, unsupported};
use crate::Error;
use crate::cpython::Class;
use crate::ir::{ClassId, CmpOp, Expr, FuncId, LogicOp, Place, Rep, Site, Stmt, VarId};

/// A lowered value that generated code reads more than once, as a field
/// of a parameter.
type Read<'r> = &'r dyn Fn() -> Expr;

impl Lowering<'_, '_> {
    /// The class of the tuple that `rep` holds, and `None` for a rep of
    /// another type or one that may hold `None` too.
    pub(super) fn tuple_object(&self, rep: Rep) -> Option<ClassId> {
        match rep {
            Rep::Object(class) if self.is_tuple(class) => Some(class),
            _ => None,
        }
    }

    /// A literal of a tuple, whose items run in order.
    pub(super) fn tuple(&self, expr: &ast::Expr, tuple: &ast::ExprTuple) -> Result<Expr, Error> {
        let rep = self.rep_of(expr_shape(self.model(), expr));
        let Some(class) = rep.and_then(|rep| self.tuple_object(rep)) else {
            return Err(unsupported(tuple, "a tuple of this type"));
        };
        let reps = self.field_reps(class);
        let fields = tuple
            .elts
            .iter()
            .zip(reps)
            .map(|(elt, rep)| self.literal_item(elt, rep))
            .collect::<Result<_, _>>()?;
        Ok(self.new_tuple(class, fields))
    }

    /// A new tuple of `class` with the values of `fields`, which run in
    /// order.
    pub(super) fn new_tuple(&self, class: ClassId, fields: Vec<Expr>) -> Expr {
        self.classes.borrow_mut().instantiated.insert(class);
        Expr::New { class, fields }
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

    /// The item of `value`, a tuple of `class`, at the index of `sub`. An
    /// index that the checker knows reads the field, and another one calls
    /// a function that picks it.
    pub(super) fn tuple_item(
        &self,
        sub: &ast::ExprSubscript,
        value: Expr,
        class: ClassId,
    ) -> Result<Expr, Error> {
        if let ast::Expr::Slice(_) = &*sub.slice {
            return Err(unsupported(sub, "a slice of a tuple"));
        }
        let count = self.field_reps(class).len();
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
        let rep = *self
            .field_reps(class)
            .get(field as usize)
            .expect("a field in range");
        let item = Expr::Field {
            object: Box::new(object),
            class,
            field,
            rep,
        };
        if stmts.is_empty() {
            return Ok(item);
        }
        Ok(Expr::Block {
            stmts,
            value: Box::new(item),
        })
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
        let count = i32::try_from(reps.len()).expect("fewer than 2^31 items");
        let object = || param(0, Rep::Object(class));
        let mut body: Vec<Stmt> = reps
            .iter()
            .enumerate()
            .map(|(field, item)| {
                let at = i32::try_from(field).expect("fewer than 2^31 items");
                let is = |i: i32| {
                    Expr::Compare(
                        Box::new(param(1, Rep::Int)),
                        vec![(CmpOp::Eq, Expr::Int(i))],
                    )
                };
                let field = u32::try_from(field).expect("fewer than 2^32 items");
                let item = Expr::Field {
                    object: Box::new(object()),
                    class,
                    field,
                    rep: *item,
                };
                Stmt::If {
                    cond: Expr::logic(LogicOp::Or, is(at), is(at - count)),
                    then: vec![Stmt::Return(Some(
                        self.coerce(item, rep).expect("the join holds each item"),
                    ))],
                    else_: Vec::new(),
                }
            })
            .collect();
        body.push(out_of_range(Site::NONE));
        let func = self.generated(vec![Rep::Object(class), Rep::Int], rep, body);
        Ok(generated_call(func, vec![value, index], rep, site))
    }

    /// `value`, a tuple or a tuple or `None`, as a value of `rep`, a tuple
    /// of another class or such a tuple or `None`, and `None` when an item
    /// has no conversion. A tuple is covariant, so `(1, 2)` is a value of
    /// `tuple[int | str, int]`, whose class keeps a uniform value in its
    /// first field. The conversion makes a new tuple.
    pub(super) fn convert_tuple(&self, value: Expr, rep: Rep) -> Option<Expr> {
        let from = value.rep();
        let (Some(class), Some(target)) = (from.class(), rep.class()) else {
            return None;
        };
        if !self.is_tuple(class) || !self.is_tuple(target) {
            return None;
        }
        let func = self.tuple_conversion(class, target)?;
        let converted = |value| quiet_call(func, vec![value], Rep::Object(target));
        match (from, rep) {
            (Rep::Object(_), _) => self.coerce(converted(value), rep),
            (Rep::ObjectOrNone(_), Rep::ObjectOrNone(_)) => {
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
                self.is_tuple(class)
                    && self.is_tuple(target)
                    && self.tuple_conversion(class, target).is_some()
            }
            _ => false,
        }
    }

    /// The function that converts a tuple of `class` to a tuple of
    /// `target`, with the same length, and `None` when an item has no
    /// conversion.
    fn tuple_conversion(&self, class: ClassId, target: ClassId) -> Option<FuncId> {
        if let Some(func) = self.classes.borrow().conversions.get(&(class, target)) {
            return *func;
        }
        let (from, to) = (self.field_reps(class), self.field_reps(target));
        let fields = if from.len() == to.len() {
            from.iter()
                .zip(&to)
                .enumerate()
                .map(|(field, (from, to))| {
                    let field = u32::try_from(field).expect("fewer than 2^32 items");
                    let item = Expr::Field {
                        object: Box::new(param(0, Rep::Object(class))),
                        class,
                        field,
                        rep: *from,
                    };
                    self.coerce(item, *to)
                })
                .collect::<Option<Vec<_>>>()
        } else {
            None
        };
        let func = fields.map(|fields| {
            let body = vec![Stmt::Return(Some(self.new_tuple(target, fields)))];
            self.quiet(vec![Rep::Object(class)], Rep::Object(target), body)
        });
        self.classes
            .borrow_mut()
            .conversions
            .insert((class, target), func);
        func
    }

    /// `value`, a uniform value, as a value of `rep`, the type that the
    /// checker narrows it to. A tuple of another class whose type the
    /// checker takes for the type of `rep` becomes a tuple of the class of
    /// `rep` first.
    pub(super) fn narrow(&self, value: Expr, rep: Rep) -> Expr {
        let value = match rep.class() {
            Some(target) if value.rep() == Rep::Uniform && self.is_tuple(target) => {
                let func = self.normalizer(target);
                quiet_call(func, vec![value], Rep::Uniform)
            }
            _ => value,
        };
        Expr::Narrow {
            value: Box::new(value),
            rep,
        }
    }

    /// The function that gives a uniform value back, with a tuple of a
    /// class that converts to `target` as a tuple of `target`. Its code
    /// waits for [`Self::define_normalizers`].
    fn normalizer(&self, target: ClassId) -> FuncId {
        let found = self
            .classes
            .borrow()
            .normalizers
            .iter()
            .find(|(class, ..)| *class == target)
            .map(|(_, func, _)| *func);
        found.unwrap_or_else(|| {
            let defaults = vec![None];
            let func = self.reserve_with(vec![Rep::Uniform], Rep::Uniform, defaults, false);
            let mut classes = self.classes.borrow_mut();
            classes.normalizers.push((target, func, 0));
            func
        })
    }

    /// Gives each function of [`Self::normalizer`] the code for the classes
    /// of the program, once more for a function whose code knows fewer
    /// classes than there are. Returns `true` if it gives code, `false`
    /// otherwise.
    pub(super) fn define_normalizers(&self) -> bool {
        let mut defined = false;
        let mut i = 0;
        loop {
            let count = self.classes.borrow().list.len();
            let next = self.classes.borrow().normalizers.get(i).copied();
            let Some((target, func, known)) = next else {
                break;
            };
            i += 1;
            if known == count {
                continue;
            }
            let uniform = || param(0, Rep::Uniform);
            let mut body = vec![Stmt::If {
                cond: Expr::IsExact {
                    value: Box::new(uniform()),
                    class: target,
                },
                then: vec![Stmt::Return(Some(uniform()))],
                else_: Vec::new(),
            }];
            for class in (0..count).map(ClassId::new) {
                if class == target || !self.is_tuple(class) {
                    continue;
                }
                let Some(convert) = self.tuple_conversion(class, target) else {
                    continue;
                };
                let object = Expr::AsExact {
                    value: Box::new(uniform()),
                    class,
                };
                let converted = quiet_call(convert, vec![object], Rep::Object(target));
                body.push(Stmt::If {
                    cond: Expr::IsExact {
                        value: Box::new(uniform()),
                        class,
                    },
                    then: vec![Stmt::Return(Some(Expr::Widen {
                        value: Box::new(converted),
                        rep: Rep::Uniform,
                    }))],
                    else_: Vec::new(),
                });
            }
            body.push(Stmt::Return(Some(uniform())));
            self.define(func, false, body);
            let mut classes = self.classes.borrow_mut();
            let entry = classes.normalizers.get_mut(i - 1).expect("a normalizer");
            entry.2 = count;
            defined = true;
        }
        defined
    }

    /// A function that the compiler writes, as [`Self::generated`] does,
    /// whose code never raises.
    fn quiet(&self, params: Vec<Rep>, ret: Rep, body: Vec<Stmt>) -> FuncId {
        let defaults = params.iter().map(|_| None).collect();
        let func = self.reserve_with(params, ret, defaults, false);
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
        operands: Vec<Expr>,
    ) -> Result<Expr, Error> {
        let site = self.site(c.range());
        let mut operands = operands.into_iter();
        let first = operands.next().expect("a comparison has a first operand");
        if let [op] = *ops {
            let right = operands.next().expect("a comparison has a second operand");
            return self.tuple_pair_test(c, op, first, right, site);
        }
        let mut links = Vec::new();
        let mut rep = first.rep();
        for (op, operand) in ops.into_iter().zip(operands) {
            let left = Expr::ChainLeft(rep);
            let right = Expr::ChainRight(operand.rep());
            rep = operand.rep();
            links.push((operand, self.tuple_pair_test(c, op, left, right, site)?));
        }
        Ok(Expr::Chain {
            first: Box::new(first),
            links,
        })
    }

    /// `left op right` of the comparison `c` at `site`, where an operand
    /// is a tuple. Two tuples compare item by item. A tuple is equal to no
    /// value of another type, and a tuple or `None` compares as a uniform
    /// value.
    fn tuple_pair_test(
        &self,
        c: &ast::ExprCompare,
        op: CmpOp,
        left: Expr,
        right: Expr,
        site: Site,
    ) -> Result<Expr, Error> {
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
            return Err(unsupported(c, "an order of a tuple and a value of a union"));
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
    /// `other` are equal, as a `bool`. Two tuples of different lengths are
    /// not, and the items of two tuples of the same length compare in
    /// order, up to the first pair that is not equal.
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
        let body = if ours.len() == theirs.len() {
            let mut same = Expr::Bool(true);
            for field in (0..ours.len()).rev() {
                let field = u32::try_from(field).expect("fewer than 2^32 items");
                let eq = self.item_eq(&|| self.param_field(0, class, field), &|| {
                    self.param_field(1, other, field)
                })?;
                same = match same {
                    Expr::Bool(true) => eq,
                    same => Expr::logic(LogicOp::And, eq, same),
                };
            }
            same
        } else {
            Expr::Bool(false)
        };
        self.define(func, false, vec![Stmt::Return(Some(body))]);
        Ok(func)
    }

    /// The function that tells whether `left op right` holds for an order
    /// `op`, a tuple of `class` on the left and a tuple of `other` on the
    /// right, as a `bool`. The first pair of items that are not equal
    /// decides, and the lengths decide when one tuple starts with the
    /// other, as in `tuplerichcompare`. The order of an item comes from
    /// its type, and `c` is the comparison that refuses an item without
    /// one.
    fn tuple_order(
        &self,
        c: &ast::ExprCompare,
        class: ClassId,
        other: ClassId,
        op: CmpOp,
    ) -> Result<FuncId, Error> {
        let key = (class, other, op);
        if let Some(&func) = self.classes.borrow().tuple_orders.get(&key) {
            return Ok(func);
        }
        let (ours, theirs) = (self.field_reps(class), self.field_reps(other));
        let mut body = Vec::new();
        for field in 0..ours.len().min(theirs.len()) {
            let field = u32::try_from(field).expect("fewer than 2^32 items");
            let left = || self.param_field(0, class, field);
            let right = || self.param_field(1, other, field);
            let order = self.item_order(c, left(), right(), op)?;
            body.push(Stmt::If {
                cond: Expr::Not(Box::new(self.item_eq(&left, &right)?)),
                then: vec![Stmt::Return(Some(order))],
                else_: Vec::new(),
            });
        }
        let length = |count: usize| Expr::Int(i32::try_from(count).expect("fewer than 2^31 items"));
        body.push(Stmt::Return(Some(Expr::Compare(
            Box::new(length(ours.len())),
            vec![(op, length(theirs.len()))],
        ))));
        let params = vec![Rep::Object(class), Rep::Object(other)];
        let func = self.generated(params, Rep::Bool, body);
        self.classes.borrow_mut().tuple_orders.insert(key, func);
        Ok(func)
    }

    /// The field at `field` of the parameter `i`, a tuple of `class`.
    fn param_field(&self, i: usize, class: ClassId, field: u32) -> Expr {
        let rep = *self
            .field_reps(class)
            .get(field as usize)
            .expect("a field of the class");
        Expr::Field {
            object: Box::new(param(i, Rep::Object(class))),
            class,
            field,
            rep,
        }
    }

    /// Whether the items that `ours` and `theirs` read, at the same index
    /// of two tuples, are equal, as a `bool`. Two items that are the same
    /// object are equal without the comparison, as in
    /// `PyObject_RichCompareBool`.
    fn item_eq(&self, ours: Read, theirs: Read) -> Result<Expr, Error> {
        let (a, b) = (ours().rep(), theirs().rep());
        if let (Some(class), Some(other)) = (self.tuple_object(a), self.tuple_object(b)) {
            let func = self.tuple_eq(class, other)?;
            return Ok(generated_call(
                func,
                vec![ours(), theirs()],
                Rep::Bool,
                Site::NONE,
            ));
        }
        let number = |rep| matches!(rep, Rep::Int | Rep::Bool | Rep::Float);
        let anywhere = TextRange::default();
        if number(a) && number(b) {
            return Ok(if a == Rep::Float || b == Rep::Float {
                Expr::Compare(
                    Box::new(float_value(ours(), &anywhere)?),
                    vec![(CmpOp::Eq, float_value(theirs(), &anywhere)?)],
                )
            } else {
                Expr::Compare(
                    Box::new(self.int_value(ours(), &anywhere)?),
                    vec![(CmpOp::Eq, self.int_value(theirs(), &anywhere)?)],
                )
            });
        }
        if a == Rep::Str && b == Rep::Str {
            return Ok(Expr::Compare(Box::new(ours()), vec![(CmpOp::Eq, theirs())]));
        }
        // A uniform item may hold an object of any class.
        let shape = |rep| (rep == Rep::Uniform).then(|| self.object_shape());
        let eq = if self.calls_eq((a, || shape(a)), (b, || shape(b)), CmpOp::Eq) {
            self.special_eq(
                CmpOp::Eq,
                (ours(), shape(a)),
                (theirs(), shape(b)),
                Site::NONE,
            )?
        } else {
            let shared: Vec<ClassId> = {
                let theirs = self.dataclasses_in(b, || shape(b));
                let mut shared = self.dataclasses_in(a, || shape(a));
                shared.retain(|class| theirs.contains(class));
                shared
            };
            if !shared.is_empty() {
                self.dataclass_eq(ours(), theirs(), shared, Site::NONE)?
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
    /// tuples, as a `bool`. A number, a `str` and a tuple have an order,
    /// and `c` is the comparison that refuses an item of another type.
    fn item_order(
        &self,
        c: &ast::ExprCompare,
        ours: Expr,
        theirs: Expr,
        op: CmpOp,
    ) -> Result<Expr, Error> {
        let (a, b) = (ours.rep(), theirs.rep());
        if let (Some(class), Some(other)) = (self.tuple_object(a), self.tuple_object(b)) {
            let func = self.tuple_order(c, class, other, op)?;
            return Ok(generated_call(
                func,
                vec![ours, theirs],
                Rep::Bool,
                Site::NONE,
            ));
        }
        let number = |rep| matches!(rep, Rep::Int | Rep::Bool | Rep::Float);
        let anywhere = TextRange::default();
        if number(a) && number(b) {
            return Ok(if a == Rep::Float || b == Rep::Float {
                Expr::Compare(
                    Box::new(float_value(ours, &anywhere)?),
                    vec![(op, float_value(theirs, &anywhere)?)],
                )
            } else {
                Expr::Compare(
                    Box::new(self.int_value(ours, &anywhere)?),
                    vec![(op, self.int_value(theirs, &anywhere)?)],
                )
            });
        }
        if a == Rep::Str && b == Rep::Str {
            return Ok(Expr::Compare(Box::new(ours), vec![(op, theirs)]));
        }
        Err(unsupported(c, "an order of tuples with items of this type"))
    }

    /// Gives each tuple of a class that the program makes the function
    /// that tells whether it is equal to a uniform value, which the `==` of
    /// two uniform values calls. Returns `true` if it gives one, `false`
    /// otherwise.
    pub(super) fn declare_tuple_eqs(&self) -> Result<bool, Error> {
        let mut declared = false;
        for class in self.all_classes() {
            let waits = {
                let classes = self.classes.borrow();
                classes.get(class).kind == Kind::Tuple
                    && classes.instantiated.contains(&class)
                    && !classes.uniform_eqs.contains_key(&class)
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
    /// uniform value, as a `bool`. A tuple of another class with the same
    /// length becomes a tuple of uniform items, as the tuple of `class`
    /// does, and the two compare item by item. A value of another type is
    /// not equal.
    fn uniform_tuple_eq(&self, class: ClassId) -> Result<FuncId, Error> {
        let count = self.field_reps(class).len();
        let uniforms = self.tuple_class(vec![Rep::Uniform; count]);
        let other = || param(1, Rep::Uniform);
        let normalized = Place::Local(VarId::new(2));
        let held = || param(2, Rep::Uniform);
        let ours = Expr::AsExact {
            value: Box::new(other()),
            class,
        };
        let theirs = Expr::AsExact {
            value: Box::new(held()),
            class: uniforms,
        };
        let own = param(0, Rep::Object(class));
        let converted = if class == uniforms {
            own
        } else {
            let convert = self
                .tuple_conversion(class, uniforms)
                .expect("each item converts to a uniform value");
            quiet_call(convert, vec![own], Rep::Object(uniforms))
        };
        let body = vec![
            Stmt::If {
                cond: Expr::IsExact {
                    value: Box::new(other()),
                    class,
                },
                then: vec![Stmt::Return(Some(generated_call(
                    self.tuple_eq(class, class)?,
                    vec![param(0, Rep::Object(class)), ours],
                    Rep::Bool,
                    Site::NONE,
                )))],
                else_: Vec::new(),
            },
            Stmt::Assign {
                targets: vec![normalized],
                value: quiet_call(self.normalizer(uniforms), vec![other()], Rep::Uniform),
            },
            Stmt::If {
                cond: Expr::IsExact {
                    value: Box::new(held()),
                    class: uniforms,
                },
                then: vec![Stmt::Return(Some(generated_call(
                    self.tuple_eq(uniforms, uniforms)?,
                    vec![converted, theirs],
                    Rep::Bool,
                    Site::NONE,
                )))],
                else_: Vec::new(),
            },
            Stmt::Return(Some(Expr::Bool(false))),
        ];
        let func = self.reserve(vec![Rep::Object(class), Rep::Uniform], Rep::Bool);
        self.define_with(func, false, &[Rep::Uniform], body);
        Ok(func)
    }

    /// Returns `true` if `rep` holds tuples, which may be `None` too,
    /// `false` otherwise.
    pub(super) fn holds_tuple(&self, rep: Rep) -> bool {
        rep.class().is_some_and(|class| self.is_tuple(class))
    }

    /// The type `object`. The lowering knows a class of the checker by its
    /// known class, so the file and the range of this one are any.
    fn object_shape(&self) -> Shape {
        let object = CheckerClass {
            file: self.unit.get().file,
            range: TextRange::default(),
            name: "object".to_owned(),
            known: Some(KnownClass::Object),
        };
        Shape::Instance(object, Vec::new())
    }

    /// The length of `operand`, a tuple of `class`, which runs.
    pub(super) fn tuple_len(&self, operand: Expr, class: ClassId) -> Expr {
        let count = self.field_reps(class).len();
        Expr::Block {
            stmts: vec![Stmt::Expr(operand)],
            value: Box::new(Expr::Int(
                i32::try_from(count).expect("fewer than 2^31 items"),
            )),
        }
    }
}

/// Returns `true` if `index` is a number or a `bool` in the text, which
/// runs no code, `false` otherwise.
fn is_literal(index: &ast::Expr) -> bool {
    match index {
        ast::Expr::NumberLiteral(_) | ast::Expr::BooleanLiteral(_) => true,
        ast::Expr::UnaryOp(ast::ExprUnaryOp {
            op: ast::UnaryOp::USub,
            operand,
            ..
        }) => matches!(&**operand, ast::Expr::NumberLiteral(_)),
        _ => false,
    }
}

/// The `IndexError` of an index out of the range of a tuple, at `site`.
fn out_of_range(site: Site) -> Stmt {
    Stmt::Raise {
        class: Class::IndexError,
        arg: Some(Expr::Str("tuple index out of range".to_owned())),
        site,
    }
}

/// The call of `func`, a function that never raises, with `args`.
fn quiet_call(func: FuncId, args: Vec<Expr>, rep: Rep) -> Expr {
    Expr::Call {
        func,
        args,
        order: None,
        rep,
        site: None,
        check: None,
    }
}
