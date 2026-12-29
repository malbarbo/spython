//! From the IR to the bytes of the module.

mod dispatch;
mod generator;
mod layout;
mod module;
mod repr;
mod runtime;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use wasm_encoder::{BlockType, ConstExpr, ValType};

use crate::cpython::{Class, Message, RANGE_STEP_ZERO, RECURSION_ERROR};
use crate::ir::{
    Binding, Capture, Captured, CellStart, Check, ClassId, CmpOp, Expr, Func, FuncCode, FuncId,
    FuncTypeId, ImportId, LargeRange, Link, LogicOp, MachineOp, MachineUnaryOp, MinMaxOp, ModuleId,
    Place, Program, Rep, Role, Site, SiteId, Spread, Stmt, Tolerance, Undefined, UserClass,
    ValueKind, Var, VarId,
};
use generator::Generator;
use layout::HeaderField;
pub(crate) use module::CodeMap;
use module::{FuncIdx, FuncState, GlobalIdx, Ins, Label, LocalIdx, ModuleState, TypeIdx};
use repr::{LinkedFuncs, Reprs, Types};
use runtime::exc::{CAUGHT, STRUCT, Try};
use runtime::host::Host;

/// The bytes of the module, with the place of the code of each site.
pub(crate) fn emit(program: &Program) -> (Vec<u8>, CodeMap) {
    let mut m = ModuleState::new();
    let host = Host::new(&mut m, program.tests.is_some(), program.wasi);
    // The struct of the values of each function that captures variables,
    // and the rep of each cell.
    let mut closures: Vec<(FuncTypeId, &[Capture], ValueKind)> = Vec::new();
    let mut closure_of = Vec::new();
    for func in &program.funcs {
        let closure = func.code().and_then(|code| match &code.role {
            Role::Plain => None,
            Role::Value { ty, captures, kind } => Some((*ty, &captures[..], *kind)),
            Role::Generator { ty, captures } => Some((*ty, &captures[..], ValueKind::Plain)),
        });
        let closure = closure.filter(|(_, captures, _)| !captures.is_empty());
        closure_of.push(closure.map(|_| closures.len()));
        closures.extend(closure);
    }
    let mut cells: Vec<Rep> = Vec::new();
    let reps = (program.funcs.iter().filter_map(Func::code)).flat_map(|func| {
        let vars = cell_reps(&func.vars);
        let captures = (func.role.captures().iter())
            .filter(|capture| capture.cell)
            .map(|capture| capture.rep);
        vars.chain(captures)
    });
    for rep in reps.chain(cell_reps(&program.vars)) {
        if !cells.contains(&rep) {
            cells.push(rep);
        }
    }
    let mut reprs = Reprs::new(
        &mut m,
        &host,
        program.tests.is_some(),
        &Types {
            classes: &program.classes,
            arrays: &program.arrays,
            funcs: &program.func_types,
            closures: &closures,
            cells: &cells,
            int_member: program.int_member,
            big_int: program.big_int.map(|big| big.class),
            identity: &program.identity,
            func_identity: program.func_identity,
            raisable: program.raising.root,
            chained: program.raising.chained,
        },
    );
    let vars = program
        .vars
        .iter()
        .map(|var| Slots {
            value: reprs.global(&mut m, var.rep),
            cell: var.cell.map(|_| {
                let ty = reprs.cell_type(var.rep);
                m.global(ty.ref_to(true), &ConstExpr::ref_null(ty.heap_type()))
            }),
            defined: var
                .flagged
                .then(|| m.global(ValType::I32, &ConstExpr::i32_const(0))),
        })
        .collect();
    let mut funcs: Vec<Option<FuncSlots>> = program
        .funcs
        .iter()
        .map(|func| {
            let func = func.code()?;
            let params: Vec<ValType> = func
                .vars
                .iter()
                .take(func.params as usize)
                .map(|var| reprs.local_type(var.rep).expect("a parameter has a value"))
                .collect();
            let results: Vec<ValType> = match &func.spread {
                Some(spread) => spread
                    .leaves(&program.classes)
                    .into_iter()
                    .map(|rep| reprs.local_type(rep).expect("a field with a value"))
                    .collect(),
                None => reprs.value_type(func.ret).into_iter().collect(),
            };
            let ty = match func.role.ty() {
                Some(ty) => reprs.func_code(ty),
                None => m.func_type(&params, &results),
            };
            Some(FuncSlots {
                index: m.reserve(ty),
                // No `def` binds a function of the prelude.
                defined: func
                    .frame
                    .then(|| m.global(ValType::I32, &ConstExpr::i32_const(0))),
            })
        })
        .collect();
    for (i, func) in program.funcs.iter().enumerate() {
        if let Func::Alias(alias) = func {
            let slots = *funcs
                .get(alias.index())
                .and_then(Option::as_ref)
                .expect("a function with code of its own");
            *funcs.get_mut(i).expect("a function of the program") = Some(slots);
        }
    }
    let funcs: Vec<FuncSlots> = funcs
        .into_iter()
        .map(|slots| slots.expect("the slots of each function"))
        .collect();
    let index = |func: FuncId| {
        funcs
            .get(func.index())
            .expect("a function of the program")
            .index
    };
    debug_assert!(
        (program.raising.exit).is_none_or(|(_, code)| {
            (program.funcs.get(code.index()))
                .is_some_and(|func| func.code().is_some_and(|code| code.spread.is_some()))
        }),
        "exit_code gives its tuple as values of the wasm"
    );
    let of_classes = |func: fn(&UserClass) -> Option<FuncId>| -> Vec<Option<FuncIdx>> {
        (program.classes.iter())
            .map(|class| func(class).map(index))
            .collect()
    };
    let eqs = |func: fn(&UserClass) -> Option<FuncId>| -> Vec<(ClassId, FuncIdx)> {
        (of_classes(func).into_iter().enumerate())
            .filter_map(|(i, func)| Some((ClassId::new(i), func?)))
            .collect()
    };
    let linked = LinkedFuncs {
        class_str: of_classes(|class| class.str),
        class_repr: of_classes(|class| class.repr),
        str_repr: program.str_repr.map(index),
        func_repr: program.func_repr.map(index),
        copy_eqs: eqs(|class| class.copy_eq),
        tuple_eqs: eqs(|class| class.tuple_eq),
        big_compare: program.big_int.map(|big| index(big.compare)),
    };
    reprs.link(&mut m, &host, linked, &program.raising, index);
    // The flag of each name that an import binds, as the flag of a `def`.
    let imports = program
        .imports
        .iter()
        .map(|_| m.global(ValType::I32, &ConstExpr::i32_const(0)))
        .collect();
    // The flag of each class, as the flag of a `def`.
    let classes = program
        .classes
        .iter()
        .map(|_| m.global(ValType::I32, &ConstExpr::i32_const(0)))
        .collect();
    let ordered: BTreeSet<ModuleId> = (program.vars.iter().map(|var| var.ordered))
        .chain((program.funcs.iter().filter_map(Func::code)).map(|func| func.ordered))
        .chain(program.imports.iter().map(|import| import.ordered))
        .chain(program.classes.iter().map(|class| class.ordered))
        .flatten()
        .collect();
    let unbinds = if ordered.is_empty() {
        BTreeSet::new()
    } else {
        unbinds_ordered(program)
    };
    let orders = (ordered.into_iter())
        .map(|module| {
            let mut counter = || m.global(ValType::I32, &ConstExpr::i32_const(0));
            let last = counter();
            let count = unbinds.contains(&module).then(counter);
            (module, Order { last, count })
        })
        .collect();
    let mut f = FuncState::new(0);
    let site = f.local(ValType::I32);
    let mut e = Emitter {
        m,
        host,
        reprs,
        program,
        vars,
        funcs,
        imports,
        classes,
        orders,
        values: HashMap::new(),
        closure_of,
        code: Code::new(None, Some(site)),
    };
    let start_ty = e.m.func_type(&[], &[]);
    let start = e.m.reserve(start_ty);
    f.ins().call(e.host.start);
    e.reprs.begin(&mut f);
    for stmt in &program.body {
        e.stmt(&mut f, stmt);
    }
    if let Some(tests) = &program.tests {
        e.reprs.tests_run(&mut f);
        for stmt in tests {
            e.stmt(&mut f, stmt);
        }
    }
    e.reprs.end_module(&mut f, site);
    for (i, func) in program.funcs.iter().enumerate() {
        if let Func::Code(func) = func {
            e.func(FuncId::new(i), func);
        }
    }
    let literals = e.reprs.finish(&mut e.m, &program.sites);
    let mut init = Vec::new();
    if let Some(literals) = literals {
        Ins::new(&mut init).call(literals);
    }
    init.extend(e.m.take_init());
    e.m.define_frame(start, f, &init);
    e.m.export_func("_start", start);
    // The runner calls it after a trap, which leaves in the buffers what the
    // program wrote.
    e.m.export_func("flush_io", e.host.flush_io);
    e.m.finish(start)
}

struct Emitter<'a> {
    m: ModuleState,
    host: Host,
    reprs: Reprs,
    program: &'a Program,
    /// The globals of each variable of the module.
    vars: Vec<Slots<GlobalIdx>>,
    funcs: Vec<FuncSlots>,
    /// The global that is not 0 once the import has run, for each name
    /// that an import binds.
    imports: Vec<GlobalIdx>,
    /// The global that is not 0 once the `class` statement has run, for
    /// each class.
    classes: Vec<GlobalIdx>,
    /// The order of the globals of each module with an ordered global.
    orders: BTreeMap<ModuleId, Order>,
    /// The global of the value of each function with [`Role::Value`] that
    /// the program reads.
    values: HashMap<FuncId, GlobalIdx>,
    /// The place of each function that captures variables among them, by
    /// the id of the function.
    closure_of: Vec<Option<usize>>,
    code: Code,
}

/// The counters of the ordered globals of a module.
#[derive(Clone, Copy)]
struct Order {
    /// The number of bindings of an ordered global without a value, which
    /// gives the place of each binding among the ordered globals.
    last: GlobalIdx,
    /// The number of ordered globals with a value, when the program takes
    /// the value of one, which leaves the number below the last place.
    /// [`Self::last`] counts them otherwise.
    count: Option<GlobalIdx>,
}

/// The state of the code that the emitter is in, the module or a function.
struct Code {
    /// The function, and `None` in the module.
    func: Option<FuncId>,
    /// The local that holds the site of the instruction that may raise,
    /// and `None` in a function without a frame.
    site: Option<LocalIdx>,
    /// The target of `break` and of `continue`, for each loop
    /// that encloses the current statement.
    loops: Vec<Loop>,
    /// The locals of each variable of the function.
    vars: Vec<Slots<LocalIdx>>,
    /// The exception of each handler that encloses the current statement.
    caught: Vec<Caught>,
    /// What each [`Stmt::UnbindAfter`], each handler, and each body and cleanup
    /// of a [`Stmt::Finally`] that encloses the current statement does at
    /// its exits, with the number of loops around it.
    exits: Vec<(Exit, usize)>,
    /// Each [`Stmt::Finally`] that encloses the current statement, from the
    /// outermost one.
    cleanups: Vec<Cleanup>,
    /// The local that holds the object of the [`Stmt::UpdateField`] that
    /// the emitter is in.
    target: Option<LocalIdx>,
    /// The locals of the left and the right value of the test of the
    /// [`Expr::Chain`] that the emitter is in.
    chain: Option<(LocalIdx, LocalIdx)>,
    /// The local of the left value of the [`Expr::Logic`] that the emitter
    /// is in, and `None` for a left value of `None`.
    logic: Option<LocalIdx>,
    /// The local that holds the value of the function, as its own struct,
    /// for the code of a value that captures variables, with the field of
    /// its first capture.
    env: Option<(LocalIdx, TypeIdx, u32)>,
    /// The state of the body of a function with `yield`.
    generator: Option<Generator>,
}

impl Code {
    /// The state at the start of the code of `func`, without variables.
    fn new(func: Option<FuncId>, site: Option<LocalIdx>) -> Code {
        Code {
            func,
            site,
            loops: Vec::new(),
            vars: Vec::new(),
            caught: Vec::new(),
            exits: Vec::new(),
            cleanups: Vec::new(),
            target: None,
            chain: None,
            logic: None,
            env: None,
            generator: None,
        }
    }
}

/// What the emitter does at an exit of a [`Stmt::UnbindAfter`], of a handler, or
/// of the body or the cleanup of a [`Stmt::Finally`].
#[derive(Clone, Copy)]
enum Exit {
    /// Takes the value of the variable at the place.
    Unbind(Place),
    /// Gives back the handled exception that the local holds.
    Handled(LocalIdx),
    /// Jumps to the cleanup of the [`Stmt::Finally`] at the place among
    /// [`Code::cleanups`], which runs the outer exits after it.
    Finally(usize),
}

/// The exception that a handler caught.
#[derive(Clone, Copy)]
struct Caught {
    /// The local that holds the exception.
    exception: LocalIdx,
    /// Whether its traceback has the frame of the code already. Otherwise
    /// a `raise` alone in the handler adds it.
    has_frame: bool,
}

/// The state of a [`Stmt::Finally`] whose body the emitter is in.
struct Cleanup {
    /// The local that tells which exit of the body runs the cleanup, as
    /// [`WHICH_END`], [`WHICH_RAISE`] and [`Jump::which`] say.
    which: LocalIdx,
    /// The label of the block that ends where the cleanup starts.
    start: Label,
    /// The jumps that leave the body.
    jumps: BTreeSet<Jump>,
    /// The locals that hold the value of a `return` from the body while the
    /// cleanup runs, once the body has one. A `return` that the cleanup
    /// drops leaves the value of this one as it is. A function with
    /// [`FuncCode::spread`] keeps one local per value of its form.
    returned: Option<Vec<(Rep, LocalIdx)>>,
}

/// The value of [`Cleanup::which`] at the end of the body.
const WHICH_END: i32 = 0;
/// The value of [`Cleanup::which`] when the body raises.
const WHICH_RAISE: i32 = 1;

/// A statement that leaves the body of a [`Stmt::Finally`] by a jump. The
/// checks after the cleanup have this order.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Jump {
    Return,
    Loop(LoopExit),
}

impl Jump {
    /// The value of [`Cleanup::which`] at the jump.
    fn which(self) -> i32 {
        match self {
            Jump::Return => 2,
            Jump::Loop(LoopExit::Break) => 3,
            Jump::Loop(LoopExit::Continue) => 4,
        }
    }
}

/// A statement that leaves the body of the innermost loop.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum LoopExit {
    Break,
    Continue,
}

struct Loop {
    break_: Label,
    continue_: Label,
}

/// The globals of a variable of the module, or the locals of a variable of
/// a function.
struct Slots<I> {
    value: I,
    /// The cell that holds the value, for a variable in a cell.
    cell: Option<I>,
    /// Not 0 once the variable has a value, for a flagged variable. An
    /// ordered variable holds the place of its first binding among the
    /// ordered globals, from 1.
    defined: Option<I>,
}

#[derive(Clone, Copy)]
struct FuncSlots {
    index: FuncIdx,
    /// The global that is not 0 once the `def` has run, as the flag of a
    /// variable. A function without a frame has none.
    defined: Option<GlobalIdx>,
}

impl<'a> Emitter<'a> {
    fn func(&mut self, id: FuncId, func: &FuncCode) {
        if matches!(func.role, Role::Generator { .. }) {
            self.generator_body(id, func);
            return;
        }
        // The code of a value takes the value before the parameters.
        let first = u32::from(func.role.ty().is_some());
        let mut f = FuncState::new(first + func.params);
        let site = func.frame.then(|| f.local(ValType::I32));
        let params: Vec<LocalIdx> = (first..first + func.params).map(|i| f.param(i)).collect();
        let vars = self.slots(&mut f, func, |i| params.get(i).copied());
        // The captures follow the code and the defaults of the value.
        let env = self.env(&mut f, id, func);
        self.code = Code {
            vars,
            env,
            ..Code::new(Some(id), site)
        };
        self.start_vars(&mut f, func);
        let index = self.func_slots(id).index;
        let Some(site) = site else {
            self.body(&mut f, &func.body);
            // Every path of the body of a function with a result ends in a
            // `return`, a `raise` or a call that never returns.
            if func.ret != Rep::None {
                f.ins().unreachable();
            }
            self.m.define(index, f.finish());
            return;
        };
        // A call that comes from code of the compiler, as the `str` of an
        // object, tests the depth here. The exception goes to the caller,
        // as the frame has yet to start.
        self.check_recursion(&mut f);
        self.reprs.enter(&mut f);
        self.reprs.begin(&mut f);
        self.body(&mut f, &func.body);
        if func.ret == Rep::None {
            self.stmt(&mut f, &Stmt::Return(None));
        }
        self.reprs.end_function(&mut f, site);
        self.m.define_frame(index, f, &[]);
    }

    /// The locals of each variable of `func`. `param` gives the one that
    /// holds the value of the variable of a number already, as a parameter
    /// of the wasm function does.
    fn slots(
        &self,
        f: &mut FuncState,
        func: &FuncCode,
        param: impl Fn(usize) -> Option<LocalIdx>,
    ) -> Vec<Slots<LocalIdx>> {
        (func.vars.iter().enumerate())
            .map(|(i, var)| Slots {
                value: param(i).unwrap_or_else(|| {
                    let ty = self.reprs.local_type(var.rep);
                    f.local(ty.expect("a variable has a value"))
                }),
                cell: (var.cell).map(|_| f.local(self.reprs.cell_type(var.rep).ref_to(true))),
                defined: var.flagged.then(|| f.local(ValType::I32)),
            })
            .collect()
    }

    /// Makes the cells of the code that hold for all of `func`, and marks
    /// the parameters as defined.
    fn start_vars(&mut self, f: &mut FuncState, func: &FuncCode) {
        for (i, var) in func.vars.iter().enumerate() {
            let slots = self.code.vars.get(i).expect("a variable of the body");
            let (value, cell, defined) = (slots.value, slots.cell, slots.defined);
            if let Some(cell) = cell
                && var.cell == Some(CellStart::Func)
            {
                let ty = self.reprs.cell_type(var.rep);
                f.ins().struct_new_default(ty).local_set(cell);
            }
            if i >= func.params as usize {
                continue;
            }
            if let Some(defined) = defined {
                f.ins().i32_const(1).local_set(defined);
            }
            if let Some(cell) = cell {
                self.set_cell(f, cell, var.rep, value);
            }
        }
    }

    /// Puts the value of `func`, the function `id`, as its own struct, in a
    /// new local, as [`Code::env`] says.
    fn env(
        &mut self,
        f: &mut FuncState,
        id: FuncId,
        func: &FuncCode,
    ) -> Option<(LocalIdx, TypeIdx, u32)> {
        let ty = self.reprs.closure_type(self.closure_of(id)?);
        let env = f.local(ty.ref_to(true));
        let value = f.param(0);
        f.ins()
            .local_get(value)
            .ref_cast(ty.heap_type(), false)
            .local_set(env);
        let value_ty = func.role.ty().expect("the code of a value captures");
        Some((env, ty, self.reprs.first_capture(value_ty)))
    }

    fn stmt(&mut self, f: &mut FuncState, stmt: &Stmt) {
        match stmt {
            Stmt::Expr(expr) => match self.values(f, expr) {
                Some(form) => {
                    for _ in form.leaves(&self.program.classes) {
                        f.ins().drop();
                    }
                }
                None if expr.rep() != Rep::None => {
                    f.ins().drop();
                }
                None => {}
            },
            Stmt::Assign { targets, value } => {
                self.expr(f, value);
                let from = value.rep();
                let temp = match (targets.len(), self.reprs.local_type(from)) {
                    (2.., Some(ty)) => Some(f.temp(ty)),
                    _ => None,
                };
                if let Some(temp) = temp {
                    f.ins().local_set(temp);
                }
                for place in targets {
                    if let Some(temp) = temp {
                        self.reprs.load(f, from, temp);
                    }
                    let to = self.var(*place).rep;
                    if to != from {
                        self.reprs.widen(&mut self.m, f, from, to);
                    }
                    self.store(f, *place);
                }
                if let Some(temp) = temp {
                    f.free(temp);
                }
            }
            Stmt::Spread {
                value,
                form,
                targets,
            } => {
                self.push(f, value, form);
                for place in targets.iter().rev() {
                    self.store(f, *place);
                }
            }
            Stmt::Copy { from, to } => {
                let (from_rep, to_rep) = (self.var(Place::Global(*from)).rep, self.var(*to).rep);
                self.bound(f, Binding::Global(*from));
                f.if_(BlockType::Empty);
                self.load(f, Place::Global(*from), from_rep, None);
                if to_rep != from_rep {
                    self.reprs.widen(&mut self.m, f, from_rep, to_rep);
                }
                self.store(f, *to);
                f.end();
            }
            Stmt::Def(func) => {
                let defined = self.defined(*func);
                let ordered = self.program_func(*func).ordered;
                self.define_global(f, defined, ordered);
            }
            Stmt::Import(id) => {
                let defined = self.import_slot(*id);
                let ordered = self
                    .program
                    .imports
                    .get(id.index())
                    .expect("an import of the program")
                    .ordered;
                self.define_global(f, defined, ordered);
            }
            Stmt::AddDepth(delta) => self.reprs.add_depth(f, *delta),
            Stmt::Class(id) => {
                let defined = self.class_slot(*id);
                let ordered = self
                    .program
                    .classes
                    .get(id.index())
                    .expect("a class of the program")
                    .ordered;
                self.define_global(f, defined, ordered);
            }
            Stmt::Return(value) => {
                let func = self.code.func.map(|func| self.program_func(func));
                match (value, func.and_then(|func| func.spread.as_ref())) {
                    (Some(value), Some(form)) => self.push(f, value, form),
                    (Some(value), None) => self.expr(f, value),
                    (None, _) => {}
                }
                self.leave_function(f);
            }
            Stmt::Switch {
                value,
                arms,
                complete,
            } => self.switch(f, value, arms, *complete),
            Stmt::Yield { value, saved } => self.yield_(f, value, saved),
            Stmt::If { cond, then, else_ } => {
                self.resumed_cond(f, cond, then, else_);
                f.if_(BlockType::Empty);
                self.body(f, then);
                if !else_.is_empty() {
                    f.else_();
                    self.body(f, else_);
                }
                f.end();
            }
            Stmt::While { cond, body, else_ } => self.while_(f, cond, body, else_),
            Stmt::ForRange {
                large,
                var,
                start,
                stop,
                step,
                body,
                else_,
                site,
            } => {
                let bounds = [start, stop, step];
                self.for_range(f, (*var, large.as_deref()), bounds, (body, else_), *site);
            }
            Stmt::Unreachable => {
                f.ins().unreachable();
            }
            Stmt::Break => self.leave_loop(f, LoopExit::Break),
            Stmt::Example(body) => {
                let capture = self.host.capture.expect("a program that runs doctests");
                let done = self.reprs.begin_example(f, &capture);
                self.body(f, body);
                self.reprs.end_example(&mut self.m, f, &capture, done);
                // An exception that left a handler leaves its exception as
                // the handled exception, and no handler runs between the
                // examples.
                f.ins().ref_null(STRUCT);
                self.reprs.set_handled(f);
            }
            Stmt::Try {
                body,
                handler,
                else_,
                frame,
            } => self.try_(f, (body, handler, else_), *frame),
            Stmt::Finally { body, cleanup } => self.finally(f, body, cleanup),
            Stmt::UnbindAfter { place, body } => self.bound_body(f, *place, body),
            Stmt::Unbind(place) => self.unbind(f, *place),
            Stmt::NewCell(place) => {
                let ty = self.reprs.cell_type(self.var(*place).rep);
                f.ins().struct_new_default(ty);
                match place {
                    Place::Local(var) => {
                        let cell = self.local_slots(*var).cell.expect("a variable in a cell");
                        f.ins().local_set(cell);
                    }
                    Place::Global(var) => {
                        let cell = self.global_slots(*var).cell.expect("a variable in a cell");
                        f.ins().global_set(cell);
                    }
                }
            }
            Stmt::Reraise => {
                let caught = *self.code.caught.last().expect("a raise in a handler");
                if let (false, Some(site)) = (caught.has_frame, self.code.site) {
                    f.ins()
                        .local_get(caught.exception)
                        .ref_as_non_null()
                        .local_get(site);
                    self.reprs.add_frame(f);
                }
                self.reraise(f, caught.exception);
            }
            Stmt::RaiseHandled { missing, site } => {
                self.reprs.handled(f);
                f.ins().ref_is_null();
                f.if_(BlockType::Empty);
                self.expr(f, missing);
                self.at(f, *site, |e, f| e.reprs.raise_object(f));
                f.end();
                self.reprs.handled(f);
                f.ins().ref_as_non_null();
                self.reprs.reraise(f, self.code.site);
            }
            Stmt::Exit(code) => {
                self.expr(f, code);
                self.reprs.exit(f);
            }
            Stmt::SetField {
                object,
                class,
                field,
                value,
            } => {
                self.expr(f, value);
                let ty = self
                    .reprs
                    .local_type(value.rep())
                    .expect("a field has a value");
                let temp = f.temp(ty);
                f.ins().local_set(temp);
                self.expr(f, object);
                self.reprs.load(f, value.rep(), temp);
                f.free(temp);
                self.reprs.set_field(f, *class, *field);
            }
            Stmt::ClearField {
                object,
                class,
                field,
            } => {
                self.expr(f, object);
                self.reprs.clear_field(f, *class, *field);
            }
            Stmt::UpdateField {
                object,
                class,
                field,
                value,
            } => {
                self.expr(f, object);
                let ty = self
                    .reprs
                    .local_type(object.rep())
                    .expect("an object has a value");
                let target = f.temp(ty);
                f.ins().local_set(target);
                let outer = self.code.target.replace(target);
                f.ins().local_get(target);
                self.expr(f, value);
                self.code.target = outer;
                f.free(target);
                self.reprs.set_field(f, *class, *field);
            }
            Stmt::StrSet {
                builder,
                index,
                value,
            } => {
                self.expr(f, builder);
                self.expr(f, index);
                self.expr(f, value);
                self.reprs.str_set(f);
            }
            Stmt::SetLink {
                exception,
                link,
                value,
            } => self.set_link(f, exception, *link, value),
            Stmt::SetHint { exception, hint } => {
                let root = self.program.raising.root;
                let layout = self.reprs.layout();
                let (ty, field) = (
                    layout.class(root),
                    layout.header_place(Some(root), HeaderField::Hint),
                );
                self.expr(f, exception);
                self.expr(f, hint);
                f.ins().struct_set(ty, field);
            }
            Stmt::Raise { value, site } => {
                self.expr(f, value);
                self.at(f, *site, |e, f| e.reprs.raise_object(f));
            }
            Stmt::Continue => self.leave_loop(f, LoopExit::Continue),
        }
    }

    /// Sets `link` of `exception` to `value`, and the flag of
    /// `__suppress_context__` with a cause.
    fn set_link(&mut self, f: &mut FuncState, exception: &Expr, link: Link, value: &Expr) {
        let root = self.program.raising.root;
        let layout = self.reprs.layout();
        let ty = layout.class(root);
        let field = layout.header_place(Some(root), link.into());
        self.expr(f, exception);
        self.expr(f, value);
        f.ins().struct_set(ty, field);
    }

    fn body(&mut self, f: &mut FuncState, body: &[Stmt]) {
        let targets = self.resume_targets(f, body);
        for (i, stmt) in body.iter().enumerate() {
            // The end of the block of the jump to the statement.
            if targets.contains(&i) {
                f.end();
            }
            self.stmt(f, stmt);
        }
    }

    /// Does what each exit from here to the innermost cleanup inside the
    /// innermost loop does, and jumps to the cleanup. Out of every such
    /// cleanup, it leaves the body of the loop by `exit`.
    fn leave_loop(&mut self, f: &mut FuncState, exit: LoopExit) {
        let loops = self.code.loops.len();
        let from = (self.code.exits.iter())
            .rposition(|(_, around)| *around != loops)
            .map_or(0, |i| i + 1);
        if let Some(cleanup) = self.innermost_finally().filter(|(at, _)| *at >= from) {
            self.jump_to_cleanup(f, cleanup, Jump::Loop(exit));
            return;
        }
        self.run_exits(f, from);
        let loop_ = self.code.loops.last().expect("a jump in a loop");
        f.br(match exit {
            LoopExit::Break => loop_.break_,
            LoopExit::Continue => loop_.continue_,
        });
    }

    /// Returns the value on the stack, as the last exit of a `return`.
    fn return_(&mut self, f: &mut FuncState) {
        if self.code.site.is_some() {
            self.reprs.leave(f);
        }
        f.ins().return_();
    }

    /// The locals that keep the values of a `return` while the cleanup at
    /// `index` among [`Code::cleanups`] runs, in the order the `return`
    /// pushes them.
    fn returned(&mut self, f: &mut FuncState, index: usize) -> &[(Rep, LocalIdx)] {
        let func = self.program_func(self.code.func.expect("a return in a function"));
        let cleanup = (self.code.cleanups.get_mut(index)).expect("a cleanup of a finally");
        cleanup.returned.get_or_insert_with(|| {
            let reps = match &func.spread {
                Some(form) => form.leaves(&self.program.classes),
                None => vec![func.ret],
            };
            (reps.into_iter())
                .filter_map(|rep| Some((rep, f.temp(self.reprs.local_type(rep)?))))
                .collect()
        })
    }

    /// The place among [`Code::exits`] of the innermost [`Exit::Finally`],
    /// and the one of its cleanup among [`Code::cleanups`].
    fn innermost_finally(&self) -> Option<(usize, usize)> {
        (self.code.exits.iter().enumerate())
            .rev()
            .find_map(|(at, (exit, _))| match exit {
                Exit::Finally(index) => Some((at, *index)),
                _ => None,
            })
    }

    /// Does what each exit of a `return` whose value is on the stack does,
    /// up to the innermost cleanup, and jumps to it with the value in
    /// [`Cleanup::returned`]. Out of every cleanup, it returns the value.
    fn leave_function(&mut self, f: &mut FuncState) {
        let Some((at, index)) = self.innermost_finally() else {
            self.run_exits(f, 0);
            self.return_(f);
            return;
        };
        for &(_, local) in self.returned(f, index).iter().rev() {
            f.ins().local_set(local);
        }
        self.jump_to_cleanup(f, (at, index), Jump::Return);
    }

    /// Does what each exit after the one at `at` among [`Code::exits`] does,
    /// and jumps to its cleanup, the one at `index`, with `jump` in
    /// [`Cleanup::which`]. [`Self::innermost_finally`] gives the two places.
    fn jump_to_cleanup(&mut self, f: &mut FuncState, (at, index): (usize, usize), jump: Jump) {
        self.run_exits(f, at + 1);
        let cleanup = (self.code.cleanups.get_mut(index)).expect("a cleanup of a finally");
        cleanup.jumps.insert(jump);
        let (which, start) = (cleanup.which, cleanup.start);
        f.ins().i32_const(jump.which()).local_set(which);
        f.br(start);
    }

    /// Does what each exit from `from` on does, from the innermost one.
    fn run_exits(&mut self, f: &mut FuncState, from: usize) {
        for i in (from..self.code.exits.len()).rev() {
            if let Some(&(exit, _)) = self.code.exits.get(i) {
                self.exit(f, exit);
            }
        }
    }

    fn exit(&mut self, f: &mut FuncState, exit: Exit) {
        match exit {
            Exit::Unbind(place) => self.unbind(f, place),
            Exit::Handled(saved) => {
                f.ins().local_get(saved);
                self.reprs.set_handled(f);
            }
            Exit::Finally(_) => unreachable!("an exit stops at a finally"),
        }
    }

    /// Runs `body`, and takes the value of the variable at `place` at each
    /// exit of the body. A `try_table` catches the exception that leaves
    /// the body, which goes on after the variable loses its value. A
    /// variable without a flag and without a cell never shows that it has
    /// no value, so its body runs alone.
    fn bound_body(&mut self, f: &mut FuncState, place: Place, body: &[Stmt]) {
        if !self.may_unbind(place) {
            self.body(f, body);
            return;
        }
        (self.code.exits).push((Exit::Unbind(place), self.code.loops.len()));
        let open = self.reprs.begin_try(f);
        self.body(f, body);
        self.code.exits.pop();
        self.reprs.end_try_body(f);
        let caught = self.catch(f, &open, true);
        self.unbind(f, place);
        self.reraise(f, caught);
        f.end();
        f.free(caught);
        self.unbind(f, place);
    }

    /// Closes the `else` of `open`, and returns a new temp that holds the
    /// exception of its body, to whose traceback `frame` adds the frame of
    /// the code. The handler comes next.
    fn catch(&mut self, f: &mut FuncState, open: &Try, frame: bool) -> LocalIdx {
        let caught = f.temp(CAUGHT);
        self.reprs
            .catch(f, open, caught, self.code.site.filter(|_| frame));
        caught
    }

    /// Raises again the exception in `caught`, whose traceback has the
    /// frame of the code.
    fn reraise(&mut self, f: &mut FuncState, caught: LocalIdx) {
        f.ins().local_get(caught).ref_as_non_null();
        self.reprs.reraise(f, self.code.site);
    }

    /// Returns `true` if a read of the variable at `place` may find that it
    /// has no value, `false` otherwise.
    fn may_unbind(&self, place: Place) -> bool {
        match place {
            Place::Global(var) => self.global_slots(var).defined.is_some(),
            Place::Local(var) => {
                let slots = self.local_slots(var);
                slots.defined.is_some() || slots.cell.is_some()
            }
        }
    }

    /// Takes the value of the variable at `place`, as `del` does.
    fn unbind(&mut self, f: &mut FuncState, place: Place) {
        match place {
            Place::Global(var) => {
                let Some(defined) = self.global_slots(var).defined else {
                    return;
                };
                if let Some(module) = self.var(place).ordered {
                    let count = (self.order(module).count).expect("a count of the ordered globals");
                    f.ins().global_get(defined);
                    f.if_(BlockType::Empty);
                    f.ins()
                        .global_get(count)
                        .i32_const(1)
                        .i32_sub()
                        .global_set(count);
                    f.end();
                }
                f.ins().i32_const(0).global_set(defined);
            }
            Place::Local(var) => {
                let slots = self.local_slots(var);
                let (cell, defined) = (slots.cell, slots.defined);
                if let Some(defined) = defined {
                    f.ins().i32_const(0).local_set(defined);
                }
                if let Some(cell) = cell {
                    let ty = self.reprs.cell_type(self.var(place).rep);
                    f.ins().local_get(cell).i32_const(0).struct_set(ty, 1);
                }
            }
        }
    }

    /// The `else` runs outside the `try_table` of the body, so the handler
    /// does not catch its exception. An exception that a handler inside the
    /// body raises again goes to this handler without a new frame. The
    /// handler makes its exception the handled exception, and each exit of
    /// the handler gives back the handled exception of the start of the
    /// `try`. An exception that leaves the handler goes to a handler or to
    /// an example, which sets the handled exception again.
    fn try_(
        &mut self,
        f: &mut FuncState,
        (body, handler, else_): (&[Stmt], &[Stmt], &[Stmt]),
        frame: bool,
    ) {
        if self.resumes(&[body, handler, else_]) {
            self.resumable_try(f, (body, handler, else_), frame);
            return;
        }
        let saved = f.temp(CAUGHT);
        self.reprs.handled(f);
        f.ins().local_set(saved);
        let open = self.reprs.begin_try(f);
        self.body(f, body);
        self.reprs.end_try_body(f);
        self.body(f, else_);
        let exception = self.catch(f, &open, frame);
        f.ins().local_get(exception);
        self.reprs.set_handled(f);
        let caught = Caught {
            exception,
            has_frame: frame,
        };
        self.handler(f, handler, caught, saved);
        f.end();
        f.free(exception);
        f.free(saved);
    }

    /// The handler of a [`Stmt::Try`], whose exception is `caught`. Each exit
    /// makes the exception in `around` the handled exception.
    fn handler(&mut self, f: &mut FuncState, handler: &[Stmt], caught: Caught, around: LocalIdx) {
        self.code.caught.push(caught);
        (self.code.exits).push((Exit::Handled(around), self.code.loops.len()));
        self.body(f, handler);
        self.code.exits.pop();
        self.code.caught.pop();
        self.exit(f, Exit::Handled(around));
    }

    /// The `try_table` of the body catches its exception, which the cleanup
    /// handles as a handler does. A `return`, a `break` and a `continue`
    /// from the body jump to the cleanup, the `return` with its value in
    /// [`Cleanup::returned`]. `which` tells the exit of the body, and the
    /// cleanup runs once for every exit. Each exit that the body takes goes
    /// on after the cleanup. An exception of a limit goes on at once, since
    /// a `return` in the cleanup would drop it.
    fn finally(&mut self, f: &mut FuncState, body: &[Stmt], cleanup: &[Stmt]) {
        let saved = f.temp(CAUGHT);
        self.reprs.handled(f);
        f.ins().local_set(saved);
        let which = f.temp(ValType::I32);
        let open = self.reprs.begin_try(f);
        let index = self.code.cleanups.len();
        self.code.cleanups.push(Cleanup {
            which,
            start: open.done(),
            jumps: BTreeSet::new(),
            returned: None,
        });
        (self.code.exits).push((Exit::Finally(index), self.code.loops.len()));
        self.body(f, body);
        self.code.exits.pop();
        let state = self
            .code
            .cleanups
            .pop()
            .expect("the cleanup of the finally");
        self.reprs.end_try_body(f);
        f.ins().i32_const(WHICH_END).local_set(which);
        let caught = self.catch(f, &open, true);
        self.is_limit(f, caught);
        f.if_(BlockType::Empty);
        self.reraise(f, caught);
        f.end();
        f.ins().local_get(caught);
        self.reprs.set_handled(f);
        f.ins().i32_const(WHICH_RAISE).local_set(which);
        f.end();
        (self.code.exits).push((Exit::Handled(saved), self.code.loops.len()));
        self.body(f, cleanup);
        self.code.exits.pop();
        self.exit(f, Exit::Handled(saved));
        for jump in state.jumps {
            f.ins().local_get(which).i32_const(jump.which()).i32_eq();
            f.if_(BlockType::Empty);
            match jump {
                Jump::Return => {
                    for &(rep, local) in state.returned.as_deref().unwrap_or_default() {
                        self.reprs.load(f, rep, local);
                    }
                    self.leave_function(f);
                }
                Jump::Loop(exit) => self.leave_loop(f, exit),
            }
            f.end();
        }
        f.ins().local_get(which).i32_const(WHICH_RAISE).i32_eq();
        f.if_(BlockType::Empty);
        self.reraise(f, caught);
        f.end();
        for (_, local) in state.returned.into_iter().flatten() {
            f.free(local);
        }
        f.free(caught);
        f.free(which);
        f.free(saved);
    }

    /// Pushes the `bool` of whether the exception in `caught` is of the
    /// class `spython` of the limits.
    fn is_limit(&mut self, f: &mut FuncState, caught: LocalIdx) {
        let raising = &self.program.raising;
        f.ins().local_get(caught);
        dispatch::cast_class(f, self.reprs.layout(), raising.root);
        dispatch::is_exact(
            f,
            self.reprs.layout(),
            raising.limit,
            Rep::Object(raising.root),
        );
    }

    /// The `else` of the loop runs when the condition is false, after the
    /// loop and inside the block that `break` leaves.
    fn while_(&mut self, f: &mut FuncState, cond: &Expr, body: &[Stmt], else_: &[Stmt]) {
        let break_ = f.block(BlockType::Empty);
        let done = f.block(BlockType::Empty);
        self.resume_else(f, body, else_, done);
        let continue_ = f.loop_(BlockType::Empty);
        self.fresh(f, &[body], |e, f| {
            e.expr(f, cond);
            f.ins().i32_eqz();
            f.br_if(done);
        });
        self.code.loops.push(Loop { break_, continue_ });
        self.body(f, body);
        self.code.loops.pop();
        f.br(continue_);
        f.end();
        f.end();
        self.body(f, else_);
        f.end();
    }

    /// The counter of the loop sums the step in an `i32` without a test,
    /// since `start` and `step` fit in 31 bits and so the sum fits in 32.
    fn for_range(
        &mut self,
        f: &mut FuncState,
        (var, large): (Place, Option<&LargeRange>),
        [start, stop, step]: [&Expr; 3],
        (body, else_): (&[Stmt], &[Stmt]),
        site: Site,
    ) {
        let counter = f.temp(ValType::I32);
        let end = f.temp(ValType::I32);
        let by = f.temp(ValType::I32);
        // The test knows the sign of a literal step that is not 0.
        let sign = match step {
            Expr::Int(step) if *step != 0 => Some(*step > 0),
            _ => None,
        };
        self.fresh(f, &[body, else_], |e, f| {
            if let Some(large) = large {
                e.expr(f, &large.cond);
                f.ins().i32_eqz();
                f.if_(BlockType::Empty);
            }
            e.expr(f, start);
            f.ins().local_set(counter);
            e.expr(f, stop);
            f.ins().local_set(end);
            e.expr(f, step);
            f.ins().local_set(by);
            if sign.is_none() {
                f.ins().local_get(by);
                e.at(f, site, |e, f| e.raise_if_zero(f, &RANGE_STEP_ZERO));
            }
            if large.is_some() {
                f.end();
            }
        });
        let break_ = f.block(BlockType::Empty);
        let done = f.block(BlockType::Empty);
        self.resume_else(f, body, else_, done);
        let top = f.loop_(BlockType::Empty);
        self.fresh(f, &[body], |e, f| {
            let small = large.map(|large| {
                let both = f.block(BlockType::Empty);
                let small = f.block(BlockType::Empty);
                e.expr(f, &large.cond);
                f.ins().i32_eqz();
                f.br_if(small);
                e.expr(f, &large.next);
                f.br_if(both);
                f.br(done);
                f.end();
                both
            });
            f.ins().local_get(counter).local_get(end);
            match sign {
                Some(true) => {
                    f.ins().i32_lt_s();
                }
                Some(false) => {
                    f.ins().i32_gt_s();
                }
                None => {
                    f.ins()
                        .i32_lt_s()
                        .local_get(counter)
                        .local_get(end)
                        .i32_gt_s()
                        .local_get(by)
                        .i32_const(0)
                        .i32_gt_s()
                        .select();
                }
            }
            f.ins().i32_eqz();
            f.br_if(done);
            f.ins().local_get(counter);
            let rep = e.var(var).rep;
            if rep != Rep::Int {
                e.reprs.widen(&mut e.m, f, Rep::Int, rep);
            }
            e.store(f, var);
            if small.is_some() {
                f.end();
            }
        });
        let continue_ = f.block(BlockType::Empty);
        self.code.loops.push(Loop { break_, continue_ });
        self.body(f, body);
        self.code.loops.pop();
        f.end();
        f.ins()
            .local_get(counter)
            .local_get(by)
            .i32_add()
            .local_set(counter);
        f.br(top);
        f.end();
        f.end();
        self.body(f, else_);
        f.end();
        f.free(counter);
        f.free(end);
        f.free(by);
    }

    /// Pops a value into `place`.
    fn store(&mut self, f: &mut FuncState, place: Place) {
        match place {
            Place::Global(var) => {
                let slots = self.global_slots(var);
                let (value, cell, defined) = (slots.value, slots.cell, slots.defined);
                match cell {
                    Some(cell) => {
                        let ty = self.reprs.cell_type(self.var(place).rep);
                        let temp = f.temp(ty.ref_to(true));
                        f.ins().global_get(cell).local_set(temp);
                        self.store_in_cell(f, temp, self.var(place).rep);
                        f.free(temp);
                    }
                    None => _ = f.ins().global_set(value),
                }
                if let Some(defined) = defined {
                    let ordered = self.var(place).ordered;
                    self.define_global(f, defined, ordered);
                }
            }
            Place::Local(var) => {
                let slots = self.local_slots(var);
                let (value, cell, defined) = (slots.value, slots.cell, slots.defined);
                match cell {
                    Some(cell) => {
                        self.store_in_cell(f, cell, self.var(place).rep);
                    }
                    None => {
                        f.ins().local_set(value);
                    }
                }
                if let Some(defined) = defined {
                    f.ins().i32_const(1).local_set(defined);
                }
            }
        }
    }

    /// The counters of `module`, which has an ordered global.
    fn order(&self, module: ModuleId) -> Order {
        *(self.orders.get(&module)).expect("an ordered global has an order")
    }

    /// Sets the flag `defined` of a global that gets a value. The flag of
    /// an ordered global keeps the place of its first binding.
    fn define_global(&mut self, f: &mut FuncState, defined: GlobalIdx, ordered: Option<ModuleId>) {
        let Some(module) = ordered else {
            f.ins().i32_const(1).global_set(defined);
            return;
        };
        let Order { last, count } = self.order(module);
        f.ins().global_get(defined).i32_eqz();
        f.if_(BlockType::Empty);
        f.ins()
            .global_get(last)
            .i32_const(1)
            .i32_add()
            .global_set(last)
            .global_get(last)
            .global_set(defined);
        if let Some(count) = count {
            f.ins()
                .global_get(count)
                .i32_const(1)
                .i32_add()
                .global_set(count);
        }
        f.end();
    }

    fn load(&mut self, f: &mut FuncState, place: Place, rep: Rep, check: Option<&Check>) {
        if let Some(check) = check {
            self.bound(f, binding(place));
            self.raise_if_undefined(f, check);
        }
        match place {
            Place::Global(var) => {
                let slots = self.global_slots(var);
                match slots.cell {
                    Some(cell) => {
                        f.ins()
                            .global_get(cell)
                            .struct_get(self.reprs.cell_type(rep), 0);
                        self.reprs.non_null(f, rep);
                    }
                    None => self.reprs.load_global(f, rep, slots.value),
                }
            }
            Place::Local(var) => {
                let slots = self.local_slots(var);
                match slots.cell {
                    Some(cell) => {
                        f.ins()
                            .local_get(cell)
                            .struct_get(self.reprs.cell_type(rep), 0);
                        self.reprs.non_null(f, rep);
                    }
                    None => self.reprs.load(f, rep, slots.value),
                }
            }
        }
    }

    /// The place of `func` among the functions that capture variables, and
    /// `None` for a function that captures none.
    fn closure_of(&self, func: FuncId) -> Option<usize> {
        *self
            .closure_of
            .get(func.index())
            .expect("a function of the program")
    }

    /// Pushes the capture at `index` of the code that runs, a value of
    /// `rep`. A read of a cell without a value raises the error of `check`.
    fn capture(&mut self, f: &mut FuncState, index: u32, rep: Rep, check: Option<&Check>) {
        self.capture_field(f, index);
        if self.capture_of(index).cell {
            let ty = self.reprs.cell_type(rep);
            if let Some(check) = check {
                let temp = f.temp(ty.ref_to(true));
                f.ins().local_tee(temp).struct_get(ty, 1);
                self.raise_if_undefined(f, check);
                f.ins().local_get(temp);
                f.free(temp);
            }
            f.ins().struct_get(ty, 0);
        }
        self.reprs.non_null(f, rep);
    }

    /// The capture at `index` of the code that runs.
    fn capture_of(&self, index: u32) -> Capture {
        let func = self.code.func.expect("a capture in a function");
        *(self.program_func(func).role.captures().get(index as usize))
            .expect("a capture of the code")
    }

    /// Pushes the field of the capture at `index` of the code that runs,
    /// which is a value or a cell.
    fn capture_field(&self, f: &mut FuncState, index: u32) {
        let (env, ty, first) = self.code.env.expect("the value of the code");
        f.ins().local_get(env).struct_get(ty, first + index);
    }

    /// Pops the flag of a name, and raises the error of `check` when it is
    /// 0.
    fn raise_if_undefined(&mut self, f: &mut FuncState, check: &Check) {
        f.ins().i32_eqz();
        f.if_(BlockType::Empty);
        self.at(f, check.site, |e, f| match &check.error {
            Undefined::Local(text) => {
                let message = Message::new(Class::UnboundLocalError, text);
                e.reprs.raise(&mut e.m, f, &message);
            }
            Undefined::Hinted(error) => {
                e.expr(f, &error.text);
                match &error.hint {
                    Some(hint) => e.expr(f, hint),
                    None => _ = f.ins().ref_null(STRUCT),
                }
                e.reprs.raise_hinted(&mut e.m, f, error.class);
            }
        });
        f.end();
    }

    /// Emits the code of `emit` as code that runs at `site`. An exception
    /// gets the frame of the site, and so does a trap, which wasmtime gives
    /// when the program runs out of memory.
    fn at(&mut self, f: &mut FuncState, site: Site, emit: impl FnOnce(&mut Self, &mut FuncState)) {
        // An exception of a function without a frame has the site of the
        // call of the function.
        let Some(local) = self.code.site else {
            emit(self, f);
            return;
        };
        let site = match site {
            Site::At(site) => site,
            // The site of the frame stays as it is.
            Site::Never => {
                emit(self, f);
                return;
            }
            Site::Caller => panic!("the site of the caller in a function with a frame"),
        };
        f.ins().i32_const(site_index(site)).local_set(local);
        let start = f.position();
        emit(self, f);
        f.mark(start, site);
    }

    /// Pops a value of `rep` into `cell`, a cell of a variable of `rep`.
    fn store_in_cell(&self, f: &mut FuncState, cell: LocalIdx, rep: Rep) {
        let value = f.temp(self.reprs.local_type(rep).expect("a variable has a value"));
        f.ins().local_set(value);
        self.set_cell(f, cell, rep, value);
        f.free(value);
    }

    /// Stores the value of the local `value` in `cell`, a cell of a variable
    /// of `rep`, which then has a value.
    fn set_cell(&self, f: &mut FuncState, cell: LocalIdx, rep: Rep, value: LocalIdx) {
        let ty = self.reprs.cell_type(rep);
        f.ins()
            .local_get(cell)
            .local_get(value)
            .struct_set(ty, 0)
            .local_get(cell)
            .i32_const(1)
            .struct_set(ty, 1);
    }

    /// Pushes an `i32` that is not 0 when `binding` has a value. The flag of
    /// a local is 1.
    fn bound(&self, f: &mut FuncState, binding: Binding) {
        let global = match binding {
            Binding::Local(var) => {
                match self.local_slots(var).defined {
                    Some(defined) => f.ins().local_get(defined),
                    // A parameter has a value from the start.
                    None => f.ins().i32_const(1),
                };
                return;
            }
            // A cell tells whether its variable has a value, and a capture
            // without one has a value.
            Binding::Capture(index) => {
                let capture = self.capture_of(index);
                if capture.cell {
                    self.capture_field(f, index);
                    f.ins().struct_get(self.reprs.cell_type(capture.rep), 1);
                } else {
                    f.ins().i32_const(1);
                }
                return;
            }
            Binding::Global(var) => self.global_slots(var).defined.expect("a flagged global"),
            Binding::Func(func) => self.defined(func),
            Binding::Import(id) => self.import_slot(id),
            Binding::Class(id) => self.class_slot(id),
        };
        f.ins().global_get(global);
    }

    /// Raises `RecursionError` when a call has no room for one more frame.
    fn check_recursion(&mut self, f: &mut FuncState) {
        self.reprs.call_fits(f);
        self.raise_if_zero(f, &RECURSION_ERROR);
    }

    /// Pops an `i32`, and raises an exception with `message` when it is 0.
    fn raise_if_zero(&mut self, f: &mut FuncState, message: &Message) {
        f.ins().i32_eqz();
        f.if_(BlockType::Empty);
        self.reprs.raise(&mut self.m, f, message);
        f.end();
    }

    /// Pushes the value of `expr`, or the values of the tuple that a call
    /// gives in the form it returns, when `expr` calls a function with
    /// [`FuncCode::spread`].
    fn values(&mut self, f: &mut FuncState, expr: &Expr) -> Option<&'a Spread> {
        let Expr::Call {
            func,
            args,
            order,
            site,
            check,
            ..
        } = expr
        else {
            self.expr(f, expr);
            return None;
        };
        self.call_values(f, *func, (args, order.as_deref()), *site, check.as_ref());
        self.program_func(*func).spread.as_ref()
    }

    /// Pushes the values of `value`, a new tuple of the class of `form`, in
    /// the form `form`, as a function with [`FuncCode::spread`] gives
    /// them and [`Stmt::Spread`] takes them. The value gives each field
    /// that `form` spreads as a new tuple or a call of a function that
    /// spreads it.
    fn push(&mut self, f: &mut FuncState, value: &Expr, form: &Spread) {
        match value {
            Expr::New { fields, .. } => {
                for (field, sub) in fields.iter().zip(&form.fields) {
                    match sub {
                        Some(sub) => self.push(f, field, sub),
                        None => self.expr(f, field),
                    }
                }
            }
            Expr::Call { .. } => {
                let from = self.values(f, value).expect("a call that spreads");
                if from != form {
                    self.reshape(f, from, Some(form));
                }
            }
            _ => unreachable!("a new tuple"),
        }
    }

    /// Pops the values of a tuple in the form `from` and pushes them in the
    /// form `to`, a form of the same class that spreads no field that
    /// `from` keeps whole, or the tuple itself when `to` is `None`.
    fn reshape(&mut self, f: &mut FuncState, from: &Spread, to: Option<&Spread>) {
        let locals: Vec<(Rep, LocalIdx)> = (from.leaves(&self.program.classes).into_iter())
            .map(|rep| (rep, f.temp(self.reprs.local_type(rep).expect("a value"))))
            .collect();
        for (_, local) in locals.iter().rev() {
            f.ins().local_set(*local);
        }
        self.rebuild(f, from, to, &mut locals.iter().copied());
        for (_, local) in locals {
            f.free(local);
        }
    }

    /// Pushes the values of a tuple in the form `from`, which `locals`
    /// holds, in the form `to`, or the tuple itself when `to` is `None`.
    fn rebuild(
        &mut self,
        f: &mut FuncState,
        from: &Spread,
        to: Option<&Spread>,
        locals: &mut impl Iterator<Item = (Rep, LocalIdx)>,
    ) {
        let program = self.program;
        let declared = &program
            .classes
            .get(from.class.index())
            .expect("a class")
            .fields;
        let mut fields = |this: &mut Self, f: &mut FuncState| {
            for (i, (field, sub)) in declared.iter().zip(&from.fields).enumerate() {
                if field.rep == Rep::None {
                    continue;
                }
                let wanted = to.and_then(|to| to.fields.get(i).expect("a field").as_ref());
                match sub {
                    Some(sub) => this.rebuild(f, sub, wanted, locals),
                    None => {
                        debug_assert!(wanted.is_none(), "a form that spreads more");
                        let (rep, local) = locals.next().expect("a value for each field");
                        this.reprs.load(f, rep, local);
                    }
                }
            }
        };
        match to {
            Some(_) => fields(self, f),
            None => self.object(f, from.class, fields),
        }
    }

    /// Pushes a new object of `class`, with the values of its fields that
    /// `fields` pushes after the id of the class.
    fn object(
        &mut self,
        f: &mut FuncState,
        class: ClassId,
        fields: impl FnOnce(&mut Self, &mut FuncState),
    ) {
        self.reprs.push_class_id(f, class);
        fields(self, f);
        self.reprs.new_object(f, class);
    }

    /// The call of `func`, which leaves the values that it returns.
    fn call_values(
        &mut self,
        f: &mut FuncState,
        func: FuncId,
        (args, order): (&[Expr], Option<&[u32]>),
        site: Site,
        check: Option<&Check>,
    ) {
        if let Some(check) = check {
            self.bound(f, Binding::Func(func));
            self.raise_if_undefined(f, check);
        }
        if let Some(order) = order {
            // The program evaluates the arguments in the order of the call.
            let mut values = Vec::new();
            for arg in args {
                self.expr(f, arg);
                let rep = arg.rep();
                let local = f.temp(self.reprs.local_type(rep).expect("an argument has a value"));
                f.ins().local_set(local);
                values.push((rep, local));
            }
            for arg in order {
                let (rep, local) = *values.get(*arg as usize).expect("an argument of the call");
                self.reprs.load(f, rep, local);
            }
            for (_, local) in values {
                f.free(local);
            }
        } else {
            for arg in args {
                self.expr(f, arg);
            }
        }
        self.invoke(f, func, site);
    }

    /// The call of `func` on the arguments that the stack holds.
    fn invoke(&mut self, f: &mut FuncState, func: FuncId, site: Site) {
        let index = self.func_slots(func).index;
        // A function with a frame tests the limit of the recursion at its
        // entry, and the exception goes to the site of the call.
        self.at(f, site, |_, f| {
            f.ins().call(index);
        });
    }

    /// The call of the value of `callee` with `args`, through the code that
    /// the value holds, which takes the value before the arguments.
    fn call_value(
        &mut self,
        f: &mut FuncState,
        callee: &Expr,
        args: &[Expr],
        (site, limit): (Site, Site),
    ) {
        let Rep::Func(ty) = callee.rep() else {
            unreachable!("a call of a value that is not a function");
        };
        self.expr(f, callee);
        let value = f.temp(
            self.reprs
                .local_type(callee.rep())
                .expect("a function has a value"),
        );
        f.ins().local_tee(value);
        for arg in args {
            self.expr(f, arg);
        }
        f.ins()
            .local_get(value)
            .struct_get(self.reprs.func_value(ty), 0);
        f.free(value);
        let code = self.reprs.func_code(ty);
        // The entry of the function tests the limit of the recursion, and
        // a test here gives the exception the other site.
        if site != limit {
            self.at(f, limit, |e, f| {
                e.check_recursion(f);
            });
        }
        self.at(f, site, |_, f| {
            f.ins().call_ref(code);
        });
    }

    /// The global that is not 0 once the `def` of `func` has run.
    fn defined(&self, func: FuncId) -> GlobalIdx {
        self.func_slots(func)
            .defined
            .expect("a function that a def binds")
    }

    fn global_slots(&self, var: VarId) -> &Slots<GlobalIdx> {
        self.vars
            .get(var.index())
            .expect("a variable of the module")
    }

    fn local_slots(&self, var: VarId) -> &Slots<LocalIdx> {
        self.code
            .vars
            .get(var.index())
            .expect("a variable of the function")
    }

    fn var(&self, place: Place) -> &Var {
        match place {
            Place::Global(var) => self.program.vars.get(var.index()),
            Place::Local(var) => {
                let func = self.code.func.expect("a local in a function");
                self.program_func(func).vars.get(var.index())
            }
        }
        .expect("a variable of the program")
    }

    fn func_slots(&self, func: FuncId) -> &FuncSlots {
        self.funcs
            .get(func.index())
            .expect("a function of the program")
    }

    fn import_slot(&self, id: ImportId) -> GlobalIdx {
        *self
            .imports
            .get(id.index())
            .expect("an import of the program")
    }

    fn class_slot(&self, id: ClassId) -> GlobalIdx {
        *self
            .classes
            .get(id.index())
            .expect("a class of the program")
    }

    /// The function that a call of `func` runs, which is the one that
    /// `func` names as its alias, when it has one.
    fn program_func(&self, func: FuncId) -> &'a FuncCode {
        let program = self.program;
        let get = |func: FuncId| {
            program
                .funcs
                .get(func.index())
                .expect("a function of the program")
        };
        let found = match get(func) {
            Func::Alias(target) => get(*target),
            code => code,
        };
        found.code().expect("a function with code of its own")
    }

    /// Pushes the value of `expr`, and nothing when its rep is `None`.
    fn expr(&mut self, f: &mut FuncState, expr: &Expr) {
        match expr {
            Expr::Str(s) => self.reprs.str_literal(&mut self.m, f, s),
            Expr::Int(value) => self.reprs.int_literal(f, *value),
            Expr::Float(value) => self.reprs.float_literal(f, *value),
            Expr::Bool(value) => self.reprs.bool_literal(f, *value),
            Expr::HasBinding(binding) | Expr::BindingPlace(binding) => self.bound(f, *binding),
            Expr::BoundGlobals(module) => match self.orders.get(module) {
                Some(order) => _ = f.ins().global_get(order.count.unwrap_or(order.last)),
                None => _ = f.ins().i32_const(0),
            },
            Expr::None => {}
            Expr::NotImplemented => self.reprs.not_implemented(&mut self.m, f),
            Expr::Widen { value, rep } => {
                self.expr(f, value);
                self.reprs.widen(&mut self.m, f, value.rep(), *rep);
            }
            Expr::Narrow { value, rep } => {
                self.expr(f, value);
                self.reprs.narrow(&mut self.m, f, value.rep(), *rep);
            }
            Expr::IsNone(value) => {
                self.expr(f, value);
                self.reprs.is_none(f, value.rep());
            }
            Expr::IsBound(value) => {
                self.expr(f, value);
                self.reprs.is_bound(&mut self.m, f);
            }
            Expr::IsBuiltinMethod(value) => {
                self.expr(f, value);
                self.reprs.is_builtin_method(&mut self.m, f);
            }
            Expr::BoundObject(value) => {
                self.expr(f, value);
                self.reprs.bound_object(&mut self.m, f);
            }
            Expr::Unwrap(value) => {
                self.expr(f, value);
                self.reprs.unwrap(&mut self.m, f);
            }
            Expr::Is(left, right) => {
                self.expr(f, left);
                self.expr(f, right);
                f.ins().ref_eq();
            }
            Expr::Load { place, rep, check } => self.load(f, *place, *rep, check.as_ref()),
            Expr::SeenTuple {
                value, func, site, ..
            } => {
                self.expr(f, value);
                self.invoke(f, *func, *site);
            }
            Expr::Call { .. } => {
                if let Some(form) = self.values(f, expr) {
                    self.reshape(f, form, None);
                }
            }
            Expr::BoolAsInt(operand) => {
                self.expr(f, operand);
                self.reprs.bool_as_int(f);
            }
            Expr::CallValue {
                callee,
                args,
                site,
                limit,
                ..
            } => self.call_value(f, callee, args, (*site, *limit)),
            Expr::Closure {
                func,
                ty,
                captures: Some(captures),
                defaults,
            } => {
                let index = self.func_slots(*func).index;
                self.m.declare_func(index);
                f.ins().ref_func(index);
                if self.reprs.func_identity() {
                    f.ins().i32_const(0);
                }
                for value in defaults {
                    self.expr(f, value);
                }
                for capture in captures {
                    match capture {
                        Captured::Value(value) => self.expr(f, value),
                        Captured::Cell(Place::Local(var)) => {
                            let cell = self.local_slots(*var).cell.expect("a variable in a cell");
                            f.ins().local_get(cell);
                        }
                        Captured::Cell(Place::Global(var)) => {
                            let cell = self.global_slots(*var).cell.expect("a variable in a cell");
                            f.ins().global_get(cell);
                        }
                        Captured::Outer(index) => self.capture_field(f, *index),
                    }
                }
                let ty = match self.closure_of(*func) {
                    Some(closure) => self.reprs.closure_type(closure),
                    None => self.reprs.func_value(*ty),
                };
                f.ins().struct_new(ty);
            }
            Expr::Capture { index, rep, check } => {
                self.capture(f, *index, *rep, check.as_ref());
            }
            Expr::FuncDefault {
                value, ty, index, ..
            } => {
                self.expr(f, value);
                let field = self.reprs.first_default() + index;
                f.ins().struct_get(self.reprs.func_value(*ty), field);
            }
            Expr::Closure {
                func,
                ty,
                captures: None,
                ..
            } => {
                let global = match self.values.get(func) {
                    Some(global) => *global,
                    None => {
                        let index = self.func_slots(*func).index;
                        let ty = self.reprs.func_value(*ty);
                        let global = self.m.func_global(ty, index, self.reprs.func_identity());
                        self.values.insert(*func, global);
                        global
                    }
                };
                f.ins().global_get(global);
            }
            Expr::Arith {
                op,
                left,
                right,
                site,
            } => {
                self.expr(f, left);
                self.expr(f, right);
                self.at(f, *site, |e, f| e.reprs.int_arith(&mut e.m, f, *op));
            }
            Expr::IntegerArith {
                op,
                slow,
                left,
                right,
                rep: _,
                site,
            } => {
                self.expr(f, left);
                self.expr(f, right);
                let slow = self.func_slots(*slow).index;
                self.at(f, *site, |e, f| {
                    e.reprs.integer_arith(&mut e.m, f, *op, slow);
                });
            }
            Expr::Bits {
                op,
                left,
                right,
                rep: _,
            } => {
                self.expr(f, left);
                self.expr(f, right);
                self.reprs.int_bits(f, *op);
            }
            Expr::IntAsFloat(operand) => {
                self.expr(f, operand);
                self.reprs.int_as_float(f);
            }
            Expr::FloatArith { op, left, right } => {
                self.expr(f, left);
                self.expr(f, right);
                self.reprs.float_arith(f, *op);
            }
            Expr::FloatNeg(operand) => {
                self.expr(f, operand);
                self.reprs.float_neg(f);
            }
            Expr::FloatAsInt(operand) => {
                self.expr(f, operand);
                self.reprs.float_as_int(f);
            }
            Expr::FloatAbs(operand) => {
                self.expr(f, operand);
                self.reprs.float_abs(f);
            }
            Expr::FloatRoundDigits {
                operand,
                digits,
                site,
            } => {
                self.expr(f, operand);
                self.expr(f, digits);
                self.at(f, *site, |e, f| e.reprs.float_round_digits(&mut e.m, f));
            }
            Expr::FloatRound(operand) => {
                self.expr(f, operand);
                self.reprs.float_round(f);
            }
            Expr::After {
                binding,
                check,
                value,
            } => {
                self.bound(f, *binding);
                self.raise_if_undefined(f, check);
                self.expr(f, value);
            }
            Expr::NotNone { value, text, site } => {
                self.expr(f, value);
                let message = Message::new(Class::AttributeError, text);
                self.check_value(f, value.rep(), *site, &message, |_, f| {
                    f.ins().ref_is_null();
                });
            }
            Expr::Expect {
                value,
                rep,
                text,
                site,
            } => {
                self.expr(f, value);
                let from = value.rep();
                let message = Message::new(Class::Limit, text);
                self.check_value(f, from, *site, &message, |e, f| {
                    e.reprs.has(&mut e.m, f, from, *rep);
                    f.ins().i32_eqz();
                });
                self.reprs.narrow(&mut self.m, f, from, *rep);
            }
            Expr::MathCall {
                func,
                operand,
                site,
            } => {
                self.expr(f, operand);
                self.at(f, *site, |e, f| e.reprs.math_call(&mut e.m, f, *func));
            }
            Expr::Math2Call { func, x, y, site } => {
                self.expr(f, x);
                self.expr(f, y);
                self.at(f, *site, |e, f| e.reprs.math2_call(&mut e.m, f, *func));
            }
            Expr::Fma { x, y, z, site } => {
                self.expr(f, x);
                self.expr(f, y);
                self.expr(f, z);
                match site {
                    Site::Never => self.reprs.c_fma(&mut self.m, f),
                    Site::At(_) | Site::Caller => {
                        self.at(f, *site, |e, f| e.reprs.fma(&mut e.m, f));
                    }
                }
            }
            Expr::Float2Call { func, x, y } => {
                self.expr(f, x);
                self.expr(f, y);
                self.reprs.float2_call(&mut self.m, f, *func);
            }
            Expr::Ldexp { x, i, site } => {
                self.expr(f, x);
                self.expr(f, i);
                self.at(f, *site, |e, f| e.reprs.ldexp(&mut e.m, f));
            }
            Expr::MulMod { a, b, m } => {
                self.expr(f, a);
                self.expr(f, b);
                self.expr(f, m);
                self.reprs.int_mul_mod(f);
            }
            Expr::IsClose {
                a,
                b,
                tolerances,
                site,
            } => {
                self.expr(f, a);
                self.expr(f, b);
                let val_type = self
                    .reprs
                    .local_type(Rep::Float)
                    .expect("a float has a value");
                let (rel, abs) = (f.temp(val_type), f.temp(val_type));
                self.reprs.float_literal(f, 1e-09);
                f.ins().local_set(rel);
                self.reprs.float_literal(f, 0.0);
                f.ins().local_set(abs);
                for (tolerance, value) in tolerances {
                    self.expr(f, value);
                    f.ins().local_set(match tolerance {
                        Tolerance::Rel => rel,
                        Tolerance::Abs => abs,
                    });
                }
                f.ins().local_get(rel).local_get(abs);
                f.free(rel);
                f.free(abs);
                self.at(f, *site, |e, f| e.reprs.isclose(&mut e.m, f));
            }
            Expr::FloatSqrt { operand, site } => {
                self.expr(f, operand);
                self.at(f, *site, |e, f| e.reprs.float_sqrt(&mut e.m, f));
            }
            Expr::FloatFloor(operand) => {
                self.expr(f, operand);
                self.reprs.float_floor(f);
            }
            Expr::FloatCeil(operand) => {
                self.expr(f, operand);
                self.reprs.float_ceil(f);
            }
            Expr::Div {
                op,
                left,
                right,
                site,
            } => {
                self.expr(f, left);
                self.expr(f, right);
                self.at(f, *site, |e, f| e.reprs.float_div(&mut e.m, f, *op));
            }
            Expr::FloatPow { left, right, site } => {
                self.expr(f, left);
                self.expr(f, right);
                self.at(f, *site, |e, f| e.reprs.float_pow(&mut e.m, f));
            }
            Expr::Concat { left, right, site } => {
                self.expr(f, left);
                self.expr(f, right);
                self.at(f, *site, |e, f| e.reprs.str_concat(f));
            }
            Expr::StrOf { operand, site } => {
                self.expr(f, operand);
                let rep = operand.rep();
                self.at(f, *site, |e, f| e.reprs.str_of(&mut e.m, f, rep));
            }
            Expr::Join { parts, site } => {
                for part in parts {
                    self.expr(f, part);
                }
                self.at(f, *site, |e, f| {
                    for _ in 1..parts.len() {
                        e.reprs.str_concat(f);
                    }
                });
            }
            Expr::Repeat { left, right, site } => {
                self.expr(f, left);
                self.expr(f, right);
                if left.rep() != Rep::Str {
                    let s = f.temp(self.reprs.local_type(Rep::Str).expect("a str has a value"));
                    let n = f.temp(self.reprs.local_type(Rep::Int).expect("an int has a value"));
                    f.ins().local_set(s).local_set(n);
                    self.reprs.load(f, Rep::Str, s);
                    self.reprs.load(f, Rep::Int, n);
                    f.free(s);
                    f.free(n);
                }
                self.at(f, *site, |e, f| e.reprs.str_repeat(&mut e.m, f));
            }
            Expr::UniformRepr { value, site } => {
                self.expr(f, value);
                self.at(f, *site, |e, f| e.reprs.uniform_repr(&mut e.m, f));
            }
            Expr::UniformStr { value, site } => {
                self.expr(f, value);
                self.at(f, *site, |e, f| e.reprs.uniform_str(&mut e.m, f));
            }
            Expr::UniformEq {
                left,
                right,
                eqs,
                site,
            } => {
                self.expr(f, left);
                self.expr(f, right);
                let eqs: Vec<_> = eqs
                    .iter()
                    .map(|(class, func)| (*class, self.func_slots(*func).index))
                    .collect();
                self.at(f, *site, |e, f| e.reprs.uniform_eq(&mut e.m, f, eqs));
            }
            Expr::ExampleOutput => self.reprs.captured(f),
            Expr::ExampleException => self.reprs.captured_exception(f),
            Expr::Target(_) => {
                let target = self.code.target.expect("a target in an update of a field");
                f.ins().local_get(target);
            }
            Expr::Generator(class) => self.push_generator(f, *class),
            Expr::Stop { text, site } => {
                self.expr(f, text);
                self.at(f, *site, |e, f| {
                    e.reprs.raise_text(&mut e.m, f, Class::Limit)
                });
            }
            Expr::WriteErr(text) => {
                self.expr(f, text);
                f.ins().call(self.host.to_stderr);
                self.reprs.str_write(f);
                f.ins().call(self.host.to_stdout);
            }
            Expr::StrNew { len, site } => {
                self.expr(f, len);
                self.at(f, *site, |e, f| e.reprs.str_new(f));
            }
            Expr::ArrayLen(array) => {
                self.expr(f, array);
                self.reprs.array_len(f);
            }
            Expr::ArgsBytes => {
                let args = self.host.args.expect("the arguments in the host");
                f.ins().call(args);
                self.reprs.byte_count(f);
            }
            Expr::ReadStdin(site) => {
                let read = self.host.read_stdin.expect("the input in the host");
                self.at(f, *site, |e, f| {
                    let error = f.temp(ValType::I32);
                    f.ins().call(read).local_tee(error);
                    f.if_(BlockType::Empty);
                    f.ins().local_get(error);
                    e.reprs.raise_os_error(f);
                    f.end();
                    f.free(error);
                });
                self.reprs.byte_count(f);
            }
            Expr::MemoryByte(offset) => {
                self.expr(f, offset);
                self.reprs.memory_byte(f, self.host.free);
            }
            Expr::ArrayNew { array, len, site } => {
                self.expr(f, len);
                let rep = Rep::Array(*array);
                self.at(f, *site, |e, f| e.reprs.array_new(f, rep));
            }
            Expr::ArrayClear {
                array,
                start,
                count,
            } => {
                self.expr(f, array);
                self.expr(f, start);
                self.expr(f, count);
                self.reprs.array_clear(f, array.rep());
            }
            Expr::Item { array, index, rep } => {
                self.expr(f, array);
                self.expr(f, index);
                self.reprs.index_of(f);
                self.reprs.array_item(f, array.rep(), *rep);
            }
            Expr::SetItem {
                array,
                index,
                value,
            } => {
                self.expr(f, array);
                self.expr(f, index);
                self.reprs.index_of(f);
                self.expr(f, value);
                self.reprs.set_array_item(f, array.rep());
            }
            Expr::CopyItems {
                dst,
                at,
                src,
                start,
                count,
            } => {
                self.expr(f, dst);
                self.expr(f, at);
                self.reprs.index_of(f);
                self.expr(f, src);
                self.expr(f, start);
                self.reprs.index_of(f);
                self.expr(f, count);
                self.reprs.index_of(f);
                self.reprs.copy_array_items(f, dst.rep());
            }
            Expr::CodePoint { value, index } => {
                self.expr(f, value);
                self.expr(f, index);
                self.reprs.code_point(f);
            }
            Expr::CaseAt {
                case,
                operand,
                index,
            } => {
                self.expr(f, operand);
                self.expr(f, index);
                self.reprs.case_at(&mut self.m, f, *case);
            }
            Expr::ParseFloat(text) => {
                self.expr(f, text);
                self.reprs.parse_float(&mut self.m, f);
            }
            Expr::FloatDigits { value, mode, n } => {
                self.expr(f, value);
                self.expr(f, mode);
                self.expr(f, n);
                self.reprs.float_digits(&mut self.m, f);
            }
            Expr::Hash(value) => {
                self.expr(f, value);
                self.reprs.hash(&mut self.m, f, value.rep());
            }
            Expr::IsOwnStr(value) => {
                self.expr(f, value);
                self.reprs.is_own_str(f);
            }
            Expr::Identity { object, site } => {
                self.expr(f, object);
                let rep = object.rep();
                self.at(f, *site, |e, f| e.reprs.identity(&mut e.m, f, rep));
            }
            Expr::ClassIdOf(value) => {
                self.expr(f, value);
                dispatch::class_id(f, self.reprs.layout(), value.rep(), false);
            }
            Expr::Plain(value) => {
                self.expr(f, value);
                self.reprs.plain(&mut self.m, f);
            }
            Expr::MachineInt { value, site } => {
                self.expr(f, value);
                if value.rep() == Rep::I32 {
                    f.ins().i64_extend_i32_s();
                }
                self.at(f, *site, |e, f| e.reprs.i64_as_int(f));
            }
            Expr::Machine { op, left, right } => {
                self.expr(f, left);
                self.expr(f, right);
                machine_op(f, *op, left.rep());
            }
            Expr::MachineUnary { op, operand } => {
                self.expr(f, operand);
                match op {
                    MachineUnaryOp::Clz => f.ins().i64_clz(),
                    MachineUnaryOp::Wrap => f.ins().i32_wrap_i64(),
                    MachineUnaryOp::ExtendU => f.ins().i64_extend_i32_u(),
                    MachineUnaryOp::ToFloatS => f.ins().f64_convert_i64_s(),
                    MachineUnaryOp::ToFloatU => f.ins().f64_convert_i64_u(),
                    MachineUnaryOp::TruncS => f.ins().i64_trunc_f64_s(),
                };
            }
            Expr::MachineConst { value, rep } => match rep {
                Rep::I64 => {
                    f.ins().i64_const(*value);
                }
                Rep::I32 => {
                    let value = i32::try_from(*value).expect("a constant of 32 bits");
                    f.ins().i32_const(value);
                }
                _ => unreachable!("a constant of {rep:?}"),
            },
            Expr::MachineOfInt { value, rep } => {
                self.expr(f, value);
                match rep {
                    Rep::I64 => self.reprs.int_as_i64(f),
                    Rep::I32 => self.reprs.int_as_i32(f),
                    _ => unreachable!("an int as {rep:?}"),
                }
            }
            Expr::DecimalValue(operand) => {
                self.expr(f, operand);
                self.reprs.decimal_value(&mut self.m, f);
            }
            Expr::CodePointIs { set, operand } => {
                self.expr(f, operand);
                self.reprs.code_point_is(&mut self.m, f, *set);
            }
            Expr::Index { value, index, site } => {
                self.expr(f, value);
                self.expr(f, index);
                self.at(f, *site, |e, f| e.reprs.str_index(&mut e.m, f));
            }
            Expr::Slice {
                value,
                start,
                stop,
                site,
            } => {
                self.expr(f, value);
                match start {
                    Some(start) => self.expr(f, start),
                    None => self.reprs.int_literal(f, 0),
                }
                match stop {
                    Some(stop) => {
                        self.expr(f, stop);
                        self.reprs.slice_stop(f);
                    }
                    None => self.reprs.slice_to_the_end(f),
                }
                self.at(f, *site, |e, f| e.reprs.str_slice(&mut e.m, f));
            }
            Expr::Len { operand, site } => {
                self.expr(f, operand);
                self.at(f, *site, |e, f| e.reprs.len(f));
            }
            Expr::Truth(operand) => {
                self.expr(f, operand);
                self.reprs.truth(&mut self.m, f, operand.rep());
            }
            Expr::Not(operand) => {
                self.expr(f, operand);
                self.reprs.bool_not(f);
            }
            Expr::Member { class, member } => self.reprs.member(f, *class, *member),
            Expr::ClassId { class, last } => {
                let id = self.reprs.layout().class_id(*class, *last);
                self.reprs.int_literal(f, id);
            }
            Expr::InRepr(object) => {
                self.expr(f, object);
                self.reprs.in_repr(&mut self.m, f);
            }
            Expr::DuringRepr { object, value } => {
                self.expr(f, object);
                let done = self.reprs.begin_during_repr(f);
                self.expr(f, value);
                self.reprs.end_during_repr(f, done);
            }
            Expr::New { class, fields } => self.object(f, *class, |this, f| {
                for field in fields {
                    this.expr(f, field);
                }
            }),
            Expr::Empty(class) => self.reprs.empty_object(f, *class),
            Expr::Caught(class) => {
                let caught = self.code.caught.last().expect("an exception in a handler");
                f.ins().local_get(caught.exception);
                dispatch::cast_class(f, self.reprs.layout(), *class);
            }
            Expr::Unset(rep) => self.reprs.unset(&mut self.m, f, *rep),
            Expr::IsExact { value, class } => {
                self.expr(f, value);
                dispatch::is_exact(f, self.reprs.layout(), *class, value.rep());
            }
            Expr::IsInstance { value, rep, check } => {
                self.expr(f, value);
                if let Some((binding, check)) = check {
                    self.bound(f, *binding);
                    self.raise_if_undefined(f, check);
                }
                let from = value.rep();
                match rep {
                    Some(rep) if *rep != from => {
                        self.reprs.is_instance(&mut self.m, f, from, *rep);
                    }
                    _ => {
                        if from != Rep::None {
                            f.ins().drop();
                        }
                        f.ins().i32_const(i32::from(rep.is_some()));
                    }
                }
            }
            Expr::AsExact { value, class } => {
                self.expr(f, value);
                dispatch::as_exact(f, self.reprs.layout(), *class);
            }
            Expr::Array { array, items } => {
                let local = self.reprs.begin_literal(f, *array, items.len());
                for (i, item) in items.iter().enumerate() {
                    self.reprs.before_item(f, local, i);
                    self.expr(f, item);
                    self.reprs.after_item(f, *array, local);
                }
                self.reprs.end_literal(f, *array, items.len(), local);
            }
            Expr::Field {
                object,
                class,
                field,
                rep,
            } => {
                self.expr(f, object);
                self.reprs.field(f, *class, *field, *rep);
            }
            Expr::Link {
                exception,
                link,
                rep,
            } => {
                self.expr(f, exception);
                let root = self.program.raising.root;
                let layout = self.reprs.layout();
                // A program that sets no cause has no field for the cause
                // or for the flag, and each one keeps its first value.
                if *link != Link::Context && !layout.is_chained() {
                    f.ins().drop();
                    match rep {
                        Rep::ObjectOrNone(class) => {
                            f.ins().ref_null(layout.class(*class).heap_type())
                        }
                        _ => f.ins().i32_const(0),
                    };
                } else {
                    f.ins().struct_get(
                        layout.class(root),
                        layout.header_place(Some(root), (*link).into()),
                    );
                    if let Rep::ObjectOrNone(class) = rep {
                        f.ins().ref_cast(layout.class(*class).heap_type(), true);
                    }
                }
            }
            Expr::HasValue {
                object,
                class,
                field,
            } => {
                self.expr(f, object);
                self.reprs.has_value(f, *class, *field);
            }
            Expr::Logic {
                op,
                left,
                test,
                value,
                right,
            } => self.logic(f, *op, left, (test, value), right),
            Expr::LogicLeft(rep) => {
                if let Some(local) = self.code.logic {
                    self.reprs.load(f, *rep, local);
                }
            }
            Expr::Block { stmts, value } => {
                self.body(f, stmts);
                self.expr(f, value);
            }
            Expr::IfElse { cond, then, else_ } => {
                self.expr(f, cond);
                let ty = self.reprs.value_type(then.rep());
                f.if_(ty.map_or(BlockType::Empty, BlockType::Result));
                self.expr(f, then);
                f.else_();
                self.expr(f, else_);
                f.end();
            }
            Expr::Compare(first, rest) => self.compare(f, first, rest),
            Expr::Chain { first, links } => self.chain(f, first, links),
            Expr::ChainLeft(_) => {
                let (left, _) = self.code.chain.expect("a test of a chain");
                f.ins().local_get(left);
            }
            Expr::ChainRight(_) => {
                let (_, right) = self.code.chain.expect("a test of a chain");
                f.ins().local_get(right);
            }
            Expr::MinMax { op, first, rest } => self.min_max(f, *op, first, rest),
            Expr::Write { value, site } => self.write(f, value, *site),
            Expr::Flush(site) => self.at(f, *site, |e, f| {
                let error = f.temp(ValType::I32);
                f.ins().call(e.host.flush).local_tee(error);
                f.if_(BlockType::Empty);
                f.ins().local_get(error);
                e.reprs.raise_os_error(f);
                f.end();
                f.free(error);
            }),
        }
    }

    fn min_max(&mut self, f: &mut FuncState, op: MinMaxOp, first: &Expr, rest: &[Expr]) {
        let rep = first.rep();
        let ty = self.reprs.local_type(rep).expect("a value of min or max");
        let result = f.temp(ty);
        let value = f.temp(ty);
        self.expr(f, first);
        f.ins().local_set(result);
        for arg in rest {
            self.expr(f, arg);
            f.ins().local_set(value);
            self.reprs.load(f, rep, value);
            self.reprs.load(f, rep, result);
            let cmp = match op {
                MinMaxOp::Min => CmpOp::Lt,
                MinMaxOp::Max => CmpOp::Gt,
            };
            self.reprs.compare(&mut self.m, f, rep, cmp);
            f.if_(BlockType::Empty);
            f.ins().local_get(value).local_set(result);
            f.end();
        }
        self.reprs.load(f, rep, result);
        f.free(value);
        f.free(result);
    }

    /// The left operand goes to a local, which gives both its truth and,
    /// when the truth decides the result, the result.
    fn logic(
        &mut self,
        f: &mut FuncState,
        op: LogicOp,
        left: &Expr,
        (test, value): (&Expr, &Expr),
        right: &Expr,
    ) {
        let local = self.reprs.local_type(left.rep()).map(|ty| f.temp(ty));
        self.expr(f, left);
        if let Some(local) = local {
            f.ins().local_set(local);
        }
        let outer = self.code.logic;
        self.code.logic = local;
        self.expr(f, test);
        let rep = value.rep();
        f.if_(
            self.reprs
                .value_type(rep)
                .map_or(BlockType::Empty, BlockType::Result),
        );
        let (then, else_) = match op {
            LogicOp::And => (right, value),
            LogicOp::Or => (value, right),
        };
        self.expr(f, then);
        f.else_();
        self.expr(f, else_);
        f.end();
        self.code.logic = outer;
        if let Some(local) = local {
            f.free(local);
        }
    }

    /// A chain stops at the first comparison that is false, and the operands
    /// after it are not evaluated.
    fn compare(&mut self, f: &mut FuncState, first: &Expr, rest: &[(CmpOp, Expr)]) {
        let Some(((last_op, last), init)) = rest.split_last() else {
            unreachable!("a comparison without operators");
        };
        let rep = first.rep();
        let result = f.block(BlockType::Result(
            self.reprs
                .local_type(Rep::Bool)
                .expect("a bool has a value"),
        ));
        self.expr(f, first);
        if !init.is_empty() {
            let right = f.temp(self.reprs.local_type(rep).expect("an operand has a value"));
            for (op, operand) in init {
                self.expr(f, operand);
                f.ins().local_set(right);
                self.reprs.load(f, rep, right);
                self.reprs.compare(&mut self.m, f, rep, *op);
                f.ins().i32_eqz();
                f.if_(BlockType::Empty);
                self.reprs.bool_literal(f, false);
                f.br(result);
                f.end();
                self.reprs.load(f, rep, right);
            }
            f.free(right);
        }
        self.expr(f, last);
        self.reprs.compare(&mut self.m, f, rep, *last_op);
        f.end();
    }

    /// Each operand goes to a local, which the test of its link reads on
    /// the right and the test of the next link reads on the left.
    fn chain(&mut self, f: &mut FuncState, first: &Expr, links: &[(Expr, Expr)]) {
        let bool = self
            .reprs
            .local_type(Rep::Bool)
            .expect("a bool has a value");
        let local = |e: &Self, f: &mut FuncState, rep: Rep| {
            f.temp(e.reprs.local_type(rep).expect("an operand has a value"))
        };
        let result = f.block(BlockType::Result(bool));
        let mut left = local(self, f, first.rep());
        self.expr(f, first);
        f.ins().local_set(left);
        let outer = self.code.chain;
        for (i, (operand, test)) in links.iter().enumerate() {
            let right = local(self, f, operand.rep());
            self.expr(f, operand);
            f.ins().local_set(right);
            self.code.chain = Some((left, right));
            self.expr(f, test);
            self.code.chain = outer;
            if i + 1 < links.len() {
                f.ins().i32_eqz();
                f.if_(BlockType::Empty);
                self.reprs.bool_literal(f, false);
                f.br(result);
                f.end();
            }
            f.free(left);
            left = right;
        }
        f.free(left);
        f.end();
    }

    /// Keeps the value of `rep` on the stack, and raises `message` at
    /// `site` when `fails` pushes `true` for the value.
    fn check_value(
        &mut self,
        f: &mut FuncState,
        rep: Rep,
        site: Site,
        message: &Message,
        fails: impl FnOnce(&mut Self, &mut FuncState),
    ) {
        let ty = self.reprs.local_type(rep).expect("a checked value");
        let local = f.temp(ty);
        f.ins().local_tee(local);
        fails(self, f);
        f.if_(BlockType::Empty);
        self.at(f, site, |e, f| e.reprs.raise(&mut e.m, f, message));
        f.end();
        f.ins().local_get(local);
        f.free(local);
    }

    /// Writes `value`, as [`Expr::Write`] says.
    fn write(&mut self, f: &mut FuncState, value: &Expr, site: Site) {
        self.expr(f, value);
        let rep = value.rep();
        // The write of an object calls the `str` of its class.
        if matches!(
            rep,
            Rep::Uniform | Rep::Integer | Rep::Object(_) | Rep::ObjectOrNone(_)
        ) {
            self.at(f, site, |e, f| e.reprs.write(&mut e.m, f, rep));
        } else {
            self.reprs.write(&mut self.m, f, rep);
        }
        self.raise_write_error(f, site);
    }

    /// Raises the `OSError` of a write that failed, at `site`.
    fn raise_write_error(&mut self, f: &mut FuncState, site: Site) {
        self.at(f, site, |e, f| {
            f.ins().global_get(e.host.error);
            f.if_(BlockType::Empty);
            f.ins()
                .global_get(e.host.error)
                .i32_const(0)
                .global_set(e.host.error);
            e.reprs.raise_os_error(f);
            f.end();
        });
    }
}

/// The modules with an ordered global that loses its value in the program.
fn unbinds_ordered(program: &Program) -> BTreeSet<ModuleId> {
    let modules = RefCell::new(BTreeSet::new());
    // The search has to see every statement, so no statement ends it.
    let visit = |stmt: &Stmt| {
        if let Stmt::UnbindAfter {
            place: Place::Global(var),
            ..
        }
        | Stmt::Unbind(Place::Global(var)) = stmt
        {
            let var = program.vars.get(var.index());
            (modules.borrow_mut()).extend(var.and_then(|var| var.ordered));
        }
        false
    };
    let bodies = ((program.funcs.iter().filter_map(Func::code)).map(|func| &func.body))
        .chain([&program.body])
        .chain(&program.tests);
    for body in bodies {
        any_stmt(body, &visit);
    }
    modules.into_inner()
}

/// Returns `true` if `pred` accepts a statement of `body`, directly or in a
/// nested body, `false` otherwise.
fn any_stmt(body: &[Stmt], pred: &impl Fn(&Stmt) -> bool) -> bool {
    body.iter()
        .any(|stmt| pred(stmt) || stmt.bodies().into_iter().any(|body| any_stmt(body, pred)))
}

/// The rep of each variable of `vars` that lives in a cell.
fn cell_reps(vars: &[Var]) -> impl Iterator<Item = Rep> {
    vars.iter()
        .filter(|var| var.cell.is_some())
        .map(|var| var.rep)
}

fn binding(place: Place) -> Binding {
    match place {
        Place::Global(var) => Binding::Global(var),
        Place::Local(var) => Binding::Local(var),
    }
}

fn site_index(site: SiteId) -> i32 {
    i32::try_from(site.index()).expect("fewer than 2^31 sites")
}

/// Pops two machine integers of `rep` and pushes the result of `op`.
fn machine_op(f: &mut FuncState, op: MachineOp, rep: Rep) {
    let mut ins = f.ins();
    match (op, rep) {
        (MachineOp::Add, Rep::I64) => ins.i64_add(),
        (MachineOp::Sub, Rep::I64) => ins.i64_sub(),
        (MachineOp::Mul, Rep::I64) => ins.i64_mul(),
        (MachineOp::DivS, Rep::I64) => ins.i64_div_s(),
        (MachineOp::DivU, Rep::I64) => ins.i64_div_u(),
        (MachineOp::RemS, Rep::I64) => ins.i64_rem_s(),
        (MachineOp::RemU, Rep::I64) => ins.i64_rem_u(),
        (MachineOp::And, Rep::I64) => ins.i64_and(),
        (MachineOp::Or, Rep::I64) => ins.i64_or(),
        (MachineOp::Xor, Rep::I64) => ins.i64_xor(),
        (MachineOp::Shl, Rep::I64) => ins.i64_shl(),
        (MachineOp::ShrS, Rep::I64) => ins.i64_shr_s(),
        (MachineOp::ShrU, Rep::I64) => ins.i64_shr_u(),
        (MachineOp::Rotl, Rep::I64) => ins.i64_rotl(),
        (MachineOp::Eq, Rep::I64) => ins.i64_eq(),
        (MachineOp::Ne, Rep::I64) => ins.i64_ne(),
        (MachineOp::LtS, Rep::I64) => ins.i64_lt_s(),
        (MachineOp::LtU, Rep::I64) => ins.i64_lt_u(),
        (MachineOp::And, Rep::I32) => ins.i32_and(),
        (MachineOp::Or, Rep::I32) => ins.i32_or(),
        (MachineOp::Shl, Rep::I32) => ins.i32_shl(),
        (MachineOp::ShrS, Rep::I32) => ins.i32_shr_s(),
        (MachineOp::Eq, Rep::I32) => ins.i32_eq(),
        (MachineOp::Ne, Rep::I32) => ins.i32_ne(),
        (MachineOp::LtU, Rep::I32) => ins.i32_lt_u(),
        _ => unreachable!("{op:?} on {rep:?}"),
    };
}
