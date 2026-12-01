//! A class as a value, which is an object of the class `Type` of the
//! prelude.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;
use ty_python_semantic::HasType;
use ty_python_semantic::types::lowering::{ClassId as CheckerClass, Shape, expr_shape};

use super::call::is_builtins;
use super::class::{Kind, generated_call, load_global, widen};
use super::{Error, Lowering, read, unsupported};
use crate::cpython::Class;
use crate::ir::{ClassId, Expr, Literal, Place, Rep, Site, Stmt};

/// The attributes of a class that its object of `Type` holds.
const TYPE_FIELDS: [&str; 3] = ["__name__", "__qualname__", "__module__"];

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

    /// Returns `true` if `attr` is an attribute of `class`, a class of the
    /// program, a builtin or a `TypedDict`, that its object of `Type`
    /// holds, `false` otherwise.
    pub(super) fn is_value_field(&self, attr: &ast::ExprAttribute, class: &CheckerClass) -> bool {
        let id = self.classes.borrow().ids.get(class).copied();
        match id {
            Some(id) => self.is_type_field(attr, id),
            None => {
                TYPE_FIELDS.contains(&attr.attr.as_str())
                    && (self.is_builtin_class(class) || self.is_typed_dict_class(class))
            }
        }
    }

    /// Returns `true` if `attr` is an attribute of `class` that its object
    /// of `Type` holds, `false` otherwise. A class that assigns the name
    /// itself keeps its own.
    pub(super) fn is_type_field(&self, attr: &ast::ExprAttribute, class: ClassId) -> bool {
        TYPE_FIELDS.contains(&attr.attr.as_str())
            && (self.has_object(class) || self.is_enum(class))
            && (self.classes.borrow())
                .inherited(class, attr.attr.as_str())
                .is_none()
    }

    /// The value of `attr`, an attribute that [`Self::is_type_field`]
    /// accepts, in `object`, the object of a class.
    pub(super) fn type_field(
        &self,
        attr: &ast::ExprAttribute,
        object: Expr,
    ) -> Result<Expr, Error> {
        self.stored_attribute(attr, object, self.type_class())
    }

    /// The value of `class`, a class of the program that is an `Enum` or
    /// that [`Self::has_object`] accepts, read at `site`.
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
        let mut stmts = Vec::new();
        let value = self.expr(&call.func)?;
        let value = self.hold(&mut stmts, value);
        let held = self.hold_args(&mut stmts, call)?;
        let positional = call.arguments.args.len();
        let keywords: Vec<&str> = (call.arguments.keywords.iter())
            .filter_map(|keyword| Some(keyword.arg.as_ref()?.as_str()))
            .collect();
        let site = self.site(call.range());
        self.switch_on_class(stmts, (value, (class, exact)), call, |arm| {
            let error = match self.init_signature(call, arm)? {
                Signature::Object if positional + keywords.len() > 0 => {
                    let name = self.classes.borrow().get(arm).name().to_owned();
                    Some(format!("{name}() takes no arguments"))
                }
                Signature::Object => None,
                Signature::Params(name, params) => {
                    binding_error(&name, &params, positional, &keywords)
                }
            };
            match error {
                Some(text) => Ok(Err(Stmt::Raise {
                    class: Class::TypeError,
                    arg: Some(Expr::Str(text)),
                    site,
                })),
                None => self
                    .with_held(&held, || self.construct_object(call, arm))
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
        (class, exact): (ClassId, bool),
    ) -> Result<Expr, Error> {
        let mut stmts = Vec::new();
        let value = self.expr(&attr.value)?;
        let value = self.hold(&mut stmts, value);
        let held = self.hold_args(&mut stmts, call)?;
        self.switch_on_class(stmts, (value, (class, exact)), call, |arm| {
            let method = (self.method(arm, &attr.attr))
                .filter(|method| !method.kind.takes_self())
                .ok_or_else(|| unsupported(call, "a call of this method of a class value"))?;
            self.with_held(&held, || self.class_call(call, method, arm))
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
        (class, exact): (ClassId, bool),
    ) -> Result<Expr, Error> {
        if self.is_type_field(attr, class) {
            return self.type_field(attr, self.expr(&attr.value)?);
        }
        let mut stmts = Vec::new();
        let value = self.expr(&attr.value)?;
        let value = self.hold(&mut stmts, value);
        let site = self.site(attr.range());
        self.switch_on_class(stmts, (value, (class, exact)), expr, |arm| {
            self.class_attribute_value(attr, arm, site).map(Ok)
        })
    }

    /// The class of the program that `value`, a class of the program, says
    /// together with `exact`, when the value of `node` is one, and `None`
    /// otherwise. A value of `type[A]` may hold a class that descends from
    /// `A`.
    pub(super) fn class_value_of(&self, node: &ast::Expr) -> Option<(ClassId, bool)> {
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
    ) -> Result<Vec<(Place, Rep)>, Error> {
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
            held.push(self.hold(stmts, value));
        }
        Ok(held)
    }

    /// What `lower` gives with the arguments in `held` in place of the
    /// nodes of the arguments of the call that it lowers.
    fn with_held<T>(&self, held: &[(Place, Rep)], lower: impl FnOnce() -> T) -> T {
        *self.held_args.borrow_mut() = Some(held.to_vec());
        let value = lower();
        *self.held_args.borrow_mut() = None;
        value
    }

    /// `stmts`, then the arm of the class that `value`, a class value of
    /// `class` or of a class that descends from it unless `exact`, holds,
    /// as the value of `node`. An arm gives the value, or a statement that
    /// raises.
    fn switch_on_class<N: HasType + Ranged>(
        &self,
        mut stmts: Vec<Stmt>,
        (value, (class, exact)): ((Place, Rep), (ClassId, bool)),
        node: &N,
        mut arm: impl FnMut(ClassId) -> Result<Result<Expr, Stmt>, Error>,
    ) -> Result<Expr, Error> {
        let type_class = self.type_class();
        let first = (self.classes.borrow())
            .field_index(type_class, "first")
            .expect("the field first of Type");
        let id = Expr::Field {
            object: Box::new(read(value)),
            class: type_class,
            field: first,
            rep: Rep::Int,
        };
        let id = read(self.hold(&mut stmts, id));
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
            let stmt = match arm(class)? {
                Ok(value) => Stmt::Assign {
                    targets: vec![result],
                    value: self.coerce(value, rep).ok_or_else(unknown)?,
                },
                Err(raise) => raise,
            };
            arms.push((class, vec![stmt]));
        }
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
                    positional: self.field_params(class),
                    keyword: Vec::new(),
                },
            ),
            (_, Some((owner, Some(method)))) => {
                let parameters = &method.def.parameters;
                if !parameters.posonlyargs.is_empty()
                    || parameters.vararg.is_some()
                    || parameters.kwarg.is_some()
                {
                    return Err(unsupported(
                        call,
                        "a call of a class value with this __init__",
                    ));
                }
                let param = |param: &ast::ParameterWithDefault| {
                    (param.name().to_string(), param.default.is_some())
                };
                let params = Params {
                    positional: parameters.args.iter().skip(1).map(param).collect(),
                    keyword: parameters.kwonlyargs.iter().map(param).collect(),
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
        let value = if self.is_enum(class) || self.has_object(class) {
            Expr::after(object, self.value_of_class(class, Site::NONE))
        } else {
            let name = self.type_name_of(class, object);
            self.builtin_named(name)
        };
        widen(value, Rep::Object(self.type_class()))
    }

    /// The object of `Type` for the builtin class `name`, which the table
    /// of `Builtins` of the prelude makes on the first read of the name.
    pub(super) fn builtin_object(&self, name: &str) -> Expr {
        self.builtin_named(Expr::Str(name.to_owned()))
    }

    /// [`Self::builtin_object`] for the name that `name` gives.
    fn builtin_named(&self, name: Expr) -> Expr {
        let builtins = self.prelude_class_named("type", "Builtins");
        let rep = Rep::Object(builtins);
        let cached = self.classes.borrow().builtins;
        let func = match cached {
            Some(func) => func,
            None => {
                let var = self.vars.borrow_mut().add_unnamed(rep);
                self.vars.borrow_mut().get_mut(var).flagged = true;
                let func = self.reserve(Vec::new(), rep);
                let table = self.new_copy(builtins, Vec::new(), Site::NONE);
                self.define(
                    func,
                    false,
                    vec![
                        Stmt::If {
                            cond: Expr::Defined(var),
                            then: Vec::new(),
                            else_: vec![Stmt::Assign {
                                targets: vec![Place::Global(var)],
                                value: table,
                            }],
                        },
                        Stmt::Return(Some(load_global(var, rep))),
                    ],
                );
                func
            }
        };
        self.classes.borrow_mut().builtins = Some(func);
        let table = generated_call(func, Vec::new(), rep, Site::NONE);
        let of = (self.method(builtins, "of"))
            .and_then(|method| method.func)
            .expect("the method of of Builtins");
        self.call_own(of, table, vec![name], Site::NONE)
    }

    /// The object of `Type` for `class`, a class of the program. The
    /// object is a global that the module makes when it starts.
    pub(super) fn class_object(&self, class: ClassId) -> Expr {
        let type_class = self.type_class();
        let mut classes = self.classes.borrow_mut();
        classes.instantiated.insert(type_class);
        classes.type_class = Some(type_class);
        let objects = &mut classes.objects;
        let index = match objects.iter().position(|object| *object == class) {
            Some(index) => index,
            None => {
                objects.push(class);
                objects.len() - 1
            }
        };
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
    /// The parameters that take an argument by place or by name.
    positional: Vec<(String, bool)>,
    /// The parameters that take an argument by name alone.
    keyword: Vec<(String, bool)>,
}

/// The text of the `TypeError` that CPython raises for a call of the
/// function `name` with `positional` arguments by place and `keywords`
/// by name, and `None` when `params` take them. CPython tests the names,
/// then the count of the arguments by place, then the missing ones.
fn binding_error(
    name: &str,
    params: &Params,
    positional: usize,
    keywords: &[&str],
) -> Option<String> {
    let named = |list: &[(String, bool)], keyword: &str| {
        list.iter().position(|(param, _)| param == keyword)
    };
    for keyword in keywords {
        match named(&params.positional, keyword) {
            Some(i) if i < positional => {
                return Some(format!(
                    "{name}() got multiple values for argument '{keyword}'"
                ));
            }
            Some(_) => {}
            None if named(&params.keyword, keyword).is_some() => {}
            None => {
                return Some(format!(
                    "{name}() got an unexpected keyword argument '{keyword}'"
                ));
            }
        }
    }
    let plural = |n: usize| if n == 1 { "" } else { "s" };
    // CPython counts `self` among the arguments.
    if positional > params.positional.len() {
        let most = params.positional.len() + 1;
        let least = most
            - params
                .positional
                .iter()
                .filter(|(_, default)| *default)
                .count();
        let takes = match least == most {
            true => format!("{most} positional argument{}", plural(most)),
            false => format!("from {least} to {most} positional arguments"),
        };
        let given = positional + 1;
        let by_name = (keywords.iter())
            .filter(|keyword| named(&params.keyword, keyword).is_some())
            .count();
        let also = match by_name {
            0 => String::new(),
            _ => format!(
                " positional argument{} (and {by_name} keyword-only argument{})",
                plural(given),
                plural(by_name)
            ),
        };
        return Some(format!(
            "{name}() takes {takes} but {given}{also} were given"
        ));
    }
    let missing = |list: &[(String, bool)], first: usize| -> Vec<String> {
        (list.iter().enumerate())
            .filter(|(i, (param, default))| {
                !default && *i >= first && !keywords.contains(&param.as_str())
            })
            .map(|(_, (param, _))| format!("'{param}'"))
            .collect()
    };
    let (missing, kind) = match missing(&params.positional, positional) {
        missing if !missing.is_empty() => (missing, "positional"),
        _ => (missing(&params.keyword, 0), "keyword-only"),
    };
    let list = match missing.as_slice() {
        [] => return None,
        [one] => one.clone(),
        [first, second] => format!("{first} and {second}"),
        [rest @ .., last] => format!("{}, and {last}", rest.join(", ")),
    };
    let count = missing.len();
    Some(format!(
        "{name}() missing {count} required {kind} argument{}: {list}",
        plural(count)
    ))
}
