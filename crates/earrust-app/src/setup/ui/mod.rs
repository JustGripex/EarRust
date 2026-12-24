//! The windows that install the program and take it away again.
//!
//! [`run`] is all that anybody else needs. Behind it, [`state`] decides what
//! happens, [`face`] what is said, `view` draws it, and `window` connects them
//! with the engine and with Windows.

mod face;
pub mod preview;
mod state;
mod view;
mod window;

use std::sync::Arc;
use std::time::Instant;

use earrust_update::Version;

use self::state::Machine;
use super::System;
use crate::platform::locale;
use crate::settings::Settings;
use crate::strings::Translation;
use crate::theme::ThemeOverrides;

pub use self::state::Mode;

/// What the windows look like, as far as Windows does not decide that.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub language: &'static Translation,
    pub animations: Animations,
    pub theme: ThemeOverrides,
}

/// Whether anything moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Animations {
    Off,
    /// Unless they are off in Windows. The app itself does not look at that,
    /// because it has a setting of its own. Nobody has seen that one yet when
    /// they install the program.
    LikeWindows,
    /// Whatever Windows says, for development.
    On,
}

impl Animations {
    fn are_on(self, in_windows: bool) -> bool {
        match self {
            Self::Off => false,
            Self::LikeWindows => in_windows,
            Self::On => true,
        }
    }
}

impl Look {
    /// `settings` are those of the user, or the defaults for a first
    /// installation; a `language` from the command line wins over them.
    pub fn new(
        settings: Settings,
        language: Option<&'static Translation>,
        theme: ThemeOverrides,
    ) -> Self {
        Self {
            language: language.unwrap_or_else(|| settings.language.resolve(locale::ui_language())),
            animations: if settings.animations {
                Animations::LikeWindows
            } else {
                Animations::Off
            },
            theme,
        }
    }
}

/// Shows the window and returns once it has closed and nothing is going on any
/// more: one of [`exit_code`](super::exit_code), which `std::process::exit`
/// passes on in full. Runs an event loop of its own, so it is for the main
/// thread of a process that has none. `system` is only used on other threads.
pub fn run(system: Arc<dyn System>, mode: Mode, look: Look) -> i32 {
    window::run(
        system,
        Machine::new(mode, own_version(), Instant::now()),
        look,
    )
}

fn own_version() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Version::new(0, 0, 0))
}
