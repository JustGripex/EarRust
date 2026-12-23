//! Minimal radix-2 FFT for real input.
//!
//! The analyzer only needs power spectra of power-of-two blocks, so a small
//! hand-written transform beats a general FFT dependency in binary size. The
//! real input is packed into a complex transform of half the length, which
//! roughly halves the work.

use std::f64::consts::TAU;

#[derive(Clone, Copy, Default)]
struct Complex {
    re: f32,
    im: f32,
}

impl Complex {
    fn add(self, o: Self) -> Self {
        Self { re: self.re + o.re, im: self.im + o.im }
    }

    fn sub(self, o: Self) -> Self {
        Self { re: self.re - o.re, im: self.im - o.im }
    }

    fn mul(self, o: Self) -> Self {
        Self { re: self.re * o.re - self.im * o.im, im: self.re * o.im + self.im * o.re }
    }
}

pub(crate) struct RealFft {
    /// Length of the complex transform: half the real input length.
    half: usize,
    /// `e^(-2πik/N)` for `k` in `0..=half`, with `N` the real input length.
    twiddles: Vec<Complex>,
    bit_reversed: Vec<usize>,
    buffer: Vec<Complex>,
}

impl RealFft {
    /// `len` is rounded up to a power of two of at least 4.
    pub(crate) fn new(len: usize) -> Self {
        let len = len.max(4).next_power_of_two();
        let half = len / 2;
        let bits = half.trailing_zeros();
        Self {
            half,
            twiddles: (0..=half)
                .map(|k| {
                    let (sin, cos) = (-TAU * k as f64 / len as f64).sin_cos();
                    Complex { re: cos as f32, im: sin as f32 }
                })
                .collect(),
            bit_reversed: (0..half).map(|i| i.reverse_bits() >> (usize::BITS - bits)).collect(),
            buffer: vec![Complex::default(); half],
        }
    }

    /// Input length.
    pub(crate) fn len(&self) -> usize {
        self.half * 2
    }

    /// Writes `|X[k]|²` for bins `0..=len/2` into `power`.
    pub(crate) fn power(&mut self, input: &[f32], power: &mut [f32]) {
        debug_assert_eq!(input.len(), self.len());
        debug_assert_eq!(power.len(), self.half + 1);

        for (pair, &target) in input.as_chunks::<2>().0.iter().zip(&self.bit_reversed) {
            self.buffer[target] = Complex { re: pair[0], im: pair[1] };
        }
        self.transform();

        for (k, out) in power.iter_mut().enumerate() {
            // The half-length transform mixes the spectra of the even and odd
            // samples; conjugate symmetry separates them again.
            let a = self.buffer[k % self.half];
            let b = self.buffer[(self.half - k) % self.half];
            let b = Complex { re: b.re, im: -b.im };
            let (sum, diff) = (a.add(b), a.sub(b));
            let odd = Complex { re: diff.im, im: -diff.re };
            let x = sum.add(self.twiddles[k].mul(odd));
            *out = (x.re * x.re + x.im * x.im) * 0.25;
        }
    }

    fn transform(&mut self) {
        let mut size = 2;
        while size <= self.half {
            let stride = self.len() / size;
            for block in self.buffer.chunks_exact_mut(size) {
                let (low, high) = block.split_at_mut(size / 2);
                for ((l, h), w) in low.iter_mut().zip(high).zip(self.twiddles.iter().step_by(stride)) {
                    let t = w.mul(*h);
                    *h = l.sub(t);
                    *l = l.add(t);
                }
            }
            size *= 2;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn naive_power(input: &[f32]) -> Vec<f64> {
        let n = input.len();
        (0..=n / 2)
            .map(|k| {
                let (mut re, mut im) = (0.0, 0.0);
                for (i, &x) in input.iter().enumerate() {
                    let (sin, cos) = (-TAU * ((k * i) % n) as f64 / n as f64).sin_cos();
                    re += f64::from(x) * cos;
                    im += f64::from(x) * sin;
                }
                re * re + im * im
            })
            .collect()
    }

    #[test]
    fn matches_a_naive_dft() {
        for len in [4, 8, 64, 512] {
            // Deterministic pseudo-noise exercises every bin at once.
            let mut state = 1u32;
            let input: Vec<f32> = (0..len)
                .map(|_| {
                    state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    state as f32 / u32::MAX as f32 * 2.0 - 1.0
                })
                .collect();
            let mut power = vec![0.0; len / 2 + 1];
            RealFft::new(len).power(&input, &mut power);
            for (k, (got, want)) in power.iter().zip(naive_power(&input)).enumerate() {
                assert!((f64::from(*got) - want).abs() < 1e-3 * len as f64, "len {len} bin {k}: {got} != {want}");
            }
        }
    }

    #[test]
    fn impulse_is_flat_and_dc_stays_in_bin_zero() {
        let mut fft = RealFft::new(256);
        let mut power = vec![0.0; 129];

        let mut impulse = vec![0.0; 256];
        impulse[37] = 1.0;
        fft.power(&impulse, &mut power);
        assert!(power.iter().all(|p| (p - 1.0).abs() < 1e-5));

        fft.power(&[1.0; 256], &mut power);
        assert!((power[0] - 65_536.0).abs() < 0.1);
        assert!(power[1..].iter().all(|p| *p < 1e-4));
    }

    #[test]
    fn bin_centered_sine_hits_one_bin() {
        let input: Vec<f32> = (0..2048).map(|i| (TAU * 100.0 * i as f64 / 2048.0).sin() as f32).collect();
        let mut power = vec![0.0; 1025];
        RealFft::new(2048).power(&input, &mut power);
        assert!((power[100].sqrt() - 1024.0).abs() < 0.01);
        assert!(power.iter().enumerate().all(|(k, p)| k == 100 || *p < 1e-2));
    }
}
