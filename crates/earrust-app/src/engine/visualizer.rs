//! Feeds the bars. Captures the spectrum of the output device in use for as
//! long as it is to listen, i.e. while the bars are in sight and the user wants
//! a spectrum, and makes do with the peak values whenever there is none.

use std::f32::consts::TAU;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, sync_channel};
use std::time::{Duration, Instant};

use earrust_spectrum::analyzer::Analyzer;
use earrust_spectrum::{Config, Frame, Spectrum};

use super::bars::{BAR_COUNT, Bars, from_bands, from_peaks};
use super::bridge::Source;
use super::demo;

/// First pause before trying again to capture a device.
const FIRST_RETRY_DELAY: Duration = Duration::from_secs(2);
const MAX_RETRY_DELAY: Duration = Duration::from_secs(30);

/// A running spectrum. Dropping it stops it.
trait Feed: Send {
    fn frame(&mut self) -> Frame;
    fn is_running(&self) -> bool;
}

impl Feed for Spectrum {
    fn frame(&mut self) -> Frame {
        Spectrum::frame(self)
    }

    fn is_running(&self) -> bool {
        Spectrum::is_running(self)
    }
}

/// Starts the feed of a device; may block.
type Starter = Arc<dyn Fn(&str) -> Option<Box<dyn Feed>> + Send + Sync>;

enum State {
    /// Not capturing; tries (again) at this time.
    Idle {
        retry_at: Instant,
    },
    /// Being opened on another thread.
    Starting(Receiver<Option<Box<dyn Feed>>>),
    Live(Box<dyn Feed>),
}

pub struct Visualizer {
    start: Starter,
    /// Whether to capture anything at all.
    listens: bool,
    /// What is captured, or will be.
    device: Option<String>,
    state: State,
    retry_delay: Duration,
    bars: Bars,
}

impl Visualizer {
    /// The visualizer that belongs to a source of audio data.
    pub fn new(source: Source) -> Self {
        Self::with_starter(match source {
            Source::System | Source::SystemReadOnly => {
                Arc::new(|device| match Spectrum::start(device, config()) {
                    Ok(spectrum) => Some(Box::new(spectrum) as Box<dyn Feed>),
                    Err(error) => {
                        if cfg!(debug_assertions) {
                            eprintln!("earrust: no spectrum: {error}");
                        }
                        None
                    }
                })
            }
            Source::Demo | Source::DemoEmpty => Arc::new(|device| {
                std::thread::sleep(DEMO_START);
                Some(Box::new(DemoFeed::new(demo::is_playing(device))))
            }),
        })
    }

    fn with_starter(start: Starter) -> Self {
        Self {
            start,
            listens: true,
            device: None,
            state: State::Idle {
                retry_at: Instant::now(),
            },
            retry_delay: FIRST_RETRY_DELAY,
            bars: Bars::default(),
        }
    }

    pub fn bars(&self) -> Bars {
        self.bars
    }

    /// Follows `device` and advances the bars by `dt`. The
    /// `peaks` (left, right) stand in for a missing spectrum. Returns whether
    /// anything moved.
    pub fn step(
        &mut self,
        device: Option<&str>,
        peaks: (f32, f32),
        dt: Duration,
        now: Instant,
    ) -> bool {
        self.follow(device, now);
        match self.frame(now) {
            // Without any sound there is no frame to speak of. If the peaks
            // disagree, the capture is not getting what is being played.
            Some(frame) if frame.active => self.bars.step(&from_bands(&frame.bands), dt),
            _ => self.bars.step(&from_peaks(peaks.0, peaks.1), dt),
        }
    }

    /// Whether to capture the device that it follows. If not, what is running
    /// stops at once. Otherwise it starts with the next step.
    pub fn listen(&mut self, listens: bool, now: Instant) {
        self.listens = listens;
        if !listens {
            self.follow(None, now);
        }
    }

    /// Listens to `device` from now on, if it is to listen. Returns at once;
    /// there is something to hear a little later.
    pub fn follow(&mut self, device: Option<&str>, now: Instant) {
        let device = device.filter(|_| self.listens);
        if self.device.as_deref() != device {
            self.device = device.map(str::to_owned);
            self.retry_delay = FIRST_RETRY_DELAY;
            self.replace(State::Idle { retry_at: now });
        }
        let Some(device) = &self.device else { return };
        if matches!(self.state, State::Idle { retry_at } if now >= retry_at) {
            let (sender, receiver) = sync_channel(1);
            let (start, device) = (self.start.clone(), device.clone());
            // Whatever comes too late is dropped, and thereby stopped, there.
            let spawned = std::thread::Builder::new()
                .name("earrust-spectrum-start".into())
                .spawn(move || drop(sender.send(start(&device))));
            match spawned {
                Ok(_) => self.replace(State::Starting(receiver)),
                Err(_) => self.fail(now),
            }
        }
    }

    /// The current spectrum, if one is being captured.
    fn frame(&mut self, now: Instant) -> Option<Frame> {
        if let State::Starting(receiver) = &self.state {
            match receiver.try_recv() {
                Ok(Some(feed)) => self.replace(State::Live(feed)),
                Err(TryRecvError::Empty) => {}
                Ok(None) | Err(TryRecvError::Disconnected) => self.fail(now),
            }
        }
        let State::Live(feed) = &mut self.state else {
            return None;
        };
        if !feed.is_running() {
            self.fail(now);
            return None;
        }
        let frame = feed.frame();
        if frame.active {
            self.retry_delay = FIRST_RETRY_DELAY;
        }
        Some(frame)
    }

    fn fail(&mut self, now: Instant) {
        self.replace(State::Idle {
            retry_at: now + self.retry_delay,
        });
        self.retry_delay = (self.retry_delay * 2).min(MAX_RETRY_DELAY);
    }

    /// Stopping a capture waits for its thread, which the UI should not do.
    fn replace(&mut self, state: State) {
        if let State::Live(feed) = std::mem::replace(&mut self.state, state) {
            // If there is no thread to be had it is dropped right here.
            let _ = std::thread::Builder::new()
                .name("earrust-spectrum-stop".into())
                .spawn(move || drop(feed));
        }
    }
}

impl Drop for Visualizer {
    fn drop(&mut self) {
        self.replace(State::Idle {
            retry_at: Instant::now(),
        });
    }
}

fn config() -> Config {
    Config {
        bands: BAR_COUNT,
        ..Config::default()
    }
}

const DEMO_RATE: u32 = 48_000;
/// What a real device takes to open.
const DEMO_START: Duration = Duration::from_millis(80);

/// Runs made-up music through the real analysis.
struct DemoFeed {
    analyzer: Analyzer,
    playing: bool,
    started: Instant,
    /// Samples generated so far.
    position: u64,
    /// State of the noise generator.
    noise: u32,
    frame: Frame,
}

impl DemoFeed {
    fn new(playing: bool) -> Self {
        Self {
            analyzer: Analyzer::new(DEMO_RATE, &config()),
            playing,
            started: Instant::now(),
            position: 0,
            noise: 0x2545_f491,
            frame: Frame {
                seq: 0,
                bands: vec![0.0; BAR_COUNT],
                level: 0.0,
                active: false,
            },
        }
    }

    /// A bass drum, a hi-hat and a slowly changing chord with a melody.
    fn sample(&mut self) -> f32 {
        let time = (self.position % (u64::from(DEMO_RATE) * 64)) as f32 / DEMO_RATE as f32;
        self.position += 1;
        self.noise ^= self.noise << 13;
        self.noise ^= self.noise >> 17;
        self.noise ^= self.noise << 5;
        let noise = self.noise as f32 / u32::MAX as f32 * 2.0 - 1.0;

        let beat = (time * 2.0).fract() / 2.0;
        let drum =
            (TAU * (52.0 * beat + 3.0 * (1.0 - (-beat * 30.0).exp()))).sin() * (-beat * 11.0).exp();
        let off_beat = (time * 4.0 + 0.5).fract() / 4.0;
        let hat = noise * (-off_beat * 45.0).exp();
        let root = [110.0, 87.31, 130.81, 98.0][(time / 2.0) as usize % 4];
        let chord: f32 = [1.0, 1.5, 2.0, 2.52, 4.0, 6.0]
            .iter()
            .enumerate()
            .map(|(i, ratio)| (TAU * root * ratio * time).sin() / (1.0 + i as f32 * 0.6))
            .sum();
        let step = [8.0, 10.08, 12.0, 15.1, 12.0, 10.08][(time * 4.0) as usize % 6];
        let pluck = (time * 4.0).fract() / 4.0;
        let melody = (TAU * root * step * time).sin() * (-pluck * 9.0).exp();
        0.42 * drum + 0.10 * hat + 0.07 * chord + 0.12 * melody
    }
}

impl Feed for DemoFeed {
    fn frame(&mut self) -> Frame {
        if self.playing {
            let due = (self.started.elapsed().as_secs_f64() * f64::from(DEMO_RATE)) as u64;
            // After a pause only the most recent part matters.
            let backlog = u64::from(DEMO_RATE) / 10;
            self.position = self.position.max(due.saturating_sub(backlog));
            let samples: Vec<f32> = (self.position..due).map(|_| self.sample()).collect();
            if let Some(result) = self.analyzer.push(&samples) {
                self.frame = Frame {
                    seq: self.frame.seq + 1,
                    bands: result.bands,
                    level: result.level,
                    active: true,
                };
            }
        }
        self.frame.clone()
    }

    fn is_running(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use super::*;

    const STEP: Duration = Duration::from_millis(16);

    /// What the test and its feeds share.
    #[derive(Default)]
    struct Studio {
        started: Mutex<Vec<String>>,
        running: AtomicUsize,
        broken: AtomicBool,
        silent: AtomicBool,
    }

    struct FakeFeed(Arc<Studio>);

    impl Feed for FakeFeed {
        fn frame(&mut self) -> Frame {
            let active = !self.0.silent.load(Ordering::SeqCst);
            Frame {
                seq: 1,
                bands: vec![if active { 1.0 } else { 0.0 }; BAR_COUNT],
                level: 1.0,
                active,
            }
        }

        fn is_running(&self) -> bool {
            !self.0.broken.load(Ordering::SeqCst)
        }
    }

    impl Drop for FakeFeed {
        fn drop(&mut self) {
            self.0.running.fetch_sub(1, Ordering::SeqCst);
        }
    }

    fn visualizer(studio: &Arc<Studio>) -> Visualizer {
        let studio = studio.clone();
        Visualizer::with_starter(Arc::new(move |device| {
            studio.started.lock().unwrap().push(device.to_owned());
            if studio.broken.load(Ordering::SeqCst) {
                return None;
            }
            studio.running.fetch_add(1, Ordering::SeqCst);
            Some(Box::new(FakeFeed(studio.clone())))
        }))
    }

    /// Steps until `done`, since feeds start and stop on other threads.
    fn step_until(
        visualizer: &mut Visualizer,
        device: Option<&str>,
        now: Instant,
        done: impl Fn(&Visualizer) -> bool,
    ) {
        for _ in 0..500 {
            visualizer.step(device, (0.0, 0.0), STEP, now);
            if done(visualizer) {
                return;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        panic!("timed out");
    }

    fn is_live(visualizer: &Visualizer) -> bool {
        matches!(visualizer.state, State::Live(_))
    }

    fn wait_for_running(studio: &Studio, count: usize) {
        for _ in 0..500 {
            if studio.running.load(Ordering::SeqCst) == count {
                return;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        panic!("feeds left: {}", studio.running.load(Ordering::SeqCst));
    }

    #[test]
    fn follows_the_device_and_stops_with_the_visualizer() {
        let studio = Arc::new(Studio::default());
        let mut visualizer = visualizer(&studio);
        let now = Instant::now();
        visualizer.step(None, (0.0, 0.0), STEP, now);
        assert!(studio.started.lock().unwrap().is_empty(), "nothing to hear");

        step_until(&mut visualizer, Some("a"), now, is_live);
        visualizer.step(Some("a"), (0.0, 0.0), STEP, now);
        assert!(visualizer.bars().heights()[0] > 0.5);
        step_until(&mut visualizer, Some("b"), now, is_live);
        assert_eq!(*studio.started.lock().unwrap(), ["a", "b"]);
        wait_for_running(&studio, 1);
        drop(visualizer);
        wait_for_running(&studio, 0);
    }

    #[test]
    fn nothing_is_captured_unless_it_is_to_listen() {
        let studio = Arc::new(Studio::default());
        let mut visualizer = visualizer(&studio);
        let now = Instant::now();
        visualizer.listen(false, now);
        visualizer.follow(Some("a"), now);
        for frame in 0..600 {
            // Long enough for a retry, and with a change of the device.
            let device = if frame < 300 { "a" } else { "b" };
            visualizer.step(Some(device), (0.8, 0.0), STEP, now + STEP * frame);
        }
        let heights = *visualizer.bars().heights();
        assert!(heights[15] > 0.5 && heights[16] == 0.0, "the peaks");
        assert!(studio.started.lock().unwrap().is_empty());

        // From now on it does, and with the device of that moment.
        visualizer.listen(true, now);
        step_until(&mut visualizer, Some("b"), now, is_live);
        assert_eq!(*studio.started.lock().unwrap(), ["b"]);
        // That is over at once, without another step.
        visualizer.listen(false, now);
        wait_for_running(&studio, 0);
    }

    /// The user turns to the settings and back, or switches the spectrum off
    /// and on again.
    #[test]
    fn a_break_ends_the_capture_and_starts_it_once_afterwards() {
        let studio = Arc::new(Studio::default());
        let mut visualizer = visualizer(&studio);
        let now = Instant::now();
        step_until(&mut visualizer, Some("a"), now, is_live);
        for round in 2..5 {
            visualizer.listen(false, now);
            wait_for_running(&studio, 0);
            for _ in 0..50 {
                // Asked for again with every frame of the way back.
                visualizer.listen(true, now);
                visualizer.step(Some("a"), (0.0, 0.0), STEP, now);
            }
            step_until(&mut visualizer, Some("a"), now, is_live);
            assert_eq!(studio.started.lock().unwrap().len(), round);
            assert_eq!(studio.running.load(Ordering::SeqCst), 1);
        }
    }

    /// The break begins before the capture has.
    #[test]
    fn a_capture_that_comes_too_late_is_stopped() {
        let studio = Arc::new(Studio::default());
        let (open, opened) = sync_channel::<()>(0);
        let opened = Mutex::new(opened);
        let inner = visualizer(&studio).start.clone();
        let mut visualizer = Visualizer::with_starter(Arc::new(move |device| {
            let _ = opened.lock().unwrap().recv();
            inner(device)
        }));
        let now = Instant::now();
        visualizer.follow(Some("a"), now);
        visualizer.listen(false, now);
        open.send(()).expect("being opened");
        for _ in 0..500 {
            if !studio.started.lock().unwrap().is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(studio.started.lock().unwrap().len(), 1);
        wait_for_running(&studio, 0);
        visualizer.step(Some("a"), (0.0, 0.0), STEP, now);
        assert!(!is_live(&visualizer));
    }

    #[test]
    fn peaks_stand_in_until_there_is_a_spectrum() {
        let studio = Arc::new(Studio::default());
        studio.broken.store(true, Ordering::SeqCst);
        let mut visualizer = visualizer(&studio);
        let now = Instant::now();
        let is_waiting = |v: &Visualizer| matches!(v.state, State::Idle { .. });
        step_until(&mut visualizer, Some("a"), now, is_waiting);
        for _ in 0..10 {
            visualizer.step(Some("a"), (0.8, 0.0), STEP, now);
        }
        let heights = *visualizer.bars().heights();
        assert!(heights[15] > 0.5 && heights[16] == 0.0);
        assert_eq!(studio.started.lock().unwrap().len(), 1, "not all the time");

        // Later it works after all.
        studio.broken.store(false, Ordering::SeqCst);
        step_until(&mut visualizer, Some("a"), now + FIRST_RETRY_DELAY, is_live);
        // And then the capture ends on its own.
        studio.broken.store(true, Ordering::SeqCst);
        visualizer.step(Some("a"), (0.0, 0.0), STEP, now + FIRST_RETRY_DELAY);
        assert!(is_waiting(&visualizer));
        wait_for_running(&studio, 0);
    }

    #[test]
    fn peaks_win_over_a_capture_that_hears_nothing() {
        let studio = Arc::new(Studio::default());
        studio.silent.store(true, Ordering::SeqCst);
        let mut visualizer = visualizer(&studio);
        let now = Instant::now();
        step_until(&mut visualizer, Some("a"), now, is_live);
        assert!(
            !visualizer.step(Some("a"), (0.0, 0.0), STEP, now),
            "at rest"
        );
        assert!(visualizer.step(Some("a"), (0.5, 0.5), STEP, now));
    }

    #[test]
    fn the_demo_plays_only_where_apps_do() {
        let mut silent = DemoFeed::new(false);
        assert!(!silent.frame().active);
        let mut playing = DemoFeed::new(true);
        let loudest = (0..DEMO_RATE)
            .map(|_| playing.sample().abs())
            .fold(0.0, f32::max);
        assert!((0.3..1.0).contains(&loudest), "{loudest}");
    }
}
