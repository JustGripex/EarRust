//! The queue between one capture and the mix.
//!
//! A capture hands over its sound in packets, the device asks for it in pieces
//! of its own, and neither is on time to the millisecond. The queue keeps a
//! small reserve so that a late packet is not heard, and it never lets that
//! reserve grow: sound that waited too long is thrown away instead of played
//! late for the rest of the session.

/// Interleaved frames of one source that wait to be played.
pub(crate) struct Fifo {
    /// Samples in a frame.
    channels: usize,
    /// Ring with room for `limit` frames.
    ring: Box<[f32]>,
    /// Ring position of the oldest frame, in frames.
    head: usize,
    /// Frames held.
    len: usize,
    /// Frames that must be there before the queue starts to give any.
    priming: usize,
    /// Most frames the queue holds after a push.
    limit: usize,
    /// `false` while the queue collects its reserve.
    running: bool,
}

impl Fifo {
    /// A queue for frames of `channels` samples that starts to play once it
    /// holds `priming` frames and never keeps more than `limit`.
    pub(crate) fn new(channels: usize, priming: usize, limit: usize) -> Self {
        let channels = channels.max(1);
        let priming = priming.max(1);
        let limit = limit.max(priming);
        Self {
            channels,
            ring: vec![0.0; limit * channels].into(),
            head: 0,
            len: 0,
            priming,
            limit,
            running: false,
        }
    }

    /// Appends interleaved frames. Part of a frame at the end is left out.
    pub(crate) fn push(&mut self, samples: &[f32]) {
        let channels = self.channels;
        let frames = samples.len() / channels;
        let kept = self.make_room(frames);
        let (first, second) = self.free_parts(kept);
        let newest = &samples[(frames - kept) * channels..frames * channels];
        let (start, rest) = newest.split_at(first.len());
        first.copy_from_slice(start);
        second.copy_from_slice(rest);
        self.len += kept;
    }

    /// Appends frames of silence. A capture reports silence without samples,
    /// but it still is time that passed for this source.
    pub(crate) fn push_silence(&mut self, frames: usize) {
        let kept = self.make_room(frames);
        let (first, second) = self.free_parts(kept);
        first.fill(0.0);
        second.fill(0.0);
        self.len += kept;
    }

    /// Fills `samples` with the oldest frames, and with silence where there
    /// are none to give.
    pub(crate) fn pop(&mut self, samples: &mut [f32]) {
        let channels = self.channels;
        let wanted = samples.len() / channels;
        if !self.running {
            if self.len < self.priming {
                samples.fill(0.0);
                return;
            }
            self.running = true;
        }
        let given = wanted.min(self.len);
        let capacity = self.ring.len() / channels;
        let first = given.min(capacity - self.head);
        let (straight, wrapped) = samples[..given * channels].split_at_mut(first * channels);
        straight.copy_from_slice(&self.ring[self.head * channels..(self.head + first) * channels]);
        wrapped.copy_from_slice(&self.ring[..(given - first) * channels]);
        samples[given * channels..].fill(0.0);
        self.head = (self.head + given) % capacity;
        self.len -= given;
        if given < wanted {
            // Run dry: what follows waits for a reserve again, or every late
            // packet from now on would be a gap.
            self.running = false;
        }
    }

    /// Prepares the queue for `frames` new frames and returns how many of
    /// them, counted from the newest, are to be stored.
    fn make_room(&mut self, frames: usize) -> usize {
        if self.len + frames <= self.limit {
            return frames;
        }
        // Too much is waiting, so the sound would be late. Of everything, the
        // old and the new, only the newest `priming` frames stay.
        let kept = frames.min(self.priming);
        let old = (self.priming - kept).min(self.len);
        self.head = (self.head + self.len - old) % (self.ring.len() / self.channels);
        self.len = old;
        kept
    }

    /// The free room behind the newest frame for `frames` frames, as the one
    /// or two pieces the ring has it in.
    fn free_parts(&mut self, frames: usize) -> (&mut [f32], &mut [f32]) {
        let channels = self.channels;
        let capacity = self.ring.len() / channels;
        let tail = (self.head + self.len) % capacity;
        let first = frames.min(capacity - tail);
        let (wrapped, straight) = self.ring.split_at_mut(tail * channels);
        (
            &mut straight[..first * channels],
            &mut wrapped[..(frames - first) * channels],
        )
    }

    /// Whether no frame waits to be played.
    pub(crate) fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.len
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Stereo frames `from..to`, each with its number on the left and the
    /// negative of it on the right, so that a lost, doubled or swapped frame
    /// shows.
    fn frames(from: usize, to: usize) -> Vec<f32> {
        (from..to).flat_map(|i| [i as f32, -(i as f32)]).collect()
    }

    /// Frames `from..to` of `channels` samples. Each sample carries the
    /// number of its frame and, behind the point, that of its channel.
    fn wide(channels: usize, from: usize, to: usize) -> Vec<f32> {
        (from..to)
            .flat_map(|frame| (0..channels).map(move |at| frame as f32 + at as f32 / 16.0))
            .collect()
    }

    fn pop(fifo: &mut Fifo, count: usize) -> Vec<f32> {
        // Filled with something else, to see that every sample is written.
        let mut out = vec![9.0; count * fifo.channels];
        fifo.pop(&mut out);
        out
    }

    fn silence(count: usize) -> Vec<f32> {
        vec![0.0; count * 2]
    }

    #[test]
    fn every_channel_keeps_its_place_whatever_their_number() {
        for channels in [1, 2, 6, 8] {
            // Small enough to go around the ring many times, in pieces that
            // do not fit it evenly.
            let mut fifo = Fifo::new(channels, 1, 7);
            let (mut pushed, mut heard) = (1, Vec::new());
            for round in 0..300 {
                let count = 1 + round % 3;
                fifo.push(&wide(channels, pushed, pushed + count));
                pushed += count;
                heard.extend(pop(&mut fifo, count));
            }
            assert_eq!(heard, wide(channels, 1, pushed), "{channels} channels");

            // What is thrown away is thrown away in whole frames.
            let mut fifo = Fifo::new(channels, 4, 10);
            fifo.push(&wide(channels, 1, 40));
            assert_eq!(fifo.len(), 4);
            assert_eq!(pop(&mut fifo, 6), {
                let mut expected = wide(channels, 36, 40);
                expected.resize(6 * channels, 0.0);
                expected
            });
            // Silence is as wide as sound.
            fifo.push_silence(5);
            assert_eq!(pop(&mut fifo, 5), vec![0.0; 5 * channels]);
        }
    }

    #[test]
    fn waits_for_its_reserve_before_it_plays() {
        let mut fifo = Fifo::new(2, 4, 16);
        fifo.push(&frames(1, 4));
        assert_eq!(pop(&mut fifo, 2), silence(2));
        // Nothing was taken while it waited.
        assert_eq!(fifo.len(), 3);
        assert!(!fifo.is_empty());

        fifo.push(&frames(4, 5));
        assert_eq!(pop(&mut fifo, 2), frames(1, 3));
        // Once it runs it also gives what is below the reserve.
        assert_eq!(pop(&mut fifo, 2), frames(3, 5));
    }

    #[test]
    fn gives_what_it_has_and_silence_when_it_runs_dry() {
        let mut fifo = Fifo::new(2, 4, 16);
        fifo.push(&frames(1, 6));
        assert_eq!(pop(&mut fifo, 3), frames(1, 4));
        assert_eq!(pop(&mut fifo, 4), [frames(4, 6), silence(2)].concat());
        assert!(fifo.is_empty());

        // It collects its reserve again before the next frame is heard.
        fifo.push(&frames(6, 9));
        assert_eq!(pop(&mut fifo, 1), silence(1));
        fifo.push(&frames(9, 10));
        assert_eq!(pop(&mut fifo, 1), frames(6, 7));
    }

    #[test]
    fn taking_exactly_everything_is_not_running_dry() {
        let mut fifo = Fifo::new(2, 4, 16);
        fifo.push(&frames(1, 5));
        assert_eq!(pop(&mut fifo, 4), frames(1, 5));
        fifo.push(&frames(5, 6));
        assert_eq!(pop(&mut fifo, 1), frames(5, 6));
    }

    #[test]
    fn nothing_delivered_and_silence_delivered_both_give_silence() {
        let mut nothing = Fifo::new(2, 4, 16);
        let mut quiet = Fifo::new(2, 4, 16);
        for _ in 0..100 {
            quiet.push_silence(3);
            assert_eq!(pop(&mut nothing, 3), silence(3));
            assert_eq!(pop(&mut quiet, 3), silence(3));
        }
        // Silence is time like any other: it does not pile up either.
        assert!(quiet.len() <= 16);
    }

    #[test]
    fn silence_keeps_its_place_between_sound() {
        let mut fifo = Fifo::new(2, 2, 16);
        fifo.push(&frames(1, 3));
        fifo.push_silence(2);
        fifo.push(&frames(3, 5));
        assert_eq!(
            pop(&mut fifo, 6),
            [frames(1, 3), silence(2), frames(3, 5)].concat()
        );
    }

    #[test]
    fn drops_the_oldest_when_too_much_waits() {
        let mut fifo = Fifo::new(2, 4, 10);
        fifo.push(&frames(1, 9));
        fifo.push(&frames(9, 11));
        // Exactly the limit is still fine.
        assert_eq!(fifo.len(), 10);

        fifo.push(&frames(11, 12));
        assert_eq!(fifo.len(), 4);
        assert_eq!(pop(&mut fifo, 4), frames(8, 12));
    }

    #[test]
    fn keeps_only_the_end_of_a_push_that_is_too_large_alone() {
        let mut fifo = Fifo::new(2, 4, 10);
        fifo.push(&frames(1, 3));
        fifo.push(&frames(3, 40));
        assert_eq!(fifo.len(), 4);
        assert_eq!(pop(&mut fifo, 4), frames(36, 40));

        fifo.push_silence(1000);
        assert_eq!(fifo.len(), 4);
        assert_eq!(pop(&mut fifo, 4), silence(4));
    }

    #[test]
    fn delay_never_grows_whatever_arrives() {
        let mut fifo = Fifo::new(2, 48, 192);
        let mut next = 0;
        // More arrives than is taken, in sizes that do not fit the ring evenly.
        for round in 0..2000 {
            let count = 1 + round % 67;
            fifo.push(&frames(next, next + count));
            next += count;
            assert!(fifo.len() <= 192);
            let out = pop(&mut fifo, 20);
            // What is heard is never older than the limit allows.
            if out[0] != 0.0 {
                assert!(next - out[0] as usize <= 192);
            }
        }
    }

    #[test]
    fn frames_stay_whole_and_in_order_around_the_ring() {
        let mut fifo = Fifo::new(2, 1, 7);
        let (mut pushed, mut heard) = (1, Vec::new());
        for round in 0..500 {
            let count = 1 + round % 3;
            fifo.push(&frames(pushed, pushed + count));
            pushed += count;
            heard.extend(pop(&mut fifo, count));
        }
        assert_eq!(heard, frames(1, pushed));
    }

    #[test]
    fn odd_sizes_are_harmless() {
        let mut fifo = Fifo::new(2, 0, 0);
        fifo.push(&[1.0, 2.0, 3.0]);
        fifo.push(&[]);
        fifo.push_silence(0);
        // The limit of one frame holds; the half frame was never stored.
        assert_eq!(fifo.len(), 1);
        let mut out = [9.0; 5];
        fifo.pop(&mut out);
        assert_eq!(out, [1.0, 2.0, 0.0, 0.0, 0.0]);
        fifo.pop(&mut []);

        // A queue without channels is one with a single channel.
        let mut fifo = Fifo::new(0, 1, 4);
        fifo.push(&[1.0, 2.0]);
        let mut out = [9.0; 3];
        fifo.pop(&mut out);
        assert_eq!(out, [1.0, 2.0, 0.0]);

        // Part of a frame of six is left out like half a frame of two.
        let mut fifo = Fifo::new(6, 1, 4);
        fifo.push(&[1.0; 11]);
        assert_eq!(fifo.len(), 1);
        let mut out = [9.0; 14];
        fifo.pop(&mut out);
        assert_eq!(out[..6], [1.0; 6]);
        assert_eq!(out[6..], [0.0; 8]);
    }
}
