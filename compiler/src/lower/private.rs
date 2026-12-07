//! The private names, as `__x`. In the code of a class `C`, CPython reads
//! `__x` as `_C__x`, and the checker reads it as `__x`.

use std::collections::{HashMap, HashSet};

use ruff_python_ast as ast;
use ruff_python_ast::visitor::source_order::{self, SourceOrderVisitor};
use ruff_text_size::{Ranged, TextRange};

use ty_python_semantic::types::lowering::{Shape, expr_shape};

use super::class::Kind;
use super::{Lowering, Unit, unsupported};
use crate::Error;

/// Refuses a private name in the code of a class of `suite`, as a variable,
/// a parameter, an import or the name of a keyword argument. The name of an
/// attribute or of a method of the class may be private.
pub(super) fn check_names(suite: &[ast::Stmt]) -> Result<(), Error> {
    let mut names = Names::default();
    names.visit_body(suite);
    names.error.map_or(Ok(()), Err)
}

/// Returns `true` if a class changes `name`, `false` otherwise. CPython
/// takes the dots of an `import` for a part of the name, and binds the
/// name before the first one.
fn is_private(name: &str) -> bool {
    let bound = name.split('.').next().unwrap_or(name);
    bound.starts_with("__") && !bound.ends_with("__")
}

/// `name` as CPython reads it in the code of the class `class`.
pub(super) fn mangled(class: &str, name: &str) -> String {
    let class = class.trim_start_matches('_');
    if class.is_empty() || !is_private(name) {
        return name.to_owned();
    }
    format!("_{class}{name}")
}

/// The name in CPython of the attribute `name` of an object, where `defs`
/// are the classes of the object.
pub(super) fn in_cpython<'d>(
    mut defs: impl Iterator<Item = &'d ast::StmtClassDef>,
    name: &str,
) -> String {
    if !is_private(name) {
        return name.to_owned();
    }
    defs.find(|def| own_names(def).iter().any(|(own, _)| *own == name))
        .map_or_else(|| name.to_owned(), |def| mangled(&def.name, name))
}

/// The name that CPython gives each private attribute in the code of a
/// class of `suite`, by the range of the name.
pub(super) fn attribute_names(suite: &[ast::Stmt]) -> HashMap<TextRange, String> {
    (Attributes::of(suite).reads.into_iter())
        .filter_map(|(class, attr)| Some((attr.attr.range(), mangled(&class?.name, &attr.attr))))
        .collect()
}

/// The private names that the code of `def` gives to an attribute, each
/// with its first place. The body binds it, or a method assigns it.
fn own_names(def: &ast::StmtClassDef) -> Vec<(&str, TextRange)> {
    let mut names = Vec::new();
    for stmt in &def.body {
        match stmt {
            ast::Stmt::FunctionDef(def) => names.push((def.name.as_str(), def.name.range())),
            _ => names.extend(
                (targets(stmt).iter())
                    .filter_map(|target| target.as_name_expr())
                    .map(|name| (name.id.as_str(), name.range())),
            ),
        }
    }
    names.extend(
        (Attributes::of(&def.body).reads.into_iter())
            .filter(|(_, attr)| attr.ctx.is_store())
            .map(|(_, attr)| (attr.attr.as_str(), attr.range())),
    );
    names.retain(|(name, _)| is_private(name));
    names
}

/// The targets of `stmt`, an assignment, and none for another statement.
fn targets(stmt: &ast::Stmt) -> &[ast::Expr] {
    match stmt {
        ast::Stmt::Assign(node) => &node.targets,
        ast::Stmt::AnnAssign(node) => std::slice::from_ref(&*node.target),
        _ => &[],
    }
}

/// The private attributes of some code.
#[derive(Default)]
struct Attributes<'a> {
    class: Option<&'a ast::StmtClassDef>,
    /// Each read, assignment or `del` of a private attribute, with the class
    /// around it.
    reads: Vec<(Option<&'a ast::StmtClassDef>, &'a ast::ExprAttribute)>,
    /// The `class` statements.
    classes: Vec<&'a ast::StmtClassDef>,
    /// Every name in the code that starts with `_`.
    names: Vec<(&'a str, TextRange)>,
}

impl<'a> Attributes<'a> {
    fn of(suite: &'a [ast::Stmt]) -> Self {
        let mut attributes = Self::default();
        attributes.visit_body(suite);
        attributes
    }

    fn add_name(&mut self, name: &'a str, range: TextRange) {
        if name.starts_with('_') {
            self.names.push((name, range));
        }
    }
}

impl<'a> SourceOrderVisitor<'a> for Attributes<'a> {
    fn visit_stmt(&mut self, stmt: &'a ast::Stmt) {
        let ast::Stmt::ClassDef(def) = stmt else {
            source_order::walk_stmt(self, stmt);
            return;
        };
        self.classes.push(def);
        for decorator in &def.decorator_list {
            self.visit_decorator(decorator);
        }
        self.visit_identifier(&def.name);
        if let Some(arguments) = &def.arguments {
            self.visit_arguments(arguments);
        }
        let outer = self.class.replace(def);
        self.visit_body(&def.body);
        self.class = outer;
    }

    fn visit_expr(&mut self, expr: &'a ast::Expr) {
        match expr {
            ast::Expr::Name(name) => self.add_name(&name.id, name.range()),
            ast::Expr::Attribute(attr) if is_private(&attr.attr) => {
                self.reads.push((self.class, attr));
            }
            _ => {}
        }
        source_order::walk_expr(self, expr);
    }

    fn visit_identifier(&mut self, identifier: &'a ast::Identifier) {
        self.add_name(identifier, identifier.range());
    }
}

impl<'a, 'db> Lowering<'a, 'db> {
    /// The name of `attr` in a message of CPython.
    pub(super) fn attr_name<'n>(&self, attr: &'n ast::ExprAttribute) -> &'n str
    where
        'a: 'n,
    {
        (self.unit.get().private.get(&attr.attr.range())).map_or(attr.attr.as_str(), String::as_str)
    }

    /// Refuses the private attributes of `units` that are another attribute
    /// in CPython than `__x` is for the checker. What stays is an attribute
    /// that one class of a hierarchy gives, and that the code of the class
    /// alone reads.
    pub(super) fn check_private(&self, units: &[&'a Unit<'a, 'db>]) -> Result<(), Error> {
        let code: Vec<_> = (units.iter())
            .map(|unit| (*unit, Attributes::of(unit.suite)))
            .collect();
        let mut changed = HashSet::new();
        for (unit, attributes) in &code {
            for def in &attributes.classes {
                let names = own_names(def);
                changed.extend(names.iter().map(|(name, _)| mangled(&def.name, name)));
                unit.name_file(self.check_own(def, &names))?;
            }
            self.in_unit(unit, || {
                (attributes.reads.iter())
                    .try_for_each(|(class, attr)| self.check_read(*class, attr))
            })?;
        }
        for (unit, attributes) in &code {
            if let Some((_, range)) =
                (attributes.names.iter()).find(|(name, _)| changed.contains(*name))
            {
                let error = unsupported(range, "a name that a private attribute has in CPython");
                return Err(error.in_file(unit.path));
            }
        }
        Ok(())
    }

    /// Checks `names`, the private names of the attributes of `def`.
    fn check_own(&self, def: &ast::StmtClassDef, names: &[(&str, TextRange)]) -> Result<(), Error> {
        let Some((_, first)) = names.first() else {
            return Ok(());
        };
        let classes = self.classes.borrow();
        let class = (self.all_classes()).find(|class| {
            (classes.get(*class).statement).is_some_and(|own| std::ptr::eq(own, def))
        });
        // A `Protocol` and a `TypedDict` have no class of their own.
        let Some(class) = class else {
            return Err(unsupported(first, "a private name in this class"));
        };
        // The name of a field or of a member is in the `repr` and in the
        // call of the class.
        let shown = (def.body.iter())
            .filter(|stmt| match classes.get(class).kind {
                Kind::Plain => false,
                Kind::Enum => true,
                Kind::Dataclass(_) | Kind::Tuple | Kind::NamedTuple => stmt.is_ann_assign_stmt(),
            })
            .flat_map(targets)
            .find(|target| matches!(target, ast::Expr::Name(name) if is_private(&name.id)));
        if let Some(target) = shown {
            return Err(unsupported(target, "a private name of a field or a member"));
        }
        let mut inherited = HashSet::new();
        for base in classes.chain(class).skip(1) {
            if let Some(base) = classes.get(base).statement {
                inherited.extend(own_names(base).into_iter().map(|(name, _)| name));
            }
        }
        match names.iter().find(|(name, _)| inherited.contains(name)) {
            Some((_, range)) => Err(unsupported(
                range,
                "a private name that a base of the class has too",
            )),
            None => Ok(()),
        }
    }

    /// Checks `attr`, a private attribute in the code of `class`, or in the
    /// code outside the classes, where CPython keeps the name `__x`, which
    /// only a module has.
    fn check_read(
        &self,
        class: Option<&ast::StmtClassDef>,
        attr: &ast::ExprAttribute,
    ) -> Result<(), Error> {
        let shape = expr_shape(self.model(), &*attr.value);
        if class.is_none() && matches!(shape, Some(Shape::Module(_))) {
            return Ok(());
        }
        let reads_own = |def: &ast::StmtClassDef| {
            let object = match shape? {
                Shape::Class(class) | Shape::SubclassOf(class) => {
                    self.classes.borrow().ids.get(&class).copied()
                }
                shape => self.class_of_shape(&shape),
            }?;
            let classes = self.classes.borrow();
            let owns = classes.chain(object).any(|class| {
                (classes.get(class).statement).is_some_and(|own| std::ptr::eq(own, def))
            });
            (owns
                && own_names(def)
                    .iter()
                    .any(|(name, _)| *name == attr.attr.as_str()))
            .then_some(())
        };
        match class.and_then(reads_own) {
            Some(()) => Ok(()),
            None => Err(unsupported(attr, "a private attribute of another class")),
        }
    }
}

#[derive(Default)]
struct Names {
    in_class: bool,
    /// The names that the statements of the body of a class bind, which are
    /// attributes of the class.
    members: HashSet<TextRange>,
    error: Option<Error>,
}

impl Names {
    fn check(&mut self, name: &str, node: &impl Ranged) {
        if self.in_class
            && self.error.is_none()
            && is_private(name)
            && !self.members.contains(&node.range())
        {
            self.error = Some(unsupported(node, "a private name in a class"));
        }
    }

    fn add_members(&mut self, stmt: &ast::Stmt) {
        if let ast::Stmt::FunctionDef(def) = stmt {
            self.members.insert(def.name.range());
        }
        let names = (targets(stmt).iter()).filter(|target| target.is_name_expr());
        self.members.extend(names.map(Ranged::range));
    }
}

impl<'a> SourceOrderVisitor<'a> for Names {
    fn visit_stmt(&mut self, stmt: &'a ast::Stmt) {
        let ast::Stmt::ClassDef(def) = stmt else {
            source_order::walk_stmt(self, stmt);
            return;
        };
        // The decorators, the name and the bases belong to the code around
        // the class.
        for decorator in &def.decorator_list {
            self.visit_decorator(decorator);
        }
        self.visit_identifier(&def.name);
        if let Some(arguments) = &def.arguments {
            self.visit_arguments(arguments);
        }
        let outer = std::mem::replace(&mut self.in_class, true);
        if let Some(params) = &def.type_params {
            self.visit_type_params(params);
        }
        for stmt in &def.body {
            self.add_members(stmt);
        }
        self.visit_body(&def.body);
        self.in_class = outer;
    }

    fn visit_expr(&mut self, expr: &'a ast::Expr) {
        match expr {
            ast::Expr::Name(name) => self.check(&name.id, name),
            ast::Expr::Attribute(attr) => self.visit_expr(&attr.value),
            _ => source_order::walk_expr(self, expr),
        }
    }

    fn visit_identifier(&mut self, identifier: &'a ast::Identifier) {
        self.check(identifier, identifier);
    }
}
