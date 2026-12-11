//! What the module asks of the WASI host: the standard output and the
//! standard error, written through buffers in linear memory, the arguments
//! of the program, the standard input, and the exit.
//!
//! The standard output keeps the two buffers of CPython 3.13, so a write
//! that fails raises at the same `print` as in CPython. The `TextIOWrapper`
//! holds the text of the writes until it has `CHUNK` bytes, and the
//! `BufferedWriter` under it holds what it gets until it has a block. A
//! terminal flushes both at each line.

use wasm_encoder::{BlockType, ConstExpr, MemArg, MemArgTarget, ValType};

use crate::emit::module::{FuncIdx, FuncState, GlobalIdx, LocalIdx, ModuleState, free_memory};
use crate::ir::Wasi;

// The places below are offsets in the area of the host, which starts at
// `free_memory()`. `at` gives their address.

/// Where `fd_write` reads the one iovec of a write.
const IOVEC: i32 = 0;
/// Where `fd_write` stores the number of bytes it wrote, and `fd_read` the
/// number it read.
const NWRITTEN: i32 = 8;
/// Where `fd_fdstat_get` stores the 24 bytes of its answer, aligned to 8.
const FDSTAT: i32 = 16;
/// Where `args_sizes_get` stores the number of arguments, and the number
/// of their bytes after it.
const ARGS_SIZES: i32 = 40;
/// The buffer of the `BufferedWriter`, which holds at most a block.
const BUFFERED: i32 = 64;
/// Bytes that the host never touches, where the module and a builtin pass
/// values to each other, between the end of `BUFFERED` and `PENDING`.
const SCRATCH: i32 = BUFFERED + BLOCK;
pub(crate) const SCRATCH_SIZE: usize = (PENDING - SCRATCH) as usize;
/// The text of the `TextIOWrapper` that waits for `buffer.write`, followed
/// by the text of the write that is going on. Before a write it holds less
/// than `CHUNK` bytes, and a write with `CHUNK` bytes goes on without it.
const PENDING: i32 = 8192;
/// The `_CHUNK_SIZE` of the `TextIOWrapper`.
const CHUNK: i32 = 8192;
/// The buffer of the standard error, up to the end of the area.
const STDERR_BUFFER: i32 = 32768;
const STDERR_BUFFER_END: i32 = 65536;
/// The longest UTF-8 encoding of a code point.
const MAX_CHAR_BYTES: i32 = 4;
const STDIN: i32 = 0;
const STDOUT: i32 = 1;
const STDERR: i32 = 2;
/// The file type that WASI gives a terminal.
const CHARACTER_DEVICE: i32 = 2;
/// The `st_blksize` of Linux for a terminal, and for a pipe or a file.
/// WASI does not give it, and another file system may have another one.
const TERMINAL_BLOCK: i32 = 1024;
const BLOCK: i32 = 4096;

/// The UTF-8 bytes of each length, as (shift, mark) for the lead byte and
/// the continuation bytes after it.
const ENCODINGS: [(i32, &[(i32, i32)]); 4] = [
    (0x80, &[(0, 0x00)]),
    (0x800, &[(6, 0xC0), (0, 0x80)]),
    (0x10000, &[(12, 0xE0), (6, 0x80), (0, 0x80)]),
    (0x110000, &[(18, 0xF0), (12, 0x80), (6, 0x80), (0, 0x80)]),
];

pub(crate) struct Host {
    /// `(func)`, which the program calls before anything else.
    pub start: FuncIdx,
    /// `(func (param i32))`, which adds a code point to the write that is
    /// going on.
    pub write_char: FuncIdx,
    /// The address of [`SCRATCH_SIZE`] bytes where the module and a builtin
    /// pass values to each other.
    pub scratch: i32,
    /// The first address after the area of the host, where the memory is
    /// free up to its end, and grows.
    pub free: i32,
    /// `(func)`, which ends a write, as one call of `write` in CPython.
    pub end_write: FuncIdx,
    /// The global with the error of WASI of the write that failed, and 0
    /// when none did since the program last read it. A write after a
    /// failure does nothing until the program reads it.
    pub error: GlobalIdx,
    /// `(func (result i32))`, which flushes the standard output and returns
    /// the error of WASI, or 0.
    pub flush: FuncIdx,
    /// `(func (result i32))`, the `flush_io` of CPython after the code of
    /// the module, which flushes the standard error and then the standard
    /// output, and returns the error of WASI of the standard output, or 0.
    pub flush_io: FuncIdx,
    /// `(func)`, which sends what comes after it to the standard error.
    pub to_stderr: FuncIdx,
    /// `(func)`, which flushes the standard error and sends what comes after
    /// it to the standard output again.
    pub to_stdout: FuncIdx,
    /// `(func)`, which flushes the standard error when what went to it has
    /// a `\n` or a `\r`, and sends what comes after it to the standard
    /// output again.
    pub to_stdout_line: FuncIdx,
    /// What a program that captures its output has for it.
    pub capture: Option<Capture>,
    /// `(func (param i32))`, which flushes the standard error and ends the
    /// program with the exit code.
    pub exit: FuncIdx,
    /// The functions of the arguments, when the program reads them.
    pub args: Option<Args>,
    /// `(func (result i32 i32))`, when the program reads the standard
    /// input, which reads it to its end and gives the address and the
    /// length of its bytes. The bytes are in the free memory, where the next
    /// use of it writes.
    pub read_stdin: Option<FuncIdx>,
}

/// The functions that give the arguments of the program.
#[derive(Clone, Copy)]
pub(crate) struct Args {
    /// `(func (result i32))`, which gives the number of arguments.
    pub count: FuncIdx,
    /// `(func (param $index i32) (result i32 i32))`, which gives the
    /// address and the length of the bytes of the argument at the index.
    /// The bytes are in the free memory, where the next use of it writes.
    pub bytes: FuncIdx,
}

/// How a program sends what it writes to the standard output to a buffer.
#[derive(Clone, Copy)]
pub(crate) struct Capture {
    /// The global that is 1 while a write goes to the buffer.
    pub on: GlobalIdx,
    /// `(func (param i32))`, which adds a code point to the buffer. The
    /// representation of `str` defines it.
    pub char: FuncIdx,
}

/// The globals of the buffers.
struct State {
    error: GlobalIdx,
    /// 1 when the standard output is a terminal, and 0 otherwise.
    terminal: GlobalIdx,
    /// The size of the buffer of the `BufferedWriter`.
    block: GlobalIdx,
    /// The bytes of `BUFFERED` from `written` to `buffered` wait for the
    /// host. `written` passes 0 when a flush fails after a partial write.
    written: GlobalIdx,
    buffered: GlobalIdx,
    /// The bytes of `PENDING` before the write that is going on.
    pending: GlobalIdx,
    /// The bytes of `PENDING`, with the ones of the write that is going on.
    end: GlobalIdx,
    /// 1 when the write that is going on has `CHUNK` bytes, and goes to the
    /// host as `PENDING` fills.
    direct: GlobalIdx,
    /// 1 when the write that is going on has a `\n` or a `\r`.
    newline: GlobalIdx,
    /// 1 after [`Host::to_stderr`].
    to_stderr: GlobalIdx,
    capture: Option<Capture>,
    /// The bytes of `STDERR_BUFFER`.
    stderr_end: GlobalIdx,
    /// 1 when `STDERR_BUFFER` has a `\n` or a `\r`.
    stderr_newline: GlobalIdx,
}

/// The functions that the others call.
struct Funcs {
    write_all: FuncIdx,
    flush_buffered: FuncIdx,
    write_buffered: FuncIdx,
    flush_pending: FuncIdx,
    fail: FuncIdx,
    flush_stderr: FuncIdx,
}

impl Host {
    /// The host of a module, which captures its output when `capture` is
    /// `true`, and imports what `wasi` asks for.
    pub fn new(m: &mut ModuleState, capture: bool, wasi: Wasi) -> Self {
        let fd_write_ty = m.func_type(
            &[ValType::I32, ValType::I32, ValType::I32, ValType::I32],
            &[ValType::I32],
        );
        let fd_write = m.import_func("wasi_snapshot_preview1", "fd_write", fd_write_ty);
        let fdstat_ty = m.func_type(&[ValType::I32, ValType::I32], &[ValType::I32]);
        let fd_fdstat_get = m.import_func("wasi_snapshot_preview1", "fd_fdstat_get", fdstat_ty);
        let proc_exit_ty = m.func_type(&[ValType::I32], &[]);
        let proc_exit = m.import_func("wasi_snapshot_preview1", "proc_exit", proc_exit_ty);
        let fd_read = wasi.stdin.then(|| {
            let ty = m.func_type(&[ValType::I32; 4], &[ValType::I32]);
            m.import_func("wasi_snapshot_preview1", "fd_read", ty)
        });
        let args_imports = wasi.args.then(|| {
            let ty = m.func_type(&[ValType::I32, ValType::I32], &[ValType::I32]);
            let sizes_get = m.import_func("wasi_snapshot_preview1", "args_sizes_get", ty);
            let get = m.import_func("wasi_snapshot_preview1", "args_get", ty);
            (sizes_get, get)
        });
        // WASI reads the buffers from the memory the module exports by this name.
        m.memory("memory", at(STDERR_BUFFER_END));
        let capture = capture.then(|| {
            let ty = m.func_type(&[ValType::I32], &[]);
            Capture {
                on: m.global(ValType::I32, &ConstExpr::i32_const(0)),
                char: m.reserve(ty),
            }
        });
        let mut global = |init| m.global(ValType::I32, &ConstExpr::i32_const(init));
        let s = State {
            error: global(0),
            terminal: global(0),
            block: global(BLOCK),
            written: global(0),
            buffered: global(0),
            pending: global(0),
            end: global(0),
            direct: global(0),
            newline: global(0),
            to_stderr: global(0),
            capture,
            stderr_end: global(0),
            stderr_newline: global(0),
        };
        let write_once = add_write_once(m, fd_write);
        let write_all = add_write_all(m, write_once);
        let flush_buffered = add_flush_buffered(m, &s, write_once);
        let write_buffered = add_write_buffered(m, &s, write_once, flush_buffered);
        let flush_pending = add_flush_pending(m, &s, write_buffered);
        let fail = add_fail(m, &s);
        let flush_stderr = add_flush_stderr(m, &s, write_all);
        let funcs = Funcs {
            write_all,
            flush_buffered,
            write_buffered,
            flush_pending,
            fail,
            flush_stderr,
        };
        Host {
            start: add_start(m, &s, fd_fdstat_get),
            write_char: add_write_char(m, &s, &funcs),
            scratch: at(SCRATCH),
            free: at(STDERR_BUFFER_END),
            end_write: add_end_write(m, &s, &funcs),
            error: s.error,
            flush: add_flush(m, &funcs),
            flush_io: add_flush_io(m, &funcs),
            to_stderr: add_to_stderr(m, &s),
            to_stdout: add_to_stdout(m, &s, &funcs),
            to_stdout_line: add_to_stdout_line(m, &s, &funcs),
            capture,
            exit: add_exit(m, &funcs, proc_exit),
            args: args_imports.map(|(sizes_get, get)| Args {
                count: add_arg_count(m, sizes_get),
                bytes: add_arg_bytes(m, sizes_get, get),
            }),
            read_stdin: fd_read.map(|fd_read| add_read_stdin(m, fd_read)),
        }
    }
}

/// Pops a number of bytes and grows the memory so that they fit from
/// `free`, the address of [`Host::free`]. A memory that cannot grow stops
/// the program with a trap.
pub(crate) fn reserve(f: &mut FuncState, free: i32) {
    let pages = f.temp(ValType::I32);
    f.ins()
        .i32_const(free)
        .i32_add()
        .i32_const(0xFFFF)
        .i32_add()
        .i32_const(16)
        .i32_shr_u()
        .memory_size(0)
        .i32_sub()
        .local_tee(pages)
        .i32_const(0)
        .i32_gt_s();
    f.if_(BlockType::Empty);
    f.ins()
        .local_get(pages)
        .memory_grow(0)
        .i32_const(-1)
        .i32_eq();
    f.if_(BlockType::Empty);
    f.ins().unreachable();
    f.end();
    f.end();
    f.free(pages);
}

/// The address of `offset` in the area of the host.
fn at(offset: i32) -> i32 {
    free_memory() + offset
}

fn mem(offset: i32, align: u32) -> MemArg {
    MemArg {
        offset: u64::try_from(offset).expect("a positive offset"),
        align,
        target: MemArgTarget::Memory(0),
        ordering: None,
    }
}

/// Adds `delta`, which the code before it pushed, to `global`.
fn add_to(f: &mut FuncState, global: GlobalIdx) {
    f.ins().global_get(global).i32_add().global_set(global);
}

/// `(func)`, which asks WASI whether the standard output is a terminal, as
/// CPython does for its buffers.
fn add_start(m: &mut ModuleState, s: &State, fd_fdstat_get: FuncIdx) -> FuncIdx {
    let ty = m.func_type(&[], &[]);
    let mut f = FuncState::new(0);
    f.ins()
        .i32_const(STDOUT)
        .i32_const(at(FDSTAT))
        .call(fd_fdstat_get)
        .i32_eqz()
        .i32_const(at(FDSTAT))
        .i32_load8_u(mem(0, 0))
        .i32_const(CHARACTER_DEVICE)
        .i32_eq()
        .i32_and()
        .global_set(s.terminal)
        .global_get(s.terminal);
    f.if_(BlockType::Result(ValType::I32));
    f.ins().i32_const(TERMINAL_BLOCK);
    f.else_();
    f.ins().i32_const(BLOCK);
    f.end();
    f.ins().global_set(s.block);
    m.add_func(ty, f.finish())
}

/// `(func (param $fd i32) (param $ptr i32) (param $len i32) (result i32))`,
/// which asks WASI once to write the bytes. It returns how many the host
/// wrote, or the error of WASI as a negative number.
fn add_write_once(m: &mut ModuleState, fd_write: FuncIdx) -> FuncIdx {
    let ty = m.func_type(&[ValType::I32; 3], &[ValType::I32]);
    let mut f = FuncState::new(3);
    let (fd, ptr, len) = (f.param(0), f.param(1), f.param(2));
    let error = f.local(ValType::I32);
    f.ins()
        .i32_const(0)
        .local_get(ptr)
        .i32_store(mem(at(IOVEC), 2))
        .i32_const(0)
        .local_get(len)
        .i32_store(mem(at(IOVEC) + 4, 2))
        .local_get(fd)
        .i32_const(at(IOVEC))
        .i32_const(1)
        .i32_const(at(NWRITTEN))
        .call(fd_write)
        .local_tee(error);
    f.if_(BlockType::Result(ValType::I32));
    f.ins().i32_const(0).local_get(error).i32_sub();
    f.else_();
    f.ins().i32_const(0).i32_load(mem(at(NWRITTEN), 2));
    f.end();
    m.add_func(ty, f.finish())
}

/// `(func (param $fd i32) (param $ptr i32) (param $len i32) (result i32))`,
/// which asks WASI again until it wrote every byte, and returns the error
/// of WASI, or 0.
fn add_write_all(m: &mut ModuleState, write_once: FuncIdx) -> FuncIdx {
    let ty = m.func_type(&[ValType::I32; 3], &[ValType::I32]);
    let mut f = FuncState::new(3);
    let (fd, ptr, len) = (f.param(0), f.param(1), f.param(2));
    let n = f.local(ValType::I32);
    let done = f.block(BlockType::Empty);
    let rest = f.loop_(BlockType::Empty);
    f.ins().local_get(len).i32_eqz();
    f.br_if(done);
    f.ins()
        .local_get(fd)
        .local_get(ptr)
        .local_get(len)
        .call(write_once)
        .local_tee(n)
        .i32_const(0)
        .i32_lt_s();
    f.if_(BlockType::Empty);
    f.ins().i32_const(0).local_get(n).i32_sub().return_();
    f.end();
    f.ins()
        .local_get(ptr)
        .local_get(n)
        .i32_add()
        .local_set(ptr)
        .local_get(len)
        .local_get(n)
        .i32_sub()
        .local_set(len);
    f.br(rest);
    f.end();
    f.end();
    f.ins().i32_const(0);
    m.add_func(ty, f.finish())
}

/// `(func (result i32))`, the `flush` of the `BufferedWriter`, which returns
/// the error of WASI, or 0. A failure keeps the bytes that the host did not
/// take.
fn add_flush_buffered(m: &mut ModuleState, s: &State, write_once: FuncIdx) -> FuncIdx {
    let ty = m.func_type(&[], &[ValType::I32]);
    let mut f = FuncState::new(0);
    let n = f.local(ValType::I32);
    let done = f.block(BlockType::Empty);
    let rest = f.loop_(BlockType::Empty);
    f.ins()
        .global_get(s.written)
        .global_get(s.buffered)
        .i32_ge_s();
    f.br_if(done);
    f.ins()
        .i32_const(STDOUT)
        .i32_const(at(BUFFERED))
        .global_get(s.written)
        .i32_add()
        .global_get(s.buffered)
        .global_get(s.written)
        .i32_sub()
        .call(write_once)
        .local_tee(n)
        .i32_const(0)
        .i32_lt_s();
    f.if_(BlockType::Empty);
    f.ins().i32_const(0).local_get(n).i32_sub().return_();
    f.end();
    f.ins().local_get(n);
    add_to(&mut f, s.written);
    f.br(rest);
    f.end();
    f.end();
    f.ins()
        .i32_const(0)
        .global_set(s.written)
        .i32_const(0)
        .global_set(s.buffered)
        .i32_const(0);
    m.add_func(ty, f.finish())
}

/// `(func (param $ptr i32) (param $len i32) (result i32))`, the `write` of
/// the `BufferedWriter`, which returns the error of WASI, or 0. Bytes that
/// fit stay in the buffer. Otherwise the buffer goes to the host, and then
/// the bytes themselves, as long as they fill a block.
fn add_write_buffered(
    m: &mut ModuleState,
    s: &State,
    write_once: FuncIdx,
    flush_buffered: FuncIdx,
) -> FuncIdx {
    let ty = m.func_type(&[ValType::I32; 2], &[ValType::I32]);
    let mut f = FuncState::new(2);
    let (ptr, len) = (f.param(0), f.param(1));
    let n = f.local(ValType::I32);
    f.ins()
        .local_get(len)
        .global_get(s.block)
        .global_get(s.buffered)
        .i32_sub()
        .i32_le_s()
        .local_get(len)
        .global_get(s.block)
        .i32_lt_s()
        .i32_and();
    f.if_(BlockType::Empty);
    f.ins()
        .i32_const(at(BUFFERED))
        .global_get(s.buffered)
        .i32_add()
        .local_get(ptr)
        .local_get(len)
        .memory_copy(0, 0)
        .local_get(len);
    add_to(&mut f, s.buffered);
    f.ins().i32_const(0).return_();
    f.end();
    f.ins().call(flush_buffered).local_tee(n);
    f.if_(BlockType::Empty);
    f.ins().local_get(n).return_();
    f.end();
    let done = f.block(BlockType::Empty);
    let rest = f.loop_(BlockType::Empty);
    f.ins().local_get(len).global_get(s.block).i32_lt_s();
    f.br_if(done);
    f.ins()
        .i32_const(STDOUT)
        .local_get(ptr)
        .local_get(len)
        .call(write_once)
        .local_tee(n)
        .i32_const(0)
        .i32_lt_s();
    f.if_(BlockType::Empty);
    f.ins().i32_const(0).local_get(n).i32_sub().return_();
    f.end();
    f.ins()
        .local_get(ptr)
        .local_get(n)
        .i32_add()
        .local_set(ptr)
        .local_get(len)
        .local_get(n)
        .i32_sub()
        .local_set(len);
    f.br(rest);
    f.end();
    f.end();
    f.ins()
        .i32_const(at(BUFFERED))
        .local_get(ptr)
        .local_get(len)
        .memory_copy(0, 0)
        .i32_const(0)
        .global_set(s.written)
        .local_get(len)
        .global_set(s.buffered)
        .i32_const(0);
    m.add_func(ty, f.finish())
}

/// `(func (result i32))`, the `_textiowrapper_writeflush` of CPython, which
/// passes `PENDING` to the `BufferedWriter` and returns the error of WASI,
/// or 0. `PENDING` ends empty even when the write fails.
fn add_flush_pending(m: &mut ModuleState, s: &State, write_buffered: FuncIdx) -> FuncIdx {
    let ty = m.func_type(&[], &[ValType::I32]);
    let mut f = FuncState::new(0);
    let len = f.local(ValType::I32);
    f.ins()
        .global_get(s.end)
        .local_set(len)
        .i32_const(0)
        .global_set(s.end)
        .i32_const(0)
        .global_set(s.pending)
        .local_get(len)
        .i32_eqz();
    f.if_(BlockType::Empty);
    f.ins().i32_const(0).return_();
    f.end();
    f.ins()
        .i32_const(at(PENDING))
        .local_get(len)
        .call(write_buffered);
    m.add_func(ty, f.finish())
}

/// `(func (param i32))`, which keeps the error of WASI and drops the write
/// that is going on, as CPython drops the text of a write that fails.
fn add_fail(m: &mut ModuleState, s: &State) -> FuncIdx {
    let ty = m.func_type(&[ValType::I32], &[]);
    let mut f = FuncState::new(1);
    let error = f.param(0);
    f.ins()
        .local_get(error)
        .global_set(s.error)
        .i32_const(0)
        .global_set(s.end)
        .i32_const(0)
        .global_set(s.pending)
        .i32_const(0)
        .global_set(s.direct);
    m.add_func(ty, f.finish())
}

/// `(func)`, which sends `STDERR_BUFFER` to the host. CPython ignores an
/// error of the standard error.
fn add_flush_stderr(m: &mut ModuleState, s: &State, write_all: FuncIdx) -> FuncIdx {
    let ty = m.func_type(&[], &[]);
    let mut f = FuncState::new(0);
    f.ins()
        .i32_const(STDERR)
        .i32_const(at(STDERR_BUFFER))
        .global_get(s.stderr_end)
        .call(write_all)
        .drop()
        .i32_const(0)
        .global_set(s.stderr_end)
        .i32_const(0)
        .global_set(s.stderr_newline);
    m.add_func(ty, f.finish())
}

/// Stores the UTF-8 bytes of the code point in `c` at the address in
/// `addr`, and sets `n` to their number.
fn encode(f: &mut FuncState, c: LocalIdx, addr: LocalIdx, n: LocalIdx) {
    let done = f.block(BlockType::Empty);
    for (limit, bytes) in ENCODINGS {
        f.ins().local_get(c).i32_const(limit).i32_lt_u();
        f.if_(BlockType::Empty);
        for (offset, (shift, mark)) in bytes.iter().enumerate() {
            let mut ins = f.ins();
            ins.local_get(addr).local_get(c);
            if *shift > 0 {
                ins.i32_const(*shift).i32_shr_u();
            }
            // The lead byte of a one-byte encoding is the code point itself.
            if *mark != 0 {
                ins.i32_const(0x3F).i32_and().i32_const(*mark).i32_or();
            }
            ins.i32_store8(mem(i32::try_from(offset).expect("at most 4 bytes"), 0));
        }
        f.ins()
            .i32_const(i32::try_from(bytes.len()).expect("at most 4 bytes"))
            .local_set(n);
        f.br(done);
        f.end();
    }
    f.ins().unreachable();
    f.end();
}

/// Pushes 1 when the code point in `c` is a `\n` or a `\r`, and 0
/// otherwise.
fn is_newline(f: &mut FuncState, c: LocalIdx) {
    f.ins()
        .local_get(c)
        .i32_const('\n' as i32)
        .i32_eq()
        .local_get(c)
        .i32_const('\r' as i32)
        .i32_eq()
        .i32_or();
}

/// The function that adds a code point to the write that is going on.
fn add_write_char(m: &mut ModuleState, s: &State, funcs: &Funcs) -> FuncIdx {
    let ty = m.func_type(&[ValType::I32], &[]);
    let mut f = FuncState::new(1);
    let c = f.param(0);
    let addr = f.local(ValType::I32);
    let n = f.local(ValType::I32);
    let error = f.local(ValType::I32);

    f.ins().global_get(s.to_stderr);
    f.if_(BlockType::Empty);
    f.ins()
        .global_get(s.stderr_end)
        .i32_const(STDERR_BUFFER_END - STDERR_BUFFER - MAX_CHAR_BYTES)
        .i32_gt_u();
    f.if_(BlockType::Empty);
    f.ins().call(funcs.flush_stderr);
    f.end();
    f.ins()
        .i32_const(at(STDERR_BUFFER))
        .global_get(s.stderr_end)
        .i32_add()
        .local_set(addr);
    encode(&mut f, c, addr, n);
    f.ins().local_get(n);
    add_to(&mut f, s.stderr_end);
    is_newline(&mut f, c);
    f.if_(BlockType::Empty);
    f.ins().i32_const(1).global_set(s.stderr_newline);
    f.end();
    f.ins().return_();
    f.end();

    if let Some(capture) = &s.capture {
        f.ins().global_get(capture.on);
        f.if_(BlockType::Empty);
        f.ins().local_get(c).call(capture.char).return_();
        f.end();
    }
    f.ins().global_get(s.error);
    f.if_(BlockType::Empty);
    f.ins().return_();
    f.end();
    f.ins()
        .i32_const(at(PENDING))
        .global_get(s.end)
        .i32_add()
        .local_set(addr);
    encode(&mut f, c, addr, n);
    f.ins().local_get(n);
    add_to(&mut f, s.end);
    is_newline(&mut f, c);
    f.if_(BlockType::Empty);
    f.ins().i32_const(1).global_set(s.newline);
    f.end();

    // A write with `CHUNK` bytes goes to the host as `PENDING` fills.
    f.ins().global_get(s.direct);
    f.if_(BlockType::Empty);
    f.ins().global_get(s.end).i32_const(2 * CHUNK).i32_ge_u();
    f.if_(BlockType::Empty);
    f.ins()
        .i32_const(STDOUT)
        .i32_const(at(PENDING))
        .global_get(s.end)
        .call(funcs.write_all)
        .local_set(error)
        .i32_const(0)
        .global_set(s.end)
        .local_get(error);
    f.if_(BlockType::Empty);
    f.ins().local_get(error).call(funcs.fail);
    f.end();
    f.end();
    f.ins().return_();
    f.end();

    f.ins()
        .global_get(s.end)
        .global_get(s.pending)
        .i32_sub()
        .i32_const(CHUNK)
        .i32_lt_u();
    f.if_(BlockType::Empty);
    f.ins().return_();
    f.end();
    // The write has `CHUNK` bytes, so CPython passes the text before it to
    // the `BufferedWriter` on its own. The write comes next, and it is too
    // large for the buffer, so the buffer goes to the host first.
    f.ins().global_get(s.pending);
    f.if_(BlockType::Empty);
    f.ins()
        .i32_const(at(PENDING))
        .global_get(s.pending)
        .call(funcs.write_buffered)
        .local_tee(error);
    f.if_(BlockType::Empty);
    f.ins().local_get(error).call(funcs.fail).return_();
    f.end();
    f.ins()
        .i32_const(at(PENDING))
        .i32_const(at(PENDING))
        .global_get(s.pending)
        .i32_add()
        .global_get(s.end)
        .global_get(s.pending)
        .i32_sub()
        .memory_copy(0, 0)
        .global_get(s.end)
        .global_get(s.pending)
        .i32_sub()
        .global_set(s.end)
        .i32_const(0)
        .global_set(s.pending);
    f.end();
    f.ins().call(funcs.flush_buffered).local_tee(error);
    f.if_(BlockType::Empty);
    f.ins().local_get(error).call(funcs.fail).return_();
    f.end();
    f.ins().i32_const(1).global_set(s.direct);
    m.add_func(ty, f.finish())
}

/// The function that ends a write, as the end of `TextIOWrapper.write`.
fn add_end_write(m: &mut ModuleState, s: &State, funcs: &Funcs) -> FuncIdx {
    let ty = m.func_type(&[], &[]);
    let mut f = FuncState::new(0);
    let error = f.local(ValType::I32);
    let done = f.block(BlockType::Empty);
    f.ins().global_get(s.to_stderr).global_get(s.error).i32_or();
    if let Some(capture) = &s.capture {
        f.ins().global_get(capture.on).i32_or();
    }
    f.br_if(done);

    f.ins().global_get(s.direct);
    f.if_(BlockType::Empty);
    f.ins()
        .i32_const(STDOUT)
        .i32_const(at(PENDING))
        .global_get(s.end)
        .call(funcs.write_all)
        .local_set(error)
        .i32_const(0)
        .global_set(s.end)
        .i32_const(0)
        .global_set(s.direct)
        .local_get(error);
    f.if_(BlockType::Empty);
    f.ins().local_get(error).call(funcs.fail);
    f.end();
    f.br(done);
    f.end();

    // A terminal flushes both buffers at each line.
    f.ins()
        .global_get(s.end)
        .i32_const(CHUNK)
        .i32_ge_u()
        .global_get(s.terminal)
        .global_get(s.newline)
        .i32_and()
        .i32_or();
    f.if_(BlockType::Empty);
    f.ins().call(funcs.flush_pending).local_tee(error);
    f.if_(BlockType::Empty);
    f.ins().local_get(error).call(funcs.fail);
    f.br(done);
    f.end();
    f.ins()
        .global_get(s.terminal)
        .global_get(s.newline)
        .i32_and();
    f.if_(BlockType::Empty);
    f.ins().call(funcs.flush_buffered).local_tee(error);
    f.if_(BlockType::Empty);
    f.ins().local_get(error).call(funcs.fail);
    f.end();
    f.end();
    f.br(done);
    f.end();
    f.ins().global_get(s.end).global_set(s.pending);
    f.end();
    f.ins().i32_const(0).global_set(s.newline);
    m.add_func(ty, f.finish())
}

/// The `flush` of `sys.stdout`, which passes `PENDING` to the
/// `BufferedWriter` and then flushes it.
fn add_flush(m: &mut ModuleState, funcs: &Funcs) -> FuncIdx {
    let ty = m.func_type(&[], &[ValType::I32]);
    let mut f = FuncState::new(0);
    let error = f.local(ValType::I32);
    f.ins().call(funcs.flush_pending).local_tee(error).i32_eqz();
    f.if_(BlockType::Empty);
    f.ins().call(funcs.flush_buffered).local_set(error);
    f.end();
    f.ins().local_get(error);
    m.add_func(ty, f.finish())
}

fn add_flush_io(m: &mut ModuleState, funcs: &Funcs) -> FuncIdx {
    let ty = m.func_type(&[], &[ValType::I32]);
    let mut f = FuncState::new(0);
    let error = f.local(ValType::I32);
    f.ins()
        .call(funcs.flush_stderr)
        .call(funcs.flush_pending)
        .local_tee(error)
        .i32_eqz();
    f.if_(BlockType::Empty);
    f.ins().call(funcs.flush_buffered).local_set(error);
    f.end();
    f.ins().local_get(error);
    m.add_func(ty, f.finish())
}

fn add_to_stderr(m: &mut ModuleState, s: &State) -> FuncIdx {
    let ty = m.func_type(&[], &[]);
    let mut f = FuncState::new(0);
    f.ins().i32_const(1).global_set(s.to_stderr);
    m.add_func(ty, f.finish())
}

fn add_to_stdout(m: &mut ModuleState, s: &State, funcs: &Funcs) -> FuncIdx {
    let ty = m.func_type(&[], &[]);
    let mut f = FuncState::new(0);
    f.ins()
        .call(funcs.flush_stderr)
        .i32_const(0)
        .global_set(s.to_stderr);
    m.add_func(ty, f.finish())
}

/// Asks WASI for the sizes of the arguments, at `ARGS_SIZES`.
fn args_sizes(f: &mut FuncState, sizes_get: FuncIdx) {
    f.ins()
        .i32_const(at(ARGS_SIZES))
        .i32_const(at(ARGS_SIZES) + 4)
        .call(sizes_get)
        .drop();
}

fn add_arg_count(m: &mut ModuleState, sizes_get: FuncIdx) -> FuncIdx {
    let ty = m.func_type(&[], &[ValType::I32]);
    let mut f = FuncState::new(0);
    args_sizes(&mut f, sizes_get);
    f.ins().i32_const(0).i32_load(mem(at(ARGS_SIZES), 2));
    m.add_func(ty, f.finish())
}

/// The function of [`Args::bytes`]. WASI writes the address of each
/// argument at the free memory, and the bytes of the arguments after the
/// addresses, each one with a 0 at the end.
fn add_arg_bytes(m: &mut ModuleState, sizes_get: FuncIdx, get: FuncIdx) -> FuncIdx {
    let ty = m.func_type(&[ValType::I32], &[ValType::I32, ValType::I32]);
    let mut f = FuncState::new(1);
    let index = f.param(0);
    let (addresses, start, end) = (
        f.local(ValType::I32),
        f.local(ValType::I32),
        f.local(ValType::I32),
    );
    let free = at(STDERR_BUFFER_END);
    args_sizes(&mut f, sizes_get);
    f.ins()
        .i32_const(0)
        .i32_load(mem(at(ARGS_SIZES), 2))
        .i32_const(2)
        .i32_shl()
        .local_tee(addresses)
        .i32_const(0)
        .i32_load(mem(at(ARGS_SIZES) + 4, 2))
        .i32_add();
    reserve(&mut f, free);
    f.ins()
        .i32_const(free)
        .i32_const(free)
        .local_get(addresses)
        .i32_add()
        .call(get)
        .drop()
        .local_get(index)
        .i32_const(2)
        .i32_shl()
        .i32_load(mem(free, 2))
        .local_tee(start)
        .local_set(end);
    let done = f.block(BlockType::Empty);
    let again = f.loop_(BlockType::Empty);
    f.ins().local_get(end).i32_load8_u(mem(0, 0)).i32_eqz();
    f.br_if(done);
    f.ins().local_get(end).i32_const(1).i32_add().local_set(end);
    f.br(again);
    f.end();
    f.end();
    f.ins()
        .local_get(start)
        .local_get(end)
        .local_get(start)
        .i32_sub();
    m.add_func(ty, f.finish())
}

fn add_to_stdout_line(m: &mut ModuleState, s: &State, funcs: &Funcs) -> FuncIdx {
    let ty = m.func_type(&[], &[]);
    let mut f = FuncState::new(0);
    f.ins().global_get(s.stderr_newline);
    f.if_(BlockType::Empty);
    f.ins().call(funcs.flush_stderr);
    f.end();
    f.ins().i32_const(0).global_set(s.to_stderr);
    m.add_func(ty, f.finish())
}

/// The function of [`Host::read_stdin`]. Each read asks for `BLOCK`
/// bytes after the ones before it, in memory that grows. A read of no
/// bytes is the end of the input, and so is an error of WASI.
fn add_read_stdin(m: &mut ModuleState, fd_read: FuncIdx) -> FuncIdx {
    let ty = m.func_type(&[], &[ValType::I32, ValType::I32]);
    let mut f = FuncState::new(0);
    let len = f.local(ValType::I32);
    let free = at(STDERR_BUFFER_END);
    let done = f.block(BlockType::Empty);
    let again = f.loop_(BlockType::Empty);
    f.ins().local_get(len).i32_const(BLOCK).i32_add();
    reserve(&mut f, free);
    f.ins()
        .i32_const(0)
        .i32_const(free)
        .local_get(len)
        .i32_add()
        .i32_store(mem(at(IOVEC), 2))
        .i32_const(0)
        .i32_const(BLOCK)
        .i32_store(mem(at(IOVEC) + 4, 2))
        .i32_const(STDIN)
        .i32_const(at(IOVEC))
        .i32_const(1)
        .i32_const(at(NWRITTEN))
        .call(fd_read);
    f.br_if(done);
    f.ins()
        .i32_const(0)
        .i32_load(mem(at(NWRITTEN), 2))
        .i32_eqz();
    f.br_if(done);
    f.ins()
        .local_get(len)
        .i32_const(0)
        .i32_load(mem(at(NWRITTEN), 2))
        .i32_add()
        .local_set(len);
    f.br(again);
    f.end();
    f.end();
    f.ins().i32_const(free).local_get(len);
    m.add_func(ty, f.finish())
}

fn add_exit(m: &mut ModuleState, funcs: &Funcs, proc_exit: FuncIdx) -> FuncIdx {
    let ty = m.func_type(&[ValType::I32], &[]);
    let mut f = FuncState::new(1);
    let code = f.param(0);
    f.ins()
        .call(funcs.flush_stderr)
        .local_get(code)
        .call(proc_exit)
        .unreachable();
    m.add_func(ty, f.finish())
}
