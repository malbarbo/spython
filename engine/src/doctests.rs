//! Doctest extraction, format validation, and type-check scaffolding.
//!
//! Walks the AST to find docstrings attached to the module, functions,
//! classes, and methods, and reads their examples with the grammar of the
//! runner in `doctest_runner.py`. A line that makes the runner refuse the
//! docstring, such as `>>>foo`, is reported here, where the student sees
//! where it is.
//!
//! A synthetic Python source can be assembled from a file's original text
//! plus one `def __spython_doctest_<N>__() -> None:` stub per snippet; that
//! synthetic source is then type-checked with the usual pipeline. Diagnostics
//! coming out of the synthetic functions are remapped back to the original
//! docstring locations via `SyntheticMap` / `remap_diagnostics`.

use std::borrow::Cow;
use std::collections::{BTreeSet, HashSet};

use icu_properties::props::{EnumeratedProperty as _, GeneralCategory, GeneralCategoryGroup};
use ruff_db::diagnostic::{Annotation, Diagnostic, DiagnosticId, Span};
use ruff_db::files::File;
use ruff_python_ast::helpers::any_over_expr;
use ruff_python_ast::token::TokenKind;
use ruff_python_ast::visitor::{
    Visitor, walk_except_handler, walk_expr, walk_parameter, walk_pattern, walk_stmt,
    walk_type_param,
};
use ruff_python_ast::{
    Alias, ExceptHandler, Expr, ExprContext, ExprStringLiteral, Identifier, Mod, ModModule,
    Parameter, Pattern, Stmt, TypeParam,
};
use ruff_python_parser::{
    Mode, ParseOptions, Parsed, parse_expression, parse_module, parse_unchecked,
};
use ruff_text_size::{Ranged, TextRange, TextSize};

use crate::checker::make_lint_diagnostic;

/// The source came in as one `String`, so it fits in the `u32` a `TextSize` holds.
fn text_size(offset: usize) -> TextSize {
    TextSize::try_from(offset).expect("a source under 4 GiB")
}

use crate::lints::{
    DOCTEST_DIRECTIVE, DOCTEST_INCONSISTENT_INDENTATION, DOCTEST_MALFORMED_PROMPT,
    DOCTEST_MULTIPLE_STATEMENTS, DOCTEST_NEVER_RUNS, DOCTEST_TEST_DICT, DOCTEST_UNDER_NAME_CHECK,
    RESERVED_NAME,
};
use crate::scope::Scope;

/// Prefix/suffix used for synthetic doctest wrapper functions. The checker
/// recognizes functions whose name matches `__spython_doctest_<N>__` and
/// relaxes the `BARE_EXPRESSION` lint inside them (so `>>> x` is allowed).
///
/// The name starts with [`library::RESERVED_PREFIX`], so the checker rejects a
/// function of the student with the same name.
pub const SYNTHETIC_FN_PREFIX: &str = "__spython_doctest_";
pub const SYNTHETIC_FN_SUFFIX: &str = "__";

/// The name of the synthetic function of the snippet `index`.
pub fn synthetic_fn_name(index: usize) -> String {
    format!("{SYNTHETIC_FN_PREFIX}{index}{SYNTHETIC_FN_SUFFIX}")
}

/// Returns `true` if `name` is one of the synthetic doctest wrapper
/// functions produced by `build_synthetic_source`.
pub fn is_synthetic_fn_name(name: &str) -> bool {
    let Some(rest) = name.strip_prefix(SYNTHETIC_FN_PREFIX) else {
        return false;
    };
    let Some(middle) = rest.strip_suffix(SYNTHETIC_FN_SUFFIX) else {
        return false;
    };
    !middle.is_empty() && middle.chars().all(|c| c.is_ascii_digit())
}

/// The examples of one docstring, which run one after the other in the
/// same namespace, so they are checked as one function body.
#[derive(Debug, Clone)]
pub struct DoctestSnippet {
    /// Where the `def` or the `class` of the docstring starts. `None` for the
    /// docstring of the module.
    pub definition: Option<TextSize>,
    /// Human-friendly name of the doctest's container: `"<module>"`, a
    /// function name, or `"Class.method"`. Used in diagnostic messages.
    pub owner: String,
    /// The source of the examples with the prompts removed, joined by `\n`.
    pub code: String,
    /// Where a diagnostic goes when it has no line of its own: the first
    /// line of code, or the whole docstring when `exact` is false.
    pub anchor_range: TextRange,
    /// For each line of `code`, where it is in the file.
    /// `line_ranges.len() == code.split('\n').count()`.
    pub line_ranges: Vec<TextRange>,
    /// Whether each line of `code` is the text of its range in the file. It
    /// is not when the docstring has an escape, a tab, or a second string,
    /// and then every range is the whole docstring.
    pub exact: bool,
    /// The examples, in order. Their lines, one after the other, are the
    /// lines of `code`.
    pub examples: Vec<Example>,
}

/// One example of a docstring, as `_parse` of the runner gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Example {
    /// How many lines of [`DoctestSnippet::code`] the example has.
    pub lines: usize,
    /// The code, which ends in a `\n`.
    pub source: String,
    /// The output that the example expects, which is empty or ends in a
    /// `\n`.
    pub want: String,
    /// The last lines of the traceback that the example expects, when
    /// `want` starts with the header of a traceback.
    pub exc_msg: Option<String>,
}

impl Example {
    fn new(parsed: &ParsedExample) -> Example {
        let mut source = parsed
            .code
            .iter()
            .map(|(_, code)| code.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        if !source.ends_with('\n') {
            source.push('\n');
        }
        let mut exc_msg = exc_msg(&parsed.want);
        if let Some(exc_msg) = &mut exc_msg
            && !exc_msg.ends_with('\n')
        {
            exc_msg.push('\n');
        }
        let mut want = parsed.want.clone();
        if !want.is_empty() && !want.ends_with('\n') {
            want.push('\n');
        }
        Example {
            lines: parsed.code.len(),
            source,
            want,
            exc_msg,
        }
    }
}

/// The exception that `want` expects, as `_exc_msg` of the runner reads it.
/// It is everything from the first line that starts with a letter, a digit
/// or `_` after the header of a traceback, and `None` for a `want` without
/// the header.
fn exc_msg(want: &str) -> Option<String> {
    const HEADERS: [&str; 2] = [
        "Traceback (most recent call last):",
        "Traceback (innermost last):",
    ];
    let lines: Vec<&str> = want.split('\n').collect();
    let first = lines.first()?;
    // The runner tries every header, and the last one that fits decides.
    let rest = HEADERS
        .iter()
        .filter_map(|header| first.strip_prefix(header))
        .next_back()?;
    if !rest.chars().all(is_py_space) {
        return None;
    }
    let at = lines.iter().skip(1).position(|line| {
        line.chars()
            .next()
            .is_some_and(|c| is_py_alnum(c) || c == '_')
    })?;
    Some(lines.get(at + 1..)?.join("\n"))
}

/// Returns `true` if `str.isalnum` accepts `c`, which is a letter or a
/// number in the categories of Unicode, `false` otherwise.
fn is_py_alnum(c: char) -> bool {
    GeneralCategoryGroup::Letter
        .union(GeneralCategoryGroup::Number)
        .contains(GeneralCategory::for_char(c))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MalformedKind {
    /// `>>>x`.
    Primary,
    /// A `>>>` with nothing after it, which the runner skips.
    EmptyPrompt,
    /// `...x`.
    Continuation,
    /// A `...` that does not start in the column of its `>>>`.
    ContinuationIndent,
    /// A line of output indented less than its `>>>`.
    OutputIndent,
    /// A `# doctest:` directive, which the runner does not follow.
    Directive,
    /// A second statement on a later line of the same example, which the
    /// runner refuses.
    SecondStatement,
    /// A `>>>` with a `...` whose lines are only comments or blank, which the
    /// runner refuses.
    NoStatement,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoctestProblemKind {
    /// A line that makes the runner refuse its docstring, or a `>>>` with no
    /// example, which the runner skips.
    Malformed(MalformedKind),
    /// A docstring with examples that the runner never gets, because it
    /// belongs to a definition inside a function.
    NeverRuns,
    /// A place that binds the name `__test__`, whose doctests the stdlib runs
    /// and the runner does not.
    TestDict,
    /// A docstring with examples that the runner never gets, because it
    /// belongs to a definition under a check of `__name__`, which the `test`
    /// command and the page answer differently.
    UnderNameCheck,
}

/// What is wrong with the doctests at `range`.
#[derive(Debug, Clone)]
pub struct DoctestProblem {
    pub range: TextRange,
    pub kind: DoctestProblemKind,
}

/// Result of walking a module for doctests.
#[derive(Debug, Default)]
pub struct DoctestExtraction {
    pub snippets: Vec<DoctestSnippet>,
    /// The problems, in the order of the variants of [`DoctestProblemKind`].
    pub problems: Vec<DoctestProblem>,
    /// The name of the owner and the value of each docstring that the runner
    /// gets, in the order of the source.
    pub docstrings: Vec<(String, String)>,
}

impl DoctestExtraction {
    fn problem(&mut self, range: TextRange, kind: DoctestProblemKind) {
        self.problems.push(DoctestProblem { range, kind });
    }
}

/// Walk `module` looking for docstrings and extract doctest snippets from them.
/// `source` must be the exact source text the module was parsed from.
pub fn extract_doctests(module: &ModModule, source: &str) -> DoctestExtraction {
    let mut visitor = DoctestVisitor {
        source,
        scope: MODULE_OWNER.to_owned(),
        reachable: true,
        under_name_check: false,
        out: DoctestExtraction::default(),
    };
    visitor.docstring(None, &module.body);
    visitor.visit_body(&module.body);
    let mut test_dict = TestDictVisitor::default();
    test_dict.visit_body(&module.body);
    let mut out = visitor.out;
    for range in test_dict.bindings {
        out.problem(range, DoctestProblemKind::TestDict);
    }
    out.problems.sort_by_key(|problem| match problem.kind {
        DoctestProblemKind::Malformed(_) => 0,
        DoctestProblemKind::NeverRuns => 1,
        DoctestProblemKind::TestDict => 2,
        DoctestProblemKind::UnderNameCheck => 3,
    });
    out
}

/// The name of the dictionary of extra doctests in the stdlib.
const TEST_DICT: &str = "__test__";

/// Collects every place that binds [`TEST_DICT`], in any scope, since a
/// student has no other reason to use the name.
#[derive(Default)]
struct TestDictVisitor {
    bindings: Vec<TextRange>,
}

impl TestDictVisitor {
    fn bind(&mut self, name: &Identifier) {
        if name.as_str() == TEST_DICT {
            self.bindings.push(name.range());
        }
    }
}

impl<'a> Visitor<'a> for TestDictVisitor {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        match stmt {
            Stmt::FunctionDef(func) => self.bind(&func.name),
            Stmt::ClassDef(cls) => self.bind(&cls.name),
            _ => {}
        }
        walk_stmt(self, stmt);
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        if let Expr::Name(name) = expr
            && name.ctx == ExprContext::Store
            && name.id.as_str() == TEST_DICT
        {
            self.bindings.push(name.range());
        }
        walk_expr(self, expr);
    }

    fn visit_alias(&mut self, alias: &'a Alias) {
        // `import a.b` binds `a`.
        let bound = match &alias.asname {
            Some(asname) => asname.as_str(),
            None => alias.name.as_str().split('.').next().unwrap_or_default(),
        };
        if bound == TEST_DICT {
            self.bindings.push(alias.range());
        }
    }

    fn visit_parameter(&mut self, parameter: &'a Parameter) {
        self.bind(&parameter.name);
        walk_parameter(self, parameter);
    }

    fn visit_except_handler(&mut self, handler: &'a ExceptHandler) {
        let ExceptHandler::ExceptHandler(h) = handler;
        if let Some(name) = &h.name {
            self.bind(name);
        }
        walk_except_handler(self, handler);
    }

    fn visit_pattern(&mut self, pattern: &'a Pattern) {
        let name = match pattern {
            Pattern::MatchAs(p) => p.name.as_ref(),
            Pattern::MatchStar(p) => p.name.as_ref(),
            Pattern::MatchMapping(p) => p.rest.as_ref(),
            _ => None,
        };
        if let Some(name) = name {
            self.bind(name);
        }
        walk_pattern(self, pattern);
    }

    fn visit_type_param(&mut self, type_param: &'a TypeParam) {
        self.bind(type_param.name());
        walk_type_param(self, type_param);
    }
}

/// The docstrings of `source` that the runner gets, as the pairs of
/// [`DoctestExtraction::docstrings`], or `None` for a source that does not
/// parse.
pub fn docstrings(source: &str) -> Option<Vec<(String, String)>> {
    let parsed = parse_module(source).ok()?;
    Some(extract_doctests(parsed.syntax(), source).docstrings)
}

/// The owner of the docstring of the module. No function or class can have
/// this name.
const MODULE_OWNER: &str = "<module>";

/// Walks the module collecting doctests from docstrings on the module,
/// functions, and classes. Tracks the qualified scope name (`"<module>"`,
/// `"func"`, `"Class.method"`, …) for snippet ownership.
struct DoctestVisitor<'a> {
    source: &'a str,
    scope: String,
    /// Whether the runner gets the docstrings of the definitions here: at the
    /// top of the module or of a class, and not in the body of a function,
    /// whose names do not exist where the examples run.
    reachable: bool,
    /// Whether a definition here exists only for one answer to a check of
    /// `__name__`.
    under_name_check: bool,
    out: DoctestExtraction,
}

impl DoctestVisitor<'_> {
    /// Push a child name onto the scope: `<module>` → `name`, otherwise
    /// `parent` → `parent.name`. Returns the previous scope to restore.
    fn enter_scope(&mut self, name: &str) -> String {
        let new_scope = if self.scope == MODULE_OWNER {
            name.to_owned()
        } else {
            format!("{}.{}", self.scope, name)
        };
        std::mem::replace(&mut self.scope, new_scope)
    }

    /// Read the docstring of `body`, a string as its first statement, as the
    /// compiler takes it. `definition` is where the `def` or the `class` of
    /// `body` starts, and `None` for the module.
    fn docstring(&mut self, definition: Option<TextSize>, body: &[Stmt]) {
        let Some(Stmt::Expr(expr_stmt)) = body.first() else {
            return;
        };
        let Expr::StringLiteral(s) = &*expr_stmt.value else {
            return;
        };
        let doc = clean_doc(&docstring_value(s, self.source));
        if self.reachable && !self.under_name_check {
            scan_docstring(s, &doc, self.source, &self.scope, definition, &mut self.out);
            self.out.docstrings.push((self.scope.clone(), doc));
            return;
        }
        let parsed = parse_doc(&doc);
        if parsed.examples.is_empty() && parsed.malformed.is_empty() {
            return;
        }
        let kind = if self.reachable {
            DoctestProblemKind::UnderNameCheck
        } else {
            DoctestProblemKind::NeverRuns
        };
        self.out.problem(s.range(), kind);
    }
}

impl<'a> Visitor<'a> for DoctestVisitor<'_> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        match stmt {
            Stmt::FunctionDef(func) => {
                let prev = self.enter_scope(func.name.as_str());
                self.docstring(Some(func.start()), &func.body);
                let reachable = std::mem::replace(&mut self.reachable, false);
                self.visit_body(&func.body);
                self.reachable = reachable;
                self.scope = prev;
            }
            Stmt::ClassDef(cls) => {
                let prev = self.enter_scope(cls.name.as_str());
                self.docstring(Some(cls.start()), &cls.body);
                self.visit_body(&cls.body);
                self.scope = prev;
            }
            // The `test` command runs the file under a name of its own, and
            // the page as `__main__`.
            Stmt::If(_) | Stmt::While(_) | Stmt::Match(_) if mentions_name(stmt) => {
                let under = std::mem::replace(&mut self.under_name_check, true);
                walk_stmt(self, stmt);
                self.under_name_check = under;
            }
            // A definition under an `if`, a `try`, or a loop is still an
            // attribute of the module or of the class.
            _ => walk_stmt(self, stmt),
        }
    }

    // No expression holds a definition with a docstring.
    fn visit_expr(&mut self, _expr: &'a Expr) {}
}

/// Returns `true` if a condition of `stmt`, an `if`, a `while`, or a
/// `match`, reads `__name__`, `false` otherwise.
fn mentions_name(stmt: &Stmt) -> bool {
    let reads_name = |expr: &Expr| {
        any_over_expr(
            expr,
            |e| matches!(e, Expr::Name(name) if name.id.as_str() == "__name__"),
        )
    };
    match stmt {
        Stmt::If(s) => {
            reads_name(&s.test)
                || s.elif_else_clauses
                    .iter()
                    .any(|clause| clause.test.as_ref().is_some_and(reads_name))
        }
        Stmt::While(s) => reads_name(&s.test),
        Stmt::Match(s) => {
            reads_name(&s.subject)
                || s.cases
                    .iter()
                    .any(|case| case.guard.as_deref().is_some_and(reads_name))
        }
        _ => false,
    }
}

/// Read the examples of the docstring `s` the way the runner does, from
/// `doc`, the value the interpreter gives the docstring. It belongs to
/// `owner`, at `definition`, as [`DoctestSnippet`] says.
fn scan_docstring(
    s: &ExprStringLiteral,
    doc: &str,
    source: &str,
    owner: &str,
    definition: Option<TextSize>,
    out: &mut DoctestExtraction,
) {
    let mut parsed = parse_doc(doc);
    let lines = raw_lines(s, source);
    let range_of = |line: usize| {
        lines
            .as_ref()
            .and_then(|lines| lines.get(line).copied())
            .unwrap_or(s.range())
    };

    for &(line, kind) in &parsed.malformed {
        out.problem(range_of(line), DoctestProblemKind::Malformed(kind));
    }

    // An example without a statement leaves nothing to check.
    parsed.examples.retain(|example| {
        let error = statement_count_error(&example.code);
        if let Some((line, kind)) = error {
            out.problem(range_of(line), DoctestProblemKind::Malformed(kind));
        }
        !matches!(error, Some((_, MalformedKind::NoStatement)))
    });

    let code_lines: Vec<&(usize, String)> = parsed
        .examples
        .iter()
        .flat_map(|example| &example.code)
        .collect();
    for (line, code) in &code_lines {
        if has_directive(code) {
            let kind = DoctestProblemKind::Malformed(MalformedKind::Directive);
            out.problem(range_of(*line), kind);
        }
    }
    let line_ranges: Vec<TextRange> = code_lines
        .iter()
        .map(|(line, code)| match &lines {
            // The code is what is left of the line once the margin, the
            // indentation, and the prompt are gone, so it ends the line.
            Some(_) => {
                let line = range_of(*line);
                TextRange::new(line.end() - text_size(code.len()), line.end())
            }
            None => s.range(),
        })
        .collect();
    let Some(&anchor_range) = line_ranges.first() else {
        return;
    };
    out.snippets.push(DoctestSnippet {
        definition,
        owner: owner.to_owned(),
        code: code_lines
            .iter()
            .map(|(_, code)| code.as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        anchor_range,
        line_ranges,
        exact: lines.is_some(),
        examples: parsed.examples.iter().map(Example::new).collect(),
    });
}

/// The value of the docstring `s` as the interpreter has it. RustPython
/// turns each `\r\n` of the source into `\n` before it parses, and the value
/// that the parser gives keeps the line endings of the text it reads.
fn docstring_value<'a>(s: &'a ExprStringLiteral, source: &str) -> Cow<'a, str> {
    let Some(text) = source.get(std::ops::Range::<usize>::from(s.range())) else {
        return Cow::Borrowed(s.value.to_str());
    };
    if !text.contains("\r\n") {
        return Cow::Borrowed(s.value.to_str());
    }
    match parse_expression(&text.replace("\r\n", "\n")).map(|parsed| parsed.into_expr()) {
        Ok(Expr::StringLiteral(normalized)) => Cow::Owned(normalized.value.to_str().to_owned()),
        // The text parsed once as a string, and has only lost some `\r`.
        _ => Cow::Owned(s.value.to_str().replace("\r\n", "\n")),
    }
}

/// The range in `source` of each line of the docstring `s`, without its line
/// ending, or `None` when a line of the source is not the line of the value
/// that [`clean_doc`] starts from: a docstring of several strings, one with
/// an escape, or one with a tab, which `clean_doc` expands.
fn raw_lines(s: &ExprStringLiteral, source: &str) -> Option<Vec<TextRange>> {
    if s.value.is_implicit_concatenated() {
        return None;
    }
    let content = s.value.iter().next()?.content_range();
    let start: usize = content.start().into();
    let raw = source.get(start..usize::from(content.end()))?;
    if raw.contains('\t') {
        return None;
    }
    // A `\r\n` ends a line as `\n` does, as [`docstring_value`] reads it.
    let mut ranges = Vec::new();
    let mut texts = Vec::new();
    let mut line_start = 0;
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i <= bytes.len() {
        let end_of_line = match bytes.get(i) {
            None => Some(0),
            Some(b'\n') => Some(1),
            Some(b'\r') if bytes.get(i + 1) == Some(&b'\n') => Some(2),
            Some(_) => None,
        };
        match end_of_line {
            Some(width) => {
                texts.push(&raw[line_start..i]);
                ranges.push(TextRange::new(
                    text_size(start + line_start),
                    text_size(start + i),
                ));
                i += width.max(1);
                line_start = i;
            }
            None => i += 1,
        }
    }
    let value = docstring_value(s, source);
    let value: Vec<&str> = value.split('\n').collect();
    (texts == value).then_some(ranges)
}

/// The docstring the compiler stores for `doc`, with the tabs expanded and
/// the margin of the lines after the first removed.
// From `clean_doc` in the codegen of RustPython, which runs the doctests.
fn clean_doc(doc: &str) -> String {
    let doc = expand_tabs(doc, 8);
    let margin = doc
        .split('\n')
        .skip(1)
        .filter(|line| line.chars().any(|c| c != ' '))
        .map(|line| line.chars().take_while(|c| *c == ' ').count())
        .min()
        .unwrap_or(0);

    let mut cleaned = String::with_capacity(doc.len());
    if let Some(first_line) = doc.split('\n').next() {
        let trimmed = first_line.trim_start();
        if trimmed.len() == first_line.len() && margin == 0 {
            return doc;
        }
        cleaned.push_str(trimmed);
    }
    for line in doc.split('\n').skip(1) {
        cleaned.push('\n');
        let skip = line.chars().take(margin).take_while(|c| *c == ' ').count();
        cleaned.push_str(&line[skip..]);
    }
    cleaned
}

// From `expandtabs` in the codegen of RustPython.
fn expand_tabs(input: &str, tab_stop: usize) -> String {
    let mut expanded = String::with_capacity(input.len());
    let mut tab_size = tab_stop;
    let mut col_count = 0usize;
    for ch in input.chars() {
        match ch {
            '\t' => {
                let num_spaces = tab_size - col_count;
                col_count += num_spaces;
                expanded.push_str(&" ".repeat(num_spaces));
            }
            '\r' | '\n' => {
                expanded.push(ch);
                col_count = 0;
                tab_size = 0;
            }
            _ => {
                expanded.push(ch);
                col_count += 1;
            }
        }
        if col_count >= tab_size {
            tab_size += tab_stop;
        }
    }
    expanded
}

/// The examples of a docstring, and the lines that make the docstring
/// malformed, by the index of the line.
#[derive(Debug, Default)]
struct ParsedDoc {
    examples: Vec<ParsedExample>,
    malformed: Vec<(usize, MalformedKind)>,
}

#[derive(Debug)]
struct ParsedExample {
    /// Each line of the code without its prompt, with the index of the
    /// line in the docstring.
    code: Vec<(usize, String)>,
    /// The lines of the output without the indentation of the example,
    /// joined by `\n`.
    want: String,
}

/// Read the examples of `doc`, a docstring as [`clean_doc`] leaves it, with
/// the grammar of `_parse` in `doctest_runner.py`, which follows
/// `DocTestParser` of the stdlib `doctest`.
///
/// The runner stops at the first line it refuses, and this goes on, so the
/// student sees every such line at once. A `>>>` with nothing after it, which
/// the runner skips, is malformed here, because it is almost always a test
/// the student forgot to write.
fn parse_doc(doc: &str) -> ParsedDoc {
    let all: Vec<&str> = doc.split('\n').collect();
    let margin = min_indent(&all);
    let lines: Vec<&str> = all.iter().map(|line| skip_chars(line, margin)).collect();
    let mut parsed = ParsedDoc::default();
    let mut i = 0;
    while let Some(line) = lines.get(i) {
        let Some(indent) = ps1_indent(line) else {
            i += 1;
            continue;
        };
        let start = i;
        i += 1;
        while lines
            .get(i)
            .is_some_and(|line| line.trim_start_matches(' ').starts_with("..."))
        {
            i += 1;
        }
        let source_end = i;
        while lines
            .get(i)
            .is_some_and(|line| !line.trim_matches(' ').is_empty() && ps1_indent(line).is_none())
        {
            i += 1;
        }

        let source_lines = lines.get(start..source_end).unwrap_or_default();
        let prefix = " ".repeat(indent);
        let malformed_before = parsed.malformed.len();
        for (k, line) in source_lines.iter().enumerate() {
            // The runner checks the space first, at the column of the space
            // after the `>>>`, so a `...` out of line fails that check too,
            // with a message that does not say what is wrong.
            if k > 0 && !line.is_empty() && !line.starts_with(&format!("{prefix}.")) {
                parsed
                    .malformed
                    .push((start + k, MalformedKind::ContinuationIndent));
            } else if line.chars().nth(indent + 3).is_some_and(|c| c != ' ') {
                let kind = if k == 0 {
                    MalformedKind::Primary
                } else {
                    MalformedKind::Continuation
                };
                parsed.malformed.push((start + k, kind));
            }
        }
        // The code of a line with a malformed prompt is not what the student
        // meant, and checking it would only add errors about the wrong text.
        let source_is_malformed = parsed.malformed.len() > malformed_before;
        for (k, line) in lines
            .get(source_end..i)
            .unwrap_or_default()
            .iter()
            .enumerate()
        {
            if !line.is_empty() && !line.starts_with(&prefix) {
                parsed
                    .malformed
                    .push((source_end + k, MalformedKind::OutputIndent));
            }
        }

        let code: Vec<(usize, String)> = source_lines
            .iter()
            .enumerate()
            .map(|(k, line)| (start + k, skip_chars(line, indent + 4).to_owned()))
            .collect();
        let source = code
            .iter()
            .map(|(_, code)| code.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        if source_is_malformed {
            continue;
        }
        if is_blank_or_comment(&source) {
            if source.chars().all(is_py_space) {
                parsed.malformed.push((start, MalformedKind::EmptyPrompt));
            }
        } else {
            let want = lines
                .get(source_end..i)
                .unwrap_or_default()
                .iter()
                .map(|line| skip_chars(line, indent))
                .collect::<Vec<_>>()
                .join("\n");
            parsed.examples.push(ParsedExample { code, want });
        }
    }
    parsed
}

/// What is wrong with the number of statements of `example`, with the line of
/// the docstring where it is: the first line of an example without a
/// statement, or the line where a second one starts, after the line of the
/// first. The runner compiles an example in single mode, which takes one
/// statement, and RustPython refuses the second one, as
/// `single_mode_body_error` in its compiler says. A source that does not
/// parse is left to the type check.
fn statement_count_error(example: &[(usize, String)]) -> Option<(usize, MalformedKind)> {
    let source = example
        .iter()
        .map(|(_, code)| code.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let parsed = parse_module(&source).ok()?;
    let body = &parsed.syntax().body;
    let Some(first) = body.first() else {
        return (example.first()).map(|(line, _)| (*line, MalformedKind::NoStatement));
    };
    let first = usize::from(first.start());
    body.iter().skip(1).find_map(|stmt| {
        let start = usize::from(stmt.start());
        let between = source.get(first..start)?;
        if !between.contains(['\n', '\r']) {
            return None;
        }
        let line = source.get(..start)?.matches('\n').count();
        (example.get(line)).map(|(line, _)| (*line, MalformedKind::SecondStatement))
    })
}

/// Returns `true` if `code` holds a `# doctest:` directive, `false`
/// otherwise. The test is the one of the stdlib, which takes a `#` with a
/// quote after it on the line for one inside a string.
fn has_directive(code: &str) -> bool {
    code.match_indices('#').any(|(at, _)| {
        let rest = code.get(at + 1..).unwrap_or_default();
        rest.trim_start_matches(is_py_space)
            .strip_prefix("doctest:")
            .is_some_and(|options| !options.contains(['\'', '"']))
    })
}

/// The indentation of `line` if it starts with `>>>`, `None` otherwise.
fn ps1_indent(line: &str) -> Option<usize> {
    let rest = line.trim_start_matches(' ');
    rest.starts_with(">>>").then(|| line.len() - rest.len())
}

/// The smallest indentation of a line that is not blank.
fn min_indent(lines: &[&str]) -> usize {
    lines
        .iter()
        .filter_map(|line| {
            let rest = line.trim_start_matches(' ');
            let first = rest.chars().next()?;
            (!is_py_space(first)).then(|| line.len() - rest.len())
        })
        .min()
        .unwrap_or(0)
}

/// Returns `true` if `source` is one line that is blank or only a comment,
/// `false` otherwise.
fn is_blank_or_comment(source: &str) -> bool {
    let source = source.strip_suffix('\n').unwrap_or(source);
    if source.contains('\n') {
        return false;
    }
    let rest = source.trim_start_matches(' ');
    rest.is_empty() || rest.starts_with('#')
}

/// `line` without its first `n` characters, as `line[n:]` in Python.
fn skip_chars(line: &str, n: usize) -> &str {
    line.char_indices()
        .nth(n)
        .map_or("", |(offset, _)| line.get(offset..).unwrap_or_default())
}

/// Returns `true` if Python's `str.isspace` holds for `c`, `false` otherwise.
/// Python also counts the separators U+001C to U+001F as space.
fn is_py_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// The diagnostic of `problem`, found in `file`.
pub fn problem_diagnostic(file: File, problem: &DoctestProblem) -> Diagnostic {
    let (lint, msg) = match problem.kind {
        DoctestProblemKind::NeverRuns => (
            &DOCTEST_NEVER_RUNS,
            "Doctest inside a function never runs: move the definition to the top of the module or of a class",
        ),
        DoctestProblemKind::TestDict => (
            &DOCTEST_TEST_DICT,
            "`spython test` does not run the doctests of `__test__`: put them in a docstring",
        ),
        DoctestProblemKind::UnderNameCheck => (
            &DOCTEST_UNDER_NAME_CHECK,
            "Doctest under a check of `__name__` never runs: move the definition out of the check",
        ),
        DoctestProblemKind::Malformed(kind) => match kind {
            MalformedKind::Primary | MalformedKind::EmptyPrompt => (
                &DOCTEST_MALFORMED_PROMPT,
                "Doctest prompt must be followed by a single space: change `>>>x` to `>>> x`",
            ),
            MalformedKind::Continuation => (
                &DOCTEST_MALFORMED_PROMPT,
                "Doctest continuation must be followed by a single space: change `...x` to `... x`",
            ),
            MalformedKind::ContinuationIndent => (
                &DOCTEST_INCONSISTENT_INDENTATION,
                "Doctest continuation `...` must start in the column of its `>>>`",
            ),
            MalformedKind::OutputIndent => (
                &DOCTEST_INCONSISTENT_INDENTATION,
                "Doctest output must not start to the left of its `>>>`",
            ),
            MalformedKind::Directive => (
                &DOCTEST_DIRECTIVE,
                "spython runs doctests with no options: remove the `# doctest:` comment",
            ),
            MalformedKind::SecondStatement => (
                &DOCTEST_MULTIPLE_STATEMENTS,
                "A doctest example holds one statement: start this one with its own `>>>`",
            ),
            MalformedKind::NoStatement => (
                &DOCTEST_MALFORMED_PROMPT,
                "A doctest example holds one statement: this one has only comments and blank lines",
            ),
        },
    };
    make_lint_diagnostic(lint, file, problem.range, msg.to_string())
}

/// Indent (in bytes) prepended to each snippet body line by
/// `build_synthetic_source`, but to a line that starts inside a string, whose
/// value it would change. The body bytes that follow are byte-identical to
/// the original docstring content, so byte offsets within the body translate
/// 1:1 between the synthetic source and the original line range.
const SYNTHETIC_BODY_INDENT: u32 = 4;

/// Remap a synthetic `prim_range` to a sub-range of `line_range` in the
/// original source, which has no `indent` at the start of the line,
/// preserving column information when both endpoints lie on the same
/// synthetic body line. If the diagnostic spans multiple synthetic lines,
/// the end is clamped to the end of `line_range`.
fn remap_range_within_line(
    prim_range: TextRange,
    line_idx: usize,
    line_starts: &[u32],
    line_range: TextRange,
    indent: u32,
) -> TextRange {
    let byte_to_line = |byte: u32| line_starts.partition_point(|start| *start <= byte) - 1;
    let line_start = line_starts.get(line_idx).copied().unwrap_or(0);
    let body_len: u32 = line_range.len().into();
    let prim_start: u32 = prim_range.start().into();
    let prim_end: u32 = prim_range.end().into();

    let col = |byte: u32| {
        byte.saturating_sub(line_start)
            .saturating_sub(indent)
            .min(body_len)
    };

    let new_start = line_range.start() + TextSize::new(col(prim_start));
    // Only refine the end when it shares the same synthetic line; otherwise
    // we'd cross a real-source line boundary that has no meaningful mapping.
    // Use `prim_end - 1` to look up the inclusive last byte's line.
    let same_line = prim_end <= prim_start
        || byte_to_line(prim_end.saturating_sub(1).max(prim_start)) == line_idx;
    let new_end = if same_line {
        line_range.start() + TextSize::new(col(prim_end))
    } else {
        line_range.end()
    };

    if new_end >= new_start {
        TextRange::new(new_start, new_end)
    } else {
        line_range
    }
}

// --- Synthetic source + diagnostic remapping --------------------------------

/// Origin of a single line in a synthetic source built by `build_synthetic_source`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyntheticLine {
    /// A line copied verbatim from the original source (or a trailing newline
    /// we added). Diagnostics here are dropped, as they are already reported
    /// against the real file.
    Original,
    /// A scaffold line for snippet `usize`: blank separator or `def` header.
    /// Diagnostics here are remapped to the snippet's anchor range so they
    /// don't get silently lost.
    SyntheticHeader(usize),
    /// A real doctest body line, the one at `line` in the snippet at
    /// `snippet`, after `indent` spaces.
    SyntheticBody {
        snippet: usize,
        line: usize,
        indent: u32,
    },
    /// A line that copies a name of the module for the snippet `usize`, the
    /// first one that assigns it. [`remap_diagnostics`] drops the diagnostics
    /// here, because the snippet does not have the line.
    ModuleCopy(usize),
}

/// Maps lines of the synthetic source (produced by `build_synthetic_source`)
/// back to the original snippets.
#[derive(Debug)]
pub struct SyntheticMap {
    /// One entry per 0-based line index in the synthetic source.
    pub lines: Vec<SyntheticLine>,
    /// The byte offset where each line of the synthetic source starts.
    line_starts: Vec<u32>,
    /// Byte offset in the synthetic source where the verbatim copy of the
    /// original ends (i.e. where the appended lines begin).
    pub original_len: u32,
    /// The variables of the module that hold a copy of a name of the
    /// module for the snippets, sorted.
    pub copies: Vec<String>,
}

/// Build a synthetic Python source: the original verbatim, then one
/// `def __spython_doctest_<N>__() -> None:` stub per snippet, with the
/// snippet's code indented 4 spaces inside the function body. A line that
/// starts inside a string has no indentation, which would be in its value.
///
/// The runner gives each docstring a copy of the module globals, so a snippet
/// that assigns a name of the module starts from the module value and leaves
/// the module alone. The function starts each such name as a local copy of a
/// module variable `__spython_module_<name>__`. `module_names` holds the
/// names the module binds.
pub fn build_synthetic_source(
    original: &str,
    snippets: &[DoctestSnippet],
    module_names: &HashSet<&str>,
) -> (String, SyntheticMap) {
    let mut syn = String::with_capacity(original.len() + 256);
    syn.push_str(original);
    // Ensure a trailing newline before we append; otherwise the first `def`
    // would attach to the last original line.
    if !syn.ends_with('\n') {
        syn.push('\n');
    }
    let original_len = text_size(syn.len()).to_u32();

    let original_line_count = syn.lines().count();
    let mut line_map: Vec<SyntheticLine> = vec![SyntheticLine::Original; original_line_count];

    let parsed: Vec<_> = (snippets.iter())
        .map(|snippet| parse_unchecked(&snippet.code, ParseOptions::from(Mode::Module)))
        .collect();
    let copies: Vec<Vec<String>> = (parsed.iter())
        .map(|parsed| copied_names(parsed, module_names))
        .collect();
    let all_copies: BTreeSet<&String> = copies.iter().flatten().collect();
    let mut module_copies = Vec::with_capacity(all_copies.len());
    for name in all_copies {
        let copy = format!("{MODULE_COPY_PREFIX}{name}__");
        syn.push_str(&format!("{copy} = {name}\n"));
        let first = copies.iter().position(|copies| copies.contains(name));
        line_map.push(SyntheticLine::ModuleCopy(first.unwrap_or_default()));
        module_copies.push(copy);
    }

    for (idx, ((snippet, parsed), copies)) in snippets.iter().zip(&parsed).zip(&copies).enumerate()
    {
        // Blank separator line.
        syn.push('\n');
        line_map.push(SyntheticLine::SyntheticHeader(idx));
        // `def __spython_doctest_N__() -> None:`
        syn.push_str("def ");
        syn.push_str(&synthetic_fn_name(idx));
        syn.push_str("() -> None:\n");
        line_map.push(SyntheticLine::SyntheticHeader(idx));
        for name in copies {
            syn.push_str(&format!("    {name} = {MODULE_COPY_PREFIX}{name}__\n"));
            line_map.push(SyntheticLine::ModuleCopy(idx));
        }

        let strings = multiline_strings(&snippet.code, parsed);
        let mut start = 0;
        for (line, body_line) in snippet.code.split('\n').enumerate() {
            let at = text_size(start);
            let inside = (strings.iter()).any(|range| range.start() < at && at < range.end());
            let indent = if inside { 0 } else { SYNTHETIC_BODY_INDENT };
            syn.extend(std::iter::repeat_n(' ', indent as usize));
            syn.push_str(body_line);
            syn.push('\n');
            line_map.push(SyntheticLine::SyntheticBody {
                snippet: idx,
                line,
                indent,
            });
            start += body_line.len() + 1;
        }
    }

    let map = SyntheticMap {
        lines: line_map,
        line_starts: line_starts_of(&syn),
        original_len,
        copies: module_copies,
    };
    (syn, map)
}

/// The byte offset where each line of `source` starts.
fn line_starts_of(source: &str) -> Vec<u32> {
    let after_each_line = source.match_indices('\n').map(|(at, _)| at + 1);
    (std::iter::once(0).chain(after_each_line))
        .map(|at| text_size(at).to_u32())
        .collect()
}

impl SyntheticMap {
    /// The line of the synthetic source, from 0, that has the byte `offset`.
    /// A parse error of ty can point past the last line, which takes it.
    fn line_of(&self, offset: u32) -> usize {
        let after = self.line_starts.partition_point(|start| *start <= offset);
        (after - 1).min(self.lines.len().saturating_sub(1))
    }

    /// The origin of the line that has the byte `offset`.
    fn line_at(&self, offset: u32) -> Option<SyntheticLine> {
        self.lines.get(self.line_of(offset)).copied()
    }

    /// The snippet of `snippets`, the ones of the source, that has `range` of
    /// the synthetic source, and its range in the original one: the one of the
    /// docstring for a line that the docstring does not have. `None` for a
    /// range of the original.
    fn place<'a>(
        &self,
        snippets: &'a [DoctestSnippet],
        range: TextRange,
    ) -> Option<(&'a DoctestSnippet, TextRange)> {
        let line_idx = self.line_of(range.start().into());
        match *self.lines.get(line_idx)? {
            SyntheticLine::SyntheticBody {
                snippet,
                line,
                indent,
            } => {
                let snippet = snippets.get(snippet)?;
                let line_range = (snippet.line_ranges.get(line)).copied();
                let line_range = line_range.unwrap_or(snippet.anchor_range);
                // A column of the code is a column of the file only when the
                // line is the text of its range.
                let range = if snippet.exact {
                    remap_range_within_line(range, line_idx, &self.line_starts, line_range, indent)
                } else {
                    line_range
                };
                Some((snippet, range))
            }
            SyntheticLine::SyntheticHeader(snippet) | SyntheticLine::ModuleCopy(snippet) => {
                let snippet = snippets.get(snippet)?;
                Some((snippet, snippet.anchor_range))
            }
            SyntheticLine::Original => None,
        }
    }
}

/// Where the code of the synthetic source of a file is in the file.
pub struct DoctestPlaces(Option<(Vec<DoctestSnippet>, SyntheticMap)>);

impl DoctestPlaces {
    /// The places of the source that has the examples of `snippets`, with
    /// `map` as its map.
    pub fn new(snippets: Vec<DoctestSnippet>, map: SyntheticMap) -> Self {
        Self(Some((snippets, map)))
    }

    /// The places of a file without examples, whose source is the file.
    pub fn of_the_file() -> Self {
        Self(None)
    }

    /// The offset in the file of `offset` of the synthetic source, which is
    /// the start of the docstring for a line that the docstring does not have.
    pub fn in_file(&self, offset: TextSize) -> TextSize {
        let place = self.0.as_ref().and_then(|(snippets, map)| {
            (u32::from(offset) >= map.original_len)
                .then(|| map.place(snippets, TextRange::empty(offset)))?
        });
        place.map_or(offset, |(_, range)| range.start())
    }
}

/// The range of each string over more than one line of `parsed`, whose source
/// is `code`. An f-string or a t-string is one, with the expressions in it,
/// since `{x = }` writes the text of the expression.
fn multiline_strings(code: &str, parsed: &Parsed<Mod>) -> Vec<TextRange> {
    let mut ranges = Vec::new();
    let mut open = Vec::new();
    for token in parsed.tokens() {
        match token.kind() {
            TokenKind::String => ranges.push(token.range()),
            TokenKind::FStringStart | TokenKind::TStringStart => open.push(token.start()),
            TokenKind::FStringEnd | TokenKind::TStringEnd => {
                ranges.extend(open.pop().map(|start| TextRange::new(start, token.end())));
            }
            _ => {}
        }
    }
    ranges.retain(|range| {
        code.get(range.to_std_range())
            .is_some_and(|text| text.contains('\n'))
    });
    ranges
}

const MODULE_COPY_PREFIX: &str = "__spython_module_";

/// The names of `module_names` that the code of `parsed` assigns at its top
/// level, sorted. Code that does not parse assigns nothing.
fn copied_names(parsed: &Parsed<Mod>, module_names: &HashSet<&str>) -> Vec<String> {
    let Mod::Module(module) = parsed.syntax() else {
        return Vec::new();
    };
    if !parsed.has_valid_syntax() {
        return Vec::new();
    }
    let mut names: Vec<String> = Scope::of(&module.body)
        .local_names()
        .filter(|name| module_names.contains(name))
        .map(str::to_owned)
        .collect();
    names.sort();
    names
}

/// Filter and rewrite diagnostics from a synthetic source:
/// * drop any whose primary span falls within the verbatim-original portion
///   (already reported against the real file);
/// * rewrite the primary span to point at the original docstring location and
///   prepend `"in doctest of <owner>: "` to the message. Diagnostics that
///   land on a scaffold line (`def` header or blank) fall back to the
///   snippet's anchor range so they aren't silently dropped.
pub fn remap_diagnostics(
    diags: Vec<Diagnostic>,
    synthetic_file: File,
    original_file: File,
    snippets: &[DoctestSnippet],
    map: &SyntheticMap,
) -> Vec<Diagnostic> {
    let mut out: Vec<Diagnostic> = Vec::new();
    for diag in diags {
        // Only process diagnostics whose primary annotation points at the synthetic file.
        let Some(prim) = diag.primary_annotation() else {
            continue;
        };
        let prim_span = prim.get_span();
        // Only handle spans that point at a ty `File`. In this pipeline the
        // synthetic source is registered with ty, so its primary span carries
        // a `UnifiedFile::Ty(File)`.
        let span_file = match prim_span.file() {
            ruff_db::diagnostic::UnifiedFile::Ty(f) => *f,
            ruff_db::diagnostic::UnifiedFile::Ruff(_) => continue,
        };
        if span_file != synthetic_file {
            // Not ours; keep as-is (shouldn't happen in practice).
            out.push(diag);
            continue;
        }
        let Some(prim_range) = prim_span.range() else {
            continue;
        };
        let prim_start: u32 = prim_range.start().into();
        if prim_start < map.original_len {
            // Diagnostic in the verbatim-original region; already reported.
            continue;
        }
        let dropped = match map.line_at(prim_start) {
            // The name of the function is one that the check of the doctests
            // generates.
            Some(SyntheticLine::SyntheticHeader(_)) => {
                diag.id() == DiagnosticId::Lint(RESERVED_NAME.name())
            }
            Some(SyntheticLine::ModuleCopy(_)) => true,
            _ => false,
        };
        if dropped {
            continue;
        }
        let Some((snippet, original_range)) = map.place(snippets, prim_range) else {
            continue;
        };

        let id = diag.id();
        let severity = diag.severity();
        let old_msg = diag.headline_message().to_string();
        let new_msg = format!("in doctest of {}: {old_msg}", snippet.owner);
        let mut rebuilt = Diagnostic::new(id, severity, new_msg);
        rebuilt.annotate(Annotation::primary(
            Span::from(original_file).with_range(original_range),
        ));
        out.push(rebuilt);
    }
    out
}

// A test writes the source it means to read back, and asserts how many
// snippets came out before it names one.
#[cfg(test)]
#[allow(clippy::indexing_slicing)]
mod tests {
    use super::DoctestProblemKind::{Malformed, NeverRuns, TestDict, UnderNameCheck};
    use super::*;

    /// Where `ex` has a problem of `kind`.
    fn ranges(ex: &DoctestExtraction, kind: DoctestProblemKind) -> impl Iterator<Item = TextRange> {
        (ex.problems.iter())
            .filter(move |problem| problem.kind == kind)
            .map(|problem| problem.range)
    }

    /// The diagnostics print in this order.
    #[test]
    fn the_problems_come_by_kind_and_then_by_place() {
        let src = indoc::indoc! {r#"
            if __name__ == "__main__":
                def a() -> None:
                    """
                    >>> 1
                    """
            __test__ = {}
            def b() -> None:
                def c() -> None:
                    """
                    >>> 1
                    """
            def d() -> None:
                """
                >>>1
                """
        "#};
        let problems = extract(src).problems;
        let kinds: Vec<DoctestProblemKind> = problems.iter().map(|p| p.kind).collect();
        assert_eq!(
            kinds,
            [
                Malformed(MalformedKind::Primary),
                NeverRuns,
                TestDict,
                UnderNameCheck
            ]
        );
    }

    fn extract(src: &str) -> DoctestExtraction {
        let parsed = parse_module(src).expect("the test source parses");
        let module = parsed.into_syntax();
        extract_doctests(&module, src)
    }

    #[test]
    fn the_exception_starts_at_a_line_that_str_isalnum_accepts() {
        let want = "Traceback (most recent call last):\n\u{903} mark\nValueError: x\n";
        assert_eq!(exc_msg(want).as_deref(), Some("ValueError: x\n"));
    }

    #[test]
    fn no_docstring_no_output() {
        let src = "def f(x: int) -> int:\n    return x\n";
        let ex = extract(src);
        assert!(ex.snippets.is_empty());
        assert!(ex.problems.is_empty());
    }

    #[test]
    fn docstring_without_prompts_yields_nothing() {
        let src = "def f(x: int) -> int:\n    \"\"\"Sum two ints.\"\"\"\n    return x\n";
        let ex = extract(src);
        assert!(ex.snippets.is_empty());
        assert!(ex.problems.is_empty());
    }

    #[test]
    fn single_example() {
        let src = "def add(x: int, y: int) -> int:\n    \"\"\"\n    >>> add(1, 2)\n    3\n    \"\"\"\n    return x + y\n";
        let ex = extract(src);
        assert_eq!(ex.snippets.len(), 1);
        assert!(ex.problems.is_empty());
        let s = &ex.snippets[0];
        assert_eq!(s.owner, "add");
        assert_eq!(s.code, "add(1, 2)");
        assert_eq!(s.line_ranges.len(), 1);
        // The line_range should point at the "add(1, 2)" inside the source.
        let slice: usize = s.line_ranges[0].start().into();
        let end: usize = s.line_ranges[0].end().into();
        assert_eq!(&src[slice..end], "add(1, 2)");
    }

    #[test]
    fn continuation_lines() {
        let src = "def f(x: int) -> int:\n    \"\"\"\n    >>> y = (\n    ...     x\n    ... )\n    \"\"\"\n    return x\n";
        let ex = extract(src);
        assert_eq!(ex.snippets.len(), 1);
        assert!(ex.problems.is_empty());
        let s = &ex.snippets[0];
        assert_eq!(s.code, "y = (\n    x\n)");
        assert_eq!(s.line_ranges.len(), 3);
    }

    #[test]
    fn malformed_primary() {
        let src = "def f(x: int) -> int:\n    \"\"\"\n    >>>x\n    \"\"\"\n    return x\n";
        let ex = extract(src);
        assert_eq!(ex.snippets.len(), 0);
        assert_eq!(ex.problems.len(), 1);
        assert_eq!(ex.problems[0].kind, Malformed(MalformedKind::Primary));
    }

    #[test]
    fn malformed_bare_primary_prompt() {
        // `>>>` alone (with no example after it) is almost certainly a typo;
        // surface it instead of silently swallowing the line.
        let src = "def f(x: int) -> int:\n    \"\"\"\n    >>>\n    \"\"\"\n    return x\n";
        let ex = extract(src);
        assert_eq!(ex.snippets.len(), 0);
        assert_eq!(ex.problems.len(), 1);
        assert_eq!(ex.problems[0].kind, Malformed(MalformedKind::EmptyPrompt));
    }

    #[test]
    fn remap_within_line_preserves_column() {
        // synthetic line content: "    add(\"a\", 2)\n"
        //                        ^^^^               ← 4-byte indent
        //                            ^^^^^^^^^^^   ← body, 11 bytes
        // simulate ty's range pointing at the `"a"` argument (cols 8..=10
        // inside the synthetic line, which is body cols 4..=6).
        let line_starts = vec![0u32, 16];
        let line_range = TextRange::new(TextSize::new(100), TextSize::new(111)); // 11-byte original body
        let prim = TextRange::new(TextSize::new(8), TextSize::new(11));
        let remapped = remap_range_within_line(prim, 0, &line_starts, line_range, 4);
        assert_eq!(u32::from(remapped.start()), 100 + 4);
        assert_eq!(u32::from(remapped.end()), 100 + 7);
    }

    #[test]
    fn remap_clamps_end_when_diag_crosses_lines() {
        // Diagnostic starts on line 0 and ends on line 1: end clamps to the
        // first line's end so we never produce a range outside `line_range`.
        let line_starts = vec![0u32, 16, 32];
        let line_range = TextRange::new(TextSize::new(100), TextSize::new(111));
        let prim = TextRange::new(TextSize::new(8), TextSize::new(20));
        let remapped = remap_range_within_line(prim, 0, &line_starts, line_range, 4);
        assert_eq!(u32::from(remapped.start()), 100 + 4);
        assert_eq!(u32::from(remapped.end()), 111);
    }

    #[test]
    fn remap_clamps_when_diag_starts_in_indent() {
        // Diagnostic that includes the synthetic 4-space indent collapses to
        // the start of the body content (col 0), not a negative offset.
        let line_starts = vec![0u32, 16];
        let line_range = TextRange::new(TextSize::new(100), TextSize::new(111));
        let prim = TextRange::new(TextSize::new(2), TextSize::new(6));
        let remapped = remap_range_within_line(prim, 0, &line_starts, line_range, 4);
        assert_eq!(u32::from(remapped.start()), 100);
        assert_eq!(u32::from(remapped.end()), 100 + 2);
    }

    #[test]
    fn synthetic_header_lines_marked_for_fallback() {
        // The blank separator and `def` header preceding each snippet must
        // be marked as `SyntheticHeader`, so a diagnostic landing on either
        // can be remapped to the snippet's anchor range instead of dropped.
        let src = "def add(x: int, y: int) -> int:\n    \"\"\"\n    >>> add(1, 2)\n    \"\"\"\n    return x + y\n";
        let ex = extract(src);
        let (_, map) = build_synthetic_source(src, &ex.snippets, &HashSet::new());
        assert!(
            map.lines
                .iter()
                .any(|l| matches!(l, SyntheticLine::SyntheticHeader(0)))
        );
        assert!(
            map.lines
                .iter()
                .any(|l| matches!(l, SyntheticLine::SyntheticBody { line: 0, .. }))
        );
    }

    #[test]
    fn malformed_continuation() {
        let src = "def f(x: int) -> int:\n    \"\"\"\n    >>> y = (\n    ...x\n    ... )\n    \"\"\"\n    return x\n";
        let ex = extract(src);
        // The `>>>` example is started but the malformed continuation stops it.
        assert!(
            ex.problems
                .iter()
                .any(|m| m.kind == Malformed(MalformedKind::Continuation))
        );
    }

    #[test]
    fn continuation_outside_example_is_prose() {
        let src = "def f(x: int) -> int:\n    \"\"\"Summary ... more prose.\"\"\"\n    return x\n";
        let ex = extract(src);
        assert!(ex.snippets.is_empty());
        assert!(ex.problems.is_empty());
    }

    #[test]
    fn method_owner_uses_dotted_name() {
        let src = "class Point:\n    def move(self, dx: int) -> int:\n        \"\"\"\n        >>> p.move(1)\n        \"\"\"\n        return dx\n";
        let ex = extract(src);
        assert_eq!(ex.snippets.len(), 1);
        assert_eq!(ex.snippets[0].owner, "Point.move");
    }

    #[test]
    fn examples_in_one_docstring_merge_into_one_snippet() {
        // Two `>>>` examples in the same docstring share scope at runtime
        // (both run in `vars(module)`), so we merge them into a single
        // snippet with both code lines.
        let src = "def add(x: int, y: int) -> int:\n    \"\"\"\n    >>> add(1, 2)\n    3\n    >>> add(-1, 1)\n    0\n    \"\"\"\n    return x + y\n";
        let ex = extract(src);
        assert_eq!(ex.snippets.len(), 1);
        assert_eq!(ex.snippets[0].code, "add(1, 2)\nadd(-1, 1)");
        let (syn, map) = build_synthetic_source(src, &ex.snippets, &HashSet::new());
        assert!(syn.contains("def __spython_doctest_0__() -> None:"));
        for line in [0, 1] {
            assert!(map.lines.contains(&SyntheticLine::SyntheticBody {
                snippet: 0,
                line,
                indent: 4,
            }));
        }
    }

    #[test]
    fn a_snippet_starts_with_a_copy_of_each_module_name_it_assigns() {
        let src = "total = 1\n\ndef f() -> int:\n    \"\"\"\n    >>> total = total + 1\n    >>> n = 2\n    \"\"\"\n    return total\n";
        let ex = extract(src);
        assert_eq!(ex.snippets.len(), 1);
        let (syn, map) = build_synthetic_source(src, &ex.snippets, &HashSet::from(["total", "f"]));
        assert!(syn.contains(
            "\n__spython_module_total__ = total\n\ndef __spython_doctest_0__() -> None:\n    total = __spython_module_total__\n    total = total + 1\n"
        ));
        assert!(!syn.contains("__spython_module_n__"));
        assert_eq!(
            map.lines
                .iter()
                .filter(|l| matches!(l, SyntheticLine::ModuleCopy(0)))
                .count(),
            2
        );
    }

    #[test]
    fn a_bare_continuation_is_an_empty_line_of_code() {
        let src = "def f() -> None:\n    \"\"\"\n    >>> if True:\n    ...     f()\n    ...\n    \"\"\"\n";
        let ex = extract(src);
        assert!(ex.problems.is_empty());
        assert_eq!(ex.snippets[0].code, "if True:\n    f()\n");
    }

    #[test]
    fn a_line_out_of_line_with_its_prompt_is_malformed() {
        let src = "def f() -> None:\n    \"\"\"\n    >>> f(\n      ... )\n    >>> f()\n   x\n    \"\"\"\n";
        let kinds: Vec<DoctestProblemKind> = extract(src).problems.iter().map(|m| m.kind).collect();
        assert_eq!(
            kinds,
            [
                Malformed(MalformedKind::ContinuationIndent),
                Malformed(MalformedKind::OutputIndent)
            ]
        );
    }

    #[test]
    fn a_docstring_with_crlf_lines_maps_each_line() {
        let src = "def f() -> None:\r\n    \"\"\"\r\n    >>> f()\r\n    >>> g()\r\n    \"\"\"\r\n";
        let snippet = &extract(src).snippets[0];
        assert!(snippet.exact);
        assert_eq!(&src[snippet.line_ranges[0]], "f()");
        assert_eq!(&src[snippet.line_ranges[1]], "g()");
    }

    #[test]
    fn a_docstring_with_an_escape_maps_to_the_whole_docstring() {
        let src = "def f() -> None:\n    \"\"\"\n    >>> f('\\n')\n    \"\"\"\n";
        let snippet = &extract(src).snippets[0];
        assert!(!snippet.exact);
        assert_eq!(snippet.code, "f('");
        assert_eq!(&src[snippet.line_ranges[0]], &src[21..src.len() - 1]);
    }

    #[test]
    fn a_docstring_of_two_strings_is_read() {
        let src = "def f() -> None:\n    \">>> f()\\n\" \">>> g()\"\n";
        let snippet = &extract(src).snippets[0];
        assert!(!snippet.exact);
        assert_eq!(snippet.code, "f()\ng()");
    }

    #[test]
    fn a_definition_under_an_if_or_a_try_is_read() {
        let src = "if True:\n    def f() -> None:\n        \">>> f()\"\nelse:\n    pass\ntry:\n    class C:\n        def m(self) -> None:\n            \">>> 1\"\nexcept ValueError:\n    pass\n";
        let ex = extract(src);
        let owners: Vec<&str> = ex.snippets.iter().map(|s| s.owner.as_str()).collect();
        assert_eq!(owners, ["f", "C.m"]);
        assert!(ex.problems.is_empty());
    }

    #[test]
    fn the_docstring_of_the_module_is_read_under_its_runner_name() {
        let ex = extract("\">>> 1\"\n");
        assert_eq!(ex.snippets[0].owner, "<module>");
    }

    #[test]
    fn a_string_at_the_top_of_an_if_is_not_a_docstring() {
        let ex = extract("if True:\n    \">>> 1\"\n");
        assert!(ex.snippets.is_empty());
        assert!(ex.problems.is_empty());
    }

    #[test]
    fn a_doctest_inside_a_function_never_runs() {
        let src = "def outer() -> None:\n    def inner() -> None:\n        \">>> inner()\"\n    class C:\n        def m(self) -> None:\n            \">>> 1\"\n    if True:\n        def deeper() -> None:\n            \"no tests\"\n";
        let ex = extract(src);
        assert!(ex.snippets.is_empty());
        let docs: Vec<&str> = ranges(&ex, NeverRuns).map(|r| &src[r]).collect();
        assert_eq!(docs, ["\">>> inner()\"", "\">>> 1\""]);
    }

    #[test]
    fn a_doctest_under_a_check_of_name_never_runs() {
        let src = "if __name__ == \"__main__\":\n    def a() -> None:\n        \">>> a()\"\nelif True:\n    class B:\n        def m(self) -> None:\n            \">>> 1\"\nwhile not __name__:\n    def c() -> None:\n        \">>> c()\"\nmatch x:\n    case 1 if __name__ == \"m\":\n        def d() -> None:\n            \">>> d()\"\nif x:\n    def e() -> None:\n        \">>> e()\"\n";
        let ex = extract(src);
        let docs: Vec<&str> = ranges(&ex, UnderNameCheck).map(|r| &src[r]).collect();
        assert_eq!(
            docs,
            ["\">>> a()\"", "\">>> 1\"", "\">>> c()\"", "\">>> d()\""]
        );
        let owners: Vec<&str> = ex
            .docstrings
            .iter()
            .map(|(owner, _)| owner.as_str())
            .collect();
        assert_eq!(owners, ["e"]);
        assert!(ranges(&ex, NeverRuns).next().is_none());
    }

    #[test]
    fn every_binding_of_the_test_dict_is_found() {
        let src = "__test__ = {}\n__test__: dict = {}\nfor __test__ in x: pass\nimport __test__\nimport __test__.y\nimport y as __test__\nfrom y import __test__\ndef __test__(__test__): pass\nclass __test__: pass\ntry: pass\nexcept E as __test__: pass\nmatch x:\n    case [*__test__]: pass\n    case {**__test__}: pass\n    case __test__: pass\ndef f[__test__](): (__test__ := 1)\nprint(__test__)\nimport y.__test__\n";
        let ex = extract(src);
        assert_eq!(ranges(&ex, TestDict).count(), 16, "{:?}", ex.problems);
    }

    #[test]
    fn a_doctest_directive_is_malformed() {
        assert!(has_directive("f()  # doctest: +ELLIPSIS"));
        assert!(has_directive("f()  #doctest:+SKIP"));
        assert!(!has_directive("print('# doctest: +SKIP')"));
        assert!(!has_directive("f()  # doctests: none"));
        let src = "def f() -> None:\n    \"\"\"\n    >>> f()  # doctest: +SKIP\n    \"\"\"\n";
        let ex = extract(src);
        assert_eq!(ex.problems[0].kind, Malformed(MalformedKind::Directive));
        assert_eq!(&src[ex.problems[0].range], "    >>> f()  # doctest: +SKIP");
    }

    #[test]
    fn an_example_holds_one_statement() {
        use MalformedKind::{NoStatement, SecondStatement};
        let line = |code: &str| {
            let example: Vec<(usize, String)> = code
                .split('\n')
                .enumerate()
                .map(|(i, code)| (i + 10, code.to_owned()))
                .collect();
            statement_count_error(&example)
        };
        assert_eq!(line("x = 1; y = 2"), None);
        assert_eq!(line("if True:\n    pass\n"), None);
        assert_eq!(line("x = 1\n# c"), None);
        assert_eq!(line("x = 1\ny = 2"), Some((11, SecondStatement)));
        assert_eq!(line("x = (1,\n2); y = 3"), Some((11, SecondStatement)));
        assert_eq!(
            line("if True:\n    pass\nx = 1"),
            Some((12, SecondStatement))
        );
        assert_eq!(line("# a\n# b"), Some((10, NoStatement)));
        assert_eq!(line("\n"), Some((10, NoStatement)));
        assert_eq!(line("'''\n# a\n'''"), None);
    }

    #[test]
    fn the_generated_names_are_reserved() {
        use library::RESERVED_PREFIX;
        assert!(SYNTHETIC_FN_PREFIX.starts_with(RESERVED_PREFIX));
        assert!(MODULE_COPY_PREFIX.starts_with(RESERVED_PREFIX));
    }

    #[test]
    fn is_synthetic_fn_name_works() {
        assert!(is_synthetic_fn_name("__spython_doctest_0__"));
        assert!(is_synthetic_fn_name("__spython_doctest_42__"));
        assert!(!is_synthetic_fn_name("__spython_doctest____"));
        assert!(!is_synthetic_fn_name("add"));
        assert!(!is_synthetic_fn_name("__init__"));
    }

    /// What the interpreter says of the same examples.
    #[cfg(feature = "interpreter")]
    mod runner;
}
