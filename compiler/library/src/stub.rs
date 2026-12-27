//! A stub of typeshed or of ours, as the join reads it.

use std::collections::HashMap;

use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange};

use crate::typed::{Error, parse, slice};

/// The version of Python that the conditions of a stub ask for.
const VERSION: [i64; 2] = [3, 13];

/// What a name at the top of a stub stands for.
pub(crate) enum Name {
    /// `name` of `module`, or the module itself for no name.
    Import {
        module: String,
        name: Option<String>,
    },
    TypeVar(TypeVar),
    Class(ast::StmtClassDef),
    Alias(ast::Expr),
    /// A variable, which is no type.
    Variable,
    /// A name whose value the join does not read, with the text of its
    /// assignment.
    Unread(String),
}

/// The types that a type variable may stand for.
#[derive(Default)]
pub(crate) struct TypeVar {
    pub bound: Option<ast::Expr>,
    pub constraints: Vec<ast::Expr>,
}

/// The names of a stub.
#[derive(Default)]
pub(crate) struct Stub {
    pub text: String,
    /// The `def`s of each function, by its qualified name, which are more
    /// than one when they are overloads.
    pub functions: HashMap<String, Vec<ast::StmtFunctionDef>>,
    /// The attributes of each class, each one with its type, by the
    /// qualified name of the class.
    pub attributes: HashMap<String, Vec<(String, ast::Expr)>>,
    /// The type variables of each class with some, by its qualified name.
    pub params: HashMap<String, Vec<ast::ExprName>>,
    pub names: HashMap<String, Name>,
    /// The modules whose names the stub has too, with `import *`.
    pub stars: Vec<String>,
}

impl Stub {
    pub fn new(text: &str) -> Result<Self, Error> {
        let mut stub = Self {
            text: text.to_owned(),
            ..Self::default()
        };
        stub.read(parse(text)?, "")?;
        Ok(stub)
    }

    /// The error of a part of the stub that the join does not read.
    pub fn error(&self, node: &impl Ranged) -> Error {
        Error::Stub(slice(&self.text, node.range()).to_owned())
    }

    /// The name of the module `typing` that `expr`, with its type arguments
    /// or without them, stands for. `typing_extensions` has the same names.
    pub fn typing_name(&self, expr: &ast::Expr) -> Option<&str> {
        match self.names.get(name_of(expr)?)? {
            Name::Import {
                module,
                name: Some(name),
            } if module == "typing" || module == "typing_extensions" => Some(name),
            _ => None,
        }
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
                    (self.functions.entry(name.clone()).or_default()).push(def);
                    if let Some(defs @ [_, _, ..]) = self.functions.get(&name).map(Vec::as_slice)
                        && !defs.iter().all(|def| self.is_overload(def))
                    {
                        return Err(Error::ManySignatures(name));
                    }
                }
                ast::Stmt::ClassDef(def) => {
                    let name = qualified(&def.name);
                    let params = self.class_params(&def)?;
                    if !params.is_empty() {
                        self.params.insert(name.clone(), params);
                    }
                    if class.is_empty() {
                        self.names.insert(name.clone(), Name::Class(def.clone()));
                    }
                    self.read(def.body, &name)?;
                }
                ast::Stmt::AnnAssign(assign) => {
                    let Some(target) = assign.target.as_name_expr() else {
                        return Err(self.error(&assign));
                    };
                    let name = target.id.to_string();
                    let is_alias = self.typing_name(&assign.annotation) == Some("TypeAlias");
                    if class.is_empty() {
                        let value = match assign.value {
                            Some(value) if is_alias => Name::Alias(*value),
                            _ => Name::Variable,
                        };
                        self.names.insert(name, value);
                    } else {
                        (self.attributes.entry(class.to_owned()).or_default())
                            .push((name, *assign.annotation));
                    }
                }
                ast::Stmt::Import(import) => {
                    for alias in &import.names {
                        let name = alias.asname.as_ref().unwrap_or(&alias.name);
                        let module = alias.name.to_string();
                        let import = Name::Import { module, name: None };
                        self.names.insert(name.to_string(), import);
                    }
                }
                ast::Stmt::ImportFrom(from) if from.level == 0 => {
                    let module = from
                        .module
                        .as_ref()
                        .expect("a module of an absolute import");
                    for alias in &from.names {
                        if alias.name.as_str() == "*" {
                            self.stars.push(module.to_string());
                            continue;
                        }
                        let name = alias.asname.as_ref().unwrap_or(&alias.name);
                        let import = Name::Import {
                            module: module.to_string(),
                            name: Some(alias.name.to_string()),
                        };
                        self.names.insert(name.to_string(), import);
                    }
                }
                // Only a type reads a name of the stub, and a method or an
                // attribute of a class is no type.
                ast::Stmt::Assign(assign) if class.is_empty() => {
                    let variable = (assign.value.as_call_expr())
                        .filter(|call| self.typing_name(&call.func) == Some("TypeVar"))
                        .and_then(type_var);
                    let value = variable.map_or_else(
                        || Name::Unread(slice(&self.text, assign.range()).to_owned()),
                        Name::TypeVar,
                    );
                    if let [ast::Expr::Name(target)] = &*assign.targets {
                        self.names.insert(target.id.to_string(), value);
                    }
                }
                ast::Stmt::Assign(_) => {}
                ast::Stmt::If(test) => {
                    let body = self.taken(test)?;
                    self.read(body, class)?;
                }
                // A docstring, or the `...` of an empty class.
                ast::Stmt::Expr(_) | ast::Stmt::Pass(_) => {}
                stmt => return Err(self.error(&stmt)),
            }
        }
        Ok(())
    }

    /// The type variables of `def`, in the order of its `Generic` or its
    /// `Protocol`.
    fn class_params(&self, def: &ast::StmtClassDef) -> Result<Vec<ast::ExprName>, Error> {
        let generic = def.bases().iter().find_map(|base| match base {
            ast::Expr::Subscript(base)
                if matches!(self.typing_name(&base.value), Some("Generic" | "Protocol")) =>
            {
                Some(&*base.slice)
            }
            _ => None,
        });
        let params = match generic {
            None => return Ok(Vec::new()),
            Some(ast::Expr::Tuple(params)) => &*params.elts,
            Some(param) => std::slice::from_ref(param),
        };
        (params.iter())
            .map(|param| param.as_name_expr().cloned())
            .collect::<Option<_>>()
            .ok_or_else(|| self.error(def))
    }

    /// Returns `true` if `def` has the decorator `overload`, `false`
    /// otherwise.
    fn is_overload(&self, def: &ast::StmtFunctionDef) -> bool {
        (def.decorator_list.iter())
            .any(|decorator| self.typing_name(&decorator.expression) == Some("overload"))
    }

    /// The body of the clause of `stmt` that holds for [`VERSION`].
    fn taken(&self, stmt: ast::StmtIf) -> Result<ast::Suite, Error> {
        if self.holds(&stmt.test)? {
            return Ok(stmt.body);
        }
        for clause in stmt.elif_else_clauses {
            let holds = clause
                .test
                .as_ref()
                .map_or(Ok(true), |test| self.holds(test))?;
            if holds {
                return Ok(clause.body);
            }
        }
        Ok(ast::Suite::default())
    }

    /// The truth of `test`, as `sys.version_info >= (3, 11)`.
    fn holds(&self, test: &ast::Expr) -> Result<bool, Error> {
        let version = (test.as_compare_expr()).and_then(|test| {
            let ([left, right], [op]) = (&*test.operands, &*test.ops) else {
                return None;
            };
            let info = left.as_attribute_expr()?;
            if name_of(&info.value) != Some("sys") || info.attr.as_str() != "version_info" {
                return None;
            }
            let version = (right.as_tuple_expr()?.elts.iter())
                .map(|part| part.as_number_literal_expr()?.value.as_int()?.as_i64())
                .collect::<Option<Vec<_>>>()?;
            match op {
                ast::CmpOp::GtE => Some(VERSION.as_slice() >= version.as_slice()),
                ast::CmpOp::Lt => Some(VERSION.as_slice() < version.as_slice()),
                _ => None,
            }
        });
        version.ok_or_else(|| self.error(test))
    }
}

/// The name that `expr` is, without its type arguments.
fn name_of(expr: &ast::Expr) -> Option<&str> {
    match expr {
        ast::Expr::Name(name) => Some(&name.id),
        ast::Expr::Subscript(subscript) => name_of(&subscript.value),
        _ => None,
    }
}

/// The type variable that `call`, a call of `TypeVar`, gives, and `None` for
/// one with a default, which the join does not read. A type parameter has no
/// variance, which the checker infers.
fn type_var(call: &ast::ExprCall) -> Option<TypeVar> {
    let mut variable = TypeVar {
        bound: None,
        constraints: call.arguments.args.iter().skip(1).cloned().collect(),
    };
    for keyword in &call.arguments.keywords {
        match keyword.arg.as_deref() {
            Some("bound") => variable.bound = Some(keyword.value.clone()),
            Some("covariant" | "contravariant") => {}
            _ => return None,
        }
    }
    Some(variable)
}

/// The range of the signature of `def` after its name, without its colon,
/// and the types in it.
pub(crate) fn signature_of(def: &ast::StmtFunctionDef) -> (TextRange, Vec<&ast::Expr>) {
    let mut types: Vec<_> = (def.parameters.iter())
        .filter_map(|parameter| parameter.as_parameter().annotation())
        .collect();
    let returns = def.returns.as_deref();
    types.extend(returns);
    let end = returns.map_or(def.parameters.end(), Ranged::end);
    (TextRange::new(def.parameters.start(), end), types)
}
