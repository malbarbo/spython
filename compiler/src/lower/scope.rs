//! The names and the variables of a module, of a function, of the body of a class
//! and of a comprehension.

use std::collections::{HashMap, HashSet};

use ruff_db::files::File;
use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange, TextSize};

use super::build::param;
use super::capture::{self, Captures};
use super::declare::Imported;
use super::doctest::DoctestScope;
use super::flow::{self, Bindings};
use super::params::{ParamKind, Sig, func_params, params_of};
use super::prelude_frame::PreludeFrame;
use super::resolve::TypeForm;
use super::shapes::{Shape, class_info, function_info};
use super::{Lowering, Unit, Yields, unsupported};
use crate::Error;
use crate::ir::{
    Binding, CellStart, ClassId, FuncId, ImportId, ModuleId, Place, Rep, Stmt, Var, VarId,
};

/// The names that the code of a module of the program binds.
#[derive(Default)]
pub(super) struct Namespace {
    pub(super) vars: HashMap<String, VarId>,
    /// The function that each name binds, the last one for a name with
    /// more than one `def`.
    pub(super) funcs: HashMap<String, FuncId>,
    /// The functions of each name with more than one `def`, in the order
    /// of the code, with the global that holds the place of the function
    /// that the name has now.
    pub(super) redefined: HashMap<String, (VarId, Vec<FuncId>)>,
    /// The classes of each name, in the order of the code.
    pub(super) classes: HashMap<String, Vec<ClassId>>,
    /// Each name that an import binds, with what it stands for.
    pub(super) imports: HashMap<String, (ImportId, Imported)>,
    /// The variables that an import gives the value of a variable of
    /// another module of the program. `imports` does not have them.
    pub(super) copied: HashSet<String>,
    /// The globals that a function declares with `global`, which a call may
    /// assign between a test of the value and a read.
    pub(super) assigned: HashSet<String>,
    /// The globals that the module may assign more than once.
    pub(super) rebound: HashSet<String>,
    /// The globals that a statement takes the value of, such as the name of
    /// an `except` when the handler ends and the name of a `del`.
    pub(super) unbound: HashSet<String>,
    /// The globals that hold a type, as `A | B`, a `NewType`, a protocol or
    /// the alias of a `type` statement, with what each one gives. The
    /// global of a `TypedDict` holds its class as a value. The global of
    /// another type is a `bool` that no code reads, which tells whether the
    /// module assigned it, and the program reads the type in an annotation
    /// and in a call alone.
    pub(super) type_forms: HashMap<String, TypeForm>,
    /// The types that [`Lowering::note_type`] found for the values of each
    /// variable, and `None` for one whose rep does not tell its values
    /// apart.
    pub(super) types: HashMap<String, Option<Vec<Shape>>>,
}

impl Namespace {
    /// The name of each variable, in the order of the ids.
    fn var_names(&self) -> Vec<(VarId, &str)> {
        let mut names: Vec<_> = self
            .vars
            .iter()
            .map(|(name, id)| (*id, name.as_str()))
            .collect();
        names.sort_by_key(|(id, _)| id.index());
        names
    }

    /// The binding that tells whether `name`, a name of the module, has a
    /// value.
    pub(super) fn binding(&self, name: &str) -> Option<Binding> {
        if let Some((import, _)) = self.imports.get(name) {
            return Some(Binding::Import(*import));
        }
        // A name with more than one `def` has a value once its global has
        // one.
        if let Some((current, _)) = self.redefined.get(name) {
            return Some(Binding::Global(*current));
        }
        if let Some(func) = self.funcs.get(name) {
            return Some(Binding::Func(*func));
        }
        // The first `class` of a name runs before the others, since a class
        // in an `if` or a `while` is unsupported, so the name has a value
        // once the first one has.
        if let Some(classes) = self.classes.get(name) {
            return classes.first().copied().map(Binding::Class);
        }
        self.vars.get(name).copied().map(Binding::Global)
    }

    /// The globals that the code of the module binds, with their names, in
    /// the order of the names.
    pub(super) fn globals(&self) -> Vec<(Binding, String)> {
        let vars = self.var_names().into_iter().map(|(_, name)| name);
        let mut globals: Vec<_> = vars
            .chain(self.funcs.keys().map(String::as_str))
            // The names that the checker adds for the doctests are not names
            // of the program.
            .filter(|name| !flow::is_added_name(name))
            .chain(self.imports.keys().map(String::as_str))
            .chain(self.classes.keys().map(String::as_str))
            .filter_map(|name| Some((self.binding(name)?, name.to_owned())))
            .collect();
        globals.sort_by(|(_, a), (_, b)| a.cmp(b));
        globals
    }

    /// The import that binds `name` to a module of the program, with the
    /// module.
    pub(super) fn program_import(&self, name: &str) -> Option<(ImportId, ModuleId)> {
        match self.imports.get(name)? {
            (id, Imported::Module(module)) => Some((*id, *module)),
            _ => None,
        }
    }
}

/// The variables of the program, or of a function.
#[derive(Default)]
pub(super) struct Vars {
    pub(super) list: Vec<Var>,
}

impl Vars {
    pub(super) fn get(&self, id: VarId) -> &Var {
        self.list.get(id.index()).expect("a variable of the scope")
    }

    pub(super) fn get_mut(&mut self, id: VarId) -> &mut Var {
        self.list
            .get_mut(id.index())
            .expect("a variable of the scope")
    }

    /// A new variable that a name of the program reads.
    pub(super) fn add_named(&mut self, rep: Rep) -> VarId {
        let id = self.add_unnamed(rep);
        self.get_mut(id).hidden = false;
        id
    }

    /// A new variable that no name of the program reads.
    pub(super) fn add_unnamed(&mut self, rep: Rep) -> VarId {
        self.list.push(Var {
            rep,
            flagged: false,
            ordered: None,
            cell: None,
            hidden: true,
        });
        VarId::new(self.list.len() - 1)
    }
}

/// The variables of a function, with their names.
#[derive(Default)]
pub(super) struct Locals {
    pub(super) ids: HashMap<String, VarId>,
    pub(super) vars: Vars,
}

impl Locals {
    /// Puts the variable of `name`, which a function inside `node` captures,
    /// in a cell.
    pub(super) fn put_in_cell(&mut self, node: &impl Ranged, name: &str) -> Result<(), Error> {
        if let Some((id, rep)) = self.find(name) {
            if rep == Rep::None {
                return Err(unsupported(node, "a capture of a variable of None"));
            }
            self.get_mut(id).cell = Some(CellStart::Func);
        }
        Ok(())
    }

    /// The variable of `name`, and its rep.
    pub(super) fn find(&self, name: &str) -> Option<(VarId, Rep)> {
        let id = *self.ids.get(name)?;
        Some((id, self.vars.get(id).rep))
    }

    pub(super) fn get_mut(&mut self, id: VarId) -> &mut Var {
        self.vars.get_mut(id)
    }

    pub(super) fn add(&mut self, name: &str, rep: Rep) {
        let id = self.vars.add_named(rep);
        self.ids.insert(name.to_owned(), id);
    }

    /// A new variable that no name of the program reads.
    pub(super) fn add_unnamed(&mut self, rep: Rep) -> VarId {
        self.vars.add_unnamed(rep)
    }
}

pub(super) struct Scope {
    /// The number of names of the function that are parameters.
    pub(super) params: usize,
    /// The docstring whose examples are the body of the function.
    pub(super) doctest: Option<DoctestScope>,
    /// The name of the function, which its frames in a traceback show.
    pub(super) name: String,
    pub(super) ret: Rep,
    /// Every name the function assigns and does not declare `global`,
    /// which makes the name local to the function, whether the variable has
    /// a rep or not.
    pub(super) locals: HashSet<String>,
    /// The locals in the order of the frame of CPython.
    pub(super) order: Vec<String>,
    /// The locals that a statement takes the value of, such as the name of
    /// an `except` when the handler ends and the name of a `del`.
    pub(super) unbound: HashSet<String>,
    /// The code of the function that may run more code of the function
    /// after it raises a `NameError`, as [`Lowering::resuming`] gives it.
    pub(super) resuming: Vec<TextRange>,
    /// Whether the function assigns `self`.
    pub(super) assigns_self: bool,
    /// The number of handlers of a `try` around the code.
    pub(super) handlers: usize,
    /// Whether the function is the one of a `lambda` or of a generator
    /// expression, whose code is an expression.
    pub(super) expression: bool,
    pub(super) vars: Locals,
    /// What each name that an import of the function binds stands for. The
    /// name has a variable of `bool` whose value no code reads, which tells
    /// whether the import ran. A name that takes the value of a variable of
    /// a module is a variable as any other, and is not here.
    pub(super) imports: HashMap<String, Imported>,
    /// The class, in the body of a class, where the scope has no variables.
    pub(super) class: Option<ClassBody>,
    /// The variables of the function that live in a cell, and what each
    /// function inside it captures.
    pub(super) inner: Captures,
    /// The variables that the function captures from the function around
    /// it, in the order of [`Role::captures`].
    pub(super) captures: Vec<ScopeCapture>,
    pub(super) comprehension: Comprehension,
    /// The name of `cls` in the copy of a `classmethod`, which has no
    /// variable, and the class that it stands for.
    pub(super) cls: Option<(String, ClassId)>,
    /// The frame of a function of the prelude that stands for a function
    /// of the standard library, which a traceback shows.
    pub(super) frame: Option<PreludeFrame>,
    /// Whether a `return NotImplemented` of the body gives the singleton,
    /// in a method of an operator that may give it.
    pub(super) not_implemented: bool,
    pub(super) items: Option<Items>,
    /// The reps of a function with `yield`.
    pub(super) yields: Option<Yields>,
}

/// The class whose body the code is.
pub(super) struct ClassBody {
    pub(super) id: ClassId,
    /// Where the `class` statement starts.
    pub(super) start: TextSize,
    /// The names that the namespace of the class has. The last one of a name
    /// is the one that the body reads.
    pub(super) namespace: Vec<ClassName>,
    /// The names of the namespace at each statement in the statement that
    /// the lowering is in, as [`class_flow::Flow::at`] gives them.
    pub(super) names: HashMap<TextSize, Vec<ClassName>>,
}

/// A name of the namespace of a class.
#[derive(Clone)]
pub(super) struct ClassName {
    pub(super) name: String,
    pub(super) value: BodyName,
}

/// What a name of the namespace of a class gives in the body of the class.
#[derive(Clone, Copy)]
pub(super) enum BodyName {
    /// The global that holds the value, with its rep.
    Attribute(VarId, Rep),
    /// A `staticmethod` of the class.
    Static(ClassId),
    /// A value that the body may not read.
    Unread,
    /// No value, so the body reads the name of the module.
    Missing,
}

impl ClassName {
    pub(super) fn unread(name: &str) -> ClassName {
        ClassName {
            name: name.to_owned(),
            value: BodyName::Unread,
        }
    }
}

/// The items of `*args` in a copy of a function with a parameter for each
/// of them.
pub(super) struct Items {
    /// The variable and the rep of each item.
    pub(super) vars: Vec<(VarId, Rep)>,
    /// The `for` statements that run their body once for each item.
    pub(super) loops: Vec<TextRange>,
    /// Whether the function reads the tuple of `*args`, outside a `for`
    /// of `loops` or in one that goes back to the loop over the tuple.
    pub(super) tuple: bool,
    /// The name of `*args`, whose variable the function has once it reads
    /// the tuple.
    pub(super) name: String,
    /// The type of an item of `*args`.
    pub(super) item: Shape,
}

/// The comprehensions around the code that the lowering is in, in the
/// function or in the module.
#[derive(Default)]
pub(super) struct Comprehension {
    /// Each name that a comprehension binds, from the outermost
    /// comprehension in.
    pub(super) vars: Vec<ComprehensionVar>,
    /// The comprehensions around the code. A target of a loop inside one
    /// binds a new variable.
    pub(super) open: Vec<OpenComprehension>,
}

pub(super) struct OpenComprehension {
    /// Whether the code is past the first iterable.
    pub(super) started: bool,
    /// The number of names that the comprehensions around this one bind.
    pub(super) outer: usize,
    /// The variables in a cell. They go to [`Comprehension::vars`] after
    /// the first iterable, which reads the names of the code around the
    /// comprehension.
    pub(super) cells: Vec<ComprehensionVar>,
}

#[derive(Clone)]
pub(super) struct ComprehensionVar {
    pub(super) name: String,
    pub(super) place: Place,
    pub(super) rep: Rep,
    /// Whether the variable lives in a cell. Every target of the name in
    /// the comprehension binds such a variable.
    pub(super) cell: bool,
    /// Whether the loop of a target of the name is around the code.
    pub(super) bound: bool,
}

/// A variable that a function captures from the function around it.
#[derive(Clone)]
pub(super) struct ScopeCapture {
    pub(super) name: String,
    pub(super) rep: Rep,
    /// Whether the variable lives in a cell.
    pub(super) cell: bool,
    /// Whether the function may read the variable before it has a value.
    pub(super) unbound: bool,
    /// What the name stands for, when an import binds it, as
    /// [`Scope::imports`] gives it.
    pub(super) import: Option<Imported>,
}

impl Scope {
    /// The scope of a function named `name` whose locals are `order`, of
    /// which the first `params` are its parameters.
    pub(super) fn function(
        name: String,
        params: usize,
        ret: Rep,
        vars: Locals,
        order: Vec<String>,
        captures: Vec<ScopeCapture>,
    ) -> Scope {
        Scope {
            params,
            doctest: None,
            name,
            ret,
            locals: order.iter().cloned().collect(),
            order,
            unbound: HashSet::new(),
            resuming: Vec::new(),
            assigns_self: false,
            handlers: 0,
            expression: false,
            vars,
            imports: HashMap::new(),
            class: None,
            inner: Captures::default(),
            captures,
            comprehension: Comprehension::default(),
            cls: None,
            frame: None,
            not_implemented: false,
            items: None,
            yields: None,
        }
    }

    /// The scope of the body of `class`, whose name is `name`.
    pub(super) fn class_body(name: String, class: ClassBody) -> Scope {
        Scope {
            class: Some(class),
            ..Scope::function(
                name,
                0,
                Rep::None,
                Locals::default(),
                Vec::new(),
                Vec::new(),
            )
        }
    }

    /// Returns `true` if `name` is a local of the function, `false` when
    /// the function reads it from the module.
    pub(super) fn is_local(&self, name: &str) -> bool {
        self.locals.contains(name)
    }

    /// The variable `self` of the function, which may be a capture, as the
    /// frame lists a captured variable among its locals.
    pub(super) fn self_var(&self) -> Option<(Binding, Rep)> {
        let local = (self.vars.find("self"))
            .filter(|_| self.is_local("self"))
            .map(|(id, rep)| (Binding::Local(id), rep));
        local.or_else(|| {
            let (index, capture) = self.capture("self")?;
            Some((Binding::Capture(index), capture.rep))
        })
    }

    /// The capture of the variable `name`, with its index.
    pub(super) fn capture(&self, name: &str) -> Option<(u32, &ScopeCapture)> {
        let index = (self.captures.iter()).position(|capture| capture.name == name)?;
        let index = u32::try_from(index).expect("fewer than 2^32 captures");
        Some((index, self.capture_at(index)))
    }

    /// The capture at `index`.
    pub(super) fn capture_at(&self, index: u32) -> &ScopeCapture {
        (self.captures.get(index as usize)).expect("a capture of the function")
    }
}

impl<'a, 'db> Lowering<'a, 'db> {
    /// The items of `*args` of `def`, in a copy with the parameters
    /// `params`, of which `count` from `first` are the items.
    pub(super) fn items(
        &self,
        def: &ast::StmtFunctionDef,
        params: &[Rep],
        (first, count): (usize, usize),
    ) -> Result<Items, Error> {
        let vars = (first..first + count)
            .map(|i| (VarId::new(i), *params.get(i).expect("an item")))
            .collect();
        let info = function_info(self.model(), def).ok_or_else(|| unsupported(def, "this def"))?;
        let (param, info) = (params_of(def).zip(info.params))
            .find(|(param, _)| param.kind == ParamKind::Args)
            .expect("a def with *args");
        let name = param.name().as_str();
        let (loops, alone) = flow::item_loops(&def.body, name);
        Ok(Items {
            vars,
            loops,
            tuple: !alone,
            name: name.to_owned(),
            item: info.shape,
        })
    }

    /// Returns `true` if `expr` is the name of `*args` in a copy with a
    /// parameter for each item, `false` otherwise.
    pub(super) fn is_rest_of_copy(&self, expr: &ast::Expr) -> bool {
        let ast::Expr::Name(name) = expr else {
            return false;
        };
        (self.context.scope.borrow().as_ref())
            .and_then(|scope| scope.items.as_ref())
            .is_some_and(|items| items.name == name.id.as_str())
    }

    /// Gives `*args` its variable, in a copy with a parameter for each
    /// item, once the function reads the tuple.
    pub(super) fn declare_rest_tuple(&self, node: &impl Ranged) -> Result<(), Error> {
        let item = (self.context.scope.borrow().as_ref())
            .and_then(|scope| scope.items.as_ref())
            .map(|items| items.item.clone())
            .expect("the items of *args");
        let rep = (self.rep_of(Some(Shape::TupleOf(Box::new(item)))))
            .ok_or_else(|| unsupported(node, "a parameter of this type"))?;
        let mut scope = self.context.scope.borrow_mut();
        let scope = scope.as_mut().expect("the scope of the function");
        let items = scope.items.as_mut().expect("the items of *args");
        items.tuple = true;
        scope.vars.add(&items.name, rep);
        Ok(())
    }

    /// The statement that gives `*args`, in a copy of `sig` with a
    /// parameter for each item, the tuple of the items, when the function
    /// reads the tuple.
    pub(super) fn rest_tuple(&self, sig: &Sig<'a, 'db>) -> Option<Stmt> {
        let (first, count) = sig.rest_items?;
        let (name, item) = (self.context.scope.borrow().as_ref())
            .and_then(|scope| scope.items.as_ref())
            .filter(|items| items.tuple)
            .map(|items| (items.name.clone(), items.item.clone()))?;
        let (var, held) = self.find_var(&name).expect("the variable of *args");
        let rep = (self.rep_of(Some(Shape::TupleOf(Box::new(item))))).expect("a tuple");
        let class = self.any_tuple_or_none(rep).expect("*args holds a tuple");
        let item = self.any_tuple_item_rep(class);
        let items = (first..first + count)
            .map(|i| {
                let rep = *sig.params.get(i).expect("a parameter for each item");
                self.coerce_item(param(i, rep), item)
                    .expect("a uniform value holds an item")
            })
            .collect();
        Some(Stmt::Assign {
            targets: vec![var],
            value: (self.coerce(self.any_tuple_of(class, items), held))
                .expect("a variable that joins the tuple"),
        })
    }

    /// The scope of the body of `def`, a function with parameters of
    /// `params`, a result of `ret` and the captures `captures`, together
    /// with what the body binds. `classmethod` tells whether `def` is a
    /// `classmethod`. In a copy with a parameter for each item of `*args`,
    /// `rest` has the place and the count of these parameters.
    pub(super) fn def_scope(
        &self,
        def: &'a ast::StmtFunctionDef,
        classmethod: bool,
        (params, rest): (&[Rep], Option<(usize, usize)>),
        ret: Rep,
        captures: Vec<ScopeCapture>,
    ) -> (Scope, Bindings<'a>) {
        let mut vars = Locals::default();
        let mut locals = HashSet::new();
        let mut order = Vec::new();
        let mut reps = params.iter();
        for (i, param) in func_params(def, classmethod).enumerate() {
            let name = param.name().as_str();
            match rest {
                Some((first, count)) if i == first => {
                    for item in reps.by_ref().take(count) {
                        vars.add_unnamed(*item);
                    }
                }
                _ => {
                    let Some(rep) = reps.next() else { break };
                    vars.add(name, *rep);
                }
            }
            locals.insert(name.to_owned());
            order.push(name);
        }
        // A copy may have many parameters for the one name of `*args`.
        let named = order.len();
        let bindings = Bindings::of(&def.body);
        locals.extend(bindings.assigned.iter().map(|name| (*name).to_owned()));
        locals.retain(|name| !bindings.globals.contains(name.as_str()));
        let mut seen = HashSet::new();
        let order = order
            .into_iter()
            .chain(bindings.order.iter().copied())
            .filter(|name| locals.contains(*name) && seen.insert(*name))
            .map(str::to_owned)
            .collect();
        let scope = Scope {
            locals,
            assigns_self: bindings.assigned.contains("self"),
            ..Scope::function(def.name.to_string(), named, ret, vars, order, captures)
        };
        (scope, bindings)
    }

    /// Finds what the functions inside `def` capture from it, and puts each
    /// variable that needs one in a cell.
    pub(super) fn declare_cells(&self, def: &ast::StmtFunctionDef) -> Result<(), Error> {
        let params: Vec<&str> = params_of(def).map(|param| param.name().as_str()).collect();
        let mut scope = self.context.scope.borrow_mut();
        let scope = scope.as_mut().expect("the scope of the function");
        let inner = capture::captures(
            &params,
            &def.body,
            &|name| scope.is_local(name),
            &scope.unbound,
        );
        for name in &inner.cells {
            scope.vars.put_in_cell(&def.name, name)?;
        }
        scope.inner = Captures::Def(inner);
        scope.resuming = self.resuming(&def.body);
        Ok(())
    }
}

/// Refuses `def`, with parameters of `params` and the variables of `scope`,
/// when a parameter also holds a value of another type that its variable
/// does not get from the argument. A mark in a stub of the library lets a
/// parameter hold one. The variable is a uniform value then, and nothing
/// converts the argument, which a `bool` needs. `inner` tells whether `def`
/// is inside a function, where the argument of a call has the type of the
/// value of the function, and only a number and a uniform value are uniform.
pub(super) fn check_params(
    def: &ast::StmtFunctionDef,
    scope: &Scope,
    params: &[Rep],
    inner: bool,
) -> Result<(), Error> {
    let converts = |rep: Rep| match rep {
        Rep::Bool => true,
        Rep::Int | Rep::Float | Rep::Uniform => false,
        _ => inner,
    };
    let vars = &scope.vars.vars.list;
    if (vars.iter().zip(params)).any(|(var, param)| var.rep != *param && converts(*param)) {
        let what = "a parameter that takes a value of another type";
        return Err(unsupported(&*def.parameters, what));
    }
    Ok(())
}

/// The generic classes of `prelude` that another class of `prelude`
/// extends, by file and name.
pub(super) fn extended(prelude: &[Unit]) -> HashSet<(File, String)> {
    prelude
        .iter()
        .flat_map(|unit| {
            unit.classes
                .values()
                .filter_map(|def| class_info(unit.model, def)?.base)
        })
        .filter_map(|base| match base {
            Shape::Instance(class, _) if prelude.iter().any(|unit| unit.file == class.file) => {
                Some((class.file, class.name))
            }
            _ => None,
        })
        .collect()
}
