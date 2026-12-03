//! A class as a value, which is an object of the class `Type` of the
//! prelude.

use std::collections::HashMap;

use ruff_python_ast as ast;
use ruff_text_size::Ranged;
use ty_python_semantic::HasType;
use ty_python_semantic::types::lowering::{ClassId as CheckerClass, Shape, expr_shape};

use super::binding::{Bound, unpacks};
use super::call::is_builtins;
use super::class::{Kind, Objects, generated_call, load_global, param, widen};
use super::{Error, HeldNode, Lowering, Param, ParamKind, params_of, read, unsupported};
use crate::cpython::Class;
use crate::ir::{ClassId, Expr, FuncId, Literal, Place, Rep, Site, Stmt, VarId};

/// The attributes of a class that its object of `Type` holds.
pub(super) const TYPE_FIELDS: [&str; 3] = ["__name__", "__qualname__", "__module__"];

impl<'a, 'db> Lowering<'a, 'db> {
    /// The copy of `Type` of the prelude, the class of a class as a value.
    pub(super) fn type_class(&self) -> ClassId {
        self.prelude_class_named("type", "Type")
    }

    /// Returns `true` if `class` has an object of `Type` as its value,
    /// which a `class` statement of the program other than an `Enum` makes,
    /// as a copy of a class of `exceptions.py` has, `false` otherwise.
    pub(super) fn has_object(&self, class: ClassId) -> bool {
        if self.in_prelude() {
            return false;
        }
        let declared = self.classes.borrow().get(class).statement.is_some();
        let program = declared && !self.is_enum(class) && self.copy_file(class).is_none();
        program || self.is_exception_copy(class)
    }

    /// Returns `true` if `class`, a class of the program, has a value,
    /// which is an `Enum` or an object of `Type`, `false` otherwise.
    pub(super) fn has_value(&self, class: ClassId) -> bool {
        self.is_enum(class) || self.has_object(class)
    }

    /// Returns `true` if `class` is `Type` or a class that descends from
    /// it, whose objects are classes, `false` otherwise.
    pub(super) fn is_type_copy(&self, class: ClassId) -> bool {
        let unit = self.prelude_unit("type").expect("a module of the prelude");
        self.existing_copy(unit, "Type")
            .is_some_and(|type_class| self.classes.borrow().chain(class).any(|c| c == type_class))
    }

    /// Returns `true` if an object of `class` is a class, whose fields no
    /// assignment changes, `false` otherwise. The code of
    /// the prelude sets them when it makes the object.
    pub(super) fn is_class_object(&self, class: ClassId) -> bool {
        !self.in_prelude() && self.is_type_copy(class)
    }

    /// Returns `true` if `class` is a builtin class, whose object comes from
    /// the table of `Builtins`, `false` otherwise.
    pub(super) fn is_builtin_class(&self, class: &CheckerClass) -> bool {
        !self.in_prelude() && is_builtins(self.model().db(), class.file)
    }

    /// Returns `true` if `class` is a `TypedDict` of the program, whose
    /// value is an object of `TypedDictType`, `false` otherwise.
    pub(super) fn is_typed_dict_class(&self, class: &CheckerClass) -> bool {
        !self.in_prelude()
            && !is_builtins(self.model().db(), class.file)
            && self.is_typed_dict_name(&class.name)
    }

    /// The value of `class`, a class of the program that
    /// [`Self::has_value`] accepts, read at `site`.
    pub(super) fn value_of_class(&self, class: ClassId, site: Site) -> Expr {
        match self.is_enum(class) {
            true => self.enum_value(class, site),
            false => self.class_object(class),
        }
    }

    /// `call`, a call of a value of `class`, a class of the program, or of
    /// a class that descends from it unless `exact`. The value runs, then
    /// the arguments, and the class that the value holds takes the
    /// arguments in its `__init__`, as in CPython.
    pub(super) fn class_value_call(
        &self,
        call: &ast::ExprCall,
        class: ClassId,
        exact: bool,
    ) -> Result<Expr, Error> {
        let copy = self.is_exception_copy(class);
        if copy && unpacks(call) {
            return self.exception_value_call(call, class, exact);
        }
        if unpacks(call) {
            return self.run_time_class_value_call(call, class, exact);
        }
        let positional = call.arguments.args.len();
        let keywords: Vec<&str> = (call.arguments.keywords.iter())
            .filter_map(|keyword| Some(keyword.arg.as_ref()?.as_str()))
            .collect();
        let site = self.site(call.range());
        let found = (class, exact);
        let copies = |value: Expr, held: &[HeldNode]| self.copies_call(call, value, held, found);
        let copies = copy.then_some(&copies as Copies<'_>);
        self.switch_on_class(
            (&call.func, Some(call)),
            found,
            (call, copies),
            |arm, held| {
                let error = match self.init_signature(call, arm)? {
                    Signature::Object if positional + keywords.len() > 0 => {
                        let name = self.classes.borrow().get(arm).name().to_owned();
                        Some(("takes_no_arguments", vec![Expr::Str(name)]))
                    }
                    Signature::Object => None,
                    Signature::Params(name, params) => {
                        self.binding_error(&name, &params, positional, &keywords)
                    }
                };
                match error {
                    Some((message, args)) => Ok(Err(self.raise_stmt(
                        Class::TypeError,
                        Some(self.prelude_call_at("calls", message, args, site)?),
                        site,
                    ))),
                    None => (self
                        .substituting(call, held, || self.construct_object(call, arm, false)))
                    .map(Ok),
                }
            },
        )
    }

    /// [`Self::class_value_call`] with the arguments in a list and a
    /// `dict`, which the constructor of the class that the value holds
    /// binds when the call runs.
    fn run_time_class_value_call(
        &self,
        call: &ast::ExprCall,
        class: ClassId,
        exact: bool,
    ) -> Result<Expr, Error> {
        let site = self.site(call.range());
        let mut stmts = Vec::new();
        let value = self.expr(&call.func)?;
        let value = self.hold(&mut stmts, value);
        // CPython names the class that the value holds in the error of an
        // argument by name that the call gives twice.
        let type_class = self.type_class();
        let name = || {
            let (field, rep) = self.named_field(type_class, "__qualname__");
            Expr::Concat {
                left: Box::new(Expr::Str("__main__.".to_owned())),
                right: Box::new(Expr::Field {
                    object: Box::new(read(value)),
                    class: type_class,
                    field,
                    rep,
                }),
                site,
            }
        };
        let value = (!exact).then_some(value);
        self.run_time_construct(call, class, stmts, (&name, value))
    }

    /// The object of `class` that `call` makes, with the arguments in a
    /// list and a `dict`, after `stmts`. The constructor of `class` binds
    /// them, or the constructor of the class that `value` holds when there
    /// is a `value`. `name` gives the name of the class, with its module.
    pub(super) fn run_time_construct(
        &self,
        call: &ast::ExprCall,
        class: ClassId,
        mut stmts: Vec<Stmt>,
        (name, value): (&dyn Fn() -> Expr, Option<(Place, Rep)>),
    ) -> Result<Expr, Error> {
        let site = self.site(call.range());
        let (positional, kw) = self.run_time_arguments(call, &mut stmts, name, site)?;
        let (constructor, args) = match value {
            None => (self.constructor(call, class)?, vec![positional, read(kw)]),
            Some(value) => (
                self.class_constructor(call, class)?,
                vec![read(value), positional, read(kw)],
            ),
        };
        let object = generated_call(constructor, args, Rep::Object(class), site);
        Ok(Expr::block(stmts, object))
    }

    /// `call`, a call of the `classmethod` or the `staticmethod` `attr` of
    /// a value of `class`, or of a class that descends from it unless
    /// `exact`. Each class calls its own method.
    pub(super) fn class_value_method_call(
        &self,
        call: &ast::ExprCall,
        attr: &ast::ExprAttribute,
        found: (ClassId, bool),
    ) -> Result<Expr, Error> {
        self.switch_on_class(
            (&attr.value, Some(call)),
            found,
            (call, None),
            |arm, held| {
                let method = (self.method(arm, &attr.attr))
                    .filter(|method| !method.kind.takes_self())
                    .ok_or_else(|| unsupported(call, "a call of this method of a class value"))?;
                self.substituting(call, held, || self.class_call(call, (method, arm), false))
                    .map(Ok)
            },
        )
    }

    /// `attr`, an attribute of a value of `class`, or of a class that
    /// descends from it unless `exact`, which the body of the class or of
    /// a base assigns. Each class reads its own.
    pub(super) fn class_value_read(
        &self,
        expr: &ast::Expr,
        attr: &ast::ExprAttribute,
        found: (ClassId, bool),
    ) -> Result<Expr, Error> {
        self.switch_on_class((&attr.value, None), found, (expr, None), |arm, _| {
            self.class_attribute_value(attr, arm).map(Ok)
        })
    }

    /// The class of the program or the copy of a class of `exceptions.py`
    /// that the value of `node` says together with `exact`, when the value
    /// is a class value of one, and `None` otherwise. A value of `type[A]`
    /// may hold a class that descends from `A`.
    pub(super) fn class_value_of(&self, node: &ast::Expr) -> Option<(ClassId, bool)> {
        if self.in_prelude() {
            return None;
        }
        let (class, exact) = match expr_shape(self.model(), node)? {
            Shape::Class(class) => (class, true),
            Shape::SubclassOf(class) => (class, false),
            _ => return None,
        };
        let id = self.classes.borrow().ids.get(&class).copied();
        let class = match id {
            Some(id) => id,
            None => self.exception_copy(&class)?,
        };
        self.has_object(class).then_some((class, exact))
    }

    /// Runs each argument of `call` into a place of `stmts`, in the order
    /// of the call.
    pub(super) fn hold_args(
        &self,
        stmts: &mut Vec<Stmt>,
        call: &ast::ExprCall,
    ) -> Result<Vec<HeldNode>, Error> {
        let mut held = Vec::new();
        for arg in call.arguments.iter_source_order() {
            let spread = match arg {
                ast::ArgOrKeyword::Arg(arg) => arg.is_starred_expr(),
                ast::ArgOrKeyword::Keyword(keyword) => keyword.arg.is_none(),
            };
            if spread {
                return Err(unsupported(
                    arg.value(),
                    "a call of a class value with this argument",
                ));
            }
            let value = self.expr(arg.value())?;
            held.push((arg.value().range(), self.hold_value(stmts, value)));
        }
        Ok(held)
    }

    /// The arm of the class that `value`, a class value of `class` or of a
    /// class that descends from it unless `exact`, holds, as the value of
    /// `node`. The value runs, then the arguments of `call`, and each arm
    /// takes the places that hold the arguments. An arm gives the value,
    /// or a statement that raises. With `copies`, the classes of
    /// `exceptions.py` share the last arm, which `copies` gives from the
    /// value and the places, since the program makes the class objects of
    /// these classes as the lowering goes.
    fn switch_on_class<N: HasType + Ranged>(
        &self,
        (value, call): (&ast::Expr, Option<&ast::ExprCall>),
        found: (ClassId, bool),
        (node, copies): (&N, Option<Copies<'_>>),
        arm: impl FnMut(ClassId, &[HeldNode]) -> Result<Result<Expr, Stmt>, Error>,
    ) -> Result<Expr, Error> {
        let unknown = || unsupported(node, "a value of this type");
        let rep = self
            .rep_of(expr_shape(self.model(), node))
            .ok_or_else(unknown)?;
        self.switch_on_class_as((value, call), found, (node, rep, copies), arm)
    }

    /// [`Self::switch_on_class`] with a result of `rep`.
    pub(super) fn switch_on_class_as(
        &self,
        (value, call): (&ast::Expr, Option<&ast::ExprCall>),
        (class, exact): (ClassId, bool),
        (node, rep, copies): (&impl Ranged, Rep, Option<Copies<'_>>),
        mut arm: impl FnMut(ClassId, &[HeldNode]) -> Result<Result<Expr, Stmt>, Error>,
    ) -> Result<Expr, Error> {
        let mut stmts = Vec::new();
        let value = self.expr(value)?;
        let value = self.hold(&mut stmts, value);
        let held = match call {
            Some(call) => self.hold_args(&mut stmts, call)?,
            None => Vec::new(),
        };
        let unknown = || unsupported(node, "a value of this type");
        let result = self.hidden_var(rep);
        let classes = match exact {
            true => vec![class],
            false => self.classes.borrow().descendants(class),
        };
        let assign = |value: Expr| {
            Ok(Stmt::Assign {
                targets: vec![result],
                value: self.coerce(value, rep).ok_or_else(unknown)?,
            })
        };
        let mut arms = Vec::new();
        let program = |arm: &ClassId| copies.is_none() || !self.is_exception_copy(*arm);
        for class in (classes.into_iter()).filter(|arm| self.has_object(*arm) && program(arm)) {
            let stmt = match arm(class, &held)? {
                Ok(value) => assign(value)?,
                Err(raise) => raise,
            };
            arms.push((class, vec![stmt]));
        }
        if let Some(copies) = copies
            && self.is_exception_copy(class)
        {
            arms.push((class, vec![assign(copies(read(value), &held)?)?]));
        }
        stmts.push(Stmt::Switch {
            value: self.class_id_of(read(value)),
            arms,
            complete: true,
        });
        Ok(Expr::block(stmts, read((result, rep))))
    }

    /// The id of the class that `value`, an object of `Type`, holds.
    pub(super) fn class_id_of(&self, value: Expr) -> Expr {
        let type_class = self.type_class();
        let (field, rep) = self.named_field(type_class, "first");
        Expr::Field {
            object: Box::new(value),
            class: type_class,
            field,
            rep,
        }
    }

    /// The parameters of the `__init__` that `call`, a call of a class
    /// value, runs for `class`.
    fn init_signature(&self, call: &ast::ExprCall, class: ClassId) -> Result<Signature, Error> {
        let (kind, nearest) = {
            let classes = self.classes.borrow();
            (classes.get(class).kind, classes.nearest(class, "__init__"))
        };
        let name = |class: ClassId| self.classes.borrow().get(class).name().to_owned();
        Ok(match (kind, nearest) {
            (Kind::NamedTuple, _) => Signature::Params(
                format!("{}.__new__", name(class)),
                Params {
                    positional: self.field_params(class),
                    ..Params::default()
                },
            ),
            (_, Some((owner, Some(method)))) => {
                let param = |param: Param| (param.name().to_string(), param.default().is_some());
                let params = Params {
                    positional_only: (params_of(method.def).skip(1))
                        .filter(|param| param.kind == ParamKind::PositionalOnly)
                        .count(),
                    positional: (params_of(method.def).skip(1))
                        .filter(|param| param.kind.takes_position())
                        .map(param)
                        .collect(),
                    keyword: (params_of(method.def))
                        .filter(|param| param.kind == ParamKind::KeywordOnly)
                        .map(param)
                        .collect(),
                    args: params_of(method.def).any(|param| param.kind == ParamKind::Args),
                    kwargs: params_of(method.def).any(|param| param.kind == ParamKind::Kwargs),
                };
                Signature::Params(format!("{}.__init__", name(owner)), params)
            }
            // The decorator of a dataclass writes the `__init__`, whose
            // keyword-only fields only the checker knows.
            (_, Some((owner, None))) => {
                if self.has_keyword_only_fields(owner) {
                    return Err(unsupported(
                        call,
                        "a call of a class value of a dataclass with keyword-only fields",
                    ));
                }
                Signature::Params(
                    format!("{}.__init__", name(owner)),
                    Params {
                        positional: self.field_params(owner),
                        ..Params::default()
                    },
                )
            }
            (_, None) => Signature::Object,
        })
    }

    /// The constructor of `class`, a function that takes the list of the
    /// arguments by place and the `dict` of the arguments by name of a
    /// call of the class, binds them to the parameters of its `__init__`,
    /// as `bind` of the prelude does, and gives the new object. `call` is
    /// a call that needs it.
    pub(super) fn constructor(
        &self,
        call: &ast::ExprCall,
        class: ClassId,
    ) -> Result<FuncId, Error> {
        if let Some(func) = self.constructors.borrow().get(&class) {
            return Ok(*func);
        }
        let (kind, name) = {
            let classes = self.classes.borrow();
            let declared = classes.get(class);
            (declared.kind, declared.name().to_owned())
        };
        let object = Rep::Object(class);
        let (lists, dicts) = self.binder_lists();
        let (list, dict) = (|| param(0, lists), || param(1, dicts));
        let local = (Place::Local(VarId::new(2)), object);
        let new_object = |body: &mut Vec<Stmt>| {
            body.push(Stmt::Assign {
                targets: vec![local.0],
                value: Expr::Empty(class),
            });
            body.extend(self.class_values(class, || read(local)));
        };
        let mut body = Vec::new();
        match kind {
            Kind::Enum => return Err(unsupported(call, "a call of this class")),
            Kind::Tuple => unreachable!("the class of a tuple has no name"),
            Kind::Dataclass(_) | Kind::NamedTuple => {
                let (receiver, qualified) = match kind {
                    Kind::NamedTuple => ("_cls", format!("{name}.__new__")),
                    _ => ("self", format!("{name}.__init__")),
                };
                let init = self.class_init(class);
                let values =
                    self.field_values(call, (class, init, 0), receiver, qualified, &mut body)?;
                body.push(Stmt::Return(Some(generated_call(
                    init,
                    values,
                    object,
                    Site::NONE,
                ))));
            }
            // The run-time binding has no tuple of the arguments by place for
            // `args`.
            Kind::Plain if self.is_program_exception(class) => {
                return Err(unsupported(
                    call,
                    "a call of an exception class of the program with these arguments",
                ));
            }
            Kind::Plain => {
                new_object(&mut body);
                if let Some(init) = self.method(class, "__init__") {
                    let func = init.func();
                    let receiver = widen(read(local), self.self_rep(func));
                    let args = vec![receiver, list(), dict()];
                    let binder = self.binder(func, true);
                    body.push(Stmt::Expr(generated_call(
                        binder,
                        args,
                        Rep::None,
                        Site::NONE,
                    )));
                } else if let Some(owner) = self.writer(class, "__init__") {
                    let init = self.reinit(owner);
                    let owner_name = self.classes.borrow().get(owner).name().to_owned();
                    let qualified = format!("{owner_name}.__init__");
                    let values =
                        self.field_values(call, (owner, init, 1), "self", qualified, &mut body)?;
                    let args = std::iter::once(widen(read(local), Rep::Object(owner)))
                        .chain(values)
                        .collect();
                    body.push(Stmt::Expr(generated_call(
                        init,
                        args,
                        Rep::None,
                        Site::NONE,
                    )));
                } else {
                    let args = vec![Expr::Str(name), list(), dict()];
                    let check = self.prelude_call_at("calls", "no_arguments", args, Site::NONE)?;
                    body.push(Stmt::Expr(check));
                }
                body.push(Stmt::Return(Some(read(local))));
            }
        }
        self.classes.borrow_mut().instantiated.insert(class);
        let func = self.reserve(vec![lists, dicts], object);
        self.define_with(func, false, &[object, lists], body);
        self.constructors.borrow_mut().insert(class, func);
        Ok(func)
    }

    /// The function that takes a class value of `class` or of a class that
    /// descends from it, with the list and the `dict` of a constructor,
    /// and calls the constructor of the class that the value holds.
    fn class_constructor(&self, call: &ast::ExprCall, class: ClassId) -> Result<FuncId, Error> {
        if let Some(func) = self.class_constructors.borrow().get(&class) {
            return Ok(*func);
        }
        let type_class = self.type_class();
        let (lists, dicts) = self.binder_lists();
        let object = Rep::Object(class);
        let mut arms = Vec::new();
        let descendants = self.classes.borrow().descendants(class);
        for arm in descendants.into_iter().filter(|arm| self.has_object(*arm)) {
            let args = vec![param(1, lists), param(2, dicts)];
            let made = generated_call(
                self.constructor(call, arm)?,
                args,
                Rep::Object(arm),
                Site::NONE,
            );
            let made = widen(made, object);
            arms.push((arm, vec![Stmt::Return(Some(made))]));
        }
        let body = vec![
            Stmt::Switch {
                value: self.class_id_of(param(0, Rep::Object(type_class))),
                arms,
                complete: true,
            },
            Stmt::Unreachable,
        ];
        let func = self.reserve(vec![Rep::Object(type_class), lists, dicts], object);
        self.define_with(func, false, &[], body);
        self.class_constructors.borrow_mut().insert(class, func);
        Ok(func)
    }

    /// The values of the parameters of `init`, the function that makes or
    /// fills an object of `owner`, a dataclass or a `NamedTuple`, after its
    /// first `skip`, for the list and the `dict` that a constructor takes.
    /// `bind` of the prelude binds them, with `receiver` before the fields
    /// as CPython counts it, and the statement goes at the end of `body`.
    /// A field of a factory takes a new value as its default, and its flag
    /// says that it has one.
    fn field_values(
        &self,
        call: &ast::ExprCall,
        (owner, init, skip): (ClassId, FuncId, usize),
        receiver: &str,
        qualified: String,
        body: &mut Vec<Stmt>,
    ) -> Result<Vec<Expr>, Error> {
        if self.has_keyword_only_fields(owner) {
            return Err(unsupported(
                call,
                "a call of a dataclass with keyword-only fields and these arguments",
            ));
        }
        let (lists, dicts) = self.binder_lists();
        let sig = self.funcs.borrow().get(init).clone();
        let fields = self.field_params(owner);
        let factories: Vec<bool> = {
            let classes = self.classes.borrow();
            let declared = classes.get(owner);
            (declared.field_options.iter())
                .filter(|options| options.init)
                .map(|options| options.factory)
                .collect()
        };
        let reps = sig.params.get(skip..).unwrap_or_default();
        let fills = sig.fills.get(skip..).unwrap_or_default();
        let self_param = Bound {
            name: receiver.to_owned(),
            kind: ParamKind::Positional,
            default: None,
            rep: Rep::Uniform,
        };
        let params = std::iter::once(self_param)
            .chain((fields.iter().enumerate()).map(|(i, (name, _))| {
                let rep = *reps.get(i).expect("a parameter of each field");
                let default = match factories.get(i) {
                    Some(true) => Some(self.factory_value(rep, Site::NONE)),
                    _ => fills.get(i).and_then(|fill| fill.load(rep)),
                };
                Bound {
                    name: name.clone(),
                    kind: ParamKind::Positional,
                    default,
                    rep,
                }
            }))
            .collect();
        let (bind, values) = self.bind_values(
            qualified,
            params,
            Some(&|| Expr::None),
            (param(0, lists), param(1, dicts)),
            VarId::new(3),
        );
        body.push(bind);
        // The flags of the factories follow the fields.
        let flags = reps.len() - fields.len();
        Ok((values.into_iter().skip(1))
            .chain((0..flags).map(|_| Expr::Bool(true)))
            .collect())
    }

    /// Returns `true` if `class`, a dataclass, or a dataclass that it
    /// descends from takes a field by name alone, through `kw_only=True`,
    /// `KW_ONLY` or `field(kw_only=...)`, `false` otherwise.
    fn has_keyword_only_fields(&self, class: ClassId) -> bool {
        let chain: Vec<ClassId> = self.classes.borrow().chain(class).collect();
        chain.into_iter().any(|class| {
            let (kind, def) = {
                let classes = self.classes.borrow();
                let declared = classes.get(class);
                (declared.kind, declared.statement)
            };
            let Kind::Dataclass(options) = kind else {
                return false;
            };
            options.kw_only
                || def.is_some_and(|def| {
                    def.body.iter().any(|stmt| {
                        let ast::Stmt::AnnAssign(node) = stmt else {
                            return false;
                        };
                        self.is_kw_only(node)
                            || (node.value.as_deref())
                                .and_then(|value| self.field_call(value))
                                .is_some_and(|field| {
                                    field.arguments.find_keyword("kw_only").is_some()
                                })
                    })
                })
        })
    }

    /// The parameters of the `__init__` of `class`, a dataclass or a
    /// `NamedTuple`, each with whether it has a default.
    fn field_params(&self, class: ClassId) -> Vec<(String, bool)> {
        let fields = self.fields_where(class, |options| options.init);
        let classes = self.classes.borrow();
        let declared = classes.get(class);
        let field = |i: usize| {
            let (name, _) = declared.fields.get(i).expect("a field");
            let default = declared.defaults.get(i).is_some_and(Option::is_some);
            let factory = declared
                .field_options
                .get(i)
                .is_some_and(|options| options.factory);
            (name.clone(), default || factory)
        };
        (fields.into_iter().map(field))
            .chain(
                (declared.init_vars.iter())
                    .map(|(name, _, default)| (name.clone(), default.is_some())),
            )
            .collect()
    }

    /// The class of `object`, an object of exactly `class`, as an object
    /// of `Type`. A copy of the prelude and a tuple have the object of
    /// their builtin.
    pub(super) fn class_of_object(&self, class: ClassId, object: Expr) -> Expr {
        let value = if self.has_value(class) {
            Expr::after(object, self.value_of_class(class, Site::NONE))
        } else {
            let name = self.type_name_of(class, object);
            self.builtin_named(name)
        };
        widen(value, Rep::Object(self.type_class()))
    }

    /// The object of `Type` for the builtin class `name`, which the table
    /// of `Builtins` of the prelude makes on the first read of the name. A
    /// global keeps it, so a later read skips the table.
    pub(super) fn builtin_object(&self, name: &str) -> Expr {
        let exception = (self.prelude_unit("exceptions"))
            .and_then(|unit| self.prelude_class_of(unit, name))
            .filter(|class| self.is_exception_copy(*class));
        if let Some(class) = exception {
            return self.class_object(class);
        }
        let rep = Rep::Object(self.type_class());
        let cached = self.classes.borrow().builtin_objects.get(name).copied();
        let func = match cached {
            Some(func) => func,
            None => {
                let func = self.reserve(Vec::new(), rep);
                (self.classes.borrow_mut().builtin_objects).insert(name.to_owned(), func);
                let object = self.builtin_named(Expr::Str(name.to_owned()));
                self.define_lazy_global(func, rep, object);
                func
            }
        };
        generated_call(func, Vec::new(), rep, Site::NONE)
    }

    /// [`Self::builtin_object`] for the name that `name` gives.
    fn builtin_named(&self, name: Expr) -> Expr {
        let builtins = self.prelude_class_named("type", "Builtins");
        let rep = Rep::Object(builtins);
        let cached = self.classes.borrow().builtins;
        let func = match cached {
            Some(func) => func,
            None => {
                let func = self.reserve(Vec::new(), rep);
                self.classes.borrow_mut().builtins = Some(func);
                let table = self.new_copy(builtins, Vec::new(), Site::NONE);
                self.define_lazy_global(func, rep, table);
                func
            }
        };
        let table = generated_call(func, Vec::new(), rep, Site::NONE);
        let of = (self.method(builtins, "of"))
            .and_then(|method| method.func)
            .expect("the method of of Builtins");
        self.call_own(of, table, vec![name], Site::NONE)
    }

    /// Defines `func`, a function of no parameters, to give a global that
    /// `value`, of `rep`, sets on the first call, and returns the global.
    pub(super) fn define_lazy_global(&self, func: FuncId, rep: Rep, value: Expr) -> VarId {
        let var = self.vars.borrow_mut().add_unnamed(rep);
        self.vars.borrow_mut().get_mut(var).flagged = true;
        self.define(
            func,
            false,
            vec![
                Stmt::If {
                    cond: Expr::Defined(var),
                    then: Vec::new(),
                    else_: vec![Stmt::Assign {
                        targets: vec![Place::Global(var)],
                        value,
                    }],
                },
                Stmt::Return(Some(load_global(var, rep))),
            ],
        );
        var
    }

    /// The object of `Type` for `class`, a class of the program or a copy
    /// of a class of `exceptions.py`. The object is a global that the
    /// module makes when it starts. A call of the object of an exception
    /// may make an object of the class, and the call of a value of
    /// `type[E]` has an arm for each class that the program makes.
    pub(super) fn class_object(&self, class: ClassId) -> Expr {
        let type_class = self.type_class();
        let exception = self.descends(class, self.raisable());
        let mut classes = self.classes.borrow_mut();
        classes.instantiated.insert(type_class);
        if exception {
            classes.instantiated.insert(class);
        }
        let objects = classes.objects.get_or_insert_with(|| Objects {
            type_class,
            classes: Vec::new(),
            index: HashMap::new(),
        });
        let next = objects.classes.len();
        let index = *objects.index.entry(class).or_insert(next);
        if index == next {
            objects.classes.push(class);
        }
        Expr::member(type_class, index)
    }
}

/// The value of each field of the object of `Type` for `class`, a class
/// named `name` of `module`.
pub(super) fn object_literals(class: ClassId, name: &str, module: &str) -> Vec<Literal> {
    vec![
        Literal::Str(name.to_owned()),
        Literal::Str(name.to_owned()),
        Literal::Str(module.to_owned()),
        Literal::ClassId { class, last: false },
        Literal::ClassId { class, last: true },
    ]
}

/// The `__init__` that a call of a class runs.
enum Signature {
    /// The `__init__` of `object`, which takes no arguments.
    Object,
    /// An `__init__` of the name that a `TypeError` gives, with its
    /// parameters.
    Params(String, Params),
}

/// The parameters of an `__init__` after `self`, each with whether it has
/// a default.
#[derive(Default)]
struct Params {
    /// How many of [`Self::positional`] take an argument by place alone.
    positional_only: usize,
    /// The parameters that take an argument by place or by name.
    positional: Vec<(String, bool)>,
    /// The parameters that take an argument by name alone.
    keyword: Vec<(String, bool)>,
    /// Whether `*args` takes the arguments by place after the parameters.
    args: bool,
    /// Whether `**kwargs` takes the arguments by name without a parameter.
    kwargs: bool,
}

/// The last arm of [`Lowering::switch_on_class`] for the classes of
/// `exceptions.py`, from the class value and the places of the arguments.
pub(super) type Copies<'a> = &'a dyn Fn(Expr, &[HeldNode]) -> Result<Expr, Error>;

impl Lowering<'_, '_> {
    /// The function of the module `calls` of the prelude, with its
    /// arguments, that gives the text of the `TypeError` that CPython
    /// raises for a call of the function `name` with `positional`
    /// arguments by place and `keywords` by name, and `None` when `params`
    /// take them. CPython tests the names, then the count of the arguments
    /// by place, then the missing ones.
    fn binding_error(
        &self,
        name: &str,
        params: &Params,
        positional: usize,
        keywords: &[&str],
    ) -> Option<(&'static str, Vec<Expr>)> {
        let name = || Expr::Str(name.to_owned());
        let int = |n: usize| Expr::Int(n as i32);
        let named = |list: &[(String, bool)], keyword: &str| {
            list.iter().position(|(param, _)| param == keyword)
        };
        let (only, by_place) = params.positional.split_at(params.positional_only);
        for keyword in keywords {
            match named(by_place, keyword) {
                Some(i) if i + only.len() < positional => {
                    let keyword = Expr::Str((*keyword).to_owned());
                    return Some(("multiple_values", vec![name(), keyword]));
                }
                Some(_) => {}
                None if params.kwargs || named(&params.keyword, keyword).is_some() => {}
                None => {
                    // CPython names each positional-only parameter that an
                    // argument by name gives, in the order of the parameters.
                    let given: Vec<&str> = (only.iter())
                        .map(|(param, _)| param.as_str())
                        .filter(|param| keywords.contains(param))
                        .collect();
                    return Some(match given.is_empty() {
                        true => {
                            let keyword = Expr::Str((*keyword).to_owned());
                            ("unexpected_keyword", vec![name(), keyword])
                        }
                        false => {
                            let names = self.str_list(&given);
                            ("positional_only_as_keyword", vec![name(), names])
                        }
                    });
                }
            }
        }
        // CPython counts `self` among the arguments.
        if !params.args && positional > params.positional.len() {
            let most = params.positional.len() + 1;
            let defaults = (params.positional.iter())
                .filter(|(_, default)| *default)
                .count();
            let by_name = (keywords.iter())
                .filter(|keyword| named(&params.keyword, keyword).is_some())
                .count();
            let counts = [most - defaults, most, positional + 1, by_name].map(int);
            return Some((
                "too_many_positional",
                std::iter::once(name()).chain(counts).collect(),
            ));
        }
        fn missing<'p>(
            list: &'p [(String, bool)],
            first: usize,
            keywords: &[&str],
        ) -> Vec<&'p str> {
            (list.iter().enumerate())
                .filter(|(i, (param, default))| {
                    !default && *i >= first && !keywords.contains(&param.as_str())
                })
                .map(|(_, (param, _))| param.as_str())
                .collect()
        }
        let (missing, keyword_only) = match missing(&params.positional, positional, keywords) {
            missing if !missing.is_empty() => (missing, false),
            _ => (missing(&params.keyword, 0, keywords), true),
        };
        (!missing.is_empty()).then(|| {
            let names = self.str_list(&missing);
            (
                "missing_arguments",
                vec![name(), Expr::Bool(keyword_only), names],
            )
        })
    }

    /// A new `list[str]` of `items`.
    fn str_list(&self, items: &[&str]) -> Expr {
        let list = self.prelude_class_named("list", "List");
        let items = items
            .iter()
            .map(|item| Expr::Str((*item).to_owned()))
            .collect();
        self.list_from(list, items, Site::NONE)
    }
}
