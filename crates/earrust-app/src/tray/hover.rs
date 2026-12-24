//! Tells a pointer that comes to rest on the icon from one that is only on its
//! way to the clock or another icon. Getting ready for a click is not free, so
//! nothing happens for the latter.

use std::time::Duration;

use crate::flyout::Rect;

/// How long the pointer has to stay before a click is expected.
///
/// Measured: the graphics device takes 160 ms the first time and 115 ms after
/// that, and hardly anybody has clicked 200 ms after reaching an icon. That
/// leaves 40 ms for this, including the timer, which comes up to 16 ms late.
/// What takes longer to pass over the icon is told by [`is_crossing`].
pub(super) const DWELL: Duration = Duration::from_millis(30);

/// In physical pixels.
pub(super) type Point = (i32, i32);

/// Where the pointer is, as far as the icon is concerned.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Hover {
    #[default]
    Away,
    /// On the icon since less than [`DWELL`] ago, when it was here.
    Arriving(Point),
    /// A click is expected.
    Resting,
}

/// What follows from the end of a dwell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Verdict {
    /// The pointer left, or a click or a menu made an end to it.
    Nothing,
    /// Still on the move, so it takes another dwell to tell.
    Wait,
    /// Get ready for the click.
    Prepare,
}

impl Hover {
    pub fn is_over(self) -> bool {
        self != Self::Away
    }

    /// A dwell is over. `now` is the pointer and the icon below it, if it is
    /// still there.
    pub fn after_dwell(self, now: Option<(Point, Rect)>) -> (Self, Verdict) {
        match (self, now) {
            (_, None) | (Self::Away, _) => (Self::Away, Verdict::Nothing),
            (Self::Resting, _) => (Self::Resting, Verdict::Nothing),
            (Self::Arriving(from), Some((at, icon))) if is_crossing(from, at, icon) => {
                (Self::Arriving(at), Verdict::Wait)
            }
            (Self::Arriving(_), Some(_)) => (Self::Resting, Verdict::Prepare),
        }
    }
}

/// Whoever wants to click has slowed down by the time the icon is reached. At
/// this pace the pointer is about to leave on the other side.
fn is_crossing(from: Point, at: Point, icon: Rect) -> bool {
    let moved = (at.0 - from.0).abs().max((at.1 - from.1).abs());
    moved * 2 >= icon.width().min(icon.height())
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

    /// The pointer moves over the icon from the left at this pace. Returns
    /// after how many dwells something happens, if it does.
    fn sweep(pixels_per_second: i32) -> Option<i32> {
        let mut hover = Hover::Arriving((ICON.left, 1050));
        for dwells in 1.. {
            let time = DWELL.as_millis() as i32 * dwells;
            let at = (ICON.left + pixels_per_second * time / 1000, 1050);
            let icon = ICON.contains(at.0, at.1).then_some((at, ICON));
            let verdict;
            (hover, verdict) = hover.after_dwell(icon);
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
        for pace in [540, 700, 1000, 3000] {
            assert_eq!(sweep(pace), None, "{pace}");
        }
    }

    #[test]
    fn a_pointer_that_slows_down_is_expected_to_click() {
        for pace in [0, 50, 200, 500] {
            assert_eq!(sweep(pace), Some(1), "{pace}");
        }
        // Fast at first, and then it stops on the icon.
        let arriving = Hover::Arriving((1000, 1040));
        let (hover, verdict) = arriving.after_dwell(Some(((1018, 1050), ICON)));
        assert_eq!(verdict, Verdict::Wait);
        assert_eq!(
            hover.after_dwell(Some(((1020, 1052), ICON))),
            (Hover::Resting, Verdict::Prepare)
        );
    }

    #[test]
    fn it_gets_ready_once() {
        let on_icon = Some(((1010, 1050), ICON));
        assert_eq!(
            Hover::Resting.after_dwell(on_icon),
            (Hover::Resting, Verdict::Nothing)
        );
        assert_eq!(
            Hover::Resting.after_dwell(None),
            (Hover::Away, Verdict::Nothing)
        );
    }

    /// A click, the menu, another start of the program and the pointer leaving
    /// all end the hover.
    #[test]
    fn a_timer_that_comes_too_late_does_nothing() {
        assert_eq!(
            Hover::Away.after_dwell(Some(((1010, 1050), ICON))),
            (Hover::Away, Verdict::Nothing)
        );
        assert_eq!(
            Hover::Arriving((1010, 1050)).after_dwell(None),
            (Hover::Away, Verdict::Nothing)
        );
    }
}
