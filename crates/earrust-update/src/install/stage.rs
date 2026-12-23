//! From an open download to a verified file that is ready to be installed.

use std::fs::File;
use std::path::Path;

use super::Installed;
use super::files::{Disk, Files};
use super::lock::Lock;
use super::names::{Names, is_file};
use super::swap;
use crate::digest::Digest;
use crate::{Error, Result};

/// The right to change the files of one program. Unfinished files are deleted
/// when it ends, then the lock is released.
#[derive(Debug)]
pub(super) struct Claim {
    pub names: Names,
    pub files: Box<dyn Files>,
    _lock: Lock,
}

impl Drop for Claim {
    fn drop(&mut self) {
        for path in [&self.names.part, &self.names.new] {
            if is_file(path) {
                // What cannot be removed now is left to the next clean-up.
                let _ = self.files.remove(path);
            }
        }
    }
}

/// A place to download to. Nothing remains of it unless it becomes [`Staged`].
#[derive(Debug)]
pub(crate) struct Workspace {
    claim: Claim,
}

impl Workspace {
    pub(crate) fn open(exe: &Path) -> Result<Self> {
        Self::open_with(exe, Box::new(Disk))
    }

    pub(super) fn open_with(exe: &Path, files: Box<dyn Files>) -> Result<Self> {
        let names = Names::of(exe)?;
        let lock = Lock::acquire(&names)?;
        for stale in [&names.part, &names.new] {
            if is_file(stale) {
                files.remove(stale)?;
            }
        }
        Ok(Self {
            claim: Claim {
                names,
                files,
                _lock: lock,
            },
        })
    }

    /// The file to write the download to.
    pub(crate) fn create_part(&self) -> Result<File> {
        Ok(self.claim.files.create(&self.claim.names.part)?)
    }

    /// Checks the finished download as it is on disk.
    pub(crate) fn stage(self, part: File, size: u64, digest: &Digest) -> Result<Staged> {
        let Self { claim } = self;
        let synced = claim.files.sync(&part);
        drop(part);
        synced?;
        let file = swap::open_verified(&*claim.files, &claim.names.part, digest)?;
        if file.metadata()?.len() != size {
            return Err(Error::DigestMismatch);
        }
        claim.files.rename_open(&file, &claim.names.new)?;
        drop(file);
        Ok(Staged {
            claim,
            digest: *digest,
        })
    }
}

/// A verified new version next to the program. Dropping it deletes it.
#[derive(Debug)]
pub struct Staged {
    claim: Claim,
    digest: Digest,
}

impl Staged {
    /// Puts the new version in place; the running program is not affected.
    /// After an error the old version is still in place, except for
    /// [`Error::RollbackFailed`].
    pub fn install(self) -> Result<Installed> {
        let Self { claim, digest } = self;
        let backup = swap::install(&*claim.files, &claim.names, &digest)?;
        Ok(Installed { claim, backup })
    }
}
