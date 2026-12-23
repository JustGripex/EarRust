//! Points out a new version at the bottom of the mixer.

use gpui::{
    AnimationExt, App, IntoElement, ParentElement, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use super::button::{accent_filled, button};
use super::{OnClick, Tooltip, Typography};
use crate::motion;

#[derive(IntoElement)]
pub struct UpdatePill {
    pub text: SharedString,
    /// What a click does.
    pub hint: &'static str,
    pub on_click: OnClick,
}

impl RenderOnce for UpdatePill {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            text,
            hint,
            on_click,
        } = self;
        let label = SharedString::from(format!("{text}, {hint}"));
        let pill = button(
            "update-pill".into(),
            label,
            None,
            on_click,
            window,
            cx,
            move |element, phase, theme| {
                // As high as the version next to it.
                accent_filled(element, phase, theme)
                    .px(px(8.0))
                    .py(px(1.0))
                    .rounded_full()
                    .text_size(theme.metric.text_small)
                    .whitespace_nowrap()
                    .tabular()
                    .tooltip(Tooltip::text(hint))
                    .child(text)
            },
        );
        div().flex_none().child(pill).with_spring(
            "update-pill-fade",
            motion::value(1.0).from(0.0),
            |element, presence: f32| element.opacity(presence.clamp(0.0, 1.0)),
        )
    }
}
