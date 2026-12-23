//! What the output sounds like right now: a row of rounded bars around a
//! middle line, deep tones on the left. In silence they shrink to dots.

use gpui::{
    AnimationExt, App, Bounds, IntoElement, ParentElement, Pixels, RenderOnce, StyleRefinement,
    Styled, Window, canvas, div, fill, point, px, size,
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
/// Bars at either end over which the row fades in, so that it neither starts
/// nor stops abruptly.
const EDGE_BARS: usize = 6;
/// Part of its travel that a bar at the very end would keep.
const EDGE_TRAVEL: f32 = 0.3;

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

    /// Fills the space it is given.
    pub fn place() -> StyleRefinement {
        StyleRefinement::default().size_full()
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
                            for bar in layout(area, &bars) {
                                let Bar { bounds, height, .. } = bar;
                                // Contrast themes allow no colors in between,
                                // so there the ends only get shorter.
                                let (strength, opacity) = if theme.high_contrast {
                                    (if height == 0.0 { 0.0 } else { 1.0 }, 1.0)
                                } else if height == 0.0 {
                                    (0.0, bar.presence)
                                } else {
                                    let strength = QUIET_STRENGTH + (1.0 - QUIET_STRENGTH) * height;
                                    (strength, bar.presence)
                                };
                                let live = mix(color.state_idle, color.accent, strength);
                                let mut paint = mix(live, color.slider_fill_muted, mute);
                                paint.a *= opacity;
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

struct Bar {
    bounds: Bounds<Pixels>,
    /// From 0 to 1, as measured.
    height: f32,
    /// From 0 to 1; less towards the ends of the row.
    presence: f32,
}

/// How much of a bar is left this close to an end of the row.
fn presence(index: usize) -> f32 {
    let from_end = index.min(BAR_COUNT - 1 - index);
    let t = ((from_end + 1) as f32 / (EDGE_BARS + 1) as f32).min(1.0);
    // Eased at both ends: no kink where the fade begins or where it runs out.
    t * t * (3.0 - 2.0 * t)
}

/// Where the bars go.
fn layout(area: Bounds<Pixels>, bars: &Bars) -> impl Iterator<Item = Bar> {
    let pitch = area.size.width / BAR_COUNT as f32;
    let width = (pitch * BAR_SHARE).min(px(MAX_BAR_WIDTH)).max(px(1.0));
    let middle = area.center().y;
    bars.heights()
        .iter()
        .copied()
        .enumerate()
        .map(move |(index, height)| {
            let presence = presence(index);
            let travel = EDGE_TRAVEL + (1.0 - EDGE_TRAVEL) * presence;
            // At rest a bar is as high as it is wide.
            let length = width + (area.size.height - width).max(px(0.0)) * height * travel;
            let left = area.left() + pitch * index as f32 + (pitch - width) / 2.0;
            let origin = point(left, middle - length / 2.0);
            Bar {
                bounds: Bounds::new(origin, size(width, length)),
                height,
                presence,
            }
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
        for bar in &resting {
            assert_eq!(bar.bounds.size.width, bar.bounds.size.height);
        }
        let mut loud = Bars::default();
        loud.step(&[1.0; BAR_COUNT], Duration::from_secs(1));
        let loud: Vec<_> = layout(area, &loud).collect();
        for bar in &loud {
            let bounds = bar.bounds;
            assert!(bounds.left() >= area.left() && bounds.right() <= area.right());
            assert!(f32::from(bounds.size.height) <= 40.01);
            assert!((f32::from(bounds.center().y) - 40.0).abs() < 0.01);
        }
        let middle = &loud[BAR_COUNT / 2];
        assert!((f32::from(middle.bounds.size.height) - 40.0).abs() < 0.01);
        assert_eq!(middle.presence, 1.0);
    }

    #[test]
    fn the_row_fades_out_towards_both_ends_alike() {
        let area = Bounds::new(point(px(0.0), px(0.0)), size(px(208.0), px(40.0)));
        let mut loud = Bars::default();
        loud.step(&[1.0; BAR_COUNT], Duration::from_secs(1));
        let bars: Vec<_> = layout(area, &loud).collect();
        for index in 0..EDGE_BARS {
            let (near, next) = (&bars[index], &bars[index + 1]);
            assert!(near.presence > 0.0 && near.presence < next.presence);
            assert!(near.bounds.size.height < next.bounds.size.height);
            let mirrored = &bars[BAR_COUNT - 1 - index];
            assert_eq!(near.presence, mirrored.presence);
            assert_eq!(near.bounds.size.height, mirrored.bounds.size.height);
        }
        assert!(
            bars[EDGE_BARS..BAR_COUNT - EDGE_BARS]
                .iter()
                .all(|bar| bar.presence == 1.0)
        );
    }
}
