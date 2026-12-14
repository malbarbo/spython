//! The modules of the library that the compiler compiles from the Python of
//! CPython.

use indoc::indoc;

use super::modules::same_as_cpython_files;
use super::{Input, same_as_cpython_with};

/// [`same_as_cpython_with`] without arguments or input.
fn same_as_cpython(name: &str, source: &str) {
    same_as_cpython_with(name, source, Input::default());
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
                        if max(a, b, c) > 0 and max(a, b, c) + min(a, b, c) != 2:
                            print(colorsys.rgb_to_hsv(a, b, c), to_hls(a, b, c))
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
    for (name, arg) in [("int", "5"), ("list", "[1]"), ("set", "{1}")] {
        same_as_cpython(
            &format!("iskeyword_takes_any_object_{name}"),
            &format!("import keyword\n\nprint(keyword.iskeyword({arg}))\n"),
        );
    }
}

#[test]
fn a_traceback_has_the_lines_of_the_file_of_cpython() {
    for (name, call) in [
        ("nan", "hsv_to_rgb(float('nan'), 1.0, 1.0)"),
        ("zero", "rgb_to_hsv(-1.0, -2.0, 0.0)"),
    ] {
        same_as_cpython(
            &format!("a_traceback_has_the_lines_of_the_file_of_cpython_{name}"),
            &format!("import colorsys\n\nprint(colorsys.{call})\n"),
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
