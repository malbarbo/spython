//! The format mini-language, which `format`, an f-string and `str.format`
//! take. As in CPython, the format is a `str` that `format.py` of the
//! prelude reads each time the program formats a value, and the lowering
//! picks the function for the type of the value.

use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange};

use super::{Error, Lowering, unsupported};
use crate::ir::{Expr, Rep, Site, Stmt};

impl Lowering<'_, '_> {
    /// `format(value)` or `format(value, format_spec)`.
    pub(super) fn format_call(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let ([value, spec @ ..], []) = (&*call.arguments.args, &*call.arguments.keywords) else {
            return Err(unsupported(call, "this call of format"));
        };
        let lowered = self.expr(value)?;
        let spec = match spec {
            [] => Expr::Str(String::new()),
            [spec] => self.expr(spec)?,
            _ => return Err(unsupported(call, "this call of format")),
        };
        if spec.rep() != Rep::Str {
            return Err(unsupported(call, "a format that is not a str"));
        }
        self.format_of(value, lowered, spec, call.range())
    }

    /// The `format` of `lowered`, the value of `node`, with `spec`, a
    /// `str`. The call covers `range`.
    pub(super) fn format_of(
        &self,
        node: &ast::Expr,
        lowered: Expr,
        spec: Expr,
        range: TextRange,
    ) -> Result<Expr, Error> {
        let rep = lowered.rep();
        if matches!(&spec, Expr::Str(text) if text.is_empty()) {
            return self.str_of(lowered, node, range);
        }
        let site = self.site(range);
        if let Some(name) = primitive_format(rep) {
            return self.prelude_call_at("format", name, vec![lowered, spec], site);
        }
        match rep {
            Rep::None => Ok(Expr::Block {
                stmts: vec![Stmt::Expr(lowered)],
                value: Box::new(self.none_format(spec, site)?),
            }),
            _ => Err(unsupported(node, "a format of this type")),
        }
    }

    /// The `format` of `None` with `spec`, which the `__format__` of
    /// `object` takes only when it is empty.
    fn none_format(&self, spec: Expr, site: Site) -> Result<Expr, Error> {
        let check = self.prelude_call_at(
            "format",
            "format_object",
            vec![Expr::Str("NoneType".to_owned()), spec],
            site,
        )?;
        Ok(Expr::Block {
            stmts: vec![Stmt::Expr(check)],
            value: Box::new(Expr::Str("None".to_owned())),
        })
    }
}

/// The function of `format.py` that formats a value of `rep`, a builtin
/// type, and `None` for the other reps.
fn primitive_format(rep: Rep) -> Option<&'static str> {
    match rep {
        Rep::Int => Some("format_int"),
        Rep::Float => Some("format_float"),
        Rep::Bool => Some("format_bool"),
        Rep::Str => Some("format_str"),
        _ => None,
    }
}
