//! The `repl` command.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;

use engine::shell::welcome_message;
use engine::{Failed, Level, Loaded, Repl, Shell, SpythonError, Status};

use crate::config;
use crate::repl_reader::{ReplReader, Theme};

/// Start an interactive Python REPL.
///
/// If `file` is given, it is type-checked and executed first so its
/// definitions are available in the REPL (like `python -i file.py`).
pub fn run(file: Option<&Path>, level: Level, theme: Theme) -> Result<(), SpythonError> {
    // The file is read and checked before the session opens, so that a file
    // the checker turns down leaves no banner behind.
    let preload = match file {
        Some(path) => Some(engine::run::check_and_read(path, level)?),
        None => None,
    };

    print!("{}", welcome_message(level));

    let mut repl = Repl::new(level, engine::color_stderr());
    repl.install_displayhook();
    if let Some(script) = preload {
        let loaded = repl.load(
            &script.source,
            &script.name,
            Some(&script.dir),
            script.modules,
        );
        // An `exit()` in the file ends the session, as it does at the prompt.
        match loaded {
            Ok(Loaded::Ran) => (),
            Ok(Loaded::Exited(0)) => return Ok(()),
            Ok(Loaded::Exited(_)) | Err(Failed) => return Err(SpythonError::PROGRAM_FAILED),
        }
    }

    let theme = Rc::new(Cell::new(theme));
    let mut shell = Shell::new(repl);
    shell.add(
        ":theme",
        Some("[light|dark]"),
        "Show or change the theme",
        theme_action(Rc::clone(&theme)),
    );
    let commands = shell.command_names();
    let shell = Rc::new(RefCell::new(shell));

    let reader = ReplReader::new(Rc::clone(&shell), commands, theme)
        .map_err(|err| SpythonError::Other(Box::new(err)))?;
    for input in reader {
        if shell.borrow_mut().run(&input) == Status::Quit {
            break;
        }
    }

    match shell.borrow().repl().exit_status() {
        None | Some(0) => Ok(()),
        Some(_) => Err(SpythonError::PROGRAM_FAILED),
    }
}

/// `:theme` on its own says which theme is on; with a name it switches to it.
fn theme_action(theme: Rc<Cell<Theme>>) -> impl FnMut(&mut Repl, &str) -> Result<(), String> {
    move |_, arg| {
        if arg.is_empty() {
            println!("{}", theme.get().name());
            return Ok(());
        }
        let Some(chosen) = Theme::parse(arg) else {
            return Err("Invalid theme: use 'light' or 'dark'".to_owned());
        };
        theme.set(chosen);
        println!("{}", chosen.name());
        config::save_theme(chosen);
        Ok(())
    }
}
