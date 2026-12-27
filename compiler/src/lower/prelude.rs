//! The functions of the prelude, which the lowering takes from the Python
//! of the package of the prelude when a call reaches them.

use std::rc::Rc;

use ruff_db::files::File;
use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange};
use ty_module_resolver::{ImportingFile, ModuleName, resolve_module};
use ty_python_semantic::Db;

use super::build::{generated_call, if_rep, param, read, switch};
use super::params::{Fill, ParamKind, Sig, params_of};
use super::reps::TypeArg;
use super::shapes::{ClassId as CheckerClass, DefId, Shape, expr_shape, function_info};
use super::{CopyArgs, Loaded, Lowering, Op, PreludeParams, Unit, unsupported};
use crate::Error;
use crate::cpython::{Class, names};
use crate::ir::{ArrayId, ClassId, Expr, FuncId, Rep, Site, Stmt};

/// The modules of the library whose code is in modules of the prelude of
/// their own, which the prelude has only for a program that imports them.
pub(super) const LIBRARIES: [&str; 2] = ["re", "sys"];

/// Each module of the prelude that the database of `file` has, by name. The
/// modules of a library of [`LIBRARIES`] come only when `imported` has it,
/// because a program that does not import it never calls them.
pub(super) fn load<'db>(
    db: &'db dyn Db,
    file: File,
    imported: &[&str],
) -> Vec<(&'static str, Loaded<'db>)> {
    let importing = ImportingFile::ResolverFile(db.program_file(file).resolver_file(db));
    ::prelude::FILES
        .iter()
        .filter_map(|(path, _)| {
            let name = path.strip_suffix(".py")?;
            let library = name.split_once('_').map_or(name, |(library, _)| library);
            if LIBRARIES.contains(&library) && !imported.contains(&library) {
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
    /// A call of the function `name` of the module `module` of the prelude,
    /// with one argument for each parameter, in the place of `node`.
    pub(super) fn prelude_call(
        &self,
        node: &impl Ranged,
        module: &str,
        name: &str,
        args: Vec<Expr>,
    ) -> Result<Expr, Error> {
        let func = self
            .prelude_named(module, name)?
            .ok_or_else(|| unsupported(node, "a builtin that the prelude lacks"))?;
        let site = self.call_site(func, node);
        Ok(self.prelude_call_of(func, args, site))
    }

    /// A call of the function `name` of the module `module` of the prelude
    /// at `site`, in code that the lowering adds to the program.
    pub(super) fn prelude_call_at(
        &self,
        module: &str,
        name: &str,
        args: Vec<Expr>,
        site: Site,
    ) -> Result<Expr, Error> {
        let func = self
            .prelude_named(module, name)?
            .expect("a function of the prelude of the compiler");
        Ok(self.prelude_call_of(func, args, Some(site)))
    }

    /// The test that `value` is a member of `class`, an `IntEnum`, an
    /// `IntFlag` or a `StrEnum`, or an object of `class`, a `NamedTuple`,
    /// and the member or the object.
    pub(super) fn own_class_test(
        &self,
        value: &dyn Fn() -> Expr,
        class: ClassId,
        site: Site,
    ) -> (Expr, Expr) {
        if !self.is_str_enum(class) {
            let object = || Box::new(self.uniform(value()));
            let cond = Expr::IsExact {
                value: object(),
                class,
            };
            let object = Expr::AsExact {
                value: object(),
                class,
            };
            return (cond, object);
        }
        let str = || match value().rep() {
            Rep::Str => value(),
            _ => self.as_rep(self.uniform(value()), Rep::Str),
        };
        let cond = self.str_member_test(value(), class, None, site);
        (cond, self.member_object(str(), class, site))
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

    /// The call at `node` of the function `name` of the module `list` of
    /// the prelude with `args`, in the copy for the reps of `args`.
    pub(super) fn list_call(
        &self,
        node: &impl Ranged,
        name: &str,
        args: Vec<Expr>,
    ) -> Result<Expr, Error> {
        self.module_call(node, "list", name, args)
    }

    /// [`Self::list_call`] with the call at `site`.
    pub(super) fn list_call_at(
        &self,
        node: &impl Ranged,
        name: &str,
        args: Vec<Expr>,
        site: Site,
    ) -> Result<Expr, Error> {
        self.module_call_at("list", node, name, args, site)
    }

    /// [`Self::list_call_at`] of the function `name` of the module
    /// `module` of the prelude.
    pub(super) fn module_call_at(
        &self,
        module: &str,
        node: &impl Ranged,
        name: &str,
        args: Vec<Expr>,
        site: Site,
    ) -> Result<Expr, Error> {
        let (func, args) = self.module_args(module, node, name, args)?;
        let raises = self.funcs.borrow().raises.get(func.index()).copied();
        Ok(self.prelude_call_of(func, args, raises.unwrap_or(true).then_some(site)))
    }

    /// The call at `node` of the function `name` of the module `module` of
    /// the prelude with `args`, in the copy for the reps of `args`.
    pub(super) fn module_call(
        &self,
        node: &impl Ranged,
        module: &str,
        name: &str,
        args: Vec<Expr>,
    ) -> Result<Expr, Error> {
        let (func, args) = self.module_args(module, node, name, args)?;
        let site = self.call_site(func, node);
        Ok(self.prelude_call_of(func, args, site))
    }

    /// The function `name` of the module `module` of the prelude, in the
    /// copy for the reps of `given`, with `given`
    /// as its arguments.
    fn module_args(
        &self,
        module: &str,
        node: &impl Ranged,
        name: &str,
        given: Vec<Expr>,
    ) -> Result<(FuncId, Vec<Expr>), Error> {
        let unit = self.prelude_unit(module).expect("a module of the prelude");
        let found = self.generic_args(node, (unit, name), given, "a call with these arguments")?;
        Ok(found.expect("a function of the module"))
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
        self.list_call_at(&TextRange::default(), name, vec![value], site)
    }

    /// Lowers the function of the module `list` of the prelude that gives
    /// the `repr` of a list of `rep`, which the `str` of the class `List`
    /// calls when the program writes the list. A list of a value without a
    /// `repr` fails here, at the write, and not in the code of the class.
    pub(super) fn list_repr_func(&self, rep: Rep) -> Result<(), Error> {
        let unit = self
            .prelude_unit("list")
            .expect("the module list of the prelude");
        let object = self.list_class(rep).map(Rep::Object).expect("a list");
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

    /// The name of the class of `value`, the argument at `node`, as
    /// `type(x).__name__` gives it. `site` is the site of the call of the
    /// function that tests the class.
    pub(super) fn type_name(
        &self,
        value: Expr,
        node: &ast::Expr,
        site: Site,
    ) -> Result<Expr, Error> {
        self.class_test(Leaf::Name, value, node, site)
    }

    /// The class of `value`, the argument at `node`, as `type(x)` and
    /// `x.__class__` give it, where `result` is the shape of the whole
    /// expression. `site` is the site of the call of the function that
    /// tests the class.
    pub(super) fn type_of(
        &self,
        value: Expr,
        node: &ast::Expr,
        result: Option<Shape>,
        site: Site,
    ) -> Result<Expr, Error> {
        // The checker gives `type` for the class of a `TypedDict`.
        if let Some(Shape::Class(class)) = expr_shape(self.model(), node)
            && self.is_typed_dict_class(&class)
        {
            return Ok(Expr::after(value, self.builtin_object("_TypedDictMeta")));
        }
        // The checker knows the exact class.
        if let Some(Shape::Class(class)) = result {
            let id = self.classes.borrow().ids.get(&class).copied();
            if let Some(id) = id
                && self.has_value(id)
            {
                return Ok(Expr::after(value, self.value_of_class(id, site)));
            }
            if self.is_builtin_class(&class) {
                return Ok(Expr::after(value, self.builtin_object(&class.name)));
            }
        }
        self.class_test(Leaf::Object, value, node, site)
    }

    /// What `leaf` gives for the class of `value`, the argument at `node`.
    /// `site` is the site of the call of the function that tests the
    /// class.
    pub(super) fn class_test(
        &self,
        leaf: Leaf,
        value: Expr,
        node: &ast::Expr,
        site: Site,
    ) -> Result<Expr, Error> {
        let rep = value.rep();
        if let Rep::Func(_) = rep {
            let mut stmts = Vec::new();
            let held = self.hold(&mut stmts, value);
            return Ok(Expr::block(
                stmts,
                self.func_class(leaf, site, || read(held)),
            ));
        }
        let fixed = match rep {
            Rep::Int => Some("int"),
            Rep::Float => Some("float"),
            Rep::Bool => Some("bool"),
            Rep::None => Some("NoneType"),
            _ => None,
        };
        if let Some(name) = fixed {
            return Ok(Expr::after(value, self.leaf_named(leaf, name)));
        }
        if rep == Rep::Str {
            return Ok(self.leaf_str(leaf, value));
        }
        if let Rep::Object(class) = rep
            && !self.has_subclass(class)
        {
            return Ok(self.leaf_class(leaf, class, value));
        }
        let shape = expr_shape(self.model(), node);
        // Only an object of a class that the program makes reaches the
        // test, and the late function sees a class that the program makes
        // later.
        let classes = move |this: &Self| {
            let classes = this.classes_of(rep, || shape.clone());
            match rep {
                Rep::Object(_) | Rep::ObjectOrNone(_) => {
                    this.reads_classes.set(true);
                    let made = this.made_classes();
                    classes
                        .into_iter()
                        .filter(|class| made.contains(class))
                        .collect()
                }
                _ => classes,
            }
        };
        let found = self.reading_classes(|| classes(self));
        let ret = match leaf {
            Leaf::Name | Leaf::Traceback => Rep::Str,
            Leaf::Object => Rep::Object(self.type_class()),
        };
        self.late_call(
            node,
            (vec![value], ret, site),
            found,
            classes,
            move |this, classes| Ok(this.class_test_body(leaf, rep, classes)),
        )
    }

    /// The code of a function that gives what `leaf` gives for the class
    /// of its parameter, a value of `rep` that may be an object of each
    /// class of `classes`.
    fn class_test_body(&self, leaf: Leaf, rep: Rep, classes: Vec<ClassId>) -> Vec<Stmt> {
        let give = |value: Expr| Stmt::Return(Some(value));
        let mut body = Vec::new();
        if matches!(rep, Rep::StrOrNone | Rep::ObjectOrNone(_) | Rep::Uniform) {
            body.push(Stmt::If {
                cond: Expr::IsNone(Box::new(param(0, rep))),
                then: vec![give(self.leaf_named(leaf, "NoneType"))],
                else_: Vec::new(),
            });
        }
        let str = || self.leaf_str(leaf, self.narrow(param(0, rep), Rep::Str, Site::NONE));
        if rep == Rep::StrOrNone {
            body.push(give(str()));
        }
        let object = || match rep {
            Rep::ObjectOrNone(class) => Expr::Narrow {
                value: Box::new(param(0, rep)),
                rep: Rep::Object(class),
            },
            _ => param(0, rep),
        };
        let arms = classes.into_iter().map(|class| (class, class));
        body.push(switch(object, arms, |class, found| {
            vec![give(self.leaf_class(leaf, class, found))]
        }));
        if rep == Rep::Uniform {
            body.extend(primitive_tests(
                || param(0, rep),
                |primitive| match primitive {
                    Rep::Str => vec![give(str())],
                    _ => vec![give(self.leaf_named(leaf, primitive_name(primitive)))],
                },
            ));
            // A uniform value that is no object and no primitive is a function.
            body.push(give(self.func_class(leaf, Site::NONE, || param(0, rep))));
        } else {
            body.push(Stmt::Unreachable);
        }
        body
    }

    /// What `leaf` gives for the class of `func`, a function or a bound
    /// method. CPython has two classes for the methods of the objects of C,
    /// `builtin_function_or_method` and `builtin_method`, which depend on
    /// how the C declares the method, so such a method stops the program.
    fn func_class(&self, leaf: Leaf, site: Site, func: impl Fn() -> Expr) -> Expr {
        Expr::IfElse {
            cond: Box::new(Expr::IsBound(Box::new(func()))),
            then: Box::new(Expr::block(
                vec![Stmt::If {
                    cond: Expr::IsBuiltinMethod(Box::new(func())),
                    then: vec![self.raise_stmt(
                        Class::Limit,
                        Some(Expr::Str(
                            "the type of a method of a builtin type".to_owned(),
                        )),
                        site,
                    )],
                    else_: Vec::new(),
                }],
                self.leaf_named(leaf, "method"),
            )),
            else_: Box::new(match leaf {
                Leaf::Name | Leaf::Traceback => self.func_type_name(func()),
                Leaf::Object => self.builtin_named(self.func_type_name(func())),
            }),
        }
    }

    /// What `leaf` gives for the builtin class `name`.
    fn leaf_named(&self, leaf: Leaf, name: &str) -> Expr {
        match leaf {
            Leaf::Name | Leaf::Traceback => Expr::Str(name.to_owned()),
            Leaf::Object => self.builtin_object(name),
        }
    }

    /// What `leaf` gives for the class of `value`, a `str`, which is a
    /// `StrEnum` for a member.
    fn leaf_str(&self, leaf: Leaf, value: Expr) -> Expr {
        match leaf {
            Leaf::Name | Leaf::Traceback => self.str_type_name(value),
            Leaf::Object => self.str_type(value),
        }
    }

    /// What `leaf` gives for `class`, the exact class of `object`.
    fn leaf_class(&self, leaf: Leaf, class: ClassId, object: Expr) -> Expr {
        match leaf {
            // The last line of CPython writes the `tp_name` of a class of C,
            // which is `re.PatternError` for the error of `re`.
            Leaf::Name => self.type_name_of(class, object),
            Leaf::Traceback if self.copy_file(class).is_some() => self.type_name_of(class, object),
            Leaf::Traceback => {
                let name = {
                    let classes = self.classes.borrow();
                    let declared = classes.get(class);
                    declared.unit().traceback_name(declared.name())
                };
                Expr::after(object, Expr::Str(name))
            }
            Leaf::Object => self.class_of_object(class, object),
        }
    }

    /// The kind of `value` that `kind_of` of the intrinsics gives.
    pub(super) fn kind_of(&self, value: Expr) -> Expr {
        let rep = value.rep();
        let mut body = Vec::new();
        if PRIMITIVES.contains(&rep) {
            return Expr::after(value, Expr::Int(primitive_kind(rep)));
        }
        match rep {
            Rep::StrOrNone => body.push(Stmt::If {
                cond: Expr::IsNone(Box::new(param(0, rep))),
                then: vec![Stmt::Return(Some(Expr::Int(0)))],
                else_: vec![Stmt::Return(Some(Expr::Int(4)))],
            }),
            Rep::Uniform => {
                body = primitive_tests(
                    || param(0, rep),
                    |primitive| vec![Stmt::Return(Some(Expr::Int(primitive_kind(primitive))))],
                );
                body.push(Stmt::Return(Some(Expr::Int(0))));
            }
            _ => {
                return Expr::after(value, Expr::Int(0));
            }
        }
        let func = self.generated(vec![rep], Rep::Int, body);
        generated_call(func, vec![value], Rep::Int, Site::NONE)
    }

    /// The module of the prelude in `file`.
    pub(super) fn prelude_unit_of(&self, file: File) -> &'a Unit<'a, 'db> {
        self.prelude
            .iter()
            .find(|unit| unit.file == file)
            .expect("a module of the prelude")
    }

    /// The copy of `class` when it is a class of the prelude, and `None`
    /// otherwise.
    pub(super) fn prelude_copy_of(&self, class: &CheckerClass) -> Option<ClassId> {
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
    fn prelude_call_of(&self, func: FuncId, args: Vec<Expr>, site: Option<Site>) -> Expr {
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
    pub(super) fn prelude_func(&self, file: File, name: &str) -> Result<Option<FuncId>, Error> {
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
        self.prelude_funcs.borrow_mut().insert(key, func);
        // The body comes now, so the call knows whether the function may
        // raise. A call of the function in its own body takes that it may.
        let (lowered, raises) = self.func(func);
        if let Some(flag) = self.funcs.borrow_mut().raises.get_mut(func.index()) {
            *flag = raises;
        }
        self.lowered
            .borrow_mut()
            .insert(func.index(), self.mark_prelude_error(lowered)?);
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

    /// The site of the call of `func` at `node`, and `None` when the call
    /// raises nothing.
    pub(super) fn call_site(&self, func: FuncId, node: &impl Ranged) -> Option<Site> {
        let raises = self.funcs.borrow().raises.get(func.index()).copied();
        raises.unwrap_or(true).then(|| self.site(node.range()))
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

/// The rep of each type variable of `names` for a call with arguments of
/// `args` of a function whose parameters have the declared types `params`.
/// `item` gives the rep of the items of a type of array, and `func` the
/// parameters and the result of a type of function. A variable inside
/// `list[...]`, `Array[...]` or `Callable[...]` takes the rep of the
/// argument, since a list of one type holds no item of another, and a bare variable takes
/// the argument as a value of that rep. A variable that only bare
/// parameters have takes the rep of their argument, unless it is uniform,
/// whose classes the call does not know, or `None`, which no parameter
/// holds. `None` when a variable gets no rep or two.
/// The reps of the primitive types, in the order that tells them apart in a
/// uniform value. A `bool` is an `int` too, so its test comes first.
pub(super) const PRIMITIVES: [Rep; 4] = [Rep::Bool, Rep::Int, Rep::Float, Rep::Str];

/// One test of a uniform `value` for each type of `PRIMITIVES`, in that
/// order, which runs the statements that `then` gives for the type.
pub(super) fn primitive_tests(
    value: impl Fn() -> Expr,
    mut then: impl FnMut(Rep) -> Vec<Stmt>,
) -> Vec<Stmt> {
    PRIMITIVES
        .into_iter()
        .map(|primitive| if_rep(value(), primitive, then(primitive)))
        .collect()
}

/// The arguments of `call` in the order of the source.
pub(super) fn arg_values(call: &ast::ExprCall) -> Vec<&ast::Expr> {
    (call.arguments.iter_source_order())
        .map(|arg| arg.value())
        .collect()
}

/// The name of the type of a primitive `rep`.
pub(super) fn primitive_name(rep: Rep) -> &'static str {
    match rep {
        Rep::Bool => "bool",
        Rep::Int => "int",
        Rep::Float => "float",
        Rep::Str => "str",
        _ => unreachable!("a primitive rep"),
    }
}

/// The kind of a primitive `rep` that `kind_of` of the intrinsics gives.
fn primitive_kind(rep: Rep) -> i32 {
    match rep {
        Rep::Bool => 1,
        Rep::Int => 2,
        Rep::Float => 3,
        Rep::Str => 4,
        _ => unreachable!("a primitive rep"),
    }
}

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
                self.copy_file(*base) == Some(of.file) && classes.get(*base).name() == of.name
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
    pub(super) fn prelude_arg(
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
/// prelude, is `int` or a union of `int` with `bool` or `None`, `false`
/// otherwise.
fn takes_int(shape: &Shape) -> bool {
    match shape {
        Shape::Int => true,
        Shape::Union(shapes) => {
            shapes.contains(&Shape::Int)
                && (shapes.iter())
                    .all(|shape| matches!(shape, Shape::Int | Shape::Bool | Shape::None))
        }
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

/// What a test of the class of a value gives.
#[derive(Clone, Copy)]
pub(super) enum Leaf {
    /// The name of the class, as `type(x).__name__` gives it.
    Name,
    /// The class as an object of `Type`, as `type(x)` gives it.
    Object,
    /// The name of the class of an exception in the last line of a
    /// traceback.
    Traceback,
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
        let len = |params: &str, sum: &str| {
            funcs(&format!("def f({params}) -> int:\n    return {sum}\n"))
        };
        let one = len("a: dict[str, int]", "len(a)");
        assert_eq!(len("a: dict[str, int]", "0"), 1);
        assert_eq!(
            len("a: dict[str, int], b: dict[str, int]", "len(a) + len(b)"),
            one
        );
        let two = len("a: dict[str, int], b: dict[int, int]", "len(a) + len(b)");
        let three = len(
            "a: dict[str, int], b: dict[int, int], c: dict[bool, int]",
            "len(a) + len(b) + len(c)",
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

    #[test]
    fn a_builtin_function_has_the_parameters_of_the_stub() {
        let wrong = mismatches(None, "builtins.py", names::BUILTINS);
        assert!(wrong.is_empty(), "{wrong:#?}");
    }
}
