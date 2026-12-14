//! The traceback of a program that a trap stopped, in the runner of
//! `runner/wasi.ts` or in wasmtime.

use crate::Module;
use crate::cpython::traceback::uncaught;
use crate::cpython::{MEMORY_ERROR, Message, RECURSION_ERROR};

/// The kind of trap that stopped a program.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Trap {
    /// An allocation larger than the heap holds.
    Memory,
    /// Calls that filled the stack.
    Stack,
}

/// What wasmtime writes for an allocation larger than the GC heap holds,
/// and for one larger than any heap holds.
const OUT_OF_MEMORY: [&str; 2] = ["GC heap out of memory", "allocation size too large"];

/// What wasmtime writes when the calls fill the native stack.
const STACK_EXHAUSTED: [&str; 1] = ["call stack exhausted"];

impl Module {
    /// The traceback that CPython writes for a `MemoryError`, for the
    /// standard error of a run that stopped because the program asked for
    /// more memory than its heap holds.
    ///
    /// Returns `None` for any other error, and when the backtrace lacks a
    /// frame that the traceback needs.
    pub fn memory_error(&self, stderr: &str) -> Option<String> {
        self.uncaught_trap(stderr, Trap::Memory, &MEMORY_ERROR)
    }

    /// The traceback that CPython writes for a `RecursionError`, for the
    /// standard error of a run that stopped because the calls filled the
    /// native stack. A function with large frames fills it
    /// before the recursion limit, so the traceback has fewer frames than
    /// the one of CPython.
    ///
    /// Returns `None` for any other error, and when the backtrace lacks a
    /// frame that the traceback needs.
    pub fn recursion_error(&self, stderr: &str) -> Option<String> {
        self.uncaught_trap(stderr, Trap::Stack, &RECURSION_ERROR)
    }

    /// The traceback of the exception of `message`, for the standard error
    /// of a run that `kind` stopped.
    ///
    /// Returns `None` for any other error, when a frame stopped in code
    /// without a site, and when the backtrace lacks the frame of the
    /// module. The code that passes an exception on to the caller has no
    /// site, and neither has the code that builds the literals. Wasmtime
    /// keeps 20 frames of the backtrace unless `-D max-backtrace` asks for
    /// more.
    fn uncaught_trap(&self, stderr: &str, kind: Trap, message: &Message) -> Option<String> {
        let (trap, offsets) = runner_trap(stderr).or_else(|| wasmtime_trap(stderr))?;
        if trap != kind {
            return None;
        }
        let mut frames = Vec::new();
        let mut outermost = None;
        for offset in offsets {
            // A function of the runtime has no frame in the traceback.
            if !self.map.frames.iter().any(|code| code.contains(&offset)) {
                continue;
            }
            let site = self
                .map
                .sites
                .iter()
                .filter(|range| range.start <= offset && offset < range.end)
                .max_by_key(|range| range.start)?
                .site;
            let frame = self.sites.get(site.index())?;
            frames.push((frame.line, frame.text.as_str()));
            outermost = Some(offset);
        }
        if !self.map.module.contains(&outermost?) {
            return None;
        }
        frames.reverse();
        Some(uncaught(&frames, &message.line()))
    }
}

/// The trap of the last line of `stderr`, as `wasm trap: stack 0x241f
/// 0x240d`, which the runner writes, and the offsets of its frames, from
/// the innermost. The innermost frame has the offset of the instruction
/// that trapped, and every other frame the offset of its call. `None` when
/// the last line is not the line of a trap.
fn runner_trap(stderr: &str) -> Option<(Trap, Vec<u32>)> {
    let stderr = stderr.strip_suffix('\n').unwrap_or(stderr);
    // What the program wrote comes first, so the line of the trap is the
    // last one.
    let line = stderr
        .rsplit_once('\n')
        .map_or(stderr, |(_, line)| line)
        .strip_prefix("wasm trap: ")?;
    let mut words = line.split(' ');
    let trap = match words.next()? {
        "memory" => Trap::Memory,
        "stack" => Trap::Stack,
        _ => return None,
    };
    let offsets = words
        .map(|word| u32::from_str_radix(word.strip_prefix("0x")?, 16).ok())
        .collect::<Option<_>>()?;
    Some((trap, offsets))
}

/// The trap of the error of wasmtime at the end of `stderr`, and the
/// offsets of its frames, as [`runner_trap`] says.
fn wasmtime_trap(stderr: &str) -> Option<(Trap, Vec<u32>)> {
    // What the program wrote comes first, and no line of it starts with
    // `Error: `, which starts the error of wasmtime.
    let error = stderr
        .rsplit_once("\nError: ")
        .map(|(_, error)| error)
        .or_else(|| stderr.strip_prefix("Error: "))?;
    let trap = if OUT_OF_MEMORY.iter().any(|trap| error.contains(trap)) {
        Trap::Memory
    } else if STACK_EXHAUSTED.iter().any(|trap| error.contains(trap)) {
        Trap::Stack
    } else {
        return None;
    };
    Some((trap, backtrace(error).collect()))
}

/// The offset of each frame of the wasm backtrace in `error`, from the
/// innermost frame, as `0x70e` in `    1:    0x70e - <unknown>!<wasm
/// function 26>`. The innermost frame has the offset of the instruction
/// that trapped, and every other frame the offset of its call.
fn backtrace(error: &str) -> impl Iterator<Item = u32> {
    error.lines().filter_map(|line| {
        let (number, rest) = line.trim_start().split_once(':')?;
        number.parse::<u32>().ok()?;
        let (offset, _) = rest.trim_start().strip_prefix("0x")?.split_once(" - ")?;
        u32::from_str_radix(offset, 16).ok()
    })
}

#[cfg(test)]
mod tests {
    use super::{Trap, runner_trap};

    #[test]
    fn the_line_of_the_runner_gives_the_trap_and_its_offsets() {
        assert_eq!(
            runner_trap("Traceback\nwasm trap: stack 0x241f 0x240d\n"),
            Some((Trap::Stack, vec![0x241f, 0x240d]))
        );
        assert_eq!(
            runner_trap("wasm trap: memory 0xb75"),
            Some((Trap::Memory, vec![0xb75]))
        );
    }

    #[test]
    fn a_line_of_the_runner_that_is_not_the_last_is_no_trap() {
        assert_eq!(runner_trap("wasm trap: stack 0x241f\nmore\n"), None);
    }

    #[test]
    fn a_line_of_the_runner_with_another_kind_or_offset_is_no_trap() {
        assert_eq!(runner_trap("wasm trap: heap 0x241f\n"), None);
        assert_eq!(runner_trap("wasm trap: stack 241f\n"), None);
        assert_eq!(runner_trap("wasm trap: stack 0xg\n"), None);
    }
}
