//! The construction of an object of a class of the program.

use ruff_python_ast as ast;

use super::{Kind, Method};
use crate::Error;
use crate::ir::{Binding, ClassId, Expr, FuncId, Place, Rep, Site, Stmt, VarId};
use crate::lower::binding::unpacks;
use crate::lower::build::{generated_call, param, widen};
use crate::lower::init::SetterCall;
use crate::lower::params::{Fill, ParamKind, bound_param};
use crate::lower::shapes::{ArgBinding, call_bindings};
use crate::lower::{Lowering, unsupported};

/// Each call of a setter on `self` in an `__init__`, with the fields that
/// the `__init__` sees.
#[derive(Default)]
pub(in crate::lower) struct InitCalls {
    pub calls: Vec<SetterCall>,
    pub fields: Vec<String>,
    /// The fields of [`Base::given`].
    pub given: Vec<String>,
}

impl<'a> Lowering<'a, '_> {
    /// The object of `class` that `call` makes. The checker rejects a
    /// missing argument, an extra one and one that two names give, and an
    /// argument of a class without `__init__`, except in code that it finds
    /// unreachable.
    pub(in crate::lower) fn construct(
        &self,
        call: &ast::ExprCall,
        class: ClassId,
    ) -> Result<Expr, Error> {
        let value = self.construct_object(call, class, true)?;
        self.after(Binding::Class(class), &*call.func, value)
    }

    /// [`Self::construct`] without the test that the name of the class has
    /// a value. `checker` tells whether the bindings of the checker hold
    /// for `call`, as [`Self::bindings_by_name`] takes it.
    pub(in crate::lower) fn construct_object(
        &self,
        call: &ast::ExprCall,
        class: ClassId,
        checker: bool,
    ) -> Result<Expr, Error> {
        if self.is_program_exception(class) {
            return self.construct_exception(call, class);
        }
        if unpacks(call) {
            let name = self.classes.borrow().get(class).full_name();
            let name = || Expr::Str(name.clone());
            return self.run_time_construct(call, class, Vec::new(), (&name, None));
        }
        let kind = self.classes.borrow().get(class).kind;
        if kind != Kind::Enum {
            self.classes.borrow_mut().instantiated.insert(class);
        }
        let (init, bindings) = match kind {
            Kind::Enum => return Err(unsupported(call, "a call of this class")),
            Kind::Plain => {
                let Some((def, init)) = self.plain_init(class) else {
                    return match self.writer(class, "__init__") {
                        Some(owner) => self.inherited_init(call, (class, owner), checker),
                        None if call.arguments.is_empty() => Ok(Expr::Empty(class)),
                        None => Err(unsupported(call, "a call with these arguments")),
                    };
                };
                (init, self.param_bindings(call, (def, 1), checker)?)
            }
            Kind::Dataclass(_) | Kind::NamedTuple => (
                self.class_init(class),
                self.field_bindings(call, class, checker)?,
            ),
            Kind::Tuple => unreachable!("the class of a tuple has no name"),
        };
        let sig = self.funcs.borrow().get(init).clone();
        let mut args = self.arguments(call, &sig, Some(&bindings))?;
        if kind.is_dataclass() {
            self.fill_factories(class, call, &mut args);
        }
        let (args, order) = args.finish();
        Ok(Expr::Call {
            func: init,
            args,
            order,
            rep: Rep::Object(class),
            site: self.call_site(init, call),
            check: None,
        })
    }

    /// Checks that each `__init__` of a class that descends from `class`
    /// may take the place of `init` in the call `call`. A class may change
    /// the parameters of its `__init__`, which [`Self::declare_methods`]
    /// lets through, but a call of `__init__` through an object of `class`
    /// binds the arguments by the parameters of `init`.
    pub(super) fn check_init_overrides(
        &self,
        call: &ast::ExprCall,
        class: ClassId,
        init: Method<'a>,
    ) -> Result<(), Error> {
        for descendant in self.descendants(class) {
            if let Some(own) = self.method(descendant, "__init__")
                && !std::ptr::eq(own.def, init.def)
            {
                self.check_override(own, init).map_err(|_| {
                    unsupported(
                        call,
                        "a call of __init__ that a subclass overrides otherwise",
                    )
                })?;
            }
        }
        Ok(())
    }

    /// The bindings of the checker for the arguments of `call`, with the
    /// index of each parameter in `params`, which pair the name of each
    /// parameter with its kind. The index of the checker may count `self`,
    /// and the name finds the parameter. The checker binds no argument of a
    /// call of an overloaded method, and then a positional argument goes to
    /// the parameter in its place, or to `*args` after the parameters that
    /// a position fills, and a keyword argument to the parameter of its
    /// name, or to `**kwargs` without one. Without `checker`, as in an arm
    /// of a call of a class value, the arguments bind the same way, as
    /// CPython binds them to the `__init__` of the class of the arm.
    pub(super) fn bindings_by_name(
        &self,
        call: &ast::ExprCall,
        params: &[(&str, ParamKind)],
        checker: bool,
    ) -> Result<Vec<ArgBinding>, Error> {
        let rest = params.iter().position(|(_, kind)| *kind == ParamKind::Args);
        let keywords = params
            .iter()
            .position(|(_, kind)| *kind == ParamKind::Kwargs);
        let checked = match checker {
            true => call_bindings(self.model(), call),
            false => None,
        };
        let Some(bindings) = checked else {
            return call
                .arguments
                .iter_source_order()
                .enumerate()
                .map(|(i, arg)| {
                    let parameter = bound_param(i, &arg, (rest, keywords), |name| {
                        (params.iter())
                            .position(|(param, kind)| kind.takes_name() && *param == name)
                    });
                    let parameter_name = match arg {
                        ast::ArgOrKeyword::Arg(_) => {
                            parameter.and_then(|i| params.get(i)).map(|(name, _)| *name)
                        }
                        ast::ArgOrKeyword::Keyword(keyword) => {
                            keyword.arg.as_ref().map(ast::Identifier::as_str)
                        }
                    };
                    let parameter_name = parameter_name
                        .ok_or_else(|| unsupported(call, "a call with these arguments"))?;
                    Ok(ArgBinding {
                        parameter,
                        parameter_name: Some(parameter_name.to_owned()),
                        parameter_shape: None,
                    })
                })
                .collect();
        };
        Ok(bindings
            .into_iter()
            .map(|binding| ArgBinding {
                parameter: binding.parameter_name.as_deref().and_then(|bound| {
                    (params.iter())
                        .position(|(name, kind)| bound.strip_prefix(kind.prefix()) == Some(*name))
                }),
                parameter_name: binding.parameter_name,
                parameter_shape: None,
            })
            .collect())
    }

    /// The `def` of the `__init__` of `class`, a class of [`Kind::Plain`],
    /// with the function that makes an empty object, calls the `__init__`
    /// with it and the arguments, and returns it. The function has no
    /// frame, and `None` stands for a class without `__init__`.
    pub(in crate::lower) fn plain_init(
        &self,
        class: ClassId,
    ) -> Option<(&'a ast::StmtFunctionDef, FuncId)> {
        let init = self.method(class, "__init__")?;
        let (def, method) = (init.def, init.func());
        if let Some(func) = self.classes.borrow().get(class).funcs.init {
            return Some((def, func));
        }
        let sig = self.funcs.borrow().get(method).clone();
        let params = sig.params.get(1..).unwrap_or_default().to_vec();
        let mut fills = sig.fills.get(1..).unwrap_or_default().to_vec();
        let object = Rep::Object(class);
        // An exception takes the tuple of the arguments by place after the
        // parameters, and keeps it in `args` before its `__init__` runs.
        let args_tuple =
            (self.is_program_exception(class)).then(|| Rep::Object(self.uniform_copy()));
        let mut reps = params.clone();
        reps.extend(args_tuple);
        fills.extend(args_tuple.map(|_| Fill::Required));
        let local = reps.len();
        let func = self.reserve_with(reps, object, fills, true);
        let self_rep = *sig.params.first().expect("a method has self");
        let args = std::iter::once(widen(param(local, object), self_rep))
            .chain(params.iter().enumerate().map(|(i, rep)| param(i, *rep)))
            .collect();
        let mut body = vec![Stmt::Assign {
            targets: vec![Place::Local(VarId::new(local))],
            value: Expr::Empty(class),
        }];
        if let Some(rep) = args_tuple {
            body.push(self.set_args(class, param(local, object), param(params.len(), rep)));
        }
        body.extend(self.class_values(class, || param(local, object)));
        body.extend([
            Stmt::Expr(generated_call(method, args, Rep::None, Site::Caller)),
            Stmt::Return(Some(param(local, object))),
        ]);
        self.define_with(func, false, &[object], body);
        self.classes.borrow_mut().get_mut(class).funcs.init = Some(func);
        Some((def, func))
    }
}
