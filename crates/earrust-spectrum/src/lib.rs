//! Live frequency spectrum of whatever an output device is playing.
//!
//! [`Spectrum`] captures the device's mix with WASAPI loopback on a thread of
//! its own and publishes the newest [`Frame`]; a UI polls it once per drawn
//! frame. The signal processing is in [`analyzer`], which works without any
//! device. Only output devices are ever opened, never a microphone, and the
//! captured audio does not leave the capture thread: only band levels do.
//!
//! ```no_run
//! use earrust_spectrum::{Config, Spectrum};
//!
//! # fn main() -> earrust_spectrum::Result<()> {
//! let device_id = "{0.0.0.00000000}.{...}"; // IMMDevice::GetId
//! let spectrum = Spectrum::start(device_id, Config::default())?;
//! let frame = spectrum.frame();
//! println!("{} {:?}", frame.active, frame.bands);
//! # Ok(())
//! # }
//! ```

#![cfg(windows)]

pub mod analyzer;
mod capture;
mod error;
mod feed;
mod fft;
mod format;

use std::os::windows::io::{AsRawHandle, OwnedHandle};
use std::sync::{Arc, mpsc};
use std::thread::JoinHandle;

use windows::Win32::Foundation::{E_UNEXPECTED, HANDLE};
use windows::Win32::System::Threading::SetEvent;

pub use error::{Error, Result};

const MIN_BANDS: usize = 8;
const MAX_BANDS: usize = 64;

/// How the spectrum is divided. Out-of-range values are clamped.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// Number of bands, clamped to `8..=64`.
    pub bands: usize,
    /// Lower edge of the first band.
    pub min_hz: f32,
    /// Upper edge of the last band, clamped below the Nyquist frequency.
    pub max_hz: f32,
}

impl Default for Config {
    fn default() -> Self {
        Self { bands: 32, min_hz: 40.0, max_hz: 16_000.0 }
    }
}

impl Config {
    fn band_count(&self) -> usize {
        self.bands.clamp(MIN_BANDS, MAX_BANDS)
    }
}

/// The spectrum at one moment. See [`analyzer`] for the exact value mapping.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// Increases with every analysed block; an equal value means nothing new.
    pub seq: u64,
    /// Band values from low to high frequency, each `0.0..=1.0`.
    pub bands: Vec<f32>,
    /// Overall level of the same block, `0.0..=1.0`.
    pub level: f32,
    /// `false` when no sound has arrived for 120 ms. Everything else is then
    /// zero and `seq` stands still.
    pub active: bool,
}

/// A running capture of one output device. Dropping it stops the capture.
pub struct Spectrum {
    shared: Arc<feed::Shared>,
    stop: Arc<OwnedHandle>,
    thread: Option<JoinHandle<()>>,
}

impl Spectrum {
    /// Starts capturing the output device with the given endpoint id string, as
    /// returned by `IMMDevice::GetId`.
    ///
    /// Blocks until the device is open (typically around 50 ms) so that failures
    /// are reported here; call it off the UI thread to avoid dropped frames.
    ///
    /// Capturing gives this process an audio session of its own on the device,
    /// active while running and still enumerated as inactive after a stop. A
    /// session list has to skip its own process id to not show it.
    pub fn start(device_id: &str, config: Config) -> Result<Self> {
        let shared = feed::Shared::new(&config);
        let stop = Arc::new(capture::create_event(true)?);
        let (opened, outcome) = mpsc::sync_channel(1);
        let thread = std::thread::Builder::new()
            .name("earrust-spectrum".into())
            .spawn({
                let (device_id, shared, stop) = (device_id.to_owned(), shared.clone(), stop.clone());
                move || capture::run(&device_id, &config, shared, &stop, opened)
            })
            .map_err(windows::core::Error::from)?;
        // Built before waiting, so that a failed start also joins the thread.
        let spectrum = Self { shared, stop, thread: Some(thread) };
        outcome.recv().unwrap_or_else(|_| Err(windows::core::Error::from(E_UNEXPECTED).into()))?;
        Ok(spectrum)
    }

    /// The newest frame. Cheap enough to call for every drawn UI frame.
    pub fn frame(&self) -> Frame {
        self.shared.frame()
    }

    /// `false` once capturing has ended because the device was removed, changed
    /// its format or failed. It does not recover: start a new `Spectrum`.
    pub fn is_running(&self) -> bool {
        self.shared.is_running()
    }
}

impl Drop for Spectrum {
    fn drop(&mut self) {
        // SAFETY: `stop` owns a valid event handle.
        let signaled = unsafe { SetEvent(HANDLE(self.stop.as_raw_handle())) };
        // Joining a thread that was never told to stop would hang the UI.
        if signaled.is_ok()
            && let Some(thread) = self.thread.take()
        {
            let _ = thread.join();
        }
    }
}
