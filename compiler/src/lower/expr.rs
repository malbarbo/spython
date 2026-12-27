//! Expressions and their operators.

use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange};
use ty_python_semantic::HasType;

use super::build::{generated_call, read, read_held, widen};
use super::class_value::TYPE_FIELDS;
use super::flow::{constant_truth, live_operands};
use super::set::Other;
use super::shapes::{Shape, expr_shape};
use super::special::{Op, Side};
use super::split::Substitute;
use super::structural::{Kind, Method, Structure};
use super::{Lowering, unsupported};
use crate::Error;
use crate::cpython::Class;
use crate::cpython::constants::is_constant;
use crate::ir::{
    ArithOp, BitOp, ClassId, CmpOp, DivOp, Expr, FloatOp, FuncId, LogicOp, MachineOp, MinMaxOp,
    Place, Rep, Site, Stmt,
};

/// The range of an `int`, which has to fit in 31 bits.
const INT_MIN: i64 = -(1 << 30);
const INT_MAX: i64 = (1 << 30) - 1;

/// The most items that a display of a `set` puts in at once, as
/// `STACK_USE_GUIDELINE` says in CPython. A longer display puts each item
/// in right after it runs.
const BIG_SET: usize = 30;

/// The most items of a run of a display of a `dict`. Each item takes two
/// places on the stack of CPython, and `compiler_dict` closes a run when
/// it holds more than `BIG_SET / 2` items and one more comes.
const DICT_RUN: usize = BIG_SET / 2 + 2;

/// The builtins that take a value of a protocol as their first argument.
const PROTOCOL_BUILTINS: [&str; 7] = ["abs", "float", "int", "iter", "len", "reversed", "round"];

/// The call that puts the value of `node`, an item of a display, in the
/// list or the `set` that a variable holds.
type PutItem<'f> = dyn Fn((Place, Rep), &ast::Expr) -> Result<Expr, Error> + 'f;

/// What puts the items of `value`, the value of `node`, a starred item of
/// a display, in the list or the `set` that a variable holds, at the end
/// of `stmts`.
type Spread<'f> =
    dyn Fn(&mut Vec<Stmt>, (Place, Rep), (&ast::Expr, Expr)) -> Result<(), Error> + 'f;

/// The statements that hold the arguments of a call that puts items in a
/// `dict`, the positional argument with its value, and the arrays of the
/// keys and of the values of the keyword arguments.
type DictArgs<'n> = (Vec<Stmt>, Option<(&'n ast::Expr, Expr)>, Option<[Expr; 2]>);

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
    fn expr_by(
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

    /// `expr`, the call `call`, where a builtin that consumes an iterable,
    /// `len`, or `int`, `float`, `abs` or `round` of a union that is not a
    /// union of numbers, takes a value of a union as its one argument. The
    /// argument runs once, and the call takes the value of each type apart.
    fn split_call(&self, expr: &ast::Expr, call: &ast::ExprCall) -> Result<Expr, Error> {
        let name = self.builtin_name(&call.func);
        let name = name.as_deref();
        let consumer = matches!(
            name,
            Some("sum" | "min" | "max" | "any" | "all" | "sorted" | "set" | "frozenset")
                | Some("list" | "tuple" | "enumerate" | "reversed" | "len")
        );
        if let Some(value) = self.protocol_builtin(call, name)? {
            return Ok(value);
        }
        let ([arg], []) = (&*call.arguments.args, &*call.arguments.keywords) else {
            return self.call_expr(call, name);
        };
        if consumer && arg.is_name_expr() {
            let value = self.expr(arg)?;
            if self.seen_tuple(&value).is_some() {
                let value = self.items_only(value);
                (self.context.substitutes.borrow_mut())
                    .push((arg.range(), Substitute::Once(value)));
                return self.call_expr(call, name);
            }
        }
        // The prelude takes a union of numbers as it is, and the arms take
        // another union.
        let number = matches!(name, Some("int" | "float" | "abs" | "round"));
        let split = match self.rep_of(expr_shape(self.model(), arg)) {
            Some(Rep::Uniform | Rep::ObjectOrNone(_)) if consumer => true,
            Some(Rep::Uniform) if number => !self.is_number_union(arg),
            _ => false,
        };
        if !split {
            return self.call_expr(call, name);
        }
        let value = self.expr(arg)?;
        let Some(reps) = self.union_reps(&value, arg) else {
            self.context
                .substitutes
                .borrow_mut()
                .push((arg.range(), Substitute::Once(value)));
            return self.call_expr(call, name);
        };
        self.by_reps_as(expr, [(value, reps)], &|[value]| {
            self.context
                .substitutes
                .borrow_mut()
                .push((arg.range(), Substitute::Once(value)));
            self.call_expr(call, name)
        })
    }

    /// The call `call` of the builtin `name` on a value of a protocol, as
    /// its first argument, and `None` for another call. The arguments run
    /// once, and each arm of [`Self::protocol_op`] lowers the call again
    /// with the value of its type.
    fn protocol_builtin(
        &self,
        call: &ast::ExprCall,
        name: Option<&str>,
    ) -> Result<Option<Expr>, Error> {
        let Some(name) = PROTOCOL_BUILTINS.into_iter().find(|n| Some(*n) == name) else {
            return Ok(None);
        };
        let ([first, rest @ ..], []) = (&*call.arguments.args, &*call.arguments.keywords) else {
            return Ok(None);
        };
        if rest.len() > 1 {
            return Ok(None);
        }
        let Some(protocol) = self.protocol_of(first) else {
            return Ok(None);
        };
        let value = self.expr(first)?;
        if value.rep() != Rep::Uniform {
            self.context
                .substitutes
                .borrow_mut()
                .push((first.range(), Substitute::Once(value)));
            return self.call_expr(call, Some(name)).map(Some);
        }
        // `len` and `int` give an `int`, and `float` a `float`, of any type.
        let ret = match name {
            "len" | "int" => Rep::Int,
            "float" => Rep::Float,
            _ => self.result_rep(call)?,
        };
        let rest: Vec<&ast::Expr> = rest.iter().collect();
        let (args, held) = self.protocol_operands(vec![value], &rest)?;
        let owned = call.clone();
        let first = first.range();
        let value = self.protocol_op(call, &protocol, (args, 0, ret), move |this, mut ops| {
            let value = ops.swap_remove(0);
            (this.context.substitutes.borrow_mut()).push((first, Substitute::Once(value)));
            this.substituting(&owned, &held, || this.call_expr(&owned, Some(name)))
        })?;
        Ok(Some(value))
    }

    /// The call `call`, of the builtin `name`, of a member of `math` or
    /// `typing`, or of another callable.
    fn call_expr(&self, call: &ast::ExprCall, name: Option<&str>) -> Result<Expr, Error> {
        match name {
            Some("print") => self.print(call),
            Some("len") => self.len(call),
            Some("abs") => self.abs(call),
            Some("divmod") => self.divmod(call),
            Some("hash") => self.hash(call),
            Some("id") => self.id(call),
            Some("pow") => self.pow(call),
            Some("round") => self.round(call),
            Some("bool") => self.bool(call),
            Some("isinstance") => self.isinstance(call),
            Some("type") => self.type_call(call),
            Some("object") => self.object_call(call),
            Some("issubclass") => self.issubclass(call),
            Some("float") => self.float(call),
            Some("int") => self.int(call),
            Some("str") => self.str(call),
            Some("repr") => self.repr(call),
            Some("format") => self.format_call(call),
            Some("ord") => self.ord(call),
            Some("chr") => self.chr(call),
            Some("list") => self.list_builtin(call),
            Some("tuple") => self.tuple_builtin(call),
            Some("set") => self.set_call(call),
            Some("frozenset") => self.frozenset_call(call),
            Some("dict") => self.dict_call(call),
            Some("min") => self.min_max(call, MinMaxOp::Min),
            Some("max") => self.min_max(call, MinMaxOp::Max),
            Some("sum") => self.sum(call),
            Some("sorted") => self.sorted(call),
            Some("any") => self.any_all(call, "any_of"),
            Some("enumerate") => self.enumerate(call),
            Some("zip") => self.zip(call),
            Some("map") => self.map(call),
            Some("filter") => self.filter(call),
            Some("reversed") => self.reversed(call),
            Some("iter") => self.iter_builtin(call),
            Some("next") => self.next_builtin(call),
            Some("range") => self.range_value(call),
            Some("all") => self.any_all(call, "all_of"),
            Some(name) if let Some(unit) = self.prelude_builtin(name) => {
                self.bound_call(call, (unit, name), None)
            }
            _ => match self.library_member(&call.func) {
                Some((read, module, member)) if module == "math" => {
                    self.math_call(call, read, &member)
                }
                Some((read, module, member)) if module == "typing" => {
                    self.typing_call(call, read, &member)
                }
                Some((read, module, member)) if module == "dataclasses" => {
                    self.dataclasses_call(call, read, &member)
                }
                Some((read, module, member)) if module == "re" => {
                    let value = match self.enum_class_of(&call.func) {
                        Some(class) => self.enum_call(call, class)?,
                        None if let Some(class) = self.prelude_exception_call(call) => {
                            self.construct_exception(call, class)?
                        }
                        None => {
                            let unit = self.prelude_unit("re").expect("the re of the prelude");
                            self.bound_call(call, (unit, &member), None)?
                        }
                    };
                    self.after_member(read, value)
                }
                _ => match self.sys_stream_call(call) {
                    Some(value) => value,
                    None => self.call(call),
                },
            },
        }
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
        let unit = self.prelude_unit_of(self.copy_file(class).expect("a copy"));
        let name = match slice.step {
            Some(_) => "slice_step",
            None => "slice_of",
        };
        let Some(module) = unit.prelude().filter(|_| unit.defs.contains_key(name)) else {
            return Err(unsupported(&*sub.value, "a subscript of this type"));
        };
        let args = std::iter::once(value)
            .chain(self.list_slice_bounds(slice)?)
            .collect();
        self.module_call_at(module, sub, name, args, self.site(sub.range()))
    }

    /// `left + right` of `expr`, two lists of two types, as a new list of
    /// the type that the checker gives `expr`, as `list[int | bool]` for a
    /// `list[int]` and a `list[bool]`.
    fn mixed_concat(&self, expr: &ast::Expr, left: Expr, right: Expr) -> Result<Expr, Error> {
        let rep = self.rep_of(expr_shape(self.model(), expr));
        let Some(class) = rep.and_then(|rep| self.list_class(rep)) else {
            return Err(unsupported(expr, "a list of this type"));
        };
        let mut stmts = Vec::new();
        let empty = self.list_of_items(class, &[], self.site(expr.range()))?;
        let zs = self.hold(&mut stmts, empty);
        let fill = self.list_call(expr, "concat_into", vec![read(zs), left, right])?;
        stmts.push(Stmt::Expr(fill));
        Ok(Expr::Block {
            stmts,
            value: Box::new(read(zs)),
        })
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
            let mut bounds = self.list_slice_bounds(slice)?;
            bounds.resize_with(3, || Expr::None);
            let bounds = bounds
                .into_iter()
                .map(|bound| widen(bound, Rep::Uniform))
                .collect();
            let call = (value, bounds);
            let ret = (Rep::Uniform, None);
            let structure = (&*sub.value, structure);
            return Ok(self.structural_method(structure, Method::Slice, call, ret, site));
        }
        let index = self.int_operand(&sub.slice)?;
        let call = (value, vec![index]);
        let ret = (structure.item.rep, None);
        let structure = (&*sub.value, structure);
        let item = self.structural_method(structure, Method::Item, call, ret, site);
        self.narrowed_place(expr, item, "the item", sub.range())
    }

    /// The bounds of `slice`, a slice of a list, with the step when the
    /// slice has one. A bound that the slice leaves out, or that is `None`,
    /// goes to the prelude as `None`.
    pub(super) fn list_slice_bounds(&self, slice: &ast::ExprSlice) -> Result<Vec<Expr>, Error> {
        let parts = match &slice.step {
            Some(_) => vec![&slice.lower, &slice.upper, &slice.step],
            None => vec![&slice.lower, &slice.upper],
        };
        let parts: Vec<Option<&ast::Expr>> = (parts.into_iter())
            .map(|part| part.as_deref().filter(|part| !part.is_none_literal_expr()))
            .collect();
        if slice.step.is_none() || !parts.iter().flatten().any(|part| self.has_index(part)) {
            return (parts.into_iter())
                .map(|part| part.map_or(Ok(Expr::None), |part| self.int_operand(part)))
                .collect();
        }
        // `PySlice_Unpack` takes the `int` of the step before the ones of
        // the bounds. The parts run in order, and the code before the
        // first bound gives each its `int`.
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
                let int = self.int_value(read(held), part)?;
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

    /// The list of the literal `list`, whose type the checker gives, as the
    /// annotation of `xs: list[int] = [True]` does. A literal that fits more
    /// than one list of a union, as `[True]` for `list[int] | list[bool]`,
    /// takes the first one.
    fn list(&self, expr: &ast::Expr, list: &ast::ExprList) -> Result<Expr, Error> {
        let class = match expr_shape(self.model(), expr) {
            Some(Shape::Union(types)) => types.into_iter().find_map(|shape| {
                self.rep_of(Some(shape))
                    .and_then(|rep| self.list_class(rep))
            }),
            shape => self.rep_of(shape).and_then(|rep| self.list_class(rep)),
        };
        let Some(class) = class else {
            return Err(unsupported(list, "a list of this type"));
        };
        let site = self.site(expr.range());
        self.list_of_items(class, &list.elts, site)
    }

    /// A new list of the copy `class` of `List`, with an item for each of
    /// `elts` and the items of each starred one, which run in order. As
    /// `BUILD_LIST` does, the items before the first starred one make the
    /// list, and then each starred one extends it and each other one goes
    /// at the end. A list of `class` puts its array in at once, as
    /// `LIST_EXTEND` does, and a tuple of a fixed length puts its fields.
    pub(super) fn list_of_items(
        &self,
        class: ClassId,
        elts: &[ast::Expr],
        site: Site,
    ) -> Result<Expr, Error> {
        let item = self.list_item_of(Rep::Object(class)).expect("a list");
        let (before, after) = elts.split_at(first_starred(elts));
        let items = before
            .iter()
            .map(|elt| self.literal_item(elt, item))
            .collect::<Result<_, _>>()?;
        let list = self.list_from(class, items, site);
        if after.is_empty() {
            return Ok(list);
        }
        let append = self.method_func(class, "append").expect("List has append");
        let put_item = |list, elt: &ast::Expr| {
            let value = self.literal_item(elt, item)?;
            Ok(self.call_own(append, read(list), vec![value], site))
        };
        let spread = |stmts: &mut Vec<Stmt>, list, (node, value): (&ast::Expr, Expr)| {
            self.put_items(stmts, list, (node, value), (self.site(node.range()), site))
        };
        self.put_rest(list, after, &put_item, &spread)
    }

    /// Puts the items of `value`, the value of `node`, at the end of `list`
    /// by code at the end of `stmts`. A list puts its array in at once, and
    /// a tuple of a fixed length puts its fields. An exception of the
    /// `__iter__` of `value` has the site `iter_site`, and one of its items
    /// has `site`.
    fn put_items(
        &self,
        stmts: &mut Vec<Stmt>,
        list: (Place, Rep),
        (node, value): (&ast::Expr, Expr),
        (iter_site, site): (Site, Site),
    ) -> Result<(), Error> {
        let class = list.1.class().expect("a list");
        let item = self.list_item_of(list.1).expect("a list");
        let put = |name, value| {
            let method = self.method_func(class, name).expect("a method of List");
            Stmt::Expr(self.call_own(method, read(list), vec![value], site))
        };
        if value.rep() == list.1 {
            stmts.push(put("extend", value));
        } else if let Some(tuple) = self.tuple_object(value.rep()) {
            let held = self.hold(stmts, value);
            for i in 0..self.field_count(tuple) {
                let field = self.field_at(read(held), tuple, i);
                let field = self
                    .coerce_item(field, item)
                    .ok_or_else(|| unsupported(node, "an item of this type"))?;
                stmts.push(put("append", field));
            }
        } else {
            let it = self.iter_hinted(node, value, iter_site)?;
            stmts.push(put("extend_iter", it));
        }
        Ok(())
    }

    /// [`Self::put_items`] for `extend` and `+=` at `site`, where `value`
    /// may be `list` itself. The items of a list go in at once, so an
    /// `Iterable` that holds a list takes a test.
    fn extend_list(
        &self,
        stmts: &mut Vec<Stmt>,
        list: (Place, Rep),
        (node, value): (&ast::Expr, Expr),
        site: Site,
    ) -> Result<(), Error> {
        if value.rep() != Rep::Uniform {
            return self.put_items(stmts, list, (node, value), (site, site));
        }
        let held = self.hold(stmts, value);
        let (mut then, mut else_) = (Vec::new(), Vec::new());
        let other = Expr::Narrow {
            value: Box::new(read(held)),
            rep: list.1,
        };
        self.put_items(&mut then, list, (node, other), (site, site))?;
        self.put_items(&mut else_, list, (node, read(held)), (site, site))?;
        stmts.push(Stmt::If {
            cond: Expr::IsInstance {
                value: Box::new(read(held)),
                rep: Some(list.1),
                check: None,
            },
            then,
            else_,
        });
        Ok(())
    }

    /// `xs.extend(arg)` of `call`, where `receiver` is the list, the value
    /// of `node`. An argument of a union takes each type apart.
    pub(super) fn list_extend(
        &self,
        call: &ast::ExprCall,
        (node, receiver): (&ast::Expr, Expr),
        args: &[ast::Expr],
    ) -> Result<Expr, Error> {
        let ([arg], []) = (args, &*call.arguments.keywords) else {
            return Err(unsupported(
                call,
                "a call of this method with these arguments",
            ));
        };
        let receiver = match &*call.func {
            ast::Expr::Attribute(attr) => {
                let text = "'NoneType' object has no attribute 'extend'";
                self.not_none(receiver, text.to_owned(), attr)
            }
            _ => receiver,
        };
        let value = self.expr(arg)?;
        self.split_operands(call, [(receiver, node), (value, arg)], &|[list, value]| {
            let mut stmts = Vec::new();
            let list = self.hold(&mut stmts, list);
            self.extend_list(&mut stmts, list, (arg, value), self.site(call.range()))?;
            Ok(Expr::block(stmts, Expr::None))
        })
    }

    /// `left += right` at `node`, where `left` is a list and `right` is not.
    /// As in `PyNumber_InPlaceAdd`, the `__radd__` of an object comes first,
    /// and the list takes the items when it gives `NotImplemented`.
    pub(super) fn list_iadd(
        &self,
        node: &impl Ranged,
        (left, left_node): (Expr, &ast::Expr),
        (right, right_node): (Expr, &ast::Expr),
    ) -> Result<Expr, Error> {
        let site = self.site(node.range());
        let mut stmts = Vec::new();
        let list = self.hold(&mut stmts, left);
        // An `Iterable` may hold an object of any class with `__iter__`.
        let classes = match right.rep() {
            Rep::Object(class) => self.descendants(class),
            Rep::Uniform => (self.all_classes())
                .filter(|class| self.program_method(*class, "__iter__").is_some())
                .collect(),
            _ => Vec::new(),
        };
        let reflected = |class: &ClassId| self.program_method(*class, "__radd__").is_some();
        if !classes.iter().any(reflected) {
            self.iadd_items(&mut stmts, list, (right_node, right), site)?;
            return Ok(Expr::block(stmts, read(list)));
        }
        // The checker looks at the `__iadd__` of the list alone, and the
        // `__radd__` may take or give a value of another type. The target
        // takes any value when it is a protocol.
        let protocol = self.protocol_of(left_node).is_some();
        let shape = expr_shape(self.model(), left_node);
        let (fit, unfit): (Vec<_>, Vec<_>) = (classes.into_iter()).partition(|class| {
            protocol || !reflected(class) || self.radd_fits(*class, shape.as_ref())
        });
        let text = "+= of a list and an object whose __radd__ has another type";
        if let Rep::Object(class) = right.rep()
            && unfit.contains(&class)
        {
            return Err(unsupported(node, text));
        }
        let right = self.hold(&mut stmts, right);
        for class in &unfit {
            stmts.push(Stmt::If {
                cond: Expr::IsExact {
                    value: Box::new(read(right)),
                    class: *class,
                },
                then: vec![self.raise_stmt(Class::Limit, Some(Expr::Str(text.to_owned())), site)],
                else_: Vec::new(),
            });
        }
        let mut extend = Vec::new();
        self.iadd_items(&mut extend, list, (right_node, read(right)), site)?;
        if !fit.iter().any(reflected) {
            stmts.extend(extend);
            return Ok(Expr::block(stmts, read(list)));
        }
        // The call tests the class of a uniform value.
        let object = match &*unfit {
            [] => read(right),
            _ => self.uniform(read(right)),
        };
        let value = match protocol {
            true => self.uniform(read(list)),
            false => read(list),
        };
        let target = self.hold(&mut stmts, value);
        let lists = self.descendants(list.1.class().expect("a list"));
        let added = self.special_of(
            node,
            (Op::Arith(ast::Operator::Add), Side::Reflected),
            (object, fit),
            (read(target), lists),
        )?;
        let added = self.hold(&mut stmts, added);
        stmts.push(Stmt::If {
            cond: Expr::Is(Box::new(read(added)), Box::new(Expr::NotImplemented)),
            then: extend,
            else_: vec![Stmt::Assign {
                targets: vec![target.0],
                value: self.as_rep(read(added), target.1),
            }],
        });
        Ok(Expr::block(stmts, read(target)))
    }

    /// [`Self::extend_list`] for `+=`, whose `value` may be an object without
    /// `__iter__` when the list is a value of a protocol.
    fn iadd_items(
        &self,
        stmts: &mut Vec<Stmt>,
        list: (Place, Rep),
        (node, value): (&ast::Expr, Expr),
        site: Site,
    ) -> Result<(), Error> {
        let has = |class, name| self.program_method(class, name).is_some();
        let Rep::Object(class) = value.rep() else {
            return self.extend_list(stmts, list, (node, value), site);
        };
        if self.copy_file(class).is_some() || self.is_tuple(class) || has(class, "__iter__") {
            return self.extend_list(stmts, list, (node, value), site);
        }
        let mut classes = self.descendants(class).into_iter();
        let (error, text) = if classes
            .any(|class| has(class, "__iter__") || has(class, "__getitem__"))
        {
            let text = "+= of a list and an object of a type without __iter__";
            stmts.push(Stmt::Expr(value));
            (Class::Limit, Expr::Str(text.to_owned()))
        } else {
            let args = vec![self.uniform(value)];
            let text = self.module_call_at("operators", node, "not_iterable", args, Site::NONE)?;
            (Class::TypeError, text)
        };
        stmts.push(self.raise_stmt(error, Some(text), site));
        Ok(())
    }

    /// Returns `true` if the `__radd__` of `class` takes a list of the type
    /// `list` and gives one, `false` otherwise.
    fn radd_fits(&self, class: ClassId, list: Option<&Shape>) -> bool {
        let Some((params, ret)) = self.method_shapes(class, "__radd__") else {
            return false;
        };
        let is_object =
            |shape: &Shape| matches!(shape, Shape::Instance(class, _) if self.is_object(class));
        Some(&ret) == list
            && (params.get(1)).is_some_and(|param| Some(param) == list || is_object(param))
    }

    /// `built`, a list or a `set`, with the items of `elts` after it. Each
    /// item runs in order, and then `put_item` puts in an item that is not
    /// starred, and `spread` puts in the items of the value of a starred
    /// one. A starred empty tuple puts no item, and it has no type of item
    /// to iterate with.
    fn put_rest(
        &self,
        built: Expr,
        elts: &[ast::Expr],
        put_item: &PutItem,
        spread: &Spread,
    ) -> Result<Expr, Error> {
        let mut stmts = Vec::new();
        let built = self.hold(&mut stmts, built);
        for elt in elts {
            let ast::Expr::Starred(starred) = elt else {
                stmts.push(Stmt::Expr(put_item(built, elt)?));
                continue;
            };
            let value = self.expr(&starred.value)?;
            if self.is_empty_tuple_value(&value) {
                stmts.push(Stmt::Expr(value));
                continue;
            }
            spread(&mut stmts, built, (&starred.value, value))?;
        }
        Ok(Expr::block(stmts, read(built)))
    }

    /// Returns `true` if `value` is an empty tuple, `false` otherwise. A
    /// starred empty tuple puts no item in a display, and it has no type of
    /// item to iterate with.
    fn is_empty_tuple_value(&self, value: &Expr) -> bool {
        self.tuple_object(value.rep())
            .is_some_and(|class| self.is_empty_tuple(class))
    }

    /// A new list of the copy `class` of `List` with `items`, which have
    /// the rep of its items. The method `done` takes the array of the
    /// items.
    pub(super) fn list_from(&self, class: ClassId, items: Vec<Expr>, site: Site) -> Expr {
        let done = self.method_func(class, "done").expect("List has done");
        let params = self.funcs.borrow().get(done).params.clone();
        let [_, Rep::Array(array)] = params[..] else {
            unreachable!("done takes an array");
        };
        let args = vec![
            self.new_copy(class, Vec::new(), site),
            Expr::Array { array, items },
        ];
        generated_call(done, args, Rep::Object(class), site)
    }

    /// `node`, an item of a literal, as a value of `rep`, the rep of the
    /// items. A `bool` among `int`s is the `int` it is.
    pub(super) fn literal_item(&self, node: &ast::Expr, rep: Rep) -> Result<Expr, Error> {
        if node.is_starred_expr() {
            return Err(unsupported(node, "a starred item"));
        }
        self.coerce_item(self.expr(node)?, rep)
            .ok_or_else(|| unsupported(node, "an item of this type"))
    }

    /// `value` as an item of `rep`, as [`Self::coerce`] gives it, where a
    /// `bool` becomes an item of `int` too.
    pub(super) fn coerce_item(&self, value: Expr, rep: Rep) -> Option<Expr> {
        let value = match (value.rep(), rep) {
            (Rep::Bool, Rep::Int) => Expr::BoolAsInt(Box::new(value)),
            _ => value,
        };
        self.coerce(value, rep)
    }

    /// A literal of `dict`, an object of the copy of the class `Dict` of
    /// the prelude.
    fn dict(&self, expr: &ast::Expr, dict: &ast::ExprDict) -> Result<Expr, Error> {
        let class = self
            .copy_of(expr)
            .ok_or_else(|| unsupported(dict, "a dict of this type"))?;
        let site = self.site(expr.range());
        let seen = match expr_shape(self.model(), expr) {
            Some(Shape::Dict(key, _)) => self.hash_may_call(*key),
            _ => true,
        };
        // As `compiler_dict` does, each run of at most `DICT_RUN` items
        // makes a `dict`. The first run, empty when a `**` comes first, is
        // the target, and then each `**` and each later run merge into it
        // in turn, as `DICT_UPDATE` does.
        let mut rest = &dict.items[..];
        let first = self.dict_run(class, &mut rest, seen, site)?;
        if rest.is_empty() {
            return Ok(first);
        }
        let mut stmts = Vec::new();
        let target = self.hold(&mut stmts, first);
        while let Some((item, tail)) = rest.split_first() {
            let put = match item.key {
                None => {
                    rest = tail;
                    self.dict_spread(class, read(target), &item.value, site)?
                }
                Some(_) => {
                    let run = self.dict_run(class, &mut rest, seen, site)?;
                    let from_dict = self
                        .method_func(class, "from_dict")
                        .expect("Dict has from_dict");
                    generated_call(from_dict, vec![read(target), run], Rep::Object(class), site)
                }
            };
            stmts.push(Stmt::Expr(put));
        }
        Ok(Expr::block(stmts, read(target)))
    }

    /// A new `dict` of `class` with the items at the start of `rest`, up
    /// to its first `**` item, which `rest` then leaves out. When `seen`
    /// is `true`, the `hash` of a key may show the order in which the keys
    /// go in, and the run stops at `DICT_RUN` items. Otherwise the order
    /// does not show, and the run takes all of them.
    fn dict_run(
        &self,
        class: ClassId,
        rest: &mut &[ast::DictItem],
        seen: bool,
        site: Site,
    ) -> Result<Expr, Error> {
        let n = rest
            .iter()
            .take(if seen { DICT_RUN } else { usize::MAX })
            .take_while(|item| item.key.is_some())
            .count();
        let (items, tail) = rest.split_at(n);
        *rest = tail;
        self.dict_of_items(class, items, seen, site)
    }

    /// Returns `true` if the `hash` of a value of `shape`, or the `==` of
    /// two of them, may call a method of the program, `false` otherwise.
    /// Only such a method shows when an item of a display goes in.
    fn hash_may_call(&self, shape: Shape) -> bool {
        !self.classes_in(Some(shape)).is_empty()
    }

    /// The call that merges the mapping `node`, a `**` item of a display,
    /// into `target`, a `dict` of `class`. A `dict` of `class` merges its
    /// table. A `dict` of another type gives its items in turn, which
    /// takes the `hash` of each key again, so its keys have to be values
    /// whose `hash` calls no method.
    fn dict_spread(
        &self,
        class: ClassId,
        target: Expr,
        node: &ast::Expr,
        site: Site,
    ) -> Result<Expr, Error> {
        let mut value = self.expr(node)?;
        if value.rep() != Rep::Object(class) {
            let keys = match expr_shape(self.model(), node) {
                Some(Shape::Dict(key, _)) => Some(*key),
                _ => None,
            };
            let other = value
                .rep()
                .class()
                .filter(|&other| self.is_copy(other, "dict", "Dict"));
            let (Some(other), Some(keys)) = (other, keys) else {
                return Err(unsupported(node, "a ** item of this type"));
            };
            if self.hash_may_call(keys) {
                return Err(unsupported(node, "a ** item of a dict of objects"));
            }
            let items = self.method_func(other, "items").expect("Dict has items");
            value = self.call_own(items, value, Vec::new(), site);
        }
        self.dict_put(class, target, (node, value), site)
    }

    /// A new `dict` of `class` with the keys and the values of `items`,
    /// none of them a `**` item. Each key and each value runs in order,
    /// and then the method `done` takes the array of the keys and the
    /// array of the values, and puts the items in the `dict`, as
    /// `BUILD_MAP` does. When `seen` is `true`, more than `BIG_SET / 2` items
    /// go in one at a time, right after their value runs, as `MAP_ADD`
    /// puts them.
    fn dict_of_items(
        &self,
        class: ClassId,
        items: &[ast::DictItem],
        seen: bool,
        site: Site,
    ) -> Result<Expr, Error> {
        let empty = || self.new_copy(class, Vec::new(), site);
        if items.is_empty() {
            return Ok(empty());
        }
        let (setitem, key_rep, value_rep) = self.dict_setitem(class);
        let mut stmts = Vec::new();
        let target = (seen && items.len() * 2 > BIG_SET).then(|| self.hold(&mut stmts, empty()));
        // The keys and the values run in turns, and each array takes its
        // items from the locals that keep them.
        let (mut keys, mut values) = (Vec::new(), Vec::new());
        for item in items {
            let key = item.key.as_ref().expect("an item with a key");
            let key = self.literal_item(key, key_rep)?;
            let value = self.literal_item(&item.value, value_rep)?;
            match target {
                Some(target) => stmts.push(Stmt::Expr(self.call_own(
                    setitem,
                    read(target),
                    vec![key, value],
                    site,
                ))),
                None => {
                    keys.push(self.kept(&mut stmts, key));
                    values.push(self.kept(&mut stmts, value));
                }
            }
        }
        if let Some(target) = target {
            return Ok(Expr::block(stmts, read(target)));
        }
        Ok(Expr::block(
            stmts,
            self.dict_done(class, (keys, values), site),
        ))
    }

    /// A new `dict` of `class` with `keys` and `values`, which the method
    /// `done` puts in. The array of the keys runs before the array of the
    /// values.
    pub(super) fn dict_done(
        &self,
        class: ClassId,
        (keys, values): (Vec<Expr>, Vec<Expr>),
        site: Site,
    ) -> Expr {
        let done = self.method_func(class, "done").expect("Dict has done");
        let params = self.funcs.borrow().get(done).params.clone();
        let [_, Rep::Array(key_array), Rep::Array(value_array)] = params[..] else {
            unreachable!("done takes an array of keys and an array of values");
        };
        let args = vec![
            self.new_copy(class, Vec::new(), site),
            Expr::Array {
                array: key_array,
                items: keys,
            },
            Expr::Array {
                array: value_array,
                items: values,
            },
        ];
        generated_call(done, args, Rep::Object(class), site)
    }

    /// The method `__setitem__` of the copy `class` of `Dict`, with the
    /// rep of its keys and the rep of its values.
    pub(super) fn dict_setitem(&self, class: ClassId) -> (FuncId, Rep, Rep) {
        let setitem = self
            .method_func(class, "__setitem__")
            .expect("Dict has __setitem__");
        let funcs = self.funcs.borrow();
        let [_, key_rep, value_rep] = funcs.get(setitem).params[..] else {
            unreachable!("__setitem__ takes a key and a value");
        };
        (setitem, key_rep, value_rep)
    }

    /// `value`, or the read of a local that `stmts` gives it, so that it
    /// runs where `stmts` runs. A constant has nothing to run.
    pub(super) fn kept(&self, stmts: &mut Vec<Stmt>, value: Expr) -> Expr {
        match value {
            Expr::Str(_)
            | Expr::Int(_)
            | Expr::Float(_)
            | Expr::Bool(_)
            | Expr::None
            | Expr::MachineConst { .. } => value,
            value => read(self.hold(stmts, value)),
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
    fn container(&self, node: &ast::Expr) -> Result<Expr, Error> {
        self.display_in(node, SetUse::Tested)
    }

    /// `node`, which `used` takes when it is a display of a `set`.
    fn display_in(&self, node: &ast::Expr, used: SetUse) -> Result<Expr, Error> {
        let value = match node {
            ast::Expr::Set(set) => self.expr_by(node, || match self.substitute(node) {
                Some(value) => Ok(value),
                None => self.set(node, set, Some(used)),
            })?,
            _ => self.expr(node)?,
        };
        Ok(self.items_only(value))
    }

    /// A display of a `set`. The items go in in order, as `BUILD_SET` puts
    /// them. CPython makes a `frozenset` of a display of constants, once
    /// from the items and once more from the order of the first one, as
    /// the merge of the constants of the code does. A `for` takes that
    /// `frozenset`, and a display of more than two items puts its items in
    /// an empty `set`, as `set_merge` does. A display of more than
    /// `BIG_SET` items whose `hash` may call a method starts from an empty
    /// `set`, and each item goes in right after it runs. `used` is what takes
    /// the display, when it is a `for`, a comprehension or an `in`.
    fn set(
        &self,
        expr: &ast::Expr,
        set: &ast::ExprSet,
        used: Option<SetUse>,
    ) -> Result<Expr, Error> {
        let class = self
            .copy_of(expr)
            .ok_or_else(|| unsupported(set, "a set of this type"))?;
        let site = self.site(expr.range());
        let done = self.method_func(class, "done").expect("Set has done");
        let params = self.funcs.borrow().get(done).params.clone();
        let [_, Rep::Array(array)] = params[..] else {
            unreachable!("done takes an array");
        };
        let item = self.array_arg(array).rep;
        let constant = set.elts.iter().all(is_constant);
        let seen = match expr_shape(self.model(), expr) {
            Some(Shape::Set(item)) => self.hash_may_call(*item),
            _ => true,
        };
        let first = if set.elts.len() > BIG_SET && seen {
            0
        } else {
            first_starred(&set.elts)
        };
        let (before, after) = set.elts.split_at(first);
        let items = before
            .iter()
            .map(|elt| self.literal_item(elt, item))
            .collect::<Result<_, _>>()?;
        let args = vec![
            self.new_copy(class, Vec::new(), site),
            Expr::Array { array, items },
        ];
        let built = generated_call(done, args, Rep::Object(class), site);
        if !after.is_empty() {
            return self.starred_set(class, built, after, site);
        }
        let method = |name, value| {
            let func = self.method_func(class, name).expect("a method of Set");
            generated_call(func, vec![value], Rep::Object(class), site)
        };
        Ok(match used {
            Some(SetUse::Tested) => built,
            Some(SetUse::Iterated) if constant => method("frozen", built),
            None if constant && set.elts.len() > 2 => method("copy", method("frozen", built)),
            _ => built,
        })
    }

    /// `built`, a `set` of `class`, with the items of `elts` after it, the
    /// rest of a display from its first starred item on, or the whole of a
    /// long display. As `SET_UPDATE` and `SET_ADD` do, a starred item puts
    /// its items in the `set` as `update` does, and another one goes in as
    /// `add` does.
    fn starred_set(
        &self,
        class: ClassId,
        built: Expr,
        elts: &[ast::Expr],
        site: Site,
    ) -> Result<Expr, Error> {
        let item = self.iterator_item(Rep::Object(class)).expect("a set");
        let add = self.method_func(class, "add").expect("Set has add");
        let put_item = |set, elt: &ast::Expr| {
            let value = self.literal_item(elt, item)?;
            Ok(self.call_own(add, read(set), vec![value], site))
        };
        let spread = |stmts: &mut Vec<Stmt>, set, (node, value): (&ast::Expr, Expr)| {
            let put = self.each_other(class, (node, value), &|other| {
                let put = self.set_update_from(class, read(set), (node, other), site)?;
                Ok(Expr::after(put, Expr::None))
            })?;
            stmts.push(Stmt::Expr(put));
            Ok(())
        };
        self.put_rest(built, elts, &put_item, &spread)
    }

    /// A call of `set`, which makes a `set` of the type that the checker
    /// gives, as [`Self::new_set`] fills it.
    fn set_call(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let class = self
            .copy_of(call)
            .ok_or_else(|| unsupported(call, "a set of this type"))?;
        let arg = match (&call.arguments.args[..], &call.arguments.keywords[..]) {
            ([], []) => None,
            ([arg], []) if !arg.is_starred_expr() => Some(arg),
            _ => return Err(unsupported(call, "a call of set with these arguments")),
        };
        self.new_set(call, class, arg)
    }

    /// `frozenset()` or `frozenset(x)` of an iterable, a `frozenset` that
    /// holds a new `set` of the items. A `frozenset` gives itself, as in
    /// CPython.
    pub(super) fn frozenset_call(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let class = self
            .copy_of(call)
            .ok_or_else(|| unsupported(call, "a frozenset of this type"))?;
        let arg = match (&call.arguments.args[..], &call.arguments.keywords[..]) {
            ([], []) => None,
            ([arg], []) if !arg.is_starred_expr() => Some(arg),
            _ => {
                return Err(unsupported(
                    call,
                    "a call of frozenset with these arguments",
                ));
            }
        };
        let site = self.site(call.range());
        let set = self.prelude_class_named("set", "Set");
        let set = match arg {
            Some(arg) if self.copy_of(arg) == Some(class) => return self.expr(arg),
            arg => self.new_set(call, set, arg)?,
        };
        Ok(self.new_copy(class, vec![set], site))
    }

    /// `dict()` or `dict(x)` of a `dict` or of an iterable of pairs, each
    /// with keyword arguments or not, a new `dict` of the type that the
    /// checker gives the call. The arguments run first. Then the `dict`
    /// takes the items of `x` and the keyword arguments, in order, as
    /// `dict_vectorcall` does.
    pub(super) fn dict_call(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let class = self
            .copy_of(call)
            .filter(|&class| self.is_copy(class, "dict", "Dict"))
            .ok_or_else(|| unsupported(call, "a dict of this type"))?;
        let site = self.site(call.range());
        let (stmts, arg, keywords) = self.dict_args((call, "dict"), class, &call.arguments.args)?;
        let mut dict = self.new_copy(class, Vec::new(), site);
        if let Some(arg) = arg {
            dict = self.dict_put(class, dict, arg, site)?;
        }
        if let Some([keys, values]) = keywords {
            let put = self
                .method_func(class, "put_items")
                .expect("Dict has put_items");
            dict = generated_call(put, vec![dict, keys, values], Rep::Object(class), site);
        }
        Ok(Expr::block(stmts, dict))
    }

    /// `d.update(x)` of a `dict` or of an iterable of pairs, with keyword
    /// arguments or not, where `receiver` is the value of `d` and `args`
    /// are the positional arguments. As in `dict_update_common`, the
    /// `dict` takes the items of `x` and then merges the keyword arguments.
    pub(super) fn dict_update(
        &self,
        call: &ast::ExprCall,
        receiver: Expr,
        args: &[ast::Expr],
    ) -> Result<Expr, Error> {
        let class = receiver
            .rep()
            .class()
            .expect("the receiver of a method of Dict");
        let site = self.site(call.range());
        let mut stmts = Vec::new();
        let target = self.hold(&mut stmts, receiver);
        let (held, arg, keywords) = self.dict_args((call, "update of dict"), class, args)?;
        stmts.extend(held);
        if let Some(arg) = arg {
            stmts.push(Stmt::Expr(self.dict_put(class, read(target), arg, site)?));
        }
        if let Some([keys, values]) = keywords {
            let put = self
                .method_func(class, "update_items")
                .expect("Dict has update_items");
            let put = self.call_own(put, read(target), vec![keys, values], site);
            stmts.push(Stmt::Expr(put));
        }
        Ok(Expr::block(stmts, Expr::None))
    }

    /// `dict.fromkeys(x)` or `dict.fromkeys(x, value)`, a new `dict` of the
    /// type that the checker gives the call, with each item of the iterable
    /// `x` as a key of `value`, or of `None`. As in `_PyDict_FromKeys`, a
    /// `dict` and a `set` give their keys with the hashes that they keep,
    /// and another iterable gives each key to `hash` as it comes.
    pub(super) fn dict_fromkeys(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let class = self
            .copy_of(call)
            .filter(|&class| self.is_copy(class, "dict", "Dict"))
            .ok_or_else(|| unsupported(call, "a dict of this type"))?;
        let (arg, value) = match (&call.arguments.args[..], &call.arguments.keywords[..]) {
            ([arg], []) if !arg.is_starred_expr() => (arg, None),
            ([arg, value], []) if !arg.is_starred_expr() && !value.is_starred_expr() => {
                (arg, Some(value))
            }
            _ => {
                return Err(unsupported(
                    call,
                    "a call of dict.fromkeys with these arguments",
                ));
            }
        };
        let site = self.site(call.range());
        let from_keys = self
            .method_func(class, "from_keys")
            .expect("Dict has from_keys");
        let params = self.funcs.borrow().get(from_keys).params.clone();
        let [_, _, value_rep] = params[..] else {
            unreachable!("from_keys takes an iterator and a value");
        };
        let mut stmts = Vec::new();
        let keys = read(self.hold(&mut stmts, self.expr(arg)?));
        let value = match value {
            Some(value) => self.literal_item(value, value_rep)?,
            None => self
                .coerce(Expr::None, value_rep)
                .ok_or_else(|| unsupported(call, "a dict of this type"))?,
        };
        let value = self.hold(&mut stmts, value);
        let step = |keys| {
            let dict = self.new_copy(class, Vec::new(), site);
            let (function, keys) = match keys {
                Other::Set(keys) => ("fromkeys_set", keys),
                Other::Dict(keys) => ("fromkeys_dict", keys),
                Other::Iter(it) => {
                    return Ok(self.call_own(from_keys, dict, vec![it, read(value)], site));
                }
            };
            self.module_call_at("dict", arg, function, vec![dict, keys, read(value)], site)
        };
        let dict = self.each_other(class, (arg, keys), &step)?;
        Ok(Expr::block(stmts, dict))
    }

    /// The values of `args` and of the keyword arguments of `call`, a call
    /// of `name` that puts items in a `dict` of `class`, in the order of
    /// the call. The positional argument comes as [`Self::dict_arg`] gives
    /// it, and the keyword arguments come as an array of keys and an array
    /// of values, which `Dict.put_items` and `Dict.update_items` take.
    fn dict_args<'n>(
        &self,
        (call, name): (&ast::ExprCall, &str),
        class: ClassId,
        args: &'n [ast::Expr],
    ) -> Result<DictArgs<'n>, Error> {
        let (mut stmts, arg) = match args {
            [] => (Vec::new(), None),
            [arg] if !arg.is_starred_expr() => {
                let (stmts, value) = self.dict_arg(class, arg)?;
                (stmts, Some((arg, value)))
            }
            _ => {
                let what = format!("a call of {name} with these arguments");
                return Err(unsupported(call, &what));
            }
        };
        let put = self
            .method_func(class, "put_items")
            .expect("Dict has put_items");
        let params = self.funcs.borrow().get(put).params.clone();
        let [_, Rep::Array(key_array), Rep::Array(value_array)] = params[..] else {
            unreachable!("put_items takes an array of keys and an array of values");
        };
        let (key_rep, value_rep) = (
            self.array_arg(key_array).rep,
            self.array_arg(value_array).rep,
        );
        let (mut keys, mut values) = (Vec::new(), Vec::new());
        for keyword in &call.arguments.keywords {
            let Some(name) = &keyword.arg else {
                let what = format!("a call of {name} with ** arguments");
                return Err(unsupported(keyword, &what));
            };
            let key = self
                .coerce(Expr::Str(name.id.to_string()), key_rep)
                .ok_or_else(|| unsupported(keyword, "a key of this type"))?;
            keys.push(key);
            let value = self.literal_item(&keyword.value, value_rep)?;
            values.push(self.kept(&mut stmts, value));
        }
        if keys.is_empty() {
            return Ok((stmts, arg, None));
        }
        let keys = Expr::Array {
            array: key_array,
            items: keys,
        };
        let values = Expr::Array {
            array: value_array,
            items: values,
        };
        Ok((stmts, arg, Some([keys, values])))
    }

    /// The call that puts the items of `value`, the value of `arg`, in
    /// `target`, a `dict` of `class`, and gives `target`. A `dict` merges
    /// its table, and an iterable gives its pairs in turn.
    fn dict_put(
        &self,
        class: ClassId,
        target: Expr,
        (arg, value): (&ast::Expr, Expr),
        site: Site,
    ) -> Result<Expr, Error> {
        let object = Rep::Object(class);
        let method = |name, args| {
            let func = self.method_func(class, name).expect("a method of Dict");
            generated_call(func, args, object, site)
        };
        Ok(if value.rep() == object {
            method("from_dict", vec![target, value])
        } else {
            let it = self.iter_from(arg, value, self.site(arg.range()))?;
            method("from_pairs", vec![target, it])
        })
    }

    /// The value of `arg`, the positional argument of a call of `dict`
    /// that makes a `dict` of `class`, with the statements that run it.
    /// CPython merges an object with a method `keys` as a mapping, and
    /// the compiler takes a `dict` of the type of the call alone.
    fn dict_arg(&self, class: ClassId, arg: &ast::Expr) -> Result<(Vec<Stmt>, Expr), Error> {
        let mut stmts = Vec::new();
        let value = read(self.hold(&mut stmts, self.expr(arg)?));
        if value.rep() == Rep::Object(class) {
            return Ok((stmts, value));
        }
        let shape = expr_shape(self.model(), arg);
        let mut classes = match value.rep() {
            Rep::Object(class) => self.descendants(class),
            _ => self.classes_in(shape.clone()),
        };
        if (self.structure(arg)).is_some_and(|structure| structure.kind == Kind::Iterator) {
            classes.retain(|class| self.program_method(*class, "__next__").is_some());
        }
        let dict = |class: &ClassId| self.is_copy(*class, "dict", "Dict");
        if classes.iter().any(dict) {
            return Err(unsupported(arg, "a dict of a mapping of this type"));
        }
        let mapping = |class: &ClassId| self.classes.borrow().may_have_attribute(*class, "keys");
        if classes.iter().any(mapping) {
            return Err(unsupported(arg, "a dict of an object with keys"));
        }
        if !shape
            .and_then(|shape| self.item_shape(shape))
            .is_some_and(|item| is_pair(&item))
        {
            return Err(unsupported(arg, "a dict of items of this type"));
        }
        Ok((stmts, value))
    }

    /// `list()`, an empty list, or `list(x)`, a new list of the items of
    /// the iterable `x`, in the list type that the checker gives the call.
    fn list_builtin(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let class = self
            .rep_of(expr_shape(self.model(), call))
            .and_then(|rep| self.list_class(rep))
            .ok_or_else(|| unsupported(call, "a list of this type"))?;
        match (&call.arguments.args[..], &call.arguments.keywords[..]) {
            ([], []) => self.list_of_items(class, &[], self.site(call.range())),
            ([arg], []) if !arg.is_starred_expr() => {
                let value = self.expr(arg)?;
                if value.rep() != Rep::Object(class) {
                    return self.items_list(call, arg, value);
                }
                let copy = self.method_func(class, "copy").expect("List has copy");
                Ok(generated_call(
                    copy,
                    vec![value],
                    Rep::Object(class),
                    self.site(call.range()),
                ))
            }
            _ => Err(unsupported(call, "a call of list with these arguments")),
        }
    }

    /// `tuple()`, the empty tuple, or `tuple(x)`, a new tuple of the items
    /// of the iterable `x`. A tuple that is never a `NamedTuple` gives
    /// itself, as CPython does for an exact `tuple`. The checker gives the
    /// call a fixed length when it knows the length, as for a `str` literal.
    fn tuple_builtin(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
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

    /// A new `set` of `class`, empty, or with the items of the iterable
    /// `arg`, for `call`.
    fn new_set(
        &self,
        call: &ast::ExprCall,
        class: ClassId,
        arg: Option<&ast::Expr>,
    ) -> Result<Expr, Error> {
        let site = self.site(call.range());
        let empty = || self.new_copy(class, Vec::new(), site);
        let Some(arg) = arg else {
            return Ok(empty());
        };
        let value = self.expr(arg)?;
        let mut stmts = Vec::new();
        let held = self.hold(&mut stmts, empty());
        let put = self.set_update_with(class, read(held), (arg, value), site)?;
        stmts.push(Stmt::Expr(put));
        Ok(Expr::block(stmts, read(held)))
    }

    /// The copy of a generic class of the prelude whose object `expr` gives,
    /// and `None` for an `expr` of another type.
    pub(super) fn copy_of<N: HasType>(&self, expr: &N) -> Option<ClassId> {
        let class = self.rep_of(expr_shape(self.model(), expr))?.class()?;
        self.copy_file(class).map(|_| class)
    }

    /// Refuses the text `value` of the literal `node` when it may hold a
    /// surrogate. The parser reads the escape of a lone surrogate, as in
    /// "\ud800", as U+FFFD. Python keeps the surrogate, and printing it
    /// raises UnicodeEncodeError.
    pub(super) fn check_surrogate(&self, node: &impl Ranged, value: &str) -> Result<(), Error> {
        let source = self
            .source()
            .get(std::ops::Range::<usize>::from(node.range()));
        if value.contains('\u{fffd}') && source.is_none_or(has_surrogate_escape) {
            return Err(unsupported(node, "a str with the escape of a surrogate"));
        }
        Ok(())
    }

    /// An f-string.
    fn fstring(&self, node: &ast::ExprFString) -> Result<Expr, Error> {
        let mut parts: Vec<Expr> = Vec::new();
        for part in &node.value {
            match part {
                ast::FStringPartRef::Literal(s) => {
                    self.check_surrogate(node, &s.value)?;
                    push_literal(&mut parts, &s.value);
                }
                ast::FStringPartRef::FString(f) => {
                    self.fstring_elements(node, &f.elements, &mut parts)?
                }
            }
        }
        let site = self.site(node.range());
        Ok(joined(parts, site))
    }

    /// Pushes to `parts` the text of each of `elements`, the literals and
    /// the replacement fields of an f-string or of its format.
    fn fstring_elements(
        &self,
        node: &ast::ExprFString,
        elements: &ast::InterpolatedStringElements,
        parts: &mut Vec<Expr>,
    ) -> Result<(), Error> {
        for element in elements {
            match element {
                ast::InterpolatedStringElement::Literal(l) => {
                    self.check_surrogate(node, &l.value)?;
                    push_literal(parts, &l.value);
                }
                ast::InterpolatedStringElement::Interpolation(field) => {
                    if let Some(debug) = &field.debug_text {
                        push_literal(parts, debug.as_str());
                    }
                    match self.replacement(node, field)? {
                        Expr::Str(text) => push_literal(parts, &text),
                        value => parts.push(value),
                    }
                }
            }
        }
        Ok(())
    }

    /// The text of `field`, a replacement field of an f-string. The
    /// conversion runs before the fields of the format, and `=` without a
    /// conversion and a format asks for the `repr`.
    fn replacement(
        &self,
        node: &ast::ExprFString,
        field: &ast::InterpolatedElement,
    ) -> Result<Expr, Error> {
        let mut value = self.expr(&field.expression)?;
        let conversion = match field.conversion {
            ast::ConversionFlag::None
                if field.debug_text.is_some() && field.format_spec.is_none() =>
            {
                ast::ConversionFlag::Repr
            }
            conversion => conversion,
        };
        match conversion {
            ast::ConversionFlag::None => {}
            ast::ConversionFlag::Str => {
                value = self.str_of(value, &field.expression, field.range())?;
            }
            ast::ConversionFlag::Repr => {
                value = self.repr_of(value, &field.expression, field.range())?;
            }
            ast::ConversionFlag::Ascii => {
                let repr = self.repr_of(value, &field.expression, field.range())?;
                value = self.prelude_call_at(
                    "builtins",
                    "ascii_of",
                    vec![repr],
                    self.site(field.range()),
                )?;
            }
        }
        let spec = match &field.format_spec {
            Some(spec) => {
                let mut parts = Vec::new();
                self.fstring_elements(node, &spec.elements, &mut parts)?;
                joined(parts, self.site(spec.range()))
            }
            None => Expr::Str(String::new()),
        };
        self.format_of(&field.expression, value, spec, field.range())
    }

    /// The `str` of `lowered`, the value of `node`. The conversion covers
    /// `range`.
    pub(super) fn str_of(
        &self,
        lowered: Expr,
        node: &ast::Expr,
        range: TextRange,
    ) -> Result<Expr, Error> {
        let lowered = self.as_seen(lowered);
        match lowered.rep() {
            Rep::Str => Ok(plain(lowered)),
            Rep::Int | Rep::Float | Rep::Bool => Ok(Expr::StrOf {
                operand: Box::new(lowered),
                site: self.site(range),
            }),
            Rep::None | Rep::StrOrNone => {
                let value = self.coerce(lowered, Rep::StrOrNone).expect("a str or None");
                self.prelude_call_at("str", "str_or_none", vec![value], self.site(range))
            }
            Rep::I64 | Rep::I32 | Rep::Array(_) => Err(unsupported(node, "str of this type")),
            Rep::Func(_) if !self.is_builtin_func(node) => {
                Err(unsupported(node, "str of a function"))
            }
            Rep::Func(_) => self.repr_at(lowered, self.site(range)),
            Rep::Uniform => {
                let shape = self.uniform_shape(node, range)?;
                for class in self.str_classes_in(shape) {
                    self.class_conversion(class, false);
                }
                Ok(Expr::UniformStr {
                    value: Box::new(lowered),
                    site: self.site(range),
                })
            }
            // The `str` of a list is its `repr`.
            rep if self.list_class(rep).is_some() => self.repr_of(lowered, node, range),
            Rep::Object(_) | Rep::ObjectOrNone(_) => {
                self.refuse_function_repr(node, range, false)?;
                let func = self
                    .object_str(lowered.rep())?
                    .expect("the str of an object");
                Ok(generated_call(
                    func,
                    vec![lowered],
                    Rep::Str,
                    self.site(range),
                ))
            }
        }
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

    /// `expr`, the subscript `sub` of `value`, the lowered `sub.value`.
    fn subscript(
        &self,
        expr: &ast::Expr,
        sub: &ast::ExprSubscript,
        value: Expr,
    ) -> Result<Expr, Error> {
        if let Some(class) = self.tuple_object(value.rep()) {
            return self.tuple_item(sub, value, class);
        }
        if let Some(class) = value.rep().class()
            && self.copy_file(class).is_some()
            && let ast::Expr::Slice(slice) = &*sub.slice
        {
            let sliced = self.copy_slice(sub, value, slice)?;
            // The checker may know the length of a slice of a tuple.
            let rep = (self.tuple_copy(sliced.rep()))
                .and_then(|_| self.rep_of(expr_shape(self.model(), expr)))
                .filter(|rep| self.tuple_object(*rep).is_some());
            return match rep {
                Some(rep) => (self.coerce(sliced, rep))
                    .ok_or_else(|| unsupported(expr, "a slice of this type")),
                None => Ok(sliced),
            };
        }
        if self.tuple_copy(value.rep()).is_some() {
            let index = self.int_operand(&sub.slice)?;
            return self.special_getitem(sub, value, index);
        }
        if value.rep().class().is_some() {
            let index = match self.list_object(value.rep()) {
                Some(_) => self.int_operand(&sub.slice)?,
                None => self.expr(&sub.slice)?,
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
                    .ok_or_else(|| unsupported(expr, "a subscript of this type"))?;
                let call = (value, vec![self.expr(&sub.slice)?]);
                let site = self.site(sub.range());
                let structure = (&*sub.value, structure);
                let ret = (ret, None);
                return Ok(self.structural_method(structure, Method::Item, call, ret, site));
            }
            _ => {}
        }
        if value.rep() != Rep::Str {
            return Err(unsupported(&*sub.value, "a subscript of this type"));
        }
        if let ast::Expr::Slice(slice) = &*sub.slice {
            // `None` stands for a bound that the slice leaves out.
            let bound = |bound: &Option<Box<ast::Expr>>| match bound.as_deref() {
                None | Some(ast::Expr::NoneLiteral(_)) => Ok(None),
                Some(bound) => self.int_operand(bound).map(Box::new).map(Some),
            };
            if slice.step.is_some() {
                let args = (self.list_slice_bounds(slice)?.into_iter())
                    .map(|part| {
                        self.coerce(part, Rep::Uniform)
                            .expect("a uniform value holds any value")
                    })
                    .collect::<Vec<_>>();
                let args = std::iter::once(value).chain(args).collect();
                return self.prelude_call(sub, "str", "slice_step", args);
            }
            return Ok(Expr::Slice {
                value: Box::new(value),
                start: bound(&slice.lower)?,
                stop: bound(&slice.upper)?,
                site: self.site(sub.range()),
            });
        }
        let index = self.int_operand(&sub.slice)?;
        Ok(Expr::Index {
            value: Box::new(value),
            index: Box::new(index),
            site: self.site(sub.range()),
        })
    }

    /// `expr`, the binary operator `b` on its lowered operands.
    fn bin_op(
        &self,
        expr: &ast::Expr,
        b: &ast::ExprBinOp,
        left: Expr,
        right: Expr,
    ) -> Result<Expr, Error> {
        if self.has_protocol_operand([(&left, &b.left), (&right, &b.right)]) {
            let ret = self.result_rep(expr)?;
            let operands = [(left, &*b.left), (right, &*b.right)];
            let owned = expr.clone();
            return self.protocol_arith(expr, (b.op, false), operands, ret, move |this, l, r| {
                let ast::Expr::BinOp(b) = &owned else {
                    unreachable!("the node of a binary operator");
                };
                this.bin_op(&owned, b, l, r)
            });
        }
        if let (ast::Operator::Add, Some(xs), Some(ys)) = (
            b.op,
            self.list_class(left.rep()),
            self.list_class(right.rep()),
        ) && xs != ys
        {
            return self.mixed_concat(expr, left, right);
        }
        if self.is_view_operator(b.op, [left.rep(), right.rep()]) {
            let class = self.copy_of(b);
            return self.view_operator(b, b.op, class, (left, &*b.left), (right, &*b.right));
        }
        self.binary(b, (b.op, false), (left, &*b.left), (right, &*b.right))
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

    /// The function that gives the `str` of a value of `rep`, for an object
    /// or an object or `None`, and `None` for the other reps. An object may
    /// be null.
    pub(super) fn object_str(&self, rep: Rep) -> Result<Option<FuncId>, Error> {
        match rep {
            Rep::Object(class) | Rep::ObjectOrNone(class) => {
                self.or_none_conversion(class, false).map(Some)
            }
            _ => Ok(None),
        }
    }

    /// A chain of comparisons, where every operand is a `str`, or every
    /// operand is a number. When one operand is a `float`, every operand
    /// becomes a `float`, which is exact for an `int`.
    fn compare(&self, c: &ast::ExprCompare) -> Result<Expr, Error> {
        // CPython compares a view of the keys or of the items of a `dict` as
        // a `set`, which the compiler does for the view of a `dict` alone. A
        // `KeysView` or an `ItemsView` may be the view of a mapping of the
        // program.
        let structural_view = |node: &ast::Expr| {
            let structure = self.structure(node).map(|structure| structure.kind);
            matches!(structure, Some(Kind::KeysView | Kind::ItemsView))
        };
        let compares = |op: &ast::CmpOp| {
            !matches!(
                op,
                ast::CmpOp::In | ast::CmpOp::NotIn | ast::CmpOp::Is | ast::CmpOp::IsNot
            )
        };
        if !self.in_prelude()
            && c.ops
                .iter()
                .zip(c.operands.windows(2))
                .any(|(op, pair)| compares(op) && pair.iter().any(structural_view))
        {
            return Err(unsupported(c, "a comparison of a view of a mapping"));
        }
        if let ([op @ (ast::CmpOp::Is | ast::CmpOp::IsNot)], [left, right]) =
            (&*c.ops, &*c.operands)
        {
            let is = match (left, right) {
                (ast::Expr::NoneLiteral(_), value) | (value, ast::Expr::NoneLiteral(_)) => {
                    let mut value = self.expr(value)?;
                    // A place that changed after the test of its type may
                    // be `None` now.
                    let result = value.result_mut();
                    if let Expr::Expect { value, .. } = result {
                        *result = std::mem::replace(value, Expr::None);
                    }
                    Expr::IsNone(Box::new(value))
                }
                _ => {
                    // A value that the checker narrows to `None` has no
                    // reference, and gets the null of the other class.
                    let reference =
                        |node: &ast::Expr, value: Expr, other: Rep| match (value.rep(), other) {
                            (rep, _) if rep.class().is_some() || rep.func().is_some() => {
                                Some(value)
                            }
                            (Rep::Uniform, other)
                                if self.always_object(node) || self.never_shared(other) =>
                            {
                                Some(value)
                            }
                            (Rep::None, Rep::Object(class) | Rep::ObjectOrNone(class)) => {
                                self.coerce(value, Rep::ObjectOrNone(class))
                            }
                            _ => None,
                        };
                    let (left_value, right_value) = (self.expr(left)?, self.expr(right)?);
                    // `NotImplemented` is no other value, so a uniform value
                    // is it when it is the same reference.
                    // A member of an `IntEnum` or of a `StrEnum` is an object
                    // of its own, and so is the value on the other side when
                    // it is the member.
                    let member = |node: &ast::Expr| {
                        expr_shape(self.model(), node)
                            .is_some_and(|shape| self.primitive_enum_of(&shape).is_some())
                    };
                    // `True` and `False` are two objects, each with one
                    // boxed value.
                    let fixed = [&left_value, &right_value].iter().any(|value| {
                        matches!(value, Expr::NotImplemented) || value.rep() == Rep::Bool
                    }) || member(left)
                        || member(right);
                    let needs_test =
                        !fixed && self.is_needs_test([(left, &left_value), (right, &right_value)]);
                    let pair = if fixed || needs_test {
                        let uniform = |value| self.coerce(value, Rep::Uniform);
                        uniform(left_value).zip(uniform(right_value))
                    } else {
                        let (left_rep, right_rep) = (left_value.rep(), right_value.rep());
                        reference(left, left_value, right_rep).zip(reference(
                            right,
                            right_value,
                            left_rep,
                        ))
                    };
                    let (left, right) = pair
                        .ok_or_else(|| unsupported(c, "is between values that are not objects"))?;
                    // An adapter is the function that it calls, as the
                    // checker sees one value where the code has two. A
                    // `fixed` side is no function.
                    let may_be_func = |rep: Rep| rep.func().is_some() || rep == Rep::Uniform;
                    // The class `str` as a function is an adapter too.
                    let may_be_class = |rep: Rep| {
                        may_be_func(rep)
                            || rep.class().is_some_and(|class| self.is_type_copy(class))
                    };
                    let (l, r) = (left.rep(), right.rep());
                    if needs_test {
                        self.uniform_is(left, right, self.site(c.range()))
                    } else if !fixed
                        && (may_be_func(l) && may_be_class(r) || may_be_class(l) && may_be_func(r))
                    {
                        let unwrap = |value| {
                            let value = self.coerce(value, Rep::Uniform).expect("a uniform value");
                            Expr::Unwrap(Box::new(value))
                        };
                        Expr::Is(Box::new(unwrap(left)), Box::new(unwrap(right)))
                    } else {
                        Expr::Is(Box::new(left), Box::new(right))
                    }
                }
            };
            return Ok(match op {
                ast::CmpOp::Is => is,
                _ => Expr::Not(Box::new(is)),
            });
        }
        if let ([op @ (ast::CmpOp::In | ast::CmpOp::NotIn)], [left, right]) =
            (&*c.ops, &*c.operands)
        {
            let sub = self.expr(left)?;
            let s = self.container(right)?;
            let is_in = match self.union_reps(&s, right) {
                None => self.contains(c, (sub, left), (s, right))?,
                Some(reps) => {
                    let mut stmts = Vec::new();
                    let sub = self.hold_value(&mut stmts, sub);
                    let is_in = self.by_reps(self.site(c.range()), [(s, reps)], &|[s]| {
                        self.contains(c, (read_held(sub), left), (s, right))
                    })?;
                    Expr::block(stmts, is_in)
                }
            };
            return Ok(match op {
                ast::CmpOp::In => is_in,
                _ => Expr::Not(Box::new(is_in)),
            });
        }
        let ops = c
            .ops
            .iter()
            .map(|op| match op {
                ast::CmpOp::Eq => Ok(CmpOp::Eq),
                ast::CmpOp::NotEq => Ok(CmpOp::Ne),
                ast::CmpOp::Lt => Ok(CmpOp::Lt),
                ast::CmpOp::LtE => Ok(CmpOp::Le),
                ast::CmpOp::Gt => Ok(CmpOp::Gt),
                ast::CmpOp::GtE => Ok(CmpOp::Ge),
                _ => Err(unsupported(c, "this comparison")),
            })
            .collect::<Result<Vec<_>, _>>()?;
        let operands = std::iter::once(c.first_operand())
            .chain(c.comparators())
            .map(|operand| Ok((self.expr(operand)?, operand)))
            .collect::<Result<Vec<_>, Error>>()?;
        if ops.iter().any(|op| !matches!(op, CmpOp::Eq | CmpOp::Ne)) {
            let reps = (operands.iter())
                .map(|(value, node)| self.union_reps(value, node))
                .collect::<Vec<_>>();
            if reps.iter().any(Option::is_some) {
                let reps = (operands.iter().zip(reps))
                    .map(|((value, _), reps)| reps.unwrap_or_else(|| vec![value.rep()]))
                    .collect();
                if let [op] = *ops {
                    let pair: Vec<_> = operands.into_iter().zip(reps).collect();
                    let Ok(
                        [
                            ((left, left_node), left_reps),
                            ((right, right_node), right_reps),
                        ],
                    ) = <[_; 2]>::try_from(pair)
                    else {
                        unreachable!("a comparison has two operands");
                    };
                    let pair = [
                        ((left, left_reps), left_node),
                        ((right, right_reps), right_node),
                    ];
                    return self.by_pair(self.site(c.range()), pair, &|[l, r]| {
                        self.compare_lowered(c, vec![op], vec![(l, left_node), (r, right_node)])
                    });
                }
                return self.union_chain(c, ops, operands, reps);
            }
        }
        self.compare_lowered(c, ops, operands)
    }

    /// The chain of comparisons `c`, with `ops` and the lowered `operands`,
    /// each with its node and the reps of the types it may have. Each test
    /// splits its two operands by type, and an operand runs only when the
    /// tests before it hold, as in CPython.
    fn union_chain(
        &self,
        c: &ast::ExprCompare,
        ops: Vec<CmpOp>,
        operands: Vec<(Expr, &ast::Expr)>,
        reps: Vec<Vec<Rep>>,
    ) -> Result<Expr, Error> {
        let operands = (operands.into_iter().zip(reps))
            .map(|((operand, node), reps)| (operand, (reps, node)))
            .collect();
        self.chain(ops, operands, |op, left, right| {
            let ((left, (left_reps, left_node)), (right, (reps, node))) = (left, right);
            let pair = [((left, left_reps), left_node), ((right, reps), node)];
            let test = self.by_pair(self.site(c.range()), pair, &|[left, right]| {
                self.compare_lowered(c, vec![op], vec![(left, left_node), (right, node)])
            })?;
            match test.rep() {
                Rep::Bool => Ok(test),
                _ => Err(unsupported(c, "a chain of comparisons of this type")),
            }
        })
    }

    /// `sub in s` of the comparison `c`, with each operand lowered beside
    /// its node.
    fn contains(
        &self,
        c: &ast::ExprCompare,
        (sub, left): (Expr, &ast::Expr),
        (s, right): (Expr, &ast::Expr),
    ) -> Result<Expr, Error> {
        if let Some(protocol) = self.protocol_value(&s, right) {
            let (owned, left, right) = (c.clone(), left.clone(), right.clone());
            let args = (vec![sub, s], 1, Rep::Bool);
            return self.protocol_op(c, &protocol, args, move |this, ops| {
                let [sub, s] = <[Expr; 2]>::try_from(ops).ok().expect("two operands");
                this.contains(&owned, (sub, &left), (s, &right))
            });
        }
        if let Some(class) = self.tuple_object(s.rep()) {
            return self.tuple_contains(sub, s, (class, self.site(c.range())));
        }
        if self.flag_of(right).is_some() {
            return self.flag_contains((sub, left), (s, right));
        }
        if s.rep() == Rep::Uniform
            && let Some(structure) = self.structure(right)
        {
            if structure.kind == Kind::ItemsView && !self.is_pair(sub.rep()) {
                return Err(unsupported(left, "an argument of this type"));
            }
            let site = self.site(c.range());
            let call = (s, vec![sub]);
            let ret = (Rep::Bool, None);
            let structure = (right, structure);
            return Ok(self.structural_method(structure, Method::Contains, call, ret, site));
        }
        // CPython takes the items of an object without `__contains__` from
        // its `__iter__`.
        if !self.has_program_method(&s, "__contains__") && self.has_program_method(&s, "__iter__") {
            let site = self.site(c.range());
            let own = self.subclasses_with(s.rep(), "__contains__");
            if own.is_empty() {
                let it = self.iter_from(right, s, site)?;
                return self.special_contains(c, sub, it, site);
            }
            let mut stmts = Vec::new();
            let sub = self.hold(&mut stmts, sub);
            let found = self.by_own_class(
                (s, own),
                (c, site),
                &|s| self.special_contains(c, read(sub), self.iter_from(right, s, site)?, site),
                &|object, _| self.special_contains(c, read(sub), object, site),
            )?;
            return Ok(Expr::block(stmts, found));
        }
        if let Some(class) = s.rep().class() {
            // `__contains__` of a class of the prelude takes an item of the
            // type of the container, and `contains_object` any other value.
            if let Some(func) = self.method_func(class, "__contains__")
                && let Some(object) = self.method_func(class, "contains_object")
                && let Some(&rep) = self.funcs.borrow().get(func).params.get(1)
                && !self.holds(rep, sub.rep())
            {
                // The item runs before the container.
                return Ok(Expr::Call {
                    func: object,
                    args: vec![widen(sub, Rep::Uniform), widen(s, self.self_rep(object))],
                    order: Some(vec![1, 0]),
                    rep: Rep::Bool,
                    site: Some(self.site(c.range())),
                    check: None,
                });
            }
            return self.special_contains(c, sub, s, self.site(c.range()));
        }
        if sub.rep() != Rep::Str || s.rep() != Rep::Str {
            return Err(unsupported(c, "in between values that are not strs"));
        }
        self.prelude_call(c, "str", "is_in", vec![sub, s])
    }

    /// The comparison `c`, with `ops` and the lowered `operands`, each with
    /// its node.
    fn compare_lowered(
        &self,
        c: &ast::ExprCompare,
        ops: Vec<CmpOp>,
        operands: Vec<(Expr, &ast::Expr)>,
    ) -> Result<Expr, Error> {
        if operands
            .iter()
            .any(|(lowered, _)| lowered.rep().is_machine())
        {
            return machine_compare(c, &ops, operands);
        }
        if operands
            .iter()
            .any(|(lowered, _)| self.holds_tuple(lowered.rep()))
        {
            return self.tuple_compare(c, ops, operands);
        }
        if operands
            .windows(2)
            .zip(&ops)
            .any(|(pair, op)| matches!(pair, [left, right] if self.calls_special(left, right, *op)))
        {
            return self.special_compare(c, ops, operands);
        }
        if operands
            .windows(2)
            .any(|pair| matches!(pair, [left, right] if self.share_dataclass(left, right)))
        {
            return self.dataclass_compare(c, ops, operands);
        }
        // A member of an `Enum` is equal to itself alone, and an object of
        // a dataclass is not equal to a value of another class or type.
        if operands
            .iter()
            .any(|(lowered, _)| lowered.rep().class().is_some())
        {
            // The tests of the type of a uniform value compare an object
            // with a value of another class or type.
            let rep = self
                .join_all(operands.iter().map(|(lowered, _)| lowered.rep()))
                .expect("list_compare takes a comparison of a list");
            let mut operands = operands.into_iter().map(|(lowered, _)| {
                self.coerce(lowered, rep)
                    .expect("the join holds every operand")
            });
            let first = operands.next().expect("a comparison has a first operand");
            return Ok(Expr::Compare(
                Box::new(first),
                ops.into_iter().zip(operands).collect(),
            ));
        }
        // A function is equal to itself alone, and to an adapter of itself,
        // which has another type, as uniform values.
        if let Some((first, _)) = operands.first()
            && let rep @ Rep::Func(_) = first.rep()
        {
            if operands
                .iter()
                .any(|(lowered, _)| !matches!(lowered.rep(), Rep::Func(_)))
                || ops.iter().any(|op| !matches!(op, CmpOp::Eq | CmpOp::Ne))
            {
                return Err(unsupported(c, "this comparison of functions"));
            }
            let rep = match operands.iter().all(|(lowered, _)| lowered.rep() == rep) {
                true => rep,
                false => Rep::Uniform,
            };
            let mut operands = operands.into_iter().map(|(lowered, _)| {
                self.coerce(lowered, rep)
                    .expect("a uniform value holds a function")
            });
            let first = operands.next().expect("a comparison has a first operand");
            return Ok(Expr::Compare(
                Box::new(first),
                ops.into_iter().zip(operands).collect(),
            ));
        }
        // A union compares by the types of its values, which the module
        // tests when it runs.
        let union = |(lowered, _): &(Expr, _)| {
            matches!(lowered.rep(), Rep::None | Rep::StrOrNone | Rep::Uniform)
        };
        // The order of two uniform values knows no object, and calls no
        // method of its class, so a chain of orders with such a value has
        // no code.
        let may_be_object = |(lowered, node): &(Expr, &ast::Expr)| {
            lowered.rep() == Rep::Uniform
                && !self.classes_in(expr_shape(self.model(), *node)).is_empty()
        };
        if ops.iter().any(|op| !matches!(op, CmpOp::Eq | CmpOp::Ne))
            && operands.iter().any(may_be_object)
        {
            return Err(unsupported(c, "an order of a union with an object"));
        }
        if operands.iter().any(union) {
            let mut operands = operands.into_iter().map(|(lowered, _)| {
                self.coerce(lowered, Rep::Uniform)
                    .expect("a uniform value holds any value")
            });
            let first = operands.next().expect("a comparison has a first operand");
            return Ok(Expr::Compare(
                Box::new(first),
                ops.into_iter().zip(operands).collect(),
            ));
        }
        let is_str = |(lowered, _): &(Expr, _)| lowered.rep() == Rep::Str;
        let is_float = |(lowered, _): &(Expr, _)| lowered.rep() == Rep::Float;
        let mut operands = if operands.iter().any(is_float) && !operands.iter().any(is_str) {
            operands
                .into_iter()
                .map(|(lowered, operand)| float_value(lowered, operand))
                .collect::<Result<Vec<_>, _>>()?
        } else if !operands.iter().any(is_str) {
            operands
                .into_iter()
                .map(|(lowered, operand)| self.int_value(lowered, operand))
                .collect::<Result<Vec<_>, _>>()?
        } else if operands.iter().all(is_str) {
            operands.into_iter().map(|(lowered, _)| lowered).collect()
        } else {
            return Err(unsupported(c, "a comparison of two types"));
        }
        .into_iter();
        let first = operands.next().expect("a comparison has a first operand");
        Ok(Expr::Compare(
            Box::new(first),
            ops.into_iter().zip(operands).collect(),
        ))
    }

    /// The comparison `c`, with `ops` and the lowered `operands`, which has
    /// to be one `==` or `!=`, as `eq` gives it for the two operands. `!=`
    /// is `not` of `==`, as in CPython. A chain and an order are the two
    /// constructs of `what` that the compiler does not support.
    pub(super) fn equality<'o>(
        &self,
        c: &ast::ExprCompare,
        (ops, operands): (Vec<CmpOp>, Vec<(Expr, &'o ast::Expr)>),
        (chain, order): (&str, &str),
        eq: impl FnOnce((Expr, &'o ast::Expr), (Expr, &'o ast::Expr)) -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        let (Ok([op]), Ok([left, right])) =
            (<[CmpOp; 1]>::try_from(ops), <[_; 2]>::try_from(operands))
        else {
            return Err(unsupported(c, chain));
        };
        let eq = match op {
            CmpOp::Eq | CmpOp::Ne => eq(left, right)?,
            _ => return Err(unsupported(c, order)),
        };
        Ok(match op {
            CmpOp::Ne => Expr::Not(Box::new(eq)),
            _ => eq,
        })
    }

    /// Returns `true` if a value of `rep` is a `str`, a list or a tuple,
    /// which `*` repeats, `false` otherwise.
    fn is_sequence(&self, rep: Rep) -> bool {
        rep == Rep::Str || self.list_class(rep).is_some() || self.tuple_object(rep).is_some()
    }

    /// `left * right` of `node`, where one operand is a `str`, a list or a
    /// tuple, and the other an object of a class with `__index__`, which
    /// gives the count of the repetition after both operands run. CPython
    /// calls the `__mul__` or the `__rmul__` of the object first, which the
    /// checker does not see, so a class of the object with one of them is
    /// unsupported.
    fn index_repeat(
        &self,
        node: &impl Ranged,
        augmented: bool,
        (left, left_node): (Expr, &ast::Expr),
        (right, right_node): (Expr, &ast::Expr),
    ) -> Result<Expr, Error> {
        let count_left = self.indexes(left.rep());
        let count = if count_left { &left } else { &right };
        let class = count.rep().class().expect("an object");
        let multiplies = (self.descendants(class).into_iter()).any(|class| {
            ["__mul__", "__rmul__"]
                .iter()
                .any(|name| self.method(class, name).is_some())
        });
        if multiplies {
            return Err(unsupported(
                node,
                "a repetition by an object of a class with __mul__ or __rmul__",
            ));
        }
        let site = self.site(node.range());
        let op = (ast::Operator::Mult, augmented);
        if !count_left {
            let count = self.index_of(right, site);
            return self.binary(node, op, (left, left_node), (count, right_node));
        }
        // The count on the left gives its `int` after the right operand runs.
        let mut stmts = Vec::new();
        let left = read_held(self.hold_value(&mut stmts, left));
        let right = read_held(self.hold_value(&mut stmts, right));
        let count = self.index_of(left, site);
        let value = self.binary(node, op, (count, left_node), (right, right_node))?;
        Ok(Expr::Block {
            stmts,
            value: Box::new(value),
        })
    }

    /// The operator `op` of `node` on two lowered operands, each with the
    /// node it comes from.
    pub(super) fn binary(
        &self,
        node: &impl Ranged,
        (op, augmented): (ast::Operator, bool),
        (left, left_node): (Expr, &ast::Expr),
        (right, right_node): (Expr, &ast::Expr),
    ) -> Result<Expr, Error> {
        if left.rep().is_machine() || right.rep().is_machine() {
            return machine_binary(node, op, left, right);
        }
        if op == ast::Operator::Mod && left.rep() == Rep::Str {
            return self.percent(node, left, (right, right_node));
        }
        if let Some(bit_op) = bit_op(op)
            && let Some(class) = self.flag_of(left_node).or_else(|| self.flag_of(right_node))
        {
            return self.flag_binary(
                node,
                (bit_op, class),
                (left, left_node),
                (right, right_node),
            );
        }
        if op == ast::Operator::Mult
            && (self.indexes(left.rep()) && self.is_sequence(right.rep())
                || self.is_sequence(left.rep()) && self.indexes(right.rep()))
        {
            return self.index_repeat(node, augmented, (left, left_node), (right, right_node));
        }
        if self.tuple_object(left.rep()).is_some() || self.tuple_object(right.rep()).is_some() {
            return self.tuple_binary(node, op, (left, left_node), (right, right_node));
        }
        if left.rep().class().is_some() || right.rep().class().is_some() {
            return self.special_arith(node, (op, augmented), left, right);
        }
        if left.rep() == Rep::Uniform || right.rep() == Rep::Uniform {
            return self.number_arith(node, op, (left, left_node), (right, right_node));
        }
        match (op, left.rep(), right.rep()) {
            (ast::Operator::Add, Rep::Str, Rep::Str) => {
                return Ok(Expr::Concat {
                    left: Box::new(left),
                    right: Box::new(right),
                    site: self.site(node.range()),
                });
            }
            (ast::Operator::Mult, Rep::Str, _) => {
                return Ok(Expr::Repeat {
                    left: Box::new(left),
                    right: Box::new(self.int_value(right, right_node)?),
                    site: self.site(node.range()),
                });
            }
            (ast::Operator::Mult, _, Rep::Str) => {
                return Ok(Expr::Repeat {
                    left: Box::new(self.int_value(left, left_node)?),
                    right: Box::new(right),
                    site: self.site(node.range()),
                });
            }
            (_, Rep::Str, _) | (_, _, Rep::Str) => return Err(unsupported(node, "this operator")),
            _ => {}
        }
        let floats = left.rep() == Rep::Float || right.rep() == Rep::Float;
        if let Some(bit_op) = bit_op(op) {
            if floats {
                return Err(unsupported(node, "this operator"));
            }
            // `&`, `|` and `^` of two `bool`s give a `bool`.
            let (left, right, rep) = if left.rep() == Rep::Bool && right.rep() == Rep::Bool {
                (left, right, Rep::Bool)
            } else {
                let left = self.int_value(left, left_node)?;
                (left, self.int_value(right, right_node)?, Rep::Int)
            };
            return Ok(Expr::Bits {
                op: bit_op,
                left: Box::new(left),
                right: Box::new(right),
                rep,
            });
        }
        if op == ast::Operator::Div {
            return Ok(Expr::Div {
                op: DivOp::True { ints: !floats },
                left: Box::new(float_value(left, left_node)?),
                right: Box::new(float_value(right, right_node)?),
                site: self.site(node.range()),
            });
        }
        if op == ast::Operator::Pow && !floats {
            return self.int_power(node, (left, left_node), (right, right_node));
        }
        if op == ast::Operator::Pow && floats {
            return Ok(Expr::FloatPow {
                left: Box::new(float_value(left, left_node)?),
                right: Box::new(float_value(right, right_node)?),
                site: self.site(node.range()),
            });
        }
        let op = arith_op(op).ok_or_else(|| unsupported(node, "this operator"))?;
        if floats {
            let left = Box::new(float_value(left, left_node)?);
            let right = Box::new(float_value(right, right_node)?);
            let float_op = match op {
                ArithOp::Add => FloatOp::Add,
                ArithOp::Sub => FloatOp::Sub,
                ArithOp::Mul => FloatOp::Mul,
                ArithOp::LShift | ArithOp::RShift => {
                    return Err(unsupported(node, "this operator"));
                }
                ArithOp::FloorDiv | ArithOp::Mod => {
                    return Ok(Expr::Div {
                        op: if op == ArithOp::Mod {
                            DivOp::Mod
                        } else {
                            DivOp::Floor
                        },
                        left,
                        right,
                        site: self.site(node.range()),
                    });
                }
            };
            return Ok(Expr::FloatArith {
                op: float_op,
                left,
                right,
            });
        }
        Ok(Expr::Arith {
            op,
            left: Box::new(self.int_value(left, left_node)?),
            right: Box::new(self.int_value(right, right_node)?),
            site: self.site(node.range()),
        })
    }

    /// The operator `op` of `node` with an operand of `int | float`, which
    /// the module `number` of the prelude gives. A `float` on the other
    /// side makes the operator one of `float`.
    fn number_arith(
        &self,
        node: &impl Ranged,
        op: ast::Operator,
        (left, left_node): (Expr, &ast::Expr),
        (right, right_node): (Expr, &ast::Expr),
    ) -> Result<Expr, Error> {
        for (value, operand) in [(&left, left_node), (&right, right_node)] {
            if value.rep() == Rep::Uniform && !self.is_number_union(operand) {
                return Err(unsupported(node, "this operator on a union"));
            }
        }
        if left.rep() == Rep::Float || right.rep() == Rep::Float {
            let float = |value: Expr| match value.rep() {
                Rep::Uniform => self.prelude_call(node, "number", "as_float", vec![value]),
                _ => Ok(value),
            };
            let (left, right) = (float(left)?, float(right)?);
            return self.binary(node, (op, false), (left, left_node), (right, right_node));
        }
        let name = match op {
            ast::Operator::Add => "add",
            ast::Operator::Sub => "sub",
            ast::Operator::Mult => "mul",
            ast::Operator::Div => "truediv",
            ast::Operator::FloorDiv => "floordiv",
            ast::Operator::Mod => "mod",
            ast::Operator::Pow => "power",
            _ => return Err(unsupported(node, "this operator on a union")),
        };
        let uniform = |value: Expr, operand: &ast::Expr| match value.rep() {
            Rep::Uniform => Ok(value),
            _ => Ok(self
                .coerce(self.int_value(value, operand)?, Rep::Uniform)
                .expect("an int in a union")),
        };
        let right = if op == ast::Operator::Pow {
            self.int_value(right, right_node)?
        } else {
            uniform(right, right_node)?
        };
        self.prelude_call(node, "number", name, vec![uniform(left, left_node)?, right])
    }

    /// `value`, a uniform value, when a test of one of `numbers` finds it,
    /// and a limit with `text` at `site` otherwise.
    pub(super) fn expect_numbers(
        &self,
        value: Expr,
        numbers: Vec<Rep>,
        text: String,
        site: Site,
    ) -> Expr {
        let mut stmts = Vec::new();
        let held = self.hold(&mut stmts, value);
        let cond = (numbers.into_iter())
            .map(|rep| Expr::IsInstance {
                value: Box::new(read(held)),
                rep: Some(rep),
                check: None,
            })
            .reduce(|a, b| Expr::logic(LogicOp::Or, a, b))
            .expect("a number");
        // The test of an `int` fails for any value that is not a number.
        let raise = Expr::Expect {
            value: Box::new(read(held)),
            rep: Rep::Int,
            text,
            site,
        };
        Expr::Block {
            stmts,
            value: Box::new(Expr::IfElse {
                cond: Box::new(cond),
                then: Box::new(read(held)),
                else_: Box::new(widen(raise, Rep::Uniform)),
            }),
        }
    }

    /// The reps whose test finds each value of `shape`, a type of numbers
    /// of the program, and `None` for another type. The test of an `int`
    /// finds a `bool` too.
    pub(super) fn number_reps(&self, shape: Option<Shape>) -> Option<Vec<Rep>> {
        let members = self.members(shape?)?;
        if !self.is_number_shape(Some(Shape::Union(members.clone()))) {
            return None;
        }
        let float = members.contains(&Shape::Float);
        Some(if float {
            vec![Rep::Int, Rep::Float]
        } else {
            vec![Rep::Int]
        })
    }

    /// Returns `true` if the checker gives `operand` a type of numbers,
    /// as `int`, `float`, `bool` or a union of them, `false` otherwise.
    pub(super) fn is_number_union(&self, operand: &ast::Expr) -> bool {
        self.is_number_shape(expr_shape(self.model(), operand))
    }

    /// Returns `true` if `shape` is a type of numbers, as `int`, `float`,
    /// `bool` or a union of them, `false` otherwise.
    pub(super) fn is_number_shape(&self, shape: Option<Shape>) -> bool {
        let shape = shape.map(|shape| self.primitive_shape(shape));
        let number = |shape: &Shape| {
            matches!(
                shape,
                Shape::Int | Shape::IntLit(_) | Shape::Float | Shape::Bool | Shape::BoolLit(_)
            )
        };
        match shape {
            Some(Shape::Union(shapes)) => shapes.iter().all(number),
            shape => shape.as_ref().is_some_and(number),
        }
    }

    /// `left ** right` of two `int`s. The type of the exponent gives the
    /// type of the power, as the checker does. A negative literal gives a
    /// `float`, a literal that is not negative gives an `int`, and any
    /// other `int` gives an `int` or a `float`.
    fn int_power(
        &self,
        node: &impl Ranged,
        (left, left_node): (Expr, &impl Ranged),
        (right, right_node): (Expr, &ast::Expr),
    ) -> Result<Expr, Error> {
        // The sign of the exponent, when its type tells it.
        let sign = |shape: &Shape| match shape {
            Shape::IntLit(exp) if *exp < 0 => Some(true),
            Shape::IntLit(_) | Shape::BoolLit(_) | Shape::Bool => Some(false),
            _ => None,
        };
        let negative = match expr_shape(self.model(), right_node) {
            Some(Shape::Union(shapes)) => {
                let signs: Option<Vec<_>> = shapes.iter().map(sign).collect();
                signs.and_then(|signs| {
                    let first = *signs.first()?;
                    signs.iter().all(|sign| *sign == first).then_some(first)
                })
            }
            shape => shape.as_ref().and_then(sign),
        };
        if negative == Some(true) {
            return Ok(Expr::FloatPow {
                left: Box::new(float_value(left, left_node)?),
                right: Box::new(float_value(right, right_node)?),
                site: self.site(node.range()),
            });
        }
        let base = int_of(left, left_node)?;
        let exp = self.int_value(right, right_node)?;
        if negative == Some(false) {
            return Ok(Expr::IntPow {
                base: Box::new(base),
                exp: Box::new(exp),
                site: self.site(node.range()),
            });
        }
        self.prelude_call(node, "int", "power", vec![base, exp])
    }

    fn unary(&self, u: &ast::ExprUnaryOp) -> Result<Expr, Error> {
        match (u.op, &*u.operand) {
            // The literal alone may not fit, as in `-1073741824`.
            (
                ast::UnaryOp::USub,
                ast::Expr::NumberLiteral(ast::ExprNumberLiteral {
                    value: ast::Number::Int(i),
                    ..
                }),
            ) => int_literal(u, i.as_i64().map(|i| -i)),
            (ast::UnaryOp::Not, _) => Ok(Expr::Not(Box::new(self.value_truth(&u.operand, u)?))),
            _ => {
                let lowered = self.expr(&u.operand)?;
                let plain = |lowered| {
                    self.split_operands(u, [(lowered, &u.operand)], &|[value]| {
                        self.unary_on(u, value)
                    })
                };
                if u.op == ast::UnaryOp::Invert && self.may_be_int_flag(&lowered, &u.operand) {
                    return self.int_flag_invert(u, (lowered, &u.operand), &plain);
                }
                plain(lowered)
            }
        }
    }

    /// `u`, a unary operator other than `not`, on `lowered`, its lowered
    /// operand.
    fn unary_on(&self, u: &ast::ExprUnaryOp, lowered: Expr) -> Result<Expr, Error> {
        let operand = &*u.operand;
        if let Some(protocol) = self.protocol_value(&lowered, operand) {
            let ret = self.result_rep(u)?;
            return self.protocol_unary(u, &protocol, (lowered, ret), |this, u, operand| {
                this.unary_on(u, operand)
            });
        }
        match u.op {
            ast::UnaryOp::USub => {
                if lowered.rep().class().is_some() {
                    return self.special_unary(u, "__neg__", lowered);
                }
                if lowered.rep() == Rep::Uniform {
                    if !self.is_number_union(operand) {
                        return Err(unsupported(u, "this operator on a union"));
                    }
                    return self.prelude_call(u, "number", "neg", vec![lowered]);
                }
                if lowered.rep() == Rep::Float {
                    return Ok(Expr::FloatNeg(Box::new(lowered)));
                }
                Ok(Expr::Arith {
                    op: ArithOp::Sub,
                    left: Box::new(Expr::Int(0)),
                    right: Box::new(self.int_value(lowered, operand)?),
                    site: self.site(u.range()),
                })
            }
            ast::UnaryOp::UAdd => {
                if lowered.rep().class().is_some() {
                    return self.special_unary(u, "__pos__", lowered);
                }
                if lowered.rep() == Rep::Float {
                    return Ok(lowered);
                }
                if lowered.rep() == Rep::Uniform {
                    if !self.is_number_union(operand) {
                        return Err(unsupported(u, "this operator on a union"));
                    }
                    return Ok(lowered);
                }
                self.int_value(lowered, operand)
            }
            ast::UnaryOp::Not => unreachable!("not takes the truth of its operand"),
            // `~n` is `-n - 1`, which fits in 31 bits for each `int`.
            ast::UnaryOp::Invert => {
                if let Some(class) = self.flag_of(operand) {
                    return self.flag_invert(u, class, (lowered, operand));
                }
                if lowered.rep().class().is_some() {
                    return self.special_unary(u, "__invert__", lowered);
                }
                Ok(Expr::Bits {
                    op: BitOp::Xor,
                    left: Box::new(self.int_value(lowered, operand)?),
                    right: Box::new(Expr::Int(-1)),
                    rep: Rep::Int,
                })
            }
        }
    }

    /// The operand of an operator of `int`, which may be a `bool`.
    pub(super) fn int_operand(&self, operand: &ast::Expr) -> Result<Expr, Error> {
        self.int_value(self.expr(operand)?, operand)
    }

    /// `lowered`, the value of `operand`, as an `int`. A uniform value of
    /// `int` or `bool` alone gives its `int`, which is 0 or 1 for a `bool`,
    /// and a value of a protocol that declares `__index__` gives the `int`
    /// of the type of the value.
    pub(super) fn int_value(
        &self,
        lowered: Expr,
        operand: &(impl HasType + Ranged),
    ) -> Result<Expr, Error> {
        if lowered.rep() == Rep::Uniform && self.is_int_only(operand) {
            return Ok(Expr::Narrow {
                value: Box::new(lowered),
                rep: Rep::Int,
            });
        }
        if lowered.rep() == Rep::Uniform
            && let Some(protocol) = self.protocol_of(operand)
            && self.declares(&protocol, "__index__")
        {
            let value = (lowered, Rep::Int);
            return self.protocol_unary(
                &operand.range(),
                &protocol,
                value,
                |this, range, value| this.index_or_int(value, range),
            );
        }
        self.index_or_int(lowered, operand)
    }

    /// `value`, the value of `operand`, as an `int`, by `__index__` for an
    /// object.
    fn index_or_int(&self, value: Expr, operand: &impl Ranged) -> Result<Expr, Error> {
        if self.indexes(value.rep()) {
            return Ok(self.index_of(value, self.conversion_site(operand)));
        }
        int_of(value, operand)
    }

    /// Returns `true` if the checker gives `node` the type `int`, `bool` or
    /// their union, whose value is an `int` to an operation that takes an
    /// `int`, `false` otherwise.
    pub(super) fn is_int_only(&self, node: &(impl HasType + Ranged)) -> bool {
        let int = |shape: &Shape| {
            matches!(
                shape,
                Shape::Int | Shape::IntLit(_) | Shape::Bool | Shape::BoolLit(_)
            )
        };
        match expr_shape(self.model(), node).map(|shape| self.primitive_shape(shape)) {
            Some(Shape::Union(shapes)) => shapes.iter().all(int),
            shape => shape.as_ref().is_some_and(int),
        }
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

    /// `value` as an argument of a parameter of `rep`, where `int_only`
    /// says whether the checker gives the argument the type `int`, `bool`
    /// or their union. A uniform value of them narrows to an `int`. When
    /// the parameter `takes_int`, an object of a class with `__index__`
    /// gives its `int`, which raises at `node`, the call. `None` when the
    /// parameter does not take the value.
    pub(super) fn int_arg(
        &self,
        value: Expr,
        (rep, takes_int): (Rep, bool),
        int_only: bool,
        node: &impl Ranged,
    ) -> Option<Expr> {
        if takes_int && self.indexes(value.rep()) {
            return self.coerce(self.index_of(value, self.site(node.range())), rep);
        }
        if int_only && value.rep() == Rep::Uniform && rep == Rep::Int {
            return Some(Expr::Narrow {
                value: Box::new(value),
                rep,
            });
        }
        self.coerce(value, rep)
    }
}

/// `lowered`, the value of `operand`, an `int` or a `bool`, as an `int`.
pub(super) fn int_of(lowered: Expr, operand: &impl Ranged) -> Result<Expr, Error> {
    match lowered.rep() {
        Rep::Int => Ok(lowered),
        Rep::Bool => Ok(Expr::BoolAsInt(Box::new(lowered))),
        Rep::Float
        | Rep::Str
        | Rep::None
        | Rep::StrOrNone
        | Rep::Uniform
        | Rep::Object(_)
        | Rep::ObjectOrNone(_)
        | Rep::Array(_)
        | Rep::I64
        | Rep::I32
        | Rep::Func(_) => Err(unsupported(
            operand,
            "an operator on a value that is not an int",
        )),
    }
}

/// `lowered`, the value of `operand`, as a `float`.
pub(super) fn float_value(lowered: Expr, operand: &impl Ranged) -> Result<Expr, Error> {
    match lowered.rep() {
        Rep::Float => Ok(lowered),
        Rep::Int => Ok(Expr::IntAsFloat(Box::new(lowered))),
        Rep::Bool => Ok(Expr::IntAsFloat(Box::new(Expr::BoolAsInt(Box::new(
            lowered,
        ))))),
        Rep::Str
        | Rep::None
        | Rep::StrOrNone
        | Rep::Uniform
        | Rep::Object(_)
        | Rep::ObjectOrNone(_)
        | Rep::Array(_)
        | Rep::I64
        | Rep::I32
        | Rep::Func(_) => Err(unsupported(
            operand,
            "an operator on a value that is not a number",
        )),
    }
}

fn logic_op(op: ast::BoolOp) -> LogicOp {
    match op {
        ast::BoolOp::And => LogicOp::And,
        ast::BoolOp::Or => LogicOp::Or,
    }
}

pub(super) fn bit_op(op: ast::Operator) -> Option<BitOp> {
    match op {
        ast::Operator::BitAnd => Some(BitOp::And),
        ast::Operator::BitOr => Some(BitOp::Or),
        ast::Operator::BitXor => Some(BitOp::Xor),
        _ => None,
    }
}

fn arith_op(op: ast::Operator) -> Option<ArithOp> {
    match op {
        ast::Operator::Add => Some(ArithOp::Add),
        ast::Operator::Sub => Some(ArithOp::Sub),
        ast::Operator::Mult => Some(ArithOp::Mul),
        ast::Operator::FloorDiv => Some(ArithOp::FloorDiv),
        ast::Operator::Mod => Some(ArithOp::Mod),
        ast::Operator::LShift => Some(ArithOp::LShift),
        ast::Operator::RShift => Some(ArithOp::RShift),
        _ => None,
    }
}

/// `op` of `node` on two machine integers of the same type.
fn machine_binary(
    node: &impl Ranged,
    op: ast::Operator,
    left: Expr,
    right: Expr,
) -> Result<Expr, Error> {
    let op = match op {
        ast::Operator::Add => MachineOp::Add,
        ast::Operator::Mult => MachineOp::Mul,
        ast::Operator::BitAnd => MachineOp::And,
        ast::Operator::BitOr => MachineOp::Or,
        ast::Operator::BitXor => MachineOp::Xor,
        ast::Operator::LShift => MachineOp::Shl,
        ast::Operator::RShift => MachineOp::ShrS,
        _ => return Err(unsupported(node, "this operator on a machine integer")),
    };
    machine(node, op, left, right)
}

/// The comparison `c` of two machine integers of the same type, with its
/// one operator in `ops`. The checker lets `==` take any value, which would
/// make `h == -1` always false.
fn machine_compare(
    c: &ast::ExprCompare,
    ops: &[CmpOp],
    operands: Vec<(Expr, &ast::Expr)>,
) -> Result<Expr, Error> {
    let (Ok([(left, _), (right, _)]), [op]) = (<[_; 2]>::try_from(operands), ops) else {
        return Err(unsupported(c, "a chain of comparisons of machine integers"));
    };
    let op = match op {
        CmpOp::Eq => MachineOp::Eq,
        CmpOp::Ne => MachineOp::Ne,
        _ => return Err(unsupported(c, "this comparison of machine integers")),
    };
    machine(c, op, left, right)
}

/// The instruction `op` of `node` on `left` and `right`, two machine
/// integers of the same type. A constant count of a shift or a rotation
/// has to be below the width of the type, because WASM takes only the low
/// bits of the count and Python would shift by all of them.
pub(super) fn machine(
    node: &impl Ranged,
    op: MachineOp,
    left: Expr,
    right: Expr,
) -> Result<Expr, Error> {
    if left.rep() != right.rep() {
        return Err(unsupported(
            node,
            "a machine integer with a value of another type",
        ));
    }
    let shift = matches!(
        op,
        MachineOp::Shl | MachineOp::ShrS | MachineOp::ShrU | MachineOp::Rotl
    );
    if shift && !count_in_width(&right) {
        return Err(unsupported(node, "a shift outside the width of the type"));
    }
    Ok(Expr::Machine {
        op,
        left: Box::new(left),
        right: Box::new(right),
    })
}

/// Returns `true` if `count`, the count of a shift, is below the width of
/// its type or is not a constant, `false` otherwise.
fn count_in_width(count: &Expr) -> bool {
    match *count {
        Expr::MachineConst { value, rep } => rep
            .machine_bits()
            .is_some_and(|bits| (0..i64::from(bits)).contains(&value)),
        _ => true,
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

/// What takes a display of a `set`, which CPython makes a `frozenset` of
/// when its items are constants.
#[derive(Clone, Copy)]
enum SetUse {
    /// A `for` or a comprehension, which iterates the `frozenset`.
    Iterated,
    /// The right operand of `in`, which tests the `frozenset`.
    Tested,
}

/// Adds `text` to `parts`, joined to the literal at the end of `parts`, as
/// Python joins the literals that come one after the other.
pub(super) fn push_literal(parts: &mut Vec<Expr>, text: &str) {
    match parts.last_mut() {
        Some(Expr::Str(last)) => last.push_str(text),
        _ => parts.push(Expr::Str(text.to_owned())),
    }
}

/// The `str` that `parts` give together, which may raise at `site`. An
/// empty literal adds nothing, and a join of more than one part makes a new
/// `str`, so each part goes without [`Expr::Plain`]. A part alone
/// is the result, as a field alone is in CPython.
pub(super) fn joined(mut parts: Vec<Expr>, site: Site) -> Expr {
    parts.retain(|part| !matches!(part, Expr::Str(text) if text.is_empty()));
    if parts.len() > 1 {
        let parts = (parts.into_iter())
            .map(|part| match part {
                Expr::Plain(value) => *value,
                part => part,
            })
            .collect();
        return Expr::Join { parts, site };
    }
    parts.pop().unwrap_or_else(|| Expr::Str(String::new()))
}

/// `value`, a `str`, as a `str` that is not a member of a `StrEnum`. A
/// literal is no member.
fn plain(value: Expr) -> Expr {
    match value {
        Expr::Str(_) | Expr::Plain(_) => value,
        value => Expr::Plain(Box::new(value)),
    }
}

/// Returns `true` if each value of `shape` is a tuple of two items, `false`
/// otherwise.
fn is_pair(shape: &Shape) -> bool {
    match shape {
        Shape::Tuple(items) => items.len() == 2,
        Shape::Union(shapes) => shapes.iter().all(is_pair),
        _ => false,
    }
}

/// The index of the first starred item of `elts`, or its length when it
/// has none.
fn first_starred(elts: &[ast::Expr]) -> usize {
    elts.iter()
        .position(ast::Expr::is_starred_expr)
        .unwrap_or(elts.len())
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

/// Returns `true` if `source`, the code of a literal, has the escape of a
/// surrogate, from `\ud800` to `\udfff` or the same with `\U`, `false`
/// otherwise.
fn has_surrogate_escape(source: &str) -> bool {
    let mut chars = source.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            continue;
        }
        let digits = match chars.next() {
            Some('u') => 4,
            Some('U') => 8,
            _ => continue,
        };
        let hex: String = chars.clone().take(digits).collect();
        if u32::from_str_radix(&hex, 16).is_ok_and(|code| (0xd800..=0xdfff).contains(&code)) {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use ruff_text_size::TextRange;

    use super::*;
    use crate::lower::build::param;

    #[test]
    fn a_machine_integer_and_an_array_have_no_truth() {
        let node = TextRange::default();
        assert!(truth(param(0, Rep::I64), &node).is_err());
        assert!(truth(param(0, Rep::Array(crate::ir::ArrayId::new(0))), &node).is_err());
        assert!(truth(param(0, Rep::Int), &node).is_ok());
    }

    #[test]
    fn a_machine_integer_compares_with_its_own_type_alone() {
        let parsed = ruff_python_parser::parse_expression("h == -1").expect("an expression");
        let ast::Expr::Compare(c) = parsed.expr() else {
            panic!("a comparison");
        };
        let [right_node] = c.comparators() else {
            panic!("one comparator");
        };
        let compare = |right| {
            let operands = vec![(param(0, Rep::I64), c.first_operand()), (right, right_node)];
            machine_compare(c, &[CmpOp::Eq], operands)
        };
        assert!(compare(Expr::Int(-1)).is_err());
        assert!(compare(param(1, Rep::I64)).is_ok());
        let node = TextRange::default();
        let and = |right| machine_binary(&node, ast::Operator::BitAnd, param(0, Rep::I64), right);
        assert!(and(Expr::Int(1)).is_err());
        assert!(and(param(1, Rep::I64)).is_ok());
    }

    #[test]
    fn a_constant_count_of_a_shift_is_below_the_width() {
        let node = TextRange::default();
        for op in [MachineOp::Shl, MachineOp::ShrU, MachineOp::Rotl] {
            let shift = |count| machine(&node, op, param(0, Rep::I64), count);
            let constant = |value| Expr::MachineConst {
                value,
                rep: Rep::I64,
            };
            assert!(shift(constant(0)).is_ok());
            assert!(shift(constant(63)).is_ok());
            assert!(shift(constant(64)).is_err());
            assert!(shift(constant(-1)).is_err());
            assert!(
                shift(Expr::MachineOfInt {
                    value: Box::new(Expr::Int(64)),
                    rep: Rep::I64,
                })
                .is_ok()
            );
        }
    }
}
