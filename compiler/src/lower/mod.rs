//! From the syntax tree and the types of the checker to the IR.

mod binding;
mod builtin_value;
mod call;
mod capture;
mod class;
mod class_flow;
mod class_value;
mod closure;
mod comprehension;
mod consumer;
mod doctest;
mod enums;
mod exceptions;
mod expr;
mod flow;
mod format;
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
mod percent;
mod prelude;
mod private;
mod protocol;
mod resolve;
mod set;
mod shapes;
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

use self::shapes::{
    DefId, Shape, class_info, declared_shape, expr_shape, function_info, named_shape,
    shared_constraints, slot_shape,
};
use ruff_db::files::File;
use ruff_db::parsed::{ParsedModuleRef, parsed_module};
use ruff_db::source::{SourceText, source_text};
use ruff_python_ast as ast;
use ruff_python_ast::visitor::{Visitor, walk_expr, walk_stmt};
use ruff_text_size::{Ranged, TextRange, TextSize};
use ty_python_semantic::types::KnownClass;
use ty_python_semantic::{Db, HasType, SemanticModel};

use crate::cpython::traceback::{self, FileLines};
use crate::cpython::{Class, names};
use crate::ir::{
    ArrayId, ArrayType, Binding, Capture, CellStart, ClassId, Expr, Func, FuncId, FuncType,
    FuncTypeId, Identity, Import, ImportId, ModuleId, Place, Program, Raising, Rep, Site,
    SiteFrame, Stmt, ValueKind, Var, VarId, Wasi,
};
use crate::{Docstring, Error, MainFile, Options, Unsupported};
use builtin_value::BuiltinFunc;
use capture::Captures;
use capture::rebound;
use class::{Classes, MethodKind};
use doctest::{DoctestScope, Tests};
use flow::{
    Assigned, Bindings, Declared, always_returns, global_names, has_annotation, is_pattern,
    pattern_elts,
};
use library::LibraryFrame;
use name_error::{Suggestion, unbound_local};
use resolve::TypeForm;
use special::{Op, Side};
use yields::qualified_name;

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
        .map(|func| Stmt::Expr(class::generated_call(func, Vec::new(), Rep::None, site)));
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
        let (imported, bound) = class::first_bindings(loaded.module.suite());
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

/// The range that CPython gives to each attribute of `suite` that spans
/// lines, and to each call of a method on such an attribute, by the range
/// of the node. The range starts at the name of the attribute, as
/// `update_start_location_to_match_attr` does. A call of a function of an
/// imported module keeps its range.
fn attr_ranges(suite: &[ast::Stmt], lines: &FileLines) -> HashMap<TextRange, TextRange> {
    struct Imports<'a>(HashSet<&'a str>);
    impl<'a> Visitor<'a> for Imports<'a> {
        fn visit_stmt(&mut self, stmt: &'a ast::Stmt) {
            match stmt {
                ast::Stmt::Import(ast::StmtImport { names, .. })
                | ast::Stmt::ImportFrom(ast::StmtImportFrom { names, .. }) => {
                    self.0.extend(names.iter().map(flow::imported_name));
                }
                ast::Stmt::FunctionDef(_) | ast::Stmt::ClassDef(_) => {}
                stmt => walk_stmt(self, stmt),
            }
        }
    }
    struct Ranges<'a, 'b> {
        lines: &'b FileLines<'a>,
        imports: HashSet<&'b str>,
        ranges: HashMap<TextRange, TextRange>,
    }
    impl<'b> Ranges<'_, 'b> {
        fn moved(&self, range: TextRange, attr: &ast::ExprAttribute) -> Option<TextRange> {
            let line = |at: TextSize| traceback::line(self.lines, TextRange::empty(at));
            (line(range.start()) != line(attr.end()))
                .then(|| TextRange::new(attr.attr.start(), range.end()))
        }
    }
    impl<'b> Visitor<'b> for Ranges<'_, 'b> {
        fn visit_expr(&mut self, expr: &'b ast::Expr) {
            match expr {
                ast::Expr::Attribute(attr) => {
                    if let Some(moved) = self.moved(attr.range(), attr) {
                        self.ranges.insert(attr.range(), moved);
                    }
                }
                // CPython calls a method this way only with fewer than 30
                // arguments, none of them `*` or `**`.
                ast::Expr::Call(call) => {
                    if let ast::Expr::Attribute(attr) = &*call.func
                        && !attr
                            .value
                            .as_name_expr()
                            .is_some_and(|name| self.imports.contains(name.id.as_str()))
                        && let args = &call.arguments
                        && args.args.len()
                            + args.keywords.len()
                            + usize::from(!args.keywords.is_empty())
                            < 30
                        && !args.args.iter().any(ast::Expr::is_starred_expr)
                        && args.keywords.iter().all(|keyword| keyword.arg.is_some())
                        && let Some(moved) = self.moved(call.range(), attr)
                    {
                        self.ranges.insert(call.range(), moved);
                    }
                }
                _ => {}
            }
            walk_expr(self, expr);
        }
    }
    let mut imports = Imports(HashSet::new());
    imports.visit_body(suite);
    let mut ranges = Ranges {
        lines,
        imports: imports.0,
        ranges: HashMap::new(),
    };
    ranges.visit_body(suite);
    ranges.ranges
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

/// The names that the code of a module of the program binds.
#[derive(Default)]
struct Namespace {
    /// The module that the names are in.
    module: ModuleId,
    /// How the program loads the module, and `None` for the main one.
    load: Option<modules::Load>,
    vars: HashMap<String, VarId>,
    /// The function that each name binds, the last one for a name with
    /// more than one `def`.
    funcs: HashMap<String, FuncId>,
    /// The functions of each name with more than one `def`, in the order
    /// of the code, with the global that holds the place of the function
    /// that the name has now.
    redefined: HashMap<String, (VarId, Vec<FuncId>)>,
    /// The classes of each name, in the order of the code.
    classes: HashMap<String, Vec<ClassId>>,
    /// Each name that an import binds, with what it stands for.
    imports: HashMap<String, (ImportId, Imported)>,
    /// The variables that an import gives the value of a variable of
    /// another module of the program. `imports` does not have them.
    copied: HashSet<String>,
    /// The globals that a function declares with `global`, which a call may
    /// assign between a test of the value and a read.
    assigned: HashSet<String>,
    /// The globals that the module may assign more than once.
    rebound: HashSet<String>,
    /// The globals that a statement takes the value of, such as the name of
    /// an `except` when the handler ends and the name of a `del`.
    unbound: HashSet<String>,
    /// The globals that hold a type, as `A | B`, a `NewType`, a protocol or
    /// the alias of a `type` statement, with what each one gives. The
    /// global of a `TypedDict` holds its class as a value. The global of
    /// another type is a `bool` that no code reads, which tells whether the
    /// module assigned it, and the program reads the type in an annotation
    /// and in a call alone.
    type_forms: HashMap<String, TypeForm>,
    /// The types that [`Lowering::note_type`] found for the values of each
    /// variable, and `None` for one whose rep does not tell its values
    /// apart.
    types: HashMap<String, Option<Vec<Shape>>>,
}

impl Namespace {
    /// The name of each variable, in the order of the ids.
    fn var_names(&self) -> Vec<(VarId, &str)> {
        let mut names: Vec<_> = self
            .vars
            .iter()
            .map(|(name, id)| (*id, name.as_str()))
            .collect();
        names.sort_by_key(|(id, _)| id.index());
        names
    }

    /// The binding that tells whether `name`, a name of the module, has a
    /// value.
    fn binding(&self, name: &str) -> Option<Binding> {
        if let Some((import, _)) = self.imports.get(name) {
            return Some(Binding::Import(*import));
        }
        // A name with more than one `def` has a value once its global has
        // one.
        if let Some((current, _)) = self.redefined.get(name) {
            return Some(Binding::Global(*current));
        }
        if let Some(func) = self.funcs.get(name) {
            return Some(Binding::Func(*func));
        }
        // The first `class` of a name runs before the others, since a class
        // in an `if` or a `while` is unsupported, so the name has a value
        // once the first one has.
        if let Some(classes) = self.classes.get(name) {
            return classes.first().copied().map(Binding::Class);
        }
        self.vars.get(name).copied().map(Binding::Global)
    }

    /// The globals that the code of the module binds, with their names, in
    /// the order of the names.
    fn globals(&self) -> Vec<(Binding, String)> {
        let vars = self.var_names().into_iter().map(|(_, name)| name);
        let mut globals: Vec<_> = vars
            .chain(self.funcs.keys().map(String::as_str))
            // The names that the checker adds for the doctests are not names
            // of the program.
            .filter(|name| !name.starts_with(::library::RESERVED_PREFIX))
            .chain(self.imports.keys().map(String::as_str))
            .chain(self.classes.keys().map(String::as_str))
            .filter_map(|name| Some((self.binding(name)?, name.to_owned())))
            .collect();
        globals.sort_by(|(_, a), (_, b)| a.cmp(b));
        globals
    }

    /// The import that binds `name` to a module of the program, with the
    /// module.
    fn program_import(&self, name: &str) -> Option<(ImportId, ModuleId)> {
        match self.imports.get(name)? {
            (id, Imported::Module(module)) => Some((*id, *module)),
            _ => None,
        }
    }
}

/// The variables of the program, or of a function.
#[derive(Default)]
struct Vars {
    list: Vec<Var>,
}

impl Vars {
    fn get(&self, id: VarId) -> &Var {
        self.list.get(id.index()).expect("a variable of the scope")
    }

    fn get_mut(&mut self, id: VarId) -> &mut Var {
        self.list
            .get_mut(id.index())
            .expect("a variable of the scope")
    }

    /// A new variable that a name of the program reads.
    fn add_named(&mut self, rep: Rep) -> VarId {
        let id = self.add_unnamed(rep);
        self.get_mut(id).hidden = false;
        id
    }

    /// A new variable that no name of the program reads.
    fn add_unnamed(&mut self, rep: Rep) -> VarId {
        self.list.push(Var {
            rep,
            flagged: false,
            ordered: None,
            cell: None,
            hidden: true,
        });
        VarId::new(self.list.len() - 1)
    }
}

/// The variables of a function, with their names.
#[derive(Default)]
struct Locals {
    ids: HashMap<String, VarId>,
    vars: Vars,
}

impl Locals {
    /// Puts the variable of `name`, which a function inside `node` captures,
    /// in a cell.
    fn put_in_cell(&mut self, node: &impl Ranged, name: &str) -> Result<(), Error> {
        if let Some((id, rep)) = self.find(name) {
            if rep == Rep::None {
                return Err(unsupported(node, "a capture of a variable of None"));
            }
            self.get_mut(id).cell = Some(CellStart::Func);
        }
        Ok(())
    }

    /// The variable of `name`, and its rep.
    fn find(&self, name: &str) -> Option<(VarId, Rep)> {
        let id = *self.ids.get(name)?;
        Some((id, self.vars.get(id).rep))
    }

    fn get_mut(&mut self, id: VarId) -> &mut Var {
        self.vars.get_mut(id)
    }

    fn add(&mut self, name: &str, rep: Rep) {
        let id = self.vars.add_named(rep);
        self.ids.insert(name.to_owned(), id);
    }

    /// A new variable that no name of the program reads.
    fn add_unnamed(&mut self, rep: Rep) -> VarId {
        self.vars.add_unnamed(rep)
    }
}

/// The generic classes of `prelude` that another class of `prelude`
/// extends, by file and name.
fn extended(prelude: &[Unit]) -> HashSet<(File, String)> {
    prelude
        .iter()
        .flat_map(|unit| {
            unit.classes
                .values()
                .filter_map(|def| class_info(unit.model, def)?.base)
        })
        .filter_map(|base| match base {
            Shape::Instance(class, _) if prelude.iter().any(|unit| unit.file == class.file) => {
                Some((class.file, class.name))
            }
            _ => None,
        })
        .collect()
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

#[derive(Default)]
struct Funcs<'a, 'db> {
    ids: HashMap<DefId, FuncId>,
    sigs: Vec<Sig<'a, 'db>>,
    /// [`Func::ordered`] of each function, by its id.
    ordered: Vec<Option<ModuleId>>,
    /// Whether a call of the function may raise, by the id of the function.
    raises: Vec<bool>,
}

impl<'a, 'db> Funcs<'a, 'db> {
    fn get(&self, id: FuncId) -> &Sig<'a, 'db> {
        self.sigs.get(id.index()).expect("a function of the module")
    }

    /// Adds the function of `def` to the end of the queue of the lowering.
    fn add(&mut self, def: DefId, sig: Sig<'a, 'db>) -> FuncId {
        let id = self.add_generated(sig, true);
        self.ids.insert(def, id);
        id
    }

    /// Adds a function that no `def` of the program names, which may raise
    /// when `raises` is `true`.
    fn add_generated(&mut self, sig: Sig<'a, 'db>, raises: bool) -> FuncId {
        let id = FuncId::new(self.sigs.len());
        self.sigs.push(sig);
        self.ordered.push(None);
        self.raises.push(raises);
        id
    }
}

/// What an import binds.
#[derive(Clone, PartialEq, Eq)]
enum Imported {
    /// A module of the program.
    Module(ModuleId),
    /// The name `name` that the code of `module`, a module of the program,
    /// defines.
    Name { module: ModuleId, name: String },
    /// A module of the library, or a name in it.
    Library {
        module: String,
        /// The name in the module, and `None` for the module itself.
        member: Option<String>,
    },
}

/// What a call needs to know of a function before its body is lowered.
#[derive(Clone)]
struct Sig<'a, 'db> {
    /// The file of the function.
    unit: &'a Unit<'a, 'db>,
    /// The `def` of the function, and `None` for a function that the
    /// compiler writes, which the lowering has as a [`Func`] from the start.
    def: Option<&'a ast::StmtFunctionDef>,
    params: Vec<Rep>,
    /// What a call gives each parameter besides an argument that binds to
    /// it.
    fills: Vec<Fill>,
    /// The docstring whose examples are the body of the function.
    doctest: Option<&'a Docstring>,
    ret: Rep,
    /// The rep of each type variable of a copy of a generic function of the
    /// prelude, in the order of the `def`.
    types: Vec<(String, TypeArg)>,
    /// The operator of each parameter of the type `Op` of a copy of a
    /// function of the prelude, by the name of the parameter.
    ops: Vec<(String, Op)>,
    /// The class that `cls` stands for in the copy of a `classmethod` for
    /// the class, whose function has no parameter for `cls`.
    cls: Option<ClassId>,
    /// The rep of the result that the `def` declares, for a method of an
    /// operator that may give `NotImplemented`, whose `ret` is uniform.
    declared: Option<Rep>,
    /// The place of the first parameter and the count of the parameters,
    /// for a copy of a function whose `*args` takes one parameter for each
    /// item.
    rest_items: Option<(usize, usize)>,
}

impl<'a, 'db> Sig<'a, 'db> {
    /// The signature of a function of `unit` with `def`, `params`, `fills`
    /// and `ret`, with no doctest, no type variable and no operator.
    fn new(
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
    fn rest(&self) -> Option<usize> {
        self.fills.iter().position(|fill| *fill == Fill::Rest)
    }

    /// The place of the parameter of `**kwargs`, if the function has one.
    fn keywords(&self) -> Option<usize> {
        self.fills.iter().position(|fill| *fill == Fill::Keywords)
    }

    /// Returns `true` if the function has `*args` or `**kwargs`, `false`
    /// otherwise.
    fn gathers(&self) -> bool {
        self.fills.iter().any(|fill| fill.gathers())
    }

    /// The count of the last parameters that a call may leave out, with a
    /// literal default too.
    fn trailing_optional(&self) -> usize {
        (self.fills.iter().rev())
            .take_while(|fill| **fill != Fill::Required)
            .count()
    }

    /// The count of the last parameters that have a default of the `def`.
    fn trailing_defaults(&self) -> usize {
        (self.fills.iter().rev())
            .take_while(|fill| fill.default().is_some())
            .count()
    }
}

/// What a call gives a parameter of a function besides an argument that
/// binds to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fill {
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
    fn default(self) -> Option<VarId> {
        match self {
            Fill::Default(var) => Some(var),
            Fill::Required | Fill::Rest | Fill::Keywords | Fill::Literal(_) => None,
        }
    }

    /// The value of the default of the parameter, a value of `rep`, and
    /// `None` for a parameter without one.
    fn load(self, rep: Rep) -> Option<Expr> {
        self.default().map(|var| class::load_global(var, rep))
    }

    /// Returns `true` if the parameter takes the arguments that bind to no
    /// other parameter, as `*args` and `**kwargs` do, `false` otherwise.
    fn gathers(self) -> bool {
        matches!(self, Fill::Rest | Fill::Keywords)
    }
}

struct Scope {
    /// The number of names of the function that are parameters.
    params: usize,
    /// The docstring whose examples are the body of the function.
    doctest: Option<DoctestScope>,
    /// The name of the function, which its frames in a traceback show.
    name: String,
    ret: Rep,
    /// Every name the function assigns and does not declare `global`,
    /// which makes the name local to the function, whether the variable has
    /// a rep or not.
    locals: HashSet<String>,
    /// The locals in the order of the frame of CPython.
    order: Vec<String>,
    /// The locals that a statement takes the value of, such as the name of
    /// an `except` when the handler ends and the name of a `del`.
    unbound: HashSet<String>,
    /// The code of the function that may run more code of the function
    /// after it raises a `NameError`, as [`Lowering::resuming`] gives it.
    resuming: Vec<TextRange>,
    /// Whether the function assigns `self`.
    assigns_self: bool,
    /// The number of handlers of a `try` around the code.
    handlers: usize,
    /// Whether the function is the one of a `lambda` or of a generator
    /// expression, whose code is an expression.
    expression: bool,
    vars: Locals,
    /// The names that the namespace of the class has, in the body of a
    /// class, where the scope has no variables. The last one of a name is
    /// the one that the body reads.
    namespace: Vec<ClassName>,
    /// What each name that an import of the function binds stands for. The
    /// name has a variable of `bool` whose value no code reads, which tells
    /// whether the import ran. A name that takes the value of a variable of
    /// a module is a variable as any other, and is not here.
    imports: HashMap<String, Imported>,
    /// The class, in the body of a class.
    class: Option<ClassBody>,
    /// The variables of the function that live in a cell, and what each
    /// function inside it captures.
    inner: Captures,
    /// The variables that the function captures from the function around
    /// it, in the order of [`Func::captures`].
    captures: Vec<ScopeCapture>,
    comprehension: Comprehension,
    /// The name of `cls` in the copy of a `classmethod`, which has no
    /// variable, and the class that it stands for.
    cls: Option<(String, ClassId)>,
    /// The frame of a function of the prelude that stands for a function
    /// of the standard library, which a traceback shows.
    frame: Option<LibraryFrame>,
    /// Whether a `return NotImplemented` of the body gives the singleton,
    /// in a method of an operator that may give it.
    not_implemented: bool,
    items: Option<Items>,
    /// The reps of a function with `yield`.
    yields: Option<Yields>,
}

/// The class whose body the code is.
struct ClassBody {
    id: ClassId,
    /// Where the `class` statement starts.
    start: TextSize,
    /// The names of the namespace at each statement in the statement that
    /// the lowering is in, as [`class_flow::Flow::at`] gives them.
    names: HashMap<TextSize, Vec<ClassName>>,
}

/// A name of the namespace of a class.
#[derive(Clone)]
struct ClassName {
    name: String,
    value: ClassValue,
}

/// What a name of the namespace of a class gives in the body of the class.
#[derive(Clone, Copy)]
enum ClassValue {
    /// The global that holds the value, with its rep.
    Attribute(VarId, Rep),
    /// A `staticmethod` of the class.
    Static(ClassId),
    /// A value that the body may not read.
    Unread,
    /// No value, so the body reads the name of the module.
    Missing,
}

impl ClassName {
    fn unread(name: &str) -> ClassName {
        ClassName {
            name: name.to_owned(),
            value: ClassValue::Unread,
        }
    }
}

/// The file and the range of the `def` of a function with `*args`, with the
/// reps of the items of a copy of it.
type RestKey = (File, TextRange, Vec<Rep>);

/// The items of `*args` in a copy of a function with a parameter for each
/// of them.
struct Items {
    /// The variable and the rep of each item.
    vars: Vec<(VarId, Rep)>,
    /// The `for` statements that run their body once for each item.
    loops: Vec<TextRange>,
    /// Whether the function reads the tuple of `*args`, outside a `for`
    /// of `loops` or in one that goes back to the loop over the tuple.
    tuple: bool,
    /// The name of `*args`, whose variable the function has once it reads
    /// the tuple.
    name: String,
    /// The type of an item of `*args`.
    item: Shape,
}

/// The comprehensions around the code that the lowering is in, in the
/// function or in the module.
#[derive(Default)]
struct Comprehension {
    /// Each name that a comprehension binds, from the outermost
    /// comprehension in.
    vars: Vec<ComprehensionVar>,
    /// The comprehensions around the code. A target of a loop inside one
    /// binds a new variable.
    open: Vec<OpenComprehension>,
}

struct OpenComprehension {
    /// Whether the code is past the first iterable.
    started: bool,
    /// The number of names that the comprehensions around this one bind.
    outer: usize,
    /// The variables in a cell. They go to [`Comprehension::vars`] after
    /// the first iterable, which reads the names of the code around the
    /// comprehension.
    cells: Vec<ComprehensionVar>,
}

#[derive(Clone)]
struct ComprehensionVar {
    name: String,
    place: Place,
    rep: Rep,
    /// Whether the variable lives in a cell. Every target of the name in
    /// the comprehension binds such a variable.
    cell: bool,
    /// Whether the loop of a target of the name is around the code.
    bound: bool,
}

/// A variable that a function captures from the function around it.
#[derive(Clone)]
struct ScopeCapture {
    name: String,
    rep: Rep,
    /// Whether the variable lives in a cell.
    cell: bool,
    /// Whether the function may read the variable before it has a value.
    unbound: bool,
    /// What the name stands for, when an import binds it, as
    /// [`Scope::imports`] gives it.
    import: Option<Imported>,
}

impl Scope {
    /// The scope of a function named `name` whose locals are `order`, of
    /// which the first `params` are its parameters.
    fn function(
        name: String,
        params: usize,
        ret: Rep,
        vars: Locals,
        order: Vec<String>,
        captures: Vec<ScopeCapture>,
    ) -> Scope {
        Scope {
            params,
            doctest: None,
            name,
            ret,
            locals: order.iter().cloned().collect(),
            order,
            unbound: HashSet::new(),
            resuming: Vec::new(),
            assigns_self: false,
            handlers: 0,
            expression: false,
            vars,
            namespace: Vec::new(),
            imports: HashMap::new(),
            class: None,
            inner: Captures::default(),
            captures,
            comprehension: Comprehension::default(),
            cls: None,
            frame: None,
            not_implemented: false,
            items: None,
            yields: None,
        }
    }

    /// Returns `true` if `name` is a local of the function, `false` when
    /// the function reads it from the module.
    fn is_local(&self, name: &str) -> bool {
        self.locals.contains(name)
    }

    /// The variable `self` of the function, which may be a capture, as the
    /// frame lists a captured variable among its locals.
    fn self_var(&self) -> Option<(Binding, Rep)> {
        let local = (self.vars.find("self"))
            .filter(|_| self.is_local("self"))
            .map(|(id, rep)| (Binding::Local(id), rep));
        local.or_else(|| {
            let (index, capture) = self.capture("self")?;
            Some((Binding::Capture(index), capture.rep))
        })
    }

    /// The capture of the variable `name`, with its index.
    fn capture(&self, name: &str) -> Option<(u32, &ScopeCapture)> {
        let index = (self.captures.iter()).position(|capture| capture.name == name)?;
        let index = u32::try_from(index).expect("fewer than 2^32 captures");
        Some((index, self.capture_at(index)))
    }

    /// The capture at `index`.
    fn capture_at(&self, index: u32) -> &ScopeCapture {
        (self.captures.get(index as usize)).expect("a capture of the function")
    }
}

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

    /// Declares the names of the modules of the program. Each kind of name
    /// goes through every module before the next kind, since a class may
    /// hold an object of a class of another module, and the modules may
    /// import each other.
    fn declare_program(&self) -> Result<(), Error> {
        let modules: Vec<_> = (self.units.iter())
            .map(|unit| (unit, Bindings::of(unit.suite)))
            .collect();
        let each = |declare: &mut dyn FnMut(&Bindings<'a>) -> Result<(), Error>| {
            (modules.iter())
                .try_for_each(|(unit, bindings)| self.in_unit(unit, || declare(bindings)))
        };
        for (unit, _) in &modules {
            unit.name_file(private::check_names(unit.suite))?;
            unit.name_file(module_names::check(unit.suite))?;
        }
        self.declare_submodules();
        each(&mut |bindings| {
            for (name, alias, from) in &bindings.imports {
                self.declare_import(name, alias, *from)?;
            }
            Ok(())
        })?;
        each(&mut |bindings| {
            for (name, alias, from) in &bindings.imports {
                self.follow_import(name, alias, *from)?;
            }
            Ok(())
        })?;
        // A class may hold a value of a protocol that comes later.
        each(&mut |bindings| {
            for class in (bindings.classes.iter()).filter(|class| self.is_protocol_def(class)) {
                self.declare_protocol(class)?;
            }
            Ok(())
        })?;
        self.declare_classes(&modules)?;
        self.declare_prelude_enums()?;
        self.check_private()?;
        self.declare_fields()?;
        self.declare_methods()?;
        each(&mut |bindings| {
            for def in self.implementations(&bindings.defs) {
                self.declare_func(def)?;
            }
            Ok(())
        })?;
        let variables = |bindings: &Bindings<'a>| {
            let mut nones = Vec::new();
            // The code of the module may read a global that a `def` assigns.
            for inner in bindings_within(&bindings.defs, &bindings.classes) {
                nones.extend(self.declare_bound(&inner, |name| inner.globals.contains(name))?);
            }
            nones.extend(self.declare_bound(bindings, |_| true)?);
            self.declare_nones(nones)
        };
        let (main, others) = modules.split_first().expect("the main module");
        for (unit, bindings) in others {
            self.in_unit(unit, || variables(bindings))?;
        }
        each(&mut |bindings| {
            for (name, alias, _) in &bindings.imports {
                self.declare_member(name, alias)?;
            }
            Ok(())
        })?;
        // No module imports a name of the main one, whose variables for the
        // doctests may copy a variable that it imports.
        let (unit, bindings) = main;
        self.in_unit(unit, || variables(bindings))
    }

    /// Declares the classes of `modules`, each one after the classes that it
    /// descends from, which may be in a module that comes later.
    fn declare_classes(&self, modules: &[(&'a Unit<'a, 'db>, Bindings<'a>)]) -> Result<(), Error> {
        let mut order = Vec::new();
        let mut pending = HashMap::new();
        for (unit, bindings) in modules {
            for &class in &bindings.classes {
                if self.is_declared_protocol(class) {
                    continue;
                }
                // A decorator may make the class something else, which
                // `declare_class` refuses.
                let Some(info) = class_info(unit.model, class) else {
                    self.in_unit(unit, || self.declare_class(class))?;
                    continue;
                };
                pending.insert(info.id, (*unit, class));
                order.push(info.mro);
            }
        }
        for mro in order {
            for class in mro.iter().rev() {
                let Some((unit, class)) = pending.remove(class) else {
                    continue;
                };
                self.in_unit(unit, || match self.is_typed_dict(class) {
                    true => self.declare_typed_dict(class),
                    false => self.declare_class(class),
                })?;
            }
        }
        Ok(())
    }

    /// Declares each `Enum` of the modules of the prelude as the `Enum` of a
    /// module of the program. The copy of a class of the prelude has no
    /// members.
    fn declare_prelude_enums(&self) -> Result<(), Error> {
        for unit in self.prelude {
            for stmt in unit.suite.iter() {
                if let ast::Stmt::ClassDef(def) = stmt
                    && is_enum_def(unit.model, def)
                {
                    self.in_unit(unit, || self.declare_class(def))?;
                }
            }
        }
        Ok(())
    }

    /// Gives each variable that the code of a function assigns the rep of
    /// its values, which the checker infers. A read or a call may come
    /// before the assignment, as in a loop, so every variable has a rep
    /// before the lowering of the code starts. A `def` is a variable.
    fn declare_vars(&self, bindings: &Bindings<'a>) -> Result<(), Error> {
        for def in self.implementations(&bindings.defs) {
            self.declare_inner(def)?;
        }
        let keep = |name: &str| {
            self.context
                .scope
                .borrow()
                .as_ref()
                .is_none_or(|scope| scope.is_local(name))
        };
        let nones = self.declare_bound(bindings, keep)?;
        self.declare_nones(nones)
    }

    /// Joins the `None` of each variable of `nones` to its other values,
    /// once they are all declared. A variable of `None` alone has no rep.
    fn declare_nones(&self, nones: Nones<'a>) -> Result<(), Error> {
        for (name, value) in nones {
            if self.find_var(name).is_some() {
                self.declare_var(name, Rep::None, value)?;
            }
        }
        Ok(())
    }

    /// Declares each name that `bindings` binds and `keep` accepts.
    fn declare_bound(
        &self,
        bindings: &Bindings<'a>,
        keep: impl Fn(&str) -> bool + Copy,
    ) -> Result<Nones<'a>, Error> {
        let mut nones = self.declare_assigned(&bindings.assignments, keep)?;
        self.declare_loops(&bindings.loops, keep)?;
        nones.extend(self.declare_withs(&bindings.withs, keep)?);
        self.declare_handlers(&bindings.handlers, keep)?;
        self.declare_deletes(&bindings.deletes, keep);
        Ok(nones)
    }

    /// Declares each name of the target of each item of a `with` of
    /// `targets` that `keep` accepts, with the rep of the value of its
    /// `__enter__`.
    fn declare_withs(
        &self,
        targets: &[&'a ast::Expr],
        keep: impl Fn(&str) -> bool,
    ) -> Result<Nones<'a>, Error> {
        let mut nones = Vec::new();
        for &target in targets {
            let shape =
                slot_shape(self.model(), target).or_else(|| expr_shape(self.model(), target));
            if is_pattern(target) {
                nones.extend(self.declare_pattern(target, shape, &keep, target)?);
            } else if let ast::Expr::Name(name) = target
                && keep(name.id.as_str())
            {
                let rep = self.rep_of(shape.clone());
                self.declare_typed(name.id.as_str(), shape.as_ref(), rep, target)?;
            }
        }
        Ok(nones)
    }

    /// Declares the name of each `except` of `handlers` that `keep`
    /// accepts, with the rep of the classes of the `except`.
    fn declare_handlers(
        &self,
        handlers: &[(&'a ast::Identifier, &'a ast::ExceptHandlerExceptHandler)],
        keep: impl Fn(&str) -> bool,
    ) -> Result<(), Error> {
        for &(name, handler) in handlers {
            if !keep(name.as_str()) {
                continue;
            }
            self.declare_unbound(name.as_str());
            let shape = expr_shape(self.model(), handler);
            let rep = self.rep_of(shape.clone());
            self.declare_typed(name.as_str(), shape.as_ref(), rep, name)?;
        }
        Ok(())
    }

    /// Declares that each name of `deletes` that `keep` accepts loses its
    /// value at a `del`.
    fn declare_deletes(&self, deletes: &[&str], keep: impl Fn(&str) -> bool) {
        for name in deletes.iter().filter(|name| keep(name)) {
            self.declare_unbound(name);
        }
    }

    /// Declares that the variable `name` of the scope of the code may lose
    /// its value after the checker sees that it has one.
    fn declare_unbound(&self, name: &str) {
        match self.context.scope.borrow_mut().as_mut() {
            Some(scope) => scope.unbound.insert(name.to_string()),
            None => (self.namespace().borrow_mut().unbound).insert(name.to_string()),
        };
    }

    /// Declares the target of each `for` of `loops` whose name `keep`
    /// accepts. The annotation of the name gives its rep, and the items of
    /// the iterable give it otherwise, which are `int`s for a `range`.
    fn declare_loops(
        &self,
        loops: &[(&'a ast::Expr, &'a ast::Expr)],
        keep: impl Fn(&str) -> bool,
    ) -> Result<(), Error> {
        for (target, iter) in loops {
            let targets = match dict_loop(self.model(), target, iter) {
                Some(targets) => targets
                    .into_iter()
                    .map(|(target, shape)| {
                        let shape = slot_shape(self.model(), target).unwrap_or(shape);
                        (target, self.rep_of(Some(shape)))
                    })
                    .collect(),
                None => {
                    let rep = match slot_shape(self.model(), target) {
                        Some(shape) => self.rep_of(Some(shape)),
                        None if self.range_call(iter).is_some() => Some(Rep::Int),
                        // The tuple of `*args` in a copy with a parameter for
                        // each item may have no class, and the type of an
                        // item gives the rep.
                        None if self.is_rest_of_copy(iter) => {
                            self.rep_of(self.loop_item_shape(target, iter))
                        }
                        None => match self.rep_of(expr_shape(self.model(), *iter)) {
                            Some(Rep::Str) => Some(Rep::Str),
                            Some(rep) => self
                                .list_item_of(rep)
                                .or_else(|| self.iterator_item(rep))
                                .or_else(|| self.rep_of(self.loop_item_shape(target, iter))),
                            None => None,
                        },
                    };
                    vec![(*target, rep)]
                }
            };
            for (target, rep) in targets {
                if is_pattern(target) {
                    let shape = self.loop_item_shape(target, iter);
                    self.declare_pattern(target, shape, &keep, iter)?;
                } else if let ast::Expr::Name(name) = target
                    && keep(name.id.as_str())
                {
                    let shape = slot_shape(self.model(), target)
                        .or_else(|| self.loop_item_shape(target, iter));
                    self.declare_typed(name.id.as_str(), shape.as_ref(), rep, iter)?;
                }
            }
        }
        Ok(())
    }

    /// The type of the items that `target`, the target of a `for` over
    /// `iter` or a part of one, takes.
    fn loop_item_shape(&self, target: &ast::Expr, iter: &ast::Expr) -> Option<Shape> {
        match dict_loop(self.model(), target, iter) {
            // The targets of `items` are the key and the value, and the
            // item is the pair of them.
            Some(targets) => match targets.iter().find(|(t, _)| std::ptr::eq(*t, target)) {
                Some((_, shape)) => Some(shape.clone()),
                None => Some(Shape::Tuple(
                    targets.into_iter().map(|(_, shape)| shape).collect(),
                )),
            },
            None => self.iterated_shape(iter),
        }
    }

    /// The type of the items that the iteration of `iter` gives.
    fn iterated_shape(&self, iter: &ast::Expr) -> Option<Shape> {
        match expr_shape(self.model(), iter)? {
            // The iteration of a value of a flag gives members of its
            // class.
            Shape::Instance(class, _) | Shape::EnumMember(class, _)
                if self.flag_of(iter).is_some() =>
            {
                Some(Shape::Instance(class, Vec::new()))
            }
            // Only the class of an `Enum` is an iterable, of its members.
            Shape::Class(class) => Some(Shape::Instance(class, Vec::new())),
            _ => self.item_shape(self.tuple_shape(iter)?),
        }
    }

    /// `item`, an item of `iter` that a `for` gives `target`, as a value of
    /// the type that the checker gives the items. A generic of the prelude
    /// gives a uniform value for each item.
    pub(super) fn loop_value(
        &self,
        target: &ast::Expr,
        iter: &ast::Expr,
        item: Expr,
    ) -> Result<Expr, Error> {
        let from = item.rep();
        // Each name of a pattern without a pattern inside takes its item as
        // it is, with no tuple in between.
        let flat = is_pattern(target) && !pattern_elts(target).iter().any(is_pattern);
        let tuples = |rep: Rep| {
            !flat
                && [rep, from]
                    .iter()
                    .all(|rep| rep.class().is_some_and(|class| self.is_tuple_like(class)))
        };
        let shape = self.loop_item_shape(target, iter);
        match self.rep_of(shape.clone()) {
            Some(rep)
                if rep != from
                    && !self.holds(rep, from)
                    && (from == Rep::Uniform || tuples(rep)) =>
            {
                let site = self.site(iter.range());
                (shape.and_then(|shape| self.pattern_value(target, (shape, rep), item, site)))
                    .ok_or_else(|| unsupported(target, "items of this type"))
            }
            _ => Ok(item),
        }
    }

    /// `item` as a value of `shape`, the type that the checker gives
    /// `target`, whose rep is `rep`, and `None` when no conversion gives it.
    /// The program never sees a tuple that a pattern unpacks, so a
    /// `NamedTuple` may become a tuple of another type there, at each level
    /// of the pattern.
    fn pattern_value(
        &self,
        target: &ast::Expr,
        (shape, rep): (Shape, Rep),
        item: Expr,
        site: Site,
    ) -> Option<Expr> {
        let from = item.rep();
        let elts = pattern_elts(target);
        let shapes = match shape {
            Shape::Tuple(shapes)
                if from != rep
                    && shapes.len() == elts.len()
                    && !elts.iter().any(ast::Expr::is_starred_expr) =>
            {
                shapes
            }
            _ => return self.convert(item, rep, site),
        };
        if !elts.iter().any(is_pattern) {
            return match from {
                Rep::Uniform if self.narrows_to(rep) => {
                    Some(self.narrow_seen(item, rep, site, false))
                }
                _ => self.convert(item, rep, site),
            };
        }
        let item = match from {
            Rep::Uniform => {
                let items = Rep::Object(self.tuple_class(vec![Rep::Uniform; elts.len()]));
                self.narrow_seen(item, items, site, false)
            }
            _ => item,
        };
        let Some(class) = (self.tuple_object(item.rep()))
            .filter(|class| self.field_reps(*class).len() == elts.len())
        else {
            return self.convert(item, rep, site);
        };
        let mut stmts = Vec::new();
        let held = self.hold(&mut stmts, item);
        let fields = (elts.iter().zip(shapes).enumerate())
            .map(|(i, (elt, shape))| {
                let rep = self.rep_of(Some(shape.clone()))?;
                self.pattern_value(elt, (shape, rep), self.field_at(read(held), class, i), site)
            })
            .collect::<Option<Vec<_>>>()?;
        let tuple = self.tuple_class(fields.iter().map(Expr::rep).collect());
        Some(Expr::Block {
            stmts,
            value: Box::new(self.new_tuple(tuple, fields)),
        })
    }

    /// The type of the items that a `for` takes from `iterable`.
    pub(super) fn item_of(&self, iterable: &ast::Expr) -> Option<Shape> {
        self.item_shape(expr_shape(self.model(), iterable)?)
    }

    /// The type of the items that a `for` takes from a value of `shape`. A
    /// value of a union takes the items of each type.
    pub(super) fn item_shape(&self, shape: Shape) -> Option<Shape> {
        match shape {
            Shape::List(item) | Shape::TupleOf(item) | Shape::Set(item) | Shape::Dict(item, _) => {
                Some(*item)
            }
            Shape::Tuple(items) => Some(Shape::Union(items)),
            Shape::Str | Shape::StrLit(_) => Some(Shape::Str),
            Shape::Instance(class, args) => match self.structural_kind(&class) {
                Some(kind) => structural::loop_item(kind, args),
                None => (self.iterator_item_shape(&class, args))
                    .or_else(|| self.program_item_shape(&class))
                    .or_else(|| self.protocol_item_shape(&class)),
            },
            Shape::Union(shapes) => (shapes.into_iter())
                .map(|shape| self.item_shape(self.fields_shape(shape)))
                .collect::<Option<_>>()
                .map(Shape::Union),
            _ => None,
        }
    }

    /// Declares each name of `target`, a tuple or a list of targets that
    /// unpacks a value of the type `value`, whose name `keep` accepts, with
    /// the type that the checker gives the name there. Gives the names
    /// whose value is `None`, which wait for the other values of their
    /// variable. `node` is where the value comes from.
    fn declare_pattern(
        &self,
        target: &'a ast::Expr,
        value: Option<Shape>,
        keep: &impl Fn(&str) -> bool,
        node: &'a ast::Expr,
    ) -> Result<Nones<'a>, Error> {
        let elts = pattern_elts(target);
        let mut nones = Vec::new();
        for (i, elt) in elts.iter().enumerate() {
            let unpacked = value
                .as_ref()
                .and_then(|value| unpacked_shape(value, elts, i));
            if is_pattern(elt) {
                nones.extend(self.declare_pattern(elt, unpacked, keep, node)?);
                continue;
            }
            let (target, starred) = match elt {
                ast::Expr::Starred(starred) => (&*starred.value, true),
                elt => (elt, false),
            };
            let ast::Expr::Name(name) = target else {
                continue;
            };
            if !keep(name.id.as_str()) {
                continue;
            }
            let checked = slot_shape(self.model(), target)
                .filter(|shape| *shape != Shape::Any)
                .or_else(|| expr_shape(self.model(), target));
            // The checker gives `list[Never]` to a `*` target that takes no
            // item, as in `a, *b = (1,)`.
            let shape = match checked {
                Some(Shape::List(item)) if starred && *item == Shape::Any => unpacked,
                checked => checked.or(unpacked),
            };
            let rep = self.rep_of(shape.clone());
            self.declare_typed(name.id.as_str(), shape.as_ref(), rep, node)?;
            if rep.is_none() && shape == Some(Shape::None) {
                nones.push((name.id.as_str(), node));
            }
        }
        Ok(nones)
    }

    /// Declares each variable of `assigned` whose name `keep` accepts, in
    /// the scope that the lowering is in, and gives the assignments of
    /// `None`, which wait for the other values of their variable.
    fn declare_assigned(
        &self,
        assigned: &[Assigned<'a>],
        keep: impl Fn(&str) -> bool,
    ) -> Result<Nones<'a>, Error> {
        let mut nones = Vec::new();
        for (targets, value, declared) in assigned {
            for target in *targets {
                if is_pattern(target) {
                    let shape = expr_shape(self.model(), *value);
                    nones.extend(self.declare_pattern(target, shape, &keep, value)?);
                    continue;
                }
                // An annotation declares the rep of the variable, and the
                // value gives it otherwise. The lowering of the assignment
                // rejects a value without a rep.
                if let ast::Expr::Name(name) = target
                    && self.holds_type(*declared, value)
                {
                    if self.context.scope.borrow().is_some() {
                        return Err(unsupported(value, "a type in a variable of a function"));
                    }
                    self.declare_var(name.id.as_str(), Rep::Bool, value)?;
                    let form = match declared {
                        Declared::TypeAlias => TypeForm::Other,
                        _ => self.type_form(value),
                    };
                    (self.namespace().borrow_mut().type_forms)
                        .entry(name.id.to_string())
                        .and_modify(|known| {
                            if *known != form {
                                *known = TypeForm::Mixed;
                            }
                        })
                        .or_insert(form);
                    continue;
                }
                let declared = match declared {
                    Declared::TypeAlias => None,
                    Declared::Targets => slot_shape(self.model(), target),
                    Declared::Annotation(ann) => declared_shape(self.model(), ann),
                    Declared::Named(named) => named_shape(self.model(), named),
                    // Only the operator of a tuple may give the variable a
                    // value of another class.
                    Declared::Augmented(a) => match self.augmented_tuple(a) {
                        Some(shape) => Some(shape),
                        None => continue,
                    },
                };
                // A bare `Final` declares no type, and the checker gives it
                // as `Any`.
                let declared = declared.filter(|shape| *shape != Shape::Any);
                let shape = declared.or_else(|| expr_shape(self.model(), *value));
                // The checker gives a copy of a name of the module the type
                // of the name at the copy. That type may be narrower than
                // the variable, or empty for a name that the module assigns
                // only in a branch that the checker deems dead.
                let copied = self
                    .module_copy(targets, value)
                    .and_then(|(_, from)| self.global_var(from))
                    .map(|(_, rep)| rep);
                let none = shape == Some(Shape::None);
                let rep = match (self.rep_of(shape.clone()), copied) {
                    (Some(rep), Some(copied)) => Some(
                        self.join(rep, copied)
                            .ok_or_else(|| unsupported(value, "a value of two types"))?,
                    ),
                    (rep, copied) => rep.or(copied),
                };
                let ast::Expr::Name(name) = target else {
                    continue;
                };
                if !keep(name.id.as_str()) {
                    continue;
                }
                self.declare_typed(name.id.as_str(), shape.as_ref(), rep, value)?;
                if rep.is_none() && none {
                    nones.push((name.id.as_str(), *value));
                }
            }
        }
        Ok(nones)
    }

    /// Returns `true` if an assignment of `value`, which `declared`
    /// declares, gives its target a type, `false` otherwise. The checker
    /// gives `list[int]` the type of the class `list`.
    pub(super) fn holds_type(&self, declared: Declared, value: &ast::Expr) -> bool {
        let declared = match declared {
            Declared::TypeAlias => return true,
            Declared::Annotation(ann) => declared_shape(self.model(), ann),
            Declared::Targets | Declared::Named(_) | Declared::Augmented(_) => None,
        };
        match declared.or_else(|| expr_shape(self.model(), value)) {
            Some(Shape::TypeForm) => true,
            Some(Shape::Class(_)) => value.is_subscript_expr(),
            _ => false,
        }
    }

    /// Declares the variable `name`, which takes a value of `shape`, with
    /// `rep`, the rep of the value. `node` is where the value comes from.
    fn declare_typed(
        &self,
        name: &str,
        shape: Option<&Shape>,
        rep: Option<Rep>,
        node: &impl Ranged,
    ) -> Result<(), Error> {
        self.note_type(name, shape);
        match rep {
            Some(rep) => self.declare_var(name, rep, node),
            None => Ok(()),
        }
    }

    fn declare_var(&self, name: &str, rep: Rep, value: &impl Ranged) -> Result<(), Error> {
        let mut scope = self.context.scope.borrow_mut();
        let mut names = self.namespace().borrow_mut();
        let mut module = self.vars.borrow_mut();
        let (ids, vars) = match scope.as_mut() {
            Some(scope) => {
                if scope.imports.contains_key(name) {
                    return Err(unsupported(value, "a name of an import and of a variable"));
                }
                (&mut scope.vars.ids, &mut scope.vars.vars)
            }
            None => {
                if names.funcs.contains_key(name) {
                    return Err(unsupported(value, "a name of a function and of a variable"));
                }
                if names.imports.contains_key(name) || names.copied.contains(name) {
                    return Err(unsupported(value, "a name of an import and of a variable"));
                }
                if names.classes.contains_key(name) {
                    return Err(unsupported(value, "a name of a class and of a variable"));
                }
                (&mut names.vars, &mut *module)
            }
        };
        match ids.get(name) {
            // A variable with values of more than one type holds them all,
            // and each read narrows to the type the checker gives it there.
            Some(id) => {
                let var = vars.get_mut(*id);
                let joined = self
                    .join(var.rep, rep)
                    .ok_or_else(|| unsupported(value, "a variable with values of two types"))?;
                check_self(name, joined, value)?;
                var.rep = joined;
                Ok(())
            }
            None => {
                check_self(name, rep, value)?;
                ids.insert(name.to_owned(), vars.add_named(rep));
                Ok(())
            }
        }
    }

    fn declare_func(&self, def: &'a ast::StmtFunctionDef) -> Result<(), Error> {
        let (id, params, ret) = self.signature(def, None)?;
        let name = def.name.as_str();
        let mut names = self.namespace().borrow_mut();
        if names.vars.contains_key(name) {
            return Err(unsupported(def, "a name of a function and of a variable"));
        }
        if names.imports.contains_key(name) {
            return Err(unsupported(def, "a name of an import and of a function"));
        }
        if names.classes.contains_key(name) {
            return Err(unsupported(def, "a name of a class and of a function"));
        }
        let mut funcs = self.funcs.borrow_mut();
        let mut vars = self.vars.borrow_mut();
        let fills = params_of(def)
            .zip(&params)
            .map(|(param, rep)| fill(param, *rep, &mut vars))
            .collect();
        let doctest = self.tests.as_ref().and_then(|tests| {
            tests
                .docstrings
                .iter()
                .find(|docstring| docstring.function == name)
        });
        let func = funcs.add(
            id,
            Sig {
                doctest,
                ..Sig::new(self.context.unit.get(), Some(def), (params, fills, ret))
            },
        );
        if let Some(first) = names.funcs.insert(name.to_owned(), func) {
            let (_, defs) = names.redefined.entry(name.to_owned()).or_insert_with(|| {
                let current = vars.add_unnamed(Rep::Int);
                vars.get_mut(current).flagged = true;
                (current, vec![first])
            });
            defs.push(func);
        }
        Ok(())
    }

    /// The `def`s of `defs` other than the overloads, which the program
    /// never calls.
    fn implementations(&self, defs: &[&'a ast::StmtFunctionDef]) -> Vec<&'a ast::StmtFunctionDef> {
        defs.iter()
            .copied()
            .filter(|def| !self.is_overload(def))
            .collect()
    }

    /// Declares the variable of `def`, a `def` inside a function, which
    /// holds a value of the function.
    fn declare_inner(&self, def: &'a ast::StmtFunctionDef) -> Result<(), Error> {
        // The type of a function value has no `*args` and no `**kwargs`.
        if let Some(param) = params_of(def).find(|param| param.kind.gathers()) {
            let what = match param.kind {
                ParamKind::Args => "*args in a def inside a function",
                _ => "**kwargs in a def inside a function",
            };
            return Err(unsupported(&param, what));
        }
        // A value of a function holds the defaults of its last parameters.
        let params: Vec<_> = params_of(def).collect();
        let defaults = (params.iter().rev())
            .take_while(|param| param.default().is_some())
            .count();
        if let Some(param) =
            (params.iter().rev().skip(defaults)).find(|param| param.default().is_some())
        {
            return Err(unsupported(
                param,
                "a default of a def inside a function before a parameter without one",
            ));
        }
        let (id, params, ret) = self.signature(def, None)?;
        check_value_params(&def.name, params.len())?;
        let ty = self.func_type_with(params, ret, defaults);
        self.inner_defs.borrow_mut().insert(id, (def, ty));
        let local = self
            .context
            .scope
            .borrow()
            .as_ref()
            .is_some_and(|scope| scope.is_local(def.name.as_str()));
        if !local {
            return Err(unsupported(&def.name, "a def of a global in a function"));
        }
        self.declare_var(def.name.as_str(), Rep::Func(ty), &def.name)
    }

    /// The function of `def`, a `def` of the module.
    fn def_func(&self, def: &ast::StmtFunctionDef) -> FuncId {
        let funcs = self.funcs.borrow();
        let name = def.name.as_str();
        let names = self.namespace().borrow();
        let last = *names.funcs.get(name).expect("a declared function");
        names
            .redefined
            .get(name)
            .and_then(|(_, defs)| {
                defs.iter()
                    .copied()
                    .find(|func| funcs.get(*func).def.is_some_and(|d| std::ptr::eq(d, def)))
            })
            .unwrap_or(last)
    }

    /// The id of `def`, a function of the file that the lowering is in,
    /// with the rep of each parameter and of the result. A `method` of a
    /// class has its kind. The first parameter of a method whose kind
    /// [`MethodKind::takes_self`] holds an object of the class, and a
    /// `classmethod` has no parameter for `cls`.
    fn signature(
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
                let rep = self
                    .rep_of(Some(shape))
                    .ok_or_else(|| unsupported(&param, "a parameter of this type"))?;
                self.check_self_param(param.name(), rep, &param)?;
                Ok(rep)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let ret = match info.ret {
            // A function of `NoReturn` never returns, and the rep of its
            // result is that of a function without one.
            Shape::None | Shape::Never => Rep::None,
            shape => self.rep_of(Some(shape)).ok_or_else(|| match &def.returns {
                Some(returns) => unsupported(&**returns, "a result of this type"),
                None => unsupported(&def.name, "a result of this type"),
            })?,
        };
        Ok((info.id, params, ret))
    }

    /// Refuses a parameter `self` as [`check_self`] does, except for one of
    /// a plain class or a dataclass of the program. Its attributes are the
    /// ones of the `self` of a method.
    fn check_self_param(&self, name: &str, rep: Rep, node: &impl Ranged) -> Result<(), Error> {
        match rep {
            Rep::Object(class)
                if self.copy_file(class).is_none()
                    && !self.is_enum(class)
                    && !self.is_tuple(class) =>
            {
                Ok(())
            }
            _ => check_self(name, rep, node),
        }
    }

    /// Declares `name`, which `alias` imports in the module, in the
    /// statement `from` for a `from` import. The first import of a name
    /// tells what it stands for. The suggestion of a `NameError` would need
    /// the attributes of a `self` that an import binds.
    fn declare_import(
        &self,
        name: &str,
        alias: &ast::Alias,
        from: Option<&ast::StmtImportFrom>,
    ) -> Result<(), Error> {
        if name == "self" {
            return Err(unsupported(alias, "an import that binds self"));
        }
        let imported = self.imported(alias, from)?;
        let names = self.namespace();
        if !names.borrow().imports.contains_key(name) {
            self.add_import(names, name, imported);
        }
        Ok(())
    }

    /// Gives `name`, which `alias` imports, what it stands for in the module
    /// that defines it, once each module has its imports. Every import of
    /// the name has to give the same.
    fn follow_import(
        &self,
        name: &str,
        alias: &ast::Alias,
        from: Option<&ast::StmtImportFrom>,
    ) -> Result<(), Error> {
        let names = self.namespace();
        let declared = (names.borrow().imports.get(name))
            .map(|(_, declared)| declared.clone())
            .expect("a declared import");
        let found = self.followed(alias, self.imported(alias, from)?)?;
        if self.followed(alias, declared)? != found {
            return Err(unsupported(alias, "a name of two imports"));
        }
        if let Some((_, declared)) = names.borrow_mut().imports.get_mut(name) {
            *declared = found;
        }
        Ok(())
    }

    /// Declares that an import binds the name `name` of `names`, which
    /// stands for `imported`.
    fn add_import(&self, names: &RefCell<Namespace>, name: &str, imported: Imported) {
        let mut imports = self.imports.borrow_mut();
        let id = ImportId::new(imports.len());
        imports.push(Import { ordered: None });
        (names.borrow_mut().imports).insert(name.to_owned(), (id, imported));
    }

    /// The body of the function, lowered in its own scope and in its file,
    /// with the reps of its type variables, together with `true` if the code
    /// has an instruction of the prelude that may raise, `false` otherwise.
    fn func(&self, id: FuncId) -> (Result<Func, Error>, bool) {
        let sig = self.funcs.borrow().get(id).clone();
        let context = self.context_in(sig.unit, sig.types.clone(), sig.ops.clone());
        let (func, context) = self.entering(context, || self.func_of(&sig));
        (sig.unit.name_file(func), context.raises.get())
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

    /// Runs `f` in the context of [`Self::context_in`]. The code that asked
    /// for it may raise if `f` may.
    fn in_context<T>(
        &self,
        unit: &'a Unit<'a, 'db>,
        types: Vec<(String, TypeArg)>,
        ops: Vec<(String, Op)>,
        f: impl FnOnce() -> T,
    ) -> T {
        let (value, context) = self.entering(self.context_in(unit, types, ops), f);
        if context.raises.get() {
            self.context.raises.set(true);
        }
        value
    }

    fn func_of(&self, sig: &Sig<'a, 'db>) -> Result<Func, Error> {
        let def = sig.def.expect("a function with a def");
        let (mut scope, bindings) = self.def_scope(
            def,
            sig.cls.is_some(),
            (&sig.params, sig.rest_items),
            sig.ret,
            Vec::new(),
        );
        // `cls` is a local without a variable, and `class_of_cls` reads it.
        if let Some(class) = sig.cls {
            let cls = params_of(def).next().expect("a classmethod has cls");
            let name = cls.name().to_string();
            scope.locals.insert(name.clone());
            scope.cls = Some((name, class));
        }
        scope.doctest = sig.doctest.map(|docstring| DoctestScope {
            owner: docstring.owner.clone(),
            example: None,
        });
        scope.frame = self.library_frame(def);
        scope.not_implemented = sig.declared.is_some();
        scope.items = match sig.rest_items {
            Some((first, count)) => Some(self.items(def, &sig.params, (first, count))?),
            None => None,
        };
        *self.context.scope.borrow_mut() = Some(scope);
        if (self.context.scope.borrow().as_ref())
            .and_then(|scope| scope.items.as_ref())
            .is_some_and(|items| items.tuple)
        {
            self.declare_rest_tuple(def)?;
        }
        let body = self.def_body(def, &bindings, sig.ret, sig.doctest)?;
        let rest = self.rest_tuple(sig);
        let body = rest.into_iter().chain(body).collect();
        let scope = self
            .context
            .scope
            .take()
            .expect("the scope of the function");
        let frame = !self.in_prelude() || scope.frame.is_some();
        let (vars, body) = match scope.yields {
            Some(yields) => {
                let name = qualified_name(self.context.unit.get().suite, def);
                self.generator_maker(name, (scope, body), (&sig.params, sig.ret), yields)
            }
            None => (scope.vars.vars.list, body),
        };
        Ok(Func::new(frame, sig.params.len(), vars, sig.ret, body))
    }

    /// The items of `*args` of `def`, in a copy with the parameters
    /// `params`, of which `count` from `first` are the items.
    fn items(
        &self,
        def: &ast::StmtFunctionDef,
        params: &[Rep],
        (first, count): (usize, usize),
    ) -> Result<Items, Error> {
        let vars = (first..first + count)
            .map(|i| (VarId::new(i), *params.get(i).expect("an item")))
            .collect();
        let info = function_info(self.model(), def).ok_or_else(|| unsupported(def, "this def"))?;
        let (param, info) = (params_of(def).zip(info.params))
            .find(|(param, _)| param.kind == ParamKind::Args)
            .expect("a def with *args");
        let name = param.name().as_str();
        let (loops, alone) = flow::item_loops(&def.body, name);
        Ok(Items {
            vars,
            loops,
            tuple: !alone,
            name: name.to_owned(),
            item: info.shape,
        })
    }

    /// Returns `true` if `expr` is the name of `*args` in a copy with a
    /// parameter for each item, `false` otherwise.
    fn is_rest_of_copy(&self, expr: &ast::Expr) -> bool {
        let ast::Expr::Name(name) = expr else {
            return false;
        };
        (self.context.scope.borrow().as_ref())
            .and_then(|scope| scope.items.as_ref())
            .is_some_and(|items| items.name == name.id.as_str())
    }

    /// Gives `*args` its variable, in a copy with a parameter for each
    /// item, once the function reads the tuple.
    pub(super) fn declare_rest_tuple(&self, node: &impl Ranged) -> Result<(), Error> {
        let item = (self.context.scope.borrow().as_ref())
            .and_then(|scope| scope.items.as_ref())
            .map(|items| items.item.clone())
            .expect("the items of *args");
        let rep = (self.rep_of(Some(Shape::TupleOf(Box::new(item)))))
            .ok_or_else(|| unsupported(node, "a parameter of this type"))?;
        let mut scope = self.context.scope.borrow_mut();
        let scope = scope.as_mut().expect("the scope of the function");
        let items = scope.items.as_mut().expect("the items of *args");
        items.tuple = true;
        scope.vars.add(&items.name, rep);
        Ok(())
    }

    /// The statement that gives `*args`, in a copy of `sig` with a
    /// parameter for each item, the tuple of the items, when the function
    /// reads the tuple.
    fn rest_tuple(&self, sig: &Sig<'a, 'db>) -> Option<Stmt> {
        let (first, count) = sig.rest_items?;
        let (name, item) = (self.context.scope.borrow().as_ref())
            .and_then(|scope| scope.items.as_ref())
            .filter(|items| items.tuple)
            .map(|items| (items.name.clone(), items.item.clone()))?;
        let (var, held) = self.find_var(&name).expect("the variable of *args");
        let rep = (self.rep_of(Some(Shape::TupleOf(Box::new(item))))).expect("a tuple");
        let class = self.tuple_copy(rep).expect("*args holds a tuple");
        let item = self.copy_item(class);
        let items = (first..first + count)
            .map(|i| {
                let rep = *sig.params.get(i).expect("a parameter for each item");
                let load = Expr::Load {
                    place: Place::Local(VarId::new(i)),
                    rep,
                    check: None,
                };
                self.coerce_item(load, item)
                    .expect("a uniform value holds an item")
            })
            .collect();
        Some(Stmt::Assign {
            targets: vec![var],
            value: (self.coerce(self.copy_of_items(class, items), held))
                .expect("a variable that joins the tuple"),
        })
    }

    /// The scope of the body of `def`, a function with parameters of
    /// `params`, a result of `ret` and the captures `captures`, together
    /// with what the body binds. `classmethod` tells whether `def` is a
    /// `classmethod`. In a copy with a parameter for each item of `*args`,
    /// `rest` has the place and the count of these parameters.
    fn def_scope(
        &self,
        def: &'a ast::StmtFunctionDef,
        classmethod: bool,
        (params, rest): (&[Rep], Option<(usize, usize)>),
        ret: Rep,
        captures: Vec<ScopeCapture>,
    ) -> (Scope, Bindings<'a>) {
        let mut vars = Locals::default();
        let mut locals = HashSet::new();
        let mut order = Vec::new();
        let mut reps = params.iter();
        for (i, param) in func_params(def, classmethod).enumerate() {
            let name = param.name().as_str();
            match rest {
                Some((first, count)) if i == first => {
                    for item in reps.by_ref().take(count) {
                        vars.add_unnamed(*item);
                    }
                }
                _ => {
                    let Some(rep) = reps.next() else { break };
                    vars.add(name, *rep);
                }
            }
            locals.insert(name.to_owned());
            order.push(name);
        }
        // A copy may have many parameters for the one name of `*args`.
        let named = order.len();
        let bindings = Bindings::of(&def.body);
        locals.extend(bindings.assigned.iter().map(|name| (*name).to_owned()));
        locals.retain(|name| !bindings.globals.contains(name.as_str()));
        let mut seen = HashSet::new();
        let order = order
            .into_iter()
            .chain(bindings.order.iter().copied())
            .filter(|name| locals.contains(*name) && seen.insert(*name))
            .map(str::to_owned)
            .collect();
        let scope = Scope {
            locals,
            assigns_self: bindings.assigned.contains("self"),
            ..Scope::function(def.name.to_string(), named, ret, vars, order, captures)
        };
        (scope, bindings)
    }

    /// The code of `def`, whose result has `ret`, in the scope of its body,
    /// which `bindings` gives. The body of a function of a docstring runs
    /// the examples of `doctest`.
    fn def_body(
        &self,
        def: &'a ast::StmtFunctionDef,
        bindings: &Bindings<'a>,
        ret: Rep,
        doctest: Option<&'a Docstring>,
    ) -> Result<Vec<Stmt>, Error> {
        let yields = match doctest {
            Some(_) => None,
            None => self.yields_of(def)?,
        };
        if let Some(scope) = self.context.scope.borrow_mut().as_mut() {
            scope.yields = yields;
        }
        self.declare_local_imports(bindings)?;
        self.declare_vars(bindings)?;
        self.declare_cells(def)?;
        let mut body = match doctest {
            Some(docstring) => self.doctest_body(def, docstring)?,
            None => self.body(&def.body)?,
        };
        // The checker gives `Never` to a name in code that it sees as
        // unreachable, which may still run, so a call of `assert_never`, of
        // `exit` or of `quit` counts there by its name, and any other call
        // counts when the checker types the call `Never` and not its callee.
        let never = |expr: &ast::Expr| {
            let ast::Expr::Call(call) = expr else {
                return false;
            };
            self.member_of("typing", &call.func)
                .is_some_and(|(_, member)| member == "assert_never")
                || matches!(
                    self.builtin_name(&call.func).as_deref(),
                    Some("exit" | "quit")
                )
                || expr_shape(self.model(), call) == Some(Shape::Never)
                    && expr_shape(self.model(), &*call.func) != Some(Shape::Never)
        };
        // An `__exit__` of `None` never keeps an exception of the body from
        // going on.
        // The value of a protocol is an object of a class of the program
        // that satisfies it.
        let suppresses = |w: &ast::StmtWith| {
            !w.items.iter().all(|item| {
                let node = &item.context_expr;
                let classes = match self.protocol_of(node) {
                    Some(protocol) => self.satisfying(&protocol),
                    None => (expr_shape(self.model(), node))
                        .and_then(|shape| self.class_of_shape(&shape))
                        .into_iter()
                        .collect(),
                };
                !classes.is_empty()
                    && classes.iter().all(|&class| {
                        self.method(class, "__exit__").is_some_and(|exit| {
                            exit.def
                                .returns
                                .as_deref()
                                .is_some_and(ast::Expr::is_none_literal_expr)
                        })
                    })
            })
        };
        if ret != Rep::None && yields.is_none() && !always_returns(&def.body, &never, &suppresses) {
            // The rep of a union without `None` holds `None` too.
            let none = function_info(self.model(), def)
                .filter(|info| self.takes_none(&info.ret))
                .and_then(|_| self.coerce(Expr::None, ret));
            body.push(match none {
                Some(none) => Stmt::Return(Some(none)),
                // typeshed says that the function gives a value, as the
                // comment at the end of `hsv_to_rgb` does.
                None if self.context.unit.get().library.is_some() => {
                    let text = format!("{} of the library ended without a return", def.name);
                    self.raise_stmt(
                        Class::Limit,
                        Some(Expr::Str(text)),
                        self.site(def.name.range()),
                    )
                }
                None => {
                    return Err(unsupported(
                        &def.name,
                        "a function that may end without a return",
                    ));
                }
            });
        }
        Ok(body)
    }

    /// Finds what the functions inside `def` capture from it, and puts each
    /// variable that needs one in a cell.
    fn declare_cells(&self, def: &ast::StmtFunctionDef) -> Result<(), Error> {
        let params: Vec<&str> = params_of(def).map(|param| param.name().as_str()).collect();
        let mut scope = self.context.scope.borrow_mut();
        let scope = scope.as_mut().expect("the scope of the function");
        let inner = capture::captures(
            &params,
            &def.body,
            &|name| scope.is_local(name),
            &scope.unbound,
        );
        for name in &inner.cells {
            scope.vars.put_in_cell(&def.name, name)?;
        }
        scope.inner = inner;
        scope.resuming = self.resuming(&def.body);
        Ok(())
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

    /// A function that the compiler writes, without a frame in a
    /// traceback, with a parameter of each rep of `params` and the code of
    /// `body`, which reads the parameters as the first locals.
    pub(super) fn generated(&self, params: Vec<Rep>, ret: Rep, body: Vec<Stmt>) -> FuncId {
        let id = self.reserve(params, ret);
        self.define(id, false, body);
        id
    }

    /// [`Self::generated`] whose code `lower` gives in a scope of its own,
    /// where each hidden variable that the code needs is a local of the
    /// function.
    fn generated_in_scope(
        &self,
        params: Vec<Rep>,
        ret: Rep,
        lower: impl FnOnce() -> Result<Vec<Stmt>, Error>,
    ) -> Result<FuncId, Error> {
        let (locals, body) = self.in_own_scope(params.clone(), ret, lower);
        let body = body?;
        let id = self.reserve(params, ret);
        self.define_with(id, false, &locals, body);
        Ok(id)
    }

    /// What `lower` gives in the scope of a function with a parameter of
    /// each rep of `params` and a result of `ret`, together with the rep of
    /// each local that it adds after the parameters.
    fn in_own_scope<T>(
        &self,
        params: Vec<Rep>,
        ret: Rep,
        lower: impl FnOnce() -> Result<T, Error>,
    ) -> (Vec<Rep>, Result<T, Error>) {
        let count = params.len();
        let mut vars = Locals::default();
        for rep in &params {
            vars.add_unnamed(*rep);
        }
        let scope = Scope::function(String::new(), count, ret, vars, Vec::new(), Vec::new());
        let (scope, value) = self.in_scope(scope, lower);
        let locals = (scope.vars.vars.list.iter().skip(count))
            .map(|var| var.rep)
            .collect();
        (locals, value)
    }

    /// A function that the compiler writes, with a parameter of each rep of
    /// `params`, whose code [`Self::define`] gives later. The code may call
    /// the function.
    fn reserve(&self, params: Vec<Rep>, ret: Rep) -> FuncId {
        let fills = params.iter().map(|_| Fill::Required).collect();
        self.reserve_with(params, ret, fills, true)
    }

    /// [`Self::reserve`] of a function that never raises.
    fn reserve_quiet(&self, params: Vec<Rep>, ret: Rep) -> FuncId {
        let fills = params.iter().map(|_| Fill::Required).collect();
        self.reserve_with(params, ret, fills, false)
    }

    /// [`Self::reserve`] of a function with the fill of each parameter in
    /// `fills`, which may raise when `raises` is `true`.
    fn reserve_with(&self, params: Vec<Rep>, ret: Rep, fills: Vec<Fill>, raises: bool) -> FuncId {
        self.funcs.borrow_mut().add_generated(
            Sig::new(self.context.unit.get(), None, (params, fills, ret)),
            raises,
        )
    }

    /// Gives `id`, a function of [`Self::reserve`], the code of `body`,
    /// which reads the parameters as the first locals. A function with a
    /// `frame` has a frame in a traceback, from the sites of its code.
    fn define(&self, id: FuncId, frame: bool, body: Vec<Stmt>) {
        self.define_with(id, frame, &[], body);
    }

    /// [`Self::define`] of a function with a local of each rep of
    /// `locals` after the parameters.
    fn define_with(&self, id: FuncId, frame: bool, locals: &[Rep], body: Vec<Stmt>) {
        let func = self.func_of_sig(id, frame, locals, body);
        self.lowered.borrow_mut().insert(id.index(), func);
    }

    /// [`Self::define`] of the code of a value of the type of function
    /// `ty`, without a frame, which captures a value of each rep of
    /// `captures`.
    fn define_value(
        &self,
        id: FuncId,
        (ty, kind): (FuncTypeId, ValueKind),
        captures: &[Rep],
        body: Vec<Stmt>,
    ) {
        let func = Func {
            value: Some(ty),
            kind,
            captures: (captures.iter())
                .map(|rep| Capture {
                    rep: *rep,
                    cell: false,
                })
                .collect(),
            ..self.func_of_sig(id, false, &[], body)
        };
        self.lowered.borrow_mut().insert(id.index(), func);
    }

    /// Makes `id`, a function of [`Self::reserve`], call `target` in its
    /// place.
    fn alias(&self, id: FuncId, target: FuncId) {
        let func = Func {
            alias: Some(target),
            ..self.func_of_sig(id, false, &[], Vec::new())
        };
        self.lowered.borrow_mut().insert(id.index(), func);
    }

    /// The function `id` with `body`, whose variables are its parameters,
    /// from its signature, and a local of each rep of `locals`.
    fn func_of_sig(&self, id: FuncId, frame: bool, locals: &[Rep], body: Vec<Stmt>) -> Func {
        let sig = self.funcs.borrow().get(id).clone();
        let params = sig.params.iter().map(|rep| (rep, false));
        let vars = params
            .chain(locals.iter().map(|rep| (rep, true)))
            .map(|(rep, hidden)| Var {
                rep: *rep,
                flagged: false,
                ordered: None,
                cell: None,
                hidden,
            })
            .collect();
        Func::new(frame, sig.params.len(), vars, sig.ret, body)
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

    /// Lowers the functions of the queue after the ones in `funcs`. The
    /// lowering of a function may declare another one, which goes to the
    /// end of the queue.
    /// A function that the compiler writes and has no code yet, as the
    /// function of a slot, keeps its place with an empty function until
    /// the code comes.
    fn lower_queue(&self, funcs: &mut Vec<Func>) -> Result<(), Error> {
        for (i, func) in funcs.iter_mut().enumerate() {
            if let Some(lowered) = self.lowered.borrow_mut().remove(&i) {
                *func = lowered;
            }
        }
        while funcs.len() < self.funcs.borrow().sigs.len() {
            let id = FuncId::new(funcs.len());
            let lowered = self.lowered.borrow_mut().remove(&id.index());
            let has_def = self.funcs.borrow().get(id).def.is_some();
            funcs.push(match lowered {
                Some(func) => func,
                None if has_def => self.func(id).0?,
                None => Func::new(false, 0, Vec::new(), Rep::None, Vec::new()),
            });
        }
        Ok(())
    }

    /// Makes the function that gives the `repr` of a `str` and of an object
    /// of each class in `classes`, which the `repr` of a uniform value
    /// calls, and returns the one of the `str`. A class whose `repr` needs
    /// the `repr` of a function gets none, and the `repr` of a uniform
    /// value stops the program for its object.
    fn uniform_reprs(&self, classes: std::ops::Range<usize>) -> Result<Option<FuncId>, Error> {
        for class in classes.map(ClassId::new) {
            if self.has_repr(class) {
                self.class_conversion(class, true);
            }
        }
        self.prelude_named("str", "repr_of")
    }

    /// The site of the instructions at `range`, in the code that the
    /// lowering is in.
    fn site(&self, range: TextRange) -> Site {
        if self.in_prelude() {
            self.context.raises.set(true);
            let frame = self
                .context
                .scope
                .borrow()
                .as_ref()
                .and_then(|scope| scope.frame);
            return match frame {
                Some(LibraryFrame {
                    call: Some((call, site)),
                    ..
                }) if range == call => site,
                Some(frame) => frame.site,
                None => Site::NONE,
            };
        }
        let (key, number) = self.site_key(range);
        if let Some(site) = self.known_sites.borrow().get(&key) {
            return *site;
        }
        let site = self.new_site(&key, number, "");
        self.known_sites.borrow_mut().insert(key, site);
        site
    }

    /// Runs `f`, where the frame of the code that the lowering is in comes
    /// with the frames `after` for the instruction at `range`, as the frames
    /// of the standard library between a call and the function that it runs.
    fn with_frames<T>(&self, range: TextRange, after: &str, f: impl FnOnce() -> T) -> T {
        let (key, number) = self.site_key(range);
        let site = self.new_site(&key, number, after);
        let known = self.known_sites.borrow_mut().insert(key.clone(), site);
        let value = f();
        let mut sites = self.known_sites.borrow_mut();
        match known {
            Some(known) => sites.insert(key, known),
            None => sites.remove(&key),
        };
        value
    }

    /// The file, the function and the range that CPython shows for the
    /// instructions at `range`, in the code that the lowering is in, with the
    /// number of the line.
    fn site_key(&self, range: TextRange) -> (SiteKey, usize) {
        let unit = self.context.unit.get();
        let range = unit.attr_ranges.get(&range).copied().unwrap_or(range);
        let number = traceback::line(&unit.lines, range);
        let (path, name, number) = match self.context.scope.borrow().as_ref() {
            None => (unit.path.to_owned(), "<module>".to_owned(), number),
            // The code of an example is a file of its own, as in the
            // `doctest` of CPython.
            Some(Scope {
                doctest:
                    Some(DoctestScope {
                        owner,
                        example: Some((index, first)),
                    }),
                ..
            }) => (
                format!("<doctest {owner}[{index}]>"),
                "<module>".to_owned(),
                number + 1 - first,
            ),
            Some(scope) => (unit.path.to_owned(), scope.name.clone(), number),
        };
        (SiteKey { path, name, range }, number)
    }

    /// A new site for `key`, which [`Self::site_key`] gives with `number`,
    /// whose frame comes with the frames `after`.
    fn new_site(&self, key: &SiteKey, number: usize, after: &str) -> Site {
        let SiteKey { path, name, range } = key;
        let text = traceback::frame(path, name, number, &self.context.unit.get().lines, *range);
        self.add_site(format!("{path}\n{name}"), number, text + after)
    }

    /// A new site for the instruction at `range` in the code of the module,
    /// whose frame comes with the frames `after`, as the frames of the
    /// standard library that a traceback shows after the frame of the
    /// module.
    fn site_with(&self, range: TextRange, after: &str) -> Site {
        let unit = self.context.unit.get();
        let number = traceback::line(&unit.lines, range);
        let text = traceback::frame(unit.path, "<module>", number, &unit.lines, range);
        self.add_site(format!("{}\n<module>", unit.path), number, text + after)
    }

    /// A new site with the frame `text`, at the line `number` of the file
    /// and the function that `name` gives.
    fn add_site(&self, name: String, number: usize, text: String) -> Site {
        let mut lines = self.lines.borrow_mut();
        let count = u32::try_from(lines.len()).expect("fewer than 2^32 lines");
        let line = *lines.entry((name, number)).or_insert(count);
        let mut sites = self.sites.borrow_mut();
        sites.push(SiteFrame { text, line });
        Site::new(sites.len() - 1)
    }
}

/// The file, the function and the range of a site.
#[derive(Clone, PartialEq, Eq, Hash)]
struct SiteKey {
    path: String,
    name: String,
    range: TextRange,
}

/// The kind of a parameter of a `def`, in the order of the checker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ParamKind {
    PositionalOnly,
    Positional,
    Args,
    KeywordOnly,
    Kwargs,
}

/// A parameter of a `def` together with its kind.
#[derive(Debug, Clone, Copy)]
struct Param<'a> {
    kind: ParamKind,
    param: ast::AnyParameterRef<'a>,
}

impl ParamKind {
    /// Returns `true` if an argument by place goes to a parameter of the
    /// kind, and not to `*args`, `false` otherwise.
    fn takes_position(self) -> bool {
        matches!(self, ParamKind::PositionalOnly | ParamKind::Positional)
    }

    /// Returns `true` if an argument by name goes to a parameter of the
    /// kind, and not to `**kwargs`, `false` otherwise.
    fn takes_name(self) -> bool {
        matches!(self, ParamKind::Positional | ParamKind::KeywordOnly)
    }

    /// Returns `true` if a parameter of the kind takes the arguments that
    /// bind to no other parameter, as `*args` and `**kwargs` do, `false`
    /// otherwise.
    fn gathers(self) -> bool {
        matches!(self, ParamKind::Args | ParamKind::Kwargs)
    }

    /// What the checker writes before the name of a parameter of the kind
    /// in the bindings of a call.
    fn prefix(self) -> &'static str {
        match self {
            ParamKind::Args => "*",
            ParamKind::Kwargs => "**",
            ParamKind::PositionalOnly | ParamKind::Positional | ParamKind::KeywordOnly => "",
        }
    }
}

impl<'a> Param<'a> {
    fn name(self) -> &'a ast::Identifier {
        self.param.name()
    }

    fn default(self) -> Option<&'a ast::Expr> {
        self.param.default()
    }
}

impl Ranged for Param<'_> {
    fn range(&self) -> TextRange {
        self.param.range()
    }
}

/// Refuses a type parameter that stands for many types.
fn check_type_params(params: Option<&ast::TypeParams>) -> Result<(), Error> {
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
fn params_of<'a>(def: &'a ast::StmtFunctionDef) -> impl Iterator<Item = Param<'a>> {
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
fn func_params(def: &ast::StmtFunctionDef, classmethod: bool) -> impl Iterator<Item = Param<'_>> {
    params_of(def).skip(usize::from(classmethod))
}

/// The parameter that `arg`, the argument at `i` of a call in the order of
/// the source, binds to, where `rest` and `keywords` are the parameters of
/// `*args` and `**kwargs`, and `named` finds the parameter that takes a
/// name. `None` for a `*xs`, a `**d`, or an argument without a parameter.
fn bound_param(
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
fn fill(param: Param, rep: Rep, vars: &mut Vars) -> Fill {
    match (param.kind, param.default()) {
        (ParamKind::Args, _) => Fill::Rest,
        (ParamKind::Kwargs, _) => Fill::Keywords,
        (_, Some(_)) => Fill::Default(vars.add_unnamed(rep)),
        (_, None) => Fill::Required,
    }
}

/// The most parameters that a wasm engine accepts in a function.
const MAX_PARAMS: usize = 1000;

/// Checks that a function with `count` parameters may be a value, whose
/// code takes the value as one more parameter.
fn check_value_params(node: &impl Ranged, count: usize) -> Result<(), Error> {
    if count < MAX_PARAMS {
        return Ok(());
    }
    let what = "a function with more than 999 parameters as a value";
    Err(unsupported(node, what))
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

/// The assignments of `None`, by the name of the variable and the value.
type Nones<'a> = Vec<(&'a str, &'a ast::Expr)>;

/// The bindings of the body of each `def` of `defs` and of the bodies of
/// `classes`, and of each `def` inside them, directly or not. A `global` of
/// any of them names a variable of the module.
fn bindings_within<'a>(
    defs: &[&'a ast::StmtFunctionDef],
    classes: &[&'a ast::StmtClassDef],
) -> Vec<Bindings<'a>> {
    let methods = (classes.iter())
        .flat_map(|class| (class.body.iter()).filter_map(ast::Stmt::as_function_def_stmt));
    let mut pending: Vec<_> = defs.iter().copied().chain(methods).collect();
    let mut all = Vec::new();
    while let Some(def) = pending.pop() {
        let bindings = Bindings::of(&def.body);
        pending.extend(&bindings.defs);
        all.push(bindings);
    }
    all
}

/// Returns `true` if `def`, in the file of `model`, is an `Enum`, `false`
/// otherwise. A class without bases is not one, which saves the checker a
/// look at most classes of the prelude.
pub(super) fn is_enum_def(model: &SemanticModel, def: &ast::StmtClassDef) -> bool {
    !def.bases().is_empty()
        && class_info(model, def).is_some_and(|info| info.enum_members.is_some())
}

/// Refuses a variable `self` of a union or of a class, for which a
/// parameter goes by [`Lowering::check_self_param`]. The suggestion of a
/// `NameError` looks for an attribute in the value of `self`, and the
/// compiler knows the attributes of each builtin rep but not which one a
/// union holds, nor the attributes of a class.
fn check_self(name: &str, rep: Rep, node: &impl Ranged) -> Result<(), Error> {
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
        Rep::Int | Rep::Float | Rep::Bool | Rep::Str | Rep::None => Ok(()),
    }
}

/// The read of a variable that [`Lowering::hold`] gives.
fn read((place, rep): (Place, Rep)) -> Expr {
    Expr::Load {
        place,
        rep,
        check: None,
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

/// The value of `held`.
pub(super) fn read_held(held: Held) -> Expr {
    held.map_or(Expr::None, read)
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
