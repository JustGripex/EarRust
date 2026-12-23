//! Tells clicks that are meant from those that merely happen to land.
//!
//! The flyout grows upward when a list opens and shrinks when it closes, so
//! that something else is under the pointer after every such click. The second
//! half of a double-click would hit whatever that is: a row that changes the
//! default device of the whole system, or a slider that jumps to a new volume.

use std::time::{Duration, Instant};

/// A position on the screen in physical pixels. Positions in the window are of
/// no use here, since the window moves.
pub type ScreenPoint = (i32, i32);

/// Until then things are still moving and nobody can aim at anything.
const SETTLE: Duration = Duration::from_millis(250);
/// Longer than any sensible double-click.
const DOUBLE_CLICK: Duration = Duration::from_millis(600);
/// Less than this is a trembling hand rather than a move.
const MOVED: u32 = 5;

/// What the pointer has been doing since the layout changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pointer {
    /// Cannot be aiming at what is there now. Its clicks do not count.
    Stray,
    /// Has been in the same spot long enough for a click to be a new one, but
    /// possibly one meant for what used to be there.
    Resting,
    /// Went somewhere on purpose.
    Moved,
}

pub struct PointerGuard {
    changed: Instant,
    /// Where the click that changed the layout was, until the pointer leaves.
    anchor: Option<ScreenPoint>,
}

impl PointerGuard {
    /// The layout changes now. `pointer` is where the mouse is if it did this.
    pub fn new(pointer: Option<ScreenPoint>, now: Instant) -> Self {
        Self {
            changed: now,
            anchor: pointer,
        }
    }

    pub fn judge(&mut self, pointer: ScreenPoint, now: Instant) -> Pointer {
        let age = now.saturating_duration_since(self.changed);
        if age < SETTLE {
            // The window is moving; positions are not reliable yet.
            return Pointer::Stray;
        }
        if let Some(anchor) = self.anchor {
            let far = |a: i32, b: i32| a.abs_diff(b) >= MOVED;
            if !far(anchor.0, pointer.0) && !far(anchor.1, pointer.1) {
                return if age < DOUBLE_CLICK {
                    Pointer::Stray
                } else {
                    Pointer::Resting
                };
            }
            self.anchor = None;
        }
        Pointer::Moved
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: ScreenPoint = (1000, 700);
    const THERE: ScreenPoint = (1010, 740);

    /// Milliseconds after a click at `HERE` changed the layout.
    fn clicked() -> (PointerGuard, impl Fn(u64) -> Instant) {
        let start = Instant::now();
        let guard = PointerGuard::new(Some(HERE), start);
        (guard, move |ms| start + Duration::from_millis(ms))
    }

    #[test]
    fn the_second_click_of_a_double_click_is_stray() {
        let trembling = (HERE.0 + 3, HERE.1 - 2);
        for ms in [0, 80, 249, 250, 400, 599] {
            let (mut guard, at) = clicked();
            assert_eq!(guard.judge(HERE, at(ms)), Pointer::Stray, "{ms} ms");
            assert_eq!(guard.judge(trembling, at(ms)), Pointer::Stray, "{ms} ms");
        }
        let (mut guard, at) = clicked();
        assert_eq!(guard.judge(trembling, at(600)), Pointer::Resting);
    }

    #[test]
    fn a_pointer_that_has_moved_is_free_from_then_on() {
        let (mut guard, at) = clicked();
        assert_eq!(guard.judge(THERE, at(300)), Pointer::Moved);
        // Coming back to where it all began is a move as well.
        assert_eq!(guard.judge(HERE, at(310)), Pointer::Moved);
    }

    /// While the window resizes, positions are off by however far it has moved
    /// since the message was sent.
    #[test]
    fn positions_do_not_count_while_the_window_moves() {
        let (mut guard, at) = clicked();
        assert_eq!(guard.judge(THERE, at(100)), Pointer::Stray);
        assert_eq!(guard.judge(HERE, at(300)), Pointer::Stray, "never moved");
    }

    #[test]
    fn after_a_change_by_keyboard_the_mouse_may_be_anywhere() {
        let start = Instant::now();
        let mut guard = PointerGuard::new(None, start);
        assert_eq!(guard.judge(HERE, start), Pointer::Stray);
        assert_eq!(guard.judge(HERE, start + SETTLE), Pointer::Moved);
    }
}
