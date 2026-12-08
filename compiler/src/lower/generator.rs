//! The generator expressions. One that is a value is an object of
//! `Generator` of the prelude, as the one of a function with `yield`.
//!
//! A consumer, as `sum(x for x in xs)`, runs its generator at once. The
//! code of such a generator is a function with the frame `<genexpr>`, which
//! takes the first iterable, as in CPython, where the code around it runs
//! the iterable. The consumer runs in the frame of the code around it too.

use ruff_python_ast as ast;
use ruff_python_ast::visitor::{Visitor, walk_expr};
use ruff_text_size::{Ranged, TextRange};
use ty_python_semantic::types::lowering::{Shape, expr_shape};

use super::capture::{Captures, free_names_of_generator, inner_reads};
use super::class::{generated_call, param};
use super::exceptions::set_cause;
use super::flow::names_in;
use super::yields::Around;
use super::{Locals, Lowering, Scope, ScopeCapture, Substitute, Yields, read, unsupported};
use crate::Error;
use crate::cpython::Class;
use crate::ir::{Captured, Expr, Place, Rep, Site, Stmt};

/// The name of the function of a generator expression.
pub(super) const GENEXPR: &str = "<genexpr>";

/// What the function of a generator does with each value.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Consume {
    /// Puts the values in a new list, which the consumer takes. CPython
    /// makes the list too for `join` and `sorted`, but `sum`, `min` and
    /// `max` take the values as they come.
    List,
    /// Gives `True` at the first value that is true, for `any`.
    Any,
    /// Gives `False` at the first value that is false, for `all`.
    All,
    /// Adds each value to the state of `math.fsum`, which the consumer
    /// takes, and stops at the first sum that overflows.
    Fsum,
}

impl Lowering<'_, '_> {
    /// The value of `arg`, the argument of the consumer `call`, with a
    /// generator expression as the list of its values.
    pub(super) fn consumed_list(
        &self,
        call: &ast::ExprCall,
        arg: &ast::Expr,
    ) -> Result<Expr, Error> {
        match arg {
            ast::Expr::Generator(generator) => self.generator(call, generator, Consume::List),
            arg => self.expr(arg),
        }
    }

    /// The value of `arg`, the iterable of the consumer `call`, which
    /// runs in the statements that come first. A generator expression gives
    /// its first iterable there, and its values in the list that comes
    /// after.
    pub(super) fn held_iterable(
        &self,
        call: &ast::ExprCall,
        arg: &ast::Expr,
    ) -> Result<(Vec<Stmt>, Expr), Error> {
        if let ast::Expr::Generator(generator) = arg {
            return self.generator_call(call, generator, Consume::List);
        }
        let mut stmts = Vec::new();
        let value = self.expr(arg)?;
        let value = read(self.hold(&mut stmts, value));
        Ok((stmts, value))
    }

    /// The call at `call` of the function of `generator`, which gives what
    /// `consume` asks.
    pub(super) fn generator(
        &self,
        call: &ast::ExprCall,
        generator: &ast::ExprGenerator,
        consume: Consume,
    ) -> Result<Expr, Error> {
        let (stmts, value) = self.generator_call(call, generator, consume)?;
        Ok(Expr::block(stmts, value))
    }

    /// [`Self::generator`] as the statements that run the parts of the
    /// first iterable, in order, and the call that runs the generator.
    pub(super) fn generator_call(
        &self,
        call: &ast::ExprCall,
        generator: &ast::ExprGenerator,
        consume: Consume,
    ) -> Result<(Vec<Stmt>, Expr), Error> {
        self.check_new_frame(generator, "a generator expression")?;
        let Some(first) = generator.generators.first() else {
            return Err(unsupported(generator, "this generator expression"));
        };
        if first.is_async {
            return Err(unsupported(first, "an async comprehension"));
        }
        let ret = match consume {
            Consume::List => {
                let shape = expr_shape(self.model(), &*generator.elt)
                    .ok_or_else(|| unsupported(&*generator.elt, "a value of this type"))?;
                self.rep_of(Some(Shape::List(Box::new(shape))))
                    .ok_or_else(|| unsupported(&*generator.elt, "a list of this type"))?
            }
            Consume::Any | Consume::All => Rep::Bool,
            Consume::Fsum => Rep::Object(self.prelude_class_named("math", "Fsum")),
        };

        let mut stmts = Vec::new();
        let mut operands = Vec::new();
        for (node, value) in self.generator_operands(&first.iter)? {
            let held = self.hold(&mut stmts, value);
            operands.push((node, read(held)));
        }
        let mut operands = operands.into_iter();
        let (first_node, first_arg) = operands.next().expect("an iterable with a part");
        let first_rep = first_arg.rep();
        let (vars, order, inner) = self.generator_vars(generator, first_rep)?;
        let (param, _) = vars.find(".0").expect("the parameter .0");
        let mut substitutes = vec![(
            first_node,
            Substitute::Once(Expr::Load {
                place: Place::Local(param),
                rep: first_rep,
                check: None,
            }),
        )];
        // The code around the generator runs the other parts of the first
        // iterable too, and the function captures them.
        let free = free_names_of_generator(generator);
        let (mut captured, mut captures) =
            self.closure_captures(generator, generator.range(), free)?;
        for (node, value) in operands {
            let index = u32::try_from(captures.len()).expect("fewer than 2^32 captures");
            let rep = value.rep();
            captured.push(Captured::Value(value));
            // A capture without a name holds a part of the first iterable.
            captures.push(ScopeCapture {
                name: String::new(),
                rep,
                cell: false,
                unbound: false,
                import: None,
            });
            substitutes.push((
                node,
                Substitute::Once(Expr::Capture {
                    index,
                    rep,
                    check: None,
                }),
            ));
        }
        let scope = Scope {
            expression: true,
            inner,
            ..Scope::function(GENEXPR.to_owned(), 1, ret, vars, order, captures)
        };
        let ty = self.func_type(vec![first_rep], ret);
        let (scope, body) = self.in_scope(scope, || {
            let outer = self.substitutes.replace(substitutes);
            let body = self.generator_body(generator, consume, ret);
            self.substitutes.replace(outer);
            body
        });
        let code = self.define_code(ty, scope, body?);
        let site = self.site(call.range());
        let call = Expr::CallValue {
            callee: Box::new(Expr::Closure {
                func: code,
                ty,
                captures: Some(captured),
                defaults: Vec::new(),
            }),
            args: vec![first_arg],
            rep: ret,
            site,
            // CPython makes the generator in a frame of its own, before the
            // consumer runs it, and the frame raises at the generator, with
            // the parentheses of the call when the generator has none.
            limit: self.site(if generator.parenthesized {
                generator.range()
            } else {
                call.arguments.range()
            }),
        };
        Ok((stmts, self.stop_iteration_guard(call, site)))
    }

    /// The variables of the function of `generator`, their order and what
    /// the functions inside it capture. The names that the loops bind are
    /// the locals of the frame, after `.0`, the parameter of `first`.
    fn generator_vars(
        &self,
        generator: &ast::ExprGenerator,
        first: Rep,
    ) -> Result<(Locals, Vec<String>, Captures), Error> {
        let mut vars = Locals::default();
        vars.add(".0", first);
        let mut order = vec![".0".to_owned()];
        for clause in &generator.generators {
            for name in names_in(&clause.target) {
                let id = name.id.as_str();
                if order.iter().any(|known| known == id) {
                    continue;
                }
                let rep = self
                    .rep_of(expr_shape(self.model(), &ast::Expr::Name(name.clone())))
                    .ok_or_else(|| unsupported(name, "a variable of this type"))?;
                vars.add(id, rep);
                order.push(id.to_owned());
            }
        }
        let mut inner = Captures::default();
        for read in inner_reads(&generator.generators, &[&generator.elt]) {
            let (var, rep) = vars.find(read.name).expect("a name of the generator");
            if rep == Rep::None {
                return Err(unsupported(generator, "a capture of a variable of None"));
            }
            vars.get_mut(var).cell = true;
            inner.cells.insert(read.name.to_owned());
            let names = inner.funcs.entry(read.function).or_default();
            names.push((read.name.to_owned(), read.unbound));
        }
        Ok((vars, order, inner))
    }

    /// `generator` as a value, an object of `Generator` of the prelude. As
    /// in CPython, the code around it calls `iter` on the first iterable
    /// and then the function that makes the generator.
    pub(super) fn generator_value(&self, generator: &ast::ExprGenerator) -> Result<Expr, Error> {
        self.check_new_frame(generator, "a generator expression")?;
        let Some((first, rest)) = generator.generators.split_first() else {
            return Err(unsupported(generator, "this generator expression"));
        };
        if first.is_async {
            return Err(unsupported(first, "an async comprehension"));
        }
        let yields = Yields {
            item: (self.value_rep(expr_shape(self.model(), &*generator.elt)))
                .ok_or_else(|| unsupported(generator, "a generator of this type"))?,
            result: Rep::None,
        };
        let iterable = self.loop_iterable(&first.iter)?;
        let it = self.first_iter(&first.iter, iterable, self.site(first.iter.range()))?;
        let params = [it.rep()];
        let (vars, order, inner) = self.generator_vars(generator, it.rep())?;
        let free = free_names_of_generator(generator);
        let (captured, captures) = self.closure_captures(generator, generator.range(), free)?;
        let scope = Scope {
            expression: true,
            inner,
            yields: Some(yields),
            ..Scope::function(
                GENEXPR.to_owned(),
                1,
                Rep::Bool,
                vars,
                order,
                captures.clone(),
            )
        };
        let (scope, body) = self.in_scope(scope, || {
            let site = self.site(first.iter.range());
            let it = self.iter_again(&first.iter, param(0, it.rep()), site)?;
            let body = &mut || {
                Ok(vec![
                    self.yield_item(&*generator.elt, self.expr(&generator.elt)?)?,
                ])
            };
            self.for_iter(
                (&first.target, &first.iter),
                it,
                site,
                &mut || self.clause_body(first, rest, body),
                &[],
            )
        });
        let around = Around::of(self.unit.get().suite, generator.range());
        let name = around.qualname + GENEXPR;
        let (vars, body) = self.generator_maker(name, (scope, body?), (&params, yields));
        let ty = self.func_type(params.to_vec(), Rep::Uniform);
        let code = self.define_code_with(ty, (vars, params.len()), &captures, body);
        // The argument of a call without parentheses of its own has those of
        // the call.
        let range = (around.arguments)
            .filter(|_| !generator.parenthesized)
            .unwrap_or_else(|| generator.range());
        let site = self.site(range);
        Ok(Expr::CallValue {
            callee: Box::new(Expr::Closure {
                func: code,
                ty,
                captures: Some(captured),
                defaults: Vec::new(),
            }),
            args: vec![it],
            rep: Rep::Uniform,
            site,
            limit: site,
        })
    }

    /// `call`, the call of the function of a generator expression, in a
    /// `try` whose handler raises the `RuntimeError` of PEP 479 at `site`
    /// for a `StopIteration` that the generator lets out. A program that
    /// never names `StopIteration` needs no `try`. The `try` adds no
    /// frame, since the traceback of the `StopIteration` ends at
    /// `<genexpr>`. The test of truth of `any` and of `all` runs in the
    /// function, and it raises nothing, since the lowering refuses a
    /// generator of objects there.
    fn stop_iteration_guard(&self, call: Expr, site: Site) -> Expr {
        if !self.stop_iteration {
            return call;
        }
        let stop = self.prelude_class_named("exceptions", "StopIteration");
        let root = self.raisable();
        // As `_PyErr_FormatFromCause` of CPython, the `StopIteration` is the
        // cause of the `RuntimeError`.
        self.chained.set(true);
        let mut raise = Vec::new();
        let text = Expr::Str("generator raised StopIteration".to_owned());
        let class = self.exception_class(Class::RuntimeError);
        let error = self.hold(&mut raise, self.exception_object(class, Some(text), site));
        let caught = self.exception_or_none(Expr::Caught(root));
        set_cause(&mut raise, error, caught.expect("an exception as a cause"));
        raise.push(Stmt::Raise {
            value: read(error),
            site,
        });
        let handler = vec![Stmt::If {
            cond: self.instance_of_class(stop),
            then: raise,
            else_: vec![Stmt::Reraise],
        }];
        let mut body = Vec::new();
        let result = self.hold(&mut body, call);
        let try_ = Stmt::Try {
            body,
            handler,
            else_: Vec::new(),
            frame: false,
        };
        Expr::block(vec![try_], read(result))
    }

    /// The code of the function of `generator`, whose result has `ret`.
    fn generator_body(
        &self,
        generator: &ast::ExprGenerator,
        consume: Consume,
        ret: Rep,
    ) -> Result<Vec<Stmt>, Error> {
        let result = self.hidden_var(ret);
        let read = || Expr::Load {
            place: result,
            rep: ret,
            check: None,
        };
        let mut stmts = Vec::new();
        let list = match consume {
            Consume::List => self.list_class(ret),
            _ => None,
        };
        let last = match (consume, list) {
            (Consume::List, Some(list)) => {
                stmts.push(Stmt::Assign {
                    targets: vec![result],
                    value: self.list_from(list, Vec::new(), self.site(generator.range())),
                });
                read()
            }
            (Consume::Fsum, _) => {
                let class = self.prelude_class_named("math", "Fsum");
                let site = self.site(generator.range());
                stmts.push(Stmt::Assign {
                    targets: vec![result],
                    value: self.new_copy(class, Vec::new(), site),
                });
                read()
            }
            (Consume::Any, _) => Expr::Bool(false),
            _ => Expr::Bool(true),
        };
        stmts.extend(self.clauses(&generator.generators, &mut || {
            let put = match (consume, list) {
                (Consume::List, Some(list)) => {
                    let item = self.list_item_of(Rep::Object(list)).expect("a list");
                    let value = self.literal_item(&generator.elt, item)?;
                    let append = self.method_func(list, "append").expect("List has append");
                    let site = self.site(generator.elt.range());
                    Stmt::Expr(generated_call(append, vec![read(), value], Rep::None, site))
                }
                (Consume::Fsum, _) => {
                    let value = self.expr(&generator.elt)?;
                    let site = self.site(generator.elt.range());
                    let add = self.module_call_at(
                        "math",
                        generator,
                        "fsum_add",
                        vec![read(), value],
                        site,
                    )?;
                    Stmt::If {
                        cond: Expr::Not(Box::new(add)),
                        then: vec![Stmt::Return(Some(read()))],
                        else_: Vec::new(),
                    }
                }
                (Consume::Any, _) => Stmt::If {
                    cond: self.truth_of(&generator.elt)?,
                    then: vec![Stmt::Return(Some(Expr::Bool(true)))],
                    else_: Vec::new(),
                },
                _ => Stmt::If {
                    cond: Expr::Not(Box::new(self.truth_of(&generator.elt)?)),
                    then: vec![Stmt::Return(Some(Expr::Bool(false)))],
                    else_: Vec::new(),
                },
            };
            Ok(vec![put])
        })?);
        stmts.push(Stmt::Return(Some(last)));
        Ok(stmts)
    }

    /// The parts of `iter` that a loop runs before it starts, each one
    /// lowered in the code around the generator, with its node.
    fn generator_operands(&self, iter: &ast::Expr) -> Result<Vec<(TextRange, Expr)>, Error> {
        if let Some(range) = self.range_call(iter) {
            let operands = range
                .arguments
                .args
                .iter()
                .map(|arg| Ok((arg.range(), self.int_operand(arg)?)))
                .collect::<Result<Vec<_>, Error>>()?;
            // A step of 0 raises in the frame of `range`, where the loop of
            // the generator would raise it in its own frame.
            if let [_, _, (_, step)] = &*operands
                && !matches!(step, Expr::Int(step) if *step != 0)
            {
                return Err(unsupported(
                    range,
                    "a generator expression over a range with this step",
                ));
            }
            return Ok(operands);
        }
        let node = self.dict_loop(iter).map_or(iter, |(dict, _)| dict);
        Ok(vec![(node.range(), self.loop_iterable(node)?)])
    }

    /// The value that [`Self::substitutes`] has for `node`, and `None` for
    /// a node without one. A value for one read leaves the list.
    pub(super) fn substitute(&self, node: &impl Ranged) -> Option<Expr> {
        let mut substitutes = self.substitutes.borrow_mut();
        let i = substitutes
            .iter()
            .position(|(range, _)| *range == node.range())?;
        match substitutes.get(i) {
            Some((_, Substitute::Local(var, rep))) => Some(Expr::Load {
                place: Place::Local(*var),
                rep: *rep,
                check: None,
            }),
            _ => match substitutes.swap_remove(i).1 {
                Substitute::Once(value) => Some(value),
                Substitute::Local(..) => unreachable!("a local stays"),
            },
        }
    }
}

/// Returns `true` if `body`, the body of the program with the functions of
/// its doctests, names `StopIteration` or the builtin `next`, `false`
/// otherwise. Only the program raises a `StopIteration`, by the name of
/// the class, directly or as a base, or by a call of `next` without a
/// default.
pub(super) fn may_stop(body: &[ast::Stmt]) -> bool {
    struct Names(bool);
    impl<'a> Visitor<'a> for Names {
        fn visit_expr(&mut self, expr: &'a ast::Expr) {
            if let ast::Expr::Name(name) = expr
                && matches!(name.id.as_str(), "StopIteration" | "next")
            {
                self.0 = true;
            }
            walk_expr(self, expr);
        }
    }
    let mut names = Names(false);
    names.visit_body(body);
    names.0
}
