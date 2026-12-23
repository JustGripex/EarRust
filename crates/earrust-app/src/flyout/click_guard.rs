//! Tells whether a click on the tray icon should open or close the flyout.
//!
//! Pressing the icon takes the focus away from the flyout, which closes it.
//! By the time the click is complete the flyout is gone, and naively toggling
//! would open it again. What counts is the state at the press.

use std::time::{Duration, Instant};

/// The shell reports the press separately from the change of focus, in no
/// particular order. Losing the focus this shortly before belongs to the press.
const SAME_PRESS: Duration = Duration::from_millis(300);

/// A press older than this was released somewhere else.
const PRESS_LIFETIME: Duration = Duration::from_secs(3);

#[derive(Default)]
pub struct ClickGuard {
    focus_lost: Option<Instant>,
    /// When the button went down, and whether the flyout was open then.
    pressed: Option<(Instant, bool)>,
}

impl ClickGuard {
    pub fn focus_lost(&mut self, now: Instant) {
        self.focus_lost = Some(now);
    }

    /// The button went down on the icon.
    pub fn press(&mut self, is_open: bool, now: Instant) {
        self.pressed = Some((now, self.was_open(is_open, now)));
    }

    /// The click is complete; returns whether the flyout should be open now.
    pub fn click(&mut self, is_open: bool, now: Instant) -> bool {
        let was_open = self
            .pressed
            .take()
            .filter(|(at, _)| now.saturating_duration_since(*at) < PRESS_LIFETIME)
            .map_or_else(|| self.was_open(is_open, now), |(_, was_open)| was_open);
        self.focus_lost = None;
        !was_open
    }

    fn was_open(&self, is_open: bool, now: Instant) -> bool {
        is_open
            || self
                .focus_lost
                .is_some_and(|lost| now.saturating_duration_since(lost) < SAME_PRESS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(start: Instant, ms: u64) -> Instant {
        start + Duration::from_millis(ms)
    }

    #[test]
    fn a_click_closes_what_it_took_the_focus_from() {
        let t = Instant::now();
        // Focus change first, then the press; released much later.
        let mut guard = ClickGuard::default();
        guard.focus_lost(t);
        guard.press(false, at(t, 5));
        assert!(!guard.click(false, at(t, 2000)));
        // Press first, then the focus change.
        guard.press(true, at(t, 5000));
        guard.focus_lost(at(t, 5010));
        assert!(!guard.click(false, at(t, 5100)));
        // The next click opens again.
        guard.press(false, at(t, 5400));
        assert!(guard.click(false, at(t, 5500)));
    }

    #[test]
    fn a_click_after_dismissing_it_elsewhere_opens() {
        let t = Instant::now();
        let mut guard = ClickGuard::default();
        guard.focus_lost(t);
        guard.press(false, at(t, 400));
        assert!(guard.click(false, at(t, 450)));
    }

    #[test]
    fn a_press_released_elsewhere_is_forgotten() {
        let t = Instant::now();
        let mut guard = ClickGuard::default();
        guard.press(true, t);
        guard.focus_lost(t);
        // Much later the icon is activated by keyboard.
        assert!(guard.click(false, at(t, 10_000)));
    }

    #[test]
    fn works_without_a_reported_press() {
        let t = Instant::now();
        let mut guard = ClickGuard::default();
        assert!(guard.click(false, t));
        assert!(!guard.click(true, at(t, 1000)));
        guard.focus_lost(at(t, 2000));
        assert!(!guard.click(false, at(t, 2090)));
        assert!(guard.click(false, at(t, 2200)));
    }
}
