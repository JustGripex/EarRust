//! EarRust audio engine.
//!
//! A UI-independent layer on top of Windows Core Audio (WASAPI): playback and
//! recording devices, app sessions, volume/mute, peak metering, the default
//! devices and per-app device routing.
//!
//! Every COM object lives on a single thread owned by [`AudioEngine`]; only
//! plain data ([`Snapshot`], [`AudioEvent`]) crosses the boundary, so the core
//! stays the same whichever UI toolkit sits on top.

#![cfg(windows)]

mod app_info;
mod boost;
mod com;
mod engine;
mod error;
mod model;
mod notify;
mod ownership;
mod policy;
pub mod volume;

pub use engine::{AudioEngine, ENGINE_THREAD};
pub use error::{Error, Result};
pub use model::{AppInfo, AppPeak, AudioEvent, DeviceInfo, DevicePeak, Flow, FormFactor, SessionState, Snapshot};
