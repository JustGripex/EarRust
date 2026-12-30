//! The sample format of both ends: what the device mixes in, which is also
//! what the captures are asked to deliver.

use windows::Win32::Media::Audio::{WAVEFORMATEX, WAVEFORMATEXTENSIBLE, WAVEFORMATEXTENSIBLE_0};
use windows::Win32::Media::KernelStreaming::{
    SPEAKER_FRONT_CENTER, SPEAKER_FRONT_LEFT, SPEAKER_FRONT_RIGHT, WAVE_FORMAT_EXTENSIBLE,
};
use windows::Win32::Media::Multimedia::{KSDATAFORMAT_SUBTYPE_IEEE_FLOAT, WAVE_FORMAT_IEEE_FLOAT};

use crate::{Error, Result};

/// The highest rate a format may have and be played, in frames a second.
///
/// Converters are sold for rates up to this one, which is 32 times 48 000,
/// and what a device mixes in is far below it as a rule. A rate above it is
/// taken for a number that means nothing. That matters because memory is
/// sized by the rate before a single sample is played: the room for a
/// packet of a capture, the mix, what the limiter looks ahead. Without a
/// bound, a format that says four thousand million frames a second would
/// ask for memory that cannot be had, which ends the whole process, see
/// `capture::room_for` for what that leaves behind.
pub(crate) const MAX_SAMPLE_RATE: u32 = 1_536_000;

/// Layout of the interleaved 32-bit float frames the device plays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct OutputFormat {
    pub(crate) sample_rate: u32,
    pub(crate) channels: usize,
    /// Which speaker each channel is for, one bit for each as Windows numbers
    /// them, in the order of the channels: always as many bits as there are
    /// channels.
    pub(crate) mask: u32,
}

impl OutputFormat {
    /// Reads the mix format of a device. Only 32-bit float is accepted, which
    /// is what the audio engine of Windows mixes in: the samples are written
    /// as they are computed, without a conversion that could go wrong.
    ///
    /// The format has to name a speaker for each of its channels, because the
    /// captures are asked for the same layout, see [`capture_format`], and
    /// what a capture delivers for a layout that is not fully named, nobody
    /// knows. So one rule holds for every format: its mask has as many bits
    /// as it has channels, or it is refused.
    ///
    /// The extensible way of writing a format carries the mask, which is
    /// taken as it is when it passes: also one that is not the usual for
    /// its number of channels. One with fewer or more speakers than
    /// channels does not pass. The plain way carries no mask, and the
    /// extensible way may carry one of nothing, which says as little. With
    /// one or two channels neither needs one: such a format means one
    /// speaker in the middle, or a left and a right one, by definition, and
    /// that mask is put in its place, whichever way the format is written.
    /// With more channels nothing says which is which, so there is no mask
    /// to pass.
    ///
    /// A mask has 32 bits, so no format with more channels is accepted, and
    /// everything that is sized by the channels is bounded by that. What is
    /// sized by the rate is bounded by [`MAX_SAMPLE_RATE`]: a format with a
    /// rate above it is refused like one that is not float.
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
            // A mask of nothing is no mask, as in the plain way of writing.
            let mask = if mask == 0 { unnamed(channels) } else { mask };
            (subtype == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT, mask)
        } else {
            (tag == WAVE_FORMAT_IEEE_FLOAT, unnamed(channels))
        };
        // Copied out: the struct is packed, so no field of it is borrowed.
        let rate = base.nSamplesPerSec;
        let plays = float
            && base.wBitsPerSample == 32
            && channels > 0
            && (1..=MAX_SAMPLE_RATE).contains(&rate)
            && usize::from(base.nBlockAlign) == channels * size_of::<f32>();
        let named = mask.count_ones() as usize == channels;
        if plays && named {
            Ok(Self {
                sample_rate: rate,
                channels,
                mask,
            })
        } else {
            Err(Error::UnsupportedFormat)
        }
    }
}

/// The speakers of a format that names none, for as many channels: one in
/// the middle or a left and a right one, which is what one and two channels
/// mean where nothing else is said. For any other number it is nothing,
/// which no format passes with.
fn unnamed(channels: usize) -> u32 {
    match channels {
        1 => SPEAKER_FRONT_CENTER,
        2 => SPEAKER_FRONT_LEFT | SPEAKER_FRONT_RIGHT,
        _ => 0,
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
    fn one_or_two_channels_without_a_mask_are_mono_or_stereo_in_both_ways_of_writing() {
        let float = KSDATAFORMAT_SUBTYPE_IEEE_FLOAT;
        for (channels, mask) in [(1, MONO), (2, STEREO)] {
            let named = layout(usize::from(channels), mask);
            // The plain way has no mask, the extensible way one of nothing:
            // the same device, read as the same format.
            assert_eq!(
                parse(plain(WAVE_FORMAT_IEEE_FLOAT, 32, channels)).unwrap(),
                named
            );
            assert_eq!(parse_extensible(float, 32, channels, 0).unwrap(), named);
            // And a capture is asked for that mask, never for one of nothing.
            let asked = capture_format(parse_extensible(float, 32, channels, 0).unwrap());
            let asked_mask = asked.dwChannelMask;
            assert_eq!(asked_mask, mask);
        }
        // A mask that is there is taken as it is, also with two channels.
        assert_eq!(
            parse_extensible(float, 32, 2, 0x600).unwrap(),
            layout(2, 0x600)
        );
        // Being float is asked all the same.
        let pcm = parse_extensible(KSDATAFORMAT_SUBTYPE_PCM, 32, 2, 0);
        assert!(matches!(pcm, Err(Error::UnsupportedFormat)));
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
        // Also one that is not the usual for its number of channels, as
        // long as it names one speaker for each: front and side without a
        // centre, one channel on the left, and all 32 bits there are.
        for (channels, mask) in [(6, 0x60f), (1, 0x1), (2, 0x600), (32, u32::MAX)] {
            assert_eq!(
                parse_extensible(float, 32, channels, mask).unwrap(),
                layout(usize::from(channels), mask)
            );
        }
    }

    #[test]
    fn a_format_that_does_not_name_a_speaker_for_each_channel_is_refused() {
        let refused =
            |format: Result<OutputFormat>| matches!(format, Err(Error::UnsupportedFormat));
        // Written the plain way, only one and two channels mean something.
        for channels in [3, 4, 6, 8] {
            assert!(refused(parse(plain(WAVE_FORMAT_IEEE_FLOAT, 32, channels))));
        }
        let float = KSDATAFORMAT_SUBTYPE_IEEE_FLOAT;
        for (channels, mask) in [
            // A mask of nothing for more than two channels.
            (3, 0),
            (4, 0),
            (6, 0),
            (8, 0),
            // Fewer speakers than channels.
            (2, MONO),
            (6, STEREO),
            (8, FIVE_ONE),
            // More speakers than channels.
            (1, STEREO),
            (2, FIVE_ONE),
            (6, SEVEN_ONE),
            // More channels than a mask can name.
            (33, u32::MAX),
            (64, u32::MAX),
        ] {
            assert!(
                refused(parse_extensible(float, 32, channels, mask)),
                "{channels} channels with the mask {mask:#x}"
            );
        }
    }

    #[test]
    fn a_rate_is_played_up_to_the_highest_there_is_and_refused_beyond() {
        let at = |rate: u32| {
            let mut format = plain(WAVE_FORMAT_IEEE_FLOAT, 32, 2);
            format.nSamplesPerSec = rate;
            parse(format)
        };
        assert_eq!(MAX_SAMPLE_RATE, 32 * 48_000);
        for rate in [1, 8_000, 44_100, 192_000, 384_000, 768_000, MAX_SAMPLE_RATE] {
            assert_eq!(at(rate).unwrap().sample_rate, rate);
        }
        for rate in [0, MAX_SAMPLE_RATE + 1, 1 << 24, u32::MAX] {
            assert!(matches!(at(rate), Err(Error::UnsupportedFormat)), "{rate}");
        }
        // What is sized by the rate has an end with that: the room for a
        // packet of a capture is 200 ms of the format, in all 32 channels.
        let most = OutputFormat {
            sample_rate: MAX_SAMPLE_RATE,
            channels: 32,
            mask: u32::MAX,
        };
        assert_eq!(crate::capture::packet_room(most), 307_200 * 32);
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
            (4, 0x33),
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
