//! Turns wheel input into volume steps. Everything here is bounded: whatever
//! a device or a Windows setting claims, one event moves the volume by at
//! most one step.

use std::cell::Cell;
use std::time::{Duration, Instant};

use gpui::{Pixels, Point, ScrollDelta, px};

/// Volume change per wheel notch, in percent.
const PERCENT_PER_NOTCH: f32 = 2.0;
/// Touchpads report pixels; this many count as one notch.
const PIXELS_PER_NOTCH: f32 = 60.0;
/// What Windows reports for "one screen at a time".
const PAGE_SCROLL: u32 = u32::MAX;

/// How many notches an event stands for, never more than one either way.
///
/// gpui multiplies the notches with the "lines to scroll" setting, which can
/// be anything up to `PAGE_SCROLL`. `lines_per_notch` is that setting as
/// Windows reports it now; gpui's copy may be older.
pub fn notches(delta: ScrollDelta, lines_per_notch: u32) -> f32 {
    let notches = match delta {
        ScrollDelta::Pixels(pixels) => f32::from(pixels.y) / PIXELS_PER_NOTCH,
        ScrollDelta::Lines(lines) => match lines_per_notch {
            0 | PAGE_SCROLL if lines.y != 0.0 => lines.y.signum(),
            0 | PAGE_SCROLL => 0.0,
            setting => lines.y / setting as f32,
        },
    };
    bounded(notches)
}

fn bounded(notches: f32) -> f32 {
    if notches.is_finite() {
        notches.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

/// Collects fractions of a percent, as fine-grained wheels and touchpads
/// deliver them, until there are whole ones.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WheelSteps {
    rest: f32,
}

impl WheelSteps {
    /// Takes in one event; returns the volume change that is due, if any.
    pub fn push(&mut self, notches: f32) -> Option<f32> {
        let percent = bounded(notches) * PERCENT_PER_NOTCH;
        if percent * self.rest < 0.0 {
            // The direction changed; do not make up for the old one first.
            self.rest = 0.0;
        }
        self.rest += percent;
        // Tolerates that fractions do not add up exactly.
        let whole = (self.rest + self.rest.signum() * 0.001).trunc();
        if whole == 0.0 {
            return None;
        }
        self.rest -= whole;
        Some(whole / 100.0)
    }
}

/// Keeps the wheel with a list while it is being scrolled. Otherwise the
/// first slider that scrolls under the resting pointer would take over.
#[derive(Default)]
pub struct ListScroll {
    last: Cell<Option<(Instant, Point<Pixels>)>>,
}

impl ListScroll {
    /// A pause this long ends the gesture, if the pointer moves as well.
    const QUIET: Duration = Duration::from_millis(400);
    /// Less than this is a trembling hand rather than a move.
    const MOVED: Pixels = px(4.0);

    /// The list took a wheel event.
    pub fn scrolled(&self, now: Instant, pointer: Point<Pixels>) {
        // Measured from where the gesture began, so that slow drift counts.
        let start = match self.last.get() {
            Some((_, start)) if self.owns(now, pointer) => start,
            _ => pointer,
        };
        self.last.set(Some((now, start)));
    }

    /// Whether the next wheel event belongs to the list as well.
    pub fn owns(&self, now: Instant, pointer: Point<Pixels>) -> bool {
        self.last.get().is_some_and(|(last, at)| {
            let moved =
                (pointer.x - at.x).abs() > Self::MOVED || (pointer.y - at.y).abs() > Self::MOVED;
            !moved || now.saturating_duration_since(last) < Self::QUIET
        })
    }
}

#[cfg(test)]
mod tests {
    use gpui::point;

    use super::*;

    fn lines(y: f32) -> ScrollDelta {
        ScrollDelta::Lines(point(0.0, y))
    }

    #[test]
    fn one_screen_at_a_time_is_one_notch() {
        let page = u32::MAX as f32;
        assert_eq!(notches(lines(page), PAGE_SCROLL), 1.0);
        assert_eq!(notches(lines(-page), PAGE_SCROLL), -1.0);
        assert_eq!(notches(lines(0.0), PAGE_SCROLL), 0.0);
        // The setting was changed and gpui still uses the old one, or the
        // other way around.
        assert_eq!(notches(lines(page), 3), 1.0);
        assert_eq!(notches(lines(3.0), PAGE_SCROLL), 1.0);
        assert_eq!(notches(lines(3.0), 0), 1.0);
        assert_eq!(notches(lines(0.0), 0), 0.0);
    }

    #[test]
    fn the_number_of_lines_does_not_matter() {
        for setting in [1, 3, 100] {
            assert_eq!(notches(lines(setting as f32), setting), 1.0);
            assert_eq!(notches(lines(-(setting as f32)), setting), -1.0);
        }
        assert_eq!(notches(lines(100.0), 3), 1.0);
        assert_eq!(notches(lines(1.5), 3), 0.5);
    }

    #[test]
    fn nonsense_does_nothing() {
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(notches(lines(value), 3), 0.0);
            let pixels = ScrollDelta::Pixels(point(px(0.0), px(value)));
            assert_eq!(notches(pixels, 3), 0.0);
            assert_eq!(WheelSteps::default().push(value), None);
        }
    }

    #[test]
    fn one_event_is_at_most_one_step() {
        for notches in [1.0, 5.0, 1.4e9, f32::MAX] {
            assert_eq!(WheelSteps::default().push(notches), Some(0.02));
            assert_eq!(WheelSteps::default().push(-notches), Some(-0.02));
        }
    }

    #[test]
    fn fractions_add_up() {
        let mut steps = WheelSteps::default();
        let total: f32 = (0..80).filter_map(|_| steps.push(0.125)).sum();
        assert!((total - 0.20).abs() < 0.001, "{total}");
    }

    #[test]
    fn turning_back_responds_at_once() {
        let mut steps = WheelSteps::default();
        assert_eq!(steps.push(0.4), None);
        assert_eq!(steps.push(-0.5), Some(-0.01));
    }

    #[test]
    fn a_scrolling_list_keeps_the_wheel() {
        let list = ListScroll::default();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let here = point(px(100.0), px(100.0));
        let there = point(px(100.0), px(130.0));
        assert!(!list.owns(at(0), here), "nothing was scrolled yet");
        list.scrolled(at(0), here);
        assert!(list.owns(at(100), here));
        assert!(list.owns(at(60_000), here), "the pointer is still resting");
        assert!(list.owns(at(100), there), "still in the same gesture");
        assert!(!list.owns(at(500), there), "moved there on purpose");
    }
}
