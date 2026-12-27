//! The classes of the builtin exceptions that the emitter raises, and an
//! exception as its class and the text of its argument.

/// Declares each class.
macro_rules! classes {
    ($($name:ident,)*) => {
        /// A class of exception that the emitter raises by itself, from a
        /// [`Message`], from a test of the IR or from an error of WASI. The
        /// class of the same name in `exceptions.py` of the prelude
        /// defines it.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub(crate) enum Class {
            $($name,)*
            /// Not a class of CPython. A program that leaves a limit of
            /// spython stops with a traceback whose last line names
            /// `spython`.
            Limit,
        }

        impl Class {
            pub const ALL: &[Class] = &[$(Class::$name,)* Class::Limit];

            /// The name of the class in a traceback.
            pub fn name(self) -> &'static str {
                match self {
                    $(Class::$name => stringify!($name),)*
                    Class::Limit => "spython",
                }
            }
        }
    };
}

classes! {
    AttributeError,
    IndexError,
    MemoryError,
    NameError,
    UnboundLocalError,
    OverflowError,
    ZeroDivisionError,
    RecursionError,
    RuntimeError,
    TypeError,
    ValueError,
    OSError,
    BlockingIOError,
    BrokenPipeError,
    FileExistsError,
    FileNotFoundError,
    InterruptedError,
    IsADirectoryError,
    NotADirectoryError,
    PermissionError,
}

/// An exception of `class` whose argument has `text`, which is empty for
/// an exception without an argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Message<'a> {
    pub class: Class,
    pub text: &'a str,
}

impl<'a> Message<'a> {
    pub const fn new(class: Class, text: &'a str) -> Self {
        Message { class, text }
    }

    /// The last line of the traceback of the exception.
    pub fn line(&self) -> String {
        last_line(self.class, self.text)
    }
}

/// The last line of the traceback of an exception of `class` whose
/// argument has `text`. CPython writes the class alone for an empty text.
pub(crate) fn last_line(class: Class, text: &str) -> String {
    if text.is_empty() {
        class.name().to_owned()
    } else {
        format!("{}: {text}", class.name())
    }
}

#[cfg(test)]
mod tests {
    use ruff_python_ast as ast;

    use super::{Class, last_line};
    use crate::cpython::names::exception_attributes;
    use crate::cpython::run_python;

    /// Writes, for each class that the arguments name, the last line of the
    /// traceback of an exception without an argument, of one with an empty
    /// `str` and of one with a `str`.
    const DRIVER: &str = r#"
import builtins, sys, traceback
for name in sys.argv[1:]:
    c = getattr(builtins, name)
    last = [traceback.format_exception_only(e)[-1].rstrip("\n") for e in (c(), c(""), c("a b"))]
    print(name, *last, sep="|")
"#;

    /// Runs `script` in CPython with `args` and gives the lines of its
    /// standard output.
    fn cpython(script: &str, args: impl IntoIterator<Item = String>) -> Vec<String> {
        let args = ["-c".to_owned(), script.to_owned()].into_iter().chain(args);
        run_python(args).lines().map(str::to_owned).collect()
    }

    #[test]
    fn each_class_has_the_last_line_of_cpython() {
        let classes = Class::ALL.iter().filter(|class| **class != Class::Limit);
        let ours: Vec<String> = classes
            .clone()
            .map(|class| {
                let lines = ["", "", "a b"].map(|text| last_line(*class, text));
                format!("{}|{}", class.name(), lines.join("|"))
            })
            .collect();
        let theirs = cpython(DRIVER, classes.map(|class| class.name().to_owned()));
        assert_eq!(ours, theirs);
    }

    /// Writes, for each name of the builtins that the arguments give, the
    /// name of its class and the name of the base of the class.
    const BASES: &str = r#"
import builtins, sys
for name in sys.argv[1:]:
    c = getattr(builtins, name)
    print(name, c.__name__, c.__base__.__name__, sep="|")
"#;

    /// Each name of a class that `exceptions.py` of the prelude defines,
    /// with the name of the class and of its base. `Raisable` stays out,
    /// and `BaseException` has `object` as base.
    fn prelude_classes() -> Vec<(String, String, String)> {
        let body = crate::prelude_body("exceptions.py");
        let mut classes: Vec<(String, String, String)> = Vec::new();
        for stmt in &body {
            match stmt {
                ast::Stmt::ClassDef(def) => {
                    let base = match def.bases() {
                        [ast::Expr::Name(base)] => base.id.as_str(),
                        [] => continue,
                        _ => panic!("{} has more than one base", def.name),
                    };
                    let base = if base == "Raisable" { "object" } else { base };
                    let name = def.name.to_string();
                    classes.push((name.clone(), name, base.to_owned()));
                }
                ast::Stmt::Assign(assign) => {
                    let ([ast::Expr::Name(alias)], ast::Expr::Name(class)) =
                        (assign.targets.as_slice(), &*assign.value)
                    else {
                        panic!("an assignment other than an alias in exceptions.py");
                    };
                    let (_, _, base) = classes
                        .iter()
                        .find(|(name, _, _)| *name == class.id.as_str())
                        .expect("an alias of a class before it");
                    let entry = (alias.id.to_string(), class.id.to_string(), base.clone());
                    classes.push(entry);
                }
                _ => {}
            }
        }
        classes
    }

    #[test]
    fn each_class_of_the_prelude_has_the_name_and_the_base_of_cpython() {
        let ours = prelude_classes();
        let builtins = ours.iter().filter(|(name, _, _)| name != "spython");
        let theirs = cpython(BASES, builtins.clone().map(|(name, _, _)| name.clone()));
        let ours: Vec<String> = builtins
            .map(|(name, class, base)| format!("{name}|{class}|{base}"))
            .collect();
        assert_eq!(ours, theirs);
    }

    /// Writes, for each name of the builtins that the arguments give, the
    /// attributes that its class adds to the ones of its base.
    const ADDED: &str = r#"
import builtins, sys
class Plain: pass
for name in sys.argv[1:]:
    c = getattr(builtins, name)
    base = dir(Plain()) if c is BaseException else dir(c.__base__)
    print(name, *sorted(set(dir(c)) - set(base) - {"characters_written"}))
"#;

    #[test]
    fn each_class_of_the_prelude_adds_the_attributes_of_cpython() {
        let classes = prelude_classes().into_iter().map(|(_, class, _)| class);
        let classes: Vec<String> = classes.filter(|class| class != "spython").collect();
        let ours: Vec<String> = (classes.iter())
            .map(|class| {
                let mut line = vec![class.as_str()];
                line.extend(exception_attributes(class));
                line.join(" ")
            })
            .collect();
        assert_eq!(ours, cpython(ADDED, classes));
    }

    #[test]
    fn each_class_of_the_emitter_is_a_class_of_the_prelude() {
        let prelude = prelude_classes();
        for class in Class::ALL {
            assert!(
                prelude.iter().any(|(name, _, _)| name == class.name()),
                "{} is not in exceptions.py",
                class.name()
            );
        }
    }
}
