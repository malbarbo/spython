//! The generator expressions. The value of one is an object of `Generator`
//! of the prelude, as the one of a function with `yield`.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;

use super::around::Around;
use super::build::param;
use super::capture::{Captured, CapturedName, Captures, free_names_of_generator, inner_reads};
use super::flow::names_in;
use super::scope::{Locals, Scope};
use super::shapes::{Shape, expr_shape};
use super::{Lowering, Yields, unsupported};
use crate::Error;
use crate::ir::{Expr, Rep};

/// The name of the function of a generator expression.
const GENEXPR: &str = "<genexpr>";

impl Lowering<'_, '_> {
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
                    .rep_of(expr_shape(self.model(), name))
                    .ok_or_else(|| self.unsupported_type(name, "a variable of this type"))?;
                vars.add(id, rep);
                order.push(id.to_owned());
            }
        }
        let mut inner = Captured::default();
        for read in inner_reads(&generator.generators, &[&generator.elt]) {
            vars.put_in_cell(generator, read.name)?;
            inner.cells.insert(read.name.to_owned());
            let names = inner.funcs.entry(read.function).or_default();
            names.push(CapturedName {
                name: read.name.to_owned(),
                unbound: read.unbound,
            });
        }
        Ok((vars, order, Captures::Generator(inner)))
    }

    /// The value of `generator`, an object of `Generator` of the prelude. As
    /// in CPython, the code around it calls `iter` on the first iterable
    /// and then the function that makes the generator.
    pub(super) fn generator_value(&self, generator: &ast::ExprGenerator) -> Result<Expr, Error> {
        if self.in_doctest() {
            return Err(unsupported(
                generator,
                "a generator expression in a doctest",
            ));
        }
        let Some((first, rest)) = generator.generators.split_first() else {
            return Err(unsupported(generator, "this generator expression"));
        };
        if first.is_async {
            return Err(unsupported(first, "an async comprehension"));
        }
        // A call of a function of `NoReturn` gives `None` to the compiler.
        let item = match expr_shape(self.model(), &*generator.elt) {
            Some(Shape::Never) => Some(Rep::None),
            shape => self.value_rep(shape),
        };
        let yields = Yields {
            item: item
                .ok_or_else(|| self.unsupported_type(generator, "a generator of this type"))?,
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
            let it = self.iter_again(&first.iter, param(0, it.rep()), false, site)?;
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
        let ret = Rep::Object(self.class_of_generator(yields));
        let around = Around::of(self.context.unit.get().suite, generator.range());
        let name = around.qualname + GENEXPR;
        let (vars, body) = self.generator_maker(name, (scope, body?), (&params, ret), yields);
        let ty = self.func_type(params.to_vec(), ret);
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
            rep: ret,
            site,
            limit: site,
        })
    }
}
