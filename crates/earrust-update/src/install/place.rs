//! Puts the program where there may be none yet, and takes it away again: the
//! file part of a setup and an uninstall.
//!
//! Both work with the names, the lock and the exchange of an update. A copy
//! that is updating itself is therefore never set up over, and the other way
//! round.

use std::fs::File;
use std::io::{self, Read, Seek};
use std::path::{self, Path, PathBuf};
use std::sync::Arc;

use super::files::{self, Disk, Files};
use super::lock::{Lock, is_denied};
use super::names::{Names, invalid, is_file, is_free, real_place};
use super::stage::{Claim, Workspace};
use super::swap;
use crate::digest::Digest;
use crate::{Error, Result};

/// Copies the program `source` next to `target` and verifies the copy as it is
/// on disk. Neither `target` nor its folder has to exist; a program that is
/// there, whatever its version, stays as it is until [`Placed::swap`].
///
/// `source` is read from its beginning, wherever it stands. It has to be a
/// whole program that carries a version: [`Error::Io`] of the kind
/// [`UnexpectedEof`](io::ErrorKind::UnexpectedEof) when it ends before the
/// length of the file, [`Error::WrongVersion`] without a version.
///
/// Only one process at a time can do this or update the program at `target`:
/// [`Error::Busy`] until the other one is done. That can be hours. A program
/// that runs and has downloaded an update holds on to it until it restarts, so
/// let it quit and wait for the end of its process before calling this.
///
/// [`Error::NotWritable`] when this user may not change the folder or the
/// program. An [`Error::Io`] of the kind
/// [`InvalidInput`](io::ErrorKind::InvalidInput) when `target` or its folder is
/// a link; links further up are followed. After an error nothing is left
/// behind, no created folder either; only the unfinished files of an earlier
/// attempt may be gone.
pub fn place(target: &Path, source: &mut File) -> Result<Placed> {
    source.rewind()?;
    let size = source.metadata()?.len();
    place_with(target, source, size, Arc::new(Disk))
}

pub(super) fn place_with(
    target: &Path,
    source: &mut dyn Read,
    size: u64,
    files: Arc<dyn Files>,
) -> Result<Placed> {
    // Outlives the claim if something fails: the lock is a file in the folder.
    let folders = Folders::create_for(target, files.clone())?;
    let names = Names::at(target)?;
    let workspace = Workspace::claim(names, files)?;
    let (claim, digest) = workspace.stage_copy(source, size)?;
    if is_file(&claim.names.exe) {
        // Now, because later it would be in the middle of the exchange.
        files::check_renamable(&claim.names.exe).map_err(not_writable)?;
    }
    Ok(Placed {
        site: Site { claim, folders },
        digest,
    })
}

/// A verified copy next to its place. Dropping this deletes it, and the folders
/// that were created for it.
#[derive(Debug)]
#[must_use = "nothing is installed until `swap`"]
pub struct Placed {
    site: Site,
    digest: Digest,
}

impl Placed {
    /// Puts the copy in place. A program that was there is kept as a backup and
    /// can keep running. After an error everything is as it was before
    /// [`place`], except for [`Error::RollbackFailed`]: then there is no
    /// program in place, and [`put_back`](crate::put_back) can try again.
    pub fn swap(self) -> Result<Swapped> {
        let Self { site, digest } = self;
        let Claim { names, files, .. } = &site.claim;
        let backup = if is_free(&names.exe) {
            swap::install_first(&**files, names, &digest)?;
            None
        } else {
            Some(swap::install(&**files, names, &digest)?)
        };
        Ok(Swapped {
            open: Some((site, backup)),
        })
    }
}

/// The new program is in place, and everything can still be put back.
///
/// Always end this with [`commit`](Self::commit) or [`undo`](Self::undo).
/// Dropping it is an `undo` that cannot say whether it worked, and nothing at
/// all happens when the process ends first: by `process::exit`, by being ended
/// from outside, or by a panic in a program built with `panic = "abort"`. The
/// new program, which is verified, then stays in place, Windows releases the
/// lock, and the backup stays next to the program until its next
/// [`clean_up`](crate::clean_up).
#[derive(Debug)]
#[must_use = "dropping this puts the old program back"]
pub struct Swapped {
    /// `None` once it is decided. The path is that of the backup, if there was
    /// a program before.
    open: Option<(Site, Option<PathBuf>)>,
}

impl Swapped {
    /// Makes it final. A backup that is still in use, because the old program
    /// runs, is left to the [`clean_up`](crate::clean_up) of the new one; this
    /// waits up to two seconds for it.
    pub fn commit(mut self) {
        if let Some((mut site, backup)) = self.open.take() {
            site.folders.keep();
            if let Some(backup) = backup {
                let _ = swap::remove_patiently(&*site.claim.files, &backup);
            }
        }
    }

    /// Puts everything back as it was before [`place`]. Can take a few seconds.
    ///
    /// Every error means that this was not possible. With
    /// [`Error::RollbackFailed`] the old program is still at the path in the
    /// error, and [`put_back`](crate::put_back) can try again. With any other
    /// error there was no program before, and either the new one is still in
    /// place, probably because it runs, or only an empty folder that was
    /// created for it is left.
    pub fn undo(mut self) -> Result<()> {
        self.put_back()
    }

    fn put_back(&mut self) -> Result<()> {
        let Some((mut site, backup)) = self.open.take() else {
            return Ok(());
        };
        let Claim { names, files, .. } = &site.claim;
        let undone = match backup {
            Some(backup) => swap::undo(&**files, names, backup),
            None => swap::remove_patiently(&**files, &names.exe).map_err(Error::from),
        };
        if undone.is_err() {
            // The new program is in them.
            site.folders.keep();
            return undone;
        }
        // The lock is a file in the folder.
        drop(site.claim);
        Ok(site.folders.remove()?)
    }
}

impl Drop for Swapped {
    fn drop(&mut self) {
        let _ = self.put_back();
    }
}

/// What [`remove`] may do with the folder of the program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FolderRule {
    /// For a program that lies in a folder of the user, such as the downloads.
    Keep,
    /// For the folder that a setup has created, and for no other: a folder of
    /// the user can be empty without the program too.
    DeleteIfEmpty,
}

/// What has become of the folder of a program that was removed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FolderOutcome {
    /// Nobody tried to delete it: that was not asked for, or there was neither
    /// a program nor anything of an update in it, or it does not exist.
    Untouched,
    Deleted,
    /// It stays because something is in it, or because nobody can tell. That is
    /// a file of the user or one of [`Removed::in_use`]. Never delete it with
    /// its contents.
    NotEmpty,
    /// Nothing is in it, but it cannot be deleted. Most likely it is the
    /// working directory of a process.
    Empty,
}

/// What [`remove`] has left.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Removed {
    /// Files of the updater that could not be deleted, most likely because a
    /// previous version still runs from them. They are ours, and may be
    /// deleted later. As long as there are any, their folder stays as well.
    pub in_use: Vec<PathBuf>,
    pub folder: FolderOutcome,
}

/// Takes an installed program away: moves `target` to `aside`, deletes what
/// updates have left next to it, and then its folder if `folder` allows it and
/// nothing else is in it. A program can do this to itself, because a running
/// one can be moved, though not deleted.
///
/// After any error nothing has changed. `Ok` means that there is no program at
/// `target` any more. If there was none before, there is nothing at `aside`
/// either.
///
/// [`Error::Busy`] and [`Error::NotWritable`] are those of [`place`]: a running
/// copy has to quit first here too. An [`Error::Io`] can be of these kinds:
///
/// - [`CrossesDevices`](io::ErrorKind::CrossesDevices): `aside` is on another
///   volume than `target`, where a running program cannot be moved to.
/// - [`AlreadyExists`](io::ErrorKind::AlreadyExists): there is something at
///   `aside`. It is never replaced.
/// - [`InvalidInput`](io::ErrorKind::InvalidInput): `aside` is in the folder of
///   `target`, or `target` or its folder is a link.
/// - [`NotFound`](io::ErrorKind::NotFound): the folder of `aside` is missing,
///   or the drive of `target` is. Nobody can tell then whether there is a
///   program on it; a locked drive is an error of another kind. That only the
///   folder of `target` is missing is no error: then the program is gone.
pub fn remove(target: &Path, aside: &Path, folder: FolderRule) -> Result<Removed> {
    remove_with(target, aside, folder, &Disk)
}

pub(super) fn remove_with(
    target: &Path,
    aside: &Path,
    folder: FolderRule,
    files: &dyn Files,
) -> Result<Removed> {
    let names = match Names::at(target) {
        Err(error) if error.kind() == io::ErrorKind::NotFound && is_surely_gone(target) => {
            return Ok(Removed {
                in_use: Vec::new(),
                folder: FolderOutcome::Untouched,
            });
        }
        names => names?,
    };
    // No claim: it would delete files even when the program cannot be moved.
    let lock = Lock::acquire(&names)?;
    let has_program = !is_free(&names.exe);
    let was_here = has_program || names.leftovers().next().is_some();
    if has_program {
        let aside = real_place(aside)?;
        if aside.parent() == names.exe.parent() {
            // It would keep the folder, or be deleted as one of the leftovers.
            return Err(invalid("a program cannot be moved aside in its own folder").into());
        }
        let program = files.open_guarded(&names.exe)?;
        files.move_open(&program, &aside)?;
    }
    for path in names.leftovers() {
        let _ = swap::remove_patiently(files, &path);
    }
    // Before the lock is released: after that they can be those of a setup.
    let in_use = names.leftovers().collect();
    // The lock is a file in the folder.
    drop(lock);
    let folder = match names.exe.parent() {
        // Without a parent it is a drive.
        Some(path)
            if was_here && folder == FolderRule::DeleteIfEmpty && path.parent().is_some() =>
        {
            match files::remove_if_empty(files, path) {
                Ok(true) => FolderOutcome::Deleted,
                Ok(false) => FolderOutcome::NotEmpty,
                Err(_) => FolderOutcome::Empty,
            }
        }
        _ => FolderOutcome::Untouched,
    };
    Ok(Removed { in_use, folder })
}

/// Whether nothing is at `path` and that can be told: what is there of the way
/// to it has to be a folder, and not a link to a drive that is missing.
fn is_surely_gone(path: &Path) -> bool {
    path::absolute(path).is_ok_and(|path| {
        let there = path.ancestors().find(|place| !is_free(place));
        is_free(&path) && there.is_some_and(Path::is_dir)
    })
}

/// Where a program is being set up. The fields are dropped in this order: the
/// claim has files in the folders.
#[derive(Debug)]
struct Site {
    claim: Claim,
    folders: Folders,
}

/// The folders that did not exist before, outermost first. They are deleted
/// again at the end, unless something is in them.
#[derive(Debug)]
struct Folders {
    files: Arc<dyn Files>,
    created: Vec<PathBuf>,
}

impl Folders {
    /// Creates what is missing of the folder of `file`.
    fn create_for(file: &Path, files: Arc<dyn Files>) -> Result<Self> {
        let file = path::absolute(file)?;
        let missing: Vec<_> = file
            .ancestors()
            .skip(1)
            .take_while(|folder| is_free(folder))
            .collect();
        let mut folders = Self {
            files,
            created: Vec::new(),
        };
        for folder in missing.into_iter().rev() {
            match folders.files.create_folder(folder) {
                Ok(()) => folders.created.push(folder.to_path_buf()),
                // Somebody else was faster, so it is not ours to delete.
                Err(_) if folder.is_dir() => {}
                Err(error) => return Err(not_writable(error)),
            }
        }
        Ok(folders)
    }

    fn keep(&mut self) {
        self.created.clear();
    }

    fn remove(&mut self) -> io::Result<()> {
        while let Some(folder) = self.created.pop() {
            if !files::remove_if_empty(&*self.files, &folder)? {
                // Then those around it are not empty either.
                self.keep();
            }
        }
        Ok(())
    }
}

impl Drop for Folders {
    fn drop(&mut self) {
        let _ = self.remove();
    }
}

fn not_writable(error: io::Error) -> Error {
    if is_denied(&error) {
        Error::NotWritable
    } else {
        error.into()
    }
}
