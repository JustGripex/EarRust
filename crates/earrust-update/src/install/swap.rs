//! Puts the new version in the place of the old one, and back.
//!
//! The usual way never leaves the program's path empty: the old version gets a
//! second name (a hard link), then the new one is renamed over the first. A
//! running program can be replaced like this because its file lives on under
//! the second name. Where that does not work, two renames do it; if the machine
//! stops between them, the old version is complete under its backup name. The
//! way back is one rename as well, or two if the new version cannot be ended.
//!
//! Installing always takes two renames on FAT and exFAT, which have no hard links. Nothing of
//! ours runs then to repair it: the user renames `earrust.exe.update-old` to
//! `earrust.exe`.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use std::{io, thread};

use super::files::{Files, while_denied};
use super::names::{Names, is_file};
use crate::digest::{self, Digest};
use crate::{Error, Result};

const REMOVE_PATIENCE: Duration = Duration::from_secs(2);
const REMOVE_PAUSE: Duration = Duration::from_millis(50);

/// Opens a file and checks its contents through the handle it returns.
///
/// As long as the handle is open, no other process can open the file for
/// writing, rename or delete it, so what was checked is what gets renamed. It
/// does not protect against somebody who mapped the file into memory for
/// writing beforehand, nor against changes after the handle is closed. A
/// program running as the same user can replace anything in this folder at any
/// other time; this only keeps the check and the rename together.
pub(super) fn open_verified(files: &dyn Files, path: &Path, digest: &Digest) -> Result<File> {
    let mut file = files.open_guarded(path)?;
    if digest::of_reader(&mut file)? != *digest {
        return Err(Error::DigestMismatch);
    }
    Ok(file)
}

/// Installs the staged file and returns where the old version is now.
pub(super) fn install(files: &dyn Files, names: &Names, digest: &Digest) -> Result<PathBuf> {
    let new = open_verified(files, &names.new, digest)?;

    let backup = names.free_backup()?;
    if files.hard_link(&names.exe, &backup).is_ok() {
        if files.rename_open(&new, &names.exe).is_ok() {
            return Ok(backup);
        }
        // If this fails the name stays taken, and the next one is used.
        let _ = files.remove(&backup);
    }

    let backup = names.free_backup()?;
    files.rename(&names.exe, &backup)?;
    let Err(error) = files.rename_open(&new, &names.exe) else {
        return Ok(backup);
    };
    match files.rename(&backup, &names.exe) {
        Ok(()) => Err(error.into()),
        Err(_) => Err(Error::RollbackFailed { backup }),
    }
}

/// Installs the staged file where there is no program yet. If there suddenly is
/// one, that is an error: it would be replaced without a backup.
pub(super) fn install_first(files: &dyn Files, names: &Names, digest: &Digest) -> Result<()> {
    let new = open_verified(files, &names.new, digest)?;
    Ok(files.move_open(&new, &names.exe)?)
}

/// Puts the old version back over an installed one that did not start.
pub(super) fn undo(files: &dyn Files, names: &Names, backup: PathBuf) -> Result<()> {
    // Patiently, unlike when installing: the new version was running until just
    // now, and this way the path is never empty.
    if while_denied(|| files.rename(&backup, &names.exe)).is_ok() {
        return Ok(());
    }
    // The new version still runs, for example in another Windows session. Then
    // it cannot be replaced, but it can be renamed.
    if files.rename(&names.exe, &names.new).is_err() {
        return Err(Error::RollbackFailed { backup });
    }
    if files.rename(&backup, &names.exe).is_err() {
        // Better the version that did not start than none at all.
        let _ = files.rename(&names.new, &names.exe);
        return Err(Error::RollbackFailed { backup });
    }
    // What cannot be removed now is left to the next clean-up.
    let _ = remove_patiently(files, &names.new);
    Ok(())
}

/// The file of a process that just ended stays locked for a moment.
pub(super) fn remove_patiently(files: &dyn Files, path: &Path) -> io::Result<()> {
    let deadline = Instant::now() + REMOVE_PATIENCE;
    while is_file(path) {
        match files.remove(path) {
            Err(error) if Instant::now() >= deadline => return Err(error),
            Err(_) => thread::sleep(REMOVE_PAUSE),
            Ok(()) => break,
        }
    }
    Ok(())
}
