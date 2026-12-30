//! Plays the sound of chosen apps again, louder than Windows allows.
//!
//! Windows has no volume above 100 %. A [`Booster`] gets around that: it
//! captures what a process plays with the process loopback of WASAPI, in the
//! channels the output device mixes in, multiplies it with a gain and plays
//! the result on that device through a stream of its own.
//!
//! The app itself must not be heard next to its copy, and it cannot simply be
//! turned off. The capture is taken behind the volume that Windows keeps for
//! the sessions of an app: an app at nothing is captured as nothing. So the
//! caller turns the sessions down to a level that nobody hears but that is
//! not nothing, about a millionth, and tells the booster which. The booster
//! multiplies what it captures with the gain over that level, which is the
//! sound of the app again, at the gain. Changing the levels of the sessions
//! is the caller's part: this crate changes no volume.
//!
//! # What the caller owes a source
//!
//! One over a millionth is a factor of a million. A session that is not at
//! the level the booster was told would be played that much too loud, so a
//! booster plays nothing that the caller has not vouched for, and the caller
//! keeps to an order:
//!
//! 1. [`Booster::set_sources`] names a process. Its capture is opened and
//!    listened to, and nothing of it is played.
//! 2. [`Event::Started`] says that the process is heard. The caller writes
//!    one level to every session that the capture carries, those of the
//!    process and of everything it started, and only then calls
//!    [`Booster::arm`] with that level. What waits in the capture at that
//!    moment is thrown away. Sound from before the level was written is
//!    still on its way then, so the booster waits until 100 ms of sound in
//!    a row were no louder than an app can be at the level, and throws
//!    away what arrives meanwhile. If the caller says which level the
//!    sessions had until then, that sound is played instead, at the gain
//!    over that level, and what follows it at the gain over the level the
//!    source was armed at, from where the booster sees that arrive.
//! 3. Before the caller writes another level to one of those sessions, it
//!    calls [`Booster::disarm`] and waits for the answer. Only when the new
//!    level is another one of the same kind, at most twice or half the old
//!    one, [`Booster::rekey`] before writing it is enough.
//! 4. [`Event::Tripped`] says that the booster found the source louder than
//!    its level allows, which is what a session looks like that somebody
//!    else has set, or that the source was still louder than that half a
//!    second after it was armed; the event says which of the two. The
//!    source is silent from then on. The caller puts the sessions right and
//!    arms it again, or gives it up.
//!
//! The booster checks every packet of an armed source before it amplifies
//! it, and a limiter keeps whatever leaves below full scale. Both bound how
//! loud the sound is that leaves, not how wrong it is. A session that is not
//! at the level the booster was told trips its source only with a sample
//! above four times that level. What it plays below that passes, and is
//! played up to a million times too loud, as far as the limiter lets it: the
//! quiet parts of an app that nobody turned down, at full scale. So both are
//! there for the moments in which the caller cannot have known better, and
//! neither replaces the order above.
//!
//! A trip that the caller can explain, by a session it finds at another
//! level, is put right and the source armed again. One that it cannot
//! explain may mean that it has lost track of a session, and a caller that
//! went on arming such a source would go on playing the quiet parts of that
//! session. What it may do depends on what the event says:
//!
//! - The source had settled: 100 ms of what it brought in a row were
//!   within the level, and what came after them was played at its level.
//!   That need not be anything. Silence counts towards those 100 ms like
//!   sound, so a source may have settled without a sample of it having
//!   been heard, and trip over the first sound it brings. What was too
//!   loud may be gone by the time the caller looks: a session that has
//!   ended since, or a single sample beyond what an app at its level is
//!   taken to play. It may also be the booster that was wrong, having
//!   taken 100 ms in which the app was quiet at the level before for the
//!   level. Arming the source once more is a fair try then, because the
//!   wait after arming looks at the sound again. A second such trip soon
//!   after says that it was no accident, and the source is to be given up.
//! - The source had not settled. Then that look has just been taken, for
//!   half a second, and the sound never was within the level for 100 ms in a
//!   row. Arming again could only repeat it, with the app silent or heard
//!   twice meanwhile, so the source is to be given up at once.
//!
//! Which of the two it is does not depend on whether the source was told
//! the level before, see [`Booster::arm`]. That changes what is played
//! while a source waits for those 100 ms, and neither their length nor what
//! trips it.
//!
//! ```no_run
//! use std::time::Duration;
//!
//! use earrust_boost::{Booster, Event, Source};
//!
//! # fn main() -> earrust_boost::Result<()> {
//! let device_id = "{0.0.0.00000000}.{...}"; // IMMDevice::GetId
//! let booster = Booster::start(device_id, |event, _list| match event {
//!     Event::Started { pid } => println!("turn {pid} down, then arm it"),
//!     Event::Tripped { pid, settled: true } => println!("{pid} is not at its level"),
//!     Event::Tripped { pid, settled: false } => println!("{pid} never got to its level"),
//!     Event::Failed { pid } => println!("{pid} cannot be boosted"),
//!     Event::Stopped => println!("the device is gone"),
//! })?;
//! // Twice as loud as the app alone can be.
//! booster.set_sources(vec![Source { pid: 1234, gain: 2.0 }]);
//! // After `Started`, and after every session of 1234 was set to it:
//! // They were all at full level until then, so what still arrives at that
//! // level may be played as that.
//! booster.arm(1234, 2.0e-6, Some(1.0));
//! // Before the sessions get their own level back:
//! if !booster.disarm(1234, Duration::from_millis(200)) {
//!     // Nobody knows what it plays: it has to go before a level is written.
//!     drop(booster);
//! }
//! # Ok(())
//! # }
//! ```
//!
//! # What a boosted app sounds like
//!
//! - **It sets in after a short drop-out, or after a pause.** An app is
//!   gone from what the device plays as soon as its sessions are written,
//!   and its copy is not there yet. A source that was told the level
//!   before plays what its capture still delivers at that level, coming in
//!   over 5 ms: where that was measured, on one computer, the copy set in
//!   26 to 36 ms after the app had gone. It goes on at the new level where
//!   that arrives in the capture, over a millisecond in which it rises
//!   from next to nothing. Where the level arrives in the last 2 ms of
//!   what the capture delivers at a time, those are missing as well, as a
//!   hole in front of that. A source that was told no level before throws
//!   that sound away and waits for 100 ms at the level. Then the app is
//!   not heard at all for about a fifth of a second, and the same pause
//!   follows every time a source is armed like that again. That figure is
//!   an estimate: with a wait of 50 ms it was measured as 120 to 160 ms,
//!   on the same computer.
//! - **It is late.** By the way of the copy from its capture to the
//!   device, and by how far the capture is behind the device. The first
//!   is what a take-over shows, the 26 to 36 ms above: the captured sound
//!   waits 10 to 20 ms for the device to ask for it, so that a packet
//!   which arrives a moment late is not heard as a gap; 5 ms pass in the
//!   limiter; and the stream to the device holds up to 20 ms. The second
//!   was not measured by itself. A capture went on delivering a level for
//!   30 to 52 ms after it was changed, and that is this delay if a level
//!   takes effect on the device at once, which is what the take-overs
//!   looked like. Sound that would be later than the queue of a source
//!   holds is dropped, so the delay stays where it is however long a boost
//!   runs. Next to the same sound from another source it is heard.
//! - **It is on the speakers the app chose.** A capture is asked for the
//!   channels the device mixes in, and every one of them is played on the
//!   speaker it was captured for: surround sound stays surround sound while
//!   an app is boosted, and nothing is folded into fewer channels. No other
//!   layout is ever asked for. A capture in stereo on a device with eight
//!   channels was measured to deliver about a fifth of what the device
//!   plays, and multiplied back that is an app at a fifth of its loudness.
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
mod intake;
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
pub use lineage::{ProcessTable, process_started};
use worker::Command;

/// The largest gain a source can be played with.
pub const MAX_GAIN: f32 = 4.0;

/// The lowest level that the sessions of a source may have had before their
/// marker for the sound at that level to be played, see [`Booster::arm`].
///
/// Two things get worse as that level falls, and this is where both are
/// still small:
///
/// - What arrives at the level before is multiplied with one over it, and
///   so is the sound of a session that was not at that level after all. At
///   this level that is twice, and at 0.05 it would be twenty times.
/// - Sound at the level before is told from sound at the level of the
///   source by being louder than that level allows. The quietest sound an
///   app makes is not: the noise floor of 16 bits, about 3e-5 of full
///   scale, is within the bounds of the level of the source once the level
///   before is low enough. With the levels that the engine of this
///   workspace arms at, a millionth times one plus the level before, that
///   is below about 0.15. Left over where loud sound stops, such a floor
///   does not show the level before any more: it counts towards the wait
///   like sound at the level of the source, and where it is as loud as
///   that level is expected, see [`Booster::arm`], it is taken for it at
///   once. Either way it is played at one over the level of the source:
///   from a level before of 0.1 it arrives as 3e-6, and that makes 2.8
///   times full scale of it, before the gain. At this level it arrives as
///   1.5e-5, where the bounds end at 6e-6.
///
///   That is the floor of an app that plays 16 bits at full volume. One
///   that has a volume of its own may have a lower one: at 0.3 of it the
///   floor arrives as 4.6e-6 from this level, which is within the bounds.
///   This limit does not keep that out. What keeps it from being taken
///   for the level at once is that the level is expected no higher than
///   twice where an app at full scale has it, 3e-6 here; what is left is
///   such a floor lasting for the whole wait before the level is there.
///
/// The owner of a booster tells it no lower level, and a booster takes
/// none.
pub const MIN_FROM: f32 = 0.5;

/// How long dropping a booster waits for its thread. The thread ends within
/// milliseconds of being told to; the limit is for one that cannot end.
const STOP_PATIENCE: Duration = Duration::from_millis(500);

/// One process whose audio is captured and, once it is armed, played back
/// amplified.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Source {
    /// The process; its whole process tree is captured.
    pub pid: u32,
    /// Linear gain, `0.0..=MAX_GAIN`, as a multiple of what the process
    /// plays before Windows applies the level of its sessions. Clamped; a
    /// non-finite value counts as 0.
    pub gain: f32,
}

/// What a [`Booster`] tells its owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// The capture of this process has delivered sound for the first time.
    /// Sent once per started source. Nothing of it is played yet, and nothing
    /// will be before [`Booster::arm`]: only after this event may the caller
    /// turn the sessions of the process down, and only after that arm it.
    ///
    /// A capture is only reported when something that can be heard arrives
    /// through it: a packet that is not flagged as silent and holds a sample
    /// that is not zero. A process that plays nothing yet is therefore not
    /// reported before it does, and one whose capture stays silent, as that
    /// of protected content does, never is. Until then the process is heard
    /// by itself, as it should be.
    Started { pid: u32 },
    /// An armed source delivered a sample that is louder than an app can be
    /// at the level the source was armed at, or one that is no number. The
    /// packet was not played, and nothing of the source is until it is armed
    /// again. Sent once per arming.
    ///
    /// Right after arming such samples are expected and only put off the
    /// moment from which the source is played at the level, which is after
    /// 100 ms of sound in a row without one, or where a source that was told
    /// the level before sees the level arrive. Then this is sent for the
    /// first of them that arrives 500 ms of captured time after the arming
    /// or later. Sound that is no louder than the level allows, and
    /// silence, never cause it, however long the source has waited.
    ///
    /// It means that a session which the capture carries is not at that
    /// level: somebody else has set it, a new session has appeared, or
    /// Windows has not applied the level yet. The caller looks which, puts
    /// it right and arms the source again, or makes the process audible
    /// again and leaves it alone.
    Tripped {
        pid: u32,
        /// Whether the source had settled since it was armed, which is to
        /// say that 100 ms of what it brought in a row, sound or silence,
        /// had been within the level. It does not say that anything of it
        /// was played. `true` is for a source that got there and was
        /// found too loud later, `false` for one that had not got there
        /// half a second after the arming or later. The second kind has
        /// been given the time that arming it again would give it, see the
        /// top of this crate. If it was told the level before, it was
        /// played all this time, next to the app: at that level, and at
        /// its own wherever that seemed to arrive.
        settled: bool,
    },
    /// The capture of this process could not be opened, or stopped working. The
    /// source is dropped and not retried; naming the pid again in a later
    /// `set_sources` tries again. The caller must make the process audible again.
    ///
    /// A capture that Windows does not open in the channels of the device
    /// counts as one that could not be opened. Nothing else is tried in its
    /// place: in another layout Windows delivers the sound at another scale.
    Failed { pid: u32 },
    /// The render stream ended (device removed, format changed, ...). Nothing is
    /// played any more and no further event follows. The caller must make every
    /// source audible again and drop the booster.
    Stopped,
}

/// A running boost on one output device. Dropping it tells the thread to
/// stop and waits for it, for half a second at the most.
///
/// A thread that has ended plays nothing. One that did not end in that time
/// is left behind: it looks whether it was told to stop before every packet
/// it takes from a capture and before it hands sound to the device, and
/// takes and hands over nothing once it has seen that. That leaves the few
/// instructions between such a look and the call that follows it.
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
    /// The stream is opened in the format the device mixes in, and every
    /// capture is asked for that format. A device that does not mix in
    /// 32-bit float, or whose format does not name a speaker for each of its
    /// channels, is refused with [`Error::UnsupportedFormat`]: that is one
    /// whose channel mask has fewer or more speakers than the format has
    /// channels, and so every device with more than 32 channels. A format
    /// without a mask, or with an empty one, is taken as mono with one
    /// channel and as stereo with two, and is refused with more. A format
    /// with more than 1 536 000 frames a second is refused in the same way:
    /// no device plays at such a rate.
    ///
    /// A stream whose buffer Windows reports as more than a second long
    /// does not start either, with the error of Windows for what was not
    /// expected.
    ///
    /// `on_event` is called on the booster's thread; it must not block, or the
    /// sound stops for as long as it does.
    ///
    /// With every event it gets the number of the list of sources that the
    /// thread had taken in last, as [`Self::set_sources`] returned it, and 0
    /// before the first. A process that one list left out and a later one
    /// names again is captured anew, and what is still on its way about the
    /// earlier capture must not be taken for news of the new one: an event
    /// about a process counts only if its number is at least that of the
    /// list which named the process last.
    pub fn start(device_id: &str, on_event: impl Fn(Event, u64) + Send + 'static) -> Result<Self> {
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

    /// Replaces the set of sources. Returns at once, with the number of
    /// this list, counted from 1 for each booster; the thread applies it.
    ///
    /// A pid that is new gets a capture, of which nothing is played before
    /// it is [armed](Self::arm). One that is gone loses its capture, and one
    /// that stays only changes its gain, without a gap in its sound. Of a pid
    /// that is named more than once, the last entry counts.
    ///
    /// Every call is applied, in the order of the calls and of everything
    /// else the booster is told: a pid that one call leaves out and the next
    /// one names is ended and captured anew, not armed, and
    /// [`Event::Started`] is sent for it again once it is heard again.
    ///
    /// Leaving a pid out does not wait for the thread. A caller that is
    /// about to give its sessions their level back [disarms](Self::disarm)
    /// it first.
    pub fn set_sources(&self, sources: Vec<Source>) -> u64 {
        let list = self.shared.tell_sources(sources);
        self.wake();
        list
    }

    /// Says that every session which the capture of `pid` carries is at
    /// `level` now, a linear session volume as it was written, and lets the
    /// booster play the source at its gain over that level. Returns at once.
    ///
    /// The booster drops what it holds of the source and what waits in its
    /// capture. Of what arrives after that, nothing is played at the gain
    /// over the level until 100 ms of captured sound in a row held no sample
    /// louder than an app can be at the level: what was on its way through
    /// Windows when the level was written arrives after this call. Then it
    /// lets the source come in over 20 ms. A source that has not got there
    /// and delivers such a sample 500 ms of captured time after this call,
    /// or later, is tripped, see [`Event::Tripped`]. A source that plays
    /// already starts over like that.
    ///
    /// Sound from before the level that is quiet enough for the whole 100 ms
    /// cannot be told from sound at the level, and is played like it.
    ///
    /// The level is taken on trust, for a factor of about a million, so call
    /// this only after the last of the sessions was written. A level that is
    /// not a positive number arms nothing. A pid that is no source is
    /// ignored; one whose capture is not open yet is armed when it opens.
    ///
    /// # The level before
    ///
    /// With `None` for `from`, what arrives during that wait is thrown away,
    /// and the app is not heard for more than a tenth of a second: itself no
    /// more once its sessions are written, and its copy not yet.
    ///
    /// `from` is the level the sessions had until they were written for this
    /// call. Given it, the booster takes what arrives beyond the bounds of
    /// `level` for the app at `from` and plays it at the gain over `from`,
    /// coming in over 5 ms. The app itself is gone from what the device
    /// plays by then: where it was measured, the copy set in 26 to 36 ms
    /// after the sessions were written. It reads from the sound where
    /// `level` arrives:
    /// 2 ms within the bounds that follow sound beyond them, and are as loud
    /// as the two levels predict from the 50 ms before, to 60 dB below and
    /// 6 dB above. An app that was louder than full scale in those 50 ms is
    /// taken to have been at full scale. From the first of those it plays
    /// at the gain over `level` without a further wait, rising to it over
    /// 1 ms. What it had played of them by the time it had seen all of them
    /// is a hole: the part that arrived in an earlier packet, so less than
    /// 2 ms, and nothing where all of them arrive in one packet.
    ///
    /// The wait of 100 ms goes on meanwhile, and is no shorter for this. Until
    /// it is over, sound beyond the bounds of `level` does not trip the
    /// source: it is the app at `from` once more and played as that, and the
    /// booster looks for `level` to arrive again. Nothing beyond those
    /// bounds is played at the gain over `level` at any time. So a source is
    /// tripped when it would be without `from`, and [`Event::Tripped`] says
    /// the same of it.
    ///
    /// Until that wait is over, 2 ms are all that says that `level` has
    /// arrived, so nothing is played louder than twice the loudest sample
    /// of the 50 ms before them, or than half of full scale where that is
    /// more, times the gain: a packet that would be is turned down as a
    /// whole. That is never more than twice full scale.
    ///
    /// `from` is gone by for one second at the most, by the clock. The
    /// second begins when the thread of the booster has taken this call in
    /// and emptied the capture, not with the call. The wait counts what was
    /// captured, and a capture whose app pauses may deliver nothing, so
    /// that it would stay in force until sound returns. After the second
    /// the source is one that was told no `from`: if it still played at the
    /// gain over `from`, that fades out, and it waits in silence.
    ///
    /// Give it only when all of this holds, and `None` in every other case:
    ///
    /// - Every session that the capture carries was written to `level` just
    ///   now, for this call. One that was at `level` before has no sound at
    ///   another level on its way, and a source that is armed again after a
    ///   trip is one whose sessions nobody can vouch for.
    /// - All of them were at `from` until then. One factor cannot undo two
    ///   levels: the session that was not at `from` is played wrong by the
    ///   ratio of the two.
    /// - `from` is at least [`MIN_FROM`] and at most 1.0. One over it is
    ///   what the sound of a session that was not at `from` after all is
    ///   multiplied with. Any other number bridges nothing.
    ///
    /// What it can cost, and did not without it:
    ///
    /// - Sound at `from` that stops hard into a noise floor above zero is
    ///   taken for `level` arriving, and that floor is played at the gain
    ///   over `level` until the level really arrives. Where it was taken
    ///   for it, it is at most 6 dB louder than the loudest sample of the
    ///   50 ms before. A floor that grows after that is played as loud as
    ///   half of full scale, times the gain, also where the app was far
    ///   quieter than that, until the wait is over. If the app gets loud
    ///   again before then, that is played at the gain over `from` again.
    /// - Sound that gets louder than half of full scale, and more than
    ///   twice as loud as it was in the 50 ms before `level` arrived, is
    ///   held to the larger of the two until the wait is over, so for up
    ///   to 100 ms: an onset at full scale after something quiet is 6 dB
    ///   down for that long. Where the sound gets more than twice as loud
    ///   in the 2 ms in which `level` arrives, or the app is beyond twice
    ///   full scale there, the booster does not see the level arrive, and
    ///   nothing of the source is heard until the wait is over.
    /// - A session that never arrives at `level` is played next to itself
    ///   until the source trips, half a second of captured time after this
    ///   call. Without `from` it was heard on its own for that long.
    /// - A session that was not at `from` is played at the gain over `from`
    ///   all the same, so wrong by the ratio of the levels, up to twice
    ///   too loud at the lowest `from`. A sample louder than an app
    ///   can be at `from` ends this, and the wait goes on in silence. So
    ///   does [`Self::rekey`], unless the source plays at `level` by then:
    ///   that one plays on, and waits in silence only from the next sound
    ///   beyond the bounds.
    pub fn arm(&self, pid: u32, level: f32, from: Option<f32>) {
        self.shared.tell(Command::Arm { pid, level, from });
        self.wake();
    }

    /// Says that the sessions of an armed source are about to be moved to
    /// `level`, and must be called before the first of them is written.
    /// Returns at once.
    ///
    /// From the call on, and for 150 ms of captured time after the last such
    /// call, the booster takes what arrives as captured at the larger of the
    /// levels it was told: the caller needs a moment to write a level and
    /// Windows one to apply it, sound from before the call still waits in
    /// the capture, and divided by too much the source is only too quiet.
    /// So write the level right after the call, and use this for a level
    /// close to the old one: there too quiet is little, and a level that
    /// arrives later than that makes the source at most twice too loud. For
    /// anything else, [disarm](Self::disarm) the source and
    /// [arm](Self::arm) it again.
    ///
    /// A source that is not armed stays as it is.
    pub fn rekey(&self, pid: u32, level: f32) {
        self.shared.tell(Command::Rekey { pid, level });
        self.wake();
    }

    /// Makes the booster stop playing a source and waits until its thread
    /// says that it has, for `patience` at the most. Returns whether nothing
    /// that is captured of the source from now on is played.
    ///
    /// To be called before a session of an armed source is given any level
    /// but the one it was armed at. The source stays captured and silent
    /// until it is [armed](Self::arm) again. What the booster had taken from
    /// it before, a few milliseconds, still fades out.
    ///
    /// `false` means that the thread did not answer in time. It may still
    /// play the source then, at a factor of a million: drop the booster
    /// before a level is written. See [`Booster`] for what that is worth
    /// with a thread that does not end either.
    pub fn disarm(&self, pid: u32, patience: Duration) -> bool {
        let (done, answer) = mpsc::channel();
        self.shared.tell(Command::Disarm { pid, done });
        self.wake();
        is_confirmed(&answer, patience)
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
        // In that state the thread takes no sound and hands none over, but
        // what it handed to the device before is still played out, a few
        // hundredths of a second of it.
        //
        // A thread that is only slow is given up on in the same way. It is
        // not known to have stopped: it finds the stop flag when it runs
        // again, and asks for it before every packet and before it writes to
        // the device, so that it plays nothing it takes after this point.
        if has_ended(&self.ended, STOP_PATIENCE)
            && let Some(thread) = self.thread.take()
        {
            let _ = thread.join();
        }
    }
}

/// Whether the thread has said within `patience` that it plays a source no
/// more. A thread that has ended plays nothing either: it lets go of the
/// other end instead of answering.
fn is_confirmed(answer: &Receiver<()>, patience: Duration) -> bool {
    !matches!(
        answer.recv_timeout(patience),
        Err(RecvTimeoutError::Timeout)
    )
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
    fn a_source_is_disarmed_when_the_thread_says_so_or_has_ended() {
        let patience = Duration::from_secs(10);
        let (done, answer) = mpsc::channel();
        let thread = std::thread::spawn(move || done.send(()).unwrap());
        assert!(is_confirmed(&answer, patience));
        thread.join().unwrap();

        // The thread ended before it got to the question, and with it
        // everything it played.
        let (done, answer) = mpsc::channel::<()>();
        drop(done);
        assert!(is_confirmed(&answer, patience));
    }

    #[test]
    fn a_thread_that_does_not_answer_has_not_disarmed_anything() {
        // Stands for a thread that is stuck: it holds the question and says
        // nothing.
        let (done, answer) = mpsc::channel::<()>();
        let started = Instant::now();
        let patience = Duration::from_millis(50);
        assert!(!is_confirmed(&answer, patience));
        assert!(started.elapsed() >= patience);
        drop(done);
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
