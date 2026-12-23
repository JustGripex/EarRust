//! The settings, as the second page of the flyout.

use gpui::{
    AnyElement, App, FocusHandle, IntoElement, ParentElement, Pixels, RenderOnce, SharedString,
    Styled, Window, div, prelude::FluentBuilder, px,
};

use super::segmented::OnPick;
use super::{IconButton, OnClick, Segmented, Switch, Typography, glyph, icon};
use crate::flyout::Layout;
use crate::settings::{Language, Settings};
use crate::strings::Strings;
use crate::theme::Theme;

#[derive(IntoElement)]
pub struct SettingsPage {
    pub settings: Settings,
    pub starts_with_windows: bool,
    pub back_focus: FocusHandle,
    pub on_back: OnClick,
    pub on_animations: OnClick,
    pub on_language: OnPick,
    pub on_autostart: OnClick,
    pub on_sound_settings: OnClick,
    pub strings: &'static Strings,
}

impl RenderOnce for SettingsPage {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let layout = Layout::new(&theme);
        let (color, metric) = (theme.color, theme.metric);
        let strings = self.strings;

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
                    .display_font()
                    .text_size(metric.text_unit)
                    .text_color(color.text)
                    .child(strings.settings),
            );

        let picked = Language::ALL
            .iter()
            .position(|language| *language == self.settings.language)
            .unwrap_or(0);
        // Languages are listed under their own names.
        let languages = [strings.language_system, "English", "Türkçe"];
        let options = card(&theme)
            .child(row(
                &theme,
                layout.setting_height(),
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
            ))
            .child(divider(&theme))
            .child(row(
                &theme,
                layout.setting_height(),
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
            ))
            .child(divider(&theme))
            .child(row(
                &theme,
                layout.setting_height(),
                glyph::LANGUAGE,
                strings.language,
                None,
                Segmented::new(
                    "language",
                    strings.language,
                    languages,
                    picked,
                    self.on_language,
                )
                .into_any_element(),
            ));

        let links = card(&theme).child(row(
            &theme,
            layout.link_height(),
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
        ));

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
            .child(
                div()
                    .px(px(8.0))
                    .py(px(1.0))
                    .rounded_full()
                    .bg(color.chip)
                    .border_1()
                    .border_color(color.chip_border)
                    .text_color(color.text_secondary)
                    .tabular()
                    .child(concat!("v", env!("CARGO_PKG_VERSION"))),
            )
            .child(div().flex_1().min_w_0().truncate().child(strings.about));

        div()
            .size_full()
            .px(px(Layout::PADDING))
            .flex()
            .flex_col()
            .child(header.ml(px(-8.0)))
            .child(options)
            .child(div().flex_none().h(Layout::CARD_GAP))
            .child(links)
            .child(about)
    }
}

fn card(theme: &Theme) -> gpui::Div {
    div()
        .flex_none()
        .rounded(theme.metric.radius_card)
        .bg(theme.color.card)
        .border(Layout::CARD_BORDER)
        .border_color(theme.color.card_border)
        .flex()
        .flex_col()
}

fn divider(theme: &Theme) -> impl IntoElement + use<> {
    div()
        .flex_none()
        .h(Layout::CARD_BORDER)
        .bg(theme.color.divider)
}

/// Glyph, name with an optional explanation, and the control on the right.
fn row(
    theme: &Theme,
    height: Pixels,
    symbol: &'static str,
    title: &'static str,
    hint: Option<&'static str>,
    control: AnyElement,
) -> impl IntoElement + use<> {
    let (color, metric) = (theme.color, theme.metric);
    div()
        .flex_none()
        .h(height)
        .pl(px(14.0))
        .pr(px(10.0))
        .flex()
        .items_center()
        .gap(px(12.0))
        .child(icon(symbol, metric.text_icon, color.text_secondary))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .truncate()
                        .text_size(metric.text_body)
                        .line_height(metric.text_body * 1.4)
                        .text_color(color.text)
                        .child(SharedString::from(title)),
                )
                .when_some(hint, |element, hint| {
                    element.child(
                        div()
                            .truncate()
                            .text_size(metric.text_small)
                            .line_height(metric.text_small * 1.4)
                            .text_color(color.text_muted)
                            .child(SharedString::from(hint)),
                    )
                }),
        )
        .child(control)
}
