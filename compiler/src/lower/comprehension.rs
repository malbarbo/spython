//! The comprehensions, which run as a loop in line, as CPython 3.12 makes
//! them (PEP 709). The names of a comprehension are variables of its own,
//! and the traceback has no frame for it.

use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange};

use super::build::generated_call;
use super::capture::inner_reads;
use super::flow::names_in;
use super::scope::{Comprehension, ComprehensionVar, OpenComprehension};
use super::shapes::expr_shape;
use super::{Lowering, unsupported};
use crate::Error;
use crate::ir::{CellStart, ClassId, Expr, Place, Rep, Stmt};

impl<'a> Lowering<'a, '_> {
    /// `[elt for ...]`, a new list with the value of `elt` for each turn of
    /// the loops.
    pub(super) fn list_comp(
        &self,
        expr: &ast::Expr,
        comp: &ast::ExprListComp,
    ) -> Result<Expr, Error> {
        let rep = self.rep_of(expr_shape(self.model(), expr));
        let Some(list) = rep.and_then(|rep| self.list_or_none(rep)) else {
            return Err(self.unsupported_type(expr, "a list of this type"));
        };
        let rep = Rep::Object(list);
        let item = self.list_item_of(rep).expect("a list");
        let append = self.method_func(list, "append").expect("List has append");
        let site = self.site(expr.range());
        let result = self.hidden_var(rep);
        let read = || Expr::Load {
            place: result,
            rep,
            check: None,
        };
        let mut stmts = vec![Stmt::Assign {
            targets: vec![result],
            value: self.list_of_items(list, &[], site)?,
        }];
        stmts.extend(self.comprehension(&comp.generators, &[&comp.elt], &mut || {
            let value = self.literal_item(&comp.elt, item)?;
            let append = generated_call(append, vec![read(), value], Rep::None, site);
            Ok(vec![Stmt::Expr(append)])
        })?);
        Ok(Expr::Block {
            stmts,
            value: Box::new(read()),
        })
    }

    /// `{elt for ...}`, a new `set` that the method `add` of the copy of
    /// the class `Set` of the prelude fills, one value at a time, as
    /// `SET_ADD` does. The traceback marks `elt` for an error of `add`.
    pub(super) fn set_comp(
        &self,
        expr: &ast::Expr,
        comp: &ast::ExprSetComp,
    ) -> Result<Expr, Error> {
        let class = self
            .prelude_class_of_node(expr)
            .ok_or_else(|| self.unsupported_type(expr, "a set of this type"))?;
        let add = self.method_func(class, "add").expect("Set has add");
        let params = self.funcs.borrow().get(add).params.clone();
        let [_, item] = params[..] else {
            unreachable!("add takes a key");
        };
        let site = self.site(comp.elt.range());
        let loops = (&comp.generators[..], &[&*comp.elt][..]);
        self.filled(expr, class, loops, &mut |object| {
            let value = self.literal_item(&comp.elt, item)?;
            Ok(generated_call(add, vec![object, value], Rep::None, site))
        })
    }

    /// `{key: value for ...}`, a new `dict` that the method `__setitem__`
    /// of the copy of the class `Dict` of the prelude fills, as `MAP_ADD`
    /// does. The key runs before the value, and the traceback marks both
    /// for an error of `__setitem__`.
    pub(super) fn dict_comp(
        &self,
        expr: &ast::Expr,
        comp: &ast::ExprDictComp,
    ) -> Result<Expr, Error> {
        let Some(key) = comp.key.as_deref() else {
            return Err(unsupported(&*comp.value, "a starred item"));
        };
        let class = self
            .prelude_class_of_node(expr)
            .ok_or_else(|| self.unsupported_type(expr, "a dict of this type"))?;
        let (set, key_rep, value_rep) = self.dict_setitem(class);
        let site = self.site(TextRange::new(key.start(), comp.value.end()));
        let loops = (&comp.generators[..], &[key, &*comp.value][..]);
        self.filled(expr, class, loops, &mut |object| {
            let key = self.literal_item(key, key_rep)?;
            let value = self.literal_item(&comp.value, value_rep)?;
            Ok(generated_call(
                set,
                vec![object, key, value],
                Rep::None,
                site,
            ))
        })
    }

    /// A new object of `class`, a copy of a class of the prelude, with
    /// the call that `put` gives for the object and for `values` in each turn
    /// of the loops of `generators`.
    fn filled(
        &self,
        expr: &ast::Expr,
        class: ClassId,
        (generators, values): (&[ast::Comprehension], &[&ast::Expr]),
        put: &mut dyn FnMut(Expr) -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        let rep = Rep::Object(class);
        let result = self.hidden_var(rep);
        let read = || Expr::Load {
            place: result,
            rep,
            check: None,
        };
        let mut stmts = vec![Stmt::Assign {
            targets: vec![result],
            value: self.new_copy(class, Vec::new(), self.site(expr.range())),
        }];
        stmts.extend(self.comprehension(generators, values, &mut || {
            Ok(vec![Stmt::Expr(put(read())?)])
        })?);
        Ok(Expr::Block {
            stmts,
            value: Box::new(read()),
        })
    }

    /// The loops of `generators`, one inside the other, with the code that
    /// `body` gives for `values` inside the last one. The first iterable
    /// runs before the comprehension binds any name, and the tests of a
    /// loop run before the loop inside it.
    pub(super) fn comprehension(
        &self,
        generators: &[ast::Comprehension],
        values: &[&ast::Expr],
        body: &mut dyn FnMut() -> Result<Vec<Stmt>, Error>,
    ) -> Result<Vec<Stmt>, Error> {
        let cells = self.comprehension_cells(generators, values)?;
        let mut stmts: Vec<Stmt> = (cells.iter()).map(|var| Stmt::NewCell(var.place)).collect();
        self.with_comprehension(|comp| {
            let outer = comp.vars.len();
            comp.open.push(OpenComprehension {
                started: false,
                outer,
                cells,
            });
        });
        let loops = self.clauses(generators, body);
        self.with_comprehension(|comp| {
            let open = comp.open.pop().expect("the comprehension");
            comp.vars.truncate(open.outer);
        });
        stmts.extend(loops?);
        Ok(stmts)
    }

    /// The variables that live in a cell among the ones of the
    /// comprehension with the loops of `generators` and the values
    /// `values`.
    fn comprehension_cells(
        &self,
        generators: &[ast::Comprehension],
        values: &[&ast::Expr],
    ) -> Result<Vec<ComprehensionVar>, Error> {
        let reads = inner_reads(generators, values);
        let mut cells: Vec<ComprehensionVar> = Vec::new();
        for target in generators
            .iter()
            .flat_map(|clause| names_in(&clause.target))
        {
            let name = target.id.as_str();
            if !reads.iter().any(|read| read.name == name) {
                continue;
            }
            let rep = self
                .rep_of(expr_shape(self.model(), target))
                .ok_or_else(|| self.unsupported_type(target, "a variable of this type"))?;
            if rep == Rep::None {
                return Err(unsupported(target, "a capture of a variable of None"));
            }
            match cells.iter().find(|var| var.name == name) {
                Some(var) if var.rep == rep => {}
                Some(_) => {
                    return Err(unsupported(target, "a variable with values of two types"));
                }
                None => cells.push(ComprehensionVar {
                    name: name.to_owned(),
                    place: self.hidden_cell(rep),
                    rep,
                    cell: true,
                    bound: false,
                }),
            }
        }
        Ok(cells)
    }

    /// A new hidden variable of `rep` that lives in a cell.
    fn hidden_cell(&self, rep: Rep) -> Place {
        let place = self.hidden_var(rep);
        let cell = Some(CellStart::Stmt);
        match (place, self.context.scope.borrow_mut().as_mut()) {
            (Place::Local(var), Some(scope)) => scope.vars.get_mut(var).cell = cell,
            (Place::Global(var), _) => self.vars.borrow_mut().get_mut(var).cell = cell,
            (Place::Local(_), None) => unreachable!("a local outside a function"),
        }
        place
    }

    /// The loops of `generators` with the code that `body` gives inside the
    /// last one.
    pub(super) fn clauses(
        &self,
        generators: &[ast::Comprehension],
        body: &mut dyn FnMut() -> Result<Vec<Stmt>, Error>,
    ) -> Result<Vec<Stmt>, Error> {
        let Some((first, rest)) = generators.split_first() else {
            return body();
        };
        if first.is_async {
            return Err(unsupported(first, "an async comprehension"));
        }
        self.for_loop(
            &first.target,
            (&first.iter, true),
            &mut || self.clause_body(first, rest, body),
            &[],
        )
    }

    /// The code inside the loop of `clause`, which has the loops of `rest`
    /// inside it, after its tests.
    pub(super) fn clause_body(
        &self,
        clause: &ast::Comprehension,
        rest: &[ast::Comprehension],
        body: &mut dyn FnMut() -> Result<Vec<Stmt>, Error>,
    ) -> Result<Vec<Stmt>, Error> {
        self.with_comprehension(|comp| {
            if let Some(open) = comp.open.last_mut() {
                open.started = true;
            }
        });
        let tests = (clause.ifs.iter())
            .map(|test| self.truth_of(test))
            .collect::<Result<Vec<_>, _>>()?;
        let inner = self.clauses(rest, body)?;
        Ok(tests.into_iter().rev().fold(inner, |inner, cond| {
            vec![Stmt::If {
                cond,
                then: inner,
                else_: Vec::new(),
            }]
        }))
    }

    /// `f` of the comprehensions around the code of the function, or of the
    /// module.
    pub(super) fn with_comprehension<R>(&self, f: impl FnOnce(&mut Comprehension) -> R) -> R {
        match self.context.scope.borrow_mut().as_mut() {
            Some(scope) => f(&mut scope.comprehension),
            None => f(&mut self.context.comprehension.borrow_mut()),
        }
    }

    /// The variable and the rep of `name` when a comprehension around the
    /// code binds it, the innermost one.
    pub(super) fn comprehension_var(&self, name: &str) -> Option<(Place, Rep)> {
        self.with_comprehension(|comp| {
            (comp.vars.iter().rev())
                .find(|var| var.bound && var.name == name)
                .map(|var| (var.place, var.rep))
        })
    }

    /// The variable that a function inside a comprehension around the code
    /// reads by `name`. The comprehension may bind it after the function
    /// gets its value.
    pub(super) fn comprehension_capture(&self, name: &str) -> Option<ComprehensionVar> {
        self.with_comprehension(|comp| {
            (comp.vars.iter().rev())
                .find(|var| var.name == name)
                .cloned()
        })
    }

    /// The variable that `name`, the target of a loop of a comprehension
    /// with values of `rep`, binds, with its rep, and `None` outside a
    /// comprehension.
    pub(super) fn comprehension_target(&self, name: &str, rep: Rep) -> Option<(Place, Rep)> {
        let cell = self.with_comprehension(|comp| {
            let open = comp.open.last_mut()?;
            comp.vars.append(&mut open.cells);
            let mut vars = comp.vars.iter_mut().skip(open.outer);
            let cell = vars.find(|var| var.cell && var.name == name);
            Some(cell.map(|var| {
                var.bound = true;
                (var.place, var.rep)
            }))
        })?;
        Some(cell.unwrap_or_else(|| {
            let place = self.hidden_var(rep);
            let var = ComprehensionVar {
                name: name.to_owned(),
                place,
                rep,
                cell: false,
                bound: true,
            };
            self.with_comprehension(|comp| comp.vars.push(var));
            (place, rep)
        }))
    }
}
