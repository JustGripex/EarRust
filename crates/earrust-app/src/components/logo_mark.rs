//! The logo, drawn so that its bars can move: `assets/logo/app-icon.svg` with
//! quads instead of an image. [`LogoMotion`] says how high the bars are at a
//! moment, [`LogoMark`] draws them.

use std::f32::consts::TAU;
use std::time::{Duration, Instant};

use gpui::{
    App, Background, Bounds, BoxShadow, Corners, IntoElement, Pixels, RenderOnce, SpringState,
    Styled, Window, canvas, fill, linear_color_stop, linear_gradient, point, px, size,
};

use crate::motion;
use crate::theme::Theme;
use crate::theme::color::{BLACK, WHITE, alpha, hex, mix};

const BARS: usize = 5;

/// The drawing is made for this size, and the lengths below are in its units.
const DESIGN: f32 = 256.0;
const TILE: f32 = 240.0;
const TILE_RADIUS: f32 = 54.0;
const BAR_WIDTH: f32 = 26.0;
/// From one bar to the next. The middle one is in the middle of the tile.
const BAR_PITCH: f32 = 40.0;
const BAR_HEIGHTS: [f32; BARS] = [62.0, 119.0, 176.0, 97.0, 49.0];
/// How far the shadow of a bar is below it.
const BAR_SHADOW: f32 = 3.0;
const COPPER_BAR: usize = 2;

/// How high the bars stand after a failure.
const LOW: f32 = 0.12;
/// The bars leave in this order: the lowest first, the copper one last.
const LEAVING: [usize; BARS] = [4, 0, 3, 1, 2];

/// What the bars are up to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LogoPose {
    /// Only dots are left, as in silence.
    Dots,
    /// Low and still.
    Low,
    /// The logo as everybody knows it.
    Logo,
    /// Moving as if there were music, higher the more is done, from 0 to 1.
    Busy(f32),
    /// Turning into dots one after another, the more is done, from 0 to 1.
    Leaving(f32),
}

impl LogoPose {
    /// The same kind of pose, whatever the progress.
    fn is_like(self, other: Self) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&other)
    }

    /// Where a bar belongs, as a part of its own height, so that the outline
    /// of the logo stays recognizable.
    fn target(self, bar: usize, time: Duration) -> f32 {
        match self {
            Self::Dots => 0.0,
            Self::Low => LOW,
            Self::Logo => 1.0,
            Self::Busy(done) => {
                let middle = 0.36 + 0.36 * done.clamp(0.0, 1.0);
                middle + 0.28 * wave(bar, time)
            }
            Self::Leaving(done) => {
                let turn = LEAVING.iter().position(|it| *it == bar).unwrap_or(0);
                let own = done.clamp(0.0, 1.0) * BARS as f32 - turn as f32;
                let gone = own.clamp(0.0, 1.0);
                // Eased at both ends.
                1.0 - gone * gone * (3.0 - 2.0 * gone)
            }
        }
    }
}

/// Between -1 and 1, different for each bar and without a visible repetition.
fn wave(bar: usize, time: Duration) -> f32 {
    /// Turns per second, and where the bar starts.
    const SLOW: [(f32, f32); BARS] = [(0.9, 0.0), (0.7, 0.35), (0.8, 0.6), (0.75, 0.1), (1.0, 0.8)];
    const QUICK: [(f32, f32); BARS] = [(1.9, 0.2), (1.5, 0.7), (1.7, 0.0), (1.6, 0.5), (2.1, 0.4)];
    let time = time.as_secs_f32();
    let sine = |(speed, start): (f32, f32)| ((time * speed + start) * TAU).sin();
    0.65 * sine(SLOW[bar]) + 0.35 * sine(QUICK[bar])
}

/// The bars on their way from one pose to the next. They never jump, whatever
/// comes in between.
pub struct LogoMotion {
    pose: LogoPose,
    /// When the bars were told about the pose. They follow one by one.
    since: Instant,
    /// How long they have been busy, for the waves.
    started: Instant,
    updated: Instant,
    bars: [SpringState; BARS],
    targets: [f32; BARS],
}

impl LogoMotion {
    /// Bars that rest in a pose.
    pub fn at(pose: LogoPose, now: Instant) -> Self {
        let targets = std::array::from_fn(|bar| pose.target(bar, Duration::ZERO));
        Self {
            pose,
            since: now,
            started: now,
            updated: now,
            bars: targets.map(resting),
            targets,
        }
    }

    pub fn set(&mut self, pose: LogoPose, now: Instant) {
        if !self.pose.is_like(pose) {
            self.since = now;
        }
        self.pose = pose;
    }

    /// Goes on to `now`. Returns the heights, from 0 for a dot to 1 for that of
    /// the logo, and whether there is more to come.
    pub fn advance(&mut self, now: Instant) -> ([f32; BARS], bool) {
        let elapsed = now
            .saturating_duration_since(self.updated)
            .as_secs_f32()
            // After a pause, such as a minimized window, it goes on from there.
            .min(0.1);
        self.updated = now;
        let age = now.saturating_duration_since(self.since);
        let time = now.saturating_duration_since(self.started);
        let mut moves = matches!(self.pose, LogoPose::Busy(_));
        for (bar, state) in self.bars.iter_mut().enumerate() {
            *state = motion::VALUE.step(*state, self.targets[bar], elapsed);
            let is_told = age >= motion::STAGGER * 2 * bar as u32;
            if is_told {
                self.targets[bar] = self.pose.target(bar, time);
            }
            let is_there = motion::VALUE.is_settled(*state, self.targets[bar], 0.001);
            if is_there {
                *state = resting(self.targets[bar]);
            }
            moves |= !is_told || !is_there;
        }
        (self.heights(), moves)
    }

    fn heights(&self) -> [f32; BARS] {
        self.bars.map(|bar| bar.position.max(0.0))
    }
}

fn resting(position: f32) -> SpringState {
    SpringState {
        position,
        velocity: 0.0,
    }
}

/// Fills a square of the given size, including the narrow margin of the icon.
#[derive(IntoElement)]
pub struct LogoMark {
    heights: [f32; BARS],
    size: Pixels,
}

impl LogoMark {
    /// `heights` as in [`LogoMotion::advance`].
    pub fn new(heights: [f32; BARS], size: Pixels) -> Self {
        Self { heights, size }
    }

    /// The heights of the logo itself.
    pub const STILL: [f32; BARS] = [1.0; BARS];
}

impl RenderOnce for LogoMark {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let heights = self.heights;
        canvas(
            |_, _, _| (),
            move |area, (), window, _| {
                let grid = Grid::new(area, window.scale_factor());
                paint_tile(&grid, &theme, window);
                for (bar, height) in heights.into_iter().enumerate() {
                    paint_bar(&grid, bar, height, &theme, window);
                }
            },
        )
        .flex_none()
        .size(self.size)
    }
}

/// Where everything goes, in whole pixels of the display. GPUI rounds each
/// edge by itself, which would make one bar narrower than the next.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Grid {
    /// Pixels of the display per logical one.
    scale: f32,
    /// Pixels of the display per unit of the design.
    unit: f32,
    left: f32,
    top: f32,
    tile: f32,
    bar: f32,
    pitch: f32,
}

impl Grid {
    fn new(area: Bounds<Pixels>, scale: f32) -> Self {
        let room = f32::from(area.size.width) * scale;
        let unit = room / DESIGN;
        let bar = (BAR_WIDTH * unit).round().max(1.0);
        // Both even or both odd, so that there is a middle.
        let tile = same_parity((TILE * unit).round(), bar);
        let start = |origin: Pixels| (f32::from(origin) * scale + (room - tile) / 2.0).round();
        Self {
            scale,
            unit,
            left: start(area.left()),
            top: start(area.top()),
            tile,
            bar,
            pitch: (BAR_PITCH * unit).round(),
        }
    }

    /// From pixels of the display to a place in the window.
    fn bounds(&self, left: f32, top: f32, width: f32, height: f32) -> Bounds<Pixels> {
        let logical = |length: f32| px(length / self.scale);
        Bounds::new(
            point(logical(left), logical(top)),
            size(logical(width), logical(height)),
        )
    }

    fn tile(&self, inset: f32) -> Bounds<Pixels> {
        let length = self.tile - 2.0 * inset;
        self.bounds(self.left + inset, self.top + inset, length, length)
    }

    fn tile_radius(&self, inset: f32) -> Pixels {
        px((TILE_RADIUS * self.unit - inset) / self.scale)
    }

    /// A bar of this height around the middle line.
    fn bar(&self, bar: usize, height: f32, inset: f32) -> Bounds<Pixels> {
        let from_middle = bar as f32 - COPPER_BAR as f32;
        let left = self.left + (self.tile - self.bar) / 2.0 + from_middle * self.pitch;
        let top = self.top + (self.tile - height) / 2.0;
        self.bounds(
            left + inset,
            top + inset,
            self.bar - 2.0 * inset,
            height - 2.0 * inset,
        )
    }

    /// The height of a bar in whole pixels, and how much of the next height
    /// that is possible is already there. Growing by entire pixels on both ends
    /// would be seen as trembling.
    fn bar_height(&self, bar: usize, height: f32) -> (f32, f32) {
        let full = same_parity(
            (BAR_HEIGHTS[bar] * self.unit).round().max(self.bar),
            self.bar,
        );
        let exact = self.bar + (full - self.bar) * height;
        let whole = self.bar + ((exact - self.bar) / 2.0 + 0.001).floor() * 2.0;
        (whole, ((exact - whole) / 2.0).clamp(0.0, 1.0))
    }
}

fn same_parity(length: f32, other: f32) -> f32 {
    if (length - other) % 2.0 == 0.0 {
        length
    } else {
        length + 1.0
    }
}

/// From top to bottom.
fn gradient(top: gpui::Rgba, bottom: gpui::Rgba) -> Background {
    linear_gradient(
        180.0,
        linear_color_stop(top, 0.0),
        linear_color_stop(bottom, 1.0),
    )
}

/// Fills with a gradient that has a third color in the middle. GPUI knows only
/// two, so the lower half fades in over the upper one, which is the same.
fn paint_gradient(
    bounds: Bounds<Pixels>,
    radius: Pixels,
    [top, middle, bottom]: [gpui::Rgba; 3],
    window: &mut Window,
) {
    let upper = linear_gradient(
        180.0,
        linear_color_stop(top, 0.0),
        linear_color_stop(middle, 0.5),
    );
    let lower = linear_gradient(
        180.0,
        linear_color_stop(alpha(bottom, 0.0), 0.5),
        linear_color_stop(bottom, 1.0),
    );
    for background in [upper, lower] {
        window.paint_quad(fill(bounds, background).corner_radii(radius));
    }
}

fn paint_tile(grid: &Grid, theme: &Theme, window: &mut Window) {
    let line = (2.0 * grid.unit).round().max(1.0);
    if theme.high_contrast {
        let tile = fill(grid.tile(0.0), theme.color.surface_solid)
            .corner_radii(grid.tile_radius(0.0))
            .border_widths(px(line / grid.scale))
            .border_color(theme.color.text);
        window.paint_quad(tile);
        return;
    }
    let colors = [hex(0x48515f), hex(0x303844), hex(0x181e28)];
    let radius = |inset| Corners::all(grid.tile_radius(inset));
    window.paint_drop_shadows(
        grid.tile(0.0),
        radius(0.0),
        &[BoxShadow::new(px(0.0), px(3.0), alpha(BLACK, 0.22).into()).blur_radius(px(5.0))],
    );
    let rim = gradient(hex(0x555e6c), hex(0x0f131a));
    window.paint_quad(fill(grid.tile(0.0), rim).corner_radii(radius(0.0)));
    // A lit edge, brightest at the top.
    let [top, middle, bottom] = colors;
    let edge = [
        mix(top, WHITE, 0.42),
        mix(middle, WHITE, 0.17),
        mix(bottom, WHITE, 0.17),
    ];
    paint_gradient(grid.tile(line), grid.tile_radius(line), edge, window);
    let inset = line * 2.0;
    paint_gradient(grid.tile(inset), grid.tile_radius(inset), colors, window);
    // Light from the upper left.
    let light = hex(0x66758c);
    let light = linear_gradient(
        160.0,
        linear_color_stop(alpha(light, 0.28), 0.0),
        linear_color_stop(alpha(light, 0.0), 0.6),
    );
    window.paint_quad(fill(grid.tile(inset), light).corner_radii(radius(inset)));
}

fn paint_bar(grid: &Grid, bar: usize, height: f32, theme: &Theme, window: &mut Window) {
    let (whole, rest) = grid.bar_height(bar, height);
    let radius = |inset: f32| px((grid.bar / 2.0 - inset) / grid.scale);
    let is_copper = bar == COPPER_BAR;
    // The end that is only partly there goes below the rest.
    let layers = [(whole + 2.0, rest), (whole, 1.0)];
    if theme.high_contrast {
        let color = if is_copper {
            theme.color.accent
        } else {
            theme.color.text
        };
        for (height, opacity) in layers {
            let shape = fill(grid.bar(bar, height, 0.0), alpha(color, opacity));
            window.paint_quad(shape.corner_radii(radius(0.0)));
        }
        return;
    }
    let below = px((BAR_SHADOW * grid.unit).round().max(1.0) / grid.scale);
    for (height, opacity) in layers {
        let mut bounds = grid.bar(bar, height, 0.0);
        bounds.origin.y += below;
        let shade = alpha(hex(0x071124), 0.28 * opacity);
        window.paint_quad(fill(bounds, shade).corner_radii(radius(0.0)));
    }
    let [top, middle, bottom] = if is_copper {
        [hex(0xffbd72), hex(0xff863c), hex(0xee511f)]
    } else {
        [hex(0xffffff), hex(0xeef3fa), hex(0xc3cddb)]
    };
    // As on the tile, light catches the upper edge.
    let edge = [mix(top, WHITE, 0.45), mix(middle, WHITE, 0.06), bottom];
    let ends = gradient(alpha(edge[0], rest), alpha(edge[2], rest));
    window.paint_quad(fill(grid.bar(bar, whole + 2.0, 0.0), ends).corner_radii(radius(0.0)));
    paint_gradient(grid.bar(bar, whole, 0.0), radius(0.0), edge, window);
    paint_gradient(
        grid.bar(bar, whole, 1.0),
        radius(1.0),
        [top, middle, bottom],
        window,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: Duration = Duration::from_millis(16);

    /// Runs until nothing moves any more, for a second at most.
    fn settle(motion: &mut LogoMotion, start: Instant) -> (Instant, [f32; BARS]) {
        let mut now = start;
        for _ in 0..63 {
            now += FRAME;
            let (heights, moves) = motion.advance(now);
            if !moves {
                return (now, heights);
            }
        }
        panic!("still moving: {:?}", motion.heights());
    }

    #[test]
    fn the_bars_settle_exactly_on_the_logo_from_everywhere() {
        let start = Instant::now();
        for pose in [
            LogoPose::Dots,
            LogoPose::Low,
            LogoPose::Busy(0.3),
            LogoPose::Leaving(0.6),
        ] {
            let mut motion = LogoMotion::at(pose, start);
            motion.set(LogoPose::Logo, start);
            assert_eq!(settle(&mut motion, start).1, [1.0; BARS], "{pose:?}");
        }
    }

    #[test]
    fn the_bars_follow_one_after_another_and_never_jump() {
        let start = Instant::now();
        let mut motion = LogoMotion::at(LogoPose::Dots, start);
        motion.set(LogoPose::Logo, start);
        let mut before = [0.0; BARS];
        let mut was_staggered = false;
        for frame in 1..40 {
            let (heights, _) = motion.advance(start + FRAME * frame);
            for bar in 0..BARS {
                assert!((heights[bar] - before[bar]).abs() < 0.25, "{heights:?}");
            }
            was_staggered |= heights[0] > heights[4] + 0.3;
            before = heights;
        }
        assert!(was_staggered);
    }

    #[test]
    fn work_keeps_the_bars_moving_between_dots_and_the_logo() {
        for done in [0.0, 0.5, 1.0] {
            for bar in 0..BARS {
                for ms in (0..20_000).step_by(37) {
                    let time = Duration::from_millis(ms);
                    let height = LogoPose::Busy(done).target(bar, time);
                    assert!((0.05..=1.0).contains(&height), "{done} {bar} {height}");
                }
            }
        }
        let start = Instant::now();
        let mut motion = LogoMotion::at(LogoPose::Busy(0.5), start);
        assert!(motion.advance(start + Duration::from_secs(9)).1);
    }

    #[test]
    fn leaving_starts_with_the_logo_and_ends_with_dots() {
        let heights = |done| -> [f32; BARS] {
            std::array::from_fn(|bar| LogoPose::Leaving(done).target(bar, Duration::ZERO))
        };
        assert_eq!(heights(0.0), [1.0; BARS]);
        assert_eq!(heights(1.0), [0.0; BARS]);
        let halfway = heights(0.6);
        assert_eq!(halfway[COPPER_BAR], 1.0, "the last to go");
        assert_eq!(halfway[4], 0.0);
    }

    #[test]
    fn progress_does_not_start_the_stagger_again() {
        let start = Instant::now();
        let mut motion = LogoMotion::at(LogoPose::Logo, start);
        motion.set(LogoPose::Leaving(0.1), start);
        let later = start + Duration::from_secs(1);
        motion.set(LogoPose::Leaving(0.2), later);
        assert_eq!(motion.since, start);
        motion.set(LogoPose::Dots, later);
        assert_eq!(motion.since, later);
    }

    /// The bars are equally wide and equally far apart at every scale, and the
    /// copper one is in the middle.
    #[test]
    fn the_drawing_is_even_at_every_scale() {
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0] {
            let area = Bounds::new(point(px(176.0), px(52.0)), size(px(88.0), px(88.0)));
            let grid = Grid::new(area, scale);
            let device = |length: Pixels| f32::from(length) * scale;
            let is_whole = |length: f32| (length - length.round()).abs() < 0.01;
            let tile = grid.tile(0.0);
            for bar in 0..BARS {
                let (whole, rest) = grid.bar_height(bar, 1.0);
                assert_eq!(rest, 0.0, "{scale} {bar}: the logo has no soft ends");
                let bounds = grid.bar(bar, whole, 0.0);
                assert!((device(bounds.size.width) - grid.bar).abs() < 0.01);
                for edge in [bounds.left(), bounds.top(), bounds.bottom()] {
                    assert!(is_whole(device(edge)), "{scale} {bar}: {edge:?}");
                }
                assert!((device(bounds.center().y - tile.center().y)).abs() < 0.01);
                let (dot, rest) = grid.bar_height(bar, 0.0);
                assert_eq!((dot, rest), (grid.bar, 0.0));
            }
            let copper = grid.bar(COPPER_BAR, grid.bar, 0.0);
            assert!((device(copper.center().x - tile.center().x)).abs() < 0.01);
        }
    }

    #[test]
    fn a_bar_grows_without_steps() {
        let area = Bounds::new(point(px(0.0), px(0.0)), size(px(88.0), px(88.0)));
        let grid = Grid::new(area, 1.0);
        let length = |height: f32| {
            let (whole, rest) = grid.bar_height(COPPER_BAR, height);
            assert!((0.0..=1.0).contains(&rest));
            whole + 2.0 * rest
        };
        for step in 0..1000 {
            let (from, to) = (step as f32 / 1000.0, (step + 1) as f32 / 1000.0);
            let growth = length(to) - length(from);
            assert!((0.0..0.1).contains(&growth), "{from}: {growth}");
        }
    }
}
