//! What moves with the sound inside the rows: the lit part of the sliders and
//! the pulsing dots. It is drawn on top of the page, so that a row with all its
//! text and buttons need not be drawn again for it. The rows only note down
//! where these things belong, whenever they are drawn themselves.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use gpui::{
    Bounds, ContentMask, Pixels, Point, Rgba, Window, fill, point, pulsating_between, px, size,
};

use crate::engine::Level;
use crate::theme::Theme;
use crate::theme::color::alpha;

/// How long a dot takes to grow bright and fade again.
const PULSE: Duration = Duration::from_millis(1800);
/// Height of the light of one channel; both together fill the track.
const CHANNEL: Pixels = px(2.0);

/// Where the moving parts of one row are. Belongs to the row, and so goes away
/// together with it.
#[derive(Default)]
pub struct LiveSpot {
    slider: Cell<Option<Clipped<Lit>>>,
    dot: Cell<Option<Clipped<Point<Pixels>>>>,
}

/// Something that is visible only as far as the row it belongs to.
#[derive(Clone, Copy)]
struct Clipped<T> {
    mask: ContentMask<Pixels>,
    content: T,
}

/// The part of a slider that lights up, and the thumb, which covers its end.
#[derive(Clone, Copy)]
pub(super) struct Lit {
    /// The upper left corner of the track.
    pub(super) origin: Point<Pixels>,
    pub(super) thumb: Thumb,
    /// From 0 to 1 when muted, which puts the light out.
    pub(super) mute: f32,
}

#[derive(Clone, Copy)]
pub(super) struct Thumb {
    pub(super) center: Point<Pixels>,
    pub(super) diameter: Pixels,
    pub(super) border: Rgba,
    /// The inner dot.
    pub(super) dot: Pixels,
    pub(super) color: Rgba,
}

/// A bar or a circle: the ends are as round as they can be.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Shape {
    bounds: Bounds<Pixels>,
    color: Rgba,
}

impl LiveSpot {
    /// Leaves the light and the thumb of a slider to [`Live`].
    pub(super) fn note_slider(&self, lit: Lit, window: &Window) {
        self.slider.set(Some(Clipped::new(lit, window)));
    }

    /// The center of the dot, or `None` as long as it does not pulse.
    pub(super) fn note_dot(&self, center: Option<Point<Pixels>>, window: &Window) {
        self.dot
            .set(center.map(|center| Clipped::new(center, window)));
    }
}

impl<T> Clipped<T> {
    fn new(content: T, window: &Window) -> Self {
        let mask = window.content_mask();
        Self { mask, content }
    }
}

impl Lit {
    /// The light of the left and the right channel. Full scale is the thumb.
    fn channels(&self, level: Level, color: Rgba) -> [Shape; 2] {
        let reach = self.thumb.center.x - self.origin.x;
        [(level.left, px(0.0)), (level.right, CHANNEL)].map(|(level, offset)| {
            let origin = point(self.origin.x, self.origin.y + offset);
            let extent = size((reach * level).max(px(0.0)), CHANNEL);
            Shape {
                bounds: Bounds::new(origin, extent),
                color,
            }
        })
    }
}

impl Thumb {
    fn shapes(&self, opacity: f32) -> [Shape; 2] {
        [
            Shape::circle(self.center, self.diameter, faded(self.border, opacity)),
            Shape::circle(self.center, self.dot, faded(self.color, opacity)),
        ]
    }

    pub(super) fn paint(&self, window: &mut Window) {
        for shape in self.shapes(1.0) {
            shape.paint(window);
        }
    }
}

impl Shape {
    fn circle(center: Point<Pixels>, diameter: Pixels, color: Rgba) -> Self {
        let origin = point(center.x - diameter / 2.0, center.y - diameter / 2.0);
        Self {
            bounds: Bounds::new(origin, size(diameter, diameter)),
            color,
        }
    }

    fn paint(&self, window: &mut Window) {
        let radius = self.bounds.size.height / 2.0;
        window.paint_quad(fill(self.bounds, self.color).corner_radii(radius));
    }
}

/// One row and what goes on in it.
pub struct Live {
    pub spot: Rc<LiveSpot>,
    pub level: Level,
    /// Whether its dot pulses.
    pub pulses: bool,
    /// Of the row on the page.
    pub opacity: f32,
}

impl Live {
    pub fn paint(&self, now: Instant, theme: &Theme, window: &mut Window) {
        for Clipped { mask, content } in self.shapes(now, theme) {
            window.with_content_mask(Some(mask), |window| content.paint(window));
        }
    }

    /// What there is to draw, from the bottom up.
    fn shapes(&self, now: Instant, theme: &Theme) -> Vec<Clipped<Shape>> {
        let color = &theme.color;
        let mut shapes = Vec::new();
        let mut add = |mask, content| shapes.push(Clipped { mask, content });
        if let Some(Clipped { mask, content: lit }) = self.spot.slider.get() {
            if !self.level.is_silent() {
                let light = faded(color.meter, (1.0 - lit.mute) * self.opacity);
                for channel in lit.channels(self.level, light) {
                    add(mask, channel);
                }
            }
            for shape in lit.thumb.shapes(self.opacity) {
                add(mask, shape);
            }
        }
        if self.pulses
            && let Some(Clipped { mask, content }) = self.spot.dot.get()
        {
            let brightness = brightness(now, theme.reduce_motion);
            let halo = faded(alpha(color.accent, 0.35), brightness * self.opacity);
            let core = faded(color.accent, self.opacity);
            add(mask, Shape::circle(content, px(12.0), halo));
            add(mask, Shape::circle(content, px(6.0), core));
        }
        shapes
    }
}

fn faded(color: Rgba, opacity: f32) -> Rgba {
    alpha(color, color.a * opacity)
}

/// How bright the halo of a dot is, from 0 to 1. All dots pulse together.
fn brightness(now: Instant, reduce_motion: bool) -> f32 {
    static START: LazyLock<Instant> = LazyLock::new(Instant::now);
    let time = if reduce_motion {
        Duration::ZERO
    } else {
        now.saturating_duration_since(*START)
    };
    breath(time)
}

fn breath(time: Duration) -> f32 {
    let part = (time.as_millis() % PULSE.as_millis()) as f32 / PULSE.as_millis() as f32;
    pulsating_between(0.0, 1.0)(part)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::color::hex;
    use crate::theme::input::ThemeInput;

    const HALF: Level = Level {
        left: 0.5,
        right: 0.25,
    };

    fn row(at: Pixels) -> ContentMask<Pixels> {
        let bounds = Bounds::new(point(px(0.0), at), size(px(300.0), px(46.0)));
        ContentMask { bounds }
    }

    /// Does what drawing a row at this height does.
    fn draw_row(spot: &LiveSpot, at: Pixels, thumb: Pixels, playing: bool) {
        let mask = row(at);
        let thumb = Thumb {
            center: point(thumb, at + px(30.0)),
            diameter: px(14.0),
            border: hex(0xffffff),
            dot: px(8.0),
            color: hex(0x000000),
        };
        let lit = Lit {
            origin: point(px(10.0), at + px(28.0)),
            thumb,
            mute: 0.0,
        };
        spot.slider.set(Some(Clipped { mask, content: lit }));
        let content = point(px(80.0), at + px(10.0));
        spot.dot
            .replace(playing.then_some(Clipped { mask, content }));
    }

    fn live(spot: &Rc<LiveSpot>, level: Level, pulses: bool) -> Live {
        Live {
            spot: spot.clone(),
            level,
            pulses,
            opacity: 1.0,
        }
    }

    fn drawn(live: &Live) -> Vec<Clipped<Shape>> {
        live.shapes(Instant::now(), &Theme::from_input(&ThemeInput::default()))
    }

    fn boxes(live: &Live) -> Vec<(f32, f32, f32, f32)> {
        let of = |shape: Clipped<Shape>| {
            let Bounds { origin, size } = shape.content.bounds;
            let [x, y, w, h] = [origin.x, origin.y, size.width, size.height].map(f32::from);
            (x, y, w, h)
        };
        drawn(live).into_iter().map(of).collect()
    }

    #[test]
    fn a_row_that_was_never_drawn_shows_nothing() {
        assert!(drawn(&live(&Rc::default(), HALF, true)).is_empty());
    }

    #[test]
    fn each_channel_lights_its_half_of_the_track_under_the_thumb() {
        let spot = Rc::default();
        draw_row(&spot, px(0.0), px(110.0), false);
        let thumb = [(103.0, 23.0, 14.0, 14.0), (106.0, 26.0, 8.0, 8.0)];
        let lit = [(10.0, 28.0, 50.0, 2.0), (10.0, 30.0, 25.0, 2.0)];
        assert_eq!(boxes(&live(&spot, HALF, false)), [lit, thumb].concat());
        assert_eq!(boxes(&live(&spot, Level::default(), false)), thumb);
    }

    #[test]
    fn everything_follows_its_row_and_is_clipped_with_it() {
        let spot = Rc::default();
        draw_row(&spot, px(0.0), px(110.0), true);
        let live = live(&spot, HALF, true);
        let before = boxes(&live);
        draw_row(&spot, px(-20.0), px(110.0), true);
        let moved = before.into_iter().map(|(x, y, w, h)| (x, y - 20.0, w, h));
        assert_eq!(boxes(&live), moved.collect::<Vec<_>>());
        assert!(
            drawn(&live)
                .iter()
                .all(|shape| shape.mask == row(px(-20.0)))
        );
    }

    #[test]
    fn a_dot_needs_both_its_place_and_something_that_plays() {
        let spot = Rc::default();
        let dots = |pulses| boxes(&live(&spot, Level::default(), pulses)).split_off(2);
        draw_row(&spot, px(0.0), px(110.0), true);
        assert_eq!(dots(true), [(74.0, 4.0, 12.0, 12.0), (77.0, 7.0, 6.0, 6.0)]);
        assert_eq!(dots(false), []);
        draw_row(&spot, px(0.0), px(110.0), false);
        assert_eq!(
            dots(true),
            [],
            "the place of a dot that is gone is forgotten"
        );
    }

    #[test]
    fn a_leaving_row_takes_its_light_along() {
        let spot = Rc::default();
        draw_row(&spot, px(0.0), px(110.0), true);
        let mut live = live(&spot, HALF, true);
        let full = drawn(&live);
        live.opacity = 0.5;
        for (half, full) in drawn(&live).iter().zip(&full) {
            // The halo pulses meanwhile.
            if full.content.bounds.size.width != px(12.0) {
                assert_eq!(half.content.color.a, full.content.color.a * 0.5);
            }
        }
        live.opacity = 0.0;
        assert!(
            drawn(&live)
                .iter()
                .all(|shape| shape.content.color.a == 0.0)
        );
    }

    #[test]
    fn a_track_without_width_has_no_light() {
        let spot = Rc::default();
        draw_row(&spot, px(0.0), px(4.0), false);
        let widths = boxes(&live(&spot, HALF, false)).into_iter().map(|b| b.2);
        assert_eq!(widths.take(2).collect::<Vec<_>>(), [0.0, 0.0]);
    }

    #[test]
    fn dots_breathe_once_per_pulse_and_rest_in_the_middle() {
        assert_eq!(breath(Duration::ZERO), 0.5);
        assert!((breath(PULSE / 4) - 1.0).abs() < 0.001);
        assert!(breath(PULSE * 3 / 4) < 0.001);
        assert_eq!(breath(PULSE), breath(Duration::ZERO));
        assert_eq!(brightness(Instant::now(), true), 0.5);
    }
}
