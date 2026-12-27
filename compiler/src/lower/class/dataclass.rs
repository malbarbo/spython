//! The dataclasses: the options of the decorator and of `field`, and the methods that
//! the module `dataclasses` writes, but for the comparisons.

use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange};
use ty_module_resolver::KnownModule;

use super::declare::{annotation_of, find_annotation};
use super::form::is_filler;
use super::{Checked, Field, InitVar, Kind, Method};
use crate::Error;
use crate::cpython::dataclasses::{DATACLASSES, REPLACE_FRAMES};
use crate::ir::{ClassId, Expr, FieldId, FuncId, Place, Rep, Site, Stmt, VarId};
use crate::lower::HashSet;
use crate::lower::binding::Bound;
use crate::lower::build::{generated_call, load_global, own, param, read, try_switch, widen};
use crate::lower::call_args::CallArgs;
use crate::lower::imported::KnownRead;
use crate::lower::init::post_init_unset;
use crate::lower::modules::Known;
use crate::lower::params::{Fill, MAX_PARAMS, ParamKind, bound_params};
use crate::lower::prelude_class::PreludeClass;
use crate::lower::shapes::{ClassInfo, Shape, is_module};
use crate::lower::special_form::is_uncalled;
use crate::lower::{Lowering, unsupported};

/// The arguments of the decorator of a dataclass that the compiler takes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::lower) struct Options {
    /// `false` for `eq=False`, whose objects compare by their identity.
    pub eq: bool,
    /// `true` for `order=True`, whose objects of the same class compare by
    /// `<` as tuples of their fields.
    pub order: bool,
    /// `true` for `frozen=True`, whose fields keep their first value.
    pub frozen: bool,
    /// `true` for `unsafe_hash=True`, whose objects have the `hash` of
    /// their fields even when they may change.
    pub unsafe_hash: bool,
    /// `true` for `kw_only=True`, whose `__init__` takes the fields of the
    /// body by name alone.
    pub kw_only: bool,
}

impl Options {
    /// Returns `true` if the decorator writes a `__hash__` of the fields,
    /// `false` otherwise.
    pub fn hashes(self) -> bool {
        self.unsafe_hash || self.eq && self.frozen
    }

    /// Each method that the decorator writes, in the order of the text
    /// that the module `dataclasses` writes, with its count of lines and
    /// the place of its code among them. The code of the `__init__` has
    /// `init` lines.
    pub fn methods(self, init: usize) -> impl Iterator<Item = (&'static str, usize, usize)> {
        [
            Some(("__init__", 1 + init, 2)),
            Some(("__repr__", 3, 3)),
            self.eq.then_some(("__eq__", 6, 5)),
            self.order.then_some(("__lt__", 4, 3)),
            self.order.then_some(("__le__", 4, 3)),
            self.order.then_some(("__gt__", 4, 3)),
            self.order.then_some(("__ge__", 4, 3)),
            self.frozen.then_some(("__setattr__", 4, 3)),
            self.frozen.then_some(("__delattr__", 4, 3)),
            self.hashes().then_some(("__hash__", 2, 2)),
        ]
        .into_iter()
        .flatten()
    }
}

/// A parameter of the `__init__` of a dataclass or of a `NamedTuple`.
pub(in crate::lower) struct InitParam {
    pub name: String,
    pub rep: Rep,
    pub default: InitDefault,
    pub source: InitSource,
}

/// What gives a parameter of an `__init__` the value that a call leaves out.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::lower) enum InitDefault {
    /// Nothing, so each call gives the value.
    Required,
    /// The global that holds the default.
    Value(VarId),
    /// The factory of the field. The global stands for the value that the
    /// call leaves out, and no code reads it.
    Factory(VarId),
}

impl InitDefault {
    fn new(var: Option<VarId>, factory: bool) -> Self {
        match var {
            None => InitDefault::Required,
            Some(var) if factory => InitDefault::Factory(var),
            Some(var) => InitDefault::Value(var),
        }
    }

    /// The global that a call passes in place of the value that it leaves
    /// out.
    fn var(self) -> Option<VarId> {
        match self {
            InitDefault::Required => None,
            InitDefault::Value(var) | InitDefault::Factory(var) => Some(var),
        }
    }

    pub fn is_factory(self) -> bool {
        matches!(self, InitDefault::Factory(_))
    }
}

/// What a parameter of an `__init__` is.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::lower) enum InitSource {
    /// The field at the index in [`Declared::fields`].
    Field(FieldId),
    InitVar,
}

/// The form of a dataclass, as [`Lowering::dataclass_form`] gives it.
pub(super) struct DataclassForm<'a> {
    /// The name and the type of each field of the body.
    pub(super) checked: Checked,
    /// The name and the type of each `InitVar` of the body.
    pub(super) init_vars: Checked,
    pub(super) methods: Vec<Method<'a>>,
    /// What [`Declared::init_order`] holds.
    pub(super) init_order: Vec<(&'a str, bool)>,
}

/// The parameters of the `__init__` of a dataclass, as
/// [`Lowering::init_params`] gives them.
pub(super) struct InitParams {
    /// The rep and the default of each parameter.
    pub(super) params: Vec<(Rep, Option<VarId>)>,
    /// The value that the code gives each field, and `None` for a field
    /// that it leaves alone.
    pub(super) values: Vec<Option<Expr>>,
    /// The value of each `InitVar`, which goes to `__post_init__`.
    pub(super) init_vars: Vec<Expr>,
}

/// The options of a field of a dataclass, which `field()` gives.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::lower) struct FieldOptions {
    /// `false` for `init=False`, which leaves the field out of the
    /// parameters of the `__init__`.
    pub init: bool,
    /// `false` for `repr=False`, which leaves the field out of the `repr`.
    pub repr: bool,
    /// `false` for `compare=False`, which leaves the field out of `==`, of
    /// the order and of the `hash`.
    pub compare: bool,
    /// `true` for `default_factory`, whose call gives the field a new
    /// `list`, `dict` or `set`.
    pub factory: bool,
}

impl Default for FieldOptions {
    fn default() -> Self {
        FieldOptions {
            init: true,
            repr: true,
            compare: true,
            factory: false,
        }
    }
}

impl Default for Options {
    fn default() -> Self {
        Options {
            eq: true,
            order: false,
            frozen: false,
            unsafe_hash: false,
            kw_only: false,
        }
    }
}

impl<'a> Lowering<'a, '_> {
    /// The function that gives the `repr` of an object of exactly
    /// `class`, which takes the `__repr__` that the decorator of `owner`
    /// writes, and writes `Tempo(horas=1, minutos=0)` with the name of the
    /// class and the `repr` of each field of `owner`. As in CPython, the
    /// function `wrapper` of `reprlib` calls the function `__repr__` that
    /// the module `dataclasses` writes, and each one has a frame in a
    /// traceback.
    pub(super) fn dataclass_repr(&self, class: ClassId, owner: ClassId) -> Result<FuncId, Error> {
        let (name, fields) = {
            let classes = self.classes.borrow();
            let declared = classes.get(owner);
            let name = classes.get(class).def().name.to_string();
            (name, declared.fields.clone())
        };
        let params = vec![Rep::Object(class)];
        let wrapper = self.reserve(params.clone(), Rep::Str);
        let repr = self.reserve(params, Rep::Str);
        // A field may hold an object of the class itself.
        self.classes.borrow_mut().get_mut(class).funcs.repr = Some(wrapper);
        let (wrapper_site, repr_site) = self.repr_sites(owner);
        // The `wrapper` of `reprlib.recursive_repr` gives `...` for an
        // object whose `repr` runs.
        let call = generated_call(repr, vec![own(class)], Rep::Str, wrapper_site);
        self.define(
            wrapper,
            true,
            vec![Stmt::Return(Some(Expr::IfElse {
                cond: Box::new(Expr::InRepr(Box::new(own(class)))),
                then: Box::new(Expr::Str("...".to_owned())),
                else_: Box::new(Expr::DuringRepr {
                    object: Box::new(own(class)),
                    value: Box::new(call),
                }),
            }))],
        );
        let mut parts = vec![Expr::Str(format!("{name}("))];
        let shown = self.fields_where(owner, |options| options.repr);
        for (n, i) in shown.into_iter().enumerate() {
            if n > 0 {
                parts.push(Expr::Str(", ".to_owned()));
            }
            let name = &fields.get(i.index()).expect("a field").name;
            parts.push(Expr::Str(format!("{name}=")));
            let value = self.repr_at(self.own_field(class, i), repr_site);
            parts.push(self.or_abandon(repr, value, || {
                self.classes.borrow_mut().get_mut(class).funcs.repr = None;
            })?);
        }
        parts.push(Expr::Str(")".to_owned()));
        self.define(
            repr,
            true,
            vec![Stmt::Return(Some(Expr::Join {
                parts,
                site: repr_site,
            }))],
        );
        Ok(wrapper)
    }

    /// The line of the code of the method `name` in the text that the
    /// module `dataclasses` writes for `class`. The text defines
    /// `__create_fn__` on its first line, and then each method that the
    /// decorator writes, in order.
    fn dataclass_line(&self, class: ClassId, name: &str) -> usize {
        let Kind::Dataclass(options) = self.classes.borrow().get(class).kind else {
            unreachable!("a dataclass")
        };
        let post_init = usize::from(self.method(class, "__post_init__").is_some());
        // The `__init__` has `pass` when it has no other line.
        let init = (self.assigned_fields(class) + post_init).max(1);
        let mut line = 1;
        for (method, lines, code) in options.methods(init) {
            if method == name {
                return line + code;
            }
            line += lines;
        }
        unreachable!("a method that the decorator writes")
    }

    /// The site of the line `line` of the code of the method `name` that
    /// the module `dataclasses` writes for `class`, from 0. The text of the
    /// method has the file `<string>`.
    pub(in crate::lower) fn dataclass_site(&self, class: ClassId, name: &str, line: usize) -> Site {
        let line = self.dataclass_line(class, name) + line;
        self.add_site(
            format!("<string>\n{name}"),
            line,
            format!("  File \"<string>\", line {line}, in {name}\n"),
        )
    }

    /// The call `call` of the `__init__` of `class`, a dataclass, with
    /// `object` as `self`.
    pub(super) fn dataclass_reinit(
        &self,
        call: &ast::ExprCall,
        object: Expr,
        class: ClassId,
    ) -> Result<Expr, Error> {
        // The struct of a frozen dataclass keeps its fields immutable.
        if !self.classes.borrow().get(class).kind.is_assignable() {
            return Err(unsupported(call, "super().__init__ of a frozen dataclass"));
        }
        let bound = self.bound_fields(call, class);
        let init = self.reinit_at(call, class)?;
        self.call_self(call, object, init, Some(class), &bound)
    }

    /// The function [`Declared::reinit`] of `class` for a call at `node`.
    pub(in crate::lower) fn reinit_at(
        &self,
        node: &impl Ranged,
        class: ClassId,
    ) -> Result<FuncId, Error> {
        // The object is one more parameter.
        if self.init_param_count(class) >= MAX_PARAMS {
            let what = "a call of an __init__ with 1000 parameters after self";
            return Err(unsupported(node, what));
        }
        Ok(self.reinit(class))
    }

    /// The count of the parameters of [`Self::init_params`] for `class`,
    /// with a flag for each field with a factory.
    pub(super) fn init_param_count(&self, class: ClassId) -> usize {
        let layout = self.init_layout(class);
        let factories = layout.iter().filter(|param| param.default.is_factory());
        layout.len() + factories.count()
    }

    /// The function [`Declared::reinit`] of `class`.
    fn reinit(&self, class: ClassId) -> FuncId {
        if let Some(func) = self.classes.borrow().get(class).funcs.reinit {
            return func;
        }
        // The object comes before the parameters of the fields.
        let InitParams {
            params,
            values,
            init_vars,
        } = self.init_params(class, |i, rep| param(i + 1, rep));
        let (reps, defaults): (Vec<Rep>, Vec<Option<VarId>>) =
            std::iter::once((Rep::Object(class), None))
                .chain(params)
                .unzip();
        let mut body: Vec<Stmt> = (values.into_iter().enumerate())
            .filter_map(|(i, value)| {
                Some(Stmt::SetField {
                    object: param(0, Rep::Object(class)),
                    class,
                    field: FieldId::new(i),
                    value: value?,
                })
            })
            .collect();
        let post_init = self.post_init_call(class, param(0, Rep::Object(class)), init_vars);
        let raises = post_init.is_some()
            || !self
                .fields_where(class, |options| options.factory)
                .is_empty();
        body.extend(post_init.map(Stmt::Expr));
        body.push(Stmt::Return(Some(Expr::None)));
        // The function assigns the fields, and raises only in the call of a
        // factory or of `__post_init__`, which has a site.
        let fills = defaults.into_iter().map(Fill::from).collect();
        let func = self.reserve_with(reps, Rep::None, fills, raises);
        self.define(func, raises, body);
        self.classes.borrow_mut().get_mut(class).funcs.reinit = Some(func);
        func
    }

    /// The parameter in [`Self::init_layout`] of each argument of `call`, a
    /// call of the `__init__` of `class`, a dataclass or a `NamedTuple`.
    pub(super) fn bound_fields(&self, call: &ast::ExprCall, class: ClassId) -> Vec<Option<usize>> {
        let layout = self.init_layout(class);
        let keyword_only = self.keyword_only_fields(class);
        // CPython puts the keyword-only fields after the others.
        let mut params: Vec<(usize, (&str, ParamKind))> = (layout.iter().enumerate())
            .map(|(i, param)| {
                let kind = match keyword_only.contains(param.name.as_str()) {
                    true => ParamKind::KeywordOnly,
                    false => ParamKind::Positional,
                };
                (i, (param.name.as_str(), kind))
            })
            .collect();
        params.sort_by_key(|(_, (_, kind))| *kind == ParamKind::KeywordOnly);
        let (places, params): (Vec<usize>, Vec<_>) = params.into_iter().unzip();
        (bound_params(call, &params).into_iter())
            .map(|param| places.get(param?).copied())
            .collect()
    }

    /// The parameters of the `__init__` of `class`, a dataclass or a
    /// `NamedTuple`, in the order of CPython, without `self`.
    pub(in crate::lower) fn init_layout(&self, class: ClassId) -> Vec<InitParam> {
        let classes = self.classes.borrow();
        let declared = classes.get(class);
        let param = |id: FieldId| {
            let field = declared.field(id);
            (field.options.init).then(|| InitParam {
                name: field.name.clone(),
                rep: field.rep,
                default: InitDefault::new(field.default, field.options.factory),
                source: InitSource::Field(id),
            })
        };
        let Some(data) = declared.dataclass_data() else {
            return (self.field_ids(class)).filter_map(param).collect();
        };
        (data.init_order.iter())
            .filter_map(|(name, _)| {
                if let Some(field) = classes.field_index(class, name) {
                    return param(field);
                }
                let init_var = (declared.init_vars.iter())
                    .find(|init_var| init_var.name == *name)
                    .expect("a field or an InitVar of the class");
                Some(InitParam {
                    name: init_var.name.clone(),
                    rep: init_var.rep,
                    default: InitDefault::new(init_var.default, false),
                    source: InitSource::InitVar,
                })
            })
            .collect()
    }

    /// The index of each field of `class`, a dataclass, whose options
    /// `keep` takes.
    pub(in crate::lower) fn fields_where(
        &self,
        class: ClassId,
        keep: impl Fn(FieldOptions) -> bool,
    ) -> Vec<FieldId> {
        (self.classes.borrow().get(class).fields.iter())
            .enumerate()
            .filter(|(_, field)| keep(field.options))
            .map(|(i, _)| FieldId::new(i))
            .collect()
    }

    /// The index of each field of `class`, a dataclass, that its `__init__`
    /// leaves alone, which has a default in the class when `default` is
    /// `true` and has none when `default` is `false`.
    fn left_alone(&self, class: ClassId, default: bool) -> Vec<FieldId> {
        let fields = self.fields_where(class, |options| !options.init && !options.factory);
        let classes = self.classes.borrow();
        let declared = classes.get(class);
        (fields.into_iter())
            .filter(|field| declared.field(*field).default.is_some() == default)
            .collect()
    }

    /// The parameters of the `__init__` of `class`, a dataclass, as the
    /// rep and the default of each one, together with the value that the
    /// code of the `__init__` gives each field, where `param` gives the
    /// parameter at an index. After the parameters of [`Self::init_layout`]
    /// come the ones that tell whether the call gives each field of a
    /// factory, which [`Self::fill_factories`] writes. A field that the call
    /// leaves out, or with `init=False`, takes a new value from its factory. The code
    /// leaves alone a field with `init=False` without a factory, and `None`
    /// stands for it. Such a field reads the default from the class, which
    /// an object takes as the first value.
    fn init_params(&self, class: ClassId, param: impl Fn(usize, Rep) -> Expr) -> InitParams {
        let fields: Vec<(Rep, FieldOptions)> = {
            let classes = self.classes.borrow();
            let declared = classes.get(class);
            (declared.fields.iter())
                .map(|field| (field.rep, field.options))
                .collect()
        };
        let layout = self.init_layout(class);
        let place = |i| {
            (layout.iter())
                .position(|param| param.source == InitSource::Field(i))
                .expect("a parameter")
        };
        let mut flags = Vec::new();
        let mut values = Vec::new();
        let mut line = 0;
        for (i, (rep, options)) in fields.into_iter().enumerate() {
            let site = || self.dataclass_site(class, "__init__", line);
            let given = || param(place(FieldId::new(i)), rep);
            let value = match (options.init, options.factory) {
                (true, false) => Some(given()),
                (true, true) => {
                    let flag = param(layout.len() + flags.len(), Rep::Bool);
                    // The call writes each flag, and no code reads this
                    // variable.
                    flags.push((
                        Rep::Bool,
                        Some(self.vars.borrow_mut().add_unnamed(Rep::Bool)),
                    ));
                    Some(Expr::IfElse {
                        cond: Box::new(flag),
                        then: Box::new(given()),
                        else_: Box::new(self.factory_value(rep, site())),
                    })
                }
                (false, true) => Some(self.factory_value(rep, site())),
                (false, false) => None,
            };
            if value.is_some() {
                line += 1;
            }
            values.push(value);
        }
        let init_vars = (layout.iter().enumerate())
            .filter(|(_, init_var)| init_var.source == InitSource::InitVar)
            .map(|(at, init_var)| param(at, init_var.rep))
            .collect();
        let params = (layout.iter())
            .map(|param| (param.rep, param.default.var()))
            .chain(flags)
            .collect();
        InitParams {
            params,
            values,
            init_vars,
        }
    }

    /// The call `call` of the member `member` of `dataclasses`, through
    /// `imported`. The compiler takes `replace`.
    pub(in crate::lower) fn dataclasses_call(
        &self,
        call: &ast::ExprCall,
        read: KnownRead,
        member: &str,
    ) -> Result<Expr, Error> {
        let value = match member {
            "replace" => self.dataclass_replace(call)?,
            _ => return Err(unsupported(call, "a call of this name of dataclasses")),
        };
        self.after_known_read(read, value)
    }

    /// `replace(obj, **changes)`, a new object of the class of `obj`, a
    /// dataclass, whose `__init__` takes each `InitVar` and each field
    /// with `init` from `changes`, or else the field from `obj` and the
    /// `InitVar` from its default. As in CPython, the `__init__` runs in
    /// the frames of `replace` and `_replace` of `dataclasses.py`. The
    /// compiler refuses a change that `_replace` or the `__init__` of a
    /// class that `obj` may be rejects with `TypeError`.
    fn dataclass_replace(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let refuse = || unsupported(call, "a call of replace with these arguments");
        let [obj] = &*call.arguments.args else {
            return Err(refuse());
        };
        let names: Vec<&str> = (call.arguments.keywords.iter())
            .map(|keyword| keyword.arg.as_ref().map(ast::Identifier::as_str))
            .collect::<Option<_>>()
            .ok_or_else(refuse)?;
        let target = self.expr(obj)?;
        let class = match target.rep() {
            Rep::Object(class) if self.is_dataclass(class) => class,
            _ => {
                return Err(self.unsupported_type(obj, "a call of replace on a value of this type"));
            }
        };
        if !(self.descendants(class).into_iter()).all(|class| self.is_dataclass(class)) {
            return Err(unsupported(
                obj,
                "a call of replace on an object that may be of a class without the decorator",
            ));
        }
        let values = (call.arguments.keywords.iter())
            .map(|keyword| self.expr(&keyword.value))
            .collect::<Result<Vec<_>, _>>()?;
        let changed: Vec<Rep> = values.iter().map(Expr::rep).collect();
        let values: Vec<Expr> = (values.into_iter())
            .map(|value| self.as_arg(value))
            .collect();
        let reps: Vec<Rep> = std::iter::once(Rep::Object(class))
            .chain(values.iter().map(Expr::rep))
            .collect();
        let change = |name: &str, rep: Rep| -> Result<Option<Expr>, Error> {
            let Some(k) = names.iter().position(|n| *n == name) else {
                return Ok(None);
            };
            let value = match changed.get(k).expect("a change") {
                Rep::None => Expr::None,
                rep => param(1 + k, *rep),
            };
            let value = self.coerce(value, rep).ok_or_else(refuse)?;
            Ok(Some(value))
        };
        let [outer_site, inner_site] = REPLACE_FRAMES
            .map(|(name, line, code)| self.library_site(DATACLASSES, name, line, code));
        let object = || param(0, Rep::Object(class));
        let arms = (self.descendants(class).into_iter()).map(|exact| (exact, exact));
        let switch = try_switch(object, arms, |exact, _| {
            let own = || Expr::AsExact {
                value: Box::new(object()),
                class: exact,
            };
            let layout = self.init_layout(exact);
            let factories = layout
                .iter()
                .filter(|param| param.default.is_factory())
                .count();
            // `_replace` raises for a field with `init=False` and for an
            // `InitVar` without a default, and the `__init__` for any other
            // name.
            if !(names.iter()).all(|name| layout.iter().any(|param| param.name == *name)) {
                return Err(refuse());
            }
            let mut args = Vec::new();
            for InitParam {
                name,
                rep,
                default,
                source,
            } in &layout
            {
                let value = match (change(name, *rep)?, source, default) {
                    (Some(value), _, _) => value,
                    (None, InitSource::Field(i), _) => self.field_at(own(), exact, *i),
                    (None, InitSource::InitVar, InitDefault::Value(default)) => {
                        load_global(*default, *rep)
                    }
                    (None, InitSource::InitVar, _) => return Err(refuse()),
                };
                args.push(value);
            }
            // The call gives each field with `init`.
            args.extend((0..factories).map(|_| Expr::Bool(true)));
            let init = self.class_init(exact);
            let new = generated_call(init, args, Rep::Object(exact), inner_site);
            Ok(vec![Stmt::Return(Some(widen(new, Rep::Object(class))))])
        })?;
        let inner = self.reserve(reps.clone(), Rep::Object(class));
        self.define(inner, true, vec![switch]);
        let outer = self.reserve(reps.clone(), Rep::Object(class));
        let args = (reps.iter().enumerate())
            .map(|(i, rep)| param(i, *rep))
            .collect();
        let forward = generated_call(inner, args, Rep::Object(class), outer_site);
        self.define(outer, true, vec![Stmt::Return(Some(forward))]);
        Ok(generated_call(
            outer,
            std::iter::once(target).chain(values).collect(),
            Rep::Object(class),
            self.site(call.range()),
        ))
    }

    /// The call at the end of the `__init__` of `class`, a dataclass, of
    /// the `__post_init__` of `object` with `init_vars`, the values of the
    /// `InitVar`s, and `None` when the class has none. The object may be an
    /// object of a subclass, whose `__post_init__` runs.
    fn post_init_call(&self, class: ClassId, object: Expr, init_vars: Vec<Expr>) -> Option<Expr> {
        let method = self.method(class, "__post_init__")?;
        let func = self.method_slot(class, method);
        let site = self.dataclass_site(class, "__init__", self.assigned_fields(class));
        // The checker proves that each parameter after the `InitVar`s has a
        // default.
        let sig = self.funcs.borrow().get(func).clone();
        let skip = 1 + init_vars.len();
        let init_vars = (init_vars.into_iter().zip(sig.params.iter().skip(1)))
            .map(|(value, rep)| self.coerce(value, *rep).expect("an InitVar of its type"))
            .collect::<Vec<_>>();
        let defaults = (sig.params.iter().zip(&sig.fills).skip(skip))
            .map(|(rep, fill)| fill.load(*rep).expect("a parameter with a default"));
        let args = std::iter::once(object)
            .chain(init_vars)
            .chain(defaults)
            .collect();
        Some(generated_call(func, args, Rep::None, site))
    }

    /// The count of the fields that the `__init__` that the module
    /// `dataclasses` writes for `class` assigns, each on a line of its
    /// own.
    fn assigned_fields(&self, class: ClassId) -> usize {
        self.fields_where(class, |options| options.init || options.factory)
            .len()
    }

    /// The class of the `list`, the `dict` or the `set` that a factory of
    /// a field of `rep` gives, and `None` for another rep.
    pub(super) fn factory_class(&self, rep: Rep) -> Option<ClassId> {
        let class = rep.class()?;
        (self.is_prelude_class(class, PreludeClass::List)
            || self.is_prelude_class(class, PreludeClass::Dict)
            || self.is_prelude_class(class, PreludeClass::Set))
        .then_some(class)
    }

    /// A new value of a field of `rep` from its factory, an empty `list`,
    /// `dict` or `set`, at `site`.
    pub(in crate::lower) fn factory_value(&self, rep: Rep, site: Site) -> Expr {
        let class = self.factory_class(rep).expect("a field of a factory");
        let value = if self.is_prelude_class(class, PreludeClass::List) {
            self.new_done(class, [Vec::new()], site)
        } else {
            self.new_copy(class, Vec::new(), site)
        };
        widen(value, rep)
    }

    /// Writes in `args`, the arguments of `call`, a call of the `__init__`
    /// of `class`, a dataclass, whether the call gives each field of a
    /// factory, as [`Self::init_params`] says. The arguments after the
    /// ones of `call` are the defaults.
    pub(super) fn fill_factories(&self, class: ClassId, call: &ast::ExprCall, args: &mut CallArgs) {
        let given = call.arguments.len();
        let layout = self.init_layout(class);
        let flags = (layout.iter().enumerate())
            .filter(|(_, param)| param.default.is_factory())
            .map(|(i, _)| i);
        for (k, param) in flags.enumerate() {
            let given = args.place(param) < given;
            *args.get_mut(layout.len() + k) = Expr::Bool(given);
        }
    }

    /// The first value of the field at `field` of an object of `class`, a
    /// dataclass, which the `__init__` leaves alone. It is the default that
    /// the class holds. A field without a default gets its value from the
    /// `__post_init__`, as [`Self::check_post_init_of`] proves, and no read
    /// sees the first one.
    fn field_default(&self, class: ClassId, field: FieldId) -> Expr {
        let (var, rep) = {
            let classes = self.classes.borrow();
            let field = classes.get(class).field(field);
            (field.default, field.rep)
        };
        match var {
            Some(var) => load_global(var, rep),
            None => self.unset(rep),
        }
    }

    /// Checks that the `__post_init__` of `class`, a dataclass, takes the
    /// value of each `InitVar` in its place and has a default for each
    /// other parameter. CPython raises `TypeError` otherwise, and the
    /// checker tests the `__post_init__` of the body alone.
    fn check_post_init_params(&self, class: ClassId) -> Result<(), Error> {
        let Some(post_init) = self.method(class, "__post_init__") else {
            return Ok(());
        };
        let count = self.classes.borrow().get(class).init_vars.len();
        let parameters = &post_init.def.parameters;
        let positional = (parameters.posonlyargs.iter())
            .chain(&parameters.args)
            .skip(1);
        let fits = parameters.vararg.is_none()
            && parameters.kwarg.is_none()
            && positional.clone().count() >= count
            && positional.skip(count).all(|param| param.default.is_some())
            && parameters
                .kwonlyargs
                .iter()
                .all(|param| param.default.is_some());
        if fits {
            return Ok(());
        }
        let def = self.classes.borrow().get(class).def();
        Err(unsupported(
            def,
            "a dataclass whose __post_init__ does not take its InitVars",
        ))
    }

    /// The `InitVar`s of `class`, as [`Declared::init_vars`] says, where
    /// the class has `fields`. The `InitVar`s of the base come first.
    pub(super) fn declare_init_vars(
        &self,
        class: ClassId,
        fields: &[Field],
    ) -> Result<Vec<InitVar>, Error> {
        let (def, base, own) = {
            let classes = self.classes.borrow();
            let declared = classes.get(class);
            let base = declared
                .base
                .map(|base| classes.get(base).init_vars.clone());
            let own = declared
                .dataclass_data()
                .map(|data| data.own_init_vars.clone());
            (declared.def(), base, own.unwrap_or_default())
        };
        let mut init_vars = base.unwrap_or_default();
        // CPython keeps the place of a name that the base declares, with
        // the kind of the subclass.
        for Field { name, .. } in fields {
            if init_vars.iter().any(|init_var| init_var.name == *name) {
                let message = "a field of the name of an InitVar of the base";
                return Err(match find_annotation(def, name) {
                    Some(node) => unsupported(node, message),
                    None => unsupported(&def.name, message),
                });
            }
        }
        for (name, shape) in own {
            let node = annotation_of(def, &name);
            if fields.iter().any(|field| field.name == name)
                || init_vars.iter().any(|init_var| init_var.name == name)
            {
                return Err(unsupported(node, "an InitVar of a name of the base"));
            }
            let rep = self
                .rep_of(Some(shape))
                .filter(|rep| *rep != Rep::None)
                .ok_or_else(|| {
                    self.unsupported_type_of(node, "an InitVar of this type", &*node.annotation)
                })?;
            let default = node
                .value
                .is_some()
                .then(|| self.vars.borrow_mut().add_unnamed(rep));
            init_vars.push(InitVar { name, rep, default });
        }
        Ok(init_vars)
    }

    /// Checks that the `__post_init__` of `class`, a dataclass, gives a
    /// value to each field with `init=False` and without a default before
    /// a read of the field and before `self` escapes. Without a value, a
    /// read of the field raises `AttributeError` in CPython.
    pub(super) fn check_post_init_of(&self, class: ClassId) -> Result<(), Error> {
        self.check_post_init_params(class)?;
        let names: Vec<String> = {
            let classes = self.classes.borrow();
            let declared = classes.get(class);
            (self.left_alone(class, false).into_iter())
                .map(|field| declared.field(field).name.clone())
                .collect()
        };
        let Some(first) = names.first() else {
            return Ok(());
        };
        let def = self.classes.borrow().get(class).def();
        let refuse = |name: &str| {
            let (node, path) = (self.ancestors(Some(class)).into_iter())
                .find_map(|(unit, def)| Some((find_annotation(def, name)?.range(), unit.path)))
                .unwrap_or((def.range(), self.context.unit.get().path));
            unsupported(
                &node,
                "a field with init=False and without a default that __post_init__ may leave \
                 without a value",
            )
            .in_file(path)
        };
        let post_init = self.classes.borrow().find_method(class, "__post_init__");
        let Some((owner, post_init)) = post_init else {
            return Err(refuse(first));
        };
        let fields: Vec<String> = {
            let classes = self.classes.borrow();
            (classes.get(class).fields.iter())
                .map(|field| field.name.clone())
                .collect()
        };
        let fields: Vec<&str> = fields.iter().map(String::as_str).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let unit = self.classes.borrow().get(owner).unit();
        let unset = unit.name_file(post_init_unset(post_init.def, &fields, &names))?;
        match unset.first() {
            Some(name) => Err(refuse(name)),
            None => Ok(()),
        }
    }

    /// A new object of `class`, a class without the decorator, whose
    /// `__init__` is the one that the decorator of `owner` writes, with the
    /// arguments of `call`.
    pub(super) fn inherited_init(
        &self,
        call: &ast::ExprCall,
        (class, owner): (ClassId, ClassId),
    ) -> Result<Expr, Error> {
        let mut stmts = Vec::new();
        let object = self.hold(&mut stmts, Expr::Empty(class));
        stmts.extend(self.assign_field_defaults(class, || read(object)));
        let bound = self.bound_fields(call, owner);
        let init = self.reinit_at(call, owner)?;
        stmts.push(Stmt::Expr(self.call_self(
            call,
            read(object),
            init,
            Some(owner),
            &bound,
        )?));
        Ok(Expr::block(stmts, read(object)))
    }

    /// The assignment to each field of `object`, a new object of `class`,
    /// that a dataclass of the chain of the class declares and its
    /// `__init__` leaves alone, of the default that the class holds.
    pub(in crate::lower) fn assign_field_defaults(
        &self,
        class: ClassId,
        object: impl Fn() -> Expr,
    ) -> Vec<Stmt> {
        (self.left_alone(class, true).into_iter())
            .map(|i| Stmt::SetField {
                object: object(),
                class,
                field: i,
                value: self.field_default(class, i),
            })
            .collect()
    }

    /// The function that makes an object of `class`, a dataclass, with the
    /// value of each field in its parameters.
    pub(in crate::lower) fn class_init(&self, class: ClassId) -> FuncId {
        if let Some(func) = self.classes.borrow().get(class).funcs.init {
            return func;
        }
        let InitParams {
            params,
            values,
            init_vars,
        } = self.init_params(class, param);
        let (reps, fills): (Vec<Rep>, _) = (params.into_iter())
            .map(|(rep, default)| (rep, Fill::from(default)))
            .unzip();
        let fields = (values.into_iter().enumerate())
            .map(|(i, value)| value.unwrap_or_else(|| self.field_default(class, FieldId::new(i))))
            .collect();
        let new = Expr::New { class, fields };
        let object = || param(reps.len(), Rep::Object(class));
        let body = match self.post_init_call(class, object(), init_vars) {
            None => vec![Stmt::Return(Some(new))],
            Some(call) => vec![
                Stmt::Assign {
                    targets: vec![Place::Local(VarId::new(reps.len()))],
                    value: new,
                },
                Stmt::Expr(call),
                Stmt::Return(Some(object())),
            ],
        };
        // CPython runs the `__init__` or the `__new__` that the class gets
        // in a frame, which counts against the limit of the recursion. Only
        // the call of a factory or of `__post_init__` has a site, where the
        // frame shows in a traceback.
        let locals = [Rep::Object(class)];
        let func = self.reserve_with(reps, Rep::Object(class), fills, true);
        self.define_with(func, true, &locals, body);
        self.classes.borrow_mut().get_mut(class).funcs.init = Some(func);
        func
    }

    /// The decorator of `def` that is not a marker of `typing`, which has
    /// to be `dataclass`, and `None` when `def` has no other decorator.
    pub(super) fn dataclass<'d>(&self, def: &'d ast::StmtClassDef) -> Option<&'d ast::Decorator> {
        def.decorator_list
            .iter()
            .find(|decorator| !self.is_class_marker(def, decorator))
    }

    /// Checks that the one decorator of `def` other than the markers of
    /// `typing` is `dataclass`, which the compiler takes without arguments
    /// or with options of [`Options`] that are `True` or `False`, and
    /// returns its options. `None` when `def` has no decorator other than
    /// the markers.
    pub(super) fn dataclass_decorator(
        &self,
        def: &ast::StmtClassDef,
    ) -> Result<Option<Options>, Error> {
        let mut decorators = def
            .decorator_list
            .iter()
            .filter(|decorator| !self.is_class_marker(def, decorator));
        let decorator = match (decorators.next(), decorators.next()) {
            (None, _) => return Ok(None),
            (Some(decorator), None) => &decorator.expression,
            _ => return Err(unsupported(def, "a class with these decorators")),
        };
        let (func, arguments) = match decorator {
            ast::Expr::Call(call) => (&*call.func, Some(&call.arguments)),
            func => (func, None),
        };
        if !self.names_dataclass(def, func) {
            return Err(unsupported(decorator, "this decorator of a class"));
        }
        let mut options = Options::default();
        let Some(arguments) = arguments else {
            return Ok(Some(options));
        };
        let refuse = || unsupported(decorator, "a dataclass with these arguments");
        if !arguments.args.is_empty() {
            return Err(refuse());
        }
        for keyword in &arguments.keywords {
            let ast::Expr::BooleanLiteral(value) = &keyword.value else {
                return Err(refuse());
            };
            let option = match keyword.arg.as_ref().map(ast::Identifier::as_str) {
                Some("eq") => &mut options.eq,
                Some("order") => &mut options.order,
                Some("frozen") => &mut options.frozen,
                Some("unsafe_hash") => &mut options.unsafe_hash,
                Some("kw_only") => &mut options.kw_only,
                _ => return Err(refuse()),
            };
            *option = value.value;
        }
        Ok(Some(options))
    }

    /// Checks that `def`, a class with a decorator, with `base` or without
    /// a base, has the form of a dataclass that the compiler takes, and
    /// gives its fields, its `InitVar`s and its methods. `info` is what the
    /// checker gives for the class, and `options` are the options of its
    /// decorator.
    pub(super) fn dataclass_form(
        &self,
        def: &'a ast::StmtClassDef,
        info: &ClassInfo,
        base: Option<ClassId>,
        options: Options,
    ) -> Result<DataclassForm<'a>, Error> {
        if base.is_none() && !self.has_no_base(def, info) {
            return Err(unsupported(def, "a dataclass with a base"));
        }
        let Some(checked) = &info.dataclass_fields else {
            return Err(unsupported(def, "this class"));
        };
        let mut fields = Vec::new();
        let mut init_vars = Vec::new();
        let mut methods = Vec::new();
        for (i, stmt) in def.body.iter().enumerate() {
            match stmt {
                ast::Stmt::FunctionDef(method) if self.is_overload(method) => {}
                // The decorator writes the special methods, and keeps one
                // that the class defines.
                // It keeps an `__init__` too, which assigns the fields itself,
                // and the compiler does not take one.
                ast::Stmt::FunctionDef(method)
                    if is_uncalled(&method.name) && method.name.as_str() != "__post_init__" =>
                {
                    return Err(unsupported(method, "this special method in a dataclass"));
                }
                // CPython raises `TypeError` for a `__hash__` of the body.
                ast::Stmt::FunctionDef(method)
                    if method.name.as_str() == "__hash__" && options.unsafe_hash =>
                {
                    return Err(unsupported(
                        method,
                        "a __hash__ in a dataclass with unsafe_hash",
                    ));
                }
                ast::Stmt::FunctionDef(method) => self.push_method(&mut methods, method)?,
                _ if is_filler(i, stmt) => {}
                // CPython keeps the last annotation of a name, with the
                // value of the last assignment.
                ast::Stmt::AnnAssign(node)
                    if let Some(name) = node.target.as_name_expr()
                        && !std::ptr::eq(annotation_of(def, &name.id), node) =>
                {
                    return Err(unsupported(stmt, "a dataclass field annotated twice"));
                }
                // A `ClassVar` gives the class an attribute, not a field, and
                // `KW_ONLY` makes the fields after it keyword-only, which the
                // checker reads.
                ast::Stmt::AnnAssign(node) if self.is_class_var(node) || self.is_kw_only(node) => {}
                ast::Stmt::AnnAssign(
                    node @ ast::StmtAnnAssign {
                        target,
                        simple: true,
                        ..
                    },
                ) => {
                    let ast::Expr::Name(name) = &**target else {
                        return Err(unsupported(stmt, "this statement in a dataclass"));
                    };
                    // The `__init__` of CPython takes `self` and the fields.
                    if name.id.as_str() == "self" {
                        return Err(unsupported(stmt, "a field named self"));
                    }
                    fields.push((name.id.as_str(), self.has_default(node)?));
                    if self.is_init_var(node) {
                        if node
                            .value
                            .as_deref()
                            .is_some_and(|v| self.field_call(v).is_some())
                        {
                            return Err(unsupported(stmt, "an InitVar with field()"));
                        }
                        init_vars.push(name.id.as_str());
                    }
                }
                _ => return Err(unsupported(stmt, "this statement in a dataclass")),
            }
        }
        // The fields of the base come first, and a field that the class
        // declares again keeps its place with the default of the class. A
        // class without a decorator takes the fields of its base.
        let mut merged = {
            let classes = self.classes.borrow();
            (base.into_iter())
                .flat_map(|base| classes.chain(base))
                .find_map(|class| classes.get(class).dataclass_data())
                .map(|data| data.init_order.clone())
                .unwrap_or_default()
        };
        for (name, default) in &fields {
            merge_field(&mut merged, name, *default);
        }
        // The checker leaves out of the fields an annotation such as
        // `ClassVar`, which the text alone does not tell apart.
        let agrees = checked.len() == merged.len()
            && checked.iter().zip(&merged).all(|(field, (name, default))| {
                field.name == *name && field.has_default == *default
            });
        if !agrees {
            return Err(unsupported(
                def,
                "a dataclass whose fields the checker computes otherwise",
            ));
        }
        let shape = |name: &str| {
            let field = (checked.iter())
                .find(|field| field.name == name)
                .expect("a field that the checker knows");
            (name.to_owned(), field.shape.clone())
        };
        let own = (fields.iter())
            .filter(|(name, _)| !init_vars.contains(name))
            .map(|(name, _)| shape(name))
            .collect();
        let init_vars = init_vars.into_iter().map(shape).collect();
        Ok(DataclassForm {
            checked: own,
            init_vars,
            methods,
            init_order: merged,
        })
    }

    /// The default of the field that `node` declares in the body of a
    /// dataclass, together with its options. A call of `field` of
    /// `dataclasses` gives them by its arguments, and any other value is
    /// the default.
    pub(super) fn field_spec<'n>(
        &self,
        node: &'n ast::StmtAnnAssign,
    ) -> Result<(Option<&'n ast::Expr>, FieldOptions), Error> {
        let mut options = FieldOptions::default();
        let Some(value) = node.value.as_deref() else {
            return Ok((None, options));
        };
        let Some(call) = self.field_call(value) else {
            return Ok((Some(value), options));
        };
        let refuse = || unsupported(call, "a field with these arguments");
        if !call.arguments.args.is_empty() {
            return Err(refuse());
        }
        let mut default = None;
        for keyword in &call.arguments.keywords {
            let name = keyword.arg.as_ref().map(ast::Identifier::as_str);
            if name == Some("default") {
                default = Some(&keyword.value);
                continue;
            }
            if name == Some("default_factory") {
                let builtin = self.builtin_name(&keyword.value);
                if !matches!(builtin.as_deref(), Some("list" | "dict" | "set")) {
                    return Err(unsupported(
                        &keyword.value,
                        "a default_factory other than list, dict and set",
                    ));
                }
                options.factory = true;
                continue;
            }
            let ast::Expr::BooleanLiteral(flag) = &keyword.value else {
                return Err(refuse());
            };
            let option = match name {
                Some("init") => &mut options.init,
                Some("repr") => &mut options.repr,
                Some("compare") => &mut options.compare,
                // The checker reads `kw_only`, which changes the parameters
                // of the `__init__` alone.
                Some("kw_only") => continue,
                _ => return Err(refuse()),
            };
            *option = flag.value;
        }
        Ok((default, options))
    }

    /// The call of `field` of `dataclasses` that `value` is, through a name
    /// that an import binds before it, and `None` for another value.
    pub(in crate::lower) fn field_call<'v>(
        &self,
        value: &'v ast::Expr,
    ) -> Option<&'v ast::ExprCall> {
        let call = value.as_call_expr()?;
        (self
            .member_before(Known::Dataclasses, &call.func, value.start())
            .as_deref()
            == Some("field"))
        .then_some(call)
    }

    /// Returns `true` if the `__init__` of a dataclass may leave out the
    /// field that `node` declares, `false` otherwise.
    fn has_default(&self, node: &ast::StmtAnnAssign) -> Result<bool, Error> {
        let (default, options) = self.field_spec(node)?;
        Ok(default.is_some() || options.factory || !options.init)
    }

    /// Returns `true` if the annotation of `node` is `InitVar` of
    /// `dataclasses`, `false` otherwise.
    pub(super) fn is_init_var(&self, node: &ast::StmtAnnAssign) -> bool {
        self.annotation_member(Known::Dataclasses, node).as_deref() == Some("InitVar")
    }

    /// Returns `true` if the annotation of `node` is `KW_ONLY` of
    /// `dataclasses`, `false` otherwise.
    pub(in crate::lower) fn is_kw_only(&self, node: &ast::StmtAnnAssign) -> bool {
        self.annotation_member(Known::Dataclasses, node).as_deref() == Some("KW_ONLY")
    }

    /// Returns `true` if `expr` reads the function `dataclass` of the
    /// standard library through a name that an import binds before `def`,
    /// as `dataclass` or `dataclasses.dataclass` does, `false` otherwise.
    fn names_dataclass(&self, def: &ast::StmtClassDef, expr: &ast::Expr) -> bool {
        matches!(
            self.imported_shape(def, expr),
            Some(Shape::Function(func))
                if func.name == "dataclass"
                    && is_module(self.model().db(), func.file, KnownModule::Dataclasses)
        )
    }

    /// The values of the parameters of `init`, the function that makes or
    /// fills an object of `owner`, a dataclass or a `NamedTuple`, after its
    /// first `skip`, for the list and the `dict` that a constructor takes.
    /// `bind` of the prelude binds them, with `receiver` before the fields
    /// as CPython counts it, and the statement goes at the end of `body`.
    /// A field of a factory takes a new value as its default, and its flag
    /// says that it has one.
    pub(in crate::lower) fn field_values(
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
        let fields = self.init_layout(owner);
        let reps = sig.params.get(skip..).unwrap_or_default();
        let fills = sig.fills.get(skip..).unwrap_or_default();
        let self_param = Bound {
            name: receiver.to_owned(),
            kind: ParamKind::Positional,
            default: None,
            rep: Rep::Uniform,
        };
        let params = std::iter::once(self_param)
            .chain((fields.iter().enumerate()).map(|(i, param)| {
                let rep = *reps.get(i).expect("a parameter of each field");
                let default = match param.default.is_factory() {
                    true => Some(self.factory_value(rep, Site::Caller)),
                    false => fills.get(i).and_then(|fill| fill.load(rep)),
                };
                Bound {
                    name: param.name.clone(),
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

    /// Returns `true` if the `__init__` of `class`, a dataclass, takes a
    /// field by name alone, `false` otherwise.
    pub(in crate::lower) fn has_keyword_only_fields(&self, class: ClassId) -> bool {
        !self.keyword_only_fields(class).is_empty()
    }

    /// The names of the fields that the `__init__` of `class`, a dataclass,
    /// takes by name alone, through `kw_only=True`, `KW_ONLY` or
    /// `field(kw_only=...)`. The last class that declares a field says how
    /// the `__init__` takes it.
    fn keyword_only_fields(&self, class: ClassId) -> HashSet<&'a str> {
        let mut names = HashSet::new();
        let chain: Vec<ClassId> = self.classes.borrow().chain(class).collect();
        for class in chain.into_iter().rev() {
            let (kind, def) = {
                let classes = self.classes.borrow();
                let declared = classes.get(class);
                (declared.kind, declared.statement())
            };
            let (Kind::Dataclass(options), Some(def)) = (kind, def) else {
                continue;
            };
            let mut keyword_only = options.kw_only;
            for node in def.body.iter().filter_map(ast::Stmt::as_ann_assign_stmt) {
                if self.is_kw_only(node) {
                    keyword_only = true;
                    continue;
                }
                let Some(name) = node.target.as_name_expr() else {
                    continue;
                };
                let own = (node.value.as_deref())
                    .and_then(|value| self.field_call(value))
                    .and_then(|field| field.arguments.find_keyword("kw_only"))
                    .and_then(|option| option.value.as_boolean_literal_expr());
                match own.map_or(keyword_only, |own| own.value) {
                    true => names.insert(name.id.as_str()),
                    false => names.remove(name.id.as_str()),
                };
            }
        }
        names
    }

    /// The parameters of the `__init__` of `class`, a dataclass or a
    /// `NamedTuple`, each with whether it has a default.
    pub(in crate::lower) fn field_params(&self, class: ClassId) -> Vec<(String, bool)> {
        (self.init_layout(class).into_iter())
            .map(|param| (param.name, param.default != InitDefault::Required))
            .collect()
    }
}

/// Adds the field `name` to `fields`, the name of each field of a dataclass
/// with whether it has a default. A field that `fields` has keeps its
/// place and takes the default.
fn merge_field<'n>(fields: &mut Vec<(&'n str, bool)>, name: &'n str, default: bool) {
    match fields.iter_mut().find(|(field, _)| *field == name) {
        Some(field) => field.1 = default,
        None => fields.push((name, default)),
    }
}

/// Each annotated assignment of the body of `def`, in order, a `ClassVar`, an
/// `InitVar` and a `KW_ONLY` too.
pub(super) fn annotations(def: &ast::StmtClassDef) -> impl Iterator<Item = &ast::StmtAnnAssign> {
    def.body.iter().filter_map(|stmt| match stmt {
        ast::Stmt::AnnAssign(field) => Some(field),
        _ => None,
    })
}

/// The range of the annotated assignment of `name` in the body of `def`.
pub(super) fn annotation_range(def: &ast::StmtClassDef, name: &str) -> Option<TextRange> {
    find_annotation(def, name).map(Ranged::range)
}
