//! Expressions and their operators.

use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange};
use ty_python_semantic::HasType;

use super::class_value::TYPE_FIELDS;
use super::flow::{constant_truth, live_operands};
use super::operators::{INT_MAX, INT_MIN, bit_op};
use super::set::SetUse;
use super::shapes::{Shape, expr_shape};
use super::structural::{Kind, Method};
use super::subscript::index_nodes;
use super::{Lowering, unsupported};
use crate::Error;
use crate::ir::{ClassId, Expr, LogicOp, Rep, Site};

impl<'a> Lowering<'a, '_> {
    /// The truth of `expr` as a `bool`, where only the truth matters, as
    /// in a condition. The truth of `a and b` is the truth of `a` and the
    /// truth of `b`, so `a` and `b` may have two types.
    pub(super) fn truth_of(&self, expr: &ast::Expr) -> Result<Expr, Error> {
        match expr {
            ast::Expr::BoolOp(b) => self.bool_op(b, Self::truth_of),
            ast::Expr::UnaryOp(ast::ExprUnaryOp {
                op: ast::UnaryOp::Not,
                operand,
                ..
            }) => Ok(Expr::Not(Box::new(self.truth_of(operand)?))),
            _ => self.truth(self.expr(expr)?, expr, expr),
        }
    }

    /// The truth of the value of `expr` at `site`, as a `bool`, which
    /// `bool(expr)` and `not expr` outside a condition take. `a and b`
    /// gives `a` when `a` is false, and the truth of `a` runs again on that
    /// value, as in CPython.
    pub(super) fn value_truth(&self, expr: &ast::Expr, site: &impl Ranged) -> Result<Expr, Error> {
        let ast::Expr::BoolOp(b) = expr else {
            return self.truth(self.expr(expr)?, expr, site);
        };
        let op = logic_op(b.op);
        let (last, init) = (live_operands(b).split_last()).expect("a bool operator has operands");
        init.iter()
            .rev()
            .try_fold(self.value_truth(last, site)?, |right, left| {
                let lowered = self.expr(left)?;
                let from = lowered.rep();
                Ok(Expr::Logic {
                    op,
                    left: Box::new(lowered),
                    test: Box::new(self.truth(Expr::LogicLeft(from), left, b)?),
                    value: Box::new(self.truth(Expr::LogicLeft(from), left, site)?),
                    right: Box::new(right),
                })
            })
    }

    /// The truth of `lowered`, the value of `operand`, at `node`, as a
    /// `bool`.
    pub(super) fn truth(
        &self,
        lowered: Expr,
        operand: &ast::Expr,
        node: &impl Ranged,
    ) -> Result<Expr, Error> {
        self.truth_of_shape(lowered, node, || expr_shape(self.model(), operand))
    }

    /// The truth of `lowered`, a value of `shape`, at `node`, as a `bool`.
    pub(super) fn truth_of_shape(
        &self,
        lowered: Expr,
        node: &impl Ranged,
        shape: impl FnOnce() -> Option<Shape>,
    ) -> Result<Expr, Error> {
        match self.special_truth(node, lowered, shape)? {
            Ok(truth) => Ok(truth),
            Err(lowered) => truth(lowered, node),
        }
    }

    /// `and` or `or` where only the truth matters, with each operand
    /// lowered by `operand` to a `bool`.
    fn bool_op(
        &self,
        b: &ast::ExprBoolOp,
        operand: impl Fn(&Self, &ast::Expr) -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        let op = logic_op(b.op);
        let (first, rest) = (live_operands(b).split_first()).expect("a bool operator has operands");
        let first = operand(self, first)?;
        rest.iter().try_fold(first, |left, right| {
            Ok(Expr::logic(op, left, operand(self, right)?))
        })
    }

    /// `b`, the `and` or `or` of `expr`, as a value, which is one of the
    /// operands. The result has the type that the checker gives `expr`.
    fn bool_value(&self, expr: &ast::Expr, b: &ast::ExprBoolOp) -> Result<Expr, Error> {
        let op = logic_op(b.op);
        let (last, init) = (live_operands(b).split_last()).expect("a bool operator has operands");
        // `a and b and c` is `a and (b and c)`, which takes the truth of
        // each operand once, as CPython does.
        let value = init
            .iter()
            .rev()
            .try_fold(self.expr(last)?, |right, left| {
                self.logic_value(b, op, (self.expr(left)?, left), right)
            })?;
        let rep = value.rep();
        match self.rep_of(expr_shape(self.model(), expr)) {
            Some(narrowed) if narrowed != rep && self.holds(rep, narrowed) => {
                Ok(self.narrow(value, narrowed, self.site(expr.range())))
            }
            _ => Ok(value),
        }
    }

    /// `left op right` at `b`, where `left` comes with its node, whose
    /// result holds the left value and the right one. The left value that
    /// `or` gives is true, so it is not `None`.
    fn logic_value(
        &self,
        b: &ast::ExprBoolOp,
        op: LogicOp,
        (left, left_node): (Expr, &ast::Expr),
        right: Expr,
    ) -> Result<Expr, Error> {
        let from = left.rep();
        let picked = match (op, from) {
            (LogicOp::Or, Rep::StrOrNone) => Rep::Str,
            (LogicOp::Or, Rep::ObjectOrNone(class)) => Rep::Object(class),
            _ => from,
        };
        let rep = self
            .join(picked, right.rep())
            .ok_or_else(|| unsupported(b, "operands of two types"))?;
        let value = if picked == from {
            Expr::LogicLeft(from)
        } else {
            Expr::Narrow {
                value: Box::new(Expr::LogicLeft(from)),
                rep: picked,
            }
        };
        let (Some(value), Some(right)) = (self.coerce(value, rep), self.coerce(right, rep)) else {
            return Err(unsupported(b, "operands of two types"));
        };
        Ok(Expr::Logic {
            op,
            left: Box::new(left),
            test: Box::new(self.truth(Expr::LogicLeft(from), left_node, b)?),
            value: Box::new(value),
            right: Box::new(right),
        })
    }

    pub(super) fn expr(&self, expr: &ast::Expr) -> Result<Expr, Error> {
        self.expr_by(expr, || self.lower_expr(expr))
    }

    /// The value of `expr`, which `lower` gives, as [`Self::expr`] gives it.
    pub(super) fn expr_by(
        &self,
        expr: &ast::Expr,
        lower: impl FnOnce() -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        let outer = (!self.in_prelude()).then(|| {
            let node = (self.context.unit.get(), expr.range());
            self.context.program_node.replace(Some(node))
        });
        let lowered = lower();
        if let Some(outer) = outer {
            self.context.program_node.set(outer);
        }
        let value = self.at_node(expr, lowered)?;
        Ok(self.read_as_checked(expr, value))
    }

    /// `value`, the value of `expr`, as a value of the rep of the type that
    /// the checker gives `expr`. A generic of the prelude gives a uniform
    /// value for each value of a type variable, and an overload of the
    /// prelude gives a value of the type of its implementation.
    pub(super) fn read_as_checked(&self, expr: &ast::Expr, value: Expr) -> Expr {
        // A member of an `IntEnum` or of a `StrEnum` and `self` in one of
        // its methods are objects of the class, and the program reads them
        // as `int`s and `str`s.
        let rep = value.rep();
        if let Rep::Object(class) = rep {
            return self.member_view(value, class);
        }
        let narrowed = match rep {
            Rep::Uniform => self
                .rep_of(expr_shape(self.model(), expr))
                .filter(|to| self.narrows_to(*to)),
            Rep::StrOrNone | Rep::ObjectOrNone(_) => {
                Some(self.narrowed_rep(expr, rep)).filter(|to| *to != rep)
            }
            _ => None,
        };
        match narrowed {
            Some(narrowed) => self.narrow(value, narrowed, self.site(expr.range())),
            None => value,
        }
    }

    fn lower_expr(&self, expr: &ast::Expr) -> Result<Expr, Error> {
        if let Some(value) = self.substitute(expr) {
            return Ok(value);
        }
        match expr {
            ast::Expr::StringLiteral(s) => {
                let value = s.value.to_str();
                self.check_surrogate(expr, value)?;
                Ok(Expr::Str(value.to_owned()))
            }
            ast::Expr::FString(f) => self.fstring(f),
            ast::Expr::NumberLiteral(n) => match &n.value {
                ast::Number::Int(i) => int_literal(expr, i.as_i64()),
                ast::Number::Float(x) => Ok(Expr::Float(*x)),
                _ => Err(unsupported(expr, "this number")),
            },
            ast::Expr::BooleanLiteral(b) => Ok(Expr::Bool(b.value)),
            ast::Expr::NoneLiteral(_) => Ok(Expr::None),
            ast::Expr::Name(name) if self.reads_type_param(name) => {
                Err(unsupported(name, "a type parameter as a value"))
            }
            ast::Expr::Attribute(attr)
                if let ast::Expr::Name(name) = &*attr.value
                    && self.reads_type_param(name) =>
            {
                Err(unsupported(name, "a type parameter as a value"))
            }
            ast::Expr::Name(_) | ast::Expr::Attribute(_)
                if let Some(value) = self.library_global(expr) =>
            {
                value
            }
            ast::Expr::Attribute(attr) if let Some(module) = self.module_of(&attr.value) => {
                self.module_attribute(expr, attr, module)
            }
            ast::Expr::Name(_) | ast::Expr::Attribute(_) => match expr {
                ast::Expr::Name(name) => self.load(name),
                ast::Expr::Attribute(attr) => match &*attr.value {
                    value if attr.attr.as_str() == "__class__" => {
                        let site = self.site(attr.range());
                        let result = expr_shape(self.model(), expr);
                        self.type_of(self.expr(value)?, value, result, site)
                    }
                    // The object of `Type` for a class holds the
                    // attributes that name the class.
                    value
                        if TYPE_FIELDS.contains(&attr.attr.as_str())
                            && let Some(Rep::Object(class)) =
                                self.rep_of(expr_shape(self.model(), value))
                            && self.is_class_object(class) =>
                    {
                        self.stored_attribute(attr, self.expr(value)?, self.type_class())
                    }
                    value if let Some(class) = self.class_read(value) => {
                        self.class_attribute(attr, class)
                    }
                    value if let Some(link) = self.link_of(value, &attr.attr) => {
                        self.link_read(value, link)
                    }
                    ast::Expr::Call(sup)
                        if self.builtin_name(&sup.func).as_deref() == Some("super") =>
                    {
                        self.super_attribute(attr, sup)
                    }
                    value if let Some(found) = self.class_value_of(value) => {
                        self.class_value_read(expr, attr, found)
                    }
                    value if let Some(Shape::Class(class)) = expr_shape(self.model(), value) => {
                        self.class_value_attribute(attr, value, &class)
                    }
                    // The other attributes of a member of an `IntEnum`
                    // or of a `StrEnum` are those of its `int` or `str`.
                    value
                        if let Some(class) = expr_shape(self.model(), value)
                            .and_then(|shape| self.primitive_enum_of(&shape))
                            && (matches!(attr.attr.as_str(), "name" | "value")
                                || self.method(class, &attr.attr).is_some()) =>
                    {
                        let object = self.expr(value)?;
                        let site = self.site(value.range());
                        let object = self.member_object(object, class, site);
                        self.object_attribute(expr, attr, object, class)
                    }
                    value if let Some(types) = self.attribute_union(value, &attr.attr) => {
                        self.union_attribute(expr, attr, types)
                    }
                    value => match self.rep_of(expr_shape(self.model(), value)) {
                        Some(Rep::Object(class)) => {
                            let object = self.expr(value)?;
                            self.object_attribute(expr, attr, object, class)
                        }
                        Some(Rep::Int | Rep::Float) => {
                            self.number_property(expr, attr, self.expr(value)?)
                        }
                        Some(Rep::Uniform)
                            if self.number_reps(expr_shape(self.model(), value)).is_some() =>
                        {
                            self.number_property(expr, attr, self.expr(value)?)
                        }
                        Some(Rep::Uniform)
                            if self.reads_bound_method(expr)
                                && let Some(protocol) = self.protocol_of(value) =>
                        {
                            self.protocol_method(attr, &protocol)
                        }
                        Some(Rep::Uniform)
                            if attr.attr.as_str() == "__next__"
                                && let Some(structure) = self.structure(value)
                                && structure.kind == Kind::Iterator =>
                        {
                            let object = self.uniform(self.expr(value)?);
                            Ok(self.structural_method(
                                (attr, structure),
                                Method::NextValue,
                                (object, Vec::new()),
                                (Rep::Func(self.next_type()), None),
                                Site::NONE,
                            ))
                        }
                        rep if self.reads_bound_method(expr) => {
                            let what = match rep {
                                Some(Rep::Uniform) => {
                                    "a method of a value of a Protocol as a value"
                                }
                                _ => "a method of this type as a value",
                            };
                            Err(unsupported(expr, what))
                        }
                        _ => Err(unsupported(expr, "this expression")),
                    },
                },
                _ => Err(unsupported(expr, "this expression")),
            },
            ast::Expr::UnaryOp(u) => self.unary(u),
            ast::Expr::BinOp(b) => {
                let left = self.expr(&b.left)?;
                let right = self.expr(&b.right)?;
                // The `%` of a `str` takes a union of arguments itself.
                if b.op == ast::Operator::Mod && left.rep() == Rep::Str {
                    return self.bin_op(expr, b, left, right);
                }
                let plain = |left, right| {
                    let operands = [(left, &*b.left), (right, &*b.right)];
                    self.split_operands(expr, operands, &|[left, right]| {
                        self.bin_op(expr, b, left, right)
                    })
                };
                if let Some(op) = bit_op(b.op)
                    && (self.may_be_int_flag(&left, &b.left)
                        || self.may_be_int_flag(&right, &b.right))
                {
                    let operands = ((left, &*b.left), (right, &*b.right));
                    return self.int_flag_binary(expr, op, operands.0, operands.1, &plain);
                }
                plain(left, right)
            }
            ast::Expr::BoolOp(b) => self.bool_value(expr, b),
            ast::Expr::If(i) => {
                let cond = self.truth_of(&i.test)?;
                if let Some(truth) = constant_truth(&i.test) {
                    let value = self.expr(if truth { &i.body } else { &i.orelse })?;
                    return Ok(Expr::after(cond, value));
                }
                let then = self.expr(&i.body)?;
                let else_ = self.expr(&i.orelse)?;
                self.either(cond, then, else_)
                    .ok_or_else(|| unsupported(expr, "branches of two types"))
            }
            ast::Expr::Compare(c) => self.compare(c),
            ast::Expr::Lambda(lambda) => self.lambda(expr, lambda),
            ast::Expr::Generator(generator) => self.generator_value(generator),
            ast::Expr::Named(named) => self.named(named),
            ast::Expr::List(list) => self.list(expr, list),
            ast::Expr::ListComp(comp) => self.list_comp(expr, comp),
            ast::Expr::SetComp(comp) => self.set_comp(expr, comp),
            ast::Expr::DictComp(comp) => self.dict_comp(expr, comp),
            ast::Expr::Dict(dict) => self.dict(expr, dict),
            ast::Expr::Set(set) => self.set(expr, set, None),
            ast::Expr::Tuple(tuple) => self.tuple(expr, tuple),
            ast::Expr::Subscript(sub) if self.subscripted_class(sub).is_some() => {
                Err(unsupported(expr, "a class with type arguments as a value"))
            }
            ast::Expr::Subscript(sub) => self.after_operands(expr, || {
                let value = self.items_only(self.expr(&sub.value)?);
                let index = index_nodes(sub);
                if let Some(protocol) = self.protocol_value(&value, &sub.value) {
                    let ret = self
                        .value_rep(expr_shape(self.model(), expr))
                        .ok_or_else(|| unsupported(expr, "a subscript of this type"))?;
                    let (args, held) = self.protocol_operands(vec![value], &index)?;
                    let (owned, class) = (expr.clone(), protocol.clone());
                    return self.protocol_op(
                        expr,
                        &protocol,
                        (args, 0, ret),
                        move |this, mut ops| {
                            let ast::Expr::Subscript(sub) = &owned else {
                                unreachable!("a subscript");
                            };
                            let object = ops.swap_remove(0);
                            let method = (&class, "__getitem__");
                            let operands = (vec![&*sub.slice], &*held);
                            this.in_arm(&owned, method, operands, object, |object| {
                                this.subscript(&owned, sub, object)
                            })
                        },
                    );
                }
                if self.union_reps(&value, &sub.value).is_none() {
                    return self.subscript(expr, sub, value);
                }
                self.hold_after(value, &index, |value, held| {
                    self.split_operands(expr, [(value, &sub.value)], &|[value]| {
                        self.substituting(expr, held, || self.subscript(expr, sub, value))
                    })
                })
            }),
            ast::Expr::Call(call) => {
                // A method through its type, as `F.fromhex(s)`, reads the
                // type.
                let read = match &*call.func {
                    ast::Expr::Attribute(attr) => &*attr.value,
                    func => func,
                };
                let reads = match self.builtin_name(read) {
                    Some(_) => self.alias_check(read)?,
                    None => Vec::new(),
                };
                let value = self.after_operands(expr, || self.split_call(expr, call))?;
                Ok(Expr::block(reads, value))
            }
            _ => Err(unsupported(expr, "this expression")),
        }
    }

    /// `iter`, the iterable of a `for` or of a comprehension, which CPython
    /// takes as the `frozenset` of a display of a `set` of constants. An
    /// argument of a call takes a new `set`, so it goes through `expr`.
    pub(super) fn loop_iterable(&self, iter: &ast::Expr) -> Result<Expr, Error> {
        self.display_in(iter, SetUse::Iterated)
    }

    /// `node`, the right operand of `in`, which CPython takes as the
    /// `frozenset` of a display of a `set` of constants.
    pub(super) fn container(&self, node: &ast::Expr) -> Result<Expr, Error> {
        self.display_in(node, SetUse::Tested)
    }

    /// The copy of a generic class of the prelude whose object `expr` gives,
    /// and `None` for an `expr` of another type.
    pub(super) fn copy_of<N: HasType>(&self, expr: &N) -> Option<ClassId> {
        let class = self.rep_of(expr_shape(self.model(), expr))?.class()?;
        self.copy_file(class).map(|_| class)
    }

    /// `field`, the read `expr` of the field `attr`, as a value of the type
    /// that the checker gives to the read. A call between the test that
    /// narrows the field and the read may assign the field. A read that the
    /// checker narrows to `None` keeps the rep of the field, and the read
    /// of another type stops the program when the field no longer has the
    /// type of the test. `noun` names the kind of
    /// the attribute in the text, since a `property` gets a new value from
    /// each call of its getter.
    pub(super) fn narrowed_field(
        &self,
        expr: &ast::Expr,
        attr: &ast::ExprAttribute,
        noun: &str,
        field: Expr,
    ) -> Result<Expr, Error> {
        let what = format!("the {noun} '{}'", attr.attr);
        self.narrowed_place(expr, field, &what, attr.range())
    }

    /// The reps of the types of `value`, the lowered `node`, when it is a
    /// uniform value of a union, or an object or `None`, and `None`
    /// otherwise. An operator on such a value takes each type apart.
    pub(super) fn union_reps(&self, value: &Expr, node: &ast::Expr) -> Option<Vec<Rep>> {
        if !matches!(value.rep(), Rep::Uniform | Rep::ObjectOrNone(_)) {
            return None;
        }
        let types = expr_shape(self.model(), node).and_then(|shape| self.members(shape))?;
        self.member_reps(types)
    }

    /// The types of the union of `node`, whose attribute `name` takes each
    /// type apart, and `None` otherwise. The compiler holds the value as a
    /// uniform value, or as an object of the nearest class of the types,
    /// which lacks `name`.
    pub(super) fn attribute_union(&self, node: &ast::Expr, name: &str) -> Option<Vec<Shape>> {
        let Shape::Union(types) = expr_shape(self.model(), node)? else {
            return None;
        };
        match self.rep_of(Some(Shape::Union(types.clone())))? {
            Rep::Uniform => Some(types),
            Rep::Object(class) | Rep::ObjectOrNone(class) => {
                let found = self.method(class, name).is_some() || {
                    let classes = self.classes.borrow();
                    classes.field_index(class, name).is_some()
                        || classes.inherited(class, name).is_some()
                };
                (!found).then_some(types)
            }
            _ => None,
        }
    }

    /// The types that a uniform value of `shape` may have, when it is a
    /// union or a number, and `None` otherwise. In the program, an `int`
    /// may be a `bool`, and a `float` may be an `int` or a `bool`, as the
    /// checker accepts.
    pub(super) fn members(&self, shape: Shape) -> Option<Vec<Shape>> {
        let shape = self.primitive_shape(shape);
        if matches!(shape, Shape::IntLit(_)) {
            return Some(vec![Shape::Int]);
        }
        let widen = |shape: Shape| match shape {
            Shape::Int if !self.in_prelude() => vec![Shape::Bool, Shape::Int],
            Shape::Float if !self.in_prelude() => vec![Shape::Bool, Shape::Int, Shape::Float],
            shape => vec![shape],
        };
        let mut members = Vec::new();
        let types = match shape {
            Shape::Union(types) => types,
            shape => vec![shape],
        };
        for shape in types.into_iter().flat_map(widen) {
            if !members.contains(&shape) {
                members.push(shape);
            }
        }
        (members.len() > 1).then_some(members)
    }

    /// The rep of each type of `types`, the types of a union, and
    /// `None` when a type has no rep of its own. The test of a type cannot
    /// tell a tuple of one type from a tuple of another type that converts
    /// to it, so every tuple has the rep of the copy of `Tuple`.
    pub(super) fn member_reps(&self, types: Vec<Shape>) -> Option<Vec<Rep>> {
        let mut reps = Vec::new();
        for shape in types.into_iter().map(|shape| self.primitive_shape(shape)) {
            // A member that is a number has the rep of its class.
            let rep = match shape {
                Shape::Int | Shape::IntLit(_) => Some(Rep::Int),
                Shape::Float => Some(Rep::Float),
                Shape::Tuple(_) | Shape::TupleOf(_) => Some(Rep::Object(self.uniform_copy())),
                shape => self.value_rep(Some(shape)),
            };
            let rep = rep.filter(|rep| *rep != Rep::Uniform)?;
            if !reps.contains(&rep) {
                reps.push(rep);
            }
        }
        Some(reps)
    }

    /// `expr`, the read of the field `attr` of a uniform value whose type is
    /// a union of classes, from the object of the class of the value.
    fn union_attribute(
        &self,
        expr: &ast::Expr,
        attr: &ast::ExprAttribute,
        types: Vec<Shape>,
    ) -> Result<Expr, Error> {
        let reps = self
            .member_reps(types)
            .filter(|reps| reps.iter().all(|rep| rep.class().is_some()))
            .ok_or_else(|| unsupported(expr, "an attribute of a value of this union"))?;
        let object = self.uniform(self.expr(&attr.value)?);
        self.union_field(expr, attr, object, reps)
    }

    /// Returns `true` if `expr` reads a method of an object, which the
    /// checker binds to the object, `false` otherwise.
    fn reads_bound_method(&self, expr: &ast::Expr) -> bool {
        matches!(expr_shape(self.model(), expr), Some(Shape::BoundMethod(..)))
    }

    /// `expr`, the read of the field `attr` of `object`, a uniform value
    /// whose class has one of `reps`.
    pub(super) fn union_field(
        &self,
        expr: &ast::Expr,
        attr: &ast::ExprAttribute,
        object: Expr,
        reps: Vec<Rep>,
    ) -> Result<Expr, Error> {
        self.by_reps_as(expr, [(object, reps)], &|[object]| {
            let class = object.rep().class().expect("an object");
            self.object_attribute(expr, attr, object, class)
        })
    }

    /// `value`, the read `expr` of `what`, a place that may change after a
    /// test of its type, as [`Self::narrowed_field`] says. The read covers
    /// `range`.
    pub(super) fn narrowed_place<N: HasType + Ranged>(
        &self,
        expr: &N,
        value: Expr,
        what: &str,
        range: TextRange,
    ) -> Result<Expr, Error> {
        if self.narrowed_rep(expr, value.rep()) == Rep::None {
            return Ok(value);
        }
        // A type of numbers keeps a uniform value, which the read tests, as
        // a call may have put a value of another type in the place.
        let text = format!("{what} changed after the test that narrowed its type");
        self.expect_type((expr, range), value, text, true)
    }

    /// `value`, the value of `node`, as a value of the type that the checker
    /// gives to `node`, and a limit with `text` at `range` when it has
    /// another type. A uniform value of a type of numbers gets a test only
    /// when `numbers` is `true`.
    pub(super) fn expect_type<N: HasType + Ranged>(
        &self,
        (node, range): (&N, TextRange),
        value: Expr,
        text: String,
        numbers: bool,
    ) -> Result<Expr, Error> {
        let site = self.site(range);
        if numbers
            && value.rep() == Rep::Uniform
            && let Some(numbers) = self.number_reps(expr_shape(self.model(), node))
        {
            return Ok(self.expect_numbers(value, numbers, text, site));
        }
        Ok(match self.narrowed(node, value)? {
            Expr::Narrow { value, rep } => Expr::Expect {
                value,
                rep,
                text,
                site,
            },
            value => value,
        })
    }

    /// `shape` with `int` in place of each `IntEnum` and `str` in place of
    /// each `StrEnum`, whose members are `int`s and `str`s.
    pub(super) fn primitive_shape(&self, shape: Shape) -> Shape {
        {
            let classes = self.classes.borrow();
            if classes.int_member.is_none() && classes.str_member.is_none() {
                return shape;
            }
        }
        match shape {
            Shape::Union(shapes) => Shape::Union(
                shapes
                    .into_iter()
                    .map(|shape| self.primitive_shape(shape))
                    .collect(),
            ),
            shape if let Some(class) = self.primitive_enum_of(&shape) => {
                if self.is_str_enum(class) {
                    Shape::Str
                } else {
                    Shape::Int
                }
            }
            shape => shape,
        }
    }
}

fn logic_op(op: ast::BoolOp) -> LogicOp {
    match op {
        ast::BoolOp::And => LogicOp::And,
        ast::BoolOp::Or => LogicOp::Or,
    }
}

/// The truth of `lowered` at `node` as a `bool`, for a value that calls no
/// special method.
fn truth(lowered: Expr, node: &impl Ranged) -> Result<Expr, Error> {
    match lowered.rep() {
        Rep::Bool => Ok(lowered),
        Rep::I64 | Rep::I32 | Rep::Array(_) => Err(unsupported(node, "the truth of this type")),
        // An object of a class without `__bool__` and `__len__` is true,
        // and an object or `None` is true when it is an object. A list or
        // `None` is true when it is a list with items.
        _ => Ok(Expr::Truth(Box::new(lowered))),
    }
}

/// The `int` of a literal, which has to fit in 31 bits.
pub(super) fn int_literal(node: &impl Ranged, value: Option<i64>) -> Result<Expr, Error> {
    match value {
        Some(v) if (INT_MIN..=INT_MAX).contains(&v) => {
            Ok(Expr::Int(i32::try_from(v).expect("31 bits fit in an i32")))
        }
        _ => Err(unsupported(node, "an int that does not fit in 31 bits")),
    }
}

/// `value`, a `str`, as a `str` that is not a member of a `StrEnum`. A
/// literal is no member.
pub(super) fn plain(value: Expr) -> Expr {
    match value {
        Expr::Str(_) | Expr::Plain(_) => value,
        value => Expr::Plain(Box::new(value)),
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

#[cfg(test)]
mod tests {
    use ruff_text_size::TextRange;

    use super::truth;
    use crate::ir::Rep;
    use crate::lower::build::param;

    #[test]
    fn a_machine_integer_and_an_array_have_no_truth() {
        let node = TextRange::default();
        assert!(truth(param(0, Rep::I64), &node).is_err());
        assert!(truth(param(0, Rep::Array(crate::ir::ArrayId::new(0))), &node).is_err());
        assert!(truth(param(0, Rep::Int), &node).is_ok());
    }
}
