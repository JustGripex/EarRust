//! From an open download to a verified file that is ready to be installed.

use std::fs::File;
use std::path::Path;

use semver::Version;

use super::Installed;
use super::files::{Disk, Files};
use super::lock::Lock;
use super::names::{Names, is_file};
use super::swap;
use crate::digest::Digest;
use crate::{Error, Result, program};

/// The right to change the files of one program. Unfinished files are deleted
/// when it ends, then the lock is released.
#[derive(Debug)]
pub(super) struct Claim {
    pub names: Names,
    pub files: Box<dyn Files>,
    _lock: Lock,
}

impl Claim {
    pub fn new(names: Names, files: Box<dyn Files>) -> Result<Self> {
        let lock = Lock::acquire(&names)?;
        Ok(Self {
            names,
            files,
            _lock: lock,
        })
    }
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
        let claim = Claim::new(Names::of(exe)?, files)?;
        for stale in [&claim.names.part, &claim.names.new] {
            if is_file(stale) {
                claim.files.remove(stale)?;
            }
        }
        Ok(Self { claim })
    }

    /// The file to write the download to.
    pub(crate) fn create_part(&self) -> Result<File> {
        Ok(self.claim.files.create(&self.claim.names.part)?)
    }

    /// Checks the finished download as it is on disk: the digest first, then
    /// whether the program says that it is the version it was offered as.
    pub(crate) fn stage(
        self,
        part: File,
        size: u64,
        digest: &Digest,
        version: &Version,
    ) -> Result<Staged> {
        let Self { claim } = self;
        let synced = claim.files.sync(&part);
        drop(part);
        synced?;
        let mut file = swap::open_verified(&*claim.files, &claim.names.part, digest)?;
        if file.metadata()?.len() != size {
            return Err(Error::DigestMismatch);
        }
        if program::version_of(&mut file)?.as_ref() != Some(version) {
            return Err(Error::WrongVersion);
        }
        claim.files.rename_open(&file, &claim.names.new)?;
        drop(file);
        Ok(Staged {
            claim,
            digest: *digest,
            version: version.clone(),
        })
    }
}

/// A verified new version next to the program. Dropping it deletes it.
#[derive(Debug)]
pub struct Staged {
    claim: Claim,
    digest: Digest,
    version: Version,
}

impl Staged {
    /// Puts the new version in place; the running program is not affected.
    /// [`Error::Superseded`] when the program on disk is no longer older than
    /// this version. After an error what was there before is still in place,
    /// except for [`Error::RollbackFailed`].
    pub fn install(self) -> Result<Installed> {
        let Self {
            claim,
            digest,
            version,
        } = self;
        // The program that is running can be older than the one on disk: a copy
        // in another Windows session may have updated it.
        let on_disk = program::embedded_version(&claim.names.exe);
        if on_disk.is_some_and(|on_disk| on_disk.cmp_precedence(&version).is_ge()) {
            return Err(Error::Superseded);
        }
        let backup = swap::install(&*claim.files, &claim.names, &digest)?;
        Ok(Installed { claim, backup })
    }
}
