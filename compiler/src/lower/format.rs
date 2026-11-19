//! The format mini-language, which `format`, an f-string and `str.format`
//! take. As in CPython, the format is a `str` that `format.py` of the
//! prelude reads each time the program formats a value, and the lowering
//! picks the function for the type of the value.

use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange};

use super::class::{generated_call, param};
use super::{Error, Lowering, expr_shape, unsupported};
use crate::ir::{Expr, FuncId, Rep, Site, Stmt};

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
        let empty = matches!(&spec, Expr::Str(text) if text.is_empty());
        let rep = lowered.rep();
        // An empty format gives the `str` of a value without a
        // `__format__` of the program.
        if empty && !self.has_format(node, rep) {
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
            Rep::Object(class) => Ok(generated_call(
                self.class_format(class),
                vec![lowered, spec],
                Rep::Str,
                site,
            )),
            Rep::ObjectOrNone(_) | Rep::StrOrNone | Rep::Uniform => {
                let func = self.union_format(node, rep, site)?;
                Ok(generated_call(func, vec![lowered, spec], Rep::Str, site))
            }
            _ => Err(unsupported(node, "a format of this type")),
        }
    }

    /// Returns `true` if a value of `rep`, the value of `node`, may be an
    /// object of a class with a `__format__` of the program, `false`
    /// otherwise.
    fn has_format(&self, node: &ast::Expr, rep: Rep) -> bool {
        let classes = match rep {
            Rep::Object(class) | Rep::ObjectOrNone(class) => self.descendants(class),
            Rep::Uniform => self.classes_in(expr_shape(self.model(), node)),
            _ => return false,
        };
        classes
            .into_iter()
            .any(|class| self.method(class, "__format__").is_some())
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

    /// The function that gives the `format` of a value of `rep`, a union
    /// whose type `node` gives, with a format. It tests the type of the
    /// value when it runs.
    fn union_format(&self, node: &ast::Expr, rep: Rep, site: Site) -> Result<FuncId, Error> {
        let value = || param(0, rep);
        let spec = || param(1, Rep::Str);
        let mut body = vec![Stmt::If {
            cond: Expr::IsNone(Box::new(value())),
            then: vec![Stmt::Return(Some(self.none_format(spec(), site)?))],
            else_: Vec::new(),
        }];
        match rep {
            Rep::StrOrNone => {
                let s = Expr::Narrow {
                    value: Box::new(value()),
                    rep: Rep::Str,
                };
                let text = self.prelude_call_at("format", "format_str", vec![s, spec()], site)?;
                body.push(Stmt::Return(Some(text)));
            }
            Rep::ObjectOrNone(class) => {
                let object = Expr::Narrow {
                    value: Box::new(value()),
                    rep: Rep::Object(class),
                };
                let text = generated_call(
                    self.class_format(class),
                    vec![object, spec()],
                    Rep::Str,
                    site,
                );
                body.push(Stmt::Return(Some(text)));
            }
            _ => {
                let classes = self.uniform_classes(expr_shape(self.model(), node), |_| true);
                for class in classes {
                    let object = Expr::AsExact {
                        value: Box::new(value()),
                        class,
                    };
                    let text = generated_call(
                        self.class_format(class),
                        vec![object, spec()],
                        Rep::Str,
                        site,
                    );
                    body.push(Stmt::If {
                        cond: Expr::IsExact {
                            value: Box::new(value()),
                            class,
                        },
                        then: vec![Stmt::Return(Some(text))],
                        else_: Vec::new(),
                    });
                }
                // A `bool` is an `int` too, so its test comes first.
                for primitive in [Rep::Bool, Rep::Int, Rep::Float, Rep::Str] {
                    let narrowed = Expr::Narrow {
                        value: Box::new(value()),
                        rep: primitive,
                    };
                    let name = primitive_format(primitive).expect("a builtin type");
                    let text =
                        self.prelude_call_at("format", name, vec![narrowed, spec()], site)?;
                    body.push(Stmt::If {
                        cond: Expr::IsInstance {
                            value: Box::new(value()),
                            rep: Some(primitive),
                            check: None,
                        },
                        then: vec![Stmt::Return(Some(text))],
                        else_: Vec::new(),
                    });
                }
                body.push(Stmt::Unreachable);
            }
        }
        Ok(self.generated(vec![rep, Rep::Str], Rep::Str, body))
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
