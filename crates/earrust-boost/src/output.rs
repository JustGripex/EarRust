//! The stream the mix is played through, on the output device.

use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

use windows::Win32::Foundation::{E_UNEXPECTED, HANDLE};
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
    AUDCLNT_STREAMFLAGS_NOPERSIST, DEVICE_STATE_ACTIVE, IAudioClient, IAudioRenderClient,
    IMMDevice, IMMDeviceEnumerator, IMMEndpoint, MMDeviceEnumerator, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize,
};
use windows::Win32::System::Threading::CreateEventW;
use windows::core::{GUID, HSTRING, Interface, PCWSTR};

use crate::format::OutputFormat;
use crate::mix::Mixer;
use crate::{Error, Result};

/// The audio session every booster plays in. With one fixed session, Windows
/// shows a single entry for the boost on a device, whatever is started and
/// stopped there.
const SESSION: GUID = GUID::from_u128(0x8ceb1dc9_740b_4b4a_af75_22cbb9c56b34);
/// Windows tells this thread when the device has taken sound, and keeps no
/// volume for the session in the registry: a level somebody once set there
/// would silently change what every boost means.
const STREAM_FLAGS: u32 = AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_NOPERSIST;
/// Two of the device's usual periods: one is being played, one is the room
/// this thread has to come late. Everything in the buffer is delay.
const BUFFER_100NS: i64 = 20 * 10_000;
/// The period of nearly every device, taken when the device does not tell.
const USUAL_PERIOD_100NS: i64 = 10 * 10_000;
/// How many times the size it was asked for the buffer of the stream may
/// have before the stream is refused, see [`staging_room`]. That is one
/// second of it.
const MAX_BUFFER_FACTOR: u64 = 50;

/// Samples of the mix to keep room for when the stream in `format` says
/// that its buffer has `reported` frames, or `None` if no stream is played
/// with that size.
///
/// Windows makes the buffer as large as it needs, which is more than it was
/// asked for, and the room follows what it says: the buffer is filled to
/// the brim. But memory that cannot be had ends the whole process, with
/// sessions at their markers and nobody left to give them their levels
/// back, as with the buffer of a capture, see `capture::room_for`. So a
/// size beyond [`MAX_BUFFER_FACTOR`] times what was asked is not followed:
/// the stream does not start, and with it no booster.
///
/// The bound is wide, because what Windows adds was not measured across
/// devices. All of the buffer is delay, so a stream with a second of it
/// would play every app a second late: nothing is lost with a device that
/// is refused here, if there is one.
fn staging_room(format: OutputFormat, reported: u32) -> Option<usize> {
    let asked = (u64::from(format.sample_rate) * BUFFER_100NS as u64).div_ceil(10_000_000);
    let within = u64::from(reported) <= asked.saturating_mul(MAX_BUFFER_FACTOR);
    within.then(|| (reported as usize).saturating_mul(format.channels))
}

/// Initializes the current thread as MTA and uninitializes it on drop.
/// Every COM object created after this guard must be dropped before it.
pub(crate) struct ComGuard;

impl ComGuard {
    pub(crate) fn new() -> windows::core::Result<Self> {
        // SAFETY: paired with CoUninitialize on the same thread by the guard.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
        Ok(Self)
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        // SAFETY: only constructed after a successful CoInitializeEx.
        unsafe { CoUninitialize() };
    }
}

/// A new event that resets itself when a wait has seen it.
pub(crate) fn create_event() -> windows::core::Result<OwnedHandle> {
    // SAFETY: the new handle is valid and owned by nobody else.
    unsafe {
        let handle = CreateEventW(None, false, false, PCWSTR::null())?;
        Ok(OwnedHandle::from_raw_handle(handle.0))
    }
}

/// A running render stream in the mix format of its device.
// Fields drop in declaration order: the service before the client it is of.
pub(crate) struct Output {
    render: IAudioRenderClient,
    client: IAudioClient,
    space_ready: OwnedHandle,
    format: OutputFormat,
    /// Frames the buffer of the stream holds.
    buffer_frames: u32,
    /// Frames the device takes at a time.
    period_frames: usize,
    /// The mix is made here and copied over, so that it never depends on how
    /// the buffer of Windows is aligned. As large as that buffer.
    staging: Vec<f32>,
}

impl Output {
    /// Opens and starts a stream on the playback device with this endpoint id.
    /// Until something is written, it plays silence.
    pub(crate) fn open(device_id: &str) -> Result<Self> {
        let device = find_output(device_id)?;
        let space_ready = create_event()?;
        // SAFETY: plain COM calls on live objects; the mix format is read
        // before it is freed, and the session id and the event outlive the
        // calls that take them.
        unsafe {
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            // The stream is opened with the mix format itself, as the device
            // gave it. So the layout that is read from it here is the one
            // the stream plays, and the one the captures are asked for.
            let mix_format = client.GetMixFormat()?;
            let format = OutputFormat::read(mix_format);
            // A format that is not float is not even tried: the samples
            // written later would be read as something else, which is noise.
            let initialized = match format {
                Ok(_) => client.Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    STREAM_FLAGS,
                    BUFFER_100NS,
                    0,
                    mix_format,
                    Some(&SESSION),
                ),
                Err(_) => Ok(()),
            };
            CoTaskMemFree(Some(mix_format.cast()));
            let format = format?;
            initialized?;
            client.SetEventHandle(HANDLE(space_ready.as_raw_handle()))?;
            let buffer_frames = client.GetBufferSize()?;
            // Before anything is made for it, see `staging_room`.
            let room = staging_room(format, buffer_frames)
                .ok_or_else(|| windows::core::Error::from(E_UNEXPECTED))?;

            let mut period = 0;
            if client.GetDevicePeriod(Some(&mut period), None).is_err() || period <= 0 {
                period = USUAL_PERIOD_100NS;
            }
            let period_frames =
                (period as u64 * u64::from(format.sample_rate) / 10_000_000) as usize;

            let render = client.GetService()?;
            client.Start()?;
            Ok(Self {
                render,
                client,
                space_ready,
                format,
                buffer_frames,
                period_frames: period_frames.clamp(1, buffer_frames.max(1) as usize),
                staging: vec![0.0; room],
            })
        }
    }

    pub(crate) fn format(&self) -> OutputFormat {
        self.format
    }

    /// Frames the device takes at a time.
    pub(crate) fn period_frames(&self) -> usize {
        self.period_frames
    }

    /// Signaled whenever the device has taken sound and the buffer has room.
    pub(crate) fn space_ready(&self) -> HANDLE {
        HANDLE(self.space_ready.as_raw_handle())
    }

    /// Fills the room in the buffer with the next part of the mix. An error
    /// means that the stream has ended: the device is gone or was set up anew.
    ///
    /// `stopped` is asked once more right before anything is handed to the
    /// device, and silence is handed over if it says yes: see where the
    /// thread asks the same before it calls this.
    pub(crate) fn fill(
        &mut self,
        mixer: &mut Mixer,
        stopped: impl Fn() -> bool,
    ) -> windows::core::Result<()> {
        // SAFETY: plain COM calls on live objects. The buffer is only written
        // between GetBuffer and ReleaseBuffer, it has room for `free` frames
        // of the stream's format, and `staging` holds at least as many because
        // `free` is never more than the whole buffer.
        unsafe {
            let free = self
                .buffer_frames
                .saturating_sub(self.client.GetCurrentPadding()?);
            if free == 0 {
                return Ok(());
            }
            let staged = &mut self.staging[..free as usize * self.format.channels];
            let silent = mixer.render(staged);
            let data = self.render.GetBuffer(free)?;
            if silent || data.is_null() || stopped() {
                // Tells Windows that nothing needs to be mixed in or played.
                self.render
                    .ReleaseBuffer(free, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)
            } else {
                std::ptr::copy_nonoverlapping(
                    staged.as_ptr().cast::<u8>(),
                    data,
                    size_of_val(staged),
                );
                self.render.ReleaseBuffer(free, 0)
            }
        }
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        // SAFETY: the client is alive. Stop only fails on a lost device, which
        // has nothing left to stop.
        let _ = unsafe { self.client.Stop() };
    }
}

/// Finds an active render endpoint. Anything else is rejected before a stream
/// is opened: a stream on a microphone would switch on its in-use indicator.
fn find_output(device_id: &str) -> Result<IMMDevice> {
    // SAFETY: plain COM calls on live objects; the id string outlives the call.
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = enumerator
            .GetDevice(&HSTRING::from(device_id))
            .map_err(|_| Error::DeviceNotFound)?;
        if device.cast::<IMMEndpoint>()?.GetDataFlow()? != eRender {
            return Err(Error::NotAnOutput);
        }
        if device.GetState()? != DEVICE_STATE_ACTIVE {
            return Err(Error::DeviceNotFound);
        }
        Ok(device)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_room_for_the_mix_follows_the_buffer_that_windows_made_within_reason() {
        let layout = |sample_rate, channels| OutputFormat {
            sample_rate,
            channels,
            mask: 0,
        };
        // Asked for 20 ms, which is 960 frames. Windows adds to that.
        let stereo = layout(48_000, 2);
        for reported in [0, 480, 960, 1_056, 2_048, 48_000] {
            let room = staging_room(stereo, reported);
            assert_eq!(room, Some(reported as usize * 2), "{reported}");
        }
        // Beyond fifty times what was asked, a second of delay, there is no
        // stream, and so nothing that memory would be asked for.
        assert_eq!(MAX_BUFFER_FACTOR, 50);
        for reported in [48_001, 1_000_000, u32::MAX / 2, u32::MAX] {
            assert_eq!(staging_room(stereo, reported), None, "{reported}");
        }
        // Counted in frames of the rate, and in samples of the layout.
        let wide = layout(96_000, 8);
        assert_eq!(staging_room(wide, 96_000), Some(96_000 * 8));
        assert_eq!(staging_room(wide, 96_001), None);
        // Rounded up, so that a rate which 20 ms do not divide loses nothing.
        assert_eq!(staging_room(layout(44_100, 2), 44_100), Some(88_200));
        assert_eq!(staging_room(layout(11_025, 1), 11_050), Some(11_050));
        assert_eq!(staging_room(layout(11_025, 1), 11_051), None);
        // The largest there can be: every rate that is played, see
        // `format::MAX_SAMPLE_RATE`, with all 32 channels.
        let most = layout(crate::format::MAX_SAMPLE_RATE, 32);
        let frames = crate::format::MAX_SAMPLE_RATE;
        assert_eq!(staging_room(most, frames), Some(frames as usize * 32));
        assert_eq!(staging_room(most, frames + 1), None);
    }
}
