//! The classes of `Protocol` of the program. A value of a protocol is a
//! uniform value, and a protocol has no class of its own when the program
//! runs.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;
use ty_python_semantic::types::lowering::{ClassId as CheckerClass, builtin_satisfies, class_info};

use super::{Lowering, params_of, unsupported};
use crate::Error;

/// A class of `Protocol` of the program.
pub(super) struct Protocol<'a> {
    pub def: &'a ast::StmtClassDef,
    /// The class that the checker gives the protocol.
    pub class: CheckerClass,
}

impl<'a> Lowering<'a, '_> {
    /// Returns `true` if `def` names `Protocol` of `typing` among its
    /// bases, `false` otherwise.
    pub(super) fn is_protocol_def(&self, def: &ast::StmtClassDef) -> bool {
        let bases = def.arguments.as_deref().map_or(&[][..], |a| &a.args);
        bases.iter().any(|base| {
            let base = match base {
                ast::Expr::Subscript(subscript) => &*subscript.value,
                base => base,
            };
            self.member_before("typing", base, def.start()).as_deref() == Some("Protocol")
        })
    }

    /// Returns `true` if `class` is a protocol of the program, `false`
    /// otherwise.
    pub(super) fn is_protocol(&self, class: &CheckerClass) -> bool {
        self.protocols.borrow().iter().any(|p| p.class == *class)
    }

    /// Returns `true` if `name` is the name of a protocol of the program,
    /// `false` otherwise.
    pub(super) fn is_protocol_name(&self, name: &str) -> bool {
        (self.protocols.borrow().iter()).any(|p| p.def.name.as_str() == name)
    }

    /// Declares `def`, a protocol of the module, after the checks of its
    /// form.
    pub(super) fn declare_protocol(&self, def: &'a ast::StmtClassDef) -> Result<(), Error> {
        let arguments = def.arguments.as_deref();
        if def.type_params.is_some()
            || arguments.is_some_and(|a| a.args.iter().any(ast::Expr::is_subscript_expr))
        {
            return Err(unsupported(def, "a generic Protocol"));
        }
        if let Some(arguments) = arguments {
            if arguments.args.len() > 1 {
                return Err(unsupported(def, "a Protocol that extends another class"));
            }
            if let Some(keyword) = arguments.keywords.first() {
                return Err(unsupported(keyword, "this keyword of a class"));
            }
        }
        if let Some(decorator) = def.decorator_list.first() {
            return Err(unsupported(decorator, "this decorator of a Protocol"));
        }
        for (i, stmt) in def.body.iter().enumerate() {
            match stmt {
                ast::Stmt::FunctionDef(method) => self.check_protocol_method(method)?,
                ast::Stmt::Expr(e) if i == 0 && e.value.is_string_literal_expr() => {}
                ast::Stmt::Expr(e) if e.value.is_ellipsis_literal_expr() => {}
                ast::Stmt::Pass(_) => {}
                _ => return Err(unsupported(stmt, "this statement in a Protocol")),
            }
        }
        if builtin_satisfies(self.model(), def) {
            return Err(unsupported(
                def,
                "a Protocol that a value of a builtin type satisfies",
            ));
        }
        let class = class_info(self.model(), def)
            .ok_or_else(|| unsupported(def, "this class"))?
            .id;
        self.protocols.borrow_mut().push(Protocol { def, class });
        Ok(())
    }

    /// Checks `method`, a method of a protocol. A protocol runs nothing
    /// but the defaults of its methods, and the compiler takes a default
    /// that does nothing.
    fn check_protocol_method(&self, method: &ast::StmtFunctionDef) -> Result<(), Error> {
        if let Some(decorator) =
            (method.decorator_list.iter()).find(|decorator| !self.is_overload_decorator(decorator))
        {
            return Err(unsupported(decorator, "this decorator in a Protocol"));
        }
        let name = method.name.as_str();
        if name.starts_with("__") && name.ends_with("__") {
            return Err(unsupported(&method.name, "a special method in a Protocol"));
        }
        if let Some(default) = params_of(method)
            .filter_map(|param| param.default())
            .find(|default| !is_constant(default))
        {
            return Err(unsupported(default, "this default in a Protocol"));
        }
        Ok(())
    }

    /// The `class` statement of `def`, a protocol, which evaluates the
    /// annotations of its methods.
    pub(super) fn protocol_stmt(&self, def: &ast::StmtClassDef) -> Result<(), Error> {
        if self.scope.borrow().is_some() {
            return Err(unsupported(def, "a class in a function"));
        }
        let annotations = (def.body.iter())
            .filter_map(ast::Stmt::as_function_def_stmt)
            .flat_map(|method| {
                params_of(method)
                    .filter_map(|param| param.annotation())
                    .chain(method.returns.as_deref())
            });
        self.check_annotations(annotations)
    }

    /// Refuses `def`, a class of the program, when a base of it is a
    /// protocol.
    pub(super) fn check_protocol_bases(&self, def: &ast::StmtClassDef) -> Result<(), Error> {
        let bases = def.arguments.as_deref().map_or(&[][..], |a| &a.args);
        match bases.iter().find(|base| {
            base.as_name_expr()
                .is_some_and(|name| self.is_protocol_name(name.id.as_str()))
        }) {
            Some(base) => Err(unsupported(base, "a class with a Protocol as a base")),
            None => Ok(()),
        }
    }
}

/// Returns `true` if `default` is a literal, `None` or `...`, whose
/// value runs nothing, `false` otherwise.
fn is_constant(default: &ast::Expr) -> bool {
    match default {
        ast::Expr::NumberLiteral(_)
        | ast::Expr::StringLiteral(_)
        | ast::Expr::BooleanLiteral(_)
        | ast::Expr::NoneLiteral(_)
        | ast::Expr::EllipsisLiteral(_) => true,
        ast::Expr::UnaryOp(unary) => unary.operand.is_number_literal_expr(),
        _ => false,
    }
}
