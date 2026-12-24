//! Lets the program update itself from its GitHub releases.
//!
//! [`Updater`] asks for the newest release, downloads it next to the program
//! and verifies it against the SHA-256 digest that GitHub publishes and the
//! version it carries. The result is put in place by [`Staged::install`] and
//! started by [`Installed::relaunch`]. Requests carry no account, no cookies
//! and nothing about the computer, and go to GitHub's own hosts only.
//!
//! ```no_run
//! use earrust_update::{Cancel, Check, Config, Endpoint, Updater, Version};
//!
//! # fn main() -> earrust_update::Result<()> {
//! let updater = Updater::new(Config {
//!     endpoint: Endpoint::github(),
//!     current: Version::new(0, 1, 0),
//!     prereleases: false,
//!     exe: std::env::current_exe()?,
//! });
//! if let Check::Available(release) = updater.check()? {
//!     println!("{} is available: {}", release.version(), release.notes_url());
//!     let staged = updater.download(&release, &Cancel::default(), &mut |progress| {
//!         println!("{} of {} bytes", progress.received, progress.total);
//!     })?;
//!     staged.install()?.relaunch(&[], &Cancel::default())?;
//!     // The new version works and waits for this one to end.
//! }
//! # Ok(())
//! # }
//! ```
//!
//! A version that was started like this finds [`HANDOVER_FLAG`] and a process
//! id among its arguments. It has a minute to report in, and should do so only
//! when it really works: otherwise it is ended and the old version put back.
//! That also happens if it ends too early, whatever its exit code, unless the
//! user has quit it: then it has to end with [`QUIT_BY_USER`].
//!
//! ```no_run
//! use earrust_update::{Predecessor, clean_up};
//!
//! # fn after_a_healthy_start(argument: Option<u32>) -> std::io::Result<()> {
//! // Found before anything else, used once the program has come up.
//! let predecessor = argument.and_then(Predecessor::find);
//! if let Some(predecessor) = predecessor {
//!     predecessor.report_in();
//!     predecessor.wait();
//! }
//! // At every healthy start, and never earlier: this deletes the old version.
//! clean_up(&std::env::current_exe()?);
//! # Ok(())
//! # }
//! ```
//!
//! A setup puts the program in its place with [`place`] and an uninstall takes
//! it away with [`remove`]. Both hold the lock of the updater, so that none of
//! them runs while another one does.
//!
//! ```no_run
//! use std::fs::File;
//! use std::path::Path;
//!
//! # fn register() -> std::io::Result<()> { Ok(()) }
//! # fn set_up(target: &Path) -> earrust_update::Result<()> {
//! let mut own_file = File::open(std::env::current_exe()?)?;
//! let swapped = earrust_update::place(target, &mut own_file)?.swap()?;
//! if let Err(error) = register() {
//!     swapped.undo()?;
//!     return Err(error.into());
//! }
//! swapped.commit();
//! # Ok(())
//! # }
//! ```

#![cfg(windows)]

mod cancel;
mod digest;
mod endpoint;
mod error;
mod fetch;
mod install;
mod program;
mod rate_limit;
mod release;
mod schedule;
mod transport;
mod updater;
mod url;
mod version;
mod winhttp;

pub use cancel::Cancel;
pub use endpoint::{ASSET_NAME, Endpoint, REPOSITORY};
pub use error::{Error, Result};
pub use install::{
    FolderOutcome, FolderRule, HANDOVER_FLAG, Installed, Placed, Predecessor, QUIT_BY_USER,
    Removed, Staged, Successor, Swapped, can_install, clean_up, is_linked, place, put_back, remove,
};
pub use program::embedded_version;
pub use release::Release;
pub use schedule::Schedule;
pub use semver::Version;
pub use transport::{Headers, Request, Response, Transport};
pub use updater::{Check, Config, Progress, Updater};
pub use url::Url;
