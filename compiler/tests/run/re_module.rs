//! The module `re` of the prelude, as a program sees it.

use std::path::Path;

use indoc::{formatdoc, indoc};

use super::{
    Input, compile_file, cpython_command, path, python_command, python_output, run, same_as,
    same_as_cpython, stops_with_limit,
};

#[test]
fn a_match_has_the_groups_and_the_places_of_cpython() {
    same_as_cpython(
        "re_match_object",
        indoc! {r#"
            import re

            p = re.compile(r'(?P<first>\w+) (?P<last>\w+)(!)?')
            m = p.match('Isaac Newton, physicist')
            print(type(p), type(m))
            print(m)
            if m is not None:
                print(m.group(), m.group(1), m.group('last'), m.group(3))
                print(m[0], m['first'], m[3], m.group(True))
                print(m.groups(), m.groups('-'), m.groupdict(), m.groupdict(0))
                print(m.start(), m.end(), m.span(), m.start(2), m.end('last'), m.span(3))
                print(m.pos, m.endpos, m.lastindex, m.lastgroup, m.string, m.re is p)
                print(m.regs)
                try:
                    m.group(4)
                except IndexError as e:
                    print('IndexError', e)
                try:
                    m.start('nope')
                except IndexError as e:
                    print('IndexError', e)
            x = re.match('(a)|(b)', 'b')
            if x is not None:
                print(x.lastindex, x.groups(), x.span(1), x.regs)
        "#},
    );
}

/// The group 0 of a match is a `str`, by an overload of `group`, whose
/// implementation gives a `str` or `None`.
#[test]
fn the_group_0_of_a_match_is_a_str() {
    same_as_cpython(
        "re_group_0",
        indoc! {r#"
            import re


            def first(m: re.Match[str]) -> str:
                return m.group(0)


            m = re.match('a(b)?', 'ac')
            if m:
                s: str = m.group()
                print(s.upper(), m[0].upper(), first(m).upper(), m.group(1))
        "#},
    );
}

#[test]
fn a_pattern_matches_searches_and_writes_as_cpython() {
    same_as_cpython(
        "re_pattern_object",
        indoc! {r#"
            import re

            p = re.compile(r'(?P<first>\w+) (?P<last>\w+)(!)?')
            print(repr(p), p.pattern, p.flags, p.groups)
            print(repr(re.compile('a', 2 | 8)), repr(re.compile('(?i)a')))
            print(repr(re.compile('a', 256)), repr(re.compile('a', 64 | 16)))
            print(repr(re.compile('x' * 300)))
            print(re.search('b+', 'a' + 'b' * 100))
            print(re.fullmatch('a.c', 'abc'), re.fullmatch('a.c', 'abcd'))
            print(p.search('  Ada Lovelace', 1, 9))
            print(p.match('Ada Lovelace', pos=4))
            print(p.fullmatch('Ada Lovelace', endpos=8))
            print(re.compile('a') is re.compile('a'), re.compile('a') == re.compile('a'))
            print(re.compile('a') == re.compile('b'), re.compile('a') == re.compile('a', 2))
            print(re.compile('a') == 'a')
        "#},
    );
}

#[test]
fn the_cache_keeps_the_patterns_that_cpython_keeps() {
    same_as_cpython(
        "re_cache",
        indoc! {r#"
            import re

            first = re.compile('p0')
            for i in range(600):
                re.compile('p' + str(i))
            print(re.compile('p0') is first, re.compile('p599') is re.compile('p599'))
            kept = re.compile('k')
            for i in range(300):
                re.compile('q' + str(i))
            print(re.compile('k') is kept)
        "#},
    );
}

/// A member of `RegexFlag` has the `repr` of `global_flag_repr`, and its
/// `str` is its `repr`. The bits of no member come in hex.
#[test]
fn a_flag_of_re_writes_as_cpython() {
    same_as_cpython(
        "re_flag_repr",
        indoc! {r#"
            import re

            print(repr(re.I), str(re.I), repr(re.I | re.M), repr(re.I | re.A))
            print(repr(~re.I))
            print(repr(re.RegexFlag(1024)), repr(re.RegexFlag(0)), repr(re.I | 1024))
            print(type(re.I), f"{re.I:>3}", f"{re.I}", format(re.I), re.I)
            print(re.I == 2, re.I | 4, int(re.M), re.I.value, re.I.name, (re.I | 1024).name)
            print([f for f in re.RegexFlag], list(re.I | re.M))
            print(re.RegexFlag, re.RegexFlag.__name__, re.RegexFlag.__module__)
        "#},
    );
}

/// A member passes to a parameter `int`, of the program or of `re`, and
/// stays a member, the same object as the global of `re`.
#[test]
fn a_flag_of_re_is_an_int_and_a_member() {
    same_as_cpython(
        "re_flag_value",
        indoc! {r#"
            import re
            from re import IGNORECASE, M


            def f(text: str, flags: int = re.MULTILINE) -> bool:
                return re.search('^b', text, flags) is not None


            print(f('a\nb'), f('a\nb', 0), f('A\nB', re.M | re.I))
            print(re.I is re.IGNORECASE, re.I == re.IGNORECASE, hash(re.I) == hash(2))
            print(re.I in {re.I: 1}, bool(re.NOFLAG), bool(re.I), IGNORECASE, M)
            print(re.RegexFlag.I, re.RegexFlag['DOTALL'], len(re.RegexFlag), re.I in re.I | re.M)
            p = re.compile('a', re.I | re.M)
            print(p, p.flags, re.compile('a', re.NOFLAG))
            print(re.I + 1, re.I * 2, -re.I, re.I < re.M)
        "#},
    );
}

/// `re.error` is `re.PatternError`, the class that `type` gives for the
/// error. `Pattern` and `Match` are classes of C in CPython.
#[test]
fn re_error_is_the_class_of_the_error() {
    same_as_cpython(
        "re_error_class",
        indoc! {r#"
            import re
            from re import error

            try:
                re.compile('(')
            except re.error as e:
                print(type(e) is re.error, type(e) is error, type(e), re.error, re.PatternError)
            try:
                re.compile('[')
            except (ValueError, error) as e:
                print('caught', e)
            print(re.Pattern, re.Match, type(re.compile('a')) is re.Pattern)
        "#},
    );
}

/// A program creates and raises a `re.error` of its own, which does not
/// stop the program as an error of the parser does.
#[test]
fn a_program_raises_an_error_of_re() {
    same_as_cpython(
        "re_error_raised",
        indoc! {r#"
            import re
            from re import PatternError

            e = PatternError('x')
            print(e, e.args, e.msg, e.pattern, e.pos, repr(e))
            f = re.error('bad', 'a\nb', 2)
            print(f, f.args, f.lineno, f.colno, repr(f), type(f))
            try:
                raise re.error('mine')
            except re.error as g:
                print('caught', g)
            raise re.PatternError('end')
        "#},
    );
}

#[test]
fn a_caught_error_of_a_pattern_has_the_text_of_cpython() {
    same_as_cpython(
        "re_caught_error",
        indoc! {r#"
            import re

            for pattern in ['(', 'a)b', '[a', 'a**', '(?P<1>x)', 'x{2,1}', '\\']:
                try:
                    re.compile(pattern)
                except Exception as e:
                    print(type(e).__name__, e)
            try:
                re.compile('(')
            except Exception as e:
                print(type(e), type(e).__module__, repr(e))
            try:
                re.compile('a\nb(')
            except re.error as e:
                print(e.args, e.msg, e.pattern, e.pos, e.lineno, e.colno)
        "#},
    );
}

#[test]
fn an_error_of_a_pattern_that_nothing_catches_stops_the_program() {
    for (name, source) in [
        (
            "re_uncaught_error",
            indoc! {r#"
                import re

                print('before')
                re.compile('a)b')
            "#},
        ),
        (
            "re_error_in_a_template",
            indoc! {r#"
                import re

                print('before')
                re.sub('(x)', r'\2', 'x')
            "#},
        ),
        (
            "re_error_in_a_chain",
            indoc! {r#"
                import re

                print('before')
                try:
                    re.compile('(')
                except Exception:
                    raise ValueError('outer')
            "#},
        ),
    ] {
        let output = run(name, source);
        stops_with_limit(
            &output,
            "before\n",
            "",
            "the wasmgc backend does not support an exception of the parser of re that nothing caught",
        );
    }
}

#[test]
fn the_hash_of_a_pattern_stops_the_program() {
    let output = run(
        "re_pattern_hash",
        indoc! {r#"
            import re

            print('before')
            print(hash(re.compile('a')))
        "#},
    );
    stops_with_limit(
        &output,
        "before\n",
        "",
        "the wasmgc backend does not support the hash of a re.Pattern",
    );
}

/// A function of `re` takes a compiled pattern, and the `ValueError` of
/// the flags with it has the frames of `re/__init__.py`.
#[test]
fn a_function_of_re_takes_a_pattern() {
    same_as_cpython(
        "re_pattern_argument",
        indoc! {r#"
            import re

            p = re.compile('a(b)?')
            print(re.match(p, 'ab'), re.search(p, 'xab'), re.fullmatch(p, 'a'), re.compile(p) is p)
            print(re.findall(p, 'abab'), [m.span() for m in re.finditer(p, 'aa')], re.split(p, 'xaby'))
            for flags in [re.I, 0]:
                try:
                    print(re.compile(p, flags))
                    re.split(p, 'a', flags=re.I)
                except ValueError as e:
                    print('caught', e)
            re.match(p, 'a', flags=re.M)
        "#},
    );
}

/// An empty match right after a match moves one character on, as the
/// `must_advance` of `sre.c` says.
#[test]
fn findall_finditer_and_split_give_the_matches_of_cpython() {
    same_as_cpython(
        "re_findall",
        indoc! {r#"
            import re
            from typing import Iterator

            print(re.findall(r'\w+', 'ab cd e'), re.findall(r'(a)|b', 'ab'), re.findall('', 'ab'))
            print(re.findall(r'\b|a', 'a ba'), re.findall('a*', 'baaa'), re.findall('a*?', 'baa'))
            print(re.findall('^', 'a\nb', re.M))
            print(re.split(r'\W+', 'a, b,c'), re.split(r'(,)|;', 'a,b;c'), re.split('x*', 'axbc'))
            print(re.split(r'\b', 'a b'), re.split('a*', 'baab'), re.split('(a*)', 'ba'))
            print(re.split('a', 'bab', maxsplit=-1), re.split(',', 'a,b,c', maxsplit=1))
            print(re.split(',', 'a,b,c', maxsplit=0, flags=re.I))
            for m in re.finditer(r'\d+', 'a1b22c333'):
                print(m.span(), m.group())
            it: Iterator[re.Match[str]] = re.finditer('', 'ab')
            print(type(it), next(it).span(), [m.span() for m in it], list(it))
            print([m.span() for m in re.finditer(r'\b|x', 'ax bx')])
            p = re.compile(r'(\d)')
            print(p.findall('a1b2', 2), [m.group(1) for m in p.finditer('1 2 3', 1, 4)])
            print(p.split('a1b2c'), re.compile(',').split('a,b,c', 1))
        "#},
    );
}

/// `sub`, `subn` and `expand` give the text of CPython, and an exception
/// of a template or of the function of the replacement has the frames of
/// CPython.
#[test]
fn sub_subn_and_expand_give_the_text_of_cpython() {
    same_as_cpython(
        "re_sub",
        indoc! {r#"
            import re


            def up(m: re.Match[str]) -> str:
                return m.group().upper()


            def fail(m: re.Match[str]) -> str:
                raise KeyError(m.group())


            print(re.sub('a(b)?', r'<\1>', 'xabyaz'), re.sub('a', 'x', 'aaa', count=2))
            print(re.sub('a', 'x', 'aaa', count=-1), re.sub('x*', '-', 'abxd'))
            print(ascii(re.sub('a', r'\t\101', 'banana')), re.subn('', r'\\', 'ab'))
            print(re.subn('(?P<n>a)', r'\g<n>\g<0>\n', 'aba'), re.sub('a', up, 'banana'))
            p = re.compile(r'(\w+)@(\w+)')
            print(p.sub(r'\2 at \1', 'joe@home and ann@work'), p.subn(up, 'a@b', 1))
            print(p.sub(r'\2 at \1', 'b@c'), p.sub(r'\1', 'b@c'))
            m = p.search('x joe@home')
            if m:
                print(ascii(m.expand(r'[\2] \1 \g<1> \101 \0 \t')))
            for repl in [r'\g<b>', r'\g<a>', r'\g<b>', r'\g<a>']:
                try:
                    print(re.sub('(?P<a>x)', repl, 'x'))
                except IndexError as e:
                    print('caught', repr(e))
            try:
                re.sub('b', fail, 'abc')
            except KeyError as e:
                print('caught', repr(e))
            re.compile('b').subn(fail, 'abc')
        "#},
    );
    same_as_cpython(
        "re_template_index_error",
        indoc! {r#"
            import re

            re.subn('(?P<a>x)', r'\g<b>', 'x')
        "#},
    );
}

/// `escape` writes a backslash before each special character, and
/// `purge` empties the caches, so `compile` makes a new pattern.
#[test]
fn escape_and_purge_do_as_cpython() {
    same_as_cpython(
        "re_escape_purge",
        indoc! {r#"
            import re

            text = 'a.b*c (d) [e] {f} ?+-|^$\\&~# \t\n\r\v\f é_1'
            print(ascii(re.escape(text)), re.escape(''))
            print(re.fullmatch(re.escape(text), text) is not None)
            p = re.compile('x+')
            print(re.compile('x+') is p)
            re.purge()
            print(re.compile('x+') is p, re.compile('x+') == p)
        "#},
    );
}

/// A function of `re` as a value, as `basic.py` of pygments passes
/// `re.escape` to `map`.
#[test]
fn a_function_of_re_is_a_value() {
    same_as_cpython(
        "re_function_value",
        indoc! {r#"
            from typing import Callable


            def early() -> list[str]:
                return list(map(re.escape, ['a.b']))


            try:
                early()
            except NameError as error:
                print('NameError', error)

            import re
            from re import escape
            from re import escape as e


            def apply(f: Callable[[str], str], text: str) -> str:
                return f(text)


            print('|'.join(map(re.escape, ['a.b', 'c*', 'd'])))
            print(list(map(escape, ['(x)'])), list(map(e, ['[y]'])))
            print(sorted(['b.', 'a', '+c'], key=re.escape))
            print(re.escape is re.escape, re.escape is escape, e is escape)
            print(apply(re.escape, '1+1'))
            g: Callable[[str], str] = re.escape
            print(g('?'))
            print(early())
        "#},
    );
}

/// A function of `re` whose type differs from the one that the use asks
/// for, or a variable of the type of the `def` of the stub, which no
/// function of the compiler has.
#[test]
fn a_use_of_a_function_of_re_outside_what_the_compiler_covers_is_unsupported() {
    for (code, what) in [
        (
            "print(list(map(re.compile, ['x+'])))",
            "a function whose parameters differ from the items",
        ),
        (
            "f = re.escape\nprint(f('a'))",
            "a variable of this type: def escape(pattern: str) -> str",
        ),
        (
            "f = re.purge\nf()",
            "a variable of this type: def purge() -> None",
        ),
        ("print(re.escape)", "print of a function"),
        (
            "from typing import Callable\n\n\ndef app(f: Callable[[str], re.Pattern[str]], s: str) -> None:\n    print(f(s).pattern)\n\n\napp(re.compile, 'x')",
            "an argument of this type: def compile(pattern: str | Pattern[str], flags: Integer = 0) -> Pattern[str]",
        ),
    ] {
        let file = path("re_function_value_unsupported", "py");
        std::fs::write(&file, format!("import re\n{code}\n")).expect("the program written to disk");
        let refused = crate::refused(compile_file(&file));
        assert_eq!(refused.what, what, "{code}");
    }
}

/// CPython gives a tuple of the groups for each match, which the type
/// `list[str]` of the result does not hold.
#[test]
fn findall_with_more_than_one_group_stops_the_program() {
    let output = run(
        "re_findall_groups",
        indoc! {r#"
            import re

            print(re.findall('(a)', 'a'))
            print(re.findall('(a)(b)', 'ab'))
        "#},
    );
    stops_with_limit(
        &output,
        "['a']\n",
        "",
        "the wasmgc backend does not support the findall of a pattern with more than one group",
    );
}

/// A stop of the compiler of a pattern has the frame of the line of
/// `_compile` that calls `_compiler.compile` in CPython.
#[test]
fn a_stop_in_the_compile_of_a_pattern_has_the_frames_of_cpython() {
    let output = run(
        "re_debug_stop",
        indoc! {r#"
            import re

            re.compile('a', re.DEBUG)
        "#},
    );
    let path = path("re_debug_stop", "py");
    stops_with_limit(
        &output,
        "",
        &formatdoc!(
            r#"
        Traceback (most recent call last):
          File "{path}", line 3, in <module>
            re.compile('a', re.DEBUG)
            ~~~~~~~~~~^^^^^^^^^^^^^^^
          File "/usr/lib/python3.13/re/__init__.py", line 289, in compile
            return _compile(pattern, flags)
          File "/usr/lib/python3.13/re/__init__.py", line 350, in _compile
            p = _compiler.compile(pattern, flags)
    "#,
            path = path.display()
        ),
        "the wasmgc backend does not support the flag re.DEBUG, which writes the parsed pattern",
    );
}

/// The program of `tests/prelude/fuzz_program.py` with 300 patterns, or with the
/// count that `RE_PROGRAM_PATTERNS` gives.
#[test]
fn the_compiled_engine_matches_random_patterns_as_cpython() {
    let name = "re_fuzz_program";
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let program = path(name, "py");
    let work = path(name, "dir");
    std::fs::create_dir_all(&work).expect("the directory of the package");
    let count = std::env::var("RE_PROGRAM_PATTERNS").unwrap_or_else(|_| "300".to_owned());
    let mut command = cpython_command();
    command
        .arg("-I")
        .arg(dir.join("tests/prelude/fuzz_program.py"))
        .arg(dir.join("prelude/__spython_prelude__"))
        .arg(&work)
        .arg(&program)
        .arg(count);
    let output = python_output(command);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let module = compile_file(&program).expect("the program to compile");
    same_as(python_command(&program), name, &module, Input::default());
}

/// The bits of the flags that mean nothing go to the `repr` of the pattern.
/// The error of flags outside the `int` of C comes after the ones of the
/// pattern and of its flags.
#[test]
fn the_flags_of_a_pattern_take_an_int_of_any_size() {
    same_as_cpython(
        "the_flags_of_a_pattern_take_an_int_of_any_size",
        indoc! {"
            import re
            from typing import Callable

            def show(f: Callable[[], object]) -> None:
                try:
                    print(repr(f()))
                except Exception as e:
                    print(type(e).__name__, e)

            for bit in (14, 15, 16, 29, 30, 31, 32, 63, 70):
                for n in (2**bit, -(2**bit), -(2**bit) - 1, 2**bit + 2, 2**bit + 4, 2**bit - 8):
                    print(n)
                    show(lambda: re.compile('a', n))
                    show(lambda: re.compile('(', n))
                    show(lambda: re.compile(re.compile('a'), n))
                    show(lambda: re.findall('a', 'A', n))
                    show(lambda: re.compile('b', n) is re.compile('b', n))
                    show(lambda: re.compile('b', n) == re.compile('b', 2))
            for n in (2**15, 2**20 + 2, 2**29, -(2**15), -(2**20), -(2**30)):
                print(re.compile('a', n).flags)
        "},
    );
}

#[test]
fn the_flags_of_a_pattern_outside_31_bits_stop_the_program() {
    let name = "the_flags_of_a_pattern_outside_31_bits_stop_the_program";
    let output = run(
        name,
        indoc! {"
            import re
            print(re.compile('a', 2**30).flags)
        "},
    );
    stops_with_limit(
        &output,
        "",
        &formatdoc!(
            "
            Traceback (most recent call last):
              File \"{path}\", line 2, in <module>
                print(re.compile('a', 2**30).flags)
                      ^^^^^^^^^^^^^^^^^^^^^^^^^^^^
            ",
            path = path(name, "py").display()
        ),
        "the flags of a pattern do not fit in 31 bits",
    );
}
