//! The construction of an object of a class of the program.

use ruff_python_ast as ast;

use super::{Kind, Method};
use crate::Error;
use crate::ir::{Binding, ClassId, Expr, FuncId, Place, Rep, Site, Stmt, VarId};
use crate::lower::binding::unpacks;
use crate::lower::build::{generated_call, param, widen};
use crate::lower::init::SetterCall;
use crate::lower::params::{Fill, bound_params_of};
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
        let value = self.construct_unchecked(call, class)?;
        self.after(Binding::Class(class), &*call.func, value)
    }

    /// [`Self::construct`] without the test that the name of the class has
    /// a value.
    pub(in crate::lower) fn construct_unchecked(
        &self,
        call: &ast::ExprCall,
        class: ClassId,
    ) -> Result<Expr, Error> {
        if self.is_program_exception(class) {
            return self.construct_program_exception(call, class);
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
        let (init, bound) = match kind {
            Kind::Enum => return Err(unsupported(call, "a call of this class")),
            Kind::Plain => {
                let Some((def, init)) = self.plain_init(class) else {
                    return match self.writer(class, "__init__") {
                        Some(owner) => self.inherited_init(call, (class, owner)),
                        None if call.arguments.is_empty() => Ok(Expr::Empty(class)),
                        None => Err(unsupported(call, "a call with these arguments")),
                    };
                };
                (init, bound_params_of(call, (def, 1)))
            }
            Kind::Dataclass(_) | Kind::NamedTuple => {
                (self.class_init(class), self.bound_fields(call, class))
            }
            Kind::Tuple => unreachable!("the class of a tuple has no name"),
        };
        let sig = self.funcs.borrow().get(init).clone();
        let mut args = self.arguments(call, &sig, &bound)?;
        if kind.is_dataclass() {
            self.fill_factories(class, call, &mut args);
        }
        Ok(args.call(init, Rep::Object(class), self.call_site(init, call)))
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
            (self.is_program_exception(class)).then(|| Rep::Object(self.object_tuple_class()));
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
        body.extend(self.assign_field_defaults(class, || param(local, object)));
        body.extend([
            Stmt::Expr(generated_call(method, args, Rep::None, Site::Caller)),
            Stmt::Return(Some(param(local, object))),
        ]);
        self.define_with(func, false, &[object], body);
        self.classes.borrow_mut().get_mut(class).funcs.init = Some(func);
        Some((def, func))
    }
}
