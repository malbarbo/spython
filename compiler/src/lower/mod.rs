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
mod reps;
mod resolve;
mod scope;
mod set;
mod shapes;
mod sites;
mod special;
mod split;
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
use ty_python_semantic::{Db, SemanticModel};

use crate::cpython::names;
use crate::cpython::traceback::FileLines;
use crate::ir::{
    ArrayType, Capture, ClassId, Expr, Func, FuncId, FuncTypeId, Identity, Import, ModuleId, Place,
    Program, Raising, Rep, Site, SiteFrame, Stmt, ValueKind, VarId, Wasi,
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
use reps::{Arrays, FuncTypes, TypeArg};
use scope::{Comprehension, Namespace, Scope, Vars, extended};
use shapes::{DefId, Shape, expr_shape};
use sites::{SiteKey, attr_ranges};
use special::{Op, Side};
use split::{HeldNode, Substitute};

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

/// A value that a hidden variable holds, and `None` for the value `None`,
/// which needs no variable.
type Held = Option<(Place, Rep)>;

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
