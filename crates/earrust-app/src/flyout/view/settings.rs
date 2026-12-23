//! Connects the settings page to the preferences.

use std::rc::Rc;

use gpui::Context;

use super::FlyoutView;
use crate::components::SettingsPage;
use crate::platform;
use crate::settings::Language;

impl FlyoutView {
    pub(super) fn settings_page(&self, cx: &Context<Self>) -> SettingsPage {
        let preferences = self.preferences.read(cx);
        let settings = preferences.settings();
        let starts_with_windows = preferences.starts_with_windows();
        let view = cx.weak_entity();
        let (animations, language, autostart) = (
            self.preferences.clone(),
            self.preferences.clone(),
            self.preferences.clone(),
        );
        SettingsPage {
            settings,
            starts_with_windows,
            back_focus: self.back_focus.clone(),
            on_back: Rc::new(move |window, cx| {
                let _ = view.update(cx, |view, cx| view.turn_page(false, window, cx));
            }),
            on_animations: Rc::new(move |_, cx| {
                animations.update(cx, |preferences, cx| {
                    preferences.set_animations(!settings.animations, cx);
                });
            }),
            on_language: Rc::new(move |index, _, cx| {
                if let Some(picked) = Language::ALL.get(index) {
                    language.update(cx, |preferences, cx| preferences.set_language(*picked, cx));
                }
            }),
            on_autostart: Rc::new(move |_, cx| {
                autostart.update(cx, |preferences, cx| {
                    preferences.set_starts_with_windows(!starts_with_windows, cx);
                });
            }),
            on_sound_settings: Rc::new(|_, cx| platform::open_sound_settings(cx)),
            strings: self.strings,
        }
    }
}
