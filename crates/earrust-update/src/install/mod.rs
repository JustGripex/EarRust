//! Replaces the program with a verified download and restarts it.
//!
//! All files are next to the program: see [`names`]. The exchange itself is in
//! [`swap`], and what is left of an interrupted one goes away in [`clean_up`].
//! A setup shares all of that, the lock included: see [`mod@place`].

mod files;
mod launch;
mod lock;
mod names;
mod place;
mod stage;
mod startup;
mod swap;

#[cfg(test)]
mod place_tests;
#[cfg(test)]
mod process_tests;
#[cfg(test)]
pub(crate) mod testing;
#[cfg(test)]
mod tests;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use crate::{Cancel, Error, Result};
use files::Disk;
use lock::Lock;
use names::Names;
use stage::Claim;

pub use launch::{Predecessor, QUIT_BY_USER, Successor};
pub use names::is_linked;
pub use place::{FolderOutcome, FolderRule, Placed, Removed, Swapped, place, remove};
pub use stage::Staged;
pub(crate) use stage::Workspace;
pub use startup::clean_up;

/// Tells a new version that it was started by the old one. The old one's
/// process id follows as an argument of its own; see [`Predecessor`]. A program
/// that finds it must start whatever else it is given: an argument it does not
/// know can come from an older or newer version, and is to be ignored.
pub const HANDOVER_FLAG: &str = "--after-update";

/// How long a new version has to report in. Virus scanners can hold a program
/// they do not know for a long time before it runs.
const START_PATIENCE: Duration = Duration::from_secs(60);

/// Whether this user can replace `exe`. Leaves nothing behind.
pub fn can_install(exe: &Path) -> bool {
    Names::of(exe).is_ok_and(|names| {
        files::is_renamable(&names.exe) && matches!(Lock::acquire(&names), Ok(_) | Err(Error::Busy))
    })
}

/// The new version is in place, and the old one is still around. Dropping this
/// keeps the new version: it runs from the next start on.
#[derive(Debug)]
pub struct Installed {
    claim: Claim,
    backup: PathBuf,
}

impl Installed {
    /// Starts the new version with `args`, followed by [`HANDOVER_FLAG`] and
    /// this process's id, in the program's folder, and waits up to a minute
    /// until it reports in through [`Predecessor::report_in`]. Time that the
    /// computer sleeps does not count. If it does not report in, if it ends, or
    /// when cancelled, nothing of it keeps running and the old version is put
    /// back. Only a new version that ends with [`QUIT_BY_USER`] stays.
    ///
    /// After `Ok` this process must exit soon: the new one is waiting for that.
    /// If the user has asked to quit in the meantime, call [`Successor::end`]
    /// first.
    ///
    /// After an error nothing of the new version is left, neither running nor
    /// on disk, except for [`Error::RollbackFailed`] and when the text of
    /// [`Error::StartFailed`] says that it could not be ended.
    pub fn relaunch(self, args: &[OsString], cancel: &Cancel) -> Result<Successor> {
        self.relaunch_within(args, cancel, START_PATIENCE)
    }

    fn relaunch_within(
        self,
        args: &[OsString],
        cancel: &Cancel,
        patience: Duration,
    ) -> Result<Successor> {
        let Self { claim, backup } = self;
        let started = launch::start(&claim.names, args, cancel, patience);
        if started.is_err() {
            swap::undo(&*claim.files, &claim.names, backup)?;
        }
        started
    }
}

/// Tries a rollback again that ended in [`Error::RollbackFailed`], with the
/// `backup` from that error. Every failure is `RollbackFailed` again, also when
/// somebody else is updating. Can take a few seconds.
///
/// `Ok` means that there is a program at `exe`. That is also so when the backup
/// no longer exists, because the user has renamed it by hand or a new version
/// that works has deleted it. If both are missing it is a failure: there is
/// nothing to run, and nobody should be told otherwise.
pub fn put_back(exe: &Path, backup: &Path) -> Result<()> {
    if names::is_free(backup) && Names::of(exe).is_ok() {
        return Ok(());
    }
    let again = || -> Result<()> {
        let claim = Claim::new(Names::by_backup(exe, backup)?, Arc::new(Disk))?;
        swap::undo(&*claim.files, &claim.names, backup.to_path_buf())
    };
    again().map_err(|_| Error::RollbackFailed {
        backup: backup.to_path_buf(),
    })
}
