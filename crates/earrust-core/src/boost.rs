//! The decisions of the volume boost, free of COM so that they can be tested.
//!
//! Windows knows no level above 1.0. What lies above is played by a
//! [`Booster`](earrust_boost::Booster): it captures an app, amplifies the copy
//! and plays it, while the engine holds the app's own sessions at a level
//! nobody hears, a [`marker`].
//!
//! The capture is taken behind the level of the sessions, so the copy
//! arrives as quiet as the marker makes the app, and the booster multiplies
//! it with its gain over the marker. That is a factor of a million and
//! more, and it is only right while every session the capture carries is at
//! exactly the marker the booster was told. So the order in which levels
//! are written and the booster is told counts for more than anything else
//! here, see [`step`]: a booster is armed after the marker is written, told
//! a new marker before it is written, and stopped, and waited for, before a
//! session gets a level that is no marker.
//!
//! This module decides who is played that way, how loud, at which marker,
//! in which order, and what a level that Windows reports means. The engine
//! only carries it out.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use earrust_boost::{MAX_GAIN, MIN_FROM};

use crate::volume::MAX_BOOST;

/// The lowest level of a session while a booster plays its app, about
/// -120 dB.
///
/// Neither zero nor mute, on purpose, for two reasons. A booster captures
/// the app behind this level and multiplies what arrives with one over it:
/// of zero nothing would arrive. And Windows remembers the level of an app
/// beyond the life of its session and of this program. A marker can be told
/// from every level a person chose, so an engine that finds it later knows
/// that it has to be put right.
const MARKER: f32 = 1.0e-6;

/// The marker of a session at full level, twice [`MARKER`]. No two markers
/// are further apart than that: whoever takes one for another is off by a
/// factor of two at the most.
const MARKER_TOP: f32 = 2.0 * MARKER;

/// Above zero and below this a level is read as a marker, which need not
/// come back from Windows bit for bit.
const MARKER_LIMIT: f32 = 1.0e-5;

// Every marker is one, with room for what Windows may be off.
const _: () = assert!(MARKER_TOP < MARKER_LIMIT);

// No level that reads as a marker is one that sound is bridged from, see
// `bridged_from`.
const _: () = assert!(MARKER_LIMIT < MIN_FROM);

pub(crate) fn is_marker(volume: f32) -> bool {
    volume > 0.0 && volume < MARKER_LIMIT
}

/// The level that the sessions of a source are held at while a booster
/// plays it, when the level they have for the user is `level`: from one to
/// two millionths, at most about -114 dB, which nobody hears. The booster is
/// told this very number and divides by it.
///
/// It carries the level it stands in for. This program may be killed while
/// it boosts, and then all that is left of the level of an app is what
/// Windows remembers of it, which is the marker. The engine that finds it
/// reads the level out of it, see [`carried_level`], and does not have to
/// guess one that may be far louder than what was set.
///
/// A source has one marker for all its sessions, so `level` is the lowest
/// among them, see [`lowest_level`]. A level above 1.0 is carried as 1.0:
/// after a crash no app is louder than Windows allows.
pub(crate) fn marker(level: f32) -> f32 {
    // A level that is none is carried as silence, the one that is never too
    // loud.
    let level = if level.is_finite() { level.clamp(0.0, 1.0) } else { 0.0 };
    MARKER * (1.0 + level)
}

/// The level that a marker carries, see [`marker`], in whole hundredths, so
/// that what the arithmetic is off by does not show as 9.99 %.
///
/// Windows was seen to hand a marker back as it was written. This takes
/// whatever comes all the same: it gives a level from 0.0 to 1.0 for every
/// number, and silence for what is none.
pub(crate) fn carried_level(marker: f32) -> f32 {
    let level = marker / MARKER - 1.0;
    if level.is_finite() { (level.clamp(0.0, 1.0) * 100.0).round() / 100.0 } else { 0.0 }
}

/// The level that the sessions of one source share in their marker: the
/// lowest that any of them has for the user, each taken as [`marker`] takes
/// it, and nothing for a source without sessions.
///
/// A capture carries every session of a process and of what it started, and
/// the booster divides all of it by one number, so all of them are held at
/// one marker, which can carry one level. After a crash each of them is
/// given that level back. With the lowest, none comes back louder than it
/// was set.
pub(crate) fn lowest_level(levels: impl IntoIterator<Item = f32>) -> f32 {
    // Taken one by one: `f32::min` would skip a level that is none, and that
    // one counts as silence.
    let carried = |level: f32| if level.is_finite() { level.clamp(0.0, 1.0) } else { 0.0 };
    levels.into_iter().map(carried).reduce(f32::min).unwrap_or(0.0)
}

/// The level as it is written to a session that is not held at a marker. One
/// that would read as the marker is as good as silence and written as that,
/// so that a level somebody chose is never taken for one that needs repair.
pub(crate) fn written(volume: f32) -> f32 {
    if is_marker(volume) { 0.0 } else { volume }
}

/// What has to be done about the sessions of a source that has started, in
/// this order. The order is the point: at any moment a booster may only
/// play a source whose sessions all hold the marker it was told.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Step {
    /// The booster plays the source at the marker that every session holds.
    Keep,
    /// The booster plays nothing of the source. Write the marker to every
    /// session, and only when all of them have it, tell the booster that
    /// the source is armed at it.
    Arm(f32),
    /// The booster plays the source, every session holds the marker it was
    /// told, and the level they share has changed. Tell the booster the new
    /// marker first, then write it: from the moment it is told, the booster
    /// counts on the larger of the two, and is at worst too quiet.
    Rekey(f32),
    /// The booster plays the source, but a session is not at the marker it
    /// was told: a new one that came with another level, or one that
    /// somebody else has set. Stop the booster playing the source and wait
    /// until it has; then as for [`Step::Arm`].
    Rearm(f32),
}

/// Decides the [`Step`] for a source: `armed` is the marker that the booster
/// was told, if it plays the source; `marker` the one that the sessions are
/// to hold; `held` the marker that each of them holds as far as we know,
/// because it was written to it or because the session was found with it,
/// and `None` for a session that holds anything else.
///
/// A session that is new to a source and holds exactly the marker the
/// booster was told changes nothing: Windows gave it the level of the
/// sessions the app had, it never was louder, and the booster divides it by
/// the right number already. Stopping the source for it would be a gap in
/// the sound for nothing.
pub(crate) fn step(armed: Option<f32>, marker: f32, held: impl IntoIterator<Item = Option<f32>>) -> Step {
    let Some(armed) = armed else { return Step::Arm(marker) };
    if !held.into_iter().all(|held| held == Some(armed)) {
        Step::Rearm(marker)
    } else if armed == marker {
        Step::Keep
    } else {
        Step::Rekey(marker)
    }
}

/// The level that the sessions of a source had until their marker was
/// written, if the booster may play what still arrives at that level, and
/// `None` if it has to throw that away as it did before it knew of such a
/// level, see [`Booster::arm`](earrust_boost::Booster::arm).
///
/// After a marker is written, the capture goes on delivering the app at the
/// level before for a moment, 30 to 52 ms where it was measured. The
/// booster can play that at its gain over that level instead of leaving a
/// gap, but it multiplies everything the capture carries by one number, and
/// takes that number from here on trust.
///
/// `step` is what the arming came about by, and `first` whether no marker
/// was written for this capture before, see [`Sources::unmarked`]. `before`
/// has, for every session the capture carries, the level that Windows
/// holds for it, read right before anything is written for this arming,
/// and whether the session is known to hold a marker. A level that could
/// not be read is `None`. It is read then, and not taken from what is
/// remembered of the session, because that may be older than a change
/// nobody has told us of yet. The sessions are only asked when the answer
/// can matter: nothing is taken from `before` for an arming that is not
/// the first.
///
/// It is a level only when all of this holds, and each for a reason:
///
/// - **The source is armed for the first time**, by [`Step::Arm`] and with
///   no marker written for its capture before. A source that is armed
///   again was at its marker a moment ago, or part of it was: what arrives
///   next may be that marker, then the level it was given back, then the
///   marker again. The booster takes the first quiet stretch after loud
///   sound for the marker arriving, and would take the wrong one. And a
///   source that is armed again after a trip is one whose sessions were
///   just shown not to be where we thought.
/// - **No session held a marker.** The marker is only written to those
///   that do not hold it, see [`step`], so one that holds it has no sound
///   at another level on its way, and one that holds another marker has
///   sound on its way that is a million times quieter than `from` says.
/// - **Every session was at the same level, and every level was read.**
///   One factor cannot undo two levels: the session that was not at the
///   level the booster is told would be played wrong by the ratio of the
///   two. A session that does not say its level may be at any.
/// - **That level is a number from [`MIN_FROM`] to 1.0.** The booster
///   multiplies with one over it, also the sound of a session that was not
///   at it after all: of one that somebody moved a moment ago, or that we
///   do not know of. The lower the level, the more that is; at the least
///   level it is twice. And the lower the level, the less the booster can
///   tell the quietest sound at it from the marker arriving, see
///   [`MIN_FROM`]. A level that reads as a marker is far below it, and so
///   is silence, of which nothing arrives that could be played.
///
/// Between the read and the write another program can still move a session.
/// The booster bounds what a level can do that is wrong by that, and gives
/// it up after a second, see [`Booster::arm`](earrust_boost::Booster::arm).
pub(crate) fn bridged_from(
    step: Step,
    first: bool,
    before: impl IntoIterator<Item = (Option<f32>, bool)>,
) -> Option<f32> {
    if !first || !matches!(step, Step::Arm(_)) {
        return None;
    }
    let mut from = None;
    for (level, marked) in before {
        let level = level?;
        let plain = !marked && level.is_finite() && (MIN_FROM..=1.0).contains(&level);
        if !plain || from.is_some_and(|from| from != level) {
            return None;
        }
        from = Some(level);
    }
    // Without a session there is no level, and nothing to play at one.
    from
}

/// How often within [`STRIKE_WINDOW`] the sessions of a source may refuse
/// their marker before the source is given up, see [`Sources::strike`].
const STRIKES: usize = 3;

/// The time in which [`STRIKES`] count.
const STRIKE_WINDOW: Duration = Duration::from_secs(10);

/// How long a trip that nothing explains is held against its process, see
/// [`Sources::gives_up_tripped`].
const UNEXPLAINED_WINDOW: Duration = Duration::from_secs(300);

/// How long a process that was given up has to be without a session on the
/// device before it is tried again, where nothing tells whether it is still
/// the process that was given up, see [`Sources::keep_refused`].
///
/// It stands in for knowing that the process has ended, so it is far longer
/// than an app that goes on playing is ever without a session: a player
/// between two tracks, a tab that was paused. Tried again more often than
/// this, an app that cannot be held at its marker would lose the beginning
/// of what it plays again and again; once in this long it is a new try and
/// no loop. And it is no shorter than [`UNEXPLAINED_WINDOW`], so that a
/// trip is not held against a process that is tried anew.
const REFUSAL_REST: Duration = Duration::from_secs(300);

/// How often within [`ARMING_WINDOW`] the source of a process may be armed
/// again, see [`Sources::may_arm`].
const ARMINGS: usize = 6;

/// The time in which [`ARMINGS`] count.
const ARMING_WINDOW: Duration = Duration::from_secs(30);

/// What the host of the engine has said about the boost.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Mode {
    /// Nothing yet, or nothing that counts yet because another engine owns
    /// the boost, see [`crate::ownership`]. Then this engine is not the one
    /// that sets markers, and one that it finds may belong to an EarRust that
    /// is boosting right now, in another process: it is left alone and the
    /// engine works as it did before there was a boost.
    #[default]
    Untold,
    /// No level above 1.0; markers that were left behind are put right.
    Off,
    On,
}

impl Mode {
    pub(crate) fn told(enabled: bool) -> Self {
        if enabled { Self::On } else { Self::Off }
    }

    /// Whether a marker is ours to recognize, to set and to put right.
    pub(crate) fn owns_markers(self) -> bool {
        self != Self::Untold
    }

    pub(crate) fn allows_boost(self) -> bool {
        self == Self::On
    }
}

/// The highest level that can be asked for.
pub(crate) fn limit(boostable: bool) -> f32 {
    if boostable { MAX_BOOST } else { 1.0 }
}

/// Splits the level asked for a device into what its endpoint is set to and
/// the factor that the booster adds on top, which is 1.0 for none. `None`
/// when the level is not a finite number.
pub(crate) fn split_device_level(level: f32, limit: f32) -> Option<(f32, f32)> {
    let level = clamp_level(level, limit)?;
    Some((level.min(1.0), level.max(1.0)))
}

/// The level of a device as it is reported. A level that Windows or the user
/// changed from outside leaves the factor alone, so both can be off 1.0.
pub(crate) fn device_level(scalar: f32, factor: f32) -> f32 {
    scalar * factor
}

/// Splits the level asked for an app into the level its loudest session gets
/// and, if it lies above 1.0, the level that is kept beside the sessions.
/// `None` when the level is not a finite number.
pub(crate) fn split_app_level(level: f32, limit: f32) -> Option<(f32, Option<f32>)> {
    let level = clamp_level(level, limit)?;
    Some((level.min(1.0), (level > 1.0).then_some(level)))
}

fn clamp_level(level: f32, limit: f32) -> Option<f32> {
    level.is_finite().then(|| level.clamp(0.0, limit))
}

/// The level of an app as it is reported: that of its loudest session, unless
/// one above 1.0 is kept for it.
pub(crate) fn app_level(group: f32, above: Option<f32>) -> f32 {
    above.filter(|&level| level > 1.0).unwrap_or(group)
}

/// Whether a session belongs to a process, whose sound a capture can carry.
/// System sounds belong to none.
pub(crate) fn is_process(pid: u32, is_system_sounds: bool) -> bool {
    pid != 0 && !is_system_sounds
}

/// Whether a process can be named to a booster. One whose capture has failed
/// is not asked again as long as it is listed in `refused`, see
/// [`Sources::refused`].
pub(crate) fn can_capture(pid: u32, is_system_sounds: bool, refused: &[u32]) -> bool {
    is_process(pid, is_system_sounds) && !refused.contains(&pid)
}

/// Whether an app is played by the booster rather than by itself: only where
/// that is allowed and possible, and only when its own level or that of its
/// device asks for more than Windows can give.
pub(crate) fn is_boosted(allowed: bool, capturable: bool, level: f32, factor: f32) -> bool {
    allowed && capturable && (level > 1.0 || factor > 1.0)
}

// The loudest app on the loudest device still fits into what a booster plays.
const _: () = assert!(MAX_BOOST * MAX_BOOST <= MAX_GAIN);

/// How loud the booster plays an app, as a multiple of what the app plays at
/// full level.
///
/// The mute of an app is not in here. A capture is taken behind the mute of
/// a session, as it was measured: what is muted arrives as silence, and so
/// Windows mutes the copy as well.
pub(crate) fn gain(level: f32, factor: f32) -> f32 {
    (level * factor).clamp(0.0, MAX_GAIN)
}

/// The level for a session that was found at `marker` without a booster
/// playing it: the one that is remembered for its app, as far as there is
/// one, and else the one that the marker carries. Never above 1.0, and never
/// one that would be found as a marker again.
pub(crate) fn repair_level(known: Option<f32>, marker: f32) -> f32 {
    let level = known.filter(|level| level.is_finite()).unwrap_or_else(|| carried_level(marker));
    written(level.clamp(0.0, 1.0))
}

/// What the level means that Windows reports for a session.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ReadBack {
    /// What we know already.
    Known,
    /// The marker, though we do not hold this session at one: left behind by a
    /// crash or by an earlier session of the app, and to be put right.
    StrayMarker,
    /// A level that somebody else has set, in another mixer.
    Taken(f32),
}

/// Judges the level `reported` for a session of which we know the level
/// `logical`, the one it has for the user, and whether it is `marked`, that
/// is: whether Windows holds the marker for it as far as we know.
pub(crate) fn read_back(reported: f32, marked: bool, logical: f32, owns_markers: bool) -> ReadBack {
    if owns_markers && is_marker(reported) {
        // Whatever level it carries, a marker is never taken for the level
        // itself. Which marker it is does not count here either: we write a
        // new one whenever the level that a source carries changes, and that
        // is no change from outside.
        return if marked { ReadBack::Known } else { ReadBack::StrayMarker };
    }
    if marked || (reported != logical && reported != written(logical)) {
        ReadBack::Taken(reported)
    } else {
        ReadBack::Known
    }
}

/// The levels of apps that their sessions cannot hold: a level above 1.0,
/// which Windows does not have, and the level of an app that has no session
/// left but may have left the marker behind in what Windows remembers of it.
///
/// For an app with sessions there is an entry exactly when its level is above
/// 1.0. The entry of an app without sessions waits for its return.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct AppLevels(HashMap<String, f32>);

impl AppLevels {
    pub(crate) fn get(&self, key: &str) -> Option<f32> {
        self.0.get(key).copied()
    }

    /// The level of an app if it is above 1.0.
    pub(crate) fn above(&self, key: &str) -> Option<f32> {
        self.get(key).filter(|&level| level > 1.0)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The app was set through us: `above` is what [`split_app_level`] gave.
    pub(crate) fn choose(&mut self, key: &str, above: Option<f32>) {
        match above {
            Some(level) => self.0.insert(key.to_owned(), level),
            None => self.0.remove(key),
        };
    }

    /// The level of the app is that of its sessions again, because somebody
    /// else set it or because the app cannot be boosted any more.
    pub(crate) fn forget(&mut self, key: &str) {
        self.0.remove(key);
    }

    /// The last session of an app went while it was held at a marker. Its
    /// level is kept for the session that finds the marker.
    pub(crate) fn park(&mut self, key: &str, level: f32) {
        self.0.insert(key.to_owned(), level);
    }

    /// A session of the app is there again and holds its level from now on. A
    /// level above 1.0 stays: the app is to be boosted as it was.
    pub(crate) fn unpark(&mut self, key: &str) {
        if self.above(key).is_none() {
            self.0.remove(key);
        }
    }

    /// No level is above 1.0 any more. An app that waits with such a level
    /// comes back at 1.0, which is also the most that a marker without an
    /// entry is repaired to. Returns whether there was such a level.
    pub(crate) fn end_boost(&mut self) -> bool {
        let before = self.0.len();
        self.0.retain(|_, level| *level <= 1.0);
        self.0.len() != before
    }

    /// What is worth keeping when the device goes away, for its return: the
    /// levels of the apps that wait, and of those that are `marked` now and
    /// may not get their level back in time. For the device the boost is over.
    pub(crate) fn for_return(&self, marked: impl IntoIterator<Item = (String, f32)>) -> Self {
        let mut kept = self.clone();
        kept.end_boost();
        kept.0.extend(marked.into_iter().map(|(key, level)| (key, level.min(1.0))));
        kept
    }
}

/// One process on one playback device, as far as it has a session there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Presence<'a> {
    pub(crate) pid: u32,
    /// The id of the device.
    pub(crate) device: &'a str,
    /// Whether one of its sessions there is playing.
    pub(crate) active: bool,
}

/// Where the processes play.
///
/// A capture takes what a process plays on every device, not only on the one
/// that is boosted. Captured there, a process that plays on the headphones
/// would be heard from the boosted speakers as well. So a process is only
/// captured on a device when all of its sound belongs there.
#[derive(Debug, Default)]
pub(crate) struct Whereabouts {
    /// By process: the device it was last heard on.
    last_active: HashMap<u32, String>,
}

impl Whereabouts {
    /// Takes in where the processes are now. To be called with every change.
    pub(crate) fn observe(&mut self, presence: &[Presence]) {
        self.last_active.retain(|pid, _| presence.iter().any(|p| p.pid == *pid));
        for here in presence.iter().filter(|p| p.active) {
            // Playing on two devices at once says nothing about where it
            // belongs.
            if !presence.iter().any(|p| p.pid == here.pid && p.active && p.device != here.device) {
                self.last_active.insert(here.pid, here.device.to_owned());
            }
        }
    }

    /// The processes that must not be captured on `device`, in ascending
    /// order: those that play on another device right now, and those that
    /// have a session on another device unless it was this one they were last
    /// heard on. A session that an app left behind on the device it was moved
    /// away from must not bring its sound back there.
    pub(crate) fn elsewhere(&self, presence: &[Presence], device: &str) -> Vec<u32> {
        let mut elsewhere: Vec<u32> = Vec::new();
        for pid in presence.iter().map(|p| p.pid) {
            let mut others = presence.iter().filter(|p| p.pid == pid && p.device != device);
            let last_here = self.last_active.get(&pid).is_some_and(|last| last == device);
            let blocked = others.clone().any(|p| p.active) || (others.next().is_some() && !last_here);
            if blocked && !elsewhere.contains(&pid) {
                elsewhere.push(pid);
            }
        }
        elsewhere.sort_unstable();
        elsewhere
    }
}

/// A process that a capture on the device could carry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Candidate {
    pub(crate) pid: u32,
    /// What [`gain`] gives for its app.
    pub(crate) gain: f32,
    /// Whether its app is to be boosted, see [`is_boosted`], and the process
    /// can be named to a booster.
    pub(crate) wanted: bool,
    /// Whether sound of it belongs to another device, see [`Whereabouts`]. It
    /// is not captured then, and neither is a family that it is part of.
    pub(crate) blocked: bool,
}

impl Candidate {
    /// The candidate that a process with a session on the device is.
    /// `level` is that of its app, see [`app_level`], and `factor` what the
    /// booster adds to the device. `allowed` says whether anything may be
    /// boosted, `capturable` whether a booster can be asked for the
    /// process, see [`can_capture`], and `blocked` is as in the candidate.
    ///
    /// Whether the app is muted is not asked, see [`gain`]: processes of
    /// one family that differ only in that ask for the same, and are played
    /// as one source.
    pub(crate) fn new(pid: u32, level: f32, factor: f32, allowed: bool, capturable: bool, blocked: bool) -> Self {
        Self { pid, gain: gain(level, factor), wanted: is_boosted(allowed, capturable, level, factor), blocked }
    }
}

/// One source of a booster and the candidates whose sound it carries.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Planned {
    /// The process that is named to the booster.
    pub(crate) pid: u32,
    pub(crate) gain: f32,
    /// The candidates in its process tree, itself included.
    pub(crate) covers: Vec<u32>,
}

/// How far the gains of a family may be apart and still be one gain: less
/// than half of a hundredth, the step in which a mixer sets levels.
const SAME_GAIN: f32 = 0.005;

/// The candidates that one capture would carry.
///
/// A capture takes a process together with everything it started, and there
/// is no way to capture one process alone. Naming a launcher and the game it
/// started would therefore play the game twice. So only the top of a family
/// can be named. Its capture carries every candidate below it, wanted or not.
#[derive(Debug)]
struct Family {
    /// The process that would be named to the booster.
    top: u32,
    /// The candidates in its process tree, itself included.
    members: Vec<u32>,
    /// Whether one of them is blocked: the capture would bring sound to this
    /// device that belongs to another.
    blocked: bool,
}

impl Family {
    /// The source that plays this family, if one can.
    ///
    /// A capture has one gain for everything it carries. Played with the
    /// largest gain among its members, a game that was turned down would be
    /// as loud as its launcher; with the smallest, a launcher that was
    /// turned down would turn its game down. So a family is only played when
    /// all of it asks for the same gain. Whether one of them is muted does
    /// not count: its sessions are silent in the capture by themselves.
    fn source(&self, candidates: &[Candidate]) -> Option<Planned> {
        let gains = || candidates.iter().filter(|c| self.members.contains(&c.pid)).map(|c| c.gain);
        let (least, most) = (gains().reduce(f32::min)?, gains().reduce(f32::max)?);
        // Within what counts as the same, the smaller: never louder than set.
        let playable = !self.blocked && most - least < SAME_GAIN;
        playable.then(|| Planned { pid: self.top, gain: least, covers: self.members.clone() })
    }
}

/// Sorts the candidates into families, see [`Family`]. The top of each is a
/// wanted process none of whose ancestors is wanted; those in `left_out` do
/// not count as wanted.
///
/// `lines` holds for each candidate the process and its ancestors, the
/// nearest first.
fn families(candidates: &[Candidate], lines: &[Vec<u32>], left_out: &[u32]) -> Vec<Family> {
    let named = |c: &Candidate| c.wanted && !c.blocked && !left_out.contains(&c.pid);
    let wanted = |pid: u32| candidates.iter().any(|c| c.pid == pid && named(c));
    let mut families: Vec<Family> = Vec::new();
    for (candidate, line) in candidates.iter().zip(lines) {
        // The line may not know the process itself, which is then its own top.
        let own = wanted(candidate.pid).then_some(candidate.pid);
        let top = line.iter().rev().copied().find(|&pid| wanted(pid)).or(own);
        let Some(top) = top else { continue };
        match families.iter_mut().find(|family| family.top == top) {
            Some(family) => {
                family.members.push(candidate.pid);
                family.blocked |= candidate.blocked;
            }
            None => families.push(Family { top, members: vec![candidate.pid], blocked: candidate.blocked }),
        }
    }
    families
}

/// Decides which processes are named to the booster.
///
/// The candidates are sorted into families, each as large as it can be. A
/// family that cannot be played as a whole, see [`Family::source`], is not
/// given up altogether: only its top is left out, because the capture of a
/// process does not carry the process that started it. What is below the top
/// is sorted again, until every family can be played. A launcher and a game
/// at different levels thus leave the game boosted and the launcher to
/// Windows, where it plays as it was set, only without what a booster adds.
///
/// Nothing is ever played louder than it was set, and no process is carried
/// by two sources: a source carries everything below it, so none is below
/// another.
///
/// `lineage` returns a process and its ancestors, the nearest first, as
/// [`ProcessTable::ancestors`](earrust_boost::ProcessTable::ancestors) does.
pub(crate) fn plan(candidates: &[Candidate], lineage: impl Fn(u32) -> Vec<u32>) -> Vec<Planned> {
    let lines: Vec<Vec<u32>> = candidates.iter().map(|c| lineage(c.pid)).collect();
    let mut left_out: Vec<u32> = Vec::new();
    // It ends: every round but the last leaves out at least one candidate.
    loop {
        let families = families(candidates, &lines, &left_out);
        let unplayable = families.iter().filter(|family| family.source(candidates).is_none());
        let known = left_out.len();
        left_out.extend(unplayable.map(|family| family.top));
        if left_out.len() == known {
            return families.iter().filter_map(|family| family.source(candidates)).collect();
        }
    }
}

/// Whether a session that was found only when a source tripped plays at a
/// level of its own into a capture, so that it may explain the trip, see
/// [`explains`].
///
/// Not one that was found at a marker, which `marked` says: it is as quiet
/// in the capture as the sessions that are held there, and what tripped the
/// source was loud. Taken for an explanation, it would have a source armed
/// again and again whose capture carries sound that nobody here can hold.
/// And not one that belongs to no process, see [`is_process`]: no capture
/// carries it.
pub(crate) fn plays_at_own_level(pid: u32, is_system_sounds: bool, marked: bool) -> bool {
    is_process(pid, is_system_sounds) && !marked
}

/// Whether sessions that were found at a level of their own explain that
/// the source `source` tripped. `found` names the process of each.
///
/// A capture takes a process together with everything it started. So such
/// a session was in the capture of the source, and explains the trip, if
/// its process is one that the source was known to carry, which `covered`
/// lists, or one that descends from the source: `lineage` returns a process
/// and its ancestors as for [`plan`]. The second is for a process that is
/// new here, of which nothing was known when the source was planned.
///
/// It asks what was found and who started whom, not what is planned. A
/// session that is found changes the plan: its process may ask for another
/// gain than the family it joins, and then the source is left out of the
/// plan that follows. A plan that does not name the source has nothing to
/// say about what its capture carried, and the trip would count as one that
/// nothing explains, with the session that explains it at hand.
pub(crate) fn explains(
    source: u32,
    covered: &[u32],
    found: impl IntoIterator<Item = u32>,
    lineage: impl Fn(u32) -> Vec<u32>,
) -> bool {
    found.into_iter().any(|process| covered.contains(&process) || lineage(process).contains(&source))
}

/// Which list of sources named each process to a booster, by the numbers
/// that the booster counts its lists with.
///
/// A process that one list leaves out and a later one names is captured
/// anew, and both captures report that they are heard or that they failed.
/// What is still on its way about the first must not be taken for news of
/// the second: the app would be turned down for a capture that hears
/// nothing yet, or lose its boost over a capture that is gone anyway. The
/// booster says with every event which list it had taken in last, and
/// nothing is said about a capture before the list that named it was.
#[derive(Debug, Default)]
pub(crate) struct Namings(Vec<(u32, u64)>);

impl Namings {
    /// The booster was handed the list with the number `list`, which names
    /// `pids`. A process that the list before named too keeps its capture,
    /// and its number with it.
    pub(crate) fn sent(&mut self, pids: &[u32], list: u64) {
        self.0.retain(|(pid, _)| pids.contains(pid));
        for &pid in pids {
            if !self.0.iter().any(|(named, _)| *named == pid) {
                self.0.push((pid, list));
            }
        }
    }

    /// Whether what the booster said about `pid` is about the capture that
    /// it has of the process now. `applied` is the number of the list it
    /// had taken in last when it said so.
    pub(crate) fn is_about(&self, pid: u32, applied: u64) -> bool {
        self.0.iter().any(|(named, list)| *named == pid && applied >= *list)
    }
}

/// The sources of one booster: which are planned, and how far each has come.
///
/// A source goes through three steps. It is planned and named to the
/// booster, which captures it and plays nothing of it. The booster reports
/// that it has started, which is to say that it hears the process. Then the
/// sessions the source covers are set to one marker and the booster is
/// armed with it, see [`step`]; from there on the booster plays the source.
/// Before that last step the app plays by itself, so that a capture which
/// never starts, or never delivers a sound, costs it nothing.
///
/// Planning and carrying a plan out are two things. A sync may plan several
/// times before it has the plan that it hands to the booster, and the
/// booster hears of that one only: what a source has started, what it plays
/// and what it carries are noted for the capture that the booster has, and
/// change when a plan is carried out, see [`Sources::take_retired`] and
/// [`Sources::told`], not when one is made.
#[derive(Debug, Default)]
pub(crate) struct Sources {
    /// The candidates the lines were looked up for, sorted.
    grouped: Vec<u32>,
    /// Whether one of them was wanted then. If none was, nobody had to look.
    looked_up: bool,
    /// By candidate: the process and its ancestors, the nearest first.
    lines: Vec<(u32, Vec<u32>)>,
    planned: Vec<Planned>,
    started: Vec<Started>,
    /// Sources that the booster may still be playing though they are not
    /// to be played any more as they are, see [`Sources::take_retired`].
    /// Each has to be stopped, and waited for, before a session that it
    /// carried gets its own level back.
    retired: Vec<u32>,
    /// The processes whose capture failed or whose source was given up,
    /// see [`Sources::refuse`]. They are not named to a booster again for
    /// as long as they run, see [`Sources::keep_refused`].
    refused: Vec<Refused>,
    /// The processes whose source tripped lately with nothing to explain
    /// it, and when, see [`Sources::gives_up_tripped`].
    unexplained: Vec<Unexplained>,
    /// The processes whose source was armed again lately, once for each
    /// time, see [`Sources::may_arm`].
    armings: Vec<(u32, Instant)>,
}

/// Whether a process that Windows says was started at `now` can be the one
/// that was noted with `noted`: not if both are known and differ.
///
/// The id of a process is no name for it. Windows gives it to a new process
/// once its owner has ended, and when a process was started is what tells
/// the two apart, see [`earrust_boost::process_started`]. Where that is not
/// known for one of them, they are taken for the same: what is held against
/// a process is held on the side of not playing it.
fn may_be_same(noted: Option<u64>, now: Option<u64>) -> bool {
    !matches!((noted, now), (Some(noted), Some(now)) if noted != now)
}

/// A process that is not named to a booster, see [`Sources::refuse`].
#[derive(Debug)]
struct Refused {
    pid: u32,
    /// When the process was started, as Windows said when it was refused,
    /// and `None` if Windows did not say.
    born: Option<u64>,
    /// Since when it has had no session on the device, as far as that was
    /// looked at, see [`Sources::keep_refused`]. `None` while it has one.
    /// Only a process without `born` is judged by it.
    idle: Option<Instant>,
}

/// A trip that nothing explained, see [`Sources::gives_up_tripped`].
#[derive(Debug)]
struct Unexplained {
    pid: u32,
    /// When the process was started, as for [`Refused`].
    born: Option<u64>,
    at: Instant,
}

#[derive(Debug)]
struct Started {
    pid: u32,
    /// The marker that the booster was armed with or told last, while it
    /// plays the source as far as we know.
    armed: Option<f32>,
    /// The number of the arming that `armed` goes back to, which tells what
    /// the booster reports about it from what it still had to say about an
    /// earlier one.
    arming: u64,
    /// Whether the booster was armed with this capture before, whatever
    /// became of that arming: the next one is not its first, see
    /// [`Sources::may_arm`].
    was_armed: bool,
    /// The candidates that the source covered when a plan was last handed
    /// to the booster, see [`Sources::told`], or when it started: the
    /// processes whose sessions may hold its marker.
    carried: Vec<u32>,
    /// When its sessions refused their marker lately, see
    /// [`Sources::strike`].
    strikes: Vec<Instant>,
}

/// A source that has started, as [`Sources::started`] gives it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Live {
    /// The process that is named to the booster.
    pub(crate) pid: u32,
    /// The candidates in its process tree, itself included: the processes
    /// whose sessions are held at its marker.
    pub(crate) covers: Vec<u32>,
    /// The marker that the booster plays it at, if it does.
    pub(crate) armed: Option<f32>,
}

impl Sources {
    /// Whether the families have to be looked up again: because the
    /// processes are not the same any more, or because one is wanted now and
    /// none was when they were looked up. Who started whom does not change
    /// with a gain, or with what is wanted of a process.
    pub(crate) fn needs_lineage(&self, candidates: &[Candidate]) -> bool {
        footprint(candidates) != self.grouped || (!self.looked_up && candidates.iter().any(|c| c.wanted))
    }

    /// Plans anew, see [`plan`], with the families looked up again.
    pub(crate) fn regroup(&mut self, candidates: &[Candidate], lineage: impl Fn(u32) -> Vec<u32>) {
        self.lines = candidates.iter().map(|c| (c.pid, lineage(c.pid))).collect();
        self.grouped = footprint(candidates);
        self.looked_up = candidates.iter().any(|c| c.wanted);
        self.regain(candidates);
    }

    /// Plans anew for new gains and wishes, see [`plan`], with the families
    /// as they were looked up last. Gains that have come apart or have met
    /// change which processes are named.
    ///
    /// That is all it does. The booster knows nothing of a plan before it
    /// is carried out, so a source that this plan leaves out still has its
    /// capture, has started still and is played still. A sync plans again
    /// when a level came down because its app cannot be boosted, and the
    /// plan it ends with may name that source again, or be the very plan
    /// that the booster has. Then nothing happened to the source at all.
    /// Were it taken for dropped where it is only left out of a plan that
    /// nobody carries out, it would wait for its capture to report that it
    /// hears the process, which that capture did long ago and does once:
    /// its apps would stay unboosted under a device that says otherwise.
    pub(crate) fn regain(&mut self, candidates: &[Candidate]) {
        let lines = &self.lines;
        let line = |pid: u32| lines.iter().find(|(process, _)| *process == pid).map(|(_, line)| line.clone());
        self.planned = plan(candidates, |pid| line(pid).unwrap_or_default());
    }

    pub(crate) fn planned(&self) -> &[Planned] {
        &self.planned
    }

    /// Whether a source is planned that carries the sound of `pid`.
    pub(crate) fn covers(&self, pid: u32) -> bool {
        self.planned.iter().any(|source| source.covers.contains(&pid))
    }

    /// The booster reports that it hears the capture of `pid`. Returns
    /// whether that is news: not if the source is not planned any more or
    /// has started already. From here on its sessions are to be marked and
    /// the booster armed, see [`step`].
    pub(crate) fn start(&mut self, pid: u32) -> bool {
        let Some(source) = self.planned.iter().find(|source| source.pid == pid) else { return false };
        if self.started.iter().any(|start| start.pid == pid) {
            return false;
        }
        let carried = source.covers.clone();
        self.started.push(Started { pid, armed: None, arming: 0, was_armed: false, carried, strikes: Vec::new() });
        true
    }

    /// The sources that have started, each with what it covers now.
    pub(crate) fn started(&self) -> Vec<Live> {
        let live = |source: &Planned| {
            let start = self.started.iter().find(|start| start.pid == source.pid)?;
            Some(Live { pid: source.pid, covers: source.covers.clone(), armed: start.armed })
        };
        self.planned.iter().filter_map(live).collect()
    }

    /// The marker that the booster plays the source `pid` at, if it does.
    pub(crate) fn armed(&self, pid: u32) -> Option<f32> {
        self.started.iter().find(|start| start.pid == pid).and_then(|start| start.armed)
    }

    /// The source that the booster plays and whose capture carries the
    /// process `pid`: the one to stop before a session of `pid` gets a
    /// level that is not its marker.
    pub(crate) fn armed_over(&self, pid: u32) -> Option<u32> {
        let carries = |source: &&Planned| source.covers.contains(&pid) && self.armed(source.pid).is_some();
        self.planned.iter().find(carries).map(|source| source.pid)
    }

    /// Whether no marker was written for the capture of `pid` yet: the
    /// source has started, was never armed, and none of its sessions ever
    /// refused a marker, which is a write that got part of the way. Only
    /// then are its sessions known to have been at their own levels for as
    /// long as this capture is heard, see [`bridged_from`].
    pub(crate) fn unmarked(&self, pid: u32) -> bool {
        self.started.iter().any(|start| start.pid == pid && !start.was_armed && start.strikes.is_empty())
    }

    /// The booster is being told that the source `pid` is armed at `marker`,
    /// which every session it covers holds. `arming` numbers this arming:
    /// larger than that of every arming before it.
    pub(crate) fn arm(&mut self, pid: u32, marker: f32, arming: u64) {
        if let Some(start) = self.started.iter_mut().find(|start| start.pid == pid) {
            (start.armed, start.arming, start.was_armed) = (Some(marker), arming, true);
        }
    }

    /// Whether the source `pid` may be armed at `now`: not when it was armed
    /// again [`ARMINGS`] times within [`ARMING_WINDOW`] already. Then the
    /// source is to be given up as one whose capture failed.
    ///
    /// The first arming of a capture is not counted, and never refused. It
    /// is the booster taking the app over after it heard it, once for each
    /// capture, and a capture is opened because somebody set a level above
    /// 100 %. Whoever moves a slider across 100 % a few times to try the
    /// boost out gets a new capture each time; counted, that would give the
    /// app up for being tried.
    ///
    /// What is counted is every arming after it in the same capture. Each
    /// is a gap of more than a tenth of a second in the sound of the app,
    /// since only the first arming of a capture has the sound of the level
    /// before played, see [`bridged_from`], and each is a moment in which
    /// the booster takes a level on trust. A source is armed again for a
    /// session that came or went, for a level from outside, for a trip.
    /// Each has its reason, and none of them says how often it may come: a
    /// session that somebody else keeps setting, or an app that opens and
    /// closes sessions next to one that it keeps, would have the source
    /// armed without end. Whatever the reason, so many in so short a time
    /// mean that this app cannot be held at a marker, and it is better off
    /// playing by itself.
    ///
    /// It does not catch an app whose only session ends and comes anew, a
    /// player with a session for each track: without a session the process
    /// is not named to the booster, its capture ends, and the next session
    /// gets a new one, with a first arming. Nothing has to catch that app
    /// while it can be held at its marker, since a first arming leaves no
    /// gap. One that cannot is given up for that, and stays given up
    /// without a session, see [`Self::keep_refused`].
    ///
    /// Counted for the process, not for one capture of it, as in
    /// [`Self::gives_up_tripped`]: the armings of one capture are not
    /// forgotten because the next capture of the process has begun.
    pub(crate) fn may_arm(&mut self, pid: u32, now: Instant) -> bool {
        // Whether an arming came about is known where it is told, see
        // `arm`: one that was asked for here and then not made, because a
        // session refused its marker, leaves the next one the first.
        if !self.started.iter().any(|start| start.pid == pid && start.was_armed) {
            return true;
        }
        self.armings.retain(|(_, at)| now.saturating_duration_since(*at) < ARMING_WINDOW);
        if self.armings.iter().filter(|(process, _)| *process == pid).count() >= ARMINGS {
            return false;
        }
        self.armings.push((pid, now));
        true
    }

    /// The booster was told that the sessions of the source `pid`, which it
    /// plays, move to `marker`. It is the same arming as before.
    pub(crate) fn rekey(&mut self, pid: u32, marker: f32) {
        if let Some(start) = self.started.iter_mut().find(|start| start.pid == pid && start.armed.is_some()) {
            start.armed = Some(marker);
        }
    }

    /// The booster was made to stop playing the source `pid`. It has started
    /// still, and is armed again with the next [`step`].
    pub(crate) fn disarm(&mut self, pid: u32) {
        if let Some(start) = self.started.iter_mut().find(|start| start.pid == pid) {
            start.armed = None;
        }
        self.retired.retain(|retired| *retired != pid);
    }

    /// The booster reports that the source `pid` tripped: it found it louder
    /// than its marker allows and plays nothing of it any more. `arming` is
    /// the number of the newest arming at the time the booster said so.
    ///
    /// Returns whether that is about the arming that plays now. A booster
    /// that was stopped and armed again may still have had to say that the
    /// arming before tripped; taken at its word, the source would be armed
    /// once more for nothing, and counted as one that keeps tripping.
    pub(crate) fn trip(&mut self, pid: u32, arming: u64) -> bool {
        let playing = |start: &&mut Started| start.pid == pid && start.armed.is_some() && arming >= start.arming;
        let Some(start) = self.started.iter_mut().find(playing) else { return false };
        start.armed = None;
        true
    }

    /// Notes that the sessions of the source `pid` could not all be marked
    /// at `now`. Returns whether that was once too often, [`STRIKES`] times
    /// within [`STRIKE_WINDOW`]. Then the source is to be given up as one
    /// whose capture failed, or it would be tried again without end.
    ///
    /// Nothing of the source is played while its sessions refuse, so this
    /// is patient: mostly it is a session that is about to end.
    pub(crate) fn strike(&mut self, pid: u32, now: Instant) -> bool {
        let Some(start) = self.started.iter_mut().find(|start| start.pid == pid) else { return false };
        start.strikes.retain(|at| now.saturating_duration_since(*at) < STRIKE_WINDOW);
        start.strikes.push(now);
        start.strikes.len() >= STRIKES
    }

    /// Whether the source `pid`, which tripped at `now`, is to be given up.
    ///
    /// `explained` says that a session it carries was found at a level that
    /// is not its marker: one that somebody set from outside, or a session
    /// that was not known here. That is what tripping is there for. The
    /// session is brought to its marker and the source is armed again.
    ///
    /// A trip that nothing explains is another matter. The capture then
    /// carried sound that nobody here holds at the marker, and the booster
    /// only trips over the loudest of it: what stays below its threshold is
    /// played, a million times too loud. What becomes of the source depends
    /// on `settled`, which says whether 100 ms of its sound in a row had
    /// been within its level since it was armed, see
    /// [`earrust_boost::Event::Tripped`]:
    ///
    /// - A source that had settled is armed again, once. What was too loud
    ///   may be gone by now: a session that ended before anybody looked, or
    ///   a sample beyond what an app at its level is taken to play. Nothing
    ///   here can tell that from a session that is still there and not
    ///   known, and it is not taken on trust either: an armed source is
    ///   played only after 100 ms of its sound in a row were within its
    ///   level, so one that still carries such a session where it is loud
    ///   trips again before anything of it is heard. The second trip of
    ///   this kind within [`UNEXPLAINED_WINDOW`] gives the source up as one
    ///   whose capture failed: by then it is no accident.
    /// - A source that had not is given up at once. The booster has waited
    ///   half a second for its sound to come down to the level and stay
    ///   there, which is all the allowance there is for a level that
    ///   Windows is late with. Arming it again would only wait again, with
    ///   the app held at its marker and no copy of it to hear.
    ///
    /// All of this is held against the process, not against one capture of
    /// it: a source that was dropped and named again in between, or whose
    /// booster was, has not become any more trustworthy. `born` is when the
    /// process was started, if Windows says: a trip is not held against a
    /// later process that got the id of the one that tripped, see
    /// [`may_be_same`].
    pub(crate) fn gives_up_tripped(
        &mut self,
        pid: u32,
        born: Option<u64>,
        explained: bool,
        settled: bool,
        now: Instant,
    ) -> bool {
        if explained {
            return false;
        }
        self.unexplained.retain(|trip| now.saturating_duration_since(trip.at) < UNEXPLAINED_WINDOW);
        let again = self.unexplained.iter().any(|trip| trip.pid == pid && may_be_same(trip.born, born));
        self.unexplained.retain(|trip| trip.pid != pid);
        self.unexplained.push(Unexplained { pid, born, at: now });
        again || !settled
    }

    /// The booster reports that the capture of `pid` failed, or the source
    /// is given up. Returns whether the source was planned; if so, nothing
    /// it covers is to be at its marker any more. If the booster may still
    /// play it, it is retired, see [`Self::take_retired`].
    pub(crate) fn fail(&mut self, pid: u32) -> bool {
        if self.armed(pid).is_some() && !self.retired.contains(&pid) {
            self.retired.push(pid);
        }
        self.started.retain(|start| start.pid != pid);
        self.planned.iter().any(|source| source.pid == pid)
    }

    /// The capture of `pid` failed or its source was given up: the process
    /// is not named to a booster any more, see [`can_capture`]. Without
    /// that it would be planned again by the sync that follows, and fail
    /// again.
    ///
    /// `born` is when the process was started, if Windows says, and
    /// `present` whether it has a session on the device. A process that has
    /// neither is not noted: it has most likely ended, and nothing would
    /// tell it from the next process that gets its id.
    pub(crate) fn refuse(&mut self, pid: u32, born: Option<u64>, present: bool) {
        if !present && born.is_none() {
            return;
        }
        // Noted once, as what it is now: a note of the same id that is
        // older may be about a process that has ended since.
        self.refused.retain(|refused| refused.pid != pid);
        // A process that is judged by its time without a session has one
        // here, or it would not be noted.
        self.refused.push(Refused { pid, born, idle: None });
    }

    /// The processes that are not named to a booster, see [`Self::refuse`].
    pub(crate) fn refused(&self) -> Vec<u32> {
        self.refused.iter().map(|refused| refused.pid).collect()
    }

    /// The sessions on the device have changed at `now`: lets every process
    /// be named again that is not the one that was refused any more.
    /// `has_session` says whether a process has a session on the device,
    /// and `born` when the process with an id was started, `None` if there
    /// is none or Windows does not say.
    ///
    /// A refusal is about a process, and outlives its sessions. An app that
    /// cannot be held at its marker and opens a session for every track
    /// would otherwise be tried again with each: turned down, not heard for
    /// the wait of the booster, tripped and given up, for as long as it
    /// plays. So a process is named again only when it is no more:
    ///
    /// - **When the process has ended**, with or without another that got
    ///   its id: when it was started is not what was noted any more. That
    ///   is asked here, when a session ends, so that the note goes with the
    ///   process, and when one comes, so that a new process is never taken
    ///   for the one that was refused.
    /// - **After [`REFUSAL_REST`] without a session**, where Windows did
    ///   not say when the process was started. Then nothing tells whether
    ///   it has ended, and a long time without a session stands in for it.
    ///
    /// Apart from that only [`Self::forgive`] forgets.
    pub(crate) fn keep_refused(
        &mut self,
        now: Instant,
        has_session: impl Fn(u32) -> bool,
        born: impl Fn(u32) -> Option<u64>,
    ) {
        self.refused.retain_mut(|refused| {
            let rested = refused.idle.is_some_and(|since| now.saturating_duration_since(since) >= REFUSAL_REST);
            let ended = match refused.born {
                // Only asked for a process that is known by it.
                Some(noted) => born(refused.pid) != Some(noted),
                None => rested,
            };
            refused.idle = if has_session(refused.pid) { None } else { refused.idle.or(Some(now)) };
            !ended
        });
    }

    /// The plan is about to be carried out. Returns the sources that have
    /// to be stopped first, and waited for, before any session gets its own
    /// level back. Each is handed out once.
    ///
    /// Those are the sources that the booster plays and that the plan drops
    /// or leaves with less than they carried when the booster last heard of
    /// a plan: sessions that they carried are about to get their own level
    /// back. From here on they are not played as far as anybody here knows,
    /// and one that is planned still is armed again by the next [`step`]. A
    /// source that carries more than before stays armed; `step` finds the
    /// sessions that are new to it. With them come the sources that were
    /// given up while they played, see [`Self::fail`].
    ///
    /// It is asked here and not where the plan is made, see
    /// [`Self::regain`]: what counts is what the booster was told and what
    /// it is about to be told, and no plan that was made in between. No
    /// session gets its level back in between either, so a source whose
    /// plan is the same at both ends plays on, with every session it
    /// carries at the marker it was armed with.
    pub(crate) fn take_retired(&mut self) -> Vec<u32> {
        let Self { planned, started, retired, .. } = self;
        for start in started.iter_mut().filter(|start| start.armed.is_some()) {
            let covers = planned.iter().find(|source| source.pid == start.pid).map(|source| &source.covers);
            if !covers.is_some_and(|covers| start.carried.iter().all(|pid| covers.contains(pid))) {
                start.armed = None;
                if !retired.contains(&start.pid) {
                    retired.push(start.pid);
                }
            }
        }
        std::mem::take(retired)
    }

    /// The plan was handed to the booster, or the booster is gone because
    /// nothing is planned: what is planned now is what it knows.
    ///
    /// A source that the plan does not name has lost its capture with
    /// that, and has not started any more: named again later, it gets a new
    /// capture and starts again when that one hears it. A source that the
    /// plan names has kept its capture, whatever was planned in between,
    /// and is noted with what it carries now.
    pub(crate) fn told(&mut self) {
        let Self { planned, started, .. } = self;
        started.retain_mut(|start| {
            let source = planned.iter().find(|source| source.pid == start.pid);
            if let Some(source) = source {
                start.carried.clone_from(&source.covers);
            }
            source.is_some()
        });
    }

    /// Whether the sessions of `pid` are to be at a marker: exactly while a
    /// source that covers it has started.
    pub(crate) fn marks(&self, pid: u32) -> bool {
        let started = |source: &Planned| self.started.iter().any(|start| start.pid == source.pid);
        self.planned.iter().any(|source| source.covers.contains(&pid) && started(source))
    }

    /// The booster is gone: nothing is planned, nothing has started and
    /// nothing is left to stop. What is held against a process stays, see
    /// [`Self::refuse`], [`Self::gives_up_tripped`] and [`Self::may_arm`].
    ///
    /// A booster goes for many reasons: nothing is planned any more, it
    /// failed, it did not answer in time. None of them is somebody asking
    /// for an app to be tried again. Were a refusal forgotten with the
    /// booster, a device above 100 % would have the app that was given up
    /// planned again by the next sync, captured, turned down, tripped and
    /// given up again, and its booster with it if it was the only one: a
    /// loop that nobody started and nobody could stop. What is held
    /// against a process is forgotten by [`Self::forgive`], and a refusal
    /// when its process is no more, see [`Self::keep_refused`].
    pub(crate) fn clear(&mut self) {
        self.grouped.clear();
        self.looked_up = false;
        self.lines.clear();
        self.planned.clear();
        self.started.clear();
        self.retired.clear();
    }

    /// The user has turned the boost off. Everything that is held against
    /// a process is forgotten: that it was refused, the trips that nothing
    /// explained and the armings that were counted.
    ///
    /// Turning the boost off and on again is thus the way to have an app
    /// tried again that was given up, without closing it, and it is a way
    /// that takes somebody doing it: for why nothing less forgets, see
    /// [`Self::clear`] and [`Self::keep_refused`]. What made the app fail
    /// may still be there; then it is given up again, by the same rules.
    pub(crate) fn forgive(&mut self) {
        self.refused.clear();
        self.unexplained.clear();
        self.armings.clear();
    }
}

fn footprint(candidates: &[Candidate]) -> Vec<u32> {
    let mut footprint: Vec<_> = candidates.iter().map(|c| c.pid).collect();
    footprint.sort_unstable();
    footprint
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_marker_is_told_from_every_level_somebody_can_choose() {
        assert!(is_marker(MARKER) && is_marker(MARKER_TOP));
        // Windows may hand it back a little off.
        assert!(is_marker(MARKER * 0.5) && is_marker(MARKER * 5.0) && is_marker(MARKER_TOP * 1.1));
        // The smallest step of a mixer is a hundredth; silence is silence.
        for chosen in [0.0, 0.01, 0.005, 0.5, 1.0, MARKER_LIMIT] {
            assert!(!is_marker(chosen), "{chosen}");
        }
        for nonsense in [-MARKER, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(!is_marker(nonsense), "{nonsense}");
        }
        // Nobody hears it: 120 dB below full level, and 114 dB at the most.
        assert!((20.0 * marker(0.0).log10() + 120.0).abs() < 0.01);
        assert!(20.0 * marker(1.0).log10() < -113.9);
    }

    #[test]
    fn a_marker_carries_the_level_it_stands_in_for() {
        for percent in 0..=100 {
            let level = percent as f32 / 100.0;
            let marker = marker(level);
            assert!(is_marker(marker), "{percent}");
            assert!((MARKER..=MARKER_TOP).contains(&marker), "{percent}");
            assert_eq!(carried_level(marker), level, "{percent}");
            // Also when Windows hands it back a little off.
            assert_eq!(carried_level(marker * 1.000_01), level, "{percent}");
            assert_eq!(carried_level(marker * 0.999_99), level, "{percent}");
        }
        // A level between two steps comes back as the nearer one.
        assert_eq!(carried_level(marker(0.333)), 0.33);
        assert_eq!(carried_level(marker(0.0999)), 0.1);
    }

    #[test]
    fn every_marker_lies_between_one_and_two_millionths() {
        assert_eq!(marker(0.0), 1.0e-6);
        assert_eq!(marker(1.0), 2.0e-6);
        assert_eq!(marker(0.5), 1.5e-6);
        // Whatever is asked for, and in the order of the levels.
        let odd = [-1.0, 0.0, 1.0e-9, 0.25, 0.999, 1.0, 1.0e9, f32::MAX, f32::MIN, f32::NAN, f32::INFINITY];
        for level in odd {
            assert!((1.0e-6..=2.0e-6).contains(&marker(level)), "{level}");
        }
        for percent in 0..100 {
            assert!(marker(percent as f32 / 100.0) < marker((percent + 1) as f32 / 100.0), "{percent}");
        }
    }

    #[test]
    fn a_marker_carries_no_level_above_full() {
        // The part above full level is the booster's. After a crash there
        // is no booster.
        assert_eq!(marker(1.5), marker(1.0));
        assert_eq!(marker(f32::INFINITY), marker(0.0));
        assert_eq!(marker(-0.3), marker(0.0));
        assert_eq!(marker(f32::NAN), marker(0.0));
        assert_eq!(carried_level(marker(2.0)), 1.0);
    }

    #[test]
    fn whatever_is_read_as_a_marker_carries_a_level_that_can_be_set() {
        // From nothing to far beyond every marker, and what is no number.
        let steps = (0..=4000).map(|step| step as f32 * 5.0e-9);
        let odd = [-1.0, -MARKER, 0.5, 1.0, 7.0, f32::MAX, f32::MIN, f32::MIN_POSITIVE, f32::EPSILON];
        let none = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
        for read in steps.chain(odd).chain(none) {
            let level = carried_level(read);
            assert!((0.0..=1.0).contains(&level), "{read}: {level}");
            assert_eq!(level, (level * 100.0).round() / 100.0, "{read}: whole hundredths");
        }
        // Below every marker is silence, above every marker full level.
        assert_eq!(carried_level(MARKER * 0.5), 0.0);
        assert_eq!(carried_level(MARKER_LIMIT), 1.0);
        assert_eq!(carried_level(f32::NAN), 0.0);
    }

    #[test]
    fn no_level_is_written_that_would_read_as_the_marker() {
        for level in [0.0, 0.01, 0.3, 1.0, MARKER_LIMIT] {
            assert_eq!(written(level), level);
        }
        // A quiet session of an app that was turned far down.
        for level in [MARKER, 4.0e-6, 9.9e-6] {
            assert_eq!(written(level), 0.0);
        }
        for level in (0..=2000).map(|step| step as f32 / 1.0e6) {
            assert!(!is_marker(written(level)), "{level}");
        }
    }

    #[test]
    fn the_sessions_of_a_source_share_the_lowest_of_their_levels() {
        assert_eq!(lowest_level([0.8, 0.25, 1.0]), 0.25);
        assert_eq!(lowest_level([0.6]), 0.6);
        // Whichever comes first.
        assert_eq!(lowest_level([0.25, 0.8]), lowest_level([0.8, 0.25]));
        // None is read back louder than it was set after a crash.
        for levels in [[0.8, 0.25, 1.0], [1.0, 1.0, 1.0], [0.0, 0.5, 0.01], [0.33, 0.34, 0.35]] {
            let carried = carried_level(marker(lowest_level(levels)));
            assert!(levels.iter().all(|level| carried <= *level), "{levels:?}");
            assert!(levels.contains(&carried), "{levels:?}: the level of one of them");
        }
    }

    #[test]
    fn a_level_that_is_none_counts_as_what_its_marker_carries() {
        // Each is taken as `marker` takes it, so that the lowest is the one
        // that is carried.
        assert_eq!(lowest_level([1.5, 2.0]), 1.0, "a session holds no more than full level");
        assert_eq!(lowest_level([-0.5, 0.4]), 0.0);
        assert_eq!(lowest_level([0.4, f32::NAN]), 0.0, "not skipped: it counts as silence");
        assert_eq!(lowest_level([f32::NAN, 0.4]), 0.0);
        assert_eq!(lowest_level([f32::INFINITY, 0.4]), 0.0);
        assert_eq!(lowest_level([f32::NEG_INFINITY, 0.4]), 0.0);
        assert_eq!(lowest_level([]), 0.0, "a source without a session");
        for levels in [[1.5, 0.3], [f32::NAN, 0.3], [0.3, -1.0], [f32::INFINITY, f32::NAN]] {
            let lowest = lowest_level(levels);
            assert!((0.0..=1.0).contains(&lowest), "{levels:?}");
            assert!((MARKER..=MARKER_TOP).contains(&marker(lowest)), "{levels:?}");
        }
    }

    #[test]
    fn a_source_is_armed_only_after_its_marker_is_written() {
        let k = marker(0.5);
        // Nothing of it is played yet: write first, then tell the booster.
        // Whatever the sessions hold by now.
        assert_eq!(step(None, k, [None, None]), Step::Arm(k));
        assert_eq!(step(None, k, [Some(k), Some(k)]), Step::Arm(k), "armed again after it tripped");
        assert_eq!(step(None, k, [Some(marker(1.0)), None]), Step::Arm(k));
        assert_eq!(step(None, k, []), Step::Arm(k));
    }

    #[test]
    fn the_level_before_is_told_only_for_a_first_arming_from_one_plain_level() {
        let arm = Step::Arm(marker(1.0));
        // An app at full level that is taken above 100 %, with one session
        // or with several.
        assert_eq!(bridged_from(arm, true, [(Some(1.0), false)]), Some(1.0));
        assert_eq!(bridged_from(arm, true, [(Some(0.8), false), (Some(0.8), false), (Some(0.8), false)]), Some(0.8));
        // The lowest level that is told, and the highest there is.
        assert_eq!(bridged_from(arm, true, [(Some(MIN_FROM), false)]), Some(MIN_FROM));
        assert_eq!(MIN_FROM, 0.5);

        // Sessions at different levels: no one factor is right for both,
        // however close they are and whichever comes first.
        assert_eq!(bridged_from(arm, true, [(Some(1.0), false), (Some(0.5), false)]), None);
        assert_eq!(bridged_from(arm, true, [(Some(0.5), false), (Some(1.0), false)]), None);
        assert_eq!(bridged_from(arm, true, [(Some(0.8), false), (Some(0.8), false), (Some(0.799), false)]), None);

        // A session that held a marker already, whatever its level is for
        // the user and wherever it stands: one that was adopted, or one
        // that Windows gave the level of the others.
        assert_eq!(bridged_from(arm, true, [(Some(1.0), true)]), None);
        assert_eq!(bridged_from(arm, true, [(Some(1.0), false), (Some(1.0), true)]), None);
        assert_eq!(bridged_from(arm, true, [(Some(1.0), true), (Some(1.0), false)]), None);

        // A level that is none to multiply back from.
        let wrong = [
            MIN_FROM * 0.99,
            0.0,
            -0.5,
            marker(1.0),
            marker(0.0),
            MARKER_LIMIT,
            1.001,
            2.0,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ];
        for level in wrong {
            assert_eq!(bridged_from(arm, true, [(Some(level), false)]), None, "{level}");
            assert_eq!(bridged_from(arm, true, [(Some(1.0), false), (Some(level), false)]), None, "{level}");
            assert_eq!(bridged_from(arm, true, [(Some(level), false), (Some(level), false)]), None, "{level}");
        }

        // Not the first time a marker is written for this capture.
        assert_eq!(bridged_from(arm, false, [(Some(1.0), false)]), None);
        // A source that the booster played until now, in whatever way its
        // sessions are brought to the marker.
        for step in [Step::Rearm(marker(1.0)), Step::Rekey(marker(1.0)), Step::Keep] {
            assert_eq!(bridged_from(step, true, [(Some(1.0), false)]), None, "{step:?}");
        }
        // A source without a session.
        assert_eq!(bridged_from(arm, true, []), None);

        // A session whose level could not be read, alone or among others
        // that could, wherever it stands.
        assert_eq!(bridged_from(arm, true, [(None, false)]), None);
        assert_eq!(bridged_from(arm, true, [(Some(1.0), false), (None, false)]), None);
        assert_eq!(bridged_from(arm, true, [(None, false), (Some(1.0), false)]), None);
    }

    #[test]
    fn the_sessions_are_asked_for_their_level_only_for_a_first_arming() {
        // Asking is a call to Windows for every session, so it is left
        // where the answer decides nothing.
        let asked = std::cell::Cell::new(0);
        let ask = || {
            (0..3).map(|_| {
                asked.set(asked.get() + 1);
                (Some(1.0), false)
            })
        };
        let arm = Step::Arm(marker(1.0));
        assert_eq!(bridged_from(arm, false, ask()), None);
        for step in [Step::Rearm(marker(1.0)), Step::Rekey(marker(1.0)), Step::Keep] {
            assert_eq!(bridged_from(step, true, ask()), None);
        }
        assert_eq!(asked.get(), 0);
        assert_eq!(bridged_from(arm, true, ask()), Some(1.0));
        assert_eq!(asked.get(), 3);
    }

    #[test]
    fn a_capture_is_unmarked_until_a_marker_was_written_for_it() {
        let mut sources = sources(&[wanted(10, 1.5), wanted(20, 1.5), wanted(30, 1.5)], &[]);
        assert!(!sources.unmarked(10), "not heard yet: nothing is armed");
        play(&mut sources, 10);
        play(&mut sources, 20);
        play(&mut sources, 30);
        assert!(sources.unmarked(10));
        // Asking whether it may be armed writes nothing.
        let now = Instant::now();
        assert!(sources.may_arm(10, now));
        assert!(sources.unmarked(10));

        // Armed once, it never is again: not when the booster stops
        // playing it, and not when it trips.
        sources.arm(10, marker(1.0), 1);
        assert!(!sources.unmarked(10));
        sources.disarm(10);
        assert!(!sources.unmarked(10));
        sources.arm(10, marker(1.0), 2);
        assert!(sources.trip(10, 2));
        assert!(!sources.unmarked(10));

        // A session that refused its marker: the others were written, and
        // given their level back a moment ago.
        assert!(!sources.strike(20, now));
        assert!(!sources.unmarked(20));
        // Also long after it. Nothing forgets it but a new capture.
        assert!(!sources.unmarked(20));
        assert!(sources.unmarked(30), "each capture for itself");
        assert!(!sources.unmarked(99));

        // The app of 10 leaves the boost and comes back: a new capture,
        // which is heard anew.
        sources.regain(&[bystander(10, 0.8), wanted(20, 1.5), wanted(30, 1.5)]);
        carry_out(&mut sources);
        sources.regain(&[wanted(10, 1.5), wanted(20, 1.5), wanted(30, 1.5)]);
        assert!(!sources.unmarked(10));
        play(&mut sources, 10);
        assert!(sources.unmarked(10));
    }

    #[test]
    fn a_source_that_plays_is_left_alone_while_every_session_holds_its_marker() {
        let k = marker(0.5);
        assert_eq!(step(Some(k), k, [Some(k)]), Step::Keep);
        assert_eq!(step(Some(k), k, [Some(k), Some(k), Some(k)]), Step::Keep);
    }

    #[test]
    fn a_marker_that_changes_is_told_before_it_is_written() {
        // An app at 50 % is set to 80 %: all its sessions hold the marker
        // that the booster plays at, and get another one.
        let (old, new) = (marker(0.5), marker(0.8));
        assert_eq!(step(Some(old), new, [Some(old), Some(old)]), Step::Rekey(new));
        assert_eq!(step(Some(new), old, [Some(new)]), Step::Rekey(old), "down as well as up");
        // The booster gets by with being told because no marker is more
        // than twice another: it plays at the larger one for a moment.
        assert!(marker(1.0) / marker(0.0) <= 2.0);
    }

    #[test]
    fn a_session_that_is_not_at_the_marker_stops_the_booster_first() {
        let k = marker(0.5);
        // A session that is new to the family, or that somebody else has set.
        assert_eq!(step(Some(k), k, [Some(k), None]), Step::Rearm(k));
        assert_eq!(step(Some(k), k, [None]), Step::Rearm(k));
        // One that holds another marker than the booster was told, however
        // close: the booster divides by exactly one number.
        assert_eq!(step(Some(k), k, [Some(k), Some(marker(0.51))]), Step::Rearm(k));
        // Also when the marker is to change anyway: told a new one, the
        // booster would go on playing the session that is somewhere else.
        let new = marker(0.8);
        assert_eq!(step(Some(k), new, [Some(k), None]), Step::Rearm(new));
        assert_eq!(step(Some(k), new, [Some(new), Some(new)]), Step::Rearm(new), "written before it was told");
    }

    #[test]
    fn a_session_that_turns_up_at_the_marker_of_its_source_is_taken_in_without_a_gap() {
        let k = marker(0.5);
        // A boosted app opens another session. Windows gives it the level
        // that the app had last, which is the marker its sessions hold.
        assert_eq!(step(Some(k), k, [Some(k), Some(k)]), Step::Keep);
        // It may ask for another marker with the level it is repaired to,
        // which is told and written like any other change.
        let new = marker(0.3);
        assert_eq!(step(Some(k), new, [Some(k), Some(k)]), Step::Rekey(new));
        // One that turns up at a marker from another day is not the same.
        assert_eq!(step(Some(k), k, [Some(k), Some(marker(0.8))]), Step::Rearm(k));
        // Nor is one that turns up at a level of its own.
        assert_eq!(step(Some(k), k, [Some(k), None]), Step::Rearm(k));
    }

    #[test]
    fn an_engine_that_was_told_nothing_owns_no_marker() {
        assert_eq!(Mode::default(), Mode::Untold);
        assert!(!Mode::Untold.owns_markers() && !Mode::Untold.allows_boost());
        assert_eq!(Mode::told(false), Mode::Off);
        assert!(Mode::Off.owns_markers() && !Mode::Off.allows_boost());
        assert_eq!(Mode::told(true), Mode::On);
        assert!(Mode::On.owns_markers() && Mode::On.allows_boost());
    }

    #[test]
    fn a_device_level_splits_into_endpoint_and_factor() {
        let split = |level| split_device_level(level, limit(true));
        assert_eq!(split(0.0), Some((0.0, 1.0)));
        assert_eq!(split(0.4), Some((0.4, 1.0)));
        assert_eq!(split(1.0), Some((1.0, 1.0)));
        assert_eq!(split(1.5), Some((1.0, 1.5)));
        assert_eq!(split(2.0), Some((1.0, 2.0)));
        assert_eq!(split(7.0), Some((1.0, MAX_BOOST)));
        assert_eq!(split(-1.0), Some((0.0, 1.0)));
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(split(bad), None);
        }
        // What is reported is what was asked for.
        for level in [0.0, 0.37, 1.0, 1.01, 1.5, 2.0] {
            let (scalar, factor) = split(level).unwrap();
            assert_eq!(device_level(scalar, factor), level);
        }
    }

    #[test]
    fn without_boost_a_device_stops_at_full_level() {
        let split = |level| split_device_level(level, limit(false));
        assert_eq!(split(0.4), Some((0.4, 1.0)));
        assert_eq!(split(1.5), Some((1.0, 1.0)));
        assert_eq!(split(f32::NAN), None);
    }

    #[test]
    fn a_change_from_outside_keeps_the_factor() {
        // 150 %, then two taps on the volume key of the keyboard.
        let (_, factor) = split_device_level(1.5, limit(true)).unwrap();
        assert_eq!(device_level(0.96, factor), 0.96 * 1.5);
        assert_eq!(device_level(0.0, factor), 0.0);
    }

    #[test]
    fn an_app_level_above_full_is_kept_beside_the_sessions() {
        let split = |level| split_app_level(level, limit(true));
        assert_eq!(split(0.0), Some((0.0, None)));
        assert_eq!(split(0.6), Some((0.6, None)));
        assert_eq!(split(1.0), Some((1.0, None)));
        assert_eq!(split(1.25), Some((1.0, Some(1.25))));
        assert_eq!(split(9.0), Some((1.0, Some(MAX_BOOST))));
        assert_eq!(split(-0.1), Some((0.0, None)));
        assert_eq!(split(f32::NAN), None);
        // An app that cannot be boosted stops where Windows does.
        assert_eq!(split_app_level(1.25, limit(false)), Some((1.0, None)));
        assert_eq!(split_app_level(f32::INFINITY, limit(false)), None);
    }

    #[test]
    fn an_app_reports_the_kept_level_only_above_full() {
        assert_eq!(app_level(1.0, Some(1.7)), 1.7);
        assert_eq!(app_level(0.3, None), 0.3);
        // A level that only waits for the return of the app is not above.
        assert_eq!(app_level(0.3, Some(0.8)), 0.3);
        assert_eq!(app_level(0.3, Some(1.0)), 0.3);
    }

    #[test]
    fn system_sounds_and_refused_processes_cannot_be_captured() {
        assert!(is_process(7, false));
        assert!(!is_process(0, false) && !is_process(0, true) && !is_process(7, true));
        assert!(can_capture(7, false, &[]));
        assert!(can_capture(7, false, &[8, 9]));
        assert!(!can_capture(7, false, &[8, 7]));
        assert!(!can_capture(0, false, &[]));
        assert!(!can_capture(0, true, &[]));
        assert!(!can_capture(7, true, &[]), "system sounds that report a host process");
    }

    #[test]
    fn an_app_is_boosted_only_when_a_level_asks_for_more_than_full() {
        assert!(is_boosted(true, true, 1.2, 1.0));
        assert!(is_boosted(true, true, 0.5, 1.5), "the device is boosted");
        assert!(is_boosted(true, true, 0.0, 2.0));
        assert!(!is_boosted(true, true, 1.0, 1.0));
        assert!(!is_boosted(true, true, 0.3, 1.0));
        assert!(!is_boosted(false, true, 1.2, 1.5), "boost is off");
        assert!(!is_boosted(true, false, 1.2, 1.5), "it cannot be captured");
    }

    #[test]
    fn the_gain_is_the_level_of_the_app_times_the_factor_of_the_device() {
        assert_eq!(gain(1.5, 1.0), 1.5);
        assert_eq!(gain(0.5, 1.5), 0.75);
        assert_eq!(gain(2.0, 2.0), 4.0);
        assert_eq!(gain(0.0, 2.0), 0.0);
        assert_eq!(gain(9.0, 9.0), MAX_GAIN);
        assert_eq!(gain(-1.0, 1.0), 0.0);
    }

    #[test]
    fn a_launcher_and_its_game_at_one_level_are_played_as_one_source() {
        // A launcher (10) and its game (20), both at 150 %.
        let parents = [(20, 10)];
        let planned = plan(&[wanted(10, gain(1.5, 1.0)), wanted(20, gain(1.5, 1.0))], family(&parents));
        assert_eq!(planned, [source(10, 1.5, &[10, 20])]);
    }

    #[test]
    fn a_family_that_differs_only_in_who_is_muted_is_played_as_one() {
        // It is, because nothing that a plan is made of knows of a mute: a
        // capture is taken behind the mute, so what is muted is silent in
        // the copy by itself, see `gain`. No value could show that, since
        // there is no place to put a mute in. So this holds the pieces to
        // their shape, and does not build any more when one of them gets a
        // mute: a gain is made of a level and a factor, whether an app is
        // boosted of those and of what is allowed and possible, and a
        // candidate of what is named here, by the function that the engine
        // makes its candidates with.
        //
        // What it does not show is what the engine hands that function. The
        // level it passes is that of the app, which has no mute in it
        // either, but that is `Device::candidates` and `Device::app_level`
        // in the engine, where the sessions are objects of Windows: no test
        // reaches them.
        let gain: fn(f32, f32) -> f32 = gain;
        let is_boosted: fn(bool, bool, f32, f32) -> bool = is_boosted;
        let new: fn(u32, f32, f32, bool, bool, bool) -> Candidate = Candidate::new;
        let candidate = |pid: u32, level: f32| {
            let made = new(pid, level, 1.0, true, true, false);
            let Candidate { pid: _, gain: _, wanted: _, blocked: _ } = made;
            let (gain, wanted) = (gain(level, 1.0), is_boosted(true, true, level, 1.0));
            assert_eq!(made, Candidate { pid, gain, wanted, blocked: false });
            made
        };
        // A launcher (10) that is muted and its game (20) that is not, both
        // at 150 %: the same level, so the same gain, so one source.
        let parents = [(20, 10)];
        let (muted, heard) = (candidate(10, 1.5), candidate(20, 1.5));
        assert_eq!(muted.gain, heard.gain);
        assert_eq!(plan(&[muted, heard], family(&parents)), [source(10, 1.5, &[10, 20])]);
        // With a mute in the gain, as it once was, the launcher would ask
        // for nothing and the family would have come apart like this one.
        let apart = plan(&[candidate(10, 0.0), candidate(20, 1.5)], family(&parents));
        assert_eq!(apart, [source(20, 1.5, &[20])]);
    }

    #[test]
    fn a_candidate_is_wanted_only_where_its_app_is_boosted_and_its_process_can_be_asked_for() {
        let candidate = |allowed, capturable, blocked| Candidate::new(10, 1.5, 1.0, allowed, capturable, blocked);
        assert_eq!(candidate(true, true, false), wanted(10, 1.5));
        // Not allowed, or refused: it is still there, for the family that
        // may carry its sound, and asks for the same gain.
        for (allowed, capturable) in [(false, true), (true, false), (false, false)] {
            let unwanted = Candidate { pid: 10, gain: 1.5, wanted: false, blocked: false };
            assert_eq!(candidate(allowed, capturable, false), unwanted);
        }
        // What is blocked is said as it is, and decides nothing else here.
        assert_eq!(candidate(true, true, true), Candidate { blocked: true, ..wanted(10, 1.5) });
        // An app at 80 % under a device at 150 % is boosted by the device.
        assert_eq!(Candidate::new(10, 0.8, 1.5, true, true, false), wanted(10, 0.8 * 1.5));
        assert_eq!(Candidate::new(10, 0.8, 1.0, true, true, false), bystander(10, 0.8));
    }

    #[test]
    fn only_a_session_at_a_level_of_its_own_can_explain_a_trip() {
        // A session of a process that nobody knew of, at whatever level it
        // was left: that is loud in the capture.
        assert!(plays_at_own_level(10, false, false));
        // One that turned up at a marker is not: it explains nothing, and
        // a source must not be armed again on its account.
        assert!(!plays_at_own_level(10, false, true));
        // System sounds and what has no process are in no capture.
        assert!(!plays_at_own_level(10, true, false));
        assert!(!plays_at_own_level(0, false, false));
    }

    #[test]
    fn the_loudest_boost_is_not_cut_by_the_booster() {
        assert_eq!(gain(MAX_BOOST, MAX_BOOST), MAX_BOOST * MAX_BOOST);
    }

    #[test]
    fn a_stray_marker_is_repaired_to_the_level_of_its_app() {
        // What is remembered for the app counts before what the marker says.
        assert_eq!(repair_level(Some(0.4), marker(0.9)), 0.4);
        assert_eq!(repair_level(Some(0.0), marker(0.9)), 0.0);
        // The part above full level is the booster's, not the session's.
        assert_eq!(repair_level(Some(1.6), marker(0.9)), 1.0);
        // An app that was turned down to next to nothing stays silent.
        assert_eq!(repair_level(Some(4.0e-6), marker(0.9)), 0.0);
    }

    #[test]
    fn a_stray_marker_nobody_remembers_is_repaired_to_the_level_it_carries() {
        // The device at 150 % and a chat app at 10 %, so that the app was
        // captured and its session held at a marker. EarRust was killed. The next
        // one finds the marker and knows nothing of the app.
        let left_behind = marker(0.1);
        assert_eq!(repair_level(None, left_behind), 0.1, "not at full level");
        assert_eq!(repair_level(Some(f32::NAN), left_behind), 0.1);
        for percent in 0..=100 {
            let level = percent as f32 / 100.0;
            assert_eq!(repair_level(None, marker(level)), level, "{percent}");
        }
        // An app that was above full level comes back at full level.
        assert_eq!(repair_level(None, marker(1.5)), 1.0);
        // And whatever Windows made of the marker, never above it, and never
        // at a level that would be found as a marker again.
        for read in [f32::MIN_POSITIVE, MARKER * 0.5, 9.99e-6, MARKER_LIMIT, 1.0, 7.0, f32::NAN, f32::INFINITY] {
            let level = repair_level(None, read);
            assert!((0.0..=1.0).contains(&level) && !is_marker(level), "{read}: {level}");
        }
    }

    #[test]
    fn a_marker_read_back_never_becomes_a_level() {
        // While we hold the session at a marker it is what we expect.
        assert_eq!(read_back(MARKER, true, 0.7, true), ReadBack::Known);
        assert_eq!(read_back(MARKER * 1.01, true, 0.7, true), ReadBack::Known);
        // Otherwise it was left behind and is put right.
        assert_eq!(read_back(MARKER, false, 0.7, true), ReadBack::StrayMarker);
        assert_eq!(read_back(MARKER, false, 0.0, true), ReadBack::StrayMarker);
    }

    #[test]
    fn a_marker_is_ours_whatever_level_it_carries() {
        for percent in 0..=100 {
            let marker = marker(percent as f32 / 100.0);
            // The level of a marked session was set to 70 % a moment ago,
            // and the marker for it is written or still on its way.
            assert_eq!(read_back(marker, true, 0.7, true), ReadBack::Known, "{percent}");
            assert_eq!(read_back(marker, false, 0.7, true), ReadBack::StrayMarker, "{percent}");
        }
        // Somebody else gave the session a level again.
        assert_eq!(read_back(0.1, true, 0.1, true), ReadBack::Taken(0.1));
    }

    #[test]
    fn a_level_set_by_somebody_else_is_taken_over() {
        assert_eq!(read_back(0.7, false, 0.7, true), ReadBack::Known);
        assert_eq!(read_back(0.3, false, 0.7, true), ReadBack::Taken(0.3));
        assert_eq!(read_back(0.0, false, 0.7, true), ReadBack::Taken(0.0));
        // A marked session that holds a level again was set in another
        // mixer, even to the very level it has for us.
        assert_eq!(read_back(0.3, true, 0.7, true), ReadBack::Taken(0.3));
        assert_eq!(read_back(0.7, true, 0.7, true), ReadBack::Taken(0.7));
        assert_eq!(read_back(0.0, true, 0.7, true), ReadBack::Taken(0.0));
    }

    #[test]
    fn a_level_we_wrote_as_silence_is_known_when_it_comes_back() {
        assert_eq!(written(4.0e-6), 0.0);
        assert_eq!(read_back(0.0, false, 4.0e-6, true), ReadBack::Known);
        assert_eq!(read_back(0.0, false, 4.0e-6, false), ReadBack::Known);
        assert_eq!(read_back(0.2, false, 4.0e-6, true), ReadBack::Taken(0.2));
    }

    #[test]
    fn an_engine_that_owns_no_marker_reads_it_as_any_other_level() {
        // First read of a session that another EarRust is boosting.
        assert_eq!(read_back(MARKER, false, 0.0, false), ReadBack::Taken(MARKER));
        assert_eq!(read_back(MARKER, false, MARKER, false), ReadBack::Known);
        assert_eq!(read_back(0.5, false, MARKER, false), ReadBack::Taken(0.5));
        assert_eq!(read_back(0.5, false, 0.5, false), ReadBack::Known);
    }

    #[test]
    fn only_a_level_above_full_is_kept_for_an_app_that_was_set() {
        let mut levels = AppLevels::default();
        levels.choose("a", split_app_level(1.5, 2.0).unwrap().1);
        assert_eq!(levels.above("a"), Some(1.5));
        levels.choose("a", split_app_level(1.8, 2.0).unwrap().1);
        assert_eq!(levels.above("a"), Some(1.8));
        levels.choose("a", split_app_level(0.8, 2.0).unwrap().1);
        assert_eq!(levels.get("a"), None);
        assert!(levels.is_empty());

        levels.choose("a", Some(1.5));
        levels.forget("a");
        assert_eq!(levels.get("a"), None, "another mixer took over");
        levels.forget("never there");
    }

    #[test]
    fn an_app_that_left_while_marked_finds_its_level_again() {
        let mut levels = AppLevels::default();
        levels.park("quiet", 0.4);
        assert_eq!(levels.get("quiet"), Some(0.4));
        assert_eq!(levels.above("quiet"), None, "it is not boosted by itself");
        assert_eq!(repair_level(levels.get("quiet"), marker(0.2)), 0.4);
        // Its session is back and holds the level from here on.
        levels.unpark("quiet");
        assert_eq!(levels.get("quiet"), None);
    }

    #[test]
    fn an_app_that_was_above_full_is_boosted_again_when_it_returns() {
        let mut levels = AppLevels::default();
        levels.choose("loud", Some(1.5));
        // Its last session ends, marked or not, and a new one comes.
        levels.park("loud", 1.5);
        assert_eq!(repair_level(levels.get("loud"), marker(1.0)), 1.0);
        levels.unpark("loud");
        assert_eq!(levels.above("loud"), Some(1.5));
    }

    #[test]
    fn the_end_of_the_boost_leaves_no_level_above_full() {
        let mut levels = AppLevels::default();
        assert!(!levels.end_boost());
        levels.choose("loud", Some(1.5));
        levels.park("gone and loud", 2.0);
        levels.park("gone and quiet", 0.4);
        levels.park("gone at full", 1.0);
        assert!(levels.end_boost());
        assert_eq!(levels.get("loud"), None);
        // Repaired to full level without an entry, which is where it belongs:
        // its marker carries no more than that.
        assert_eq!(repair_level(levels.get("gone and loud"), marker(2.0)), 1.0);
        assert_eq!(levels.get("gone and quiet"), Some(0.4));
        assert_eq!(levels.get("gone at full"), Some(1.0));
        assert!(!levels.end_boost(), "nothing more to end");
    }

    #[test]
    fn a_device_that_goes_keeps_the_levels_of_what_it_marked() {
        let mut levels = AppLevels::default();
        levels.choose("loud", Some(1.5));
        levels.park("gone", 0.4);
        levels.park("gone and loud", 1.5);
        let marked = [("loud".to_owned(), 1.5), ("quiet".to_owned(), 0.25)];
        let kept = levels.for_return(marked);
        assert_eq!(kept.get("loud"), Some(1.0), "no boost waits for the device");
        assert_eq!(kept.get("quiet"), Some(0.25));
        assert_eq!(kept.get("gone"), Some(0.4));
        assert_eq!(kept.get("gone and loud"), None);
        assert_eq!(kept.above("loud"), None);

        assert!(AppLevels::default().for_return([]).is_empty());
        let mut only_loud = AppLevels::default();
        only_loud.choose("loud", Some(1.5));
        assert!(only_loud.for_return([]).is_empty(), "nothing was marked");
    }

    fn wanted(pid: u32, gain: f32) -> Candidate {
        Candidate { pid, gain, wanted: true, blocked: false }
    }

    fn bystander(pid: u32, gain: f32) -> Candidate {
        Candidate { pid, gain, wanted: false, blocked: false }
    }

    /// A process with sound that belongs to another device.
    fn blocked(pid: u32) -> Candidate {
        Candidate { pid, gain: 1.0, wanted: false, blocked: true }
    }

    /// A lineage from pairs of a process and its parent.
    fn family(parents: &[(u32, u32)]) -> impl Fn(u32) -> Vec<u32> + '_ {
        |pid| {
            let mut line = vec![pid];
            while let Some(&(_, parent)) = parents.iter().find(|(child, _)| *child == line[line.len() - 1]) {
                line.push(parent);
            }
            line
        }
    }

    fn source(pid: u32, gain: f32, covers: &[u32]) -> Planned {
        Planned { pid, gain, covers: covers.to_vec() }
    }

    #[test]
    fn processes_that_are_not_related_are_each_named() {
        let candidates = [wanted(10, 1.5), wanted(20, 2.0), wanted(30, 0.0)];
        let planned = plan(&candidates, family(&[(10, 1), (20, 1), (30, 2)]));
        assert_eq!(planned, [source(10, 1.5, &[10]), source(20, 2.0, &[20]), source(30, 0.0, &[30])]);
        assert_eq!(plan(&[], family(&[])), []);
    }

    #[test]
    fn a_process_is_carried_by_the_top_of_its_family() {
        // A launcher (10), the game it started (20) and a helper of the game
        // (30); 40 has nothing to do with them.
        let parents = [(20, 10), (30, 20), (40, 1)];
        let candidates = [wanted(30, 1.5), wanted(10, 1.5), wanted(40, 1.2), wanted(20, 1.5)];
        let planned = plan(&candidates, family(&parents));
        // Named once, whichever order they come in.
        assert_eq!(planned, [source(10, 1.5, &[30, 10, 20]), source(40, 1.2, &[40])]);
    }

    #[test]
    fn a_family_is_only_played_as_one_when_all_of_it_asks_for_the_same_gain() {
        let parents = [(20, 10), (30, 1)];
        // The launcher at 100 %, its game at 20 %, the device at 120 %: one
        // gain for both would make the game six times as loud as it was set,
        // or the launcher a fifth of it. The launcher is left to Windows.
        let planned = plan(&[wanted(10, 1.2), wanted(20, 0.24), wanted(30, 1.2)], family(&parents));
        assert_eq!(planned, [source(20, 0.24, &[20]), source(30, 1.2, &[30])]);
        assert_eq!(plan(&[wanted(20, 1.2), wanted(10, 0.24)], family(&parents)), [source(20, 1.2, &[20])]);
        // One of them is turned down to nothing.
        assert_eq!(plan(&[wanted(10, 0.0), wanted(20, 1.5)], family(&parents)), [source(20, 1.5, &[20])]);
        assert_eq!(plan(&[wanted(10, 1.5), wanted(20, 0.0)], family(&parents)), [source(20, 0.0, &[20])]);
        // Both are: nothing is heard, as it was asked.
        assert_eq!(plan(&[wanted(10, 0.0), wanted(20, 0.0)], family(&parents)), [source(10, 0.0, &[10, 20])]);
    }

    #[test]
    fn gains_closer_than_a_step_of_a_mixer_are_the_same() {
        let parents = [(20, 10), (30, 10)];
        // What Windows hands back is not always what was set.
        let planned = plan(&[wanted(10, 1.503), wanted(20, 1.5), wanted(30, 1.504)], family(&parents));
        assert_eq!(planned, [source(10, 1.5, &[10, 20, 30])], "the smallest: none is louder than set");
        // The next level is another one.
        assert_eq!(plan(&[wanted(10, 1.5), wanted(20, 1.51)], family(&parents)), [source(20, 1.51, &[20])]);
        // Not from one to the next, but from the smallest to the largest.
        let planned = plan(&[wanted(10, 1.5), wanted(20, 1.503), wanted(30, 1.506)], family(&parents));
        assert_eq!(planned, [source(20, 1.503, &[20]), source(30, 1.506, &[30])]);
    }

    #[test]
    fn a_game_stays_boosted_whatever_its_launcher_is_set_to() {
        // The launcher (10) at 100 % and the game (20) at 150 %, the device
        // not above 100 %: nobody wants anything of the launcher.
        let parents = [(20, 10)];
        let alone = [source(20, 1.5, &[20])];
        assert_eq!(plan(&[bystander(10, 1.0), wanted(20, 1.5)], family(&parents)), alone);
        // The launcher is dragged up. On the way it is left out, and the
        // source of the game is the same all the time.
        for level in [1.01, 1.2, 1.49, 1.51, 2.0] {
            assert_eq!(plan(&[wanted(10, level), wanted(20, 1.5)], family(&parents)), alone, "{level}");
        }
        // Where the levels meet, one capture carries both.
        let planned = plan(&[wanted(10, 1.5), wanted(20, 1.5)], family(&parents));
        assert_eq!(planned, [source(10, 1.5, &[10, 20])]);
    }

    #[test]
    fn only_the_parent_is_left_out_when_its_children_ask_for_other_gains() {
        // The device at 150 %. The parent (10) at 100 %; its children at
        // 50 % (20), at nothing (30) and at 100 % (40), which has a child
        // (50) at 100 % as well.
        let parents = [(20, 10), (30, 10), (40, 10), (50, 40)];
        let candidates = [wanted(10, 1.5), wanted(20, 0.75), wanted(30, 0.0), wanted(40, 1.5), wanted(50, 1.5)];
        let planned = plan(&candidates, family(&parents));
        // 40 asks for the same as the parent, but no capture of the parent
        // comes without the others.
        assert_eq!(planned, [source(20, 0.75, &[20]), source(30, 0.0, &[30]), source(40, 1.5, &[40, 50])]);
    }

    #[test]
    fn a_family_is_cut_from_the_top_down_until_what_is_left_asks_for_the_same() {
        // A (10) started B (20), which started C (30).
        let parents = [(20, 10), (30, 20)];
        let planned = plan(&[wanted(10, 1.2), wanted(20, 1.5), wanted(30, 1.5)], family(&parents));
        assert_eq!(planned, [source(20, 1.5, &[20, 30])], "A is not like B and C");
        // A and B are alike, but neither comes without C.
        let planned = plan(&[wanted(10, 1.5), wanted(20, 1.5), wanted(30, 1.2)], family(&parents));
        assert_eq!(planned, [source(30, 1.2, &[30])]);
        let planned = plan(&[wanted(10, 1.5), wanted(20, 1.2), wanted(30, 1.5)], family(&parents));
        assert_eq!(planned, [source(30, 1.5, &[30])], "B stands between them");
        // Nobody wants anything of C, which then cannot be played alone.
        assert_eq!(plan(&[wanted(10, 1.5), wanted(20, 1.5), bystander(30, 0.8)], family(&parents)), []);
        let planned = plan(&[wanted(10, 1.5), wanted(20, 1.5), wanted(30, 1.5)], family(&parents));
        assert_eq!(planned, [source(10, 1.5, &[10, 20, 30])]);
    }

    #[test]
    fn no_process_is_carried_by_two_sources() {
        // Two trees, 10 and 60, in every mix of three gains.
        let parents = [(20, 10), (30, 20), (40, 20), (50, 10), (70, 60)];
        let pids = [10, 20, 30, 40, 50, 60, 70];
        let gains = [0.0, 1.2, 1.5];
        for mix in 0..gains.len().pow(pids.len() as u32) {
            let gain = |at: usize| gains[mix / gains.len().pow(at as u32) % gains.len()];
            let candidates: Vec<Candidate> = pids.iter().enumerate().map(|(at, &pid)| wanted(pid, gain(at))).collect();
            let planned = plan(&candidates, family(&parents));
            for candidate in &candidates {
                let carriers: Vec<&Planned> = planned.iter().filter(|s| s.covers.contains(&candidate.pid)).collect();
                assert!(carriers.len() <= 1, "{candidates:?}");
                // And what carries it plays it as it was set.
                assert!(carriers.iter().all(|source| source.gain == candidate.gain), "{candidates:?}");
            }
            for source in &planned {
                // A capture carries all that is below its process.
                let below = pids.iter().filter(|&&pid| family(&parents)(pid).contains(&source.pid));
                assert!(below.eq(source.covers.iter()), "{candidates:?}");
            }
        }
    }

    #[test]
    fn a_family_is_followed_through_processes_without_sessions() {
        // 20 plays nothing on this device, but 30 is still below 10.
        let parents = [(20, 10), (30, 20)];
        let planned = plan(&[wanted(10, 1.5), wanted(30, 1.5)], family(&parents));
        assert_eq!(planned, [source(10, 1.5, &[10, 30])]);
        // And 20 has no gain that could differ from theirs.
        assert_eq!(plan(&[wanted(10, 1.5), wanted(30, 1.1)], family(&parents)), [source(30, 1.1, &[30])]);
    }

    #[test]
    fn a_process_below_a_source_counts_though_nobody_wants_it() {
        // Only the launcher is to be boosted. Its capture would play the game
        // as well, at the gain of the launcher.
        let parents = [(20, 10)];
        assert_eq!(plan(&[wanted(10, 1.5), bystander(20, 0.6)], family(&parents)), []);
        assert_eq!(plan(&[wanted(10, 0.0), bystander(20, 0.6)], family(&parents)), [], "a launcher at nothing");
        // A game that asks for the same is covered, and marked with it.
        let planned = plan(&[wanted(10, 0.0), bystander(20, 0.0)], family(&parents));
        assert_eq!(planned, [source(10, 0.0, &[10, 20])]);
    }

    #[test]
    fn a_process_above_a_source_is_left_alone() {
        // Only the game is boosted: the launcher is not in its capture.
        let parents = [(20, 10)];
        let planned = plan(&[bystander(10, 0.9), wanted(20, 1.5)], family(&parents));
        assert_eq!(planned, [source(20, 1.5, &[20])]);
    }

    #[test]
    fn nothing_is_named_when_nothing_is_wanted() {
        let parents = [(20, 10)];
        assert_eq!(plan(&[bystander(10, 0.9), bystander(20, 0.5)], family(&parents)), []);
    }

    #[test]
    fn a_family_whose_top_was_refused_is_named_from_the_next_one_down() {
        // The capture of 10 failed, so it is no candidate any more.
        let parents = [(20, 10), (30, 20), (40, 10)];
        let planned = plan(&[wanted(20, 1.5), wanted(30, 1.5), wanted(40, 1.2)], family(&parents));
        assert_eq!(planned, [source(20, 1.5, &[20, 30]), source(40, 1.2, &[40])]);
    }

    #[test]
    fn a_family_with_sound_for_another_device_is_not_named() {
        // The launcher (10) is boosted here, but the game it started (20)
        // plays on the headphones: a capture of 10 would bring it over.
        let parents = [(20, 10), (30, 10), (40, 1)];
        let candidates = [wanted(10, 1.5), blocked(20), bystander(30, 0.5), wanted(40, 1.2)];
        assert_eq!(plan(&candidates, family(&parents)), [source(40, 1.2, &[40])]);
        // Whichever of them comes first.
        let candidates = [blocked(20), wanted(40, 1.2), wanted(10, 1.5)];
        assert_eq!(plan(&candidates, family(&parents)), [source(40, 1.2, &[40])]);
    }

    #[test]
    fn a_process_that_plays_elsewhere_blocks_only_what_would_capture_it() {
        // 10 started 20 and 30; 30 started 40, which plays on the headphones,
        // and 50.
        let parents = [(20, 10), (30, 10), (40, 30), (50, 30)];
        let candidates = [wanted(10, 1.5), wanted(20, 1.5), wanted(30, 1.5), blocked(40), wanted(50, 1.5)];
        // Neither 10 nor 30 comes without 40. Next to it and below it, the
        // captures do not reach it.
        assert_eq!(plan(&candidates, family(&parents)), [source(20, 1.5, &[20]), source(50, 1.5, &[50])]);
    }

    #[test]
    fn a_blocked_process_is_not_named_but_what_it_started_can_be() {
        let parents = [(20, 10)];
        // Marked as wanted by mistake: blocked counts.
        let confused = Candidate { wanted: true, ..blocked(10) };
        assert_eq!(plan(&[confused], family(&parents)), []);
        // The game is not carried by a capture of the launcher that is not
        // made, and its own capture does not reach up to the launcher.
        assert_eq!(plan(&[blocked(10), wanted(20, 1.5)], family(&parents)), [source(20, 1.5, &[20])]);
    }

    #[test]
    fn a_process_the_table_does_not_know_stands_for_itself() {
        let unknown = |_: u32| Vec::new();
        assert_eq!(plan(&[wanted(10, 1.5), bystander(20, 0.5)], unknown), [source(10, 1.5, &[10])]);
    }

    fn sources(candidates: &[Candidate], parents: &[(u32, u32)]) -> Sources {
        let mut sources = Sources::default();
        sources.regroup(candidates, family(parents));
        sources
    }

    /// Lets the booster hear the source of `pid`.
    fn play(sources: &mut Sources, pid: u32) {
        assert!(sources.start(pid), "planned and not started");
    }

    /// Lets the booster hear the source of `pid` and play it at `marker`.
    fn arm(sources: &mut Sources, pid: u32, marker: f32, arming: u64) {
        play(sources, pid);
        sources.arm(pid, marker, arming);
    }

    fn live(pid: u32, covers: &[u32], armed: Option<f32>) -> Live {
        Live { pid, covers: covers.to_vec(), armed }
    }

    /// Carries the plan out the way the engine does at the end of a sync:
    /// returns the sources that had to be stopped first, and lets the
    /// booster know the plan.
    fn carry_out(sources: &mut Sources) -> Vec<u32> {
        let retired = sources.take_retired();
        sources.told();
        retired
    }

    #[test]
    fn a_session_is_marked_only_when_the_capture_of_its_source_is_heard() {
        let mut sources = sources(&[wanted(10, 1.5), wanted(20, 1.5)], &[]);
        assert!(!sources.marks(10), "named, but the capture has delivered nothing");
        assert_eq!(sources.started(), []);
        assert!(sources.start(10));
        // At once: the booster plays nothing of it before it is armed, and
        // it is armed with the marker that is written now.
        assert!(sources.marks(10));
        assert_eq!(sources.started(), [live(10, &[10], None)]);
        assert!(!sources.marks(20), "another source");
        assert!(!sources.marks(99), "no candidate");
    }

    #[test]
    fn a_source_is_played_from_its_arming_until_it_is_disarmed() {
        let k = marker(0.5);
        let mut sources = sources(&[wanted(10, 1.5), wanted(20, 1.5), wanted(30, 1.5)], &[(20, 10)]);
        sources.arm(10, k, 1);
        assert_eq!(sources.armed(10), None, "not before the booster hears it");
        play(&mut sources, 10);
        assert_eq!(sources.armed(10), None, "heard, and nothing of it is played");
        assert_eq!(sources.armed_over(10), None);

        sources.arm(10, k, 1);
        assert_eq!(sources.armed(10), Some(k));
        assert_eq!(sources.started(), [live(10, &[10, 20], Some(k))]);
        // Whoever is about to write to a session of the family finds the
        // source to stop.
        assert_eq!(sources.armed_over(10), Some(10));
        assert_eq!(sources.armed_over(20), Some(10));
        assert_eq!(sources.armed_over(30), None, "planned, not played");
        assert_eq!(sources.armed_over(99), None);

        // The marker of the sessions changes: the same arming, another level.
        let new = marker(0.8);
        sources.rekey(10, new);
        assert_eq!(sources.armed(10), Some(new));
        sources.rekey(30, new);
        assert_eq!(sources.armed(30), None, "a source that is not played has no level to change");

        sources.disarm(10);
        assert_eq!(sources.armed(10), None);
        assert_eq!(sources.armed_over(20), None);
        assert!(sources.marks(10) && sources.marks(20), "started still: armed again at the next step");
        sources.rekey(10, k);
        assert_eq!(sources.armed(10), None);
    }

    #[test]
    fn a_source_that_trips_is_not_played_until_it_is_armed_again() {
        let k = marker(1.0);
        let mut sources = sources(&[wanted(10, 1.5), wanted(20, 1.5)], &[]);
        arm(&mut sources, 10, k, 1);
        arm(&mut sources, 20, k, 2);
        // The booster had been armed twice when it said so.
        assert!(sources.trip(10, 2));
        assert_eq!(sources.armed(10), None);
        assert_eq!(sources.armed(20), Some(k), "another source");
        assert!(sources.marks(10), "its sessions stay where they are until somebody has looked");
        assert!(!sources.trip(10, 2), "reported twice");
        assert!(!sources.trip(99, 2), "never planned");

        sources.arm(10, k, 3);
        assert_eq!(sources.armed(10), Some(k));
        assert!(sources.trip(10, 3));
    }

    #[test]
    fn what_a_booster_still_had_to_say_about_an_earlier_arming_trips_nothing() {
        let k = marker(1.0);
        let mut sources = sources(&[wanted(10, 1.5)], &[]);
        arm(&mut sources, 10, k, 1);
        // A session of the family was set from outside. The booster trips,
        // and before the engine hears of it, it has stopped the source for
        // the notification of that session and armed it again.
        sources.disarm(10);
        sources.arm(10, k, 2);
        // Said when the booster had been armed once: it is about the first.
        assert!(!sources.trip(10, 1));
        assert_eq!(sources.armed(10), Some(k), "played on");
        // A source that never was armed has nothing to trip either.
        let mut sources = self::sources(&[wanted(10, 1.5)], &[]);
        play(&mut sources, 10);
        assert!(!sources.trip(10, 0));
        assert!(!sources.trip(10, 5));
    }

    #[test]
    fn a_source_whose_sessions_refuse_their_marker_three_times_in_ten_seconds_is_given_up() {
        let mut sources = sources(&[wanted(10, 1.5), wanted(20, 1.5)], &[]);
        play(&mut sources, 10);
        play(&mut sources, 20);
        let start = Instant::now();
        let after = |millis| start + Duration::from_millis(millis);
        assert!(!sources.strike(10, after(0)));
        assert!(!sources.strike(10, after(200)));
        assert!(!sources.strike(20, after(300)), "each source for itself");
        assert!(sources.strike(10, after(400)), "the third within the window");

        // Now and then is no reason: only what is close together counts.
        let mut sources = self::sources(&[wanted(10, 1.5)], &[]);
        play(&mut sources, 10);
        for seconds in [0, 6, 12, 18, 24, 30] {
            assert!(!sources.strike(10, after(seconds * 1000)), "{seconds} s");
        }
        // Ten seconds later one counts no more.
        assert!(!sources.strike(10, after(39_999)), "the second with the one at 30 s");
        assert!(!sources.strike(10, after(40_000)), "the one at 30 s is out");
        assert!(sources.strike(10, after(40_001)));

        // A source that is not there has nothing to give up.
        assert!(!sources.strike(99, after(0)));
        assert!(!sources.strike(99, after(1)));
        assert!(!sources.strike(99, after(2)));
        // And a time that runs backwards does not break anything.
        let mut sources = self::sources(&[wanted(10, 1.5)], &[]);
        play(&mut sources, 10);
        assert!(!sources.strike(10, after(5000)));
        assert!(!sources.strike(10, after(0)));
        assert!(sources.strike(10, after(1)));
    }

    #[test]
    fn a_source_that_trips_over_a_level_from_outside_is_not_given_up_for_it() {
        let mut sources = sources(&[wanted(10, 1.5), wanted(20, 1.5)], &[]);
        play(&mut sources, 10);
        play(&mut sources, 20);
        let now = Instant::now();
        // Somebody keeps setting a session in another mixer. Each time the
        // booster trips, as it should, and is armed again. How often that
        // may go on is for the armings to say.
        for _ in 0..10 {
            assert!(!sources.gives_up_tripped(10, None, true, true, now));
        }
        // Also when the booster had not let the source through yet: what
        // kept it from settling was found, and is put right.
        for _ in 0..10 {
            assert!(!sources.gives_up_tripped(10, None, true, false, now));
        }
        // With every session at its marker, the second time is the last.
        assert!(!sources.gives_up_tripped(20, None, false, true, now));
        assert!(sources.gives_up_tripped(20, None, false, true, now));
        // And what came from outside did not count towards it.
        assert!(!sources.gives_up_tripped(10, None, false, true, now));
    }

    #[test]
    fn a_session_that_was_found_explains_a_trip_if_the_capture_carried_its_process() {
        // 5 started a launcher (10), which started a game (20), which
        // started a helper (30); 40 has nothing to do with them.
        let parents = [(10, 5), (20, 10), (30, 20), (40, 1)];
        let lineage = family(&parents);
        // The source of the launcher was known to carry it and the game.
        let covered = [10, 20];
        assert!(explains(10, &covered, [20], &lineage), "a process it was known to carry");
        assert!(explains(10, &covered, [10], &lineage));
        assert!(explains(10, &covered, [30], &lineage), "new here, and started by one that it carries");
        assert!(!explains(10, &covered, [40], &lineage), "another app");
        assert!(!explains(10, &covered, [5], &lineage), "what started the source is not in its capture");
        assert!(!explains(10, &covered, [], &lineage), "nothing was found");
        assert!(explains(10, &covered, [40, 5, 30], &lineage), "one is enough");
        // A source further down carries what is below it, and nothing above.
        assert!(explains(20, &[20], [30], &lineage));
        assert!(!explains(20, &[20], [10], &lineage));
        // Should the table of processes not be readable, every process
        // stands for itself, and only what was known counts.
        let alone = |pid: u32| vec![pid];
        assert!(explains(10, &covered, [20], alone));
        assert!(!explains(10, &covered, [30], alone));
        assert!(explains(10, &[], [10], alone));
    }

    #[test]
    fn whether_a_trip_is_explained_does_not_depend_on_the_plan_that_follows_it() {
        let parents = [(20, 10), (30, 20)];
        let mut sources = sources(&[wanted(10, 1.5), wanted(20, 1.5)], &parents);
        arm(&mut sources, 10, marker(1.0), 1);
        // The helper (30) plays through a session that nobody here knew of,
        // at 40 %: the source trips, and the session is found.
        assert!(sources.trip(10, 1));
        let covered = sources.started()[0].covers.clone();
        assert!(explains(10, &covered, [30], family(&parents)));

        // Its level is not that of the family, so the plan that takes it in
        // leaves the launcher and the game out, and has nothing to say
        // about the source that tripped. Asked of that plan, the trip would
        // have had no explanation, and the second like it would have given
        // the launcher up.
        let joined = [wanted(10, 1.5), wanted(20, 1.5), bystander(30, 0.4)];
        sources.regroup(&joined, family(&parents));
        assert_eq!(sources.planned(), []);
        assert!(!sources.covers(10) && !sources.covers(30));
        assert_eq!(sources.started(), []);
        // What was found is as it was.
        assert!(explains(10, &covered, [30], family(&parents)));
    }

    #[test]
    fn a_source_that_never_settled_is_given_up_with_the_first_trip_that_nothing_explains() {
        let mut sources = sources(&[wanted(10, 1.5), wanted(20, 1.5), wanted(30, 1.5)], &[]);
        for pid in [10, 20, 30] {
            play(&mut sources, pid);
        }
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        // Every session is at its marker as far as anybody here knows, and
        // for half a second the capture was louder than that allows. Armed
        // again, the app would be silent for another half second and be
        // given up then: so it is given up now.
        assert!(sources.gives_up_tripped(10, None, false, false, after(0)));
        // A source that had settled has one trip free, as before.
        assert!(!sources.gives_up_tripped(20, None, false, true, after(0)));
        // Armed again for it, it does not settle: that is the session
        // nobody knows of, still there and still loud.
        assert!(sources.gives_up_tripped(20, None, false, false, after(1)));

        // It is held against the process like any trip that nothing
        // explains: should the process come back within five minutes and be
        // played, the first such trip is its last.
        assert!(sources.gives_up_tripped(10, None, false, true, after(200)));
        // Later than that it is forgotten.
        assert!(sources.gives_up_tripped(30, None, false, false, after(0)));
        assert!(!sources.gives_up_tripped(30, None, false, true, after(301)));
    }

    #[test]
    fn the_second_trip_that_nothing_explains_within_five_minutes_gives_a_source_up() {
        let mut sources = sources(&[wanted(10, 1.5), wanted(20, 1.5)], &[]);
        play(&mut sources, 10);
        play(&mut sources, 20);
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        // A session that nobody here knows of plays something loud now and
        // then. In between, what it plays is quiet enough to pass, and is
        // played at full scale: this must not go on.
        assert!(!sources.gives_up_tripped(10, None, false, true, after(0)));
        assert!(!sources.gives_up_tripped(20, None, false, true, after(100)), "each process for itself");
        assert!(sources.gives_up_tripped(10, None, false, true, after(299)));

        // Five minutes later one is not held against the process any more,
        // and the next one is the first again.
        assert!(!sources.gives_up_tripped(20, None, false, true, after(400)));
        assert!(!sources.gives_up_tripped(20, None, false, true, after(700)));
        assert!(sources.gives_up_tripped(20, None, false, true, after(999)));
        // A time that runs backwards does not make anything forgotten.
        assert!(!sources.gives_up_tripped(30, None, false, true, after(50)));
        assert!(sources.gives_up_tripped(30, None, false, true, after(0)));
    }

    #[test]
    fn a_trip_that_nothing_explains_is_held_against_the_process_not_the_capture() {
        let mut sources = sources(&[wanted(10, 1.5), wanted(20, 1.5)], &[]);
        play(&mut sources, 10);
        play(&mut sources, 20);
        let now = Instant::now();
        assert!(!sources.gives_up_tripped(10, None, false, true, now));
        assert!(!sources.gives_up_tripped(20, None, false, true, now));
        // The app of 10 leaves the boost and comes back with a new capture.
        sources.regain(&[bystander(10, 0.8), wanted(20, 1.5)]);
        carry_out(&mut sources);
        sources.regain(&[wanted(10, 1.5), wanted(20, 1.5)]);
        play(&mut sources, 10);
        assert!(sources.gives_up_tripped(10, None, false, true, now + Duration::from_secs(60)));
        // The boost of the device ends, and is set again: a new booster.
        sources.clear();
        sources.regroup(&[wanted(20, 1.5)], family(&[]));
        play(&mut sources, 20);
        assert!(sources.gives_up_tripped(20, None, false, true, now + Duration::from_secs(120)));
    }

    /// Arms the source of `pid` at `now` the way the engine does: asks
    /// whether it may be, and says that it is. Returns whether it was.
    fn arm_at(sources: &mut Sources, pid: u32, now: Instant) -> bool {
        let may = sources.may_arm(pid, now);
        if may {
            sources.arm(pid, marker(1.0), 1);
        }
        may
    }

    #[test]
    fn a_source_is_armed_again_six_times_in_half_a_minute_and_no_more() {
        let mut sources = sources(&[wanted(10, 1.5), wanted(20, 1.5), wanted(30, 1.5)], &[]);
        let start = Instant::now();
        let after = |millis| start + Duration::from_millis(millis);
        // Each is heard and taken over by the booster, which is not counted.
        for pid in [10, 20, 30] {
            play(&mut sources, pid);
            assert!(arm_at(&mut sources, pid, after(0)));
        }
        // The device is boosted, and somebody drags the slider of an app in
        // another mixer. Every step is a level from outside: the source is
        // stopped, the session brought back to its marker, the source armed.
        for step in 0..6 {
            assert!(arm_at(&mut sources, 10, after(step * 100)), "{step}");
        }
        assert!(!sources.may_arm(10, after(600)), "the seventh: the other mixer wins");
        assert!(sources.may_arm(20, after(600)), "each process for itself");
        // What was refused is no arming, and nothing is forgotten early.
        assert!(!sources.may_arm(10, after(29_999)));
        assert!(sources.may_arm(10, after(30_000)), "the first is half a minute old");
        assert!(!sources.may_arm(10, after(30_001)));

        // Now and then is what armings are for.
        for seconds in (0..300).step_by(6) {
            assert!(sources.may_arm(30, after(seconds * 1000)), "{seconds} s");
        }
    }

    #[test]
    fn the_first_arming_of_a_source_is_not_counted_whatever_was_armed_before_it() {
        let mut sources = sources(&[wanted(10, 1.5), wanted(20, 1.5)], &[]);
        let now = Instant::now();
        // Another source is played already, and was armed again as often
        // as it may be.
        play(&mut sources, 20);
        assert!(arm_at(&mut sources, 20, now), "the first");
        for _ in 0..6 {
            assert!(arm_at(&mut sources, 20, now));
        }
        assert!(!sources.may_arm(20, now));
        // The capture of 10 is heard. Asked however often before it is
        // armed, its first arming costs it nothing.
        play(&mut sources, 10);
        for _ in 0..20 {
            assert!(sources.may_arm(10, now));
        }
        assert!(arm_at(&mut sources, 10, now), "the first");
        // It has all six that follow a first one.
        for again in 0..6 {
            assert!(arm_at(&mut sources, 10, now), "armed again: {again}");
        }
        assert!(!sources.may_arm(10, now));
    }

    #[test]
    fn armings_after_the_first_are_counted_for_the_process_whatever_becomes_of_its_source() {
        let mut sources = sources(&[wanted(10, 1.5)], &[]);
        let now = Instant::now();
        // An app whose sessions come and go, and its source with them. Each
        // capture is armed for the first time, which is not counted, and
        // then once more for a session that came, which is.
        for _ in 0..3 {
            play(&mut sources, 10);
            assert!(arm_at(&mut sources, 10, now));
            assert!(arm_at(&mut sources, 10, now));
            sources.regain(&[]);
            assert_eq!(carry_out(&mut sources), [10]);
            sources.regain(&[wanted(10, 1.5)]);
        }
        // Or the whole boost of the device.
        for _ in 0..3 {
            play(&mut sources, 10);
            assert!(arm_at(&mut sources, 10, now));
            assert!(arm_at(&mut sources, 10, now));
            sources.clear();
            sources.regroup(&[wanted(10, 1.5)], family(&[]));
        }
        // Six were counted, in six captures. The seventh capture is taken
        // over like every one, and that is all it gets.
        play(&mut sources, 10);
        assert!(arm_at(&mut sources, 10, now), "the first of a capture");
        assert!(!sources.may_arm(10, now));
    }

    #[test]
    fn taking_an_app_over_is_not_counted_however_often_but_a_loop_of_armings_is() {
        let mut sources = sources(&[wanted(10, 1.5)], &[]);
        let now = Instant::now();
        // Somebody tries the boost out: the slider of the app goes above
        // 100 % and back below it, twenty times within the half minute. Each
        // time above, a capture is opened, heard and armed for the first
        // time; each time below, it is stopped and closed.
        for crossing in 0..20 {
            play(&mut sources, 10);
            assert!(arm_at(&mut sources, 10, now), "crossing {crossing}");
            sources.regain(&[bystander(10, 0.9)]);
            assert_eq!(carry_out(&mut sources), [10]);
            sources.regain(&[wanted(10, 1.5)]);
        }
        // Nothing of that is held against the app. Above 100 % once more, it
        // has all the armings that an app has which nobody ever touched: a
        // session that somebody else keeps setting trips it, and it is
        // armed again six times.
        play(&mut sources, 10);
        assert!(arm_at(&mut sources, 10, now));
        for again in 0..6 {
            assert!(sources.trip(10, 1));
            assert!(arm_at(&mut sources, 10, now), "armed again: {again}");
        }
        // The loop is what the limit is for, and it ends here.
        assert!(sources.trip(10, 1));
        assert!(!sources.may_arm(10, now), "the seventh in half a minute");

        // An arming that was asked for and did not come about, because a
        // session refused its marker, was none: the next is the first
        // still. How often that may go on is for the refusals to say, see
        // `strike`.
        let mut sources = self::sources(&[wanted(10, 1.5)], &[]);
        play(&mut sources, 10);
        for _ in 0..20 {
            assert!(sources.may_arm(10, now));
        }
        assert!(arm_at(&mut sources, 10, now));
        for _ in 0..6 {
            assert!(arm_at(&mut sources, 10, now));
        }
        assert!(!sources.may_arm(10, now));
        // And a source that has not started has no arming to count.
        assert!(sources.may_arm(99, now));
    }

    #[test]
    fn the_markers_that_were_refused_are_forgotten_when_a_source_starts_again() {
        let mut sources = sources(&[wanted(10, 1.5)], &[]);
        play(&mut sources, 10);
        let now = Instant::now();
        assert!(!sources.strike(10, now));
        assert!(!sources.strike(10, now));
        // Its app leaves the boost and comes back with a new capture.
        sources.regain(&[bystander(10, 0.8)]);
        carry_out(&mut sources);
        sources.regain(&[wanted(10, 1.5)]);
        play(&mut sources, 10);
        assert!(!sources.strike(10, now), "the first of the new one");
    }

    #[test]
    fn a_source_that_the_plan_drops_while_it_plays_has_to_be_stopped() {
        let k = marker(1.0);
        let mut sources = sources(&[wanted(10, 1.5), wanted(20, 1.5)], &[]);
        arm(&mut sources, 10, k, 1);
        play(&mut sources, 20);
        assert_eq!(sources.take_retired(), [], "nothing has changed");

        // The app of 10 is set to 80 %, the one of 20 as well.
        sources.regain(&[bystander(10, 0.8), bystander(20, 0.8)]);
        // 10 is played by a booster that knows nothing of it yet, and its
        // sessions are about to get their level back. 20 never was played.
        assert_eq!(sources.take_retired(), [10]);
        assert_eq!(sources.take_retired(), [], "handed out once");
        assert!(!sources.marks(10) && !sources.marks(20));
        assert_eq!(sources.armed(10), None);
    }

    #[test]
    fn a_source_that_carries_less_than_it_did_has_to_be_stopped() {
        let k = marker(1.0);
        let parents = [(20, 10), (30, 10)];
        let family = [wanted(10, 1.5), wanted(20, 1.5), wanted(30, 1.5)];
        let mut sources = sources(&family, &parents);
        arm(&mut sources, 10, k, 1);

        // 30 has no session left on the device. What it had is given its
        // level back, and the capture of 10 still carries the process.
        sources.regroup(&[wanted(10, 1.5), wanted(20, 1.5)], self::family(&parents));
        assert_eq!(sources.planned(), [source(10, 1.5, &[10, 20])]);
        assert_eq!(sources.take_retired(), [10]);
        // Planned and heard still: it is armed again at the next step.
        assert_eq!(sources.started(), [live(10, &[10, 20], None)]);
        assert!(sources.marks(10) && sources.marks(20));
    }

    #[test]
    fn a_source_that_carries_more_than_it_did_plays_on() {
        let k = marker(1.0);
        let parents = [(20, 10)];
        let mut sources = sources(&[wanted(10, 1.5)], &parents);
        arm(&mut sources, 10, k, 1);
        // A process of the family opens a session. No session loses its
        // marker by that; the new one is found by the step that follows,
        // which stops the booster before it writes.
        sources.regroup(&[wanted(10, 1.5), wanted(20, 1.5)], self::family(&parents));
        assert_eq!(sources.take_retired(), []);
        assert_eq!(sources.started(), [live(10, &[10, 20], Some(k))]);
        // Nor by a gain that changes.
        sources.regain(&[wanted(10, 2.0), wanted(20, 2.0)]);
        assert_eq!(sources.take_retired(), []);
        assert_eq!(sources.armed(10), Some(k));
    }

    #[test]
    fn a_source_that_grew_and_shrinks_back_has_to_be_stopped() {
        let k = marker(1.0);
        let parents = [(20, 10)];
        let mut sources = sources(&[wanted(10, 1.5)], &parents);
        arm(&mut sources, 10, k, 1);
        // A process of the family opens a session, and the plan is carried
        // out: the source plays on, and the sessions of 20 are brought to
        // its marker. From here on the booster plays them.
        sources.regroup(&[wanted(10, 1.5), wanted(20, 1.5)], family(&parents));
        assert_eq!(carry_out(&mut sources), []);
        assert_eq!(sources.started(), [live(10, &[10, 20], Some(k))]);
        // 20 leaves the plan again. Its sessions are about to get their
        // level back, and the capture of 10 carries the process still: the
        // booster has to stop first. Measured by what the source carried
        // when it started, nothing would have left it.
        sources.regroup(&[wanted(10, 1.5)], family(&parents));
        assert_eq!(sources.planned(), [source(10, 1.5, &[10])]);
        assert_eq!(sources.take_retired(), [10]);
        assert_eq!(sources.started(), [live(10, &[10], None)]);
    }

    #[test]
    fn a_source_that_was_stopped_already_is_not_stopped_again() {
        let k = marker(1.0);
        let mut sources = sources(&[wanted(10, 1.5), wanted(20, 1.5)], &[]);
        arm(&mut sources, 10, k, 1);
        arm(&mut sources, 20, k, 2);
        // The booster was made to stop 10 for a session that ended, and
        // then the plan drops both.
        sources.disarm(10);
        sources.regain(&[bystander(10, 0.8), bystander(20, 0.8)]);
        assert_eq!(sources.take_retired(), [20]);

        // One that is stopped after the plan dropped it needs no second time.
        let mut sources = self::sources(&[wanted(10, 1.5)], &[]);
        arm(&mut sources, 10, k, 1);
        sources.regain(&[bystander(10, 0.8)]);
        sources.disarm(10);
        assert_eq!(sources.take_retired(), []);
    }

    #[test]
    fn a_source_that_is_given_up_while_it_plays_has_to_be_stopped() {
        let k = marker(1.0);
        let mut sources = sources(&[wanted(10, 1.5), wanted(20, 1.5)], &[]);
        arm(&mut sources, 10, k, 1);
        play(&mut sources, 20);
        assert!(sources.fail(10));
        assert!(sources.fail(20));
        assert_eq!(sources.take_retired(), [10], "20 was not played");
        assert_eq!(sources.started(), []);

        // One that tripped is silent in the booster already.
        let mut sources = self::sources(&[wanted(10, 1.5)], &[]);
        arm(&mut sources, 10, k, 1);
        assert!(sources.trip(10, 1));
        assert!(sources.fail(10));
        assert_eq!(sources.take_retired(), []);
    }

    #[test]
    fn a_booster_that_is_gone_leaves_nothing_to_stop() {
        let k = marker(1.0);
        let mut sources = sources(&[wanted(10, 1.5), wanted(20, 1.5)], &[]);
        arm(&mut sources, 10, k, 1);
        arm(&mut sources, 20, k, 2);
        sources.regain(&[bystander(10, 0.8), wanted(20, 1.5)]);
        sources.clear();
        assert_eq!(sources.take_retired(), []);
        assert_eq!(sources.started(), []);
        assert_eq!(sources.armed(20), None);
        assert!(!sources.marks(20) && !sources.covers(20));
    }

    /// The candidates as the engine makes them of processes that all ask
    /// for 150 %: wanted unless refused.
    fn asking(sources: &Sources, pids: &[u32]) -> Vec<Candidate> {
        let capturable = |pid: u32| can_capture(pid, false, &sources.refused());
        pids.iter().map(|&pid| Candidate::new(pid, 1.5, 1.0, true, capturable(pid), false)).collect()
    }

    #[test]
    fn a_process_that_was_refused_stays_refused_while_it_runs() {
        let now = Instant::now();
        let after = |seconds: u64| now + Duration::from_secs(seconds);
        // When the two processes were started, as Windows says for as long
        // as they run.
        let born = |pid: u32| Some(u64::from(pid) * 1000);
        let mut sources = sources(&[wanted(10, 1.5), wanted(20, 1.5)], &[]);
        assert_eq!(sources.refused(), []);
        sources.refuse(10, born(10), true);
        sources.refuse(10, born(10), true);
        sources.refuse(20, born(20), true);
        assert_eq!(sources.refused(), [10, 20], "each once");
        assert!(!can_capture(10, false, &sources.refused()));
        // Whatever becomes of the plan, or of the booster.
        sources.regain(&[bystander(10, 0.8), bystander(20, 0.8)]);
        sources.clear();
        assert_eq!(sources.refused(), [10, 20]);

        // 10 plays one track after the other, with a session for each: its
        // last session goes and a new one comes, every three seconds for
        // hours. 20 keeps its session. Neither is named to a booster again,
        // so nothing of them is captured, started or armed.
        for track in 0..5000 {
            sources.keep_refused(after(track * 3), |pid| pid == 20, born);
            assert_eq!(sources.refused(), [10, 20], "track {track}: its session ended");
            sources.keep_refused(after(track * 3 + 1), |_| true, born);
            assert_eq!(sources.refused(), [10, 20], "track {track}: the next one came");
            sources.regroup(&asking(&sources, &[10, 20]), family(&[]));
            assert_eq!(sources.planned(), [], "track {track}");
            assert!(!sources.start(10) && !sources.covers(10), "track {track}");
        }
        // Not after a long time without a session either: the process runs.
        sources.keep_refused(after(20_000), |_| false, born);
        sources.keep_refused(after(200_000), |_| false, born);
        sources.keep_refused(after(200_001), |_| true, born);
        assert_eq!(sources.refused(), [10, 20]);
        // A process that is not refused is planned next to them.
        sources.regroup(&asking(&sources, &[10, 20, 30]), family(&[]));
        assert_eq!(sources.planned(), [source(30, 1.5, &[30])]);
    }

    #[test]
    fn a_refusal_ends_with_its_process() {
        let now = Instant::now();
        let refused = || {
            let mut sources = Sources::default();
            sources.refuse(10, Some(1000), true);
            sources.refuse(20, Some(2000), true);
            sources
        };
        // 10 ends, and its sessions with it: nothing has its id any more.
        let mut sources = refused();
        sources.keep_refused(now, |pid| pid == 20, |pid| (pid == 20).then_some(2000));
        assert_eq!(sources.refused(), [20]);
        assert!(can_capture(10, false, &sources.refused()));

        // Windows still knows 10 when its last session goes, and the note
        // stays. The id is given to another process, which opens a session:
        // that one is not the process that was refused, and is planned.
        let mut sources = refused();
        sources.keep_refused(now, |pid| pid == 20, |pid| Some(u64::from(pid) * 100));
        assert_eq!(sources.refused(), [10, 20]);
        let later = |pid: u32| Some(if pid == 10 { 7777 } else { u64::from(pid) * 100 });
        sources.keep_refused(now, |_| true, later);
        assert_eq!(sources.refused(), [20]);
        sources.regroup(&asking(&sources, &[10, 20]), family(&[]));
        assert_eq!(sources.planned(), [source(10, 1.5, &[10])]);

        // Refused anew, the new process is the one that is noted.
        sources.refuse(10, Some(7777), true);
        sources.keep_refused(now, |_| true, later);
        assert_eq!(sources.refused(), [20, 10]);
        // And a note that is older than the process it would be taken for
        // is replaced by a refusal, not kept in its place.
        let mut sources = refused();
        sources.refuse(10, Some(7777), true);
        sources.keep_refused(now, |_| true, later);
        assert_eq!(sources.refused(), [20, 10]);
    }

    #[test]
    fn a_process_that_windows_tells_nothing_about_is_tried_again_after_a_long_rest() {
        let now = Instant::now();
        let after = |seconds: u64| now + Duration::from_secs(seconds);
        // Nothing is asked about a process that was noted without it: the
        // answer would have nothing to be compared with.
        let unasked = |pid: u32| -> Option<u64> { panic!("asked about {pid}") };
        let rest = REFUSAL_REST.as_secs();
        assert_eq!(rest, 300);
        assert!(REFUSAL_REST >= UNEXPLAINED_WINDOW);

        let mut sources = Sources::default();
        sources.refuse(10, None, true);
        // With a session it stays refused, however long.
        sources.keep_refused(after(100_000), |_| true, unasked);
        assert_eq!(sources.refused(), [10]);
        // Its sessions come and go: no time without one is long enough.
        let mut at = 100_000;
        for track in 0..50 {
            sources.keep_refused(after(at), |_| false, unasked);
            at += rest - 1;
            sources.keep_refused(after(at), |_| false, unasked);
            sources.keep_refused(after(at), |_| true, unasked);
            assert_eq!(sources.refused(), [10], "track {track}");
            at += 10;
        }
        // Five minutes without any, and it may be another process by now:
        // the next session is tried. Not a moment earlier.
        sources.keep_refused(after(at), |_| false, unasked);
        sources.keep_refused(after(at + rest) - Duration::from_millis(1), |_| false, unasked);
        assert_eq!(sources.refused(), [10]);
        sources.keep_refused(after(at + rest), |_| true, unasked);
        assert_eq!(sources.refused(), []);

        // Refused when it had no session any more: 30 has most likely
        // ended, and nothing would tell it from the next process with its
        // id, so it is not noted at all. 10 is known by when it was
        // started.
        let mut sources = Sources::default();
        sources.refuse(10, Some(1000), false);
        sources.refuse(20, None, true);
        sources.refuse(30, None, false);
        assert_eq!(sources.refused(), [10, 20]);
        // The rest counts from where the process was seen without a
        // session.
        let mut sources = Sources::default();
        sources.refuse(10, None, true);
        sources.keep_refused(after(1), |_| false, unasked);
        sources.keep_refused(after(rest), |_| false, unasked);
        assert_eq!(sources.refused(), [10], "a second short");
        sources.keep_refused(after(rest + 1), |_| false, unasked);
        assert_eq!(sources.refused(), []);
    }

    #[test]
    fn a_trip_is_not_held_against_a_later_process_with_the_same_id() {
        let now = Instant::now();
        let mut sources = Sources::default();
        // A process trips once, with nothing to explain it, and ends. The
        // next one that gets its id trips for the first time.
        assert!(!sources.gives_up_tripped(10, Some(1000), false, true, now));
        assert!(!sources.gives_up_tripped(10, Some(7777), false, true, now));
        // That one's second trip counts.
        assert!(sources.gives_up_tripped(10, Some(7777), false, true, now));
        // Where Windows does not say when one of the two was started, they
        // are taken for the same process.
        for (first, second) in [(None, Some(7777)), (Some(1000), None), (None, None)] {
            let mut sources = Sources::default();
            assert!(!sources.gives_up_tripped(10, first, false, true, now));
            assert!(sources.gives_up_tripped(10, second, false, true, now), "{first:?}, {second:?}");
        }
        assert!(may_be_same(Some(1), Some(1)) && !may_be_same(Some(1), Some(2)));
    }

    /// A source of `pid` that is given up for all three reasons there are:
    /// refused, with a trip that nothing explained and with all the armings
    /// that half a minute allows.
    fn given_up(pid: u32, now: Instant) -> Sources {
        let mut sources = sources(&[wanted(pid, 1.5)], &[]);
        play(&mut sources, pid);
        assert!(arm_at(&mut sources, pid, now), "the first");
        for _ in 0..6 {
            assert!(arm_at(&mut sources, pid, now));
        }
        assert!(!sources.may_arm(pid, now));
        assert!(!sources.gives_up_tripped(pid, None, false, true, now));
        assert!(sources.fail(pid));
        sources.refuse(pid, Some(BORN), true);
        sources
    }

    /// When the process of [`given_up`] was started.
    const BORN: u64 = 1000;

    #[test]
    fn what_is_held_against_a_process_outlives_its_booster() {
        let now = Instant::now();
        let mut sources = given_up(10, now);
        // The booster goes: its plan is empty, it failed, or it did not
        // answer. With a device above 100 % the next sync plans anew.
        sources.clear();
        assert_eq!(sources.refused(), [10], "or it would be captured again at once");
        // Nor is it named again because it closed its sessions and opened
        // new ones. And were it named, it has nothing left to spend.
        sources.keep_refused(now, |_| false, |_| Some(BORN));
        sources.keep_refused(now, |_| true, |_| Some(BORN));
        assert_eq!(sources.refused(), [10]);
        sources.regroup(&[wanted(10, 1.5)], family(&[]));
        play(&mut sources, 10);
        assert!(arm_at(&mut sources, 10, now), "the first of a capture");
        assert!(!sources.may_arm(10, now), "its armings are counted still");
        assert!(sources.gives_up_tripped(10, None, false, true, now), "and so is its trip");
    }

    #[test]
    fn turning_the_boost_off_forgets_what_is_held_against_a_process() {
        let now = Instant::now();
        let mut sources = given_up(10, now);
        // The user turns the boost off, which ends the booster, and on.
        sources.clear();
        sources.forgive();
        assert_eq!(sources.refused(), []);
        assert!(can_capture(10, false, &sources.refused()));
        sources.regroup(&[wanted(10, 1.5)], family(&[]));
        play(&mut sources, 10);
        // It is an app that nothing ever happened to: armed again six
        // times in half a minute, and forgiven one trip.
        assert!(arm_at(&mut sources, 10, now), "the first");
        for again in 0..6 {
            assert!(arm_at(&mut sources, 10, now), "armed again: {again}");
        }
        assert!(!sources.may_arm(10, now));
        assert!(!sources.gives_up_tripped(10, None, false, true, now));
        assert!(sources.gives_up_tripped(10, None, false, true, now));

        // Every process alike, and nothing but what was held against them:
        // what is planned and has started is for `clear` to end.
        let mut sources = self::sources(&[wanted(10, 1.5), wanted(20, 1.5)], &[]);
        arm(&mut sources, 10, marker(1.0), 1);
        sources.refuse(20, Some(BORN), true);
        sources.refuse(30, None, true);
        sources.forgive();
        assert_eq!(sources.refused(), []);
        assert_eq!(sources.started(), [live(10, &[10], Some(marker(1.0)))]);
        assert_eq!(sources.planned().len(), 2);
    }

    #[test]
    fn a_source_that_fails_marks_nothing() {
        let mut sources = sources(&[wanted(10, 1.5)], &[]);
        assert!(sources.fail(10), "before it started");
        assert!(!sources.marks(10));

        play(&mut sources, 10);
        assert!(sources.fail(10), "while it played");
        assert!(!sources.marks(10));
        assert!(!sources.fail(99), "never planned");
    }

    #[test]
    fn a_whole_family_is_marked_with_its_source() {
        let mut sources = sources(&[wanted(10, 1.5), wanted(20, 1.5), wanted(30, 1.5)], &[(20, 10)]);
        play(&mut sources, 10);
        assert!(sources.marks(10) && sources.marks(20));
        assert!(!sources.marks(30));
        // Never one for itself: it is not named to the booster.
        assert!(!sources.start(20));
    }

    #[test]
    fn events_for_sources_that_are_not_planned_are_ignored() {
        let mut sources = sources(&[wanted(10, 1.5)], &[]);
        assert!(!sources.start(99));
        assert!(sources.start(10));
        assert!(!sources.start(10), "reported twice");
        // Nor is a process armed that the booster was not asked for.
        sources.arm(99, marker(1.0), 1);
        assert_eq!(sources.armed(99), None);
        assert!(!sources.trip(99, 1));
        assert_eq!(sources.started(), [live(10, &[10], None)]);
    }

    #[test]
    fn a_source_that_is_dropped_and_named_again_starts_again() {
        let k = marker(1.0);
        let mut sources = sources(&[wanted(10, 1.5), wanted(20, 1.5)], &[]);
        arm(&mut sources, 10, k, 1);
        arm(&mut sources, 20, k, 2);

        // The app of 10 leaves the boost, which the booster hears of, and
        // comes back.
        sources.regroup(&[bystander(10, 0.8), wanted(20, 1.5)], family(&[]));
        assert!(!sources.marks(10));
        assert_eq!(carry_out(&mut sources), [10]);
        sources.regroup(&[wanted(10, 1.5), wanted(20, 1.5)], family(&[]));
        assert_eq!(carry_out(&mut sources), []);
        assert!(sources.marks(20), "20 played on all the time");
        assert_eq!(sources.armed(20), Some(k));

        // The booster opens a new capture for it. That the old one was
        // heard, and armed, says nothing about the new one: the app must
        // not be turned down before the new capture hears it.
        assert!(!sources.marks(10));
        assert_eq!(sources.armed(10), None);
        // A trip that the booster still had to report about the old one
        // counts for nothing: the new one is not armed. That the old one
        // was heard or has failed may still be on its way too, and is told
        // from news of the new one by the number of its list, see below.
        assert!(!sources.trip(10, 2));
        play(&mut sources, 10);
        assert!(sources.marks(10));
        assert_eq!(sources.armed(10), None, "heard, not played yet");
    }

    #[test]
    fn a_source_that_one_sync_leaves_out_and_names_again_keeps_its_capture_and_plays_on() {
        let k = marker(1.0);
        let parents = [(20, 10)];
        // A launcher (10) and its game (20), both at 100 % on a device at
        // 150 %: one source that carries both, heard and played.
        let both = [wanted(10, 1.5), wanted(20, 1.5)];
        let mut sources = sources(&both, &parents);
        assert_eq!(carry_out(&mut sources), []);
        arm(&mut sources, 10, k, 1);

        // The launcher is set to 200 %. A family is played at one gain, so
        // the first plan of the sync leaves the launcher out. Its level
        // comes down to 100 % for that, and the second plan is the one that
        // the booster has.
        sources.regain(&[wanted(10, 3.0), wanted(20, 1.5)]);
        assert_eq!(sources.planned(), [source(20, 1.5, &[20])]);
        sources.regain(&both);
        assert_eq!(sources.planned(), [source(10, 1.5, &[10, 20])]);

        // That one is carried out, which tells the booster nothing: it has
        // this very list. Its capture of 10 reported long ago and will not
        // report again, so the source must have started still. And nothing
        // is stopped, because no session lost its marker in between.
        assert_eq!(carry_out(&mut sources), []);
        assert_eq!(sources.started(), [live(10, &[10, 20], Some(k))]);
        assert!(sources.marks(10) && sources.marks(20));
        assert_eq!(sources.armed_over(20), Some(10));
        assert!(!sources.start(10), "it has started, and that is no news");
        // It is the capture it was: a trip is about it, and arming it again
        // is not the first arming of anything.
        let now = Instant::now();
        assert!(sources.trip(10, 1));
        for _ in 0..6 {
            assert!(arm_at(&mut sources, 10, now));
        }
        assert!(!sources.may_arm(10, now));
    }

    #[test]
    fn a_source_that_was_left_out_of_a_plan_which_is_not_carried_out_loses_nothing() {
        let k = marker(1.0);
        let parents = [(20, 10), (30, 10)];
        let all = [wanted(10, 1.5), wanted(20, 1.5), wanted(30, 1.5)];
        let mut sources = sources(&all, &parents);
        assert_eq!(carry_out(&mut sources), []);
        arm(&mut sources, 10, k, 1);
        // Whatever is planned on the way: without the source, with less
        // than it carried, with another one in its place.
        sources.regain(&[]);
        sources.regain(&[wanted(10, 1.5), wanted(20, 1.5), wanted(30, 0.4)]);
        sources.regain(&[bystander(10, 0.8), wanted(20, 1.5), wanted(30, 1.5)]);
        sources.regain(&all);
        assert_eq!(carry_out(&mut sources), []);
        assert_eq!(sources.started(), [live(10, &[10, 20, 30], Some(k))]);

        // What decides is the plan that is carried out. With less than the
        // booster knows the source to carry, the source is stopped before
        // the session that left gets its level back, and armed again.
        sources.regain(&[]);
        sources.regroup(&[wanted(10, 1.5), wanted(20, 1.5)], family(&parents));
        assert_eq!(carry_out(&mut sources), [10]);
        assert_eq!(sources.started(), [live(10, &[10, 20], None)]);
        sources.arm(10, k, 2);
        // And from there on that is what it carries: with 30 back it
        // carries more, which stops nothing.
        sources.regroup(&all, family(&parents));
        assert_eq!(carry_out(&mut sources), []);
        assert_eq!(sources.started(), [live(10, &[10, 20, 30], Some(k))]);
    }

    #[test]
    fn a_source_that_the_booster_was_told_to_drop_starts_again_when_it_is_named_again() {
        let k = marker(1.0);
        let parents = [(20, 10)];
        let both = [wanted(10, 1.5), wanted(20, 1.5)];
        let mut sources = sources(&both, &parents);
        assert_eq!(carry_out(&mut sources), []);
        arm(&mut sources, 10, k, 1);

        // The launcher stays at 200 % this time, as if it could: the plan
        // without it is the one that is carried out.
        sources.regain(&[wanted(10, 3.0), wanted(20, 1.5)]);
        assert_eq!(sources.take_retired(), [10], "stopped before a session gets its level back");
        assert_eq!(sources.armed(10), None);
        sources.told();
        assert_eq!(sources.started(), []);
        assert!(!sources.marks(10) && !sources.marks(20));

        // The booster closed the capture of 10 for that list. Named again
        // by a later sync, 10 gets a new one, which has heard nothing yet:
        // nothing is marked for it and nothing armed.
        sources.regain(&both);
        assert_eq!(carry_out(&mut sources), []);
        assert_eq!(sources.started(), []);
        assert!(!sources.marks(10) && !sources.marks(20));
        assert!(!sources.trip(10, 1), "what the old capture still had to say");
        sources.arm(10, k, 2);
        assert_eq!(sources.armed(10), None, "not before the new capture is heard");
        assert!(sources.start(10));
        assert_eq!(sources.started(), [live(10, &[10, 20], None)]);
        // And its first arming is a first one again.
        let now = Instant::now();
        assert!(arm_at(&mut sources, 10, now));
        for _ in 0..6 {
            assert!(arm_at(&mut sources, 10, now));
        }
        assert!(!sources.may_arm(10, now));

        // A booster that goes because nothing is planned takes every start
        // with it.
        sources.regain(&[]);
        assert_eq!(sources.take_retired(), [10]);
        sources.told();
        sources.regain(&both);
        assert_eq!(sources.started(), []);
        assert!(sources.start(10));
    }

    #[test]
    fn what_a_booster_still_had_to_say_about_an_earlier_capture_is_not_about_the_new_one() {
        let mut named = Namings::default();
        assert!(!named.is_about(10, 0), "nothing was named");
        // The first list names 10 and 20.
        named.sent(&[10, 20], 1);
        assert!(!named.is_about(10, 0), "the booster had not taken the list in");
        assert!(named.is_about(10, 1) && named.is_about(20, 1));
        // The app of 10 leaves the boost and comes back: two more lists.
        named.sent(&[20], 2);
        assert!(!named.is_about(10, 1) && !named.is_about(10, 2), "not named");
        named.sent(&[10, 20], 3);
        // "I hear 10" and "10 failed", said while the booster had only the
        // first two lists, are about the capture that the second one closed.
        assert!(!named.is_about(10, 1) && !named.is_about(10, 2));
        assert!(named.is_about(10, 3) && named.is_about(10, 7));
        // 20 was named all the time, so it is the capture it always was.
        assert!(named.is_about(20, 1) && named.is_about(20, 3));
        assert!(!named.is_about(99, 9), "no source");
    }

    #[test]
    fn a_new_top_takes_the_family_over_from_the_source_below_it() {
        let parents = [(20, 10)];
        let mut sources = sources(&[wanted(20, 1.5)], &parents);
        play(&mut sources, 20);
        assert!(sources.marks(20));

        // The launcher opens a session of its own: now it is the one named.
        sources.regroup(&[wanted(20, 1.5), wanted(10, 1.5)], family(&parents));
        assert_eq!(sources.planned(), [source(10, 1.5, &[20, 10])]);
        assert!(!sources.marks(20), "audible by itself until the new capture hears it");
        play(&mut sources, 10);
        assert!(sources.marks(20) && sources.marks(10));
    }

    #[test]
    fn a_process_that_joins_a_playing_family_is_marked_at_once() {
        let parents = [(20, 10)];
        let mut sources = sources(&[wanted(10, 1.5)], &parents);
        play(&mut sources, 10);
        assert!(!sources.marks(20));
        sources.regroup(&[wanted(10, 1.5), wanted(20, 1.5)], family(&parents));
        assert!(sources.marks(20), "the capture of 10 carries it already");
    }

    #[test]
    fn a_process_that_joins_with_another_gain_ends_the_boost_of_its_family() {
        let parents = [(20, 10)];
        let mut sources = sources(&[wanted(10, 1.5), wanted(30, 1.5)], &parents);
        play(&mut sources, 10);
        play(&mut sources, 30);
        // The game opens a session, and it was turned down.
        sources.regroup(&[wanted(10, 1.5), bystander(20, 0.4), wanted(30, 1.5)], family(&parents));
        assert_eq!(sources.planned(), [source(30, 1.5, &[30])]);
        assert!(!sources.marks(10) && !sources.marks(20), "both play by themselves");
        assert!(!sources.covers(10) && !sources.covers(20));
        assert!(sources.marks(30), "another family");
        assert_eq!(carry_out(&mut sources), [], "nothing was played yet");
        // It goes again.
        sources.regroup(&[wanted(10, 1.5), wanted(30, 1.5)], family(&parents));
        assert!(sources.covers(10));
        assert!(!sources.marks(10), "until the new capture hears it");
        play(&mut sources, 10);
        assert!(sources.marks(10));
    }

    #[test]
    fn only_other_processes_or_the_first_wish_need_the_families_again() {
        let mut sources = Sources::default();
        assert!(!sources.needs_lineage(&[]));
        let candidates = [wanted(10, 1.5), bystander(20, 0.5)];
        assert!(sources.needs_lineage(&candidates));
        sources.regroup(&candidates, family(&[(20, 10)]));
        assert!(!sources.needs_lineage(&candidates));
        assert!(!sources.needs_lineage(&[bystander(20, 0.1), wanted(10, 2.0)]), "gains and order do not count");
        assert!(sources.needs_lineage(&[wanted(10, 1.5)]));
        assert!(sources.needs_lineage(&[wanted(10, 1.5), bystander(20, 0.5), bystander(30, 0.5)]));
        // Who started whom is the same whatever is wanted of them, and
        // wherever they play.
        assert!(!sources.needs_lineage(&[wanted(10, 1.5), wanted(20, 1.5)]));
        assert!(!sources.needs_lineage(&[bystander(10, 0.5), wanted(20, 1.5)]));
        assert!(!sources.needs_lineage(&[wanted(10, 1.5), blocked(20)]));
        sources.regain(&[wanted(10, 1.5), wanted(20, 1.5)]);
        assert_eq!(sources.planned(), [source(10, 1.5, &[10, 20])], "from what was looked up before");
    }

    #[test]
    fn the_families_are_looked_up_when_the_first_process_is_wanted() {
        // While nothing is wanted nobody looks, and every process is taken to
        // stand for itself.
        let nobody = [bystander(10, 0.5), bystander(20, 0.5)];
        let mut sources = Sources::default();
        sources.regroup(&nobody, |pid| vec![pid]);
        assert!(!sources.needs_lineage(&nobody));
        let somebody = [wanted(10, 1.5), wanted(20, 1.5)];
        assert!(sources.needs_lineage(&somebody));
        sources.regroup(&somebody, family(&[(20, 10)]));
        assert_eq!(sources.planned(), [source(10, 1.5, &[10, 20])]);
        assert!(!sources.needs_lineage(&nobody) && !sources.needs_lineage(&somebody), "it is known now");
    }

    #[test]
    fn a_source_covers_its_family_as_soon_as_it_is_planned() {
        let mut sources = sources(&[wanted(10, 1.5), wanted(20, 1.5), bystander(30, 0.6)], &[(20, 10)]);
        assert!(sources.covers(10) && sources.covers(20), "before anything has started");
        assert!(!sources.covers(30) && !sources.covers(99));
        // A process that is left out is covered by nobody.
        sources.regain(&[wanted(10, 1.5), wanted(20, 1.2), bystander(30, 0.6)]);
        assert!(!sources.covers(10) && sources.covers(20));
        sources.regain(&[wanted(10, 1.5), bystander(20, 0.9), bystander(30, 0.6)]);
        assert!(!sources.covers(10) && !sources.covers(20));
    }

    fn at<'a>(pid: u32, device: &'a str, active: bool) -> Presence<'a> {
        Presence { pid, device, active }
    }

    #[test]
    fn a_process_on_one_device_can_be_captured_there() {
        let mut whereabouts = Whereabouts::default();
        let presence = [at(10, "speakers", false), at(20, "speakers", true), at(30, "headphones", true)];
        whereabouts.observe(&presence);
        assert_eq!(whereabouts.elsewhere(&presence, "speakers"), [30]);
        assert_eq!(whereabouts.elsewhere(&presence, "headphones"), [10, 20]);
        assert_eq!(whereabouts.elsewhere(&[], "speakers"), []);
    }

    #[test]
    fn a_process_that_plays_on_another_device_is_not_captured() {
        let mut whereabouts = Whereabouts::default();
        // Moved to the headphones; the session on the speakers stayed behind.
        let presence = [at(10, "speakers", false), at(10, "headphones", true)];
        whereabouts.observe(&presence);
        assert_eq!(whereabouts.elsewhere(&presence, "speakers"), [10]);
        assert_eq!(whereabouts.elsewhere(&presence, "headphones"), []);

        // It pauses. Captured on the speakers now, its next sound would come
        // from them before anybody could know better.
        let paused = [at(10, "speakers", false), at(10, "headphones", false)];
        whereabouts.observe(&paused);
        assert_eq!(whereabouts.elsewhere(&paused, "speakers"), [10]);
        assert_eq!(whereabouts.elsewhere(&paused, "headphones"), []);
    }

    #[test]
    fn a_process_on_two_devices_is_captured_on_neither_while_both_play() {
        let mut whereabouts = Whereabouts::default();
        let both = [at(10, "speakers", true), at(10, "headphones", true), at(10, "headphones", false)];
        whereabouts.observe(&both);
        assert_eq!(whereabouts.elsewhere(&both, "speakers"), [10]);
        assert_eq!(whereabouts.elsewhere(&both, "headphones"), [10]);

        // Nobody knows where it belongs before it plays on one of them alone.
        let neither = [at(10, "speakers", false), at(10, "headphones", false)];
        whereabouts.observe(&neither);
        assert_eq!(whereabouts.elsewhere(&neither, "speakers"), [10]);
        assert_eq!(whereabouts.elsewhere(&neither, "headphones"), [10]);

        let one = [at(10, "speakers", true), at(10, "headphones", false)];
        whereabouts.observe(&one);
        assert_eq!(whereabouts.elsewhere(&one, "speakers"), []);
        assert_eq!(whereabouts.elsewhere(&one, "headphones"), [10]);
    }

    #[test]
    fn a_process_that_left_is_forgotten() {
        let mut whereabouts = Whereabouts::default();
        whereabouts.observe(&[at(10, "speakers", true)]);
        whereabouts.observe(&[]);
        // The id went to another program, which has not played anywhere yet.
        let reused = [at(10, "speakers", false), at(10, "headphones", false)];
        whereabouts.observe(&reused);
        assert_eq!(whereabouts.elsewhere(&reused, "speakers"), [10]);
    }

    #[test]
    fn new_gains_keep_the_families_and_what_plays() {
        let candidates = [wanted(10, 1.5), wanted(20, 1.5), wanted(30, 1.2)];
        let mut sources = sources(&candidates, &[(20, 10)]);
        play(&mut sources, 10);
        // The level of the device goes down, and 30 is set anew.
        sources.regain(&[wanted(10, 1.1), wanted(20, 1.1), wanted(30, 2.0)]);
        assert_eq!(sources.planned(), [source(10, 1.1, &[10, 20]), source(30, 2.0, &[30])]);
        assert!(sources.marks(20));
        sources.regain(&[wanted(10, 0.0), wanted(20, 0.0), wanted(30, 0.0)]);
        assert_eq!(sources.planned(), [source(10, 0.0, &[10, 20]), source(30, 0.0, &[30])], "all at nothing");
        assert!(sources.marks(10) && sources.marks(20), "played on all the time");
    }

    #[test]
    fn gains_that_part_and_meet_change_who_carries_a_process() {
        let parents = [(20, 10)];
        let mut sources = sources(&[wanted(10, 1.5), wanted(20, 1.5), wanted(30, 1.5)], &parents);
        let k = marker(1.0);
        arm(&mut sources, 10, k, 1);
        arm(&mut sources, 30, k, 2);
        assert!(sources.marks(10) && sources.marks(20));

        // The game is turned down. The capture of the launcher, which carried
        // both, is not named any more, and both get their level back once
        // the booster has let go of it. The game gets a capture of its own,
        // which has not started.
        let apart = [wanted(10, 1.5), wanted(20, 1.2), wanted(30, 1.5)];
        assert!(!sources.needs_lineage(&apart), "the families are as they were");
        sources.regain(&apart);
        assert_eq!(sources.planned(), [source(20, 1.2, &[20]), source(30, 1.5, &[30])]);
        assert_eq!(carry_out(&mut sources), [10]);
        assert!(!sources.marks(10) && !sources.marks(20));
        assert!(sources.marks(30), "another family plays on");
        assert_eq!(sources.armed(30), Some(k));
        assert!(!sources.start(10), "what the booster still says of it is ignored");
        assert!(!sources.trip(10, 2));
        play(&mut sources, 20);
        assert!(sources.marks(20) && !sources.marks(10));

        // The launcher is turned down to nothing: for the game nothing changes.
        sources.regain(&[wanted(10, 0.0), wanted(20, 1.2), wanted(30, 1.5)]);
        assert_eq!(sources.planned(), [source(20, 1.2, &[20]), source(30, 1.5, &[30])]);
        assert!(sources.marks(20), "it played on");

        // The launcher follows the game: its capture carries both again. That
        // of the game is not named any more, so the game is heard by itself
        // until the new one hears it, and never from both.
        sources.arm(20, k, 3);
        sources.regain(&[wanted(10, 1.2), wanted(20, 1.2), wanted(30, 1.5)]);
        assert_eq!(sources.planned(), [source(10, 1.2, &[10, 20]), source(30, 1.5, &[30])]);
        assert_eq!(carry_out(&mut sources), [20]);
        assert_eq!(sources.armed(10), None, "the arming of the capture that was given up");
        assert!(!sources.marks(10) && !sources.marks(20));
        assert!(!sources.start(20), "what the booster still says of it is ignored");
        play(&mut sources, 10);
        assert!(sources.marks(10) && sources.marks(20));
    }

    #[test]
    fn a_source_that_stays_plays_on_while_others_come_and_go_around_it() {
        // A (10) started B (20), which started C (30).
        let parents = [(20, 10), (30, 20)];
        let mut sources = sources(&[wanted(10, 1.2), wanted(20, 1.5), wanted(30, 1.5)], &parents);
        play(&mut sources, 20);
        assert!(sources.marks(20) && sources.marks(30) && !sources.marks(10));
        // A is set to this and that: B is named all the time.
        for level in [1.0, 1.4, 0.0, 1.6] {
            sources.regain(&[wanted(10, level), wanted(20, 1.5), wanted(30, 1.5)]);
            assert_eq!(sources.planned(), [source(20, 1.5, &[20, 30])]);
            assert!(sources.marks(20) && sources.marks(30), "{level}");
        }
        // C parts from B: the capture that carried both goes, and that of C
        // has yet to start.
        sources.regain(&[wanted(10, 1.6), wanted(20, 1.5), wanted(30, 1.0)]);
        assert_eq!(sources.planned(), [source(30, 1.0, &[30])]);
        assert!(!sources.marks(20) && !sources.marks(30));
    }

    #[test]
    fn nothing_plays_after_the_booster_is_gone() {
        let candidates = [wanted(10, 1.5)];
        let mut sources = sources(&candidates, &[]);
        arm(&mut sources, 10, marker(1.0), 1);
        sources.clear();
        assert_eq!(sources.planned(), []);
        assert!(!sources.marks(10));
        assert_eq!(sources.armed(10), None);
        assert!(sources.needs_lineage(&candidates), "the next booster is planned from scratch");

        // And what the old one still had to say is about nothing.
        sources.regroup(&candidates, family(&[]));
        assert!(!sources.trip(10, 1));
        assert!(sources.start(10), "heard anew by the next booster");
        assert_eq!(sources.armed(10), None);
    }
}
