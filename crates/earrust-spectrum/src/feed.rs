//! Hand-over from the capture thread to the UI: decides when audio counts as
//! playing and publishes the latest frame.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::analyzer::Analyzer;
use crate::{Config, Frame, MAX_BANDS};

/// Long enough to bridge scheduling hiccups between 10 ms packets, short
/// enough that the bars drop as soon as the music stops.
const SILENCE_AFTER: Duration = Duration::from_millis(120);
/// -100 dBFS, below anything the analyzer can show.
const SIGNAL_THRESHOLD: f32 = 1e-5;

/// Fixed size, so that neither side allocates while holding the lock.
#[derive(Clone, Copy)]
struct Latest {
    seq: u64,
    bands: [f32; MAX_BANDS],
    level: f32,
    active: bool,
}

pub(crate) struct Shared {
    latest: Mutex<Latest>,
    running: AtomicBool,
    band_count: usize,
}

impl Shared {
    pub(crate) fn new(config: &Config) -> Arc<Self> {
        Arc::new(Self {
            latest: Mutex::new(Latest { seq: 0, bands: [0.0; MAX_BANDS], level: 0.0, active: false }),
            running: AtomicBool::new(true),
            band_count: config.band_count(),
        })
    }

    pub(crate) fn frame(&self) -> Frame {
        let latest = *self.latest.lock().unwrap_or_else(PoisonError::into_inner);
        Frame {
            seq: latest.seq,
            bands: latest.bands[..self.band_count].to_vec(),
            level: latest.level,
            active: latest.active,
        }
    }

    pub(crate) fn is_running(&self) -> bool {
        self.running.load(Ordering::Acquire)
    }

    fn publish(&self, bands: &[f32], level: f32, active: bool) {
        let mut all = [0.0; MAX_BANDS];
        for (slot, value) in all.iter_mut().zip(bands) {
            *slot = *value;
        }
        let mut latest = self.latest.lock().unwrap_or_else(PoisonError::into_inner);
        *latest = Latest { seq: latest.seq + 1, bands: all, level, active };
    }
}

/// The capture thread's end. Dropping it, on any way out of the thread, leaves
/// an inactive zero frame behind and marks the spectrum as stopped.
pub(crate) struct Feed {
    shared: Arc<Shared>,
    analyzer: Analyzer,
    /// When a signal was last heard; `None` while nothing is playing.
    last_signal: Option<Instant>,
}

impl Feed {
    pub(crate) fn new(shared: Arc<Shared>, analyzer: Analyzer) -> Self {
        Self { shared, analyzer, last_signal: None }
    }

    /// Takes captured samples. An app may hold a stream open and render digital
    /// silence, so silent samples do not count as playing.
    pub(crate) fn samples(&mut self, mono: &[f32], now: Instant) {
        if mono.iter().any(|sample| sample.abs() > SIGNAL_THRESHOLD) {
            self.last_signal = Some(now);
        }
        if self.last_signal.is_some()
            && let Some(result) = self.analyzer.push(mono)
        {
            self.shared.publish(&result.bands, result.level, true);
        }
    }

    /// Switches to the inactive zero frame once the signal has been gone long
    /// enough. Returns the time until the next check is due, or `None` while
    /// inactive.
    pub(crate) fn check_silence(&mut self, now: Instant) -> Option<Duration> {
        let quiet = now.saturating_duration_since(self.last_signal?);
        if quiet < SILENCE_AFTER {
            return Some(SILENCE_AFTER - quiet);
        }
        self.last_signal = None;
        // The next sound must not be analysed together with leftovers.
        self.analyzer.reset();
        self.shared.publish(&[], 0.0, false);
        None
    }
}

impl Drop for Feed {
    fn drop(&mut self) {
        self.shared.publish(&[], 0.0, false);
        self.shared.running.store(false, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PACKET: usize = 480;

    fn feed() -> (Arc<Shared>, Feed) {
        let config = Config { bands: 8, ..Config::default() };
        let shared = Shared::new(&config);
        (shared.clone(), Feed::new(shared, Analyzer::new(48_000, &config)))
    }

    fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    fn tone() -> Vec<f32> {
        (0..PACKET).map(|i| (i as f32 * std::f32::consts::TAU / 48.0).sin() * 0.5).collect()
    }

    fn assert_quiet(frame: &Frame) {
        assert!(!frame.active);
        assert_eq!((frame.level, frame.bands.as_slice()), (0.0, [0.0; 8].as_slice()));
    }

    #[test]
    fn frames_appear_and_seq_counts_blocks() {
        let (shared, mut feed) = feed();
        let now = Instant::now();
        assert_quiet(&shared.frame());
        assert_eq!(shared.frame().seq, 0);

        feed.samples(&tone(), now);
        assert_eq!(shared.frame().seq, 0);
        feed.samples(&tone(), now + ms(10));
        let frame = shared.frame();
        assert!(frame.active && frame.seq == 1 && frame.level > 0.0);
        assert_eq!(shared.frame(), frame);
    }

    #[test]
    fn missing_packets_become_silence_once() {
        let (shared, mut feed) = feed();
        let now = Instant::now();
        feed.samples(&tone(), now);
        feed.samples(&tone(), now);
        assert_eq!(feed.check_silence(now + ms(100)), Some(ms(20)));
        assert!(shared.frame().active);

        assert_eq!(feed.check_silence(now + ms(120)), None);
        let quiet = shared.frame();
        assert_quiet(&quiet);
        assert_eq!(feed.check_silence(now + ms(500)), None);
        assert_eq!(shared.frame().seq, quiet.seq);
    }

    #[test]
    fn digital_silence_counts_as_nothing_playing() {
        let (shared, mut feed) = feed();
        let now = Instant::now();
        for i in 0..10 {
            feed.samples(&[0.0; PACKET], now + ms(i * 10));
        }
        assert_eq!(shared.frame().seq, 0);

        feed.samples(&tone(), now + ms(100));
        for i in 11..30 {
            feed.samples(&[0.0; PACKET], now + ms(i * 10));
            feed.check_silence(now + ms(i * 10));
        }
        assert_quiet(&shared.frame());
    }

    #[test]
    fn ending_leaves_a_stopped_zero_frame() {
        let (shared, mut feed) = feed();
        let now = Instant::now();
        feed.samples(&tone(), now);
        feed.samples(&tone(), now);
        let seq = shared.frame().seq;
        assert!(shared.is_running());
        drop(feed);
        assert!(!shared.is_running());
        assert_quiet(&shared.frame());
        assert!(shared.frame().seq > seq);
    }
}
