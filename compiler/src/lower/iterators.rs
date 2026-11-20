//! The iterators of the prelude, whose classes extend `Iter[T]` of the
//! module `iterators`. A `for` over an iterator calls its method `next`,
//! which gives `True` and the next item, or `False` past the last one.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;

use super::class::{generated_call, widen};
use super::{Lowering, TypeArg, read, unsupported};
use crate::Error;
use crate::ir::{ClassId, Expr, Site, Stmt};

impl<'a> Lowering<'a, '_> {
    /// Returns `true` if `class` is a copy of `Iter` of the prelude or
    /// descends from one, `false` otherwise.
    pub(super) fn is_iterator(&self, class: ClassId) -> bool {
        let chain: Vec<ClassId> = self.classes.borrow().chain(class).collect();
        chain
            .into_iter()
            .any(|class| self.is_copy(class, "iterators", "Iter"))
    }

    /// The copy of the class `name` of the module `module` of the prelude
    /// for `args`.
    fn iterator_class(&self, module: &str, name: &str, args: Vec<TypeArg>) -> ClassId {
        let unit = self.prelude_unit(module).expect("a module of the prelude");
        self.prelude_class_of(unit, name, args)
            .expect("an iterator of the prelude")
    }

    /// A new iterator over the value of `node`, which runs.
    pub(super) fn iter_of(&self, node: &ast::Expr) -> Result<Expr, Error> {
        let Some((value, part)) = self.dict_loop(node) else {
            return Err(unsupported(node, "an iterable of this type"));
        };
        let value = self.iterable(value)?;
        let Some(class) = value.rep().class() else {
            return Err(unsupported(node, "an iterable of this type"));
        };
        let args = self.copy_args(class).expect("a copy of Dict or of Set");
        let (module, name) = match part {
            None => ("set", "SetIter"),
            Some("keys") => ("dict", "DictKeyIter"),
            Some("values") => ("dict", "DictValueIter"),
            Some(_) => ("dict", "DictItemIter"),
        };
        let class = self.iterator_class(module, name, args);
        Ok(self.new_copy(class, vec![value], self.site(node.range())))
    }

    /// The call of the method `next` of `it`, an iterator, which finds the
    /// method of the exact class of the iterator when a class of the
    /// prelude extends the class of `it`.
    fn next_call(&self, it: Expr, site: Site) -> Expr {
        let class = it.rep().class().expect("an iterator");
        let method = self.method(class, "next").expect("an iterator with next");
        let func = if self.is_extended(class) {
            self.method_slot(class, method)
        } else {
            method.func()
        };
        let rep = self.funcs.borrow().get(func).ret;
        generated_call(func, vec![widen(it, self.self_rep(func))], rep, site)
    }

    /// `for target in ...` over `it`, an iterator, with the code that
    /// `body` gives and the `else` of `else_`. A hidden variable holds what
    /// `next` gives, and the body reads its fields.
    pub(super) fn for_iter(
        &self,
        target: &ast::Expr,
        it: Expr,
        site: Site,
        body: &mut dyn FnMut() -> Result<Vec<Stmt>, Error>,
        else_: &'a [ast::Stmt],
    ) -> Result<Vec<Stmt>, Error> {
        let mut stmts = Vec::new();
        let it = self.hold(&mut stmts, it);
        let mut next_stmts = Vec::new();
        let step = self.hold(&mut next_stmts, self.next_call(read(it), site));
        let field = |i: usize| {
            let object = read(step);
            let class = object.rep().class().expect("a tuple");
            self.field_at(object, class, i)
        };
        let mut lowered = self.assign_to(target, field(1))?;
        lowered.extend(body()?);
        stmts.push(Stmt::While {
            cond: Expr::Block {
                stmts: next_stmts,
                value: Box::new(field(0)),
            },
            body: lowered,
            else_: self.body(else_)?,
        });
        Ok(stmts)
    }
}
