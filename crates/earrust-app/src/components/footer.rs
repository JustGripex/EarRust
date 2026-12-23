//! Status bar at the bottom of the flyout.

use gpui::{
    App, FocusHandle, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div, px,
};

use super::{IconButton, OnClick, Typography, UpdatePill, glyph};
use crate::flyout::Layout;
use crate::strings::Strings;
use crate::theme::Theme;

#[derive(IntoElement)]
pub struct Footer {
    /// The version that runs.
    pub version: SharedString,
    /// Points to a new version, if there is one.
    pub update: Option<UpdatePill>,
    pub settings_focus: FocusHandle,
    pub on_settings: OnClick,
    pub strings: &'static Strings,
}

impl RenderOnce for Footer {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.global::<Theme>();
        let color = theme.color;
        let chip = version_chip(theme, &self.version);
        div()
            .flex_none()
            .h(Layout::new(theme).footer_height())
            .w_full()
            .flex()
            .items_center()
            .gap(px(8.0))
            .pl(px(12.0))
            .pr(px(8.0))
            .border_t_1()
            .border_color(color.divider)
            .text_size(theme.metric.text_small)
            .text_color(color.text_muted)
            .child(chip)
            // Gives way when large text needs the room.
            .child(div().flex_1().min_w_0().truncate().child("EarRust"))
            .children(self.update)
            .child(
                IconButton::new(
                    "settings",
                    glyph::SETTINGS,
                    self.strings.settings,
                    self.on_settings,
                )
                .focus(self.settings_focus),
            )
    }
}

/// The version, wherever EarRust says which one it is.
pub(super) fn version_chip(theme: &Theme, version: &str) -> impl IntoElement + use<> {
    let color = theme.color;
    div()
        .flex_none()
        .px(px(8.0))
        .py(px(1.0))
        .rounded_full()
        .bg(color.chip)
        .border_1()
        .border_color(color.chip_border)
        .text_color(color.text_secondary)
        .tabular()
        .child(SharedString::from(format!("v{version}")))
}
