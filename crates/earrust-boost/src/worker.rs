//! The thread of a booster: captures in, mix out, once for every piece of
//! sound the device takes.

use std::os::windows::io::{AsRawHandle, OwnedHandle};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError, mpsc};
use std::time::Instant;

use windows::Win32::Foundation::{HANDLE, WAIT_FAILED};
use windows::Win32::System::Threading::WaitForMultipleObjects;

use crate::capture::{Capture, Opening, Packet};
use crate::mix::Mixer;
use crate::output::{ComGuard, Output};
use crate::priority::AudioPriority;
use crate::{Event, Result, Source, lineage};

/// The longest the thread sleeps. The device wakes it far more often while it
/// plays; this is for a device that has stopped doing so, so that its end is
/// noticed and the captures do not run full.
const IDLE_CHECK_MS: u32 = 100;
/// Samples of a capture that are handed to the mix at a time.
const SCRATCH_SAMPLES: usize = 2048;

/// What the owner of a booster wants from its thread.
#[derive(Default)]
pub(crate) struct Shared {
    /// The lists of sources that the thread has not seen yet, oldest first.
    wanted: Mutex<Vec<Vec<Source>>>,
    stop: AtomicBool,
}

impl Shared {
    /// Adds a list behind those the thread has not taken yet. None of them is
    /// skipped: the owner takes a process that it left out of one list and
    /// named in the next for stopped and started anew, and waits for the event
    /// that says so.
    pub(crate) fn want(&self, sources: Vec<Source>) {
        self.wanted
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(sources);
    }

    fn take(&self) -> Vec<Vec<Source>> {
        std::mem::take(&mut *self.wanted.lock().unwrap_or_else(PoisonError::into_inner))
    }

    pub(crate) fn stop(&self) {
        self.stop.store(true, Ordering::Release);
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }
}

/// Thread body: opens the device, reports the outcome through `opened`, then
/// plays until told to stop or until the stream ends by itself.
pub(crate) fn run(
    device_id: &str,
    shared: &Shared,
    wake: &OwnedHandle,
    on_event: impl Fn(Event),
    opened: mpsc::SyncSender<Result<()>>,
) {
    // The thread feeds the device a few milliseconds of sound at a time, and
    // is late for that at ordinary priority when the computer is busy. Not
    // getting the priority is no reason to give up: it then plays as well as
    // an ordinary thread can. Given back when the thread ends.
    let _priority = AudioPriority::claim();
    // Declared before every COM object, so dropped after them: they are all
    // gone before COM itself is.
    let _com = match ComGuard::new() {
        Ok(com) => com,
        Err(error) => {
            // The caller waits for this message, so it is still listening.
            let _ = opened.send(Err(error.into()));
            return;
        }
    };
    let output = match Output::open(device_id) {
        Ok(output) => output,
        Err(error) => {
            let _ = opened.send(Err(error));
            return;
        }
    };
    let mut worker = Worker::new(output, &on_event);
    let _ = opened.send(Ok(()));
    let ended = worker.play(shared, wake);
    // The stream and the captures are closed before anybody hears of the end:
    // whoever is told that nothing is played any more can rely on it.
    drop(worker);
    if ended.is_err() {
        on_event(Event::Stopped);
    }
}

/// A source that is in the mix.
struct Playing {
    pid: u32,
    capture: Capture,
    /// Whether its capture has delivered sound, and the owner was told so.
    heard: bool,
}

/// A source whose capture Windows has not delivered yet.
struct Waiting {
    pid: u32,
    /// The gain it starts with, which may change while it waits.
    gain: f32,
    opening: Opening,
}

/// Everything the thread owns while it plays.
struct Worker<'a> {
    output: Output,
    mixer: Mixer,
    playing: Vec<Playing>,
    waiting: Vec<Waiting>,
    /// Processes that are never captured, see [`lineage`].
    refused: Vec<u32>,
    /// Where the samples of a capture pass through on their way to the mix.
    scratch: Vec<f32>,
    on_event: &'a dyn Fn(Event),
}

impl<'a> Worker<'a> {
    fn new(output: Output, on_event: &'a dyn Fn(Event)) -> Self {
        let format = output.format();
        Self {
            mixer: Mixer::new(format.sample_rate, format.channels, output.period_frames()),
            output,
            playing: Vec::new(),
            waiting: Vec::new(),
            refused: lineage::own(),
            scratch: vec![0.0; SCRATCH_SAMPLES],
            on_event,
        }
    }

    /// Plays until `shared` says stop, which is `Ok`, or until the stream
    /// fails, which is the error.
    fn play(&mut self, shared: &Shared, wake: &OwnedHandle) -> windows::core::Result<()> {
        let events = [HANDLE(wake.as_raw_handle()), self.output.space_ready()];
        loop {
            // SAFETY: both handles are owned by live values for the whole call.
            if unsafe { WaitForMultipleObjects(&events, false, IDLE_CHECK_MS) } == WAIT_FAILED {
                return Err(windows::core::Error::from_thread());
            }
            // Whatever ended the wait, everything is looked at: each step
            // returns at once when it has nothing to do.
            if shared.stopped() {
                return Ok(());
            }
            for sources in passes(shared.take()) {
                self.apply(&sources);
            }
            self.finish_openings();
            self.drain_captures();
            self.output.fill(&mut self.mixer)?;
        }
    }

    /// Makes the sources what the owner wants them to be.
    fn apply(&mut self, sources: &[Source]) {
        let wanted = |pid: u32| sources.iter().any(|source| source.pid == pid);
        self.playing.retain(|source| {
            if !wanted(source.pid) {
                // Its capture is closed here. What the mix still holds of it
                // was captured before, and fades out.
                self.mixer.release(source.pid);
            }
            wanted(source.pid)
        });
        self.waiting.retain(|source| wanted(source.pid));

        let now = Instant::now();
        for source in distinct(sources) {
            let pid = source.pid;
            if self.playing.iter().any(|playing| playing.pid == pid) {
                self.mixer.set_gain(pid, source.gain);
            } else if let Some(waiting) = self.waiting.iter_mut().find(|waiting| waiting.pid == pid)
            {
                waiting.gain = source.gain;
            } else if self.refused.contains(&pid) {
                (self.on_event)(Event::Failed { pid });
            } else {
                match Opening::begin(pid, now) {
                    Ok(opening) => self.waiting.push(Waiting {
                        pid,
                        gain: source.gain,
                        opening,
                    }),
                    Err(_) => (self.on_event)(Event::Failed { pid }),
                }
            }
        }
    }

    /// Takes the captures that Windows has delivered meanwhile into the mix.
    fn finish_openings(&mut self) {
        let (now, sample_rate) = (Instant::now(), self.output.format().sample_rate);
        let mut at = 0;
        while at < self.waiting.len() {
            let Some(opened) = self.waiting[at].opening.poll(sample_rate, now) else {
                at += 1;
                continue;
            };
            let Waiting { pid, gain, .. } = self.waiting.swap_remove(at);
            match opened {
                Ok(capture) => {
                    self.mixer.add(pid, gain);
                    // Nobody is told yet: that the capture is open does not
                    // say that the process can be heard through it.
                    self.playing.push(Playing {
                        pid,
                        capture,
                        heard: false,
                    });
                }
                Err(_) => (self.on_event)(Event::Failed { pid }),
            }
        }
    }

    /// Moves what the captures have delivered into the mix, and tells the
    /// owner of every source that was heard for the first time.
    ///
    /// The owner silences a process once it is told that the copy plays. A
    /// capture can be open and deliver nothing but silence: of protected
    /// content, or of a process whose sound comes from a process that the
    /// capture does not carry. Told too early, the owner would silence an app
    /// that nobody plays in its place.
    fn drain_captures(&mut self) {
        let Self {
            playing,
            mixer,
            scratch,
            on_event,
            ..
        } = self;
        playing.retain_mut(|source| {
            let pid = source.pid;
            // Looked for only as long as none was found: afterwards a pause
            // is a pause of something that is known to arrive.
            let mut sound = source.heard;
            let drained = source.capture.drain(scratch, |packet| match packet {
                Packet::Sound(stereo) => {
                    sound = sound || has_sound(stereo);
                    mixer.push(pid, stereo);
                }
                Packet::Silence(frames) => mixer.push_silence(pid, frames),
            });
            if drained.is_err() {
                mixer.remove(pid);
                on_event(Event::Failed { pid });
                return false;
            }
            if sound && !source.heard {
                source.heard = true;
                on_event(Event::Started { pid });
            }
            true
        });
    }
}

/// Whether a piece of captured sound holds anything to hear: at least one
/// sample that is a number and not zero.
///
/// A capture that has nothing delivers packets all the same, flagged as
/// silent or full of zeros. What is not a number does not count either: the
/// mix plays none of it.
fn has_sound(samples: &[f32]) -> bool {
    samples
        .iter()
        .any(|sample| sample.is_finite() && *sample != 0.0)
}

/// The lists that came since the thread last looked, as they are applied:
/// each without the processes that the newest one does not name.
///
/// Such a process is dropped in the end whatever the lists before say. Named
/// in one of them only, it would be asked a capture of that the next step
/// takes away again while Windows is still opening it.
fn passes(lists: Vec<Vec<Source>>) -> Vec<Vec<Source>> {
    let Some(newest) = lists.last().cloned() else {
        return lists;
    };
    let stays = |source: &Source| newest.iter().any(|named| named.pid == source.pid);
    lists
        .into_iter()
        .map(|list| list.into_iter().filter(stays).collect())
        .collect()
}

/// The sources without those that a later one in the list replaces: a process
/// that is named twice is played once, as it was named last.
fn distinct(sources: &[Source]) -> impl Iterator<Item = Source> {
    sources
        .iter()
        .enumerate()
        .filter(|(at, source)| {
            sources[at + 1..]
                .iter()
                .all(|later| later.pid != source.pid)
        })
        .map(|(_, source)| *source)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(pid: u32, gain: f32) -> Source {
        Source { pid, gain }
    }

    #[test]
    fn the_thread_gets_every_list_in_the_order_it_was_wanted() {
        let shared = Shared::default();
        assert!(shared.take().is_empty());

        // A process that is dropped and named again between two looks of the
        // thread must not pass for one that played on.
        shared.want(vec![source(1, 1.5), source(2, 2.0)]);
        shared.want(vec![source(2, 2.0)]);
        shared.want(vec![source(1, 1.5), source(2, 2.0)]);
        assert_eq!(
            shared.take(),
            [
                vec![source(1, 1.5), source(2, 2.0)],
                vec![source(2, 2.0)],
                vec![source(1, 1.5), source(2, 2.0)],
            ]
        );
        // Taken is taken: the same list is not applied twice.
        assert!(shared.take().is_empty());

        // No sources at all is a list too, and ends every boost.
        shared.want(Vec::new());
        assert_eq!(shared.take(), [Vec::new()]);
    }

    #[test]
    fn a_process_the_newest_list_drops_is_not_started_on_the_way() {
        assert!(passes(Vec::new()).is_empty());
        assert_eq!(passes(vec![vec![source(1, 1.5)]]), [vec![source(1, 1.5)]]);
        let lists = vec![
            vec![source(1, 1.0), source(2, 2.0)],
            vec![source(2, 2.5)],
            vec![source(1, 1.0), source(2, 2.5), source(3, 3.0)],
            vec![source(2, 2.0), source(1, 1.5)],
        ];
        assert_eq!(
            passes(lists),
            [
                vec![source(1, 1.0), source(2, 2.0)],
                // 1 is still cut here and captured anew in the next step.
                vec![source(2, 2.5)],
                vec![source(1, 1.0), source(2, 2.5)],
                vec![source(2, 2.0), source(1, 1.5)],
            ]
        );
        // What the newest list ends is ended at the first step.
        assert_eq!(
            passes(vec![vec![source(1, 1.0), source(2, 2.0)], Vec::new()]),
            [Vec::new(), Vec::new()]
        );
    }

    #[test]
    fn only_a_sample_that_is_not_zero_is_sound() {
        assert!(!has_sound(&[]));
        assert!(!has_sound(&[0.0; 960]));
        assert!(!has_sound(&[0.0, -0.0, 0.0, -0.0]));
        // One sample is enough, wherever it is and however quiet.
        let mut packet = [0.0; 960];
        packet[959] = -1.0e-4;
        assert!(has_sound(&packet));
        assert!(has_sound(&[f32::MIN_POSITIVE, 0.0]));
        assert!(has_sound(&[0.0, 1.0]));
    }

    #[test]
    fn what_is_not_a_number_is_not_sound() {
        assert!(!has_sound(&[f32::NAN, 0.0]));
        assert!(!has_sound(&[f32::INFINITY, f32::NEG_INFINITY]));
        assert!(has_sound(&[f32::NAN, 0.25]));
    }

    #[test]
    fn stopping_is_remembered() {
        let shared = Shared::default();
        assert!(!shared.stopped());
        shared.stop();
        assert!(shared.stopped());
    }

    #[test]
    fn a_process_named_twice_counts_as_named_last() {
        let list = [
            source(1, 1.0),
            source(2, 2.0),
            source(1, 3.0),
            source(3, 0.5),
            source(2, 4.0),
        ];
        assert_eq!(
            distinct(&list).collect::<Vec<_>>(),
            [source(1, 3.0), source(3, 0.5), source(2, 4.0)]
        );
        assert_eq!(distinct(&[]).count(), 0);
        assert_eq!(
            distinct(&[source(9, 1.0)]).collect::<Vec<_>>(),
            [source(9, 1.0)]
        );
    }
}
