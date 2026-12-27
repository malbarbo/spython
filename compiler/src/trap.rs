//! The traceback of a program that a trap stopped, in the runner of
//! `runner/wasi.ts` or in wasmtime.

use crate::Module;
use crate::cpython::traceback::uncaught;
use crate::cpython::{CAST_ERROR, MEMORY_ERROR, RECURSION_ERROR};

/// The kind of trap that stopped a program.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Trap {
    /// An allocation larger than the heap holds.
    Memory,
    /// Calls that filled the stack.
    Stack,
    /// A value that is not of the type that the checker gives it, in a cast
    /// that failed or in code that no value of the type reaches.
    Cast,
}

/// What wasmtime writes for an allocation larger than the GC heap holds,
/// and for one larger than any heap holds.
const OUT_OF_MEMORY: [&str; 2] = ["GC heap out of memory", "allocation size too large"];

/// What wasmtime writes when the calls fill the native stack.
const STACK_EXHAUSTED: [&str; 1] = ["call stack exhausted"];

impl Module {
    /// The traceback that CPython writes for a run that a trap stopped: the
    /// one of a `MemoryError` when the program asked for more memory than its
    /// heap holds, and the one of a `RecursionError` when the calls filled
    /// the native stack. A value of another type than the checker gives it
    /// stops the program as a limit does. A function with large frames fills
    /// the stack before the recursion limit, so the traceback has fewer
    /// frames than the one of CPython. `error` is the line that the runner
    /// wrote for the trap, or the standard error of wasmtime. Without the
    /// frames, as [`Self::trap_frames`] says, the text is the last line of
    /// the traceback alone.
    ///
    /// Returns `None` for any other error, which no program causes.
    pub fn trap_traceback(&self, error: &str) -> Option<String> {
        let (trap, offsets) = runner_trap(error).or_else(|| wasmtime_trap(error))?;
        let message = match trap {
            Trap::Memory => &MEMORY_ERROR,
            Trap::Stack => &RECURSION_ERROR,
            Trap::Cast => &CAST_ERROR,
        }
        .line();
        Some(match self.trap_frames(trap, offsets) {
            Some(frames) => uncaught(&frames, &message),
            None => format!("{message}\n"),
        })
    }

    /// The frames of the traceback of `trap`, from the outermost, each as
    /// [`uncaught`] takes it. `offsets` has the ones of the backtrace, from
    /// the innermost.
    ///
    /// Returns `None` when a frame stopped in code without a site, and when
    /// the backtrace lacks the frame of the module. A cast has no site, so
    /// its frame goes without one, and the traceback starts at the caller.
    /// The code that passes an exception on to the caller has no site, and
    /// neither has the code that builds the literals. Wasmtime keeps 20
    /// frames of the backtrace unless `-D max-backtrace` asks for more.
    fn trap_frames(&self, trap: Trap, offsets: Vec<u32>) -> Option<Vec<(u32, &str)>> {
        let mut frames = Vec::new();
        let mut outermost = None;
        for offset in offsets {
            // A function of the runtime has no frame in the traceback.
            if !self.map.in_a_frame(offset) {
                continue;
            }
            let innermost = outermost.replace(offset).is_none();
            let Some(site) = self.map.site(offset) else {
                if trap == Trap::Cast && innermost {
                    continue;
                }
                return None;
            };
            let frame = self.sites.get(site.index())?;
            frames.push((frame.line, frame.text.as_str()));
        }
        if !self.map.in_the_module(outermost?) {
            return None;
        }
        frames.reverse();
        Some(frames)
    }
}

/// The trap of `line`, as `wasm trap: stack 0x241f 0x240d`, which the
/// runner writes, and the offsets of its frames, from the innermost. The
/// innermost frame has the offset of the instruction that trapped, and every
/// other frame the offset of its call. `None` when `line` is not the line of
/// a trap.
fn runner_trap(line: &str) -> Option<(Trap, Vec<u32>)> {
    let line = line.strip_suffix('\n').unwrap_or(line);
    let line = line.strip_prefix("wasm trap: ")?;
    let mut words = line.split(' ');
    let trap = match words.next()? {
        "memory" => Trap::Memory,
        "stack" => Trap::Stack,
        "cast" => Trap::Cast,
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
            runner_trap("wasm trap: stack 0x241f 0x240d\n"),
            Some((Trap::Stack, vec![0x241f, 0x240d]))
        );
        assert_eq!(
            runner_trap("wasm trap: memory 0xb75"),
            Some((Trap::Memory, vec![0xb75]))
        );
        assert_eq!(
            runner_trap("wasm trap: cast 0xb75"),
            Some((Trap::Cast, vec![0xb75]))
        );
    }

    #[test]
    fn a_line_of_the_runner_with_more_text_is_no_trap() {
        assert_eq!(runner_trap("wasm trap: stack 0x241f\nmore\n"), None);
        assert_eq!(runner_trap("more\nwasm trap: stack 0x241f\n"), None);
    }

    #[test]
    fn a_line_of_the_runner_with_another_kind_or_offset_is_no_trap() {
        assert_eq!(runner_trap("wasm trap: heap 0x241f\n"), None);
        assert_eq!(runner_trap("wasm trap: stack 241f\n"), None);
        assert_eq!(runner_trap("wasm trap: stack 0xg\n"), None);
    }
}
