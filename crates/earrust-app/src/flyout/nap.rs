//! When the flyout's loop sleeps instead of following the display, which asks
//! for an answer with every single refresh.

use std::time::Duration;

/// Timers come up to this much late: they go with the system clock, which
/// ticks 64 times a second.
pub(super) const TIMER_SLACK: Duration = Duration::from_millis(16);

/// Below this the display is there about as soon.
const WORTH_IT: Duration = Duration::from_millis(10);

/// How long to sleep when nothing is due for `pause`. It ends early enough for
/// a late timer; the display takes care of what is left. So nothing comes later
/// than without the nap.
pub(super) fn nap(pause: Duration) -> Option<Duration> {
    (pause.checked_sub(TIMER_SLACK)).filter(|nap| *nap >= WORTH_IT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_pauses_are_left_to_the_display() {
        for pause in [0, 15, 16, 25] {
            assert_eq!(nap(Duration::from_millis(pause)), None);
        }
    }

    #[test]
    fn a_nap_is_over_in_time_even_if_the_timer_is_late() {
        for pause in [26, 33, 50, 1000].map(Duration::from_millis) {
            let nap = nap(pause).expect("long enough");
            assert!(nap + Duration::from_micros(15_625) <= pause);
        }
    }
}
