//! The parameters of the functions: the signature of a `def`, what each parameter
//! takes, and the default that fills it.

use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange};

use super::class::MethodKind;
use super::flow::Bindings;
use super::operators::Op;
use super::reps::TypeArg;
use super::scope::Vars;
use super::shapes::{DefId, Shape, function_info};
use super::{Lowering, Unit, build, unsupported};
use crate::ir::{ClassId, Expr, Rep, VarId};
use crate::{Docstring, Error};

/// What a call needs to know of a function before its body is lowered.
#[derive(Clone)]
pub(super) struct Sig<'a, 'db> {
    /// The file of the function.
    pub(super) unit: &'a Unit<'a, 'db>,
    /// The `def` of the function, and `None` for a function that the
    /// compiler writes, which the lowering has as a [`Func`] from the start.
    pub(super) def: Option<&'a ast::StmtFunctionDef>,
    pub(super) params: Vec<Rep>,
    /// What a call gives each parameter besides an argument that binds to
    /// it.
    pub(super) fills: Vec<Fill>,
    /// The docstring whose examples are the body of the function.
    pub(super) doctest: Option<&'a Docstring>,
    pub(super) ret: Rep,
    /// The rep of each type variable of a copy of a generic function of the
    /// prelude, in the order of the `def`.
    pub(super) types: Vec<(String, TypeArg)>,
    /// The operator of each parameter of the type `Op` of a copy of a
    /// function of the prelude, by the name of the parameter.
    pub(super) ops: Vec<(String, Op)>,
    /// The class that `cls` stands for in the copy of a `classmethod` for
    /// the class, whose function has no parameter for `cls`.
    pub(super) cls: Option<ClassId>,
    /// The rep of the result that the `def` declares, for a method of an
    /// operator that may give `NotImplemented`, whose `ret` is uniform.
    pub(super) declared: Option<Rep>,
    /// The place of the first parameter and the count of the parameters,
    /// for a copy of a function whose `*args` takes one parameter for each
    /// item.
    pub(super) rest_items: Option<(usize, usize)>,
}

impl<'a, 'db> Sig<'a, 'db> {
    /// The signature of a function of `unit` with `def`, `params`, `fills`
    /// and `ret`, with no doctest, no type variable and no operator.
    pub(super) fn new(
        unit: &'a Unit<'a, 'db>,
        def: Option<&'a ast::StmtFunctionDef>,
        (params, fills, ret): (Vec<Rep>, Vec<Fill>, Rep),
    ) -> Self {
        Sig {
            unit,
            def,
            params,
            fills,
            doctest: None,
            ret,
            types: Vec::new(),
            ops: Vec::new(),
            cls: None,
            declared: None,
            rest_items: None,
        }
    }

    /// The place of the parameter of `*args`, if the function has one.
    pub(super) fn rest(&self) -> Option<usize> {
        self.fills.iter().position(|fill| *fill == Fill::Rest)
    }

    /// The place of the parameter of `**kwargs`, if the function has one.
    pub(super) fn keywords(&self) -> Option<usize> {
        self.fills.iter().position(|fill| *fill == Fill::Keywords)
    }

    /// Returns `true` if the function has `*args` or `**kwargs`, `false`
    /// otherwise.
    pub(super) fn gathers(&self) -> bool {
        self.fills.iter().any(|fill| fill.gathers())
    }

    /// The count of the last parameters that a call may leave out, with a
    /// literal default too.
    pub(super) fn trailing_optional(&self) -> usize {
        (self.fills.iter().rev())
            .take_while(|fill| **fill != Fill::Required)
            .count()
    }

    /// The count of the last parameters that have a default of the `def`.
    pub(super) fn trailing_defaults(&self) -> usize {
        (self.fills.iter().rev())
            .take_while(|fill| fill.default().is_some())
            .count()
    }
}

/// What a call gives a parameter of a function besides an argument that
/// binds to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Fill {
    /// Nothing, and a call has to bind an argument to the parameter.
    Required,
    /// The variable of the module that holds the default, which the `def`
    /// gives its value.
    Default(VarId),
    /// The tuple of the positional arguments after the ones that bind to
    /// the parameters before it, as `*args` takes them.
    Rest,
    /// The `dict` of the keyword arguments without a parameter of their
    /// name, as `**kwargs` takes them.
    Keywords,
    /// The literal default of a function of the prelude, whose `def` does
    /// not run, so the call gives the literal itself. The index is the one
    /// of the parameter in the `def`, whose `self` the function of
    /// `plain_init` lacks.
    Literal(usize),
}

impl From<Option<VarId>> for Fill {
    fn from(default: Option<VarId>) -> Self {
        default.map_or(Fill::Required, Fill::Default)
    }
}

impl Fill {
    /// The variable of the default of the parameter, and `None` for a
    /// parameter without one.
    pub(super) fn default(self) -> Option<VarId> {
        match self {
            Fill::Default(var) => Some(var),
            Fill::Required | Fill::Rest | Fill::Keywords | Fill::Literal(_) => None,
        }
    }

    /// The value of the default of the parameter, a value of `rep`, and
    /// `None` for a parameter without one.
    pub(super) fn load(self, rep: Rep) -> Option<Expr> {
        self.default().map(|var| build::load_global(var, rep))
    }

    /// Returns `true` if the parameter takes the arguments that bind to no
    /// other parameter, as `*args` and `**kwargs` do, `false` otherwise.
    pub(super) fn gathers(self) -> bool {
        matches!(self, Fill::Rest | Fill::Keywords)
    }
}

/// The kind of a parameter of a `def`, in the order of the checker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ParamKind {
    PositionalOnly,
    Positional,
    Args,
    KeywordOnly,
    Kwargs,
}

/// A parameter of a `def` together with its kind.
#[derive(Debug, Clone, Copy)]
pub(super) struct Param<'a> {
    pub(super) kind: ParamKind,
    pub(super) param: ast::AnyParameterRef<'a>,
}

impl ParamKind {
    /// Returns `true` if an argument by place goes to a parameter of the
    /// kind, and not to `*args`, `false` otherwise.
    pub(super) fn takes_position(self) -> bool {
        matches!(self, ParamKind::PositionalOnly | ParamKind::Positional)
    }

    /// Returns `true` if an argument by name goes to a parameter of the
    /// kind, and not to `**kwargs`, `false` otherwise.
    pub(super) fn takes_name(self) -> bool {
        matches!(self, ParamKind::Positional | ParamKind::KeywordOnly)
    }

    /// Returns `true` if a parameter of the kind takes the arguments that
    /// bind to no other parameter, as `*args` and `**kwargs` do, `false`
    /// otherwise.
    pub(super) fn gathers(self) -> bool {
        matches!(self, ParamKind::Args | ParamKind::Kwargs)
    }
}

impl<'a> Param<'a> {
    pub(super) fn name(self) -> &'a ast::Identifier {
        self.param.name()
    }

    pub(super) fn default(self) -> Option<&'a ast::Expr> {
        self.param.default()
    }
}

impl Ranged for Param<'_> {
    fn range(&self) -> TextRange {
        self.param.range()
    }
}

/// The most parameters that a wasm engine accepts in a function.
pub(super) const MAX_PARAMS: usize = 1000;

impl Lowering<'_, '_> {
    /// The id of `def`, a function of the file that the lowering is in,
    /// with the rep of each parameter and of the result. A `method` of a
    /// class has its kind. The first parameter of a method whose kind
    /// [`MethodKind::takes_self`] holds an object of the class, and a
    /// `classmethod` has no parameter for `cls`.
    pub(super) fn signature(
        &self,
        def: &ast::StmtFunctionDef,
        method: Option<(ClassId, MethodKind)>,
    ) -> Result<(DefId, Vec<Rep>, Rep), Error> {
        self.signature_of(def, method, true)
    }

    /// [`Self::signature`], where `*args` has a uniform rep in place of its
    /// own unless `rest`. A copy with a parameter for each item of `*args`
    /// does not need the class of the tuple, which the module would have
    /// with its methods.
    pub(super) fn signature_of(
        &self,
        def: &ast::StmtFunctionDef,
        method: Option<(ClassId, MethodKind)>,
        rest: bool,
    ) -> Result<(DefId, Vec<Rep>, Rep), Error> {
        let receiver = method
            .filter(|(_, kind)| kind.takes_self())
            .map(|(class, _)| class);
        let kind = method.map(|(_, kind)| kind);
        check_type_params(def.type_params.as_deref())?;
        // `Lowering::method_kind` checks the decorators of a method.
        let decorated = kind.is_none()
            && (def.decorator_list.iter()).any(|decorator| !self.is_marker(decorator));
        if def.is_async || decorated {
            return Err(unsupported(def, "this def"));
        }
        let parameters = &def.parameters;
        if let Some(param) = params_of(def).nth(MAX_PARAMS) {
            return Err(unsupported(&param, "a def with more than 1000 parameters"));
        }
        let first = params_of(def)
            .next()
            .filter(|param| param.kind.takes_position());
        if receiver.is_some() && first.is_none_or(|param| param.default().is_some()) {
            return Err(unsupported(&**parameters, "a method without self"));
        }
        let classmethod = kind == Some(MethodKind::Class);
        if classmethod {
            let Some(cls) = first.filter(|param| param.default().is_none()) else {
                return Err(unsupported(&**parameters, "a classmethod without cls"));
            };
            // The copies of the method take `cls` for the class of each.
            if Bindings::of(&def.body)
                .assigned
                .contains(cls.name().as_str())
            {
                return Err(unsupported(&cls, "an assignment to cls"));
            }
        }
        let info = function_info(self.model(), def).ok_or_else(|| unsupported(def, "this def"))?;
        // The parameters zip with the ones of the checker by position. The
        // checker gives one for each key of the `TypedDict` of a `**kwargs`.
        if params_of(def).count() != info.params.len() {
            let kwargs = parameters.kwarg.as_deref();
            let node = kwargs.map_or(parameters.range(), Ranged::range);
            return Err(unsupported(&node, "a parameter with Unpack"));
        }
        let params = func_params(def, classmethod)
            .zip(info.params.iter().skip(usize::from(classmethod)))
            .enumerate()
            .map(|(i, (param, info))| {
                if let Some(class) = receiver.filter(|_| i == 0) {
                    return Ok(Rep::Object(class));
                }
                // The checker gives `*args` and `**kwargs` the type of one
                // item.
                let shape = match param.kind {
                    ParamKind::Args if !rest => return Ok(Rep::Uniform),
                    ParamKind::Args => Shape::TupleOf(Box::new(info.shape.clone())),
                    ParamKind::Kwargs => {
                        Shape::Dict(Box::new(Shape::Str), Box::new(info.shape.clone()))
                    }
                    _ => info.shape.clone(),
                };
                let rep = self.rep_of(Some(shape)).ok_or_else(|| {
                    let what = "a parameter of this type";
                    match param.param.annotation() {
                        Some(annotation) => self.unsupported_type_of(&param, what, annotation),
                        None => unsupported(&param, what),
                    }
                })?;
                self.check_self_param(param.name(), rep, &param)?;
                Ok(rep)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let ret = match info.ret {
            // A function of `NoReturn` never returns, and the rep of its
            // result is that of a function without one.
            Shape::None | Shape::Never => Rep::None,
            shape => self.rep_of(Some(shape)).ok_or_else(|| match &def.returns {
                Some(returns) => self.unsupported_type(&**returns, "a result of this type"),
                None => unsupported(&def.name, "a result of this type"),
            })?,
        };
        Ok((info.id, params, ret))
    }

    /// Refuses a parameter `self` as [`check_self`] does, except for one of
    /// a plain class or a dataclass of the program. Its attributes are the
    /// ones of the `self` of a method.
    pub(super) fn check_self_param(
        &self,
        name: &str,
        rep: Rep,
        node: &impl Ranged,
    ) -> Result<(), Error> {
        match rep {
            Rep::Object(class)
                if self.prelude_file(class).is_none()
                    && !self.is_enum(class)
                    && !self.is_fixed_tuple(class) =>
            {
                Ok(())
            }
            _ => check_self(name, rep, node),
        }
    }
}

/// Refuses a type parameter that stands for many types.
pub(super) fn check_type_params(params: Option<&ast::TypeParams>) -> Result<(), Error> {
    for param in params.into_iter().flat_map(|params| params.iter()) {
        let what = match param {
            ast::TypeParam::TypeVar(_) => continue,
            ast::TypeParam::TypeVarTuple(_) => "a TypeVarTuple",
            ast::TypeParam::ParamSpec(_) => "a ParamSpec",
        };
        return Err(unsupported(param, what));
    }
    Ok(())
}

/// The parameters of `def` in the order of the checker, which is the order
/// of the parameters in the `function_info` of the fork and in a frame of
/// CPython. The positional-only parameters come first, then the others
/// that a position fills, then `*args`, the keyword-only parameters and
/// `**kwargs`.
pub(super) fn params_of<'a>(def: &'a ast::StmtFunctionDef) -> impl Iterator<Item = Param<'a>> {
    let parameters = &def.parameters;
    let with_default = |kind| {
        move |param| Param {
            kind,
            param: ast::AnyParameterRef::NonVariadic(param),
        }
    };
    let variadic = |kind| {
        move |param: &'a ast::Parameter| Param {
            kind,
            param: ast::AnyParameterRef::Variadic(param),
        }
    };
    (parameters.posonlyargs.iter())
        .map(with_default(ParamKind::PositionalOnly))
        .chain(
            parameters
                .args
                .iter()
                .map(with_default(ParamKind::Positional)),
        )
        .chain(parameters.vararg.as_deref().map(variadic(ParamKind::Args)))
        .chain(
            parameters
                .kwonlyargs
                .iter()
                .map(with_default(ParamKind::KeywordOnly)),
        )
        .chain(parameters.kwarg.as_deref().map(variadic(ParamKind::Kwargs)))
}

/// The parameters of `def` that its function takes. The function of a
/// `classmethod` has no parameter for `cls`.
pub(super) fn func_params(
    def: &ast::StmtFunctionDef,
    classmethod: bool,
) -> impl Iterator<Item = Param<'_>> {
    params_of(def).skip(usize::from(classmethod))
}

/// The parameter of `params`, the name and the kind of each one, that each
/// argument of `call` binds to, in the order of the source, as
/// [`bound_param`] gives it.
pub(super) fn bound_params(
    call: &ast::ExprCall,
    params: &[(&str, ParamKind)],
) -> Vec<Option<usize>> {
    let of_kind = |kind| params.iter().position(|(_, other)| *other == kind);
    let gathers = (of_kind(ParamKind::Args), of_kind(ParamKind::Kwargs));
    let named =
        |name: &str| (params.iter()).position(|(param, kind)| kind.takes_name() && *param == name);
    (call.arguments.iter_source_order().enumerate())
        .map(|(i, arg)| bound_param(i, &arg, gathers, named))
        .collect()
}

/// [`bound_params`] of the parameters of `def` after the first `skip` ones.
pub(super) fn bound_params_of(
    call: &ast::ExprCall,
    (def, skip): (&ast::StmtFunctionDef, usize),
) -> Vec<Option<usize>> {
    let params: Vec<(&str, ParamKind)> = params_of(def)
        .skip(skip)
        .map(|param| (param.name().as_str(), param.kind))
        .collect();
    bound_params(call, &params)
}

/// The parameter that `arg`, the argument at `i` of a call in the order of
/// the source, binds to, where `rest` and `keywords` are the parameters of
/// `*args` and `**kwargs`, and `named` finds the parameter that takes a
/// name. `None` for a `*xs`, a `**d`, or an argument without a parameter.
pub(super) fn bound_param(
    i: usize,
    arg: &ast::ArgOrKeyword,
    (rest, keywords): (Option<usize>, Option<usize>),
    named: impl FnOnce(&str) -> Option<usize>,
) -> Option<usize> {
    match arg {
        ast::ArgOrKeyword::Arg(ast::Expr::Starred(_)) => None,
        ast::ArgOrKeyword::Arg(_) => Some(rest.map_or(i, |rest| i.min(rest))),
        ast::ArgOrKeyword::Keyword(keyword) => {
            let name = keyword.arg.as_ref()?;
            named(name.as_str()).or(keywords)
        }
    }
}

/// The fill of `param`, a parameter of the rep `rep`. A default gets a new
/// variable of the module in `vars`.
pub(super) fn fill(param: Param, rep: Rep, vars: &mut Vars) -> Fill {
    match (param.kind, param.default()) {
        (ParamKind::Args, _) => Fill::Rest,
        (ParamKind::Kwargs, _) => Fill::Keywords,
        (_, Some(_)) => Fill::Default(vars.add_unnamed(rep)),
        (_, None) => Fill::Required,
    }
}

/// Checks that a function with `count` parameters may be a value, whose
/// code takes the value as one more parameter.
pub(super) fn check_value_params(node: &impl Ranged, count: usize) -> Result<(), Error> {
    if count < MAX_PARAMS {
        return Ok(());
    }
    let what = "a function with more than 999 parameters as a value";
    Err(unsupported(node, what))
}

/// Refuses a variable `self` of a union or of a class, for which a
/// parameter goes by [`Lowering::check_self_param`]. The suggestion of a
/// `NameError` looks for an attribute in the value of `self`, and the
/// compiler knows the attributes of each builtin rep but not which one a
/// union holds, nor the attributes of a class.
pub(super) fn check_self(name: &str, rep: Rep, node: &impl Ranged) -> Result<(), Error> {
    match rep {
        _ if name != "self" => Ok(()),
        Rep::StrOrNone | Rep::Uniform => Err(unsupported(
            node,
            "a variable self of a union or of a number",
        )),
        Rep::Object(_) | Rep::ObjectOrNone(_) => {
            Err(unsupported(node, "a variable self of a class"))
        }
        Rep::I64 | Rep::I32 | Rep::Array(_) => {
            Err(unsupported(node, "a variable self of this type"))
        }
        Rep::Func(_) => Err(unsupported(node, "a variable self of a function")),
        Rep::Int | Rep::Integer | Rep::Float | Rep::Bool | Rep::Str | Rep::None => Ok(()),
    }
}
