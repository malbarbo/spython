//! Measures of the time of `print`, of a `try`, of a sort, of a `dict` and
//! a `set`, of the iterators, of a doctest that raises, of `re` and of the
//! `pygmentize` of the port of pygments, of the size of a module and of the
//! time of a compile. They write numbers and assert
//! nothing, so they are ignored. Run them in release, one at a time:
//!
//! ```sh
//! cargo test --release -p compiler --test run measure -- --ignored --nocapture --test-threads 1
//! ```

use std::ffi::OsStr;
use std::fs::File;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use engine::Level;
use engine::check::check_source;
use indoc::{formatdoc, indoc};

use super::corpus::{corpus, level};
use super::doctests::compile_tests;
use super::pygments::{cache, commands, difference, port};
use super::{
    body_locals, compile, compile_file, compile_main, deno_command, output_with_limit, path,
    program_dir, python_command,
};

/// How many times the program calls the function that prints.
const CALLS: usize = 10;

/// How many lines each call prints.
const LINES: usize = 1_000_000;

/// How many times each program runs. The measure is the shortest run.
const RUNS: usize = 5;

/// The time of `print` for each kind of value, in nanoseconds per line,
/// with the standard output in `/dev/null`. The time of a run with no
/// lines, which is the start of deno and the compile of the module by V8,
/// comes out of the time of each kind.
#[test]
#[ignore = "a measure"]
fn measure_print() {
    let kinds = [
        ("int", "print(i)"),
        ("float", "print(i + 0.5)"),
        ("str", r#"print("x")"#),
        ("object with __str__", "print(p)"),
        ("str and int", r#"print("x", i)"#),
    ];
    for (kind, line) in kinds {
        let empty = shortest_run(&format!("measure_print_empty_{kind}"), line, 0);
        let full = shortest_run(&format!("measure_print_{kind}"), line, LINES);
        let lines = u32::try_from(CALLS * LINES).expect("a count of lines in 32 bits");
        let per_line = (full - empty) / lines;
        eprintln!("{kind}: {} ns per line", per_line.as_nanos());
    }
}

/// The shortest of [`RUNS`] runs in deno of the program that calls the
/// function that prints with `line` [`CALLS`] times, `lines` lines each.
fn shortest_run(name: &str, line: &str, lines: usize) -> Duration {
    let name = name.replace(' ', "_");
    let source = formatdoc! {"
        class P:
            def __str__(self) -> str:
                return 'p'


        def lines(n: int) -> None:
            p = P()
            for i in range(n):
                {line}


        for _ in range({CALLS}):
            lines({lines})
    "};
    let module = compile(&source, &path(&name, "py")).expect("the program to compile");
    std::fs::write(path(&name, "wasm"), &module.bytes).expect("the module written to disk");
    shortest_deno_run(&name)
}

/// The size of the module of each program of level 0, and the time of its
/// compile, which is the shortest of [`RUNS`] compiles. The program that
/// prints nothing and the one that prints an int alone show what every
/// program carries.
#[test]
#[ignore = "a measure"]
fn measure_level_0() {
    let programs = [
        (
            "an int, a str and a float",
            indoc! {"
                def dobro(x: int) -> int:
                    return 2 * x


                print(dobro(3), 'e', 2.5)
            "},
        ),
        (
            "an int",
            indoc! {"
                def dobro(x: int) -> int:
                    return 2 * x


                print(dobro(3))
            "},
        ),
        (
            "nothing",
            indoc! {"
                def dobro(x: int) -> int:
                    return 2 * x


                dobro(3)
            "},
        ),
    ];
    for (prints, source) in programs {
        let Ok(checked) = check_source(source, Level::Functions, false) else {
            panic!("the checker rejects the program of level 0 that prints {prints}");
        };
        let mut size = 0;
        let time = (0..RUNS)
            .map(|_| {
                let start = Instant::now();
                let module = compile_main(
                    &checked.db,
                    (checked.file, "level_0.py", ""),
                    compiler::Options::default(),
                )
                .expect("the program to compile");
                let elapsed = start.elapsed();
                size = module.bytes.len();
                elapsed
            })
            .min()
            .expect("at least one compile");
        eprintln!(
            "level 0 that prints {prints}: {size} bytes, compiled in {} µs",
            time.as_micros()
        );
    }
}

/// How many examples the docstring of [`measure_doctest_raise`] has.
const EXAMPLES: usize = 2_000;

/// The time of an example of a doctest that raises the exception it
/// expects, in nanoseconds per example. The time of the same doctest with
/// examples that return comes out of it.
#[test]
#[ignore = "a measure"]
fn measure_doctest_raise() {
    let raises = doctest_run("measure_doctest_raises", true);
    let returns = doctest_run("measure_doctest_returns", false);
    let examples = u32::try_from(EXAMPLES).expect("a count of examples in 32 bits");
    let per_example = raises.saturating_sub(returns) / examples;
    eprintln!(
        "doctest that raises: {} ns per example",
        per_example.as_nanos()
    );
}

/// The shortest of [`RUNS`] runs in deno of the doctests of a function with
/// [`EXAMPLES`] examples, which raise a `ValueError` when `raise` is
/// `true`.
fn doctest_run(name: &str, raise: bool) -> Duration {
    let example = if raise {
        indoc! {"
            >>> f(1)
            Traceback (most recent call last):
            ...
            ValueError: x
        "}
    } else {
        indoc! {"
            >>> f(0)
            0
        "}
    };
    let examples: String = example
        .repeat(EXAMPLES)
        .lines()
        .map(|line| format!("    {line}\n"))
        .collect();
    let source = formatdoc! {r#"
        def f(n: int) -> int:
            """
        {examples}    """
            if n > 0:
                raise ValueError('x')
            return n
    "#};
    let module = compile_tests(&source, &path(name, "py"), false).expect("the tests to compile");
    std::fs::write(path(name, "wasm"), &module.bytes).expect("the module written to disk");
    shortest_deno_run(name)
}

/// How many turns each loop of [`measure_try`] makes.
const TURNS: usize = 1_000_000;

/// The time of a turn of a loop with a `try`, in deno and in CPython, in
/// nanoseconds per turn. The time of a run with no turns, which is the
/// start of the program, comes out of each. The first loop calls a
/// function without a `try`, the second calls it inside a `try` that
/// catches nothing, and the third inside a `try` with `finally`. The fourth
/// calls a function that returns from a `try` with `finally`. The other
/// loops catch a `ValueError` that the body raises, that a function raises
/// one call or three calls below the body, and a `KeyError` of a `dict`.
#[test]
#[ignore = "a measure"]
fn measure_try() {
    let loops = [
        ("a call", "total = f(i)"),
        (
            "a call in a try",
            indoc! {"
                try:
                    total = f(i)
                except ValueError:
                    total -= 1"},
        ),
        (
            "a call in a try with finally",
            indoc! {"
                try:
                    total = f(i)
                finally:
                    pass"},
        ),
        ("a return from a try with finally", "total = g(i)"),
        (
            "a raise in the try",
            indoc! {"
                try:
                    raise ValueError('x')
                except ValueError:
                    total += 1"},
        ),
        (
            "a raise one call below",
            indoc! {"
                try:
                    total = below(0)
                except ValueError:
                    total += 1"},
        ),
        (
            "a raise three calls below",
            indoc! {"
                try:
                    total = below(2)
                except ValueError:
                    total += 1"},
        ),
        (
            "a KeyError of a dict",
            indoc! {"
                try:
                    total = d['k']
                except KeyError:
                    total += 1"},
        ),
    ];
    let turns = u32::try_from(TURNS).expect("a count of turns in 32 bits");
    for (case, body) in loops {
        let name = format!("measure_try_{}", case.replace(' ', "_"));
        // The body goes in a loop of a function, eight columns in.
        let body = body.replace('\n', "\n        ");
        let body = body.as_str();
        let empty = try_run(&format!("{name}_empty"), body, 0);
        let full = try_run(&name, body, TURNS);
        let ours = full.0.saturating_sub(empty.0) / turns;
        let theirs = full.1.saturating_sub(empty.1) / turns;
        eprintln!(
            "{case}: {} ns per turn, CPython {} ns",
            ours.as_nanos(),
            theirs.as_nanos()
        );
    }
}

/// The shortest of [`RUNS`] runs in deno and in CPython of the loop of
/// `turns` turns with `body`.
fn try_run(name: &str, body: &str, turns: usize) -> (Duration, Duration) {
    let source = formatdoc! {"
        def f(n: int) -> int:
            return n + 1


        def g(n: int) -> int:
            try:
                return n + 1
            finally:
                pass


        def below(n: int) -> int:
            if n == 0:
                raise ValueError('x')
            return below(n - 1)


        d: dict[str, int] = {{}}


        def run(n: int) -> int:
            total = 0
            for i in range(n):
                {body}
            return total


        run({turns})
    "};
    deno_and_cpython(name, &source)
}

/// The shortest of [`RUNS`] runs in deno and in CPython of `source`, the
/// program of the test `name`.
fn deno_and_cpython(name: &str, source: &str) -> (Duration, Duration) {
    let file = path(name, "py");
    let module = compile(source, &file).expect("the program to compile");
    std::fs::write(path(name, "wasm"), &module.bytes).expect("the module written to disk");
    std::fs::write(&file, source).expect("the program written to disk");
    (
        shortest_deno_run(name),
        shortest(name, || python_command(&file)),
    )
}

/// The shortest of [`RUNS`] runs in deno of the module of the test `name`,
/// with the standard output and the standard error in `/dev/null`.
fn shortest_deno_run(name: &str) -> Duration {
    shortest(name, || deno_command(name))
}

/// The shortest of [`RUNS`] runs of the command that `command` gives, with
/// the standard output and the standard error in `/dev/null`.
fn shortest(name: &str, command: impl Fn() -> Command) -> Duration {
    (0..RUNS)
        .map(|_| {
            let start = Instant::now();
            let status = command()
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .expect("the program to run");
            let elapsed = start.elapsed();
            assert!(status.success(), "{name} fails");
            elapsed
        })
        .min()
        .expect("at least one run")
}

/// The time of the iterators that a `StopIteration` touches, in deno and
/// in CPython, in milliseconds. A loop over a `map` and a loop over a
/// `filter` of [`STEPS`] items, `sum` over a generator expression of
/// [`STEPS`] items, [`TURNS`] calls of `sum` over a generator expression
/// of three items, [`STEPS`] calls of `next` over a `map` next to a loop
/// that takes one item of the `map` at a time, [`STEPS`] calls of `next`
/// over an `Iterator` next to a loop over it, loops over two iterators of
/// the program of [`STEPS`] items in all next to loops of a method that
/// gives a flag, [`TURNS`] loops over an iterator of the program of three
/// items, [`STEPS`] calls of a method through a `Protocol`, and [`STEPS`]
/// calls of `len` through a `Protocol` next to `len` of a `Sequence`. The
/// time of a run with no items or calls comes out of each.
#[test]
#[ignore = "a measure"]
fn measure_iterators() {
    let loops = [
        (
            "a loop over map",
            STEPS,
            indoc! {"
                for x in map(f, range(n)):
                    total = x"},
        ),
        (
            "a loop over filter",
            STEPS,
            indoc! {"
                for x in filter(odd, range(n)):
                    total = x"},
        ),
        (
            "sum over a generator",
            STEPS,
            "total = sum(x % 2 for x in range(n))",
        ),
        (
            "short generators",
            TURNS,
            indoc! {"
                for i in range(n):
                    total = sum(x + i for x in t)"},
        ),
        (
            "next over map",
            STEPS,
            indoc! {"
                it = map(f, range(n))
                for _ in range(n):
                    total = next(it)"},
        ),
        (
            "a loop that calls next over map",
            STEPS,
            indoc! {"
                it = map(f, range(n))
                for _ in range(n):
                    for x in it:
                        total = x
                        break"},
        ),
        (
            "next over an Iterator",
            STEPS,
            indoc! {"
                it: Iterator[int] = iter(list(range(n)))
                for _ in range(n):
                    total = next(it)"},
        ),
        (
            "a loop over an Iterator",
            STEPS,
            indoc! {"
                it: Iterator[int] = iter(list(range(n)))
                for x in it:
                    total = x"},
        ),
        (
            "loops over iterators of the program",
            STEPS,
            indoc! {"
                for x in Up(n // 2):
                    total = x
                for x in Down(n // 2):
                    total = x"},
        ),
        (
            "loops of a method that gives a flag",
            STEPS,
            indoc! {"
                up = Up(n // 2)
                while up.step():
                    total = up.i
                down = Down(n // 2)
                while down.step():
                    total = down.n"},
        ),
        (
            "short loops over an iterator of the program",
            TURNS,
            indoc! {"
                for i in range(n):
                    for x in Up(3):
                        total = x"},
        ),
        (
            "calls through a protocol",
            STEPS,
            indoc! {"
                for i in range(n):
                    total = shapes[i % 2].area()"},
        ),
        (
            "len through a protocol",
            STEPS,
            indoc! {"
                for i in range(n):
                    total = len(sized[i % 2])"},
        ),
        (
            "len through a protocol of copies",
            STEPS,
            indoc! {"
                for i in range(n):
                    total = len(ranged[i % 2])"},
        ),
        (
            "len of a Sequence",
            STEPS,
            indoc! {"
                for i in range(n):
                    total = len(seqs[i % 2])"},
        ),
    ];
    for (case, steps, body) in loops {
        let name = format!("measure_iterators_{}", case.replace(' ', "_"));
        // The body goes in a function, four columns in.
        let body = body.replace('\n', "\n    ");
        let body = body.as_str();
        let empty = iterators_run(&format!("{name}_empty"), body, 0);
        let full = iterators_run(&name, body, steps);
        let ours = full.0.saturating_sub(empty.0);
        let theirs = full.1.saturating_sub(empty.1);
        eprintln!(
            "{case}: {} ms, CPython {} ms",
            ours.as_millis(),
            theirs.as_millis()
        );
    }
}

/// How many items the long iterators of [`measure_iterators`] have.
const STEPS: usize = 10_000_000;

/// The shortest of [`RUNS`] runs in deno and in CPython of the function
/// with `body` called with `n`.
fn iterators_run(name: &str, body: &str, n: usize) -> (Duration, Duration) {
    let source = formatdoc! {"
        from typing import Iterator, Protocol, Sequence


        def f(x: int) -> int:
            return x + 1


        def odd(x: int) -> bool:
            return x % 2 == 1


        t = (1, 2, 3)


        class Shape(Protocol):
            def area(self) -> int: ...


        class Square:
            side: int

            def __init__(self, side: int) -> None:
                self.side = side

            def area(self) -> int:
                return self.side * self.side


        class Rectangle:
            width: int

            def __init__(self, width: int) -> None:
                self.width = width

            def area(self) -> int:
                return 2 * self.width


        shapes: list[Shape] = [Square(2), Rectangle(3)]


        class Sized(Protocol):
            def __len__(self) -> int: ...


        class Box:
            def __len__(self) -> int:
                return 3


        sized: list[Sized] = [[1, 2], Box()]
        ranged: list[Sized] = [[1, 2], range(3)]
        seqs: list[Sequence[int]] = [[1, 2], range(3)]


        class Up:
            i: int
            n: int

            def __init__(self, n: int) -> None:
                self.i = 0
                self.n = n

            def __iter__(self) -> 'Up':
                return self

            def __next__(self) -> int:
                if self.i >= self.n:
                    raise StopIteration
                self.i += 1
                return self.i

            def step(self) -> bool:
                if self.i >= self.n:
                    return False
                self.i += 1
                return True


        class Down:
            n: int

            def __init__(self, n: int) -> None:
                self.n = n

            def __iter__(self) -> 'Down':
                return self

            def __next__(self) -> int:
                if self.n <= 0:
                    raise StopIteration
                self.n -= 1
                return self.n

            def step(self) -> bool:
                if self.n <= 0:
                    return False
                self.n -= 1
                return True


        def run(n: int) -> int:
            total = 0
            {body}
            return total


        run({n})
    "};
    deno_and_cpython(name, &source)
}

/// How many items each list of [`measure_sort`] has.
const ITEMS: usize = 1_000_000;

/// The time of a sort of a list of [`ITEMS`] items for each kind of item,
/// in deno and in CPython, in milliseconds. The time of the same program
/// without the sort, which builds the list, comes out of each.
#[test]
#[ignore = "a measure"]
fn measure_sort() {
    let kinds = [
        ("int", "numbers(n)", "xs.sort()"),
        ("str", "[str(x) for x in numbers(n)]", "xs.sort()"),
        (
            "object with __lt__",
            "[K(x) for x in numbers(n)]",
            "xs.sort()",
        ),
        ("int with key", "numbers(n)", "xs.sort(key=neg)"),
    ];
    for (kind, list, sort) in kinds {
        let name = format!("measure_sort_{}", kind.replace(' ', "_"));
        let empty = sort_run(&format!("{name}_empty"), list, "");
        let full = sort_run(&name, list, sort);
        let ours = full.0.saturating_sub(empty.0);
        let theirs = full.1.saturating_sub(empty.1);
        eprintln!(
            "{kind}: {} ms per sort, CPython {} ms",
            ours.as_millis(),
            theirs.as_millis()
        );
    }
}

/// The shortest of [`RUNS`] runs in deno and in CPython of the program
/// that builds the list `list` of [`ITEMS`] items and then runs `sort`,
/// which is empty in the program without the sort.
fn sort_run(name: &str, list: &str, sort: &str) -> (Duration, Duration) {
    let source = formatdoc! {"
        class K:
            def __init__(self, v: int) -> None:
                self.v = v

            def __lt__(self, other: 'K') -> bool:
                return self.v < other.v


        def neg(x: int) -> int:
            return -x


        def numbers(n: int) -> list[int]:
            xs: list[int] = []
            x = 1
            for _ in range(n):
                x = (x * 75 + 74) % 65537
                xs.append(x)
            return xs


        n = {ITEMS}
        xs = {list}
        {sort}
    "};
    deno_and_cpython(name, &source)
}

/// The size of the modules of the programs of the corpus that the compiler
/// covers, and the time of their compiles, without the time of the checker.
#[test]
#[ignore = "a measure"]
fn measure_corpus() {
    let mut files = 0;
    let mut size = 0;
    let mut time = Duration::ZERO;
    for file in corpus() {
        let Ok(checked) =
            engine::check::check_file_keeping_db(&file, level(&file), engine::Backend::WasmGc)
        else {
            continue;
        };
        let path = file.to_str().expect("a path in utf-8");
        let dir = program_dir(&file);
        let start = Instant::now();
        let compiled = compile_main(
            &checked.db,
            (checked.file, path, &dir),
            compiler::Options::default(),
        );
        let elapsed = start.elapsed();
        if let Ok(module) = compiled {
            files += 1;
            size += module.bytes.len();
            time += elapsed;
        }
    }
    eprintln!(
        "corpus: {files} files, {size} bytes, compiled in {} ms",
        time.as_millis()
    );
}

/// How many keys the `dict` of [`measure_dict`] has.
const KEYS: usize = 1_000_000;

/// The time of a `dict` of [`KEYS`] `int` keys, in deno and in CPython,
/// in milliseconds. The program puts each key, looks each one up and
/// looks up as many keys that the `dict` lacks. Half the keys are negative.
#[test]
#[ignore = "a measure"]
fn measure_dict() {
    measure_table(
        "measure_dict_int_keys",
        "dict of int keys",
        &formatdoc! {"
            n = {KEYS}
            d: dict[int, int] = {{}}
            for i in range(n):
                d[i * 1021 - 500000000] = i
            found = 0
            for i in range(n):
                if i * 1021 - 500000000 in d:
                    found += 1
                if i * 1021 - 499999999 in d:
                    found += 1
            print(found)
        "},
    );
}

/// The time of a `dict` of [`KEYS`] tuple keys, as [`measure_dict`] has.
#[test]
#[ignore = "a measure"]
fn measure_dict_of_tuples() {
    measure_table(
        "measure_dict_tuple_keys",
        "dict of tuple keys",
        &formatdoc! {"
            n = {KEYS}
            d: dict[tuple[int, int], int] = {{}}
            for i in range(n):
                d[(i, -i)] = i
            found = 0
            for i in range(n):
                if (i, -i) in d:
                    found += 1
                if (i, i + 1) in d:
                    found += 1
            print(found)
        "},
    );
}

/// The time of a `dict` of a tenth of [`KEYS`] keys of a frozen
/// dataclass, as [`measure_dict`] has.
#[test]
#[ignore = "a measure"]
fn measure_dict_of_frozen_dataclasses() {
    let n = KEYS / 10;
    measure_table(
        "measure_dict_dataclass_keys",
        "dict of frozen dataclass keys",
        &formatdoc! {"
            from dataclasses import dataclass

            @dataclass(frozen=True)
            class P:
                x: int
                y: int

            n = {n}
            d: dict[P, int] = {{}}
            for i in range(n):
                d[P(i, -i)] = i
            found = 0
            for i in range(n):
                if P(i, -i) in d:
                    found += 1
                if P(i, i + 1) in d:
                    found += 1
            print(found)
        "},
    );
}

/// The time of a `set` of a tenth of [`KEYS`] `frozenset`s of three items,
/// as [`measure_dict`] has.
#[test]
#[ignore = "a measure"]
fn measure_set_of_frozensets() {
    let n = KEYS / 10;
    measure_table(
        "measure_set_frozensets",
        "set of frozensets",
        &formatdoc! {"
            n = {n}
            s: set[frozenset[int]] = set()
            for i in range(n):
                s.add(frozenset({{i, -i, 2 * i}}))
            found = 0
            for i in range(n):
                if frozenset({{i, -i, 2 * i}}) in s:
                    found += 1
                if frozenset({{i, i + 1}}) in s:
                    found += 1
            print(found)
        "},
    );
}

/// Prints the time of `source`, which fills a hash table, in deno and in
/// CPython, in milliseconds.
fn measure_table(name: &str, label: &str, source: &str) {
    let (ours, theirs) = deno_and_cpython(name, source);
    eprintln!(
        "{label}: {} ms, CPython {} ms",
        ours.as_millis(),
        theirs.as_millis()
    );
}

/// How many copies of the sample the lexer of [`measure_re`] reads.
const COPIES: usize = 4_000;

/// The time of a lexer of Python that tries each of a few dozen patterns of
/// `re` at each place of [`COPIES`] copies of a sample of code, in deno,
/// in deno after `wasm-opt`, and in CPython, in milliseconds. The time of
/// a run over no copies, which has the compile of the patterns, comes out
/// of each. The `wasm-opt` comes from `WASM_OPT`, or from the `PATH`. The
/// size of the module of the shortest program with `re` comes first.
#[test]
#[ignore = "a measure"]
fn measure_re() {
    let file = path("measure_re_size", "py");
    std::fs::write(&file, "import re\nprint(re.match('a', 'a'))\n")
        .expect("the program written to disk");
    let module = compile_file(&file).expect("the program to compile");
    eprintln!("import re: {} bytes", module.bytes.len());
    let empty = re_run("measure_re_empty", 0);
    let full = re_run("measure_re", COPIES);
    let time = |full: Duration, empty: Duration| full.saturating_sub(empty).as_millis();
    eprintln!(
        "re lexer: {} ms, after wasm-opt {} ms, CPython {} ms",
        time(full.0, empty.0),
        time(full.1, empty.1),
        time(full.2, empty.2)
    );
}

/// The shortest of [`RUNS`] runs of the lexer of [`measure_re`] over
/// `copies` copies, in deno, in deno after `wasm-opt`, and in CPython.
fn re_run(name: &str, copies: usize) -> (Duration, Duration, Duration) {
    let source = RE_LEXER.replace("COPIES", &copies.to_string());
    let file = path(name, "py");
    std::fs::write(&file, &source).expect("the program written to disk");
    // The checker reads `re` with the library of the wasmgc backend alone.
    let module = compile_file(&file).expect("the program to compile");
    std::fs::write(path(name, "wasm"), &module.bytes).expect("the module written to disk");
    let ours = shortest_deno_run(name);
    let theirs = shortest(name, || python_command(&file));
    let optimized = format!("{name}_opt");
    let wasm_opt = std::env::var("WASM_OPT").unwrap_or_else(|_| "wasm-opt".to_owned());
    let status = Command::new(wasm_opt)
        // V8 15.0 has neither of the two features.
        .args([
            "-all",
            "--disable-custom-descriptors",
            "--disable-compact-imports",
        ])
        .args(["--closed-world", "-O3"])
        .arg(path(name, "wasm"))
        .arg("-o")
        .arg(path(&optimized, "wasm"))
        .status()
        .expect("wasm-opt to run");
    assert!(status.success(), "wasm-opt fails on {name}");
    (ours, shortest_deno_run(&optimized), theirs)
}

/// The program of [`measure_re`], where `COPIES` stands for the count of
/// copies of the sample.
const RE_LEXER: &str = indoc! {r##"
        import re

        SAMPLE = '''
        class Point:
            """A point in the plane, with x and y."""

            def __init__(self, x: float, y: float = 0.0) -> None:
                self.x = x  # the abscissa
                self.y = y

            def norm(self) -> float:
                return (self.x ** 2 + self.y ** 2) ** 0.5


        def total(points: list[Point], scale: int = 10) -> float:
            s = 0
            for i, p in enumerate(points):
                if p.norm() > 1e-3 and i % 2 == 0:
                    s += p.norm() * scale - 0x1F
                elif not p.x:
                    s -= 'abc'.count("b") + len(r'\\d+')
            return s
        '''

        RULES = [
            ('newline', r'\n'),
            ('space', r'[ \t]+'),
            ('comment', r'#.*$'),
            ('docstring', r'"""(?:[^"\\]|\\.|"(?!""))*"""'),
            ('raw', r"[rR]'[^'\n]*'"),
            ('string', r"'(?:[^'\\\n]|\\.)*'"),
            ('dstring', r'"(?:[^"\\\n]|\\.)*"'),
            ('keyword', r'(?:and|as|class|def|elif|else|for|from|if|import|in|is|not|or|return|while|with|yield)\b'),
            ('constant', r'(?:None|True|False)\b'),
            ('builtin', r'(?:len|print|range|enumerate|int|float|str|list|dict|set|tuple)\b'),
            ('self', r'self\b'),
            ('decorator', r'@[A-Za-z_][\w.]*'),
            ('hex', r'0[xX][0-9a-fA-F_]+'),
            ('float', r'(?:\d[\d_]*\.\d*|\.\d+)(?:[eE][+-]?\d+)?|\d[\d_]*[eE][+-]?\d+'),
            ('int', r'\d[\d_]*'),
            ('dunder', r'__\w+__'),
            ('name', r'[A-Za-z_]\w*'),
            ('arrow', r'->'),
            ('power', r'\*\*'),
            ('compare', r'==|!=|<=|>=|<|>'),
            ('augmented', r'[-+*/%]='),
            ('operator', r'[-+*/%=~^&|]'),
            ('punctuation', r'[()\[\]{}:,.;]'),
            ('other', r'.'),
        ]


        def lex(text: str) -> dict[str, int]:
            patterns = [(name, re.compile(pattern, re.MULTILINE)) for name, pattern in RULES]
            counts: dict[str, int] = {}
            pos = 0
            while pos < len(text):
                for name, pattern in patterns:
                    m = pattern.match(text, pos)
                    if m is not None and m.end() > pos:
                        counts[name] = counts.get(name, 0) + 1
                        pos = m.end()
                        break
            return counts


        counts = lex(SAMPLE * COPIES)
        for name in sorted(counts):
            print(name, counts[name])
"##};

/// The size of the module of the `pygmentize` of the port of pygments, the
/// time of its compile with the checker, and the shortest of [`RUNS`] runs
/// of it in deno and of the script in CPython 3.14, in milliseconds, for
/// three inputs: the default style, which loads every lexer and so is
/// mostly the start, a Python file of the port and the largest example
/// file. Each input runs once on both sides first, which must write the
/// same, because [`shortest`] throws the output away. Then the parts of
/// the start of the default style, as [`start_parts`] says.
#[test]
#[ignore = "a measure"]
fn measure_pygmentize() {
    let Some(port) = port() else {
        return;
    };
    let script = std::fs::canonicalize(port.join("spython_pygmentize.py"))
        .expect("the spython_pygmentize.py of the port");
    let start = Instant::now();
    let module = compile_file(&script).expect("the port to compile");
    let elapsed = start.elapsed();
    let wasm = path("measure_pygmentize", "wasm");
    std::fs::write(&wasm, &module.bytes).expect("the module written to disk");
    eprintln!(
        "pygmentize: {} bytes, compiled with the checker in {} ms",
        module.bytes.len(),
        elapsed.as_millis()
    );
    cache(&port);
    let inputs = [
        ("-S default", ["-S", "default"], None),
        (
            "python.py",
            ["-l", "python"],
            Some(port.join("pygments/lexers/python.py")),
        ),
        (
            "article_france.wikitext",
            ["-l", "wikitext"],
            Some(port.join("tests/examplefiles/wikitext/article_france.wikitext")),
        ),
    ];
    for (name, lexer, input) in inputs {
        let args: Vec<&OsStr> = lexer
            .iter()
            .chain(&["-f", "latex"])
            .map(OsStr::new)
            .collect();
        let stdin = input
            .as_deref()
            .map_or_else(Vec::new, |file| std::fs::read(file).expect("the input"));
        if let Some(difference) = difference(&script, &wasm, &args, &stdin) {
            panic!("{name}: {difference}");
        }
        // A `File` read to its end cannot serve the next run.
        let run = |pick: fn((Command, Command)) -> Command| {
            let mut command = pick(commands(&script, &wasm, &args));
            command.stdin(input.as_deref().map_or_else(Stdio::null, stdin_of));
            command
        };
        let deno = shortest(name, || run(|(ours, _)| ours));
        let cpython = shortest(name, || run(|(_, theirs)| theirs));
        eprintln!(
            "pygmentize {name}: deno {} ms, CPython {} ms",
            deno.as_millis(),
            cpython.as_millis()
        );
    }
    start_parts(&script, &wasm, &module.bytes);
}

/// The arguments of `pygmentize` that write the default style, which is
/// mostly the start of the program.
const DEFAULT_STYLE: [&str; 4] = ["-S", "default", "-f", "latex"];

/// How many runs give the median of each mark of [`marks`].
const MARK_RUNS: usize = 10;

/// The parts of the start of the default style in deno: the versions of
/// deno and V8, the compiles of the functions of the module, as
/// [`compiles`] says, and the marks of `wasi.ts`, as [`marks`] says, with
/// the lazy compile of V8 and without it.
fn start_parts(script: &Path, wasm: &Path, bytes: &[u8]) {
    let deno = std::env::var("DENO").unwrap_or_else(|_| "deno".to_owned());
    let version = Command::new(deno)
        .arg("--version")
        .output()
        .expect("deno --version");
    for line in String::from_utf8_lossy(&version.stdout).lines().take(2) {
        eprintln!("pygmentize start: {line}");
    }
    compiles(script, wasm, bytes);
    marks(script, wasm, None);
    marks(script, wasm, Some("--no-wasm-lazy-compilation"));
}

/// The compiler of V8 that compiled a function.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tier {
    Liftoff,
    TurboFan,
}

/// A line of `--trace-wasm-compilation-times` of V8, such as
/// `Compiled function 0x7fb7a4000bb8#809 using Liftoff, took 17290 μs and
/// 9648920 bytes; bodysize 322810 codesize 2364600`.
struct Compile {
    /// The index of the function, which counts the imported functions.
    index: usize,
    tier: Tier,
    took: Duration,
    /// The size of the body of the function in the code section.
    body_size: u64,
}

impl Compile {
    /// The compile of `line`, which fails the test when the line does not
    /// read as one: a deno whose V8 changed the format cannot give a wrong
    /// sum in silence.
    fn parse(line: &str) -> Compile {
        let parsed = || -> Option<Compile> {
            let (_, rest) = line.split_once('#')?;
            let (index, rest) = rest.split_once(" using ")?;
            let (tier, rest) = rest.split_once(", took ")?;
            let (took, rest) = rest.split_once(" μs")?;
            let (_, rest) = rest.split_once("bodysize ")?;
            let body_size = rest.split(' ').next()?;
            Some(Compile {
                index: index.parse().ok()?,
                tier: match tier {
                    "Liftoff" => Tier::Liftoff,
                    "TurboFan" => Tier::TurboFan,
                    _ => return None,
                },
                took: Duration::from_micros(took.parse().ok()?),
                body_size: body_size.trim_end().parse().ok()?,
            })
        };
        parsed().unwrap_or_else(|| panic!("a line of the trace of V8 that does not read: {line}"))
    }
}

/// The compiles of the functions of the module `wasm` in one run of the
/// default style, from the `--trace-wasm-compilation-times` of V8: how
/// many functions Liftoff compiled, of how many bodies, the sum of the
/// time of Liftoff, which compiles each function on the main thread at its
/// first call and so counts in the start, the sum of the time of TurboFan,
/// which compiles on threads of its own and so does not count in full, and
/// the ten functions that took Liftoff the longest.
fn compiles(script: &Path, wasm: &Path, bytes: &[u8]) {
    let args: Vec<&OsStr> = DEFAULT_STYLE.iter().map(OsStr::new).collect();
    let (mut ours, theirs) = commands(script, wasm, &args);
    // A `--v8-flags` after `wasi.ts` would go to the program.
    ours.env("DENO_V8_FLAGS", "--trace-wasm-compilation-times");
    let limit = Duration::from_secs(60);
    // V8 writes each line of the trace to the standard output in a write of
    // its own, beside the writes of the program. A file keeps each write
    // whole, where a pipe that fills can cut a write of more than
    // `PIPE_BUF` bytes, as the 6 KB that pygmentize writes at once, and let
    // a line of the trace in.
    let trace = path("measure_pygmentize_trace", "txt");
    let file = File::create(&trace).expect("the file of the trace");
    let ours = output_with_limit(ours, Stdio::from(file), limit, b"");
    assert!(
        ours.status.success(),
        "the traced run failed: {}",
        String::from_utf8_lossy(&ours.stderr)
    );
    let stdout = std::fs::read(&trace).expect("the trace to be read");
    let theirs = output_with_limit(theirs, Stdio::piped(), limit, b"");
    assert!(
        theirs.status.success(),
        "CPython failed: {}",
        String::from_utf8_lossy(&theirs.stderr)
    );
    let mut program = Vec::new();
    let mut compiles = Vec::new();
    for line in stdout.split_inclusive(|&byte| byte == b'\n') {
        let text = String::from_utf8_lossy(line);
        match text.find("Compiled function") {
            None => program.extend_from_slice(line),
            Some(0) => compiles.push(Compile::parse(&text)),
            Some(_) => panic!("a line of the trace of V8 inside a line of the program: {text}"),
        }
    }
    assert!(
        program == theirs.stdout,
        "the traced run wrote what CPython does not"
    );
    let (imported, bodies) = imported_and_bodies(bytes);
    let body = |compile: &Compile| {
        let body = compile
            .index
            .checked_sub(imported)
            .and_then(|index| bodies.get(index))
            .unwrap_or_else(|| panic!("no body for the function #{}", compile.index));
        let range = body.range();
        assert_eq!(
            range.end - range.start,
            compile.body_size,
            "the size of the body of #{}",
            compile.index
        );
        body
    };
    let liftoff: Vec<&Compile> = compiles
        .iter()
        .filter(|compile| compile.tier == Tier::Liftoff)
        .collect();
    assert!(!liftoff.is_empty(), "no compile of Liftoff in the trace");
    let sum = |tier: Tier| -> Duration {
        compiles
            .iter()
            .filter(|compile| compile.tier == tier)
            .map(|compile| compile.took)
            .sum()
    };
    eprintln!(
        "pygmentize start: Liftoff compiled {} of {} bodies in {} ms; TurboFan, in the background, took {} ms",
        liftoff.len(),
        bodies.len(),
        sum(Tier::Liftoff).as_millis(),
        sum(Tier::TurboFan).as_millis()
    );
    let mut longest = liftoff;
    longest.sort_by_key(|compile| std::cmp::Reverse(compile.took));
    for compile in longest.iter().take(10) {
        eprintln!(
            "pygmentize start: #{} took Liftoff {:.1} ms, {} bytes, {} locals",
            compile.index,
            compile.took.as_secs_f64() * 1000.0,
            compile.body_size,
            body_locals(body(compile))
        );
    }
    for compile in &compiles {
        body(compile);
    }
}

#[test]
fn a_line_of_the_trace_of_v8_reads_as_a_compile() {
    let liftoff = Compile::parse(
        "Compiled function 0x7fb7a4000bb8#809 using Liftoff, took 17290 μs and 9648920 bytes; bodysize 322810 codesize 2364600\n",
    );
    assert_eq!(
        (liftoff.index, liftoff.tier, liftoff.took, liftoff.body_size),
        (809, Tier::Liftoff, Duration::from_micros(17290), 322810)
    );
    let turbofan = Compile::parse(
        "Compiled function 0x7fb7a4000bb8#13053 using TurboFan, took 1030 μs and 225760 / 688016 max/total bytes; bodysize 205 codesize 2940 name wasm-function#13053\n",
    );
    assert_eq!(
        (
            turbofan.index,
            turbofan.tier,
            turbofan.took,
            turbofan.body_size
        ),
        (13053, Tier::TurboFan, Duration::from_micros(1030), 205)
    );
}

#[test]
#[should_panic = "a line of the trace of V8 that does not read"]
fn a_line_of_the_trace_of_v8_in_another_format_fails() {
    Compile::parse("Compiled function 0x7fb7a4000bb8#809 using Sparkplug, took 17290 μs\n");
}

/// How many functions the module `bytes` imports, and the bodies of the
/// functions it defines. A function index counts the imported ones first.
fn imported_and_bodies(bytes: &[u8]) -> (usize, Vec<wasmparser::FunctionBody<'_>>) {
    let mut imported = 0;
    let mut bodies = Vec::new();
    for payload in wasmparser::Parser::new(0).parse_all(bytes) {
        match payload.expect("a valid module") {
            wasmparser::Payload::ImportSection(imports) => {
                for import in imports.into_imports() {
                    if matches!(
                        import.expect("a valid import").ty,
                        wasmparser::TypeRef::Func(_) | wasmparser::TypeRef::FuncExact(_)
                    ) {
                        imported += 1;
                    }
                }
            }
            wasmparser::Payload::CodeSectionEntry(body) => bodies.push(body),
            _ => {}
        }
    }
    (imported, bodies)
}

/// The marks that `wasi.ts` writes with `WASI_TIMES`, in the order of the
/// start.
const MARKS: [&str; 5] = ["read", "compile", "instantiate", "first_write", "end"];

/// The median of [`MARK_RUNS`] runs of the default style with the marks of
/// `wasi.ts` and with the `flags` for V8, if any, as the time of each part:
/// the read of the module, its compile, its instance, the run until the
/// first write, and the rest of the run.
fn marks(script: &Path, wasm: &Path, flags: Option<&str>) {
    let args: Vec<&OsStr> = DEFAULT_STYLE.iter().map(OsStr::new).collect();
    let runs: Vec<Vec<f64>> = (0..MARK_RUNS)
        .map(|_| {
            let (mut ours, _) = commands(script, wasm, &args);
            ours.env("WASI_TIMES", "1");
            // deno refuses an empty `DENO_V8_FLAGS`, and a run without
            // flags does not take the ones of the caller.
            match flags {
                Some(flags) => ours.env("DENO_V8_FLAGS", flags),
                None => ours.env_remove("DENO_V8_FLAGS"),
            };
            let output = output_with_limit(ours, Stdio::null(), Duration::from_secs(60), b"");
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(output.status.success(), "the run failed: {stderr}");
            let line = stderr
                .lines()
                .find_map(|line| line.strip_prefix("wasi_times: "))
                .unwrap_or_else(|| panic!("no marks of wasi.ts: {stderr}"));
            let marks: Vec<(&str, f64)> = line
                .split(' ')
                .map(|mark| {
                    let (name, time) = mark.split_once('=').expect("a mark");
                    (name, time.parse().expect("the time of a mark"))
                })
                .collect();
            let times: Vec<f64> = MARKS
                .iter()
                .map(|name| {
                    marks
                        .iter()
                        .find(|(mark, _)| mark == name)
                        .unwrap_or_else(|| panic!("no mark {name}: {line}"))
                        .1
                })
                .collect();
            // Each part ends at its mark and starts at the mark before.
            times
                .iter()
                .zip(std::iter::once(&0.0).chain(&times))
                .map(|(end, start)| end - start)
                .collect()
        })
        .collect();
    let parts: Vec<String> = MARKS
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let mut times: Vec<f64> = runs
                .iter()
                .map(|run| *run.get(i).expect("a time for each mark"))
                .collect();
            times.sort_by(f64::total_cmp);
            let median = times.get(MARK_RUNS / 2).expect("the runs");
            format!("{name} {median:.0} ms")
        })
        .collect();
    let flags = flags.unwrap_or("no flags");
    eprintln!("pygmentize start, {flags}: {}", parts.join(", "));
}

/// The `file` as the standard input of a command.
fn stdin_of(file: &Path) -> Stdio {
    Stdio::from(File::open(file).expect("the input"))
}
