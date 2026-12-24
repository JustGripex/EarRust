//! Takes the installed copy away again. Always the one that Windows lists, or
//! that is where a setup puts it, never the program that happens to be running:
//! a portable copy cannot delete itself like this.

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use earrust_update::{Error, FolderOutcome, Removed, Version};

use super::layout::{aside_next_to, foreign_location, installed_exe, is_inside, is_next_to};
use super::outcome::{Left, Reason, UninstallOutcome};
use super::progress::{Progress, Reporter, Step};
use super::startup::StartupEntry;
use super::system::{Program, Running, System};
use super::{check_user, open};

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
    /// Where it is, or was: somebody can have deleted it, and only the rest is
    /// left to be removed.
    pub exe: PathBuf,
    /// `None` if the program is damaged or missing.
    pub version: Option<Version>,
}

/// The copy that [`uninstall`] would remove. `None` if there is none. An error
/// if it cannot be found out what there is, for example because the drive is
/// missing. Reads the program: not for the UI thread.
pub fn find_installation(system: &dyn System) -> io::Result<Option<Installation>> {
    Ok(find(system)?.map(|(installation, _)| installation))
}

/// Also returns the folder in the entry if that is not one of ours.
///
/// Only a program in a folder that a setup can have created is the installed
/// one, since that folder is deleted with it. An entry that names any other, or
/// none because the setup was ended while writing it, still means that there was
/// a setup, and then the program is in the usual place.
///
/// Without any entry, a program in that place is the installed one as well: the
/// setup was ended before writing it, or somebody has deleted it. A later setup
/// would replace that program, so it has to be possible to remove it.
fn find(system: &dyn System) -> io::Result<Option<(Installation, Option<PathBuf>)>> {
    let Some(registration) = system.registration()? else {
        let exe = system.folders().exe();
        return match system.program(&exe) {
            Ok(Program::Version(version)) => {
                let version = Some(version);
                Ok(Some((Installation { exe, version }, None)))
            }
            // Nobody can tell whether a damaged one is ours. A setup repairs it.
            Ok(Program::Missing | Program::Damaged) => Ok(None),
            // The drive is gone, and nothing says that there was one.
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        };
    };
    let exe = installed_exe(&registration).unwrap_or_else(|| system.folders().exe());
    let version = match system.program(&exe)? {
        Program::Missing | Program::Damaged => None,
        Program::Version(version) => Some(version),
    };
    let foreign = foreign_location(&registration).map(Path::to_path_buf);
    Ok(Some((Installation { exe, version }, foreign)))
}

/// Removes the installed copy: first the program, and only if that works
/// everything that belongs to it. Goes on after any later step that fails, and
/// never puts anything back. A program that cannot be removed is started again
/// if it had to quit for this.
///
/// If the program is missing already, the rest is removed.
///
/// Blocks for as long as it takes, up to about ten seconds with a program that
/// does not quit. `progress` is called on this thread. Cannot be cancelled.
pub fn uninstall(
    system: &dyn System,
    options: UninstallOptions,
    progress: &mut dyn FnMut(Progress),
) -> UninstallOutcome {
    let nothing_done = |reason| UninstallOutcome::Incomplete(vec![Left::Program(reason)]);
    let mut reporter = Reporter::new(progress);
    if let Err(reason) = check_user(system) {
        return nothing_done(reason);
    }
    let _lock = match system.lock() {
        Ok(Some(lock)) => lock,
        Ok(None) => return UninstallOutcome::Busy,
        Err(error) => return nothing_done(error.into()),
    };
    let (exe, foreign) = match find(system) {
        Ok(Some((installation, foreign))) => (installation.exe, foreign),
        Ok(None) => return UninstallOutcome::NotInstalled,
        Err(error) => return nothing_done(error.into()),
    };
    if system.is_linked(&exe) {
        return nothing_done(Reason::Linked);
    }
    let mut left = Vec::new();

    reporter.at(Step::CloseApp, 0.05);
    let closed = close(system, &exe, &mut reporter);
    if closed == Closed::NotAll {
        left.push(Left::Running);
    }
    reporter.at(Step::RemoveProgram, 0.4);
    match remove_program(system, &exe) {
        Ok(removed) => left.extend(clean_up(system, &exe, removed)),
        Err(error) => {
            left.push(Left::Program(error.into()));
            if closed == Closed::Some
                && let Err(reason) = open(system, &exe)
            {
                left.push(Left::NotRestarted(reason));
            }
            reporter.finished();
            return UninstallOutcome::Incomplete(left);
        }
    }
    reporter.at(Step::Startup, 0.8);
    if let Err(error) = remove_startup_entry(system, &exe) {
        left.push(Left::Startup(error.into()));
    }
    reporter.at(Step::Shortcut, 0.85);
    if let Err(error) = remove_shortcut(system, &exe) {
        left.push(Left::Shortcut(error.into()));
    }
    if options.delete_settings {
        reporter.at(Step::DeleteSettings, 0.9);
        if let Err(error) = delete_settings(system) {
            left.push(Left::Settings(error.into()));
        }
    }
    // Last of all: as long as it is listed, uninstalling once more goes on with
    // what is left, should this process be ended before.
    reporter.at(Step::Unregister, 0.95);
    if let Err(error) = system.unregister() {
        left.push(Left::Registration(error.into()));
    }
    left.extend(foreign.map(Left::ForeignFolder));
    reporter.finished();
    if left.is_empty() {
        UninstallOutcome::Done
    } else {
        UninstallOutcome::Incomplete(left)
    }
}

/// What has become of the copies that were running.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Closed {
    /// There were none.
    Nothing,
    /// All of them have quit.
    Some,
    /// Something is still running, or may be: there is a copy that nobody can
    /// tell the place of.
    NotAll,
}

/// Only what runs from the folder of the installed copy: a portable one is none
/// of our business. A copy that says nothing about its place is not asked: it
/// can be a portable one just as well.
fn close(system: &dyn System, exe: &Path, reporter: &mut Reporter) -> Closed {
    let Ok(mut copies) = system.running() else {
        return Closed::NotAll;
    };
    copies.retain(|copy| copy.exe().is_none_or(|it| is_next_to(it, exe)));
    let is_unknown = |copy: &dyn Running| copy.exe().is_none();
    let has_unknown = copies
        .iter()
        .any(|copy| is_unknown(&**copy) && !copy.wait(Duration::ZERO).unwrap_or(false));
    copies.retain(|copy| !is_unknown(&**copy));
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
                return Closed::NotAll;
            }
            let waited = look as f32 / looks as f32;
            reporter.at(Step::CloseApp, 0.05 + waited * 0.35);
        }
    }
    if has_unknown {
        Closed::NotAll
    } else if copies.is_empty() {
        Closed::Nothing
    } else {
        Closed::Some
    }
}

fn remove_startup_entry(system: &dyn System, exe: &Path) -> io::Result<()> {
    let program = system.startup_entry()?.program();
    if program.is_some_and(|it| system.is_same_place(&it, exe)) {
        system.set_startup_entry(&StartupEntry::default())?;
    }
    Ok(())
}

fn remove_shortcut(system: &dyn System, exe: &Path) -> io::Result<()> {
    let target = system.shortcut_target()?;
    if target.is_some_and(|target| system.is_same_place(&target, exe)) {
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

/// `exe` is always the program that [`find`] has found, since any other file
/// would be taken away just the same.
fn remove_program(system: &dyn System, exe: &Path) -> Result<Removed, Error> {
    let folder = exe.parent().unwrap_or(exe);
    let mut result = Err(io::Error::from(io::ErrorKind::InvalidInput).into());
    let asides = system.folders().asides().into_iter();
    for aside in asides.chain(aside_next_to(exe)) {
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
            // It is being updated. Another place does not help.
            Err(Error::Busy) => break,
            // A program cannot be moved to another volume while it runs, nor to
            // a folder that does not exist or belongs to somebody else. Nothing
            // has changed.
            Err(_) => {}
        }
    }
    result
}

/// Tries once more to delete what is ours, and says what is left. Nothing but
/// empty folders and files that are known to be ours is ever deleted.
fn clean_up(system: &dyn System, exe: &Path, mut removed: Removed) -> Option<Left> {
    // In the same way as before, because only who holds the lock of the updater
    // may delete its files. There is no program any more that would be moved.
    if !removed.in_use.is_empty()
        && let Some(aside) = aside_next_to(exe)
        && matches!(system.program(exe), Ok(Program::Missing))
        && let Ok(again) = system.remove_program(exe, &aside)
    {
        removed = again;
    }
    if !removed.in_use.is_empty() {
        // Which keep the folder as well.
        return Some(Left::FilesInUse(removed.in_use));
    }
    let folder = exe.parent()?;
    match removed.folder {
        FolderOutcome::Deleted => None,
        // Untouched is one without a program in it. It was made for one, though.
        FolderOutcome::Untouched | FolderOutcome::NotEmpty | FolderOutcome::Empty => {
            match system.remove_empty_folder(folder) {
                Ok(true) => None,
                Err(_) if removed.folder != FolderOutcome::NotEmpty => {
                    Some(Left::EmptyFolder(folder.to_path_buf()))
                }
                _ => Some(Left::FolderWithFiles(folder.to_path_buf())),
            }
        }
    }
}

#[cfg(test)]
mod tests;
