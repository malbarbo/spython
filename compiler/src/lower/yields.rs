//! The functions with `yield`. Such a function makes an object of
//! `Generator` of the prelude, whose `resume` is the code of the body. The
//! body captures what the function captures and then the parameters.

use ruff_python_ast as ast;
use ruff_python_ast::visitor::{Visitor, walk_arguments, walk_expr, walk_stmt};
use ruff_text_size::{Ranged, TextRange};
use ty_python_semantic::types::lowering::{Builtin, Shape, expr_shape, function_info};

use super::class::{param, widen};
use super::exceptions::except_reads;
use super::{Held, Lowering, Scope, Substitute, Yields, read, unsupported};
use crate::Error;
use crate::cpython::Class;
use crate::ir::{Captured, ClassId, Expr, FuncId, GeneratorClass, Place, Rep, Site, Stmt, Var};

impl Lowering<'_, '_> {
    /// The reps of `def` when it has a `yield`, and `None` otherwise.
    pub(super) fn yields_of(&self, def: &ast::StmtFunctionDef) -> Result<Option<Yields>, Error> {
        if !has_yield(def) {
            return Ok(None);
        }
        let info = function_info(self.model(), def).ok_or_else(|| unsupported(def, "this def"))?;
        // The result is an `Iterator`, an `Iterable` or a `Generator`, which
        // hold a generator as a uniform value.
        let (item, result) = match info.ret {
            Shape::Instance(class, args) if self.is_structural(&class) => {
                let ret = Shape::Instance(class, args);
                let result = result_shape(&ret).unwrap_or(Shape::None);
                (self.item_shape(ret), Some(result))
            }
            _ => (None, None),
        };
        (self.value_rep(item).zip(self.value_rep(result)))
            .map(|(item, result)| Some(Yields { item, result }))
            .ok_or_else(|| unsupported(&def.name, "a generator of this type"))
    }

    /// The class of the generators of a function with the reps `yields`.
    pub(super) fn class_of_generator(&self, yields: Yields) -> ClassId {
        let name = match yields.result {
            Rep::None => "Generator",
            _ => "ResultGenerator",
        };
        self.prelude_class_named("iterators", name)
    }

    /// The end of the body of a function with `yield`, which gives `value`,
    /// a value of the rep of the result, to the generator. A `return` whose
    /// `finally` leaves by a `break` does not end the body, so the end
    /// without a value gives a `None`.
    fn end_of_generator(&self, yields: Yields, value: Expr) -> Stmt {
        let set = if yields.result == Rep::None {
            match value {
                Expr::None => return Stmt::Return(Some(Expr::Bool(false))),
                value => Stmt::Expr(value),
            }
        } else {
            let class = self.class_of_generator(yields);
            let (field, rep) = self.named_field(class, "result");
            Stmt::SetField {
                object: Expr::Generator(class),
                class,
                field,
                value: widen(value, rep),
            }
        };
        Stmt::Return(Some(Expr::block(vec![set], Expr::Bool(false))))
    }

    /// `r` in a function with `yield`.
    pub(super) fn return_of_generator(
        &self,
        r: &ast::StmtReturn,
        yields: Yields,
    ) -> Result<Stmt, Error> {
        let value = match r.value.as_deref() {
            None => Expr::None,
            Some(value) => (self.coerce(self.expr(value)?, yields.result))
                .ok_or_else(|| unsupported(value, "a return of this type"))?,
        };
        Ok(self.end_of_generator(yields, value))
    }

    /// The body of a function that makes a generator with the
    /// `__qualname__` `name`, a `def` with a `yield` or the function of a
    /// generator expression, with the variables of its parameters. `scope`
    /// is the scope of the body of the generator, after the lowering gave
    /// its code `body`, `params` has the rep of each parameter, `ret` is the
    /// rep of the result, and `yields` has the reps of the generator.
    pub(super) fn generator_maker(
        &self,
        name: String,
        (scope, mut body): (Scope, Vec<Stmt>),
        (params, ret): (&[Rep], Rep),
        yields: Yields,
    ) -> (Vec<Var>, Vec<Stmt>) {
        body.push(self.end_of_generator(yields, Expr::None));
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
        let class = self.class_of_generator(yields);
        let object = self.new_copy(class, vec![resume, Expr::Str(name)], Site::NONE);
        let vars = (params.iter())
            .map(|rep| Var {
                rep: *rep,
                flagged: false,
                ordered: None,
                cell: false,
                hidden: false,
            })
            .collect();
        (vars, vec![Stmt::Return(Some(widen(object, ret)))])
    }

    /// `yield value` as a statement.
    pub(super) fn yield_(&self, node: &ast::ExprYield) -> Result<Stmt, Error> {
        let value = match node.value.as_deref() {
            Some(value) => self.expr(value)?,
            None => Expr::None,
        };
        self.yield_value(node, value)
    }

    /// The `yield` of `value` at `node`, a `yield` or a `yield from`.
    fn yield_value(&self, node: &impl Ranged, value: Expr) -> Result<Stmt, Error> {
        let Stmt::Yield { value, saved } = self.yield_item(node, value)? else {
            unreachable!("a yield");
        };
        let value = Expr::block(self.abandoned(node)?, value);
        Ok(Stmt::Yield { value, saved })
    }

    /// The `yield` of `value`, an item at `node` of the generator that the
    /// lowering is in, out of any `try` and any `with` of the generator.
    pub(super) fn yield_item(&self, node: &impl Ranged, value: Expr) -> Result<Stmt, Error> {
        let item = (self.scope.borrow().as_ref())
            .and_then(|scope| scope.yields)
            .map(|yields| yields.item)
            .ok_or_else(|| unsupported(node, "a yield here"))?;
        let value =
            (self.coerce(value, item)).ok_or_else(|| unsupported(node, "a yield of this type"))?;
        Ok(Stmt::Yield {
            value: widen(value, Rep::Uniform),
            saved: Vec::new(),
        })
    }

    /// `yield from iterable` as a statement, a loop with a `yield` of each
    /// item, with the variable of the iterator, which `()` does not have.
    /// Every exception of the iteration has the site of `node`.
    pub(super) fn yield_from(&self, node: &ast::ExprYieldFrom) -> Result<(Vec<Stmt>, Held), Error> {
        let iterable = &*node.value;
        let site = self.site(node.range());
        let value = self.expr(iterable)?;
        // The checker gives the items of `()` no type.
        if let Some(class) = self.tuple_object(value.rep())
            && self.is_empty_tuple(class)
        {
            return Ok((vec![Stmt::Expr(value)], None));
        }
        if self.may_close(&value) {
            let what = "a yield from over an iterator with a close";
            return Err(unsupported(node, what));
        }
        let iter = Rep::Object(self.prelude_class_named("iterators", "Iter"));
        let as_iter = |value| {
            (self.coerce(self.iter_from(iterable, value, site)?, iter))
                .ok_or_else(|| unsupported(iterable, "an iterable of this type"))
        };
        let it = match self.union_reps(&value, iterable)? {
            Some(reps) => self.by_reps([(value, reps)], &|[value]| as_iter(value))?,
            None => self.iter_from(iterable, value, site)?,
        };
        let mut stmts = Vec::new();
        let it = self.hold(&mut stmts, it);
        let mut next = Vec::new();
        let step = self.hold(&mut next, self.iterator_call(read(it), "next", site));
        let item = (self.rep_of(self.iterated_shape(iterable)))
            .and_then(|rep| self.convert(self.step_field(step, 1), rep, site))
            .ok_or_else(|| unsupported(iterable, "items of this type"))?;
        let delegate = |on| {
            let args = vec![widen(read(it), iter), Expr::Bool(on)];
            (self.module_call_at("iterators", node, "delegate", args, site)).map(Stmt::Expr)
        };
        stmts.push(Stmt::While {
            cond: Expr::block(next, self.step_field(step, 0)),
            body: vec![
                delegate(true)?,
                self.yield_value(node, item)?,
                delegate(false)?,
            ],
            else_: Vec::new(),
        });
        Ok((stmts, Some(it)))
    }

    /// The code that `lower` gives for a statement with the value of `node`,
    /// after the loop of `node`. Every read of `node` reads a variable with
    /// the value that the generator of `node` returned.
    pub(super) fn with_yield_from(
        &self,
        node: &ast::ExprYieldFrom,
        lower: impl FnOnce() -> Result<Vec<Stmt>, Error>,
    ) -> Result<Vec<Stmt>, Error> {
        let what = "the value of a yield from over this type";
        // The `StopIteration` of another iterator may have a value too.
        let shape = expr_shape(self.model(), &*node.value)
            .filter(|shape| self.structure_of(shape.clone()).is_some())
            .and_then(|shape| result_shape(&shape))
            .ok_or_else(|| unsupported(node, what))?;
        let (mut stmts, it) = self.yield_from(node)?;
        let site = self.site(node.range());
        let iter = Rep::Object(self.prelude_class_named("iterators", "Iter"));
        let value = if matches!(shape, Shape::None) {
            Substitute::Once(Expr::None)
        } else {
            let args = vec![widen(read(it.expect("a generator")), iter)];
            let result = self.module_call_at("iterators", node, "result_of", args, site)?;
            let result = self.hold(&mut stmts, result);
            // A generator that ended before the `yield from` gives `None`.
            if !self.takes_none(&shape) {
                let text = "the value of a yield from over a generator that ended before it";
                stmts.push(Stmt::If {
                    cond: Expr::IsNone(Box::new(read(result))),
                    then: vec![self.raise_stmt(
                        Class::Limit,
                        Some(Expr::Str(text.to_owned())),
                        site,
                    )],
                    else_: Vec::new(),
                });
            }
            let value = (self.rep_of(Some(shape)))
                .and_then(|rep| self.convert(read(result), rep, site))
                .ok_or_else(|| unsupported(node, what))?;
            match self.hold(&mut stmts, value) {
                (Place::Local(var), rep) => Substitute::Local(var, rep),
                (Place::Global(_), _) => unreachable!("a yield from outside a function"),
            }
        };
        self.substitutes.borrow_mut().push((node.range(), value));
        let lowered = lower();
        (self.substitutes.borrow_mut()).retain(|(range, _)| *range != node.range());
        stmts.extend(lowered?);
        Ok(stmts)
    }

    /// Returns `true` if `None` is a value of `shape`, `false` otherwise.
    fn takes_none(&self, shape: &Shape) -> bool {
        match shape {
            Shape::None => true,
            Shape::Union(shapes) => shapes.iter().any(|shape| self.takes_none(shape)),
            Shape::Instance(class, _) if self.is_structural(class) => false,
            Shape::Instance(class, _) if self.is_protocol(class) => {
                self.protocol_builtins(class).contains(&Builtin::None)
            }
            Shape::Instance(class, _) => self.is_object(class),
            _ => false,
        }
    }

    /// Returns `true` if the iterator over `value` may be an object of the
    /// program with an attribute `close`, `false` otherwise. CPython calls
    /// it when the program drops a generator that is stopped at a `yield
    /// from` over the iterator.
    fn may_close(&self, value: &Expr) -> bool {
        let mut iterator = value.rep();
        if let Rep::Object(class) = iterator
            && let Some(iter) = self.program_method(class, "__iter__")
        {
            iterator = self.funcs.borrow().get(iter.func()).ret;
        }
        let classes = self.classes.borrow();
        let found = match iterator {
            Rep::Object(class) => classes.descendants(class),
            Rep::Uniform | Rep::ObjectOrNone(_) => self.all_classes().collect(),
            _ => Vec::new(),
        };
        (found.into_iter()).any(|class| {
            classes.get(class).copy.is_none()
                && classes.find_method(class, "__next__").is_some()
                && classes.may_have_attribute(class, "close")
        })
    }

    /// CPython raises a `GeneratorExit` at the `yield` of a generator that
    /// the program drops, and the compiled program never does. So the
    /// lowering refuses `node` where the exception runs code of the program
    /// or changes a variable that other code reads. The exception evaluates
    /// the classes of each `except` around `node`, and the statements stop
    /// the program when one of the classes has no value yet.
    fn abandoned(&self, node: &impl Ranged) -> Result<Vec<Stmt>, Error> {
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
        node: &impl Ranged,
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

/// The type of the value that a generator of `shape` returns, when `shape`
/// is a `Generator` of `typing`, and `None` for another structural type.
fn result_shape(shape: &Shape) -> Option<Shape> {
    match shape {
        Shape::Instance(class, args)
            if matches!(class.name.as_str(), "Generator" | "GeneratorType") =>
        {
            args.get(2).cloned()
        }
        _ => None,
    }
}

/// The `yield from` whose value `stmt`, an assignment or a `return`, takes
/// before it runs other code, and `None` for another statement.
pub(super) fn yield_from_value(stmt: &ast::Stmt) -> Option<&ast::ExprYieldFrom> {
    let value = match stmt {
        ast::Stmt::Assign(a) => Some(&a.value),
        ast::Stmt::AnnAssign(a) => a.value.as_ref(),
        ast::Stmt::Return(r) => r.value.as_ref(),
        _ => None,
    };
    value?.as_yield_from_expr()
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

/// What is around a node of a file.
#[derive(Default)]
pub(super) struct Around {
    /// The start of the `__qualname__` of a function at the node.
    pub qualname: String,
    /// The arguments of the innermost call with the node in them.
    pub arguments: Option<TextRange>,
}

impl Around {
    /// What is around the node at `range` of the file with `suite`.
    pub(super) fn of(suite: &[ast::Stmt], range: TextRange) -> Around {
        let mut search = Search {
            range,
            around: Around::default(),
        };
        search.visit_body(suite);
        search.around
    }
}

struct Search {
    range: TextRange,
    around: Around,
}

impl Search {
    /// Returns `true` if the node is inside `outer`, `false` otherwise.
    fn is_in(&self, outer: &impl Ranged) -> bool {
        outer.range().contains_range(self.range) && outer.range() != self.range
    }
}

impl<'a> Visitor<'a> for Search {
    fn visit_stmt(&mut self, stmt: &'a ast::Stmt) {
        if !self.is_in(stmt) {
            return;
        }
        // The defaults and the decorators run in the code around the `def`,
        // and so do the bases of a class.
        let (name, body, inside) = match stmt {
            ast::Stmt::FunctionDef(def) => (&def.name, &def.body, ".<locals>."),
            ast::Stmt::ClassDef(class) => (&class.name, &class.body, "."),
            _ => return walk_stmt(self, stmt),
        };
        if body
            .iter()
            .any(|stmt| stmt.range().contains_range(self.range))
        {
            self.around.qualname.push_str(name.as_str());
            self.around.qualname.push_str(inside);
            self.visit_body(body);
        } else {
            walk_stmt(self, stmt);
        }
    }

    fn visit_expr(&mut self, expr: &'a ast::Expr) {
        if !self.is_in(expr) {
            return;
        }
        match expr {
            ast::Expr::Lambda(lambda) if lambda.body.range().contains_range(self.range) => {
                self.around.qualname.push_str("<lambda>.<locals>.");
            }
            ast::Expr::Generator(generator)
                if !(generator.generators.first())
                    .is_some_and(|first| first.iter.range().contains_range(self.range)) =>
            {
                self.around.qualname.push_str("<genexpr>.");
            }
            _ => {}
        }
        walk_expr(self, expr);
    }

    fn visit_arguments(&mut self, arguments: &'a ast::Arguments) {
        if self.is_in(arguments) {
            self.around.arguments = Some(arguments.range());
            walk_arguments(self, arguments);
        }
    }
}

/// The `__qualname__` of `def`, a function of the file with `suite`.
pub(super) fn qualified_name(suite: &[ast::Stmt], def: &ast::StmtFunctionDef) -> String {
    Around::of(suite, def.range()).qualname + def.name.as_str()
}
