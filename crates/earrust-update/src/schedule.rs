//! When the next automatic check is due. No timer of its own: the program
//! waits for as long as [`Schedule::wait`] says and then checks.

use std::time::{Duration, Instant, SystemTime};

/// Leaves the first minutes after a start, often a sign-in, to other programs.
const START_DELAY: Duration = Duration::from_secs(3 * 60);
const INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);
/// Between attempts while the server cannot be reached.
const OFFLINE_RETRY: Duration = Duration::from_secs(60 * 60);

/// Keeps automatic checks a day apart, across restarts as long as the program
/// stores the time of the last one.
///
/// After every [`Updater::check`](crate::Updater::check), automatic or not,
/// the program calls one of two methods:
///
/// - [`Schedule::unreachable`] for [`Error::Network`](crate::Error::Network).
///   There is no new time to store.
/// - [`Schedule::checked`] for everything else, other errors included: the
///   server was asked. The time passed to it is the one to store.
#[derive(Clone, Debug)]
pub struct Schedule {
    last_check: Option<SystemTime>,
    not_before: Instant,
}

impl Schedule {
    pub fn new(started: Instant, last_check: Option<SystemTime>) -> Self {
        Self {
            last_check,
            not_before: later(started, START_DELAY),
        }
    }

    /// The server answered, with whatever result. The next check is due in a
    /// day, or later if `retry_after`, the value from
    /// [`Error::RateLimited`](crate::Error::RateLimited), asks for it.
    pub fn checked(&mut self, now: Instant, time: SystemTime, retry_after: Option<Duration>) {
        self.last_check = Some(time);
        self.not_before = later(now, retry_after.unwrap_or_default());
    }

    /// The server was not reached. This does not count as a check: the next
    /// attempt is due in an hour, unless there was a reason to wait longer.
    pub fn unreachable(&mut self, now: Instant) {
        self.not_before = self.not_before.max(later(now, OFFLINE_RETRY));
    }

    /// How long until the next automatic check; zero means now.
    pub fn wait(&self, now: Instant, time: SystemTime) -> Duration {
        let interval =
            self.last_check
                .map_or(Duration::ZERO, |last| match time.duration_since(last) {
                    Ok(age) => INTERVAL.saturating_sub(age),
                    // The clock was set back. A small step only makes the wait a
                    // little longer; after a large one the old time is worthless.
                    Err(ahead) if ahead.duration() <= INTERVAL => INTERVAL + ahead.duration(),
                    Err(_) => Duration::ZERO,
                });
        interval.max(self.not_before.saturating_duration_since(now))
    }
}

fn later(instant: Instant, by: Duration) -> Instant {
    instant.checked_add(by).unwrap_or(instant)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: Duration = Duration::from_secs(60);
    const HOUR: Duration = Duration::from_secs(60 * 60);

    /// Both clocks, advanced together.
    #[derive(Clone, Copy)]
    struct Clock(Instant, SystemTime);

    impl Clock {
        fn new() -> Self {
            let time = SystemTime::UNIX_EPOCH + Duration::from_secs(1_798_000_000);
            Self(Instant::now(), time)
        }

        fn after(self, time: Duration) -> Self {
            Self(self.0 + time, self.1 + time)
        }
    }

    fn wait(schedule: &Schedule, clock: Clock) -> Duration {
        schedule.wait(clock.0, clock.1)
    }

    #[test]
    fn the_first_check_comes_a_few_minutes_after_the_start() {
        let clock = Clock::new();
        let schedule = Schedule::new(clock.0, None);
        assert_eq!(wait(&schedule, clock), START_DELAY);
        assert_eq!(wait(&schedule, clock.after(MINUTE)), START_DELAY - MINUTE);
        assert_eq!(wait(&schedule, clock.after(START_DELAY)), Duration::ZERO);
    }

    #[test]
    fn checks_are_a_day_apart() {
        let clock = Clock::new();
        let mut schedule = Schedule::new(clock.0, None);
        schedule.checked(clock.0, clock.1, None);
        assert_eq!(wait(&schedule, clock), INTERVAL);
        assert_eq!(wait(&schedule, clock.after(HOUR)), INTERVAL - HOUR);
        assert_eq!(wait(&schedule, clock.after(INTERVAL)), Duration::ZERO);
    }

    #[test]
    fn a_restart_does_not_bring_the_next_check_forward() {
        let clock = Clock::new();
        let hours_ago = |hours| Schedule::new(clock.0, Some(clock.1 - hours * HOUR));
        assert_eq!(wait(&hours_ago(1), clock), 23 * HOUR);
        assert_eq!(wait(&hours_ago(24), clock), START_DELAY);
        assert_eq!(wait(&hours_ago(1000), clock), START_DELAY);
    }

    #[test]
    fn a_rate_limit_can_only_make_it_longer() {
        let clock = Clock::new();
        let mut schedule = Schedule::new(clock.0, None);
        schedule.checked(clock.0, clock.1, Some(MINUTE));
        assert_eq!(wait(&schedule, clock), INTERVAL);
        schedule.checked(clock.0, clock.1, Some(48 * HOUR));
        assert_eq!(wait(&schedule, clock), 48 * HOUR);
        schedule.checked(clock.0, clock.1, Some(Duration::MAX));
        assert_eq!(wait(&schedule, clock), INTERVAL);
    }

    #[test]
    fn while_offline_there_is_an_attempt_every_hour() {
        let mut clock = Clock::new();
        // The last answer came days ago, or never.
        for last_check in [None, Some(clock.1 - 3 * INTERVAL)] {
            let mut schedule = Schedule::new(clock.0, last_check);
            clock = clock.after(START_DELAY);
            for _ in 0..30 {
                assert_eq!(wait(&schedule, clock), Duration::ZERO);
                schedule.unreachable(clock.0);
                assert_eq!(wait(&schedule, clock), HOUR);
                clock = clock.after(HOUR);
            }
            // Back online: once a day again.
            schedule.checked(clock.0, clock.1, None);
            assert_eq!(wait(&schedule, clock), INTERVAL);
            assert_eq!(wait(&schedule, clock.after(HOUR)), INTERVAL - HOUR);
        }
    }

    #[test]
    fn a_restart_while_offline_does_not_cost_a_day() {
        let clock = Clock::new();
        let stored = Some(clock.1 - 2 * INTERVAL);
        let mut schedule = Schedule::new(clock.0, stored);
        schedule.unreachable(clock.0);
        // Nothing new was stored, so the new process starts from the same time.
        let clock = clock.after(MINUTE);
        let mut schedule = Schedule::new(clock.0, stored);
        assert_eq!(wait(&schedule, clock), START_DELAY);
        schedule.unreachable(clock.0);
        assert_eq!(wait(&schedule, clock), HOUR);
    }

    #[test]
    fn being_offline_never_brings_a_check_forward() {
        let clock = Clock::new();
        let mut schedule = Schedule::new(clock.0, None);
        schedule.checked(clock.0, clock.1, Some(48 * HOUR));
        let clock = clock.after(HOUR);
        schedule.unreachable(clock.0);
        assert_eq!(wait(&schedule, clock), 47 * HOUR);

        let mut schedule = Schedule::new(clock.0, None);
        schedule.checked(clock.0, clock.1, None);
        schedule.unreachable(clock.0);
        assert_eq!(wait(&schedule, clock), INTERVAL);
    }

    #[test]
    fn a_clock_set_back_does_not_block_for_ever() {
        let clock = Clock::new();
        let ahead = |by| Schedule::new(clock.0, Some(clock.1 + by));
        assert_eq!(wait(&ahead(MINUTE), clock), INTERVAL + MINUTE);
        assert_eq!(wait(&ahead(1000 * INTERVAL), clock), START_DELAY);
    }
}
