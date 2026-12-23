//! What the output sounds like right now: a row of rounded bars around a
//! middle line, deep tones on the left. In silence they shrink to dots.

use gpui::{
    AnimationExt, App, Bounds, IntoElement, ParentElement, Pixels, RenderOnce, Styled, Window,
    canvas, div, fill, point, px, size,
};

use crate::engine::{BAR_COUNT, Bars};
use crate::motion;
use crate::theme::Theme;
use crate::theme::color::mix;

/// Part of the space per bar that the bar itself takes up.
const BAR_SHARE: f32 = 0.56;
/// Bars do not get wider than this, however much space there is.
const MAX_BAR_WIDTH: f32 = 6.0;
/// How strong the color of a barely moving bar is. Loud ones have all of it.
const QUIET_STRENGTH: f32 = 0.55;

#[derive(IntoElement)]
pub struct SpectrumBars {
    bars: Bars,
    muted: bool,
}

impl SpectrumBars {
    /// Apps still produce sound on a muted device; it is drawn without color.
    pub fn new(bars: Bars, muted: bool) -> Self {
        Self { bars, muted }
    }
}

impl RenderOnce for SpectrumBars {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let color = theme.color;
        let bars = self.bars;
        div().size_full().with_spring(
            "spectrum-mute",
            motion::value(self.muted),
            move |element, mute| {
                let mute = mute.0.clamp(0.0, 1.0);
                element.child(
                    canvas(
                        |_, _, _| (),
                        move |area, (), window, _| {
                            for (bounds, height) in layout(area, &bars) {
                                // Contrast themes allow no colors in between.
                                let strength = if height == 0.0 {
                                    0.0
                                } else if theme.high_contrast {
                                    1.0
                                } else {
                                    QUIET_STRENGTH + (1.0 - QUIET_STRENGTH) * height
                                };
                                let live = mix(color.state_idle, color.accent, strength);
                                let paint = mix(live, color.slider_fill_muted, mute);
                                window.paint_quad(
                                    fill(bounds, paint).corner_radii(bounds.size.width / 2.0),
                                );
                            }
                        },
                    )
                    .size_full(),
                )
            },
        )
    }
}

/// Where the bars go, with their heights from 0 to 1.
fn layout(area: Bounds<Pixels>, bars: &Bars) -> impl Iterator<Item = (Bounds<Pixels>, f32)> {
    let pitch = area.size.width / BAR_COUNT as f32;
    let width = (pitch * BAR_SHARE).min(px(MAX_BAR_WIDTH)).max(px(1.0));
    let middle = area.center().y;
    bars.heights()
        .iter()
        .copied()
        .enumerate()
        .map(move |(index, height)| {
            // At rest a bar is as high as it is wide.
            let length = width + (area.size.height - width).max(px(0.0)) * height;
            let left = area.left() + pitch * index as f32 + (pitch - width) / 2.0;
            let origin = point(left, middle - length / 2.0);
            (Bounds::new(origin, size(width, length)), height)
        })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn bars_stay_inside_and_rest_as_dots() {
        let area = Bounds::new(point(px(10.0), px(20.0)), size(px(208.0), px(40.0)));
        let resting: Vec<_> = layout(area, &Bars::default()).collect();
        assert_eq!(resting.len(), BAR_COUNT);
        for (bounds, _) in &resting {
            assert_eq!(bounds.size.width, bounds.size.height);
        }
        let mut loud = Bars::default();
        loud.step(&[1.0; BAR_COUNT], Duration::from_secs(1));
        for (bounds, _) in layout(area, &loud) {
            assert!(bounds.left() >= area.left() && bounds.right() <= area.right());
            assert!((f32::from(bounds.size.height) - 40.0).abs() < 0.01);
            assert!((f32::from(bounds.center().y) - 40.0).abs() < 0.01);
        }
    }
}
