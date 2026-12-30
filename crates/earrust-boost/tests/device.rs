//! Checks against the real default devices. Ignored by default because they
//! need audio hardware and open a stream on it:
//! `cargo test -p earrust-boost -- --ignored`.
//!
//! All that the stream plays here is silence: no test names a process that
//! could be captured, and none opens a stream on a microphone.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use earrust_boost::{Booster, Error, Event, Source};
use windows::Win32::Media::Audio::{
    EDataFlow, IMMDeviceEnumerator, MMDeviceEnumerator, eCapture, eConsole, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
};

fn default_id(flow: EDataFlow) -> Option<String> {
    // SAFETY: plain COM calls on live objects; the id is copied, then freed.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
        let id = enumerator
            .GetDefaultAudioEndpoint(flow, eConsole)
            .ok()?
            .GetId()
            .unwrap();
        let text = id.to_string().unwrap();
        CoTaskMemFree(Some(id.as_ptr().cast()));
        Some(text)
    }
}

#[test]
#[ignore = "needs audio hardware"]
fn rejects_unknown_and_input_devices() {
    let start = |id: &str| Booster::start(id, |_, _| {}).err();
    assert!(matches!(
        start("no such device"),
        Some(Error::DeviceNotFound)
    ));
    assert!(matches!(start(""), Some(Error::DeviceNotFound)));
    if let Some(id) = default_id(eCapture) {
        assert!(matches!(start(&id), Some(Error::NotAnOutput)));
    }
}

#[test]
#[ignore = "needs audio hardware and opens a silent stream on the default output"]
fn plays_silence_without_sources_and_stops_when_dropped() {
    let id = default_id(eRender).unwrap();
    let (sender, events) = mpsc::channel();
    let booster = Booster::start(&id, move |event, _| {
        // The test may have ended before the thread has.
        let _ = sender.send(event);
    })
    .unwrap();
    assert_eq!(booster.device_id(), id);

    booster.set_sources(Vec::new());
    // Long enough for the device to have asked for sound many times.
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(events.try_recv().ok(), None);

    let dropping = Instant::now();
    drop(booster);
    assert!(dropping.elapsed() < Duration::from_millis(500));
    // Stopping on request is not the stream ending by itself.
    assert_eq!(events.try_recv().ok(), None);
}

#[test]
#[ignore = "needs audio hardware and opens a silent stream on the default output"]
fn refuses_to_capture_its_own_process() {
    let id = default_id(eRender).unwrap();
    let (sender, events) = mpsc::channel();
    let booster = Booster::start(&id, move |event, _| {
        // The test may have ended before the thread has.
        let _ = sender.send(event);
    })
    .unwrap();
    let pid = std::process::id();

    booster.set_sources(vec![Source { pid, gain: 2.0 }]);
    assert_eq!(
        events.recv_timeout(Duration::from_secs(2)),
        Ok(Event::Failed { pid })
    );
    // Named again, it is tried and refused again.
    booster.set_sources(vec![Source { pid, gain: 1.5 }]);
    assert_eq!(
        events.recv_timeout(Duration::from_secs(2)),
        Ok(Event::Failed { pid })
    );
}
