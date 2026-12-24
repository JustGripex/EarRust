//! Small status dot; pulses while sound is playing. The pulsing one is drawn by
//! [`super::Live`].

use std::rc::Rc;

use gpui::{App, IntoElement, RenderOnce, Styled, Window, canvas, fill, px};

use super::live::LiveSpot;
use crate::theme::Theme;

#[derive(IntoElement)]
pub struct StateDot {
    active: bool,
    /// Where to note down the place of the pulsing dot.
    live: Rc<LiveSpot>,
}

impl StateDot {
    pub fn new(active: bool, live: Rc<LiveSpot>) -> Self {
        Self { active, live }
    }
}

impl RenderOnce for StateDot {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let idle = cx.global::<Theme>().color.state_idle;
        let Self { active, live } = self;
        let diameter = px(6.0);
        canvas(
            |_, _, _| (),
            move |area, (), window, _| {
                live.note_dot(active.then(|| area.center()), window);
                if !active {
                    window.paint_quad(fill(area, idle).corner_radii(diameter / 2.0));
                }
            },
        )
        .flex_none()
        .size(diameter)
    }
}
