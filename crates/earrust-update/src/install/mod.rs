//! Replaces the program with a verified download and restarts it.
//!
//! All files are next to the program: see [`names`]. The exchange itself is in
//! [`swap`], and what is left of an interrupted one goes away in [`clean_up`].

mod files;
mod launch;
mod lock;
mod names;
mod stage;
mod startup;
mod swap;

#[cfg(test)]
mod process_tests;
#[cfg(test)]
pub(crate) mod testing;
#[cfg(test)]
mod tests;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::{Error, Result};
use lock::Lock;
use names::Names;
use stage::Claim;

pub use stage::Staged;
pub(crate) use stage::Workspace;
pub use startup::{await_predecessor, clean_up};

/// Tells a new version that it was started by the old one. The old one's
/// process id follows as an argument of its own; see [`await_predecessor`].
pub const HANDOVER_FLAG: &str = "--after-update";

/// How long a new version has to report in.
const START_PATIENCE: Duration = Duration::from_secs(10);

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
    /// this process's id, in the program's folder, and waits until it reports
    /// in through [`await_predecessor`]. If it cannot be started or ends before
    /// that, the old version is put back.
    ///
    /// After `Ok` this process must exit soon: the new one is waiting for that.
    pub fn relaunch(self, args: &[OsString]) -> Result<()> {
        self.relaunch_within(args, START_PATIENCE)
    }

    fn relaunch_within(self, args: &[OsString], patience: Duration) -> Result<()> {
        let Self { claim, backup } = self;
        let Err(cause) = launch::start(&claim.names, args, patience) else {
            return Ok(());
        };
        swap::undo(&*claim.files, &claim.names, backup)?;
        Err(Error::StartFailed(cause))
    }
}
