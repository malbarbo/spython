//! The modules of the program that an import reaches, the code that loads
//! each one, and the reads of their names through the module.

use ruff_db::files::File;
use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange};
use ty_module_resolver::{ImportingFile, ModuleName, resolve_module};
use ty_python_semantic::types::KnownClass;
use ty_python_semantic::types::lowering::{Shape, expr_shape, function_info};
use ty_python_semantic::{Db, SemanticModel};

use super::class::generated_call;
use super::flow::{Bindings, imported_name};
use super::resolve::Named;
use super::stmt::is_library;
use super::{Loaded, Lowering, TESTED, Unit, read, unsupported};
use crate::Error;
use crate::cpython::{Class, names};
use crate::ir::{
    Binding, Check, CmpOp, Expr, Func, FuncId, ModuleId, Place, Rep, Stmt, Undefined, VarId,
};

/// The number of frames of `importlib` between an import and the code of
/// the module, which count for the limit of the recursion.
const IMPORT_FRAMES: i32 = 5;

/// What the state of a module holds. It starts at 0, before the first
/// import.
#[derive(Clone, Copy)]
enum State {
    Unloaded = 0,
    /// The code of the module runs.
    Loading = 1,
    Loaded = 2,
    /// The code of the module raised.
    Failed = 3,
}

impl State {
    fn value(self) -> Expr {
        Expr::Int(self as i32)
    }
}

/// How the program loads a module that it imports.
#[derive(Clone, Copy)]
pub(super) struct Load {
    /// The global with the [`State`] of the module.
    state: VarId,
    /// The function that runs the code of the module.
    func: FuncId,
}

impl Load {
    fn place(self) -> Place {
        Place::Global(self.state)
    }

    fn set(self, state: State) -> Stmt {
        Stmt::Assign {
            targets: vec![self.place()],
            value: state.value(),
        }
    }

    fn is(self, state: State) -> Expr {
        let load = read((self.place(), Rep::Int));
        Expr::Compare(Box::new(load), vec![(CmpOp::Eq, state.value())])
    }
}

/// A module of the program, with the file that an import takes.
pub(super) struct Source<'db> {
    pub name: String,
    /// The path of the file in a traceback.
    pub path: String,
    pub loaded: Loaded<'db>,
}

/// The modules that the code of `main` imports, directly or not, in the
/// order that the imports name them. `dir` is the directory of the program,
/// and a traceback names the main file by `path`.
pub(super) fn sources<'db>(
    db: &'db dyn Db,
    main: &Loaded<'db>,
    path: &str,
    dir: &str,
) -> Result<Vec<Source<'db>>, Error> {
    let mut found: Vec<Source> = Vec::new();
    let imports = |loaded: &Loaded, path: &str, found: &[Source]| {
        let mut sources: Vec<Source> = Vec::new();
        for (_, alias, from) in Bindings::of(loaded.module.suite()).imports {
            let name = alias.name.as_str();
            let known = || (found.iter().chain(&sources)).any(|source| source.name == name);
            if from.is_some() || is_library(name) || known() {
                continue;
            }
            let file =
                module_file(db, main, &loaded.model, alias).map_err(|error| error.in_file(path))?;
            if let Some(file) = file {
                sources.push(Source {
                    name: name.to_owned(),
                    path: format!("{}/{name}.py", dir.trim_end_matches('/')),
                    loaded: Loaded::new(db, file),
                });
            }
        }
        Ok::<_, Error>(sources)
    };
    found.extend(imports(main, path, &[])?);
    let mut next = 0;
    while let Some(source) = found.get(next) {
        let sources = imports(&source.loaded, &source.path, &found)?;
        found.extend(sources);
        next += 1;
    }
    Ok(found)
}

/// The file of the module that `alias`, of an `import` in the file of
/// `model`, names, and `None` when no file of the program has the module.
fn module_file(
    db: &dyn Db,
    main: &Loaded,
    model: &SemanticModel,
    alias: &ast::Alias,
) -> Result<Option<File>, Error> {
    let name = alias.name.as_str();
    let program_file = db.program_file(model.file());
    let importing = ImportingFile::ResolverFile(program_file.resolver_file(db));
    let resolved = ModuleName::new(name).and_then(|name| resolve_module(db, importing, &name));
    let Some(module) = resolved else {
        return Ok(None);
    };
    // Only a namespace package has no search path.
    let Some(search_path) = module.search_path(db) else {
        return Err(unsupported(alias, "an import of a namespace package"));
    };
    let Some(file) = module.file(db).filter(|_| search_path.is_first_party()) else {
        return Ok(None);
    };
    let refused = if file == main.file {
        // CPython runs the file again, as a module with another name.
        Some("an import of the main file")
    } else if name.contains('.') || module.kind(db).is_package() {
        Some("an import of a package")
    } else if file.is_stub(db) {
        // CPython runs the `.py`, which may be another program.
        Some("an import of a module with a stub")
    } else if name == TESTED || names::LOADED_MODULES.binary_search(&name).is_ok() {
        // CPython gives its own module, or its traceback uses the file.
        Some("an import of a file with the name of a module of CPython")
    } else {
        None
    };
    match refused {
        Some(what) => Err(unsupported(alias, what)),
        None => Ok(Some(file)),
    }
}

impl<'a, 'db> Lowering<'a, 'db> {
    /// The file of `module`.
    pub(super) fn module_unit(&self, module: ModuleId) -> &'a Unit<'a, 'db> {
        self.units
            .get(module.index())
            .expect("a module of the program")
    }

    fn module_load(&self, module: ModuleId) -> Load {
        let names = self.module_unit(module).names.borrow();
        names.load.expect("a module that an import loads")
    }

    /// The module of the program named `name`, which an import loads.
    pub(super) fn program_module(&self, name: &str) -> Option<ModuleId> {
        let units = self.units.iter().skip(1);
        let unit = units.into_iter().find(|unit| unit.name() == name)?;
        Some(unit.names.borrow().module)
    }

    /// Reserves the function that loads each module that an import reaches.
    pub(super) fn declare_loads(&self) {
        for unit in self.units.iter().skip(1) {
            let state = self.vars.borrow_mut().add_unnamed(Rep::Int);
            let func = self.reserve(Vec::new(), Rep::None);
            unit.names.borrow_mut().load = Some(Load { state, func });
        }
    }

    /// Lowers the code of each module that an import reaches.
    pub(super) fn lower_modules(&self) -> Result<(), Error> {
        for unit in self.units.iter().skip(1) {
            let load = self.module_load(unit.names.borrow().module);
            let code = self.in_unit(unit, || self.body(unit.suite))?;
            let body = vec![
                load.set(State::Loading),
                Stmt::AddDepth(IMPORT_FRAMES),
                Stmt::Try {
                    body: code,
                    handler: vec![
                        load.set(State::Failed),
                        Stmt::AddDepth(-IMPORT_FRAMES),
                        Stmt::Reraise,
                    ],
                    else_: Vec::new(),
                    frame: true,
                },
                load.set(State::Loaded),
                Stmt::AddDepth(-IMPORT_FRAMES),
            ];
            let func = Func::new(true, 0, Vec::new(), Rep::None, body);
            self.lowered.borrow_mut().insert(load.func.index(), func);
        }
        Ok(())
    }

    /// The statement `import`, which loads and binds each module in order.
    pub(super) fn import_modules(&self, import: &ast::StmtImport) -> Result<Vec<Stmt>, Error> {
        if self.scope.borrow().is_some() {
            return Err(unsupported(import, "an import in a function"));
        }
        let mut stmts = Vec::new();
        for alias in &import.names {
            let name = alias.name.as_str();
            match self.program_module(name) {
                Some(module) => stmts.push(self.load_module(module, import.range())),
                None if is_library(name) && name != "typing" => {}
                None => return Err(unsupported(alias, "an import of this module")),
            }
            let names = self.namespace().borrow();
            let (id, _) = (names.imports)
                .get(imported_name(alias, false))
                .expect("a declared import");
            stmts.push(Stmt::Import(vec![*id]));
        }
        Ok(stmts)
    }

    /// Runs the code of `module` in the first import of it that runs, at
    /// `range`. CPython runs the code again after it raises, in a new
    /// module, while the program has one copy of each global.
    fn load_module(&self, module: ModuleId, range: TextRange) -> Stmt {
        let load = self.module_load(module);
        let site = self.site(range);
        let text = "the program imports again a module whose code raised an exception";
        Stmt::If {
            cond: load.is(State::Unloaded),
            then: vec![Stmt::Expr(generated_call(
                load.func,
                Vec::new(),
                Rep::None,
                site,
            ))],
            else_: vec![Stmt::If {
                cond: load.is(State::Failed),
                then: vec![self.raise_stmt(Class::Limit, Some(Expr::Str(text.to_owned())), site)],
                else_: Vec::new(),
            }],
        }
    }

    /// The module of the program that `expr` reads, as `m` does after
    /// `import m`, and `a.b` after an `import b` in the module `a`.
    pub(super) fn module_of(&self, expr: &ast::Expr) -> Option<ModuleId> {
        match expr {
            ast::Expr::Name(name) => {
                let id = name.id.as_str();
                let module = self.namespace().borrow().program_import(id)?.1;
                (!self.binds_locally(id)).then_some(module)
            }
            ast::Expr::Attribute(attr) => {
                let names = &self.module_unit(self.module_of(&attr.value)?).names;
                let (_, module) = names.borrow().program_import(attr.attr.as_str())?;
                Some(module)
            }
            _ => None,
        }
    }

    /// `value`, which runs after the read `expr` of a module of the program.
    pub(super) fn after_module(&self, expr: &ast::Expr, value: Expr) -> Result<Expr, Error> {
        match expr {
            ast::Expr::Name(name) => self.after_import(name, value),
            ast::Expr::Attribute(attr) => {
                let module = self.module_of(&attr.value).expect("a read of a module");
                let names = &self.module_unit(module).names;
                let (import, _) = (names.borrow())
                    .program_import(attr.attr.as_str())
                    .expect("an import of the module");
                let value = Expr::After {
                    binding: Binding::Import(import),
                    check: self.attribute_check(attr, module),
                    value: Box::new(value),
                };
                self.after_module(&attr.value, value)
            }
            _ => unreachable!("a read of a module"),
        }
    }

    /// `expr`, the read of the attribute `attr` of `module`.
    pub(super) fn module_attribute(
        &self,
        expr: &ast::Expr,
        attr: &ast::ExprAttribute,
        module: ModuleId,
    ) -> Result<Expr, Error> {
        let name = attr.attr.as_str();
        let unit = self.module_unit(module);
        if name == "__name__" {
            return self.after_module(&attr.value, Expr::Str(unit.name().to_owned()));
        }
        if let Some(named) = self.module_member(expr, attr, module)? {
            return self.named_value(expr.into(), named);
        }
        let var = {
            let names = unit.names.borrow();
            let refused = if names.types.get(name) == Some(&None) {
                Some("a variable of a module with values of two types")
            } else if names.type_forms.contains_key(name) {
                Some("a type of a module")
            } else if names.program_import(name).is_some() {
                Some("a name of an import as a value")
            } else if names.imports.contains_key(name) {
                Some("a name that a module imports")
            } else {
                None
            };
            match (refused, names.vars.get(name)) {
                (Some(what), _) => return Err(unsupported(expr, what)),
                (None, None) => return Err(unsupported(expr, "this attribute of a module")),
                (None, Some(var)) => *var,
            }
        };
        let rep = {
            let mut vars = self.vars.borrow_mut();
            let var = vars.get_mut(var);
            var.flagged = true;
            var.rep
        };
        let load = Expr::Load {
            place: Place::Global(var),
            rep,
            check: Some(self.attribute_check(attr, module)),
        };
        let value = self.after_module(&attr.value, load)?;
        self.checked_attribute(expr, value)
    }

    /// `call` of `attr`, an attribute of `module`.
    pub(super) fn attribute_call(
        &self,
        call: &ast::ExprCall,
        attr: &ast::ExprAttribute,
        module: ModuleId,
    ) -> Result<Expr, Error> {
        match self.module_member(&call.func, attr, module)? {
            Some(Named::Class(class)) if self.is_enum(class) => self.enum_call(call, class),
            Some(Named::Class(class)) => self.construct(call, class),
            Some(Named::Func(_) | Named::Redefined(..)) => {
                let value = self.named_call(call)?;
                self.after_module(&attr.value, value)
            }
            Some(Named::Classes) | None => self.call_value(call),
        }
    }

    /// `value`, which runs after `expr`, the read of the attribute `attr`
    /// of `module` in an annotation or in the value of a type.
    pub(super) fn after_module_type(
        &self,
        expr: &ast::Expr,
        attr: &ast::ExprAttribute,
        module: ModuleId,
        value: Expr,
    ) -> Result<Expr, Error> {
        if let Some(class) = self.class_named(expr) {
            return self.after(Binding::Class(class), expr, value);
        }
        let name = attr.attr.as_str();
        let var = {
            let names = self.module_unit(module).names.borrow();
            (names.type_forms.contains_key(name))
                .then(|| names.vars.get(name).copied())
                .flatten()
        };
        let Some(var) = var else {
            return Err(unsupported(
                expr,
                "this attribute of a module in an annotation",
            ));
        };
        self.vars.borrow_mut().get_mut(var).flagged = true;
        self.after(Binding::Global(var), expr, value)
    }

    /// The class or the function of `module` that `expr`, the read of
    /// `attr`, gives. The checker gives `expr` the last `def` of the name,
    /// and in a cycle of imports another one may have run last, so each
    /// `def` has to have the same types.
    fn module_member(
        &self,
        expr: &ast::Expr,
        attr: &ast::ExprAttribute,
        module: ModuleId,
    ) -> Result<Option<Named>, Error> {
        let named = self.resolve(expr);
        let Some(Named::Redefined(_, defs)) = &named else {
            return Ok(named);
        };
        let unit = self.module_unit(module);
        let types = |func: &FuncId| {
            let def = self.funcs.borrow().get(*func).def?;
            let info = function_info(unit.model, def)?;
            let params = info.params.into_iter().map(|param| param.shape);
            Some((params.collect::<Vec<_>>(), info.ret))
        };
        let mut all = defs.iter().map(types);
        let first = all.next().flatten();
        let overloaded = (Bindings::of(unit.suite).defs.iter())
            .filter(|def| def.name == attr.attr)
            .count()
            > defs.len();
        if overloaded || first.is_none() || all.any(|types| types != first) {
            return Err(unsupported(
                expr,
                "a function of a module with defs of two types",
            ));
        }
        Ok(named)
    }

    /// Records that the variable `name` of the module takes a value of
    /// `shape`. Two types that the rep of the value tells apart are fine,
    /// since [`Self::checked_attribute`] tests the rep. Any other types, as
    /// `list[int]` and `list[str]`, have to be the same for every value.
    pub(super) fn note_type(&self, name: &str, shape: Option<&Shape>) {
        if self.units.len() == 1 || self.scope.borrow().is_some() {
            return;
        }
        let Some(shape) = shape else {
            return;
        };
        let members = match shape {
            Shape::Union(members) => members.as_slice(),
            shape => std::slice::from_ref(shape),
        };
        let told = |member: &Shape| match member {
            Shape::Int
            | Shape::IntLit(_)
            | Shape::Float
            | Shape::Bool
            | Shape::BoolLit(_)
            | Shape::Str
            | Shape::StrLit(_)
            | Shape::None
            | Shape::EnumMember(..) => true,
            Shape::Instance(class, args) => {
                args.is_empty()
                    && class.known != Some(KnownClass::Object)
                    && !self.is_protocol(class)
            }
            _ => false,
        };
        let found: Vec<_> = (members.iter())
            .filter(|member| !told(member))
            .map(without_literals)
            .collect();
        if found.is_empty() {
            return;
        }
        let mut names = self.namespace().borrow_mut();
        let types = (names.types)
            .entry(name.to_owned())
            .or_insert_with(|| Some(found.clone()));
        if let Some(known) = types
            && !(known.len() == found.len() && found.iter().all(|shape| known.contains(shape)))
        {
            *types = None;
        }
    }

    /// `value`, the read `expr` of a variable of a module, as a value of the
    /// type that the checker gives the read. The checker sees the value at
    /// the end of the code of the module, and the program may read another
    /// one in a cycle of imports, or after a function of the module assigns
    /// the variable.
    fn checked_attribute(&self, expr: &ast::Expr, value: Expr) -> Result<Expr, Error> {
        let text =
            "the variable of the module has a value of another type than the checker gives it";
        let site = self.site(expr.range());
        if value.rep() == Rep::Uniform
            && let Some(numbers) = self.number_reps(expr_shape(self.model(), expr))
        {
            return Ok(self.expect_numbers(value, numbers, (Class::Limit, text.to_owned()), site));
        }
        Ok(match self.narrowed(expr, value)? {
            Expr::Narrow { value, rep } => Expr::Expect {
                value,
                rep,
                class: Class::Limit,
                text: text.to_owned(),
                site,
            },
            value => value,
        })
    }

    /// The check that `module` has a value for `attr`.
    pub(super) fn attribute_check(&self, attr: &ast::ExprAttribute, module: ModuleId) -> Check {
        let name = attr.attr.as_str();
        let unit = self.module_unit(module);
        let (own, path) = (unit.name(), unit.path);
        let missing = format!("module '{own}' has no attribute '{name}'");
        let text = if names::STDLIB_MODULES.binary_search(&own).is_ok() {
            Expr::Str(format!(
                "{missing} (consider renaming '{path}' since it has the same name as the \
                 standard library module named '{own}' and prevents importing that standard \
                 library module)"
            ))
        } else {
            let loading = format!(
                "{missing} (consider renaming '{path}' if it has the same name as a library \
                 you intended to import)"
            );
            Expr::IfElse {
                cond: Box::new(self.module_load(module).is(State::Loading)),
                then: Box::new(Expr::Str(loading)),
                else_: Box::new(Expr::Str(missing)),
            }
        };
        Check {
            site: self.site(attr.range()),
            error: Undefined::Hinted(Box::new(self.attribute_error(unit, name, text))),
        }
    }
}

/// `shape` with the type of each literal and of each member of an `Enum`
/// in a tuple.
fn without_literals(shape: &Shape) -> Shape {
    match shape {
        Shape::IntLit(_) => Shape::Int,
        Shape::BoolLit(_) => Shape::Bool,
        Shape::StrLit(_) => Shape::Str,
        Shape::EnumMember(class, _) => Shape::Instance(class.clone(), Vec::new()),
        Shape::Tuple(items) => Shape::Tuple(items.iter().map(without_literals).collect()),
        shape => shape.clone(),
    }
}
