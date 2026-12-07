//! The functions with `yield`. Such a function makes an object of
//! `Generator` of the prelude, whose `resume` is the code of the body. The
//! body captures what the function captures and then the parameters.

use ruff_python_ast as ast;
use ruff_python_ast::visitor::{Visitor, walk_expr, walk_stmt};
use ruff_text_size::{Ranged, TextRange};
use ty_python_semantic::types::lowering::{Shape, function_info};

use super::class::{param, widen};
use super::{Lowering, Scope, unsupported};
use crate::Error;
use crate::ir::{Captured, Expr, FuncId, GeneratorClass, Rep, Site, Stmt, Var};

impl Lowering<'_, '_> {
    /// The rep of the items of `def` when it has a `yield`, and `None`
    /// otherwise.
    pub(super) fn yield_item(&self, def: &ast::StmtFunctionDef) -> Result<Option<Rep>, Error> {
        let yields = Yields::of(def);
        if !yields.found {
            return Ok(None);
        }
        if let Some(range) = yields.refused {
            return Err(unsupported(&range, "a yield in a try or in a with"));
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
        Ok(Stmt::Yield {
            value: widen(value, Rep::Uniform),
            saved: Vec::new(),
        })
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

/// The `yield`s of a function, without those of the functions inside it.
#[derive(Default)]
struct Yields {
    found: bool,
    /// The first `yield` in a `try` or in a `with`.
    refused: Option<TextRange>,
    /// How many statements `try` and `with` are around the node.
    around: usize,
}

impl Yields {
    fn of(def: &ast::StmtFunctionDef) -> Yields {
        let mut yields = Yields::default();
        yields.visit_body(&def.body);
        yields
    }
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
            ast::Stmt::Try(_) | ast::Stmt::With(_) => {
                self.around += 1;
                walk_stmt(self, stmt);
                self.around -= 1;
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
                return;
            }
            ast::Expr::Yield(_) | ast::Expr::YieldFrom(_) => {
                self.found = true;
                if self.around > 0 && self.refused.is_none() {
                    self.refused = Some(expr.range());
                }
            }
            _ => {}
        }
        walk_expr(self, expr);
    }
}

/// The `__qualname__` of `def`, a function of the file with `suite`.
fn qualified_name(suite: &[ast::Stmt], def: &ast::StmtFunctionDef) -> String {
    struct Around<'d> {
        def: &'d ast::StmtFunctionDef,
        name: String,
    }
    impl<'a> Visitor<'a> for Around<'_> {
        fn visit_stmt(&mut self, stmt: &'a ast::Stmt) {
            if !stmt.range().contains_range(self.def.range()) || stmt.range() == self.def.range() {
                return;
            }
            match stmt {
                ast::Stmt::FunctionDef(def) => {
                    self.name.push_str(def.name.as_str());
                    self.name.push_str(".<locals>.");
                }
                ast::Stmt::ClassDef(class) => {
                    self.name.push_str(class.name.as_str());
                    self.name.push('.');
                }
                _ => {}
            }
            walk_stmt(self, stmt);
        }
    }
    let mut around = Around {
        def,
        name: String::new(),
    };
    around.visit_body(suite);
    around.name + def.name.as_str()
}
