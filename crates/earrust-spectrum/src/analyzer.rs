//! Pure signal analysis: mono samples in, band levels out.
//!
//! [`Analyzer`] has no Windows dependency and no clock, so a UI can also feed
//! it synthetic audio (a demo mode, for example) and get exactly the values a
//! real device would produce.
//!
//! # Mapping
//!
//! * **Block:** Hann window over the shortest power of two covering 40 ms
//!   (2048 samples at 44.1 and 48 kHz, 23 Hz per bin at 48 kHz), analysed 60
//!   times per second, i.e. about 60 % overlap. Twice the length would separate
//!   the bass better but lag the sound by 43 ms instead of 21 ms.
//! * **Bands:** edges are spaced evenly in log frequency from `min_hz` to
//!   `max_hz`. A band sums the power between its edges, treating the spectrum
//!   as linearly interpolated between bins. A band narrower than the window's
//!   noise bandwidth (1.5 bins) averages that power instead, so bass bands read
//!   distinct, gap-free points of the same curve. Below roughly 150 Hz at
//!   48 kHz neighbours therefore move together; that is the window's limit.
//! * **Scale:** `value = (dB + 2·log2(f / 40 Hz) + 70) / 70`, clamped to
//!   `0.0..=1.0`, where 0 dB is a full-scale sine and `f` is the band center.
//!   The tilt of 2 dB per octave only ever boosts, so a full-scale sine reads
//!   as 1 in every band, and -70 dB in the lowest band reads as 0.
//! * **Level:** RMS of the windowed block relative to a full-scale sine, on
//!   the same -70..0 dB scale without the tilt.
//!
//! There is no smoothing over time beyond the window overlap.

use crate::Config;
use crate::fft::RealFft;

const UPDATES_PER_SECOND: u32 = 60;
const MIN_BLOCK_SECONDS: f32 = 0.040;
const FLOOR_DB: f32 = -70.0;
const TILT_DB_PER_OCTAVE: f32 = 2.0;
const TILT_REFERENCE_HZ: f32 = 40.0;
/// Equivalent noise bandwidth of a Hann window, in bins.
const HANN_BANDWIDTH: f32 = 1.5;
/// Shared-mode float audio may exceed full scale, but nothing legitimate comes
/// near this; the bound keeps corrupt samples from overflowing to infinity.
const MAX_SAMPLE: f32 = 16.0;

/// Result of one analysed block.
#[derive(Clone, Debug, PartialEq)]
pub struct Bands {
    /// Band values from low to high frequency, each `0.0..=1.0`.
    pub bands: Vec<f32>,
    /// Overall level of the block, `0.0..=1.0`.
    pub level: f32,
}

struct Band {
    first_bin: usize,
    /// Weight of each bin's power from `first_bin` on.
    weights: Vec<f32>,
    tilt_db: f32,
}

/// Turns a stream of mono samples into band levels.
pub struct Analyzer {
    fft: RealFft,
    window: Vec<f32>,
    windowed: Vec<f32>,
    power: Vec<f32>,
    /// Scales windowed energy so that a full-scale sine is 1.
    energy_scale: f32,
    edges: Vec<f32>,
    bands: Vec<Band>,
    /// The latest samples, oldest at `write`.
    ring: Vec<f32>,
    write: usize,
    hop: usize,
    /// Samples received since the last block boundary.
    pending: usize,
}

impl Analyzer {
    /// Out-of-range values in `config` are clamped, never rejected.
    pub fn new(sample_rate: u32, config: &Config) -> Self {
        let sample_rate = sample_rate.max(1000);
        let rate = sample_rate as f32;
        let fft = RealFft::new((rate * MIN_BLOCK_SECONDS).ceil() as usize);
        let len = fft.len();

        let window: Vec<f32> =
            (0..len).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / len as f32).cos()).collect();
        let gain: f32 = window.iter().sum();
        let energy: f32 = window.iter().map(|w| w * w).sum();
        // A full-scale sine centered on a bin then has power 1 in that bin.
        let power_scale = (2.0 / gain).powi(2);

        let edges = band_edges(rate, config);
        let bands = edges
            .windows(2)
            .map(|edge| {
                let mut band = Band::new(edge[0], edge[1], rate / len as f32);
                band.weights.iter_mut().for_each(|w| *w *= power_scale);
                band
            })
            .collect();

        Self {
            windowed: vec![0.0; len],
            power: vec![0.0; len / 2 + 1],
            energy_scale: 2.0 / energy,
            ring: vec![0.0; len],
            write: 0,
            hop: (sample_rate / UPDATES_PER_SECOND) as usize,
            pending: 0,
            fft,
            window,
            edges,
            bands,
        }
    }

    /// Feeds any number of samples and returns the newest block completed by
    /// them, or `None` while the current block is still filling.
    ///
    /// Block boundaries depend only on the number of samples since creation or
    /// the last [`reset`](Self::reset), not on how they were split into calls.
    /// When one call completes several blocks only the last one is analysed.
    /// Non-finite samples count as silence.
    pub fn push(&mut self, mono: &[f32]) -> Option<Bands> {
        let total = self.pending + mono.len();
        self.pending = total % self.hop;
        if total < self.hop {
            self.store(mono);
            return None;
        }
        let (block, rest) = mono.split_at(mono.len() - self.pending);
        self.store(block);
        let result = self.analyze();
        self.store(rest);
        Some(result)
    }

    /// Forgets all samples, as if newly created.
    pub fn reset(&mut self) {
        self.ring.fill(0.0);
        self.write = 0;
        self.pending = 0;
    }

    /// The `bands + 1` band edges in Hz, ascending.
    pub fn band_edges(&self) -> &[f32] {
        &self.edges
    }

    fn store(&mut self, samples: &[f32]) {
        let len = self.ring.len();
        for &sample in &samples[samples.len().saturating_sub(len)..] {
            self.ring[self.write] =
                if sample.is_finite() { sample.clamp(-MAX_SAMPLE, MAX_SAMPLE) } else { 0.0 };
            self.write = (self.write + 1) % len;
        }
    }

    fn analyze(&mut self) -> Bands {
        let (newer, older) = self.ring.split_at(self.write);
        let mut energy = 0.0;
        for ((out, sample), weight) in self.windowed.iter_mut().zip(older.iter().chain(newer)).zip(&self.window) {
            *out = sample * weight;
            energy += *out * *out;
        }
        if energy <= 0.0 {
            return Bands { bands: vec![0.0; self.bands.len()], level: 0.0 };
        }

        self.fft.power(&self.windowed, &mut self.power);
        let bands = self
            .bands
            .iter()
            .map(|band| {
                let power: f32 =
                    band.weights.iter().zip(&self.power[band.first_bin..]).map(|(weight, power)| weight * power).sum();
                scale(power, band.tilt_db)
            })
            .collect();
        Bands { bands, level: scale(energy * self.energy_scale, 0.0) }
    }
}

impl Band {
    fn new(low_hz: f32, high_hz: f32, bin_hz: f32) -> Self {
        let (low, high) = (low_hz / bin_hz, high_hz / bin_hz);
        let divisor = (high - low).min(HANN_BANDWIDTH);
        let (first_bin, last_bin) = (low.floor() as usize, high.ceil() as usize);
        let center_hz = (low_hz * high_hz).sqrt();
        Self {
            first_bin,
            weights: (first_bin..=last_bin)
                .map(|bin| (hat_integral(high - bin as f32) - hat_integral(low - bin as f32)) / divisor)
                .collect(),
            tilt_db: (TILT_DB_PER_OCTAVE * (center_hz / TILT_REFERENCE_HZ).log2()).max(0.0),
        }
    }
}

/// Integral from -∞ to `x` of the unit hat function `max(0, 1 - |t|)`, the
/// share of a bin that linear interpolation spreads around it.
fn hat_integral(x: f32) -> f32 {
    let x = x.clamp(-1.0, 1.0);
    if x < 0.0 { (x + 1.0).powi(2) / 2.0 } else { 1.0 - (1.0 - x).powi(2) / 2.0 }
}

/// Maps a power (1 = full-scale sine) to `0.0..=1.0`; a NaN maps to 0.
fn scale(power: f32, tilt_db: f32) -> f32 {
    if power > 0.0 { ((10.0 * power.log10() + tilt_db - FLOOR_DB) / -FLOOR_DB).clamp(0.0, 1.0) } else { 0.0 }
}

fn band_edges(sample_rate: f32, config: &Config) -> Vec<f32> {
    let default = Config::default();
    let finite_or = |value: f32, fallback: f32| if value.is_finite() { value } else { fallback };
    // Just below Nyquist, where the converter's own filter has cut everything.
    let max = finite_or(config.max_hz, default.max_hz).clamp(100.0, sample_rate / 2.0 * 0.95);
    let min = finite_or(config.min_hz, default.min_hz).clamp(10.0, max / 2.0);
    let bands = config.band_count();
    (0..=bands)
        .map(|i| match i {
            0 => min,
            _ if i == bands => max,
            _ => min * (max / min).powf(i as f32 / bands as f32),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATES: [u32; 4] = [44_100, 48_000, 96_000, 192_000];

    fn config(bands: usize) -> Config {
        Config { bands, ..Config::default() }
    }

    fn sine(rate: u32, hz: f32, amplitude: f32, samples: usize) -> Vec<f32> {
        (0..samples)
            .map(|i| {
                let phase = f64::from(hz) * i as f64 / f64::from(rate);
                amplitude * (phase * std::f64::consts::TAU).sin() as f32
            })
            .collect()
    }

    fn band_of(analyzer: &Analyzer, hz: f32) -> usize {
        analyzer.band_edges().windows(2).position(|e| (e[0]..e[1]).contains(&hz)).unwrap()
    }

    fn peak_band(bands: &[f32]) -> usize {
        (0..bands.len()).max_by(|a, b| bands[*a].total_cmp(&bands[*b])).unwrap()
    }

    #[test]
    fn edges_are_monotonic_and_cover_the_range() {
        for rate in RATES {
            for bands in [8, 32, 64] {
                let analyzer = Analyzer::new(rate, &config(bands));
                let edges = analyzer.band_edges();
                assert_eq!(edges.len(), bands + 1);
                assert_eq!((edges[0], edges[bands]), (40.0, 16_000.0));
                assert!(edges.windows(2).all(|e| e[0] < e[1]));
            }
        }
    }

    #[test]
    fn hostile_config_is_clamped() {
        for (bands, min_hz, max_hz) in [
            (0, f32::NAN, f32::INFINITY),
            (1000, -5.0, 1e9),
            (32, 9000.0, 50.0),
            (32, f32::INFINITY, f32::NAN),
        ] {
            for rate in [0, 8000, 48_000] {
                let mut analyzer = Analyzer::new(rate, &Config { bands, min_hz, max_hz });
                let edges = analyzer.band_edges();
                assert!((9..=65).contains(&edges.len()));
                assert!(edges.windows(2).all(|e| e[0] < e[1]), "{edges:?}");
                assert!(edges[edges.len() - 1] < rate.max(1000) as f32 / 2.0);
                let result = analyzer.push(&[0.5; 4096]).unwrap();
                assert!(result.bands.iter().all(|v| (0.0..=1.0).contains(v)));
            }
        }
    }

    #[test]
    fn every_band_reads_its_own_part_of_the_spectrum() {
        for rate in RATES {
            let analyzer = Analyzer::new(rate, &config(64));
            for band in &analyzer.bands {
                assert!(band.weights.iter().sum::<f32>() > 0.0);
            }
            for pair in analyzer.bands.windows(2) {
                assert!(
                    pair[0].first_bin != pair[1].first_bin || pair[0].weights != pair[1].weights,
                    "duplicate bands at {rate} Hz"
                );
            }
        }
    }

    #[test]
    fn sine_lands_in_its_band_and_neighbours_stay_lower() {
        for rate in RATES {
            for hz in [250.0, 440.0, 1000.0, 3000.0, 7500.0, 15_000.0] {
                let mut analyzer = Analyzer::new(rate, &config(32));
                let expected = band_of(&analyzer, hz);
                let bands = analyzer.push(&sine(rate, hz, 0.1, rate as usize)).unwrap().bands;
                assert_eq!(peak_band(&bands), expected, "{hz} Hz at {rate}");
                for (i, value) in bands.iter().enumerate() {
                    if i.abs_diff(expected) >= 2 {
                        assert!(*value < bands[expected] - 0.25, "{hz} Hz at {rate}: band {i} = {value}");
                    }
                }
            }
        }
    }

    #[test]
    fn bass_sine_peaks_near_its_band() {
        for hz in [50.0, 80.0, 120.0] {
            let mut analyzer = Analyzer::new(48_000, &config(32));
            let expected = band_of(&analyzer, hz);
            let bands = analyzer.push(&sine(48_000, hz, 0.1, 48_000)).unwrap().bands;
            assert!(peak_band(&bands).abs_diff(expected) <= 1, "{hz} Hz: {bands:?}");
            assert!(bands[expected + 8] < bands[expected] - 0.3, "{hz} Hz: {bands:?}");
        }
    }

    #[test]
    fn full_scale_sine_is_one_and_never_above() {
        for rate in RATES {
            for bands in [8, 32, 64] {
                for hz in [45.0, 60.0, 100.0, 333.0, 1000.0, 5000.0, 12_000.0] {
                    let mut analyzer = Analyzer::new(rate, &config(bands));
                    let result = analyzer.push(&sine(rate, hz, 1.0, rate as usize)).unwrap();
                    let peak = result.bands.iter().copied().fold(0.0, f32::max);
                    assert!((0.94..=1.0).contains(&peak), "{hz} Hz at {rate}, {bands} bands: {peak}");
                    assert!((0.99..=1.0).contains(&result.level), "{}", result.level);
                }
            }
        }
        // Clipping-hot input has to saturate, not overflow.
        let hot = Analyzer::new(48_000, &config(32)).push(&sine(48_000, 1000.0, 9.0, 48_000)).unwrap();
        assert!(hot.level == 1.0 && hot.bands.iter().all(|v| *v <= 1.0));
    }

    #[test]
    fn scale_follows_the_documented_formula() {
        let mut analyzer = Analyzer::new(48_000, &config(32));
        let result = analyzer.push(&sine(48_000, 1000.0, 0.01, 48_000)).unwrap();
        let index = band_of(&analyzer, 1000.0);
        let center = (analyzer.edges[index] * analyzer.edges[index + 1]).sqrt();
        let expected = (-40.0 + 2.0 * (center / 40.0).log2() + 70.0) / 70.0;
        assert!((result.bands[index] - expected).abs() < 0.01);
        assert!((result.level - 30.0 / 70.0).abs() < 0.01);
    }

    #[test]
    fn silence_is_all_zeros() {
        let result = Analyzer::new(48_000, &config(32)).push(&[0.0; 48_000]).unwrap();
        assert_eq!(result, Bands { bands: vec![0.0; 32], level: 0.0 });
    }

    #[test]
    fn corrupt_samples_do_not_poison_later_blocks() {
        let mut analyzer = Analyzer::new(48_000, &config(32));
        let garbage = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::MAX, f32::MIN].repeat(200);
        let result = analyzer.push(&garbage).unwrap();
        assert!(result.bands.iter().chain([&result.level]).all(|v| (0.0..=1.0).contains(v)));

        let clean = sine(48_000, 1000.0, 0.1, 48_000);
        let mut fresh = Analyzer::new(48_000, &config(32));
        fresh.push(&vec![0.0; garbage.len()]);
        assert_eq!(analyzer.push(&clean), fresh.push(&clean));
    }

    #[test]
    fn chunk_size_does_not_change_the_result() {
        let signal: Vec<f32> = sine(48_000, 440.0, 0.3, 12_345)
            .iter()
            .zip(sine(48_000, 5000.0, 0.05, 12_345))
            .map(|(a, b)| a + b)
            .collect();
        let whole = Analyzer::new(48_000, &config(32)).push(&signal);
        assert!(whole.is_some());
        for chunk in [1, 7, 480, 799, 800, 801, 2048, 5000] {
            let mut analyzer = Analyzer::new(48_000, &config(32));
            let last = signal.chunks(chunk).filter_map(|c| analyzer.push(c)).last();
            assert_eq!(last, whole, "chunk size {chunk}");
        }
    }

    #[test]
    fn updates_sixty_times_a_second() {
        for rate in RATES {
            let mut analyzer = Analyzer::new(rate, &config(32));
            let packet = vec![0.1; rate as usize / 100];
            let updates = (0..100).filter(|_| analyzer.push(&packet).is_some()).count();
            assert_eq!(updates, 60, "{rate}");
        }
    }

    #[test]
    fn reset_equals_new() {
        let mut used = Analyzer::new(48_000, &config(32));
        used.push(&sine(48_000, 200.0, 1.0, 5000));
        used.reset();
        let signal = sine(48_000, 1000.0, 0.2, 900);
        assert_eq!(used.push(&signal), Analyzer::new(48_000, &config(32)).push(&signal));
    }
}
