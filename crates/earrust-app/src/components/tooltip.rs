//! Tooltip for icon-only buttons.

use gpui::{
    AnyView, App, AppContext, Context, IntoElement, ParentElement, Render, SharedString, Styled,
    Window, div, px,
};

use super::Typography;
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
}

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>();
        div()
            .text_font()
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
