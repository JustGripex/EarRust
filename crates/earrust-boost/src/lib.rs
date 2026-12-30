//! Plays the sound of chosen apps again, louder than Windows allows.
//!
//! Windows has no volume above 100 %. A [`Booster`] gets around that: it
//! captures what a process plays with the process loopback of WASAPI,
//! multiplies it with a gain and plays the result on the output device through
//! a stream of its own. The capture hears the process before the volume that
//! Windows keeps for the app is applied, so the caller turns that volume down
//! to nothing once [`Event::Started`] has arrived, and only the amplified copy
//! is heard. Turning it down, and up again after [`Event::Failed`] or
//! [`Event::Stopped`], is the caller's part: this crate changes no volume.
//!
//! ```no_run
//! use earrust_boost::{Booster, Event, Source};
//!
//! # fn main() -> earrust_boost::Result<()> {
//! let device_id = "{0.0.0.00000000}.{...}"; // IMMDevice::GetId
//! let booster = Booster::start(device_id, |event| match event {
//!     Event::Started { pid } => println!("{pid} is played by the booster now"),
//!     Event::Failed { pid } => println!("{pid} cannot be boosted"),
//!     Event::Stopped => println!("the device is gone"),
//! })?;
//! // Twice as loud as the app alone can be.
//! booster.set_sources(vec![Source { pid: 1234, gain: 2.0 }]);
//! # Ok(())
//! # }
//! ```
//!
//! # What a boosted app sounds like
//!
//! - **It is about 40 ms late.** The captured sound waits 10 to 20 ms for the
//!   device to ask for it, so that a packet which arrives a moment late is not
//!   heard as a gap; 5 ms pass in the limiter; and the stream to the device
//!   holds up to 20 ms. Sound that would be later than that is dropped, so the
//!   delay stays where it is however long a boost runs. Next to a video this
//!   is not seen; next to the same sound from another source it is heard.
//! - **It is stereo.** Captures deliver two channels, into which Windows folds
//!   whatever the app plays. On a device with more speakers they go to the
//!   front left and right one and the others stay silent, so surround sound is
//!   folded to stereo while an app is boosted. A device with one channel gets
//!   the average of both.
//! - **It never clips.** All sources are added up and pass a limiter, which
//!   turns the mix down for a moment when it would go beyond full scale. A
//!   sound that is already loud therefore gets denser instead of louder, and
//!   other boosted apps are turned down with it for the length of the peak.
//!
//! # What it touches
//!
//! Only output devices and the sound of programs: no microphone is ever
//! opened, and the captured sound stays in the booster's thread, from where it
//! goes to the device and nowhere else.
//!
//! The process that contains the booster, and the processes it was started
//! from, are refused as a source with [`Event::Failed`]. A capture includes
//! what a process started, so it would hear the booster's own stream and feed
//! it back into itself.
//!
//! Playing gives this process an audio session on the device, which a list of
//! sessions has to leave out by its process id to not show it.

#![cfg(windows)]

mod capture;
mod error;
mod fifo;
mod format;
mod gain;
mod limiter;
mod lineage;
mod mix;
mod output;
mod priority;
mod worker;

use std::os::windows::io::{AsRawHandle, OwnedHandle};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, mpsc};
use std::thread::JoinHandle;
use std::time::Duration;

use windows::Win32::Foundation::{E_UNEXPECTED, HANDLE};
use windows::Win32::System::Threading::SetEvent;

pub use error::{Error, Result};
pub use lineage::ProcessTable;

/// The largest gain a source can be played with.
pub const MAX_GAIN: f32 = 4.0;

/// How long dropping a booster waits for its thread. The thread ends within
/// milliseconds of being told to; the limit is for one that cannot end.
const STOP_PATIENCE: Duration = Duration::from_millis(500);

/// One process whose audio is captured and played back amplified.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Source {
    /// The process; its whole process tree is captured.
    pub pid: u32,
    /// Linear gain, `0.0..=MAX_GAIN`. Clamped; a non-finite value counts as 0.
    pub gain: f32,
}

/// What a [`Booster`] tells its owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// The capture of this process has delivered sound for the first time, and
    /// that sound is being played. Sent once per started source. Only after this
    /// may the caller silence the process's own sound.
    ///
    /// A capture that is open is in the mix at once, but it is only reported
    /// when something that can be heard arrives through it: a packet that is
    /// not flagged as silent and holds a sample that is not zero. A process
    /// that plays nothing yet is therefore not reported before it does, and one
    /// whose capture stays silent, as that of protected content does, never is.
    /// Until then the process is heard by itself, as it should be.
    Started { pid: u32 },
    /// The capture of this process could not be opened, or stopped working. The
    /// source is dropped and not retried; naming the pid again in a later
    /// `set_sources` tries again. The caller must make the process audible again.
    Failed { pid: u32 },
    /// The render stream ended (device removed, format changed, ...). Nothing is
    /// played any more and no further event follows. The caller must make every
    /// source audible again and drop the booster.
    Stopped,
}

/// A running boost on one output device. Dropping it stops the thread and
/// joins it; after that nothing is played.
pub struct Booster {
    device_id: String,
    shared: Arc<worker::Shared>,
    wake: Arc<OwnedHandle>,
    thread: Option<JoinHandle<()>>,
    /// Closes when the thread has ended.
    ended: Receiver<()>,
}

impl Booster {
    /// Opens a render stream on the playback device with this endpoint id, as
    /// returned by `IMMDevice::GetId`, and starts the thread. Returns when the
    /// stream is open, or with the error.
    ///
    /// `on_event` is called on the booster's thread; it must not block, or the
    /// sound stops for as long as it does.
    pub fn start(device_id: &str, on_event: impl Fn(Event) + Send + 'static) -> Result<Self> {
        let shared = Arc::new(worker::Shared::default());
        let wake = Arc::new(output::create_event()?);
        let (opened, outcome) = mpsc::sync_channel(1);
        let (ending, ended) = mpsc::channel::<()>();
        let thread = std::thread::Builder::new()
            .name("earrust-boost".into())
            .spawn({
                let (device_id, shared, wake) =
                    (device_id.to_owned(), shared.clone(), wake.clone());
                move || {
                    worker::run(&device_id, &shared, &wake, on_event, opened);
                    drop(ending);
                }
            })
            .map_err(windows::core::Error::from)?;
        // Built before waiting, so that a failed start also joins the thread.
        let booster = Self {
            device_id: device_id.to_owned(),
            shared,
            wake,
            thread: Some(thread),
            ended,
        };
        outcome
            .recv()
            .unwrap_or_else(|_| Err(windows::core::Error::from(E_UNEXPECTED).into()))?;
        Ok(booster)
    }

    /// Replaces the set of sources. Returns at once; the thread applies it.
    ///
    /// A pid that is new gets a capture, one that is gone loses it, one that
    /// stays only changes its gain, without a gap in its sound. Of a pid that
    /// is named more than once, the last entry counts.
    ///
    /// Every call is applied, in the order of the calls: a pid that one call
    /// leaves out and the next one names is cut and captured anew, and
    /// [`Event::Started`] is sent for it again once it is heard again.
    pub fn set_sources(&self, sources: Vec<Source>) {
        self.shared.want(sources);
        self.wake();
    }

    /// The endpoint id this booster was started with.
    pub fn device_id(&self) -> &str {
        &self.device_id
    }

    fn wake(&self) {
        // SAFETY: `wake` owns a valid event handle. Should the signal fail,
        // the thread still looks at what is wanted of it several times a
        // second, so nothing is lost but time.
        let _ = unsafe { SetEvent(HANDLE(self.wake.as_raw_handle())) };
    }
}

impl Drop for Booster {
    fn drop(&mut self) {
        self.shared.stop();
        self.wake();
        // A thread that has panicked in a program that aborts on a panic never
        // ends: it sits in the panic hook until the process is gone. Whoever
        // drops the booster then is about to give the apps their own sound
        // back, in what time the process has left, and must not wait for good.
        // The thread plays nothing any more in that state, so going on without
        // it puts no sound on top of the apps' own.
        if has_ended(&self.ended, STOP_PATIENCE)
            && let Some(thread) = self.thread.take()
        {
            let _ = thread.join();
        }
    }
}

/// Whether the thread that holds the other end has ended within `patience`.
fn has_ended(ended: &Receiver<()>, patience: Duration) -> bool {
    // Nothing is ever sent: the channel closes when the thread lets go of it.
    matches!(
        ended.recv_timeout(patience),
        Err(RecvTimeoutError::Disconnected)
    )
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    #[test]
    fn a_thread_that_ends_is_waited_for() {
        let (ending, ended) = mpsc::channel::<()>();
        let thread = std::thread::spawn(move || drop(ending));
        assert!(has_ended(&ended, Duration::from_secs(10)));
        thread.join().unwrap();
    }

    #[test]
    fn a_thread_that_cannot_end_is_given_up_on() {
        let (ending, ended) = mpsc::channel::<()>();
        let (release, held) = mpsc::channel::<()>();
        // Stands for a thread that sits in the panic hook of a program that
        // aborts: it keeps what it has and never comes back.
        let thread = std::thread::spawn(move || {
            let _ = held.recv();
            drop(ending);
        });
        let started = Instant::now();
        let patience = Duration::from_millis(50);
        assert!(!has_ended(&ended, patience));
        assert!(started.elapsed() >= patience);
        drop(release);
        thread.join().unwrap();
    }
}
