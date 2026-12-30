//! The gain of one source, changed without a step.

use crate::MAX_GAIN;

/// How long a change of the gain takes. A step in the gain is a step in the
/// signal, which is heard as a click on every move of a slider.
const RAMP_MS: u32 = 10;

/// What a gain given by the caller is played with: a gain that is not a number
/// could only become noise, so it counts as silence.
pub(crate) fn sanitize(gain: f32) -> f32 {
    if gain.is_finite() {
        gain.clamp(0.0, MAX_GAIN)
    } else {
        0.0
    }
}

/// A gain that moves to its target in a straight line.
pub(crate) struct Gain {
    current: f32,
    target: f32,
    /// What `current` changes by with every frame of the ramp.
    step: f32,
    /// Frames until `target` is reached; zero when it is.
    left: u32,
    /// Frames one ramp takes.
    ramp: u32,
}

impl Gain {
    /// Starts at `gain` right away: a new source has no old level to come from.
    pub(crate) fn new(gain: f32, sample_rate: u32) -> Self {
        let gain = sanitize(gain);
        let ramp = (u64::from(sample_rate) * u64::from(RAMP_MS) / 1000)
            .clamp(1, u64::from(u32::MAX)) as u32;
        Self {
            current: gain,
            target: gain,
            step: 0.0,
            left: 0,
            ramp,
        }
    }

    /// Sets where the gain moves to, from wherever it is now.
    pub(crate) fn set(&mut self, gain: f32) {
        let target = sanitize(gain);
        // The same target again must not stretch a ramp that is under way.
        if target == self.target {
            return;
        }
        self.target = target;
        self.step = (target - self.current) / self.ramp as f32;
        self.left = self.ramp;
    }

    /// Whether the gain has arrived at nothing: whatever it is applied to
    /// from now on is silence, until it is set again.
    pub(crate) fn is_zero(&self) -> bool {
        self.left == 0 && self.current == 0.0
    }

    /// Multiplies interleaved frames of `channels` samples with the gain,
    /// moving it on by one step per frame: every channel of a frame gets the
    /// same gain, whatever their number, so a ramp takes as long on a device
    /// with eight channels as on one with two.
    pub(crate) fn apply(&mut self, samples: &mut [f32], channels: usize) {
        for frame in samples.chunks_exact_mut(channels.max(1)) {
            if self.left > 0 {
                self.left -= 1;
                // Counted back from the target, not added up step by step: the
                // rounding of many additions would miss the target.
                self.current = self.target - self.step * self.left as f32;
            }
            for sample in frame {
                *sample *= self.current;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;
    const RAMP: usize = 480;

    /// The gain of each of the next `frames` frames.
    fn gains(gain: &mut Gain, frames: usize) -> Vec<f32> {
        let mut stereo = vec![1.0; frames * 2];
        gain.apply(&mut stereo, 2);
        for frame in stereo.as_chunks::<2>().0 {
            assert_eq!(frame[0], frame[1]);
        }
        stereo.iter().step_by(2).copied().collect()
    }

    #[test]
    fn limits_what_the_caller_gives() {
        assert_eq!(sanitize(1.5), 1.5);
        assert_eq!(sanitize(0.0), 0.0);
        assert_eq!(sanitize(MAX_GAIN), MAX_GAIN);
        assert_eq!(sanitize(MAX_GAIN + 0.1), MAX_GAIN);
        assert_eq!(sanitize(-0.5), 0.0);
        for wrong in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(sanitize(wrong), 0.0);
        }
    }

    #[test]
    fn a_new_source_starts_at_its_gain() {
        assert_eq!(gains(&mut Gain::new(2.0, RATE), 3), [2.0; 3]);
        assert_eq!(gains(&mut Gain::new(f32::NAN, RATE), 3), [0.0; 3]);
        assert_eq!(gains(&mut Gain::new(100.0, RATE), 1), [MAX_GAIN]);
    }

    #[test]
    fn multiplies_both_channels() {
        let mut stereo = [0.5, -0.25, 0.1, 0.0];
        Gain::new(2.0, RATE).apply(&mut stereo, 2);
        assert_eq!(stereo, [1.0, -0.5, 0.2, 0.0]);
    }

    #[test]
    fn a_ramp_counts_frames_whatever_the_number_of_channels() {
        for channels in [1, 2, 6, 8] {
            let mut gain = Gain::new(0.0, RATE);
            gain.set(2.0);
            // A sample that differs from channel to channel, in every frame.
            let frame: Vec<f32> = (0..channels).map(|at| 0.125 * (at + 1) as f32).collect();
            let mut samples = frame.repeat(RAMP + 20);
            gain.apply(&mut samples, channels);
            for (number, played) in samples.chunks_exact(channels).enumerate() {
                // The gain of the frame, read from its first channel, is the
                // gain of all its channels.
                let factor = played[0] / frame[0];
                for (played, sample) in played.iter().zip(&frame) {
                    assert_eq!(*played, sample * factor, "{channels} channels");
                }
                // And it arrives after as many frames as with two channels.
                let expected = 2.0 * (number + 1).min(RAMP) as f32 / RAMP as f32;
                assert!((factor - expected).abs() < 1e-5, "{number}: {factor}");
            }
            assert_eq!(samples[samples.len() - 1], frame[channels - 1] * 2.0);
        }
        // Part of a frame at the end is left as it is, and moves nothing on.
        let mut gain = Gain::new(2.0, RATE);
        let mut samples = [0.5; 8];
        gain.apply(&mut samples, 6);
        assert_eq!(samples, [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.5, 0.5]);
    }

    #[test]
    fn a_change_is_a_ramp_and_never_a_step() {
        for (from, to) in [(1.0, 2.0), (2.0, 0.5), (0.0, MAX_GAIN), (MAX_GAIN, 0.0)] {
            let mut gain = Gain::new(from, RATE);
            gain.set(to);
            let ramp = gains(&mut gain, RAMP);
            let step = (to - from) / RAMP as f32;

            let mut before = from;
            for now in &ramp {
                // Every frame moves by the same small amount, towards the target.
                assert!(
                    (now - before - step).abs() <= 1e-5,
                    "{from} to {to}: {before} then {now}"
                );
                before = *now;
            }
            assert_eq!(ramp[RAMP - 1], to);
            assert_eq!(gains(&mut gain, 100), [to; 100]);
        }
    }

    #[test]
    fn the_ramp_takes_ten_milliseconds_at_any_rate() {
        for (rate, frames) in [(48_000, 480), (44_100, 441), (192_000, 1920), (8_000, 80)] {
            let mut gain = Gain::new(0.0, rate);
            gain.set(1.0);
            let ramp = gains(&mut gain, frames + 1);
            assert!(ramp[frames - 2] < 1.0);
            assert_eq!(ramp[frames - 1..], [1.0, 1.0]);
        }
        // A rate too low for a ramp still gets one frame of it, not a division by zero.
        let mut gain = Gain::new(0.0, 1);
        gain.set(1.0);
        assert_eq!(gains(&mut gain, 2), [1.0, 1.0]);
    }

    #[test]
    fn says_when_it_has_arrived_at_nothing() {
        assert!(Gain::new(0.0, RATE).is_zero());
        assert!(Gain::new(f32::NAN, RATE).is_zero());
        let mut gain = Gain::new(1.0, RATE);
        assert!(!gain.is_zero());
        gain.set(0.0);
        // On its way down it still lets sound through.
        assert!(!gain.is_zero());
        gains(&mut gain, RAMP - 1);
        assert!(!gain.is_zero());
        gains(&mut gain, 1);
        assert!(gain.is_zero());
        gain.set(0.5);
        assert!(!gain.is_zero(), "on its way up again");
    }

    #[test]
    fn a_new_target_continues_from_where_the_gain_is() {
        let mut gain = Gain::new(1.0, RATE);
        gain.set(3.0);
        let reached = *gains(&mut gain, RAMP / 2).last().unwrap();
        assert!((reached - 2.0).abs() < 1e-3);

        gain.set(1.0);
        let back = gains(&mut gain, RAMP);
        assert!((back[0] - reached).abs() < 0.01);
        assert_eq!(back[RAMP - 1], 1.0);
        assert!(back.windows(2).all(|pair| pair[1] <= pair[0]));
    }

    #[test]
    fn the_same_target_again_changes_nothing() {
        let mut once = Gain::new(1.0, RATE);
        let mut often = Gain::new(1.0, RATE);
        once.set(2.0);
        often.set(2.0);
        let mut heard = (Vec::new(), Vec::new());
        for _ in 0..RAMP / 10 + 5 {
            heard.0.extend(gains(&mut once, 10));
            heard.1.extend(gains(&mut often, 10));
            // As a slider does that reports its value more often than it moves.
            often.set(2.0);
        }
        assert_eq!(heard.0, heard.1);
    }

    #[test]
    fn works_across_buffers_of_any_size() {
        let mut whole = Gain::new(0.5, RATE);
        let mut pieces = Gain::new(0.5, RATE);
        whole.set(1.5);
        pieces.set(1.5);
        let expected = gains(&mut whole, 600);
        let mut heard = Vec::new();
        for size in [1, 7, 100, 250, 242] {
            heard.extend(gains(&mut pieces, size));
        }
        assert_eq!(heard, expected);
    }
}
