//! The number of an object, which CPython takes from `__index__`,
//! `__int__` or `__float__` where a builtin asks for an `int` or a
//! `float`.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;
use ty_python_semantic::types::lowering::{Shape, expr_shape};

use super::class::{generated_call, switch, widen};
use super::expr::index_nodes;
use super::{Error, Lowering, read};
use crate::cpython::constants::is_constant;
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
    pub(super) fn float_of(&self, value: Expr, operand: &impl Ranged) -> Option<Expr> {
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
                    rep: if name == "__float__" {
                        Rep::Float
                    } else {
                        Rep::Int
                    },
                },
                number => number,
            };
            match (number.rep(), rep) {
                (Rep::Int, Rep::Float) => Expr::IntAsFloat(Box::new(number)),
                _ => number,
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
        let mut switch = switch(
            || read(object),
            chosen,
            |name, exact| {
                let class = exact.rep().class().expect("an object");
                let func = self.method(class, name).expect("a method").func();
                vec![Stmt::Assign {
                    targets: vec![result],
                    value: call(func, exact, name),
                }]
            },
        );
        if let Stmt::Switch { complete, .. } = &mut switch {
            *complete = true;
        }
        stmts.push(switch);
        Some(Expr::Block {
            stmts,
            value: Box::new(read((result, rep))),
        })
    }

    /// The value of `lower`, with `node`, a call, a subscript or a
    /// statement on an item, as the node that converts its operands.
    pub(super) fn converting<T>(&self, node: &impl Ranged, lower: impl FnOnce() -> T) -> T {
        let outer = self.converting.replace(Some(node.range()));
        let value = lower();
        self.converting.set(outer);
        value
    }

    /// The site of the conversion of `operand` by `__index__` or
    /// `__float__`, which is the call or the subscript that holds it.
    pub(super) fn conversion_site(&self, operand: &impl Ranged) -> Site {
        let range = self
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
        if !self.converts.get() || matches!(expr, ast::Expr::Call(call) if self.calls_program(call))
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
        let mut held = Vec::new();
        for operand in operands {
            let value = self.expr(operand)?;
            held.push((operand.range(), self.hold_value(&mut stmts, value)));
        }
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
                receiver
                    .into_iter()
                    .chain(call.arguments.iter_source_order().map(|arg| arg.value()))
                    .collect()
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
    fn is_fixed(&self, node: &ast::Expr) -> bool {
        if is_constant(node) {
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
}
