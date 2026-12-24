//! Tooltip for icon-only buttons.

use gpui::{
    AnyView, App, AppContext, Context, Entity, IntoElement, ParentElement, Render, SharedString,
    Styled, Window, div, px,
};

use super::Typography;
use crate::preferences::ActiveLanguage;
use crate::theme::Theme;
use crate::theme::color::over;

pub struct Tooltip(SharedString);

impl Tooltip {
    /// Builder for `StatefulInteractiveElement::tooltip`.
    pub fn text(
        text: impl Into<SharedString>,
    ) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        let text = text.into();
        move |_, cx| cx.new(|_| Self(text.clone())).into()
    }

    /// The same for a text that may change before the tooltip appears: a click
    /// comes sooner than that, and the tooltip was requested before the click.
    pub fn live(text: Entity<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        move |window, cx| Self::text(text.read(cx).clone())(window, cx)
    }
}

impl Render for Tooltip {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>();
        div()
            // Longer texts wrap instead of being cut off by the window.
            .max_w(window.viewport_size().width - px(16.0))
            .text_font(ActiveLanguage::get(cx).font)
            .text_size(theme.metric.text_small)
            .text_color(theme.color.text)
            .bg(over(theme.color.card, theme.color.surface_solid))
            .border_1()
            .border_color(theme.color.control_border)
            .rounded(theme.metric.radius_control)
            .px(px(8.0))
            .py(px(4.0))
            .child(self.0.clone())
    }
}
