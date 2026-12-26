//! The examples of the doctests as the interpreter reads them.

use super::*;

/// The docstring of `f` in `src`, as [`scan_docstring`] reads it: the
/// source, the output and the exception of each example, as the runner
/// gives them, or `ERR` when the runner would refuse the docstring.
fn read_as_the_checker(src: &str) -> String {
    let parsed = parse_module(src).expect("the test source parses");
    let module = parsed.into_syntax();
    let Some(Stmt::FunctionDef(f)) = module.body.first() else {
        panic!("the test source starts with a def");
    };
    let Some(Stmt::Expr(stmt)) = f.body.first() else {
        panic!("the def starts with its docstring");
    };
    let Expr::StringLiteral(doc) = &*stmt.value else {
        panic!("the docstring is a string");
    };
    let parsed = parse_doc(&clean_doc(&docstring_value(doc, src)));
    if parsed
        .malformed
        .iter()
        .any(|(_, kind)| *kind != MalformedKind::EmptyPrompt)
    {
        return "ERR".to_owned();
    }
    parsed
        .examples
        .iter()
        .map(|example| {
            let example = Example::new(example);
            [
                example.source,
                example.want,
                example.exc_msg.unwrap_or_else(|| "\u{3}".to_owned()),
            ]
            .join("\u{2}")
        })
        .collect::<Vec<_>>()
        .join("\u{1}")
}

/// `text` as a Python string literal, every character that is not plain
/// ASCII written as an escape.
fn py_literal(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        if (' '..='~').contains(&c) && c != '\\' && c != '"' {
            out.push(c);
        } else {
            out.push_str(&format!("\\U{:08x}", u32::from(c)));
        }
    }
    out.push('"');
    out
}

/// Docstrings made of lines that start with what the grammar of a
/// doctest cares about, from a fixed seed.
fn docstrings(count: usize) -> Vec<String> {
    const INDENTS: &[&str] = &["", "", " ", "  ", "    ", "     ", "\t", "\u{a0}", "\u{c}"];
    const HEADS: &[&str] = &[
        ">>> ",
        ">>> ",
        ">>> ",
        ">>>",
        "... ",
        "... ",
        "...",
        "",
        "",
        "#",
        "Traceback (most recent call last):",
        "<BLANKLINE>",
    ];
    const TAILS: &[&str] = &[
        "x",
        "1",
        " ",
        "  ",
        "# c",
        "\t",
        "\u{1c}",
        "é",
        ":",
        "(",
        ")",
        ".",
        ">>>",
        "...",
        "ValueError: m",
        "\r",
    ];
    let mut state: u64 = 0x2545_f491_4f6c_dd1d;
    let mut next = |n: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        usize::try_from(state % n as u64).expect("below n")
    };
    (0..count)
        .map(|_| {
            let lines = 1 + next(8);
            (0..lines)
                .map(|_| {
                    let mut line = INDENTS[next(INDENTS.len())].to_owned();
                    line.push_str(HEADS[next(HEADS.len())]);
                    for _ in 0..next(3) {
                        line.push_str(TAILS[next(TAILS.len())]);
                    }
                    line
                })
                .collect::<Vec<_>>()
                .join("\n")
        })
        .collect()
}

/// The checker reads the same examples as the runner, from the same
/// source, written with escapes and, where it can be, as is.
#[test]
fn the_checker_reads_a_docstring_as_the_runner_does() {
    let mut cases = String::new();
    let mut exact_sources = Vec::new();
    for doc in docstrings(3000) {
        let mut sources = vec![format!("def f():\n    {}\n", py_literal(&doc))];
        if !doc.contains(['\\', '"']) {
            let src = format!("def f():\n    \"\"\"{doc}\"\"\"\n");
            let crlf = src.replace('\n', "\r\n");
            if !doc.contains('\t') {
                exact_sources.push(src.clone());
                exact_sources.push(crlf.clone());
            }
            sources.push(src);
            sources.push(crlf);
        }
        for src in sources {
            cases.push_str(&format!(
                "    ({}, {}),\n",
                py_literal(&src),
                py_literal(&read_as_the_checker(&src))
            ));
        }
    }
    let script = format!(
        "{}\n_CASES = [\n{cases}]\n{}",
        crate::run::DOCTEST_RUNNER,
        "for _src, _checker in _CASES:\n\
     \x20   _ns = {}\n\
     \x20   exec(_src, _ns)\n\
     \x20   _doc = dict(_docstrings(_src)).get('f')\n\
     \x20   assert _doc == _ns['f'].__doc__, (_src, _doc)\n\
     \x20   try:\n\
     \x20       _runner = '\\x01'.join(\n\
     \x20           '\\x02'.join([s, w, '\\x03' if e is None else e])\n\
     \x20           for s, w, e in _parse(_doc, 'f'))\n\
     \x20   except ValueError:\n\
     \x20       _runner = 'ERR'\n\
     \x20   assert _runner == _checker, (_src, _runner, _checker)\n"
    );
    assert!(crate::run::run_source(&script, "parse_test.py", ".").is_ok());

    // Where the docstring is the text of the file, each line of code is
    // the text of its range.
    for src in exact_sources {
        for snippet in extract(&src).snippets {
            assert!(snippet.exact, "{src:?}");
            for (line, range) in snippet.code.split('\n').zip(&snippet.line_ranges) {
                assert_eq!(&src[*range], line, "{src:?}");
            }
        }
    }
}

/// The checker refuses the same examples as the single mode of the
/// compiler of RustPython, on examples made of statements from a fixed
/// seed.
#[test]
fn the_checker_refuses_a_second_statement_as_the_compiler_does() {
    const STATEMENTS: &[&str] = &[
        "x = 1",
        "y",
        "x = (1,\n2)",
        "x = 1 \\\n+ 2",
        "if x:\n    pass",
        "for i in x:\n    y",
        "@d\ndef f():\n    pass",
        "# c",
        "",
    ];
    const SEPARATORS: &[&str] = &["\n", "; ", ";", "\n\n", " \\\n", "  # c\n"];
    let mut state: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut next = |n: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        usize::try_from(state % n as u64).expect("below n")
    };
    let mut cases = String::new();
    for _ in 0..3000 {
        let mut source = String::from(STATEMENTS[next(STATEMENTS.len())]);
        for _ in 0..next(4) {
            source.push_str(SEPARATORS[next(SEPARATORS.len())]);
            source.push_str(STATEMENTS[next(STATEMENTS.len())]);
        }
        let example: Vec<(usize, String)> = source
            .split('\n')
            .enumerate()
            .map(|(i, code)| (i, code.to_owned()))
            .collect();
        if parse_module(&source).is_err() {
            continue;
        }
        let refused = matches!(
            statement_count_error(&example),
            Some((_, MalformedKind::SecondStatement))
        );
        cases.push_str(&format!(
            "    ({}, {}),\n",
            py_literal(&format!("{source}\n")),
            if refused { "True" } else { "False" }
        ));
    }
    let script = format!(
        "_CASES = [\n{cases}]\n{}",
        "for _src, _checker in _CASES:\n\
     \x20   try:\n\
     \x20       compile(_src, '<doctest>', 'single')\n\
     \x20       _runner = False\n\
     \x20   except SyntaxError as _e:\n\
     \x20       _runner = _e.msg == 'multiple statements found while compiling a single statement'\n\
     \x20   assert _runner == _checker, (_src, _runner, _checker)\n"
    );
    assert!(crate::run::run_source(&script, "single_test.py", ".").is_ok());
}
