//! The functions of `typing` that the program calls.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;
use ty_python_semantic::types::lowering::{Shape, expr_shape};

use super::{Lowering, unsupported};
use crate::Error;
use crate::cpython::Class;
use crate::ir::{Expr, Rep, Stmt};

impl Lowering<'_, '_> {
    /// `call` of `member`, a function of `typing`, through `imported`.
    pub(super) fn typing_call(
        &self,
        call: &ast::ExprCall,
        imported: &ast::ExprName,
        member: &str,
    ) -> Result<Expr, Error> {
        let value = match member {
            "cast" => self.cast(call)?,
            "assert_never" => self.assert_never(call)?,
            _ => return Err(unsupported(call, "a call of this name of typing")),
        };
        self.after_import(imported, value)
    }

    /// `cast(t, value)`, which gives back `value`. CPython tests nothing,
    /// and a value of another type than `t` fails later or never. The
    /// compiled value has the rep of `t`, so a value of another type stops
    /// the program.
    fn cast(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let ([ty, value], []) = (&*call.arguments.args, &*call.arguments.keywords) else {
            return Err(unsupported(call, "this call of cast"));
        };
        // `cast` evaluates the type as a value.
        self.check_annotations(std::iter::once(ty))?;
        let lowered = self.expr(value)?;
        let from = lowered.rep();
        let rep = self
            .rep_of(expr_shape(self.model(), &ast::Expr::Call(call.clone())))
            .filter(|rep| !matches!(rep, Rep::None | Rep::Func(_)))
            .ok_or_else(|| unsupported(call, "a cast to this type"))?;
        if self.holds(rep, from) {
            return Ok(self
                .coerce(lowered, rep)
                .expect("a rep that holds the value"));
        }
        // A `bool` is an `int` and an `int` is a `float` to the checker, and
        // the compiled value would lose its type.
        let changes = match rep {
            Rep::Int => self.may_be(value, from, &[Rep::Bool]),
            Rep::Float => self.may_be(value, from, &[Rep::Int, Rep::Bool]),
            _ => false,
        };
        if changes {
            return Err(unsupported(
                call,
                "a cast that changes the type of a number",
            ));
        }
        let lowered = if self.holds(from, rep) {
            lowered
        } else {
            self.coerce(lowered, Rep::Uniform)
                .ok_or_else(|| unsupported(value, "a cast of a value of this type"))?
        };
        let source = &self.source()[ty.range()];
        Ok(Expr::Expect {
            value: Box::new(lowered),
            rep,
            class: Class::Limit,
            text: format!("the value of the cast is not of the type {source}"),
            site: self.site(call.range()),
        })
    }

    /// Returns `true` if `node`, a value of `rep`, may be a value of one
    /// of `reps`, `false` otherwise.
    fn may_be(&self, node: &ast::Expr, rep: Rep, reps: &[Rep]) -> bool {
        if reps.contains(&rep) {
            return true;
        }
        if rep != Rep::Uniform {
            return false;
        }
        let shapes = match expr_shape(self.model(), node) {
            Some(Shape::Union(shapes)) => shapes,
            Some(shape) => vec![shape],
            None => return true,
        };
        shapes.into_iter().any(|shape| match shape {
            Shape::Instance(class, _) if self.is_object(&class) => true,
            shape => self
                .rep_of(Some(shape))
                .is_some_and(|rep| reps.contains(&rep)),
        })
    }

    /// `assert_never(value)`, which the checker says never runs. The code
    /// runs only after a type that does not hold, which stops the program.
    fn assert_never(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let ([value], []) = (&*call.arguments.args, &*call.arguments.keywords) else {
            return Err(unsupported(call, "this call of assert_never"));
        };
        let mut stmts = Vec::new();
        // The checker narrows a name to `Never`, which has no rep, and a
        // read of a name does nothing else.
        if !value.is_name_expr() {
            stmts.push(Stmt::Expr(self.expr(value)?));
        }
        stmts.push(Stmt::Raise {
            class: Class::Limit,
            arg: Some(Expr::Str(
                "assert_never ran, which the types of the program rule out".to_owned(),
            )),
            site: self.site(call.range()),
        });
        Ok(Expr::Block {
            stmts,
            value: Box::new(Expr::None),
        })
    }
}
