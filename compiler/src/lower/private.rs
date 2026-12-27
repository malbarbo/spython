//! The private names, as `__x`. In the code of a class `C`, CPython reads
//! `__x` as `_C__x`, and the checker reads it as `__x`.

use std::collections::{HashMap, HashSet};

use library::RESERVED_PREFIX;
use ruff_python_ast as ast;
use ruff_python_ast::visitor::source_order::{self, SourceOrderVisitor};
use ruff_text_size::{Ranged, TextRange};

use super::shapes::{Shape, expr_shape};

use super::class::Kind;
use super::{Lowering, unsupported};
use crate::Error;
use crate::ir::ClassId;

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
/// name before the first one. It never reads a name of the join of a file
/// of the library, which only the types have.
fn is_private(name: &str) -> bool {
    let bound = name.split('.').next().unwrap_or(name);
    bound.starts_with("__") && !bound.ends_with("__") && !bound.starts_with(RESERVED_PREFIX)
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

/// The private names of the attributes of each class that has one.
type OwnNames<'a> = HashMap<ClassId, Vec<(&'a str, TextRange)>>;

/// The targets of `stmt`, an assignment, and none for another statement.
fn targets(stmt: &ast::Stmt) -> &[ast::Expr] {
    match stmt {
        ast::Stmt::Assign(node) => &node.targets,
        ast::Stmt::AnnAssign(node) => std::slice::from_ref(&*node.target),
        _ => &[],
    }
}

/// Visits the decorators, the name and the bases of `def`, which belong to
/// the code around the class.
fn visit_head<'a>(visitor: &mut impl SourceOrderVisitor<'a>, def: &'a ast::StmtClassDef) {
    for decorator in &def.decorator_list {
        visitor.visit_decorator(decorator);
    }
    visitor.visit_identifier(&def.name);
    if let Some(arguments) = &def.arguments {
        visitor.visit_arguments(arguments);
    }
}

/// Visits the type parameters and the body of `def`.
fn visit_inside<'a>(visitor: &mut impl SourceOrderVisitor<'a>, def: &'a ast::StmtClassDef) {
    if let Some(params) = &def.type_params {
        visitor.visit_type_params(params);
    }
    visitor.visit_body(&def.body);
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
        visit_head(self, def);
        let outer = self.class.replace(def);
        visit_inside(self, def);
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
        (self.context.unit.get().private.get(&attr.attr.range()))
            .map_or(attr.attr.as_str(), String::as_str)
    }

    /// Refuses the private attributes of the program that are another attribute
    /// in CPython than `__x` is for the checker. What stays is an attribute
    /// that one class of a hierarchy gives, and that the code of the class
    /// alone reads.
    pub(super) fn check_private(&self) -> Result<(), Error> {
        let code: Vec<_> = (self.units.iter())
            .map(|unit| (unit, Attributes::of(unit.suite)))
            .collect();
        let mut changed = HashSet::new();
        let mut owned = OwnNames::new();
        let mut classes = Vec::new();
        for (unit, attributes) in &code {
            for def in &attributes.classes {
                let names = own_names(def);
                let Some((_, first)) = names.first() else {
                    continue;
                };
                changed.extend(names.iter().map(|(name, _)| mangled(&def.name, name)));
                // A `Protocol` and a `TypedDict` have no class of their own.
                let class = (self.class_of(def)).map_err(|_| {
                    unsupported(first, "a private name in this class").in_file(unit.path)
                })?;
                owned.insert(class, names);
                classes.push((*unit, *def, class));
            }
        }
        for (unit, def, class) in classes {
            unit.name_file(self.check_own(def, class, &owned))?;
        }
        for (unit, attributes) in &code {
            self.in_unit(unit, || {
                (attributes.reads.iter())
                    .try_for_each(|(class, attr)| self.check_private_read(*class, attr, &owned))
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

    /// Checks the private names of the attributes of `class`, the class of
    /// `def`, where `owned` has the names of every class.
    fn check_own(
        &self,
        def: &ast::StmtClassDef,
        class: ClassId,
        owned: &OwnNames,
    ) -> Result<(), Error> {
        let classes = self.classes.borrow();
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
        let inherited: HashSet<_> = (classes.chain(class).skip(1))
            .filter_map(|base| owned.get(&base))
            .flatten()
            .map(|(name, _)| name)
            .collect();
        let mut names = owned.get(&class).into_iter().flatten();
        match names.find(|(name, _)| inherited.contains(name)) {
            Some((_, range)) => Err(unsupported(
                range,
                "a private name that a base of the class has too",
            )),
            None => Ok(()),
        }
    }

    /// Checks `attr`, a private attribute in the code of `class`, or in the
    /// code outside the classes, where CPython keeps the name `__x`, which
    /// only a module has. `owned` has the private names of every class.
    fn check_private_read(
        &self,
        class: Option<&ast::StmtClassDef>,
        attr: &ast::ExprAttribute,
        owned: &OwnNames,
    ) -> Result<(), Error> {
        let shape = expr_shape(self.model(), &*attr.value);
        if class.is_none() && matches!(shape, Some(Shape::Module(_))) {
            return Ok(());
        }
        let object = shape.and_then(|shape| match shape {
            Shape::Class(class) | Shape::SubclassOf(class) => {
                self.classes.borrow().ids.get(&class).copied()
            }
            shape => self.class_of_shape(&shape),
        });
        let class = class.and_then(|def| self.class_of(def).ok());
        let reads_own = object.zip(class).is_some_and(|(object, class)| {
            self.descends(object, class)
                && (owned.get(&class).into_iter().flatten())
                    .any(|(name, _)| *name == attr.attr.as_str())
        });
        match reads_own {
            true => Ok(()),
            false => Err(unsupported(attr, "a private attribute of another class")),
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
        visit_head(self, def);
        let outer = std::mem::replace(&mut self.in_class, true);
        for stmt in &def.body {
            self.add_members(stmt);
        }
        visit_inside(self, def);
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

#[cfg(test)]
mod tests {
    use super::*;
    use indoc::indoc;

    fn check(source: &str) -> Result<(), Error> {
        let module = ruff_python_parser::parse_module(source).expect("a module");
        check_names(module.suite())
    }

    #[test]
    fn a_name_of_the_join_in_a_class_is_not_private() {
        let source = indoc! {"
            class C[__spython_T]:
                a: __spython_T

                def f(self, x: __spython_re.Match[str]) -> __spython_T: ...
        "};
        assert!(check(source).is_ok());
        assert!(check(&source.replace("__spython_re", "__re")).is_err());
        assert!(check(&source.replace("__spython_T", "__T")).is_err());
    }
}
