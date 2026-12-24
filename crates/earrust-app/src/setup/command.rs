//! `--install` and `--uninstall`, with a window or without.

use std::fmt::Arguments;
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::Arc;

use windows::Win32::System::Threading::SetProcessShutdownParameters;

use super::layout::Folders;
use super::ui::{self, Look, Mode};
use super::{
    Cancel, InstallOptions, Plan, StartsWithWindows, System, UninstallOptions, UninstallOutcome,
    Windows, check_user, exit_code, find_installation, inspect, install, open, uninstall,
};
use crate::settings::{Settings, SettingsFile, store::Store};
use crate::strings::Translation;
use crate::theme::ThemeOverrides;

/// What the command line asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setup {
    pub mode: Mode,
    /// Without a window, for package managers.
    pub is_quiet: bool,
    pub computer: Computer,
}

/// Where it happens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Computer {
    Real,
    /// See [`Windows::sandbox`].
    Sandbox(PathBuf),
}

impl Computer {
    fn system(&self) -> io::Result<Windows> {
        match self {
            Self::Real => Windows::real(),
            Self::Sandbox(folder) => Windows::sandbox(folder),
        }
    }
}

impl Setup {
    /// Does all of it and returns one of [`exit_code`]. For the main thread of a
    /// process that does nothing else.
    pub fn run(self, language: Option<&'static Translation>, theme: ThemeOverrides) -> i32 {
        let system = match self.computer.system() {
            Ok(system) => system,
            Err(error) => {
                complain(format_args!("there is no setup here: {error}"));
                return exit_code::FAILED;
            }
        };
        if self.is_quiet {
            end_last();
            return run_quietly(&system, self.mode);
        }
        let look = Look::new(settings_in(system.folders()), language, theme);
        ui::run(Arc::new(system), self.mode, look)
    }
}

/// Asks Windows to end this process after all others when the user signs out. It
/// has no window that could be asked to wait or show why, so it is just ended
/// when its turn comes, and until then it can finish.
fn end_last() {
    /// The lowest that a program may have; ordinary ones have 0x280.
    const LEVEL: u32 = 0x100;
    // SAFETY: only takes numbers, and concerns nothing but this process.
    // Without it there is less time, and that is all.
    let _ = unsafe { SetProcessShutdownParameters(LEVEL, 0) };
}

/// What the user has set, or the defaults. Only reads: a setup leaves nothing
/// behind that the program would not have created.
fn settings_in(folders: &Folders) -> Settings {
    Store::open(Some(SettingsFile::at(folders.settings_file()))).settings()
}

/// Does what the window would do if nobody touched its switches. Returns one of
/// [`exit_code`].
fn run_quietly(system: &dyn System, mode: Mode) -> i32 {
    if let Err(reason) = check_user(system) {
        complain(format_args!("nothing was done: {reason:?}"));
        return reason.exit_code();
    }
    match mode {
        Mode::Install => install_quietly(system),
        Mode::Uninstall => uninstall_quietly(system),
    }
}

fn install_quietly(system: &dyn System) -> i32 {
    let before = inspect(system);
    let options = InstallOptions {
        // As the window suggests it. Whatever there is already stays.
        autostart: before.plan == Plan::Fresh
            && before.starts_with_windows == StartsWithWindows::No,
    };
    let installed = match install(system, options, &mut |_| {}, &Cancel::default()) {
        Ok(installed) => installed,
        Err(failure) => {
            complain(format_args!("not installed: {failure:?}"));
            return failure.exit_code();
        }
    };
    // Nobody has asked for a program to appear. One that had to quit for this is
    // missed, though.
    if installed.was_running
        && let Err(reason) = open(system, &installed.exe)
    {
        complain(format_args!("installed, but not started again: {reason:?}"));
    }
    exit_code::DONE
}

fn uninstall_quietly(system: &dyn System) -> i32 {
    match find_installation(system) {
        Ok(Some(_)) => {}
        Ok(None) => return UninstallOutcome::NotInstalled.exit_code(),
        Err(error) => {
            complain(format_args!("nothing was removed: {error}"));
            return exit_code::FAILED;
        }
    }
    let options = UninstallOptions {
        delete_settings: false,
    };
    let outcome = uninstall(system, options, &mut |_| {});
    if outcome != UninstallOutcome::Done {
        complain(format_args!("not everything was removed: {outcome:?}"));
    }
    outcome.exit_code()
}

/// Unlike `eprintln!`, this does not panic when whoever has started this process
/// has stopped listening.
fn complain(what: Arguments) {
    let _ = writeln!(io::stderr(), "earrust: {what}");
}

#[cfg(test)]
mod tests;
