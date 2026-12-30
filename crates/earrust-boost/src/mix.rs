//! The mix of all sources, in the layout the device plays.
//!
//! The sources arrive in that layout already: every capture is asked for the
//! channels of the device, see [`crate::format::capture_format`]. So a
//! channel of a source is added to the same channel of the mix, whatever
//! their number, and nothing is converted from one layout into another.
//!
//! Everything here is plain arithmetic on samples: what a capture delivered
//! goes in, what the device is to play comes out. The threads, the devices and
//! Windows are elsewhere, so all of it can be tested without a sound.

use crate::fifo::Fifo;
use crate::gain::Gain;
use crate::limiter::Limiter;

/// Sound a source keeps waiting after the device took its share. A packet that
/// arrives a little late is played from this instead of being heard as a gap.
const RESERVE_MS: u64 = 10;
/// Room above the amount a source starts with before waiting sound counts as
/// late and is thrown away.
const SLACK_MS: u64 = 20;
/// Frames that are mixed in one go, which bounds the buffers used for it.
const BLOCK: usize = 256;

/// One source in the mix.
struct Voice {
    pid: u32,
    fifo: Fifo,
    gain: Gain,
    /// Whether the source was released: nothing more is taken for it, and
    /// what it holds is played while its gain goes down to nothing.
    leaving: bool,
}

impl Voice {
    /// Whether a released source has nothing left that could be heard.
    fn has_left(&self) -> bool {
        self.leaving && (self.gain.is_zero() || self.fifo.is_empty())
    }
}

/// Adds the sound of the sources up to what the device plays.
pub(crate) struct Mixer {
    sample_rate: u32,
    /// Channels of the device, which are those of every source.
    channels: usize,
    /// Frames a source collects before it is heard.
    priming: usize,
    /// Most frames a source may have waiting.
    limit: usize,
    voices: Vec<Voice>,
    limiter: Limiter,
    /// Where one block of one source passes through, as large as a block of
    /// the device from the start, so that mixing never asks for memory.
    one: Box<[f32]>,
}

impl Mixer {
    /// A mixer for a device with this format that asks for about `period`
    /// frames at a time.
    pub(crate) fn new(sample_rate: u32, channels: usize, period: usize) -> Self {
        let channels = channels.max(1);
        let frames = |ms: u64| (u64::from(sample_rate) * ms / 1000) as usize;
        // A source starts when one share for the device and the reserve are
        // there. Starting with the share alone would leave nothing behind,
        // and the first packet that is late by a moment would be a gap.
        let priming = period + frames(RESERVE_MS);
        Self {
            sample_rate,
            channels,
            priming,
            limit: priming + frames(SLACK_MS),
            voices: Vec::new(),
            limiter: Limiter::new(sample_rate, channels),
            one: vec![0.0; BLOCK * channels].into(),
        }
    }

    /// Adds a source that plays at `gain` from its first frame on. What an
    /// earlier source of this process still fades out with, see
    /// [`Self::release`], is not touched.
    ///
    /// This asks for memory on the thread that plays: the queue of the
    /// source, as many frames of the device as a source may have waiting.
    /// It does so once for every arming, and not when a packet arrives or
    /// the device asks for sound.
    pub(crate) fn add(&mut self, pid: u32, gain: f32) {
        self.voices
            .retain(|voice| voice.leaving || voice.pid != pid);
        let (fifo, gain) = (
            Fifo::new(self.channels, self.priming, self.limit),
            Gain::new(gain, self.sample_rate),
        );
        self.voices.push(Voice {
            pid,
            fifo,
            gain,
            leaving: false,
        });
    }

    /// Takes a source out at once, with everything it holds and everything
    /// that still fades out for its process.
    pub(crate) fn remove(&mut self, pid: u32) {
        self.voices.retain(|voice| voice.pid != pid);
    }

    /// Ends a source without a click: it takes nothing more, and the few
    /// milliseconds it holds are played while its gain goes down to nothing.
    /// After that it is gone. Cut off instead, a sound would end in a step,
    /// which is heard.
    pub(crate) fn release(&mut self, pid: u32) {
        if let Some(voice) = self.voice(pid) {
            voice.leaving = true;
            voice.gain.set(0.0);
        }
    }

    /// Moves the gain of a source to `gain`, without a step.
    pub(crate) fn set_gain(&mut self, pid: u32, gain: f32) {
        if let Some(voice) = self.voice(pid) {
            voice.gain.set(gain);
        }
    }

    /// Takes interleaved frames that a source delivered, in the layout of
    /// the device.
    pub(crate) fn push(&mut self, pid: u32, samples: &[f32]) {
        if let Some(voice) = self.voice(pid) {
            voice.fifo.push(samples);
        }
    }

    /// Takes frames that a source delivered as silence.
    pub(crate) fn push_silence(&mut self, pid: u32, frames: usize) {
        if let Some(voice) = self.voice(pid) {
            voice.fifo.push_silence(frames);
        }
    }

    /// Fills `out`, interleaved frames in the layout of the device, with the
    /// next part of the limited mix. Returns `true` when all of it is silence.
    pub(crate) fn render(&mut self, out: &mut [f32]) -> bool {
        let (mut silent, channels) = (true, self.channels);
        for block in out.chunks_mut(BLOCK * channels) {
            // Mixed where it is played. Part of a frame at the end is not a
            // frame of the device, and stays silent.
            let whole = block.len() / channels * channels;
            block.fill(0.0);
            let mix = &mut block[..whole];
            for voice in &mut self.voices {
                let one = &mut self.one[..whole];
                voice.fifo.pop(one);
                voice.gain.apply(one, channels);
                for (sum, sample) in mix.iter_mut().zip(one.iter()) {
                    *sum += *sample;
                }
            }
            self.voices.retain(|voice| !voice.has_left());
            self.limiter.process(mix);
            silent &= block.iter().all(|sample| *sample == 0.0);
        }
        silent
    }

    /// The source of a process, which is not one that was released.
    fn voice(&mut self, pid: u32) -> Option<&mut Voice> {
        self.voices
            .iter_mut()
            .find(|voice| voice.pid == pid && !voice.leaving)
    }

    #[cfg(test)]
    fn delay(&self) -> usize {
        self.limiter.delay()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MAX_GAIN;
    use crate::limiter::CEILING;

    const RATE: u32 = 48_000;
    /// What a device asks for at a time, and what a capture delivers at a time.
    const PERIOD: usize = 480;

    fn mixer(channels: usize) -> Mixer {
        Mixer::new(RATE, channels, PERIOD)
    }

    /// The next `frames` frames the device would play.
    fn play(mixer: &mut Mixer, frames: usize) -> Vec<f32> {
        // Filled with something else, to see that every sample is written.
        let mut out = vec![9.0; frames * mixer.channels];
        mixer.render(&mut out);
        out
    }

    /// Stereo frames `from..to` that each carry their number, small enough to
    /// stay far below the ceiling.
    fn numbered(from: usize, to: usize) -> Vec<f32> {
        (from..to)
            .flat_map(|i| [(i + 1) as f32 * 1e-5, (i + 1) as f32 * -1e-5])
            .collect()
    }

    fn constant(frames: usize, left: f32, right: f32) -> Vec<f32> {
        [left, right].repeat(frames)
    }

    /// Frames `from..to` of `channels` samples that each carry the number of
    /// their frame and, as their sign and a second digit, of their channel.
    fn wide(channels: usize, from: usize, to: usize) -> Vec<f32> {
        (from..to)
            .flat_map(|frame| {
                (0..channels).map(move |at| {
                    let sign = if at.is_multiple_of(2) { 1.0 } else { -1.0 };
                    sign * ((frame + 1) as f32 * 1e-5 + (at + 1) as f32 * 1e-2)
                })
            })
            .collect()
    }

    /// Plays `rounds` periods of a source that delivers a constant signal on
    /// time, and returns what the device got.
    fn run(mixer: &mut Mixer, pid: u32, rounds: usize, left: f32, right: f32) -> Vec<f32> {
        let mut heard = Vec::new();
        for _ in 0..rounds {
            mixer.push(pid, &constant(PERIOD, left, right));
            heard.extend(play(mixer, PERIOD));
        }
        heard
    }

    #[test]
    fn plays_silence_without_sources() {
        let mut mixer = mixer(2);
        let mut out = vec![9.0; 2000];
        assert!(mixer.render(&mut out));
        assert_eq!(out, vec![0.0; 2000]);
        assert!(mixer.render(&mut []));
    }

    #[test]
    fn plays_a_source_at_gain_one_as_it_is() {
        let mut mixer = mixer(2);
        mixer.add(7, 1.0);
        mixer.push(7, &numbered(0, 1920));
        let heard = play(&mut mixer, 1920);
        let delay = mixer.delay();
        assert_eq!(heard[..delay * 2], vec![0.0; delay * 2]);
        assert_eq!(heard[delay * 2..], numbered(0, 1920 - delay));
    }

    #[test]
    fn collects_a_reserve_that_covers_a_late_packet() {
        let mut mixer = mixer(2);
        mixer.add(7, 1.0);
        let mut heard = Vec::new();

        // One packet is what the device takes at once: nothing would be left.
        mixer.push(7, &numbered(0, PERIOD));
        assert_eq!(play(&mut mixer, PERIOD), vec![0.0; PERIOD * 2]);
        mixer.push(7, &numbered(PERIOD, PERIOD * 2));
        heard.extend(play(&mut mixer, PERIOD));
        // The next packet is late, and comes together with the one after it.
        heard.extend(play(&mut mixer, PERIOD));
        mixer.push(7, &numbered(PERIOD * 2, PERIOD * 3));
        mixer.push(7, &numbered(PERIOD * 3, PERIOD * 4));
        heard.extend(play(&mut mixer, PERIOD));

        let delay = mixer.delay();
        assert_eq!(heard[delay * 2..], numbered(0, PERIOD * 3 - delay));
    }

    #[test]
    fn does_not_play_sound_that_waited_too_long() {
        let mut mixer = mixer(2);
        mixer.add(7, 1.0);
        // A second of sound arrives at once, as after a pause of this thread.
        for packet in 0..100 {
            mixer.push(7, &numbered(packet * PERIOD, (packet + 1) * PERIOD));
        }
        let heard = play(&mut mixer, PERIOD);
        let first = heard.iter().position(|sample| *sample != 0.0).unwrap();
        let newest = 100 * PERIOD;
        let age = newest - (heard[first] / 1e-5).round() as usize + 1;
        // 40 ms is the most that waits, and what is played is from the end.
        assert!(age <= 1920, "{age} frames old");
    }

    #[test]
    fn adds_the_sources_up_each_with_its_gain() {
        let mut mixer = mixer(2);
        mixer.add(1, 1.0);
        mixer.add(2, 2.0);
        let mut heard = Vec::new();
        for _ in 0..6 {
            mixer.push(1, &constant(PERIOD, 0.1, -0.1));
            mixer.push(2, &constant(PERIOD, 0.2, 0.05));
            heard = play(&mut mixer, PERIOD);
        }
        for frame in heard.as_chunks::<2>().0 {
            assert!(
                (frame[0] - 0.5).abs() < 1e-6 && (frame[1] - 0.0).abs() < 1e-6,
                "{frame:?}"
            );
        }
    }

    #[test]
    fn stays_below_the_ceiling_with_everything_at_its_loudest() {
        let mut mixer = mixer(2);
        let mut heard = Vec::new();
        for pid in 1..=3 {
            mixer.add(pid, MAX_GAIN);
        }
        for round in 0..40 {
            // Full scale from one moment to the next, and its sign turning.
            let level = if round % 7 < 3 { 1.0 } else { -1.0 };
            for pid in 1..=3 {
                mixer.push(pid, &constant(PERIOD, level, -level));
            }
            heard.extend(play(&mut mixer, PERIOD));
        }
        assert!(heard.iter().all(|sample| sample.abs() <= CEILING));
        // It is limited, not silenced.
        assert!(
            heard[heard.len() - PERIOD..]
                .iter()
                .all(|sample| sample.abs() > 0.97)
        );
    }

    #[test]
    fn moves_the_gain_without_a_gap_and_without_a_step() {
        let mut mixer = mixer(2);
        mixer.add(7, 1.0);
        let before = run(&mut mixer, 7, 6, 0.1, 0.1);
        assert!(
            before[before.len() - PERIOD..]
                .iter()
                .all(|sample| *sample == 0.1)
        );

        mixer.set_gain(7, 2.0);
        let after = run(&mut mixer, 7, 4, 0.1, 0.1);
        let mut last = 0.1;
        for sample in after.iter().step_by(2) {
            // Never back to silence, and never more than a ramp allows.
            assert!((0.1..=0.2).contains(sample));
            assert!(
                (sample - last).abs() <= 0.1 / 480.0 + 1e-6,
                "{last} then {sample}"
            );
            last = *sample;
        }
        assert_eq!(last, 0.2);
    }

    #[test]
    fn a_wrong_gain_is_silence_and_too_much_is_the_most() {
        let mut mixer = mixer(2);
        mixer.add(1, f32::NAN);
        assert!(
            run(&mut mixer, 1, 8, 0.1, 0.1)
                .iter()
                .all(|sample| *sample == 0.0)
        );

        mixer.set_gain(1, f32::INFINITY);
        assert!(
            run(&mut mixer, 1, 8, 0.1, 0.1)
                .iter()
                .all(|sample| *sample == 0.0)
        );

        mixer.set_gain(1, 1000.0);
        let heard = run(&mut mixer, 1, 8, 0.1, 0.1);
        assert!((heard[heard.len() - 1] - 0.1 * MAX_GAIN).abs() < 1e-6);
    }

    #[test]
    fn plays_every_channel_of_a_source_in_the_channel_it_came_in() {
        for channels in [1, 2, 6, 8] {
            let mut mixer = mixer(channels);
            mixer.add(7, 1.0);
            // Every sample says which frame and which channel it belongs to.
            mixer.push(7, &wide(channels, 0, 1920));
            let heard = play(&mut mixer, 1920);
            let delay = mixer.delay() * channels;
            assert_eq!(heard[..delay], vec![0.0; delay], "{channels} channels");
            // Late by what the limiter holds back, and otherwise as it came:
            // nothing is moved to another channel, folded or left out, also
            // not across the blocks it is mixed in.
            assert_eq!(
                heard[delay..],
                wide(channels, 0, 1920)[..heard.len() - delay]
            );
        }
    }

    #[test]
    fn a_sound_in_one_channel_stays_in_that_channel_at_the_gain() {
        for (channels, only) in [(1, 0), (2, 1), (6, 3), (6, 5), (8, 5), (8, 7)] {
            let mut mixer = mixer(channels);
            mixer.add(7, 1.5);
            // Sound for the speaker `only` and for no other, as a film has
            // it for the one in the back. Before captures were asked for the
            // layout of the device, Windows folded it into two channels.
            let mut packet = vec![0.0; PERIOD * channels];
            for frame in packet.chunks_exact_mut(channels) {
                frame[only] = 0.2;
            }
            let mut heard = Vec::new();
            for _ in 0..6 {
                mixer.push(7, &packet);
                heard = play(&mut mixer, PERIOD);
            }
            for frame in heard.chunks_exact(channels) {
                for (at, sample) in frame.iter().enumerate() {
                    let expected = if at == only { 0.3 } else { 0.0 };
                    assert!(
                        (sample - expected).abs() < 1e-6,
                        "channel {at} of {channels}, sound in {only}: {sample}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_peak_in_one_channel_turns_all_of_them_down_alike() {
        let mut mixer = mixer(8);
        mixer.add(7, MAX_GAIN);
        // The side left speaker at full scale, the others at a tenth of it.
        let mut packet = vec![0.1; PERIOD * 8];
        for frame in packet.as_chunks_mut::<8>().0 {
            frame[6] = 1.0;
        }
        let mut heard = Vec::new();
        for _ in 0..8 {
            mixer.push(7, &packet);
            heard = play(&mut mixer, PERIOD);
        }
        for frame in heard.as_chunks::<8>().0 {
            assert!((frame[6] - CEILING).abs() < 1e-5);
            for at in [0, 1, 2, 3, 4, 5, 7] {
                // A tenth of the loud one as before: the picture between the
                // speakers is the one the app made.
                assert!((frame[at] - CEILING * 0.1).abs() < 1e-5, "{at}: {frame:?}");
            }
        }
    }

    #[test]
    fn a_removed_source_stops_and_the_others_play_on() {
        let mut mixer = mixer(2);
        mixer.add(1, 1.0);
        mixer.add(2, 1.0);
        for _ in 0..6 {
            mixer.push(1, &constant(PERIOD, 0.1, 0.1));
            mixer.push(2, &constant(PERIOD, 0.2, 0.2));
            play(&mut mixer, PERIOD);
        }
        mixer.remove(1);
        mixer.push(1, &constant(PERIOD, 0.1, 0.1));
        let heard = run(&mut mixer, 2, 2, 0.2, 0.2);
        assert!(heard[PERIOD * 2..].iter().all(|sample| *sample == 0.2));

        // A source that comes back starts new, with its reserve to collect.
        mixer.add(1, 1.0);
        mixer.push(1, &constant(PERIOD, 0.1, 0.1));
        let heard = run(&mut mixer, 2, 1, 0.2, 0.2);
        assert!(heard.iter().all(|sample| *sample == 0.2));
    }

    #[test]
    fn a_released_source_fades_out_and_takes_nothing_more() {
        let mut mixer = mixer(2);
        mixer.add(7, 2.0);
        let before = run(&mut mixer, 7, 6, 0.1, 0.1);
        assert_eq!(before[before.len() - 1], 0.2);

        mixer.release(7);
        // What arrives for it now is not played, and neither is a new gain.
        mixer.push(7, &constant(PERIOD * 4, 0.5, 0.5));
        mixer.push_silence(7, PERIOD);
        mixer.set_gain(7, MAX_GAIN);
        let after = play(&mut mixer, PERIOD * 4);
        let mut last = 0.2;
        for sample in after.iter().step_by(2) {
            // Down in small steps, never up again and never a jump.
            assert!(
                *sample <= last && last - sample <= 0.2 / 480.0 + 1e-6,
                "{last} then {sample}"
            );
            last = *sample;
        }
        assert_eq!(last, 0.0);
        // It was at nothing within the ramp of a gain and what the limiter
        // holds back.
        let ramp = 480 + mixer.delay();
        assert!(after[ramp * 2..].iter().all(|sample| *sample == 0.0));
        assert!(mixer.voices.is_empty(), "nothing of it is kept");
        mixer.release(7);
        mixer.release(8);
    }

    #[test]
    fn a_source_can_come_back_while_its_old_sound_fades_out() {
        let mut mixer = mixer(2);
        mixer.add(7, 1.0);
        run(&mut mixer, 7, 6, 0.1, 0.1);
        mixer.release(7);
        mixer.add(7, 1.0);
        // The new one collects its reserve; meanwhile the old one is heard.
        mixer.push(7, &constant(PERIOD, 0.4, 0.4));
        let fading = play(&mut mixer, PERIOD);
        assert!(fading.iter().any(|sample| *sample != 0.0));
        assert!(fading.iter().all(|sample| *sample <= 0.1));
        let heard = run(&mut mixer, 7, 6, 0.4, 0.4);
        assert_eq!(heard[heard.len() - 1], 0.4);
        assert_eq!(mixer.voices.len(), 1);

        // Removed, both are cut at once.
        mixer.release(7);
        mixer.add(7, 1.0);
        mixer.remove(7);
        assert!(mixer.voices.is_empty());
    }

    #[test]
    fn says_when_all_it_plays_is_silence() {
        let mut mixer = mixer(2);
        mixer.add(7, 1.0);
        let mut out = vec![0.0; PERIOD * 2];
        assert!(mixer.render(&mut out));

        mixer.push(7, &constant(PERIOD * 2, 0.1, 0.1));
        assert!(!mixer.render(&mut out));
        assert!(!mixer.render(&mut out));
        // The source has run dry; what is still in the limiter comes out.
        assert!(!mixer.render(&mut out));
        assert!(mixer.render(&mut out));

        // A source that delivers silence is silence as well.
        for _ in 0..6 {
            mixer.push_silence(7, PERIOD);
            assert!(mixer.render(&mut out));
        }
    }

    #[test]
    fn ignores_sound_for_a_source_it_does_not_have() {
        let mut mixer = mixer(2);
        mixer.push(7, &constant(PERIOD * 4, 0.5, 0.5));
        mixer.push_silence(7, PERIOD);
        mixer.set_gain(7, 2.0);
        mixer.remove(7);
        assert!(
            play(&mut mixer, PERIOD * 4)
                .iter()
                .all(|sample| *sample == 0.0)
        );
    }

    #[test]
    fn does_not_depend_on_the_size_of_the_buffers() {
        for channels in [1, 2, 6, 8] {
            let feed = |mixer: &mut Mixer| {
                mixer.add(1, 3.0);
                mixer.add(2, 0.5);
                mixer.push(1, &wide(channels, 0, 1500));
                mixer.push(2, &[0.9, -0.9].repeat(600 * channels));
                mixer.set_gain(2, MAX_GAIN);
            };
            let (mut whole, mut pieces) = (mixer(channels), mixer(channels));
            feed(&mut whole);
            feed(&mut pieces);
            let expected = play(&mut whole, 2000);
            let mut heard = Vec::new();
            // Smaller than a block, larger than one, and across their edges.
            for frames in [1, 255, 257, 487, 1000] {
                heard.extend(play(&mut pieces, frames));
            }
            assert_eq!(heard, expected);
            // Something was played, and the limiter had to work for it.
            assert!(expected.iter().any(|sample| sample.abs() > 0.9));
        }
    }

    #[test]
    fn a_buffer_that_ends_in_half_a_frame_is_filled_all_the_same() {
        let mut mixer = mixer(6);
        let mut out = [9.0; 6 * 3 + 4];
        mixer.render(&mut out);
        assert_eq!(out, [0.0; 22]);

        // Also with something to play: whole frames get it, the rest of the
        // buffer is silence.
        mixer.add(7, 1.0);
        mixer.push(7, &[0.25; 6 * 1900]);
        play(&mut mixer, 1000);
        let mut out = [9.0; 6 * 300 + 4];
        assert!(!mixer.render(&mut out));
        assert_eq!(out[..6 * 300], [0.25; 6 * 300]);
        assert_eq!(out[6 * 300..], [0.0; 4]);
    }
}
