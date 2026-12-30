//! The sample format of both ends: what the device mixes in, which is also
//! what the captures are asked to deliver.

use windows::Win32::Media::Audio::{WAVEFORMATEX, WAVEFORMATEXTENSIBLE, WAVEFORMATEXTENSIBLE_0};
use windows::Win32::Media::KernelStreaming::{
    SPEAKER_FRONT_CENTER, SPEAKER_FRONT_LEFT, SPEAKER_FRONT_RIGHT, WAVE_FORMAT_EXTENSIBLE,
};
use windows::Win32::Media::Multimedia::{KSDATAFORMAT_SUBTYPE_IEEE_FLOAT, WAVE_FORMAT_IEEE_FLOAT};

use crate::{Error, Result};

/// Layout of the interleaved 32-bit float frames the device plays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct OutputFormat {
    pub(crate) sample_rate: u32,
    pub(crate) channels: usize,
    /// Which speaker each channel is for, one bit for each as Windows numbers
    /// them, in the order of the channels. Zero is what a device says that
    /// names no speakers.
    pub(crate) mask: u32,
}

impl OutputFormat {
    /// Reads the mix format of a device. Only 32-bit float is accepted, which
    /// is what the audio engine of Windows mixes in: the samples are written
    /// as they are computed, without a conversion that could go wrong.
    ///
    /// The format has to say where its channels are, because the captures are
    /// asked for the same layout, see [`capture_format`]. The extensible way
    /// of writing a format carries a mask for that, which is taken as it is.
    /// The plain way carries none. With one or two channels it needs none:
    /// such a format means one speaker in the middle, or a left and a right
    /// one, by definition, and that mask is put in its place. With more
    /// channels nothing says which is which, and the format is refused: what
    /// a capture would deliver for a layout that nobody named, nobody knows.
    ///
    /// # Safety
    /// `format` must point to a valid `WAVEFORMATEX` followed by the `cbSize`
    /// extra bytes it announces.
    pub(crate) unsafe fn read(format: *const WAVEFORMATEX) -> Result<Self> {
        // SAFETY: valid for reads per this function's contract.
        let base = unsafe { format.read_unaligned() };
        let extra = size_of::<WAVEFORMATEXTENSIBLE>() - size_of::<WAVEFORMATEX>();
        let tag = u32::from(base.wFormatTag);
        let channels = usize::from(base.nChannels);
        let (float, mask) = if tag == WAVE_FORMAT_EXTENSIBLE && usize::from(base.cbSize) >= extra {
            // SAFETY: cbSize confirms that the extensible part follows.
            let whole = unsafe { format.cast::<WAVEFORMATEXTENSIBLE>().read_unaligned() };
            let (subtype, mask) = (whole.SubFormat, whole.dwChannelMask);
            (subtype == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT, Some(mask))
        } else {
            let mask = match channels {
                1 => Some(SPEAKER_FRONT_CENTER),
                2 => Some(SPEAKER_FRONT_LEFT | SPEAKER_FRONT_RIGHT),
                _ => None,
            };
            (tag == WAVE_FORMAT_IEEE_FLOAT, mask)
        };
        let plays = float
            && base.wBitsPerSample == 32
            && channels > 0
            && base.nSamplesPerSec > 0
            && usize::from(base.nBlockAlign) == channels * size_of::<f32>();
        match mask {
            Some(mask) if plays => Ok(Self {
                sample_rate: base.nSamplesPerSec,
                channels,
                mask,
            }),
            _ => Err(Error::UnsupportedFormat),
        }
    }
}

/// The format every capture is opened with: that of the device, channel for
/// channel, so that what is captured can be mixed and played as it comes.
///
/// A capture delivers whatever layout it is asked for, and Windows converts
/// what the process plays into it. Asked for another layout than that of the
/// device, it does not deliver the same samples in fewer channels: a stereo
/// capture on a device with eight channels was measured to deliver 0.212
/// times what the device plays on its front left and right channel. Asked for
/// the layout of the device, it delivered exactly what the device plays, see
/// the module `capture`. So nothing else is ever asked for, and a capture
/// that Windows refuses in this layout is a source that fails.
pub(crate) fn capture_format(format: OutputFormat) -> WAVEFORMATEXTENSIBLE {
    // The channels were read from a field of 16 bits, so they fit into one.
    let channels = format.channels as u16;
    let block = channels.saturating_mul(size_of::<f32>() as u16);
    WAVEFORMATEXTENSIBLE {
        Format: WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_EXTENSIBLE as u16,
            nChannels: channels,
            nSamplesPerSec: format.sample_rate,
            nAvgBytesPerSec: format.sample_rate.saturating_mul(u32::from(block)),
            nBlockAlign: block,
            wBitsPerSample: 32,
            cbSize: (size_of::<WAVEFORMATEXTENSIBLE>() - size_of::<WAVEFORMATEX>()) as u16,
        },
        Samples: WAVEFORMATEXTENSIBLE_0 {
            wValidBitsPerSample: 32,
        },
        dwChannelMask: format.mask,
        SubFormat: KSDATAFORMAT_SUBTYPE_IEEE_FLOAT,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Media::Audio::WAVE_FORMAT_PCM;
    use windows::Win32::Media::KernelStreaming::KSDATAFORMAT_SUBTYPE_PCM;
    use windows::core::GUID;

    /// Front left and right, centre, bass, back left and right, side left
    /// and right: the mask of the device with eight channels on which the
    /// captures were measured.
    const SEVEN_ONE: u32 = 0x63f;
    const FIVE_ONE: u32 = 0x3f;
    const STEREO: u32 = 0x3;
    const MONO: u32 = 0x4;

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

    fn parse_whole(format: &WAVEFORMATEXTENSIBLE) -> Result<OutputFormat> {
        // SAFETY: a complete extensible struct with the matching cbSize.
        unsafe { OutputFormat::read((&raw const *format).cast()) }
    }

    fn parse_extensible(
        subtype: GUID,
        bits: u16,
        channels: u16,
        mask: u32,
    ) -> Result<OutputFormat> {
        let mut format = WAVEFORMATEXTENSIBLE {
            Format: plain(WAVE_FORMAT_EXTENSIBLE, bits, channels),
            SubFormat: subtype,
            dwChannelMask: mask,
            ..Default::default()
        };
        format.Format.cbSize = 22;
        parse_whole(&format)
    }

    fn layout(channels: usize, mask: u32) -> OutputFormat {
        OutputFormat {
            sample_rate: 48_000,
            channels,
            mask,
        }
    }

    #[test]
    fn accepts_float_in_both_ways_of_writing_it() {
        let float = KSDATAFORMAT_SUBTYPE_IEEE_FLOAT;
        assert_eq!(
            parse(plain(WAVE_FORMAT_IEEE_FLOAT, 32, 2)).unwrap(),
            layout(2, STEREO)
        );
        assert_eq!(
            parse_extensible(float, 32, 2, STEREO).unwrap(),
            layout(2, STEREO)
        );
        assert_eq!(
            parse(plain(WAVE_FORMAT_IEEE_FLOAT, 32, 1)).unwrap(),
            layout(1, MONO)
        );
    }

    #[test]
    fn takes_the_layout_as_the_device_says_it() {
        let float = KSDATAFORMAT_SUBTYPE_IEEE_FLOAT;
        for (channels, mask) in [(1, MONO), (2, STEREO), (6, FIVE_ONE), (8, SEVEN_ONE)] {
            assert_eq!(
                parse_extensible(float, 32, channels, mask).unwrap(),
                layout(usize::from(channels), mask)
            );
        }
        // Also one that is not the usual for its number of channels, and one
        // that names no speakers at all: nothing is put in its place.
        assert_eq!(
            parse_extensible(float, 32, 6, 0x60f).unwrap(),
            layout(6, 0x60f)
        );
        assert_eq!(parse_extensible(float, 32, 4, 0).unwrap(), layout(4, 0));
        assert_eq!(parse_extensible(float, 32, 2, MONO).unwrap().mask, MONO);
    }

    #[test]
    fn a_format_that_does_not_say_where_its_channels_are_is_refused() {
        // Written the plain way, only one and two channels mean something.
        for channels in [3, 4, 6, 8] {
            assert!(matches!(
                parse(plain(WAVE_FORMAT_IEEE_FLOAT, 32, channels)),
                Err(Error::UnsupportedFormat)
            ));
        }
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
            parse_extensible(KSDATAFORMAT_SUBTYPE_PCM, 32, 2, STEREO),
            parse_extensible(KSDATAFORMAT_SUBTYPE_PCM, 16, 2, STEREO),
            parse_extensible(GUID::zeroed(), 32, 2, STEREO),
            parse_extensible(KSDATAFORMAT_SUBTYPE_IEEE_FLOAT, 32, 0, 0),
        ] {
            assert!(matches!(format, Err(Error::UnsupportedFormat)));
        }
    }

    #[test]
    fn asks_captures_for_the_layout_of_the_device() {
        let layouts = [
            (1, MONO),
            (2, STEREO),
            (6, FIVE_ONE),
            (8, SEVEN_ONE),
            (4, 0),
        ];
        for rate in [44_100, 48_000, 96_000, 192_000] {
            for (channels, mask) in layouts {
                let device = OutputFormat {
                    sample_rate: rate,
                    channels,
                    mask,
                };
                let asked = capture_format(device);
                // What is asked for reads as the format of the device again,
                // by the same test that one had to pass.
                assert_eq!(parse_whole(&asked).unwrap(), device);

                let base = asked.Format;
                let (tag, extra) = (base.wFormatTag, base.cbSize);
                assert_eq!(u32::from(tag), WAVE_FORMAT_EXTENSIBLE);
                assert_eq!(extra, 22);
                let block = channels as u32 * 4;
                let (bytes, align) = (base.nAvgBytesPerSec, base.nBlockAlign);
                assert_eq!((bytes, u32::from(align)), (rate * block, block));
                // SAFETY: every way of reading these two bytes is a number.
                let valid = unsafe { asked.Samples.wValidBitsPerSample };
                assert_eq!(valid, 32);
            }
        }
    }

    #[test]
    fn the_format_asked_for_is_as_large_as_windows_reads_it() {
        // `cbSize` promises 22 bytes behind the plain part, which is what
        // there is: the struct is packed, without room between its fields.
        assert_eq!(size_of::<WAVEFORMATEX>(), 18);
        assert_eq!(size_of::<WAVEFORMATEXTENSIBLE>(), 40);
    }
}
