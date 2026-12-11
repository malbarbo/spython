//! The functions of `typing` that the program calls.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;

use super::imported::LibraryRead;
use super::{Lowering, unsupported};
use crate::Error;
use crate::cpython::Class;
use crate::ir::{Expr, Stmt};

impl Lowering<'_, '_> {
    /// `call` of `member`, a function of `typing`, through `imported`.
    pub(super) fn typing_call(
        &self,
        call: &ast::ExprCall,
        read: LibraryRead,
        member: &str,
    ) -> Result<Expr, Error> {
        let value = match member {
            "assert_never" => self.assert_never(call)?,
            _ => return Err(unsupported(call, "a call of this name of typing")),
        };
        self.after_member(read, value)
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
        stmts.push(self.raise_stmt(
            Class::Limit,
            Some(Expr::Str(
                "assert_never ran, which the types of the program rule out".to_owned(),
            )),
            self.site(call.range()),
        ));
        Ok(Expr::Block {
            stmts,
            value: Box::new(Expr::None),
        })
    }
}
