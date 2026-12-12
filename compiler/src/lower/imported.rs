//! The names that an import binds, read as values.

use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextSize};
use ty_python_semantic::types::lowering::{Shape, expr_shape};

use super::{Imported, Lowering, params_of, unsupported};
use crate::Error;
use crate::ir::{Binding, Check, Expr, Place, Stmt};

/// A read of a name of a module of the library, with the binding that
/// tells whether the import ran.
#[derive(Clone, Copy)]
pub(super) struct LibraryRead<'e> {
    binding: Binding,
    read: ast::ExprRef<'e>,
}

impl Lowering<'_, '_> {
    /// What `name` stands for where the lowering is, when an import of the
    /// function or of the module binds it, with the binding that tells
    /// whether the import ran.
    pub(super) fn import_of(&self, name: &str) -> Option<(Binding, Imported)> {
        if let Some(local) = self.local_import(name) {
            return Some(local);
        }
        if self.binds_locally(name) {
            return None;
        }
        let names = self.namespace().borrow();
        let (import, imported) = names.imports.get(name)?;
        Some((Binding::Import(*import), imported.clone()))
    }

    /// [`Self::import_of`] for an import of the function that the lowering
    /// is in, or of a function around it.
    pub(super) fn local_import(&self, name: &str) -> Option<(Binding, Imported)> {
        if self.comprehension_var(name).is_some() {
            return None;
        }
        let scope = self.scope.borrow();
        let scope = scope.as_ref()?;
        if let Some((index, capture)) = scope.capture(name) {
            return Some((Binding::Capture(index), capture.import.clone()?));
        }
        let imported = scope.imports.get(name)?;
        let (var, _) = scope.vars.find(name).expect("the variable of an import");
        Some((Binding::Local(var), imported.clone()))
    }

    /// The site where the read `name` of `binding`, a name that
    /// [`Self::local_import`] gives, raises, and `None` when the import
    /// always ran before.
    pub(super) fn local_import_check(
        &self,
        name: &ast::ExprName,
        binding: Binding,
    ) -> Result<Option<Check>, Error> {
        match binding {
            Binding::Local(var) => self.local_check(name, var),
            Binding::Capture(index) => {
                let capture = (self.scope.borrow().as_ref())
                    .map(|scope| scope.capture_at(index).clone())
                    .expect("the scope of the function");
                self.capture_check(name, &capture)
            }
            _ => unreachable!("an import of a function"),
        }
    }

    /// The name of the import in `expr` and the name in `module` that
    /// `expr` reads, as `math.pi` reads `pi` through the module and `pi`
    /// reads it after `from math import pi`. `None` when `expr` reads no
    /// name of `module`.
    pub(super) fn member_of<'e>(
        &self,
        module: &str,
        expr: &'e ast::Expr,
    ) -> Option<(&'e ast::ExprName, String)> {
        let (imported, from, member) = self.imported_member(expr)?;
        (from == module).then_some((imported, member))
    }

    /// The name of the import in `expr`, the module of the import, and the
    /// name in the module that `expr` reads. `None` when `expr` reads no
    /// name of a module.
    pub(super) fn imported_member<'e>(
        &self,
        expr: &'e ast::Expr,
    ) -> Option<(&'e ast::ExprName, String, String)> {
        let (imported, attr) = match expr {
            ast::Expr::Name(imported) => (imported, None),
            ast::Expr::Attribute(ast::ExprAttribute { value, attr, .. }) => match &**value {
                ast::Expr::Name(imported) => (imported, Some(attr.as_str())),
                _ => return None,
            },
            _ => return None,
        };
        let (module, member) = self.import_member(imported.id.as_str(), attr)?;
        Some((imported, module, member))
    }

    /// The read that a value of `expr` runs after, the module of the
    /// library, and the name in the module that `expr` reads, as
    /// [`Self::imported_member`] gives them, or through a module of the
    /// program that imports the name, as `m.sqrt` after `from math import
    /// sqrt` in `m`. `None` when `expr` reads no name of a module of the
    /// library.
    pub(super) fn library_member<'e>(
        &self,
        expr: &'e ast::Expr,
    ) -> Option<(LibraryRead<'e>, String, String)> {
        if let ast::Expr::Attribute(attr) = expr
            && let Some(module) = self.module_of(&attr.value)
        {
            let names = self.module_unit(module).names.borrow();
            let (import, Imported::Library { module, member }) =
                names.imports.get(attr.attr.as_str())?
            else {
                return None;
            };
            let read = LibraryRead {
                binding: Binding::Import(*import),
                read: attr.into(),
            };
            return Some((read, module.clone(), member.clone()?));
        }
        let (imported, module, member) = self.imported_member(expr)?;
        let (binding, _) = (self.import_of(&imported.id)).expect("a declared import");
        let read = LibraryRead {
            binding,
            read: imported.into(),
        };
        Some((read, module, member))
    }

    /// The value of `expr` when it reads a global of `math`, `typing`, `re`
    /// or `sys`, as [`Self::library_member`] finds it, and `None` otherwise.
    pub(super) fn library_global(&self, expr: &ast::Expr) -> Option<Result<Expr, Error>> {
        let (read, module, member) = self.library_member(expr)?;
        Some(match module.as_str() {
            "math" => self.math_constant(expr, read, &member),
            "re" => self.re_global(expr, read, &member),
            "sys" => self.sys_global(expr, read, &member),
            "typing" => Err(unsupported(expr, "this name of typing")),
            _ => return None,
        })
    }

    /// The value of the global `member` of the module `re` of the prelude,
    /// of one of its classes or of one of its functions, which `expr` reads
    /// after `read`.
    pub(super) fn re_global(
        &self,
        expr: &ast::Expr,
        read: LibraryRead,
        member: &str,
    ) -> Result<Expr, Error> {
        // A class of `re` other than `RegexFlag` is a class of C in CPython,
        // and `type(x)` gives its object by the name that `type_name` of the
        // class says. `error` is `PatternError`.
        if let Some(Shape::Class(class)) = expr_shape(self.model(), expr) {
            let id = self.classes.borrow().ids.get(&class).copied();
            let value = match id {
                Some(id) => self.enum_value(id, self.site(expr.range())),
                None => self.builtin_object(&format!("re.{}", class.name)),
            };
            return self.after_member(read, value);
        }
        let unit = self.prelude_unit("re").expect("the re of the prelude");
        if unit.defs.contains_key(member) {
            let func = (self.prelude_func(unit.file, member)?).expect("a def of re");
            // The type of a function value has no `*args` and no `**kwargs`.
            if self.funcs.borrow().get(func).gathers() {
                let what = "a function with *args or **kwargs as a value";
                return Err(unsupported(expr, what));
            }
            return self.after_member(read, self.value_of(func));
        }
        self.module_global(expr, read, "re", member)
    }

    /// The value of `sys.argv`, the global `argv` of the module `sys` of the
    /// prelude, which `expr` reads after `read`. Every other name of `sys`
    /// is not a value that the compiler has.
    fn sys_global(&self, expr: &ast::Expr, read: LibraryRead, member: &str) -> Result<Expr, Error> {
        if member != "argv" {
            return Err(unsupported(expr, "this name of sys"));
        }
        self.module_global(expr, read, "sys", member)
    }

    /// The value of the global `member` of the module `module` of the
    /// prelude, which `expr` reads after `read`.
    fn module_global(
        &self,
        expr: &ast::Expr,
        read: LibraryRead,
        module: &str,
        member: &str,
    ) -> Result<Expr, Error> {
        let unit = self
            .prelude_unit(module)
            .expect("the module in the prelude");
        let Some((var, rep)) = self.in_unit(unit, || self.prelude_global(member))? else {
            return Err(unsupported(expr, &format!("this name of {module}")));
        };
        let load = Expr::Load {
            place: Place::Global(var),
            rep,
            check: None,
        };
        self.after_member(read, load)
    }

    /// The value of `call` when it calls a method of `sys.stdout`,
    /// `sys.stderr` or `sys.stdin`, and `None` otherwise. The methods are
    /// functions of the module `sys` of the prelude.
    pub(super) fn sys_stream_call(&self, call: &ast::ExprCall) -> Option<Result<Expr, Error>> {
        let ast::Expr::Attribute(method) = &*call.func else {
            return None;
        };
        let (read, module, member) = self.library_member(&method.value)?;
        if module != "sys" || !["stdin", "stdout", "stderr"].contains(&member.as_str()) {
            return None;
        }
        let name = match (member.as_str(), method.attr.as_str()) {
            ("stdout", "write") => "write_stdout",
            ("stderr", "write") => "write_stderr",
            ("stdin", "read") => "read_stdin",
            _ => return Some(Err(unsupported(call, "this method of sys"))),
        };
        let unit = self.prelude_unit("sys").expect("the sys of the prelude");
        let value = self.bound_call(call, (unit, name), None);
        Some(value.and_then(|value| self.after_member(read, value)))
    }

    /// `value`, which runs after `read`, the read of a name of a module of
    /// the library that [`Self::library_member`] gives.
    pub(super) fn after_member(&self, read: LibraryRead, value: Expr) -> Result<Expr, Error> {
        self.after(read.binding, read.read, value)
    }

    /// The module of the library of the import that binds `name`, and the
    /// name in the module that `name` reads, or `name.attr` with `attr`.
    /// `None` when they read no name of a module.
    pub(super) fn import_member(&self, name: &str, attr: Option<&str>) -> Option<(String, String)> {
        let (_, Imported::Library { module, member }) = self.import_of(name)? else {
            return None;
        };
        match (member, attr) {
            (Some(member), None) => Some((module, member)),
            (None, Some(attr)) => Some((module, attr.to_owned())),
            _ => None,
        }
    }

    /// The name in `module` that `expr` reads, through a name that an
    /// import of the module binds before `start`.
    pub(super) fn member_before(
        &self,
        module: &str,
        expr: &ast::Expr,
        start: TextSize,
    ) -> Option<String> {
        let (imported, member) = self.member_of(module, expr)?;
        let name = imported.id.as_str();
        self.imported_before(name, start).then_some(member)
    }

    /// `value`, which reads a name of a module through `imported`. A read
    /// before the import raises `NameError`.
    pub(super) fn after_import(
        &self,
        imported: &ast::ExprName,
        value: Expr,
    ) -> Result<Expr, Error> {
        let (binding, _) = (self.import_of(&imported.id)).expect("a declared import");
        self.after(binding, imported, value)
    }

    /// The member of `typing` that `decorator` reads, if an import binds it
    /// before the decorator. A module of the prelude declares no imports, so
    /// its decorator is a name that a `from typing import` of the module
    /// binds.
    fn typing_decorator(&self, decorator: &ast::Decorator) -> Option<String> {
        if self.in_prelude() {
            let ast::Expr::Name(name) = &decorator.expression else {
                return None;
            };
            return (self.prelude_imports("typing", name.id.as_str())).then(|| name.id.to_string());
        }
        self.member_before("typing", &decorator.expression, decorator.start())
    }

    /// Returns `true` if a `from module import name` of the module of the
    /// prelude where the lowering is binds `name`, `false` otherwise.
    pub(super) fn prelude_imports(&self, module: &str, name: &str) -> bool {
        let imports = |stmt: &ast::Stmt| match stmt {
            ast::Stmt::ImportFrom(from) => {
                from.module.as_ref().is_some_and(|from| from == module)
                    && (from.names.iter())
                        .any(|alias| alias.name.as_str() == name && alias.asname.is_none())
            }
            _ => false,
        };
        self.unit.get().suite.iter().any(imports)
    }

    /// Returns `true` if `decorator` reads `final` or `override` of
    /// `typing`, `false` otherwise. Each of the two gives back what it
    /// decorates.
    pub(super) fn is_marker(&self, decorator: &ast::Decorator) -> bool {
        matches!(
            self.typing_decorator(decorator).as_deref(),
            Some("final" | "override")
        )
    }

    /// Returns `true` if `decorator` reads `overload` of `typing`, `false`
    /// otherwise.
    pub(super) fn is_overload_decorator(&self, decorator: &ast::Decorator) -> bool {
        self.typing_decorator(decorator).as_deref() == Some("overload")
    }

    /// Returns `true` if `overload` of `typing` decorates `def`, `false`
    /// otherwise.
    pub(super) fn is_overload(&self, def: &ast::StmtFunctionDef) -> bool {
        def.decorator_list
            .iter()
            .any(|decorator| self.is_overload_decorator(decorator))
    }

    /// The code of `def`, an overload, which `next` follows. CPython binds
    /// the name of `def` to a function that raises, and the `def` of the
    /// implementation binds the name again, so the compiler takes the
    /// implementation alone. The overload still evaluates its defaults.
    pub(super) fn overload(
        &self,
        def: &ast::StmtFunctionDef,
        next: Option<&ast::Stmt>,
    ) -> Result<Vec<Stmt>, Error> {
        if !matches!(next, Some(ast::Stmt::FunctionDef(next)) if next.name.as_str() == def.name.as_str())
        {
            return Err(unsupported(
                def,
                "an overload without a def of its name after it",
            ));
        }
        if let Some(decorator) = def
            .decorator_list
            .iter()
            .find(|decorator| !self.is_marker(decorator) && !self.is_overload_decorator(decorator))
        {
            return Err(unsupported(decorator, "this decorator of an overload"));
        }
        params_of(def)
            .filter_map(|param| param.default())
            .map(|default| Ok(Stmt::Expr(self.expr(default)?)))
            .collect()
    }
}
