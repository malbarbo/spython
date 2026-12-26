// Runs the compiled module that the first argument names, as `wasmtime run`
// does. The second argument is the first argument of the program, as
// `--argv0` of wasmtime, and the program gets the rest after it. The module
// imports `fd_write`, `fd_fdstat_get`, `proc_exit`, `args_get` and `fd_read`
// from WASI. It needs `--allow-read` and `--allow-env=WASI_TIMES`.
//
// A trap of V8 that the compiler gives a traceback, a full stack or an
// array too large, ends the run with 1 and a last line on the standard
// error, as `wasm trap: stack 0x240d 0x240d`: the kind of trap, then the
// offset in the module of each wasm frame that ran, from the innermost. The
// compiler reads that line, and only this file reads the errors of V8.
//
// With a non-empty `WASI_TIMES` in the environment, it writes to the
// standard error, at the end, the times of the parts of the start of the
// program, in milliseconds from the time origin of `performance`, which
// deno sets shortly before it runs this script.

// The frames of a trap, every one of them, not the 10 of the default. The
// limit is of V8, and `deno check` of this file with the files of the page
// has no type for it.
(Error as { stackTraceLimit?: number }).stackTraceLimit = Infinity;

const STDIN = 0;
const STDOUT = 1;
const STDERR = 2;
const WASI_ESUCCESS = 0;
const WASI_EBADF = 8;
const WASI_EIO = 29;
const WASI_EISDIR = 31;
const WASI_ENOSPC = 51;
const WASI_EPIPE = 64;
const WASI_FILETYPE_CHARACTER_DEVICE = 2;

/** What `proc_exit` throws, so that `_start` stops where it calls it. */
class Exit {
  constructor(readonly code: number) {}
}

const times: Map<string, number> | null = Deno.env.get("WASI_TIMES")
  ? new Map()
  : null;

/** Notes in `times` that the part `name` ends now. */
function mark(name: string) {
  if (times !== null && !times.has(name)) {
    times.set(name, performance.now());
  }
}

/**
 * Notes the end of the run, and writes `times` to the standard error in
 * one line.
 */
function endTimes() {
  mark("end");
  if (times === null) {
    return;
  }
  const parts = [...times].map(([name, time]) => `${name}=${time.toFixed(1)}`);
  console.error(`wasi_times: ${parts.join(" ")}`);
}

/** The arguments of the program, each one in UTF-8 with a 0 at the end. */
const args = Deno.args.slice(1).map((arg) =>
  new TextEncoder().encode(arg + "\0")
);

const wasi = {
  fd_write(fd: number, iovs: number, count: number, written: number): number {
    mark("first_write");
    const out = fd === STDOUT
      ? Deno.stdout
      : fd === STDERR
      ? Deno.stderr
      : null;
    if (out === null) {
      return WASI_EBADF;
    }
    const view = new DataView(memory.buffer);
    let total = 0;
    for (let i = 0; i < count; i++) {
      const start = view.getUint32(iovs + 8 * i, true);
      const length = view.getUint32(iovs + 8 * i + 4, true);
      const bytes = new Uint8Array(memory.buffer, start, length);
      try {
        for (let done = 0; done < length;) {
          done += out.writeSync(bytes.subarray(done));
        }
      } catch (error) {
        return wasiError(error);
      }
      total += length;
    }
    view.setUint32(written, total, true);
    return WASI_ESUCCESS;
  },
  fd_fdstat_get(fd: number, stat: number): number {
    const out = fd === STDOUT
      ? Deno.stdout
      : fd === STDERR
      ? Deno.stderr
      : null;
    if (out === null) {
      return WASI_EBADF;
    }
    // wasmtime gives a terminal as a character device, and anything else
    // as a file of unknown type, which is 0.
    new Uint8Array(memory.buffer, stat, 24).fill(0);
    if (out.isTerminal()) {
      new DataView(memory.buffer).setUint8(
        stat,
        WASI_FILETYPE_CHARACTER_DEVICE,
      );
    }
    return WASI_ESUCCESS;
  },
  fd_read(fd: number, iovs: number, count: number, read: number): number {
    if (fd !== STDIN) {
      return WASI_EBADF;
    }
    const view = new DataView(memory.buffer);
    let total = 0;
    for (let i = 0; i < count; i++) {
      const start = view.getUint32(iovs + 8 * i, true);
      const length = view.getUint32(iovs + 8 * i + 4, true);
      let n: number | null;
      try {
        n = Deno.stdin.readSync(new Uint8Array(memory.buffer, start, length));
      } catch (error) {
        return wasiError(error);
      }
      total += n ?? 0;
      // A short read may be all that the input has for now.
      if (n === null || n < length) {
        break;
      }
    }
    view.setUint32(read, total, true);
    return WASI_ESUCCESS;
  },
  args_sizes_get(count: number, size: number): number {
    const view = new DataView(memory.buffer);
    view.setUint32(count, args.length, true);
    view.setUint32(
      size,
      args.reduce((total, arg) => total + arg.length, 0),
      true,
    );
    return WASI_ESUCCESS;
  },
  args_get(addresses: number, buffer: number): number {
    const view = new DataView(memory.buffer);
    for (const [i, arg] of args.entries()) {
      view.setUint32(addresses + 4 * i, buffer, true);
      new Uint8Array(memory.buffer, buffer, arg.length).set(arg);
      buffer += arg.length;
    }
    return WASI_ESUCCESS;
  },
  proc_exit(code: number): never {
    throw new Exit(code);
  },
};

/**
 * The error of WASI for `error`, of the ones the tests make: `ENOSPC` for a
 * full device, `EISDIR` for a read of a directory, and `EPIPE` for a pipe
 * that the reader closed. Any other one is `EIO`.
 */
function wasiError(error: unknown): number {
  const code = error instanceof Error && "code" in error ? error.code : null;
  if (code === "ENOSPC") {
    return WASI_ENOSPC;
  }
  if (code === "EISDIR") {
    return WASI_EISDIR;
  }
  if (code === "EPIPE") {
    return WASI_EPIPE;
  }
  return WASI_EIO;
}

/**
 * The kind of trap that `error` is, for the line of a trap: `stack` for a
 * full stack, `memory` for an array too large and `cast` for a value of
 * another type than the checker gives it; `null` for any other error.
 */
function trapKind(error: unknown): "stack" | "memory" | "cast" | null {
  if (
    error instanceof RangeError &&
    error.message === "Maximum call stack size exceeded"
  ) {
    return "stack";
  }
  if (error instanceof WebAssembly.RuntimeError) {
    switch (error.message) {
      case "requested new array is too large":
        return "memory";
      case "illegal cast":
      case "unreachable":
        return "cast";
    }
  }
  return null;
}

const bytes = await Deno.readFile(Deno.args[0]);
mark("read");
const module = await WebAssembly.compile(bytes);
mark("compile");
const instance = await WebAssembly.instantiate(module, {
  wasi_snapshot_preview1: wasi,
});
mark("instantiate");
const memory = instance.exports.memory as WebAssembly.Memory;
try {
  (instance.exports._start as () => void)();
} catch (error) {
  if (error instanceof Exit) {
    endTimes();
    Deno.exit(error.code);
  }
  // CPython loses the error of this flush too.
  (instance.exports.flush_io as () => number)();
  const kind = trapKind(error);
  if (kind === null) {
    throw error;
  }
  const offsets = [
    ...(error as Error).stack!.matchAll(/wasm-function\[\d+\]:(0x[0-9a-f]+)/g),
  ]
    .map((match) => match[1]);
  if (kind === "stack") {
    // V8 checks the stack at the entry of a function, so the innermost
    // frame of a full stack is a function that has not run, and the
    // traceback ends at the call in its caller.
    offsets.shift();
  }
  Deno.writeTextFileSync(
    `${Deno.args[0]}.trap`,
    `wasm trap: ${[kind, ...offsets].join(" ")}\n`,
  );
  Deno.exit(1);
}
endTimes();
