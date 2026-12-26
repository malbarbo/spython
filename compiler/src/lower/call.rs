//! Calls of the functions of the module and of the builtins.

use std::mem::take;
use std::ops::Range;

use super::shapes::{
    ArgBinding, CallTarget, Shape, call_bindings, call_target, expr_shape, function_info,
    slot_shape,
};
use ruff_db::files::File;
use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange};
use ty_module_resolver::{KnownModule, Module, file_to_module};
use ty_python_semantic::types::KnownClass;
use ty_python_semantic::{Db, SemanticModel};

use super::binding::unpacks;
use super::class::{MethodKind, generated_call, param};
use super::expr::float_value;
use super::iterators::builtin_collection;
use super::resolve::{Named, TypeForm};
use super::structural::Method;
use super::{Fill, Lowering, Sig, Unit, bound_param, params_of, read, read_held, unsupported};
use crate::Error;
use crate::cpython::{ALIAS_CALL_FRAME, Class};
use crate::ir::{
    Binding, Check, ClassId, CmpOp, Expr, FuncId, LogicOp, MinMaxOp, Place, Rep, Site, Stmt, VarId,
};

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
                    if call.func.is_name_expr() && self.scope.borrow().is_none() =>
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
        let values = call
            .arguments
            .iter_source_order()
            .map(|arg| self.expr(arg.value()))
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
    fn each_argument(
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
    fn call_with_rest(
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
            .filter(|class| self.is_copy(*class, "dict", "Dict"))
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

    /// `call` of `print`, a call of the `print` of the prelude. The `file`
    /// of a call is `None` alone, since the module has no other file to
    /// write to.
    pub(super) fn print(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        for keyword in &call.arguments.keywords {
            match keyword.arg.as_ref().map(|name| name.as_str()) {
                None => return Err(unsupported(keyword, "print with **")),
                Some("file") if !keyword.value.is_none_literal_expr() => {
                    return Err(unsupported(keyword, "print to a file"));
                }
                _ => {}
            }
        }
        // The `print` of the prelude itself is for a call that does not
        // go to a copy, and the module has it only for such a call.
        let func = || Ok((self.prelude_named("builtins", "print")?).expect("print in the prelude"));
        let sig = self.prelude_sig("builtins", "print")?;
        if call.arguments.args.iter().any(ast::Expr::is_starred_expr) {
            return self.print_unpacked(call, func()?, &sig);
        }
        // Without a `*xs`, the arguments by place come before the ones by
        // name.
        let value = |i: usize, arg: &ast::Expr| match i < call.arguments.args.len() {
            true => self.printed(arg, call),
            false => self.expr(arg),
        };
        let (args, order, rest) = self.each_argument(call, &sig, None, &value, false, true)?;
        let rest = rest.expect("print with *values");
        self.call_with_rest(call, (&func, &sig), (args, order), rest)
    }

    /// `call` of `print` with a `*xs`, through `func`, the `print` of the
    /// prelude, of `sig`, with the tuple of the arguments by place. A lone
    /// `*xs` makes its tuple after the arguments by name, as in CPython.
    fn print_unpacked(
        &self,
        call: &ast::ExprCall,
        func: FuncId,
        sig: &Sig<'a, 'db>,
    ) -> Result<Expr, Error> {
        let site = self.site(call.range());
        for arg in &call.arguments.args {
            let shape = match arg {
                ast::Expr::Starred(starred) => {
                    self.refuse_function_repr(&starred.value, call.range(), false)?;
                    // The tuple of an item may be of another class than the
                    // one of its type, as the ones that `zip` gives, and the
                    // classes of a union have every class of a tuple.
                    let item = self.iterated_shape(&starred.value);
                    Some(item.map_or(Shape::Any, |item| Shape::Union(vec![item])))
                }
                arg => self.refuse_function_repr(arg, call.range(), false)?,
            };
            for class in self.str_classes_in(shape) {
                self.class_conversion(class, false);
            }
        }
        let def = sig.def.expect("print with a def");
        let mut stmts = Vec::new();
        let (positional, values) =
            self.arguments_by_place(call, &mut stmts, site, &mut |stmts| {
                let mut values: Vec<Option<Expr>> = sig.params.iter().map(|_| None).collect();
                for keyword in &call.arguments.keywords {
                    let name = keyword
                        .arg
                        .as_ref()
                        .expect("a keyword argument with a name");
                    let slot = named_param(def, name)
                        .and_then(|param| Some((values.get_mut(param)?, sig.params.get(param)?)));
                    let Some((slot, rep)) = slot.filter(|(slot, _)| slot.is_none()) else {
                        return Err(unsupported(call, "a call with these arguments"));
                    };
                    let value = self.expr(&keyword.value)?;
                    let value = (self.coerce(value, *rep))
                        .ok_or_else(|| unsupported(&keyword.value, "an argument of this type"))?;
                    *slot = Some(read(self.hold(stmts, value)));
                }
                Ok(values)
            })?;
        let tuple = self.module_call(call, "tuple", "list_tuple", vec![positional])?;
        let rep = *sig.params.first().expect("*values");
        let tuple = (self.coerce(tuple, rep))
            .ok_or_else(|| unsupported(call, "an argument of this type"))?;
        let args = std::iter::once(tuple)
            .chain(
                (values.into_iter().enumerate().skip(1)).map(|(param, value)| {
                    value.unwrap_or_else(|| self.literal_default(sig, param))
                }),
            )
            .collect();
        let value = Expr::Call {
            func,
            args,
            order: None,
            rep: sig.ret,
            site: self.call_site(func, call),
            check: None,
        };
        Ok(Expr::block(stmts, value))
    }

    /// The value of `arg`, an argument by place of `call` of `print`. The
    /// write of an object calls the `str` of its class.
    fn printed(&self, arg: &ast::Expr, call: &ast::ExprCall) -> Result<Expr, Error> {
        let value = self.as_seen(self.expr(arg)?);
        match value.rep() {
            Rep::Object(class) | Rep::ObjectOrNone(class) => {
                self.refuse_function_repr(arg, call.range(), false)?;
                if self.list_class(value.rep()).is_some() {
                    self.list_repr_func(value.rep())?;
                }
                self.class_conversion(class, false);
            }
            Rep::Uniform => {
                let shape = self.uniform_shape(arg, call.range())?;
                for class in self.str_classes_in(shape) {
                    self.class_conversion(class, false);
                }
            }
            // CPython writes the address of the function too, which
            // changes from one run to the next.
            Rep::Func(_) => {
                if !self.is_builtin_func(arg) {
                    return Err(unsupported(arg, "print of a function"));
                }
                return self.repr_at(value, self.site(call.range()));
            }
            _ => {}
        }
        Ok(value)
    }

    /// `len` of one `str` or one object.
    pub(super) fn len(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let ([arg], []) = (&*call.arguments.args, &*call.arguments.keywords) else {
            return Err(unsupported(call, "this call of len"));
        };
        let operand = self.expr(arg)?;
        if let Some(class) = self.tuple_object(operand.rep()) {
            return Ok(self.tuple_len(operand, class));
        }
        if self.flag_of(arg).is_some() {
            return self.flag_len(call, (operand, arg));
        }
        if operand.rep().class().is_some() {
            return self.special_len(call, operand);
        }
        if operand.rep() == Rep::Uniform
            && let Some(structure) = self.structure(arg)
            && structure.kind.has_len()
        {
            let site = self.site(call.range());
            let call = (operand, Vec::new());
            let len = (Rep::Int, None);
            return Ok(self.structural_method((arg, structure), Method::Len, call, len, site));
        }
        if operand.rep() != Rep::Str {
            return Err(unsupported(arg, "len of this type"));
        }
        Ok(Expr::Len {
            operand: Box::new(operand),
            site: self.site(call.range()),
        })
    }

    /// `abs` of one number, where a `bool` counts as an `int`, or of an
    /// object, which calls `__abs__`.
    pub(super) fn abs(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let arg = one_arg(call, "this call of abs")?;
        let operand = self.expr(arg)?;
        match operand.rep() {
            Rep::Float => Ok(Expr::FloatAbs(Box::new(operand))),
            Rep::Int | Rep::Bool => Ok(Expr::IntAbs {
                operand: Box::new(self.int_value(operand, arg)?),
                site: self.site(call.range()),
            }),
            Rep::Uniform if self.is_number_union(arg) => {
                self.prelude_call(call, "number", "absolute", vec![operand])
            }
            Rep::Object(_) => self.special_unary(call, "__abs__", operand),
            Rep::Str
            | Rep::None
            | Rep::StrOrNone
            | Rep::Uniform
            | Rep::ObjectOrNone(_)
            | Rep::Array(_)
            | Rep::I64
            | Rep::I32
            | Rep::Func(_) => Err(unsupported(arg, "abs of this type")),
        }
    }

    /// `hash` of a value, as CPython gives it. CPython raises `TypeError`
    /// for a value without a `hash`, and the compiler refuses its type, as
    /// it does for a key of a `dict`.
    pub(super) fn hash(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let arg = one_arg(call, "this call of hash")?;
        if !expr_shape(self.model(), arg).is_some_and(|shape| self.hashable(&shape)) {
            return Err(unsupported(arg, "hash of this type"));
        }
        let value = self.expr(arg)?;
        let site = self.site(call.range());
        Ok(Expr::MachineInt {
            value: Box::new(self.hash_value(arg, value, site)?),
            site,
        })
    }

    /// `type(x)`, the class of `x` as a value.
    pub(super) fn type_call(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let arg = one_arg(call, "this call of type")?;
        let value = self.expr(arg)?;
        let result = expr_shape(self.model(), call);
        self.type_of(value, arg, result, self.site(call.range()))
    }

    /// `object()`, a new object that is equal to itself alone.
    pub(super) fn object_call(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        if !call.arguments.is_empty() {
            return Err(unsupported(call, "this call of object"));
        }
        let class = self.prelude_class_named("type", "Object");
        Ok(self.new_copy(class, Vec::new(), self.site(call.range())))
    }

    /// `min` or `max` of two or more values. Values of two types, as an
    /// `int` and a `bool`, go to the prelude in the uniform value, so the
    /// result keeps its type.
    pub(super) fn min_max(&self, call: &ast::ExprCall, op: MinMaxOp) -> Result<Expr, Error> {
        if !call.arguments.keywords.is_empty() {
            return self.min_max_named(call, op);
        }
        let [first, rest @ ..] = &*call.arguments.args else {
            return Err(unsupported(call, "min or max of an iterable"));
        };
        if rest.is_empty() {
            return self.min_max_of(call, first, op);
        }
        let first = self.expr(first)?;
        let rep = first.rep();
        let mut args = vec![first];
        for arg in rest {
            args.push(self.expr(arg)?);
        }
        // The prelude compares the values that are not numbers or `str`s,
        // and values of two types.
        if !matches!(rep, Rep::Int | Rep::Bool | Rep::Float | Rep::Str)
            || args.iter().any(|arg| arg.rep() != rep)
        {
            return self.min_max_values(call, op, args);
        }
        Ok(Expr::MinMax { op, args })
    }

    /// `pow(a, b)`, which is `a ** b`, and `pow(a, b, m)` of three `int`s,
    /// which the prelude defines.
    pub(super) fn pow(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let (base, exp) = match (&*call.arguments.args, &*call.arguments.keywords) {
            ([base, exp] | [base, exp, ast::Expr::NoneLiteral(_)], []) => (base, exp),
            ([base, exp, modulus], []) => {
                let args = [base, exp, modulus]
                    .into_iter()
                    .map(|arg| self.int_operand(arg))
                    .collect::<Result<_, _>>()?;
                return self.prelude_call(call, "int", "power_mod", args);
            }
            _ => return Err(unsupported(call, "this call of pow")),
        };
        let left = self.expr(base)?;
        let right = self.expr(exp)?;
        self.binary(
            call,
            (ast::Operator::Pow, false),
            (left, base),
            (right, exp),
        )
    }

    /// `divmod(a, b)` of two numbers, two `int`s, where a `bool` counts as
    /// an `int`, or two `float`s when one of them is a `float`.
    pub(super) fn divmod(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let ([a, b], []) = (&*call.arguments.args, &*call.arguments.keywords) else {
            return Err(unsupported(call, "this call of divmod"));
        };
        let (left, right) = (self.expr(a)?, self.expr(b)?);
        // A uniform number gives an arm for each of its types.
        self.split_operands(call, [(left, a), (right, b)], &|[left, right]| {
            self.divmod_of(call, (left, a), (right, b))
        })
    }

    /// `divmod(left, right)` of `call` for two numbers of one type each.
    fn divmod_of(
        &self,
        call: &ast::ExprCall,
        (left, a): (Expr, &ast::Expr),
        (right, b): (Expr, &ast::Expr),
    ) -> Result<Expr, Error> {
        let int = |rep| matches!(rep, Rep::Int | Rep::Bool);
        let number = |rep| int(rep) || rep == Rep::Float;
        let (module, args) = match (left.rep(), right.rep()) {
            (l, r) if int(l) && int(r) => (
                "int",
                vec![self.int_value(left, a)?, self.int_value(right, b)?],
            ),
            (l, r) if number(l) && number(r) => {
                ("float", vec![float_value(left, a)?, float_value(right, b)?])
            }
            _ => return Err(unsupported(call, "divmod of these types")),
        };
        self.prelude_call(call, module, "divmod_of", args)
    }

    /// `round(x)` or `round(x, None)` of a number, which gives an `int`,
    /// and `round(x, n)`, which keeps the type of `x`. Only the literal
    /// `None` stands for the missing number of digits.
    pub(super) fn round(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let (arg, digits) = match (&*call.arguments.args, &*call.arguments.keywords) {
            ([arg] | [arg, ast::Expr::NoneLiteral(_)], []) => (arg, None),
            ([arg, digits], []) => (arg, Some(digits)),
            _ => return Err(unsupported(call, "this call of round")),
        };
        let operand = self.expr(arg)?;
        let site = self.site(call.range());
        match (operand.rep(), digits) {
            (Rep::Object(_), digits) => self.special_round(call, operand, digits),
            (Rep::Int | Rep::Bool, None) => self.int_value(operand, arg),
            (Rep::Int | Rep::Bool, Some(digits)) => Ok(Expr::IntRound {
                operand: Box::new(self.int_value(operand, arg)?),
                digits: Box::new(self.digits(digits)?),
                site,
            }),
            (Rep::Float, Some(digits)) => Ok(Expr::FloatRoundDigits {
                operand: Box::new(operand),
                digits: Box::new(self.digits(digits)?),
                site,
            }),
            (Rep::Float, None) => Ok(Expr::FloatAsInt {
                operand: Box::new(Expr::FloatRound(Box::new(operand))),
                site,
            }),
            (Rep::Uniform, None) if self.is_number_union(arg) => {
                self.prelude_call(call, "number", "rounded", vec![operand])
            }
            (Rep::Uniform, Some(digits)) if self.is_number_union(arg) => {
                let digits = self.digits(digits)?;
                self.prelude_call(call, "number", "rounded_to", vec![operand, digits])
            }
            (
                Rep::Str
                | Rep::None
                | Rep::StrOrNone
                | Rep::Uniform
                | Rep::ObjectOrNone(_)
                | Rep::Array(_)
                | Rep::I64
                | Rep::I32
                | Rep::Func(_),
                _,
            ) => Err(unsupported(arg, "round of this type")),
        }
    }

    /// `round(x)` or `round(x, digits)` of `call`, where `object` is the
    /// value of `x`, which calls the `__round__` of the class of the object
    /// without an argument, or with `digits`. CPython passes `digits` to
    /// the method as it is, so it has to be an `int`.
    fn special_round(
        &self,
        call: &ast::ExprCall,
        object: Expr,
        digits: Option<&ast::Expr>,
    ) -> Result<Expr, Error> {
        let class = object.rep().class().expect("an object");
        let method = self
            .method(class, "__round__")
            .ok_or_else(|| unsupported(call, "round of this type"))?;
        let mut args = vec![object];
        if let Some(digits) = digits {
            let value = self.expr(digits)?;
            if !matches!(value.rep(), Rep::Int | Rep::Bool) && !self.is_int_only(digits) {
                return Err(unsupported(digits, "round to this number of digits"));
            }
            args.push(value);
        }
        let model = self.funcs.borrow().get(method.func()).unit.model;
        let params: Vec<usize> = (0..args.len()).collect();
        let value = self.call_special(call, "__round__", args, (&params, &[]))?;
        self.call_result(call, value, Some((model, method.def)))
    }

    /// The number of digits of `round`, an `int`, a `bool`, an object of a
    /// class with `__index__` or a value of a protocol.
    fn digits(&self, digits: &ast::Expr) -> Result<Expr, Error> {
        let lowered = self.expr(digits)?;
        match lowered.rep() {
            Rep::Int | Rep::Bool => self.int_value(lowered, digits),
            Rep::Uniform if self.is_int_only(digits) || self.protocol_of(digits).is_some() => {
                self.int_value(lowered, digits)
            }
            rep if self.indexes(rep) => self.int_value(lowered, digits),
            Rep::Float
            | Rep::Str
            | Rep::None
            | Rep::StrOrNone
            | Rep::Uniform
            | Rep::Object(_)
            | Rep::ObjectOrNone(_)
            | Rep::Array(_)
            | Rep::I64
            | Rep::I32
            | Rep::Func(_) => Err(unsupported(digits, "round to this number of digits")),
        }
    }

    /// `bool()`, which is `False`, or `bool(x)`, which is the truth of `x`.
    pub(super) fn bool(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        match (&*call.arguments.args, &*call.arguments.keywords) {
            ([], []) => Ok(Expr::Bool(false)),
            ([arg], []) => self.value_truth(arg, call),
            _ => Err(unsupported(call, "this call of bool")),
        }
    }

    /// `isinstance(x, t)` of a class of the program, or of `int`, `float`,
    /// `bool`, `str`, `list`, `dict`, `set`, `tuple` or `object`, or of a
    /// tuple of them in the text, as `isinstance(x, (int, float))`.
    pub(super) fn isinstance(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let ([value, class], []) = (&*call.arguments.args, &*call.arguments.keywords) else {
            return Err(unsupported(call, "this call of isinstance"));
        };
        let lowered = self.expr(value)?;
        if !class.is_tuple_expr() {
            return self.instance_test(call, value, lowered, class);
        }
        // The tuple runs whole, with the check of each name of a class,
        // before the first test, so each test runs, and in order.
        let mut stmts = Vec::new();
        let held = self.hold_value(&mut stmts, lowered);
        let mut tests = Vec::new();
        for class in classes_in(class) {
            let held = read_held(held);
            let test = self.instance_test(call, value, held, class)?;
            tests.push(read(self.hold(&mut stmts, test)));
        }
        let value = tests
            .into_iter()
            .reduce(|any, test| Expr::logic(LogicOp::Or, any, test))
            .unwrap_or(Expr::Bool(false));
        Ok(Expr::Block {
            stmts,
            value: Box::new(value),
        })
    }

    /// `issubclass(b, a)`, where `b` is a class or an object of a class of
    /// the program and `a` is a class of the program or `object`.
    pub(super) fn issubclass(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let ([b, a], []) = (&*call.arguments.args, &*call.arguments.keywords) else {
            return Err(unsupported(call, "this call of issubclass"));
        };
        // Two names of classes give the answer without their values.
        if let (Some(b_class), Some(a_class)) = (self.class_named(b), self.class_named(a)) {
            let value = Expr::Bool(self.descends(b_class, a_class));
            let value = self.after(Binding::Class(a_class), a, value)?;
            return self.after(Binding::Class(b_class), b, value);
        }
        let b_value = self.expr(b)?;
        let Rep::Object(b_class) = b_value.rep() else {
            return Err(unsupported(b, "issubclass of this class"));
        };
        if !self.is_type_copy(b_class) {
            return self.issubclass_of_object(call, b_value, a);
        }
        if let Some(Shape::Class(id)) = expr_shape(self.model(), a)
            && self.is_object(&id)
        {
            return Ok(Expr::after(b_value, Expr::Bool(true)));
        }
        if self.class_value_of(a).is_none() {
            return Err(unsupported(a, "issubclass with this class"));
        }
        let a = self.expr(a)?;
        self.prelude_call(call, "type", "is_subclass", vec![b_value, a])
    }

    /// `issubclass(b, a)`, where `object` is the value of `b`, an object
    /// of a class of the program, which no class is, and raises
    /// `TypeError`. The checker takes it after `isinstance(b, type)`, which
    /// gives `False` first.
    fn issubclass_of_object(
        &self,
        call: &ast::ExprCall,
        object: Expr,
        a: &ast::Expr,
    ) -> Result<Expr, Error> {
        if self.class_value_of(a).is_none() {
            return Err(unsupported(a, "issubclass with this class"));
        }
        let stmts = vec![
            Stmt::Expr(object),
            Stmt::Expr(self.expr(a)?),
            self.raise_stmt(
                Class::TypeError,
                Some(Expr::Str("issubclass() arg 1 must be a class".to_owned())),
                self.site(call.range()),
            ),
        ];
        Ok(Expr::block(stmts, Expr::Bool(false)))
    }

    /// `isinstance(x, class)`, where `lowered` is the value of `x` at
    /// `value`, and `class` is no tuple.
    fn instance_test(
        &self,
        call: &ast::ExprCall,
        value: &ast::Expr,
        lowered: Expr,
        class: &ast::Expr,
    ) -> Result<Expr, Error> {
        if let ast::Expr::Attribute(attr) = class
            && self.class_named(class).is_some()
        {
            // The read of the module runs after the value.
            let mut stmts = Vec::new();
            let held = self.hold_value(&mut stmts, lowered);
            let test = self.instance_test_of(call, value, read_held(held), class)?;
            return Ok(Expr::block(stmts, self.after_module(&attr.value, test)?));
        }
        if let Some(Shape::Class(id)) = expr_shape(self.model(), class)
            && is_builtins(self.model().db(), id.file)
        {
            let reads = self.alias_check(class)?;
            if !reads.is_empty() {
                let mut stmts = Vec::new();
                let held = self.hold_value(&mut stmts, lowered);
                stmts.extend(reads);
                let test = self.instance_test_of(call, value, read_held(held), class)?;
                return Ok(Expr::block(stmts, test));
            }
        }
        self.instance_test_of(call, value, lowered, class)
    }

    /// [`Self::instance_test`] without the read of the module of `class` or
    /// of the alias of a builtin.
    fn instance_test_of(
        &self,
        call: &ast::ExprCall,
        value: &ast::Expr,
        lowered: Expr,
        class: &ast::Expr,
    ) -> Result<Expr, Error> {
        // The class `str` as a function is an adapter that holds the class.
        let is_type = matches!(expr_shape(self.model(), class),
            Some(Shape::Class(id)) if id.known == Some(KnownClass::Type));
        let lowered = match lowered.rep() {
            Rep::Uniform | Rep::Func(_) if is_type => Expr::Unwrap(Box::new(self.uniform(lowered))),
            _ => lowered,
        };
        let from = lowered.rep();
        // A name of a class tests its class without its value, as a
        // builtin class does.
        let builtin = matches!(expr_shape(self.model(), class),
            Some(Shape::Class(id)) if is_builtins(self.model().db(), id.file));
        let named = builtin || self.class_named(class).is_some();
        if !named && self.class_value_of(class).is_some() {
            let x = (self.coerce(lowered, Rep::Uniform))
                .ok_or_else(|| unsupported(value, "isinstance of this type"))?;
            let c = self.expr(class)?;
            return self.prelude_call(call, "type", "is_instance", vec![x, c]);
        }
        let Some(Shape::Class(id)) = expr_shape(self.model(), class) else {
            return Err(unsupported(class, "isinstance with this class"));
        };
        let (rep, check) = if is_builtins(self.model().db(), id.file) {
            let rep = match id.name.as_str() {
                "object" => Some(from),
                // A `bool` is an `int`, which a value narrowed to `int`
                // would no longer write as `True`.
                "int" if self.is_object_shape(value) => {
                    return Err(unsupported(call, "isinstance of an object with int"));
                }
                "int" => instance_of(from, Rep::Int, &[Rep::Bool]),
                "float" => instance_of(from, Rep::Float, &[]),
                "bool" => instance_of(from, Rep::Bool, &[]),
                "str" => instance_of(from, Rep::Str, &[]),
                // No class of the program descends from `type`.
                "type" => self.instance_rep(from, self.type_class()),
                "tuple" if from == Rep::Uniform => return Ok(self.tuple_test(lowered)),
                "tuple" => (from.class())
                    .filter(|class| self.is_tuple_like(*class))
                    .map(Rep::Object),
                name if let Some((module, generic)) = builtin_collection(name) => {
                    let unit = self
                        .prelude_unit(module)
                        .ok_or_else(|| unsupported(class, "isinstance with this class"))?;
                    self.copy_instance_rep(from, unit, generic)
                }
                _ if let Some(copy) = self.exception_copy(&id) => self.instance_rep(from, copy),
                _ => return Err(unsupported(class, "isinstance with this class")),
            };
            (rep, None)
        } else if let Some(unit) = self.generic_unit(&id) {
            (self.copy_instance_rep(from, unit, &id.name), None)
        } else {
            let target = match class {
                ast::Expr::Name(_) => self.classes.borrow().ids.get(&id).copied(),
                _ => self.class_named(class),
            };
            let Some(target) = target else {
                return Err(unsupported(class, "isinstance with this class"));
            };
            let check = self.read_check(Binding::Class(target), class)?;
            if self.is_str_enum(target) {
                let site = self.site(call.range());
                return Ok(self.str_member_test(lowered, target, check, site));
            }
            (self.instance_rep(from, target), check)
        };
        Ok(Expr::IsInstance {
            value: Box::new(lowered),
            rep,
            check,
        })
    }

    /// `isinstance(x, class)`, where `lowered` is the value of `x` and
    /// `class` is a `StrEnum`, whose members are `str`s that the function of
    /// [`Self::str_member_of`] finds.
    fn str_member_test(
        &self,
        lowered: Expr,
        class: ClassId,
        check: Option<(Binding, Check)>,
        site: Site,
    ) -> Expr {
        let member = |value, check| Expr::IsInstance {
            value: Box::new(generated_call(
                self.str_member_of(class),
                vec![value],
                Rep::ObjectOrNone(class),
                site,
            )),
            rep: Some(Rep::Object(class)),
            check,
        };
        match lowered.rep() {
            Rep::Str => member(lowered, check),
            Rep::Uniform | Rep::StrOrNone => {
                let mut stmts = Vec::new();
                let held = self.hold_value(&mut stmts, lowered);
                let str = Expr::IsInstance {
                    value: Box::new(read_held(held)),
                    rep: Some(Rep::Str),
                    check,
                };
                let value = self.narrow(read_held(held), Rep::Str, site);
                Expr::block(stmts, Expr::logic(LogicOp::And, str, member(value, None)))
            }
            _ => Expr::IsInstance {
                value: Box::new(lowered),
                rep: None,
                check,
            },
        }
    }

    /// The rep of a value of `from` after `isinstance` finds an object of
    /// `target` in it. `None` when no value of `from` is an object of
    /// `target`.
    fn instance_rep(&self, from: Rep, target: ClassId) -> Option<Rep> {
        match from {
            Rep::Object(class) if self.descends(class, target) => Some(from),
            Rep::ObjectOrNone(class) if self.descends(class, target) => Some(Rep::Object(class)),
            Rep::Object(class) | Rep::ObjectOrNone(class) if self.descends(target, class) => {
                Some(Rep::Object(target))
            }
            Rep::Uniform => Some(Rep::Object(target)),
            _ => None,
        }
    }

    /// [`Self::instance_rep`] for the copy of the generic class `name` of
    /// `unit`, a module of the prelude. Only a uniform value creates the
    /// copy, since a value of another rep is an object of the copy only
    /// when the copy already exists.
    fn copy_instance_rep(&self, from: Rep, unit: &'a Unit<'a, 'db>, name: &str) -> Option<Rep> {
        let copy = if from == Rep::Uniform {
            self.prelude_class_of(unit, name)
        } else {
            from.class().and_then(|_| self.existing_copy(unit, name))
        };
        self.instance_rep(from, copy?)
    }

    /// Returns `true` if the checker gives `node` the type `object`, `false`
    /// otherwise.
    fn is_object_shape(&self, node: &ast::Expr) -> bool {
        matches!(expr_shape(self.model(), node), Some(Shape::Instance(class, _)) if self.is_object(&class))
    }

    /// `float()`, which is `0.0`, or `float(x)` of a number.
    pub(super) fn float(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        match (&*call.arguments.args, &*call.arguments.keywords) {
            ([], []) => Ok(Expr::Float(0.0)),
            ([arg], []) => {
                let lowered = self.expr(arg)?;
                match lowered.rep() {
                    Rep::Int | Rep::Bool | Rep::Float => float_value(lowered, arg),
                    Rep::Str => self.prelude_call(call, "float", "float_of_str", vec![lowered]),
                    Rep::Uniform if self.is_number_union(arg) => {
                        self.prelude_call(call, "number", "as_float", vec![lowered])
                    }
                    Rep::Object(_) => (self.float_of(lowered, arg))
                        .ok_or_else(|| unsupported(arg, "float of this type")),
                    Rep::None
                    | Rep::StrOrNone
                    | Rep::Uniform
                    | Rep::ObjectOrNone(_)
                    | Rep::Array(_)
                    | Rep::I64
                    | Rep::I32
                    | Rep::Func(_) => Err(unsupported(arg, "float of this type")),
                }
            }
            _ => Err(unsupported(call, "this call of float")),
        }
    }

    /// `str()`, which is `''`, or `str(x)` of a number or of a `str`.
    pub(super) fn str(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        match (&*call.arguments.args, &*call.arguments.keywords) {
            ([], []) => Ok(Expr::Str(String::new())),
            ([arg], []) => self.str_of(self.expr(arg)?, arg, call.range()),
            _ => Err(unsupported(call, "this call of str")),
        }
    }

    /// `repr(x)` of a value of any rep.
    pub(super) fn repr(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let arg = one_arg(call, "this call of repr")?;
        let lowered = self.expr(arg)?;
        self.repr_of(lowered, arg, call.range())
    }

    /// The `repr` of `lowered`, the value of `node`. The conversion covers
    /// `range`.
    pub(super) fn repr_of(
        &self,
        lowered: Expr,
        node: &ast::Expr,
        range: TextRange,
    ) -> Result<Expr, Error> {
        match lowered.rep() {
            Rep::Uniform => {
                self.uniform_shape(node, range)?;
            }
            Rep::Object(_) | Rep::ObjectOrNone(_) => {
                self.refuse_function_repr(node, range, true)?;
            }
            _ => {}
        }
        let site = self.site(range);
        let lowered = self.as_seen(lowered);
        if lowered.rep().func().is_some() && !self.is_builtin_func(node) {
            return Err(unsupported(&range, "the repr of a function"));
        }
        self.repr_at(lowered, site)
    }

    /// The type that the checker gives `node`, and an error for the `str`
    /// at `range` when the type holds a function, which CPython writes with
    /// its address. With `repr`, the conversion is the `repr`.
    pub(super) fn refuse_function_repr(
        &self,
        node: &ast::Expr,
        range: TextRange,
        repr: bool,
    ) -> Result<Option<Shape>, Error> {
        match expr_shape(self.model(), node) {
            Some(shape) if self.writes_function(&shape, repr) => {
                Err(unsupported(&range, "the repr of a function"))
            }
            shape => Ok(shape),
        }
    }

    /// Returns `true` if the `str` of a value of `shape` needs the `repr`
    /// of a function, `false` otherwise. With `repr`, the conversion is the
    /// `repr`. A container writes the `repr` of each item.
    fn writes_function(&self, shape: &Shape, repr: bool) -> bool {
        match shape {
            shape if self.builtin_func_in(shape).is_some() => false,
            Shape::Function(_) | Shape::BoundMethod(..) | Shape::Callable(..) => true,
            Shape::List(item) | Shape::Set(item) | Shape::TupleOf(item) => {
                self.writes_function(item, true)
            }
            Shape::Dict(key, value) => {
                self.writes_function(key, true) || self.writes_function(value, true)
            }
            Shape::Tuple(items) => items.iter().any(|item| self.writes_function(item, true)),
            Shape::Union(items) => items.iter().any(|item| self.writes_function(item, repr)),
            Shape::Instance(_, items) => {
                items.iter().any(|item| self.writes_function(item, true))
                    || (self.rep_of(Some(shape.clone())).and_then(Rep::class))
                        .is_some_and(|class| self.needs_function_repr(class, repr))
            }
            _ => false,
        }
    }

    /// The type that the checker gives `node`, a uniform value, and an
    /// error for the `repr` at `range` when the type is a function. The
    /// `repr` of a uniform value stops the program when it finds a
    /// function inside.
    pub(super) fn uniform_shape(
        &self,
        node: &ast::Expr,
        range: TextRange,
    ) -> Result<Option<Shape>, Error> {
        match expr_shape(self.model(), node) {
            Some(shape) if self.builtin_func_in(&shape).is_some() => Ok(Some(shape)),
            Some(Shape::Function(_) | Shape::BoundMethod(..) | Shape::Callable(..)) => {
                Err(unsupported(&range, "the repr of a function"))
            }
            shape => Ok(shape),
        }
    }

    /// The `repr` of `value` at `site`.
    pub(super) fn repr_at(&self, value: Expr, site: Site) -> Result<Expr, Error> {
        Ok(match value.rep() {
            Rep::Int | Rep::Float | Rep::Bool => Expr::StrOf {
                operand: Box::new(value),
                site,
            },
            Rep::Str => self.prelude_call_at("str", "repr_of", vec![value], site)?,
            rep if self.list_class(rep).is_some() => self.list_repr(value, site)?,
            // An object may be null.
            Rep::Object(class) | Rep::ObjectOrNone(class) => generated_call(
                self.or_none_conversion(class, true)?,
                vec![value],
                Rep::Str,
                site,
            ),
            Rep::None | Rep::StrOrNone => {
                let value = self.coerce(value, Rep::StrOrNone).expect("a str or None");
                self.prelude_call_at("str", "repr_or_none", vec![value], site)?
            }
            // The `repr` of a uniform value tests its type when it runs, and
            // finds the function of the builtins that a place holds. CPython
            // writes another function with its address, which changes from
            // one run to the next, so it stops the program.
            Rep::Uniform | Rep::Func(_) => {
                self.uniform_repr.set(true);
                Expr::UniformRepr {
                    value: Box::new(self.coerce(value, Rep::Uniform).expect("a uniform value")),
                    site,
                }
            }
            Rep::I64 | Rep::I32 | Rep::Array(_) => {
                unreachable!("the prelude writes no {:?}", value.rep())
            }
        })
    }

    /// `int()`, which is `0`, or `int(x)` of a number.
    pub(super) fn int(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        match (&*call.arguments.args, &*call.arguments.keywords) {
            ([], []) => Ok(Expr::Int(0)),
            ([arg], []) => {
                let lowered = self.expr(arg)?;
                match lowered.rep() {
                    Rep::Int | Rep::Bool => self.int_value(lowered, arg),
                    Rep::Float => Ok(Expr::FloatAsInt {
                        operand: Box::new(lowered),
                        site: self.site(call.range()),
                    }),
                    Rep::Str => {
                        self.prelude_call(call, "int", "int_of_str", vec![lowered, Expr::Int(10)])
                    }
                    Rep::Uniform if self.is_number_union(arg) => {
                        self.prelude_call(call, "number", "as_int", vec![lowered])
                    }
                    Rep::Object(_) => {
                        let site = self.site(call.range());
                        self.number_of(lowered, &["__int__", "__index__"], Rep::Int, site)
                            .ok_or_else(|| unsupported(arg, "int of this type"))
                    }
                    Rep::None
                    | Rep::StrOrNone
                    | Rep::Uniform
                    | Rep::ObjectOrNone(_)
                    | Rep::Array(_)
                    | Rep::I64
                    | Rep::I32
                    | Rep::Func(_) => Err(unsupported(arg, "int of this type")),
                }
            }
            ([arg, base], []) => self.int_with_base(call, arg, base),
            ([arg], [keyword])
                if keyword
                    .arg
                    .as_ref()
                    .is_some_and(|name| name.as_str() == "base") =>
            {
                self.int_with_base(call, arg, &keyword.value)
            }
            _ => Err(unsupported(call, "this call of int")),
        }
    }

    /// `int(arg, base)` of a `str`, which the prelude defines.
    fn int_with_base(
        &self,
        call: &ast::ExprCall,
        arg: &ast::Expr,
        base: &ast::Expr,
    ) -> Result<Expr, Error> {
        let lowered = self.expr(arg)?;
        if lowered.rep() != Rep::Str {
            return Err(unsupported(arg, "int with a base of this type"));
        }
        let base = self.int_operand(base)?;
        self.prelude_call(call, "int", "int_of_str", vec![lowered, base])
    }

    /// `ord` of a `str`, which the prelude defines.
    pub(super) fn ord(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let arg = one_arg(call, "this call of ord")?;
        let lowered = self.expr(arg)?;
        if lowered.rep() != Rep::Str {
            return Err(unsupported(arg, "ord of this type"));
        }
        self.prelude_call(call, "str", "ord_of", vec![lowered])
    }

    /// `chr` of an `int`, which the prelude defines.
    pub(super) fn chr(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let arg = one_arg(call, "this call of chr")?;
        let lowered = self.int_operand(arg)?;
        self.prelude_call(call, "str", "chr_of", vec![lowered])
    }

    /// The name of the function or the class of the builtins that `func`
    /// reads. `None` when `func` reads neither. A method through its type,
    /// as `float.hex`, is a function of the builtins for the checker, and
    /// `func` has to be a name. The checker gives `exit` and `quit` the
    /// type `_sitebuiltins.Quitter`, and the prelude defines both as
    /// functions.
    pub(super) fn builtin_name(&self, func: &ast::Expr) -> Option<String> {
        self.builtin_name_of(func.as_name_expr()?)
    }

    /// The name of the function or the class of the builtins that `name`
    /// reads, as [`Self::builtin_name`] gives it.
    pub(super) fn builtin_name_of(&self, name: &ast::ExprName) -> Option<String> {
        let db = self.model().db();
        match expr_shape(self.model(), name)? {
            Shape::Function(def) => is_builtins(db, def.file).then_some(def.name),
            Shape::Class(class) => is_builtins(db, class.file).then_some(class.name),
            Shape::Instance(class, _)
                if class.name == "Quitter" && is_site_builtins(db, class.file) =>
            {
                Some(name.id.to_string())
            }
            _ => None,
        }
    }
}

/// The rep that [`Expr::IsInstance`] tests for a value of `from` and the
/// builtin type of the values of `rep`, whose values are also the values
/// of `others`.
fn instance_of(from: Rep, rep: Rep, others: &[Rep]) -> Option<Rep> {
    match from {
        _ if from == rep || others.contains(&from) => Some(from),
        Rep::Uniform => Some(rep),
        Rep::StrOrNone if rep == Rep::Str => Some(rep),
        _ => None,
    }
}

/// Each class of `classes`, the tuple of classes of an `isinstance`, with
/// the classes of an inner tuple in their place.
fn classes_in(classes: &ast::Expr) -> Vec<&ast::Expr> {
    match classes {
        ast::Expr::Tuple(tuple) => tuple.elts.iter().flat_map(classes_in).collect(),
        class => vec![class],
    }
}

/// The place of the parameter of `def` that takes an argument by `name`.
fn named_param(def: &ast::StmtFunctionDef, name: &str) -> Option<usize> {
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

/// Returns `true` if `file` is the `builtins` module, `false` otherwise.
pub(super) fn is_builtins(db: &dyn Db, file: File) -> bool {
    is_module(db, file, KnownModule::Builtins)
}

/// Returns `true` if `file` is the module `_sitebuiltins` of typeshed,
/// `false` otherwise.
fn is_site_builtins(db: &dyn Db, file: File) -> bool {
    module_of(db, file).is_some_and(|m| m.name(db).as_str() == "_sitebuiltins")
}

/// Returns `true` if `file` is the module `known`, `false` otherwise.
pub(super) fn is_module(db: &dyn Db, file: File, known: KnownModule) -> bool {
    module_of(db, file).is_some_and(|m| m.is_known(db, known))
}

/// The module of `file`, if `file` is one.
pub(super) fn module_of(db: &dyn Db, file: File) -> Option<Module<'_>> {
    file_to_module(db, db.program_file(file).resolver_file(db))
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
