//! When the meters take their next step.

use std::time::{Duration, Instant};

use crate::flyout::nap::TIMER_SLACK;

/// Meters do not get smoother above this rate, only more expensive.
const INTERVAL: Duration = Duration::from_millis(15);
/// Without animations they only keep up to date, and in silence there is
/// nothing to see. Short enough for the first sound to show up right away.
const CALM_INTERVAL: Duration = Duration::from_millis(50);
/// A slow pulse needs no more than this.
const PULSE_INTERVAL: Duration = Duration::from_millis(33);
/// Pauses shorter than this are part of the music.
const SILENCE: Duration = Duration::from_secs(1);

pub(super) struct MeterClock {
    last_step: Option<Instant>,
    /// When a meter moved last.
    last_moved: Instant,
    /// Whether a dot pulses, which goes on without any sound.
    pulsing: bool,
}

impl MeterClock {
    pub(super) fn new(now: Instant) -> Self {
        Self {
            last_step: None,
            last_moved: now,
            pulsing: false,
        }
    }

    /// The time to advance the meters by if a step is due.
    pub(super) fn due(&self, reduce_motion: bool, now: Instant) -> Option<Duration> {
        let interval = self.interval(reduce_motion, now);
        let elapsed = self
            .last_step
            .map_or(interval, |last| now.saturating_duration_since(last));
        // Whenever a nap ends is a good time in silence. Waiting for the exact
        // one would mean to follow the display until then.
        let early = if self.is_silent(now) && interval == CALM_INTERVAL {
            TIMER_SLACK
        } else {
            Duration::ZERO
        };
        (elapsed + early >= interval).then_some(elapsed)
    }

    /// How long the next step can wait.
    pub(super) fn until_step(&self, reduce_motion: bool, now: Instant) -> Duration {
        self.last_step.map_or(Duration::ZERO, |last| {
            (last + self.interval(reduce_motion, now)).saturating_duration_since(now)
        })
    }

    fn interval(&self, reduce_motion: bool, now: Instant) -> Duration {
        let is_silent = self.is_silent(now);
        if reduce_motion || (is_silent && !self.pulsing) {
            CALM_INTERVAL
        } else if is_silent {
            PULSE_INTERVAL
        } else {
            INTERVAL
        }
    }

    fn is_silent(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.last_moved) >= SILENCE
    }

    pub(super) fn set_pulsing(&mut self, pulsing: bool) {
        self.pulsing = pulsing;
    }

    pub(super) fn stepped(&mut self, moved: bool, now: Instant) {
        self.last_step = Some(now);
        if moved {
            self.last_moved = now;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flyout::nap::nap;

    #[test]
    fn steps_come_at_the_pace_of_what_there_is_to_see() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut clock = MeterClock::new(start);
        assert!(clock.due(false, start).is_some(), "the first one at once");
        clock.stepped(true, start);
        assert_eq!(clock.due(false, at(14)), None);
        assert_eq!(clock.due(false, at(16)), Some(Duration::from_millis(16)));
        assert_eq!(clock.due(true, at(49)), None, "fewer without animations");
        assert!(clock.due(true, at(50)).is_some());
    }

    #[test]
    fn silence_slows_them_down_until_something_moves() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut clock = MeterClock::new(start);
        clock.stepped(false, at(980));
        assert!(clock.due(false, at(996)).is_some(), "only a pause so far");
        assert_eq!(clock.due(false, at(1010)), None);
        assert!(clock.due(false, at(1030)).is_some());
        clock.stepped(true, at(1030));
        assert!(clock.due(false, at(1045)).is_some());
    }

    #[test]
    fn a_pulsing_dot_goes_on_smoothly_in_silence() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut clock = MeterClock::new(start);
        clock.set_pulsing(true);
        clock.stepped(false, at(2000));
        assert_eq!(clock.due(false, at(2032)), None);
        assert!(clock.due(false, at(2033)).is_some());
        assert_eq!(
            clock.due(true, at(2033)),
            None,
            "it rests without animations"
        );
        clock.set_pulsing(false);
        assert_eq!(clock.due(false, at(2033)), None);
    }

    #[test]
    fn a_step_is_due_when_it_cannot_wait_any_longer() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut clock = MeterClock::new(start);
        assert_eq!(clock.until_step(false, start), Duration::ZERO);
        // With sound, and long after the last one.
        for step in [0, 5000] {
            clock.stepped(false, at(step));
            for (pulsing, reduce_motion) in
                [(false, false), (true, false), (false, true), (true, true)]
            {
                clock.set_pulsing(pulsing);
                for now in (step..step + 60).map(at) {
                    let left = clock.until_step(reduce_motion, now);
                    assert!(clock.due(reduce_motion, now + left).is_some());
                    assert!(!left.is_zero() || clock.due(reduce_motion, now).is_some());
                }
            }
        }
    }

    #[test]
    fn a_nap_in_silence_ends_with_a_step() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut clock = MeterClock::new(start);
        clock.stepped(false, at(5000));
        let nap = nap(clock.until_step(false, at(5000))).expect("long enough");
        assert!(clock.due(false, at(5000) + nap).is_some());
        assert_eq!(clock.due(false, at(5020)), None);
        // What can be seen keeps its pace.
        clock.set_pulsing(true);
        assert_eq!(clock.due(false, at(5032)), None);
        assert!(clock.due(false, at(5033)).is_some());
    }
}
