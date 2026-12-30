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
//!   arrives after that, and is as loud as the app made it. So an armed
//!   source is not played before [`SETTLE_MS`] of sound in a row have
//!   arrived that are no louder than an app can be at its level. A packet
//!   that is louder than that [`SETTLE_LIMIT_MS`] after the arming, or
//!   later, trips the source instead of putting it off once more.
//! - Every packet of a source that plays is checked before it is amplified.
//!   One that holds a sample louder than an app can be at that level trips
//!   the source: the packet is dropped whole and the source stays silent
//!   until it is armed again.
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
/// [`HEADROOM`], before an armed source is played, in captured time.
///
/// The wait is for sound that was on its way through Windows when the level
/// was written. The thread empties the capture when it arms a source, but
/// what Windows had not put into the capture by then arrives afterwards, and
/// it is the app at the level it had before. How much of that there can be
/// was not measured.
///
/// What was measured is something else, how steep the change is inside the
/// captured sound: with a session written to two millionths, the peaks of
/// the capture fell to that share from one millisecond to the next, with no
/// ramp to be seen at that resolution. That was one computer, with Windows 11
/// build 26300 and an output device that mixes in 8 channels at 96 000 Hz.
/// It says that the old level ends at once where it ends, and not when.
///
/// So the wait does not end on time alone. A packet that holds a sample
/// beyond the bounds of the gate is thrown away, as every packet of the wait
/// is, and the wait begins anew with it: such a packet was not captured at
/// the level, and nothing says that the next one is. The source is played
/// after this much sound without one.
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
pub(crate) const SETTLE_MS: u64 = 50;

/// How long after arming a packet beyond the bounds of the gate only begins
/// the wait anew, in captured time.
///
/// A source that has not settled trips with the first such packet that ends
/// at this time or later: its sessions are not at the level the booster was
/// told, and its owner has to hear of that like of any other trip, instead
/// of an app that stays silent with nobody knowing why.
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
/// It is not the wait after arming, [`SETTLE_MS`]: that one throws sound
/// away, so every millisecond of it is a gap, and it has a capture that was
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

/// What became of a packet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Taken {
    /// Nothing of it is played: the source is not armed, has not settled or
    /// was tripped before.
    Dropped,
    /// It was multiplied in place and is to be played.
    Played,
    /// It tripped the source, see [`HEADROOM`] and [`SETTLE_LIMIT_MS`], and
    /// nothing of it is played.
    Tripped {
        /// Whether the source had settled since it was armed, which is to
        /// say that it was played. One that had not was still waiting for
        /// sound at its level, and has never had it for the length of
        /// [`SETTLE_MS`]: its owner cannot expect more of arming it again.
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
    /// arrive in a row before the source is played, see [`SETTLE_MS`].
    settling: usize,
    /// Captured frames that arrived while the source settled.
    waited: usize,
    /// What a sample is multiplied with now. It rises to one over the level
    /// in small steps and falls to it at once.
    scale: f32,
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
    /// Frames of [`FADE_MS`].
    fade: usize,
}

/// Whether a source can be played at this level: one over it has to be a
/// number, and so has the loudest sample that passes.
fn is_level(level: f32) -> bool {
    level.is_finite() && level > 0.0 && (1.0 / level).is_finite() && (level * HEADROOM).is_finite()
}

impl Intake {
    /// The gate of a source that is captured at `sample_rate` in frames of
    /// `channels` samples. It lets nothing through.
    pub(crate) fn new(sample_rate: u32, channels: usize) -> Self {
        let frames = |ms: u64| (u64::from(sample_rate) * ms / 1000) as usize;
        Self {
            state: State::Unarmed,
            channels: channels.max(1),
            settle: frames(SETTLE_MS),
            patience: frames(SETTLE_LIMIT_MS),
            hold: frames(HOLD_MS),
            fade: frames(FADE_MS).max(1),
        }
    }

    /// The owner says that the sessions of the source are at `level` now.
    /// What arrives from here on is played once it has settled, whatever
    /// became of the source before. Returns whether it is armed: a level that
    /// nothing can be divided by leaves the source silent.
    pub(crate) fn arm(&mut self, level: f32) -> bool {
        self.state = if is_level(level) {
            State::Armed(Armed {
                level,
                held: level,
                hold: 0,
                settling: self.settle,
                waited: 0,
                scale: 0.0,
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
        true
    }

    /// Nothing of the source is played from here on.
    pub(crate) fn disarm(&mut self) {
        self.state = State::Unarmed;
    }

    pub(crate) fn is_armed(&self) -> bool {
        matches!(self.state, State::Armed(_))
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
        if armed.settling > 0 {
            // Whole packets only: one that begins before the end of the wait
            // is not cut in two, which makes the wait a little longer.
            armed.settle(frames);
            armed.pass(frames);
            if beyond {
                if armed.waited >= self.patience {
                    // See `SETTLE_LIMIT_MS`: only a packet like this one
                    // trips a source that waits, never one within the
                    // bounds, which would be the sound it waits for.
                    self.state = State::Tripped;
                    return Taken::Tripped { settled: false };
                }
                // Not captured at the level, so nothing says that what
                // follows it is: the wait begins anew.
                armed.settling = self.settle;
            }
            return Taken::Dropped;
        }
        if beyond {
            self.state = State::Tripped;
            return Taken::Tripped { settled: true };
        }
        let target = 1.0 / counted;
        // Down at once, because too quiet is the safe side; up over the
        // length of the fade, the whole way from nothing.
        armed.scale = armed.scale.min(target);
        let step = target / self.fade as f32;
        for frame in samples.chunks_exact_mut(self.channels) {
            armed.scale = (armed.scale + step).min(target);
            for sample in frame {
                *sample *= armed.scale;
            }
        }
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
        if !settled {
            // Silence is within the bounds of the gate, and is taken like
            // sound that is: it counts towards the wait and trips nothing,
            // however long after the arming it comes.
            armed.settle(frames);
        }
        armed.pass(frames);
        settled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;
    /// What a capture delivers at a time: 10 ms.
    const PACKET: usize = 480;
    /// Packets that [`SETTLE_MS`] lasts, and that [`SETTLE_LIMIT_MS`] does.
    const SETTLE: usize = 5;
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
        assert!(intake.arm(level));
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
        assert!(intake.arm(HIGH));
        // Sound that was on its way when the level was written: this is far
        // above the gate, and must neither be played nor trip anything.
        for at in 0..SETTLE {
            let (taken, stereo) = feed(&mut intake, 0.5);
            assert_eq!(taken, Taken::Dropped, "packet {at}");
            assert_eq!(stereo, packet(0.5), "nothing was multiplied");
        }
        // And neither is what follows it at the level, for 50 ms.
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
        assert!(intake.arm(HIGH));
        // The app at its own level for 200 ms after arming, four times the
        // wait: whatever Windows still had on its way. A wait that ended on
        // time alone would have dropped five of these packets and let the
        // sixth trip the source, or played it had it been quiet enough.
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
            intake.arm(HIGH);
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
        intake.arm(HIGH);
        for _ in 0..SETTLE {
            assert_eq!(feed(&mut intake, HIGH * 3.9).0, Taken::Dropped);
        }
        assert_eq!(feed(&mut intake, HIGH).0, Taken::Played);
    }

    #[test]
    fn a_source_that_does_not_settle_is_tripped_at_the_bound() {
        // Its sessions never arrive at the level: somebody else holds them.
        let mut intake = Intake::new(RATE, 2);
        intake.arm(HIGH);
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
        intake.arm(HIGH);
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
            }
        }
        // By the loud packet that follows the bound, not by the quiet one
        // that happens to be at it.
        assert_eq!(tripped_at, Some(LIMIT));

        // A source that settles in the last moment plays.
        let mut intake = Intake::new(RATE, 2);
        intake.arm(HIGH);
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
            intake.arm(HIGH);
            for at in 0..loud {
                assert_eq!(feed(&mut intake, 0.3).0, Taken::Dropped, "packet {at}");
            }
            for at in 0..SETTLE {
                assert_eq!(feed(&mut intake, HIGH).0, Taken::Dropped, "{loud}: {at}");
            }
            assert_eq!(feed(&mut intake, HIGH).0, Taken::Played, "{loud}");
        }

        // Silence is taken as sound within the bounds is, to the frame: after
        // 490 ms of the app at its own level, 50 ms of either let the source
        // play, and less of either leaves it waiting.
        for quiet in [Some(HIGH), None] {
            let mut intake = Intake::new(RATE, 2);
            intake.arm(HIGH);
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
            intake.arm(HIGH);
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
        intake.arm(HIGH);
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
        intake.arm(HIGH);
        for _ in 0..LIMIT - 1 {
            assert_eq!(feed(&mut intake, 0.3).0, Taken::Dropped);
        }
        assert_eq!(feed(&mut intake, 0.3).0, Taken::Tripped { settled: false });

        // The wait is over with its last packet. What trips the source
        // after that trips one that was let through, also when nothing of
        // it was played yet.
        let mut intake = Intake::new(RATE, 2);
        intake.arm(HIGH);
        for _ in 0..SETTLE {
            assert_eq!(feed(&mut intake, HIGH).0, Taken::Dropped);
        }
        assert_eq!(feed(&mut intake, 0.3).0, Taken::Tripped { settled: true });

        // A source that played and is armed again waits again, and is told
        // as one that waits.
        let mut intake = playing(HIGH);
        intake.arm(HIGH);
        for _ in 0..LIMIT - 1 {
            assert_eq!(feed(&mut intake, 0.3).0, Taken::Dropped);
        }
        assert_eq!(feed(&mut intake, 0.3).0, Taken::Tripped { settled: false });
    }

    #[test]
    fn the_time_to_settle_begins_anew_with_every_arming() {
        let mut intake = Intake::new(RATE, 2);
        intake.arm(HIGH);
        for _ in 0..LIMIT - 1 {
            feed(&mut intake, 0.3);
        }
        // Armed again a moment before the bound, as after a session came.
        intake.arm(HIGH);
        for at in 0..LIMIT - 1 {
            assert_eq!(feed(&mut intake, 0.3).0, Taken::Dropped, "packet {at}");
        }
        assert_eq!(feed(&mut intake, 0.3).0, Taken::Tripped { settled: false });
    }

    #[test]
    fn the_wait_counts_captured_time_not_packets() {
        let frames = |count: usize| vec![HIGH; count * 2];
        let mut intake = Intake::new(RATE, 2);
        intake.arm(HIGH);
        // 2400 frames are 50 ms, in whatever pieces they come.
        for size in [1, 479, 900, 1000, 19] {
            assert_eq!(intake.take(&mut frames(size)), Taken::Dropped, "{size}");
        }
        // A packet that begins before the end is dropped whole.
        assert_eq!(intake.take(&mut frames(10)), Taken::Dropped);
        assert_eq!(intake.take(&mut frames(10)), Taken::Played);

        // Silence is time as well, and is not played before the end either.
        let mut intake = Intake::new(RATE, 2);
        intake.arm(HIGH);
        assert!(!intake.pause(2399));
        assert!(!intake.pause(1));
        assert!(intake.pause(PACKET));
        assert_eq!(feed(&mut intake, HIGH).0, Taken::Played);

        // At another rate it is as many milliseconds.
        let mut intake = Intake::new(8_000, 2);
        intake.arm(HIGH);
        assert_eq!(intake.take(&mut frames(399)), Taken::Dropped);
        assert_eq!(intake.take(&mut frames(1)), Taken::Dropped);
        assert_eq!(intake.take(&mut frames(1)), Taken::Played);
    }

    /// An intake for frames of `channels` samples that was armed at `level`
    /// and has settled and faded in.
    fn playing_wide(channels: usize, level: f32) -> Intake {
        let mut intake = Intake::new(RATE, channels);
        assert!(intake.arm(level));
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
            intake.arm(HIGH);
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
        intake.arm(HIGH);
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
        assert!(intake.arm(HIGH));
        for _ in 0..SETTLE {
            assert_eq!(feed(&mut intake, HIGH * 0.5).0, Taken::Dropped);
        }
        assert_eq!(feed(&mut intake, HIGH * 0.5).0, Taken::Played);
        // And comes in from nothing.
        let mut intake = playing(HIGH);
        feed(&mut intake, 0.5);
        intake.arm(HIGH);
        for _ in 0..SETTLE {
            feed(&mut intake, HIGH);
        }
        let (_, stereo) = feed(&mut intake, HIGH);
        assert!(stereo[0] < 0.01);
    }

    #[test]
    fn arming_a_source_that_plays_starts_it_from_the_beginning() {
        let mut intake = playing(HIGH);
        assert!(intake.arm(LOW));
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
            assert!(!intake.arm(level), "{level}");
            assert_eq!(feed(&mut intake, 1.0e-6).0, Taken::Dropped);

            // A source that plays is ended by it, whichever way it is told.
            let mut intake = playing(HIGH);
            assert!(!intake.arm(level), "{level}");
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
            assert!(intake.arm(level), "{level}");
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
        intake.arm(HIGH);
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
}
