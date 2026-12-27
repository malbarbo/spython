//! The body of a function with `yield`. A call of the body runs it from the
//! start, or from the `yield` where it stopped. Each `yield` has a number,
//! from 1. To go back to one, the code jumps in each list of statements to
//! the statement with the `yield` inside, down to the `yield` itself, which
//! gives the locals their values back.

use wasm_encoder::{BlockType, StorageType, ValType};

use super::module::{FuncState, Label, LocalIdx, TypeIdx};
use super::{CAUGHT, Caught, Code, Emitter, Slots, any_stmt};
use crate::ir::{
    CellStart, ClassId, Expr, FieldId, FuncCode, FuncId, GeneratorClass, Place, Rep, Stmt, VarId,
};

/// The value of the field `state` while the body runs.
const RUNNING: i32 = -2;

/// The state of the body of a function with `yield`.
pub(super) struct Generator {
    /// The local that holds the generator.
    object: LocalIdx,
    /// The local that holds the struct with the locals that a `yield`
    /// saves, and the type of the struct.
    saved: (LocalIdx, TypeIdx),
    /// The local that holds the number of the `yield` that the code goes
    /// back to, and 0 once the code is there.
    resume: LocalIdx,
    /// The local of each field of the struct.
    fields: Vec<(ValType, LocalIdx)>,
    /// How many `yield`s the emitter wrote.
    yields: u32,
    /// The local that holds the exception that the caller of the body
    /// handles, when a `try` of the body has a `yield`.
    outer: Option<LocalIdx>,
}

/// Returns `true` if `body` has a `yield`, `false` otherwise.
fn has_yield(body: &[Stmt]) -> bool {
    body.iter().any(|stmt| yields_of(stmt) > 0)
}

/// How many `yield`s `body` has.
fn yields_in(body: &[Stmt]) -> u32 {
    body.iter().map(yields_of).sum()
}

/// How many `yield`s `stmt` has.
fn yields_of(stmt: &Stmt) -> u32 {
    let inside: u32 = stmt.bodies().into_iter().map(yields_in).sum();
    match stmt {
        Stmt::Yield { .. } => 1,
        Stmt::If { .. }
        | Stmt::While { .. }
        | Stmt::ForRange { .. }
        | Stmt::Try { .. }
        | Stmt::UnbindAfter { .. } => inside,
        _ => {
            assert_eq!(inside, 0, "a yield where the code cannot go back");
            0
        }
    }
}

impl Emitter<'_> {
    /// Defines `func`, the function `id`, the body of a function with
    /// `yield`.
    pub(super) fn generator_body(&mut self, id: FuncId, func: &FuncCode) {
        let class = self.generator_class();
        let ty = self.reprs.layout().class(class.class);
        // The value of the code and the generator.
        let mut f = FuncState::new(2);
        let site = f.local(ValType::I32);
        let object = f.local(ty.ref_to(true));
        let frame_type = self.m.reserve_struct();
        let frame = f.local(frame_type.ref_to(true));
        let resume = f.local(ValType::I32);
        let env = self.env(&mut f, id, func);
        let mut vars = Vec::new();
        for var in &func.vars {
            let ty = self.reprs.local_type(var.rep);
            let value = f.local(ty.expect("a variable has a value"));
            let cell = (var.cell).map(|_| f.local(self.reprs.cell_type(var.rep).ref_to(true)));
            vars.push(Slots {
                value,
                cell,
                defined: var.flagged.then(|| f.local(ValType::I32)),
            });
        }
        let try_ = any_stmt(&func.body, &|stmt| {
            matches!(stmt, Stmt::Try { .. }) && yields_of(stmt) > 0
        });
        let outer = try_.then(|| f.local(CAUGHT));
        self.code = Code {
            vars,
            env,
            generator: Some(Generator {
                object,
                saved: (frame, frame_type),
                resume,
                fields: Vec::new(),
                yields: 0,
                outer,
            }),
            ..Code::new(Some(id), Some(site))
        };
        self.check_recursion(&mut f);
        self.reprs.enter(&mut f);
        self.reprs.begin(&mut f);
        if let Some(outer) = outer {
            self.reprs.handled(&mut f);
            f.ins().local_set(outer);
        }
        self.start_params(&mut f, func);
        let param = f.param(1);
        let (state, saved) = (
            self.generator_slot(class.state),
            self.generator_slot(class.frame),
        );
        f.ins()
            .local_get(param)
            .local_tee(object)
            .struct_get(ty, state)
            .local_tee(resume);
        f.if_(BlockType::Empty);
        f.ins()
            .local_get(object)
            .struct_get(ty, saved)
            .ref_cast(frame_type.heap_type(), false)
            .local_set(frame);
        f.else_();
        f.ins()
            .local_get(object)
            .struct_new_default(frame_type)
            .local_tee(frame)
            .struct_set(ty, saved);
        self.start_vars(&mut f, func);
        f.end();
        f.ins()
            .local_get(object)
            .i32_const(RUNNING)
            .struct_set(ty, state);
        self.body(&mut f, &func.body);
        self.reprs.end_function(&mut f, site);
        let generator = (self.code.generator.take()).expect("the state of the body");
        let fields: Vec<_> = (generator.fields.iter())
            .map(|(ty, _)| (StorageType::Val(*ty), true))
            .collect();
        self.m.define_struct(frame_type, &fields);
        let index = self.func_slots(id).index;
        self.m.define_frame(index, f, &[]);
    }

    /// Gives each parameter its value from the value of the code, in each
    /// call of the body. A `yield` gives the ones that may change their
    /// later values back.
    fn start_params(&mut self, f: &mut FuncState, func: &FuncCode) {
        let params = func.params as usize;
        let first = func.role.captures().len() - params;
        for i in 0..params {
            let index = u32::try_from(first + i).expect("fewer than 2^32 captures");
            self.capture_field(f, index);
            let slots = self.code.vars.get(i).expect("a parameter of the body");
            f.ins().local_set(slots.value);
        }
    }

    /// Makes the cells of the body, and marks the parameters as defined.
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

    /// Pushes the generator whose body runs, an object of `class`.
    pub(super) fn push_generator(&self, f: &mut FuncState, class: ClassId) {
        let generator = self.generator().expect("the body of a generator");
        let ty = self.reprs.layout().class(class);
        f.ins()
            .local_get(generator.object)
            .ref_cast(ty.heap_type(), false);
    }

    /// The class of the generators.
    fn generator_class(&self) -> GeneratorClass {
        self.program.generator.expect("the class of the generators")
    }

    /// The field of the struct of a generator that holds `field` of its
    /// class.
    fn generator_slot(&self, field: FieldId) -> u32 {
        let class = self.generator_class().class;
        (self.reprs.layout().slot(class, field)).expect("a field with a value")
    }

    /// The state of the body that the emitter is in, and `None` in another
    /// function.
    fn generator(&self) -> Option<&Generator> {
        self.code.generator.as_ref()
    }

    /// Returns `true` if one of `bodies` has a `yield`, which the code may
    /// go back to, `false` otherwise.
    pub(super) fn resumes(&self, bodies: &[&[Stmt]]) -> bool {
        self.generator().is_some() && bodies.iter().any(|body| has_yield(body))
    }

    /// Saves the locals, gives `value` and returns. The call that goes back
    /// to the `yield` starts after the return. No exit of a statement around
    /// the `yield` runs, since the statement goes on in the next call. While
    /// the generator is stopped in a handler, the handled exception is the
    /// one of the caller.
    pub(super) fn yield_(&mut self, f: &mut FuncState, value: &Expr, saved: &[VarId]) {
        let generator = (self.code.generator.as_mut()).expect("a yield in a generator");
        generator.yields += 1;
        let number = i32::try_from(generator.yields).expect("fewer than 2^31 yields");
        let (object, resume) = (generator.object, generator.resume);
        let (frame, frame_type) = generator.saved;
        let temps = f.used_temps().to_vec();
        let mut locals = self.saved_locals(saved);
        locals.extend(temps);
        let generator = (self.code.generator.as_mut()).expect("a yield in a generator");
        let saved: Vec<(LocalIdx, u32)> = (locals.into_iter())
            .map(|(ty, local)| {
                let known = (generator.fields.iter()).position(|(_, other)| *other == local);
                let field = known.unwrap_or_else(|| {
                    generator.fields.push((ty, local));
                    generator.fields.len() - 1
                });
                (local, u32::try_from(field).expect("fewer than 2^32 fields"))
            })
            .collect();
        let class = self.generator_class();
        let ty = self.reprs.layout().class(class.class);
        let (item, state) = (
            self.generator_slot(class.item),
            self.generator_slot(class.state),
        );
        let resumed = f.block(BlockType::Empty);
        f.ins().local_get(resume);
        f.br_if(resumed);
        debug_assert_eq!(value.rep(), Rep::Uniform, "the item of a generator");
        f.ins().local_get(object);
        self.expr(f, value);
        f.ins().struct_set(ty, item);
        for (local, field) in &saved {
            f.ins()
                .local_get(frame)
                .local_get(*local)
                .struct_set(frame_type, *field);
        }
        let caught = self.code.caught.last().map(|caught| caught.exception);
        if caught.is_some() {
            f.ins().local_get(self.outer());
            self.reprs.set_handled(f);
        }
        f.ins()
            .local_get(object)
            .i32_const(number)
            .struct_set(ty, state)
            .i32_const(1);
        self.return_(f);
        f.end();
        for (local, field) in &saved {
            f.ins()
                .local_get(frame)
                .struct_get(frame_type, *field)
                .local_set(*local);
        }
        if let Some(caught) = caught {
            f.ins().local_get(caught);
            self.reprs.set_handled(f);
        }
        f.ins().i32_const(0).local_set(resume);
    }

    /// The local that holds the exception that the caller handles, in a body
    /// with a `yield` in a `try`.
    fn outer(&self) -> LocalIdx {
        (self.generator().and_then(|generator| generator.outer)).expect("a try with a yield")
    }

    /// A [`Stmt::Try`] with a `yield` inside, as [`Emitter::try_`] does. The
    /// code goes back to a `yield` of the body through the `try_table`, and
    /// to one of the handler or of the `else` past it. The caller may handle
    /// another exception when the handler ends than it did at the start of
    /// the `try`. So the handled exception becomes the one of the handler
    /// around the `try`, and the one of the caller outside every handler.
    pub(super) fn resumable_try(
        &mut self,
        f: &mut FuncState,
        (body, handler, else_): (&[Stmt], &[Stmt], &[Stmt]),
        frame: bool,
    ) {
        let around = self.code.caught.last().map(|caught| caught.exception);
        let around = around.unwrap_or_else(|| self.outer());
        let generator = self.generator().expect("a yield in a generator");
        let (resume, first) = (generator.resume, generator.yields + 1 + yields_in(body));
        let after = f.block(BlockType::Empty);
        let else_start = f.block(BlockType::Empty);
        let handler_start = f.block(BlockType::Empty);
        for (part, first, start) in [
            (handler, first, handler_start),
            (else_, first + yields_in(handler), else_start),
        ] {
            if has_yield(part) {
                push_is_in(f, resume, first, yields_in(part));
                f.br_if(start);
            }
        }
        let open = self.reprs.begin_try(f);
        self.body(f, body);
        self.reprs.end_try_body(f);
        f.br(else_start);
        let exception = self.catch(f, &open, frame);
        f.ins().local_get(exception);
        self.reprs.set_handled(f);
        f.br(handler_start);
        f.end();
        f.ins().unreachable();
        f.end();
        let caught = Caught {
            exception,
            has_frame: frame,
        };
        self.handler(f, handler, caught, around);
        f.free(exception);
        f.br(after);
        f.end();
        self.body(f, else_);
        f.end();
    }

    /// The locals that hold the variables `saved`, with their types. A
    /// variable in a cell has the local of the cell.
    fn saved_locals(&self, saved: &[VarId]) -> Vec<(ValType, LocalIdx)> {
        let mut locals = Vec::new();
        for var in saved {
            let rep = self.var(Place::Local(*var)).rep;
            let slots = self.local_slots(*var);
            locals.push(match slots.cell {
                Some(cell) => (self.reprs.cell_type(rep).ref_to(true), cell),
                None => {
                    let ty = self.reprs.local_type(rep);
                    (ty.expect("a variable has a value"), slots.value)
                }
            });
            locals.extend(slots.defined.map(|defined| (ValType::I32, defined)));
        }
        locals
    }

    /// Jumps to the statement of `body` with the `yield` that the code goes
    /// back to, if any. Returns the places of the statements that the jump
    /// may go to. Each one starts at the end of a block, the first one at
    /// the end of the innermost block.
    pub(super) fn resume_targets(&self, f: &mut FuncState, body: &[Stmt]) -> Vec<usize> {
        let Some(generator) = self.generator() else {
            return Vec::new();
        };
        let counts: Vec<(usize, u32)> = (body.iter().map(yields_of).enumerate())
            .filter(|(_, count)| *count > 0)
            .collect();
        // The code goes to the first statement without a jump.
        if matches!(*counts, [] | [(0, _)]) {
            return Vec::new();
        }
        let (resume, next) = (generator.resume, generator.yields + 1);
        let mut blocks: Vec<Label> = counts.iter().map(|_| f.block(BlockType::Empty)).collect();
        blocks.reverse();
        if let [target] = *blocks {
            f.ins().local_get(resume);
            f.br_if(target);
        } else {
            let start = f.block(BlockType::Empty);
            let table: Vec<Label> = (counts.iter().zip(&blocks))
                .flat_map(|((_, count), block)| (0..*count).map(|_| *block))
                .collect();
            push_place(f, resume, next);
            f.br_table(&table, start);
            f.end();
        }
        counts.into_iter().map(|(i, _)| i).collect()
    }

    /// Pushes the condition of an `if` with the arms `then` and `else_`. The
    /// code that goes back to a `yield` in an arm takes the arm without the
    /// condition.
    pub(super) fn resumed_cond(
        &mut self,
        f: &mut FuncState,
        cond: &Expr,
        then: &[Stmt],
        else_: &[Stmt],
    ) {
        let inside = (self.generator())
            .map(|generator| (generator.resume, generator.yields + 1))
            .filter(|_| has_yield(then) || has_yield(else_));
        let Some((resume, next)) = inside else {
            self.expr(f, cond);
            return;
        };
        f.ins().local_get(resume);
        f.if_(BlockType::Result(ValType::I32));
        push_is_in(f, resume, next, yields_in(then));
        f.else_();
        self.expr(f, cond);
        f.end();
    }

    /// Jumps to `done`, where the `else` of a loop starts, when the code
    /// goes back to a `yield` in `else_`.
    pub(super) fn resume_else(
        &self,
        f: &mut FuncState,
        body: &[Stmt],
        else_: &[Stmt],
        done: Label,
    ) {
        if let Some(generator) = self.generator()
            && has_yield(else_)
        {
            let next = generator.yields + 1 + yields_in(body);
            push_is_in(f, generator.resume, next, yields_in(else_));
            f.br_if(done);
        }
    }

    /// The code that `emit` gives for the part of a loop before `bodies`,
    /// which does not run when the code goes back to a `yield` in one of
    /// them.
    pub(super) fn fresh(
        &mut self,
        f: &mut FuncState,
        bodies: &[&[Stmt]],
        emit: impl FnOnce(&mut Self, &mut FuncState),
    ) {
        if !self.resumes(bodies) {
            emit(self, f);
            return;
        }
        let generator = self.generator().expect("a yield in a generator");
        f.ins().local_get(generator.resume).i32_eqz();
        f.if_(BlockType::Empty);
        emit(self, f);
        f.end();
    }
}

/// Pushes the place of the `yield` in `resume` among the ones from the
/// number `next` on. It is past every place, as an unsigned number, when
/// `resume` is 0.
fn push_place(f: &mut FuncState, resume: LocalIdx, next: u32) {
    let next = i32::try_from(next).expect("fewer than 2^31 yields");
    f.ins().local_get(resume).i32_const(next).i32_sub();
}

/// Pushes whether `resume` is the number of one of the `count` `yield`s
/// from the number `next` on.
fn push_is_in(f: &mut FuncState, resume: LocalIdx, next: u32, count: u32) {
    push_place(f, resume, next);
    let count = i32::try_from(count).expect("fewer than 2^31 yields");
    f.ins().i32_const(count).i32_lt_u();
}
