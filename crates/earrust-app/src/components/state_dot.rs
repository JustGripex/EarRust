//! Small status dot; pulses while sound is playing.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, App, ElementId, IntoElement, ParentElement, RenderOnce, Styled,
    Window, div, prelude::FluentBuilder, pulsating_between, px,
};

use crate::theme::Theme;
use crate::theme::color::alpha;

#[derive(IntoElement)]
pub struct StateDot {
    id: ElementId,
    active: bool,
}

impl StateDot {
    pub fn new(id: impl Into<ElementId>, active: bool) -> Self {
        Self {
            id: id.into(),
            active,
        }
    }
}

impl RenderOnce for StateDot {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let color = cx.global::<Theme>().color;
        let core = px(6.0);
        let halo = px(12.0);
        div()
            .relative()
            .flex_none()
            .size(core)
            .when(self.active, |element| {
                element.child(
                    div()
                        .absolute()
                        .left((core - halo) / 2.0)
                        .top((core - halo) / 2.0)
                        .size(halo)
                        .rounded_full()
                        .bg(alpha(color.accent, 0.35))
                        .with_animation(
                            self.id,
                            Animation::new(Duration::from_millis(1800))
                                .repeat_synced()
                                .with_max_fps(30.0)
                                .with_easing(pulsating_between(0.0, 1.0)),
                            |element, phase| element.opacity(phase),
                        ),
                )
            })
            .child(
                div()
                    .absolute()
                    .size(core)
                    .rounded_full()
                    .bg(if self.active {
                        color.accent
                    } else {
                        color.state_idle
                    }),
            )
    }
}
