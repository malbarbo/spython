//! The `int` of an object whose class has `__index__`, which CPython takes
//! where a builtin asks for an `int`, as an index or a count.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;
use ty_python_semantic::types::lowering::{Shape, expr_shape};

use super::class::{generated_call, widen};
use super::{Error, Lowering};
use crate::ir::{Expr, Rep, Site};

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
        let class = value.rep().class().expect("an object");
        let method = self
            .method(class, "__index__")
            .expect("a class with __index__");
        let func = self.method_slot(class, method);
        let ret = self.funcs.borrow().get(func).ret;
        let receiver = widen(value, self.self_rep(func));
        let int = generated_call(func, vec![receiver], ret, site);
        // An `int` of the program is a uniform value, and `check_special`
        // holds the method to a result of `int`.
        match ret {
            Rep::Int => int,
            _ => Expr::Narrow {
                value: Box::new(int),
                rep: Rep::Int,
            },
        }
    }

    /// `lower`, the lowering of `expr`, a call or a subscript, where an
    /// operand of a class with `__index__` gives its `int` after every
    /// operand runs, as CPython converts the arguments in the builtin. An
    /// operand other than the last one runs into a hidden variable first
    /// then, so the conversion that `lower` writes in place of the operand
    /// runs after the others.
    pub(super) fn after_operands(
        &self,
        expr: &ast::Expr,
        lower: impl FnOnce() -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        let operands = self.operands(expr);
        let Some((_, before)) = operands.split_last() else {
            return lower();
        };
        if !before.iter().any(|operand| self.has_index(operand)) {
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

    /// The operands of `expr`, a call or a subscript, in the order that
    /// they run. The receiver of a method is an operand when it is a
    /// value, and not a module, a class or `super()`.
    fn operands<'e>(&self, expr: &'e ast::Expr) -> Vec<&'e ast::Expr> {
        match expr {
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
            ast::Expr::Subscript(sub) => {
                let index = match &*sub.slice {
                    ast::Expr::Slice(slice) => [&slice.lower, &slice.upper, &slice.step]
                        .into_iter()
                        .filter_map(|bound| bound.as_deref())
                        .collect(),
                    index => vec![index],
                };
                std::iter::once(&*sub.value).chain(index).collect()
            }
            _ => Vec::new(),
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
    /// `false` otherwise.
    pub(super) fn has_index(&self, node: &ast::Expr) -> bool {
        self.rep_of(expr_shape(self.model(), node))
            .is_some_and(|rep| self.indexes(rep))
    }
}
