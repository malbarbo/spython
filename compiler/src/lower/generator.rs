//! The generator expressions that a consumer takes, as `sum(x for x in xs)`.
//! The code of a generator is a function with the frame `<genexpr>`, which
//! takes the first iterable, as in CPython, where the code around it runs
//! the iterable. The consumer runs in the frame of the code around it too.

use ruff_python_ast as ast;
use ruff_python_ast::visitor::{Visitor, walk_expr};
use ruff_text_size::{Ranged, TextRange};
use ty_python_semantic::types::lowering::{Shape, expr_shape};

use super::capture::{free_names_of_generator, free_names_of_lambda};
use super::class::generated_call;
use super::flow::names_in;
use super::{Lowering, Scope, ScopeCapture, Substitute, Vars, read, unsupported};
use crate::Error;
use crate::cpython::Class;
use crate::ir::{Captured, Expr, Link, LogicOp, Place, Rep, Site, Stmt};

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

        // The names that the loops bind are the locals of the frame, after
        // `.0`, the parameter that takes the first iterable.
        let mut stmts = Vec::new();
        let mut operands = Vec::new();
        for (node, value) in self.generator_operands(&first.iter)? {
            let held = self.hold(&mut stmts, value);
            operands.push((node, read(held)));
        }
        let mut operands = operands.into_iter();
        let (first_node, first_arg) = operands.next().expect("an iterable with a part");
        let first_rep = first_arg.rep();
        let mut vars = Vars::default();
        vars.add(".0", first_rep);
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
        // Each value of a `lambda` in the generator shares the cell of a
        // name of the generator or of a comprehension around it, which the
        // compiler does not make.
        let shared = lambdas_of_generator(generator)
            .into_iter()
            .flat_map(free_names_of_lambda)
            .any(|name| {
                order.iter().any(|known| known == name) || self.comprehension_var(name).is_some()
            });
        if shared {
            return Err(unsupported(
                generator,
                "a lambda that reads a name of a generator expression",
            ));
        }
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
        let (mut captured, mut captures) = self.generator_captures(generator)?;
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
            ..Scope::function("<genexpr>".to_owned(), 1, ret, vars, order, captures)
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
        Ok((stmts, self.stop_iteration_guard(call, consume, ret, site)))
    }

    /// `call`, the call of the function of a generator expression whose
    /// result has `ret`, in a `try` whose handler raises the `RuntimeError`
    /// of PEP 479 at `site` for a `StopIteration` that the generator lets
    /// out. The `try` adds no frame, since the traceback of the
    /// `StopIteration` ends at `<genexpr>`. The step of `any` and of `all`
    /// runs in the consumer in CPython, and a `StopIteration` of it goes on
    /// as it is. The global of [`Self::consuming`] tells, and each call
    /// keeps the value of the call around it.
    fn stop_iteration_guard(&self, call: Expr, consume: Consume, ret: Rep, site: Site) -> Expr {
        let stop = self.prelude_class_named("exceptions", "StopIteration");
        let root = self.raisable();
        let consuming = self.consuming();
        let load = |place| Expr::Load {
            place,
            rep: Rep::Bool,
            check: None,
        };
        let set = |value| Stmt::Assign {
            targets: vec![consuming],
            value,
        };
        // As `_PyErr_FormatFromCause` of CPython, the `StopIteration` is the
        // cause of the `RuntimeError`.
        self.chained.set(true);
        let mut stmts = Vec::new();
        let outer = matches!(consume, Consume::Any | Consume::All)
            .then(|| self.hold(&mut stmts, load(consuming)).0);
        if outer.is_some() {
            stmts.push(set(Expr::Bool(false)));
        }
        let mut handler = Vec::new();
        let mut cond = self.instance_of_class(stop, None);
        if let Some(outer) = outer {
            let (step, _) = self.hold(&mut handler, load(consuming));
            handler.push(set(load(outer)));
            cond = Expr::logic(LogicOp::And, cond, Expr::Not(Box::new(load(step))));
        }
        let mut raise = Vec::new();
        let text = Expr::Str("generator raised StopIteration".to_owned());
        let class = self.exception_class(Class::RuntimeError);
        let error = self.hold(&mut raise, self.exception_object(class, Some(text), site));
        raise.extend([
            Stmt::SetLink {
                exception: read(error),
                link: Link::Cause,
                value: (self.coerce(Expr::Caught(root), Rep::ObjectOrNone(root)))
                    .expect("an exception as a cause"),
            },
            Stmt::Raise {
                value: read(error),
                site,
            },
        ]);
        handler.push(Stmt::If {
            cond,
            then: raise,
            else_: vec![Stmt::Reraise],
        });
        let result = self.hidden_var(ret);
        stmts.push(Stmt::Try {
            body: vec![Stmt::Assign {
                targets: vec![result],
                value: call,
            }],
            handler,
            else_: Vec::new(),
            frame: false,
        });
        if let Some(outer) = outer {
            stmts.push(set(load(outer)));
        }
        Expr::block(
            stmts,
            Expr::Load {
                place: result,
                rep: ret,
                check: None,
            },
        )
    }

    /// The global of [`Self::stop_iteration_guard`], which is `True` while
    /// the step of `any` or of `all` runs.
    fn consuming(&self) -> Place {
        let var =
            (self.consuming.get()).unwrap_or_else(|| self.vars.borrow_mut().add_unnamed(Rep::Bool));
        self.consuming.set(Some(var));
        Place::Global(var)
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
                (Consume::Any | Consume::All, _) | (Consume::List, None) => {
                    // The global of `consuming` marks the test of truth,
                    // which runs in the consumer in CPython.
                    let mut put = Vec::new();
                    let value = self.expr(&generator.elt)?;
                    let value = super::read(self.hold(&mut put, value));
                    let truth = self.truth(value, &generator.elt, &*generator.elt)?;
                    let (cond, ret) = match consume {
                        Consume::Any => (truth, true),
                        _ => (Expr::Not(Box::new(truth)), false),
                    };
                    let consuming = self.consuming();
                    let set = |value| Stmt::Assign {
                        targets: vec![consuming],
                        value: Expr::Bool(value),
                    };
                    put.extend([
                        set(true),
                        Stmt::If {
                            cond,
                            then: vec![Stmt::Return(Some(Expr::Bool(ret)))],
                            else_: Vec::new(),
                        },
                        set(false),
                    ]);
                    return Ok(put);
                }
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

    /// What a new value of the function of `generator` holds for each name
    /// that it reads of the code around it. A name of a comprehension
    /// around the generator goes as a copy, since the consumer takes every
    /// value before the name changes.
    fn generator_captures(
        &self,
        generator: &ast::ExprGenerator,
    ) -> Result<(Vec<Captured>, Vec<ScopeCapture>), Error> {
        let free = free_names_of_generator(generator);
        let (outer, others): (Vec<&str>, Vec<&str>) = free
            .into_iter()
            .partition(|name| self.comprehension_var(name).is_some());
        let (mut captured, mut captures) =
            self.closure_captures(generator, generator.range(), others)?;
        for name in outer {
            let (place, rep) = self
                .comprehension_var(name)
                .expect("a name of a comprehension");
            captured.push(Captured::Value(Expr::Load {
                place,
                rep,
                check: None,
            }));
            captures.push(ScopeCapture {
                name: name.to_owned(),
                rep,
                cell: false,
                unbound: false,
            });
        }
        Ok((captured, captures))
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

/// The `lambda`s in the code of the frame of `generator`, which leaves out
/// its first iterable.
fn lambdas_of_generator(generator: &ast::ExprGenerator) -> Vec<&ast::ExprLambda> {
    struct Lambdas<'a>(Vec<&'a ast::ExprLambda>);
    impl<'a> Visitor<'a> for Lambdas<'a> {
        fn visit_expr(&mut self, expr: &'a ast::Expr) {
            if let ast::Expr::Lambda(lambda) = expr {
                self.0.push(lambda);
            }
            walk_expr(self, expr);
        }
    }
    let mut lambdas = Lambdas(Vec::new());
    lambdas.visit_expr(&generator.elt);
    for (i, clause) in generator.generators.iter().enumerate() {
        lambdas.visit_expr(&clause.target);
        if i > 0 {
            lambdas.visit_expr(&clause.iter);
        }
        for test in &clause.ifs {
            lambdas.visit_expr(test);
        }
    }
    lambdas.0
}
