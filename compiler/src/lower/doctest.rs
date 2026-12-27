//! The doctests of a file. The checker gives the examples of each docstring
//! as the body of a function, and the lowering runs each example on its
//! own, as the runner of spython does.

use std::collections::HashMap;

use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextSize};

use super::Lowering;
use super::build::load_global;
use super::class::MethodKind;
use super::flow::Bindings;
use super::resolve::Named;
use crate::cpython::traceback;
use crate::ir::{ArithOp, CmpOp, Expr, Place, Rep, Site, Stmt, VarId};
use crate::{Docstring, Error, Example};

/// What a program that tests its file runs.
#[derive(Clone, Copy)]
pub(crate) struct TestInput<'a> {
    /// The docstrings of the file.
    pub docstrings: &'a [Docstring],
    /// The variables of the module that hold a copy of a name of the
    /// module for the examples.
    pub copies: &'a [String],
    /// Whether the report has the examples that pass too.
    pub verbose: bool,
}

/// What the lowering keeps for a program that tests its file.
pub(super) struct Tests<'a> {
    pub input: TestInput<'a>,
    /// The variable of the module that counts the examples that run.
    pub total: VarId,
    /// The variable of the module that counts the examples that fail.
    pub failed: VarId,
    /// The variable of the module that counts the examples that raise an
    /// exception that they do not expect.
    pub errors: VarId,
    /// The variable of the module that holds the outcome of the last
    /// example, as `example` of the prelude gives it.
    pub outcome: VarId,
}

/// The docstring of the function that the lowering is in.
pub(super) struct DoctestScope {
    /// The name of what the docstring belongs to.
    pub owner: String,
    /// The index of the example that the lowering is in and the line where
    /// its code starts, and `None` outside every example.
    pub example: Option<(usize, usize)>,
}

impl<'a> Lowering<'a, '_> {
    /// Returns `true` if the lowering is in the code of the examples of a
    /// docstring, `false` otherwise.
    pub(super) fn in_doctest(&self) -> bool {
        self.context
            .scope
            .borrow()
            .as_ref()
            .is_some_and(|scope| scope.doctest.is_some())
    }

    /// The body of the function of `docstring`, where each example runs on
    /// its own and reports its outcome.
    pub(super) fn doctest_body(
        &self,
        def: &'a ast::StmtFunctionDef,
        docstring: &Docstring,
    ) -> Result<Vec<Stmt>, Error> {
        let lines = &self.context.unit.get().lines;
        let line_of = |stmt: &ast::Stmt| traceback::line(lines, stmt.range());
        let mut stmts = def.body.iter().peekable();
        let mut lowered = Vec::new();
        for (index, example) in docstring.examples.iter().enumerate() {
            // The copies of the names of the module come before the first
            // example.
            while let Some(stmt) = stmts.next_if(|stmt| line_of(stmt) < example.line) {
                lowered.extend(self.body(std::slice::from_ref(stmt))?);
            }
            let end = docstring
                .examples
                .get(index + 1)
                .map_or(usize::MAX, |next| next.line);
            self.set_example(Some((index, example.line)));
            let mut body = Vec::new();
            while let Some(stmt) = stmts.next_if(|stmt| line_of(stmt) < end) {
                body.extend(self.body(std::slice::from_ref(stmt))?);
            }
            self.set_example(None);
            lowered.push(Stmt::Example(body));
            lowered.extend(self.report(example)?);
        }
        Ok(lowered)
    }

    fn set_example(&self, example: Option<(usize, usize)>) {
        if let Some(doctest) = self
            .context
            .scope
            .borrow_mut()
            .as_mut()
            .and_then(|scope| scope.doctest.as_mut())
        {
            doctest.example = example;
        }
    }

    /// The report of `example`, which has just run, and the count of its
    /// outcome.
    fn report(&self, example: &Example) -> Result<Vec<Stmt>, Error> {
        let tests = self.tests.as_ref().expect("a program that tests its file");
        let (failed, errors, outcome) = (tests.failed, tests.errors, tests.outcome);
        let shown = |text: &str| Expr::Str(text.replace('\n', "\n      "));
        let args = vec![
            shown(example.source.trim_end_matches('\n')),
            shown(example.want.strip_suffix('\n').unwrap_or(&example.want)),
            Expr::Str(example.want.clone()),
            Expr::Str(example.exc_msg.clone().unwrap_or_default()),
            Expr::Bool(example.exc_msg.is_some()),
            Expr::Bool(tests.input.verbose),
        ];
        let site = self.hidden_site();
        let report = self.prelude_call_exact_at(("doctest", "example"), args, site)?;
        // 1 is the outcome of an example that fails, and 2 of one that
        // raises.
        let count = |counter, counted| {
            let counts = Expr::Compare(
                Box::new(load_global(outcome, Rep::Int)),
                vec![(CmpOp::Eq, Expr::Int(counted))],
            );
            add_to(counter, Expr::BoolAsInt(Box::new(counts)), site)
        };
        Ok(vec![
            Stmt::Assign {
                targets: vec![Place::Global(outcome)],
                value: report,
            },
            count(failed, 1),
            count(errors, 2),
        ])
    }

    /// The code that runs the doctests after the body of the file. The
    /// docstring of the module comes first, and the others in the order of
    /// their names, as in the runner.
    pub(super) fn tests_driver(&self) -> Result<Vec<Stmt>, Error> {
        let tests = self.tests.as_ref().expect("a program that tests its file");
        if tests.input.docstrings.is_empty() {
            return Ok(Vec::new());
        }
        let site = self.hidden_site();
        let call = |name: &str, args| {
            self.prelude_call_exact_at(("doctest", name), args, site)
                .map(Stmt::Expr)
        };
        let zero = |var| Stmt::Assign {
            targets: vec![Place::Global(var)],
            value: Expr::Int(0),
        };
        let mut stmts = vec![
            zero(tests.total),
            zero(tests.failed),
            zero(tests.errors),
            call("start", Vec::new())?,
        ];
        let mut docstrings: Vec<&Docstring> = tests.input.docstrings.iter().collect();
        docstrings.sort_by_key(|docstring| (docstring.owner != "<module>", &docstring.owner));
        let documented = self.documented();
        for docstring in docstrings {
            let func = *self
                .namespace()
                .borrow()
                .funcs
                .get(&docstring.function)
                .expect("the function of a docstring");
            let count = i32::try_from(docstring.examples.len()).expect("fewer than 2^31 examples");
            let run = vec![
                add_to(tests.total, Expr::Int(count), site),
                call("group", vec![Expr::Str(docstring.owner.clone())])?,
                Stmt::Expr(Expr::Call {
                    func,
                    args: Vec::new(),
                    order: None,
                    rep: Rep::None,
                    site,
                    check: None,
                }),
            ];
            stmts.extend(match docstring.definition {
                None => run,
                Some(definition) => match documented.get(&definition) {
                    Some(statement) => self.when_defined(&docstring.owner, *statement, run),
                    None => Vec::new(),
                },
            });
        }
        let args = [tests.total, tests.failed, tests.errors];
        let args = args
            .into_iter()
            .map(|var| load_global(var, Rep::Int))
            .collect();
        let failures = self.prelude_call_exact_at(("doctest", "summary"), args, site)?;
        stmts.push(Stmt::Exit(failures));
        Ok(stmts)
    }

    /// Where each `def` and each `class` with a value in which CPython finds
    /// its docstring starts, with the start of the statement of the module
    /// that has it. An overload, the setter of a `property` and the code
    /// under a constant test that is false have none.
    fn documented(&self) -> HashMap<TextSize, TextSize> {
        let bindings = Bindings::of(self.context.unit.get().suite);
        let mut starts: HashMap<_, _> = (self.implementations(&bindings.defs).iter())
            .map(|def| (def.start(), def.start()))
            .collect();
        for class in &bindings.classes {
            starts.insert(class.start(), class.start());
            let defs: Vec<_> = (class.body.iter())
                .filter_map(ast::Stmt::as_function_def_stmt)
                .collect();
            let methods = (self.implementations(&defs).into_iter()).filter(|def| {
                !(def.decorator_list.iter()).any(|decorator| {
                    self.decorator_kind(def, &decorator.expression) == Some(MethodKind::Setter)
                })
            });
            starts.extend(methods.map(|def| (def.start(), class.start())));
        }
        starts
    }

    /// `run`, which runs the examples of a docstring of `owner` at the end
    /// of the module, when the name of `statement`, a `def` or a `class` of
    /// [`Lowering::documented`], has the value that the statement gave it.
    /// CPython finds a docstring in that value, so a definition that did not
    /// run, or whose name a later one took, has none.
    fn when_defined(&self, owner: &str, statement: TextSize, run: Vec<Stmt>) -> Vec<Stmt> {
        let names = self.namespace().borrow();
        let name = owner.split('.').next().unwrap_or_default();
        let when = |cond, then| {
            vec![Stmt::If {
                cond,
                then,
                else_: Vec::new(),
            }]
        };
        if let Some(class) = names.classes.get(name).and_then(|classes| classes.last()) {
            let last = self.classes.borrow().get(*class).statement();
            // Each `class` runs, since none is under a condition.
            return match last.map(Ranged::start) == Some(statement) {
                true => run,
                false => Vec::new(),
            };
        }
        let named = names.named(name).expect("a def or a type of the module");
        let then = match &named {
            Named::Func(_) => run,
            Named::Redefined(current, defs) => {
                let funcs = self.funcs.borrow();
                let place = (defs.iter())
                    .position(|func| funcs.get(*func).def.map(Ranged::start) == Some(statement))
                    .and_then(|place| i32::try_from(place).ok())
                    .expect("the def of the docstring");
                let is_current = Expr::Compare(
                    Box::new(load_global(*current, Rep::Int)),
                    vec![(CmpOp::Eq, Expr::Int(place))],
                );
                when(is_current, run)
            }
            // A `Protocol` or a `TypedDict`, whose `class` runs too, and no
            // other statement gives the name a value.
            Named::Type { .. } | Named::Class(_) | Named::Classes => return run,
        };
        match named.binding() {
            Some(binding) => when(Expr::HasBinding(binding), then),
            None => then,
        }
    }

    /// A new site whose frame a traceback does not show, for the code that
    /// the lowering adds to run the doctests.
    pub(super) fn hidden_site(&self) -> Site {
        self.add_site(String::new(), 0, String::new())
    }
}

/// The code that adds `amount` to the variable `counter` of the module.
fn add_to(counter: VarId, amount: Expr, site: Site) -> Stmt {
    Stmt::Assign {
        targets: vec![Place::Global(counter)],
        value: Expr::Arith {
            op: ArithOp::Add,
            left: Box::new(load_global(counter, Rep::Int)),
            right: Box::new(amount),
            site,
        },
    }
}
