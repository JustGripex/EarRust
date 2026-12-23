//! Prints the live spectrum of the default output device.
//!
//! `cargo run -p earrust-spectrum --release --example monitor -- [seconds]`

use std::time::{Duration, Instant};

use earrust_spectrum::{Config, Spectrum};
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eConsole, eRender};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let seconds = std::env::args().nth(1).map_or(Ok(10), |arg| arg.parse())?;
    let spectrum = Spectrum::start(&default_output_id()?, Config::default())?;

    let started = Instant::now();
    let mut last_seq = 0;
    while started.elapsed() < Duration::from_secs(seconds) && spectrum.is_running() {
        let frame = spectrum.frame();
        if frame.seq != last_seq {
            let bars: String = frame.bands.iter().map(|value| bar(*value)).collect();
            println!("{:>6.2}s #{:<5} level {:.2} |{bars}|", started.elapsed().as_secs_f32(), frame.seq, frame.level);
            last_seq = frame.seq;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    if !spectrum.is_running() {
        println!("the device went away");
    }
    Ok(())
}

fn bar(value: f32) -> char {
    const LEVELS: [char; 9] = [' ', '▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    LEVELS[(value * 8.0).round() as usize]
}

fn default_output_id() -> Result<String, Box<dyn std::error::Error>> {
    // SAFETY: plain COM calls on live objects; the id is copied, then freed.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let id = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?.GetId()?;
        let text = id.to_string();
        CoTaskMemFree(Some(id.as_ptr().cast()));
        Ok(text?)
    }
}
