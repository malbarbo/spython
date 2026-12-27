//! The recursion limit and the traceback of a recursion.

use std::path::Path;

use indoc::{formatdoc, indoc};

use super::{compile, cpython, deno, path, same_as_cpython};

#[test]
fn a_recursive_function_runs_up_to_the_limit_of_cpython() {
    same_as_cpython(
        "a_recursive_function_runs_up_to_the_limit_of_cpython",
        indoc! {"
            def count(n: int) -> int:
                if n == 0:
                    return 0
                return 1 + count(n - 1)

            print(count(998))
            print(count(999))
        "},
    );
}

#[test]
fn a_recursion_without_end_raises_recursion_error() {
    same_as_cpython(
        "a_recursion_without_end_raises_recursion_error",
        indoc! {"
            def f(n: int) -> int:
                return f(n + 1)

            print(f(0))
        "},
    );
}

#[test]
fn the_traceback_writes_how_many_frames_on_the_same_line_it_leaves_out() {
    for (name, n) in [
        ("the_traceback_leaves_out_no_frame", 2),
        ("the_traceback_leaves_out_one_frame", 4),
        ("the_traceback_leaves_out_two_frames", 5),
    ] {
        same_as_cpython(
            name,
            &formatdoc! {"
                def f(n: int) -> int:
                    if n == 0:
                        return 1 // n  # ty: ignore[division-by-zero]
                    return f(n - 1)

                print(f({n}))
                "},
        );
    }
}

#[test]
fn a_mutual_recursion_has_every_frame_in_the_traceback() {
    same_as_cpython(
        "a_mutual_recursion_has_every_frame_in_the_traceback",
        indoc! {"
            def a(n: int) -> int:
                return b(n)

            def b(n: int) -> int:
                if n == 0:
                    return 1 // n  # ty: ignore[division-by-zero]
                return a(n - 1)

            print(a(3))
        "},
    );
}

#[test]
fn a_recursion_that_fills_the_stack_raises_recursion_error() {
    let name = "a_recursion_that_fills_the_stack_raises_recursion_error";
    // 900 parameters make a frame too large for 1000 of them in the stack.
    let params = (0..900).map(|i| format!("p{i}: int")).collect::<Vec<_>>();
    let args = (0..900).map(|i| format!("p{i}")).collect::<Vec<_>>();
    let source = formatdoc! {"
        import sys

        def f({params}) -> int:
            return f({args})

        print('out')
        sys.stderr.write('a line\\nno newline')
        print(f({zeros}))
        ",
        params = params.join(", "),
        args = args.join(", "),
        zeros = vec!["0"; 900].join(", "),
    };
    let module = compile(&source, &path(name, "py")).expect("the program to compile");
    let ours = deno(name, &module);
    let theirs = cpython(name, &source);
    // The stack fills before the recursion limit, so the traceback leaves
    // out fewer frames than the one of CPython.
    assert_ne!(ours.stderr, theirs.stderr, "a stack that held the frames");
    assert_eq!(
        without_repeat_count(&String::from_utf8_lossy(&ours.stderr)),
        without_repeat_count(&String::from_utf8_lossy(&theirs.stderr)),
        "stderr"
    );
    assert_eq!(ours.stdout, theirs.stdout, "stdout");
    assert_eq!(ours.status.code(), theirs.status.code(), "exit code");
}

/// `traceback` with `N` for the number of frames that each `[Previous line
/// repeated ...]` leaves out.
fn without_repeat_count(traceback: &str) -> String {
    traceback
        .lines()
        .map(
            |line| match line.strip_prefix("  [Previous line repeated ") {
                Some(_) => "  [Previous line repeated N more times]\n".to_owned(),
                None => formatdoc! {"
                    {line}
                "},
            },
        )
        .collect()
}

/// A frame that code of the compiler calls, as `__str__` from `print`,
/// counts against the limit, and the exception has the line of the caller.
#[test]
fn a_recursion_through_str_raises_recursion_error() {
    for (name, write) in [
        (
            "a_recursion_through_print_raises_recursion_error",
            "print(self)",
        ),
        (
            "a_recursion_through_str_raises_recursion_error",
            "s = str(self)",
        ),
        (
            "a_recursion_through_an_f_string_raises_recursion_error",
            "s = f'{self}'",
        ),
    ] {
        same_as_cpython(
            name,
            &formatdoc! {"
                class Node:
                    def __init__(self, depth: int) -> None:
                        self.depth = depth

                    def __str__(self) -> str:
                        if self.depth > 0:
                            self.depth -= 1
                            {write}
                        return 'n'


                print(Node(1100))
            "},
        );
    }
}

/// The `RecursionError` of a recursion inside a `__repr__` comes from
/// `new_C`, which has no test of the depth and so raises at the limit.
#[test]
fn a_recursion_through_repr_raises_recursion_error() {
    same_as_cpython(
        "a_recursion_through_repr_raises_recursion_error",
        indoc! {"
            class Node:
                def __init__(self, depth: int) -> None:
                    self.depth = depth

                def __repr__(self) -> str:
                    if self.depth > 0:
                        self.depth -= 1
                        return 'n' + repr(self)
                    return 'n'


            print([Node(1100)])
        "},
    );
}

/// The constructor of a dataclass and of a `NamedTuple` has a frame in
/// CPython, which counts against the limit.
#[test]
fn a_constructor_at_the_limit_raises_recursion_error() {
    for (name, class) in [
        (
            "a_dataclass_at_the_limit_raises_recursion_error",
            indoc! {"
                from dataclasses import dataclass


                @dataclass
                class P:
                    x: int
            "},
        ),
        (
            "a_named_tuple_at_the_limit_raises_recursion_error",
            indoc! {"
                from typing import NamedTuple


                class P(NamedTuple):
                    x: int
            "},
        ),
    ] {
        for depth in [997, 998] {
            same_as_cpython(
                name,
                &formatdoc! {"
                    {class}

                    def f(n: int) -> P:
                        if n == 0:
                            return P(0)
                        return f(n - 1)


                    print(f({depth}))
                "},
            );
        }
    }
}

/// A trap whose frames give no traceback ends with the last line alone, and
/// an error that is no trap of a program has no text.
#[test]
fn a_trap_without_frames_has_the_last_line_alone() {
    let module = compile("print(1)\n", Path::new("main.py")).expect("the program to compile");
    assert_eq!(
        module.trap_traceback("wasm trap: stack\n").as_deref(),
        Some("RecursionError: maximum recursion depth exceeded\n")
    );
    assert_eq!(
        module.trap_traceback("wasm trap: memory 0x1\n").as_deref(),
        Some("MemoryError\n")
    );
    assert_eq!(module.trap_traceback("RuntimeError: divide by zero"), None);
}
