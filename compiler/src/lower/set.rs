//! The items of an iterable that go in a `set`, as in `setobject.c` of
//! CPython 3.13.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;

use super::Lowering;
use crate::Error;
use crate::ir::{ClassId, Expr, Site};

impl Lowering<'_, '_> {
    /// The call that puts the items of `value`, the value of `arg`, in
    /// `target`, a `set` of `class`, as `set_update_internal` does. A `set`
    /// or a `frozenset` gives its slots and a `dict` gives its keys with
    /// the hashes that each one keeps, and another iterable gives each item
    /// to `hash` as it comes.
    pub(super) fn set_update_from(
        &self,
        class: ClassId,
        target: Expr,
        (arg, value): (&ast::Expr, Expr),
        site: Site,
    ) -> Result<Expr, Error> {
        let items = self.iterator_item(target.rep());
        let method = |name| self.method_func(class, name).expect("a method of Set");
        match value.rep().class() {
            Some(other) if other == class => {
                Ok(self.call_own(method("merge"), target, vec![value], site))
            }
            Some(other)
                if self.is_copy(other, "set", "FrozenSet")
                    && self.iterator_item(value.rep()) == items =>
            {
                Ok(self.call_own(method("merge_frozen"), target, vec![value], site))
            }
            Some(other)
                if self.is_copy(other, "dict", "Dict")
                    && self.iterator_item(value.rep()) == items =>
            {
                self.module_call_at("dict", arg, "keys_into", vec![target, value], site)
            }
            _ => {
                let it = self.iter_from(arg, value, self.site(arg.range()))?;
                Ok(self.call_own(method("from_iter"), target, vec![it], site))
            }
        }
    }
}
