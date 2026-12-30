//! Keeps the mix below full scale.
//!
//! A sound played four times as loud as it was made does not fit into the
//! range of a sample any more. Cut off at full scale it would crackle, so the
//! limiter turns the whole mix down for as long as a peak lasts, and it does
//! so before the peak arrives: the sound is held back a few milliseconds, and
//! that time is used to bring the gain down smoothly.
//!
//! For the frame `x` that leaves the delay, three steps decide the gain:
//!
//! 1. Every frame asks for the gain that brings its loudest channel to the
//!    ceiling, or for 1 when it is below it already.
//! 2. The lowest of these over `x` and everything that entered after it holds
//!    the gain down from the moment a peak is seen until it has left.
//! 3. The average of the last such lowest values turns the sudden drop into a
//!    ramp, which is at its lowest exactly when the peak leaves.
//!
//! Every value in that average comes from a window that contains `x`, so none
//! is above what `x` asked for, and neither is their average. After a peak the
//! gain rises slowly, because a gain that jumps back is heard as pumping.

/// The largest magnitude a sample leaves the limiter with. Just below full
/// scale, to leave room for what a converter makes of the samples in between.
pub(crate) const CEILING: f32 = 0.98;

/// How far the limiter looks ahead, which is how much later the sound is.
const LOOKAHEAD_MS: u64 = 5;
/// Time in which the gain makes up about two thirds of what is missing to 1.
const RELEASE_MS: f64 = 100.0;
/// Below this distance to 1 the gain goes on in a straight line: the curve of
/// the release alone would never arrive, and only a gain of exactly 1 leaves
/// the samples as they are.
const RELEASE_END: f32 = 1e-3;

/// The gain 1 in the whole numbers the gains are tracked in. Sums of whole
/// numbers stay exact however long the limiter runs, so a quiet signal always
/// averages to exactly 1.
const ONE: u32 = 1 << 24;

/// A look-ahead peak limiter for interleaved frames with one gain for all
/// their channels, however many there are, so that the sound does not move
/// between the speakers while it is turned down.
pub(crate) struct Limiter {
    /// Samples in a frame.
    channels: usize,
    /// The frames that are held back, the oldest at `delayed_at`.
    delayed: Box<[f32]>,
    delayed_at: usize,
    /// Candidates for the lowest gain asked for in the window, each with the
    /// number of its frame: oldest and lowest first, towards newer and higher.
    lows: Box<[(u32, u64)]>,
    lows_head: usize,
    lows_len: usize,
    /// The lowest gain of each of the last frames, as many as the window has.
    held: Box<[u32]>,
    held_at: usize,
    held_sum: u64,
    /// What `held_sum` is while nothing is turned down.
    held_full: f64,
    /// Number of the frame that enters next.
    frame: u64,
    gain: f32,
    /// Share of the missing gain that comes back with every frame.
    release: f32,
    /// The least the gain rises by in a frame.
    release_floor: f32,
}

impl Limiter {
    /// A limiter for frames of `channels` samples.
    pub(crate) fn new(sample_rate: u32, channels: usize) -> Self {
        let channels = channels.max(1);
        let rate = u64::from(sample_rate.max(1));
        let lookahead = ((rate * LOOKAHEAD_MS + 500) / 1000).max(1) as usize;
        let window = lookahead + 1;
        let release = (1.0 - (-1000.0 / (RELEASE_MS * rate as f64)).exp()) as f32;
        Self {
            channels,
            delayed: vec![0.0; lookahead * channels].into(),
            delayed_at: 0,
            lows: vec![(ONE, 0); window].into(),
            lows_head: 0,
            lows_len: 0,
            held: vec![ONE; window].into(),
            held_at: 0,
            held_sum: window as u64 * u64::from(ONE),
            held_full: window as f64 * f64::from(ONE),
            frame: 0,
            gain: 1.0,
            release,
            release_floor: release * RELEASE_END,
        }
    }

    /// By how many frames the output is behind the input.
    #[cfg(test)]
    pub(crate) fn delay(&self) -> usize {
        self.delayed.len() / self.channels
    }

    /// Replaces interleaved frames with the limited frames of a moment ago.
    /// Part of a frame at the end is left as it is.
    pub(crate) fn process(&mut self, samples: &mut [f32]) {
        let (window, channels) = (self.held.len(), self.channels);
        for frame in samples.chunks_exact_mut(channels) {
            // The loudest channel of the frame decides for all of them.
            let mut peak = 0.0_f32;
            for sample in frame.iter_mut() {
                *sample = clean(*sample);
                peak = peak.max(sample.abs());
            }
            let lowest = self.lowest(asked(peak));

            self.held_sum = self.held_sum + u64::from(lowest) - u64::from(self.held[self.held_at]);
            self.held[self.held_at] = lowest;
            self.held_at = (self.held_at + 1) % window;
            let smooth = (self.held_sum as f64 / self.held_full) as f32;

            let risen = self.gain + ((1.0 - self.gain) * self.release).max(self.release_floor);
            self.gain = smooth.min(risen).min(1.0);

            let at = self.delayed_at * channels;
            self.delayed_at = (self.delayed_at + 1) % (self.delayed.len() / channels);
            let held_back = &mut self.delayed[at..at + channels];
            for (sample, delayed) in frame.iter_mut().zip(held_back) {
                // The gain is right except for the rounding of the last
                // digit, which could still land a hair above the ceiling.
                *sample =
                    (std::mem::replace(delayed, *sample) * self.gain).clamp(-CEILING, CEILING);
            }
        }
    }

    /// Takes what the entering frame asks for and returns the lowest that it
    /// and the frames still held back ask for.
    fn lowest(&mut self, asked: u32) -> u32 {
        let window = self.lows.len();
        // A candidate whose frame has left the delay does not count any more.
        while self.lows_len > 0 && self.lows[self.lows_head].1 + window as u64 <= self.frame {
            self.lows_head = (self.lows_head + 1) % window;
            self.lows_len -= 1;
        }
        // One that is not lower than the new frame can never be the lowest
        // again: the new frame stays longer.
        while self.lows_len > 0
            && self.lows[(self.lows_head + self.lows_len - 1) % window].0 >= asked
        {
            self.lows_len -= 1;
        }
        self.lows[(self.lows_head + self.lows_len) % window] = (asked, self.frame);
        self.lows_len += 1;
        self.frame += 1;
        self.lows[self.lows_head].0
    }
}

/// A sample that is not a number has no loudness to limit, and one multiplied
/// by any gain would stay what it is. It is played as silence.
fn clean(sample: f32) -> f32 {
    if sample.is_finite() { sample } else { 0.0 }
}

/// The gain that brings a frame with this peak to the ceiling, rounded down.
fn asked(peak: f32) -> u32 {
    if peak <= CEILING {
        return ONE;
    }
    (f64::from(CEILING) / f64::from(peak) * f64::from(ONE)) as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MAX_GAIN;

    const RATE: u32 = 48_000;
    const DELAY: usize = 240;

    /// Numbers that look random and are the same in every run.
    struct Noise(u32);

    impl Noise {
        /// The next number, `-1.0..=1.0`.
        fn next(&mut self) -> f32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 17;
            self.0 ^= self.0 << 5;
            (self.0 >> 8) as f32 / 8_388_607.5 - 1.0
        }

        fn samples(&mut self, count: usize, scale: f32) -> Vec<f32> {
            (0..count).map(|_| self.next() * scale).collect()
        }
    }

    /// Runs `input` through a new limiter, in pieces of changing size as a
    /// device asks for them.
    fn limit(input: &[f32]) -> Vec<f32> {
        let mut limiter = Limiter::new(RATE, 2);
        let mut output = input.to_vec();
        let (mut rest, mut size) = (output.as_mut_slice(), 2);
        while !rest.is_empty() {
            let (piece, later) = rest.split_at_mut(size.min(rest.len()));
            limiter.process(piece);
            rest = later;
            size = (size * 7 + 2) % 1024;
        }
        output
    }

    fn stereo(frames: usize, value: impl Fn(usize) -> (f32, f32)) -> Vec<f32> {
        (0..frames)
            .flat_map(|i| <[f32; 2]>::from(value(i)))
            .collect()
    }

    /// `true` where the output is the input of `DELAY` frames before, bit for bit.
    fn unchanged(input: &[f32], output: &[f32], sample: usize) -> bool {
        output[sample].to_bits() == input[sample - DELAY * 2].to_bits()
    }

    #[test]
    fn looks_five_milliseconds_ahead() {
        for (rate, frames) in [
            (48_000, 240),
            (44_100, 221),
            (96_000, 480),
            (8_000, 40),
            (1, 1),
            (0, 1),
        ] {
            assert_eq!(Limiter::new(rate, 2).delay(), frames);
        }
    }

    #[test]
    fn never_lets_anything_above_the_ceiling() {
        // As loud as it can get: several sources at full scale and full gain.
        let loud = MAX_GAIN * 3.0;
        let mut noise = Noise(1);
        let square = |period: usize| {
            stereo(6000, move |i| {
                if (i / period).is_multiple_of(2) {
                    (loud, loud)
                } else {
                    (-loud, -loud)
                }
            })
        };
        let signals = [
            noise.samples(40_000, loud),
            square(1),
            square(2),
            square(DELAY),
            square(DELAY + 1),
            square(1000),
            // From nothing to everything at once, and staying there.
            stereo(6000, |i| if i < 1000 { (0.0, 0.0) } else { (loud, -loud) }),
            // One channel only, and peaks of a single frame.
            stereo(6000, |i| {
                if i % 700 == 0 {
                    (0.0, f32::MAX)
                } else {
                    (0.3, -0.3)
                }
            }),
            stereo(6000, |i| {
                if i % 3 == 0 {
                    (1e30, 0.5)
                } else {
                    (-1e-30, 0.97)
                }
            }),
            // Just above the ceiling, where the gain is nearly 1.
            stereo(6000, |i| {
                if i % 2 == 0 {
                    (0.980_000_1, -0.99)
                } else {
                    (1.0, 0.98)
                }
            }),
            // Louder and louder, so that every peak is above the one before.
            stereo(6000, |i| (i as f32 * 0.01, 0.0)),
        ];
        for (number, signal) in signals.iter().enumerate() {
            // Silence behind it brings out what is still in the delay.
            let input = [signal.as_slice(), &[0.0; DELAY * 4]].concat();
            for (at, sample) in limit(&input).iter().enumerate() {
                assert!(
                    sample.abs() <= CEILING,
                    "signal {number}, sample {at}: {sample}"
                );
            }
        }
    }

    #[test]
    fn leaves_a_signal_below_the_ceiling_as_it_is_only_later() {
        let mut input = Noise(2).samples(20_000, CEILING);
        // The largest values that still fit, and some that are easy to lose.
        input[100] = CEILING;
        input[101] = -CEILING;
        input[200] = -0.0;
        input[201] = f32::MIN_POSITIVE / 4.0;
        let output = limit(&input);

        assert!(
            output[..DELAY * 2]
                .iter()
                .all(|sample| sample.to_bits() == 0)
        );
        for sample in DELAY * 2..input.len() {
            assert!(unchanged(&input, &output, sample), "sample {sample}");
        }
    }

    #[test]
    fn the_gain_returns_to_one_after_a_burst() {
        let second = RATE as usize * 2;
        let mut input = Noise(3).samples(second * 3, 0.5);
        // Fifty milliseconds of the loudest there is.
        input[second / 2..second / 2 + second / 20].fill(MAX_GAIN * 4.0);
        let output = limit(&input);
        let after = second / 2 + second / 20 + DELAY * 2;

        // Before the burst is seen nothing is changed.
        assert!((DELAY * 2..second / 2).all(|sample| unchanged(&input, &output, sample)));
        // Right behind it the sound is still turned down, and comes back.
        assert!(output[after].abs() < input[after - DELAY * 2].abs() * 0.5);
        let back = (after..output.len())
            .find(|sample| unchanged(&input, &output, *sample) && input[sample - DELAY * 2] != 0.0);
        // Then it is exactly the input again, and stays that.
        let settled = after + second * 3 / 2;
        assert!(back.is_some_and(|sample| sample < settled));
        assert!((settled..output.len()).all(|sample| unchanged(&input, &output, sample)));
    }

    #[test]
    fn turns_down_before_a_peak_and_never_in_a_step() {
        let peak = MAX_GAIN;
        let input = stereo(4000, |i| if i < 2000 { (0.5, 0.5) } else { (peak, peak) });
        let output = limit(&input);
        let gain = |frame: usize| output[frame * 2] / input[(frame - DELAY) * 2];
        let lowest = CEILING / peak;

        // Until the peak is seen the gain is 1.
        assert_eq!(gain(2000 - 1), 1.0);
        // Then it comes down by the same small amount with every frame ...
        let step = (1.0 - lowest) / (DELAY + 1) as f32;
        for frame in 2000..2000 + DELAY + 1 {
            let change = gain(frame - 1) - gain(frame);
            assert!(
                (change - step).abs() < step * 0.01 + 1e-6,
                "frame {frame}: {change}"
            );
        }
        // ... and is down when the peak comes out of the delay.
        assert!((gain(2000 + DELAY) - lowest).abs() < 1e-6);
        assert!(
            ((2000 + DELAY) * 2..output.len())
                .all(|sample| (output[sample] - CEILING).abs() < 1e-6)
        );
    }

    #[test]
    fn comes_back_slowly_after_a_peak() {
        let input = stereo(RATE as usize, |i| {
            if i < 100 {
                (MAX_GAIN, MAX_GAIN)
            } else {
                (0.5, 0.5)
            }
        });
        let output = limit(&input);
        let gain = |frame: usize| output[frame * 2] / 0.5;
        let lowest = CEILING / MAX_GAIN;
        let gone = 100 + DELAY;

        assert!((gain(gone) - lowest).abs() < 1e-3);
        // A tenth of a second later about two thirds of the way are done.
        let later = gain(gone + RATE as usize / 10);
        let expected = 1.0 - (1.0 - lowest) / std::f32::consts::E;
        assert!(
            (later - expected).abs() < 0.01,
            "{later} instead of {expected}"
        );
        // It only rises, and never by much at once.
        for frame in gone + 1..RATE as usize {
            let change = gain(frame) - gain(frame - 1);
            assert!((0.0..1e-3).contains(&change), "frame {frame}: {change}");
        }
    }

    #[test]
    fn a_loud_tone_stays_a_tone() {
        let tone =
            |i: usize| (i as f32 * std::f32::consts::TAU * 1000.0 / RATE as f32).sin() * MAX_GAIN;
        let input = stereo(RATE as usize / 2, |i| (tone(i), tone(i)));
        let output = limit(&input);
        // Once the gain has settled it stands still, which leaves the shape of
        // the wave alone.
        let gains: Vec<f32> = (RATE as usize / 4..RATE as usize / 2)
            .filter(|frame| input[(frame - DELAY) * 2].abs() > 1.0)
            .map(|frame| output[frame * 2] / input[(frame - DELAY) * 2])
            .collect();
        let (low, high) = gains
            .iter()
            .fold((f32::MAX, f32::MIN), |(low, high), gain| {
                (low.min(*gain), high.max(*gain))
            });
        assert!(high - low < 1e-4, "{low} to {high}");
        assert!((high - CEILING / MAX_GAIN).abs() < 1e-3);
    }

    #[test]
    fn turns_both_channels_down_alike() {
        let input = stereo(4000, |_| (MAX_GAIN, -0.4));
        let output = limit(&input);
        for frame in 2000..4000 {
            let (left, right) = (output[frame * 2], output[frame * 2 + 1]);
            assert!((left - CEILING).abs() < 1e-6);
            assert!((right / left - -0.4 / MAX_GAIN).abs() < 1e-6);
        }
    }

    #[test]
    fn turns_all_channels_down_by_the_same_factor_however_many_there_are() {
        const FRAMES: usize = 4000;
        for channels in [1, 2, 6, 8] {
            // Every channel at a level of its own. The peak is in one channel
            // only, in each of them in turn: whichever it is, it turns all of
            // them down, or the sound would move between the speakers.
            let level =
                |at: usize| 0.1 * (at + 1) as f32 * if at.is_multiple_of(2) { 1.0 } else { -1.0 };
            for loud in 0..channels {
                let mut input: Vec<f32> = (0..FRAMES * channels)
                    .map(|sample| level(sample % channels))
                    .collect();
                for frame in 1500..2500 {
                    input[frame * channels + loud] = MAX_GAIN * 2.0;
                }
                let mut limiter = Limiter::new(RATE, channels);
                // As late in frames as with two channels.
                assert_eq!(limiter.delay(), DELAY);
                let mut output = input.clone();
                for piece in output.chunks_mut(channels * 37) {
                    limiter.process(piece);
                }

                for frame in DELAY..FRAMES {
                    let played = &output[frame * channels..][..channels];
                    let made = &input[(frame - DELAY) * channels..][..channels];
                    let factor = played[loud] / made[loud];
                    assert!(factor <= 1.0);
                    for (played, made) in played.iter().zip(made) {
                        assert!(played.abs() <= CEILING);
                        assert!(
                            (played - made * factor).abs() <= 1e-6,
                            "{channels} channels, peak in {loud}, frame {frame}"
                        );
                    }
                }
                // Long before the peak nothing is touched, and while it
                // leaves it is at the ceiling, with the others as far below
                // their level as it is below its own.
                let quiet = 1000 * channels;
                assert_eq!(output[quiet..quiet + channels], input[..channels]);
                let peak = &output[(2000 + DELAY) * channels..][..channels];
                assert!((peak[loud] - CEILING).abs() < 1e-6);
                for at in (0..channels).filter(|at| *at != loud) {
                    let expected = level(at) * CEILING / (MAX_GAIN * 2.0);
                    assert!((peak[at] - expected).abs() < 1e-6);
                }
            }
        }
    }

    #[test]
    fn channels_that_are_silent_change_nothing_for_the_others() {
        // Two channels of noise far above the ceiling, alone and as the
        // front pair of eight: what leaves in them is the same, bit for bit.
        let input = Noise(6).samples(20_000, MAX_GAIN);
        let mut wide = vec![0.0; input.len() * 4];
        let pairs = input.as_chunks::<2>().0;
        for (frame, pair) in wide.as_chunks_mut::<8>().0.iter_mut().zip(pairs) {
            frame[..2].copy_from_slice(pair);
        }
        Limiter::new(RATE, 8).process(&mut wide);
        let stereo = limit(&input);
        let pairs = stereo.as_chunks::<2>().0;
        for (frame, pair) in wide.as_chunks::<8>().0.iter().zip(pairs) {
            assert_eq!(frame[..2], *pair);
            assert_eq!(frame[2..], [0.0; 6]);
        }
        // A limiter without channels is one with a single channel.
        let mut mono = [3.0; 2000];
        Limiter::new(RATE, 0).process(&mut mono);
        assert!(mono.iter().all(|sample| (0.0..=CEILING).contains(sample)));
    }

    #[test]
    fn plays_what_is_not_a_number_as_silence() {
        let mut input = Noise(4).samples(6000, 0.5);
        let wrong = [
            (1000, f32::NAN),
            (1001, f32::INFINITY),
            (2000, f32::NEG_INFINITY),
            (3001, -f32::NAN),
        ];
        for (sample, value) in wrong {
            input[sample] = value;
        }
        let output = limit(&input);
        assert!(output.iter().all(|sample| sample.is_finite()));
        for sample in DELAY * 2..input.len() {
            match wrong.iter().find(|(at, _)| at + DELAY * 2 == sample) {
                Some(_) => assert_eq!(output[sample], 0.0),
                // Nothing around it is touched or turned down.
                None => assert!(unchanged(&input, &output, sample), "sample {sample}"),
            }
        }

        let nothing = limit(&[f32::NAN; 4000]);
        assert!(nothing.iter().all(|sample| *sample == 0.0));
    }

    #[test]
    fn does_not_depend_on_how_the_sound_is_cut_into_pieces() {
        let input = Noise(5).samples(30_000, MAX_GAIN);
        let mut whole = input.clone();
        Limiter::new(RATE, 2).process(&mut whole);
        assert_eq!(limit(&input), whole);

        let mut frames = input.clone();
        let mut limiter = Limiter::new(RATE, 2);
        for frame in frames.as_chunks_mut::<2>().0 {
            limiter.process(frame);
        }
        assert_eq!(frames, whole);
    }
}
