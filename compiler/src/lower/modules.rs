//! The modules of the program that an import reaches, the code that loads
//! each one, and the reads of their names through the module.

use std::collections::HashSet;

use ruff_db::files::File;
use ruff_db::parsed::parsed_module;
use ruff_python_ast as ast;
use ruff_python_ast::visitor::{Visitor, walk_expr, walk_stmt};
use ruff_text_size::{Ranged, TextRange};
use ty_module_resolver::{ImportingFile, ModuleName, resolve_module};
use ty_python_semantic::types::KnownClass;
use ty_python_semantic::{Db, HasType, SemanticModel};

use super::build::{generated_call, load_global, read};
use super::declare::Imported;
use super::flow::{Bindings, imported_name, is_added_import, is_added_name, live_clauses};
use super::module_names::is_reserved;
use super::resolve::Named;
use super::scope::Scope;
use super::shapes::{Shape, expr_shape, function_info};
use super::{Loaded, Lowering, Module, TESTED, Unit, unsupported};
use crate::Error;
use crate::cpython::{Class, names};
use crate::ir::{
    Binding, Check, CmpOp, Expr, Func, FuncId, ModuleId, Place, Rep, Stmt, Undefined, VarId,
};

/// The number of frames of `importlib` between an import and the code of
/// the module, which count for the limit of the recursion.
const IMPORT_FRAMES: i32 = 5;

/// The number of frames of `importlib` between the import of a module and
/// the import of its package.
const PACKAGE_FRAMES: i32 = 3;

/// The number of frames of `importlib` between a `from` import and the
/// import of a module that it names.
const MEMBER_FRAMES: i32 = 2;

/// What follows the name of a package in the path of its file.
pub(super) const PACKAGE_FILE: &str = "/__init__.py";

/// A module of the standard library of CPython that the compiler knows by
/// name, with no file in the crate `library`. The import of one runs no code
/// in the compiled program.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Known {
    Dataclasses,
    Enum,
    Math,
    Re,
    Sys,
    Typing,
}

impl Known {
    const ALL: [Known; 6] = [
        Known::Dataclasses,
        Known::Enum,
        Known::Math,
        Known::Re,
        Known::Sys,
        Known::Typing,
    ];

    pub fn named(name: &str) -> Option<Known> {
        Known::ALL.into_iter().find(|known| known.name() == name)
    }

    pub fn name(self) -> &'static str {
        match self {
            Known::Dataclasses => "dataclasses",
            Known::Enum => "enum",
            Known::Math => "math",
            Known::Re => "re",
            Known::Sys => "sys",
            Known::Typing => "typing",
        }
    }

    /// Returns `true` if the prelude has the modules of the code of this one
    /// only for a program that imports it, `false` otherwise.
    pub fn is_optional(self) -> bool {
        match self {
            Known::Re | Known::Sys => true,
            Known::Dataclasses | Known::Enum | Known::Math | Known::Typing => false,
        }
    }

    /// Returns `true` if a program may import `name` from the module,
    /// `false` otherwise. A class and a decorator have a meaning in the form
    /// of a class alone, some names of `typing` in an annotation alone, and
    /// a name of `math`, of `re` or of `sys` is checked at its use.
    fn has(self, name: &str) -> bool {
        match self {
            Known::Enum => [
                "Enum", "IntEnum", "StrEnum", "Flag", "IntFlag", "auto", "unique",
            ]
            .contains(&name),
            Known::Dataclasses => {
                ["dataclass", "field", "KW_ONLY", "InitVar", "replace"].contains(&name)
            }
            Known::Typing => {
                ANNOTATION_NAMES.contains(&name)
                    || [
                        "Generic",
                        "NamedTuple",
                        "NewType",
                        "Protocol",
                        "TypeVar",
                        "TypedDict",
                        "assert_never",
                        "final",
                        "overload",
                        "override",
                    ]
                    .contains(&name)
            }
            Known::Math | Known::Re | Known::Sys => true,
        }
    }
}

/// The names of `typing` that the program reads in an annotation alone.
const ANNOTATION_NAMES: [&str; 25] = [
    "Callable",
    "ClassVar",
    "Dict",
    "Final",
    "Generator",
    "Iterable",
    "ItemsView",
    "Iterator",
    "KeysView",
    "List",
    "Literal",
    "LiteralString",
    "Mapping",
    "Never",
    "NoReturn",
    "NotRequired",
    "Optional",
    "Self",
    "Required",
    "Sequence",
    "Set",
    "Tuple",
    "TypeAlias",
    "Union",
    "ValuesView",
];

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
        for (alias, from) in imports_in(loaded.module.suite()) {
            for name in imported_modules(&loaded.model, alias, from) {
                let known = |source: &Source| source.name == name.as_str();
                if found.iter().chain(&sources).any(known) {
                    continue;
                }
                let source = module_source(db, main, &loaded.model, (&name, alias))
                    .map_err(|error| error.in_file(path))?;
                let Some(ModuleFile {
                    file,
                    relative,
                    library,
                }) = source
                else {
                    continue;
                };
                let path = match library {
                    Some(_) => format!("{}{relative}", crate::CPYTHON_LIBRARY),
                    None => format!("{}/{relative}", dir.trim_end_matches('/')),
                };
                sources.push(Source {
                    name: name.as_str().to_owned(),
                    path,
                    loaded: Loaded {
                        library,
                        ..Loaded::new(db, file)
                    },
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

/// The modules that the statements of `loaded` import, in the functions and
/// the classes too, as the module itself or as the module of a name.
pub(super) fn modules_imported_by(loaded: &Loaded) -> Vec<String> {
    (imports_in(loaded.module.suite()).into_iter())
        .filter_map(|(alias, from)| match from {
            Some(from) => from_module(&loaded.model, from).map(|module| module.as_str().to_owned()),
            None => Some(alias.name.as_str().to_owned()),
        })
        .collect()
}

/// Returns `true` if a file of the program has the module `name`, which an
/// import in the file of `model` reads, `false` otherwise.
fn is_first_party(model: &SemanticModel, name: &ModuleName) -> bool {
    let db = model.db();
    resolve_module(db, importing_file(model), name)
        .and_then(|module| module.search_path(db))
        .is_some_and(|path| path.is_first_party())
}

/// The file of `model`, as the file of an import.
fn importing_file<'db>(model: &SemanticModel<'db>) -> ImportingFile<'db> {
    let db = model.db();
    ImportingFile::ResolverFile(db.program_file(model.file()).resolver_file(db))
}

/// The full name of the module that `from`, in the file of `model`, imports
/// from. `None` for a relative import with no package to start from.
fn from_module(model: &SemanticModel, from: &ast::StmtImportFrom) -> Option<ModuleName> {
    ModuleName::from_import_statement(model.db(), importing_file(model), from).ok()
}

/// The modules that `alias`, in the file of `model`, may load, in the
/// statement `from` for a `from` import, each one after the package that it
/// is in. None of them is a [`Known`] module, but a file of the program with
/// the name of one hides it, as the checker reads it.
fn imported_modules(
    model: &SemanticModel,
    alias: &ast::Alias,
    from: Option<&ast::StmtImportFrom>,
) -> Vec<ModuleName> {
    let module = match from {
        Some(from) => from_module(model, from),
        None => ModuleName::new(&alias.name),
    };
    let Some(module) = module else {
        return Vec::new();
    };
    if Known::named(&module).is_some() && !is_first_party(model, &module) {
        return Vec::new();
    }
    // CPython looks for a module when the package lacks the name.
    let member = from.and_then(|_| ModuleName::new(&alias.name));
    let member = member.map(|member| {
        let mut name = module.clone();
        name.extend(&member);
        name
    });
    let mut names: Vec<_> = member.into_iter().chain(module.ancestors()).collect();
    names.reverse();
    names
}

/// Returns `true` if `unit` is a file of the program with the name of a
/// module of the library of CPython, `false` otherwise.
fn shadows(unit: &Unit) -> bool {
    unit.library.is_none() && names::STDLIB_MODULES.binary_search(&unit.name()).is_ok()
}

/// The path of the file of the module `name`, which is a package when
/// `is_package`, from the directory of its first package.
fn relative_path(name: &ModuleName, is_package: bool) -> String {
    let end = if is_package { PACKAGE_FILE } else { ".py" };
    format!("{}{end}", name.as_str().replace('.', "/"))
}

/// The file of a module that an import takes.
struct ModuleFile {
    file: File,
    /// The path from the directory of the program or of the library of
    /// CPython.
    relative: String,
    /// The module of the library of CPython that the file is.
    library: Option<&'static library::Module>,
}

/// The file of the module `name`, which `alias`, of an import in the file
/// of `model`, takes. `None` when neither the program nor the library of
/// CPython has the module.
fn module_source(
    db: &dyn Db,
    main: &Loaded,
    model: &SemanticModel,
    (name, alias): (&ModuleName, &ast::Alias),
) -> Result<Option<ModuleFile>, Error> {
    let Some(module) = resolve_module(db, importing_file(model), name) else {
        return Ok(None);
    };
    // Only a namespace package has no search path.
    let Some(search_path) = module.search_path(db) else {
        return Err(unsupported(alias, "an import of a namespace package"));
    };
    let relative = relative_path(name, module.kind(db).is_package());
    let Some(file) = module.file(db) else {
        return Ok(None);
    };
    if !search_path.is_first_party() {
        let library = library::module(&relative);
        return Ok(library.is_some().then_some(ModuleFile {
            file,
            relative,
            library,
        }));
    }
    let last = name.components().next_back().unwrap_or_default();
    let refused = if file == main.file {
        // CPython runs the file again, as a module with another name.
        Some("an import of the main file")
    } else if last == "__init__" {
        // CPython runs the file of the package again.
        Some("an import of __init__")
    } else if file.is_stub(db) {
        // CPython runs the `.py`, which may be another program.
        Some("an import of a module with a stub")
    } else if let Some(package) = name.parent() {
        // The load of the module binds its name in the package, where the
        // name of a builtin hides the builtin from then on.
        let hides = is_reserved(last)
            || last == "self"
            || (names::BUILTINS.contains(&last) && package_reads(db, model, &package, last));
        hides.then_some("an import of a submodule with this name")
    } else if last == TESTED || names::LOADED_MODULES.binary_search(&last).is_ok() {
        // CPython gives its own module, or its traceback uses the file.
        Some("an import of a file with the name of a module of CPython")
    } else {
        None
    };
    if let Some(what) = refused {
        return Err(unsupported(alias, what));
    }
    Ok(Some(ModuleFile {
        file,
        relative,
        library: None,
    }))
}

/// Returns `true` if the file of `package` has the name `id` anywhere,
/// `false` otherwise.
fn package_reads(db: &dyn Db, model: &SemanticModel, package: &ModuleName, id: &str) -> bool {
    let Some(file) = resolve_module(db, importing_file(model), package).and_then(|m| m.file(db))
    else {
        return false;
    };
    let parsed = parsed_module(db, db.program_file(file).python_file(db)).load(db);
    let mut names = Names { id, found: false };
    names.visit_body(parsed.suite());
    names.found
}

/// The visitor that finds whether a suite has the name `id`.
struct Names<'a> {
    id: &'a str,
    found: bool,
}

impl<'a> Visitor<'a> for Names<'_> {
    fn visit_expr(&mut self, expr: &'a ast::Expr) {
        match expr {
            ast::Expr::Name(name) if name.id.as_str() == self.id => self.found = true,
            expr => walk_expr(self, expr),
        }
    }
}

impl<'a, 'db> Lowering<'a, 'db> {
    /// The file of `module`.
    pub(super) fn module_unit(&self, module: ModuleId) -> &'a Unit<'a, 'db> {
        self.units
            .get(module.index())
            .expect("a module of the program")
    }

    /// The modules of the program that an import loads, with their ids.
    fn imported_units(&self) -> impl Iterator<Item = (ModuleId, &'a Unit<'a, 'db>)> + use<'a, 'db> {
        (self.units.iter()).filter_map(|unit| match unit.module {
            Module::Imported { id, .. } => Some((id, unit)),
            Module::Main(_) | Module::Prelude(_) => None,
        })
    }

    fn module_load(&self, module: ModuleId) -> Load {
        *(self.loads.borrow().get(&module)).expect("a module that an import loads")
    }

    /// The module of the program named `name`, which an import loads.
    pub(super) fn program_module(&self, name: &str) -> Option<ModuleId> {
        let (id, _) = (self.imported_units()).find(|(_, unit)| unit.name() == name)?;
        Some(id)
    }

    /// The module of the program named `name` in the package `package`.
    fn submodule(&self, package: ModuleId, name: &str) -> Option<ModuleId> {
        self.program_module(&self.module_unit(package).qualified(name))
    }

    /// The package that the module `unit` is in, with the name of the module
    /// in the package.
    fn package_of(&self, unit: &Unit<'a, 'db>) -> Option<(ModuleId, &'a str)> {
        let (package, name) = unit.name().rsplit_once('.')?;
        Some((self.program_module(package)?, name))
    }

    /// The packages that `module` is in, each one before the package that
    /// it is in.
    fn packages_of(&self, module: ModuleId) -> Vec<ModuleId> {
        let package = |module: &ModuleId| Some(self.package_of(self.module_unit(*module))?.0);
        std::iter::successors(package(&module), package).collect()
    }

    /// Declares the name that each module of a package has in the package.
    /// The load of the module binds it.
    pub(super) fn declare_submodules(&self) {
        for (id, unit) in self.imported_units() {
            if let Some((package, name)) = self.package_of(unit) {
                self.add_import(&self.module_unit(package).names, name, Imported::Module(id));
            }
        }
    }

    /// Reserves the function that loads each module that an import reaches.
    pub(super) fn declare_loads(&self) {
        for (id, _) in self.imported_units() {
            let state = self.vars.borrow_mut().add_unnamed(Rep::Int);
            let func = self.reserve(Vec::new(), Rep::None);
            self.loads.borrow_mut().insert(id, Load { state, func });
        }
    }

    /// Lowers the code of each module that an import reaches.
    pub(super) fn lower_modules(&self) -> Result<(), Error> {
        for (id, unit) in self.imported_units() {
            let load = self.module_load(id);
            let code = self.in_unit(unit, || self.body(unit.suite))?;
            let mut body = vec![load.set(State::Loading)];
            let failed = vec![load.set(State::Failed)];
            body.extend(counted(IMPORT_FRAMES, code, failed));
            body.push(load.set(State::Loaded));
            if let Some((package, name)) = self.package_of(unit) {
                let names = self.module_unit(package).names.borrow();
                let (id, _) = names.imports.get(name).expect("a declared submodule");
                body.push(Stmt::Import(*id));
            }
            let func = Func::new(true, 0, Vec::new(), Rep::None, body);
            self.lowered.borrow_mut().insert(load.func.index(), func);
        }
        Ok(())
    }

    /// The statement `import`, which loads and binds each module in order.
    pub(super) fn import_modules(&self, import: &ast::StmtImport) -> Result<Vec<Stmt>, Error> {
        let mut stmts = Vec::new();
        for alias in &import.names {
            let name = alias.name.as_str();
            match self.program_module(name) {
                Some(module) => {
                    stmts.extend(self.load_module(module, import.range()));
                    // A package may have raised after it loaded the module.
                    // The import reads the top package, and with `as` it
                    // reads the module through every package.
                    let packages = self.packages_of(module);
                    let read = match alias.asname {
                        Some(_) => packages.len(),
                        None => 1,
                    };
                    let read = packages.iter().rev().take(read);
                    stmts.extend(read.map(|id| self.failed_module_check(*id, import.range())));
                }
                None => match Known::named(name) {
                    None | Some(Known::Typing) => {
                        return Err(unsupported(alias, "an import of this module"));
                    }
                    Some(
                        Known::Dataclasses | Known::Enum | Known::Math | Known::Re | Known::Sys,
                    ) => {}
                },
            }
            stmts.push(self.bind_import(imported_name(alias)));
        }
        Ok(stmts)
    }

    /// The statement `i`, a `from` import from a module that the compiler
    /// knows.
    pub(super) fn import_known(&self, i: &ast::StmtImportFrom) -> Result<Vec<Stmt>, Error> {
        let known = (i.module.as_ref())
            .filter(|_| i.level == 0)
            .and_then(|module| Known::named(module.as_str()))
            .ok_or_else(|| unsupported(i, "an import from this module"))?;
        if let Some(alias) = i.names.iter().find(|alias| alias.name.as_str() == "*") {
            return Err(unsupported(alias, "an import of every name"));
        }
        if let Some(alias) = i.names.iter().find(|alias| !known.has(alias.name.as_str())) {
            return Err(unsupported(alias, "an import of this name"));
        }
        Ok((i.names.iter())
            .map(|alias| self.bind_import(imported_name(alias)))
            .collect())
    }

    /// Records that the import of `name`, which takes no value, ran in the
    /// function or in the module that the lowering is in.
    pub(super) fn bind_import(&self, name: &str) -> Stmt {
        match self.local_import(name) {
            Some((Binding::Local(var), _)) => Stmt::Assign {
                targets: vec![Place::Local(var)],
                value: Expr::Bool(true),
            },
            _ => {
                let names = self.namespace().borrow();
                let (id, _) = names.imports.get(name).expect("a declared import");
                Stmt::Import(*id)
            }
        }
    }

    /// Declares each name that an import of the function binds, before the
    /// variables of the function.
    pub(super) fn declare_local_imports(&self, bindings: &Bindings<'a>) -> Result<(), Error> {
        for &(name, alias, from) in &bindings.imports {
            if bindings.globals.contains(name) {
                return Err(unsupported(alias, "an import of a global in a function"));
            }
            if name == "self" {
                return Err(unsupported(alias, "an import that binds self"));
            }
            let is_param = |scope: &Scope| {
                (scope.order.iter().take(scope.params)).any(|param| param == name)
                    || scope.cls.as_ref().is_some_and(|(cls, _)| cls == name)
            };
            if self.context.scope.borrow().as_ref().is_some_and(is_param) {
                return Err(unsupported(alias, "an import that binds a parameter"));
            }
            let Some(imported) = self.local_imported(alias, from)? else {
                let rep = (self.rep_of(expr_shape(self.model(), alias)))
                    .ok_or_else(|| unsupported(alias, "an import of this name of a module"))?;
                self.declare_var(name, rep, alias)?;
                continue;
            };
            let mut scope = self.context.scope.borrow_mut();
            let scope = scope.as_mut().expect("the scope of the function");
            match scope.imports.get(name) {
                Some(known) if *known == imported => continue,
                Some(_) => return Err(unsupported(alias, "a name of two imports")),
                None if scope.vars.find(name).is_some() => {
                    return Err(unsupported(alias, "a name of an import and of a variable"));
                }
                None => {}
            }
            scope.vars.add(name, Rep::Bool);
            scope.imports.insert(name.to_owned(), imported);
        }
        Ok(())
    }

    /// [`Self::imported`] for an import of a function, after the names of
    /// every module are declared, and `None` for the value of a variable.
    fn local_imported(
        &self,
        alias: &ast::Alias,
        from: Option<&ast::StmtImportFrom>,
    ) -> Result<Option<Imported>, Error> {
        let imported = self.followed(alias, self.imported(alias, from)?)?;
        let Imported::Name { module, name } = &imported else {
            return Ok(Some(imported));
        };
        let variable = member_variable(self.module_unit(*module), name)
            .map_err(|what| unsupported(alias, what))?;
        Ok(match variable {
            Some(_) => None,
            None => Some(imported),
        })
    }

    /// What `alias` imports, in the statement `from` for a `from` import.
    /// The module that a name comes from may import it from another one,
    /// which [`Self::followed`] finds.
    pub(super) fn imported(
        &self,
        alias: &ast::Alias,
        from: Option<&ast::StmtImportFrom>,
    ) -> Result<Imported, Error> {
        let name = alias.name.as_str();
        let Some(from) = from else {
            // `import a.b` binds `a`.
            let name = match alias.asname {
                Some(_) => name,
                None => imported_name(alias),
            };
            return Ok(match self.program_module(name) {
                Some(module) => Imported::Module(module),
                None => Imported::Known {
                    module: Known::named(name)
                        .ok_or_else(|| unsupported(alias, "an import of this module"))?,
                    member: None,
                },
            });
        };
        let unit = self.context.unit.get();
        let Some(module) = self.source_of(unit, from) else {
            let module =
                from_module(unit.model, from).and_then(|module| Known::named(module.as_str()));
            return match module {
                Some(module) => Ok(Imported::Known {
                    module,
                    member: Some(name.to_owned()),
                }),
                None if is_added_name(imported_name(alias)) => Ok(Imported::Type),
                None => Err(unsupported(from, "an import from this module")),
            };
        };
        if name == "*" {
            return Err(unsupported(alias, "an import of every name"));
        }
        Ok(match self.submodule(module, name) {
            Some(module) => Imported::Module(module),
            None => Imported::Name {
                module,
                name: name.to_owned(),
            },
        })
    }

    /// `imported`, which `alias` imports, or what the module that defines it
    /// has, when the module that it comes from imports it.
    pub(super) fn followed(
        &self,
        alias: &ast::Alias,
        imported: Imported,
    ) -> Result<Imported, Error> {
        let mut seen = vec![imported];
        loop {
            let last = seen.last().expect("an import");
            let Imported::Name { module, name } = last else {
                return Ok(last.clone());
            };
            let next = match self.module_unit(*module).names.borrow().imports.get(name) {
                None => return Ok(last.clone()),
                Some((_, next)) => next.clone(),
            };
            if seen.contains(&next) {
                return Err(unsupported(
                    alias,
                    "an import of a name that no module defines",
                ));
            }
            seen.push(next);
        }
    }

    /// The module of the program that `from`, in the file `unit`, imports
    /// from.
    pub(super) fn source_of(
        &self,
        unit: &Unit<'a, 'db>,
        from: &ast::StmtImportFrom,
    ) -> Option<ModuleId> {
        self.program_module(&from_module(unit.model, from)?)
    }

    /// Declares what `name`, which `alias` imports, takes from another
    /// module of the program, once the names of that module are declared. A
    /// variable gives its value to a new variable. Anything else has to be
    /// the same from the first import that gives it to the end of the
    /// program.
    pub(super) fn declare_member(&self, name: &str, alias: &ast::Alias) -> Result<(), Error> {
        let origin = self.origin_of(self.context.unit.get(), name);
        if origin.import.is_none() {
            return Ok(());
        }
        let variable =
            member_variable(origin.unit, &origin.name).map_err(|what| unsupported(alias, what))?;
        if let Some(var) = variable {
            let rep = self.vars.borrow().get(var).rep;
            let copy = self.vars.borrow_mut().add_named(rep);
            let mut own = self.namespace().borrow_mut();
            own.imports.remove(name);
            own.copied.insert(name.to_owned());
            own.vars.insert(name.to_owned(), copy);
        }
        Ok(())
    }

    /// The statement `from`, an import from `module`, which loads the module
    /// and each module that it names, and then reads and binds each name in
    /// order.
    pub(super) fn import_from(
        &self,
        from: &ast::StmtImportFrom,
        module: ModuleId,
    ) -> Result<Vec<Stmt>, Error> {
        let mut stmts = self.load_module(module, from.range());
        for alias in &from.names {
            if let Some(member) = self.submodule(module, &alias.name) {
                let run = self.run_module(member, from.range());
                stmts.push(
                    self.when_unloaded(member, counted(MEMBER_FRAMES, vec![run], Vec::new())),
                );
                stmts.push(self.failed_module_check(member, from.range()));
            }
        }
        for alias in &from.names {
            // The import takes a module whose code still runs, before the
            // package has its name.
            if self.submodule(module, &alias.name).is_none() {
                stmts.push(Stmt::If {
                    cond: Expr::Bound(self.member_binding(module, &alias.name)),
                    then: Vec::new(),
                    else_: self.import_error(from, module, &alias.name)?,
                });
            }
            let bound = imported_name(alias);
            if self.import_of(bound).is_some() {
                stmts.push(self.bind_import(bound));
                continue;
            }
            let (to, rep) = self.find_var(bound).expect("a variable of an import");
            let value = {
                let source = self.module_unit(module).names.borrow();
                let from =
                    *(source.vars.get(alias.name.as_str())).expect("a variable of the module");
                load_global(from, self.vars.borrow().get(from).rep)
            };
            // A read of a global checks the type of the value.
            let value = match to {
                Place::Global(_) => value,
                Place::Local(_) => {
                    let value = self.checked_variable(alias, value)?;
                    (self.coerce_or_narrow(value, rep, self.site(alias.range())))
                        .ok_or_else(|| unsupported(alias, "an import of this name of a module"))?
                }
            };
            stmts.push(Stmt::Assign {
                targets: vec![to],
                value,
            });
        }
        Ok(stmts)
    }

    /// The binding of the name `name` of `module`, which an import takes.
    fn member_binding(&self, module: ModuleId, name: &str) -> Binding {
        let names = self.module_unit(module).names.borrow();
        let binding = names.binding(name).expect("a name of the module");
        if let Binding::Global(var) = binding {
            self.vars.borrow_mut().get_mut(var).flagged = true;
        }
        binding
    }

    /// Raises the `ImportError` of `from`, an import of `name` from
    /// `module`, which has no value for it.
    fn import_error(
        &self,
        from: &ast::StmtImportFrom,
        module: ModuleId,
        name: &str,
    ) -> Result<Vec<Stmt>, Error> {
        let unit = self.module_unit(module);
        let (own, path) = (unit.name(), unit.path);
        let load = self.module_load(module);
        let site = self.site(from.range());
        let missing = format!("cannot import name '{name}' from '{own}' (");
        let renaming = |rest: &str| {
            // The `repr` of the program brings the tables of Unicode.
            if let Some(path) = ascii_repr(path) {
                return Ok(Expr::Str(format!(
                    "{missing}consider renaming {path}{rest}"
                )));
            }
            let path = self.repr_at(Expr::Str(path.to_owned()), site)?;
            Ok::<_, Error>(Expr::Join {
                parts: vec![
                    Expr::Str(format!("{missing}consider renaming ")),
                    path,
                    Expr::Str(rest.to_owned()),
                ],
                site,
            })
        };
        let text = if shadows(unit) {
            renaming(&shadows_library(own))?
        } else {
            let loading = if own.contains('.') {
                Expr::Str(format!(
                    "cannot import name '{name}' from partially initialized module \
                     '{own}'{CIRCULAR} ({path})"
                ))
            } else {
                renaming(SHADOWS_INTENDED)?
            };
            Expr::IfElse {
                cond: Box::new(load.is(State::Loading)),
                then: Box::new(loading),
                else_: Box::new(Expr::Str(format!("{missing}{path})"))),
            }
        };
        let class = self.cached_exception("ImportError");
        // The traceback of CPython imports the module again to find the
        // suggestion in its top package, which runs the code of a module
        // that raised. The program does not run it, and suggests no name.
        let top = self.packages_of(module).last().copied();
        let failed = (std::iter::once(module).chain(top))
            .map(|module| (self.module_load(module).state, State::Failed as i32))
            .collect();
        let searched = self.module_unit(top.unwrap_or(module));
        let hint = self.import_hint(searched, name, failed);
        Ok(self.raise_hinted(class, text, hint, site))
    }

    /// Loads the packages that `module` is in and then `module`, in an
    /// import at `range`. The code of a package may load the module.
    fn load_module(&self, module: ModuleId, range: TextRange) -> Vec<Stmt> {
        let mut stmts = Vec::new();
        if let Some((package, _)) = self.package_of(self.module_unit(module)) {
            let load = counted(PACKAGE_FRAMES, self.load_module(package, range), Vec::new());
            stmts.push(self.when_unloaded(module, load));
        }
        let run = self.run_module(module, range);
        stmts.push(self.when_unloaded(module, vec![run]));
        stmts.push(self.failed_module_check(module, range));
        stmts
    }

    /// Runs `then` when no import loaded `module`.
    fn when_unloaded(&self, module: ModuleId, then: Vec<Stmt>) -> Stmt {
        Stmt::If {
            cond: self.module_load(module).is(State::Unloaded),
            then,
            else_: Vec::new(),
        }
    }

    /// Runs the code of `module`, which an import at `range` loads.
    fn run_module(&self, module: ModuleId, range: TextRange) -> Stmt {
        let func = self.module_load(module).func;
        let call = generated_call(func, Vec::new(), Rep::None, self.site(range));
        Stmt::Expr(call)
    }

    /// Stops the program at `range`, an import of `module`, when the code of
    /// the module raised before. CPython runs the code again, in a new
    /// module, while the program has one copy of each global.
    fn failed_module_check(&self, module: ModuleId, range: TextRange) -> Stmt {
        let text = "the program imports again a module whose code raised an exception";
        let text = Some(Expr::Str(text.to_owned()));
        Stmt::If {
            cond: self.module_load(module).is(State::Failed),
            then: vec![self.raise_stmt(Class::Limit, text, self.site(range))],
            else_: Vec::new(),
        }
    }

    /// The module of the program that `expr` reads, as `m` does after
    /// `import m`, and `a.b` after an `import b` in the module `a`.
    pub(super) fn module_of(&self, expr: &ast::Expr) -> Option<ModuleId> {
        match expr {
            ast::Expr::Name(name) => match self.import_of(&name.id)? {
                (_, Imported::Module(module)) => Some(module),
                _ => None,
            },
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
        match self.module_member(expr, attr, module)? {
            Some(Named::Type { .. }) => return Err(unsupported(expr, "a type of a module")),
            Some(named) => return self.named_value(expr.into(), named),
            None => {}
        }
        let var = {
            let names = unit.names.borrow();
            let refused = if names.types.get(name) == Some(&None) {
                Some(TWO_TYPES)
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
        self.checked_variable(expr, value)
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
            Some(Named::Type { var, form }) => match self.type_form_call(call, var, form)? {
                Some(value) => Ok(value),
                None => self.call_value(call),
            },
            Some(Named::Classes) | None => self.call_value(call),
        }
    }

    /// The statements that check `expr`, the read of an attribute of a
    /// module in a type.
    pub(super) fn module_type_check(&self, expr: &ast::Expr) -> Result<Vec<Stmt>, Error> {
        match self.resolve(expr) {
            Some(named @ (Named::Class(_) | Named::Type { .. })) => {
                self.name_check(named.binding().expect("a class or a type"), expr)
            }
            _ => Err(unsupported(expr, "this attribute of a module in a type")),
        }
    }

    /// The class, the function or the type of `module` that `expr`, the
    /// read of `attr`, gives. The checker gives `expr` the last `def` of the name,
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
    /// since [`Self::checked_variable`] tests the rep. Any other types, as
    /// `list[int]` and `list[str]`, have to be the same for every value. A
    /// fixed tuple whose items have one type `X` counts as `tuple[X, ...]`,
    /// since a read of that type converts it.
    pub(super) fn note_type(&self, name: &str, shape: Option<&Shape>) {
        if self.units.len() == 1 || self.context.scope.borrow().is_some() {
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
        let mut found: Vec<Shape> = Vec::new();
        for shape in members.iter().filter(|member| !told(member)) {
            let shape = match without_literals(shape) {
                Shape::Tuple(mut items)
                    if items
                        .first()
                        .is_some_and(|first| items.iter().all(|item| item == first)) =>
                {
                    Shape::TupleOf(Box::new(items.swap_remove(0)))
                }
                shape => shape,
            };
            if !found.contains(&shape) {
                found.push(shape);
            }
        }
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

    /// `value`, the read `expr` of a variable of a module, or of a variable
    /// that an import gives the value of one, or the import itself, as a
    /// value of the type that the checker gives `expr`. The checker sees the
    /// value at the end of the code of the module, and the program may read
    /// another one in a cycle of imports, or after a function of the module
    /// assigns the variable.
    pub(super) fn checked_variable<N: HasType + Ranged>(
        &self,
        expr: &N,
        value: Expr,
    ) -> Result<Expr, Error> {
        let text =
            "the variable of the module has a value of another type than the checker gives it";
        self.expect_type((expr, expr.range()), value, text.to_owned(), true)
    }

    /// The check that `module` has a value for `attr`.
    pub(super) fn attribute_check(&self, attr: &ast::ExprAttribute, module: ModuleId) -> Check {
        let name = attr.attr.as_str();
        let unit = self.module_unit(module);
        let (own, path) = (unit.name(), unit.path);
        let missing = format!("module '{own}' has no attribute '{name}'");
        let when = |module: ModuleId, state, then, else_| Expr::IfElse {
            cond: Box::new(self.module_load(module).is(state)),
            then: Box::new(Expr::Str(then)),
            else_: Box::new(else_),
        };
        let text = if shadows(unit) {
            Expr::Str(format!(
                "{missing} (consider renaming '{path}'{}",
                shadows_library(own)
            ))
        } else {
            let loading = if own.contains('.') {
                format!(
                    "partially initialized module '{own}' from '{path}' has no attribute \
                     '{name}'{CIRCULAR}"
                )
            } else {
                format!("{missing} (consider renaming '{path}'{SHADOWS_INTENDED}")
            };
            let loaded = match self.submodule(module, name) {
                Some(submodule) => {
                    let text = format!("cannot access submodule '{name}' of module '{own}'");
                    let text = format!("{text}{CIRCULAR}");
                    when(submodule, State::Loading, text, Expr::Str(missing))
                }
                None => Expr::Str(missing),
            };
            when(module, State::Loading, loading, loaded)
        };
        Check {
            site: self.site(attr.range()),
            error: Undefined::Hinted(Box::new(self.attribute_error(unit, name, text))),
        }
    }
}

/// The end of the error of a missing name of a module of the program with
/// the name `name` of a module of the standard library, after the path.
fn shadows_library(name: &str) -> String {
    format!(
        " since it has the same name as the standard library module named '{name}' and prevents \
         importing that standard library module)"
    )
}

/// The end of the error of a missing name of a module whose code runs,
/// after the path.
const SHADOWS_INTENDED: &str = " if it has the same name as a library you intended to import)";

/// The end of the error of a name that a module lacks in a cycle of
/// imports.
const CIRCULAR: &str = " (most likely due to a circular import)";

/// The `repr` of `text`, and `None` when it has a character out of ASCII.
fn ascii_repr(text: &str) -> Option<String> {
    if !text.is_ascii() {
        return None;
    }
    let quote = match text.contains('\'') && !text.contains('"') {
        true => '"',
        false => '\'',
    };
    let mut repr = String::from(quote);
    for c in text.chars() {
        match c {
            '\\' => repr.push_str("\\\\"),
            '\n' => repr.push_str("\\n"),
            '\r' => repr.push_str("\\r"),
            '\t' => repr.push_str("\\t"),
            c if c == quote => repr.extend(['\\', c]),
            c if c.is_ascii_control() => repr.push_str(&format!("\\x{:02x}", u32::from(c))),
            c => repr.push(c),
        }
    }
    repr.push(quote);
    Some(repr)
}

/// `body`, which runs code of a module with `frames` more frames of
/// `importlib`, and then `failed` if the code raises.
fn counted(frames: i32, mut body: Vec<Stmt>, mut failed: Vec<Stmt>) -> Vec<Stmt> {
    body.insert(0, Stmt::AddDepth(frames));
    failed.extend([Stmt::AddDepth(-frames), Stmt::Reraise]);
    vec![
        Stmt::Try {
            body,
            handler: failed,
            else_: Vec::new(),
            frame: true,
        },
        Stmt::AddDepth(-frames),
    ]
}

const TWO_TYPES: &str = "a variable of a module with values of two types";

/// The variable `name` of `unit` when an import of the name takes its value,
/// `None` when the name is a function, a class or a type, and what the
/// compiler refuses in the import otherwise.
fn member_variable(unit: &Unit, name: &str) -> Result<Option<VarId>, &'static str> {
    let names = unit.names.borrow();
    if names.redefined.contains_key(name) {
        return Err("an import of a function with more than one def");
    }
    if names.funcs.contains_key(name) {
        // Each run of the `def` makes a function with new defaults.
        if defs_in_loops(unit.suite).contains(name) {
            return Err("an import of a function with a def in a loop");
        }
        return Ok(None);
    }
    if let Some(classes) = names.classes.get(name) {
        if classes.len() > 1 {
            return Err("an import of a name of two classes");
        }
        return Ok(None);
    }
    if names.type_forms.contains_key(name) {
        return Ok(None);
    }
    if names.types.get(name) == Some(&None) {
        return Err(TWO_TYPES);
    }
    let var = names.vars.get(name).copied();
    var.map(Some).ok_or("an import of this name of a module")
}

/// Each alias of each import in `suite`, with the statement of a `from`
/// import, in the functions and the classes too.
fn imports_in(suite: &[ast::Stmt]) -> Vec<(&ast::Alias, Option<&ast::StmtImportFrom>)> {
    struct Imports<'a>(Vec<(&'a ast::Alias, Option<&'a ast::StmtImportFrom>)>);
    impl<'a> Visitor<'a> for Imports<'a> {
        fn visit_stmt(&mut self, stmt: &'a ast::Stmt) {
            match stmt {
                stmt if is_added_import(stmt) => {}
                ast::Stmt::If(i) => live_clauses(i).for_each(|(_, body)| self.visit_body(body)),
                ast::Stmt::Import(i) => self.0.extend(i.names.iter().map(|alias| (alias, None))),
                ast::Stmt::ImportFrom(i) => {
                    self.0.extend(i.names.iter().map(|alias| (alias, Some(i))));
                }
                _ => walk_stmt(self, stmt),
            }
        }
        fn visit_expr(&mut self, _: &'a ast::Expr) {}
    }
    let mut imports = Imports(Vec::new());
    imports.visit_body(suite);
    imports.0
}

/// The functions of `suite` with a `def` in a `for` or a `while`.
fn defs_in_loops(suite: &[ast::Stmt]) -> HashSet<&str> {
    struct Loops<'a>(HashSet<&'a str>);
    impl<'a> Visitor<'a> for Loops<'a> {
        fn visit_stmt(&mut self, stmt: &'a ast::Stmt) {
            match stmt {
                ast::Stmt::FunctionDef(_) | ast::Stmt::ClassDef(_) => {}
                ast::Stmt::For(_) | ast::Stmt::While(_) => {
                    let defs = Bindings::of(std::slice::from_ref(stmt)).defs;
                    self.0.extend(defs.iter().map(|def| def.name.as_str()));
                }
                _ => walk_stmt(self, stmt),
            }
        }
    }
    let mut loops = Loops(HashSet::new());
    loops.visit_body(suite);
    loops.0
}

/// `shape` with the type of each literal and of each member of an `Enum`
/// in a tuple.
pub(super) fn without_literals(shape: &Shape) -> Shape {
    match shape {
        Shape::IntLit(_) => Shape::Int,
        Shape::BoolLit(_) => Shape::Bool,
        Shape::StrLit(_) => Shape::Str,
        Shape::EnumMember(class, _) => Shape::Instance(class.clone(), Vec::new()),
        Shape::Tuple(items) => Shape::Tuple(items.iter().map(without_literals).collect()),
        shape => shape.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::Known;

    #[test]
    fn the_checker_lets_each_known_module_through() {
        assert_eq!(Known::ALL.map(Known::name), library::KNOWN);
    }
}
