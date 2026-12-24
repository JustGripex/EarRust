//! The windows that install the program and take it away again.
//!
//! [`run`] is all that anybody else needs. Behind it, [`state`] decides what
//! happens, [`face`] what is said, `view` draws it, and `window` connects them
//! with the engine and with Windows. `session` is about the end of that.

mod face;
pub mod preview;
mod session;
pub(super) mod state;
mod view;
pub(super) mod window;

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
    /// Whether anything moves. Like the app itself, this does not look at
    /// "Animation effects" in Windows: EarRust has a switch of its own.
    pub animations: bool,
    pub theme: ThemeOverrides,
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
            animations: settings.animations,
            theme,
        }
    }
}

/// Shows the window and returns once it has closed and nothing is going on any
/// more: one of [`exit_code`](super::exit_code), which `std::process::exit`
/// passes on in full. If the session ends meanwhile, it does not return, and
/// ends the process itself with that code. Runs an event loop of its own, so it
/// is for the main thread of a process that has none. `system` is only used on
/// other threads.
pub fn run(system: Arc<dyn System>, mode: Mode, look: Look) -> i32 {
    window::run(
        system,
        Machine::new(mode, own_version(), Instant::now()),
        look,
        None,
    )
}

fn own_version() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Version::new(0, 0, 0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::ThemeSource;
    use earrust_theme::SystemTheme;

    /// The same rule as for the app, whatever Windows says.
    #[test]
    fn it_moves_unless_that_is_off_in_earrust_or_on_the_command_line() {
        for (animations, reduce_motion, moves) in [
            (true, false, true),
            (false, false, false),
            (true, true, false),
        ] {
            let settings = Settings {
                animations,
                ..Settings::default()
            };
            let theme = ThemeOverrides {
                reduce_motion,
                ..ThemeOverrides::default()
            };
            let look = Look::new(settings, None, theme);
            let system = SystemTheme::read();
            let source = ThemeSource::new((&system).into(), look.animations, look.theme);
            assert_eq!(source.theme().reduce_motion, !moves);
        }
    }

    #[test]
    fn the_command_line_decides_about_the_language_before_the_settings() {
        use crate::settings::testing::language;
        let settings = Settings {
            language: language("tr"),
            ..Settings::default()
        };
        let look = |fixed| Look::new(settings, fixed, ThemeOverrides::default());
        assert_eq!(look(None).language.tag, "tr");
        assert_eq!(look(Translation::for_tag("ko")).language.tag, "ko");
    }
}
