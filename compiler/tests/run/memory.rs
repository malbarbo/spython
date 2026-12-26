//! The `MemoryError` of a program that runs out of memory.

use indoc::indoc;

use super::{path, run, runs_out_of_memory};

#[test]
fn a_str_longer_than_an_array_raises_memory_error() {
    let output = run(
        "a_str_longer_than_an_array_raises_memory_error",
        indoc! {"
            s = 'abc'
            print(1)
            print(s * 1073741823)
        "},
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "1\n", "stdout");
    let path = path("a_str_longer_than_an_array_raises_memory_error", "py");
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        format!(
            "Traceback (most recent call last):\n  File \"{}\", line 3, in <module>\n    print(s * 1073741823)\n          ~~^~~~~~~~~~~~\nMemoryError\n",
            path.display()
        ),
        "stderr"
    );
    assert_eq!(output.status.code(), Some(1), "exit code");
}

/// V8 stops the module, whose buffers still have most of the lines.
#[test]
fn a_memory_error_comes_after_what_the_program_wrote() {
    let output = run(
        "a_memory_error_comes_after_what_the_program_wrote",
        indoc! {"
            import sys

            for i in range(20000):
                print(i)
            sys.stderr.write('a line\\nno newline')
            xs = [0] * 200000000
        "},
    );
    let lines: String = (0..20000).map(|i| format!("{i}\n")).collect();
    assert!(output.stdout == lines.as_bytes(), "stdout");
    let path = path("a_memory_error_comes_after_what_the_program_wrote", "py");
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        format!(
            "a line\nno newlineTraceback (most recent call last):\n  File \"{}\", line 6, in <module>\n    xs = [0] * 200000000\n         ~~~~^~~~~~~~~~~\nMemoryError\n",
            path.display()
        ),
        "stderr"
    );
    assert_eq!(output.status.code(), Some(1), "exit code");
}

#[test]
fn a_str_too_long_for_memory_raises_memory_error() {
    runs_out_of_memory(
        "a_str_too_long_for_memory_raises_memory_error",
        indoc! {"
            print('start')
            s = 'ab' * 100_000_000
            print(len(s))
        "},
        "  File \"{file}\", line 2, in <module>\n    \
         s = 'ab' * 100_000_000\n        \
         ~~~~~^~~~~~~~~~~~~\n",
    );
}

#[test]
fn a_memory_error_has_the_frames_of_the_calls() {
    runs_out_of_memory(
        "a_memory_error_has_the_frames_of_the_calls",
        indoc! {"
            def double(s: str) -> str:
                return s + s


            s = 'a' * 2_000_000
            t = double(s)
            print(len(t))
            u = double(t)
            print(len(u))
        "},
        "  File \"{file}\", line 8, in <module>\n    u = double(t)\n  \
         File \"{file}\", line 2, in double\n    return s + s\n           ~~^~~\n",
    );
}

#[test]
fn a_memory_error_in_an_f_string_points_to_the_f_string() {
    runs_out_of_memory(
        "a_memory_error_in_an_f_string_points_to_the_f_string",
        indoc! {r#"
            def double(s: str) -> str:
                return f"{s}{s}"


            s = 'a' * 2_000_000
            t = double(s)
            print(len(t))
            u = double(t)
            print(len(u))
        "#},
        "  File \"{file}\", line 8, in <module>\n    u = double(t)\n  \
         File \"{file}\", line 2, in double\n    return f\"{s}{s}\"\n           ^^^^^^^^^\n",
    );
}

#[test]
fn a_memory_error_in_a_recursion_writes_how_many_frames_it_leaves_out() {
    let frame = "  File \"{file}\", line 2, in grow\n    return grow(s + s)\n";
    runs_out_of_memory(
        "a_memory_error_in_a_recursion_writes_how_many_frames_it_leaves_out",
        indoc! {"
            def grow(s: str) -> str:
                return grow(s + s)


            print(grow('a'))
        "},
        &format!(
            "  File \"{{file}}\", line 5, in <module>\n    print(grow('a'))\n          \
             ~~~~^^^^^\n{frame}{frame}{frame}  [Previous line repeated 19 more times]\n"
        ),
    );
}

#[test]
fn a_list_too_long_for_an_int_raises_memory_error() {
    runs_out_of_memory(
        "a_list_too_long_for_an_int_raises_memory_error",
        indoc! {"
            xs = [1, 2] * 1_000_000_000
            print(len(xs))
        "},
        "  File \"{file}\", line 1, in <module>\n    \
         xs = [1, 2] * 1_000_000_000\n         \
         ~~~~~~~^~~~~~~~~~~~~~~\n",
    );
}

#[test]
fn a_list_repeated_in_place_beyond_an_int_raises_memory_error() {
    runs_out_of_memory(
        "a_list_repeated_in_place_beyond_an_int_raises_memory_error",
        indoc! {"
            xs = [1, 2]
            xs *= 1_000_000_000
            print(len(xs))
        "},
        "  File \"{file}\", line 2, in <module>\n    \
         xs *= 1_000_000_000\n",
    );
}

#[test]
fn a_memory_error_in_the_constructor_of_a_dataclass_has_the_frame_of_the_call() {
    runs_out_of_memory(
        "a_memory_error_in_the_constructor_of_a_dataclass_has_the_frame_of_the_call",
        indoc! {"
            from dataclasses import dataclass


            @dataclass
            class N:
                nxt: 'N | None'


            n: N | None = None
            while True:
                n = N(n)
        "},
        "  File \"{file}\", line 11, in <module>\n    n = N(n)\n",
    );
}
