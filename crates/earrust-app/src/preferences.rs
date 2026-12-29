//! The live settings: views change them here, everything that depends on them
//! observes the entity.

use std::time::Duration;

use gpui::{App, Context, Entity, Global, Task};

use crate::autostart::Autostart;
use crate::hotkey::Hotkey;
use crate::settings::store::Store;
use crate::settings::{Change, Language, Settings, SettingsFile};
use crate::strings::Translation;

pub struct Preferences {
    store: Store,
    /// Goes on as long as the file cannot be read or written.
    retrying: Option<Task<()>>,
    autostart: Box<dyn Autostart>,
    starts_with_windows: bool,
}

/// Makes the entity reachable from views.
pub struct PreferencesHandle(pub Entity<Preferences>);

impl Global for PreferencesHandle {}

/// The language in use, with its texts and its font.
pub struct ActiveLanguage(pub &'static Translation);

impl Global for ActiveLanguage {}

impl ActiveLanguage {
    pub fn get(cx: &App) -> &'static Translation {
        cx.global::<Self>().0
    }
}

impl Preferences {
    /// Without a file there is nowhere to save; changes last until quitting.
    pub fn load(
        file: Option<SettingsFile>,
        autostart: Box<dyn Autostart>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut preferences = Self {
            store: Store::open(file),
            retrying: None,
            starts_with_windows: autostart.is_enabled(),
            autostart,
        };
        preferences.retry(cx);
        preferences
    }

    /// Defaults, plus what the user has changed since, as long as the file
    /// cannot be read.
    pub fn settings(&self) -> Settings {
        self.store.settings()
    }

    /// Whether to look for updates unasked. Not before it is known that the
    /// user has not turned it off.
    pub fn allow_automatic_checks(&self) -> bool {
        self.store.is_read() && self.settings().check_updates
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
        self.change(Change::Animations(animations), cx);
    }

    pub fn set_spectrum(&mut self, spectrum: bool, cx: &mut Context<Self>) {
        self.change(Change::Spectrum(spectrum), cx);
    }

    pub fn set_volume_sound(&mut self, volume_sound: bool, cx: &mut Context<Self>) {
        self.change(Change::VolumeSound(volume_sound), cx);
    }

    pub fn set_boost(&mut self, boost: bool, cx: &mut Context<Self>) {
        self.change(Change::Boost(boost), cx);
    }

    pub fn set_shortcut(&mut self, shortcut: Option<Hotkey>, cx: &mut Context<Self>) {
        self.change(Change::Shortcut(shortcut), cx);
    }

    pub fn set_language(&mut self, language: Language, cx: &mut Context<Self>) {
        self.change(Change::Language(language), cx);
    }

    pub fn set_check_updates(&mut self, check_updates: bool, cx: &mut Context<Self>) {
        self.change(Change::CheckUpdates(check_updates), cx);
    }

    /// Reads the file again, because another process may have changed it.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.with_store(cx, Store::refresh);
    }

    pub fn set_starts_with_windows(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if let Err(error) = self.autostart.set_enabled(enabled) {
            eprintln!("earrust: could not change the startup setting: {error:#}");
        }
        // Shows what is really in effect, also after a failure.
        self.starts_with_windows = self.autostart.is_enabled();
        cx.notify();
    }

    fn change(&mut self, change: Change, cx: &mut Context<Self>) {
        self.with_store(cx, |store| store.change(change));
    }

    /// For what comes from outside; [`Self::retry`] would start over.
    fn with_store(&mut self, cx: &mut Context<Self>, act: impl FnOnce(&mut Store)) {
        self.act(cx, act);
        self.retry(cx);
    }

    fn act(&mut self, cx: &mut Context<Self>, act: impl FnOnce(&mut Store)) {
        let before = (self.store.settings(), self.store.is_read());
        act(&mut self.store);
        if before != (self.store.settings(), self.store.is_read()) {
            cx.notify();
        }
    }

    /// Something keeps the file from being read or written, usually for a
    /// moment only.
    fn retry(&mut self, cx: &Context<Self>) {
        if self.store.is_settled() {
            self.retrying = None;
            return;
        }
        self.retrying = Some(cx.spawn(async move |this, cx| {
            for attempt in 0.. {
                cx.background_executor().timer(retry_pause(attempt)).await;
                let is_settled = this.update(cx, |this, cx| {
                    this.act(cx, Store::refresh);
                    this.store.is_settled()
                });
                if is_settled.unwrap_or(true) {
                    return;
                }
            }
        }));
    }
}

/// How long to leave the file alone after so many attempts.
fn retry_pause(attempt: usize) -> Duration {
    const SECONDS: [u64; 4] = [2, 10, 60, 5 * 60];
    Duration::from_secs(SECONDS.get(attempt).copied().unwrap_or(30 * 60))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pauses_grow_and_then_stay_the_same() {
        let pauses: Vec<_> = (0..7)
            .map(|attempt| retry_pause(attempt).as_secs())
            .collect();
        assert_eq!(pauses, [2, 10, 60, 300, 1800, 1800, 1800]);
    }
}
