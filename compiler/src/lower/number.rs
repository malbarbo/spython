//! The number of an object, which CPython takes from `__index__`,
//! `__int__` or `__float__` where a builtin asks for an `int` or a
//! `float`.

use std::convert::Infallible;

use ruff_python_ast as ast;
use ruff_text_size::Ranged;
use ty_python_semantic::HasType;

use super::build::{generated_call, read, switch_with, widen};
use super::prelude::arg_values;
use super::shapes::ClassId as CheckerClass;
use super::shapes::{Shape, expr_shape};
use super::subscript::index_nodes;
use super::{Error, Lowering, unsupported};
use crate::cpython::constants::folds_to_constant;
use crate::ir::{Expr, Rep, Site, Stmt};

impl Lowering<'_, '_> {
    /// Returns `true` if a value of `rep` is an object of a class with
    /// `__index__`, `false` otherwise.
    pub(super) fn indexes(&self, rep: Rep) -> bool {
        matches!(rep, Rep::Object(class) if self.method(class, "__index__").is_some())
    }

    /// `value`, an object of a class with `__index__`, as an `int`, by the
    /// `__index__` of the exact class of the object, which raises at
    /// `site`.
    pub(super) fn index_of(&self, value: Expr, site: Site) -> Expr {
        self.number_of(value, &["__index__"], Rep::Int, site)
            .expect("a class with __index__")
    }

    /// `value`, the value of `operand`, an object, as a `float` by the
    /// `__float__` of its class, and without it by `__index__`, as
    /// `PyFloat_AsDouble` takes it. `None` when a class that the object may
    /// be has neither.
    pub(super) fn float_by_method(&self, value: Expr, operand: &impl Ranged) -> Option<Expr> {
        let names = ["__float__", "__index__"];
        self.number_of(value, &names, Rep::Float, self.conversion_site(operand))
    }

    /// `value`, an object, as a number of `rep`, an `int` or a `float`, by
    /// the first method of `names` that the exact class of the object has,
    /// which raises at `site`, and `None` when a class that the object may
    /// be has none of them. A base may have one method of `names` and a
    /// subclass another, so each class gets an arm with its own method.
    pub(super) fn number_of(
        &self,
        value: Expr,
        names: &[&str],
        rep: Rep,
        site: Site,
    ) -> Option<Expr> {
        let class = value.rep().class()?;
        let classes = self.descendants(class);
        let mut chosen = Vec::new();
        for class in classes {
            let name = names
                .iter()
                .find(|name| self.method(class, name).is_some())?;
            chosen.push((class, *name));
        }
        // A number of the program is a uniform value, and `check_special`
        // holds `__float__` to a result of `float` and the others to `int`.
        let call = |func, receiver, name: &str| {
            let ret = self.funcs.borrow().get(func).ret;
            let receiver = widen(receiver, self.self_rep(func));
            let number = match generated_call(func, vec![receiver], ret, site) {
                number if number.rep() == Rep::Uniform => Expr::Narrow {
                    value: Box::new(number),
                    rep: match (name, rep) {
                        ("__float__", _) => Rep::Float,
                        (_, Rep::Float) => Rep::Integer,
                        (_, rep) => rep,
                    },
                },
                number => number,
            };
            match rep {
                Rep::Float => self.float_of(number, site),
                _ => self.coerce(number, rep).expect("an int as an int"),
            }
        };
        // One method for every class goes through its slot.
        if let Some((_, name)) = chosen.first()
            && chosen.iter().all(|(_, other)| other == name)
        {
            let method = self.method(class, name).expect("a method of the class");
            return Some(call(self.method_slot(class, method), value, name));
        }
        let mut stmts = Vec::new();
        let object = self.hold(&mut stmts, value);
        let result = self.hidden_var(rep);
        let Ok(switch) = switch_with(
            || read(object),
            chosen,
            true,
            |name, exact| {
                let class = exact.rep().class().expect("an object");
                let func = self.method(class, name).expect("a method").func();
                Ok::<_, Infallible>(vec![Stmt::Assign {
                    targets: vec![result],
                    value: call(func, exact, name),
                }])
            },
        );
        stmts.push(switch);
        Some(Expr::Block {
            stmts,
            value: Box::new(read((result, rep))),
        })
    }

    /// The value of `lower`, with `node`, a call, a subscript or a
    /// statement on an item, as the node that converts its operands.
    pub(super) fn converting<T>(&self, node: &impl Ranged, lower: impl FnOnce() -> T) -> T {
        let outer = self.context.converting.replace(Some(node.range()));
        let value = lower();
        self.context.converting.set(outer);
        value
    }

    /// The site of the conversion of `operand` by `__index__` or
    /// `__float__`, which is the call or the subscript that holds it.
    pub(super) fn conversion_site(&self, operand: &impl Ranged) -> Site {
        let range = self
            .context
            .converting
            .get()
            .filter(|range| range.contains_range(operand.range()))
            .unwrap_or(operand.range());
        self.site(range)
    }

    /// `lower`, the lowering of `expr`, a call or a subscript, where an
    /// operand of a class with `__index__` or `__float__` gives its number
    /// after every operand runs, as CPython converts the arguments in the
    /// builtin. An
    /// operand other than the last one runs into a hidden variable first
    /// then, so the conversion that `lower` writes in place of the operand
    /// runs after the others.
    pub(super) fn after_operands(
        &self,
        expr: &ast::Expr,
        lower: impl FnOnce() -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        self.converting(expr, || self.held_operands(expr, lower))
    }

    /// The value of [`Self::after_operands`].
    fn held_operands(
        &self,
        expr: &ast::Expr,
        lower: impl FnOnce() -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        if !self.has_number_methods.get()
            || matches!(expr, ast::Expr::Call(call) if self.calls_program(call))
        {
            return lower();
        }
        let operands = self.operands(expr);
        let Some((_, before)) = operands.split_last() else {
            return lower();
        };
        let converts = |operand: &&ast::Expr| {
            ["__index__", "__float__"]
                .iter()
                .any(|name| self.has_method(operand, name))
        };
        if !before.iter().any(converts) {
            return lower();
        }
        let mut stmts = Vec::new();
        let held = self.hold_nodes(&mut stmts, operands)?;
        let value = self.substituting(expr, &held, lower)?;
        Ok(Expr::Block {
            stmts,
            value: Box::new(value),
        })
    }

    /// Returns `true` if `call` calls a value, or a function or a class of
    /// the program, `false` otherwise. Such a call converts no argument,
    /// and CPython reads what it calls before the arguments run.
    fn calls_program(&self, call: &ast::ExprCall) -> bool {
        let file = match expr_shape(self.model(), &*call.func) {
            Some(Shape::Callable(..) | Shape::SubclassOf(_)) => return true,
            Some(Shape::Function(def) | Shape::BoundMethod(_, def)) => def.file,
            Some(Shape::Class(class) | Shape::Instance(class, _)) => class.file,
            _ => return false,
        };
        self.units.iter().any(|unit| unit.file == file)
    }

    /// The operands of `expr`, a call or a subscript, in the order that
    /// they run, without the ones that [`Self::is_fixed`] holds. The
    /// receiver of a method is an operand when it is a value, and not a
    /// module, a class or `super()`.
    fn operands<'e>(&self, expr: &'e ast::Expr) -> Vec<&'e ast::Expr> {
        let operands: Vec<&ast::Expr> = match expr {
            ast::Expr::Call(call) => {
                let receiver = match &*call.func {
                    ast::Expr::Attribute(attr) if self.is_value(&attr.value) => Some(&*attr.value),
                    _ => None,
                };
                receiver.into_iter().chain(arg_values(call)).collect()
            }
            ast::Expr::Subscript(sub) => std::iter::once(&*sub.value)
                .chain(index_nodes(sub))
                .collect(),
            _ => Vec::new(),
        };
        operands
            .into_iter()
            .filter(|operand| !self.is_fixed(operand))
            .collect()
    }

    /// Returns `true` if `node` gives the same value wherever it runs and
    /// runs no code, as a constant that CPython folds, a class or a tuple
    /// of them, `false` otherwise. A lowering may read such a node without
    /// the lowering of the node, as the class of `isinstance` or the `None`
    /// of a slice, so it never goes into a hidden variable.
    pub(super) fn is_fixed(&self, node: &ast::Expr) -> bool {
        if folds_to_constant(node) {
            return true;
        }
        match node {
            ast::Expr::Tuple(tuple) => tuple.iter().all(|item| self.is_fixed(item)),
            // A variable that holds a class may change.
            ast::Expr::Name(name) if self.is_variable(name.id.as_str()) => false,
            _ => matches!(
                expr_shape(self.model(), node),
                Some(Shape::Module(_) | Shape::Class(_) | Shape::TypeForm)
            ),
        }
    }

    /// Returns `true` if `node` is a value that a method takes as its
    /// receiver, `false` for a module, a class and `super()`.
    fn is_value(&self, node: &ast::Expr) -> bool {
        if let ast::Expr::Call(call) = node
            && self.builtin_name(&call.func).as_deref() == Some("super")
        {
            return false;
        }
        !matches!(
            expr_shape(self.model(), node),
            None | Some(
                Shape::Module(_) | Shape::Class(_) | Shape::SubclassOf(_) | Shape::TypeForm
            )
        )
    }

    /// Returns `true` if `node` is an object of a class with `__index__`,
    /// or a value of a protocol that declares it, `false` otherwise.
    pub(super) fn has_index(&self, node: &ast::Expr) -> bool {
        self.has_method(node, "__index__")
    }

    /// Returns `true` if `node` is an object of a class with the method
    /// `name`, or a value of a protocol that declares it, `false`
    /// otherwise.
    fn has_method(&self, node: &ast::Expr, name: &str) -> bool {
        let shape = expr_shape(self.model(), node);
        if let Some(Shape::Instance(class, _)) = &shape
            && self.is_protocol(class)
        {
            return self.declares(class, name);
        }
        matches!(
            self.rep_of(shape),
            Some(Rep::Object(class)) if self.method(class, name).is_some()
        )
    }

    /// The reps whose test finds each value of `shape`, a type of numbers
    /// of the program, and `None` for another type. The test of an `int`
    /// finds a `bool` too.
    pub(super) fn number_reps(&self, shape: Option<Shape>) -> Option<Vec<Rep>> {
        let members = self.union_types(shape?)?;
        if !self.is_number_shape(Some(Shape::Union(members.clone()))) {
            return None;
        }
        let float = members.contains(&Shape::Float);
        Some(if float {
            vec![self.int_rep(), Rep::Float]
        } else {
            vec![self.int_rep()]
        })
    }

    /// The rep of an `int` that a test of the type of a uniform value finds.
    /// The one of the prelude fits in 31 bits.
    pub(super) fn int_rep(&self) -> Rep {
        match self.in_prelude() {
            true => Rep::Int,
            false => Rep::Integer,
        }
    }

    /// `value`, an `int`, as one of any size.
    pub(super) fn as_integer(&self, value: Expr) -> Expr {
        self.as_rep(self.uniform(value), Rep::Integer)
    }

    /// `value`, where an `int` of any size becomes one that fits in 31 bits,
    /// or stops the program.
    pub(super) fn as_small(&self, value: Expr) -> Expr {
        match value.rep() {
            Rep::Integer => self.as_rep(value, Rep::Int),
            _ => value,
        }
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

    /// The operand of an operator of `int`, which may be a `bool`.
    pub(super) fn int_operand(&self, operand: &ast::Expr) -> Result<Expr, Error> {
        self.int_value(self.expr(operand)?, operand)
    }

    /// `lowered`, the value of `operand`, as an `int` of any size, by
    /// `__index__` for an object. 0 or 1 for a `bool`, and the value of a
    /// member of an `IntEnum`.
    pub(super) fn integer_value(
        &self,
        lowered: Expr,
        operand: &(impl HasType + Ranged),
    ) -> Result<Expr, Error> {
        if self.indexes(lowered.rep()) {
            let site = self.conversion_site(operand);
            return Ok(
                (self.number_of(lowered, &["__index__"], Rep::Integer, site))
                    .expect("a class with __index__"),
            );
        }
        match lowered.rep() {
            Rep::Integer => Ok(lowered),
            Rep::Uniform if self.is_int_only(operand) => Ok(Expr::Narrow {
                value: Box::new(lowered),
                rep: Rep::Integer,
            }),
            Rep::Uniform if let Some(protocol) = self.index_protocol(operand) => {
                let value = (lowered, Rep::Integer);
                let method = (&protocol, "__index__");
                self.protocol_unary(&operand.range(), method, value, |this, range, value| {
                    if this.indexes(value.rep()) {
                        let site = this.conversion_site(range);
                        return Ok((this.number_of(value, &["__index__"], Rep::Integer, site))
                            .expect("a class with __index__"));
                    }
                    match value.rep() {
                        Rep::Integer => Ok(value),
                        _ => number_as_int(value, range).map(|int| this.as_integer(int)),
                    }
                })
            }
            _ => self.int_value(lowered, operand),
        }
    }

    /// The protocol that the checker gives `operand`, when it declares
    /// `__index__`.
    fn index_protocol(&self, operand: &impl HasType) -> Option<CheckerClass> {
        self.protocol_of(operand)
            .filter(|protocol| self.declares(protocol, "__index__"))
    }

    /// `lowered`, the value of `operand`, as the `int` of 31 bits that the
    /// function `name` of the module `sizes` of the prelude gives for an
    /// `int` of any size. When its message has the name of the class of an
    /// object with `__index__`, another function, as `index_by` for `index`,
    /// takes the object too.
    pub(super) fn small_value(
        &self,
        lowered: Expr,
        operand: &(impl HasType + Ranged),
        name: &str,
    ) -> Result<Expr, Error> {
        if self.in_prelude() {
            return self.int_value(lowered, operand);
        }
        let site = self.conversion_site(operand);
        let is_object = self.indexes(lowered.rep())
            || lowered.rep() == Rep::Uniform
                && !self.is_int_only(operand)
                && self.index_protocol(operand).is_some();
        let by = format!("{name}_by");
        if is_object && self.prelude_named("sizes", &by)?.is_some() {
            let mut stmts = Vec::new();
            let object = self.hold(&mut stmts, lowered);
            let int = self.integer_value(read(object), operand)?;
            let args = vec![self.uniform(int), self.uniform(read(object))];
            let small = self.prelude_call_exact_at(("sizes", &by), args, site)?;
            return Ok(Expr::block(stmts, small));
        }
        let int = self.integer_value(lowered, operand)?;
        if int.rep() == Rep::Int {
            return Ok(int);
        }
        let args = vec![self.uniform(before_integer(int))];
        self.prelude_call_exact_at(("sizes", name), args, site)
    }

    /// `number`, an `int`, a `bool` or a `float`, as a `float`. An `int`
    /// past the range of a `float` raises at `site`.
    pub(super) fn float_of(&self, number: Expr, site: Site) -> Expr {
        match number.rep() {
            Rep::Float => number,
            Rep::Integer => {
                // The function takes a `bool` and a member of an `IntEnum`.
                let args = vec![self.uniform(before_integer(number))];
                (self.prelude_call_exact_at(("big", "float_of"), args, site))
                    .expect("a function of the prelude")
            }
            _ => Expr::IntAsFloat(Box::new(number_as_integer(number))),
        }
    }

    /// `left` and `right`, the values of two operands of an operator, two
    /// numbers, as `float`s, where an `int` past the range of a `float`
    /// raises at `site` after both operands run. The statements run first.
    pub(super) fn float_operands(
        &self,
        (left, left_node): (Expr, &ast::Expr),
        (right, right_node): (Expr, &ast::Expr),
        site: Site,
    ) -> Result<(Vec<Stmt>, [Expr; 2]), Error> {
        let mut stmts = Vec::new();
        let [left, right] = match left.rep() {
            Rep::Integer => [left, right].map(|value| {
                let rep = value.rep();
                let held = read(self.hold(&mut stmts, before_integer(value)));
                self.as_rep(held, rep)
            }),
            _ => [left, right],
        };
        let left = self.number_as_float(left, left_node, site)?;
        let right = self.number_as_float(right, right_node, site)?;
        Ok((stmts, [left, right]))
    }

    /// `lowered`, the value of `operand`, as a `float`, which raises at
    /// `site` as [`Self::float_of`] does.
    pub(super) fn number_as_float(
        &self,
        lowered: Expr,
        operand: &impl Ranged,
        site: Site,
    ) -> Result<Expr, Error> {
        match lowered.rep() {
            Rep::Int | Rep::Integer | Rep::Bool | Rep::Float => Ok(self.float_of(lowered, site)),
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
            && let Some(protocol) = self.index_protocol(operand)
        {
            let value = (lowered, Rep::Int);
            return self.protocol_unary(
                &operand.range(),
                (&protocol, "__index__"),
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
        number_as_int(value, operand)
    }

    /// Returns `true` if the checker gives `node` the type `int`, `bool` or
    /// their union, whose value is an `int` to an operation that takes an
    /// `int`, `false` otherwise.
    pub(super) fn is_int_only(&self, node: &(impl HasType + Ranged)) -> bool {
        self.is_int_or(node, |_| false)
    }

    /// Returns `true` if the checker gives `node` a type of
    /// [`Self::is_int_only`] or `None`, `false` otherwise.
    pub(super) fn is_optional_int(&self, node: &(impl HasType + Ranged)) -> bool {
        self.is_int_or(node, |shape| *shape == Shape::None)
    }

    /// Returns `true` if the checker gives `node` the type `int`, `bool` or
    /// a union of them and of the types that `other` takes, `false`
    /// otherwise.
    fn is_int_or(&self, node: &(impl HasType + Ranged), other: fn(&Shape) -> bool) -> bool {
        let int = |shape: &Shape| {
            matches!(
                shape,
                Shape::Int | Shape::IntLit(_) | Shape::Bool | Shape::BoolLit(_)
            ) || other(shape)
        };
        match expr_shape(self.model(), node).map(|shape| self.primitive_shape(shape)) {
            Some(Shape::Union(shapes)) => shapes.iter().all(int),
            shape => shape.as_ref().is_some_and(int),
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
            let int = match rep {
                Rep::Int => Rep::Int,
                _ => Rep::Integer,
            };
            let site = self.site(node.range());
            return self.coerce(self.number_of(value, &["__index__"], int, site)?, rep);
        }
        let is_int = value.rep() == Rep::Integer || int_only && value.rep() == Rep::Uniform;
        if is_int && rep == Rep::Int {
            return Some(Expr::Narrow {
                value: Box::new(value),
                rep,
            });
        }
        self.coerce(value, rep)
    }
}

/// The uniform value that `value` narrows to an `int` of any size, which may
/// be a `bool` or a member of an `IntEnum`, or `value` itself.
pub(super) fn before_integer(value: Expr) -> Expr {
    match value {
        Expr::Narrow {
            value,
            rep: Rep::Integer,
        } => *value,
        value => value,
    }
}

/// `value`, an `int` or a `bool`, as an `int` of any size.
pub(super) fn number_as_integer(value: Expr) -> Expr {
    match value.rep() {
        Rep::Bool => Expr::BoolAsInt(Box::new(value)),
        _ => value,
    }
}

/// `lowered`, the value of `operand`, an `int` or a `bool`, as an `int` that
/// fits in 31 bits. Another one stops the program.
pub(super) fn number_as_int(lowered: Expr, operand: &impl Ranged) -> Result<Expr, Error> {
    match lowered.rep() {
        Rep::Int => Ok(lowered),
        Rep::Integer => Ok(Expr::Narrow {
            value: Box::new(before_integer(lowered)),
            rep: Rep::Int,
        }),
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
