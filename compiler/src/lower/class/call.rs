//! The calls of the methods of a class, through the slot of a method that a subclass
//! may override.

use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange};

use super::{Key, Method, MethodKind, Slot};
use crate::Error;
use crate::ir::{ClassId, Expr, FuncId, Rep, Site, Stmt};
use crate::lower::binding::unpacks;
use crate::lower::build::{generated_call, own, param, return_body, try_switch, widen};
use crate::lower::params::{Fill, ParamKind, params_of};
use crate::lower::shapes::ArgBinding;
use crate::lower::{Lowering, unsupported};

impl<'a> Lowering<'a, '_> {
    /// The function that a call of `key` through a value of `class` calls,
    /// with a parameter of each rep of `params`, the first an object of
    /// `class`, the global of each default in `defaults`, and a result of
    /// `ret`. The first call reserves it.
    pub(in crate::lower) fn slot(
        &self,
        class: ClassId,
        key: Key,
        params: Vec<Rep>,
        ret: Rep,
        fills: Vec<Fill>,
    ) -> FuncId {
        if let Some(&slot) = self.classes.borrow().slot_ids.get(&(class, key.clone())) {
            return self.classes.borrow().slots.get(slot).expect("a slot").func;
        }
        let fills = if fills.is_empty() {
            params.iter().map(|_| Fill::Required).collect()
        } else {
            fills
        };
        let func = self.reserve_with(params, ret, fills, true);
        let mut classes = self.classes.borrow_mut();
        let slot = classes.slots.len();
        classes.slot_ids.insert((class, key.clone()), slot);
        classes.slots.push(Slot {
            class,
            key,
            func,
            made: None,
        });
        func
    }

    /// Defines the function of each slot whose classes changed, with the
    /// function that each class that the program makes has for the call,
    /// and returns `true` if a slot changed, `false` otherwise. A slot
    /// without a class gives code that never runs, a slot of one function
    /// calls it in its place, and a slot of more functions tests the exact
    /// class of the object. The code of a function that a slot calls may
    /// make an object of a class that the slots did not see, and then the
    /// slots of its ancestors change again.
    pub(in crate::lower) fn resolve_slots(&self) -> Result<bool, Error> {
        let mut changed = false;
        let mut index = 0;
        loop {
            let Some(class) = (self.classes.borrow().slots.get(index)).map(|slot| slot.class)
            else {
                break;
            };
            let made: Vec<ClassId> = (self.made_classes().into_iter())
                .filter(|&exact| self.descends(exact, class))
                .collect();
            let next = (self.classes.borrow_mut().slots.get_mut(index)).and_then(|slot| {
                (slot.made.as_ref() != Some(&made)).then(|| {
                    slot.made = Some(made.clone());
                    (slot.key.clone(), slot.func)
                })
            });
            index += 1;
            let Some((key, func)) = next else {
                continue;
            };
            changed = true;
            let sig = self.funcs.borrow().get(func).clone();
            let arms = made
                .into_iter()
                .map(|exact| {
                    let method = |name: &str| {
                        self.method(exact, name)
                            .expect("a method of a class that descends from the class of the call")
                    };
                    let body = match &key {
                        Key::Method(name) => {
                            let method = method(name);
                            match method.kind {
                                MethodKind::Class => self.bound_class_method(exact, method.func()),
                                _ => method.func(),
                            }
                        }
                        Key::Binder(name) => self.binder(method(name).func(), true),
                        Key::Name(name) => self.name_of(method(name).func()),
                        Key::ClassMethod(func) => self.bound_class_method(exact, *func),
                        Key::Setter(name) => {
                            let setter = self.classes.borrow().setter(exact, name);
                            match setter {
                                Some(setter) => setter.func(),
                                None => {
                                    let rep = sig.params.get(1).expect("a setter takes a value");
                                    self.no_setter(exact, name, *rep)
                                }
                            }
                        }
                        Key::Str => self.exact_str(exact)?,
                        Key::Repr => self.exact_repr(exact)?,
                        Key::Truth => self.exact_truth(exact)?,
                        Key::Hash => self.exact_hash(exact)?,
                        Key::Format => self.exact_format(exact)?,
                    };
                    Ok((exact, body))
                })
                .collect::<Result<Vec<_>, Error>>()?;
            let Some(&(_, first)) = arms.first() else {
                self.define(func, false, vec![Stmt::Unreachable]);
                continue;
            };
            let receiver = self.receiver(first);
            // An override that adds parameters takes more than the slot.
            let fits = self.funcs.borrow().get(first).params.len() == sig.params.len();
            if arms.iter().all(|(_, body)| *body == first) && self.descends(class, receiver) && fits
            {
                self.alias(func, first);
            } else {
                let body = self.dispatch_body(class, arms, &sig.params, sig.ret)?;
                self.define(func, false, body);
            }
        }
        Ok(changed)
    }

    /// The rep of the first parameter of `func`, a method.
    pub(in crate::lower) fn self_rep(&self, func: FuncId) -> Rep {
        *self
            .funcs
            .borrow()
            .get(func)
            .params
            .first()
            .expect("a method has self")
    }

    /// The class of the first parameter of `func`, a method.
    pub(in crate::lower) fn receiver(&self, func: FuncId) -> ClassId {
        self.self_rep(func).class().expect("self is an object")
    }

    /// The code of a function with `params`, the first an object of
    /// `class`, that calls the function beside the exact class of the
    /// object in `arms`, which has a class for each class that is `class`
    /// or descends from it. The function that serves `class` takes any
    /// object without a cast, and serves the classes that the tests leave
    /// out. When no function serves `class`, the switch is complete.
    fn dispatch_body(
        &self,
        class: ClassId,
        mut arms: Vec<(ClassId, FuncId)>,
        params: &[Rep],
        ret: Rep,
    ) -> Result<Vec<Stmt>, Error> {
        // A method of a class of the prelude whose base is a generic class
        // with a type for its type variable, as `Enumerate[T]` is
        // `Iter[tuple[int, T]]`, takes and gives values of other reps than
        // the method of the base.
        let call = |func: FuncId, object: Expr| {
            let (own, own_ret, fills) = {
                let funcs = self.funcs.borrow();
                let sig = funcs.get(func);
                (sig.params.clone(), sig.ret, sig.fills.clone())
            };
            // A value of `float` may be an `int`, so a uniform value does
            // not convert to a parameter or a result of `float`.
            let unsupported = || unsupported(&TextRange::default(), "a method of this type");
            // An override takes the default of each parameter that it adds.
            let added =
                (own.iter().zip(&fills).skip(params.len())).map(|(rep, fill)| fill.load(*rep));
            let args = std::iter::once(Some(widen(object, self.self_rep(func))))
                .chain(
                    (params.iter().zip(&own).enumerate().skip(1))
                        .map(|(i, (rep, own))| self.convert(param(i, *rep), *own, Site::NONE)),
                )
                .chain(added)
                .collect::<Option<_>>()
                .ok_or_else(unsupported)?;
            let value = self
                .convert(
                    generated_call(func, args, own_ret, Site::NONE),
                    ret,
                    Site::NONE,
                )
                .ok_or_else(unsupported)?;
            Ok(return_body(value, ret))
        };
        let default = (arms.iter())
            .map(|(_, func)| *func)
            .find(|func| self.descends(class, self.receiver(*func)));
        if let Some(default) = default {
            arms.retain(|(_, func)| *func != default);
        }
        let mut body = vec![try_switch(|| own(class), arms, call)?];
        match default {
            Some(default) => body.extend(call(default, own(class))?),
            None => {
                if let Some(Stmt::Switch { complete, .. }) = body.first_mut() {
                    *complete = true;
                }
            }
        }
        Ok(body)
    }

    /// The call of `method`, a method of `class`, with the object that
    /// `receiver` gives as `self`. The object runs before the arguments,
    /// and `None` raises `AttributeError` there.
    pub(in crate::lower) fn call_method(
        &self,
        call: &ast::ExprCall,
        attr: &ast::ExprAttribute,
        receiver: Expr,
        method: Method<'a>,
    ) -> Result<Expr, Error> {
        if method.kind == MethodKind::Property {
            return Err(unsupported(call, "a call of a property"));
        }
        let text = format!(
            "'NoneType' object has no attribute '{}'",
            self.attr_name(attr)
        );
        let class = receiver.rep().class().expect("an object");
        if method.kind == MethodKind::Class {
            let key = Key::Method(attr.attr.to_string());
            let func = self.class_method_slot(class, key, method.func());
            return self.call_with(call, self.not_none(receiver, text, attr), method, func);
        }
        if method.kind == MethodKind::Static {
            if method.overridden {
                return Err(unsupported(
                    call,
                    "a call of a staticmethod that a subclass overrides",
                ));
            }
            let receiver = Stmt::Expr(self.not_none(receiver, text, attr));
            return Ok(Expr::block(
                vec![receiver],
                self.class_call(call, (method, class), true)?,
            ));
        }
        if method.def.name.as_str() == "__init__" {
            self.check_init_overrides(call, class, method)?;
            self.check_raisable_init(call, class, method)?;
        }
        let func = self.method_slot(class, method);
        self.call_with(call, self.not_none(receiver, text, attr), method, func)
    }

    /// The call `call` of `method`, a `staticmethod`, a `classmethod` with
    /// `cls` for `class`, or a method through its class, which takes the
    /// object as its first argument, with the arguments of the call.
    /// `checker` tells whether the bindings of the checker hold for `call`.
    pub(in crate::lower) fn class_call(
        &self,
        call: &ast::ExprCall,
        (method, class): (Method<'a>, ClassId),
        checker: bool,
    ) -> Result<Expr, Error> {
        let func = match method.kind {
            MethodKind::Class => self.class_method(class, method.func()),
            _ => method.func(),
        };
        let sig = self.funcs.borrow().get(func).clone();
        if unpacks(call) {
            if method.kind == MethodKind::Class {
                return Err(unsupported(call, "a call with these arguments"));
            }
            let value = self.run_time_call(call, func)?;
            return self.call_result(call, value, sig.def.map(|def| (sig.unit.model, def)));
        }
        let skip = usize::from(method.kind == MethodKind::Class);
        let bindings = self.param_bindings(call, (method.def, skip), checker)?;
        let (args, order) = self.arguments(call, &sig, Some(&bindings))?;
        let value = Expr::Call {
            func,
            args,
            order,
            rep: sig.ret,
            site: self.call_site(func, call),
            check: None,
        };
        self.call_result(call, value, sig.def.map(|def| (sig.unit.model, def)))
    }

    /// The copy of `func`, the function of a `classmethod`, with `cls` for
    /// `class`.
    pub(in crate::lower) fn class_method(&self, class: ClassId, func: FuncId) -> FuncId {
        if self.funcs.borrow().get(func).cls == Some(class) {
            return func;
        }
        if let Some(&copy) = self.classes.borrow().class_methods.get(&(class, func)) {
            return copy;
        }
        let mut sig = self.funcs.borrow().get(func).clone();
        sig.cls = Some(class);
        let copy = self.funcs.borrow_mut().add_generated(sig, true);
        let mut classes = self.classes.borrow_mut();
        classes.class_methods.insert((class, func), copy);
        copy
    }

    /// The function that a slot calls for the `classmethod` of `func` on
    /// an object of exactly `class`. It takes the object before the
    /// arguments and calls the copy of the method for `class`.
    fn bound_class_method(&self, class: ClassId, func: FuncId) -> FuncId {
        let copy = self.class_method(class, func);
        if let Some(&bound) = self.classes.borrow().bound_class_methods.get(&copy) {
            return bound;
        }
        let (params, ret) = {
            let funcs = self.funcs.borrow();
            let sig = funcs.get(copy);
            (sig.params.clone(), sig.ret)
        };
        let args = (params.iter().enumerate())
            .map(|(i, rep)| param(i + 1, *rep))
            .collect();
        let body = return_body(generated_call(copy, args, ret, Site::NONE), ret);
        let params = std::iter::once(Rep::Object(class)).chain(params).collect();
        let bound = self.generated(params, ret, body);
        let mut classes = self.classes.borrow_mut();
        classes.bound_class_methods.insert(copy, bound);
        bound
    }

    /// The slot of `key` for a `classmethod`, whose function is `func`,
    /// through an object of `class`. The slot takes the object before the
    /// arguments of `func`.
    fn class_method_slot(&self, class: ClassId, key: Key, func: FuncId) -> FuncId {
        let sig = self.funcs.borrow().get(func).clone();
        let params = std::iter::once(Rep::Object(class))
            .chain(sig.params)
            .collect();
        let fills = std::iter::once(Fill::Required).chain(sig.fills).collect();
        self.slot(class, key, params, sig.ret, fills)
    }

    /// The function that a call of `method` through an object of `class`
    /// calls, which finds the method of the exact class of the object.
    pub(in crate::lower) fn method_slot(&self, class: ClassId, method: Method<'a>) -> FuncId {
        let (params, ret, fills) = {
            let funcs = self.funcs.borrow();
            let func = funcs.get(method.func());
            let params = std::iter::once(Rep::Object(class))
                .chain(func.params.iter().skip(1).copied())
                .collect();
            (params, func.ret, func.fills.clone())
        };
        let key = Key::Method(method.def.name.to_string());
        self.slot(class, key, params, ret, fills)
    }

    /// The call `call` of `func`, a function with the parameters of
    /// `method`, with `receiver`, an object, as `self`.
    pub(in crate::lower) fn call_with(
        &self,
        call: &ast::ExprCall,
        receiver: Expr,
        method: Method<'a>,
        func: FuncId,
    ) -> Result<Expr, Error> {
        self.check_not_implemented(call, method)?;
        // Only a slot dispatches on the class of the object.
        let dispatch = func != method.func();
        let binds = |class| dispatch && self.binds_by_method(call, class, method);
        if unpacks(call) || receiver.rep().class().is_some_and(binds) {
            return self.run_time_method_call(call, receiver, method, dispatch);
        }
        let bindings = self.param_bindings(call, (method.def, 1), true)?;
        self.call_self(call, receiver, func, None, &bindings)
    }

    /// Returns `true` if `call`, a call of `method` through an object of
    /// `class`, leaves out a parameter or names an argument, and a class
    /// that descends from `class` overrides `method`, where one of the two
    /// has a default, `false` otherwise. CPython takes the names and the
    /// defaults of the method that runs.
    fn binds_by_method(&self, call: &ast::ExprCall, class: ClassId, method: Method<'a>) -> bool {
        let params = (params_of(method.def).skip(1)).filter(|param| !param.kind.gathers());
        if call.arguments.keywords.is_empty() && call.arguments.args.len() >= params.count() {
            return false;
        }
        let name = method.def.name.as_str();
        let defaults =
            |def: &ast::StmtFunctionDef| params_of(def).any(|param| param.default().is_some());
        let overrides: Vec<_> = (self.descendants(class).into_iter())
            .filter_map(|descendant| self.classes.borrow().own_method(descendant, name))
            .filter(|own| !std::ptr::eq(own.def, method.def))
            .collect();
        !overrides.is_empty()
            && (defaults(method.def) || overrides.iter().any(|own| defaults(own.def)))
    }

    /// The call `call` of `method`, the method of the exact class of
    /// `receiver`, with the positional arguments of the call bound in order
    /// to its parameters, as a call through a protocol binds them. The
    /// result keeps the rep of the method, since the checker gives `call`
    /// the type of the method of the protocol.
    pub(in crate::lower) fn call_positional(
        &self,
        call: &ast::ExprCall,
        receiver: Expr,
        method: Method<'a>,
    ) -> Result<Expr, Error> {
        self.check_not_implemented(call, method)?;
        let bindings = self.param_bindings(call, (method.def, 1), false)?;
        self.self_call(call, receiver, method.func(), None, &bindings)
    }

    /// Refuses `call`, a call of `method`, when the method may give
    /// `NotImplemented`. The checker gives the call the declared result,
    /// and the method may give `NotImplemented` in its place.
    pub(in crate::lower) fn check_not_implemented(
        &self,
        call: &ast::ExprCall,
        method: Method<'a>,
    ) -> Result<(), Error> {
        if self.gives_not_implemented(method.func()) {
            return Err(unsupported(
                call,
                "a call of a method that may give NotImplemented",
            ));
        }
        Ok(())
    }

    /// The call of `func`, a method, with `receiver` as `self` and the
    /// arguments of `call` after it, which `bindings` binds. `dataclass` is
    /// the dataclass whose `__init__` `func` is, whose factories need the
    /// flags of the arguments that the call gives.
    pub(super) fn call_self(
        &self,
        call: &ast::ExprCall,
        receiver: Expr,
        func: FuncId,
        dataclass: Option<ClassId>,
        bindings: &[ArgBinding],
    ) -> Result<Expr, Error> {
        let value = self.self_call(call, receiver, func, dataclass, bindings)?;
        let (def, unit) = {
            let funcs = self.funcs.borrow();
            let sig = funcs.get(func);
            (sig.def, sig.unit)
        };
        self.call_result(call, value, def.map(|def| (unit.model, def)))
    }

    /// [`Self::call_self`] without the narrowing of its result, which
    /// stays in the rep of `func`.
    fn self_call(
        &self,
        call: &ast::ExprCall,
        receiver: Expr,
        func: FuncId,
        dataclass: Option<ClassId>,
        bindings: &[ArgBinding],
    ) -> Result<Expr, Error> {
        let sig = self.funcs.borrow().get(func).clone();
        let mut rest = sig.clone();
        rest.params.remove(0);
        rest.fills.remove(0);
        let (mut args, order) = self.arguments(call, &rest, Some(bindings))?;
        if let Some(class) = dataclass {
            self.fill_factories(class, call, &mut args, order.as_deref());
        }
        let receiver = widen(receiver, self.self_rep(func));
        let order = order.map(|order| {
            std::iter::once(0)
                .chain(order.into_iter().map(|arg| arg + 1))
                .collect()
        });
        Ok(Expr::Call {
            func,
            args: std::iter::once(receiver).chain(args).collect(),
            order,
            rep: sig.ret,
            site: self.call_site(func, call),
            check: None,
        })
    }

    /// The binding of each argument of `call` to a parameter of `def`, a
    /// method, after the first `skip` parameters.
    pub(in crate::lower) fn param_bindings(
        &self,
        call: &ast::ExprCall,
        (def, skip): (&ast::StmtFunctionDef, usize),
        checker: bool,
    ) -> Result<Vec<ArgBinding>, Error> {
        let params: Vec<(&str, ParamKind)> = params_of(def)
            .skip(skip)
            .map(|param| (param.name().as_str(), param.kind))
            .collect();
        self.bindings_by_name(call, &params, checker)
    }

    /// The call `call` of the method of `attr`, whose object is `sup`,
    /// which is `super()`. The method comes from the base of the class of
    /// the method that the call is in, and the call goes to it directly,
    /// with the object of `self`. The `__init__` of a dataclass assigns the
    /// fields of the base, and the `__init__` of `object` does nothing.
    pub(in crate::lower) fn super_call(
        &self,
        call: &ast::ExprCall,
        attr: &ast::ExprAttribute,
        sup: &ast::ExprCall,
    ) -> Result<Expr, Error> {
        let (class, kind, found) = self.super_method(attr, sup)?;
        let base = self.classes.borrow().get(class).base;
        match kind {
            // CPython takes the first argument of a `staticmethod` for `self`.
            MethodKind::Static => return Err(unsupported(sup, "super() in a staticmethod")),
            // `cls` stays the class of the call. The scope of a function
            // inside the method has no `cls`.
            MethodKind::Class => {
                let cls = (self.context.scope.borrow().as_ref())
                    .and_then(|scope| scope.cls.as_ref())
                    .map(|(_, cls)| *cls);
                return match (cls, found) {
                    (None, _) => Err(unsupported(sup, "super() in a function in a classmethod")),
                    (Some(cls), Some(method)) if !method.kind.takes_self() => {
                        self.class_call(call, (method, cls), true)
                    }
                    _ => Err(unsupported(
                        attr,
                        "this attribute of super() in a classmethod",
                    )),
                };
            }
            MethodKind::Instance | MethodKind::Property | MethodKind::Setter => {}
        }
        // `super()` reads the first variable of the frame, which no
        // method assigns, as `check_self` tells.
        let object = param(0, Rep::Object(class));
        match found {
            // The call drops `self`, whose read has no effect.
            Some(method) if method.kind == MethodKind::Static => {
                self.class_call(call, (method, class), true)
            }
            // `cls` is the class of `self`, which the slot finds.
            Some(method) if method.kind == MethodKind::Class => {
                let key = Key::ClassMethod(method.func());
                let func = self.class_method_slot(class, key, method.func());
                self.call_with(call, object, method, func)
            }
            Some(method) if method.kind == MethodKind::Property => {
                Err(unsupported(attr, "a property of super()"))
            }
            Some(method) => {
                self.check_raisable_init(call, class, method)?;
                self.call_with(call, object, method, method.func())
            }
            None if attr.attr.as_str() == "__init__" => {
                match base.and_then(|base| self.writer(base, "__init__")) {
                    Some(owner) => self.dataclass_reinit(call, object, owner),
                    None => Ok(Expr::None),
                }
            }
            None => Err(unsupported(attr, "this attribute of super()")),
        }
    }

    /// The read of `attr`, an attribute of `sup`, a call of `super()`. The
    /// read of a `property` of the base calls its getter with `self`.
    pub(in crate::lower) fn super_attribute(
        &self,
        attr: &ast::ExprAttribute,
        sup: &ast::ExprCall,
    ) -> Result<Expr, Error> {
        let (class, kind, found) = self.super_method(attr, sup)?;
        match found {
            Some(method) if kind.takes_self() && method.kind == MethodKind::Property => {
                let func = method.func();
                let object = widen(param(0, Rep::Object(class)), self.self_rep(func));
                Ok(self.direct_call(func, vec![object], attr))
            }
            _ => Err(unsupported(attr, "this attribute of super()")),
        }
    }

    /// The class of the method around `sup`, a call of `super()` whose
    /// attribute is `attr`, with the kind of the method and the method of
    /// the name of `attr` that the base of the class has or takes.
    fn super_method(
        &self,
        attr: &ast::ExprAttribute,
        sup: &ast::ExprCall,
    ) -> Result<(ClassId, MethodKind, Option<Method<'a>>), Error> {
        if !sup.arguments.is_empty() {
            return Err(unsupported(sup, "super with arguments"));
        }
        let (class, method) = self
            .enclosing_method(attr)
            .ok_or_else(|| unsupported(sup, "super() outside a method"))?;
        let base = self.classes.borrow().get(class).base;
        let found = base.and_then(|base| self.method(base, attr.attr.as_str()));
        Ok((class, method.kind, found))
    }

    /// The class and the method of the program whose code `node` is in,
    /// when the lowering is in the code of that method. The setter of a
    /// `property` is a method of its own.
    fn enclosing_method(&self, node: &impl Ranged) -> Option<(ClassId, Method<'a>)> {
        if self.in_prelude() {
            return None;
        }
        let classes = self.classes.borrow();
        let file = self.context.unit.get().file;
        let mut own = (classes.list.iter().enumerate()).filter(|(_, declared)| {
            (declared.source).is_some_and(|source| source.unit.file == file)
        });
        let (class, method) = own.find_map(|(i, declared)| {
            (declared.methods.iter().flat_map(Method::accessors))
                .find(|method| method.def.range().contains_range(node.range()))
                .map(|method| (ClassId::new(i), method))
        })?;
        let scope = self.context.scope.borrow();
        let scope = scope.as_ref()?;
        // The code of an example of a docstring is in the range of the
        // `def` too.
        (scope.doctest.is_none() && scope.name == method.def.name.as_str())
            .then_some((class, method))
    }
}
