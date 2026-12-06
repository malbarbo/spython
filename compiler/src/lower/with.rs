//! The `with` statement, which becomes a `try` with a `finally`, as PEP
//! 343 writes it.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;

use super::protocol::BUILTIN_REFUSAL;
use super::{Lowering, read, read_held, unsupported};
use crate::Error;
use crate::ir::{Expr, Rep, Stmt};

impl<'a> Lowering<'a, '_> {
    /// `with`, where each item after the first one goes inside the one
    /// before it, as in CPython.
    pub(super) fn with_(&self, w: &'a ast::StmtWith) -> Result<Vec<Stmt>, Error> {
        if w.is_async {
            return Err(unsupported(w, "async with"));
        }
        self.with_items(&w.items, &w.body)
    }

    /// The `with` of `items` around `body`:
    ///
    /// ```python
    /// manager = EXPR
    /// value = manager.__enter__()
    /// hit = False
    /// try:
    ///     TARGET = value
    ///     BODY
    /// except BaseException as e:
    ///     hit = True
    ///     if not manager.__exit__(type(e), e, traceback()):
    ///         raise
    /// finally:
    ///     if not hit:
    ///         manager.__exit__(None, None, None)
    /// ```
    fn with_items(
        &self,
        items: &'a [ast::WithItem],
        body: &'a [ast::Stmt],
    ) -> Result<Vec<Stmt>, Error> {
        let (item, rest) = items.split_first().expect("a with has an item");
        let node = &item.context_expr;
        let mut stmts = Vec::new();
        let manager = self.expr(node)?;
        let protocol = self.protocol_value(&manager, node);
        if !matches!(manager.rep(), Rep::Object(_)) && protocol.is_none() {
            return Err(unsupported(node, "a with of this value"));
        }
        let manager = self.hold(&mut stmts, manager);
        // The call of a method of the manager, as a value of `ret`, where
        // `then` takes the value of the method.
        let call = |name: &'static str,
                    args: Vec<Expr>,
                    ret: Rep,
                    then: fn(&Self, Expr, &ast::Expr) -> Result<Expr, Error>|
         -> Result<Expr, Error> {
            let params: &'static [usize] = if args.len() == 1 { &[0] } else { &[0, 1, 2, 3] };
            let Some(protocol) = &protocol else {
                return then(
                    self,
                    self.call_special(node, name, args, (params, &[]))?,
                    node,
                );
            };
            let owned = node.clone();
            self.protocol_op(
                node,
                protocol,
                (args, 0, ret),
                BUILTIN_REFUSAL,
                move |this, args| {
                    then(
                        this,
                        this.call_special(&owned, name, args, (params, &[]))?,
                        &owned,
                    )
                },
            )
        };
        let enter = call(
            "__enter__",
            vec![read(manager)],
            Rep::Uniform,
            |_, value, _| Ok(value),
        )?;
        let value = match &item.optional_vars {
            Some(target) => Some((target, read_held(self.hold_value(&mut stmts, enter)))),
            None => {
                stmts.push(Stmt::Expr(enter));
                None
            }
        };
        let hit = self.hidden_var(Rep::Bool);
        stmts.push(Stmt::Assign {
            targets: vec![hit],
            value: Expr::Bool(false),
        });
        let mut inner = match value {
            Some((target, value)) => self.assign_to(target, value)?,
            None => Vec::new(),
        };
        match rest {
            [] => inner.extend(self.body(body)?),
            rest => inner.extend(self.with_items(rest, body)?),
        }
        // The handler tests that the exception is a `BaseException` first.
        let base = self.prelude_class_named("exceptions", "BaseException");
        let raisable = self.raisable();
        let caught = || Expr::Narrow {
            value: Box::new(Expr::Caught(raisable)),
            rep: Rep::Object(base),
        };
        let site = self.site(node.range());
        let class = self.type_of(caught(), node, None, site)?;
        let traceback = self.prelude_class_named("exceptions", "traceback");
        let traceback = self.new_copy(traceback, Vec::new(), site);
        let args = vec![read(manager), class, caught(), traceback];
        // An `__exit__` of `None` never keeps the exception from going on.
        let suppressed = call("__exit__", args, Rep::Bool, |this, exit, node| {
            if exit.rep() == Rep::None {
                return Ok(Expr::block(vec![Stmt::Expr(exit)], Expr::Bool(false)));
            }
            this.truth_of_shape(exit, node, || None)
        })?;
        let handler = vec![
            Stmt::Assign {
                targets: vec![hit],
                value: Expr::Bool(true),
            },
            Stmt::If {
                cond: Expr::Not(Box::new(suppressed)),
                then: vec![Stmt::Reraise],
                else_: Vec::new(),
            },
        ];
        // `except BaseException` leaves out an exception of the limits of
        // spython.
        let handler = vec![Stmt::If {
            cond: self.instance_of_class(base, None),
            then: handler,
            else_: vec![Stmt::Reraise],
        }];
        let nones = vec![read(manager), Expr::None, Expr::None, Expr::None];
        let exit = call("__exit__", nones, Rep::None, |_, exit, _| {
            Ok(Expr::block(vec![Stmt::Expr(exit)], Expr::None))
        })?;
        stmts.push(Stmt::Finally {
            body: vec![Stmt::Try {
                body: inner,
                handler,
                else_: Vec::new(),
                frame: true,
            }],
            cleanup: vec![Stmt::If {
                cond: Expr::Not(Box::new(read((hit, Rep::Bool)))),
                then: vec![Stmt::Expr(exit)],
                else_: Vec::new(),
            }],
        });
        Ok(stmts)
    }
}
