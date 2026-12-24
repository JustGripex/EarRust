//! Installs the program for the current user and takes it away again. Without
//! any window: whoever has one calls this from a background thread.
//!
//! [`inspect`] says what an installation would do, [`install`] does it and
//! [`uninstall`] reverses it. All that they see and change of the computer goes
//! through a [`System`], so that a [`Fake`] can stand in for it, in tests and
//! while a window is being designed.
//!
//! An installation is all or nothing: until its very last step everything can
//! be put back, and is if something fails. An uninstallation only ever goes
//! forward and says at the end what it could not remove.
//!
//! What the installed program consists of, and what must not change about it,
//! is in [`layout`].

mod command;
mod fake;
mod install;
mod layout;
mod outcome;
mod progress;
mod startup;
mod system;
pub mod ui;
mod uninstall;
mod windows;

use std::io;
use std::path::Path;

pub use self::windows::Windows;
pub use command::{Computer, Setup};
pub use earrust_update::Cancel;
pub use fake::Fake;
pub use install::{
    InstallOptions, Installed, Plan, Situation, StartsWithWindows, inspect, install,
};
pub use layout::{QUIET, SANDBOX, UNINSTALL};
pub use outcome::{Failure, Left, Reason, Recovery, UninstallOutcome, exit_code};
pub use progress::{Progress, Step};
pub use startup::{SavedStartup, StartupEntry};
pub use system::System;
pub use uninstall::{Installation, UninstallOptions, find_installation, uninstall};

/// Whether installing and uninstalling is possible at all for whoever is signed
/// in. Otherwise [`Reason::OtherUser`], which both would answer as well; asking
/// first saves the user from a choice that leads nowhere.
pub fn check_user(system: &dyn System) -> Result<(), Reason> {
    if system.is_users_desktop()? {
        Ok(())
    } else {
        Err(Reason::OtherUser)
    }
}

/// "Open EarRust": starts the program at `exe`, without arguments. For an exe
/// from [`Situation::exe`] or [`Installed::exe`].
pub fn open(system: &dyn System, exe: &Path) -> Result<(), Reason> {
    system.start(exe).map_err(|error| {
        let code = error.raw_os_error();
        let message = error.to_string();
        match error.into() {
            // Nobody wants to write anything. A security program or a policy
            // does not let it start.
            Reason::NotWritable => Reason::Other { code, message },
            reason => reason,
        }
    })
}

/// Brings what Windows shows about the installed program up to date after it
/// has updated itself. For every healthy start; `exe` is the running program.
///
/// Does nothing for a copy that is not the installed one, and never registers
/// one. Reads a few values and the size of a file: not for the UI thread.
pub fn refresh(system: &dyn System, exe: &Path) -> io::Result<()> {
    let Some(registration) = system.registration()? else {
        return Ok(());
    };
    let is_installed = layout::installed_exe(&registration)
        .is_some_and(|installed| system.is_same_place(&installed, exe));
    if !is_installed {
        return Ok(());
    }
    let version = system.own_version().to_string();
    let size_kb = layout::kilobytes(system.program_size(exe)?);
    if registration.version != version || registration.size_kb != size_kb {
        system.refresh_registration(&version, size_kb)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
