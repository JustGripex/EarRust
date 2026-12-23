//! WASAPI loopback capture on a dedicated thread.

use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::sync::{Arc, mpsc};
use std::time::Instant;

use windows::Win32::Foundation::{HANDLE, WAIT_EVENT, WAIT_FAILED, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SESSIONFLAGS_DISPLAY_HIDE, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_LOOPBACK, AUDCLNT_STREAMFLAGS_NOPERSIST,
    DEVICE_STATE_ACTIVE, IAudioCaptureClient, IAudioClient, IMMDevice, IMMDeviceEnumerator, IMMEndpoint,
    MMDeviceEnumerator, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::System::Threading::{CreateEventW, WaitForMultipleObjects};
use windows::core::{HSTRING, Interface, PCWSTR};

use crate::analyzer::Analyzer;
use crate::feed::{Feed, Shared};
use crate::format::StreamFormat;
use crate::{Config, Error, Result};

/// Windows gives even a loopback stream an audio session. These flags ask the
/// system volume mixer to hide it and keep no record of it in the registry, but
/// session enumeration still reports it under this process.
const STREAM_FLAGS: u32 = AUDCLNT_STREAMFLAGS_LOOPBACK
    | AUDCLNT_STREAMFLAGS_EVENTCALLBACK
    | AUDCLNT_STREAMFLAGS_NOPERSIST
    | AUDCLNT_SESSIONFLAGS_DISPLAY_HIDE;
/// Room for the thread to be scheduled late without losing packets.
const BUFFER_100NS: i64 = 100 * 10_000;
/// How often an idle stream is polled, only to notice that its device is gone.
const IDLE_CHECK_MS: u32 = 500;

/// Initializes the current thread as MTA and uninitializes it on drop.
/// Every COM object created after this guard must be dropped before it.
struct ComGuard;

impl ComGuard {
    fn new() -> windows::core::Result<Self> {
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

pub(crate) fn create_event(manual_reset: bool) -> windows::core::Result<OwnedHandle> {
    // SAFETY: the new handle is valid and owned by nobody else.
    unsafe {
        let handle = CreateEventW(None, manual_reset, false, PCWSTR::null())?;
        Ok(OwnedHandle::from_raw_handle(handle.0))
    }
}

/// Thread body: opens the device, reports the outcome through `opened`, then
/// captures until `stop` is signaled or the device fails.
pub(crate) fn run(
    device_id: &str,
    config: &Config,
    shared: Arc<Shared>,
    stop: &OwnedHandle,
    opened: mpsc::SyncSender<Result<()>>,
) {
    let stream = match ComGuard::new().map_err(Error::from).and_then(|com| Stream::open(device_id, com)) {
        Ok(stream) => stream,
        Err(error) => {
            // The caller waits for this message, so it is still listening.
            let _ = opened.send(Err(error));
            return;
        }
    };
    let feed = Feed::new(shared, Analyzer::new(stream.format.sample_rate, config));
    let _ = opened.send(Ok(()));
    // An error here means the device went away or changed its format. The feed
    // reports the end of the stream; the owner decides whether to start again.
    let _ = stream.capture(feed, stop);
}

// Fields drop in declaration order: COM objects first, COM itself last.
struct Stream {
    capture: IAudioCaptureClient,
    client: IAudioClient,
    packet_ready: OwnedHandle,
    format: StreamFormat,
    _com: ComGuard,
}

impl Stream {
    fn open(device_id: &str, com: ComGuard) -> Result<Self> {
        let device = find_output(device_id)?;
        let packet_ready = create_event(false)?;
        // SAFETY: plain COM calls on live objects; the mix format is read
        // before it is freed, and the event outlives the client.
        unsafe {
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            let mix_format = client.GetMixFormat()?;
            let format = StreamFormat::read(mix_format);
            let initialized = client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                STREAM_FLAGS,
                BUFFER_100NS,
                0,
                mix_format,
                None,
            );
            CoTaskMemFree(Some(mix_format.cast()));
            let format = format?;
            initialized?;
            client.SetEventHandle(HANDLE(packet_ready.as_raw_handle()))?;
            let capture = client.GetService()?;
            client.Start()?;
            Ok(Self { capture, client, packet_ready, format, _com: com })
        }
    }

    fn capture(&self, mut feed: Feed, stop: &OwnedHandle) -> windows::core::Result<()> {
        const STOP: WAIT_EVENT = WAIT_OBJECT_0;
        let events = [HANDLE(stop.as_raw_handle()), HANDLE(self.packet_ready.as_raw_handle())];
        let mut mono = Vec::new();
        loop {
            let timeout = match feed.check_silence(Instant::now()) {
                // Rounded up: waking just before the deadline would spin.
                Some(remaining) => remaining.as_millis() as u32 + 1,
                None => IDLE_CHECK_MS,
            };
            // SAFETY: both handles are owned by live values for the whole call.
            match unsafe { WaitForMultipleObjects(&events, false, timeout) } {
                STOP => return Ok(()),
                WAIT_FAILED => return Err(windows::core::Error::from_thread()),
                _ => self.drain(&mut feed, &mut mono)?,
            }
        }
    }

    fn drain(&self, feed: &mut Feed, mono: &mut Vec<f32>) -> windows::core::Result<()> {
        // SAFETY: the buffer is only read between GetBuffer and ReleaseBuffer,
        // and `frames` is the length WASAPI reports for it.
        unsafe {
            while self.capture.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                self.capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                // With the silent flag set the buffer content is undefined.
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                    mono.clear();
                    mono.resize(frames as usize, 0.0);
                } else {
                    let bytes = frames as usize * self.format.frame_bytes();
                    self.format.downmix(std::slice::from_raw_parts(data, bytes), mono);
                }
                self.capture.ReleaseBuffer(frames)?;
                feed.samples(mono, Instant::now());
            }
        }
        Ok(())
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: the client is alive. Stop only fails on a lost device, which
        // has nothing left to stop.
        let _ = unsafe { self.client.Stop() };
    }
}

/// Finds an active render endpoint. Anything else is rejected before a stream
/// is opened: opening a microphone would switch on its in-use indicator.
fn find_output(device_id: &str) -> Result<IMMDevice> {
    // SAFETY: plain COM calls on live objects; the id string outlives the call.
    unsafe {
        let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = enumerator.GetDevice(&HSTRING::from(device_id)).map_err(|_| Error::DeviceNotFound)?;
        if device.cast::<IMMEndpoint>()?.GetDataFlow()? != eRender {
            return Err(Error::NotAnOutput);
        }
        if device.GetState()? != DEVICE_STATE_ACTIVE {
            return Err(Error::DeviceNotFound);
        }
        Ok(device)
    }
}
