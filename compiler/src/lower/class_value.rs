//! A class as a value, which is an object of the class `Type` of the
//! prelude.

use std::collections::HashMap;

use ruff_python_ast as ast;
use ruff_text_size::Ranged;
use ty_python_semantic::HasType;
use ty_python_semantic::types::lowering::{ClassId as CheckerClass, Shape, expr_shape};

use super::call::is_builtins;
use super::class::{Kind, Objects, generated_call, load_global, widen};
use super::{Error, HeldNode, Lowering, Param, ParamKind, params_of, read, unsupported};
use crate::cpython::Class;
use crate::ir::{ClassId, Expr, FuncId, Literal, Place, Rep, Site, Stmt};

/// The attributes of a class that its object of `Type` holds.
pub(super) const TYPE_FIELDS: [&str; 3] = ["__name__", "__qualname__", "__module__"];

impl<'a, 'db> Lowering<'a, 'db> {
    /// The copy of `Type` of the prelude, the class of a class as a value.
    pub(super) fn type_class(&self) -> ClassId {
        self.prelude_class_named("type", "Type")
    }

    /// Returns `true` if `class` has an object of `Type` as its value,
    /// which a `class` statement of the program other than an `Enum` makes,
    /// `false` otherwise.
    pub(super) fn has_object(&self, class: ClassId) -> bool {
        let declared = self.classes.borrow().get(class).statement.is_some();
        declared && !self.in_prelude() && !self.is_enum(class) && self.copy_file(class).is_none()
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
        let positional = call.arguments.args.len();
        let keywords: Vec<&str> = (call.arguments.keywords.iter())
            .filter_map(|keyword| Some(keyword.arg.as_ref()?.as_str()))
            .collect();
        let site = self.site(call.range());
        let found = (class, exact);
        self.switch_on_class((&call.func, Some(call)), found, call, |arm, held| {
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
                Some((message, args)) => Ok(Err(Stmt::Raise {
                    class: Class::TypeError,
                    arg: Some(self.prelude_call_at("calls", message, args, site)?),
                    site,
                })),
                None => (self.substituting(call, held, || self.construct_object(call, arm, false)))
                    .map(Ok),
            }
        })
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
        self.switch_on_class((&attr.value, Some(call)), found, call, |arm, held| {
            let method = (self.method(arm, &attr.attr))
                .filter(|method| !method.kind.takes_self())
                .ok_or_else(|| unsupported(call, "a call of this method of a class value"))?;
            self.substituting(call, held, || self.class_call(call, (method, arm), false))
                .map(Ok)
        })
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
        self.switch_on_class((&attr.value, None), found, expr, |arm, _| {
            self.class_attribute_value(attr, arm).map(Ok)
        })
    }

    /// The class of the program that `value`, a class of the program, says
    /// together with `exact`, when the value of `node` is one, and `None`
    /// otherwise. A value of `type[A]` may hold a class that descends from
    /// `A`.
    pub(super) fn class_value_of(&self, node: &ast::Expr) -> Option<(ClassId, bool)> {
        if self.in_prelude() {
            return None;
        }
        let (class, exact) = match expr_shape(self.model(), node)? {
            Shape::Class(class) => (class, true),
            Shape::SubclassOf(class) => (class, false),
            _ => return None,
        };
        let class = self.classes.borrow().ids.get(&class).copied()?;
        self.has_object(class).then_some((class, exact))
    }

    /// Runs each argument of `call` into a place of `stmts`, in the order
    /// of the call.
    fn hold_args(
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
    /// or a statement that raises.
    fn switch_on_class<N: HasType + Ranged>(
        &self,
        (value, call): (&ast::Expr, Option<&ast::ExprCall>),
        (class, exact): (ClassId, bool),
        node: &N,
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
        let rep = self
            .rep_of(expr_shape(self.model(), node))
            .ok_or_else(unknown)?;
        let result = self.hidden_var(rep);
        let classes = match exact {
            true => vec![class],
            false => self.classes.borrow().descendants(class),
        };
        let mut arms = Vec::new();
        for class in classes.into_iter().filter(|class| self.has_object(*class)) {
            let stmt = match arm(class, &held)? {
                Ok(value) => Stmt::Assign {
                    targets: vec![result],
                    value: self.coerce(value, rep).ok_or_else(unknown)?,
                },
                Err(raise) => raise,
            };
            arms.push((class, vec![stmt]));
        }
        let type_class = self.type_class();
        let (field, field_rep) = self.named_field(type_class, "first");
        let id = Expr::Field {
            object: Box::new(read(value)),
            class: type_class,
            field,
            rep: field_rep,
        };
        stmts.push(Stmt::Switch {
            value: id,
            arms,
            complete: true,
        });
        Ok(Expr::block(stmts, read((result, rep))))
    }

    /// The parameters of the `__init__` that `call`, a call of a class
    /// value, runs for `class`. An `__init__` with a parameter that the
    /// call does not bind, as `*args`, is unsupported.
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
                    positional_only: 0,
                    positional: self.field_params(class),
                    keyword: Vec::new(),
                },
            ),
            (_, Some((owner, Some(method)))) => {
                let parameters = &method.def.parameters;
                if parameters.vararg.is_some() || parameters.kwarg.is_some() {
                    return Err(unsupported(
                        call,
                        "a call of a class value with this __init__",
                    ));
                }
                let param = |param: Param| (param.name().to_string(), param.default().is_some());
                let params = Params {
                    positional_only: (params_of(method.def).skip(1))
                        .filter(|param| param.kind == ParamKind::PositionalOnly)
                        .count(),
                    positional: (params_of(method.def).skip(1))
                        .filter(|param| param.takes_position())
                        .map(param)
                        .collect(),
                    keyword: (params_of(method.def))
                        .filter(|param| param.kind == ParamKind::KeywordOnly)
                        .map(param)
                        .collect(),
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
                        positional_only: 0,
                        positional: self.field_params(owner),
                        keyword: Vec::new(),
                    },
                )
            }
            (_, None) => Signature::Object,
        })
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
    /// `value`, of `rep`, sets on the first call.
    pub(super) fn define_lazy_global(&self, func: FuncId, rep: Rep, value: Expr) {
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
    }

    /// The object of `Type` for `class`, a class of the program. The
    /// object is a global that the module makes when it starts.
    pub(super) fn class_object(&self, class: ClassId) -> Expr {
        let type_class = self.type_class();
        let mut classes = self.classes.borrow_mut();
        classes.instantiated.insert(type_class);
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
/// of the program named `name`.
pub(super) fn object_literals(class: ClassId, name: &str) -> Vec<Literal> {
    vec![
        Literal::Str(name.to_owned()),
        Literal::Str(name.to_owned()),
        Literal::Str("__main__".to_owned()),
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
struct Params {
    /// How many of [`Self::positional`] take an argument by place alone.
    positional_only: usize,
    /// The parameters that take an argument by place or by name.
    positional: Vec<(String, bool)>,
    /// The parameters that take an argument by name alone.
    keyword: Vec<(String, bool)>,
}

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
                None if named(&params.keyword, keyword).is_some() => {}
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
        if positional > params.positional.len() {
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
