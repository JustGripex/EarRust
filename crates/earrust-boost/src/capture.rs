//! Captures what one process plays, with the process loopback of WASAPI.
//!
//! Such a capture hears the process and everything it started before their
//! sound reaches the device, and before the volume that Windows keeps for the
//! app is applied. It listens to programs only: no microphone is involved.

use std::ffi::c_void;
use std::os::windows::io::{AsRawHandle, OwnedHandle};
use std::sync::{OnceLock, mpsc};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{E_UNEXPECTED, ERROR_TIMEOUT, HANDLE};
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_LOOPBACK,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, AUDIOCLIENT_ACTIVATION_PARAMS,
    AUDIOCLIENT_ACTIVATION_PARAMS_0, AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
    AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS, IActivateAudioInterfaceAsyncOperation,
    IActivateAudioInterfaceCompletionHandler, IActivateAudioInterfaceCompletionHandler_Impl,
    IAudioCaptureClient, IAudioClient, PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
    VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
};
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::core::{GUID, HRESULT, IUnknown, Interface, PCWSTR, Ref, implement, s, w};

use crate::format::{CAPTURE_CHANNELS, capture_format};
use crate::output::create_event;

/// A loopback capture cannot say which format it would like, so it is told
/// one, and Windows converts what the process plays into it.
///
/// The event is asked for although nobody waits for it: the captures are
/// looked at whenever the device takes sound, which is often enough. But it is
/// with an event that Microsoft's own example opens such a capture, and that
/// this set of flags was seen to work; a capture of this kind does not offer
/// everything an ordinary one does, so the trodden path is taken.
const STREAM_FLAGS: u32 = AUDCLNT_STREAMFLAGS_LOOPBACK
    | AUDCLNT_STREAMFLAGS_EVENTCALLBACK
    | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
    | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
/// Room for this thread to come late without losing sound.
const BUFFER_100NS: i64 = 200 * 10_000;
/// After this long without an answer, opening a capture has failed. Windows
/// answers within milliseconds or not at all.
const OPEN_TIMEOUT: Duration = Duration::from_secs(3);
/// Packets taken from one capture in one go. More than that are never waiting;
/// the bound only keeps a capture that misbehaves from holding up the others.
const MAX_PACKETS: usize = 256;

/// `ActivateAudioInterfaceAsync` of `mmdevapi.dll`.
type Activate = unsafe extern "system" fn(
    device: PCWSTR,
    interface: *const GUID,
    params: *const PROPVARIANT,
    handler: *mut c_void,
    operation: *mut *mut c_void,
) -> HRESULT;

/// Looks the function up when it is first needed, instead of linking to it.
///
/// Linked, `mmdevapi.dll` would be one more DLL that the program needs before
/// it starts, and the DLLs that one needs in turn would be searched for next
/// to the program, where anybody can put a file. Here the DLL comes from the
/// system folder and nowhere else, and only once an app is boosted.
fn activate() -> windows::core::Result<Activate> {
    static FOUND: OnceLock<windows::core::Result<Activate>> = OnceLock::new();
    FOUND
        .get_or_init(|| {
            // SAFETY: both names are constant strings that end in a zero, and
            // the function has had this signature since Windows 8. The module
            // is never freed, so the address stays valid.
            unsafe {
                let module =
                    LoadLibraryExW(w!("mmdevapi.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
                let address = GetProcAddress(module, s!("ActivateAudioInterfaceAsync"))
                    .ok_or_else(windows::core::Error::from_thread)?;
                Ok(std::mem::transmute::<
                    unsafe extern "system" fn() -> isize,
                    Activate,
                >(address))
            }
        })
        .clone()
}

/// Tells the thread that waits for a capture that Windows has answered.
#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Answered(mpsc::Sender<()>);

impl IActivateAudioInterfaceCompletionHandler_Impl for Answered_Impl {
    fn ActivateCompleted(
        &self,
        _operation: Ref<IActivateAudioInterfaceAsyncOperation>,
    ) -> windows::core::Result<()> {
        // Nobody listens any more when the source was taken back meanwhile.
        let _ = self.0.send(());
        Ok(())
    }
}

/// A `PROPVARIANT` that holds a blob, laid out by hand: the type of the
/// `windows` crate hides its fields.
#[repr(C)]
struct BlobVariant {
    vt: u16,
    reserved: [u16; 3],
    size: u32,
    data: *const u8,
}

/// `VT_BLOB`.
const VARIANT_BLOB: u16 = 65;

// What is passed as a `PROPVARIANT` must be as large as one.
const _: () = assert!(size_of::<BlobVariant>() == size_of::<PROPVARIANT>());

/// What Windows is asked for, kept in one place in memory for as long as the
/// request runs: the variant points at the parameters.
struct Request {
    params: AUDIOCLIENT_ACTIVATION_PARAMS,
    variant: BlobVariant,
}

/// A capture that Windows has been asked for and has not delivered yet.
///
/// Asking does not wait for the answer, so that the sources already playing
/// are not held up while one more is opened.
pub(crate) struct Opening {
    operation: IActivateAudioInterfaceAsyncOperation,
    answered: mpsc::Receiver<()>,
    deadline: Instant,
    /// Not known to be copied by Windows before the answer, so it stays.
    _request: Box<Request>,
}

impl Opening {
    /// Asks Windows for a capture of the process `pid` and of the processes
    /// it started.
    pub(crate) fn begin(pid: u32, now: Instant) -> windows::core::Result<Self> {
        let mut request = Box::new(Request {
            params: AUDIOCLIENT_ACTIVATION_PARAMS {
                ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
                Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                    ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                        TargetProcessId: pid,
                        ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
                    },
                },
            },
            variant: BlobVariant {
                vt: VARIANT_BLOB,
                reserved: [0; 3],
                size: size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
                data: std::ptr::null(),
            },
        });
        request.variant.data = (&raw const request.params).cast();

        let (sender, answered) = mpsc::channel();
        let handler: IActivateAudioInterfaceCompletionHandler = Answered(sender).into();
        let activate = activate()?;
        // SAFETY: the variant has the layout of a PROPVARIANT with a blob, and
        // it and the parameters it points at live in a box that this value
        // keeps, so they do not move and outlive the request. The handler is a
        // live COM object, of which Windows takes a reference of its own, and
        // what comes back on success is an operation that this value owns.
        let operation = unsafe {
            let mut operation = std::ptr::null_mut();
            activate(
                VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
                &IAudioClient::IID,
                (&raw const request.variant).cast(),
                handler.as_raw(),
                &mut operation,
            )
            .ok()?;
            IActivateAudioInterfaceAsyncOperation::from_raw(operation)
        };
        Ok(Self {
            operation,
            answered,
            deadline: now + OPEN_TIMEOUT,
            _request: request,
        })
    }

    /// Looks whether Windows has answered. `None` means not yet; otherwise the
    /// capture, already running and delivering at `sample_rate`, or the reason
    /// why there is none.
    pub(crate) fn poll(
        &self,
        sample_rate: u32,
        now: Instant,
    ) -> Option<windows::core::Result<Capture>> {
        match self.answered.try_recv() {
            Ok(()) => Some(self.finish(sample_rate)),
            Err(mpsc::TryRecvError::Empty) if now < self.deadline => None,
            Err(mpsc::TryRecvError::Empty) => Some(Err(ERROR_TIMEOUT.into())),
            // The handler is gone without having been called.
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(E_UNEXPECTED.into())),
        }
    }

    fn finish(&self, sample_rate: u32) -> windows::core::Result<Capture> {
        let format = capture_format(sample_rate);
        let packet_ready = create_event()?;
        // SAFETY: plain COM calls on live objects; the results are written
        // into locals, the format outlives the call that reads it, and the
        // event is kept for as long as the client that signals it.
        unsafe {
            let (mut result, mut activated) = (HRESULT(0), None::<IUnknown>);
            self.operation
                .GetActivateResult(&mut result, &mut activated)?;
            result.ok()?;
            let client: IAudioClient = activated.ok_or(E_UNEXPECTED)?.cast()?;
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                STREAM_FLAGS,
                BUFFER_100NS,
                0,
                &format,
                None,
            )?;
            client.SetEventHandle(HANDLE(packet_ready.as_raw_handle()))?;
            let capture = client.GetService()?;
            client.Start()?;
            Ok(Capture {
                capture,
                client,
                _packet_ready: packet_ready,
            })
        }
    }
}

/// What a capture delivered.
pub(crate) enum Packet<'a> {
    /// Interleaved stereo frames.
    Sound(&'a [f32]),
    /// This many frames in which the process played nothing.
    Silence(usize),
}

/// A running capture of one process.
// Fields drop in declaration order: the event after the client that uses it.
pub(crate) struct Capture {
    capture: IAudioCaptureClient,
    client: IAudioClient,
    /// Signaled by Windows with every packet, and waited for by nobody.
    _packet_ready: OwnedHandle,
}

impl Capture {
    /// Hands everything that has arrived since the last call to `take`, in
    /// pieces that fit into `scratch`. Returns at once when there is nothing.
    pub(crate) fn drain(
        &self,
        scratch: &mut [f32],
        mut take: impl FnMut(Packet),
    ) -> windows::core::Result<()> {
        // Whole frames only, or left and right would swap from piece to piece.
        let room = scratch.len() / CAPTURE_CHANNELS * CAPTURE_CHANNELS;
        for _ in 0..MAX_PACKETS {
            // SAFETY: the buffer is only read between GetBuffer and
            // ReleaseBuffer, it holds `frames` frames of the format the capture
            // was opened with, and it is copied byte by byte, because nothing
            // promises that it is aligned for an f32.
            unsafe {
                if self.capture.GetNextPacketSize()? == 0 {
                    break;
                }
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut::<u8>(), 0, 0);
                self.capture
                    .GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                let samples = frames as usize * CAPTURE_CHANNELS;
                // With the silent flag set the buffer content is undefined.
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() || room == 0 {
                    take(Packet::Silence(frames as usize));
                } else {
                    let mut done = 0;
                    while done < samples {
                        let count = (samples - done).min(room);
                        std::ptr::copy_nonoverlapping(
                            data.add(done * size_of::<f32>()),
                            scratch.as_mut_ptr().cast::<u8>(),
                            count * size_of::<f32>(),
                        );
                        take(Packet::Sound(&scratch[..count]));
                        done += count;
                    }
                }
                self.capture.ReleaseBuffer(frames)?;
            }
        }
        Ok(())
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        // SAFETY: the client is alive. Stop only fails when the capture is
        // gone already, which leaves nothing to stop.
        let _ = unsafe { self.client.Stop() };
    }
}
