//! Checks against the real default devices. Ignored by default because they
//! need audio hardware: `cargo test -p earrust-spectrum -- --ignored`.
//! They play nothing and never open a stream on a microphone.

use std::time::{Duration, Instant};

use earrust_spectrum::{Config, Error, Spectrum};
use windows::Win32::Media::Audio::{
    EDataFlow, IMMDeviceEnumerator, MMDeviceEnumerator, eCapture, eConsole, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
};
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount};

fn default_id(flow: EDataFlow) -> Option<String> {
    // SAFETY: plain COM calls on live objects; the id is copied, then freed.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
        let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
        let id = enumerator.GetDefaultAudioEndpoint(flow, eConsole).ok()?.GetId().unwrap();
        let text = id.to_string().unwrap();
        CoTaskMemFree(Some(id.as_ptr().cast()));
        Some(text)
    }
}

fn handle_count() -> u32 {
    let mut count = 0;
    // SAFETY: the pseudo handle of the current process is always valid.
    unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut count) }.unwrap();
    count
}

#[test]
#[ignore = "needs audio hardware"]
fn rejects_unknown_and_input_devices() {
    let start = |id: &str| Spectrum::start(id, Config::default()).err();
    assert!(matches!(start("no such device"), Some(Error::DeviceNotFound)));
    assert!(matches!(start(""), Some(Error::DeviceNotFound)));
    if let Some(id) = default_id(eCapture) {
        assert!(matches!(start(&id), Some(Error::NotAnOutput)));
    }
}

#[test]
#[ignore = "needs audio hardware"]
fn restarting_leaks_nothing_and_drop_is_quick() {
    let id = default_id(eRender).unwrap();
    let cycle = || {
        let started = Instant::now();
        let spectrum = Spectrum::start(&id, Config::default()).unwrap();
        let opened = started.elapsed();
        assert!(spectrum.is_running());
        let dropping = Instant::now();
        drop(spectrum);
        (opened, dropping.elapsed())
    };
    // The first rounds load audio DLLs and create process-wide COM threads.
    for _ in 0..10 {
        cycle();
    }
    let before = handle_count();
    let times: Vec<_> = (0..100).map(|_| cycle()).collect();
    let after = handle_count();

    let slowest_start = times.iter().map(|t| t.0).max().unwrap();
    let slowest_drop = times.iter().map(|t| t.1).max().unwrap();
    println!("handles {before} -> {after}, slowest start {slowest_start:?}, slowest drop {slowest_drop:?}");
    // Every leaked round would cost at least one handle, its thread's.
    assert!(after < before + 20, "{before} -> {after}");
    assert!(slowest_drop < Duration::from_millis(100), "{slowest_drop:?}");
}
