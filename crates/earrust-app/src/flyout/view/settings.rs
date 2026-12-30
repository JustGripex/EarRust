//! Connects the settings page to the preferences and to the updates.

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{App, Context, IntoElement, Pixels, Window, point, px};

use super::super::layout::{Layout, SettingsRow};
use super::super::scroll::{indicator, reveal};
use super::{FlyoutView, scroll_indicator};
use crate::app::HotkeyState;
use crate::components::{
    LinkTarget, SettingsPage, UpdateAction, UpdateCard, UpdateFace, UpdateInfo, UpdatePill,
    pill_text,
};
use crate::platform;
use crate::theme::Theme;
use crate::updates::Updates;

pub(super) fn update_info(updates: &Updates) -> UpdateInfo {
    UpdateInfo {
        status: updates.status(),
        current: updates.current().clone(),
        version: updates.version(),
        size: updates.size(),
        can_install: updates.can_install(),
        backup: updates.backup_names(),
    }
}

/// The main button of the updates means something else after each step. This
/// keeps a click that was meant for the last step away from the next one: the
/// second half of a double click on "Download" would cancel right away, and
/// "Cancel" in the last moment of a download would restart EarRust. It also
/// changes without the user: a version that is ready goes back to "Download"
/// when a newer one appears.
pub(super) struct ActionGuard {
    action: UpdateAction,
    since: Instant,
}

impl ActionGuard {
    const SETTLE: Duration = Duration::from_millis(500);

    pub fn new(action: UpdateAction, now: Instant) -> Self {
        Self { action, since: now }
    }

    pub fn follow(&mut self, action: UpdateAction, now: Instant) {
        if self.action != action {
            *self = Self::new(action, now);
        }
    }

    fn accepts(&self, action: UpdateAction, now: Instant) -> bool {
        self.action == action && now.saturating_duration_since(self.since) >= Self::SETTLE
    }
}

impl FlyoutView {
    pub(super) fn update_info(&self, cx: &App) -> UpdateInfo {
        update_info(self.updates.read(cx))
    }

    /// Something about the updates changed. A download reports often, but the
    /// mixer page shows nothing of it.
    pub(super) fn on_updates(&mut self, cx: &mut Context<Self>) {
        let (info, now) = (self.update_info(cx), Instant::now());
        self.update_guard
            .follow(UpdateFace::new(&info, self.strings).action, now);
        let pill = pill_text(&info, self.strings);
        let is_visible = self.page.value(now) > 0.0;
        if is_visible || self.pill != pill {
            self.pill = pill;
            cx.notify();
        }
    }

    pub(super) fn update_pill(&self, cx: &Context<Self>) -> Option<UpdatePill> {
        let view = cx.weak_entity();
        Some(UpdatePill {
            text: self.pill.clone()?,
            hint: self.strings.show_update,
            on_click: Rc::new(move |window, cx| {
                let _ = view.update(cx, |view, cx| view.show_update(window, cx));
            }),
        })
    }

    /// Turns to the settings with the focus on the next step of the update.
    fn show_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.turn_page(true, window, cx);
        self.update_focus.focus(window, cx);
        self.reveal_setting(SettingsRow::Update, Instant::now(), cx);
    }

    pub(super) fn settings_height(&self, now: Instant, layout: Layout) -> Pixels {
        layout.settings_page_height(self.languages_height(now, layout), self.max_height)
    }

    /// Room for the content of the settings page, between its header and the
    /// end of the flyout.
    fn settings_room(&self, now: Instant, layout: Layout) -> Pixels {
        self.settings_height(now, layout) - layout.page_header_height()
    }

    pub(super) fn reveal_setting(&self, row: SettingsRow, now: Instant, cx: &App) {
        let layout = Layout::new(cx.global::<Theme>());
        let languages = self.languages_height(now, layout);
        let handle = &self.settings_scroll.handle;
        let scrolled = reveal(
            layout.settings_row(row, languages),
            Layout::CARD_GAP,
            self.settings_room(now, layout),
            layout.settings_content_height(languages),
            -handle.offset().y,
        );
        handle.set_offset(point(px(0.0), -scrolled));
    }

    /// Carries out what the main button says at this moment.
    fn take_update_step(&self, clicked: UpdateAction, cx: &mut Context<Self>) {
        if !self.update_guard.accepts(clicked, Instant::now()) {
            return;
        }
        self.updates.update(cx, |updates, cx| match clicked {
            UpdateAction::Check => updates.check(cx),
            UpdateAction::Download => updates.download(cx),
            UpdateAction::Cancel => updates.cancel(cx),
            UpdateAction::Restart => updates.restart(cx),
            UpdateAction::OpenPage => updates.open_page(cx),
            UpdateAction::PutBack => updates.put_back(cx),
        });
    }

    fn update_card(&self, checks_itself: bool, cx: &Context<Self>) -> UpdateCard {
        let face = UpdateFace::new(&self.update_info(cx), self.strings);
        let (view, action) = (cx.weak_entity(), face.action);
        let target = face.link.as_ref().map(|link| link.target);
        let (updates, preferences) = (self.updates.clone(), self.preferences.clone());
        UpdateCard {
            face,
            checks_itself,
            action_focus: self.update_focus.clone(),
            on_action: Rc::new(move |_, cx| {
                let _ = view.update(cx, |view, cx| view.take_update_step(action, cx));
            }),
            on_link: Rc::new(move |_, cx| match target {
                Some(LinkTarget::Backup) => updates.read(cx).show_backup(cx),
                _ => updates.read(cx).open_page(cx),
            }),
            on_checks_itself: Rc::new(move |_, cx| {
                preferences.update(cx, |preferences, cx| {
                    preferences.set_check_updates(!checks_itself, cx);
                });
            }),
            scroll: self.settings_scroll.clone(),
            strings: self.strings,
        }
    }

    pub(super) fn settings_page(&self, now: Instant, cx: &Context<Self>) -> SettingsPage {
        let theme = cx.global::<Theme>();
        let layout = Layout::new(theme);
        let languages = self.languages_height(now, layout);
        let scroll_indicator = indicator(
            self.settings_room(now, layout),
            layout.settings_content_height(languages),
            -self.settings_scroll.handle.offset().y,
        )
        .map(|bar| scroll_indicator(bar, theme).into_any_element());
        let preferences = self.preferences.read(cx);
        let settings = preferences.settings();
        let starts_with_windows = preferences.starts_with_windows();
        let view = cx.weak_entity();
        let record_view = cx.weak_entity();
        let clear_view = cx.weak_entity();
        let (animations, autostart) = (self.preferences.clone(), self.preferences.clone());
        let (spectrum, volume_sound) = (self.preferences.clone(), self.preferences.clone());
        let boost = self.preferences.clone();
        let clear_shortcut = self.preferences.clone();
        let shortcut_status = cx.global::<HotkeyState>().0;
        SettingsPage {
            settings,
            starts_with_windows,
            shortcut_status,
            shortcut_editable: !self.no_activate,
            recording_shortcut: self.recording_shortcut,
            shortcut_refusal: self.shortcut_refusal,
            version: self.updates.read(cx).current().clone(),
            language: self.languages_trigger(cx),
            languages: self.languages_list(now, cx),
            updates: self.update_card(settings.check_updates, cx),
            scroll: self.settings_scroll.clone(),
            scroll_indicator,
            back_focus: self.back_focus.clone(),
            shortcut_focus: self.shortcut_focus.clone(),
            on_back: Rc::new(move |window, cx| {
                let _ = view.update(cx, |view, cx| view.turn_page(false, window, cx));
            }),
            on_animations: Rc::new(move |_, cx| {
                animations.update(cx, |preferences, cx| {
                    preferences.set_animations(!settings.animations, cx);
                });
            }),
            on_spectrum: Rc::new(move |_, cx| {
                spectrum.update(cx, |preferences, cx| {
                    preferences.set_spectrum(!settings.spectrum, cx);
                });
            }),
            on_volume_sound: Rc::new(move |_, cx| {
                volume_sound.update(cx, |preferences, cx| {
                    preferences.set_volume_sound(!settings.volume_sound, cx);
                });
            }),
            on_boost: Rc::new(move |_, cx| {
                boost.update(cx, |preferences, cx| {
                    preferences.set_boost(!settings.boost, cx);
                });
            }),
            on_autostart: Rc::new(move |_, cx| {
                autostart.update(cx, |preferences, cx| {
                    preferences.set_starts_with_windows(!starts_with_windows, cx);
                });
            }),
            on_shortcut_record: Rc::new(move |window, cx| {
                let _ = record_view.update(cx, |view, cx| {
                    let next = !view.recording_shortcut;
                    view.set_recording_shortcut(next, cx);
                    view.shortcut_focus.focus(window, cx);
                });
            }),
            on_shortcut_clear: Rc::new(move |window, cx| {
                clear_shortcut.update(cx, |preferences, cx| preferences.set_shortcut(None, cx));
                let _ = clear_view.update(cx, |view, cx| {
                    view.set_recording_shortcut(false, cx);
                    view.shortcut_focus.focus(window, cx);
                });
            }),
            on_sound_settings: Rc::new(|_, cx| platform::open_sound_settings(cx)),
            on_star: Rc::new(|_, cx| platform::open_project_page(cx)),
            strings: self.strings,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strings::Strings;
    use crate::updates::Status;

    #[test]
    fn a_click_meant_for_the_last_step_is_dropped() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut guard = ActionGuard::new(UpdateAction::Download, start);
        assert!(guard.accepts(UpdateAction::Download, at(1000)));
        guard.follow(UpdateAction::Cancel, at(1000));
        assert!(!guard.accepts(UpdateAction::Cancel, at(1200)), "too soon");
        assert!(guard.accepts(UpdateAction::Cancel, at(1500)));
        guard.follow(UpdateAction::Restart, at(3000));
        // The button had not been drawn again yet.
        assert!(!guard.accepts(UpdateAction::Cancel, at(9000)));
        // Progress does not start the wait over.
        guard.follow(UpdateAction::Restart, at(3400));
        assert!(guard.accepts(UpdateAction::Restart, at(3500)));
    }

    #[test]
    fn a_click_on_restart_never_starts_the_download_of_a_newer_version() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let action = |status, version: &'static str| {
            let info = UpdateInfo {
                status,
                current: "0.1.0".into(),
                version: Some(version.into()),
                size: Some(1),
                can_install: true,
                backup: None,
            };
            UpdateFace::new(&info, Strings::english()).action
        };
        let restart = action(Status::Ready, "0.2.0");
        let mut guard = ActionGuard::new(restart, start);
        assert!(guard.accepts(restart, at(9_999)));

        // A check that nobody asked for finds a newer version.
        let download = action(Status::Available, "0.3.0");
        guard.follow(download, at(10_000));
        // The button still said "Restart now", or has only just changed.
        assert!(!guard.accepts(restart, at(10_001)));
        assert!(!guard.accepts(restart, at(20_000)));
        assert!(!guard.accepts(download, at(10_200)));
        assert!(guard.accepts(download, at(10_500)));
    }
}
