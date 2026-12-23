//! A volume as a number that counts along when it changes.

use gpui::{
    AnimationExt, App, FontWeight, IntoElement, ParentElement, RenderOnce, Styled, Window, div,
};

use super::Typography;
use crate::motion;
use crate::theme::Theme;
use crate::theme::color::mix;

#[derive(IntoElement)]
pub struct Percent {
    pub volume: f32,
    pub muted: bool,
}

impl RenderOnce for Percent {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let (color, metric) = (theme.color, theme.metric);
        div()
            .flex_none()
            // Wide enough for "100%".
            .w(metric.text_body * 3.1)
            .text_right()
            .text_size(metric.text_body)
            .font_weight(FontWeight::NORMAL)
            .tabular()
            .with_spring(
                "percent",
                motion::value(self.volume),
                move |element, volume| {
                    element.child(div().with_spring(
                        "percent-mute",
                        motion::value(self.muted),
                        move |element, mute| {
                            element
                                .text_color(mix(color.text, color.text_muted, mute.0))
                                .child(format!("{}%", (volume.clamp(0.0, 1.0) * 100.0).round()))
                        },
                    ))
                },
            )
    }
}
