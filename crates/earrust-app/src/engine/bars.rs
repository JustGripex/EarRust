//! The motion of the visualizer's bars: they jump up with the sound and sink
//! back slowly. Where they should go comes from the spectrum or, if there is
//! none, from the plain peak values.

use std::time::Duration;

/// How many bars there are; one per band of the spectrum.
pub const BAR_COUNT: usize = 32;

/// Time constant of the rise; 95 % is reached within 30 ms.
const ATTACK: f32 = 0.010;
/// Time constant of the fall; 95 % of a drop is done after about 330 ms.
const RELEASE: f32 = 0.110;
/// From band value to bar height. Everything up to the floor (about -65 dB)
/// counts as silence; the curve then favors loud bands over quiet ones, so
/// that the peaks stand out. Chosen by eye.
const BAND_FLOOR: f32 = 0.07;
const BAND_CURVE: f32 = 1.35;

/// Bars below this are at rest.
const FLOOR: f32 = 0.004;

/// Heights of the bars from left to right, 0–1. Holds the present only; there
/// is no past that would have to build up first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bars([f32; BAR_COUNT]);

impl Default for Bars {
    fn default() -> Self {
        Self([0.0; BAR_COUNT])
    }
}

impl Bars {
    pub fn heights(&self) -> &[f32; BAR_COUNT] {
        &self.0
    }

    /// Advances toward `targets` by `dt`; returns whether anything moved.
    /// Missing or invalid targets count as silence. An endless `dt` jumps.
    pub fn step(&mut self, targets: &[f32], dt: Duration) -> bool {
        let before = *self;
        for (index, height) in self.0.iter_mut().enumerate() {
            let target = targets
                .get(index)
                .filter(|value| value.is_finite())
                .map_or(0.0, |value| value.clamp(0.0, 1.0));
            let constant = if target > *height { ATTACK } else { RELEASE };
            *height += (target - *height) * (1.0 - (-dt.as_secs_f32() / constant).exp());
            if *height < FLOOR && target < FLOOR {
                *height = 0.0;
            }
        }
        *self != before
    }
}

/// Heights for the bands of a spectrum.
pub fn from_bands(bands: &[f32]) -> [f32; BAR_COUNT] {
    std::array::from_fn(|index| {
        let band = bands.get(index).copied().unwrap_or(0.0);
        if !band.is_finite() {
            return 0.0;
        }
        let above = (band - BAND_FLOOR) / (1.0 - BAND_FLOOR);
        above.clamp(0.0, 1.0).powf(BAND_CURVE)
    })
}

/// Bars for when only the peak values are known: a plain stereo meter that
/// grows from the middle, left channel to the left. It does not pretend to
/// know any frequencies.
pub fn from_peaks(left: f32, right: f32) -> [f32; BAR_COUNT] {
    std::array::from_fn(|index| {
        let half = BAR_COUNT as f32 / 2.0;
        let offset = index as f32 + 0.5 - half;
        let peak = if offset < 0.0 { left } else { right };
        if !peak.is_finite() || peak <= 0.0 {
            return 0.0;
        }
        // Quiet passages stay visible with a mild curve.
        let level = peak.min(1.0).powf(0.6);
        // Loud sound reaches the outer bars, quiet sound only the inner ones.
        let distance = offset.abs() / half;
        (level * (1.15 - 0.75 * distance) - 0.25 * distance * (1.0 - level)).clamp(0.0, 1.0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: [f32; BAR_COUNT] = [1.0; BAR_COUNT];
    const SILENCE: [f32; BAR_COUNT] = [0.0; BAR_COUNT];

    fn after(bars: Bars, targets: &[f32], ms: u64) -> f32 {
        let mut bars = bars;
        for _ in 0..ms / 10 {
            bars.step(targets, Duration::from_millis(10));
        }
        bars.0[7]
    }

    #[test]
    fn rises_within_30_ms_and_falls_within_400() {
        assert!(after(Bars::default(), &FULL, 30) > 0.94);
        let full = Bars(FULL);
        let half_way = after(full, &SILENCE, 100);
        assert!((0.3..0.5).contains(&half_way), "{half_way}");
        assert!(after(full, &SILENCE, 250) > 0.05);
        assert!(after(full, &SILENCE, 400) < 0.05);
    }

    #[test]
    fn the_frame_rate_does_not_matter() {
        let mut coarse = Bars(FULL);
        coarse.step(&SILENCE, Duration::from_millis(50));
        assert!((coarse.0[7] - after(Bars(FULL), &SILENCE, 50)).abs() < 1e-4);
    }

    #[test]
    fn an_endless_step_arrives_at_once() {
        let mut bars = Bars::default();
        assert!(bars.step(&FULL, Duration::MAX));
        assert_eq!(bars, Bars(FULL));
        assert!(!bars.step(&FULL, Duration::MAX));
        assert!(bars.step(&SILENCE, Duration::MAX));
        assert_eq!(bars, Bars::default());
    }

    #[test]
    fn comes_to_rest_exactly() {
        let mut bars = Bars(FULL);
        let still = (0..200).position(|_| !bars.step(&SILENCE, Duration::from_millis(16)));
        assert!(still.is_some(), "the window has to become idle");
        assert_eq!(bars, Bars::default());
    }

    #[test]
    fn odd_targets_are_silence() {
        let mut bars = Bars::default();
        bars.step(&[f32::NAN, 7.0, -1.0], Duration::from_secs(1));
        assert_eq!(bars.0[0], 0.0);
        assert!((bars.0[1] - 1.0).abs() < 1e-3);
        assert_eq!(bars.0[2..], SILENCE[2..]);
        assert!(!Bars::default().step(&[], Duration::from_secs(1)));
    }

    #[test]
    fn bands_keep_their_order_and_range() {
        assert_eq!(from_bands(&[]), SILENCE);
        assert_eq!(from_bands(&[f32::NAN, BAND_FLOOR, -3.0]), SILENCE);
        let bands: [f32; BAR_COUNT] = std::array::from_fn(|i| i as f32 / 31.0);
        let heights = from_bands(&bands);
        assert_eq!(heights[31], 1.0);
        assert!(heights.is_sorted());
    }

    #[test]
    fn peaks_grow_from_the_middle_on_their_own_side() {
        assert_eq!(from_peaks(0.0, 0.0), SILENCE);
        assert_eq!(from_peaks(f32::NAN, -1.0), SILENCE);
        let bars = from_peaks(0.8, 0.0);
        let (left, right) = bars.split_at(BAR_COUNT / 2);
        assert!(left[15] > left[0]);
        assert_eq!(right, &SILENCE[16..]);
        let (quiet, loud) = (from_peaks(0.05, 0.05), from_peaks(1.0, 1.0));
        assert_eq!(quiet[0], 0.0, "quiet sound stays in the middle");
        assert!(quiet[16] > 0.05 && loud[0] > 0.3 && loud[16] == 1.0);
        assert!(loud.iter().all(|height| (0.0..=1.0).contains(height)));
    }
}
