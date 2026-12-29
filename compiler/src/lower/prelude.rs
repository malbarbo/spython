//! The functions of the prelude, which the lowering takes from the Python
//! of the package of the prelude when a call reaches them.

use std::rc::Rc;

use ruff_db::files::File;
use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange};
use ty_module_resolver::{ImportingFile, ModuleName, resolve_module};
use ty_python_semantic::Db;

use super::modules::Known;
use super::params::{Fill, ParamKind, Sig, params_of};
use super::prelude_class::PreludeClass;
use super::reps::TypeArg;
use super::shapes::{ClassId as CheckerClass, DefId, Shape, function_info};
use super::{CopyArgs, Loaded, Lowering, Op, PreludeParams, Unit, unsupported};
use crate::Error;
use crate::cpython::names;
use crate::ir::{ArrayId, ClassId, Expr, FuncId, Rep, Site};

/// Each module of the prelude that the database of `file` has, by name. The
/// ones of a [`Known::is_optional`] module come only when `imported` has it,
/// because a program that does not import it never calls them.
pub(super) fn load<'db>(
    db: &'db dyn Db,
    file: File,
    imported: &[Known],
) -> Vec<(&'static str, Loaded<'db>)> {
    let importing = ImportingFile::ResolverFile(db.program_file(file).resolver_file(db));
    ::prelude::FILES
        .iter()
        .filter_map(|(path, _)| {
            let name = path.strip_suffix(".py")?;
            let known = Known::named(name.split_once('_').map_or(name, |(known, _)| known));
            if known.is_some_and(|known| known.is_optional() && !imported.contains(&known)) {
                return None;
            }
            let module = ModuleName::new(&format!("{}.{name}", ::prelude::PACKAGE))?;
            let file = resolve_module(db, importing, &module)?.file(db)?;
            (name != "__init__").then(|| (name, Loaded::new(db, file)))
        })
        .collect()
}

/// The stub of the intrinsics in the database of `file`.
pub(super) fn intrinsics(db: &dyn Db, file: File) -> Option<File> {
    let importing = ImportingFile::ResolverFile(db.program_file(file).resolver_file(db));
    let module = ModuleName::new(&format!("{}.intrinsics", ::prelude::PACKAGE))?;
    resolve_module(db, importing, &module)?.file(db)
}

impl<'a, 'db> Lowering<'a, 'db> {
    /// The call at `node` of the function `name` of the module `module` of
    /// the prelude with `args`, in the copy for the reps of `args`. An
    /// argument converts to the rep of its parameter.
    pub(super) fn prelude_call(
        &self,
        node: &impl Ranged,
        name: (&str, &str),
        args: Vec<Expr>,
    ) -> Result<Expr, Error> {
        let (func, args) = self.prelude_call_args(node, name, args)?;
        let site = self.call_site(func, node);
        Ok(self.prelude_call_of(func, args, site))
    }

    /// [`Self::prelude_call`] with the call at `site`.
    pub(super) fn prelude_call_at(
        &self,
        node: &impl Ranged,
        name: (&str, &str),
        args: Vec<Expr>,
        site: Site,
    ) -> Result<Expr, Error> {
        let (func, args) = self.prelude_call_args(node, name, args)?;
        let site = self.site_if_raises(func, || site);
        Ok(self.prelude_call_of(func, args, site))
    }

    /// The call at `site` of the function `name` of the module `module` of
    /// the prelude, in code that the lowering adds to the program. It
    /// converts nothing, so each argument has the rep of its parameter.
    pub(super) fn prelude_call_exact_at(
        &self,
        (module, name): (&str, &str),
        args: Vec<Expr>,
        site: Site,
    ) -> Result<Expr, Error> {
        let func = self
            .prelude_named(module, name)?
            .expect("a function of the prelude of the compiler");
        Ok(self.prelude_call_of(func, args, site))
    }

    /// A call of `def`, a generic function of the prelude, from the code of
    /// the prelude, with positional arguments.
    pub(super) fn generic_call(&self, call: &ast::ExprCall, def: &DefId) -> Result<Expr, Error> {
        if !call.arguments.keywords.is_empty() {
            return Err(unsupported(call, "a call with these arguments"));
        }
        let given = call
            .arguments
            .args
            .iter()
            .map(|arg| self.expr(arg))
            .collect::<Result<Vec<_>, _>>()?;
        let unit = self.prelude_unit_of(def.file);
        let (func, args) = self
            .generic_args(
                call,
                (unit, &def.name),
                given,
                "a call with these arguments",
            )?
            .expect("a function of the prelude");
        let site = self.call_site(func, call);
        Ok(self.prelude_call_of(func, args, site))
    }

    /// The function `name` of the module `module` of the prelude, in the
    /// copy for the reps of `given`, with `given` as its arguments.
    fn prelude_call_args(
        &self,
        node: &impl Ranged,
        (module, name): (&str, &str),
        given: Vec<Expr>,
    ) -> Result<(FuncId, Vec<Expr>), Error> {
        let unit = self.prelude_unit(module).expect("a module of the prelude");
        self.generic_args(node, (unit, name), given, "a call with these arguments")?
            .ok_or_else(|| unsupported(node, "a builtin that the prelude lacks"))
    }

    /// The function `name` of `unit`, a module of the prelude, in the copy
    /// for the reps of `given`, with `given` as its arguments, as
    /// [`Self::prelude_args`] converts them for the call at `node`. `None`
    /// when the module has no such function.
    fn generic_args(
        &self,
        node: &impl Ranged,
        (unit, name): (&'a Unit<'a, 'db>, &str),
        given: Vec<Expr>,
        count: &str,
    ) -> Result<Option<(FuncId, Vec<Expr>)>, Error> {
        let reps: Vec<Rep> = given.iter().map(Expr::rep).collect();
        let Some((func, params)) = self.prelude_for(node, unit, name, &reps, &given)? else {
            return Ok(None);
        };
        let args = self.prelude_args(node, (func, &params.0), (given, &[]), count)?;
        Ok(Some((func, args)))
    }

    /// `given` as the arguments of `func`, a function of the prelude whose
    /// parameters have the declared types `shapes`, for the call at `node`.
    /// A number of arguments that does not fit is `count`, a construct that
    /// the compiler does not support.
    /// `kinds` gives the [`ArgKind`] of each argument, and an argument
    /// without an entry is [`ArgKind::Other`].
    pub(super) fn prelude_args(
        &self,
        node: &impl Ranged,
        (func, shapes): (FuncId, &[Shape]),
        (given, kinds): (Vec<Expr>, &[ArgKind]),
        count: &str,
    ) -> Result<Vec<Expr>, Error> {
        let params = self.funcs.borrow().get(func).params.clone();
        if given.len() != params.len() {
            return Err(unsupported(node, count));
        }
        (given.into_iter().zip(params.iter().zip(shapes)).enumerate())
            .map(|(i, (value, (rep, shape)))| {
                let kind = kinds.get(i).copied().unwrap_or(ArgKind::Other);
                self.prelude_arg(value, (*rep, shape), kind, node)
                    .ok_or_else(|| unsupported(node, "an argument of this type"))
            })
            .collect()
    }

    /// The `repr` of `value`, a list or a list or `None`, at `site`, which
    /// the module `list` of the prelude gives.
    pub(super) fn list_repr(&self, value: Expr, site: Site) -> Result<Expr, Error> {
        let name = match value.rep() {
            Rep::Object(_) => "repr_of",
            _ => "repr_or_none",
        };
        self.prelude_call_at(&TextRange::default(), ("list", name), vec![value], site)
    }

    /// Lowers the function of the module `list` of the prelude that gives
    /// the `repr` of a list of `rep`, which the `str` of the class `List`
    /// calls when the program writes the list. A list of a value without a
    /// `repr` fails here, at the write, and not in the code of the class.
    pub(super) fn list_repr_func(&self, rep: Rep) -> Result<(), Error> {
        let unit = self
            .prelude_unit("list")
            .expect("the module list of the prelude");
        let object = self.list_or_none(rep).map(Rep::Object).expect("a list");
        self.prelude_for(&TextRange::default(), unit, "repr_of", &[object], &[])?
            .expect("the repr of a list");
        Ok(())
    }

    /// Returns `true` if `def` is a generic function of the prelude,
    /// `false` otherwise.
    pub(super) fn is_generic(&self, def: &DefId) -> bool {
        self.prelude
            .iter()
            .find(|unit| unit.file == def.file)
            .and_then(|unit| unit.defs.get(def.name.as_str()))
            .is_some_and(|def| def.type_params.is_some())
    }

    /// The module of the prelude in `file`.
    pub(super) fn prelude_unit_of(&self, file: File) -> &'a Unit<'a, 'db> {
        self.prelude
            .iter()
            .find(|unit| unit.file == file)
            .expect("a module of the prelude")
    }

    /// The class of the prelude that `class` is, and `None` for another
    /// class.
    pub(super) fn prelude_class_of_type(&self, class: &CheckerClass) -> Option<ClassId> {
        let unit = self.prelude.iter().find(|unit| unit.file == class.file)?;
        self.prelude_class_of(unit, &class.name)
    }

    /// The module `module` of the prelude.
    pub(super) fn prelude_unit(&self, module: &str) -> Option<&'a Unit<'a, 'db>> {
        self.prelude
            .iter()
            .find(|unit| unit.prelude() == Some(module))
    }

    /// Returns `true` if `file` is `exceptions.py` of the prelude, `false`
    /// otherwise.
    pub(super) fn is_exceptions_file(&self, file: File) -> bool {
        self.prelude_unit("exceptions")
            .is_some_and(|unit| unit.file == file)
    }

    /// The module `builtins` of the prelude, when it defines the builtin
    /// function `name`.
    pub(super) fn prelude_builtin(&self, name: &str) -> Option<&'a Unit<'a, 'db>> {
        self.prelude_unit("builtins")
            .filter(|unit| unit.defs.contains_key(name))
    }

    /// The function `name` of the module `module` of the prelude.
    pub(super) fn prelude_named(&self, module: &str, name: &str) -> Result<Option<FuncId>, Error> {
        match self.prelude_unit(module) {
            Some(unit) => self.prelude_func(unit.file, name),
            None => Ok(None),
        }
    }

    /// The call of `func`, a function of the prelude, with one argument for
    /// each parameter.
    fn prelude_call_of(&self, func: FuncId, args: Vec<Expr>, site: Site) -> Expr {
        let funcs = self.funcs.borrow();
        let sig = funcs.get(func);
        debug_assert!(
            args.iter().map(Expr::rep).eq(sig.params.iter().copied()),
            "the arguments of {}",
            sig.def
                .map_or("a function of the compiler", |def| def.name.as_str())
        );
        Expr::Call {
            func,
            order: None,
            args,
            rep: sig.ret,
            site,
            check: None,
        }
    }

    /// The function `name` of `unit`, a module of the prelude, for a call
    /// at `node` with arguments of `args`, with the declared type of each
    /// parameter and the names of its type variables. A generic function
    /// gives the copy for the reps that the arguments give to its type
    /// variables. `None` when the module has no such function.
    pub(super) fn prelude_for(
        &self,
        node: &impl Ranged,
        unit: &'a Unit<'a, 'db>,
        name: &str,
        args: &[Rep],
        given: &[Expr],
    ) -> Result<Option<(FuncId, Rc<PreludeParams>)>, Error> {
        let Some((name, def)) = unit.defs.get_key_value(name) else {
            return Ok(None);
        };
        let key = (unit.file, *name);
        let cached = self.prelude_params.borrow().get(&key).cloned();
        let params = match cached {
            Some(params) => params,
            None => {
                let info =
                    function_info(unit.model, def).ok_or_else(|| unsupported(node, "this call"))?;
                let shapes: Vec<Shape> = info.params.into_iter().map(|param| param.shape).collect();
                let names: Vec<String> = def
                    .type_params
                    .iter()
                    .flat_map(|params| &params.type_params)
                    .map(|param| param.name().to_string())
                    .collect();
                let params = Rc::new((shapes, names));
                self.prelude_params.borrow_mut().insert(key, params.clone());
                params
            }
        };
        let (shapes, names) = &*params;
        let types = type_map(
            names,
            shapes,
            args,
            |array| self.array_arg(array),
            |class, of| self.copy_args(self.copy_as(class, of)),
        )
        .ok_or_else(|| unsupported(node, "a call of a generic function with these types"))?;
        // An argument of the type `Op` is the code of an operator, which
        // the copy of the function takes.
        let ops = params_of(def)
            .zip(shapes)
            .enumerate()
            .filter(|(_, (_, shape))| self.is_op(shape))
            .map(|(i, (param, _))| {
                Op::of_expr(given.get(i))
                    .map(|op| (param.name().to_string(), op))
                    .ok_or_else(|| unsupported(node, "an operator that is not known"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let func = self
            .prelude_copy(unit.file, name, (types, ops))?
            .expect("a function of the module");
        Ok(Some((func, params)))
    }

    /// The function `name` of the module of the prelude in `file`, which
    /// the lowering lowers at the first call. `None` when `file` is not a
    /// module of the prelude, or has no such function.
    fn prelude_func(&self, file: File, name: &str) -> Result<Option<FuncId>, Error> {
        self.prelude_copy(file, name, (Vec::new(), Vec::new()))
    }

    /// The copy of the function `name` of the module of the prelude in
    /// `file` whose type variables have the reps of `types`, and whose
    /// parameters of the type `Op` have the operators of `ops`, as
    /// [`Self::prelude_func`] gives it.
    fn prelude_copy(
        &self,
        file: File,
        name: &str,
        (types, ops): CopyArgs,
    ) -> Result<Option<FuncId>, Error> {
        let Some(unit) = self.prelude.iter().find(|unit| unit.file == file) else {
            return Ok(None);
        };
        let Some((name, def)) = unit.defs.get_key_value(name) else {
            return Ok(None);
        };
        let reps = types.iter().map(|(_, arg)| arg.clone()).collect();
        let codes = ops.iter().map(|(_, op)| *op).collect();
        let (key, def) = ((file, *name, reps, codes), *def);
        if let Some(func) = self.prelude_funcs.borrow().get(&key) {
            return Ok(Some(*func));
        }
        let signature = self.in_context(unit, types.clone(), ops.clone(), || {
            self.signature(def, None)
        });
        let (id, params, ret) = self.mark_prelude_error(signature)?;
        let sig = prelude_sig_of(unit, def, (params, ret), (types, ops));
        // Each copy of a generic function is a function of its own, which
        // no id of the checker names, and so is each copy for an operator.
        let func = if def.type_params.is_some() || !sig.ops.is_empty() {
            self.funcs.borrow_mut().add_generated(sig, true)
        } else {
            self.funcs.borrow_mut().add(id, sig)
        };
        self.prelude_funcs.borrow_mut().insert(key.clone(), func);
        // The body comes now, so the call knows whether the function may
        // raise. A call of the function in its own body takes that it may.
        let (lowered, raises) = self.func(func);
        if let Some(flag) = self.funcs.borrow_mut().raises.get_mut(func.index()) {
            *flag = raises;
        }
        let lowered = self.or_abandon(func, self.mark_prelude_error(lowered), || {
            self.prelude_funcs.borrow_mut().remove(&key);
        })?;
        self.set_code(func, lowered);
        Ok(Some(func))
    }

    /// The signature of the function `name` of the module `module` of the
    /// prelude for its copies with a parameter for each item of `*args`,
    /// which the module does not get by it. The rep of `*args` is uniform.
    pub(super) fn prelude_sig(&self, module: &str, name: &str) -> Result<Sig<'a, 'db>, Error> {
        let unit = self.prelude_unit(module).expect("a module of the prelude");
        let (name, def) = unit
            .defs
            .get_key_value(name)
            .expect("a function of the prelude");
        let key = (unit.file, *name);
        if let Some(sig) = self.prelude_sigs.borrow().get(&key) {
            return Ok(sig.clone());
        }
        let signature = self.in_context(unit, Vec::new(), Vec::new(), || {
            self.signature_of(def, None, false)
        });
        let (_, params, ret) = self.mark_prelude_error(signature)?;
        let sig = prelude_sig_of(unit, def, (params, ret), (Vec::new(), Vec::new()));
        self.prelude_sigs.borrow_mut().insert(key, sig.clone());
        Ok(sig)
    }

    /// `result`, the lowering of code of the prelude that the program asked
    /// for. An error in it is marked for [`Self::at_node`].
    pub(super) fn mark_prelude_error<T>(&self, mut result: Result<T, Error>) -> Result<T, Error> {
        if let Err(Error::Unsupported(error)) = &mut result
            && !self.in_prelude()
        {
            error.in_prelude = true;
        }
        result
    }

    /// `result`, the lowering of `node`, with an error of the prelude that
    /// [`Self::mark_prelude_error`] marked at the range of `node`, which is in
    /// the file of the program.
    pub(super) fn at_node<T>(
        &self,
        node: &impl Ranged,
        result: Result<T, Error>,
    ) -> Result<T, Error> {
        if self.in_prelude() {
            return result;
        }
        self.context.unit.get().at_range(node.range(), result)
    }

    /// The site of the call of `func` at `node`.
    pub(super) fn call_site(&self, func: FuncId, node: &impl Ranged) -> Site {
        self.site_if_raises(func, || self.site(node.range()))
    }

    /// `site`, the site of a call of `func`, and [`Site::Never`] for a
    /// function that never raises. A function without its code yet may raise.
    fn site_if_raises(&self, func: FuncId, site: impl FnOnce() -> Site) -> Site {
        let raises = self.funcs.borrow().raises.get(func.index()).copied();
        match raises.unwrap_or(true) {
            true => site(),
            false => Site::Never,
        }
    }

    /// The function of the prelude that `def` names, as [`Self::prelude_func`]
    /// gives it.
    pub(super) fn prelude_def(&self, def: &DefId) -> Result<Option<FuncId>, Error> {
        self.prelude_func(def.file, &def.name)
    }

    /// The value of the function `name` of the module of the prelude that
    /// the lowering is in, and `None` when the module has no such function
    /// without type variables and defaults.
    pub(super) fn prelude_def_value(&self, name: &str) -> Result<Option<Expr>, Error> {
        let func = self.prelude_plain_func(self.context.unit.get(), name)?;
        Ok(func.map(|func| self.value_of(func)))
    }

    /// The function `name` of `unit`, a module of the prelude, and `None`
    /// when the module has no such function without type variables and
    /// defaults.
    pub(super) fn prelude_plain_func(
        &self,
        unit: &Unit<'a, 'db>,
        name: &str,
    ) -> Result<Option<FuncId>, Error> {
        let plain = unit.defs.get(name).is_some_and(|def| {
            def.type_params.is_none() && params_of(def).all(|param| param.default().is_none())
        });
        if !plain {
            return Ok(None);
        }
        self.prelude_func(unit.file, name)
    }

    /// Returns `true` if the lowering is in the code of the prelude,
    /// `false` in the code of the program.
    pub(super) fn in_prelude(&self) -> bool {
        self.context.unit.get().prelude().is_some()
    }
}

/// The arguments of `call` in the order of the source.
pub(super) fn arg_values(call: &ast::ExprCall) -> Vec<&ast::Expr> {
    (call.arguments.iter_source_order())
        .map(|arg| arg.value())
        .collect()
}

/// What each type variable of `names` stands for in a function of the prelude
/// whose parameters have the types `params`, for arguments of the reps
/// `args`. `item` gives what the items of a type of array are, and `copy`
/// the type arguments of a copy of a class of the prelude. A variable inside
/// a list, an array or a class of the prelude takes the rep of the argument,
/// since a list of one type holds no item of another. One that a
/// `Callable[...]` has or that nothing binds is a uniform value. `None` when
/// a variable gets two reps.
fn type_map(
    names: &[String],
    params: &[Shape],
    args: &[Rep],
    item: impl Fn(ArrayId) -> TypeArg,
    copy: impl Fn(ClassId, Option<&CheckerClass>) -> Option<Vec<TypeArg>>,
) -> Option<Vec<(String, TypeArg)>> {
    let mut found: Vec<Option<TypeArg>> = names.iter().map(|_| None).collect();
    let mut bind = |name: &str, arg: TypeArg| -> Option<()> {
        let Some(slot) = names
            .iter()
            .position(|var| var == name)
            .and_then(|i| found.get_mut(i))
        else {
            return Some(());
        };
        match slot {
            Some(bound) if *bound != arg => None,
            _ => {
                *slot = Some(arg);
                Some(())
            }
        }
    };
    for (shape, rep) in params.iter().zip(args) {
        let (mut shape, mut rep) = (shape, *rep);
        // An object, or an object or `None`, is an object for `List[T] |
        // None`.
        if let (Shape::Union(shapes), Rep::Object(class) | Rep::ObjectOrNone(class)) = (shape, rep)
            && let [member] = &shapes
                .iter()
                .filter(|shape| !matches!(shape, Shape::None))
                .collect::<Vec<_>>()[..]
        {
            (shape, rep) = (member, Rep::Object(class));
        }
        // A parameter and the result of a function are uniform values, and
        // the function converts to the type of the copy.
        if let (Shape::Callable(shapes, ret, _), Rep::Func(_)) = (shape, rep) {
            for shape in shapes.iter().chain([&**ret]) {
                if let Shape::TypeVar(var) = shape {
                    bind(&var.name, TypeArg { rep: Rep::Uniform })?;
                }
            }
            continue;
        }
        // The item of a list or of an array, what each type variable of a
        // copy of a class of the prelude stands for, and the same inside
        // each of them.
        let mut inner = vec![(shape, rep)];
        while let Some((shape, rep)) = inner.pop() {
            for (shape, arg) in type_args(shape, rep, &item, &copy) {
                if let Shape::TypeVar(var) = shape {
                    bind(&var.name, arg.clone())?;
                }
                inner.push((shape, arg.rep));
            }
        }
    }
    // A type variable that no array binds stands for a uniform value.
    let uniform = TypeArg { rep: Rep::Uniform };
    Some(
        names
            .iter()
            .zip(found)
            .map(|(name, arg)| (name.clone(), arg.unwrap_or_else(|| uniform.clone())))
            .collect(),
    )
}

impl Lowering<'_, '_> {
    /// The class among `class` and its bases that copies `of`, a class of
    /// the prelude, so a parameter of `Iter[T]` finds `T` in an iterator
    /// that extends `Iter`. `class` itself for `None`, or when no class of
    /// the chain copies `of`.
    fn copy_as(&self, class: ClassId, of: Option<&CheckerClass>) -> ClassId {
        let Some(of) = of else {
            return class;
        };
        let classes = self.classes.borrow();
        classes
            .chain(class)
            .find(|base| {
                self.prelude_file(*base) == Some(of.file) && classes.get(*base).name() == of.name
            })
            .unwrap_or(class)
    }

    /// `value` as an argument of a parameter of `rep` of a function of the
    /// prelude, whose declared type is `shape`, and `None` when the parameter
    /// does not take it. A parameter of `int`, or of a union with `int`, takes
    /// a `bool` as the `int` it is, because the prelude reads the union as an
    /// `int` after a test. A parameter of a type variable takes it as an `int`
    /// only when the variable is `int`, so a list of `bool`s keeps its items.
    /// Any other parameter keeps the `bool`. A parameter of a number does
    /// not take a value of a protocol, which the compiler does not convert
    /// there. `node` is the call.
    fn prelude_arg(
        &self,
        value: Expr,
        (rep, shape): (Rep, &Shape),
        kind: ArgKind,
        node: &impl Ranged,
    ) -> Option<Expr> {
        if kind == ArgKind::Protocol && has_number_member(shape) {
            return None;
        }
        let as_int = match shape {
            Shape::TypeVar(_) => rep == Rep::Int,
            _ => rep == Rep::Int || rep == Rep::Uniform && has_number_member(shape),
        };
        match value.rep() {
            Rep::Bool if as_int => self.coerce(Expr::BoolAsInt(Box::new(value)), rep),
            _ => self.int_arg(value, (rep, takes_int(shape)), kind == ArgKind::Int, node),
        }
    }

    /// The [`ArgKind`] of `arg`, an argument of a function of the prelude.
    pub(super) fn arg_kind(&self, arg: &ast::Expr) -> ArgKind {
        if self.is_int_only(arg) {
            ArgKind::Int
        } else if self.protocol_of(arg).is_some() {
            ArgKind::Protocol
        } else {
            ArgKind::Other
        }
    }
}

/// What a call of the prelude knows of an argument, for
/// [`Lowering::prelude_arg`].
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ArgKind {
    /// The checker gives the argument the type `int`, `bool` or their union.
    Int,
    /// A value of a protocol of the program.
    Protocol,
    Other,
}

/// Returns `true` if `shape`, the declared type of a parameter of the
/// prelude, is `int` or `float`, alone or in a union, `false` otherwise.
fn has_number_member(shape: &Shape) -> bool {
    match shape {
        Shape::Int | Shape::Float => true,
        Shape::Union(shapes) => shapes.iter().any(has_number_member),
        _ => false,
    }
}

/// Returns `true` if `shape`, the declared type of a parameter of the
/// prelude, is `int` or a union of `int` with `BigInt`, `bool` or `None`,
/// `false` otherwise.
fn takes_int(shape: &Shape) -> bool {
    let may_be_there = |shape: &Shape| match shape {
        Shape::Bool | Shape::None => true,
        Shape::Instance(class, _) => class.name == PreludeClass::BigInt.name(),
        shape => takes_int(shape),
    };
    match shape {
        Shape::Int => true,
        // The union of an alias, as `Integer`, is a member of another one.
        Shape::Union(shapes) => shapes.iter().any(takes_int) && shapes.iter().all(may_be_there),
        _ => false,
    }
}

/// How a call fills each parameter of `def`, a function or a method of the
/// prelude. A parameter with a default takes the literal of the default.
pub(super) fn prelude_fills(def: &ast::StmtFunctionDef) -> Vec<Fill> {
    (params_of(def).enumerate())
        .map(|(index, param)| match (param.kind, param.default()) {
            (ParamKind::Args, _) => Fill::Rest,
            (ParamKind::Kwargs, _) => Fill::Keywords,
            (_, Some(_)) => Fill::Literal(index),
            (_, None) => Fill::Required,
        })
        .collect()
}

/// The signature of `def`, a function of `unit` of the prelude, with
/// `params` and `ret`, for the reps of the type variables and the operators
/// of `types` and `ops`.
fn prelude_sig_of<'a, 'db>(
    unit: &'a Unit<'a, 'db>,
    def: &'a ast::StmtFunctionDef,
    (params, ret): (Vec<Rep>, Rep),
    (types, ops): CopyArgs,
) -> Sig<'a, 'db> {
    let fills = prelude_fills(def);
    Sig {
        types,
        ops,
        ..Sig::new(unit, Some(def), (params, fills, ret))
    }
}

/// The value of `default`, the default of a parameter of the prelude, which
/// is a literal so that the call can give it in place of the `def`.
pub(super) fn literal(default: &ast::Expr) -> Option<Expr> {
    match default {
        ast::Expr::NoneLiteral(_) => Some(Expr::None),
        ast::Expr::BooleanLiteral(value) => Some(Expr::Bool(value.value)),
        ast::Expr::StringLiteral(value) => Some(Expr::Str(value.value.to_str().to_owned())),
        ast::Expr::NumberLiteral(ast::ExprNumberLiteral {
            value: ast::Number::Int(value),
            ..
        }) => value.as_i32().map(Expr::Int),
        ast::Expr::UnaryOp(ast::ExprUnaryOp {
            op: ast::UnaryOp::USub,
            operand,
            ..
        }) => match literal(operand)? {
            Expr::Int(value) => Some(Expr::Int(-value)),
            _ => None,
        },
        _ => None,
    }
}

/// The module of the prelude with the method `name` of the builtin type
/// `class`. The module `str` of the prelude defines each method of `str`
/// that it has under the name of the method, among other functions, but for
/// `translate`, which has a module of its own, and the modules `int` and
/// `float` each method of their type. A `bool` takes the methods of `int`.
pub(super) fn builtin_module(class: &str, name: &str) -> Option<&'static str> {
    let public = |attributes: &[&str]| !name.starts_with('_') && attributes.contains(&name);
    match class {
        "str" if name == "translate" => Some("translate"),
        "str" if public(names::STR_ATTRIBUTES) => Some("str"),
        "int" | "bool" if public(names::INT_ATTRIBUTES) => Some("int"),
        "float" if public(names::FLOAT_ATTRIBUTES) => Some("float"),
        _ => None,
    }
}

/// Each type argument of a parameter of `shape`, with what it stands for
/// in an argument of `rep`. The items of an array take the type of the
/// items of the argument, and a list or a copy of a generic class of the
/// prelude, which `copy` gives, takes what its type variables stand for.
fn type_args(
    shape: &Shape,
    rep: Rep,
    item: impl Fn(ArrayId) -> TypeArg,
    copy: impl Fn(ClassId, Option<&CheckerClass>) -> Option<Vec<TypeArg>>,
) -> Vec<(&Shape, TypeArg)> {
    match (shape, rep) {
        (Shape::List(inner), Rep::Object(class) | Rep::ObjectOrNone(class)) => {
            match copy(class, None).as_deref() {
                Some([arg]) => vec![(&**inner, arg.clone())],
                _ => Vec::new(),
            }
        }
        (Shape::Instance(_, args), Rep::Array(array)) if args.len() == 1 => {
            args.iter().map(|inner| (inner, item(array))).collect()
        }
        (Shape::Instance(of, shapes), Rep::Object(class) | Rep::ObjectOrNone(class)) => {
            match copy(class, Some(of)) {
                Some(args) if args.len() == shapes.len() => shapes.iter().zip(args).collect(),
                _ => Vec::new(),
            }
        }
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::shapes::{Shape, TypeVarShape};
    use engine::check::check_source;
    use engine::{Backend, Level};
    use indoc::indoc;

    use crate::ir::{ClassId, Rep};
    use crate::lower::TypeArg;

    /// The program of `source`.
    fn program(source: &str) -> crate::ir::Program {
        let Ok(checked) = check_source(source, Level::Full, Backend::WasmGc) else {
            panic!("the checker rejects the program");
        };
        let main = crate::MainFile {
            file: checked.file,
            path: "test.py",
            dir: "",
        };
        match crate::lower::lower(&checked.db, main, None, crate::Options::default()) {
            Ok(program) => program,
            Err(error) => panic!("{error:?}"),
        }
    }

    /// The number of functions in the program of `source`, beyond the
    /// functions that every program has.
    fn funcs(source: &str) -> usize {
        program(source).funcs.len() - program("").funcs.len()
    }

    /// The number of classes in the program of `source`, beyond the classes
    /// that every program has.
    fn classes(source: &str) -> usize {
        program(source).classes.len() - program("").classes.len()
    }

    /// The reps that [`super::type_map`] gives to `T` for `params` and
    /// `args`, where the list of the class 0 has items of `int`, the list
    /// of the class 1 of `bool`, and the list of the class 2 has lists of
    /// the class 0 as its items.
    fn types_of(params: &[Shape], args: &[Rep]) -> Option<Vec<(String, Rep)>> {
        let items = [Rep::Int, Rep::Bool, list(0)];
        let types = super::type_map(
            &["T".to_owned()],
            params,
            args,
            |_| unreachable!("no array in the test"),
            |class, _| {
                let rep = *items.get(class.index())?;
                Some(vec![TypeArg { rep }])
            },
        )?;
        Some(
            types
                .into_iter()
                .map(|(name, arg)| (name, arg.rep))
                .collect(),
        )
    }

    fn list_of(shape: Shape) -> Shape {
        Shape::List(Box::new(shape))
    }

    /// An object of the class `i` of [`types_of`], a list.
    fn list(i: usize) -> Rep {
        Rep::Object(ClassId::new(i))
    }

    /// The type variable `T`.
    fn type_var() -> Shape {
        Shape::TypeVar(TypeVarShape {
            name: "T".to_owned(),
            file: None,
            upper_bound: Box::new(Shape::Any),
        })
    }

    #[test]
    fn a_type_variable_takes_the_rep_of_the_items_of_a_list() {
        let t = type_var;
        let int = Some(vec![("T".to_owned(), Rep::Int)]);
        assert_eq!(types_of(&[list_of(t()), t()], &[list(0), Rep::Bool]), int);
        assert_eq!(
            types_of(&[list_of(t())], &[list(1)]),
            Some(vec![("T".to_owned(), Rep::Bool)])
        );
        assert_eq!(types_of(&[list_of(list_of(t()))], &[list(2)]), int);
        assert_eq!(
            types_of(&[list_of(t()), list_of(t())], &[list(0), list(1)]),
            None
        );
    }

    #[test]
    fn a_type_variable_that_no_list_has_is_uniform() {
        let t = type_var;
        let uniform = Some(vec![("T".to_owned(), Rep::Uniform)]);
        assert_eq!(types_of(&[Shape::Int], &[Rep::Int]), uniform);
        assert_eq!(types_of(&[t()], &[Rep::Int]), uniform);
        assert_eq!(types_of(&[t(), t()], &[Rep::Int, Rep::Str]), uniform);
        assert_eq!(types_of(&[t()], &[Rep::Uniform]), uniform);
        assert_eq!(types_of(&[t()], &[Rep::None]), uniform);
    }

    #[test]
    fn a_program_has_each_function_of_the_prelude_that_it_reaches_once() {
        // The copy of `print` for one `str`, and then for two `bool`s.
        assert_eq!(funcs("print('oi')\n"), 1);
        assert_eq!(
            funcs("import math\n\nprint(math.isnan(1.0), math.isnan(2.0))\n"),
            2
        );
    }

    #[test]
    fn a_generic_function_of_the_prelude_has_one_copy_for_every_type_of_list() {
        let types = |n| {
            let items = ["1", "'a'", "True"];
            let source: String = items
                .iter()
                .take(n)
                .enumerate()
                .map(|(i, item)| format!("xs{i} = [{item}]\nxs{i}.append({item})\n"))
                .collect();
            funcs(&source)
        };
        assert_eq!(types(2), types(1));
        assert_eq!(types(3), types(1));
    }

    #[test]
    fn a_generic_class_of_the_prelude_has_one_copy_for_every_type() {
        assert_eq!(
            classes(indoc! {"
                def f(a: dict[str, int], b: dict[str, int], c: dict[str, str], d: set[int]) -> None:
                    pass
            "}),
            2
        );
        assert_eq!(
            classes(indoc! {"
                def f(a: dict[str, dict[str, int]], b: dict[str, int]) -> None:
                    pass
            "}),
            1
        );
    }

    #[test]
    fn a_generic_class_of_the_prelude_has_one_copy_for_every_union() {
        assert_eq!(
            classes(indoc! {"
                from dataclasses import dataclass

                @dataclass
                class A:
                    x: int

                @dataclass
                class B:
                    x: int

                def f(a: list[int | str], b: list[int | A], c: list[int | B]) -> None:
                    pass
            "}),
            3
        );
    }

    #[test]
    fn a_method_of_a_copy_comes_with_its_first_call() {
        let len = |params: &str, value: &str| {
            funcs(&format!("def f({params}) -> int:\n    return {value}\n"))
        };
        let one = len("a: dict[str, int]", "len(a)");
        assert_eq!(len("a: dict[str, int]", "0"), 1);
        assert_eq!(
            len("a: dict[str, int], b: dict[str, int]", "len(a) < len(b)"),
            one
        );
        let two = len("a: dict[str, int], b: dict[int, int]", "len(a) < len(b)");
        let three = len(
            "a: dict[str, int], b: dict[int, int], c: dict[bool, int]",
            "len(a) < len(b) < len(c)",
        );
        // The first `len` brings the `__len__` of the copy of `Dict` and the
        // slot that calls it, which every type of dict shares, and `length`
        // of `int.py`, which `Raisable.__str__` already brings to every
        // program.
        assert_eq!(one, 3);
        assert_eq!(two, one);
        assert_eq!(three, one);
    }

    #[test]
    fn a_call_of_a_method_of_a_dict_calls_the_method_of_the_copy() {
        assert_eq!(
            funcs(indoc! {"
                def f(d: dict[str, int], e: dict[str, int]) -> None:
                    d.clear()
                    e.clear()
            "}),
            funcs(indoc! {"
                def f(d: dict[str, int], e: dict[str, int]) -> None:
                    d.clear()
            "}),
        );
    }
}

#[cfg(test)]
mod stubs {
    use engine::check::check_source;
    use engine::{Backend, Level};
    use ruff_db::Db as _;
    use ruff_python_ast as ast;

    use crate::cpython::names;

    /// The minor version of Python 3 that the checker and the tests take.
    const MINOR: u32 = 13;

    /// Each method of `class` in the stub of the builtins, or each function
    /// of the module with `None`, with the names of the parameters after
    /// `self` that a keyword argument can name, by place. A parameter that
    /// takes only a position has no name.
    fn stub_functions(class: Option<&str>) -> Vec<(String, Vec<Option<String>>)> {
        let Ok(checked) = check_source("", Level::Full, Backend::WasmGc) else {
            panic!("the checker rejects an empty program");
        };
        let stub = checked
            .db
            .vendored()
            .read_to_string("stdlib/builtins.pyi")
            .expect("the stub of the builtins");
        let module = ruff_python_parser::parse_module(&stub)
            .expect("a stub that parses")
            .into_syntax();
        let body = match class {
            Some(class) => module
                .body
                .iter()
                .find_map(|stmt| match stmt {
                    ast::Stmt::ClassDef(def) if def.name.as_str() == class => Some(&def.body),
                    _ => None,
                })
                .expect("the class in the stub"),
            None => &module.body,
        };
        let mut functions = Vec::new();
        collect(body, usize::from(class.is_some()), &mut functions);
        functions
    }

    /// The functions in `body`, without the first `skip` parameters, with
    /// the branch of each `if` on `sys.version_info` that [`MINOR`] takes.
    fn collect(
        body: &[ast::Stmt],
        skip: usize,
        functions: &mut Vec<(String, Vec<Option<String>>)>,
    ) {
        for stmt in body {
            match stmt {
                ast::Stmt::FunctionDef(def) => {
                    let parameters = &def.parameters;
                    let positional = parameters
                        .posonlyargs
                        .iter()
                        .map(|_| None)
                        .chain(
                            parameters
                                .args
                                .iter()
                                .map(|param| Some(param.name().to_string())),
                        )
                        .skip(skip);
                    functions.push((def.name.to_string(), positional.collect()));
                }
                ast::Stmt::If(stmt) => {
                    let taken = version_test(&stmt.test).is_none_or(|minor| minor <= MINOR);
                    if taken {
                        collect(&stmt.body, skip, functions);
                    } else if let Some(clause) = stmt.elif_else_clauses.first() {
                        collect(&clause.body, skip, functions);
                    }
                }
                _ => {}
            }
        }
    }

    /// The minor version `N` of a test `sys.version_info >= (3, N)`.
    fn version_test(test: &ast::Expr) -> Option<u32> {
        let ast::Expr::Compare(compare) = test else {
            return None;
        };
        let [ast::Expr::Tuple(version)] = compare.comparators() else {
            return None;
        };
        match version.elts.get(1)? {
            ast::Expr::NumberLiteral(ast::ExprNumberLiteral {
                value: ast::Number::Int(minor),
                ..
            }) => minor.as_u64().and_then(|minor| u32::try_from(minor).ok()),
            _ => None,
        }
    }

    /// The parameters after the first `skip` of each function of the module
    /// of the prelude in `file`, by name.
    fn prelude_params(file: &str, skip: usize) -> Vec<(String, Vec<String>)> {
        crate::prelude_body(file)
            .iter()
            .filter_map(|stmt| match stmt {
                ast::Stmt::FunctionDef(def) => Some((
                    def.name.to_string(),
                    def.parameters
                        .iter_non_variadic_params()
                        .skip(skip)
                        .map(|param| param.name().to_string())
                        .collect(),
                )),
                _ => None,
            })
            .collect()
    }

    /// The methods of `class`, or the functions of the module with `None`,
    /// whose prelude function in `file` names a parameter otherwise than
    /// the stub, where a keyword argument can name it.
    fn mismatches(class: Option<&str>, file: &str, methods: &[&str]) -> Vec<String> {
        let prelude = prelude_params(file, usize::from(class.is_some()));
        let mut wrong = Vec::new();
        for (name, stub) in stub_functions(class) {
            if !methods.contains(&name.as_str()) {
                continue;
            }
            let Some((_, ours)) = prelude.iter().find(|(def, _)| *def == name) else {
                continue;
            };
            for (place, param) in stub.iter().enumerate() {
                if let Some(param) = param
                    && ours.get(place) != Some(param)
                {
                    wrong.push(format!(
                        "{name}: {param} at {place}, not {:?}",
                        ours.get(place)
                    ));
                }
            }
        }
        wrong
    }

    #[test]
    fn a_method_of_str_has_the_parameters_of_the_stub() {
        let wrong = mismatches(Some("str"), "str.py", names::STR_ATTRIBUTES);
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn a_method_of_int_and_float_has_the_parameters_of_the_stub() {
        let mut wrong = mismatches(Some("int"), "int.py", names::INT_ATTRIBUTES);
        wrong.extend(mismatches(
            Some("float"),
            "float.py",
            names::FLOAT_ATTRIBUTES,
        ));
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// A class of the prelude, with the name of its base and of each of its
    /// methods.
    struct Class {
        name: String,
        base: Option<String>,
        methods: Vec<String>,
    }

    /// The classes of the prelude.
    fn prelude_classes() -> Vec<Class> {
        let files = ::prelude::FILES.iter().map(|(file, _)| *file);
        let files = files.filter(|file| {
            std::path::Path::new(file)
                .extension()
                .is_some_and(|e| e == "py")
        });
        let body = files.flat_map(crate::prelude_body);
        body.filter_map(|stmt| {
            let def = stmt.class_def_stmt()?;
            let base = def.bases().first().map(|base| match base {
                ast::Expr::Subscript(base) => &*base.value,
                base => base,
            });
            Some(Class {
                name: def.name.to_string(),
                base: (base.and_then(ast::Expr::as_name_expr)).map(|base| base.id.to_string()),
                methods: (def.body.iter())
                    .filter_map(|stmt| Some(stmt.as_function_def_stmt()?.name.to_string()))
                    .collect(),
            })
        })
        .collect()
    }

    /// `next` of `Iter` gives the end and its `type_name` is empty, so a class
    /// that lacks one of them is wrong in silence.
    #[test]
    fn each_iterator_of_the_prelude_has_a_next_and_a_name() {
        let classes = prelude_classes();
        let mut checked = 0;
        let mut wrong = Vec::new();
        for class in &classes {
            let extended = |other: &Class| other.base.as_ref() == Some(&class.name);
            if classes.iter().any(extended) {
                continue;
            }
            // From the class up to the one that extends `Iter`.
            let mut chain = vec![class];
            while let Some(base) = &chain.last().expect("a class").base
                && base != "Iter"
                && let Some(base) = classes.iter().find(|class| class.name == *base)
            {
                chain.push(base);
            }
            if chain.last().expect("a class").base.as_deref() != Some("Iter") {
                continue;
            }
            checked += 1;
            for method in ["next", "type_name"] {
                // A program never sees a `NextIter`.
                let unnamed = class.name == "NextIter" && method == "type_name";
                let has = |class: &&Class| class.methods.iter().any(|name| name == method);
                if !unnamed && !chain.iter().any(has) {
                    wrong.push(format!("{} has no {method}", class.name));
                }
            }
        }
        assert!(checked > 20, "{checked} iterators");
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn a_builtin_function_has_the_parameters_of_the_stub() {
        let wrong = mismatches(None, "builtins.py", names::BUILTINS);
        assert!(wrong.is_empty(), "{wrong:#?}");
    }
}
