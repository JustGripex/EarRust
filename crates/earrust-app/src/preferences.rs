//! The live settings: views change them here, everything that depends on them
//! observes the entity.

use gpui::{App, Context, Entity, Global};

use crate::autostart::Autostart;
use crate::settings::{Language, Settings, SettingsFile};
use crate::strings::Strings;

pub struct Preferences {
    settings: Settings,
    /// `None` if there is nowhere to save; changes then last until quitting.
    file: Option<SettingsFile>,
    autostart: Box<dyn Autostart>,
    starts_with_windows: bool,
}

/// Makes the entity reachable from views.
pub struct PreferencesHandle(pub Entity<Preferences>);

impl Global for PreferencesHandle {}

/// The text table in use.
pub struct ActiveStrings(pub &'static Strings);

impl Global for ActiveStrings {}

impl ActiveStrings {
    pub fn get(cx: &App) -> &'static Strings {
        cx.global::<Self>().0
    }
}

impl Preferences {
    pub fn load(file: Option<SettingsFile>, autostart: Box<dyn Autostart>) -> Self {
        Self {
            settings: file.as_ref().map(SettingsFile::load).unwrap_or_default(),
            starts_with_windows: autostart.is_enabled(),
            file,
            autostart,
        }
    }

    pub fn settings(&self) -> Settings {
        self.settings
    }

    pub fn starts_with_windows(&self) -> bool {
        self.starts_with_windows
    }

    /// Looks again, since Task Manager can change it too.
    pub fn refresh_autostart(&mut self, cx: &mut Context<Self>) {
        let enabled = self.autostart.is_enabled();
        if self.starts_with_windows != enabled {
            self.starts_with_windows = enabled;
            cx.notify();
        }
    }

    pub fn set_animations(&mut self, animations: bool, cx: &mut Context<Self>) {
        self.change(
            Settings {
                animations,
                ..self.settings
            },
            cx,
        );
    }

    pub fn set_language(&mut self, language: Language, cx: &mut Context<Self>) {
        self.change(
            Settings {
                language,
                ..self.settings
            },
            cx,
        );
    }

    pub fn set_starts_with_windows(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if let Err(error) = self.autostart.set_enabled(enabled) {
            eprintln!("earrust: could not change the startup setting: {error:#}");
        }
        // Shows what is really in effect, also after a failure.
        self.starts_with_windows = self.autostart.is_enabled();
        cx.notify();
    }

    fn change(&mut self, settings: Settings, cx: &mut Context<Self>) {
        if self.settings == settings {
            return;
        }
        self.settings = settings;
        if let Some(file) = &self.file
            && let Err(error) = file.save(settings)
        {
            eprintln!("earrust: could not save the settings: {error}");
        }
        cx.notify();
    }
}
