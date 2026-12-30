//! Captures what one process plays, with the process loopback of WASAPI.
//!
//! Such a capture hears the process and everything it started before their
//! sound reaches the device, but behind the volume and the mute that Windows
//! keeps for each of their sessions: a session at a millionth of full level
//! arrives a million times quieter, and a muted one as zeros. The samples are
//! floats, so what is turned down that far is still all there. It listens to
//! programs only: no microphone is involved.
//!
//! # What was measured
//!
//! All of it on one computer: Windows 11 build 26300, an output device that
//! mixes in 8 channels at 96 000 Hz with the channel mask 0x63f, and a music
//! player as the process. Nothing says that another build of Windows or
//! another driver does the same.
//!
//! - **The level of a session is in the capture.** A session was written to
//!   2.000e-6 and read back as that. The peaks of each millisecond of the
//!   capture were about 2.7e-2 before and about 5.6e-8 after, a ratio of
//!   2.07e-6: the level, as exactly as music allows, which is not as loud in
//!   one millisecond as in the next.
//! - **Where the level changes in the captured sound, it changes within a
//!   millisecond.** The peaks changed from one millisecond to the next, and
//!   no ramp was seen at that resolution. That is how steep the change is.
//! - **A capture goes on delivering the level before for 30 to 52 ms after
//!   a level was written.** 36 changes of the level of a session, seen by
//!   a recorder that read the level about 650 times a second and counted
//!   the captured sound from where it saw the change. To a marker, sound at
//!   the level before went on for 42 ms twelve times and for 52 ms six
//!   times; back from it, for 31, 41 and 51 ms. The values are one packet
//!   of 10 ms apart, so they say "between about 30 and 52 ms" and nothing
//!   finer. That is how long a source goes on receiving the app at its old
//!   level after it was armed.
//! - **The app is gone from what the device plays when its sessions are
//!   written, not when the capture shows it.** In the mix of the device, at
//!   14 take-overs by a booster that plays what still arrives at the level
//!   before, see [`crate::Booster::arm`]: the sound fell to the level of
//!   the marker, stayed there for 26 to 36 ms, and then the copy came in
//!   over about 5 ms. So the copy does not set in while the app is still
//!   heard by itself. The 30 to 52 ms above are then mostly how far the
//!   capture is behind the device, and not a time in which the app is
//!   still heard at its old level. The 26 to 36 ms are the way of the copy
//!   from the capture to the device: the first packet after the arming,
//!   the queue of the source, the limiter and the buffer of the device.
//! - **A copy that throws that sound away sets in 120 to 160 ms after the
//!   app has gone.** The same in the mix of the device, with a booster
//!   that threw away everything that arrived until 50 ms were within the
//!   bounds of the level, and let a source come in over 20 ms. Somebody
//!   who takes an app above 100 % hears that as the sound dropping out.
//!   The other way round, when the app went back to 100 %, the gap was
//!   about 41 ms, with either booster. What that one is made of was not
//!   measured.
//! - **A boosted app is as loud as its gain says.** While its slider went
//!   from 100 % to 200 %, the ratio of what the device played to what the
//!   meter of the app read went from 1.0 to 2.0 times what it is without a
//!   boost. The device never played above 0.69 of full scale in those
//!   stretches, and no source tripped.
//!
//! The second and the third are why a source that is told the level its
//! sessions had plays what arrives at that level. What they do not show:
//! they are from one computer and one layout, so nothing says how long any
//! of these times is on a device in stereo at 48 000 Hz, or behind another
//! driver. The times of the capture are a packet apart and no finer. And
//! the take-overs were measured with a booster that waited for 50 ms, took
//! a run for the level that was up to 18 dB above where the levels
//! predict it, and did not hold back what follows such a run. With what a
//! source does now, see the intake, no take-over was measured.
//! - **A capture in another layout than that of the device is scaled.** Over
//!   30 s of music the meter of the device read 0.3051 on its front left and
//!   0.3050 on its front right channel. A capture that was asked for in
//!   stereo read 0.0646 on both, 0.212 times as much, and the same share at
//!   every level: Windows scales when it folds the layout of the device into
//!   two channels. A capture that was asked for with the eight channels and
//!   the mask of the mix format was accepted, and read 0.3051 and 0.3050
//!   there and 0.0000 on the other six, as the meter of the device did
//!   channel for channel.
//!
//! The last is why a capture is opened in the layout of the device and in no
//! other, see [`capture_format`]: only then is what it delivers, multiplied
//! with one over the level of the sessions, the sound the app made. A stereo
//! capture multiplied back was about a fifth of it on that device. A capture
//! that Windows refuses in the layout of the device fails, and no other
//! layout is tried in its place: nobody knows the factor it would come with.

use std::ffi::c_void;
use std::os::windows::io::{AsRawHandle, OwnedHandle};
use std::ptr::NonNull;
use std::sync::{Arc, OnceLock, mpsc};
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

use crate::format::{OutputFormat, capture_format};
use crate::output::create_event;

/// A loopback capture cannot say which format it would like, so it is told
/// one, that of the device, and Windows converts what the process plays into
/// it.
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
/// How many times the size it was asked for the buffer of a capture may have
/// before the capture is refused, see [`room_for`].
const MAX_BUFFER_FACTOR: usize = 8;

/// Samples of the buffer that a capture in `layout` is asked for, which is
/// the room it takes to hand over any packet of such a capture whole: a
/// packet lies in that buffer, so none is larger.
///
/// At eight channels and 96 000 Hz that is 19 200 frames or 0.6 MB, for a
/// booster and not for each of its sources. It is the price of a gate that
/// has seen the whole of a packet before the first sample of it is
/// multiplied, without asking for memory when a packet arrives.
pub(crate) fn packet_room(layout: OutputFormat) -> usize {
    let frames = (u64::from(layout.sample_rate) * BUFFER_100NS as u64).div_ceil(10_000_000);
    (frames as usize).saturating_mul(layout.channels.max(1))
}

/// Samples to keep room for when a capture in `layout` says that its buffer
/// has `reported` frames, or `None` if no capture is opened with that size.
///
/// Windows may make the buffer larger than it was asked for, and a packet
/// can be as large as the buffer it lies in, so the room follows what
/// Windows says. But the room is made by the thread that plays, and memory
/// that cannot be had ends the whole process there: with sessions at their
/// markers, and nobody left to give them their levels back. So a size beyond
/// [`MAX_BUFFER_FACTOR`] times what was asked is not followed. That is no
/// buffer that was rounded up but a number that means nothing, and its
/// capture fails like one that broke, before anything is made for it.
///
/// A capture that does not say, or says less than was asked, is taken to
/// have got what was asked: this only sizes the room for a packet, and a
/// packet that is larger than that room ends the capture, see [`deliver`].
fn room_for(layout: OutputFormat, reported: Option<u32>) -> Option<usize> {
    let asked = packet_room(layout);
    let reported = (reported.unwrap_or(0) as usize).saturating_mul(layout.channels.max(1));
    (reported <= asked.saturating_mul(MAX_BUFFER_FACTOR)).then_some(reported.max(asked))
}

/// Hands one packet as Windows delivered it to `take`: whole, in one piece.
///
/// The gate behind it looks at what it is handed and then multiplies it. A
/// packet that came in pieces would be played up to the piece that trips the
/// source, which is a packet that was found wrong and played all the same.
/// So a packet that does not fit into `scratch` is not cut to fit. It is an
/// error, and the end of its capture: Windows was asked for a buffer of the
/// size of the scratch, and a packet beyond that is one that nothing here
/// was made for.
///
/// # Safety
/// Unless it is null or `silent` is set, `data` must be valid for reads of
/// `frames` frames of `channels` 32-bit floats. It need not be aligned.
pub(crate) unsafe fn deliver(
    data: *const u8,
    frames: usize,
    channels: usize,
    silent: bool,
    scratch: &mut [f32],
    take: &mut impl FnMut(Packet),
) -> windows::core::Result<()> {
    // With the silent flag set the buffer content is undefined.
    if silent || data.is_null() {
        take(Packet::Silence(frames));
        return Ok(());
    }
    let whole = frames
        .checked_mul(channels)
        .and_then(|samples| scratch.get_mut(..samples))
        .ok_or(E_UNEXPECTED)?;
    // SAFETY: readable per this function's contract, and copied byte by
    // byte, because nothing promises that it is aligned for an f32.
    unsafe {
        std::ptr::copy_nonoverlapping(data, whole.as_mut_ptr().cast::<u8>(), size_of_val(whole));
    }
    take(Packet::Sound(whole));
    Ok(())
}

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
struct Answered {
    answered: mpsc::Sender<()>,
    /// Kept for Windows, which may read it for as long as it has not called
    /// this handler, see [`Opening::begin`].
    _request: Arc<Request>,
}

impl IActivateAudioInterfaceCompletionHandler_Impl for Answered_Impl {
    fn ActivateCompleted(
        &self,
        _operation: Ref<IActivateAudioInterfaceAsyncOperation>,
    ) -> windows::core::Result<()> {
        // Nobody listens any more when the source was taken back meanwhile.
        let _ = self.answered.send(());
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

/// What Windows is asked for: a variant and the parameters it points at.
struct Blob {
    params: AUDIOCLIENT_ACTIVATION_PARAMS,
    variant: BlobVariant,
}

/// A [`Blob`] in a place in memory of its own, which it keeps until this
/// value is dropped.
struct Request(NonNull<Blob>);

impl Request {
    /// Asks for what the process `pid` and the processes it started play.
    fn new(pid: u32) -> Self {
        let blob = Box::into_raw(Box::new(Blob {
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
        }));
        // SAFETY: the pointer comes from a box a moment ago, so it is not
        // null and points at a blob that nobody else knows of yet.
        unsafe {
            (*blob).variant.data = (&raw const (*blob).params).cast();
            Self(NonNull::new_unchecked(blob))
        }
    }

    /// The variant as Windows takes it. It is valid for as long as this
    /// request lives.
    fn variant(&self) -> *const PROPVARIANT {
        // SAFETY: the blob is alive as long as `self` is; only an address
        // inside it is taken, nothing is read.
        unsafe { (&raw const (*self.0.as_ptr()).variant).cast() }
    }
}

impl Drop for Request {
    fn drop(&mut self) {
        // SAFETY: the pointer came from `Box::into_raw` in `new` and is given
        // back exactly once, here.
        drop(unsafe { Box::from_raw(self.0.as_ptr()) });
    }
}

// SAFETY: after `new` the blob is never written again, so it can be read from
// any thread, and it is plain memory, which any thread can free. That matters
// because Windows calls the handler, and may let go of it, on a thread of its
// own.
unsafe impl Send for Request {}
// SAFETY: see above; nothing in it changes behind a shared reference.
unsafe impl Sync for Request {}

/// A capture that Windows has been asked for and has not delivered yet.
///
/// Asking does not wait for the answer, so that the sources already playing
/// are not held up while one more is opened.
// Fields drop in declaration order: the operation before the request that it
// may still refer to.
pub(crate) struct Opening {
    operation: IActivateAudioInterfaceAsyncOperation,
    answered: mpsc::Receiver<()>,
    deadline: Instant,
    /// Not known to be copied by Windows, so it stays for as long as the
    /// operation does. The handler keeps it as well, see [`Self::begin`].
    _request: Arc<Request>,
}

impl Opening {
    /// Asks Windows for a capture of the process `pid` and of the processes
    /// it started.
    pub(crate) fn begin(pid: u32, now: Instant) -> windows::core::Result<Self> {
        let request = Arc::new(Request::new(pid));
        let (sender, answered) = mpsc::channel();
        let handler: IActivateAudioInterfaceCompletionHandler = Answered {
            answered: sender,
            _request: request.clone(),
        }
        .into();
        let activate = activate()?;
        // SAFETY: the variant has the layout of a PROPVARIANT with a blob, and
        // it and the parameters it points at have a place in memory of their
        // own, which does not move.
        //
        // Nothing says whether Windows copies them during this call or reads
        // them later, while it activates. So they live as long as Windows can
        // be at work on this request, whatever becomes of this value, which
        // is dropped early when the source is taken back or when the answer
        // takes too long. The handler owns them, and Windows holds a reference
        // to the handler from this call on until it has called it, which is
        // how an activation ends: it cannot call what it has let go of. This
        // value owns them too, for as long as it has the operation that it may
        // still ask for the result. They are freed when both are gone, and
        // never if Windows should keep the handler for ever.
        //
        // The handler is a live COM object, and what comes back on success is
        // an operation that this value owns.
        let operation = unsafe {
            let mut operation = std::ptr::null_mut();
            activate(
                VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
                &IAudioClient::IID,
                request.variant(),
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
    /// capture, already running and delivering in `layout`, which is the
    /// format of the device, or the reason why there is none.
    pub(crate) fn poll(
        &self,
        layout: OutputFormat,
        now: Instant,
    ) -> Option<windows::core::Result<Capture>> {
        match self.answered.try_recv() {
            Ok(()) => Some(self.finish(layout)),
            Err(mpsc::TryRecvError::Empty) if now < self.deadline => None,
            Err(mpsc::TryRecvError::Empty) => Some(Err(ERROR_TIMEOUT.into())),
            // The handler is gone without having been called.
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(E_UNEXPECTED.into())),
        }
    }

    /// Opens the capture in `layout`, or fails. A format that Windows does
    /// not take is an error like any other here, and whoever asked hears
    /// that the source failed: asking again for a layout that it does take
    /// would deliver samples at a scale that nobody knows, see the top of
    /// this file.
    fn finish(&self, layout: OutputFormat) -> windows::core::Result<Capture> {
        let format = capture_format(layout);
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
                // The format begins with its plain part, which says that
                // more follows.
                (&raw const format).cast(),
                None,
            )?;
            client.SetEventHandle(HANDLE(packet_ready.as_raw_handle()))?;
            // What Windows made of the size that was asked for, unless it
            // is beyond reason: then the capture has failed, see `room_for`.
            let room = room_for(layout, client.GetBufferSize().ok()).ok_or(E_UNEXPECTED)?;
            let channels = layout.channels.max(1);
            let capture = client.GetService()?;
            client.Start()?;
            Ok(Capture {
                capture,
                client,
                channels,
                room,
                _packet_ready: packet_ready,
            })
        }
    }
}

/// How a go at a capture ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Drained {
    /// Windows said that nothing waits in it any more.
    Empty,
    /// As many packets were taken as one go takes. Whether more wait was
    /// not asked.
    More,
}

/// What a capture delivered.
pub(crate) enum Packet<'a> {
    /// One packet of interleaved frames in the layout of the device, all of
    /// it, which the taker may change in place.
    Sound(&'a mut [f32]),
    /// This many frames in which the process played nothing.
    Silence(usize),
}

/// A running capture of one process.
// Fields drop in declaration order: the event after the client that uses it.
pub(crate) struct Capture {
    capture: IAudioCaptureClient,
    client: IAudioClient,
    /// Samples in a frame of the format it was opened with.
    channels: usize,
    /// Samples its largest packet can have, see [`packet_room`].
    room: usize,
    /// Signaled by Windows with every packet, and waited for by nobody.
    _packet_ready: OwnedHandle,
}

impl Capture {
    /// Samples that `scratch` has to have room for when this capture is
    /// drained.
    pub(crate) fn room(&self) -> usize {
        self.room
    }

    /// Hands everything that has arrived since the last call to `take`,
    /// packet by packet, each of them whole. `scratch` has to have room for
    /// the largest, see [`Self::room`]. Returns at once when there is
    /// nothing, and says whether it went on until there was nothing.
    pub(crate) fn drain(
        &self,
        scratch: &mut [f32],
        mut take: impl FnMut(Packet),
    ) -> windows::core::Result<Drained> {
        for _ in 0..MAX_PACKETS {
            // SAFETY: the buffer is only read between GetBuffer and
            // ReleaseBuffer, and it holds `frames` frames of the format the
            // capture was opened with.
            unsafe {
                if self.capture.GetNextPacketSize()? == 0 {
                    return Ok(Drained::Empty);
                }
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut::<u8>(), 0, 0);
                self.capture
                    .GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
                let (count, channels) = (frames as usize, self.channels);
                let delivered = deliver(data, count, channels, silent, scratch, &mut take);
                // Given back also when the packet was not taken.
                self.capture.ReleaseBuffer(frames)?;
                delivered?;
            }
        }
        Ok(Drained::More)
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        // SAFETY: the client is alive. Stop only fails when the capture is
        // gone already, which leaves nothing to stop.
        let _ = unsafe { self.client.Stop() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bytes of `samples` as Windows hands a packet over, behind one
    /// byte that makes sure they are not where an f32 would be aligned.
    fn raw(samples: &[f32]) -> Vec<u8> {
        let bytes = samples.iter().flat_map(|sample| sample.to_ne_bytes());
        std::iter::once(0xAA).chain(bytes).collect()
    }

    /// What `deliver` handed over for one packet, piece by piece.
    #[derive(Debug, PartialEq)]
    enum Handed {
        Sound(Vec<f32>),
        Silence(usize),
    }

    fn hand(
        bytes: Option<&[u8]>,
        frames: usize,
        channels: usize,
        silent: bool,
        scratch: &mut [f32],
    ) -> (windows::core::Result<()>, Vec<Handed>) {
        let mut handed = Vec::new();
        let mut take = |packet: Packet| match packet {
            Packet::Sound(samples) => handed.push(Handed::Sound(samples.to_vec())),
            Packet::Silence(frames) => handed.push(Handed::Silence(frames)),
        };
        let data = bytes.map_or(std::ptr::null(), |bytes| bytes[1..].as_ptr());
        // SAFETY: the bytes behind the first hold `frames` frames, see `raw`.
        let result = unsafe { deliver(data, frames, channels, silent, scratch, &mut take) };
        (result, handed)
    }

    #[test]
    fn a_packet_is_handed_over_in_one_piece_however_long_it_is() {
        for (frames, channels) in [(1, 1), (480, 2), (1025, 2), (3000, 8), (19_200, 8)] {
            let samples: Vec<f32> = (0..frames * channels).map(|i| i as f32 * 0.25).collect();
            // Room for more than the packet, filled with something else.
            let mut scratch = vec![9.0; frames * channels + 16];
            let (result, handed) =
                hand(Some(&raw(&samples)), frames, channels, false, &mut scratch);
            assert!(result.is_ok());
            // Once, all of it and nothing behind it.
            assert_eq!(handed, [Handed::Sound(samples)], "{frames} x {channels}");
        }
        // A scratch of exactly the size of the packet is enough.
        let samples = vec![0.5; 960];
        let (result, handed) = hand(Some(&raw(&samples)), 480, 2, false, &mut [0.0; 960]);
        assert!(result.is_ok());
        assert_eq!(handed, [Handed::Sound(samples)]);
    }

    #[test]
    fn a_packet_that_does_not_fit_is_not_cut_to_fit() {
        let samples = vec![0.5; 1025 * 2];
        // One sample short, the 1024 frames of old, and none at all.
        for room in [1025 * 2 - 1, 1024 * 2, 0] {
            let mut scratch = vec![9.0; room];
            let (result, handed) = hand(Some(&raw(&samples)), 1025, 2, false, &mut scratch);
            assert!(result.is_err(), "{room}");
            // Not a piece of it was handed over, or copied.
            assert_eq!(handed, []);
            assert!(scratch.iter().all(|sample| *sample == 9.0));
        }
        // Neither is one whose size is beyond counting.
        let (result, handed) = hand(Some(&raw(&[0.0; 4])), usize::MAX, 8, false, &mut [0.0; 64]);
        assert!(result.is_err());
        assert_eq!(handed, []);
    }

    #[test]
    fn a_packet_without_sound_is_time_that_passed() {
        // Flagged as silent, what the buffer holds is not looked at.
        let loud = raw(&[1.0; 960]);
        let (result, handed) = hand(Some(&loud), 480, 2, true, &mut [0.0; 960]);
        assert!(result.is_ok());
        assert_eq!(handed, [Handed::Silence(480)]);
        // No buffer at all is silence too, also without room for a packet.
        let (result, handed) = hand(None, 480, 2, false, &mut []);
        assert!(result.is_ok());
        assert_eq!(handed, [Handed::Silence(480)]);
    }

    #[test]
    fn the_room_for_a_packet_is_the_buffer_a_capture_is_asked_for() {
        let layout = |sample_rate, channels| OutputFormat {
            sample_rate,
            channels,
            mask: 0,
        };
        // 200 ms, in samples.
        assert_eq!(packet_room(layout(48_000, 2)), 9_600 * 2);
        assert_eq!(packet_room(layout(96_000, 8)), 19_200 * 8);
        assert_eq!(packet_room(layout(44_100, 6)), 8_820 * 6);
        // Rounded up, so that the last frame has its place.
        assert_eq!(packet_room(layout(11_025, 1)), 2_205);
        assert_eq!(packet_room(layout(8_001, 1)), 1_601);
    }

    #[test]
    fn the_room_follows_the_buffer_that_windows_made_within_reason() {
        let layout = |sample_rate, channels| OutputFormat {
            sample_rate,
            channels,
            mask: 0,
        };
        // Asked for 9 600 frames of two samples.
        let stereo = layout(48_000, 2);
        let asked = packet_room(stereo);
        assert_eq!(asked, 19_200);
        // A capture that does not say, or says less, has what was asked.
        for reported in [None, Some(0), Some(1), Some(4_800), Some(9_600)] {
            assert_eq!(room_for(stereo, reported), Some(asked), "{reported:?}");
        }
        // One that was rounded up has room for all of its buffer.
        assert_eq!(room_for(stereo, Some(9_601)), Some(9_601 * 2));
        assert_eq!(room_for(stereo, Some(16_384)), Some(16_384 * 2));
        assert_eq!(room_for(stereo, Some(9_600 * 8)), Some(asked * 8));
        // Beyond eight times what was asked there is no capture, and so
        // nothing that memory would be asked for.
        assert_eq!(MAX_BUFFER_FACTOR, 8);
        for reported in [9_600 * 8 + 1, 1_000_000, u32::MAX / 2, u32::MAX] {
            assert_eq!(room_for(stereo, Some(reported)), None, "{reported}");
        }

        // Counted in samples of the layout: 19 200 frames of eight.
        let wide = layout(96_000, 8);
        assert_eq!(room_for(wide, Some(19_200 * 8)), Some(19_200 * 8 * 8));
        assert_eq!(room_for(wide, Some(19_200 * 8 + 1)), None);
        assert_eq!(room_for(wide, Some(u32::MAX)), None);
        // And never more than eight times the room of the thread itself.
        for (rate, channels) in [(8_000, 1), (44_100, 6), (192_000, 8), (384_000, 32)] {
            let layout = layout(rate, channels);
            for reported in [0, 1, 1_000, 100_000, 10_000_000, u32::MAX] {
                let room = room_for(layout, Some(reported));
                assert!(room.is_none_or(|room| room <= packet_room(layout) * 8));
                assert!(room.is_none_or(|room| room >= packet_room(layout)));
            }
        }
    }

    #[test]
    fn a_request_says_which_process_is_asked_for() {
        let request = Request::new(1234);
        let variant = request.variant().cast::<BlobVariant>();
        // SAFETY: `request` is alive, and with it the blob that the variant
        // is part of and points into.
        unsafe {
            assert_eq!((*variant).vt, VARIANT_BLOB);
            assert_eq!(
                (*variant).size as usize,
                size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>()
            );
            let params = (*variant).data.cast::<AUDIOCLIENT_ACTIVATION_PARAMS>();
            assert_eq!(
                (*params).ActivationType,
                AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK
            );
            let asked = (*params).Anonymous.ProcessLoopbackParams;
            assert_eq!(asked.TargetProcessId, 1234);
            assert_eq!(
                asked.ProcessLoopbackMode,
                PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE
            );
        }
    }

    #[test]
    fn a_request_lives_as_long_as_the_handler_that_windows_holds() {
        let request = Arc::new(Request::new(1234));
        let variant = request.variant();
        let (sender, _answered) = mpsc::channel();
        let handler: IActivateAudioInterfaceCompletionHandler = Answered {
            answered: sender,
            _request: request.clone(),
        }
        .into();
        // What Windows does when it is handed the handler.
        let held_by_windows = handler.clone();
        drop(handler);
        // The opening is given up before Windows has answered.
        let weak = Arc::downgrade(&request);
        drop(request);
        let kept = weak.upgrade().expect("the handler keeps it");
        assert_eq!(kept.variant(), variant, "and where it was");
        drop(kept);
        // Windows has called the handler and lets go of it.
        drop(held_by_windows);
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn a_request_lives_as_long_as_the_opening_that_may_ask_for_the_result() {
        let request = Arc::new(Request::new(1234));
        let (sender, _answered) = mpsc::channel();
        let handler: IActivateAudioInterfaceCompletionHandler = Answered {
            answered: sender,
            _request: request.clone(),
        }
        .into();
        let weak = Arc::downgrade(&request);
        // Windows lets go of the handler as soon as it has called it.
        drop(handler);
        assert!(weak.upgrade().is_some(), "the opening still has it");
        drop(request);
        assert!(weak.upgrade().is_none());
    }
}
