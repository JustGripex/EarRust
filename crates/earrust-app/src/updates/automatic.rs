//! When to check without being asked. The [`Schedule`] knows how far apart the
//! checks are; this adds what else has to be considered at the moment.
//!
//! [`Schedule`]: earrust_update::Schedule

use std::time::Duration;

/// Longest wait in one go. The clock may be changed meanwhile, and a computer
/// that slept is not that much closer to the end of a timer.
const LONGEST_NAP: Duration = Duration::from_secs(60 * 60);
/// Until the next look at whether the flyout has been closed.
const WHILE_OPEN: Duration = Duration::from_secs(30);

/// What to do about the next automatic check.
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Check,
    Wait(Duration),
    /// Until something else happens: the switch is turned on, a job is done.
    Rest,
}

pub struct Circumstances {
    /// The user's setting.
    pub wanted: bool,
    /// Nothing that is going on is in the way.
    pub possible: bool,
    pub flyout_closed: bool,
    /// How long until it is time; zero means now.
    pub due_in: Duration,
}

impl Circumstances {
    pub fn next_step(&self) -> Step {
        if !self.wanted || !self.possible {
            Step::Rest
        } else if !self.due_in.is_zero() {
            Step::Wait(self.due_in.min(LONGEST_NAP))
        } else if !self.flyout_closed {
            Step::Wait(WHILE_OPEN)
        } else {
            Step::Check
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Instant, UNIX_EPOCH};

    use earrust_update::Schedule;

    use super::*;

    const HOUR: Duration = Duration::from_secs(60 * 60);
    const DUE: Circumstances = Circumstances {
        wanted: true,
        possible: true,
        flyout_closed: true,
        due_in: Duration::ZERO,
    };

    #[test]
    fn a_check_needs_everything_to_be_right() {
        assert_eq!(DUE.next_step(), Step::Check);
        let off = Circumstances {
            wanted: false,
            ..DUE
        };
        assert_eq!(off.next_step(), Step::Rest);
        let busy = Circumstances {
            possible: false,
            ..DUE
        };
        assert_eq!(busy.next_step(), Step::Rest);
        let open = Circumstances {
            flyout_closed: false,
            ..DUE
        };
        assert_eq!(open.next_step(), Step::Wait(WHILE_OPEN));
    }

    #[test]
    fn a_long_wait_is_cut_into_pieces() {
        for (due_in, nap) in [
            (Duration::from_nanos(1), Duration::from_nanos(1)),
            (HOUR, HOUR),
            (24 * HOUR, HOUR),
            (Duration::MAX, HOUR),
        ] {
            // Whether the flyout is open only matters once it is time.
            for flyout_closed in [true, false] {
                let circumstances = Circumstances {
                    flyout_closed,
                    due_in,
                    ..DUE
                };
                assert_eq!(circumstances.next_step(), Step::Wait(nap));
            }
        }
    }

    /// A check that came due while the switch was off or the computer asleep
    /// is made up for once, not once for every day that was missed.
    #[test]
    fn a_missed_check_is_made_up_for_once() {
        let (start, time) = (Instant::now(), UNIX_EPOCH + 500_000 * HOUR);
        let mut schedule = Schedule::new(start, Some(time));
        let step = |schedule: &Schedule, hours: u32| {
            let due_in = schedule.wait(start + hours * HOUR, time + hours * HOUR);
            Circumstances { due_in, ..DUE }.next_step()
        };
        assert_eq!(step(&schedule, 1), Step::Wait(HOUR));
        assert_eq!(step(&schedule, 100), Step::Check);
        schedule.checked(start + 100 * HOUR, time + 100 * HOUR, None);
        assert_eq!(step(&schedule, 100), Step::Wait(HOUR));
        assert_eq!(step(&schedule, 123), Step::Wait(HOUR));
        assert_eq!(step(&schedule, 124), Step::Check);
    }
}
