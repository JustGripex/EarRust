//! Takes the installed copy away again. Always the one that Windows lists,
//! never the program that happens to be running: a portable copy cannot delete
//! itself like this.

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use earrust_update::{Error, FolderOutcome, Removed, Version};

use super::layout::{installed_exe, is_inside, is_same_path};
use super::outcome::{Left, Reason, UninstallOutcome};
use super::progress::{Progress, Reporter, Step};
use super::startup::StartupEntry;
use super::system::{Program, System};

/// How long the running program has for quitting, and in what pieces that is
/// waited for.
const PATIENCE: Duration = Duration::from_secs(10);
const LOOK: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UninstallOptions {
    /// Also deletes the settings, which a portable copy uses as well.
    pub delete_settings: bool,
}

/// The installed copy, as something to ask the user about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installation {
    pub exe: PathBuf,
    /// `None` if the program is damaged.
    pub version: Option<Version>,
}

/// The copy that [`uninstall`] would remove. `None` if there is none: Windows
/// does not list EarRust, or there is no program where it says. An error if that
/// cannot be found out, for example because the drive is missing. Reads the
/// program: not for the UI thread.
pub fn find_installation(system: &dyn System) -> io::Result<Option<Installation>> {
    let registration = system.registration()?;
    let Some(exe) = registration.as_ref().and_then(installed_exe) else {
        return Ok(None);
    };
    let version = match system.program(&exe)? {
        Program::Missing => return Ok(None),
        Program::Damaged => None,
        Program::Version(version) => Some(version),
    };
    Ok(Some(Installation { exe, version }))
}

/// Removes the installed copy. Goes on after a step that fails, and never puts
/// anything back.
///
/// Blocks for as long as it takes, up to about ten seconds with a program that
/// does not quit. `progress` is called on this thread. Cannot be cancelled.
pub fn uninstall(
    system: &dyn System,
    options: UninstallOptions,
    progress: &mut dyn FnMut(Progress),
) -> UninstallOutcome {
    let mut reporter = Reporter::new(progress);
    let _lock = match system.lock() {
        Ok(Some(lock)) => lock,
        Ok(None) => return UninstallOutcome::Busy,
        Err(error) => return UninstallOutcome::Incomplete(vec![Left::Program(error.into())]),
    };
    let exe = match find_installation(system) {
        Ok(Some(installation)) => installation.exe,
        Ok(None) => return UninstallOutcome::NotInstalled,
        Err(error) => return UninstallOutcome::Incomplete(vec![Left::Program(error.into())]),
    };
    let mut left = Vec::new();

    reporter.at(Step::CloseApp, 0.05);
    if !close(system, &exe, &mut reporter) {
        left.push(Left::Running);
    }
    reporter.at(Step::Startup, 0.4);
    if let Err(error) = remove_startup_entry(system, &exe) {
        left.push(Left::Startup(error.into()));
    }
    reporter.at(Step::Shortcut, 0.45);
    if let Err(error) = remove_shortcut(system, &exe) {
        left.push(Left::Shortcut(error.into()));
    }
    if options.delete_settings {
        reporter.at(Step::DeleteSettings, 0.5);
        if let Err(error) = delete_settings(system) {
            left.push(Left::Settings(error.into()));
        }
    }
    reporter.at(Step::RemoveProgram, 0.55);
    match remove_program(system, &exe) {
        Ok(removed) => {
            left.extend(clean_up(system, &exe, removed));
            // Last of all: until then, uninstalling can be started from there
            // once more.
            reporter.at(Step::Unregister, 0.95);
            if let Err(error) = system.unregister() {
                left.push(Left::Registration(error.into()));
            }
        }
        Err(error) => left.push(Left::Program(error.into())),
    }
    reporter.finished();
    if left.is_empty() {
        UninstallOutcome::Done
    } else {
        UninstallOutcome::Incomplete(left)
    }
}

/// Only the installed copy: a portable one is none of our business. `false` if
/// it is still running or nobody knows.
fn close(system: &dyn System, exe: &Path, reporter: &mut Reporter) -> bool {
    let Ok(mut copies) = system.running() else {
        return false;
    };
    copies.retain(|copy| copy.exe().is_some_and(|it| is_same_path(it, exe)));
    for copy in &copies {
        // If this fails, it does not end either.
        let _ = copy.ask_to_quit();
    }
    let looks = PATIENCE.div_duration_f32(LOOK) as u32;
    let mut look = 0;
    for copy in &copies {
        while !copy.wait(LOOK).unwrap_or(false) {
            look += 1;
            if look >= looks {
                return false;
            }
            let waited = look as f32 / looks as f32;
            reporter.at(Step::CloseApp, 0.05 + waited * 0.35);
        }
    }
    true
}

fn remove_startup_entry(system: &dyn System, exe: &Path) -> io::Result<()> {
    if system.startup_entry()?.is_for(exe) {
        system.set_startup_entry(&StartupEntry::default())?;
    }
    Ok(())
}

fn remove_shortcut(system: &dyn System, exe: &Path) -> io::Result<()> {
    let target = system.shortcut_target()?;
    if target.is_some_and(|target| is_same_path(&target, exe)) {
        system.restore_shortcut(None)?;
    }
    Ok(())
}

/// Tries all of them and returns the first error.
fn delete_settings(system: &dyn System) -> io::Result<()> {
    let folders = system.folders();
    let mut result = Ok(());
    for file in folders.settings_files() {
        result = result.and(system.delete_file(&file));
    }
    // One with something else in it stays, and that is fine.
    result.and(system.remove_empty_folder(&folders.settings).map(drop))
}

/// `exe` is always the program that Windows lists, since any other file would be
/// taken away just the same.
fn remove_program(system: &dyn System, exe: &Path) -> Result<Removed, Error> {
    let folder = exe.parent().unwrap_or(exe);
    let mut result = Err(io::Error::from(io::ErrorKind::InvalidInput).into());
    for aside in system.folders().asides() {
        if is_inside(&aside, folder) {
            continue;
        }
        // Can be there from an older process that had the same id. Nobody else
        // uses this name.
        let _ = system.delete_file(&aside);
        result = system.remove_program(exe, &aside);
        match &result {
            Ok(_) => {
                // Works when it is not the installed program itself that is
                // doing this. Otherwise the next setup sees to it.
                let _ = system.delete_file(&aside);
                break;
            }
            // A program cannot be moved to another volume while it runs, nor to
            // a folder that does not exist. Nothing has changed.
            Err(Error::Io(error))
                if matches!(
                    error.kind(),
                    io::ErrorKind::CrossesDevices | io::ErrorKind::NotFound
                ) => {}
            Err(_) => break,
        }
    }
    result
}

/// Tries once more to delete what is ours, and says what is left. Nothing but
/// empty folders and files that are known to be ours is ever deleted.
fn clean_up(system: &dyn System, exe: &Path, removed: Removed) -> Option<Left> {
    let mut in_use = removed.in_use;
    in_use.retain(|file| system.delete_file(file).is_err());
    if !in_use.is_empty() {
        // Which keep the folder as well.
        return Some(Left::FilesInUse(in_use));
    }
    let folder = exe.parent()?;
    match removed.folder {
        FolderOutcome::Untouched | FolderOutcome::Deleted => None,
        FolderOutcome::NotEmpty | FolderOutcome::Empty => {
            match system.remove_empty_folder(folder) {
                Ok(true) => None,
                Err(_) if removed.folder == FolderOutcome::Empty => {
                    Some(Left::EmptyFolder(folder.to_path_buf()))
                }
                _ => Some(Left::FolderWithFiles(folder.to_path_buf())),
            }
        }
    }
}

#[cfg(test)]
mod tests;
