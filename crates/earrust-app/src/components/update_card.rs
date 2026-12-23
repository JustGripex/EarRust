//! Updates on the settings page: what is going on, the next step, and whether
//! EarRust looks for new versions by itself.

use gpui::{
    AnimationExt, AnyElement, App, FocusHandle, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, px, relative,
};

use super::settings_page::{Row, SettingsScroll, card, divider, hint};
use super::update_face::{LinkTarget, UpdateFace};
use super::{IconButton, OnClick, Switch, TextButton, Typography, glyph};
use crate::flyout::SettingsRow;
use crate::motion;
use crate::strings::Strings;
use crate::theme::Theme;

#[derive(IntoElement)]
pub struct UpdateCard {
    pub face: UpdateFace,
    pub checks_itself: bool,
    /// Of the main button, whatever it does at the moment.
    pub action_focus: FocusHandle,
    pub on_action: OnClick,
    pub on_link: OnClick,
    pub on_checks_itself: OnClick,
    pub scroll: SettingsScroll,
    pub strings: &'static Strings,
}

impl RenderOnce for UpdateCard {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let strings = self.strings;
        let face = self.face;

        let line = match face.percent {
            Some(percent) => progress(&theme, percent, face.line.clone(), face.title.clone()),
            None => hint(&theme, face.line.clone()).into_any_element(),
        };
        // Changes too often to be read out along with the title.
        let spoken = match face.percent {
            Some(_) => face.title.clone(),
            None => SharedString::from(format!("{}, {}", face.title, face.line)),
        };
        let link = face.link.map(|link| {
            let symbol = match link.target {
                LinkTarget::WhatsNew => glyph::INFO,
                LinkTarget::ReleasePage => glyph::OPEN,
                LinkTarget::Backup => glyph::FOLDER,
            };
            IconButton::new("update-link", symbol, link.label, self.on_link)
        });
        let controls = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(4.0))
            .children(link)
            .child(
                TextButton::new("update-action", face.label, self.on_action)
                    .focus(self.action_focus)
                    .primary(face.primary)
                    .enabled(face.enabled),
            );

        card(&theme)
            .child(
                Row {
                    symbol: glyph::UPDATE,
                    title: face.title,
                    line: Some(line),
                    control: controls.into_any_element(),
                    spoken: Some(spoken),
                }
                .render(SettingsRow::Update, &self.scroll, &theme),
            )
            .child(divider(&theme))
            .child(
                Row {
                    symbol: glyph::CLOCK,
                    title: strings.check_updates.into(),
                    line: Some(hint(&theme, strings.check_updates_hint).into_any_element()),
                    control: Switch::new(
                        "check-updates",
                        self.checks_itself,
                        strings.check_updates,
                        self.on_checks_itself,
                    )
                    .into_any_element(),
                    spoken: None,
                }
                .render(SettingsRow::CheckUpdates, &self.scroll, &theme),
            )
    }
}

/// The part that is done, as a number and as a bar, as high as a line of text.
fn progress(theme: &Theme, percent: u8, text: SharedString, label: SharedString) -> AnyElement {
    let color = theme.color;
    let small = theme.metric.text_small;
    let bar = div()
        .id("update-progress")
        .role(Role::ProgressIndicator)
        .aria_label(label)
        .aria_numeric_value(f64::from(percent))
        .aria_min_numeric_value(0.0)
        .aria_max_numeric_value(100.0)
        .flex_1()
        .rounded_full()
        .map(|bar| {
            if theme.high_contrast {
                // The system's gray is too close to the accent of some themes.
                bar.h(px(6.0)).border_1().border_color(color.text)
            } else {
                bar.h(px(4.0)).bg(color.slider_track)
            }
        })
        .child(div().h_full().rounded_full().bg(color.accent).with_spring(
            "done",
            motion::value(f32::from(percent) / 100.0),
            |bar, done| bar.w(relative(done.clamp(0.0, 1.0))),
        ));
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .child(
            hint(theme, text)
                .flex_none()
                // Wide enough for all of it, so that the bar stays in place.
                .w(small * 2.4)
                .tabular(),
        )
        .child(bar)
        .into_any_element()
}
