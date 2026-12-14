//! The modules of the library that the compiler compiles from the Python of
//! CPython.

use indoc::indoc;

use super::modules::{same_as_cpython_files, write_files};
use super::{assert_same, compile_file_with, python, run_file, run_module};

/// Asserts that the compiled `source` prints what CPython prints, and that
/// it runs to its end. An error that the test does not expect ends both
/// programs in the same place, before the calls that come after it.
fn same_as_cpython(name: &str, source: &str) {
    let main = write_files(name, &[("main.py", source)]);
    let theirs = python(&main);
    let stderr = String::from_utf8_lossy(&theirs.stderr);
    assert!(theirs.status.success(), "CPython: {stderr}");
    assert_same(&run_file(name, &main), &theirs);
}

/// Asserts that the compiled `source` ends with the error of CPython.
fn fails_as_cpython(name: &str, source: &str) {
    let main = write_files(name, &[("main.py", source)]);
    let theirs = python(&main);
    assert!(!theirs.status.success(), "CPython runs to the end");
    assert_same(&run_file(name, &main), &theirs);
}

/// The tests of CPython in `source`, a file of `tests/library`, pass in
/// CPython and in the compiled program.
fn the_tests_of_cpython_pass(name: &str, source: &str) {
    // The file calls each test that it has.
    let mut class = "";
    let mut tests = Vec::new();
    for line in source.lines() {
        let name_after = |prefix: &str| {
            let name = line.strip_prefix(prefix)?;
            name.split(['(', ' ']).next()
        };
        if let Some(name) = name_after("class ") {
            class = name;
        } else if let Some(test) = name_after("    def test_") {
            tests.push(format!("{class}.test_{test} ok"));
        }
    }
    let files = [
        ("main.py", source),
        ("unittest.py", include_str!("../library/unittest.py")),
    ];
    let main = write_files(name, &files);
    let theirs = python(&main);
    let stdout = String::from_utf8_lossy(&theirs.stdout);
    let stderr = String::from_utf8_lossy(&theirs.stderr);
    assert!(theirs.status.success(), "CPython: {stderr}");
    assert_eq!(stdout.lines().collect::<Vec<_>>(), tests);
    // The names of the files are the ones of CPython.
    let lints = [
        "invalid-class-name",
        "invalid-function-name",
        "missing-attribute-annotation",
    ];
    let module = compile_file_with(&main, &lints).expect("the program to compile");
    assert_same(&run_module(name, &module), &theirs);
}

#[test]
fn the_tests_of_colorsys_pass() {
    the_tests_of_cpython_pass(
        "the_tests_of_colorsys_pass",
        include_str!("../library/test_colorsys.py"),
    );
}

#[test]
fn the_tests_of_keyword_pass() {
    the_tests_of_cpython_pass(
        "the_tests_of_keyword_pass",
        include_str!("../library/test_keyword.py"),
    );
}

#[test]
fn the_tests_of_textwrap_pass() {
    the_tests_of_cpython_pass(
        "the_tests_of_textwrap_pass",
        include_str!("../library/test_textwrap.py"),
    );
}

#[test]
fn colorsys_converts_as_cpython() {
    same_as_cpython(
        "colorsys_converts_as_cpython",
        indoc! {"
            import colorsys
            from colorsys import hsv_to_rgb, rgb_to_hls as to_hls

            steps = [0.0, 0.1, 0.25, 0.5, 0.9, 1.0, -0.5, 1.5]
            for a in steps:
                for b in steps:
                    for c in steps:
                        print(colorsys.rgb_to_yiq(a, b, c), colorsys.yiq_to_rgb(a, b, c))
                        print(colorsys.hls_to_rgb(a, b, c), hsv_to_rgb(a, b, c))
                        try:
                            print(colorsys.rgb_to_hsv(a, b, c))
                            print(to_hls(a, b, c))
                        except ZeroDivisionError as e:
                            print(e)
            print(to_hls(1, 1, 1), colorsys.rgb_to_hsv(0, 0, 0))
            print(colorsys.ONE_THIRD, colorsys.TWO_THIRD, colorsys.__name__)
            print(hsv_to_rgb(float('nan'), 0.0, 1.0))
        "},
    );
}

#[test]
fn keyword_tells_the_keywords_as_cpython() {
    same_as_cpython(
        "keyword_tells_the_keywords_as_cpython",
        indoc! {"
            import keyword
            from keyword import iskeyword, kwlist
            from typing import Callable

            for word in ['if', 'match', 'print', '', 'None', 'none', 'type', '_']:
                print(word, iskeyword(word), keyword.issoftkeyword(word))
            print(kwlist, keyword.softkwlist, keyword.__name__)
            print(len(kwlist), kwlist[3], all(map(iskeyword, kwlist)))
            f: Callable[[str], bool] = keyword.iskeyword
            print(f('def'), f == iskeyword, f is keyword.iskeyword)
            print(f == keyword.issoftkeyword)
            print(sorted(filter(keyword.issoftkeyword, 'a case of _ type'.split())))
        "},
    );
}

/// The value has the type of the method that gives it, which takes any
/// object, and not the one of the function of typeshed.
#[test]
fn iskeyword_takes_any_object() {
    same_as_cpython(
        "iskeyword_takes_any_object",
        "import keyword\n\nprint(keyword.iskeyword(5), keyword.iskeyword({1}))\n",
    );
    fails_as_cpython(
        "iskeyword_of_a_list",
        "import keyword\n\nprint(keyword.iskeyword([1]))\n",
    );
}

#[test]
fn textwrap_wraps_as_cpython() {
    same_as_cpython(
        "textwrap_wraps_as_cpython",
        indoc! {"
            import textwrap
            from textwrap import TextWrapper, dedent, indent, shorten

            texts = [
                '',
                '   ',
                'Hello there, how are you this fine day?  I\\'m glad to hear it!',
                'This is a paragraph that already has\\nline breaks.  But some of its lines are much longer than the others,\\nso it needs to be wrapped.\\nSome lines are \\ttabbed too.\\nWhat a mess!\\n',
                'this-is-a-useful-feature-for-reformatting-posts-from-tim-d\\'ooh -- em-dash---and more--x',
                'Did you say \"supercalifragilisticexpialidocious?\"\\nHow *do* you spell that odd word, anyways?\\n',
                'Très   longue phrase\\u00a0avec des espaces. Fin.  Oui! \"Non.\" Voilà',
            ]
            for t in texts:
                for w in [1, 7, 20, 45]:
                    for a in [True, False]:
                        for b in [True, False]:
                            print(textwrap.wrap(t, w, break_long_words=a, break_on_hyphens=b, drop_whitespace=a))
                            print(textwrap.wrap(t, w, fix_sentence_endings=a, replace_whitespace=b, expand_tabs=a, tabsize=4))
                    if w > 6:
                        for m in [1, 2, 3]:
                            print(repr(textwrap.fill(t, w, max_lines=m, initial_indent='>', subsequent_indent=' ')))
                            print(textwrap.wrap(t, w, max_lines=m, placeholder='...'))
                        print(repr(shorten(t, w)), repr(shorten(t, width=w, placeholder='')))

            wr = TextWrapper(width=30)
            print(wr.width, wr.max_lines, wr.placeholder, TextWrapper.unicode_whitespace_trans)
            wr.initial_indent = '* '
            print(wr.wrap(texts[2]), wr.fill(texts[3]))


            class W(TextWrapper):
                def _split(self, text: str) -> list[str]:
                    return [c for c in text.partition(' ') if c]


            print(W(10).wrap('abc def ghi'), W(width=3).fill('a b c d e'))
            for d in ['  a\\n  b', '  a\\n\\tb', '\\ta\\n\\t  b\\n', 'a\\n b', '   \\n  x\\n \\n', '  a\\n    b\\n   c', '', '\\n', '    Foo\\n      Bar\\n\\n   Baz\\n']:
                print(repr(dedent(d)), repr(indent(d, '> ')), repr(indent(d, '-', lambda line: True)))
            print(textwrap.indent('a\\r\\nb\\n\\n', '  ', predicate=lambda s: s.isspace()))
            for f in [lambda: textwrap.wrap('a b', 0), lambda: textwrap.wrap('a b', 3, max_lines=1)]:
                try:
                    print(f())
                except ValueError as e:
                    print(e)
            f2 = textwrap.dedent
            print(f2('  a'), list(map(dedent, [' a', '  b'])))
        "},
    );
}

#[test]
fn a_traceback_has_the_lines_of_the_file_of_cpython() {
    for (name, module, call) in [
        ("nan", "colorsys", "hsv_to_rgb(float('nan'), 1.0, 1.0)"),
        ("zero", "colorsys", "rgb_to_hsv(-1.0, -2.0, 0.0)"),
        ("width", "textwrap", "fill('abc', width=-1)"),
    ] {
        fails_as_cpython(
            &format!("a_traceback_has_the_lines_of_the_file_of_cpython_{name}"),
            &format!("import {module}\n\nprint({module}.{call})\n"),
        );
    }
}

#[test]
fn a_module_of_the_program_hides_the_one_of_the_library() {
    same_as_cpython_files(
        "a_module_of_the_program_hides_the_one_of_the_library",
        &[
            (
                "main.py",
                "import colorsys\nimport m\nprint(colorsys.f(), m.f(), colorsys.hue)\n",
            ),
            ("m.py", "from colorsys import f\n"),
            (
                "colorsys.py",
                "hue = 1\n\n\ndef f() -> int:\n    return hue\n",
            ),
        ],
    );
}

#[test]
fn a_module_of_the_program_gives_a_name_of_the_library() {
    same_as_cpython_files(
        "a_module_of_the_program_gives_a_name_of_the_library",
        &[
            (
                "main.py",
                indoc! {"
                    import m
                    from m import to_hsv
                    print(m.colorsys.ONE_SIXTH, to_hsv(0.1, 0.2, 0.3))
                    f = m.to_hsv
                    print(f(0.3, 0.2, 0.1), f is m.colorsys.rgb_to_hsv)
                "},
            ),
            (
                "m.py",
                "import colorsys\nfrom colorsys import rgb_to_hsv as to_hsv\n",
            ),
        ],
    );
}
