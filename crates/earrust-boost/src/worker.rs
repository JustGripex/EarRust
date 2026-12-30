//! The thread of a booster: captures in, mix out, once for every piece of
//! sound the device takes.

use std::os::windows::io::{AsRawHandle, OwnedHandle};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError, mpsc};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{E_UNEXPECTED, HANDLE, WAIT_FAILED};
use windows::Win32::System::Threading::{SetEvent, WaitForMultipleObjects};

use crate::capture::{self, Capture, Drained, Opening, Packet};
use crate::intake::{Intake, Taken};
use crate::mix::Mixer;
use crate::output::{ComGuard, Output};
use crate::priority::AudioPriority;
use crate::{Event, Result, Source, lineage};

/// The longest the thread sleeps. The device wakes it far more often while it
/// plays; this is for a device that has stopped doing so, so that its end is
/// noticed and the captures do not run full.
const IDLE_CHECK_MS: u32 = 100;
/// Goes at a capture after which it has to be empty when a source is armed
/// on it, see [`arm_open`]. One go takes more packets than a capture holds,
/// so the second is there for what arrived during the first, and the rest
/// for a thread that was held up in between. A capture that is not empty
/// after all of them fills faster than it can be emptied, which no capture
/// of sound does.
const ARM_ROUNDS: usize = 8;

/// One thing the owner of a booster tells its thread.
#[derive(Debug)]
pub(crate) enum Command {
    /// These are the sources from here on.
    Sources(Vec<Source>),
    /// The sessions of this source are at `level` now: play it. `from` is
    /// the level they had until then, if what still arrives at it may be
    /// played, see [`crate::Booster::arm`].
    Arm {
        pid: u32,
        level: f32,
        from: Option<f32>,
    },
    /// The sessions of this source are about to be moved to `level`.
    Rekey { pid: u32, level: f32 },
    /// Play nothing more of this source, and say through `done` when that
    /// holds.
    Disarm { pid: u32, done: mpsc::Sender<()> },
}

/// What the owner of a booster wants from its thread.
#[derive(Default)]
pub(crate) struct Shared {
    told: Mutex<Told>,
    stop: AtomicBool,
    /// How many lists of sources the thread has taken in, which is also the
    /// number of the last of them, see [`Shared::tell_sources`].
    applied: AtomicU64,
}

#[derive(Default)]
struct Told {
    /// What the thread has not seen yet, oldest first.
    ///
    /// One queue for everything, on purpose. That a source is armed means
    /// something only for the list of sources that named it, and a level only
    /// for the arming it follows: said through separate doors, one could
    /// overtake the other.
    commands: Vec<Command>,
    /// How many lists of sources the owner has handed over.
    lists: u64,
    /// Whether the thread has ended and takes nothing any more.
    closed: bool,
}

impl Shared {
    /// Adds a command behind those the thread has not taken yet. None of them
    /// is skipped: the owner takes a process that it left out of one list and
    /// named in the next for stopped and started anew, and waits for the event
    /// that says so.
    ///
    /// Once the thread has ended, a command is dropped here instead of being
    /// kept for nobody. Whoever waits for its answer sees that there will be
    /// none.
    pub(crate) fn tell(&self, command: Command) {
        let mut told = self.told();
        if !told.closed {
            told.commands.push(command);
        }
    }

    /// Adds a list of sources like any other command, and returns its
    /// number: the lists are counted from 1.
    ///
    /// The thread hands the number of the list it took in last to its owner
    /// with every event. A process that one list leaves out and a later one
    /// names is captured twice, and the two captures report the same
    /// events. By the number the owner tells which one an event is about:
    /// nothing is said about the second before the list that names it again
    /// was taken in, and nothing about the first after the list that left
    /// it out was.
    pub(crate) fn tell_sources(&self, sources: Vec<Source>) -> u64 {
        let mut told = self.told();
        told.lists += 1;
        if !told.closed {
            told.commands.push(Command::Sources(sources));
        }
        told.lists
    }

    fn take(&self) -> Vec<Command> {
        std::mem::take(&mut self.told().commands)
    }

    /// The thread is about to apply `command`. To be called for every
    /// command that was taken, in their order and before the command is
    /// applied: what applying a list reports is about that list already.
    fn applying(&self, command: &Command) {
        if matches!(command, Command::Sources(_)) {
            // None is skipped on the way, see `tell`, so counting them here
            // gives the numbers they were handed out with.
            self.applied.fetch_add(1, Ordering::Release);
        }
    }

    /// The number of the list of sources that the thread took in last, and 0
    /// before the first.
    fn applied(&self) -> u64 {
        self.applied.load(Ordering::Acquire)
    }

    /// The thread plays nothing any more and will not look again.
    fn close(&self) {
        let mut told = self.told();
        told.closed = true;
        told.commands.clear();
    }

    fn told(&self) -> MutexGuard<'_, Told> {
        self.told.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn stop(&self) {
        self.stop.store(true, Ordering::Release);
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }
}

/// Closes what the thread is told when the thread ends, however it ends.
struct Closing<'a>(&'a Shared);

impl Drop for Closing<'_> {
    fn drop(&mut self) {
        self.0.close();
    }
}

/// Tells the owner that the thread has stopped playing when it ends without
/// having been asked to, however it ends.
///
/// From a guard, so that it is also said when the thread panics where a
/// panic unwinds. Otherwise the owner would go on holding the sessions of
/// the apps at a level nobody hears, with nobody left to play them. Where a
/// panic ends the program, nothing is said here and nothing has to be.
struct Farewell<'a> {
    on_event: &'a dyn Fn(Event),
    /// Whether the owner has been told that the stream is open, and has not
    /// asked for its end.
    owed: bool,
}

impl Drop for Farewell<'_> {
    fn drop(&mut self) {
        if self.owed {
            (self.on_event)(Event::Stopped);
        }
    }
}

/// Thread body: opens the device, reports the outcome through `opened`, then
/// plays until told to stop or until the stream ends by itself.
pub(crate) fn run(
    device_id: &str,
    shared: &Shared,
    wake: &OwnedHandle,
    on_event: impl Fn(Event, u64),
    opened: mpsc::SyncSender<Result<()>>,
) {
    // Declared first, so dropped last: when a command is refused, the stream
    // and the captures are closed.
    let _closing = Closing(shared);
    // Every event goes out with the number of the list of sources that was
    // taken in last, see `Shared::tell_sources`.
    let on_event = |event| on_event(event, shared.applied());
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
    // Declared before the worker, so dropped after it: the stream and the
    // captures are closed before anybody hears of the end, and whoever is
    // told that nothing is played any more can rely on it.
    let mut farewell = Farewell {
        on_event: &on_event,
        owed: false,
    };
    let mut worker = Worker::new(output, &on_event);
    let _ = opened.send(Ok(()));
    farewell.owed = true;
    let ended = worker.play(shared, wake);
    drop(worker);
    // Asked to stop, there is nobody to tell.
    farewell.owed = ended.is_err();
}

/// What a packet of a source brought with it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct News {
    /// The source was heard for the first time.
    started: bool,
    /// The packet tripped the source.
    tripped: bool,
    /// Whether the source that it tripped had settled, see
    /// [`Taken::Tripped`]. Says nothing without a trip.
    settled: bool,
}

/// How long after an arming the level before is gone by at the most, see
/// [`Feed::expire`].
///
/// A source needs the level before for what was on its way when its
/// sessions were written, which is some tens of milliseconds of sound, and
/// the intake gives it up by itself when the wait after the arming is over.
/// But the intake counts frames that were captured. A capture whose app
/// pauses may deliver nothing at all, and then the wait does not move: the
/// level before would stay in force until sound returns, minutes later, and
/// the first of that would be played at one over a level that somebody
/// read long ago. So it also ends by the clock, long after the intake
/// would have ended it for any source that delivers sound or silence.
const BRIDGE_LIMIT: Duration = Duration::from_secs(1);

/// One source on its way from its capture into the mix.
///
/// It is in the mix only while it is armed. Before that, and after it was
/// tripped or disarmed, its sound is looked at and thrown away.
pub(crate) struct Feed {
    pid: u32,
    /// The gain it is played with, also while nothing of it is played.
    gain: f32,
    /// Whether its capture has delivered sound, and the owner was told so.
    heard: bool,
    /// When it was armed with a level before, until [`BRIDGE_LIMIT`] after
    /// that. `None` from then on, and for a source that was told none.
    bridged: Option<Instant>,
    intake: Intake,
}

impl Feed {
    /// A source that is captured at `sample_rate` in frames of `channels`
    /// samples and plays nothing yet.
    pub(crate) fn new(pid: u32, gain: f32, sample_rate: u32, channels: usize) -> Self {
        Self {
            pid,
            gain,
            heard: false,
            bridged: None,
            intake: Intake::new(sample_rate, channels),
        }
    }

    pub(crate) fn set_gain(&mut self, gain: f32, mixer: &mut Mixer) {
        self.gain = gain;
        mixer.set_gain(self.pid, gain);
    }

    /// The sessions of the source are at `level` now, and were at `from`
    /// until then if that is given, see [`Intake::arm`]. `now` is this
    /// moment, from which the level before is gone by for [`BRIDGE_LIMIT`]
    /// at the most, see [`Self::expire`].
    pub(crate) fn arm(&mut self, level: f32, from: Option<f32>, now: Instant, mixer: &mut Mixer) {
        // What the mix holds of the source was captured before this moment.
        // It leaves, and what is played from here on starts with nothing.
        mixer.release(self.pid);
        self.bridged = from.map(|_| now);
        if self.intake.arm(level, from) {
            mixer.add(self.pid, self.gain);
        }
    }

    /// Ends what the source does with the level before, if it was armed
    /// with one [`BRIDGE_LIMIT`] before `now` or longer ago, see
    /// [`Intake::unbridge`]. To be called before anything is taken from its
    /// capture, so that nothing that arrives after the limit is played at
    /// that level.
    pub(crate) fn expire(&mut self, now: Instant, mixer: &mut Mixer) {
        let since = |armed: Instant| now.saturating_duration_since(armed);
        if self.bridged.is_none_or(|armed| since(armed) < BRIDGE_LIMIT) {
            return;
        }
        self.bridged = None;
        let bridged = self.intake.bridges();
        self.intake.unbridge();
        if bridged {
            self.start_over(mixer);
        }
    }

    /// The sessions of the source are about to be moved to `level`, see
    /// [`Intake::rekey`].
    pub(crate) fn rekey(&mut self, level: f32, mixer: &mut Mixer) {
        let bridged = self.intake.bridges();
        if !self.intake.rekey(level) {
            mixer.release(self.pid);
        } else if bridged {
            self.start_over(mixer);
        }
    }

    /// For a source that stays armed but stops playing what it played since
    /// the arming, see [`Taken::Unbridged`]: that fades out instead of
    /// ending in a step, and what is played after the wait starts with
    /// nothing, as after an arming. Like an arming it asks for the memory
    /// of a queue on the thread that plays, see [`Mixer::add`].
    fn start_over(&mut self, mixer: &mut Mixer) {
        mixer.release(self.pid);
        mixer.add(self.pid, self.gain);
    }

    /// Nothing more of the source is played. What the mix holds of it was
    /// captured while it was armed, and fades out.
    pub(crate) fn disarm(&mut self, mixer: &mut Mixer) {
        self.intake.disarm();
        self.bridged = None;
        mixer.release(self.pid);
    }

    /// Takes a packet of interleaved frames from the capture, which are in
    /// the layout of the device and go into the mix channel for channel.
    pub(crate) fn sound(&mut self, samples: &mut [f32], mixer: &mut Mixer) -> News {
        // Looked for only as long as none was found: afterwards a pause is a
        // pause of something that is known to arrive.
        let started = !self.heard && has_sound(samples);
        self.heard |= started;
        let (tripped, settled) = match self.intake.take(samples) {
            Taken::Dropped => (false, false),
            Taken::Played => {
                mixer.push(self.pid, samples);
                (false, false)
            }
            Taken::Unbridged => {
                self.start_over(mixer);
                (false, false)
            }
            Taken::Tripped { settled } => {
                // Nothing of this packet. What passed before it was within
                // bounds, and fades out.
                mixer.release(self.pid);
                (true, settled)
            }
        };
        News {
            started,
            tripped,
            settled,
        }
    }

    /// Takes frames that the capture delivered as silence.
    pub(crate) fn silence(&mut self, frames: usize, mixer: &mut Mixer) {
        if self.intake.pause(frames) {
            mixer.push_silence(self.pid, frames);
        }
    }
}

/// What the sound of a source is taken from: its capture, or what stands in
/// for one in a test.
pub(crate) trait Tap {
    /// Hands what waits to `take`, as much as one go takes, and says
    /// whether that was all of it, see [`Capture::drain`].
    fn drain(
        &mut self,
        scratch: &mut [f32],
        take: impl FnMut(Packet),
    ) -> windows::core::Result<Drained>;
}

impl Tap for Capture {
    fn drain(
        &mut self,
        scratch: &mut [f32],
        take: impl FnMut(Packet),
    ) -> windows::core::Result<Drained> {
        Capture::drain(self, scratch, take)
    }
}

/// Arms a source whose capture is open, see [`Feed::arm`]. An error is that
/// of the capture, of which nothing can be said any more, or says that the
/// capture could not be emptied. Either way the source is not armed.
///
/// What waits in the capture at this moment is thrown away first. It was
/// captured before the thread heard of the arming, and how long before
/// nobody knows: where it is quiet enough, sound from before the sessions
/// were turned down would pass for the wait after arming, and what follows
/// it for sound at the level. From here on everything that is taken was put
/// into the capture after this moment, which is after the owner wrote the
/// level. Not all of that is at the level yet: what was on its way through
/// Windows by then follows, and the wait after arming is for that.
///
/// A source that was told the level before plays what follows as the app at
/// that level, see [`Intake::arm`]. That begins here as well, and for the
/// same reason: what waits may be from long before, and played now it would
/// be old sound, as far behind the app as the thread was late.
fn arm_open(
    feed: &mut Feed,
    tap: &mut impl Tap,
    level: f32,
    from: Option<f32>,
    mixer: &mut Mixer,
    scratch: &mut [f32],
) -> windows::core::Result<()> {
    // Until the capture says that it is empty. One go is expected to do it,
    // since a capture holds far fewer packets than a go takes, but a go that
    // ended at its limit has not shown that, and what it left behind would
    // be taken for sound from after the arming.
    for _ in 0..ARM_ROUNDS {
        if tap.drain(scratch, |_| {})? == Drained::Empty {
            feed.arm(level, from, Instant::now(), mixer);
            return Ok(());
        }
    }
    // Never seen empty: as good as broken, and treated like that.
    Err(E_UNEXPECTED.into())
}

/// Hands what a capture has delivered to its source, for as long as
/// `stopped` does not say that the booster is to play nothing more. `now`
/// is the moment of this go.
///
/// That is asked before every packet. The owner gives up on a thread that
/// does not end in time, and gives the sessions their level back. Should the
/// thread come to itself in here afterwards, what it takes next is the app
/// at its own level, and must not reach the mix.
fn drain_into(
    feed: &mut Feed,
    tap: &mut impl Tap,
    mixer: &mut Mixer,
    scratch: &mut [f32],
    now: Instant,
    stopped: impl Fn() -> bool,
) -> windows::core::Result<News> {
    // Before the capture is asked, and whether or not it has anything: a
    // capture that had nothing for a long time has no frames by which the
    // intake could tell that the level before is too long ago, see
    // `Feed::expire`.
    feed.expire(now, mixer);
    let mut news = News::default();
    tap.drain(scratch, |packet| {
        if stopped() {
            return;
        }
        match packet {
            Packet::Sound(samples) => {
                let brought = feed.sound(samples, mixer);
                news.started |= brought.started;
                // A source trips once and is silent until it is armed, which
                // is not in here: at most one packet of a go brings this.
                news.tripped |= brought.tripped;
                news.settled |= brought.settled;
            }
            Packet::Silence(frames) => feed.silence(frames, mixer),
        }
    })?;
    // What a go left behind is taken in the next turn.
    Ok(news)
}

/// Takes the first of `waiting` out for which `poll` has an answer, with
/// the answer. Those behind it are not asked: an answer that is taken has to
/// be dealt with, and one is dealt with at a time.
fn take_answered<W, A>(
    waiting: &mut Vec<W>,
    mut poll: impl FnMut(&W) -> Option<A>,
) -> Option<(W, A)> {
    for at in 0..waiting.len() {
        if let Some(answer) = poll(&waiting[at]) {
            return Some((waiting.swap_remove(at), answer));
        }
    }
    None
}

/// A source whose capture is open.
struct Playing {
    feed: Feed,
    capture: Capture,
}

/// A source whose capture Windows has not delivered yet. What it is told
/// meanwhile is kept in its feed.
struct Waiting {
    feed: Feed,
    opening: Opening,
}

/// The feed of a process, whether its capture is open yet or not.
fn feed_of<'a>(
    playing: &'a mut [Playing],
    waiting: &'a mut [Waiting],
    pid: u32,
) -> Option<&'a mut Feed> {
    let playing = playing.iter_mut().map(|source| &mut source.feed);
    let waiting = waiting.iter_mut().map(|source| &mut source.feed);
    playing.chain(waiting).find(|feed| feed.pid == pid)
}

/// Everything the thread owns while it plays.
struct Worker<'a> {
    output: Output,
    mixer: Mixer,
    playing: Vec<Playing>,
    waiting: Vec<Waiting>,
    /// Processes that are never captured, see [`lineage`].
    refused: Vec<u32>,
    /// Where a packet of a capture passes through on its way to the mix:
    /// room for the largest one a capture can deliver. It is made when the
    /// thread starts, for the buffer that every capture is asked for, see
    /// [`capture::packet_room`], and made larger when a capture is taken
    /// over whose buffer Windows made larger than that, see
    /// [`Self::finish_opening`]. Never when a packet arrives.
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
            scratch: vec![0.0; capture::packet_room(format)],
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
            // Before the captures are looked at: what the owner says about a
            // source counts for everything that is taken from it afterwards.
            for command in passes(shared.take()) {
                shared.applying(&command);
                self.apply(command);
            }
            if self.finish_opening() {
                // The next one in the next turn, and at once. Setting up a
                // capture takes Windows a while, and with several in one
                // turn the owner would wait too long for an answer to what
                // it says meanwhile.
                // SAFETY: the handle is owned by a live value. Should the
                // signal fail, the next turn comes a moment later.
                let _ = unsafe { SetEvent(events[0]) };
            }
            let stopped = || shared.stopped();
            self.drain_captures(stopped);
            // Asked again: a thread that was held up until its owner gave up
            // on it must not write to the device what it has in the mix.
            if stopped() {
                return Ok(());
            }
            self.output.fill(&mut self.mixer, stopped)?;
        }
    }

    fn apply(&mut self, command: Command) {
        let Self {
            playing,
            waiting,
            mixer,
            scratch,
            on_event,
            ..
        } = self;
        match command {
            Command::Sources(sources) => self.set_sources(&sources),
            // A process that no list names any more is told nothing: what
            // was said about it was said about a source that is gone.
            Command::Arm { pid, level, from } => {
                if let Some(at) = playing.iter().position(|source| source.feed.pid == pid) {
                    let Playing { feed, capture } = &mut playing[at];
                    if arm_open(feed, capture, level, from, mixer, scratch).is_err() {
                        // As when it breaks while it is drained.
                        playing.swap_remove(at);
                        mixer.remove(pid);
                        on_event(Event::Failed { pid });
                    }
                } else if let Some(source) = waiting.iter_mut().find(|s| s.feed.pid == pid) {
                    // Its capture is not open, so nothing waits in it.
                    source.feed.arm(level, from, Instant::now(), mixer);
                }
            }
            Command::Rekey { pid, level } => {
                if let Some(feed) = feed_of(playing, waiting, pid) {
                    feed.rekey(level, mixer);
                }
            }
            Command::Disarm { pid, done } => {
                if let Some(feed) = feed_of(playing, waiting, pid) {
                    feed.disarm(mixer);
                }
                // Also for a process that is no source: nothing of it is
                // played. Nobody listens any more when the owner gave up
                // waiting.
                let _ = done.send(());
            }
        }
    }

    /// Makes the sources what the owner wants them to be.
    fn set_sources(&mut self, sources: &[Source]) {
        let Self {
            playing,
            waiting,
            mixer,
            ..
        } = self;
        let wanted = |pid: u32| sources.iter().any(|source| source.pid == pid);
        // The capture of a source that is not wanted is closed here. What the
        // mix still holds of it was captured before, and fades out.
        playing.retain_mut(|source| {
            if !wanted(source.feed.pid) {
                source.feed.disarm(mixer);
            }
            wanted(source.feed.pid)
        });
        waiting.retain_mut(|source| {
            if !wanted(source.feed.pid) {
                source.feed.disarm(mixer);
            }
            wanted(source.feed.pid)
        });

        let (now, format) = (Instant::now(), self.output.format());
        for source in distinct(sources) {
            let pid = source.pid;
            if let Some(feed) = feed_of(&mut self.playing, &mut self.waiting, pid) {
                feed.set_gain(source.gain, &mut self.mixer);
            } else if self.refused.contains(&pid) {
                (self.on_event)(Event::Failed { pid });
            } else {
                match Opening::begin(pid, now) {
                    Ok(opening) => self.waiting.push(Waiting {
                        feed: Feed::new(pid, source.gain, format.sample_rate, format.channels),
                        opening,
                    }),
                    Err(_) => (self.on_event)(Event::Failed { pid }),
                }
            }
        }
    }

    /// Takes over one capture that Windows has delivered meanwhile. Returns
    /// whether there was one, after which more may wait.
    fn finish_opening(&mut self) -> bool {
        // Asked for in the format the device plays, and in no other: what a
        // capture delivers in another layout is not what the device gets,
        // see `capture`. One that Windows does not open like that has failed.
        let (now, layout) = (Instant::now(), self.output.format());
        let answered = take_answered(&mut self.waiting, |source| source.opening.poll(layout, now));
        let Some((Waiting { mut feed, .. }, opened)) = answered else {
            return false;
        };
        match opened {
            // Nobody is told yet: that the capture is open does not say
            // that the process can be heard through it.
            Ok(capture) => {
                // Should Windows have given this capture a larger buffer
                // than it was asked for, its packets can be larger too. The
                // room is made here, once for the capture, and not when a
                // packet arrives. It has a bound: a capture whose buffer is
                // many times what was asked did not open, see `capture`.
                if self.scratch.len() < capture.room() {
                    self.scratch.resize(capture.room(), 0.0);
                }
                self.playing.push(Playing { feed, capture });
            }
            Err(_) => {
                feed.disarm(&mut self.mixer);
                (self.on_event)(Event::Failed { pid: feed.pid });
            }
        }
        true
    }

    /// Hands what the captures have delivered to their sources, and tells
    /// the owner of every source that was heard for the first time or was
    /// tripped.
    ///
    /// The owner turns the sessions of a process down once it is told that
    /// the capture hears it. A capture can be open and deliver nothing but
    /// silence: of protected content, or of a process whose sound comes from
    /// a process that the capture does not carry. Told too early, the owner
    /// would turn down an app that nobody plays in its place.
    fn drain_captures(&mut self, stopped: impl Fn() -> bool) {
        let Self {
            playing,
            mixer,
            scratch,
            on_event,
            ..
        } = self;
        let now = Instant::now();
        playing.retain_mut(|source| {
            let Playing { feed, capture } = source;
            let pid = feed.pid;
            let Ok(news) = drain_into(feed, capture, mixer, scratch, now, &stopped) else {
                // Cut, with what still fades out: nothing says what a
                // capture that broke delivered last.
                mixer.remove(pid);
                on_event(Event::Failed { pid });
                return false;
            };
            if news.started {
                on_event(Event::Started { pid });
            }
            if news.tripped {
                on_event(Event::Tripped {
                    pid,
                    settled: news.settled,
                });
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

/// What came since the thread last looked, as it is applied: each list of
/// sources without the processes that the newest one does not name.
///
/// Such a process is dropped in the end whatever the lists before say. Named
/// in one of them only, it would be asked a capture of that the next step
/// takes away again while Windows is still opening it.
fn passes(mut commands: Vec<Command>) -> Vec<Command> {
    let newest = commands.iter().rev().find_map(|command| match command {
        Command::Sources(sources) => Some(sources.clone()),
        _ => None,
    });
    let Some(newest) = newest else {
        return commands;
    };
    let stays = |source: &Source| newest.iter().any(|named| named.pid == source.pid);
    for command in &mut commands {
        if let Command::Sources(sources) = command {
            sources.retain(stays);
        }
    }
    commands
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
    use windows::Win32::Foundation::E_UNEXPECTED;

    use super::*;
    use crate::limiter::CEILING;

    fn source(pid: u32, gain: f32) -> Source {
        Source { pid, gain }
    }

    /// A command as a test can compare it.
    #[derive(Debug, PartialEq)]
    enum Said {
        Sources(Vec<Source>),
        Arm(u32, f32, Option<f32>),
        Rekey(u32, f32),
        Disarm(u32),
    }

    fn said(commands: Vec<Command>) -> Vec<Said> {
        let said = |command| match command {
            Command::Sources(sources) => Said::Sources(sources),
            Command::Arm { pid, level, from } => Said::Arm(pid, level, from),
            Command::Rekey { pid, level } => Said::Rekey(pid, level),
            Command::Disarm { pid, .. } => Said::Disarm(pid),
        };
        commands.into_iter().map(said).collect()
    }

    fn lists(lists: Vec<Vec<Source>>) -> Vec<Command> {
        lists.into_iter().map(Command::Sources).collect()
    }

    fn listed(lists: Vec<Vec<Source>>) -> Vec<Said> {
        lists.into_iter().map(Said::Sources).collect()
    }

    #[test]
    fn the_thread_gets_every_list_in_the_order_it_was_wanted() {
        let shared = Shared::default();
        assert!(shared.take().is_empty());

        // A process that is dropped and named again between two looks of the
        // thread must not pass for one that played on.
        shared.tell(Command::Sources(vec![source(1, 1.5), source(2, 2.0)]));
        shared.tell(Command::Sources(vec![source(2, 2.0)]));
        shared.tell(Command::Sources(vec![source(1, 1.5), source(2, 2.0)]));
        assert_eq!(
            said(shared.take()),
            listed(vec![
                vec![source(1, 1.5), source(2, 2.0)],
                vec![source(2, 2.0)],
                vec![source(1, 1.5), source(2, 2.0)],
            ])
        );
        // Taken is taken: the same list is not applied twice.
        assert!(shared.take().is_empty());

        // No sources at all is a list too, and ends every boost.
        shared.tell(Command::Sources(Vec::new()));
        assert_eq!(said(shared.take()), listed(vec![Vec::new()]));
    }

    #[test]
    fn everything_the_thread_is_told_keeps_its_place() {
        let shared = Shared::default();
        let (done, _confirmed) = mpsc::channel();
        // A source is named, armed, taken back and named again. Armed in
        // another order, the second one would play without anybody having
        // vouched for its level.
        shared.tell(Command::Sources(vec![source(1, 1.5)]));
        shared.tell(Command::Arm {
            pid: 1,
            level: 2.0e-6,
            from: Some(0.8),
        });
        shared.tell(Command::Rekey {
            pid: 1,
            level: 1.5e-6,
        });
        shared.tell(Command::Disarm { pid: 1, done });
        shared.tell(Command::Sources(Vec::new()));
        shared.tell(Command::Sources(vec![source(1, 1.5)]));
        let expected = [
            Said::Sources(vec![source(1, 1.5)]),
            Said::Arm(1, 2.0e-6, Some(0.8)),
            Said::Rekey(1, 1.5e-6),
            Said::Disarm(1),
            Said::Sources(Vec::new()),
            Said::Sources(vec![source(1, 1.5)]),
        ];
        // And nothing but the lists is changed on the way to being applied.
        assert_eq!(said(passes(shared.take())), expected);
        assert!(shared.take().is_empty());
    }

    #[test]
    fn a_thread_that_has_ended_answers_nobody() {
        let shared = Shared::default();
        let (done, confirmed) = mpsc::channel();
        shared.tell(Command::Disarm { pid: 1, done });
        // Still waited for: the thread may get to it.
        assert_eq!(confirmed.try_recv(), Err(mpsc::TryRecvError::Empty));
        {
            let _closing = Closing(&shared);
        }
        // Whoever waits sees that no answer will come, instead of waiting
        // for the whole of its patience.
        assert_eq!(confirmed.try_recv(), Err(mpsc::TryRecvError::Disconnected));
        assert!(shared.take().is_empty());

        // And what is said afterwards is not kept for nobody.
        let (done, confirmed) = mpsc::channel();
        shared.tell(Command::Disarm { pid: 1, done });
        shared.tell(Command::Sources(vec![source(1, 1.5)]));
        assert_eq!(confirmed.try_recv(), Err(mpsc::TryRecvError::Disconnected));
        assert!(shared.take().is_empty());
    }

    #[test]
    fn a_process_the_newest_list_drops_is_not_started_on_the_way() {
        assert!(passes(Vec::new()).is_empty());
        assert_eq!(
            said(passes(lists(vec![vec![source(1, 1.5)]]))),
            listed(vec![vec![source(1, 1.5)]])
        );
        let wanted = vec![
            vec![source(1, 1.0), source(2, 2.0)],
            vec![source(2, 2.5)],
            vec![source(1, 1.0), source(2, 2.5), source(3, 3.0)],
            vec![source(2, 2.0), source(1, 1.5)],
        ];
        assert_eq!(
            said(passes(lists(wanted))),
            listed(vec![
                vec![source(1, 1.0), source(2, 2.0)],
                // 1 is still cut here and captured anew in the next step.
                vec![source(2, 2.5)],
                vec![source(1, 1.0), source(2, 2.5)],
                vec![source(2, 2.0), source(1, 1.5)],
            ])
        );
        // What the newest list ends is ended at the first step.
        assert_eq!(
            said(passes(lists(vec![
                vec![source(1, 1.0), source(2, 2.0)],
                Vec::new()
            ]))),
            listed(vec![Vec::new(), Vec::new()])
        );
    }

    #[test]
    fn what_is_said_about_a_process_stays_between_the_lists_that_are_cut() {
        let (done, _confirmed) = mpsc::channel();
        let commands = vec![
            Command::Sources(vec![source(1, 1.0), source(2, 2.0)]),
            Command::Arm {
                pid: 2,
                level: 1.0e-6,
                from: None,
            },
            Command::Disarm { pid: 2, done },
            Command::Sources(vec![source(1, 1.0)]),
        ];
        assert_eq!(
            said(passes(commands)),
            [
                Said::Sources(vec![source(1, 1.0)]),
                // Said about a process that is no source: it changes nothing,
                // and whoever waits for the answer still gets one.
                Said::Arm(2, 1.0e-6, None),
                Said::Disarm(2),
                Said::Sources(vec![source(1, 1.0)]),
            ]
        );
        // Without a list among them, nothing is cut.
        let only = vec![Command::Arm {
            pid: 2,
            level: 1.0e-6,
            from: None,
        }];
        assert_eq!(said(passes(only)), [Said::Arm(2, 1.0e-6, None)]);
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

    const RATE: u32 = 48_000;
    /// What a device asks for at a time, and what a capture delivers at a time.
    const PERIOD: usize = 480;
    /// Packets that the wait after arming lasts, packets after which a loud
    /// packet trips a source that has not settled, and packets after which a
    /// source has come in and the mix has collected its reserve.
    const SETTLE: usize = 10;
    const SETTLE_LIMIT: usize = 50;
    const WARM: usize = 10;
    /// Packets for which the larger level counts after a change of the level.
    const HOLD: usize = 15;
    /// The level of the sessions of a source at full level.
    const LEVEL: f32 = 2.0e-6;
    const PID: u32 = 7;

    /// A source next to the mix it plays into.
    struct Stage {
        feed: Feed,
        mixer: Mixer,
        /// Channels of the device, and so of the capture.
        channels: usize,
    }

    impl Stage {
        fn new(gain: f32) -> Self {
            Self::wide(gain, 2)
        }

        /// A stage on a device with `channels` channels.
        fn wide(gain: f32, channels: usize) -> Self {
            Self {
                feed: Feed::new(PID, gain, RATE, channels),
                mixer: Mixer::new(RATE, channels, PERIOD),
                channels,
            }
        }

        /// Hands over a packet, lets the device take its share and returns
        /// the news of the packet and what the device played.
        fn hand(&mut self, packet: &mut [f32]) -> (News, Vec<f32>) {
            let news = self.feed.sound(packet, &mut self.mixer);
            let mut out = vec![9.0; PERIOD * self.channels];
            self.mixer.render(&mut out);
            (news, out)
        }

        /// Hands over a packet in which every sample is `value`, see
        /// [`Self::hand`].
        fn round(&mut self, value: f32) -> (News, Vec<f32>) {
            self.hand(&mut vec![value; PERIOD * self.channels])
        }

        /// Everything the device plays in `rounds` rounds of such packets.
        fn play(&mut self, rounds: usize, value: f32) -> Vec<f32> {
            (0..rounds).flat_map(|_| self.round(value).1).collect()
        }

        fn arm(&mut self, level: f32) {
            self.feed.arm(level, None, Instant::now(), &mut self.mixer);
        }

        /// Arms the source as one whose sessions were at `from` until they
        /// were written.
        fn arm_from(&mut self, level: f32, from: f32) {
            self.arm_from_at(level, from, Instant::now());
        }

        /// The same at the moment `now`.
        fn arm_from_at(&mut self, level: f32, from: f32, now: Instant) {
            self.feed.arm(level, Some(from), now, &mut self.mixer);
        }

        /// A source at `gain` that is armed at [`LEVEL`], has settled and is
        /// heard. Its app plays a constant `value` of full scale.
        fn playing(gain: f32, value: f32) -> Self {
            let mut stage = Self::new(gain);
            stage.arm(LEVEL);
            stage.play(SETTLE + WARM, value * LEVEL);
            stage
        }
    }

    fn silent(heard: &[f32]) -> bool {
        heard.iter().all(|sample| *sample == 0.0)
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() <= 1e-4
    }

    #[test]
    fn nothing_of_a_source_is_played_before_it_is_armed() {
        let mut stage = Stage::new(2.0);
        // Its capture is open, and the app is heard through it at its own
        // level: nobody has turned it down yet.
        for value in [0.5, -1.0, 1.0e-6, 3.0e-7] {
            assert!(silent(&stage.play(50, value)), "{value}");
        }
        // Not through a gain either, or through silence in between.
        stage.feed.set_gain(4.0, &mut stage.mixer);
        stage.feed.silence(PERIOD, &mut stage.mixer);
        assert!(silent(&stage.play(50, 0.5)));
        assert!(stage.mixer.render(&mut [9.0; 64]));
    }

    #[test]
    fn a_source_is_reported_when_it_is_first_heard_and_only_then() {
        let mut stage = Stage::new(1.5);
        assert_eq!(stage.round(0.0).0, News::default());
        stage.feed.silence(PERIOD, &mut stage.mixer);
        let heard = News {
            started: true,
            tripped: false,
            settled: false,
        };
        assert_eq!(stage.round(0.25).0, heard);
        // Once: a pause and what follows it are nothing new.
        assert_eq!(stage.round(0.25).0, News::default());
        assert_eq!(stage.round(0.0).0, News::default());
        assert_eq!(stage.round(0.25).0, News::default());
        // Reported or not, nothing of it was played.
        assert!(stage.mixer.render(&mut [9.0; 64]));
    }

    #[test]
    fn an_armed_source_is_played_at_its_gain_over_the_level_of_its_sessions() {
        // The app plays 0.2 of full scale. Its sessions are at two
        // millionths, which is what arrives; the source is at 150 %.
        let mut stage = Stage::new(1.5);
        stage.arm(LEVEL);
        let settling = stage.play(SETTLE, 0.2 * LEVEL);
        assert!(silent(&settling), "nothing while the level settles");
        let heard = stage.play(WARM, 0.2 * LEVEL);
        assert!(heard.iter().all(|sample| (0.0..=0.3001).contains(sample)));
        let steady = stage.play(4, 0.2 * LEVEL);
        assert!(
            steady.iter().all(|sample| close(*sample, 0.3)),
            "0.2 at 150 %"
        );

        // The same app at 400 % of a session at nothing, where the factor is
        // a million: gain over level, whatever the level.
        let mut stage = Stage::new(4.0);
        stage.arm(1.0e-6);
        stage.play(SETTLE + WARM, 0.2 * 1.0e-6);
        let steady = stage.play(4, 0.2 * 1.0e-6);
        assert!(steady.iter().all(|sample| close(*sample, 0.8)));
    }

    #[test]
    fn a_sound_in_one_channel_of_the_device_is_played_in_that_channel_at_gain_over_level() {
        for (channels, only) in [(8, 5), (6, 5), (6, 2), (2, 1), (1, 0)] {
            // The app plays 0.2 of full scale for one speaker and nothing for
            // the others. Its sessions are at two millionths, the source at
            // 150 %.
            let packet = |value: f32| {
                let mut packet = vec![0.0; PERIOD * channels];
                for frame in packet.chunks_exact_mut(channels) {
                    frame[only] = value;
                }
                packet
            };
            let mut stage = Stage::wide(1.5, channels);
            stage.arm(LEVEL);
            let mut heard = Vec::new();
            for _ in 0..SETTLE + WARM + 4 {
                let (news, out) = stage.hand(&mut packet(0.2 * LEVEL));
                assert!(!news.tripped);
                heard = out;
            }
            // 0.2 at 150 % in the channel it was made for, and not a trace
            // of it in another one.
            for frame in heard.chunks_exact(channels) {
                for (at, sample) in frame.iter().enumerate() {
                    if at == only {
                        assert!(close(*sample, 0.3), "{only} of {channels}: {sample}");
                    } else {
                        assert_eq!(*sample, 0.0, "{at} of {channels}, sound in {only}");
                    }
                }
            }
            // And a session that is not at its level trips the source from
            // that channel alone.
            assert!(stage.hand(&mut packet(0.2)).0.tripped);
        }
    }

    #[test]
    fn what_was_captured_before_arming_is_never_played() {
        let mut stage = Stage::new(1.0);
        // The app at its own level, right up to the moment it is turned down.
        assert!(silent(&stage.play(20, 0.7)));
        stage.arm(LEVEL);
        // What is still on its way through Windows is as loud as before, and
        // what follows is on its way down. Every one of these is beyond what
        // an app can be at the level, the last still fifty times: none is
        // played, none trips the source, and each begins the wait anew.
        for value in [0.7, 0.7, 0.3, 0.01, 1.0e-4] {
            let (news, heard) = stage.round(value);
            assert!(!news.tripped, "{value}: the source has not settled");
            assert!(silent(&heard), "{value}");
        }
        // The whole wait follows the last of them. A source that played by
        // now would be heard here: the mix needs two packets of it.
        for at in 0..SETTLE {
            let (news, heard) = stage.round(0.5 * LEVEL);
            assert!(!news.tripped && silent(&heard), "packet {at}");
        }
        assert!(
            silent(&stage.round(0.5 * LEVEL).1),
            "one packet is no reserve"
        );
        // Only what was captured at the level that was vouched for.
        let heard = stage.play(WARM + 4, 0.5 * LEVEL);
        assert!(heard.iter().any(|sample| *sample != 0.0));
        assert!(heard.iter().all(|sample| (0.0..=0.5001).contains(sample)));
        assert!(close(heard[heard.len() - 1], 0.5));
    }

    #[test]
    fn sound_at_the_old_level_is_not_played_however_long_it_goes_on_after_arming() {
        // 200 ms of the app at its own level arrive after the arming,
        // twice the wait. Nothing says how much Windows can have on its way
        // on another computer, so the wait must not end on time alone.
        let mut stage = Stage::new(1.5);
        stage.arm(LEVEL);
        for at in 0..20 {
            let (news, heard) = stage.round(0.4);
            assert!(!news.tripped && silent(&heard), "packet {at}");
        }
        // What follows at the level is played, after the whole wait.
        assert!(silent(&stage.play(SETTLE, 0.2 * LEVEL)));
        let heard = stage.play(WARM + 4, 0.2 * LEVEL);
        assert!(heard.iter().all(|sample| (0.0..=0.3001).contains(sample)));
        assert!(close(heard[heard.len() - 1], 0.3));
    }

    #[test]
    fn a_source_whose_sessions_never_arrive_at_the_level_is_tripped() {
        let mut stage = Stage::new(1.5);
        stage.arm(LEVEL);
        // Somebody else holds a session at an audible level.
        for at in 0..SETTLE_LIMIT - 1 {
            let (news, heard) = stage.round(0.4);
            assert!(!news.tripped && silent(&heard), "packet {at}");
        }
        // Half a second after arming the owner hears of it, as of any trip,
        // and that the source never came to be played.
        let (news, heard) = stage.round(0.4);
        assert!(news.tripped && !news.settled && silent(&heard));
        // Once, and nothing of the source is played, also not what is quiet
        // enough afterwards.
        let (news, heard) = stage.round(0.4);
        assert!(!news.tripped && silent(&heard));
        assert!(silent(&stage.play(SETTLE + WARM, 0.2 * LEVEL)));
        // Armed again, it has all of its time again.
        stage.arm(LEVEL);
        assert!(!stage.round(0.4).0.tripped);
        stage.play(SETTLE + WARM, 0.2 * LEVEL);
        assert!(close(stage.round(0.2 * LEVEL).1[0], 0.3));
    }

    #[test]
    fn the_packet_that_trips_a_source_adds_nothing_to_the_mix() {
        let mut stage = Stage::playing(1.5, 0.2);
        assert!(close(stage.round(0.2 * LEVEL).1[0], 0.3));
        // Somebody sets the session to 100 % in another mixer. What arrives
        // is the app as it is, and would be played 750 000 times as loud.
        let (news, heard) = stage.round(0.2);
        // It is told as a source that was played, which it was.
        assert!(news.tripped && news.settled && !news.started);
        let mut rest = heard;
        // The sound goes on as loud as it was set: it never trips again, and
        // nothing of it is played.
        for _ in 0..20 {
            let (news, heard) = stage.round(0.2);
            assert_eq!(news, News::default());
            rest.extend(heard);
        }
        // What the mix held from before fades out. Nothing is louder than
        // the source was, let alone at the ceiling a limiter would hold a
        // packet at that was amplified.
        let mut last = 0.3001;
        for sample in rest.iter().step_by(2) {
            assert!((0.0..=last).contains(sample), "{last} then {sample}");
            last = *sample;
        }
        assert!(last < CEILING / 2.0);
        assert!(silent(&rest[PERIOD * 4..]));
        // Not even when it is quiet enough again.
        assert!(silent(&stage.play(50, 0.2 * LEVEL)));
    }

    #[test]
    fn a_long_packet_whose_end_trips_the_source_is_dropped_from_its_beginning() {
        let mut stage = Stage::playing(1.5, 0.2);
        // 30 ms in one packet, as after a thread that was late: 1440 frames,
        // more than the 1024 a packet was once cut into. It is the app twice
        // as loud as before, and in its last frame the session is at a
        // level that somebody else gave it.
        const FRAMES: usize = 1440;
        let mut captured = vec![0.4 * LEVEL; FRAMES * 2];
        captured[FRAMES * 2 - 1] = 0.4;
        let bytes: Vec<u8> = captured.iter().flat_map(|s| s.to_ne_bytes()).collect();
        let mut scratch = vec![
            0.0;
            capture::packet_room(crate::format::OutputFormat {
                sample_rate: RATE,
                channels: 2,
                mask: 0x3,
            })
        ];

        let (feed, mixer) = (&mut stage.feed, &mut stage.mixer);
        let mut handed = Vec::new();
        let mut take = |packet: Packet| match packet {
            Packet::Sound(samples) => {
                let news = feed.sound(samples, mixer);
                handed.push((news, samples.to_vec()));
            }
            Packet::Silence(_) => panic!("the packet holds sound"),
        };
        // SAFETY: `bytes` holds `FRAMES` frames of two floats.
        unsafe { capture::deliver(bytes.as_ptr(), FRAMES, 2, false, &mut scratch, &mut take) }
            .unwrap();

        // Looked at once, as a whole: it trips, and not one sample of it was
        // multiplied on the way.
        assert_eq!(handed.len(), 1);
        assert!(handed[0].0.tripped);
        assert_eq!(handed[0].1, captured);
        // What is heard afterwards is the sound from before, fading: never
        // the 0.6 that the beginning of the packet would have been.
        let rest = stage.play(20, 0.4 * LEVEL);
        assert!(rest.iter().all(|sample| (0.0..=0.3001).contains(sample)));
        assert!(silent(&rest[PERIOD * 4..]));
    }

    #[test]
    fn a_tripped_source_plays_again_once_it_is_armed_again() {
        let mut stage = Stage::playing(1.0, 0.4);
        assert!(stage.round(0.4).0.tripped);
        assert!(silent(&stage.play(30, 0.4 * LEVEL)[PERIOD * 4..]));

        // The owner has put the session right and says so, at another level.
        stage.arm(1.0e-6);
        assert!(silent(&stage.play(SETTLE, 0.4 * 1.0e-6)));
        stage.play(WARM, 0.4 * 1.0e-6);
        assert!(close(stage.round(0.4 * 1.0e-6).1[0], 0.4));
    }

    #[test]
    fn a_disarmed_source_fades_out_and_plays_nothing_more() {
        let mut stage = Stage::playing(2.0, 0.2);
        stage.feed.disarm(&mut stage.mixer);
        // The session gets its level back right after this.
        let rest = stage.play(30, 0.2);
        let mut last = 0.4001;
        for sample in rest.iter().step_by(2) {
            assert!((0.0..=last).contains(sample), "{last} then {sample}");
            last = *sample;
        }
        assert!(silent(&rest[PERIOD * 4..]));
        // It was not tripped by it either: nobody vouched for a level.
        assert_eq!(stage.round(0.2).0, News::default());
    }

    #[test]
    fn a_gain_that_is_set_before_arming_is_the_one_a_source_starts_with() {
        let mut stage = Stage::new(1.0);
        stage.feed.set_gain(3.0, &mut stage.mixer);
        stage.arm(LEVEL);
        stage.play(SETTLE + WARM, 0.1 * LEVEL);
        assert!(close(stage.round(0.1 * LEVEL).1[0], 0.3));
        // And one that is set while it plays is moved to.
        stage.feed.set_gain(1.0, &mut stage.mixer);
        stage.play(4, 0.1 * LEVEL);
        assert!(close(stage.round(0.1 * LEVEL).1[0], 0.1));
    }

    #[test]
    fn a_source_that_was_told_the_level_before_is_played_at_its_gain_over_that_level() {
        // The app plays 0.2 of full scale, its sessions were at full level
        // until a moment ago, and the source is at 150 %. What arrives
        // after the arming is the app as it was, and is played as that:
        // the mix needs two packets of it, and it comes in over a fade.
        let mut stage = Stage::new(1.5);
        stage.arm_from(LEVEL, 1.0);
        let heard = stage.play(WARM, 0.2);
        assert!(heard.iter().any(|sample| *sample != 0.0));
        assert!(heard.iter().all(|sample| (0.0..=0.3001).contains(sample)));
        // Gain over the level before. Gain over the level it was armed at
        // would be 150 000, and the limiter at its ceiling.
        let steady = stage.play(4, 0.2);
        assert!(
            steady.iter().all(|sample| close(*sample, 0.3)),
            "0.2 at 150 %"
        );

        // The level arrives, and the app is as loud as it was: gain over
        // the level now, from the first frame of the packet it arrives
        // in. In between is the millisecond over which the two factors
        // are blended, and no hole.
        let over = stage.play(4, 0.2 * LEVEL);
        assert!(over.iter().all(|sample| (0.0..=0.3001).contains(sample)));
        let lower = |sample: &&f32| !close(**sample, 0.3);
        let dip = over.iter().step_by(2).filter(lower).count();
        assert!((1..RATE as usize / 1000).contains(&dip), "{dip} frames");
        assert!(over.iter().all(|sample| *sample > 0.001));
        let steady = stage.play(SETTLE - 4, 0.2 * LEVEL);
        assert!(steady.iter().all(|sample| close(*sample, 0.3)));
        // And after the wait what is as loud as before trips the source.
        let (news, _) = stage.round(0.2);
        assert!(news.tripped && news.settled);

        // Sessions that were at a half, and a source at 200 %.
        let mut stage = Stage::new(2.0);
        stage.arm_from(LEVEL, 0.5);
        stage.play(WARM, 0.1);
        let steady = stage.play(4, 0.1);
        assert!(steady.iter().all(|sample| close(*sample, 0.4)));
    }

    #[test]
    fn sound_at_the_level_before_that_returns_after_the_level_seemed_to_arrive_is_played_on() {
        let mut stage = Stage::new(1.5);
        stage.arm_from(LEVEL, 1.0);
        stage.play(WARM, 0.2);
        // The app stops for 20 ms into a floor that is where its level
        // would be, which is taken for the level, and then goes on as loud
        // as it was: its sessions are not at the level yet.
        let mut heard = stage.play(2, 0.2 * LEVEL);
        for at in 0..WARM {
            let (news, out) = stage.round(0.2);
            assert_eq!(news, News::default(), "packet {at}: it trips nothing");
            heard.extend(out);
        }
        // It is played as the app at the level before again, and nothing
        // was louder than that on the way.
        assert!(heard.iter().all(|sample| (0.0..=0.3001).contains(sample)));
        let steady = stage.play(4, 0.2);
        assert!(steady.iter().all(|sample| close(*sample, 0.3)));

        // Then the level arrives. Until it has been there for the whole
        // wait, what is loud is still the level before, and after that it
        // trips the source as one that has settled.
        stage.play(SETTLE - 1, 0.2 * LEVEL);
        assert_eq!(stage.round(0.2).0, News::default());
        stage.play(SETTLE, 0.2 * LEVEL);
        let (news, _) = stage.round(0.2);
        assert!(news.tripped && news.settled);
    }

    #[test]
    fn a_change_of_the_level_right_after_it_arrived_does_not_interrupt_the_source() {
        let mut stage = Stage::new(1.5);
        stage.arm_from(LEVEL, 1.0);
        stage.play(WARM, 0.2);
        // The level arrives, and what the blend took of it has been played
        // 40 ms later. The source has not settled by then.
        stage.play(SETTLE - 1, 0.2 * LEVEL);
        assert!(close(stage.round(0.2 * LEVEL).1[0], 0.3));
        // Somebody moves the slider on. The source is not started over
        // for that, as one that still played the level before would be:
        // it plays on without a gap.
        let mut stage = Stage::new(1.5);
        stage.arm_from(LEVEL, 1.0);
        stage.play(WARM, 0.2);
        stage.play(SETTLE - 1, 0.2 * LEVEL);
        stage.feed.rekey(1.0e-6, &mut stage.mixer);
        let heard = stage.play(WARM, 0.2 * LEVEL);
        assert!(heard.iter().all(|sample| close(*sample, 0.3)));
    }

    #[test]
    fn the_level_before_is_gone_by_for_a_second_after_the_arming_and_no_longer() {
        assert_eq!(BRIDGE_LIMIT, Duration::from_secs(1));
        let armed = Instant::now();
        let just_before = armed + BRIDGE_LIMIT - Duration::from_millis(1);

        // A source whose app pauses right after the arming, and whose
        // capture delivers nothing for as long: no sound and no silence,
        // so no frame by which the wait could have gone on.
        let mut stage = Stage::new(1.5);
        stage.arm_from_at(LEVEL, 1.0, armed);
        stage.play(WARM, 0.2);
        // Within the second the level before is in force, however often
        // that is asked.
        stage.feed.expire(armed, &mut stage.mixer);
        stage.feed.expire(just_before, &mut stage.mixer);
        assert!(stage.feed.intake.bridges());
        assert!(stage.play(4, 0.2).iter().all(|sample| close(*sample, 0.3)));
        // After it, it is not: what was played fades out, and sound that is
        // as loud as before is thrown away like that of a source that was
        // told no level before, and trips it as such in the end.
        stage.feed.expire(armed + BRIDGE_LIMIT, &mut stage.mixer);
        assert!(!stage.feed.intake.bridges());
        assert_eq!(stage.feed.bridged, None);
        let mut rest = Vec::new();
        for at in WARM + 4..SETTLE_LIMIT - 1 {
            let (news, heard) = stage.round(0.2);
            assert_eq!(news, News::default(), "packet {at}");
            rest.extend(heard);
        }
        // It does not end in a step, and nothing is louder than it was.
        let mut last = 0.3001;
        for sample in rest.iter().step_by(2) {
            assert!((0.0..=last).contains(sample), "{last} then {sample}");
            last = *sample;
        }
        let fading = |sample: &f32| (0.05..0.25).contains(sample);
        assert!(rest.iter().any(fading), "it ends in a step");
        assert!(silent(&rest[PERIOD * 4..]));
        let (news, _) = stage.round(0.2);
        assert!(news.tripped && !news.settled);

        // The sessions were moved by somebody else meanwhile, and what
        // returns after the pause is twice as loud as the level before
        // would make it. Nothing of it is played at one over that level.
        let mut stage = Stage::new(1.5);
        stage.arm_from_at(LEVEL, 0.5, armed);
        stage
            .feed
            .expire(armed + Duration::from_secs(60), &mut stage.mixer);
        assert!(silent(&stage.play(WARM, 0.2)));

        // A source whose level arrived before the pause plays on as it
        // does, without a gap. It has nothing to go back to: what is as
        // loud as before ends what it plays, and trips nothing yet.
        let mut stage = Stage::new(1.5);
        stage.arm_from_at(LEVEL, 1.0, armed);
        stage.play(WARM, 0.2);
        stage.play(4, 0.2 * LEVEL);
        stage.feed.expire(armed + BRIDGE_LIMIT, &mut stage.mixer);
        let heard = stage.play(SETTLE - 5, 0.2 * LEVEL);
        assert!(heard.iter().all(|sample| close(*sample, 0.3)));
        let (news, heard) = stage.round(0.2);
        assert_eq!(news, News::default());
        let mut rest = heard;
        rest.extend(stage.play(SETTLE, 0.2 * LEVEL));
        assert!(rest.iter().all(|sample| (0.0..=0.3001).contains(sample)));
        assert!(silent(&rest[PERIOD * 4..PERIOD * 2 * SETTLE]));

        // Asked once it is over, it changes nothing: not for a source that
        // has settled, not for one that was armed without a level before,
        // and not for one that was armed again since.
        let mut stage = Stage::playing(1.5, 0.2);
        stage
            .feed
            .expire(armed + Duration::from_secs(60), &mut stage.mixer);
        assert!(
            stage
                .play(4, 0.2 * LEVEL)
                .iter()
                .all(|sample| close(*sample, 0.3))
        );
        let mut stage = Stage::new(1.5);
        stage.arm_from_at(LEVEL, 1.0, armed);
        stage.play(WARM, 0.2);
        let again = armed + Duration::from_secs(5);
        stage.arm_from_at(LEVEL, 1.0, again);
        stage.play(WARM, 0.2);
        stage
            .feed
            .expire(again + Duration::from_millis(999), &mut stage.mixer);
        assert!(stage.feed.intake.bridges());
        assert!(stage.play(4, 0.2).iter().all(|sample| close(*sample, 0.3)));
        // A clock that reads earlier than at the arming ends nothing.
        stage.feed.expire(armed, &mut stage.mixer);
        assert!(stage.feed.intake.bridges());
        // And an arming without a level before has no limit to run into
        // that an earlier one left behind.
        stage.feed.arm(LEVEL, None, again, &mut stage.mixer);
        assert_eq!(stage.feed.bridged, None);
        stage.arm_from_at(LEVEL, 1.0, again);
        stage.feed.disarm(&mut stage.mixer);
        assert_eq!(stage.feed.bridged, None);
    }

    #[test]
    fn a_bridged_source_whose_sessions_never_arrive_at_the_level_is_tripped() {
        let mut stage = Stage::new(1.5);
        stage.arm_from(LEVEL, 1.0);
        // Somebody else holds its sessions where they were: for half a
        // second the copy is played next to the app.
        let mut last = Vec::new();
        for at in 0..SETTLE_LIMIT - 1 {
            let (news, heard) = stage.round(0.2);
            assert!(!news.tripped, "packet {at}");
            last = heard;
        }
        assert!(last.iter().all(|sample| close(*sample, 0.3)));
        // Then the owner hears of it, as of a source that never settled,
        // and what was played of it fades out.
        let (news, heard) = stage.round(0.2);
        assert!(news.tripped && !news.settled);
        let mut rest = heard;
        rest.extend(stage.play(20, 0.2));
        assert!(rest.iter().all(|sample| (0.0..=0.3001).contains(sample)));
        assert!(silent(&rest[PERIOD * 4..]));
    }

    #[test]
    fn a_bridge_that_is_given_up_fades_out_and_the_source_waits_in_silence() {
        // By a packet that cannot be the app at the level before, and by a
        // change of the level.
        for rekeyed in [false, true] {
            let mut stage = Stage::new(1.5);
            stage.arm_from(LEVEL, 1.0);
            stage.play(WARM, 0.2);
            assert!(close(stage.round(0.2).1[0], 0.3));
            // The level that the sessions are at in the end.
            let level = if rekeyed { 1.0e-6 } else { LEVEL };
            let mut rest = if rekeyed {
                stage.feed.rekey(level, &mut stage.mixer);
                Vec::new()
            } else {
                let (news, heard) = stage.round(4.5);
                assert_eq!(news, News::default(), "it trips nothing");
                heard
            };
            // What is loud from here on is thrown away, as for a source
            // that was told no level before. What the mix held fades out:
            // it does not end in a step, and nothing is louder than it was.
            rest.extend(stage.play(20, 0.2));
            let mut last = 0.3001;
            for sample in rest.iter().step_by(2) {
                assert!((0.0..=last).contains(sample), "{last} then {sample}");
                last = *sample;
            }
            let fading = |sample: &f32| (0.05..0.25).contains(sample);
            assert!(rest.iter().any(fading), "{rekeyed}: it ends in a step");
            assert!(silent(&rest[PERIOD * 4..]), "{rekeyed}");
            // The source is still armed, and plays once the level is there
            // for the whole wait: with a queue of its own, from nothing.
            assert!(silent(&stage.play(SETTLE, 0.2 * level)), "{rekeyed}");
            stage.play(WARM, 0.2 * level);
            assert!(close(stage.round(0.2 * level).1[0], 0.3), "{rekeyed}");
        }
    }

    /// Stands in for a capture: what waits in it, oldest first.
    #[derive(Default)]
    struct Backlog {
        waiting: Vec<Vec<f32>>,
        broken: bool,
        /// Packets that one go takes at the most; without it, all of them.
        per_go: Option<usize>,
        /// Whether a packet like the last arrives for every one that is
        /// taken, so that it never runs empty.
        endless: bool,
        /// Goes that were made at it.
        goes: usize,
    }

    impl Backlog {
        /// Lets `packets` packets arrive in which every sample is `value`.
        fn arrive(&mut self, packets: usize, value: f32) {
            let packet = vec![value; PERIOD * 2];
            self.waiting.extend(std::iter::repeat_n(packet, packets));
        }
    }

    impl Tap for Backlog {
        fn drain(
            &mut self,
            _scratch: &mut [f32],
            mut take: impl FnMut(Packet),
        ) -> windows::core::Result<Drained> {
            if self.broken {
                return Err(windows::core::Error::from(E_UNEXPECTED));
            }
            self.goes += 1;
            // Like a capture: it is asked whether something waits before
            // each packet, and not any more once the go is at its limit.
            for _ in 0..self.per_go.unwrap_or(usize::MAX) {
                if self.waiting.is_empty() {
                    return Ok(Drained::Empty);
                }
                let mut packet = self.waiting.remove(0);
                if self.endless {
                    self.waiting.push(packet.clone());
                }
                take(Packet::Sound(&mut packet));
            }
            Ok(Drained::More)
        }
    }

    impl Stage {
        /// Takes what waits in a capture, as the thread does in one turn, and
        /// lets the device take its share once.
        fn turn(&mut self, tap: &mut Backlog, stopped: bool) -> (News, Vec<f32>) {
            self.turn_at(tap, stopped, Instant::now())
        }

        /// A turn that the thread takes at `now`, see [`Self::turn`].
        fn turn_at(&mut self, tap: &mut Backlog, stopped: bool, now: Instant) -> (News, Vec<f32>) {
            let (feed, mixer) = (&mut self.feed, &mut self.mixer);
            let news = drain_into(feed, tap, mixer, &mut [], now, || stopped).unwrap();
            let mut out = vec![9.0; PERIOD * self.channels];
            self.mixer.render(&mut out);
            (news, out)
        }

        /// Lets `packets` packets arrive one by one, a turn for each, and
        /// returns whether one of them tripped the source and what was played.
        fn turns(&mut self, tap: &mut Backlog, packets: usize, value: f32) -> (bool, Vec<f32>) {
            let (mut tripped, mut heard) = (false, Vec::new());
            for _ in 0..packets {
                tap.arrive(1, value);
                let (news, out) = self.turn(tap, false);
                tripped |= news.tripped;
                heard.extend(out);
            }
            (tripped, heard)
        }
    }

    #[test]
    fn what_waits_in_a_capture_when_its_source_is_armed_is_thrown_away() {
        // The thread was held up for twice the wait after arming. All that
        // time the app played at its own level into the capture, then its
        // sessions were turned down, and now the thread hears of the arming.
        let (mut stage, mut tap) = (Stage::new(1.5), Backlog::default());
        tap.arrive(2 * SETTLE, 0.5);
        arm_open(
            &mut stage.feed,
            &mut tap,
            LEVEL,
            None,
            &mut stage.mixer,
            &mut [],
        )
        .unwrap();
        assert!(tap.waiting.is_empty());

        // What arrives from here on was captured at the level, and the wait
        // counts from here.
        let (tripped, heard) = stage.turns(&mut tap, SETTLE, 0.2 * LEVEL);
        assert!(!tripped && silent(&heard));
        let (tripped, heard) = stage.turns(&mut tap, WARM + 4, 0.2 * LEVEL);
        assert!(!tripped);
        assert!(heard.iter().all(|sample| (0.0..=0.3001).contains(sample)));
        assert!(close(heard[heard.len() - 1], 0.3));
    }

    #[test]
    fn a_go_at_a_capture_ends_a_level_before_that_is_a_second_old() {
        let armed = Instant::now();
        let bridging = || {
            let mut stage = Stage::new(1.5);
            stage.arm_from_at(LEVEL, 1.0, armed);
            stage
        };
        // The app paused right after the arming, and its capture delivered
        // nothing. Just short of a second later it plays again, at the
        // level before for all anybody knows: that is played.
        let (mut stage, mut tap) = (bridging(), Backlog::default());
        let early = armed + BRIDGE_LIMIT - Duration::from_millis(1);
        let mut heard = Vec::new();
        for _ in 0..WARM {
            tap.arrive(1, 0.2);
            heard.extend(stage.turn_at(&mut tap, false, early).1);
        }
        assert!(stage.feed.intake.bridges());
        assert!(close(heard[heard.len() - 1], 0.3));

        // A second after the arming the go itself ends that, before it
        // takes what waits: nothing of it is played at the level before.
        let (mut stage, mut tap) = (bridging(), Backlog::default());
        let late = armed + BRIDGE_LIMIT;
        let mut heard = Vec::new();
        for _ in 0..WARM {
            tap.arrive(1, 0.2);
            let (news, out) = stage.turn_at(&mut tap, false, late);
            assert!(!news.tripped, "{news:?}");
            heard.extend(out);
        }
        assert!(!stage.feed.intake.bridges());
        assert!(silent(&heard));
        // Also a go that finds the capture empty.
        let (mut stage, mut tap) = (bridging(), Backlog::default());
        stage.turn_at(&mut tap, false, late);
        assert!(!stage.feed.intake.bridges());
        assert_eq!(stage.feed.bridged, None);
    }

    #[test]
    fn a_trip_is_reported_with_whether_the_source_had_settled() {
        // A source that plays, and a session of its app that somebody set
        // to an audible level: the packet that shows it is one of several
        // that the thread takes in one go, and not the last.
        let (mut stage, mut tap) = (Stage::playing(1.5, 0.2), Backlog::default());
        tap.arrive(2, 0.2 * LEVEL);
        tap.arrive(1, 0.2);
        tap.arrive(2, 0.2 * LEVEL);
        let (news, _) = stage.turn(&mut tap, false);
        assert!(news.tripped && news.settled, "{news:?}");
        assert!(tap.waiting.is_empty());
        // Nothing more is said about it, whatever follows.
        tap.arrive(3, 0.2);
        assert_eq!(stage.turn(&mut tap, false).0, News::default());

        // A source whose sessions never came down to their level: half a
        // second after the arming the same packet says that it never
        // settled, in one go with what came before it.
        let (mut stage, mut tap) = (Stage::new(1.5), Backlog::default());
        stage.arm(LEVEL);
        tap.arrive(SETTLE_LIMIT - 1, 0.2);
        let (news, _) = stage.turn(&mut tap, false);
        assert!(news.started && !news.tripped && !news.settled, "{news:?}");
        tap.arrive(3, 0.2);
        let (news, _) = stage.turn(&mut tap, false);
        assert!(news.tripped && !news.settled, "{news:?}");

        // And a go in which nothing trips says neither.
        let (mut stage, mut tap) = (Stage::playing(1.5, 0.2), Backlog::default());
        tap.arrive(5, 0.2 * LEVEL);
        assert_eq!(stage.turn(&mut tap, false).0, News::default());
    }

    #[test]
    fn what_waits_in_a_capture_when_its_source_is_armed_is_not_bridged() {
        // As above, for a source that is told the level its sessions had:
        // what waits was captured at that level, but nobody knows how long
        // ago. Played, it would be the app from then, in front of the app
        // from now.
        let (mut stage, mut tap) = (Stage::new(1.5), Backlog::default());
        tap.arrive(2 * SETTLE, 0.5);
        arm_open(
            &mut stage.feed,
            &mut tap,
            LEVEL,
            Some(1.0),
            &mut stage.mixer,
            &mut [],
        )
        .unwrap();
        assert!(tap.waiting.is_empty());
        let (news, heard) = stage.turn(&mut tap, false);
        assert!(!news.tripped && silent(&heard));

        // What arrives from here on is played as the app at that level:
        // 0.2 at 150 %, and never the 0.75 that the 0.5 would have been.
        let (tripped, heard) = stage.turns(&mut tap, WARM, 0.2);
        assert!(!tripped);
        assert!(heard.iter().all(|sample| (0.0..=0.3001).contains(sample)));
        let (_, steady) = stage.turns(&mut tap, 4, 0.2);
        assert!(steady.iter().all(|sample| close(*sample, 0.3)));
    }

    #[test]
    fn without_that_a_quiet_passage_of_the_old_sound_would_be_played_at_full_scale() {
        // What waited was a quiet passage: the app at its own level, at
        // three millionths of full scale. Sound like that is within what the
        // gate allows at the level, so nothing tells it from sound at the
        // level, and it is thrown away with everything else that waits.
        let (mut stage, mut tap) = (Stage::new(1.5), Backlog::default());
        tap.arrive(SETTLE + 4, 3.0e-6);
        arm_open(
            &mut stage.feed,
            &mut tap,
            LEVEL,
            None,
            &mut stage.mixer,
            &mut [],
        )
        .unwrap();
        let (news, mut heard) = stage.turn(&mut tap, false);
        for _ in 0..3 {
            heard.extend(stage.turn(&mut tap, false).1);
        }
        assert!(!news.tripped && silent(&heard));

        // The same, armed as a source is whose capture holds nothing: the
        // passage passes for the wait, and the rest of it is played a
        // million times too loud, as far as the limiter lets it.
        let (mut stage, mut tap) = (Stage::new(1.5), Backlog::default());
        tap.arrive(SETTLE + 4, 3.0e-6);
        stage.arm(LEVEL);
        let (news, mut heard) = stage.turn(&mut tap, false);
        for _ in 0..3 {
            heard.extend(stage.turn(&mut tap, false).1);
        }
        assert!(!news.tripped, "nothing in it is beyond the gate");
        assert!(heard.iter().any(|sample| *sample > 0.9));
    }

    #[test]
    fn a_capture_is_emptied_at_arming_however_many_goes_that_takes() {
        // More waits than one go takes: a quiet passage of the app at its
        // own level, which nothing but throwing it away keeps from being
        // played.
        let (mut stage, mut tap) = (Stage::new(1.5), Backlog::default());
        tap.per_go = Some(4);
        tap.arrive(4 * (ARM_ROUNDS - 1), 3.0e-6);
        arm_open(
            &mut stage.feed,
            &mut tap,
            LEVEL,
            None,
            &mut stage.mixer,
            &mut [],
        )
        .unwrap();
        // All of it is gone, and it was seen to be: one more go than it
        // took to take the packets, which found nothing.
        assert!(tap.waiting.is_empty());
        assert_eq!(tap.goes, ARM_ROUNDS);
        let (tripped, heard) = stage.turns(&mut tap, SETTLE, 0.2 * LEVEL);
        assert!(!tripped && silent(&heard));
        let (_, heard) = stage.turns(&mut tap, WARM + 4, 0.2 * LEVEL);
        assert!(heard.iter().all(|sample| (0.0..=0.3001).contains(sample)));
        assert!(close(heard[heard.len() - 1], 0.3));

        // A go that ends at its limit with nothing left has not seen that
        // either, and another one follows it.
        let (mut stage, mut tap) = (Stage::new(1.5), Backlog::default());
        tap.per_go = Some(4);
        tap.arrive(4, 3.0e-6);
        arm_open(
            &mut stage.feed,
            &mut tap,
            LEVEL,
            None,
            &mut stage.mixer,
            &mut [],
        )
        .unwrap();
        assert_eq!(tap.goes, 2);
    }

    #[test]
    fn a_capture_that_is_never_seen_empty_arms_nothing() {
        let (mut stage, mut tap) = (Stage::new(1.5), Backlog::default());
        tap.per_go = Some(4);
        tap.endless = true;
        tap.arrive(4, 3.0e-6);
        // It gives up after a number of goes instead of going on for ever,
        // and what it could not throw away is not played on trust.
        assert!(
            arm_open(
                &mut stage.feed,
                &mut tap,
                LEVEL,
                None,
                &mut stage.mixer,
                &mut []
            )
            .is_err()
        );
        assert_eq!(tap.goes, ARM_ROUNDS);
        tap.endless = false;
        tap.waiting.clear();
        let (tripped, heard) = stage.turns(&mut tap, SETTLE + WARM + 4, 0.2 * LEVEL);
        assert!(!tripped && silent(&heard));

        // One packet too many for the goes there are is the same.
        let (mut stage, mut tap) = (Stage::new(1.5), Backlog::default());
        tap.per_go = Some(4);
        tap.arrive(4 * ARM_ROUNDS, 3.0e-6);
        assert!(
            arm_open(
                &mut stage.feed,
                &mut tap,
                LEVEL,
                None,
                &mut stage.mixer,
                &mut []
            )
            .is_err()
        );
        let (tripped, heard) = stage.turns(&mut tap, SETTLE + WARM + 4, 0.2 * LEVEL);
        assert!(!tripped && silent(&heard));
    }

    #[test]
    fn a_capture_that_breaks_while_its_source_is_armed_arms_nothing() {
        let (mut stage, mut tap) = (Stage::new(1.5), Backlog::default());
        tap.broken = true;
        assert!(
            arm_open(
                &mut stage.feed,
                &mut tap,
                LEVEL,
                None,
                &mut stage.mixer,
                &mut []
            )
            .is_err()
        );
        // Nobody knows what waits in it, so nothing of it is played.
        tap.broken = false;
        let (tripped, heard) = stage.turns(&mut tap, SETTLE + WARM, 0.2 * LEVEL);
        assert!(!tripped && silent(&heard));
    }

    #[test]
    fn a_booster_that_was_told_to_stop_takes_nothing_more_into_the_mix() {
        let (mut stage, mut tap) = (Stage::playing(2.0, 0.2), Backlog::default());
        let (_, heard) = stage.turns(&mut tap, 4, 0.2 * LEVEL);
        assert!(close(heard[heard.len() - 1], 0.4));

        // Its owner gave up waiting for the thread and gave the sessions
        // their level back. The thread comes to itself in the middle of a
        // turn: what waits is the app at its own level.
        tap.arrive(4, 0.2);
        let (news, mut heard) = stage.turn(&mut tap, true);
        assert_eq!(news, News::default(), "not even looked at");
        // Taken out all the same, so that the capture does not run full.
        assert!(tap.waiting.is_empty());
        // What the mix held from before runs out, and nothing follows it:
        // a hundred thousandth of those packets would be at the ceiling.
        heard.extend(stage.turn(&mut tap, true).1);
        heard.extend(stage.turn(&mut tap, true).1);
        assert!(heard.iter().all(|sample| (0.0..=0.4001).contains(sample)));
        assert!(silent(&stage.turn(&mut tap, true).1));
        // Asked, the same packets trip the source instead, as they should.
        stage.arm(LEVEL);
        stage.turns(&mut tap, SETTLE, 0.2 * LEVEL);
        tap.arrive(4, 0.2);
        assert!(stage.turn(&mut tap, false).0.tripped);
    }

    #[test]
    fn a_list_of_sources_is_known_by_its_number_once_the_thread_took_it_in() {
        let shared = Shared::default();
        assert_eq!(shared.applied(), 0);
        // The process 1 is named, armed, left out and named again.
        assert_eq!(shared.tell_sources(vec![source(1, 1.5)]), 1);
        shared.tell(Command::Arm {
            pid: 1,
            level: LEVEL,
            from: None,
        });
        assert_eq!(shared.tell_sources(vec![source(2, 1.5)]), 2);
        assert_eq!(shared.tell_sources(vec![source(1, 1.5), source(2, 1.5)]), 3);
        assert_eq!(shared.applied(), 0, "handed over, not taken in");

        // What the thread reports while it applies each of them. The first
        // capture of 1 lives while the number is 1, the second from 3 on:
        // an event about 1 with a number below 3 is about the first.
        let mut reported = Vec::new();
        for command in passes(shared.take()) {
            shared.applying(&command);
            reported.push(shared.applied());
        }
        assert_eq!(reported, [1, 1, 2, 3]);

        // A thread that has ended is handed nothing, and the count goes on.
        shared.close();
        assert_eq!(shared.tell_sources(Vec::new()), 4);
        assert!(shared.take().is_empty());
        assert_eq!(shared.applied(), 3);
    }

    #[test]
    fn one_capture_is_taken_over_at_a_time() {
        // Three captures that Windows has delivered, and one it has not.
        let mut waiting = vec![(1, None), (2, Some("a")), (3, Some("b")), (4, Some("c"))];
        let asked = std::cell::RefCell::new(Vec::new());
        let poll = |source: &(u32, Option<&'static str>)| {
            asked.borrow_mut().push(source.0);
            source.1
        };
        assert_eq!(
            take_answered(&mut waiting, poll),
            Some(((2, Some("a")), "a"))
        );
        // Those behind it were not asked: an answer is taken only once.
        assert_eq!(*asked.borrow(), [1, 2]);
        assert_eq!(waiting.len(), 3);
        assert!(take_answered(&mut waiting, poll).is_some());
        assert!(take_answered(&mut waiting, poll).is_some());
        assert_eq!(waiting, [(1, None)]);
        assert_eq!(take_answered(&mut waiting, poll), None);
        assert_eq!(take_answered(&mut Vec::new(), poll), None);
    }

    #[test]
    fn a_thread_that_ends_by_itself_says_so_also_when_it_panics() {
        let told = |owed: bool, panics: bool| {
            let (events, heard) = mpsc::channel();
            let thread = std::thread::spawn(move || {
                let on_event = move |event| events.send(event).unwrap();
                let _farewell = Farewell {
                    on_event: &on_event,
                    owed,
                };
                assert!(!panics, "stands for a bug in the thread of a booster");
            });
            assert_eq!(thread.join().is_err(), panics);
            heard.try_iter().collect::<Vec<_>>()
        };
        // The stream is open and nobody asked for its end.
        assert_eq!(told(true, true), [Event::Stopped]);
        assert_eq!(told(true, false), [Event::Stopped]);
        // Before the owner knows of a stream, or after it asked for the end,
        // there is nobody to tell.
        assert_eq!(told(false, true), []);
        assert_eq!(told(false, false), []);
    }

    #[test]
    fn a_source_is_no_louder_when_windows_follows_a_new_level_within_the_hold() {
        // An app at 50 % on a device at 150 %: its sessions hold 1.5
        // millionths. It is set to 100 %, and then back. Windows is taken to
        // apply each level within the time the booster holds the larger one
        // for; what a level that comes later does is not shown here.
        let mut stage = Stage::new(1.0);
        stage.arm(1.5e-6);
        stage.play(SETTLE + WARM, 0.2 * 1.5e-6);
        assert!(close(stage.round(0.2 * 1.5e-6).1[0], 0.2));

        // Told before Windows has changed anything: what arrives is still at
        // the old level and is played quieter, never louder.
        stage.feed.rekey(2.0e-6, &mut stage.mixer);
        let between = stage.play(3, 0.2 * 1.5e-6);
        assert!(between.iter().all(|sample| *sample <= 0.2001));
        assert!(close(between[between.len() - 1], 0.15));
        // Windows has followed.
        assert!(close(stage.play(4, 0.2 * 2.0e-6)[PERIOD * 8 - 1], 0.2));

        // Down again: for as long as Windows may take, the old level counts.
        stage.feed.rekey(1.5e-6, &mut stage.mixer);
        let between = stage.play(HOLD - 1, 0.2 * 2.0e-6);
        assert!(between.iter().all(|sample| *sample <= 0.2001));
        assert!(close(between[between.len() - 1], 0.2));
        // Windows has followed, late but within the hold: the source is too
        // quiet until the hold ends, and never too loud.
        let after = stage.play(HOLD + WARM, 0.2 * 1.5e-6);
        assert!(after.iter().all(|sample| *sample <= 0.2001));
        assert!(close(after[after.len() - 1], 0.2));
    }
}
