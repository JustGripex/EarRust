//! How long the graphics device is kept while no window needs it. It holds on
//! to 40 MB of committed memory and up to thirty threads.

use std::time::{Duration, Instant};

/// After closing. Within this, opening again takes 20 ms.
///
/// Without a device it takes 140 ms, but somebody who comes back with the
/// mouse does not notice: the device is ready again 160 ms after the pointer
/// has reached the icon. What is left is a click right where the last one was,
/// and the keyboard. Those follow soon if they do at all.
const AFTER_CLOSING: Duration = Duration::from_secs(8);

/// After getting ready for a click that did not come. Long enough to read the
/// tooltip first; a later click starts anew when the button goes down.
const AFTER_PREPARING: Duration = Duration::from_secs(5);

/// The time that is left for a device without a window.
#[derive(Default)]
pub(super) struct Grace {
    until: Option<Instant>,
}

impl Grace {
    /// The device is not needed right now. Never shortens what was granted
    /// before: the pointer may pass over the icon just after closing.
    pub fn grant(&mut self, was_shown: bool, now: Instant) {
        let length = if was_shown {
            AFTER_CLOSING
        } else {
            AFTER_PREPARING
        };
        let until = now + length;
        self.until = Some(self.until.map_or(until, |granted| granted.max(until)));
    }

    /// How long to wait before releasing the device; `None` without one.
    pub fn left(&self, now: Instant) -> Option<Duration> {
        self.until.map(|it| it.saturating_duration_since(now))
    }

    /// The device is about to be released.
    pub fn end(&mut self) {
        self.until = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seconds(count: u64) -> Duration {
        Duration::from_secs(count)
    }

    #[test]
    fn nothing_is_waited_for_without_a_device() {
        let t = Instant::now();
        let mut grace = Grace::default();
        assert_eq!(grace.left(t), None);
        grace.grant(true, t);
        grace.end();
        assert_eq!(grace.left(t), None);
    }

    #[test]
    fn a_device_nobody_has_used_goes_sooner() {
        let t = Instant::now();
        let left = |was_shown| {
            let mut grace = Grace::default();
            grace.grant(was_shown, t);
            grace.left(t).expect("granted")
        };
        assert_eq!(left(true), AFTER_CLOSING);
        assert_eq!(left(false), AFTER_PREPARING);
        assert!(left(false) < left(true));
    }

    #[test]
    fn hovering_after_closing_only_ever_adds_time() {
        let t = Instant::now();
        let mut grace = Grace::default();
        grace.grant(true, t);
        grace.grant(false, t + seconds(1));
        assert_eq!(grace.left(t), Some(AFTER_CLOSING));
        grace.grant(false, t + seconds(6));
        assert_eq!(grace.left(t + seconds(6)), Some(AFTER_PREPARING));
    }

    #[test]
    fn a_late_look_finds_no_time_left() {
        let t = Instant::now();
        let mut grace = Grace::default();
        grace.grant(false, t);
        assert_eq!(grace.left(t + seconds(60)), Some(Duration::ZERO));
    }
}
