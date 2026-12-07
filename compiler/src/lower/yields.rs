//! The functions with `yield`. Such a function makes an object of
//! `Generator` of the prelude, whose `resume` is the code of the body. The
//! body captures what the function captures and then the parameters.

use ruff_python_ast as ast;
use ruff_python_ast::visitor::{Visitor, walk_expr, walk_stmt};
use ruff_text_size::{Ranged, TextRange};
use ty_python_semantic::types::lowering::{Shape, function_info};

use super::class::{param, widen};
use super::exceptions::except_reads;
use super::{Lowering, Scope, read, unsupported};
use crate::Error;
use crate::cpython::Class;
use crate::ir::{Captured, Expr, FuncId, GeneratorClass, Place, Rep, Site, Stmt, Var};

impl Lowering<'_, '_> {
    /// The rep of the items of `def` when it has a `yield`, and `None`
    /// otherwise.
    pub(super) fn yield_item(&self, def: &ast::StmtFunctionDef) -> Result<Option<Rep>, Error> {
        if !has_yield(def) {
            return Ok(None);
        }
        let info = function_info(self.model(), def).ok_or_else(|| unsupported(def, "this def"))?;
        // The result is an `Iterator` or an `Iterable`, which hold a
        // generator as a uniform value.
        let item = match info.ret {
            Shape::Instance(class, args) if self.is_structural(&class) => {
                self.item_shape(Shape::Instance(class, args))
            }
            _ => None,
        };
        (self.value_rep(item))
            .map(Some)
            .ok_or_else(|| unsupported(&def.name, "a generator of this type"))
    }

    /// The body of the function of `def`, which has a `yield`, with the
    /// variables of its parameters. `scope` is the scope of the body of
    /// `def`, after the lowering gave its code `body`, and `params` has the
    /// rep of each parameter.
    pub(super) fn generator_maker(
        &self,
        def: &ast::StmtFunctionDef,
        (scope, mut body): (Scope, Vec<Stmt>),
        params: &[Rep],
    ) -> (Vec<Var>, Vec<Stmt>) {
        body.push(end_of_generator());
        let iter = self.prelude_class_named("iterators", "Iter");
        let ty = self.func_type(vec![Rep::Object(iter)], Rep::Bool);
        // The function that makes the generator has the same captures.
        let mut captured: Vec<Captured> = (scope.captures.iter().zip(0..))
            .map(|(capture, index)| match capture.cell {
                true => Captured::Outer(index),
                false => Captured::Value(Expr::Capture {
                    index,
                    rep: capture.rep,
                    check: None,
                }),
            })
            .collect();
        let args = params.iter().enumerate().map(|(i, rep)| param(i, *rep));
        captured.extend(args.map(Captured::Value));
        let code: FuncId = self.define_generator(ty, scope, params, body);
        let resume = Expr::Closure {
            func: code,
            ty,
            captures: (!captured.is_empty()).then_some(captured),
            defaults: Vec::new(),
        };
        let class = self.prelude_class_named("iterators", "Generator");
        let name = Expr::Str(qualified_name(self.unit.get().suite, def));
        let object = self.new_copy(class, vec![resume, name], Site::NONE);
        let vars = (params.iter())
            .map(|rep| Var {
                rep: *rep,
                flagged: false,
                ordered: None,
                cell: false,
                hidden: false,
            })
            .collect();
        (vars, vec![Stmt::Return(Some(widen(object, Rep::Uniform)))])
    }

    /// `yield value` as a statement.
    pub(super) fn yield_(&self, node: &ast::ExprYield) -> Result<Stmt, Error> {
        let item = (self.scope.borrow().as_ref())
            .and_then(|scope| scope.yields)
            .ok_or_else(|| unsupported(node, "a yield here"))?;
        let value = match node.value.as_deref() {
            Some(value) => self.expr(value)?,
            None => Expr::None,
        };
        let value = match value.rep() {
            rep if rep == item => value,
            _ => (self.coerce(value, item))
                .ok_or_else(|| unsupported(node, "a yield of this type"))?,
        };
        let value = widen(value, Rep::Uniform);
        Ok(Stmt::Yield {
            value: Expr::block(self.abandoned(node)?, value),
            saved: Vec::new(),
        })
    }

    /// CPython raises a `GeneratorExit` at the `yield` of a generator that
    /// the program drops, and the compiled program never does. So the
    /// lowering refuses `node` where the exception runs code of the program
    /// or changes a variable that other code reads. The exception evaluates
    /// the classes of each `except` around `node`, and the statements stop
    /// the program when one of the classes has no value yet.
    fn abandoned(&self, node: &ast::ExprYield) -> Result<Vec<Stmt>, Error> {
        let mut checks = Vec::new();
        let around = statements_around(self.unit.get().suite, node.range());
        let def = (around.iter()).rposition(|stmt| stmt.is_function_def_stmt());
        for stmt in around.into_iter().skip(def.map_or(0, |def| def + 1)) {
            let t = match stmt {
                ast::Stmt::With(_) => return Err(unsupported(node, "a yield in a with")),
                ast::Stmt::Try(t) if !t.finalbody.is_empty() => {
                    return Err(unsupported(node, "a yield in a try with a finally"));
                }
                ast::Stmt::Try(t) => t,
                _ => continue,
            };
            let in_body = (t.body.iter()).any(|stmt| stmt.range().contains_range(node.range()));
            for ast::ExceptHandler::ExceptHandler(handler) in &t.handlers {
                if in_body {
                    checks.extend(self.passes_generator_exit(node, handler.type_.as_deref())?);
                } else if handler.range.contains_range(node.range())
                    && let Some(name) = &handler.name
                    && self.is_shared(name.as_str())
                {
                    let what = "a yield in an except with a name that other code reads";
                    return Err(unsupported(node, what));
                }
            }
        }
        if checks.is_empty() {
            return Ok(Vec::new());
        }
        // The `raise` comes after the handler, so the exception of the limit
        // has no context.
        let mut stmts = Vec::new();
        let (passed, rep) = self.hold(&mut stmts, Expr::Bool(false));
        checks.push(Stmt::Assign {
            targets: vec![passed],
            value: Expr::Bool(true),
        });
        stmts.push(Stmt::Try {
            body: checks,
            handler: Vec::new(),
            else_: Vec::new(),
            frame: false,
        });
        let text = "a yield in a try before the class of an except has a value";
        stmts.push(Stmt::If {
            cond: Expr::Not(Box::new(read((passed, rep)))),
            then: vec![self.raise_stmt(
                Class::Limit,
                Some(Expr::Str(text.to_owned())),
                self.site(node.range()),
            )],
            else_: Vec::new(),
        });
        Ok(stmts)
    }

    /// The statements that check the classes of `type_`, the classes of an
    /// `except` whose `try` has the `yield` of `node` in its body. The
    /// lowering refuses `node` when the `except` catches a `GeneratorExit`,
    /// and when it reads a variable, which may have another value when
    /// CPython raises the `GeneratorExit`.
    fn passes_generator_exit(
        &self,
        node: &ast::ExprYield,
        type_: Option<&ast::Expr>,
    ) -> Result<Vec<Stmt>, Error> {
        let catches = || unsupported(node, "a yield in a try that catches GeneratorExit");
        let type_ = type_.ok_or_else(catches)?;
        let (classes, reads) = self.except_classes(type_)?;
        let exit = self.prelude_class_named("exceptions", "GeneratorExit");
        if classes.iter().any(|class| self.descends(exit, *class)) {
            return Err(catches());
        }
        let alias = (except_reads(type_).iter().zip(&classes))
            .any(|(read, class)| self.is_exception_copy(*class) && self.is_alias(read));
        if alias {
            let what = "a yield in a try with a variable as the class of an except";
            return Err(unsupported(node, what));
        }
        Ok(reads)
    }

    /// Returns `true` if code out of the function may read its variable
    /// `name`, a global or a variable in a cell, `false` otherwise.
    fn is_shared(&self, name: &str) -> bool {
        match self.find_var(name) {
            Some((Place::Local(var), _)) => (self.scope.borrow().as_ref())
                .and_then(|scope| scope.vars.vars.list.get(var.index()))
                .is_some_and(|var| var.cell),
            Some((Place::Global(_), _)) => true,
            None => false,
        }
    }

    /// The class of the generators, when the program has a function with
    /// `yield`.
    pub(super) fn generator_class(&self) -> Option<GeneratorClass> {
        if !self.generators.get() {
            return None;
        }
        let class = self.prelude_class_named("iterators", "Generator");
        let classes = self.classes.borrow();
        let fields = &classes.get(class).fields;
        let field = |name: &str| {
            let place = fields.iter().position(|(field, _)| field == name);
            u32::try_from(place.expect("a field of Generator")).expect("few fields")
        };
        Some(GeneratorClass {
            class,
            state: field("state"),
            item: field("item"),
            frame: field("frame"),
        })
    }
}

/// The end of the body of a function with `yield`.
pub(super) fn end_of_generator() -> Stmt {
    Stmt::Return(Some(Expr::Bool(false)))
}

/// Returns `true` if `def` has a `yield` outside the functions inside it,
/// `false` otherwise.
fn has_yield(def: &ast::StmtFunctionDef) -> bool {
    #[derive(Default)]
    struct Yields {
        found: bool,
    }
    impl<'a> Visitor<'a> for Yields {
        fn visit_stmt(&mut self, stmt: &'a ast::Stmt) {
            match stmt {
                // The defaults and the decorators run in the function.
                ast::Stmt::FunctionDef(def) => {
                    for decorator in &def.decorator_list {
                        self.visit_decorator(decorator);
                    }
                    self.visit_parameters(&def.parameters);
                }
                _ => walk_stmt(self, stmt),
            }
        }

        fn visit_expr(&mut self, expr: &'a ast::Expr) {
            match expr {
                ast::Expr::Lambda(lambda) => {
                    if let Some(parameters) = &lambda.parameters {
                        self.visit_parameters(parameters);
                    }
                }
                ast::Expr::Yield(_) | ast::Expr::YieldFrom(_) => self.found = true,
                _ => walk_expr(self, expr),
            }
        }
    }
    let mut yields = Yields::default();
    yields.visit_body(&def.body);
    yields.found
}

/// The statements of `suite` around the node at `range`, from the outermost
/// one.
fn statements_around(suite: &[ast::Stmt], range: TextRange) -> Vec<&ast::Stmt> {
    struct Around<'a> {
        range: TextRange,
        stmts: Vec<&'a ast::Stmt>,
    }
    impl<'a> Visitor<'a> for Around<'a> {
        fn visit_stmt(&mut self, stmt: &'a ast::Stmt) {
            if stmt.range().contains_range(self.range) && stmt.range() != self.range {
                self.stmts.push(stmt);
                walk_stmt(self, stmt);
            }
        }

        fn visit_expr(&mut self, _: &'a ast::Expr) {}
    }
    let mut around = Around {
        range,
        stmts: Vec::new(),
    };
    around.visit_body(suite);
    around.stmts
}

/// The `__qualname__` of `def`, a function of the file with `suite`.
fn qualified_name(suite: &[ast::Stmt], def: &ast::StmtFunctionDef) -> String {
    let mut name = String::new();
    for stmt in statements_around(suite, def.range()) {
        match stmt {
            ast::Stmt::FunctionDef(def) => {
                name.push_str(def.name.as_str());
                name.push_str(".<locals>.");
            }
            ast::Stmt::ClassDef(class) => {
                name.push_str(class.name.as_str());
                name.push('.');
            }
            _ => {}
        }
    }
    name + def.name.as_str()
}
