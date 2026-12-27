//! From the syntax tree and the types of the checker to the IR.

mod binding;
mod build;
mod builtin_value;
mod call;
mod capture;
mod class;
mod class_flow;
mod class_value;
mod closure;
mod comprehension;
mod consumer;
mod declare;
mod doctest;
mod enums;
mod exceptions;
mod expr;
mod flow;
mod format;
mod funcs;
mod generator;
mod hash;
mod identity;
mod imported;
mod index;
mod init;
mod iterators;
mod late;
mod library;
mod math;
mod module_names;
mod modules;
mod name_error;
mod params;
mod percent;
mod prelude;
mod private;
mod protocol;
mod resolve;
mod scope;
mod set;
mod shapes;
mod sites;
mod special;
mod stmt;
mod structural;
mod tuple;
mod typing;
mod unpack;
mod vars;
mod with;
mod yields;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::rc::Rc;

use ruff_db::files::File;
use ruff_db::parsed::{ParsedModuleRef, parsed_module};
use ruff_db::source::{SourceText, source_text};
use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange, TextSize};
use ty_python_semantic::types::KnownClass;
use ty_python_semantic::{Db, HasType, SemanticModel};

use crate::cpython::names;
use crate::cpython::traceback::FileLines;
use crate::ir::{
    ArrayId, ArrayType, Capture, ClassId, Expr, Func, FuncId, FuncType, FuncTypeId, Identity,
    Import, ModuleId, Place, Program, Raising, Rep, Site, SiteFrame, Stmt, ValueKind, VarId, Wasi,
};
use crate::{Docstring, Error, MainFile, Options, Unsupported};
use build::{read, read_held};
use builtin_value::BuiltinFunc;
use capture::rebound;
use class::Classes;
use doctest::Tests;
use flow::{Bindings, global_names, has_annotation};
use funcs::Funcs;
use name_error::{Suggestion, unbound_local};
use params::{MAX_PARAMS, Sig};
use scope::{Comprehension, Namespace, Scope, Vars, extended};
use shapes::{DefId, Shape, expr_shape, shared_constraints};
use sites::{SiteKey, attr_ranges};
use special::{Op, Side};

/// The program of `main`. With `tests`, the docstrings of the file and
/// whether the report shows every example, the program runs the doctests
/// after the body of the file.
pub(crate) fn lower(
    db: &dyn Db,
    main: MainFile,
    tests: Option<(&[Docstring], &[String], bool)>,
    options: Options,
) -> Result<Program, Error> {
    // The modules of such a program hide the ones of the library.
    let program_in_library = Path::new(main.dir) == Path::new(crate::CPYTHON_LIBRARY);
    lower_program(db, main, tests, options)
        .map_err(|error| error.in_file(main.path).with_source(program_in_library))
}

/// [`lower`], where an error in the main file may have no path.
fn lower_program(
    db: &dyn Db,
    MainFile { file, path, dir }: MainFile,
    tests: Option<(&[Docstring], &[String], bool)>,
    options: Options,
) -> Result<Program, Error> {
    let main = Loaded::new(db, file);
    let name = match tests {
        Some(_) => TESTED,
        None => MAIN,
    };
    let sources = modules::sources(db, &main, path, dir)?;
    let names: HashSet<String> = std::iter::once(&main)
        .chain(sources.iter().map(|source| &source.loaded))
        .flat_map(modules::modules_imported_by)
        .collect();
    let imported: Vec<&str> = (prelude::LIBRARIES.iter().copied())
        .filter(|&library| names.contains(library))
        .collect();
    let prelude = prelude::load(db, file, &imported);
    let mut units = vec![Unit::new(&main, path, Module::Program(name))];
    units.extend((sources.iter()).map(|source| {
        let module = Module::Program(&source.name);
        Unit::new(&source.loaded, &source.path, module)
    }));
    for (i, unit) in units.iter().enumerate() {
        let mut names = unit.names.borrow_mut();
        names.module = ModuleId::new(i);
        (names.assigned).extend(global_names(unit.suite).into_iter().map(str::to_owned));
        names.rebound = rebound(unit.suite);
    }
    let unit = units.first().expect("the main file");
    let paths: Vec<String> = (prelude.iter())
        .map(|(name, _)| crate::prelude_path(&format!("{name}.py")))
        .collect();
    let prelude: Vec<Unit> = (prelude.iter().zip(&paths))
        .map(|((name, loaded), path)| Unit::new(loaded, path, Module::Prelude(name)))
        .collect();
    let extended = extended(&prelude);
    let mut vars = Vars::default();
    let tests = tests.map(|(docstrings, copies, verbose)| Tests {
        docstrings,
        copies,
        verbose,
        total: vars.add_unnamed(Rep::Int),
        failed: vars.add_unnamed(Rep::Int),
        errors: vars.add_unnamed(Rep::Int),
        outcome: vars.add_unnamed(Rep::Int),
    });
    let lowering = Lowering {
        context: Context::new(unit, Vec::new(), Vec::new(), None),
        units: &units,
        tests,
        options,
        prelude: &prelude,
        extended,
        intrinsics: prelude::intrinsics(db, file),
        sites: RefCell::new(Vec::new()),
        known_sites: RefCell::default(),
        vars: RefCell::new(vars),
        funcs: RefCell::new(Funcs::default()),
        imports: RefCell::new(Vec::new()),
        classes: RefCell::new(Classes::default()),
        arrays: RefCell::new(Arrays::default()),
        func_types: RefCell::new(FuncTypes::default()),
        values: RefCell::new(HashMap::new()),
        value_getters: RefCell::new(HashMap::new()),
        value_refreshers: RefCell::new(HashMap::new()),
        rest_copies: RefCell::new(HashMap::new()),
        func_adapters: RefCell::new(HashMap::new()),
        func_normalizers: RefCell::new(HashMap::new()),
        is_function: Cell::new(None),
        builtin_funcs: RefCell::new(Vec::new()),
        builtin_func_repr: Cell::new(None),
        func_type_name: Cell::new(None),
        str_adapters: RefCell::new(HashMap::new()),
        is_staticmethod: Cell::new(None),
        staticmethods: RefCell::new(Vec::new()),
        bound_methods: RefCell::new(HashMap::new()),
        binders: RefCell::new(HashMap::new()),
        constructors: RefCell::new(HashMap::new()),
        class_constructors: RefCell::new(HashMap::new()),
        names: RefCell::new(HashMap::new()),
        method_names: RefCell::new(HashMap::new()),
        inner_defs: RefCell::new(HashMap::new()),
        prelude_loads: RefCell::new(Vec::new()),
        lines: RefCell::new(HashMap::new()),
        lowered: RefCell::new(HashMap::new()),
        prelude_funcs: RefCell::new(HashMap::new()),
        prelude_sigs: RefCell::new(HashMap::new()),
        structurals: RefCell::default(),
        protocols: RefCell::default(),
        prelude_params: RefCell::new(HashMap::new()),
        exception_news: RefCell::new(HashMap::new()),
        copy_news: RefCell::new(HashMap::new()),
        arg_str: Cell::new(None),
        cached_exceptions: RefCell::default(),
        uniform_repr: Cell::new(false),
        chained: Cell::new(false),
        context_written: Cell::new(false),
        wasi: Cell::default(),
        hint_call: Cell::new(None),
        suggestions: RefCell::default(),
        module_hints: RefCell::default(),
        object_steps: RefCell::default(),
        identity: RefCell::new(Identity::Roots(Vec::new())),
        converts: Cell::new(false),
        object_str: Cell::new(false),
        any_args: Cell::new(false),
        uniform_hash: Cell::new(None),
        late: RefCell::new(Vec::new()),
        late_seen: Cell::new((0, 0, 0, 0, false)),
        reads_classes: Cell::new(false),
        program_iterators: Cell::new(false),
        sized_iterables: Cell::new(false),
    };
    lowering.declare_program()?;
    lowering.find_program_iterators();
    lowering.declare_loads();
    let mut raising = lowering.emitted_exceptions()?;
    let body = lowering.body(unit.suite)?;
    lowering.lower_modules()?;
    let tests = match &lowering.tests {
        Some(_) => Some(lowering.tests_driver()?),
        None => None,
    };
    let mut funcs: Vec<Func> = Vec::new();
    lowering.lower_queue(&mut funcs)?;
    // The `repr` of a uniform value may meet a `str` or an object of any
    // class, whose functions go to the end of the queue. The function of a
    // call through a value of a class waits for every call of a class,
    // and its code may convert another object. The code of the `__eq__` of
    // a copy may create the copy of another class of the prelude.
    let mut str_repr = None;
    // The classes up to here have the function of their `repr`, and of
    // their `str`.
    let mut with_repr = 0;
    let mut with_str = 0;
    let classes = || lowering.classes.borrow().list.len();
    let pending = |str_repr: &Option<_>, with_repr| {
        lowering.uniform_repr.get() && (str_repr.is_none() || with_repr < classes())
    };
    let pending_str = |with_str| lowering.object_str.get() && with_str < classes();
    loop {
        if pending(&str_repr, with_repr) {
            let classes = classes();
            str_repr = Some(lowering.uniform_reprs(with_repr..classes)?);
            with_repr = classes;
        }
        if pending_str(with_str) {
            let classes = classes();
            for i in with_str..classes {
                lowering.class_conversion(ClassId::new(i), false);
            }
            with_str = classes;
        }
        let resolved = lowering.resolve_slots()?;
        let eqs = lowering.declare_copy_eqs();
        let tuple_eqs = lowering.declare_tuple_eqs()?;
        let late = lowering.define_late()?;
        lowering.lower_queue(&mut funcs)?;
        // The code of the round may create the first `SystemExit`, and the
        // next round lowers `exit_code`.
        let exits = raising.exit.is_none() && {
            raising.exit = lowering.system_exit()?;
            raising.exit.is_some()
        };
        if !resolved
            && !exits
            && !eqs
            && !tuple_eqs
            && !late
            && !lowering.late_stale()
            && !pending(&str_repr, with_repr)
            && !pending_str(with_str)
        {
            break;
        }
    }
    debug_assert!(
        lowering.lowered.borrow().is_empty(),
        "a function without code"
    );
    // The code of a module of the prelude has no effect that the program
    // sees, so it runs before the program, after the modules whose globals
    // it reads.
    let mut body = body;
    let loads = lowering.ordered_prelude_loads();
    let site = lowering.hidden_site();
    let calls = (loads.into_iter())
        .map(|func| Stmt::Expr(build::generated_call(func, Vec::new(), Rep::None, site)));
    body.splice(0..0, calls);
    let str_repr = str_repr.flatten();
    let func_repr = lowering.builtin_func_repr.get();
    let generator = lowering.generator_class(&funcs);
    let int_member = lowering.classes.borrow().int_member;
    // The `hash` of a uniform value may meet a function. The one of a bound
    // method comes from the identity of its object, of any class.
    let func_identity =
        lowering.uniform_hash.get().is_some() && !lowering.func_types.borrow().list.is_empty();
    let is_bound = |func: &Func| matches!(func.kind, ValueKind::Bound | ValueKind::BuiltinMethod);
    if func_identity && funcs.iter().any(is_bound) {
        lowering.identity.borrow_mut().mark(None);
    }
    // The lowering of a later function may order an earlier one.
    for (func, ordered) in funcs.iter_mut().zip(&lowering.funcs.borrow().ordered) {
        func.ordered = *ordered;
    }
    Ok(Program {
        body,
        tests,
        vars: lowering.vars.into_inner().list,
        funcs,
        imports: lowering.imports.into_inner(),
        classes: lowering.classes.into_inner().into_ir(),
        arrays: {
            let arrays = lowering.arrays.into_inner();
            arrays
                .args
                .into_iter()
                .map(|arg| ArrayType { item: arg.rep })
                .collect()
        },
        func_types: lowering.func_types.into_inner().list,
        sites: lowering.sites.into_inner(),
        str_repr,
        func_repr,
        int_member,
        identity: lowering.identity.into_inner(),
        func_identity,
        raising: Raising {
            chained: lowering.chained.get(),
            context_written: lowering.context_written.get(),
            hint: lowering.hint_call.get(),
            ..raising
        },
        generator,
        wasi: lowering.wasi.get(),
    })
}

/// A file of the program, parsed, with its types.
struct Loaded<'db> {
    file: File,
    module: ParsedModuleRef,
    model: SemanticModel<'db>,
    source: SourceText,
    /// The module of the library of CPython that the file is.
    library: Option<&'static ::library::Module>,
}

impl<'db> Loaded<'db> {
    fn new(db: &'db dyn Db, file: File) -> Self {
        let program_file = db.program_file(file);
        Loaded {
            file,
            module: parsed_module(db, program_file.python_file(db)).load(db),
            model: SemanticModel::new(db, program_file),
            source: source_text(db, file),
            library: None,
        }
    }
}

/// The name of the main module of a program.
const MAIN: &str = "__main__";

/// The name that the runner of spython gives the main module in the `test`
/// command, which leaves it out of the last line of a traceback too.
const TESTED: &str = "__doctest__";

/// The module that a file is, with its name.
#[derive(Clone, Copy)]
enum Module<'a> {
    Program(&'a str),
    Prelude(&'a str),
}

/// What the lowering reads of one file of the program.
struct Unit<'a, 'db> {
    file: File,
    model: &'a SemanticModel<'db>,
    source: &'a str,
    /// The lines of `source`, for the frames of the sites.
    lines: FileLines<'a>,
    /// The path of the file in a traceback.
    path: &'a str,
    /// The module of the library of CPython that the file is.
    library: Option<&'static ::library::Module>,
    module: Module<'a>,
    /// The statements of the module.
    suite: &'a [ast::Stmt],
    /// The functions of a module of the prelude, by name.
    defs: HashMap<&'a str, &'a ast::StmtFunctionDef>,
    /// The classes of a module of the prelude, by name.
    classes: HashMap<&'a str, &'a ast::StmtClassDef>,
    /// The end of the first import of each name in the code of the module.
    imported: HashMap<&'a str, TextSize>,
    /// The end of the first statement that binds each name in the code of
    /// the module.
    bound: HashMap<&'a str, TextSize>,
    /// The names of the type parameters in the module.
    type_params: HashSet<&'a str>,
    /// The range that CPython gives to each attribute and method call that
    /// spans lines, by the range of the node.
    attr_ranges: HashMap<TextRange, TextRange>,
    /// What [`private::attribute_names`] gives for the module.
    private: HashMap<TextRange, String>,
    /// Whether the code of a module of the program annotates a name.
    annotates: bool,
    /// The names of the module, which a module of the prelude does not
    /// declare.
    names: RefCell<Namespace>,
}

impl<'a, 'db> Unit<'a, 'db> {
    fn new(loaded: &'a Loaded<'db>, path: &'a str, module: Module<'a>) -> Self {
        let suite = match module {
            Module::Prelude(_) => loaded.module.suite().as_slice(),
            Module::Program(_) => &[],
        };
        let defs = suite
            .iter()
            .filter_map(|stmt| match stmt {
                ast::Stmt::FunctionDef(def) => Some((def.name.as_str(), def)),
                _ => None,
            })
            .collect();
        let classes = suite
            .iter()
            .filter_map(|stmt| match stmt {
                ast::Stmt::ClassDef(def) => Some((def.name.as_str(), def)),
                _ => None,
            })
            .collect();
        let (imported, bound) = flow::first_bindings(loaded.module.suite());
        let lines = match loaded.library {
            Some(module) => FileLines::of_library(module),
            None => FileLines::new(loaded.source.as_str()),
        };
        let (attr_ranges, private) = match module {
            Module::Prelude(_) => (HashMap::new(), HashMap::new()),
            Module::Program(_) => (
                attr_ranges(loaded.module.suite(), &lines),
                private::attribute_names(loaded.module.suite()),
            ),
        };
        let annotates =
            matches!(module, Module::Program(_)) && has_annotation(loaded.module.suite());
        Unit {
            file: loaded.file,
            model: &loaded.model,
            source: loaded.source.as_str(),
            lines,
            path,
            library: loaded.library,
            module,
            suite: loaded.module.suite(),
            defs,
            classes,
            imported,
            bound,
            type_params: flow::type_param_names(loaded.module.suite()),
            attr_ranges,
            private,
            annotates,
            names: RefCell::default(),
        }
    }

    /// Returns `true` if `name` is the name of a type parameter of a `def`
    /// or of a `class` around it, `false` otherwise.
    fn names_type_param(&self, name: &ast::ExprName) -> bool {
        self.type_params.contains(name.id.as_str()) && flow::names_type_param(self.suite, name)
    }

    /// `result`, the lowering of code of the file. An error without a path
    /// takes the path of the file.
    fn name_file<T>(&self, result: Result<T, Error>) -> Result<T, Error> {
        result.map_err(|error| error.in_file(self.path))
    }

    /// `result`, the lowering of the node of the file at `range`, with an
    /// error that [`Lowering::mark_prelude_error`] marked at the node.
    fn at_range<T>(&self, range: TextRange, mut result: Result<T, Error>) -> Result<T, Error> {
        if let Err(Error::Unsupported(error)) = &mut result
            && error.in_prelude
        {
            error.in_prelude = false;
            error.range = range;
            self.path.clone_into(&mut error.path);
        }
        result
    }

    /// The name of the module of the prelude that the file is, and `None`
    /// for a file of the program.
    fn prelude(&self) -> Option<&'a str> {
        match self.module {
            Module::Prelude(name) => Some(name),
            Module::Program(_) => None,
        }
    }

    /// The name of the module.
    fn name(&self) -> &'a str {
        let (Module::Program(name) | Module::Prelude(name)) = self.module;
        name
    }

    /// The globals that CPython gives the module before its own, in order.
    fn first_globals(&self) -> Vec<&'static str> {
        if self.names.borrow().module == ModuleId::default() {
            return names::MODULE_GLOBALS.to_vec();
        }
        let annotations = self.annotates.then_some("__annotations__");
        let package = self.path.ends_with(modules::PACKAGE_FILE);
        (names::IMPORTED_GLOBALS.iter().copied())
            .filter(|name| package || *name != "__path__")
            .chain(annotations)
            .collect()
    }

    /// `name`, a name of the module, after the name of the module.
    fn qualified(&self, name: &str) -> String {
        format!("{}.{name}", self.name())
    }

    /// `name`, a class of the module, as the last line of a traceback
    /// writes it.
    fn traceback_name(&self, name: &str) -> String {
        match self.module {
            Module::Program(MAIN | TESTED) | Module::Prelude(_) => name.to_owned(),
            Module::Program(_) => self.qualified(name),
        }
    }
}

/// The getter of the value of a function of the module with defaults.
#[derive(Clone, Copy, PartialEq, Eq)]
struct ValueGetter {
    /// The function that gives the value.
    getter: FuncId,
    /// The global that holds the value.
    var: VarId,
    /// The code of the value.
    code: FuncId,
    /// The type of the value.
    ty: FuncTypeId,
}

/// The reps of a function with `yield`.
#[derive(Clone, Copy)]
struct Yields {
    item: Rep,
    /// The rep of the value of a `return`.
    result: Rep,
}

/// The value that the lowering gives for a node in place of its lowering.
enum Substitute {
    /// A value for one read of the node, such as an argument that ran
    /// before the lowering of its call.
    Once(Expr),
    /// A local for every read of the node. It is the item that a read of the
    /// target of a `for` over `*args` reads, while the lowering gives the
    /// body once for each item, or the value of a `yield from`. A loop in
    /// the body may lower its own body more than once, so the local stays.
    Local(VarId, Rep),
}

/// What the lowering knows of the code around the place that it is at. The
/// lowering of other code, as a function of the prelude that an expression
/// calls, runs in a context of its own, as [`Lowering::entering`] says.
struct Context<'a, 'db> {
    /// The file of the code that the lowering is in.
    unit: Cell<&'a Unit<'a, 'db>>,
    /// The number of handlers of a `try` around the code of the module.
    module_handlers: Cell<usize>,
    /// The function whose body the lowering is in, and `None` in the code
    /// of the module.
    scope: RefCell<Option<Scope>>,
    /// The comprehensions around the code of the module.
    comprehension: RefCell<Comprehension>,
    /// The value that the lowering gives for each node, by its range, in
    /// place of the lowering of the node.
    substitutes: RefCell<Vec<(TextRange, Substitute)>>,
    /// The rep of each type variable of the copy of a generic function of
    /// the prelude whose signature or body the lowering is in.
    types: RefCell<Vec<(String, TypeArg)>>,
    /// The operator of each parameter of the type `Op` of the copy of a
    /// function of the prelude whose body the lowering is in.
    ops: RefCell<Vec<(String, Op)>>,
    /// Whether the code of the function of the prelude that the lowering
    /// is in has an instruction that may raise.
    raises: Cell<bool>,
    /// The range of the innermost call or subscript being lowered, which
    /// CPython marks when it converts an operand by `__index__` or
    /// `__float__`.
    converting: Cell<Option<TextRange>>,
    /// The file and the range of the value of the annotated assignment of
    /// the prelude that the lowering is in, when the value is a call, with
    /// the rep of its annotation. The checker gives no type to a call of
    /// `array_new`, which takes the type of its array from the annotation
    /// when the call is the value.
    annotation: Cell<Option<(File, TextRange, Rep)>>,
    /// The innermost expression of the program that the lowering is at,
    /// where an error of the prelude points.
    program_node: Cell<Option<(&'a Unit<'a, 'db>, TextRange)>>,
}

impl<'a, 'db> Context<'a, 'db> {
    /// The context at the start of code in the file `unit`, with the reps of
    /// the type variables `types` and the operators `ops`, that `program_node`
    /// asked for.
    fn new(
        unit: &'a Unit<'a, 'db>,
        types: Vec<(String, TypeArg)>,
        ops: Vec<(String, Op)>,
        program_node: Option<(&'a Unit<'a, 'db>, TextRange)>,
    ) -> Self {
        Self {
            unit: Cell::new(unit),
            module_handlers: Cell::new(0),
            scope: RefCell::new(None),
            comprehension: RefCell::default(),
            substitutes: RefCell::default(),
            types: RefCell::new(types),
            ops: RefCell::new(ops),
            raises: Cell::new(false),
            converting: Cell::new(None),
            annotation: Cell::new(None),
            program_node: Cell::new(program_node),
        }
    }

    /// Exchanges each field with the one of `other`. The pattern has every
    /// field, so a new one does not compile until it is here.
    fn swap(&self, other: &Self) {
        let Self {
            unit,
            module_handlers,
            scope,
            comprehension,
            substitutes,
            types,
            ops,
            raises,
            converting,
            annotation,
            program_node,
        } = self;
        unit.swap(&other.unit);
        module_handlers.swap(&other.module_handlers);
        scope.swap(&other.scope);
        comprehension.swap(&other.comprehension);
        substitutes.swap(&other.substitutes);
        types.swap(&other.types);
        ops.swap(&other.ops);
        raises.swap(&other.raises);
        converting.swap(&other.converting);
        annotation.swap(&other.annotation);
        program_node.swap(&other.program_node);
    }
}

struct Lowering<'a, 'db> {
    context: Context<'a, 'db>,
    /// The modules of the program by their [`ModuleId`], the main one first.
    units: &'a [Unit<'a, 'db>],
    /// The doctests of a program that tests its file.
    tests: Option<Tests<'a>>,
    options: Options,
    /// The modules of the prelude.
    prelude: &'a [Unit<'a, 'db>],
    /// The generic classes of the prelude that another class of the
    /// prelude extends, by file and name.
    extended: HashSet<(File, String)>,
    /// The stub of the functions of the prelude that are instructions of
    /// the module.
    intrinsics: Option<File>,
    sites: RefCell<Vec<SiteFrame>>,
    /// The site that [`Lowering::site`] gives each range of the code of a
    /// function, by the file and the function, and the range.
    known_sites: RefCell<HashMap<SiteKey, Site>>,
    /// The variables of the module.
    vars: RefCell<Vars>,
    funcs: RefCell<Funcs<'a, 'db>>,
    /// The names that the imports bind.
    imports: RefCell<Vec<Import>>,
    classes: RefCell<Classes<'a, 'db>>,
    arrays: RefCell<Arrays>,
    func_types: RefCell<FuncTypes>,
    /// The function that gives the value of each function of the module
    /// whose name the program reads as a value.
    values: RefCell<HashMap<FuncId, FuncId>>,
    /// The getter of the value of each function of the module with
    /// defaults, which holds them.
    value_getters: RefCell<HashMap<FuncId, ValueGetter>>,
    /// The function that each `def` of a function of the module with
    /// defaults calls, as [`Self::value_refresher`] makes it.
    value_refreshers: RefCell<HashMap<FuncId, FuncId>>,
    /// The copy of a function with `*args` for the reps of the items of
    /// `*args` in a call, by the file and the range of the `def`.
    rest_copies: RefCell<HashMap<RestKey, FuncId>>,
    /// The code of a value of the second type of function that calls a
    /// value of the first, for each pair that [`Self::adapt_func`] made.
    func_adapters: RefCell<HashMap<(FuncTypeId, FuncTypeId), FuncId>>,
    /// The function that [`Self::func_normalizer`] makes for each type
    /// of function.
    func_normalizers: RefCell<HashMap<FuncTypeId, FuncId>>,
    /// The function of [`Lowering::is_function`].
    is_function: Cell<Option<FuncId>>,
    /// Each function of the builtins that the program reads as a value,
    /// with the function that the value calls.
    builtin_funcs: RefCell<Vec<(BuiltinFunc, FuncId)>>,
    /// As [`Program::func_repr`].
    builtin_func_repr: Cell<Option<FuncId>>,
    /// The function of [`Lowering::func_type_name`].
    func_type_name: Cell<Option<FuncId>>,
    /// The code of `str` as a value of each type of function that
    /// [`Lowering::str_as_func`] made.
    str_adapters: RefCell<HashMap<FuncTypeId, FuncId>>,
    /// The function of [`Lowering::is_staticmethod`].
    is_staticmethod: Cell<Option<FuncId>>,
    /// The function of each `staticmethod` that the body of its class reads
    /// as a value.
    staticmethods: RefCell<Vec<FuncId>>,
    /// The code of a bound method that calls each slot of a method, for
    /// each slot that [`Self::bound_method`] took.
    bound_methods: RefCell<HashMap<FuncId, FuncId>>,
    /// The binder of each function that a call with `*xs` or `**d` calls,
    /// as [`Self::binder`] makes it, by whether it takes the object apart.
    binders: RefCell<HashMap<(FuncId, bool), FuncId>>,
    /// The constructor of each class, as [`Self::constructor`] makes it.
    constructors: RefCell<HashMap<ClassId, FuncId>>,
    /// The function of each class that calls the constructor of the class
    /// that a class value holds, as [`Self::class_constructor`] makes it.
    class_constructors: RefCell<HashMap<ClassId, FuncId>>,
    /// The function that gives the name of each method in the error of an
    /// argument by name that a call gives twice, as [`Self::name_of`]
    /// makes it.
    names: RefCell<HashMap<FuncId, FuncId>>,
    /// The number of each name of a method that a bound method holds.
    method_names: RefCell<HashMap<String, i32>>,
    /// Each `def` inside a function, with its type of function.
    inner_defs: RefCell<HashMap<DefId, (&'a ast::StmtFunctionDef, FuncTypeId)>>,
    /// The function that runs the assignments of each module of the
    /// prelude whose globals the program reads, with the place of the
    /// module in the prelude. [`Self::ordered_prelude_loads`] gives the
    /// order that they run.
    prelude_loads: RefCell<Vec<(usize, FuncId)>>,
    /// The line of the frame of each line of each function, and of the
    /// module, by the path and the name of the frame, and the number of the
    /// line.
    lines: RefCell<HashMap<(String, usize), u32>>,
    /// The functions of the prelude, which the lowering lowers at their
    /// first call, by the index of their id.
    lowered: RefCell<HashMap<usize, Func>>,
    /// Each function of the prelude that a call reached, by its file, its
    /// name and the rep of each of its type variables, so a later call
    /// skips its signature. A generic function has a copy for each rep of
    /// its type variables.
    prelude_funcs: RefCell<HashMap<PreludeKey<'a>, FuncId>>,
    /// The signature of each function of the prelude that
    /// [`Self::prelude_sig`] gave, by its file and its name.
    prelude_sigs: RefCell<HashMap<(File, &'a str), Sig<'a, 'db>>>,
    /// The declared type of each parameter of each function of the prelude
    /// that a call reached, with the names of its type variables, by its
    /// file and its name.
    prelude_params: RefCell<HashMap<(File, &'a str), Rc<PreludeParams>>>,
    /// The functions that call a method on a value of a structural type.
    structurals: RefCell<Vec<structural::Structural>>,
    /// The protocols of the program, in the order of their statements.
    protocols: RefCell<Vec<protocol::Protocol<'a, 'db>>>,
    /// The function that creates an exception of each class of
    /// `exceptions.py` that the program raises, by the class.
    exception_news: RefCell<HashMap<ClassId, FuncId>>,
    /// The function that creates an object of each class whose nearest
    /// `__init__` is one of `exceptions.py` other than the one of
    /// `Raisable`, from the tuple of its arguments.
    copy_news: RefCell<HashMap<ClassId, FuncId>>,
    /// The function that every call of `arg_str` of the intrinsics calls,
    /// after the first call.
    arg_str: Cell<Option<FuncId>>,
    /// The classes of `exceptions.py` that [`Self::cached_exception`] has
    /// found, by name.
    cached_exceptions: RefCell<HashMap<&'static str, ClassId>>,
    /// Whether the program gives the `repr` of a uniform value.
    uniform_repr: Cell<bool>,
    /// Whether the program sets the cause of an exception, which
    /// [`Raising::chained`] tells the emitter.
    chained: Cell<bool>,
    /// Whether the program writes the context of an exception, which
    /// [`Raising::context_written`] tells the emitter.
    context_written: Cell<bool>,
    /// What [`Program::wasi`] tells the emitter. The lowering of an
    /// intrinsic sets it, so it has only the calls that the module makes.
    wasi: Cell<Wasi>,
    /// What [`Raising::hint`] tells the emitter.
    hint_call: Cell<Option<(FuncTypeId, FuncId)>>,
    /// The function of each hint that captures nothing.
    suggestions: RefCell<HashMap<(Suggestion, Vec<Capture>), FuncId>>,
    /// What [`Lowering::module_hint`] gave so far.
    module_hints: RefCell<HashMap<name_error::Missing, Option<name_error::Hint>>>,
    /// The search of the name that the `AttributeError` of an attribute that
    /// an object lacks suggests, by the class and the name of the attribute.
    object_steps: RefCell<HashMap<(ClassId, String), Rc<name_error::Searches>>>,
    /// The objects whose identity the program asks for.
    identity: RefCell<Identity>,
    /// Whether a class of the program has `__index__` or `__float__`.
    /// Without one, no operand of a call or a subscript converts.
    converts: Cell<bool>,
    /// Whether the program writes or gives the `str` of a value of
    /// `object`, which may be an object of a copy that the lowering makes
    /// later.
    object_str: Cell<bool>,
    /// Whether the program creates an exception with an argument that is
    /// not a `str` or with more than one argument, or assigns to `args` of
    /// an exception, whose `str` then needs the `str` of any value.
    any_args: Cell<bool>,
    /// The function that gives the `hash` of a uniform value, once a table
    /// needs it.
    uniform_hash: Cell<Option<FuncId>>,
    /// The functions whose code tests a value against each class of the
    /// program.
    late: RefCell<Vec<late::Late<'a, 'db>>>,
    /// What [`Lowering::define_late`] saw when it last ran.
    late_seen: Cell<(usize, usize, usize, usize, bool)>,
    /// Whether the lowering read the list of all the classes, which
    /// [`Lowering::reading_classes`] tells.
    reads_classes: Cell<bool>,
    /// `true` when a class of the program has a `__next__`.
    program_iterators: Cell<bool>,
    /// `true` when a class of the program has `__iter__` and `__len__`,
    /// whose objects a builtin asks for their length.
    sized_iterables: Cell<bool>,
}

/// A function of the prelude, by its file, its name, the rep of each of
/// its type variables and the operator of each parameter of the type `Op`.
type PreludeKey<'a> = (File, &'a str, Vec<TypeArg>, Vec<Op>);

/// What a copy of a function of the prelude stands for, the rep of each of
/// its type variables and the operator of each parameter of the type `Op`,
/// by their names.
type CopyArgs = (Vec<(String, TypeArg)>, Vec<(String, Op)>);

/// The declared type of each parameter of a function of the prelude, and
/// the names of its type variables.
type PreludeParams = (Vec<Shape>, Vec<String>);

/// What a type variable of a copy of a generic function of the prelude
/// stands for. A uniform value of the variable may be an object of any
/// class.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct TypeArg {
    pub(super) rep: Rep,
}

/// The types of the arrays of the program.
#[derive(Default)]
struct Arrays {
    /// The type of an array of each type of item.
    ids: HashMap<TypeArg, ArrayId>,
    /// The type of the items of each type of array, by its id.
    args: Vec<TypeArg>,
}

/// The types of the functions that the program holds as values.
#[derive(Default)]
struct FuncTypes {
    ids: HashMap<FuncType, FuncTypeId>,
    list: Vec<FuncType>,
}

/// The file and the range of the `def` of a function with `*args`, with the
/// reps of the items of a copy of it.
type RestKey = (File, TextRange, Vec<Rep>);

impl<'a, 'db> Lowering<'a, 'db> {
    fn model(&self) -> &'a SemanticModel<'db> {
        self.context.unit.get().model
    }

    /// The names of the module that the lowering is in.
    fn namespace(&self) -> &'a RefCell<Namespace> {
        &self.context.unit.get().names
    }

    fn source(&self) -> &'a str {
        self.context.unit.get().source
    }

    /// Runs `f`, which lowers other code than the one that the lowering is
    /// at, in `context`, and returns its result with the context at its end.
    fn entering<T>(
        &self,
        context: Context<'a, 'db>,
        f: impl FnOnce() -> T,
    ) -> (T, Context<'a, 'db>) {
        self.context.swap(&context);
        let value = f();
        self.context.swap(&context);
        (value, context)
    }

    /// The context of code in the file `unit`, with the reps of the type
    /// variables `types` and the operators `ops`, that the expression of the
    /// program that the lowering is at asked for.
    fn context_in(
        &self,
        unit: &'a Unit<'a, 'db>,
        types: Vec<(String, TypeArg)>,
        ops: Vec<(String, Op)>,
    ) -> Context<'a, 'db> {
        Context::new(unit, types, ops, self.context.program_node.get())
    }

    /// Runs `f` in the file `unit`, a module of the program.
    fn in_unit<T>(
        &self,
        unit: &'a Unit<'a, 'db>,
        f: impl FnOnce() -> Result<T, Error>,
    ) -> Result<T, Error> {
        unit.name_file(self.in_context(unit, Vec::new(), Vec::new(), f))
    }

    /// Runs `f` in the context of [`Self::context_in`].
    fn in_context<T>(
        &self,
        unit: &'a Unit<'a, 'db>,
        types: Vec<(String, TypeArg)>,
        ops: Vec<(String, Op)>,
        f: impl FnOnce() -> T,
    ) -> T {
        self.entering(self.context_in(unit, types, ops), f).0
    }

    /// A new variable of `rep` that no name of the program reads, local to
    /// the function that the lowering is in, or global in the module.
    fn hidden_var(&self, rep: Rep) -> Place {
        match self.context.scope.borrow_mut().as_mut() {
            Some(scope) => Place::Local(scope.vars.add_unnamed(rep)),
            None => Place::Global(self.vars.borrow_mut().add_unnamed(rep)),
        }
    }

    /// A new hidden variable that holds `value`, by an assignment at the end
    /// of `stmts`, with its rep.
    fn hold(&self, stmts: &mut Vec<Stmt>, value: Expr) -> (Place, Rep) {
        let rep = value.rep();
        let var = self.hidden_var(rep);
        stmts.push(Stmt::Assign {
            targets: vec![var],
            value,
        });
        (var, rep)
    }

    /// `value`, which runs at the end of `stmts`, in a hidden variable, and
    /// `None` for the value `None`.
    pub(super) fn hold_value(&self, stmts: &mut Vec<Stmt>, value: Expr) -> Held {
        if value.rep() == Rep::None {
            stmts.push(Stmt::Expr(value));
            return None;
        }
        Some(self.hold(stmts, value))
    }

    /// The value that `arm` gives for `values`, each with the reps of the
    /// types it may have, where `arm` takes each value narrowed to one of
    /// its reps. The values run in order first. A value of several reps
    /// gets a test of each one but the last, and the last takes the value
    /// without a test, since the checker proves that the value has one of
    /// them. The operation is at `site`.
    fn by_reps<const N: usize>(
        &self,
        site: Site,
        values: [(Expr, Vec<Rep>); N],
        arm: &dyn Fn([Expr; N]) -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        self.by_constraints(site, values, None, arm)
    }

    /// [`Self::by_reps`], where `constraints` has the reps of each
    /// constraint of the type variable of every value, when the values are
    /// of one with constraints. The values have the type of the same
    /// constraint, so only the reps of one constraint get an arm together.
    fn by_constraints<const N: usize>(
        &self,
        site: Site,
        values: [(Expr, Vec<Rep>); N],
        constraints: Constraints<'_>,
        arm: &dyn Fn([Expr; N]) -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        let mut stmts = Vec::new();
        let held: Vec<_> = (values.into_iter())
            .map(|(value, mut reps)| {
                // A test of an `int` finds a `bool` too, so the `bool` comes
                // first. A test of a tuple finds a `NamedTuple` too, so the
                // tuple comes last.
                reps.sort_by_key(|rep| match rep {
                    Rep::Bool => 0,
                    rep if self.tuple_copy(*rep).is_some() => 2,
                    _ => 1,
                });
                (self.hold_value(&mut stmts, value), reps)
            })
            .collect();
        let value = self.split_reps(site, &held, (Vec::new(), constraints), &|values| {
            let Ok(values) = values.try_into() else {
                unreachable!("an arm takes a value of each value");
            };
            arm(values)
        })?;
        Ok(Expr::Block {
            stmts,
            value: Box::new(value),
        })
    }

    /// [`Self::by_reps`] where each arm gives a value of the type of
    /// `node`, in the rep of that type.
    fn by_reps_as<const N: usize>(
        &self,
        node: &(impl HasType + Ranged),
        values: [(Expr, Vec<Rep>); N],
        arm: &dyn Fn([Expr; N]) -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        self.by_constraints_as(node, values, None, arm)
    }

    /// [`Self::by_constraints`] where each arm gives a value of the type of
    /// `node`, in the rep of that type.
    fn by_constraints_as<const N: usize>(
        &self,
        node: &(impl HasType + Ranged),
        values: [(Expr, Vec<Rep>); N],
        constraints: Constraints<'_>,
        arm: &dyn Fn([Expr; N]) -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        let ret = self.result_rep(node)?;
        self.by_constraints(self.site(node.range()), values, constraints, &|values| {
            let value = arm(values)?;
            // The item of a tuple is a uniform value.
            if value.rep() == Rep::Uniform && ret != Rep::Uniform {
                let text = "the value has another type than its annotation".to_owned();
                return self.expect_type((node, node.range()), value, text, false);
            }
            self.coerce(value, ret)
                .ok_or_else(|| unsupported(node, "results of two types"))
        })
    }

    /// [`Self::by_reps`] for the two operands of a comparison, each beside
    /// its node, where two operands of one type variable with constraints
    /// get an arm for each pair that [`Self::constraint_reps`] gives.
    fn by_pair(
        &self,
        site: Site,
        [(left, left_node), (right, right_node)]: [((Expr, Vec<Rep>), &ast::Expr); 2],
        arm: &dyn Fn([Expr; 2]) -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        let constraints = self.constraint_reps(left_node, right_node);
        self.by_constraints(site, [left, right], constraints.as_deref(), arm)
    }

    /// The value that `arm` gives for `operands`, each lowered beside its
    /// node, where `node` is the operation. An operand that
    /// [`Self::union_reps`] takes apart gives an arm for each of its types,
    /// as [`Self::by_reps_as`] says, and two operands of one type variable
    /// with constraints an arm for each pair that
    /// [`Self::constraint_reps`] gives.
    fn split_operands<const N: usize>(
        &self,
        node: &(impl HasType + Ranged),
        operands: [(Expr, &ast::Expr); N],
        arm: &dyn Fn([Expr; N]) -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        let mut reps = Vec::with_capacity(N);
        for (value, operand) in &operands {
            reps.push(self.union_reps(value, operand));
        }
        let nodes = operands.each_ref().map(|(_, operand)| *operand);
        let values = operands.map(|(value, _)| value);
        if reps.iter().all(Option::is_none) {
            return arm(values);
        }
        let constraints = match nodes.as_slice() {
            [left, right] => self.constraint_reps(left, right),
            _ => None,
        };
        let mut reps = reps.into_iter();
        let values = values.map(|value| {
            let reps = reps.next().flatten().unwrap_or_else(|| vec![value.rep()]);
            (value, reps)
        });
        self.by_constraints_as(node, values, constraints.as_deref(), arm)
    }

    /// The reps of each constraint of the type variable of both `left` and
    /// `right`, and `None` when the two are not of one with constraints.
    fn constraint_reps(&self, left: &ast::Expr, right: &ast::Expr) -> Option<Vec<Vec<Rep>>> {
        let constraints = shared_constraints(self.model(), left, right)?.into_iter();
        constraints
            .map(|shape| {
                let types = self.members(shape.clone());
                self.member_reps(types.unwrap_or_else(|| vec![shape]))
            })
            .collect()
    }

    /// The value that `split` gives for `value` and for the values of
    /// `after`, nodes that run in order after `value`. A split by type
    /// lowers the code of each node in each arm, so a node that is not
    /// plain, as [`is_plain`] says, runs once, before the split, and `split`
    /// gets it in a hidden variable, for [`Self::substituting`]. A name
    /// before such a node goes with it, as the node may change its variable.
    fn hold_after(
        &self,
        value: Expr,
        after: &[&ast::Expr],
        split: impl FnOnce(Expr, &[HeldNode]) -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        let Some(last) = after.iter().rposition(|node| !is_plain(node)) else {
            return split(value, &[]);
        };
        let reads = |node: &ast::Expr| match node {
            ast::Expr::Name(name) => self.is_variable(name.id.as_str()),
            _ => false,
        };
        let after = (after.iter().take(last + 1)).filter(|node| !is_plain(node) || reads(node));
        let mut stmts = Vec::new();
        let value = read_held(self.hold_value(&mut stmts, value));
        let held = self.hold_nodes(&mut stmts, after.copied())?;
        let value = split(value, &held)?;
        Ok(Expr::Block {
            stmts,
            value: Box::new(value),
        })
    }

    /// The value of each of `nodes`, which run in order in `stmts`, in a
    /// hidden variable.
    fn hold_nodes<'n>(
        &self,
        stmts: &mut Vec<Stmt>,
        nodes: impl IntoIterator<Item = &'n ast::Expr>,
    ) -> Result<Vec<HeldNode>, Error> {
        (nodes.into_iter())
            .map(|node| {
                let value = self.expr(node)?;
                Ok((node.range(), self.hold_value(stmts, value)))
            })
            .collect()
    }

    /// The value that `lower` gives for `node`, where the lowering of each
    /// node of `held` reads its hidden variable. A lowering that does not
    /// read a node would run its code a second time, so it is unsupported.
    fn substituting(
        &self,
        node: &impl Ranged,
        held: &[HeldNode],
        lower: impl FnOnce() -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        let reads = (held.iter()).map(|(range, held)| (*range, Substitute::Once(read_held(*held))));
        self.context.substitutes.borrow_mut().extend(reads);
        let value = lower();
        let mut substitutes = self.context.substitutes.borrow_mut();
        let count = substitutes.len();
        substitutes.retain(|(range, _)| held.iter().all(|(held, _)| held != range));
        let unread = substitutes.len() != count;
        drop(substitutes);
        let value = value?;
        if unread {
            return Err(unsupported(node, "this code on a value of a union"));
        }
        Ok(value)
    }

    /// The value that [`Self::substitutes`] has for `node`, and `None` for
    /// a node without one. A value for one read leaves the list.
    fn substitute(&self, node: &impl Ranged) -> Option<Expr> {
        let mut substitutes = self.context.substitutes.borrow_mut();
        let i = (substitutes.iter()).position(|(range, _)| *range == node.range())?;
        if let Some((_, Substitute::Local(var, rep))) = substitutes.get(i) {
            return Some(read((Place::Local(*var), *rep)));
        }
        let (_, Substitute::Once(value)) = substitutes.swap_remove(i) else {
            unreachable!("a local stays");
        };
        Some(value)
    }

    /// The code of [`Self::by_constraints`] for the values of `held` after
    /// the ones of `done`, each with the rep that its arm narrows it to.
    fn split_reps(
        &self,
        site: Site,
        held: &[(Held, Vec<Rep>)],
        (done, constraints): (Vec<(Held, Rep)>, Constraints<'_>),
        arm: &dyn Fn(Vec<Expr>) -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        let Some(((value, reps), rest)) = held.split_first() else {
            // A method of an operand gets the other operand, so the program
            // may see the tuple.
            let seen = (done.iter()).any(|(_, rep)| match rep.class() {
                Some(class) => self.copy_file(class).is_none() && !self.is_tuple(class),
                None => *rep == Rep::Uniform,
            });
            let values = (done.into_iter())
                .map(|(value, rep)| match value {
                    Some((_, held)) if held != rep && self.tuple_copy(rep).is_some() => {
                        let value = self.uniform(read_held(value));
                        self.narrow_seen(value, rep, site, seen)
                    }
                    Some((_, held)) if held != rep => Expr::Narrow {
                        value: Box::new(read_held(value)),
                        rep,
                    },
                    _ => read_held(value),
                })
                .collect();
            return arm(values);
        };
        let narrowed = |rep| {
            let mut done = done.clone();
            done.push((*value, rep));
            let Some(constraints) = constraints else {
                return self.split_reps(site, rest, (done, None), arm);
            };
            // An object of a class passes the test of the class when its
            // constraint is a base of the class too, and a `NamedTuple` is
            // a value of a constraint of a tuple.
            let is_tuple = rep.class().is_some_and(|class| self.is_tuple(class));
            let takes =
                |of: Rep| self.holds(of, rep) || (is_tuple && self.tuple_copy(of).is_some());
            let left: Vec<_> = (constraints.iter())
                .filter(|reps| reps.iter().any(|of| takes(*of)))
                .cloned()
                .collect();
            let rest: Vec<_> = (rest.iter())
                .map(|(value, reps)| {
                    let of_one = |rep: &&Rep| left.iter().any(|reps| reps.contains(rep));
                    (*value, reps.iter().filter(of_one).copied().collect())
                })
                .collect();
            self.split_reps(site, &rest, (done, Some(&left)), arm)
        };
        let (last, others) = reps.split_last().expect("a value has a rep");
        let mut result = narrowed(*last)?;
        for rep in others.iter().rev() {
            result = Expr::IfElse {
                cond: Box::new(self.rep_test(*value, *rep)),
                then: Box::new(narrowed(*rep)?),
                else_: Box::new(result),
            };
        }
        Ok(result)
    }

    /// The test of whether `value` is a value of `rep`. The one of a copy
    /// of `Tuple` finds each tuple, whose class may be another.
    fn rep_test(&self, value: Held, rep: Rep) -> Expr {
        match self.tuple_copy(rep) {
            Some(_) => self.tuple_test(self.uniform(read_held(value))),
            None => Expr::IsInstance {
                value: Box::new(read_held(value)),
                rep: Some(rep),
                check: None,
            },
        }
    }

    /// [`Self::rep_of`], with the rep [`Rep::None`] for the value `None`.
    fn value_rep(&self, shape: Option<Shape>) -> Option<Rep> {
        match shape {
            Some(Shape::None) => Some(Rep::None),
            shape => self.rep_of(shape),
        }
    }

    /// The rep of an object of the class `name` of the prelude `module`,
    /// for the type arguments `args`. CPython raises `TypeError` for a key
    /// or an item without a `hash` when it runs, and the compiler refuses
    /// the type of such a `dict`, `set` or `frozenset`.
    fn prelude_object(&self, module: &str, name: &str, args: Vec<Shape>) -> Option<Rep> {
        let hashed = matches!(name, "Dict" | "Set" | "FrozenSet");
        if hashed && !args.first().is_some_and(|key| self.hashable(key)) {
            return None;
        }
        let unit = self.prelude_unit(module)?;
        self.prelude_class(unit, name, args).map(Rep::Object)
    }

    /// The rep of the values of `shape`, and `None` when the compiler has no
    /// rep for them.
    fn rep_of(&self, shape: Option<Shape>) -> Option<Rep> {
        match shape? {
            // In the program, an `int` may be a `bool` and a `float` may be
            // an `int`, so the value keeps its class in a uniform value.
            Shape::Int | Shape::IntLit(_) | Shape::Float if !self.in_prelude() => {
                Some(Rep::Uniform)
            }
            Shape::Int | Shape::IntLit(_) => Some(Rep::Int),
            Shape::Float => Some(Rep::Float),
            Shape::Bool | Shape::BoolLit(_) => Some(Rep::Bool),
            Shape::Str | Shape::StrLit(_) => Some(Rep::Str),
            // A builder of the prelude is a `str` that its code still
            // writes.
            Shape::Instance(class, _)
                if Some(class.file) == self.intrinsics && class.name == "StrBuilder" =>
            {
                Some(Rep::Str)
            }
            Shape::Instance(class, _)
                if Some(class.file) == self.intrinsics && class.name == "I64" =>
            {
                Some(Rep::I64)
            }
            Shape::Instance(class, _)
                if Some(class.file) == self.intrinsics && class.name == "I32" =>
            {
                Some(Rep::I32)
            }
            // The copy of the function knows the operator, and the argument
            // is its code.
            shape if self.is_op(&shape) => Some(Rep::Int),
            // The checker gives an unknown type to the items of `x` after
            // `isinstance(x, list)`. Such an item may be any object.
            Shape::Any => Some(Rep::Uniform),
            Shape::Instance(class, args)
                if Some(class.file) == self.intrinsics && class.name == "Array" =>
            {
                let [item] = <[Shape; 1]>::try_from(args).ok()?;
                Some(Rep::Array(self.array_of(self.type_arg(item)?)))
            }
            Shape::Instance(ref class, ref args)
                if let Some((module, name, args)) = self.builtin_iterator(class, args) =>
            {
                self.prelude_object(module, name, args.to_vec())
            }
            Shape::Instance(class, _) if self.is_structural(&class) || self.is_protocol(&class) => {
                Some(Rep::Uniform)
            }
            // An `Enum` of the prelude is an `Enum` of the program.
            Shape::Instance(class, args)
                if !self.classes.borrow().ids.contains_key(&class)
                    && let Some(unit) =
                        self.prelude.iter().find(|unit| unit.file == class.file) =>
            {
                self.prelude_class(unit, &class.name, args).map(Rep::Object)
            }
            Shape::Dict(key, value) => self.prelude_object("dict", "Dict", vec![*key, *value]),
            Shape::Set(item) => self.prelude_object("set", "Set", vec![*item]),
            Shape::Instance(class, _) if let Some(copy) = self.exception_copy(&class) => {
                Some(Rep::Object(copy))
            }
            Shape::Instance(class, _) if self.is_object(&class) => Some(Rep::Uniform),
            // An `int` of the prelude is a `Rep::Int`, which holds the value
            // of a member of an `IntEnum` and not the member.
            shape if self.in_prelude() && self.int_enum_of(&shape).is_some() => Some(Rep::Uniform),
            // A member of an `IntEnum` is an `int` of the program, and a
            // member of a `StrEnum` is a `str`.
            shape if self.primitive_enum_of(&shape).is_some() => {
                self.rep_of(Some(self.primitive_shape(shape)))
            }
            Shape::Class(class)
                if (self.classes.borrow().ids.get(&class)).is_some_and(|id| self.is_enum(*id)) =>
            {
                Some(Rep::Object(self.enum_type()))
            }
            Shape::Class(class) | Shape::SubclassOf(class)
                if (self.classes.borrow().ids.get(&class).copied())
                    .is_some_and(|id| self.has_object(id))
                    || self.is_builtin_class(&class) =>
            {
                Some(Rep::Object(self.type_class()))
            }
            Shape::Class(class) if self.is_typed_dict_class(&class) => {
                Some(Rep::Object(self.type_class()))
            }
            // `type[object]` is an instance of `type`.
            Shape::Instance(class, _)
                if class.known == Some(KnownClass::Type) && self.is_builtin_class(&class) =>
            {
                Some(Rep::Object(self.type_class()))
            }
            Shape::Instance(class, _) | Shape::EnumMember(class, _) => self
                .classes
                .borrow()
                .ids
                .get(&class)
                .copied()
                .map(Rep::Object),
            Shape::Tuple(items) => {
                let items = items
                    .into_iter()
                    .map(|item| self.value_rep(Some(item)))
                    .collect::<Option<Vec<_>>>()?;
                Some(Rep::Object(match items.len() > tuple::MAX_FIELDS {
                    true => self.uniform_copy(),
                    false => self.tuple_class(items),
                }))
            }
            Shape::TupleOf(item) => {
                let unit = self.prelude_unit("tuple")?;
                self.prelude_class(unit, "Tuple", vec![*item])
                    .map(Rep::Object)
            }
            Shape::List(item) => {
                let unit = self.prelude_unit("list")?;
                self.prelude_class(unit, "List", vec![*item])
                    .map(Rep::Object)
            }
            Shape::Callable(params, ret, defaults) if params.len() < MAX_PARAMS => {
                let params = params
                    .into_iter()
                    .map(|param| self.rep_of(Some(param)))
                    .collect::<Option<Vec<_>>>()?;
                let ret = self.value_rep(Some(*ret))?;
                Some(Rep::Func(self.func_type_with(params, ret, defaults)))
            }
            Shape::Function(def) if let Some((_, ty)) = self.inner_defs.borrow().get(&def) => {
                Some(Rep::Func(*ty))
            }
            shape if let Some(builtin) = self.builtin_func_in(&shape) => {
                Some(Rep::Func(self.builtin_func_type(builtin)))
            }
            Shape::Function(def) => {
                let func = *self.funcs.borrow().ids.get(&def)?;
                if self.funcs.borrow().get(func).gathers() {
                    return None;
                }
                Some(Rep::Func(self.value_type(func)))
            }
            Shape::BoundMethod(receiver, def)
                if let Some(Rep::Object(class)) = self.rep_of(Some((*receiver).clone()))
                    && self.copy_file(class).is_some() =>
            {
                self.bound_builtin(class, &def).map(Rep::Func)
            }
            Shape::BoundMethod(receiver, def)
                if let Some(ty) = self.protocol_method_type(&receiver, &def) =>
            {
                Some(Rep::Func(ty))
            }
            // The function of a method has `self` first. A decorated
            // method, as a `classmethod`, has no bound method as a value.
            Shape::BoundMethod(_, def) => {
                let func = *self.funcs.borrow().ids.get(&def)?;
                let decorated = (self.funcs.borrow().get(func).def)
                    .is_none_or(|def| !def.decorator_list.is_empty());
                if decorated {
                    return None;
                }
                self.bound_type(func).map(Rep::Func)
            }
            Shape::TypeVar(var) => self
                .context
                .types
                .borrow()
                .iter()
                .find(|(name, _)| *name == var.name)
                .map(|(_, arg)| arg.rep),
            Shape::Union(shapes) => {
                let reps = shapes
                    .into_iter()
                    .map(|shape| self.value_rep(Some(shape)))
                    .collect::<Option<Vec<_>>>()?;
                self.join_all(reps)
            }
            _ => None,
        }
    }

    /// The type of a function with parameters of `params` and a result of
    /// `ret`, which the first call for it creates.
    fn func_type(&self, params: Vec<Rep>, ret: Rep) -> FuncTypeId {
        self.func_type_with(params, ret, 0)
    }

    /// [`Self::func_type`] where the last `defaults` parameters have a
    /// default. The type with one default less comes first, since the
    /// struct of a value of the type is a subtype of its struct.
    fn func_type_with(&self, params: Vec<Rep>, ret: Rep, defaults: usize) -> FuncTypeId {
        let ty = FuncType {
            params,
            ret,
            defaults,
        };
        if let Some(id) = self.func_types.borrow().ids.get(&ty) {
            return *id;
        }
        if let Some(fewer) = defaults.checked_sub(1) {
            self.func_type_with(ty.params.clone(), ty.ret, fewer);
        }
        let mut types = self.func_types.borrow_mut();
        let id = FuncTypeId::new(types.list.len());
        types.list.push(ty.clone());
        types.ids.insert(ty, id);
        id
    }

    /// The parameters and the result of the type of function `ty`.
    fn func_type_of(&self, ty: FuncTypeId) -> FuncType {
        self.func_types
            .borrow()
            .list
            .get(ty.index())
            .expect("a type of function of the program")
            .clone()
    }

    /// The type of an array whose items have the type `arg`, which the
    /// first call for it creates.
    fn array_of(&self, arg: TypeArg) -> ArrayId {
        let mut arrays = self.arrays.borrow_mut();
        if let Some(array) = arrays.ids.get(&arg) {
            return *array;
        }
        let array = ArrayId::new(arrays.args.len());
        arrays.args.push(arg.clone());
        arrays.ids.insert(arg, array);
        array
    }

    /// What a type variable stands for when a generic class of the prelude
    /// takes `shape` for it. A type variable of the copy that the lowering
    /// is in stands for what it stands for there.
    fn type_arg(&self, shape: Shape) -> Option<TypeArg> {
        if let Shape::TypeVar(var) = &shape {
            let types = self.context.types.borrow();
            return types
                .iter()
                .find(|(name, _)| *name == var.name)
                .map(|(_, arg)| arg.clone());
        }
        // No value has the type `Never`, so an argument of it, as the item
        // of the `list[Never]` of `[i for i in ()]`, may take any object.
        if shape == Shape::Never {
            return Some(TypeArg { rep: Rep::Uniform });
        }
        let rep = self.rep_of(Some(shape))?;
        Some(TypeArg { rep })
    }

    /// The type of each item of an array of the type `array`.
    fn array_arg(&self, array: ArrayId) -> TypeArg {
        self.arrays
            .borrow()
            .args
            .get(array.index())
            .expect("a type of array of the program")
            .clone()
    }

    /// Returns `true` if a uniform value may hold a value of `rep`, `false`
    /// otherwise. An array of the prelude is never a value of the program.
    fn in_uniform(&self, rep: Rep) -> bool {
        !matches!(rep, Rep::Array(_))
    }

    /// The copy of the class `List` of the prelude whose objects `rep`
    /// holds, which may hold `None` too, and `None` for a rep of another
    /// type.
    pub(super) fn list_class(&self, rep: Rep) -> Option<ClassId> {
        rep.class()
            .filter(|class| self.is_copy(*class, "list", "List"))
    }

    /// Returns `true` if `class` is a copy of the class `name` of the
    /// module `module` of the prelude, `false` otherwise.
    pub(super) fn is_copy(&self, class: ClassId, module: &str, name: &str) -> bool {
        self.prelude_unit(module)
            .is_some_and(|unit| self.copy_file(class) == Some(unit.file))
            && self.classes.borrow().get(class).name() == name
    }

    /// The copy of the class `List` of the prelude whose objects `rep`
    /// holds, and `None` for a rep that may hold `None` or of another type.
    pub(super) fn list_object(&self, rep: Rep) -> Option<ClassId> {
        match rep {
            Rep::Object(_) => self.list_class(rep),
            _ => None,
        }
    }

    /// The copy of the class `List` of the prelude.
    pub(super) fn list_copy(&self) -> Option<ClassId> {
        let unit = self.prelude_unit("list")?;
        self.prelude_class_of(unit, "List")
    }

    /// The rep of each item of a list of `rep`, which may hold `None` too,
    /// and `None` for a rep of another type.
    pub(super) fn list_item_of(&self, rep: Rep) -> Option<Rep> {
        let args = self.copy_args(self.list_class(rep)?)?;
        Some(args.first().expect("the type of the items").rep)
    }
}

impl Lowering<'_, '_> {
    /// `value` as an argument of a function of the compiler, for a
    /// parameter of the rep of [`arg_rep`].
    fn as_arg(&self, value: Expr) -> Expr {
        match value.rep() {
            Rep::None => (self.coerce(value, Rep::Uniform)).expect("a uniform value holds None"),
            _ => value,
        }
    }

    /// `value` as a value of `rep`, and `None` when a variable of `rep`
    /// does not hold it. A tuple goes to a tuple of another class through
    /// a conversion.
    fn coerce(&self, value: Expr, rep: Rep) -> Option<Expr> {
        let from = value.rep();
        if from == rep {
            return Some(value);
        }
        if !self.holds(rep, from) {
            if let (Rep::Func(from), Rep::Func(to)) = (from, rep) {
                return self.adapt_func(value, from, to);
            }
            if let Rep::Func(to) = rep {
                return self.str_as_func(value, to);
            }
            return self.convert_tuple(value, rep);
        }
        // The value goes on as it was before the conversion of its tuple,
        // so a `NamedTuple` keeps its class.
        let value = match rep {
            Rep::Uniform => self.as_seen(value),
            _ => value,
        };
        if value.rep() == rep {
            return Some(value);
        }
        Some(Expr::Widen {
            value: Box::new(value),
            rep,
        })
    }

    /// `value` as a value of `rep`, and `None` when no conversion gives
    /// it. A uniform value narrows to `rep`, a type that the checker gives
    /// the value, which may stop the program at `site`.
    pub(super) fn convert(&self, value: Expr, rep: Rep, site: Site) -> Option<Expr> {
        match value.rep() {
            Rep::Uniform if self.narrows_to(rep) => Some(self.narrow(value, rep, site)),
            _ => self.coerce(value, rep),
        }
    }

    /// Returns `true` if a uniform value of a type that the checker gives
    /// `rep` narrows to `rep`, `false` otherwise. A value of `float` may be
    /// an `int`, which stays a uniform value.
    pub(super) fn narrows_to(&self, rep: Rep) -> bool {
        !matches!(rep, Rep::Uniform | Rep::Float) && self.holds(Rep::Uniform, rep)
    }

    /// Returns `true` if a variable of `rep` holds the values of `value`,
    /// `false` otherwise. A variable of a class holds an object of a class
    /// that descends from it.
    fn holds(&self, rep: Rep, value: Rep) -> bool {
        match (rep, value) {
            (Rep::Func(to), Rep::Func(from)) => {
                let types = self.func_types.borrow();
                let get = |ty: FuncTypeId| types.list.get(ty.index()).expect("a type of function");
                let (to, from) = (get(to), get(from));
                to.params == from.params && to.ret == from.ret && to.defaults <= from.defaults
            }
            (Rep::Object(class), Rep::Object(other))
            | (Rep::ObjectOrNone(class), Rep::Object(other) | Rep::ObjectOrNone(other)) => {
                self.descends(other, class)
            }
            (Rep::ObjectOrNone(_), Rep::None) => true,
            (Rep::StrOrNone, _) => matches!(value, Rep::Str | Rep::None | Rep::StrOrNone),
            (Rep::Uniform, _) => self.in_uniform(value),
            _ => rep == value,
        }
    }

    /// The narrowest rep that holds the values of `a` and the values of
    /// `b`, and `None` when an array meets a value of another type, which
    /// no rep holds.
    fn join(&self, a: Rep, b: Rep) -> Option<Rep> {
        let pair = [a, b];
        Some(if self.holds(a, b) {
            a
        } else if self.holds(b, a) {
            b
        } else if pair
            .iter()
            .all(|rep| matches!(rep, Rep::Str | Rep::None | Rep::StrOrNone))
        {
            Rep::StrOrNone
        } else if let Some(class) = self.common_class(a, b) {
            match pair.iter().all(|rep| matches!(rep, Rep::Object(_))) {
                true => Rep::Object(class),
                false => Rep::ObjectOrNone(class),
            }
        } else if pair.iter().all(|rep| self.in_uniform(*rep)) {
            Rep::Uniform
        } else {
            return None;
        })
    }

    /// The nearest class that the objects of `a` and of `b` descend from,
    /// where `None` may stand in either, and `None` when they have no such
    /// class.
    fn common_class(&self, a: Rep, b: Rep) -> Option<ClassId> {
        match (a.class(), b.class()) {
            (Some(class), None) if b == Rep::None => Some(class),
            (None, Some(class)) if a == Rep::None => Some(class),
            (Some(a), Some(b)) => self
                .classes
                .borrow()
                .chain(a)
                .find(|class| self.descends(b, *class)),
            _ => None,
        }
    }

    /// `then` when `cond` holds and `else_` otherwise, as a value of the
    /// join of the two, and `None` when they have no join.
    pub(super) fn either(&self, cond: Expr, then: Expr, else_: Expr) -> Option<Expr> {
        let rep = self.join(then.rep(), else_.rep())?;
        let widen = |value| Box::new(self.coerce(value, rep).expect("the join holds both values"));
        Some(Expr::IfElse {
            cond: Box::new(cond),
            then: widen(then),
            else_: widen(else_),
        })
    }

    /// The join of all of `reps`, and `None` when `reps` is empty or has
    /// no join.
    fn join_all(&self, reps: impl IntoIterator<Item = Rep>) -> Option<Rep> {
        let mut reps = reps.into_iter();
        let first = reps.next()?;
        reps.try_fold(first, |a, b| self.join(a, b))
    }
}

/// A value that a hidden variable holds, and `None` for the value `None`,
/// which needs no variable.
type Held = Option<(Place, Rep)>;

/// The reps of each constraint of the one type variable that some values are
/// of, and `None` for values of no such variable.
type Constraints<'r> = Option<&'r [Vec<Rep>]>;

/// The value of the node at a range, which a hidden variable holds.
type HeldNode = (TextRange, Held);

/// Returns `true` if `node` is a literal, a name or a `lambda`, whose code
/// is small and changes nothing, `false` otherwise.
fn is_plain(node: &ast::Expr) -> bool {
    matches!(
        node,
        ast::Expr::Name(_)
            | ast::Expr::Lambda(_)
            | ast::Expr::NumberLiteral(_)
            | ast::Expr::StringLiteral(_)
            | ast::Expr::BytesLiteral(_)
            | ast::Expr::BooleanLiteral(_)
            | ast::Expr::NoneLiteral(_)
            | ast::Expr::EllipsisLiteral(_)
    )
}

fn unsupported(node: &impl Ranged, what: &str) -> Error {
    Error::Unsupported(Unsupported {
        range: node.range(),
        what: what.to_owned(),
        path: String::new(),
        source: None,
        in_prelude: false,
    })
}

/// Each name of `target`, the target of a `for` over `iter`, with the type
/// of its values, when `iter` is a `dict`, its `keys()`, its `values()`,
/// or its `items()` with two names as the target, or a `set`. `None` for
/// another `for`.
fn dict_loop<'e>(
    model: &SemanticModel<'_>,
    target: &'e ast::Expr,
    iter: &ast::Expr,
) -> Option<Vec<(&'e ast::Expr, Shape)>> {
    let (value, part) = dict_part(iter);
    let (key, value) = match expr_shape(model, value)? {
        Shape::Dict(key, value) => (key, value),
        Shape::Set(item) if part == "keys" => return Some(vec![(target, *item)]),
        _ => return None,
    };
    match (part, target) {
        ("keys", target) => Some(vec![(target, *key)]),
        ("values", target) => Some(vec![(target, *value)]),
        ("items", ast::Expr::Tuple(tuple)) => match &tuple.elts[..] {
            [k, v] => Some(vec![(k, *key), (v, *value)]),
            _ => None,
        },
        _ => None,
    }
}

/// The type of the item of a value of the type `value` that the target
/// `elts[i]` of an unpacking takes, and the type of a list of such items
/// for a `*` target. A `*` target that takes no item of a tuple takes a
/// list of the type of all its items.
fn unpacked_shape(value: &Shape, elts: &[ast::Expr], i: usize) -> Option<Shape> {
    let star = elts.iter().position(ast::Expr::is_starred_expr);
    match value {
        Shape::Tuple(items) => match star {
            Some(star) if i == star => {
                let after = elts.len() - star - 1;
                let rest = items.get(star..items.len().checked_sub(after)?)?;
                let rest = if rest.is_empty() { items } else { rest };
                Some(Shape::List(Box::new(Shape::Union(rest.to_vec()))))
            }
            Some(star) if i > star => items.get(items.len().checked_sub(elts.len() - i)?).cloned(),
            _ => items.get(i).cloned(),
        },
        Shape::List(item) | Shape::TupleOf(item) if star == Some(i) => {
            Some(Shape::List(item.clone()))
        }
        Shape::List(item) | Shape::TupleOf(item) => Some((**item).clone()),
        Shape::Str | Shape::StrLit(_) if star == Some(i) => Some(Shape::List(Box::new(Shape::Str))),
        Shape::Str | Shape::StrLit(_) => Some(Shape::Str),
        _ => None,
    }
}

/// The value of `iter`, the iterable of a `for`, that may be a `dict`, and
/// what the loop takes of it: `keys` for the value itself, and `keys`,
/// `values` or `items` for a call of the method of the name without
/// arguments.
fn dict_part(iter: &ast::Expr) -> (&ast::Expr, &str) {
    match iter {
        ast::Expr::Call(call)
            if call.arguments.is_empty()
                && let ast::Expr::Attribute(attr) = &*call.func
                && matches!(attr.attr.as_str(), "keys" | "values" | "items") =>
        {
            (&*attr.value, attr.attr.as_str())
        }
        value => (value, "keys"),
    }
}

/// The rep of the parameter of a function of the compiler for an argument
/// of `rep`. A value of `None` has no local of its own, so its parameter
/// is uniform.
fn arg_rep(rep: Rep) -> Rep {
    if rep == Rep::None { Rep::Uniform } else { rep }
}
