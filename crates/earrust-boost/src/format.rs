//! The sample formats of the two ends: what the device mixes in, and what the
//! captures are asked to deliver.

use windows::Win32::Media::Audio::{WAVEFORMATEX, WAVEFORMATEXTENSIBLE};
use windows::Win32::Media::KernelStreaming::WAVE_FORMAT_EXTENSIBLE;
use windows::Win32::Media::Multimedia::{KSDATAFORMAT_SUBTYPE_IEEE_FLOAT, WAVE_FORMAT_IEEE_FLOAT};

use crate::{Error, Result};

/// Channels a capture delivers. Windows converts whatever the app plays.
pub(crate) const CAPTURE_CHANNELS: usize = 2;

/// Layout of the interleaved 32-bit float frames the device plays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct OutputFormat {
    pub(crate) sample_rate: u32,
    pub(crate) channels: usize,
}

impl OutputFormat {
    /// Reads the mix format of a device. Only 32-bit float is accepted, which
    /// is what the audio engine of Windows mixes in: the samples are written
    /// as they are computed, without a conversion that could go wrong.
    ///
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
            let subtype =
                unsafe { format.cast::<WAVEFORMATEXTENSIBLE>().read_unaligned() }.SubFormat;
            subtype == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT
        } else {
            tag == WAVE_FORMAT_IEEE_FLOAT
        };
        let channels = usize::from(base.nChannels);
        let whole = float
            && base.wBitsPerSample == 32
            && channels > 0
            && base.nSamplesPerSec > 0
            && usize::from(base.nBlockAlign) == channels * size_of::<f32>();
        if whole {
            Ok(Self {
                sample_rate: base.nSamplesPerSec,
                channels,
            })
        } else {
            Err(Error::UnsupportedFormat)
        }
    }
}

/// The format every capture is opened with: stereo 32-bit float at the rate of
/// the device, so that what is captured can be mixed and played as it comes.
pub(crate) fn capture_format(sample_rate: u32) -> WAVEFORMATEX {
    let block = (CAPTURE_CHANNELS * size_of::<f32>()) as u16;
    WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_IEEE_FLOAT as u16,
        nChannels: CAPTURE_CHANNELS as u16,
        nSamplesPerSec: sample_rate,
        nAvgBytesPerSec: sample_rate.saturating_mul(u32::from(block)),
        nBlockAlign: block,
        wBitsPerSample: 32,
        cbSize: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Media::Audio::WAVE_FORMAT_PCM;
    use windows::Win32::Media::KernelStreaming::KSDATAFORMAT_SUBTYPE_PCM;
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

    fn parse(format: WAVEFORMATEX) -> Result<OutputFormat> {
        // SAFETY: a complete struct with cbSize 0.
        unsafe { OutputFormat::read(&format) }
    }

    fn parse_extensible(subtype: GUID, bits: u16, channels: u16) -> Result<OutputFormat> {
        let mut format = WAVEFORMATEXTENSIBLE {
            Format: plain(WAVE_FORMAT_EXTENSIBLE, bits, channels),
            SubFormat: subtype,
            ..Default::default()
        };
        format.Format.cbSize = 22;
        // SAFETY: a complete extensible struct with the matching cbSize.
        unsafe { OutputFormat::read((&raw const format).cast()) }
    }

    #[test]
    fn accepts_float_in_both_ways_of_writing_it() {
        let stereo = OutputFormat {
            sample_rate: 48_000,
            channels: 2,
        };
        assert_eq!(parse(plain(WAVE_FORMAT_IEEE_FLOAT, 32, 2)).unwrap(), stereo);
        assert_eq!(
            parse_extensible(KSDATAFORMAT_SUBTYPE_IEEE_FLOAT, 32, 2).unwrap(),
            stereo
        );
        assert_eq!(
            parse_extensible(KSDATAFORMAT_SUBTYPE_IEEE_FLOAT, 32, 8)
                .unwrap()
                .channels,
            8
        );
        assert_eq!(
            parse(plain(WAVE_FORMAT_IEEE_FLOAT, 32, 1))
                .unwrap()
                .channels,
            1
        );
    }

    #[test]
    fn rejects_everything_else() {
        let mut misaligned = plain(WAVE_FORMAT_IEEE_FLOAT, 32, 2);
        misaligned.nBlockAlign = 6;
        let mut no_rate = plain(WAVE_FORMAT_IEEE_FLOAT, 32, 2);
        no_rate.nSamplesPerSec = 0;
        // Announces an extension that is too short to hold the subtype.
        let mut truncated = plain(WAVE_FORMAT_EXTENSIBLE, 32, 2);
        truncated.cbSize = 4;
        for format in [
            parse(misaligned),
            parse(no_rate),
            parse(truncated),
            parse(plain(WAVE_FORMAT_PCM, 16, 2)),
            parse(plain(WAVE_FORMAT_PCM, 32, 2)),
            parse(plain(WAVE_FORMAT_IEEE_FLOAT, 64, 2)),
            parse(plain(WAVE_FORMAT_IEEE_FLOAT, 32, 0)),
            parse(plain(0x55, 16, 2)),
            parse_extensible(KSDATAFORMAT_SUBTYPE_PCM, 32, 2),
            parse_extensible(KSDATAFORMAT_SUBTYPE_PCM, 16, 2),
            parse_extensible(GUID::zeroed(), 32, 2),
        ] {
            assert!(matches!(format, Err(Error::UnsupportedFormat)));
        }
    }

    #[test]
    fn asks_captures_for_stereo_float_at_the_rate_of_the_device() {
        for rate in [44_100, 48_000, 192_000] {
            let format = capture_format(rate);
            // The same test the device's own format has to pass.
            assert_eq!(
                parse(format).unwrap(),
                OutputFormat {
                    sample_rate: rate,
                    channels: 2
                }
            );
            let (rate_read, bytes, block) = (
                format.nSamplesPerSec,
                format.nAvgBytesPerSec,
                format.nBlockAlign,
            );
            assert_eq!((rate_read, bytes, block), (rate, rate * 8, 8));
        }
    }
}
