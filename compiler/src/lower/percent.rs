//! The `%` of `str`, which the module `percent` of the prelude reads. The
//! compiler picks how the right operand gives its arguments, by its type.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;
use ty_python_semantic::types::lowering::expr_shape;

use super::class::{generated_call, param};
use super::{Lowering, TypeArg, unsupported};
use crate::Error;
use crate::ir::{ClassId, Expr, Place, Rep, Site, Stmt, VarId};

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
        let classes = self.classes_of(rep, || expr_shape(self.model(), right_node));
        // An object with `__getitem__` takes a key of `str`, which a
        // method of the program does not take.
        if classes.iter().any(|class| {
            self.copy_file(*class).is_none() && self.method(*class, "__getitem__").is_some()
        }) {
            return Err(unsupported(node, "% with an object that has __getitem__"));
        }
        let own: Vec<ClassId> = classes
            .into_iter()
            .filter(|class| self.percent_own(*class))
            .collect();
        match rep {
            Rep::Object(class) => self.percent_object(node, template, right, class, site),
            Rep::ObjectOrNone(class) if !own.is_empty() => {
                let object = Expr::Narrow {
                    value: Box::new(param(1, rep)),
                    rep: Rep::Object(class),
                };
                let body = vec![
                    Stmt::If {
                        cond: Expr::IsNone(Box::new(param(1, rep))),
                        then: vec![Stmt::Return(Some(self.percent_one(
                            node,
                            param(0, Rep::Str),
                            Expr::None,
                            None,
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
                ];
                let func = self.generated(vec![Rep::Str, rep], Rep::Str, body);
                Ok(generated_call(func, vec![template, right], Rep::Str, site))
            }
            Rep::Uniform if !own.is_empty() => {
                let mut body = Vec::new();
                for class in own {
                    let object = Expr::AsExact {
                        value: Box::new(param(1, rep)),
                        class,
                    };
                    let text =
                        self.percent_object(node, param(0, Rep::Str), object, class, site)?;
                    body.push(Stmt::If {
                        cond: Expr::IsExact {
                            value: Box::new(param(1, rep)),
                            class,
                        },
                        then: vec![Stmt::Return(Some(text))],
                        else_: Vec::new(),
                    });
                }
                let hint = self.union_hint(right_node, rep);
                let text = self.percent_one(node, param(0, Rep::Str), param(1, rep), hint, site)?;
                body.push(Stmt::Return(Some(text)));
                let func = self.generated(vec![Rep::Str, rep], Rep::Str, body);
                Ok(generated_call(func, vec![template, right], Rep::Str, site))
            }
            _ => {
                let hint = self.union_hint(right_node, rep);
                self.percent_one(node, template, right, hint, site)
            }
        }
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

    /// Returns `true` if `class` is a copy of the class `name` of the
    /// module `module` of the prelude, `false` otherwise.
    fn is_copy(&self, class: ClassId, module: &str, name: &str) -> bool {
        self.prelude_unit(module)
            .is_some_and(|unit| self.copy_file(class) == Some(unit.file))
            && self.classes.borrow().get(class).name() == name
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
            return self.percent_one(node, template, object, None, site);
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
        for (field, rep) in (0..).zip(reps) {
            let item = Expr::Field {
                object: Box::new(param(1, Rep::Object(class))),
                class,
                field,
                rep,
            };
            // A type variable of the prelude takes no `None`, and an item of
            // a union may be an object of any class, as the type of the
            // item is `object` to the tuple.
            let step = if rep == Rep::None {
                self.module_call_at("percent", node, "step_none", vec![p()], Site::NONE)?
            } else {
                let hint = (rep == Rep::Uniform).then(|| TypeArg {
                    rep,
                    classes: self.all_classes().collect(),
                });
                let args = vec![p(), item];
                self.module_call_hinted("percent", node, "step", (args, &[None, hint]), Site::NONE)?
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

    /// `template % x`, for an `x` that is the single argument, of the type
    /// of `hint` when it is a union.
    fn percent_one(
        &self,
        node: &impl Ranged,
        template: Expr,
        x: Expr,
        hint: Option<TypeArg>,
        site: Site,
    ) -> Result<Expr, Error> {
        // A type variable of the prelude takes no `None`.
        // The template comes before the value, as the operands of `%` do,
        // and a function takes `None` as a block that runs it.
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
            let none = Expr::Block {
                stmts: vec![Stmt::Expr(x)],
                value: Box::new(Expr::Bool(false)),
            };
            return Ok(generated_call(func, vec![template, none], Rep::Str, site));
        }
        let args = vec![template, x, Expr::Bool(false), Expr::Str(String::new())];
        let hints = [None, hint];
        self.module_call_hinted("percent", node, "percent_one", (args, &hints), site)
    }
}
