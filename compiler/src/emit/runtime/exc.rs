//! The exceptions, and the traceback of an exception that nothing catches.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::mem;

use wasm_encoder::{
    AbstractHeapType, BlockType, ConstExpr, Function, HeapType, RefType, StorageType, ValType,
};

use crate::cpython::{
    Class, DIRECT_CAUSE, DURING_HANDLING, EXITED_BEFORE_TESTS, FLUSH_FAILED, FLUSH_FAILED_EXIT,
    MORE_TIME, MORE_TIMES, Message, OS_ERRORS, RAISED_BEFORE_TESTS, RECURSION_LIMIT,
    RECURSIVE_CUTOFF, REPEATED, TRACEBACK, exception::last_line,
};
use crate::emit::module::{
    DataIdx, FuncIdx, FuncState, GlobalIdx, Label, LocalIdx, ModuleState, TagIdx, TypeIdx,
};
use crate::emit::repr::UNIFORM;
use crate::emit::repr::str::StrRepr;
use crate::emit::runtime::host::{Capture, Host};
use crate::ir::SiteFrame;

/// The payload of the tag, an exception of the prelude. The tag comes
/// before the rec group of the classes, so the payload names no class.
const PAYLOAD: ValType = ValType::Ref(PAYLOAD_REF);

const PAYLOAD_REF: RefType = RefType {
    nullable: false,
    heap_type: STRUCT,
};

pub(in crate::emit) const STRUCT: HeapType = HeapType::Abstract {
    shared: false,
    ty: AbstractHeapType::Struct,
};

/// The type of a value that holds an exception, or null.
pub(in crate::emit) const CAUGHT: ValType = ValType::Ref(RefType {
    nullable: true,
    heap_type: STRUCT,
});

/// The label after a `try` that [`Exceptions::begin_try`] opens.
pub(in crate::emit) struct Try {
    done: Label,
}

impl Try {
    pub(in crate::emit) fn done(&self) -> Label {
        self.done
    }
}

pub(in crate::emit) struct Exceptions {
    /// `(struct (field $site i32) (field $next (ref null $Frame)))`, a
    /// frame of the traceback, from the innermost one.
    frame: TypeIdx,
    /// The tag of every exception, whose payload is a [`PAYLOAD`].
    tag: TagIdx,
    /// `(struct (field (ref struct)) (field (ref $Str)) (field $next (ref
    /// null $Chain)))`, an exception of the chain that a traceback writes,
    /// with the last line of its traceback.
    chain: TypeIdx,
    /// The global with the exception that the innermost handler that runs
    /// handles, or null, as `exc_info` of CPython.
    handled: GlobalIdx,
    /// `(func (param (ref struct)))`, which makes the exception that
    /// [`Self::handled`] holds the context of the exception, and raises
    /// it. [`Self::link`] defines it.
    raise_in_context: FuncIdx,
    /// `(func (param (ref null $Str)))`, the type of each function of
    /// [`Self::raises`].
    raise_type: TypeIdx,
    /// The function `raise_C` of each class that the module raises, which
    /// raises an exception of the class with the text as its argument, or
    /// without an argument when the text is null. [`Self::finish`] defines
    /// each one, once it knows the functions of the program.
    raises: RefCell<BTreeMap<Class, FuncIdx>>,
    /// `(func (param (ref struct) i32))`, which adds the frame of the site
    /// to the traceback, and nothing for a negative site. [`Self::link`]
    /// defines it.
    add_frame: FuncIdx,
    /// `(func (param i32))`, which raises the `OSError` of the error of
    /// WASI.
    os_error: FuncIdx,
    /// `(func (param (ref struct) i32))`, which adds the frame of the site
    /// to the traceback as [`Self::add_frame`] does, writes the traceback
    /// to the standard error, and ends the program with 1. [`Self::link`]
    /// defines it.
    uncaught: FuncIdx,
    /// The [`Host::flush_io`] of the end of the module.
    flush_io: FuncIdx,
    /// `(func (param i32))`, which ends the program with the exit code, as
    /// `Py_Finalize` does.
    exit: FuncIdx,
    /// `(func (param (ref struct) i32))`, which drops the frame of the
    /// function from the depth, adds the frame of the site to the traceback
    /// as [`Self::add_frame`] does, and raises the exception again.
    /// [`Self::link`] defines it.
    leave_with: FuncIdx,
    /// `(array (mut i32))`, with two numbers for each site. They are the
    /// id of the line of the frame of the site, and the index of the first
    /// part of its text in the list of the parts, which comes after the
    /// sites. The start and the length of each part in the data that
    /// [`Self::finish`] writes come after that list.
    sites: TypeIdx,
    /// The global that holds the array of the sites.
    sites_global: GlobalIdx,
    /// `(func (param i32))`, which writes the text of the frame of the
    /// site. [`Self::finish`] defines it, once it knows the texts.
    write_frame: FuncIdx,
    /// The global with the number of frames, which starts at 1 for the
    /// frame of the module.
    depth: GlobalIdx,
    /// `(func (param i32))`, which writes how many frames of a run the
    /// traceback leaves out.
    repeated: FuncIdx,
    /// What a program that runs doctests has for them.
    tests: Option<Tests>,
    /// The function that creates an exception of each class, which
    /// [`Self::link`] gives.
    news: BTreeMap<Class, FuncIdx>,
    /// The struct of `Raisable` and the place of the field of the hint,
    /// which [`Self::link`] gives.
    hint: Option<(TypeIdx, u32)>,
    /// `(func (param (ref $Str) (ref null eq)))`, the type of
    /// the functions of [`Self::hinted`].
    hinted_type: TypeIdx,
    /// The function of each class that raises an exception of the class
    /// with the text and the hint, once the program raises one.
    /// [`Self::finish`] defines each one.
    hinted: RefCell<BTreeMap<Class, FuncIdx>>,
}

#[derive(Clone, Copy)]
struct Tests {
    /// The global that is 1 once the tests run.
    running: GlobalIdx,
    /// The global with what the last example wrote, a `(ref null $Str)`.
    got: GlobalIdx,
    /// The global with the last line of the traceback of the exception of
    /// the last example, or with an empty `str`.
    raised: GlobalIdx,
    /// `(func (param (ref struct)))`, which takes the exception that ended
    /// an example. It sets `raised`, or raises the exception again when the
    /// exception stops the program. [`Exceptions::link`] defines it.
    caught: FuncIdx,
}

/// What [`Exceptions::link`] needs of the classes and the functions of
/// `exceptions.py`.
pub(in crate::emit) struct Raisable {
    /// The struct of `Raisable`, the root of every exception.
    pub ty: TypeIdx,
    /// The place of the field of the traceback in the struct.
    pub traceback: u32,
    /// The place of the field of the context in the struct, the exception
    /// that a handler handled when the exception was raised.
    pub context: u32,
    /// The place of the field of the hint in the struct.
    pub hint: u32,
    /// The places of the fields of the cause and of `__suppress_context__`
    /// in the struct, in a program that sets a cause.
    pub cause: Option<(u32, u32)>,
    /// Whether a chain of contexts may have a cycle, in a program that
    /// writes the context.
    pub cycles: bool,
    /// The id of the class `spython`, whose exception stops the doctests.
    pub limit: i32,
    /// `last_line(e: Raisable) -> str`.
    pub last_line: FuncIdx,
    /// `uncaught_line(e: Raisable) -> str`.
    pub uncaught_line: FuncIdx,
    /// What the end of the program needs of `SystemExit`, when the program
    /// creates one.
    pub exit: Option<SystemExit>,
    /// The struct of a function that gives a hint, and the function that
    /// calls it, in a program that has one.
    pub hint_call: Option<(TypeIdx, FuncIdx)>,
    /// The function `new_C(text: str | None) -> Raisable` of each class.
    pub news: BTreeMap<Class, FuncIdx>,
}

/// What [`Exceptions::link`] needs of `SystemExit`.
pub(in crate::emit) struct SystemExit {
    /// The ids of the classes that descend from `SystemExit`, from the
    /// first to the last.
    pub ids: (i32, i32),
    /// The struct of `SystemExit`.
    pub ty: TypeIdx,
    /// `exit_code(e: SystemExit) -> tuple[int, str]`, whose tuple comes as
    /// an `i32` and a `str`.
    pub code: FuncIdx,
}

impl Exceptions {
    /// The exceptions of a module, which runs doctests when `tests` is
    /// `true`.
    pub fn new(m: &mut ModuleState, host: &Host, str: &mut StrRepr, tests: bool) -> Self {
        let str_type = str.type_index();
        let frame = m.reserve_struct();
        m.define_struct(
            frame,
            &[
                (StorageType::Val(ValType::I32), false),
                (StorageType::Val(frame.ref_to(true)), false),
            ],
        );
        let tag_type = m.func_type(&[PAYLOAD], &[]);
        let tag = m.tag(tag_type);
        let chain = m.reserve_struct();
        m.define_struct(
            chain,
            &[
                (StorageType::Val(PAYLOAD), false),
                (StorageType::Val(str_type.ref_to(false)), false),
                (StorageType::Val(chain.ref_to(true)), false),
            ],
        );
        let handled = m.global(CAUGHT, &ConstExpr::ref_null(STRUCT));
        let sites = m.array_type(StorageType::Val(ValType::I32), true);
        let sites_global = m.global(sites.ref_to(true), &ConstExpr::ref_null(sites.heap_type()));
        let write_frame_type = m.func_type(&[ValType::I32], &[]);
        let write_frame = m.reserve(write_frame_type);
        let depth = m.global(ValType::I32, &ConstExpr::i32_const(1));
        let repeated = add_repeated(m, str);
        let raise_type = m.func_type(&[str_type.ref_to(true)], &[]);
        let raises = RefCell::new(BTreeMap::new());
        let os_error_line = add_os_error_line(m, str);
        let os_error = add_os_error(m, (&raises, raise_type), os_error_line);
        let exit = add_exit(m, host, str, os_error_line);
        let frame_type = m.func_type(&[PAYLOAD, ValType::I32], &[]);
        let tests = tests.then(|| {
            let null = ConstExpr::ref_null(str_type.heap_type());
            let caught_type = m.func_type(&[PAYLOAD], &[]);
            Tests {
                running: m.global(ValType::I32, &ConstExpr::i32_const(0)),
                got: m.global(str_type.ref_to(true), &null),
                raised: m.global(str_type.ref_to(true), &null),
                caught: m.reserve(caught_type),
            }
        });
        Exceptions {
            frame,
            tag,
            chain,
            handled,
            raise_in_context: m.reserve(tag_type),
            raise_type,
            raises,
            add_frame: m.reserve(frame_type),
            os_error,
            uncaught: m.reserve(frame_type),
            flush_io: host.flush_io,
            exit,
            leave_with: m.reserve(frame_type),
            sites,
            sites_global,
            write_frame,
            depth,
            repeated,
            tests,
            news: BTreeMap::new(),
            hint: None,
            hinted_type: m.func_type(&[str_type.ref_to(false), UNIFORM], &[]),
            hinted: RefCell::default(),
        }
    }

    /// The type of a frame of the traceback, which the struct of every
    /// exception holds.
    pub fn frame(&self) -> TypeIdx {
        self.frame
    }

    /// Defines the functions that read the struct of an exception, once the
    /// rec group of the classes gives `Raisable` its type.
    pub fn link(
        &mut self,
        m: &mut ModuleState,
        host: &Host,
        str: &mut StrRepr,
        mut raisable: Raisable,
    ) {
        self.news = mem::take(&mut raisable.news);
        self.hint = Some((raisable.ty, raisable.hint));
        m.define(self.add_frame, self.add_frame_code(&raisable));
        m.define(self.leave_with, self.leave_with_code());
        m.define(self.raise_in_context, self.raise_in_context_code(&raisable));
        let uncaught = self.uncaught_code(m, host, str, &raisable);
        m.define(self.uncaught, uncaught);
        if let Some(tests) = self.tests {
            let capture = host.capture.expect("a program that runs doctests");
            let caught = add_caught(m, str, &raisable, (self.tag, tests, capture));
            m.define(tests.caught, caught);
        }
    }

    /// The code of [`Self::add_frame`].
    fn add_frame_code(&self, raisable: &Raisable) -> Function {
        let &Raisable { ty, traceback, .. } = raisable;
        // The frame of the site goes before the frames of the functions
        // that the code at the site called. A `try` adds the frame when it
        // catches the exception, and raises it again with no site.
        let mut f = FuncState::new(2);
        let (e, site) = (f.param(0), f.param(1));
        let object = f.local(ty.ref_to(false));
        f.ins().local_get(site).i32_const(0).i32_lt_s();
        f.if_(BlockType::Empty);
        f.ins().return_();
        f.end();
        f.ins()
            .local_get(e)
            .ref_cast(ty.heap_type(), false)
            .local_tee(object)
            .local_get(site)
            .local_get(object)
            .struct_get(ty, traceback)
            .struct_new(self.frame)
            .struct_set(ty, traceback);
        f.finish()
    }

    /// The code of [`Self::leave_with`].
    fn leave_with_code(&self) -> Function {
        let mut f = FuncState::new(2);
        let (e, site) = (f.param(0), f.param(1));
        f.ins()
            .global_get(self.depth)
            .i32_const(1)
            .i32_sub()
            .global_set(self.depth)
            .local_get(e)
            .local_get(site)
            .call(self.add_frame)
            .local_get(e)
            .throw(self.tag);
        f.finish()
    }

    /// The code of [`Self::raise_in_context`].
    fn raise_in_context_code(&self, raisable: &Raisable) -> Function {
        let &Raisable {
            ty,
            context,
            cycles,
            ..
        } = raisable;
        // As `_PyErr_SetObject` of CPython, the exception leaves the chain
        // of the context of the handled exception before it takes the
        // handled exception as its context, so the raise makes no cycle.
        // A program that writes the context may make one, and the walk
        // stops there by the algorithm of Floyd, as CPython does, with a
        // second link that moves at half the speed.
        let mut f = FuncState::new(1);
        let e = f.param(0);
        let handled = f.local(CAUGHT);
        let link = f.local(ty.ref_to(false));
        let context_of = f.local(CAUGHT);
        let slow = cycles.then(|| (f.local(ty.ref_to(false)), f.local(ValType::I32)));
        f.ins()
            .global_get(self.handled)
            .local_tee(handled)
            .ref_is_null()
            .local_get(handled)
            .local_get(e)
            .ref_eq()
            .i32_or()
            .i32_eqz();
        f.if_(BlockType::Empty);
        f.ins()
            .local_get(handled)
            .ref_cast(ty.heap_type(), false)
            .local_set(link);
        if let Some((slow, _)) = slow {
            f.ins().local_get(link).local_set(slow);
        }
        let cut = f.block(BlockType::Empty);
        let links = f.loop_(BlockType::Empty);
        f.ins()
            .local_get(link)
            .struct_get(ty, context)
            .local_tee(context_of)
            .ref_is_null();
        f.br_if(cut);
        f.ins().local_get(context_of).local_get(e).ref_eq();
        f.if_(BlockType::Empty);
        f.ins()
            .local_get(link)
            .ref_null(STRUCT)
            .struct_set(ty, context);
        f.br(cut);
        f.end();
        f.ins()
            .local_get(context_of)
            .ref_cast(ty.heap_type(), false)
            .local_set(link);
        if let Some((slow, toggle)) = slow {
            f.ins().local_get(link).local_get(slow).ref_eq();
            f.br_if(cut);
            f.ins().local_get(toggle);
            f.if_(BlockType::Empty);
            f.ins()
                .local_get(slow)
                .struct_get(ty, context)
                .ref_cast(ty.heap_type(), false)
                .local_set(slow);
            f.end();
            f.ins().local_get(toggle).i32_eqz().local_set(toggle);
        }
        f.br(links);
        f.end();
        f.end();
        f.ins()
            .local_get(e)
            .ref_cast(ty.heap_type(), false)
            .local_get(handled)
            .struct_set(ty, context);
        f.end();
        f.ins().local_get(e).throw(self.tag);
        f.finish()
    }

    /// The code of [`Self::uncaught`].
    fn uncaught_code(
        &self,
        m: &mut ModuleState,
        host: &Host,
        str: &mut StrRepr,
        raisable: &Raisable,
    ) -> Function {
        let mut f = FuncState::new(2);
        let (e, site) = (f.param(0), f.param(1));
        let object = f.local(raisable.ty.ref_to(false));
        let chain = f.local(self.chain.ref_to(true));
        f.ins()
            .local_get(e)
            .local_get(site)
            .call(self.add_frame)
            .ref_null(STRUCT)
            .global_set(self.handled)
            .local_get(e)
            .ref_cast(raisable.ty.heap_type(), false)
            .local_set(object);
        if let Some(exit) = &raisable.exit {
            self.system_exit(m, (&mut f, object, raisable.ty), host, str, exit);
        }
        self.list_chain(m, &mut f, str, raisable, (object, chain));
        f.ins().call(host.flush_io).drop().call(host.to_stderr);
        self.write_chain(m, &mut f, (host, str), raisable, chain);
        if let Some(tests) = &self.tests {
            f.ins().global_get(tests.running).i32_eqz();
            f.if_(BlockType::Empty);
            str.literal(m, &mut f, RAISED_BEFORE_TESTS);
            str.write(&mut f);
            f.end();
        }
        f.ins().i32_const(1).call(self.exit);
        f.finish()
    }

    /// Puts in the local `chain` the list of the exceptions that the
    /// traceback of the one in the local `object` writes.
    ///
    /// The `str` of each exception of the chain runs before the traceback
    /// starts, from the exception to the end of its chain of contexts, as
    /// `TracebackException` of CPython does. A `str` writes to stdout,
    /// and a limit of `spython` in it ends the program in place of the
    /// exception. The list of the chain comes out in the other order,
    /// which is the order of the tracebacks.
    fn list_chain(
        &self,
        m: &mut ModuleState,
        f: &mut FuncState,
        str: &mut StrRepr,
        raisable: &Raisable,
        (object, chain): (LocalIdx, LocalIdx),
    ) {
        let &Raisable {
            ty,
            context,
            hint,
            cause,
            uncaught_line,
            hint_call,
            ..
        } = raisable;
        let context_of = f.local(CAUGHT);
        let hint_of = f.local(UNIFORM);
        let listed = f.block(BlockType::Empty);
        let contexts = f.loop_(BlockType::Empty);
        f.ins().local_get(object);
        safe_last_line(f, str, (object, uncaught_line), self.tag, |f| {
            f.ins().i32_const(-1).call(self.uncaught);
        });
        // The hint goes after the text, which a doctest compares without it.
        f.ins()
            .local_get(object)
            .struct_get(ty, hint)
            .local_tee(hint_of)
            .ref_is_null();
        f.if_(BlockType::Result(str.val_type(false)));
        str.literal(m, f, "");
        f.else_();
        if let Some((ty, call)) = hint_call {
            f.ins().local_get(hint_of).ref_test(ty.heap_type());
            f.if_(BlockType::Result(str.val_type(false)));
            f.ins()
                .local_get(hint_of)
                .ref_cast(ty.heap_type(), false)
                .call(call)
                .ref_as_non_null();
            f.else_();
        }
        f.ins()
            .local_get(hint_of)
            .ref_cast(str.type_index().heap_type(), false);
        if hint_call.is_some() {
            f.end();
        }
        f.end();
        str.concat(f);
        f.ins()
            .local_get(chain)
            .struct_new(self.chain)
            .local_set(chain);
        match cause {
            // As `TracebackException` of CPython with `compact`, the chain
            // goes on to the cause, or else to the context unless the flag
            // of `__suppress_context__` says no. An exception already in
            // the chain ends it.
            Some((cause, suppress)) => {
                let scan = f.local(self.chain.ref_to(true));
                f.ins()
                    .local_get(object)
                    .struct_get(ty, cause)
                    .local_set(context_of);
                self.fresh(f, (context_of, chain, scan));
                f.if_(BlockType::Empty);
                f.ins()
                    .local_get(context_of)
                    .ref_cast(ty.heap_type(), false)
                    .local_set(object);
                f.br(contexts);
                f.end();
                f.ins().local_get(object).struct_get(ty, suppress);
                f.br_if(listed);
                f.ins()
                    .local_get(object)
                    .struct_get(ty, context)
                    .local_set(context_of);
                self.fresh(f, (context_of, chain, scan));
                f.ins().i32_eqz();
                f.br_if(listed);
            }
            None => {
                f.ins()
                    .local_get(object)
                    .struct_get(ty, context)
                    .local_tee(context_of)
                    .ref_is_null();
                f.br_if(listed);
            }
        }
        f.ins()
            .local_get(context_of)
            .ref_cast(ty.heap_type(), false)
            .local_set(object);
        f.br(contexts);
        f.end();
        f.end();
    }

    /// Writes the traceback of each exception of the list in the local
    /// `chain`, which ends as null.
    fn write_chain(
        &self,
        m: &mut ModuleState,
        f: &mut FuncState,
        (host, str): (&Host, &mut StrRepr),
        raisable: &Raisable,
        chain: LocalIdx,
    ) {
        let &Raisable {
            ty,
            traceback,
            cause,
            ..
        } = raisable;
        let frame = self.frame;
        let link = f.local(self.chain.ref_to(false));
        let next = f.local(frame.ref_to(true));
        let last = f.local(ValType::I32);
        let count = f.local(ValType::I32);
        let line = f.local(ValType::I32);
        // As `StackSummary.format` of CPython, a frame on the line of the
        // frame before it adds to the count of the run, and the traceback
        // writes the count at the end of the run.
        let written = f.block(BlockType::Empty);
        let tracebacks = f.loop_(BlockType::Empty);
        f.ins()
            .local_get(chain)
            .ref_as_non_null()
            .local_tee(link)
            .struct_get(self.chain, 0)
            .ref_cast(ty.heap_type(), false)
            .struct_get(ty, traceback)
            .local_set(next);
        // CPython writes the first line only for an exception with a
        // traceback, and a cause or a context that the program never raised
        // has none. Without a cause, every exception of the chain was raised.
        let guarded = cause.is_some();
        if guarded {
            f.ins().local_get(next).ref_is_null().i32_eqz();
            f.if_(BlockType::Empty);
        }
        str.literal(m, f, TRACEBACK);
        str.write(f);
        if guarded {
            f.end();
        }
        f.ins()
            .i32_const(-1)
            .local_set(last)
            .i32_const(0)
            .local_set(count);
        let done = f.block(BlockType::Empty);
        let frames = f.loop_(BlockType::Empty);
        f.ins().local_get(next).ref_is_null();
        f.br_if(done);
        f.ins()
            .global_get(self.sites_global)
            .local_get(next)
            .struct_get(frame, 0)
            .i32_const(SITE_FIELDS)
            .i32_mul()
            .array_get(self.sites)
            .local_tee(line)
            .local_get(last)
            .i32_ne();
        f.if_(BlockType::Empty);
        f.ins()
            .local_get(count)
            .call(self.repeated)
            .local_get(line)
            .local_set(last)
            .i32_const(0)
            .local_set(count);
        f.end();
        f.ins()
            .local_get(count)
            .i32_const(1)
            .i32_add()
            .local_tee(count)
            .i32_const(RECURSIVE_CUTOFF)
            .i32_le_s();
        f.if_(BlockType::Empty);
        f.ins()
            .local_get(next)
            .struct_get(frame, 0)
            .call(self.write_frame);
        f.end();
        f.ins().local_get(next).struct_get(frame, 1).local_set(next);
        f.br(frames);
        f.end();
        f.end();
        f.ins()
            .local_get(count)
            .call(self.repeated)
            .local_get(link)
            .struct_get(self.chain, 1);
        str.write(f);
        f.ins()
            .i32_const('\n' as i32)
            .call(host.write_char)
            .local_get(link)
            .struct_get(self.chain, 2)
            .local_tee(chain)
            .ref_is_null();
        f.br_if(written);
        // The next exception of the list has the exception of the link as
        // its cause or as its context.
        if let Some((cause, _)) = cause {
            f.ins()
                .local_get(chain)
                .ref_as_non_null()
                .struct_get(self.chain, 0)
                .ref_cast(ty.heap_type(), false)
                .struct_get(ty, cause)
                .local_get(link)
                .struct_get(self.chain, 0)
                .ref_eq();
            f.if_(BlockType::Empty);
            ascii_data(m, f, str, DIRECT_CAUSE);
            f.else_();
            ascii_data(m, f, str, DURING_HANDLING);
            f.end();
        } else {
            ascii_data(m, f, str, DURING_HANDLING);
        }
        f.br(tracebacks);
        f.end();
        f.end();
    }

    /// Pushes 1 if the local `next`, a `(ref null struct)`, holds an
    /// exception that is not in the list in the local `chain`, and 0
    /// otherwise. The walk of the list goes in the local `scan`.
    fn fresh(&self, f: &mut FuncState, (next, chain, scan): (LocalIdx, LocalIdx, LocalIdx)) {
        let fresh = f.block(BlockType::Result(ValType::I32));
        f.ins().i32_const(0).local_get(next).ref_is_null();
        f.br_if(fresh);
        f.ins().drop().local_get(chain).local_set(scan);
        let links = f.loop_(BlockType::Empty);
        f.ins().i32_const(1).local_get(scan).ref_is_null();
        f.br_if(fresh);
        f.ins()
            .drop()
            .i32_const(0)
            .local_get(scan)
            .struct_get(self.chain, 0)
            .local_get(next)
            .ref_eq();
        f.br_if(fresh);
        f.ins()
            .drop()
            .local_get(scan)
            .struct_get(self.chain, 2)
            .local_set(scan);
        f.br(links);
        f.end();
        f.ins().unreachable();
        f.end();
    }

    /// Ends the program with the exit code of the exception in `object`, an
    /// object of `root`, when the exception is a `SystemExit`. The text
    /// that `exit_code` gives goes to the standard error, and a file with
    /// doctests writes that it exited before them, with 1, as the runner of
    /// the engine does.
    fn system_exit(
        &self,
        m: &mut ModuleState,
        (f, object, root): (&mut FuncState, LocalIdx, TypeIdx),
        host: &Host,
        str: &mut StrRepr,
        exit: &SystemExit,
    ) {
        let &SystemExit {
            ids: (lo, hi),
            ty,
            code,
        } = exit;
        let exit_code = f.local(ValType::I32);
        // The results of a function that gives a tuple have the types of
        // locals, and a local of a `str` may be null.
        let text = f.local(str.val_type(true));
        f.ins()
            .local_get(object)
            .struct_get(root, 0)
            .i32_const(lo)
            .i32_sub()
            .i32_const(hi - lo)
            .i32_le_u();
        f.if_(BlockType::Empty);
        // A limit of `spython` in the `str` of the code ends the program in
        // place of the exit.
        let done = open_guard(f, BlockType::Empty, self.tag);
        f.ins()
            .local_get(object)
            .ref_cast(ty.heap_type(), false)
            .call(code)
            .local_set(text)
            .local_set(exit_code);
        close_guard(f, done);
        f.ins().i32_const(-1).call(self.uncaught).unreachable();
        f.end();
        f.ins()
            .call(host.flush_io)
            .drop()
            .call(host.to_stderr)
            .local_get(text)
            .ref_as_non_null();
        str.write(f);
        if let Some(tests) = &self.tests {
            f.ins().global_get(tests.running).i32_eqz();
            f.if_(BlockType::Empty);
            str.literal(m, f, EXITED_BEFORE_TESTS);
            str.write(f);
            f.ins().i32_const(1).local_set(exit_code);
            f.end();
        }
        f.ins().local_get(exit_code).call(self.exit).unreachable();
        f.end();
    }

    fn tests(&self) -> &Tests {
        self.tests.as_ref().expect("a program that runs doctests")
    }

    /// Marks that the tests run, so an exception from here on is not one of
    /// the body of the file.
    pub fn tests_run(&self, f: &mut FuncState) {
        f.ins().i32_const(1).global_set(self.tests().running);
    }

    /// Opens the body of an example, whose output goes to the buffer of
    /// `capture`. Returns the label that [`Self::end_example`] closes, and
    /// the label where an exception of the body goes, which a `br` with the
    /// exception takes too.
    pub fn begin_example(&self, f: &mut FuncState, capture: &Capture) -> Label {
        f.ins().i32_const(1).global_set(capture.on);
        open_guard(f, BlockType::Empty, self.tag)
    }

    /// Closes the body of an example, and keeps what it wrote and the
    /// exception that ended it.
    pub fn end_example(
        &self,
        m: &mut ModuleState,
        str: &mut StrRepr,
        f: &mut FuncState,
        capture: &Capture,
        done: Label,
    ) {
        let tests = *self.tests();
        f.end();
        str.literal(m, f, "");
        f.ins().global_set(tests.raised);
        f.br(done);
        f.end();
        f.ins().call(tests.caught);
        f.end();
        f.ins().i32_const(0).global_set(capture.on);
        str.captured(f);
        f.ins().global_set(tests.got);
    }

    /// Pushes what the last example wrote.
    pub fn captured(&self, f: &mut FuncState) {
        f.ins().global_get(self.tests().got).ref_as_non_null();
    }

    /// Pushes the last line of the traceback of the exception of the last
    /// example, with its `\n`, or an empty `str`.
    pub fn captured_exception(&self, f: &mut FuncState) {
        f.ins().global_get(self.tests().raised).ref_as_non_null();
    }

    /// Pops an `i32`, flushes the two outputs as the end of a module does,
    /// and ends the program with the exit code 1 when the `i32` is not 0,
    /// and with 0 otherwise.
    pub fn exit(&self, f: &mut FuncState) {
        let code = f.temp(ValType::I32);
        f.ins()
            .i32_const(0)
            .i32_ne()
            .local_set(code)
            .call(self.flush_io)
            .drop()
            .local_get(code)
            .call(self.exit)
            .unreachable();
        f.free(code);
    }

    /// Pushes 1 when a call has room for one more frame, and 0 when the call
    /// raises `RecursionError`.
    pub fn call_fits(&self, f: &mut FuncState) {
        f.ins()
            .global_get(self.depth)
            .i32_const(RECURSION_LIMIT)
            .i32_lt_s();
    }

    /// Counts the frame of the function that starts.
    pub fn enter(&self, f: &mut FuncState) {
        self.add_depth(f, 1);
    }

    /// Drops the frame of the function that returns.
    pub fn leave(&self, f: &mut FuncState) {
        self.add_depth(f, -1);
    }

    /// Adds `delta` to the number of the frames.
    pub fn add_depth(&self, f: &mut FuncState, delta: i32) {
        f.ins()
            .global_get(self.depth)
            .i32_const(delta)
            .i32_add()
            .global_set(self.depth);
    }

    /// Raises the exception of `message`.
    pub fn raise(
        &self,
        m: &mut ModuleState,
        str: &mut StrRepr,
        f: &mut FuncState,
        message: &Message,
    ) {
        if message.text.is_empty() {
            f.ins().ref_null(str.type_index().heap_type());
        } else {
            str.literal(m, f, message.text);
        }
        self.raise_text(m, f, message.class);
    }

    /// Pops a `str`, which may be null, and raises an exception of `class`
    /// with it as the text of the argument.
    pub fn raise_text(&self, m: &mut ModuleState, f: &mut FuncState, class: Class) {
        let raise = reserve_raise(m, (&self.raises, self.raise_type), class);
        f.ins().call(raise).unreachable();
    }

    /// Pops the text of an exception of `class`, a `(ref $Str)`, and its
    /// hint, as the field of the hint holds it, and raises the exception.
    pub fn raise_hinted(&self, m: &mut ModuleState, f: &mut FuncState, class: Class) {
        let raise = reserve_raise(m, (&self.hinted, self.hinted_type), class);
        f.ins().call(raise).unreachable();
    }

    /// Pops an exception of the prelude, which is not null, and raises it
    /// with the exception that a handler handles as its context.
    pub fn raise_object(&self, f: &mut FuncState) {
        f.ins()
            .ref_as_non_null()
            .call(self.raise_in_context)
            .unreachable();
    }

    /// Pops an error of WASI and raises its `OSError`.
    pub fn raise_os_error(&self, f: &mut FuncState) {
        f.ins().call(self.os_error).unreachable();
    }

    /// Opens the code of the module or of a function, where the handler
    /// that [`Self::end_module`] or [`Self::end_function`] adds catches an
    /// exception.
    pub fn begin(&self, f: &mut FuncState) {
        let caught = f.block(BlockType::Result(PAYLOAD));
        f.try_table(BlockType::Empty, self.tag, caught);
    }

    /// Closes what [`Self::begin`] opened in the module, where an exception
    /// that nothing catches ends the program. `site` is the local that holds
    /// the site of the instruction that may raise. As in CPython, the
    /// standard error and the standard output get a flush that ignores an
    /// error at the end of the module, and the exit flushes the output
    /// again.
    pub fn end_module(&self, f: &mut FuncState, site: LocalIdx) {
        f.end();
        f.ins()
            .call(self.flush_io)
            .drop()
            .i32_const(0)
            .call(self.exit)
            .unreachable();
        f.end();
        f.ins().local_get(site).call(self.uncaught).unreachable();
    }

    /// Closes what [`Self::begin`] opened in a function, where an exception
    /// goes on to the caller with the frame of the function. Every path of
    /// the code of a function ends in a `return`.
    pub fn end_function(&self, f: &mut FuncState, site: LocalIdx) {
        f.end();
        f.ins().unreachable();
        f.end();
        f.ins().local_get(site).call(self.leave_with).unreachable();
    }

    /// Pushes the exception that the innermost handler that runs handles,
    /// or null.
    pub fn handled(&self, f: &mut FuncState) {
        f.ins().global_get(self.handled);
    }

    /// Pops an exception, or null, as the exception that the innermost
    /// handler that runs handles.
    pub fn set_handled(&self, f: &mut FuncState) {
        f.ins().global_set(self.handled);
    }

    /// Opens a `try`, whose body comes next.
    pub fn begin_try(&self, f: &mut FuncState) -> Try {
        Try {
            done: open_guard(f, BlockType::Empty, self.tag),
        }
    }

    /// Closes the body of a `try`. The `else` comes next, and then
    /// [`Self::catch`].
    pub fn end_try_body(&self, f: &mut FuncState) {
        f.end();
    }

    /// Opens a `try_table` whose block has the type `ty`, which
    /// [`close_guard`] closes. The code it guards comes next.
    pub fn open_guard(&self, f: &mut FuncState, ty: BlockType) -> Label {
        open_guard(f, ty, self.tag)
    }

    /// Closes the `else` of a `try`, and keeps the exception that the body
    /// raised in `caught`, with the frame of the site when `site` holds
    /// one. The handler comes next, and then the end of the block that
    /// [`Self::begin_try`] opened first.
    pub fn catch(&self, f: &mut FuncState, labels: &Try, caught: LocalIdx, site: Option<LocalIdx>) {
        f.br(labels.done);
        f.end();
        f.ins().local_set(caught);
        if let Some(site) = site {
            f.ins()
                .local_get(caught)
                .ref_as_non_null()
                .local_get(site)
                .call(self.add_frame);
        }
    }

    /// Pops an exception and a site, and adds the frame of the site to the
    /// traceback of the exception.
    pub fn add_frame(&self, f: &mut FuncState) {
        f.ins().call(self.add_frame);
    }

    /// Pops an exception and raises it again. With a site, its traceback
    /// has the frame of the code already, and the negative site keeps the
    /// handler that catches it from adding the frame again. Without one,
    /// the exception goes on as it is, and the handler outside adds the
    /// frame.
    pub fn reraise(&self, f: &mut FuncState, site: Option<LocalIdx>) {
        if let Some(site) = site {
            f.ins().i32_const(-1).local_set(site);
        }
        f.ins().throw(self.tag);
    }

    /// Fills the array of the sites, and defines [`Self::write_frame`].
    /// The text of a frame is a list of parts, and two frames with the same
    /// part share its bytes, which stay bytes until a traceback writes
    /// them. An ASCII part has a byte for each character, and the length
    /// of another part is negative.
    pub fn finish(&self, m: &mut ModuleState, str: &StrRepr, sites: &[SiteFrame]) {
        let table = SiteTable::new(str, sites);
        let ascii = m.passive_data(table.ascii);
        let wide = (!table.wide.is_empty()).then(|| m.passive_data(table.wide));
        let numbers_len = number(table.numbers.len() / 4);
        let numbers = m.passive_data(table.numbers);
        m.init_value()
            .i32_const(0)
            .i32_const(numbers_len)
            .array_new_data(self.sites, numbers)
            .global_set(self.sites_global)
            .data_drop(numbers);
        let starts = (table.ids_start, table.places_start);
        m.define(
            self.write_frame,
            self.write_frame_code(str, starts, (ascii, wide)),
        );
        self.define_raises(m);
    }

    /// The code of [`Self::write_frame`]. The ids of the parts and their
    /// places start at `ids_start` and `places_start` of the array of the
    /// sites, and the texts are in the data `ascii` and `wide`.
    fn write_frame_code(
        &self,
        str: &StrRepr,
        (ids_start, places_start): (i32, i32),
        (ascii, wide): (DataIdx, Option<DataIdx>),
    ) -> Function {
        let mut f = FuncState::new(1);
        let site = f.param(0);
        let [id, end, place, start, len] = [(); 5].map(|()| f.local(ValType::I32));
        let get = |f: &mut FuncState, index: LocalIdx, offset: i32| {
            f.ins()
                .global_get(self.sites_global)
                .local_get(index)
                .i32_const(offset)
                .i32_add()
                .array_get(self.sites);
        };
        f.ins()
            .local_get(site)
            .i32_const(SITE_FIELDS)
            .i32_mul()
            .local_set(site);
        get(&mut f, site, 1);
        f.ins().local_set(id);
        get(&mut f, site, SITE_FIELDS + 1);
        f.ins().local_set(end);
        let done = f.block(BlockType::Empty);
        let parts = f.loop_(BlockType::Empty);
        f.ins().local_get(id).local_get(end).i32_ge_u();
        f.br_if(done);
        get(&mut f, id, ids_start);
        f.ins().i32_const(2).i32_mul().local_set(place);
        get(&mut f, place, places_start + 1);
        f.ins().local_set(len);
        get(&mut f, place, places_start);
        f.ins().local_set(start);
        if let Some(wide) = wide {
            f.ins().local_get(len).i32_const(0).i32_lt_s();
            f.if_(BlockType::Result(str.val_type(false)));
            f.ins()
                .local_get(start)
                .i32_const(0)
                .local_get(len)
                .i32_sub();
            str.new_data(&mut f, wide);
            f.else_();
        }
        f.ins()
            .local_get(start)
            .local_get(len)
            .array_new_data(str.bytes_type(), ascii);
        str.ascii(&mut f);
        if wide.is_some() {
            f.end();
        }
        str.write(&mut f);
        f.ins().local_get(id).i32_const(1).i32_add().local_set(id);
        f.br(parts);
        f.end();
        f.end();
        f.finish()
    }

    /// Defines the functions of [`Self::raises`] and of [`Self::hinted`].
    fn define_raises(&self, m: &mut ModuleState) {
        for (class, raise) in self.raises.borrow().iter() {
            let new = *self
                .news
                .get(class)
                .expect("the function that creates an exception of the class");
            let mut f = FuncState::new(1);
            let text = f.param(0);
            f.ins()
                .local_get(text)
                .call(new)
                .ref_as_non_null()
                .call(self.raise_in_context);
            m.define(*raise, f.finish());
        }
        for (class, raise) in self.hinted.borrow().iter() {
            let new = *self
                .news
                .get(class)
                .expect("the function that creates an exception of the class");
            let (ty, hint) = self.hint.expect("the struct of Raisable");
            let mut f = FuncState::new(2);
            let (text, suggestion) = (f.param(0), f.param(1));
            let object = f.local(ty.ref_to(false));
            f.ins()
                .local_get(text)
                .call(new)
                .ref_cast(ty.heap_type(), false)
                .local_tee(object)
                .local_get(suggestion)
                .struct_set(ty, hint)
                .local_get(object)
                .call(self.raise_in_context);
            m.define(*raise, f.finish());
        }
    }
}

/// The function that raises an exception of `class`, among `raises`, which the first call
/// reserves with the type `raise_type`.
fn reserve_raise(
    m: &mut ModuleState,
    (raises, raise_type): (&RefCell<BTreeMap<Class, FuncIdx>>, TypeIdx),
    class: Class,
) -> FuncIdx {
    *raises
        .borrow_mut()
        .entry(class)
        .or_insert_with(|| m.reserve(raise_type))
}

/// `(func (param i32))`, which raises the `OSError` of the error of WASI,
/// of the class of the error.
fn add_os_error(
    m: &mut ModuleState,
    raises: (&RefCell<BTreeMap<Class, FuncIdx>>, TypeIdx),
    os_error_line: FuncIdx,
) -> FuncIdx {
    let ty = m.func_type(&[ValType::I32], &[]);
    let mut f = FuncState::new(1);
    let errno = f.param(0);
    for (code, class, _) in OS_ERRORS {
        if class == Class::OSError {
            continue;
        }
        let raise = reserve_raise(m, raises, class);
        f.ins().local_get(errno).i32_const(code).i32_eq();
        f.if_(BlockType::Empty);
        f.ins()
            .local_get(errno)
            .i32_const(0)
            .call(os_error_line)
            .call(raise)
            .unreachable();
        f.end();
    }
    let raise = reserve_raise(m, raises, Class::OSError);
    f.ins()
        .local_get(errno)
        .i32_const(0)
        .call(os_error_line)
        .call(raise);
    m.add_func(ty, f.finish())
}

/// The data of the frames of the sites, as [`Exceptions::finish`] says.
struct SiteTable {
    /// The numbers of the array of the sites, as [`Exceptions::sites`]
    /// says, in the bytes of an `i32` each.
    numbers: Vec<u8>,
    /// Where the list of the parts of the texts starts in the array.
    ids_start: i32,
    /// Where the start and the length of each part start in the array.
    places_start: i32,
    /// The parts in ASCII.
    ascii: Vec<u8>,
    /// The other parts, in the bytes of the items of a `str`.
    wide: Vec<u8>,
}

impl SiteTable {
    fn new(str: &StrRepr, sites: &[SiteFrame]) -> Self {
        let (mut ascii, mut wide) = (Vec::new(), Vec::new());
        let mut pieces: HashMap<&str, i32> = HashMap::new();
        let mut places = Vec::new();
        let mut firsts = Vec::new();
        let mut ids = Vec::new();
        for site in sites {
            firsts.push([number(site.line), number(ids.len())]);
            for line in site.text.split_inclusive('\n').flat_map(parts) {
                let id = *pieces.entry(line).or_insert_with(|| {
                    let (texts, bytes, sign) = match line.is_ascii() {
                        true => (&mut ascii, line.as_bytes().to_vec(), 1),
                        false => (&mut wide, str.encode(line), -1),
                    };
                    places.push([number(texts.len()), sign * number(line.chars().count())]);
                    texts.extend(bytes);
                    number(places.len() - 1)
                });
                ids.push(id);
            }
        }
        // The end of the parts of the last site.
        firsts.push([0, number(ids.len())]);
        let ids_start = number(firsts.len()) * SITE_FIELDS;
        let places_start = ids_start + number(ids.len());
        let numbers: Vec<u8> = (firsts.into_iter().flatten())
            .chain(ids)
            .chain(places.into_iter().flatten())
            .flat_map(i32::to_le_bytes)
            .collect();
        SiteTable {
            numbers,
            ids_start,
            places_start,
            ascii,
            wide,
        }
    }
}

/// How many numbers [`Exceptions::finish`] writes for each site.
const SITE_FIELDS: i32 = 2;

/// The parts of a line of the text of a frame that [`Exceptions::finish`]
/// keeps apart. The number in the `File` line is a part of its own, so
/// the frames of a function share the text around it.
fn parts(line: &str) -> Vec<&str> {
    let Some(start) = line.find(LINE).map(|i| i + LINE.len()) else {
        return vec![line];
    };
    let end = start + line[start..].bytes().take_while(u8::is_ascii_digit).count();
    vec![&line[..start], &line[start..end], &line[end..]]
}

/// What comes before the number in the `File` line of a frame.
const LINE: &str = "\", line ";

/// `n` as a number of the array of the sites.
fn number(n: impl TryInto<i32>) -> i32 {
    n.try_into()
        .unwrap_or_else(|_| panic!("a number of the sites below 2^31"))
}

/// `(func (param i32))`, which writes how many frames of a run the
/// traceback leaves out, when the run has more than the cutoff.
fn add_repeated(m: &mut ModuleState, str: &mut StrRepr) -> FuncIdx {
    let ty = m.func_type(&[ValType::I32], &[]);
    let mut f = FuncState::new(1);
    let count = f.param(0);
    f.ins()
        .local_get(count)
        .i32_const(RECURSIVE_CUTOFF)
        .i32_gt_s();
    f.if_(BlockType::Empty);
    f.ins()
        .local_get(count)
        .i32_const(RECURSIVE_CUTOFF)
        .i32_sub()
        .local_set(count);
    str.literal(m, &mut f, REPEATED);
    str.write(&mut f);
    f.ins().local_get(count).i64_extend_i32_s();
    str.decimal(&mut f);
    str.write(&mut f);
    f.ins().local_get(count).i32_const(1).i32_gt_s();
    f.if_(BlockType::Empty);
    str.literal(m, &mut f, MORE_TIMES);
    str.write(&mut f);
    f.else_();
    str.literal(m, &mut f, MORE_TIME);
    str.write(&mut f);
    f.end();
    f.end();
    m.add_func(ty, f.finish())
}

/// The body of `(func (param (ref struct)))`, which takes the exception
/// that ended an example of a docstring. An exception of the class
/// `spython`, whose id is `limit`, stops the program, so the function writes
/// what the example wrote, as a program that stops writes it, and raises
/// the exception again. For any other, the function sets `raised` to the
/// last line of its traceback, with the `\n`.
fn add_caught(
    m: &mut ModuleState,
    str: &mut StrRepr,
    raisable: &Raisable,
    (tag, tests, capture): (TagIdx, Tests, Capture),
) -> Function {
    let &Raisable {
        ty,
        limit,
        last_line,
        ..
    } = raisable;
    let mut f = FuncState::new(1);
    let e = f.param(0);
    let object = f.local(ty.ref_to(false));
    f.ins()
        .local_get(e)
        .ref_cast(ty.heap_type(), false)
        .local_tee(object)
        .struct_get(ty, 0)
        .i32_const(limit)
        .i32_eq();
    f.if_(BlockType::Empty);
    f.ins().i32_const(0).global_set(capture.on);
    str.captured(&mut f);
    str.write(&mut f);
    f.ins().local_get(e).throw(tag);
    f.end();
    safe_last_line(&mut f, str, (object, last_line), tag, |f| {
        f.ins().call(tests.caught);
    });
    str.literal(m, &mut f, "\n");
    str.concat(&mut f);
    f.ins().global_set(tests.raised);
    f.finish()
}

/// Opens a `try_table` whose block has the type `ty`, and returns the
/// label of the block that [`close_guard`] closes. The code it guards
/// comes next.
fn open_guard(f: &mut FuncState, ty: BlockType, tag: TagIdx) -> Label {
    let done = f.block(ty);
    let caught = f.block(BlockType::Result(PAYLOAD));
    f.try_table(ty, tag, caught);
    done
}

/// Closes the `try_table` that [`open_guard`] opened, whose value, if it
/// has one, goes to the end of `done`. The handler comes next, with the
/// exception on the stack, and an `end` closes it.
pub fn close_guard(f: &mut FuncState, done: Label) {
    f.end();
    f.br(done);
    f.end();
}

/// Pushes the last line of the traceback of the exception in `object`,
/// which `last_line` gives. The exception of `spython` that a `str` of the
/// exception raises goes past the `except` of `last_line`, and `failed`
/// takes it as the exception that ends the program, and never returns.
fn safe_last_line(
    f: &mut FuncState,
    str: &StrRepr,
    (object, last_line): (LocalIdx, FuncIdx),
    tag: TagIdx,
    failed: impl FnOnce(&mut FuncState),
) {
    let line = open_guard(f, BlockType::Result(str.val_type(false)), tag);
    f.ins().local_get(object).call(last_line);
    close_guard(f, line);
    failed(f);
    f.ins().unreachable();
    f.end();
}

/// `(func (param i32 i32) (result (ref $Str)))`, which gives the last line
/// of the traceback of the `OSError` of the error of WASI when the second
/// parameter is not 0, and the text of the argument of the `OSError`
/// otherwise. The lines are bytes in one segment, which costs less than a
/// literal for each.
fn add_os_error_line(m: &mut ModuleState, str: &StrRepr) -> FuncIdx {
    let mut texts = Vec::new();
    let mut places = Vec::new();
    for (errno, class, text) in OS_ERRORS {
        let line = last_line(class, text);
        let start = i32::try_from(texts.len()).expect("texts shorter than 2^31");
        let len = i32::try_from(line.len()).expect("a text shorter than 2^31");
        let text_len = i32::try_from(text.len()).expect("a text shorter than 2^31");
        texts.extend_from_slice(line.as_bytes());
        places.push((errno, start, len, text_len));
    }
    let data = m.passive_data(texts);
    let ty = m.func_type(&[ValType::I32, ValType::I32], &[str.val_type(false)]);
    let mut f = FuncState::new(2);
    let (errno, whole) = (f.param(0), f.param(1));
    let start = f.local(ValType::I32);
    let len = f.local(ValType::I32);
    let text_len = f.local(ValType::I32);
    let found = f.block(BlockType::Empty);
    for (code, at, size, text_size) in places {
        f.ins().local_get(errno).i32_const(code).i32_eq();
        f.if_(BlockType::Empty);
        f.ins()
            .i32_const(at)
            .local_set(start)
            .i32_const(size)
            .local_set(len)
            .i32_const(text_size)
            .local_set(text_len);
        f.br(found);
        f.end();
    }
    // wasmtime gives `fd_write` no other error, and neither does the deno
    // of the tests.
    f.ins().unreachable();
    f.end();
    // The text of the argument is the end of the line.
    f.ins().local_get(whole).i32_eqz();
    f.if_(BlockType::Empty);
    f.ins()
        .local_get(start)
        .local_get(len)
        .local_get(text_len)
        .i32_sub()
        .i32_add()
        .local_set(start)
        .local_get(text_len)
        .local_set(len);
    f.end();
    f.ins()
        .local_get(start)
        .local_get(len)
        .array_new_data(str.bytes_type(), data);
    str.ascii(&mut f);
    m.add_func(ty, f.finish())
}

/// `(func (param i32))`, which flushes the standard output and ends the
/// program with the exit code. When the flush fails, the program writes
/// the error to the standard error and ends with the code of CPython.
fn add_exit(
    m: &mut ModuleState,
    host: &Host,
    str: &mut StrRepr,
    os_error_line: FuncIdx,
) -> FuncIdx {
    let ty = m.func_type(&[ValType::I32], &[]);
    let mut f = FuncState::new(1);
    let code = f.param(0);
    let error = f.local(ValType::I32);
    f.ins().call(host.flush).local_tee(error);
    f.if_(BlockType::Empty);
    f.ins().call(host.to_stderr);
    str.literal(m, &mut f, FLUSH_FAILED);
    str.write(&mut f);
    f.ins().local_get(error).i32_const(1).call(os_error_line);
    str.write(&mut f);
    f.ins()
        .i32_const('\n' as i32)
        .call(host.write_char)
        .i32_const(FLUSH_FAILED_EXIT)
        .local_set(code);
    f.end();
    f.ins().local_get(code).call(host.exit).unreachable();
    m.add_func(ty, f.finish())
}

/// Writes `text`, an ASCII text that only a chain of exceptions needs, so
/// that it costs less as bytes than a literal.
fn ascii_data(m: &mut ModuleState, f: &mut FuncState, str: &mut StrRepr, text: &str) {
    let data = m.passive_data(text.as_bytes().to_vec());
    let len = i32::try_from(text.len()).expect("a short text");
    f.ins()
        .i32_const(0)
        .i32_const(len)
        .array_new_data(str.bytes_type(), data);
    str.ascii(f);
    str.write(f);
}
