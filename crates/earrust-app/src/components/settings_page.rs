//! The settings, as the second page of the flyout.

use std::rc::Rc;

use gpui::{
    AnyElement, App, FocusHandle, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role,
    ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, px,
};

use super::footer::version_chip;
use super::{
    IconButton, OnClick, OptionTrigger, Switch, TextButton, Typography, UpdateCard, glyph, icon,
};
use crate::flyout::{Layout, SettingsRow};
use crate::hotkey::Refusal;
use crate::preferences::ActiveLanguage;
use crate::settings::Settings;
use crate::strings::Strings;
use crate::theme::Theme;
use crate::tray::HotkeyStatus;

/// What it takes to scroll the page to one of its rows.
#[derive(Clone)]
pub struct SettingsScroll {
    pub handle: ScrollHandle,
    /// Around the controls of each row, to tell which one has the focus. In
    /// the order of [`SettingsRow::ALL`].
    rows: Rc<[FocusHandle]>,
}

impl SettingsScroll {
    pub fn new(cx: &App) -> Self {
        Self {
            handle: ScrollHandle::new(),
            rows: SettingsRow::ALL.map(|_| cx.focus_handle()).into(),
        }
    }

    /// The row with the focused control.
    pub fn focused(&self, window: &Window, cx: &App) -> Option<SettingsRow> {
        SettingsRow::ALL
            .into_iter()
            .zip(self.rows.iter())
            .find(|(_, focus)| focus.contains_focused(window, cx))
            .map(|(row, _)| row)
    }

    pub(super) fn focus_of(&self, row: SettingsRow) -> Option<&FocusHandle> {
        let index = SettingsRow::ALL.iter().position(|other| *other == row)?;
        self.rows.get(index)
    }
}

#[derive(IntoElement)]
pub struct SettingsPage {
    pub settings: Settings,
    pub starts_with_windows: bool,
    pub shortcut_status: HotkeyStatus,
    /// Whether the buttons for the shortcut do anything.
    pub shortcut_editable: bool,
    pub recording_shortcut: bool,
    pub shortcut_refusal: Option<Refusal>,
    /// The version that runs.
    pub version: SharedString,
    pub language: OptionTrigger,
    /// The list of languages, unfolding under that.
    pub languages: Option<AnyElement>,
    pub updates: UpdateCard,
    pub scroll: SettingsScroll,
    /// Shows how far the page is scrolled, if it does not fit.
    pub scroll_indicator: Option<AnyElement>,
    pub back_focus: FocusHandle,
    pub shortcut_focus: FocusHandle,
    pub on_back: OnClick,
    pub on_animations: OnClick,
    pub on_spectrum: OnClick,
    pub on_volume_sound: OnClick,
    pub on_boost: OnClick,
    pub on_autostart: OnClick,
    pub on_shortcut_record: OnClick,
    pub on_shortcut_clear: OnClick,
    pub on_sound_settings: OnClick,
    pub on_star: OnClick,
    pub strings: &'static Strings,
}

impl RenderOnce for SettingsPage {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let layout = Layout::new(&theme);
        let (color, metric) = (theme.color, theme.metric);
        let (strings, scroll) = (self.strings, self.scroll);

        let header = div()
            .flex_none()
            .h(layout.page_header_height())
            .pl(px(8.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                IconButton::new("back", glyph::BACK, strings.back, self.on_back)
                    .focus(self.back_focus),
            )
            .child(
                div()
                    .display_font(ActiveLanguage::get(cx).font)
                    .text_size(metric.text_unit)
                    .text_color(color.text)
                    .child(strings.settings),
            );

        let row = |symbol, title: &'static str, line: Option<&'static str>, control| Row {
            symbol,
            title: title.into(),
            line: line.map(|line| hint(&theme, line).into_any_element()),
            control,
            spoken: None,
        };
        let shortcut_line = if self.recording_shortcut {
            match self.shortcut_refusal {
                None => strings.shortcut_recording_hint,
                Some(Refusal::NeedsModifier) => strings.shortcut_needs_modifier,
                Some(Refusal::Unusable) => strings.shortcut_unusable,
            }
        } else if self.settings.shortcut.is_some()
            && self.shortcut_status == HotkeyStatus::Unavailable
        {
            strings.shortcut_unavailable
        } else {
            strings.shortcut_hint
        };
        let shortcut_label: SharedString = if self.recording_shortcut {
            strings.shortcut_recording.into()
        } else if let Some(shortcut) = self.settings.shortcut {
            shortcut.label().into()
        } else {
            strings.shortcut_none.into()
        };
        let shortcut_spoken = (self.recording_shortcut
            || (self.settings.shortcut.is_some()
                && self.shortcut_status == HotkeyStatus::Unavailable))
            .then(|| SharedString::from(shortcut_line));
        let shortcut_control = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(
                TextButton::new("shortcut", shortcut_label, self.on_shortcut_record)
                    .focus(self.shortcut_focus)
                    .primary(self.recording_shortcut)
                    .enabled(self.shortcut_editable)
                    .description(format!("{}: {shortcut_line}", strings.shortcut)),
            )
            .when(
                !self.recording_shortcut && self.settings.shortcut.is_some(),
                |element| {
                    element.child(
                        IconButton::new(
                            "shortcut-clear",
                            glyph::CLOSE,
                            strings.clear_shortcut,
                            self.on_shortcut_clear,
                        )
                        .enabled(self.shortcut_editable),
                    )
                },
            )
            .into_any_element();

        let options = card(&theme)
            .child(
                row(
                    glyph::MOTION,
                    strings.animations,
                    Some(strings.animations_hint),
                    Switch::new(
                        "animations",
                        self.settings.animations,
                        strings.animations,
                        self.on_animations,
                    )
                    .into_any_element(),
                )
                .render(SettingsRow::Animations, &scroll, &theme),
            )
            .child(divider(&theme))
            .child(
                row(
                    glyph::SPECTRUM,
                    strings.spectrum,
                    Some(strings.spectrum_hint),
                    Switch::new(
                        "spectrum",
                        self.settings.spectrum,
                        strings.spectrum,
                        self.on_spectrum,
                    )
                    .into_any_element(),
                )
                .render(SettingsRow::Spectrum, &scroll, &theme),
            )
            .child(divider(&theme))
            .child(
                row(
                    glyph::RINGER,
                    strings.volume_sound,
                    Some(strings.volume_sound_hint),
                    Switch::new(
                        "volume-sound",
                        self.settings.volume_sound,
                        strings.volume_sound,
                        self.on_volume_sound,
                    )
                    .into_any_element(),
                )
                .render(SettingsRow::VolumeSound, &scroll, &theme),
            )
            .child(divider(&theme))
            .child(
                row(
                    glyph::BOOST,
                    strings.boost,
                    Some(strings.boost_hint),
                    Switch::new("boost", self.settings.boost, strings.boost, self.on_boost)
                        .into_any_element(),
                )
                .render(SettingsRow::Boost, &scroll, &theme),
            )
            .child(divider(&theme))
            .child(
                row(
                    glyph::STARTUP,
                    strings.autostart,
                    Some(strings.autostart_hint),
                    Switch::new(
                        "autostart",
                        self.starts_with_windows,
                        strings.autostart,
                        self.on_autostart,
                    )
                    .into_any_element(),
                )
                .render(SettingsRow::Autostart, &scroll, &theme),
            )
            .child(divider(&theme))
            .child(
                Row {
                    symbol: glyph::KEYBOARD,
                    title: strings.shortcut.into(),
                    line: Some(hint(&theme, shortcut_line).into_any_element()),
                    control: shortcut_control,
                    spoken: shortcut_spoken,
                }
                .render(SettingsRow::Shortcut, &scroll, &theme),
            )
            .child(divider(&theme))
            .child(self.language)
            .children(self.languages);

        let links = card(&theme)
            .child(
                row(
                    glyph::VOLUME,
                    strings.sound_settings,
                    None,
                    IconButton::new(
                        "sound-settings",
                        glyph::OPEN,
                        strings.open_sound_settings,
                        self.on_sound_settings,
                    )
                    .into_any_element(),
                )
                .render(SettingsRow::SoundSettings, &scroll, &theme),
            )
            .child(divider(&theme))
            .child(
                row(
                    glyph::STAR,
                    strings.star,
                    Some(strings.star_hint),
                    IconButton::new("star", glyph::OPEN, strings.star, self.on_star)
                        .into_any_element(),
                )
                .render(SettingsRow::Star, &scroll, &theme),
            );

        let about = div()
            .flex_none()
            .h(layout.about_height())
            .px(px(14.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .text_size(metric.text_small)
            .text_color(color.text_muted)
            .child(div().text_color(color.text).child("EarRust"))
            .child(version_chip(&theme, &self.version))
            .child(div().flex_1().min_w_0().truncate().child(strings.about));

        let gap = || div().flex_none().h(Layout::CARD_GAP);
        let content = div()
            .id("settings")
            .size_full()
            .px(px(Layout::PADDING))
            .overflow_y_scroll()
            .track_scroll(&scroll.handle)
            .flex()
            .flex_col()
            .child(options)
            .child(gap())
            .child(self.updates)
            .child(gap())
            .child(links)
            .child(about);

        div()
            .size_full()
            .flex()
            .flex_col()
            .child(header.ml(px(4.0)))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(content)
                    .children(self.scroll_indicator),
            )
    }
}

pub(crate) fn card(theme: &Theme) -> gpui::Div {
    div()
        .flex_none()
        .rounded(theme.metric.radius_card)
        .bg(theme.color.card)
        .border(Layout::CARD_BORDER)
        .border_color(theme.color.card_border)
        .flex()
        .flex_col()
}

pub(super) fn divider(theme: &Theme) -> impl IntoElement + use<> {
    div()
        .flex_none()
        .h(Layout::CARD_BORDER)
        .bg(theme.color.divider)
}

/// The name of a setting.
pub(crate) fn title(theme: &Theme, text: SharedString) -> gpui::Div {
    div()
        .truncate()
        .text_size(theme.metric.text_body)
        .line_height(theme.metric.text_body * 1.4)
        .text_color(theme.color.text)
        .child(text)
}

/// The smaller line below the name of a setting.
pub(crate) fn hint(theme: &Theme, text: impl Into<SharedString>) -> gpui::Div {
    div()
        .truncate()
        .text_size(theme.metric.text_small)
        .line_height(theme.metric.text_small * 1.4)
        .text_color(theme.color.text_muted)
        .child(text.into())
}

/// Glyph, name with an optional line below, and the control on the right.
pub(super) struct Row {
    pub symbol: &'static str,
    pub title: SharedString,
    pub line: Option<AnyElement>,
    pub control: AnyElement,
    /// What a screen reader says, for texts that are not the control's name.
    pub spoken: Option<SharedString>,
}

impl Row {
    pub fn render(
        self,
        row: SettingsRow,
        scroll: &SettingsScroll,
        theme: &Theme,
    ) -> impl IntoElement + use<> {
        let (color, metric) = (theme.color, theme.metric);
        let texts = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(title(theme, self.title))
            .children(self.line);
        let texts = match self.spoken {
            Some(spoken) => texts
                .id("status")
                .role(Role::Status)
                .aria_label(spoken)
                .into_any_element(),
            None => texts.into_any_element(),
        };
        div()
            .when_some(scroll.focus_of(row), |element, focus| {
                element.track_focus(focus)
            })
            .flex_none()
            .h(Layout::new(theme).settings_row_height(row))
            .pl(px(14.0))
            .pr(px(10.0))
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(icon(self.symbol, metric.text_icon, color.text_secondary))
            .child(texts)
            .child(self.control)
    }
}
