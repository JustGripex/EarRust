//! What of the captured sound of one source is played, and how loud.
//!
//! A capture is taken behind the volume that Windows keeps for the sessions
//! of an app. While a source is played, its owner holds those sessions at a
//! tiny level, and the sound that arrives here is that much quieter than the
//! app made it. Multiplied with one over that level it is the sound of the
//! app again.
//!
//! That factor is about a million. A session that is not at the level the
//! booster was told, for whatever reason, would be played a million times too
//! loud, so nothing passes here that the owner has not vouched for:
//!
//! - A source plays nothing until it is armed, which is the owner saying
//!   that the sessions are at this level now. What was captured before that
//!   does not get here afterwards either: the thread empties the capture
//!   when it arms a source.
//! - Sound that was on its way through Windows when the level was written
//!   arrives after that, and is as loud as the app made it. So nothing of
//!   an armed source is multiplied with one over its level before
//!   [`SETTLE_MS`] of sound in a row have arrived that are no louder than
//!   an app can be at its level, or the level was seen to arrive, see
//!   [`Bridge`]. In the second case nothing is played louder than twice
//!   what was played before the level arrived, or than half of full scale
//!   where that is more, until the wait is over, see [`HELD_LEAST`]. A
//!   packet that is louder than an app can be at the level
//!   [`SETTLE_LIMIT_MS`] after the arming, or later, trips the source
//!   instead of putting it off once more.
//! - What arrives during that wait is thrown away, unless the owner said
//!   which level the sessions had until it wrote them, see [`Intake::arm`].
//!   Then it is taken for the app at that level and played, multiplied with
//!   one over it, which is a factor of one to two and not of a million.
//! - Every packet of a source that plays is checked before it is amplified.
//!   One that holds a sample louder than an app can be at that level is
//!   never multiplied with one over the level, and trips the source: the
//!   packet is dropped whole and the source stays silent until it is armed
//!   again. Only a source that plays at its level before its wait is over,
//!   because the level was seen to arrive, is not tripped by it: it has the
//!   level before to go back to, see [`Bridge`].
//!
//! The check bounds how loud a sample is that passes, not how wrong the
//! level is that it was captured at. A session that is not at the level the
//! booster was told trips the source only once it plays a sample above the
//! threshold. Whatever it plays below that passes and is multiplied like
//! everything else, which makes the quiet parts of a loud session as loud as
//! the limiter behind the mix allows. The owner has to keep the sessions
//! where it says they are; this is no substitute for that.
//!
//! All of it is arithmetic on samples and counting of frames, so it can be
//! tested without a sound.

/// How much sound in a row has to arrive within the bounds of the gate, see
/// [`HEADROOM`], before an armed source is played at one over its level, in
/// captured time.
///
/// The wait is for sound that was on its way through Windows when the level
/// was written. The thread empties the capture when it arms a source, but
/// what Windows had not put into the capture by then arrives afterwards, and
/// it is the app at the level it had before. On the one computer where it
/// was measured that went on for 30 to 52 ms after the level was written,
/// see the measurements in [`crate::capture`]. The wait is about twice the
/// longest of them. One that sound at the level before can last through
/// would say nothing: such sound, quiet for all of it, would be played at
/// one over the level while it is still at the level before. With 50 ms it
/// was that short. Nothing says that the level is no later elsewhere, which
/// is why the wait does not end on time alone.
///
/// How steep the change is inside the captured sound was measured there as
/// well: with a session written to two millionths, the peaks of the capture
/// fell to that share from one millisecond to the next, with no ramp to be
/// seen at that resolution. So the old level ends at once where it ends.
///
/// The wait does not end on time alone. A packet that holds a sample beyond
/// the bounds of the gate is not multiplied with one over the level, as no
/// packet of the wait is, and the wait begins anew with it: such a packet
/// was not captured at the level, and nothing says that the next one is.
/// The source is played at one over its level after this much sound without
/// one, and has settled then. Until then what arrives is thrown away, or,
/// for a source that was told the level its sessions had before, played at
/// one over that, see [`Bridge`]. That also knows a way to play packets
/// within the bounds at one over the level before the wait is over. It
/// makes the wait no shorter: a source has settled after this much sound
/// within the bounds in a row, whatever was played of it meanwhile.
///
/// That finds the old level only where it is loud. Sound at the old level
/// that stays within the bounds of the gate for the whole wait cannot be
/// told from sound at the new level, by this or by anybody: both are numbers
/// below the same bound. A quiet passage of that length, on its way through
/// Windows while the level was written, would be played up to a million
/// times too loud, as far as the limiter lets it.
///
/// With a plain wait of 150 ms in its place, the copy was measured to start
/// about 190 ms after the level was written.
pub(crate) const SETTLE_MS: u64 = 100;

/// How long after arming a packet beyond the bounds of the gate only begins
/// the wait anew, in captured time.
///
/// A source that has not settled trips with the first such packet that ends
/// at this time or later: its sessions are not at the level the booster was
/// told, and its owner has to hear of that like of any other trip, instead
/// of an app that stays silent with nobody knowing why. That is so for a
/// source that plays at its level because the level was seen to arrive, see
/// [`Bridge`], as for one that plays nothing: neither has settled.
///
/// Nothing else ends the wait, at this time or after it. A packet within the
/// bounds, and silence, are what the source waits for, and tell nothing
/// against its level however late they come: they go on counting towards
/// [`SETTLE_MS`], and a source that gets there after this time is played
/// like one that got there before. So it is one rule for every packet, and
/// which of them happens to be the one at the limit decides nothing.
pub(crate) const SETTLE_LIMIT_MS: u64 = 500;

/// How long the larger level counts after a change of the level was told,
/// see [`Intake::rekey`], in captured time.
///
/// A change is told before the sessions are written, and until Windows has
/// applied the last of them a sample may have been captured at either level.
/// Three things stand between the telling and the sound at the new level:
/// what waits in the capture, which is not thrown away for a change as it is
/// for an arming, because the source plays on; the owner, whose thread may
/// be held up between telling and writing; and what is on its way through
/// Windows. None of them was measured, so the hold is generous. That costs
/// little: at the worst a source that is up to twice too quiet for this
/// long, after a level went down, since the levels differ by no more.
///
/// What it does not cover is a level that arrives later than this. One that
/// went down is then divided by the smaller level while it is still
/// captured at the larger one, and is played up to twice too loud until it
/// arrives. The gate does not see that: it is four times the level wide.
///
/// It is not the wait after arming, [`SETTLE_MS`]: that one plays nothing at
/// the level, so every millisecond of it is a gap unless the sound of the
/// level before can be played in its place, and it has a capture that was
/// emptied to start from.
pub(crate) const HOLD_MS: u64 = 150;

/// How much louder than full scale at its level a sample of an armed source
/// may be before the source is tripped.
///
/// An app may play samples beyond full scale, and a level may come back from
/// Windows a little off, so the threshold is not at full scale itself.
///
/// What it bounds is the sample that is multiplied: nothing leaves the
/// intake louder than this many times full scale, whatever the level. It
/// does not say that what passes was captured at the level. A session that
/// somebody gave an audible level again is thousands of times louder than
/// this allows where it is loud, and trips the source there; where it is
/// quieter than the threshold, it passes.
pub(crate) const HEADROOM: f32 = 4.0;

/// How long a source takes to come in after it has settled. Starting at full
/// gain in the middle of a sound would be a step in the signal.
const FADE_MS: u64 = 20;

/// How long a source takes to come in with the app at the level before, see
/// [`Bridge`].
///
/// Shorter than [`FADE_MS`], because of what it follows. A source that
/// comes in at its own level follows its wait, and nothing is lost by
/// taking that in slowly. One that bridges follows the app itself, which is
/// gone from what the device plays as soon as its sessions are written.
/// Where it was measured the copy set in 26 to 36 ms after that, see
/// [`crate::capture`], and until it is there nothing of the app is heard:
/// every millisecond of this fade is one more of that drop-out. It is
/// still no step: 5 ms are five periods of 1 kHz.
const BRIDGE_FADE_MS: u64 = 5;

/// How much sound within the bounds of the gate has to follow sound beyond
/// them before it is looked at as the app at the level of the source, see
/// [`Bridge`], in microseconds of captured time.
///
/// Long enough that no sound gets there by passing through zero: a tone of
/// 20 Hz at full scale stays within the bounds of a marker for less than a
/// millionth of a second. It is no longer than that needs, because what of
/// such a run was played before it had this length is a hole in the sound:
/// the frames of it that arrived in an earlier packet.
const ARRIVAL_US: u64 = 2_000;

/// How far the loudest sample of such a run may be below what the level
/// before and the level of the source predict for it, and how far above,
/// to count as the app at the level of the source.
///
/// The prediction is the loudest sample that the app made in the last
/// [`LATELY_MS`] milliseconds, as far as that is within full scale, see
/// [`Bridge::app_peak`], times the level of the source. Sound is not as
/// loud in one moment as in the next, so it is a band, and a wide one
/// downwards: 60 dB down, 6 dB up. Below it is what is no sound at all, the
/// zeros of a pause, and what is so much quieter that it could as well be
/// the end of a sound at the level before. Above it is what cannot be the
/// same sound at the lower level.
///
/// The upper side is the one that matters, because a run that is taken for
/// the level is played a million times louder than the sound before it, the
/// run itself included: it bounds the run to this many times the loudness
/// of what was played before it. It is as narrow as sound allows that goes
/// on as it was. With 18 dB in its place, a tone that faded into the bounds
/// within a few milliseconds was taken for the level while it was still at
/// the level before, and played at several times full scale.
///
/// Since the app is taken to be no louder than full scale, the band never
/// reaches higher than twice the level, which is half of what the gate
/// lets through. Before that, an app beyond twice full scale had a band
/// that reached past the bounds of the gate, so that it excluded nothing
/// of what got that far.
///
/// What follows a run that was taken for the level is not held to the
/// same, but to that or to [`HELD_LEAST`], whichever is more, see
/// [`Bridge::most`].
///
/// What the band costs is a level that arrives where the app gets louder:
/// when the 2 ms behind the level before are more than twice as loud as
/// the loudest of the [`LATELY_MS`] in front of them, or than full scale,
/// they are not taken for the level, and the source waits the whole of
/// [`SETTLE_MS`] with nothing of it heard.
const ARRIVAL_BELOW: f32 = 1000.0;
const ARRIVAL_ABOVE: f32 = 2.0;

/// The least that what is played after the level was seen to arrive is
/// held to until the wait is over, see [`Bridge::most`]: half of full
/// scale, as the app made it and before the gain of the source.
///
/// Held to twice what was played before and nothing else, an app that was
/// quiet where its level arrived and got loud during the wait was turned
/// down to twice that quiet. A reviewer measured what that did, on made-up
/// signals at 48 kHz from full level, with the level arriving 42 ms after
/// the arming:
///
/// - A beat, a kick at 0.8 of full scale every 500 ms over a quiet pad: in
///   21 % of 500 take-overs the kick was held back.
/// - An onset four times as loud as the 50 ms before the arrival was 6 dB
///   down for up to 116 ms, and one ten times as loud 14 dB down for up to
///   122 ms.
/// - After a passage just above the bounds, a hundred thousandth of full
///   scale, an app at half of full scale was played at two hundred
///   thousandths for 90 ms. That is speech: the noise of a room between
///   two words, and then the beginning of the word is gone.
///
/// With this, nothing up to half of full scale is held back at all, and an
/// onset at full scale loses 6 dB until the wait is over.
///
/// What is given up for that is the bound for an app that was quiet. A
/// noise floor that is taken for the level by mistake, see [`Bridge`], and
/// then grows, was held to twice what the app had played. Now it may be
/// played at up to half of full scale, times the gain, although the app
/// was far quieter: somebody who listens to something quiet may get a
/// burst of that loudness, for as long as the wait runs at the most. It
/// takes a floor for that which is not zero and lies where the band looks
/// for the level, more than a hundred decibels below the loudest of the
/// 50 ms before it, in the tens of milliseconds between the arming and the
/// level. That was weighed as far rarer than a kick or a word in the tenth
/// of a second after a take-over, and a part of the app that goes missing
/// there is what the bridge is for.
const HELD_LEAST: f32 = 0.5;

/// Milliseconds of captured time that the loudest sample is remembered for
/// while a source bridges, see [`ARRIVAL_BELOW`], and the parts it is
/// remembered in. A part is forgotten whole, so what is remembered reaches
/// back between nine and ten of them: 45 to 50 ms.
const LATELY_MS: u64 = 50;
const LATELY_PARTS: usize = 10;

/// How long a source takes to go from the factor of the level before to
/// that of its own level where the level arrived, in microseconds.
///
/// It starts with the first frame at the level of the source, and the factor
/// rises from next to nothing, so this is a dip of that length in the sound.
/// Where the level before ends from one frame to the next, the two factors
/// would meet without it. Nothing says that it ends like that everywhere,
/// and a frame on the way down that is within the bounds already would be
/// played far too loud at one over the level, see [`Bridge`]. After a hole,
/// see [`ARRIVAL_US`], it is the sound coming back, and in one sample that
/// would be a step.
const BLEND_US: u64 = 1_000;

/// What became of a packet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Taken {
    /// Nothing of it is played: the source is not armed, has not settled or
    /// was tripped before.
    Dropped,
    /// It was multiplied in place and is to be played.
    Played,
    /// Nothing of it is played, and what was played of the source since it
    /// was armed ends here: it cannot be the app at the level the sessions
    /// had before, see [`Bridge`], or it is beyond the bounds and there is
    /// no such level to take it for any more, see [`Intake::rekey`]. The
    /// source goes on waiting in silence.
    Unbridged,
    /// It tripped the source, see [`HEADROOM`] and [`SETTLE_LIMIT_MS`], and
    /// nothing of it is played.
    Tripped {
        /// Whether the source had settled since it was armed, which is to
        /// say that [`SETTLE_MS`] of its sound in a row were within the
        /// bounds. One that had not was still waiting for that, and has
        /// never had it in the whole of [`SETTLE_LIMIT_MS`]: its owner
        /// cannot expect more of arming it again.
        ///
        /// It does not say whether anything of the source was played. A
        /// source that was told the level before is played while it waits,
        /// at one over that level and, where its level was seen to arrive,
        /// at one over its own, see [`Bridge`]. It has not settled by
        /// that: two milliseconds showed the level, and the wait is there
        /// to see whether it stays. So this says the same of a source with
        /// a bridge and of one without, and the owner needs to know of
        /// neither which it was.
        settled: bool,
    },
}

/// A source that is armed.
struct Armed {
    /// The level its sessions are held at, as it was told last.
    level: f32,
    /// The largest level that was told lately, never below `level`. A change
    /// of the level is told before the sessions are written: the owner needs
    /// a moment to write them, and Windows one to apply what was written.
    /// Until then nobody knows which of the two a sample was captured at, so
    /// it counts as captured at the larger one: that divides by more, and
    /// can only be too quiet.
    held: f32,
    /// Captured frames until `held` is given up for `level`.
    hold: usize,
    /// Captured frames within the bounds of the gate that still have to
    /// arrive in a row before the source has settled, see [`SETTLE_MS`].
    settling: usize,
    /// Captured frames that arrived while the source settled.
    waited: usize,
    /// What a sample is multiplied with now. It rises to one over the level
    /// in small steps and falls to it at once.
    scale: f32,
    /// What is known of the level the sessions had before, while the source
    /// settles and there is sound at that level to play, or to go back to.
    bridge: Option<Bridge>,
    /// Whether the level was seen to arrive while the source settles, see
    /// [`Bridge`]: what is within the bounds is played at one over the
    /// level then, though the wait goes on. With it, the loudest that a
    /// sample may be played as until the wait is over, see
    /// [`Bridge::most`]. Says nothing once it is over.
    arrived: Option<f32>,
    /// Whether `scale` rises over [`BLEND_US`] instead of over the fade:
    /// from where the level arrived until it is there.
    quick: bool,
}

/// What a source knows while it plays the app at the level its sessions had
/// before, until the level it was armed at arrives, and while it may have
/// to go back to that.
///
/// The owner writes the level and arms the source, and for a moment after
/// that the capture goes on delivering the app at the level before: 30 to
/// 52 ms on the one computer where it was measured. Thrown away, that sound
/// is a gap, because the app itself is gone from what the device plays once
/// its sessions are written, and the copy is heard only after the wait. A
/// source that was told the level before plays it instead, multiplied with
/// one over that level: the app as loud as it made itself, coming in over
/// [`BRIDGE_FADE_MS`]. A gap is left all the same, as long as the way of
/// the copy to the device: 26 to 36 ms on that computer, where it was 120
/// to 160 ms without this, see [`crate::capture`].
///
/// Where the level arrives, the source goes over to it, and that is read
/// from the sound. Sound beyond the bounds of the gate is the app at the
/// level before. When [`ARRIVAL_US`] of sound within the bounds follow it,
/// and their loudest sample is above zero and where the two levels predict
/// it, see [`ARRIVAL_BELOW`], the level has arrived with the first frame of
/// that run: the source is multiplied with one over its level, rising to it
/// over [`BLEND_US`]. A run is judged once, when it has that length. One
/// that does not fit proves nothing either way, and the source goes on
/// playing what arrives at one over the level before.
///
/// A packet is looked at whole before anything of it counts, or is
/// multiplied. The old level reaches as far as the last frame beyond the
/// bounds in it, so a run that is followed by such a frame in the same
/// packet is no arrival. And a run that gets to its length in the packet it
/// began in is played at one over the level of the source from its first
/// frame, so that nothing is missing but what the blend takes. Only of a
/// run that began in an earlier packet, which is one that began in the last
/// [`ARRIVAL_US`] of it, the frames in that packet were played before
/// anybody knew: multiplied with one over the level before, which makes
/// them next to nothing, a hole of less than [`ARRIVAL_US`]. What the
/// packet holds of such a run in which it gets to its length is played at
/// one over the level from the first frame of that packet.
///
/// # The wait goes on
///
/// None of this ends the wait, or makes it shorter. A source with a bridge
/// waits for [`SETTLE_MS`] of sound within the bounds in a row like one
/// without, the wait begins anew with every packet that holds a frame
/// beyond them, and [`SETTLE_LIMIT_MS`] after the arming such a packet
/// trips it as a source that has not settled. The bridge decides what is
/// played meanwhile, and nothing else:
///
/// - Until the level was seen to arrive, every packet, at one over the
///   level before.
/// - From there on, a packet within the bounds at one over the level of the
///   source. Two milliseconds showed the level, and they can be wrong, see
///   below. So a packet that holds a frame beyond the bounds takes it back:
///   it is the app at the level before again, the whole of it is played at
///   one over that level as before, and the level is looked for anew, in
///   that packet already. Such a packet trips nothing, because a source
///   that waits is not tripped before the limit, with or without a bridge.
/// - After the wait the bridge is gone and the source has settled: a packet
///   beyond the bounds trips it, as every source.
///
/// So a source is tripped when it would be without a bridge, and with the
/// same word about whether it had settled. And what the gate is there for
/// holds on the way: a frame beyond the bounds of the level is in no case
/// multiplied with one over the level, and a packet that holds one is, as a
/// whole, either played at one over the level before, up to the first frame
/// of a run that shows the level again, or not played.
///
/// # What can go wrong
///
/// - **Sound at the level before that stops hard into a noise floor.** A
///   run of it that is above zero and within the band is taken for the
///   level, and it and what follows are multiplied with one over the level,
///   a million times too loud, until the level really arrives. The band
///   bounds the run to [`ARRIVAL_ABOVE`] times, 6 dB, the loudest sample
///   that was played in the 50 ms before, and what follows it is held to
///   the same or to half of full scale, whichever is more, until the wait
///   is over, see [`Bridge::most`]. So a floor that is taken for the level
///   by mistake is heard as loud as it was when it was taken, and one that
///   grows after that as loud as half of full scale at the most, also
///   where the app was far quieter, see [`HELD_LEAST`], for as long as the
///   wait runs. When the app gets loud again before the level arrives, the
///   source goes back to the level before, see above, and the floor has
///   cost it nothing. A floor that lasts for the whole of
///   [`SETTLE_MS`] ends the wait, with a bridge as without one: from there
///   it is played at one over the level, as loud as the gate and the
///   limiter let it, and what is loud after it trips a source that has
///   settled.
/// - **Sound that sets in after the level arrived.** Until the wait is
///   over it is held to twice the loudest sample of the 50 ms before the
///   arrival, or to half of full scale where that is more, see
///   [`Bridge::most`]: an onset that is louder than both is too quiet for
///   up to [`SETTLE_MS`], by 6 dB at the most while the app stays within
///   full scale. One that sets in within the two milliseconds in which the
///   level arrives is not taken for the level at all, see
///   [`ARRIVAL_ABOVE`].
/// - **An app that plays beyond full scale.** Its level is looked for
///   where an app at full scale would have it, see [`Bridge::app_peak`].
///   Where it arrives while the app is louder than twice full scale, it is
///   not seen, and the source waits the whole of [`SETTLE_MS`] in silence.
/// - **A level that takes several frames to arrive.** The frames on its
///   way down that are within the bounds count for the run, and are played
///   with it, at a factor that is on its way to one over the level: too
///   loud by as much as they are above the level, which the band bounds to
///   [`ARRIVAL_ABOVE`] times the loudest sample of the 50 ms before, and
///   the blend to less than that for the first of them. Where they are
///   louder than the band allows, the run is none, and the source waits the
///   whole of [`SETTLE_MS`]: one frame at more than twice what the levels
///   predict, among those within the bounds, is enough for that, and a
///   level that comes down over several frames may have such frames. What
///   was measured is that the level changes within a millisecond, not in
///   which shape, and that it was seen to arrive in all 14 take-overs that
///   were measured on one computer. That was with a band that reached
///   18 dB up; with this one nothing was measured.
/// - **A session that was not at the level the owner said.** What it plays
///   is multiplied with one over that level all the same, so it is wrong by
///   the ratio of the two: too quiet for a session that was lower, too loud
///   for one that was higher, by up to twice at the lowest level a bridge
///   is given for, see [`crate::MIN_FROM`]. A sample louder than an
///   app can be at the level before ends the bridge, see below, so nothing
///   leaves louder than [`HEADROOM`] times full scale here either. That
///   includes a level that was itself written a moment before the arming:
///   the sound from before that write is still on its way.
/// - **A session that does not arrive at the level of the source.** Without
///   a bridge it was heard on its own until the source tripped at
///   [`SETTLE_LIMIT_MS`]. With one the copy is played next to it for that
///   long, so the app is heard twice, the copy a moment behind. That is
///   also what becomes of a session that is not at the level and sets in
///   after the level was seen to arrive, while the wait runs: its sound is
///   taken for the level before come back, and the packets it is in are
///   played at one over that level, which leaves it as loud as it is and
///   next to nothing of the sessions that are at the level. It ends with
///   that session, or with the trip at the limit.
/// - **The copy is behind the app.** What is bridged is played later than
///   the app played it, by how far the capture is behind the device and by
///   the way through the mix and the device. Where it was measured, the app
///   was gone from the device when its sessions were written, so the two
///   were not heard at the same time, and for the length of that way
///   neither was: 26 to 36 ms, see [`crate::capture`]. A device on which a
///   level takes effect later than the copy needs would play both for the
///   difference; none was seen.
/// - **A level that arrives in a pause, or in a passage far quieter than
///   the 50 ms before it.** The run does not fit the band, and the source
///   waits the whole of [`SETTLE_MS`] as before, with what arrives in it
///   multiplied with one over the level before, which is silence.
/// - **Quiet sound at the level before**, within the bounds for the whole of
///   [`SETTLE_MS`], is still taken for sound at the level, as it was
///   without a bridge.
///
/// The bridge is given up, and the wait goes on in silence as without one,
/// when a packet holds what is no number or a sample louder than an app can
/// be at the level before, and when the level of the source changes, see
/// [`Intake::rekey`]: from there on three levels would be in the sound. A
/// source that plays at its level by then plays on, without a level before
/// to go back to.
#[derive(Clone, Copy)]
struct Bridge {
    /// The level the sessions had before they were written.
    from: f32,
    /// The loudest sample beyond the bounds of the gate in each of the last
    /// [`LATELY_PARTS`] parts of [`LATELY_MS`], the one that runs at `at`.
    lately: [f32; LATELY_PARTS],
    at: usize,
    /// Frames of the part at `at` that have passed.
    filled: usize,
    /// The frames within the bounds that have arrived in a row since the
    /// last one beyond them, or since the arming.
    run: Run,
}

/// Sound within the bounds of the gate, as far as it has come.
#[derive(Clone, Copy, Default)]
struct Run {
    frames: usize,
    /// Its loudest sample.
    loudest: f32,
}

/// What a packet is to a source that bridges.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Seen {
    /// The app at the level before, all of it.
    Before,
    /// The app at the level before up to the frame `at`, and at the level
    /// of the source from it on: the first frame in the packet of the run
    /// that showed the level. `most` is the loudest that a sample may be
    /// played as from there until the wait is over, see [`Bridge::most`].
    Arrived { at: usize, most: f32 },
    /// Neither: it holds what is no number, or a sample louder than an app
    /// can be at the level before.
    Neither,
}

impl Bridge {
    fn new(from: f32) -> Self {
        Self {
            from,
            lately: [0.0; LATELY_PARTS],
            at: 0,
            filled: 0,
            run: Run::default(),
        }
    }

    /// Looks at a packet of a source at `level`, all of it and without
    /// changing a sample. `arrival` and `block` are the frames of
    /// [`ARRIVAL_US`] and of one part of what is remembered.
    fn look(
        &mut self,
        samples: &[f32],
        channels: usize,
        level: f32,
        arrival: usize,
        block: usize,
    ) -> Seen {
        let (bound, ceiling) = (level * HEADROOM, self.from * HEADROOM);
        let mut arrived = None;
        // Half a frame at the end is looked at like a frame.
        for (index, frame) in samples.chunks(channels).enumerate() {
            let mut peak = 0.0_f32;
            for sample in frame {
                if !sample.is_finite() {
                    return Seen::Neither;
                }
                peak = peak.max(sample.abs());
            }
            if peak > ceiling {
                return Seen::Neither;
            }
            if peak > bound {
                // The level before, whatever was found in front of it.
                arrived = None;
                self.lately[self.at] = self.lately[self.at].max(peak);
                self.run = Run::default();
            } else if arrived.is_none() {
                self.run.frames = self.run.frames.saturating_add(1);
                self.run.loudest = self.run.loudest.max(peak);
                if self.run.frames == arrival
                    && let Some(most) = self.fits(level)
                {
                    // Where the run begins in this packet, which is its
                    // first frame for one that began before it.
                    let at = (index + 1).saturating_sub(arrival);
                    arrived = Some(Seen::Arrived { at, most });
                }
            }
            self.tick(block);
        }
        arrived.unwrap_or(Seen::Before)
    }

    /// Lets `frames` frames of silence pass. If the level of the source
    /// arrived with them, it returns the loudest that a sample may be played
    /// as from there, see [`Self::most`]: a run that began with sound may
    /// get to its length in a pause.
    fn pause(&mut self, frames: usize, level: f32, arrival: usize, block: usize) -> Option<f32> {
        let (mut arrived, mut left) = (None, frames);
        let before = self.run.frames;
        self.run.frames = before.saturating_add(frames);
        if before < arrival && self.run.frames >= arrival {
            left -= arrival - before;
            for _ in 0..arrival - before {
                self.tick(block);
            }
            arrived = self.fits(level);
        }
        self.elapse(left, block);
        arrived
    }

    /// Lets the time of `frames` frames pass for what is remembered, and
    /// nothing else: for frames that tell nothing about a run, because it
    /// was judged.
    fn elapse(&mut self, frames: usize, block: usize) {
        // After as many frames as are remembered nothing is left to forget.
        for _ in 0..frames.min(block.saturating_mul(LATELY_PARTS)) {
            self.tick(block);
        }
    }

    /// Lets the time of one frame pass for what is remembered.
    fn tick(&mut self, block: usize) {
        self.filled += 1;
        if self.filled >= block {
            self.filled = 0;
            self.at = (self.at + 1) % LATELY_PARTS;
            self.lately[self.at] = 0.0;
        }
    }

    /// Whether the run is the app at `level`, going by how loud it was at
    /// the level before, see [`ARRIVAL_BELOW`]. If it is, this is the
    /// loudest that a sample may be played as from here until the wait is
    /// over, see [`Self::most`].
    ///
    /// Only what follows the level before can be the level arriving. While
    /// nothing beyond the bounds is remembered, the prediction is zero and
    /// no sound fits it; and silence fits nothing, whatever is remembered.
    fn fits(&self, level: f32) -> Option<f32> {
        let app = self.app_peak();
        let predicted = app * level;
        let loudest = self.run.loudest;
        let fits = loudest > 0.0
            && loudest >= predicted / ARRIVAL_BELOW
            && loudest <= predicted * ARRIVAL_ABOVE;
        fits.then(|| Self::most(app))
    }

    /// What is taken for the loudest sample that the app made in the last
    /// [`LATELY_MS`]: the loudest that was captured beyond the bounds, at
    /// one over the level before, and full scale where that is more.
    ///
    /// An app may play beyond full scale, up to [`HEADROOM`] times. Gone by
    /// as it is, such a peak would predict a run at up to four times the
    /// level, with a band that reaches to eight times: every run within
    /// the bounds of the gate, which are four times the level, would fit,
    /// and [`Self::most`] would be no less than the gate allows anyway. So
    /// from twice full scale on nothing was excluded and nothing held. A
    /// reviewer who tried that with tones of two to four times full scale
    /// that fade into the bounds found the fade taken for the level in 230
    /// to 360 of 936 cases, and played at up to three times full scale,
    /// where a tone at full scale was taken for it in none. So such an app
    /// is judged like one at full scale.
    ///
    /// What it costs is the other side: where an app really arrives at the
    /// level while it plays at more than twice full scale, the run is
    /// above the band, the level is not seen, and the source waits the
    /// whole of [`SETTLE_MS`] in silence.
    fn app_peak(&self) -> f32 {
        let before = self.lately.iter().copied().fold(0.0, f32::max);
        (before / self.from).min(1.0)
    }

    /// The loudest that a sample may be played as after the level was seen
    /// to arrive, until the wait is over: [`ARRIVAL_ABOVE`] times `app`,
    /// which is the loudest sample that the app made in the [`LATELY_MS`]
    /// before the arrival, see [`Self::app_peak`], and never less than
    /// [`HELD_LEAST`]. So it is between half of full scale and twice full
    /// scale, before the gain.
    ///
    /// The band says that a run is no louder than twice `app` at one over
    /// the level. It says nothing about what follows the run, and that is
    /// played at one over the level as well: a noise floor that was taken
    /// for the level and then grows would be played as loud as the gate
    /// lets anything be, four times full scale. So what follows is held,
    /// for as long as nothing but two milliseconds vouches for the level.
    ///
    /// It is fixed where the level was seen to arrive. What is played after
    /// that cannot raise it, because that is the sound it is there to
    /// bound: a floor would lift its own limit. And what is remembered of
    /// the level before is forgotten within [`LATELY_MS`], which is less
    /// than the wait lasts.
    ///
    /// What it costs is sound that really is that much louder than the app
    /// was before, and louder than half of full scale: such an onset is
    /// held back to the larger of the two until the wait is over, for up to
    /// [`SETTLE_MS`]. What it does not bound any more is in [`HELD_LEAST`].
    fn most(app: f32) -> f32 {
        (ARRIVAL_ABOVE * app).max(HELD_LEAST)
    }
}

/// The factor for samples that may not be played louder than `most`: `target`
/// where that keeps the loudest of them within it, and less where it does
/// not. One factor for all of them, so that it bounds the sound without
/// bending it.
fn held(target: f32, most: f32, samples: &[f32]) -> f32 {
    let loudest = samples
        .iter()
        .fold(0.0_f32, |loudest, sample| loudest.max(sample.abs()));
    if loudest * target > most {
        most / loudest
    } else {
        target
    }
}

/// Multiplies whole frames with a factor that goes to `target`: down at
/// once, because too quiet is the safe side; up over `over` frames, the
/// whole way from nothing.
fn multiply(samples: &mut [f32], channels: usize, scale: &mut f32, target: f32, over: usize) {
    *scale = scale.min(target);
    let step = target / over as f32;
    for frame in samples.chunks_exact_mut(channels) {
        *scale = (*scale + step).min(target);
        for sample in frame {
            *sample *= *scale;
        }
    }
}

impl Armed {
    /// The level that what arrives now counts as captured at.
    fn counted(&self) -> f32 {
        self.level.max(self.held)
    }

    /// Lets the time of `frames` captured frames pass for a change of the
    /// level.
    fn pass(&mut self, frames: usize) {
        self.hold = self.hold.saturating_sub(frames);
        if self.hold == 0 {
            self.held = self.level;
        }
    }

    /// Lets `frames` captured frames within the bounds of the gate pass for
    /// a source that settles.
    fn settle(&mut self, frames: usize) {
        self.settling = self.settling.saturating_sub(frames);
        self.waited = self.waited.saturating_add(frames);
    }
}

enum State {
    Unarmed,
    Armed(Armed),
    /// Silent until it is armed again.
    Tripped,
}

/// The gate between the capture of one source and the mix.
pub(crate) struct Intake {
    state: State,
    /// Samples in a captured frame. Time is counted in frames, so the waits
    /// are as long on a device with eight channels as on one with two.
    channels: usize,
    /// Frames of [`SETTLE_MS`].
    settle: usize,
    /// Frames of [`SETTLE_LIMIT_MS`].
    patience: usize,
    /// Frames of [`HOLD_MS`].
    hold: usize,
    /// Frames of [`FADE_MS`] and of [`BRIDGE_FADE_MS`].
    fade: usize,
    bridge_fade: usize,
    /// Frames of [`ARRIVAL_US`], of [`BLEND_US`] and of one of the parts of
    /// [`LATELY_MS`].
    arrival: usize,
    blend: usize,
    block: usize,
}

/// Whether a source can be played at this level: one over it has to be a
/// number, and so has the loudest sample that passes.
fn is_level(level: f32) -> bool {
    level.is_finite() && level > 0.0 && (1.0 / level).is_finite() && (level * HEADROOM).is_finite()
}

/// Whether sound can be bridged from the level `from` to a source at
/// `level`. The owner decides that, and knows why, see [`crate::MIN_FROM`];
/// this is so that a number that makes no sense bridges nothing. A level
/// before that lies within the bounds of the gate is one: sound at it could
/// not be told from sound at the level.
fn is_from(from: f32, level: f32) -> bool {
    from.is_finite() && (crate::MIN_FROM..=1.0).contains(&from) && from > level * HEADROOM
}

impl Intake {
    /// The gate of a source that is captured at `sample_rate` in frames of
    /// `channels` samples. It lets nothing through.
    pub(crate) fn new(sample_rate: u32, channels: usize) -> Self {
        let frames = |ms: u64| (u64::from(sample_rate) * ms / 1000) as usize;
        let micros = |us: u64| ((u64::from(sample_rate) * us / 1_000_000) as usize).max(1);
        Self {
            state: State::Unarmed,
            channels: channels.max(1),
            settle: frames(SETTLE_MS),
            patience: frames(SETTLE_LIMIT_MS),
            hold: frames(HOLD_MS),
            fade: frames(FADE_MS).max(1),
            bridge_fade: frames(BRIDGE_FADE_MS).max(1),
            arrival: micros(ARRIVAL_US),
            blend: micros(BLEND_US),
            block: micros(LATELY_MS * 1_000 / LATELY_PARTS as u64),
        }
    }

    /// The owner says that the sessions of the source are at `level` now.
    /// What arrives from here on is played once it has settled, whatever
    /// became of the source before. Returns whether it is armed: a level that
    /// nothing can be divided by leaves the source silent.
    ///
    /// `from` is the level the sessions had until the owner wrote them, if
    /// it was one level for all of them and they were written just now. What
    /// arrives until the source has settled is then played: as the app at
    /// that level, and from where the level of the source is seen to arrive,
    /// as the app at this one, see [`Bridge`]. Without it, and with one that
    /// no sound can be bridged from, it is thrown away.
    pub(crate) fn arm(&mut self, level: f32, from: Option<f32>) -> bool {
        self.state = if is_level(level) {
            State::Armed(Armed {
                level,
                held: level,
                hold: 0,
                settling: self.settle,
                waited: 0,
                scale: 0.0,
                bridge: from.filter(|from| is_from(*from, level)).map(Bridge::new),
                arrived: None,
                quick: false,
            })
        } else {
            State::Unarmed
        };
        self.is_armed()
    }

    /// The owner is about to move the sessions of the source to `level`.
    /// Returns whether the source is as it was or follows: a level that
    /// nothing can be divided by ends an armed source instead.
    ///
    /// A source that is not armed, or was tripped, stays as it is: only
    /// arming says that the sessions are where they should be.
    ///
    /// A source that bridges gives that up and waits in silence, see
    /// [`Bridge`]. Until the change has arrived the sound may be at the
    /// level before the arming, at the one it was armed at or at this one,
    /// and where one ends and the next begins is read from two levels only.
    ///
    /// One that has seen its level arrive plays on, at the larger of the two
    /// levels like a source that has settled. It has the rest of its wait in
    /// front of it all the same, and for the same reason no level before to
    /// go back to: sound beyond the bounds ends what it plays, and it waits
    /// in silence from there, see [`Taken::Unbridged`].
    pub(crate) fn rekey(&mut self, level: f32) -> bool {
        let State::Armed(armed) = &mut self.state else {
            return true;
        };
        if !is_level(level) {
            self.state = State::Unarmed;
            return false;
        }
        armed.held = armed.counted().max(level);
        armed.hold = self.hold;
        armed.level = level;
        self.unbridge();
        true
    }

    /// The level before is not to be gone by any more, see [`Bridge`]: it is
    /// too long ago that it was told, or the sessions are about to be moved
    /// again. Changes nothing for a source that has none.
    ///
    /// A source that plays what arrives as the app at that level stops, and
    /// waits in silence like one that was never told a level before. One
    /// that has seen its level arrive plays on as it does, with nothing to
    /// go back to: sound beyond the bounds ends what it plays, see
    /// [`Taken::Unbridged`].
    pub(crate) fn unbridge(&mut self) {
        let State::Armed(armed) = &mut self.state else {
            return;
        };
        if armed.bridge.take().is_some() && armed.arrived.is_none() {
            // What is played after the wait comes in from nothing.
            armed.scale = 0.0;
        }
    }

    /// Nothing of the source is played from here on.
    pub(crate) fn disarm(&mut self) {
        self.state = State::Unarmed;
    }

    pub(crate) fn is_armed(&self) -> bool {
        matches!(self.state, State::Armed(_))
    }

    /// Whether what arrives is played as the app at the level its sessions
    /// had before, see [`Bridge`]. Not while it is played at the level of
    /// the source because that was seen to arrive, though the bridge is
    /// there to go back to.
    pub(crate) fn bridges(&self) -> bool {
        let State::Armed(armed) = &self.state else {
            return false;
        };
        armed.bridge.is_some() && armed.arrived.is_none()
    }

    /// Takes a packet of interleaved frames as it was captured. Only what
    /// comes back as [`Taken::Played`] may be played, and it has been
    /// multiplied to the loudness the app made it with, every channel by the
    /// same factor.
    pub(crate) fn take(&mut self, samples: &mut [f32]) -> Taken {
        let State::Armed(armed) = &mut self.state else {
            return Taken::Dropped;
        };
        let frames = samples.len() / self.channels;
        let counted = armed.counted();
        let loudest = counted * HEADROOM;
        // Looked at before anything is multiplied, and every sample of every
        // channel: a session that is not at its level is as loud in the back
        // as in the front. What is not a number is beyond the bounds as
        // well: nothing says how loud it was.
        let beyond = samples
            .iter()
            .any(|sample| !sample.is_finite() || sample.abs() > loudest);
        let mut target = 1.0 / counted;
        if armed.settling > 0 {
            // Whole packets only: one that begins before the end of the wait
            // is not cut in two, which makes the wait a little longer.
            armed.settle(frames);
            if beyond && armed.waited >= self.patience {
                // See `SETTLE_LIMIT_MS`: only a packet like this one trips
                // a source that waits, never one within the bounds, which
                // would be the sound it waits for. A bridge changes nothing
                // about that, and neither does a level that was seen to
                // arrive: sessions that do not stay at their level for the
                // length of the wait are found by it, whatever was played
                // of them until here.
                self.state = State::Tripped;
                return Taken::Tripped { settled: false };
            }
            if beyond || armed.arrived.is_none() {
                armed.pass(frames);
                // A packet beyond the bounds takes back that the level was
                // seen to arrive, and begins the wait anew as it does for
                // every source that waits: it was not captured at the
                // level, so nothing says that what follows it is.
                let played = armed.arrived.take().is_some();
                armed.quick = false;
                if beyond {
                    armed.settling = self.settle;
                }
                let Some(mut bridge) = armed.bridge else {
                    if played {
                        // No level before to go back to, see `rekey`.
                        armed.scale = 0.0;
                        return Taken::Unbridged;
                    }
                    return Taken::Dropped;
                };
                // On a copy: what the packet adds to what is known counts
                // only if the packet is played.
                let level = counted;
                let seen = bridge.look(samples, self.channels, level, self.arrival, self.block);
                return match seen {
                    Seen::Neither => {
                        // Such a packet is beyond the bounds as well.
                        (armed.bridge, armed.scale) = (None, 0.0);
                        Taken::Unbridged
                    }
                    Seen::Before => {
                        // A source that has waited long enough needs no
                        // bridge any more: the next packet is played at
                        // its level. One that comes back here from its
                        // level falls to the factor of the level before
                        // at once.
                        armed.bridge = (armed.settling > 0).then_some(bridge);
                        let before = 1.0 / bridge.from;
                        let over = self.bridge_fade;
                        multiply(samples, self.channels, &mut armed.scale, before, over);
                        Taken::Played
                    }
                    Seen::Arrived { at, most } => {
                        let end = (at * self.channels).min(samples.len());
                        let (old, new) = samples.split_at_mut(end);
                        let before = 1.0 / bridge.from;
                        let over = self.bridge_fade;
                        multiply(old, self.channels, &mut armed.scale, before, over);
                        // The run and what follows it, none of which is
                        // beyond the bounds, and nothing of it at once.
                        let target = held(1.0 / level, most, new);
                        multiply(new, self.channels, &mut armed.scale, target, self.blend);
                        // Played at the level from here on, and still
                        // waiting: the bridge stays for as long as that.
                        armed.arrived = (armed.settling > 0).then_some(most);
                        armed.bridge = armed.arrived.map(|_| bridge);
                        armed.quick = armed.scale < target;
                        Taken::Played
                    }
                };
            }
            // The level was seen to arrive and this packet is within the
            // bounds: it is played like that of a source that has settled,
            // as far as that is no louder than the arrival allows, and has
            // counted towards the wait like any other.
            if let Some(bridge) = &mut armed.bridge {
                bridge.elapse(frames, self.block);
            }
            if let Some(most) = armed.arrived {
                target = held(target, most, samples);
            }
            if armed.settling == 0 {
                (armed.arrived, armed.bridge) = (None, None);
            }
        } else if beyond {
            self.state = State::Tripped;
            return Taken::Tripped { settled: true };
        }
        let over = if armed.quick { self.blend } else { self.fade };
        multiply(samples, self.channels, &mut armed.scale, target, over);
        armed.quick &= armed.scale < target;
        armed.pass(frames);
        Taken::Played
    }

    /// Takes `frames` frames that were captured as silence, which is time
    /// that passed for the source. Returns whether they are to be played.
    pub(crate) fn pause(&mut self, frames: usize) -> bool {
        let State::Armed(armed) = &mut self.state else {
            return false;
        };
        let settled = armed.settling == 0;
        let mut played = settled;
        if !settled {
            // Silence is within the bounds of the gate, and is taken like
            // sound that is: it counts towards the wait and trips nothing,
            // however long after the arming it comes.
            armed.settle(frames);
            let level = armed.counted();
            // The app pausing at the level before, or at the level of the
            // source: silence either way, and played as that where sound
            // is played, so that what is played around it keeps its place
            // in time.
            played = armed.arrived.is_some() || armed.bridge.is_some();
            if let Some(bridge) = &mut armed.bridge {
                if armed.arrived.is_some() {
                    bridge.elapse(frames, self.block);
                } else if let Some(most) = bridge.pause(frames, level, self.arrival, self.block) {
                    (armed.arrived, armed.quick) = (Some(most), true);
                }
            }
            if armed.settling == 0 {
                (armed.arrived, armed.bridge) = (None, None);
                // The wait ends in silence, so the source comes in after a
                // pause like every source that has settled: there is no
                // sound that the quick way would join it to.
                armed.quick = false;
            }
        }
        armed.pass(frames);
        played
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;
    /// What a capture delivers at a time: 10 ms.
    const PACKET: usize = 480;
    /// Packets that [`SETTLE_MS`] lasts, and that [`SETTLE_LIMIT_MS`] does.
    const SETTLE: usize = 10;
    const LIMIT: usize = 50;
    /// Packets that [`HOLD_MS`] lasts.
    const HOLD: usize = 15;
    /// Frames of the fade.
    const FADE: usize = 960;
    /// The level of a session at full level and of one at nothing, as the
    /// engine writes them.
    const HIGH: f32 = 2.0e-6;
    const LOW: f32 = 1.0e-6;

    fn packet(value: f32) -> Vec<f32> {
        vec![value; PACKET * 2]
    }

    /// Hands over a packet in which every sample is `value` and returns what
    /// became of it, and of its samples.
    fn feed(intake: &mut Intake, value: f32) -> (Taken, Vec<f32>) {
        let mut stereo = packet(value);
        let taken = intake.take(&mut stereo);
        (taken, stereo)
    }

    /// An intake that was armed at `level` and has settled and faded in.
    fn playing(level: f32) -> Intake {
        let mut intake = Intake::new(RATE, 2);
        assert!(intake.arm(level, None));
        for _ in 0..SETTLE {
            assert_eq!(feed(&mut intake, level).0, Taken::Dropped);
        }
        for _ in 0..FADE / PACKET {
            assert_eq!(feed(&mut intake, level).0, Taken::Played);
        }
        intake
    }

    /// What a sample at `value` is multiplied with by now.
    fn scale(intake: &mut Intake, value: f32) -> f32 {
        let (taken, stereo) = feed(intake, value);
        assert_eq!(taken, Taken::Played);
        stereo[stereo.len() - 1] / value
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() <= b.abs() * 1e-5
    }

    #[test]
    fn a_source_that_is_not_armed_plays_nothing() {
        let mut intake = Intake::new(RATE, 2);
        assert!(!intake.is_armed());
        // However long it goes on, and whatever arrives.
        for value in [0.5, 1.0e-6, 0.0, 1.0, f32::NAN, 1.0e-9] {
            for _ in 0..100 {
                let (taken, stereo) = feed(&mut intake, value);
                assert_eq!(taken, Taken::Dropped);
                // Nothing was multiplied either.
                assert!(
                    stereo
                        .iter()
                        .all(|sample| sample.to_bits() == value.to_bits())
                );
            }
        }
        assert!(!intake.pause(PACKET));
        // Telling it another level does not arm it.
        assert!(intake.rekey(HIGH));
        assert_eq!(feed(&mut intake, 1.0e-6).0, Taken::Dropped);
    }

    #[test]
    fn what_arrives_while_the_level_settles_is_thrown_away() {
        let mut intake = Intake::new(RATE, 2);
        assert!(intake.arm(HIGH, None));
        // Sound that was on its way when the level was written: this is far
        // above the gate, and must neither be played nor trip anything.
        for at in 0..SETTLE {
            let (taken, stereo) = feed(&mut intake, 0.5);
            assert_eq!(taken, Taken::Dropped, "packet {at}");
            assert_eq!(stereo, packet(0.5), "nothing was multiplied");
        }
        // And neither is what follows it at the level, for the whole wait.
        for at in 0..SETTLE {
            assert_eq!(feed(&mut intake, HIGH).0, Taken::Dropped, "packet {at}");
        }
        assert_eq!(feed(&mut intake, HIGH).0, Taken::Played);
        assert_eq!(SETTLE * PACKET, RATE as usize * SETTLE_MS as usize / 1000);
        assert_eq!(
            LIMIT * PACKET,
            RATE as usize * SETTLE_LIMIT_MS as usize / 1000
        );
    }

    #[test]
    fn a_source_is_played_only_after_the_wait_without_a_sample_beyond_the_gate() {
        let mut intake = Intake::new(RATE, 2);
        assert!(intake.arm(HIGH, None));
        // The app at its own level for 200 ms after arming, twice the
        // wait: whatever Windows still had on its way. A wait that ended on
        // time alone would have dropped ten of these packets and let the
        // eleventh trip the source, or played it had it been quiet enough.
        for at in 0..20 {
            assert_eq!(feed(&mut intake, 0.5).0, Taken::Dropped, "packet {at}");
        }
        // The wait counts from the last of them, in full.
        for at in 0..SETTLE {
            assert_eq!(feed(&mut intake, HIGH).0, Taken::Dropped, "packet {at}");
        }
        let (taken, stereo) = feed(&mut intake, HIGH);
        assert_eq!(taken, Taken::Played);
        assert!(stereo[0] < 0.01, "and comes in from nothing");

        // One sample beyond the gate is enough to begin the wait anew,
        // wherever it is, and so is one that is no number.
        for wrong in [HIGH * 4.5, -1.0, f32::NAN, f32::INFINITY] {
            let mut intake = Intake::new(RATE, 2);
            intake.arm(HIGH, None);
            for _ in 0..SETTLE - 1 {
                assert_eq!(feed(&mut intake, HIGH).0, Taken::Dropped);
            }
            let mut last = packet(HIGH);
            last[PACKET * 2 - 1] = wrong;
            assert_eq!(intake.take(&mut last), Taken::Dropped, "{wrong}");
            for at in 0..SETTLE {
                assert_eq!(feed(&mut intake, HIGH).0, Taken::Dropped, "{wrong}: {at}");
            }
            assert_eq!(feed(&mut intake, HIGH).0, Taken::Played, "{wrong}");
        }
        // Just within the bounds it is sound like any other.
        let mut intake = Intake::new(RATE, 2);
        intake.arm(HIGH, None);
        for _ in 0..SETTLE {
            assert_eq!(feed(&mut intake, HIGH * 3.9).0, Taken::Dropped);
        }
        assert_eq!(feed(&mut intake, HIGH).0, Taken::Played);
    }

    #[test]
    fn a_source_that_does_not_settle_is_tripped_at_the_bound() {
        // Its sessions never arrive at the level: somebody else holds them.
        let mut intake = Intake::new(RATE, 2);
        intake.arm(HIGH, None);
        for at in 0..LIMIT - 1 {
            assert_eq!(feed(&mut intake, 0.3).0, Taken::Dropped, "packet {at}");
        }
        // Half a second after arming its owner hears of it.
        let (taken, stereo) = feed(&mut intake, 0.3);
        assert_eq!(taken, Taken::Tripped { settled: false });
        assert_eq!(stereo, packet(0.3));
        assert!(!intake.is_armed());
        // Once, and silent from then on like any source that was tripped.
        assert_eq!(feed(&mut intake, 0.3).0, Taken::Dropped);
        assert_eq!(feed(&mut intake, HIGH).0, Taken::Dropped);

        // Also when it is quiet in between, but never for the whole wait.
        let mut intake = Intake::new(RATE, 2);
        intake.arm(HIGH, None);
        let mut tripped_at = None;
        for at in 0..LIMIT + 10 {
            let value = if at % SETTLE == 0 { 0.3 } else { HIGH };
            match feed(&mut intake, value).0 {
                Taken::Dropped => {}
                Taken::Tripped { settled } => {
                    assert!(!settled, "it never was played");
                    tripped_at = Some(at);
                    break;
                }
                Taken::Played => panic!("packet {at} was played"),
                Taken::Unbridged => panic!("packet {at}: it has no bridge"),
            }
        }
        // By the loud packet that follows the bound, not by the quiet one
        // that happens to be at it.
        assert_eq!(tripped_at, Some(LIMIT));

        // A source that settles in the last moment plays.
        let mut intake = Intake::new(RATE, 2);
        intake.arm(HIGH, None);
        for _ in 0..LIMIT - SETTLE {
            assert_eq!(feed(&mut intake, 0.3).0, Taken::Dropped);
        }
        for _ in 0..SETTLE {
            assert_eq!(feed(&mut intake, HIGH).0, Taken::Dropped);
        }
        assert_eq!(feed(&mut intake, HIGH).0, Taken::Played);
    }

    #[test]
    fn at_the_bound_only_a_packet_beyond_the_gate_trips_a_source() {
        // The app at its own level for most of the half second, and at the
        // level of its sessions when the half second ends. What is at the
        // bound is the sound the source waits for: it must not trip it, and
        // one packet later the source has settled.
        for loud in [LIMIT - 4, LIMIT - 1] {
            let mut intake = Intake::new(RATE, 2);
            intake.arm(HIGH, None);
            for at in 0..loud {
                assert_eq!(feed(&mut intake, 0.3).0, Taken::Dropped, "packet {at}");
            }
            for at in 0..SETTLE {
                assert_eq!(feed(&mut intake, HIGH).0, Taken::Dropped, "{loud}: {at}");
            }
            assert_eq!(feed(&mut intake, HIGH).0, Taken::Played, "{loud}");
        }

        // Silence is taken as sound within the bounds is, to the frame: after
        // 490 ms of the app at its own level, 100 ms of either let the source
        // play, and less of either leaves it waiting.
        for quiet in [Some(HIGH), None] {
            let mut intake = Intake::new(RATE, 2);
            intake.arm(HIGH, None);
            for _ in 0..LIMIT - 1 {
                assert_eq!(feed(&mut intake, 0.3).0, Taken::Dropped);
            }
            for at in 0..SETTLE {
                match quiet {
                    Some(value) => assert_eq!(feed(&mut intake, value).0, Taken::Dropped),
                    None => assert!(!intake.pause(PACKET), "packet {at}"),
                }
            }
            assert_eq!(feed(&mut intake, HIGH).0, Taken::Played, "{quiet:?}");
        }

        // And after either, a packet beyond the gate trips the source: the
        // bound is behind it, so the wait does not begin anew.
        for quiet in [Some(HIGH), None] {
            let mut intake = Intake::new(RATE, 2);
            intake.arm(HIGH, None);
            for _ in 0..LIMIT - 2 {
                assert_eq!(feed(&mut intake, 0.3).0, Taken::Dropped);
            }
            for _ in 0..SETTLE - 1 {
                match quiet {
                    Some(value) => assert_eq!(feed(&mut intake, value).0, Taken::Dropped),
                    None => assert!(!intake.pause(PACKET)),
                }
            }
            assert_eq!(
                feed(&mut intake, 0.3).0,
                Taken::Tripped { settled: false },
                "{quiet:?}"
            );
            assert!(!intake.is_armed());
        }

        // However long the silence was: time alone trips nothing.
        let mut intake = Intake::new(RATE, 2);
        intake.arm(HIGH, None);
        feed(&mut intake, 0.3);
        assert!(!intake.pause(PACKET * (SETTLE - 1)));
        assert!(!intake.pause(PACKET * LIMIT * 20));
        assert!(intake.is_armed());
        assert_eq!(feed(&mut intake, HIGH).0, Taken::Played);
    }

    #[test]
    fn a_trip_says_whether_the_source_had_settled() {
        // Never played: half a second of the app at its own level.
        let mut intake = Intake::new(RATE, 2);
        intake.arm(HIGH, None);
        for _ in 0..LIMIT - 1 {
            assert_eq!(feed(&mut intake, 0.3).0, Taken::Dropped);
        }
        assert_eq!(feed(&mut intake, 0.3).0, Taken::Tripped { settled: false });

        // The wait is over with its last packet. What trips the source
        // after that trips one that was let through, also when nothing of
        // it was played yet.
        let mut intake = Intake::new(RATE, 2);
        intake.arm(HIGH, None);
        for _ in 0..SETTLE {
            assert_eq!(feed(&mut intake, HIGH).0, Taken::Dropped);
        }
        assert_eq!(feed(&mut intake, 0.3).0, Taken::Tripped { settled: true });

        // A source that played and is armed again waits again, and is told
        // as one that waits.
        let mut intake = playing(HIGH);
        intake.arm(HIGH, None);
        for _ in 0..LIMIT - 1 {
            assert_eq!(feed(&mut intake, 0.3).0, Taken::Dropped);
        }
        assert_eq!(feed(&mut intake, 0.3).0, Taken::Tripped { settled: false });
    }

    #[test]
    fn the_time_to_settle_begins_anew_with_every_arming() {
        let mut intake = Intake::new(RATE, 2);
        intake.arm(HIGH, None);
        for _ in 0..LIMIT - 1 {
            feed(&mut intake, 0.3);
        }
        // Armed again a moment before the bound, as after a session came.
        intake.arm(HIGH, None);
        for at in 0..LIMIT - 1 {
            assert_eq!(feed(&mut intake, 0.3).0, Taken::Dropped, "packet {at}");
        }
        assert_eq!(feed(&mut intake, 0.3).0, Taken::Tripped { settled: false });
    }

    #[test]
    fn the_wait_counts_captured_time_not_packets() {
        let frames = |count: usize| vec![HIGH; count * 2];
        let mut intake = Intake::new(RATE, 2);
        intake.arm(HIGH, None);
        // 4800 frames are 100 ms, in whatever pieces they come.
        for size in [1, 479, 900, 1000, 2400, 19] {
            assert_eq!(intake.take(&mut frames(size)), Taken::Dropped, "{size}");
        }
        // A packet that begins before the end is dropped whole.
        assert_eq!(intake.take(&mut frames(10)), Taken::Dropped);
        assert_eq!(intake.take(&mut frames(10)), Taken::Played);

        // Silence is time as well, and is not played before the end either.
        let mut intake = Intake::new(RATE, 2);
        intake.arm(HIGH, None);
        assert!(!intake.pause(4799));
        assert!(!intake.pause(1));
        assert!(intake.pause(PACKET));
        assert_eq!(feed(&mut intake, HIGH).0, Taken::Played);

        // At another rate it is as many milliseconds.
        let mut intake = Intake::new(8_000, 2);
        intake.arm(HIGH, None);
        assert_eq!(intake.take(&mut frames(799)), Taken::Dropped);
        assert_eq!(intake.take(&mut frames(1)), Taken::Dropped);
        assert_eq!(intake.take(&mut frames(1)), Taken::Played);
    }

    /// An intake for frames of `channels` samples that was armed at `level`
    /// and has settled and faded in.
    fn playing_wide(channels: usize, level: f32) -> Intake {
        let mut intake = Intake::new(RATE, channels);
        assert!(intake.arm(level, None));
        for at in 0..SETTLE + FADE / PACKET {
            let taken = intake.take(&mut vec![level; PACKET * channels]);
            assert_eq!(taken == Taken::Played, at >= SETTLE, "{channels} channels");
        }
        intake
    }

    #[test]
    fn the_wait_and_the_fade_count_frames_whatever_the_number_of_channels() {
        let settle = RATE as usize * SETTLE_MS as usize / 1000;
        for channels in [1, 2, 6, 8] {
            let mut intake = Intake::new(RATE, channels);
            intake.arm(HIGH, None);
            // As many frames as with two channels, not as many samples.
            let mut waited = vec![HIGH; (settle - 1) * channels];
            assert_eq!(intake.take(&mut waited), Taken::Dropped);
            assert_eq!(intake.take(&mut vec![HIGH; channels]), Taken::Dropped);

            let mut samples = vec![HIGH; (FADE + 10) * channels];
            assert_eq!(intake.take(&mut samples), Taken::Played);
            for (number, frame) in samples.chunks_exact(channels).enumerate() {
                // One step of the fade for each frame, the same in all of
                // its channels.
                let expected = (number + 1).min(FADE) as f32 / FADE as f32;
                for sample in frame {
                    assert!(
                        (sample - expected).abs() < 1e-4,
                        "{channels} channels, frame {number}: {sample}"
                    );
                    assert_eq!(*sample, frame[0]);
                }
            }
        }
    }

    #[test]
    fn every_channel_is_multiplied_alike_and_stays_where_it_is() {
        for channels in [1, 2, 6, 8] {
            let mut intake = playing_wide(channels, HIGH);
            // Sound in one channel only, in each of them in turn: it comes
            // out in that channel at one over the level, and the others stay
            // silent. Nothing is moved, folded or shared out.
            for only in 0..channels {
                let mut samples = vec![0.0; PACKET * channels];
                for frame in samples.chunks_exact_mut(channels) {
                    frame[only] = HIGH * 0.25;
                }
                assert_eq!(intake.take(&mut samples), Taken::Played);
                for frame in samples.chunks_exact(channels) {
                    for (at, sample) in frame.iter().enumerate() {
                        if at == only {
                            assert!(close(*sample, 0.25), "{only} of {channels}: {sample}");
                        } else {
                            assert_eq!(*sample, 0.0, "{at} of {channels}, sound in {only}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_sample_in_any_channel_trips_the_source() {
        for channels in [1, 2, 6, 8] {
            for at in 0..channels {
                for frame in [0, PACKET / 2, PACKET - 1] {
                    let mut intake = playing_wide(channels, HIGH);
                    let mut samples = vec![HIGH * 0.5; PACKET * channels];
                    samples[frame * channels + at] = -HIGH * 4.5;
                    let captured = samples.clone();
                    assert_eq!(
                        intake.take(&mut samples),
                        Taken::Tripped { settled: true },
                        "channel {at} of {channels}, frame {frame}"
                    );
                    // Nothing of the packet was multiplied, in any channel.
                    assert_eq!(samples, captured);
                    assert!(!intake.is_armed());
                }
            }
            // Just below the gate it passes, also in the last channel.
            let mut intake = playing_wide(channels, HIGH);
            let mut samples = vec![0.0; PACKET * channels];
            samples[PACKET * channels - 1] = HIGH * 3.9;
            assert_eq!(intake.take(&mut samples), Taken::Played);
            assert!(close(samples[PACKET * channels - 1], 3.9));
        }
    }

    #[test]
    fn a_source_comes_in_over_the_fade_and_then_plays_at_one_over_its_level() {
        let mut intake = Intake::new(RATE, 2);
        intake.arm(HIGH, None);
        for _ in 0..SETTLE {
            feed(&mut intake, HIGH);
        }
        let mut heard = Vec::new();
        for _ in 0..4 {
            let (taken, stereo) = feed(&mut intake, HIGH);
            assert_eq!(taken, Taken::Played);
            heard.extend(stereo);
        }
        // Left and right alike, from next to nothing, never down and never
        // more than a step of the fade at a time.
        let mut last = 0.0;
        for frame in heard.as_chunks::<2>().0 {
            assert_eq!(frame[0], frame[1]);
            assert!(
                frame[0] >= last && frame[0] - last <= 1.0 / FADE as f32 + 1e-6,
                "{last} then {frame:?}"
            );
            last = frame[0];
        }
        assert!(heard[0] > 0.0 && heard[0] < 0.01);
        assert!(heard[FADE - 2] < 0.6, "half way through the fade");
        // A sample at the level of the sessions is full scale again.
        assert!(close(heard[FADE * 2 - 1], 1.0));
        assert!(close(last, 1.0));
        // And what the app played quieter is quieter by as much.
        assert!(close(scale(&mut intake, HIGH * 0.25), 1.0 / HIGH));
        assert!(close(scale(&mut intake, -HIGH * 0.5), 1.0 / HIGH));

        // At the lowest level the factor is a million.
        let mut intake = playing(LOW);
        assert!(close(scale(&mut intake, LOW * 0.1), 1.0e6));
    }

    #[test]
    fn a_sample_louder_than_the_level_allows_trips_the_source() {
        let mut intake = playing(HIGH);
        // A session at a hundredth of full level, which somebody set in
        // another mixer: an ordinary sound is thousands of times too loud.
        let (taken, stereo) = feed(&mut intake, 0.01 * 0.3);
        assert_eq!(taken, Taken::Tripped { settled: true });
        // Nothing of the packet was multiplied.
        assert_eq!(stereo, packet(0.01 * 0.3));
        assert!(!intake.is_armed());

        // One sample is enough, wherever it is and whatever its sign.
        for at in [0, 1, PACKET, PACKET * 2 - 1] {
            for loud in [HIGH * 4.5, -HIGH * 4.5, 1.0, -1.0] {
                let mut intake = playing(HIGH);
                let mut stereo = packet(HIGH * 0.5);
                stereo[at] = loud;
                let before = stereo.clone();
                assert_eq!(
                    intake.take(&mut stereo),
                    Taken::Tripped { settled: true },
                    "{loud} at {at}"
                );
                assert_eq!(stereo, before);
            }
        }
    }

    #[test]
    fn the_gate_is_at_four_times_the_level() {
        assert_eq!(HEADROOM, 4.0);
        for level in [LOW, 1.37e-6, HIGH] {
            let at = level * HEADROOM;
            // Exactly at it passes, and so does everything below.
            for value in [at, -at, level, level * 3.999, 0.0, f32::MIN_POSITIVE] {
                let mut intake = playing(level);
                assert_eq!(
                    feed(&mut intake, value).0,
                    Taken::Played,
                    "{value} at {level}"
                );
            }
            // The next number above it does not.
            let above = f32::from_bits(at.to_bits() + 1);
            for value in [above, -above, level * 4.001] {
                let mut intake = playing(level);
                assert_eq!(
                    feed(&mut intake, value).0,
                    Taken::Tripped { settled: true },
                    "{value} at {level}"
                );
            }
        }
    }

    #[test]
    fn what_is_not_a_number_trips_the_source() {
        for wrong in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut intake = playing(HIGH);
            let mut stereo = packet(HIGH * 0.5);
            stereo[7] = wrong;
            assert_eq!(
                intake.take(&mut stereo),
                Taken::Tripped { settled: true },
                "{wrong}"
            );
            // The samples next to it were not played either.
            assert_eq!(stereo[6], HIGH * 0.5);
        }
    }

    #[test]
    fn a_tripped_source_stays_silent_until_it_is_armed_again() {
        let mut intake = playing(HIGH);
        assert_eq!(feed(&mut intake, 0.5).0, Taken::Tripped { settled: true });
        // Also when what follows would pass, and whatever it is told.
        for _ in 0..200 {
            assert_eq!(feed(&mut intake, HIGH * 0.5).0, Taken::Dropped);
        }
        assert!(!intake.pause(PACKET));
        assert!(intake.rekey(LOW));
        assert_eq!(feed(&mut intake, LOW * 0.5).0, Taken::Dropped);
        // It trips once: what is loud afterwards is only dropped.
        assert_eq!(feed(&mut intake, 0.5).0, Taken::Dropped);

        // Armed again, it settles again before it plays.
        assert!(intake.arm(HIGH, None));
        for _ in 0..SETTLE {
            assert_eq!(feed(&mut intake, HIGH * 0.5).0, Taken::Dropped);
        }
        assert_eq!(feed(&mut intake, HIGH * 0.5).0, Taken::Played);
        // And comes in from nothing.
        let mut intake = playing(HIGH);
        feed(&mut intake, 0.5);
        intake.arm(HIGH, None);
        for _ in 0..SETTLE {
            feed(&mut intake, HIGH);
        }
        let (_, stereo) = feed(&mut intake, HIGH);
        assert!(stereo[0] < 0.01);
    }

    #[test]
    fn arming_a_source_that_plays_starts_it_from_the_beginning() {
        let mut intake = playing(HIGH);
        assert!(intake.arm(LOW, None));
        // Nothing that is captured before the new level has settled.
        for _ in 0..SETTLE {
            assert_eq!(feed(&mut intake, HIGH).0, Taken::Dropped);
        }
        let (taken, stereo) = feed(&mut intake, LOW);
        assert_eq!(taken, Taken::Played);
        assert!(stereo[0] < 0.01);
    }

    #[test]
    fn a_disarmed_source_plays_nothing() {
        let mut intake = playing(HIGH);
        intake.disarm();
        assert!(!intake.is_armed());
        for value in [HIGH * 0.5, 0.5] {
            // Not played, and not tripped: nobody vouches for its level.
            assert_eq!(feed(&mut intake, value).0, Taken::Dropped);
        }
        assert!(!intake.pause(PACKET));
    }

    #[test]
    fn a_level_that_cannot_be_divided_by_arms_nothing() {
        let wrong = [
            0.0,
            -0.0,
            -1.0e-6,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            1.0e-45,
            f32::MAX,
        ];
        for level in wrong {
            let mut intake = Intake::new(RATE, 2);
            assert!(!intake.arm(level, None), "{level}");
            assert_eq!(feed(&mut intake, 1.0e-6).0, Taken::Dropped);

            // A source that plays is ended by it, whichever way it is told.
            let mut intake = playing(HIGH);
            assert!(!intake.arm(level, None), "{level}");
            assert_eq!(feed(&mut intake, HIGH).0, Taken::Dropped);
            let mut intake = playing(HIGH);
            assert!(!intake.rekey(level), "{level}");
            assert!(!intake.is_armed());
            assert_eq!(feed(&mut intake, HIGH).0, Taken::Dropped);
        }
    }

    #[test]
    fn whatever_the_level_nothing_leaves_louder_than_the_headroom() {
        // The gate and the factor come from the same level, so a sample that
        // passes is never more than the headroom after it was multiplied.
        for level in [
            f32::MIN_POSITIVE * 8.0,
            1.0e-30,
            LOW,
            HIGH,
            0.5,
            1.0e6,
            1.0e30,
        ] {
            let mut intake = Intake::new(RATE, 2);
            assert!(intake.arm(level, None), "{level}");
            for _ in 0..SETTLE {
                feed(&mut intake, 0.0);
            }
            for _ in 0..10 {
                let (taken, stereo) = feed(&mut intake, level * HEADROOM);
                assert_eq!(taken, Taken::Played, "{level}");
                assert!(
                    stereo
                        .iter()
                        .all(|sample| sample.abs() <= HEADROOM * 1.000_01),
                    "{level}"
                );
            }
        }
    }

    #[test]
    fn a_higher_level_counts_from_the_moment_it_is_told() {
        let mut intake = playing(LOW);
        assert!(close(scale(&mut intake, LOW * 0.5), 1.0 / LOW));
        // The sessions go from 0 % to 100 %: told first, written afterwards.
        assert!(intake.rekey(HIGH));
        // At once, and in one step: until Windows has followed, the sound is
        // half as loud as it should be, and never louder.
        let (taken, stereo) = feed(&mut intake, LOW * 0.5);
        assert_eq!(taken, Taken::Played);
        assert!(stereo.iter().all(|sample| close(*sample, LOW * 0.5 / HIGH)));
        // The gate is at the higher level too, so what is captured at it
        // passes although the lower one would have tripped.
        assert_eq!(feed(&mut intake, HIGH * 3.0).0, Taken::Played);
        // It stays there.
        for _ in 0..100 {
            assert!(close(scale(&mut intake, HIGH * 0.5), 1.0 / HIGH));
        }
    }

    #[test]
    fn a_lower_level_counts_only_when_it_has_settled() {
        let mut intake = playing(HIGH);
        // The sessions go from 100 % to 0 %.
        assert!(intake.rekey(LOW));
        // For 150 ms of captured time the higher level still counts, for the
        // factor and for the gate.
        assert_eq!(HOLD * PACKET, RATE as usize * HOLD_MS as usize / 1000);
        for at in 0..HOLD {
            assert!(
                close(scale(&mut intake, LOW * 0.5), 1.0 / HIGH),
                "packet {at}"
            );
        }
        // Then the factor rises to the new one, in steps and not at once.
        let (taken, stereo) = feed(&mut intake, LOW);
        assert_eq!(taken, Taken::Played);
        let mut last = LOW / HIGH;
        for sample in stereo.iter().step_by(2) {
            assert!(
                *sample >= last && sample - last <= 1.0 / FADE as f32 + 1e-6,
                "{last} then {sample}"
            );
            last = *sample;
        }
        assert!(close(last, 1.0), "it was half of the way: half of the fade");
        assert!(close(scale(&mut intake, LOW * 0.5), 1.0 / LOW));
        // And the gate is at the lower level again.
        assert_eq!(
            feed(&mut intake, HIGH * 3.0).0,
            Taken::Tripped { settled: true }
        );
    }

    #[test]
    fn the_time_of_a_change_of_the_level_passes_while_a_source_waits() {
        // Armed at 100 %, and told at once that its sessions go to 0 %. For
        // 150 ms the larger level counts. Meanwhile it waits, because what
        // arrives is the app as loud as it was, and plays nothing.
        let mut intake = Intake::new(RATE, 2);
        assert!(intake.arm(HIGH, None));
        assert!(intake.rekey(LOW));
        for at in 0..HOLD {
            assert_eq!(feed(&mut intake, 0.5).0, Taken::Dropped, "packet {at}");
        }
        // Those 150 ms have passed with the packets that were thrown away:
        // the gate is at the lower level now. Sound between the two bounds
        // is beyond it, begins the wait anew every time, and is never
        // played. With the gate still at the larger level it would be
        // within the bounds, and played after the wait at a level that
        // its sessions do not have.
        let between = LOW * HEADROOM * 1.5;
        assert!(between < HIGH * HEADROOM);
        for at in 0..2 * SETTLE {
            assert_eq!(feed(&mut intake, between).0, Taken::Dropped, "packet {at}");
        }
        // What is within the lower bound is played after the wait, at one
        // over the lower level.
        for _ in 0..SETTLE {
            assert_eq!(feed(&mut intake, LOW).0, Taken::Dropped);
        }
        for _ in 0..FADE / PACKET {
            assert_eq!(feed(&mut intake, LOW).0, Taken::Played);
        }
        assert!(close(scale(&mut intake, LOW * 0.5), 1.0 / LOW));
    }

    #[test]
    fn the_gate_stays_at_the_larger_level_while_a_change_settles() {
        let mut intake = playing(HIGH);
        intake.rekey(LOW);
        for _ in 0..HOLD - 1 {
            // Still captured at the old level, and as loud as that allows.
            assert_eq!(feed(&mut intake, HIGH * HEADROOM).0, Taken::Played);
        }
        // What is beyond the larger of the two trips at any time.
        let mut tripping = playing(HIGH);
        tripping.rekey(LOW);
        assert_eq!(
            feed(&mut tripping, HIGH * 4.5).0,
            Taken::Tripped { settled: true }
        );
    }

    #[test]
    fn the_largest_of_several_levels_counts_until_the_last_has_settled() {
        let mut intake = playing(1.5e-6);
        // A slider that is dragged: down, up beyond where it was, down again.
        intake.rekey(1.2e-6);
        assert!(close(scale(&mut intake, LOW), 1.0 / 1.5e-6));
        intake.rekey(1.8e-6);
        assert!(close(scale(&mut intake, LOW), 1.0 / 1.8e-6));
        intake.rekey(1.1e-6);
        // The hold begins anew with every change: 14 packets after the last
        // one the largest still counts, though the first is long past.
        for at in 0..HOLD - 1 {
            assert!(close(scale(&mut intake, LOW), 1.0 / 1.8e-6), "packet {at}");
        }
        feed(&mut intake, LOW);
        // Now the last one does, and none of those in between ever did.
        for _ in 0..FADE / PACKET {
            feed(&mut intake, LOW);
        }
        assert!(close(scale(&mut intake, LOW), 1.0 / 1.1e-6));
    }

    #[test]
    fn a_level_that_changes_while_the_source_settles_is_held_as_well() {
        let mut intake = Intake::new(RATE, 2);
        intake.arm(HIGH, None);
        for _ in 0..SETTLE - 1 {
            feed(&mut intake, HIGH);
        }
        // One packet before the end of the wait the level goes down.
        intake.rekey(LOW);
        assert_eq!(feed(&mut intake, HIGH).0, Taken::Dropped);
        // The source plays, but for 150 ms after the change at the larger
        // level: 14 packets are left of them. It comes in towards one over
        // the larger level, and not a sample beyond it.
        for _ in 0..FADE / PACKET {
            let (taken, stereo) = feed(&mut intake, LOW);
            assert_eq!(taken, Taken::Played);
            assert!(stereo.iter().all(|sample| *sample <= LOW / HIGH * 1.00001));
        }
        // And stays exactly there for the whole of the hold.
        for at in FADE / PACKET..HOLD - 1 {
            assert!(close(scale(&mut intake, LOW), 1.0 / HIGH), "packet {at}");
        }
        // Only then it goes on to one over the level it was told last.
        for _ in 0..FADE / PACKET + 1 {
            feed(&mut intake, LOW);
        }
        assert!(close(scale(&mut intake, LOW), 1.0 / LOW));
    }

    #[test]
    fn silence_is_time_for_a_change_of_the_level_too() {
        let mut intake = playing(HIGH);
        intake.rekey(LOW);
        // The app pauses: silence arrives, and is played as silence.
        assert!(intake.pause(PACKET * (HOLD - 1)));
        assert!(close(scale(&mut intake, LOW), 1.0 / HIGH));
        for _ in 0..FADE / PACKET {
            feed(&mut intake, LOW);
        }
        assert!(close(scale(&mut intake, LOW), 1.0 / LOW));
    }

    #[test]
    fn half_a_frame_at_the_end_does_not_get_in_the_way() {
        let mut intake = playing(HIGH);
        let mut odd = vec![HIGH; 7];
        assert_eq!(intake.take(&mut odd), Taken::Played);
        assert!(close(odd[5], 1.0));
        assert_eq!(intake.take(&mut []), Taken::Played);
        // The half frame is looked at by the gate all the same.
        let mut odd = vec![HIGH; 7];
        odd[6] = 1.0;
        assert_eq!(intake.take(&mut odd), Taken::Tripped { settled: true });
    }

    /// The level the sessions had before they were written, in most of the
    /// tests of the bridge, and the frames of [`ARRIVAL_US`], of
    /// [`BLEND_US`] and of [`BRIDGE_FADE_MS`].
    const FROM: f32 = 0.5;
    const ARRIVAL: usize = 96;
    const BLEND: usize = 48;
    const BRIDGE_FADE: usize = 240;

    /// An intake that was armed at [`HIGH`] and told that the sessions were
    /// at [`FROM`] before, and has come in on packets of `value`.
    fn bridging(value: f32) -> Intake {
        let mut intake = Intake::new(RATE, 2);
        assert!(intake.arm(HIGH, Some(FROM)));
        for _ in 0..BRIDGE_FADE.div_ceil(PACKET) {
            assert_eq!(feed(&mut intake, value).0, Taken::Played);
        }
        assert!(intake.bridges());
        intake
    }

    /// The left channel of a stereo packet, which has to be like the right.
    fn left(stereo: &[f32]) -> Vec<f32> {
        let frames = stereo.as_chunks::<2>().0.iter();
        frames
            .map(|frame| {
                assert_eq!(frame[0].to_bits(), frame[1].to_bits());
                frame[0]
            })
            .collect()
    }

    #[test]
    fn sound_at_the_level_before_is_played_at_one_over_that_level() {
        assert_eq!(ARRIVAL, RATE as usize * ARRIVAL_US as usize / 1_000_000);
        assert_eq!(BLEND, RATE as usize * BLEND_US as usize / 1_000_000);
        let mut intake = Intake::new(RATE, 2);
        assert!(intake.arm(HIGH, Some(FROM)));
        assert!(intake.bridges());
        // The app plays 0.6 of full scale and its sessions were at a half,
        // so 0.3 arrives. It comes in over a fade, in steps.
        let (taken, stereo) = feed(&mut intake, 0.3);
        assert_eq!(taken, Taken::Played);
        let heard = left(&stereo);
        let mut last = 0.0;
        for sample in &heard {
            assert!(
                *sample >= last && sample - last <= 0.6 / BRIDGE_FADE as f32 + 1e-6,
                "{last} then {sample}"
            );
            last = *sample;
        }
        assert!(heard[0] > 0.0 && heard[0] < 0.003);
        assert!(close(last, 0.6));
        // And stays at one over the level before, a factor of two: one over
        // the level it was armed at would be half a million.
        for value in [0.3, -0.05, 1.0e-4, 0.3] {
            assert!(close(scale(&mut intake, value), 1.0 / FROM), "{value}");
        }
        for _ in 0..20 {
            assert!(close(scale(&mut intake, 0.3), 1.0 / FROM));
        }
        assert!(intake.bridges());

        // From full level the factor is one, whatever the level of the
        // source, and from the lowest level a bridge is given for, two.
        for (from, level) in [(1.0, LOW), (1.0, HIGH), (crate::MIN_FROM, HIGH)] {
            let mut intake = Intake::new(RATE, 2);
            assert!(intake.arm(level, Some(from)));
            for _ in 0..FADE / PACKET {
                feed(&mut intake, 0.04);
            }
            assert!(close(scale(&mut intake, 0.04), 1.0 / from), "{from}");
        }
    }

    #[test]
    fn a_bridged_source_comes_in_over_five_milliseconds_and_any_other_over_twenty() {
        assert_eq!(BRIDGE_FADE, RATE as usize * BRIDGE_FADE_MS as usize / 1000);
        assert_eq!(FADE, RATE as usize * FADE_MS as usize / 1000);
        assert_eq!((BRIDGE_FADE_MS, FADE_MS), (5, 20));
        // The frame with which a constant sound is first as loud as it
        // stays, counted from the first that is played.
        let full = |heard: &[f32], steady: f32| {
            let first = heard.iter().position(|sample| close(*sample, steady));
            let first = first.expect("it gets there");
            assert!(heard[..first].iter().all(|sample| *sample < steady));
            assert!(heard[first..].iter().all(|sample| close(*sample, steady)));
            first + 1
        };

        // With the app at the level before: 5 ms, to the frame.
        let mut intake = Intake::new(RATE, 2);
        assert!(intake.arm(HIGH, Some(FROM)));
        let mut heard = Vec::new();
        for _ in 0..4 {
            let (taken, stereo) = feed(&mut intake, 0.3);
            assert_eq!(taken, Taken::Played);
            heard.extend(left(&stereo));
        }
        assert!(close(heard[BRIDGE_FADE / 2 - 1], 0.3), "half way: half");
        assert_eq!(full(&heard, 0.6), BRIDGE_FADE);

        // At its own level, after the wait: 20 ms, as before.
        let mut intake = Intake::new(RATE, 2);
        assert!(intake.arm(HIGH, None));
        for _ in 0..SETTLE {
            assert_eq!(feed(&mut intake, 0.6 * HIGH).0, Taken::Dropped);
        }
        let mut heard = Vec::new();
        for _ in 0..4 {
            let (taken, stereo) = feed(&mut intake, 0.6 * HIGH);
            assert_eq!(taken, Taken::Played);
            heard.extend(left(&stereo));
        }
        assert!(close(heard[FADE / 2 - 1], 0.3), "half way: half");
        assert_eq!(full(&heard, 0.6), FADE);

        // And so does a source that was told a level before, once that
        // sound has ended and the wait has passed without the level being
        // seen to arrive: from the factor of the level before, which is
        // next to nothing from where one over the level is.
        let mut intake = bridging(0.3);
        for _ in 0..SETTLE {
            assert_eq!(feed(&mut intake, 0.0).0, Taken::Played);
        }
        assert!(!intake.bridges());
        let mut heard = Vec::new();
        for _ in 0..4 {
            let (taken, stereo) = feed(&mut intake, 0.6 * HIGH);
            assert_eq!(taken, Taken::Played);
            heard.extend(left(&stereo));
        }
        assert!(heard[0] < 0.001);
        assert_eq!(full(&heard, 0.6), FADE);
    }

    #[test]
    fn where_the_level_arrives_in_a_packet_the_source_goes_over_to_one_over_it() {
        let mut intake = bridging(0.3);
        // The app goes on playing 0.6 of full scale. From frame 100 of this
        // packet it arrives at the level of the source.
        let (arrived, at) = (0.6 * HIGH, 100);
        let mut stereo = packet(0.3);
        stereo[at * 2..].fill(arrived);
        assert_eq!(intake.take(&mut stereo), Taken::Played);
        let heard = left(&stereo);
        // Up to there it is the level before.
        assert!(heard[..at].iter().all(|sample| close(*sample, 0.6)));
        // The packet was looked at whole before any of it was multiplied,
        // so the run that shows the level is played at one over it from
        // its first frame. No frame of it is left at one over the level
        // before, which would be next to nothing: a hole.
        let hole = arrived / FROM;
        assert!(heard[at..].iter().all(|sample| *sample > hole * 1000.0));
        // The factor rises to one over the level within a millisecond, in
        // steps, and nothing is louder than the app was.
        let mut last = 0.0;
        for sample in &heard[at..at + BLEND] {
            assert!(
                *sample > last && *sample <= 0.6 * 1.000_01,
                "{last} then {sample}"
            );
            assert!(sample - last <= 0.6 / BLEND as f32 * 1.01);
            last = *sample;
        }
        let after = &heard[at + BLEND - 1..];
        assert!(after.iter().all(|sample| close(*sample, 0.6)));
        assert!(heard.iter().all(|sample| *sample <= 0.6 * 1.000_01));

        // From here on what is within the bounds is played at one over the
        // level at once, without a further wait.
        assert!(!intake.bridges());
        let (taken, stereo) = feed(&mut intake, arrived * 0.5);
        assert_eq!(taken, Taken::Played);
        assert!(stereo.iter().all(|sample| close(*sample, 0.3)));
    }

    #[test]
    fn across_the_arrival_the_app_is_as_loud_as_it_was() {
        for (from, level) in [(1.0, HIGH), (FROM, LOW), (crate::MIN_FROM, 1.5e-6)] {
            // A steady 0.2 of full scale, as it arrives at either level.
            let (before, after) = (0.2 * from, 0.2 * level);
            let mut intake = Intake::new(RATE, 2);
            assert!(intake.arm(level, Some(from)));
            for _ in 0..FADE / PACKET {
                feed(&mut intake, before);
            }
            let (_, stereo) = feed(&mut intake, before);
            assert!(stereo.iter().all(|sample| close(*sample, 0.2)), "{from}");

            let (taken, stereo) = feed(&mut intake, after);
            assert_eq!(taken, Taken::Played);
            let heard = left(&stereo);
            // Over a millisecond, from the first frame at the level, and
            // never louder than it was.
            assert!(heard[0] > 0.2 / BLEND as f32 * 0.99, "{from}: no hole");
            assert!(heard.is_sorted(), "{from}");
            assert!(heard.iter().all(|sample| *sample <= 0.2 * 1.000_01));
            // Then as loud as before, to the sample.
            let rest = &heard[BLEND - 1..];
            assert!(rest.iter().all(|sample| close(*sample, 0.2)), "{from}");
            let (_, stereo) = feed(&mut intake, after);
            assert!(stereo.iter().all(|sample| close(*sample, 0.2)), "{from}");
        }
    }

    #[test]
    fn a_tone_goes_on_across_the_arrival_at_the_amplitude_it_had() {
        // 1 kHz at 0.2 of full scale, which passes through zero 20 times
        // in a packet.
        // The level arrives 100 frames into the fourth packet.
        let arrival = 3 * PACKET + 100;
        let captured = |frame: usize| 0.2 * if frame < arrival { FROM } else { HIGH };
        let mut intake = Intake::new(RATE, 2);
        assert!(intake.arm(HIGH, Some(FROM)));
        let mut heard = Vec::new();
        for packet in 0..6 {
            let mut stereo = tone(packet * PACKET, &captured);
            assert_eq!(intake.take(&mut stereo), Taken::Played, "packet {packet}");
            heard.extend(left(&stereo));
        }
        assert!(!intake.bridges());
        let played = left(&tone(0, &|_| 0.2));
        let played = |frame: usize| played[frame % PACKET];
        for (frame, sample) in heard.iter().enumerate().skip(FADE) {
            if (arrival..arrival + BLEND).contains(&frame) {
                // The millisecond over which the factors are blended: no
                // frame of it is a hole, and none is beyond the tone.
                let share = (frame - arrival + 1) as f32 / BLEND as f32;
                let (least, most) = (played(frame).abs() * share, played(frame).abs());
                assert!(
                    sample.abs() >= least * 0.99 && sample.abs() <= most + 1.0e-6,
                    "frame {frame}: {sample}"
                );
            } else {
                // The same tone on both sides, in amplitude and in phase.
                assert!((sample - played(frame)).abs() < 1.0e-5, "frame {frame}");
            }
        }
    }

    #[test]
    fn a_run_may_reach_its_length_in_a_later_packet() {
        let mut intake = bridging(0.3);
        let arrived = 0.6 * HIGH;
        // The level arrives 40 frames before the end of a packet.
        let mut stereo = packet(0.3);
        stereo[(PACKET - 40) * 2..].fill(arrived);
        assert_eq!(intake.take(&mut stereo), Taken::Played);
        let heard = left(&stereo);
        assert!(close(heard[PACKET - 41], 0.6));
        assert!(
            heard[PACKET - 40..]
                .iter()
                .all(|s| close(*s, arrived / FROM))
        );
        assert!(intake.bridges());
        // 20 frames more are not two milliseconds either.
        let mut some = vec![arrived; 20 * 2];
        assert_eq!(intake.take(&mut some), Taken::Played);
        assert!(some.iter().all(|sample| close(*sample, arrived / FROM)));
        assert!(intake.bridges());
        // The run is complete 36 frames into the next packet. What was
        // played of it stays the hole it is, 60 frames, and nothing is
        // added to it: this packet is at one over the level from its first
        // frame, over the blend.
        assert_eq!(ARRIVAL - 60, 36);
        let (taken, stereo) = feed(&mut intake, arrived);
        assert_eq!(taken, Taken::Played);
        let heard = left(&stereo);
        assert!(heard[0] > arrived / FROM * 1000.0);
        assert!(heard.is_sorted());
        assert!(heard[BLEND - 1..].iter().all(|s| close(*s, 0.6)));
        assert!(!intake.bridges());
    }

    #[test]
    fn a_run_may_reach_its_length_in_a_pause() {
        let mut intake = bridging(0.3);
        let arrived = 0.6 * HIGH;
        // A millisecond of the app at the level of the source, and then it
        // pauses.
        let mut stereo = packet(0.3);
        stereo[(PACKET - 48) * 2..].fill(arrived);
        assert_eq!(intake.take(&mut stereo), Taken::Played);
        assert!(intake.bridges());
        assert!(intake.pause(PACKET), "played as silence");
        assert!(!intake.bridges());
        // What follows the pause comes back within a millisecond, at one
        // over the level.
        let (taken, stereo) = feed(&mut intake, arrived);
        assert_eq!(taken, Taken::Played);
        let heard = left(&stereo);
        assert!(heard[0] < 0.6 * 0.05);
        assert!(heard[BLEND - 1..].iter().all(|sample| close(*sample, 0.6)));
        // The pause and that packet are 20 ms of the wait, and with the
        // rest of it the source has settled.
        for _ in 0..SETTLE - 2 {
            assert!(close(scale(&mut intake, arrived), 1.0 / HIGH));
        }
        assert_eq!(feed(&mut intake, 0.3).0, Taken::Tripped { settled: true });

        // Before that, what is loud is the level before again, as after
        // any other arrival.
        let mut intake = bridging(0.3);
        let mut stereo = packet(0.3);
        stereo[(PACKET - 48) * 2..].fill(arrived);
        assert_eq!(intake.take(&mut stereo), Taken::Played);
        assert!(intake.pause(PACKET) && !intake.bridges());
        assert!(intake.pause(PACKET * 3), "and silence is played meanwhile");
        assert!(close(scale(&mut intake, 0.3), 1.0 / FROM));
        assert!(intake.bridges());
    }

    /// A packet in which the app is at the level before for `at` frames and
    /// at the level of the source from there, playing 0.6 of full scale.
    fn stepping(at: usize) -> Vec<f32> {
        let mut stereo = packet(0.6 * FROM);
        stereo[at * 2..].fill(0.6 * HIGH);
        stereo
    }

    #[test]
    fn sound_at_the_level_before_that_returns_is_played_as_that_and_trips_nothing() {
        let mut intake = bridging(0.3);
        // The app stops hard into a floor that is where its level would
        // be. That is taken for the level, and played at one over it.
        let floor = 0.6 * HIGH;
        let (taken, stereo) = feed(&mut intake, floor);
        assert_eq!(taken, Taken::Played);
        assert!(close(stereo[PACKET * 2 - 1], floor / HIGH));
        assert!(!intake.bridges());
        // It was the app at the level before all the time, and that goes
        // on. Nothing trips: the packets are played at one over the level
        // before, from their first sample, as they were before the floor.
        for at in 0..3 {
            let (taken, stereo) = feed(&mut intake, 0.3);
            assert_eq!(taken, Taken::Played, "packet {at}");
            let all = stereo.iter().all(|sample| close(*sample, 0.6));
            assert!(all, "packet {at}");
            assert!(intake.is_armed() && intake.bridges(), "packet {at}");
        }

        // The level, when it does arrive, is found as it would have been
        // without all that.
        let mut stereo = stepping(100);
        assert_eq!(intake.take(&mut stereo), Taken::Played);
        let heard = left(&stereo);
        assert!(heard[..100].iter().all(|sample| close(*sample, 0.6)));
        assert!(heard[100] < 0.6 * 0.05 && heard[100..].is_sorted());
        assert!(heard[100 + BLEND - 1..].iter().all(|s| close(*s, 0.6)));
        assert!(!intake.bridges());
        assert!(close(scale(&mut intake, floor), 1.0 / HIGH));

        // Also in the very packet in which the sound comes back.
        let mut intake = bridging(0.3);
        assert_eq!(feed(&mut intake, floor).0, Taken::Played);
        assert!(close(scale(&mut intake, floor), 1.0 / HIGH));
        let mut stereo = stepping(100);
        assert_eq!(intake.take(&mut stereo), Taken::Played);
        let heard = left(&stereo);
        assert!(heard[..100].iter().all(|sample| close(*sample, 0.6)));
        assert!(heard[100 + BLEND - 1..].iter().all(|s| close(*s, 0.6)));
        assert!(!intake.bridges());

        // A packet of it that also holds sound within the bounds is the
        // level before as a whole, when no run in it shows the level: 95
        // frames do not.
        let mut intake = bridging(0.3);
        assert_eq!(feed(&mut intake, floor).0, Taken::Played);
        let mut stereo = stepping(PACKET - (ARRIVAL - 1));
        stereo[..40].fill(floor);
        let before = stereo.clone();
        assert_eq!(intake.take(&mut stereo), Taken::Played);
        let same = |(out, was): (&f32, &f32)| close(*out, was / FROM);
        assert!(stereo.iter().zip(&before).all(same));
        assert!(intake.bridges());
    }

    #[test]
    fn a_blend_that_was_cut_short_is_not_taken_up_after_the_wait() {
        let mut intake = bridging(0.3);
        let arrived = 0.6 * HIGH;
        // The run is complete with the first of ten frames, and the factor
        // has not got far when the level before is back.
        let mut stereo = stepping(PACKET - (ARRIVAL - 1));
        assert_eq!(intake.take(&mut stereo), Taken::Played);
        assert!(intake.bridges());
        let mut few = vec![arrived; 10 * 2];
        assert_eq!(intake.take(&mut few), Taken::Played);
        assert!(!intake.bridges());
        assert!(few[19] > 0.6 * 0.15 && few[19] < 0.6 * 0.25);
        assert!(close(scale(&mut intake, 0.3), 1.0 / FROM));
        // Then the app pauses for the whole wait, and is at the level after
        // it. That comes in over the fade of a source that has waited, not
        // over the millisecond of a level that was seen to arrive.
        for _ in 0..SETTLE {
            assert_eq!(feed(&mut intake, 0.0).0, Taken::Played);
        }
        let (taken, stereo) = feed(&mut intake, arrived);
        assert_eq!(taken, Taken::Played);
        let heard = left(&stereo);
        assert!(heard[BLEND * 2] < 0.6 * 0.15, "{}", heard[BLEND * 2]);
        assert!(close(heard[PACKET - 1], 0.3), "half of the fade: half");
    }

    #[test]
    fn a_source_has_settled_only_after_the_whole_wait_within_the_bounds() {
        let (arrived, loud) = (0.6 * HIGH, 0.3);
        // Where the level was seen to arrive, the packet with the last of
        // the level before in it begins the wait, as it does for a source
        // without a bridge. One packet less than the wait within the
        // bounds after it, and what is loud is the level before.
        let mut intake = bridging(loud);
        assert_eq!(intake.take(&mut stepping(100)), Taken::Played);
        for _ in 0..SETTLE - 1 {
            assert!(close(scale(&mut intake, arrived), 1.0 / HIGH));
        }
        assert!(close(scale(&mut intake, loud), 1.0 / FROM));
        assert!(intake.bridges());

        // The whole wait, and the source has settled: what is loud now
        // trips it, and says so.
        let mut intake = bridging(loud);
        assert_eq!(intake.take(&mut stepping(100)), Taken::Played);
        for _ in 0..SETTLE {
            assert!(close(scale(&mut intake, arrived), 1.0 / HIGH));
        }
        assert!(!intake.bridges());
        let (taken, stereo) = feed(&mut intake, loud);
        assert_eq!(taken, Taken::Tripped { settled: true });
        assert_eq!(stereo, packet(loud), "nothing of it was multiplied");
        assert!(!intake.is_armed());

        // Silence counts as it does for the wait, however it comes, and is
        // played meanwhile.
        for flagged in [false, true] {
            let mut intake = bridging(loud);
            assert_eq!(intake.take(&mut stepping(100)), Taken::Played);
            assert!(close(scale(&mut intake, arrived), 1.0 / HIGH));
            for _ in 0..SETTLE - 2 {
                if flagged {
                    assert!(intake.pause(PACKET));
                } else {
                    assert_eq!(feed(&mut intake, 0.0).0, Taken::Played);
                }
            }
            assert!(close(scale(&mut intake, arrived), 1.0 / HIGH), "{flagged}");
            let (taken, _) = feed(&mut intake, loud);
            assert_eq!(taken, Taken::Tripped { settled: true }, "{flagged}");
        }

        // The wait begins anew with every packet beyond the bounds: eight
        // packets within them, twice, are not ten in a row.
        let mut intake = bridging(loud);
        for _ in 0..2 {
            assert_eq!(intake.take(&mut stepping(100)), Taken::Played);
            for _ in 0..SETTLE - 2 {
                assert!(close(scale(&mut intake, arrived), 1.0 / HIGH));
            }
        }
        assert!(close(scale(&mut intake, loud), 1.0 / FROM));
    }

    #[test]
    fn a_source_that_goes_back_and_forth_is_tripped_at_the_bound() {
        // The level is seen to arrive every 30 ms, and the level before is
        // back 20 ms later, so the source never has the wait within the
        // bounds. Everything is played until half a second has passed.
        let mut intake = Intake::new(RATE, 2);
        assert!(intake.arm(HIGH, Some(FROM)));
        let mut tripped_at = None;
        let mut at_the_level = 0;
        for at in 0..LIMIT + 10 {
            let mut stereo = match at % 3 {
                0 => stepping(100),
                1 => packet(0.6 * HIGH),
                _ => packet(0.3),
            };
            match intake.take(&mut stereo) {
                Taken::Played => {
                    let factor =
                        stereo[PACKET * 2 - 1] / if at % 3 == 2 { 0.3 } else { 0.6 * HIGH };
                    let expected = if at % 3 == 2 { 1.0 / FROM } else { 1.0 / HIGH };
                    assert!(close(factor, expected), "packet {at}: {factor}");
                    at_the_level += usize::from(at % 3 != 2);
                }
                Taken::Tripped { settled } => {
                    // By the first packet beyond the bounds that ends at
                    // the bound or later, though it found the source
                    // playing at its level: it had not settled.
                    assert!(!settled);
                    assert_eq!(stereo, packet(0.3), "nothing of it was multiplied");
                    tripped_at = Some(at);
                    break;
                }
                other => panic!("packet {at}: {other:?}"),
            }
        }
        assert_eq!(tripped_at, Some(LIMIT));
        assert_eq!(at_the_level, 34);
        assert!(!intake.is_armed());
    }

    #[test]
    fn nothing_beyond_the_bounds_is_multiplied_with_one_over_the_level() {
        // Whatever is in the packets after the level was seen to arrive,
        // and wherever in them: sound at the level before, at the level of
        // the source, and silence, in pieces of any length.
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        let mut next = |below: usize| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as usize % below
        };
        let bound = HIGH * HEADROOM;
        // The level before is 0.3 of full scale at a half wherever it is
        // there, so this is the loudest that anything may be played as
        // between an arrival and the end of the wait. Sound that is within
        // the bounds and four times as loud as the level makes the app is
        // there to run into it.
        let most = ARRIVAL_ABOVE * 0.3 / FROM;
        let louder = 2.4 * HIGH;
        let mut intake = Intake::new(RATE, 2);
        // What was played at one over the level, what of the level before
        // was played right after that, and the trips.
        let (mut at_the_level, mut returns, mut trips) = (0_usize, 0_usize, 0_usize);
        // What was held back, the bridges that what is no number ended,
        // and the packets with half a frame at their end.
        let (mut held_back, mut unbridged, mut halves) = (0_usize, 0_usize, 0_usize);
        let mut quiet = 0;
        // Frames within the bounds in a row, since the arming or since the
        // last packet beyond them: the wait as the intake counts it.
        let mut within = 0;
        for round in 0..6000 {
            if round % 30 == 0 {
                // Before the bound of half a second, every time. With much
                // of the level before in what follows, or with little, so
                // that some of these sources get through their wait.
                assert!(intake.arm(HIGH, Some(FROM)));
                (quiet, within) = (next(3) * 20, 0);
            }
            if next(7) == 0 {
                let frames = next(200) + 1;
                intake.pause(frames);
                within += frames;
                continue;
            }
            let mut stereo = Vec::with_capacity(PACKET * 2 + 1);
            while stereo.len() < PACKET * 2 {
                let value = match next(4 + quiet) {
                    0 => 0.3,
                    1 => 0.0,
                    _ if next(6) == 0 => louder,
                    _ => 0.6 * HIGH,
                };
                let frames = (next(300) + 1).min(PACKET - stereo.len() / 2);
                stereo.extend(std::iter::repeat_n(value, frames * 2));
            }
            if next(5) == 0 {
                // Half a frame at the end, of any of the kinds.
                stereo.push([0.3, 0.0, louder, 0.6 * HIGH][next(4)]);
                halves += 1;
            }
            if next(40) == 0 {
                let at = next(stereo.len());
                stereo[at] = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY][next(3)];
            }
            let captured = stereo.clone();
            let frames = captured.len() / 2;
            let wrong = captured.iter().any(|sample| !sample.is_finite());
            let loud = captured.iter().any(|sample| sample.abs() > bound);
            let was_at_the_level = intake.is_armed() && !intake.bridges();
            let waiting = within < SETTLE * PACKET;
            match intake.take(&mut stereo) {
                Taken::Played => {}
                Taken::Tripped { settled } => {
                    assert!(settled && !waiting, "round {round}");
                    assert!(wrong || loud, "round {round}");
                    assert!(intake.arm(HIGH, Some(FROM)));
                    (trips, within) = (trips + 1, 0);
                    continue;
                }
                Taken::Unbridged => {
                    // Nothing else ends a bridge here: 0.3 is sound that an
                    // app can make at the level before. And nothing of
                    // such a packet was multiplied.
                    assert!(wrong && waiting, "round {round}");
                    let same = |(out, was): (&f32, &f32)| out.to_bits() == was.to_bits();
                    assert!(stereo.iter().zip(&captured).all(same), "round {round}");
                    assert!(intake.arm(HIGH, Some(FROM)));
                    (unbridged, within) = (unbridged + 1, 0);
                    continue;
                }
                other => panic!("round {round}: {other:?}"),
            }
            assert!(!wrong, "round {round}: what is no number was played");
            assert!(waiting || !loud, "round {round}");
            within = if loud { 0 } else { within + frames };
            returns += usize::from(was_at_the_level && loud);
            for (index, (out, was)) in stereo.iter().zip(&captured).enumerate() {
                if index == frames * 2 {
                    // Half a frame is no frame, and is not multiplied.
                    assert_eq!(out, was, "round {round}");
                } else if was.abs() > bound {
                    // The level before, and never more than one over it.
                    assert!(out.abs() <= was.abs() / FROM * 1.000_01, "round {round}");
                } else if *was != 0.0 {
                    assert!(out.abs() <= was.abs() / HIGH * 1.000_01, "round {round}");
                    at_the_level += usize::from(out.abs() > was.abs() / HIGH * 0.5);
                    if waiting {
                        // Until the wait is over, also the packet that
                        // ends it, and whatever the packet holds.
                        assert!(out.abs() <= most * 1.000_01, "round {round}: {out}");
                        held_back += usize::from(*was == louder && close(*out, most));
                    }
                }
            }
        }
        // All of it happened, and often.
        assert!(at_the_level > 100_000, "{at_the_level} samples");
        assert!(
            returns > 300 && trips > 3,
            "{returns} returns, {trips} trips"
        );
        assert!(
            held_back > 1000 && unbridged > 10 && halves > 300,
            "{held_back} held back, {unbridged} bridges ended, {halves} half frames"
        );
    }

    #[test]
    fn what_is_remembered_of_the_level_before_is_forgotten_after_the_level_arrived_too() {
        // Loud sound at the level before, and the level arrives. For 50 ms
        // the source plays at it, sound or silence. Then the app is heard
        // at the level before once more, 74 dB quieter than it was, and
        // then a run within the bounds.
        let (loud, soft) = (0.5, 1.0e-4);
        for silence in [false, true] {
            // A run where the quiet sound predicts the level is the level,
            // though the loud sound would put it 74 dB higher. And one
            // where the loud sound predicts it is not: it is 3000 times
            // what was played last.
            for (run, fits) in [(soft, true), (0.3, false)] {
                let mut intake = Intake::new(RATE, 2);
                assert!(intake.arm(HIGH, Some(1.0)));
                for _ in 0..3 {
                    feed(&mut intake, loud);
                }
                assert_eq!(feed(&mut intake, loud * HIGH).0, Taken::Played);
                assert!(!intake.bridges());
                for _ in 0..5 {
                    if silence {
                        assert!(intake.pause(PACKET));
                    } else {
                        assert_eq!(feed(&mut intake, loud * HIGH).0, Taken::Played);
                    }
                }
                assert!(close(scale(&mut intake, soft), 1.0));
                assert!(intake.bridges());
                assert_eq!(feed(&mut intake, run * HIGH).0, Taken::Played);
                assert_eq!(intake.bridges(), !fits, "{silence}, {run}");
            }
        }
    }

    #[test]
    fn a_pause_lets_the_time_pass_for_what_is_remembered_of_the_level_before() {
        // Loud sound at the level before, a pause of `pause` frames, one
        // frame of sound that is 74 dB quieter, and a run that is where
        // the loud sound predicts the level. Whether that run is taken for
        // the level says whether the loud sound is still remembered.
        let remembered = |pauses: &[usize]| {
            let mut intake = Intake::new(RATE, 2);
            assert!(intake.arm(HIGH, Some(1.0)));
            for _ in 0..3 {
                feed(&mut intake, 0.5);
            }
            for pause in pauses {
                assert!(intake.pause(*pause));
            }
            let mut stereo = packet(0.25 * HIGH);
            stereo[..2].fill(1.0e-4);
            assert_eq!(intake.take(&mut stereo), Taken::Played);
            !intake.bridges()
        };
        // The last loud frame is the last of its part of 5 ms, and is
        // remembered for nine parts more: 45 ms, to the frame. The frames
        // of a run pass for it as well, in the pause as in the packet.
        let part = RATE as usize * LATELY_MS as usize / 1000 / LATELY_PARTS;
        let kept = part * (LATELY_PARTS - 1) - ARRIVAL;
        assert_eq!(kept, 2064);
        assert!(remembered(&[]) && remembered(&[kept - 1]));
        assert!(!remembered(&[kept]) && !remembered(&[kept + 1000]));
        // In however many pieces the pause comes.
        assert!(remembered(&[1000, kept - 1001]) && !remembered(&[1000, kept - 1000]));
        assert!(remembered(&[1; 90]) && !remembered(&[40, 40, 40, kept - 120]));
    }

    #[test]
    fn a_bridge_counts_frames_on_eight_channels_at_96_khz_as_well() {
        const WIDE: usize = 8;
        // 10 ms, and what 2 ms, 1 ms and 5 ms are at this rate.
        let (rate, frames) = (96_000, 960);
        let (arrival, blend, fade) = (192, 96, 480);
        // Sound in the last channel only, which is none of the front ones.
        let wide = |pieces: &[(f32, usize)]| -> Vec<f32> {
            let mut samples = Vec::new();
            for (value, count) in pieces {
                for _ in 0..*count {
                    samples.extend([0.0; WIDE - 1]);
                    samples.push(*value);
                }
            }
            samples
        };
        let last = |samples: &[f32]| -> Vec<f32> {
            let rear = samples.iter().skip(WIDE - 1).step_by(WIDE);
            rear.copied().collect()
        };
        let armed = || {
            let mut intake = Intake::new(rate, WIDE);
            assert!(intake.arm(HIGH, Some(FROM)));
            intake
        };

        // The level before comes in over 5 ms.
        let mut intake = armed();
        let mut samples = wide(&[(0.3, frames)]);
        assert_eq!(intake.take(&mut samples), Taken::Played);
        let heard = last(&samples);
        assert!(heard[..fade].is_sorted() && close(heard[fade / 2 - 1], 0.3));
        assert!(heard[fade - 2] < 0.5999 && close(heard[fade - 1], 0.6));
        assert!(close(heard[frames - 1], 0.6));

        // The level has arrived with 2 ms within the bounds, and not with
        // a frame less. It is played from the first of them, over 1 ms.
        for (run, arrives) in [(arrival - 1, false), (arrival, true)] {
            let mut intake = armed();
            intake.take(&mut wide(&[(0.3, frames)]));
            let mut samples = wide(&[(0.3, frames - run), (0.6 * HIGH, run)]);
            assert_eq!(intake.take(&mut samples), Taken::Played);
            assert_eq!(intake.bridges(), !arrives, "{run} frames");
            let heard = last(&samples);
            let (old, new) = heard.split_at(frames - run);
            assert!(old.iter().all(|sample| close(*sample, 0.6)));
            if arrives {
                assert!(new.is_sorted() && new[0] > 0.001);
                assert!(new[blend - 2] < 0.5999 && close(new[blend - 1], 0.6));
                assert!(close(new[run - 1], 0.6));
            } else {
                let before = 0.6 * HIGH / FROM;
                assert!(new.iter().all(|sample| close(*sample, before)));
            }
        }

        // 50 ms are remembered: 30 ms after loud sound it still says where
        // the level is, and 60 ms after it the quiet sound since does.
        for (packets, fits) in [(3, false), (6, true)] {
            let mut intake = armed();
            for _ in 0..3 {
                intake.take(&mut wide(&[(0.4, frames)]));
            }
            for _ in 0..packets {
                let taken = intake.take(&mut wide(&[(1.0e-4, frames)]));
                assert_eq!(taken, Taken::Played);
            }
            intake.take(&mut wide(&[(1.0e-4 * HIGH / FROM, frames)]));
            assert_eq!(intake.bridges(), !fits, "{packets} packets");
        }

        // The wait is 100 ms: until then what is loud is the level before
        // again, and after it the source has settled.
        for (packets, settled) in [(SETTLE - 1, false), (SETTLE, true)] {
            let mut intake = armed();
            intake.take(&mut wide(&[(0.3, frames)]));
            for _ in 0..packets {
                let taken = intake.take(&mut wide(&[(0.6 * HIGH, frames)]));
                assert_eq!(taken, Taken::Played);
            }
            let mut samples = wide(&[(0.3, frames)]);
            let taken = intake.take(&mut samples);
            if settled {
                assert_eq!(taken, Taken::Tripped { settled: true });
            } else {
                assert_eq!(taken, Taken::Played);
                assert!(last(&samples).iter().all(|sample| close(*sample, 0.6)));
            }
        }

        // What follows the arrival is held to twice what was played
        // before it, whichever channel is the loud one, and every channel
        // of the packet by the same factor. The loud one is the first, the
        // fourth or the seventh here, with the sound from before in the
        // last.
        for loud in [0, 3, 6] {
            let mut intake = armed();
            intake.take(&mut wide(&[(0.3, frames)]));
            intake.take(&mut wide(&[(0.6 * HIGH, frames)]));
            let mut samples = wide(&[(0.6 * HIGH, frames)]);
            samples
                .iter_mut()
                .skip(loud)
                .step_by(WIDE)
                .for_each(|sample| *sample = 3.0 * HIGH);
            assert_eq!(intake.take(&mut samples), Taken::Played);
            let held = samples.iter().skip(loud).step_by(WIDE);
            assert!(held.into_iter().all(|s| close(*s, 1.2)), "channel {loud}");
            let rear = last(&samples);
            assert!(rear.iter().all(|s| close(*s, 0.24)), "channel {loud}");
        }
    }

    #[test]
    fn a_source_is_tripped_when_and_as_it_would_be_without_a_level_before() {
        let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
        let mut next = |below: usize| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as usize % below
        };
        // The same sound, pauses and changes of the level for two sources,
        // of which one was told the level before.
        let (mut with, mut without) = (Intake::new(RATE, 2), Intake::new(RATE, 2));
        let (mut settled, mut unsettled, mut played, mut ahead) = (0, 0, 0, 0);
        let mut quiet = 0;
        for round in 0..40_000 {
            if round % 64 == 0 {
                // Stretches with much of the level before, and with little.
                quiet = next(4);
            }
            if !without.is_armed() || next(400) == 0 {
                assert!(with.arm(HIGH, Some(FROM)) && without.arm(HIGH, None));
            }
            match next(40) {
                0 => {
                    let level = [HIGH, LOW, 1.5e-6][next(3)];
                    assert!(with.rekey(level) && without.rekey(level));
                    continue;
                }
                1..=4 => {
                    let frames = next(600) + 1;
                    with.pause(frames);
                    without.pause(frames);
                    continue;
                }
                _ => {}
            }
            let mut stereo = Vec::with_capacity(PACKET * 2);
            while stereo.len() < PACKET * 2 {
                let value = match next(3 + quiet * 6) {
                    0 => 0.3,
                    1 => 0.0,
                    _ => 0.6 * HIGH,
                };
                let frames = (next(300) + 1).min(PACKET - stereo.len() / 2);
                stereo.extend(std::iter::repeat_n(value, frames * 2));
            }
            if next(300) == 0 {
                // What no app plays at the level before.
                stereo[next(PACKET * 2)] = [f32::NAN, FROM * 4.5][next(2)];
            }
            let mut copy = stereo.clone();
            let (bridged, plain) = (with.take(&mut copy), without.take(&mut stereo));
            match plain {
                Taken::Tripped { settled: had } => {
                    assert_eq!(bridged, plain, "round {round}");
                    settled += usize::from(had);
                    unsettled += usize::from(!had);
                }
                Taken::Played => {
                    assert_eq!(bridged, Taken::Played, "round {round}");
                    played += 1;
                }
                Taken::Dropped => {
                    assert!(!matches!(bridged, Taken::Tripped { .. }), "round {round}");
                    ahead += usize::from(bridged == Taken::Played);
                }
                Taken::Unbridged => panic!("round {round}: it has no bridge"),
            }
            assert_eq!(with.is_armed(), without.is_armed(), "round {round}");
        }
        // Both kinds of trips, and packets that only the one played.
        assert!(settled > 50 && unsettled > 50, "{settled} and {unsettled}");
        assert!(played > 1000 && ahead > 5000, "{played} and {ahead}");
    }

    #[test]
    fn a_change_of_the_level_after_it_was_seen_to_arrive_does_not_silence_the_source() {
        let (arrived, lower) = (0.6 * HIGH, 0.6 * LOW);
        let mut intake = bridging(0.3);
        assert!(close(scale(&mut intake, arrived), 1.0 / HIGH));
        assert!(intake.rekey(LOW));
        assert!(intake.is_armed() && !intake.bridges());
        // It plays on, at the larger of the two levels, while the sessions
        // follow.
        let (taken, stereo) = feed(&mut intake, arrived);
        assert_eq!(taken, Taken::Played);
        assert!(stereo.iter().all(|sample| close(*sample, 0.6)));
        let (taken, stereo) = feed(&mut intake, lower);
        assert_eq!(taken, Taken::Played);
        assert!(stereo.iter().all(|sample| close(*sample, 0.3)));
        // The wait is not over, so what is loud does not trip it. But with
        // three levels in the sound there is none to go back to: it ends
        // what is played, and the source waits in silence.
        let (taken, stereo) = feed(&mut intake, 0.3);
        assert_eq!(taken, Taken::Unbridged);
        assert_eq!(stereo, packet(0.3), "nothing of it was multiplied");
        assert!(intake.is_armed() && !intake.bridges());
        assert_eq!(feed(&mut intake, 0.3).0, Taken::Dropped);
        assert!(!intake.pause(PACKET));
        for _ in 0..SETTLE - 1 {
            assert_eq!(feed(&mut intake, lower).0, Taken::Dropped);
        }
        let (taken, stereo) = feed(&mut intake, lower);
        assert_eq!(taken, Taken::Played);
        assert!(stereo[0] < 0.01, "and comes in from nothing");

        // With the rest of the wait within the bounds it has settled like
        // any other source.
        let mut intake = bridging(0.3);
        assert!(close(scale(&mut intake, arrived), 1.0 / HIGH));
        assert!(intake.rekey(LOW));
        for _ in 0..SETTLE - 1 {
            assert_eq!(feed(&mut intake, lower).0, Taken::Played);
        }
        assert_eq!(feed(&mut intake, 0.3).0, Taken::Tripped { settled: true });
    }

    #[test]
    fn what_an_app_cannot_play_at_the_level_before_ends_what_is_played_after_the_arrival_too() {
        for wrong in [f32::NAN, FROM * 4.001] {
            let mut intake = bridging(0.3);
            assert!(close(scale(&mut intake, 0.6 * HIGH), 1.0 / HIGH));
            let mut stereo = packet(0.3);
            stereo[7] = wrong;
            let before = stereo.clone();
            assert_eq!(intake.take(&mut stereo), Taken::Unbridged, "{wrong}");
            let same = |(a, b): (&f32, &f32)| a.to_bits() == b.to_bits();
            assert!(stereo.iter().zip(&before).all(same), "{wrong}");
            // It is no trip: the source waits in silence, without a bridge.
            assert!(intake.is_armed() && !intake.bridges());
            assert_eq!(feed(&mut intake, 0.3).0, Taken::Dropped);
        }
    }

    #[test]
    fn a_pause_is_not_taken_for_the_level() {
        // As zeros in a packet, and as what the capture calls silence.
        for flagged in [false, true] {
            let mut intake = bridging(0.3);
            // The app stops for 20 ms while the level is on its way.
            for _ in 0..2 {
                if flagged {
                    assert!(intake.pause(PACKET));
                } else {
                    let (taken, stereo) = feed(&mut intake, 0.0);
                    assert_eq!(taken, Taken::Played);
                    assert!(stereo.iter().all(|sample| *sample == 0.0));
                }
            }
            assert!(intake.bridges(), "{flagged}");
            // And goes on at the level before: played as that, and neither
            // multiplied with one over the level nor tripped.
            assert!(close(scale(&mut intake, 0.3), 1.0 / FROM), "{flagged}");
        }

        // A pause as long as the wait ends the wait, as it does without a
        // bridge. What is loud after it trips a source that has settled.
        for flagged in [false, true] {
            let mut intake = bridging(0.3);
            for _ in 0..SETTLE {
                if flagged {
                    assert!(intake.pause(PACKET));
                } else {
                    assert_eq!(feed(&mut intake, 0.0).0, Taken::Played);
                }
            }
            assert!(!intake.bridges());
            assert_eq!(feed(&mut intake, 0.3).0, Taken::Tripped { settled: true });
        }
    }

    #[test]
    fn a_run_that_is_not_where_the_levels_predict_it_is_not_taken_for_the_level() {
        // The sessions were at full level, and the app played 0.25 of full
        // scale: at the level of the source that is this.
        let predicted = 0.25 * HIGH;
        let runs = [
            (predicted, true),
            (predicted * 0.01, true),
            (predicted * (ARRIVAL_ABOVE - 0.1), true),
            // Louder than the same sound can be at the lower level, though
            // within the bounds of the gate.
            (predicted * (ARRIVAL_ABOVE + 0.1), false),
            (HIGH * 3.9, false),
            (predicted / (ARRIVAL_BELOW - 10.0), true),
            // Far too quiet: the end of a sound, for all that it shows.
            (predicted / (ARRIVAL_BELOW + 10.0), false),
            (1.0e-30, false),
        ];
        for (run, fits) in runs {
            assert!(run <= HIGH * HEADROOM);
            let mut intake = Intake::new(RATE, 2);
            assert!(intake.arm(HIGH, Some(1.0)));
            for _ in 0..FADE / PACKET {
                feed(&mut intake, 0.25);
            }
            let (taken, stereo) = feed(&mut intake, run);
            assert_eq!(taken, Taken::Played);
            assert_eq!(intake.bridges(), !fits, "{run}");
            if fits {
                assert!(close(stereo[PACKET * 2 - 1], run / HIGH), "{run}");
                continue;
            }
            // Multiplied with one over the level before, which is one.
            assert_eq!(stereo, packet(run), "{run}");
            // It is judged once: more of it changes nothing.
            let (_, stereo) = feed(&mut intake, run);
            assert_eq!(stereo, packet(run), "{run}");
            assert!(intake.bridges());
            // And what is loud after it is the level before, and played.
            assert!(close(scale(&mut intake, 0.25), 1.0), "{run}");
        }
    }

    #[test]
    fn the_level_is_predicted_from_the_last_fifty_milliseconds() {
        // A loud sound at the level before, then a passage 74 dB quieter,
        // and then the level of the source arrives.
        let (loud, soft) = (0.5, 1.0e-4);
        for (packets, fits) in [(3, false), (6, true)] {
            let mut intake = Intake::new(RATE, 2);
            assert!(intake.arm(HIGH, Some(1.0)));
            for _ in 0..FADE / PACKET {
                feed(&mut intake, loud);
            }
            for _ in 0..packets {
                assert!(close(scale(&mut intake, soft), 1.0));
            }
            // While the loud sound is among the last 50 ms, the quiet one
            // at the new level is too far below it to count. Once it is
            // not, the quiet passage is what the run is measured by.
            feed(&mut intake, soft * HIGH);
            assert_eq!(intake.bridges(), !fits, "{packets} packets");
        }
        // Thirty milliseconds are remembered and sixty are not, whichever
        // of the parts runs.
        assert_eq!((LATELY_MS, LATELY_PARTS), (50, 10));
    }

    #[test]
    fn a_run_that_is_followed_by_the_level_before_in_its_packet_is_no_arrival() {
        let mut intake = bridging(0.3);
        // A gap of 200 frames in the sound, where a noise floor is left
        // that happens to be where the level would be.
        let floor = 0.6 * HIGH;
        let mut stereo = packet(0.3);
        stereo[100 * 2..300 * 2].fill(floor);
        assert_eq!(intake.take(&mut stereo), Taken::Played);
        let heard = left(&stereo);
        // All of the packet is the level before, also what follows the gap.
        assert!(heard[..100].iter().all(|sample| close(*sample, 0.6)));
        assert!(heard[100..300].iter().all(|s| close(*s, floor / FROM)));
        assert!(heard[300..].iter().all(|sample| close(*sample, 0.6)));
        assert!(intake.bridges());
        // A run counts from the last frame beyond the gate.
        let mut short = vec![floor; (ARRIVAL - 1) * 2];
        assert_eq!(intake.take(&mut short), Taken::Played);
        assert!(intake.bridges());
        assert!(close(scale(&mut intake, 0.3), 1.0 / FROM));
        // And the level, when it comes, is still found.
        let (_, stereo) = feed(&mut intake, floor);
        assert!(close(stereo[PACKET * 2 - 1], 0.6));
        assert!(!intake.bridges());
    }

    #[test]
    fn only_what_follows_the_level_before_can_be_the_level_arriving() {
        // Quiet from the arming on: that may be either level, and no run of
        // two milliseconds says which.
        let mut intake = Intake::new(RATE, 2);
        assert!(intake.arm(HIGH, Some(FROM)));
        for at in 0..SETTLE {
            let (taken, stereo) = feed(&mut intake, HIGH);
            assert_eq!(taken, Taken::Played, "packet {at}");
            let most = HIGH / FROM * 1.000_01;
            assert!(stereo.iter().all(|sample| *sample <= most), "packet {at}");
        }
        // After the wait it is the level, as for a source without a bridge,
        // and comes in over the fade.
        assert!(!intake.bridges());
        let (taken, stereo) = feed(&mut intake, HIGH);
        assert_eq!(taken, Taken::Played);
        assert!(stereo[0] < 0.01);
        feed(&mut intake, HIGH);
        assert!(close(scale(&mut intake, HIGH), 1.0 / HIGH));

        // Silence from the arming on says as little, however it comes.
        for flagged in [false, true] {
            let mut intake = Intake::new(RATE, 2);
            assert!(intake.arm(HIGH, Some(FROM)));
            for _ in 0..2 {
                if flagged {
                    assert!(intake.pause(PACKET));
                } else {
                    assert_eq!(feed(&mut intake, 0.0).0, Taken::Played);
                }
            }
            assert!(intake.bridges(), "{flagged}");
            // What is loud after it is the app at the level before.
            assert_eq!(feed(&mut intake, 0.3).0, Taken::Played);
            assert!(intake.bridges(), "{flagged}");
        }
    }

    #[test]
    fn a_bridged_source_that_never_arrives_at_its_level_is_tripped_at_the_bound() {
        let mut intake = Intake::new(RATE, 2);
        assert!(intake.arm(HIGH, Some(FROM)));
        // Somebody else holds its sessions where they were. It is played
        // as the app at that level, for half a second and no longer.
        for at in 0..LIMIT - 1 {
            assert_eq!(feed(&mut intake, 0.3).0, Taken::Played, "packet {at}");
        }
        let (taken, stereo) = feed(&mut intake, 0.3);
        assert_eq!(taken, Taken::Tripped { settled: false });
        assert_eq!(stereo, packet(0.3), "nothing of it was multiplied");
        assert!(!intake.is_armed() && !intake.bridges());
        assert_eq!(feed(&mut intake, 0.3).0, Taken::Dropped);

        // Also when it is quiet in between, but never for the whole wait,
        // and by the loud packet that follows the bound.
        let mut intake = Intake::new(RATE, 2);
        assert!(intake.arm(HIGH, Some(FROM)));
        let mut tripped_at = None;
        for at in 0..LIMIT + 10 {
            let value = if at % SETTLE == 0 { 0.3 } else { 0.0 };
            match feed(&mut intake, value).0 {
                Taken::Played => {}
                Taken::Tripped { settled } => {
                    assert!(!settled);
                    tripped_at = Some(at);
                    break;
                }
                other => panic!("packet {at}: {other:?}"),
            }
        }
        assert_eq!(tripped_at, Some(LIMIT));
    }

    #[test]
    fn a_change_of_the_level_ends_the_bridge() {
        let mut intake = bridging(0.3);
        assert!(intake.rekey(LOW));
        assert!(intake.is_armed() && !intake.bridges());
        // From here on it waits like a source that was told no level
        // before: what is loud is thrown away.
        let (taken, stereo) = feed(&mut intake, 0.3);
        assert_eq!(taken, Taken::Dropped);
        assert_eq!(stereo, packet(0.3));
        for at in 0..SETTLE {
            assert_eq!(feed(&mut intake, HIGH).0, Taken::Dropped, "packet {at}");
        }
        // And comes in from nothing, at the larger of the two levels.
        let (taken, stereo) = feed(&mut intake, HIGH);
        assert_eq!(taken, Taken::Played);
        assert!(stereo[0] < 0.01);
        feed(&mut intake, HIGH);
        assert!(close(scale(&mut intake, LOW), 1.0 / HIGH));

        // A source that waits without a bridge is not changed by that.
        let mut intake = Intake::new(RATE, 2);
        assert!(intake.arm(HIGH, None));
        assert!(intake.rekey(LOW) && !intake.bridges());
    }

    #[test]
    fn what_an_app_cannot_play_at_the_level_before_ends_the_bridge() {
        for wrong in [f32::NAN, f32::NEG_INFINITY, FROM * 4.001, -3.0] {
            let mut intake = bridging(0.3);
            let mut stereo = packet(0.3);
            stereo[PACKET * 2 - 1] = wrong;
            let before = stereo.clone();
            assert_eq!(intake.take(&mut stereo), Taken::Unbridged, "{wrong}");
            // Nothing of the packet was multiplied.
            let same = |(a, b): (&f32, &f32)| a.to_bits() == b.to_bits();
            assert!(stereo.iter().zip(&before).all(same), "{wrong}");
            assert!(intake.is_armed() && !intake.bridges());
            // The source waits in silence, as one without a bridge does.
            assert_eq!(feed(&mut intake, 0.3).0, Taken::Dropped);
            for _ in 0..SETTLE {
                assert_eq!(feed(&mut intake, HIGH).0, Taken::Dropped);
            }
            let (taken, stereo) = feed(&mut intake, HIGH);
            assert_eq!(taken, Taken::Played, "{wrong}");
            assert!(stereo[0] < 0.01, "and comes in from nothing");
        }

        // As loud as an app can be at the level before, it is that app, and
        // nothing leaves louder than the headroom here either.
        let mut intake = bridging(0.3);
        for value in [FROM * HEADROOM, -FROM * HEADROOM] {
            let (taken, stereo) = feed(&mut intake, value);
            assert_eq!(taken, Taken::Played);
            let most = HEADROOM * 1.000_01;
            assert!(stereo.iter().all(|sample| sample.abs() <= most));
        }
        assert!(intake.bridges());
    }

    #[test]
    fn a_level_before_that_nothing_can_be_bridged_from_bridges_nothing() {
        let wrong = [
            crate::MIN_FROM * 0.99,
            0.0,
            -0.5,
            1.001,
            2.0,
            f32::NAN,
            f32::INFINITY,
            HIGH,
            HIGH * HEADROOM,
        ];
        for from in wrong {
            let mut intake = Intake::new(RATE, 2);
            assert!(intake.arm(HIGH, Some(from)), "{from}: armed all the same");
            assert!(!intake.bridges(), "{from}");
            let (taken, stereo) = feed(&mut intake, 0.3);
            assert_eq!(taken, Taken::Dropped, "{from}");
            assert_eq!(stereo, packet(0.3));
            assert!(!intake.pause(PACKET));
        }
        // The lowest and the highest that do.
        for from in [crate::MIN_FROM, 1.0] {
            let mut intake = Intake::new(RATE, 2);
            assert!(intake.arm(HIGH, Some(from)));
            assert!(intake.bridges(), "{from}");
        }
        // A level before that lies within the bounds of the gate could not
        // be told from the level, and a source that is not armed has none.
        let mut intake = Intake::new(RATE, 2);
        assert!(intake.arm(0.3, Some(1.0)) && !intake.bridges());
        assert!(!intake.arm(0.0, Some(1.0)) && !intake.bridges());
        // Arming again without one ends the bridge of the arming before.
        let mut intake = bridging(0.3);
        assert!(intake.arm(HIGH, None) && !intake.bridges());
        assert_eq!(feed(&mut intake, 0.3).0, Taken::Dropped);
    }

    /// An intake that was armed at [`HIGH`] from full level and has played
    /// three packets of `value` as the app at that level.
    fn bridging_from_full(value: f32) -> Intake {
        let mut intake = Intake::new(RATE, 2);
        assert!(intake.arm(HIGH, Some(1.0)));
        for _ in 0..3 {
            assert_eq!(feed(&mut intake, value).0, Taken::Played);
        }
        assert!(intake.bridges());
        intake
    }

    /// The loudest sample of a packet, whatever its sign.
    fn peak(samples: &[f32]) -> f32 {
        samples
            .iter()
            .fold(0.0, |peak, sample| peak.max(sample.abs()))
    }

    #[test]
    fn what_follows_an_arrival_is_played_no_louder_than_the_arrival_allows() {
        assert_eq!((ARRIVAL_ABOVE, HELD_LEAST), (2.0, 0.5));
        // After music at a hundredth of full scale that is half of full
        // scale, and after music at 0.4 it is twice the music.
        for (music, most) in [(0.01, 0.5), (0.4, 0.8)] {
            // The music stops into a floor that is where its level could
            // be, and that is taken for the level: it is played at one over
            // it.
            let mut intake = bridging_from_full(music);
            let (taken, stereo) = feed(&mut intake, 3.0e-8);
            assert_eq!(taken, Taken::Played);
            assert!(!intake.bridges());
            assert!(close(stereo[PACKET * 2 - 1], 3.0e-8 / HIGH));
            // Then the floor grows to where one over the level would make
            // three times full scale of it. It is still within the bounds
            // of the level, and nothing but two milliseconds said that this
            // is the level: it is held.
            for at in 0..SETTLE - 3 {
                let (taken, stereo) = feed(&mut intake, 6.0e-6);
                assert_eq!(taken, Taken::Played, "packet {at}");
                assert!(peak(&stereo) <= most * 1.000_01, "packet {at}");
                assert!(close(stereo[PACKET * 2 - 1], most), "packet {at}");
            }
            // Down at once, and up again over the fade: what is quieter
            // next does not jump back to one over the level. It goes on
            // from the factor that the loud packets were held with.
            let (taken, stereo) = feed(&mut intake, 3.0e-8);
            assert_eq!(taken, Taken::Played);
            let heard = left(&stereo);
            let (full, was) = (3.0e-8 / HIGH, most / 6.0e-6 * HIGH);
            assert!(heard[0] < full * (was + 0.01) && heard.is_sorted());
            let share = heard[PACKET - 1] / full;
            assert!((share - was - 0.5).abs() < 0.01, "half a fade: {share}");
            // The wait is over with this packet, which is held like the
            // others, and after it the source is one that has settled:
            // played at one over its level, whatever comes of that.
            let (taken, stereo) = feed(&mut intake, 6.0e-6);
            assert_eq!(taken, Taken::Played);
            assert!(peak(&stereo) <= most * 1.000_01);
            for _ in 0..FADE / PACKET {
                assert_eq!(feed(&mut intake, 6.0e-6).0, Taken::Played);
            }
            assert!(close(scale(&mut intake, 6.0e-6), 1.0 / HIGH));
            assert_eq!(feed(&mut intake, 0.01).0, Taken::Tripped { settled: true });

            // In the packet in which the level is seen to arrive as well:
            // the run fits, and what follows it in that packet is two
            // hundred times as loud.
            let mut intake = bridging_from_full(music);
            let mut stereo = packet(3.0e-8);
            stereo[ARRIVAL * 2..].fill(6.0e-6);
            assert_eq!(intake.take(&mut stereo), Taken::Played);
            assert!(!intake.bridges());
            assert!(peak(&stereo) <= most * 1.000_01);
            assert!(close(stereo[PACKET * 2 - 1], most));

            // And when the level is seen to arrive in a pause.
            let mut intake = bridging_from_full(music);
            let mut stereo = packet(music);
            stereo[(PACKET - 48) * 2..].fill(3.0e-8);
            assert_eq!(intake.take(&mut stereo), Taken::Played);
            assert!(intake.pause(PACKET) && !intake.bridges());
            let (taken, stereo) = feed(&mut intake, 6.0e-6);
            assert_eq!(taken, Taken::Played);
            assert!(peak(&stereo) <= most * 1.000_01);
            assert!(close(stereo[PACKET * 2 - 1], most));

            // A change of the level leaves the source playing, and held.
            let mut intake = bridging_from_full(music);
            assert_eq!(feed(&mut intake, 3.0e-8).0, Taken::Played);
            assert!(intake.rekey(LOW));
            let (taken, stereo) = feed(&mut intake, 3.0e-6);
            assert_eq!(taken, Taken::Played);
            assert!(close(peak(&stereo), most));

            // The loudest sample of a packet decides, in whichever channel
            // it is, and the whole packet is turned down by one factor:
            // here it is in the right one only.
            let mut intake = bridging_from_full(music);
            assert_eq!(feed(&mut intake, 3.0e-8).0, Taken::Played);
            let mut stereo = packet(3.0e-8);
            stereo
                .iter_mut()
                .skip(1)
                .step_by(2)
                .for_each(|right| *right = 6.0e-6);
            assert_eq!(intake.take(&mut stereo), Taken::Played);
            let (frames, _) = stereo.as_chunks::<2>();
            let last = frames[PACKET - 1];
            assert!(close(last[1], most) && close(last[0], most / 200.0));
            assert!(peak(&stereo) <= most * 1.000_01);
        }

        // A floor five times as loud as the levels predict, which was
        // taken for the level until the band was narrowed, is none.
        let mut intake = bridging_from_full(0.01);
        let (taken, stereo) = feed(&mut intake, 1.0e-7);
        assert_eq!(taken, Taken::Played);
        assert!(intake.bridges());
        assert_eq!(stereo, packet(1.0e-7));
        let (_, stereo) = feed(&mut intake, 6.0e-6);
        assert_eq!(stereo, packet(6.0e-6));
    }

    #[test]
    fn a_word_after_room_noise_and_a_kick_after_a_pad_are_not_held_below_half_of_full_scale() {
        // What the app plays before its level arrives, and what it plays
        // 10 ms after that: the noise of a room just above the bounds and
        // then a word, a quiet pad and then a kick, next to nothing and
        // then full scale. Twice what was before is far below each of
        // them.
        let cases = [
            (2.0e-5, 0.45, 0.45),
            (2.0e-5, 0.5, 0.5),
            (0.05, 0.4, 0.4),
            (0.05, 0.8, 0.5),
            (1.0e-4, 1.0, 0.5),
            // Where twice what was before is more than half of full scale,
            // that counts.
            (0.3, 0.55, 0.55),
            (0.3, 0.8, 0.6),
            (0.45, 1.0, 0.9),
        ];
        for from in [1.0, crate::MIN_FROM] {
            for (quiet, loud, heard_as) in cases {
                let mut intake = Intake::new(RATE, 2);
                assert!(intake.arm(HIGH, Some(from)));
                assert!(quiet * from > HIGH * HEADROOM);
                for _ in 0..3 {
                    assert_eq!(feed(&mut intake, quiet * from).0, Taken::Played);
                }
                // The level arrives, and is seen to.
                let (taken, stereo) = feed(&mut intake, quiet * HIGH);
                assert_eq!(taken, Taken::Played);
                assert!(!intake.bridges(), "{from}: {quiet}");
                assert!(close(stereo[PACKET * 2 - 1], quiet));
                // The word, for the rest of the wait.
                for at in 0..SETTLE - 2 {
                    let (taken, stereo) = feed(&mut intake, loud * HIGH);
                    assert_eq!(taken, Taken::Played);
                    let last = stereo[PACKET * 2 - 1];
                    assert!(
                        (last - heard_as).abs() < 1.0e-5 && peak(&stereo) <= heard_as + 1.0e-5,
                        "{from}: {loud} after {quiet}, packet {at}: {last}"
                    );
                }
                // After the wait it is as loud as it is.
                for _ in 0..1 + FADE / PACKET {
                    assert_eq!(feed(&mut intake, loud * HIGH).0, Taken::Played);
                }
                assert!(close(scale(&mut intake, loud * HIGH), 1.0 / HIGH));
            }
        }
    }

    #[test]
    fn the_band_ends_at_twice_what_the_levels_predict_and_that_is_within_it() {
        // Half of full scale from full level, so that twice what the levels
        // predict is the level itself, to the bit.
        let above = f32::from_bits(HIGH.to_bits() + 1);
        assert!(above > HIGH && above < HIGH * 1.000_001);
        for (run, arrives) in [(HIGH, true), (above, false)] {
            let mut intake = bridging_from_full(0.5);
            assert_eq!(feed(&mut intake, run).0, Taken::Played);
            assert_eq!(intake.bridges(), !arrives, "{run:e}");
        }
    }

    #[test]
    fn an_app_beyond_full_scale_is_judged_like_one_at_full_scale() {
        // At full scale the level is seen to arrive, as it was.
        let mut intake = bridging_from_full(1.0);
        let (taken, stereo) = feed(&mut intake, HIGH);
        assert_eq!(taken, Taken::Played);
        assert!(!intake.bridges());
        assert!(close(stereo[PACKET * 2 - 1], 1.0));
        // An app at 1.5 times full scale, which goes on at that: its level
        // is where an app at full scale could have it, within twice.
        let mut intake = bridging_from_full(1.5);
        let (taken, stereo) = feed(&mut intake, 1.5 * HIGH);
        assert_eq!(taken, Taken::Played);
        assert!(!intake.bridges());
        assert!(close(stereo[PACKET * 2 - 1], 1.5));
        // What follows is held to twice full scale, not to twice what the
        // app played: that would be three times, next to what the gate
        // lets through.
        let (taken, stereo) = feed(&mut intake, 3.5 * HIGH);
        assert_eq!(taken, Taken::Played);
        assert!(close(peak(&stereo), 2.0));

        // At 2.5 and at 3.9 times full scale the level is not seen where
        // it arrives. The source waits for it in silence, which is what is
        // left of the app at one over the level before, and plays after
        // the wait.
        for loud in [2.5, 3.9] {
            let mut intake = bridging_from_full(loud);
            for at in 0..SETTLE {
                let (taken, stereo) = feed(&mut intake, loud * HIGH);
                assert_eq!(taken, Taken::Played);
                assert!(peak(&stereo) < 1.0e-5, "{loud}, packet {at}");
                assert_eq!(intake.bridges(), at < SETTLE - 1, "{loud}, packet {at}");
            }
            for _ in 0..FADE / PACKET {
                assert_eq!(feed(&mut intake, loud * HIGH).0, Taken::Played);
            }
            assert!(close(scale(&mut intake, loud * HIGH), 1.0 / HIGH));
        }
    }

    #[test]
    fn a_tone_beyond_full_scale_that_fades_is_not_taken_for_the_level_arriving() {
        // Twice and nearly four times full scale, from full level. From
        // somewhere in the fourth packet on it fades with a time constant
        // of two milliseconds, and is within the bounds of the level about
        // 25 ms later: the app at the level before all the while. Wherever
        // in the turn of the tone the fade sets in, and wherever in a
        // packet, it is played as what it is.
        for amplitude in [2.0_f32, 3.9] {
            for start in (0..PACKET).step_by(7) {
                let fading = |frame: usize| {
                    let since = frame.saturating_sub(3 * PACKET + start) as f32;
                    amplitude * (-since / (RATE as f32 * 0.002)).exp()
                };
                let mut intake = Intake::new(RATE, 2);
                assert!(intake.arm(HIGH, Some(1.0)));
                for at in 0..3 + SETTLE + 2 {
                    let mut stereo = tone(at * PACKET, &fading);
                    let captured = stereo.clone();
                    assert_eq!(intake.take(&mut stereo), Taken::Played, "packet {at}");
                    let same = |(out, was): (&f32, &f32)| (out - was).abs() <= 1.0e-6;
                    if at > 0 {
                        assert!(
                            stereo.iter().zip(&captured).all(same),
                            "{amplitude} from {start}: packet {at}"
                        );
                    }
                    assert!(intake.bridges(), "{amplitude} from {start}: packet {at}");
                }
            }
        }
    }

    #[test]
    fn a_source_whose_wait_ends_in_a_pause_comes_in_over_the_whole_fade() {
        let arrived = 0.6 * HIGH;
        // A millisecond of the app at the level of the source, and then it
        // pauses for the length of the wait: the level is seen to arrive
        // in the pause, and the wait ends in it.
        let mut intake = bridging(0.3);
        let mut stereo = packet(0.3);
        stereo[(PACKET - 48) * 2..].fill(arrived);
        assert_eq!(intake.take(&mut stereo), Taken::Played);
        assert!(intake.bridges());
        assert!(intake.pause(SETTLE * PACKET));
        assert!(!intake.bridges());
        // What follows the pause has nothing in front of it to be joined
        // to. It comes in like every source that has settled, over 20 ms
        // and not over one.
        let mut heard = Vec::new();
        for _ in 0..3 {
            let (taken, stereo) = feed(&mut intake, arrived);
            assert_eq!(taken, Taken::Played);
            heard.extend(left(&stereo));
        }
        assert!(heard.is_sorted() && heard[0] < 0.6 * 0.01);
        assert!((heard[BLEND - 1] - 0.6 * BLEND as f32 / FADE as f32).abs() < 0.001);
        assert!((heard[FADE / 2 - 1] - 0.3).abs() < 0.001);
        assert!(heard[FADE - 2] < 0.5999 && close(heard[FADE - 1], 0.6));
        // And it is one that has settled.
        assert_eq!(feed(&mut intake, 0.3).0, Taken::Tripped { settled: true });

        // In a pause that leaves some of the wait, the sound that follows
        // is the app coming back at its level, within a millisecond.
        let mut intake = bridging(0.3);
        let mut stereo = packet(0.3);
        stereo[(PACKET - 48) * 2..].fill(arrived);
        assert_eq!(intake.take(&mut stereo), Taken::Played);
        assert!(intake.pause(SETTLE * PACKET - 1) && !intake.bridges());
        let (taken, stereo) = feed(&mut intake, arrived);
        assert_eq!(taken, Taken::Played);
        assert!(left(&stereo)[BLEND - 1..].iter().all(|s| close(*s, 0.6)));
    }

    /// A tone of 1 kHz from the frame `first` on, for a packet, that is
    /// captured with `amplitude` at each frame.
    fn tone(first: usize, amplitude: &dyn Fn(usize) -> f32) -> Vec<f32> {
        let sample = |frame: usize| {
            let turns = frame as f64 * 1000.0 / f64::from(RATE);
            (turns * std::f64::consts::TAU).sin() as f32 * amplitude(frame)
        };
        (first..first + PACKET)
            .flat_map(|frame| [sample(frame); 2])
            .collect()
    }

    #[test]
    fn a_tone_that_fades_is_not_taken_for_the_level_arriving() {
        // Half of full scale, and from the fourth packet on it fades with
        // a time constant of two milliseconds. After 22 ms it is within the
        // bounds of the level, and still eight times louder than the level
        // would make that tone, which is four times what the band admits.
        let fading = |frame: usize| {
            let since = frame.saturating_sub(3 * PACKET) as f32;
            0.5 * (-since / (RATE as f32 * 0.002)).exp()
        };
        let mut intake = Intake::new(RATE, 2);
        assert!(intake.arm(HIGH, Some(1.0)));
        let mut loudest = 0.0_f32;
        for at in 0..3 + SETTLE + 2 {
            let mut stereo = tone(at * PACKET, &fading);
            let captured = stereo.clone();
            assert_eq!(intake.take(&mut stereo), Taken::Played, "packet {at}");
            // Played as what it is: the tone at full level, no louder.
            let same = |(out, was): (&f32, &f32)| (out - was).abs() <= 1.0e-6;
            if at > 0 {
                assert!(stereo.iter().zip(&captured).all(same), "packet {at}");
            }
            assert!(intake.bridges(), "packet {at}");
            loudest = loudest.max(peak(&stereo));
        }
        assert!(loudest <= 0.5);
    }

    #[test]
    fn a_floor_of_twenty_four_bits_is_played_no_louder_than_twice_what_was_before() {
        // One step of 24 bits is within the bounds of the level whatever
        // the level before was. After loud sound it is where the level
        // could be, and is taken for it.
        let floor = 1.0 / 8_388_608.0;
        assert!(floor < HIGH * HEADROOM * crate::MIN_FROM);
        for (from, music) in [(1.0, 0.3), (crate::MIN_FROM, 0.3), (1.0, 0.04)] {
            let mut intake = Intake::new(RATE, 2);
            assert!(intake.arm(HIGH, Some(from)));
            for _ in 0..3 {
                assert!(close(scale(&mut intake, music * from), 1.0 / from));
            }
            let mut loudest = 0.0_f32;
            for _ in 0..SETTLE - 1 {
                let (taken, stereo) = feed(&mut intake, floor * from);
                assert_eq!(taken, Taken::Played);
                assert!(!intake.bridges(), "{from}, {music}");
                loudest = loudest.max(peak(&stereo));
            }
            // That is what the bound is for: it leaves as loud as one over
            // the level makes it, a hiss 24 dB below full scale, which is
            // less than twice the music here.
            assert!(close(loudest, floor * from / HIGH), "{from}, {music}");
            assert!(loudest <= 2.0 * music);
            // When the music goes on, it is the level before again.
            assert!(close(scale(&mut intake, music * from), 1.0 / from));
        }

        // After music so quiet that the floor at one over the level would
        // be more than twice as loud, it is not taken for the level.
        let mut intake = bridging_from_full(0.01);
        for _ in 0..SETTLE - 1 {
            assert!(close(scale(&mut intake, floor), 1.0));
            assert!(intake.bridges());
        }
    }

    #[test]
    fn sound_that_is_as_loud_after_the_arrival_as_before_it_is_not_held_back() {
        // A tone at 0.2 of full scale that goes on across the arrival, and
        // ones that are twice, two and a half times and three times as loud
        // from 10 ms after it: up to half of full scale they are played as
        // they are. And a tone at 0.4, for which twice as loud is more than
        // half of full scale. The level arrives with the fourth packet.
        let cases = [
            (0.2, 1.0, 1.0),
            (0.2, 2.0, 2.0),
            (0.2, 2.5, 2.5),
            (0.2, 3.0, 2.5),
            (0.4, 2.0, 2.0),
            (0.4, 3.0, 2.0),
        ];
        for (tone_at, times, heard_as) in cases {
            let captured = |frame: usize| match frame / PACKET {
                0..3 => tone_at * FROM,
                3 => tone_at * HIGH,
                _ => tone_at * times * HIGH,
            };
            let mut intake = Intake::new(RATE, 2);
            assert!(intake.arm(HIGH, Some(FROM)));
            let mut heard = Vec::new();
            for at in 0..3 + SETTLE {
                let mut stereo = tone(at * PACKET, &captured);
                assert_eq!(intake.take(&mut stereo), Taken::Played, "packet {at}");
                heard.extend(left(&stereo));
            }
            assert!(!intake.bridges());
            let played = left(&tone(0, &|_| tone_at));
            // As the app plays it, to the sample, after the millisecond of
            // the blend, where that is within what the arrival allows. And
            // the same tone at the most that it allows where it is not,
            // for the whole wait.
            for (frame, sample) in heard.iter().enumerate().skip(3 * PACKET + BLEND) {
                let louder = if frame < 4 * PACKET { 1.0 } else { heard_as };
                let expected = played[frame % PACKET] * louder;
                assert!(
                    (sample - expected).abs() < 1.0e-5,
                    "{tone_at}, {times} times, frame {frame}: {sample} for {expected}"
                );
            }
            // After the wait it is played as loud as it is, over the fade.
            for at in 3 + SETTLE..3 + SETTLE + 3 {
                assert_eq!(
                    intake.take(&mut tone(at * PACKET, &captured)),
                    Taken::Played
                );
            }
            let mut stereo = tone((6 + SETTLE) * PACKET, &captured);
            assert_eq!(intake.take(&mut stereo), Taken::Played);
            for (frame, sample) in left(&stereo).iter().enumerate() {
                let expected = played[frame] * times;
                assert!((sample - expected).abs() < 1.0e-5, "{times} times");
            }
        }
    }

    #[test]
    fn the_noise_floor_of_sixteen_bits_is_the_level_before_and_not_the_level() {
        // One step of 16 bits, which is what is left where such sound stops.
        let floor = 1.0 / 32768.0;
        for from in [crate::MIN_FROM, 0.75, 1.0] {
            let mut intake = Intake::new(RATE, 2);
            assert!(intake.arm(HIGH, Some(from)));
            for _ in 0..2 {
                assert!(close(scale(&mut intake, 0.5 * from), 1.0 / from));
            }
            // It is louder than the largest level allows, so it is played
            // as what it is, and nothing is taken for the level arriving.
            assert!(floor * from > HIGH * HEADROOM);
            for _ in 0..SETTLE + 2 {
                assert!(close(scale(&mut intake, floor * from), 1.0 / from));
                assert!(intake.bridges(), "{from}");
            }
        }
        // From a lower level it would be within the bounds, and from where
        // on is why no lower level is taken.
        assert!(floor * 0.25 < HIGH * HEADROOM);
        assert_eq!(crate::MIN_FROM, 0.5);
    }

    #[test]
    fn a_bridge_counts_frames_and_looks_at_every_channel() {
        for channels in [1, 6, 8] {
            // Sound in the last channel only, the others silent.
            let sound = |frames: usize, value: f32| {
                let mut samples = vec![0.0; frames * channels];
                for frame in samples.chunks_exact_mut(channels) {
                    frame[channels - 1] = value;
                }
                samples
            };
            let mut intake = Intake::new(RATE, channels);
            assert!(intake.arm(HIGH, Some(FROM)));
            for _ in 0..FADE / PACKET {
                assert_eq!(intake.take(&mut sound(PACKET, 0.3)), Taken::Played);
            }
            let mut samples = sound(PACKET, 0.3);
            assert_eq!(intake.take(&mut samples), Taken::Played);
            assert_eq!(samples, sound(PACKET, 0.6), "{channels} channels");
            // Two milliseconds are as many frames as with two channels.
            let mut run = sound(ARRIVAL - 1, 0.6 * HIGH);
            assert_eq!(intake.take(&mut run), Taken::Played);
            assert!(intake.bridges(), "{channels} channels");
            assert_eq!(intake.take(&mut sound(1, 0.6 * HIGH)), Taken::Played);
            assert!(!intake.bridges(), "{channels} channels");
        }
    }
}
