//! The functions with `yield`. Such a function makes an object of
//! `Generator` of the prelude, whose `resume` is the code of the body. The
//! body captures what the function captures and then the parameters.

use ruff_python_ast as ast;
use ruff_python_ast::visitor::{Visitor, walk_expr, walk_stmt};
use ruff_text_size::Ranged;

use super::around::Around;
use super::build::{param, read, switch, widen};
use super::exceptions::except_reads;
use super::prelude_class::PreludeClass;
use super::reps::TypeArg;
use super::scope::{Scope, Vars};
use super::shapes::{Builtin, Shape, expr_shape, function_info};
use super::structural::{Method, Structure};
use super::{Held, Lowering, Yields, unsupported};
use crate::Error;
use crate::ir::{
    Captured, ClassId, Expr, Func, FuncId, GeneratorClass, Place, Rep, Role, Site, Stmt, Var,
};

/// What the lowering refuses, since the compiled program never calls the
/// `close`.
const CLOSES: &str = "a yield from over an iterator with a close";

impl Lowering<'_, '_> {
    /// The reps of `def` when it has a `yield`, and `None` otherwise.
    pub(super) fn yields_of(&self, def: &ast::StmtFunctionDef) -> Result<Option<Yields>, Error> {
        if !has_yield(def) {
            return Ok(None);
        }
        let info = function_info(self.model(), def).ok_or_else(|| unsupported(def, "this def"))?;
        // The result is an `Iterator`, an `Iterable`, a `Generator` or an
        // `object`, which hold a generator as a uniform value.
        let (item, result) = match info.ret {
            Shape::Instance(class, args) if self.is_structural(&class) => {
                let ret = Shape::Instance(class, args);
                let result = self.generator_result(&ret).unwrap_or(Shape::None);
                (self.item_shape(ret), Some(result))
            }
            // A generator is an `object`, and it may be the object of a
            // protocol, whose items and result may be of any type.
            Shape::Instance(class, _) if self.holds_any_class(&class) => {
                (Some(Shape::Any), Some(Shape::Any))
            }
            _ => (None, None),
        };
        (self.value_rep(item).zip(self.value_rep(result)))
            .map(|(item, result)| Some(Yields { item, result }))
            .ok_or_else(|| unsupported(&def.name, "a generator of this type"))
    }

    /// The class of the generators of a function with the reps `yields`.
    pub(super) fn class_of_generator(&self, yields: Yields) -> ClassId {
        self.prelude_class(match yields.result {
            Rep::None => PreludeClass::Generator,
            _ => PreludeClass::ResultGenerator,
        })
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

    /// `cleanup`, the code of a `finally` with a `return`. In a function with `yield`, the
    /// value of a `return` is in the generator while the cleanup runs, so
    /// a cleanup that ends gives the generator its value back, which a
    /// `return` that the cleanup drops may have changed.
    pub(super) fn keeping_result(&self, cleanup: Vec<Stmt>) -> Vec<Stmt> {
        let yields = (self.context.scope.borrow().as_ref()).and_then(|scope| scope.yields);
        let Some(yields) = yields.filter(|yields| yields.result != Rep::None) else {
            return cleanup;
        };
        let class = self.class_of_generator(yields);
        let (field, rep) = self.named_field(class, "result");
        let saved = self.hidden_var(rep);
        let save = Stmt::Assign {
            targets: vec![saved],
            value: self.field_at(Expr::Generator(class), class, field),
        };
        let restore = Stmt::SetField {
            object: Expr::Generator(class),
            class,
            field,
            value: read((saved, rep)),
        };
        std::iter::once(save)
            .chain(cleanup)
            .chain([restore])
            .collect()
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
                .ok_or_else(|| self.unsupported_type(value, "a return of this type"))?,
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
        let generator = self.prelude_class(PreludeClass::Generator);
        let ty = self.func_type(vec![Rep::Object(generator)], Rep::Bool);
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
        let object = self.new_copy(class, vec![resume, Expr::Str(name)], Site::Never);
        let mut vars = Vars::default();
        for rep in params {
            vars.add_named(*rep);
        }
        (vars.list, vec![Stmt::Return(Some(widen(object, ret)))])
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
        self.yield_item(node, Expr::block(self.abandoned(node)?, value))
    }

    /// The `yield` of `value`, an item at `node` of the generator that the
    /// lowering is in, out of any `try` and any `with` of the generator.
    pub(super) fn yield_item(&self, node: &impl Ranged, value: Expr) -> Result<Stmt, Error> {
        let item = (self.context.scope.borrow().as_ref())
            .and_then(|scope| scope.yields)
            .map(|yields| yields.item)
            .ok_or_else(|| unsupported(node, "a yield here"))?;
        let value =
            (self.coerce(value, item)).ok_or_else(|| unsupported(node, "a yield of this type"))?;
        Ok(Stmt::Yield {
            value: self.uniform(value),
            saved: Vec::new(),
        })
    }

    /// `yield from iterable` as a statement, a loop with a `yield` of each
    /// item, with the variable of the iterator, which `()` does not have.
    /// Every exception of the iteration has the site of `node`.
    pub(super) fn yield_from(&self, node: &ast::ExprYieldFrom) -> Result<(Vec<Stmt>, Held), Error> {
        let iterable = &*node.value;
        let site = self.site(node.range());
        let value = self.items_expr(iterable)?;
        // The checker gives the items of `()` no type.
        if let Some(class) = self.fixed_tuple(value.rep())
            && self.is_empty_tuple(class)
        {
            return Ok((vec![Stmt::Expr(value)], None));
        }
        let iter = Rep::Object(self.prelude_class(PreludeClass::Iter));
        let it = if self.is_unknown(iterable) {
            self.unknown_iter(iterable, value, site)
        } else if self.may_close(&value) {
            return Err(unsupported(node, CLOSES));
        } else {
            let reps = self.union_reps(&value, iterable);
            self.each_iter((iterable, value), reps, iter, &|value| {
                self.iter_from(iterable, value, site)
            })?
        };
        let body = |it, item| {
            let item = (self.rep_of(self.iterated_shape(iterable)))
                .and_then(|rep| self.coerce_or_narrow(item, rep, site))
                .ok_or_else(|| self.unsupported_type(iterable, "items of this type"))?;
            let delegate = |on| {
                let args = vec![widen(read(it), iter), Expr::Bool(on)];
                (self.prelude_call_at(node, ("iterators", "delegate"), args, site)).map(Stmt::Expr)
            };
            Ok(vec![
                delegate(true)?,
                self.yield_value(node, item)?,
                delegate(false)?,
            ])
        };
        let (stmts, it) = self.next_loop(it, site, body, || Ok(Vec::new()))?;
        Ok((stmts, Some(it)))
    }

    /// The iterator of a `yield from` over `value`, the value of `iterable`,
    /// whose type the checker does not know. The library goes over one, and
    /// a program that has an iterator with a `close` may never give it to the
    /// library, so the program stops when the iterator is one.
    fn unknown_iter(&self, iterable: &ast::Expr, value: Expr, site: Site) -> Expr {
        let method = |method, value, ret| {
            let structure = Structure::iterator(TypeArg { rep: Rep::Uniform });
            let node = (iterable, structure);
            self.structural_method(node, method, (value, Vec::new()), (ret, None), site)
        };
        let mut stmts = Vec::new();
        let value = self.uniform(value);
        let it = self.hold(&mut stmts, method(Method::IterValue, value, Rep::Uniform));
        let closing = (self.all_classes())
            .filter(|&class| self.closes(class))
            .map(|class| (class, ()));
        let limit = |(), _| vec![self.limit_unsupported(CLOSES, site)];
        stmts.push(switch(|| read(it), closing, limit));
        let iter = Rep::Object(self.prelude_class(PreludeClass::Iter));
        Expr::block(stmts, method(Method::AsIter, read(it), iter))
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
            .and_then(|shape| self.generator_result(&shape))
            .ok_or_else(|| self.unsupported_type_of(node, what, &*node.value))?;
        let (mut stmts, it) = self.yield_from(node)?;
        let site = self.site(node.range());
        let iter = Rep::Object(self.prelude_class(PreludeClass::Iter));
        let lowered = if matches!(shape, Shape::None) {
            self.substituting_value(node.range(), Expr::None, lower)?
        } else {
            let it = widen(read(it.expect("a generator")), iter);
            let args = vec![it, Expr::Bool(self.takes_none(&shape))];
            let result = self.prelude_call_at(node, ("iterators", "result_of"), args, site)?;
            let value = (self.rep_of(Some(shape)))
                .and_then(|rep| self.coerce_or_narrow(result, rep, site))
                .ok_or_else(|| unsupported(node, what))?;
            let (Place::Local(var), rep) = self.hold(&mut stmts, value) else {
                unreachable!("a yield from outside a function");
            };
            self.substituting_local(&[node.range()], (var, rep), lower)?
        };
        stmts.extend(lowered);
        Ok(stmts)
    }

    /// Returns `true` if `None` is a value of `shape`, `false` otherwise.
    pub(super) fn takes_none(&self, shape: &Shape) -> bool {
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
        let found = match iterator {
            Rep::Object(class) => self.classes.borrow().descendants(class),
            Rep::Uniform | Rep::ObjectOrNone(_) => self.all_classes().collect(),
            _ => Vec::new(),
        };
        (found.into_iter()).any(|class| self.closes(class))
    }

    /// Returns `true` if the objects of `class` are iterators that may have
    /// an attribute `close`, `false` otherwise.
    fn closes(&self, class: ClassId) -> bool {
        let classes = self.classes.borrow();
        classes.find_method(class, "__next__").is_some()
            && classes.may_have_attribute(class, "close")
    }

    /// CPython raises a `GeneratorExit` at the `yield` of a generator that
    /// the program drops, and the compiled program never does. So the
    /// lowering refuses `node` where the exception runs code of the program
    /// or changes a variable that other code reads. The exception evaluates
    /// the classes of each `except` around `node`, and the statements stop
    /// the program when one of the classes has no value yet.
    fn abandoned(&self, node: &impl Ranged) -> Result<Vec<Stmt>, Error> {
        let mut checks = Vec::new();
        for stmt in Around::of(self.context.unit.get().suite, node.range()).stmts {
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
            then: vec![self.limit_unsupported(text, self.site(node.range()))],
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
        let exit = self.cached_exception("GeneratorExit");
        if classes.iter().any(|class| self.descends(exit, *class)) {
            return Err(catches());
        }
        let alias = (except_reads(type_).iter().zip(&classes))
            .any(|(read, class)| self.is_builtin_exception(*class) && self.is_alias(read));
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
            Some((Place::Local(var), _)) => (self.context.scope.borrow().as_ref())
                .and_then(|scope| scope.vars.vars.list.get(var.index()))
                .is_some_and(|var| var.cell.is_some()),
            Some((Place::Global(_), _)) => true,
            None => false,
        }
    }

    /// The class of the generators, when one of `funcs`, the functions of the
    /// program, is the body of a generator.
    pub(super) fn generator_class(&self, funcs: &[Func]) -> Option<GeneratorClass> {
        if !(funcs.iter().filter_map(Func::code))
            .any(|code| matches!(code.role, Role::Generator { .. }))
        {
            return None;
        }
        let class = self.prelude_class(PreludeClass::Generator);
        let field = |name| self.named_field(class, name).0;
        Some(GeneratorClass {
            class,
            state: field("state"),
            item: field("item"),
            frame: field("frame"),
        })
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
