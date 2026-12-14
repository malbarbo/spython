//! The join of a file of CPython with the stub that has its types.

use std::collections::{BTreeSet, HashMap};

use ruff_python_ast as ast;
use ruff_python_ast::helpers::is_docstring_stmt;
use ruff_python_ast::visitor::{Visitor, walk_expr, walk_stmt};
use ruff_text_size::{Ranged, TextLen, TextRange, TextSize};

/// The start of the names that spython keeps for itself, as the ones that
/// the join adds to a file. The checker refuses it in a program, so no file
/// of a program reads one.
pub const RESERVED_PREFIX: &str = "__spython_";

/// The text of a file of CPython with types, which the checker and the
/// compiler read.
#[derive(Debug)]
pub struct Typed {
    text: String,
    /// Where each insertion is in `text`, in order, with its place in the
    /// file of CPython.
    insertions: Vec<(TextRange, TextSize)>,
}

impl Typed {
    /// The text with the types.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The place in the file of CPython of `offset`, a place in the text. A
    /// place in an insertion is the one where the insertion went in.
    pub fn source_offset(&self, offset: TextSize) -> TextSize {
        let after = (self.insertions).partition_point(|(insertion, _)| insertion.start() < offset);
        let last = after
            .checked_sub(1)
            .and_then(|last| self.insertions.get(last));
        last.map_or(offset, |(insertion, source)| {
            *source + offset.checked_sub(insertion.end()).unwrap_or_default()
        })
    }
}

/// What the join does not take.
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// A file or a stub that does not parse.
    Syntax(String),
    /// A function, by its qualified name, that no stub has.
    NoSignature(String),
    /// A function whose parameters are not the ones of its stub.
    OtherParameters(String),
    /// A name in a type of a stub that the stub itself gives, as an alias.
    Name(String),
    /// A statement of a stub that the join does not read.
    Stub(String),
}

/// `source`, a file of CPython, with the types of `stubs`. The first stub
/// that has a name gives its type.
pub fn typed(source: &str, stubs: &[&str]) -> Result<Typed, Error> {
    let body = parse(source)?;
    let stubs = (stubs.iter())
        .map(|text| Stub::new(text))
        .collect::<Result<Vec<_>, _>>()?;
    let mut join = Join {
        source,
        stubs: &stubs,
        path: Vec::new(),
        imports: BTreeSet::new(),
        insertions: Vec::new(),
        error: None,
    };
    join.visit_body(&body);
    if let Some(error) = join.error {
        return Err(error);
    }
    let mut insertions = join.insertions;
    if !join.imports.is_empty() {
        let imports: String = join.imports.into_iter().collect();
        insertions.push((after_the_header(source, &body), imports));
    }
    // Stable, so two insertions in one place keep their order.
    insertions.sort_by_key(|(at, _)| *at);
    Ok(insert(source, insertions))
}

fn parse(text: &str) -> Result<ast::Suite, Error> {
    match ruff_python_parser::parse_module(text) {
        Ok(parsed) => Ok(parsed.into_suite()),
        Err(error) => Err(Error::Syntax(error.to_string())),
    }
}

/// `source` with the text of each insertion at its place.
fn insert(source: &str, insertions: Vec<(TextSize, String)>) -> Typed {
    let mut text = String::new();
    let mut ranges = Vec::new();
    let mut last = TextSize::default();
    for (at, added) in insertions {
        text += slice(source, TextRange::new(last, at));
        ranges.push((TextRange::at(text.text_len(), added.text_len()), at));
        text += &added;
        last = at;
    }
    text += slice(source, TextRange::new(last, source.text_len()));
    Typed {
        text,
        insertions: ranges,
    }
}

fn slice(text: &str, range: TextRange) -> &str {
    text.get(std::ops::Range::<usize>::from(range))
        .expect("the range of a node of the text")
}

/// The start of the line after the docstring of `body` and its imports of
/// `__future__`, which have to come first.
fn after_the_header(source: &str, body: &[ast::Stmt]) -> TextSize {
    let docstring = usize::from(body.first().is_some_and(is_docstring_stmt));
    let future = (body.iter().skip(docstring))
        .take_while(|stmt| {
            (stmt.as_import_from_stmt())
                .and_then(|from| from.module.as_ref())
                .is_some_and(|module| module == "__future__")
        })
        .count();
    let header = docstring + future;
    (header.checked_sub(1))
        .and_then(|last| body.get(last))
        .map_or(TextSize::default(), |stmt| line_after(source, stmt.end()))
}

/// The start of the line after the one of `offset`.
fn line_after(source: &str, offset: TextSize) -> TextSize {
    let rest = slice(source, TextRange::new(offset, source.text_len()));
    let line = rest.split_inclusive('\n').next().unwrap_or_default();
    offset + line.text_len()
}

/// The names of a stub.
struct Stub<'a> {
    text: &'a str,
    functions: HashMap<String, ast::StmtFunctionDef>,
    /// The attributes of each class, each one with its type.
    attributes: HashMap<String, Vec<(String, ast::Expr)>>,
    /// The import that gives each name, up to the name that it binds.
    imports: HashMap<String, String>,
}

impl<'a> Stub<'a> {
    fn new(text: &'a str) -> Result<Self, Error> {
        let mut stub = Self {
            text,
            functions: HashMap::new(),
            attributes: HashMap::new(),
            imports: HashMap::new(),
        };
        stub.read(parse(text)?, "")?;
        Ok(stub)
    }

    /// Read `body`, the one of the class `class`, or of the module for an
    /// empty name.
    fn read(&mut self, body: ast::Suite, class: &str) -> Result<(), Error> {
        let qualified = |name: &str| match class {
            "" => name.to_owned(),
            class => format!("{class}.{name}"),
        };
        for stmt in body {
            match stmt {
                ast::Stmt::FunctionDef(def) => {
                    let name = qualified(&def.name);
                    // An overload, which no module asks for yet.
                    if self.functions.insert(name.clone(), def).is_some() {
                        return Err(Error::Stub(name));
                    }
                }
                ast::Stmt::ClassDef(def) => self.read(def.body, &qualified(&def.name))?,
                ast::Stmt::AnnAssign(assign) => {
                    let Some(target) = assign.target.as_name_expr() else {
                        return Err(Error::Stub(slice(self.text, assign.range).to_owned()));
                    };
                    (self.attributes.entry(class.to_owned()).or_default())
                        .push((target.id.to_string(), *assign.annotation));
                }
                ast::Stmt::Import(import) => {
                    for alias in &import.names {
                        let name = alias.asname.as_ref().unwrap_or(&alias.name);
                        let text = format!("import {} as ", alias.name);
                        self.imports.insert(name.to_string(), text);
                    }
                }
                ast::Stmt::ImportFrom(from) if from.level == 0 => {
                    let module = from
                        .module
                        .as_ref()
                        .expect("a module of an absolute import");
                    for alias in &from.names {
                        let name = alias.asname.as_ref().unwrap_or(&alias.name);
                        let text = format!("from {module} import {} as ", alias.name);
                        self.imports.insert(name.to_string(), text);
                    }
                }
                // `__all__`, which the file has too.
                ast::Stmt::Assign(_) => {}
                // A docstring, or the `...` of an empty class.
                ast::Stmt::Expr(_) => {}
                stmt => return Err(Error::Stub(slice(self.text, stmt.range()).to_owned())),
            }
        }
        Ok(())
    }
}

/// The visitor of a file of CPython that finds what goes in it.
struct Join<'a> {
    source: &'a str,
    stubs: &'a [Stub<'a>],
    /// The names of the classes and functions around the statement.
    path: Vec<String>,
    imports: BTreeSet<String>,
    insertions: Vec<(TextSize, String)>,
    error: Option<Error>,
}

impl<'a> Visitor<'a> for Join<'a> {
    fn visit_stmt(&mut self, stmt: &'a ast::Stmt) {
        if self.error.is_some() {
            return;
        }
        let added = match stmt {
            ast::Stmt::FunctionDef(def) => {
                self.path.push(def.name.to_string());
                self.function(def)
            }
            ast::Stmt::ClassDef(def) => {
                self.path.push(def.name.to_string());
                self.class(def)
            }
            stmt => return walk_stmt(self, stmt),
        };
        if let Err(error) = added {
            self.error = Some(error);
        }
        walk_stmt(self, stmt);
        self.path.pop();
    }
}

impl<'a> Join<'a> {
    /// Add to `def` the types of its signature, and before it the signature
    /// itself when it names the keywords that `def` takes in `**kwargs`.
    fn function(&mut self, def: &ast::StmtFunctionDef) -> Result<(), Error> {
        let name = self.path.join(".");
        let signature =
            (self.stubs.iter()).find_map(|stub| Some((stub, stub.functions.get(&name)?)));
        let Some((stub, signature)) = signature else {
            return Err(Error::NoSignature(name));
        };
        let parameters = &def.parameters;
        let others = &signature.parameters;
        let is_in = |parameters: &ast::Parameters, name: &str| {
            (parameters.iter_non_variadic_params()).any(|other| other.name() == name)
        };
        if !(parameters.iter_non_variadic_params()).all(|one| is_in(others, one.name())) {
            return Err(Error::OtherParameters(name));
        }
        if !(others.iter_non_variadic_params()).all(|one| is_in(parameters, one.name())) {
            if parameters.kwarg.is_none()
                || others.kwarg.is_some()
                || !def.decorator_list.is_empty()
            {
                return Err(Error::OtherParameters(name));
            }
            let at = def.start();
            let indent = indent_of(self.source, at);
            let signature = signature_text(self, stub, signature)?;
            let overload = self.added("from typing import overload as ", "overload");
            let text = format!("@{overload}\n{indent}{signature}: ...\n{indent}");
            self.insertions.push((at, text));
        }
        for parameter in parameters.iter() {
            let parameter = parameter.as_parameter();
            let other = (others.iter())
                .map(|other| other.as_parameter())
                .find(|other| other.name.as_str() == parameter.name.as_str());
            if let Some(annotation) = other.and_then(|other| other.annotation()) {
                let ty = self.copy(stub, annotation.range(), &[annotation])?;
                self.insertions
                    .push((parameter.name.end(), format!(": {ty}")));
            }
        }
        if let Some(returns) = signature.returns.as_deref() {
            let ty = self.copy(stub, returns.range(), &[returns])?;
            self.insertions
                .push((parameters.end(), format!(" -> {ty}")));
        }
        Ok(())
    }

    /// Add to `def` the attributes that a stub has and a method of `def`
    /// assigns.
    fn class(&mut self, def: &ast::StmtClassDef) -> Result<(), Error> {
        let name = self.path.join(".");
        let mut assigned = Assigned::default();
        assigned.visit_body(&def.body);
        let attributes =
            (self.stubs.iter()).find_map(|stub| Some((stub, stub.attributes.get(&name)?)));
        let Some((stub, attributes)) = attributes else {
            return Ok(());
        };
        let first = def.body.first().expect("a statement of a class");
        let indent = indent_of(self.source, first.start());
        for (attribute, ty) in attributes {
            if !assigned.names.contains(attribute) {
                continue;
            }
            let ty = self.copy(stub, ty.range(), &[ty])?;
            let insertion = if is_docstring_stmt(first) {
                (first.end(), format!("\n{indent}{attribute}: {ty}"))
            } else {
                (first.start(), format!("{attribute}: {ty}\n{indent}"))
            };
            self.insertions.push(insertion);
        }
        Ok(())
    }

    /// The text of `range` in `stub`, with the names of `types`, the types
    /// in it, as the file reads them.
    fn copy(
        &mut self,
        stub: &Stub,
        range: TextRange,
        types: &[&ast::Expr],
    ) -> Result<String, Error> {
        let mut names = Names::default();
        for ty in types {
            names.visit_expr(ty);
        }
        let mut text = String::new();
        let mut last = range.start();
        for name in names.0 {
            text += slice(stub.text, TextRange::new(last, name.start()));
            text += &self.name(stub, &name.id)?;
            last = name.end();
        }
        text += slice(stub.text, TextRange::new(last, range.end()));
        Ok(text)
    }

    /// `id`, a name in a type of `stub`, as the file reads it.
    fn name(&mut self, stub: &Stub, id: &str) -> Result<String, Error> {
        if let Some(import) = stub.imports.get(id) {
            return Ok(self.added(import, id));
        }
        let given =
            (stub.attributes.get("")).is_some_and(|given| given.iter().any(|(name, _)| name == id));
        if given {
            return Err(Error::Name(id.to_owned()));
        }
        Ok(id.to_owned())
    }

    /// The name that the file gives to `id`, with `import`, an import up to
    /// the name that it binds, in the file.
    fn added(&mut self, import: &str, id: &str) -> String {
        let name = format!("{RESERVED_PREFIX}{id}");
        self.imports.insert(format!("{import}{name}\n"));
        name
    }
}

/// The `def` line of `signature`, a function of `stub`, without its colon.
fn signature_text(
    join: &mut Join,
    stub: &Stub,
    signature: &ast::StmtFunctionDef,
) -> Result<String, Error> {
    let mut types: Vec<_> = (signature.parameters.iter())
        .filter_map(|parameter| parameter.as_parameter().annotation())
        .collect();
    let returns = signature.returns.as_deref();
    types.extend(returns);
    let end = returns.map_or(signature.parameters.end(), Ranged::end);
    let range = TextRange::new(signature.parameters.start(), end);
    let text = join.copy(stub, range, &types)?;
    Ok(format!("def {}{text}", signature.name))
}

/// The spaces before `offset` in its line.
fn indent_of(source: &str, offset: TextSize) -> &str {
    let before = slice(source, TextRange::up_to(offset));
    before.rsplit('\n').next().unwrap_or_default()
}

/// The visitor that finds the attributes that the methods of a class assign.
#[derive(Default)]
struct Assigned {
    names: BTreeSet<String>,
}

impl<'a> Visitor<'a> for Assigned {
    fn visit_expr(&mut self, expr: &'a ast::Expr) {
        if let ast::Expr::Attribute(attribute) = expr
            && attribute.ctx.is_store()
            && (attribute.value.as_name_expr()).is_some_and(|name| name.id == "self")
        {
            self.names.insert(attribute.attr.to_string());
        }
        walk_expr(self, expr);
    }
}

/// The visitor that finds the names of an expression, in their order.
#[derive(Default)]
struct Names<'a>(Vec<&'a ast::ExprName>);

impl<'a> Visitor<'a> for Names<'a> {
    fn visit_expr(&mut self, expr: &'a ast::Expr) {
        match expr {
            ast::Expr::Name(name) => self.0.push(name),
            expr => walk_expr(self, expr),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use indoc::indoc;

    /// The text of the join of `source` with `stub`.
    fn text(source: &str, stub: &str) -> String {
        let joined = typed(source, &[stub]).expect("a join");
        joined.text().to_owned()
    }

    fn error(source: &str, stub: &str) -> Error {
        typed(source, &[stub]).expect_err("an error of the join")
    }

    #[test]
    fn a_function_gets_the_types_of_its_stub() {
        let source = indoc! {"
            def f(a, b=1, *c, d, **e):  # why
                return a
        "};
        let stub = "def f(a: int, b: int = 1, *c: str, d: list[int], **e: bool) -> int: ...\n";
        assert_eq!(
            text(source, stub),
            indoc! {"
                def f(a: int, b: int=1, *c: str, d: list[int], **e: bool) -> int:  # why
                    return a
            "}
        );
    }

    #[test]
    fn a_method_gets_the_types_of_the_stub_of_its_class() {
        let source = "class C:\n    def f(self, a): pass\ndef f(a): pass\n";
        let stub = "def f(a: int) -> None: ...\nclass C:\n    def f(self, a: str) -> None: ...\n";
        assert_eq!(
            text(source, stub),
            "class C:\n    def f(self, a: str) -> None: pass\ndef f(a: int) -> None: pass\n"
        );
    }

    #[test]
    fn the_first_stub_that_has_a_function_gives_its_types() {
        let source = "def f(a): pass\ndef _g(a): pass\n";
        let ours = "def _g(a: str) -> None: ...\n";
        let typeshed = "def f(a: int) -> None: ...\ndef _g(a: int) -> None: ...\n";
        let joined = typed(source, &[ours, typeshed]).expect("a join");
        assert_eq!(
            joined.text(),
            "def f(a: int) -> None: pass\ndef _g(a: str) -> None: pass\n"
        );
    }

    #[test]
    fn an_import_of_the_stub_gets_a_name_that_no_program_has() {
        let source = indoc! {r#"
            """Doc."""  # more
            from __future__ import annotations
            import re

            def f(a, b): pass
        "#};
        let stub = indoc! {"
            import re
            from collections.abc import Callable
            def f(a: Callable[[str], int] | None, b: re.Match[str]) -> None: ...
        "};
        assert_eq!(
            text(source, stub),
            indoc! {r#"
                """Doc."""  # more
                from __future__ import annotations
                from collections.abc import Callable as __spython_Callable
                import re as __spython_re
                import re

                def f(a: __spython_Callable[[str], int] | None, b: __spython_re.Match[str]) -> None: pass
            "#}
        );
    }

    #[test]
    fn the_keywords_of_a_stub_go_in_an_overload() {
        let source = indoc! {"
            if True:
                def f(a, **kwargs):
                    return g(a, **kwargs)
        "};
        let stub = "def f(a: str, *, n: int = 1, s: str = '') -> str: ...\n";
        let source = source.replace("g(a, ", "str(a, ");
        assert_eq!(
            text(&source, stub),
            indoc! {"
                from typing import overload as __spython_overload
                if True:
                    @__spython_overload
                    def f(a: str, *, n: int = 1, s: str = '') -> str: ...
                    def f(a: str, **kwargs) -> str:
                        return str(a, **kwargs)
            "}
        );
    }

    #[test]
    fn a_class_gets_the_attributes_that_its_methods_assign() {
        let source = indoc! {r#"
            class C:
                """Doc."""

                b = 1

                def f(self):
                    self.a = 1
                    self.hidden = 2
        "#};
        let stub = indoc! {"
            class C:
                a: int
                b: int
                later: int
                def f(self) -> None: ...
        "};
        assert_eq!(
            text(source, stub),
            indoc! {r#"
                class C:
                    """Doc."""
                    a: int

                    b = 1

                    def f(self) -> None:
                        self.a = 1
                        self.hidden = 2
            "#}
        );
        let source = source.replace("    \"\"\"Doc.\"\"\"\n\n", "");
        assert!(text(&source, stub).starts_with("class C:\n    a: int\n    b = 1\n"));
    }

    #[test]
    fn each_place_of_the_text_has_its_place_in_the_file() {
        let source = "def f(a, b): return a\n";
        let joined = typed(source, &["def f(a: int, b: str) -> int: ...\n"]).expect("a join");
        let text = "def f(a: int, b: str) -> int: return a\n";
        assert_eq!(joined.text(), text);
        let place = |part: &str| {
            let offset = text.find(part).expect("a part of the text");
            let offset = TextSize::try_from(offset).expect("a short text");
            usize::from(joined.source_offset(offset))
        };
        assert_eq!(place("def"), 0);
        assert_eq!(place("a:"), source.find("a,").expect("the parameter a"));
        assert_eq!(place(": int"), source.find(", b").expect("the end of a"));
        assert_eq!(place("int, b"), source.find(", b").expect("the end of a"));
        assert_eq!(place(", b"), source.find(", b").expect("the end of a"));
        assert_eq!(place("return"), source.find("return").expect("the return"));
        assert_eq!(
            usize::from(joined.source_offset(text.text_len())),
            source.len()
        );
    }

    #[test]
    fn what_the_join_does_not_take_is_an_error() {
        let f = |name: &str| name.to_owned();
        for (source, stub, expected) in [
            ("def f(): pass\n", "", Error::NoSignature(f("f"))),
            (
                "def f():\n    def g(): pass\n",
                "def f() -> None: ...\n",
                Error::NoSignature(f("f.g")),
            ),
            (
                "def f(a): pass\n",
                "def f(b: int) -> None: ...\n",
                Error::OtherParameters(f("f")),
            ),
            (
                "def f(a): pass\n",
                "def f(a: int, b: int) -> None: ...\n",
                Error::OtherParameters(f("f")),
            ),
            (
                "def f(a): pass\n",
                "T: TypeAlias = int\ndef f(a: T) -> None: ...\n",
                Error::Name(f("T")),
            ),
            (
                "def f(a): pass\n",
                "def f(a: int) -> None: ...\ndef f(a: str) -> None: ...\n",
                Error::Stub(f("f")),
            ),
        ] {
            assert_eq!(error(source, stub), expected, "{source}");
        }
        assert!(matches!(error("def\n", ""), Error::Syntax(_)));
    }
}
