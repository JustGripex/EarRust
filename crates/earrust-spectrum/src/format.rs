//! Stream sample formats and conversion to mono `f32`.

use windows::Win32::Media::Audio::{WAVE_FORMAT_PCM, WAVEFORMATEX, WAVEFORMATEXTENSIBLE};
use windows::Win32::Media::KernelStreaming::{KSDATAFORMAT_SUBTYPE_PCM, WAVE_FORMAT_EXTENSIBLE};
use windows::Win32::Media::Multimedia::{KSDATAFORMAT_SUBTYPE_IEEE_FLOAT, WAVE_FORMAT_IEEE_FLOAT};

use crate::{Error, Result};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Sample {
    F32,
    I16,
    I24,
    /// Also covers 24 valid bits in a 32-bit container: Windows left-aligns
    /// them, so the value has the same full scale as a true 32-bit sample.
    I32,
}

/// Layout of the interleaved audio a stream delivers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct StreamFormat {
    pub(crate) sample_rate: u32,
    channels: usize,
    sample: Sample,
}

impl StreamFormat {
    /// # Safety
    /// `format` must point to a valid `WAVEFORMATEX` followed by the `cbSize`
    /// extra bytes it announces.
    pub(crate) unsafe fn read(format: *const WAVEFORMATEX) -> Result<Self> {
        // SAFETY: valid for reads per this function's contract.
        let base = unsafe { format.read_unaligned() };
        let extra = size_of::<WAVEFORMATEXTENSIBLE>() - size_of::<WAVEFORMATEX>();
        let tag = u32::from(base.wFormatTag);
        let float = if tag == WAVE_FORMAT_EXTENSIBLE && usize::from(base.cbSize) >= extra {
            // SAFETY: cbSize confirms that the extensible part follows.
            let subtype = unsafe { format.cast::<WAVEFORMATEXTENSIBLE>().read_unaligned() }.SubFormat;
            match subtype {
                KSDATAFORMAT_SUBTYPE_IEEE_FLOAT => true,
                KSDATAFORMAT_SUBTYPE_PCM => false,
                _ => return Err(Error::UnsupportedFormat),
            }
        } else {
            match tag {
                WAVE_FORMAT_IEEE_FLOAT => true,
                WAVE_FORMAT_PCM => false,
                _ => return Err(Error::UnsupportedFormat),
            }
        };

        let sample = match (float, base.wBitsPerSample) {
            (true, 32) => Sample::F32,
            (false, 16) => Sample::I16,
            (false, 24) => Sample::I24,
            (false, 32) => Sample::I32,
            _ => return Err(Error::UnsupportedFormat),
        };
        let format = Self { sample_rate: base.nSamplesPerSec, channels: usize::from(base.nChannels), sample };
        if format.channels == 0 || format.sample_rate == 0 || format.frame_bytes() != usize::from(base.nBlockAlign) {
            return Err(Error::UnsupportedFormat);
        }
        Ok(format)
    }

    pub(crate) fn frame_bytes(&self) -> usize {
        let sample_bytes = match self.sample {
            Sample::I16 => 2,
            Sample::I24 => 3,
            Sample::F32 | Sample::I32 => 4,
        };
        self.channels * sample_bytes
    }

    /// Replaces `mono` with the downmix of `data`.
    ///
    /// Channels are summed and divided by at most two: on a surround endpoint
    /// stereo content only fills the front pair, and a plain average would make
    /// the same music read 12 dB lower on 7.1 than on stereo.
    pub(crate) fn downmix(&self, data: &[u8], mono: &mut Vec<f32>) {
        match self.sample {
            Sample::F32 => self.mix(data, mono, f32::from_le_bytes),
            Sample::I16 => self.mix(data, mono, |b| f32::from(i16::from_le_bytes(b)) / 32_768.0),
            Sample::I24 => self.mix(data, mono, |[a, b, c]| from_i32(i32::from_le_bytes([0, a, b, c]))),
            Sample::I32 => self.mix(data, mono, |b| from_i32(i32::from_le_bytes(b))),
        }
    }

    fn mix<const N: usize>(&self, data: &[u8], mono: &mut Vec<f32>, decode: impl Fn([u8; N]) -> f32) {
        let gain = 1.0 / self.channels.clamp(1, 2) as f32;
        mono.clear();
        mono.extend(data.chunks_exact(N * self.channels).map(|frame| {
            let (samples, _) = frame.as_chunks::<N>();
            samples.iter().map(|sample| decode(*sample)).sum::<f32>() * gain
        }));
    }
}

fn from_i32(value: i32) -> f32 {
    value as f32 / 2_147_483_648.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::GUID;

    fn plain(tag: u32, bits: u16, channels: u16) -> WAVEFORMATEX {
        let block = channels * bits / 8;
        WAVEFORMATEX {
            wFormatTag: tag as u16,
            nChannels: channels,
            nSamplesPerSec: 48_000,
            nAvgBytesPerSec: 48_000 * u32::from(block),
            nBlockAlign: block,
            wBitsPerSample: bits,
            cbSize: 0,
        }
    }

    fn parse(format: WAVEFORMATEX) -> Result<StreamFormat> {
        // SAFETY: a complete struct with cbSize 0.
        unsafe { StreamFormat::read(&format) }
    }

    fn parse_extensible(subtype: GUID, container: u16, valid: u16, channels: u16) -> Result<StreamFormat> {
        let mut format = WAVEFORMATEXTENSIBLE {
            Format: plain(WAVE_FORMAT_EXTENSIBLE, container, channels),
            SubFormat: subtype,
            ..Default::default()
        };
        format.Format.cbSize = 22;
        format.Samples.wValidBitsPerSample = valid;
        // SAFETY: a complete extensible struct with the matching cbSize.
        unsafe { StreamFormat::read((&raw const format).cast()) }
    }

    fn mono(format: StreamFormat, data: &[u8]) -> Vec<f32> {
        let mut out = vec![9.0; 3];
        format.downmix(data, &mut out);
        out
    }

    #[test]
    fn recognizes_formats() {
        let sample = |r: Result<StreamFormat>| r.unwrap().sample;
        assert_eq!(sample(parse(plain(WAVE_FORMAT_IEEE_FLOAT, 32, 2))), Sample::F32);
        assert_eq!(sample(parse(plain(WAVE_FORMAT_PCM, 16, 2))), Sample::I16);
        assert_eq!(sample(parse_extensible(KSDATAFORMAT_SUBTYPE_IEEE_FLOAT, 32, 32, 8)), Sample::F32);
        assert_eq!(sample(parse_extensible(KSDATAFORMAT_SUBTYPE_PCM, 24, 24, 2)), Sample::I24);
        assert_eq!(sample(parse_extensible(KSDATAFORMAT_SUBTYPE_PCM, 32, 24, 2)), Sample::I32);
        assert_eq!(sample(parse_extensible(KSDATAFORMAT_SUBTYPE_PCM, 32, 32, 1)), Sample::I32);
    }

    #[test]
    fn rejects_unknown_or_inconsistent_formats() {
        let mut misaligned = plain(WAVE_FORMAT_PCM, 16, 2);
        misaligned.nBlockAlign = 6;
        let mut truncated = plain(WAVE_FORMAT_EXTENSIBLE, 32, 2);
        truncated.cbSize = 4;
        for format in [
            parse(misaligned),
            parse(truncated),
            parse(plain(WAVE_FORMAT_PCM, 8, 2)),
            parse(plain(WAVE_FORMAT_PCM, 16, 0)),
            parse(plain(WAVE_FORMAT_IEEE_FLOAT, 64, 2)),
            parse(plain(0x55, 16, 2)),
            parse_extensible(GUID::zeroed(), 32, 32, 2),
        ] {
            assert!(matches!(format, Err(Error::UnsupportedFormat)));
        }
    }

    #[test]
    fn converts_every_sample_type() {
        let one = |sample| StreamFormat { sample_rate: 48_000, channels: 1, sample };
        let bytes = |values: &[i32]| values.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();

        assert_eq!(mono(one(Sample::F32), &0.25f32.to_le_bytes()), [0.25]);
        assert_eq!(mono(one(Sample::I16), &[0x00, 0x80, 0x00, 0x40, 0, 0]), [-1.0, 0.5, 0.0]);
        assert_eq!(mono(one(Sample::I24), &[0, 0, 0x80, 0, 0, 0x40, 0xff, 0xff, 0xff]), [-1.0, 0.5, -1.0 / 8_388_608.0]);
        // 24 valid bits sit in the upper three bytes of the container.
        assert_eq!(mono(one(Sample::I32), &bytes(&[0x40_00_00_00, -0x01_00])), [0.5, -1.0 / 8_388_608.0]);
        assert_eq!(mono(one(Sample::I32), &bytes(&[i32::MIN, 0])), [-1.0, 0.0]);
    }

    #[test]
    fn downmixes_channels() {
        let layout = |channels| StreamFormat { sample_rate: 48_000, channels, sample: Sample::F32 };
        let bytes = |values: &[f32]| values.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();

        assert_eq!(mono(layout(2), &bytes(&[0.5, 0.25, -1.0, 1.0])), [0.375, 0.0]);
        // Stereo content on a 7.1 endpoint reads the same as on stereo.
        assert_eq!(mono(layout(8), &bytes(&[0.5, 0.25, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0])), [0.375]);
        // A trailing partial frame is ignored.
        assert_eq!(mono(layout(2), &bytes(&[0.5, 0.5, 0.5])), [0.5]);
    }
}
