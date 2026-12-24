//! From an open download to a verified file that is ready to be installed.

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use std::sync::Arc;

use semver::Version;

use super::Installed;
use super::files::{Disk, Files};
use super::lock::Lock;
use super::names::{Names, is_file};
use super::swap;
use crate::digest::{self, Digest};
use crate::{Error, Result, program};

/// The right to change the files of one program. Unfinished files are deleted
/// when it ends, then the lock is released.
#[derive(Debug)]
pub(super) struct Claim {
    pub names: Names,
    pub files: Arc<dyn Files>,
    _lock: Lock,
}

impl Claim {
    pub fn new(names: Names, files: Arc<dyn Files>) -> Result<Self> {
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
        Self::claim(Names::of(exe)?, files.into())
    }

    pub(super) fn claim(names: Names, files: Arc<dyn Files>) -> Result<Self> {
        let claim = Claim::new(names, files)?;
        let Names { part, new, .. } = &claim.names;
        if is_file(part) {
            claim.files.remove(part)?;
        }
        if is_file(new) {
            match claim.files.remove(new) {
                // A version that was taken back can still run from it, as in
                // another Windows session. It can be renamed all the same, and
                // is deleted like any other version that was replaced.
                Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                    claim.files.rename(new, &claim.names.free_backup()?)?;
                }
                result => result?,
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
        self.finish(part, digest, |file| {
            if file.metadata()?.len() != size {
                return Err(Error::DigestMismatch);
            }
            if program::version_of(file)?.as_ref() != Some(version) {
                return Err(Error::WrongVersion);
            }
            Ok(())
        })?;
        Ok(Staged {
            claim: self.claim,
            digest: *digest,
            version: version.clone(),
        })
    }

    /// Stages a copy of `source`, which is a program of `size` bytes. The
    /// digest only shows that the disk has what was read, so the size and the
    /// version have to show that this was a whole program. Only the contents
    /// are copied, and no other streams such as the mark of the web.
    pub(super) fn stage_copy(self, source: &mut dyn Read, size: u64) -> Result<(Claim, Digest)> {
        let mut part = self.create_part()?;
        let mut copied = 0;
        let digest = digest::while_copying(source, |bytes| {
            copied += bytes.len() as u64;
            self.claim.files.write(&mut part, bytes)
        })?;
        if copied != size {
            let why = format!("read {copied} bytes of a program of {size}");
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, why).into());
        }
        self.finish(part, &digest, |file| {
            program::version_of(file)?.ok_or(Error::WrongVersion)?;
            Ok(())
        })?;
        Ok((self.claim, digest))
    }

    /// Brings the part to the disk, verifies it there and gives it the name
    /// from which it is installed.
    fn finish(
        &self,
        part: File,
        digest: &Digest,
        check: impl FnOnce(&mut File) -> Result<()>,
    ) -> Result<()> {
        let Claim { names, files, .. } = &self.claim;
        let synced = files.sync(&part);
        drop(part);
        synced?;
        let mut file = swap::open_verified(&**files, &names.part, digest)?;
        check(&mut file)?;
        Ok(files.rename_open(&file, &names.new)?)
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
