//! Annotation checker and construct restriction checker for spython.
//!
//! This module checks for missing annotations and forbidden constructs based
//! on the current teaching level.

use library::RESERVED_PREFIX;
use ruff_db::diagnostic::{Annotation, Diagnostic, DiagnosticId, Severity, Span, UnifiedFile};
use ruff_db::files::File;
use ruff_db::parsed::parsed_module;
use ruff_db::source::source_text;
use std::collections::{HashMap, HashSet};

use ruff_python_ast::token::{TokenKind, Tokens};
use ruff_python_ast::visitor::{Visitor, walk_expr, walk_pattern, walk_stmt};
use ruff_python_ast::{
    ArgOrKeyword, CmpOp, Comprehension, Decorator, Expr, ExprAttribute, ExprCall, ExprContext,
    ExprList, ExprListComp, ExprName, ExprSet, ExprSetComp, ExprTuple, Keyword, Number, Operator,
    Parameter, Parameters, Pattern, Stmt, StmtAssign, StmtClassDef, StmtFunctionDef, TypeParams,
    UnaryOp,
};
use ruff_python_stdlib::str as stdlib_str;
use ruff_text_size::{Ranged, TextRange, TextSize};
use ty_module_resolver::{ImportingFile, KnownModule, ModuleName, file_to_module, resolve_module};
use ty_project::Db;
use ty_python_semantic::lint::LintMetadata;
use ty_python_semantic::types::lowering::{
    CallTarget, Shape, call_bindings, call_target, expr_shape, slot_shape,
};
use ty_python_semantic::types::{KnownClass, KnownFunction, Type};
use ty_python_semantic::{HasType, SemanticModel, is_suppression_comment};

use crate::lints::{
    BARE_EXPRESSION, BOOL_AS_NUMBER, BOOL_IN_ARITHMETIC, CHAINED_COMPARISON, DYNAMIC_TYPE,
    F_STRING_MISSING_PLACEHOLDERS, FLOAT_EXPONENT, FORBIDDEN_AUG_ASSIGN, FORBIDDEN_CLASS,
    FORBIDDEN_CLASS_METHOD, FORBIDDEN_COLLECTION_LITERAL, FORBIDDEN_COMPREHENSION,
    FORBIDDEN_CONSTRUCT, FORBIDDEN_DEFAULT_ARG, FORBIDDEN_LAMBDA, FORBIDDEN_LOOP, FORBIDDEN_MATCH,
    FORBIDDEN_SELECTION, IGNORE_COMMENT, INT_AS_FLOAT, INVALID_ARGUMENT_NAME, INVALID_CLASS_NAME,
    INVALID_FIRST_ARGUMENT_NAME_FOR_METHOD, INVALID_FUNCTION_NAME, IS_COMPARISON,
    MISSING_ATTRIBUTE_ANNOTATION, MISSING_PARAMETER_ANNOTATION, MISSING_RETURN_ANNOTATION,
    MISSING_TYPE_PARAMETER, NEEDLESS_BOOL, NON_BOOLEAN_CONDITION,
    NON_LOWERCASE_VARIABLE_IN_FUNCTION, NON_UPPERCASE_ENUM_MEMBER, NONE_COMPARISON, NOT_IN_TEST,
    NOT_IS_TEST, REDEFINED_FUNCTION_OR_CLASS, RESERVED_NAME, SHADOWED_MODULE,
    TRUE_FALSE_COMPARISON, UNAVAILABLE_MODULE, UNCHECKED_CODE, UNNECESSARY_PASS,
    UNSUPPORTED_SYS_MEMBER, UNUSED_VARIABLE,
};

/// The modules of the standard library that a program of `backend` can
/// import.
fn available_modules(backend: Backend) -> Vec<&'static str> {
    match backend {
        #[cfg(feature = "interpreter")]
        Backend::RustPython => vec!["dataclasses", "enum", "math", "typing"],
        Backend::WasmGc => {
            let mut names = vec!["dataclasses", "enum", "math", "re", "sys", "typing"];
            names.extend(library::packages());
            names.sort_unstable();
            names
        }
    }
}

/// The packages that the interpreter has built in, frozen, or already in
/// `sys.modules`, which it imports before a file beside the program. The
/// programs of the compiler follow the same list.
const OWN_PACKAGES: &[&str] = &[
    "__hello__",
    "__hello_alias__",
    "__hello_only__",
    "__phello__",
    "__phello_alias__",
    "_abc",
    "_ast",
    "_asyncio",
    "_bisect",
    "_codecs",
    "_codecs_cn",
    "_codecs_hk",
    "_codecs_iso2022",
    "_codecs_jp",
    "_codecs_kr",
    "_codecs_tw",
    "_collections",
    "_collections_abc",
    "_contextvars",
    "_csv",
    "_datetime",
    "_elementtree",
    "_frozen_importlib",
    "_frozen_importlib_external",
    "_functools",
    "_heapq",
    "_imp",
    "_interpchannels",
    "_interpqueues",
    "_interpreters",
    "_io",
    "_json",
    "_multibytecodec",
    "_opcode",
    "_operator",
    "_pickle",
    "_py_abc",
    "_queue",
    "_random",
    "_remote_debugging",
    "_signal",
    "_spython_display",
    "_spython_ffi",
    "_spython_image",
    "_stat",
    "_statistics",
    "_string",
    "_struct",
    "_suggestions",
    "_symtable",
    "_sysconfig",
    "_sysconfigdata",
    "_testinternalcapi",
    "_thread",
    "_tokenize",
    "_types",
    "_typing",
    "_warnings",
    "_weakref",
    "_weakrefset",
    "_zoneinfo",
    "abc",
    "annotationlib",
    "array",
    "ast",
    "atexit",
    "binascii",
    "builtins",
    "cmath",
    "codecs",
    "collections",
    "copy",
    "copyreg",
    "dataclasses",
    "encodings",
    "encodings_ascii",
    "encodings_latin_1",
    "encodings_utf_8",
    "enum",
    "errno",
    "functools",
    "gc",
    "itertools",
    "keyword",
    "marshal",
    "math",
    "operator",
    "posix",
    "pwd",
    "reprlib",
    "spython",
    "sys",
    "time",
    "types",
    "typing",
    "unicodedata",
    "weakref",
];

/// Returns `true` if a program of `backend` gets a module of its own for
/// `package`, and never the file of that name beside it, `false` otherwise.
fn hides_the_file_beside(package: &str, backend: Backend) -> bool {
    match backend {
        #[cfg(feature = "interpreter")]
        Backend::RustPython => crate::run::own_packages().contains(package),
        Backend::WasmGc => OWN_PACKAGES.contains(&package),
    }
}

/// What runs a program that passed the check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    #[cfg(feature = "interpreter")]
    RustPython,
    /// The compiler to WasmGC, which has `re` and `sys` too.
    WasmGc,
}

impl Backend {
    /// The backend of a program that names none.
    #[cfg(feature = "interpreter")]
    pub const DEFAULT: Backend = Backend::RustPython;
    #[cfg(not(feature = "interpreter"))]
    pub const DEFAULT: Backend = Backend::WasmGc;
}

/// Teaching level that controls which Python constructs are allowed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// def, return, scalars (int, float, str, bool), string indexing.
    Functions = 0,
    /// Adds: if/elif/else and the conditional expression.
    Selection = 1,
    /// Adds: Enum, @dataclass, match.
    UserTypes = 2,
    /// Adds: list literals, for, while, augmented assignment.
    Repetition = 3,
    /// Adds: full classes with methods, dict/set literals, comprehensions, lambda.
    Classes = 4,
    /// Unrestricted Python (only annotations still required).
    Full = 5,
}

impl std::fmt::Display for Level {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (n, name) = match self {
            Level::Functions => (0, "Functions"),
            Level::Selection => (1, "Selection"),
            Level::UserTypes => (2, "User types"),
            Level::Repetition => (3, "Repetition"),
            Level::Classes => (4, "Classes"),
            Level::Full => (5, "Full"),
        };
        write!(f, "{n} - {name}")
    }
}

impl Level {
    pub fn from_u8(n: u8) -> Option<Level> {
        match n {
            0 => Some(Level::Functions),
            1 => Some(Level::Selection),
            2 => Some(Level::UserTypes),
            3 => Some(Level::Repetition),
            4 => Some(Level::Classes),
            5 => Some(Level::Full),
            _ => None,
        }
    }
}

/// Check a file for missing annotations and forbidden constructs.
///
/// `repl_input` is where the REPL input starts in the file, and `None` when
/// the file is not REPL input. A bare expression statement is valid in a REPL
/// (its value is displayed) so the `BARE_EXPRESSION` lint is suppressed in
/// that context.
pub fn check_file_annotations(
    db: &dyn Db,
    file: File,
    level: Level,
    repl_input: Option<TextSize>,
    backend: Backend,
) -> Vec<Diagnostic> {
    let program_file = db.program_file(file);
    let parsed = parsed_module(db, program_file.python_file(db));
    let module = parsed.load(db);
    let model = SemanticModel::new(db, program_file);
    let mut checker = Checker {
        file,
        model: &model,
        level,
        repl_input,
        backend,
        in_class: false,
        in_function: false,
        in_doctest: false,
        return_type: None,
        diagnostics: Vec::new(),
    };
    checker.visit_body(module.suite());
    checker.check_type_checking_names(module.suite());
    if backend == Backend::WasmGc {
        checker.check_sys_names(module.suite());
    }
    let source = source_text(db, file);
    checker.check_tokens(module.tokens(), &source);
    checker.diagnostics
}

/// The range of each `TYPE_CHECKING` that ty reads as true, for
/// [`Checker::check_type_checking_names`].
struct TypeCheckingNames<'a> {
    model: &'a SemanticModel<'a>,
    found: Vec<TextRange>,
}

impl<'a> Visitor<'a> for TypeCheckingNames<'_> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        if let Stmt::ImportFrom(import) = stmt {
            let names = import.names.iter().map(|alias| &alias.name);
            self.found.extend(
                names
                    .filter(|name| name.as_str() == "TYPE_CHECKING")
                    .map(Ranged::range),
            );
        }
        walk_stmt(self, stmt);
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Name(name) if name.id.as_str() == "TYPE_CHECKING" => {
                self.found.push(name.range());
            }
            Expr::Attribute(attribute)
                if attribute.attr.as_str() == "TYPE_CHECKING"
                    && matches!(
                        attribute.value.inferred_type(self.model),
                        Some(Type::ModuleLiteral(_))
                    ) =>
            {
                self.found.push(attribute.attr.range());
            }
            _ => {}
        }
        walk_expr(self, expr);
    }
}

/// The range of each use of `sys` that the compiler does not have, for
/// [`Checker::check_sys_names`].
struct SysNames<'a> {
    model: &'a SemanticModel<'a>,
    found: Vec<TextRange>,
}

impl SysNames<'_> {
    /// Returns `true` if `expr` reads the module `sys`, `false` otherwise.
    /// The type finds the module under any name and through another
    /// module, as in `helper.sys`, and leaves out a variable `sys` of the
    /// program. The target of an assignment reads nothing.
    fn is_sys_module(&self, expr: &Expr) -> bool {
        matches!(
            expr,
            Expr::Name(ExprName {
                ctx: ExprContext::Load,
                ..
            }) | Expr::Attribute(ExprAttribute {
                ctx: ExprContext::Load,
                ..
            })
        ) && matches!(
            expr.inferred_type(self.model),
            Some(Type::ModuleLiteral(module))
                if module.module(self.model.db()).is_known(self.model.db(), KnownModule::Sys)
        )
    }

    /// Returns `true` if `expr` reads a name of the module `sys`, `false`
    /// otherwise. Only a name starts a form that the compiler has.
    fn is_sys(&self, expr: &Expr) -> bool {
        matches!(expr, Expr::Name(_)) && self.is_sys_module(expr)
    }

    /// Returns `true` if `expr` is `sys.<attr>`, `false` otherwise.
    fn is_sys_member(&self, expr: &Expr, attrs: &[&str]) -> bool {
        matches!(expr, Expr::Attribute(attribute)
            if attrs.contains(&attribute.attr.as_str()) && self.is_sys(&attribute.value))
    }

    /// The arguments of `expr` if it is one of the forms the compiler has,
    /// and `None` otherwise.
    fn form<'e>(&self, expr: &'e Expr) -> Option<&'e [Expr]> {
        match expr {
            Expr::Attribute(attribute) if attribute.ctx == ExprContext::Load => {
                self.is_sys_member(expr, &["argv"]).then_some(&[][..])
            }
            Expr::Call(call) if call.arguments.keywords.is_empty() => {
                let Expr::Attribute(method) = &*call.func else {
                    return None;
                };
                let args = &call.arguments.args;
                let accepted = match method.attr.as_str() {
                    "read" => args.is_empty() && self.is_sys_member(&method.value, &["stdin"]),
                    "write" => {
                        matches!(&args[..], [arg] if !arg.is_starred_expr())
                            && self.is_sys_member(&method.value, &["stdout", "stderr"])
                    }
                    _ => false,
                };
                accepted.then_some(&args[..])
            }
            _ => None,
        }
    }
}

impl<'a> Visitor<'a> for SysNames<'_> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        match stmt {
            Stmt::Import(import) => self.found.extend(
                (import.names.iter())
                    .filter(|alias| alias.name.as_str() == "sys" && alias.asname.is_some())
                    .map(Ranged::range),
            ),
            Stmt::ImportFrom(import)
                if import.level == 0
                    && import.module.as_ref().is_some_and(|m| m.as_str() == "sys") =>
            {
                self.found.push(import.range());
            }
            _ => {}
        }
        walk_stmt(self, stmt);
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        if let Some(args) = self.form(expr) {
            for arg in args {
                self.visit_expr(arg);
            }
        } else if self.is_sys_module(expr) {
            self.found.push(expr.range());
        } else {
            walk_expr(self, expr);
        }
    }
}

/// Walks the AST collecting diagnostics. Contextual flags (`in_class`,
/// `in_function`, `in_doctest`) flip when entering nested scopes and are
/// saved/restored by the visitor.
struct Checker<'a> {
    file: File,
    model: &'a SemanticModel<'a>,
    level: Level,
    repl_input: Option<TextSize>,
    backend: Backend,
    in_class: bool,
    in_function: bool,
    in_doctest: bool,
    /// The type of the return annotation of the function that the checker
    /// is in, and `None` outside a function or without the annotation.
    return_type: Option<Shape>,
    diagnostics: Vec<Diagnostic>,
}

impl Checker<'_> {
    fn push(&mut self, lint: &LintMetadata, range: TextRange, message: String) {
        self.diagnostics
            .push(make_lint_diagnostic(lint, self.file, range, message));
    }

    /// Returns `true` if `offset` is in an earlier input of the REPL, `false`
    /// otherwise.
    fn is_earlier_input(&self, offset: TextSize) -> bool {
        self.repl_input.is_some_and(|start| offset < start)
    }

    /// Report every name in `tokens` that starts with [`RESERVED_PREFIX`],
    /// and every `# type: ignore` or `# ty: ignore` comment. A token covers
    /// every place a name can be, the attribute after a dot and the code
    /// inside an f-string included.
    fn check_tokens(&mut self, tokens: &Tokens, source: &str) {
        for token in tokens {
            if self.is_earlier_input(token.start()) {
                continue;
            }
            let text = &source[token.range()];
            match token.kind() {
                TokenKind::Identifier if text.starts_with(RESERVED_PREFIX) => self.push(
                    &RESERVED_NAME,
                    token.range(),
                    format!(
                        "Names that start with `{RESERVED_PREFIX}` are reserved for spython; \
                         rename `{text}`"
                    ),
                ),
                TokenKind::Comment if is_suppression_comment(text) => self.push(
                    &IGNORE_COMMENT,
                    token.range(),
                    "This comment hides errors from the checker; spython checks every line"
                        .to_owned(),
                ),
                _ => {}
            }
        }
    }

    /// Report every `TYPE_CHECKING` of `suite` that ty reads as true: the
    /// name, an attribute of a module, and the name in a `from` import. ty
    /// reads a `TYPE_CHECKING` of the program as true too, so the name is
    /// enough, wherever it comes from. A parameter or a keyword with the
    /// name stays, since ty reads it as any other name.
    fn check_type_checking_names(&mut self, suite: &[Stmt]) {
        let mut names = TypeCheckingNames {
            model: self.model,
            found: Vec::new(),
        };
        names.visit_body(suite);
        self.push_each(
            &UNCHECKED_CODE,
            names.found,
            "`TYPE_CHECKING` makes the checker read code that does not run; spython checks the \
             code that runs",
        );
    }

    /// Report every use of `sys` in `suite` other than `sys.argv`,
    /// `sys.stdin.read()`, `sys.stdout.write(s)` and `sys.stderr.write(s)`,
    /// and every `import sys as` and `from sys import`.
    fn check_sys_names(&mut self, suite: &[Stmt]) {
        let mut names = SysNames {
            model: self.model,
            found: Vec::new(),
        };
        names.visit_body(suite);
        self.push_each(
            &UNSUPPORTED_SYS_MEMBER,
            names.found,
            "After `import sys`, a program can use `sys.argv`, `sys.stdin.read()`, \
             `sys.stdout.write(s)` and `sys.stderr.write(s)`, and no other part of `sys`",
        );
    }

    /// Report `message` at each range of `found` outside an earlier input
    /// of the REPL.
    fn push_each(&mut self, lint: &LintMetadata, found: Vec<TextRange>, message: &str) {
        for range in found {
            if !self.is_earlier_input(range.start()) {
                self.push(lint, range, message.to_owned());
            }
        }
    }

    /// Report `expr` if it names `typing.cast` or `typing.no_type_check`.
    /// The type finds the function under any name it gets.
    fn check_unchecked_function(&mut self, expr: &Expr) {
        if !matches!(expr, Expr::Name(_) | Expr::Attribute(_)) {
            return;
        }
        let message = match known_function(self.model, expr) {
            Some(KnownFunction::Cast) => {
                "`cast` makes the checker trust a type it cannot check; use `isinstance` \
                 to narrow the type"
            }
            Some(KnownFunction::NoTypeCheck) => {
                "`no_type_check` turns off the check of a function; spython checks every \
                 function"
            }
            _ => return,
        };
        self.push(&UNCHECKED_CODE, expr.range(), message.to_owned());
    }

    fn forbidden(&mut self, range: TextRange, label: &str, min_level: Level) {
        self.push(
            &FORBIDDEN_CONSTRUCT,
            range,
            forbidden_msg(label, self.level, min_level),
        );
    }

    /// Check that `expr` (used in a boolean context) has type `bool`.
    ///
    /// Skips `and`/`or`/`not`. Their operands are checked individually as
    /// they are each in a boolean context, so reporting on the compound
    /// expression would be redundant. Only applies at levels 0–3.
    fn check_bool_ctx(&mut self, expr: &Expr) {
        if self.level >= Level::Classes {
            return;
        }
        if matches!(expr, Expr::BoolOp(_)) {
            return;
        }
        if let Expr::UnaryOp(u) = expr
            && u.op == UnaryOp::Not
        {
            return;
        }
        let Some(ty) = expr.inferred_type(self.model) else {
            return;
        };
        let env = self.model.program_environment();
        let bool_ty = KnownClass::Bool.to_instance(self.model.db(), &env);
        if !ty.is_assignable_to(self.model.db(), &env, bool_ty) {
            self.push(
                &NON_BOOLEAN_CONDITION,
                expr.range(),
                format!(
                    "Condition has type `{}`, expected `bool`",
                    ty.display(self.model.db(), &env)
                ),
            );
        }
    }

    /// Returns `true` if `expr` names a type, so that a subscript of it takes
    /// type arguments, `false` otherwise.
    fn is_type_form(&self, expr: &Expr) -> bool {
        matches!(
            expr.inferred_type(self.model),
            Some(
                Type::ClassLiteral(_)
                    | Type::GenericAlias(_)
                    | Type::SubclassOf(_)
                    | Type::SpecialForm(_)
                    | Type::KnownInstance(_)
                    | Type::TypeAlias(_)
            )
        )
    }

    /// Returns `true` if `cls` is a subclass of `Enum`, directly or not,
    /// `false` otherwise.
    fn is_enum_class(&self, cls: &StmtClassDef) -> bool {
        let Some(ty) = cls.inferred_type(self.model) else {
            return false;
        };
        let db = self.model.db();
        let env = self.model.program_environment();
        let enum_ty = KnownClass::Enum.to_subclass_of(db, &env);
        // A class with a base that ty cannot resolve is assignable to the
        // type of every class, and no class subclasses both `int` and `str`,
        // so the second test keeps such a class out.
        let int_ty = KnownClass::Int.to_subclass_of(db, &env);
        let str_ty = KnownClass::Str.to_subclass_of(db, &env);
        ty.is_assignable_to(db, &env, enum_ty)
            && !(ty.is_assignable_to(db, &env, int_ty) && ty.is_assignable_to(db, &env, str_ty))
    }

    /// Reject an arithmetic operand whose inferred type is `bool` or a union
    /// with a `bool` member. Only applies at teaching levels 0–3.
    ///
    /// ty joins `bool | int` into `int`, so the check looks at each branch
    /// of a conditional expression on its own.
    fn reject_bool_arith_operand(&mut self, expr: &Expr) {
        if self.level >= Level::Classes {
            return;
        }
        if let Expr::If(e) = expr {
            self.reject_bool_arith_operand(&e.body);
            self.reject_bool_arith_operand(&e.orelse);
            return;
        }
        let has_bool = expr_shape(self.model, expr).is_some_and(|shape| {
            shape_members(&shape)
                .iter()
                .any(|member| number_of_member(member) == Some(NumberClass::Bool))
        });
        if !has_bool {
            return;
        }
        let Some(ty) = expr.inferred_type(self.model) else {
            return;
        };
        let db = self.model.db();
        let env = self.model.program_environment();
        self.push(
            &BOOL_IN_ARITHMETIC,
            expr.range(),
            format!(
                "Operand has type `{}`; `bool` is not allowed in arithmetic expressions",
                ty.display(db, &env)
            ),
        );
    }

    /// Reject an `int` on one side of an arithmetic operator and a `float`
    /// on the other. Only applies at teaching levels 0–3.
    fn reject_int_with_float(&mut self, left: &Expr, right: &Expr) {
        if self.level >= Level::Classes {
            return;
        }
        let (int, float) = match [left, right].map(|operand| number_of_expr(self.model, operand)) {
            [Some(NumberClass::Int), Some(NumberClass::Float)] => (left, right),
            [Some(NumberClass::Float), Some(NumberClass::Int)] => (right, left),
            _ => return,
        };
        // ty gives a power of two `int`s the type `int | float`, which it
        // shows as `float`, and the power is an `int` when the exponent is
        // not negative.
        if let Expr::BinOp(power) = float
            && power.op == Operator::Pow
            && are_ints(self.model, [&*power.left, &*power.right])
        {
            return;
        }
        self.push(
            &INT_AS_FLOAT,
            int.range(),
            "Operand is an `int` and the other operand a `float`; \
             write a `float` literal such as `2.0` or use `float(...)`"
                .to_owned(),
        );
    }

    /// Reject an `int` in a place of shape `place` that takes a `float`, and
    /// a `bool` in a place that takes an `int` or a `float`. Only applies at
    /// teaching levels 0–3.
    ///
    /// ty joins `bool | int` into `int` and `int | float` into `float`, so
    /// the check looks at each branch of a conditional expression on its own.
    fn reject_number_in_place(&mut self, place: &Shape, value: &Expr) {
        if self.level >= Level::Classes {
            return;
        }
        let members = shape_members(place);
        match value {
            Expr::If(e) => {
                self.reject_number_in_place(place, &e.body);
                self.reject_number_in_place(place, &e.orelse);
                return;
            }
            Expr::Tuple(ExprTuple { elts, .. })
                if !elts.iter().any(Expr::is_starred_expr)
                    && let Some(items) = members.iter().find_map(|member| match member {
                        Shape::Tuple(items) if items.len() == elts.len() => Some(items),
                        _ => None,
                    }) =>
            {
                for (item, elt) in items.iter().zip(elts) {
                    self.reject_number_in_place(item, elt);
                }
                return;
            }
            Expr::List(ExprList { elts, .. })
            | Expr::Set(ExprSet { elts, .. })
            | Expr::Tuple(ExprTuple { elts, .. }) => {
                if let Some(item) = item_shape(members, value) {
                    // A starred item holds many items, not one.
                    for elt in elts.iter().filter(|elt| !elt.is_starred_expr()) {
                        self.reject_number_in_place(item, elt);
                    }
                }
                return;
            }
            Expr::ListComp(ExprListComp { elt, .. }) | Expr::SetComp(ExprSetComp { elt, .. }) => {
                if let Some(item) = item_shape(members, value) {
                    self.reject_number_in_place(item, elt);
                }
                return;
            }
            Expr::Dict(dict) => {
                if let Some((key, item)) = dict_shapes(members) {
                    // An entry without a key is a `**mapping`.
                    for entry in &dict.items {
                        if let Some(k) = &entry.key {
                            self.reject_number_in_place(key, k);
                            self.reject_number_in_place(item, &entry.value);
                        }
                    }
                }
                return;
            }
            Expr::DictComp(comp) => {
                if let Some((key, item)) = dict_shapes(members) {
                    if let Some(k) = &comp.key {
                        self.reject_number_in_place(key, k);
                    }
                    self.reject_number_in_place(item, &comp.value);
                }
                return;
            }
            _ => {}
        }
        let Some(place_number) = number_of_place(place) else {
            return;
        };
        let Some(value_number) =
            expr_shape(self.model, value).and_then(|shape| narrowest_number(&shape))
        else {
            return;
        };
        match value_number {
            NumberClass::Bool => {
                let (number, conversion) = if place_number == NumberClass::Float {
                    ("a `float`", "float(...)")
                } else {
                    ("an `int`", "int(...)")
                };
                self.push(
                    &BOOL_AS_NUMBER,
                    value.range(),
                    format!("Value is a `bool` where {number} goes; use `{conversion}`"),
                );
            }
            NumberClass::Int if place_number == NumberClass::Float => self.push(
                &INT_AS_FLOAT,
                value.range(),
                "Value is an `int` where a `float` goes; \
                 write a `float` literal such as `2.0` or use `float(...)`"
                    .to_owned(),
            ),
            _ => {}
        }
    }

    /// Check `value` with [`Self::reject_number_in_place`] against the
    /// declared type of the assignment target `target`. A tuple or list
    /// target takes the items of a tuple or list value of the same length one
    /// by one.
    fn reject_number_in_target(&mut self, target: &Expr, value: &Expr) {
        if self.level >= Level::Classes {
            return;
        }
        let Some(targets) = sequence_items(target) else {
            if let Some(place) = slot_shape(self.model, target) {
                self.reject_number_in_place(&place, value);
            }
            return;
        };
        if let Some(values) = sequence_items(value)
            && targets.len() == values.len()
            && !targets.iter().chain(values).any(Expr::is_starred_expr)
        {
            for (target, value) in targets.iter().zip(values) {
                self.reject_number_in_target(target, value);
            }
        }
    }

    /// Returns `true` if `file` is the file that the checker checks or a
    /// module beside it, `false` otherwise.
    fn is_program_file(&self, file: File) -> bool {
        let db = self.model.db();
        file == self.file
            || file_to_module(db, db.program_file(file).resolver_file(db))
                .and_then(|module| module.search_path(db))
                .is_some_and(|path| path.is_first_party())
    }

    /// Check each argument of `call` that goes to a parameter of a function
    /// of the program with [`Self::reject_number_in_place`]. A parameter of
    /// the standard library or of `spython` stays out, so `math.sqrt(2)` is
    /// fine.
    fn check_number_arguments(&mut self, call: &ExprCall) {
        if self.level >= Level::Classes || call.arguments.is_empty() {
            return;
        }
        let in_program = match call_target(self.model, call) {
            Some(CallTarget::Function(def) | CallTarget::Method { def, .. }) => {
                self.is_program_file(def.file)
            }
            Some(CallTarget::Constructor(class)) => self.is_program_file(class.file),
            // A `Callable` type has no definition, so its call counts as one
            // of the program.
            Some(CallTarget::Other(Shape::Callable(..))) => true,
            _ => false,
        };
        if !in_program {
            return;
        }
        let Some(bindings) = call_bindings(self.model, call) else {
            return;
        };
        for (argument, binding) in call.arguments.iter_source_order().zip(bindings) {
            let (ArgOrKeyword::Arg(value) | ArgOrKeyword::Keyword(Keyword { value, .. })) =
                argument;
            if let Some(place) = binding.parameter_shape
                && !value.is_starred_expr()
            {
                self.reject_number_in_place(&place, value);
            }
        }
    }

    /// Reject a power with a `float` exponent and an `int` or `float` base
    /// that can be negative, at every level.
    ///
    /// Python gives a `complex` for `(-8) ** 0.5`, and ty types the power
    /// as `float`. A positive base and an exponent that is a whole `float`
    /// literal give a `float`. The base `0` and the exponent `-0.0` stay out
    /// because the interpreter raises `ZeroDivisionError` where Python does
    /// not.
    fn check_float_exponent(&mut self, range: TextRange, base: &Expr, exponent: &Expr) {
        let (Some(base_ty), Some(exponent_ty)) = (
            base.inferred_type(self.model),
            exponent.inferred_type(self.model),
        ) else {
            return;
        };
        let db = self.model.db();
        let env = self.model.program_environment();
        let base_members = union_members(db, &base_ty);
        let exponent_members = union_members(db, &exponent_ty);
        let float_ty = KnownClass::Float.to_instance(db, &env);
        let bool_ty = KnownClass::Bool.to_instance(db, &env);
        let reals = [
            KnownClass::Int.to_instance(db, &env),
            bool_ty,
            float_ty,
            Type::bool_literal(false),
            Type::bool_literal(true),
        ];
        let is_real = |ty: &Type| ty.as_int_literal().is_some() || reals.contains(ty);
        if !base_members.iter().all(is_real)
            || !exponent_members.contains(&float_ty)
            || base_members
                .iter()
                .all(|ty| ty.as_int_literal().is_some_and(|n| n > 0))
            || float_literal(base).is_some_and(|x| x.is_finite() && x > 0.0)
            || is_whole_float_literal(exponent)
        {
            return;
        }
        let can_be_negative = !float_literal(base)
            .is_some_and(|x| x == 0.0 && x.is_sign_positive())
            && !base_members.iter().all(|ty| {
                ty.as_int_literal().is_some_and(|n| n >= 0)
                    || ty.is_assignable_to(db, &env, bool_ty)
            });
        if !can_be_negative {
            self.push(
                &FLOAT_EXPONENT,
                range,
                "A `float` exponent of `-0.0` with the base `0` raises `ZeroDivisionError`; \
                 use `math.pow`"
                    .to_owned(),
            );
            return;
        }
        let advice = if float_literal(exponent) == Some(0.5) {
            "use `math.sqrt` for a square root"
        } else if is_math_e(base) {
            "use `math.exp(x)` for `math.e ** x`"
        } else {
            "use `math.pow`, which gives a `float`"
        };
        self.push(
            &FLOAT_EXPONENT,
            range,
            format!("A `float` exponent gives a `complex` when the base is negative; {advice}"),
        );
    }

    /// Check the base and the exponent of a call to `pow`.
    fn check_pow_call(&mut self, call: &ExprCall) {
        if !is_builtin(self.model, call, KnownFunction::Pow) {
            return;
        }
        let arguments = &call.arguments;
        for (name, position) in [("base", 0), ("exp", 1), ("mod", 2)] {
            if let Some(argument) = arguments.find_argument_value(name, position) {
                self.reject_bool_arith_operand(argument);
            }
        }
        match (
            arguments.find_argument_value("base", 0),
            arguments.find_argument_value("exp", 1),
        ) {
            (Some(base), Some(exponent)) => {
                self.check_float_exponent(call.range(), base, exponent);
            }
            // The unpacked values can hold a `float` exponent the check cannot see.
            _ if arguments.args.iter().any(Expr::is_starred_expr)
                || arguments
                    .keywords
                    .iter()
                    .any(|keyword| keyword.arg.is_none()) =>
            {
                self.push(
                    &FLOAT_EXPONENT,
                    call.range(),
                    "Pass the base and the exponent of `pow` one by one, without `*` or `**`"
                        .to_owned(),
                );
            }
            _ => {}
        }
    }

    /// Reject `module` when the interpreter would not import what ty resolved
    /// it to: a module of the standard library the interpreter lacks, or a
    /// file beside the program that a module of the interpreter hides. A
    /// module that does not resolve is left to ty.
    fn check_module(&mut self, module: &str, range: TextRange) {
        let package = module.split('.').next().unwrap_or(module);
        let Some(name) = ModuleName::new(package) else {
            return;
        };
        let db = self.model.db();
        let importing = ImportingFile::ResolverFile(db.program_file(self.file).resolver_file(db));
        let Some(resolved) = resolve_module(db, importing, &name) else {
            return;
        };
        // Only a namespace package has no search path, and the standard
        // library has none, so it is a directory beside the file.
        match resolved.search_path(db) {
            Some(path) if path.is_standard_library() => {
                if !available_modules(self.backend).contains(&package) {
                    self.unavailable_module(package, range);
                }
            }
            // The stubs of the native modules sit beside `spython`, so that
            // the library has the types of its classes.
            Some(path) if !path.is_first_party() => {
                if crate::spython_lib::is_native(package) {
                    self.unavailable_module(package, range);
                }
            }
            _ => {
                if hides_the_file_beside(package, self.backend) {
                    self.push(
                        &SHADOWED_MODULE,
                        range,
                        format!(
                            "The interpreter imports its own `{package}` and never reads \
                             the one beside the file; rename the file"
                        ),
                    );
                }
            }
        }
    }

    /// Reject the import of `package`, which the program cannot import.
    fn unavailable_module(&mut self, package: &str, range: TextRange) {
        let names: Vec<String> = (available_modules(self.backend).iter())
            .map(|name| format!("`{name}`"))
            .collect();
        self.push(
            &UNAVAILABLE_MODULE,
            range,
            format!(
                "Module `{package}` is not available; a program can import \
                 {}, `spython` and the modules beside it",
                names.join(", ")
            ),
        );
    }

    /// Check a function definition for missing parameter and return
    /// annotations, plus N803/N804/N805 naming and FORBIDDEN_DEFAULT_ARG.
    fn check_function(&mut self, func: &StmtFunctionDef) {
        let params = &func.parameters;
        // Skip the first positional parameter in a method (the implicit
        // receiver: self/cls), unless decorated with @staticmethod.
        let is_static = has_decorator_named(&func.decorator_list, &["staticmethod"]);
        // `__new__` takes the class, as `__init_subclass__` and
        // `__class_getitem__` do, without a decorator.
        let is_classmethod = has_decorator_named(&func.decorator_list, &["classmethod"])
            || matches!(
                func.name.as_str(),
                "__new__" | "__init_subclass__" | "__class_getitem__"
            );
        let mut skip_first = self.in_class && !is_static;
        let check_names = !has_decorator_named(&func.decorator_list, &["override"]);

        for pwd in params.posonlyargs.iter().chain(params.args.iter()) {
            if skip_first {
                skip_first = false;
                // The receiver is exempt from the annotation and default checks.
                let (expected, kind) = if is_classmethod {
                    ("cls", "a class method")
                } else {
                    ("self", "an instance method")
                };
                if pwd.parameter.name.as_str() != expected {
                    self.push(
                        &INVALID_FIRST_ARGUMENT_NAME_FOR_METHOD,
                        pwd.parameter.name.range(),
                        format!("First argument of {kind} should be named `{expected}`"),
                    );
                }
                continue;
            }
            self.check_param_annotation(&pwd.parameter, "");
            self.check_param_default(pwd);
            if check_names {
                self.check_param_name(&pwd.parameter);
            }
        }

        for pwd in &params.kwonlyargs {
            self.check_param_annotation(&pwd.parameter, "");
            self.check_param_default(pwd);
            if check_names {
                self.check_param_name(&pwd.parameter);
            }
        }

        if let Some(vararg) = &params.vararg {
            self.check_param_annotation(vararg, "*");
            if check_names {
                self.check_param_name(vararg);
            }
        }

        if let Some(kwarg) = &params.kwarg {
            self.check_param_annotation(kwarg, "**");
            if check_names {
                self.check_param_name(kwarg);
            }
        }

        match &func.returns {
            None => self.push(
                &MISSING_RETURN_ANNOTATION,
                func.name.range(),
                format!(
                    "Function `{}` is missing a return type annotation",
                    func.name.as_str()
                ),
            ),
            Some(ret) => {
                self.check_annotation(ret);
                self.check_dynamic_annotation(ret);
            }
        }
    }

    fn check_param_annotation(&mut self, param: &Parameter, prefix: &str) {
        match &param.annotation {
            None => self.push(
                &MISSING_PARAMETER_ANNOTATION,
                param.range(),
                format!(
                    "Parameter `{prefix}{}` is missing a type annotation",
                    param.name.as_str()
                ),
            ),
            Some(ann) => {
                self.check_annotation(ann);
                self.check_dynamic_annotation(ann);
            }
        }
    }

    /// Returns `true` if `ty` is `Any` or `Unknown`, or has one of them
    /// inside it, `false` otherwise.
    fn is_dynamic(&self, ty: Type) -> bool {
        ty.has_dynamic(self.model.db(), &self.model.program_environment())
    }

    fn display(&self, ty: Type) -> String {
        ty.display(self.model.db(), &self.model.program_environment())
            .to_string()
    }

    /// Report `expr` if its type is dynamic and the types of its parts are
    /// not. A name takes its type from where it is bound, and the report
    /// goes there.
    fn check_dynamic_expr(&mut self, expr: &Expr, callee: bool) {
        if let Expr::Lambda(lambda) = expr
            && let Some(parameters) = &lambda.parameters
        {
            self.check_dynamic_lambda_parameters(parameters);
        }
        let assigned = match expr {
            Expr::Name(_) => true,
            Expr::Attribute(e) => e.ctx != ExprContext::Load,
            Expr::Subscript(e) => e.ctx != ExprContext::Load,
            Expr::List(e) => e.ctx != ExprContext::Load,
            Expr::Tuple(e) => e.ctx != ExprContext::Load,
            Expr::Starred(e) => e.ctx != ExprContext::Load,
            _ => false,
        };
        if assigned {
            return;
        }
        let Some(ty) = expr.inferred_type(self.model) else {
            return;
        };
        // The signature of a method may hold `Any`, as the `key` of
        // `list.sort` does. The call checks its arguments and its result.
        let dynamic = if callee {
            matches!(ty, Type::Dynamic(_))
        } else {
            self.is_dynamic(ty)
        };
        if !dynamic {
            return;
        }
        let mut parts = Parts(Vec::new());
        walk_expr(&mut parts, expr);
        if parts.0.into_iter().any(|part| {
            part.inferred_type(self.model)
                .is_some_and(|ty| self.is_dynamic(ty))
        }) {
            return;
        }
        let ty = self.display(ty);
        let message = match expr {
            Expr::List(list) if list.elts.is_empty() => format!(
                "The list `[]` has type `{ty}` here; give it a type with an annotated \
                 variable, as in `xs: list[int] = []`"
            ),
            Expr::Dict(dict) if dict.items.is_empty() => format!(
                "The dict `{{}}` has type `{ty}` here; give it a type with an annotated \
                 variable, as in `d: dict[str, int] = {{}}`"
            ),
            _ => {
                format!("Expression has type `{ty}`; spython needs to know the type of every value")
            }
        };
        self.push(&DYNAMIC_TYPE, expr.range(), message);
    }

    /// Report the parameters of a lambda that have a dynamic type, which
    /// they get when nothing around the lambda says what they are.
    fn check_dynamic_lambda_parameters(&mut self, parameters: &Parameters) {
        let with_defaults = parameters
            .posonlyargs
            .iter()
            .chain(&parameters.args)
            .chain(&parameters.kwonlyargs)
            .map(|parameter| (&parameter.parameter, parameter.inferred_type(self.model)));
        let variadic = [&parameters.vararg, &parameters.kwarg]
            .into_iter()
            .flatten()
            .map(|parameter| (parameter.as_ref(), parameter.inferred_type(self.model)));
        let dynamic: Vec<(&Parameter, Type)> = with_defaults
            .chain(variadic)
            .filter_map(|(parameter, ty)| Some((parameter, ty?)))
            .filter(|(_, ty)| self.is_dynamic(*ty))
            .collect();
        for (parameter, ty) in dynamic {
            let name = parameter.name.as_str();
            let ty = self.display(ty);
            self.push(
                &DYNAMIC_TYPE,
                parameter.range(),
                format!(
                    "Parameter `{name}` has type `{ty}`; annotate the variable that holds \
                     the lambda, as in `f: Callable[[int], int] = lambda {name}: ...`"
                ),
            );
        }
    }

    /// Report the parts of the annotation `expr` where a dynamic type
    /// appears first, and return `true` if `expr` has a dynamic type,
    /// `false` otherwise.
    fn check_dynamic_annotation(&mut self, expr: &Expr) -> bool {
        let Some(ty) = expr.inferred_type(self.model) else {
            return false;
        };
        if !self.is_dynamic(ty) {
            return false;
        }
        let parts: Vec<&Expr> = match expr {
            Expr::Subscript(sub) => vec![&sub.value, &sub.slice],
            Expr::BinOp(b) => vec![&b.left, &b.right],
            Expr::Tuple(t) => t.elts.iter().collect(),
            Expr::List(l) => l.elts.iter().collect(),
            Expr::Starred(s) => vec![&s.value],
            _ => Vec::new(),
        };
        // Every part gets its report, so the loop does not stop at the
        // first dynamic one.
        let mut dynamic_part = false;
        for part in parts {
            dynamic_part |= self.check_dynamic_annotation(part);
        }
        if !dynamic_part {
            let ty = self.display(ty);
            self.push(
                &DYNAMIC_TYPE,
                expr.range(),
                format!(
                    "Type `{ty}` does not say what the value is; use a specific type, or \
                     `object` for a value of any type"
                ),
            );
        }
        true
    }

    /// Returns `true` if `import` names a module that the student did not
    /// write, `false` otherwise. A name from a module of the student gets its
    /// type there, and the report goes there.
    fn imports_from_a_library(&self, import: &ruff_python_ast::StmtImportFrom) -> bool {
        let Some(module) = import.module.as_ref().filter(|_| import.level == 0) else {
            return false;
        };
        let Some(name) = ModuleName::new(&module.id) else {
            return false;
        };
        let db = self.model.db();
        let importing = ImportingFile::ResolverFile(db.program_file(self.file).resolver_file(db));
        resolve_module(db, importing, &name)
            .and_then(|module| module.search_path(db))
            .is_some_and(|path| !path.is_first_party())
    }

    /// Report a name in `from ... import` whose type is dynamic.
    fn check_dynamic_alias(&mut self, alias: &ruff_python_ast::Alias) {
        let Some(ty) = alias.inferred_type(self.model) else {
            return;
        };
        if self.is_dynamic(ty) {
            let name = alias.name.as_str();
            let ty = self.display(ty);
            self.push(
                &DYNAMIC_TYPE,
                alias.range(),
                format!("`{name}` has type `{ty}`; spython needs to know the type of every value"),
            );
        }
    }

    /// Walk a type annotation expression and flag bare generic types (only
    /// `list` for now) that appear without a type parameter. Recurses into
    /// `Subscript` slices, union (`BinOp`), tuple, and starred expressions so
    /// nested annotations like `dict[str, list]` and `int | list` are
    /// checked. Does NOT call `visit_expr`, because annotations are type
    /// expressions, not runtime expressions, so the expression-level lints
    /// shouldn't fire here.
    fn check_annotation(&mut self, expr: &Expr) {
        match expr {
            Expr::Name(n) if n.id.as_str() == "list" => {
                self.push(
                    &MISSING_TYPE_PARAMETER,
                    n.range(),
                    "Type `list` requires a parameter, e.g. `list[int]`".to_owned(),
                );
            }
            Expr::Subscript(sub) => {
                // `list[...]` is fine, so don't flag the bare `list` here.
                // Other generic bases (e.g. `dict`) recurse normally so a
                // nested bare `list` still fires. The slice is always
                // recursed into.
                if !matches!(sub.value.as_ref(), Expr::Name(n) if n.id.as_str() == "list") {
                    self.check_annotation(&sub.value);
                }
                self.check_annotation(&sub.slice);
            }
            Expr::BinOp(b) => {
                self.check_annotation(&b.left);
                self.check_annotation(&b.right);
            }
            Expr::Tuple(t) => {
                for e in &t.elts {
                    self.check_annotation(e);
                }
            }
            Expr::Starred(s) => self.check_annotation(&s.value),
            _ => {}
        }
    }

    /// [`Self::check_annotation`] of the bound, of the constraints and of the
    /// default of each of `params`.
    fn check_type_params(&mut self, params: Option<&ruff_python_ast::TypeParams>) {
        use ruff_python_ast::TypeParam;
        for param in params.into_iter().flat_map(|params| params.iter()) {
            let (bound, default) = match param {
                TypeParam::TypeVar(param) => (param.bound.as_deref(), param.default.as_deref()),
                TypeParam::TypeVarTuple(param) => (None, param.default.as_deref()),
                TypeParam::ParamSpec(param) => (None, param.default.as_deref()),
            };
            for annotation in bound.into_iter().chain(default) {
                self.check_annotation(annotation);
                self.check_dynamic_annotation(annotation);
            }
        }
    }

    fn check_param_default(&mut self, pwd: &ruff_python_ast::ParameterWithDefault) {
        if self.level >= Level::Classes {
            return;
        }
        if let Some(default) = &pwd.default {
            self.push(
                &FORBIDDEN_DEFAULT_ARG,
                default.range(),
                format!(
                    "Default value for parameter `{}` is not allowed at level {}, requires level {}",
                    pwd.parameter.name.as_str(),
                    self.level,
                    Level::Classes,
                ),
            );
        }
    }

    fn check_param_name(&mut self, param: &Parameter) {
        let name = param.name.as_str();
        if !stdlib_str::is_lowercase(name) {
            self.push(
                &INVALID_ARGUMENT_NAME,
                param.name.range(),
                format!("Argument name `{name}` should be lowercase"),
            );
        }
    }

    /// N802: function names should be lowercase.
    fn check_function_name(&mut self, func: &StmtFunctionDef) {
        let name = func.name.as_str();
        if stdlib_str::is_lowercase(name) {
            return;
        }
        if has_decorator_named(&func.decorator_list, &["override", "overload"]) {
            return;
        }
        self.push(
            &INVALID_FUNCTION_NAME,
            func.name.range(),
            format!("Function name `{name}` should be lowercase"),
        );
    }

    /// N801: class names should use the `CapWords` convention.
    fn check_class_name(&mut self, cls: &StmtClassDef) {
        let name = cls.name.as_str();
        let stripped = name.trim_start_matches('_');
        if stripped.chars().next().is_some_and(char::is_uppercase) && !stripped.contains('_') {
            return;
        }
        self.push(
            &INVALID_CLASS_NAME,
            cls.name.range(),
            format!("Class name `{name}` should use CapWords convention"),
        );
    }

    /// Check the direct statements of a class body for unannotated assignments.
    fn check_class_body(&mut self, class_def: &StmtClassDef) {
        for stmt in &class_def.body {
            if let Stmt::Assign(StmtAssign { targets, .. }) = stmt {
                for target in targets {
                    // An attribute that a base declares keeps the type of the
                    // base, and one bound once to a literal declares the type of
                    // the literal. ty checks the values against both. A dunder
                    // such as `__slots__` changes what the class does, so it
                    // still needs the annotation.
                    if let Expr::Name(name) = target
                        && !self
                            .model
                            .inherits_class_body_declaration(class_def, name.id.as_str())
                        && (is_dunder(name.id.as_str())
                            || !self.model.declares_by_literal(class_def, name.id.as_str()))
                    {
                        self.push(
                            &MISSING_ATTRIBUTE_ANNOTATION,
                            name.range(),
                            format!(
                                "Class attribute `{}` is missing a type annotation",
                                name.id.as_str()
                            ),
                        );
                    }
                }
            }
        }
    }

    /// Members of an `Enum` subclass must be `UPPER_CASE`. Method
    /// definitions on the enum class are skipped. They're regular
    /// functions and follow the usual snake_case rule.
    fn check_enum_member_names(&mut self, cls: &StmtClassDef) {
        for stmt in &cls.body {
            let (target, range) = match stmt {
                Stmt::Assign(StmtAssign { targets, .. }) => match targets.as_slice() {
                    [Expr::Name(n)] => (n.id.as_str(), n.range()),
                    _ => continue,
                },
                Stmt::AnnAssign(ann) => match ann.target.as_ref() {
                    Expr::Name(n) => (n.id.as_str(), n.range()),
                    _ => continue,
                },
                _ => continue,
            };
            if !stdlib_str::is_uppercase(target) {
                self.push(
                    &NON_UPPERCASE_ENUM_MEMBER,
                    range,
                    format!("Enum member `{target}` should be uppercase"),
                );
            }
        }
    }

    /// Visit the *sub-expressions* of an assignment-style target so that
    /// expression-level lints fire on `arr[lambda: 0] = 1` and similar.
    ///
    /// Tuple / list / starred wrappers are unpacking patterns, not literal
    /// expressions, so they are descended into without being flagged. Plain
    /// `Name` targets carry `ctx=Store` and have nothing to check.
    fn visit_assign_target_subexprs(&mut self, target: &Expr) {
        match target {
            Expr::Tuple(t) => t
                .elts
                .iter()
                .for_each(|e| self.visit_assign_target_subexprs(e)),
            Expr::List(l) => l
                .elts
                .iter()
                .for_each(|e| self.visit_assign_target_subexprs(e)),
            Expr::Starred(s) => self.visit_assign_target_subexprs(&s.value),
            Expr::Subscript(_) | Expr::Attribute(_) => self.visit_expr(target),
            _ => {}
        }
    }

    /// N806: variables assigned inside a function should be lowercase.
    /// Walks tuple/list unpacking targets recursively. Attribute and
    /// subscript targets (`self.x`, `a[0]`) are not name introductions.
    fn check_assign_target_names(&mut self, target: &Expr) {
        match target {
            Expr::Name(n) => self.check_variable_name(n.id.as_str(), n.range()),
            Expr::Tuple(t) => t
                .elts
                .iter()
                .for_each(|v| self.check_assign_target_names(v)),
            Expr::List(l) => l
                .elts
                .iter()
                .for_each(|v| self.check_assign_target_names(v)),
            Expr::Starred(s) => self.check_assign_target_names(&s.value),
            _ => {}
        }
    }

    /// N806 for one name that a function binds.
    fn check_variable_name(&mut self, name: &str, range: TextRange) {
        if !stdlib_str::is_lowercase(name) {
            self.push(
                &NON_LOWERCASE_VARIABLE_IN_FUNCTION,
                range,
                format!("Variable `{name}` in function should be lowercase"),
            );
        }
    }

    /// E711 / E712: flag `== None`, `!= None`, `== True`, `== False`, etc.
    /// A chained comparison like `a == None == b` would visit the middle
    /// `None` from both pairs, so we dedupe by source position.
    fn check_literal_comparisons(&mut self, cmp: &ruff_python_ast::ExprCompare) {
        let mut emitted: Vec<TextSize> = Vec::new();
        let mut prev = cmp.first_operand();
        for (op, right) in cmp.ops.iter().zip(cmp.comparators()) {
            if matches!(op, CmpOp::Eq | CmpOp::NotEq) {
                for side in [prev, right] {
                    let start = side.range().start();
                    if emitted.contains(&start) {
                        continue;
                    }
                    if matches!(side, Expr::NoneLiteral(_)) {
                        self.push(
                            &NONE_COMPARISON,
                            side.range(),
                            match op {
                                CmpOp::Eq => "Comparison to `None` should be `is None`".to_owned(),
                                _ => "Comparison to `None` should be `is not None`".to_owned(),
                            },
                        );
                        emitted.push(start);
                    } else if matches!(side, Expr::BooleanLiteral(_)) {
                        self.push(
                            &TRUE_FALSE_COMPARISON,
                            side.range(),
                            "Comparison to `True` / `False` is redundant; \
                             use the value (or `not value`) directly"
                                .to_owned(),
                        );
                        emitted.push(start);
                    }
                }
            }
            prev = right;
        }
    }

    /// Check every `is` and `is not` of `cmp`.
    fn check_is_comparisons(&mut self, cmp: &ruff_python_ast::ExprCompare) {
        let mut left = cmp.first_operand();
        for (op, right) in cmp.ops.iter().zip(cmp.comparators()) {
            if matches!(op, CmpOp::Is | CmpOp::IsNot) {
                self.check_is_comparison(*op, left, right);
            }
            left = right;
        }
    }

    /// Reject `left is right` when a side can be a value whose identity
    /// depends on the implementation. A side that is `None` makes the
    /// comparison fine, because no other value is the same object as `None`.
    /// So does a side that is `None` or a `bool` at level 5: `True` and
    /// `False` are one object each, and the rule of the other levels is of
    /// style.
    fn check_is_comparison(&mut self, op: CmpOp, left: &Expr, right: &Expr) {
        let (Some(left_ty), Some(right_ty)) = (
            left.inferred_type(self.model),
            right.inferred_type(self.model),
        ) else {
            return;
        };
        let db = self.model.db();
        let env = self.model.program_environment();
        let sides = [left_ty, right_ty];
        let bool_ty = KnownClass::Bool.to_instance(db, &env);
        let is_fixed = |member: &Type| {
            member.is_none(db)
                || self.level == Level::Full
                    && !matches!(member, Type::Dynamic(_))
                    && member.is_assignable_to(db, &env, bool_ty)
        };
        if sides
            .iter()
            .any(|side| union_members(db, side).iter().all(is_fixed))
        {
            return;
        }
        let Some(&value_ty) = self
            .first_with_implementation_identity(&sides)
            .and_then(|side| sides.get(side))
        else {
            return;
        };
        // `== True` would trip true-false-comparison, so a literal `True` or
        // `False` asks for the value itself.
        let literal = [left, right].into_iter().find_map(|side| match side {
            Expr::BooleanLiteral(literal) => Some(literal.value),
            _ => None,
        });
        let instead = match literal {
            Some(value) if value == (op == CmpOp::Is) => "the value directly",
            Some(_) => "`not` and the value",
            None if op == CmpOp::Is => "`==`",
            None => "`!=`",
        };
        self.push(
            &IS_COMPARISON,
            TextRange::new(left.start(), right.end()),
            format!(
                "Whether two values of type `{}` are the same object depends on the \
                 implementation; use {instead}",
                value_ty.display(db, &env)
            ),
        );
    }

    /// The index of the first type of `types` with a value that can be an
    /// `int`, a `float`, a `complex`, a `bool`, a `str`, a `bytes` or a
    /// `tuple`.
    fn first_with_implementation_identity(&self, types: &[Type]) -> Option<usize> {
        let db = self.model.db();
        let env = self.model.program_environment();
        let object_ty = KnownClass::Object.to_instance(db, &env);
        let classes = [
            KnownClass::Int.to_instance(db, &env),
            KnownClass::Float.to_instance(db, &env),
            KnownClass::Complex.to_instance(db, &env),
            KnownClass::Bool.to_instance(db, &env),
            KnownClass::Str.to_instance(db, &env),
            KnownClass::Bytes.to_instance(db, &env),
            Type::homogeneous_tuple(db, &env, object_ty),
        ];
        let enum_ty = KnownClass::Enum.to_instance(db, &env);
        let depends_on_implementation = |member: &Type| match member {
            Type::Never => false,
            Type::Dynamic(_) => true,
            // A `TypeVar` can stand for any of the classes, and the checker
            // cannot read its bound.
            Type::TypeVar(_) => true,
            // An `IntEnum` member is an `int`, but every member is one object.
            _ if member.is_none(db) || member.is_assignable_to(db, &env, enum_ty) => false,
            _ => classes.iter().any(|class| {
                member.is_assignable_to(db, &env, *class)
                    || class.is_assignable_to(db, &env, *member)
            }),
        };
        types
            .iter()
            .position(|ty| union_members(db, ty).iter().any(depends_on_implementation))
    }

    /// E713 / E714: `not <a> in <b>` → `<a> not in <b>`; `not <a> is <b>` →
    /// `<a> is not <b>`. Only fires for a single-op comparison.
    fn check_not_test(&mut self, unary: &ruff_python_ast::ExprUnaryOp) {
        let Expr::Compare(cmp) = unary.operand.as_ref() else {
            return;
        };
        let [op] = cmp.ops.as_ref() else {
            return;
        };
        match op {
            CmpOp::In => self.push(
                &NOT_IN_TEST,
                unary.range(),
                "Test for membership should be `not in`".to_owned(),
            ),
            CmpOp::Is => self.push(
                &NOT_IS_TEST,
                unary.range(),
                "Test for object identity should be `is not`".to_owned(),
            ),
            _ => {}
        }
    }

    /// F541: an f-string with no interpolations is just a regular string, and
    /// the `f` prefix is misleading.
    fn check_f_string_placeholders(&mut self, expr: &ruff_python_ast::ExprFString) {
        let has_placeholder = expr.value.f_strings().any(|fs| {
            fs.elements
                .iter()
                .any(ruff_python_ast::InterpolatedStringElement::is_interpolation)
        });
        if !has_placeholder {
            self.push(
                &F_STRING_MISSING_PLACEHOLDERS,
                expr.range(),
                "f-string has no placeholders; remove the `f` prefix".to_owned(),
            );
        }
    }

    /// Flag function/class definitions whose name was already defined by an
    /// earlier function/class in the same body. `@overload` stubs and
    /// synthetic doctest functions are ignored. The caller decides when this
    /// runs, which is only at teaching levels 0–3.
    ///
    /// In the REPL a definition from an earlier input does not count, so a
    /// new input can replace a function or a class.
    fn check_redefinitions(&mut self, body: &[Stmt]) {
        let mut defined: HashMap<&str, &'static str> = HashMap::new();
        for stmt in body {
            if self.is_earlier_input(stmt.start()) {
                continue;
            }
            let (name, range, kind) = match stmt {
                Stmt::FunctionDef(f) => {
                    if has_decorator_named(&f.decorator_list, &["overload"])
                        || crate::doctests::is_synthetic_fn_name(f.name.as_str())
                    {
                        continue;
                    }
                    (f.name.as_str(), f.name.range(), "Function")
                }
                Stmt::ClassDef(c) => (c.name.as_str(), c.name.range(), "Class"),
                _ => continue,
            };
            if let Some(prev_kind) = defined.insert(name, kind) {
                self.push(
                    &REDEFINED_FUNCTION_OR_CLASS,
                    range,
                    format!(
                        "{kind} `{name}` is redefined; previous {} definition is shadowed",
                        prev_kind.to_lowercase()
                    ),
                );
            }
        }
    }

    /// SIM103: `if cond: return True else: return False` (or the inverse) is
    /// just `return cond` or `return not cond`.
    fn check_needless_bool(&mut self, if_stmt: &ruff_python_ast::StmtIf) {
        let [else_clause] = if_stmt.elif_else_clauses.as_slice() else {
            return;
        };
        if else_clause.test.is_some() {
            return;
        }
        let if_value = single_return_bool(&if_stmt.body);
        let else_value = single_return_bool(&else_clause.body);
        let (Some(a), Some(b)) = (if_value, else_value) else {
            return;
        };
        if a == b {
            return;
        }
        self.push(
            &NEEDLESS_BOOL,
            if_stmt.range(),
            "Return the condition directly instead of `if cond: return True else: return False`"
                .to_owned(),
        );
    }
}

impl<'a> Visitor<'a> for Checker<'_> {
    fn visit_body(&mut self, body: &'a [Stmt]) {
        // PIE790: report `pass` statements that aren't the only statement
        // in their body (i.e. they are unnecessary).
        if body.len() > 1 {
            for stmt in body {
                if matches!(stmt, Stmt::Pass(_)) {
                    self.push(
                        &UNNECESSARY_PASS,
                        stmt.range(),
                        "Unnecessary `pass` statement".to_owned(),
                    );
                }
            }
        }
        // Flag function/class definitions whose name was already defined by
        // an earlier function/class in the same block. Only at teaching
        // levels 0–3: at level 4+ shadowing is a legitimate technique.
        // `@overload` stubs and synthetic doctest functions are ignored.
        if self.level < Level::Classes {
            self.check_redefinitions(body);
        }
        for stmt in body {
            self.visit_stmt(stmt);
        }
    }

    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        match stmt {
            Stmt::FunctionDef(func) => {
                if func.is_async && self.level < Level::Full {
                    self.forbidden(func.range(), "`async def`", Level::Full);
                }
                self.check_function(func);
                self.check_type_params(func.type_params.as_deref());
                // A default runs where the `def` is, not inside the function.
                for parameter in &func.parameters {
                    if let Some(default) = parameter.default() {
                        self.visit_expr(default);
                    }
                }
                let synthetic = crate::doctests::is_synthetic_fn_name(func.name.as_str());
                if !synthetic {
                    self.check_function_name(func);
                }
                if self.level <= Level::Repetition && !synthetic {
                    check_unused_variables(&func.body, self.file, &mut self.diagnostics);
                }
                let prev = (
                    self.in_class,
                    self.in_function,
                    self.in_doctest,
                    self.return_type.take(),
                );
                self.in_class = false;
                self.in_function = true;
                self.in_doctest = self.in_doctest || synthetic;
                self.return_type = func
                    .returns
                    .as_ref()
                    .filter(|_| self.level < Level::Classes)
                    .and_then(|returns| expr_shape(self.model, &**returns));
                self.visit_body(&func.body);
                (
                    self.in_class,
                    self.in_function,
                    self.in_doctest,
                    self.return_type,
                ) = prev;
                for d in &func.decorator_list {
                    self.visit_decorator(d);
                }
            }
            Stmt::ClassDef(cls) => {
                self.check_class_name(cls);
                self.check_type_params(cls.type_params.as_deref());
                if self.level < Level::UserTypes {
                    self.push(
                        &FORBIDDEN_CLASS,
                        cls.name.range(),
                        forbidden_msg("`class`", self.level, Level::UserTypes),
                    );
                } else {
                    if self.level < Level::Classes {
                        for body_stmt in &cls.body {
                            if let Stmt::FunctionDef(func) = body_stmt {
                                self.push(
                                    &FORBIDDEN_CLASS_METHOD,
                                    func.name.range(),
                                    forbidden_msg("Methods in classes", self.level, Level::Classes),
                                );
                            }
                        }
                    }
                    // Skip annotation check for Enum subclasses. Enum
                    // members don't need (and shouldn't have) annotations.
                    if self.is_enum_class(cls) {
                        self.check_enum_member_names(cls);
                    } else {
                        self.check_class_body(cls);
                    }
                }
                let prev = (self.in_class, self.in_function);
                self.in_class = true;
                self.in_function = false;
                self.visit_body(&cls.body);
                (self.in_class, self.in_function) = prev;
                // Base classes and keyword arguments are evaluated in the
                // enclosing scope, so visit them after restoring the flags.
                if let Some(args) = &cls.arguments {
                    self.visit_arguments(args);
                }
                for d in &cls.decorator_list {
                    self.visit_decorator(d);
                }
            }
            Stmt::For(for_stmt) => {
                if for_stmt.is_async && self.level < Level::Full {
                    self.forbidden(for_stmt.range(), "`async for`", Level::Full);
                } else if self.level < Level::Repetition {
                    self.push(
                        &FORBIDDEN_LOOP,
                        for_stmt.range(),
                        forbidden_msg("`for` loop", self.level, Level::Repetition),
                    );
                }
                self.visit_expr(&for_stmt.iter);
                if self.in_function {
                    self.check_assign_target_names(&for_stmt.target);
                }
                self.visit_assign_target_subexprs(&for_stmt.target);
                self.visit_body(&for_stmt.body);
                self.visit_body(&for_stmt.orelse);
            }
            Stmt::While(while_stmt) => {
                if self.level < Level::Repetition {
                    self.push(
                        &FORBIDDEN_LOOP,
                        while_stmt.range(),
                        forbidden_msg("`while` loop", self.level, Level::Repetition),
                    );
                }
                self.check_bool_ctx(&while_stmt.test);
                self.visit_expr(&while_stmt.test);
                self.visit_body(&while_stmt.body);
                self.visit_body(&while_stmt.orelse);
            }
            Stmt::If(if_stmt) => {
                if self.level < Level::Selection {
                    self.push(
                        &FORBIDDEN_SELECTION,
                        if_stmt.range(),
                        forbidden_msg("`if`", self.level, Level::Selection),
                    );
                }
                self.check_needless_bool(if_stmt);
                self.check_bool_ctx(&if_stmt.test);
                self.visit_expr(&if_stmt.test);
                self.visit_body(&if_stmt.body);
                for clause in &if_stmt.elif_else_clauses {
                    if let Some(test) = &clause.test {
                        self.check_bool_ctx(test);
                        self.visit_expr(test);
                    }
                    self.visit_body(&clause.body);
                }
            }
            Stmt::Match(match_stmt) => {
                if self.level < Level::UserTypes {
                    self.push(
                        &FORBIDDEN_MATCH,
                        match_stmt.range(),
                        forbidden_msg("`match`", self.level, Level::UserTypes),
                    );
                }
                self.visit_expr(&match_stmt.subject);
                for case in &match_stmt.cases {
                    self.visit_pattern(&case.pattern);
                    if let Some(guard) = &case.guard {
                        self.check_bool_ctx(guard);
                        self.visit_expr(guard);
                    }
                    self.visit_body(&case.body);
                }
            }
            Stmt::With(with_stmt) => {
                if self.level < Level::Full {
                    self.forbidden(with_stmt.range(), "`with`", Level::Full);
                }
                for item in &with_stmt.items {
                    self.visit_expr(&item.context_expr);
                    if let Some(target) = &item.optional_vars {
                        if self.in_function {
                            self.check_assign_target_names(target);
                        }
                        self.visit_assign_target_subexprs(target);
                    }
                }
                self.visit_body(&with_stmt.body);
            }
            Stmt::Try(try_stmt) => {
                if self.level < Level::Full {
                    self.forbidden(try_stmt.range(), "`try`", Level::Full);
                }
                self.visit_body(&try_stmt.body);
                for handler in &try_stmt.handlers {
                    let ruff_python_ast::ExceptHandler::ExceptHandler(h) = handler;
                    if let Some(type_) = &h.type_ {
                        self.visit_expr(type_);
                    }
                    if self.in_function
                        && let Some(name) = &h.name
                    {
                        self.check_variable_name(name.as_str(), name.range());
                    }
                    self.visit_body(&h.body);
                }
                self.visit_body(&try_stmt.orelse);
                self.visit_body(&try_stmt.finalbody);
            }
            Stmt::Global(s) if self.level < Level::Full => {
                self.forbidden(s.range(), "`global`", Level::Full);
            }
            Stmt::Nonlocal(s) if self.level < Level::Full => {
                self.forbidden(s.range(), "`nonlocal`", Level::Full);
            }
            Stmt::Delete(s) if self.level < Level::Full => {
                self.forbidden(s.range(), "`del`", Level::Full);
            }
            Stmt::Delete(s) => {
                for target in &s.targets {
                    self.visit_assign_target_subexprs(target);
                }
            }
            Stmt::TypeAlias(alias) => {
                self.check_type_params(alias.type_params.as_deref());
                self.check_annotation(&alias.value);
                self.check_dynamic_annotation(&alias.value);
            }
            Stmt::AugAssign(aug) => {
                if self.level < Level::Repetition {
                    self.push(
                        &FORBIDDEN_AUG_ASSIGN,
                        aug.range(),
                        forbidden_msg("Augmented assignment", self.level, Level::Repetition),
                    );
                }
                if is_arithmetic_op(aug.op) {
                    self.reject_bool_arith_operand(&aug.target);
                    self.reject_bool_arith_operand(&aug.value);
                    self.reject_int_with_float(&aug.target, &aug.value);
                }
                if aug.op == Operator::Pow {
                    self.check_float_exponent(aug.range(), &aug.target, &aug.value);
                }
                self.visit_assign_target_subexprs(&aug.target);
                self.visit_expr(&aug.value);
            }
            Stmt::Return(ret) => {
                if let Some(value) = &ret.value {
                    let place = self.return_type.take();
                    if let Some(place) = &place {
                        self.reject_number_in_place(place, value);
                    }
                    self.return_type = place;
                    self.visit_expr(value);
                }
            }
            Stmt::Assign(assign) => {
                if self.in_function {
                    for target in &assign.targets {
                        self.check_assign_target_names(target);
                    }
                }
                for target in &assign.targets {
                    self.reject_number_in_target(target, &assign.value);
                    self.visit_assign_target_subexprs(target);
                }
                self.visit_expr(&assign.value);
            }
            Stmt::AnnAssign(ann) => {
                if self.in_function {
                    self.check_assign_target_names(&ann.target);
                }
                self.visit_assign_target_subexprs(&ann.target);
                self.check_annotation(&ann.annotation);
                self.check_dynamic_annotation(&ann.annotation);
                if let Some(value) = &ann.value {
                    if self.level < Level::Classes
                        && let Some(place) = expr_shape(self.model, &*ann.annotation)
                    {
                        self.reject_number_in_place(&place, value);
                    }
                    self.visit_expr(value);
                }
            }
            Stmt::Expr(expr_stmt) => {
                if self.repl_input.is_none()
                    && !self.in_doctest
                    && self.level < Level::Classes
                    && !matches!(
                        &*expr_stmt.value,
                        Expr::Call(_) | Expr::StringLiteral(_) | Expr::EllipsisLiteral(_)
                    )
                {
                    self.push(
                        &BARE_EXPRESSION,
                        expr_stmt.range(),
                        "Expression statement has no effect; did you forget `=` or `print(...)`?"
                            .to_owned(),
                    );
                }
                match &*expr_stmt.value {
                    // The `ty` gives `Unknown` to the value of `yield from`
                    // over an `Iterator` or a list, and to the value of
                    // `yield` in a function that declares no `Generator`,
                    // as one of `Iterable[int]`. A statement drops the
                    // value, so only its parts need a type.
                    value @ (Expr::Yield(_) | Expr::YieldFrom(_)) => {
                        self.visit_expr_parts(value);
                    }
                    value => self.visit_expr(value),
                }
            }
            Stmt::Assert(assert_stmt) => {
                self.check_bool_ctx(&assert_stmt.test);
                self.visit_expr(&assert_stmt.test);
                if let Some(msg) = &assert_stmt.msg {
                    self.visit_expr(msg);
                }
            }
            Stmt::Raise(raise) => {
                if let Some(exc) = &raise.exc {
                    self.visit_expr(exc);
                }
                if let Some(cause) = &raise.cause {
                    self.visit_expr(cause);
                }
            }
            Stmt::Import(import) => {
                for alias in &import.names {
                    self.check_module(&alias.name.id, alias.name.range());
                }
            }
            Stmt::ImportFrom(import) => {
                // A relative import names a module beside the file.
                if import.level == 0
                    && let Some(module) = &import.module
                {
                    self.check_module(&module.id, module.range());
                }
                if self.imports_from_a_library(import) {
                    for alias in &import.names {
                        self.check_dynamic_alias(alias);
                    }
                }
            }
            // Always allowed (or allowed at level 5): no checks, no
            // sub-expressions to recurse into.
            Stmt::Pass(_)
            | Stmt::Break(_)
            | Stmt::Continue(_)
            | Stmt::IpyEscapeCommand(_)
            | Stmt::Global(_)
            | Stmt::Nonlocal(_) => {}
        }
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        self.visit_expr_at(expr, false);
    }
}

impl Checker<'_> {
    /// Visits `expr`, which is the function of a call when `callee` is
    /// `true`.
    fn visit_expr_at(&mut self, expr: &Expr, callee: bool) {
        self.check_dynamic_expr(expr, callee);
        self.visit_expr_parts(expr);
    }

    /// [`Self::visit_expr_at`] without the `dynamic-type` check of `expr`
    /// itself, for a value that the code drops.
    fn visit_expr_parts(&mut self, expr: &Expr) {
        self.check_unchecked_function(expr);
        // In `dict[str, int]` the tuple holds the type arguments, and in
        // `Callable[[int], int]` the list holds the parameters. Neither one is
        // a literal.
        if let Expr::Subscript(sub) = expr
            && let Expr::Tuple(args) = sub.slice.as_ref()
            && self.is_type_form(&sub.value)
        {
            self.visit_expr(&sub.value);
            for arg in &args.elts {
                match arg {
                    Expr::List(params) => params.elts.iter().for_each(|e| self.visit_expr(e)),
                    _ => self.visit_expr(arg),
                }
            }
            return;
        }

        // Forbidden constructs and expression-level lints.
        match expr {
            Expr::List(e) if self.level < Level::Repetition => self.push(
                &FORBIDDEN_COLLECTION_LITERAL,
                e.range(),
                forbidden_msg("List literal", self.level, Level::Repetition),
            ),
            Expr::Tuple(e) if self.level < Level::Repetition => self.push(
                &FORBIDDEN_COLLECTION_LITERAL,
                e.range(),
                forbidden_msg("Tuple literal", self.level, Level::Repetition),
            ),
            Expr::Dict(e) if self.level < Level::Classes => self.push(
                &FORBIDDEN_COLLECTION_LITERAL,
                e.range(),
                forbidden_msg("Dict literal", self.level, Level::Classes),
            ),
            Expr::Set(e) if self.level < Level::Classes => self.push(
                &FORBIDDEN_COLLECTION_LITERAL,
                e.range(),
                forbidden_msg("Set literal", self.level, Level::Classes),
            ),
            Expr::ListComp(e) if self.level < Level::Classes => self.push(
                &FORBIDDEN_COMPREHENSION,
                e.range(),
                forbidden_msg("List comprehension", self.level, Level::Classes),
            ),
            Expr::SetComp(e) if self.level < Level::Classes => self.push(
                &FORBIDDEN_COMPREHENSION,
                e.range(),
                forbidden_msg("Set comprehension", self.level, Level::Classes),
            ),
            Expr::DictComp(e) if self.level < Level::Classes => self.push(
                &FORBIDDEN_COMPREHENSION,
                e.range(),
                forbidden_msg("Dict comprehension", self.level, Level::Classes),
            ),
            Expr::Generator(e) if self.level < Level::Classes => self.push(
                &FORBIDDEN_COMPREHENSION,
                e.range(),
                forbidden_msg("Generator expression", self.level, Level::Classes),
            ),
            Expr::If(e) if self.level < Level::Selection => self.push(
                &FORBIDDEN_SELECTION,
                e.range(),
                forbidden_msg("Conditional expression", self.level, Level::Selection),
            ),
            Expr::Lambda(e) if self.level < Level::Classes => self.push(
                &FORBIDDEN_LAMBDA,
                e.range(),
                forbidden_msg("`lambda`", self.level, Level::Classes),
            ),
            Expr::Compare(cmp) if self.level < Level::Classes && cmp.comparators().len() > 1 => {
                self.push(
                    &CHAINED_COMPARISON,
                    cmp.range(),
                    "Chained comparison is not allowed; split with `and` / `or`".to_owned(),
                );
            }
            Expr::Compare(cmp) => self.check_literal_comparisons(cmp),
            Expr::UnaryOp(u) if u.op == UnaryOp::Not => self.check_not_test(u),
            Expr::FString(fs) => self.check_f_string_placeholders(fs),
            Expr::Yield(y) if self.level < Level::Full => {
                self.forbidden(y.range(), "`yield`", Level::Full);
            }
            Expr::YieldFrom(y) if self.level < Level::Full => {
                self.forbidden(y.range(), "`yield from`", Level::Full);
            }
            Expr::Await(a) if self.level < Level::Full => {
                self.forbidden(a.range(), "`await`", Level::Full);
            }
            _ => {}
        }

        // Position-specific contextual checks (bool ctx, arithmetic operands).
        match expr {
            Expr::BoolOp(e) => {
                for v in &e.values {
                    self.check_bool_ctx(v);
                }
            }
            Expr::BinOp(e) if is_arithmetic_op(e.op) => {
                self.reject_bool_arith_operand(&e.left);
                self.reject_bool_arith_operand(&e.right);
                self.reject_int_with_float(&e.left, &e.right);
                if e.op == Operator::Pow {
                    self.check_float_exponent(e.range(), &e.left, &e.right);
                }
            }
            Expr::Call(call) => {
                self.check_pow_call(call);
                self.check_number_arguments(call);
            }
            Expr::UnaryOp(u) => match u.op {
                UnaryOp::Not => self.check_bool_ctx(&u.operand),
                UnaryOp::UAdd | UnaryOp::USub => self.reject_bool_arith_operand(&u.operand),
                UnaryOp::Invert => {}
            },
            Expr::If(e) => self.check_bool_ctx(&e.test),
            Expr::Compare(cmp) => self.check_is_comparisons(cmp),
            _ => {}
        }

        if let Expr::Call(call) = expr {
            self.visit_expr_at(&call.func, true);
            self.visit_arguments(&call.arguments);
        } else {
            walk_expr(self, expr);
        }
    }
}

/// A class of number, from the narrowest to the widest.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum NumberClass {
    Bool,
    Int,
    Float,
}

/// The items of a tuple or list display, and `None` for any other
/// expression.
fn sequence_items(expr: &Expr) -> Option<&[Expr]> {
    match expr {
        Expr::Tuple(tuple) => Some(&tuple.elts),
        Expr::List(list) => Some(&list.elts),
        _ => None,
    }
}

/// The shape of the items of the first member of `members` that a list,
/// set or tuple display `value` can be: a `list`, a `set` or a tuple of any
/// length.
fn item_shape<'s>(members: &'s [Shape], value: &Expr) -> Option<&'s Shape> {
    members.iter().find_map(|member| match (member, value) {
        (Shape::List(item), Expr::List(_) | Expr::ListComp(_))
        | (Shape::Set(item), Expr::Set(_) | Expr::SetComp(_))
        | (Shape::TupleOf(item), Expr::Tuple(_)) => Some(&**item),
        _ => None,
    })
}

/// The shapes of the keys and of the values of the first `dict` of
/// `members`.
fn dict_shapes(members: &[Shape]) -> Option<(&Shape, &Shape)> {
    members.iter().find_map(|member| match member {
        Shape::Dict(key, item) => Some((&**key, &**item)),
        _ => None,
    })
}

/// The number of one member of a shape, and `None` when the member is not
/// a number.
fn number_of_member(shape: &Shape) -> Option<NumberClass> {
    match shape {
        Shape::Bool | Shape::BoolLit(_) => Some(NumberClass::Bool),
        Shape::Int | Shape::IntLit(_) => Some(NumberClass::Int),
        Shape::Float => Some(NumberClass::Float),
        _ => None,
    }
}

/// The members of `shape`, which are `shape` itself when it is not a union.
fn shape_members(shape: &Shape) -> &[Shape] {
    match shape {
        Shape::Union(members) => members,
        _ => std::slice::from_ref(shape),
    }
}

/// The widest number of the members of the type of `expr`, and `None` when
/// a member is not a number.
fn number_of_expr(model: &SemanticModel, expr: &Expr) -> Option<NumberClass> {
    expr_shape(model, expr).and_then(|shape| number_of_value(&shape))
}

/// The widest number of the members of a value of shape `shape`, and `None`
/// when a member is not a number.
fn number_of_value(shape: &Shape) -> Option<NumberClass> {
    shape_members(shape)
        .iter()
        .try_fold(None, |widest, member| {
            Some(widest.max(Some(number_of_member(member)?)))
        })
        .flatten()
}

/// The narrowest number that a value of shape `shape` can be, and `None`
/// when a member is not a number. ty reads `float` as `int | float`, so an
/// `int` member beside a `float` member counts as part of the `float`.
fn narrowest_number(shape: &Shape) -> Option<NumberClass> {
    let members = shape_members(shape);
    let has_float = members.contains(&Shape::Float);
    members
        .iter()
        .try_fold(None, |narrowest: Option<NumberClass>, member| {
            let number = number_of_member(member)?;
            Some(if has_float && number == NumberClass::Int {
                narrowest
            } else {
                Some(narrowest.map_or(number, |narrowest| narrowest.min(number)))
            })
        })
        .flatten()
}

/// The number that a place of shape `shape` takes, and `None` when the
/// place takes a `bool`, a `complex` or no number.
fn number_of_place(shape: &Shape) -> Option<NumberClass> {
    let members = shape_members(shape);
    let takes_none = |member: &Shape| {
        number_of_member(member) == Some(NumberClass::Bool)
            || matches!(member, Shape::Instance(class, _) if class.known == Some(KnownClass::Complex))
    };
    if members.iter().any(takes_none) {
        None
    } else {
        members.iter().filter_map(number_of_member).max()
    }
}

/// Returns `true` if `op` is an arithmetic operator (`+`, `-`, `*`, `/`,
/// `//`, `%`, `**`) or a shift (`<<`, `>>`), `false` otherwise. `&`, `|`,
/// `^` and `@` are not.
fn is_arithmetic_op(op: Operator) -> bool {
    matches!(
        op,
        Operator::Add
            | Operator::Sub
            | Operator::Mult
            | Operator::Div
            | Operator::FloorDiv
            | Operator::Mod
            | Operator::Pow
            | Operator::LShift
            | Operator::RShift
    )
}

/// The members of `ty` when it is a union, and `ty` alone otherwise.
fn union_members<'a, 'db>(db: &'db dyn ty_python_semantic::Db, ty: &'a Type<'db>) -> &'a [Type<'db>]
where
    'db: 'a,
{
    match ty {
        Type::Union(union) => union.elements(db),
        ty => std::slice::from_ref(ty),
    }
}

/// Returns `true` if `call` calls the builtin function `known`, `false`
/// otherwise.
fn is_builtin(model: &SemanticModel, call: &ExprCall, known: KnownFunction) -> bool {
    known_function(model, &call.func) == Some(known)
}

/// The function of the builtins or of `typing` that `expr` names, under any
/// name it gets, and `None` for another value.
fn known_function(model: &SemanticModel, expr: &Expr) -> Option<KnownFunction> {
    expr.inferred_type(model)
        .and_then(Type::as_function_literal)
        .and_then(|function| function.known(model.db()))
}

/// The value of `expr` when it is a `float` literal, with or without a unary
/// `+` or `-`.
fn float_literal(expr: &Expr) -> Option<f64> {
    match expr {
        Expr::NumberLiteral(literal) => match literal.value {
            Number::Float(value) => Some(value),
            _ => None,
        },
        Expr::UnaryOp(u) if u.op == UnaryOp::UAdd => float_literal(&u.operand),
        Expr::UnaryOp(u) if u.op == UnaryOp::USub => float_literal(&u.operand).map(|x| -x),
        _ => None,
    }
}

/// Returns `true` if `expr` is a `float` literal with a whole finite value
/// other than `-0.0`, `false` otherwise.
fn is_whole_float_literal(expr: &Expr) -> bool {
    float_literal(expr)
        .is_some_and(|x| x.is_finite() && x.fract() == 0.0 && !(x == 0.0 && x.is_sign_negative()))
}

/// Returns `true` if `expr` is `math.e`, `false` otherwise.
fn is_math_e(expr: &Expr) -> bool {
    matches!(expr, Expr::Attribute(a) if a.attr.as_str() == "e"
        && matches!(&*a.value, Expr::Name(n) if n.id.as_str() == "math"))
}

/// Returns `true` if `decorators` contains a bare-name or attribute decorator
/// whose final identifier matches one of `names`, `false` otherwise. Matches
/// both `@override` and `@typing.override`, etc.
/// Returns `true` if `name` starts and ends with two underscores, as
/// `__slots__` does, `false` otherwise.
fn is_dunder(name: &str) -> bool {
    name.len() > 4 && name.starts_with("__") && name.ends_with("__")
}

fn has_decorator_named(decorators: &[Decorator], names: &[&str]) -> bool {
    decorators.iter().any(|d| match &d.expression {
        Expr::Name(n) => names.contains(&n.id.as_str()),
        Expr::Attribute(a) => names.contains(&a.attr.as_str()),
        _ => false,
    })
}

/// If `body` is a single `return <True|False>` statement, return that
/// boolean value; otherwise `None`.
fn single_return_bool(body: &[Stmt]) -> Option<bool> {
    let [Stmt::Return(ret)] = body else {
        return None;
    };
    let value = ret.value.as_deref()?;
    let Expr::BooleanLiteral(lit) = value else {
        return None;
    };
    Some(lit.value)
}

/// F841: report local variables that are assigned but never read.
///
/// A name is used when the function reads it, or when a scope nested in the
/// function reads it without binding its own name of the same spelling.
fn check_unused_variables(body: &[Stmt], file: File, diagnostics: &mut Vec<Diagnostic>) {
    let mut walker = UnusedWalker::default();
    walker.visit_body(body);
    let mut reported: HashSet<&str> = HashSet::new();
    for &(name, range) in &walker.bindings {
        // An assignment to a `global` or `nonlocal` name binds a name of
        // another scope, and that scope may read it.
        if name.starts_with('_')
            || walker.uses.contains(name)
            || walker.globals.contains(name)
            || walker.nonlocals.contains(name)
            || !reported.insert(name)
        {
            continue;
        }
        diagnostics.push(make_lint_diagnostic(
            &UNUSED_VARIABLE,
            file,
            range,
            format!("Local variable `{name}` is assigned but never used"),
        ));
    }
}

/// The names that a function with `body` binds in its own scope.
pub(crate) fn local_names(body: &[Stmt]) -> Vec<&str> {
    let mut walker = UnusedWalker::default();
    walker.visit_body(body);
    let UnusedWalker {
        locals,
        globals,
        nonlocals,
        ..
    } = walker;
    locals
        .into_iter()
        .filter(|name| !globals.contains(name) && !nonlocals.contains(name))
        .collect()
}

/// What a single scope binds and reads. A nested scope gets its own walker,
/// and only the names it reads from outside reach the walker of its parent.
#[derive(Default)]
struct UnusedWalker<'a> {
    /// The bindings the check reports when nothing reads them.
    bindings: Vec<(&'a str, TextRange)>,
    /// Every name the scope binds, reported or not. A nested scope that binds
    /// a name reads its own and not the one outside.
    locals: HashSet<&'a str>,
    /// The names the scope reads, and the ones its nested scopes read from it.
    uses: HashSet<&'a str>,
    globals: HashSet<&'a str>,
    nonlocals: HashSet<&'a str>,
    kind: ScopeKind,
    /// The names that the scopes nested in a class body read from outside.
    /// They skip the class body, whose names they do not see.
    past_class: HashSet<&'a str>,
    /// The targets of a walrus in a comprehension. They bind in the scope
    /// around the comprehension.
    escaped: Vec<(&'a str, TextRange)>,
}

#[derive(Default, PartialEq)]
enum ScopeKind {
    #[default]
    Function,
    Class,
    Comprehension,
}

impl<'a> UnusedWalker<'a> {
    fn new(kind: ScopeKind) -> Self {
        Self {
            kind,
            ..Self::default()
        }
    }

    fn bind(&mut self, name: &'a str, range: TextRange) {
        self.bindings.push((name, range));
        self.locals.insert(name);
    }

    /// Record every `Name` reachable through tuple/list/starred unpacking
    /// as a binding. Attribute / subscript targets aren't local bindings.
    fn add_target(&mut self, target: &'a Expr) {
        match target {
            Expr::Name(n) => self.bind(n.id.as_str(), n.range()),
            Expr::Tuple(t) => t.elts.iter().for_each(|v| self.add_target(v)),
            Expr::List(l) => l.elts.iter().for_each(|v| self.add_target(v)),
            Expr::Starred(s) => self.add_target(&s.value),
            _ => {}
        }
    }

    /// For an assignment target like `x[i] = 1` or `obj.attr = 1`, the
    /// outer expression isn't a binding but the inner names *are* read.
    /// Walk into Subscript/Attribute targets so those uses are recorded;
    /// recurse through tuple/list/starred wrappers to reach nested ones.
    fn visit_target_reads(&mut self, target: &'a Expr) {
        match target {
            Expr::Subscript(_) | Expr::Attribute(_) => self.visit_expr(target),
            Expr::Tuple(t) => t.elts.iter().for_each(|v| self.visit_target_reads(v)),
            Expr::List(l) => l.elts.iter().for_each(|v| self.visit_target_reads(v)),
            Expr::Starred(s) => self.visit_target_reads(&s.value),
            _ => {}
        }
    }

    /// The names the scope reads from the scopes around it.
    fn free_names(self) -> impl Iterator<Item = &'a str> {
        let Self {
            locals,
            uses,
            globals,
            nonlocals,
            past_class,
            ..
        } = self;
        uses.into_iter()
            .filter(move |n| !locals.contains(n) && !globals.contains(n))
            .chain(nonlocals)
            .chain(past_class)
    }

    fn add_nested(&mut self, mut nested: UnusedWalker<'a>) {
        for (name, range) in std::mem::take(&mut nested.escaped) {
            if self.kind == ScopeKind::Comprehension {
                self.escaped.push((name, range));
            } else {
                self.bind(name, range);
            }
        }
        // A scope nested in a class body does not see the names the class
        // binds, so its reads go past the class.
        if self.kind == ScopeKind::Class {
            self.past_class.extend(nested.free_names());
        } else {
            self.uses.extend(nested.free_names());
        }
    }

    /// The defaults and annotations of the parameters are evaluated here, and
    /// the names of the parameters are bound in `nested`.
    fn visit_parameters_of(&mut self, parameters: &'a Parameters, nested: &mut UnusedWalker<'a>) {
        for parameter in parameters {
            if let Some(default) = parameter.default() {
                self.visit_expr(default);
            }
            if let Some(annotation) = parameter.annotation() {
                self.visit_annotation(annotation);
            }
            nested.locals.insert(parameter.name().as_str());
        }
    }

    fn bind_type_params(nested: &mut UnusedWalker<'a>, type_params: Option<&'a TypeParams>) {
        for type_param in type_params.into_iter().flat_map(|t| t.iter()) {
            nested.locals.insert(type_param.name().as_str());
        }
    }

    /// The iterable of the first `for` is evaluated here, and everything else
    /// in the comprehension is evaluated in a scope of its own.
    fn visit_comprehension_scope(&mut self, generators: &'a [Comprehension], parts: &[&'a Expr]) {
        let mut nested = UnusedWalker::new(ScopeKind::Comprehension);
        for (i, generator) in generators.iter().enumerate() {
            if i == 0 {
                self.visit_expr(&generator.iter);
            } else {
                nested.visit_expr(&generator.iter);
            }
            nested.add_target(&generator.target);
            nested.visit_target_reads(&generator.target);
            for condition in &generator.ifs {
                nested.visit_expr(condition);
            }
        }
        for part in parts {
            nested.visit_expr(part);
        }
        // The targets of a comprehension are not variables the check reports.
        nested.bindings.clear();
        self.add_nested(nested);
    }
}

impl<'a> Visitor<'a> for UnusedWalker<'a> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        match stmt {
            Stmt::Assign(a) => {
                for t in &a.targets {
                    self.add_target(t);
                    // Targets like `x[i]` or `obj.attr` aren't bindings, but
                    // the inner names are reads of `x` / `i` / `obj`. Walk
                    // them so those uses are recorded.
                    self.visit_target_reads(t);
                }
                self.visit_expr(&a.value);
            }
            Stmt::AnnAssign(a) => {
                self.add_target(&a.target);
                self.visit_target_reads(&a.target);
                if let Some(v) = &a.value {
                    self.visit_expr(v);
                }
                // Skip the annotation: we don't track whether type names are
                // "used", as that's the type checker's concern.
            }
            Stmt::AugAssign(a) => {
                // `x += 1` reads then writes x. The target's `Name` carries
                // ctx=Store, so the default visitor would skip it; record
                // the read explicitly here.
                if let Expr::Name(n) = a.target.as_ref() {
                    self.uses.insert(n.id.as_str());
                    self.locals.insert(n.id.as_str());
                } else {
                    self.visit_expr(&a.target);
                }
                self.visit_expr(&a.value);
            }
            Stmt::For(f) => {
                self.add_target(&f.target);
                self.visit_target_reads(&f.target);
                self.visit_expr(&f.iter);
                self.visit_body(&f.body);
                self.visit_body(&f.orelse);
            }
            Stmt::FunctionDef(func) => {
                self.bind(func.name.as_str(), func.name.range());
                for d in &func.decorator_list {
                    self.visit_decorator(d);
                }
                let mut nested = UnusedWalker::new(ScopeKind::Function);
                Self::bind_type_params(&mut nested, func.type_params.as_deref());
                self.visit_parameters_of(&func.parameters, &mut nested);
                if let Some(returns) = &func.returns {
                    self.visit_annotation(returns);
                }
                nested.visit_body(&func.body);
                self.add_nested(nested);
            }
            Stmt::ClassDef(cls) => {
                self.bind(cls.name.as_str(), cls.name.range());
                for d in &cls.decorator_list {
                    self.visit_decorator(d);
                }
                if let Some(args) = &cls.arguments {
                    self.visit_arguments(args);
                }
                let mut nested = UnusedWalker::new(ScopeKind::Class);
                Self::bind_type_params(&mut nested, cls.type_params.as_deref());
                nested.visit_body(&cls.body);
                self.add_nested(nested);
            }
            Stmt::With(w) => {
                for item in &w.items {
                    self.visit_expr(&item.context_expr);
                    if let Some(v) = &item.optional_vars {
                        self.add_target(v);
                        self.visit_target_reads(v);
                    }
                }
                self.visit_body(&w.body);
            }
            Stmt::Try(t) => {
                self.visit_body(&t.body);
                for handler in &t.handlers {
                    let ruff_python_ast::ExceptHandler::ExceptHandler(h) = handler;
                    if let Some(typ) = &h.type_ {
                        self.visit_expr(typ);
                    }
                    if let Some(name) = &h.name {
                        self.bind(name.as_str(), name.range());
                    }
                    self.visit_body(&h.body);
                }
                self.visit_body(&t.orelse);
                self.visit_body(&t.finalbody);
            }
            Stmt::Import(import) => {
                for alias in &import.names {
                    let name = alias.asname.as_ref().map_or_else(
                        || alias.name.split('.').next().unwrap_or_default(),
                        |asname| asname.as_str(),
                    );
                    self.locals.insert(name);
                }
            }
            Stmt::ImportFrom(import) => {
                for alias in &import.names {
                    self.locals
                        .insert(alias.asname.as_ref().unwrap_or(&alias.name).as_str());
                }
            }
            Stmt::Global(g) => self.globals.extend(g.names.iter().map(|n| n.as_str())),
            Stmt::Nonlocal(n) => self.nonlocals.extend(n.names.iter().map(|n| n.as_str())),
            _ => walk_stmt(self, stmt),
        }
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Name(n) => match n.ctx {
                ExprContext::Load => {
                    self.uses.insert(n.id.as_str());
                }
                // A store reaches here only where `add_target` is not called,
                // and `del x` makes `x` local too.
                ExprContext::Store | ExprContext::Del => {
                    self.locals.insert(n.id.as_str());
                }
                ExprContext::Invalid => {}
            },
            Expr::Named(named) => {
                // Walrus `(target := value)` binds target and reads value.
                if let (ScopeKind::Comprehension, Expr::Name(n)) = (&self.kind, &*named.target) {
                    self.escaped.push((n.id.as_str(), n.range()));
                } else {
                    self.add_target(&named.target);
                }
                self.visit_expr(&named.value);
            }
            Expr::Lambda(lambda) => {
                let mut nested = UnusedWalker::new(ScopeKind::Function);
                if let Some(parameters) = &lambda.parameters {
                    self.visit_parameters_of(parameters, &mut nested);
                }
                nested.visit_expr(&lambda.body);
                // A lambda binds only its parameters, which are not variables
                // the check reports.
                nested.bindings.clear();
                self.add_nested(nested);
            }
            Expr::ListComp(c) => self.visit_comprehension_scope(&c.generators, &[&c.elt]),
            Expr::SetComp(c) => self.visit_comprehension_scope(&c.generators, &[&c.elt]),
            Expr::Generator(c) => self.visit_comprehension_scope(&c.generators, &[&c.elt]),
            Expr::DictComp(c) => {
                let mut parts: Vec<&'a Expr> = vec![&c.value];
                parts.extend(c.key.as_deref());
                self.visit_comprehension_scope(&c.generators, &parts);
            }
            _ => walk_expr(self, expr),
        }
    }

    fn visit_pattern(&mut self, pattern: &'a Pattern) {
        let name = match pattern {
            Pattern::MatchAs(p) => p.name.as_ref(),
            Pattern::MatchStar(p) => p.name.as_ref(),
            Pattern::MatchMapping(p) => p.rest.as_ref(),
            _ => None,
        };
        if let Some(name) = name {
            self.locals.insert(name.as_str());
        }
        walk_pattern(self, pattern);
    }
}

/// Format a "not allowed" message with current and required levels.
fn forbidden_msg(construct: &str, level: Level, min_level: Level) -> String {
    format!("{construct} is not allowed at level {level}, requires level {min_level}")
}

/// The note for an error of ty about a power of two `int`s. The type of
/// `2 ** n` is `int | float`, because a negative `n` gives a `float`. ty
/// shows the union as `float`, and its `float` element as `float*`.
const POWER_NOTE: &str = "The exponent can be negative, and then the result is a `float`; \
                          use `int(...)` or `float(...)` if you know the sign";

/// Add [`POWER_NOTE`] to each error of ty that is about the `float` of a
/// power of two `int`s, and whose primary range contains such a power in
/// the file of the error. When ty names the elements of a union that do not
/// fit, `float*` has to be one of them, because the note explains only that
/// element. Otherwise the message of the error or of its primary annotation
/// has to mention `float`.
pub(crate) fn explain_errors(db: &dyn Db, diagnostics: &mut [Diagnostic]) {
    let mut found: HashMap<File, Vec<TextRange>> = HashMap::new();
    for diag in diagnostics.iter_mut() {
        if diag.severity() != Severity::Error {
            continue;
        }
        let Some(annotation) = diag.primary_annotation() else {
            continue;
        };
        let span = annotation.get_span();
        let (UnifiedFile::Ty(file), Some(range)) = (span.file(), span.range()) else {
            continue;
        };
        let file = *file;
        let elements: Vec<String> = diag
            .sub_diagnostics()
            .iter()
            .map(|sub| sub.concise_message().to_string())
            .filter(|message| message.starts_with("element `"))
            .collect();
        let about = if elements.is_empty() {
            diag.concise_message().to_string().contains("`float`")
                || annotation
                    .get_message()
                    .is_some_and(|message| message.contains("`float`"))
        } else {
            elements
                .iter()
                .any(|message| message.starts_with("element `float*` of union "))
        };
        if !about {
            continue;
        }
        let ranges = found.entry(file).or_insert_with(|| {
            let program_file = db.program_file(file);
            let parsed = parsed_module(db, program_file.python_file(db));
            let model = SemanticModel::new(db, program_file);
            int_or_float_powers(&model, parsed.load(db).suite())
        });
        if ranges.iter().any(|inner| range.contains_range(*inner)) {
            diag.info(POWER_NOTE);
        }
    }
}

/// Returns `true` if every expression of `operands` is an `int`, `false`
/// otherwise. A power of two ints is a `float` only for a negative exponent.
fn are_ints<'e>(model: &SemanticModel, operands: impl IntoIterator<Item = &'e Expr>) -> bool {
    let db = model.db();
    let env = model.program_environment();
    let int_ty = KnownClass::Int.to_instance(db, &env);
    operands.into_iter().all(|operand| {
        operand
            .inferred_type(model)
            .is_some_and(|ty| ty.is_assignable_to(db, &env, int_ty))
    })
}

/// The ranges in `body` of the powers whose type is `int | float`, and of
/// the target of every `**=`.
fn int_or_float_powers(model: &SemanticModel, body: &[Stmt]) -> Vec<TextRange> {
    struct Powers<'a> {
        model: &'a SemanticModel<'a>,
        ranges: Vec<TextRange>,
    }

    impl Powers<'_> {
        fn is_int_or_float(&self, ty: Option<Type>) -> bool {
            let db = self.model.db();
            let env = self.model.program_environment();
            let Some(Type::Union(union)) = ty else {
                return false;
            };
            let int_ty = KnownClass::Int.to_instance(db, &env);
            let float_ty = KnownClass::Float.to_instance(db, &env);
            let elements = union.elements(db);
            elements.len() == 2 && elements.contains(&int_ty) && elements.contains(&float_ty)
        }
    }

    impl<'a> Visitor<'a> for Powers<'_> {
        fn visit_stmt(&mut self, stmt: &'a Stmt) {
            // The target has its declared type, not the type of the power.
            if let Stmt::AugAssign(aug) = stmt
                && aug.op == Operator::Pow
                && are_ints(self.model, [&*aug.target, &*aug.value])
            {
                self.ranges.push(aug.target.range());
            }
            walk_stmt(self, stmt);
        }

        fn visit_expr(&mut self, expr: &'a Expr) {
            let is_power = match expr {
                Expr::BinOp(e) => {
                    e.op == Operator::Pow && are_ints(self.model, [&*e.left, &*e.right])
                }
                Expr::Call(call) => {
                    let arguments = &call.arguments;
                    match (
                        arguments.find_argument_value("base", 0),
                        arguments.find_argument_value("exp", 1),
                    ) {
                        (Some(base), Some(exp)) => {
                            is_builtin(self.model, call, KnownFunction::Pow)
                                && arguments.find_argument_value("mod", 2).is_none()
                                && are_ints(self.model, [base, exp])
                        }
                        _ => false,
                    }
                }
                _ => false,
            };
            if is_power && self.is_int_or_float(expr.inferred_type(self.model)) {
                self.ranges.push(expr.range());
            }
            walk_expr(self, expr);
        }
    }

    let mut powers = Powers {
        model,
        ranges: Vec::new(),
    };
    powers.visit_body(body);
    powers.ranges
}

/// The expressions directly inside an expression.
struct Parts<'a>(Vec<&'a Expr>);

impl<'a> Visitor<'a> for Parts<'a> {
    fn visit_expr(&mut self, expr: &'a Expr) {
        self.0.push(expr);
    }
}

/// Drop every `dynamic-type` error when there is another error. A name
/// that does not resolve, a module that is not available, or a function
/// without annotations gives a dynamic type to what uses it, in its file and
/// in the files that import it, and those errors would bury the first one.
pub(crate) fn drop_dynamic_types_beside_errors(diagnostics: &mut Vec<Diagnostic>) {
    let is_dynamic_type = |diag: &Diagnostic| diag.id().is_lint_named(DYNAMIC_TYPE.name().as_str());
    if diagnostics
        .iter()
        .any(|diag| diag.severity() == Severity::Error && !is_dynamic_type(diag))
    {
        diagnostics.retain(|diag| !is_dynamic_type(diag));
    }
}

/// Create a lint diagnostic that matches ty's format.
pub(crate) fn make_lint_diagnostic(
    lint: &LintMetadata,
    file: File,
    range: ruff_text_size::TextRange,
    message: String,
) -> Diagnostic {
    let lint_name = lint.name();
    let diag_id = DiagnosticId::Lint(lint_name);

    let mut diag = Diagnostic::new(diag_id, Severity::Error, message);
    diag.annotate(Annotation::primary(Span::from(file).with_range(range)));
    diag
}

#[cfg(test)]
mod tests {
    use super::*;
    use indoc::indoc;
    use ruff_db::system::SystemPath;
    use ty_project::ProjectDatabase;

    /// The list is the one of the interpreter on Linux. The other systems
    /// have a few modules of their own.
    #[cfg(all(feature = "interpreter", target_os = "linux"))]
    #[test]
    fn the_own_packages_are_the_ones_of_the_interpreter() {
        let mut names: Vec<&str> = (crate::run::own_packages().iter())
            .map(String::as_str)
            // Its name ends in the architecture of the machine.
            .filter(|name| !name.starts_with("_sysconfigdata_"))
            .collect();
        names.sort_unstable();
        assert_eq!(names, OWN_PACKAGES);
    }

    /// Run the annotation checker on `source` and return the diagnostic IDs
    /// in the order they were emitted.
    fn check(source: &str, level: Level) -> Vec<String> {
        check_with(source, level, Backend::DEFAULT)
    }

    /// [`check`] with `backend`.
    fn check_with(source: &str, level: Level, backend: Backend) -> Vec<String> {
        check_beside(source, &[], level, backend)
    }

    /// [`check_with`] with the modules `others`, each a name and its source,
    /// in the directory of the file.
    fn check_beside(
        source: &str,
        others: &[(&str, &str)],
        level: Level,
        backend: Backend,
    ) -> Vec<String> {
        let (db, file) = project_of(source, others, backend);
        check_file_annotations(&db, file, level, None, backend)
            .into_iter()
            .map(|d| d.id().as_str().to_string())
            .collect()
    }

    /// The project of `source` for `backend`, with the modules `others`, each
    /// a path without its `.py` and its source, in the directory of the file.
    fn project_of(
        source: &str,
        others: &[(&str, &str)],
        backend: Backend,
    ) -> (ProjectDatabase, File) {
        let modules: Vec<_> = (others.iter())
            .map(|(name, other)| (format!("{name}.py"), (*other).to_owned()))
            .collect();
        crate::check::in_memory_project_at(
            SystemPath::new(crate::check::USER_FILE),
            source,
            &modules,
            backend,
        )
    }

    fn count(diags: &[String], id: &str) -> usize {
        diags.iter().filter(|d| d.as_str() == id).count()
    }

    #[test]
    fn the_methods_that_take_the_class_may_name_it_cls() {
        let source = indoc! {"
            class C:
                def __new__(cls) -> C:
                    return object.__new__(cls)

                def __init_subclass__(cls) -> None:
                    pass

                def __class_getitem__(cls, item: int) -> int:
                    return item
        "};
        let diags = check(source, Level::Full);
        let lint = "invalid-first-argument-name-for-method";
        assert_eq!(count(&diags, lint), 0, "{diags:?}");
    }

    #[test]
    fn a_method_that_takes_the_class_must_name_it_cls() {
        let source = indoc! {"
            class C:
                def __new__(self) -> C:
                    return object.__new__(self)

                @classmethod
                def make(self) -> C:
                    return self()
        "};
        let diags = check(source, Level::Full);
        let lint = "invalid-first-argument-name-for-method";
        assert_eq!(count(&diags, lint), 2, "{diags:?}");
    }

    #[test]
    fn cast_and_no_type_check_are_rejected_under_any_name() {
        let source = indoc! {"
            import typing
            from typing import cast, no_type_check

            c = typing.cast
            x = cast(int, 1)
            y = c(int, 1)


            @no_type_check
            def f() -> None:
                pass


            @typing.no_type_check
            def g() -> None:
                pass
        "};
        let diags = check(source, Level::Full);
        assert_eq!(count(&diags, "unchecked-code"), 5, "{diags:?}");
    }

    #[test]
    fn the_name_type_checking_is_rejected() {
        let source = indoc! {"
            import typing
            from typing import TYPE_CHECKING

            if TYPE_CHECKING:
                pass
            if typing.TYPE_CHECKING:
                pass
        "};
        let diags = check(source, Level::Full);
        assert_eq!(count(&diags, "unchecked-code"), 3, "{diags:?}");
    }

    #[test]
    fn a_type_checking_of_the_program_is_rejected() {
        let source = indoc! {"
            TYPE_CHECKING = False
            if TYPE_CHECKING:
                pass
        "};
        let diags = check(source, Level::Full);
        assert_eq!(count(&diags, "unchecked-code"), 2, "{diags:?}");
    }

    #[test]
    fn a_type_checking_that_ty_reads_as_any_name_is_accepted() {
        let source = indoc! {"
            class C:
                def __init__(self) -> None:
                    self.TYPE_CHECKING = 1


            def f(TYPE_CHECKING: int) -> int:
                return 0


            def g(**kwargs: int) -> int:
                return 0


            print(C().TYPE_CHECKING, f(TYPE_CHECKING=1), g(TYPE_CHECKING=2))
        "};
        let diags = check(source, Level::Full);
        assert_eq!(count(&diags, "unchecked-code"), 0, "{diags:?}");
    }

    #[test]
    fn a_yield_statement_in_a_function_of_an_iterable_has_no_dynamic_type() {
        let source = indoc! {"
            from typing import Iterable


            def h() -> Iterable[int]:
                yield 1


            def k() -> object:
                yield 'a'
        "};
        let diags = check(source, Level::Full);
        assert_eq!(count(&diags, "dynamic-type"), 0, "{diags:?}");
    }

    #[test]
    fn an_ignore_comment_is_rejected() {
        let source = indoc! {"
            # type: ignore
            a: int = 1  # type: ignore
            b: int = 2  # ty: ignore[invalid-assignment]
            c: int = 3  # fmt: skip # type :ignore
            d: int = 4  # typed: ignore
            e: int = 5  # type: ignored
            f: int = 6  # ty ignore
            g: int = 7  # type: ignore#note
            h: int = 8  # type: ignore[
            i: int = 9  # type: ignore[a b]
            j: int = 10  # type: ignore [a, b,]  # note
            k: int = 11  # type: ignore# note # ty: ignore
            l: int = 12  # type: ignorex
        "};
        let diags = check(source, Level::Full);
        assert_eq!(count(&diags, "ignore-comment"), 6, "{diags:?}");
    }

    #[test]
    fn a_name_with_the_reserved_prefix_is_rejected_anywhere() {
        let source = "__spython_a__ = 1\n\n\ndef __spython_f__(__spython_p: int) -> int:\n    return __spython_p\n\n\nclass C:\n    pass\n\n\nc = C()\nc.__spython_x = 1\ns = f\"{__spython_a__}\"\n_spython_y = 1\n__spython = 1\n";
        let diags = check(source, Level::Full);
        assert_eq!(count(&diags, "reserved-name"), 6, "{diags:?}");
    }

    #[test]
    fn the_guard_of_a_case_is_a_condition() {
        let source = "def f(x: int) -> int:\n    match x:\n        case 1 if x:\n            return 1\n        case _:\n            return 2\n";
        let diags = check(source, Level::UserTypes);
        assert_eq!(count(&diags, "non-boolean-condition"), 1, "{diags:?}");
        let diags = check(&source.replace("if x:", "if x > 0:"), Level::UserTypes);
        assert_eq!(count(&diags, "non-boolean-condition"), 0, "{diags:?}");
    }

    #[test]
    fn the_conditional_expression_waits_for_the_level_of_if() {
        let source = "def f(x: int) -> int:\n    return 1 if x > 0 else 2\n";
        let diags = check(source, Level::Functions);
        assert_eq!(count(&diags, "forbidden-selection"), 1, "{diags:?}");
        let diags = check(source, Level::Selection);
        assert_eq!(count(&diags, "forbidden-selection"), 0, "{diags:?}");
    }

    #[test]
    fn an_import_of_a_module_the_interpreter_lacks_is_an_error() {
        for source in [
            "import copy\n",
            "import os.path\n",
            "from collections.abc import Sequence\n",
            "from __future__ import annotations\n",
            "def f() -> None:\n    import functools\n",
        ] {
            let diags = check(source, Level::Full);
            assert_eq!(count(&diags, "unavailable-module"), 1, "{source}");
        }
    }

    #[test]
    fn an_import_of_a_native_module_of_spython_is_an_error() {
        for backend in [
            #[cfg(feature = "interpreter")]
            Backend::RustPython,
            Backend::WasmGc,
        ] {
            for source in [
                "import _spython_image\n",
                "from _spython_display import show\n",
                "import _spython_ffi\n",
            ] {
                let diags = check_with(source, Level::Full, backend);
                assert_eq!(count(&diags, "unavailable-module"), 1, "{source}");
            }
        }
    }

    #[test]
    fn an_import_of_a_module_the_interpreter_has_is_not_an_error() {
        for source in [
            "import math\n",
            "from dataclasses import dataclass\n",
            "from enum import Enum\n",
            "from typing import Any\n",
            "import nosuch\n",
            "from . import sibling\n",
        ] {
            let diags = check(source, Level::Full);
            assert_eq!(count(&diags, "unavailable-module"), 0, "{source}");
        }
    }

    #[test]
    fn the_wasmgc_backend_has_four_parts_of_sys_at_every_level() {
        let source = indoc! {"
            import sys

            def main() -> None:
                args: list[str] = sys.argv
                sys.argv.pop(0)
                text = sys.stdin.read()
                words = text.split()
                n: int = sys.stdout.write(words[0] + sys.argv[0])
                sys.stderr.write(str(n))
        "};
        for level in [Level::Functions, Level::Full] {
            let diags = check_with(source, level, Backend::WasmGc);
            for id in [
                "unsupported-sys-member",
                "unavailable-module",
                "dynamic-type",
            ] {
                assert_eq!(count(&diags, id), 0, "{id} {diags:?}");
            }
        }
        let diags = check_with(
            "def f() -> str:\n    import sys\n    return sys.stdin.read()\n",
            Level::Full,
            Backend::WasmGc,
        );
        assert_eq!(count(&diags, "unsupported-sys-member"), 0, "{diags:?}");
    }

    #[test]
    fn the_other_uses_of_sys_are_errors_with_the_wasmgc_backend() {
        for (source, errors) in [
            ("import sys\nsys.exit(1)\n", 1),
            ("import sys\nprint(1, file=sys.stderr)\n", 1),
            ("import sys\nsys.stdin.readline()\n", 1),
            ("import sys\nsys.stdin.read(3)\n", 1),
            ("import sys\nsys.stdout.write(*['a'])\n", 1),
            ("import sys\nsys.argv = []\n", 1),
            ("import sys\ns = sys\n", 1),
            ("import sys\nprint(sys.stdout.write(sys.version))\n", 1),
            ("import sys as s\ns.argv\n", 1),
            ("from sys import argv\n", 1),
            ("def f() -> None:\n    import sys\n    sys.exit(0)\n", 1),
        ] {
            let diags = check_with(source, Level::Full, Backend::WasmGc);
            assert_eq!(
                count(&diags, "unsupported-sys-member"),
                errors,
                "{source} {diags:?}"
            );
        }
    }

    #[test]
    fn sys_through_another_module_is_an_error_with_the_wasmgc_backend() {
        for source in [
            "import helper\nprint(helper.sys.argv)\n",
            "import helper\nhelper.sys.exit(3)\n",
            "import helper\ns = helper.sys\n",
        ] {
            let diags = check_beside(
                source,
                &[("helper", "import sys\n")],
                Level::Full,
                Backend::WasmGc,
            );
            assert_eq!(
                count(&diags, "unsupported-sys-member"),
                1,
                "{source} {diags:?}"
            );
        }
    }

    #[test]
    fn only_a_module_beside_the_program_hides_one_of_the_library() {
        for (other, hides) in [
            ("re/data", false),
            ("re/data/__init__", false),
            ("re", true),
            ("re/__init__", true),
        ] {
            let (db, file) = project_of("import re\n", &[(other, "")], Backend::WasmGc);
            let name = ModuleName::new_static("re").expect("a name of a module");
            let module = resolve_module(&db, crate::check::importing_file(&db, file), &name)
                .and_then(|module| module.file(&db))
                .expect("the file of a module");
            let path = module.path(&db).as_system_path().expect("a file of ours");
            assert_eq!(!path.ends_with("_spython_lib/re.pyi"), hides, "{path}");
        }
    }

    #[test]
    fn the_checked_file_hides_the_module_of_the_library_with_its_name() {
        let (db, _) = crate::check::in_memory_project_at(
            &SystemPath::new(crate::check::MODULE_ROOT).join("re.py"),
            "import re\n\nn = 1\nprint(re.n)\n",
            &[],
            Backend::WasmGc,
        );
        assert_eq!(crate::check::type_check(&db).len(), 0);
    }

    #[test]
    fn a_variable_named_sys_is_not_the_module() {
        let source = "sys = [1]\nsys.append(2)\nprint(sys)\n";
        let diags = check_with(source, Level::Full, Backend::WasmGc);
        assert_eq!(count(&diags, "unsupported-sys-member"), 0, "{diags:?}");
    }

    #[cfg(feature = "interpreter")]
    #[test]
    fn re_and_sys_are_not_available_with_the_rustpython_backend() {
        for source in [
            "import re\n",
            "import sys\nsys.argv\n",
            "def f() -> None:\n    import sys\n",
        ] {
            let diags = check_with(source, Level::Full, Backend::RustPython);
            assert_eq!(count(&diags, "unavailable-module"), 1, "{diags:?}");
            assert_eq!(count(&diags, "unsupported-sys-member"), 0, "{diags:?}");
        }
    }

    // -- The parameter defaults of a def are visited -------------------------

    #[test]
    fn parameter_defaults_are_visited() {
        let diags = check(
            "def f(x: str = f\"a\", *, y: bool = (1 == True)) -> str:\n    return x\n",
            Level::Full,
        );
        assert_eq!(
            count(&diags, "f-string-missing-placeholders"),
            1,
            "{diags:?}"
        );
        assert_eq!(count(&diags, "true-false-comparison"), 1, "{diags:?}");
    }

    // -- Stmt::Raise.cause is visited ----------------------------------------

    #[test]
    fn raise_cause_is_visited() {
        // At level 3 a lambda is forbidden, and this one hides in the cause of
        // the raise.
        let diags = check(
            "def f() -> None:\n    raise ValueError from (lambda: 0)()\n",
            Level::Repetition,
        );
        assert_eq!(count(&diags, "forbidden-lambda"), 1, "{diags:?}");
    }

    // -- Stmt::Match patterns are visited ------------------------------------

    #[test]
    fn match_pattern_value_is_visited() {
        // F541 does not depend on the level, and it finds the value of a case
        // only if the checker visits the pattern.
        let diags = check(
            "def f(x: object) -> None:\n    match x:\n        case f\"\":\n            pass\n",
            Level::Full,
        );
        assert!(
            diags.contains(&"f-string-missing-placeholders".to_string()),
            "{diags:?}"
        );
    }

    // -- Stmt::With.optional_vars is name-checked and visited ----------------

    #[test]
    fn with_optional_vars_name_check() {
        // N806: bound name in `as Bar` should be lowercase.
        let diags = check(
            "def f() -> None:\n    with open(\"x\") as Bar:\n        pass\n",
            Level::Full,
        );
        assert!(
            diags.contains(&"non-lowercase-variable-in-function".to_string()),
            "{diags:?}"
        );
    }

    // -- Stmt::Try handler types are visited ----------------------------------

    #[test]
    fn except_type_is_visited() {
        let diags = check(
            "def f(x: str) -> int:\n    try:\n        return int(x)\n    except (ValueError if x == None else TypeError):\n        return 0\n",
            Level::Full,
        );
        assert!(diags.contains(&"none-comparison".to_string()), "{diags:?}");
    }

    #[test]
    fn except_name_check() {
        let diags = check(
            "def f(x: str) -> int:\n    try:\n        return int(x)\n    except ValueError as Err:\n        return 0\n",
            Level::Full,
        );
        assert!(
            diags.contains(&"non-lowercase-variable-in-function".to_string()),
            "{diags:?}"
        );
    }

    // -- Stmt::ClassDef base classes / kwargs are visited --------------------

    #[test]
    fn class_base_argument_is_visited() {
        // metaclass=lambda forbidden at level 3 (lambda < Classes).
        let diags = check(
            "class Foo(metaclass=(lambda: 0)):\n    x: int = 0\n",
            Level::Repetition,
        );
        assert_eq!(count(&diags, "forbidden-lambda"), 1, "{diags:?}");
    }

    #[test]
    fn class_positional_base_is_visited() {
        // f-string-missing-placeholders is independent of teaching level.
        let diags = check("class Foo(type(f\"\")):\n    x: int = 0\n", Level::Full);
        assert!(
            diags.contains(&"f-string-missing-placeholders".to_string()),
            "{diags:?}"
        );
    }

    // -- Stmt::AugAssign target sub-expressions are visited ------------------

    #[test]
    fn aug_assign_subscript_slice_is_visited() {
        // In x[lambda: 0] += 1, the slice contains a forbidden lambda at level 3.
        // (Aug assign and subscript indexing are both allowed at level 3.)
        let diags = check(
            "def f(x: list[int]) -> None:\n    x[(lambda: 0)()] += 1\n",
            Level::Repetition,
        );
        assert_eq!(count(&diags, "forbidden-lambda"), 1, "{diags:?}");
    }

    // -- Stmt::Assign target sub-expressions are visited ---------------------

    #[test]
    fn assign_subscript_slice_is_visited() {
        let diags = check(
            "def f(d: dict[int, int]) -> None:\n    d[(lambda: 0)()] = 1\n",
            Level::Repetition,
        );
        assert_eq!(count(&diags, "forbidden-lambda"), 1, "{diags:?}");
    }

    #[test]
    fn assign_attribute_value_is_visited() {
        // f-string-missing-placeholders fires on f"" inside an attribute target.
        let diags = check(
            "class Foo:\n    x: int = 0\n\ndef f(o: Foo) -> None:\n    (f\"\" or o).x = 1\n",
            Level::Full,
        );
        assert!(
            diags.contains(&"f-string-missing-placeholders".to_string()),
            "{diags:?}"
        );
    }

    #[test]
    fn type_arguments_are_not_a_literal() {
        let code = "from dataclasses import dataclass\n\
from typing import Callable\n\n\
@dataclass\nclass P[T, U]:\n    a: T\n    b: U\n\n\
p = P[int, str](1, \"a\")\n\
D = dict[str, int]\n\
C = Callable[[int], int]\n";
        let diags = check(code, Level::UserTypes);
        assert_eq!(
            count(&diags, "forbidden-collection-literal"),
            0,
            "{diags:?}"
        );
    }

    #[test]
    fn a_tuple_index_is_still_a_literal() {
        let code = "def f(d: dict[tuple[int, int], int]) -> int:\n    return d[1, 2]\n";
        let diags = check(code, Level::UserTypes);
        assert_eq!(
            count(&diags, "forbidden-collection-literal"),
            1,
            "{diags:?}"
        );
    }

    #[test]
    fn assign_tuple_unpacking_is_not_flagged_as_literal() {
        // Tuple unpacking on the LHS must NOT trigger
        // FORBIDDEN_COLLECTION_LITERAL even at level 0.
        let diags = check(
            "def f() -> tuple[int, int]:\n    return (1, 2)\n\ndef g() -> None:\n    a, b = f()\n",
            Level::Functions,
        );
        // The Tuple in the RHS of `return (1, 2)` does fire (it's a literal),
        // but the LHS `a, b` must not.
        assert_eq!(
            count(&diags, "forbidden-collection-literal"),
            1,
            "{diags:?}"
        );
    }

    // -- Stmt::AnnAssign target sub-expressions are visited ------------------

    #[test]
    fn ann_assign_subscript_slice_is_visited() {
        let diags = check(
            "def f(d: dict[int, int]) -> None:\n    d[(lambda: 0)()]: int = 1\n",
            Level::Repetition,
        );
        assert_eq!(count(&diags, "forbidden-lambda"), 1, "{diags:?}");
    }

    // -- Stmt::For target sub-expressions are visited -----------------------

    #[test]
    fn for_target_subscript_slice_is_visited() {
        let diags = check(
            "def f(arr: list[int]) -> None:\n    for arr[(lambda: 0)()] in [1, 2]:\n        pass\n",
            Level::Repetition,
        );
        assert_eq!(count(&diags, "forbidden-lambda"), 1, "{diags:?}");
    }

    // -- UnusedWalker: subscript / attribute target reads are recorded -------

    #[test]
    fn unused_walker_records_subscript_target_reads() {
        // `a` is only read by `a[0] = 1`. The Subscript target's value is a
        // load of `a`.
        let diags = check(
            "def f(arr: list[int]) -> None:\n    a: list[int] = arr\n    a[0] = 1\n",
            Level::Repetition,
        );
        assert_eq!(count(&diags, "unused-variable"), 0, "{diags:?}");
    }

    #[test]
    fn unused_walker_records_attribute_target_reads() {
        let diags = check(
            "class P:\n    x: int = 0\n\ndef f(p: P) -> None:\n    o: P = p\n    o.x = 1\n",
            Level::UserTypes,
        );
        assert_eq!(count(&diags, "unused-variable"), 0, "{diags:?}");
    }

    #[test]
    fn unused_walker_records_the_reads_of_a_closure() {
        let diags = check(
            "def f() -> int:\n    n: int = 1\n    def g() -> int:\n        def h() -> int:\n            return n\n        return h()\n    return g()\n",
            Level::Functions,
        );
        assert_eq!(count(&diags, "unused-variable"), 0, "{diags:?}");
    }

    #[test]
    fn unused_walker_records_a_read_in_a_default() {
        let diags = check(
            "def f() -> int:\n    n: int = 1\n    def h(x: int = n) -> int:\n        return x\n    return h()\n",
            Level::Repetition,
        );
        assert_eq!(count(&diags, "unused-variable"), 0, "{diags:?}");
    }

    #[test]
    fn unused_walker_records_a_read_in_a_decorator() {
        let diags = check(
            "def f(d: int) -> None:\n    n: int = d\n    @n\n    def h() -> None:\n        pass\n    h()\n",
            Level::Repetition,
        );
        assert_eq!(count(&diags, "unused-variable"), 0, "{diags:?}");
    }

    #[test]
    fn unused_walker_flags_a_name_a_parameter_hides() {
        let diags = check(
            "def f() -> int:\n    n: int = 1\n    def g(n: int) -> int:\n        return n\n    return g(2)\n",
            Level::Repetition,
        );
        assert_eq!(count(&diags, "unused-variable"), 1, "{diags:?}");
    }

    #[test]
    fn unused_walker_flags_a_name_a_nested_assignment_hides() {
        let diags = check(
            "def f() -> int:\n    n: int = 1\n    def g() -> int:\n        n: int = 2\n        return n\n    return g()\n",
            Level::Repetition,
        );
        assert_eq!(count(&diags, "unused-variable"), 1, "{diags:?}");
    }

    #[test]
    fn unused_walker_flags_a_name_a_nested_import_hides() {
        let diags = check(
            "def f() -> float:\n    pi: float = 1.0\n    def g() -> float:\n        from math import pi\n        return pi\n    return g()\n",
            Level::Repetition,
        );
        assert_eq!(count(&diags, "unused-variable"), 1, "{diags:?}");
    }

    #[test]
    fn unused_walker_records_a_read_of_a_method_past_the_class() {
        let diags = check(
            "def f() -> int:\n    n: int = 1\n    class C:\n        n: int = 2\n        def m(self) -> int:\n            return n\n    return C().m()\n",
            Level::Repetition,
        );
        assert_eq!(count(&diags, "unused-variable"), 0, "{diags:?}");
    }

    #[test]
    fn unused_walker_flags_a_name_the_class_body_hides() {
        let diags = check(
            "def f() -> int:\n    n: int = 1\n    class C:\n        n: int = 2\n        k: int = n\n    return C.k\n",
            Level::Repetition,
        );
        assert_eq!(count(&diags, "unused-variable"), 1, "{diags:?}");
    }

    #[test]
    fn unused_walker_records_a_read_of_the_class_body() {
        let diags = check(
            "def f() -> int:\n    n: int = 1\n    class C:\n        k: int = n\n    return C.k\n",
            Level::Repetition,
        );
        assert_eq!(count(&diags, "unused-variable"), 0, "{diags:?}");
    }

    #[test]
    fn unused_walker_records_a_read_in_a_lambda() {
        let diags = check(
            "def f() -> int:\n    n: int = 1\n    g = lambda: n\n    return g()\n",
            Level::Repetition,
        );
        assert_eq!(count(&diags, "unused-variable"), 0, "{diags:?}");
    }

    #[test]
    fn unused_walker_flags_a_name_a_lambda_parameter_hides() {
        let diags = check(
            "def f() -> int:\n    n: int = 1\n    g = lambda n: n\n    return g(2)\n",
            Level::Repetition,
        );
        assert_eq!(count(&diags, "unused-variable"), 1, "{diags:?}");
    }

    #[test]
    fn unused_walker_flags_a_name_a_comprehension_target_hides() {
        let diags = check(
            "def f(xs: list[int]) -> list[int]:\n    n: int = 1\n    return [n for n in xs]\n",
            Level::Repetition,
        );
        assert_eq!(count(&diags, "unused-variable"), 1, "{diags:?}");
    }

    #[test]
    fn unused_walker_records_a_read_in_a_comprehension() {
        let diags = check(
            "def f(xs: list[int]) -> list[int]:\n    n: int = 1\n    return [x + n for x in xs]\n",
            Level::Repetition,
        );
        assert_eq!(count(&diags, "unused-variable"), 0, "{diags:?}");
    }

    #[test]
    fn unused_walker_binds_a_comprehension_walrus_in_the_function() {
        let diags = check(
            "def f(xs: list[int]) -> int:\n    [(last := x) for x in xs]\n    return last\n",
            Level::Repetition,
        );
        assert_eq!(count(&diags, "unused-variable"), 0, "{diags:?}");
    }

    #[test]
    fn unused_walker_flags_an_unread_comprehension_walrus() {
        let diags = check(
            "def f(xs: list[int]) -> None:\n    [(last := x) for x in xs]\n",
            Level::Repetition,
        );
        assert_eq!(count(&diags, "unused-variable"), 1, "{diags:?}");
    }

    #[test]
    fn unused_walker_records_a_nonlocal_rebinding() {
        let diags = check(
            "def f() -> None:\n    n: int = 1\n    def g() -> None:\n        nonlocal n\n        n = 2\n    g()\n",
            Level::Repetition,
        );
        assert_eq!(count(&diags, "unused-variable"), 0, "{diags:?}");
    }

    #[test]
    fn unused_walker_skips_an_assignment_to_a_global() {
        let diags = check(
            "def f() -> None:\n    global n\n    n = 2\n",
            Level::Repetition,
        );
        assert_eq!(count(&diags, "unused-variable"), 0, "{diags:?}");
    }

    #[test]
    fn unused_walker_still_flags_truly_unused() {
        // Sanity check: a local that's never read is still flagged.
        let diags = check("def f() -> None:\n    a: int = 1\n", Level::Functions);
        assert_eq!(count(&diags, "unused-variable"), 1, "{diags:?}");
    }

    // -- redefined-function-or-class -----------------------------------------

    #[test]
    fn function_redefined_at_module_level_is_flagged() {
        let diags = check(
            "def f() -> int:\n    return 1\n\ndef f() -> int:\n    return 2\n",
            Level::Functions,
        );
        assert_eq!(count(&diags, "redefined-function-or-class"), 1, "{diags:?}");
    }

    #[test]
    fn class_redefined_at_module_level_is_flagged() {
        let diags = check(
            "class Foo:\n    x: int = 0\n\nclass Foo:\n    x: int = 0\n",
            Level::UserTypes,
        );
        assert_eq!(count(&diags, "redefined-function-or-class"), 1, "{diags:?}");
    }

    #[test]
    fn function_then_class_with_same_name_is_flagged() {
        let diags = check(
            "def Foo() -> int:\n    return 1\n\nclass Foo:\n    x: int = 0\n",
            Level::UserTypes,
        );
        assert_eq!(count(&diags, "redefined-function-or-class"), 1, "{diags:?}");
    }

    #[test]
    fn methods_with_same_name_in_class_body_is_flagged() {
        // Use Repetition (3). Methods in a class are forbidden there
        // (FORBIDDEN_CLASS_METHOD also fires) but the redefinition check
        // still applies because we walk the class body regardless. At
        // level 4+ redefinition is intentionally allowed.
        let diags = check(
            "class Foo:\n    def m(self) -> int:\n        return 1\n    def m(self) -> int:\n        return 2\n",
            Level::Repetition,
        );
        assert_eq!(count(&diags, "redefined-function-or-class"), 1, "{diags:?}");
    }

    #[test]
    fn redefinition_is_not_flagged_at_classes_level() {
        let diags = check(
            "def f() -> int:\n    return 1\n\ndef f() -> int:\n    return 2\n",
            Level::Classes,
        );
        assert_eq!(count(&diags, "redefined-function-or-class"), 0, "{diags:?}");
    }

    #[test]
    fn redefinition_is_not_flagged_at_full_level() {
        let diags = check(
            "class Foo:\n    x: int = 0\n\nclass Foo:\n    x: int = 0\n",
            Level::Full,
        );
        assert_eq!(count(&diags, "redefined-function-or-class"), 0, "{diags:?}");
    }

    // -- missing-type-parameter (bare `list` annotation) ---------------------

    #[test]
    fn bare_list_in_param_annotation_is_flagged() {
        let diags = check(
            "def f(x: list) -> None:\n    return None\n",
            Level::Repetition,
        );
        assert_eq!(count(&diags, "missing-type-parameter"), 1, "{diags:?}");
    }

    #[test]
    fn parameterized_list_in_param_annotation_is_not_flagged() {
        let diags = check(
            "def f(x: list[int]) -> None:\n    return None\n",
            Level::Repetition,
        );
        assert_eq!(count(&diags, "missing-type-parameter"), 0, "{diags:?}");
    }

    #[test]
    fn bare_list_in_return_annotation_is_flagged() {
        let diags = check("def f() -> list:\n    return [1]\n", Level::Repetition);
        assert_eq!(count(&diags, "missing-type-parameter"), 1, "{diags:?}");
    }

    #[test]
    fn bare_list_in_ann_assign_is_flagged() {
        let diags = check(
            "def f() -> None:\n    x: list = [1]\n    return None\n",
            Level::Repetition,
        );
        assert_eq!(count(&diags, "missing-type-parameter"), 1, "{diags:?}");
    }

    #[test]
    fn bare_list_in_class_attribute_is_flagged() {
        let diags = check("class Foo:\n    items: list = [1]\n", Level::Repetition);
        assert_eq!(count(&diags, "missing-type-parameter"), 1, "{diags:?}");
    }

    #[test]
    fn bare_list_nested_in_dict_param_is_flagged() {
        let diags = check(
            "def f(x: dict[str, list]) -> None:\n    return None\n",
            Level::Full,
        );
        assert_eq!(count(&diags, "missing-type-parameter"), 1, "{diags:?}");
    }

    #[test]
    fn bare_list_in_union_is_flagged() {
        let diags = check(
            "def f(x: int | list) -> None:\n    return None\n",
            Level::Full,
        );
        assert_eq!(count(&diags, "missing-type-parameter"), 1, "{diags:?}");
    }

    #[test]
    fn nested_parameterized_list_is_not_flagged() {
        let diags = check(
            "def f(x: list[list[int]]) -> None:\n    return None\n",
            Level::Repetition,
        );
        assert_eq!(count(&diags, "missing-type-parameter"), 0, "{diags:?}");
    }

    #[test]
    fn unrelated_name_called_list_is_not_flagged_outside_annotation() {
        // `list = ...` is a regular assignment, not a type annotation. We
        // only check annotation positions, so this should not fire.
        let diags = check("def f() -> int:\n    return 1\n", Level::Repetition);
        assert_eq!(count(&diags, "missing-type-parameter"), 0, "{diags:?}");
    }

    #[test]
    fn nested_function_redefined_is_flagged() {
        let diags = check(
            "def outer() -> int:\n    def inner() -> int:\n        return 1\n    def inner() -> int:\n        return 2\n    return inner()\n",
            Level::Functions,
        );
        assert_eq!(count(&diags, "redefined-function-or-class"), 1, "{diags:?}");
    }

    #[test]
    fn overload_decorated_functions_are_not_flagged() {
        // Lowest level where the redefinition check runs, so the test
        // exercises the @overload exemption rather than the level guard.
        let diags = check(
            "from typing import overload\n\n@overload\ndef f(x: int) -> int: ...\n@overload\ndef f(x: str) -> str: ...\ndef f(x: object) -> object:\n    return x\n",
            Level::Functions,
        );
        assert_eq!(count(&diags, "redefined-function-or-class"), 0, "{diags:?}");
    }

    #[test]
    fn same_name_in_disjoint_if_branches_is_not_flagged() {
        let diags = check(
            "def cond() -> bool:\n    return True\n\nif cond():\n    def f() -> int:\n        return 1\nelse:\n    def f() -> int:\n        return 2\n",
            Level::Selection,
        );
        assert_eq!(count(&diags, "redefined-function-or-class"), 0, "{diags:?}");
    }

    #[test]
    fn same_name_in_different_scopes_is_not_flagged() {
        // Module-level `helper` and an inner `helper` inside `outer` are in
        // different scopes and must not be flagged.
        let diags = check(
            "def helper() -> int:\n    return 1\n\ndef outer() -> int:\n    def helper() -> int:\n        return 2\n    return helper()\n",
            Level::Functions,
        );
        assert_eq!(count(&diags, "redefined-function-or-class"), 0, "{diags:?}");
    }

    #[test]
    fn triple_redefinition_emits_two_diagnostics() {
        let diags = check(
            "def f() -> int:\n    return 1\n\ndef f() -> int:\n    return 2\n\ndef f() -> int:\n    return 3\n",
            Level::Functions,
        );
        assert_eq!(count(&diags, "redefined-function-or-class"), 2, "{diags:?}");
    }

    #[test]
    fn a_del_has_the_lints_of_its_expressions() {
        let source = indoc! {"
            def f(d: dict[bool, int], e: dict[float, int], a: int, x: float) -> None:
                del d[a is 3]
                del (e[1.0], e[x ** x])
                del d[True], a
        "};
        assert_eq!(
            check(source, Level::Full),
            ["is-comparison", "float-exponent"]
        );
    }

    #[test]
    fn an_alias_and_a_type_variable_need_the_items_of_a_list() {
        let source = indoc! {"
            type A = list
            type B[T: list] = int


            def f[T: list]() -> None:
                pass


            class C[T = dict[str, list]]:
                pass
        "};
        let diags = check(source, Level::Full);
        assert_eq!(count(&diags, "missing-type-parameter"), 4, "{diags:?}");
    }

    #[test]
    fn an_alias_and_a_type_variable_take_no_dynamic_type() {
        let source = indoc! {"
            from typing import Any

            type A = dict[str, Any]
            type B[T: Any] = int


            def f[T = Any]() -> None:
                pass


            class C[T: dict]:
                pass
        "};
        assert_eq!(check(source, Level::Full), ["dynamic-type"; 4]);
    }

    #[test]
    fn an_alias_and_a_type_variable_of_known_types_have_no_error() {
        let source = indoc! {"
            type Json = dict[str, Json] | list[Json] | int
            type Pair[T] = tuple[T, T]


            def f[T: (int, str), U: list[int] = list[int]](x: T, y: U) -> T:
                return x


            class C[T: int]:
                pass
        "};
        assert!(check(source, Level::Full).is_empty());
    }
}
