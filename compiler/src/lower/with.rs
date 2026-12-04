//! The `with` statement, which becomes a `try` with a `finally`, as PEP
//! 343 writes it.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;

use super::expr::truth;
use super::{Lowering, read, unsupported};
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
        if !matches!(manager.rep(), Rep::Object(_)) {
            return Err(unsupported(node, "a with of this value"));
        }
        let manager = self.hold(&mut stmts, manager);
        let enter = self.call_special(node, "__enter__", vec![read(manager)], (&[0], &[]))?;
        // A value of `None` has no rep for a hidden variable, so the target
        // takes `None` itself.
        let value = match &item.optional_vars {
            Some(target) if enter.rep() != Rep::None => {
                Some((target, read(self.hold(&mut stmts, enter))))
            }
            target => {
                stmts.push(Stmt::Expr(enter));
                target.as_ref().map(|target| (target, Expr::None))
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
        let exit = self.call_special(node, "__exit__", args, (&[0, 1, 2, 3], &[]))?;
        let mut handler = vec![Stmt::Assign {
            targets: vec![hit],
            value: Expr::Bool(true),
        }];
        // An `__exit__` of `None` never keeps the exception from going on.
        if exit.rep() == Rep::None {
            handler.extend([Stmt::Expr(exit), Stmt::Reraise]);
        } else {
            let suppressed = match self.special_truth(node, exit, || None)? {
                Ok(truth) => truth,
                Err(exit) => truth(exit),
            };
            handler.push(Stmt::If {
                cond: Expr::Not(Box::new(suppressed)),
                then: vec![Stmt::Reraise],
                else_: Vec::new(),
            });
        }
        // `except BaseException` leaves out an exception of the limits of
        // spython.
        let handler = vec![Stmt::If {
            cond: self.instance_of_class(base, None),
            then: handler,
            else_: vec![Stmt::Reraise],
        }];
        let nones = vec![read(manager), Expr::None, Expr::None, Expr::None];
        let exit = self.call_special(node, "__exit__", nones, (&[0, 1, 2, 3], &[]))?;
        stmts.push(Stmt::Finally {
            body: vec![Stmt::Try {
                body: inner,
                handler,
                else_: Vec::new(),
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
