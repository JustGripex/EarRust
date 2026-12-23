//! Lets the program update itself from its GitHub releases.
//!
//! [`Updater`] asks for the newest release, downloads it next to the program
//! and verifies it against the SHA-256 digest that GitHub publishes. The
//! result is put in place by [`Staged::install`] and started by
//! [`Installed::relaunch`]. Requests carry no account, no cookies and nothing
//! about the computer, and go to GitHub's own hosts only.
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
//!     staged.install()?.relaunch(&[])?;
//!     // The new version waits for this one to end.
//! }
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
pub use install::{HANDOVER_FLAG, Installed, Staged, await_predecessor, can_install, clean_up};
pub use release::Release;
pub use schedule::Schedule;
pub use semver::Version;
pub use transport::{Headers, Request, Response, Transport};
pub use updater::{Check, Config, Progress, Updater};
pub use url::Url;
