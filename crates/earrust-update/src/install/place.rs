//! Puts the program where there may be none yet, and takes it away again: the
//! file part of a setup and an uninstall.
//!
//! Both work with the names, the lock and the exchange of an update. A copy
//! that is updating itself is therefore never set up over, and the other way
//! round.

use std::io::{self, Read};
use std::path::{self, Path, PathBuf};
use std::sync::Arc;

use super::files::{self, Disk, Files};
use super::lock::{Lock, is_denied};
use super::names::{Names, is_file, is_free, real_place};
use super::stage::{Claim, Workspace};
use super::swap;
use crate::digest::Digest;
use crate::{Error, Result};

/// Copies what `source` has left next to `target` and verifies the copy as it
/// is on disk. Neither `target` nor its folder has to exist; a program that is
/// there, whatever its version, stays as it is until [`Placed::swap`].
///
/// Only one process at a time can do this or update the program at `target`:
/// [`Error::Busy`] until the other one is done. [`Error::NotWritable`] when
/// this user may not change the folder or the program. After an error nothing
/// is left behind, no created folder either; only the unfinished files of an
/// earlier attempt may be gone.
pub fn place(target: &Path, source: &mut dyn Read) -> Result<Placed> {
    place_with(target, source, Arc::new(Disk))
}

pub(super) fn place_with(
    target: &Path,
    source: &mut dyn Read,
    files: Arc<dyn Files>,
) -> Result<Placed> {
    // Outlives the claim if something fails: the lock is a file in the folder.
    let folders = Folders::create_for(target, files.clone())?;
    let names = Names::at(target)?;
    let workspace = Workspace::claim(names, files)?;
    let (claim, digest) = workspace.stage_copy(source)?;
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

/// The new program is in place, and everything can still be put back. Dropping
/// this is an [`undo`](Self::undo) that cannot say whether it worked.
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
    /// error there was no program before, and the new one, which is probably
    /// running, or a folder that was created for it is still there.
    pub fn undo(mut self) -> Result<()> {
        self.put_back()
    }

    fn put_back(&mut self) -> Result<()> {
        let Some((Site { claim, mut folders }, backup)) = self.open.take() else {
            return Ok(());
        };
        match backup {
            Some(backup) => swap::undo(&*claim.files, &claim.names, backup)?,
            None => swap::remove_patiently(&*claim.files, &claim.names.exe)?,
        }
        // The lock is a file in the folder.
        drop(claim);
        Ok(folders.remove()?)
    }
}

impl Drop for Swapped {
    fn drop(&mut self) {
        let _ = self.put_back();
    }
}

/// Takes an installed program away: moves `target` to `aside`, deletes what
/// updates have left next to it, and then its folder if nothing else is in it.
/// A program can do this to itself, because a running one can be moved, though
/// not deleted.
///
/// `aside` must not exist, but its folder must, on the same volume as `target`:
/// on another one the error is an [`Error::Io`] of the kind
/// [`CrossesDevices`](io::ErrorKind::CrossesDevices). After any error, which
/// includes [`Error::Busy`] during an update, nothing has changed.
///
/// `Ok` means that there is no program at `target` any more. If there was none
/// before, there is nothing at `aside` either. Returned is what could not be
/// deleted because it is in use, such as a previous version that still runs, or
/// the empty folder when it is the working directory of a process.
pub fn remove(target: &Path, aside: &Path) -> Result<Vec<PathBuf>> {
    remove_with(target, aside, &Disk)
}

pub(super) fn remove_with(target: &Path, aside: &Path, files: &dyn Files) -> Result<Vec<PathBuf>> {
    let names = match Names::at(target) {
        // Not even the folder is there.
        Err(error) if error.kind() == io::ErrorKind::NotFound && is_free(target) => {
            return Ok(Vec::new());
        }
        names => names?,
    };
    // No claim: it would delete files even when the program cannot be moved.
    let lock = Lock::acquire(&names)?;
    if !is_free(&names.exe) {
        let aside = real_place(aside)?;
        if !is_free(&aside) {
            // The move would replace it.
            return Err(io::Error::from(io::ErrorKind::AlreadyExists).into());
        }
        files.rename(&names.exe, &aside)?;
    }
    for path in names.leftovers() {
        let _ = swap::remove_patiently(files, &path);
    }
    // The lock is a file in the folder.
    drop(lock);
    let mut remaining: Vec<_> = names.leftovers().collect();
    if let Some(folder) = names.exe.parent()
        && files::remove_if_empty(files, folder).is_err()
    {
        remaining.push(folder.to_path_buf());
    }
    Ok(remaining)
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
