//! The code of the body of a class, which runs where the class is.

use std::collections::{BTreeSet, HashMap};

use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange, TextSize};

use super::{Attribute, Kind, MethodKind};
use crate::Error;
use crate::cpython::dataclasses::{CLASS_NAMESPACE, mutable_default, mutable_default_frames};
use crate::cpython::{Class, traceback};
use crate::ir::{Binding, ClassId, Expr, Func, Place, Rep, Stmt, VarId};
use crate::lower::build::{generated_call, load_global};
use crate::lower::class_flow::{Flow, Held as HeldNames, changed_names};
use crate::lower::scope::{ClassBody, ClassName, ClassValue, Comprehension, Locals, Scope};
use crate::lower::shapes::{Shape, expr_shape};
use crate::lower::{HashSet, Lowering, Unit, unsupported};

impl<'a> Lowering<'a, '_> {
    /// Runs `f` in the file of `class`, a class of the program.
    pub(super) fn in_class<T>(
        &self,
        class: ClassId,
        f: impl FnOnce() -> Result<T, Error>,
    ) -> Result<T, Error> {
        let unit = self.classes.borrow().get(class).unit();
        self.in_unit(unit, f)
    }

    /// The code that the `class` statement of `def` runs before it binds
    /// the name. The body of a dataclass evaluates the defaults, in a frame
    /// with the name of the class. The decorator then raises `ValueError`
    /// for the first default that is an object of a dataclass.
    pub(in crate::lower) fn class_body(
        &self,
        def: &'a ast::StmtClassDef,
    ) -> Result<Vec<Stmt>, Error> {
        let class = self.class_of(def)?;
        let (kind, fields, defaults, attributes) = {
            let classes = self.classes.borrow();
            let declared = classes.get(class);
            (
                declared.kind,
                declared.fields.clone(),
                declared.defaults.clone(),
                declared.attributes.clone(),
            )
        };
        let mut namespace: Vec<ClassName> = CLASS_NAMESPACE.map(ClassName::unread).into();
        if kind == Kind::Enum {
            namespace.push(ClassName::unread("_generate_next_value_"));
        }
        if def.body.iter().any(ast::Stmt::is_ann_assign_stmt) {
            namespace.push(ClassName::unread("__annotations__"));
        }
        if def.body.first().is_some_and(
            |stmt| matches!(stmt, ast::Stmt::Expr(e) if e.value.is_string_literal_expr()),
        ) {
            namespace.push(ClassName::unread("__doc__"));
        }
        *self.context.scope.borrow_mut() = Some(Scope {
            params: 0,
            doctest: None,
            name: def.name.to_string(),
            ret: Rep::None,
            locals: HashSet::new(),
            order: Vec::new(),
            unbound: HashSet::new(),
            resuming: Vec::new(),
            assigns_self: false,
            handlers: 0,
            expression: false,
            vars: Locals::default(),
            namespace,
            imports: HashMap::new(),
            class: Some(ClassBody {
                id: class,
                start: def.start(),
                names: HashMap::new(),
            }),
            inner: Default::default(),
            captures: Vec::new(),
            comprehension: Comprehension::default(),
            cls: None,
            frame: None,
            not_implemented: false,
            items: None,
            yields: None,
        });
        let body = self.class_statements(def, class, &fields, &defaults, &attributes);
        let scope = self.context.scope.take().expect("the scope of the class");
        let (body, mutable) = body?;
        let mut stmts = Vec::new();
        // The name of a base in the file of `def` always has a value.
        if let [base] = *self.bases(def)
            && let Some(origin) = self.origin(base)
            && (origin.import.is_some() || base.is_attribute_expr())
        {
            let id = (self.class_named(base))
                .ok_or_else(|| unsupported(base, "a base with two `class` statements"))?;
            stmts.extend(self.name_check(Binding::Class(id), base)?);
        }
        stmts = self.base_reads(def, stmts)?;
        if !body.is_empty() {
            let func = self.reserve(Vec::new(), Rep::None);
            // The variables of the body are the hidden ones that hold a
            // value, as for a split of a union by type.
            let code = Func::new(true, 0, scope.vars.vars.list, Rep::None, body);
            self.lowered.borrow_mut().insert(func.index(), code);
            let range = self.statement_range(def);
            let site = match &def.type_params {
                Some(_) => {
                    let name = format!("<generic parameters of {}>", def.name);
                    let Unit { path, lines, .. } = self.context.unit.get();
                    let number = traceback::line(lines, range);
                    let inner = traceback::frame(path, &name, number, lines, range);
                    self.site_with(range, &inner)
                }
                None => self.site(range),
            };
            stmts.push(Stmt::Expr(generated_call(
                func,
                Vec::new(),
                Rep::None,
                site,
            )));
        }
        stmts.extend(mutable);
        if kind == Kind::Enum {
            stmts.extend(self.enum_inits(def, class, self.statement_range(def))?);
        }
        stmts.extend(self.unique_raise(def, class));
        Ok(stmts)
    }

    /// `reads`, the checks of the names of the bases of `def`, and then the
    /// ones of their type arguments.
    pub(in crate::lower) fn base_reads(
        &self,
        def: &ast::StmtClassDef,
        mut reads: Vec<Stmt>,
    ) -> Result<Vec<Stmt>, Error> {
        for base in def.bases().iter().filter_map(ast::Expr::as_subscript_expr) {
            reads.extend(self.type_reads(&base.slice)?);
        }
        // CPython runs the bases and the body of a class with type parameters
        // in a function of their own.
        if let Some(params) = def.type_params.as_deref()
            && !reads.is_empty()
        {
            return Err(unsupported(
                params,
                "a class with type parameters and a base that may have no value",
            ));
        }
        Ok(reads)
    }

    /// The range of `def` that CPython shows for the statement, from the
    /// keyword on, without the decorator.
    fn statement_range(&self, def: &ast::StmtClassDef) -> TextRange {
        let start = self.source()[..usize::from(def.name.start())]
            .rfind("class")
            .expect("the keyword of a class");
        TextRange::new(
            TextSize::try_from(start).expect("a file shorter than 4 GiB"),
            def.end(),
        )
    }

    /// The code of the body of `def`, the class `class` with `fields`,
    /// `defaults` and `attributes`, in the scope of the body. The body
    /// evaluates the default of each field and the value of each attribute,
    /// and the `def` of each method evaluates the defaults of its
    /// parameters. The second value is the raise of the decorator of a
    /// dataclass for the first default that is an object of a mutable
    /// dataclass.
    fn class_statements(
        &self,
        def: &'a ast::StmtClassDef,
        class: ClassId,
        fields: &[(String, Rep)],
        defaults: &[Option<VarId>],
        attributes: &[Attribute],
    ) -> Result<(Vec<Stmt>, Option<Stmt>), Error> {
        let mut body = Vec::new();
        let mut mutable = None;
        for (i, stmt) in def.body.iter().enumerate() {
            if let ast::Stmt::AnnAssign(node) = stmt
                && self.is_dataclass(class)
            {
                body.extend(self.marker_checks(node)?);
            }
            match stmt {
                ast::Stmt::FunctionDef(method) if self.is_overload(method) => {
                    body.extend(self.overload(method, def.body.get(i + 1))?);
                }
                ast::Stmt::Assign(node)
                    if let [ast::Expr::Name(name)] = &*node.targets
                        && let Some(attribute) = attributes
                            .iter()
                            .find(|attribute| name.id == attribute.name) =>
                {
                    body.push(self.class_default(
                        class,
                        &node.value,
                        &attribute.name,
                        attribute.rep,
                        attribute.var,
                        None,
                    )?);
                }
                // A member of an `Enum` joins the namespace.
                ast::Stmt::Assign(member) if let [ast::Expr::Name(name)] = &*member.targets => {
                    self.add_class_name(ClassName::unread(&name.id));
                }
                ast::Stmt::AnnAssign(node)
                    if let Some(value) = node.value.as_deref()
                        && let Some(attribute) = attributes.iter().find(|attribute| {
                            node.target
                                .as_name_expr()
                                .is_some_and(|name| name.id == attribute.name)
                        }) =>
                {
                    body.push(self.class_default(
                        class,
                        value,
                        &attribute.name,
                        attribute.rep,
                        attribute.var,
                        None,
                    )?);
                }
                // A `ClassVar` without a value gives the class neither a
                // field nor a value, and neither does `KW_ONLY`.
                ast::Stmt::AnnAssign(node)
                    if node.value.is_none()
                        && (self.is_class_var(node) || self.is_kw_only(node))
                        && !(fields.iter()).any(|(name, _)| {
                            node.target
                                .as_name_expr()
                                .is_some_and(|target| target.id == name.as_str())
                        }) => {}
                ast::Stmt::AnnAssign(node)
                    if self.is_dataclass(class) && self.is_init_var(node) =>
                {
                    let target = node.target.as_name_expr().expect("a name").id.as_str();
                    let init_var = (self.classes.borrow().get(class).init_vars.iter())
                        .find(|(name, _, _)| name == target)
                        .cloned();
                    let (name, rep, var) = init_var.expect("an InitVar of the class");
                    if let (Some(value), Some(var)) = (node.value.as_deref(), var) {
                        // The decorator takes any default of an `InitVar`.
                        body.push(self.class_default(class, value, &name, rep, var, None)?);
                    }
                }
                ast::Stmt::AnnAssign(node) => {
                    let target = node.target.as_name_expr().expect("a name").id.as_str();
                    let i = fields
                        .iter()
                        .position(|(name, _)| name == target)
                        .expect("a field of the class");
                    let (name, rep) = fields.get(i).expect("a field of the class");
                    let var = defaults.get(i).expect("a field of the class");
                    let value = if self.is_dataclass(class) {
                        self.field_spec(node)?.0
                    } else {
                        node.value.as_deref()
                    };
                    if let (Some(value), Some(var)) = (value, var) {
                        body.push(self.class_default(
                            class,
                            value,
                            name,
                            *rep,
                            *var,
                            Some(&mut mutable),
                        )?);
                    }
                }
                ast::Stmt::FunctionDef(method) => {
                    let declared = self
                        .method(class, method.name.as_str())
                        .expect("a method of the class");
                    body.extend(self.default_values(method, declared.func())?);
                    let plain = self.classes.borrow().get(class).kind == Kind::Plain;
                    let value = match declared.kind {
                        MethodKind::Static if plain => ClassValue::Static(class),
                        _ => ClassValue::Unread,
                    };
                    self.add_class_name(ClassName {
                        name: method.name.to_string(),
                        value,
                    });
                }
                stmt => body.extend(self.body_statement(class, stmt)?),
            }
        }
        Ok((body, mutable))
    }

    /// The code of `stmt`, a statement of the body of `class` that
    /// [`runs_in_body`] accepts. The names that it gives a value join the
    /// namespace, and the ones that it deletes leave it. A name that has a
    /// value on some paths alone is not read.
    fn body_statement(&self, class: ClassId, stmt: &'a ast::Stmt) -> Result<Vec<Stmt>, Error> {
        let changed: BTreeSet<&str> = (changed_names(stmt).into_iter())
            .map(|name| name.id.as_str())
            .collect();
        let names = |held: HeldNames| -> Vec<ClassName> {
            (changed.iter())
                .map(|&name| ClassName {
                    name: name.to_owned(),
                    value: match (held.get(name), self.body_attribute(class, name)) {
                        (None, _) => ClassValue::Missing,
                        (Some(true), Some((var, rep))) => ClassValue::Attribute(var, rep),
                        _ => ClassValue::Unread,
                    },
                })
                .collect()
        };
        let before: HeldNames = (changed.iter())
            .filter_map(|name| {
                let value = self.body_value(name)?;
                Some((*name, matches!(value, ClassValue::Attribute(..))))
            })
            .collect();
        let mut flow = Flow::default();
        let after = flow.body(std::slice::from_ref(stmt), before);
        let at = (flow.at.into_iter())
            .map(|(start, held)| (start, names(held)))
            .collect();
        if let Some(body) = self
            .context
            .scope
            .borrow_mut()
            .as_mut()
            .and_then(|s| s.class.as_mut())
        {
            body.names = at;
        }
        let lowered = self.body(std::slice::from_ref(stmt))?;
        for name in after.map_or(Vec::new(), names) {
            self.add_class_name(name);
        }
        Ok(lowered)
    }

    /// What `lower` gives for `stmt`, with the names that the namespace of
    /// the class has there when `stmt` is in the body of a class.
    pub(in crate::lower) fn with_names_at<T>(
        &self,
        stmt: &ast::Stmt,
        lower: impl FnOnce() -> T,
    ) -> T {
        let outer = (self.context.scope.borrow_mut().as_mut()).and_then(|scope| {
            let names = scope.class.as_ref()?.names.get(&stmt.start())?;
            let outer = scope.namespace.len();
            scope.namespace.extend(names.iter().cloned());
            Some(outer)
        });
        let lowered = lower();
        if let Some(outer) = outer
            && let Some(scope) = self.context.scope.borrow_mut().as_mut()
        {
            scope.namespace.truncate(outer);
        }
        lowered
    }

    /// The global and the rep of the attribute `name` that the body of
    /// `class` assigns.
    pub(in crate::lower) fn body_attribute(
        &self,
        class: ClassId,
        name: &str,
    ) -> Option<(VarId, Rep)> {
        let classes = self.classes.borrow();
        let mut attributes = classes.get(class).attributes.iter();
        let attribute = attributes.find(|attribute| attribute.name == name)?;
        Some((attribute.var, attribute.rep))
    }

    /// The assignment of `value`, the default of the field `name` of `class`
    /// or the value of its attribute `name`, to `var`, which holds values
    /// of `rep`. For a field, `mutable` gets the raise of the decorator of
    /// a dataclass when the default is the first that is an object without
    /// a hash. An attribute has `None`, since the decorator skips it.
    fn class_default(
        &self,
        class: ClassId,
        value: &ast::Expr,
        name: &str,
        rep: Rep,
        var: VarId,
        mutable: Option<&mut Option<Stmt>>,
    ) -> Result<Stmt, Error> {
        let def = self.classes.borrow().get(class).def();
        let lowered = self.expr(value)?;
        // A `NamedTuple` takes any default.
        let Some(mutable) = mutable.filter(|_| self.dataclass(def).is_some()) else {
            return self.assign_default(class, (value, lowered), name, rep, var);
        };
        let unhashable = match lowered.rep() {
            // CPython raises for the first default without a hash, and
            // the later defaults need no test.
            Rep::Object(class) if mutable.is_none() => {
                // CPython tests the class of the value, and only a call of
                // the class itself fixes that class.
                let exact = value
                    .as_call_expr()
                    .and_then(|call| self.class_named(&*call.func))
                    == Some(class);
                let classes = if exact {
                    vec![class]
                } else {
                    self.descendants(class)
                };
                match classes.iter().filter(|c| self.is_unhashable(**c)).count() {
                    0 => None,
                    1 if classes.len() == 1 => Some(class),
                    _ => {
                        return Err(unsupported(
                            value,
                            "a default that may be an object without a hash",
                        ));
                    }
                }
            }
            Rep::ObjectOrNone(_) | Rep::Uniform
                if self.may_be_unhashable(expr_shape(self.model(), value)) =>
            {
                return Err(unsupported(
                    value,
                    "a default that may be an object without a hash",
                ));
            }
            _ => None,
        };
        if let Some(class) = unhashable {
            let decorator = &self
                .dataclass(def)
                .expect("the decorator of a dataclass")
                .expression;
            let frames = mutable_default_frames(decorator.is_call_expr());
            let site = self.site_with(decorator.range(), &frames);
            // CPython names a class of the program with its module.
            let class_name = match self.copy_file(class) {
                Some(_) => {
                    let load = load_global(var, rep);
                    self.type_name(load, value, site)?
                }
                None => Expr::Str(self.classes.borrow().get(class).full_name()),
            };
            let (before, after) = mutable_default(name);
            let text = Expr::Concat {
                left: Box::new(Expr::Concat {
                    left: Box::new(Expr::Str(before)),
                    right: Box::new(class_name),
                    site,
                }),
                right: Box::new(Expr::Str(after)),
                site,
            };
            *mutable = Some(self.raise_stmt(Class::ValueError, Some(text), site));
        }
        self.assign_default(class, (value, lowered), name, rep, var)
    }

    /// The assignment of `lowered`, the value of `value`, to `var`, which
    /// holds values of `rep` for the name `name` of the body of `class`.
    fn assign_default(
        &self,
        class: ClassId,
        (value, lowered): (&ast::Expr, Expr),
        name: &str,
        rep: Rep,
        var: VarId,
    ) -> Result<Stmt, Error> {
        if let ast::Expr::Name(read) = value
            && self.body_static(&read.id).is_some()
        {
            return Err(unsupported(value, "a staticmethod in an attribute"));
        }
        let lowered = self
            .coerce(lowered, rep)
            .ok_or_else(|| unsupported(value, "a default of this type"))?;
        let lowered = self.not_staticmethod(value, lowered)?;
        // In the body of a dataclass, the name may give the object of
        // `field(...)`, which the compiler does not have.
        let value = match self.classes.borrow().get(class).kind {
            Kind::Plain => ClassValue::Attribute(var, rep),
            _ => ClassValue::Unread,
        };
        self.add_class_name(ClassName {
            name: name.to_owned(),
            value,
        });
        Ok(Stmt::Assign {
            targets: vec![Place::Global(var)],
            value: lowered,
        })
    }

    /// Adds `name` to the namespace of the class whose body the lowering is
    /// in.
    fn add_class_name(&self, name: ClassName) {
        let mut scope = self.context.scope.borrow_mut();
        let scope = scope.as_mut().expect("the scope of the class body");
        scope.namespace.push(name);
    }

    /// Returns `true` if a value of `shape` may be a list or another object
    /// without a hash, `false` otherwise.
    fn may_be_unhashable(&self, shape: Option<Shape>) -> bool {
        let list = match &shape {
            Some(Shape::List(_)) => true,
            Some(Shape::Union(shapes)) => {
                shapes.iter().any(|shape| matches!(shape, Shape::List(_)))
            }
            _ => false,
        };
        list || self
            .classes_in(shape)
            .into_iter()
            .any(|class| self.is_unhashable(class))
    }
}
