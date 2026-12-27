//! The `%` of `str`, which the module `percent` of the prelude reads. The
//! compiler picks how the right operand gives its arguments, by its type.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;

use super::build::{generated_call, param, read, try_switch};
use super::class::Method;
use super::prelude_class::PreludeClass;
use super::shapes::expr_shape;
use super::{Lowering, unsupported};
use crate::Error;
use crate::ir::{ClassId, Expr, FieldId, FuncId, Place, Rep, Site, Stmt, VarId};

impl<'a> Lowering<'a, '_> {
    /// `template % right` at `node`, for a `template` of `str`. A tuple
    /// gives its items as the arguments, a `dict` gives the values of the
    /// keys, and any other value is the single argument.
    pub(super) fn percent(
        &self,
        node: &impl Ranged,
        template: Expr,
        (right, right_node): (Expr, &ast::Expr),
    ) -> Result<Expr, Error> {
        // A tuple gives its items to the template, and the template takes
        // no other part of it.
        let right = self.items_only(right);
        let site = self.site(node.range());
        let rep = right.rep();
        let shape = expr_shape(self.model(), right_node);
        let (classes, any) = self.reading_classes(|| self.classes_of(rep, || shape.clone()));
        if any {
            let range = node.range();
            return self.late_call(
                node,
                (vec![template, right], Rep::Str, site),
                (self.percent_owns(classes), any),
                move |this| this.percent_owns(this.classes_of(rep, || shape.clone())),
                move |this, own| this.percent_union_body(&range, rep, &own),
            );
        }
        let own = self.percent_owns(classes);
        match rep {
            Rep::Object(class) => self.percent_of_class(node, template, (right, class), own, site),
            Rep::ObjectOrNone(_) | Rep::Uniform if !own.is_empty() => {
                let func = self.percent_union(node, rep, own)?;
                Ok(generated_call(func, vec![template, right], Rep::Str, site))
            }
            _ => self.percent_one(node, template, right, site),
        }
    }

    /// `template % object`, for an `object` of `class`, a class of the
    /// program with `__getitem__`, which `%(key)` calls with the key, as in
    /// CPython. A `__getitem__` whose key is not a `str`, which CPython
    /// would call with one, is unsupported.
    fn percent_keyed(
        &self,
        node: &impl Ranged,
        (template, object): (Expr, Expr),
        (class, method): (ClassId, Method<'a>),
        site: Site,
    ) -> Result<Expr, Error> {
        let takes_str = {
            let funcs = self.funcs.borrow();
            funcs.get(method.func()).params.get(1..) == Some(&[Rep::Str][..])
        };
        if !takes_str {
            return Err(unsupported(node, "% with an object that has __getitem__"));
        }
        // The template runs before the object, as the operands of `%` do,
        // and the object goes to the call twice. Two reads of locals, as
        // the parameters of the function of a union, are read in place.
        let mut stmts = Vec::new();
        let (template, object, again) = match (local_read(&template), local_read(&object)) {
            (Some(_), Some(again)) => (template, object, again),
            _ => {
                let template = read(self.hold(&mut stmts, template));
                let object = self.hold(&mut stmts, object);
                (template, read(object), read(object))
            }
        };
        let get = self.bind_method(again, class, method);
        let text = self.module_call_at(
            "percent",
            node,
            "percent_keyed",
            vec![template, object, get],
            site,
        )?;
        Ok(Expr::block(stmts, text))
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
        let key = (rep, own);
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

    /// `template % object`, for an `object` of `class`, where `own` are the
    /// classes that it may be of and that [`Self::percent_own`] accepts. A
    /// way of its own that only a subclass has needs the class of the
    /// object.
    fn percent_of_class(
        &self,
        node: &impl Ranged,
        template: Expr,
        (object, class): (Expr, ClassId),
        own: Vec<ClassId>,
        site: Site,
    ) -> Result<Expr, Error> {
        if own.is_empty() || own.contains(&class) {
            return self.percent_object(node, template, object, class, site);
        }
        let func = self.percent_union(node, Rep::Object(class), own)?;
        Ok(generated_call(func, vec![template, object], Rep::Str, site))
    }

    /// The code of [`Self::percent_union`], with the template and `right`
    /// as the parameters. A call of the function gives the site.
    fn percent_union_body(
        &self,
        node: &impl Ranged,
        rep: Rep,
        own: &[ClassId],
    ) -> Result<Vec<Stmt>, Error> {
        let site = Site::Caller;
        Ok(match rep {
            Rep::ObjectOrNone(class) => {
                let object = Expr::Narrow {
                    value: Box::new(param(1, rep)),
                    rep: Rep::Object(class),
                };
                let none = Stmt::If {
                    cond: Expr::IsNone(Box::new(param(1, rep))),
                    then: vec![Stmt::Return(Some(self.percent_one(
                        node,
                        param(0, Rep::Str),
                        Expr::None,
                        site,
                    )?))],
                    else_: Vec::new(),
                };
                let (template, object) = (param(0, Rep::Str), (object, class));
                let text = self.percent_of_class(node, template, object, own.to_vec(), site)?;
                vec![none, Stmt::Return(Some(text))]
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
    /// a way of its own, as a tuple, a `dict`, a `list` and a `range` do,
    /// `false` otherwise.
    fn percent_own(&self, class: ClassId) -> bool {
        self.is_fixed_tuple(class)
            || self.percent_copy(class).is_some()
            || self.program_method(class, "__getitem__").is_some()
    }

    /// The function of the module `percent` that reads the arguments of
    /// `%` from an object of `class`, a copy of a class of the prelude.
    fn percent_copy(&self, class: ClassId) -> Option<&'static str> {
        let rep = Rep::Object(class);
        if self.any_tuple_or_none(rep).is_some() {
            Some("percent_tuple")
        } else if self.list_or_none(rep).is_some() {
            Some("percent_list")
        } else if self.is_prelude_class(class, PreludeClass::Dict) {
            Some("percent_dict")
        } else if self.is_prelude_class(class, PreludeClass::Range) {
            Some("percent_range")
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
        if let Some(method) = self.program_method(class, "__getitem__") {
            return self.percent_keyed(node, (template, object), (class, method), site);
        }
        if !self.is_fixed_tuple(class) {
            return self.percent_one(node, template, object, site);
        }
        // Each item of a tuple of a fixed length goes to the template in
        // its own call, with its own type. The function has the template,
        // the tuple and then the template that it reads, and each `%` of a
        // tuple of the class shares it.
        let reps = self.field_reps(class);
        if let Some(&func) = self.classes.borrow().percents.get(&class) {
            return Ok(generated_call(func, vec![template, object], Rep::Str, site));
        }
        let count = Expr::Int(i32::try_from(reps.len()).expect("a tuple of fewer items"));
        let start = self.module_call_at(
            "percent",
            node,
            "start",
            vec![param(0, Rep::Str), count],
            Site::Caller,
        )?;
        let p_rep = start.rep();
        let p = || param(2, p_rep);
        let mut body = vec![Stmt::Assign {
            targets: vec![Place::Local(VarId::new(2))],
            value: start,
        }];
        for (field, rep) in reps.into_iter().enumerate() {
            let item = self.field_at(param(1, Rep::Object(class)), class, FieldId::new(field));
            // A type variable of the prelude takes no `None`, and an item of
            // a union may be an object of any class, as the type of the
            // item is `object` to the tuple.
            let step = if rep == Rep::None {
                self.module_call_at("percent", node, "step_none", vec![p()], Site::Caller)?
            } else {
                self.module_call_at("percent", node, "step", vec![p(), item], Site::Caller)?
            };
            body.push(Stmt::Expr(step));
        }
        let text = self.module_call_at("percent", node, "finish", vec![p()], Site::Caller)?;
        body.push(Stmt::Return(Some(text)));
        let func = self.reserve(vec![Rep::Str, Rep::Object(class)], Rep::Str);
        self.classes.borrow_mut().percents.insert(class, func);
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

/// A new read of what `value` reads, when it reads a local, as a
/// parameter, narrowed or taken as its exact class or not, which a call
/// may read twice, and `None` otherwise.
fn local_read(value: &Expr) -> Option<Expr> {
    match value {
        Expr::Narrow { value, rep } => Some(Expr::Narrow {
            value: Box::new(local_read(value)?),
            rep: *rep,
        }),
        Expr::AsExact { value, class } => Some(Expr::AsExact {
            value: Box::new(local_read(value)?),
            class: *class,
        }),
        Expr::Load {
            place: place @ Place::Local(_),
            rep,
            check: None,
        } => Some(Expr::Load {
            place: *place,
            rep: *rep,
            check: None,
        }),
        _ => None,
    }
}
