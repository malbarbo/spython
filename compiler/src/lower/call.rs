//! Calls of the functions of the module and of the builtins.

use std::mem::take;
use std::ops::Range;

use ruff_python_ast as ast;
use ruff_text_size::Ranged;
use ty_python_semantic::SemanticModel;

use super::binding::unpacks;
use super::build::{generated_call, param, read};
use super::class::MethodKind;
use super::params::{Fill, Sig, bound_param, params_of};
use super::prelude::arg_values;
use super::prelude_class::PreludeClass;
use super::resolve::{Named, TypeForm};
use super::shapes::{
    ArgBinding, CallTarget, Shape, call_bindings, call_target, expr_shape, function_info,
    slot_shape,
};
use super::{Lowering, unsupported};
use crate::Error;
use crate::cpython::ALIAS_CALL_FRAME;
use crate::ir::{Binding, ClassId, CmpOp, Expr, FuncId, Place, Rep, Site, Stmt, VarId};

impl<'a, 'db> Lowering<'a, 'db> {
    /// A call of a function of the module, with positional arguments.
    pub(super) fn call(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        if let ast::Expr::Attribute(attr) = &*call.func {
            if let Some(module) = self.module_of(&attr.value) {
                return self.attribute_call(call, attr, module);
            }
            return self.method_call(call, attr);
        }
        if let Some(class) = self.enum_class_of(&call.func) {
            return self.enum_call(call, class);
        }
        if call.func.is_subscript_expr() {
            // CPython evaluates the type arguments before the arguments.
            let form = self.type_form(&call.func);
            if form != TypeForm::Other {
                let reads = self.type_reads(&call.func)?;
                if let Some(object) = self.form_object(call, form)? {
                    return Ok(Expr::block(reads, object));
                }
            }
        }
        let ast::Expr::Name(name) = &*call.func else {
            return self.call_value(call);
        };
        let callee = name.id.as_str();
        if self.comprehension_var(callee).is_none()
            && let Some(method) = self.body_static(callee)
        {
            return self.class_call(call, method, true);
        }
        if let Some(Named::Type { var, form }) = self.resolve(name) {
            if let Some(value) = self.type_form_call(call, var, form)? {
                return Ok(value);
            }
            // The alias of a class makes an object of the class, as
            // `list[int](xs)` copies `xs`, where a `NewType` gives back its
            // argument.
            if expr_shape(self.model(), &*call.func) != Some(Shape::TypeForm) {
                return Err(unsupported(call, "a call of a type alias"));
            }
            return self.new_type_call(call, name, var);
        }
        if let Some(class) = self.class_of_cls(name) {
            return self.construct(call, class);
        }
        if self.is_variable(callee) {
            return self.call_value(call);
        }
        self.named_call(call)
    }

    /// The class `C` of `sub`, a subscript `C[X]` that gives `C` its type
    /// arguments, and `None` for the item of a value. The subscript of an
    /// `Enum` gives a member.
    pub(super) fn subscripted_class(&self, sub: &ast::ExprSubscript) -> Option<ClassId> {
        if let Some(Named::Type {
            form: TypeForm::Class(class),
            ..
        }) = self.resolve(&*sub.value)
        {
            return Some(class);
        }
        (self.class_read(&*sub.value)).filter(|class| !self.is_enum(*class))
    }

    /// `call` of a name with the type `form` in the global `var`, which makes
    /// the `dict` of a `TypedDict` or the object of a class, and `None` for
    /// another type. The read of the name raises `NameError` before its
    /// assignment.
    pub(super) fn type_form_call(
        &self,
        call: &ast::ExprCall,
        var: VarId,
        form: TypeForm,
    ) -> Result<Option<Expr>, Error> {
        let Some(value) = self.form_object(call, form)? else {
            return Ok(None);
        };
        self.after(Binding::Global(var), &*call.func, value)
            .map(Some)
    }

    /// The object that `call` of a type of `form` makes from the arguments,
    /// and `None` for a type whose call makes none. `typing.py` calls the
    /// class of a type with type arguments.
    fn form_object(&self, call: &ast::ExprCall, form: TypeForm) -> Result<Option<Expr>, Error> {
        let framed = |construct: &dyn Fn() -> Result<Expr, Error>| {
            self.with_frames(call.range(), ALIAS_CALL_FRAME, construct)
        };
        Ok(Some(match form {
            TypeForm::TypedDict => self.dict_call(call)?,
            TypeForm::DictAlias => framed(&|| self.dict_call(call))?,
            TypeForm::Class(class) => framed(&|| self.construct_object(call, class, true))?,
            TypeForm::Mixed => return Err(unsupported(call, "a call of a name of two types")),
            TypeForm::Other => return Ok(None),
        }))
    }

    /// The class of the object that `call` makes, when it is a copy of a
    /// class of the prelude, and `None` otherwise.
    fn prelude_copy_call(&self, call: &ast::ExprCall) -> Option<ClassId> {
        let Some(Rep::Object(class)) = self.rep_of(expr_shape(self.model(), call)) else {
            return None;
        };
        self.copy_file(class).is_some().then_some(class)
    }

    /// The class of the object that `call` makes, when it is an exception
    /// of a module of the prelude, as `PatternError`, and `None` otherwise.
    /// Such an exception keeps the arguments in `args` as one of the
    /// program does.
    pub(super) fn prelude_exception_call(&self, call: &ast::ExprCall) -> Option<ClassId> {
        self.prelude_copy_call(call)
            .filter(|&class| self.is_program_exception(class))
    }

    /// `call` of a class or a function by its name, or of a function
    /// through its module.
    pub(super) fn named_call(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        // The checker sees no function, and binds no argument, in a name
        // that the `def` has yet to bind.
        let target = call_target(self.model(), call);
        if let Some(CallTarget::Constructor(checker)) = &target {
            let class = self.classes.borrow().ids.get(checker).copied();
            if let Some(class) = class {
                return self.construct(call, class);
            }
            if let Some(copy) = self.exception_copy(checker) {
                return self.new_exception(call, copy);
            }
            if let Some(class) = self.prelude_copy_call(call) {
                if self.is_program_exception(class) {
                    return self.construct_exception(call, class);
                }
                // The prelude makes an object of a copy of its own generic
                // class, whose type gives the copy.
                if self.in_prelude() {
                    return self.prelude_construct(call, class);
                }
            }
        }
        // A name with more than one `def` has the function of the last `def`
        // that ran, which the checker knows only in the code of the module.
        let named = self.resolve(&*call.func);
        if let Some(Named::Redefined(current, defs)) = &named {
            let known = match &target {
                Some(CallTarget::Function(def))
                    if call.func.is_name_expr() && self.context.scope.borrow().is_none() =>
                {
                    self.funcs.borrow().ids.get(def).copied()
                }
                _ => None,
            };
            if known.is_none() {
                return self.redefined_call(call, *current, defs);
            }
        }
        let (func, bindings) = match target {
            Some(CallTarget::Function(def)) if Some(def.file) == self.intrinsics => {
                return self.intrinsic(call, &def.name);
            }
            // Each call of a generic function of the prelude picks the copy
            // for the reps of its arguments.
            Some(CallTarget::Function(def)) if self.is_generic(&def) => {
                return self.generic_call(call, &def);
            }
            Some(CallTarget::Function(def)) => {
                let known = self.funcs.borrow().ids.get(&def).copied();
                let func = match known {
                    Some(func) => Some(func),
                    None => self.prelude_def(&def)?,
                };
                (func, call_bindings(self.model(), call))
            }
            _ => match named {
                Some(Named::Func(func)) => (Some(func), None),
                _ => (None, None),
            },
        };
        let Some(func) = func else {
            // The checker sees each class of a name with two classes in a
            // function, which may run when the name has either one.
            if let Some(Named::Classes) = named {
                return Err(unsupported(call, "a call of a name of two classes"));
            }
            // The checker gives no target to a call that it finds
            // unreachable, which an example after a `raise` still runs.
            if let Some(Named::Class(class)) = named {
                return self.construct(call, class);
            }
            return Err(unsupported(
                call,
                "a call of a function that the module does not define",
            ));
        };
        // The `def` is the one binding of the name in the module, so the call
        // finds the function, or raises `NameError` before the `def` runs.
        let sig = self.funcs.borrow().get(func).clone();
        // The prelude has every function of its own from the start.
        let check = if self.in_prelude() {
            None
        } else {
            self.read_check(Binding::Func(func), &*call.func)?
        };
        let def = sig.def.map(|def| (sig.unit.model, def));
        if unpacks(call) {
            let value = self.run_time_call(call, func)?;
            return Ok(Expr::checked(check, self.call_result(call, value, def)?));
        }
        // The `def` binds the function, and not the copy.
        if self.copies_rest(&sig) {
            let value = self.rest_copy_call(call, func, &sig, bindings.as_deref())?;
            return Ok(Expr::checked(check, value));
        }
        // A call tests the flag of its function alone.
        let (check, import) = match check {
            Some((Binding::Func(_), check)) => (Some(check), None),
            check => (None, check),
        };
        let (args, order) = self.arguments(call, &sig, bindings.as_deref())?;
        let value = Expr::Call {
            func,
            args,
            order,
            rep: sig.ret,
            site: self.call_site(func, call),
            check,
        };
        Ok(Expr::checked(import, self.call_result(call, value, def)?))
    }

    /// `call` of `name`, a `NewType` in the global `var`, which gives back
    /// its argument. The read of `name` raises `NameError` before the
    /// assignment of the `NewType`.
    fn new_type_call(
        &self,
        call: &ast::ExprCall,
        name: &ast::ExprName,
        var: VarId,
    ) -> Result<Expr, Error> {
        let what = "a call of a NewType with these arguments";
        let arg = one_arg(call, what)?;
        if arg.is_starred_expr() {
            return Err(unsupported(call, what));
        }
        let value = self.expr(arg)?;
        let rep = self
            .rep_of(expr_shape(self.model(), call))
            .ok_or_else(|| unsupported(call, "a value of this type"))?;
        let value = self
            .coerce(value, rep)
            .ok_or_else(|| unsupported(arg, "an argument of this type"))?;
        self.after(Binding::Global(var), name, value)
    }

    /// `value`, the result of `call`, as a value of the type that the
    /// checker gives to the call. A call of an overloaded function has the
    /// result of the overload that the arguments pick, which may be
    /// narrower than the result of the implementation. The checker does not
    /// hold the implementation to that type, and a result of another type
    /// stops the program.
    ///
    /// `def` is the implementation, whose declared result tells whether the
    /// checker narrows the result of the call. A uniform value of numbers
    /// gets a test then.
    pub(super) fn call_result(
        &self,
        call: &ast::ExprCall,
        value: Expr,
        def: Option<(&SemanticModel, &ast::StmtFunctionDef)>,
    ) -> Result<Expr, Error> {
        let numbers = def.is_some_and(|(model, def)| {
            let shape = expr_shape(self.model(), call);
            function_info(model, def).is_some_and(|info| Some(info.ret) != shape)
        });
        let text = "the result of the call is not of the type of its overload".to_owned();
        self.expect_type((call, call.range()), value, text, numbers)
    }

    /// `call` of a value of a type of function, with an argument for each
    /// parameter, in order, or of an object whose class has `__call__`.
    pub(super) fn call_value(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        if let Some((class, exact)) = self.class_value_of(&call.func) {
            return self.class_value_call(call, class, exact);
        }
        let callee = self.expr(&call.func)?;
        self.call_callee(call, callee)
    }

    /// `call` of `callee`, the value of `call.func`, a function or an
    /// object whose class has `__call__`.
    pub(super) fn call_callee(&self, call: &ast::ExprCall, callee: Expr) -> Result<Expr, Error> {
        if let Some(protocol) = self.protocol_value(&callee, &call.func) {
            if !call.arguments.keywords.is_empty() || unpacks(call) {
                return Err(unsupported(
                    call,
                    "a call of a value of a Protocol with these arguments",
                ));
            }
            let ret = self.result_rep(call)?;
            let nodes: Vec<&ast::Expr> = call.arguments.args.iter().collect();
            let (args, held) = self.protocol_operands(vec![callee], &nodes)?;
            let (owned, class) = (call.clone(), protocol.clone());
            let refusal = "a call of a value of a Protocol that a builtin type satisfies";
            return self.protocol_op_with(
                call,
                &protocol,
                (args, 0, ret),
                (refusal, Some(nodes.len())),
                move |this, mut operands| {
                    let callee = operands.swap_remove(0);
                    let nodes = owned.arguments.args.iter().collect();
                    this.in_arm(
                        &owned,
                        (&class, "__call__"),
                        (nodes, &held),
                        callee,
                        |callee| {
                            let method = (callee.rep().class())
                                .and_then(|class| this.method(class, "__call__"))
                                .filter(|method| method.kind == MethodKind::Instance);
                            match method {
                                Some(method) => this.call_positional(&owned, callee, method),
                                None => this.call_callee(&owned, callee),
                            }
                        },
                    )
                },
            );
        }
        if let Rep::Object(class) = callee.rep()
            && let Some(method) = self.method(class, "__call__")
        {
            // CPython names the object in the error of an argument by name
            // that a call gives twice.
            if unpacks(call) {
                return Err(unsupported(call, "a call with these arguments"));
            }
            let func = self.method_slot(class, method);
            return self.call_with(call, callee, method, func);
        }
        // The class `str` in an item or an attribute, which a call may have
        // changed after the assignment that narrows its type. A place of a
        // type of function holds the class as a function.
        if callee.rep().func().is_none()
            && let Some(Shape::Class(class)) = expr_shape(self.model(), &*call.func)
            && self.is_builtin_class(&class)
            && class.name == "str"
        {
            let is_str = Expr::Is(Box::new(callee), Box::new(self.builtin_object("str")));
            let changed = "the function of the call changed after the test that narrowed its type";
            let check = Stmt::If {
                cond: Expr::Not(Box::new(is_str)),
                then: vec![self.limit(changed, self.site(call.range()))],
                else_: Vec::new(),
            };
            return Ok(Expr::block(vec![check], self.str(call)?));
        }
        let Rep::Func(id) = callee.rep() else {
            return Err(unsupported(&*call.func, "a call of a value of this type"));
        };
        let ty = self.func_type_of(id);
        let refused = || unsupported(call, "a call of a function value with these arguments");
        let by_name = !call.arguments.keywords.is_empty();
        let defs = match by_name {
            true => self.callee_defs(&call.func).ok_or_else(refused)?,
            false => Vec::new(),
        };
        if unpacks(call) || call.arguments.len() > ty.params.len() {
            return Err(refused());
        }
        let mut stmts = Vec::new();
        // The value runs before the arguments, which may wait in variables.
        let (callee, held) = match call.arguments.len() < ty.params.len() || by_name {
            true => {
                let held = self.hold(&mut stmts, callee);
                (read(held), Some(held))
            }
            false => (callee, None),
        };
        // The arguments run in the order of the call, and a parameter
        // without one takes its default from the value.
        let mut args: Vec<Option<Expr>> = ty.params.iter().map(|_| None).collect();
        for (i, arg) in call.arguments.iter_source_order().enumerate() {
            let named = |name: &str| same_place(&defs, name);
            let param = bound_param(i, &arg, (None, None), named).ok_or_else(refused)?;
            let rep = *ty.params.get(param).ok_or_else(refused)?;
            let value = (self.coerce(self.expr(arg.value())?, rep))
                .ok_or_else(|| unsupported(arg.value(), "an argument of this type"))?;
            let value = match by_name {
                true => self.kept(&mut stmts, value),
                false => value,
            };
            *args.get_mut(param).expect("a parameter") = Some(value);
        }
        let first = ty.params.len() - ty.defaults;
        let args = (args.into_iter().enumerate())
            .map(|(param, arg)| match arg {
                Some(arg) => Ok(arg),
                None if param >= first => Ok(Expr::FuncDefault {
                    value: Box::new(read(held.expect("the value of the function"))),
                    ty: id,
                    index: u32::try_from(ty.params.len() - 1 - param).expect("few parameters"),
                    rep: *ty.params.get(param).expect("a parameter"),
                }),
                None => Err(refused()),
            })
            .collect::<Result<_, _>>()?;
        let site = self.site(call.range());
        let value = Expr::CallValue {
            callee: Box::new(callee),
            args,
            rep: ty.ret,
            site,
            limit: site,
        };
        self.call_result(call, Expr::block(stmts, value), None)
    }

    /// The `def` of each function that `callee` may hold, and `None` when it
    /// may hold a value of another kind, as a lambda, or a function that
    /// the checker does not know.
    fn callee_defs(&self, callee: &ast::Expr) -> Option<Vec<&'a ast::StmtFunctionDef>> {
        let shape = match callee {
            // The checker counts the assignments to the name in the
            // functions around and inside.
            ast::Expr::Name(_) => expr_shape(self.model(), callee),
            // A call may change the attribute after the assignment that
            // narrows its type. The type of the attribute itself keeps the
            // `def`s for a name of a module, and not for a field.
            ast::Expr::Attribute(_) => slot_shape(self.model(), callee),
            _ => None,
        };
        let shapes = match shape? {
            Shape::Union(shapes) => shapes,
            shape => vec![shape],
        };
        (shapes.iter())
            .map(|shape| {
                let Shape::Function(id) = shape else {
                    return None;
                };
                if let Some((def, _)) = self.inner_defs.borrow().get(id) {
                    return Some(*def);
                }
                let funcs = self.funcs.borrow();
                funcs.get(*funcs.ids.get(id)?).def
            })
            .collect()
    }

    /// `call` of a name with the functions `defs`, which calls the one at
    /// the place that the global `current` holds. The arguments run once,
    /// and a generated function takes them with the place and calls the
    /// function there, which binds them by its own parameters.
    fn redefined_call(
        &self,
        call: &ast::ExprCall,
        current: VarId,
        defs: &[FuncId],
    ) -> Result<Expr, Error> {
        let values = (arg_values(call).into_iter())
            .map(|arg| self.expr(arg))
            .collect::<Result<Vec<_>, Error>>()?;
        let reps: Vec<Rep> = values.iter().map(Expr::rep).collect();
        let value = |i: usize, _: &ast::Expr| {
            let rep = *reps.get(i).expect("an argument of the call");
            Ok(param(i + 1, rep))
        };
        let calls = defs
            .iter()
            .map(|func| {
                let sig = self.funcs.borrow().get(*func).clone();
                let (args, order) = self.arguments_with(call, &sig, None, &value, true)?;
                Ok(Expr::Call {
                    func: *func,
                    args,
                    order,
                    rep: sig.ret,
                    site: Some(Site::NONE),
                    check: None,
                })
            })
            .collect::<Result<Vec<_>, Error>>()?;
        let rep = calls.first().expect("a name with defs").rep();
        if calls.iter().any(|call| call.rep() != rep) {
            return Err(unsupported(
                call,
                "a call of a name whose functions give two types",
            ));
        }
        let mut body: Vec<Stmt> = calls
            .into_iter()
            .enumerate()
            .map(|(place, call)| Stmt::If {
                cond: Expr::Compare(
                    Box::new(param(0, Rep::Int)),
                    vec![(
                        CmpOp::Eq,
                        Expr::Int(i32::try_from(place).expect("few defs")),
                    )],
                ),
                then: vec![Stmt::Return(Some(call))],
                else_: Vec::new(),
            })
            .collect();
        body.push(Stmt::Unreachable);
        let params = std::iter::once(Rep::Int)
            .chain(reps.iter().copied())
            .collect();
        let func = self.generated(params, rep, body);
        // The read of the global raises `NameError` before any `def` of the
        // name runs, and before the arguments, as in CPython.
        let current = Expr::Load {
            place: Place::Global(current),
            rep: Rep::Int,
            check: (self.read_check(Binding::Global(current), &*call.func)?)
                .map(|(_, check)| check),
        };
        let args = std::iter::once(current).chain(values).collect();
        Ok(generated_call(func, args, rep, self.site(call.range())))
    }

    /// The arguments of `call` in the order of the call, and the argument
    /// of each parameter of `sig`, or `None` when each parameter takes the
    /// argument in its place. Without the `bindings` of the checker, a
    /// keyword argument goes to the parameter of its name. The arguments of
    /// `*args` are the last positional ones, and they make one tuple in
    /// the place of the first, since a keyword argument comes after them.
    /// The keyword arguments of `**kwargs` make one `dict` after the other
    /// arguments.
    pub(super) fn arguments(
        &self,
        call: &ast::ExprCall,
        sig: &Sig<'a, '_>,
        bindings: Option<&[ArgBinding]>,
    ) -> Result<(Vec<Expr>, Option<Vec<u32>>), Error> {
        self.arguments_with(call, sig, bindings, &|_, arg| self.expr(arg), false)
    }

    /// [`Self::arguments`] with the value of each argument from `value`,
    /// which takes its place in the call and its node. When `pure`, a value
    /// runs nothing, and the order of the values does not show.
    fn arguments_with(
        &self,
        call: &ast::ExprCall,
        sig: &Sig<'a, '_>,
        bindings: Option<&[ArgBinding]>,
        value: &dyn Fn(usize, &ast::Expr) -> Result<Expr, Error>,
        pure: bool,
    ) -> Result<(Vec<Expr>, Option<Vec<u32>>), Error> {
        let (args, order, rest) = self.each_argument(call, sig, bindings, value, pure, false)?;
        let (args, order) = match rest {
            Some((rest, range)) => {
                let class = self.rest_class(sig, rest);
                collapse_rest(args, order, rest, range, |items| {
                    self.copy_of_items(class, items)
                })
            }
            None => (args, order),
        };
        let order = in_place(order, args.len());
        Ok((args, order))
    }

    /// The arguments of `call` as [`Self::arguments_with`] gives them,
    /// with the place of the argument of each parameter, and with the
    /// arguments of `*args` as arguments of their own. The parameter of
    /// `*args`, with the range of its arguments, comes last. When `spread`,
    /// each argument of `*args` keeps its rep, and otherwise it has the rep
    /// of the items of the tuple.
    pub(super) fn each_argument(
        &self,
        call: &ast::ExprCall,
        sig: &Sig<'a, '_>,
        bindings: Option<&[ArgBinding]>,
        value: &dyn Fn(usize, &ast::Expr) -> Result<Expr, Error>,
        pure: bool,
        spread: bool,
    ) -> Result<EachArgument, Error> {
        let mut order: Vec<Option<u32>> = sig.params.iter().map(|_| None).collect();
        let mut args = Vec::new();
        let rest = sig.rest();
        let mut items = Vec::new();
        let keywords = sig.keywords();
        // The values of `**kwargs` wait in the variables that `held` gives
        // them, since another keyword argument may come between two of them,
        // unless they are `pure`.
        let (mut held, mut names, mut values) = (Vec::new(), Vec::new(), Vec::new());
        for (i, arg) in call.arguments.iter_source_order().enumerate() {
            let param = match (bindings, arg) {
                (_, ast::ArgOrKeyword::Arg(ast::Expr::Starred(_))) => None,
                (_, ast::ArgOrKeyword::Keyword(ast::Keyword { arg: None, .. })) => None,
                (Some(bindings), _) => bindings.get(i).and_then(|binding| binding.parameter),
                (None, arg) => bound_param(i, &arg, (rest, keywords), |name| {
                    named_param(sig.def.expect("a call of a function with a def"), name)
                }),
            };
            if let Some(rest) = rest.filter(|rest| param == Some(*rest)) {
                let item = value(i, arg.value())?;
                let item = match spread {
                    true => item,
                    false => self
                        .coerce_item(item, self.copy_item(self.rest_class(sig, rest)))
                        .ok_or_else(|| unsupported(arg.value(), "an argument of this type"))?,
                };
                items.push(item);
                continue;
            }
            if let Some(rest) = rest.filter(|_| !items.is_empty()) {
                push_rest(&mut order, rest, &mut args, take(&mut items));
            }
            if let (Some(keywords), ast::ArgOrKeyword::Keyword(keyword)) = (keywords, arg)
                && param == Some(keywords)
            {
                let class = self.keywords_class(sig, keywords);
                let (_, key_rep, value_rep) = self.dict_setitem(class);
                let name = keyword
                    .arg
                    .as_ref()
                    .expect("a keyword argument with a name");
                let name = self.coerce(Expr::Str(name.to_string()), key_rep);
                let value = self.coerce_item(value(i, arg.value())?, value_rep);
                let (Some(name), Some(value)) = (name, value) else {
                    return Err(unsupported(arg.value(), "an argument of this type"));
                };
                names.push(name);
                values.push(match pure {
                    true => value,
                    false => self.kept(&mut held, value),
                });
                continue;
            }
            let slot = param
                .and_then(|param| Some((order.get_mut(param)?, sig.params.get(param)?)))
                .filter(|(slot, _)| slot.is_none());
            let Some((slot, rep)) = slot else {
                return Err(unsupported(call, "a call with these arguments"));
            };
            let lowered = self
                .coerce(value(i, arg.value())?, *rep)
                .ok_or_else(|| unsupported(arg.value(), "an argument of this type"))?;
            *slot = Some(u32::try_from(args.len()).expect("fewer than 2^32 arguments"));
            args.push(Expr::block(take(&mut held), lowered));
        }
        // The `def` gives each default its value, and a call that finds the
        // function comes after the `def`.
        for (param, (fill, rep)) in sig.fills.iter().zip(&sig.params).enumerate() {
            if order.get(param).is_some_and(Option::is_some) {
                continue;
            }
            let value = match fill {
                Fill::Required => continue,
                Fill::Default(_) => fill.load(*rep).expect("a default"),
                Fill::Literal(_) => self.literal_default(sig, param),
                Fill::Rest => {
                    push_rest(&mut order, param, &mut args, take(&mut items));
                    continue;
                }
                Fill::Keywords => {
                    let class = self.keywords_class(sig, param);
                    let pairs = (take(&mut names), take(&mut values));
                    let dict = self.dict_done(class, pairs, self.site(call.range()));
                    Expr::block(take(&mut held), dict)
                }
            };
            push_arg(&mut order, param, &mut args, value);
        }
        let order: Vec<u32> = order
            .into_iter()
            .collect::<Option<_>>()
            .ok_or_else(|| unsupported(call, "a call with these arguments"))?;
        // Each parameter but `*args` takes one argument, and the arguments
        // of `*args` sit together from the place of the first.
        let rest = rest.map(|rest| {
            let first = *order.get(rest).expect("a place for *args") as usize;
            (rest, first..first + args.len() + 1 - sig.params.len())
        });
        Ok((args, order, rest))
    }

    /// `call` of `func`, a function with `*args` of `sig`, through the copy
    /// of the function for the reps of the arguments of `*args`, or through
    /// the function itself when each of them is uniform.
    fn rest_copy_call(
        &self,
        call: &ast::ExprCall,
        func: FuncId,
        sig: &Sig<'a, 'db>,
        bindings: Option<&[ArgBinding]>,
    ) -> Result<Expr, Error> {
        let value = |_, arg: &ast::Expr| self.expr(arg);
        let (args, order, rest) = self.each_argument(call, sig, bindings, &value, false, true)?;
        let rest = rest.expect("a function with *args");
        let value = self.call_with_rest(call, (&|| Ok(func), sig), (args, order), rest)?;
        self.call_result(call, value, sig.def.map(|def| (sig.unit.model, def)))
    }

    /// The call of the function of `sig`, which `func` gives, with `args`,
    /// where `order` gives the place of the argument of each parameter, and
    /// the arguments of `range` go to `*args`, the parameter `rest`. The
    /// call goes to the copy of the function for the reps of the arguments
    /// of `*args`, or to the function itself with the tuple of them when
    /// the option is off or each of them is uniform.
    pub(super) fn call_with_rest(
        &self,
        call: &ast::ExprCall,
        (func, sig): (&dyn Fn() -> Result<FuncId, Error>, &Sig<'a, 'db>),
        (args, order): (Vec<Expr>, Vec<u32>),
        (rest, range): (usize, Range<usize>),
    ) -> Result<Expr, Error> {
        // `None` has no value of the wasm for a parameter of its own.
        let args: Vec<Expr> = (args.into_iter().enumerate())
            .map(|(i, arg)| match arg.rep() {
                Rep::None if range.contains(&i) => {
                    self.coerce(arg, Rep::Uniform).expect("a uniform None")
                }
                _ => arg,
            })
            .collect();
        let reps: Vec<Rep> = (args.get(range.clone()).unwrap_or_default().iter())
            .map(Expr::rep)
            .collect();
        // A copy has a parameter for each argument, and a function of the
        // wasm has at most 1000 of them.
        let (func, args, order) = if !self.options.copy_varargs
            || args.len() > super::MAX_PARAMS
            || reps.iter().all(|rep| *rep == Rep::Uniform)
        {
            // The rep of `*args` comes from the function itself, since a
            // signature of a copy may leave it out.
            let func = func()?;
            let class = self.rest_class(self.funcs.borrow().get(func), rest);
            let item = self.copy_item(class);
            let mut args = args;
            for arg in args.get_mut(range.clone()).unwrap_or_default() {
                let value = std::mem::replace(arg, Expr::None);
                *arg = self
                    .coerce_item(value, item)
                    .ok_or_else(|| unsupported(call, "an argument of this type"))?;
            }
            let (args, order) = collapse_rest(args, order, rest, range, |items| {
                self.copy_of_items(class, items)
            });
            (func, args, order)
        } else {
            let order = expand_rest(&order, rest, range);
            (self.rest_copy(sig, rest, reps), args, order)
        };
        let order = in_place(order, args.len());
        Ok(Expr::Call {
            func,
            args,
            order,
            rep: sig.ret,
            site: self.call_site(func, call),
            check: None,
        })
    }

    /// The copy of the function of `sig`, whose parameter `rest` is
    /// `*args`, with a parameter of each of `reps` in place of `*args`.
    fn rest_copy(&self, sig: &Sig<'a, 'db>, rest: usize, reps: Vec<Rep>) -> FuncId {
        let def = sig.def.expect("a function with a def");
        let key = (sig.unit.file, def.range, reps);
        if let Some(copy) = self.rest_copies.borrow().get(&key) {
            return *copy;
        }
        let reps = &key.2;
        let mut copy = sig.clone();
        copy.params.splice(rest..=rest, reps.iter().copied());
        copy.fills
            .splice(rest..=rest, reps.iter().map(|_| Fill::Required));
        copy.doctest = None;
        copy.rest_items = Some((rest, reps.len()));
        // The copy goes to the queue of the functions, and to the cache
        // before its body, which may call it.
        let id = self.funcs.borrow_mut().add_generated(copy, true);
        self.rest_copies.borrow_mut().insert(key, id);
        id
    }

    /// Returns `true` if a call of `sig` may go through a copy of the
    /// function for the reps of the arguments of its `*args`, `false`
    /// otherwise. The copy is for a function of the module or of the
    /// prelude whose `*args` holds uniform values.
    fn copies_rest(&self, sig: &Sig<'a, '_>) -> bool {
        self.options.copy_varargs
            && sig.def.is_some()
            && sig.cls.is_none()
            && sig.rest_items.is_none()
            && sig
                .rest()
                .is_some_and(|rest| self.copy_item(self.rest_class(sig, rest)) == Rep::Uniform)
    }

    /// The class of the tuple of `*args`, the parameter `rest` of `sig`.
    pub(super) fn rest_class(&self, sig: &Sig<'a, '_>, rest: usize) -> ClassId {
        sig.params
            .get(rest)
            .and_then(|rep| self.tuple_copy(*rep))
            .expect("*args holds a tuple")
    }

    /// The class of the `dict` of `**kwargs`, the parameter `keywords` of
    /// `sig`.
    fn keywords_class(&self, sig: &Sig<'a, '_>, keywords: usize) -> ClassId {
        sig.params
            .get(keywords)
            .and_then(|rep| rep.class())
            .filter(|class| self.is_copy(*class, PreludeClass::Dict))
            .expect("**kwargs holds a dict")
    }

    /// The value of the literal default of the parameter `param` of `sig`,
    /// a function of the prelude.
    pub(super) fn literal_default(&self, sig: &Sig<'a, '_>, param: usize) -> Expr {
        let def = sig.def.expect("a function of the prelude with a def");
        let rep = *sig.params.get(param).expect("a parameter of the function");
        let Some(Fill::Literal(index)) = sig.fills.get(param) else {
            unreachable!("a parameter with a literal default")
        };
        params_of(def)
            .nth(*index)
            .and_then(|param| super::prelude::literal(param.default()?))
            .and_then(|value| self.coerce(value, rep))
            .expect("a literal default of the rep of its parameter")
    }
}

/// The place of the parameter of `def` that takes an argument by `name`.
pub(super) fn named_param(def: &ast::StmtFunctionDef, name: &str) -> Option<usize> {
    params_of(def).position(|param| param.kind.takes_name() && param.name().as_str() == name)
}

/// The place of the parameter that takes an argument by `name`, when it is
/// the same in each of `defs`, and `None` otherwise.
fn same_place(defs: &[&ast::StmtFunctionDef], name: &str) -> Option<usize> {
    let mut places = defs.iter().map(|def| named_param(def, name));
    let first = places.next()??;
    places.all(|place| place == Some(first)).then_some(first)
}

/// The one positional argument of `call`, which has no keyword argument.
pub(super) fn one_arg<'c>(call: &'c ast::ExprCall, what: &str) -> Result<&'c ast::Expr, Error> {
    match (&*call.arguments.args, &*call.arguments.keywords) {
        ([arg], []) => Ok(arg),
        _ => Err(unsupported(call, what)),
    }
}

/// The arguments of a call, the place among them of the argument of each
/// parameter, and the parameter of `*args` with the range of its arguments.
type EachArgument = (Vec<Expr>, Vec<u32>, Option<(usize, Range<usize>)>);

/// Pushes `items`, the arguments of `*args`, the parameter `rest`, and
/// gives `rest` the place of the first of them.
fn push_rest(order: &mut [Option<u32>], rest: usize, args: &mut Vec<Expr>, items: Vec<Expr>) {
    if let Some(slot) = order.get_mut(rest) {
        *slot = Some(u32::try_from(args.len()).expect("fewer than 2^32 arguments"));
    }
    args.extend(items);
}

/// `order`, the place of the argument of each parameter, with a place for
/// each of the arguments of `range` in place of the one of `rest`.
fn expand_rest(order: &[u32], rest: usize, range: Range<usize>) -> Vec<u32> {
    let range = range.map(|i| u32::try_from(i).expect("fewer than 2^32 arguments"));
    (order.iter().enumerate())
        .flat_map(|(param, place)| match param == rest {
            true => range.clone().collect::<Vec<_>>(),
            false => vec![*place],
        })
        .collect()
}

/// `args` and `order`, with the arguments of `range`, which `*args`, the
/// parameter `rest`, takes, in one argument that `tuple` makes of them.
fn collapse_rest(
    mut args: Vec<Expr>,
    order: Vec<u32>,
    rest: usize,
    range: Range<usize>,
    tuple: impl FnOnce(Vec<Expr>) -> Expr,
) -> (Vec<Expr>, Vec<u32>) {
    let first = range.start;
    let count = range.len();
    let items: Vec<Expr> = args.splice(range, []).collect();
    args.insert(first, tuple(items));
    let order = (order.into_iter().enumerate())
        .map(
            |(param, place)| match param != rest && place as usize >= first {
                true => place + 1 - u32::try_from(count).expect("fewer than 2^32 arguments"),
                false => place,
            },
        )
        .collect();
    (args, order)
}

/// `order`, or `None` when each parameter takes the argument in its place
/// among `len` arguments.
pub(super) fn in_place(order: Vec<u32>, len: usize) -> Option<Vec<u32>> {
    let in_place = order.iter().map(|arg| *arg as usize).eq(0..len);
    (!in_place).then_some(order)
}

/// Pushes `value`, the argument of the parameter `param`, to `args`, and
/// its place to `order`.
pub(super) fn push_arg(order: &mut [Option<u32>], param: usize, args: &mut Vec<Expr>, value: Expr) {
    if let Some(slot) = order.get_mut(param) {
        *slot = Some(u32::try_from(args.len()).expect("fewer than 2^32 arguments"));
    }
    args.push(value);
}
