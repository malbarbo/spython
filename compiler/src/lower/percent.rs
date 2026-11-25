//! The `%` of `str`, which the module `percent` of the prelude reads. The
//! compiler picks how the right operand gives its arguments, by its type.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;
use ty_python_semantic::types::lowering::expr_shape;

use super::class::{generated_call, param, try_switch};
use super::{Lowering, unsupported};
use crate::Error;
use crate::ir::{ClassId, Expr, FuncId, Place, Rep, Site, Stmt, VarId};

impl Lowering<'_, '_> {
    /// `template % right` at `node`, for a `template` of `str`. A tuple
    /// gives its items as the arguments, a `dict` gives the values of the
    /// keys, and any other value is the single argument.
    pub(super) fn percent(
        &self,
        node: &impl Ranged,
        template: Expr,
        (right, right_node): (Expr, &ast::Expr),
    ) -> Result<Expr, Error> {
        let site = self.site(node.range());
        let rep = right.rep();
        let shape = expr_shape(self.model(), right_node);
        let (classes, any) = self.reading_classes(|| self.classes_of(rep, || shape.clone()));
        // An object with `__getitem__` takes a key of `str`, which a
        // method of the program does not take.
        if classes.iter().any(|class| {
            self.copy_file(*class).is_none() && self.method(*class, "__getitem__").is_some()
        }) {
            return Err(unsupported(node, "% with an object that has __getitem__"));
        }
        if any {
            let range = node.range();
            return self.late_call(vec![template, right], Rep::Str, site, move |this, _| {
                let own = this.percent_owns(this.classes_of(rep, || shape.clone()));
                this.percent_union_body(&range, rep, &own)
            });
        }
        let own = self.percent_owns(classes);
        match rep {
            Rep::Object(class) => self.percent_object(node, template, right, class, site),
            Rep::ObjectOrNone(_) | Rep::Uniform if !own.is_empty() => {
                let func = self.percent_union(node, rep, own)?;
                Ok(generated_call(func, vec![template, right], Rep::Str, site))
            }
            _ => self.percent_one(node, template, right, site),
        }
    }

    /// The function of `template % right` for a `right` of `rep`, a union
    /// with an object of each class of `own`, which gives the arguments in
    /// a way of its own.
    fn percent_union(
        &self,
        node: &impl Ranged,
        rep: Rep,
        own: Vec<ClassId>,
    ) -> Result<FuncId, Error> {
        // A tuple with a uniform item has a function for each count of
        // classes, as `percent_object` makes it.
        let uniform_item = own
            .iter()
            .any(|class| self.is_tuple(*class) && self.field_reps(*class).contains(&Rep::Uniform));
        let count = if uniform_item {
            self.all_classes().count()
        } else {
            0
        };
        let key = (rep, own, count);
        if let Some(&func) = self.classes.borrow().percent_unions.get(&key) {
            return Ok(func);
        }
        // The call gives the site, so each `%` of the same union shares
        // the function.
        let body = self.percent_union_body(node, rep, &key.1)?;
        let func = self.generated(vec![Rep::Str, rep], Rep::Str, body);
        self.classes.borrow_mut().percent_unions.insert(key, func);
        Ok(func)
    }

    /// The code of [`Self::percent_union`], with the template and `right`
    /// as the parameters. A call of the function gives the site.
    fn percent_union_body(
        &self,
        node: &impl Ranged,
        rep: Rep,
        own: &[ClassId],
    ) -> Result<Vec<Stmt>, Error> {
        let site = Site::NONE;
        Ok(match rep {
            Rep::ObjectOrNone(class) => {
                let object = Expr::Narrow {
                    value: Box::new(param(1, rep)),
                    rep: Rep::Object(class),
                };
                vec![
                    Stmt::If {
                        cond: Expr::IsNone(Box::new(param(1, rep))),
                        then: vec![Stmt::Return(Some(self.percent_one(
                            node,
                            param(0, Rep::Str),
                            Expr::None,
                            site,
                        )?))],
                        else_: Vec::new(),
                    },
                    Stmt::Return(Some(self.percent_object(
                        node,
                        param(0, Rep::Str),
                        object,
                        class,
                        site,
                    )?)),
                ]
            }
            _ => {
                let arms = (own.iter()).map(|&class| (class, class));
                let mut body = vec![try_switch(
                    || param(1, rep),
                    arms,
                    |class, object| {
                        let template = param(0, Rep::Str);
                        let text = self.percent_object(node, template, object, class, site)?;
                        Ok(vec![Stmt::Return(Some(text))])
                    },
                )?];
                let text = self.percent_one(node, param(0, Rep::Str), param(1, rep), site)?;
                body.push(Stmt::Return(Some(text)));
                body
            }
        })
    }

    /// The classes of `classes` that [`Self::percent_own`] accepts.
    fn percent_owns(&self, classes: Vec<ClassId>) -> Vec<ClassId> {
        (classes.into_iter())
            .filter(|class| self.percent_own(*class))
            .collect()
    }

    /// Returns `true` if an object of `class` gives the arguments of `%` in
    /// a way of its own, as a tuple, a `dict` and a `list` do, `false`
    /// otherwise.
    fn percent_own(&self, class: ClassId) -> bool {
        self.is_tuple(class) || self.percent_copy(class).is_some()
    }

    /// The function of the module `percent` that reads the arguments of
    /// `%` from an object of `class`, a copy of a class of the prelude.
    fn percent_copy(&self, class: ClassId) -> Option<&'static str> {
        let rep = Rep::Object(class);
        if self.tuple_copy(rep).is_some() {
            Some("percent_tuple")
        } else if self.list_class(rep).is_some() {
            Some("percent_list")
        } else if self.is_copy(class, "dict", "Dict") {
            Some("percent_dict")
        } else {
            None
        }
    }

    /// `template % object`, for an `object` of `class`.
    fn percent_object(
        &self,
        node: &impl Ranged,
        template: Expr,
        object: Expr,
        class: ClassId,
        site: Site,
    ) -> Result<Expr, Error> {
        if let Some(name) = self.percent_copy(class) {
            return self.module_call_at("percent", node, name, vec![template, object], site);
        }
        if !self.is_tuple(class) {
            return self.percent_one(node, template, object, site);
        }
        // Each item of a tuple of a fixed length goes to the template in
        // its own call, with its own type. The function has the template,
        // the tuple and then the template that it reads, and each `%` of a
        // tuple of the class shares it while the classes stay the same.
        let reps = self.field_reps(class);
        let classes = if reps.contains(&Rep::Uniform) {
            self.all_classes().count()
        } else {
            0
        };
        if let Some(&func) = self.classes.borrow().percents.get(&(class, classes)) {
            return Ok(generated_call(func, vec![template, object], Rep::Str, site));
        }
        let count = Expr::Int(i32::try_from(reps.len()).expect("a tuple of fewer items"));
        let start = self.module_call_at(
            "percent",
            node,
            "start",
            vec![param(0, Rep::Str), count],
            Site::NONE,
        )?;
        let p_rep = start.rep();
        let p = || param(2, p_rep);
        let mut body = vec![Stmt::Assign {
            targets: vec![Place::Local(VarId::new(2))],
            value: start,
        }];
        for (field, rep) in reps.into_iter().enumerate() {
            let item = self.field_at(param(1, Rep::Object(class)), class, field);
            // A type variable of the prelude takes no `None`, and an item of
            // a union may be an object of any class, as the type of the
            // item is `object` to the tuple.
            let step = if rep == Rep::None {
                self.module_call_at("percent", node, "step_none", vec![p()], Site::NONE)?
            } else {
                self.module_call_at("percent", node, "step", vec![p(), item], Site::NONE)?
            };
            body.push(Stmt::Expr(step));
        }
        let text = self.module_call_at("percent", node, "finish", vec![p()], Site::NONE)?;
        body.push(Stmt::Return(Some(text)));
        let func = self.reserve(vec![Rep::Str, Rep::Object(class)], Rep::Str);
        self.classes
            .borrow_mut()
            .percents
            .insert((class, classes), func);
        self.define_with(func, false, &[p_rep], body);
        Ok(generated_call(func, vec![template, object], Rep::Str, site))
    }

    /// `template % x`, for an `x` that is the single argument.
    fn percent_one(
        &self,
        node: &impl Ranged,
        template: Expr,
        x: Expr,
        site: Site,
    ) -> Result<Expr, Error> {
        // A type variable of the prelude takes no `None`. The template runs
        // before the value, as the operands of `%` do, so the function takes
        // `None` as a `bool` that runs it. A hidden variable would not do,
        // since the body of a function of the compiler may be the caller.
        if x.rep() == Rep::None {
            let text = self.module_call_at(
                "percent",
                node,
                "percent_none",
                vec![param(0, Rep::Str)],
                site,
            )?;
            let func = self.generated(
                vec![Rep::Str, Rep::Bool],
                Rep::Str,
                vec![Stmt::Return(Some(text))],
            );
            let none = Expr::after(x, Expr::Bool(false));
            return Ok(generated_call(func, vec![template, none], Rep::Str, site));
        }
        let args = vec![template, x, Expr::Bool(false), Expr::Str(String::new())];
        self.module_call_at("percent", node, "percent_one", args, site)
    }
}
