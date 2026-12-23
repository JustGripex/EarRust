//! Centered message for empty and error states.

use gpui::{
    App, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div,
    prelude::FluentBuilder, px,
};

use super::icon;
use crate::theme::Theme;

#[derive(IntoElement)]
pub struct Notice {
    glyph: &'static str,
    title: SharedString,
    hint: Option<SharedString>,
}

impl Notice {
    pub fn new(glyph: &'static str, title: impl Into<SharedString>) -> Self {
        Self {
            glyph,
            title: title.into(),
            hint: None,
        }
    }

    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }
}

impl RenderOnce for Notice {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.global::<Theme>();
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .px(px(24.0))
            .gap(px(2.0))
            .child(
                div()
                    .mb(px(8.0))
                    .child(icon(self.glyph, px(22.0), theme.color.text_muted)),
            )
            .child(
                div()
                    .text_size(theme.metric.text_body)
                    .line_height(theme.metric.text_body * 1.4)
                    .text_color(theme.color.text)
                    .text_center()
                    .child(self.title),
            )
            .when_some(self.hint, |element, hint| {
                element.child(
                    div()
                        .text_size(theme.metric.text_small)
                        .line_height(theme.metric.text_small * 1.4)
                        .text_color(theme.color.text_muted)
                        .text_center()
                        .child(hint),
                )
            })
    }
}
