//! The globals of the modules of the prelude, each filled by a function of its own
//! before the code that reads it.

use std::collections::HashSet;

use ruff_python_ast as ast;

use super::build::load_global;
use super::declare::is_enum_def;
use super::expr::is_literal;
use super::{Bindings, Lowering, Unit};
use crate::Error;
use crate::ir::{Expr, FuncId, Rep};

impl<'a, 'db> Lowering<'a, 'db> {
    /// The value of the global `name` that the module of the prelude where
    /// the lowering is assigns, or that it imports from another module of the
    /// prelude. A constant is its literal, and any other a read of a variable.
    pub(super) fn prelude_global(&self, name: &str) -> Result<Option<Expr>, Error> {
        let unit = self.context.unit.get();
        let (unit, name) = match prelude_import(unit.suite, name) {
            Some((module, name)) => match self.prelude_unit(module) {
                Some(unit) => (unit, name),
                None => return Ok(None),
            },
            None => (unit, name),
        };
        if let Some(value) = constant(unit.suite, name) {
            return self.in_unit(unit, || self.expr(value)).map(Some);
        }
        if !module_assigns(unit.suite).any(|assigned| assigned == name) {
            return Ok(None);
        }
        self.load_prelude_globals(unit)?;
        let var = unit.names.borrow().vars.get(name).copied();
        Ok(var.map(|var| load_global(var, self.vars.borrow().get(var).rep)))
    }

    /// Declares the globals of `unit`, a module of the prelude, that are no
    /// constants, and gives the function that assigns them its code, once.
    fn load_prelude_globals(&self, unit: &'a Unit<'a, 'db>) -> Result<(), Error> {
        let place = self.prelude_place(unit);
        if self
            .prelude_loads
            .borrow()
            .iter()
            .any(|(other, _)| *other == place)
        {
            return Ok(());
        }
        let func = self.reserve(Vec::new(), Rep::None);
        self.prelude_loads.borrow_mut().push((place, func));
        let load = || {
            let nones = self.declare_bound(&Bindings::of(unit.suite), |name| {
                constant(unit.suite, name).is_none()
            })?;
            self.declare_nones(nones)?;
            let mut body = Vec::new();
            for stmt in unit.suite.iter() {
                match stmt {
                    ast::Stmt::ClassDef(def) if is_enum_def(unit.model, def) => {
                        body.extend(self.class_body(def)?);
                    }
                    stmt if is_assignment(stmt) && constant_of(stmt).is_none() => {
                        body.extend(self.body(std::slice::from_ref(stmt))?);
                    }
                    _ => {}
                }
            }
            Ok(body)
        };
        let body = self.in_unit(unit, load);
        self.define(func, false, self.mark_prelude_error(body)?);
        Ok(())
    }

    /// The index of `unit`, a module of the prelude, in `prelude`.
    fn prelude_place(&self, unit: &Unit<'a, 'db>) -> usize {
        (self.prelude.iter())
            .position(|other| std::ptr::eq(other, unit))
            .expect("a module of the prelude")
    }

    /// The functions of [`Self::load_prelude_globals`], each after the
    /// loads of the modules that its module imports from. A function of a
    /// module reads the global of another module only through such an
    /// import, so a load that calls a function of its module runs after
    /// the globals of that function. The code of a builtin type, as the
    /// one of a display of a `set`, runs without an import, so its module
    /// has only constants.
    pub(super) fn ordered_prelude_loads(&self) -> Vec<FuncId> {
        let loads = self.prelude_loads.take();
        let mut ordered = Vec::with_capacity(loads.len());
        let mut seen = HashSet::new();
        for (place, _) in &loads {
            self.order_load(*place, &loads, &mut seen, &mut ordered);
        }
        ordered
    }

    /// Pushes to `ordered` the loads of the modules that the module at
    /// `place` imports from, and then its own load, once each.
    fn order_load(
        &self,
        place: usize,
        loads: &[(usize, FuncId)],
        seen: &mut HashSet<usize>,
        ordered: &mut Vec<FuncId>,
    ) {
        let Some((_, func)) = loads.iter().find(|(other, _)| *other == place) else {
            return;
        };
        if !seen.insert(place) {
            return;
        }
        let unit = self.prelude.get(place).expect("a module of the prelude");
        for (module, _) in imports_from_prelude(unit.suite) {
            if let Some(unit) = self.prelude_unit(module) {
                self.order_load(self.prelude_place(unit), loads, seen, ordered);
            }
        }
        ordered.push(*func);
    }
}

/// The imports of `suite` from a module of the prelude, with the name of
/// the module in the prelude.
fn imports_from_prelude(suite: &[ast::Stmt]) -> impl Iterator<Item = (&str, &ast::StmtImportFrom)> {
    suite.iter().filter_map(|stmt| {
        let ast::Stmt::ImportFrom(import) = stmt else {
            return None;
        };
        let module = import.module.as_ref()?.as_str();
        let module = module.strip_prefix(::prelude::PACKAGE)?.strip_prefix('.')?;
        Some((module, import))
    })
}

/// Returns `true` if `stmt` assigns a global of a module of the prelude,
/// `false` otherwise.
fn is_assignment(stmt: &ast::Stmt) -> bool {
    matches!(
        stmt,
        ast::Stmt::Assign(_) | ast::Stmt::AnnAssign(ast::StmtAnnAssign { value: Some(_), .. })
    )
}

/// The value of the constant `name` of `suite`, a module of the prelude,
/// where no function assigns a global.
fn constant<'s>(suite: &'s [ast::Stmt], name: &str) -> Option<&'s ast::Expr> {
    (suite.iter().filter_map(constant_of))
        .find(|(target, _)| target.id.as_str() == name)
        .map(|(_, value)| value)
}

/// The constant that `stmt` gives a value, and the value: a number, a `bool`
/// or a `str` in the text.
fn constant_of(stmt: &ast::Stmt) -> Option<(&ast::ExprName, &ast::Expr)> {
    let ast::Stmt::Assign(assign) = stmt else {
        return None;
    };
    let [ast::Expr::Name(target)] = assign.targets.as_slice() else {
        return None;
    };
    let is_constant = is_literal(&assign.value) || assign.value.is_string_literal_expr();
    is_constant.then_some((target, &*assign.value))
}

/// The names that the assignments of a module of the prelude bind.
fn module_assigns(suite: &[ast::Stmt]) -> impl Iterator<Item = &str> {
    (suite.iter().filter(|stmt| is_assignment(stmt))).flat_map(|stmt| {
        let targets = match stmt {
            ast::Stmt::Assign(a) => a.targets.as_slice(),
            ast::Stmt::AnnAssign(a) => std::slice::from_ref(&*a.target),
            _ => &[],
        };
        (targets.iter()).filter_map(|target| Some(target.as_name_expr()?.id.as_str()))
    })
}

/// The module of the prelude that an import of `suite` takes `name` from,
/// with the name in that module.
fn prelude_import<'s>(suite: &'s [ast::Stmt], name: &str) -> Option<(&'s str, &'s str)> {
    imports_from_prelude(suite).find_map(|(module, import)| {
        let alias = (import.names.iter())
            .find(|alias| alias.asname.as_ref().unwrap_or(&alias.name).as_str() == name)?;
        Some((module, alias.name.as_str()))
    })
}
