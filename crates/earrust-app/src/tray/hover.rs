//! Tells a pointer that comes to rest on the icon from one that is only on its
//! way to the clock or another icon. Getting ready for a click is not free, so
//! nothing happens for the latter.

use std::time::Duration;

use crate::flyout::Rect;

/// How long to watch the pointer before judging its pace, the shortest that
/// timers can do. They come up to 16 ms late.
///
/// Every bit counts here. Measured: the graphics device takes 160 ms the first
/// time and 115 ms after that, and a quick click is complete 200 ms after the
/// pointer has reached the icon.
pub(super) const DWELL: Duration = Duration::from_millis(10);

/// Whoever wants to click has slowed down by the time the icon is reached. A
/// pointer fast enough to be across in this time is still on its way. It is
/// asked again right after, so this can be strict: positions are a few
/// milliseconds old, which makes the pace look slower than it is.
const CROSSING: Duration = Duration::from_millis(100);

/// In physical pixels.
pub(super) type Point = (i32, i32);

/// Where the pointer is, as far as the icon is concerned.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Hover {
    #[default]
    Away,
    /// On the icon, and at this point when the current dwell began.
    Arriving(Point),
    /// A click is expected.
    Resting,
}

/// What follows from the end of a dwell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Verdict {
    /// The pointer left, or a click or a menu made an end to it.
    Nothing,
    /// Too fast to tell yet, so it takes another dwell.
    Wait,
    /// Get ready for the click.
    Prepare,
}

impl Hover {
    pub fn is_over(self) -> bool {
        self != Self::Away
    }

    /// A dwell is over that took this long. `now` is the pointer and the icon
    /// below it, if it is still there.
    pub fn after_dwell(self, took: Duration, now: Option<(Point, Rect)>) -> (Self, Verdict) {
        match (self, now) {
            (_, None) | (Self::Away, _) => (Self::Away, Verdict::Nothing),
            (Self::Resting, _) => (Self::Resting, Verdict::Nothing),
            (Self::Arriving(from), Some((at, icon))) if is_crossing(from, at, took, icon) => {
                (Self::Arriving(at), Verdict::Wait)
            }
            (Self::Arriving(_), Some(_)) => (Self::Resting, Verdict::Prepare),
        }
    }
}

fn is_crossing(from: Point, at: Point, took: Duration, icon: Rect) -> bool {
    let moved = (at.0 - from.0).abs().max((at.1 - from.1).abs());
    let across = icon.width().min(icon.height());
    f64::from(moved) * CROSSING.as_secs_f64() > f64::from(across) * took.as_secs_f64()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ICON: Rect = Rect {
        left: 1000,
        top: 1032,
        right: 1032,
        bottom: 1080,
    };

    /// The pointer moves over the icon from the left at this pace, while every
    /// timer comes this late. Returns after how many dwells it is taken for a
    /// click to come, if it is.
    fn sweep(pixels_per_second: u128, late: u64) -> Option<u32> {
        let took = DWELL + Duration::from_millis(late);
        let mut hover = Hover::Arriving((ICON.left, 1050));
        for dwells in 1.. {
            let way = pixels_per_second * (took * dwells).as_millis() / 1000;
            let at = (ICON.left + way as i32, 1050);
            let icon = ICON.contains(at.0, at.1).then_some((at, ICON));
            let verdict;
            (hover, verdict) = hover.after_dwell(took, icon);
            match verdict {
                Verdict::Wait => {}
                Verdict::Prepare => return Some(dwells),
                Verdict::Nothing => return None,
            }
        }
        unreachable!()
    }

    #[test]
    fn a_pointer_passing_over_costs_nothing() {
        for pace in [400, 700, 1000, 3000] {
            for late in [0, 6, 16] {
                assert_eq!(sweep(pace, late), None, "{pace} {late}");
            }
        }
    }

    #[test]
    fn a_pointer_that_has_slowed_down_is_expected_to_click_at_once() {
        for pace in [0, 50, 200, 300] {
            for late in [0, 6, 16] {
                assert_eq!(sweep(pace, late), Some(1), "{pace} {late}");
            }
        }
    }

    #[test]
    fn a_pointer_may_stop_at_the_last_moment() {
        let arriving = Hover::Arriving((1000, 1040));
        let (hover, verdict) = arriving.after_dwell(DWELL, Some(((1018, 1050), ICON)));
        assert_eq!(verdict, Verdict::Wait);
        assert_eq!(
            hover.after_dwell(DWELL, Some(((1020, 1052), ICON))),
            (Hover::Resting, Verdict::Prepare)
        );
    }

    #[test]
    fn it_gets_ready_once() {
        let on_icon = Some(((1010, 1050), ICON));
        assert_eq!(
            Hover::Resting.after_dwell(DWELL, on_icon),
            (Hover::Resting, Verdict::Nothing)
        );
        assert_eq!(
            Hover::Resting.after_dwell(DWELL, None),
            (Hover::Away, Verdict::Nothing)
        );
    }

    /// A click, the menu, another start of the program and the pointer leaving
    /// all end the hover.
    #[test]
    fn a_timer_that_comes_too_late_does_nothing() {
        let on_icon = Some(((1010, 1050), ICON));
        assert_eq!(
            Hover::Away.after_dwell(DWELL, on_icon),
            (Hover::Away, Verdict::Nothing)
        );
        assert_eq!(
            Hover::Arriving((1010, 1050)).after_dwell(DWELL, None),
            (Hover::Away, Verdict::Nothing)
        );
    }
}
