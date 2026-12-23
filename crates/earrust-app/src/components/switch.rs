//! On/off switch: the knob slides over while the track fills with the accent.

use gpui::{
    AnimationExt, App, ElementId, IntoElement, ParentElement, RenderOnce, Role, SharedString,
    StatefulInteractiveElement, Styled, Toggled, Window, div, px,
};

use super::OnClick;
use super::button::button;
use crate::motion;
use crate::theme::color::{mix, over};

#[derive(IntoElement)]
pub struct Switch {
    id: ElementId,
    on: bool,
    label: SharedString,
    on_toggle: OnClick,
}

impl Switch {
    pub fn new(
        id: impl Into<ElementId>,
        on: bool,
        label: impl Into<SharedString>,
        on_toggle: OnClick,
    ) -> Self {
        Self {
            id: id.into(),
            on,
            label: label.into(),
            on_toggle,
        }
    }
}

impl RenderOnce for Switch {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let on = self.on;
        button(
            self.id,
            self.label,
            None,
            self.on_toggle,
            window,
            cx,
            move |element, feedback, theme| {
                let color = theme.color;
                let track = div().with_spring("knob", motion::value(on), move |track, phase| {
                    let phase = phase.0;
                    let filled = phase.clamp(0.0, 1.0);
                    // Grows under the pointer and stretches while pressed.
                    let size = px(12.0 + 2.0 * feedback.min(1.0));
                    let width = size + px(3.0 * (feedback - 1.0).max(0.0));
                    let inset = (px(18.0) - size) / 2.0;
                    let travel = px(38.0) - width - inset * 2.0;
                    let empty = over(color.card, color.surface_solid);
                    track
                        .relative()
                        .w(px(40.0))
                        .h(px(20.0))
                        .rounded_full()
                        .border_1()
                        .border_color(mix(color.text_muted, color.accent, filled))
                        .bg(mix(empty, color.accent, filled))
                        .child(
                            div()
                                .absolute()
                                .top(inset)
                                .left(inset + travel * phase)
                                .w(width)
                                .h(size)
                                .rounded_full()
                                .bg(mix(color.text_secondary, color.on_accent, filled)),
                        )
                });
                element
                    .role(Role::Switch)
                    .aria_toggled(if on { Toggled::True } else { Toggled::False })
                    .rounded_full()
                    .p(px(3.0))
                    .child(track)
            },
        )
    }
}
