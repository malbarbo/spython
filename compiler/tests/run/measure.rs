//! Measures of the time of `print`, of the size of a module and of the time
//! of a compile. They write numbers and assert nothing, so they are ignored.
//! Run them in release, one at a time:
//!
//! ```sh
//! cargo test --release -p compiler --test run measure -- --ignored --nocapture --test-threads 1
//! ```

use std::fs::File;
use std::process::Stdio;
use std::time::{Duration, Instant};

use engine::Level;
use engine::check::check_source;
use indoc::{formatdoc, indoc};

use super::corpus::{corpus, level};
use super::{compile, deno_command, path};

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
    (0..RUNS)
        .map(|_| {
            let null = File::create("/dev/null").expect("/dev/null to open");
            let start = Instant::now();
            let status = deno_command(&name)
                .stdout(Stdio::from(null))
                .status()
                .expect("deno to run");
            let elapsed = start.elapsed();
            assert!(status.success(), "{name} fails");
            elapsed
        })
        .min()
        .expect("at least one run")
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
                let module = compiler::compile(
                    &checked.db,
                    checked.file,
                    "level_0.py",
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

/// The size of the modules of the programs of the corpus that the compiler
/// covers, and the time of their compiles, without the time of the checker.
#[test]
#[ignore = "a measure"]
fn measure_corpus() {
    let mut files = 0;
    let mut size = 0;
    let mut time = Duration::ZERO;
    for file in corpus() {
        let Ok(checked) = engine::check::check_file_keeping_db(&file, level(&file)) else {
            continue;
        };
        let path = file.to_str().expect("a path in utf-8");
        let start = Instant::now();
        let compiled = compiler::compile(
            &checked.db,
            checked.file,
            path,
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
