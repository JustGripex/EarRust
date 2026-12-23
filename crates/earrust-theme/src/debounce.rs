//! Pure debounce and dedupe logic; the clock is always passed in.

use std::time::{Duration, Instant};

/// Timing of the watcher.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Timing {
    /// Silence required after the last signal before re-reading.
    pub quiet: Duration,
    /// Upper bound on the delay while signals keep arriving.
    pub max_wait: Duration,
    /// Delay of the single follow-up read after a burst. It catches values
    /// that Windows recomputes after it has already sent the notifications.
    pub settle: Duration,
}

impl Timing {
    pub(crate) const DEFAULT: Timing = Timing {
        quiet: Duration::from_millis(120),
        max_wait: Duration::from_millis(600),
        settle: Duration::from_millis(1000),
    };
}

/// Turns bursts of change signals into a few re-reads.
#[derive(Debug)]
pub(crate) struct Debouncer {
    timing: Timing,
    /// First and latest signal of the burst in progress.
    burst: Option<(Instant, Instant)>,
    follow_up: Option<Instant>,
}

impl Debouncer {
    pub(crate) fn new(timing: Timing) -> Self {
        Self { timing, burst: None, follow_up: None }
    }

    /// Records a change signal.
    pub(crate) fn signal(&mut self, now: Instant) {
        let first = self.burst.map_or(now, |(first, _)| first);
        self.burst = Some((first, now));
    }

    /// When the next read is due; `None` while idle.
    pub(crate) fn deadline(&self) -> Option<Instant> {
        match self.burst {
            Some((first, last)) => Some((last + self.timing.quiet).min(first + self.timing.max_wait)),
            None => self.follow_up,
        }
    }

    /// Returns `true` when a read is due at `now`, and consumes it.
    pub(crate) fn take_due(&mut self, now: Instant) -> bool {
        if self.deadline().is_none_or(|deadline| now < deadline) {
            return false;
        }
        // Only a burst schedules a follow-up, so the chain always ends.
        self.follow_up = self.burst.take().map(|_| now + self.timing.settle);
        true
    }
}

/// Remembers the last delivered value and lets only real changes through.
#[derive(Debug)]
pub(crate) struct ChangeFilter<T> {
    last: T,
}

impl<T: Clone + PartialEq> ChangeFilter<T> {
    pub(crate) fn new(baseline: T) -> Self {
        Self { last: baseline }
    }

    /// Returns `value` when it differs from the last accepted one.
    pub(crate) fn accept(&mut self, value: T) -> Option<T> {
        if value == self.last {
            return None;
        }
        self.last = value.clone();
        Some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: Timing = Timing::DEFAULT;

    fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    /// Runs the debouncer over signal times (in ms) and returns the read times.
    fn reads(signals: &[u64]) -> Vec<u64> {
        let start = Instant::now();
        let mut debouncer = Debouncer::new(T);
        let mut signals = signals.iter().copied().peekable();
        let mut reads = Vec::new();
        for t in 0..20_000 {
            while signals.next_if_eq(&t).is_some() {
                debouncer.signal(start + ms(t));
            }
            if debouncer.take_due(start + ms(t)) {
                reads.push(t);
            }
        }
        assert_eq!(debouncer.deadline(), None, "must return to idle");
        reads
    }

    #[test]
    fn idle_never_reads() {
        assert!(reads(&[]).is_empty());
    }

    #[test]
    fn single_signal_reads_once_plus_follow_up() {
        assert_eq!(reads(&[0]), [120, 1120]);
    }

    #[test]
    fn burst_collapses_into_one_read() {
        assert_eq!(reads(&[0, 5, 5, 40, 100, 180]), [300, 1300]);
    }

    #[test]
    fn endless_signals_cannot_starve_the_read() {
        let signals: Vec<u64> = (0..1200).step_by(50).collect();
        // One read per `max_wait`, then the tail of the burst and its follow-up.
        assert_eq!(reads(&signals), [600, 1250, 2250]);
    }

    #[test]
    fn new_burst_replaces_the_follow_up() {
        // The signal at 1100 supersedes the follow-up due at 1120.
        assert_eq!(reads(&[0, 1100]), [120, 1220, 2220]);
    }

    #[test]
    fn not_due_before_the_deadline() {
        let now = Instant::now();
        let mut debouncer = Debouncer::new(T);
        debouncer.signal(now);
        assert_eq!(debouncer.deadline(), Some(now + T.quiet));
        assert!(!debouncer.take_due(now + T.quiet - ms(1)));
        assert!(debouncer.take_due(now + T.quiet));
        assert!(!debouncer.take_due(now + T.quiet));
    }

    #[test]
    fn filter_passes_only_changes() {
        let mut filter = ChangeFilter::new(1);
        assert_eq!(filter.accept(1), None);
        assert_eq!(filter.accept(2), Some(2));
        assert_eq!(filter.accept(2), None);
        assert_eq!(filter.accept(1), Some(1));
    }
}
