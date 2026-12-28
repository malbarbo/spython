//! The join of a file of CPython with the stub that has its types.

use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use ruff_python_ast as ast;
use ruff_python_ast::helpers::is_docstring_stmt;
use ruff_python_ast::statement_visitor::{StatementVisitor, walk_stmt as walk_statement};
use ruff_python_ast::visitor::{Visitor, walk_expr, walk_stmt};
use ruff_text_size::{Ranged, TextLen, TextRange, TextSize};

use crate::stub::{Name, Stub, TypeVar, signature_of};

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
    /// A function with a decorator that needs overloads before it, by its
    /// qualified name.
    Decorated(String),
    /// A function, by its qualified name, with more than one signature in a
    /// stub that has to have one.
    ManySignatures(String),
    /// A function, by its qualified name, that typeshed gives overloads and
    /// our stub no signature.
    OnlyOverloads(String),
    /// A module without a stub in typeshed.
    NoStub(String),
    /// A name in a type of a stub that the join cannot give the file.
    Name(String),
    /// A local variable of a function that our stub annotates and the
    /// function does not assign, by its qualified name.
    Local(String),
    /// A statement of a stub that the join does not read.
    Stub(String),
}

/// `source`, a file of CPython, with the types of `ours`, our stub of it,
/// and of `typeshed`, the one of typeshed. Ours goes first. `read` gives the
/// stub of typeshed of a module, by its name.
pub fn typed(
    source: &str,
    ours: &str,
    typeshed: &str,
    read: &dyn Fn(&str) -> Option<String>,
) -> Result<Typed, Error> {
    let body = parse(source)?;
    let ours = Rc::new(Stub::new(ours)?);
    if let Some(module) = ours.stars.first() {
        return Err(Error::Stub(format!("from {module} import *")));
    }
    let mut theirs = vec![Rc::new(Stub::new(typeshed)?)];
    let mut next = 0;
    while let Some(stub) = theirs.get(next).cloned() {
        for module in &stub.stars {
            theirs.push(stub_of(read, module)?);
        }
        next += 1;
    }
    let classes = body.iter().filter_map(ast::Stmt::as_class_def_stmt);
    let mut join = Join {
        source,
        ours,
        theirs,
        read,
        modules: HashMap::new(),
        classes: classes.map(|def| def.name.to_string()).collect(),
        path: Vec::new(),
        params: Vec::new(),
        added: HashMap::new(),
        definitions: String::new(),
        insertions: Vec::new(),
        error: None,
    };
    join.visit_body(&body);
    if let Some(error) = join.error {
        return Err(error);
    }
    let mut insertions = join.insertions;
    let imports: BTreeSet<String> = (join.added.iter())
        .filter_map(|(name, origin)| match origin {
            Origin::Import(import) => Some(format!("{import}{name}\n")),
            Origin::Stub(_) => None,
        })
        .collect();
    let mut header: String = imports.into_iter().collect();
    header += &join.definitions;
    if !header.is_empty() {
        // Before what goes in the same place, which reads its names.
        insertions.insert(0, (after_the_header(source, &body), header));
    }
    // Stable, so two insertions in one place keep their order.
    insertions.sort_by_key(|(at, _)| *at);
    Ok(insert(source, insertions))
}

/// The stub of `module` that `read` gives.
fn stub_of(read: &dyn Fn(&str) -> Option<String>, module: &str) -> Result<Rc<Stub>, Error> {
    let text = read(module).ok_or_else(|| Error::NoStub(module.to_owned()))?;
    Ok(Rc::new(Stub::new(&text)?))
}

pub(crate) fn parse(text: &str) -> Result<ast::Suite, Error> {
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

pub(crate) fn slice(text: &str, range: TextRange) -> &str {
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

/// A type parameter that a function or a class of the text gets, with its
/// bound or its constraints.
struct Param {
    name: String,
    bound: String,
}

/// Where a name that the join adds comes from, which tells it from another
/// one of the same name.
enum Origin {
    /// An import, up to the name that it binds.
    Import(String),
    Stub(Rc<Stub>),
}

impl PartialEq for Origin {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Import(one), Self::Import(other)) => one == other,
            (Self::Stub(one), Self::Stub(other)) => Rc::ptr_eq(one, other),
            _ => false,
        }
    }
}

/// The visitor of a file of CPython that finds what goes in it.
struct Join<'a> {
    source: &'a str,
    ours: Rc<Stub>,
    /// The stub of typeshed, and the ones whose names it has too.
    theirs: Vec<Rc<Stub>>,
    read: &'a dyn Fn(&str) -> Option<String>,
    /// The stubs that only the checker reads, as `_typeshed`, by module.
    modules: HashMap<String, Rc<Stub>>,
    /// The classes at the top of the file.
    classes: BTreeSet<String>,
    /// The names of the classes and functions around the statement.
    path: Vec<String>,
    /// The type parameters of each class and function of `path`.
    params: Vec<Vec<Param>>,
    /// What each name that the join adds stands for.
    added: HashMap<String, Origin>,
    /// The Protocols and the aliases of the stubs, each one after the ones
    /// that it names.
    definitions: String,
    insertions: Vec<(TextSize, String)>,
    error: Option<Error>,
}

impl<'a> Visitor<'a> for Join<'_> {
    fn visit_stmt(&mut self, stmt: &'a ast::Stmt) {
        if self.error.is_some() {
            return;
        }
        let (name, added) = match stmt {
            ast::Stmt::FunctionDef(def) => {
                self.enter(&def.name);
                (&def.name, self.function(def))
            }
            ast::Stmt::ClassDef(def) => {
                self.enter(&def.name);
                (&def.name, self.class(def))
            }
            stmt => {
                self.skip_import(stmt);
                self.skip_main(stmt);
                self.skip_generic_alias(stmt);
                return walk_stmt(self, stmt);
            }
        };
        match added {
            Ok(()) => {
                self.add_params(name.end());
                walk_stmt(self, stmt);
            }
            Err(error) => self.error = Some(error),
        }
        self.path.pop();
        self.params.pop();
    }
}

impl Join<'_> {
    fn enter(&mut self, name: &str) {
        self.path.push(name.to_owned());
        self.params.push(Vec::new());
    }

    /// Add the type parameters of the last class or function of the path,
    /// whose name ends at `at`.
    fn add_params(&mut self, at: TextSize) {
        let text = params_text(self.last_params());
        if !text.is_empty() {
            self.insertions.push((at, text));
        }
    }

    /// Keep the first import of the body of `stmt` from running when it
    /// reads the version in C of a function of the file, as `from _bisect
    /// import *` does. The library has the one in Python alone.
    fn skip_import(&mut self, stmt: &ast::Stmt) {
        let body = stmt.as_try_stmt().and_then(|stmt| stmt.body.first());
        let Some(ast::Stmt::ImportFrom(from)) = body else {
            return;
        };
        if from.level == 0
            && (from.module.as_deref())
                .is_some_and(|module| module.starts_with('_') && !module.starts_with("__"))
        {
            self.skip(from);
        }
    }

    /// Keep `stmt`, a statement of one line, from running.
    fn skip(&mut self, stmt: &impl Ranged) {
        self.insertions.push((stmt.start(), "if 0: ".to_owned()));
    }

    /// Keep `stmt` from running when it is the `if __name__ ==
    /// "__main__":` of the file, which no program runs as its main module.
    fn skip_main(&mut self, stmt: &ast::Stmt) {
        let test = stmt.as_if_stmt().map(|stmt| &*stmt.test);
        if self.path.is_empty()
            && let Some(ast::Expr::Compare(test)) = test
            && let [ast::CmpOp::Eq] = &*test.ops
            && let [ast::Expr::Name(name), ast::Expr::StringLiteral(main)] = &*test.operands
            && name.id == "__name__"
            && main.value.to_str() == "__main__"
        {
            self.insertions.push((test.start(), "0 and ".to_owned()));
        }
    }

    /// Keep `stmt` from running when it is what lets `C[int]` run for a
    /// generic class of the file, the import of `GenericAlias` or the
    /// `__class_getitem__` that calls it. The class of the text has its type
    /// parameters, and the arguments of `C[int]` come from the source.
    fn skip_generic_alias(&mut self, stmt: &ast::Stmt) {
        let is_alias = match stmt {
            ast::Stmt::ImportFrom(from) => {
                from.level == 0
                    && from.module.as_deref() == Some("types")
                    && matches!(&*from.names, [alias]
                        if alias.name.as_str() == "GenericAlias" && alias.asname.is_none())
            }
            ast::Stmt::Assign(assign) => {
                matches!(&*assign.targets, [ast::Expr::Name(target)]
                    if target.id == "__class_getitem__")
                    && slice(self.source, assign.value.range()) == "classmethod(GenericAlias)"
            }
            _ => false,
        };
        if is_alias {
            self.skip(stmt);
        }
    }

    /// Add to `def` the types of its signature, and before it the
    /// signatures that a program sees, when they are not the one of `def`:
    /// the overloads of typeshed, its one signature when ours gives the one
    /// of `def` and `def` is public, or the one with the keywords that
    /// `def` takes in `**kwargs`.
    fn function(&mut self, def: &ast::StmtFunctionDef) -> Result<(), Error> {
        let name = self.path.join(".");
        let ours = Rc::clone(&self.ours);
        let ours = ours.functions.get(&name).map(|defs| (&ours, &**defs));
        let theirs = self.theirs.clone();
        let theirs =
            (theirs.iter()).find_map(|stub| Some((stub, stub.functions.get(&name)?.as_slice())));
        let parameters = &def.parameters;
        let has_all = |some: &ast::Parameters, all: &ast::Parameters| {
            (some.iter_non_variadic_params()).all(|one| {
                (all.iter_non_variadic_params())
                    .any(|other| other.name().as_str() == one.name().as_str())
            })
        };
        // The signatures that a program sees, and whether `def` takes in
        // `**kwargs` a parameter of its own.
        let (stub, signature, seen, has_keywords) = match (ours, theirs) {
            // typeshed says little of a private function, which the file
            // calls with the types of ours.
            (Some((stub, [one])), theirs) => {
                let is_private = def.name.starts_with('_') && !def.name.ends_with("__");
                (stub, one, theirs.filter(|_| !is_private), false)
            }
            (None, Some((stub, [one]))) => {
                let has_keywords = parameters.kwarg.is_some()
                    && one.parameters.kwarg.is_none()
                    && !has_all(&one.parameters, parameters);
                (stub, one, theirs.filter(|_| has_keywords), has_keywords)
            }
            (Some(_), _) => return Err(Error::ManySignatures(name)),
            (None, Some(_)) => return Err(Error::OnlyOverloads(name)),
            (None, None) => return Err(Error::NoSignature(name)),
        };
        let others = &signature.parameters;
        if !has_all(parameters, others) || !has_keywords && !has_all(others, parameters) {
            return Err(Error::OtherParameters(name));
        }
        if let Some((stub, seen)) = seen {
            if !def.decorator_list.is_empty() {
                return Err(Error::Decorated(name));
            }
            self.overloads(def, stub, seen)?;
        }
        for parameter in parameters.iter() {
            let parameter = parameter.as_parameter();
            let other = (others.iter())
                .map(|other| other.as_parameter())
                .find(|other| other.name.as_str() == parameter.name.as_str());
            if let Some(annotation) = other.and_then(|other| other.annotation()) {
                let ty = self.ty(stub, annotation)?;
                self.insertions
                    .push((parameter.name.end(), format!(": {ty}")));
            }
        }
        if let Some(returns) = signature.returns.as_deref() {
            let ty = self.ty(stub, returns)?;
            self.insertions
                .push((parameters.end(), format!(" -> {ty}")));
        }
        self.locals(def, stub, signature)
    }

    /// Add before `def` an overload for each of `seen`, signatures of `stub`.
    fn overloads(
        &mut self,
        def: &ast::StmtFunctionDef,
        stub: &Rc<Stub>,
        seen: &[ast::StmtFunctionDef],
    ) -> Result<(), Error> {
        let indent = indent_of(self.source, def.start());
        let overload = self.import("typing", Some("overload"), "overload")?;
        let mut text = String::new();
        for one in seen {
            let signature = self.signature(stub, one)?;
            text += &format!("@{overload}\n{indent}{signature}: ...\n{indent}");
        }
        self.insertions.push((def.start(), text));
        Ok(())
    }

    /// Add to the first assignment of each local variable that the body of
    /// `signature`, a function of `stub`, annotates, its type.
    fn locals(
        &mut self,
        def: &ast::StmtFunctionDef,
        stub: &Rc<Stub>,
        signature: &ast::StmtFunctionDef,
    ) -> Result<(), Error> {
        for local in signature
            .body
            .iter()
            .filter_map(ast::Stmt::as_ann_assign_stmt)
        {
            let name = local
                .target
                .as_name_expr()
                .ok_or_else(|| stub.error(local))?;
            let mut first = FirstAssignment {
                name: &name.id,
                end: None,
            };
            first.visit_body(&def.body);
            let Some(end) = first.end else {
                return Err(Error::Local(format!("{}.{}", self.path.join("."), name.id)));
            };
            let ty = self.ty(stub, &local.annotation)?;
            self.insertions.push((end, format!(": {ty}")));
        }
        Ok(())
    }

    /// Add to `def` its type parameters and the attributes that a stub has
    /// and a method of `def` assigns.
    fn class(&mut self, def: &ast::StmtClassDef) -> Result<(), Error> {
        let name = self.path.join(".");
        let stubs: Vec<_> = std::iter::once(&self.ours)
            .chain(&self.theirs)
            .cloned()
            .collect();
        let params = stubs
            .iter()
            .find_map(|stub| Some((stub, stub.params.get(&name)?)));
        if let Some((stub, params)) = params {
            for param in params {
                self.name(stub, &param.id)?;
            }
        }
        let mut assigned = Assigned::default();
        assigned.visit_body(&def.body);
        let attributes = stubs
            .iter()
            .find_map(|stub| Some((stub, stub.attributes.get(&name)?)));
        let Some((stub, attributes)) = attributes else {
            return Ok(());
        };
        let first = def.body.first().expect("a statement of a class");
        let indent = indent_of(self.source, first.start());
        for (attribute, ty) in attributes {
            if !assigned.names.contains(attribute) {
                continue;
            }
            let ty = self.ty(stub, ty)?;
            let insertion = if is_docstring_stmt(first) {
                (first.end(), format!("\n{indent}{attribute}: {ty}"))
            } else {
                (first.start(), format!("{attribute}: {ty}\n{indent}"))
            };
            self.insertions.push(insertion);
        }
        Ok(())
    }

    /// The `def` line of `def`, a function of `stub`, without its colon.
    fn signature(&mut self, stub: &Rc<Stub>, def: &ast::StmtFunctionDef) -> Result<String, Error> {
        let (range, types) = signature_of(def);
        self.params.push(Vec::new());
        let text = self.copy(stub, range, &types);
        let params = params_text(&self.params.pop().expect("the parameters of the function"));
        Ok(format!("def {}{params}{}", def.name, text?))
    }

    /// The text of `range` in `stub`, with the names of `types`, the types
    /// in it, as the file reads them.
    fn copy(
        &mut self,
        stub: &Rc<Stub>,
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
            text += slice(&stub.text, TextRange::new(last, name.start()));
            text += &self.name(stub, &name.id)?;
            last = name.end();
        }
        text += slice(&stub.text, TextRange::new(last, range.end()));
        Ok(text)
    }

    /// The text of `ty`, a type of `stub`, as [`Self::copy`] gives it.
    fn ty(&mut self, stub: &Rc<Stub>, ty: &ast::Expr) -> Result<String, Error> {
        self.copy(stub, ty.range(), &[ty])
    }

    /// `id`, a name in a type of `stub`, as the file reads it. A type
    /// variable becomes a type parameter of the last class or function of
    /// the path, when none around it has it.
    fn name(&mut self, first: &Rc<Stub>, id: &str) -> Result<String, Error> {
        let mut found = (Rc::clone(first), id.to_owned());
        loop {
            let (stub, name) = &found;
            match stub.names.get(name) {
                // A builtin.
                None if Rc::ptr_eq(stub, first) => return Ok(name.clone()),
                None | Some(Name::Variable) => return Err(Error::Name(id.to_owned())),
                Some(Name::Unread(text)) => return Err(Error::Stub(text.clone())),
                // No module of this name runs, so the text gets what the
                // name stands for.
                Some(Name::Import {
                    module,
                    name: Some(name),
                }) if module == "_typeshed" => {
                    let stub = match self.modules.get(module) {
                        Some(stub) => Rc::clone(stub),
                        None => {
                            let stub = stub_of(self.read, module)?;
                            self.modules.insert(module.clone(), Rc::clone(&stub));
                            stub
                        }
                    };
                    found = (stub, name.clone());
                }
                Some(Name::Import { module, name }) => {
                    return self.import(module, name.as_deref(), id);
                }
                Some(Name::TypeVar(variable)) => return self.param(stub, variable, id),
                Some(Name::Class(_)) if self.classes.contains(name) => return Ok(name.clone()),
                Some(Name::Class(def)) => return self.protocol(stub, def),
                Some(Name::Alias(ty)) => {
                    return self.define(stub, name, |join, name| {
                        let ty = join.ty(stub, ty)?;
                        let params = params_text(join.last_params());
                        Ok(format!("type {name}{params} = {ty}\n"))
                    });
                }
            }
        }
    }

    /// The name that the file gives to `name` of `module`, or to the module
    /// itself, which a stub reads as `id`.
    fn import(&mut self, module: &str, name: Option<&str>, id: &str) -> Result<String, Error> {
        let import = match name {
            Some(name) => format!("from {module} import {name} as "),
            None => format!("import {module} as "),
        };
        let (name, _) = self.reserve(id, Origin::Import(import))?;
        Ok(name)
    }

    /// The name that the file gives to `id` of `origin`, and whether it is a
    /// new one.
    fn reserve(&mut self, id: &str, origin: Origin) -> Result<(String, bool), Error> {
        let name = format!("{RESERVED_PREFIX}{id}");
        match self.added.get(&name) {
            None => {
                self.added.insert(name.clone(), origin);
                Ok((name, true))
            }
            Some(known) if *known == origin => Ok((name, false)),
            Some(_) => Err(Error::Name(id.to_owned())),
        }
    }

    /// The type parameter that stands for `variable`, which a type reads as
    /// `id`, and whose bound is a type of `stub`.
    fn param(&mut self, stub: &Rc<Stub>, variable: &TypeVar, id: &str) -> Result<String, Error> {
        let name = format!("{RESERVED_PREFIX}{id}");
        if self.params.iter().flatten().any(|param| param.name == name) {
            return Ok(name);
        }
        let mut bound = String::new();
        if let Some(ty) = &variable.bound {
            bound = format!(": {}", self.ty(stub, ty)?);
        } else if !variable.constraints.is_empty() {
            let types = (variable.constraints.iter())
                .map(|ty| self.ty(stub, ty))
                .collect::<Result<Vec<_>, _>>()?;
            bound = format!(": ({})", types.join(", "));
        }
        let params = self.params.last_mut().expect("a class or a function");
        params.push(Param {
            name: name.clone(),
            bound,
        });
        Ok(name)
    }

    /// The name of the copy of `def`, a Protocol of `stub`, in the text.
    fn protocol(&mut self, stub: &Rc<Stub>, def: &ast::StmtClassDef) -> Result<String, Error> {
        let is = |base: &ast::Expr, name| stub.typing_name(base) == Some(name);
        if !def.bases().iter().any(|base| is(base, "Protocol")) || !def.keywords().is_empty() {
            return Err(Error::Name(def.name.to_string()));
        }
        self.define(stub, &def.name, |join, name| {
            join.protocol_text(stub, def, name)
        })
    }

    /// The name of the copy of `id`, a type of `stub`, in the text, which
    /// `copy` gives for the name of the copy.
    fn define(
        &mut self,
        stub: &Rc<Stub>,
        id: &str,
        copy: impl FnOnce(&mut Self, &str) -> Result<String, Error>,
    ) -> Result<String, Error> {
        let (name, is_new) = self.reserve(id, Origin::Stub(Rc::clone(stub)))?;
        if is_new {
            // The type parameters around the type that reads the name are
            // not in scope in it.
            let outer = std::mem::replace(&mut self.params, vec![Vec::new()]);
            let text = copy(self, &name);
            self.params = outer;
            self.definitions += &text?;
        }
        Ok(name)
    }

    /// The type parameters of the last class or function of the path.
    fn last_params(&self) -> &[Param] {
        self.params.last().expect("a class or a function")
    }

    /// The copy of `def`, a Protocol of `stub`, with the name `name`.
    fn protocol_text(
        &mut self,
        stub: &Rc<Stub>,
        def: &ast::StmtClassDef,
        name: &str,
    ) -> Result<String, Error> {
        for param in stub.params.get(def.name.as_str()).into_iter().flatten() {
            self.name(stub, &param.id)?;
        }
        let mut bases = Vec::new();
        for base in def.bases() {
            match stub.typing_name(base) {
                Some("Protocol") => {
                    bases.push(self.import("typing", Some("Protocol"), "Protocol")?);
                }
                Some("Generic") => {}
                _ => bases.push(self.ty(stub, base)?),
            }
        }
        let mut body = String::new();
        for stmt in &def.body {
            match stmt {
                ast::Stmt::FunctionDef(def) => {
                    for decorator in &def.decorator_list {
                        let range = decorator.range();
                        let decorator = self.copy(stub, range, &[&decorator.expression])?;
                        body += &format!("    {decorator}\n");
                    }
                    body += &format!("    {}: ...\n", self.signature(stub, def)?);
                }
                ast::Stmt::AnnAssign(assign) if assign.value.is_none() => {
                    let ty = self.copy(stub, assign.range(), &[&*assign.annotation])?;
                    body += &format!("    {ty}\n");
                }
                // A docstring, or `...`.
                ast::Stmt::Expr(_) => {}
                stmt => return Err(stub.error(stmt)),
            }
        }
        if body.is_empty() {
            body += "    ...\n";
        }
        let params = params_text(self.last_params());
        Ok(format!(
            "class {name}{params}({}):\n{body}",
            bases.join(", ")
        ))
    }
}

/// The text of `params` after the name of a class or of a function.
fn params_text(params: &[Param]) -> String {
    if params.is_empty() {
        return String::new();
    }
    let params: Vec<_> = (params.iter())
        .map(|param| format!("{}{}", param.name, param.bound))
        .collect();
    format!("[{}]", params.join(", "))
}

/// The spaces before `offset` in its line.
fn indent_of(source: &str, offset: TextSize) -> &str {
    let before = slice(source, TextRange::up_to(offset));
    before.rsplit('\n').next().unwrap_or_default()
}

/// The visitor that finds the end of the target of the first assignment of
/// a local variable of a function, outside the functions in it.
struct FirstAssignment<'n> {
    name: &'n str,
    end: Option<TextSize>,
}

impl<'a> StatementVisitor<'a> for FirstAssignment<'_> {
    fn visit_stmt(&mut self, stmt: &'a ast::Stmt) {
        match stmt {
            _ if self.end.is_some() => {}
            ast::Stmt::FunctionDef(_) | ast::Stmt::ClassDef(_) => {}
            ast::Stmt::Assign(assign) => {
                if let [ast::Expr::Name(target)] = &*assign.targets
                    && target.id == self.name
                {
                    self.end = Some(target.end());
                }
            }
            stmt => walk_statement(self, stmt),
        }
    }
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

    const TYPESHED: &str = indoc! {r#"
        import sys
        from collections.abc import Set as AbstractSet
        from typing import Any, Protocol, TypeAlias, TypeVar, overload

        _T_contra = TypeVar("_T_contra", contravariant=True)
        _T_co = TypeVar("_T_co", covariant=True)
        _T = TypeVar("_T")

        class Bool(Protocol):
            def __bool__(self) -> bool: ...

        class Less(Protocol[_T_contra]):
            """Doc."""
            def __lt__(self, other: _T_contra, /) -> Bool: ...

        class Greater(Protocol[_T_contra]):
            def __gt__(self, other: _T_contra, /) -> Bool: ...

        Order: TypeAlias = Less[Any] | Greater[Any]
        OrderT = TypeVar("OrderT", bound=Order)  # why

        class Items(Protocol[_T_co]):
            size: int
            @overload
            def items(self) -> AbstractSet[_T_co]: ...
            @overload
            def items(self, other: _T, /) -> AbstractSet[_T_co | _T]: ...

        class Named(Bool, Protocol): ...

        Pair: TypeAlias = tuple[_T, _T]
        sentinel: Any
        class Plain: ...
    "#};

    const FAST: &str = indoc! {"
        from _typeshed import OrderT as _T
        def push(heap: list[_T], item: _T, /) -> None:
            '''Doc.'''
    "};

    /// The stubs of typeshed that the tests read by their module.
    fn read(module: &str) -> Option<String> {
        let text = match module {
            "_typeshed" => TYPESHED,
            "_fast" => FAST,
            _ => return None,
        };
        Some(text.to_owned())
    }

    fn join(source: &str, ours: &str, typeshed: &str) -> Result<Typed, Error> {
        typed(source, ours, typeshed, &read)
    }

    /// The text of the join of `source` with `stub`.
    fn text(source: &str, stub: &str) -> String {
        let joined = join(source, stub, "").expect("a join");
        joined.text().to_owned()
    }

    fn error(source: &str, stub: &str) -> Error {
        join(source, stub, "").expect_err("an error of the join")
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

    /// A program sees the types of typeshed, but not of a private function.
    #[test]
    fn our_stub_gives_the_types_of_a_function_that_both_have() {
        let source = "def f(a): pass\ndef g(a): pass\ndef _h(a): pass\n";
        let ours = "def g(a: str) -> None: ...\ndef _h(a: str) -> None: ...\n";
        let typeshed = ["f", "g", "_h"].map(|name| format!("def {name}(a: int) -> None: ...\n"));
        let joined = join(source, ours, &typeshed.concat()).expect("a join");
        assert_eq!(
            joined.text(),
            indoc! {"
                from typing import overload as __spython_overload
                def f(a: int) -> None: pass
                @__spython_overload
                def g(a: int) -> None: ...
                def g(a: str) -> None: pass
                def _h(a: str) -> None: pass
            "}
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
            join(&source, "", stub).expect("a join").text(),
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
        let joined = join(source, "def f(a: int, b: str) -> int: ...\n", "").expect("a join");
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
    fn the_overloads_of_typeshed_go_before_the_signature_of_our_stub() {
        let typeshed = indoc! {"
            from typing import overload
            @overload
            def f(a: int, *, key: None = None) -> int:
                '''Doc.'''
            @overload
            def f(a: str, *, key: int) -> str: ...
        "};
        let ours = indoc! {"
            from typing import Any
            def f(a: int | str, *, key: int | None = None) -> Any: ...
        "};
        let joined = join("def f(a, *, key=None):\n    return a\n", ours, typeshed);
        assert_eq!(
            joined.expect("a join").text(),
            indoc! {"
                from typing import Any as __spython_Any
                from typing import overload as __spython_overload
                @__spython_overload
                def f(a: int, *, key: None = None) -> int: ...
                @__spython_overload
                def f(a: str, *, key: int) -> str: ...
                def f(a: int | str, *, key: int | None=None) -> __spython_Any:
                    return a
            "}
        );
    }

    /// `push` is in a stub that the one of the file imports with `*`.
    #[test]
    fn the_signature_of_typeshed_is_the_overload_of_the_one_of_our_stub() {
        let ours = indoc! {"
            from typing import Any, Protocol, TypeVar
            class LT(Protocol):
                def __lt__(self, other: Any, /) -> bool: ...
            T = TypeVar('T', bound=LT)
            def push(x: list[T], item: T) -> None: ...
        "};
        let joined = join("def push(x, item): pass\n", ours, "from _fast import *\n");
        assert_eq!(
            joined.expect("a join").text(),
            indoc! {"
                from typing import Any as __spython_Any
                from typing import Protocol as __spython_Protocol
                from typing import overload as __spython_overload
                class __spython_Bool(__spython_Protocol):
                    def __bool__(self) -> bool: ...
                class __spython_Less[__spython__T_contra](__spython_Protocol):
                    def __lt__(self, other: __spython__T_contra, /) -> __spython_Bool: ...
                class __spython_Greater[__spython__T_contra](__spython_Protocol):
                    def __gt__(self, other: __spython__T_contra, /) -> __spython_Bool: ...
                type __spython_Order = __spython_Less[__spython_Any] | __spython_Greater[__spython_Any]
                class __spython_LT(__spython_Protocol):
                    def __lt__(self, other: __spython_Any, /) -> bool: ...
                @__spython_overload
                def push[__spython__T: __spython_Order](heap: list[__spython__T], item: __spython__T, /) -> None: ...
                def push[__spython_T: __spython_LT](x: list[__spython_T], item: __spython_T) -> None: pass
            "}
        );
    }

    #[test]
    fn a_class_gets_the_type_variables_of_its_stub() {
        let source = indoc! {"
            class C:
                def __init__(self, a):
                    self.a = a
                def f(self, b): pass
                def g(self, b): pass
        "};
        let ours = indoc! {"
            from typing import Generic, TypeVar
            _T = TypeVar('_T')
            class C(Generic[_T]):
                a: list[_T]
        "};
        let typeshed = indoc! {"
            from _typeshed import Items, Pair
            from typing import Generic, TypeVar
            _T = TypeVar('_T')
            _S = TypeVar('_S', int, str)
            class C(Generic[_T]):
                def __init__(self, a: list[_T]) -> None: ...
                def f(self, b: Items[_S]) -> dict[_S, _T]: ...
                def g(self, b: C[_T]) -> Pair[_T]: ...
        "};
        assert_eq!(
            join(source, ours, typeshed).expect("a join").text(),
            indoc! {"
                from collections.abc import Set as __spython_AbstractSet
                from typing import Protocol as __spython_Protocol
                from typing import overload as __spython_overload
                class __spython_Items[__spython__T_co](__spython_Protocol):
                    size: int
                    @__spython_overload
                    def items(self) -> __spython_AbstractSet[__spython__T_co]: ...
                    @__spython_overload
                    def items[__spython__T](self, other: __spython__T, /) -> __spython_AbstractSet[__spython__T_co | __spython__T]: ...
                type __spython_Pair[__spython__T] = tuple[__spython__T, __spython__T]
                class C[__spython__T]:
                    a: list[__spython__T]
                    def __init__(self, a: list[__spython__T]) -> None:
                        self.a = a
                    def f[__spython__S: (int, str)](self, b: __spython_Items[__spython__S]) -> dict[__spython__S, __spython__T]: pass
                    def g(self, b: C[__spython__T]) -> __spython_Pair[__spython__T]: pass
            "}
        );
    }

    /// The error comes only when a type reads the name.
    #[test]
    fn a_name_that_the_join_does_not_read_stays_out_of_the_text() {
        let stub = indoc! {"
            from typing_extensions import ParamSpec, TypeAlias, TypeVar
            _P = ParamSpec('_P')
            _D = TypeVar('_D', default=int)
            _T = TypeVar('_T')
            Items: TypeAlias = list[_T]
            def f(a: Items[_T]) -> _T: ...
        "};
        assert_eq!(
            text("def f(a): pass\n", stub),
            indoc! {"
                type __spython_Items[__spython__T] = list[__spython__T]
                def f[__spython__T](a: __spython_Items[__spython__T]) -> __spython__T: pass
            "}
        );
    }

    #[test]
    fn a_protocol_without_a_body_has_a_body_in_the_text() {
        let joined = text(
            "def f(a): pass\n",
            "from _typeshed import Named\ndef f(a: Named) -> None: ...\n",
        );
        let named = "class __spython_Named(__spython_Bool, __spython_Protocol):\n    ...\n";
        assert!(joined.contains(named), "{joined}");
    }

    #[test]
    fn the_first_assignment_of_a_local_variable_gets_its_type() {
        let source = indoc! {"
            def f():
                def h():
                    stack = 1
                stack[0] = 1
                if h:
                    stack = []
                stack = []
        "};
        let ours = indoc! {"
            def f() -> None:
                stack: list[int]
            class f:
                def h() -> None: ...
        "};
        let expected = source.replacen("():", "() -> None:", 2).replacen(
            "stack = []",
            "stack: list[int] = []",
            1,
        );
        assert_eq!(text(source, ours), expected);
    }

    #[test]
    fn an_import_of_the_functions_in_c_and_the_main_code_do_not_run() {
        let source = indoc! {"
            try:
                from _fast import *
            except ImportError:
                pass
            try:
                from fast import g
            except ImportError:
                pass
            if __name__ != '__main__':
                a = 1
            if __name__ == '__main__':
                a = 2
        "};
        assert_eq!(
            text(source, ""),
            indoc! {"
                try:
                    if 0: from _fast import *
                except ImportError:
                    pass
                try:
                    from fast import g
                except ImportError:
                    pass
                if __name__ != '__main__':
                    a = 1
                if 0 and __name__ == '__main__':
                    a = 2
            "}
        );
    }

    #[test]
    fn what_makes_an_alias_of_a_generic_class_does_not_run() {
        let source = indoc! {"
            from types import GenericAlias
            class C:
                __class_getitem__ = classmethod(GenericAlias)
                other = classmethod(GenericAlias)
        "};
        assert_eq!(
            text(source, ""),
            indoc! {"
                if 0: from types import GenericAlias
                class C:
                    if 0: __class_getitem__ = classmethod(GenericAlias)
                    other = classmethod(GenericAlias)
            "}
        );
    }

    #[test]
    fn a_condition_of_a_stub_holds_for_the_version_of_the_library() {
        let stub = indoc! {"
            import sys
            if sys.version_info >= (3, 14):
                def f() -> int: ...
            elif sys.version_info >= (3, 13):
                def f() -> str: ...
            else:
                def f() -> bytes: ...
            class C:
                if sys.version_info < (3, 13):
                    def g() -> int: ...
                else:
                    def g() -> str: ...
        "};
        let source = "def f(): pass\nclass C:\n    def g(): pass\n";
        assert_eq!(text(source, stub), source.replace("()", "() -> str"));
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
                "v: int\ndef f(a: v) -> None: ...\n",
                Error::Name(f("v")),
            ),
            (
                "def f(a): pass\n",
                "from _typeshed import sentinel\ndef f(a: sentinel) -> None: ...\n",
                Error::Name(f("sentinel")),
            ),
            (
                "def f(a): pass\n",
                "from _typeshed import missing\ndef f(a: missing) -> None: ...\n",
                Error::Name(f("missing")),
            ),
            (
                "def f(a): pass\n",
                "from _typeshed import Plain\ndef f(a: Plain) -> None: ...\n",
                Error::Name(f("Plain")),
            ),
            (
                "def f(a): pass\n",
                "from _other import *\n",
                Error::Stub(f("from _other import *")),
            ),
            (
                "def f(): pass\n",
                "def f() -> None:\n    a: int\n",
                Error::Local(f("f.a")),
            ),
            (
                "def f(): pass\n",
                "if sys.platform == 'linux':\n    def f() -> None: ...\n",
                Error::Stub(f("sys.platform == 'linux'")),
            ),
            (
                "def f(a): pass\n",
                "from typing import TypeVar\nT = TypeVar('T', default=int)\ndef f(a: T) -> None: ...\n",
                Error::Stub(f("T = TypeVar('T', default=int)")),
            ),
            (
                "def f(a): pass\n",
                "from typing import ParamSpec\nP = ParamSpec('P')\ndef f(a: P) -> None: ...\n",
                Error::Stub(f("P = ParamSpec('P')")),
            ),
            (
                "def f(a): pass\n",
                "def f(a: int) -> None: ...\ndef f(a: str) -> None: ...\n",
                Error::ManySignatures(f("f")),
            ),
            (
                "def f(a): pass\n",
                "from typing_extensions import overload\n@overload\ndef f(a: int) -> None: ...\n@overload\ndef f(a: str) -> None: ...\n",
                Error::ManySignatures(f("f")),
            ),
        ] {
            assert_eq!(error(source, stub), expected, "{source}");
        }
        let overloads = "@overload\ndef f() -> int: ...\n".repeat(2);
        let overloads = format!("from typing import overload\n{overloads}");
        let missing = join("def f(): pass\n", "", &overloads).expect_err("no signature of ours");
        assert_eq!(missing, Error::OnlyOverloads(f("f")));
        let one = "def f() -> int: ...\n";
        let decorated = join("@d\ndef f(): pass\n", one, one).expect_err("a decorator");
        assert_eq!(decorated, Error::Decorated(f("f")));
        let star = join("def f(): pass\n", "", "from _other import *\n");
        assert_eq!(star.expect_err("no module"), Error::NoStub(f("_other")));
        // Two types of one name.
        let ours = "from re import A\ndef f(a: A) -> None: ...\n";
        let typeshed = "from sys import A\ndef g(a: A) -> None: ...\n";
        let clash = join("def f(a): pass\ndef g(a): pass\n", ours, typeshed);
        assert_eq!(clash.expect_err("two types"), Error::Name(f("A")));
        assert!(matches!(error("def\n", ""), Error::Syntax(_)));
    }
}
